//! What every device looks like to the rest of the app, whatever the brand.
use serde::Serialize;
use serde_json::{json, Value};

pub type Res<T> = Result<T, String>;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Opt { pub value: Value, pub label: String }
pub fn opt(v: impl Into<Value>, l: impl Into<String>) -> Opt { Opt { value: v.into(), label: l.into() } }

#[derive(Serialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Kind {
    Choice { options: Vec<Opt> },
    Range { min: i64, max: i64, step: i64, unit: &'static str },
    Toggle,
    Color,
    /// `{"stages":[800,1600],"active":0}`
    Stages { min: i64, max: i64, step: i64, max_count: usize },
    /// `{"Button4":"key:4"}`, only for buttons that differ from the default.
    Buttons { buttons: Vec<Opt>, actions: Vec<(String, Vec<Opt>)> },
}

#[derive(Serialize, Clone, Debug)]
pub struct Setting {
    pub id: String,
    pub label: String,
    pub group: &'static str,
    pub help: &'static str,
    #[serde(flatten)]
    pub kind: Kind,
    pub value: Value,
    /// False when the device cannot report the setting, so the value is the last one sent from here.
    pub readable: bool,
    /// True when the device forgets it at power-off, so it is sent again on every connection.
    pub volatile: bool,
}
impl Setting {
    pub fn new(id: impl Into<String>, label: impl Into<String>, group: &'static str, kind: Kind, value: impl Into<Value>) -> Self {
        Setting { id: id.into(), label: label.into(), group, help: "", kind, value: value.into(), readable: true, volatile: false }
    }
    pub fn help(mut self, h: &'static str) -> Self { self.help = h; self }
    pub fn volatile(mut self) -> Self { self.volatile = true; self }
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Battery { pub level: i64, pub charging: bool }

#[derive(Serialize, Clone, Debug, Default)]
pub struct Info {
    pub key: String,
    pub name: String,
    pub brand: String,
    /// mouse, keyboard, headset, controller, display, lighting, receiver, other, pointer, typing
    pub kind: &'static str,
    pub vid: u16,
    pub pid: u16,
    pub wireless: bool,
    /// How it is controlled, for people who want to know. Empty when it is only recognised.
    pub via: &'static str,
    pub firmware: String,
    pub battery: Option<Battery>,
    pub note: String,
}

pub trait Driver: Send {
    fn info(&self) -> &Info;
    fn battery(&mut self) -> Option<Battery> { None }
    /// Technical details for a support request.
    fn detail(&mut self) -> String { String::new() }
    /// Reads the device now.
    fn settings(&mut self) -> Vec<Setting>;
    /// An id of `sent:x` only records what x was last set to, for devices that cannot report it.
    fn set(&mut self, id: &str, v: &Value) -> Res<()>;
}

pub fn int(v: &Value) -> Res<i64> { v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)).ok_or_else(|| "A number was expected.".into()) }
pub fn text(v: &Value) -> Res<&str> { v.as_str().ok_or_else(|| "Text was expected.".into()) }
pub fn flag(v: &Value) -> Res<bool> { v.as_bool().ok_or_else(|| "On or off was expected.".into()) }
pub fn rgb(v: &Value) -> Res<[u8; 3]> {
    let s = text(v)?.trim_start_matches('#');
    if s.len() != 6 || !s.is_ascii() { return Err("A color such as #ff8800 was expected.".into()); }
    let p = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).map_err(|_| "A color such as #ff8800 was expected.".to_string());
    Ok([p(0)?, p(2)?, p(4)?])
}
pub fn hex(c: &[u8]) -> Value { json!(format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])) }

/// Reads a stage list and checks it against the limits of the device.
pub fn stages(v: &Value, min: i64, max: i64, count: usize) -> Res<(Vec<i64>, usize)> {
    let s: Vec<i64> = v["stages"].as_array().ok_or("A list of DPI stages was expected.")?.iter().map(int).collect::<Res<_>>()?;
    if s.is_empty() || s.len() > count { return Err(format!("This device takes 1 to {count} DPI stages.")); }
    if let Some(x) = s.iter().find(|x| **x < min || **x > max) { return Err(format!("{x} DPI is outside the range of this device ({min} to {max}).")); }
    let a = v["active"].as_u64().unwrap_or(0) as usize;
    if a >= s.len() { return Err("The active DPI stage does not exist.".into()); }
    Ok((s, a))
}
pub fn within(v: &Value, min: i64, max: i64) -> Res<i64> {
    let n = int(v)?;
    if n < min || n > max { return Err(format!("{n} is outside the range of this setting ({min} to {max}).")); }
    Ok(n)
}

/// Keyboard keys by their USB HID usage code, for remapping buttons.
pub fn keys() -> Vec<Opt> {
    let mut v: Vec<(u8, String)> = (0..26).map(|i| (4 + i, ((b'A' + i) as char).to_string())).collect();
    v.extend((0..10).map(|i| (0x1E + i, ((i + 1) % 10).to_string())));
    v.extend((0..12).map(|i| (0x3A + i, format!("F{}", i + 1))));
    v.extend((0..12).map(|i| (0x68 + i, format!("F{}", i + 13))));
    for (c, n) in [(0x28, "Enter"), (0x29, "Escape"), (0x2A, "Backspace"), (0x2B, "Tab"), (0x2C, "Space"), (0x2D, "-"), (0x2E, "="), (0x35, "`"), (0x36, ","), (0x37, "."), (0x38, "/"),
        (0x39, "Caps Lock"), (0x46, "Print Screen"), (0x49, "Insert"), (0x4A, "Home"), (0x4B, "Page Up"), (0x4C, "Delete"), (0x4D, "End"), (0x4E, "Page Down"),
        (0x4F, "Right arrow"), (0x50, "Left arrow"), (0x51, "Down arrow"), (0x52, "Up arrow"), (0xE0, "Left Ctrl"), (0xE1, "Left Shift"), (0xE2, "Left Alt"), (0xE3, "Windows key")] { v.push((c, n.into())); }
    v.into_iter().map(|(c, n)| opt(format!("key:{c}"), n)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colors_and_limits() {
        assert_eq!(rgb(&json!("#0aff10")).unwrap(), [10, 255, 16]);
        assert_eq!(hex(&[10, 255, 16]), json!("#0aff10"));
        for bad in [json!("#fff"), json!("#gggggg"), json!(3), json!("ééé")] { assert!(rgb(&bad).is_err()); }
        assert!(stages(&json!({"stages":[800,1600],"active":1}), 100, 8000, 5).is_ok());
        assert!(stages(&json!({"stages":[800],"active":1}), 100, 8000, 5).is_err());
        assert!(stages(&json!({"stages":[90],"active":0}), 100, 8000, 5).is_err());
        assert!(stages(&json!({"stages":[1,2,3,4,5,6],"active":0}), 0, 8000, 5).is_err());
        assert!(within(&json!(5), 0, 4).is_err());
    }
}
