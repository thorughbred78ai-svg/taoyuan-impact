#!/usr/bin/env python3
"""Build data/taoyuan_resources.geojson from open data sources (run on Omarchy).
Categories: fire / police / hospital / welfare / gate
Sources (all 政府資料開放授權條款-第1版):
- fire: 桃園資料開放平台「桃園市防災教育館暨消防分隊駐地位置圖」(2022-09-15)
        + 「桃園市消防局消防分隊通訊錄」電話 join
- police: 內政部警政署「各警察(分)局分駐(派出)所地址電話經緯度資料」(115-12-24, TWD97)
- hospital: 桃園資料開放平台「桃園市糖尿病共同照護網醫療院所名單」(2026-09-18)
        篩醫學中心/區域醫院/地區醫院/衛生所，以桃園門牌點位地址比對定位
- welfare: data.gov.tw 165355 衛福部「社會福利機構」(含經緯度, 2026-03-10)
- gate: 桃園資料開放平台「桃園市政府水務局管理水門資訊」(2025-05-29)
"""
import csv, json, math, re, subprocess, sys, zipfile
import xml.etree.ElementTree as ET

TMP = "/tmp/resources_build"
subprocess.run(["mkdir", "-p", TMP], check=True)

def fetch(url, name, insecure=False):
    cmd = ["curl", "-sL", "--max-time", "90", "-A", "Mozilla/5.0"]
    if insecure:
        cmd.append("-k")  # mohw cert chain incomplete; public open data
    cmd += [url, "-o", f"{TMP}/{name}"]
    subprocess.run(cmd, check=True)
    print("fetched", name)

def twd97_to_wgs84(x, y):
    a = 6378137.0; f = 1.0/298.257222101; k0 = 0.9999
    lon0 = math.radians(121.0); e2 = f*(2.0-f)
    m = y / k0
    mu = m / (a * (1.0 - e2/4.0 - 3.0*e2**2/64.0 - 5.0*e2**3/256.0))
    e1 = (1.0 - math.sqrt(1-e2)) / (1.0 + math.sqrt(1-e2))
    fp = (mu + (3.0*e1/2.0 - 27.0*e1**3/32.0) * math.sin(2*mu)
          + (21.0*e1**2/16.0 - 55.0*e1**4/32.0) * math.sin(4*mu)
          + (151.0*e1**3/96.0) * math.sin(6*mu)
          + (1097.0*e1**4/512.0) * math.sin(8*mu))
    ep2 = e2/(1.0-e2); sf, cf, tf = math.sin(fp), math.cos(fp), math.tan(fp)
    c1 = ep2 * cf**2; t1 = tf**2
    n1 = a / math.sqrt(1.0 - e2*sf**2)
    r1 = a*(1.0-e2) / (1.0 - e2*sf**2)**1.5
    d = (x - 250000.0) / (n1 * k0)
    lat = fp - (n1*tf/r1) * (d**2/2.0
        - (5.0 + 3.0*t1 + 10.0*c1 - 4.0*c1**2 - 9.0*ep2) * d**4/24.0
        + (61.0 + 90.0*t1 + 298.0*c1 + 45.0*t1**2 - 252.0*ep2 - 3.0*c1**2) * d**6/720.0)
    lon = lon0 + (d - (1.0 + 2.0*t1 + c1) * d**3/6.0
        + (5.0 - 2.0*c1 + 28.0*t1 - 8.0*c1**2 + 8.0*ep2 + 24.0*t1**2) * d**5/120.0) / cf
    return round(math.degrees(lon), 6), round(math.degrees(lat), 6)

def feat(cat, name, address, phone, lon, lat, extra=""):
    return {"type": "Feature",
            "properties": {"category": cat, "name": name, "address": address,
                           "phone": phone or "", "extra": extra or ""},
            "geometry": {"type": "Point", "coordinates": [lon, lat]}}

features = []
stats = {}

# ---- fire ----
fetch("https://opendata.tycg.gov.tw/api/dataset/587d36d7-b42a-4ab6-a95f-f14cad17cbef/resource/26ab571a-688f-4d6d-a770-b64ca7c4b889/download", "fire.csv")
fetch("https://opendata.tycg.gov.tw/api/dataset/11f82b77-3737-459d-8ca1-84ae5519dbf4/resource/fe7b93bd-8592-408c-a05d-87a17b289be5/download", "firephone.csv")
phones = {}
try:
    for r in csv.DictReader(open(f"{TMP}/firephone.csv", encoding="utf-8-sig", errors="replace")):
        name = (r.get("單位名稱") or "").strip()
        if name:
            phones[name] = (r.get("電話") or "").strip()
except Exception as e:
    print("firephone parse fail", e)
n = 0
for r in csv.DictReader(open(f"{TMP}/fire.csv", encoding="utf-8-sig")):
    try:
        lon, lat = float(r["Longitude"]), float(r["Latitude"])
    except Exception:
        continue
    name = r["單位名稱"].strip()
    phone = phones.get(name, "") or phones.get(name.replace("桃園市政府消防局", ""), "")
    features.append(feat("fire", name, r["地址"].strip(), phone, lon, lat))
    n += 1
stats["fire"] = n

# ---- police (ODS, TWD97 POINT_X/Y) ----
fetch("https://www.npa.gov.tw/ch/app/data/doc?module=liaison&detailNo=1362326648816406528&type=s", "police.ods")
z = zipfile.ZipFile(f"{TMP}/police.ods")
root = ET.fromstring(z.read("content.xml"))
NS = "{urn:oasis:names:tc:opendocument:xmlns:table:1.0}"
TP = "{urn:oasis:names:tc:opendocument:xmlns:text:1.0}p"
n = 0
for tr in root.iter(NS + "table-row"):
    cells = []
    for tc in tr.findall(NS + "table-cell"):
        rep = int(tc.get(NS + "number-columns-repeated", "1"))
        txt = "".join(t.text or "" for t in tc.iter(TP))
        cells.extend([txt] * min(rep, 12))
    if len(cells) < 9 or cells[0] != "桃園市":
        continue
    try:
        x, y = float(cells[7]), float(cells[8])
    except Exception:
        continue
    lon, lat = twd97_to_wgs84(x, y)
    features.append(feat("police", cells[1].strip(), cells[5].strip(),
                         cells[6].strip(), lon, lat, cells[2].strip()))
    n += 1
stats["police"] = n

# ---- hospital (address match against Taoyuan address points) ----
fetch("https://opendata.tycg.gov.tw/api/dataset/cdc8ad4f-fd4d-43bc-a8b0-24d166cf87a8/resource/971362b1-387e-4e09-a4ef-609a7422b263/download", "hospital.csv")
DISTRICT_CODE = {"桃園區":"6800100","中壢區":"6800200","大溪區":"6800300","楊梅區":"6800400",
                 "蘆竹區":"6800500","大園區":"6800600","龜山區":"6800700","八德區":"6800800",
                 "龍潭區":"6800900","平鎮區":"6801000","新屋區":"6801100","觀音區":"6801200",
                 "復興區":"6801300"}
FW = str.maketrans("０１２３４５６７８９", "0123456789")
def norm_num(s):
    s = re.sub(r"號.*$", "", (s or "").translate(FW))
    return s.replace("巷", "").replace("弄", "").strip()
# address index: (district_code, road, lane, alley, number) -> (x, y)
addr_index = {}
with open("/home/thoroughbred78/projects/taoyuan-impact/data/taoyuan_address_11511.csv", encoding="utf-8") as fh:
    rd = csv.reader(fh); next(rd)
    for row in rd:
        if len(row) < 11:
            continue
        key = (row[1], row[4], norm_num(row[6]), norm_num(row[7]), norm_num(row[8]))
        try:
            addr_index.setdefault(key, (float(row[9]), float(row[10])))
        except Exception:
            pass
print("address index", len(addr_index))
ADDR_RE = re.compile(r"^(?:桃園市)?(.{2}區)(.+?[路街大道])([一二三四五六七八九十]+段)?(?:(\d+)巷)?(?:(\d+)弄)?(\d+(?:之\d+)?)號")
CN = {"一":"1","二":"2","三":"3","四":"4","五":"5","六":"6","七":"7","八":"8","九":"9","十":"10"}
def parse_addr(addr):
    addr = addr.translate(FW).split("、")[0].split("；")[0].split(";")[0].strip()
    addr = re.sub(r"^(桃園市.{2}區)[^路街大道]{1,4}[里村](\d+鄰)?", r"\1", addr)
    m = ADDR_RE.match(addr)
    if not m:
        return None
    dist, road, seg, lane, alley, num = m.groups()
    if seg:
        road = road + "".join(CN.get(c, c) for c in seg[:-1]) + "段"
    return (DISTRICT_CODE.get(dist, ""), road, lane or "", alley or "", num)
# address CSV road field may keep Chinese section e.g. 三民路三段 -> also try variant
def lookup(key):
    if key in addr_index:
        return addr_index[key]
    dist, road, lane, alley, num = key
    m = re.match(r"^(.*?)(\d+)段$", road)
    if m:
        inv = {v: k for k, v in CN.items()}
        alt = (dist, m.group(1) + inv.get(m.group(2), m.group(2)) + "段", lane, alley, num)
        if alt in addr_index:
            return addr_index[alt]
    return None
n = matched = total = 0
unmatched = []
for r in csv.DictReader(open(f"{TMP}/hospital.csv", encoding="big5", errors="replace")):
    if r["特約類別"] not in ("醫學中心", "區域醫院", "地區醫院", "衛生所"):
        continue
    total += 1
    key = parse_addr(r["住址"])
    hit = lookup(key) if key else None
    if not hit:
        unmatched.append((r["醫療院所名稱"], r["住址"]))
        continue
    matched += 1
    lon, lat = twd97_to_wgs84(hit[0], hit[1])
    features.append(feat("hospital", r["醫療院所名稱"].strip(), r["住址"].strip(),
                         r["電話"].strip(), lon, lat, r["特約類別"]))
    n += 1
stats["hospital"] = n
print(f"hospital matched {matched}/{total}; unmatched: {unmatched}")

# ---- welfare ----
fetch("https://www.opendata.mohw.gov.tw/dataset/opendata/cc/165355/%E7%A4%BE%E6%9C%83%E7%A6%8F%E5%88%A9%E6%A9%9F%E6%A7%8B%E4%BB%A3%E7%A2%BC.csv",
      "welfare.csv", insecure=True)
seen = set(); n = 0
for r in csv.DictReader(open(f"{TMP}/welfare.csv", encoding="utf-8-sig")):
    addr = (r.get("地址") or "").strip()
    if not addr.startswith("桃園市"):
        continue
    try:
        lon, lat = float(r["經度"]), float(r["緯度"])
    except Exception:
        continue
    if not (120.8 < lon < 121.6 and 24.6 < lat < 25.2):
        continue
    name = (r.get("機構名稱") or "").strip()
    dedupe = (name, addr, round(lon, 5), round(lat, 5))
    if dedupe in seen:
        continue
    seen.add(dedupe)
    features.append(feat("welfare", name, addr, "", lon, lat,
                         f"主類別 {r.get('主類別','')}／次類別 {r.get('次類別','')}"))
    n += 1
stats["welfare"] = n

# ---- gate (water gates) ----
fetch("https://opendata.tycg.gov.tw/api/dataset/1232b08a-121f-4505-ab39-14f40b12aa19/resource/8fe03219-d637-47d2-a771-0ce8635e55fa/download", "gate.csv")
n = 0
for r in csv.DictReader(open(f"{TMP}/gate.csv", encoding="big5", errors="replace")):
    vals = list(r.values())
    # 項次,本局水門名稱,水門型式,緯度,經度,位置
    try:
        lat, lon = float(vals[3]), float(vals[4])
    except Exception:
        continue
    features.append(feat("gate", vals[1].strip(), vals[5].strip(), "", lon, lat,
                         f"水門型式：{vals[2].strip()}"))
    n += 1
stats["gate"] = n

out = {"type": "FeatureCollection", "features": features}
path = "/home/thoroughbred78/projects/taoyuan-impact/data/taoyuan_resources.geojson"
with open(path, "w", encoding="utf-8") as fh:
    json.dump(out, fh, ensure_ascii=False, separators=(",", ":"))
import os
print(stats, "total", len(features), "bytes", os.path.getsize(path))
