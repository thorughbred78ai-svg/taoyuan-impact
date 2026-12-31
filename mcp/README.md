# MCP 調用說明 / MCP Invocation — taoyuan-impact

桃園災害影響評估 / Taoyuan Disaster Impact Assessment · Creator: HHHuang · MIT

## 現況（誠實標示）/ Current state

**本 repo 未內建 MCP server**，也未發布 MCP 套件。服務本體是本機 HTTP（Rust axum，`http://127.0.0.1:8888`）；AI Agent 目前應直接以 HTTP/curl 呼叫（見 [../SKILL.md](../SKILL.md) 與 [../docs/API.md](../docs/API.md)）。若你的 MCP host 需要 tool 介面，可用任一通用 HTTP-to-MCP wrapper 把下表端點逐一映射為 tool；映射是呼叫端設定，不是本 repo 提供的程式。

**This repo does not ship an MCP server.** Call the local HTTP API directly, or map the endpoints below to tools with a generic HTTP-to-MCP wrapper on the caller side.

## 建議 tool 映射 / Suggested tool mapping

| Tool 名稱（建議） | 對應 HTTP | 用途 |
|---|---|---|
| `taoyuan_impact_get_health` | GET `/health` | 健康檢查 |
| `taoyuan_impact_post_households_polygon` | POST `/households/polygon` | 多邊形內門牌點數 |
| `taoyuan_impact_post_population_polygon` | POST `/population/polygon` | 多邊形估計人口（村里交集） |
| `taoyuan_impact_post_area_polygon` | POST `/area/polygon` | 多邊形面積 |
| `taoyuan_impact_post_households_point` | POST `/households/point` | 圓範圍門牌點數 |
| `taoyuan_impact_post_population_point` | POST `/population/point` | 圓範圍估計人口 |
| `taoyuan_impact_post_area_point` | POST `/area/point` | 圓面積 |
| `taoyuan_impact_get_api_rain_impact` | GET `/api/rain-impact?threshold=20&overlap_ratio=` | 未來1小時降雨>門檻影響（需CWA_AUTH_CODE） |
| `taoyuan_impact_get_api_villages_geojson` | GET `/api/villages.geojson` | 里界圖層（529里） |
| `taoyuan_impact_get_api_shelters_geojson` | GET `/api/shelters.geojson` | 避難收容處所（405處） |
| `taoyuan_impact_get_api_flood_shelters_geojson` | GET `/api/flood-shelters.geojson` | 水災避難據點附錄8（295處） |
| `taoyuan_impact_get_api_resources_geojson` | GET `/api/resources.geojson?category=fire\|police\|hospital\|welfare\|gate` | 救災資源點位（814筆） |
| `taoyuan_impact_get_api_conservation_search` | GET `/api/conservation/search?q=&limit=` | 保全計畫關鍵字查詢 |
| `taoyuan_impact_get_api_conservation_layers_geojson` | GET `/api/conservation/layers.geojson?layer=villages\|hotspots\|flood\|pumps\|water-stations` | 保全計畫圖層 |
| `taoyuan_impact_get_api_evac_maps` | GET `/api/evac-maps?q=` | 附錄7疏散避難圖清單（24張） |
| `taoyuan_impact_get_api_evac_maps_id` | GET `/api/evac-maps/{id}` | 疏散避難圖PNG |
| `taoyuan_impact_get_api_water_stations_geojson` | GET `/api/water-stations.geojson` | 附錄11水位站及警戒水位（111站） |
| `taoyuan_impact_get_api_alerts_geojson` | GET `/api/alerts.geojson` | NCDR示警範圍（桃園降雨/颱風，快取10分） |
| `taoyuan_impact_get_api_pop_geojson` | GET `/api/pop.geojson?range=3d\|week` | CWA鄉鎮降雨機率（需授權碼，快取30分） |
| `taoyuan_impact_get_api_cwa_warnings_geojson` | GET `/api/cwa-warnings.geojson` | CWA天氣警特報（桃園颱風/降雨，需授權碼，快取30分） |
| `taoyuan_impact_get_api_radar_png` | GET `/api/radar.png` | CWA雷達回波校正圖（免金鑰，快取5分） |
| `taoyuan_impact_get_api_iow_river_geojson` | GET `/api/iow/river.geojson` | IoW河川/區排水位（桃園，快取10分） |
| `taoyuan_impact_get_api_rain_stations_geojson` | GET `/api/rain-stations.geojson` | CWA自動雨量站（桃園47站，需授權碼，快取10分） |
| `taoyuan_impact_get_api_water_alerts` | GET `/api/water-alerts` | 水位警戒判讀（IoW vs附錄11，快取10分） |
| `taoyuan_impact_get_ogc_collections` | GET `/ogc/collections` | OGC API - Features 9 collections（v0.4.0，共2,502筆） |
| `taoyuan_impact_get_ogc_items` | GET `/ogc/collections/{id}/items?bbox=&limit=&offset=&q=` | OGC collection features（GeoJSON） |
| `taoyuan_impact_get_wfs` | GET `/wfs?service=WFS&version=2.0.0&request=GetFeature&typeNames=impact:{id}` | WFS 2.0 GetFeature（GML/GeoJSON） |
| `taoyuan_impact_get_wms` | GET `/wms?service=WMS&version=1.3.0&request=GetMap&layers={id}&bbox=&crs=CRS:84&format=image/svg+xml` | WMS 1.3 GetMap（SVG/BMP） |

## Wrapper 設定要點 / Wrapper configuration notes

- Base URL 固定 `http://127.0.0.1:8888`；先以 `GET /health` 健康檢查，服務未啟動時回報錯誤，不要回傳假造資料。
- Tool 的 input schema 直接採 [../docs/API.md](../docs/API.md) 表格的「輸入」欄；輸出原樣回傳 JSON/CSV/GeoJSON，錯誤時回傳 HTTP 狀態碼與錯誤訊息。
- 寫入型端點（POST/PUT）若有覆寫或持久化效果，wrapper 應標示為需確認操作，不要自動重試。
- 金鑰類參數（如有）只能由使用者當次提供或經環境變數注入 wrapper，**不得**寫入 wrapper 設定檔後 commit、不得寫入本 repo 任何檔案；文件與範例一律佔位符。
- 服務僅綁 127.0.0.1；wrapper 與服務應在同一台機器，不要為了遠端 MCP 把服務改綁公網位址。

## 直接呼叫範例 / Direct call examples

```bash
curl http://127.0.0.1:8888/health
curl -X POST http://127.0.0.1:8888/population/point -H 'content-type: application/json' -d '{"longitude":121.3009,"latitude":24.9936,"radius":500,"overlap_ratio":0.2}'
curl 'http://127.0.0.1:8888/api/rain-impact?threshold=20'
curl -G http://127.0.0.1:8888/api/conservation/search --data-urlencode 'q=大園' -d 'limit=20'
curl http://127.0.0.1:8888/api/water-alerts
```

## 限制 / Limitations

- 人口為村里級粗估（平均約4,460人/里），小範圍誤差大；門牌數含商辦/單位，不等同戶籍戶數。
- 淹水潛勢為整備情境非即時預報；水位警戒判讀有基準尺度限制，incomparable/未配對不代表安全。
- 附錄7圖檔（data/evac-maps）與部分資料檔不入repo，需依data/README.md準備；CWA相關端點無授權碼會失敗。
- 輔助研判工具，輸出不應作為行政決策唯一依據；正式警戒以水務主管機關/氣象署發布為準。
