//! Test double for hidapi: a simulated G305 behind a LIGHTSPEED receiver.
use std::collections::VecDeque;
use std::ffi::{CStr, CString};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub struct HidError(pub String);
impl std::fmt::Display for HidError { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "{}", self.0) } }

pub struct Sim {
    pub long_q: VecDeque<Vec<u8>>,
    pub short_q: VecDeque<Vec<u8>>,
    pub asleep: bool,
    pub unplugged: bool,
    pub onboard_mode: u8,
    pub spy_on: bool,
    pub mapping: [u8; 16],
    pub dpi: u16,
    pub rate_ms: u8,
    pub reg0: [u8; 3],
    pub dpi_sets: Vec<u16>,
    pub mapping_sets: usize,
    pub name: &'static [u8],
    pub model_id: [u8; 6],
    pub buttons: u8,
}
pub static SIM: Mutex<Sim> = Mutex::new(Sim { long_q: VecDeque::new(), short_q: VecDeque::new(), asleep: false, unplugged: false,
    onboard_mode: 1, spy_on: false, mapping: [1,2,3,4,5,0,0,0,0,0,0,0,0,0,0,0], dpi: 1600, rate_ms: 1, reg0: [0;3], dpi_sets: Vec::new(), mapping_sets: 0,
    name: b"G305 Lightspeed Wireless Gaming Mouse", model_id: [0x40, 0x74, 0, 0, 0, 0], buttons: 6 });
pub static CV: Condvar = Condvar::new();

// Feature table of a real G305 (Solaar docs/devices/G305 ... 4074.text).
const FEATURES: &[u16] = &[0x0000, 0x0001, 0x0003, 0x0005, 0x1D4B, 0x1000, 0x8070, 0x8100, 0x8110, 0x8060, 0x8090, 0x00C2, 0x1802, 0x1803, 0x1806,
    0x1811, 0x1805, 0x1830, 0x1890, 0x1DF3, 0x1E00, 0x1EB0, 0x1861, 0x18B1, 0x1E22, 0x1801, 0x2201];

pub fn push_event(r: Vec<u8>, short: bool) {
    let mut s = SIM.lock().unwrap();
    if short { s.short_q.push_back(r) } else { s.long_q.push_back(r) }
    CV.notify_all();
}

fn answer(s: &mut Sim, req: &[u8]) -> Option<(Vec<u8>, bool)> {
    let dev = req[1];
    if req[0] == 0x10 {
        // receiver register access
        let mut r = vec![0x10, 0xFF, req[2], req[3], 0, 0, 0];
        if req[2] == 0x81 && req[3] == 0 { r[4..7].copy_from_slice(&s.reg0); }
        if req[2] == 0x80 && req[3] == 0 { s.reg0 = [req[4], req[5], req[6]]; }
        return Some((r, true));
    }
    let (fi, fun) = (req[2], req[3] >> 4);
    let mut r = vec![0u8; 20];
    r[..4].copy_from_slice(&req[..4]);
    if dev != 1 || s.asleep {
        // HID++ 1.0 error 0x09 from the receiver: no device there / asleep
        return Some((vec![0x10, dev, 0x8F, fi, req[3], 0x09, 0], true));
    }
    let id = *FEATURES.get(fi as usize)?;
    let p = &req[4..];
    let out = &mut r[4..];
    match (id, fun) {
        (0x0000, 0) => { let want = u16::from_be_bytes([p[0], p[1]]); out[0] = FEATURES.iter().position(|&f| f == want).unwrap_or(0) as u8; }
        (0x0000, 1) => { out[0] = 4; out[1] = 2; out[2] = p[2]; }
        (0x0001, 0) => out[0] = (FEATURES.len() - 1) as u8,
        (0x0001, 1) => { let f = FEATURES[p[0] as usize]; out[..2].copy_from_slice(&f.to_be_bytes()); }
        (0x0003, 0) => { out[0] = 3; out[6] = 0x04; out[7..13].copy_from_slice(&s.model_id); }
        (0x0005, 0) => out[0] = s.name.len() as u8,
        (0x0005, 1) => { let name = s.name; let o = p[0] as usize; let end = (o + 16).min(name.len()); out[..end - o].copy_from_slice(&name[o..end]); }
        (0x1000, 0) => { out[0] = 55; out[1] = 30; out[2] = 0; }
        (0x8100, 1) => s.onboard_mode = p[0],
        (0x8100, 2) => out[0] = s.onboard_mode,
        (0x8110, 0) => out[0] = s.buttons,
        (0x8110, 1) => s.spy_on = true,
        (0x8110, 2) => s.spy_on = false,
        (0x8110, 3) => out[..16].copy_from_slice(&s.mapping),
        (0x8110, 4) => { s.mapping.copy_from_slice(&p[..16]); s.mapping_sets += 1; }
        (0x8060, 0) => out[0] = 0b1000_1011,
        (0x8060, 1) => out[0] = s.rate_ms,
        (0x8060, 2) => { if s.onboard_mode != 2 { return Some((vec![0x11,1,0xFF,fi,req[3],0x05,0,0,0,0,0,0,0,0,0,0,0,0,0,0], false)); } s.rate_ms = p[0]; }
        (0x2201, 1) => out[..9].copy_from_slice(&[0, 0x00, 0xC8, 0xE0, 0x32, 0x2E, 0xE0, 0, 0]),
        (0x2201, 2) => { out[0] = 0; out[1..3].copy_from_slice(&s.dpi.to_be_bytes()); out[3..5].copy_from_slice(&1600u16.to_be_bytes()); }
        (0x2201, 3) => { s.dpi = u16::from_be_bytes([p[1], p[2]]); s.dpi_sets.push(s.dpi); }
        _ => return Some((vec![0x11,1,0xFF,fi,req[3],0x07,0,0,0,0,0,0,0,0,0,0,0,0,0,0], false)),
    }
    Some((r, false))
}

pub struct DeviceInfo { path: CString, usage: u16 }
impl DeviceInfo {
    pub fn vendor_id(&self) -> u16 { 0x046D }
    pub fn product_id(&self) -> u16 { 0xC53F }
    pub fn usage_page(&self) -> u16 { 0xFF00 }
    pub fn usage(&self) -> u16 { self.usage }
    pub fn path(&self) -> &CStr { &self.path }
    pub fn product_string(&self) -> Option<&str> { Some("USB Receiver") }
    pub fn interface_number(&self) -> i32 { 2 }
    pub fn serial_number(&self) -> Option<&str> { None }
}

pub struct HidApi { list: Vec<DeviceInfo> }
impl HidApi {
    fn make() -> Vec<DeviceInfo> {
        if SIM.lock().unwrap().unplugged { return vec![]; }
        vec![DeviceInfo { path: CString::new("short").unwrap(), usage: 1 }, DeviceInfo { path: CString::new("long").unwrap(), usage: 2 }]
    }
    pub fn new() -> Result<HidApi, HidError> { Ok(HidApi { list: Self::make() }) }
    pub fn refresh_devices(&mut self) -> Result<(), HidError> { self.list = Self::make(); Ok(()) }
    pub fn device_list(&self) -> impl Iterator<Item = &DeviceInfo> { self.list.iter() }
    pub fn open_path(&self, p: &CStr) -> Result<HidDevice, HidError> { Ok(HidDevice { short: p.to_bytes() == b"short" }) }
}

pub struct HidDevice { short: bool }
impl HidDevice {
    pub fn write(&self, data: &[u8]) -> Result<usize, HidError> {
        let mut s = SIM.lock().unwrap();
        if s.unplugged { return Err(HidError("gone".into())); }
        if let Some((r, short)) = answer(&mut s, data) {
            if short { s.short_q.push_back(r) } else { s.long_q.push_back(r) }
            CV.notify_all();
        }
        Ok(data.len())
    }
    pub fn read_timeout(&self, buf: &mut [u8], ms: i32) -> Result<usize, HidError> {
        let deadline = Instant::now() + Duration::from_millis(ms as u64);
        let mut s = SIM.lock().unwrap();
        loop {
            if s.unplugged { return Err(HidError("gone".into())); }
            let q = if self.short { &mut s.short_q } else { &mut s.long_q };
            if let Some(r) = q.pop_front() { buf[..r.len()].copy_from_slice(&r); return Ok(r.len()); }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() { return Ok(0); }
            s = CV.wait_timeout(s, left).unwrap().0;
        }
    }
}
