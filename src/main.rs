// 桃園災害影響評估 Rust 服務：axum API + 靜態 Leaflet 頁，取代 Docker 三容器。
// 門牌點/村里多邊形啟動時載入記憶體；人口 overlap 語意與舊 PostGIS 版相同：
// 村里與查詢範圍交集面積比 >= overlap_ratio 時，整里人口計入。
// 交集面積：查詢多邊形耳切三角化後，以凸三角形逐一 Sutherland–Hodgman 裁剪村里環，面積加總（精確，非柵格近似）。
use axum::{extract::{Query, State}, http::{header, StatusCode}, response::{Html, IntoResponse, Json}, routing::{get, post}, Router};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Arc;

type Pt = (f64, f64); // (lon, lat)
const MX: f64 = 100_900.0; // 經度 1 度約公尺（緯度 25°）
const MY: f64 = 110_800.0; // 緯度 1 度約公尺

fn to_m(p: Pt) -> Pt { (p.0 * MX, p.1 * MY) }
fn area_m2(ring: &[Pt]) -> f64 {
    let mut s = 0.0;
    for i in 0..ring.len() {
        let a = to_m(ring[i]); let b = to_m(ring[(i + 1) % ring.len()]);
        s += a.0 * b.1 - b.0 * a.1;
    }
    (s / 2.0).abs()
}
fn pip(p: Pt, ring: &[Pt]) -> bool {
    let (x, y) = p; let mut inside = false; let n = ring.len();
    if n < 3 { return false; }
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = ring[i]; let (xj, yj) = ring[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi { inside = !inside; }
        j = i;
    }
    inside
}
fn bbox(ring: &[Pt]) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for &(x, y) in ring { b[0]=b[0].min(x); b[1]=b[1].min(y); b[2]=b[2].max(x); b[3]=b[3].max(y); }
    b
}
fn bbox_overlap(a: [f64;4], b: [f64;4]) -> bool { a[0]<=b[2] && b[0]<=a[2] && a[1]<=b[3] && b[1]<=a[3] }

// Sutherland–Hodgman：以凸多邊形 clip 裁剪 subject
fn clip_convex(subject: &[Pt], clip: &[Pt]) -> Vec<Pt> {
    // 確保 clip 為 CCW
    let mut signed = 0.0;
    for i in 0..clip.len() { let a=clip[i]; let b=clip[(i+1)%clip.len()]; signed += a.0*b.1-b.0*a.1; }
    let clip_owned: Vec<Pt> = if signed < 0.0 { clip.iter().rev().cloned().collect() } else { clip.to_vec() };
    let mut out: Vec<Pt> = subject.to_vec();
    for i in 0..clip_owned.len() {
        if out.is_empty() { break; }
        let a = clip_owned[i]; let b = clip_owned[(i+1)%clip_owned.len()];
        let inside = |p: Pt| (b.0-a.0)*(p.1-a.1) - (b.1-a.1)*(p.0-a.0) >= 0.0;
        let mut next = Vec::new();
        for k in 0..out.len() {
            let cur = out[k]; let prev = out[(k+out.len()-1)%out.len()];
            let (ci, pi) = (inside(cur), inside(prev));
            if ci != pi {
                let d = (cur.0-prev.0, cur.1-prev.1);
                let e = (b.0-a.0, b.1-a.1);
                let denom = d.0*e.1 - d.1*e.0;
                if denom.abs() > 1e-18 {
                    let t = ((a.0-prev.0)*e.1 - (a.1-prev.1)*e.0) / denom;
                    next.push((prev.0 + t*d.0, prev.1 + t*d.1));
                }
            }
            if ci { next.push(cur); }
        }
        out = next;
    }
    out
}

// 耳切三角化（查詢多邊形點數少，O(n^2) 可接受）
fn triangulate(ring_in: &[Pt]) -> Vec<[Pt;3]> {
    let mut ring: Vec<Pt> = ring_in.to_vec();
    if ring.len() > 1 && ring.first() == ring.last() { ring.pop(); }
    if ring.len() < 3 { return Vec::new(); }
    let mut signed = 0.0;
    for i in 0..ring.len() { let a=ring[i]; let b=ring[(i+1)%ring.len()]; signed += a.0*b.1-b.0*a.1; }
    if signed < 0.0 { ring.reverse(); }
    let cross = |a: Pt, b: Pt, c: Pt| (b.0-a.0)*(c.1-a.1) - (b.1-a.1)*(c.0-a.0);
    let in_tri = |p: Pt, a: Pt, b: Pt, c: Pt| cross(a,b,p) >= 0.0 && cross(b,c,p) >= 0.0 && cross(c,a,p) >= 0.0;
    let mut tris = Vec::new();
    let mut guard = 0;
    while ring.len() > 3 {
        guard += 1; if guard > 100_000 { break; }
        let n = ring.len(); let mut clipped = false;
        for i in 0..n {
            let a = ring[(i+n-1)%n]; let b = ring[i]; let c = ring[(i+1)%n];
            if cross(a,b,c) <= 0.0 { continue; }
            let mut ok = true;
            for k in 0..n {
                if k==i || k==(i+n-1)%n || k==(i+1)%n { continue; }
                if in_tri(ring[k], a, b, c) { ok = false; break; }
            }
            if ok { tris.push([a,b,c]); ring.remove(i); clipped = true; break; }
        }
        if !clipped { break; }
    }
    if ring.len() == 3 { tris.push([ring[0], ring[1], ring[2]]); }
    tris
}

// 查詢多邊形（可凹）與村里環交集面積
fn intersection_area(query: &[Pt], village: &[Pt]) -> f64 {
    triangulate(query).iter().map(|t| {
        let clipped = clip_convex(village, t);
        if clipped.len() >= 3 { area_m2(&clipped) } else { 0.0 }
    }).sum()
}

// TWD97 (EPSG:3826, GRS80, lon0=121, k0=0.9999, FE=250000) 反算 WGS84
fn twd97_to_wgs84(x: f64, y: f64) -> Pt {
    let a: f64 = 6378137.0; let f: f64 = 1.0/298.257222101;
    let k0: f64 = 0.9999; let lon0 = 121.0f64.to_radians();
    let e2 = f*(2.0-f); let e = e2.sqrt();
    let m = y / k0;
    let mu = m / (a * (1.0 - e2/4.0 - 3.0*e2.powi(2)/64.0 - 5.0*e2.powi(3)/256.0));
    let e1 = (1.0 - (1.0-e2).sqrt()) / (1.0 + (1.0-e2).sqrt());
    let fp = mu
        + (3.0*e1/2.0 - 27.0*e1.powi(3)/32.0) * (2.0*mu).sin()
        + (21.0*e1.powi(2)/16.0 - 55.0*e1.powi(4)/32.0) * (4.0*mu).sin()
        + (151.0*e1.powi(3)/96.0) * (6.0*mu).sin()
        + (1097.0*e1.powi(4)/512.0) * (8.0*mu).sin();
    let ep2 = e2/(1.0-e2);
    let (sf, cf, tf) = (fp.sin(), fp.cos(), fp.tan());
    let c1 = ep2 * cf.powi(2);
    let t1 = tf.powi(2);
    let n1 = a / (1.0 - e2*sf.powi(2)).sqrt();
    let r1 = a*(1.0-e2) / (1.0 - e2*sf.powi(2)).powf(1.5);
    let d = (x - 250000.0) / (n1 * k0);
    let lat = fp - (n1*tf/r1) * (d.powi(2)/2.0
        - (5.0 + 3.0*t1 + 10.0*c1 - 4.0*c1.powi(2) - 9.0*ep2) * d.powi(4)/24.0
        + (61.0 + 90.0*t1 + 298.0*c1 + 45.0*t1.powi(2) - 252.0*ep2 - 3.0*c1.powi(2)) * d.powi(6)/720.0);
    let lon = lon0 + (d - (1.0 + 2.0*t1 + c1) * d.powi(3)/6.0
        + (5.0 - 2.0*c1 + 28.0*t1 - 8.0*c1.powi(2) + 8.0*ep2 + 24.0*t1.powi(2)) * d.powi(5)/120.0) / cf;
    let _ = e;
    (lon.to_degrees(), lat.to_degrees())
}

struct Village { town: String, name: String, pop: i64, households: i64, ring: Vec<Pt>, bbox: [f64;4], area: f64 }

struct App {
    points: Vec<Pt>,
    grid: HashMap<(i32,i32), Vec<u32>>, // 0.01 度格桶
    villages: Vec<Village>,
    villages_geojson: String, // 里界圖層（簡化座標，啟動時預建）
    shelters_geojson: String, // 避難所圖層（檔案不存在時為空 FeatureCollection）
    shelters: usize,
}

// Douglas-Peucker 簡化（容差單位：度），供里界圖層控制檔案大小
fn simplify(ring: &[Pt], tol: f64) -> Vec<Pt> {
    if ring.len() < 3 { return ring.to_vec(); }
    fn perp(p: Pt, a: Pt, b: Pt) -> f64 {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = (dx * dx + dy * dy).sqrt();
        if len == 0.0 { return ((p.0-a.0).powi(2) + (p.1-a.1).powi(2)).sqrt(); }
        ((p.0 - a.0) * dy - (p.1 - a.1) * dx).abs() / len
    }
    fn rec(pts: &[Pt], tol: f64, keep: &mut [bool], lo: usize, hi: usize) {
        if hi <= lo + 1 { return; }
        let (mut dmax, mut idx) = (0.0, lo);
        for i in lo + 1..hi {
            let d = perp(pts[i], pts[lo], pts[hi]);
            if d > dmax { dmax = d; idx = i; }
        }
        if dmax > tol {
            keep[idx] = true;
            rec(pts, tol, keep, lo, idx);
            rec(pts, tol, keep, idx, hi);
        }
    }
    let mut keep = vec![false; ring.len()];
    keep[0] = true; keep[ring.len() - 1] = true;
    rec(ring, tol, &mut keep, 0, ring.len() - 1);
    ring.iter().zip(&keep).filter(|(_, k)| **k).map(|(p, _)| *p).collect()
}
fn round5(v: f64) -> f64 { (v * 100000.0).round() / 100000.0 }
impl App {
    fn points_in_bbox(&self, b: [f64;4]) -> impl Iterator<Item = Pt> + '_ {
        let (x0, y0) = ((b[0]*100.0).floor() as i32, (b[1]*100.0).floor() as i32);
        let (x1, y1) = ((b[2]*100.0).floor() as i32, (b[3]*100.0).floor() as i32);
        let mut idx: Vec<u32> = Vec::new();
        for gx in x0..=x1 { for gy in y0..=y1 {
            if let Some(v) = self.grid.get(&(gx,gy)) { idx.extend_from_slice(v); }
        }}
        idx.into_iter().map(move |i| self.points[i as usize])
    }
    fn households_polygon(&self, ring: &[Pt]) -> i64 {
        let b = bbox(ring);
        self.points_in_bbox(b).filter(|&p| pip(p, ring)).count() as i64
    }
    fn households_point(&self, lon: f64, lat: f64, radius: f64) -> i64 {
        let dlon = radius / MX; let dlat = radius / MY;
        let b = [lon-dlon, lat-dlat, lon+dlon, lat+dlat];
        self.points_in_bbox(b).filter(|&p| {
            let dx = (p.0-lon)*MX; let dy = (p.1-lat)*MY;
            dx*dx + dy*dy <= radius*radius
        }).count() as i64
    }
    fn population_polygon(&self, ring: &[Pt], overlap: f64) -> i64 {
        let b = bbox(ring);
        self.villages.iter().filter(|v| bbox_overlap(v.bbox, b))
            .filter(|v| v.area > 0.0 && intersection_area(ring, &v.ring) / v.area >= overlap)
            .map(|v| v.pop).sum()
    }
    fn population_cells(&self, cells: &[Vec<Pt>], overlap: f64) -> (i64, Vec<String>) {
        // 雨量格：多個矩形，交集面積逐格加總（格不重疊）
        let mut total = 0i64; let mut names = Vec::new();
        for v in &self.villages {
            let mut inter = 0.0;
            for cell in cells {
                if bbox_overlap(v.bbox, bbox(cell)) {
                    let clipped = clip_convex(&v.ring, cell);
                    if clipped.len() >= 3 { inter += area_m2(&clipped); }
                }
            }
            if v.area > 0.0 && inter / v.area >= overlap {
                total += v.pop;
                names.push(format!("{}{}", v.town, v.name));
            }
        }
        (total, names)
    }
}

fn load_app() -> App {
    let home = std::env::var("HOME").unwrap_or_default();
    let data_dir = std::env::var("DATA_DIR").unwrap_or_else(|_| format!("{home}/projects/taoyuan-impact/data"));
    // 門牌 CSV：最後兩欄 橫座標,縱座標
    let csv = std::fs::read_to_string(format!("{data_dir}/taoyuan_address_11511.csv")).expect("address csv");
    let mut points: Vec<Pt> = Vec::with_capacity(1_200_000);
    for line in csv.lines().skip(1) {
        let mut it = line.rsplitn(3, ',');
        let (Some(ys), Some(xs)) = (it.next(), it.next()) else { continue };
        if let (Ok(x), Ok(y)) = (xs.trim().parse::<f64>(), ys.trim().parse::<f64>()) {
            if x > 100_000.0 && y > 2_000_000.0 { points.push(twd97_to_wgs84(x, y)); }
        }
    }
    let mut grid: HashMap<(i32,i32), Vec<u32>> = HashMap::new();
    for (i, p) in points.iter().enumerate() {
        grid.entry(((p.0*100.0).floor() as i32, (p.1*100.0).floor() as i32)).or_default().push(i as u32);
    }
    // 村里人口 GeoJSON
    let gj: serde_json::Value = serde_json::from_slice(
        &std::fs::read(format!("{data_dir}/taoyuan_population_village_11511.geojson")).expect("pop geojson")
    ).expect("geojson parse");
    let mut villages = Vec::new();
    for f in gj["features"].as_array().cloned().unwrap_or_default() {
        let props = &f["properties"];
        let pop = props["P_CNT"].as_i64().unwrap_or(0);
        let households = props["H_CNT"].as_i64().unwrap_or(0);
        let town = props["TOWNNAME"].as_str().unwrap_or("").to_string();
        let name = props["VILLNAME"].as_str().unwrap_or("").to_string();
        if let Some(rings) = f["geometry"]["coordinates"].as_array() {
            if let Some(outer) = rings.first().and_then(|r| r.as_array()) {
                let ring: Vec<Pt> = outer.iter().filter_map(|c| {
                    let a = c.as_array()?; Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?))
                }).collect();
                if ring.len() >= 3 {
                    let area = area_m2(&ring);
                    villages.push(Village { town, name, pop, households, bbox: bbox(&ring), ring, area });
                }
            }
        }
    }
    // 里界圖層 GeoJSON：座標簡化（容差約 0.00015 度 ≈ 15m）+ 5 位小數
    let vfeatures: Vec<_> = villages.iter().map(|v| {
        let mut ring = simplify(&v.ring, 0.00015);
        if ring.len() < 4 { ring = v.ring.clone(); }
        if ring.first() != ring.last() { if let Some(f) = ring.first().cloned() { ring.push(f); } }
        let coords: Vec<_> = ring.iter().map(|p| serde_json::json!([round5(p.0), round5(p.1)])).collect();
        serde_json::json!({"type":"Feature",
            "properties":{"district":v.town,"village":v.name,"population":v.pop,"households":v.households},
            "geometry":{"type":"Polygon","coordinates":[coords]}})
    }).collect();
    let villages_geojson = serde_json::json!({"type":"FeatureCollection","features":vfeatures}).to_string();
    // 避難所圖層（選用檔案，不存在時回空集合不影響其他功能）
    let (shelters_geojson, shelters) = match std::fs::read_to_string(format!("{data_dir}/taoyuan_shelters_115.geojson")) {
        Ok(text) => {
            let n = serde_json::from_str::<serde_json::Value>(&text).ok()
                .and_then(|d| d["features"].as_array().map(|a| a.len())).unwrap_or(0);
            (text, n)
        }
        Err(_) => ("{\"type\":\"FeatureCollection\",\"features\":[]}".to_string(), 0),
    };
    eprintln!("loaded {} address points, {} villages, {} shelters", points.len(), villages.len(), shelters);
    App { points, grid, villages, villages_geojson, shelters_geojson, shelters }
}

#[derive(Deserialize)]
struct PointReq { longitude: f64, latitude: f64, radius: f64, overlap_ratio: Option<f64> }
#[derive(Deserialize)]
struct PolygonReq { wkt_polygon: String, overlap_ratio: Option<f64> }

fn parse_wkt(s: &str) -> Option<Vec<Pt>> {
    let inner = s.split("((").nth(1)?.split("))").next()?;
    let pts: Vec<Pt> = inner.split(',').filter_map(|pair| {
        let mut it = pair.trim().split_whitespace();
        Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
    }).collect();
    if pts.len() >= 3 { Some(pts) } else { None }
}
fn circle_ring(lon: f64, lat: f64, radius: f64) -> Vec<Pt> {
    (0..64).map(|i| {
        let t = i as f64 / 64.0 * std::f64::consts::TAU;
        (lon + radius * t.cos() / MX, lat + radius * t.sin() / MY)
    }).collect()
}
fn err(msg: &str) -> (StatusCode, Json<serde_json::Value>) {
    (StatusCode::BAD_REQUEST, Json(serde_json::json!({"detail": msg})))
}

async fn households_point(State(app): State<Arc<App>>, Json(r): Json<PointReq>) -> Json<serde_json::Value> {
    Json(serde_json::json!({"households": app.households_point(r.longitude, r.latitude, r.radius)}))
}
async fn population_point(State(app): State<Arc<App>>, Json(r): Json<PointReq>) -> Json<serde_json::Value> {
    let ring = circle_ring(r.longitude, r.latitude, r.radius);
    Json(serde_json::json!({"population": app.population_polygon(&ring, r.overlap_ratio.unwrap_or(0.2))}))
}
async fn area_point(Json(r): Json<PointReq>) -> Json<serde_json::Value> {
    Json(serde_json::json!({"area": std::f64::consts::PI * r.radius * r.radius}))
}
async fn households_polygon(State(app): State<Arc<App>>, Json(r): Json<PolygonReq>) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let ring = parse_wkt(&r.wkt_polygon).ok_or_else(|| err("invalid wkt_polygon"))?;
    Ok(Json(serde_json::json!({"households": app.households_polygon(&ring)})))
}
async fn population_polygon(State(app): State<Arc<App>>, Json(r): Json<PolygonReq>) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let ring = parse_wkt(&r.wkt_polygon).ok_or_else(|| err("invalid wkt_polygon"))?;
    Ok(Json(serde_json::json!({"population": app.population_polygon(&ring, r.overlap_ratio.unwrap_or(0.2))})))
}
async fn area_polygon(Json(r): Json<PolygonReq>) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let ring = parse_wkt(&r.wkt_polygon).ok_or_else(|| err("invalid wkt_polygon"))?;
    Ok(Json(serde_json::json!({"area": area_m2(&ring)})))
}

#[derive(Deserialize)]
struct RainQuery { threshold: Option<f64>, overlap_ratio: Option<f64> }

async fn rain_impact(State(app): State<Arc<App>>, Query(q): Query<RainQuery>) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let threshold = q.threshold.unwrap_or(20.0);
    let overlap = q.overlap_ratio.unwrap_or(0.2);
    let key = std::env::var("CWA_AUTH_CODE").map_err(|_| err("CWA_AUTH_CODE not set"))?;
    let url = format!("https://opendata.cwa.gov.tw/fileapi/v1/opendataapi/F-B0046-001?Authorization={key}&downloadType=WEB&format=JSON");
    let out = tokio::process::Command::new("curl").args(["-sL", "-m", "60", &url]).output().await
        .map_err(|_| err("curl failed"))?;
    let d: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|_| err("CWA response parse failed"))?;
    let ds = &d["cwaopendata"]["dataset"];
    let ps = &ds["datasetInfo"]["parameterSet"];
    let f = |k: &str, dv: f64| ps[k].as_str().and_then(|s| s.parse().ok()).unwrap_or(dv);
    let (lon0, lat0, res) = (f("StartPointLongitude", 118.0), f("StartPointLatitude", 20.0), f("GridResolution", 0.0125));
    let nx = f("GridDimensionX", 441.0) as usize;
    let when = ps["DateTime"].as_str().unwrap_or("").to_string();
    let content = ds["contents"]["content"].as_str().unwrap_or("");
    let half = res / 2.0;
    let mut cells: Vec<Vec<Pt>> = Vec::new();
    let mut max_mm = 0.0f64;
    for (i, tok) in content.split(',').enumerate() {
        let v: f64 = tok.trim().parse().unwrap_or(-99.0);
        if v <= threshold { continue; }
        let lon = lon0 + (i % nx) as f64 * res;
        let lat = lat0 + (i / nx) as f64 * res;
        if !(121.0..=121.5).contains(&lon) || !(24.7..=25.2).contains(&lat) { continue; }
        max_mm = max_mm.max(v);
        cells.push(vec![(lon-half,lat-half),(lon+half,lat-half),(lon+half,lat+half),(lon-half,lat+half)]);
    }
    if cells.is_empty() {
        return Ok(Json(serde_json::json!({
            "forecast_time": when, "threshold_mm": threshold, "cells": 0,
            "message": format!("桃園未來1小時無 >{threshold}mm 預報"),
            "area_m2": 0, "households": 0, "population": 0, "max_mm": 0, "villages": [],
            "geojson": {"type":"FeatureCollection","features":[]}
        })));
    }
    let area: f64 = cells.iter().map(|c| area_m2(c)).sum();
    // 門牌：逐格計數（格不重疊）
    let households: i64 = cells.iter().map(|c| app.households_polygon(c)).sum();
    let (population, villages) = app.population_cells(&cells, overlap);
    let features: Vec<_> = cells.iter().map(|c| {
        let coords: Vec<_> = c.iter().chain(c.first()).map(|p| serde_json::json!([p.0, p.1])).collect();
        serde_json::json!({"type":"Feature","properties":{},"geometry":{"type":"Polygon","coordinates":[coords]}})
    }).collect();
    Ok(Json(serde_json::json!({
        "forecast_time": when, "threshold_mm": threshold, "cells": cells.len(),
        "area_m2": area, "households": households, "population": population,
        "max_mm": max_mm, "villages": villages,
        "geojson": {"type":"FeatureCollection","features":features}
    })))
}

async fn index() -> Html<&'static str> { Html(include_str!("index.html")) }
async fn villages_geojson(State(app): State<Arc<App>>) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "application/geo+json")], app.villages_geojson.clone())
}
async fn shelters_geojson(State(app): State<Arc<App>>) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "application/geo+json")], app.shelters_geojson.clone())
}
async fn health(State(app): State<Arc<App>>) -> Json<serde_json::Value> {
    Json(serde_json::json!({"status":"ok","address_points":app.points.len(),"villages":app.villages.len(),"shelters":app.shelters}))
}

#[tokio::main]
async fn main() {
    let app = Arc::new(load_app());
    let port: u16 = std::env::var("PORT").ok().and_then(|s| s.parse().ok()).unwrap_or(8888);
    let router = Router::new()
        .route("/", get(index))
        .route("/health", get(health))
        .route("/households/point", post(households_point))
        .route("/population/point", post(population_point))
        .route("/area/point", post(area_point))
        .route("/households/polygon", post(households_polygon))
        .route("/population/polygon", post(population_polygon))
        .route("/area/polygon", post(area_polygon))
        .route("/api/rain-impact", get(rain_impact))
        .route("/api/villages.geojson", get(villages_geojson))
        .route("/api/shelters.geojson", get(shelters_geojson))
        .with_state(app);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.expect("bind");
    eprintln!("taoyuan-impact listening 127.0.0.1:{port}");
    axum::serve(listener, router).await.expect("serve");
}
