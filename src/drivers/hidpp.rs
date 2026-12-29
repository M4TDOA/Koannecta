//! Logitech devices that speak HID++ 2.0 or later. Each device lists its own features, so no model table is needed.
use crate::{hid::Port, model::*};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

/// Marks our requests, so replies meant for other apps are ignored.
const ME: u8 = 0x0B;
const NAME: u16 = 0x0005;
const UNIT: u16 = 0x0003;
const DPI: u16 = 0x2201;
const DPI2: u16 = 0x2202;
const RATE: u16 = 0x8060;
const RATE2: u16 = 0x8061;
const ONBOARD: u16 = 0x8100;
const BRIGHT: u16 = 0x8040;
const SHIFT: u16 = 0x2110;
const SHIFT2: u16 = 0x2111;
const WHEEL: u16 = 0x2121;
const FN: [u16; 2] = [0x40A2, 0x40A0];
const LOCKS: u16 = 0x4521;
const POWER: [u16; 3] = [0x1004, 0x1000, 0x1001];

/// One USB connection. A receiver has up to six devices behind it.
pub type Link = Arc<Mutex<Box<dyn Port>>>;

pub struct Logitech { link: Link, index: u8, info: Info, features: Vec<(u16, u8)>, dpi: (i64, i64, i64) }

fn call(link: &Link, index: u8, feature: u8, func: u8, args: &[u8], ms: i32) -> Res<[u8; 16]> {
    let p = link.lock().unwrap();
    p.drain();
    let mut m = [0u8; 20];
    m[..4].copy_from_slice(&[0x11, index, feature, func << 4 | ME]);
    m[4..4 + args.len()].copy_from_slice(args);
    p.write(&m)?;
    let end = std::time::Instant::now() + std::time::Duration::from_millis(ms as u64);
    let mut b = [0u8; 64];
    loop {
        let left = end.saturating_duration_since(std::time::Instant::now()).as_millis() as i32;
        let n = if left > 0 { p.read(&mut b, left)? } else { 0 };
        if n == 0 { return Err("The device did not answer. It may be asleep or out of range.".into()); }
        if n < 7 || b[1] != index { continue; }
        if (b[2] == 0xFF || b[2] == 0x8F) && b[3] == feature && b[4] == m[3] { return Err(format!("The device refused the setting (code {}).", b[5])); }
        if b[2] == feature && b[3] == m[3] { let mut o = [0u8; 16]; let k = (n - 4).min(16); o[..k].copy_from_slice(&b[4..4 + k]); return Ok(o); }
    }
}

/// Finds every awake device on one connection. 0xFF is the cable itself, 1 to 6 are behind a receiver.
pub fn probe(port: Box<dyn Port>, pid: u16, product: &str) -> Vec<Logitech> {
    let link: Link = Arc::new(Mutex::new(port));
    let direct = |i| call(&link, i, 0, 1, &[0, 0, 0x5A], 250).ok().filter(|r| r[2] == 0x5A && r[0] >= 2).is_some();
    let which: Vec<u8> = if direct(0xFF) { vec![0xFF] } else { (1..=6).filter(|i| direct(*i)).collect() };
    which.into_iter().filter_map(|i| Logitech::open(link.clone(), i, pid, product).ok()).collect()
}

impl Logitech {
    fn open(link: Link, index: u8, pid: u16, product: &str) -> Res<Logitech> {
        let mut d = Logitech { link, index, features: vec![], dpi: (100, 25600, 50),
            info: Info { name: product.into(), brand: "Logitech".into(), kind: "other", vid: 0x046D, pid, wireless: index != 0xFF, via: "HID++", ..Default::default() } };
        for f in [NAME, UNIT, DPI, DPI2, RATE, RATE2, ONBOARD, BRIGHT, SHIFT, SHIFT2, WHEEL, FN[0], FN[1], LOCKS, POWER[0], POWER[1], POWER[2]] {
            if let Ok(r) = d.at(0, 0, &f.to_be_bytes()) { if r[0] != 0 { d.features.push((f, r[0])); } }
        }
        if d.has(NAME) {
            let n = d.ask(NAME, 0, &[])?[0] as usize;
            let mut s = vec![];
            while s.len() < n.min(64) { let r = d.ask(NAME, 1, &[s.len() as u8])?; s.extend_from_slice(&r[..(n - s.len()).min(16)]); }
            let s = String::from_utf8_lossy(&s).trim_matches('\0').trim().to_string();
            if !s.is_empty() { d.info.name = s; }
            d.info.kind = match d.ask(NAME, 2, &[])?[0] { 0 | 2 => "keyboard", 3 | 4 | 5 => "mouse", 8 => "headset", _ => "other" };
        }
        // The unit number is the same by cable and by receiver, so settings follow the device.
        let unit = d.ask(UNIT, 0, &[]).map(|r| r[1..5].iter().map(|b| format!("{b:02x}")).collect::<String>()).unwrap_or_default();
        d.info.key = format!("logitech:{}:{unit}", d.info.name.to_lowercase().replace(' ', "-"));
        d.range();
        d.info.battery = d.battery();
        Ok(d)
    }
    fn has(&self, f: u16) -> bool { self.features.iter().any(|x| x.0 == f) }
    fn at(&self, feature: u8, func: u8, args: &[u8]) -> Res<[u8; 16]> { call(&self.link, self.index, feature, func, args, 600) }
    fn ask(&self, f: u16, func: u8, args: &[u8]) -> Res<[u8; 16]> {
        let i = self.features.iter().find(|x| x.0 == f).ok_or("This device does not have that setting.")?.1;
        self.at(i, func, args)
    }
    /// The sensor lists DPI values, or ranges where the top three bits mark a step size.
    fn range(&mut self) {
        let mut raw = vec![];
        if self.has(DPI2) {
            for i in 0..8u8 { let Ok(r) = self.ask(DPI2, 2, &[0, 0, i]) else { break }; raw.extend_from_slice(&r[3..15]); if r[13..15] == [0, 0] { break; } }
        } else if let Ok(r) = self.ask(DPI, 1, &[0]) { raw.extend_from_slice(&r[1..15]); }
        let (mut lo, mut hi, mut step) = (i64::MAX, 0, i64::MAX);
        let mut last = 0;
        for w in raw.chunks(2).map(|c| (c[0] as i64) << 8 | c[1] as i64).take_while(|w| *w != 0) {
            if w >> 13 == 7 { step = step.min(w & 0x1FFF); } else {
                if last > 0 && step == i64::MAX { step = step.min(w - last); }
                lo = lo.min(w); hi = hi.max(w); last = w;
            }
        }
        if hi > 0 { self.dpi = (lo, hi, if step == i64::MAX || step < 1 { 50 } else { step }); }
    }
    /// Gaming mice ignore the computer while they run from their own memory.
    fn take_over(&self) -> Res<()> {
        if self.has(ONBOARD) && self.ask(ONBOARD, 2, &[])?[0] == 1 { self.ask(ONBOARD, 1, &[2])?; }
        Ok(())
    }
    fn rates(&self) -> Vec<Opt> {
        if self.has(RATE2) {
            let Ok(r) = self.ask(RATE2, 1, &[]) else { return vec![] };
            let bits = (r[0] as u16) << 8 | r[1] as u16;
            return (0..7).filter(|i| bits >> i & 1 == 1).map(|i| { let hz = 125i64 << i; opt(hz, format!("{hz} Hz")) }).collect();
        }
        let Ok(r) = self.ask(RATE, 0, &[]) else { return vec![] };
        (0..8).rev().filter(|i| r[0] >> i & 1 == 1).map(|i| { let hz = 1000 / (i + 1) as i64; opt(hz, format!("{hz} Hz")) }).collect()
    }
}

impl Driver for Logitech {
    fn info(&self) -> &Info { &self.info }
    fn battery(&mut self) -> Option<Battery> {
        if self.has(0x1004) { let r = self.ask(0x1004, 1, &[]).ok()?; return Some(Battery { level: r[0].min(100) as i64, charging: matches!(r[2], 1..=3) }); }
        if self.has(0x1000) { let r = self.ask(0x1000, 0, &[]).ok()?; return Some(Battery { level: r[0].min(100) as i64, charging: matches!(r[2], 1..=4) }); }
        if self.has(0x1001) {
            // Only the voltage is known, so the level is an estimate for a lithium cell.
            let r = self.ask(0x1001, 0, &[]).ok()?;
            let mv = (r[0] as i64) << 8 | r[1] as i64;
            return Some(Battery { level: ((mv - 3500) * 100 / 680).clamp(0, 100), charging: r[2] & 0x80 != 0 });
        }
        None
    }
    fn settings(&mut self) -> Vec<Setting> {
        let mut v = vec![];
        if self.has(ONBOARD) { if let Ok(r) = self.ask(ONBOARD, 2, &[]) {
            v.push(Setting::new("onboard", "Settings source", "Sensor", Kind::Choice { options: vec![opt("software", "Koannecta"), opt("memory", "Mouse memory")] }, if r[0] == 1 { "memory" } else { "software" })
                .help("With mouse memory, the profile saved in the mouse is used and changes made here have no effect.").volatile());
        } }
        let (lo, hi, step) = self.dpi;
        let dpi = if self.has(DPI2) { self.ask(DPI2, 5, &[0]).ok() } else if self.has(DPI) { self.ask(DPI, 2, &[0]).ok() } else { None };
        if let Some(r) = dpi { v.push(Setting::new("dpi", "DPI", "Sensor", Kind::Range { min: lo, max: hi, step, unit: "DPI" }, (r[1] as i64) << 8 | r[2] as i64).volatile()); }
        if self.has(RATE) || self.has(RATE2) {
            let now = if self.has(RATE2) { self.ask(RATE2, 2, &[]).map(|r| 125i64 << r[0].min(6)) } else { self.ask(RATE, 1, &[]).map(|r| 1000 / r[0].max(1) as i64) };
            let options = self.rates();
            if let (Ok(hz), false) = (now, options.is_empty()) { v.push(Setting::new("polling", "Polling rate", "Sensor", Kind::Choice { options }, hz).help("Higher rates use more processor time and battery.").volatile()); }
        }
        if self.has(WHEEL) { if let Ok(r) = self.ask(WHEEL, 1, &[]) {
            v.push(Setting::new("smooth", "High-resolution scrolling", "Wheel", Kind::Toggle, r[0] & 2 != 0).volatile());
            v.push(Setting::new("invert", "Reverse scroll direction", "Wheel", Kind::Toggle, r[0] & 4 != 0).volatile());
        } }
        let shift = if self.has(SHIFT2) { self.ask(SHIFT2, 1, &[]).ok() } else if self.has(SHIFT) { self.ask(SHIFT, 0, &[]).ok() } else { None };
        if let Some(r) = shift {
            v.push(Setting::new("ratchet", "Wheel mode", "Wheel", Kind::Choice { options: vec![opt("ratchet", "Ratchet"), opt("free", "Free spin")] }, if r[0] == 1 { "free" } else { "ratchet" }).volatile());
            v.push(Setting::new("shift", "Free spin sensitivity", "Wheel", Kind::Range { min: 1, max: 50, step: 1, unit: "" }, (r[1] as i64).clamp(1, 50)).help("How fast the wheel must turn to switch to free spin. Lower switches sooner.").volatile());
        }
        if let Some(f) = FN.iter().find(|f| self.has(**f)) { if let Ok(r) = self.ask(*f, 0, &[]) {
            v.push(Setting::new("fn", "Use F1 to F12 as standard function keys", "Keys", Kind::Toggle, r[0] & 1 == 1).volatile());
        } }
        if self.has(LOCKS) { if let (Ok(can), Ok(now)) = (self.ask(LOCKS, 0, &[]), self.ask(LOCKS, 1, &[])) {
            for (bit, id, name) in LOCKABLE { if can[0] >> bit & 1 == 1 { v.push(Setting::new(id, name, "Keys", Kind::Toggle, now[0] >> bit & 1 == 1).volatile()); } }
        } }
        if self.has(BRIGHT) { if let (Ok(i), Ok(r)) = (self.ask(BRIGHT, 0, &[]), self.ask(BRIGHT, 1, &[])) {
            let max = (i[0] as i64) << 8 | i[1] as i64;
            if max > 0 { v.push(Setting::new("brightness", "Brightness", "Lighting", Kind::Range { min: 0, max, step: 1, unit: "" }, (r[0] as i64) << 8 | r[1] as i64).volatile()); }
        } }
        v
    }
    fn set(&mut self, id: &str, v: &Value) -> Res<()> {
        match id {
            "onboard" => { self.ask(ONBOARD, 1, &[if text(v)? == "memory" { 1 } else { 2 }])?; }
            "dpi" => {
                let n = within(v, self.dpi.0, self.dpi.1)?;
                self.take_over()?;
                let [h, l] = (n as u16).to_be_bytes();
                if self.has(DPI2) { let lod = self.ask(DPI2, 5, &[0])?[9]; self.ask(DPI2, 6, &[0, h, l, h, l, lod])?; } else { self.ask(DPI, 3, &[0, h, l])?; }
            }
            "polling" => {
                let hz = int(v)?;
                if !self.rates().iter().any(|o| o.value == json!(hz)) { return Err(format!("This device does not support {hz} Hz.")); }
                self.take_over()?;
                if self.has(RATE2) { self.ask(RATE2, 3, &[(hz / 125).ilog2() as u8])?; } else { self.ask(RATE, 2, &[(1000 / hz) as u8])?; }
            }
            "smooth" | "invert" => {
                let bit = if id == "smooth" { 2 } else { 4 };
                let m = self.ask(WHEEL, 1, &[])?[0];
                self.ask(WHEEL, 2, &[if flag(v)? { m | bit } else { m & !bit }])?;
            }
            "ratchet" | "shift" => {
                let (f, get, put) = if self.has(SHIFT2) { (SHIFT2, 1, 2) } else { (SHIFT, 0, 1) };
                let r = self.ask(f, get, &[])?;
                let (mode, at) = if id == "ratchet" { (if text(v)? == "free" { 1 } else { 2 }, r[1]) } else { (r[0], within(v, 1, 50)? as u8) };
                self.ask(f, put, &[mode, at, 0])?;
            }
            "fn" => { let f = *FN.iter().find(|f| self.has(**f)).ok_or("This keyboard does not have that setting.")?; self.ask(f, 1, &[flag(v)? as u8])?; }
            "brightness" => { let n = within(v, 0, 65535)? as u16; self.ask(BRIGHT, 2, &n.to_be_bytes())?; }
            _ => {
                let bit = LOCKABLE.iter().find(|l| l.1 == id).ok_or("Unknown setting.")?.0;
                let now = self.ask(LOCKS, 1, &[])?[0];
                self.ask(LOCKS, 2, &[if flag(v)? { now | 1 << bit } else { now & !(1 << bit) }])?;
            }
        }
        Ok(())
    }
}
const LOCKABLE: [(u8, &str, &str); 5] = [(4, "lock_win", "Turn off the Windows key"), (0, "lock_caps", "Turn off Caps Lock"), (1, "lock_num", "Turn off Num Lock"), (2, "lock_scroll", "Turn off Scroll Lock"), (3, "lock_insert", "Turn off Insert")];
