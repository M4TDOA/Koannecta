//! Downloads the engines Koannecta builds on: OpenRGB for lighting and HeadsetControl for headsets.
//! The official files are used unmodified, and only if their SHA-256 matches.
use crate::model::Res;
use sha2::{Digest, Sha256};
use std::{fs::{self, File}, io::Read, path::{Path, PathBuf}, process::{Child, Command}, sync::Mutex, time::Duration};

pub const VERSION: &str = "1.1";
const URL: &str = "https://codeberg.org/OpenRGB/OpenRGB/releases/download/release_1.1/OpenRGB_1.1_Windows_64_8e16de2.zip";
const SHA256: &str = "63291726c6fc84eb479ef2ee752e97e1187f6ce9c49fd27eee40ded588a8172a";
const SIZE: u64 = 23_000_000;
static BUSY: Mutex<()> = Mutex::new(());

fn quiet(name: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let mut c = Command::new(PathBuf::from(root).join("System32").join(format!("{name}.exe"))); c.creation_flags(0x0800_0000); c
    }
    #[cfg(not(windows))]
    Command::new(name)
}
fn matches(p: &Path, want: &str) -> bool {
    let Ok(mut f) = File::open(p) else { return false };
    let (mut h, mut b) = (Sha256::new(), [0u8; 65536]);
    loop { match f.read(&mut b) { Ok(0) => break, Ok(n) => h.update(&b[..n]), Err(_) => return false } }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>() == want
}
/// The OpenRGB to use: ours, or one already installed.
pub fn find(dir: &Path) -> Option<PathBuf> {
    let mut v = vec![dir.join("OpenRGB").join("OpenRGB.exe")];
    if let Some(p) = std::env::var_os("ProgramFiles") { v.push(PathBuf::from(p).join("OpenRGB").join("OpenRGB.exe")); }
    v.into_iter().find(|p| p.is_file())
}
fn download(url: &str, to: &Path, size: u64, say: &dyn Fn(u32)) -> Res<()> {
    let _ = fs::remove_file(to);
    let failed = "The download did not finish. Check the internet connection and try again.";
    let mut c = quiet("curl").args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "20", "--max-time", "3600", "--retry", "2", "--max-filesize", "2000000000", "-o"]).arg(to).arg(url).spawn().map_err(|_| failed)?;
    loop {
        match c.try_wait() {
            Ok(Some(s)) if s.success() => return Ok(()),
            Ok(None) => { say((fs::metadata(to).map(|m| m.len()).unwrap_or(0) * 100 / size.max(1)).min(99) as u32); std::thread::sleep(Duration::from_millis(200)); }
            _ => { let _ = fs::remove_file(to); return Err(failed.into()); }
        }
    }
}
fn fetch(url: &str, want: &str, to: &Path, say: &dyn Fn(u32)) -> Res<()> {
    download(url, to, SIZE, say)?;
    if matches(to, want) { return Ok(()); }
    let _ = fs::remove_file(to);
    Err("The downloaded file failed verification and was deleted. Try again later.".into())
}
pub fn install(dir: &Path, say: &dyn Fn(u32)) -> Res<()> {
    let Ok(_one) = BUSY.try_lock() else { return Err("The installation is already running.".into()) };
    if find(dir).is_some() { return Ok(()); }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let (zip, tmp) = (dir.join("openrgb.zip"), dir.join("OpenRGB.new"));
    let r = fetch(URL, SHA256, &zip, say).and_then(|_| {
        say(100);
        let bad = "The lighting engine could not be unpacked.";
        let _ = fs::remove_dir_all(&tmp); fs::create_dir_all(&tmp).map_err(|_| bad)?;
        if !quiet("tar").arg("-xf").arg(&zip).arg("-C").arg(&tmp).status().is_ok_and(|s| s.success()) { return Err(bad.into()); }
        // The archive holds a single folder.
        let from = fs::read_dir(&tmp).map_err(|_| bad)?.flatten().map(|e| e.path()).find(|p| p.join("OpenRGB.exe").is_file()).ok_or(bad)?;
        let _ = fs::remove_dir_all(dir.join("OpenRGB"));
        fs::rename(from, dir.join("OpenRGB")).map_err(|_| bad.into())
    });
    let _ = fs::remove_file(&zip); let _ = fs::remove_dir_all(&tmp);
    r
}
const HEADSET: &str = "https://github.com/Sapd/HeadsetControl/releases/download/4.4.0/headsetcontrol-windows-x86_64.exe";
/// GitHub publishes a checksum with every release file. The download has to match the one for exactly this version.
pub fn checksum(release: &serde_json::Value) -> Option<String> {
    let a = release["assets"].as_array()?.iter().find(|a| a["browser_download_url"] == HEADSET)?;
    a["digest"].as_str()?.strip_prefix("sha256:").filter(|d| d.len() == 64).map(str::to_lowercase)
}
pub fn install_headset(dir: &Path) -> Res<()> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let (info, new) = (dir.join("release.json"), dir.join("headset.new"));
    let r = download("https://api.github.com/repos/Sapd/HeadsetControl/releases/tags/4.4.0", &info, 1, &|_| {}).and_then(|_| {
        let want = fs::read_to_string(&info).ok().and_then(|s| serde_json::from_str(&s).ok()).and_then(|v| checksum(&v)).ok_or("The checksum of the headset engine could not be read. Try again later.")?;
        fetch(HEADSET, &want, &new, &|_| {})?;
        fs::rename(&new, dir.join(crate::headset::FILES[0])).map_err(|e| e.to_string())
    });
    let _ = fs::remove_file(info); let _ = fs::remove_file(new); r
}
/// Keeps a file from being swapped between checking and running it.
fn hold(p: &Path) -> Res<File> {
    let mut o = fs::OpenOptions::new(); o.read(true);
    #[cfg(windows)] { use std::os::windows::fs::OpenOptionsExt; o.share_mode(1); }
    o.open(p).map_err(|e| e.to_string())
}
/// OpenRGB needs Microsoft's C++ runtime, which most gaming computers already have.
pub fn runtime(dir: &Path) -> Res<()> {
    let Some(root) = std::env::var_os("SystemRoot") else { return Ok(()) };
    if ["vcruntime140_1.dll", "msvcp140.dll"].iter().all(|f| PathBuf::from(&root).join("System32").join(f).is_file()) { return Ok(()); }
    let f = dir.join("vc_redist.x64.exe");
    let r = download("https://aka.ms/vs/17/release/vc_redist.x64.exe", &f, 25_000_000, &|_| {}).and_then(|_| {
        let _held = hold(&f)?;
        if !crate::windows::signed_by(&f, "Microsoft Corporation") { return Err("The Microsoft runtime failed verification and was deleted.".into()); }
        crate::windows::admin_run(&f, "/install /passive /norestart", false).map(|_| ())
    });
    let _ = fs::remove_file(f); r
}
/// The newest graphics driver, straight from NVIDIA. Its own setup window takes over from there.
pub fn nvidia(dir: &Path, url: &str, say: &dyn Fn(u32)) -> Res<()> {
    if !crate::updates::good_nvidia(url) { return Err("This is not an address of NVIDIA.".into()); }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let f = dir.join("nvidia-driver.exe");
    let r = download(url, &f, 900_000_000, say).and_then(|_| hold(&f)).and_then(|_held| if crate::windows::signed_by(&f, "NVIDIA Corporation") { crate::windows::admin_run(&f, "", false).map(|_| ()) } else { Err("The driver failed verification and was deleted.".into()) });
    let _ = fs::remove_file(f); r
}
/// Downloads a driver the motherboard maker listed, checks it against the maker's checksum and starts its setup.
pub fn maker_driver(dir: &Path, url: &str, sha: &str, say: &dyn Fn(u32)) -> Res<()> {
    let root = dir.join("drivers"); let _ = fs::remove_dir_all(&root); fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let (zip, out) = (root.join("driver.zip"), root.join("files"));
    download(url, &zip, 80_000_000, say)?;
    if !matches(&zip, sha) { let _ = fs::remove_file(&zip); return Err("The driver failed verification and was deleted.".into()); }
    let bad = "The driver could not be unpacked."; fs::create_dir_all(&out).map_err(|_| bad)?;
    if !quiet("tar").arg("-xf").arg(&zip).arg("-C").arg(&out).status().is_ok_and(|s| s.success()) { return Err(bad.into()); }
    let _ = fs::remove_file(&zip); // the unpacked files stay until the next driver, because some setups keep reading them
    match setup(&out) {
        Some(Setup::Program(p)) => { let _held = hold(&p)?; crate::windows::admin_run(&p, "", false).map(|_| ()) }
        Some(Setup::Files(d)) => crate::windows::admin_script(&format!("pnputil /add-driver '{}\\*.inf' /subdirs /install", d.to_string_lossy().replace('\'', "''"))),
        None => { crate::windows::open(&out.to_string_lossy()); Err("This package has no setup program. Its folder was opened for you.".into()) }
    }
}
/// Saves a BIOS file for the person to install from the BIOS itself. Koannecta never writes a BIOS.
pub fn bios(to: &Path, url: &str, sha: &str, say: &dyn Fn(u32)) -> Res<PathBuf> {
    let f = to.join(url.rsplit('/').next().unwrap_or("bios.zip")); download(url, &f, 18_000_000, say)?;
    if matches(&f, sha) { Ok(f) } else { let _ = fs::remove_file(&f); Err("The file failed verification and was deleted.".into()) }
}
#[derive(Debug, PartialEq)]
enum Setup { Program(PathBuf), Files(PathBuf) }
fn setup(dir: &Path) -> Option<Setup> {
    let (mut level, mut inf) = (vec![dir.to_path_buf()], None);
    // The one closest to the top is the real setup. Deeper ones are parts of it.
    for _ in 0..5 {
        let all: Vec<PathBuf> = level.iter().filter_map(|d| fs::read_dir(d).ok()).flatten().flatten().map(|e| e.path()).collect();
        let name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        for want in ["asussetup.exe", "setup.exe", "install.exe"] { if let Some(p) = all.iter().find(|p| name(p) == want && p.is_file()) { return Some(Setup::Program(p.clone())); } }
        let exe: Vec<&PathBuf> = all.iter().filter(|p| name(p).ends_with(".exe") && p.is_file()).collect();
        if exe.len() == 1 && inf.is_none() { return Some(Setup::Program(exe[0].clone())); }
        if inf.is_none() { inf = all.iter().find(|p| name(p).ends_with(".inf")).and_then(|p| p.parent()).map(PathBuf::from); }
        level = all.into_iter().filter(|p| p.is_dir()).collect();
    }
    inf.map(|_| Setup::Files(dir.into()))
}
pub const ARGS: [&str; 4] = ["--server", "--server-port", "6742", "--startminimized"];
pub fn start(exe: &Path) -> Res<Child> { Command::new(exe).current_dir(exe.parent().unwrap_or(Path::new("."))).args(ARGS).spawn().map_err(|_| "OpenRGB could not be started.".into()) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_checksum_belongs_to_the_exact_file() {
        let d = "a".repeat(64); let r = |u: &str| serde_json::json!({ "assets": [{ "browser_download_url": "https://github.com/x", "digest": "sha256:0" }, { "browser_download_url": u, "digest": format!("sha256:{d}") }] });
        assert_eq!(checksum(&r(HEADSET)), Some(d.clone())); assert_eq!(checksum(&r("https://github.com/other.exe")), None);
    }
    #[test]
    fn finds_the_right_setup() {
        let d = std::env::temp_dir().join(format!("ky-{}", std::process::id())); let _ = fs::remove_dir_all(&d);
        let put = |p: &str| { let p = d.join(p); fs::create_dir_all(p.parent().unwrap()).unwrap(); fs::write(p, "").unwrap(); };
        put("a/pkg/WIN/x.inf"); assert_eq!(setup(&d.join("a")), Some(Setup::Files(d.join("a"))));
        put("a/pkg/AsusSetup.exe"); put("a/pkg/WIN/setup.exe"); assert_eq!(setup(&d.join("a")), Some(Setup::Program(d.join("a/pkg/AsusSetup.exe"))));
        put("b/readme.txt"); assert_eq!(setup(&d.join("b")), None); let _ = fs::remove_dir_all(d);
    }
    #[test]
    fn a_wrong_file_is_refused_and_deleted() {
        let d = std::env::temp_dir().join(format!("sy-{}", std::process::id())); fs::create_dir_all(&d).unwrap();
        let p = d.join("f"); fs::write(&p, "abc").unwrap();
        assert!(matches(&p, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad") && !matches(&p, SHA256));
        assert!(fetch("https://registry.npmjs.org/is-odd/latest", SHA256, &p, &|_| {}).is_err() && !p.exists());
        assert!(fetch("http://registry.npmjs.org/is-odd/latest", SHA256, &p, &|_| {}).is_err());
        let _ = fs::remove_dir_all(d);
    }
}
