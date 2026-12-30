//! Everything the window can ask for, without depending on the window. Also used by the tests and the demo.
use crate::{component, drivers::{self, Got}, headset, hid::Bus, makers, model::*, openrgb, software::{self, Host}, store::*, updates, windows};
use serde_json::{json, Value};
use std::{path::PathBuf, process::Child, sync::{atomic::{AtomicBool, AtomicU32, Ordering::Relaxed}, Arc, Mutex}};

type Shared = Arc<Mutex<Box<dyn Driver>>>;
struct Slot { source: String, info: Info, driver: Shared, silent: bool }
type Say = Box<dyn Fn(&str, Value) + Send + Sync>;
/// Finds displays and Windows settings. Replaced in tests.
type Builtin = Box<dyn Fn() -> Vec<Box<dyn Driver>> + Send + Sync>;

pub struct App {
    bus: Mutex<Box<dyn Bus>>, builtin: Builtin, host: Box<dyn Host>,
    /// Brand apps that are running now, which can overrule what is set here.
    rivals: Mutex<Vec<&'static software::Brand>>, slots: Mutex<Vec<Slot>>, pub store: Mutex<Store>, pub dir: PathBuf, pub say: Say, pub port: u16,
    /// The profile in effect now.
    current: AtomicU32, lighting: AtomicBool, child: Mutex<Option<Child>>, scanning: Mutex<()>, busy: Mutex<Value>, /// The last driver scan.
    found: Mutex<Value>, /// The last error of each device, for reports.
    failed: Mutex<std::collections::HashMap<String, String>>, tried: Mutex<Vec<&'static str>>,
}
/// Windows opens addresses of up to about 2,000 characters, so long details are cut at a line.
fn report_link(title: &str, what: &str, details: &str) -> String {
    let e = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    let mut u = format!("https://github.com/M4TDOA/Koannecta/issues/new?template=device.yml&title={}&what={}&details=", e(title), e(what));
    // What matters most goes first: errors, then the rest in its own order.
    let (first, rest): (Vec<&str>, Vec<&str>) = details.lines().partition(|l| l.starts_with("Last error") || l.starts_with("Also running"));
    for l in rest.iter().take(4).chain(&first).chain(rest.iter().skip(4)) { let x = e(&format!("{l}\n")); if u.len() + x.len() <= 1950 { u += &x; } }
    u
}
const SENT_ONLY: &str = "sent";

impl App {
    pub fn new(bus: Box<dyn Bus>, builtin: Builtin, host: Box<dyn Host>, dir: PathBuf, port: u16, say: Say) -> App {
        let store = Store::open(dir.join("settings.json"));
        App { bus: Mutex::new(bus), builtin, rivals: Mutex::new(software::active(&host.running())), host, busy: Default::default(), found: Default::default(), failed: Default::default(), tried: Default::default(), slots: Default::default(), current: AtomicU32::new(store.data.chosen), store: Mutex::new(store), dir, say, port, lighting: AtomicBool::new(false), child: Default::default(), scanning: Default::default() }
    }
    fn slot(&self, key: &str) -> Res<Shared> { self.slots.lock().unwrap().iter().find(|s| s.info.key == key).map(|s| s.driver.clone()).ok_or("This device is no longer connected.".into()) }
    /// The brand app that is running and controls this device too.
    fn rival(&self, i: &Info) -> Option<&'static software::Brand> {
        if matches!(i.kind, "display" | "pointer" | "typing") { return None; }
        self.rivals.lock().unwrap().iter().find(|b| b.brands.iter().any(|n| i.brand.to_lowercase().starts_with(&n.to_lowercase()) || (i.kind == "lighting" && i.name.to_lowercase().starts_with(&n.to_lowercase())))).copied()
    }
    /// What to do about brand apps: "warn", "pause" (leave their devices alone while they run) or "close".
    fn policy(&self) -> String { self.store.lock().unwrap().data.prefs["conflict"].as_str().unwrap_or("warn").into() }
    fn paused(&self, i: &Info) -> Option<&'static software::Brand> { self.rival(i).filter(|_| self.policy() == "pause") }
    /// Notices brand apps starting and stopping. When one stops, its devices get the settings from here again.
    pub fn watch(&self) {
        let mut now = software::active(&self.host.running());
        let before: Vec<&str> = self.rivals.lock().unwrap().iter().map(|b| b.id).collect();
        let ids: Vec<&str> = now.iter().map(|b| b.id).collect();
        // One try each time an app shows up. An app that refuses is left to the person.
        let mut tried = self.tried.lock().unwrap(); tried.retain(|t| ids.contains(t));
        let close: Vec<_> = if self.policy() == "close" { now.iter().copied().filter(|b| !tried.contains(&b.id)).collect() } else { vec![] };
        tried.extend(close.iter().map(|b| b.id)); drop(tried);
        if ids == before && close.is_empty() { return; }
        for b in close { if self.host.close(b, false).is_ok() { now.retain(|n| n.id != b.id); (self.say)("closed", json!(b.name)); } }
        let gone: Vec<&'static software::Brand> = software::BRANDS.iter().filter(|b| before.contains(&b.id) && !now.iter().any(|n| n.id == b.id)).collect();
        *self.rivals.lock().unwrap() = now;
        for b in gone { self.restore(b); }
        self.changed();
    }
    fn restore(&self, b: &software::Brand) {
        let all: Vec<(String, Shared)> = self.slots.lock().unwrap().iter().filter(|s| b.brands.contains(&s.info.brand.as_str())).map(|s| (s.info.key.clone(), s.driver.clone())).collect();
        for (k, d) in all { self.bring(&k, &mut **d.lock().unwrap(), self.current.load(Relaxed), false); }
    }
    fn changed(&self) { (self.say)("changed", Value::Null); }

    fn add(&self, source: &str, mut d: Box<dyn Driver>, silent: bool) {
        let info = d.info().clone();
        // Set up before anyone can see it, so a page never shows values that are about to change.
        self.bring(&info.key, &mut *d, self.current.load(Relaxed), true);
        let mut all = self.slots.lock().unwrap();
        let mut info = info; let base = info.key.clone(); let mut n = 1;
        while all.iter().any(|s| s.info.key == info.key) { n += 1; info.key = format!("{base}#{n}"); }
        all.push(Slot { source: source.into(), info, driver: Arc::new(Mutex::new(d)), silent });
    }
    /// Brings a device to the state a profile asks for. Only what differs is sent.
    fn bring(&self, key: &str, d: &mut dyn Driver, profile: u32, volatile_only: bool) {
        let want = self.store.lock().unwrap().wanted(profile, key);
        if want.is_empty() || self.paused(d.info()).is_some() { return; }
        let mut ids: Vec<&String> = want.keys().collect(); ids.sort_by_key(|i| (order(i), i.to_string()));
        let mut have = d.settings();
        for id in ids {
            let Some(s) = have.iter().find(|s| s.id == *id) else { continue };
            if s.value == want[id] || (volatile_only && !s.volatile) { continue; }
            if d.set(id, &want[id]).is_ok() && order(id) == 0 { have = d.settings(); }
            let s = have.iter().find(|s| s.id == *id);
            if s.is_some_and(|s| !s.readable) { self.store.lock().unwrap().data.sent.entry(key.into()).or_default().insert(id.clone(), want[id].clone()); }
        }
    }

    /// Looks for devices that came or went. `again` also asks the ones that stayed silent.
    pub fn scan(&self, again: bool) {
        let _one = self.scanning.lock().unwrap();
        let mut bus = self.bus.lock().unwrap();
        let groups = drivers::groups(bus.list());
        let name = |g: &drivers::Group| format!("usb:{}", g.iter().map(|f| f.path.as_str()).collect::<Vec<_>>().join("|"));
        let names: Vec<String> = groups.iter().map(&name).collect();
        let mut news = false;
        {
            let mut all = self.slots.lock().unwrap(); let n = all.len();
            all.retain(|s| !s.source.starts_with("usb:") || names.contains(&s.source));
            news |= all.len() != n;
        }
        for (g, n) in groups.iter().zip(&names) {
            let was = self.slots.lock().unwrap().iter().find(|s| s.source == *n).map(|s| s.silent);
            if was == Some(false) || (was == Some(true) && !again) { continue; }
            match drivers::open(&mut **bus, g) {
                Got::Drivers(v) => { self.slots.lock().unwrap().retain(|s| s.source != *n); for d in v { news = true; let d = self.recall(d); self.add(n, d, false); } }
                Got::Silent(d) => if was.is_none() { news = true; self.add(n, d, true); }
                Got::Nothing => {}
            }
        }
        drop(bus);
        // Displays and Windows settings are cheap to look up again.
        let fresh = (self.builtin)();
        let keys: Vec<String> = fresh.iter().map(|d| d.info().key.clone()).collect();
        { let mut all = self.slots.lock().unwrap(); let n = all.len(); all.retain(|s| s.source != "builtin" || keys.contains(&s.info.key)); news |= all.len() != n; }
        for d in fresh { let k = d.info().key.clone(); if !self.slots.lock().unwrap().iter().any(|s| s.info.key == k) { news = true; self.add("builtin", d, false); } }
        news |= self.scan_headsets();
        if news { self.changed(); }
    }
    /// Devices that cannot report their settings are told what was last sent to them.
    fn recall(&self, d: Box<dyn Driver>) -> Box<dyn Driver> {
        let mut d = d;
        let last = self.store.lock().unwrap().data.sent.get(&d.info().key).cloned().unwrap_or_default();
        for (id, v) in last { let _ = d.set(&format!("{SENT_ONLY}:{id}"), &v); }
        d
    }
    pub fn headset_program(&self) -> Option<PathBuf> {
        let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from));
        [Some(self.dir.clone()), beside].into_iter().flatten().flat_map(|d| headset::FILES.map(|f| d.join(f))).find(|p| p.is_file())
    }
    fn scan_headsets(&self) -> bool {
        let Some(exe) = self.headset_program() else { return false };
        let found = headset::devices(&exe);
        let keys: Vec<String> = found.iter().map(|h| h.info().key.clone()).collect();
        let mut news = false;
        { let mut all = self.slots.lock().unwrap(); let n = all.len(); all.retain(|s| s.source != "headset" || keys.contains(&s.info.key)); news |= all.len() != n; }
        for h in found { let k = h.info().key.clone(); if !self.slots.lock().unwrap().iter().any(|s| s.info.key == k) { news = true; let d = self.recall(Box::new(h)); self.add("headset", d, false); } }
        news
    }
    /// Connects to OpenRGB, or notices that it is gone.
    pub fn scan_lighting(&self) -> Res<()> {
        let r = openrgb::devices(self.port);
        self.slots.lock().unwrap().retain(|s| s.source != "openrgb");
        self.lighting.store(r.is_ok(), Relaxed);
        let r = r.map(|v| for mut d in v {
            let key = d.info().key.clone(); let cur = self.current.load(Relaxed);
            if self.paused(d.info()).is_none() { let want = self.store.lock().unwrap().wanted(cur, &key); d.wake(&|id| want.contains_key(id)); }
            self.add("openrgb", Box::new(d), false); });
        self.changed(); r
    }
    /// Battery levels, and devices that woke up without their settings.
    pub fn refresh(&self) {
        let all: Vec<(String, Shared, Option<Battery>)> = self.slots.lock().unwrap().iter().filter(|s| s.info.battery.is_some()).map(|s| (s.info.key.clone(), s.driver.clone(), s.info.battery.clone())).collect();
        let mut news = false;
        for (key, d, old) in all {
            let mut d = d.lock().unwrap(); let b = d.battery();
            if b.is_some() { self.bring(&key, &mut **d, self.current.load(Relaxed), true); }
            if b.is_some() && b != old { news = true; if let Some(s) = self.slots.lock().unwrap().iter_mut().find(|s| s.info.key == key) { s.info.battery = b; } }
        }
        if news { self.changed(); }
    }

    pub fn use_profile(&self, id: u32) {
        if self.current.swap(id, Relaxed) == id { return; }
        let all: Vec<(String, Shared)> = self.slots.lock().unwrap().iter().map(|s| (s.info.key.clone(), s.driver.clone())).collect();
        // Every device gets its own thread, so one slow device does not hold up the others.
        std::thread::scope(|t| for (k, d) in &all { t.spawn(move || self.bring(k, &mut **d.lock().unwrap(), id, false)); });
        let _ = self.store.lock().unwrap().save();
        self.changed();
    }
    /// Called with the program in front. Returns quickly when no profile is tied to a program.
    pub fn in_front(&self, exe: Option<String>) {
        let id = { let s = self.store.lock().unwrap(); if s.data.profiles.iter().all(|p| p.apps.is_empty()) { s.data.chosen } else { exe.and_then(|e| s.for_app(&e)).unwrap_or(s.data.chosen) } };
        self.use_profile(id);
    }
    pub fn follows_apps(&self) -> bool { self.store.lock().unwrap().data.profiles.iter().any(|p| !p.apps.is_empty()) }

    fn set(&self, key: &str, id: &str, v: &Value) -> Res<Vec<Setting>> {
        let d = self.slot(key)?; let mut d = d.lock().unwrap();
        let cur = self.current.load(Relaxed);
        let before = d.settings();
        let s = before.iter().find(|s| s.id == id).ok_or("This device does not have that setting right now.")?;
        let readable = s.readable;
        let rival = self.rival(d.info());
        if self.paused(d.info()).is_some() { return Err(format!("{} is running and controls this device. Close it to change settings here.", rival.map_or("", |b| b.name))); }
        let hint = rival.map_or(String::new(), |b| format!(" {} is running and may have changed it back.", b.name));
        d.set(id, v).map_err(|e| format!("{e}{hint}"))?;
        let after = d.settings();
        // A device can accept a command and still ignore it, so the result is read back.
        if readable && s.value != *v && after.iter().any(|x| x.id == id && x.value == s.value) { return Err(format!("The device kept its earlier setting.{hint}")); }
        // The device may round a value, so what it reports back is what gets saved.
        let real = after.iter().find(|s| s.id == id).map_or(v.clone(), |s| s.value.clone());
        let mut st = self.store.lock().unwrap();
        // Leaving this profile has to bring the earlier value back.
        if cur != 0 && !st.profile(0).and_then(|p| p.values.get(key)).is_some_and(|m| m.contains_key(id)) { st.note(0, key, id, s.value.clone()); }
        st.note(cur, key, id, real.clone());
        // Some changes switch the device to another mode on the way. That mode is part of the choice.
        for x in after.iter().filter(|x| order(&x.id) == 0 && x.id != id && x.readable) { if before.iter().any(|b| b.id == x.id && b.value != x.value) { st.note(cur, key, &x.id, x.value.clone()); } }
        if !readable { st.data.sent.entry(key.into()).or_default().insert(id.into(), real); }
        st.save()?;
        Ok(after)
    }
    fn light_all(&self, v: &Value) -> Res<usize> {
        rgb(v)?;
        let keys: Vec<String> = self.slots.lock().unwrap().iter().filter(|s| s.source == "openrgb").map(|s| s.info.key.clone()).collect();
        if keys.is_empty() { return Err("No lights are connected yet.".into()); }
        let mut done = 0;
        for k in keys {
            let now = { let d = self.slot(&k)?; let s = d.lock().unwrap().settings(); s };
            let Some(Kind::Choice { options }) = now.iter().find(|s| s.id == "mode").map(|s| s.kind.clone()) else { continue };
            // Effects that show exactly the color asked for, best first.
            let Some(m) = ["Direct", "Custom", "Static"].iter().find(|m| options.iter().any(|o| o.value == **m)) else { continue };
            if self.set(&k, "mode", &json!(m)).and_then(|_| self.set(&k, "color", v)).is_ok() { done += 1; }
        }
        Ok(done)
    }

    fn state(&self) -> Value {
        let all = self.slots.lock().unwrap(); let st = self.store.lock().unwrap();
        let same = |a: &Info, b: &Info| (a.vid != 0 && (a.vid, a.pid) == (b.vid, b.pid)) || (a.name.len() > 4 && b.name.to_lowercase().contains(&a.name.to_lowercase()));
        let hw: Vec<&Slot> = all.iter().filter(|s| s.source != "openrgb").collect(); let lit: Vec<&Slot> = all.iter().filter(|s| s.source == "openrgb").collect();
        let devices: Vec<Value> = hw.iter().map(|s| { let mut v = json!(s.info); v["rival"] = json!(self.rival(&s.info).map(|b| json!({ "id": b.id, "name": b.name }))); v["lights"] = json!(lit.iter().filter(|l| s.source.starts_with("usb:") && same(&s.info, &l.info)).map(|l| &l.info.key).collect::<Vec<_>>()); v })
            .chain(lit.iter().map(|l| { let mut v = json!(l.info); v["partOf"] = json!(hw.iter().find(|s| s.source.starts_with("usb:") && same(&s.info, &l.info)).map(|s| &s.info.key)); v })).collect();
        json!({ "devices": devices, "current": self.current.load(Relaxed), "chosen": st.data.chosen, "prefs": st.data.prefs, "version": env!("CARGO_PKG_VERSION"), "busy": *self.busy.lock().unwrap(),
            "profiles": st.data.profiles.iter().map(|p| json!({ "id": p.id, "name": p.name, "apps": p.apps, "count": p.values.values().map(|v| v.len()).sum::<usize>() })).collect::<Vec<_>>(),
            "lighting": { "running": self.lighting.load(Relaxed), "installed": component::find(&self.dir).is_some() }, "headsets": self.headset_program().is_some() })
    }
    /// What a developer needs to add support for a device. No serial numbers.
    fn report(&self, key: &str) -> Res<String> {
        let i = self.slots.lock().unwrap().iter().find(|s| s.info.key == key).map(|s| s.info.clone()).ok_or("This device is no longer connected.")?;
        let mut s = format!("Koannecta {}\nDevice: {} {}\nUSB: {:04X}:{:04X}\nType: {}\nControl: {}\nFirmware: {}\n", env!("CARGO_PKG_VERSION"), i.brand, i.name, i.vid, i.pid, i.kind, if i.via.is_empty() { "none" } else { i.via }, i.firmware);
        for f in self.bus.lock().unwrap().list().iter().filter(|f| i.vid != 0 && (f.vid, f.pid) == (i.vid, i.pid)) { s += &format!("Interface {}: usage {:04X}:{:04X}\n", f.interface, f.page, f.usage); }
        let d = self.slot(key)?; let v = d.lock().unwrap().settings();
        let more = d.lock().unwrap().detail(); if !more.is_empty() { s += &format!("{more}\n"); }
        s += &format!("Settings: {}", if v.is_empty() { "none".into() } else { v.iter().map(|s| format!("{}={}", s.id, s.value)).collect::<Vec<_>>().join(", ") });
        s += &format!("\n{}", windows::version());
        if let Some(e) = self.failed.lock().unwrap().get(key) { s += &format!("\nLast error: {e}"); }
        if let Some(b) = self.rival(&i) { s += &format!("\nAlso running: {}", b.name); }
        Ok(s)
    }
    fn report_all(&self) -> String {
        let list: Vec<String> = self.slots.lock().unwrap().iter().filter(|s| s.info.vid != 0).map(|s| format!("{} {} ({:04X}:{:04X}), {}", s.info.brand, s.info.name, s.info.vid, s.info.pid, if s.info.via.is_empty() { "no control" } else { s.info.via })).collect();
        let errors: Vec<String> = self.failed.lock().unwrap().values().map(|e| format!("Last error: {e}")).collect();
        [vec![format!("Koannecta {}", env!("CARGO_PKG_VERSION")), windows::version()], list, errors].concat().join("\n")
    }

    pub fn call(&self, cmd: &str, a: &Value) -> Res<Value> {
        let t = |k: &str| a[k].as_str().ok_or(format!("Missing {k}."));
        let id = || a["id"].as_u64().map(|n| n as u32).ok_or("Missing id.".to_string());
        match cmd {
            "state" => Ok(self.state()),
            "read" => { let d = self.slot(t("key")?)?; let v = d.lock().unwrap().settings(); Ok(json!(v)) }
            "set" => {
                let r = self.set(t("key")?, t("id")?, &a["value"]);
                if let Err(e) = &r { self.failed.lock().unwrap().insert(t("key")?.into(), format!("{} = {}: {e}", t("id")?, a["value"])); }
                r.map(|v| json!(v))
            }
            "scan" => { self.scan(true); if self.lighting.load(Relaxed) { let _ = self.scan_lighting(); } Ok(Value::Null) }
            "report" => self.report(t("key")?).map(|s| json!(s)),
            "report_open" => {
                // Opens GitHub's form with everything filled in. Nothing is sent until the person submits it there.
                let (key, about) = (a["key"].as_str(), a["about"].as_str().unwrap_or(""));
                let (title, what, all) = match key {
                    Some(k) => { let i = self.slots.lock().unwrap().iter().find(|s| s.info.key == k).map(|s| (s.info.brand.clone(), s.info.name.clone(), s.info.via.is_empty())).ok_or("This device is no longer connected.")?;
                        let n = format!("{} {}", i.0, i.1).trim().to_string(); if i.2 { (format!("Support for {n}"), format!("Please support the {n}. Settings I would like to change: "), self.report(k)?) } else { (format!("Problem with {n}"), format!("Problem with the {n}: "), self.report(k)?) } }
                    None if !about.is_empty() => (format!("Support for {about}"), format!("Please support the {about}. Settings I would like to change: "), self.report_all()),
                    None => ("Problem: ".into(), String::new(), self.report_all()),
                };
                Ok(json!({ "details": all, "opened": windows::open(&report_link(&title, &what, &all)) }))
            }
            "light_all" => self.light_all(&a["color"]).map(|n| json!(n)),
            "lighting_connect" => self.scan_lighting().map(|_| Value::Null),
            "engines" => { self.store.lock().unwrap().data.prefs["engines"] = json!(true); self.engines().map(|_| Value::Null) }
            "software" => Ok(json!(software::list(&*self.host, &self.pref_value("startup")))),
            "software_close" => { let b = software::brand(t("id")?)?; self.host.close(b, true)?; self.watch(); Ok(Value::Null) }
            "software_startup" => {
                let b = software::brand(t("id")?)?; let kept = software::startup(&*self.host, b, a["on"].as_bool().unwrap_or(false), &self.pref_value("startup"))?;
                let mut s = self.store.lock().unwrap(); if !s.data.prefs["startup"].is_object() { s.data.prefs["startup"] = json!({}); } s.data.prefs["startup"][b.id] = kept; s.save()?; Ok(Value::Null)
            }
            "programs" => Ok(json!(windows::programs())),
            "catalog" => Ok(crate::catalog::all().clone()),
            "header_flash" => {
                // A second connection, so the page stays usable while the lights flash.
                let k = t("key")?; let z = a["zone"].as_u64().ok_or("Missing zone.")? as usize;
                openrgb::devices(self.port)?.into_iter().find(|d| d.info().key == k).ok_or("This device is no longer connected.")?.flash(z).map(|_| Value::Null)
            }
            "drivers" => {
                let v = if cfg!(windows) {
                    let v: Value = serde_json::from_str(&windows::script(updates::SCAN)?).map_err(|_| "The driver scan gave no result. Try again.")?;
                    let s = |k: &str| v["board"][k].as_str().unwrap_or("").to_string();
                    let list = makers::script(&s("maker"), &s("product")).and_then(|p| windows::script(&p).ok()).and_then(|o| serde_json::from_str(&o).ok()).unwrap_or_default();
                    updates::digest(v, list)
                } else { updates::example() };
                *self.found.lock().unwrap() = v.clone(); Ok(v)
            }
            "drivers_install" => self.install_drivers(a["ids"].as_array().into_iter().flatten().filter_map(|i| i.as_str().map(String::from)).collect()),
            "driver_maker" => {
                let id = t("id")?; let (url, sha) = makers::pick(&self.found.lock().unwrap(), id)?;
                let say = |p| (self.say)("driver", json!({ "state": "maker", "at": p, "title": id }));
                if id != "bios" { return component::maker_driver(&self.dir, &url, &sha, &say).map(|_| Value::Null); }
                let to = std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join("Downloads")).filter(|d| d.is_dir()).unwrap_or(self.dir.clone());
                let f = component::bios(&to, &url, &sha, &say)?; windows::open(&to.to_string_lossy()); Ok(json!(f.file_name().map(|n| n.to_string_lossy().into_owned())))
            }
            "driver_nvidia" => { let u = self.found.lock().unwrap()["gpu"]["url"].as_str().unwrap_or("").to_string(); component::nvidia(&self.dir, &u, &|p| (self.say)("driver", json!({ "state": "download", "at": p }))).map(|_| Value::Null) }
            "lighting_start" => { self.start_lighting(a["admin"].as_bool().unwrap_or(false))?; Ok(Value::Null) }
            "profile_add" => {
                let mut s = self.store.lock().unwrap();
                let n = t("name")?.trim(); if n.is_empty() { return Err("Enter a name for the profile.".into()); }
                let id = s.data.profiles.iter().map(|p| p.id).max().unwrap_or(0) + 1;
                s.data.profiles.push(Profile { id, name: n.chars().take(60).collect(), ..Default::default() }); s.save()?; Ok(json!(id))
            }
            "profile_edit" => {
                let mut s = self.store.lock().unwrap(); let id = id()?;
                let apps: Option<Vec<String>> = a["apps"].as_array().map(|v| v.iter().filter_map(|x| x.as_str()).map(|x| x.trim().rsplit(['\\', '/']).next().unwrap_or("").to_lowercase()).filter(|x| !x.is_empty()).collect());
                if id == 0 && apps.as_ref().is_some_and(|a| !a.is_empty()) { return Err("Default is used whenever no other profile applies, so it cannot be tied to a program.".into()); }
                if let Some(o) = apps.iter().flatten().find_map(|x| s.data.profiles.iter().find(|p| p.id != id && p.apps.contains(x)).map(|p| format!("{x} already switches to {}.", p.name))) { return Err(o); }
                let p = s.profile_mut(id).ok_or("This profile no longer exists.")?;
                if let Some(n) = a["name"].as_str().map(str::trim).filter(|n| !n.is_empty()) { p.name = n.chars().take(60).collect(); }
                if let Some(v) = apps { p.apps = v; }
                s.save()?; Ok(Value::Null)
            }
            "profile_remove" => {
                let id = id()?; if id == 0 { return Err("The Default profile cannot be removed.".into()); }
                { let mut s = self.store.lock().unwrap(); if s.data.chosen == id { s.data.chosen = 0; } }
                if self.current.load(Relaxed) == id { self.use_profile(0); }
                let mut s = self.store.lock().unwrap(); s.data.profiles.retain(|p| p.id != id); s.save()?; Ok(Value::Null)
            }
            "profile_use" => { let id = id()?; { let mut s = self.store.lock().unwrap(); if s.profile(id).is_none() { return Err("This profile no longer exists.".into()); } s.data.chosen = id; s.save()?; } self.use_profile(id); Ok(Value::Null) }
            "prefs" => { let mut s = self.store.lock().unwrap(); if let Some(m) = a["prefs"].as_object() { for (k, v) in m { s.data.prefs[k] = v.clone(); } } s.save()?; Ok(Value::Null) }
            "autostart" => windows::autostart(a["on"].as_bool()).map(|b| json!(b)),
            "open" => Ok(json!(match t("what")? {
                "repo" => windows::open("https://github.com/M4TDOA/Koannecta"), "author" => windows::open("https://github.com/M4TDOA"), "issue" => windows::open("https://github.com/M4TDOA/Koannecta/issues/new?template=device.yml"),
                "folder" => { let _ = std::fs::create_dir_all(&self.dir); windows::open(&self.dir.to_string_lossy()) }
                "headsets" => windows::open("https://github.com/Sapd/HeadsetControl/releases/latest"), "openrgb" => windows::open("https://openrgb.org/"), "via" => windows::open("https://usevia.app/"), "amd" => windows::open("https://www.amd.com/en/support/download/drivers.html"), "intel" => windows::open("https://www.intel.com/content/www/us/en/support/detect.html"),
                "board" => { let u = self.found.lock().unwrap()["links_board"].as_str().unwrap_or("").to_string(); !u.is_empty() && windows::open(&u) }
                "windows_update" => windows::open("ms-settings:windowsupdate-optionalupdates"), "device_manager" => windows::open("devmgmt.msc"), _ => false })),
            _ => Err("Unknown request.".into()),
        }
    }
    fn pref_value(&self, k: &str) -> Value { self.store.lock().unwrap().data.prefs[k].clone() }
    fn install_drivers(&self, ids: Vec<String>) -> Res<Value> {
        let log = self.dir.join("drivers.json"); let _ = std::fs::remove_file(&log);
        let script = updates::install_script(&ids, &log.to_string_lossy())?;
        let read = || std::fs::read_to_string(&log).ok().and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok());
        let over = AtomicBool::new(false);
        let r = std::thread::scope(|t| {
            t.spawn(|| while !over.load(Relaxed) { if let Some(v) = read() { (self.say)("driver", v); } std::thread::sleep(std::time::Duration::from_millis(500)); });
            let r = windows::admin_script(&script); over.store(true, Relaxed); r
        });
        let end = read(); let _ = std::fs::remove_file(&log); r?;
        end.filter(|v| v["state"] == "done").ok_or("The installation stopped before it finished.".into())
    }
    /// Gets and starts everything lighting and headsets need. Does nothing when it is all there.
    pub fn engines(&self) -> Res<()> {
        let tell = |what: &str, p: u32| { *self.busy.lock().unwrap() = json!({ "what": what, "at": p }); (self.say)("busy", json!({ "what": what, "at": p })); };
        let r = (|| {
            if self.headset_program().is_none() { tell("Setting up headsets", 0); component::install_headset(&self.dir)?; self.scan_headsets(); }
            if component::find(&self.dir).is_none() { tell("Setting up lighting", 0); component::runtime(&self.dir)?; component::install(&self.dir, &|p| tell("Setting up lighting", p))?; }
            if self.pref_value("lights") != json!(false) && !self.lighting.load(Relaxed) { tell("Looking for lights", 100); self.start_lighting(false)?; }
            Ok(())
        })();
        *self.busy.lock().unwrap() = Value::Null; (self.say)("busy", Value::Null); self.changed(); r
    }
    pub fn wants_engines(&self) -> bool { self.pref_value("engines") != json!(false) }
    pub fn pref(&self, k: &str) -> bool { self.store.lock().unwrap().data.prefs[k].as_bool().unwrap_or(false) }
    pub fn start_lighting(&self, admin: bool) -> Res<()> {
        if !admin && self.scan_lighting().is_ok() { return Ok(()); }
        let exe = component::find(&self.dir).ok_or("The lighting engine is not installed.")?;
        if admin {
            self.stop_lighting(); std::thread::sleep(std::time::Duration::from_millis(500));
            if !windows::run_as_admin(&exe, &component::ARGS.join(" ")) { return Err("Administrator permission was declined.".into()); }
        } else { *self.child.lock().unwrap() = Some(component::start(&exe)?); }
        // It looks for devices before it answers, which can take a while.
        for _ in 0..60 { std::thread::sleep(std::time::Duration::from_secs(1)); if self.scan_lighting().is_ok() { std::thread::sleep(std::time::Duration::from_secs(2)); return self.scan_lighting(); } }
        Err("The lighting engine did not answer within a minute. It needs the Microsoft Visual C++ runtime, so install that if it is missing.".into())
    }
    pub fn stop_lighting(&self) { if let Some(mut c) = self.child.lock().unwrap().take() { let _ = c.kill(); let _ = c.wait(); } }
}

#[cfg(test)]
mod tests {
    #[test]
    fn report_links_fit_and_keep_the_error() {
        let long = format!("Koannecta 1\nDevice: Å & B\n{}\nLast error: dpi = 5: no", (0..200).map(|i| format!("Interface {i}: usage")).collect::<Vec<_>>().join("\n"));
        let u = super::report_link("Problem with Å", "", &long);
        assert!(u.len() <= 1950 && u.contains("Last%20error%3A%20dpi") && u.contains("%C3%85%20%26%20B") && u.is_ascii() && !u.contains(' '));
    }
}
