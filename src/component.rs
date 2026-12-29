//! Downloads OpenRGB, the lighting engine, and starts it. The official file is used unmodified, and only if its SHA-256 matches.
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
fn fetch(url: &str, want: &str, to: &Path, say: &dyn Fn(u32)) -> Res<()> {
    let _ = fs::remove_file(to);
    let failed = "The lighting engine could not be downloaded. Check the internet connection and try again.";
    let mut c = quiet("curl").args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "20", "--max-time", "900", "--retry", "2", "--max-filesize", "80000000", "-o"]).arg(to).arg(url).spawn().map_err(|_| failed)?;
    loop {
        match c.try_wait() {
            Ok(Some(s)) if s.success() => break,
            Ok(None) => { say((fs::metadata(to).map(|m| m.len()).unwrap_or(0) * 100 / SIZE).min(99) as u32); std::thread::sleep(Duration::from_millis(200)); }
            _ => { let _ = fs::remove_file(to); return Err(failed.into()); }
        }
    }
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
pub const ARGS: [&str; 4] = ["--server", "--server-port", "6742", "--startminimized"];
pub fn start(exe: &Path) -> Res<Child> { Command::new(exe).current_dir(exe.parent().unwrap_or(Path::new("."))).args(ARGS).spawn().map_err(|_| "OpenRGB could not be started.".into()) }

#[cfg(test)]
mod tests {
    use super::*;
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
