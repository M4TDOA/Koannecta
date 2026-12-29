#!/usr/bin/env python3
"""Builds data/steelseries.json and its test vectors from rivalcfg (WTFPL).

Usage: pip download --no-deps --no-binary :all: rivalcfg, unpack it, then
       python3 tools/steelseries.py path/to/rivalcfg-x.y.z
"""
import json, os, sys, types

root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
sys.path.insert(0, sys.argv[1])
sys.modules["hid"] = types.ModuleType("hid")  # only needed to talk to real devices
from rivalcfg import devices, handlers  # noqa: E402

RENAME = {"polling_rate": "polling", "buttons_mapping": "buttons", "sensitivity": "dpi"}
GROUP = lambda k: ("Lighting" if any(w in k for w in ("color", "light", "led", "rainbow", "dim")) else
                   "Buttons" if k in ("buttons_mapping", "btn6_mode") else
                   "Power" if "sleep" in k or "smart" in k else "Sensor")
LABEL = {"sensitivity": "DPI stages", "polling_rate": "Polling rate", "buttons_mapping": "Button actions",
         "sensitivity1": "DPI, stage 1", "sensitivity2": "DPI, stage 2", "sleep_timer": "Sleep after",
         "dim_timer": "Dim lights after", "default_lighting": "Lighting at start-up"}
aslist = lambda v: list(v) if isinstance(v, (list, tuple)) else [v]


def color_template(h, s):
    """Finds where red, green and blue go in the packet, whole or split into two nibbles."""
    run = lambda c: list(h.process_value(s, c))
    base, slots = run((0, 0, 0)), []
    for ch in range(3):
        for part, v in (("l", 0x0F), ("h", 0xF0)):
            c = [0, 0, 0]; c[ch] = v
            for i, (a, b) in enumerate(zip(base, run(tuple(c)))):
                if a != b:
                    slots.append([i, ch, part, b.bit_length() - (4 if part == "l" else 8)])
    # A reactive colour of black is still "on", so the base keeps its header.
    out = {"base": base, "slots": slots}
    c = (0x12, 0xAB, 0xF7); got = base[:]
    for i, ch, part, shift in slots:
        n = (c[ch] & 0x0F) if part == "l" else (c[ch] & 0xF0)
        got[i] |= n << shift if shift >= 0 else n >> -shift
    assert got == run(c), (s, got, run(c))
    return out


def action(name, buttons):
    """Default actions as Koannecta writes them, with keys and media by number."""
    from rivalcfg.handlers.buttons import buttons as b
    n = name.lower()
    if n in ("disable", "disabled"): return "disabled"
    if n in ("scrolldwn", "scrolldn"): return "scrolldown"
    if n in ("dpi", "scrollup", "scrolldown") or n in [x.lower() for x in buttons]: return n
    media, keys = b.build_layout(b.layout_multimedia), b.build_layout(b.layout_qwerty)
    return "media:%d" % media[n] if n in media else "key:%d" % keys[n]


def setting(key, s, vectors):
    kind = s["value_type"]
    h = getattr(handlers, kind) if kind != "none" else None
    o = {"id": RENAME.get(key, key), "label": LABEL.get(key, s["label"].replace("LED ", "").replace("LEDs ", "")), "group": GROUP(key),
         "feature": s["report_type"] == 3, "cmd": list(s["command"]), "suffix": list(s.get("command_suffix", [])),
         "len": s.get("packet_length", 0), "readback": s.get("readback_length", 0) or 0}
    o["label"] = o["label"].replace("colors and effects", "color")
    o["label"] = o["label"][0].upper() + o["label"][1:]
    if key in ("sleep_timer", "dim_timer"): o["unit"] = "min" if key == "sleep_timer" else "s"
    def vec(v, *a):
        vectors.append([o["id"], v, o["cmd"] + list(h.process_value(s, *a)) + o["suffix"]])
    if kind == "none":
        return None  # one-shot actions such as "rainbow effect", covered by light_effect elsewhere
    if kind == "choice":
        o["kind"] = "choice"
        o["options"] = [[k if isinstance(k, int) else str(k), aslist(v)] for k, v in s["choices"].items()]
        if key in ("sensitivity1", "sensitivity2"): o["unit"] = "DPI"
        k = s["choices"].keys(); k = list(k)[-1]; vec(k, k)
    elif kind in ("range", "range_choice"):
        lo, hi, st = s["input_range"]
        o.update(kind="range", min=lo, max=hi, step=st, bytes=s.get("range_length_byte", 1))
        if kind == "range": o["out"] = list(s["output_range"])
        else: o["map"] = sorted([k, v] for k, v in s["output_choices"].items())
        for v in (lo, hi, lo + st * 3): vec(v, v)
    elif kind.startswith("multidpi"):
        lo, hi, st = s["input_range"]
        o.update(kind="stages", min=lo, max=hi, step=st, bytes=s["dpi_length_byte"], first=s["first_preset"],
                 max_count=s["max_preset_count"], flag=s.get("count_mode") == "flag", xy=s.get("xy_mapping", ""))
        if "output_range" in s: o["out"] = list(s["output_range"])
        else: o["map"] = sorted([k, v] for k, v in s["output_choices"].items())
        near = lambda x: min((r for r in range(lo, hi + 1, st)), key=lambda r: abs(r - x))
        for a, sel in ([near(800), near(1600)], 1), ([near(400)], 0), ([lo, hi][: s["max_preset_count"]], 0):
            vec({"stages": a, "active": sel}, a, sel)
    elif kind == "buttons":
        o["kind"] = "buttons"
        o["buttons"] = [[n, b["id"], b["offset"], action(b["default"], s["buttons"])] for n, b in s["buttons"].items()]
        o["special"] = {k: s["button_" + v] for k, v in (("disabled", "disable"), ("dpi", "dpi_switch"), ("scrollup", "scroll_up"), ("scrolldown", "scroll_down"), ("keyboard", "keyboard"), ("media", "multimedia")) if s.get("button_" + v) is not None}
        o["field"] = s["button_field_length"]
        names = [b.lower() for b in s["buttons"]]
        vec({}, "default")
        if o["special"].get("keyboard") is not None and "button4" in names:
            vec({"Button4": "key:4"}, "buttons(button4=a)")
        if o["special"].get("media") is not None and "button5" in names:
            vec({"Button5": "media:233"}, "buttons(button5=volumeup)")
    else:  # rgbcolor, reactive_rgbcolor, rgbgradient, rgbgradientv2
        o["kind"] = "color"
        o.update(color_template(h, s))
        for c in ((255, 0, 0), (18, 171, 247)): vec("#%02x%02x%02x" % c, c)
    d = s.get("default")
    if kind == "buttons": d = {}
    elif kind.startswith("multidpi"): d = {"stages": [int(x.split(":")[0]) for x in str(d).replace(" ", "").split(",")], "active": 0}
    elif o["kind"] == "color":
        from rivalcfg.color_helpers import is_color, parse_color_string
        d = "#%02x%02x%02x" % tuple(parse_color_string(d)) if is_color(str(d)) else ("#000000" if "reactive" in kind else "#00aaff")
    o["default"] = d
    return o


out, vecs, seen = [], [], {}
for (vid, pid), p in sorted(devices.PROFILES.items()):
    settings, vectors = [], []
    for k, s in p["settings"].items():
        r = setting(k, s, vectors)
        if r: settings.append(r)
    d = {"settings": settings}
    if p.get("save_command"):
        c = p["save_command"]
        d["save"] = {"cmd": list(c["command"]), "feature": c["report_type"] == 3, "len": c.get("packet_length", 0), "readback": c.get("readback_length", 0) or 0}
    b = p.get("battery_level")
    if b:
        # Two reply layouts exist: a percentage in byte 0, or steps of 5% plus a charging bit in byte 1.
        probe = b["level"]([50, 0x8B, 1])
        d["battery"] = {"cmd": list(b["command"]), "feature": b["report_type"] == 3, "steps": probe != 50}
        assert probe == 50
        d["battery"]["steps"] = b["level"]([1, 0x8B, 1]) == 50
    key = json.dumps(d, sort_keys=True)
    if key not in seen:
        seen[key] = len(seen); out.append({**d, "models": []}); vecs.append(vectors)
    name = p["name"].replace("SteelSeries ", "")
    wl = "wireless mode" in name or "2.4 GHz mode" in name
    out[seen[key]]["models"].append({"pid": pid, "name": name.split(" (")[0] if "mode)" in name else name, "interface": p["endpoint"], "wireless": wl})

json.dump(out, open(os.path.join(root, "data/steelseries.json"), "w"), separators=(",", ":"))
json.dump(vecs, open(os.path.join(root, "data/steelseries.test.json"), "w"), separators=(",", ":"))
print(len(out), "profiles,", sum(len(o["models"]) for o in out), "models,", sum(map(len, vecs)), "vectors")
