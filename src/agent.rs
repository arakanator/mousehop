//! The device thread. It owns the mouse: puts it in host mode, applies the
//! active profile (DPI, polling rate, button mapping), turns button presses
//! reported by the button spy into actions, and puts everything back when
//! MouseHop quits.

use std::collections::VecDeque;
use std::io::Write;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hidapi::HidApi;

use crate::config::{Action, Config, DPI_STEP, Profile};
use crate::devices::{self, Layout};
use crate::hidpp::{self, Device, HidEvent, Transport};
use crate::input;
use crate::platform;

pub enum Msg {
    Hid(HidEvent),
    Config(Config),
    /// Full path of the program whose window is now in front.
    Foreground(String),
    /// Use this profile whatever app is in front (None = automatic).
    Force(Option<usize>),
    Pause(bool),
    /// Something was plugged in or out.
    Rescan,
    Diagnostics,
    Shutdown(Sender<()>),
}

/// What the tray shows.
#[derive(Clone, Debug, Default)]
pub struct Status {
    pub device: Option<String>,
    /// The receiver is there but the mouse doesn't answer.
    pub asleep: bool,
    pub battery: Option<u8>,
    pub charging: bool,
    pub profile: String,
    pub forced: Option<usize>,
    pub dpi: Option<u16>,
    pub paused: bool,
    pub problem: Option<String>,
}

/// What the settings window shows about the mouse (written to device.json).
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default)]
pub struct DeviceInfo {
    pub connected: bool,
    pub name: String,
    pub battery: Option<u8>,
    pub dpi_min: Option<u16>,
    pub dpi_max: Option<u16>,
    pub rates: Vec<u16>,
    pub profile: String,
    pub dpi: Option<u16>,
    pub problem: Option<String>,
    /// The connected mouse's model and buttons.
    #[serde(default)]
    pub model: Option<Layout>,
}

impl DeviceInfo {
    pub fn path() -> std::path::PathBuf {
        Config::dir().join("device.json")
    }

    pub fn load() -> Option<DeviceInfo> {
        serde_json::from_str(&std::fs::read_to_string(Self::path()).ok()?).ok()
    }
}

pub type Notify = Box<dyn Fn() + Send>;

pub fn start(cfg: Config, status: Arc<Mutex<Status>>, notify: Notify) -> Sender<Msg> {
    let (tx, rx) = channel();
    let tx2 = tx.clone();
    std::thread::Builder::new()
        .name("mousehop-device".into())
        .spawn(move || {
            let sink: hidpp::Sink = Arc::new(move |e| {
                let _ = tx2.send(Msg::Hid(e));
            });
            Agent::new(cfg, status, notify, sink).run(rx);
        })
        .expect("could not start the device thread");
    tx
}

/// What was last written to the mouse, so only changes are sent.
#[derive(Default)]
struct Applied {
    dpi: Option<u16>,
    rate: Option<u16>,
    mapping: Option<Vec<u8>>,
}

struct Agent {
    cfg: Config,
    status: Arc<Mutex<Status>>,
    notify: Notify,
    sink: hidpp::Sink,
    api: Option<HidApi>,
    t: Option<Transport>,
    dev: Option<Device>,
    /// Host mode is on and the button spy is running.
    ready: bool,
    paused: bool,
    dpi_supported: Vec<u16>,
    rates: Vec<u16>,
    spy_count: u8,
    applied: Applied,
    fg_path: String,
    fg_profile: usize,
    forced: Option<usize>,
    profile: usize,
    /// DPI in use: the profile's, until DPI up/down changes it.
    dpi_now: u16,
    pressed: u16,
    /// Keys held down by each button slot, released with the button.
    held: [Option<Vec<u16>>; 16],
    media_held: [Option<u16>; 16],
    shifting: bool,
    /// The connected mouse's model and buttons.
    layout: Option<Layout>,
    /// Wheel tilt held down: (slot, direction, next repeat).
    repeat: Option<(usize, i32, Instant)>,
    live_seq: u64,
    battery: Option<hidpp::Battery>,
    log: Log,
    next_scan: Instant,
    next_ping: Instant,
    reinit_at: Option<Instant>,
    next_health: Instant,
    next_battery: Instant,
    problem: Option<String>,
}

const SCAN_EVERY: Duration = Duration::from_secs(5);
const HEALTH_EVERY: Duration = Duration::from_secs(20);
const BATTERY_EVERY: Duration = Duration::from_secs(300);

impl Agent {
    fn new(cfg: Config, status: Arc<Mutex<Status>>, notify: Notify, sink: hidpp::Sink) -> Agent {
        let now = Instant::now();
        Agent {
            cfg,
            status,
            notify,
            sink,
            api: None,
            t: None,
            dev: None,
            ready: false,
            paused: false,
            dpi_supported: Vec::new(),
            rates: Vec::new(),
            spy_count: 0,
            applied: Applied::default(),
            fg_path: String::new(),
            fg_profile: 0,
            forced: None,
            profile: 0,
            dpi_now: 0,
            pressed: 0,
            held: Default::default(),
            media_held: [None; 16],
            shifting: false,
            layout: None,
            repeat: None,
            live_seq: 0,
            battery: None,
            log: Log::open(),
            next_scan: now,
            next_ping: now,
            reinit_at: None,
            next_health: now + HEALTH_EVERY,
            next_battery: now + BATTERY_EVERY,
            problem: None,
        }
    }

    fn run(mut self, rx: Receiver<Msg>) {
        self.log.line(format!("MouseHop {} started", env!("CARGO_PKG_VERSION")));
        self.dpi_now = self.cfg.profiles[0].dpi;
        self.publish();
        loop {
            let wait = if self.repeat.is_some() { 25 } else { 500 };
            match rx.recv_timeout(Duration::from_millis(wait)) {
                Ok(Msg::Shutdown(done)) => {
                    self.shutdown();
                    let _ = done.send(());
                    return;
                }
                Ok(m) => self.handle(m),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    self.shutdown();
                    return;
                }
            }
            self.tick();
        }
    }

    fn handle(&mut self, m: Msg) {
        match m {
            Msg::Hid(HidEvent::Report(r)) => self.on_report(&r),
            Msg::Hid(HidEvent::Lost) => {
                self.log.line("receiver unplugged".into());
                self.drop_device();
                self.next_scan = Instant::now() + Duration::from_secs(1);
                self.publish();
            }
            Msg::Config(cfg) => {
                self.cfg = cfg;
                self.log.line("settings reloaded".into());
                if self.forced.is_some_and(|f| f >= self.cfg.profiles.len()) {
                    self.forced = None;
                }
                self.fg_profile = self.cfg.profile_for(&self.fg_path);
                // Re-apply everything: levels or buttons may have changed.
                self.switch_profile(true);
            }
            Msg::Foreground(path) => {
                if path != self.fg_path {
                    self.fg_profile = self.cfg.profile_for(&path);
                    self.fg_path = path;
                    self.switch_profile(false);
                }
            }
            Msg::Force(f) => {
                self.forced = f.filter(|&i| i < self.cfg.profiles.len());
                self.switch_profile(false);
            }
            Msg::Pause(p) => {
                if p && !self.paused {
                    self.teardown(true);
                    self.paused = true;
                    self.log.line("paused: the mouse uses its own settings".into());
                } else if !p && self.paused {
                    self.paused = false;
                    self.log.line("resumed".into());
                    self.setup();
                }
                self.publish();
            }
            Msg::Rescan => {
                if self.t.is_none() {
                    // Give Windows a moment to finish installing the device.
                    self.next_scan = Instant::now() + Duration::from_millis(800);
                }
            }
            Msg::Diagnostics => self.diagnostics(),
            Msg::Shutdown(_) => {}
        }
    }

    fn tick(&mut self) {
        let now = Instant::now();
        if let Some((slot, dir, next)) = self.repeat {
            if now >= next {
                input::send_hwheel(dir);
                self.repeat = Some((slot, dir, now + Duration::from_millis(60)));
            }
        }
        if self.t.is_none() && now >= self.next_scan {
            self.next_scan = now + SCAN_EVERY;
            self.scan();
        } else if self.t.is_some() && self.dev.is_none() && now >= self.next_ping {
            self.next_ping = now + SCAN_EVERY;
            if let Some(d) = self.t.as_ref().and_then(hidpp::find_mouse) {
                self.log.line(format!("{} is awake", d.name));
                self.dev = Some(d);
                self.setup();
            }
        }
        if self.reinit_at.is_some_and(|at| now >= at) {
            self.reinit_at = None;
            if self.dev.is_some() {
                self.setup();
            } else {
                self.next_ping = now;
            }
        }
        if self.ready && now >= self.next_health {
            self.next_health = now + HEALTH_EVERY;
            self.health_check();
        }
        if self.ready && now >= self.next_battery {
            self.next_battery = now + BATTERY_EVERY;
            self.read_battery();
            self.publish();
        }
    }

    // ---- Finding the mouse -------------------------------------------------

    fn scan(&mut self) {
        let api = match &mut self.api {
            Some(api) => {
                if let Err(e) = api.refresh_devices() {
                    self.log.line(format!("could not list HID devices: {e}"));
                }
                api
            }
            None => match HidApi::new() {
                Ok(api) => self.api.insert(api),
                Err(e) => {
                    self.set_problem(Some(format!("could not open the HID system: {e}")));
                    return;
                }
            },
        };
        let mut lines = Vec::new();
        let found = hidpp::connect(api, self.sink.clone(), &mut |l| lines.push(l));
        for l in lines {
            self.log.line(l);
        }
        match found {
            Some((t, dev)) => {
                self.t = Some(t);
                self.dev = dev;
                if self.dev.is_some() {
                    self.setup();
                }
                self.publish();
            }
            None => self.publish(),
        }
    }

    fn drop_device(&mut self) {
        self.release_all();
        self.ready = false;
        self.dev = None;
        self.t = None;
        self.applied = Applied::default();
        self.pressed = 0;
    }

    // ---- Taking control and giving it back ---------------------------------

    /// Puts the mouse in host mode, starts the button spy and applies the
    /// active profile. Also used after the mouse wakes up, since it forgets
    /// host-mode settings when it sleeps or turns off.
    fn setup(&mut self) {
        if self.paused {
            return;
        }
        let (Some(t), Some(d)) = (&self.t, &self.dev) else { return };
        self.ready = false;
        self.applied = Applied::default();
        self.pressed = 0;
        let mut notes = Vec::new();
        let r: hidpp::Result<()> = (|| {
            if d.has(hidpp::ADJUSTABLE_DPI) || d.has(hidpp::EXTENDED_DPI) {
                self.dpi_supported = d.dpi_list(t)?;
            }
            if d.has(hidpp::REPORT_RATE) || d.has(hidpp::EXTENDED_REPORT_RATE) {
                self.rates = d.rates(t).unwrap_or_default();
            }
            if d.has(hidpp::ONBOARD_PROFILES) {
                d.set_onboard_mode(t, 2)?;
            } else {
                notes.push("this mouse has no onboard profiles feature; continuing without host mode".to_string());
            }
            if d.has(hidpp::BUTTON_SPY) {
                self.spy_count = d.spy_count(t)?;
                let pids = d.call(t, hidpp::FW_INFO, 0, &[]).map(|r| devices::pids_from_model_id(&r[7..13])).unwrap_or_default();
                self.layout = Some(devices::identify(&pids, &d.name, self.spy_count));
                d.spy_start(t)?;
            } else {
                self.spy_count = 0;
                notes.push("this mouse has no button spy feature; button remapping is off".to_string());
            }
            Ok(())
        })();
        for n in notes {
            self.log.line(n);
        }
        match r {
            Ok(()) => {
                self.ready = true;
                if let Some(l) = &self.layout {
                    self.log.line(format!("model: {} ({}, {} buttons{})", l.name, l.key, l.buttons.len(), if l.verified { "" } else { ", layout unconfirmed" }));
                }
                self.log.line(format!(
                    "{} ready: host mode on, {} buttons, DPI {}-{}, rates {:?}",
                    d.name,
                    self.spy_count,
                    self.dpi_supported.first().copied().unwrap_or(0),
                    self.dpi_supported.last().copied().unwrap_or(0),
                    self.rates
                ));
                self.next_health = Instant::now() + HEALTH_EVERY;
                self.read_battery();
                self.set_problem(None);
                self.apply();
            }
            Err(e) => {
                self.log.line(format!("could not take control of the mouse: {e}"));
                if matches!(e, hidpp::Error::Receiver(_) | hidpp::Error::Timeout) {
                    // Asleep or out of range: wait for it to come back.
                    self.dev = None;
                    self.next_ping = Instant::now() + SCAN_EVERY;
                } else {
                    self.set_problem(Some(format!("could not take control of the mouse: {e}")));
                }
            }
        }
        self.publish();
    }

    /// Gives the mouse back its own settings (onboard mode).
    fn teardown(&mut self, restore_onboard: bool) {
        self.release_all();
        let (Some(t), Some(d)) = (&self.t, &self.dev) else { return };
        if !self.ready {
            return;
        }
        if d.has(hidpp::BUTTON_SPY) {
            let _ = d.spy_stop(t);
        }
        if restore_onboard && d.has(hidpp::ONBOARD_PROFILES) {
            match d.set_onboard_mode(t, 1) {
                Ok(()) => self.log.line("mouse back on its onboard settings".into()),
                Err(e) => self.log.line(format!("could not restore onboard mode: {e}")),
            }
        } else if d.has(hidpp::BUTTON_SPY) {
            // Staying in host mode: make sure every button works normally.
            let std: Vec<u8> = (0..self.spy_count).map(|i| if i < 5 { i + 1 } else { 0 }).collect();
            let _ = d.set_spy_mapping(t, &std);
        }
        self.ready = false;
        self.applied = Applied::default();
    }

    fn shutdown(&mut self) {
        let restore = self.cfg.general.restore_onboard_on_exit;
        self.teardown(restore);
        self.log.line("MouseHop stopped".into());
        let mut info = self.device_info();
        info.connected = false;
        write_device_info(&info);
    }

    fn health_check(&mut self) {
        let (Some(t), Some(d)) = (&self.t, &self.dev) else { return };
        if !d.has(hidpp::ONBOARD_PROFILES) {
            return;
        }
        match d.onboard_mode(t) {
            Ok(2) => {}
            Ok(m) => {
                self.log.line(format!("mouse left host mode (mode {m}); setting it up again"));
                self.setup();
            }
            Err(hidpp::Error::Receiver(_)) | Err(hidpp::Error::Timeout) => {
                // Asleep; the wake-up notification brings it back.
            }
            Err(e) => self.log.line(format!("health check failed: {e}")),
        }
    }

    // ---- Notifications from the mouse and receiver -------------------------

    fn on_report(&mut self, r: &[u8]) {
        let my_index = self.dev.as_ref().map(|d| d.index);
        // Receiver: device connected (link established) or lost.
        if r[0] == 0x10 && r[2] == 0x41 && r.len() >= 5 {
            let link_up = r[4] & 0x40 == 0;
            if Some(r[1]) == my_index || my_index.is_none() {
                if link_up {
                    self.log.line(format!("mouse connected (index {})", r[1]));
                    self.reinit_at = Some(Instant::now() + Duration::from_millis(300));
                } else if self.ready {
                    self.log.line("mouse asleep or switched off".into());
                    self.release_all();
                    self.ready = false;
                    self.pressed = 0;
                    self.publish();
                }
            }
            return;
        }
        let Some(d) = &self.dev else {
            // A mouse we haven't found yet started talking: look for it.
            self.next_ping = Instant::now();
            return;
        };
        if r[0] != 0x11 || r[1] != d.index || r.len() < 6 {
            return;
        }
        let feature = r[2];
        let function = r[3] >> 4;
        if Some(feature) == d.index_of(hidpp::BUTTON_SPY) && function == 0 {
            if self.ready {
                self.on_buttons(u16::from_be_bytes([r[4], r[5]]));
            }
        } else if Some(feature) == d.index_of(hidpp::WIRELESS_STATUS) {
            self.log.line("mouse reconnected".into());
            self.reinit_at = Some(Instant::now() + Duration::from_millis(300));
        } else if Some(feature) == d.index_of(hidpp::BATTERY_STATUS) {
            self.battery = Some(hidpp::Battery { percent: (r[4] > 0).then_some(r[4]), charging: matches!(r[6], 1 | 2 | 4) });
            self.publish();
        } else if Some(feature) == d.index_of(hidpp::UNIFIED_BATTERY) {
            self.read_battery();
            self.publish();
        }
    }

    // ---- Profiles ----------------------------------------------------------

    fn wanted_profile(&self) -> usize {
        if let Some(f) = self.forced {
            return f;
        }
        if self.cfg.general.auto_switch { self.fg_profile } else { 0 }
    }

    fn switch_profile(&mut self, force: bool) {
        let want = self.wanted_profile().min(self.cfg.profiles.len() - 1);
        if want != self.profile || force {
            if want != self.profile {
                self.log.line(format!("profile: {}", self.cfg.profiles[want].name));
            }
            self.release_all();
            self.profile = want;
            self.dpi_now = self.cfg.profiles[want].dpi;
            self.apply();
        }
        self.publish();
    }

    fn active(&self) -> &Profile {
        &self.cfg.profiles[self.profile.min(self.cfg.profiles.len() - 1)]
    }

    /// The firmware button mapping for the active profile: what each slot
    /// sends as a normal mouse button (1..5), or 0 when MouseHop handles it.
    fn mapping(&self) -> Vec<u8> {
        let p = self.active();
        let mut m: Vec<u8> = (0..self.spy_count)
            .map(|slot| match self.layout.as_ref().and_then(|l| l.by_slot(slot).map(|b| (l, b))) {
                Some((l, b)) => match p.resolved(l, &b.key) {
                    Action::Mouse(n) => n,
                    _ => 0,
                },
                // A slot the layout doesn't know: standard buttons keep
                // their function, anything else is left silent.
                None if slot < 5 => slot + 1,
                None => 0,
            })
            .collect();
        if !m.is_empty() && !m.contains(&1) {
            m[0] = 1; // never leave the mouse without a left click
        }
        m
    }

    fn apply(&mut self) {
        if !self.ready {
            return;
        }
        let (Some(t), Some(d)) = (&self.t, &self.dev) else { return };
        let p = self.active().clone();
        let mut errors = Vec::new();

        let dpi = hidpp::snap(self.dpi_now, &self.dpi_supported);
        if self.applied.dpi != Some(dpi) && !self.dpi_supported.is_empty() {
            match d.set_dpi(t, dpi) {
                Ok(()) => self.applied.dpi = Some(dpi),
                Err(e) => errors.push(format!("DPI: {e}")),
            }
        }
        if !self.rates.is_empty() {
            let hz = *self.rates.iter().min_by_key(|&&r| (i32::from(r) - i32::from(p.polling_rate)).abs()).unwrap_or(&1000);
            if self.applied.rate != Some(hz) {
                match d.set_rate(t, hz) {
                    Ok(()) => self.applied.rate = Some(hz),
                    Err(e) => errors.push(format!("polling rate: {e}")),
                }
            }
        }
        if self.spy_count > 0 {
            let m = self.mapping();
            if self.applied.mapping.as_ref() != Some(&m) {
                match d.set_spy_mapping(t, &m) {
                    Ok(()) => self.applied.mapping = Some(m),
                    Err(e) => errors.push(format!("buttons: {e}")),
                }
            }
        }
        for e in &errors {
            self.log.line(format!("applying {}: {e}", p.name));
        }
        self.publish();
    }

    fn set_dpi_now(&mut self, dpi: u16) {
        let (Some(t), Some(d)) = (&self.t, &self.dev) else { return };
        let dpi = hidpp::snap(dpi, &self.dpi_supported);
        match d.set_dpi(t, dpi) {
            Ok(()) => self.applied.dpi = Some(dpi),
            Err(e) => self.log.line(format!("DPI change failed: {e}")),
        }
        self.publish();
    }

    // ---- Buttons -----------------------------------------------------------

    fn on_buttons(&mut self, mask: u16) {
        let changed = mask ^ self.pressed;
        self.pressed = mask;
        for slot in 0..16usize {
            if changed >> slot & 1 == 0 {
                continue;
            }
            let down = mask >> slot & 1 == 1;
            self.show_live(slot, down);
            let def = self.layout.as_ref().and_then(|l| l.by_slot(slot as u8).map(|b| (b.key.clone(), b.label.clone())));
            let Some((key, label)) = def else {
                self.log.quiet(format!("button slot {slot} {}", if down { "pressed" } else { "released" }));
                continue;
            };
            self.log.quiet(format!("button slot {slot} ({label}) {}", if down { "pressed" } else { "released" }));
            let action = match &self.layout {
                Some(l) => self.active().resolved(l, &key),
                None => Action::Default,
            };
            self.run_action(slot, &action, down);
        }
    }

    /// Lets an open settings window light up the button just pressed.
    fn show_live(&mut self, slot: usize, down: bool) {
        if !platform::settings_open() {
            return;
        }
        self.live_seq += 1;
        let _ = std::fs::write(Config::dir().join("live.txt"), format!("{} {} {}", self.live_seq, slot, u8::from(down)));
    }

    fn run_action(&mut self, slot: usize, action: &Action, down: bool) {
        let (lo, hi) = (self.dpi_supported.first().copied().unwrap_or(100), self.dpi_supported.last().copied().unwrap_or(25600));
        match action {
            // The mouse itself sends these.
            Action::Default | Action::Disabled | Action::Mouse(_) => {}
            Action::DpiCycle if down => {
                const PRESETS: [u16; 4] = [400, 800, 1600, 3200];
                self.dpi_now = PRESETS.iter().copied().find(|&p| p > self.dpi_now).unwrap_or(PRESETS[0]);
                self.set_dpi_now(self.dpi_now);
            }
            Action::DpiUp if down => {
                self.dpi_now = self.dpi_now.saturating_add(DPI_STEP).min(hi);
                self.set_dpi_now(self.dpi_now);
            }
            Action::DpiDown if down => {
                self.dpi_now = self.dpi_now.saturating_sub(DPI_STEP).max(lo);
                self.set_dpi_now(self.dpi_now);
            }
            Action::DpiShift(d) => {
                if down {
                    self.shifting = true;
                    self.set_dpi_now(*d);
                } else if self.shifting {
                    self.shifting = false;
                    self.set_dpi_now(self.dpi_now);
                }
            }
            Action::Key(combo) => {
                if down {
                    let seq = combo.sequence();
                    input::send_keys(&seq, false);
                    self.held[slot] = Some(seq);
                } else if let Some(seq) = self.held[slot].take() {
                    input::send_keys(&seq, true);
                }
            }
            Action::Media(m) => {
                if down {
                    input::send_media(m.vk(), false);
                    self.media_held[slot] = Some(m.vk());
                } else if let Some(vk) = self.media_held[slot].take() {
                    input::send_media(vk, true);
                }
            }
            Action::WheelLeft | Action::WheelRight => {
                let dir = if *action == Action::WheelLeft { -1 } else { 1 };
                if down {
                    // Scrolls once, then keeps going while held, like a real tilt.
                    input::send_hwheel(dir);
                    self.repeat = Some((slot, dir, Instant::now() + Duration::from_millis(300)));
                } else if self.repeat.is_some_and(|(s, _, _)| s == slot) {
                    self.repeat = None;
                }
            }
            Action::WheelUp if down => input::send_wheel(1),
            Action::WheelDown if down => input::send_wheel(-1),
            _ => {}
        }
    }

    /// Lets go of any keys a button is holding down.
    fn release_all(&mut self) {
        self.repeat = None;
        for slot in 0..16 {
            if let Some(seq) = self.held[slot].take() {
                input::send_keys(&seq, true);
            }
            if let Some(vk) = self.media_held[slot].take() {
                input::send_media(vk, true);
            }
        }
        if self.shifting {
            self.shifting = false;
            self.applied.dpi = None;
        }
    }

    // ---- Status ------------------------------------------------------------

    fn read_battery(&mut self) {
        if let (Some(t), Some(d)) = (&self.t, &self.dev) {
            if let Ok(b) = d.battery(t) {
                self.battery = b;
            }
        }
    }

    fn set_problem(&mut self, p: Option<String>) {
        self.problem = p;
    }

    fn device_info(&self) -> DeviceInfo {
        DeviceInfo {
            connected: self.ready,
            name: self.dev.as_ref().map(|d| d.name.clone()).unwrap_or_default(),
            battery: self.battery.as_ref().and_then(|b| b.percent),
            dpi_min: self.dpi_supported.first().copied(),
            dpi_max: self.dpi_supported.last().copied(),
            rates: self.rates.clone(),
            profile: self.active().name.clone(),
            dpi: self.applied.dpi,
            problem: self.problem.clone(),
            model: self.layout.clone(),
        }
    }

    fn publish(&mut self) {
        if let Ok(mut s) = self.status.lock() {
            s.device = self.dev.as_ref().map(|d| d.name.clone()).or_else(|| self.t.as_ref().map(|t| t.info.product.clone()));
            s.asleep = self.t.is_some() && (self.dev.is_none() || !self.ready) && !self.paused;
            s.battery = self.battery.as_ref().and_then(|b| b.percent);
            s.charging = self.battery.as_ref().is_some_and(|b| b.charging);
            s.profile = self.active().name.clone();
            s.forced = self.forced;
            s.dpi = self.applied.dpi;
            s.paused = self.paused;
            s.problem = self.problem.clone();
        }
        write_device_info(&self.device_info());
        (self.notify)();
    }

    // ---- Diagnostics -------------------------------------------------------

    fn diagnostics(&mut self) {
        let mut out = String::new();
        let mut w = |s: String| {
            out.push_str(&s);
            out.push('\n');
        };
        w(format!("MouseHop {} diagnostics, {}", env!("CARGO_PKG_VERSION"), platform::timestamp(true)));
        w(format!("Config: {}", Config::path().display()));
        w(format!("G HUB running: {}", if platform::ghub_running() { "YES (quit it; it fights MouseHop over the mouse)" } else { "no" }));
        w(String::new());
        w("== Logitech HID collections ==".into());
        if let Some(api) = &self.api {
            for l in hidpp::describe_all(api) {
                w(format!("  {l}"));
            }
        } else {
            w("  (HID system not opened)".into());
        }
        w(String::new());
        w("== Mouse ==".into());
        match (&self.t, &self.dev) {
            (Some(t), Some(d)) => {
                w(format!("  {} via {} ({:04x}), index {}, HID++ {}.{}", d.name, t.info.product, t.info.product_id, d.index, d.protocol.0, d.protocol.1));
                w(format!("  ready (host mode + spy): {}, paused: {}", self.ready, self.paused));
                w(format!("  model ids: {:?}", d.call(t, hidpp::FW_INFO, 0, &[]).map(|r| devices::pids_from_model_id(&r[7..13]).iter().map(|p| format!("{p:04X}")).collect::<Vec<_>>()).map_err(|e| e.to_string())));
                if let Some(l) = &self.layout {
                    w(format!("  layout: {} ({}), {}", l.name, l.key, if l.verified { "confirmed" } else { "unconfirmed" }));
                    for b in &l.buttons {
                        w(format!("    slot {:2}: {} [{}]", b.slot, b.label, b.key));
                    }
                }
                w("  features:".into());
                for f in d.features.values() {
                    w(format!("    [{:2}] {:04x} v{} flags {:02x} {}", f.index, f.id, f.version, f.flags, hidpp::feature_name(f.id)));
                }
                if d.has(hidpp::ADJUSTABLE_DPI) || d.has(hidpp::EXTENDED_DPI) {
                    w(format!("  DPI now: {:?}", d.dpi(t).map_err(|e| e.to_string())));
                    w(format!(
                        "  DPI supported: {} values, {}-{}",
                        self.dpi_supported.len(),
                        self.dpi_supported.first().copied().unwrap_or(0),
                        self.dpi_supported.last().copied().unwrap_or(0)
                    ));
                }
                if d.has(hidpp::REPORT_RATE) || d.has(hidpp::EXTENDED_REPORT_RATE) {
                    w(format!("  polling rate now: {:?} Hz, supported {:?}", d.rate(t).map_err(|e| e.to_string()), self.rates));
                }
                if d.has(hidpp::ONBOARD_PROFILES) {
                    w(format!("  onboard mode: {:?} (1 = onboard, 2 = host)", d.onboard_mode(t).map_err(|e| e.to_string())));
                }
                if d.has(hidpp::BUTTON_SPY) {
                    let n = d.spy_count(t).unwrap_or(0);
                    w(format!("  button spy: {n} buttons, mapping {:?}", d.spy_mapping(t, n).map_err(|e| e.to_string())));
                    w(format!("  mapping MouseHop wants: {:?}", self.mapping()));
                }
                w(format!("  battery: {:?}", self.battery.as_ref().map(|b| (b.percent, b.charging))));
            }
            (Some(t), None) => w(format!("  receiver {} ({:04x}) found, mouse not answering", t.info.product, t.info.product_id)),
            _ => w("  no Logitech receiver or mouse found".into()),
        }
        w(String::new());
        w(format!(
            "== Profile ==\n  active: {} ({} DPI now), forced: {:?}, auto switch: {}\n  app in front: {}",
            self.active().name,
            self.dpi_now,
            self.forced,
            self.cfg.general.auto_switch,
            self.fg_path
        ));
        w(String::new());
        w("== Recent log (button presses show which slot each button is) ==".into());
        for l in &self.log.recent {
            w(format!("  {l}"));
        }
        let path = Config::dir().join("diagnostics.txt");
        let _ = std::fs::create_dir_all(Config::dir());
        match std::fs::write(&path, out) {
            Ok(()) => platform::open_in_notepad(&path),
            Err(e) => self.log.line(format!("could not write {}: {e}", path.display())),
        }
    }
}

fn write_device_info(info: &DeviceInfo) {
    let _ = std::fs::create_dir_all(Config::dir());
    if let Ok(text) = serde_json::to_string_pretty(info) {
        let tmp = DeviceInfo::path().with_extension("tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, DeviceInfo::path());
        }
    }
}

/// A small log: the last lines in memory (for diagnostics) and the
/// important ones in %APPDATA%\MouseHop\mousehop.log.
struct Log {
    recent: VecDeque<String>,
    file: Option<std::fs::File>,
}

impl Log {
    fn open() -> Log {
        let _ = std::fs::create_dir_all(Config::dir());
        let path = Config::dir().join("mousehop.log");
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > 512 * 1024) {
            let _ = std::fs::rename(&path, path.with_extension("log.old"));
        }
        let file = std::fs::OpenOptions::new().create(true).append(true).open(path).ok();
        Log { recent: VecDeque::new(), file }
    }

    fn remember(&mut self, s: String) {
        if self.recent.len() >= 300 {
            self.recent.pop_front();
        }
        self.recent.push_back(s);
    }

    fn line(&mut self, s: String) {
        let s = format!("{} {s}", platform::timestamp(false));
        if let Some(f) = &mut self.file {
            let _ = writeln!(f, "{s}");
        }
        self.remember(s);
    }

    /// Memory only (button presses are too chatty for the file).
    fn quiet(&mut self, s: String) {
        let s = format!("{} {s}", platform::timestamp(false));
        self.remember(s);
    }
}
