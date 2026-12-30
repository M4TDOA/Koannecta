//! Simulated devices that answer in the real USB message formats, for tests, screenshots and trying the app without hardware.
use crate::{hid::*, model::Res, windows::{Os, Panel}};
use crate::gip;
use std::{collections::{HashMap, VecDeque}, sync::{Arc, Mutex}};

type Brain = Box<dyn FnMut(&[u8]) -> Option<Vec<u8>> + Send>;
#[derive(Clone)]
pub struct Sim { pub found: Vec<Found>, brain: Arc<Mutex<Brain>>, pub log: Arc<Mutex<Vec<Vec<u8>>>>, pub off: Arc<Mutex<bool>> }
struct SimPort { s: Sim, out: Mutex<VecDeque<Vec<u8>>>, feature: Mutex<Vec<u8>> }
impl SimPort { fn give(&self, d: &[u8]) -> Option<Vec<u8>> { self.s.log.lock().unwrap().push(d.to_vec()); if *self.s.off.lock().unwrap() { return None; } (self.s.brain.lock().unwrap())(d) } }
impl Port for SimPort {
    fn write(&self, d: &[u8]) -> Res<()> { if let Some(r) = self.give(d) { self.out.lock().unwrap().push_back(r); } Ok(()) }
    fn read(&self, b: &mut [u8], _: i32) -> Res<usize> { Ok(self.out.lock().unwrap().pop_front().map_or(0, |r| { let n = r.len().min(b.len()); b[..n].copy_from_slice(&r[..n]); n })) }
    fn set_feature(&self, d: &[u8]) -> Res<()> { *self.feature.lock().unwrap() = self.give(d).unwrap_or_default(); Ok(()) }
    fn get_feature(&self, b: &mut [u8]) -> Res<usize> { let f = self.feature.lock().unwrap(); let n = f.len().min(b.len()); b[..n].copy_from_slice(&f[..n]); Ok(n) }
}
#[derive(Clone, Default)]
pub struct SimBus(pub Arc<Mutex<Vec<Sim>>>);
impl Bus for SimBus {
    fn pads(&mut self) -> Vec<(gip::Pad, gip::Opener)> { if !self.0.lock().unwrap().iter().any(|s| s.found[0].pid == 0x02FF) { return vec![]; } let m = PAD.with(|p| p.clone()); vec![(gip::Pad { id: 7, vid: 0x3537, pid: 0x105E, firmware: "6.11".into() }, Box::new(move || Ok(Box::new(SimPad { mem: m.clone(), out: Default::default() }) as _)))] }
    fn list(&mut self) -> Vec<Found> { self.0.lock().unwrap().iter().flat_map(|s| s.found.clone()).collect() }
    fn open(&mut self, f: &Found) -> Res<Box<dyn Port>> { let s = self.0.lock().unwrap().iter().find(|s| s.found.contains(f)).cloned().ok_or("gone")?; Ok(Box::new(SimPort { s, out: Default::default(), feature: Default::default() })) }
}
fn sim(vid: u16, pid: u16, product: &str, uses: &[(i32, u16, u16)], brain: impl FnMut(&[u8]) -> Option<Vec<u8>> + Send + 'static) -> Sim {
    Sim { found: uses.iter().enumerate().map(|(i, u)| Found { path: format!("sim-{vid:04x}-{pid:04x}-{i}"), vid, pid, interface: u.0, page: u.1, usage: u.2, product: product.into(), ..Default::default() }).collect(), brain: Arc::new(Mutex::new(Box::new(brain))), log: Default::default(), off: Default::default() }
}

/// A profile sector in format 8, as such a mouse stores it.
pub fn sector() -> Vec<u8> {
    let mut v = vec![0xFFu8; 255]; v[..4].copy_from_slice(&[3, 3, 1, 0]);
    for (i, d) in [800u16, 1600, 3200, 0, 0].iter().enumerate() { let [l, h] = d.to_le_bytes(); v[4 + i * 5..9 + i * 5].copy_from_slice(&[l, h, l, h, 2]); }
    for i in 0..5 { v[48 + i * 4..52 + i * 4].copy_from_slice(&[0x80, 1, 0, 1 << i]); }
    let c = crate::drivers::crc(&v[..253]).to_be_bytes(); v[253..].copy_from_slice(&c); v
}
/// A wireless gaming mouse with analog buttons behind a receiver, starting out in its own memory mode.
pub fn logitech() -> Sim {
    let feats: Vec<u16> = vec![0, 0x0005, 0x0003, 0x2202, 0x8061, 0x8100, 0x1004, 0x1B0C, 0x0001];
    let (mut dpi, mut lod, mut rate, mut mode, mut stage) = (800u16, 2u8, 3u8, 1u8, 1u8);
    let mut hits = [[20u8, 9, 12], [20, 9, 12]]; let mut mem = sector(); let mut new: Vec<u8> = vec![];
    // Ranges as the sensor lists them. Pages hold 13 bytes, so numbers are split across them.
    let list: Vec<u8> = [100u16, 0xE001, 200, 0xE002, 500, 0xE005, 1000, 0xE00A, 2000, 0xE014, 5000, 0xE032, 10000, 0xE064, 44000, 0, 0].iter().flat_map(|w| w.to_be_bytes()).collect();
    sim(0x046D, 0xC54D, "USB Receiver", &[(0, 1, 2), (2, 0xFF00, 1), (2, 0xFF00, 2)], move |m| {
        if m[0] != 0x11 || m[1] != 1 { return None; }
        let (f, func, a) = (m[2] as usize, m[3] >> 4, &m[4..]);
        let mut r = [0u8; 16];
        let fail = |code| Some(vec![0x11, 1, 0xFF, m[2], m[3], code, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let at = (a[2] as usize) << 8 | a[3] as usize;
        match (*feats.get(f)?, func) {
            (0, 0) => { let id = (a[0] as u16) << 8 | a[1] as u16; r[0] = feats.iter().position(|x| *x == id).unwrap_or(0) as u8; }
            (0, 1) => { r[0] = 4; r[1] = 2; r[2] = a[2]; }
            (1, 0) => r[0] = feats.len() as u8 - 1, (1, 1) => r[..2].copy_from_slice(&feats.get(a[0] as usize)?.to_be_bytes()),
            (5, 0) => r[0] = 24,
            (5, 1) => { let n = &b"PRO X2 SUPERSTRIKE (sim)"[a[0] as usize..]; let k = n.len().min(16); r[..k].copy_from_slice(&n[..k]); }
            (5, 2) => r[0] = 3,
            (3, 0) => r[1..5].copy_from_slice(&[0xA1, 0xB2, 0xC3, 0xD4]),
            (0x2202, 2) => { r[2] = a[2]; for (i, b) in list.iter().skip(a[2] as usize * 13).take(13).enumerate() { r[3 + i] = *b; } }
            (0x2202, 5) => { let x = if mode == 1 { let i = 4 + stage as usize * 5; [mem[i + 1], mem[i]] } else { dpi.to_be_bytes() }; r[1..3].copy_from_slice(&x); r[5..7].copy_from_slice(&x); r[9] = lod; }
            (0x2202, 6) => { if mode == 1 { return fail(5); } if !(1..=3).contains(&a[5]) { return fail(2); } dpi = (a[1] as u16) << 8 | a[2] as u16; lod = a[5]; }
            (0x8061, 1) => r[1] = 0x7F, (0x8061, 2) => r[0] = if mode == 1 { mem[0] } else { rate },
            (0x8061, 3) => { if mode == 1 { return fail(2); } rate = a[0]; }
            (0x8100, 0) => r[..11].copy_from_slice(&[1, 8, 1, 5, 1, 5, 16, 0, 255, 10, 4]),
            (0x8100, 1) => mode = a[0], (0x8100, 2) => r[0] = mode,
            (0x8100, 3) => stage = mem[2], (0x8100, 4) => r[1] = 1,
            (0x8100, 5) => { if at + 16 > 255 || a[1] != 1 { return fail(2); } r.copy_from_slice(&mem[at..at + 16]); }
            (0x8100, 6) => { assert_eq!((a[1], (a[4] as usize) << 8 | a[5] as usize), (1, 255)); new.clear(); }
            (0x8100, 7) => new.extend(&a[..16]),
            (0x8100, 8) => { new.truncate(255); if crate::drivers::crc(&new[..253]).to_be_bytes() != new[253..] { return fail(4); } mem = new.clone(); }
            (0x8100, 0xB) => r[0] = stage, (0x8100, 0xC) => stage = a[0],
            (0x1004, 1) => { r[0] = 82; r[2] = 0; }
            (0x1B0C, 0) => r[..6].copy_from_slice(&[0, 3, 0x28, 0x14, 0x14, 1]),
            (0x1B0C, 1) => { if a[1] > 0x28 || a[2] > 0x15 || a[3] > 0x14 || (a[1] | a[3]) & 3 != 0 { return fail(2); } hits[a[0] as usize].copy_from_slice(&a[1..4]); r[..4].copy_from_slice(&a[..4]); }
            (0x1B0C, 2) => { r[0] = a[0]; r[1..4].copy_from_slice(&hits[a[0] as usize]); }
            _ => return fail(7),
        }
        let mut o = vec![0x11, 1, m[2], m[3]]; o.extend(r); Some(o)
    })
}
/// A Razer mouse with DPI stages, high polling rates, two lights and a clever wheel.
pub fn razer() -> Sim { razer_with(0x00CB, false) }
/// The same mouse, but it ignores every change.
pub fn razer_stuck() -> Sim { razer_with(0x00CC, true) }
fn razer_with(pid: u16, stuck: bool) -> Sim {
    let mut mem: HashMap<(u8, u8, u8), Vec<u8>> = HashMap::new();
    mem.insert((4, 6, 0), { let mut v = vec![1, 2, 3]; for (i, d) in [800u16, 1600, 3200].iter().enumerate() { let [h, l] = d.to_be_bytes(); v.extend([i as u8 + 1, h, l, h, l, 0, 0]); } v });
    mem.insert((0, 0x40, 0), vec![0, 8]); mem.insert((4, 5, 0), vec![0, 6, 64, 6, 64]);
    for (l, b) in [(1u8, 128u8), (4, 255)] { mem.insert((0x0F, 4, l), vec![1, l, b]); }
    mem.insert((2, 0x14, 0), vec![1, 0]); mem.insert((2, 0x16, 0), vec![1, 1]); mem.insert((2, 0x17, 0), vec![1, 1]);
    sim(0x1532, pid, "Razer Basilisk V3 (sim)", &[(0, 1, 2), (1, 1, 6), (3, 1, 0)], move |m| {
        if m[2] != 0x1F { return None; }
        assert_eq!(m[89], m[3..89].iter().fold(0, |a, b| a ^ b));
        let (class, cmd) = (m[7], m[8]); let mut o = m.to_vec(); o[1] = 2;
        let led = if class == 0x0F { m[10] } else { 0 };
        if (class, cmd) == (0, 0x81) { o[9] = 1; o[10] = 5; }
        else if (class, cmd) == (0, 0x82) { o[9..18].copy_from_slice(b"SIM000001"); }
        else if cmd & 0x80 != 0 { match mem.get(&(class, cmd & 0x7F, led)) { Some(v) => o[9..9 + v.len()].copy_from_slice(v), None => o[1] = 5 } }
        else if !stuck { mem.insert((class, cmd, led), m[9..9 + (m[6] as usize).min(80)].to_vec()); }
        Some(o)
    })
}
pub fn steelseries() -> Sim { sim(0x1038, 0x1824, "SteelSeries Rival 3", &[(0, 1, 2), (3, 0xFFC0, 1)], |_| None) }
pub fn asus() -> Sim {
    let mut prof = 0u8;
    let mut set = vec![7u16, 15, 31, 63, 3, 2, 0]; let mut led = [[0u8, 4, 255, 0, 0], [0, 4, 255, 0, 0]];
    let mut keys = [(0xF0u8, 1u8), (0xF1, 1), (0xF2, 1), (0xE4, 1), (0xE5, 1), (0xE6, 1), (0xE8, 1), (0xE9, 1)];
    sim(0x0B05, 0x195E, "ROG KERIS WIRELESS", &[(0, 0xFF01, 1), (1, 1, 2)], move |m| {
        let m = &m[1..]; let mut r = vec![0u8; 64]; r[..2].copy_from_slice(&m[..2]);
        match (m[0], m[1]) {
            (0x12, 0) => { r[10] = prof; r[15] = 1; r[14] = 2; }
            (0x12, 4) => for (i, w) in set.iter().enumerate() { r[4 + i * 2..6 + i * 2].copy_from_slice(&w.to_le_bytes()); },
            (0x12, 5) => for (i, k) in keys.iter().enumerate() { r[4 + i * 2] = k.0; r[5 + i * 2] = k.1; },
            (0x12, 3) => for (i, l) in led.iter().enumerate() { r[4 + i * 5..9 + i * 5].copy_from_slice(l); },
            (0x50, 2) => prof = m[2],
            (0x51, 0x31) => set[m[2] as usize] = m[4] as u16,
            (0x51, 0x21) => { let i = [0xF0u8, 0xF1, 0xF2, 0xE4, 0xE5, 0xE6, 0xE8, 0xE9].iter().position(|c| *c == m[4]).unwrap(); keys[i] = (m[6], m[7]); }
            (0x51, 0x28) => led[m[2] as usize].copy_from_slice(&m[4..9]),
            _ => {}
        }
        Some(r)
    })
}
pub fn via() -> Sim {
    let mut mem: HashMap<(u8, u8), [u8; 2]> = [((3, 1), [200, 0]), ((3, 2), [1, 0]), ((3, 3), [128, 0]), ((3, 4), [142, 255])].into();
    let mut s = sim(0x3434, 0x0361, "Keychron Q6 Max (sim)", &[(0, 1, 6), (1, 0xFF60, 0x61)], move |m| {
        let mut r = m[1..].to_vec();
        match m[1] {
            1 => { r[1] = 0; r[2] = 12; }
            8 => match mem.get(&(m[2], m[3])) { Some(v) => r[3..5].copy_from_slice(v), None => r[0] = 0xFF },
            7 => { mem.insert((m[2], m[3]), [m[4], m[5]]); } 9 => {} _ => r[0] = 0xFF,
        }
        Some(r)
    });
    for f in &mut s.found { f.maker = "Keychron".into(); }
    s
}
pub fn known(vid: u16, pid: u16, product: &str, usage: u16) -> Sim { sim(vid, pid, product, &[(0, 1, usage)], |_| None) }
pub fn desk() -> SimBus { SimBus(Arc::new(Mutex::new(vec![logitech(), razer(), via(), steelseries(), asus(), known(0x1B1C, 0x1BAC, "Corsair K70 MAX (sim)", 6), known(0x046D, 0xC232, "G HUB Virtual Keyboard", 6), known(0x0B05, 0x19AF, "AURA LED Controller", 0), known(0x045E, 0x0B12, "Xbox Controller", 5), known(0x045E, 0x02FF, "Controller (Xbox One For Windows)", 5)]))) }

pub struct SimOs(pub Mutex<HashMap<String, i64>>);
impl Default for SimOs { fn default() -> Self { SimOs(Mutex::new([("speed", 10), ("accel", 1), ("double", 500), ("swap", 0), ("lines", 3), ("chars", 3), ("hover", 1), ("delay", 1), ("rate", 31), ("sticky", 1), ("filter", 1), ("toggle", 0)].map(|(k, v)| (k.to_string(), v)).into())) } }
impl Os for SimOs {
    fn get(&self, id: &str) -> Option<i64> { self.0.lock().unwrap().get(id).copied() }
    fn put(&self, id: &str, n: i64) -> Res<()> { self.0.lock().unwrap().insert(id.into(), n); Ok(()) }
}
pub struct SimPanel(Mutex<(HashMap<u8, i64>, i64)>);
impl Default for SimPanel { fn default() -> Self { SimPanel(Mutex::new(([(0x10, 70), (0x12, 50), (0x16, 100), (0x18, 100), (0x1A, 96)].into(), 240))) } }
impl Panel for SimPanel {
    fn vcp(&self, c: u8) -> Option<(i64, i64)> { self.0.lock().unwrap().0.get(&c).map(|n| (*n, 100)) }
    fn set_vcp(&self, c: u8, n: i64) -> Res<()> { self.0.lock().unwrap().0.insert(c, n); Ok(()) }
    fn hz(&self) -> Option<(i64, Vec<i64>)> { Some((self.0.lock().unwrap().1, vec![60, 120, 144, 240])) }
    fn set_hz(&self, h: i64) -> Res<()> { self.0.lock().unwrap().1 = h; Ok(()) }
}

/// A GameSir G7 Pro, with four profiles and the memory of its dock.
type Memory = Arc<Mutex<HashMap<u8, Vec<u8>>>>;
thread_local! { pub static PAD: Memory = Arc::new(Mutex::new({
    let mut b = vec![0u8; 512]; b[0x20..0x24].fill(75); b[0x30] = 2; b[0xB2..0xB4].copy_from_slice(&[1, 9]);
    for a in [0x13F, 0x15F, 0xCF, 0xEB] { b[a..a + 4].copy_from_slice(&[5, 95, 0, 100]); }
    let mut d = vec![0u8; 512]; d[0x1F6..0x1FA].copy_from_slice(&[1, 10, 0, 60]);
    [(1, b.clone()), (2, b.clone()), (3, b.clone()), (4, b), (0x20, d)].into()
})); }
pub struct SimPad { pub mem: Memory, pub out: Mutex<Vec<(u8, Vec<u8>)>> }
impl gip::Talk for SimPad {
    fn send(&self, c: u8, d: &[u8]) -> Res<()> {
        assert_eq!(c, 0x0F); let mut out = self.out.lock().unwrap(); let mut mem = self.mem.lock().unwrap(); let mut say = |mut v: Vec<u8>| { v.resize(60, 0); out.push((0x10, v)); };
        let at = || (d[2] as usize) << 8 | d[3] as usize;
        match d[0] {
            0xF2 => { let mut v = vec![0u8; 60]; v[0] = 0xE0; v[29] = 64; say(v); }
            0x0B => say(vec![0x0C, 2]), 9 => say([0x0A].into_iter().chain("1631".bytes().flat_map(|c| [c, 0])).collect()),
            4 => { let n = d[4] as usize; let mut v = d[..5].to_vec(); v[0] = 5; v.extend(&mem[&d[1]][at()..at() + n]); say(v); }
            3 => { let n = d[4] as usize; assert!(d.len() == 60 && at() / 256 == (at() + n - 1) / 256, "crosses a page"); let a = at(); mem.get_mut(&d[1]).unwrap()[a..a + n].copy_from_slice(&d[5..5 + n]); say(vec![6, 0]); }
            _ => say(vec![6, 1]),
        }
        Ok(())
    }
    fn recv(&self, _: u32) -> Option<(u8, Vec<u8>)> { let mut o = self.out.lock().unwrap(); (!o.is_empty()).then(|| o.remove(0)) }
}
