//! Talking to Logitech mice over HID++ 2.0.
//!
//! A request is a long report `[0x11, device index, feature index,
//! function << 4 | software id, params...]` and the reply echoes the first
//! four bytes. Windows exposes short (7-byte) and long (20-byte) reports as
//! two HID collections; requests go to the long one, and a reader thread on
//! each collection hands replies to the waiting request and everything else
//! (button presses, battery changes, reconnects) to the event sink.

use std::collections::BTreeMap;
use std::ffi::CString;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use hidapi::{HidApi, HidDevice};

pub const LOGITECH: u16 = 0x046D;
const USAGE_PAGE: u16 = 0xFF00;
const USAGE_SHORT: u16 = 0x0001;
const USAGE_LONG: u16 = 0x0002;
const REPORT_SHORT: u8 = 0x10;
const REPORT_LONG: u8 = 0x11;
const SHORT_LEN: usize = 7;
const LONG_LEN: usize = 20;
/// Our software id. Replies to other programs carry theirs and are ignored.
const SW_ID: u8 = 0x0D;
/// Device index of a device plugged in directly (not through a receiver).
pub const DIRECT: u8 = 0xFF;

pub const TIMEOUT: Duration = Duration::from_millis(1500);
pub const PING_TIMEOUT: Duration = Duration::from_millis(400);

// Feature ids.
pub const ROOT: u16 = 0x0000;
pub const FEATURE_SET: u16 = 0x0001;
pub const FW_INFO: u16 = 0x0003;
pub const DEVICE_NAME: u16 = 0x0005;
pub const BATTERY_STATUS: u16 = 0x1000;
pub const BATTERY_VOLTAGE: u16 = 0x1001;
pub const UNIFIED_BATTERY: u16 = 0x1004;
pub const WIRELESS_STATUS: u16 = 0x1D4B;
pub const ADJUSTABLE_DPI: u16 = 0x2201;
pub const EXTENDED_DPI: u16 = 0x2202;
pub const REPORT_RATE: u16 = 0x8060;
pub const EXTENDED_REPORT_RATE: u16 = 0x8061;
pub const ONBOARD_PROFILES: u16 = 0x8100;
pub const BUTTON_SPY: u16 = 0x8110;

pub fn feature_name(id: u16) -> &'static str {
    match id {
        0x0000 => "Root",
        0x0001 => "Feature set",
        0x0003 => "Firmware info",
        0x0005 => "Device name",
        0x1000 => "Battery status",
        0x1001 => "Battery voltage",
        0x1004 => "Unified battery",
        0x1D4B => "Wireless status",
        0x1B04 => "Special keys & buttons",
        0x2201 => "Adjustable DPI",
        0x2202 => "Extended DPI",
        0x8060 => "Report rate",
        0x8061 => "Extended report rate",
        0x8070 | 0x8071 => "LED effects",
        0x8090 => "Mode status",
        0x8100 => "Onboard profiles",
        0x8110 => "Mouse button spy",
        _ => "",
    }
}

#[derive(Debug)]
pub enum Error {
    Hid(String),
    Timeout,
    Disconnected,
    /// HID++ 2.0 error code from the device.
    Device(u8),
    /// HID++ 1.0 error from the receiver (0x09 usually means the mouse is
    /// asleep or switched off).
    Receiver(u8),
    Unsupported(u16),
    Other(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Hid(e) => write!(f, "HID error: {e}"),
            Error::Timeout => write!(f, "no reply from the mouse"),
            Error::Disconnected => write!(f, "the receiver was unplugged"),
            Error::Device(c) => write!(f, "the mouse rejected the request ({})", device_error(*c)),
            Error::Receiver(c) => write!(f, "the receiver rejected the request (error {c:#04x}; the mouse may be off or asleep)"),
            Error::Unsupported(id) => write!(f, "the mouse lacks feature {id:#06x}"),
            Error::Other(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<hidapi::HidError> for Error {
    fn from(e: hidapi::HidError) -> Self {
        Error::Hid(e.to_string())
    }
}

fn device_error(code: u8) -> &'static str {
    match code {
        0x02 => "invalid argument",
        0x03 => "out of range",
        0x04 => "hardware error",
        0x05 => "internal error",
        0x06 => "invalid feature index",
        0x07 => "invalid function",
        0x08 => "busy",
        0x09 => "unsupported",
        _ => "unknown error",
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// What the readers hand over besides replies.
#[derive(Debug)]
pub enum HidEvent {
    Report(Vec<u8>),
    /// The receiver went away (unplugged).
    Lost,
}

pub type Sink = Arc<dyn Fn(HidEvent) + Send + Sync>;

#[derive(Default)]
struct Pending {
    /// Bytes 1..=3 the reply must echo.
    key: Option<[u8; 3]>,
    reply: Option<Result<[u8; 16]>>,
}

struct Shared {
    pending: Mutex<Pending>,
    ready: Condvar,
    alive: AtomicBool,
}

impl Shared {
    fn deliver(&self, r: &[u8]) -> bool {
        let Ok(mut p) = self.pending.lock() else { return false };
        let Some([dev, b2, b3]) = p.key else { return false };
        if r.len() < SHORT_LEN || r[1] != dev {
            return false;
        }
        let result = if r[2] == b2 && r[3] == b3 {
            let mut payload = [0u8; 16];
            let n = (r.len() - 4).min(16);
            payload[..n].copy_from_slice(&r[4..4 + n]);
            Ok(payload)
        } else if r[2] == 0xFF && r[3] == b2 && r[4] == b3 {
            Err(Error::Device(r[5]))
        } else if r[2] == 0x8F && r[3] == b2 && r[4] == b3 {
            Err(Error::Receiver(r[5]))
        } else {
            return false;
        };
        p.key = None;
        p.reply = Some(result);
        self.ready.notify_all();
        true
    }
}

/// Unsolicited traffic: HID++ 1.0 notifications (sub id below 0x80) and
/// HID++ 2.0 events (software id 0).
fn is_notification(r: &[u8]) -> bool {
    if r.len() < 4 || r[2] >= 0x80 {
        return false;
    }
    match r[0] {
        REPORT_SHORT => true,
        REPORT_LONG => r[3] & 0x0F == 0,
        _ => false,
    }
}

fn spawn_reader(dev: HidDevice, shared: Arc<Shared>, sink: Sink) {
    let _ = std::thread::Builder::new().name("hid-reader".into()).spawn(move || {
        let mut buf = [0u8; 64];
        while shared.alive.load(Ordering::SeqCst) {
            match dev.read_timeout(&mut buf, 200) {
                Ok(0) => {}
                Ok(n) => {
                    let r = &buf[..n];
                    if !shared.deliver(r) && is_notification(r) {
                        sink(HidEvent::Report(r.to_vec()));
                    }
                }
                Err(_) => {
                    if shared.alive.swap(false, Ordering::SeqCst) {
                        if let Ok(mut p) = shared.pending.lock() {
                            if p.key.take().is_some() {
                                p.reply = Some(Err(Error::Disconnected));
                            }
                        }
                        shared.ready.notify_all();
                        sink(HidEvent::Lost);
                    }
                    break;
                }
            }
        }
    });
}

/// One HID++ interface of a receiver or wired mouse: its short and long
/// collections.
#[derive(Clone, Debug)]
pub struct Interface {
    pub product_id: u16,
    pub product: String,
    pub long: Option<CString>,
    pub short: Option<CString>,
}

/// Lists Logitech HID++ interfaces, pairing each one's two collections.
pub fn interfaces(api: &HidApi) -> Vec<Interface> {
    let mut map: BTreeMap<(u16, i32, String), Interface> = BTreeMap::new();
    for d in api.device_list() {
        if d.vendor_id() != LOGITECH || d.usage_page() != USAGE_PAGE {
            continue;
        }
        let key = (d.product_id(), d.interface_number(), d.serial_number().unwrap_or("").to_string());
        let entry = map.entry(key).or_insert_with(|| Interface {
            product_id: d.product_id(),
            product: d.product_string().unwrap_or("Logitech device").to_string(),
            long: None,
            short: None,
        });
        match d.usage() {
            USAGE_LONG => entry.long = Some(d.path().to_owned()),
            USAGE_SHORT => entry.short = Some(d.path().to_owned()),
            _ => {}
        }
    }
    map.into_values().filter(|i| i.long.is_some()).collect()
}

/// Every Logitech HID collection, for the diagnostics report.
pub fn describe_all(api: &HidApi) -> Vec<String> {
    api.device_list()
        .filter(|d| d.vendor_id() == LOGITECH)
        .map(|d| {
            format!(
                "{:04x}:{:04x} if{} usage {:04x}:{:04x} {:?}",
                d.vendor_id(),
                d.product_id(),
                d.interface_number(),
                d.usage_page(),
                d.usage(),
                d.product_string().unwrap_or("")
            )
        })
        .collect()
}

pub struct Transport {
    long: HidDevice,
    short: Option<HidDevice>,
    shared: Arc<Shared>,
    pub info: Interface,
}

impl Transport {
    pub fn open(api: &HidApi, info: &Interface, sink: Sink) -> Result<Transport> {
        let long_path = info.long.as_ref().ok_or_else(|| Error::Other("no long-report collection".into()))?;
        let shared = Arc::new(Shared { pending: Mutex::new(Pending::default()), ready: Condvar::new(), alive: AtomicBool::new(true) });
        let long = api.open_path(long_path)?;
        spawn_reader(api.open_path(long_path)?, shared.clone(), sink.clone());
        let short = match &info.short {
            Some(p) => match (api.open_path(p), api.open_path(p)) {
                (Ok(w), Ok(r)) => {
                    spawn_reader(r, shared.clone(), sink);
                    Some(w)
                }
                _ => None,
            },
            None => None,
        };
        Ok(Transport { long, short, shared, info: info.clone() })
    }

    pub fn is_alive(&self) -> bool {
        self.shared.alive.load(Ordering::SeqCst)
    }

    fn exchange(&self, dev: &HidDevice, key: [u8; 3], packet: &[u8], timeout: Duration) -> Result<[u8; 16]> {
        if !self.is_alive() {
            return Err(Error::Disconnected);
        }
        {
            let mut p = self.shared.pending.lock().map_err(|_| Error::Other("lock poisoned".into()))?;
            p.key = Some(key);
            p.reply = None;
        }
        if let Err(e) = dev.write(packet) {
            if let Ok(mut p) = self.shared.pending.lock() {
                p.key = None;
            }
            return Err(e.into());
        }
        let deadline = Instant::now() + timeout;
        let mut p = self.shared.pending.lock().map_err(|_| Error::Other("lock poisoned".into()))?;
        loop {
            if let Some(r) = p.reply.take() {
                return r;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                p.key = None;
                return Err(Error::Timeout);
            }
            p = self.shared.ready.wait_timeout(p, left).map_err(|_| Error::Other("lock poisoned".into()))?.0;
        }
    }

    /// A HID++ 2.0 feature call; returns the 16 payload bytes of the reply.
    pub fn request(&self, device: u8, feature_index: u8, function: u8, params: &[u8], timeout: Duration) -> Result<[u8; 16]> {
        let mut packet = [0u8; LONG_LEN];
        packet[0] = REPORT_LONG;
        packet[1] = device;
        packet[2] = feature_index;
        packet[3] = (function << 4) | SW_ID;
        let n = params.len().min(16);
        packet[4..4 + n].copy_from_slice(&params[..n]);
        self.exchange(&self.long, [device, feature_index, packet[3]], &packet, timeout)
    }

    /// HID++ 1.0 register access on a receiver (0x80 write, 0x81 read).
    pub fn register(&self, sub_id: u8, address: u8, params: [u8; 3]) -> Result<[u8; 3]> {
        let short = self.short.as_ref().ok_or_else(|| Error::Other("no short-report collection".into()))?;
        let packet = [REPORT_SHORT, DIRECT, sub_id, address, params[0], params[1], params[2]];
        let r = self.exchange(short, [DIRECT, sub_id, address], &packet, TIMEOUT)?;
        Ok([r[0], r[1], r[2]])
    }

    /// Asks a receiver to report device connections (and tells it software
    /// is managing the mouse, as G HUB does).
    pub fn enable_receiver_notifications(&self) -> Result<()> {
        let flags = self.register(0x81, 0x00, [0; 3])?;
        let wanted = 0x09;
        if flags[1] & wanted != wanted {
            self.register(0x80, 0x00, [flags[0], flags[1] | wanted, flags[2]])?;
        }
        Ok(())
    }
}

impl Drop for Transport {
    fn drop(&mut self) {
        self.shared.alive.store(false, Ordering::SeqCst);
    }
}

#[derive(Clone, Debug)]
pub struct Feature {
    pub id: u16,
    pub index: u8,
    pub flags: u8,
    pub version: u8,
}

pub struct Device {
    pub index: u8,
    pub protocol: (u8, u8),
    pub name: String,
    pub features: BTreeMap<u16, Feature>,
}

fn be16(hi: u8, lo: u8) -> u16 {
    u16::from_be_bytes([hi, lo])
}

/// Decodes a DPI list: plain values, or `0b111x_xxxx_xxxx_xxxx` meaning a
/// step from the previous value up to the next one.
pub fn parse_dpi_list(bytes: &[u8]) -> Vec<u16> {
    let mut out: Vec<u16> = Vec::new();
    let mut i = 0;
    while i + 1 < bytes.len() {
        let v = be16(bytes[i], bytes[i + 1]);
        if v == 0 {
            break;
        }
        if v >> 13 == 0b111 {
            let step = u32::from(v & 0x1FFF);
            if i + 3 >= bytes.len() {
                break;
            }
            let last = u32::from(be16(bytes[i + 2], bytes[i + 3]));
            if let (Some(&prev), true) = (out.last(), step > 0) {
                let mut d = u32::from(prev) + step;
                while d <= last {
                    out.push(d as u16);
                    d += step;
                }
            }
            i += 4;
        } else {
            out.push(v);
            i += 2;
        }
    }
    out
}

/// The supported value nearest to `dpi`.
pub fn snap(dpi: u16, supported: &[u16]) -> u16 {
    supported.iter().copied().min_by_key(|&s| (i32::from(s) - i32::from(dpi)).abs()).unwrap_or(dpi)
}

pub struct Battery {
    pub percent: Option<u8>,
    pub charging: bool,
}

impl Device {
    /// Pings `index` and, if a HID++ 2.0 device answers, reads its features.
    pub fn probe(t: &Transport, index: u8) -> Result<Device> {
        let ping = t.request(index, 0, 1, &[0, 0, 0x5A], PING_TIMEOUT)?;
        if ping[0] < 2 {
            return Err(Error::Other("not a HID++ 2.0 device".into()));
        }
        let mut d = Device { index, protocol: (ping[0], ping[1]), name: String::new(), features: BTreeMap::new() };
        d.features.insert(ROOT, Feature { id: ROOT, index: 0, flags: 0, version: 0 });
        let r = t.request(index, 0, 0, &FEATURE_SET.to_be_bytes(), TIMEOUT)?;
        let set = r[0];
        if set != 0 {
            let count = t.request(index, set, 0, &[], TIMEOUT)?[0];
            for i in 1..=count {
                let r = t.request(index, set, 1, &[i], TIMEOUT)?;
                let id = be16(r[0], r[1]);
                d.features.insert(id, Feature { id, index: i, flags: r[2], version: r[3] });
            }
        }
        if d.has(DEVICE_NAME) {
            if let Ok(n) = d.read_name(t) {
                d.name = n;
            }
        }
        if d.name.is_empty() {
            d.name = t.info.product.clone();
        }
        Ok(d)
    }

    pub fn has(&self, id: u16) -> bool {
        self.features.contains_key(&id)
    }

    pub fn index_of(&self, id: u16) -> Option<u8> {
        self.features.get(&id).map(|f| f.index)
    }

    pub fn call(&self, t: &Transport, id: u16, function: u8, params: &[u8]) -> Result<[u8; 16]> {
        let f = self.features.get(&id).ok_or(Error::Unsupported(id))?;
        t.request(self.index, f.index, function, params, TIMEOUT)
    }


    fn read_name(&self, t: &Transport) -> Result<String> {
        let len = usize::from(self.call(t, DEVICE_NAME, 0, &[])?[0]);
        let mut bytes = Vec::new();
        while bytes.len() < len {
            let chunk = self.call(t, DEVICE_NAME, 1, &[bytes.len() as u8])?;
            let take = (len - bytes.len()).min(16);
            bytes.extend_from_slice(&chunk[..take]);
        }
        Ok(String::from_utf8_lossy(&bytes).trim_end_matches('\0').trim().to_string())
    }

    // ---- DPI -------------------------------------------------------------

    pub fn dpi_list(&self, t: &Transport) -> Result<Vec<u16>> {
        if self.has(EXTENDED_DPI) {
            let mut bytes = Vec::new();
            for page in 0..32u8 {
                let r = self.call(t, EXTENDED_DPI, 2, &[0, 0, page])?;
                bytes.extend_from_slice(&r[3..]);
                if bytes.ends_with(&[0, 0]) {
                    break;
                }
            }
            return Ok(parse_dpi_list(&bytes));
        }
        let r = self.call(t, ADJUSTABLE_DPI, 1, &[0])?;
        Ok(parse_dpi_list(&r[1..]))
    }

    pub fn dpi(&self, t: &Transport) -> Result<u16> {
        if self.has(EXTENDED_DPI) {
            let p = self.call(t, EXTENDED_DPI, 5, &[0])?;
            return Ok(be16(p[1], p[2]));
        }
        let p = self.call(t, ADJUSTABLE_DPI, 2, &[0])?;
        Ok(be16(p[1], p[2]))
    }

    pub fn set_dpi(&self, t: &Transport, dpi: u16) -> Result<()> {
        let [h, l] = dpi.to_be_bytes();
        if self.has(EXTENDED_DPI) {
            let cur = self.call(t, EXTENDED_DPI, 5, &[0])?;
            self.call(t, EXTENDED_DPI, 6, &[0, h, l, h, l, cur[9]])?;
            return Ok(());
        }
        self.call(t, ADJUSTABLE_DPI, 3, &[0, h, l])?;
        Ok(())
    }

    // ---- Polling rate (stored as Hz) -------------------------------------

    const EXT_HZ: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];

    pub fn rates(&self, t: &Transport) -> Result<Vec<u16>> {
        if self.has(EXTENDED_REPORT_RATE) {
            let r = self.call(t, EXTENDED_REPORT_RATE, 1, &[])?;
            let mask = be16(r[0], r[1]);
            return Ok((0..7).filter(|i| mask >> i & 1 == 1).map(|i| Self::EXT_HZ[i]).collect());
        }
        let mask = self.call(t, REPORT_RATE, 0, &[])?[0];
        let mut v: Vec<u16> = (0..8u16).filter(|i| mask >> i & 1 == 1).map(|i| 1000 / (i + 1)).collect();
        v.sort_unstable();
        Ok(v)
    }

    pub fn rate(&self, t: &Transport) -> Result<u16> {
        if self.has(EXTENDED_REPORT_RATE) {
            let i = usize::from(self.call(t, EXTENDED_REPORT_RATE, 2, &[])?[0]);
            return Ok(Self::EXT_HZ.get(i).copied().unwrap_or(0));
        }
        let ms = self.call(t, REPORT_RATE, 1, &[])?[0].max(1);
        Ok(1000 / u16::from(ms))
    }

    pub fn set_rate(&self, t: &Transport, hz: u16) -> Result<()> {
        if self.has(EXTENDED_REPORT_RATE) {
            let i = Self::EXT_HZ.iter().position(|&h| h == hz).ok_or_else(|| Error::Other(format!("{hz} Hz not supported")))?;
            self.call(t, EXTENDED_REPORT_RATE, 3, &[i as u8])?;
            return Ok(());
        }
        let ms = (1000 / hz.max(1)).clamp(1, 8) as u8;
        self.call(t, REPORT_RATE, 2, &[ms])?;
        Ok(())
    }

    // ---- Onboard profiles: 1 = the mouse's own memory, 2 = host control --

    pub fn onboard_mode(&self, t: &Transport) -> Result<u8> {
        Ok(self.call(t, ONBOARD_PROFILES, 2, &[])?[0])
    }

    pub fn set_onboard_mode(&self, t: &Transport, mode: u8) -> Result<()> {
        self.call(t, ONBOARD_PROFILES, 1, &[mode])?;
        Ok(())
    }

    // ---- Mouse button spy (0x8110) -----------------------------------------
    // Reports every button as a bit in a 16-bit mask, whatever the button
    // sends to the PC. In host mode, the mapping chooses what each button
    // sends as a normal mouse button: 1..16, or 0 for nothing.

    pub fn spy_count(&self, t: &Transport) -> Result<u8> {
        Ok(self.call(t, BUTTON_SPY, 0, &[])?[0].min(16))
    }

    pub fn spy_start(&self, t: &Transport) -> Result<()> {
        self.call(t, BUTTON_SPY, 1, &[])?;
        Ok(())
    }

    pub fn spy_stop(&self, t: &Transport) -> Result<()> {
        self.call(t, BUTTON_SPY, 2, &[])?;
        Ok(())
    }

    pub fn spy_mapping(&self, t: &Transport, count: u8) -> Result<Vec<u8>> {
        let r = self.call(t, BUTTON_SPY, 3, &[])?;
        Ok(r[..usize::from(count)].iter().map(|&c| c.min(16)).collect())
    }

    pub fn set_spy_mapping(&self, t: &Transport, mapping: &[u8]) -> Result<()> {
        let mut p = [0u8; 16];
        let n = mapping.len().min(16);
        p[..n].copy_from_slice(&mapping[..n]);
        self.call(t, BUTTON_SPY, 4, &p)?;
        Ok(())
    }

    // ---- Battery ---------------------------------------------------------

    pub fn battery(&self, t: &Transport) -> Result<Option<Battery>> {
        if self.has(UNIFIED_BATTERY) {
            let caps = self.call(t, UNIFIED_BATTERY, 0, &[])?;
            let r = self.call(t, UNIFIED_BATTERY, 1, &[])?;
            let percent = if caps[1] & 0x02 != 0 {
                Some(r[0])
            } else {
                Some(match r[1] {
                    l if l & 0x08 != 0 => 100,
                    l if l & 0x04 != 0 => 60,
                    l if l & 0x02 != 0 => 20,
                    _ => 5,
                })
            };
            return Ok(Some(Battery { percent, charging: matches!(r[2], 1 | 2) }));
        }
        if self.has(BATTERY_STATUS) {
            let r = self.call(t, BATTERY_STATUS, 0, &[])?;
            return Ok(Some(Battery { percent: (r[0] > 0).then_some(r[0]), charging: matches!(r[2], 1 | 2 | 4) }));
        }
        if self.has(BATTERY_VOLTAGE) {
            let r = self.call(t, BATTERY_VOLTAGE, 0, &[])?;
            let mv = be16(r[0], r[1]);
            // Rough AA alkaline/lithium curve, good enough for a tray icon.
            let pct = ((i32::from(mv) - 3500) * 100 / (4100 - 3500)).clamp(0, 100) as u8;
            return Ok(Some(Battery { percent: Some(pct), charging: r[2] & 0x80 != 0 }));
        }
        Ok(None)
    }
}

/// Finds the first HID++ 2.0 mouse on any Logitech receiver or cable.
/// Returns the transport even when no mouse answered (it may be asleep),
/// so the caller can wait for it to connect.
pub fn connect(api: &HidApi, sink: Sink, log: &mut dyn FnMut(String)) -> Option<(Transport, Option<Device>)> {
    let list = interfaces(api);
    if list.is_empty() {
        return None;
    }
    let mut fallback: Option<Transport> = None;
    for info in &list {
        let t = match Transport::open(api, info, sink.clone()) {
            Ok(t) => t,
            Err(e) => {
                log(format!("could not open {} ({:04x}): {e}", info.product, info.product_id));
                continue;
            }
        };
        if t.short.is_some() {
            if let Err(e) = t.enable_receiver_notifications() {
                log(format!("{}: receiver notifications not enabled ({e})", info.product));
            }
        }
        if let Some(d) = find_mouse(&t) {
            log(format!("found {} on {} ({:04x}), device index {}", d.name, info.product, info.product_id, d.index));
            return Some((t, Some(d)));
        }
        if fallback.is_none() {
            fallback = Some(t);
        }
    }
    fallback.map(|t| {
        log(format!("{} found, but no mouse answered (asleep or off?)", t.info.product));
        (t, None)
    })
}

/// Tries the device indexes a mouse can sit at on this transport.
pub fn find_mouse(t: &Transport) -> Option<Device> {
    for index in [DIRECT, 1, 2, 3, 4, 5, 6] {
        if let Ok(d) = Device::probe(t, index) {
            if d.has(ADJUSTABLE_DPI) || d.has(EXTENDED_DPI) || d.has(BUTTON_SPY) {
                return Some(d);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpi_lists() {
        // 200..=12000 step 50, as a HERO sensor reports it.
        let bytes = [0x00, 0xC8, 0xE0, 0x32, 0x2E, 0xE0, 0, 0];
        let v = parse_dpi_list(&bytes);
        assert_eq!(v.first(), Some(&200));
        assert_eq!(v.last(), Some(&12000));
        assert_eq!(v.len(), 237);
        assert_eq!(parse_dpi_list(&[0x01, 0x90, 0x03, 0x20, 0, 0]), vec![400, 800]);
        assert_eq!(snap(1234, &v), 1250);
    }

    #[test]
    fn notifications() {
        assert!(is_notification(&[0x10, 0x01, 0x41, 0x04, 0x00, 0x74, 0x40]));
        assert!(is_notification(&[0x11, 0x01, 0x08, 0x00, 0x00, 0x20]));
        assert!(!is_notification(&[0x11, 0x01, 0x08, 0x1D, 0x00, 0x20]));
    }
}
