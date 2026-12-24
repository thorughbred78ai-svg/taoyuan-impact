#!/usr/bin/env python3
"""桃園市水災保全計畫附錄8「水災避難據點位置表」-> data/taoyuan_flood_shelters.geojson

來源：桃園市政府「桃園市水災危險潛勢地區保全計畫」（中華民國115年4月版）
附錄8（計畫第88-100頁，12區、復興區未收錄）。
https://fhy.wra.gov.tw/disaster/Uploads/Download/%E6%B0%B4%E7%81%BD%E4%BF%9D%E5%85%A8%E8%A8%88%E7%95%AB/%E6%A1%83%E5%9C%92%E5%B8%82%E6%B0%B4%E7%81%BD%E4%BF%9D%E5%85%A8%E8%A8%88%E7%95%AB.pdf

表欄位：轄區/避難所名稱/地址/聯絡人/聯絡電話/收容人數。
個資紅線：聯絡人、聯絡電話兩欄以 x 座標界定，解析時直接丟棄，
不進入任何資料結構（同 data/build_conservation.py 慣例）。

去重：原始 303 列，中壢區 8 處公園/綠地於表內重複列出
（名稱+地址+收容人數完全相同），去重後 295 處。

與社會局避難所圖層（data/taoyuan_shelters_115.geojson，405 處）比對：
名稱精確 > 名稱近似（去區名前綴/-N類後綴/社區↔市民活動中心/三樓↔3樓/
包含關係）> 地址門牌相同。比對到者沿用其座標（locate_method=shelter），
properties.in_social_shelters 標明是否亦在社會局名單。

未比對到者以門牌資料定位（沿用 build_conservation.Geocoder 慣例並加強）：
精確門牌（含 之/- 號碼變體）> 巷弄門牌中位點 > 設施地標座標 >
路口近似（兩街道門牌最近對中點）> 鄰近門牌 > 街道中位點（優先同里路段）
> 里界中心 > 地標近似（LANDMARKS 表，逐筆註明）> 無法定位。
locate_method / locate_precision（高/中/低）/ locate_note 標明方式與精度；
無法定位者 geometry 為 null 並列入頂層 unlocated 清單。

用法：
  uv run --with pymupdf python3 data/build_flood_shelters.py [plan.pdf]
  # 未給 PDF 路徑則自動下載至 /tmp（與 build_conservation.py 共用暫存檔）
  # 定位需 data/ 內有門牌/村里/避難所/救災資源資料檔，缺檔時定位降級
PDF 原檔不入 repo（.gitignore 排除 *.pdf）。
"""
import csv
import json
import math
import os
import re
import statistics
import sys
import urllib.request
from collections import Counter, defaultdict

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import build_conservation as bc

PDF_URL = bc.PDF_URL
DATA_DIR = bc.DATA_DIR
DISTRICTS = bc.DISTRICTS

# 附錄8 欄位 x 界（橫式頁）：轄區/避難所名稱/地址 | 聯絡人、聯絡電話丟棄 | 收容人數
COL_BOUNDS = [(0, 134), (134, 275), (275, 490), (490, 562), (562, 675), (675, 9999)]
DROP_COLS = {3, 4}

# 地址文字變體（計畫表用字與門牌資料不一致者，僅供定位比對，不改原始地址）
TEXT_VARIANTS = [("巿", "市"), ("峨嵋", "峨眉"), ("龍岡三段", "龍岡路三段")]

# 地標近似（地址為地標描述、門牌/路口比對不到者，逐筆註明依據；精度低）
# 值：(方式, 參數, 說明)；方式 village=里界中心、intersection=兩街道最近對中點、
# facility-name=設施名稱包含比對（避難所/救災資源座標）、appendix8=附錄8其他據點座標
LANDMARKS = {
    "仁德公園": ("village", "仁美里", "地址「仁美新村旁」，以仁美里里界中心近似"),
    "龍岡公園": ("intersection", ("中山東路", "龍岡路"), "地址「龍岡圓環旁」，以中山東路/龍岡路路口近似"),
    "坤慶公園": ("facility-name", "天晟醫院", "地址「天晟醫院後方」，以天晟醫院座標近似"),
    "星河親子公園": ("appendix8", "元生公園", "地址「元生公園對面」，以元生公園定位點近似"),
    "正義健行綠地": ("street", "健行路", "地址「東明橋-健行橋」，以健行路門牌中位點近似"),
    "新興綠地": ("village", "新興里", "地址「紫雲橋-平鎮橋(含步道)」，以新興里里界中心近似"),
}

PRECISION = {
    "shelter": "高", "address": "高",
    "address-lane": "中", "address-nearest": "中", "facility": "中",
    "intersection": "中",
    "street": "低", "village": "低", "landmark": "低", "none": "無法定位",
}


def norm(s):
    return bc.norm(s).replace("巿", "市")


def variant_text(text):
    t = norm(text)
    for a, b in TEXT_VARIANTS:
        t = t.replace(a, b)
    return t


def village_of(text):
    t = norm(text).replace("桃園市", " ")
    for d in DISTRICTS:
        t = t.replace(d, " ")
    m = re.search(r"([一-龥]{1,4}里)", t)
    return m.group(1) if m else ""


# ---------------------------------------------------------------- 附錄8 解析

def extract_appendix8(doc):
    """回傳去重後清單 [{district,name,address,capacity_raw,plan_page}]。
    聯絡人/聯絡電話欄（DROP_COLS）文字不進入資料結構。"""
    rows = []
    for page in doc:
        text = page.get_text()
        if "避難所名稱" not in text or "收容人數" not in text:
            continue
        words = page.get_text("words")
        for y0, y1 in bc.page_bands(page):
            cells = [[] for _ in COL_BOUNDS]
            for w in words:
                cy = (w[1] + w[3]) / 2
                if not (y0 < cy < y1):
                    continue
                col = next((i for i, (lo, hi) in enumerate(COL_BOUNDS)
                            if lo <= w[0] < hi), None)
                if col is None or col in DROP_COLS:
                    continue  # 個資欄位不進入資料結構
                cells[col].append(w)
            district = bc.join_lines(bc.cell_lines(cells[0]))
            name = bc.join_lines(bc.cell_lines(cells[1]))
            address = bc.join_lines(bc.cell_lines(cells[2]))
            capacity_raw = bc.join_lines(bc.cell_lines(cells[5]))
            if not name or name == "避難所名稱":
                continue
            # 計畫頁碼：PDF 第92頁=計畫第88頁（封面/目錄偏移4頁）
            rows.append({"district": district, "name": name, "address": address,
                         "capacity_raw": capacity_raw,
                         "plan_page": page.number + 1 - 4})
    seen, out, dups = set(), [], []
    for r in rows:
        key = (r["district"], r["name"], r["address"], r["capacity_raw"])
        if key in seen:
            dups.append(r)
            continue
        seen.add(key)
        out.append(r)
    print(f"附錄8 原始 {len(rows)} 列，去重 {len(dups)} 列 "
          f"({', '.join(d['name'] for d in dups)})，共 {len(out)} 處",
          file=sys.stderr)
    return out


def parse_capacity(raw):
    """收容人數原文 -> (capacity int|None, capacity_type, capacity_note)"""
    m = re.search(r"([\d,]+)", raw or "")
    capacity = int(m.group(1).replace(",", "")) if m else None
    ctype = "室外" if (raw or "").startswith("室外") else ""
    note = ""
    for kw in ("第一指定開設處所", "備援處所"):
        if kw in (raw or ""):
            note = kw
    return capacity, ctype, note


# ---------------------------------------------------------------- 社會局名單比對

def name_core(name, district):
    n = norm(name)
    n = re.sub(r"\(.*?\)", "", n)
    n = re.sub(r"-\d類$", "", n)
    n = re.sub(r"\d類$", "", n)
    n = n.replace("三樓", "3樓").replace("社區活動中心", "市民活動中心")
    if n.startswith(district):
        n = n[len(district):]
    return n


def address_key(address):
    """地址 -> 街道+巷弄號鍵（供同門牌比對），無門牌號回空字串"""
    a = variant_text(address).replace("桃園市", "")
    for d in DISTRICTS:
        a = a.replace(d, "")
    a = re.sub(r"^[一-龥]{1,4}里", "", a)
    a = re.sub(r"^\d+鄰", "", a)
    m = re.search(r"([一-龥]{1,8}?(?:大道|路|街)(?:[一二三四五六七八九十\d]+段)?"
                  r"(?:\d+巷)?(?:\d+弄)?\d+(?:之\d+|-\d+)?號)", a)
    return m.group(1) if m else ""


def match_social(items, shelters):
    """逐筆比對社會局避難所；回傳比對方式統計。比對到者寫入 _social。"""
    by_district = defaultdict(list)
    for f in shelters:
        by_district[f["properties"].get("district", "")].append(f)
    stats = Counter()
    for it in items:
        cand = by_district.get(it["district"], [])
        match, how = None, ""
        for f in cand:
            if norm(f["properties"]["name"]) == norm(it["name"]):
                match, how = f, "name-exact"
                break
        if not match:
            cx = name_core(it["name"], it["district"])
            for f in cand:
                cf = name_core(f["properties"]["name"], it["district"])
                if cx and cf and (cx == cf or
                                  (len(min(cx, cf, key=len)) >= 3
                                   and (cx in cf or cf in cx))):
                    match, how = f, "name-similar"
                    break
        if not match:
            key = address_key(it["address"])
            if key:
                for f in cand:
                    if address_key(f["properties"].get("address", "")) == key:
                        match, how = f, "address"
                        break
        it["_social"] = match
        it["_match_how"] = how
        stats[how or "missing"] += 1
    return stats


# ---------------------------------------------------------------- 門牌定位（加強版）

class FloodGeocoder(bc.Geocoder):
    """沿用 build_conservation.Geocoder 的里界中心/設施索引，
    門牌索引改為保留完整點位（巷弄中位、路口最近對、同里路段中位）。"""

    def __init__(self):
        super().__init__()
        self.pts = defaultdict(list)  # (district, street) -> [(lane,alley,num,village,lon,lat)]
        self.exact_village = {}       # (district,street,lane,alley,num) -> village

    def load_addresses(self, needed_streets, needed_keys):
        path = os.path.join(DATA_DIR, "taoyuan_address_11511.csv")
        if not os.path.exists(path):
            print("warn: 門牌 CSV 不存在，略過門牌定位", file=sys.stderr)
            return
        town_by_num = {1: "桃園區", 2: "中壢區", 3: "大溪區", 4: "楊梅區",
                       5: "蘆竹區", 6: "大園區", 7: "龜山區", 8: "八德區",
                       9: "龍潭區", 10: "平鎮區", 11: "新屋區", 12: "觀音區",
                       13: "復興區"}
        with open(path, encoding="utf-8-sig") as fh:
            for row in csv.DictReader(fh):
                district = town_by_num.get(int(row["鄉鎮市區代碼"][3:5]), "")
                street = norm(row["街路段"])
                base = re.sub(r"[一二三四五六七八九十]+段$", "", street)
                if street not in needed_streets and base not in needed_streets:
                    continue
                try:
                    lon, lat = bc.twd97_to_wgs84(float(row["橫座標"]),
                                                 float(row["縱座標"]))
                except ValueError:
                    continue
                num = norm(row["號"]).replace("號", "")
                num = re.sub(r"(樓.*|之\d+樓.*)$", "", num)  # 去樓層後綴
                lane = norm(row["巷"]).replace("巷", "")
                alley = norm(row["弄"]).replace("弄", "")
                for name in {street, base}:
                    if name in needed_streets:
                        self.pts[(district, name)].append(
                            (lane, alley, num, row["村里"], lon, lat))
                        self.street_pts[(district, name)].append((lon, lat))
                    key = (district, name, lane, alley, num)
                    if key in needed_keys and key not in self.exact:
                        self.exact[key] = (lon, lat)
                        self.exact_village[key] = row["村里"]

    @staticmethod
    def _median(pts):
        return (round(statistics.median(p[0] for p in pts), 6),
                round(statistics.median(p[1] for p in pts), 6))

    def street_points(self, district, street):
        pts = self.pts.get((district, street)) or []
        if not pts:  # 區界街道門牌歸鄰區時跨區取用（僅單一行政區有此街名）
            by_d = {d: v for (d, s), v in self.pts.items() if s == street and v}
            if len(by_d) == 1:
                pts = next(iter(by_d.values()))
        return pts

    def intersection(self, district, s1, s2):
        """兩街道門牌最近對中點（格桶搜尋）；最近對 >2km 視為非路口。"""
        a = [(p[4], p[5]) for p in self.street_points(district, s1)]
        b = [(p[4], p[5]) for p in self.street_points(district, s2)]
        if not a or not b:
            return None
        cell = 0.005
        grid = defaultdict(list)
        for x, y in b:
            grid[(int(x / cell), int(y / cell))].append((x, y))
        best = None
        for x, y in a:
            gx, gy = int(x / cell), int(y / cell)
            for dx in (-2, -1, 0, 1, 2):
                for dy in (-2, -1, 0, 1, 2):
                    for x2, y2 in grid.get((gx + dx, gy + dy), []):
                        d = (x - x2) ** 2 + (y - y2) ** 2
                        if best is None or d < best[0]:
                            best = (d, x, y, x2, y2)
        if best is None or best[0] > 0.02 ** 2:
            return None
        return (round((best[1] + best[3]) / 2, 6),
                round((best[2] + best[4]) / 2, 6))

    def facility_contains(self, district, keyword):
        """設施全名包含地標關鍵字者（如「天成醫療社團法人天晟醫院」含「天晟醫院」）"""
        for d, sn, lon, lat in self.shelters:
            if keyword in sn and (not district or not d or d == district):
                return (lon, lat)
        return None

    def locate_flood(self, district, village, text):
        """回傳 ((lon,lat)|None, method, note, point_village)"""
        t = variant_text(text)
        cands = bc.street_candidates(t, district, village)
        # 1. 精確門牌（含 之/- 號碼變體）
        for street, lane, alley, num, _p in cands:
            if not num:
                continue
            for n in {num, num.replace("-", "之"), num.replace("之", "-")}:
                key = (district, street, lane, alley, n)
                hit = self.exact.get(key)
                if hit:
                    return hit, "address", "", self.exact_village.get(key, "")
        # 2. 巷弄門牌中位點 / 巷口門牌
        for street, lane, alley, num, _p in cands:
            if not lane:
                continue
            pts = self.street_points(district, street)
            same = [(p[4], p[5]) for p in pts
                    if p[0] == lane and (not alley or p[1] == alley)]
            if same:
                return self._median(same), "address-lane", "", ""
            hit = self.exact.get((district, street, "", "", lane))
            if hit:
                return hit, "address-lane", "", ""
        # 3. 設施地標座標（地址含已知設施名稱，如「內壢國中旁」）
        hit = self.facility_point(district, t)
        if hit:
            return hit, "facility", "", ""
        # 4. 路口近似（兩條主街道最近對中點）
        streets = list(dict.fromkeys(s for s, _, _, _, p in cands if p))
        for i in range(len(streets)):
            for j in range(i + 1, len(streets)):
                hit = self.intersection(district, streets[i], streets[j])
                if hit:
                    return hit, "intersection", "", ""
        # 5. 鄰近門牌（同街無巷弄、號碼差 <=50 最近者）
        for street, lane, alley, num, _p in cands:
            if lane or not num:
                continue
            m = re.match(r"(\d+)", num)
            if not m:
                continue
            target = int(m.group(1))
            best = None
            for ln, al, n, vill, lon, lat in self.street_points(district, street):
                if ln or al:
                    continue
                mm = re.match(r"(\d+)", n)
                if not mm:
                    continue
                diff = abs(int(mm.group(1)) - target)
                if diff <= 50 and (best is None or diff < best[0]):
                    best = (diff, lon, lat, vill)
            if best:
                return (best[1], best[2]), "address-nearest", f"同街鄰近門牌（號碼差{best[0]}）", best[3]
        # 6. 街道中位點（優先同里路段）
        for street, lane, alley, num, _p in cands:
            pts = self.street_points(district, street)
            if not pts:
                continue
            if village:
                same = [(p[4], p[5]) for p in pts if p[3] == village]
                if len(same) >= 3:
                    return self._median(same), "street", f"{street}（{village}路段）中位點", village
            return self._median([(p[4], p[5]) for p in pts]), "street", f"{street}門牌中位點", ""
        # 7. 里界中心
        if village and (district, village) in self.village_center:
            return self.village_center[(district, village)], "village", "", village
        return None, "none", "", ""



def village_at(lon, lat, district, polygons):
    """定位點落入里界多邊形 -> 里名（地址未載里別時補齊區里欄位）"""
    for town, name, ring, bbox in polygons:
        if town != district:
            continue
        if not (bbox[0] <= lon <= bbox[2] and bbox[1] <= lat <= bbox[3]):
            continue
        inside = False
        j = len(ring) - 1
        for i in range(len(ring)):
            xi, yi = ring[i]
            xj, yj = ring[j]
            if (yi > lat) != (yj > lat) and \
                    lon < (xj - xi) * (lat - yi) / (yj - yi) + xi:
                inside = not inside
            j = i
        if inside:
            return name
    return ""


def load_village_polygons():
    path = os.path.join(DATA_DIR, "taoyuan_population_village_11511.geojson")
    if not os.path.exists(path):
        return []
    gj = json.load(open(path, encoding="utf-8"))
    out = []
    for f in gj["features"]:
        ring = f["geometry"]["coordinates"][0]
        xs = [c[0] for c in ring]
        ys = [c[1] for c in ring]
        out.append((f["properties"]["TOWNNAME"], f["properties"]["VILLNAME"],
                    ring, (min(xs), min(ys), max(xs), max(ys))))
    return out

# ---------------------------------------------------------------- 主程式

def main():
    try:
        import pymupdf
    except ImportError:
        sys.exit("需要 PyMuPDF：uv run --with pymupdf python3 data/build_flood_shelters.py")
    pdf_path = sys.argv[1] if len(sys.argv) > 1 else "/tmp/taoyuan-conservation-plan.pdf"
    if not os.path.exists(pdf_path):
        print(f"下載 {PDF_URL} -> {pdf_path}", file=sys.stderr)
        urllib.request.urlretrieve(PDF_URL, pdf_path)
    doc = pymupdf.open(pdf_path)
    items = extract_appendix8(doc)

    shelters_path = os.path.join(DATA_DIR, "taoyuan_shelters_115.geojson")
    shelters = []
    if os.path.exists(shelters_path):
        shelters = json.load(open(shelters_path, encoding="utf-8"))["features"]
    stats = match_social(items, shelters)
    print(f"社會局名單比對：{dict(stats)}", file=sys.stderr)

    # 未比對到者門牌定位
    geo = FloodGeocoder()
    missing = [it for it in items if not it["_social"]]
    needed_streets, needed_keys = set(), set()
    for it in missing:
        it["_village"] = village_of(it["address"])
        t = variant_text(it["address"])
        for street, lane, alley, num, _p in bc.street_candidates(
                t, it["district"], it["_village"]):
            needed_streets.add(street)
            if num:
                for n in {num, num.replace("-", "之"), num.replace("之", "-")}:
                    needed_keys.add((it["district"], street, lane, alley, n))
            if lane:
                needed_keys.add((it["district"], street, "", "", lane))
    # 地標近似所需街道一併收集
    for kind, param, _note in LANDMARKS.values():
        if kind == "intersection":
            needed_streets.update(param)
        elif kind == "street":
            needed_streets.add(param)
    geo.load_addresses(needed_streets, needed_keys)

    located_by_name = {}
    for it in items:
        if it["_social"]:
            lon, lat = it["_social"]["geometry"]["coordinates"]
            located_by_name[it["name"]] = (lon, lat)
    for it in missing:
        hit, method, note, pvill = geo.locate_flood(
            it["district"], it["_village"], it["address"])
        it["_hit"], it["_method"], it["_note"], it["_pvill"] = hit, method, note, pvill
        if hit:
            located_by_name[it["name"]] = hit
    # 地標近似（門牌/路口/里中心皆不到者，或里中心精度過低的指定筆）
    for it in missing:
        if it["_method"] not in ("none", "village") or it["name"] not in LANDMARKS:
            continue
        kind, param, note = LANDMARKS[it["name"]]
        hit = None
        if kind == "village":
            hit = geo.village_center.get((it["district"], param))
            if hit:
                it["_pvill"] = param
        elif kind == "intersection":
            hit = geo.intersection(it["district"], param[0], param[1])
        elif kind == "facility-name":
            hit = geo.facility_contains(it["district"], param)
        elif kind == "appendix8":
            hit = located_by_name.get(param)
        elif kind == "street":
            pts = geo.street_points(it["district"], param)
            if pts:
                hit = geo._median([(p[4], p[5]) for p in pts])
        if hit:
            it["_hit"], it["_method"], it["_note"] = hit, "landmark", note

    polygons = load_village_polygons()
    features, unlocated = [], []
    methods = Counter()
    for it in items:
        capacity, ctype, cnote = parse_capacity(it["capacity_raw"])
        social = it["_social"]
        if social:
            lon, lat = social["geometry"]["coordinates"]
            method, note = "shelter", ""
            village = (village_of(it["address"])
                       or social["properties"].get("village", ""))
            social_name = social["properties"]["name"]
        else:
            hit, method, note = it["_hit"], it["_method"], it["_note"]
            lon, lat = hit if hit else (None, None)
            village = it["_village"] or it.get("_pvill", "")
            social_name = ""
        if not village and lon is not None:
            village = village_at(lon, lat, it["district"], polygons)
        methods[method] += 1
        props = {
            "name": it["name"],
            "district": it["district"],
            "village": village,
            "address": it["address"],
            "capacity": capacity,
            "capacity_raw": it["capacity_raw"],
            "capacity_type": ctype,
            "capacity_note": cnote,
            "source": "桃園市水災危險潛勢地區保全計畫附錄8（115年4月版）",
            "plan_page": it["plan_page"],
            "in_social_shelters": bool(social),
            "social_shelter_name": social_name,
            "locate_method": method,
            "locate_precision": PRECISION[method],
            "locate_note": note,
        }
        geometry = ({"type": "Point", "coordinates": [lon, lat]}
                    if lon is not None else None)
        if geometry is None:
            unlocated.append({"name": it["name"], "district": it["district"],
                              "address": it["address"]})
        features.append({"type": "Feature", "properties": props,
                         "geometry": geometry})

    located = len(features) - len(unlocated)
    in_social = sum(1 for f in features if f["properties"]["in_social_shelters"])
    out = {
        "type": "FeatureCollection",
        "name": "桃園市水災避難據點（保全計畫附錄8）",
        "source": {
            "title": "桃園市水災危險潛勢地區保全計畫 附錄8 桃園市轄內水災避難據點位置表",
            "publisher": "桃園市政府",
            "version": "中華民國115年4月",
            "url": PDF_URL,
            "note": (f"12區共{len(features)}處（原始303列去重8列，復興區未收錄）；"
                     "聯絡人、聯絡電話於解析時丟棄，未存入本檔。"
                     f"與社會局405處避難所名單重疊{in_social}處，"
                     f"另{len(features) - in_social}處不在該名單。"),
        },
        "counts": {
            "total": len(features),
            "located": located,
            "unlocated": len(unlocated),
            "in_social_shelters": in_social,
            "not_in_social_shelters": len(features) - in_social,
            "by_district": dict(Counter(f["properties"]["district"]
                                        for f in features)),
            "by_locate_method": dict(methods),
        },
        "unlocated": unlocated,
        "features": features,
    }
    out_path = os.path.join(DATA_DIR, "taoyuan_flood_shelters.geojson")
    with open(out_path, "w", encoding="utf-8") as fh:
        json.dump(out, fh, ensure_ascii=False, indent=1)
    print(f"wrote {out_path}: total={len(features)} located={located} "
          f"unlocated={len(unlocated)} in_social={in_social}")
    print("locate methods:", dict(methods))
    for u in unlocated:
        print("unlocated:", u)


if __name__ == "__main__":
    main()
