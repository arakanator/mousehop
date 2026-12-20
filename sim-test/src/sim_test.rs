use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use hidapi::{SIM, push_event};
use crate::agent::{self, Msg, Status};
use crate::config::Config;
use crate::hidpp::HidEvent;

fn wait_for(what: &str, f: impl Fn(&hidapi::Sim) -> bool) {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(10) {
        if f(&SIM.lock().unwrap()) { return; }
        std::thread::sleep(Duration::from_millis(20));
    }
    let s = SIM.lock().unwrap();
    panic!("timed out waiting for: {what} (mode {}, spy {}, dpi {}, rate {}ms, mapping {:?})", s.onboard_mode, s.spy_on, s.dpi, s.rate_ms, &s.mapping[..6]);
}
fn spy(mask: u16) { let mut r = vec![0u8; 20]; r[0]=0x11; r[1]=1; r[2]=8; r[3]=0x00; r[4..6].copy_from_slice(&mask.to_be_bytes()); push_event(r, false); }
fn settle() { std::thread::sleep(Duration::from_millis(150)); }

#[test]
fn simulated_g305_end_to_end() {
    let dir = std::env::temp_dir().join("mh-sim");
    let _ = std::fs::remove_dir_all(&dir);
    unsafe { std::env::set_var("APPDATA", &dir); }
    let cfg = Config::default();
    let status = Arc::new(Mutex::new(Status::default()));
    let tx = agent::start(cfg.clone(), status.clone(), Box::new(|| {}));

    // Takes control: host mode, spy on, Default profile (800 DPI, 1000 Hz, stock buttons).
    wait_for("setup", |s| s.onboard_mode == 2 && s.spy_on && s.mapping[..6] == [1,2,3,4,5,0] && s.dpi == 800);
    assert_eq!(SIM.lock().unwrap().reg0[1] & 0x09, 0x09, "receiver notifications enabled");
    let st = status.lock().unwrap().clone();
    assert_eq!(st.device.as_deref(), Some("G305 Lightspeed Wireless Gaming Mouse"));
    assert_eq!(st.battery, Some(55));

    // DPI button by default does nothing; ordinary clicks change nothing either.
    let sets = SIM.lock().unwrap().dpi_sets.len();
    spy(1 << 5); spy(0); spy(1); spy(0); spy(1 << 3); spy(0); settle();
    assert_eq!(SIM.lock().unwrap().dpi_sets.len(), sets);

    // Fortnite in front: DPI button sends middle click via firmware.
    tx.send(Msg::Foreground(r"C:\Program Files\Epic Games\Fortnite\FortniteGame\Binaries\Win64\FortniteClient-Win64-Shipping.exe".into())).unwrap();
    wait_for("fortnite", |s| s.dpi == 800 && s.mapping[..6] == [1,2,3,4,5,3]);
    assert_eq!(status.lock().unwrap().profile, "Fortnite");

    // Valorant: DPI button muted.
    tx.send(Msg::Foreground(r"C:\Riot Games\VALORANT\live\ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe".into())).unwrap();
    wait_for("valorant", |s| s.mapping[..6] == [1,2,3,4,5,0]);
    assert_eq!(status.lock().unwrap().profile, "Valorant");

    // Back to the desktop, with an edited Default: 1600 DPI, DPI button = DPI up,
    // Back = sniper 400.
    tx.send(Msg::Foreground(r"C:\Windows\explorer.exe".into())).unwrap();
    let mut c2 = cfg.clone();
    c2.profiles[0].dpi = 1600;
    c2.profiles[0].set_binding("g305", "dpi", "dpi-up".parse().unwrap());
    c2.profiles[0].set_binding("g305", "back", "dpi-shift 400".parse().unwrap());
    tx.send(Msg::Config(c2.clone())).unwrap();
    wait_for("edited default", |s| s.dpi == 1600 && s.mapping[..6] == [1,2,3,0,5,0]);
    spy(1 << 5); spy(0); wait_for("dpi up", |s| s.dpi == 2000);
    spy(1 << 3); wait_for("sniper down", |s| s.dpi == 400);
    spy(0); wait_for("sniper up returns to the raised DPI", |s| s.dpi == 2000);

    // Mouse sleeps, forgets host mode, wakes up: set up again.
    { let mut s = SIM.lock().unwrap(); s.asleep = true; }
    push_event(vec![0x10, 1, 0x41, 0x04, 0x40, 0x74, 0x40], true); settle();
    assert!(status.lock().unwrap().asleep);
    { let mut s = SIM.lock().unwrap(); s.asleep = false; s.onboard_mode = 1; s.spy_on = false; s.mapping = [1,2,3,4,5,0,0,0,0,0,0,0,0,0,0,0]; s.dpi = 1600; }
    push_event(vec![0x10, 1, 0x41, 0x04, 0x00, 0x74, 0x40], true);
    wait_for("re-setup after wake", |s| s.onboard_mode == 2 && s.spy_on && s.mapping[..6] == [1,2,3,0,5,0]);

    // Pause gives the mouse back; resume takes it again.
    tx.send(Msg::Pause(true)).unwrap();
    wait_for("paused", |s| s.onboard_mode == 1 && !s.spy_on);
    tx.send(Msg::Pause(false)).unwrap();
    wait_for("resumed", |s| s.onboard_mode == 2 && s.spy_on);

    // Forced profile from the tray wins over the app in front.
    tx.send(Msg::Force(Some(2))).unwrap();
    wait_for("forced valorant", |s| s.dpi == 800);
    tx.send(Msg::Force(None)).unwrap();
    wait_for("automatic again, back to the profile's DPI", |s| s.dpi == 1600);

    // Device info for the settings window.
    let info: agent::DeviceInfo = serde_json::from_str(&std::fs::read_to_string(dir.join("MouseHop").join("device.json")).unwrap()).unwrap();
    assert!(info.connected);
    assert_eq!((info.dpi_min, info.dpi_max), (Some(200), Some(12000)));
    assert_eq!(info.rates, vec![125, 250, 500, 1000]);

    // Unplug and replug the receiver.
    SIM.lock().unwrap().unplugged = true;
    std::thread::sleep(Duration::from_millis(600));
    assert!(status.lock().unwrap().device.is_none());
    { let mut s = SIM.lock().unwrap(); s.unplugged = false; s.onboard_mode = 1; s.spy_on = false; }
    tx.send(Msg::Rescan).unwrap();
    wait_for("found again after replug", |s| s.onboard_mode == 2 && s.spy_on);

    // Device info names the model and its buttons.
    let info: agent::DeviceInfo = serde_json::from_str(&std::fs::read_to_string(dir.join("MouseHop").join("device.json")).unwrap()).unwrap();
    let m = info.model.unwrap();
    assert_eq!((m.key.as_str(), m.verified, m.buttons.len()), ("g305", true, 6));

    // Swap in a G502 LIGHTSPEED: 11 buttons, model id 407F/C08D.
    SIM.lock().unwrap().unplugged = true;
    std::thread::sleep(Duration::from_millis(600));
    {
        let mut s = SIM.lock().unwrap();
        s.unplugged = false; s.onboard_mode = 1; s.spy_on = false;
        s.name = b"G502 LIGHTSPEED Wireless Gaming Mouse"; s.model_id = [0x40, 0x7F, 0xC0, 0x8D, 0, 0]; s.buttons = 11;
        s.mapping = [1,2,3,4,5,0,0,0,0,0,0,0,0,0,0,0];
    }
    tx.send(Msg::Rescan).unwrap();
    // Stock G502: standard five from the mouse, the rest handled by MouseHop.
    wait_for("g502 setup", |s| s.onboard_mode == 2 && s.spy_on && s.mapping[..11] == [1,2,3,4,5,0,0,0,0,0,0] && s.dpi == 1600);
    let info: agent::DeviceInfo = serde_json::from_str(&std::fs::read_to_string(dir.join("MouseHop").join("device.json")).unwrap()).unwrap();
    assert_eq!(info.model.as_ref().map(|m| m.key.as_str()), Some("g502"));
    assert!(info.model.unwrap().verified);
    // G8 (slot 7) = DPI up, G7 (slot 6) = DPI down.
    spy(1 << 7); spy(0); wait_for("g502 dpi up", |s| s.dpi == 2000);
    spy(1 << 6); spy(0); spy(1 << 6); spy(0); wait_for("g502 dpi down twice", |s| s.dpi == 1200);
    // G6 (slot 5) = sniper 400 while held.
    spy(1 << 5); wait_for("g502 sniper", |s| s.dpi == 400);
    spy(0); wait_for("g502 sniper released", |s| s.dpi == 1200);
    // Wheel tilt (slots 9, 10) and G9 (slot 8) change no DPI.
    let sets = SIM.lock().unwrap().dpi_sets.len();
    spy(1 << 10); settle(); spy(0); spy(1 << 9); spy(0); spy(1 << 8); spy(0); settle();
    assert_eq!(SIM.lock().unwrap().dpi_sets.len(), sets);
    // G305 bindings don't leak onto the G502: its back button is still native.
    assert_eq!(SIM.lock().unwrap().mapping[3], 4);
    // A G502 binding: G9 sends middle click (done by the mouse).
    let mut c3 = c2.clone();
    c3.profiles[0].set_binding("g502", "g9", "middle-click".parse().unwrap());
    tx.send(Msg::Config(c3)).unwrap();
    wait_for("g502 g9 remapped", |s| s.mapping[8] == 3);

    // Quit: spy off, mouse back on its onboard settings.
    let (done, wait) = std::sync::mpsc::channel();
    tx.send(Msg::Shutdown(done)).unwrap();
    wait.recv_timeout(Duration::from_secs(5)).unwrap();
    let s = SIM.lock().unwrap();
    assert_eq!(s.onboard_mode, 1);
    assert!(!s.spy_on);
    drop(s);
    let _ = HidEvent::Lost; // keep the import meaningful
}
