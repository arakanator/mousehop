//! Small Windows helpers shared by the agent and the settings window.

use std::path::Path;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW, RegOpenKeyExW,
    RegQueryValueExW, RegSetValueExW,
};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::{
    CreateMutexW, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GWL_EXSTYLE, GetWindow, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowThreadProcessId,
    GW_OWNER, IsWindowVisible, MB_ICONERROR, MB_OK, MessageBoxW, PostMessageW, RegisterWindowMessageW, SetForegroundWindow,
    ShowWindow, SW_RESTORE, WS_EX_TOOLWINDOW,
};

pub const AGENT_CLASS: &str = "MouseHopAgent";
pub const SETTINGS_TITLE: &str = "MouseHop settings";
pub const CONFIG_CHANGED_MSG: &str = "MouseHop.ConfigChanged";

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// "HH:MM:SS", or "YYYY-MM-DD HH:MM:SS" with `date`.
pub fn timestamp(date: bool) -> String {
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    if date {
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
    } else {
        format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond)
    }
}

/// Names of every running process (lowercase).
pub fn process_names() -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut e) != 0 {
            loop {
                out.push(from_wide(&e.szExeFile).to_lowercase());
                if Process32NextW(snap, &mut e) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    out
}

fn process_name_by_pid(pid: u32) -> Option<String> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            return None;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = None;
        if Process32FirstW(snap, &mut e) != 0 {
            loop {
                if e.th32ProcessID == pid {
                    found = Some(from_wide(&e.szExeFile));
                    break;
                }
                if Process32NextW(snap, &mut e) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        found
    }
}

pub fn from_wide(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

pub fn ghub_running() -> bool {
    process_names().iter().any(|n| n == "lghub_agent.exe" || n == "lghub.exe" || n == "lghub_system_tray.exe")
}

/// Full path of a process's exe. Falls back to just the exe name for
/// processes Windows won't let us open (some protected games).
pub fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let h: HANDLE = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if !h.is_null() {
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len) != 0;
            CloseHandle(h);
            if ok {
                return Some(String::from_utf16_lossy(&buf[..len as usize]));
            }
        }
    }
    process_name_by_pid(pid)
}

pub fn window_process_path(hwnd: HWND) -> Option<String> {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 { None } else { process_path(pid) }
}

/// Programs that have a visible app window right now: (exe name, full path).
pub fn running_apps() -> Vec<(String, String)> {
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> i32 {
        unsafe {
            let list = &mut *(lparam as *mut Vec<(String, String)>);
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            if IsWindowVisible(hwnd) != 0
                && GetWindowTextLengthW(hwnd) > 0
                && GetWindow(hwnd, GW_OWNER).is_null()
                && ex & WS_EX_TOOLWINDOW == 0
            {
                if let Some(path) = window_process_path(hwnd) {
                    let name = path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string();
                    let skip = ["explorer.exe", "mousehop.exe", "applicationframehost.exe", "textinputhost.exe", "systemsettings.exe"];
                    if !skip.contains(&name.to_lowercase().as_str()) && !list.iter().any(|(_, p)| p.eq_ignore_ascii_case(&path)) {
                        list.push((name, path));
                    }
                }
            }
            1
        }
    }
    let mut list: Vec<(String, String)> = Vec::new();
    unsafe { EnumWindows(Some(each), &mut list as *mut _ as LPARAM) };
    list.sort_by_key(|(n, _)| n.to_lowercase());
    list
}

pub fn open_in_notepad(path: &Path) {
    let _ = std::process::Command::new("notepad.exe").arg(path).spawn();
}

pub fn error_box(text: &str) {
    let t = wide(text);
    let c = wide("MouseHop");
    unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), MB_OK | MB_ICONERROR) };
}

/// Holds a named mutex for the life of the process. Returns None if another
/// process already holds it.
pub fn single_instance(name: &str) -> Option<HANDLE> {
    let n = wide(name);
    unsafe {
        let h = CreateMutexW(std::ptr::null(), 0, n.as_ptr());
        if h.is_null() {
            return None;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(h);
            return None;
        }
        Some(h)
    }
}

pub fn agent_window() -> HWND {
    let c = wide(AGENT_CLASS);
    unsafe { FindWindowW(c.as_ptr(), std::ptr::null()) }
}

pub fn agent_running() -> bool {
    !agent_window().is_null()
}

/// Tells the running agent to reload config.toml. Starts it if it isn't
/// running. Returns false if it could not be reached or started.
pub fn notify_agent() -> bool {
    let hwnd = agent_window();
    if hwnd.is_null() {
        return spawn_self(&["--background"]);
    }
    let m = wide(CONFIG_CHANGED_MSG);
    unsafe {
        let msg = RegisterWindowMessageW(m.as_ptr());
        PostMessageW(hwnd, msg, 0, 0) != 0
    }
}

pub fn spawn_self(args: &[&str]) -> bool {
    match std::env::current_exe() {
        Ok(exe) => std::process::Command::new(exe).args(args).spawn().is_ok(),
        Err(_) => false,
    }
}

/// Is the settings window open? (Cheap: one window lookup.)
pub fn settings_open() -> bool {
    let t = wide(SETTINGS_TITLE);
    !unsafe { FindWindowW(std::ptr::null(), t.as_ptr()) }.is_null()
}

/// Brings an already open settings window to the front.
pub fn focus_settings_window() -> bool {
    let t = wide(SETTINGS_TITLE);
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), t.as_ptr());
        if hwnd.is_null() {
            return false;
        }
        ShowWindow(hwnd, SW_RESTORE);
        SetForegroundWindow(hwnd);
        true
    }
}

// ---- Start with Windows (HKCU Run key) -----------------------------------

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "MouseHop";

fn run_command() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(format!("\"{}\" --background", exe.display()))
}

fn open_run_key(access: u32) -> Option<HKEY> {
    let k = wide(RUN_KEY);
    let mut h: HKEY = std::ptr::null_mut();
    let r = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, k.as_ptr(), 0, access, &mut h) };
    (r == 0).then_some(h)
}

pub fn autostart_enabled() -> bool {
    let Some(h) = open_run_key(KEY_QUERY_VALUE) else { return false };
    let v = wide(RUN_VALUE);
    let mut buf = [0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    let r = unsafe { RegQueryValueExW(h, v.as_ptr(), std::ptr::null(), std::ptr::null_mut(), buf.as_mut_ptr() as *mut u8, &mut size) };
    unsafe { RegCloseKey(h) };
    if r != 0 {
        return false;
    }
    // Only counts if it points at this copy of MouseHop.
    let stored = from_wide(&buf);
    run_command().is_some_and(|c| c.eq_ignore_ascii_case(&stored))
}

pub fn set_autostart(on: bool) -> bool {
    let Some(h) = open_run_key(KEY_SET_VALUE) else { return false };
    let v = wide(RUN_VALUE);
    let ok = if on {
        match run_command() {
            Some(cmd) => {
                let data = wide(&cmd);
                unsafe { RegSetValueExW(h, v.as_ptr(), 0, REG_SZ, data.as_ptr() as *const u8, (data.len() * 2) as u32) == 0 }
            }
            None => false,
        }
    } else {
        let r = unsafe { RegDeleteValueW(h, v.as_ptr()) };
        r == 0 || r == 2 // 2 = it wasn't there
    };
    unsafe { RegCloseKey(h) };
    ok
}

// ---- The app icon, drawn in code ------------------------------------------

/// RGBA pixels of a mouse silhouette with a status dot, `size` x `size`.
/// `dot` is the dot colour (RGB), or None for no dot.
pub fn icon_rgba(size: u32, dot: Option<[u8; 3]>) -> Vec<u8> {
    let s = size as f32;
    let mut px = vec![0u8; (size * size * 4) as usize];
    // Body: a rounded rectangle, taller than wide.
    let (cx, cy) = (s * 0.42, s * 0.5);
    let (hw, hh, r) = (s * 0.27, s * 0.42, s * 0.25);
    let body = |x: f32, y: f32| -> f32 {
        let qx = (x - cx).abs() - (hw - r);
        let qy = (y - cy).abs() - (hh - r);
        let ox = qx.max(0.0);
        let oy = qy.max(0.0);
        (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
    };
    for y in 0..size {
        for x in 0..size {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = body(fx, fy);
            let mut a = (0.5 - d).clamp(0.0, 1.0);
            // Wheel slot and button split cut out of the body.
            let split = (fx - cx).abs() < s * 0.035 && fy < cy - hh * 0.15;
            let wheel = ((fx - cx).powi(2) / (s * 0.06).powi(2) + (fy - (cy - hh * 0.5)).powi(2) / (s * 0.1).powi(2)) < 1.0;
            if split && !wheel {
                a *= 0.15;
            }
            let i = ((y * size + x) * 4) as usize;
            let (cr, cg, cb) = (0xE8u8, 0xEDu8, 0xF2u8);
            px[i] = cr;
            px[i + 1] = cg;
            px[i + 2] = cb;
            px[i + 3] = (a * 255.0) as u8;
            if let Some([dr, dg, db]) = dot {
                let dd = ((fx - s * 0.76).powi(2) + (fy - s * 0.76).powi(2)).sqrt();
                let ring = (s * 0.2 + 0.5 - dd).clamp(0.0, 1.0);
                let inner = (s * 0.16 + 0.5 - dd).clamp(0.0, 1.0);
                if ring > 0.0 {
                    // Dark ring so the dot reads on light and dark taskbars.
                    let blend = |c: u8, k: u8| ((f32::from(c) * inner) + (f32::from(k) * (1.0 - inner))) as u8;
                    px[i] = blend(dr, 0x20);
                    px[i + 1] = blend(dg, 0x24);
                    px[i + 2] = blend(db, 0x2A);
                    px[i + 3] = px[i + 3].max((ring * 255.0) as u8);
                }
            }
        }
    }
    px
}
