//! Drivers and BIOS versions straight from the motherboard maker, for exactly the board in this computer.
//! ASUS and MSI answer with a list that includes a SHA-256 for every file. Other makers only have a website.
use crate::model::Res;
use serde_json::{json, Value};

const HOSTS: [&str; 4] = ["dlcdnets.asus.com", "dlsvr04.asus.com", "download.msi.com", "download-2.msi.com"];

/// Asks the maker. Everything is brought to one flat list: group, title, version, date, size, url, sha.
pub fn script(maker: &str, product: &str) -> Option<String> {
    let m = maker.to_lowercase(); let q = |s: &str| s.replace('\'', "''");
    let head = "$ErrorActionPreference='SilentlyContinue'; $ProgressPreference='SilentlyContinue'; [Net.ServicePointManager]::SecurityProtocol='Tls12'; $f=@(); $b=@(); $ua='Koannecta (+https://github.com/M4TDOA/Koannecta)';";
    let tail = " @{files=$f;bios=$b} | ConvertTo-Json -Depth 4 -Compress";
    if m.contains("asus") {
        return Some(format!(r#"{head} $p=[uri]::EscapeDataString('{}'); $os=$(if([Environment]::OSVersion.Version.Build -ge 22000){{52}}else{{45}})
$u='https://www.asus.com/support/api/product.asmx/'
$r=Invoke-RestMethod -UserAgent $ua -TimeoutSec 30 ($u+"GetPDDrivers?website=global&model=$p&pdhashedid=&cpu=&osid=$os")
foreach($g in $r.Result.Obj){{ foreach($x in ($g.Files | Select-Object -First 12)){{ $f+=@{{group=[string]$g.Name;title=[string]$x.Title;version=[string]$x.Version;date=[string]$x.ReleaseDate;size=[string]$x.FileSize;url=[string]$x.DownloadUrl.Global;sha=[string]$x.sha256}} }} }}
$r=Invoke-RestMethod -UserAgent $ua -TimeoutSec 30 ($u+"GetPDBIOS?website=global&model=$p&pdhashedid=&cpu=")
foreach($g in $r.Result.Obj){{ if($g.Name -eq 'BIOS'){{ foreach($x in ($g.Files | Where-Object {{$_.IsRelease -eq '1'}} | Select-Object -First 5)){{ $b+=@{{version=[string]$x.Version;date=[string]$x.ReleaseDate;size=[string]$x.FileSize;url=[string]$x.DownloadUrl.Global;sha=[string]$x.sha256}} }} }} }}
{tail}"#, q(product)));
    }
    if m.contains("micro-star") || m.contains("msi") {
        let slug = product.split('(').next().unwrap_or("").trim().replace(' ', "-");
        return Some(format!(r#"{head} $p=[uri]::EscapeDataString('{}'); $u='https://www.msi.com/api/v1/product/support/panel?product='+$p+'&type='
$r=(Invoke-RestMethod -UserAgent $ua -TimeoutSec 30 ($u+'driver')).result.downloads
foreach($g in $r.type_title){{ foreach($x in ($r.$g | Select-Object -First 12)){{ $f+=@{{group=[string]$g;title=[string]$x.download_title;version=[string]$x.download_version;date=[string]$x.download_release;size=[string]$x.download_size;url=[string]$x.download_url;sha=[string]$x.download_sha256}} }} }}
$r=(Invoke-RestMethod -UserAgent $ua -TimeoutSec 30 ($u+'bios')).result.downloads
foreach($g in $r.type_title){{ foreach($x in ($r.$g | Select-Object -First 5)){{ $b+=@{{version=[string]$x.download_version;date=[string]$x.download_release;size=[string]$x.download_size;url=[string]$x.download_url;sha=[string]$x.download_sha256}} }} }}
{tail}"#, q(&slug)));
    }
    None
}

fn nums(s: &str) -> Vec<u64> { s.trim_start_matches(['v', 'V']).split(['.', '_', '-']).map_while(|p| p.parse().ok()).collect() }
fn sha(s: &str) -> Option<String> { let h: String = s.trim().chars().take(64).collect(); (h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| h.to_lowercase()) }
/// A clean address on one of the makers' download servers.
pub fn address(u: &str) -> Option<String> { let u = u.split('?').next()?.trim(); let host = u.strip_prefix("https://")?.split('/').next()?; (HOSTS.contains(&host) && u.to_lowercase().ends_with(".zip") && !u.contains([' ', '"', '\''])).then(|| u.to_string()) }
fn size(s: &str) -> String { s.parse::<u64>().map_or(s.to_string(), |n| format!("{} MB", (n / 1_048_576).max(1))) }

/// What kind of part a list belongs to: our name, the Windows device classes, and whether most computers need it.
fn part(group: &str, title: &str) -> Option<(&'static str, &'static [&'static str], bool)> {
    let (g, t) = (group.to_lowercase(), title.to_lowercase());
    if g.contains("utilit") || g.contains("software") || g.contains("manual") { return None; }
    if t.contains("bluetooth") || g.contains("bluetooth") { return Some(("Bluetooth", &["BLUETOOTH"], true)); }
    if t.contains("wifi") || t.contains("wi-fi") || t.contains("wlan") || t.contains("wireless") || g.contains("wireless") { return Some(("Wi-Fi", &["NET"], true)); }
    if g.contains("sata") || t.contains("raid") { return Some(("RAID", &["SCSIADAPTER", "HDC"], false)); }
    if g.contains("lan") { return Some(("Network", &["NET"], true)); }
    if g.contains("audio") { return Some(("Sound", &["MEDIA"], true)); }
    if g.contains("vga") { return Some(("Built-in graphics", &["DISPLAY"], true)); }
    // Makers also file other parts here, such as the NPU, with version numbers of their own.
    if g.contains("chipset") && t.contains("chipset") { return Some(("Chipset", &["SYSTEM"], true)); }
    if g.contains("thunderbolt") || t.contains("thunderbolt") || t.contains("usb4") { return Some(("Thunderbolt", &["SYSTEM", "USB"], false)); }
    None
}
/// Boards are sold with parts from different makers, and the list holds drivers for all of them.
const CHIPS: [(&str, &[&str]); 7] = [("Realtek", &["realtek", "rtl", "rtk"]), ("MediaTek", &["mediatek", "mtk"]), ("Intel", &["intel"]), ("AMD", &["amd", "advanced micro"]), ("Qualcomm", &["qualcomm", "atheros"]), ("Broadcom", &["broadcom"]), ("Marvell", &["marvell", "aquantia"])];
fn chip(s: &str) -> Option<&'static str> { let s = s.to_lowercase(); CHIPS.iter().find(|c| c.1.iter().any(|w| s.contains(w))).map(|c| c.0) }

/// Picks the newest driver for each part that is really in this computer, next to what is installed.
pub fn choose(raw: &Value, scan: &Value) -> Value {
    let have: Vec<&Value> = scan["installed"].as_array().into_iter().flatten().collect();
    let packages: Vec<&Value> = scan["packages"].as_array().into_iter().flatten().collect();
    let t = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let mut out: Vec<Value> = vec![];
    for f in raw["files"].as_array().into_iter().flatten() {
        let (title, version) = (t(f, "title"), t(f, "version"));
        let Some((name, classes, common)) = part(&t(f, "group"), &title) else { continue };
        let (Some(url), Some(sha)) = (address(&t(f, "url")), sha(&t(f, "sha"))) else { continue };
        let c = chip(&title).or_else(|| chip(&url)).unwrap_or("");
        let same: Vec<&&Value> = have.iter().filter(|d| classes.contains(&t(d, "kind").to_uppercase().as_str()) && !c.is_empty() && (chip(&t(d, "name")) == Some(c) || chip(&t(d, "maker")) == Some(c))).collect();
        if common && same.is_empty() && name != "Chipset" { continue; }
        let id = format!("{name} {c}"); let new = nums(&version);
        // The list is newest first in most cases, but not always.
        if let Some(o) = out.iter_mut().find(|o| o["id"] == id) { if nums(&t(o, "version")) >= new { continue; } *o = Value::Null; }
        let mut now = same.iter().map(|d| t(d, "version")).filter(|v| nums(v).len() == new.len() && nums(v).first() == new.first()).max_by_key(|v| nums(v)).unwrap_or_default();
        if name == "Chipset" { now = packages.iter().filter(|p| { let n = t(p, "name").to_lowercase(); n.contains("chipset") && chip(&n) == Some(c) }).map(|p| t(p, "version")).max_by_key(|v| nums(v)).unwrap_or(now); }
        let state = if now.is_empty() { "unknown" } else if nums(&now) >= new { "current" } else { "newer" };
        out.push(json!({ "id": id, "part": name, "chip": c, "title": title, "version": version, "have": now, "state": state, "optional": !common || name == "Built-in graphics", "date": t(f, "date"), "size": size(&t(f, "size")), "url": url, "sha": sha }));
    }
    out.retain(|o| !o.is_null());
    let order = ["newer", "unknown", "current"]; out.sort_by_key(|o| (o["optional"].as_bool(), order.iter().position(|s| o["state"] == *s)));
    let bios = raw["bios"].as_array().into_iter().flatten().filter_map(|b| Some(json!({ "version": t(b, "version"), "date": t(b, "date"), "size": size(&t(b, "size")), "url": address(&t(b, "url"))?, "sha": sha(&t(b, "sha"))? }))).max_by_key(|b| t(b, "date")).map(|mut b| {
        let now = t(&scan["board"], "bios"); let digits = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>().parse::<u64>().unwrap_or(0);
        // MSI numbers look like 7D73v1K, so only plain numbers are compared.
        b["newer"] = if now.chars().all(|c| c.is_ascii_digit()) && !now.is_empty() { json!(digits(&t(&b, "version")) > digits(&now)) } else { json!(!now.to_lowercase().contains(&t(&b, "version").to_lowercase())) }; b["have"] = json!(now); b });
    json!({ "drivers": out, "bios": bios })
}
/// Finds a file of the last scan again, so the window can only ever ask for files the maker listed.
pub fn pick(scan: &Value, id: &str) -> Res<(String, String)> {
    let f = if id == "bios" { &scan["makers"]["bios"] } else { scan["makers"]["drivers"].as_array().into_iter().flatten().find(|d| d["id"] == id).unwrap_or(&Value::Null) };
    match (f["url"].as_str(), f["sha"].as_str()) { (Some(u), Some(s)) => Ok((u.into(), s.into())), _ => Err("This driver is not in the last scan. Scan again.".into()) }
}

/// The same shape as the real answer, for the demo and tests.
pub fn example() -> Value {
    let h = "ab".repeat(32); let f = |g: &str, t: &str, v: &str, d: &str, s: &str, u: &str| json!({ "group": g, "title": t, "version": v, "date": d, "size": s, "url": format!("https://dlcdnets.asus.com/pub/{u}.zip?model=EXAMPLE BOARD"), "sha": h });
    json!({ "files": [f("LAN", "RTL 8125 LAN driver", "1125.31.50.603", "2026/12/18", "7.59 MB", "lan"), f("LAN", "RTL 8125 LAN driver", "1125.21.903.2024", "2025/01/18", "7.1 MB", "old"), f("Wireless", "MediaTek WiFi Driver", "3.5.0.1349", "2026/03/06", "10.72 MB", "wifi"), f("Wireless", "Intel WiFi Driver", "23.1.0", "2026/03/06", "40 MB", "iwifi"), f("Chipset", "AMD Chipset Driver", "8.09.10.2141", "2026/12/11", "79.6 MB", "chip"), f("Chipset", "AMD NPU driver", "32.0.203.242", "2026/12/12", "30 MB", "npu"), f("Audio", "Realtek Audio Driver", "6.0.9888.1", "2025/12/18", "132.2 MB", "audio"), f("SATA", "AMD AM5 RAID driver", "9.3.3.245", "2025/12/31", "396 KB", "raid"), f("Software and Utility", "Some app", "3.0", "2025/09/04", "162 MB", "app")],
        "bios": [{ "version": "4016", "date": "2026/12/10", "size": "17.44 MB", "url": "https://dlcdnets.asus.com/pub/bios.zip", "sha": h }] })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn scan() -> Value { json!({ "board": { "bios": "3602" }, "packages": [{ "name": "AMD Chipset Software", "version": "7.01.01.100" }],
        "installed": [{ "name": "Realtek Gaming 2.5GbE Family Controller", "maker": "Realtek", "version": "1125.21.903.2024", "kind": "NET" }, { "name": "MediaTek Wi-Fi 6E MT7922", "maker": "MediaTek, Inc.", "version": "3.5.0.1349", "kind": "NET" }, { "name": "Realtek High Definition Audio", "maker": "Realtek", "version": "6.0.9500.1", "kind": "MEDIA" }] }) }
    #[test]
    fn only_drivers_for_parts_that_are_there() {
        let v = choose(&example(), &scan()); let l: Vec<(String, String, String)> = v["drivers"].as_array().unwrap().iter().map(|d| (d["id"].as_str().unwrap().into(), d["state"].as_str().unwrap().into(), d["version"].as_str().unwrap().into())).collect();
        let s = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        assert_eq!(l, [s("Network Realtek", "newer", "1125.31.50.603"), s("Chipset AMD", "newer", "8.09.10.2141"), s("Sound Realtek", "newer", "6.0.9888.1"), s("Wi-Fi MediaTek", "current", "3.5.0.1349"), s("RAID AMD", "unknown", "9.3.3.245")]);
        assert_eq!((v["bios"]["newer"].clone(), v["bios"]["have"].clone()), (json!(true), json!("3602")));
        assert!(pick(&json!({ "makers": v }), "bios").is_ok() && pick(&json!({}), "bios").is_err());
    }
    #[test]
    fn only_the_makers_own_servers() {
        assert_eq!(address("https://dlcdnets.asus.com/pub/a.zip?model=TUF GAMING").as_deref(), Some("https://dlcdnets.asus.com/pub/a.zip"));
        for u in ["http://dlcdnets.asus.com/a.zip", "https://dlcdnets.asus.com.evil.test/a.zip", "https://evil.test/a.zip", "https://download.msi.com/a.exe"] { assert_eq!(address(u), None, "{u}"); }
        assert_eq!(sha(&format!("{}<br>", "A".repeat(64))), Some("a".repeat(64))); assert_eq!(sha("abc"), None);
    }
    #[test]
    fn board_names_cannot_break_the_script() { assert!(script("ASUSTeK COMPUTER INC.", "X'; evil").unwrap().contains("'X''; evil'")); assert!(script("Micro-Star International Co., Ltd.", "MPG B650I EDGE WIFI (MS-7D73)").unwrap().contains("'MPG-B650I-EDGE-WIFI'")); assert!(script("ASRock", "x").is_none()); }
}
