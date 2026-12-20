//! Which Logitech G mouse is connected, and where its buttons are.
//!
//! Every modern G mouse reports its buttons through the button spy (0x8110)
//! in "slots". The first five slots are always left, right, middle, back and
//! forward (confirmed on every dumped model); extra buttons (DPI, sniper,
//! wheel tilt, G-keys) follow in a per-model order. Slot orders marked
//! verified come from real hardware dumps (MouseHop users, OpenLogi
//! #1729/#2178); the rest follow the same pattern but are unconfirmed, and
//! the settings window lets you check them by pressing each button.

use serde::{Deserialize, Serialize};

use crate::config::Action;

/// Where a button sits on the drawing (top view, front at the top).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Spot {
    LeftMain,
    RightMain,
    Wheel,
    /// Behind the wheel.
    Dpi,
    /// The scroll wheel pushed left / right.
    TiltLeft,
    TiltRight,
    /// Thumb side: front, rear, and an extra front-most button (G502 sniper).
    SideFront,
    SideRear,
    SideExtra,
    /// Right side (ambidextrous mice).
    RightSideFront,
    RightSideRear,
    /// Small buttons on the top-left edge, front then rear (G502 DPI keys).
    TopLeft1,
    TopLeft2,
    /// Small button on the top-right edge (G903 DPI up).
    TopRight1,
    /// Not visible from above (underneath, or unknown).
    Hidden,
}

/// The body silhouette used for the drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    /// Small and symmetric with thumb buttons on the left (G305, G203, PRO X).
    Compact,
    /// Right-handed ergonomic (G703, G403).
    Ergo,
    /// G502: angular, with a flared thumb rest.
    G502,
    /// Symmetric with side buttons on both sides (G903, PRO Wireless).
    Ambi,
}

/// What a button does when its action is "Default".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stock {
    Mouse(u8),
    DpiUp,
    DpiDown,
    Sniper,
    ScrollLeft,
    ScrollRight,
    Nothing,
}

impl Stock {
    pub fn action(self) -> Action {
        match self {
            Stock::Mouse(n) => Action::Mouse(n),
            Stock::DpiUp => Action::DpiUp,
            Stock::DpiDown => Action::DpiDown,
            Stock::Sniper => Action::DpiShift(400),
            Stock::ScrollLeft => Action::WheelLeft,
            Stock::ScrollRight => Action::WheelRight,
            Stock::Nothing => Action::Disabled,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ButtonDef {
    /// Stable id used in config.toml ("back", "dpi-up", "g9", ...).
    pub key: String,
    pub label: String,
    /// Button spy slot (bit number).
    pub slot: u8,
    pub spot: Spot,
    pub stock: Stock,
}

/// One mouse model's buttons, in the order the settings window lists them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    /// Stable id used in config.toml ("g305", "g502", or "id-XXXX").
    pub key: String,
    pub name: String,
    pub shape: Shape,
    pub buttons: Vec<ButtonDef>,
    /// The slot order has been checked on real hardware.
    pub verified: bool,
}

impl Layout {
    pub fn button(&self, key: &str) -> Option<&ButtonDef> {
        self.buttons.iter().find(|b| b.key == key)
    }

    pub fn by_slot(&self, slot: u8) -> Option<&ButtonDef> {
        self.buttons.iter().find(|b| b.slot == slot)
    }
}

type B = (&'static str, &'static str, u8, Spot, Stock);

const LEFT: B = ("left", "Left click", 0, Spot::LeftMain, Stock::Mouse(1));
const RIGHT: B = ("right", "Right click", 1, Spot::RightMain, Stock::Mouse(2));
const MIDDLE: B = ("middle", "Middle click (wheel)", 2, Spot::Wheel, Stock::Mouse(3));
const FORWARD: B = ("forward", "Forward (front side button)", 4, Spot::SideFront, Stock::Mouse(5));
const BACK: B = ("back", "Back (rear side button)", 3, Spot::SideRear, Stock::Mouse(4));

struct Model {
    key: &'static str,
    name: &'static str,
    /// USB / wireless product ids from the model id (feature 0x0003).
    pids: &'static [u16],
    /// Lowercase substrings of the device name, checked if no id matches.
    names: &'static [&'static str],
    /// Ids whose slot order has been confirmed on real hardware.
    verified_pids: &'static [u16],
    shape: Shape,
    buttons: &'static [B],
}

const MODELS: &[Model] = &[
    Model {
        key: "g305",
        name: "G305 / G304",
        pids: &[0x4074],
        names: &["g305", "g304"],
        verified_pids: &[0x4074],
        shape: Shape::Compact,
        buttons: &[LEFT, RIGHT, MIDDLE, FORWARD, BACK, ("dpi", "DPI button (behind the wheel)", 5, Spot::Dpi, Stock::Nothing)],
    },
    Model {
        key: "g203",
        name: "G203 / G102",
        pids: &[0xC084, 0xC092, 0xC09D],
        names: &["g203", "g102"],
        verified_pids: &[],
        shape: Shape::Compact,
        buttons: &[LEFT, RIGHT, MIDDLE, FORWARD, BACK, ("dpi", "DPI button (behind the wheel)", 5, Spot::Dpi, Stock::Nothing)],
    },
    Model {
        key: "g309",
        name: "G309",
        pids: &[],
        names: &["g309"],
        verified_pids: &[],
        shape: Shape::Compact,
        buttons: &[LEFT, RIGHT, MIDDLE, FORWARD, BACK, ("dpi", "DPI button (behind the wheel)", 5, Spot::Dpi, Stock::Nothing)],
    },
    Model {
        key: "pro-x",
        name: "PRO X Superlight / PRO 2",
        pids: &[0x4093, 0xC094, 0x40A9, 0xC09B, 0x40BD, 0xC0A8],
        names: &["superlight", "pro x 2", "pro x wireless", "pro 2"],
        verified_pids: &[],
        shape: Shape::Compact,
        buttons: &[LEFT, RIGHT, MIDDLE, FORWARD, BACK],
    },
    Model {
        key: "g703",
        name: "G703 / G403 / G603",
        pids: &[0x4070, 0x4086],
        names: &["g703", "g403", "g603"],
        verified_pids: &[],
        shape: Shape::Ergo,
        buttons: &[LEFT, RIGHT, MIDDLE, FORWARD, BACK, ("dpi", "DPI button (behind the wheel)", 5, Spot::Dpi, Stock::Nothing)],
    },
    Model {
        key: "g502",
        name: "G502 (LIGHTSPEED, HERO, SE, Proteus)",
        pids: &[0x407F, 0xC08D, 0xC08B, 0xC07D, 0xC332],
        names: &["g502"],
        verified_pids: &[0x407F, 0xC08D],
        shape: Shape::G502,
        buttons: &[
            LEFT,
            RIGHT,
            MIDDLE,
            ("tilt-left", "Wheel tilt left", 10, Spot::TiltLeft, Stock::ScrollLeft),
            ("tilt-right", "Wheel tilt right", 9, Spot::TiltRight, Stock::ScrollRight),
            ("dpi-up", "DPI up (G8, front of left button)", 7, Spot::TopLeft1, Stock::DpiUp),
            ("dpi-down", "DPI down (G7, behind it)", 6, Spot::TopLeft2, Stock::DpiDown),
            ("sniper", "Sniper button (G6, front of thumb)", 5, Spot::SideExtra, Stock::Sniper),
            FORWARD,
            BACK,
            ("g9", "G9 (behind the wheel)", 8, Spot::Dpi, Stock::Nothing),
        ],
    },
    Model {
        key: "g502x",
        name: "G502 X / X PLUS / X LIGHTSPEED",
        pids: &[0x4099, 0xC095, 0xC099, 0x409F],
        names: &["g502 x"],
        verified_pids: &[],
        shape: Shape::G502,
        buttons: &[
            LEFT,
            RIGHT,
            MIDDLE,
            ("tilt-left", "Wheel tilt left", 10, Spot::TiltLeft, Stock::ScrollLeft),
            ("tilt-right", "Wheel tilt right", 9, Spot::TiltRight, Stock::ScrollRight),
            ("dpi-up", "DPI up (G8, front of left button)", 7, Spot::TopLeft1, Stock::DpiUp),
            ("dpi-down", "DPI down (G7, behind it)", 6, Spot::TopLeft2, Stock::DpiDown),
            ("sniper", "Sniper button (G6, front of thumb)", 5, Spot::SideExtra, Stock::Sniper),
            FORWARD,
            BACK,
            ("g9", "G9 (behind the wheel)", 8, Spot::Dpi, Stock::Nothing),
        ],
    },
    Model {
        key: "g903",
        name: "G903",
        pids: &[0x4087, 0xC091, 0x4067],
        names: &["g903"],
        verified_pids: &[0x4087],
        shape: Shape::Ambi,
        buttons: &[
            LEFT,
            RIGHT,
            MIDDLE,
            ("tilt-left", "Wheel tilt left", 9, Spot::TiltLeft, Stock::ScrollLeft),
            ("tilt-right", "Wheel tilt right", 10, Spot::TiltRight, Stock::ScrollRight),
            ("dpi-down", "DPI down (G8, left)", 7, Spot::TopLeft1, Stock::DpiDown),
            ("dpi-up", "DPI up (G9, right)", 8, Spot::TopRight1, Stock::DpiUp),
            ("forward", "Left side, front", 4, Spot::SideFront, Stock::Mouse(5)),
            ("back", "Left side, rear", 3, Spot::SideRear, Stock::Mouse(4)),
            ("g7", "Right side, front (G7)", 6, Spot::RightSideFront, Stock::Mouse(5)),
            ("g6", "Right side, rear (G6)", 5, Spot::RightSideRear, Stock::Mouse(4)),
        ],
    },
    Model {
        key: "pro-wireless",
        name: "PRO Wireless",
        pids: &[0x4079, 0xC088],
        names: &["pro wireless"],
        verified_pids: &[],
        shape: Shape::Ambi,
        buttons: &[
            LEFT,
            RIGHT,
            MIDDLE,
            ("forward", "Left side, front", 4, Spot::SideFront, Stock::Mouse(5)),
            ("back", "Left side, rear", 3, Spot::SideRear, Stock::Mouse(4)),
            ("g7", "Right side, front", 6, Spot::RightSideFront, Stock::Mouse(5)),
            ("g6", "Right side, rear", 5, Spot::RightSideRear, Stock::Mouse(4)),
            ("dpi", "DPI button (underneath)", 7, Spot::Hidden, Stock::Nothing),
        ],
    },
];

fn build(m: &Model, verified: bool) -> Layout {
    Layout {
        key: m.key.into(),
        name: m.name.into(),
        shape: m.shape,
        buttons: m
            .buttons
            .iter()
            .map(|&(key, label, slot, spot, stock)| ButtonDef { key: key.into(), label: label.into(), slot, spot, stock })
            .collect(),
        verified,
    }
}

/// Every model in the table (for the settings window's mouse list).
pub fn known() -> Vec<Layout> {
    MODELS.iter().map(|m| build(m, !m.verified_pids.is_empty())).collect()
}

pub fn by_key(key: &str) -> Option<Layout> {
    MODELS.iter().find(|m| m.key == key).map(|m| build(m, !m.verified_pids.is_empty()))
}

/// Works out the connected mouse's layout from its product ids, its name,
/// and how many buttons the button spy reports.
pub fn identify(pids: &[u16], name: &str, spy_count: u8) -> Layout {
    let lname = name.to_lowercase();
    let by_pid = MODELS.iter().find(|m| pids.iter().any(|p| m.pids.contains(p)));
    // Longest name match wins, so "G502 X" beats "G502".
    let by_name = || {
        MODELS
            .iter()
            .filter_map(|m| m.names.iter().filter(|n| lname.contains(*n)).map(|n| n.len()).max().map(|l| (l, m)))
            .max_by_key(|(l, _)| *l)
            .map(|(_, m)| m)
    };
    if let Some(m) = by_pid.or_else(by_name) {
        let verified = pids.iter().any(|p| m.verified_pids.contains(p));
        let mut l = build(m, verified);
        // Never offer buttons the mouse doesn't have.
        if spy_count > 0 {
            l.buttons.retain(|b| b.slot < spy_count);
        }
        return l;
    }
    generic(pids, name, spy_count)
}

/// A mouse not in the table: the five standard buttons, then numbered ones.
fn generic(pids: &[u16], name: &str, spy_count: u8) -> Layout {
    let key = match pids.first() {
        Some(p) => format!("id-{p:04x}"),
        None => format!("name-{}", name.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>()),
    };
    let mut buttons: Vec<ButtonDef> = [LEFT, RIGHT, MIDDLE, FORWARD, BACK]
        .iter()
        .filter(|b| b.2 < spy_count.max(5))
        .map(|&(key, label, slot, spot, stock)| ButtonDef { key: key.into(), label: label.into(), slot, spot, stock })
        .collect();
    for slot in 5..spy_count {
        buttons.push(ButtonDef {
            key: format!("button{}", slot + 1),
            label: format!("Extra button {}", slot + 1),
            slot,
            spot: Spot::Hidden,
            stock: Stock::Nothing,
        });
    }
    let name = name.trim().trim_end_matches("Gaming Mouse").trim_end_matches("Wireless").trim().to_string();
    Layout { key, name: if name.is_empty() { "Logitech mouse".into() } else { name }, shape: Shape::Compact, buttons, verified: false }
}

/// Product ids in a model id (0x0003 function 0, bytes 7..13).
pub fn pids_from_model_id(bytes: &[u8]) -> Vec<u16> {
    bytes.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).filter(|&p| p != 0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_models() {
        assert_eq!(identify(&[0x4074], "", 6).key, "g305");
        assert!(identify(&[0x4074], "", 6).verified);
        assert_eq!(identify(&[0x407F, 0xC08D], "", 11).key, "g502");
        assert_eq!(identify(&[], "G502 X PLUS", 11).key, "g502x");
        assert_eq!(identify(&[], "G502 HERO Gaming Mouse", 11).key, "g502");
        assert!(!identify(&[], "G502 HERO Gaming Mouse", 11).verified);
        let g = identify(&[0x40FF], "G999 Mystery Gaming Mouse", 8);
        assert_eq!(g.key, "id-40ff");
        assert_eq!(g.buttons.len(), 8);
        assert_eq!(g.name, "G999 Mystery");
        // A model with fewer slots than the table has keeps only real ones.
        assert_eq!(identify(&[0x4074], "", 5).buttons.len(), 5);
        assert_eq!(pids_from_model_id(&[0x40, 0x7F, 0xC0, 0x8D, 0, 0]), vec![0x407F, 0xC08D]);
    }

    #[test]
    fn table_is_consistent() {
        for l in known() {
            let mut slots: Vec<u8> = l.buttons.iter().map(|b| b.slot).collect();
            slots.sort_unstable();
            slots.dedup();
            assert_eq!(slots.len(), l.buttons.len(), "{}: duplicate slot", l.key);
            let mut keys: Vec<&str> = l.buttons.iter().map(|b| b.key.as_str()).collect();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), l.buttons.len(), "{}: duplicate key", l.key);
            assert_eq!(l.buttons.iter().find(|b| b.slot == 0).map(|b| b.stock), Some(Stock::Mouse(1)), "{}", l.key);
        }
    }
}
