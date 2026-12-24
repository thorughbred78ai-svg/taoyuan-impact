#!/usr/bin/env python3
"""桃園市水災危險潛勢地區保全計畫 PDF -> data/taoyuan_conservation.json

來源：桃園市政府「桃園市水災危險潛勢地區保全計畫」（中華民國115年4月版）
https://fhy.wra.gov.tw/disaster/Uploads/Download/%E6%B0%B4%E7%81%BD%E4%BF%9D%E5%85%A8%E8%A8%88%E7%95%AB/%E6%A1%83%E5%9C%92%E5%B8%82%E6%B0%B4%E7%81%BD%E4%BF%9D%E5%85%A8%E8%A8%88%E7%95%AB.pdf

解析範圍：表2-1 保全計畫表、表3-1 移動式抽水機預佈表、
附錄2 近三年重大淹水地區、附錄3 高積（淹）水潛勢區防汛熱點、
附錄7 縣市級/鄉鎮市級與各里疏散避難圖（擷取 PNG 至 data/evac-maps/，
索引寫入 JSON 的 evac_maps；圖檔不入 repo，.gitignore 排除）、
附錄11 水災應變水位站及警戒水位表（站名/水系/位置/一二級警戒水位/LON/LAT，
表內座標直接定位，locate_method=plan-table）。
個資紅線：里長姓名、聯絡電話、抽水機保管人與電話欄位在解析時直接丟棄，
不寫入 JSON（欄位以 x 座標界定，個人欄位的文字不進入任何資料結構）。

定位（若 data/ 內有對應檔案）：
- 避難處所名稱比對 taoyuan_shelters_115.geojson
- 地址/地點門牌比對 taoyuan_address_11511.csv（精確門牌 > 路口近似 > 街道中位點）
- 里名比對 taoyuan_population_village_11511.geojson 里界中心
locate_method 標明定位方式；無法定位者 lon/lat 為 null，僅供查詢呈現。

用法：
  uv run --with pymupdf python3 data/build_conservation.py [plan.pdf]
  # 或 pip install --user pymupdf 後 python3 data/build_conservation.py [plan.pdf]
  # 未給 PDF 路徑則自動下載至 /tmp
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
from collections import defaultdict

PDF_URL = ("https://fhy.wra.gov.tw/disaster/Uploads/Download/"
           "%E6%B0%B4%E7%81%BD%E4%BF%9D%E5%85%A8%E8%A8%88%E7%95%AB/"
           "%E6%A1%83%E5%9C%92%E5%B8%82%E6%B0%B4%E7%81%BD%E4%BF%9D%E5%85%A8%E8%A8%88%E7%95%AB.pdf")
DATA_DIR = os.path.dirname(os.path.abspath(__file__))
DISTRICTS = ["桃園區", "中壢區", "平鎮區", "八德區", "楊梅區", "蘆竹區", "大溪區",
             "龍潭區", "龜山區", "大園區", "觀音區", "新屋區", "復興區"]

# ---------------------------------------------------------------- PDF 表格切列

def page_bands(page):
    """以表格水平框線切列，回傳 [(y0, y1), ...]"""
    ys = []
    for d in page.get_drawings():
        r = d["rect"]
        if r.width > 100 and r.height < 3:
            ys.append(round(r.y0, 1))
    ys = sorted(set(ys))
    # 合併相距 <2pt 的重複線
    merged = []
    for y in ys:
        if not merged or y - merged[-1] > 2:
            merged.append(y)
    return list(zip(merged, merged[1:]))


def cell_lines(words):
    """words: [(x0,y0,x1,y1,text)] -> 依 y 分行、行內依 x 串接的文字行清單"""
    lines = []
    for w in sorted(words, key=lambda w: (w[1], w[0])):
        if lines and abs(w[1] - lines[-1][0]) <= 3:
            lines[-1][1].append(w)
        else:
            lines.append([w[1], [w]])
    out = []
    for _, ws in lines:
        out.append("".join(w[4] for w in sorted(ws, key=lambda w: w[0])).strip())
    return [t for t in out if t]


def join_lines(lines, sep_after=()):
    """多行儲存格串接；前一行以 sep_after 結尾時以「、」分隔（多個避難處所/地址）"""
    out = ""
    for t in lines:
        if out and sep_after and out.endswith(sep_after):
            out += "、"
        out += t
    return out


def extract_rows(doc, page_pred, col_bounds, drop_cols=()):
    """回傳每列的欄位行清單 [[lines,...], ...]；drop_cols 欄位文字直接丟棄。"""
    rows = []
    for page in doc:
        text = page.get_text()
        if not page_pred(text):
            continue
        words = page.get_text("words")  # x0,y0,x1,y1,word,...
        for y0, y1 in page_bands(page):
            cells = [[] for _ in col_bounds]
            for w in words:
                cy = (w[1] + w[3]) / 2
                if not (y0 < cy < y1):
                    continue
                col = None
                for i, (lo, hi) in enumerate(col_bounds):
                    if lo <= w[0] < hi:
                        col = i
                        break
                if col is None or col in drop_cols:
                    continue  # 個資欄位不進入資料結構
                cells[col].append(w)
            rows.append([cell_lines(c) for c in cells])
    return rows


def merge_fragments(rows, is_anchor):
    """跨頁續列：無錨點的片段列併入前一列（逐欄附加行）。"""
    out = []
    for r in rows:
        if is_anchor(r) or not out:
            out.append([list(c) for c in r])
        else:
            for i, c in enumerate(r):
                out[-1][i].extend(c)
    return out

# ---------------------------------------------------------------- 文字正規化

FW = str.maketrans("０１２３４５６７８９", "0123456789")

def norm(s):
    return (s or "").translate(FW).replace(" ", "").replace("　", "")

def parse_area(area):
    """保全地區文字 -> (district, [villages])"""
    area = norm(area)
    district = next((d for d in DISTRICTS if area.startswith(d) or d in area), "")
    rest = area[len(district):] if area.startswith(district) else area
    villages = re.findall(r"([一-龥]{1,4}里)", rest)
    # 描述型地區（如「楊新路3段至4段老飯店-瑞原里、上田里」）取 '-' 之後或全部里名
    if "-" in rest:
        tail = re.findall(r"([一-龥]{1,4}里)", rest.split("-", 1)[1])
        if tail:
            villages = tail
    villages = list(dict.fromkeys(villages))
    return district, villages

# ---------------------------------------------------------------- 定位

def twd97_to_wgs84(x, y):
    a, f, k0 = 6378137.0, 1 / 298.257222101, 0.9999
    lon0 = math.radians(121.0)
    e2 = f * (2 - f)
    mu = (y / k0) / (a * (1 - e2 / 4 - 3 * e2**2 / 64 - 5 * e2**3 / 256))
    e1 = (1 - math.sqrt(1 - e2)) / (1 + math.sqrt(1 - e2))
    fp = (mu + (3 * e1 / 2 - 27 * e1**3 / 32) * math.sin(2 * mu)
          + (21 * e1**2 / 16 - 55 * e1**4 / 32) * math.sin(4 * mu)
          + (151 * e1**3 / 96) * math.sin(6 * mu)
          + (1097 * e1**4 / 512) * math.sin(8 * mu))
    ep2 = e2 / (1 - e2)
    sf, cf, tf = math.sin(fp), math.cos(fp), math.tan(fp)
    c1, t1 = ep2 * cf**2, tf**2
    n1 = a / math.sqrt(1 - e2 * sf**2)
    r1 = a * (1 - e2) / (1 - e2 * sf**2) ** 1.5
    d = (x - 250000.0) / (n1 * k0)
    lat = fp - (n1 * tf / r1) * (d**2 / 2
          - (5 + 3 * t1 + 10 * c1 - 4 * c1**2 - 9 * ep2) * d**4 / 24
          + (61 + 90 * t1 + 298 * c1 + 45 * t1**2 - 252 * ep2 - 3 * c1**2) * d**6 / 720)
    lon = lon0 + (d - (1 + 2 * t1 + c1) * d**3 / 6
          + (5 - 2 * c1 + 28 * t1 - 8 * c1**2 + 8 * ep2 + 24 * t1**2) * d**5 / 120) / cf
    return round(math.degrees(lon), 6), round(math.degrees(lat), 6)


STREET_RE = re.compile(
    r"([一-龥]{1,6}?(?:大道|路|街))([一二三四五六七八九十\d]+段)?"
    r"(?:(\d+)巷)?(?:(\d+)弄)?(\d+(?:之\d+|-\d+)?)?號?")
CN_DIGIT = {"一": "1", "二": "2", "三": "3", "四": "4", "五": "5",
            "六": "6", "七": "7", "八": "8", "九": "9", "十": "10"}
DIGIT_CN = {v: k for k, v in CN_DIGIT.items()}

def street_candidates(text, district="", village=""):
    """從地址/地點文字擷取 (街道, 巷, 弄, 號) 候選清單"""
    t = norm(text)
    for token in ["桃園市"] + DISTRICTS + ([village] if village else []):
        t = t.replace(token, " ")
    t = re.sub(r"\d+鄰", " ", t)  # 「南港里9鄰大觀路」->「南港里 大觀路」
    # 里名殘留（如「大智里福國北街」）以空白切開，避免併入街名
    t = re.sub(r"[一-龥]{1,4}里(?=[\d ]|[一-龥]{1,6}(?:大道|路|街))", " ", t)
    out = []
    for m in STREET_RE.finditer(t):
        street, seg, lane, alley, num = m.groups()
        street = street.strip()
        if len(street) < 2 or street in ("道路", "馬路"):
            continue
        names = []
        if seg:
            names.append(street + seg)
            # 段別數字/中文互換變體（CSV 街路段多用中文段別，如「介壽路二段」）
            core = seg[:-1]
            alt = "".join(DIGIT_CN.get(ch, CN_DIGIT.get(ch, ch)) for ch in core) + "段"
            if alt != seg:
                names.append(street + alt)
            names.append(street)  # CSV 街路段可能不含段別
        else:
            names.append(street)
        # 前綴殘留變體（如「五權中正東路」->「中正東路」），優先序在後
        base = names[0]
        for i in range(1, len(base) - 2):
            if base[i:] not in names:
                names.append(base[i:])
        for i, name in enumerate(names):
            out.append((name, lane or "", alley or "", num or "", i == 0))
    return out


class Geocoder:
    def __init__(self):
        self.village_center = {}   # (district, village) -> (lon, lat)
        self.shelters = []         # (district, name_norm, lon, lat)
        self.exact = {}            # (district, street, lane, alley, num) -> (lon, lat)
        self.street_pts = defaultdict(list)  # (district, street) -> [(lon,lat)] 取樣
        self.village_num = {}      # (district, village, num) -> (lon, lat) 地區門牌
        self._load_villages()
        self._load_shelters()

    def _load_villages(self):
        path = os.path.join(DATA_DIR, "taoyuan_population_village_11511.geojson")
        if not os.path.exists(path):
            print("warn: 村里 geojson 不存在，略過里界中心定位", file=sys.stderr)
            return
        gj = json.load(open(path, encoding="utf-8"))
        for f in gj["features"]:
            p = f["properties"]
            ring = f["geometry"]["coordinates"][0]
            # 多邊形重心
            a = cx = cy = 0.0
            for (x0, y0), (x1, y1) in zip(ring, ring[1:] + ring[:1]):
                cr = x0 * y1 - x1 * y0
                a += cr; cx += (x0 + x1) * cr; cy += (y0 + y1) * cr
            if abs(a) < 1e-12:
                cx = statistics.mean(p_[0] for p_ in ring)
                cy = statistics.mean(p_[1] for p_ in ring)
            else:
                cx, cy = cx / (3 * a), cy / (3 * a)
            self.village_center[(p["TOWNNAME"], p["VILLNAME"])] = (round(cx, 6), round(cy, 6))

    def _load_shelters(self):
        path = os.path.join(DATA_DIR, "taoyuan_shelters_115.geojson")
        if not os.path.exists(path):
            return
        gj = json.load(open(path, encoding="utf-8"))
        for f in gj["features"]:
            p = f["properties"]
            lon, lat = f["geometry"]["coordinates"]
            self.shelters.append((p.get("district", ""), norm(p.get("name", "")), lon, lat))
        # 救災資源點位名稱一併作為設施定位索引（醫院/學校等）
        rpath = os.path.join(DATA_DIR, "taoyuan_resources.geojson")
        if os.path.exists(rpath):
            rgj = json.load(open(rpath, encoding="utf-8"))
            for f in rgj["features"]:
                p = f["properties"]
                lon, lat = f["geometry"]["coordinates"]
                addr = p.get("address", "")
                d = next((x for x in DISTRICTS if x in addr), "")
                self.shelters.append((d, norm(p.get("name", "")), lon, lat))

    def load_addresses(self, needed_streets, needed_keys):
        """掃門牌 CSV，只保留需要的街道取樣點與精確門牌。"""
        path = os.path.join(DATA_DIR, "taoyuan_address_11511.csv")
        if not os.path.exists(path):
            print("warn: 門牌 CSV 不存在，略過門牌定位", file=sys.stderr)
            return
        town_by_num = {}
        # 鄉鎮代碼 680XX00 的 XX 與村里 CODE2 對應：由里界檔推導，缺檔時用內建表
        builtin = {1: "桃園區", 2: "中壢區", 3: "大溪區", 4: "楊梅區", 5: "蘆竹區",
                   6: "大園區", 7: "龜山區", 8: "八德區", 9: "龍潭區", 10: "平鎮區",
                   11: "新屋區", 12: "觀音區", 13: "復興區"}
        town_by_num = builtin
        with open(path, encoding="utf-8-sig") as fh:
            for row in csv.DictReader(fh):
                district = town_by_num.get(int(row["鄉鎮市區代碼"][3:5]), "")
                street = norm(row["街路段"])
                # 地點文字常省略段別（青埔路 vs CSV 青埔路二段）：以去段別街名一併收集
                base = re.sub(r"[一二三四五六七八九十]+段$", "", street)
                if street not in needed_streets and base not in needed_streets and not row["地區"]:
                    continue
                try:
                    lonlat = twd97_to_wgs84(float(row["橫座標"]), float(row["縱座標"]))
                except ValueError:
                    continue
                num = norm(row["號"]).replace("號", "")
                lane, alley = norm(row["巷"]), norm(row["弄"])
                for name in {street, base}:
                    key = (district, name, lane, alley, num)
                    if key in needed_keys and key not in self.exact:
                        self.exact[key] = lonlat
                    if name in needed_streets:
                        pts = self.street_pts[(district, name)]
                        if len(pts) < 800:
                            pts.append(lonlat)
                if row["地區"]:
                    vk = (district, row["村里"], num)
                    if vk in needed_keys and vk not in self.village_num:
                        self.village_num[vk] = lonlat

    def shelter_point(self, district, name):
        n = norm(name)
        best = None
        for d, sn, lon, lat in self.shelters:
            if district and d and d != district:
                continue
            if sn and (sn in n or n in sn):
                if best is None or len(sn) > len(best[0]):
                    best = (sn, lon, lat)
        return (best[1], best[2]) if best else None

    def street_median(self, district, street):
        pts = self.street_pts.get((district, street)) or []
        if not pts:
            # 該街名僅存在於單一行政區時跨區取用（如區界街道門牌歸鄰區）
            by_district = {d: v for (d, s), v in self.street_pts.items() if s == street and v}
            if len(by_district) == 1:
                pts = next(iter(by_district.values()))
            elif not district:
                pts = [p for v in by_district.values() for p in v]
        if not pts:
            return None
        return (round(statistics.median(p[0] for p in pts), 6),
                round(statistics.median(p[1] for p in pts), 6))

    def facility_point(self, district, text):
        """地點文字含已知設施名稱（避難所/救災資源）時以其座標定位"""
        t = norm(text)
        best = None
        for d, sn, lon, lat in self.shelters:
            if len(sn) >= 4 and sn in t and (not district or not d or d == district):
                if best is None or len(sn) > len(best[0]):
                    best = (sn, lon, lat)
        return (best[1], best[2]) if best else None

    def intersection(self, district, s1, s2):
        """兩街道門牌點最近對中點（路口近似）"""
        def pts(s):
            v = self.street_pts.get((district, s)) or []
            if not v:
                v = [p for (d, st), vv in self.street_pts.items() if st == s for p in vv]
            return v[:: max(1, len(v) // 300)]
        a, b = pts(s1), pts(s2)
        if not a or not b:
            return None
        best = min(((x1 - x2) ** 2 + (y1 - y2) ** 2, x1, y1, x2, y2)
                   for x1, y1 in a for x2, y2 in b)
        if best[0] > 0.02 ** 2:  # 最近對 >2km 視為非路口
            return None
        return (round((best[1] + best[3]) / 2, 6), round((best[2] + best[4]) / 2, 6))

    def locate(self, district, village, text):
        """回傳 ((lon,lat)|None, method)"""
        cands = street_candidates(text, district, village)
        for street, lane, alley, num, _primary in cands:
            if num:
                hit = self.exact.get((district, street, lane, alley, num))
                if hit:
                    return hit, "address"
                if lane:  # 巷弄號查無，退巷口門牌
                    hit = self.exact.get((district, street, "", "", lane))
                    if hit:
                        return hit, "address-lane"
        hit = self.facility_point(district, text)
        if hit:
            return hit, "facility"
        streets = list(dict.fromkeys(s for s, _, _, _, primary in cands if primary))
        if len(streets) >= 2:
            hit = self.intersection(district, streets[0], streets[1])
            if hit:
                return hit, "intersection"
        for street, lane, alley, num, _primary in cands:
            hit = self.street_median(district, street)
            if hit:
                return hit, "street"
        # 無街名門牌（如「下埔里4鄰后湖10之3號」）
        m = re.search(r"(\d+(?:之\d+)?)號", norm(text))
        if m and village:
            hit = self.village_num.get((district, village, m.group(1)))
            if hit:
                return hit, "address"
        if village and (district, village) in self.village_center:
            return self.village_center[(district, village)], "village"
        return None, "none"

# ---------------------------------------------------------------- 主解析

# ---------------------------------------------------------------- 附錄7/11

def extract_evac_maps(doc):
    """附錄7 疏散避難圖：鄉鎮市級（各區）+ 各轄區各里簡介圖。
    逐圖以標題文字定位下方圖片，渲染裁切（含標題）存 data/evac-maps/*.png，
    回傳索引清單。圖檔不入 repo。"""
    import pymupdf
    out_dir = os.path.join(DATA_DIR, "evac-maps")
    os.makedirs(out_dir, exist_ok=True)
    maps = []
    for page in doc:
        text = page.get_text()
        # 各里簡介頁（附錄7後段）標題僅「桃園市X區Y里」，不含「疏散避難圖」
        if "疏散避難圖" not in text and not re.search(r"桃園市.{2,3}區.{1,6}?(?:里|部落)", norm(text)):
            continue
        titles = []
        for b in page.get_text("blocks"):
            t = norm(b[4]).strip()
            m = re.match(r"^(.{2,3}區)疏散避難圖$", t)
            if m:
                titles.append((b, m.group(1), "", t))
                continue
            m = re.match(r"^桃園市(.{2,3}區)(.{1,6}?(?:里|部落))$", t)
            if m:
                titles.append((b, m.group(1), m.group(2), t))
        if not titles:
            continue
        imgs = sorted(page.get_image_info(xrefs=True), key=lambda im: im["bbox"][1])
        for (b, district, village, title), img in zip(sorted(titles, key=lambda x: x[0][1]), imgs):
            level = "village" if village else "district"
            name = district + village
            clip = pymupdf.Rect(img["bbox"])
            clip.y0 = min(clip.y0, b[1] - 4)
            clip.x0 = max(0, clip.x0 - 6); clip.x1 += 6; clip.y1 += 6
            pix = page.get_pixmap(clip=clip, dpi=200)
            fname = f"{name}疏散避難圖.png"
            pix.save(os.path.join(out_dir, fname))
            maps.append({
                "id": f"{level}-{district}" + (f"-{village}" if village else ""),
                "level": level, "district": district, "village": village,
                "title": title if village else f"{district}疏散避難圖",
                "file": fname, "page": page.number + 1,
                "width": pix.width, "height": pix.height,
            })
    return maps


def extract_water_stations(doc):
    """附錄11 水災應變水位站及警戒水位表（橫式頁，欄位以 x 座標界定）：
    站碼(管理單位，首列「水務局」後空白)/站名/水系/位置(區)/一級/二級警戒水位/LON/LAT。
    部分列水系欄空白。座標為表內 LON/LAT。"""
    stations = []
    for page in doc:
        if "警戒水位" not in page.get_text() or "LON" not in page.get_text():
            continue
        words = page.get_text("words")
        rows = {}
        for w in words:
            rows.setdefault(round(w[1] / 4), []).append(w)
        pending_name = ""
        for k in sorted(rows):
            cells = {}
            for w in sorted(rows[k], key=lambda w: w[0]):
                x = w[0]
                col = ("code" if x < 100 else "name" if x < 270 else
                       "river" if x < 370 else "district" if x < 425 else
                       "level1" if x < 520 else "level2" if x < 610 else
                       "lon" if x < 685 else "lat")
                cells.setdefault(col, []).append(w[4])
            lon = norm("".join(cells.get("lon", [])))
            lat = norm("".join(cells.get("lat", [])))
            if not re.fullmatch(r"121\.\d+", lon) or not re.fullmatch(r"2[45]\.\d+", lat):
                cont = norm("".join(cells.get("name", []))) or norm("".join(cells.get("code", [])))
                if cont and cont not in ("站名", "站碼", "水系", "位置"):
                    if stations and stations[-1]["name"].count("(") > stations[-1]["name"].count(")"):
                        stations[-1]["name"] += cont  # 跨列續名併入上一站
                    else:
                        pending_name = cont  # 站名先行、座標在下一列
                continue
            def num(key):
                v = norm("".join(cells.get(key, [])))
                try:
                    return float(v)
                except ValueError:
                    return None
            code = norm("".join(cells.get("code", [])))
            name = norm("".join(cells.get("name", [])))
            if not name and pending_name:
                code, name = pending_name, pending_name.rsplit("-", 1)[-1]
            pending_name = ""
            if code.startswith("DR") and name and not code.endswith(name):
                # 長站名溢出站碼欄至站名欄：合併還原完整站碼，站名取編號後段
                code = code + name
                name = re.sub(r"^DR[0-9]+-[0-9]+-", "", code)
            elif not name and "-" in code:
                name = code.rsplit("-", 1)[-1]
            stations.append({
                "code": code,
                "name": name,
                "river": norm("".join(cells.get("river", []))),
                "district": norm("".join(cells.get("district", []))),
                "level1": num("level1"), "level2": num("level2"),
                "lon": float(lon), "lat": float(lat),
                "locate_method": "plan-table",
            })
    return stations


def main():
    try:
        import pymupdf
    except ImportError:
        sys.exit("需要 PyMuPDF：pip install pymupdf（或 pip install --user pymupdf）")
    pdf_path = sys.argv[1] if len(sys.argv) > 1 else "/tmp/taoyuan-conservation-plan.pdf"
    if not os.path.exists(pdf_path):
        print(f"下載 {PDF_URL} -> {pdf_path}", file=sys.stderr)
        urllib.request.urlretrieve(PDF_URL, pdf_path)
    doc = pymupdf.open(pdf_path)

    # 表2-1 保全計畫表（橫式）：地區/戶數/人數/避難處所/地址 | 里長姓名、電話丟棄
    rows = extract_rows(
        doc, lambda t: "避難處所地址" in t and "保全" in t,
        [(0, 165), (165, 210), (210, 255), (255, 385), (385, 560), (560, 9999)],
        drop_cols={5})
    rows = [r for r in rows if any(r) and "水災危險潛勢地" not in join_lines(r[0])]
    rows = merge_fragments(rows, lambda r: bool(r[1]) and r[1][0].isdigit())
    conservation = []
    for area_l, hh_l, pp_l, shelter_l, addr_l, _ in rows:
        area = join_lines(area_l)
        if not area or not hh_l:
            continue
        district, villages = parse_area(area)
        conservation.append({
            "district": district,
            "village": villages[0] if villages else "",
            "villages": villages,
            "area_text": area,
            "households": int(hh_l[0]) if hh_l[0].isdigit() else None,
            "people": int(pp_l[0]) if pp_l and pp_l[0].isdigit() else None,
            "shelter": join_lines(shelter_l, ("中心", "國小", "國中", "高中", "會館", "公所", "學院", "館")),
            "shelter_address": join_lines(addr_l, ("號", "樓")),
        })

    # 附錄2 近三年重大淹水地區：區別/編號/地點/致災原因/解決對策
    rows = extract_rows(
        doc, lambda t: "解決對策" in t and "區別" in t,
        [(0, 95.5), (95.5, 118.3), (118.3, 257.7), (257.7, 397), (397, 9999)])
    rows = [r for r in rows if any(r) and join_lines(r[0]) != "區別"]
    rows = merge_fragments(rows, lambda r: bool(r[1]) and r[1][0].isdigit())
    flood = []
    for dist_l, no_l, loc_l, cause_l, counter_l in rows:
        if not no_l:
            continue
        flood.append({
            "no": int(no_l[0]),
            "district": join_lines(dist_l) + "區" if dist_l and not join_lines(dist_l).endswith("區") else join_lines(dist_l),
            "location": join_lines(loc_l),
            "cause": join_lines(cause_l),
            "countermeasure": join_lines(counter_l),
        })

    # 附錄3 防汛熱點：行政區/村里道路/致災原因/預定對策
    rows = extract_rows(
        doc, lambda t: "預定對策" in t and "行政區" in t,
        [(0, 92.1), (92.1, 205.2), (205.2, 396.5), (396.5, 9999)])
    # 表頭跨兩帶（致災位置/行政區分行）需一併剔除，避免併入前頁末列
    rows = [r for r in rows if any(r) and join_lines(r[0]) != "行政區"
            and join_lines(r[1]) != "致災位置"]
    rows = merge_fragments(rows, lambda r: bool(r[0]))
    hotspots = []
    for dist_l, loc_l, cause_l, counter_l in rows:
        if not dist_l:
            continue
        hotspots.append({
            "district": join_lines(dist_l),
            "location": join_lines(loc_l),
            "cause": join_lines(cause_l),
            "countermeasure": join_lines(counter_l),
        })

    # 表3-1 移動式抽水機預佈表：保全地區/尺寸 | 保管人、電話丟棄 | 預佈地點
    rows = extract_rows(
        doc, lambda t: "抽水機預佈地點" in t,
        [(0, 139.5), (139.5, 246.3), (246.3, 389.2), (389.2, 9999)],
        drop_cols={2})
    rows = [r for r in rows if any(r) and "保全地" not in join_lines(r[0])]
    rows = merge_fragments(rows, lambda r: bool(r[1]))
    pumps = []
    for area_l, size_l, _drop, loc_l in rows:
        if not size_l:
            continue
        pumps.append({
            "area_text": join_lines(area_l),
            "size": join_lines(size_l),
            "location": join_lines(loc_l),
        })

    # ------------------------------------------------------------ 定位
    geo = Geocoder()
    needed_streets, needed_keys = set(), set()
    def collect(district, village, text):
        for street, lane, alley, num, _primary in street_candidates(text, district, village):
            needed_streets.add(street)
            if num:
                needed_keys.add((district, street, lane, alley, num))
            if lane:
                needed_keys.add((district, street, "", "", lane))
        m = re.search(r"(\d+(?:之\d+)?)號", norm(text))
        if m and village:
            needed_keys.add((district, village, m.group(1)))
    for c in conservation:
        collect(c["district"], c["village"], c["shelter_address"])
    for item in flood + hotspots:
        collect(item["district"], "", item["location"])
    for p in pumps:
        d = next((x for x in DISTRICTS if x in p["location"] or x in p["area_text"]), "")
        p["district"] = d
        collect(d, "", p["location"])
    geo.load_addresses(needed_streets, needed_keys)

    def village_of(text):
        t = norm(text).replace("桃園市", " ")
        for d in DISTRICTS:
            t = t.replace(d, " ")
        m = re.search(r"([一-龥]{1,4}里)", t)
        return m.group(1) if m else ""

    for c in conservation:
        center = geo.village_center.get((c["district"], c["village"]))
        c["village_lon"], c["village_lat"] = center if center else (None, None)
        hit = geo.shelter_point(c["district"], c["shelter"])
        if hit:
            (c["lon"], c["lat"]), c["locate_method"] = hit, "shelter"
        else:
            hit, method = geo.locate(c["district"], c["village"], c["shelter_address"])
            (c["lon"], c["lat"]), c["locate_method"] = (hit or (None, None)), method
    for item in flood + hotspots:
        v = village_of(item["location"])
        hit, method = geo.locate(item["district"], v, item["location"])
        (item["lon"], item["lat"]), item["locate_method"] = (hit or (None, None)), method
    for p in pumps:
        v = village_of(p["location"]) or village_of(p["area_text"])
        hit, method = geo.locate(p["district"], v, p["location"])
        (p["lon"], p["lat"]), p["locate_method"] = (hit or (None, None)), method

    # 附錄7 疏散避難圖（PNG 至 data/evac-maps/，不入 repo）+ 附錄11 水位站
    evac_maps = extract_evac_maps(doc)
    water_stations = extract_water_stations(doc)

    out = {
        "source": {
            "title": "桃園市水災危險潛勢地區保全計畫",
            "publisher": "桃園市政府",
            "version": "中華民國115年4月",
            "url": PDF_URL,
            "note": "表2-1/表3-1/附錄2/附錄3/附錄7/附錄11 結構化擷取；里長姓名、聯絡電話、"
                    "抽水機保管人與電話等個人資料已於解析時丟棄，未存入本檔。"
                    "附錄7 疏散避難圖 PNG 存 data/evac-maps/（不入 repo）。",
        },
        "counts": {"conservation": len(conservation), "flood_history": len(flood),
                   "hotspots": len(hotspots), "pumps": len(pumps),
                   "evac_maps": len(evac_maps), "water_stations": len(water_stations)},
        "conservation": conservation,
        "flood_history": flood,
        "hotspots": hotspots,
        "pumps": pumps,
        "evac_maps": evac_maps,
        "water_stations": water_stations,
    }
    out_path = os.path.join(DATA_DIR, "taoyuan_conservation.json")
    with open(out_path, "w", encoding="utf-8") as fh:
        json.dump(out, fh, ensure_ascii=False, indent=1)
    print(f"wrote {out_path}: {out['counts']}")
    for name, items in [("conservation", conservation), ("flood_history", flood),
                        ("hotspots", hotspots), ("pumps", pumps)]:
        methods = defaultdict(int)
        for it in items:
            methods[it["locate_method"]] += 1
        print(name, dict(methods))


if __name__ == "__main__":
    main()
