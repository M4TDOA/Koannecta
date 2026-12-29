//! Keyboards with QMK firmware and VIA support: Keychron, GMMK Pro and many others.
use crate::{hid::Port, model::*};
use serde_json::Value;

pub struct Via { port: Box<dyn Port>, info: Info, lights: Vec<Light> }
#[derive(Clone, Copy)]
struct Light { id: &'static str, name: &'static str, /// Channel, or 0 on the older protocol.
    channel: u8, bright: u8, effect: u8, speed: u8, color: u8, effects: i64 }
const NEW: [Light; 4] = [
    Light { id: "matrix", name: "Key lighting", channel: 3, bright: 1, effect: 2, speed: 3, color: 4, effects: 45 },
    Light { id: "glow", name: "Underglow", channel: 2, bright: 1, effect: 2, speed: 3, color: 4, effects: 42 },
    Light { id: "back", name: "Backlight", channel: 1, bright: 1, effect: 2, speed: 0, color: 0, effects: 1 },
    Light { id: "led", name: "Key lighting", channel: 5, bright: 1, effect: 2, speed: 3, color: 0, effects: 24 },
];
const OLD: [Light; 2] = [
    Light { id: "back", name: "Backlight", channel: 0, bright: 0x09, effect: 0x0A, speed: 0, color: 0, effects: 1 },
    Light { id: "glow", name: "Lighting", channel: 0, bright: 0x80, effect: 0x81, speed: 0x82, color: 0x83, effects: 42 },
];

pub fn probe(port: Box<dyn Port>, vid: u16, pid: u16, maker: &str, product: &str) -> Option<Via> {
    let mut k = Via { port, lights: vec![], info: Info { key: format!("via:{vid:04x}:{pid:04x}"), name: product.into(), brand: maker.into(), kind: "keyboard", vid, pid, via: "VIA", ..Default::default() } };
    let r = k.ask(&[1]).ok()?;
    let version = (r[1] as u16) << 8 | r[2] as u16;
    if !(7..1000).contains(&version) { return None; }
    k.info.firmware = format!("VIA {version}");
    let set: &[Light] = if version >= 11 { &NEW } else { &OLD };
    k.lights = set.iter().copied().filter(|l| k.get(l, l.bright).is_ok()).collect();
    Some(k)
}
fn to_hs(c: [u8; 3]) -> (u8, u8) {
    let [r, g, b] = c.map(|x| x as f64 / 255.);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b)); let d = hi - lo;
    if d == 0. { return (0, 0); }
    let h = if hi == r { ((g - b) / d).rem_euclid(6.) } else if hi == g { (b - r) / d + 2. } else { (r - g) / d + 4. };
    (((h / 6. * 256.).round() as u32 % 256) as u8, (d / hi * 255.).round() as u8)
}
fn from_hs(h: u8, s: u8) -> [u8; 3] {
    let (h, s) = (h as f64 / 256. * 6., s as f64 / 255.);
    [5., 3., 1.].map(|n: f64| { let k = (n + h).rem_euclid(6.); ((1. - s * k.min(4. - k).clamp(0., 1.)) * 255.).round() as u8 })
}
impl Via {
    fn ask(&self, req: &[u8]) -> Res<[u8; 32]> {
        self.port.drain();
        let mut m = [0u8; 33]; m[1..1 + req.len()].copy_from_slice(req);
        self.port.write(&m)?;
        let mut b = [0u8; 33];
        for _ in 0..8 {
            if self.port.read(&mut b, 300)? == 0 { return Err("The keyboard did not answer.".into()); }
            if b[0] == 0xFF { return Err("The keyboard does not support this setting.".into()); }
            if b[0] == req[0] { let mut o = [0u8; 32]; o.copy_from_slice(&b[..32]); return Ok(o); }
        }
        Err("The keyboard did not answer.".into())
    }
    fn head(l: &Light, cmd: u8, field: u8) -> Vec<u8> { if l.channel == 0 { vec![cmd, field] } else { vec![cmd, l.channel, field] } }
    fn get(&self, l: &Light, field: u8) -> Res<[u8; 2]> { let h = Self::head(l, 8, field); let r = self.ask(&h)?; Ok([r[h.len()], r[h.len() + 1]]) }
    fn put(&self, l: &Light, field: u8, v: &[u8]) -> Res<()> {
        let mut h = Self::head(l, 7, field); h.extend(v); self.ask(&h)?;
        self.ask(if l.channel == 0 { vec![9] } else { vec![9, l.channel] }.as_slice()).map(|_| ())
    }
}
impl Driver for Via {
    fn info(&self) -> &Info { &self.info }
    fn settings(&mut self) -> Vec<Setting> {
        let mut v = vec![];
        for l in &self.lights {
            let pct = |b: u8| (b as i64 * 100 + 127) / 255;
            let n = |s: &str| format!("{} {s}", l.name);
            if let Ok(r) = self.get(l, l.bright) { v.push(Setting::new(format!("{}_bright", l.id), n("brightness"), "Lighting", Kind::Range { min: 0, max: 100, step: 1, unit: "%" }, pct(r[0]))); }
            if let Ok(r) = self.get(l, l.effect) { v.push(Setting::new(format!("{}_effect", l.id), n("effect"), "Lighting", Kind::Range { min: 0, max: l.effects, step: 1, unit: "" }, r[0] as i64).help("0 is off and 1 is a solid color. The other effects depend on the keyboard.")); }
            if l.speed > 0 { if let Ok(r) = self.get(l, l.speed) { v.push(Setting::new(format!("{}_speed", l.id), n("speed"), "Lighting", Kind::Range { min: 0, max: 100, step: 1, unit: "%" }, pct(r[0]))); } }
            if l.color > 0 { if let Ok(r) = self.get(l, l.color) { v.push(Setting::new(format!("{}_color", l.id), n("color"), "Lighting", Kind::Color, hex(&from_hs(r[0], r[1])))); } }
        }
        v
    }
    fn set(&mut self, id: &str, v: &Value) -> Res<()> {
        let (light, what) = id.split_once('_').ok_or("Unknown setting.")?;
        let l = *self.lights.iter().find(|l| l.id == light).ok_or("This keyboard does not have that light.")?;
        let pct = || within(v, 0, 100).map(|n| (n * 255 / 100) as u8);
        match what {
            "bright" => self.put(&l, l.bright, &[pct()?]),
            "effect" => self.put(&l, l.effect, &[within(v, 0, l.effects)? as u8]),
            "speed" if l.speed > 0 => self.put(&l, l.speed, &[pct()?]),
            "color" if l.color > 0 => { let (h, s) = to_hs(rgb(v)?); self.put(&l, l.color, &[h, s]) }
            _ => Err("Unknown setting.".into()),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colors_survive_the_trip() {
        for c in [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255], [255, 128, 0], [128, 0, 255], [255, 0, 90]] {
            let (h, s) = to_hs(c); let b = from_hs(h, s);
            for i in 0..3 { assert!((c[i] as i32 - b[i] as i32).abs() <= 4, "{c:?} {b:?}"); }
        }
    }
}
