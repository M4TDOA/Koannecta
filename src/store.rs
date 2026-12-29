//! Profiles and preferences, kept in one small file.
use crate::model::Res;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::PathBuf};

pub type Values = BTreeMap<String, Value>;
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Profile { pub id: u32, pub name: String, /// Programs that switch to this profile, such as "game.exe".
    #[serde(default)] pub apps: Vec<String>, #[serde(default)] pub values: BTreeMap<String, Values> }
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Data {
    pub profiles: Vec<Profile>,
    /// The profile chosen by hand. Programs can switch away from it for a while.
    pub chosen: u32,
    /// Last values sent to devices that cannot report them.
    #[serde(default)] pub sent: BTreeMap<String, Values>,
    #[serde(default)] pub prefs: Value,
}
impl Default for Data { fn default() -> Self { Data { profiles: vec![Profile { id: 0, name: "Default".into(), ..Default::default() }], chosen: 0, sent: BTreeMap::new(), prefs: json!({}) } } }

pub struct Store { pub data: Data, path: PathBuf }
impl Store {
    pub fn open(path: PathBuf) -> Store {
        let data = match fs::read_to_string(&path) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_else(|_| { let _ = fs::rename(&path, path.with_extension("damaged.json")); Data::default() }),
            Err(_) => Data::default(),
        };
        let mut s = Store { data, path }; s.repair(); s
    }
    fn repair(&mut self) {
        if !self.data.profiles.iter().any(|p| p.id == 0) { self.data.profiles.insert(0, Data::default().profiles.remove(0)); }
        if self.profile(self.data.chosen).is_none() { self.data.chosen = 0; }
        if !self.data.prefs.is_object() { self.data.prefs = json!({}); }
    }
    pub fn save(&self) -> Res<()> {
        let e = |e: std::io::Error| format!("The settings could not be saved: {e}");
        if let Some(d) = self.path.parent() { fs::create_dir_all(d).map_err(e)?; }
        let tmp = self.path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_string_pretty(&self.data).unwrap()).and_then(|_| fs::rename(&tmp, &self.path)).map_err(e)
    }
    pub fn replace(&mut self, json: &str) -> Res<()> {
        let d: Data = serde_json::from_str(json).map_err(|_| "This file is not a Koannecta backup.")?;
        self.data = d; self.repair(); self.save()
    }
    pub fn profile(&self, id: u32) -> Option<&Profile> { self.data.profiles.iter().find(|p| p.id == id) }
    pub fn profile_mut(&mut self, id: u32) -> Option<&mut Profile> { self.data.profiles.iter_mut().find(|p| p.id == id) }
    /// What a device should be set to: the profile, and Default for everything the profile leaves alone.
    pub fn wanted(&self, id: u32, key: &str) -> Values {
        let of = |i| self.profile(i).and_then(|p| p.values.get(key)).cloned().unwrap_or_default();
        let (mut v, own) = (of(0), if id == 0 { Values::new() } else { of(id) });
        // A new color or effect covers every zone, so older zone colors no longer apply.
        if own.contains_key("color") || own.contains_key("mode") { v.retain(|k, _| !k.starts_with("zone")); }
        v.extend(own); v
    }
    pub fn note(&mut self, id: u32, key: &str, setting: &str, v: Value) {
        if let Some(p) = self.profile_mut(id) {
            let d = p.values.entry(key.into()).or_default();
            if setting == "color" || setting == "mode" { d.retain(|k, _| !k.starts_with("zone")); }
            d.insert(setting.into(), v);
        }
    }
    pub fn for_app(&self, exe: &str) -> Option<u32> { self.data.profiles.iter().find(|p| p.apps.iter().any(|a| a.eq_ignore_ascii_case(exe))).map(|p| p.id) }
}
/// Effects decide which other settings exist, so they go first. Zones go last because a color covers them.
pub fn order(id: &str) -> u8 { match id { "mode" | "onboard" | "profile" => 0, i if i.starts_with("size") => 0, i if i.starts_with("zone") => 3, "color" => 2, _ => 1 } }
