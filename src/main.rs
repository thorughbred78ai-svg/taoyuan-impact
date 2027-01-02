// 台灣災害影響評估 Rust 服務：axum API + 靜態 MapLibre GL JS 頁，取代 Docker 三容器。
// 門牌點/村里多邊形啟動時載入記憶體；人口 overlap 語意與舊 PostGIS 版相同：
// 村里與查詢範圍交集面積比 >= overlap_ratio 時，整里人口計入。
// 交集面積：查詢多邊形耳切三角化後，以凸三角形逐一 Sutherland–Hodgman 裁剪村里環，面積加總（精確，非柵格近似）。

// 全域記憶體分配器：mimalloc（Microsoft 維護，小體積、高效能；
// 可用 --no-default-features 關閉，改回系統分配器）。
#[cfg(feature = "mimalloc")]
service_core::define_global_allocator!();

use axum::{extract::{Path, Query, State}, http::{header, StatusCode}, response::{Html, IntoResponse, Json}, routing::{get, post}, Router};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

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

// 門牌點定點壓縮：經緯度 x1e7 存 i32（解析度約 1.1cm，計數結果不變），
// 依 0.01 度格排序後以 ranges 索引，取代 f64 點陣 + grid Vec<u32>。
type SPt = (i32, i32);
const PSCALE: f64 = 10_000_000.0;
fn spt(p: Pt) -> SPt { ((p.0 * PSCALE).round() as i32, (p.1 * PSCALE).round() as i32) }
fn unspt(p: SPt) -> Pt { (p.0 as f64 / PSCALE, p.1 as f64 / PSCALE) }
fn cell_of(p: SPt) -> (i32, i32) { (p.0.div_euclid(100_000), p.1.div_euclid(100_000)) }

struct App {
    points: Vec<SPt>, // 依格排序
    grid: HashMap<(i32,i32), (u32,u32)>, // 0.01 度格 -> points 範圍 [start, end)
    villages: Vec<Village>,
    villages_geojson: String, // 里界圖層（簡化座標，啟動時預建）
    shelters_geojson: String, // 避難所圖層（檔案不存在時為空 FeatureCollection）
    shelters: usize,
    flood_shelters_geojson: String, // 水災避難據點圖層（附錄8，檔案不存在時為空 FeatureCollection）
    flood_shelters: usize,
    resources: Vec<serde_json::Value>, // 救災資源點位 features（檔案不存在時為空）
    conservation: serde_json::Value, // 水災保全計畫結構化資料（檔案不存在時為空物件）
    conservation_layers: HashMap<String, String>, // 保全圖層 GeoJSON（villages/hotspots/flood/pumps/water-stations，啟動時預建）
    evac_maps_dir: String, // 附錄7 疏散避難圖 PNG 目錄（data/evac-maps，不入 repo）
    alerts_cache: Mutex<Option<(Instant, String)>>, // NCDR 示警 GeoJSON 快取 10 分鐘
    pop_cache: Mutex<Option<(Instant, String, String)>>, // CWA 鄉鎮降雨機率快取 30 分鐘（range, body）
    warn_cache: Mutex<Option<(Instant, String)>>, // CWA 警特報快取 30 分鐘
    radar_cache: Mutex<Option<(Instant, Vec<u8>)>>, // 雷達回波校正圖快取 5 分鐘
    iow_cache: Mutex<HashMap<String, (Instant, String)>>, // IoW 圖層快取（kind -> body，10 分鐘）
    rain_cache: Mutex<Option<(Instant, String)>>, // CWA 雨量站 GeoJSON 快取 10 分鐘
    water_alerts_cache: Mutex<Option<(Instant, String)>>, // 水位警戒判讀快取 10 分鐘
    ogc: Vec<OgcCollection>, // OGC 靜態 collections（v0.4.0，啟動時建置）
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
        let mut ranges: Vec<(u32,u32)> = Vec::new();
        for gx in x0..=x1 { for gy in y0..=y1 {
            if let Some(r) = self.grid.get(&(gx,gy)) { ranges.push(*r); }
        }}
        ranges.into_iter().flat_map(move |(a, b)| (a..b).map(move |i| unspt(self.points[i as usize])))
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

// 保全計畫圖層預建：villages=保全里界著色（依里聚合保全戶數/人數，幾何取村里界簡化環）、
// hotspots/flood/pumps=點位（僅已定位者，properties 帶原始欄位與 locate_method）
fn build_conservation_layers(villages: &[Village], cons: &serde_json::Value) -> HashMap<String, String> {
    let mut layers = HashMap::new();
    // 里聚合：同一里多筆（或一筆涵蓋多里）逐里加總
    #[derive(Default)]
    struct Agg { households: i64, people: i64, records: i64, shelters: Vec<String>, areas: Vec<String> }
    let mut agg: HashMap<(String, String), Agg> = HashMap::new();
    if let Some(items) = cons["conservation"].as_array() {
        for c in items {
            let district = c["district"].as_str().unwrap_or("").to_string();
            let vills: Vec<String> = c["villages"].as_array()
                .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            for v in vills {
                let e = agg.entry((district.clone(), v)).or_default();
                e.households += c["households"].as_i64().unwrap_or(0);
                e.people += c["people"].as_i64().unwrap_or(0);
                e.records += 1;
                if let Some(s) = c["shelter"].as_str() { if !e.shelters.iter().any(|x| x == s) { e.shelters.push(s.to_string()); } }
                if let Some(s) = c["area_text"].as_str() { if !e.areas.iter().any(|x| x == s) { e.areas.push(s.to_string()); } }
            }
        }
    }
    let vfeatures: Vec<_> = villages.iter()
        .filter_map(|v| agg.get(&(v.town.clone(), v.name.clone())).map(|a| (v, a)))
        .map(|(v, a)| {
            let mut ring = simplify(&v.ring, 0.00015);
            if ring.len() < 4 { ring = v.ring.clone(); }
            if ring.first() != ring.last() { if let Some(f) = ring.first().cloned() { ring.push(f); } }
            let coords: Vec<_> = ring.iter().map(|p| serde_json::json!([round5(p.0), round5(p.1)])).collect();
            serde_json::json!({"type":"Feature",
                "properties":{"district":v.town,"village":v.name,"households":a.households,
                    "people":a.people,"records":a.records,
                    "shelters":a.shelters.join("、"),"areas":a.areas.join("、")},
                "geometry":{"type":"Polygon","coordinates":[coords]}})
        }).collect();
    layers.insert("villages".to_string(),
        serde_json::json!({"type":"FeatureCollection","features":vfeatures}).to_string());
    for (key, field) in [("hotspots", "hotspots"), ("flood", "flood_history"), ("pumps", "pumps"),
                         ("water-stations", "water_stations")] {
        let features: Vec<_> = cons[field].as_array().cloned().unwrap_or_default().iter()
            .filter_map(|it| {
                let lon = it["lon"].as_f64()?; let lat = it["lat"].as_f64()?;
                let mut props = it.clone();
                if let Some(o) = props.as_object_mut() { o.remove("lon"); o.remove("lat"); }
                Some(serde_json::json!({"type":"Feature","properties":props,
                    "geometry":{"type":"Point","coordinates":[lon, lat]}}))
            }).collect();
        layers.insert(key.to_string(),
            serde_json::json!({"type":"FeatureCollection","features":features}).to_string());
    }
    layers
}

fn load_app() -> App {
    let home = std::env::var("HOME").unwrap_or_default();
    let data_dir = std::env::var("DATA_DIR").unwrap_or_else(|_| format!("{home}/projects/taoyuan-impact/data"));
    // 門牌 CSV：最後兩欄 橫座標,縱座標（串流逐行讀，避免 91MB 全文常駐/峰值）
    use std::io::BufRead;
    // Missing address CSV (e.g. Docker image without the 91MB data volume):
    // degrade to zero address points instead of crashing. Impact counts are
    // then cannot_judge, never "zero households affected".
    let csv_lines: Vec<String> = match std::fs::File::open(format!("{data_dir}/taoyuan_address_11511.csv")) {
        Ok(f) => std::io::BufReader::new(f).lines().map_while(Result::ok).collect(),
        Err(e) => { eprintln!("warning: address csv unavailable ({e}); address points cannot_judge"); Vec::new() }
    };
    let mut points: Vec<SPt> = Vec::with_capacity(1_200_000);
    for line in csv_lines.iter().skip(1) {
        let mut it = line.rsplitn(3, ',');
        let (Some(ys), Some(xs)) = (it.next(), it.next()) else { continue };
        if let (Ok(x), Ok(y)) = (xs.trim().parse::<f64>(), ys.trim().parse::<f64>()) {
            if x > 100_000.0 && y > 2_000_000.0 { points.push(spt(twd97_to_wgs84(x, y))); }
        }
    }
    points.shrink_to_fit();
    points.sort_unstable_by_key(|&p| cell_of(p));
    let mut grid: HashMap<(i32,i32), (u32,u32)> = HashMap::new();
    for (i, &p) in points.iter().enumerate() {
        let e = grid.entry(cell_of(p)).or_insert((i as u32, i as u32));
        e.1 = i as u32 + 1;
    }
    // 村里人口 GeoJSON（型別化解析，避免 serde_json::Value 全樹峰值）
    #[derive(Deserialize)]
    struct PopFC { features: Vec<PopF> }
    #[derive(Deserialize)]
    struct PopF { properties: PopProps, geometry: PopGeom }
    #[derive(Deserialize)]
    struct PopProps {
        #[serde(rename = "P_CNT", default)] p_cnt: i64,
        #[serde(rename = "H_CNT", default)] h_cnt: i64,
        #[serde(rename = "TOWNNAME", default)] town: String,
        #[serde(rename = "VILLNAME", default)] name: String,
    }
    #[derive(Deserialize)]
    struct PopGeom { coordinates: Vec<Vec<Pt>> }
    let gj: PopFC = std::fs::File::open(format!("{data_dir}/taoyuan_population_village_11511.geojson"))
        .ok()
        .and_then(|f| serde_json::from_reader(std::io::BufReader::new(f)).ok())
        .unwrap_or_else(|| { eprintln!("warning: population geojson unavailable; villages cannot_judge"); PopFC { features: Vec::new() } });
    let mut villages = Vec::new();
    for f in gj.features {
        if let Some(ring) = f.geometry.coordinates.into_iter().next() {
            if ring.len() >= 3 {
                let area = area_m2(&ring);
                villages.push(Village { town: f.properties.town, name: f.properties.name,
                    pop: f.properties.p_cnt, households: f.properties.h_cnt,
                    bbox: bbox(&ring), ring, area });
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
    // 水災避難據點（附錄8，選用檔案 taoyuan_flood_shelters.geojson，
    // data/build_flood_shelters.py 建置；聯絡人/電話解析時已丟棄；
    // 無法定位者 geometry 為 null 並列於頂層 unlocated）
    let (flood_shelters_geojson, flood_shelters) = match std::fs::read_to_string(format!("{data_dir}/taoyuan_flood_shelters.geojson")) {
        Ok(text) => {
            let n = serde_json::from_str::<serde_json::Value>(&text).ok()
                .and_then(|d| d["features"].as_array().map(|a| a.len())).unwrap_or(0);
            (text, n)
        }
        Err(_) => ("{\"type\":\"FeatureCollection\",\"features\":[]}".to_string(), 0),
    };
    // 救災資源點位（選用檔案，不存在時回空集合不影響其他功能）
    let resources: Vec<serde_json::Value> = std::fs::read_to_string(format!("{data_dir}/taoyuan_resources.geojson"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|d| d["features"].as_array().cloned())
        .unwrap_or_default();
    // 水災保全計畫（選用檔案 taoyuan_conservation.json，data/build_conservation.py 建置；
    // 內容不含里長姓名/聯絡電話等個人資料，解析時已丟棄）
    let conservation: serde_json::Value = std::fs::read_to_string(format!("{data_dir}/taoyuan_conservation.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    let conservation_layers = build_conservation_layers(&villages, &conservation);
    let cons_counts = conservation["counts"].clone();
    eprintln!("loaded {} address points, {} villages, {} shelters, {} flood shelters, {} resources, conservation {}",
              points.len(), villages.len(), shelters, flood_shelters, resources.len(), cons_counts);
    let evac_maps_dir = format!("{data_dir}/evac-maps");
    let ogc = build_ogc_collections(&villages_geojson, &shelters_geojson,
        &flood_shelters_geojson, &resources, &conservation_layers);
    eprintln!("ogc collections: {}", ogc.iter().map(|c| format!("{}={}", c.id, c.features.len())).collect::<Vec<_>>().join(" "));
    App { points, grid, villages, villages_geojson, shelters_geojson, shelters, flood_shelters_geojson, flood_shelters, resources, conservation, conservation_layers, evac_maps_dir, ogc, alerts_cache: Mutex::new(None), pop_cache: Mutex::new(None), warn_cache: Mutex::new(None), radar_cache: Mutex::new(None), iow_cache: Mutex::new(HashMap::new()), rain_cache: Mutex::new(None), water_alerts_cache: Mutex::new(None) }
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


// ===== 民生示警公開資料平台（NCDR alerts）即時示警範圍 =====
// 公開 ATOM feed（免登入）：每則 entry 連到 CAP 檔；feed 回溯 7 天，
// 需自行篩生效中（expires > 現在、msgType 非 Cancel），並以 CAP references
// 排除已被新版 Update/Cancel 取代的舊示警。CAP area 多數只有鄉鎮 geocode
// 無 polygon，此時以該區村里界（簡化）組 MultiPolygon 呈現範圍；
// 有 polygon/circle 者用原始範圍，僅保留與桃園相關（areaDesc 含桃園
// 或範圍 bbox 與桃園 bbox 交集）者。
const ALERTS_FEED: &str = "https://alerts.ncdr.nat.gov.tw/RssAtomFeed.ashx";
const TAOYUAN_BBOX: [f64; 4] = [121.0, 24.7, 121.55, 25.2];

fn xml_unescape(s: &str) -> String {
    s.replace("<![CDATA[", "").replace("]]>", "")
        .replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"")
        .replace("&apos;", "'").replace("&amp;", "&")
}
fn tag_all(xml: &str, tag: &str) -> Vec<String> {
    let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
    let mut out = Vec::new(); let mut rest = xml;
    while let Some(i) = rest.find(&open) {
        let after = &rest[i + open.len()..];
        match after.find(&close) {
            Some(j) => { out.push(after[..j].to_string()); rest = &after[j + close.len()..]; }
            None => break,
        }
    }
    out
}
fn tag_text(xml: &str, tag: &str) -> String {
    tag_all(xml, tag).first().map(|t| xml_unescape(t.trim())).unwrap_or_default()
}
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    tw_data_utils::days_from_civil(y, m as u32, d as u32)
}
fn now_unix() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}
// feed expires 格式：2026/12/24 下午 08:18:40（台北時間）
fn parse_feed_time(s: &str) -> Option<i64> {
    let mut parts = s.split_whitespace();
    let date = parts.next()?; let ampm = parts.next()?; let time = parts.next()?;
    let d: Vec<i64> = date.split('/').filter_map(|x| x.parse().ok()).collect();
    let t: Vec<i64> = time.split(':').filter_map(|x| x.parse().ok()).collect();
    if d.len() != 3 || t.len() != 3 { return None; }
    let mut h = t[0];
    if ampm == "下午" && h < 12 { h += 12; }
    if ampm == "上午" && h == 12 { h = 0; }
    Some(days_from_civil(d[0], d[1], d[2]) * 86400 + h * 3600 + t[1] * 60 + t[2] - 8 * 3600)
}

async fn curl_text(url: &str) -> Option<String> {
    let out = tokio::process::Command::new("curl")
        .args(["-sL", "-m", "30", url]).output().await.ok()?;
    if out.stdout.is_empty() { return None; }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

async fn curl_bytes(url: &str) -> Option<Vec<u8>> {
    let out = tokio::process::Command::new("curl")
        .args(["-sL", "-m", "30", url]).output().await.ok()?;
    if out.stdout.is_empty() { return None; }
    Some(out.stdout)
}

// 防汛相關示警/警特報篩選（Frank 指定：只顯示降雨及颱風；
// 土石流、強風、低溫、地震、道路封閉、水庫放流等排除）
fn flood_related(name: &str) -> bool {
    ["颱風", "降雨", "豪雨", "大雨", "淹水", "雷雨"].iter().any(|k| name.contains(k))
}

fn district_geometry(app: &App, town: Option<&str>) -> serde_json::Value {
    let polys: Vec<_> = app.villages.iter()
        .filter(|v| town.map(|t| v.town == t).unwrap_or(true))
        .map(|v| {
            let mut ring = simplify(&v.ring, 0.0005);
            if ring.len() < 4 { ring = v.ring.clone(); }
            if ring.first() != ring.last() { if let Some(f) = ring.first().cloned() { ring.push(f); } }
            let coords: Vec<_> = ring.iter().map(|p| serde_json::json!([round5(p.0), round5(p.1)])).collect();
            serde_json::json!([coords])
        }).collect();
    serde_json::json!({"type": "MultiPolygon", "coordinates": polys})
}

async fn build_alerts_geojson(app: &App) -> Result<String, String> {
    let feed = curl_text(ALERTS_FEED).await.ok_or("alerts feed fetch failed")?;
    if !feed.contains("<entry>") && !feed.contains("<feed") {
        return Err("alerts feed unexpected response (rate limit?)".into());
    }
    let feed_updated = tag_text(&feed, "updated");
    let now = now_unix();
    // 生效中 entry（feed 回溯 7 天，多數已過期）
    let mut entries: Vec<(String, String, String)> = Vec::new(); // (id, cap_url, msgType)
    for e in tag_all(&feed, "entry") {
        let expires = parse_feed_time(&tag_text(&e, "cap:expires")).unwrap_or(0);
        if expires <= now { continue; }
        let href = e.split("href=\"").nth(1).and_then(|x| x.split('"').next()).unwrap_or("");
        if href.is_empty() { continue; }
        entries.push((tag_text(&e, "id"), href.to_string(), tag_text(&e, "cap:msgType")));
    }
    entries.truncate(80);
    // 抓 CAP；收集被 references 取代的舊 id（Update/Cancel 皆然）
    let mut caps: Vec<(String, String, String)> = Vec::new(); // (id, url, xml)
    let mut superseded: std::collections::HashSet<String> = Default::default();
    for (id, url, _msg) in &entries {
        if let Some(xml) = curl_text(url).await {
            for r in tag_text(&xml, "references").split_whitespace() {
                if let Some(rid) = r.split(',').nth(1) { superseded.insert(rid.to_string()); }
            }
            caps.push((id.clone(), url.clone(), xml));
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let mut features: Vec<serde_json::Value> = Vec::new();
    let mut active_alerts = 0usize;
    for (id, url, xml) in &caps {
        if superseded.contains(id) { continue; }
        if tag_text(xml, "msgType") == "Cancel" { continue; }
        let infos: Vec<String> = tag_all(xml, "info").into_iter()
            .filter(|info| flood_related(&tag_text(info, "event"))).collect();
        if infos.is_empty() { continue; }
        active_alerts += 1;
        for info in &infos {
            let event = tag_text(info, "event");
            let severity = tag_text(&info, "severity");
            let headline = tag_text(&info, "headline");
            let sender = tag_text(&info, "senderName");
            let effective = tag_text(&info, "effective");
            let expires = tag_text(&info, "expires");
            let web = tag_text(&info, "web");
            let description: String = tag_text(&info, "description").chars().take(300).collect();
            for area in tag_all(&info, "area") {
                let desc = tag_text(&area, "areaDesc");
                let polygon = tag_text(&area, "polygon");
                let circle = tag_text(&area, "circle");
                let (geometry, source): (serde_json::Value, &str) = if !polygon.is_empty() {
                    let ring: Vec<Pt> = polygon.split_whitespace().filter_map(|pair| {
                        let mut it = pair.split(',');
                        Some((it.next()?.parse::<f64>().ok()?, it.next()?.parse::<f64>().ok()?))
                    }).map(|(lat, lon)| (lon, lat)).collect();
                    if ring.len() < 3 || !bbox_overlap(bbox(&ring), TAOYUAN_BBOX) { continue; }
                    let mut coords: Vec<_> = ring.iter().map(|p| serde_json::json!([p.0, p.1])).collect();
                    if coords.first() != coords.last() { if let Some(f) = coords.first().cloned() { coords.push(f); } }
                    (serde_json::json!({"type": "Polygon", "coordinates": [coords]}), "polygon")
                } else if !circle.is_empty() {
                    let mut it = circle.split_whitespace();
                    let center = it.next().unwrap_or("");
                    let radius_km: f64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
                    let mut c = center.split(',');
                    let (Some(lat), Some(lon)) = (c.next().and_then(|x| x.parse::<f64>().ok()),
                                                  c.next().and_then(|x| x.parse::<f64>().ok())) else { continue };
                    if !bbox_overlap([lon - 0.1, lat - 0.1, lon + 0.1, lat + 0.1], TAOYUAN_BBOX)
                        && !desc.contains("桃園") { continue; }
                    if radius_km < 0.05 {
                        (serde_json::json!({"type": "Point", "coordinates": [lon, lat]}), "circle-point")
                    } else {
                        let ring = circle_ring(lon, lat, radius_km * 1000.0);
                        let mut coords: Vec<_> = ring.iter().map(|p| serde_json::json!([round5(p.0), round5(p.1)])).collect();
                        if let Some(f) = coords.first().cloned() { coords.push(f); }
                        (serde_json::json!({"type": "Polygon", "coordinates": [coords]}), "circle")
                    }
                } else if desc.contains("桃園") {
                    // geocode 鄉鎮：以村里界對應（桃園市XX區 -> 該區；桃園市 -> 全市）
                    let rest = desc.trim_start_matches("桃園市");
                    let town = app.villages.iter().map(|v| v.town.as_str())
                        .find(|t| rest.starts_with(t));
                    match town {
                        Some(t) => (district_geometry(app, Some(t)), "district-villages"),
                        None => (district_geometry(app, None), "city-villages"),
                    }
                } else { continue; };
                features.push(serde_json::json!({
                    "type": "Feature",
                    "properties": {
                        "event": event, "headline": headline, "sender": sender,
                        "severity": severity, "effective": effective, "expires": expires,
                        "area_desc": desc, "description": description, "web": web,
                        "cap_url": url, "geometry_source": source
                    },
                    "geometry": geometry
                }));
            }
        }
    }
    let message = if features.is_empty() {
        "目前無降雨/颱風示警".to_string()
    } else {
        format!("桃園降雨/颱風示警範圍 {} 筆（全國生效 {} 則）", features.len(), active_alerts)
    };
    Ok(serde_json::json!({
        "type": "FeatureCollection", "features": features,
        "updated_at": feed_updated, "active_alerts": active_alerts,
        "taoyuan_features": features.len(), "message": message,
        "source": "民生示警公開資料平台（NCDR）公開 ATOM feed + CAP"
    }).to_string())
}

async fn alerts_geojson(State(app): State<Arc<App>>) -> impl IntoResponse {
    {
        let cache = app.alerts_cache.lock().unwrap();
        if let Some((at, body)) = &*cache {
            if at.elapsed() < std::time::Duration::from_secs(600) {
                return ([(header::CONTENT_TYPE, "application/geo+json")], body.clone()).into_response();
            }
        }
    }
    match build_alerts_geojson(&app).await {
        Ok(body) => {
            *app.alerts_cache.lock().unwrap() = Some((Instant::now(), body.clone()));
            ([(header::CONTENT_TYPE, "application/geo+json")], body).into_response()
        }
        Err(e) => {
            // 抓取失敗時回舊快取（若有），避免圖層空白
            let cache = app.alerts_cache.lock().unwrap();
            if let Some((_, body)) = &*cache {
                return ([(header::CONTENT_TYPE, "application/geo+json")], body.clone()).into_response();
            }
            (StatusCode::BAD_GATEWAY,
             Json(serde_json::json!({"detail": e}))).into_response()
        }
    }
}


// ===== CWA 進階預報：鄉鎮降雨機率 + 天氣警特報 =====
// 鄉鎮降雨機率：F-D0047-005（桃園市未來3天，3小時）/ F-D0047-007（未來1週，12小時），
// 以該區村里界組 MultiPolygon 著色。警特報：W-C0033-002（特報全文+影響地區）為主、
// W-C0033-001（縣市警特報清單）為輔，範圍為全市。服務端快取 30 分鐘。
// 註：CWA 無公開 QPF 雨量格點（F-B0046 僅 001 未來1小時），鄉鎮預報僅降雨機率。
fn cwa_key() -> Result<String, String> {
    std::env::var("CWA_AUTH_CODE").map_err(|_| "CWA_AUTH_CODE not set".to_string())
}

async fn build_pop_geojson(app: &App, range: &str) -> Result<String, String> {
    let (ds, element) = if range == "week" {
        ("F-D0047-007", "12小時降雨機率")
    } else {
        ("F-D0047-005", "3小時降雨機率")
    };
    let url = format!("https://opendata.cwa.gov.tw/api/v1/rest/datastore/{ds}?Authorization={}&format=JSON", cwa_key()?);
    let text = curl_text(&url).await.ok_or("CWA PoP fetch failed")?;
    let d: serde_json::Value = serde_json::from_str(&text).map_err(|_| "CWA PoP parse failed")?;
    let locations = d["records"]["Locations"][0]["Location"].as_array().cloned().unwrap_or_default();
    if locations.is_empty() { return Err("CWA PoP empty response".into()); }
    let mut periods: Vec<serde_json::Value> = Vec::new();
    let mut features: Vec<serde_json::Value> = Vec::new();
    for loc in &locations {
        let name = loc["LocationName"].as_str().unwrap_or("");
        let mut pops: Vec<serde_json::Value> = Vec::new();
        for el in loc["WeatherElement"].as_array().cloned().unwrap_or_default() {
            if !el["ElementName"].as_str().unwrap_or("").contains("降雨機率") { continue; }
            let times = el["Time"].as_array().cloned().unwrap_or_default();
            if periods.is_empty() {
                periods = times.iter().map(|t| serde_json::json!(
                    {"start": t["StartTime"], "end": t["EndTime"]})).collect();
            }
            pops = times.iter().map(|t| {
                let v = t["ElementValue"][0]["ProbabilityOfPrecipitation"].as_str()
                    .and_then(|s| s.parse::<f64>().ok());
                serde_json::json!(v)
            }).collect();
        }
        features.push(serde_json::json!({
            "type": "Feature",
            "properties": {"district": name, "pop": pops},
            "geometry": district_geometry(app, Some(name))
        }));
    }
    Ok(serde_json::json!({
        "type": "FeatureCollection", "features": features,
        "dataset": ds, "element": element, "periods": periods,
        "fetched_at_unix": now_unix(),
        "source": "中央氣象署鄉鎮天氣預報（桃園市）"
    }).to_string())
}

#[derive(Deserialize)]
struct PopQuery { range: Option<String> }

async fn pop_geojson(State(app): State<Arc<App>>, Query(q): Query<PopQuery>) -> impl IntoResponse {
    let range = if q.range.as_deref() == Some("week") { "week" } else { "3d" }.to_string();
    {
        let cache = app.pop_cache.lock().unwrap();
        if let Some((at, r, body)) = &*cache {
            if *r == range && at.elapsed() < std::time::Duration::from_secs(1800) {
                return ([(header::CONTENT_TYPE, "application/geo+json")], body.clone()).into_response();
            }
        }
    }
    match build_pop_geojson(&app, &range).await {
        Ok(body) => {
            *app.pop_cache.lock().unwrap() = Some((Instant::now(), range, body.clone()));
            ([(header::CONTENT_TYPE, "application/geo+json")], body).into_response()
        }
        Err(e) => {
            let cache = app.pop_cache.lock().unwrap();
            if let Some((_, r, body)) = &*cache {
                if *r == range {
                    return ([(header::CONTENT_TYPE, "application/geo+json")], body.clone()).into_response();
                }
            }
            (StatusCode::BAD_GATEWAY, Json(serde_json::json!({"detail": e}))).into_response()
        }
    }
}

async fn build_warnings_geojson(app: &App) -> Result<String, String> {
    let key = cwa_key()?;
    let mut features: Vec<serde_json::Value> = Vec::new();
    // W-C0033-002：特報全文，篩影響地區含桃園市
    let url2 = format!("https://opendata.cwa.gov.tw/api/v1/rest/datastore/W-C0033-002?Authorization={key}&format=JSON");
    if let Some(text) = curl_text(&url2).await {
        if let Ok(d) = serde_json::from_str::<serde_json::Value>(&text) {
            for r in d["records"]["record"].as_array().cloned().unwrap_or_default() {
                let (mut phenomena, mut significance, mut affects) = (String::new(), String::new(), false);
                for h in r["hazardConditions"]["hazards"]["hazard"].as_array().cloned().unwrap_or_default() {
                    if let Some(v)=h["info"]["phenomena"].as_str() { phenomena=v.to_string(); }
                    if let Some(v)=h["info"]["significance"].as_str() { significance=v.to_string(); }
                    for l in h["info"]["affectedAreas"]["location"].as_array().cloned().unwrap_or_default() {
                        if l["locationName"].as_str() == Some("桃園市") { affects = true; }
                    }
                }
                if !affects || !flood_related(&phenomena) { continue; }
                let info = &r["datasetInfo"];
                features.push(serde_json::json!({
                    "type": "Feature",
                    "properties": {
                        "phenomena": phenomena, "significance": significance,
                        "description": info["datasetDescription"],
                        "issue_time": info["issueTime"],
                        "start_time": info["validTime"]["startTime"],
                        "end_time": info["validTime"]["endTime"],
                        "text": r["contents"]["content"]["contentText"].as_str().unwrap_or("").trim(),
                        "dataset": "W-C0033-002"
                    },
                    "geometry": district_geometry(app, None)
                }));
            }
        }
    }
    // W-C0033-001：縣市警特報清單（002 無桃園特報時補齊，如警報類）
    if features.is_empty() {
        let url1 = format!("https://opendata.cwa.gov.tw/api/v1/rest/datastore/W-C0033-001?Authorization={key}&format=JSON");
        if let Some(text) = curl_text(&url1).await {
            if let Ok(d) = serde_json::from_str::<serde_json::Value>(&text) {
                for loc in d["records"]["location"].as_array().cloned().unwrap_or_default() {
                    if loc["locationName"].as_str() != Some("桃園市") { continue; }
                    for h in loc["hazardConditions"]["hazards"].as_array().cloned().unwrap_or_default() {
                        if !flood_related(h["info"]["phenomena"].as_str().unwrap_or("")) { continue; }
                        features.push(serde_json::json!({
                            "type": "Feature",
                            "properties": {
                                "phenomena": h["info"]["phenomena"],
                                "significance": h["info"]["significance"],
                                "description": format!("{}{}",
                                    h["info"]["phenomena"].as_str().unwrap_or(""),
                                    h["info"]["significance"].as_str().unwrap_or("")),
                                "issue_time": "",
                                "start_time": h["validTime"]["startTime"],
                                "end_time": h["validTime"]["endTime"],
                                "text": "", "dataset": "W-C0033-001"
                            },
                            "geometry": district_geometry(app, None)
                        }));
                    }
                }
            }
        }
    }
    let message = if features.is_empty() {
        "桃園市目前無颱風/降雨警特報".to_string()
    } else {
        let names: Vec<String> = features.iter().map(|f| format!("{}{}",
            f["properties"]["phenomena"].as_str().unwrap_or(""),
            f["properties"]["significance"].as_str().unwrap_or(""))).collect();
        format!("桃園市生效警特報 {} 則：{}", features.len(), names.join("、"))
    };
    Ok(serde_json::json!({
        "type": "FeatureCollection", "features": features,
        "message": message, "fetched_at_unix": now_unix(),
        "source": "中央氣象署天氣警特報（W-C0033-001/002），範圍為全市"
    }).to_string())
}

async fn cwa_warnings_geojson(State(app): State<Arc<App>>) -> impl IntoResponse {
    {
        let cache = app.warn_cache.lock().unwrap();
        if let Some((at, body)) = &*cache {
            if at.elapsed() < std::time::Duration::from_secs(1800) {
                return ([(header::CONTENT_TYPE, "application/geo+json")], body.clone()).into_response();
            }
        }
    }
    match build_warnings_geojson(&app).await {
        Ok(body) => {
            *app.warn_cache.lock().unwrap() = Some((Instant::now(), body.clone()));
            ([(header::CONTENT_TYPE, "application/geo+json")], body).into_response()
        }
        Err(e) => {
            let cache = app.warn_cache.lock().unwrap();
            if let Some((_, body)) = &*cache {
                return ([(header::CONTENT_TYPE, "application/geo+json")], body.clone()).into_response();
            }
            (StatusCode::BAD_GATEWAY, Json(serde_json::json!({"detail": e}))).into_response()
        }
    }
}

// ===== 雷達回波（CWA O-A0058-005 較大範圍透明圖層）=====
// 官方範圍：經度 115.00–126.50、緯度 17.75–29.25，3600x3600 等經緯度線性格網
// （格線實測間距 313px=1°，直線 118–125°E、橫線 21–27°N 吻合）。
// MapLibre GL JS imageOverlay 以 Web Mercator 拉伸，直接疊加緯度誤差約 0.12°，
// 故服務端逐列重投影至 Mercator 後再提供，前端 bounds 不變。
const RADAR_URL: &str = "https://cwaopendata.s3.ap-northeast-1.amazonaws.com/Observation/O-A0058-005.png";
const RADAR_LAT: (f64, f64) = (17.75, 29.25); // (南, 北)

fn warp_radar_mercator(png: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(png).map_err(|e| e.to_string())?.to_rgba8();
    let (w, h) = img.dimensions();
    let merc = |lat: f64| (std::f64::consts::FRAC_PI_4 + lat.to_radians() / 2.0).tan().ln();
    let (my_top, my_bot) = (merc(RADAR_LAT.1), merc(RADAR_LAT.0));
    let mut out = image::RgbaImage::new(w, h);
    for y in 0..h {
        let f = (y as f64 + 0.5) / h as f64;
        let my = my_top - f * (my_top - my_bot);
        let lat = (2.0 * my.exp().atan() - std::f64::consts::FRAC_PI_2).to_degrees();
        let sy = (((RADAR_LAT.1 - lat) / (RADAR_LAT.1 - RADAR_LAT.0)) * h as f64 - 0.5)
            .round().clamp(0.0, (h - 1) as f64) as u32;
        for x in 0..w { out.put_pixel(x, y, *img.get_pixel(x, sy)); }
    }
    let mut buf = std::io::Cursor::new(Vec::new());
    out.write_to(&mut buf, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(buf.into_inner())
}

async fn radar_png(State(app): State<Arc<App>>) -> impl IntoResponse {
    {
        let cache = app.radar_cache.lock().unwrap();
        if let Some((at, body)) = &*cache {
            if at.elapsed() < std::time::Duration::from_secs(300) {
                return ([(header::CONTENT_TYPE, "image/png")], body.clone()).into_response();
            }
        }
    }
    let fetched = curl_bytes(RADAR_URL).await
        .ok_or_else(|| "radar fetch failed".to_string())
        .and_then(|raw| warp_radar_mercator(&raw));
    match fetched {
        Ok(body) => {
            *app.radar_cache.lock().unwrap() = Some((Instant::now(), body.clone()));
            ([(header::CONTENT_TYPE, "image/png")], body).into_response()
        }
        Err(e) => {
            let cache = app.radar_cache.lock().unwrap();
            if let Some((_, body)) = &*cache {
                return ([(header::CONTENT_TYPE, "image/png")], body.clone()).into_response();
            }
            (StatusCode::BAD_GATEWAY,
             Json(serde_json::json!({"detail": e}))).into_response()
        }
    }
}

async fn index() -> Html<&'static str> { Html(include_str!("index.html")) }
async fn villages_geojson(State(app): State<Arc<App>>) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "application/geo+json")], app.villages_geojson.clone())
}
async fn shelters_geojson(State(app): State<Arc<App>>) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "application/geo+json")], app.shelters_geojson.clone())
}
// 水災避難據點（保全計畫附錄8，295處）：properties 含名稱/區里/地址/容納人數/
// 來源/是否亦在社會局避難所名單（in_social_shelters）/定位方式與精度；
// 無法定位者 geometry 為 null，頂層 counts/unlocated 列明筆數與清單
async fn flood_shelters_geojson(State(app): State<Arc<App>>) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "application/geo+json")], app.flood_shelters_geojson.clone())
}
#[derive(Deserialize)]
struct ResourcesQuery { category: Option<String> }
// 救災資源點位：?category=fire|police|hospital|welfare|gate 篩選，省略回全部；附 counts 各類筆數
async fn resources_geojson(State(app): State<Arc<App>>, Query(q): Query<ResourcesQuery>) -> impl IntoResponse {
    let mut counts = serde_json::Map::new();
    for f in &app.resources {
        if let Some(c) = f["properties"]["category"].as_str() {
            let e = counts.entry(c.to_string()).or_insert_with(|| serde_json::json!(0));
            *e = serde_json::json!(e.as_i64().unwrap_or(0) + 1);
        }
    }
    let features: Vec<_> = app.resources.iter()
        .filter(|f| q.category.as_deref()
            .map_or(true, |c| f["properties"]["category"].as_str() == Some(c)))
        .cloned().collect();
    let body = serde_json::json!({"type":"FeatureCollection","features":features,
        "counts": counts}).to_string();
    ([(header::CONTENT_TYPE, "application/geo+json")], body)
}
#[derive(Deserialize)]
struct ConservationLayerQuery { layer: Option<String> }
// 保全計畫圖層：?layer=villages（保全里界著色）|hotspots（防汛熱點）|flood（重大淹水地區）|pumps（抽水機預佈）|water-stations（附錄11水位站及警戒水位）
async fn conservation_layer(State(app): State<Arc<App>>, Query(q): Query<ConservationLayerQuery>) -> impl IntoResponse {
    let layer = q.layer.as_deref().unwrap_or("villages");
    match app.conservation_layers.get(layer) {
        Some(body) => ([(header::CONTENT_TYPE, "application/geo+json")], body.clone()).into_response(),
        None => err("layer 須為 villages|hotspots|flood|pumps|water-stations").into_response(),
    }
}
#[derive(Deserialize)]
struct ConservationSearchQuery { q: Option<String>, limit: Option<usize> }
// 保全計畫關鍵字快速查詢：區/里/避難處所/熱點/淹水地點/抽水機預佈地點子字串比對（空白分隔多關鍵字 AND）
// 回傳含定位座標（lon/lat 可能為 null=無法定位，僅查詢呈現）與 locate_method；不含任何個人資料欄位
async fn conservation_search(State(app): State<Arc<App>>, Query(q): Query<ConservationSearchQuery>) -> Json<serde_json::Value> {
    let query = q.q.unwrap_or_default();
    let tokens: Vec<&str> = query.split_whitespace().collect();
    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    let counts = app.conservation["counts"].clone();
    if tokens.is_empty() {
        return Json(serde_json::json!({"query":query,"total":0,"results":[],"counts":counts,
            "source":app.conservation["source"].clone()}));
    }
    let mut results: Vec<(i64, serde_json::Value)> = Vec::new();
    let mut scan = |kind: &str, field: &str, label: &dyn Fn(&serde_json::Value) -> String,
                    text: &dyn Fn(&serde_json::Value) -> String| {
        if let Some(items) = app.conservation[field].as_array() {
            for it in items {
                let hay = text(it);
                if tokens.iter().all(|t| hay.contains(t)) {
                    let mut r = it.clone();
                    if let Some(o) = r.as_object_mut() {
                        o.insert("type".to_string(), serde_json::json!(kind));
                        o.insert("label".to_string(), serde_json::json!(label(it)));
                    }
                    // 標籤開頭命中者優先，其次保全地區
                    let rank = if label(it).starts_with(tokens[0]) { 0 } else { 1 };
                    results.push((rank, r));
                }
            }
        }
    };
    let s = |v: &serde_json::Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    scan("conservation", "conservation",
        &|it| s(it, "area_text"),
        &|it| format!("{}{}{}{}{}", s(it, "district"), s(it, "area_text"), s(it, "shelter"), s(it, "shelter_address"),
                      it["villages"].as_array().map(|a| a.iter().filter_map(|v| v.as_str()).collect::<String>()).unwrap_or_default()));
    scan("hotspot", "hotspots",
        &|it| format!("{}{}", s(it, "district"), s(it, "location")),
        &|it| format!("{}{}{}{}", s(it, "district"), s(it, "location"), s(it, "cause"), s(it, "countermeasure")));
    scan("flood", "flood_history",
        &|it| format!("{}{}", s(it, "district"), s(it, "location")),
        &|it| format!("{}{}{}{}", s(it, "district"), s(it, "location"), s(it, "cause"), s(it, "countermeasure")));
    scan("pump", "pumps",
        &|it| format!("抽水機預佈 {}", s(it, "location")),
        &|it| format!("{}{}{}{}", s(it, "district"), s(it, "area_text"), s(it, "size"), s(it, "location")));
    results.sort_by_key(|(rank, _)| *rank);
    let total = results.len();
    let results: Vec<_> = results.into_iter().take(limit).map(|(_, r)| r).collect();
    Json(serde_json::json!({"query":query,"total":total,"results":results,"counts":counts,
        "source":app.conservation["source"].clone()}))
}
#[derive(Deserialize)]
struct EvacMapsQuery { q: Option<String> }
// 附錄7 疏散避難圖清單：鄉鎮市級（12區）+ 各里簡介圖（12里）；?q= 區/里關鍵字篩選（空白分隔 AND）
async fn evac_maps_list(State(app): State<Arc<App>>, Query(q): Query<EvacMapsQuery>) -> Json<serde_json::Value> {
    let query = q.q.unwrap_or_default();
    let tokens: Vec<&str> = query.split_whitespace().collect();
    let maps: Vec<_> = app.conservation["evac_maps"].as_array().cloned().unwrap_or_default()
        .into_iter()
        .filter(|m| {
            let hay = format!("{}{}{}", m["district"].as_str().unwrap_or(""),
                              m["village"].as_str().unwrap_or(""), m["title"].as_str().unwrap_or(""));
            tokens.iter().all(|t| hay.contains(t))
        })
        .map(|mut m| {
            let id = m["id"].as_str().unwrap_or("").to_string();
            if let Some(o) = m.as_object_mut() {
                o.insert("url".to_string(), serde_json::json!(format!("/api/evac-maps/{id}.png")));
                o.insert("download_url".to_string(),
                         serde_json::json!(format!("/api/evac-maps/{id}.png?download=1")));
            }
            m
        }).collect();
    Json(serde_json::json!({"query":query,"total":maps.len(),"maps":maps,
        "source":app.conservation["source"].clone()}))
}
#[derive(Deserialize)]
struct EvacMapFileQuery { download: Option<String> }
// 附錄7 疏散避難圖圖檔：id 須在索引內（防路徑穿越），?download=1 以附件下載（中文檔名）
async fn evac_map_file(State(app): State<Arc<App>>, Path(id): Path<String>,
                       Query(q): Query<EvacMapFileQuery>) -> impl IntoResponse {
    let id = id.strip_suffix(".png").unwrap_or(&id);
    let entry = app.conservation["evac_maps"].as_array().cloned().unwrap_or_default()
        .into_iter().find(|m| m["id"].as_str() == Some(id));
    let Some(entry) = entry else {
        return (StatusCode::NOT_FOUND, "evac map not found").into_response();
    };
    let file = entry["file"].as_str().unwrap_or("");
    if file.contains('/') || file.contains("..") {
        return (StatusCode::BAD_REQUEST, "invalid file").into_response();
    }
    match std::fs::read(format!("{}/{file}", app.evac_maps_dir)) {
        Ok(bytes) => {
            let mut headers = axum::http::HeaderMap::new();
            headers.insert(header::CONTENT_TYPE, "image/png".parse().unwrap());
            if q.download.as_deref() == Some("1") {
                // RFC 5987 中文檔名
                let encoded: String = file.bytes().map(|b| {
                    if b.is_ascii_alphanumeric() || b"-._".contains(&b) { (b as char).to_string() }
                    else { format!("%{b:02X}") }
                }).collect();
                headers.insert(header::CONTENT_DISPOSITION,
                               format!("attachment; filename*=UTF-8''{encoded}").parse().unwrap());
            }
            (headers, bytes).into_response()
        }
        Err(_) => (StatusCode::NOT_FOUND,
                   "圖檔不存在，請先執行 data/build_conservation.py 擷取附錄7避難圖").into_response(),
    }
}
// 附錄11 水災應變水位站及警戒水位圖層（同 conservation layers water-stations，獨立路徑便於介接）
async fn water_stations_geojson(State(app): State<Arc<App>>) -> impl IntoResponse {
    match app.conservation_layers.get("water-stations") {
        Some(body) => ([(header::CONTENT_TYPE, "application/geo+json")], body.clone()).into_response(),
        None => err("water stations not loaded").into_response(),
    }
}


// ===== 水利署 IoW 水資源物聯網圖層 =====
// iot.wra.gov.tw 水文開放資料 API v2。2026-12-24 實測（桃園市）：
// 河川/區排水位站 128 站、閘門 5 站、地下水位 43 站免驗證且時間戳即時；
// 都市淹水感知器（uswg）與集水區雨量（precipitation）回 401，需會員驗證，待申請；
// 堤防結構安全/沖刷深度/揚塵桃園無測站；累計流量為事業放流累計，非防汛圖層不納入；
// 二維淹水圖層資料停 2023-08 且為中部範圍，不呈現；民生公共物聯網 STA 無法連線（服務結束）。
// 服務端快取 10 分鐘；抓取失敗回舊快取。
async fn build_iow_geojson(kind: &str) -> Result<String, String> {
    let (ep, label) = match kind {
        "river" => ("river", "河川/區排水位站"),
        "watergate" => ("watergate", "閘門"),
        "groundwater" => ("groundwaterlevel", "地下水位"),
        _ => return Err("unknown iow kind".into()),
    };
    let url = format!("https://iot.wra.gov.tw/{ep}/stations?countyName=%E6%A1%83%E5%9C%92%E5%B8%82");
    let text = curl_text(&url).await.ok_or("IoW fetch failed")?;
    let arr: Vec<serde_json::Value> = serde_json::from_str(&text)
        .map_err(|_| "IoW response not station list".to_string())?;
    let mut features = Vec::new();
    let mut latest = String::new();
    let mut fresh = 0usize;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    for st in &arr {
        let (Some(lat), Some(lon)) = (st["Latitude"].as_f64(), st["Longtiude"].as_f64()) else { continue };
        let mut meas = Vec::new();
        let mut st_latest = String::new();
        for m in st["Measurements"].as_array().cloned().unwrap_or_default() {
            let ts = m["TimeStamp"].as_str().unwrap_or("").to_string();
            if ts.starts_with("0001") { continue; }
            if ts > st_latest { st_latest = ts.clone(); }
            meas.push(serde_json::json!({
                "name": m["Name"], "value": m["Value"],
                "unit": m["SIUnit"], "timestamp": ts,
            }));
        }
        if st_latest > latest { latest = st_latest.clone(); }
        // 新鮮度：最新測值在 1 小時內（ISO8601 +08:00 以字串轉 epoch 近似比較）
        let fresh_st = parse_iso8601_epoch(&st_latest)
            .map(|e| now - e < 3600 && e - now < 3600).unwrap_or(false);
        if fresh_st { fresh += 1; }
        features.push(serde_json::json!({
            "type": "Feature",
            "geometry": {"type": "Point", "coordinates": [lon, lat]},
            "properties": {
                "name": st["Name"], "station_id": st["StationId"],
                "town": st["TownName"], "basin": st["BasinName"],
                "admin": st["AdminName"], "measurements": meas,
                "latest_timestamp": st_latest, "fresh": fresh_st,
            }
        }));
    }
    let total = features.len();
    Ok(serde_json::json!({
        "type": "FeatureCollection", "features": features,
        "kind": kind, "label": label, "total": total, "fresh_1h": fresh,
        "latest_timestamp": latest,
        "source": "經濟部水利署水資源物聯網 IoW（iot.wra.gov.tw）水文開放資料 API v2",
        "message": format!("{label} {total} 站（1 小時內有測值 {fresh} 站），最新測值 {latest}"),
    }).to_string())
}

// ISO8601 "2026-12-24T23:00:00+08:00" -> epoch 秒（僅供新鮮度判斷）
fn parse_iso8601_epoch(s: &str) -> Option<i64> {
    let d: Vec<i64> = s.get(0..10)?.split('-').filter_map(|x| x.parse().ok()).collect();
    let t: Vec<i64> = s.get(11..19)?.split(':').filter_map(|x| x.parse().ok()).collect();
    if d.len() != 3 || t.len() != 3 { return None; }
    Some(days_from_civil(d[0], d[1], d[2]) * 86400 + t[0] * 3600 + t[1] * 60 + t[2] - 8 * 3600)
}

// IoW 快取共用：10 分鐘內回快取；抓取失敗回舊快取（若有）
async fn iow_body_cached(app: &App, kind: &str) -> Result<String, String> {
    {
        let cache = app.iow_cache.lock().unwrap();
        if let Some((at, body)) = cache.get(kind) {
            if at.elapsed() < std::time::Duration::from_secs(600) {
                return Ok(body.clone());
            }
        }
    }
    match build_iow_geojson(kind).await {
        Ok(body) => {
            app.iow_cache.lock().unwrap().insert(kind.to_string(), (Instant::now(), body.clone()));
            Ok(body)
        }
        Err(e) => {
            let cache = app.iow_cache.lock().unwrap();
            if let Some((_, body)) = cache.get(kind) {
                return Ok(body.clone());
            }
            Err(e)
        }
    }
}

async fn iow_geojson(State(app): State<Arc<App>>, Path(kind): Path<String>) -> impl IntoResponse {
    let kind = kind.strip_suffix(".geojson").unwrap_or(&kind).to_string();
    match iow_body_cached(&app, &kind).await {
        Ok(body) => ([(header::CONTENT_TYPE, "application/geo+json")], body).into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, Json(serde_json::json!({"detail": e}))).into_response(),
    }
}

// ===== CWA 自動雨量站即時雨量（O-A0002-001）=====
// 篩桃園市站，WGS84 座標，含 10 分鐘/1/3/6/12/24 小時累積雨量；
// 負值（如 -99 無資料）轉 null。服務端快取 10 分鐘，抓取失敗回舊快取。
fn cwa_num(v: &serde_json::Value) -> Option<f64> {
    let x = v.as_str().and_then(|t| t.trim().parse::<f64>().ok())
        .or_else(|| v.as_f64())?;
    if x < 0.0 { None } else { Some(x) }
}

async fn build_rain_geojson() -> Result<String, String> {
    let url = format!("https://opendata.cwa.gov.tw/api/v1/rest/datastore/O-A0002-001?Authorization={}&format=JSON", cwa_key()?);
    let text = curl_text(&url).await.ok_or("CWA rain fetch failed")?;
    let d: serde_json::Value = serde_json::from_str(&text).map_err(|_| "CWA rain parse failed")?;
    let stations = d["records"]["Station"].as_array().ok_or("CWA rain empty response")?;
    let mut features = Vec::new();
    let mut latest = String::new();
    let mut max1h: Option<(f64, String, String)> = None; // (mm, 站名, 區)
    for st in stations {
        let geo = &st["GeoInfo"];
        if geo["CountyName"].as_str() != Some("桃園市") { continue; }
        let coord = geo["Coordinates"].as_array()
            .and_then(|a| a.iter().find(|c| c["CoordinateName"].as_str() == Some("WGS84")));
        let (Some(lon), Some(lat)) = (
            coord.and_then(|c| cwa_num(&c["StationLongitude"])),
            coord.and_then(|c| cwa_num(&c["StationLatitude"])),
        ) else { continue };
        let re = &st["RainfallElement"];
        let rain = |k: &str| cwa_num(&re[k]["Precipitation"]);
        let obs = st["ObsTime"]["DateTime"].as_str().unwrap_or("").to_string();
        if obs > latest { latest = obs.clone(); }
        let name = st["StationName"].as_str().unwrap_or("").to_string();
        let town = geo["TownName"].as_str().unwrap_or("").to_string();
        if let Some(v) = rain("Past1hr") {
            if max1h.as_ref().map(|m| v > m.0).unwrap_or(true) {
                max1h = Some((v, name.clone(), town.clone()));
            }
        }
        features.push(serde_json::json!({
            "type": "Feature",
            "geometry": {"type": "Point", "coordinates": [lon, lat]},
            "properties": {
                "name": name, "station_id": st["StationId"], "district": town,
                "maintainer": st["Maintainer"],
                "altitude_m": cwa_num(&geo["StationAltitude"]),
                "obs_time": obs,
                "rain_now_mm": rain("Now"),
                "rain_10min_mm": rain("Past10Min"),
                "rain_1h_mm": rain("Past1hr"),
                "rain_3h_mm": rain("Past3hr"),
                "rain_6h_mm": rain("Past6Hr"),
                "rain_12h_mm": rain("Past12hr"),
                "rain_24h_mm": rain("Past24hr"),
            }
        }));
    }
    if features.is_empty() { return Err("CWA rain: no Taoyuan stations".into()); }
    let total = features.len();
    let (max_v, max_name, max_town) = max1h.unwrap_or((0.0, String::new(), String::new()));
    Ok(serde_json::json!({
        "type": "FeatureCollection", "features": features,
        "total": total, "latest_obs_time": latest,
        "max_rain_1h": {"station": max_name, "district": max_town, "mm": max_v},
        "source": "中央氣象署自動雨量站即時資料 O-A0002-001",
        "message": if max_v > 0.0 {
            format!("雨量站 {total} 站（桃園市），最新觀測 {latest}，最大1小時累積 {max_name}（{max_town}）{max_v} mm")
        } else {
            format!("雨量站 {total} 站（桃園市），最新觀測 {latest}，最大1小時累積 0 mm")
        },
    }).to_string())
}

async fn rain_stations_geojson(State(app): State<Arc<App>>) -> impl IntoResponse {
    {
        let cache = app.rain_cache.lock().unwrap();
        if let Some((at, body)) = &*cache {
            if at.elapsed() < std::time::Duration::from_secs(600) {
                return ([(header::CONTENT_TYPE, "application/geo+json")], body.clone()).into_response();
            }
        }
    }
    match build_rain_geojson().await {
        Ok(body) => {
            *app.rain_cache.lock().unwrap() = Some((Instant::now(), body.clone()));
            ([(header::CONTENT_TYPE, "application/geo+json")], body).into_response()
        }
        Err(e) => {
            let cache = app.rain_cache.lock().unwrap();
            if let Some((_, body)) = &*cache {
                return ([(header::CONTENT_TYPE, "application/geo+json")], body.clone()).into_response();
            }
            (StatusCode::BAD_GATEWAY, Json(serde_json::json!({"detail": e}))).into_response()
        }
    }
}

// ===== 水位警戒判讀：IoW 即時水位 vs 附錄11 一/二級警戒水位 =====
// 配對方法：站名正規化（去空白、去尾字「站」）完全一致優先，其次座標距離 <=100m；
// 同一 IoW 站只配一個附錄11 站（名稱一致者先配，其餘依距離近者先配）。
// 基準一致性檢查（重要）：附錄11 警戒值多為絕對高程（公尺，8~241），
// 滯洪池/區排站則為水深尺度（<=4.62，與 >=8.29 之間有明顯間隔）；
// IoW 桃園市府站即時值多為相對水深（0~2m），農田水利署埤塘站為絕對高程。
// 兩者尺度不一致時直接比對會永遠不超限、造成假安全，故標記「無法判讀」不計入正常：
//   - 警戒值 <=5（水深尺度）：與同站 IoW 水深直接比對；
//   - 警戒值 >5（高程尺度）：僅當 IoW 值 >5（絕對高程型測站）才比對，否則無法判讀。
// 測值逾 2 小時標記 stale（仍列出超警戒，但註明時間）。
fn norm_station_name(s: &str) -> String {
    let t: String = s.chars().filter(|c| !c.is_whitespace() && *c != '\u{3000}').collect();
    t.strip_suffix('站').unwrap_or(&t).to_string()
}

fn station_impact(app: &App, lon: f64, lat: f64) -> serde_json::Value {
    // 所在里（點在里界內）+ 該里保全戶數/人數（表2-1 聚合）+ 半徑1km 人口/門牌
    let village = app.villages.iter()
        .find(|v| lon >= v.bbox[0] && lon <= v.bbox[2] && lat >= v.bbox[1] && lat <= v.bbox[3]
            && pip((lon, lat), &v.ring));
    let (mut cons_households, mut cons_people) = (0i64, 0i64);
    if let Some(v) = village {
        if let Some(items) = app.conservation["conservation"].as_array() {
            for c in items {
                if c["district"].as_str() != Some(v.town.as_str()) { continue; }
                let hit = c["villages"].as_array()
                    .map(|a| a.iter().any(|x| x.as_str() == Some(v.name.as_str())))
                    .unwrap_or(false);
                if hit {
                    cons_households += c["households"].as_i64().unwrap_or(0);
                    cons_people += c["people"].as_i64().unwrap_or(0);
                }
            }
        }
    }
    let ring = circle_ring(lon, lat, 1000.0);
    serde_json::json!({
        "village_district": village.map(|v| v.town.clone()),
        "village": village.map(|v| v.name.clone()),
        "village_population": village.map(|v| v.pop),
        "conservation_households": cons_households,
        "conservation_people": cons_people,
        "radius_1km_population": app.population_polygon(&ring, 0.2),
        "radius_1km_households": app.households_point(lon, lat, 1000.0),
        "method": "所在里保全人數（表2-1依里聚合）＋半徑1km人口（村里交集>=20%整里計入）/門牌點數，粗估",
    })
}

async fn build_water_alerts(app: &App) -> Result<String, String> {
    let iow_text = iow_body_cached(app, "river").await?;
    let iow: serde_json::Value = serde_json::from_str(&iow_text).map_err(|_| "IoW parse failed")?;
    let iow_feats = iow["features"].as_array().cloned().unwrap_or_default();
    let appendix = app.conservation["water_stations"].as_array().cloned().unwrap_or_default();
    let now = now_unix();

    // IoW 站整理：名稱/座標/水位測值（優先「水位」，其次含水位者；同名取最新）
    struct IowSt { name: String, lon: f64, lat: f64, value: Option<f64>, ts: String }
    let mut iow_sts: Vec<IowSt> = Vec::new();
    for f in &iow_feats {
        let coords = f["geometry"]["coordinates"].as_array();
        let (Some(lon), Some(lat)) = (
            coords.and_then(|c| c.first()).and_then(|v| v.as_f64()),
            coords.and_then(|c| c.get(1)).and_then(|v| v.as_f64()),
        ) else { continue };
        let mut best: Option<(bool, String, f64)> = None; // (是否恰為水位, 時間, 值)
        for m in f["properties"]["measurements"].as_array().cloned().unwrap_or_default() {
            let mname = m["name"].as_str().unwrap_or("");
            if !mname.contains("水位") { continue; }
            let (Some(v), ts) = (m["value"].as_f64(), m["timestamp"].as_str().unwrap_or("").to_string()) else { continue };
            let cand = (mname == "水位", ts, v);
            if best.as_ref().map(|b| (cand.0, &cand.1) > (b.0, &b.1)).unwrap_or(true) { best = Some(cand); }
        }
        iow_sts.push(IowSt {
            name: f["properties"]["name"].as_str().unwrap_or("").to_string(),
            lon, lat,
            value: best.as_ref().map(|b| b.2),
            ts: best.map(|b| b.1).unwrap_or_default(),
        });
    }

    // 配對候選：(附錄索引, IoW索引, 距離m, 名稱一致)
    let mut cands: Vec<(usize, usize, f64, bool)> = Vec::new();
    for (ai, a) in appendix.iter().enumerate() {
        let (Some(alon), Some(alat)) = (a["lon"].as_f64(), a["lat"].as_f64()) else { continue };
        let aname = norm_station_name(a["name"].as_str().unwrap_or(""));
        for (ii, st) in iow_sts.iter().enumerate() {
            let dx = (st.lon - alon) * MX; let dy = (st.lat - alat) * MY;
            let dist = (dx * dx + dy * dy).sqrt();
            let name_eq = !aname.is_empty() && aname == norm_station_name(&st.name);
            if name_eq || dist <= 100.0 { cands.push((ai, ii, dist, name_eq)); }
        }
    }
    // 名稱一致先配、距離近先配；每站各配一次
    cands.sort_by(|x, y| y.3.cmp(&x.3).then(x.2.partial_cmp(&y.2).unwrap_or(std::cmp::Ordering::Equal)));
    let mut paired: HashMap<usize, (usize, f64, bool)> = HashMap::new();
    let mut used_iow = std::collections::HashSet::new();
    for (ai, ii, dist, name_eq) in cands {
        if paired.contains_key(&ai) || used_iow.contains(&ii) { continue; }
        paired.insert(ai, (ii, dist, name_eq));
        used_iow.insert(ii);
    }

    let mut stations = Vec::new();
    let mut alerts = Vec::new();
    let (mut n_name, mut n_dist, mut n_comparable, mut n_incomparable, mut n_no_value) = (0, 0, 0, 0, 0);
    let mut latest = String::new();
    for (ai, a) in appendix.iter().enumerate() {
        let (Some(alon), Some(alat)) = (a["lon"].as_f64(), a["lat"].as_f64()) else { continue };
        let level1 = a["level1"].as_f64().unwrap_or(f64::NAN);
        let level2 = a["level2"].as_f64().unwrap_or(f64::NAN);
        let base = serde_json::json!({
            "name": a["name"], "river": a["river"], "district": a["district"],
            "lon": alon, "lat": alat, "level1": level1, "level2": level2,
        });
        let Some(&(ii, dist, name_eq)) = paired.get(&ai) else {
            let mut s = base; s["status"] = "unpaired".into();
            stations.push(s); continue;
        };
        if name_eq { n_name += 1; } else { n_dist += 1; }
        let st = &iow_sts[ii];
        if st.ts > latest { latest = st.ts.clone(); }
        let stale = parse_iso8601_epoch(&st.ts).map(|e| now - e > 7200).unwrap_or(true);
        let mut s = base;
        s["iow_name"] = st.name.clone().into();
        s["match_method"] = if name_eq { "name" } else { "distance" }.into();
        s["match_distance_m"] = serde_json::json!((dist * 10.0).round() / 10.0);
        s["current_level"] = serde_json::json!(st.value);
        s["obs_time"] = st.ts.clone().into();
        s["stale"] = stale.into();
        match st.value {
            None => { n_no_value += 1; s["status"] = "no_value".into(); }
            Some(v) => {
                let comparable = level1 <= 5.0 || v > 5.0;
                if !comparable {
                    n_incomparable += 1;
                    s["status"] = "incomparable".into();
                    s["status_note"] = "警戒值為絕對高程、IoW即時值為相對水深，基準不一致無法判讀（非安全）".into();
                } else {
                    n_comparable += 1;
                    s["margin_to_level2_m"] = serde_json::json!(((v - level2) * 1000.0).round() / 1000.0);
                    s["margin_to_level1_m"] = serde_json::json!(((v - level1) * 1000.0).round() / 1000.0);
                    let exceeded = if v >= level1 { Some(1) } else if v >= level2 { Some(2) } else { None };
                    match exceeded {
                        Some(lv) => {
                            s["status"] = if lv == 1 { "alert_level1" } else { "alert_level2" }.into();
                            let threshold = if lv == 1 { level1 } else { level2 };
                            let mut al = s.clone();
                            al["exceeded_level"] = lv.into();
                            al["exceedance_m"] = serde_json::json!(((v - threshold) * 1000.0).round() / 1000.0);
                            al["impact"] = station_impact(app, alon, alat);
                            alerts.push(al);
                        }
                        None => { s["status"] = "normal".into(); }
                    }
                }
            }
        }
        stations.push(s);
    }
    alerts.sort_by(|x, y| {
        x["exceeded_level"].as_i64().cmp(&y["exceeded_level"].as_i64())
            .then(y["exceedance_m"].as_f64().partial_cmp(&x["exceedance_m"].as_f64())
                .unwrap_or(std::cmp::Ordering::Equal))
    });
    let n_alert1 = alerts.iter().filter(|a| a["exceeded_level"].as_i64() == Some(1)).count();
    let n_alert2 = alerts.len() - n_alert1;
    let unpaired: Vec<_> = stations.iter()
        .filter(|s| s["status"].as_str() == Some("unpaired"))
        .map(|s| s["name"].clone()).collect();
    Ok(serde_json::json!({
        "source": "水利署 IoW 河川/區排水位即時測值 vs 桃園市水災保全計畫附錄11 警戒水位",
        "latest_obs_time": latest,
        "counts": {
            "appendix_total": appendix.len(), "iow_total": iow_sts.len(),
            "paired": paired.len(), "paired_by_name": n_name, "paired_by_distance": n_dist,
            "comparable": n_comparable, "incomparable_datum": n_incomparable,
            "no_value": n_no_value, "unpaired": unpaired.len(),
            "alert_level1": n_alert1, "alert_level2": n_alert2,
        },
        "method": "配對：站名正規化（去空白/尾字「站」）完全一致優先，其次座標距離<=100m，同一IoW站只配一站。判讀：即時水位>=一級警戒為超一級、>=二級為超二級；測值逾2小時標記stale。",
        "datum_note": "附錄11警戒值多為絕對高程、IoW市府站即時值多為相對水深，尺度不一致者標記incomparable無法判讀，不代表安全；僅警戒值<=5m（滯洪池/區排水深尺度）或IoW值>5m（絕對高程型）者納入判讀。",
        "alerts": alerts,
        "stations": stations,
        "unpaired_names": unpaired,
        "message": format!("配對 {} 站（名稱{}／座標{}），可判讀 {} 站，超一級 {} 站、超二級 {} 站，基準不一致無法判讀 {} 站，未配對 {} 站",
            paired.len(), n_name, n_dist, n_comparable, n_alert1, n_alert2, n_incomparable, unpaired.len()),
    }).to_string())
}

async fn water_alerts(State(app): State<Arc<App>>) -> impl IntoResponse {
    {
        let cache = app.water_alerts_cache.lock().unwrap();
        if let Some((at, body)) = &*cache {
            if at.elapsed() < std::time::Duration::from_secs(600) {
                return ([(header::CONTENT_TYPE, "application/json")], body.clone()).into_response();
            }
        }
    }
    match build_water_alerts(&app).await {
        Ok(body) => {
            *app.water_alerts_cache.lock().unwrap() = Some((Instant::now(), body.clone()));
            ([(header::CONTENT_TYPE, "application/json")], body).into_response()
        }
        Err(e) => {
            let cache = app.water_alerts_cache.lock().unwrap();
            if let Some((_, body)) = &*cache {
                return ([(header::CONTENT_TYPE, "application/json")], body.clone()).into_response();
            }
            (StatusCode::BAD_GATEWAY, Json(serde_json::json!({"detail": e}))).into_response()
        }
    }
}


// ===== v0.4.0 OGC API - Features / WFS 2.0 / WMS 1.3 =====
// 靜態 collections（啟動時由既有圖層資料建置，與 /api/*.geojson 同源）：
// villages 529（里界簡化約15m）/ shelters 405 / flood-shelters 295
// （3 處無法定位 geometry=null，bbox/WMS 排除）/ resources 814 /
// conservation-villages 123 / conservation-hotspots 148（計畫155，僅已定位）/
// flood-history 66（計畫69，僅已定位）/ pumps 11（計畫14，僅已定位）/
// water-stations 111。資料檔缺失時 collection 為空集合並標示無法判讀，
// 空集合不代表安全/無避難所。feature id 為 f{index}（靜態快照內穩定）。
// Static collections built at startup from the same layers as
// /api/*.geojson; unlocated items keep null geometry and are excluded
// from bbox/WMS. An empty collection means cannot judge, never safe.
type Value = serde_json::Value;
use axum::response::Response;

struct OgcCollection {
    id: &'static str,
    title_zh: &'static str,
    title_en: &'static str,
    description: &'static str,
    features: Vec<Value>,
}
fn ogc_features_from_geojson(text: &str) -> Vec<Value> {
    serde_json::from_str::<Value>(text).ok()
        .and_then(|d| d.get("features").and_then(|v| v.as_array()).cloned())
        .unwrap_or_default()
}
fn build_ogc_collections(villages_geojson: &str, shelters_geojson: &str,
    flood_shelters_geojson: &str, resources: &[Value],
    conservation_layers: &HashMap<String, String>) -> Vec<OgcCollection> {
    let cons = |key: &str| conservation_layers.get(key)
        .map(|s| ogc_features_from_geojson(s)).unwrap_or_default();
    vec![
        OgcCollection { id: "villages", title_zh: "村里界與人口", title_en: "Village boundaries and population",
            description: "桃園市529村里界（座標簡化約15m）與村里級人口/戶數。Taoyuan 529 village boundaries (simplified ~15 m) with village-level population/households.",
            features: ogc_features_from_geojson(villages_geojson) },
        OgcCollection { id: "shelters", title_zh: "避難收容處所", title_en: "Natural-disaster shelters",
            description: "桃園市天然災害避難收容處所405處（社會局名單）。405 Taoyuan natural-disaster shelters (Social Affairs Bureau list).",
            features: ogc_features_from_geojson(shelters_geojson) },
        OgcCollection { id: "flood-shelters", title_zh: "水災避難據點（保全計畫附錄8）", title_en: "Flood shelters (conservation plan Appendix 8)",
            description: "水災避難據點295處，292處已定位、3處無法定位（geometry=null，bbox/WMS排除，不代表不存在）。295 flood shelters; 3 unlocated keep null geometry and are excluded from bbox/WMS, which never means they do not exist.",
            features: ogc_features_from_geojson(flood_shelters_geojson) },
        OgcCollection { id: "resources", title_zh: "救災資源點位", title_en: "Disaster-relief resource sites",
            description: "救災資源814筆（消防/警察/醫院/社福/水門，category欄位區分）。814 disaster-relief resource sites (fire/police/hospital/welfare/gate in the category property).",
            features: resources.to_vec() },
        OgcCollection { id: "conservation-villages", title_zh: "水災保全里界", title_en: "Flood conservation village boundaries",
            description: "保全計畫124筆保全地區依里聚合123里（保全戶數/人數）。124 conservation records aggregated into 123 villages (protected households/people).",
            features: cons("villages") },
        OgcCollection { id: "conservation-hotspots", title_zh: "防汛熱點（附錄3）", title_en: "Flood hotspots (Appendix 3)",
            description: "防汛熱點計畫155處，本集合僅已定位148處；未定位者見保全計畫查詢。155 plan hotspots, 148 located here; unlocated ones remain in conservation search only.",
            features: cons("hotspots") },
        OgcCollection { id: "flood-history", title_zh: "重大淹水地區（附錄2）", title_en: "Major flooding areas (Appendix 2)",
            description: "近3年重大淹水地區計畫69處，本集合僅已定位66處。69 major flooding areas, 66 located here.",
            features: cons("flood") },
        OgcCollection { id: "pumps", title_zh: "抽水機預佈地點", title_en: "Pre-positioned mobile pump sites",
            description: "抽水機預佈計畫14處，本集合僅已定位11處。14 pre-positioned pump sites, 11 located here.",
            features: cons("pumps") },
        OgcCollection { id: "water-stations", title_zh: "水位站及警戒水位（附錄11）", title_en: "Water-level stations and alert levels (Appendix 11)",
            description: "水位站111站與一/二級警戒水位（計畫表值，非即時水位）。111 water-level stations with Level 1/2 alert levels (plan table values, not real-time levels).",
            features: cons("water-stations") },
    ]
}
fn xml_escape(s: &str) -> String {
    tw_data_utils::xml_escape(s)
}
fn parse_bbox_raw(s: &str) -> Option<(f64, f64, f64, f64)> {
    ogc_features::parse_bbox_tuple(s)
}
fn parse_bbox(s: &str) -> Option<(f64, f64, f64, f64)> {
    ogc_features::parse_bbox_tuple(s)
}
fn geom_bbox(geom: &Value) -> Option<[f64; 4]> {
    fn walk(v: &Value, bb: &mut [f64; 4], found: &mut bool) {
        if let Some(a) = v.as_array() {
            if a.len() >= 2 && a[0].is_number() && a[1].is_number() {
                let (x, y) = (a[0].as_f64().unwrap(), a[1].as_f64().unwrap());
                if x.is_finite() && y.is_finite() && x.abs() <= 180.0 && y.abs() <= 90.0 {
                    bb[0] = bb[0].min(x); bb[1] = bb[1].min(y);
                    bb[2] = bb[2].max(x); bb[3] = bb[3].max(y); *found = true;
                }
            } else { for c in a { walk(c, bb, found); } }
        }
    }
    let mut bb = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut found = false;
    if let Some(c) = geom.get("coordinates") { walk(c, &mut bb, &mut found); }
    if let Some(gs) = geom.get("geometries").and_then(|v| v.as_array()) {
        for g in gs { if let Some(b) = geom_bbox(g) {
            bb[0] = bb[0].min(b[0]); bb[1] = bb[1].min(b[1]);
            bb[2] = bb[2].max(b[2]); bb[3] = bb[3].max(b[3]); found = true;
        } }
    }
    if found { Some(bb) } else { None }
}
fn collection_extent(c: &OgcCollection) -> Option<[f64; 4]> {
    let mut out: Option<[f64; 4]> = None;
    for f in &c.features {
        if let Some(b) = f.get("geometry").and_then(geom_bbox) {
            out = Some(match out { None => b, Some(o) =>
                [o[0].min(b[0]), o[1].min(b[1]), o[2].max(b[2]), o[3].max(b[3])] });
        }
    }
    out
}
fn bbox_intersects(f: &Value, bb: (f64, f64, f64, f64)) -> bool {
    match f.get("geometry").and_then(geom_bbox) {
        Some(b) => b[0] <= bb.2 && b[2] >= bb.0 && b[1] <= bb.3 && b[3] >= bb.1,
        None => false, // no geometry: cannot judge position, excluded by bbox
    }
}
/// Keep the original index as the feature id (f{index}) so ids stay
/// stable under bbox/q filtering within the static snapshot.
fn assign_feature(f: &Value, idx: usize, collection: Option<&str>) -> Value {
    let mut out = f.clone();
    if let Some(o) = out.as_object_mut() {
        o.insert("type".into(), serde_json::json!("Feature"));
        o.insert("id".into(), serde_json::json!(format!("f{idx}")));
        if !o.get("geometry").map(|g| g.is_object()).unwrap_or(false) {
            o.insert("geometry".into(), Value::Null);
        }
        if !o.get("properties").map(|p| p.is_object()).unwrap_or(false) {
            o.insert("properties".into(), serde_json::json!({}));
        }
        if let Some(c) = collection {
            if let Some(p) = o.get_mut("properties").and_then(|p| p.as_object_mut()) {
                p.entry("_collection".to_string()).or_insert_with(|| serde_json::json!(c));
            }
        }
    }
    out
}
fn filter_features(c: &OgcCollection, bbox: Option<(f64, f64, f64, f64)>, q: Option<&str>) -> Vec<(usize, Value)> {
    let ql = q.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
    c.features.iter().cloned().enumerate()
        .filter(|(_, f)| bbox.map(|bb| bbox_intersects(f, bb)).unwrap_or(true))
        .filter(|(_, f)| match &ql {
            None => true,
            Some(needle) => f.get("properties").map(|p| p.to_string().to_lowercase().contains(needle)).unwrap_or(false),
        }).collect()
}
fn ogc_collection_json(c: &OgcCollection) -> Value {
    let mut col = serde_json::json!({"id": c.id,
        "title": format!("{} / {}", c.title_en, c.title_zh), "itemType": "feature",
        "description": format!("{} Empty means cannot judge (無法判讀), never safe.", c.description),
        "crs": ["http://www.opengis.net/def/crs/OGC/1.3/CRS84"],
        "numberMatched": c.features.len(),
        "links": [{"href": format!("/ogc/collections/{}/items", c.id), "rel": "items",
                   "type": "application/geo+json", "title": "Features"},
                  {"href": format!("/ogc/collections/{}", c.id), "rel": "self", "type": "application/json"}]});
    if let Some(b) = collection_extent(c) {
        col["extent"] = serde_json::json!({"spatial": {"bbox": [b],
            "crs": "http://www.opengis.net/def/crs/OGC/1.3/CRS84"}});
    }
    col
}
fn ogc_error(status: StatusCode, code: &str, description: &str) -> Response {
    (status, Json(serde_json::json!({"code": code, "description": description, "judgeable": false}))).into_response()
}
fn find_collection<'a>(app: &'a App, id: &str) -> Option<&'a OgcCollection> {
    app.ogc.iter().find(|c| c.id == id)
}
#[derive(Deserialize)]
struct OgcQ { limit: Option<usize>, offset: Option<usize>, bbox: Option<String>, q: Option<String> }
async fn ogc_landing(State(app): State<Arc<App>>) -> Json<Value> {
    let total: usize = app.ogc.iter().map(|c| c.features.len()).sum();
    Json(serde_json::json!({"title": "Taiwan Disaster Impact OGC API - Features",
        "description": format!("{} static Taoyuan disaster-preparedness collections ({} features): villages/shelters/flood-shelters/resources/conservation layers. Unlocated items keep null geometry; an empty result means cannot judge (無法判讀), never safe.", app.ogc.len(), total),
        "links": [
            {"href": "/ogc", "rel": "self", "type": "application/json"},
            {"href": "/ogc/conformance", "rel": "conformance", "type": "application/json"},
            {"href": "/ogc/collections", "rel": "data", "type": "application/json"},
            {"href": "/wfs?service=WFS&version=2.0.0&request=GetCapabilities", "rel": "wfs", "type": "application/xml"},
            {"href": "/wms?service=WMS&version=1.3.0&request=GetCapabilities", "rel": "wms", "type": "application/xml"}]}))
}
async fn ogc_conformance() -> Json<Value> {
    Json(serde_json::json!({"conformsTo": ogc_features::CONFORMANCE}))
}
async fn ogc_collections(State(app): State<Arc<App>>) -> Json<Value> {
    Json(serde_json::json!({"collections": app.ogc.iter().map(ogc_collection_json).collect::<Vec<_>>(),
        "links": [{"href": "/ogc/collections", "rel": "self", "type": "application/json"}]}))
}
async fn ogc_collection(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    match find_collection(&app, &id) {
        Some(c) => Json(ogc_collection_json(c)).into_response(),
        None => ogc_error(StatusCode::NOT_FOUND, "NotFound", "unknown collection"),
    }
}
async fn ogc_items(State(app): State<Arc<App>>, Path(id): Path<String>, Query(q): Query<OgcQ>) -> Response {
    let bbox = match &q.bbox {
        None => None,
        Some(s) => match parse_bbox(s) {
            Some(bb) => Some(bb),
            None => return ogc_error(StatusCode::BAD_REQUEST, "InvalidParameterValue",
                "bbox must be minLon,minLat,maxLon,maxLat with min<max"),
        },
    };
    let Some(c) = find_collection(&app, &id) else {
        return ogc_error(StatusCode::NOT_FOUND, "NotFound", "unknown collection");
    };
    let rows = filter_features(c, bbox, q.q.as_deref());
    let matched = rows.len();
    let limit = q.limit.unwrap_or(100).clamp(1, 1000);
    let offset = q.offset.unwrap_or(0);
    let page: Vec<Value> = rows.into_iter().skip(offset).take(limit)
        .map(|(i, f)| assign_feature(&f, i, None)).collect();
    let returned = page.len();
    let mut links = vec![serde_json::json!({"href": format!("/ogc/collections/{id}/items?limit={limit}&offset={offset}"),
        "rel": "self", "type": "application/geo+json"})];
    if offset + returned < matched {
        links.push(serde_json::json!({"href": format!("/ogc/collections/{id}/items?limit={limit}&offset={}", offset + returned),
            "rel": "next", "type": "application/geo+json"}));
    }
    if offset > 0 {
        links.push(serde_json::json!({"href": format!("/ogc/collections/{id}/items?limit={limit}&offset={}", offset.saturating_sub(limit)),
            "rel": "prev", "type": "application/geo+json"}));
    }
    ([(header::CONTENT_TYPE, "application/geo+json")],
     Json(serde_json::json!({"type": "FeatureCollection", "features": page,
        "numberMatched": matched, "numberReturned": returned, "links": links}))).into_response()
}
async fn ogc_item(State(app): State<Arc<App>>, Path((id, fid)): Path<(String, String)>) -> Response {
    let Some(c) = find_collection(&app, &id) else {
        return ogc_error(StatusCode::NOT_FOUND, "NotFound", "unknown collection");
    };
    match c.features.iter().enumerate().find(|(i, _)| format!("f{i}") == fid) {
        Some((i, f)) => ([(header::CONTENT_TYPE, "application/geo+json")],
            Json(assign_feature(f, i, None))).into_response(),
        None => ogc_error(StatusCode::NOT_FOUND, "NotFound", "unknown feature id in static snapshot"),
    }
}
fn kv_lower(q: &HashMap<String, String>) -> HashMap<String, String> {
    q.iter().map(|(k, v)| (k.to_lowercase(), v.clone())).collect()
}
fn xml_response(body: String) -> Response {
    ([(header::CONTENT_TYPE, "application/xml; charset=utf-8")], body).into_response()
}
fn ows_exception(status: StatusCode, msg: &str) -> Response {
    (status, [(header::CONTENT_TYPE, "application/xml; charset=utf-8")],
     format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><ows:ExceptionReport xmlns:ows=\"http://www.opengis.net/ows/1.1\" version=\"1.1.0\"><ows:Exception exceptionCode=\"InvalidParameterValue\"><ows:ExceptionText>{}</ows:ExceptionText></ows:Exception></ows:ExceptionReport>",
        xml_escape(msg))).into_response()
}
/// WFS/WMS layer names: optional impact: prefix, then the collection id.
fn parse_layer_names(raw: &str) -> Vec<String> {
    raw.split(',').map(|t| t.trim().strip_prefix("impact:").unwrap_or(t.trim()).to_string())
        .filter(|s| !s.is_empty()).collect()
}
fn gml_geometry(geom: &Value) -> String {
    let pos = |c: &Value| -> Option<String> {
        let a = c.as_array()?;
        Some(format!("{} {}", a.first()?.as_f64()?, a.get(1)?.as_f64()?))
    };
    let pos_list = |c: &Value| -> String {
        c.as_array().map(|a| a.iter().filter_map(pos).collect::<Vec<_>>().join(" ")).unwrap_or_default()
    };
    match geom.get("type").and_then(|v| v.as_str()).unwrap_or("") {
        "Point" => geom.get("coordinates").and_then(pos)
            .map(|p| format!("<impact:geometry><gml:Point srsName=\"urn:ogc:def:crs:OGC:1.3:CRS84\"><gml:pos>{p}</gml:pos></gml:Point></impact:geometry>"))
            .unwrap_or_default(),
        "LineString" => geom.get("coordinates")
            .map(|c| format!("<impact:geometry><gml:LineString srsName=\"urn:ogc:def:crs:OGC:1.3:CRS84\"><gml:posList>{}</gml:posList></gml:LineString></impact:geometry>", pos_list(c)))
            .unwrap_or_default(),
        "Polygon" => geom.pointer("/coordinates/0")
            .map(|c| format!("<impact:geometry><gml:Polygon srsName=\"urn:ogc:def:crs:OGC:1.3:CRS84\"><gml:exterior><gml:LinearRing><gml:posList>{}</gml:posList></gml:LinearRing></gml:exterior></gml:Polygon></impact:geometry>", pos_list(c)))
            .unwrap_or_default(),
        _ if geom.is_object() => format!("<impact:geometry_json>{}</impact:geometry_json>", xml_escape(&geom.to_string())),
        _ => String::new(),
    }
}
fn gml_member(collection: &str, idx: usize, f: &Value) -> String {
    let geom = f.get("geometry").map(gml_geometry).unwrap_or_default();
    let mut props = String::new();
    if let Some(p) = f.get("properties").and_then(|v| v.as_object()) {
        for (k, v) in p.iter().take(50) {
            let scalar = match v { Value::String(s) => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()), Value::Bool(b) => Some(b.to_string()), _ => None };
            if let Some(s) = scalar {
                let name: String = k.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
                let name = if name.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(true) { format!("p_{name}") } else { name };
                props += &format!("<impact:{name}>{}</impact:{name}>", xml_escape(&s));
            }
        }
    }
    format!("<wfs:member><impact:feature gml:id=\"f{idx}\">{geom}<impact:collection>{}</impact:collection>{props}</impact:feature></wfs:member>",
        xml_escape(collection))
}
async fn wfs(State(app): State<Arc<App>>, Query(raw): Query<HashMap<String, String>>) -> Response {
    let q = kv_lower(&raw);
    match q.get("request").map(|s| s.to_lowercase()).unwrap_or_default().as_str() {
        "getcapabilities" => {
            let types: String = app.ogc.iter().map(|c| {
                let b = collection_extent(c).unwrap_or([121.0, 24.6, 121.5, 25.2]);
                format!("<FeatureType><Name>impact:{}</Name><Title>{} / {}</Title><DefaultCRS>urn:ogc:def:crs:OGC:1.3:CRS84</DefaultCRS><WGS84BoundingBox><LowerCorner>{} {}</LowerCorner><UpperCorner>{} {}</UpperCorner></WGS84BoundingBox></FeatureType>",
                    c.id, xml_escape(c.title_en), xml_escape(c.title_zh), b[0], b[1], b[2], b[3])
            }).collect();
            xml_response(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><WFS_Capabilities xmlns=\"http://www.opengis.net/wfs/2.0\" xmlns:ows=\"http://www.opengis.net/ows/1.1\" xmlns:impact=\"https://github.com/thorughbred78ai-svg/taoyuan-impact\" version=\"2.0.0\"><ows:ServiceIdentification><ows:Title>Taiwan Disaster Impact WFS</ows:Title><ows:Abstract>Nine static Taoyuan disaster-preparedness collections. Unlocated items keep null geometry; an empty result means cannot judge, never safe. GetFeature requires typeNames (max 9 layers).</ows:Abstract></ows:ServiceIdentification><ows:OperationsMetadata><ows:Operation name=\"GetCapabilities\"/><ows:Operation name=\"DescribeFeatureType\"/><ows:Operation name=\"GetFeature\"/></ows:OperationsMetadata><FeatureTypeList>{types}</FeatureTypeList></WFS_Capabilities>"))
        }
        "describefeaturetype" => xml_response(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><xsd:schema xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" xmlns:gml=\"http://www.opengis.net/gml/3.2\" xmlns:impact=\"https://github.com/thorughbred78ai-svg/taoyuan-impact\" targetNamespace=\"https://github.com/thorughbred78ai-svg/taoyuan-impact\" elementFormDefault=\"qualified\"><xsd:element name=\"feature\" type=\"impact:FeatureType\"/><xsd:complexType name=\"FeatureType\"><xsd:sequence><xsd:element name=\"geometry\" type=\"gml:GeometryPropertyType\" minOccurs=\"0\"/><xsd:element name=\"geometry_json\" type=\"xsd:string\" minOccurs=\"0\"/><xsd:element name=\"collection\" type=\"xsd:string\"/><xsd:any minOccurs=\"0\" maxOccurs=\"unbounded\" processContents=\"lax\"/></xsd:sequence></xsd:complexType></xsd:schema>".into()),
        "getfeature" => {
            let Some(raw_names) = q.get("typenames").or_else(|| q.get("typename")) else {
                return ows_exception(StatusCode::BAD_REQUEST,
                    "typeNames is required (e.g. impact:shelters)");
            };
            let names = parse_layer_names(raw_names);
            if names.is_empty() || names.len() > 9 {
                return ows_exception(StatusCode::BAD_REQUEST, "typeNames must name 1-9 layers");
            }
            let bbox = match q.get("bbox") {
                None => None,
                Some(s) => match parse_bbox(s) { Some(bb) => Some(bb),
                    None => return ows_exception(StatusCode::BAD_REQUEST, "invalid bbox") },
            };
            let mut rows: Vec<(String, usize, Value)> = Vec::new();
            for name in &names {
                match find_collection(&app, name) {
                    Some(c) => rows.extend(filter_features(c, bbox, q.get("q").map(|s| s.as_str()))
                        .into_iter().map(|(i, f)| (name.clone(), i, f))),
                    None => return ows_exception(StatusCode::BAD_REQUEST, &format!("unknown typeNames: {name}")),
                }
            }
            let matched = rows.len();
            let count = q.get("count").or_else(|| q.get("maxfeatures"))
                .and_then(|s| s.parse::<usize>().ok()).unwrap_or(1000).clamp(1, 10000);
            let start = q.get("startindex").and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
            let page: Vec<(String, usize, Value)> = rows.into_iter().skip(start).take(count).collect();
            let fmt = q.get("outputformat").map(|s| s.to_lowercase()).unwrap_or_default();
            if fmt.contains("json") {
                let feats: Vec<Value> = page.iter().map(|(c, i, f)| assign_feature(f, *i, Some(c))).collect();
                ([(header::CONTENT_TYPE, "application/geo+json")],
                 Json(serde_json::json!({"type": "FeatureCollection", "features": feats,
                    "numberMatched": matched, "numberReturned": feats.len()}))).into_response()
            } else {
                let members: String = page.iter().map(|(c, i, f)| gml_member(c, *i, f)).collect();
                xml_response(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><wfs:FeatureCollection xmlns:wfs=\"http://www.opengis.net/wfs/2.0\" xmlns:gml=\"http://www.opengis.net/gml/3.2\" xmlns:impact=\"https://github.com/thorughbred78ai-svg/taoyuan-impact\" numberMatched=\"{matched}\" numberReturned=\"{}\">{members}</wfs:FeatureCollection>", page.len()))
            }
        }
        _ => ows_exception(StatusCode::BAD_REQUEST, "unsupported WFS request"),
    }
}
fn wms_bbox(q: &HashMap<String, String>) -> Option<(f64, f64, f64, f64)> {
    let raw = q.get("bbox")?;
    let crs = q.get("crs").or_else(|| q.get("srs")).map(|s| s.to_uppercase()).unwrap_or_default();
    // WMS 1.3.0 EPSG:4326 axis order is lat,lon; CRS:84 is lon,lat.
    if crs.contains("4326") {
        let bb = parse_bbox_raw(raw)?;
        let swapped = (bb.1, bb.0, bb.3, bb.2);
        if swapped.0 >= -180.0 && swapped.2 <= 180.0 && swapped.1 >= -90.0 && swapped.3 <= 90.0 {
            Some(swapped)
        } else { None }
    } else { parse_bbox(raw) }
}
fn project(lon: f64, lat: f64, bb: (f64, f64, f64, f64), w: usize, h: usize) -> (f64, f64) {
    ((lon - bb.0) / (bb.2 - bb.0) * w as f64, (bb.3 - lat) / (bb.3 - bb.1) * h as f64)
}
fn point_in_ring(lon: f64, lat: f64, ring: &Value) -> bool {
    let pts: Vec<(f64, f64)> = ring.as_array().map(|a| a.iter().filter_map(|c| {
        let c = c.as_array()?; Some((c.first()?.as_f64()?, c.get(1)?.as_f64()?))
    }).collect()).unwrap_or_default();
    let mut inside = false;
    for i in 0..pts.len() {
        let (x1, y1) = pts[i]; let (x2, y2) = pts[(i + 1) % pts.len()];
        if (y1 > lat) != (y2 > lat) && lon < (x2 - x1) * (lat - y1) / (y2 - y1) + x1 { inside = !inside; }
    }
    inside
}
fn feature_contains(f: &Value, lon: f64, lat: f64) -> bool {
    let Some(g) = f.get("geometry") else { return false };
    match g.get("type").and_then(|v| v.as_str()).unwrap_or("") {
        "Polygon" => g.pointer("/coordinates/0").map(|r| point_in_ring(lon, lat, r)).unwrap_or(false),
        "MultiPolygon" => g.get("coordinates").and_then(|v| v.as_array())
            .map(|ps| ps.iter().any(|p| p.get(0).map(|r| point_in_ring(lon, lat, r)).unwrap_or(false))).unwrap_or(false),
        _ => false,
    }
}
const WMS_COLORS: [&str; 9] = ["#0284c7", "#ea580c", "#db2777", "#9333ea", "#dc2626", "#ca8a04", "#7c2d12", "#0891b2", "#16a34a"];
fn svg_feature(f: &Value, bb: (f64, f64, f64, f64), w: usize, h: usize, color: &str) -> String {
    let Some(g) = f.get("geometry") else { return String::new() };
    let name = f.pointer("/properties/name").or_else(|| f.pointer("/properties/village"))
        .or_else(|| f.pointer("/properties/location")).or_else(|| f.pointer("/properties/title"))
        .and_then(|v| v.as_str()).unwrap_or("");
    let title = if name.is_empty() { String::new() } else { format!("<title>{}</title>", xml_escape(name)) };
    let ring_path = |ring: &Value| -> String {
        ring.as_array().map(|a| a.iter().filter_map(|c| {
            let c = c.as_array()?; let (x, y) = project(c.first()?.as_f64()?, c.get(1)?.as_f64()?, bb, w, h);
            Some(format!("{x:.1},{y:.1}"))
        }).collect::<Vec<_>>().join(" ")).unwrap_or_default()
    };
    match g.get("type").and_then(|v| v.as_str()).unwrap_or("") {
        "Point" => match g.get("coordinates").and_then(|c| c.as_array())
            .and_then(|c| Some((c.first()?.as_f64()?, c.get(1)?.as_f64()?))) {
            Some((lon, lat)) => { let (x, y) = project(lon, lat, bb, w, h);
                format!("<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"4\" fill=\"{color}\">{title}</circle>") }
            None => String::new(),
        },
        "MultiPoint" => g.get("coordinates").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|c| {
            let c = c.as_array()?; let (x, y) = project(c.first()?.as_f64()?, c.get(1)?.as_f64()?, bb, w, h);
            Some(format!("<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"4\" fill=\"{color}\">{title}</circle>"))
        }).collect::<String>()).unwrap_or_default(),
        "LineString" => g.get("coordinates").map(|c|
            format!("<polyline points=\"{}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"2\">{title}</polyline>", ring_path(c))).unwrap_or_default(),
        "MultiLineString" => g.get("coordinates").and_then(|v| v.as_array()).map(|a| a.iter()
            .map(|c| format!("<polyline points=\"{}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"2\">{title}</polyline>", ring_path(c)))
            .collect::<String>()).unwrap_or_default(),
        "Polygon" => g.pointer("/coordinates/0").map(|c|
            format!("<polygon points=\"{}\" fill=\"{color}\" fill-opacity=\"0.35\" stroke=\"{color}\">{title}</polygon>", ring_path(c))).unwrap_or_default(),
        "MultiPolygon" => g.get("coordinates").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|p| p.get(0))
            .map(|c| format!("<polygon points=\"{}\" fill=\"{color}\" fill-opacity=\"0.35\" stroke=\"{color}\">{title}</polygon>", ring_path(c)))
            .collect::<String>()).unwrap_or_default(),
        _ => String::new(),
    }
}
async fn wms(State(app): State<Arc<App>>, Query(raw): Query<HashMap<String, String>>) -> Response {
    let q = kv_lower(&raw);
    match q.get("request").map(|s| s.to_lowercase()).unwrap_or_default().as_str() {
        "getcapabilities" => {
            let ls: String = app.ogc.iter().map(|c| {
                let b = collection_extent(c).unwrap_or([121.0, 24.6, 121.5, 25.2]);
                format!("<Layer queryable=\"1\"><Name>{}</Name><Title>{} / {}</Title><CRS>EPSG:4326</CRS><CRS>CRS:84</CRS><EX_GeographicBoundingBox><westBoundLongitude>{}</westBoundLongitude><eastBoundLongitude>{}</eastBoundLongitude><southBoundLatitude>{}</southBoundLatitude><northBoundLatitude>{}</northBoundLatitude></EX_GeographicBoundingBox></Layer>",
                    c.id, xml_escape(c.title_en), xml_escape(c.title_zh), b[0], b[2], b[1], b[3])
            }).collect();
            xml_response(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><WMS_Capabilities xmlns=\"http://www.opengis.net/wms\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" version=\"1.3.0\"><Service><Name>WMS</Name><Title>Taiwan Disaster Impact WMS</Title><Abstract>Nine static Taoyuan disaster-preparedness layers; GetMap SVG renders points/polygons, BMP renders points only. Unlocated items are not rendered; an empty map never means safe. layers is required (max 9).</Abstract></Service><Capability><Request><GetCapabilities><Format>text/xml</Format></GetCapabilities><GetMap><Format>image/svg+xml</Format><Format>image/bmp</Format></GetMap><GetFeatureInfo><Format>application/json</Format></GetFeatureInfo></Request><Exception><Format>XML</Format></Exception><Layer><Title>Taiwan Disaster Impact</Title><CRS>EPSG:4326</CRS><CRS>CRS:84</CRS>{ls}</Layer></Capability></WMS_Capabilities>"))
        }
        "getmap" | "getfeatureinfo" => {
            let is_info = q.get("request").map(|s| s.to_lowercase()).as_deref() == Some("getfeatureinfo");
            let Some(raw_layers) = q.get("layers").or_else(|| q.get("query_layers")) else {
                return ows_exception(StatusCode::BAD_REQUEST,
                    "layers is required (e.g. shelters)");
            };
            let names = parse_layer_names(raw_layers);
            if names.is_empty() || names.len() > 9 {
                return ows_exception(StatusCode::BAD_REQUEST, "layers must name 1-9 layers");
            }
            let Some(bb) = wms_bbox(&q) else { return ows_exception(StatusCode::BAD_REQUEST, "invalid bbox/crs") };
            let width = q.get("width").and_then(|s| s.parse::<usize>().ok()).unwrap_or(800).clamp(64, 2048);
            let height = q.get("height").and_then(|s| s.parse::<usize>().ok()).unwrap_or(600).clamp(64, 2048);
            let mut rows: Vec<(usize, String, usize, Value)> = Vec::new();
            for (li, name) in names.iter().enumerate() {
                match find_collection(&app, name) {
                    Some(c) => rows.extend(filter_features(c, Some(bb), None)
                        .into_iter().map(|(i, f)| (li, name.clone(), i, f))),
                    None => return ows_exception(StatusCode::BAD_REQUEST, &format!("unknown layers: {name}")),
                }
            }
            if is_info {
                let px = q.get("i").or_else(|| q.get("x")).and_then(|s| s.parse::<f64>().ok()).unwrap_or(-1.0);
                let py = q.get("j").or_else(|| q.get("y")).and_then(|s| s.parse::<f64>().ok()).unwrap_or(-1.0);
                let lon = bb.0 + px / width as f64 * (bb.2 - bb.0);
                let lat = bb.3 - py / height as f64 * (bb.3 - bb.1);
                let mut best: Option<(f64, Value)> = None;
                for (_, name, i, f) in &rows {
                    if feature_contains(f, lon, lat) {
                        best = Some((0.0, assign_feature(f, *i, Some(name)))); break;
                    }
                    if let Some(c) = f.pointer("/geometry/coordinates").and_then(|c| c.as_array()) {
                        if f.pointer("/geometry/type").and_then(|v| v.as_str()) == Some("Point") {
                            if let (Some(flon), Some(flat)) = (c.first().and_then(|v| v.as_f64()), c.get(1).and_then(|v| v.as_f64())) {
                                let (x, y) = project(flon, flat, bb, width, height);
                                let d = ((x - px).powi(2) + (y - py).powi(2)).sqrt();
                                if d <= 12.0 && best.as_ref().map(|(bd, _)| d < *bd).unwrap_or(true) {
                                    best = Some((d, assign_feature(f, *i, Some(name))));
                                }
                            }
                        }
                    }
                }
                let feats: Vec<Value> = best.into_iter().map(|(_, f)| f).collect();
                return ([(header::CONTENT_TYPE, "application/geo+json")],
                    Json(serde_json::json!({"type": "FeatureCollection", "features": feats}))).into_response();
            }
            let fmt = q.get("format").map(|s| s.to_lowercase()).unwrap_or_else(|| "image/svg+xml".into());
            if fmt.contains("bmp") {
                // 24-bit BMP, points only; polygons are rendered by SVG.
                let row_bytes = ((width * 3 + 3) / 4) * 4;
                let img_size = row_bytes * height;
                let mut bmp = Vec::with_capacity(54 + img_size);
                bmp.extend_from_slice(b"BM");
                bmp.extend_from_slice(&((54 + img_size) as u32).to_le_bytes());
                bmp.extend_from_slice(&[0; 4]);
                bmp.extend_from_slice(&54u32.to_le_bytes());
                bmp.extend_from_slice(&40u32.to_le_bytes());
                bmp.extend_from_slice(&(width as i32).to_le_bytes());
                bmp.extend_from_slice(&(height as i32).to_le_bytes());
                bmp.extend_from_slice(&1u16.to_le_bytes());
                bmp.extend_from_slice(&24u16.to_le_bytes());
                bmp.extend_from_slice(&[0; 24]);
                bmp.extend_from_slice(&(img_size as u32).to_le_bytes());
                bmp.extend_from_slice(&[0; 16]);
                let mut pixels = vec![255u8; img_size];
                for (li, _, _, f) in rows.iter().take(10000) {
                    if f.pointer("/geometry/type").and_then(|v| v.as_str()) != Some("Point") { continue; }
                    let Some(c) = f.pointer("/geometry/coordinates").and_then(|c| c.as_array()) else { continue };
                    let (Some(lon), Some(lat)) = (c.first().and_then(|v| v.as_f64()), c.get(1).and_then(|v| v.as_f64())) else { continue };
                    let (fx, fy) = project(lon, lat, bb, width, height);
                    let (cx, cy) = (fx as i32, fy as i32);
                    let hex = WMS_COLORS[li % WMS_COLORS.len()];
                    let (r, g, b) = (u8::from_str_radix(&hex[1..3], 16).unwrap_or(2),
                                     u8::from_str_radix(&hex[3..5], 16).unwrap_or(132),
                                     u8::from_str_radix(&hex[5..7], 16).unwrap_or(199));
                    for dy in -3..=3 { for dx in -3..=3 {
                        let (x, y) = (cx + dx, cy + dy);
                        if x >= 0 && y >= 0 && (x as usize) < width && (y as usize) < height && dx * dx + dy * dy <= 9 {
                            let i = (height - 1 - y as usize) * row_bytes + x as usize * 3;
                            pixels[i] = b; pixels[i + 1] = g; pixels[i + 2] = r;
                        }
                    } }
                }
                bmp.extend_from_slice(&pixels);
                ([(header::CONTENT_TYPE, "image/bmp")], bmp).into_response()
            } else if fmt.contains("svg") {
                let total = rows.len();
                let shapes: String = rows.iter().take(10000)
                    .map(|(li, _, _, f)| svg_feature(f, bb, width, height, WMS_COLORS[li % WMS_COLORS.len()])).collect();
                ([(header::CONTENT_TYPE, "image/svg+xml; charset=utf-8")],
                 format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><!-- Taiwan Disaster Impact WMS: {total} features in bbox, rendered up to 10000; unlocated items are not rendered, not faked. Empty never means safe / cannot judge. --><svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\"><rect width=\"100%\" height=\"100%\" fill=\"#f0f9ff\"/>{shapes}</svg>")).into_response()
            } else {
                ows_exception(StatusCode::BAD_REQUEST, "unsupported format; use image/svg+xml or image/bmp")
            }
        }
        _ => ows_exception(StatusCode::BAD_REQUEST, "unsupported WMS request"),
    }
}

#[cfg(test)]
mod ogc_tests {
    use super::*;
    fn sample() -> OgcCollection {
        OgcCollection { id: "shelters", title_zh: "避難所", title_en: "Shelters",
            description: "d", features: vec![
                serde_json::json!({"type":"Feature","properties":{"name":"A"},"geometry":{"type":"Point","coordinates":[121.30,24.99]}}),
                serde_json::json!({"type":"Feature","properties":{"name":"B"},"geometry":null}),
                serde_json::json!({"type":"Feature","properties":{"name":"C"},"geometry":{"type":"Polygon","coordinates":[[[121.0,24.8],[121.1,24.8],[121.1,24.9],[121.0,24.8]]]}}),
            ] }
    }
    #[test] fn ogc_bbox_filter_keeps_original_id_and_excludes_null_geom() {
        let c = sample();
        let rows = filter_features(&c, Some((121.2, 24.9, 121.4, 25.1)), None);
        assert_eq!(rows.len(), 1);
        assert_eq!(assign_feature(&rows[0].1, rows[0].0, None)["id"], "f0");
        // no bbox: null-geometry feature is kept, not dropped/faked
        assert_eq!(filter_features(&c, None, None).len(), 3);
        assert_eq!(filter_features(&c, None, Some("b")).len(), 1);
    }
    #[test] fn ogc_polygon_bbox_and_contains() {
        let c = sample();
        assert_eq!(filter_features(&c, Some((121.05, 24.85, 121.06, 24.86)), None).len(), 1);
        assert!(feature_contains(&c.features[2], 121.05, 24.83));
        assert!(!feature_contains(&c.features[2], 121.3, 24.99));
        let ext = collection_extent(&c).unwrap();
        assert!(ext[0] <= 121.0 && ext[2] >= 121.3);
    }
    #[test] fn wfs_gml_and_layer_names() {
        assert_eq!(parse_layer_names("impact:shelters, villages"), vec!["shelters", "villages"]);
        let c = sample();
        let m = gml_member("shelters", 0, &c.features[0]);
        assert!(m.contains("gml:Point") && m.contains("121.3 24.99") && m.contains("<impact:name>A</impact:name>"));
        let m2 = gml_member("flood-shelters", 1, &c.features[1]);
        assert!(!m2.contains("gml:Point")); // null geometry: no fabricated position
        let m3 = gml_member("villages", 2, &c.features[2]);
        assert!(m3.contains("gml:Polygon"));
    }
    #[test] fn wms_axis_order() {
        let mut q = HashMap::new();
        q.insert("bbox".into(), "24.8,121.0,25.1,121.5".into());
        q.insert("crs".into(), "EPSG:4326".into());
        assert_eq!(wms_bbox(&q), Some((121.0, 24.8, 121.5, 25.1)));
        q.insert("crs".into(), "CRS:84".into());
        q.insert("bbox".into(), "121.0,24.8,121.5,25.1".into());
        assert_eq!(wms_bbox(&q), Some((121.0, 24.8, 121.5, 25.1)));
        assert!(parse_bbox("121.5,24.8,121.0,25.1").is_none());
    }
    #[test] fn ogc_collection_json_links() {
        let col = ogc_collection_json(&sample());
        assert_eq!(col["id"], "shelters");
        assert_eq!(col["numberMatched"], 3);
        assert!(col["links"][0]["href"].as_str().unwrap().ends_with("/items"));
        assert!(col["extent"]["spatial"]["bbox"].is_array());
    }
    #[test] fn build_collections_from_layers() {
        let cols = build_ogc_collections(
            "{\"type\":\"FeatureCollection\",\"features\":[{\"type\":\"Feature\",\"properties\":{},\"geometry\":null}]}",
            "{\"type\":\"FeatureCollection\",\"features\":[]}",
            "not json", &[], &HashMap::new());
        assert_eq!(cols.len(), 9);
        assert_eq!(cols[0].features.len(), 1);
        assert_eq!(cols[2].features.len(), 0); // missing/bad data: empty, cannot judge
    }
}

async fn health(State(app): State<Arc<App>>) -> Json<serde_json::Value> {
    Json(serde_json::json!({"status":"ok","address_points":app.points.len(),"villages":app.villages.len(),"shelters":app.shelters,"flood_shelters":app.flood_shelters,"resources":app.resources.len(),"conservation":app.conservation["counts"].clone()}))
}

#[cfg(target_os = "linux")]
fn malloc_trim() {
    extern "C" { fn malloc_trim(pad: usize) -> i32; }
    unsafe { malloc_trim(0); }
}
#[cfg(not(target_os = "linux"))]
fn malloc_trim() {}

// ---- Batch A flagship parity: local AI gate + evidence labelling ----
// Start/stop toggles only this service's AI gate (shared Ollama untouched).
// Load/temperature: >=90C defers, >=85C downshifts (see ai_status.rs);
// unreadable load/temperature is cannot_judge, never "idle/safe".
mod ai_status;
static AI_GATE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(true);
async fn ai_status_h() -> axum::Json<serde_json::Value> {
    axum::Json(ai_status::status_json(
        AI_GATE.load(std::sync::atomic::Ordering::Relaxed)))
}
async fn ai_start_h() -> axum::Json<serde_json::Value> {
    AI_GATE.store(true, std::sync::atomic::Ordering::Relaxed);
    ai_status_h().await
}
async fn ai_stop_h() -> axum::Json<serde_json::Value> {
    AI_GATE.store(false, std::sync::atomic::Ordering::Relaxed);
    ai_status_h().await
}
async fn evidence_h() -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({
        "schema": "tw-evidence-label/1",
        "evidence_classes": ["observed","satellite","model","registry",
                             "statistics","cannot_judge"],
        "pmtiles": "cannot_judge",
        "pmtiles_note_zh": "本套尚未整合 PMTiles 單檔圖磚，明示 cannot_judge，不假造；既有圖層/格式維持原狀",
        "pmtiles_note_en": "PMTiles single-file tiles are not integrated in this package yet: declared cannot_judge, never fabricated; existing layers/formats unchanged",
        "cannot_judge_note": "cannot_judge 不代表安全/良好；缺資料不臆測",
        "creator": "HHHuang", "license": "MIT"
    }))
}

#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() {
    let app = Arc::new(load_app());
    malloc_trim(); // 歸還啟動解析峰值（CSV/GeoJSON 暫存）給 OS
    // 週期清理過期快取並歸還 allocator 空閒頁，避免 RSS 只升不降
    {
        let app = app.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(600)).await;
                let expired = |at: &Instant, ttl: u64| at.elapsed() > std::time::Duration::from_secs(ttl);
                if app.alerts_cache.lock().unwrap().as_ref().is_some_and(|(at, _)| expired(at, 600)) {
                    *app.alerts_cache.lock().unwrap() = None;
                }
                if app.pop_cache.lock().unwrap().as_ref().is_some_and(|(at, _, _)| expired(at, 1800)) {
                    *app.pop_cache.lock().unwrap() = None;
                }
                if app.warn_cache.lock().unwrap().as_ref().is_some_and(|(at, _)| expired(at, 1800)) {
                    *app.warn_cache.lock().unwrap() = None;
                }
                if app.radar_cache.lock().unwrap().as_ref().is_some_and(|(at, _)| expired(at, 300)) {
                    *app.radar_cache.lock().unwrap() = None;
                }
                app.iow_cache.lock().unwrap().retain(|_, (at, _)| !expired(at, 600));
                if app.rain_cache.lock().unwrap().as_ref().is_some_and(|(at, _)| expired(at, 600)) {
                    *app.rain_cache.lock().unwrap() = None;
                }
                if app.water_alerts_cache.lock().unwrap().as_ref().is_some_and(|(at, _)| expired(at, 600)) {
                    *app.water_alerts_cache.lock().unwrap() = None;
                }
                malloc_trim();
            }
        });
    }
    let port: u16 = std::env::var("PORT").ok().and_then(|s| s.parse().ok()).unwrap_or(8888);
    let router = Router::new().route("/api/ai/status", axum::routing::get(ai_status_h)).route("/api/ai/start", axum::routing::post(ai_start_h)).route("/api/ai/stop", axum::routing::post(ai_stop_h)).route("/api/evidence", axum::routing::get(evidence_h))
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
        .route("/api/flood-shelters.geojson", get(flood_shelters_geojson))
        .route("/api/resources.geojson", get(resources_geojson))
        .route("/api/conservation/search", get(conservation_search))
        .route("/api/conservation/layers.geojson", get(conservation_layer))
        .route("/api/evac-maps", get(evac_maps_list))
        .route("/api/evac-maps/{id}", get(evac_map_file))
        .route("/api/water-stations.geojson", get(water_stations_geojson))
        .route("/api/alerts.geojson", get(alerts_geojson))
        .route("/api/pop.geojson", get(pop_geojson))
        .route("/api/cwa-warnings.geojson", get(cwa_warnings_geojson))
        .route("/api/radar.png", get(radar_png))
        .route("/api/iow/{kind}", get(iow_geojson))
        .route("/api/rain-stations.geojson", get(rain_stations_geojson))
        .route("/api/water-alerts", get(water_alerts))
        .route("/ogc", get(ogc_landing))
        .route("/ogc/conformance", get(ogc_conformance))
        .route("/ogc/collections", get(ogc_collections))
        .route("/ogc/collections/{id}", get(ogc_collection))
        .route("/ogc/collections/{id}/items", get(ogc_items))
        .route("/ogc/collections/{id}/items/{fid}", get(ogc_item))
        .route("/wfs", get(wfs))
        .route("/wms", get(wms))
        .with_state(app);
    let addr = service_core::resolve_bind(std::env::var("BIND_ADDR").ok().as_deref(), None, port);
    let listener = match service_core::runtime::make_listener(&addr).await {
        Ok(v) => v,
        Err(e) => { eprintln!("error: cannot bind {addr}: {e} (address already in use or invalid; set PORT or BIND_ADDR to a free address)"); std::process::exit(1); }
    };
    eprintln!("taoyuan-impact listening {}", listener.local_addr().map(|a| a.to_string()).unwrap_or_default());
    if let Err(e) = axum::serve(listener, router).await { eprintln!("error: server failed: {e}"); std::process::exit(1); }
}
