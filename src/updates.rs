//! Drivers for the whole computer: what is missing, what Windows Update offers, and the newest graphics driver from its maker.
//! Nothing comes from third-party driver collections.
use crate::model::Res;
use serde_json::{json, Value};

/// Reads the computer and asks Windows Update. Changes nothing.
pub const SCAN: &str = r#"
$ErrorActionPreference='SilentlyContinue'; $ProgressPreference='SilentlyContinue'
$r=@{problems=@();updates=@();installed=@();error=''}
$r.problems=@(Get-CimInstance Win32_PnPEntity | Where-Object {$_.ConfigManagerErrorCode -and $_.ConfigManagerErrorCode -notin 22,45} | ForEach-Object {@{name=[string]$_.Name;id=[string]$_.PNPDeviceID;code=[int]$_.ConfigManagerErrorCode}})
$r.installed=@(Get-CimInstance Win32_PnPSignedDriver | Where-Object {$_.DriverVersion -and $_.DeviceName} | ForEach-Object {@{name=[string]$_.DeviceName;maker=[string]$_.DriverProviderName;version=[string]$_.DriverVersion;date=$(if($_.DriverDate){$_.DriverDate.ToString('yyyy-MM-dd')}else{''});kind=[string]$_.DeviceClass}})
$r.gpus=@(Get-CimInstance Win32_VideoController | ForEach-Object {@{name=[string]$_.Name;version=[string]$_.DriverVersion}})
$b=Get-CimInstance Win32_BaseBoard; $i=Get-CimInstance Win32_BIOS
$r.board=@{maker=[string]$b.Manufacturer;product=[string]$b.Product;bios=[string]$i.SMBIOSBIOSVersion;date=$(if($i.ReleaseDate){$i.ReleaseDate.ToString('yyyy-MM-dd')}else{''})}
$r.packages=@(Get-ItemProperty 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*','HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*' | Where-Object {$_.DisplayName -match 'chipset'} | ForEach-Object {@{name=[string]$_.DisplayName;version=[string]$_.DisplayVersion}})
$r.cpu=[string](Get-CimInstance Win32_Processor | Select-Object -First 1).Name
try{
 $s=(New-Object -ComObject Microsoft.Update.Session).CreateUpdateSearcher(); $seen=@{}
 foreach($q in "IsInstalled=0 and IsHidden=0 and Type='Driver'","IsInstalled=0 and IsHidden=0 and Type='Driver' and DeploymentAction='OptionalInstallation'"){
  try{ foreach($u in $s.Search($q).Updates){ $id=$u.Identity.UpdateID; if(!$seen[$id]){ $seen[$id]=1
   $r.updates+=@{id=$id;title=[string]$u.Title;maker=[string]$u.DriverProvider;model=[string]$u.DriverModel;date=$(if($u.DriverVerDate){$u.DriverVerDate.ToString('yyyy-MM-dd')}else{''});size=[long]$u.MaxDownloadSize} } } }
  catch{ if($q -notmatch 'Optional'){ throw } } }
}catch{ $r.error='Windows Update could not be asked for drivers. '+$_.Exception.Message }
if($r.gpus | Where-Object {$_.name -match 'GeForce (RTX|GTX 16)'}){ try{
 $n=(Invoke-RestMethod -TimeoutSec 20 'https://gfwsl.geforce.com/services_toolkit/services/com/nvidia/services/AjaxDriverService.php?func=DriverManualLookup&psid=131&pfid=1092&osID=135&languageCode=1033&isWHQL=0&beta=null&dltype=-1&dch=1&upCRD=0&qnf=0&ctk=null').IDS[0].downloadInfo
 $r.nvidia=@{name=[uri]::UnescapeDataString($n.Name);version=[string]$n.Version;date=[string]$n.ReleaseDateTime;size=[string]$n.DownloadURLFileSize;url=[string]$n.DownloadURL} }catch{} }
$r | ConvertTo-Json -Depth 5 -Compress
"#;

/// Installs chosen updates through Windows Update, after a restore point. Runs with administrator permission.
pub fn install_script(ids: &[String], log: &str) -> Res<String> {
    if ids.is_empty() || ids.iter().any(|i| i.len() != 36 || !i.chars().all(|c| c.is_ascii_hexdigit() || c == '-')) { return Err("Select at least one driver.".into()); }
    let list = ids.iter().map(|i| format!("'{i}'")).collect::<Vec<_>>().join(",");
    let log = log.replace('\'', "''");
    Ok(format!(r#"$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; $want=@({list}); $log='{log}'
function Say($s,$n,$of,$t){{ [IO.File]::WriteAllText($log,(@{{state=$s;at=$n;of=$of;title=$t}}|ConvertTo-Json -Compress)) }}
try{{
 Say 'prepare' 0 $want.Count ''
 try{{ Checkpoint-Computer -Description 'Before Koannecta drivers' -RestorePointType DEVICE_DRIVER_INSTALL }}catch{{}}
 $s=New-Object -ComObject Microsoft.Update.Session; $f=$s.CreateUpdateSearcher(); $all=@{{}}
 foreach($q in "IsInstalled=0 and Type='Driver'","IsInstalled=0 and Type='Driver' and DeploymentAction='OptionalInstallation'"){{ try{{ foreach($u in $f.Search($q).Updates){{ $all[$u.Identity.UpdateID]=$u }} }}catch{{}} }}
 $i=0; $ok=0; $restart=$false; $bad=@()
 foreach($id in $want){{ $u=$all[$id]; $i++; if(!$u){{ $bad+=$id; continue }}
  Say 'install' $i $want.Count $u.Title
  try{{ if(!$u.EulaAccepted){{$u.AcceptEula()}}
   $c=New-Object -ComObject Microsoft.Update.UpdateColl; [void]$c.Add($u)
   $d=$s.CreateUpdateDownloader(); $d.Updates=$c; [void]$d.Download()
   $n=$s.CreateUpdateInstaller(); $n.Updates=$c; $x=$n.Install()
   if($x.ResultCode -in 2,3){{$ok++; if($x.RebootRequired){{$restart=$true}}}}else{{$bad+=$u.Title}} }}catch{{$bad+=$u.Title}} }}
 [IO.File]::WriteAllText($log,(@{{state='done';ok=$ok;restart=$restart;failed=@($bad)}}|ConvertTo-Json -Compress))
}}catch{{ [IO.File]::WriteAllText($log,(@{{state='done';ok=0;restart=$false;failed=@($_.Exception.Message)}}|ConvertTo-Json -Compress)) }}"#))
}

/// NVIDIA's own number from the one Windows shows: 32.0.15.8157 is 581.57.
pub fn nvidia_version(w: &str) -> Option<String> { let d: String = w.chars().filter(char::is_ascii_digit).collect(); let t = d.get(d.len().checked_sub(5)?..)?; Some(format!("{}.{}", &t[..3], &t[3..])) }
fn newer(a: &str, b: &str) -> bool { let n = |s: &str| s.split('.').map(|p| p.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>(); n(a) > n(b) }
fn meaning(code: i64) -> &'static str { match code { 28 => "No driver is installed.", 10 | 31 | 43 => "The device could not start.", 1 | 18 => "The driver has to be installed again.", 14 => "Restart the computer to finish.", 39 | 52 => "The driver is damaged or not signed.", _ => "The device has a problem." } }
fn support(maker: &str) -> &'static str {
    let m = maker.to_lowercase();
    [("asus", "https://www.asus.com/support/download-center/"), ("micro-star", "https://www.msi.com/support/download"), ("msi", "https://www.msi.com/support/download"), ("gigabyte", "https://www.gigabyte.com/Support/Consumer"), ("asrock", "https://www.asrock.com/support/index.asp"), ("lenovo", "https://support.lenovo.com/"), ("dell", "https://www.dell.com/support/home/"), ("hp", "https://support.hp.com/drivers"), ("hewlett", "https://support.hp.com/drivers"), ("acer", "https://www.acer.com/support")].iter().find(|s| m.contains(s.0)).map_or("", |s| s.1)
}
/// Turns the raw scan into what the page shows.
pub fn digest(mut v: Value, maker: Value) -> Value {
    v["makers"] = crate::makers::choose(&maker, &v);
    for p in v["problems"].as_array_mut().into_iter().flatten() { let c = p["code"].as_i64().unwrap_or(0); p["text"] = json!(meaning(c)); if p["name"].as_str().unwrap_or("").is_empty() { p["name"] = json!("Unknown device"); } }
    let have = v["gpus"].as_array().into_iter().flatten().find(|g| g["name"].as_str().unwrap_or("").contains("GeForce")).cloned();
    let mut gpu = Value::Null;
    if let (Some(g), Some(new)) = (have, v["nvidia"]["version"].as_str()) {
        let now = nvidia_version(g["version"].as_str().unwrap_or("")).unwrap_or_default();
        // The lookup also serves workstation drivers. Only a GeForce driver is offered.
        if v["nvidia"]["name"].as_str().unwrap_or("").contains("GeForce") && good_nvidia(v["nvidia"]["url"].as_str().unwrap_or("")) { gpu = json!({ "name": g["name"], "have": now, "latest": new, "newer": newer(new, &now), "date": v["nvidia"]["date"], "size": v["nvidia"]["size"], "url": v["nvidia"]["url"] }); }
    }
    let mut links = vec![];
    let maker = v["board"]["maker"].as_str().unwrap_or("").to_string();
    if !support(&maker).is_empty() { links.push(json!({ "name": format!("{} {}", maker, v["board"]["product"].as_str().unwrap_or("")), "what": if v["makers"]["drivers"].as_array().is_some_and(|a| !a.is_empty()) { "Manuals and other downloads" } else { "Motherboard drivers and BIOS" }, "id": "board" })); }
    let cpu = v["cpu"].as_str().unwrap_or(""); let names = v["gpus"].to_string();
    if cpu.contains("AMD") || names.contains("Radeon") { links.push(json!({ "name": "AMD", "what": if names.contains("Radeon") { "Chipset and Radeon graphics" } else { "Chipset" }, "id": "amd" })); }
    if cpu.contains("Intel") || names.contains("Intel") { links.push(json!({ "name": "Intel", "what": "Chipset, graphics, network and Bluetooth", "id": "intel" })); }
    v["gpu"] = gpu; v["links"] = json!(links); v["installed"].as_array_mut().map(|a| { a.sort_by_key(|d| (d["kind"].as_str().unwrap_or("").to_string(), d["name"].as_str().unwrap_or("").to_lowercase())); a.dedup_by(|a, b| a["name"] == b["name"] && a["version"] == b["version"]); });
    v["links_board"] = json!(support(&maker)); v
}
pub fn good_nvidia(u: &str) -> bool { u.strip_prefix("https://").and_then(|r| r.split('/').next()).is_some_and(|h| h.ends_with(".nvidia.com")) && u.ends_with(".exe") }

/// An example for the demo.
pub fn example() -> Value { digest(json!({
    "problems": [{ "name": "PCI Encryption/Decryption Controller", "id": "PCI\\VEN_1022", "code": 28 }],
    "updates": [{ "id": "00000000-0000-0000-0000-000000000001", "title": "Example Corp. Net 10.68.815.2025", "maker": "Example Corp.", "model": "2.5GbE Controller", "date": "2026-10-02", "size": 11400000 }, { "id": "00000000-0000-0000-0000-000000000002", "title": "Example Audio Extension 6.0.9700.1", "maker": "Example Audio", "model": "High Definition Audio", "date": "2026-08-19", "size": 48200000 }],
    "installed": [{ "name": "2.5GbE Controller", "maker": "Example Corp.", "version": "10.63.1014.2022", "date": "2022-10-14", "kind": "NET" }, { "name": "Realtek Gaming 2.5GbE", "maker": "Realtek", "version": "1125.21.903.2024", "date": "2025-01-18", "kind": "NET" }, { "name": "MediaTek Wi-Fi 6E", "maker": "MediaTek", "version": "3.5.0.1349", "date": "2026-03-06", "kind": "NET" }, { "name": "Realtek Audio", "maker": "Realtek", "version": "6.0.9500.1", "date": "2024-03-06", "kind": "MEDIA" }, { "name": "High Definition Audio", "maker": "Microsoft", "version": "10.0.26100.1", "date": "2024-04-01", "kind": "MEDIA" }],
    "gpus": [{ "name": "NVIDIA GeForce RTX 5070", "version": "32.0.15.8157" }], "nvidia": { "name": "GeForce Game Ready Driver", "version": "591.44", "date": "Tue Dec 01, 2026", "size": "880 MB", "url": "https://us.download.nvidia.com/example.exe" },
    "board": { "maker": "Example Boards", "product": "B850", "bios": "1201", "date": "2026-05-01" }, "cpu": "AMD Ryzen 7", "error": "", "packages": [] }), crate::makers::example()) }
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn graphics_versions() {
        assert_eq!(nvidia_version("32.0.15.8157").as_deref(), Some("581.57")); assert_eq!(nvidia_version("1.2"), None);
        assert!(newer("591.44", "581.57") && !newer("581.57", "581.57"));
        assert!(good_nvidia("https://us.download.nvidia.com/a.exe")); for u in ["http://us.download.nvidia.com/a.exe", "https://nvidia.com.evil.test/a.exe", "https://evil.test/x.nvidia.com/a.exe"] { assert!(!good_nvidia(u)); }
        let e = example(); assert_eq!((e["gpu"]["have"].clone(), e["gpu"]["newer"].clone(), e["problems"][0]["text"].clone()), (json!("581.57"), json!(true), json!("No driver is installed.")));
    }
    #[test]
    fn only_update_numbers_reach_the_script() {
        assert!(install_script(&["'; Remove-Item C:\\ -Recurse #aaaaaaaaaaa".into()], "x").is_err() && install_script(&[], "x").is_err());
        assert!(install_script(&["00000000-0000-0000-0000-000000000001".into()], "C:\\O'Neil\\log").unwrap().contains("O''Neil"));
    }
}
