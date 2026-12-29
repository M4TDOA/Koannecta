#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use serde_json::{json, Value};
use std::{fs, sync::Arc, time::{Duration, Instant}};
use koannecta::{app::App, hid::Usb, model::Driver, openrgb, software, windows};
use tauri::{Emitter, Manager, State, WindowEvent};

type Shared = Arc<App>;

/// Every request from the window goes through here, off the main thread because devices can be slow.
#[tauri::command(async)]
fn call(app: State<Shared>, cmd: String, args: Value) -> Result<Value, String> { app.call(&cmd, &args) }
#[tauri::command(async)]
fn export_settings(app: tauri::AppHandle, state: State<Shared>) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    let Some(f) = app.dialog().file().set_file_name("Koannecta settings.json").add_filter("Settings", &["json"]).blocking_save_file() else { return Ok(false) };
    let json = serde_json::to_string_pretty(&state.store.lock().unwrap().data).map_err(|e| e.to_string())?;
    fs::write(f.into_path().map_err(|e| e.to_string())?, json).map_err(|e| format!("The file could not be saved: {e}"))?; Ok(true)
}
#[tauri::command(async)]
fn import_settings(app: tauri::AppHandle, state: State<Shared>) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    let Some(f) = app.dialog().file().add_filter("Settings", &["json"]).blocking_pick_file() else { return Ok(false) };
    let p = f.into_path().map_err(|e| e.to_string())?;
    if fs::metadata(&p).map(|m| m.len()).unwrap_or(0) > 10_000_000 { return Err("This file is not a Koannecta backup.".into()); }
    state.store.lock().unwrap().replace(&fs::read_to_string(p).map_err(|_| "The file could not be read.")?)?;
    state.in_front(None); let _ = app.emit("changed", ()); Ok(true)
}
#[tauri::command]
fn zoom(window: tauri::WebviewWindow, scale: f64) -> Result<(), String> { window.set_zoom(scale.clamp(0.7, 1.6)).map_err(|e| e.to_string()) }

fn show(app: &tauri::AppHandle) { if let Some(w) = app.get_webview_window("main") { let _ = w.show(); let _ = w.unminimize(); let _ = w.set_focus(); } }

#[cfg(windows)]
fn tray(app: &tauri::App) -> tauri::Result<()> {
    use tauri::{menu::{Menu, MenuItem}, tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent}};
    let m = Menu::with_items(app, &[&MenuItem::with_id(app, "open", "Open Koannecta", true, None::<&str>)?, &MenuItem::with_id(app, "quit", "Quit Koannecta", true, None::<&str>)?])?;
    let mut t = TrayIconBuilder::with_id("tray").tooltip("Koannecta").menu(&m).show_menu_on_left_click(false)
        .on_menu_event(|app, e| if e.id() == "quit" { app.exit(0) } else { show(app) })
        .on_tray_icon_event(|t, e| if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e { show(t.app_handle()) });
    if let Some(i) = app.default_window_icon() { t = t.icon(i.clone()); }
    t.build(app)?; Ok(())
}
#[cfg(not(windows))]
fn tray(_: &tauri::App) -> tauri::Result<()> { Err(tauri::Error::WindowNotFound) }

#[cfg(windows)]
fn builtin() -> Vec<Box<dyn Driver>> {
    let mut v: Vec<Box<dyn Driver>> = windows::displays().into_iter().map(|d| Box::new(d) as _).collect();
    v.extend(windows::devices(Arc::new(windows::Win)).into_iter().map(|d| Box::new(d) as Box<dyn Driver>)); v
}
#[cfg(not(windows))]
fn builtin() -> Vec<Box<dyn Driver>> { vec![] }

#[cfg(windows)]
fn host() -> Box<dyn software::Host> { Box::new(software::Pc) }
#[cfg(not(windows))]
fn host() -> Box<dyn software::Host> { Box::new(software::SimPc::default()) }

fn background(app: Shared) {
    #[cfg(windows)]
    let told = windows::watch_usb();
    app.scan(false);
    let _ = app.scan_lighting();
    // Setup and repair happen quietly. If something fails, the Lighting page offers to try again.
    if cfg!(windows) && app.wants_engines() { let a = app.clone(); std::thread::spawn(move || { let _ = a.engines(); }); }
    let (mut slow, mut retry) = (Instant::now(), Instant::now());
    loop {
        std::thread::sleep(Duration::from_millis(1500));
        app.watch();
        if app.follows_apps() { app.in_front(windows::front()); }
        #[cfg(windows)]
        if windows::usb_changed() { std::thread::sleep(Duration::from_millis(700)); windows::usb_changed(); app.scan(false); }
        #[cfg(windows)]
        let every = if told { 30 } else { 5 };
        #[cfg(not(windows))]
        let every = 5;
        // Also asks wireless devices that were asleep earlier.
        if retry.elapsed() > Duration::from_secs(every) { app.scan(true); retry = Instant::now(); }
        if slow.elapsed() > Duration::from_secs(60) { app.refresh(); slow = Instant::now(); }
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let h = app.handle().clone();
            let core: Shared = Arc::new(App::new(Box::new(Usb::new()?), Box::new(builtin), host(), app.path().app_config_dir()?, openrgb::PORT, Box::new(move |e, v| { let _ = h.emit(e, v); })));
            app.manage(core.clone());
            let tray = tray(app).is_ok();
            if !(tray && std::env::args().any(|a| a == "--tray")) { show(app.handle()); }
            std::thread::spawn(move || background(core));
            Ok(())
        })
        .on_window_event(|w, e| if let WindowEvent::CloseRequested { api, .. } = e {
            // Profiles tied to programs only switch while Koannecta runs.
            if cfg!(windows) && w.state::<Shared>().store.lock().unwrap().data.prefs["tray"] != json!(false) { api.prevent_close(); let _ = w.hide(); }
        })
        .invoke_handler(tauri::generate_handler![call, export_settings, import_settings, zoom])
        .build(tauri::generate_context!()).expect("Koannecta could not start")
        .run(|app, e| if let tauri::RunEvent::Exit = e { app.state::<Shared>().stop_lighting(); });
}
