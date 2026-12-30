//! Xbox-licensed controllers. Windows' own Xbox driver passes their messages on through \\.\XboxGIP, so no other driver is needed.
use crate::model::Res;

#[derive(Clone, Debug, PartialEq)]
pub struct Pad { pub id: u64, pub vid: u16, pub pid: u16, pub firmware: String }
/// An open line to one controller.
pub trait Talk: Send {
    fn send(&self, command: u8, data: &[u8]) -> Res<()>;
    /// The next message from this controller, or nothing if none came in time.
    fn recv(&self, ms: u32) -> Option<(u8, Vec<u8>)>;
}
/// Opened only while a page is read or a setting is changed, so games never share the controller with an open line.
pub type Opener = Box<dyn Fn() -> Res<Box<dyn Talk>> + Send>;

/// Device number, command and data of a message.
#[cfg(any(windows, test))]
fn parse(b: &[u8]) -> Option<(u64, u8, &[u8])> {
    let n = u32::from_le_bytes(b.get(12..16)?.try_into().ok()?) as usize;
    Some((u64::from_le_bytes(b[..8].try_into().ok()?), b[8], b.get(20..20 + n)?))
}
#[cfg(any(windows, test))]
fn frame(id: u64, command: u8, sequence: u8, data: &[u8]) -> Vec<u8> {
    let mut m = id.to_le_bytes().to_vec(); m.extend([command, 0, sequence, 0]); m.extend((data.len() as u32).to_le_bytes()); m.extend([0; 4]); m.extend(data); m
}
/// The message a controller announces itself with.
#[cfg(any(windows, test))]
fn arrival(b: &[u8]) -> Option<Pad> {
    let (id, 2, d) = parse(b)? else { return None };
    let w = |i: usize| d.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]]));
    Some(Pad { id, vid: w(8)?, pid: w(10)?, firmware: format!("{}.{}", w(12)?, w(14)?) })
}

#[cfg(windows)]
pub use win::list;
#[cfg(windows)]
mod win {
    use super::*;
    use std::{sync::Mutex, time::{Duration, Instant}};
    use windows::{core::w, Win32::{Foundation::*, Storage::FileSystem::*, System::{Threading::*, IO::*}}};
    const REENUMERATE: u32 = 0x4000_1CD0;
    const WAITING: usize = 4;
    struct Slot { over: Box<OVERLAPPED>, buf: Vec<u8>, live: bool }
    /// The driver drops messages nobody waits for, so several reads are always waiting.
    struct Line { file: HANDLE, slots: Vec<Slot> }
    // SAFETY: the handles and buffers belong to this line alone, and a lock guards every use.
    unsafe impl Send for Line {}
    const GONE: &str = "The controller could not be reached. Turn it on and connect it with its cable or receiver.";
    fn event() -> Res<Box<OVERLAPPED>> { unsafe { Ok(Box::new(OVERLAPPED { hEvent: CreateEventW(None, true, false, None).map_err(|e| e.message())?, ..Default::default() })) } }
    impl Line {
        fn open() -> Res<Line> {
            let file = unsafe { CreateFileW(w!(r"\\.\XboxGIP"), GENERIC_READ.0 | GENERIC_WRITE.0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAG_OVERLAPPED, None) }.map_err(|_| GONE)?;
            let mut l = Line { file, slots: vec![] };
            for _ in 0..WAITING { l.slots.push(Slot { over: event()?, buf: vec![0; 4096], live: false }); }
            for i in 0..WAITING { l.wait_for(i)?; }
            // Asks the driver to announce every controller again, to this line only.
            l.finish(|o| unsafe { DeviceIoControl(file, REENUMERATE, None, 0, None, 0, None, Some(o)) })?;
            Ok(l)
        }
        fn wait_for(&mut self, i: usize) -> Res<()> {
            let s = &mut self.slots[i]; let event = s.over.hEvent;
            unsafe { let _ = ResetEvent(event); *s.over = OVERLAPPED { hEvent: event, ..Default::default() }; }
            // SAFETY: the buffer and the record live in the slot until the read has ended. See Drop.
            let r = unsafe { ReadFile(self.file, Some(&mut s.buf), None, Some(&mut *s.over)) };
            s.live = r.is_ok() || r.is_err_and(|e| e.code() == ERROR_IO_PENDING.to_hresult());
            if s.live { Ok(()) } else { Err(GONE.into()) }
        }
        /// Runs a request to its end, for at most a second.
        fn finish(&self, f: impl FnOnce(*mut OVERLAPPED) -> windows::core::Result<()>) -> Res<()> {
            let mut o = event()?; let r = f(&mut *o); let mut n = 0;
            let ok = match r {
                Ok(()) => true,
                Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => unsafe {
                    if WaitForSingleObject(o.hEvent, 1000) != WAIT_OBJECT_0 { let _ = CancelIoEx(self.file, Some(&*o)); }
                    GetOverlappedResult(self.file, &*o, &mut n, true).is_ok()
                },
                Err(_) => false,
            };
            unsafe { let _ = CloseHandle(o.hEvent); }
            if ok { Ok(()) } else { Err(GONE.into()) }
        }
        fn write(&self, d: &[u8]) -> Res<()> { self.finish(|o| unsafe { WriteFile(self.file, Some(d), None, Some(o)) }) }
        fn next(&mut self, ms: u32) -> Option<Vec<u8>> {
            let live: Vec<usize> = (0..self.slots.len()).filter(|i| self.slots[*i].live).collect(); if live.is_empty() { return None; }
            let events: Vec<HANDLE> = live.iter().map(|i| self.slots[*i].over.hEvent).collect();
            let i = *live.get(unsafe { WaitForMultipleObjects(&events, false, ms) }.0.wrapping_sub(WAIT_OBJECT_0.0) as usize)?;
            let mut n = 0; let s = &mut self.slots[i]; s.live = false;
            let r = unsafe { GetOverlappedResult(self.file, &*s.over, &mut n, false) }.is_ok().then(|| s.buf[..(n as usize).min(s.buf.len())].to_vec());
            let _ = self.wait_for(i); r.or(Some(vec![]))
        }
    }
    impl Drop for Line {
        fn drop(&mut self) { unsafe {
            let _ = CancelIoEx(self.file, None);
            for s in &mut self.slots { if s.live { let mut n = 0; let _ = GetOverlappedResult(self.file, &*s.over, &mut n, true); } let _ = CloseHandle(s.over.hEvent); }
            let _ = CloseHandle(self.file);
        } }
    }
    struct One { line: Mutex<Line>, id: u64, sequence: Mutex<u8> }
    impl Talk for One {
        fn send(&self, command: u8, data: &[u8]) -> Res<()> {
            let n = { let mut s = self.sequence.lock().unwrap(); *s = *s % 255 + 1; *s };
            self.line.lock().unwrap().write(&frame(self.id, command, n, data))
        }
        fn recv(&self, ms: u32) -> Option<(u8, Vec<u8>)> {
            let end = Instant::now() + Duration::from_millis(ms as u64);
            loop {
                let left = end.saturating_duration_since(Instant::now()).as_millis() as u32; if left == 0 { return None; }
                let b = self.line.lock().unwrap().next(left)?;
                if let Some((id, c, d)) = parse(&b) { if id == self.id && c != 0x20 { return Some((c, d.to_vec())); } }
            }
        }
    }
    pub fn list() -> Vec<(Pad, Opener)> {
        let Ok(mut l) = Line::open() else { return vec![] }; let mut v: Vec<Pad> = vec![]; let end = Instant::now() + Duration::from_millis(500);
        while Instant::now() < end { if let Some(p) = l.next(100).and_then(|b| arrival(&b)) { if !v.iter().any(|x| x.id == p.id) { v.push(p); } } }
        v.into_iter().map(|p| { let id = p.id; (p, Box::new(move || Ok(Box::new(One { line: Mutex::new(Line::open()?), id, sequence: Mutex::new(0) }) as Box<dyn Talk>)) as Opener) }).collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn messages_are_read_and_written() {
        let m = frame(0x1122, 0x0F, 7, &[0xF2, 0]); assert_eq!(m.len(), 22); assert_eq!(parse(&m), Some((0x1122, 0x0F, &[0xF2u8, 0][..])));
        assert!(parse(&m[..21]).is_none() && parse(&[]).is_none());
        let mut d = vec![0u8; 8]; for w in [0x3537u16, 0x105D, 6, 31, 0, 0] { d.extend(w.to_le_bytes()); }
        assert_eq!(arrival(&frame(5, 2, 0, &d)), Some(Pad { id: 5, vid: 0x3537, pid: 0x105D, firmware: "6.31".into() })); assert!(arrival(&m).is_none() && arrival(&frame(5, 2, 0, &d[..9])).is_none());
    }
}
