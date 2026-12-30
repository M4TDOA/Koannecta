//! The whole app core against a desk full of simulated devices that speak the real USB formats.
use serde_json::{json, Value};
use std::{path::PathBuf, sync::{atomic::{AtomicU32, Ordering}, Arc}};
use koannecta::{app::App, model::Driver, openrgb, sim::*, software::SimPc, windows};

static N: AtomicU32 = AtomicU32::new(0);
fn dir() -> PathBuf { let d = std::env::temp_dir().join(format!("koannecta-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))); let _ = std::fs::remove_dir_all(&d); d }
fn start(bus: SimBus, dir: PathBuf, port: u16) -> App { start_on(SimPc::default(), bus, dir, port) }
fn start_on(pc: SimPc, bus: SimBus, dir: PathBuf, port: u16) -> App {
    let os = Arc::new(SimOs::default());
    let a = App::new(Box::new(bus), Box::new(move || { let mut v: Vec<Box<dyn Driver>> = vec![Box::new(windows::Display::new("sim", "Sim", Box::new(SimPanel::default())))]; v.extend(windows::devices(os.clone()).into_iter().map(|d| Box::new(d) as Box<dyn Driver>)); v }), Box::new(pc), dir, port, Box::new(|_, _| {}));
    a.scan(false); a
}
fn key(a: &App, part: &str) -> String { let s = a.call("state", &json!({})).unwrap(); s["devices"].as_array().unwrap().iter().find(|d| d["name"].as_str().unwrap().contains(part)).unwrap_or_else(|| panic!("no {part} in {s}"))["key"].as_str().unwrap().into() }
fn read(a: &App, k: &str, id: &str) -> Value { a.call("read", &json!({ "key": k })).unwrap().as_array().unwrap().iter().find(|s| s["id"] == id).map_or(Value::Null, |s| s["value"].clone()) }
fn set(a: &App, k: &str, id: &str, v: Value) { a.call("set", &json!({ "key": k, "id": id, "value": v })).unwrap_or_else(|e| panic!("{k} {id}: {e}")); }

/// Every setting of every device takes a different value and reports it back.
#[test]
fn every_setting_round_trips() {
    let a = start(desk(), dir(), 1); let mut n = 0;
    for part in ["SUPERSTRIKE", "Basilisk", "KERIS", "Keris", "Keychron", "Rival 3", "Sim", "Pointer", "Typing"] {
        if part == "KERIS" { continue; }
        let k = key(&a, part);
        let all = a.call("read", &json!({ "key": k })).unwrap(); assert!(!all.as_array().unwrap().is_empty(), "{part}");
        for s in all.as_array().unwrap() {
            let id = s["id"].as_str().unwrap(); if id == "onboard" || (id == "effect5" || id.starts_with("effect")) { continue; }
            let v = match s["type"].as_str().unwrap() {
                "toggle" => json!(!s["value"].as_bool().unwrap()), "color" => json!("#ff0000"),
                "choice" => s["options"].as_array().unwrap().iter().map(|o| o["value"].clone()).find(|v| *v != s["value"]).unwrap(),
                "range" => if s["value"] == s["max"] { s["min"].clone() } else { s["max"].clone() },
                "stages" => json!({ "stages": [400, 900, 6400], "active": 2 }),
                "buttons" => { let b = s["buttons"].as_array().unwrap().iter().find(|b| ["Back", "Button4", "3"].contains(&b["value"].as_str().unwrap())).unwrap()["value"].as_str().unwrap().to_string(); json!({ b: "key:4" }) }
                t => panic!("{t}"),
            };
            set(&a, &k, id, v.clone()); assert_eq!(read(&a, &k, id), v, "{part} {id}"); n += 1;
        }
    }
    assert!(n > 45, "{n}");
}
#[test]
fn logitech_leaves_mouse_memory_only_when_needed() {
    let a = start(desk(), dir(), 1); let k = key(&a, "SUPERSTRIKE");
    assert_eq!(read(&a, &k, "onboard"), "memory");
    set(&a, &k, "stages", json!({ "stages": [400, 26000], "active": 1 }));
    assert_eq!((read(&a, &k, "onboard"), read(&a, &k, "stages")["active"].clone()), (json!("memory"), json!(1)));
    set(&a, &k, "onboard", json!("software"));
    set(&a, &k, "dpi", json!(3200));
    assert_eq!((read(&a, &k, "dpi"), read(&a, &k, "lod")), (json!(3200), json!(2)));
    for bad in [json!(50), json!(99999), json!("fast")] { assert!(a.call("set", &json!({ "key": k, "id": "dpi", "value": bad })).is_err()); }
}
#[test]
fn settings_return_when_a_device_is_plugged_in_again() {
    let bus = desk(); let a = start(bus.clone(), dir(), 1); let k = key(&a, "SUPERSTRIKE");
    set(&a, &k, "onboard", json!("software")); set(&a, &k, "dpi", json!(1600)); set(&a, &k, "act0", json!(2));
    bus.0.lock().unwrap().remove(0); a.scan(false);
    assert!(a.call("read", &json!({ "key": k })).is_err());
    bus.0.lock().unwrap().push(logitech()); a.scan(false); // factory state: 800 DPI, own memory
    assert_eq!((read(&a, &k, "dpi"), read(&a, &k, "act0")), (json!(1600), json!(2)));
}
#[test]
fn logitech_dpi_range_is_read_across_pages() {
    let a = start(desk(), dir(), 1); let k = key(&a, "SUPERSTRIKE"); set(&a, &k, "onboard", json!("software"));
    let v = a.call("read", &json!({ "key": k })).unwrap(); let d = v.as_array().unwrap().iter().find(|s| s["id"] == "dpi").unwrap().clone();
    assert_eq!((d["min"].clone(), d["max"].clone(), d["step"].clone()), (json!(100), json!(44000), json!(1)));
    for n in [100, 850, 1600, 44000] { set(&a, &k, "dpi", json!(n)); assert_eq!(read(&a, &k, "dpi"), n); }
}
#[test]
fn pretend_devices_are_left_out() { let s = start(desk(), dir(), 1).call("state", &json!({})).unwrap().to_string(); assert!(!s.contains("Virtual") && s.contains("Motherboard lights")); }
#[test]
fn a_mouse_always_keeps_a_left_button() {
    let a = start(desk(), dir(), 1); let k = key(&a, "SUPERSTRIKE");
    assert!(a.call("set", &json!({ "key": k, "id": "buttons", "value": { "0": "disabled" } })).is_err());
    set(&a, &k, "buttons", json!({ "0": "mouse:1", "1": "mouse:0" }));
}
#[test]
fn a_sleeping_device_is_found_later() {
    let bus = desk(); let off = bus.0.lock().unwrap()[1].off.clone(); *off.lock().unwrap() = true;
    let a = start(bus, dir(), 1); let s = a.call("state", &json!({})).unwrap().to_string(); assert!(s.contains("did not answer"));
    *off.lock().unwrap() = false; a.scan(true);
    assert_eq!(read(&a, &key(&a, "Basilisk"), "polling"), 1000);
}
#[test]
fn profiles_switch_with_programs_and_put_things_back() {
    let a = start(desk(), dir(), openrgb::fake::start(openrgb::fake::example())); a.scan_lighting().unwrap();
    let (m, w, l) = (key(&a, "Basilisk"), key(&a, "Pointer"), key(&a, "Example Motherboard"));
    let id = a.call("profile_add", &json!({ "name": "Shooter" })).unwrap();
    a.call("profile_edit", &json!({ "id": id, "apps": ["C:\\Games\\Shooter.EXE"] })).unwrap();
    a.in_front(Some("shooter.exe".into()));
    set(&a, &m, "polling", json!(8000)); set(&a, &w, "accel", json!(false)); set(&a, &l, "mode", json!("Static")); set(&a, &l, "color", json!("#ff0000"));
    a.in_front(Some("explorer.exe".into()));
    assert_eq!((read(&a, &m, "polling"), read(&a, &w, "accel"), read(&a, &l, "mode")), (json!(1000), json!(true), json!("Direct")));
    a.in_front(Some("shooter.exe".into()));
    assert_eq!((read(&a, &m, "polling"), read(&a, &w, "accel"), read(&a, &l, "color")), (json!(8000), json!(false), json!("#ff0000")));
    a.call("profile_remove", &json!({ "id": id })).unwrap();
    assert_eq!(read(&a, &m, "polling"), 1000);
    assert!(a.call("profile_remove", &json!({ "id": 0 })).is_err());
}
#[test]
fn one_program_belongs_to_one_profile() {
    let a = start(SimBus::default(), dir(), 1);
    let (x, y) = (a.call("profile_add", &json!({ "name": "A" })).unwrap(), a.call("profile_add", &json!({ "name": "B" })).unwrap());
    a.call("profile_edit", &json!({ "id": x, "apps": ["a.exe"] })).unwrap();
    assert!(a.call("profile_edit", &json!({ "id": y, "apps": ["A.exe"] })).is_err());
    assert!(a.call("profile_edit", &json!({ "id": 0, "apps": ["b.exe"] })).is_err());
    assert!(a.call("profile_add", &json!({ "name": "  " })).is_err());
}
#[test]
fn steelseries_values_are_remembered_and_not_sent_twice() {
    let d = dir(); let bus = desk(); let a = start(bus.clone(), d.clone(), 1); let k = key(&a, "Rival 3");
    let log = bus.0.lock().unwrap()[3].log.clone();
    set(&a, &k, "polling", json!(500));
    assert_eq!(*log.lock().unwrap(), vec![vec![0, 4, 0, 2], vec![0, 9, 0]]);
    let b = start(bus.clone(), d, 1);
    assert_eq!(read(&b, &k, "polling"), 500); assert_eq!(log.lock().unwrap().len(), 2);
}
#[test]
fn a_damaged_file_does_not_stop_the_app() {
    let d = dir(); std::fs::create_dir_all(&d).unwrap(); std::fs::write(d.join("settings.json"), "{oops").unwrap();
    let a = start(desk(), d.clone(), 1); assert_eq!(a.call("state", &json!({})).unwrap()["profiles"][0]["name"], "Default"); assert!(d.join("settings.damaged.json").exists());
}
#[test]
fn all_lights_at_once() {
    let a = start(desk(), dir(), openrgb::fake::start(openrgb::fake::example()));
    assert!(a.call("light_all", &json!({ "color": "#123456" })).is_err());
    a.scan_lighting().unwrap();
    assert_eq!(a.call("light_all", &json!({ "color": "#123456" })).unwrap(), 3);
    assert_eq!(read(&a, &key(&a, "Memory"), "color"), "#123456");
    let b = key(&a, "Example Motherboard"); assert_eq!((read(&a, &b, "size2"), read(&a, &b, "zone2")), (json!(120), json!("#123456")));
}
#[test]
fn the_report_has_no_serial_number() {
    let a = start(desk(), dir(), 1); let r = a.call("report", &json!({ "key": key(&a, "Basilisk") })).unwrap(); let r = r.as_str().unwrap();
    assert!(r.contains("1532:00CB") && r.contains("usage 0001:0002") && !r.contains("SIM000001"));
}

#[test]
fn brand_apps_can_be_paused_for_or_closed() {
    let a = start_on(SimPc::example(), desk(), dir(), 1); let (m, r) = (key(&a, "SUPERSTRIKE"), key(&a, "Basilisk"));
    let s = a.call("state", &json!({})).unwrap(); assert_eq!(s["devices"].as_array().unwrap().iter().find(|d| d["key"] == json!(m)).unwrap()["rival"]["name"], "Logitech G HUB");
    a.call("prefs", &json!({ "prefs": { "conflict": "pause" } })).unwrap();
    assert!(a.call("set", &json!({ "key": m, "id": "act0", "value": 3 })).unwrap_err().contains("G HUB"));
    set(&a, &r, "polling", json!(4000));
    a.call("software_close", &json!({ "id": "logitech" })).unwrap();
    set(&a, &m, "act0", json!(3));
    assert!(a.call("state", &json!({})).unwrap()["devices"].to_string().contains("\"rival\":null"));
}
#[test]
fn close_policy_acts_when_an_app_appears() {
    let a = start_on(SimPc::example(), desk(), dir(), 1);
    a.call("prefs", &json!({ "prefs": { "conflict": "close" } })).unwrap(); a.watch();
    let l = a.call("software", &json!({})).unwrap(); assert_eq!(l[0]["running"], false);
}
#[test]
fn startup_can_be_switched_both_ways() {
    let a = start_on(SimPc::example(), desk(), dir(), 1); let on = |a: &App| a.call("software", &json!({})).unwrap()[0]["startup"].clone();
    a.call("software_startup", &json!({ "id": "logitech", "on": false })).unwrap(); assert_eq!(on(&a), false);
    a.call("software_startup", &json!({ "id": "logitech", "on": true })).unwrap(); assert_eq!(on(&a), true);
}
#[test]
fn a_device_that_ignores_a_change_is_reported() {
    let bus = desk(); let a = start(bus.clone(), dir(), 1); let k = key(&a, "Basilisk");
    // Answers "done" to everything but never changes, as happens while another app holds the device.
    let bad = razer_stuck(); let mut all = bus.0.lock().unwrap(); all[1] = bad; drop(all); a.scan(true);
    let e = a.call("set", &json!({ "key": k, "id": "polling", "value": 500 })); assert!(e.unwrap_err().contains("kept its earlier setting"));
}

#[test]
fn a_header_keeps_its_size_and_color_after_a_restart() {
    let d = dir(); let a = start(desk(), d.clone(), openrgb::fake::start(openrgb::fake::example())); a.scan_lighting().unwrap(); let k = key(&a, "Example Motherboard");
    set(&a, &k, "size2", json!(30)); set(&a, &k, "zone2", json!("#0000ff")); set(&a, &k, "size3", json!(0));
    a.call("header_flash", &json!({ "key": k, "zone": 2 })).unwrap(); assert_eq!(read(&a, &k, "zone2"), "#0000ff");
    // OpenRGB starts again without knowing the headers.
    let b = start(desk(), d, openrgb::fake::start(openrgb::fake::example())); b.scan_lighting().unwrap();
    assert_eq!((read(&b, &k, "size2"), read(&b, &k, "zone2"), read(&b, &k, "size3")), (json!(30), json!("#0000ff"), json!(0)));
}
#[test]
fn makers_only_give_files_from_the_last_scan() {
    let a = start(desk(), dir(), 1); assert!(a.call("driver_maker", &json!({ "id": "Chipset AMD" })).unwrap_err().contains("Scan again"));
    let r = a.call("drivers", &json!({})).unwrap(); assert_eq!((&r["makers"]["bios"]["version"], &r["makers"]["drivers"][0]["state"]), (&json!("4016"), &json!("newer")));
}
#[test]
fn a_controller_change_touches_only_what_was_asked() {
    use koannecta::{drivers::gamesir, gip::*, sim::{SimPad, PAD}};
    let mem = PAD.with(|p| p.clone()); let pad = Pad { id: 7, vid: 0x3537, pid: 0x105D, firmware: String::new() };
    let m = mem.clone(); let (mut g, ok) = gamesir::probe(&pad, Box::new(move || Ok(Box::new(SimPad { mem: m.clone(), out: Default::default() }) as _)));
    assert!(ok && g.info().name.contains("Zenless") && g.info().firmware == "6.3.1" && g.battery().unwrap().level == 64);
    for (i, b) in mem.lock().unwrap().get_mut(&2).unwrap()[0xF8..0x130].iter_mut().enumerate() { *b = i as u8; }
    let diff = |a: &[u8], b: &[u8]| (0..a.len()).filter(|i| a[*i] != b[*i]).collect::<Vec<_>>();
    // The settings after this one are sent along, across a memory page.
    for (id, v, at) in [("rt_top", json!(80), vec![0xEE]), ("ls_min", json!(12), vec![0x13F]), ("vib_rt", json!(0), vec![0x23]), ("dpad", json!(true), vec![0x2D]), ("buttons", json!({ "L4": "pad:10", "Share": "pad:16" }), vec![0xAB, 0xAC, 0xB3]), ("buttons", json!({}), vec![0xAB, 0xAC, 0xB2, 0xB3])] {
        let all = mem.lock().unwrap().clone(); g.set(id, &v).unwrap(); let now = mem.lock().unwrap().clone();
        assert_eq!(diff(&all[&2], &now[&2]), at, "{id}"); for b in [1, 3, 4, 0x20] { assert_eq!(all[&b], now[&b]); }
    }
    let all = mem.lock().unwrap().clone(); g.set("dock_light", &json!(5)).unwrap(); assert_eq!(diff(&all[&0x20], &mem.lock().unwrap()[&0x20]), [0x1F9]);
    for (id, v) in [("ls_min", json!(99)), ("vib_l", json!(101)), ("buttons", json!({ "A": "pad:200" })), ("polling", json!(1))] { let all = mem.lock().unwrap().clone(); assert!(g.set(id, &v).is_err(), "{id}"); assert_eq!(all, *mem.lock().unwrap()); }
    // An unknown layout is never written.
    mem.lock().unwrap().get_mut(&2).unwrap()[0x20] = 200; assert!(g.settings().is_empty() && g.set("vib_r", &json!(10)).is_err());
}
#[test]
fn reports_are_filled_in() {
    let a = start(desk(), dir(), 1); let k = key(&a, "Zenless"); let _ = a.call("set", &json!({ "key": k, "id": "vib_l", "value": 500 }));
    let r = a.call("report_open", &json!({ "key": k })).unwrap()["details"].as_str().unwrap().to_string();
    assert!(r.contains("3537:105E") && r.contains("Last error: vib_l = 500") && r.contains("vib_l="), "{r}");
    assert!(a.call("report_open", &json!({})).unwrap()["details"].as_str().unwrap().contains("G7 Pro"));
}
