//! The list of known gaming and office devices (data/catalog.json, made by tools/catalog.py).
use serde_json::Value;
use std::sync::OnceLock;
/// Brand to [type, support, name, product numbers].
pub fn all() -> &'static Value { static C: OnceLock<Value> = OnceLock::new(); C.get_or_init(|| serde_json::from_str(include_str!("../data/catalog.json")).expect("catalog")) }
/// Brand, type and name for a USB product number.
pub fn find(vid: u16, pid: u16) -> Option<(&'static str, &'static str, &'static str)> {
    let id = (vid as u64) << 16 | pid as u64;
    all().as_object()?.iter().find_map(|(b, l)| l.as_array()?.iter().find(|e| e[3].as_array().is_some_and(|i| i.iter().any(|x| x.as_u64() == Some(id)))).and_then(|e| Some((b.as_str(), e[0].as_str()?, e[2].as_str()?))))
}
#[cfg(test)]
mod tests {
    #[test]
    fn known_devices_are_named() {
        assert_eq!(super::find(0x1038, 0x1824).map(|f| (f.0, f.1)), Some(("SteelSeries", "mouse")));
        assert!(super::find(0x045E, 0x0028).is_some() && super::find(1, 1).is_none());
        for (b, l) in super::all().as_object().unwrap() { for e in l.as_array().unwrap() { assert!("SHLR".contains(e[1].as_str().unwrap()) && !e[2].as_str().unwrap().is_empty(), "{b}"); } }
    }
}
