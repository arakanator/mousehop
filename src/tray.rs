//! The background agent's UI thread: a hidden window that owns the tray
//! icon, watches which app is in front, and relays everything to the
//! device thread.

use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, GetDC, ReleaseDC,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, DispatchMessageW, EVENT_SYSTEM_FOREGROUND, GetClassNameW, GetCursorPos, GetForegroundWindow,
    GetMessageW, HICON, HMENU, ICONINFO, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG, PostMessageW,
    PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_RIGHTBUTTON,
    TrackPopupMenu, TranslateMessage, WINEVENT_OUTOFCONTEXT, WM_APP, WM_COMMAND, WM_DESTROY, WM_DEVICECHANGE,
    WM_ENDSESSION, WM_LBUTTONUP, WM_NULL, WM_QUERYENDSESSION, WM_RBUTTONUP, WNDCLASSEXW, WS_POPUP,
};

use crate::agent::{self, Msg, Status};
use crate::config::Config;
use crate::platform::{self, wide};

const WM_TRAY: u32 = WM_APP + 1;
const WM_STATUS: u32 = WM_APP + 2;
const DBT_DEVNODES_CHANGED: usize = 0x0007;

const ID_AUTO: usize = 900;
const ID_PROFILE0: usize = 1000;
const ID_SETTINGS: usize = 2;
const ID_DIAG: usize = 3;
const ID_STARTUP: usize = 4;
const ID_PAUSE: usize = 5;
const ID_QUIT: usize = 6;
const ID_AUTOSWITCH: usize = 7;

struct App {
    tx: Sender<Msg>,
    status: Arc<Mutex<Status>>,
    cfg: Config,
    /// HICON, kept as an integer so the state can live in a static.
    icon: usize,
    icon_key: u8,
    taskbar_created: u32,
    config_changed: u32,
    warned_ghub: bool,
}

// The window procedure and the WinEvent callback are plain functions, so the
// state lives here. Both only run on the UI thread.
static APP: Mutex<Option<App>> = Mutex::new(None);
static HWND_MAIN: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());
static TX: OnceLock<Sender<Msg>> = OnceLock::new();

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.lock().ok()?.as_mut().map(f)
}

pub fn run(open_settings: bool) {
    let Some(_mutex) = platform::single_instance("Local\\MouseHop.Agent") else {
        // Already running: opening MouseHop again means "show me the settings".
        platform::spawn_self(&["--settings"]);
        return;
    };
    let cfg = match Config::load() {
        Ok(c) => c,
        Err(e) => {
            platform::error_box(&format!(
                "MouseHop couldn't read its settings, so it didn't start.\n\n{e}\n\nFix the file, or delete it to start over with the default profiles."
            ));
            return;
        }
    };
    let first_run = !Config::exists();
    if first_run {
        let _ = cfg.save();
    }

    let hwnd = create_window();
    if hwnd.is_null() {
        platform::error_box("MouseHop couldn't create its background window.");
        return;
    }
    HWND_MAIN.store(hwnd, Ordering::SeqCst);

    let status = Arc::new(Mutex::new(Status::default()));
    let notify: agent::Notify = Box::new(|| {
        let h = HWND_MAIN.load(Ordering::SeqCst);
        if !h.is_null() {
            unsafe { PostMessageW(h, WM_STATUS, 0, 0) };
        }
    });
    let tx = agent::start(cfg.clone(), status.clone(), notify);
    let _ = TX.set(tx.clone());

    let tc = wide("TaskbarCreated");
    let cc = wide(platform::CONFIG_CHANGED_MSG);
    let app = App {
        tx: tx.clone(),
        status,
        cfg,
        icon: 0,
        icon_key: 255,
        taskbar_created: unsafe { RegisterWindowMessageW(tc.as_ptr()) },
        config_changed: unsafe { RegisterWindowMessageW(cc.as_ptr()) },
        warned_ghub: false,
    };
    *APP.lock().unwrap() = Some(app);
    update_tray(hwnd, NIM_ADD);

    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            std::ptr::null_mut(),
            Some(on_win_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    report_foreground(unsafe { GetForegroundWindow() });

    if open_settings || first_run {
        platform::spawn_self(&["--settings"]);
    }
    if platform::ghub_running() {
        balloon(
            hwnd,
            "G HUB is running",
            "Quit G HUB (right-click its tray icon > Quit) so it doesn't fight MouseHop over your mouse.",
        );
        with_app(|a| a.warned_ghub = true);
    }

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    if !hook.is_null() {
        unsafe { UnhookWinEvent(hook) };
    }
    stop_device(&tx);
    remove_tray(hwnd);
}

/// Asks the device thread to give the mouse back, waiting briefly for it.
fn stop_device(tx: &Sender<Msg>) {
    let (done_tx, done_rx) = channel();
    if tx.send(Msg::Shutdown(done_tx)).is_ok() {
        let _ = done_rx.recv_timeout(Duration::from_secs(3));
    }
}

fn create_window() -> HWND {
    let class = wide(platform::AGENT_CLASS);
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wc);
        // A real (never shown) top-level window, not a message-only one:
        // only top-level windows hear about devices and taskbar restarts.
        CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        )
    }
}

unsafe extern "system" fn on_win_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND {
        report_foreground(hwnd);
    }
}

/// Windows that flash to the front while switching apps; they shouldn't
/// switch profiles (it would briefly change the DPI mid-alt-tab).
const IGNORED_CLASSES: &[&str] = &[
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "MultitaskingViewFrame",
    "XamlExplorerHostIslandWindow",
    "ForegroundStaging",
    "TaskSwitcherWnd",
    "#32768",
    "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "Windows.UI.Core.CoreWindow",
];

fn report_foreground(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    let class = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
    if IGNORED_CLASSES.contains(&class.as_str()) {
        return;
    }
    if let (Some(path), Some(tx)) = (platform::window_process_path(hwnd), TX.get()) {
        let _ = tx.send(Msg::Foreground(path));
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => {
            match lparam as u32 & 0xFFFF {
                WM_RBUTTONUP => show_menu(hwnd),
                WM_LBUTTONUP => {
                    platform::spawn_self(&["--settings"]);
                }
                _ => {}
            }
            0
        }
        WM_STATUS => {
            update_tray(hwnd, NIM_MODIFY);
            0
        }
        WM_COMMAND => {
            on_command(hwnd, wparam & 0xFFFF);
            0
        }
        WM_DEVICECHANGE => {
            if wparam == DBT_DEVNODES_CHANGED {
                with_app(|a| a.tx.send(Msg::Rescan));
            }
            1
        }
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION => {
            if wparam != 0 {
                // Windows is shutting down or signing out: hand the mouse
                // back now, there may be no later chance.
                if let Some(tx) = TX.get() {
                    stop_device(tx);
                }
            }
            0
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => {
            let (tc, cc) = with_app(|a| (a.taskbar_created, a.config_changed)).unwrap_or((0, 0));
            if msg != 0 && msg == tc {
                update_tray(hwnd, NIM_ADD);
                return 0;
            }
            if msg != 0 && msg == cc {
                reload_config(hwnd);
                return 0;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

fn reload_config(hwnd: HWND) {
    match Config::load() {
        Ok(cfg) => {
            with_app(|a| {
                a.cfg = cfg.clone();
                let _ = a.tx.send(Msg::Config(cfg));
            });
        }
        Err(e) => balloon(hwnd, "Settings not loaded", &e),
    }
}

fn on_command(hwnd: HWND, id: usize) {
    match id {
        ID_SETTINGS => {
            platform::spawn_self(&["--settings"]);
        }
        ID_DIAG => {
            with_app(|a| a.tx.send(Msg::Diagnostics));
        }
        ID_STARTUP => {
            let on = !platform::autostart_enabled();
            if !platform::set_autostart(on) {
                balloon(hwnd, "Couldn't change startup", "Windows didn't let MouseHop change its startup setting.");
            }
        }
        ID_PAUSE => {
            with_app(|a| {
                let paused = a.status.lock().map(|s| s.paused).unwrap_or(false);
                a.tx.send(Msg::Pause(!paused))
            });
        }
        ID_AUTOSWITCH => {
            let saved = with_app(|a| {
                a.cfg.general.auto_switch = !a.cfg.general.auto_switch;
                let _ = a.tx.send(Msg::Config(a.cfg.clone()));
                a.cfg.save()
            });
            if let Some(Err(e)) = saved {
                balloon(hwnd, "Setting not saved", &e);
            }
        }
        ID_QUIT => unsafe {
            DestroyWindow(hwnd);
        },
        ID_AUTO => {
            with_app(|a| a.tx.send(Msg::Force(None)));
        }
        id if id >= ID_PROFILE0 => {
            with_app(|a| a.tx.send(Msg::Force(Some(id - ID_PROFILE0))));
        }
        _ => {}
    }
}

fn append(menu: HMENU, flags: u32, id: usize, text: &str) {
    let t = wide(text);
    unsafe { AppendMenuW(menu, flags, id, t.as_ptr()) };
}

fn status_line(s: &Status) -> String {
    if let Some(p) = &s.problem {
        return format!("Problem: {p}");
    }
    match &s.device {
        None => "No Logitech mouse found".into(),
        Some(d) if s.paused => format!("{d}: paused"),
        Some(d) if s.asleep => format!("{d}: asleep or off"),
        Some(d) => {
            let mut line = d.clone();
            if let Some(dpi) = s.dpi {
                line.push_str(&format!(", {dpi} DPI"));
            }
            if let Some(b) = s.battery {
                line.push_str(&format!(", battery {b}%{}", if s.charging { " (charging)" } else { "" }));
            }
            line
        }
    }
}

fn show_menu(hwnd: HWND) {
    let Some((status, cfg)) = with_app(|a| (a.status.lock().map(|s| s.clone()).unwrap_or_default(), a.cfg.clone())) else {
        return;
    };
    unsafe {
        let menu = CreatePopupMenu();
        let profiles = CreatePopupMenu();
        append(menu, MF_STRING | MF_GRAYED, 0, &status_line(&status));
        let how = if status.forced.is_some() {
            "chosen by you"
        } else if cfg.general.auto_switch {
            "automatic"
        } else {
            "automatic switching off"
        };
        append(menu, MF_STRING | MF_GRAYED, 0, &format!("Profile: {} ({how})", status.profile));
        append(menu, MF_SEPARATOR, 0, "");

        append(profiles, MF_STRING | if status.forced.is_none() { MF_CHECKED } else { 0 }, ID_AUTO, "Automatic (follow the app in front)");
        append(profiles, MF_SEPARATOR, 0, "");
        for (i, p) in cfg.profiles.iter().enumerate() {
            let check = if status.forced == Some(i) { MF_CHECKED } else { 0 };
            append(profiles, MF_STRING | check, ID_PROFILE0 + i, &p.name.replace('&', "&&"));
        }
        append(menu, MF_POPUP, profiles as usize, "Use profile");
        append(menu, MF_STRING | if cfg.general.auto_switch { MF_CHECKED } else { 0 }, ID_AUTOSWITCH, "Switch profiles automatically");
        append(menu, MF_STRING, ID_SETTINGS, "Settings...");
        append(menu, MF_STRING, ID_DIAG, "Diagnostics report...");
        append(menu, MF_SEPARATOR, 0, "");
        append(menu, MF_STRING | if platform::autostart_enabled() { MF_CHECKED } else { 0 }, ID_STARTUP, "Start with Windows");
        append(menu, MF_STRING | if status.paused { MF_CHECKED } else { 0 }, ID_PAUSE, "Pause (mouse uses its own settings)");
        append(menu, MF_SEPARATOR, 0, "");
        append(menu, MF_STRING, ID_QUIT, "Quit MouseHop");

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        // Needed so the menu closes when clicking elsewhere.
        SetForegroundWindow(hwnd);
        TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, std::ptr::null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu); // also destroys the submenu
    }
}

fn copy_wide(dst: &mut [u16], s: &str) {
    let w: Vec<u16> = s.encode_utf16().take(dst.len() - 1).collect();
    dst[..w.len()].copy_from_slice(&w);
    dst[w.len()] = 0;
}

fn nid(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut n: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    n.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = hwnd;
    n.uID = 1;
    n
}

/// Dot colour: green = working, grey = no mouse / asleep, amber = paused or
/// a problem.
fn icon_key(s: &Status) -> u8 {
    if s.problem.is_some() || s.paused {
        2
    } else if s.device.is_some() && !s.asleep {
        1
    } else {
        0
    }
}

fn update_tray(hwnd: HWND, op: u32) {
    let Some((status, icon_bits, key_was)) = with_app(|a| (a.status.lock().map(|s| s.clone()).unwrap_or_default(), a.icon, a.icon_key)) else {
        return;
    };
    let mut icon = icon_bits as HICON;
    let key = icon_key(&status);
    if key != key_was || icon.is_null() {
        let dot = match key {
            1 => [0x3F, 0xB9, 0x6B],
            2 => [0xE8, 0xA3, 0x3A],
            _ => [0x8A, 0x93, 0x9E],
        };
        let new = make_icon(32, dot);
        if !new.is_null() {
            if !icon.is_null() {
                unsafe { DestroyIcon(icon) };
            }
            icon = new;
            with_app(|a| {
                a.icon = new as usize;
                a.icon_key = key;
            });
        }
    }
    let mut n = nid(hwnd);
    n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    n.uCallbackMessage = WM_TRAY;
    n.hIcon = icon;
    copy_wide(&mut n.szTip, &format!("MouseHop: {}\n{}", status.profile, status_line(&status)));
    unsafe { Shell_NotifyIconW(op, &n) };
}

fn remove_tray(hwnd: HWND) {
    let n = nid(hwnd);
    unsafe { Shell_NotifyIconW(NIM_DELETE, &n) };
}

fn balloon(hwnd: HWND, title: &str, text: &str) {
    let mut n = nid(hwnd);
    n.uFlags = NIF_INFO;
    n.dwInfoFlags = NIIF_WARNING;
    copy_wide(&mut n.szInfoTitle, title);
    copy_wide(&mut n.szInfo, text);
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &n) };
}

fn make_icon(size: u32, dot: [u8; 3]) -> HICON {
    let rgba = platform::icon_rgba(size, Some(dot));
    unsafe {
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            biHeight: -(size as i32), // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let dc = GetDC(std::ptr::null_mut());
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let color = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        ReleaseDC(std::ptr::null_mut(), dc);
        if color.is_null() || bits.is_null() {
            return std::ptr::null_mut();
        }
        // Windows wants premultiplied BGRA.
        let out = std::slice::from_raw_parts_mut(bits as *mut u8, rgba.len());
        for (o, i) in out.chunks_exact_mut(4).zip(rgba.chunks_exact(4)) {
            let a = u16::from(i[3]);
            o[0] = (u16::from(i[2]) * a / 255) as u8;
            o[1] = (u16::from(i[1]) * a / 255) as u8;
            o[2] = (u16::from(i[0]) * a / 255) as u8;
            o[3] = i[3];
        }
        let mask_bits = vec![0u8; ((size + 15) / 16 * 2 * size) as usize];
        let mask = CreateBitmap(size as i32, size as i32, 1, 1, mask_bits.as_ptr() as *const _);
        let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&info);
        DeleteObject(color);
        DeleteObject(mask);
        icon
    }
}
