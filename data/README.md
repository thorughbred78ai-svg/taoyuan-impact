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
