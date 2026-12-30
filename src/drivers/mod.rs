//! Picks the right driver for each USB device.
pub mod asus;
pub mod gamesir;
mod asus_models;
pub mod hidpp;
mod onboard;
pub use onboard::crc;
pub mod razer;
pub mod steelseries;
pub mod via;
use crate::{brands, hid::*, model::*};
use serde_json::Value;

/// A device that was recognised but has no driver, or whose driver got no answer.
pub struct Known(pub Info);
impl Driver for Known {
    fn info(&self) -> &Info { &self.0 }
    fn settings(&mut self) -> Vec<Setting> { vec![] }
    fn set(&mut self, _: &str, _: &Value) -> Res<()> { Err("This device has no settings Koannecta can change.".into()) }
}

/// Not real hardware: the pretend keyboard and mouse G HUB types with, and controllers made by Steam or remapping tools.
const PRETEND: [(u16, u16); 5] = [(0x046D, 0xC231), (0x046D, 0xC232), (0x28DE, 0x11FF), (0x1234, 0xBEAD), (0x28DE, 0x1102)];
pub type Group = Vec<Found>;
/// One physical device shows up as several USB entries.
pub fn groups(all: Vec<Found>) -> Vec<Group> {
    let mut v: Vec<Group> = vec![];
    for f in all.into_iter().filter(|f| !PRETEND.contains(&(f.vid, f.pid))) { match v.iter_mut().find(|g| (g[0].vid, g[0].pid, &g[0].serial) == (f.vid, f.pid, &f.serial)) { Some(g) => g.push(f), None => v.push(vec![f]) } }
    for g in &mut v { g.sort_by(|a, b| (a.interface, &a.path).cmp(&(b.interface, &b.path))); }
    v
}
pub fn kind(g: &Group) -> &'static str {
    let name = g[0].product.to_lowercase();
    if name.contains("receiver") || name.contains("dongle") { return "receiver"; }
    if name.contains("keyboard") { return "keyboard"; } if name.contains("mouse") { return "mouse"; } if name.contains("headset") || name.contains("headphone") { return "headset"; }
    // Mice often add a keyboard for their extra buttons, and the other way round. The first entry is the real one.
    g.iter().find_map(|f| match (f.page, f.usage) { (1, 2) => Some("mouse"), (1, 6) => Some("keyboard"), (1, 4) | (1, 5) => Some("controller"), _ => None }).unwrap_or("other")
}
pub enum Got { Drivers(Vec<Box<dyn Driver>>), /// Asleep, off, or held by another app. Worth asking again later.
    Silent(Box<dyn Driver>), Nothing }

pub fn open(bus: &mut dyn Bus, g: &Group) -> Got {
    let f = &g[0]; let k = kind(g);
    let mut tried = false;
    let vendor_first = || { let mut v: Vec<&Found> = g.iter().collect(); v.sort_by_key(|f| f.page < 0xFF00); v };
    match f.vid {
        0x046D => for f in g.iter().filter(|f| (f.page == 0xFF00 && f.usage == 2) || (f.page == 0xFF43 && f.usage & 0xFF == 2)) {
            if let Ok(p) = bus.open(f) { tried = true; let v = hidpp::probe(p, f.pid, &f.product); if !v.is_empty() { return Got::Drivers(v.into_iter().map(|d| Box::new(d) as _).collect()); } }
        },
        0x1532 => for f in g { if let Ok(p) = bus.open(f) { tried = true; if let Some(d) = razer::probe(p, f.pid, &f.product, if k == "receiver" { "mouse" } else { k }) { return Got::Drivers(vec![Box::new(d)]); } } },
        0x1038 => if let Some((_, m)) = steelseries::model(f.pid) {
            for f in vendor_first().into_iter().filter(|f| f.interface == m.interface || f.interface < 0) { if let Ok(p) = bus.open(f) { tried = true; if let Some(d) = steelseries::open(p, f.pid) { return Got::Drivers(vec![Box::new(d)]); } } }
        },
        0x0B05 => for f in vendor_first().into_iter().filter(|f| f.page >= 0xFF00) { if let Ok(p) = bus.open(f) { tried = true; if let Some(d) = asus::probe(p, f.pid) { return Got::Drivers(vec![Box::new(d)]); } } },
        0x045E | gamesir::VID if k == "controller" => {
            // Windows gives every Xbox-licensed controller this one number. Bluetooth ones have their own, and no such line.
            let all: Vec<_> = if f.vid == 0x045E && f.pid != 0x02FF || gamesir::PLAIN.contains(&f.pid) { vec![] } else { bus.pads() }; let mine = |p: &crate::gip::Pad| f.serial.len() > 4 && format!("{:016x}", p.id).contains(&f.serial.to_lowercase());
            let one = all.iter().any(|p| mine(&p.0)); let mut v: Vec<Box<dyn Driver>> = vec![]; let mut quiet = None;
            for (p, open) in all.into_iter().filter(|p| !one || mine(&p.0)) {
                if gamesir::known(&p) {
                    let (d, ok) = gamesir::probe(&p, open);
                    if ok { v.push(Box::new(d)); } else { quiet = Some(Known(Info { note: "This controller did not answer. Press a button on it, and close GameSir Nexus if it is open.".into(), via: "", ..d.info().clone() })); }
                } else if let (b, true) = (brands::name(p.vid), p.vid != 0x045E) {
                    let name = crate::catalog::find(p.vid, p.pid).map_or(format!("Controller {:04X}", p.pid), |l| l.2.into());
                    v.push(Box::new(Known(Info { key: format!("usb:{:04x}:{:04x}", p.vid, p.pid), name, brand: b.into(), kind: "controller", vid: p.vid, pid: p.pid, firmware: p.firmware, ..Default::default() })));
                }
            }
            if let Some(d) = quiet { if v.is_empty() { return Got::Silent(Box::new(d)); } v.push(Box::new(d)); }
            if !v.is_empty() { return Got::Drivers(v); }
        }
        _ => {}
    }
    if let Some(f) = g.iter().find(|f| f.page == 0xFF60 && f.usage == 0x61) {
        if let Ok(p) = bus.open(f) { tried = true; if let Some(d) = via::probe(p, f.vid, f.pid, &f.maker, &f.product) { return Got::Drivers(vec![Box::new(d)]); } }
    }
    let brand = brands::name(f.vid);
    if k == "other" && brand.is_empty() || f.vid == 0 { return Got::Nothing; }
    let listed = crate::catalog::find(f.vid, f.pid);
    let k = if k == "other" { listed.map_or(k, |l| match l.1 { "accessory" | "cooling" | "memory" => k, t => t }) } else { k };
    let name = if let (true, Some(l)) = (f.product.is_empty(), listed) { l.2.to_string() } else if f.product.is_empty() { format!("{} {:04X}", match k { "mouse" => "Mouse", "keyboard" => "Keyboard", "controller" => "Controller", _ => "Device" }, f.pid) } else { f.product.clone() };
    // ASUS motherboards list their light controller as a USB device of its own.
    let board = f.vid == 0x0B05 && name.to_lowercase().contains("aura");
    let (k, name) = if board { ("board", "Motherboard lights".to_string()) } else { (k, name) };
    let maker = if brand.is_empty() { f.maker.clone() } else { brand.to_string() };
    let name = name.strip_prefix(&format!("{maker} ")).map(String::from).unwrap_or(name);
    let own = matches!(f.vid, 0x046D | 0x1532) && tried;
    let note = if own { "This device did not answer. Turn it on, and close the brand's own software if it is open." } else if f.vid == gamesir::VID && gamesir::PLAIN.contains(&f.pid) { gamesir::PLAIN_NOTE } else { "" };
    let d = Box::new(Known(Info { key: format!("usb:{:04x}:{:04x}", f.vid, f.pid), name, brand: maker, kind: k, vid: f.vid, pid: f.pid, note: note.into(), ..Default::default() }));
    if own { Got::Silent(d) } else { Got::Drivers(vec![d]) }
}
