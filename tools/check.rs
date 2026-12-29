//! Command-line look at the same devices the app sees. Changes nothing.
//! `check` lists devices and settings. `--lights` also asks OpenRGB, `--drivers` scans for drivers and brand apps.
use std::sync::Arc;
use koannecta::{drivers::*, hid::*, model::Driver, openrgb, windows};
fn show(d: &mut dyn Driver) {
    let i = d.info().clone();
    println!("{} {} [{}] {:04X}:{:04X} {} {}", i.brand, i.name, i.kind, i.vid, i.pid, i.via, i.battery.map(|b| format!("{}%", b.level)).unwrap_or_default());
    for s in d.settings() { println!("    {} = {}", s.id, s.value); }
}
fn main() {
    let mut bus = Usb::new().expect("USB");
    let all = groups(bus.list());
    println!("{} USB input devices", all.len());
    for g in &all { match open(&mut bus, g) { Got::Drivers(v) => for mut d in v { show(&mut *d) }, Got::Silent(mut d) => show(&mut *d), Got::Nothing => {} } }
    #[cfg(windows)]
    { for mut d in windows::displays() { show(&mut d); } for mut d in windows::devices(Arc::new(windows::Win)) { show(&mut d); } }
    #[cfg(not(windows))]
    { let _ = Arc::new(0); let _ = windows::front(); }
    #[cfg(windows)]
    if std::env::args().any(|a| a == "--drivers") {
        println!("Brand apps: {:?}", koannecta::software::list(&koannecta::software::Pc, &serde_json::Value::Null));
        println!("Windows open: {:?}", windows::programs());
        let v = koannecta::updates::digest(serde_json::from_str(&windows::script(koannecta::updates::SCAN).unwrap()).expect("scan result"), serde_json::Value::Null);
        println!("Drivers: {} installed, {} offered, {} problems, error '{}'\n{} {} {}", v["installed"].as_array().map_or(0, |a| a.len()), v["updates"].as_array().map_or(0, |a| a.len()), v["problems"].as_array().map_or(0, |a| a.len()), v["error"].as_str().unwrap_or(""), v["board"], v["gpus"], v["links"]);
    }
    // `--maker ASUS "TUF GAMING B650-PLUS WIFI"` shows what the maker offers for a board.
    #[cfg(windows)]
    if let [maker, board] = &std::env::args().skip_while(|a| a != "--maker").skip(1).collect::<Vec<_>>()[..] {
        let v: serde_json::Value = serde_json::from_str(&windows::script(&koannecta::makers::script(maker, board).expect("maker")).unwrap()).expect("maker answer");
        for f in v["files"].as_array().unwrap() { println!("    {} | {} | {} | {:?}", f["group"], f["title"], f["version"], koannecta::makers::address(f["url"].as_str().unwrap_or(""))); }
        println!("Maker: {} drivers, newest BIOS {}", v["files"].as_array().map_or(0, |a| a.len()), v["bios"][0]["version"]);
    }
    if std::env::args().any(|a| a == "--lights") { match openrgb::devices(openrgb::PORT) { Ok(v) => { println!("OpenRGB answered with {} devices", v.len()); for mut d in v { show(&mut d); } } Err(e) => { eprintln!("{e}"); std::process::exit(1) } } }
}
