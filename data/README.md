# 資料檔放置說明

程式啟動時從 `DATA_DIR`（預設 `~/projects/taoyuan-impact/data`）讀取兩個檔案，
因體積大（門牌約 95MB）未隨 repo 附上，請自行下載開放資料後依下列檔名放置：

1. `taoyuan_address_11511.csv`
   - 來源：桃園資料開放平台「桃園市門牌位置坐標資料」（民政局）
   - https://opendata.tycg.gov.tw/ 搜尋資料集名稱下載 CSV
   - 欄位需含「橫座標」「縱座標」（TWD97），程式自行反算 WGS84
2. `taoyuan_population_village_11511.geojson`
   - 村里界圖：國土測繪中心村里界圖（data.gov.tw 資料集 7438，SHP 轉 GeoJSON，WGS84）
   - 人口：內政部戶政司村里人口 API（ODRP014），以村里代碼 join
   - GeoJSON properties 需含 `P_CNT`（人口）、`H_CNT`（戶數）、`TOWNNAME`、`VILLNAME`
3. `taoyuan_shelters_115.geojson`（隨 repo 附上，約 140KB）
   - 來源：桃園市政府「115年桃園市天然災害避難收容處所一覽表」（共 405 處，社會局）
   - 含經緯度、容納人數（室內/室外）、適用災害；缺檔時避難所圖層回空集合，不影響其他功能
4. `taoyuan_resources.geojson`（隨 repo 附上，約 224KB，救災資源點位共 814 筆）
   - 消防分隊 50：桃園資料開放平台「桃園市防災教育館暨消防分隊駐地位置圖」
     （消防局，2022-09-15 更新，含經緯度）+「消防分隊通訊錄」電話
   - 警察機關 94：內政部警政署「各警察(分)局分駐(派出)所地址電話經緯度資料」
     （115-12-24 更新，TWD97 座標轉 WGS84）
   - 醫院/衛生所 34：桃園資料開放平台「桃園市糖尿病共同照護網醫療院所名單」
     （衛生局，2026-09-18 更新）篩醫學中心/區域醫院/地區醫院/衛生所，
     原資料無座標，以桃園門牌點位地址比對定位（34/36 成功，未比對者未納入）
   - 社福機構 606：政府資料開放平臺 dataset 165355 衛生福利部「社會福利機構」
     （2026-03-10 更新，含經緯度），篩地址為桃園市且座標有效者並去重
   - 水門 30：桃園資料開放平台「桃園市政府水務局管理水門資訊」
     （水務局，2025-05-29 更新，含經緯度）
   - 註：水務局「抽水機」資料集僅名稱/數量無位置，未納入；缺檔時救災資源圖層回空集合
   - 更新方式：python3 data/build_resources.py（重新下載各來源並重建 geojson；醫院比對需門牌檔）
5. `taoyuan_conservation.json`（隨 repo 附上，約 119KB，水災保全計畫結構化資料）
   - 來源：桃園市政府「桃園市水災危險潛勢地區保全計畫」（中華民國115年4月版）
     https://fhy.wra.gov.tw/disaster/Uploads/Download/%E6%B0%B4%E7%81%BD%E4%BF%9D%E5%85%A8%E8%A8%88%E7%95%AB/%E6%A1%83%E5%9C%92%E5%B8%82%E6%B0%B4%E7%81%BD%E4%BF%9D%E5%85%A8%E8%A8%88%E7%95%AB.pdf
   - 內容：表2-1 保全地區 124 筆（區里/保全戶數人數/避難處所/地址）、
     附錄2 近三年重大淹水地區 69 處、附錄3 防汛熱點 155 處、
     表3-1 移動式抽水機預佈 14 處（僅位置與尺寸/數量）、
     附錄7 疏散避難圖索引 24 張（12區＋12里簡介圖）、
     附錄11 水位站 111 站（站名/水系/位置/一二級警戒水位/LON/LAT）
   - 個人資料紅線：里長姓名、聯絡電話、抽水機保管人與電話於解析時直接丟棄，
     未存入 JSON；PDF 原檔不入 repo（.gitignore 排除 *.pdf）
   - 定位：避難所/設施座標、門牌 CSV 精確比對、路口近似、街道中位點、里界中心，
     `locate_method` 標明方式，無法定位者 lon/lat 為 null
   - 更新方式：uv run --with pymupdf python3 data/build_conservation.py
     （自動下載 PDF 至 /tmp；定位需門牌/村里/避難所資料檔在 data/ 內，缺檔時定位降級）
   - 缺檔時保全查詢回空結果、圖層回空集合，不影響其他功能
6. `taoyuan_flood_shelters.geojson`（隨 repo 附上，約 194KB，水災避難據點附錄8 共 295 處）
   - 來源：同上保全計畫附錄8「桃園市轄內水災避難據點位置表」（計畫第88-100頁，
     12區、復興區未收錄；原始303列，中壢8處公園/綠地重複列出，去重後295處）
   - 欄位：名稱/區/里/地址/收容人數（capacity_raw 原文、capacity_type 室外註記、
     capacity_note 第一指定/備援註記；6處表內空白/「-」capacity 為 null）/計畫頁碼
   - 個資紅線：聯絡人、聯絡電話欄位解析時直接丟棄，未存入 GeoJSON
   - 與社會局名單比對：178處亦在 `taoyuan_shelters_115.geojson` 405處名單
     （名稱精確161＋名稱近似15＋地址相同2，`in_social_shelters` 標明，
     沿用其座標）；另117處不在名單，以門牌精確/巷弄中位/設施地標/路口近似/
     鄰近門牌/街道中位（優先同里路段）/里界中心/地標近似定位，
     `locate_method`/`locate_precision`/`locate_note` 標明方式與精度。
     定位292/295處；無法定位3處（吉林公園、新街溪公園、六和兒童公園）
     geometry 為 null 並列於頂層 `unlocated`，頂層 `counts` 附各區/各定位方式筆數
   - 更新方式：uv run --with pymupdf python3 data/build_flood_shelters.py
     （自動下載 PDF 至 /tmp；定位需門牌/村里/避難所/救災資源資料檔在 data/ 內）
   - 缺檔時水災避難據點圖層回空集合，不影響其他功能
7. `evac-maps/*.png`（附錄7 疏散避難圖 24 張，約 23MB，**不隨 repo 附上**）
   - 由 `data/build_conservation.py` 從計畫 PDF 附錄7 逐圖擷取（200dpi，含標題），
     檔名「{區}{里}疏散避難圖.png」，索引在 `taoyuan_conservation.json` 的 `evac_maps`
   - 計畫僅收錄 12 區圖（復興區未收錄）與每區 1 里簡介圖，非全市各里
   - 缺圖時 `/api/evac-maps/{id}.png` 回 404 並提示重跑建置腳本
