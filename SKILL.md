---
name: taoyuan-impact
description: "Taoyuan City disaster impact estimation: address-point and population counts inside a drawn polygon/circle, next-hour rainfall impact, shelters/resources/conservation-plan layers, NCDR/CWA alerts, radar, IoW water levels and alert judgement. 使用者問桃園某範圍（多邊形/圓）受影響門牌數/估計人口、未來1小時降雨影響、避難所/救災資源/保全計畫查詢、疏散避難圖、水位警戒判讀或桃園即時警戒圖層時。Use for Taoyuan impact estimation and disaster-preparedness layers."
---

# 桃園災害影響評估（taoyuan-impact）

**Taoyuan Disaster Impact Assessment** · Creator: HHHuang · License: MIT · Repo: https://github.com/thorughbred78ai-svg/taoyuan-impact

## 用途與觸發時機 / Purpose & when to use

地圖框選即算受影響門牌點（約111萬點，含商辦非戶數）與村里級估計人口；串CWA未來1小時降雨、NCDR/CWA警戒、雷達、雨量站、IoW水位、保全計畫/避難所/救災資源圖層。Auxiliary situational tool, not an official decision basis.

觸發：使用者問桃園某範圍（多邊形/圓）受影響門牌數/估計人口、未來1小時降雨影響、避難所/救災資源/保全計畫查詢、疏散避難圖、水位警戒判讀或桃園即時警戒圖層時。Use for Taoyuan impact estimation and disaster-preparedness layers.

## 安裝與啟動 / Install & run

```bash
git clone https://github.com/thorughbred78ai-svg/taoyuan-impact.git
cd taoyuan-impact
cargo run --release   # http://127.0.0.1:8888
# 或下載 GitHub Releases 的 Linux x86_64 binary 直接執行（若該 repo 有 release）
curl http://127.0.0.1:8888/health   # 先確認服務已啟動
```

環境變數 / Environment: `PORT`（預設8888）、`DATA_DIR`（預設`~/projects/taoyuan-impact/data`，資料檔取得見`data/README.md`）、`CWA_AUTH_CODE`（氣象署授權碼，降雨預報/警特報/雨量站必需，僅經環境變數注入、勿寫入程式碼/repo）。常駐服務（無閒置退出）；健康檢查是`/health`。

服務僅綁 `127.0.0.1:8888`、無登入。Agent 呼叫前先打健康檢查；連不上時先啟動服務（或確認 socket activation），不要假造結果。The service binds localhost only; health-check before calling and never fabricate results if it is down.

## API 端點 / API endpoints

完整說明見 [docs/API.md](docs/API.md)；MCP 包裝方式見 [mcp/README.md](mcp/README.md)（本 repo 未內建 MCP server，以 HTTP 呼叫為準）。

| 方法 Method | 路徑 Path | 說明 Description | 輸入 Input | 輸出 Output |
|---|---|---|---|---|
| GET | `/` | 地圖操作頁 Map UI | - | HTML |
| GET | `/health` | 健康檢查 | - | JSON {status,address_points,villages,shelters,flood_shelters,resources,conservation} |
| POST | `/households/polygon` | 多邊形內門牌點數 | `{"wkt_polygon":"POLYGON((lon lat,...))","overlap_ratio":0.2}` | JSON計數 |
| POST | `/population/polygon` | 多邊形估計人口（村里交集） | 同上 | JSON估計人口 |
| POST | `/area/polygon` | 多邊形面積 | 同上 | JSON面積 |
| POST | `/households/point` | 圓範圍門牌點數 | `{"longitude":121.3009,"latitude":24.9936,"radius":500,"overlap_ratio":0.2}`（radius公尺） | JSON計數 |
| POST | `/population/point` | 圓範圍估計人口 | 同上 | JSON估計人口 |
| POST | `/area/point` | 圓面積 | 同上 | JSON面積 |
| GET | `/api/rain-impact?threshold=20&overlap_ratio=` | 未來1小時降雨>門檻影響（需CWA_AUTH_CODE） | threshold mm、overlap_ratio | JSON {forecast_time,threshold_mm,cells,area_m2,households,population,max_mm,villages,geojson} |
| GET | `/api/villages.geojson` | 里界圖層（529里） | - | GeoJSON properties: district/village/population/households |
| GET | `/api/shelters.geojson` | 避難收容處所（405處） | - | GeoJSON name/address/capacity/disaster_types |
| GET | `/api/flood-shelters.geojson` | 水災避難據點附錄8（295處） | - | GeoJSON，無法定位者geometry=null並列unlocated |
| GET | `/api/resources.geojson?category=fire\|police\|hospital\|welfare\|gate` | 救災資源點位（814筆） | 省略category回全部 | GeoJSON+counts |
| GET | `/api/conservation/search?q=&limit=` | 保全計畫關鍵字查詢 | q空白分隔多關鍵字AND、limit | JSON {query,total,results,counts,source}；無法定位lon/lat=null；無個資欄位 |
| GET | `/api/conservation/layers.geojson?layer=villages\|hotspots\|flood\|pumps\|water-stations` | 保全計畫圖層 | layer必填其一 | GeoJSON |
| GET | `/api/evac-maps?q=` | 附錄7疏散避難圖清單（24張） | q區/里關鍵字AND | JSON清單含download_url（圖檔在data/evac-maps，不入repo） |
| GET | `/api/evac-maps/{id}` | 疏散避難圖PNG | id見清單；?download=1附件下載 | image/png |
| GET | `/api/water-stations.geojson` | 附錄11水位站及警戒水位（111站） | - | GeoJSON name/river/district/level1/level2 |
| GET | `/api/alerts.geojson` | NCDR示警範圍（桃園降雨/颱風，快取10分） | - | GeoJSON+updated_at/active_alerts/message |
| GET | `/api/pop.geojson?range=3d\|week` | CWA鄉鎮降雨機率（需授權碼，快取30分） | range: 3d\|week | GeoJSON+periods；properties.pop為各時段機率陣列 |
| GET | `/api/cwa-warnings.geojson` | CWA天氣警特報（桃園颱風/降雨，需授權碼，快取30分） | - | GeoJSON+message |
| GET | `/api/radar.png` | CWA雷達回波校正圖（免金鑰，快取5分） | - | image/png（Mercator校正） |
| GET | `/api/iow/river.geojson` | IoW河川/區排水位（桃園，快取10分） | 亦可watergate/groundwater，同格式/api/iow/{kind}.geojson | GeoJSON+kind/label/total/fresh_1h |
| GET | `/api/rain-stations.geojson` | CWA自動雨量站（桃園47站，需授權碼，快取10分） | - | GeoJSON各累積時距雨量 |
| GET | `/api/water-alerts` | 水位警戒判讀（IoW vs附錄11，快取10分） | - | JSON配對/可判讀/超警戒alerts與影響估算；incomparable=無法判讀不代表安全 |
| GET | `/ogc` | OGC API - Features landing（v0.4.0） | - | JSON links（collections/wfs/wms） |
| GET | `/ogc/conformance` | OGC conformance | - | JSON conformsTo（core/oas30/geojson） |
| GET | `/ogc/collections` | 9 collections 清單（共2,502筆） | - | JSON collections（id/title雙語/description/extent/numberMatched/links） |
| GET | `/ogc/collections/{id}` | 單一 collection | id=villages\|shelters\|flood-shelters\|resources\|conservation-villages\|conservation-hotspots\|flood-history\|pumps\|water-stations | JSON；未知id 404 |
| GET | `/ogc/collections/{id}/items?bbox=&limit=&offset=&q=` | collection features | bbox=minLon,minLat,maxLon,maxLat；limit預設100上限1000；q properties子字串（不分大小寫） | GeoJSON FeatureCollection+numberMatched/numberReturned/links；feature id=f{index}；無法定位者geometry=null且bbox排除 |
| GET | `/ogc/collections/{id}/items/{fid}` | 單一 feature | fid=f{index} | GeoJSON Feature；未知404 |
| GET | `/wfs?service=WFS&version=2.0.0&request=` | WFS 2.0 | request=GetCapabilities\|DescribeFeatureType\|GetFeature；GetFeature需typeNames=impact:{id}（可多個，逗號分隔，上限9）、bbox/count/startIndex/q、outputFormat含json回GeoJSON | XML capabilities/schema、GML或GeoJSON；缺typeNames/未知圖層400 |
| GET | `/wms?service=WMS&version=1.3.0&request=` | WMS 1.3 | request=GetCapabilities\|GetMap\|GetFeatureInfo；GetMap需layers={id}（上限9）、bbox、crs=CRS:84（lon,lat）或EPSG:4326（lat,lon）、width/height、format=image/svg+xml\|image/bmp；GetFeatureInfo加i/j像素 | XML capabilities、SVG（點/多邊形）/BMP（僅點）/GeoJSON（最近點或包含多邊形）；缺layers/未知圖層400 |

## curl 範例 / Examples

```bash
curl http://127.0.0.1:8888/health
curl -X POST http://127.0.0.1:8888/population/point -H 'content-type: application/json' -d '{"longitude":121.3009,"latitude":24.9936,"radius":500,"overlap_ratio":0.2}'
curl 'http://127.0.0.1:8888/api/rain-impact?threshold=20'
curl -G http://127.0.0.1:8888/api/conservation/search --data-urlencode 'q=大園' -d 'limit=20'
curl http://127.0.0.1:8888/api/water-alerts
curl http://127.0.0.1:8888/ogc/collections
curl 'http://127.0.0.1:8888/ogc/collections/shelters/items?bbox=121.29,24.98,121.32,25.01&limit=10'
```

## 輸入輸出 / Input & output notes

座標WGS84 lon/lat；overlap_ratio預設0.2（村里交集達門檻整里人口計入）。GeoJSON端點回application/geo+json，圖層檔不存在時回空FeatureCollection。啟動需data/資料檔（門牌/村里等，見data/README.md），缺檔功能降級而非假造。

## 限制 / Limitations

- 人口為村里級粗估（平均約4,460人/里），小範圍誤差大；門牌數含商辦/單位，不等同戶籍戶數。
- 淹水潛勢為整備情境非即時預報；水位警戒判讀有基準尺度限制，incomparable/未配對不代表安全。
- 附錄7圖檔（data/evac-maps）與部分資料檔不入repo，需依data/README.md準備；CWA相關端點無授權碼會失敗。
- 輔助研判工具，輸出不應作為行政決策唯一依據；正式警戒以水務局/氣象署發布為準。

## 安全 / Safety

僅綁127.0.0.1、無登入。CWA_AUTH_CODE只經環境變數注入，Agent勿寫入任何檔案/repo/對話；保全計畫個資（里長/保管人姓名電話）已於解析時丟棄，勿嘗試還原或索取。勿更動data/資料檔內容來「修正」結果。

- 不要把任何金鑰/token 寫入本檔、README、程式碼或 commit；需要金鑰時用環境變數或單次請求帶入，範例一律佔位符。Never commit keys/tokens; use environment variables or per-request fields with placeholders in docs.
- 本工具為輔助參考，AI 產出須經使用者專業判斷，不得作為行政處分/正式判定之唯一依據。AI output requires professional human judgment and must not be the sole basis for official decisions.

## 雙語摘要 / Bilingual summary

- 繁體中文：桃園災害影響評估，本機 Rust axum 服務（`http://127.0.0.1:8888`），端點與限制如上表；先健康檢查、再呼叫、結果附限制說明。
- English: Taoyuan Disaster Impact Assessment, a local Rust axum service at `http://127.0.0.1:8888`. Health-check first, call the endpoints above, and report results together with the stated limitations.
