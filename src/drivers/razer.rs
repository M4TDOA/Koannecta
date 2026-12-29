//! Razer devices. They all take the same 90-byte messages; what a model supports is found by asking it.
use crate::{hid::Port, model::*};
use serde_json::{json, Value};
use std::{thread::sleep, time::Duration};

pub struct Razer { port: Box<dyn Port>, tx: u8, info: Info, lights: Vec<(u8, &'static str, bool)>, fast: bool, sent: std::collections::BTreeMap<String, Value> }

const LIGHTS: [(u8, &str); 6] = [(0, "All lights"), (5, "Backlight"), (4, "Logo"), (1, "Scroll wheel"), (0x10, "Left side"), (0x11, "Right side")];
const FAST: [(i64, u8); 6] = [(8000, 1), (4000, 2), (2000, 4), (1000, 8), (500, 0x10), (125, 0x40)];
const SLOW: [(i64, u8); 3] = [(1000, 1), (500, 2), (125, 8)];
const EFFECTS: [(&str, &str); 7] = [("off", "Off"), ("static", "Static"), ("breathing", "Breathing"), ("spectrum", "Color cycle"), ("wave", "Wave"), ("reactive", "Reactive"), ("starlight", "Starlight")];
/// Kept on the device, so it stays after unplugging.
const SAVE: u8 = 1;

fn packet(tx: u8, class: u8, cmd: u8, args: &[u8], size: u8) -> [u8; 91] {
    let mut m = [0u8; 91];
    m[2] = tx; m[6] = size; m[7] = class; m[8] = cmd;
    m[9..9 + args.len()].copy_from_slice(args);
    m[89] = m[3..89].iter().fold(0, |a, b| a ^ b);
    m
}
fn exchange(port: &dyn Port, tx: u8, class: u8, cmd: u8, args: &[u8], size: u8, tries: u32) -> Res<[u8; 80]> {
    port.set_feature(&packet(tx, class, cmd, args, size))?;
    for i in 0..tries {
        sleep(Duration::from_millis(if i == 0 { 8 } else { 25 }));
        let mut b = [0u8; 91];
        if port.get_feature(&mut b).is_err() { continue; }
        if b[7] != class || b[8] != cmd { continue; }
        match b[1] {
            2 => { let mut o = [0u8; 80]; o.copy_from_slice(&b[9..89]); return Ok(o); }
            3 | 5 => return Err("The device does not support this setting.".into()),
            4 => return Err("The device did not answer. It may be asleep or out of range.".into()),
            _ => {}
        }
    }
    Err("The device did not answer. Close Razer Synapse if it is open.".into())
}

/// Tries the transaction numbers Razer has used over the years. Only the right one gets an answer.
pub fn probe(port: Box<dyn Port>, pid: u16, product: &str, kind: &'static str) -> Option<Razer> {
    let (tx, fw) = [0x1F, 0x3F, 0xFF, 0x9F].into_iter().find_map(|t| exchange(&*port, t, 0, 0x81, &[], 2, 5).ok().map(|f| (t, f)))?;
    let name = product.strip_prefix("Razer ").unwrap_or(product);
    let mut r = Razer { port, tx, lights: vec![], fast: false, sent: Default::default(), info: Info { name: if name.is_empty() { format!("Device {pid:04X}") } else { name.into() }, brand: "Razer".into(), kind, vid: 0x1532, pid, via: "Razer USB protocol", firmware: format!("{}.{:02}", fw[0], fw[1]), ..Default::default() } };
    let serial = r.ask(0, 0x82, &[], 0x16).map(|s| s[..22].iter().take_while(|b| b.is_ascii_graphic()).map(|b| *b as char).collect::<String>()).unwrap_or_default();
    r.info.key = if serial.is_empty() { format!("razer:{pid:04x}") } else { format!("razer:{serial}") };
    r.fast = r.ask(0, 0xC0, &[0], 2).is_ok_and(|a| FAST.iter().any(|f| f.1 == a[1]));
    for (id, name) in LIGHTS {
        if r.ask(0x0F, 0x84, &[SAVE, id, 0], 3).is_ok() { r.lights.push((id, name, true)); }
        else if r.ask(3, 0x83, &[SAVE, id, 0], 3).is_ok() { r.lights.push((id, name, false)); }
    }
    // "All lights" would only repeat the others.
    if r.lights.len() > 1 { r.lights.retain(|l| l.0 != 0); }
    r.info.battery = r.battery();
    r.info.wireless = r.info.battery.is_some();
    Some(r)
}

impl Razer {
    fn ask(&self, class: u8, cmd: u8, args: &[u8], size: u8) -> Res<[u8; 80]> { exchange(&*self.port, self.tx, class, cmd, args, size, 12) }
}
impl Driver for Razer {
    fn info(&self) -> &Info { &self.info }
    fn battery(&mut self) -> Option<Battery> {
        let l = self.ask(7, 0x80, &[], 2).ok()?[1] as i64;
        if l == 0 { return None; } // a sleeping wireless mouse, or a wired one that answers anyway
        Some(Battery { level: (l * 100 + 127) / 255, charging: self.ask(7, 0x84, &[], 2).is_ok_and(|c| c[1] == 1) })
    }
    fn settings(&mut self) -> Vec<Setting> {
        let mut v = vec![];
        let be = |a: u8, b: u8| (a as i64) << 8 | b as i64;
        if self.info.kind != "keyboard" {
            if let Ok(a) = self.ask(4, 0x86, &[SAVE], 0x26) {
                let n = (a[2] as usize).min(5);
                let s: Vec<i64> = (0..n).map(|i| be(a[4 + i * 7], a[5 + i * 7])).collect();
                let first = a[3];
                if n > 0 && s.iter().all(|d| *d > 0) {
                    let active = (a[1].saturating_sub(first) as usize).min(n - 1);
                    v.push(Setting::new("dpi", "DPI stages", "Sensor", Kind::Stages { min: 100, max: 45000, step: 50, max_count: 5 }, json!({ "stages": s, "active": active })).help("Values above the limit of the sensor are lowered by the mouse."));
                }
            }
            if v.is_empty() { if let Ok(a) = self.ask(4, 0x85, &[0], 7) { if be(a[1], a[2]) > 0 {
                v.push(Setting::new("dpi1", "DPI", "Sensor", Kind::Range { min: 100, max: 45000, step: 50, unit: "DPI" }, be(a[1], a[2])).help("Values above the limit of the sensor are lowered by the mouse."));
            } } }
        }
        let (table, now): (&[(i64, u8)], _) = if self.fast { (&FAST, self.ask(0, 0xC0, &[0], 2).map(|a| a[1])) } else { (&SLOW, self.ask(0, 0x85, &[], 1).map(|a| a[0])) };
        if let Some(hz) = now.ok().and_then(|b| table.iter().find(|t| t.1 == b)) {
            v.push(Setting::new("polling", "Polling rate", "Sensor", Kind::Choice { options: table.iter().rev().map(|t| opt(t.0, format!("{} Hz", t.0))).collect() }, hz.0).help("Higher rates use more processor time and battery. 2000 Hz and up may need a special receiver."));
        }
        if let Ok(a) = self.ask(2, 0x94, &[SAVE, 0], 2) { v.push(Setting::new("ratchet", "Wheel mode", "Wheel", Kind::Choice { options: vec![opt("ratchet", "Tactile"), opt("free", "Free spin")] }, if a[1] == 1 { "free" } else { "ratchet" })); }
        if let Ok(a) = self.ask(2, 0x96, &[SAVE, 0], 2) { v.push(Setting::new("accel", "Scroll acceleration", "Wheel", Kind::Toggle, a[1] == 1)); }
        if let Ok(a) = self.ask(2, 0x97, &[SAVE, 0], 2) { v.push(Setting::new("reel", "Switch to free spin when scrolling fast", "Wheel", Kind::Toggle, a[1] == 1)); }
        for (id, name, new) in self.lights.clone() {
            let r = if new { self.ask(0x0F, 0x84, &[SAVE, id, 0], 3) } else { self.ask(3, 0x83, &[SAVE, id, 0], 3) };
            if let Ok(a) = r { v.push(Setting::new(format!("bright{id}"), format!("{name} brightness"), "Lighting", Kind::Range { min: 0, max: 100, step: 1, unit: "%" }, (a[2] as i64 * 100 + 127) / 255)); }
        }
        for (id, name, _) in self.lights.iter().filter(|l| l.2) {
            // The device cannot say which effect is running, so the last choice is shown.
            let mut e = Setting::new(format!("effect{id}"), format!("{name} effect"), "Lighting", Kind::Choice { options: EFFECTS.iter().map(|e| opt(e.0, e.1)).collect() }, self.sent.get(&format!("effect{id}")).cloned().unwrap_or(json!("spectrum")));
            let mut c = Setting::new(format!("color{id}"), format!("{name} color"), "Lighting", Kind::Color, self.sent.get(&format!("color{id}")).cloned().unwrap_or(json!("#00ff00")));
            e.readable = false; c.readable = false; e.help = "The device cannot report its effect, so your last choice is shown.";
            let uses = e.value != "off" && e.value != "spectrum" && e.value != "wave";
            v.push(e); if uses { v.push(c); }
        }
        if self.info.kind == "keyboard" { if let Ok(a) = self.ask(3, 0x80, &[SAVE, 8, 0], 3) { v.push(Setting::new("game", "Gaming mode", "Keys", Kind::Toggle, a[2] == 1).help("Turns off the Windows key so it cannot interrupt a game.")); } }
        if self.info.battery.is_some() {
            if let Ok(a) = self.ask(7, 0x81, &[], 1) { v.push(Setting::new("low", "Low battery warning at", "Power", Kind::Range { min: 5, max: 25, step: 5, unit: "%" }, ((a[0] as i64 * 100 + 127) / 255 + 2) / 5 * 5)); }
            if let Ok(a) = self.ask(7, 0x83, &[], 2) { v.push(Setting::new("sleep", "Sleep after", "Power", Kind::Range { min: 1, max: 15, step: 1, unit: "min" }, (be(a[0], a[1]) / 60).clamp(1, 15))); }
        }
        v
    }
    fn set(&mut self, id: &str, v: &Value) -> Res<()> {
        if let Some(id) = id.strip_prefix("sent:") { self.sent.insert(id.into(), v.clone()); return Ok(()); }
        match id {
            "dpi" => {
                let (s, active) = stages(v, 100, 45000, 5)?;
                // Models count stages from 0 or from 1, so follow what the mouse itself reports.
                let first = self.ask(4, 0x86, &[SAVE], 0x26)?[3];
                let mut a = vec![SAVE, active as u8 + first, s.len() as u8];
                for (i, d) in s.iter().enumerate() { let [h, l] = (*d as u16).to_be_bytes(); a.extend([i as u8 + first, h, l, h, l, 0, 0]); }
                self.ask(4, 6, &a, 0x26)?;
                // Also switch now, because some models only read the list when the DPI button is pressed.
                let [h, l] = (s[active] as u16).to_be_bytes();
                self.ask(4, 5, &[0, h, l, h, l, 0, 0], 7)?;
            }
            "dpi1" => { let [h, l] = (within(v, 100, 45000)? as u16).to_be_bytes(); self.ask(4, 5, &[SAVE, h, l, h, l, 0, 0], 7)?; }
            "polling" => {
                let hz = int(v)?;
                let find = |t: &[(i64, u8)]| t.iter().find(|x| x.0 == hz).map(|x| x.1).ok_or(format!("This device does not support {hz} Hz."));
                if self.fast { let b = find(&FAST)?; self.ask(0, 0x40, &[0, b], 2)?; } else { let b = find(&SLOW)?; self.ask(0, 5, &[b], 1)?; }
            }
            "ratchet" => { self.ask(2, 0x14, &[SAVE, (text(v)? == "free") as u8], 2)?; }
            "accel" => { self.ask(2, 0x16, &[SAVE, flag(v)? as u8], 2)?; }
            "reel" => { self.ask(2, 0x17, &[SAVE, flag(v)? as u8], 2)?; }
            "sleep" => { let [h, l] = (within(v, 1, 15)? as u16 * 60).to_be_bytes(); self.ask(7, 3, &[h, l], 2)?; }
            "game" => { self.ask(3, 0, &[SAVE, 8, flag(v)? as u8], 3)?; }
            "low" => { let p = within(v, 5, 25)?; self.ask(7, 1, &[(p * 255 / 100) as u8], 1)?; }
            _ if id.starts_with("effect") || id.starts_with("color") => {
                let n = id.trim_start_matches(char::is_alphabetic); let led: u8 = n.parse().map_err(|_| "Unknown setting.")?;
                if !self.lights.iter().any(|l| l.0 == led && l.2) { return Err("This device does not have that light.".into()); }
                let (mut e, mut c) = (self.sent.get(&format!("effect{n}")).cloned().unwrap_or(json!("static")), self.sent.get(&format!("color{n}")).cloned().unwrap_or(json!("#00ff00")));
                if id.starts_with("effect") { e = v.clone(); } else { c = v.clone(); }
                let [r, g, b] = rgb(&c)?;
                let a: Vec<u8> = match text(&e)? {
                    "off" => vec![0, 0, 0, 0], "static" => vec![1, 0, 0, 1, r, g, b], "breathing" => vec![2, 1, 0, 1, r, g, b], "spectrum" => vec![3, 0, 0, 0],
                    "wave" => vec![4, 1, 0x28, 0], "reactive" => vec![5, 0, 2, 1, r, g, b], "starlight" => vec![7, 0, 2, 1, r, g, b], _ => return Err("This device does not offer that effect.".into()),
                };
                self.ask(0x0F, 2, &[&[SAVE, led][..], &a].concat(), a.len() as u8 + 2)?;
                self.sent.insert(id.into(), v.clone());
            }
            _ => {
                let led: u8 = id.strip_prefix("bright").and_then(|n| n.parse().ok()).ok_or("Unknown setting.")?;
                let new = self.lights.iter().find(|l| l.0 == led).ok_or("This device does not have that light.")?.2;
                let b = (within(v, 0, 100)? * 255 / 100) as u8;
                if new { self.ask(0x0F, 4, &[SAVE, led, b], 3)?; } else { self.ask(3, 3, &[SAVE, led, b], 3)?; }
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn checksum_covers_the_command_and_its_values() {
        let p = super::packet(0x1F, 4, 5, &[1, 3, 0x20, 3, 0x20, 0, 0], 7);
        assert_eq!((p.len(), p[2], p[6], p[7], p[8]), (91, 0x1F, 7, 4, 5));
        assert_eq!(p[89], 7 ^ 4 ^ 5 ^ 1);
        assert_eq!(p[90], 0);
    }
}
