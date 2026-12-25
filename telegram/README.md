# Telegram 查詢與推播範例 / Telegram query & push example

以 Python 標準函式庫（免安裝套件）串接本機 `taoyuan-impact` REST API，提供 Telegram 指令查詢與訂閱推播。非官方發布；示警與水位判讀僅供防災研判參考，以官方發布為準，無法判讀不代表安全。

A standard-library-only Python example that connects this platform's local REST API to Telegram for command queries and subscription pushes. Not an official release; alerts and water-level judgements are for preparedness reference only, and 'cannot judge' does not mean safe.

## 安全 / Security

- Bot token 只從環境變數 `TELEGRAM_BOT_TOKEN` 讀取，**不要寫入 repo、不要貼到公開聊天室**。
- 只有 `TELEGRAM_ALLOWED_CHAT_IDS` 白名單內的 chat 可查詢與訂閱；未授權者僅能用 `/id` 取得自己的 chat id。
- 訂閱狀態存於本機 `telegram_subscriptions.json`（已列入 `telegram/.gitignore`），不含 token。

The token is read only from `TELEGRAM_BOT_TOKEN`; never commit it. Only allow-listed chat IDs can query or subscribe; others can only use `/id`.

## 啟動 / Run

先啟動平台（`http://127.0.0.1:8888`），向 BotFather 建立自己的 bot，然後：

```bash
export TELEGRAM_BOT_TOKEN='（你的 bot token）'
export TELEGRAM_ALLOWED_CHAT_IDS='（你的 chat id，多個以逗號分隔）'
python3 telegram/bot.py
```

不知道 chat id 時，先只設 token 啟動，對 bot 傳 `/id`，再把回覆值加入白名單並重新啟動。

可選環境變數：`TAOYUAN_API_BASE`（預設 `http://127.0.0.1:8888`）、`TELEGRAM_PUSH_INTERVAL_SECS`（推播檢查間隔，預設 1800 秒）、`TELEGRAM_STATE_PATH`。

## 指令 / Commands

| 指令 | 說明 |
|---|---|
| `/health` | 平台狀態（門牌點／村里／避難所數） |
| `/alerts` | NCDR 降雨／颱風示警（桃園範圍） |
| `/rain [門檻mm]` | 未來 1 小時降雨影響（需平台設 CWA 授權碼） |
| `/water` | 水位警戒判讀摘要（超警戒清單） |
| `/search <關鍵字>` | 保全計畫查詢 |
| `/shelters [關鍵字]` | 避難所查詢 |
| `/subscribe [關鍵字]` | 訂閱推播（以目前資料為基準，不補推舊資料） |
| `/unsubscribe`、`/subscriptions` | 取消／查看訂閱 |
| `/id` | 顯示 chat id |

## 測試 / Test

```bash
python3 telegram/bot.py --self-test          # 離線邏輯測試
python3 -m unittest discover -s telegram -v  # 單元測試（含 mock 推播去重）
python3 telegram/bot.py --dry-run            # 查詢本機 API 並印出，不連 Telegram
```

## 限制 / Limitations

- 範例採 long polling、單機 JSON 狀態，適合個人／小規模使用；多人正式服務請改 webhook、資料庫與權限控管。
- 推播以資料 id 去重；平台未啟動或上游資料未更新時不會推播。
- `/rain` 需平台啟動時設 `CWA_AUTH_CODE`；未設時查詢會失敗並提示。
- 推播來源為 NCDR 示警（平台快取 10 分鐘）；水位「無法判讀」不代表安全。
