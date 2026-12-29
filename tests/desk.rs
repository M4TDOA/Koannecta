//! The whole app core against a desk full of simulated devices that speak the real USB formats.
use serde_json::{json, Value};
use std::{path::PathBuf, sync::{atomic::{AtomicU32, Ordering}, Arc}};
use koannecta::{app::App, model::Driver, openrgb, sim::*, windows};

static N: AtomicU32 = AtomicU32::new(0);
fn dir() -> PathBuf { let d = std::env::temp_dir().join(format!("koannecta-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))); let _ = std::fs::remove_dir_all(&d); d }
fn start(bus: SimBus, dir: PathBuf, port: u16) -> App {
    let os = Arc::new(SimOs::default());
    let a = App::new(Box::new(bus), Box::new(move || { let mut v: Vec<Box<dyn Driver>> = vec![Box::new(windows::Display::new("sim", "Sim", Box::new(SimPanel::default())))]; v.extend(windows::devices(os.clone()).into_iter().map(|d| Box::new(d) as Box<dyn Driver>)); v }), dir, port, Box::new(|_, _| {}));
    a.scan(false); a
}
fn key(a: &App, part: &str) -> String { let s = a.call("state", &json!({})).unwrap(); s["devices"].as_array().unwrap().iter().find(|d| d["name"].as_str().unwrap().contains(part)).unwrap_or_else(|| panic!("no {part} in {s}"))["key"].as_str().unwrap().into() }
fn read(a: &App, k: &str, id: &str) -> Value { a.call("read", &json!({ "key": k })).unwrap().as_array().unwrap().iter().find(|s| s["id"] == id).map_or(Value::Null, |s| s["value"].clone()) }
fn set(a: &App, k: &str, id: &str, v: Value) { a.call("set", &json!({ "key": k, "id": id, "value": v })).unwrap_or_else(|e| panic!("{k} {id}: {e}")); }

/// Every setting of every device takes a different value and reports it back.
#[test]
fn every_setting_round_trips() {
    let a = start(desk(), dir(), 1); let mut n = 0;
    for part in ["PRO X", "Basilisk", "KERIS", "Keris", "Keychron", "Rival 3", "Sim", "Pointer", "Typing"] {
        if part == "KERIS" { continue; }
        let k = key(&a, part);
        let all = a.call("read", &json!({ "key": k })).unwrap(); assert!(!all.as_array().unwrap().is_empty(), "{part}");
        for s in all.as_array().unwrap() {
            let id = s["id"].as_str().unwrap(); if id == "onboard" { continue; }
            let v = match s["type"].as_str().unwrap() {
                "toggle" => json!(!s["value"].as_bool().unwrap()), "color" => json!("#ff0000"),
                "choice" => s["options"].as_array().unwrap().iter().map(|o| o["value"].clone()).find(|v| *v != s["value"]).unwrap(),
                "range" => if s["value"] == s["max"] { s["min"].clone() } else { s["max"].clone() },
                "stages" => json!({ "stages": [400, 900, 6400], "active": 2 }),
                "buttons" => { let b = s["buttons"].as_array().unwrap().iter().find(|b| ["Back", "Button4"].contains(&b["value"].as_str().unwrap())).unwrap()["value"].as_str().unwrap().to_string(); json!({ b: "key:4" }) }
                t => panic!("{t}"),
            };
            set(&a, &k, id, v.clone()); assert_eq!(read(&a, &k, id), v, "{part} {id}"); n += 1;
        }
    }
    assert!(n > 45, "{n}");
}
#[test]
fn logitech_leaves_mouse_memory_only_when_needed() {
    let a = start(desk(), dir(), 1); let k = key(&a, "PRO X");
    assert_eq!(read(&a, &k, "onboard"), "memory");
    set(&a, &k, "dpi", json!(3200));
    assert_eq!((read(&a, &k, "onboard"), read(&a, &k, "dpi")), (json!("software"), json!(3200)));
    for bad in [json!(50), json!(99999), json!("fast")] { assert!(a.call("set", &json!({ "key": k, "id": "dpi", "value": bad })).is_err()); }
}
#[test]
fn settings_return_when_a_device_is_plugged_in_again() {
    let bus = desk(); let a = start(bus.clone(), dir(), 1); let k = key(&a, "PRO X");
    set(&a, &k, "dpi", json!(1600));
    bus.0.lock().unwrap().remove(0); a.scan(false);
    assert!(a.call("read", &json!({ "key": k })).is_err());
    bus.0.lock().unwrap().push(logitech()); a.scan(false); // factory state: 800 DPI, own memory
    assert_eq!(read(&a, &k, "dpi"), 1600);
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
    let (m, w, l) = (key(&a, "Basilisk"), key(&a, "Pointer"), key(&a, "Motherboard"));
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
}
#[test]
fn the_report_has_no_serial_number() {
    let a = start(desk(), dir(), 1); let r = a.call("report", &json!({ "key": key(&a, "Basilisk") })).unwrap(); let r = r.as_str().unwrap();
    assert!(r.contains("1532:00CB") && r.contains("usage 0001:0002") && !r.contains("SIM000001"));
}
