//! Key names <-> Windows virtual-key codes, used for bindings and hotkeys.

pub const ESC: u32 = 0x1B;

const NAMED: &[(&str, u32)] = &[
    ("Space", 0x20), ("Enter", 0x0D), ("Tab", 0x09), ("Esc", 0x1B), ("Backspace", 0x08),
    ("Up", 0x26), ("Down", 0x28), ("Left", 0x25), ("Right", 0x27),
    ("Insert", 0x2D), ("Delete", 0x2E), ("Home", 0x24), ("End", 0x23),
    ("PageUp", 0x21), ("PageDown", 0x22),
    ("LShift", 0xA0), ("RShift", 0xA1), ("LCtrl", 0xA2), ("RCtrl", 0xA3),
    ("LAlt", 0xA4), ("RAlt", 0xA5), ("CapsLock", 0x14),
    (";", 0xBA), ("=", 0xBB), (",", 0xBC), ("-", 0xBD), (".", 0xBE), ("/", 0xBF),
    ("`", 0xC0), ("[", 0xDB), ("\\", 0xDC), ("]", 0xDD), ("'", 0xDE),
    ("Num*", 0x6A), ("Num+", 0x6B), ("Num-", 0x6D), ("Num.", 0x6E), ("Num/", 0x6F),
];

/// Display/storage name for a virtual-key code, if it is one we support.
pub fn vk_name(vk: u32) -> Option<String> {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => Some(char::from(vk as u8).to_string()),
        0x70..=0x87 => Some(format!("F{}", vk - 0x6F)),
        0x60..=0x69 => Some(format!("Num{}", vk - 0x60)),
        _ => NAMED.iter().find(|(_, v)| *v == vk).map(|(n, _)| (*n).to_string()),
    }
}

/// Parses a name (case-insensitive) back to a virtual-key code.
pub fn vk_from_name(name: &str) -> Option<u32> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    (0x08..=0x87u32)
        .chain(0xA0..=0xDE)
        .find(|&vk| vk_name(vk).is_some_and(|n| n.eq_ignore_ascii_case(name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for vk in (0x08..=0x87u32).chain(0xA0..=0xDE) {
            if let Some(name) = vk_name(vk) {
                assert_eq!(vk_from_name(&name), Some(vk), "{name}");
            }
        }
        assert_eq!(vk_from_name("f8"), Some(0x77));
        assert_eq!(vk_from_name("w"), Some(0x57));
        assert_eq!(vk_from_name("nope"), None);
        assert_eq!(vk_from_name(""), None);
    }
}
