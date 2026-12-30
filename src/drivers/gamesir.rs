//! GameSir G7 Pro, every edition with the same memory layout. The layout was worked out by the Deadband project (MIT),
//! with research credited there to g7ctl.
use crate::{gip::{Opener, Pad, Talk}, model::*};
use serde_json::{json, Value};
use std::{thread::sleep, time::{Duration, Instant}};

pub const VID: u16 = 0x3537;
/// Product number with cable, with receiver, and edition. Only those that owners confirmed.
const EDITIONS: [(u16, u16, &str); 6] = [(0x105D, 0x105E, "G7 Pro Zenless Zone Zero"), (0x109B, 0x109C, "G7 Pro Shadow Ember"), (0x10BA, 0x10BB, "G7 Pro"), (0x10A7, 0x10A8, "G7 Pro Wuchang"), (0x106A, 0x106B, "G7 Pro black and yellow"), (0x1003, 0x1003, "G7 Pro White")];
/// The same controller in modes that have no settings.
pub const PLAIN: [u16; 3] = [0x1022, 0x100A, 0x10A9];
pub const PLAIN_NOTE: &str = "This controller is in a mode without settings. Hold Share and Menu together to switch to its Xbox mode. This also resets the button changes of the profile in use.";

const BUTTONS: [(&str, usize); 19] = [("A", 0x7A), ("B", 0x81), ("X", 0x88), ("Y", 0x8F), ("LB", 0x5E), ("RB", 0x65), ("L4", 0xB2), ("R4", 0xC0), ("L5", 0xB9), ("R5", 0xC7), ("Left stick click", 0x6C), ("Right stick click", 0x73), ("D-pad up", 0x42), ("D-pad down", 0x49), ("D-pad left", 0x50), ("D-pad right", 0x57), ("View", 0x9D), ("Menu", 0xA4), ("Share", 0xAB)];
const TARGETS: [(&str, u8); 22] = [("A", 9), ("B", 10), ("X", 11), ("Y", 12), ("LB", 5), ("RB", 6), ("LT", 0x13), ("RT", 0x14), ("L4", 0x11), ("R4", 0x12), ("L5", 0x1F), ("R5", 0x20), ("Left stick click", 7), ("Right stick click", 8), ("D-pad up", 1), ("D-pad down", 2), ("D-pad left", 3), ("D-pad right", 4), ("Home", 13), ("View", 14), ("Menu", 15), ("Share", 16)];
const CURVES: [(&str, [u8; 10]); 3] = [("Linear", [0, 0x64, 0, 0, 0x28, 0x29, 0x80, 0x80, 0xD7, 0xD6]), ("Slow start", [1, 0x64, 0, 0, 0x5E, 0x17, 0xB0, 0x4F, 0xE8, 0xA1]), ("S-curve", [2, 0x64, 0, 0, 0x28, 0x4D, 0x80, 0x80, 0xD7, 0xB3])];
const PROFILE: [&str; 4] = ["Everything here except Power belongs to profile 1, the one in use. Switch profiles on the controller.", "Everything here except Power belongs to profile 2, the one in use. Switch profiles on the controller.", "Everything here except Power belongs to profile 3, the one in use. Switch profiles on the controller.", "Everything here except Power belongs to profile 4, the one in use. Switch profiles on the controller."];
/// id, label, group, address, and how many bytes after it have to be sent along.
const PERCENT: [(&str, &str, &str, usize, usize); 20] = [
    ("ls_min", "Left stick, dead zone at the center", "Sticks", 0x13F, 13), ("ls_max", "Left stick, full at", "Sticks", 0x140, 12), ("ls_anti", "Left stick, anti-dead zone", "Sticks", 0x141, 12), ("ls_top", "Left stick, highest output", "Sticks", 0x142, 11),
    ("rs_min", "Right stick, dead zone at the center", "Sticks", 0x15F, 13), ("rs_max", "Right stick, full at", "Sticks", 0x160, 12), ("rs_anti", "Right stick, anti-dead zone", "Sticks", 0x161, 12), ("rs_top", "Right stick, highest output", "Sticks", 0x162, 11),
    ("lt_min", "Left trigger, starts at", "Triggers", 0xCF, 19), ("lt_max", "Left trigger, full at", "Triggers", 0xD0, 20), ("lt_anti", "Left trigger, anti-dead zone", "Triggers", 0xD1, 20), ("lt_top", "Left trigger, highest output", "Triggers", 0xD2, 19),
    ("rt_min", "Right trigger, starts at", "Triggers", 0xEB, 19), ("rt_max", "Right trigger, full at", "Triggers", 0xEC, 20), ("rt_anti", "Right trigger, anti-dead zone", "Triggers", 0xED, 20), ("rt_top", "Right trigger, highest output", "Triggers", 0xEE, 19),
    ("vib_l", "Left grip", "Vibration", 0x20, 0), ("vib_r", "Right grip", "Vibration", 0x21, 0), ("vib_lt", "Left trigger", "Vibration", 0x22, 0), ("vib_rt", "Right trigger", "Vibration", 0x23, 0),
];
const TOGGLES: [(&str, &str, &str, usize); 7] = [("ls_raw", "Left stick, square range", "Sticks", 0x13D), ("ls_x", "Left stick, flip left and right", "Sticks", 0x151), ("ls_y", "Left stick, flip up and down", "Sticks", 0x152), ("rs_raw", "Right stick, square range", "Sticks", 0x15D), ("rs_x", "Right stick, flip left and right", "Sticks", 0x171), ("rs_y", "Right stick, flip up and down", "Sticks", 0x172), ("dpad", "D-pad without diagonals", "Buttons", 0x2D)];
const CURVE_AT: [(&str, &str, &str, usize); 4] = [("ls_curve", "Left stick, response", "Sticks", 0x144), ("rs_curve", "Right stick, response", "Sticks", 0x164), ("lt_curve", "Left trigger, response", "Triggers", 0xDC), ("rt_curve", "Right trigger, response", "Triggers", 0xF8)];
const HAIR_AT: [(&str, &str, usize); 2] = [("lt_hair", "Left trigger, hair trigger", 0xD8), ("rt_hair", "Right trigger, hair trigger", 0xF4)];
const HAIR: [(&str, &[u8]); 3] = [("Off", &[0, 0x0A, 0x5A]), ("Adaptive", &[0x81, 1, 0x64]), ("Fixed point", &[0x82])];
const SIZE: usize = 480; const DOCK: u8 = 0x20; const DOCK_AT: usize = 0x1F6;
const SILENT: &str = "The controller did not answer. Press a button on it, and close GameSir Nexus if it is open.";
const REFUSED: &str = "The controller refused the change. Unplug it, turn it off and on, then try again.";

pub struct G7 { open: Opener, info: Info }
pub fn known(p: &Pad) -> bool { p.vid == VID && EDITIONS.iter().any(|e| e.0 == p.pid || e.1 == p.pid) }
/// Without an answer, the device is still returned, for the list.
pub fn probe(p: &Pad, open: Opener) -> (G7, bool) {
    let e = EDITIONS.iter().find(|e| e.0 == p.pid || e.1 == p.pid).unwrap_or(&EDITIONS[2]);
    let mut g = G7 { open, info: Info { key: format!("gamesir:{:04x}", e.0), name: e.2.into(), brand: "GameSir".into(), kind: "controller", vid: p.vid, pid: p.pid, wireless: p.pid != e.0, via: "GameSir protocol through the Xbox driver", firmware: p.firmware.clone(), ..Default::default() } };
    let ok = g.line().map(|l| { g.info.battery = l.battery.clone(); if let Some(f) = l.firmware() { g.info.firmware = f; } }).is_ok(); (g, ok)
}
/// One conversation. It starts by asking for the profile in use, and nothing is written unless that is answered.
struct Line { talk: Box<dyn Talk>, profile: u8, battery: Option<Battery> }
impl Line {
    fn beat(&self) -> Res<()> { self.talk.send(0x0F, &[0xF2, 0])?; sleep(Duration::from_millis(30)); Ok(()) }
    fn hear<T>(&self, ms: u64, mut f: impl FnMut(&[u8]) -> Option<T>) -> Res<Option<T>> {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end { if let Some((0x10, d)) = self.talk.recv(ms as u32) { if d.first() == Some(&6) && d.get(1).is_some_and(|c| *c != 0) { return Err(REFUSED.into()); } if let Some(x) = f(&d) { return Ok(Some(x)); } } }
        Ok(None)
    }
    fn firmware(&self) -> Option<String> {
        self.talk.send(0x0F, &[9]).ok()?;
        let s = self.hear(300, |d| (d[0] == 0x0A).then(|| d[1..].chunks_exact(2).map(|c| c[0] as char).take_while(|c| *c != '\0').collect::<String>())).ok()??;
        (s.len() >= 4 && s.bytes().take(4).all(|c| c.is_ascii_digit())).then(|| format!("{}.{}.{}", &s[1..2], &s[2..3], &s[3..4]))
    }
    fn read(&self, bank: u8, at: usize, len: usize) -> Res<Vec<u8>> {
        let mut out = vec![];
        while out.len() < len {
            let a = at + out.len(); let n = (len - out.len()).min(55); let [h, l] = (a as u16).to_be_bytes(); let mut got = None;
            for _ in 0..4 {
                self.talk.send(0x0F, &[4, bank, h, l, n as u8])?;
                got = self.hear(250, |d| (d.len() >= 5 + n && d[..5] == [5, bank, h, l, n as u8]).then(|| d[5..5 + n].to_vec()))?; if got.is_some() { break; }
            }
            out.extend(got.ok_or(SILENT)?);
        }
        Ok(out)
    }
    /// `len` differs from the data only when a button goes back to its default.
    fn put(&self, bank: u8, at: usize, data: &[u8], len: Option<usize>) -> Res<()> {
        self.beat()?; let mut i = 0;
        while i < data.len() {
            // A message must not cross a 256 byte page.
            let a = at + i; let n = (data.len() - i).min(55).min(0x100 - (a & 0xFF)); let [h, l] = (a as u16).to_be_bytes();
            let mut m = [0u8; 60]; m[..5].copy_from_slice(&[3, bank, h, l, len.unwrap_or(n) as u8]); m[5..5 + n].copy_from_slice(&data[i..i + n]);
            self.talk.send(0x0F, &m)?; i += n; sleep(Duration::from_millis(30)); self.beat()?;
        }
        Ok(())
    }
    /// Writes, reads back, and puts the old values back if the controller stored something else.
    fn write(&self, bank: u8, at: usize, data: &[u8], len: Option<usize>) -> Res<()> {
        let size = len.unwrap_or(data.len()); let mut want = data.to_vec(); want.resize(size, 0);
        let old = self.read(bank, at, size)?; if old == want { return Ok(()); }
        let r = self.put(bank, at, data, len).and_then(|_| self.read(bank, at, size));
        if r.as_ref().is_ok_and(|now| *now == want) { return Ok(()); }
        let back = self.put(bank, at, &old, None).and_then(|_| self.read(bank, at, size)).is_ok_and(|now| now == old);
        Err(match (r, back) { (Err(e), _) => e, (_, true) => "The controller did not keep the change. The old value was restored.".into(), _ => "The controller did not keep the change. Check this setting in GameSir Nexus.".into() })
    }
}
impl G7 {
    fn line(&self) -> Res<Line> {
        let mut l = Line { talk: (self.open)()?, profile: 0, battery: None };
        for _ in 0..3 { l.beat()?; }
        for _ in 0..4 {
            l.talk.send(0x0F, &[0x0B])?; let mut b = None;
            let p = l.hear(300, |d| { if d[0] == 0xE0 && d.len() > 29 { b = Some(Battery { level: d[29].min(100) as i64, charging: d[28] == 1 }); } (d[0] == 0x0C && d.len() > 1 && (1..=4).contains(&d[1])).then(|| d[1]) })?;
            l.battery = b.or(l.battery); if let Some(p) = p { l.profile = p; return Ok(l); }
        }
        Err(SILENT.into())
    }
    fn load(&self) -> Res<(Line, Vec<u8>)> {
        let l = self.line()?; let b = l.read(l.profile, 0, SIZE)?;
        // Values that make no sense mean another layout. Then nothing is shown or written.
        if PERCENT.iter().any(|p| b[p.3] > 100) || b[0x30] > 4 || BUTTONS.iter().any(|x| b[x.1] > 1) { return Err("This controller stores its settings in a way Koannecta does not know.".into()); }
        Ok((l, b))
    }
}
fn pick(v: &Value, n: usize) -> Res<usize> { within(v, 0, n as i64 - 1).map(|i| i as usize) }
impl Driver for G7 {
    fn info(&self) -> &Info { &self.info }
    /// Known from the last time a page was read. A controller is never disturbed in the background, because a game may be using it.
    fn battery(&mut self) -> Option<Battery> { self.info.battery.clone() }
    fn settings(&mut self) -> Vec<Setting> {
        let Ok((l, b)) = self.load() else { return vec![] }; if l.battery.is_some() { self.info.battery = l.battery.clone(); }
        let on = |v: Vec<Opt>| Kind::Choice { options: v }; let names = |v: &[&str]| v.iter().enumerate().map(|(i, n)| opt(i as i64, *n)).collect::<Vec<_>>();
        let percent = |r: std::ops::Range<usize>| PERCENT[r].iter().map(|p| { let s = Setting::new(p.0, p.1, p.2, Kind::Range { min: 0, max: 100, step: 1, unit: "%" }, b[p.3] as i64); if p.0.ends_with("anti") { s.help("Skips the first part of the range, for games with a large dead zone of their own.") } else { s } }).collect::<Vec<_>>();
        let toggles = |g: &str| TOGGLES.iter().filter(|t| t.2 == g).map(|t| Setting::new(t.0, t.1, t.2, Kind::Toggle, b[t.3] != 0)).collect::<Vec<_>>();
        // A curve drawn in GameSir's app stays selectable, so it is not lost by accident.
        let curves = |g: &str| CURVE_AT.iter().filter(|c| c.2 == g).map(|c| { let mut n: Vec<Opt> = names(&CURVES.map(|c| c.0)); let now = b[c.3] as i64; if now > 2 { n.push(opt(now, "Custom, set in another app")); } Setting::new(c.0, c.1, c.2, on(n), now) }).collect::<Vec<_>>();
        let mut now = serde_json::Map::new();
        for (n, a) in BUTTONS { if b[a] == 1 { now.insert(n.into(), json!(format!("pad:{}", b[a + 1]))); } }
        let mut v = vec![Setting::new("buttons", "Button actions", "Buttons", Kind::Buttons { buttons: BUTTONS.iter().map(|x| opt(x.0, x.0)).collect(), actions: vec![("Controller".into(), TARGETS.iter().map(|t| opt(format!("pad:{}", t.1), t.0)).collect())] }, Value::Object(now)).help(PROFILE[l.profile as usize - 1])];
        v.extend(toggles("Buttons")); v.extend(percent(0..8)); v.extend(curves("Sticks")); v.extend(toggles("Sticks"));
        v.extend(percent(8..16)); v.extend(curves("Triggers"));
        for (id, label, a) in HAIR_AT { v.push(Setting::new(id, label, "Triggers", on(names(&HAIR.map(|h| h.0))), HAIR.iter().position(|h| h.1[0] == b[a]).unwrap_or(0) as i64).help("Adaptive reacts as soon as the trigger changes direction.")); }
        v.extend(percent(16..20));
        if let Ok(d) = l.read(DOCK, DOCK_AT, 4) { if d[0] <= 1 && d[3] <= 100 {
            let mut t = vec![1u8, 5, 10, 20]; if d[1] > 0 && !t.contains(&d[1]) { t.push(d[1]); t.sort(); }
            if d[1] > 0 { v.push(Setting::new("sleep", "Turn off when not used for", "Power", on(t.iter().map(|m| opt(*m as i64, format!("{m} min"))).collect()), d[1] as i64)); }
            v.push(Setting::new("dock_auto", "Turn on and off with the charging dock", "Power", Kind::Toggle, d[0] == 1)); v.push(Setting::new("dock_light", "Charging dock light", "Power", Kind::Range { min: 0, max: 100, step: 1, unit: "%" }, d[3] as i64));
        } }
        v
    }
    fn set(&mut self, id: &str, v: &Value) -> Res<()> {
        let (l, b) = self.load()?; let bank = l.profile;
        if let Some((id, _, _, a, tail)) = PERCENT.iter().find(|p| p.0 == id) {
            let n = within(v, 0, 100)? as u8;
            let pair = if id.ends_with("min") { Some((n, b[a + 1])) } else if id.ends_with("max") { Some((b[a - 1], n)) } else if id.ends_with("anti") { Some((n, b[a + 1])) } else if id.ends_with("top") { Some((b[a - 1], n)) } else { None };
            if pair.is_some_and(|(low, high)| low >= high) { return Err("The start has to be lower than the end.".into()); }
            // These are stored together with the settings after them, which are sent again as they are.
            let mut d = b[*a..a + 1 + tail].to_vec(); d[0] = n; return l.write(bank, *a, &d, None);
        }
        if let Some(t) = TOGGLES.iter().find(|t| t.0 == id) { return l.write(bank, t.3, &[flag(v)? as u8], None); }
        if let Some(c) = CURVE_AT.iter().find(|c| c.0 == id) { if int(v)? == b[c.3] as i64 { return Ok(()); } return l.write(bank, c.3, &CURVES[pick(v, 3)?].1, None); }
        if let Some(h) = HAIR_AT.iter().find(|h| h.0 == id) { return l.write(bank, h.2, HAIR[pick(v, 3)?].1, None); }
        match id {
            "buttons" => {
                let want = v.as_object().ok_or("A list of buttons was expected.")?; let mut todo = vec![];
                for (n, a) in BUTTONS {
                    let now = (b[a] == 1).then(|| b[a + 1]);
                    let new = match want.get(n).and_then(|x| x.as_str()) { None => None, Some(s) => Some(s.strip_prefix("pad:").and_then(|c| c.parse::<u8>().ok()).ok_or("Unknown action.")?) };
                    if new == now { continue; }
                    if new.is_some_and(|c| !TARGETS.iter().any(|t| t.1 == c)) { return Err("Unknown action.".into()); }
                    todo.push((a, new));
                }
                for (a, new) in todo { match new {
                    // Also clears the extra keys of a combination made in GameSir's app.
                    Some(c) if b[a + 2..a + 4] != [0, 0] => l.write(bank, a, &[1, c, 0, 0], None)?, Some(c) => l.write(bank, a, &[1, c], None)?,
                    None => l.write(bank, a, &[0], Some(2))?,
                } }
                Ok(())
            }
            "sleep" => l.write(DOCK, DOCK_AT + 1, &[within(v, 1, 60)? as u8], None),
            "dock_auto" => l.write(DOCK, DOCK_AT, &[flag(v)? as u8], None),
            "dock_light" => l.write(DOCK, DOCK_AT + 3, &[within(v, 0, 100)? as u8], None),
            _ => Err("This controller does not have that setting.".into()),
        }
    }
}
