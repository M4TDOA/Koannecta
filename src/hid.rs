//! Access to USB HID devices, behind traits so the drivers can be tested without hardware.
use crate::model::Res;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found { pub path: String, pub vid: u16, pub pid: u16, pub interface: i32, pub page: u16, pub usage: u16, pub maker: String, pub product: String, pub serial: String }

pub trait Port: Send {
    /// The first byte is the report number, 0 when the device has none.
    fn write(&self, data: &[u8]) -> Res<()>;
    /// Returns 0 when nothing came in time.
    fn read(&self, buf: &mut [u8], ms: i32) -> Res<usize>;
    fn set_feature(&self, data: &[u8]) -> Res<()>;
    fn get_feature(&self, buf: &mut [u8]) -> Res<usize>;
    /// Throws away replies to earlier requests, ours or another app's.
    fn drain(&self) { let mut b = [0u8; 65]; for _ in 0..64 { if !matches!(self.read(&mut b, 0), Ok(n) if n > 0) { break; } } }
}
pub trait Bus: Send {
    fn list(&mut self) -> Vec<Found>;
    fn open(&mut self, f: &Found) -> Res<Box<dyn Port>>;
    /// Xbox-licensed controllers. Windows hides what they really are behind one product number.
    fn pads(&mut self) -> Vec<(crate::gip::Pad, crate::gip::Opener)> { vec![] }
}

pub struct Usb(hidapi::HidApi);
impl Usb { pub fn new() -> Res<Usb> { hidapi::HidApi::new().map(Usb).map_err(|e| format!("USB devices could not be read: {e}")) } }
impl Bus for Usb {
    #[cfg(windows)]
    fn pads(&mut self) -> Vec<(crate::gip::Pad, crate::gip::Opener)> { crate::gip::list() }
    fn list(&mut self) -> Vec<Found> {
        if self.0.reset_devices().and_then(|_| self.0.add_devices(0, 0)).is_err() { return vec![]; }
        let s = |x: Option<&str>| x.unwrap_or("").trim_matches(|c: char| c.is_whitespace() || c == '\0').to_string();
        self.0.device_list().map(|d| Found { path: d.path().to_string_lossy().into_owned(), vid: d.vendor_id(), pid: d.product_id(), interface: d.interface_number(), page: d.usage_page(), usage: d.usage(),
            maker: s(d.manufacturer_string()), product: s(d.product_string()), serial: s(d.serial_number()) }).collect()
    }
    fn open(&mut self, f: &Found) -> Res<Box<dyn Port>> {
        let p = std::ffi::CString::new(f.path.as_str()).map_err(|e| e.to_string())?;
        self.0.open_path(&p).map(|d| Box::new(UsbPort(d)) as Box<dyn Port>).map_err(|e| format!("The device could not be opened: {e}"))
    }
}
struct UsbPort(hidapi::HidDevice);
const LOST: &str = "The device did not accept the command. Check that it is on, and close the brand's own software.";
impl Port for UsbPort {
    fn write(&self, d: &[u8]) -> Res<()> { self.0.write(d).map(|_| ()).map_err(|_| LOST.into()) }
    fn read(&self, b: &mut [u8], ms: i32) -> Res<usize> { self.0.read_timeout(b, ms).map_err(|_| LOST.into()) }
    fn set_feature(&self, d: &[u8]) -> Res<()> { self.0.send_feature_report(d).map_err(|_| LOST.into()) }
    fn get_feature(&self, b: &mut [u8]) -> Res<usize> { self.0.get_feature_report(b).map_err(|_| LOST.into()) }
}
