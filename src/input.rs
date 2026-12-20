//! Keys and shortcuts a button can press, and sending them to Windows.

use std::fmt;
use std::str::FromStr;

/// (canonical name, Windows virtual-key code). Names follow egui's, so the
/// settings window can record a key and store its name directly.
const KEYS: &[(&str, u16)] = &[
    ("Space", 0x20),
    ("Enter", 0x0D),
    ("Tab", 0x09),
    ("Escape", 0x1B),
    ("Backspace", 0x08),
    ("Delete", 0x2E),
    ("Insert", 0x2D),
    ("Home", 0x24),
    ("End", 0x23),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("Up", 0x26),
    ("Down", 0x28),
    ("Left", 0x25),
    ("Right", 0x27),
    ("PrintScreen", 0x2C),
    ("Pause", 0x13),
    ("CapsLock", 0x14),
    ("NumLock", 0x90),
    ("ScrollLock", 0x91),
    ("Menu", 0x5D),
    ("Minus", 0xBD),
    ("Equals", 0xBB),
    ("Comma", 0xBC),
    ("Period", 0xBE),
    ("Slash", 0xBF),
    ("Backtick", 0xC0),
    ("OpenBracket", 0xDB),
    ("Backslash", 0xDC),
    ("CloseBracket", 0xDD),
    ("Quote", 0xDE),
    ("Semicolon", 0xBA),
    ("NumpadMultiply", 0x6A),
    ("NumpadAdd", 0x6B),
    ("NumpadSubtract", 0x6D),
    ("NumpadDecimal", 0x6E),
    ("NumpadDivide", 0x6F),
    // 0x100 marks a key that needs the extended scan code (Numpad Enter).
    ("NumpadEnter", 0x10D),
    ("LeftShift", 0xA0),
    ("RightShift", 0xA1),
    ("LeftCtrl", 0xA2),
    ("RightCtrl", 0xA3),
    ("LeftAlt", 0xA4),
    ("RightAlt", 0xA5),
    ("LeftWin", 0x5B),
    ("RightWin", 0x5C),
    ("Clear", 0x0C),
    ("Sleep", 0x5F),
    ("BrowserBack", 0xA6),
    ("BrowserForward", 0xA7),
    ("BrowserRefresh", 0xA8),
    ("BrowserStop", 0xA9),
    ("BrowserSearch", 0xAA),
    ("BrowserFavorites", 0xAB),
    ("BrowserHome", 0xAC),
    ("VolumeMute", 0xAD),
    ("VolumeDown", 0xAE),
    ("VolumeUp", 0xAF),
    ("MediaNext", 0xB0),
    ("MediaPrevious", 0xB1),
    ("MediaStop", 0xB2),
    ("MediaPlayPause", 0xB3),
    ("LaunchMail", 0xB4),
    ("LaunchMediaPlayer", 0xB5),
    ("LaunchThisPC", 0xB6),
    ("LaunchCalculator", 0xB7),
];

/// The key picker's groups, in display order.
pub const KEY_GROUPS: &[(&str, &[&str])] = &[
    ("Letters", &["A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z"]),
    ("Numbers", &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"]),
    ("Function", &["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12", "F13", "F14", "F15", "F16", "F17", "F18", "F19", "F20", "F21", "F22", "F23", "F24"]),
    ("Modifiers", &["LeftCtrl", "RightCtrl", "LeftShift", "RightShift", "LeftAlt", "RightAlt", "LeftWin", "RightWin", "Menu"]),
    ("Navigation", &["Up", "Down", "Left", "Right", "Home", "End", "PageUp", "PageDown", "Insert", "Delete"]),
    ("Editing", &["Space", "Enter", "Tab", "Escape", "Backspace", "CapsLock", "NumLock", "ScrollLock", "PrintScreen", "Pause", "Clear", "Sleep"]),
    ("Symbols", &["Backtick", "Minus", "Equals", "OpenBracket", "CloseBracket", "Backslash", "Semicolon", "Quote", "Comma", "Period", "Slash"]),
    ("Numpad", &["Numpad0", "Numpad1", "Numpad2", "Numpad3", "Numpad4", "Numpad5", "Numpad6", "Numpad7", "Numpad8", "Numpad9", "NumpadAdd", "NumpadSubtract", "NumpadMultiply", "NumpadDivide", "NumpadDecimal", "NumpadEnter"]),
    ("Media", &["MediaPlayPause", "MediaStop", "MediaPrevious", "MediaNext", "VolumeUp", "VolumeDown", "VolumeMute"]),
    ("Browser & apps", &["BrowserBack", "BrowserForward", "BrowserRefresh", "BrowserStop", "BrowserSearch", "BrowserFavorites", "BrowserHome", "LaunchMail", "LaunchMediaPlayer", "LaunchThisPC", "LaunchCalculator"]),
];

/// How a key is shown on its keycap in the settings window.
pub fn key_label(name: &str) -> String {
    let l = match name {
        "Backtick" => "`",
        "Minus" => "-",
        "Equals" => "=",
        "OpenBracket" => "[",
        "CloseBracket" => "]",
        "Backslash" => "\\",
        "Semicolon" => ";",
        "Quote" => "'",
        "Comma" => ",",
        "Period" => ".",
        "Slash" => "/",
        "Escape" => "Esc",
        "Backspace" => "Backspace",
        "PageUp" => "Page Up",
        "PageDown" => "Page Down",
        "PrintScreen" => "Print Screen",
        "CapsLock" => "Caps Lock",
        "NumLock" => "Num Lock",
        "ScrollLock" => "Scroll Lock",
        "Up" => "\u{2191}",
        "Down" => "\u{2193}",
        "Left" => "\u{2190}",
        "Right" => "\u{2192}",
        "LeftCtrl" => "Left Ctrl",
        "RightCtrl" => "Right Ctrl",
        "LeftShift" => "Left Shift",
        "RightShift" => "Right Shift",
        "LeftAlt" => "Left Alt",
        "RightAlt" => "Right Alt",
        "LeftWin" => "Left Win",
        "RightWin" => "Right Win",
        "Menu" => "Menu key",
        "NumpadAdd" => "Num +",
        "NumpadSubtract" => "Num -",
        "NumpadMultiply" => "Num *",
        "NumpadDivide" => "Num /",
        "NumpadDecimal" => "Num .",
        "NumpadEnter" => "Num Enter",
        "MediaPlayPause" => "Play/Pause",
        "MediaStop" => "Stop",
        "MediaPrevious" => "Previous track",
        "MediaNext" => "Next track",
        "VolumeUp" => "Volume up",
        "VolumeDown" => "Volume down",
        "VolumeMute" => "Mute",
        "BrowserBack" => "Browser back",
        "BrowserForward" => "Browser forward",
        "BrowserRefresh" => "Refresh",
        "BrowserStop" => "Browser stop",
        "BrowserSearch" => "Search",
        "BrowserFavorites" => "Favorites",
        "BrowserHome" => "Browser home",
        "LaunchMail" => "Mail",
        "LaunchMediaPlayer" => "Media player",
        "LaunchThisPC" => "This PC",
        "LaunchCalculator" => "Calculator",
        other => {
            if let Some(n) = other.strip_prefix("Numpad") {
                return format!("Num {n}");
            }
            other
        }
    };
    l.to_string()
}

/// Other spellings people (or egui) use for the same keys.
const ALIASES: &[(&str, &str)] = &[
    ("esc", "Escape"),
    ("return", "Enter"),
    ("del", "Delete"),
    ("ins", "Insert"),
    ("pgup", "PageUp"),
    ("pgdn", "PageDown"),
    ("arrowup", "Up"),
    ("arrowdown", "Down"),
    ("arrowleft", "Left"),
    ("arrowright", "Right"),
    ("prtsc", "PrintScreen"),
    ("printscr", "PrintScreen"),
    ("apps", "Menu"),
    ("-", "Minus"),
    ("=", "Equals"),
    (",", "Comma"),
    (".", "Period"),
    ("/", "Slash"),
    ("`", "Backtick"),
    ("[", "OpenBracket"),
    ("]", "CloseBracket"),
    ("\\", "Backslash"),
    ("'", "Quote"),
    (";", "Semicolon"),
];

/// Looks up a key name, returning its canonical name and virtual-key code.
pub fn lookup_key(name: &str) -> Option<(String, u16)> {
    let n = name.trim();
    if n.is_empty() {
        return None;
    }
    let lower = n.to_ascii_lowercase();
    let n = ALIASES.iter().find(|(a, _)| *a == lower).map(|(_, c)| *c).unwrap_or(n);
    let lower = n.to_ascii_lowercase();
    if let Some((c, vk)) = KEYS.iter().find(|(c, _)| c.to_ascii_lowercase() == lower) {
        return Some((c.to_string(), *vk));
    }
    let bytes = lower.as_bytes();
    if bytes.len() == 1 && bytes[0].is_ascii_alphanumeric() {
        let ch = bytes[0].to_ascii_uppercase();
        return Some(((ch as char).to_string(), u16::from(ch)));
    }
    if let Some(num) = lower.strip_prefix('f').and_then(|d| d.parse::<u16>().ok()) {
        if (1..=24).contains(&num) {
            return Some((format!("F{num}"), 0x70 + num - 1));
        }
    }
    if let Some(num) = lower.strip_prefix("numpad").and_then(|d| d.parse::<u16>().ok()) {
        if num <= 9 {
            return Some((format!("Numpad{num}"), 0x60 + num));
        }
    }
    None
}

/// A key with optional modifiers, e.g. Ctrl+Shift+T. A combo can also be
/// modifiers only ("Shift"), which holds them while the button is held.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyCombo {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
    /// Canonical key name and its virtual-key code.
    pub key: Option<(String, u16)>,
}

impl KeyCombo {
    pub fn is_empty(&self) -> bool {
        !self.ctrl && !self.shift && !self.alt && !self.win && self.key.is_none()
    }

    /// Virtual-key codes to press, in order (release in reverse).
    pub fn sequence(&self) -> Vec<u16> {
        let mut v = Vec::new();
        if self.ctrl {
            v.push(0xA2); // left Ctrl
        }
        if self.shift {
            v.push(0xA0); // left Shift
        }
        if self.alt {
            v.push(0xA4); // left Alt
        }
        if self.win {
            v.push(0x5B); // left Windows key
        }
        if let Some((_, vk)) = &self.key {
            v.push(*vk);
        }
        v
    }
}

impl fmt::Display for KeyCombo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts: Vec<&str> = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.win {
            parts.push("Win");
        }
        if let Some((name, _)) = &self.key {
            parts.push(name);
        }
        write!(f, "{}", parts.join("+"))
    }
}

impl FromStr for KeyCombo {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let mut c = KeyCombo::default();
        // "Ctrl++" means Ctrl and the plus key: split carefully.
        let s = s.trim();
        let mut parts: Vec<String> = s.split('+').map(|p| p.trim().to_string()).collect();
        if s.ends_with("++") || s == "+" {
            parts.retain(|p| !p.is_empty());
            parts.push("Equals".into());
        }
        for p in parts.iter().filter(|p| !p.is_empty()) {
            match p.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => c.ctrl = true,
                "shift" => c.shift = true,
                "alt" => c.alt = true,
                "win" | "windows" | "super" | "meta" => c.win = true,
                other => {
                    if c.key.is_some() {
                        return Err(format!("only one non-modifier key is allowed in {s:?}"));
                    }
                    c.key = Some(lookup_key(other).ok_or_else(|| format!("unknown key {p:?} in {s:?}"))?);
                }
            }
        }
        if c.is_empty() {
            return Err("no key given".into());
        }
        Ok(c)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKey {
    PlayPause,
    Next,
    Previous,
    Stop,
    VolumeUp,
    VolumeDown,
    Mute,
}

impl MediaKey {
    pub const ALL: [MediaKey; 7] = [
        MediaKey::PlayPause,
        MediaKey::Next,
        MediaKey::Previous,
        MediaKey::Stop,
        MediaKey::VolumeUp,
        MediaKey::VolumeDown,
        MediaKey::Mute,
    ];

    pub fn id(self) -> &'static str {
        match self {
            MediaKey::PlayPause => "play-pause",
            MediaKey::Next => "next",
            MediaKey::Previous => "previous",
            MediaKey::Stop => "stop",
            MediaKey::VolumeUp => "volume-up",
            MediaKey::VolumeDown => "volume-down",
            MediaKey::Mute => "mute",
        }
    }

    /// The same key in the keyboard key list.
    pub fn key_name(self) -> &'static str {
        match self {
            MediaKey::PlayPause => "MediaPlayPause",
            MediaKey::Next => "MediaNext",
            MediaKey::Previous => "MediaPrevious",
            MediaKey::Stop => "MediaStop",
            MediaKey::VolumeUp => "VolumeUp",
            MediaKey::VolumeDown => "VolumeDown",
            MediaKey::Mute => "VolumeMute",
        }
    }

    pub fn vk(self) -> u16 {
        match self {
            MediaKey::PlayPause => 0xB3,
            MediaKey::Next => 0xB0,
            MediaKey::Previous => 0xB1,
            MediaKey::Stop => 0xB2,
            MediaKey::VolumeUp => 0xAF,
            MediaKey::VolumeDown => 0xAE,
            MediaKey::Mute => 0xAD,
        }
    }
}

impl FromStr for MediaKey {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        MediaKey::ALL
            .into_iter()
            .find(|m| m.id().eq_ignore_ascii_case(s.trim()))
            .ok_or_else(|| format!("unknown media key {s:?}"))
    }
}

#[cfg(windows)]
mod send {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
        KEYEVENTF_SCANCODE, MAPVK_VK_TO_VSC_EX, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_WHEEL, MOUSEINPUT, MapVirtualKeyW, SendInput,
    };

    fn key_input(vk: u16, up: bool, by_vk: bool) -> INPUT {
        let force_ext = vk & 0x100 != 0;
        let vk = vk & 0xFF;
        let mut flags = if up { KEYEVENTF_KEYUP } else { 0 };
        let mut scan = 0u16;
        if !by_vk {
            let sc = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC_EX) };
            if sc != 0 {
                scan = (sc & 0xFF) as u16;
                flags |= KEYEVENTF_SCANCODE;
                if sc & 0xFF00 == 0xE000 || force_ext {
                    flags |= KEYEVENTF_EXTENDEDKEY;
                }
            }
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT { wVk: if flags & KEYEVENTF_SCANCODE != 0 { 0 } else { vk }, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 },
            },
        }
    }

    fn send(inputs: &[INPUT]) {
        if inputs.is_empty() {
            return;
        }
        unsafe {
            SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
        }
    }

    /// Presses (or releases) keys by scan code, which games accept.
    pub fn keys(vks: &[u16], up: bool) {
        // Pause, Sleep, and the media/browser/launch keys go by virtual
        // key: that's what Windows listens for, and Pause has no usable
        // scan code.
        let by_vk = |vk: u16| matches!(vk, 0x13 | 0x5F | 0xA6..=0xB7);
        let list: Vec<INPUT> = if up {
            vks.iter().rev().map(|&vk| key_input(vk, true, by_vk(vk))).collect()
        } else {
            vks.iter().map(|&vk| key_input(vk, false, by_vk(vk))).collect()
        };
        send(&list);
    }

    /// Media keys go by virtual key, which is what Windows listens for.
    pub fn media(vk: u16, up: bool) {
        send(&[key_input(vk, up, true)]);
    }

    pub fn wheel(clicks: i32) {
        wheel_event(clicks, MOUSEEVENTF_WHEEL);
    }

    /// Sideways scrolling: negative is left.
    pub fn hwheel(clicks: i32) {
        wheel_event(clicks, MOUSEEVENTF_HWHEEL);
    }

    fn wheel_event(clicks: i32, flag: u32) {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: (clicks * 120) as u32, dwFlags: flag, time: 0, dwExtraInfo: 0 } },
        };
        send(&[input]);
    }
}

#[cfg(not(windows))]
mod send {
    pub fn keys(_vks: &[u16], _up: bool) {}
    pub fn media(_vk: u16, _up: bool) {}
    pub fn wheel(_clicks: i32) {}
    pub fn hwheel(_clicks: i32) {}
}

pub use send::{hwheel as send_hwheel, keys as send_keys, media as send_media, wheel as send_wheel};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_combos() {
        let c: KeyCombo = "ctrl+shift+t".parse().unwrap();
        assert_eq!(c.to_string(), "Ctrl+Shift+T");
        assert_eq!(c.sequence(), vec![0xA2, 0xA0, 0x54]);
        assert_eq!("F13".parse::<KeyCombo>().unwrap().sequence(), vec![0x7C]);
        assert_eq!("Shift".parse::<KeyCombo>().unwrap().to_string(), "Shift");
        assert_eq!("Alt+ArrowUp".parse::<KeyCombo>().unwrap().to_string(), "Alt+Up");
        assert_eq!("Ctrl+=".parse::<KeyCombo>().unwrap().to_string(), "Ctrl+Equals");
        assert!("Ctrl+A+B".parse::<KeyCombo>().is_err());
        assert!("Hyper".parse::<KeyCombo>().is_err());
        assert_eq!("numpad5".parse::<KeyCombo>().unwrap().sequence(), vec![0x65]);
        assert_eq!("Ctrl+NumpadEnter".parse::<KeyCombo>().unwrap().sequence(), vec![0xA2, 0x10D]);
        assert_eq!("RightAlt".parse::<KeyCombo>().unwrap().to_string(), "RightAlt");
    }

    #[test]
    fn every_picker_key_resolves() {
        let mut n = 0;
        for (_, keys) in KEY_GROUPS {
            for k in *keys {
                let (name, _) = lookup_key(k).unwrap_or_else(|| panic!("{k} does not resolve"));
                assert_eq!(&name, k, "{k} is not canonical");
                assert!(!key_label(k).is_empty());
                n += 1;
            }
        }
        assert!(n > 120, "only {n} keys");
    }
}
