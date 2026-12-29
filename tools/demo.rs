//! Runs the real app core against simulated devices and serves the window to a browser: `cargo run --bin demo`, then http://127.0.0.1:8099
use serde_json::{json, Value};
use std::{io::{BufRead, BufReader, Read, Write}, net::TcpListener, sync::{atomic::{AtomicU64, Ordering::Relaxed}, Arc}};
use koannecta::{app::App, model::Driver, openrgb, sim::*, software::SimPc, windows};
fn main() {
    let dir = std::env::temp_dir().join("koannecta-demo"); let _ = std::fs::remove_dir_all(&dir);
    let os: Arc<dyn windows::Os> = Arc::new(SimOs::default());
    let tick = Arc::new(AtomicU64::new(0)); let t = tick.clone();
    let lights = !std::env::args().any(|a| a == "--dark");
    let port = if lights { openrgb::fake::start(openrgb::fake::example()) } else { 1 };
    let app = Arc::new(App::new(Box::new(desk()), Box::new(move || { let mut v: Vec<Box<dyn Driver>> = vec![Box::new(windows::Display::new("SIM27", "Example 27-inch 240 Hz", Box::new(SimPanel::default())))]; v.extend(windows::devices(os.clone()).into_iter().map(|d| Box::new(d) as Box<dyn Driver>)); v }), Box::new(SimPc::example()), dir, port, Box::new(move |_, _| { t.fetch_add(1, Relaxed); })));
    app.scan(false); let _ = app.scan_lighting();
    let l = TcpListener::bind("127.0.0.1:8099").expect("port 8099 is in use"); println!("http://127.0.0.1:8099");
    for mut s in l.incoming().flatten() {
        let (app, tick) = (app.clone(), tick.clone());
        std::thread::spawn(move || {
            let mut r = BufReader::new(s.try_clone().unwrap()); let mut line = String::new(); r.read_line(&mut line).ok()?;
            let path = line.split(' ').nth(1)?.split('?').next()?.to_string(); let mut n = 0;
            loop { let mut h = String::new(); r.read_line(&mut h).ok()?; if h.trim().is_empty() { break; } if let Some(v) = h.to_lowercase().strip_prefix("content-length:") { n = v.trim().parse().ok()?; } }
            let mut b = vec![0; n]; r.read_exact(&mut b).ok()?;
            let (ty, body) = if path == "/tick" { ("application/json", tick.load(Relaxed).to_string().into_bytes()) }
                else if path == "/call" { let v: Value = serde_json::from_slice(&b).ok()?; ("application/json", match app.call(v["cmd"].as_str()?, &v["args"]) { Ok(v) => json!({ "ok": v }), Err(e) => json!({ "error": e }) }.to_string().into_bytes()) }
                else { let f = if path == "/" { "/index.html" } else { &path }; if f.contains("..") { return None; } (match f.rsplit('.').next()? { "html" => "text/html", "js" => "text/javascript", "css" => "text/css", "woff2" => "font/woff2", _ => "application/octet-stream" }, std::fs::read(format!("{}/ui{f}", env!("CARGO_MANIFEST_DIR"))).unwrap_or_default()) };
            write!(s, "HTTP/1.1 200 OK\r\nContent-Type: {ty}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).ok()?; s.write_all(&body).ok()
        });
    }
}
