//! Headsets, through the separate HeadsetControl program when it is present.
use crate::model::*;
use serde_json::{json, Value};
use std::{path::{Path, PathBuf}, process::Command, collections::BTreeMap};

/// Our short name, and the name of the official download.
pub const FILES: [&str; 2] = ["headsetcontrol.exe", "headsetcontrol-windows-x86_64.exe"];

/// capability, setting, label, group, flag, highest value (1 = on/off), step, unit
const CAPS: [(&str, &str, &str, &str, &str, i64, &str); 11] = [
    ("CAP_SIDETONE", "sidetone", "Sidetone", "Microphone", "-s", 128, ""),
    ("CAP_MICROPHONE_VOLUME", "mic_volume", "Microphone volume", "Microphone", "--microphone-volume", 128, ""),
    ("CAP_MICROPHONE_MUTE_LED_BRIGHTNESS", "mic_led", "Mute light brightness", "Microphone", "--microphone-mute-led-brightness", 3, ""),
    ("CAP_ROTATE_TO_MUTE", "rotate", "Mute when the microphone is raised", "Microphone", "-r", 1, ""),
    ("CAP_EQUALIZER_PRESET", "eq", "Equalizer preset", "Sound", "-p", 3, ""),
    ("CAP_VOLUME_LIMITER", "limiter", "Volume limiter", "Sound", "--volume-limiter", 1, ""),
    ("CAP_VOICE_PROMPTS", "prompts", "Voice prompts", "Sound", "-v", 1, ""),
    ("CAP_LIGHTS", "lights", "Lights", "Lighting", "-l", 1, ""),
    ("CAP_INACTIVE_TIME", "inactive", "Turn off when idle for", "Power", "-i", 90, "min"),
    ("CAP_BT_WHEN_POWERED_ON", "bt", "Bluetooth on at start-up", "Power", "--bt-when-powered-on", 1, ""),
    ("CAP_BT_CALL_VOLUME", "bt_call", "Game volume during calls", "Sound", "--bt-call-volume", 2, ""),
];

pub struct Headset { exe: PathBuf, id: Option<String>, info: Info, caps: Vec<String>, sent: BTreeMap<String, Value> }

fn run(exe: &Path, args: &[&str]) -> Res<Value> {
    let mut c = Command::new(exe);
    c.args(args).args(["-o", "json"]);
    #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
    let o = c.output().map_err(|_| "HeadsetControl could not be started.")?;
    serde_json::from_slice(&o.stdout).map_err(|_| "HeadsetControl gave an unexpected answer.".into())
}
fn battery(d: &Value) -> Option<Battery> {
    let l = d["battery"]["level"].as_i64()?; let s = d["battery"]["status"].as_str().unwrap_or("");
    (s != "BATTERY_UNAVAILABLE" && l >= 0).then_some(Battery { level: l.min(100), charging: s == "BATTERY_CHARGING" })
}
pub fn parse(v: &Value, exe: &Path) -> Vec<Headset> {
    let list = v["devices"].as_array().cloned().unwrap_or_default();
    let many = list.len() > 1;
    list.iter().map(|d| {
        let id = |k: &str| d[k].as_str().and_then(|s| u16::from_str_radix(s.trim_start_matches("0x"), 16).ok()).unwrap_or(0);
        let (vid, pid) = (id("id_vendor"), id("id_product"));
        let name = d["device"].as_str().unwrap_or("Headset").to_string();
        let caps: Vec<String> = d["capabilities"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(String::from)).collect();
        Headset { exe: exe.into(), id: many.then(|| format!("{vid:04x}:{pid:04x}")), caps, sent: BTreeMap::new(),
            info: Info { key: format!("headset:{vid:04x}:{pid:04x}"), brand: crate::brands::name(vid).into(), name, kind: "headset", vid, pid, wireless: battery(d).is_some(), battery: battery(d), via: "HeadsetControl", ..Default::default() } }
    }).collect()
}
pub fn devices(exe: &Path) -> Vec<Headset> { run(exe, &[]).map(|v| parse(&v, exe)).unwrap_or_default() }
impl Headset {
    fn ask(&self, args: &[&str]) -> Res<Value> { match &self.id { Some(i) => run(&self.exe, &[&["-d", i.as_str()], args].concat()), None => run(&self.exe, args) } }
}
impl Driver for Headset {
    fn info(&self) -> &Info { &self.info }
    fn battery(&mut self) -> Option<Battery> { if !self.caps.iter().any(|c| c.starts_with("CAP_BATTERY")) { return None; } battery(&self.ask(&["-b"]).ok()?["devices"][0]) }
    fn settings(&mut self) -> Vec<Setting> {
        CAPS.iter().filter(|c| self.caps.iter().any(|x| x == c.0)).map(|c| {
            let kind = match c.5 { 1 => Kind::Toggle, 3 if c.1 == "eq" => Kind::Choice { options: (0..4).map(|i| opt(i, format!("Preset {}", i + 1))).collect() }, max => Kind::Range { min: 0, max, step: 1, unit: c.6 } };
            let v = self.sent.get(c.1).cloned().unwrap_or(if c.5 == 1 { json!(false) } else { json!(0) });
            let mut s = Setting::new(c.1, c.2, c.3, kind, v).help(match c.1 { "sidetone" => "How much of your own voice you hear. 0 is off.", "inactive" => "0 keeps the headset on.", _ => "" });
            s.readable = false; s
        }).collect()
    }
    fn set(&mut self, id: &str, v: &Value) -> Res<()> {
        if let Some(id) = id.strip_prefix("sent:") { self.sent.insert(id.into(), v.clone()); return Ok(()); }
        let c = CAPS.iter().find(|c| c.1 == id && self.caps.iter().any(|x| x == c.0)).ok_or("This headset does not have that setting.")?;
        let n = if c.5 == 1 { flag(v)? as i64 } else { within(v, 0, c.5)? };
        let r = self.ask(&[c.4, &n.to_string()])?;
        let failed = r["actions"].as_array().into_iter().flatten().find(|a| a["status"] == "failure");
        if let Some(a) = failed { return Err(a["error_message"].as_str().unwrap_or("The headset did not accept the setting.").into()); }
        self.sent.insert(id.into(), v.clone()); Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_the_program_output() {
        let v = json!({"devices":[{"status":"success","device":"Corsair VOID Pro","id_vendor":"0x1b1c","id_product":"0x0a14","capabilities":["CAP_SIDETONE","CAP_BATTERY_STATUS","CAP_LIGHTS"],"battery":{"status":"BATTERY_AVAILABLE","level":64}}]});
        let mut h = parse(&v, Path::new("none"));
        assert_eq!((h[0].info.brand.as_str(), h[0].info.battery.clone()), ("Corsair", Some(Battery { level: 64, charging: false })));
        assert_eq!(h[0].settings().iter().map(|s| s.id.clone()).collect::<Vec<_>>(), ["sidetone", "lights"]);
        assert!(h[0].set("eq", &json!(1)).is_err());
        assert!(parse(&json!({}), Path::new("")).is_empty());
    }
}
