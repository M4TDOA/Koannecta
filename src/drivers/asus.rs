//! ASUS ROG and TUF mice. The message format was worked out by the libratbag project (MIT).
use super::asus_models::MODELS;
use crate::{hid::Port, model::*};
use serde_json::{json, Value};

const SIDES: [(u8, &str); 10] = [(0xF0, "Left button"), (0xF1, "Right button"), (0xF2, "Wheel click"), (0xE4, "Back"), (0xE5, "Forward"), (0xE6, "DPI button"), (0xE8, "Scroll up"), (0xE9, "Scroll down"), (0xE1, "Back, right side"), (0xE2, "Forward, right side")];
const EFFECTS: [&str; 7] = ["Static", "Breathing", "Color cycle", "Rainbow", "Reactive", "Custom", "Battery level"];
const PLACES: [(&str, &str); 3] = [("logo", "Logo"), ("wheel", "Wheel"), ("base", "Base")];
const RATES: [i64; 4] = [125, 250, 500, 1000];

pub struct Asus { port: Box<dyn Port>, info: Info, model: usize }

pub fn probe(port: Box<dyn Port>, pid: u16) -> Option<Asus> {
    let model = MODELS.iter().position(|m| m.1.contains(&pid))?;
    let mut a = Asus { port, model, info: Info { key: format!("asus:{pid:04x}"), name: MODELS[model].0.into(), brand: "ASUS".into(), kind: "mouse", vid: 0x0B05, pid, wireless: MODELS[model].9, via: "ASUS USB protocol", ..Default::default() } };
    let r = a.ask(&[0x12, 0x00]).ok()?;
    a.info.firmware = format!("{}.{:02}.{:02}", r[15], r[14], r[13]);
    Some(a)
}
impl Asus {
    fn ask(&self, req: &[u8]) -> Res<[u8; 64]> {
        self.port.drain();
        let mut m = [0u8; 65];
        m[1..1 + req.len()].copy_from_slice(req);
        self.port.write(&m)?;
        let mut b = [0u8; 65];
        let n = self.port.read(&mut b, 500)?;
        if n < 2 || (b[0] == 0xFF && b[1] == 0xAA) { return Err("The mouse did not answer. It may be asleep.".into()); }
        let mut o = [0u8; 64]; o.copy_from_slice(&b[..64]); Ok(o)
    }
    fn send(&self, req: &[u8]) -> Res<()> { self.ask(req)?; self.ask(&[0x50, 0x03]).map(|_| ()) }
    fn word(b: &[u8], i: usize) -> i64 { b[4 + i * 2] as i64 | (b[5 + i * 2] as i64) << 8 }
}
impl Driver for Asus {
    fn info(&self) -> &Info { &self.info }
    fn settings(&mut self) -> Vec<Setting> {
        let (_, _, dpis, leds, top, map, double, strix, profiles, _) = MODELS[self.model];
        let mut v = vec![];
        if profiles > 1 { if let Ok(r) = self.ask(&[0x12, 0x00]) {
            v.push(Setting::new("profile", "Profile in the mouse", "Sensor", Kind::Choice { options: (0..profiles).map(|i| opt(i as i64, format!("{}", i + 1))).collect() }, r[if strix { 9 } else { 10 }] as i64));
        } }
        if let Ok(r) = self.ask(&[0x12, 0x04]) {
            for i in 0..dpis {
                let d = (Self::word(&r, i) * 50 + 50) * if double { 2 } else { 1 };
                v.push(Setting::new(format!("dpi{}", i + 1), format!("DPI, stage {}", i + 1), "Sensor", Kind::Range { min: 100, max: top, step: 100, unit: "DPI" }, d));
            }
            v.push(Setting::new("polling", "Polling rate", "Sensor", Kind::Choice { options: RATES.iter().map(|h| opt(*h, format!("{h} Hz"))).collect() }, RATES[Self::word(&r, dpis).clamp(0, 3) as usize]));
            v.push(Setting::new("debounce", "Button response time", "Buttons", Kind::Range { min: 4, max: 32, step: 4, unit: "ms" }, (Self::word(&r, dpis + 1) + 1) * 4).help("Raise this if one click sometimes counts as two."));
            v.push(Setting::new("snap", "Angle snapping", "Sensor", Kind::Toggle, Self::word(&r, dpis + 2) == 1).help("Straightens your movements. Most players keep this off."));
        }
        // Some models number their wheel differently. Remapping stays off there until someone can confirm it.
        if map[3..].first() == Some(&6) { if let Ok(r) = self.ask(&[0x12, 0x05]) {
            let mut now = serde_json::Map::new();
            for i in map { let (code, name) = SIDES[*i as usize]; let (act, kind) = (r[4 + *i as usize * 2], r[5 + *i as usize * 2]);
                if (act, kind) != (code, 1) { now.insert(name.into(), json!(if act == 0xFF { "disabled".into() } else if kind == 0 { format!("key:{act}") } else { format!("mouse:{act}") })); } }
            let mouse = SIDES.iter().take(8).map(|s| opt(format!("mouse:{}", s.0), s.1)).chain([opt("disabled", "Off")]).collect();
            v.push(Setting::new("buttons", "Button actions", "Buttons", Kind::Buttons { buttons: map.iter().map(|i| opt(SIDES[*i as usize].1, SIDES[*i as usize].1)).collect(), actions: vec![("Mouse".into(), mouse), ("Keyboard".into(), keys())] }, Value::Object(now)));
        } }
        if leds > 0 { if let Ok(r) = self.ask(&[0x12, 0x03]) {
            for (i, (id, name)) in PLACES.iter().enumerate().take(leds) {
                let l = &r[4 + i * 5..9 + i * 5];
                v.push(Setting::new(format!("{id}_effect"), format!("{name} effect"), "Lighting", Kind::Choice { options: EFFECTS.iter().enumerate().map(|(n, e)| opt(n as i64, *e)).collect() }, l[0] as i64));
                v.push(Setting::new(format!("{id}_color"), format!("{name} color"), "Lighting", Kind::Color, hex(&l[2..5])));
                v.push(Setting::new(format!("{id}_bright"), format!("{name} brightness"), "Lighting", Kind::Range { min: 0, max: 4, step: 1, unit: "" }, l[1] as i64));
            }
        } }
        v
    }
    fn set(&mut self, id: &str, v: &Value) -> Res<()> {
        let (_, _, dpis, leds, top, map, double, _, profiles, _) = MODELS[self.model];
        let field = |i: usize, n: i64| { let [l, h] = (n as u16).to_le_bytes(); [0x51, 0x31, i as u8, 0, l, h] };
        if let Some(n) = id.strip_prefix("dpi").and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=dpis).contains(n)) {
            let d = within(v, 100, top)?;
            return self.send(&field(n - 1, (if double { d / 2 } else { d } - 50) / 50));
        }
        match id {
            "profile" => { let n = within(v, 0, profiles as i64 - 1)?; self.send(&[0x50, 0x02, n as u8]) }
            "polling" => { let hz = int(v)?; let i = RATES.iter().position(|r| *r == hz).ok_or(format!("This device does not support {hz} Hz."))?; self.send(&field(dpis, i as i64)) }
            "debounce" => self.send(&field(dpis + 1, within(v, 4, 32)? / 4 - 1)),
            "snap" => self.send(&field(dpis + 2, flag(v)? as i64)),
            "buttons" if map[3] == 6 => {
                let want = v.as_object().ok_or("A list of buttons was expected.")?;
                for i in map {
                    let (code, name) = SIDES[*i as usize];
                    let (act, kind) = match want.get(name).and_then(|x| x.as_str()) {
                        None => (code, 1), Some("disabled") => (0xFF, 1),
                        Some(s) => { let (k, n) = s.split_once(':').ok_or("Unknown action.")?; (n.parse::<u8>().map_err(|_| "Unknown action.")?, (k == "mouse") as u8) }
                    };
                    self.ask(&[0x51, 0x21, 0, 0, code, 1, act, kind])?;
                }
                self.ask(&[0x50, 0x03]).map(|_| ())
            }
            _ => {
                let (place, what) = id.split_once('_').ok_or("Unknown setting.")?;
                let i = PLACES.iter().position(|p| p.0 == place).filter(|i| *i < leds).ok_or("This mouse does not have that light.")?;
                let r = self.ask(&[0x12, 0x03])?;
                let mut l: [u8; 5] = r[4 + i * 5..9 + i * 5].try_into().unwrap();
                match what { "effect" => l[0] = within(v, 0, 6)? as u8, "bright" => l[1] = within(v, 0, 4)? as u8, "color" => l[2..].copy_from_slice(&rgb(v)?), _ => return Err("Unknown setting.".into()) }
                self.send(&[0x51, 0x28, i as u8, 0, l[0], l[1], l[2], l[3], l[4]])
            }
        }
    }
}
