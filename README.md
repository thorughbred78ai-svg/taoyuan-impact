# Taiwan Disaster Impact — Who is affected when water rises?

Part of the Taiwan disaster-resilience & civic-tech open-data suite (flood/typhoon impact, Taoyuan pilot data). See [Taiwan Disaster Resilience & Civic Tech Open Data](https://thorughbred78ai-svg.github.io/resilience.html). `cannot_judge` never means safe.

![Demo](docs/demo.gif)

## Docker (one command)

```bash
docker run --rm -p 127.0.0.1:8888:8888 ghcr.io/thorughbred78ai-svg/taoyuan-impact:latest
# then open http://127.0.0.1:8888/
```

Or build locally: `docker compose up --build`. The container binds
`0.0.0.0:8888` internally; the example publishes on loopback only.
This service has no login by default — do not expose it to the public
internet without a reverse proxy / access control. Docker 一鍵啟動如上；
預設僅綁本機，對外暴露前請加存取控制。


> **Pain point:** Responders need affected addresses and population, not just rainfall. This map-based tool combines address points, village population, shelters and CWA rain forecasts.

[English](#english) | [繁體中文](#zh-tw)

**One-line install:** `git clone https://github.com/thorughbred78ai-svg/taoyuan-impact && cd taoyuan-impact && cargo run --release → http://127.0.0.1:8888`

![screenshot](docs/screenshot.png)

## Use cases / When to use

- Estimate affected addresses and population when heavy rain or flooding is forecast.
- Plan shelter and resource coverage against address-point density.
- Query impact layers through OGC/WFS/WMS interfaces.

Not for: Preparedness estimation only, not an official warning or evacuation order; address points include commercial addresses and population is village-level, and cannot-judge areas are not safe.

## Architecture

![Taiwan Disaster Impact architecture: 1.11 million address points, village population, CWA next-hour rain forecasts and shelter/resource layers feed a Rust spatial engine computing affected addresses and estimated population, shown on a bilingual MapLibre map and via OGC/WFS/WMS interfaces.](docs/architecture.png)

<details>
<summary>Architecture diagram source (Mermaid)</summary>

```mermaid
flowchart LR
  DATA[Address points + village population] --> ENGINE[Rust spatial engine]
  RAIN[CWA next-hour rain forecast] --> ENGINE
  ENGINE --> MAP[MapLibre map: affected addresses/population]
  ENGINE --> OGC[OGC Features / WFS / WMS]
```

</details>


**Ecosystem:** [Taiwan GIS AI](https://github.com/thorughbred78ai-svg/taiwan-gis-ai) · [Gov Data MCP](https://github.com/thorughbred78ai-svg/taiwan-gov-data-mcp) · [Showcase](https://thorughbred78ai-svg.github.io/)

---

<a id="zh-tw"></a>

# 台灣災害影響評估（taoyuan-impact）

[繁體中文](#繁體中文) | [English](#english)

## 繁體中文

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Release](https://img.shields.io/github/v/release/thorughbred78ai-svg/taoyuan-impact)](https://github.com/thorughbred78ai-svg/taoyuan-impact/releases)
[![Rust](https://img.shields.io/badge/Rust-axum-orange?logo=rust)](https://www.rust-lang.org/)

![台灣災害影響評估主畫面 / Screenshot](docs/screenshot.png)

**快速啟動 / Quick start**（Linux x86_64 預編譯版 / prebuilt binary）：

```bash
curl -L https://github.com/thorughbred78ai-svg/taoyuan-impact/releases/download/v1.0.0/taoyuan-impact-v1.0.0-linux-x86_64.tar.gz | tar xz && ./taoyuan-impact
# 開啟 http://127.0.0.1:8888  (open in browser; PORT env var to change)
```

或由原始碼建置 / Or build from source: `cargo run --release`



創作者：**HHHuang**｜授權：MIT

頁首已確認無機關標誌圖檔，僅文字標題。

單一 Rust axum 服務，在地圖上框選任意範圍即時計算受影響**門牌數與估計人口**，
並可串接中央氣象署「未來1小時降雨預報」（F-B0046-001），自動圈出轄區
超過雨量門檻的預報區域並計算影響門牌/人口與涵蓋里別，輔助水患防災研判。

## 語言切換

頁首有 **繁中 / EN** 按鈕，可即時切換繁體中文/English：介面字串（標題/標籤/按鈕/選項/placeholder/tooltip/圖層名稱/圖例/結果表頭/錯誤訊息）雙語，切換自動重繪結果，偏好存 localStorage（`taoyuan-impact-lang`）。資料中的專有名詞（里名、避難所與設施名稱、站名、地址、NCDR/CWA 官方示警原文）保留中文原文，區名以羅馬拼音呈現（如 Taoyuan、Zhongli、Dayuan、Guanyin）；API 回應與儲存資料不變。

## 功能

- 地圖頁（MapLibre GL JS）：多邊形/矩形/圓形框選自動計算面積、門牌數、估計人口；
  桃園 13 區快速定位；人口重疊門檻（overlap_ratio）滑桿即時重算
- 未來1小時降雨影響：門檻 10/20/30/50mm 可選，預報格點上圖並自動計算影響範圍
- 即時影像連結：「圖層」頁籤新增即時影像連結卡，連至 tw.live 水利署防災即時影像（河川/水門/滯洪池 https://tw.live/wra/taoyuan/）、水利署防災即時影像全國入口（https://tw.live/wra/）、即時影像監視器（https://tw.live/city/taoyuancity/）與即時影像監視器全國入口（https://tw.live/），皆於新分頁開啟並標示來源；本站僅提供連結入口，不內嵌串流、不標示攝影機座標，影像來源與畫面以 tw.live 及其彙整之機關來源為準
- 水災保全計畫查詢：水災危險潛勢地區保全計畫（115年4月版）關鍵字快速查詢
  （區/里/避難處所/防汛熱點/重大淹水地區/抽水機預佈），點選地圖定位；
  保全里界依保全人數著色、防汛熱點/淹水地區/抽水機預佈點位圖層；
  附錄7 疏散避難圖單獨查詢/預覽/下載 PNG（12區＋12里簡介圖共 24 張）；
  附錄8 水災避難據點獨立圖層（295 處，定位 292 處）；
  附錄11 水位站及警戒水位圖層（111 站，一/二級警戒水位）
- OGC 標準介面（v0.4.0）：靜態圖層以 OGC API - Features（`/ogc`、`/ogc/collections`、`/ogc/collections/{id}/items?bbox=&limit=&offset=&q=`，GeoJSON）、WFS 2.0（`/wfs` GetCapabilities/DescribeFeatureType/GetFeature，GML 或 GeoJSON）與 WMS 1.3（`/wms` GetCapabilities/GetMap SVG·BMP/GetFeatureInfo）發布，共 9 collections、2,502 筆：villages 529（里界簡化約15m）、shelters 405、flood-shelters 295（3 處無法定位 geometry=null，bbox/WMS 排除，不代表不存在）、resources 814、conservation-villages 123、conservation-hotspots 148（計畫155，僅已定位）、flood-history 66（計畫69，僅已定位）、pumps 11（計畫14，僅已定位）、water-stations 111（警戒水位為計畫表值非即時值）。資料檔缺失時 collection 為空集合，空結果＝無法判讀，不代表安全
- 啟動載入桃園門牌約 111 萬點（TWD97→WGS84 自行反算）+ 529 村里人口，
  grid 空間索引，常駐記憶體約 22MB（2026-12-25 優化：門牌點 i32 定點壓縮
  ×1e7 並依格排序以 ranges 索引、CSV 串流逐行讀取、村里 GeoJSON 型別化解析、
  tokio worker 2、啟動後與每 10 分鐘 malloc_trim 並清理過期快取；
  優化前約 74MB、啟動峰值 158MB → 優化後 RSS 約 22MB、峰值約 21MB，
  計算結果不變），取代原 Docker 三容器（Dash/FastAPI/PostGIS 約 223MiB）

## 架構

- Rust + axum + tokio + serde_json，靜態地圖頁內嵌 binary
- 綁定 `127.0.0.1:8888`（環境變數 `PORT` 可改）
- 人口交集面積：查詢多邊形耳切三角化 + Sutherland–Hodgman 裁剪村里環精確計算；
  達 overlap 門檻（預設 0.2）整里人口計入

## 建置與執行

```bash
cargo build --release
# 準備資料檔（見 data/README.md），放至 data/ 或以 DATA_DIR 指定目錄
# 申請氣象署授權碼：https://opendata.cwa.gov.tw/
CWA_AUTH_CODE=<你的授權碼> ./target/release/taoyuan-impact
# 開啟 http://127.0.0.1:8888/
```

環境變數：

| 變數 | 說明 | 預設 |
|---|---|---|
| `CWA_AUTH_CODE` | 氣象署開放資料授權碼（降雨預報必需，勿寫入程式碼） | 無 |
| `DATA_DIR` | 資料檔目錄 | `~/projects/taoyuan-impact/data` |
| `PORT` | 監聽 port | 8888 |

## API

| 方法 | 路徑 | 說明 |
|---|---|---|
| GET | `/` | 地圖操作頁 |
| GET | `/health` | 健康檢查 |
| POST | `/households/polygon`、`/population/polygon`、`/area/polygon` | JSON `{"wkt_polygon":"POLYGON((lon lat,...))","overlap_ratio":0.2}` |
| POST | `/households/point`、`/population/point`、`/area/point` | JSON `{"longitude":121.3009,"latitude":24.9936,"radius":500,"overlap_ratio":0.2}` |
| GET | `/api/rain-impact?threshold=20` | 未來1小時 >門檻 mm 區域 GeoJSON + 面積/門牌/人口/里別/最大雨量/預報時間 |
| GET | `/api/villages.geojson` | 里界圖層（529 里，properties: district/village/population/households） |
| GET | `/api/shelters.geojson` | 避難所圖層（405 處，properties: name/address/capacity/disaster_types） |
| GET | `/api/flood-shelters.geojson` | 水災避難據點圖層（附錄8 共 295 處，properties: name/district/village/address/capacity/capacity_raw/source/plan_page/in_social_shelters/social_shelter_name/locate_method/locate_precision/locate_note；無法定位 3 處 geometry 為 null，頂層 counts/unlocated 列明） |
| GET | `/api/resources.geojson?category=fire\|police\|hospital\|welfare\|gate` | 救災資源點位（814 筆，省略 category 回全部，附 counts；properties: category/name/address/phone/extra） |
| GET | `/api/conservation/search?q=大園&limit=50` | 保全計畫關鍵字查詢（保全地區/防汛熱點/重大淹水/抽水機預佈，空白分隔多關鍵字 AND；含定位座標與 locate_method，無法定位者 lon/lat 為 null） |
| GET | `/api/conservation/layers.geojson?layer=villages\|hotspots\|flood\|pumps\|water-stations` | 保全計畫圖層（保全里界著色/防汛熱點/重大淹水地區/抽水機預佈/附錄11水位站點位） |
| GET | `/api/evac-maps?q=大園` | 附錄7 疏散避難圖清單（24 張：12區＋12里；q 區/里關鍵字，空白分隔 AND） |
| GET | `/api/evac-maps/{id}.png` | 疏散避難圖圖檔 PNG（id 見清單；`?download=1` 附件下載，中文檔名） |
| GET | `/api/water-stations.geojson` | 附錄11 水災應變水位站（111 站，properties: name/river/district/level1/level2） |
| GET | `/api/alerts.geojson` | NCDR 即時示警範圍（桃園降雨/颱風相關，快取10分鐘） |
| GET | `/api/radar.png` | CWA 雷達回波透明圖層 O-A0058-005，服務端 Mercator 校正（快取5分鐘） |
| GET | `/api/pop.geojson?range=3d\|week` | CWA 鄉鎮降雨機率（13區，F-D0047-005/007，快取30分鐘） |
| GET | `/api/cwa-warnings.geojson` | CWA 天氣警特報（轄區颱風/降雨，W-C0033-001/002，快取30分鐘） |
| GET | `/api/iow/river.geojson`、`/api/iow/watergate.geojson`、`/api/iow/groundwater.geojson` | 水利署 IoW 即時測值（河川水位/閘門/地下水位，桃園，快取10分鐘） |
| GET | `/api/rain-stations.geojson` | CWA 自動雨量站即時雨量 O-A0002-001（轄區47站，10分鐘/1/3/6/12/24小時累積，快取10分鐘，失敗回舊快取） |
| GET | `/api/water-alerts` | 水位警戒判讀：IoW即時水位 vs 附錄11一/二級警戒（配對/可判讀/超警戒清單含影響估算，快取10分鐘） |
| GET | `/ogc`、`/ogc/conformance`、`/ogc/collections`、`/ogc/collections/{id}`、`/ogc/collections/{id}/items?bbox=&limit=&offset=&q=`、`/ogc/collections/{id}/items/{fid}` | OGC API - Features（v0.4.0，9 collections 共2,502筆，GeoJSON；bbox 為 minLon,minLat,maxLon,maxLat） |
| GET | `/wfs?service=WFS&version=2.0.0&request=GetCapabilities\|DescribeFeatureType\|GetFeature&typeNames=impact:shelters&bbox=&count=&outputFormat=` | WFS 2.0（GML 預設，outputFormat 含 json 回 GeoJSON） |
| GET | `/wms?service=WMS&version=1.3.0&request=GetCapabilities\|GetMap\|GetFeatureInfo&layers=shelters&bbox=&crs=CRS:84&width=&height=&format=image/svg+xml` | WMS 1.3（GetMap SVG 點/多邊形、image/bmp 僅點；EPSG:4326 軸序 lat,lon、CRS:84 為 lon,lat） |

## 資料來源

- 門牌：桃園資料開放平台「門牌位置坐標資料」（民政局）
- 人口：內政部戶政司村里人口（ODRP014）+ 國土測繪中心村里界圖
- 降雨預報：中央氣象署 F-B0046-001 未來1小時雷達定量降雨預報格點
- 雷達回波：中央氣象署 O-A0058-005 雷達整合回波透明圖層（免金鑰）；鄉鎮降雨機率 F-D0047-005/007；
  天氣警特報 W-C0033-001/002（需授權碼，經環境變數注入）
- 保全計畫：地方政府「水災危險潛勢地區保全計畫」（中華民國115年4月版，
  經濟部水利署防災資訊服務網 https://fhy.wra.gov.tw/disaster/Uploads/Download/%E6%B0%B4%E7%81%BD%E4%BF%9D%E5%85%A8%E8%A8%88%E7%95%AB/%E6%A1%83%E5%9C%92%E5%B8%82%E6%B0%B4%E7%81%BD%E4%BF%9D%E5%85%A8%E8%A8%88%E7%95%AB.pdf ）；
  表2-1/表3-1/附錄2/附錄3/附錄7/附錄11 結構化擷取為 `data/taoyuan_conservation.json`
  （`data/build_conservation.py` 可重建，PDF 原檔不入 repo）；
  附錄8 水災避難據點擷取為 `data/taoyuan_flood_shelters.geojson`
  （`data/build_flood_shelters.py` 可重建，聯絡人/聯絡電話解析時丟棄）。
  附錄7 疏散避難圖擷取 PNG 存 `data/evac-maps/`（約 23MB，不入 repo，
  重跑建置腳本即重新擷取）；附錄11 水位站座標為表內 LON/LAT。
  里長姓名、聯絡電話、抽水機保管人與電話等個人資料於解析時直接丟棄，未存入資料檔
- 即時影像：tw.live（https://tw.live/）彙整之水利署防災即時影像（https://tw.live/wra/，桃園頁 https://tw.live/wra/taoyuan/）與即時影像監視器（桃園頁 https://tw.live/city/taoyuancity/）；本站僅連結入口，未取得串流或攝影機座標
- 資料檔取得與放置方式見 `data/README.md`

## 精度限制

- 人口為**村里級**近似（平均約 4,460 人/里），小範圍估計誤差較大，
  overlap 門檻影響明顯，請理解為粗估
- 「門牌數」為門牌點數（含商辦/單位等非住宅門牌），不等同戶籍戶數
- 本工具為輔助研判，輸出不應作為行政決策之唯一依據

## 致謝

概念源自臺南市政府公共程式「災害影響評估平台」
（[tainancity/tainanthon2024-water-resource-map-application](https://github.com/tainancity/tainanthon2024-water-resource-map-application)，MIT），
本專案以 Rust 重新實作並換用桃園資料、新增降雨預報串接。

## 圖層

地圖頁右側面板分三頁籤：**分析**（框選影響計算、13區定位、未來1小時
降雨預報影響人口）、**圖層**、**查詢**（保全計畫關鍵字、疏散避難圖）；
面板可由頁首「☰ 面板」收合讓地圖全寬，窄螢幕自動改地圖在上、面板在下。

「圖層」頁籤：圖層分五組摺疊（基本圖資／災害潛勢／即時監測／預警預報／
整備資源，分組標題徽章顯示已啟用數），可關鍵字搜尋過濾圖層；
一鍵情境組合「防汛應變」（淹水潛勢＋保全里界＋水位站警戒＋雨量站＋
雷達回波＋NCDR示警）、「疏散整備」（避難所＋水災避難據點＋保全里界＋救災資源）、
「全部關閉」；已啟用圖層圖例集中顯示於圖層頁籤上方。勾選才載入（預設關閉）：

- **里界圖層**：529 里界線，點擊顯示區里名、人口、戶數。
  `GET /api/villages.geojson`（座標簡化約 15m，約 0.46MB）
- **避難所圖層**：405 處天然災害避難收容處所標記，點擊顯示名稱、地址、
  容納人數（室內/室外）、適用災害。
  `GET /api/shelters.geojson`（約 0.14MB，資料檔隨 repo 附上）
  來源：地方政府「115年天然災害避難收容處所一覽表」（社會局，
  經緯度/容納人數欄位），轉為 `data/taoyuan_shelters_115.geojson`
- **水災避難據點圖層（附錄8）**：勾選「水災避難據點（附錄8，295處）」顯示
  保全計畫附錄8「水災避難據點位置表」295 處（原始 303 列去重 8 列中壢公園/綠地，
  12 區，復興區未收錄；中壢 97、桃園 72、大溪 23、平鎮/龍潭各 22、蘆竹 17、
  八德 9、楊梅/龜山各 8、觀音/新屋各 7、大園 3），桃紅菱形標記與避難所橘色圓點
  區分，點擊顯示名稱、區里、地址、收容人數（含室外/指定開設註記）、計畫頁碼、
  是否亦在社會局名單、定位方式與精度。與社會局避難所圖層（405 處全市天然災害
  避難收容處所）差異：附錄8 中 178 處亦在社會局名單（名稱精確 161＋名稱近似 15
  ＋地址相同 2，沿用其座標），另 117 處不在該名單（多為中壢區公園綠地與各區
  活動中心，以門牌/巷弄/路口/街道/里中心/地標近似定位，popup 註明方式與精度）。
  定位 292/295 處（98.98%）；無法定位 3 處（中壢區吉林公園、新街溪公園、
  六和兒童公園，地址為地號/地標描述且門牌資料無對應街名）geometry 為 null，
  列於 API 頂層 `unlocated`，地圖不顯示。收容人數 6 處表內空白/「-」為 null。
  `GET /api/flood-shelters.geojson`（約 194KB，資料檔隨 repo 附上；
  `data/build_flood_shelters.py` 可重建，聯絡人/聯絡電話解析時丟棄、未存入）
- **淹水潛勢圖圖層**：經濟部水利署第三代淹水潛勢圖（水利空間資訊服務平台
  WMS 圖磚疊加，免金鑰，2022/08/15 上架）。10 種定量降雨情境可選
  （6小時 150/250/350mm、12小時 200/300/400mm、24小時 200/350/500/650mm，
  預設 24小時 350mm），透明度可調，附淹水深度圖例
  （0.3-0.5／0.5-1.0／1.0-2.0／2.0-3.0／>3.0 公尺）。
  WMS：`https://maps.wra.gov.tw/arcgis/services/WMS/GIC_WMS/MapServer/WMSServer`
  （圖層名如 `flood_350mm_24hr`）。此為情境模擬成果，僅供防災整備參考，
  非即時淹水預報；使用限制依「水災潛勢資料公開辦法」。
- **即時示警範圍圖層**：民生示警公開資料平台（NCDR）公開 ATOM feed
  （`https://alerts.ncdr.nat.gov.tw/RssAtomFeed.ashx`，免登入）+ CAP 檔。
  服務端篩生效中示警（feed 回溯 7 天）、以 CAP references 排除已被
  Update/Cancel 取代的舊示警，僅保留桃園相關且為降雨/淹水/颱風類
  示警（強風、低溫、土石流、地震、道路封閉、水庫放流等不顯示），
  依嚴重程度著色
  （Extreme/Severe/Moderate/Minor），點擊顯示標題、發布單位、生效/到期、
  說明與連結。`GET /api/alerts.geojson`（快取 10 分鐘；回傳含
  `updated_at`/`active_alerts`/`message`）。CAP 多數僅有鄉鎮 geocode
  無 polygon，此時以該區村里界組 MultiPolygon 呈現
  （`geometry_source: district-villages`）；有 polygon/circle 者用原始範圍。
- **雷達回波圖層**：中央氣象署雷達整合回波透明圖層 O-A0058-005
  （較大範圍，免金鑰，約每 10 分鐘更新）。官方範圍經度
  115.00–126.50、緯度 17.75–29.25，3600×3600 等經緯度線性格網
  （格線實測間距 313px＝1°，直線 118–125°E、橫線 21–27°N 吻合）。
  MapLibre GL JS imageOverlay 以 Web Mercator 拉伸，直接疊加緯度誤差約
  0.12°，故服務端 `GET /api/radar.png` 逐列重投影至 Mercator 後
  提供（快取 5 分鐘），前端 bounds [[17.75,115],[29.25,126.5]]，
  校正後列誤差 ≤2px（約 0.006°）。透明度可調。
- **鄉鎮降雨機率圖層**：中央氣象署鄉鎮天氣預報，桃園 13 區界著色
  （藍色階 0-100%），時段可選。未來3天 3 小時降雨機率（F-D0047-005，
  32 時段）／未來1週 12 小時降雨機率（F-D0047-007，15 時段）切換，
  點擊顯示該區該時段降雨機率。`GET /api/pop.geojson?range=3d|week`
  （快取 30 分鐘；回傳含 `periods` 時段表，各區 `properties.pop` 為
  對應時段機率陣列）。註：氣象署無公開 QPF 雨量格點
  （F-B0046 僅 001 未來1小時），鄉鎮預報僅降雨機率、無雨量 mm。
- **天氣警特報圖層**：中央氣象署天氣警特報 W-C0033-002（特報全文+
  影響地區，篩含轄區）為主、W-C0033-001（縣市警特報清單）為輔，
  僅顯示颱風/降雨相關警特報（強風、低溫等不顯示），
  依現象著色（豪雨紅/大雨橘/颱風深紅），
  點擊顯示生效/到期與特報全文。`GET /api/cwa-warnings.geojson`
  （快取 30 分鐘；回傳含 `message`）。警特報以縣市為單位，
  範圍呈現為全市，非鄉鎮級。
- **救災資源點位圖層**：勾選「救災資源點位」後以分類子勾選載入
  （預設全選），不同顏色標記，點擊顯示名稱、地址、電話（若有）：
  消防分隊 50（紅，桃園資料開放平台消防局駐地位置圖 2022-09-15 +
  通訊錄電話）、警察機關 94（藍，警政署各警察(分)局分駐(派出)所
  地址電話經緯度資料 115-12-24，TWD97 轉 WGS84）、醫院/衛生所 34
  （綠，衛生局醫療院所名單 2026-09-18 篩醫學中心/區域/地區醫院/
  衛生所，原資料無座標，以桃園門牌點位地址比對定位 34/36）、
  社福機構 606（紫，衛福部社會福利機構 dataset 165355，
  2026-03-10，含經緯度，篩轄區並去重）、水門 30（青，水務主管機關
  管理水門資訊 2025-05-29，含經緯度）。
  `GET /api/resources.geojson?category=fire|police|hospital|welfare|gate`
  （省略 category 回全部 814 筆，附 `counts`；資料檔
  `data/taoyuan_resources.geojson` 約 224KB 隨 repo 附上，
  來源明細見 `data/README.md`）。註：水務主管機關「抽水機」資料集僅
  名稱/數量無位置，未納入；消防駐地資料為 2022 年版，
  新設分隊可能未收錄。

- **水災保全計畫圖層與查詢**：地圖頁右側「水災保全計畫關鍵字查詢」輸入
  區/里/避難處所/熱點關鍵字即時列出符合項目（`GET /api/conservation/search?q=`），
  點選地圖定位並顯示詳情；圖層勾選：
  保全地區里界（表2-1 共 124 筆保全紀錄，依里聚合保全戶數/人數著色，
  ≤5/≤20/≤50/≤100/>100 人五級，點擊顯示保全戶數人數與避難處所）、
  防汛熱點（附錄3 共 155 處）、近三年重大淹水地區（附錄2 共 69 處）、
  移動式抽水機預佈地點（表3-1 共 14 處，僅預佈位置與尺寸/數量）。
  點位以避難所/設施座標、門牌比對、路口近似、街道中位點或里界中心定位
  （popup 註明定位方式），無法定位者僅查詢呈現並註明。
  `GET /api/conservation/layers.geojson?layer=villages|hotspots|flood|pumps|water-stations`。
  來源：地方政府「水災危險潛勢地區保全計畫」115年4月版（連結見資料來源）；
  個人資料（里長姓名/聯絡電話/保管人電話）未擷取、未呈現。

- **疏散避難圖查詢與下載（附錄7）**：查詢卡片下方「疏散避難圖查詢」輸入區/里
  （如大園、後厝里）即時列出符合圖檔，點選預覽並可下載 PNG。
  計畫附錄7 收錄鄉鎮市級 12 區疏散避難圖（復興區未收錄）與各轄區各里
  簡介圖 12 里（每區 1 里：大智里/後厝里/崁津部落/興平里/北勢里/大林里/
  後湖里/水美里/楓樹里/新莊里/上華里/觀音里），共 24 張，200dpi 擷取含標題。
  `GET /api/evac-maps?q=` 清單、`GET /api/evac-maps/{id}.png?download=1` 下載；
  圖檔存 `data/evac-maps/` 不入 repo，重跑 `data/build_conservation.py` 重新擷取。

- **水位站及警戒水位圖層（附錄11）**：圖層勾選「水位站及警戒水位」顯示
  111 站（水務主管機關水災應變水位站，座標為表內 LON/LAT，定位率 100%），
  點擊顯示站名/水系/位置/一級與二級警戒水位（公尺）。
  `GET /api/water-stations.geojson`（或 layers.geojson?layer=water-stations）。
  註：警戒水位為計畫表定值，非即時水位；部分站水系欄原表空白。
  勾選時同時載入警戒判讀（見下），超一級站紅色、超二級站橘色醒目標示，
  popup 顯示 IoW 即時水位與判讀結果。

- **水位警戒判讀**：`GET /api/water-alerts` 比對 IoW 河川/區排水位即時值
  與附錄11 一/二級警戒水位。配對方法：站名正規化（去空白/尾字「站」）
  完全一致優先，其次座標距離 ≤100m，同一 IoW 站只配一站
  （2026-12-24 實測配對 67/111 站：名稱 65、座標 2）。
  **基準限制（重要）**：附錄11 警戒值多為絕對高程（8~241m），
  滯洪池/區排站為水深尺度（≤4.62m）；IoW 市府站即時值多為相對水深
  （0~2m），農田水利署埤塘站為絕對高程。尺度不一致直接比對會永遠
  不超限、造成假安全，故僅警戒值 ≤5m（水深尺度）或 IoW 值 >5m
  （絕對高程型）者納入判讀（實測可判讀 16 站），其餘標記
  `incomparable` 無法判讀（51 站，不代表安全），未配對 44 站。
  超警戒（即時值 ≥ 一/二級）列於 `alerts`（站名/即時水位/警戒值/
  超限量/時間/座標），並附周邊影響估算：所在里保全戶數/人數
  （表2-1 依里聚合）＋半徑 1km 人口（村里交集 ≥20% 整里計入）/門牌數。
  測值逾 2 小時標記 `stale`。地圖頁載入即查詢，有超警戒才顯示頁首
  紅色警示橫幅（列站名與超限量，點選定位並開啟水位站圖層），
  無超警戒不顯示。判讀為輔助研判，正式警戒發布以水務主管機關公告為準。

- **雨量站即時雨量圖層**：圖層（即時監測組）勾選「雨量站即時雨量（氣象署）」
  載入中央氣象署自動雨量站 O-A0002-001 轄區 47 站，
  依 1 小時累積雨量分級著色（0/≤10/≤20/≤40/≤60/>60mm，無資料灰色），
  點擊顯示站名/區與 10分鐘/1/3/6/12/24 小時累積雨量及觀測時間；
  集中圖例同步顯示。`GET /api/rain-stations.geojson`，服務端快取 10 分鐘、
  抓取失敗回舊快取；負值（無資料）轉 null。需 `CWA_AUTH_CODE` 環境變數。

- **水利署 IoW 即時感測圖層**：圖層勾選「河川/區排水位站即時水位（水利署 IoW）」
  「閘門即時開度/水位（水利署 IoW）」「地下水位站（水利署 IoW）」載入
  經濟部水利署水資源物聯網（iot.wra.gov.tw）水文開放資料 API v2 即時測值，
  點擊顯示站名/區/水系/測值與時間/管理單位；測值逾 1 小時者灰色標示。
  `GET /api/iow/river.geojson`（河川/區排水位站，桃園約 128 站）、
  `GET /api/iow/watergate.geojson`（閘門，約 5 站，開度 % 與內外水位）、
  `GET /api/iow/groundwater.geojson`（地下水位，約 43 站），服務端快取 10 分鐘。
  註（2026-12-24 實測）：都市淹水感知器與集水區雨量端點回 401，需 IoW
  會員驗證，待申請後再介接；堤防結構安全/沖刷深度/揚塵桃園無測站；
  二維淹水圖層資料停於 2023-08 且為中部範圍，未呈現；
  民生公共物聯網 STA 無法連線（服務結束），未介接。

## 記憶體分配器

全域分配器採 [mimalloc](https://github.com/microsoft/mimalloc)（feature `mimalloc`，預設啟用）；以 `cargo build --release --no-default-features` 可改回系統分配器。小型服務建議設定環境變數 `MIMALLOC_ARENA_EAGER_COMMIT=0` 降低閒置 RSS。

---

## Telegram 查詢與推播範例

[`telegram/`](telegram/) 提供標準函式庫 Python Bot 範例：`/alerts`、`/rain`、`/water`、`/search`、`/shelters` 指令查詢與新示警訂閱推播。token 只走環境變數、chat id 白名單，詳見 [telegram/README.md](telegram/README.md)。

## English

# Taiwan Disaster Impact Assessment (taoyuan-impact)

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Release](https://img.shields.io/github/v/release/thorughbred78ai-svg/taoyuan-impact)](https://github.com/thorughbred78ai-svg/taoyuan-impact/releases)
[![Rust](https://img.shields.io/badge/Rust-axum-orange?logo=rust)](https://www.rust-lang.org/)

![Taiwan Disaster Impact Assessment screenshot](docs/screenshot.png)

**Quick start** (Linux x86_64 prebuilt binary):

```bash
curl -L https://github.com/thorughbred78ai-svg/taoyuan-impact/releases/download/v1.0.0/taoyuan-impact-v1.0.0-linux-x86_64.tar.gz | tar xz && ./taoyuan-impact
# Open http://127.0.0.1:8888  (PORT env var to change)
```

Or build from source: `cargo run --release`

Creator: **HHHuang** | License: MIT OR Apache-2.0

The header has no agency logo image, only a text title.

A single Rust axum service: draw any area on the map to instantly calculate the
affected **address points and estimated population**, and connect to the Central
Weather Administration (CWA) "next-1-hour rainfall forecast" (F-B0046-001) to
automatically outline forecast areas in Taoyuan City above a rainfall threshold and
calculate affected address points/population and covered villages, supporting flood
disaster-prevention assessment.

## Language

The page header has a **繁中 / EN** toggle for instant Traditional Chinese / English
switching. Interface text (titles, labels, buttons, options, placeholders, tooltips,
layer names, legends, result headings, and error messages) is bilingual; switching
re-renders the results, and the preference is stored in `localStorage`
(`taoyuan-impact-lang`). Proper names in the source data (village names, shelter and
facility names, station names, addresses, and official alert text from NCDR/CWA) are
kept in the original Chinese, with district names romanized (e.g. Taoyuan, Zhongli,
Dayuan, Guanyin); API responses and stored data are unchanged.

## Features

- Map page (MapLibre GL JS): polygon/rectangle/circle drawing automatically calculates area, address points, and estimated population; quick locate for the 13 districts of Taoyuan; population overlap-ratio slider recalculates instantly
- Next-1-hour rainfall impact: thresholds 10/20/30/50 mm selectable; forecast grid cells are plotted and the impact area calculated automatically
- Live camera links: the Layers tab adds a live-camera link card to the tw.live Taoyuan WRA flood-prevention live cameras (rivers / water gates / detention ponds, https://tw.live/wra/taoyuan/), the nationwide WRA flood-prevention live cameras (https://tw.live/wra/), Taoyuan City live cameras (https://tw.live/city/taoyuancity/), and the nationwide live cameras entry (https://tw.live/); all open in a new tab with the source labeled. This site only provides link entries; it does not embed streams or mark camera coordinates, and imagery and sources are as shown on tw.live and the agencies it aggregates
- Flood conservation plan search: keyword quick search of the Taoyuan City Flood-Prone Area Conservation Plan (April 2026 edition) (district/village/shelter/flood hotspot/major flooding area/pre-positioned pumps), click to locate on the map; conservation village boundaries colored by protected population, flood hotspot/flooding area/pre-positioned pump point layers; Appendix 7 evacuation maps searchable/previewable/downloadable as PNG (12 districts + 12 village overview maps, 24 total); Appendix 8 flood shelters as an independent layer (295 sites, 292 located); Appendix 11 water-level stations and alert levels layer (111 stations, Level 1/2 alert water levels)
- OGC standard interfaces (v0.4.0): static layers published as OGC API - Features (`/ogc`, `/ogc/collections`, `/ogc/collections/{id}/items?bbox=&limit=&offset=&q=`, GeoJSON), WFS 2.0 (`/wfs` GetCapabilities/DescribeFeatureType/GetFeature, GML or GeoJSON) and WMS 1.3 (`/wms` GetCapabilities/GetMap SVG·BMP/GetFeatureInfo): 9 collections, 2,502 features — villages 529 (boundaries simplified ~15 m), shelters 405, flood-shelters 295 (3 unlocated with null geometry, excluded from bbox/WMS, which never means they do not exist), resources 814, conservation-villages 123, conservation-hotspots 148 (155 in plan, located only), flood-history 66 (69 in plan, located only), pumps 11 (14 in plan, located only), water-stations 111 (alert levels are plan table values, not real-time). A missing data file yields an empty collection; empty means cannot judge, never safe
- Loads about 1.11 million Taoyuan address points at startup (TWD97→WGS84 inverse conversion implemented in-house) + population for 529 villages, with a grid spatial index and about 22 MB resident memory (2026-12-25 optimization: address points compressed as i32 fixed-point ×1e7 and sorted by cell with range indexes, streaming CSV line-by-line reads, typed village GeoJSON parsing, 2 tokio workers, malloc_trim after startup and every 10 minutes plus expired-cache cleanup; RSS went from about 74 MB with a 158 MB startup peak to about 22 MB with a peak of about 21 MB, with identical calculation results), replacing the original three Docker containers (Dash/FastAPI/PostGIS, about 223 MiB)

## Architecture

- Rust + axum + tokio + serde_json, static map page embedded in the binary
- Binds `127.0.0.1:8888` (`PORT` env var can change it)
- Population intersection area: query polygon ear-clipping triangulation + Sutherland–Hodgman clipping of village rings for exact calculation; villages reaching the overlap threshold (default 0.2) count their full population

## Build and run

```bash
cargo build --release
# Prepare the data files (see data/README.md), place them in data/ or set DATA_DIR
# Apply for a CWA authorization code: https://opendata.cwa.gov.tw/
CWA_AUTH_CODE=<your authorization code> ./target/release/taoyuan-impact
# Open http://127.0.0.1:8888/
```

Environment variables:

| Variable | Description | Default |
|---|---|---|
| `CWA_AUTH_CODE` | CWA open-data authorization code (required for rainfall forecast; never hard-code it) | none |
| `DATA_DIR` | Data file directory | `~/projects/taoyuan-impact/data` |
| `PORT` | Listening port | 8888 |

## API

| Method | Path | Description |
|---|---|---|
| GET | `/` | Map page |
| GET | `/health` | Health check |
| POST | `/households/polygon`, `/population/polygon`, `/area/polygon` | JSON `{"wkt_polygon":"POLYGON((lon lat,...))","overlap_ratio":0.2}` |
| POST | `/households/point`, `/population/point`, `/area/point` | JSON `{"longitude":121.3009,"latitude":24.9936,"radius":500,"overlap_ratio":0.2}` |
| GET | `/api/rain-impact?threshold=20` | Next-1-hour areas above the threshold in mm as GeoJSON + area/address points/population/villages/max rainfall/forecast time |
| GET | `/api/villages.geojson` | Village boundary layer (529 villages, properties: district/village/population/households) |
| GET | `/api/shelters.geojson` | Shelter layer (405 sites, properties: name/address/capacity/disaster_types) |
| GET | `/api/flood-shelters.geojson` | Flood shelter layer (Appendix 8, 295 sites, properties: name/district/village/address/capacity/capacity_raw/source/plan_page/in_social_shelters/social_shelter_name/locate_method/locate_precision/locate_note; 3 unlocatable sites have null geometry, listed in top-level counts/unlocated) |
| GET | `/api/resources.geojson?category=fire\|police\|hospital\|welfare\|gate` | Disaster-relief resource sites (814 records; omit category for all, with counts; properties: category/name/address/phone/extra) |
| GET | `/api/conservation/search?q=大園&limit=50` | Conservation plan keyword search (conservation areas/flood hotspots/major flooding/pre-positioned pumps; space-separated keywords are ANDed; includes coordinates and locate_method, lon/lat null when unlocatable) |
| GET | `/api/conservation/layers.geojson?layer=villages\|hotspots\|flood\|pumps\|water-stations` | Conservation plan layers (conservation village coloring/flood hotspots/major flooding areas/pre-positioned pumps/Appendix 11 water-level stations) |
| GET | `/api/evac-maps?q=大園` | Appendix 7 evacuation map list (24 maps: 12 districts + 12 villages; q is a district/village keyword, space-separated AND) |
| GET | `/api/evac-maps/{id}.png` | Evacuation map PNG (id from the list; `?download=1` for attachment download with a Chinese file name) |
| GET | `/api/water-stations.geojson` | Appendix 11 flood-response water-level stations (111 stations, properties: name/river/district/level1/level2) |
| GET | `/api/alerts.geojson` | NCDR real-time alert areas (Taoyuan rain/typhoon related, 10-minute cache) |
| GET | `/api/radar.png` | CWA radar echo transparent layer O-A0058-005, server-side Mercator correction (5-minute cache) |
| GET | `/api/pop.geojson?range=3d\|week` | CWA township rain probability (13 districts, F-D0047-005/007, 30-minute cache) |
| GET | `/api/cwa-warnings.geojson` | CWA weather warnings (Taoyuan City typhoon/rain, W-C0033-001/002, 30-minute cache) |
| GET | `/api/iow/river.geojson`, `/api/iow/watergate.geojson`, `/api/iow/groundwater.geojson` | Water Resources Agency IoW real-time readings (river water level/gates/groundwater, Taoyuan, 10-minute cache) |
| GET | `/api/rain-stations.geojson` | CWA automatic rain gauge real-time rainfall O-A0002-001 (47 stations in Taoyuan City, 10-min/1/3/6/12/24-hour accumulations, 10-minute cache, stale cache on failure) |
| GET | `/api/water-alerts` | Water-level alert assessment: IoW real-time levels vs Appendix 11 Level 1/2 alerts (matched/assessable/above-alert lists with impact estimates, 10-minute cache) |
| GET | `/ogc`, `/ogc/conformance`, `/ogc/collections`, `/ogc/collections/{id}`, `/ogc/collections/{id}/items?bbox=&limit=&offset=&q=`, `/ogc/collections/{id}/items/{fid}` | OGC API - Features (v0.4.0, 9 collections, 2,502 features, GeoJSON; bbox is minLon,minLat,maxLon,maxLat) |
| GET | `/wfs?service=WFS&version=2.0.0&request=GetCapabilities\|DescribeFeatureType\|GetFeature&typeNames=impact:shelters&bbox=&count=&outputFormat=` | WFS 2.0 (GML by default; outputFormat containing json returns GeoJSON) |
| GET | `/wms?service=WMS&version=1.3.0&request=GetCapabilities\|GetMap\|GetFeatureInfo&layers=shelters&bbox=&crs=CRS:84&width=&height=&format=image/svg+xml` | WMS 1.3 (GetMap SVG points/polygons, image/bmp points only; EPSG:4326 axis order lat,lon, CRS:84 lon,lat) |

## Data sources

- Address points: Taoyuan Open Data Platform "Taoyuan City address point coordinates" (Department of Civil Affairs)
- Population: Ministry of the Interior household registration village population (ODRP014) + National Land Surveying and Mapping Center village boundaries
- Rainfall forecast: CWA F-B0046-001 next-1-hour radar quantitative precipitation forecast grid
- Radar echo: CWA O-A0058-005 integrated radar echo transparent layer (no key required); township rain probability F-D0047-005/007; weather warnings W-C0033-001/002 (authorization code required, injected via environment variable)
- Conservation plan: Taoyuan City Government "Taoyuan City Flood-Prone Area Conservation Plan" (April 2026 edition, Water Resources Agency disaster-prevention information service https://fhy.wra.gov.tw/disaster/Uploads/Download/%E6%B0%B4%E7%81%BD%E4%BF%9D%E5%85%A8%E8%A8%88%E7%95%AB/%E6%A1%83%E5%9C%92%E5%B8%82%E6%B0%B4%E7%81%BD%E4%BF%9D%E5%85%A8%E8%A8%88%E7%95%AB.pdf); Tables 2-1/3-1 and Appendices 2/3/7/11 structured-extracted into `data/taoyuan_conservation.json` (rebuildable with `data/build_conservation.py`; the original PDF is not in the repo); Appendix 8 flood shelters extracted into `data/taoyuan_flood_shelters.geojson` (rebuildable with `data/build_flood_shelters.py`; contact persons/phone numbers discarded during parsing). Appendix 7 evacuation map PNGs are extracted to `data/evac-maps/` (about 23 MB, not in the repo; rerun the build script to re-extract); Appendix 11 water-level station coordinates are the LON/LAT in the table. Personal data such as village chief names, contact phone numbers, and pump custodians and their phone numbers were discarded during parsing and never stored in data files
- Live cameras: WRA flood-prevention live cameras aggregated by tw.live (https://tw.live/, https://tw.live/wra/, Taoyuan page https://tw.live/wra/taoyuan/) and live cameras (Taoyuan City page https://tw.live/city/taoyuancity/); this site only links to them and obtains no streams or camera coordinates
- See `data/README.md` for how to obtain and place the data files

## Precision limitations

- Population is a **village-level** approximation (about 4,460 people per village on average); small-area estimates have larger error and the overlap threshold has a noticeable effect — treat results as rough estimates
- "Address points" are address-point counts (including commercial/office and other non-residential addresses), not household-registration household counts
- This tool supports assessment; its output should not be the sole basis for administrative decisions

## Acknowledgements

The concept comes from the Tainan City Government public program "Disaster Impact
Assessment Platform"
([tainancity/tainanthon2024-water-resource-map-application](https://github.com/tainancity/tainanthon2024-water-resource-map-application), MIT);
this project reimplements it in Rust with Taoyuan data and adds the rainfall-forecast
integration.

## Layers

The right panel of the map page has three tabs: **Analysis** (drawn-area impact
calculation, 13-district quick locate, next-1-hour rainfall forecast affected
population), **Layers**, and **Search** (conservation plan keywords, evacuation
maps); the panel can be collapsed with the header "☰ Panel" button to give the map
full width, and on narrow screens it automatically moves below the map.

The "Layers" tab: layers are folded into five groups (Base data / Disaster
potential / Real-time monitoring / Warnings & forecasts / Preparedness resources,
with group-heading badges showing enabled counts), filterable by keyword search;
one-click scenario presets "Flood response" (flood potential + conservation village
boundaries + water-level station alerts + rain gauges + radar echo + NCDR alerts),
"Evacuation preparedness" (shelters + flood shelters + conservation village
boundaries + disaster-relief resources), and "Turn all off"; legends for enabled
layers are shown together above the Layers tab. Layers load only when checked
(off by default):

- **Village boundary layer**: 529 village boundaries; click to show district/village name, population, and households. `GET /api/villages.geojson` (coordinates simplified to about 15 m, about 0.46 MB)
- **Shelter layer**: 405 natural-disaster shelter markers; click to show name, address, capacity (indoor/outdoor), and applicable disasters. `GET /api/shelters.geojson` (about 0.14 MB, data file included in the repo). Source: Taoyuan City Government "2026 Taoyuan City Natural Disaster Shelter List" (Social Affairs Bureau, lat/lon and capacity fields), converted to `data/taoyuan_shelters_115.geojson`
- **Flood shelter layer (Appendix 8)**: checking "Flood shelters (Appendix 8, 295 sites)" shows the 295 sites in the conservation plan Appendix 8 "Flood Shelter Location Table" (original 303 rows deduplicated by 8 Zhongli park/green-space rows; 12 districts, Fuxing District not included; Zhongli 97, Taoyuan 72, Daxi 23, Pingzhen/Longtan 22 each, Luzhu 17, Bade 9, Yangmei/Guishan 8 each, Guanyin/Xinwu 7 each, Dayuan 3), with magenta diamond markers distinguished from the orange shelter dots; click to show name, district/village, address, capacity (including outdoor/designated-opening notes), plan page, whether it is also on the Social Affairs Bureau list, and location method and precision. Difference from the Social Affairs Bureau shelter layer (405 citywide natural-disaster shelters): 178 Appendix 8 sites are also on the Social Affairs Bureau list (161 exact name matches + 15 approximate name matches + 2 same address, reusing their coordinates), and 117 are not on that list (mostly Zhongli parks/green spaces and district activity centers, located approximately by address/lane/intersection/street/village center/landmark, with the method and precision noted in the popup). 292/295 sites located (98.98%); 3 cannot be located (Jilin Park, Xinjie Creek Park, and Liuhe Children's Park in Zhongli District, whose addresses are parcel/landmark descriptions with no matching street name in the address data) and have null geometry, listed in the API top-level `unlocated` and not shown on the map. Capacity is null for 6 sites where the table is blank/"-". `GET /api/flood-shelters.geojson` (about 194 KB, data file included in the repo; rebuildable with `data/build_flood_shelters.py`; contact persons/phone numbers discarded during parsing and never stored)
- **Flood potential map layer**: Water Resources Agency third-generation flood potential map (Water Resources spatial information service platform WMS tiles, no key required, published 2022/08/15). 10 quantitative rainfall scenarios selectable (6-hour 150/250/350 mm, 12-hour 200/300/400 mm, 24-hour 200/350/500/650 mm; default 24-hour 350 mm), adjustable opacity, with a flood-depth legend (0.3-0.5 / 0.5-1.0 / 1.0-2.0 / 2.0-3.0 / >3.0 m). WMS: `https://maps.wra.gov.tw/arcgis/services/WMS/GIC_WMS/MapServer/WMSServer` (layer names such as `flood_350mm_24hr`). This is a scenario simulation result for disaster-preparedness reference only, not a real-time flood forecast; usage restrictions follow the Regulations on Disclosure of Flood Potential Data.
- **Real-time alert area layer**: NCDR public alert platform public ATOM feed (`https://alerts.ncdr.nat.gov.tw/RssAtomFeed.ashx`, no login) + CAP files. The server filters active alerts (feed looks back 7 days), excludes old alerts superseded by Update/Cancel via CAP references, keeps only Taoyuan-related rain/flood/typhoon alerts (strong wind, low temperature, landslides, earthquakes, road closures, reservoir releases, etc. are not shown), colors by severity (Extreme/Severe/Moderate/Minor), and clicking shows title, issuing agency, effective/expiry times, description, and link. `GET /api/alerts.geojson` (10-minute cache; response includes `updated_at`/`active_alerts`/`message`). Most CAP alerts have only township geocodes without polygons; in that case the district's village boundaries form a MultiPolygon (`geometry_source: district-villages`); alerts with polygon/circle use the original area.
- **Radar echo layer**: CWA integrated radar echo transparent layer O-A0058-005 (larger extent, no key required, updated about every 10 minutes). Official extent longitude 115.00–126.50, latitude 17.75–29.25, 3600×3600 equirectangular linear grid (measured grid spacing 313 px = 1°, vertical lines 118–125°E and horizontal lines 21–27°N match). MapLibre GL JS imageOverlay stretches in Web Mercator, so direct overlay has about 0.12° latitude error; the server therefore reprojects row by row to Mercator at `GET /api/radar.png` (5-minute cache), with front-end bounds [[17.75,115],[29.25,126.5]] and corrected row error ≤2 px (about 0.006°). Opacity adjustable.
- **Township rain probability layer**: CWA township weather forecast, Taoyuan's 13 districts colored (blue scale 0-100%), selectable period. Switch between next-3-days 3-hourly rain probability (F-D0047-005, 32 periods) and next-1-week 12-hourly rain probability (F-D0047-007, 15 periods); click to show that district's rain probability for the period. `GET /api/pop.geojson?range=3d|week` (30-minute cache; response includes a `periods` table, each district's `properties.pop` is the probability array per period). Note: CWA has no public QPF rainfall grid (F-B0046 only has 001 next-1-hour); township forecasts give rain probability only, no rainfall mm.
- **Weather warning layer**: mainly CWA weather warnings W-C0033-002 (full warning text + affected areas, filtered to Taoyuan City), supplemented by W-C0033-001 (county/city warning list); only typhoon/rain warnings shown (strong wind, low temperature, etc. not shown), colored by phenomenon (heavy rain red / rain orange / typhoon dark red); click to show effective/expiry times and full warning text. `GET /api/cwa-warnings.geojson` (30-minute cache; response includes `message`). Warnings are issued by county/city, so the area shown is the whole city, not township-level.
- **Disaster-relief resource site layer**: after checking "Disaster-relief resource sites", load by category sub-checkboxes (all selected by default), with different colored markers; click to show name, address, and phone (if any): fire stations 50 (red, Taoyuan Open Data Platform Fire Department station locations 2022-09-15 + directory phone numbers), police agencies 94 (blue, National Police Agency police station address/phone/lat-lon data 2026-12-24, TWD97 converted to WGS84), hospitals/health centers 34 (green, Department of Public Health medical institution list 2026-09-18 filtered to medical centers/regional/district hospitals/health centers; original data had no coordinates, located by matching Taoyuan address points, 34/36), social welfare facilities 606 (purple, Ministry of Health and Welfare social welfare facility dataset 165355, 2026-03-10, with lat/lon, filtered to Taoyuan City and deduplicated), sluice gates 30 (cyan, Water Resources Bureau managed sluice gate information 2025-05-29, with lat/lon). `GET /api/resources.geojson?category=fire|police|hospital|welfare|gate` (omit category for all 814 records with `counts`; data file `data/taoyuan_resources.geojson` about 224 KB included in the repo; see `data/README.md` for source details). Note: the Water Resources Bureau "pump" dataset has only names/quantities without locations and is not included; fire station data is the 2022 edition, so newly established stations may not be included.

- **Flood conservation plan layers and search**: enter district/village/shelter/hotspot keywords in "Flood conservation plan keyword search" on the right of the map page to list matching items instantly (`GET /api/conservation/search?q=`); click to locate on the map with details. Layer checkboxes: conservation-area village boundaries (124 conservation records in Table 2-1, aggregated by village and colored by protected households/population, five classes ≤5/≤20/≤50/≤100/>100 people; click to show protected households/population and shelters), flood hotspots (Appendix 3, 155 sites), major flooding areas in the past 3 years (Appendix 2, 69 sites), pre-positioned mobile pump sites (Table 3-1, 14 sites, pre-positioning location and size/quantity only). Points are located by shelter/facility coordinates, address matching, intersection approximation, street midpoint, or village-boundary center (method noted in the popup); unlocatable items appear in search only with a note. `GET /api/conservation/layers.geojson?layer=villages|hotspots|flood|pumps|water-stations`. Source: Taoyuan City Government "Taoyuan City Flood-Prone Area Conservation Plan", April 2026 edition (link under Data sources); personal data (village chief names/contact phone numbers/custodian phone numbers) was not extracted or shown.
- **Evacuation map search and download (Appendix 7)**: enter district/village (e.g. Dayuan, Houcuo Village) in "Evacuation map search" below the search card to list matching images instantly; click to preview and download PNG. Appendix 7 of the plan includes township-level evacuation maps for 12 districts (Fuxing District not included) and village overview maps for 12 villages (one per district: Dazhi Village / Houcuo Village / Kanjin Tribe / Xingping Village / Beishi Village / Dalin Village / Houhu Village / Shuimei Village / Fengshu Village / Xinzhuang Village / Shanghua Village / Guanyin Village), 24 maps total, extracted at 200 dpi including titles. `GET /api/evac-maps?q=` for the list, `GET /api/evac-maps/{id}.png?download=1` to download; images are stored in `data/evac-maps/`, not in the repo; rerun `data/build_conservation.py` to re-extract.
- **Water-level stations and alert levels layer (Appendix 11)**: checking "Water-level stations & alert levels" shows 111 stations (Water Resources Bureau flood-response water-level stations, coordinates are the LON/LAT in the table, 100% located); click to show station name/river system/location/Level 1 and Level 2 alert water levels (m). `GET /api/water-stations.geojson` (or layers.geojson?layer=water-stations). Note: alert water levels are the plan's table values, not real-time levels; some stations have a blank river-system field in the original table. Checking it also loads the alert assessment (below); stations above Level 1 are highlighted red and above Level 2 orange, and the popup shows the IoW real-time level and assessment result.
- **Water-level alert assessment**: `GET /api/water-alerts` compares IoW river/drainage real-time levels against Appendix 11 Level 1/2 alert levels. Matching method: normalized station names (spaces and trailing "station" removed) exact match first, then coordinate distance ≤100 m; each IoW station matches only one station (measured 2026-12-24: 67/111 stations matched, 65 by name, 2 by coordinates). **Datum limitation (important)**: Appendix 11 alert values are mostly absolute elevations (8–241 m), while detention pond/drainage stations use a depth scale (≤4.62 m); IoW city-government station real-time values are mostly relative depths (0–2 m), while Irrigation Agency pond stations use absolute elevations. Comparing inconsistent scales directly would never exceed limits and create false safety, so only stations with alert value ≤5 m (depth scale) or IoW value >5 m (absolute-elevation type) are assessed (16 stations assessable in measurement); the rest are marked `incomparable`, cannot be assessed (51 stations; this does not mean safe), and 44 stations are unmatched. Above-alert stations (real-time value ≥ Level 1/2) are listed in `alerts` (station name/real-time level/alert value/exceedance/time/coordinates) with surrounding impact estimates: protected households/population of its village (Table 2-1 aggregated by village) + population within a 1 km radius (villages with ≥20% intersection counted in full)/address points. Readings older than 2 hours are marked `stale`. The map page queries on load and shows a red header alert banner only when a station is above alert level (listing station names and exceedances; click to locate and open the water-level station layer); nothing is shown when none is above. The assessment supports judgment; formal alert issuance follows Water Resources Bureau announcements.
- **Rain gauge real-time rainfall layer**: checking "Rain gauge real-time rainfall (CWA)" in the layers (Real-time monitoring group) loads CWA automatic rain gauges O-A0002-001, 47 stations in Taoyuan City, colored by 1-hour accumulated rainfall class (0/≤10/≤20/≤40/≤60/>60 mm, gray for no data); click to show station name/district and 10-min/1/3/6/12/24-hour accumulated rainfall and observation time; the centralized legend updates in sync. `GET /api/rain-stations.geojson`, server cache 10 minutes, stale cache returned on fetch failure; negative values (no data) become null. Requires the `CWA_AUTH_CODE` environment variable.
- **Water Resources Agency IoW real-time sensor layers**: checking "River/drainage water-level stations, real-time (WRA IoW)", "Gate opening/water level, real-time (WRA IoW)", and "Groundwater stations (WRA IoW)" loads real-time readings from the Water Resources Agency Water Resources IoT (iot.wra.gov.tw) hydrology open data API v2; click to show station name/district/river system/reading and time/managing agency; readings older than 1 hour are shown gray. `GET /api/iow/river.geojson` (river/drainage water-level stations, about 128 in Taoyuan), `GET /api/iow/watergate.geojson` (gates, about 5 stations, opening % and inner/outer water levels), `GET /api/iow/groundwater.geojson` (groundwater, about 43 stations), server cache 10 minutes. Note (measured 2026-12-24): urban flood sensor and catchment rainfall endpoints return 401 and require IoW member verification, to be integrated after applying; there are no Taoyuan stations for levee structural safety/scour depth/dust; the 2D flooding layer data stops at 2023-08 and covers central Taiwan, so it is not shown; the Civil IoT STA cannot connect (service ended) and is not integrated.

## Memory allocator

The global allocator is [mimalloc](https://github.com/microsoft/mimalloc) (feature
`mimalloc`, enabled by default); build with
`cargo build --release --no-default-features` to return to the system allocator. For
small services, setting `MIMALLOC_ARENA_EAGER_COMMIT=0` is recommended to lower idle RSS.

<!-- related-projects -->
## 相關專案 / Related projects

- 台灣水資源開放系列入口 / Taiwan Water Open Series portal: https://github.com/thorughbred78ai-svg/taiwan-water-open-series
- 全部公開專案 / All public projects: https://github.com/thorughbred78ai-svg?tab=repositories
- 創作者 / Creator: HHHuang（MIT License）


## Telegram query & push example

[`telegram/`](telegram/) contains a standard-library Python bot example: `/alerts`, `/rain`, `/water`, `/search`, `/shelters` queries plus new-alert subscription pushes. Token via environment only, chat-ID allow-list; see [telegram/README.md](telegram/README.md).

## AI Agent / Skill / MCP

AI Agent 使用說明見 [SKILL.md](SKILL.md)（用途、觸發時機、端點表、curl 範例、限制與安全）；完整 API 說明見 [docs/API.md](docs/API.md)；MCP 調用方式（本 repo 未內建 MCP server，以 HTTP 呼叫或通用 wrapper 映射）見 [mcp/README.md](mcp/README.md)。服務本機位址 `http://127.0.0.1:8888`，呼叫前先 `curl http://127.0.0.1:8888/health`。

For AI agents: see [SKILL.md](SKILL.md), [docs/API.md](docs/API.md), and [mcp/README.md](mcp/README.md) (no built-in MCP server; call the local HTTP API at `http://127.0.0.1:8888` or map it with a generic wrapper).

## 地圖引擎 / Map engine

- 繁體中文：互動地圖使用 MapLibre GL JS 4.7.1 與 OpenFreeMap 向量圖磚（OpenStreetMap 資料）；NLSC 臺灣通用電子地圖與 WMS 疊圖仍可切換。縮放、拖曳、popup 與搜尋行為維持不變；無資料或無法判讀時不標示安全。
- English: Interactive maps use MapLibre GL JS 4.7.1 with OpenFreeMap vector tiles (OpenStreetMap data); NLSC e-Map raster and WMS overlays remain switchable. Zoom, pan, popups and search are preserved; missing or cannot-judge data is never shown as safe.

## Bind address / 綁定位址

By default the server binds `127.0.0.1` on its default port. Set `PORT` to change the port, or `BIND_ADDR=host:port` to override the full bind address (e.g. `BIND_ADDR=127.0.0.1:9000`). If the address is already in use, the program prints an error and exits non-zero. Binding a non-loopback address exposes the service to your network — do so only intentionally.

預設綁定 `127.0.0.1` 與預設埠。可用 `PORT` 改埠，或以 `BIND_ADDR=host:port` 覆寫完整綁定位址（例如 `BIND_ADDR=127.0.0.1:9000`）。位址已被占用時，程式會印出錯誤並以非零狀態退出。綁定非 loopback 位址會將服務暴露於網路，請僅在有意為之時使用。

---

## Offline behaviour / 離線行為

- 繁體中文：本機服務可離線啟動，但前端 CDN 資源與地圖圖磚需連網，離線時地圖可能空白、部分前端功能不可用；上游即時資料亦需連線至官方來源，斷網或來源失敗時資料無法更新、可能缺漏或過期，不得視為即時狀態或安全結論（無法判讀不等於安全）。本套未提供 service worker 離線快取。
- English: The local service starts offline, but CDN assets and map tiles need connectivity, so offline the map may be blank and some front-end features unavailable; upstream realtime data also requires reaching the official sources, and when the network or a source fails the data cannot update and may be missing or stale — never treat it as live state or a safety conclusion (cannot-judge is not safe). No service-worker offline cache is provided.

## Batch A flagship parity / 旗艦比照改版 (2026-12-31, unreleased / 未發布)

- 日夜主題：Primer 色票 + Linear 字體/圓角/陰影，右下角切換鈕（附加 CSS/JS，
  不改原版面結構與操作），localStorage `hhhuang-theme`，預設跟隨系統。
  Day/night Primer+Linear theme via additive CSS/JS; original layout/operations unchanged.
- 六語 UI（部分翻譯）：繁體中文/English/日本語/한국어/Français/Deutsch，
  僅 AI 狀態卡與主要文案；未譯內容維持繁中/英文並如實標示。README 另有
  ja/ko/fr/de 摘要存根（非全文）。Six-language UI is partial, labelled honestly.
- 本機 AI 狀態卡：`GET /api/ai/status`、`POST /api/ai/start|stop`（僅切換本服務
  AI 閘門，不啟停共用 Ollama）；負載/溫度自動降載（≥85°C 小模型、≥90°C 延後
  推論且不升級雲端）；讀不到負載/溫度 = `cannot_judge`，不代表閒置/安全。
  AI 輸出需專家最終判斷，不取代專業判斷。
- 證據/PMTiles 標示：`GET /api/evidence` 公布證據類別（observed/satellite/
  model/registry/statistics/cannot_judge）；本套為 GIS 相關，PMTiles 單檔圖磚尚未整合，明示 cannot_judge 不假造，既有圖層維持原狀。
- 離線行為：本機服務（127.0.0.1:8888）可離線啟動；CDN/圖磚/上游即時資料
  需連網，斷網時可能空白、缺漏或過期，不得視為即時或安全結論
  （cannot_judge ≠ 安全）。未提供 service worker（除非本套另有說明）。
  Offline: local service starts offline; CDN/tiles/upstream data need connectivity.
- 截圖：docs/screenshot.png 存在，但為改版前擷取、本批未重拍，日夜主題外觀以實機為準（缺口如實）。
- 授權/作者：MIT · HHHuang。無密鑰、無個資；金鑰一律由使用者本機填入。


Dual-licensed under MIT OR Apache-2.0; see `LICENSE` and `LICENSE-APACHE`. 本專案採 MIT OR Apache-2.0 雙授權。
