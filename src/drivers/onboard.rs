//! The profile stored inside newer Logitech gaming mice (profile formats 7 and 8).
//! Nothing is written unless the stored profile is intact and looks exactly as expected, and a write that does not read back is undone.
use super::hidpp::Logitech;
use crate::model::*;

const PAGE: u16 = 0x8100;
const STAGES: usize = 4; // five entries of X, Y (low byte first) and lift-off distance
const BUTTONS: usize = 48;

pub struct Memory { sector: u16, size: usize, pub buttons: usize, pub data: Vec<u8>, limits: (i64, i64) }

pub fn crc(d: &[u8]) -> u16 { d.iter().fold(0xFFFF, |mut c: u16, b| { c ^= (*b as u16) << 8; for _ in 0..8 { c = if c & 0x8000 != 0 { c << 1 ^ 0x1021 } else { c << 1 }; } c }) }

fn read(d: &Logitech, sector: u16, size: usize) -> Res<Vec<u8>> {
    let mut v = vec![0u8; size]; let [s, t] = sector.to_be_bytes(); let mut at = 0;
    while at < size {
        // Reading past the end is an error, so the last piece overlaps the one before.
        let from = at.min(size - 16); let [h, l] = (from as u16).to_be_bytes();
        v[from..from + 16].copy_from_slice(&d.ask(PAGE, 5, &[s, t, h, l])?); at += 16;
    }
    Ok(v)
}
fn write(d: &Logitech, sector: u16, v: &[u8]) -> Res<()> {
    let ([s, t], [h, l]) = (sector.to_be_bytes(), (v.len() as u16).to_be_bytes());
    d.ask(PAGE, 6, &[s, t, 0, 0, h, l])?;
    for c in v.chunks(16) { let mut b = [0xFFu8; 16]; b[..c.len()].copy_from_slice(c); d.ask(PAGE, 7, &b)?; }
    d.ask(PAGE, 8, &[]).map(|_| ())
}
fn sealed(v: &[u8]) -> bool { let n = v.len() - 2; crc(&v[..n]).to_be_bytes() == v[n..] }

impl Memory {
    /// The profile in use, or why it cannot be edited.
    pub fn open(d: &Logitech, limits: (i64, i64)) -> Res<Memory> {
        let i = d.ask(PAGE, 0, &[])?;
        let (format, buttons, size) = (i[1], i[5] as usize, (i[7] as usize) << 8 | i[8] as usize);
        if i[0] != 1 || !(7..=8).contains(&format) || !(160..=1024).contains(&size) || buttons > 16 { return Err(format!("Profile format {format} is not supported.")); }
        let r = d.ask(PAGE, 4, &[])?; let sector = (r[0] as u16) << 8 | r[1] as u16;
        if !(1..=15).contains(&sector) { return Err("The mouse is using its factory profile, which cannot be changed.".into()); }
        let m = Memory { sector, size, buttons, data: read(d, sector, size)?, limits };
        if !sealed(&m.data) || m.data[0] > 6 || m.data[1] > 6 || m.data[2] > 4 || m.data[3] > 4 || m.stages().is_empty() || m.data[2] as usize >= m.stages().len() { return Err("The profile in the mouse has an unknown layout.".into()); }
        Ok(m)
    }
    fn xy(&self, i: usize) -> (i64, i64) { let a = STAGES + i * 5; let w = |p: usize| self.data[p] as i64 | (self.data[p + 1] as i64) << 8; (w(a), w(a + 2)) }
    pub fn stages(&self) -> Vec<i64> { (0..5).map(|i| self.xy(i)).take_while(|(x, y)| *x >= self.limits.0 && *x <= self.limits.1 && *y >= self.limits.0 && *y <= self.limits.1).map(|s| s.0).collect() }
    pub fn set_stages(&mut self, s: &[i64], active: usize) {
        let lod = self.lod();
        for i in 0..5 {
            let a = STAGES + i * 5; let keep = self.data[a + 4]; let [l, h] = s.get(i).map_or(0, |d| *d as u16).to_le_bytes();
            self.data[a..a + 5].copy_from_slice(&[l, h, l, h, if i < s.len() { lod } else { keep }]);
        }
        self.data[2] = active as u8;
        if self.data[3] as usize >= s.len() { self.data[3] = 0; }
    }
    pub fn lod(&self) -> u8 { self.data[STAGES + 4] }
    pub fn set_lod(&mut self, l: u8) { for i in 0..self.stages().len() { self.data[STAGES + i * 5 + 4] = l; } }
    pub fn rate(&self) -> i64 { 125 << self.data[0] }
    /// Two rates are stored, one for the cable and one for wireless. Both are set, so the choice holds either way.
    pub fn set_rate(&mut self, hz: i64) { let i = (hz / 125).ilog2() as u8; self.data[0] = i; self.data[1] = i; }
    pub fn button(&self, i: usize) -> [u8; 4] { self.data[BUTTONS + i * 4..BUTTONS + i * 4 + 4].try_into().unwrap() }
    pub fn set_button(&mut self, i: usize, b: [u8; 4]) { self.data[BUTTONS + i * 4..BUTTONS + i * 4 + 4].copy_from_slice(&b); }

    pub fn save(mut self, d: &Logitech) -> Res<()> {
        let old = read(d, self.sector, self.size)?;
        let n = self.size - 2; let c = crc(&self.data[..n]).to_be_bytes(); self.data[n..].copy_from_slice(&c);
        if self.data == old { return Ok(()); }
        if !sealed(&old) { return Err("The profile in the mouse changed while it was being edited. Try again.".into()); }
        let r = write(d, self.sector, &self.data).and_then(|_| read(d, self.sector, self.size));
        if r.as_ref() != Ok(&self.data) {
            let back = write(d, self.sector, &old).and_then(|_| read(d, self.sector, self.size)) == Ok(old);
            return Err(if back { "The mouse did not keep the change. Its earlier profile was put back." } else { "The mouse did not keep the change. Unplug it, plug it in again and check its settings." }.into());
        }
        // Leaving memory mode for a moment makes the mouse read its profile again.
        d.ask(PAGE, 1, &[2])?; d.ask(PAGE, 1, &[1])?;
        let [s, t] = self.sector.to_be_bytes(); d.ask(PAGE, 3, &[s, t]).map(|_| ())
    }
    pub fn dump(&self) -> String { format!("sector {}: {}", self.sector, self.data.iter().map(|b| format!("{b:02x}")).collect::<String>()) }
}
#[cfg(test)]
mod tests { #[test] fn crc_matches_the_published_check_value() { assert_eq!(super::crc(b"123456789"), 0x29B1); } }
