#!/usr/bin/env python3
"""Telegram query/push example for taoyuan-impact (Taoyuan disaster impact).

Standard library only. The bot token is read from the environment and is
never stored in this repository. Only chat IDs listed in
TELEGRAM_ALLOWED_CHAT_IDS may query data or subscribe to pushes.
"""
from __future__ import annotations

import argparse
import json
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any

API_BASE = os.environ.get("TAOYUAN_API_BASE", "http://127.0.0.1:8888").rstrip("/")
STATE_PATH = Path(os.environ.get("TELEGRAM_STATE_PATH", "telegram_subscriptions.json"))
PUSH_INTERVAL_SECS = int(os.environ.get("TELEGRAM_PUSH_INTERVAL_SECS", "1800"))
MAX_MESSAGE = 3900

HELP = """桃園災害影響評估 / Taoyuan disaster impact
/health - 平台狀態
/alerts - NCDR 降雨／颱風示警（桃園）
/rain [門檻mm] - 未來1小時降雨影響（預設 20mm，需平台設 CWA 授權碼）
/water - 水位警戒判讀摘要
/search <關鍵字> - 保全計畫查詢（保全地區／熱點／淹水／抽水機）
/shelters [關鍵字] - 避難所查詢
/subscribe [關鍵字] - 訂閱新示警推播
/unsubscribe - 取消訂閱
/subscriptions - 查看訂閱
/id - 顯示 chat id（設定白名單用）
也可直接輸入：示警、水位
示警與判讀僅供防災研判參考，以官方發布為準；無法判讀不代表安全。"""
ALIASES = {"示警": "/alerts", "水位": "/water"}

PUSH_HEADING = "🔔 新示警"


def format_health(data: dict[str, Any]) -> str:
    return (
        "📊 桃園災害影響評估\n"
        f"狀態：{data.get('status', '?')}｜門牌點：{data.get('address_points', '?')}｜村里：{data.get('villages', '?')}\n"
        f"避難所：{data.get('shelters', '?')}｜水災避難據點：{data.get('flood_shelters', '?')}｜救災資源：{data.get('resources', '?')}"
    )


def format_alert(props: dict[str, Any]) -> str:
    lines = [f"⚠️ {props.get('event', '示警')}｜{props.get('area_desc', '')}".strip()]
    if props.get("headline"):
        lines.append(str(props["headline"]))
    if props.get("effective") or props.get("expires"):
        lines.append(f"生效：{props.get('effective', '?')} ～ {props.get('expires', '?')}")
    if props.get("sender"):
        lines.append(f"發布：{props['sender']}")
    if props.get("web"):
        lines.append(str(props["web"]))
    return "\n".join(lines)


def format_alerts(data: dict[str, Any], limit: int = 5) -> str:
    features = data.get("features") or []
    if not features:
        return f"⚠️ 示警\n{data.get('message', '目前無降雨/颱風示警')}。以官方發布為準。"
    body = "\n\n".join(format_alert(f.get("properties") or {}) for f in features[:limit])
    return clip(f"⚠️ 桃園示警（{len(features)} 筆範圍，顯示 {min(limit, len(features))} 筆）\n\n{body}")


def format_rain(data: dict[str, Any]) -> str:
    if data.get("message") and not data.get("cells"):
        return f"🌧️ 未來1小時降雨\n{data['message']}（預報時間 {data.get('forecast_time', '?')}）"
    villages = data.get("villages") or []
    names = "、".join(str(v.get("name") or v) if isinstance(v, dict) else str(v) for v in villages[:10])
    return clip(
        f"🌧️ 未來1小時降雨影響（>{data.get('threshold_mm', '?')}mm）\n"
        f"預報時間：{data.get('forecast_time', '?')}｜最大雨量：{data.get('max_mm', '?')}mm\n"
        f"影響門牌：{data.get('households', '?')}｜估計人口：{data.get('population', '?')}｜面積：{data.get('area_m2', '?')} m²\n"
        f"涵蓋里別（{len(villages)}）：{names}"
    )


def format_water(data: dict[str, Any]) -> str:
    counts = data.get("counts") or {}
    alerts = data.get("alerts") or []
    lines = [
        "🌊 水位警戒判讀",
        f"附錄11站：{counts.get('appendix_total', '?')}｜可判讀：{counts.get('comparable', '?')}｜"
        f"無法判讀：{counts.get('incomparable_datum', '?')}｜未配對：{counts.get('unpaired', '?')}",
        f"最新觀測：{data.get('latest_obs_time', '?')}",
    ]
    if alerts:
        lines.append(f"超警戒 {len(alerts)} 站：")
        for a in alerts[:5]:
            lines.append(
                f"- {a.get('name', '')}（{a.get('river', '')} {a.get('district', '')}）"
                f" 超{ a.get('exceeded_level', '?')}級警戒 {a.get('exceedance_m', '?')}m，現值 {a.get('current_level', '?')}"
            )
    else:
        lines.append("目前無超警戒站（無法判讀站不代表安全）。")
    return clip("\n".join(lines))


def format_search(data: dict[str, Any], keyword: str) -> str:
    results = data.get("results") or []
    if not results:
        return f"🔎 保全計畫查詢：{keyword}\n查無符合。"
    lines = [f"🔎 保全計畫查詢：{keyword}（共 {data.get('total', len(results))} 筆，顯示 {min(5, len(results))} 筆）"]
    for r in results[:5]:
        lines.append(f"- [{r.get('type', '')}] {r.get('label', '')}")
    return clip("\n".join(lines))


def format_shelters(data: dict[str, Any], keyword: str) -> str:
    features = data.get("features") or []
    if keyword:
        features = [f for f in features if keyword in json.dumps(f.get("properties") or {}, ensure_ascii=False)]
    if not features:
        return f"🏠 避難所查詢：{keyword or '全部'}\n查無符合。"
    lines = [f"🏠 避難所（共 {len(features)} 處，顯示 {min(5, len(features))} 處）"]
    for f in features[:5]:
        p = f.get("properties") or {}
        lines.append(f"- {p.get('name', '')}｜{p.get('address', '')}｜容量 {p.get('capacity', '?')}")
    return clip("\n".join(lines))


def fetch_items(keyword: str = "") -> list[dict[str, Any]]:
    data = api_get("/api/alerts.geojson")
    items = []
    for f in data.get("features") or []:
        p = f.get("properties") or {}
        text = format_alert(p)
        if keyword and keyword not in text:
            continue
        items.append({"id": f"{p.get('cap_url', '')}|{p.get('headline', '')}|{p.get('area_desc', '')}", "text": text})
    return items


def handle_command(command: str, arg: str) -> str | None:
    if command == "/health":
        return format_health(api_get("/health"))
    if command == "/alerts":
        return format_alerts(api_get("/api/alerts.geojson"))
    if command == "/rain":
        threshold = float(arg) if arg.replace(".", "", 1).isdigit() else 20
        return format_rain(api_get("/api/rain-impact", {"threshold": threshold}))
    if command == "/water":
        return format_water(api_get("/api/water-alerts"))
    if command == "/search":
        if not arg:
            return "用法：/search 大園"
        return format_search(api_get("/api/conservation/search", {"q": arg, "limit": 5}), arg)
    if command == "/shelters":
        return format_shelters(api_get("/api/shelters.geojson"), arg)
    return None


def format_sample() -> str:
    return format_alert({"event": "豪雨特報", "area_desc": "桃園市大園區", "headline": "示範示警"})


def self_test_extra() -> None:
    assert "大園區" in format_sample()
    assert "無降雨" in format_alerts({"features": [], "message": "目前無降雨/颱風示警"})
    assert "超警戒" in format_water({"counts": {}, "alerts": [{"name": "示範站", "exceeded_level": 2}]})


def dry_run() -> str:
    return format_health(api_get("/health")) + "\n\n" + format_alerts(api_get("/api/alerts.geojson"), limit=3)


def allowed_chat_ids() -> set[str]:
    raw = os.environ.get("TELEGRAM_ALLOWED_CHAT_IDS", "")
    return {part.strip() for part in raw.split(",") if part.strip()}


def is_authorized(chat_id: Any) -> bool:
    return str(chat_id) in allowed_chat_ids()


def api_get(path: str, params: dict[str, Any] | None = None) -> dict[str, Any]:
    url = API_BASE + path
    if params:
        url += "?" + urllib.parse.urlencode(params)
    req = urllib.request.Request(url, headers={"Accept": "application/json"})
    with urllib.request.urlopen(req, timeout=90) as resp:
        return json.loads(resp.read().decode("utf-8"))


def clip(text: str) -> str:
    return text if len(text) <= MAX_MESSAGE else text[: MAX_MESSAGE - 20] + "\n…（已截斷）"


def load_state() -> dict[str, Any]:
    if not STATE_PATH.exists():
        return {"subscriptions": {}}
    try:
        data = json.loads(STATE_PATH.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return {"subscriptions": {}}
    if not isinstance(data.get("subscriptions"), dict):
        data["subscriptions"] = {}
    return data


def save_state(state: dict[str, Any]) -> None:
    tmp = STATE_PATH.with_suffix(STATE_PATH.suffix + ".tmp")
    tmp.write_text(json.dumps(state, ensure_ascii=False, indent=2), encoding="utf-8")
    tmp.replace(STATE_PATH)


def subscribe(chat_id: Any, keyword: str, state: dict[str, Any]) -> str:
    items = fetch_items(keyword)
    state["subscriptions"][str(chat_id)] = {
        "keyword": keyword,
        "seen_ids": [str(item["id"]) for item in items if item.get("id")],
    }
    save_state(state)
    return f"已訂閱「{keyword or '全部'}」推播（目前 {len(items)} 筆作為基準，不補推舊資料）。"


def new_push_messages(state: dict[str, Any]) -> list[tuple[str, str]]:
    """Return (chat_id, text) for newly seen matching items; updates state."""
    messages: list[tuple[str, str]] = []
    changed = False
    for chat_id, sub in list(state.get("subscriptions", {}).items()):
        keyword = str(sub.get("keyword") or "")
        items = fetch_items(keyword)
        seen = set(sub.get("seen_ids") or [])
        fresh = [item for item in items if str(item.get("id")) not in seen]
        if fresh:
            body = "\n\n".join(item["text"] for item in fresh[:5])
            messages.append((chat_id, clip(f"{PUSH_HEADING}（{keyword or '全部'}，共 {len(fresh)} 筆）\n\n{body}")))
        sub["seen_ids"] = [str(item["id"]) for item in items if item.get("id")]
        changed = True
    if changed:
        save_state(state)
    return messages


def handle_text(chat_id: Any, text: str, state: dict[str, Any]) -> str:
    text = (text or "").strip()
    if text in {"/id", "id"}:
        return f"chat id: {chat_id}\n請將此值加入 TELEGRAM_ALLOWED_CHAT_IDS 後重新啟動。"
    if not is_authorized(chat_id):
        return "未授權的 chat。請先傳 /id，並由管理者加入白名單。"
    if text in ALIASES:
        text = ALIASES[text]
    parts = text.split(maxsplit=1)
    command = parts[0].split("@", 1)[0].lower() if parts else ""
    arg = parts[1].strip() if len(parts) > 1 else ""
    try:
        if command in {"/start", "/help"}:
            return HELP
        if command == "/subscribe":
            return subscribe(chat_id, arg, state)
        if command == "/unsubscribe":
            existed = state["subscriptions"].pop(str(chat_id), None) is not None
            save_state(state)
            return "已取消訂閱。" if existed else "目前沒有訂閱。"
        if command == "/subscriptions":
            sub = state["subscriptions"].get(str(chat_id))
            return f"目前訂閱：{sub.get('keyword') or '全部'}" if sub else "目前沒有訂閱。"
        result = handle_command(command, arg)
        if result is not None:
            return result
    except Exception as exc:  # keep bot alive; never echo token-bearing URLs
        return f"查詢失敗：{type(exc).__name__}。請確認本機平台已啟動（{API_BASE}）。"
    return HELP


class Telegram:
    def __init__(self, token: str):
        self.base = f"https://api.telegram.org/bot{token}"

    def call(self, method: str, payload: dict[str, Any]) -> dict[str, Any]:
        req = urllib.request.Request(
            f"{self.base}/{method}",
            data=json.dumps(payload).encode("utf-8"),
            headers={"Content-Type": "application/json"},
        )
        with urllib.request.urlopen(req, timeout=40) as resp:
            return json.loads(resp.read().decode("utf-8"))

    def send(self, chat_id: Any, text: str) -> None:
        self.call("sendMessage", {"chat_id": chat_id, "text": clip(text), "disable_web_page_preview": True})


def run_bot() -> int:
    token = os.environ.get("TELEGRAM_BOT_TOKEN", "")
    if not token:
        print("TELEGRAM_BOT_TOKEN is required", file=sys.stderr)
        return 2
    if not allowed_chat_ids():
        print("TELEGRAM_ALLOWED_CHAT_IDS is empty; only /id will answer", file=sys.stderr)
    tg = Telegram(token)
    state = load_state()
    offset = 0
    next_push = time.monotonic() + PUSH_INTERVAL_SECS
    while True:
        try:
            data = tg.call("getUpdates", {"offset": offset, "timeout": 5})
            for update in data.get("result", []):
                offset = max(offset, int(update.get("update_id", 0)) + 1)
                message = update.get("message") or {}
                chat_id = (message.get("chat") or {}).get("id")
                if chat_id is not None and message.get("text"):
                    tg.send(chat_id, handle_text(chat_id, message["text"], state))
            if time.monotonic() >= next_push:
                for chat_id, text in new_push_messages(state):
                    if is_authorized(chat_id):
                        tg.send(chat_id, text)
                next_push = time.monotonic() + PUSH_INTERVAL_SECS
        except KeyboardInterrupt:
            return 0
        except Exception as exc:
            print(f"polling error: {type(exc).__name__}", file=sys.stderr)
            time.sleep(5)


def self_test() -> int:
    os.environ["TELEGRAM_ALLOWED_CHAT_IDS"] = "123"
    state: dict[str, Any] = {"subscriptions": {}}
    assert "未授權" in handle_text(999, "/help", state)
    assert "123" in handle_text(123, "/id", state)
    self_test_extra()
    print("self-test ok")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true", help="offline logic test")
    parser.add_argument("--dry-run", action="store_true", help="query local API and print, no Telegram")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    if args.dry_run:
        print(dry_run())
        return 0
    return run_bot()


if __name__ == "__main__":
    raise SystemExit(main())
