//! SteelSeries mice, from the rivalcfg project's model table (data/steelseries.json).
//! These mice cannot report their settings, so the last values sent are shown instead.
use crate::{hid::Port, model::*};
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Deserialize)]
pub struct Profile { pub models: Vec<Model>, pub settings: Vec<Spec>, save: Option<Command>, battery: Option<Power> }
#[derive(Deserialize)]
pub struct Model { pub pid: u16, pub name: String, pub interface: i32, pub wireless: bool }
#[derive(Deserialize)]
struct Command { cmd: Vec<u8>, feature: bool, len: usize, readback: usize }
#[derive(Deserialize)]
struct Power { cmd: Vec<u8>, feature: bool, steps: bool }
#[derive(Deserialize)]
pub struct Spec {
    pub id: String, label: String, group: String, feature: bool, cmd: Vec<u8>, suffix: Vec<u8>, len: usize, readback: usize, kind: String, #[serde(default)] pub default: Value,
    #[serde(default)] unit: String, #[serde(default)] options: Vec<(Value, Vec<u8>)>, #[serde(default)] min: i64, #[serde(default)] max: i64, #[serde(default)] step: i64, #[serde(default)] bytes: usize,
    #[serde(default)] out: Vec<i64>, #[serde(default)] map: Vec<(i64, i64)>, #[serde(default)] first: u8, #[serde(default)] max_count: usize, #[serde(default)] flag: bool, #[serde(default)] xy: String,
    #[serde(default)] buttons: Vec<(String, u8, usize, String)>, #[serde(default)] special: BTreeMap<String, u8>, #[serde(default)] field: usize,
    #[serde(default)] base: Vec<u8>, #[serde(default)] slots: Vec<(usize, usize, String, i32)>,
}
pub fn table() -> &'static [Profile] {
    static T: OnceLock<Vec<Profile>> = OnceLock::new();
    T.get_or_init(|| serde_json::from_str(include_str!("../../data/steelseries.json")).expect("model table"))
}
pub fn model(pid: u16) -> Option<(&'static Profile, &'static Model)> { table().iter().find_map(|p| p.models.iter().find(|m| m.pid == pid).map(|m| (p, m))) }

impl Spec {
    /// The device's own number for a DPI or time value, low byte first.
    fn number(&self, n: i64) -> Vec<u8> {
        let raw = if !self.map.is_empty() { self.map.iter().min_by_key(|m| (m.0 - n).abs()).unwrap().1 } else { self.out[0] + (n.clamp(self.min, self.max) - self.min + self.step / 2) / self.step * self.out[2] };
        raw.to_le_bytes()[..self.bytes].to_vec()
    }
    /// The whole command for a value.
    pub fn encode(&self, v: &Value) -> Res<Vec<u8>> {
        let mut m = self.cmd.clone();
        match self.kind.as_str() {
            "choice" => m.extend(&self.options.iter().find(|o| o.0 == *v).ok_or("This device does not offer that option.")?.1),
            "range" => m.extend(self.number(within(v, self.min, self.max)?)),
            "stages" => {
                let (s, a) = stages(v, self.min, self.max, self.max_count)?;
                m.push(if self.flag { 0xFFu8 >> (8 - s.len()) } else { s.len() as u8 });
                m.push(a as u8 + self.first);
                let n: Vec<_> = s.iter().map(|d| self.number(*d)).collect();
                match self.xy.as_str() {
                    "xyxy" => for d in &n { m.extend(d); m.extend(d); },
                    "xxyy" => for _ in 0..2 { for i in 0..self.max_count { match n.get(i) { Some(d) => m.extend(d), None => m.extend(vec![0; self.bytes]) } } },
                    _ => for d in &n { m.extend(d) },
                }
            }
            "color" => {
                let (c, mut b) = (rgb(v)?, self.base.clone());
                for (i, ch, part, by) in &self.slots { let n = c[*ch] & if part == "l" { 0x0F } else { 0xF0 }; b[*i] |= if *by >= 0 { n << by } else { n >> -by }; }
                m.extend(b);
            }
            _ => {
                let want = v.as_object().ok_or("A list of buttons was expected.")?;
                let mut p = vec![0u8; self.buttons.len() * self.field];
                for (name, _, at, default) in &self.buttons {
                    let act = want.get(name).and_then(|x| x.as_str()).unwrap_or(default);
                    let low = act.to_lowercase();
                    let special = |k: &str| self.special.get(k).copied().ok_or(format!("This mouse cannot do that with {name}."));
                    if let Some(b) = self.buttons.iter().find(|b| b.0.to_lowercase() == low) { p[*at] = b.1; }
                    else if let Some((k, n)) = low.split_once(':') { p[*at] = special(if k == "key" { "keyboard" } else { "media" })?; p[*at + 1] = n.parse().map_err(|_| "Unknown action.")?; }
                    else { p[*at] = special(&low)?; }
                }
                m.extend(p);
            }
        }
        m.extend(&self.suffix);
        Ok(m)
    }
    fn show(&self, value: Value) -> Setting {
        let words = |s: &str| { let s = s.replace('-', " "); let mut c = s.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() };
        let kind = match self.kind.as_str() {
            "choice" => Kind::Choice { options: self.options.iter().map(|o| opt(o.0.clone(), match &o.0 { Value::String(s) => words(s), n if self.id == "polling" => format!("{n} Hz"), n if self.unit == "DPI" => format!("{n} DPI"), n => n.to_string() })).collect() },
            "range" => Kind::Range { min: self.min, max: self.max, step: self.step, unit: if self.id.starts_with("sensitivity") { "DPI" } else if self.unit == "min" { "min" } else if self.unit == "s" { "s" } else { "" } },
            "stages" => Kind::Stages { min: self.min, max: self.max, step: self.step, max_count: self.max_count },
            "color" => Kind::Color,
            _ => {
                let nice = |b: &str| match b { "Button1" => "Left button".into(), "Button2" => "Right button".into(), "Button3" => "Wheel click".into(), "ScrollUp" => "Scroll up".into(), "ScrollDown" => "Scroll down".into(), b => b.replace("Button", "Button ") };
                let buttons: Vec<Opt> = self.buttons.iter().map(|b| opt(b.0.clone(), nice(&b.0))).collect();
                let mut mouse: Vec<Opt> = self.buttons.iter().filter(|b| b.0.starts_with("Button")).map(|b| opt(b.0.to_lowercase(), nice(&b.0))).collect();
                for (k, l) in [("dpi", "Next DPI stage"), ("scrollup", "Scroll up"), ("scrolldown", "Scroll down"), ("disabled", "Off")] { if self.special.contains_key(k) { mouse.push(opt(k, l)); } }
                let mut actions = vec![("Mouse".to_string(), mouse)];
                if self.special.contains_key("media") { actions.push(("Media".into(), [(0xCD, "Play or pause"), (0xB5, "Next track"), (0xB6, "Previous track"), (0xE2, "Mute"), (0xE9, "Volume up"), (0xEA, "Volume down")].map(|(c, n)| opt(format!("media:{c}"), n)).to_vec())); }
                if self.special.contains_key("keyboard") { actions.push(("Keyboard".into(), keys())); }
                Kind::Buttons { buttons, actions }
            }
        };
        let group = match self.group.as_str() { "Lighting" => "Lighting", "Buttons" => "Buttons", "Power" => "Power", _ => "Sensor" };
        let mut s = Setting::new(self.id.clone(), self.label.clone(), group, kind, value);
        s.readable = false;
        s
    }
}

pub struct SteelSeries { port: Box<dyn Port>, info: Info, profile: &'static Profile, sent: BTreeMap<String, Value> }
pub fn open(port: Box<dyn Port>, pid: u16) -> Option<SteelSeries> {
    let (profile, m) = model(pid)?;
    let mut d = SteelSeries { port, profile, sent: BTreeMap::new(), info: Info { key: format!("steelseries:{}", m.name.to_lowercase().replace(' ', "-")), name: m.name.clone(), brand: "SteelSeries".into(), kind: "mouse", vid: 0x1038, pid, wireless: m.wireless, via: "SteelSeries USB protocol", ..Default::default() } };
    d.info.battery = d.battery();
    Some(d)
}
impl SteelSeries {
    fn remember(&mut self, id: &str, v: Value) { if self.profile.settings.iter().any(|s| s.id == id) { self.sent.insert(id.into(), v); } }
    fn send(&self, data: &[u8], feature: bool, len: usize, readback: usize) -> Res<()> {
        let mut m = vec![0u8]; m.extend(data);
        if len + 1 > m.len() { m.resize(len + 1, 0); }
        if feature { self.port.set_feature(&m)? } else { self.port.write(&m)? }
        // Sending too fast can hang older models.
        std::thread::sleep(std::time::Duration::from_millis(50));
        if readback > 0 { let _ = self.port.read(&mut vec![0; readback.max(64) + 1], 200); }
        Ok(())
    }
}
impl Driver for SteelSeries {
    fn info(&self) -> &Info { &self.info }
    fn battery(&mut self) -> Option<Battery> {
        let b = self.profile.battery.as_ref()?;
        self.port.drain();
        self.send(&b.cmd, b.feature, 0, 0).ok()?;
        let mut r = [0u8; 65];
        if self.port.read(&mut r, 300).ok()? < 2 { return None; }
        let (level, charging) = if b.steps { (((r[1] & 0x7F) as i64 - 1) * 5, r[1] & 0x80 != 0) } else { (r[0] as i64, r[2] != 0) };
        (0..=100).contains(&level).then_some(Battery { level, charging })
    }
    fn settings(&mut self) -> Vec<Setting> { self.profile.settings.iter().map(|s| s.show(self.sent.get(&s.id).unwrap_or(&s.default).clone())).collect() }
    fn set(&mut self, id: &str, v: &Value) -> Res<()> {
        if let Some(id) = id.strip_prefix("sent:") { self.remember(id, v.clone()); return Ok(()); }
        let s = self.profile.settings.iter().find(|s| s.id == id).ok_or("Unknown setting.")?;
        self.send(&s.encode(v)?, s.feature, s.len, s.readback)?;
        if let Some(c) = &self.profile.save { self.send(&c.cmd, c.feature, c.len, c.readback)?; }
        self.sent.insert(id.into(), v.clone());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    /// Every packet must be byte for byte what rivalcfg sends for the same value.
    #[test]
    fn matches_rivalcfg() {
        let want: Vec<Vec<(String, Value, Vec<u8>)>> = serde_json::from_str(include_str!("../../data/steelseries.test.json")).unwrap();
        let mut n = 0;
        for (p, vs) in table().iter().zip(&want) { for (id, v, bytes) in vs {
            let s = p.settings.iter().find(|s| s.id == *id).unwrap();
            assert_eq!(s.encode(v).as_ref(), Ok(bytes), "{} {id} {v}", p.models[0].name); n += 1;
        } }
        assert!(n > 400);
        for p in table() { for s in &p.settings { assert!(s.encode(&s.default).is_ok(), "{} {} default {}", p.models[0].name, s.id, s.default); } }
    }
    #[test]
    fn refuses_values_outside_the_model() {
        let (p, _) = model(0x1824).unwrap();
        let s = |id: &str| p.settings.iter().find(|s| s.id == id).unwrap();
        assert!(s("polling").encode(&json!(8000)).is_err());
        assert!(s("dpi").encode(&json!({"stages":[99999],"active":0})).is_err());
        assert!(s("buttons").encode(&json!({"Button4":"launch"})).is_err());
    }
}
