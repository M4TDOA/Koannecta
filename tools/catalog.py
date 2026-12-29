#!/usr/bin/env python3
"""Builds data/catalog.json, the list of known devices, from:
  data/models.txt          models added by hand
  usb.ids (BSD-3-Clause)   names of older USB devices
  libratbag (MIT)          Logitech product numbers
  data/steelseries.json and src/drivers/asus_models.rs
Usage: python3 tools/catalog.py path/to/usb.ids path/to/libratbag
"""
import glob, json, os, re, sys
root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
VENDORS = {"046d": "Logitech", "1532": "Razer", "1038": "SteelSeries", "1b1c": "Corsair", "0b05": "ASUS", "0951": "HyperX", "03f0": "HP", "1e7d": "Roccat", "10f5": "Turtle Beach", "2516": "Cooler Master",
           "1e71": "NZXT", "046a": "Cherry", "045e": "Microsoft", "054c": "Sony", "057e": "Nintendo", "28de": "Valve", "2dc8": "8BitDo", "0fd9": "Elgato", "0b0e": "Jabra", "047f": "Poly", "047d": "Kensington",
           "413c": "Dell", "17ef": "Lenovo", "04f2": "Chicony", "056a": "Wacom", "28bd": "XP-Pen", "05ac": "Apple", "0738": "Mad Catz", "044f": "Thrustmaster", "256f": "3Dconnexion", "0e6f": "PDP", "24f0": "Das Keyboard", "1462": "MSI", "1044": "Gigabyte"}
KINDS = [("receiver", r"receiver|dongle|unifying"), ("keypad", r"keypad|numpad|tartarus|orbweaver|nostromo"), ("webcam", r"webcam|lifecam|quickcam|\bc\d{3}e?\b.*cam|facecam|kiyo|\bbrio\b"), ("headset", r"headset|headphone|kraken|arctis|blackwire|evolve|cloud (ii|alpha|flight|core)|\bvoid\b|tiamat|manowar|thresher"),
         ("microphone", r"microphone|quadcast|seiren|yeti"), ("presenter", r"presenter|presentation"), ("tablet", r"intuos|bamboo|cintiq|graphire|pen tablet|deco|\bptz-|\bctl-|\bcth-|\bmte-|\bdt[ku]|graphics tablet"),
         ("keyboard", r"keyboard"), ("mouse", r"\bmouse\b|\bmice\b|trackball|mouseman"),
         ("controller", r"gamepad|joystick|controller|joy-?con|dualshock|dualsense|wheel|driving force|rumblepad|wingman|hotas|sidewinder(?! x)|xbox|flight"),
         ("keyboard", r"keyboard|blackwidow|huntsman|ornata|deathstalker|cynosa|\bk\d{2,3}\b|apex|ryos|vulcan|isku|\bsuora|anansi|arctosa|lycosa"), ("mouse", r"mouse|mice|trackball|trackman|touchpad|trackpad|deathadder|mamba|naga|viper|basilisk|imperator|lancehead|abyssus|diamondback|orochi|ouroboros|taipan|atheris|rival|sensei|kone|\bkova|\blua\b|savu|pulsefire|gladius|strix impact|\bm\d{2,3}\b|\bg[3579]\d{2}\b|copperhead|krait|boomslang|cobra"),
         ("dock", r"\bdock"), ("speaker", r"speaker|\bspeak \d")]
SKIP = re.compile(r"host controller|memory unit|hd-dvd|storage controller|bootloader|printer|laserjet|officejet|deskjet|psc|scanjet|photosmart|storage|card reader|laptop|notebook|integrated|phone$|camcorder|walkman|network|wlan|wireless lan|\bdfu\b|hub$|iphone|ipad|ipod|bluetooth (adapter|module|device)|gps|modem|\bups\b|flash|datatraveler|firmware", re.I)
kind = lambda n: next((k for k, r in KINDS if re.search(r, n, re.I)), None)
norm = lambda n: re.sub(r"[^a-z0-9+]", "", re.sub(r"\b(gaming|wireless|optical|mouse|keyboard|headset|usb|logitech|razer|corsair|steelseries|lightspeed|lightsync|rgb)\b", "", n.lower())) or n.lower()
out = {}
def add(brand, k, level, name, i=None, exact=False):
    """Same model under several names or numbers becomes one entry."""
    b = out.setdefault(brand, {}); key = (k, name.lower() if exact else norm(name))
    if key not in b: key = next((x for x in b if x[0] == k and norm(b[x]["name"]) == norm(name) and not exact), key)
    e = b.setdefault(key, {"name": name, "kind": k, "level": level, "ids": []})
    if "SHLR".index(level) < "SHLR".index(e["level"]): e["level"] = level
    if i is not None and i not in e["ids"]: e["ids"].append(i)

for l in open(os.path.join(root, "data/models.txt")):
    if l.strip() and l[0] != "#":
        b, k, lv, names = l.strip().split("|")
        for n in names.split(";"): add(b, k, lv, n.strip(), exact=True)
for p in json.load(open(os.path.join(root, "data/steelseries.json"))):
    for m in p["models"]: add("SteelSeries", "mouse", "S", m["name"], 0x1038 << 16 | m["pid"])
for n, ids in re.findall(r'\("([^"]+)", &\[([^\]]+)\]', open(os.path.join(root, "src/drivers/asus_models.rs")).read()):
    for i in ids.split(","): add("ASUS", "mouse", "S", n, 0x0B05 << 16 | int(i, 16))
for f in glob.glob(os.path.join(sys.argv[2], "data/devices/logitech-*.device")):
    t = open(f).read(); n = re.search(r"^Name=(.*)$", t, re.M)[1].replace("Logitech ", "")
    k = "keyboard" if re.search(r"g(513|815|910|915)", f) else "headset" if re.search(r"g(635|733|935)", f) else "mouse"
    for v, p in re.findall(r"(?:usb|bluetooth):([0-9a-f]{4}):([0-9a-f]{4})", t): add("Logitech", k, "S" if "Driver=hidpp20" in t and k != "headset" else "H" if k == "headset" else "R", n, int(v, 16) << 16 | int(p, 16))
brand = None
for l in open(sys.argv[1], encoding="utf-8", errors="replace"):
    if m := re.match(r"([0-9a-f]{4})  ", l): vid = m[1]; brand = VENDORS.get(vid)
    elif brand and (m := re.match(r"\t([0-9a-f]{4})  (.+)", l)):
        n = re.sub(r"\s*\[(.*?)\]", r" (\1)", m[2]).strip(); k = kind(n)
        if vid == "0951" and "hyperx" not in n.lower(): continue
        n = re.sub(r"^(Logitech|Razer|Corsair|SteelSeries|HyperX|Kingston|Plantronics|Jabra|Dell|Lenovo|Microsoft|Kensington|ROG(?= ROG))\s+", "", n)
        if not k or SKIP.search(n) or len(n) < 3: continue
        # Razer has used the same messages since about 2012. Older models are only recognized.
        lv = "S" if brand == "Razer" and k in ("mouse", "keyboard", "keypad") and int(m[1], 16) >= 0x24 and int(m[1], 16) not in range(0x100, 0x200) else "R"
        add(brand, k, lv, n, int(vid, 16) << 16 | int(m[1], 16))
res = {b: sorted(([e["kind"], e["level"], e["name"], e["ids"]] for e in v.values()), key=lambda e: ("SHLR".index(e[1]), e[0], e[2].lower())) for b, v in sorted(out.items(), key=lambda x: x[0].lower())}
json.dump(res, open(os.path.join(root, "data/catalog.json"), "w"), separators=(",", ":"), ensure_ascii=False)
print(len(res), "brands,", sum(map(len, res.values())), "devices,", sum(len(e[3]) for v in res.values() for e in v), "product numbers")
