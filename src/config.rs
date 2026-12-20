//! Profiles and settings, stored as TOML in %APPDATA%\MouseHop\config.toml.
//!
//! A profile holds the DPI and polling rate, which apply to any mouse, and
//! button bindings per mouse model, because every model has different
//! buttons:
//!
//! ```toml
//! [profile.mice.g305]
//! dpi = "dpi-up"
//! [profile.mice.g502]
//! g9 = "key Ctrl+Shift+T"
//! ```

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::devices::{self, Layout};
use crate::input::{KeyCombo, MediaKey};

/// What a button does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// The button's normal function.
    Default,
    /// Does nothing.
    Disabled,
    /// A standard mouse button, 1 = left .. 5 = forward. Done by the mouse
    /// itself, so nothing is simulated.
    Mouse(u8),
    /// Kept so older settings files still load: steps through 400, 800,
    /// 1600 and 3200. No longer offered in the settings window.
    DpiCycle,
    /// Raise or lower the DPI by `DPI_STEP` until the profile changes.
    DpiUp,
    DpiDown,
    /// Use this DPI while the button is held ("sniper" button).
    DpiShift(u16),
    /// Press a key or shortcut (held for as long as the button is).
    Key(KeyCombo),
    /// Old form of a media key; turned into `Key` when settings load.
    Media(MediaKey),
    WheelUp,
    WheelDown,
    /// Horizontal scrolling (what wheel tilt does normally).
    WheelLeft,
    WheelRight,
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Action::Default => write!(f, "default"),
            Action::Disabled => write!(f, "disabled"),
            Action::Mouse(1) => write!(f, "left-click"),
            Action::Mouse(2) => write!(f, "right-click"),
            Action::Mouse(3) => write!(f, "middle-click"),
            Action::Mouse(4) => write!(f, "back"),
            Action::Mouse(5) => write!(f, "forward"),
            Action::Mouse(n) => write!(f, "mouse-button {n}"),
            Action::DpiCycle => write!(f, "dpi-cycle"),
            Action::DpiUp => write!(f, "dpi-up"),
            Action::DpiDown => write!(f, "dpi-down"),
            Action::DpiShift(d) => write!(f, "dpi-shift {d}"),
            Action::Key(k) => write!(f, "key {k}"),
            Action::Media(m) => write!(f, "media {}", m.id()),
            Action::WheelUp => write!(f, "wheel-up"),
            Action::WheelDown => write!(f, "wheel-down"),
            Action::WheelLeft => write!(f, "wheel-left"),
            Action::WheelRight => write!(f, "wheel-right"),
        }
    }
}

impl FromStr for Action {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let s = s.trim();
        let (head, rest) = match s.split_once(char::is_whitespace) {
            Some((h, r)) => (h, r.trim()),
            None => (s, ""),
        };
        let a = match head.to_ascii_lowercase().as_str() {
            "default" => Action::Default,
            "disabled" | "none" => Action::Disabled,
            "left-click" => Action::Mouse(1),
            "right-click" => Action::Mouse(2),
            "middle-click" => Action::Mouse(3),
            "back" => Action::Mouse(4),
            "forward" => Action::Mouse(5),
            "mouse-button" => {
                let n: u8 = rest.parse().map_err(|_| format!("bad mouse button number in {s:?}"))?;
                if !(1..=5).contains(&n) {
                    return Err(format!("mouse button must be 1 to 5 in {s:?}"));
                }
                Action::Mouse(n)
            }
            "dpi-cycle" => Action::DpiCycle,
            "dpi-up" => Action::DpiUp,
            "dpi-down" => Action::DpiDown,
            "dpi-shift" => Action::DpiShift(
                rest.parse().map_err(|_| format!("dpi-shift needs a DPI value, e.g. \"dpi-shift 400\" (got {s:?})"))?,
            ),
            "key" => Action::Key(rest.parse()?),
            "media" => Action::Media(rest.parse()?),
            "wheel-up" => Action::WheelUp,
            "wheel-down" => Action::WheelDown,
            "wheel-left" => Action::WheelLeft,
            "wheel-right" => Action::WheelRight,
            _ => return Err(format!("unknown action {s:?}")),
        };
        Ok(a)
    }
}

impl Serialize for Action {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Action {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

impl Default for Action {
    fn default() -> Self {
        Action::Default
    }
}

/// Button bindings for one mouse model: button key -> action. Buttons not
/// listed do their default.
pub type Bindings = BTreeMap<String, Action>;

/// The G305-only button table of older settings files; read only to migrate.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct OldButtons {
    pub left: Action,
    pub right: Action,
    pub middle: Action,
    pub back: Action,
    pub forward: Action,
    pub dpi: Action,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    /// Programs that use this profile: an exe name ("Game.exe"), a full
    /// path to an exe, or a folder (every program inside it).
    pub apps: Vec<String>,
    /// The profile's DPI.
    #[serde(default = "no_dpi")]
    pub dpi: u16,
    /// Polling rate in Hz (125, 250, 500 or 1000 on most mice).
    pub polling_rate: u16,
    /// Button bindings per mouse model key ("g305", "g502", ...).
    pub mice: BTreeMap<String, Bindings>,
    /// Older settings files; read only to migrate.
    #[serde(rename = "buttons", skip_serializing)]
    pub old_buttons: Option<OldButtons>,
    #[serde(rename = "dpi_levels", skip_serializing)]
    pub old_levels: Vec<u16>,
    #[serde(rename = "default_level", skip_serializing)]
    pub old_level: usize,
}

fn no_dpi() -> u16 {
    0
}

pub const DEFAULT_DPI: u16 = 800;
/// How far DPI up / DPI down move.
pub const DPI_STEP: u16 = 400;

impl Default for Profile {
    fn default() -> Self {
        Profile {
            name: "New profile".into(),
            apps: Vec::new(),
            dpi: DEFAULT_DPI,
            polling_rate: 1000,
            mice: BTreeMap::new(),
            old_buttons: None,
            old_level: 0,
            old_levels: Vec::new(),
        }
    }
}

impl Profile {
    /// What a button is set to (Default if unset).
    pub fn binding(&self, model: &str, button: &str) -> Action {
        self.mice.get(model).and_then(|m| m.get(button)).cloned().unwrap_or(Action::Default)
    }

    pub fn set_binding(&mut self, model: &str, button: &str, action: Action) {
        let m = self.mice.entry(model.to_string()).or_default();
        if action == Action::Default {
            m.remove(button);
        } else {
            m.insert(button.to_string(), action);
        }
        if m.is_empty() {
            self.mice.remove(model);
        }
    }

    /// The action a button performs, with Default resolved to its stock one.
    pub fn resolved(&self, layout: &Layout, button: &str) -> Action {
        match self.binding(&layout.key, button) {
            Action::Default => layout.button(button).map(|b| b.stock.action()).unwrap_or(Action::Disabled),
            a => a,
        }
    }

    /// True if some button on this mouse still acts as the left click.
    pub fn has_left_click(&self, layout: &Layout) -> bool {
        layout.buttons.iter().any(|b| self.resolved(layout, &b.key) == Action::Mouse(1))
    }

    /// Makes the profile safe to use: a DPI set, a left click on every
    /// mouse, old-style settings converted.
    pub fn sanitize(&mut self) {
        if self.dpi == 0 {
            // From an older file: keep the stage the profile started on.
            self.dpi = self.old_levels.get(self.old_level).or(self.old_levels.first()).copied().filter(|&d| d > 0).unwrap_or(DEFAULT_DPI);
        }
        self.old_levels.clear();
        self.old_level = 0;
        self.dpi = self.dpi.clamp(100, 25600);
        if let Some(old) = self.old_buttons.take() {
            // Older files only knew the G305.
            for (key, a) in [("left", old.left), ("right", old.right), ("middle", old.middle), ("back", old.back), ("forward", old.forward), ("dpi", old.dpi)] {
                if !self.mice.get("g305").is_some_and(|m| m.contains_key(key)) {
                    self.set_binding("g305", key, a);
                }
            }
        }
        for bindings in self.mice.values_mut() {
            for a in bindings.values_mut() {
                // Media keys are ordinary keyboard keys now.
                if let Action::Media(m) = a {
                    *a = Action::Key(KeyCombo { key: crate::input::lookup_key(m.key_name()), ..KeyCombo::default() });
                }
            }
            // A keyboard action with no key chosen does nothing.
            bindings.retain(|_, a| *a != Action::Default && !matches!(a, Action::Key(k) if k.is_empty()));
        }
        self.mice.retain(|_, b| !b.is_empty());
        // Every mouse keeps a left click.
        let models: Vec<String> = self.mice.keys().cloned().collect();
        for key in models {
            let layout = devices::by_key(&key).unwrap_or_else(|| devices::identify(&[], "", 5));
            let layout = Layout { key: key.clone(), ..layout };
            if !self.has_left_click(&layout) {
                self.set_binding(&key, "left", Action::Default);
            }
        }
        self.apps.retain(|a| !a.trim().is_empty());
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// Switch profiles automatically when the app in front changes.
    pub auto_switch: bool,
    /// Give the mouse back its own onboard settings when MouseHop quits.
    pub restore_onboard_on_exit: bool,
}

impl Default for General {
    fn default() -> Self {
        General { auto_switch: true, restore_onboard_on_exit: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    /// The first profile is the default: it is used for every app that no
    /// other profile lists.
    #[serde(rename = "profile")]
    pub profiles: Vec<Profile>,
}

impl Default for Config {
    fn default() -> Self {
        Config { general: General::default(), profiles: example_profiles() }
    }
}

fn example_profiles() -> Vec<Profile> {
    let bind = |pairs: &[(&str, &str, Action)]| {
        let mut p = Profile::default();
        for (m, b, a) in pairs {
            p.set_binding(m, b, a.clone());
        }
        p.mice
    };
    vec![
        Profile { name: "Default".into(), ..Profile::default() },
        Profile {
            name: "Fortnite".into(),
            apps: vec!["FortniteClient-Win64-Shipping.exe".into()],
            // The G305's DPI button becomes an extra button to bind in
            // Fortnite (it arrives as a middle click, sent by the mouse).
            mice: bind(&[("g305", "dpi", Action::Mouse(3))]),
            ..Profile::default()
        },
        Profile {
            name: "Valorant".into(),
            apps: vec!["VALORANT-Win64-Shipping.exe".into()],
            // No accidental DPI changes mid-round on a G502.
            mice: bind(&[("g502", "dpi-up", Action::Disabled), ("g502", "dpi-down", Action::Disabled)]),
            ..Profile::default()
        },
    ]
}

impl Config {
    pub fn dir() -> PathBuf {
        let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        base.join("MouseHop")
    }

    pub fn path() -> PathBuf {
        Self::dir().join("config.toml")
    }

    pub fn exists() -> bool {
        Self::path().is_file()
    }

    /// Loads the config. A missing file gives the defaults; a broken file is
    /// an error, so a typo never silently wipes someone's profiles.
    pub fn load() -> Result<Config, String> {
        let path = Self::path();
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Config::default()),
            Err(e) => return Err(format!("could not read {}: {e}", path.display())),
        };
        let mut cfg: Config = toml::from_str(&text).map_err(|e| format!("{} has an error: {e}", path.display()))?;
        cfg.sanitize();
        Ok(cfg)
    }

    pub fn save(&self) -> Result<(), String> {
        let dir = Self::dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
        let mut text = String::from(
            "# MouseHop settings. Edit with the Settings window, or by hand.\n\
             # The first profile is the default for every app not listed elsewhere.\n\
             # Button actions: default, disabled, left-click, right-click, middle-click,\n\
             # back, forward, dpi-up, dpi-down, \"dpi-shift 400\", \"key Ctrl+Shift+T\",\n\
             # wheel-up, wheel-down, wheel-left, wheel-right.\n\n",
        );
        text.push_str(&toml::to_string_pretty(self).map_err(|e| e.to_string())?);
        // Write to a temp file first so a crash never leaves half a config.
        let tmp = dir.join("config.toml.tmp");
        std::fs::write(&tmp, text).map_err(|e| format!("could not write {}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, Self::path()).map_err(|e| format!("could not save config: {e}"))?;
        Ok(())
    }

    pub fn sanitize(&mut self) {
        if self.profiles.is_empty() {
            self.profiles = example_profiles();
        }
        for p in &mut self.profiles {
            p.sanitize();
        }
    }

    /// The profile for a program, by its full exe path. The most specific
    /// match wins; no match gives the default (first) profile.
    pub fn profile_for(&self, exe_path: &str) -> usize {
        let path = normalize(exe_path);
        let name = path.rsplit('\\').next().unwrap_or(&path).to_string();
        let mut best: Option<(usize, usize)> = None; // (specificity, index)
        for (i, p) in self.profiles.iter().enumerate().skip(1) {
            for rule in &p.apps {
                let r = normalize(rule);
                if r.is_empty() {
                    continue;
                }
                let score = if r.contains('\\') {
                    if r.ends_with(".exe") {
                        (path == r).then_some(r.len() + 1000)
                    } else {
                        let folder = if r.ends_with('\\') { r.clone() } else { format!("{r}\\") };
                        path.starts_with(&folder).then_some(folder.len())
                    }
                } else {
                    let r = if r.ends_with(".exe") { r } else { format!("{r}.exe") };
                    (name == r).then_some(500)
                };
                if let Some(s) = score {
                    if best.is_none_or(|(b, _)| s > b) {
                        best = Some((s, i));
                    }
                }
            }
        }
        best.map(|(_, i)| i).unwrap_or(0)
    }
}

fn normalize(s: &str) -> String {
    s.trim().trim_matches('"').replace('/', "\\").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_round_trip() {
        for s in ["default", "disabled", "left-click", "back", "dpi-up", "dpi-shift 400", "key Ctrl+Shift+T", "wheel-down", "wheel-left"] {
            let a: Action = s.parse().unwrap();
            assert_eq!(a.to_string(), s);
        }
        assert!("dpi-shift".parse::<Action>().is_err());
        assert!("jump".parse::<Action>().is_err());
    }

    #[test]
    fn default_config_round_trips() {
        let c = Config::default();
        let text = toml::to_string_pretty(&c).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(c, back, "{text}");
        assert!(text.contains("[profile.mice.g305]"), "{text}");
    }

    #[test]
    fn matches_apps() {
        let mut c = Config::default();
        c.profiles[1].apps.push(r"D:\Games\Special".into());
        let fort = r"C:\Program Files\Epic Games\Fortnite\FortniteGame\Binaries\Win64\FortniteClient-Win64-Shipping.exe";
        assert_eq!(c.profile_for(fort), 1);
        assert_eq!(c.profile_for(r"C:\Riot Games\VALORANT\live\ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe"), 2);
        assert_eq!(c.profile_for(r"C:\Windows\notepad.exe"), 0);
        assert_eq!(c.profile_for(r"D:\Games\Special\x.exe"), 1);
        assert_eq!(c.profile_for(r"D:\Games\Specialist\x.exe"), 0);
    }

    #[test]
    fn migrates_old_files() {
        let old = r#"
[[profile]]
name = "Default"
dpi_levels = [400, 800, 1600, 3200]
default_level = 1
[profile.buttons]
middle = "media play-pause"
back = "key Ctrl+Shift+T"
[[profile]]
name = "Other"
dpi = 1600
[profile.buttons]
left = "disabled"
"#;
        let mut c: Config = toml::from_str(old).unwrap();
        c.sanitize();
        assert_eq!(c.profiles[0].dpi, 800);
        assert_eq!(c.profiles[0].binding("g305", "middle").to_string(), "key MediaPlayPause");
        assert_eq!(c.profiles[0].binding("g305", "back").to_string(), "key Ctrl+Shift+T");
        assert_eq!(c.profiles[1].dpi, 1600);
        // Left click can't be taken away.
        assert_eq!(c.profiles[1].binding("g305", "left"), Action::Default);
        let text = toml::to_string_pretty(&c).unwrap();
        assert!(!text.contains("dpi_levels") && !text.contains("[profile.buttons]"), "{text}");
        assert!(Config::default().profiles.iter().all(|p| p.dpi == 800));
    }

    #[test]
    fn left_click_moves() {
        let g305 = devices::by_key("g305").unwrap();
        let mut p = Profile::default();
        p.set_binding("g305", "left", Action::Disabled);
        p.set_binding("g305", "back", Action::Mouse(1));
        p.sanitize();
        assert!(p.has_left_click(&g305));
        assert_eq!(p.binding("g305", "left"), Action::Disabled);
        assert_eq!(p.resolved(&g305, "dpi"), Action::Disabled);
        let g502 = devices::by_key("g502").unwrap();
        assert_eq!(p.resolved(&g502, "dpi-up"), Action::DpiUp);
        assert_eq!(p.resolved(&g502, "tilt-left"), Action::WheelLeft);
    }
}
