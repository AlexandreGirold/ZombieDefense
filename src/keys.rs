//! The one table of actions and keys: input and on-screen labels both read it.
//!
//! miniquad's `KeyCode` means different things per platform. Linux (X11 and Wayland) translates the
//! layout's unshifted keysym, so `KeyCode::Z` is the key printed Z. The web loader translates
//! `event.code`, the US position: the key printed Z on AZERTY arrives as `KeyCode::W`.

use macroquad::prelude::KeyCode;
use KeyCode as K;

#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub enum Act {
    Up, Left, Down, Right,
    Slot1, Slot2, Slot3, Slot4, Slot5, Slot6, Slot7,
    Zone, Wall, Gate, Corridor, Hold, Upgrade, Refund,
    Ready, Detonate, Retry, NewPlan, SwitchMap, Loadout, Panel, View, Classes,
    Speed1, Speed2, Speed3, Speed4, Speed5,
    Cancel, Undo, Confirm,
}

pub const WEB: bool = cfg!(target_arch = "wasm32");

/// Action, name in the menu, printed key on QWERTY, fixed second key. In `Act` order.
pub const TABLE: [(Act, &str, K, Option<K>); 35] = [
    (Act::Up, "Map up", K::W, Some(K::Up)),
    (Act::Left, "Map left", K::A, Some(K::Left)),
    (Act::Down, "Map down", K::S, Some(K::Down)),
    (Act::Right, "Map right", K::D, Some(K::Right)),
    (Act::Slot1, "Loadout slot 1", K::Key1, None),
    (Act::Slot2, "Loadout slot 2", K::Key2, None),
    (Act::Slot3, "Loadout slot 3", K::Key3, None),
    (Act::Slot4, "Loadout slot 4", K::Key4, None),
    (Act::Slot5, "Loadout slot 5", K::Key5, None),
    (Act::Slot6, "Loadout slot 6", K::Key6, None),
    (Act::Slot7, "Loadout slot 7", K::T, None),
    (Act::Zone, "Safe zone", K::B, None),
    (Act::Wall, "Wall", K::Z, None),
    (Act::Gate, "Gate", K::G, None),
    (Act::Corridor, "Corridor (+Shift: stance)", K::Q, None),
    (Act::Hold, "Hold", K::E, None),
    (Act::Upgrade, "Upgrade", K::F, None),
    (Act::Refund, "Refund", K::X, None),
    (Act::Ready, "Ready / pause", K::Space, None),
    (Act::Detonate, "Detonate", K::K, None),
    (Act::Retry, "Retry", K::R, None),
    (Act::NewPlan, "New plan", K::N, None),
    (Act::SwitchMap, "City select", K::M, None),
    (Act::Loadout, "Loadout screen", K::Tab, None),
    (Act::Panel, "Control panel", K::P, None),
    (Act::View, "Next view", K::V, None),
    (Act::Classes, "Building classes", K::C, None),
    (Act::Speed1, "Speed 1/2x", K::F1, None),
    (Act::Speed2, "Speed 1x", K::F2, None),
    (Act::Speed3, "Speed 2x", K::F3, None),
    (Act::Speed4, "Speed 4x", K::F4, None),
    (Act::Speed5, "Speed 8x", K::F5, None),
    (Act::Cancel, "Cancel / close", K::Escape, None),
    (Act::Undo, "Undo corner", K::Backspace, None),
    (Act::Confirm, "Close shape / next stage", K::Enter, Some(K::KpEnter)),
];

/// What a key may be bound to; also how saved names are read back.
const BINDABLE: &[K] = &[
    K::A, K::B, K::C, K::D, K::E, K::F, K::G, K::H, K::I, K::J, K::K, K::L, K::M, K::N, K::O, K::P, K::Q, K::R, K::S, K::T, K::U, K::V, K::W, K::X, K::Y, K::Z,
    K::Key0, K::Key1, K::Key2, K::Key3, K::Key4, K::Key5, K::Key6, K::Key7, K::Key8, K::Key9,
    K::Space, K::Apostrophe, K::Comma, K::Minus, K::Period, K::Slash, K::Semicolon, K::Equal, K::LeftBracket, K::Backslash, K::RightBracket, K::GraveAccent,
    K::Escape, K::Enter, K::Tab, K::Backspace, K::Insert, K::Delete, K::Home, K::End, K::PageUp, K::PageDown, K::Up, K::Down, K::Left, K::Right,
    K::F1, K::F2, K::F3, K::F4, K::F5, K::F6, K::F7, K::F8, K::F9, K::F10, K::F11, K::F12,
    K::Kp0, K::Kp1, K::Kp2, K::Kp3, K::Kp4, K::Kp5, K::Kp6, K::Kp7, K::Kp8, K::Kp9, K::KpDecimal, K::KpDivide, K::KpMultiply, K::KpSubtract, K::KpAdd, K::KpEnter,
];

/// Letters that sit in other places on AZERTY. Printed key <-> US position; its own inverse for A/Q, Z/W.
fn position(printed: K) -> K {
    match printed {
        K::A => K::Q,
        K::Q => K::A,
        K::Z => K::W,
        K::W => K::Z,
        K::M => K::Semicolon,
        k => k,
    }
}

/// What the AZERTY keyboard prints at a US position.
fn printed_at(pos: K) -> Option<&'static str> {
    Some(match pos {
        K::Q => "A",
        K::A => "Q",
        K::W => "Z",
        K::Z => "W",
        K::Semicolon => "M",
        K::M => ",",
        K::Comma => ";",
        K::Period => ":",
        K::Slash => "!",
        K::Minus => ")",
        K::LeftBracket => "^",
        K::RightBracket => "$",
        K::Apostrophe => "ù",
        K::Backslash => "*",
        K::GraveAccent => "²",
        _ => return None,
    })
}

/// The digit a number-row key stands for, from the character AZERTY types with it.
fn digit(c: char) -> Option<K> {
    const ROW: [(char, char, K); 10] = [('&', '1', K::Key1), ('é', '2', K::Key2), ('"', '3', K::Key3), ('\'', '4', K::Key4), ('(', '5', K::Key5), ('-', '6', K::Key6), ('è', '7', K::Key7), ('_', '8', K::Key8), ('ç', '9', K::Key9), ('à', '0', K::Key0)];
    ROW.iter().find(|r| r.0 == c || r.1 == c).map(|r| r.2)
}

#[derive(Clone, PartialEq, Debug)]
pub struct Keys {
    pub azerty: bool,
    web: bool,
    map: [K; TABLE.len()],
}

impl Keys {
    pub fn preset(azerty: bool, web: bool) -> Keys {
        let map = std::array::from_fn(|i| {
            let k = TABLE[i].2;
            // ZQSD, A and W are the QWERTY positions, so AZERTY prints differ only for these letters.
            let printed = if azerty && k != K::M { position(k) } else { k };
            if azerty && web { position(printed) } else { printed }
        });
        Keys { azerty, web, map }
    }

    pub fn get(&self, a: Act) -> [K; 2] {
        let k = self.map[a as usize];
        [k, TABLE[a as usize].3.unwrap_or(k)]
    }

    pub fn label(&self, a: Act) -> String {
        self.name(self.map[a as usize])
    }

    /// What is printed on the key.
    pub fn name(&self, k: K) -> String {
        if let Some(s) = printed_at(k).filter(|_| self.azerty && self.web) {
            return s.into();
        }
        let s = match k {
            K::Space => "Spc",
            K::Escape => "Esc",
            K::Apostrophe => "'",
            K::Comma => ",",
            K::Minus => "-",
            K::Period => ".",
            K::Slash => "/",
            K::Semicolon => ";",
            K::Equal => "=",
            K::LeftBracket => "[",
            K::RightBracket => "]",
            K::Backslash => "\\",
            K::GraveAccent => "`",
            _ => {
                let s = format!("{k:?}");
                return s.strip_prefix("Key").map_or(s.clone(), str::to_string);
            }
        };
        s.into()
    }

    /// This frame's key presses. Linux reports most of AZERTY's number row as `Unknown`, so digits come from the typed character.
    pub fn pressed(&self, mut keys: Vec<K>, chars: &[char]) -> Vec<K> {
        let raw = |k: &K| matches!(k, K::Unknown | K::Apostrophe | K::Minus);
        if self.azerty && !self.web && keys.iter().any(raw) {
            if let Some(d) = chars.iter().find_map(|&c| digit(c)) {
                keys.retain(|k| !raw(k));
                keys.push(d);
            }
        }
        keys
    }

    fn owner(&self, k: K, but: Act) -> Option<Act> {
        TABLE.iter().map(|t| t.0).find(|&a| a != but && self.get(a).contains(&k))
    }

    /// Bind `k` to `a`. A taken key is only warned about, unless `swap` asks to exchange the two.
    pub fn bind(&mut self, a: Act, k: K, swap: bool) -> Result<(), String> {
        if !BINDABLE.contains(&k) {
            return Err("That key cannot be bound".into());
        }
        let other = self.owner(k, a);
        let old = self.map[a as usize];
        // Linux only reports presses for the AZERTY number row, so it cannot be held down.
        let tapped = |act: Act, key: K| self.azerty && !self.web && act <= Act::Right && format!("{key:?}").starts_with("Key");
        if tapped(a, k) || other.is_some_and(|o| tapped(o, old)) {
            return Err("Number keys cannot be held to move the map".into());
        }
        if let Some(o) = other {
            let name = TABLE[o as usize].1;
            if self.map[o as usize] != k {
                return Err(format!("[{}] is the fixed second key of {name}", self.name(k)));
            }
            if !swap {
                return Err(format!("[{}] is already used by {name}: press it again to swap", self.name(k)));
            }
            self.map[o as usize] = old;
        }
        self.map[a as usize] = k;
        Ok(())
    }

    fn unique(&self) -> bool {
        TABLE.iter().all(|t| self.get(t.0).iter().all(|&k| self.owner(k, t.0).is_none()))
    }

    fn to_text(&self) -> String {
        let mut s = format!("layout={}\n", if self.azerty { "azerty" } else { "qwerty" });
        for (a, ..) in TABLE {
            s += &format!("{a:?}={:?}\n", self.map[a as usize]);
        }
        s
    }

    /// Unknown lines are skipped; a result with a key used twice falls back to the preset.
    fn from_text(s: &str, web: bool) -> Keys {
        let preset = Keys::preset(!s.lines().any(|l| l == "layout=qwerty"), web);
        let mut keys = preset.clone();
        for (name, value) in s.lines().filter_map(|l| l.split_once('=')) {
            let act = TABLE.iter().find(|t| format!("{:?}", t.0) == name);
            let key = BINDABLE.iter().find(|k| format!("{k:?}") == value);
            if let (Some(t), Some(&k)) = (act, key) {
                keys.map[t.0 as usize] = k;
            }
        }
        if keys.unique() { keys } else { preset }
    }

    pub fn load() -> Keys {
        Keys::from_text(&store::read("keys").ok().flatten().unwrap_or_default(), WEB)
    }

    pub fn save(&self) -> Result<(), &'static str> {
        store::write("keys", &self.to_text()).ok_or("Could not save the keys")
    }
}

/// Named text files in the config directory. `read` is Err when a save exists but cannot be read.
#[cfg(not(target_arch = "wasm32"))]
pub mod store {
    use std::path::PathBuf;

    fn path(name: &str) -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
        let base = base.or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join(format!("zombiedefense/{name}.conf")))
    }

    pub fn read(name: &str) -> Result<Option<String>, ()> {
        let Some(p) = path(name) else { return Ok(None) };
        match std::fs::read_to_string(p) {
            Ok(s) => Ok(Some(s)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err(()),
        }
    }

    pub fn write(name: &str, s: &str) -> Option<()> {
        let p = path(name)?;
        std::fs::create_dir_all(p.parent()?).ok()?;
        // Written whole or not at all.
        let tmp = p.with_extension("tmp");
        std::fs::write(&tmp, s).ok()?;
        std::fs::rename(tmp, p).ok()
    }
}

/// localStorage, through the plugin in web/index.html.
#[cfg(target_arch = "wasm32")]
pub mod store {
    #[link(wasm_import_module = "env")]
    extern "C" {
        fn store_read(name: *const u8, name_len: u32, ptr: *mut u8, cap: u32) -> u32;
        fn store_write(name: *const u8, name_len: u32, ptr: *const u8, len: u32) -> u32;
    }

    pub fn read(name: &str) -> Result<Option<String>, ()> {
        let mut buf = vec![0; 16384];
        // SAFETY: the plugin writes at most `cap` bytes into the buffer.
        let n = unsafe { store_read(name.as_ptr(), name.len() as u32, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if n > buf.len() {
            return Err(()); // too long, or storage blocked
        }
        buf.truncate(n);
        String::from_utf8(buf).map(Some).map_err(|_| ())
    }

    pub fn write(name: &str, s: &str) -> Option<()> {
        // SAFETY: the plugin only reads the given lengths.
        (unsafe { store_write(name.as_ptr(), name.len() as u32, s.as_ptr(), s.len() as u32) } == 1).then_some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [(bool, bool); 4] = [(true, false), (true, true), (false, false), (false, true)];

    #[test]
    fn presets_use_no_key_twice() {
        for (azerty, web) in ALL {
            assert!(Keys::preset(azerty, web).unique(), "azerty {azerty} web {web}");
        }
        for (i, t) in TABLE.iter().enumerate() {
            assert_eq!(t.0 as usize, i);
        }
    }

    #[test]
    fn labels_are_what_is_printed() {
        for web in [false, true] {
            let k = Keys::preset(true, web);
            let labels: Vec<String> = [Act::Up, Act::Left, Act::Down, Act::Right, Act::Corridor, Act::Wall, Act::SwitchMap, Act::Slot1].map(|a| k.label(a)).to_vec();
            assert_eq!(labels, ["Z", "Q", "S", "D", "A", "W", "M", "1"]);
        }
        // The web reports positions: the same physical keys under either layout.
        assert_eq!(Keys::preset(true, true).get(Act::Up)[0], K::W);
        assert_eq!(Keys::preset(true, false).get(Act::Up)[0], K::Z);
    }

    #[test]
    fn number_row_without_shift() {
        let k = Keys::preset(true, false);
        for (c, raw, d) in [('&', K::Unknown, K::Key1), ('é', K::Unknown, K::Key2), ('\'', K::Apostrophe, K::Key4), ('-', K::Minus, K::Key6), ('à', K::Unknown, K::Key0)] {
            assert_eq!(k.pressed(vec![raw], &[c]), [d]);
        }
        // Autorepeat sends characters but no new press.
        assert!(k.pressed(vec![], &['&']).is_empty());
        assert_eq!(Keys::preset(false, false).pressed(vec![K::Minus], &['-']), [K::Minus]);
    }

    #[test]
    fn rebinding_warns_swaps_and_persists() {
        let mut k = Keys::preset(true, false);
        assert!(k.bind(Act::Wall, K::A, false).unwrap_err().contains("Corridor"));
        assert_eq!(k.get(Act::Wall)[0], K::W);
        k.bind(Act::Wall, K::A, true).unwrap();
        assert_eq!((k.get(Act::Wall)[0], k.get(Act::Corridor)[0]), (K::A, K::W));
        assert!(k.bind(Act::Wall, K::Up, true).is_err());
        assert!(k.bind(Act::Up, K::Key9, false).is_err());
        assert!(k.unique());
        assert_eq!(Keys::from_text(&k.to_text(), false), k);
        assert_eq!(Keys::from_text("Wall=A\nUp=nonsense\n", false), Keys::preset(true, false), "duplicate key");
        assert!(!Keys::from_text("layout=qwerty\n", false).azerty);
    }
}
