//! Keys are physical positions named after the US layout, as on macOS: 'alt-q' is the same key in every keyboard layout

use std::collections::HashMap;

/// (name, scan code). Scan codes of extended keys have the 0xE0 prefix
const KEYS: &[(&str, u16)] = &[
    ("sectionSign", 0x56),
    ("0", 0x0B), ("1", 0x02), ("2", 0x03), ("3", 0x04), ("4", 0x05),
    ("5", 0x06), ("6", 0x07), ("7", 0x08), ("8", 0x09), ("9", 0x0A),
    ("minus", 0x0C), ("equal", 0x0D),
    ("q", 0x10), ("w", 0x11), ("e", 0x12), ("r", 0x13), ("t", 0x14),
    ("y", 0x15), ("u", 0x16), ("i", 0x17), ("o", 0x18), ("p", 0x19),
    ("leftSquareBracket", 0x1A), ("rightSquareBracket", 0x1B), ("backslash", 0x2B),
    ("a", 0x1E), ("s", 0x1F), ("d", 0x20), ("f", 0x21), ("g", 0x22),
    ("h", 0x23), ("j", 0x24), ("k", 0x25), ("l", 0x26), ("semicolon", 0x27), ("quote", 0x28),
    ("z", 0x2C), ("x", 0x2D), ("c", 0x2E), ("v", 0x2F), ("b", 0x30),
    ("n", 0x31), ("m", 0x32), ("comma", 0x33), ("period", 0x34), ("slash", 0x35),
    ("keypad0", 0x52), ("keypad1", 0x4F), ("keypad2", 0x50), ("keypad3", 0x51), ("keypad4", 0x4B),
    ("keypad5", 0x4C), ("keypad6", 0x4D), ("keypad7", 0x47), ("keypad8", 0x48), ("keypad9", 0x49),
    ("keypadClear", 0xE045), ("keypadDecimalMark", 0x53), ("keypadDivide", 0xE035), ("keypadEnter", 0xE01C),
    ("keypadEqual", 0x59), ("keypadMinus", 0x4A), ("keypadMultiply", 0x37), ("keypadPlus", 0x4E),
    ("pageUp", 0xE049), ("pageDown", 0xE051), ("home", 0xE047), ("end", 0xE04F), ("forwardDelete", 0xE053),
    ("f1", 0x3B), ("f2", 0x3C), ("f3", 0x3D), ("f4", 0x3E), ("f5", 0x3F), ("f6", 0x40), ("f7", 0x41),
    ("f8", 0x42), ("f9", 0x43), ("f10", 0x44), ("f11", 0x57), ("f12", 0x58), ("f13", 0x64), ("f14", 0x65),
    ("f15", 0x66), ("f16", 0x67), ("f17", 0x68), ("f18", 0x69), ("f19", 0x6A), ("f20", 0x6B),
    ("backtick", 0x29), ("space", 0x39), ("enter", 0x1C), ("esc", 0x01), ("backspace", 0x0E), ("tab", 0x0F),
    ("left", 0xE04B), ("down", 0xE050), ("up", 0xE048), ("right", 0xE04D),
];

/// (notation in the layout, the physical key)
const DVORAK: &[(&str, &str)] = &[
    ("leftSquareBracket", "minus"), ("rightSquareBracket", "equal"),
    ("quote", "q"), ("comma", "w"), ("period", "e"), ("p", "r"), ("y", "t"), ("f", "y"), ("g", "u"), ("c", "i"),
    ("r", "o"), ("l", "p"), ("slash", "leftSquareBracket"), ("equal", "rightSquareBracket"),
    ("o", "s"), ("e", "d"), ("u", "f"), ("i", "g"), ("d", "h"), ("h", "j"), ("t", "k"), ("n", "l"),
    ("s", "semicolon"), ("minus", "quote"),
    ("semicolon", "z"), ("q", "x"), ("j", "c"), ("k", "v"), ("x", "b"), ("b", "n"), ("w", "comma"),
    ("v", "period"), ("z", "slash"),
];
const COLEMAK: &[(&str, &str)] = &[
    ("f", "e"), ("p", "r"), ("g", "t"), ("j", "y"), ("l", "u"), ("u", "i"), ("y", "o"), ("semicolon", "p"),
    ("r", "s"), ("s", "d"), ("t", "f"), ("d", "g"), ("n", "j"), ("e", "k"), ("i", "l"), ("o", "semicolon"),
    ("k", "n"),
];

/// Always one of the names in KEYS
pub type Key = &'static str;

pub fn key(name: &str) -> Option<Key> {
    KEYS.iter().find(|x| x.0 == name).map(|x| x.0)
}

pub fn scan_code(key: Key) -> u16 {
    KEYS.iter().find(|x| x.0 == key).map_or(0, |x| x.1)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Preset {
    #[default]
    Qwerty,
    Dvorak,
    Colemak,
}

pub const PRESETS: &[(&str, Preset)] =
    &[("qwerty", Preset::Qwerty), ("dvorak", Preset::Dvorak), ("colemak", Preset::Colemak)];

/// Key notation -> key
pub fn preset_map(preset: Preset) -> HashMap<String, Key> {
    let overrides = match preset {
        Preset::Qwerty => &[],
        Preset::Dvorak => DVORAK,
        Preset::Colemak => COLEMAK,
    };
    let base = KEYS.iter().map(|x| (x.0.to_string(), x.0));
    base.chain(overrides.iter().map(|x| (x.0.to_string(), x.1))).collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers(pub u8);

impl Modifiers {
    pub const ALT: u8 = 1;
    pub const CTRL: u8 = 2;
    /// The Windows key
    pub const CMD: u8 = 4;
    pub const SHIFT: u8 = 8;
    /// In the canonical order
    const NAMES: [(&'static str, u8); 4] =
        [("alt", Self::ALT), ("ctrl", Self::CTRL), ("cmd", Self::CMD), ("shift", Self::SHIFT)];

    pub fn parse(s: &str) -> Option<u8> {
        // 'win' is the natural name on Windows. 'cmd' keeps the configs portable
        let s = if s == "win" { "cmd" } else { s };
        Self::NAMES.iter().find(|x| x.0 == s).map(|x| x.1)
    }

    pub fn describe(self, key: Key) -> String {
        let names = Self::NAMES.iter().filter(|x| self.0 & x.1 != 0).map(|x| x.0);
        names.chain([key]).collect::<Vec<_>>().join("-")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_unique_and_presets_are_valid() {
        let codes: std::collections::HashSet<_> = KEYS.iter().map(|x| x.1).collect();
        assert_eq!(codes.len(), KEYS.len());
        for (from, to) in DVORAK.iter().chain(COLEMAK) {
            assert!(key(from).is_some() && key(to).is_some(), "{from} {to}");
        }
        assert_eq!(preset_map(Preset::Dvorak)["quote"], "q");
        assert_eq!(preset_map(Preset::Colemak)["f"], "e");
    }
}
