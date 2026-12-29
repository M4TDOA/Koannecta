//! Lighting for everything OpenRGB supports. OpenRGB runs as a separate program and is controlled over its network interface.
use crate::model::*;
use serde_json::Value;
use std::{io::{Read, Write}, net::{SocketAddr, TcpStream}, sync::{Arc, Mutex}, time::Duration};

pub const PORT: u16 = 6742;
const VERSION: u32 = 4;
const SPEED: u32 = 1; const DIRECTIONS: u32 = 0b1110; const BRIGHT: u32 = 16; const PER_LED: u32 = 32; const OWN_COLOR: u32 = 64; const RANDOM: u32 = 128;
const KINDS: [&str; 19] = ["motherboard", "memory", "graphics card", "cooler", "LED strip", "keyboard", "mouse", "mouse mat", "headset", "headset stand", "controller", "light", "speaker", "virtual", "storage", "case", "microphone", "accessory", "keypad"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mode { pub name: String, value: i32, flags: u32, speed_min: u32, speed_max: u32, bright_min: u32, bright_max: u32, colors_min: u32, colors_max: u32, speed: u32, bright: u32, direction: u32, color_mode: u32, colors: Vec<[u8; 3]> }
#[derive(Clone, Debug, Default)]
pub struct Zone { pub name: String, min: u32, pub max: u32, pub leds: usize }
impl Zone { /// A header that something can be plugged into. The board cannot tell what, or how many lights it has.
    fn header(&self) -> bool { self.max > self.min } }
/// Enough for a pump and several fans on one header. Lights that are not there are simply ignored.
const GUESS: u32 = 120;
#[derive(Clone, Debug, Default)]
pub struct Controller { pub name: String, pub vendor: String, pub serial: String, pub location: String, pub kind: i32, pub modes: Vec<Mode>, pub active: usize, pub zones: Vec<Zone>, pub colors: Vec<[u8; 3]> }

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Res<&'a [u8]> { if n > self.0.len() { return Err("OpenRGB sent an incomplete answer.".into()); } let (a, b) = self.0.split_at(n); self.0 = b; Ok(a) }
    fn u16(&mut self) -> Res<usize> { Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()) as usize) }
    fn u32(&mut self) -> Res<u32> { Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap())) }
    fn text(&mut self) -> Res<String> { let n = self.u16()?; Ok(String::from_utf8_lossy(self.take(n)?).trim_end_matches('\0').trim().to_string()) }
    fn colors(&mut self) -> Res<Vec<[u8; 3]>> { let n = self.u16()?; Ok(self.take(n * 4)?.chunks(4).map(|c| [c[0], c[1], c[2]]).collect()) }
}
fn parse(data: &[u8], ver: u32) -> Res<Controller> {
    let mut r = Reader(data);
    r.u32()?;
    let mut c = Controller { kind: r.u32()? as i32, name: r.text()?, ..Default::default() };
    if ver >= 1 { c.vendor = r.text()?; }
    r.text()?; r.text()?; // description, version
    c.serial = r.text()?; c.location = r.text()?;
    let modes = r.u16()?;
    c.active = r.u32()? as usize;
    for _ in 0..modes {
        let mut m = Mode { name: r.text()?, value: r.u32()? as i32, flags: r.u32()?, speed_min: r.u32()?, speed_max: r.u32()?, ..Default::default() };
        if ver >= 3 { m.bright_min = r.u32()?; m.bright_max = r.u32()?; }
        m.colors_min = r.u32()?; m.colors_max = r.u32()?; m.speed = r.u32()?;
        if ver >= 3 { m.bright = r.u32()?; }
        m.direction = r.u32()?; m.color_mode = r.u32()?; m.colors = r.colors()?;
        c.modes.push(m);
    }
    for _ in 0..r.u16()? {
        let name = r.text()?; r.u32()?; let (min, max) = (r.u32()?, r.u32()?); let leds = r.u32()? as usize;
        let map = r.u16()?; r.take(map)?;
        if ver >= 4 { for _ in 0..r.u16()? { r.text()?; r.take(12)?; } }
        c.zones.push(Zone { name, min, max, leds });
    }
    for _ in 0..r.u16()? { r.text()?; r.u32()?; }
    c.colors = r.colors()?;
    Ok(c)
}
fn text_out(s: &str) -> Vec<u8> { let mut v = ((s.len() + 1) as u16).to_le_bytes().to_vec(); v.extend(s.as_bytes()); v.push(0); v }
fn colors_out(c: &[[u8; 3]]) -> Vec<u8> { let mut v = (c.len() as u16).to_le_bytes().to_vec(); for c in c { v.extend([c[0], c[1], c[2], 0]); } v }
fn sized(body: Vec<u8>) -> Vec<u8> { let mut v = (body.len() as u32 + 4).to_le_bytes().to_vec(); v.extend(body); v }
fn mode_out(m: &Mode, index: usize, ver: u32) -> Vec<u8> {
    let mut v = (index as i32).to_le_bytes().to_vec();
    v.extend(text_out(&m.name)); v.extend(m.value.to_le_bytes());
    let mut n = vec![m.flags, m.speed_min, m.speed_max];
    if ver >= 3 { n.extend([m.bright_min, m.bright_max]); }
    n.extend([m.colors_min, m.colors_max, m.speed]);
    if ver >= 3 { n.push(m.bright); }
    n.extend([m.direction, m.color_mode]);
    for x in n { v.extend(x.to_le_bytes()); }
    v.extend(colors_out(&m.colors));
    sized(v)
}

pub struct Client { s: TcpStream, ver: u32 }
impl Client {
    pub fn connect(port: u16) -> Res<Client> {
        let s = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_millis(400)).map_err(|_| "OpenRGB is not running.")?;
        let _ = s.set_nodelay(true);
        let _ = s.set_read_timeout(Some(Duration::from_secs(5))); let _ = s.set_write_timeout(Some(Duration::from_secs(5)));
        let mut c = Client { s, ver: 0 };
        c.send(0, 40, &VERSION.to_le_bytes())?;
        c.ver = Reader(&c.wait(40)?).u32()?.min(VERSION);
        c.send(0, 50, b"Koannecta\0")?;
        Ok(c)
    }
    fn send(&mut self, dev: u32, id: u32, data: &[u8]) -> Res<()> {
        let mut m = b"ORGB".to_vec();
        for x in [dev, id, data.len() as u32] { m.extend(x.to_le_bytes()); }
        m.extend(data);
        self.s.write_all(&m).map_err(|_| "The connection to OpenRGB was lost.".into())
    }
    /// Other packets can arrive in between, such as "the device list changed".
    fn wait(&mut self, id: u32) -> Res<Vec<u8>> {
        let lost = |_| "OpenRGB did not answer.".to_string();
        for _ in 0..64 {
            let mut h = [0u8; 16]; self.s.read_exact(&mut h).map_err(lost)?;
            if &h[..4] != b"ORGB" { return Err("Another program is using OpenRGB's port.".into()); }
            let got = u32::from_le_bytes(h[8..12].try_into().unwrap()); let n = u32::from_le_bytes(h[12..].try_into().unwrap()) as usize;
            if n > 16 << 20 { return Err("OpenRGB sent an invalid answer.".into()); }
            let mut d = vec![0; n]; self.s.read_exact(&mut d).map_err(lost)?;
            if got == id { return Ok(d); }
        }
        Err("OpenRGB did not answer.".into())
    }
    pub fn count(&mut self) -> Res<u32> { self.send(0, 0, &[])?; Reader(&self.wait(0)?).u32() }
    pub fn controller(&mut self, i: u32) -> Res<Controller> { let v = self.ver; self.send(i, 1, &v.to_le_bytes())?; parse(&self.wait(1)?, v) }
    fn resize(&mut self, i: u32, zone: usize, leds: u32) -> Res<()> { let mut d = (zone as i32).to_le_bytes().to_vec(); d.extend((leds as i32).to_le_bytes()); self.send(i, 1000, &d) }
    fn set_mode(&mut self, i: u32, c: &Controller, m: usize) -> Res<()> { let d = mode_out(&c.modes[m], m, self.ver); self.send(i, 1101, &d) }
    fn set_colors(&mut self, i: u32, c: &[[u8; 3]]) -> Res<()> { self.send(i, 1050, &sized(colors_out(c))) }
}

/// One lit device. It behaves like any other device, so profiles and pages need nothing special.
pub struct Lit { link: Arc<Mutex<Client>>, index: u32, info: Info }
pub fn devices(port: u16) -> Res<Vec<Lit>> {
    let mut c = Client::connect(port)?;
    let all: Vec<Controller> = (0..c.count()?.min(256)).map(|i| c.controller(i)).collect::<Res<_>>()?;
    let link = Arc::new(Mutex::new(c));
    let mut seen = std::collections::HashMap::<String, u32>::new();
    Ok(all.into_iter().enumerate().map(|(i, c)| {
        let base = format!("rgb:{}:{}", c.name.to_lowercase().replace(' ', "-"), c.serial.to_lowercase());
        let n = seen.entry(base.clone()).or_insert(0); *n += 1;
        let id = |t: &str| { let l = c.location.to_lowercase(); l.find(t).and_then(|p| u16::from_str_radix(l.get(p + 4..p + 8)?, 16).ok()).unwrap_or(0) };
        Lit { link: link.clone(), index: i as u32, info: Info { key: if *n > 1 { format!("{base}#{n}") } else { base }, vid: id("vid_"), pid: id("pid_"), name: c.name, brand: c.vendor, kind: "lighting", via: "OpenRGB", note: KINDS.get(c.kind as usize).unwrap_or(&"device").to_string(), ..Default::default() } }
    }).collect())
}
fn pct(v: u32, lo: u32, hi: u32) -> i64 { let (lo, hi, v) = (lo as i64, hi as i64, v as i64); if hi == lo { 100 } else { ((v - lo) * 100 / (hi - lo)).clamp(0, 100) } }
fn unpct(p: i64, lo: u32, hi: u32) -> u32 { (lo as i64 + (hi as i64 - lo as i64) * p / 100) as u32 }
impl Lit {
    fn read(&self) -> Res<Controller> { self.link.lock().unwrap().controller(self.index) }
    /// Sets how many lights a header has. New lights start in the color of the rest, so nothing goes dark.
    fn resize(&mut self, zone: usize, leds: u32) -> Res<()> {
        let old = self.read()?; let z = old.zones.get(zone).filter(|z| z.header()).ok_or("This is not a header.")?;
        if leds < z.min || leds > z.max { return Err(format!("This header takes {} to {} lights.", z.min, z.max)); }
        let from: usize = old.zones[..zone].iter().map(|z| z.leds).sum(); let had = z.leds;
        let base = old.colors.iter().find(|c| **c != [0; 3]).copied().unwrap_or([255; 3]);
        let mut l = self.link.lock().unwrap(); l.resize(self.index, zone, leds)?;
        let mut new = l.controller(self.index)?;
        if new.zones.get(zone).map(|z| z.leds) != Some(leds as usize) { return Err("OpenRGB did not accept the number of lights.".into()); }
        if new.modes.get(new.active).is_some_and(|m| m.flags & PER_LED != 0) {
            let total = new.colors.len(); let keep = had.min(leds as usize);
            for (i, c) in new.colors.iter_mut().enumerate() {
                *c = if i < from + keep { old.colors.get(i).copied() } else if i < from + leds as usize { None } else { old.colors.get(i + had - leds as usize).copied() }.unwrap_or(base);
            }
            if total > 0 { l.set_colors(self.index, &new.colors)?; }
        }
        Ok(())
    }
    /// OpenRGB starts headers with no lights, so what is plugged in stays dark or keeps its own effect. `known` are those with a chosen size.
    pub fn wake(&mut self, known: &dyn Fn(&str) -> bool) {
        let Ok(c) = self.read() else { return };
        for (i, z) in c.zones.iter().enumerate() { if z.header() && z.leds == 0 && !known(&format!("size{i}")) { let _ = self.resize(i, z.max.min(GUESS)); } }
    }
    /// Flashes one header three times, to see what is plugged into it.
    pub fn flash(&mut self, zone: usize) -> Res<()> {
        let c = self.read()?; let z = c.zones.get(zone).filter(|z| z.leds > 0).ok_or("Set the number of lights first.")?;
        let direct = c.modes.iter().position(|m| m.flags & PER_LED != 0).ok_or("This device cannot flash its lights.")?;
        let from: usize = c.zones[..zone].iter().map(|z| z.leds).sum(); let range = from..(from + z.leds).min(c.colors.len());
        if c.active != direct { self.link.lock().unwrap().set_mode(self.index, &c, direct)?; }
        for i in 0..6 {
            let mut x = vec![[0u8; 3]; c.colors.len()]; if i % 2 == 0 { x[range.clone()].fill([255; 3]); }
            self.link.lock().unwrap().set_colors(self.index, &x)?; std::thread::sleep(Duration::from_millis(450));
        }
        let mut l = self.link.lock().unwrap(); l.set_colors(self.index, &c.colors)?;
        if c.active != direct { l.set_mode(self.index, &c, c.active)?; }
        l.controller(self.index).map(|_| ()) // answered only after the colors are back
    }
}
impl Driver for Lit {
    fn info(&self) -> &Info { &self.info }
    fn settings(&mut self) -> Vec<Setting> {
        let Ok(c) = self.read() else { return vec![] };
        let Some(m) = c.modes.get(c.active) else { return vec![] };
        let mut v = vec![Setting::new("mode", "Effect", "Lighting", Kind::Choice { options: c.modes.iter().map(|m| opt(m.name.clone(), if m.name == "Direct" { "Direct (set by Koannecta)" } else { &m.name })).collect() }, m.name.clone())];
        let color = if m.flags & PER_LED != 0 { c.colors.first() } else if m.flags & OWN_COLOR != 0 { m.colors.first() } else { None };
        if let Some(x) = color { v.push(Setting::new("color", "Color", "Lighting", Kind::Color, hex(x))); }
        if m.flags & PER_LED != 0 && c.zones.len() > 1 {
            let mut at = 0;
            for (i, z) in c.zones.iter().enumerate() { if let (true, Some(x)) = (z.leds > 0, c.colors.get(at)) { v.push(Setting::new(format!("zone{i}"), z.name.clone(), "Zones", Kind::Color, hex(x))); } at += z.leds; }
        }
        for (i, z) in c.zones.iter().enumerate().filter(|z| z.1.header()) { v.push(Setting::new(format!("size{i}"), z.name.clone(), "Headers", Kind::Range { min: z.min as i64, max: z.max as i64, step: 1, unit: "lights" }, z.leds as i64)); }
        if m.flags & SPEED != 0 && m.speed_min != m.speed_max { v.push(Setting::new("speed", "Speed", "Lighting", Kind::Range { min: 0, max: 100, step: 1, unit: "%" }, pct(m.speed, m.speed_min, m.speed_max))); }
        if m.flags & BRIGHT != 0 && m.bright_min != m.bright_max { v.push(Setting::new("brightness", "Brightness", "Lighting", Kind::Range { min: 0, max: 100, step: 1, unit: "%" }, pct(m.bright, m.bright_min, m.bright_max))); }
        if m.flags & RANDOM != 0 && m.flags & (OWN_COLOR | PER_LED) != 0 { v.push(Setting::new("random", "Random colors", "Lighting", Kind::Toggle, m.color_mode == 3)); }
        if m.flags & DIRECTIONS != 0 {
            let options = [("Left", 1), ("Right", 1), ("Up", 2), ("Down", 2), ("Horizontal", 3), ("Vertical", 3)].iter().enumerate().filter(|(_, d)| m.flags >> d.1 & 1 == 1).map(|(i, d)| opt(i as i64, d.0)).collect();
            v.push(Setting::new("direction", "Direction", "Lighting", Kind::Choice { options }, m.direction as i64));
        }
        v.into_iter().map(Setting::volatile).collect()
    }
    fn set(&mut self, id: &str, v: &Value) -> Res<()> {
        if let Some(z) = id.strip_prefix("size").and_then(|n| n.parse().ok()) { let n = within(v, 0, 100_000)?; return self.resize(z, n as u32); }
        let mut c = self.read()?;
        let a = c.active;
        let mut l = self.link.lock().unwrap();
        if id == "mode" {
            let want = text(v)?;
            let i = c.modes.iter().position(|m| m.name == want).ok_or(format!("This device does not have the effect {want}."))?;
            return l.set_mode(self.index, &c, i);
        }
        let zones = c.zones.clone(); let total = c.colors.len();
        let m = c.modes.get_mut(a).ok_or("This device has no effects.")?;
        match id {
            "color" if m.flags & PER_LED != 0 => { let x = rgb(v)?; return l.set_colors(self.index, &vec![x; total]); }
            "color" if m.flags & OWN_COLOR != 0 => { let x = rgb(v)?; if m.colors.is_empty() { m.colors.resize(m.colors_min.max(1) as usize, x); } m.colors.fill(x); m.color_mode = 2; }
            "speed" => m.speed = unpct(within(v, 0, 100)?, m.speed_min, m.speed_max),
            "brightness" => m.bright = unpct(within(v, 0, 100)?, m.bright_min, m.bright_max),
            "random" => m.color_mode = if flag(v)? { 3 } else if m.flags & PER_LED != 0 { 1 } else { 2 },
            "direction" => m.direction = within(v, 0, 5)? as u32,
            _ => {
                let z: usize = id.strip_prefix("zone").and_then(|n| n.parse().ok()).filter(|z| *z < zones.len()).ok_or("This effect does not use that setting.")?;
                let (x, from) = (rgb(v)?, zones[..z].iter().map(|z| z.leds).sum::<usize>());
                let to = (from + zones[z].leds).min(total);
                if from < to { c.colors[from..to].fill(x); }
                return l.set_colors(self.index, &c.colors);
            }
        }
        l.set_mode(self.index, &c, a)
    }
}

/// A small stand-in for the OpenRGB server, for tests and screenshots.
pub mod fake {
    use super::*;
    use std::net::TcpListener;
    pub fn example() -> Vec<Controller> {
        let m = |name: &str, flags, cm| Mode { name: name.into(), flags, speed_min: 0, speed_max: 4, speed: 2, bright_min: 0, bright_max: 100, bright: 100, colors_min: 1, colors_max: 1, color_mode: cm, colors: if flags & OWN_COLOR != 0 { vec![[255, 90, 0]] } else { vec![] }, ..Default::default() };
        let modes = vec![m("Direct", PER_LED, 1), m("Static", OWN_COLOR | BRIGHT, 2), m("Breathing", OWN_COLOR | RANDOM | SPEED | BRIGHT, 2), m("Rainbow Wave", SPEED | BRIGHT | 2, 0)];
        let c = |name: &str, vendor: &str, kind, loc: &str, zones: &[(&str, usize)], x: [u8; 3]| Controller { name: name.into(), vendor: vendor.into(), kind, location: loc.into(), modes: modes.clone(), zones: zones.iter().map(|z| Zone { name: z.0.into(), min: if z.0.starts_with("Aura Add") { 0 } else { z.1 as u32 }, max: if z.0.starts_with("Aura Add") { 120 } else { z.1 as u32 }, leds: z.1 }).collect(), colors: vec![x; zones.iter().map(|z| z.1).sum()], ..Default::default() };
        vec![
            c("Example Motherboard", "Example", 0, "I2C", &[("I/O cover", 8), ("Chipset", 6), ("Aura Addressable 1", 0), ("Aura Addressable 2", 0)], [255, 120, 0]),
            c("Example DDR5 Memory", "Example", 1, "I2C", &[("Memory", 8)], [255, 120, 0]),
            c("Example Graphics Card", "Example", 2, "I2C", &[("Logo", 4)], [255, 120, 0]),
        ]
    }
    fn controller_out(c: &Controller, ver: u32) -> Vec<u8> {
        let mut v = c.kind.to_le_bytes().to_vec();
        for s in [&c.name, &c.vendor, &String::new(), &String::new(), &c.serial, &c.location] { v.extend(text_out(s)); }
        v.extend((c.modes.len() as u16).to_le_bytes()); v.extend((c.active as i32).to_le_bytes());
        for m in &c.modes { v.extend(&mode_out(m, 0, ver)[8..]); }
        v.extend((c.zones.len() as u16).to_le_bytes());
        for z in &c.zones { v.extend(text_out(&z.name)); for x in [1, z.min, z.max, z.leds as u32] { v.extend(x.to_le_bytes()); } v.extend([0, 0]); if ver >= 4 { v.extend([0, 0]); } }
        v.extend((c.colors.len() as u16).to_le_bytes()); for i in 0..c.colors.len() { v.extend(text_out(&format!("LED {i}"))); v.extend([0; 4]); }
        v.extend(colors_out(&c.colors));
        sized(v)
    }
    /// Starts it on a free port, which is returned.
    pub fn start(list: Vec<Controller>) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap(); let port = l.local_addr().unwrap().port();
        let state = Arc::new(Mutex::new(list));
        std::thread::spawn(move || for s in l.incoming().flatten() { let state = state.clone(); std::thread::spawn(move || { let _ = serve(s, state); }); });
        port
    }
    fn serve(mut s: TcpStream, state: Arc<Mutex<Vec<Controller>>>) -> std::io::Result<()> {
        let mut ver = 0;
        loop {
            let mut h = [0u8; 16]; s.read_exact(&mut h)?;
            let n = |i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap());
            let (dev, id) = (n(4) as usize, n(8)); let mut d = vec![0; n(12) as usize]; s.read_exact(&mut d)?;
            let mut all = state.lock().unwrap();
            let reply = match id {
                40 => { ver = u32::from_le_bytes(d[..4].try_into().unwrap()).min(5); 5u32.to_le_bytes().to_vec() }
                0 => (all.len() as u32).to_le_bytes().to_vec(),
                1 => { // something unasked for first, as the real server does
                    let mut m = b"ORGB".to_vec(); for x in [0u32, 100, 0] { m.extend(x.to_le_bytes()); } s.write_all(&m)?;
                    controller_out(&all[dev], ver) }
                1000 => { let n = |i: usize| i32::from_le_bytes(d[i..i + 4].try_into().unwrap()) as usize; let c = &mut all[dev]; let from: usize = c.zones[..n(0)].iter().map(|z| z.leds).sum(); let had = c.zones[n(0)].leds;
                    c.colors.splice(from..from + had, vec![[0; 3]; n(4)]); c.zones[n(0)].leds = n(4); continue }
                1050 => { let mut r = Reader(&d[4..]); all[dev].colors = r.colors().unwrap(); continue }
                1101 => { let i = i32::from_le_bytes(d[4..8].try_into().unwrap()) as usize;
                    // Reuses the reader on the client side of the same layout.
                    let mut fakectl = Controller { modes: vec![Mode::default()], ..Default::default() }.kind.to_le_bytes().to_vec();
                    for _ in 0..6 { fakectl.extend(text_out("")); } fakectl.extend([1, 0, 0, 0, 0, 0]); fakectl.extend(&d[8..]); fakectl.extend([0; 6]);
                    let m = parse(&sized(fakectl), ver).unwrap().modes.remove(0);
                    all[dev].modes[i] = m; all[dev].active = i; continue }
                _ => continue,
            };
            let mut m = b"ORGB".to_vec(); for x in [dev as u32, id, reply.len() as u32] { m.extend(x.to_le_bytes()); } m.extend(reply); s.write_all(&m)?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn talks_to_a_server() {
        let port = fake::start(fake::example());
        let mut d = devices(port).unwrap();
        assert_eq!(d.len(), 3);
        let get = |d: &mut Lit, id: &str| d.settings().into_iter().find(|s| s.id == id).map(|s| s.value);
        let b = &mut d[0];
        b.set("color", &json!("#00ff80")).unwrap();
        assert_eq!(get(b, "color"), Some(json!("#00ff80")));
        // Headers start with no lights. Waking them keeps the color, and a size chosen earlier is respected.
        assert_eq!(get(b, "zone2"), None); b.wake(&|id| id == "size3");
        assert_eq!((get(b, "size2"), get(b, "zone2"), get(b, "size3"), get(b, "zone3")), (Some(json!(120)), Some(json!("#00ff80")), Some(json!(0)), None));
        b.set("zone1", &json!("#0000ff")).unwrap(); b.set("size2", &json!(24)).unwrap(); b.set("size3", &json!(10)).unwrap(); b.set("zone3", &json!("#ff0000")).unwrap(); b.set("size2", &json!(40)).unwrap();
        assert_eq!((get(b, "zone0"), get(b, "zone1"), get(b, "zone2"), get(b, "zone3")), (Some(json!("#00ff80")), Some(json!("#0000ff")), Some(json!("#00ff80")), Some(json!("#ff0000"))));
        assert!(b.set("size0", &json!(5)).is_err() && b.set("size2", &json!(500)).is_err());
        b.flash(2).unwrap(); assert_eq!((get(b, "zone2"), get(b, "zone3")), (Some(json!("#00ff80")), Some(json!("#ff0000"))));
        b.set("mode", &json!("Breathing")).unwrap();
        assert_eq!((get(b, "mode"), get(b, "zone1")), (Some(json!("Breathing")), None));
        b.set("speed", &json!(75)).unwrap(); b.set("color", &json!("#102030")).unwrap(); b.set("random", &json!(true)).unwrap();
        assert_eq!((get(b, "speed"), get(b, "color"), get(b, "random")), (Some(json!(75)), Some(json!("#102030")), Some(json!(true))));
        assert!(b.set("mode", &json!("Nope")).is_err() && b.set("zone9", &json!("#000000")).is_err());
        assert_eq!(get(&mut d[1], "mode"), Some(json!("Direct")));
    }
    #[test]
    fn a_cut_off_answer_is_an_error() { for n in 0..40 { assert!(parse(&vec![1; n], 4).is_err()); } }
    #[test]
    fn closed_port() { assert!(devices(1).is_err()); }
}
