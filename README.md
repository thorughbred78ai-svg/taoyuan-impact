# 桃園災害影響評估（taoyuan-impact）

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Release](https://img.shields.io/github/v/release/thorughbred78ai-svg/taoyuan-impact)](https://github.com/thorughbred78ai-svg/taoyuan-impact/releases)
[![Rust](https://img.shields.io/badge/Rust-axum-orange?logo=rust)](https://www.rust-lang.org/)

![桃園災害影響評估主畫面 / Screenshot](docs/screenshot.png)

**快速啟動 / Quick start**（Linux x86_64 預編譯版 / prebuilt binary）：

```bash
curl -L https://github.com/thorughbred78ai-svg/taoyuan-impact/releases/download/v1.0.0/taoyuan-impact-v1.0.0-linux-x86_64.tar.gz | tar xz && ./taoyuan-impact
# 開啟 http://127.0.0.1:8888  (open in browser; PORT env var to change)
```

或由原始碼建置 / Or build from source: `cargo run --release`



創作者：**HHHuang**｜授權：MIT

頁首已確認無機關標誌圖檔，僅文字標題。

單一 Rust axum 服務，在地圖上框選任意範圍即時計算受影響**門牌數與估計人口**，
並可串接中央氣象署「未來1小時降雨預報」（F-B0046-001），自動圈出桃園市
超過雨量門檻的預報區域並計算影響門牌/人口與涵蓋里別，輔助水患防災研判。

## 功能

- 地圖頁（Leaflet）：多邊形/矩形/圓形框選自動計算面積、門牌數、估計人口；
  桃園 13 區快速定位；人口重疊門檻（overlap_ratio）滑桿即時重算
- 未來1小時降雨影響：門檻 10/20/30/50mm 可選，預報格點上圖並自動計算影響範圍
- 水災保全計畫查詢：桃園市水災危險潛勢地區保全計畫（115年4月版）關鍵字快速查詢
  （區/里/避難處所/防汛熱點/重大淹水地區/抽水機預佈），點選地圖定位；
  保全里界依保全人數著色、防汛熱點/淹水地區/抽水機預佈點位圖層；
  附錄7 疏散避難圖單獨查詢/預覽/下載 PNG（12區＋12里簡介圖共 24 張）；
  附錄8 水災避難據點獨立圖層（295 處，定位 292 處）；
  附錄11 水位站及警戒水位圖層（111 站，一/二級警戒水位）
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
| GET | `/api/cwa-warnings.geojson` | CWA 天氣警特報（桃園市颱風/降雨，W-C0033-001/002，快取30分鐘） |
| GET | `/api/iow/river.geojson`、`/api/iow/watergate.geojson`、`/api/iow/groundwater.geojson` | 水利署 IoW 即時測值（河川水位/閘門/地下水位，桃園，快取10分鐘） |
| GET | `/api/rain-stations.geojson` | CWA 自動雨量站即時雨量 O-A0002-001（桃園市47站，10分鐘/1/3/6/12/24小時累積，快取10分鐘，失敗回舊快取） |
| GET | `/api/water-alerts` | 水位警戒判讀：IoW即時水位 vs 附錄11一/二級警戒（配對/可判讀/超警戒清單含影響估算，快取10分鐘） |

## 資料來源

- 門牌：桃園資料開放平台「桃園市門牌位置坐標資料」（民政局）
- 人口：內政部戶政司村里人口（ODRP014）+ 國土測繪中心村里界圖
- 降雨預報：中央氣象署 F-B0046-001 未來1小時雷達定量降雨預報格點
- 雷達回波：中央氣象署 O-A0058-005 雷達整合回波透明圖層（免金鑰）；鄉鎮降雨機率 F-D0047-005/007；
  天氣警特報 W-C0033-001/002（需授權碼，經環境變數注入）
- 保全計畫：桃園市政府「桃園市水災危險潛勢地區保全計畫」（中華民國115年4月版，
  經濟部水利署防災資訊服務網 https://fhy.wra.gov.tw/disaster/Uploads/Download/%E6%B0%B4%E7%81%BD%E4%BF%9D%E5%85%A8%E8%A8%88%E7%95%AB/%E6%A1%83%E5%9C%92%E5%B8%82%E6%B0%B4%E7%81%BD%E4%BF%9D%E5%85%A8%E8%A8%88%E7%95%AB.pdf ）；
  表2-1/表3-1/附錄2/附錄3/附錄7/附錄11 結構化擷取為 `data/taoyuan_conservation.json`
  （`data/build_conservation.py` 可重建，PDF 原檔不入 repo）；
  附錄8 水災避難據點擷取為 `data/taoyuan_flood_shelters.geojson`
  （`data/build_flood_shelters.py` 可重建，聯絡人/聯絡電話解析時丟棄）。
  附錄7 疏散避難圖擷取 PNG 存 `data/evac-maps/`（約 23MB，不入 repo，
  重跑建置腳本即重新擷取）；附錄11 水位站座標為表內 LON/LAT。
  里長姓名、聯絡電話、抽水機保管人與電話等個人資料於解析時直接丟棄，未存入資料檔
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
  來源：桃園市政府「115年桃園市天然災害避難收容處所一覽表」（社會局，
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
  Leaflet imageOverlay 以 Web Mercator 拉伸，直接疊加緯度誤差約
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
  影響地區，篩含桃園市）為主、W-C0033-001（縣市警特報清單）為輔，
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
  2026-03-10，含經緯度，篩桃園市並去重）、水門 30（青，水務局
  管理水門資訊 2025-05-29，含經緯度）。
  `GET /api/resources.geojson?category=fire|police|hospital|welfare|gate`
  （省略 category 回全部 814 筆，附 `counts`；資料檔
  `data/taoyuan_resources.geojson` 約 224KB 隨 repo 附上，
  來源明細見 `data/README.md`）。註：水務局「抽水機」資料集僅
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
  來源：桃園市政府「桃園市水災危險潛勢地區保全計畫」115年4月版（連結見資料來源）；
  個人資料（里長姓名/聯絡電話/保管人電話）未擷取、未呈現。

- **疏散避難圖查詢與下載（附錄7）**：查詢卡片下方「疏散避難圖查詢」輸入區/里
  （如大園、後厝里）即時列出符合圖檔，點選預覽並可下載 PNG。
  計畫附錄7 收錄鄉鎮市級 12 區疏散避難圖（復興區未收錄）與各轄區各里
  簡介圖 12 里（每區 1 里：大智里/後厝里/崁津部落/興平里/北勢里/大林里/
  後湖里/水美里/楓樹里/新莊里/上華里/觀音里），共 24 張，200dpi 擷取含標題。
  `GET /api/evac-maps?q=` 清單、`GET /api/evac-maps/{id}.png?download=1` 下載；
  圖檔存 `data/evac-maps/` 不入 repo，重跑 `data/build_conservation.py` 重新擷取。

- **水位站及警戒水位圖層（附錄11）**：圖層勾選「水位站及警戒水位」顯示
  111 站（水務局水災應變水位站，座標為表內 LON/LAT，定位率 100%），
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
  無超警戒不顯示。判讀為輔助研判，正式警戒發布以水務局公告為準。

- **雨量站即時雨量圖層**：圖層（即時監測組）勾選「雨量站即時雨量（氣象署）」
  載入中央氣象署自動雨量站 O-A0002-001 桃園市 47 站，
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
