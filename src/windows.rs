//! Settings Windows itself keeps: pointer, keyboard and displays. They work for every brand.
use crate::model::*;
use serde_json::Value;

/// Reads and changes one Windows value. Split from the settings so those can be tested anywhere.
pub trait Os: Send + Sync {
    fn get(&self, id: &str) -> Option<i64>;
    fn put(&self, id: &str, n: i64) -> Res<()>;
}

/// id, label, group, lowest, highest (0 to 1 is on/off), unit, help
type Row = (&'static str, &'static str, &'static str, i64, i64, &'static str, &'static str);
const POINTER: [Row; 7] = [
    ("speed", "Pointer speed", "Pointer", 1, 20, "", "10 is the Windows default and moves one pixel per count from the mouse."),
    ("accel", "Enhance pointer precision", "Pointer", 0, 1, "", "Mouse acceleration. Most players keep this off, so the same movement always gives the same distance."),
    ("double", "Double-click time", "Buttons", 200, 900, "ms", ""),
    ("swap", "Swap left and right buttons", "Buttons", 0, 1, "", ""),
    ("lines", "Lines per scroll step", "Wheel", 1, 20, "", ""),
    ("chars", "Characters per sideways scroll step", "Wheel", 1, 20, "", ""),
    ("hover", "Scroll windows under the pointer", "Wheel", 0, 1, "", ""),
];
const TYPING: [Row; 5] = [
    ("delay", "Delay before a held key repeats", "Repeat", 0, 3, "", "0 is about 250 ms and 3 is about 1 second."),
    ("rate", "Repeat rate", "Repeat", 0, 31, "", "31 is the fastest, about 30 characters per second."),
    ("sticky", "Shift five times turns on Sticky Keys", "Shortcuts", 0, 1, "", "Turn off to stop Sticky Keys from interrupting games."),
    ("filter", "Holding right Shift turns on Filter Keys", "Shortcuts", 0, 1, "", ""),
    ("toggle", "Holding Num Lock turns on Toggle Keys", "Shortcuts", 0, 1, "", ""),
];
const SCREEN: [(&str, &str, &str, u8); 7] = [("vcp16", "Brightness", "Picture", 0x10), ("vcp18", "Contrast", "Picture", 0x12), ("vcp135", "Sharpness", "Picture", 0x87), ("vcp22", "Red", "Color balance", 0x16), ("vcp24", "Green", "Color balance", 0x18), ("vcp26", "Blue", "Color balance", 0x1A), ("vcp98", "Speaker volume", "Sound", 0x62)];

pub struct System { info: Info, rows: &'static [Row], os: std::sync::Arc<dyn Os> }
pub fn devices(os: std::sync::Arc<dyn Os>) -> Vec<System> {
    let i = |key: &str, name: &str, kind| Info { key: key.into(), name: name.into(), brand: "Windows".into(), kind, via: "Windows settings", note: "Applies to every device of this type.".into(), ..Default::default() };
    vec![System { info: i("windows:pointer", "Pointer", "pointer"), rows: &POINTER, os: os.clone() }, System { info: i("windows:typing", "Typing", "typing"), rows: &TYPING, os }]
}
impl Driver for System {
    fn info(&self) -> &Info { &self.info }
    fn settings(&mut self) -> Vec<Setting> {
        self.rows.iter().filter_map(|r| self.os.get(r.0).map(|n| if r.4 == 1 { Setting::new(r.0, r.1, r.2, Kind::Toggle, n != 0) } else { Setting::new(r.0, r.1, r.2, Kind::Range { min: r.3, max: r.4, step: if r.5 == "ms" { 50 } else { 1 }, unit: r.5 }, n.clamp(r.3, r.4)) }.help(r.6))).collect()
    }
    fn set(&mut self, id: &str, v: &Value) -> Res<()> {
        let r = self.rows.iter().find(|r| r.0 == id).ok_or("Unknown setting.")?;
        self.os.put(id, if r.4 == 1 { flag(v)? as i64 } else { within(v, r.3, r.4)? })
    }
}

/// What a display can do, by its Windows name such as \\.\DISPLAY1.
pub trait Panel: Send {
    fn vcp(&self, code: u8) -> Option<(i64, i64)>;
    fn set_vcp(&self, code: u8, n: i64) -> Res<()>;
    fn hz(&self) -> Option<(i64, Vec<i64>)>;
    fn set_hz(&self, hz: i64) -> Res<()>;
}
pub struct Display { info: Info, panel: Box<dyn Panel>, codes: Vec<u8> }
impl Display {
    pub fn new(id: &str, name: &str, panel: Box<dyn Panel>) -> Display {
        let codes = SCREEN.iter().map(|s| s.3).filter(|c| panel.vcp(*c).is_some_and(|v| v.1 > 0)).collect::<Vec<_>>();
        let note = if codes.is_empty() { "This display does not share its picture controls. Look for DDC/CI in the display's own menu." } else { "" };
        Display { info: Info { key: format!("display:{}", id.to_lowercase()), name: if name.is_empty() { "Display".into() } else { name.into() }, kind: "display", via: "DDC/CI", note: note.into(), ..Default::default() }, panel, codes }
    }
}
impl Driver for Display {
    fn info(&self) -> &Info { &self.info }
    fn settings(&mut self) -> Vec<Setting> {
        let mut v = vec![];
        if let Some((now, all)) = self.panel.hz() { if !all.is_empty() { v.push(Setting::new("hz", "Refresh rate", "Picture", Kind::Choice { options: all.iter().map(|h| opt(*h, format!("{h} Hz"))).collect() }, now)); } }
        for s in SCREEN.iter().filter(|s| self.codes.contains(&s.3)) { if let Some((n, max)) = self.panel.vcp(s.3) { v.push(Setting::new(s.0, s.1, s.2, Kind::Range { min: 0, max, step: 1, unit: "" }, n)); } }
        v
    }
    fn set(&mut self, id: &str, v: &Value) -> Res<()> {
        if id == "hz" { let h = int(v)?; if !self.panel.hz().is_some_and(|p| p.1.contains(&h)) { return Err(format!("This display does not offer {h} Hz at its current resolution.")); } return self.panel.set_hz(h); }
        let c = SCREEN.iter().find(|s| s.0 == id && self.codes.contains(&s.3)).ok_or("This display does not have that setting.")?.3;
        let max = self.panel.vcp(c).ok_or("The display did not answer.")?.1;
        self.panel.set_vcp(c, within(v, 0, max)?)
    }
}

#[cfg(windows)]
pub use real::*;
#[cfg(windows)]
mod real {
    use super::*;
    use std::{ffi::c_void, path::Path, sync::atomic::{AtomicBool, Ordering}};
    use windows::{core::*, Win32::{Devices::{Display::*, DeviceAndDriverInstallation::*}, Foundation::*, Graphics::Gdi::*, System::{Diagnostics::ToolHelp::*, Threading::*}, UI::{Accessibility::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*}}};
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};

    pub struct Win;
    const KEEP: SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(3); // save, and tell other apps
    fn spi(a: SYSTEM_PARAMETERS_INFO_ACTION, n: u32, p: *mut c_void, f: SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS) -> windows::core::Result<()> { unsafe { SystemParametersInfoW(a, n, Some(p), f) } }
    fn read(a: SYSTEM_PARAMETERS_INFO_ACTION) -> Option<i64> { let mut n = 0u32; spi(a, 0, &mut n as *mut _ as _, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).ok()?; Some(n as i64) }
    const HOTKEY: u32 = 4;
    fn sticky() -> Option<STICKYKEYS> { let mut k = STICKYKEYS { cbSize: 8, ..Default::default() }; spi(SPI_GETSTICKYKEYS, 8, &mut k as *mut _ as _, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).ok()?; Some(k) }
    fn toggle() -> Option<TOGGLEKEYS> { let mut k = TOGGLEKEYS { cbSize: 8, ..Default::default() }; spi(SPI_GETTOGGLEKEYS, 8, &mut k as *mut _ as _, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).ok()?; Some(k) }
    fn filter() -> Option<FILTERKEYS> { let mut k = FILTERKEYS { cbSize: 24, ..Default::default() }; spi(SPI_GETFILTERKEYS, 24, &mut k as *mut _ as _, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).ok()?; Some(k) }
    impl Os for Win {
        fn get(&self, id: &str) -> Option<i64> {
            match id {
                "speed" => read(SPI_GETMOUSESPEED), "lines" => read(SPI_GETWHEELSCROLLLINES), "chars" => read(SPI_GETWHEELSCROLLCHARS), "delay" => read(SPI_GETKEYBOARDDELAY), "rate" => read(SPI_GETKEYBOARDSPEED),
                "hover" => read(SPI_GETMOUSEWHEELROUTING).map(|n| (n != 0) as i64),
                "accel" => { let mut m = [0i32; 3]; spi(SPI_GETMOUSE, 0, m.as_mut_ptr() as _, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).ok()?; Some((m[2] != 0) as i64) }
                "double" => Some(unsafe { GetDoubleClickTime() } as i64),
                "swap" => Some((unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0) as i64),
                "sticky" => sticky().map(|k| (k.dwFlags.0 & HOTKEY != 0) as i64),
                "toggle" => toggle().map(|k| (k.dwFlags & HOTKEY != 0) as i64),
                "filter" => filter().map(|k| (k.dwFlags & HOTKEY != 0) as i64),
                _ => None,
            }
        }
        fn put(&self, id: &str, n: i64) -> Res<()> {
            let bit = |f: u32| if n != 0 { f | HOTKEY } else { f & !HOTKEY };
            let gone = || windows::core::Error::from_win32();
            match id {
                "speed" => spi(SPI_SETMOUSESPEED, 0, n as usize as _, KEEP),
                "accel" => { let mut m: [i32; 3] = if n != 0 { [6, 10, 1] } else { [0, 0, 0] }; spi(SPI_SETMOUSE, 0, m.as_mut_ptr() as _, KEEP) }
                "double" => spi(SPI_SETDOUBLECLICKTIME, n as u32, std::ptr::null_mut(), KEEP),
                "swap" => spi(SPI_SETMOUSEBUTTONSWAP, n as u32, std::ptr::null_mut(), KEEP),
                "lines" => spi(SPI_SETWHEELSCROLLLINES, n as u32, std::ptr::null_mut(), KEEP),
                "chars" => spi(SPI_SETWHEELSCROLLCHARS, n as u32, std::ptr::null_mut(), KEEP),
                "hover" => spi(SPI_SETMOUSEWHEELROUTING, 0, (if n != 0 { 2usize } else { 0 }) as _, KEEP),
                "delay" => spi(SPI_SETKEYBOARDDELAY, n as u32, std::ptr::null_mut(), KEEP),
                "rate" => spi(SPI_SETKEYBOARDSPEED, n as u32, std::ptr::null_mut(), KEEP),
                "sticky" => sticky().ok_or_else(gone).and_then(|mut k| { k.dwFlags.0 = bit(k.dwFlags.0); spi(SPI_SETSTICKYKEYS, 8, &mut k as *mut _ as _, KEEP) }),
                "toggle" => toggle().ok_or_else(gone).and_then(|mut k| { k.dwFlags = bit(k.dwFlags); spi(SPI_SETTOGGLEKEYS, 8, &mut k as *mut _ as _, KEEP) }),
                "filter" => filter().ok_or_else(gone).and_then(|mut k| { k.dwFlags = bit(k.dwFlags); spi(SPI_SETFILTERKEYS, 24, &mut k as *mut _ as _, KEEP) }),
                _ => return Err("Unknown setting.".into()),
            }.map_err(|e| format!("Windows did not accept the setting: {}", e.message()))
        }
    }

    fn wide(s: &[u16]) -> String { String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len())]) }
    struct Screen(String);
    impl Screen {
        /// Opens the display for one request. Handles go stale when displays are plugged in or out.
        fn with<T>(&self, f: impl Fn(HANDLE) -> Option<T>) -> Option<T> {
            unsafe extern "system" fn each(h: HMONITOR, _: HDC, _: *mut RECT, p: LPARAM) -> BOOL { (*(p.0 as *mut Vec<HMONITOR>)).push(h); true.into() }
            let mut all: Vec<HMONITOR> = vec![];
            unsafe {
                let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut all as *mut _ as isize));
                for h in all {
                    let mut i = MONITORINFOEXW::default(); i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
                    if !GetMonitorInfoW(h, &mut i as *mut _ as *mut MONITORINFO).as_bool() || wide(&i.szDevice) != self.0 { continue; }
                    let mut n = 0; GetNumberOfPhysicalMonitorsFromHMONITOR(h, &mut n).ok()?;
                    let mut p = vec![PHYSICAL_MONITOR::default(); n as usize]; GetPhysicalMonitorsFromHMONITOR(h, &mut p).ok()?;
                    let r = p.first().and_then(|m| f(m.hPhysicalMonitor)); let _ = DestroyPhysicalMonitors(&p); return r;
                }
            }
            None
        }
        fn mode(&self, n: ENUM_DISPLAY_SETTINGS_MODE) -> Option<DEVMODEW> { let mut m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() }; unsafe { EnumDisplaySettingsW(&HSTRING::from(&self.0), n, &mut m) }.as_bool().then_some(m) }
    }
    impl Panel for Screen {
        fn vcp(&self, c: u8) -> Option<(i64, i64)> { self.with(|h| { let (mut n, mut max) = (0, 0); (unsafe { GetVCPFeatureAndVCPFeatureReply(h, c, None, &mut n, Some(&mut max)) } != 0).then_some((n as i64, max as i64)) }) }
        fn set_vcp(&self, c: u8, n: i64) -> Res<()> { self.with(|h| (unsafe { SetVCPFeature(h, c, n as u32) } != 0).then_some(())).ok_or("The display did not accept the setting.".into()) }
        fn hz(&self) -> Option<(i64, Vec<i64>)> {
            let now = self.mode(ENUM_CURRENT_SETTINGS)?;
            let mut all: Vec<i64> = (0..).map_while(|i| self.mode(ENUM_DISPLAY_SETTINGS_MODE(i))).filter(|m| (m.dmPelsWidth, m.dmPelsHeight, m.dmBitsPerPel) == (now.dmPelsWidth, now.dmPelsHeight, now.dmBitsPerPel)).map(|m| m.dmDisplayFrequency as i64).collect();
            all.sort(); all.dedup(); Some((now.dmDisplayFrequency as i64, all))
        }
        fn set_hz(&self, hz: i64) -> Res<()> {
            let mut m = self.mode(ENUM_CURRENT_SETTINGS).ok_or("The display was not found.")?;
            m.dmDisplayFrequency = hz as u32; m.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
            let name = HSTRING::from(&self.0);
            let go = |f| unsafe { ChangeDisplaySettingsExW(&name, Some(&m), None, f, None) } == DISP_CHANGE_SUCCESSFUL;
            if go(CDS_TEST) && go(CDS_UPDATEREGISTRY) { Ok(()) } else { Err("Windows could not switch to that refresh rate.".into()) }
        }
    }
    pub fn displays() -> Vec<Display> {
        unsafe {
            let (mut np, mut nm) = (0, 0);
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).is_err() { return vec![]; }
            let mut p = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize]; let mut m = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
            if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, p.as_mut_ptr(), &mut nm, m.as_mut_ptr(), None).is_err() { return vec![]; }
            p.iter().take(np as usize).filter_map(|p| {
                let mut s = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
                s.header = DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, size: size_of_val(&s) as u32, adapterId: p.sourceInfo.adapterId, id: p.sourceInfo.id };
                if DisplayConfigGetDeviceInfo(&mut s.header) != 0 { return None; }
                let mut t = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
                t.header = DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, size: size_of_val(&t) as u32, adapterId: p.targetInfo.adapterId, id: p.targetInfo.id };
                let _ = DisplayConfigGetDeviceInfo(&mut t.header);
                let (name, path) = (wide(&t.monitorFriendlyDeviceName), wide(&t.monitorDevicePath));
                // The path names the model and the socket, so settings follow the display.
                let id = path.split('#').skip(1).take(2).collect::<Vec<_>>().join("-");
                let gdi = wide(&s.viewGdiDeviceName);
                Some(Display::new(if id.is_empty() { &gdi } else { &id }, &name, Box::new(Screen(gdi.clone()))))
            }).collect()
        }
    }

    /// The program in front, such as "game.exe".
    pub fn front() -> Option<String> {
        unsafe {
            let mut pid = 0; GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
            if pid == 0 { return None; }
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut b = [0u16; 1024]; let mut n = b.len() as u32;
            let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n); let _ = CloseHandle(h); r.ok()?;
            let s = String::from_utf16_lossy(&b[..n as usize]); s.rsplit('\\').next().map(|s| s.to_lowercase())
        }
    }
    static CHANGED: AtomicBool = AtomicBool::new(false);
    /// Windows calls this when a USB device comes or goes, which costs nothing while games run.
    pub fn watch_usb() -> bool {
        unsafe extern "system" fn hit(_: HCMNOTIFICATION, _: *const c_void, a: CM_NOTIFY_ACTION, _: *const CM_NOTIFY_EVENT_DATA, _: u32) -> u32 { if a == CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL || a == CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL { CHANGED.store(true, Ordering::Relaxed); } 0 }
        let mut f = CM_NOTIFY_FILTER { cbSize: size_of::<CM_NOTIFY_FILTER>() as u32, FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, ..Default::default() };
        f.u.DeviceInterface.ClassGuid = GUID::from_u128(0x4d1e55b2_f16f_11cf_88cb_001111000030);
        let mut h = HCMNOTIFICATION::default();
        unsafe { CM_Register_Notification(&f, None, Some(hit), &mut h) == CR_SUCCESS }
    }
    pub fn usb_changed() -> bool { CHANGED.swap(false, Ordering::Relaxed) }

    /// Number and lower-case file name of every running program.
    pub fn processes() -> Vec<(u32, String)> {
        let mut v = vec![];
        unsafe {
            let Ok(h) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
            let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(h, &mut e).is_ok();
            while more { v.push((e.th32ProcessID, wide(&e.szExeFile).to_lowercase())); more = Process32NextW(h, &mut e).is_ok(); }
            let _ = CloseHandle(h);
        }
        v
    }
    pub fn end(pid: u32) { unsafe { if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) { let _ = TerminateProcess(h, 0); let _ = CloseHandle(h); } } }
    /// Programs with a window right now, to pick from when tying a profile to a game.
    pub fn programs() -> Vec<String> {
        unsafe extern "system" fn each(w: HWND, p: LPARAM) -> BOOL {
            let mut pid = 0; if IsWindowVisible(w).as_bool() && GetWindowTextLengthW(w) > 0 { GetWindowThreadProcessId(w, Some(&mut pid)); (*(p.0 as *mut Vec<u32>)).push(pid); } true.into()
        }
        let mut ids: Vec<u32> = vec![]; let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut ids as *mut _ as isize)) };
        let skip = ["explorer.exe", "koannecta.exe", "applicationframehost.exe", "textinputhost.exe", "systemsettings.exe", "shellexperiencehost.exe"];
        let mut v: Vec<String> = processes().into_iter().filter(|p| ids.contains(&p.0) && !skip.contains(&p.1.as_str())).map(|p| p.1).collect(); v.sort(); v.dedup(); v
    }
    fn shell_path() -> std::path::PathBuf { std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join(r"System32\WindowsPowerShell\v1.0\powershell.exe") }
    fn encoded(script: &str) -> String {
        const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let b: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
        b.chunks(3).flat_map(|c| { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; (0..4).map(move |i| if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }) }).collect()
    }
    /// Runs one of our own scripts as the current user and returns what it prints.
    pub fn script(text: &str) -> Res<String> {
        use std::os::windows::process::CommandExt;
        let full = format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8; {text}");
        let o = std::process::Command::new(shell_path()).args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded(&full)]).creation_flags(0x0800_0000).output().map_err(|e| e.to_string())?;
        Ok(String::from_utf8_lossy(&o.stdout).trim().trim_start_matches('\u{feff}').to_string())
    }
    /// Starts a program with administrator permission and waits for it. Windows asks the person first.
    pub fn admin_run(exe: &Path, args: &str, hidden: bool) -> Res<u32> {
        unsafe {
            let (file, args) = (HSTRING::from(exe.as_os_str()), HSTRING::from(args));
            let mut i = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS, lpVerb: w!("runas"), lpFile: PCWSTR(file.as_ptr()), lpParameters: PCWSTR(args.as_ptr()), nShow: if hidden { SW_HIDE.0 } else { SW_SHOWNORMAL.0 }, ..Default::default() };
            ShellExecuteExW(&mut i).map_err(|_| "Administrator permission was declined.")?;
            WaitForSingleObject(i.hProcess, INFINITE); let mut code = 0; let _ = GetExitCodeProcess(i.hProcess, &mut code); let _ = CloseHandle(i.hProcess); Ok(code)
        }
    }
    pub fn admin_script(text: &str) -> Res<()> { admin_run(&shell_path(), &format!("-NoProfile -NonInteractive -WindowStyle Hidden -EncodedCommand {}", encoded(text)), true).map(|_| ()) }
    /// Whether Windows confirms that the file was signed by this company and not changed since.
    pub fn signed_by(file: &Path, company: &str) -> bool {
        script(&format!("$s=Get-AuthenticodeSignature -LiteralPath '{}'; if($s.Status -eq 'Valid' -and $s.SignerCertificate.Subject -like '*O={company},*'){{'yes'}}", file.to_string_lossy().replace('\'', "''"))).is_ok_and(|o| o == "yes")
    }
    /// The Start menu, as name and id.
    pub fn start_menu() -> Vec<(String, String)> {
        let o = script("Get-StartApps | Select-Object Name,AppID | ConvertTo-Json -Compress").unwrap_or_default();
        let v: Value = serde_json::from_str(&o).unwrap_or_default();
        let mut l: Vec<(String, String)> = v.as_array().into_iter().flatten().filter_map(|a| Some((a["Name"].as_str()?.to_string(), a["AppID"].as_str()?.to_string()))).filter(|a| !a.1.starts_with("http")).collect(); l.sort_by_key(|a| a.0.to_lowercase()); l
    }
    pub fn launch(id: &str) -> bool { open(&format!("shell:AppsFolder\\{id}")) }

    pub fn open(target: &str) -> bool { unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(target), None, None, SW_SHOWNORMAL).0 as isize > 32 } }
    pub fn run_as_admin(exe: &Path, args: &str) -> bool { unsafe { ShellExecuteW(None, w!("runas"), &HSTRING::from(exe.as_os_str()), &HSTRING::from(args), exe.parent().map(|d| HSTRING::from(d.as_os_str())).as_ref().unwrap_or(&HSTRING::new()), SW_SHOWMINNOACTIVE).0 as isize > 32 } }
    pub fn autostart(on: Option<bool>) -> Res<bool> {
        let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run").map_err(|e| e.to_string())?;
        match on {
            Some(true) => { let exe = std::env::current_exe().map_err(|e| e.to_string())?; k.set_value("Koannecta", &format!("\"{}\" --tray", exe.display())).map_err(|e| e.to_string())?; }
            Some(false) => { let _ = k.delete_value("Koannecta"); }
            None => {}
        }
        Ok(k.get_value::<String, _>("Koannecta").is_ok())
    }
}
#[cfg(not(windows))]
pub fn front() -> Option<String> { std::env::var("KOANNECTA_FRONT").ok() }
#[cfg(not(windows))]
mod pretend {
    use super::Res; use std::path::Path;
    pub fn programs() -> Vec<String> { vec!["shooter.exe".into(), "racing.exe".into()] }
    pub fn script(_: &str) -> Res<String> { Err("Only on Windows.".into()) }
    pub fn admin_script(_: &str) -> Res<()> { Err("Only on Windows.".into()) }
    pub fn admin_run(_: &Path, _: &str, _: bool) -> Res<u32> { Err("Only on Windows.".into()) }
    pub fn signed_by(_: &Path, _: &str) -> bool { false }
    pub fn start_menu() -> Vec<(String, String)> { ["Music Player", "Racing Game", "Shooter", "Voice Chat", "Web Browser"].map(|n| (n.to_string(), n.to_lowercase())).to_vec() }
    pub fn launch(_: &str) -> bool { true }
}
#[cfg(not(windows))]
pub use pretend::*;
#[cfg(not(windows))]
pub fn open(_: &str) -> bool { false }
#[cfg(not(windows))]
pub fn run_as_admin(_: &std::path::Path, _: &str) -> bool { false }
#[cfg(not(windows))]
pub fn autostart(on: Option<bool>) -> Res<bool> { Ok(on.unwrap_or(false)) }
