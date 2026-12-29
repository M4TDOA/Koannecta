//! The brands' own apps: which are running, whether they start with Windows, and closing them.
use crate::model::Res;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub struct Brand { pub id: &'static str, pub name: &'static str, /// Shown in front of device names.
    pub brands: &'static [&'static str], /// Programs that control devices, lower case.
    pub exes: &'static [&'static str], /// Part of the path of its files, to find its services and startup entries.
    pub folders: &'static [&'static str] }
pub const BRANDS: [Brand; 8] = [
    Brand { id: "logitech", name: "Logitech G HUB", brands: &["Logitech"], exes: &["lghub.exe", "lghub_agent.exe", "lghub_system_tray.exe"], folders: &["\\lghub\\"] },
    Brand { id: "razer", name: "Razer Synapse", brands: &["Razer"], exes: &["razerappengine.exe", "razer synapse.exe", "razer synapse 3.exe", "razer synapse service.exe", "razer synapse service process.exe", "razer central.exe", "razercentralservice.exe"], folders: &["\\razer\\"] },
    Brand { id: "steelseries", name: "SteelSeries GG", brands: &["SteelSeries"], exes: &["steelseriesgg.exe", "steelseriesggclient.exe", "steelseriesengine.exe", "steelseriesengine3.exe"], folders: &["\\steelseries\\"] },
    Brand { id: "asus", name: "Armoury Crate", brands: &["ASUS"], exes: &["armourycrate.exe", "armourycrate.usersessionhelper.exe", "armourycrate.service.exe", "lightingservice.exe", "aura.exe"], folders: &["\\armourycrate", "\\armoury crate", "\\asus\\armoury", "\\lightingservice\\"] },
    Brand { id: "corsair", name: "Corsair iCUE", brands: &["Corsair"], exes: &["icue.exe", "corsair.service.exe", "icueupdateservice.exe"], folders: &["\\corsair\\"] },
    Brand { id: "hyperx", name: "HyperX NGENUITY", brands: &["HyperX", "HP HyperX"], exes: &["ngenuity2.exe", "ngenuity2helper.exe", "hyperx ngenuity.exe"], folders: &["\\hyperx ngenuity"] },
    Brand { id: "msi", name: "MSI Center", brands: &["MSI", "Micro-Star"], exes: &["msi center.exe", "msi.centralserver.exe", "mysticlight.exe"], folders: &["\\msi center\\", "\\msi\\msi center"] },
    Brand { id: "gigabyte", name: "Gigabyte Control Center", brands: &["Gigabyte"], exes: &["gcc.exe", "rgbfusion.exe"], folders: &["\\gigabyte\\control center", "\\gigabyte\\rgbfusion"] },
];
pub fn brand(id: &str) -> Res<&'static Brand> { BRANDS.iter().find(|b| b.id == id).ok_or("Unknown app.".into()) }

/// Something that makes a brand's app start by itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry { pub kind: String, pub name: String, pub on: bool, /// Changing it needs administrator permission.
    pub admin: bool }
pub trait Host: Send + Sync {
    /// Names of the running programs, lower case.
    fn running(&self) -> Vec<String>;
    fn entries(&self, b: &Brand) -> Vec<Entry>;
    /// Installed even if nothing of it starts by itself.
    fn installed(&self, b: &Brand) -> bool;
    fn close(&self, b: &Brand, admin: bool) -> Res<()>;
    fn set_entries(&self, list: &[Entry], on: bool) -> Res<()>;
}
pub fn active(running: &[String]) -> Vec<&'static Brand> { BRANDS.iter().filter(|b| b.exes.iter().any(|e| running.iter().any(|r| r == e))).collect() }
/// `ours` holds the entries Koannecta turned off, so only those are turned back on.
pub fn list(h: &dyn Host, ours: &Value) -> Vec<Value> {
    let run = h.running();
    BRANDS.iter().filter_map(|b| {
        let running = b.exes.iter().any(|e| run.iter().any(|r| r == e));
        let e = h.entries(b); let known = ours[b.id].as_array().is_some_and(|a| !a.is_empty());
        if !running && e.is_empty() && !known && !h.installed(b) { return None; }
        Some(json!({ "id": b.id, "name": b.name, "running": running, "startup": e.iter().any(|x| x.on), "canStart": known || !e.is_empty() }))
    }).collect()
}
/// Turns startup off or back on, and returns what to remember.
pub fn startup(h: &dyn Host, b: &Brand, on: bool, ours: &Value) -> Res<Value> {
    let now = h.entries(b);
    if !on {
        let off: Vec<Entry> = now.into_iter().filter(|e| e.on).collect();
        h.set_entries(&off, false)?;
        if h.entries(b).iter().any(|e| e.on) { return Err(format!("{} still starts with Windows. Administrator permission may have been declined.", b.name)); }
        return Ok(json!(off));
    }
    let mut back: Vec<Entry> = serde_json::from_value(ours[b.id].clone()).unwrap_or_default();
    // Turned off somewhere else, such as Task Manager: startup entries are safe to turn on, services are left alone.
    if back.is_empty() { back = now.into_iter().filter(|e| !e.on && e.kind != "service").collect(); }
    if back.is_empty() { return Err(format!("{} has no startup entry. Turn it on in its own settings.", b.name)); }
    h.set_entries(&back, true)?; Ok(json!([]))
}

#[cfg(windows)]
pub use real::Pc;
#[cfg(windows)]
mod real {
    use super::*;
    use crate::windows::{admin_script, processes};
    use winreg::{enums::*, RegKey, RegValue};
    pub struct Pc;
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
    const OK: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
    /// kind, registry root, where the program is listed, where Windows keeps its on/off state
    const PLACES: [(&str, bool, &str, &str); 3] = [("user", false, RUN, "Run"), ("machine", true, RUN, "Run"), ("machine32", true, RUN32, "Run32")];
    fn root(m: bool) -> RegKey { RegKey::predef(if m { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER }) }
    fn ours(path: &str, b: &Brand) -> bool { let p = path.to_lowercase().replace('/', "\\"); b.folders.iter().any(|f| p.contains(f)) || b.exes.iter().any(|e| p.contains(&format!("\\{e}"))) }
    fn quoted(s: &str) -> String { format!("'{}'", s.replace('\'', "''")) }
    impl Host for Pc {
        fn running(&self) -> Vec<String> { processes().into_iter().map(|p| p.1).collect() }
        fn entries(&self, b: &Brand) -> Vec<Entry> {
            let mut v = vec![];
            for (kind, m, path, ok) in PLACES {
                let Ok(k) = root(m).open_subkey_with_flags(path, KEY_READ | KEY_WOW64_64KEY) else { continue };
                let state = root(m).open_subkey_with_flags(format!("{OK}\\{ok}"), KEY_READ | KEY_WOW64_64KEY).ok();
                for (name, _) in k.enum_values().flatten() {
                    if !ours(&k.get_value::<String, _>(&name).unwrap_or_default(), b) { continue; }
                    // The first byte is odd when the entry is switched off, as Task Manager does it.
                    let off = state.as_ref().and_then(|s| s.get_raw_value(&name).ok()).is_some_and(|r| r.bytes.first().is_some_and(|x| x & 1 == 1));
                    v.push(Entry { kind: kind.into(), name, on: !off, admin: m });
                }
            }
            if let Ok(s) = root(true).open_subkey_with_flags(r"SYSTEM\CurrentControlSet\Services", KEY_READ) {
                for name in s.enum_keys().flatten() { if let Ok(k) = s.open_subkey_with_flags(&name, KEY_READ) {
                    // Drivers are listed here too. They stay as they are, only normal services count.
                    if k.get_value::<u32, _>("Type").unwrap_or(0) & 0x30 == 0 || !ours(&k.get_value::<String, _>("ImagePath").unwrap_or_default(), b) { continue; }
                    match k.get_value::<u32, _>("Start") { Ok(2) => v.push(Entry { kind: "service".into(), name, on: true, admin: true }), Ok(3) => v.push(Entry { kind: "service".into(), name, on: false, admin: true }), _ => {} }
                } }
            }
            v
        }
        fn installed(&self, b: &Brand) -> bool {
            [r"Software\Microsoft\Windows\CurrentVersion\Uninstall", r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"].iter().any(|p| root(true).open_subkey_with_flags(p, KEY_READ | KEY_WOW64_64KEY).is_ok_and(|k| k.enum_keys().flatten().any(|n| k.open_subkey(&n).is_ok_and(|e| { let d = e.get_value::<String, _>("DisplayName").unwrap_or_default(); d == b.name || (b.id == "asus" && d.to_lowercase().contains("armoury crate")) }))))
        }
        fn close(&self, b: &Brand, admin: bool) -> Res<()> {
            for _ in 0..3 {
                for (pid, exe) in processes() { if b.exes.contains(&exe.as_str()) { crate::windows::end(pid); } }
                std::thread::sleep(std::time::Duration::from_millis(700));
                if !active(&self.running()).iter().any(|a| a.id == b.id) { return Ok(()); }
            }
            if !admin { return Err(format!("{} needs administrator permission to close.", b.name)); }
            let services = self.entries(b).into_iter().filter(|e| e.kind == "service").map(|e| quoted(&e.name)).collect::<Vec<_>>().join(",");
            let exes = b.exes.iter().map(|e| quoted(e.trim_end_matches(".exe"))).collect::<Vec<_>>().join(",");
            admin_script(&format!("foreach($s in @({services})){{Stop-Service -Name $s -Force}}; Get-Process -Name @({exes}) | Stop-Process -Force"))?;
            std::thread::sleep(std::time::Duration::from_millis(700));
            if active(&self.running()).iter().any(|a| a.id == b.id) { Err(format!("{} started again by itself. Turn off its startup, then restart the computer.", b.name)) } else { Ok(()) }
        }
        fn set_entries(&self, list: &[Entry], on: bool) -> Res<()> {
            let mut script = vec![];
            for e in list {
                if e.kind == "service" { script.push(format!("Set-Service -Name {} -StartupType {}", quoted(&e.name), if on { "Automatic" } else { "Manual" })); continue; }
                let Some(p) = PLACES.iter().find(|p| p.0 == e.kind) else { continue };
                let mut bytes = vec![0u8; 12]; bytes[0] = if on { 2 } else { 3 };
                if p.1 { script.push(format!("$k='HKLM:\\{OK}\\{}'; if(!(Test-Path $k)){{New-Item $k -Force | Out-Null}}; Set-ItemProperty -Path $k -Name {} -Type Binary -Value ([byte[]]({}))", p.3, quoted(&e.name), bytes.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(","))); }
                else { root(false).create_subkey(format!("{OK}\\{}", p.3)).and_then(|(k, _)| k.set_raw_value(&e.name, &RegValue { bytes: bytes.into(), vtype: REG_BINARY })).map_err(|e| format!("Windows did not accept the change: {e}"))?; }
            }
            if script.is_empty() { Ok(()) } else { admin_script(&script.join("; ")) }
        }
    }
}

/// A pretend computer for tests and the demo.
#[derive(Default)]
pub struct SimPc(pub std::sync::Mutex<(Vec<String>, Vec<(String, Entry)>)>);
impl SimPc { pub fn example() -> SimPc {
    let e = |k: &str, n: &str, on| Entry { kind: k.into(), name: n.into(), on, admin: k != "user" };
    SimPc(std::sync::Mutex::new((vec!["explorer.exe".into(), "lghub_agent.exe".into()], vec![("logitech".into(), e("user", "LGHUB", true)), ("logitech".into(), e("service", "LGHUBUpdaterService", true)), ("logitech".into(), e("service", "Other", false)), ("razer".into(), e("user", "RazerAppEngine", false))])))
} }
impl Host for SimPc {
    fn running(&self) -> Vec<String> { self.0.lock().unwrap().0.clone() }
    fn entries(&self, b: &Brand) -> Vec<Entry> { self.0.lock().unwrap().1.iter().filter(|e| e.0 == b.id).map(|e| e.1.clone()).collect() }
    fn installed(&self, _: &Brand) -> bool { false }
    fn close(&self, b: &Brand, _: bool) -> Res<()> { self.0.lock().unwrap().0.retain(|e| !b.exes.contains(&e.as_str())); Ok(()) }
    fn set_entries(&self, l: &[Entry], on: bool) -> Res<()> { for e in &mut self.0.lock().unwrap().1 { if l.iter().any(|x| x.name == e.1.name) { e.1.on = on; } } Ok(()) }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup_goes_off_and_exactly_that_comes_back() {
        let (pc, b) = (SimPc::example(), brand("logitech").unwrap());
        let kept = startup(&pc, b, false, &json!({})).unwrap();
        assert!(pc.entries(b).iter().all(|e| !e.on) && kept.as_array().unwrap().len() == 2);
        startup(&pc, b, true, &json!({ "logitech": kept })).unwrap();
        assert_eq!(pc.entries(b).iter().map(|e| e.on).collect::<Vec<_>>(), [true, true, false]);
    }
    #[test]
    fn running_apps_are_matched_by_exact_name() {
        assert_eq!(active(&["lghub_agent.exe".into()]).len(), 1);
        assert!(active(&["mylghub_agent.exe".into(), "lghub_updater.exe".into()]).is_empty());
    }
}
