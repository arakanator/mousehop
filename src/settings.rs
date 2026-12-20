//! The settings window, a separate process (`mousehop.exe --settings`) so
//! the background agent stays small. It edits config.toml and tells the
//! agent to reload it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontFamily, FontId, Layout as ELayout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, pos2, vec2,
};

use crate::agent::DeviceInfo;
use crate::config::{Action, Config, DEFAULT_DPI, Profile};
use crate::devices::{self, ButtonDef, Layout};
use crate::drawing;
use crate::input::{KEY_GROUPS, KeyCombo, MediaKey, key_label, lookup_key};
use crate::platform;

pub fn run() {
    let Some(_mutex) = platform::single_instance("Local\\MouseHop.Settings") else {
        platform::focus_settings_window();
        return;
    };
    let cfg = match Config::load() {
        Ok(c) => c,
        Err(e) => {
            platform::error_box(&format!("MouseHop couldn't read its settings.\n\n{e}"));
            return;
        }
    };
    let icon = egui::IconData { rgba: platform::icon_rgba(64, Some([0xF0, 0xB2, 0x3E])), width: 64, height: 64 };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(platform::SETTINGS_TITLE)
            .with_inner_size([1040.0, 760.0])
            .with_min_inner_size([900.0, 600.0])
            .with_icon(Arc::new(icon)),
        ..Default::default()
    };
    let result = eframe::run_native(platform::SETTINGS_TITLE, options, Box::new(|cc| Ok(Box::new(Settings::new(cc, cfg)))));
    if let Err(e) = result {
        platform::error_box(&format!(
            "The settings window couldn't open ({e}).\n\nMouseHop needs OpenGL 2 or newer. You can still edit the settings by hand in:\n{}",
            Config::path().display()
        ));
    }
}

// ---- Look ------------------------------------------------------------------------
// Blue-slate base, one marigold accent (the colour of the mouse's DPI light).

pub(crate) const BG: Color32 = Color32::from_rgb(0x18, 0x1D, 0x26);
const RAIL: Color32 = Color32::from_rgb(0x13, 0x17, 0x1F);
const SURFACE: Color32 = Color32::from_rgb(0x20, 0x27, 0x33);
const RAISED: Color32 = Color32::from_rgb(0x29, 0x32, 0x41);
const RAISED_HI: Color32 = Color32::from_rgb(0x33, 0x3E, 0x51);
pub(crate) const LINE: Color32 = Color32::from_rgb(0x30, 0x3A, 0x4B);
const INPUT: Color32 = Color32::from_rgb(0x11, 0x15, 0x1C);
const TEXT: Color32 = Color32::from_rgb(0xE8, 0xEC, 0xF2);
const MUTED: Color32 = Color32::from_rgb(0x8E, 0x98, 0xA9);
const FAINT: Color32 = Color32::from_rgb(0x5E, 0x68, 0x7A);
pub(crate) const ACCENT: Color32 = Color32::from_rgb(0xF0, 0xB2, 0x3E);
pub(crate) const ON_ACCENT: Color32 = Color32::from_rgb(0x22, 0x18, 0x06);
const OK: Color32 = Color32::from_rgb(0x4C, 0xC3, 0x8A);
const BAD: Color32 = Color32::from_rgb(0xE5, 0x60, 0x4D);

fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

fn setup_style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut regular = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut bold = regular.clone();
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    if let Ok(bytes) = std::fs::read(format!(r"{windir}\Fonts\segoeui.ttf")) {
        fonts.font_data.insert("segoe".into(), Arc::new(egui::FontData::from_owned(bytes)));
        regular.insert(0, "segoe".into());
        bold.insert(0, "segoe".into());
    }
    if let Ok(bytes) = std::fs::read(format!(r"{windir}\Fonts\seguisb.ttf")) {
        fonts.font_data.insert("segoe-semibold".into(), Arc::new(egui::FontData::from_owned(bytes)));
        bold.insert(0, "segoe-semibold".into());
    }
    fonts.families.insert(FontFamily::Proportional, regular);
    fonts.families.insert(FontFamily::Name("semibold".into()), bold);
    ctx.set_fonts(fonts);

    ctx.all_styles_mut(|style| {
        let mut v = egui::Visuals::dark();
        v.panel_fill = BG;
        v.window_fill = SURFACE;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(8);
        v.extreme_bg_color = INPUT;
        v.faint_bg_color = SURFACE;
        v.override_text_color = None;
        v.hyperlink_color = ACCENT;
        v.selection.bg_fill = ACCENT;
        v.selection.stroke = Stroke::new(1.5, ON_ACCENT);
        let r = CornerRadius::same(7);
        v.widgets.noninteractive.bg_fill = SURFACE;
        v.widgets.noninteractive.weak_bg_fill = SURFACE;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        v.widgets.noninteractive.corner_radius = r;
        for (w, fill, stroke) in [
            (&mut v.widgets.inactive, RAISED, Stroke::NONE),
            (&mut v.widgets.hovered, RAISED_HI, Stroke::new(1.0, ACCENT.gamma_multiply(0.45))),
            (&mut v.widgets.active, RAISED_HI, Stroke::new(1.0, ACCENT)),
            (&mut v.widgets.open, RAISED_HI, Stroke::new(1.0, LINE)),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = stroke;
            w.fg_stroke = Stroke::new(1.0, TEXT);
            w.corner_radius = r;
            w.expansion = 0.0;
        }
        style.visuals = v;
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.interact_size.y = 30.0;
        style.spacing.slider_width = 330.0;
        style.spacing.slider_rail_height = 6.0;
        style.spacing.combo_width = 230.0;
        style.spacing.menu_margin = Margin::same(8);
        style.text_styles.insert(egui::TextStyle::Heading, semibold(22.0));
        style.text_styles.insert(egui::TextStyle::Body, FontId::proportional(14.5));
        style.text_styles.insert(egui::TextStyle::Button, FontId::proportional(14.5));
        style.text_styles.insert(egui::TextStyle::Small, FontId::proportional(12.5));
    });
}

/// A filled marigold button for the one main action in view.
fn primary(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    let (fill, fg) = if enabled { (ACCENT, ON_ACCENT) } else { (RAISED, FAINT) };
    ui.add_enabled(enabled, egui::Button::new(RichText::new(text).font(semibold(14.5)).color(fg)).fill(fill).min_size(vec2(0.0, 34.0)))
}

/// A small drawn "x" button (fonts don't all have the symbol).
fn close_button(ui: &mut egui::Ui, hover: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
    let c = if resp.hovered() { TEXT } else { FAINT };
    if resp.hovered() {
        ui.painter().circle_filled(rect.center(), 10.0, RAISED_HI);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let d = 3.5;
    let m = rect.center();
    ui.painter().line_segment([m + vec2(-d, -d), m + vec2(d, d)], Stroke::new(1.6, c));
    ui.painter().line_segment([m + vec2(-d, d), m + vec2(d, -d)], Stroke::new(1.6, c));
    resp.on_hover_text(hover)
}

/// A quiet, borderless text button.
fn ghost(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(text).color(MUTED)).frame(false))
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(26.0);
    ui.label(RichText::new(title).font(semibold(16.5)).color(TEXT));
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0, LINE);
    ui.add_space(8.0);
}

/// A key a mouse button is bound to: an accent-tinted chip, so it reads as
/// a setting rather than a control.
fn bound_key(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let font = semibold(13.5);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font.clone(), ACCENT);
    let size = vec2((galley.size().x + 18.0).max(32.0), 28.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if resp.hovered() { ACCENT.gamma_multiply(0.24) } else { ACCENT.gamma_multiply(0.14) };
    ui.painter().rect_filled(rect, 6, fill);
    ui.painter().rect_stroke(rect, 6, Stroke::new(1.0, ACCENT.gamma_multiply(0.7)), StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, font, ACCENT);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Number fields drawn in the accent style, like bound keys.
fn value_field<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        for v in [&mut w.inactive, &mut w.hovered, &mut w.active] {
            v.weak_bg_fill = ACCENT.gamma_multiply(0.14);
            v.bg_fill = ACCENT.gamma_multiply(0.14);
            v.fg_stroke = Stroke::new(1.0, ACCENT);
        }
        w.inactive.bg_stroke = Stroke::new(1.0, ACCENT.gamma_multiply(0.7));
        w.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
        add(ui)
    })
    .inner
}

/// Draws a keyboard key. Returns the click response.
fn keycap(ui: &mut egui::Ui, text: &str, selected: bool) -> egui::Response {
    let font = FontId::proportional(13.5);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font.clone(), TEXT);
    let size = vec2((galley.size().x + 20.0).max(36.0), 32.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered();
    let (face, edge, fg) = if selected {
        (ACCENT, Color32::from_rgb(0xB9, 0x84, 0x22), ON_ACCENT)
    } else if hovered {
        (RAISED_HI, Color32::from_rgb(0x1E, 0x25, 0x31), TEXT)
    } else {
        (RAISED, Color32::from_rgb(0x1A, 0x20, 0x2A), TEXT)
    };
    // A darker lip under the key face, like a real keycap.
    ui.painter().rect_filled(rect, 6, edge);
    let face_rect = Rect::from_min_max(rect.min, pos2(rect.max.x, rect.max.y - 3.0));
    ui.painter().rect_filled(face_rect, 6, face);
    ui.painter().text(face_rect.center(), Align2::CENTER_CENTER, text, font, fg);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

// ---- Button actions ----------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Default,
    Disabled,
    Left,
    Right,
    Middle,
    Back,
    Forward,
    DpiCycle,
    DpiUp,
    DpiDown,
    DpiShift,
    Key,
    Media,
    WheelUp,
    WheelDown,
    WheelLeft,
    WheelRight,
}

const KIND_GROUPS: &[(&str, &[Kind])] = &[
    ("", &[Kind::Default, Kind::Disabled]),
    ("Mouse", &[Kind::Left, Kind::Right, Kind::Middle, Kind::Back, Kind::Forward]),
    ("DPI", &[Kind::DpiUp, Kind::DpiDown, Kind::DpiShift]),
    ("Scroll", &[Kind::WheelUp, Kind::WheelDown, Kind::WheelLeft, Kind::WheelRight]),
];

fn kind_of(a: &Action) -> Kind {
    match a {
        Action::Default => Kind::Default,
        Action::Disabled => Kind::Disabled,
        Action::Mouse(1) => Kind::Left,
        Action::Mouse(2) => Kind::Right,
        Action::Mouse(3) => Kind::Middle,
        Action::Mouse(4) => Kind::Back,
        Action::Mouse(_) => Kind::Forward,
        Action::DpiCycle => Kind::DpiCycle,
        Action::DpiUp => Kind::DpiUp,
        Action::DpiDown => Kind::DpiDown,
        Action::DpiShift(_) => Kind::DpiShift,
        Action::Key(_) => Kind::Key,
        Action::Media(_) => Kind::Media,
        Action::WheelUp => Kind::WheelUp,
        Action::WheelDown => Kind::WheelDown,
        Action::WheelLeft => Kind::WheelLeft,
        Action::WheelRight => Kind::WheelRight,
    }
}

fn kind_label(k: Kind) -> &'static str {
    match k {
        Kind::Default => "Default",
        Kind::Disabled => "Do nothing",
        Kind::Left => "Left click",
        Kind::Right => "Right click",
        Kind::Middle => "Middle click",
        Kind::Back => "Back",
        Kind::Forward => "Forward",
        Kind::DpiCycle => "Cycle DPI (400 to 3200)",
        Kind::DpiUp => "DPI up (+400)",
        Kind::DpiDown => "DPI down (-400)",
        Kind::DpiShift => "Sniper DPI while held",
        Kind::Key => "Key binding",
        Kind::Media => "Media key",
        Kind::WheelUp => "Scroll up",
        Kind::WheelDown => "Scroll down",
        Kind::WheelLeft => "Scroll left",
        Kind::WheelRight => "Scroll right",
    }
}

fn shown_label(k: Kind, b: &ButtonDef) -> String {
    if k == Kind::Default {
        let stock = b.stock.action();
        let what = match stock {
            Action::DpiShift(d) => format!("Sniper {d} DPI"),
            Action::Disabled => "Do nothing".into(),
            a => kind_label(kind_of(&a)).to_string(),
        };
        format!("Default: {what}")
    } else {
        kind_label(k).to_string()
    }
}

fn action_for(k: Kind) -> Action {
    match k {
        Kind::Default => Action::Default,
        Kind::Disabled => Action::Disabled,
        Kind::Left => Action::Mouse(1),
        Kind::Right => Action::Mouse(2),
        Kind::Middle => Action::Mouse(3),
        Kind::Back => Action::Mouse(4),
        Kind::Forward => Action::Mouse(5),
        Kind::DpiCycle => Action::DpiCycle,
        Kind::DpiUp => Action::DpiUp,
        Kind::DpiDown => Action::DpiDown,
        Kind::DpiShift => Action::DpiShift(400),
        Kind::Key => Action::Key(KeyCombo::default()),
        Kind::Media => Action::Media(MediaKey::PlayPause),
        Kind::WheelUp => Action::WheelUp,
        Kind::WheelDown => Action::WheelDown,
        Kind::WheelLeft => Action::WheelLeft,
        Kind::WheelRight => Action::WheelRight,
    }
}

/// The key picker, open for one button.
struct Picker {
    /// Mouse model and button the key is for.
    model: String,
    button: String,
    label: String,
    combo: KeyCombo,
    /// What the button did before, restored on Cancel.
    previous: Action,
    search: String,
    group: usize,
    recording: bool,
}

struct Settings {
    cfg: Config,
    saved: Config,
    selected: usize,
    device: Option<DeviceInfo>,
    agent_running: bool,
    ghub_running: bool,
    last_poll: Instant,
    last_slow_poll: Instant,
    running_apps: Vec<(String, String)>,
    apps_fetched: Option<Instant>,
    new_app: String,
    picker: Option<Picker>,
    /// Button highlighted on the mouse drawing (hovered row or region).
    hot_button: Option<String>,
    /// The mouse whose buttons are being edited.
    model: String,
    /// Mice seen before that aren't in the built-in table.
    seen: Vec<Layout>,
    /// Last button press reported by the agent: (sequence, slot, when).
    live: Option<(u64, u8, Instant)>,
    live_checked: Instant,
    /// Ignore whatever press was on file when the window opened.
    live_seen_once: bool,
    message: Option<(String, Color32, Instant)>,
    autostart: bool,
    confirm_close: bool,
    allow_close: bool,
}

impl Settings {
    fn new(cc: &eframe::CreationContext<'_>, cfg: Config) -> Settings {
        setup_style(&cc.egui_ctx);
        let now = Instant::now();
        Settings {
            saved: cfg.clone(),
            cfg,
            selected: 0,
            device: DeviceInfo::load(),
            agent_running: platform::agent_running(),
            ghub_running: platform::ghub_running(),
            last_poll: now,
            last_slow_poll: now,
            running_apps: Vec::new(),
            apps_fetched: None,
            new_app: String::new(),
            picker: None,
            hot_button: None,
            model: String::new(),
            seen: load_seen(),
            live: None,
            live_checked: now,
            live_seen_once: false,
            message: None,
            autostart: platform::autostart_enabled(),
            confirm_close: false,
            allow_close: false,
        }
    }

    fn connected_model(&self) -> Option<Layout> {
        self.device.as_ref().filter(|d| d.connected).and_then(|d| d.model.clone())
    }

    /// The layout for a model key: the connected mouse's, the built-in
    /// table's, or one seen before.
    fn layout_for(&self, key: &str) -> Option<Layout> {
        if let Some(m) = self.connected_model().filter(|m| m.key == key) {
            return Some(m);
        }
        devices::by_key(key).or_else(|| self.seen.iter().find(|s| s.key == key).cloned())
    }

    /// Every mouse the selector offers: connected first, then the table,
    /// then mice seen before.
    fn mouse_list(&self) -> Vec<Layout> {
        let mut v: Vec<Layout> = Vec::new();
        if let Some(m) = self.connected_model() {
            v.push(m);
        }
        for l in devices::known().into_iter().chain(self.seen.iter().cloned()) {
            if !v.iter().any(|x| x.key == l.key) {
                v.push(l);
            }
        }
        v
    }

    fn dirty(&self) -> bool {
        self.cfg != self.saved
    }

    fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut names: Vec<String> = Vec::new();
        for p in &self.cfg.profiles {
            let n = p.name.trim().to_lowercase();
            if n.is_empty() {
                out.push("Every profile needs a name.".into());
            } else if names.contains(&n) {
                out.push(format!("Two profiles are called \"{}\". Rename one.", p.name.trim()));
            }
            names.push(n);
            for key in p.mice.keys() {
                if let Some(l) = self.layout_for(key) {
                    if !p.has_left_click(&l) {
                        out.push(format!("\"{}\" leaves the {} with no left click. Set a button to Left click.", p.name.trim(), l.name));
                    }
                }
            }
        }
        out
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if self.last_poll.elapsed() > Duration::from_secs(2) {
            self.last_poll = Instant::now();
            self.device = DeviceInfo::load();
            self.agent_running = platform::agent_running();
        }
        if self.last_slow_poll.elapsed() > Duration::from_secs(10) {
            self.last_slow_poll = Instant::now();
            self.ghub_running = platform::ghub_running();
            self.autostart = platform::autostart_enabled();
        }
        // A connected mouse we don't know yet: remember its buttons.
        if let Some(m) = self.device.as_ref().and_then(|d| d.model.clone()) {
            if devices::by_key(&m.key).is_none() && !self.seen.iter().any(|s| s.key == m.key) {
                self.seen.push(m);
                save_seen(&self.seen);
            }
        }
        if self.model.is_empty() || self.layout_for(&self.model).is_none() {
            self.model = self.connected_model().map(|m| m.key).unwrap_or_else(|| "g305".into());
        }
        // Button presses, so pressing a button lights up its row.
        if self.live_checked.elapsed() > Duration::from_millis(80) {
            self.live_checked = Instant::now();
            if let Ok(text) = std::fs::read_to_string(Config::dir().join("live.txt")) {
                let mut it = text.split_whitespace().filter_map(|x| x.parse::<u64>().ok());
                if let (Some(seq), Some(slot), Some(down)) = (it.next(), it.next(), it.next()) {
                    let new = self.live.is_none_or(|(s, _, _)| s != seq);
                    if new && down == 1 && self.live_seen_once {
                        self.live = Some((seq, slot as u8, Instant::now()));
                        if let Some(m) = self.connected_model() {
                            self.model = m.key;
                        }
                    } else if new {
                        self.live = Some((seq, slot as u8, Instant::now() - Duration::from_secs(10)));
                    }
                    self.live_seen_once = true;
                }
            } else {
                self.live_seen_once = true;
            }
        }
        let flashing = self.live.is_some_and(|(_, _, t)| t.elapsed() < Duration::from_millis(1500));
        ctx.request_repaint_after(if ctx.input(|i| i.focused) || flashing { Duration::from_millis(100) } else { Duration::from_secs(2) });
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty() && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_close = true;
        }
    }

    fn save(&mut self) {
        let mut cfg = self.cfg.clone();
        for p in &mut cfg.profiles {
            p.name = p.name.trim().to_string();
        }
        cfg.sanitize();
        match cfg.save() {
            Ok(()) => {
                self.cfg = cfg.clone();
                self.saved = cfg;
                let reached = platform::notify_agent();
                self.message = Some(if reached {
                    ("Saved. Your mouse is using the new settings.".into(), OK, Instant::now())
                } else {
                    ("Saved, but MouseHop isn't running, so nothing changed yet.".into(), ACCENT, Instant::now())
                });
                self.agent_running = platform::agent_running();
            }
            Err(e) => self.message = Some((format!("Not saved: {e}"), BAD, Instant::now())),
        }
    }

    // ---- Header --------------------------------------------------------------------------

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.set_min_height(44.0);
            ui.label(RichText::new("MouseHop").font(semibold(19.0)).color(TEXT));
            ui.with_layout(ELayout::right_to_left(Align::Center), |ui| {
                let (dot, text) = if !self.agent_running {
                    (BAD, "Not running".to_string())
                } else {
                    match &self.device {
                        Some(d) if d.connected => {
                            let mut t = d.name.replace(" Wireless Gaming Mouse", "");
                            if let Some(b) = d.battery {
                                t.push_str(&format!("   {b}%"));
                            }
                            (OK, t)
                        }
                        Some(d) if d.problem.is_some() => (BAD, "Problem with the mouse".to_string()),
                        _ => (ACCENT, "Looking for your mouse".to_string()),
                    }
                };
                if !self.agent_running && primary(ui, true, "Start MouseHop").clicked() {
                    platform::spawn_self(&["--background"]);
                    self.last_poll = Instant::now() - Duration::from_secs(3);
                }
                // Status pill.
                let galley = ui.painter().layout_no_wrap(text.clone(), FontId::proportional(13.5), TEXT);
                let size = vec2(galley.size().x + 36.0, 28.0);
                let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
                ui.painter().rect_filled(rect, 14, SURFACE);
                ui.painter().rect_stroke(rect, 14, Stroke::new(1.0, LINE), StrokeKind::Inside);
                ui.painter().circle_filled(pos2(rect.min.x + 15.0, rect.center().y), 4.5, dot);
                ui.painter().galley(pos2(rect.min.x + 26.0, rect.center().y - galley.size().y / 2.0), galley, TEXT);
                let detail = match &self.device {
                    _ if !self.agent_running => "MouseHop isn't running in the background, so profiles aren't applied.".to_string(),
                    Some(d) if d.connected => format!("Active profile: {}{}", d.profile, d.dpi.map(|x| format!(", {x} DPI")).unwrap_or_default()),
                    Some(d) => d.problem.clone().unwrap_or_else(|| "Is the receiver plugged in and the mouse switched on?".into()),
                    None => "Is the receiver plugged in and the mouse switched on?".into(),
                };
                resp.on_hover_text(detail);
            });
        });
        if self.ghub_running {
            egui::Frame::new().fill(ACCENT.gamma_multiply(0.14)).corner_radius(8).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("G HUB is running. Quit it from its tray icon so it doesn't fight MouseHop over your mouse.").color(ACCENT));
            });
            ui.add_space(6.0);
        }
    }

    // ---- Left rail: profiles ---------------------------------------------------------------

    fn rail(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.label(RichText::new("Profiles").font(semibold(13.0)).color(MUTED));
        ui.add_space(4.0);
        egui::ScrollArea::vertical().id_salt("plist").max_height(ui.available_height() - 190.0).show(ui, |ui| {
            for i in 0..self.cfg.profiles.len() {
                if self.profile_card(ui, i).clicked() {
                    self.select(i);
                }
            }
            ui.add_space(4.0);
            if ghost(ui, "+  New profile").clicked() {
                let base = self.cfg.profiles[0].clone();
                let p = Profile { name: self.unique_name("New profile"), dpi: DEFAULT_DPI, polling_rate: base.polling_rate, ..Profile::default() };
                self.cfg.profiles.push(p);
                self.select(self.cfg.profiles.len() - 1);
            }
        });

        ui.with_layout(ELayout::bottom_up(Align::LEFT), |ui| {
            ui.add_space(12.0);
            if ghost(ui, "Open the settings file").clicked() {
                platform::open_in_notepad(&Config::path());
            }
            ui.checkbox(&mut self.cfg.general.restore_onboard_on_exit, "Hand settings back on quit")
                .on_hover_text("When MouseHop quits, the mouse goes back to the settings stored in its own memory.");
            ui.checkbox(&mut self.cfg.general.auto_switch, "Switch with the app in front")
                .on_hover_text("Off: the default profile is used unless you pick one from the tray icon.");
            if ui.checkbox(&mut self.autostart, "Start with Windows").changed() && !platform::set_autostart(self.autostart) {
                self.autostart = platform::autostart_enabled();
                self.message = Some(("Windows didn't let MouseHop change its startup setting.".into(), BAD, Instant::now()));
            }
            ui.add_space(4.0);
            ui.label(RichText::new("App").font(semibold(13.0)).color(MUTED));
        });
    }

    fn profile_card(&self, ui: &mut egui::Ui, i: usize) -> egui::Response {
        let p = &self.cfg.profiles[i];
        let sub = if i == 0 {
            "Every other app".to_string()
        } else {
            match p.apps.len() {
                0 => "No apps yet".to_string(),
                1 => friendly_app(&p.apps[0]),
                n => format!("{n} apps"),
            }
        };
        let width = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(vec2(width, 54.0), Sense::click());
        let selected = self.selected == i;
        let painter = ui.painter();
        if selected {
            painter.rect_filled(rect, 8, SURFACE);
            painter.rect_filled(Rect::from_min_size(rect.min + vec2(0.0, 12.0), vec2(3.0, rect.height() - 24.0)), 2, ACCENT);
        } else if resp.hovered() {
            painter.rect_filled(rect, 8, SURFACE.gamma_multiply(0.6));
        }
        let name = if p.name.trim().is_empty() { "(no name)" } else { p.name.trim() };
        painter.text(rect.min + vec2(16.0, 10.0), Align2::LEFT_TOP, name, semibold(15.0), if selected { TEXT } else { TEXT.gamma_multiply(0.85) });
        let sub = truncate(&sub, 28);
        painter.text(rect.min + vec2(16.0, 31.0), Align2::LEFT_TOP, sub, FontId::proportional(12.5), MUTED);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp
    }

    fn unique_name(&self, base: &str) -> String {
        let taken = |n: &str| self.cfg.profiles.iter().any(|p| p.name.trim().eq_ignore_ascii_case(n));
        if !taken(base) {
            return base.to_string();
        }
        (2..).map(|i| format!("{base} {i}")).find(|n| !taken(n)).unwrap_or_else(|| base.to_string())
    }

    fn select(&mut self, i: usize) {
        self.selected = i.min(self.cfg.profiles.len() - 1);
        self.picker = None;
    }

    // ---- The selected profile ------------------------------------------------------------------

    fn editor(&mut self, ui: &mut egui::Ui) {
        let idx = self.selected;
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            let name_edit = egui::TextEdit::singleline(&mut self.cfg.profiles[idx].name)
                .font(semibold(26.0))
                .frame(egui::Frame::new().inner_margin(Margin::symmetric(0, 2)))
                .desired_width(ui.available_width() - 220.0)
                .hint_text("Profile name");
            ui.add(name_edit).on_hover_text("Click to rename");
            ui.with_layout(ELayout::right_to_left(Align::Center), |ui| {
                if idx != 0 && ghost(ui, "Delete").clicked() {
                    self.cfg.profiles.remove(idx);
                    self.select(idx - 1);
                }
                if ghost(ui, "Duplicate").clicked() {
                    let mut p = self.cfg.profiles[idx].clone();
                    p.name = self.unique_name(&format!("{} copy", p.name.trim()));
                    p.apps.clear();
                    self.cfg.profiles.push(p);
                    self.select(self.cfg.profiles.len() - 1);
                }
            });
        });
        let idx = self.selected;
        let sub = if idx == 0 { "Used for every app that isn't in another profile." } else { "Turns on when one of these apps is in front." };
        ui.label(RichText::new(sub).color(MUTED));

        if idx != 0 {
            section(ui, "Apps");
            self.apps_editor(ui, idx);
        }
        section(ui, "DPI");
        self.dpi_editor(ui, idx);
        section(ui, "Polling rate");
        self.rate_editor(ui, idx);
        section(ui, "Buttons");
        self.buttons_editor(ui, idx);
        ui.add_space(30.0);
    }

    fn apps_editor(&mut self, ui: &mut egui::Ui, idx: usize) {
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            if self.cfg.profiles[idx].apps.is_empty() {
                ui.label(RichText::new("Add the game or program this profile is for.").color(MUTED));
            }
            for (i, rule) in self.cfg.profiles[idx].apps.iter().enumerate() {
                let folder = rule.contains(['\\', '/']) && !rule.to_lowercase().ends_with(".exe");
                let name = if folder { rule.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(rule).to_string() } else { friendly_app(rule) };
                let shown = if folder { format!("{name} (folder)") } else { name };
                egui::Frame::new().fill(RAISED).corner_radius(16).inner_margin(Margin { left: 12, right: 6, top: 4, bottom: 4 }).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(shown).color(TEXT)).on_hover_text(rule);
                        if close_button(ui, "Remove").clicked() {
                            remove = Some(i);
                        }
                    });
                });
            }
        });
        if let Some(i) = remove {
            self.cfg.profiles[idx].apps.remove(i);
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if self.apps_fetched.is_none_or(|t| t.elapsed() > Duration::from_secs(3)) {
                self.running_apps = platform::running_apps();
                self.apps_fetched = Some(Instant::now());
            }
            let mut picked: Option<String> = None;
            egui::ComboBox::from_id_salt("running").selected_text("Add a running app").width(210.0).show_ui(ui, |ui| {
                if self.running_apps.is_empty() {
                    ui.label(RichText::new("No other app windows are open.").color(MUTED));
                }
                for (name, path) in &self.running_apps {
                    if ui.selectable_label(false, name).on_hover_text(path).clicked() {
                        picked = Some(name.clone());
                    }
                }
            });
            if ui.button("Browse...").clicked() {
                if let Some(path) = rfd::FileDialog::new().add_filter("Programs", &["exe"]).pick_file() {
                    picked = path.file_name().map(|n| n.to_string_lossy().to_string());
                }
            }
            let r = ui.add(egui::TextEdit::singleline(&mut self.new_app).hint_text("or type Game.exe, a path, or a folder").desired_width(250.0));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (enter || (!self.new_app.trim().is_empty() && ui.button("Add").clicked())) && !self.new_app.trim().is_empty() {
                picked = Some(self.new_app.trim().trim_matches('"').to_string());
                self.new_app.clear();
            }
            if let Some(name) = picked {
                self.add_app(idx, name);
            }
        });
    }

    fn add_app(&mut self, idx: usize, rule: String) {
        // An app can only belong to one profile: take it out of the others.
        for (i, p) in self.cfg.profiles.iter_mut().enumerate() {
            if i != idx {
                p.apps.retain(|a| !a.eq_ignore_ascii_case(&rule));
            }
        }
        let apps = &mut self.cfg.profiles[idx].apps;
        if !apps.iter().any(|a| a.eq_ignore_ascii_case(&rule)) {
            apps.push(rule);
        }
    }

    fn dpi_range(&self) -> (u16, u16) {
        self.device.as_ref().and_then(|d| Some((d.dpi_min?, d.dpi_max?))).filter(|(a, b)| a < b).unwrap_or((200, 12000))
    }

    fn dpi_editor(&mut self, ui: &mut egui::Ui, idx: usize) {
        let (min, max) = self.dpi_range();
        let p = &mut self.cfg.profiles[idx];
        ui.horizontal(|ui| {
            ui.set_min_height(44.0);
            ui.spacing_mut().slider_width = 420.0;
            let mut v = f64::from(p.dpi);
            let slider = egui::Slider::new(&mut v, f64::from(min)..=f64::from(max)).logarithmic(true).step_by(50.0).show_value(false).trailing_fill(true);
            if ui.add(slider).changed() {
                p.dpi = v.round() as u16;
            }
            ui.add_space(6.0);
            value_field(ui, |ui| ui.add(egui::DragValue::new(&mut p.dpi).range(min..=max).speed(10.0).suffix(" DPI")));
            if p.dpi != DEFAULT_DPI && ghost(ui, "Reset to 800").clicked() {
                p.dpi = DEFAULT_DPI;
            }
        });
    }

    fn rate_editor(&mut self, ui: &mut egui::Ui, idx: usize) {
        let rates = self.device.as_ref().map(|d| d.rates.clone()).filter(|r| !r.is_empty()).unwrap_or_else(|| vec![125, 250, 500, 1000]);
        let p = &mut self.cfg.profiles[idx];
        // Segmented control.
        egui::Frame::new().fill(INPUT).corner_radius(9).inner_margin(Margin::same(3)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for r in rates {
                    let on = p.polling_rate == r;
                    let text = RichText::new(format!("{r} Hz")).font(if on { semibold(14.0) } else { FontId::proportional(14.0) }).color(if on { ON_ACCENT } else { MUTED });
                    let b = egui::Button::new(text).fill(if on { ACCENT } else { Color32::TRANSPARENT }).corner_radius(7).min_size(vec2(84.0, 30.0));
                    if ui.add(b).clicked() {
                        p.polling_rate = r;
                    }
                }
            });
        });
    }

    fn buttons_editor(&mut self, ui: &mut egui::Ui, idx: usize) {
        let Some(layout) = self.layout_for(&self.model) else { return };
        let connected = self.connected_model().map(|m| m.key);

        // Which mouse.
        ui.horizontal(|ui| {
            ui.label(RichText::new("Mouse").color(MUTED));
            let label = |l: &Layout| if connected.as_deref() == Some(l.key.as_str()) { format!("{}  (connected)", l.name) } else { l.name.clone() };
            let mut pick = None;
            egui::ComboBox::from_id_salt("mouse").width(330.0).selected_text(label(&layout)).show_ui(ui, |ui| {
                for l in self.mouse_list() {
                    let n = self.cfg.profiles[idx].mice.get(&l.key).map_or(0, |m| m.len());
                    let text = if n > 0 { format!("{}   ({n} changed)", label(&l)) } else { label(&l) };
                    if ui.selectable_label(l.key == layout.key, text).clicked() {
                        pick = Some(l.key.clone());
                    }
                }
            });
            if let Some(k) = pick {
                self.model = k;
                self.picker = None;
            }
        });
        if !layout.verified {
            ui.label(RichText::new("This mouse's button order hasn't been confirmed. Press each button to check it lights up the right row.").small().color(FAINT));
        }
        ui.add_space(10.0);

        // A button just pressed on the connected mouse lights up for a moment.
        let live_key = self
            .live
            .filter(|(_, _, t)| t.elapsed() < Duration::from_millis(1500))
            .filter(|_| connected.as_deref() == Some(layout.key.as_str()))
            .and_then(|(_, slot, _)| layout.by_slot(slot).map(|b| b.key.clone()));
        let hot_now = live_key.clone().or_else(|| self.hot_button.clone());

        let mut hot = None;
        ui.horizontal_top(|ui| {
            let (hovered, clicked) = drawing::mouse(ui, &layout, hot_now.as_deref());
            hot = clicked.or(hovered);
            ui.add_space(22.0);
            ui.vertical(|ui| {
                for b in &layout.buttons {
                    let is_hot = hot_now.as_deref() == Some(b.key.as_str());
                    let row = ui.vertical(|ui| {
                        ui.label(RichText::new(&b.label).color(if is_hot { ACCENT } else { MUTED }));
                        ui.horizontal(|ui| {
                            self.action_combo(ui, idx, &layout, b);
                            self.key_button(ui, idx, &layout, b);
                            self.action_detail(ui, idx, &layout, b);
                        });
                        ui.add_space(6.0);
                    });
                    if row.response.contains_pointer() {
                        hot = Some(b.key.clone());
                    }
                }
            });
        });
        self.hot_button = hot;
    }

    fn action_combo(&mut self, ui: &mut egui::Ui, idx: usize, layout: &Layout, b: &ButtonDef) {
        let action = self.cfg.profiles[idx].binding(&layout.key, &b.key);
        let mut kind = kind_of(&action);
        let before = kind;
        egui::ComboBox::from_id_salt(("btn", &layout.key, &b.key)).width(220.0).selected_text(shown_label(kind, b)).show_ui(ui, |ui| {
            for (title, kinds) in KIND_GROUPS {
                if !title.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(*title).small().color(FAINT));
                }
                for &k in *kinds {
                    ui.selectable_value(&mut kind, k, shown_label(k, b));
                }
            }
        });
        if kind != before {
            self.cfg.profiles[idx].set_binding(&layout.key, &b.key, action_for(kind));
        }
    }

    /// Opens the key picker. Highlighted while the button presses a key.
    fn key_button(&mut self, ui: &mut egui::Ui, idx: usize, layout: &Layout, b: &ButtonDef) {
        let is_key = matches!(self.cfg.profiles[idx].binding(&layout.key, &b.key), Action::Key(_));
        let btn = egui::Button::new(RichText::new("Keyboard key").color(if is_key { ACCENT } else { TEXT }))
            .fill(if is_key { ACCENT.gamma_multiply(0.12) } else { RAISED })
            .stroke(if is_key { Stroke::new(1.0, ACCENT.gamma_multiply(0.6)) } else { Stroke::NONE });
        if ui.add(btn).on_hover_text("Make this button press a key or shortcut").clicked() {
            self.open_picker(idx, layout, b);
        }
    }

    fn open_picker(&mut self, idx: usize, layout: &Layout, b: &ButtonDef) {
        let action = self.cfg.profiles[idx].binding(&layout.key, &b.key);
        let combo = if let Action::Key(k) = &action { k.clone() } else { KeyCombo::default() };
        let group = combo
            .key
            .as_ref()
            .and_then(|(n, _)| KEY_GROUPS.iter().position(|(_, ks)| ks.contains(&n.as_str())))
            .unwrap_or(0);
        self.picker = Some(Picker {
            model: layout.key.clone(),
            button: b.key.clone(),
            label: b.label.clone(),
            combo,
            previous: action,
            search: String::new(),
            group,
            recording: false,
        });
    }

    /// What the button is set to press, or its sniper DPI, shown beside the
    /// buttons in the accent colour.
    fn action_detail(&mut self, ui: &mut egui::Ui, idx: usize, layout: &Layout, b: &ButtonDef) {
        let (min, max) = self.dpi_range();
        let mut open = false;
        let p = &mut self.cfg.profiles[idx];
        match p.binding(&layout.key, &b.key) {
            Action::DpiShift(mut d) => {
                ui.add_space(4.0);
                let r = value_field(ui, |ui| ui.add(egui::DragValue::new(&mut d).range(min..=max).speed(10.0).suffix(" DPI")).on_hover_text("DPI while held"));
                if r.changed() {
                    p.set_binding(&layout.key, &b.key, Action::DpiShift(d));
                }
            }
            Action::Key(combo) => {
                ui.add_space(4.0);
                let caps = combo_caps(&combo);
                ui.spacing_mut().item_spacing.x = 4.0;
                for (i, c) in caps.iter().enumerate() {
                    if i > 0 {
                        ui.label(RichText::new("+").color(ACCENT.gamma_multiply(0.7)));
                    }
                    if bound_key(ui, c).on_hover_text("Change key").clicked() {
                        open = true;
                    }
                }
            }
            _ => {}
        }
        if open {
            self.open_picker(idx, layout, b);
        }
    }

    // ---- Key picker ------------------------------------------------------------------------------

    fn key_picker(&mut self, ctx: &egui::Context) {
        let Some(mut pk) = self.picker.take() else { return };
        let idx = self.selected;

        if pk.recording {
            ctx.input(|i| {
                for e in &i.events {
                    if let egui::Event::Key { key, pressed: true, modifiers, .. } = e {
                        if *key == egui::Key::Escape && !modifiers.any() {
                            pk.recording = false;
                            break;
                        }
                        if let Some(k) = lookup_key(key.name()) {
                            pk.combo = KeyCombo { ctrl: modifiers.ctrl, shift: modifiers.shift, alt: modifiers.alt, win: pk.combo.win, key: Some(k) };
                            pk.recording = false;
                            break;
                        }
                    }
                }
            });
        }

        let mut close: Option<bool> = None; // Some(true) = use, Some(false) = cancel
        let modal = egui::Modal::new(egui::Id::unique("key_picker"))
            .frame(egui::Frame::new().fill(SURFACE).corner_radius(14).stroke(Stroke::new(1.0, LINE)).inner_margin(Margin::same(22)))
            .show(ctx, |ui| {
                ui.set_width(720.0);
                ui.label(RichText::new("Choose a key").font(semibold(20.0)));
                ui.label(RichText::new(format!("For {}", pk.label.to_lowercase())).color(MUTED));
                ui.add_space(12.0);

                // What will be pressed, with modifier toggles.
                ui.horizontal(|ui| {
                    ui.set_min_height(40.0);
                    for (label, on) in [("Ctrl", &mut pk.combo.ctrl), ("Shift", &mut pk.combo.shift), ("Alt", &mut pk.combo.alt), ("Win", &mut pk.combo.win)] {
                        if keycap(ui, label, *on).on_hover_text("Hold this with the key").clicked() {
                            *on = !*on;
                        }
                    }
                    ui.label(RichText::new("+").color(FAINT));
                    match &pk.combo.key {
                        Some((name, _)) => {
                            keycap(ui, &key_label(name), true);
                        }
                        None => {
                            ui.label(RichText::new(if pk.recording { "Press a key now" } else { "Pick a key below" }).color(if pk.recording { ACCENT } else { MUTED }));
                        }
                    }
                    ui.with_layout(ELayout::right_to_left(Align::Center), |ui| {
                        let label = if pk.recording { "Listening... (Esc to stop)" } else { "Record from keyboard" };
                        if ui.button(label).clicked() {
                            pk.recording = !pk.recording;
                        }
                    });
                });
                ui.add_space(10.0);

                ui.add(egui::TextEdit::singleline(&mut pk.search).hint_text("Search keys, e.g. F13, numpad, volume").desired_width(f32::INFINITY));
                ui.add_space(8.0);
                let searching = !pk.search.trim().is_empty();
                if !searching {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for (gi, (title, _)) in KEY_GROUPS.iter().enumerate() {
                            let on = pk.group == gi;
                            let t = RichText::new(*title).color(if on { ON_ACCENT } else { MUTED }).font(if on { semibold(13.5) } else { FontId::proportional(13.5) });
                            if ui.add(egui::Button::new(t).fill(if on { ACCENT } else { Color32::TRANSPARENT }).corner_radius(14)).clicked() {
                                pk.group = gi;
                            }
                        }
                    });
                    ui.add_space(8.0);
                }
                let keys: Vec<&str> = if searching {
                    let q = pk.search.trim().to_lowercase();
                    KEY_GROUPS
                        .iter()
                        .flat_map(|(_, ks)| ks.iter().copied())
                        .filter(|k| k.to_lowercase().contains(&q) || key_label(k).to_lowercase().contains(&q))
                        .collect()
                } else {
                    KEY_GROUPS[pk.group].1.to_vec()
                };
                egui::Frame::new().fill(INPUT).corner_radius(10).inner_margin(Margin::same(12)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(170.0);
                    egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                            if keys.is_empty() {
                                ui.label(RichText::new("No key matches that search.").color(MUTED));
                            }
                            for k in keys {
                                let selected = pk.combo.key.as_ref().is_some_and(|(n, _)| n == k);
                                if keycap(ui, &key_label(k), selected).on_hover_text(k).clicked() {
                                    pk.combo.key = lookup_key(k);
                                    pk.recording = false;
                                }
                            }
                        });
                    });
                });
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Keys are held for as long as you hold the mouse button.").small().color(FAINT));
                    ui.with_layout(ELayout::right_to_left(Align::Center), |ui| {
                        if primary(ui, !pk.combo.is_empty(), "Use this key").clicked() {
                            close = Some(true);
                        }
                        if ui.button("Cancel").clicked() {
                            close = Some(false);
                        }
                    });
                });
            });
        if modal.should_close() && close.is_none() && !pk.recording {
            close = Some(false);
        }
        match close {
            Some(true) => {
                self.cfg.profiles[idx].set_binding(&pk.model, &pk.button, Action::Key(pk.combo));
            }
            Some(false) => {
                self.cfg.profiles[idx].set_binding(&pk.model, &pk.button, pk.previous);
            }
            None => self.picker = Some(pk),
        }
    }

    // ---- Bottom bar ------------------------------------------------------------------------------

    fn footer(&mut self, ui: &mut egui::Ui) {
        let problems = self.problems();
        ui.horizontal(|ui| {
            ui.set_min_height(56.0);
            ui.add_space(8.0);
            if let Some(p) = problems.first() {
                ui.label(RichText::new(p).color(BAD));
            } else if self.dirty() {
                ui.label(RichText::new("Unsaved changes").color(MUTED));
            } else if let Some((text, color, at)) = &self.message {
                if at.elapsed() < Duration::from_secs(8) {
                    ui.label(RichText::new(text).color(*color));
                }
            }
            ui.with_layout(ELayout::right_to_left(Align::Center), |ui| {
                ui.add_space(8.0);
                if primary(ui, self.dirty() && problems.is_empty(), "Save changes").clicked() {
                    self.save();
                }
                if self.dirty() && ghost(ui, "Discard changes").clicked() {
                    self.cfg = self.saved.clone();
                    self.select(self.selected);
                }
            });
        });
    }

    fn close_dialog(&mut self, ctx: &egui::Context) {
        if !self.confirm_close {
            return;
        }
        let modal = egui::Modal::new(egui::Id::unique("confirm_close"))
            .frame(egui::Frame::new().fill(SURFACE).corner_radius(14).stroke(Stroke::new(1.0, LINE)).inner_margin(Margin::same(22)))
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.label(RichText::new("Save your changes?").font(semibold(20.0)));
                ui.label(RichText::new("You changed some settings and haven't saved them.").color(MUTED));
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    let can_save = self.problems().is_empty();
                    if primary(ui, can_save, "Save and close").clicked() {
                        self.save();
                        self.allow_close = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if ui.button("Close without saving").clicked() {
                        self.allow_close = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if ghost(ui, "Keep editing").clicked() {
                        self.confirm_close = false;
                    }
                });
            });
        if modal.should_close() {
            self.confirm_close = false;
        }
    }
}

fn combo_caps(c: &KeyCombo) -> Vec<String> {
    let mut v = Vec::new();
    if c.ctrl {
        v.push("Ctrl".to_string());
    }
    if c.shift {
        v.push("Shift".to_string());
    }
    if c.alt {
        v.push("Alt".to_string());
    }
    if c.win {
        v.push("Win".to_string());
    }
    if let Some((name, _)) = &c.key {
        v.push(key_label(name));
    }
    v
}

/// "C:\\...\\FortniteClient-Win64-Shipping.exe" -> "FortniteClient".
fn friendly_app(rule: &str) -> String {
    let name = rule.rsplit(['\\', '/']).next().unwrap_or(rule);
    let mut n = name.to_string();
    for suffix in [".exe", ".EXE", "-Win64-Shipping", "-Win32-Shipping", "-Shipping", "_x64", "64"] {
        if let Some(t) = n.strip_suffix(suffix) {
            if !t.is_empty() {
                n = t.to_string();
            }
        }
    }
    n
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("{}...", s.chars().take(n - 3).collect::<String>()) }
}

/// Mice seen before that aren't in the built-in table, so their buttons
/// can be edited while they're unplugged.
fn seen_path() -> std::path::PathBuf {
    Config::dir().join("mice.json")
}

fn load_seen() -> Vec<Layout> {
    std::fs::read_to_string(seen_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_seen(seen: &[Layout]) {
    if let Ok(t) = serde_json::to_string_pretty(seen) {
        let _ = std::fs::write(seen_path(), t);
    }
}

impl eframe::App for Settings {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        egui::Panel::left("rail")
            .resizable(false)
            .exact_size(244.0)
            .frame(egui::Frame::new().fill(RAIL).inner_margin(Margin::symmetric(12, 0)))
            .show(ui, |ui| self.rail(ui));
        egui::Panel::bottom("footer")
            .frame(egui::Frame::new().fill(RAIL).inner_margin(Margin::symmetric(20, 0)).stroke(Stroke::new(1.0, LINE)))
            .show(ui, |ui| self.footer(ui));
        egui::Panel::top("header")
            .frame(egui::Frame::new().fill(BG).inner_margin(Margin { left: 32, right: 24, top: 10, bottom: 4 }))
            .show(ui, |ui| self.header(ui));
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG)).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("editor").auto_shrink([false, false]).show(ui, |ui| {
                egui::Frame::new().inner_margin(Margin { left: 32, right: 32, top: 0, bottom: 0 }).show(ui, |ui| {
                    ui.set_max_width(900.0);
                    self.editor(ui);
                });
            });
        });
        self.key_picker(&ctx);
        self.close_dialog(&ctx);
    }
}
