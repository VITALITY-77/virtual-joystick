//! Settings: key bindings, timed actions and hotkeys, stored as TOML.

use crate::keys;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "virtual-joystick.toml";

/// Every control on the virtual pad that can be driven.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Control {
    LeftUp, LeftDown, LeftLeft, LeftRight,
    RightUp, RightDown, RightLeft, RightRight,
    DpadUp, DpadDown, DpadLeft, DpadRight,
    A, B, X, Y,
    Lb, Rb, Lt, Rt,
    Back, Start, L3, R3,
}

impl Control {
    pub const ALL: [Control; 24] = [
        Control::LeftUp, Control::LeftDown, Control::LeftLeft, Control::LeftRight,
        Control::RightUp, Control::RightDown, Control::RightLeft, Control::RightRight,
        Control::DpadUp, Control::DpadDown, Control::DpadLeft, Control::DpadRight,
        Control::A, Control::B, Control::X, Control::Y,
        Control::Lb, Control::Rb, Control::Lt, Control::Rt,
        Control::Back, Control::Start, Control::L3, Control::R3,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Control::LeftUp => "Left stick up",
            Control::LeftDown => "Left stick down",
            Control::LeftLeft => "Left stick left",
            Control::LeftRight => "Left stick right",
            Control::RightUp => "Right stick up",
            Control::RightDown => "Right stick down",
            Control::RightLeft => "Right stick left",
            Control::RightRight => "Right stick right",
            Control::DpadUp => "D-pad up",
            Control::DpadDown => "D-pad down",
            Control::DpadLeft => "D-pad left",
            Control::DpadRight => "D-pad right",
            Control::A => "A",
            Control::B => "B",
            Control::X => "X",
            Control::Y => "Y",
            Control::Lb => "Left bumper (LB)",
            Control::Rb => "Right bumper (RB)",
            Control::Lt => "Left trigger (LT)",
            Control::Rt => "Right trigger (RT)",
            Control::Back => "Back",
            Control::Start => "Start",
            Control::L3 => "Left stick click (L3)",
            Control::R3 => "Right stick click (R3)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Binding {
    /// Key name as produced by `keys::vk_name` ("" = not set yet).
    pub key: String,
    pub control: Control,
}

/// A control pressed on a timer: hold it, release it, wait, repeat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutoAction {
    pub control: Control,
    pub hold_ms: u32,
    pub min_secs: f32,
    pub max_secs: f32,
    pub random: bool,
    pub enabled: bool,
    /// Identity while the app runs, so a countdown follows its action. Not saved.
    #[serde(skip)]
    pub id: u32,
}

impl AutoAction {
    pub fn hold(&self) -> std::time::Duration {
        std::time::Duration::from_millis(self.hold_ms.into())
    }
}

impl Default for AutoAction {
    fn default() -> Self {
        Self { control: Control::A, hold_ms: 80, min_secs: 30.0, max_secs: 90.0, random: true, enabled: true, id: 0 }
    }
}

/// Sanity limits so a damaged or tampered file cannot create thousands of inputs.
pub const MAX_FILE_BYTES: u64 = 64 * 1024;
pub const MAX_ENTRIES: usize = 64;

pub const HOLD_MS: (u32, u32) = (10, 60_000);
pub const SECS: (f32, f32) = (0.05, 86_400.0);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub keyboard_hotkey: String,
    pub automation_hotkey: String,
    /// Called `panic_hotkey` up to 1.1.
    #[serde(alias = "panic_hotkey")]
    pub stop_hotkey: String,
    pub keyboard_on_at_start: bool,
    pub automation_on_at_start: bool,
    pub always_on_top: bool,
    /// Show up as a PS4 controller instead of an Xbox 360 one.
    pub ps4_pad: bool,
    pub bindings: Vec<Binding>,
    pub actions: Vec<AutoAction>,
}

impl Default for Config {
    fn default() -> Self {
        let b = |key: &str, control| Binding { key: key.into(), control };
        Self {
            keyboard_hotkey: "F8".into(),
            automation_hotkey: "F9".into(),
            stop_hotkey: "F10".into(),
            keyboard_on_at_start: true,
            automation_on_at_start: false,
            always_on_top: false,
            ps4_pad: false,
            bindings: vec![
                b("W", Control::LeftUp), b("S", Control::LeftDown),
                b("A", Control::LeftLeft), b("D", Control::LeftRight),
                b("Up", Control::RightUp), b("Down", Control::RightDown),
                b("Left", Control::RightLeft), b("Right", Control::RightRight),
                b("Space", Control::A), b("LShift", Control::B),
                b("Q", Control::X), b("E", Control::Y),
                b("1", Control::Lb), b("3", Control::Rb),
                b("2", Control::Lt), b("4", Control::Rt),
                b("Enter", Control::Start), b("Backspace", Control::Back),
                b("T", Control::DpadUp), b("G", Control::DpadDown),
                b("F", Control::DpadLeft), b("H", Control::DpadRight),
            ],
            actions: Vec::new(),
        }
    }
}

impl Config {
    pub fn pad_name(&self) -> &'static str {
        if self.ps4_pad { "PS4" } else { "Xbox 360" }
    }

    /// Keyboard, automation, stop: the slot order used everywhere.
    pub fn hotkeys(&self) -> [&String; 3] {
        [&self.keyboard_hotkey, &self.automation_hotkey, &self.stop_hotkey]
    }

    /// Default bindings, minus any whose key is currently a hotkey.
    pub fn reset_bindings(&mut self) {
        let mut bindings = Config::default().bindings;
        bindings.retain(|b| !self.hotkeys().contains(&&b.key));
        self.bindings = bindings;
    }

    pub fn add_action(&mut self) {
        let id = self.actions.iter().map(|a| a.id).max().unwrap_or(0) + 1;
        self.actions.push(AutoAction { id, ..AutoAction::default() });
    }

    /// Clamps every value into its valid range. A bad hotkey gets its default; if
    /// that key is taken, all three go back to F8/F9/F10 so Stop always exists.
    pub fn sanitize(&mut self) {
        let defaults = Config::default();
        let slots = [
            (&mut self.keyboard_hotkey, defaults.keyboard_hotkey),
            (&mut self.automation_hotkey, defaults.automation_hotkey),
            (&mut self.stop_hotkey, defaults.stop_hotkey),
        ];
        let mut used: Vec<u32> = Vec::new();
        for (slot, fallback) in slots {
            let vk = keys::vk_from_name(slot)
                .filter(|vk| !used.contains(vk))
                .or_else(|| keys::vk_from_name(&fallback).filter(|vk| !used.contains(vk)));
            match vk {
                Some(vk) => {
                    used.push(vk);
                    *slot = keys::vk_name(vk).unwrap_or_default();
                }
                None => slot.clear(),
            }
        }
        if self.hotkeys().iter().any(|k| k.is_empty()) {
            let d = Config::default();
            self.keyboard_hotkey = d.keyboard_hotkey;
            self.automation_hotkey = d.automation_hotkey;
            self.stop_hotkey = d.stop_hotkey;
        }
        self.bindings.truncate(MAX_ENTRIES);
        self.actions.truncate(MAX_ENTRIES);
        for b in &mut self.bindings {
            b.key = keys::vk_from_name(&b.key).and_then(keys::vk_name).unwrap_or_default();
        }
        for (i, a) in self.actions.iter_mut().enumerate() {
            a.id = i as u32 + 1;
            a.hold_ms = a.hold_ms.clamp(HOLD_MS.0, HOLD_MS.1);
            a.min_secs = if a.min_secs.is_finite() { a.min_secs.clamp(SECS.0, SECS.1) } else { 30.0 };
            a.max_secs = if a.max_secs.is_finite() { a.max_secs.clamp(SECS.0, SECS.1) } else { 90.0 };
            if a.max_secs < a.min_secs {
                a.max_secs = a.min_secs;
            }
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let body = toml::to_string_pretty(self).map_err(io::Error::other)?;
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, format!("# Virtual Joystick settings\n\n{body}"))?;
        fs::rename(&tmp, path).inspect_err(|_| {
            let _ = fs::remove_file(&tmp);
        })
    }
}

pub struct Loaded {
    pub cfg: Config,
    /// Message for the log.
    pub note: String,
    /// The file exists but could not be used.
    pub failed: bool,
    /// False when an unusable file could not be moved aside: saving would destroy it.
    pub can_save: bool,
}

/// Loads settings; never fails. A file that cannot be used is moved aside, so a
/// later save cannot destroy it.
pub fn load(path: &Path) -> Loaded {
    let reason = if fs::metadata(path).is_ok_and(|m| m.len() > MAX_FILE_BYTES) {
        "file is too large".to_string()
    } else {
        match fs::read_to_string(path) {
            // Notepad saves a UTF-8 byte-order mark; the TOML parser must not see it.
            Ok(text) => match toml::from_str::<Config>(text.trim_start_matches('\u{feff}')) {
                Ok(mut cfg) => {
                    cfg.sanitize();
                    let note = format!("Settings loaded from {}", path.display());
                    return Loaded { cfg, note, failed: false, can_save: true };
                }
                Err(e) => e.message().to_string(),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let note = "No settings file yet; using defaults".into();
                return Loaded { cfg: Config::default(), note, failed: false, can_save: true };
            }
            Err(e) => e.to_string(),
        }
    };
    let kept = (0..100)
        .map(|n| path.with_extension(if n == 0 { "toml.bad".into() } else { format!("toml.bad{n}") }))
        .find(|p| !p.exists())
        .filter(|bad| fs::rename(path, bad).is_ok());
    let tail = match &kept {
        Some(bad) => format!("kept as {}", bad.display()),
        None => "changes will not be saved, to protect the file".into(),
    };
    Loaded {
        // The user's own choice is lost, so do not start by turning typing into pad input.
        cfg: Config { keyboard_on_at_start: false, ..Config::default() },
        note: format!("Cannot use the settings file ({reason}); using defaults, {tail}"),
        failed: true,
        can_save: kept.is_some(),
    }
}

/// Next to the executable, so the app stays portable.
pub fn default_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join(FILE_NAME)))
        .unwrap_or_else(|| PathBuf::from(FILE_NAME))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_survive_sanitize_and_round_trip() {
        let mut c = Config::default();
        let before = c.clone();
        c.sanitize();
        assert_eq!(c, before);
        let text = toml::to_string_pretty(&c).unwrap();
        assert_eq!(toml::from_str::<Config>(&text).unwrap(), c);
    }

    #[test]
    fn a_settings_file_from_1_1_keeps_every_value() {
        // A real file: written by 1.1.0, then shortened by hand to the settings that matter.
        let text = "# Virtual Joystick settings\n\nkeyboard_on_at_start = false\nps4_pad = true\n\n[[actions]]\n\
                    control = \"RightRight\"\nhold_ms = 3770\nmin_secs = 240.0\nmax_secs = 240.0\nrandom = false\nenabled = true\n";
        let mut c: Config = toml::from_str(text).unwrap();
        c.sanitize();
        let turn = AutoAction { control: Control::RightRight, hold_ms: 3770, min_secs: 240.0, max_secs: 240.0, random: false, enabled: true, id: 1 };
        assert_eq!(c, Config { keyboard_on_at_start: false, ps4_pad: true, actions: vec![turn], ..Config::default() });
    }

    #[test]
    fn sanitize_repairs_bad_values() {
        let mut c = Config {
            keyboard_hotkey: "F9".into(),
            automation_hotkey: "F9".into(),
            stop_hotkey: "bogus".into(),
            actions: vec![AutoAction { hold_ms: 0, min_secs: 500.0, max_secs: 1.0, ..Default::default() }],
            ..Config::default()
        };
        c.sanitize();
        // F9 twice cannot be repaired one by one: all three go back to defaults.
        assert_eq!(c.hotkeys(), ["F8", "F9", "F10"]);
        assert_eq!(c.stop_hotkey, "F10");
        let a = &c.actions[0];
        assert!(a.hold_ms >= HOLD_MS.0 && a.max_secs >= a.min_secs);
    }

    #[test]
    fn stop_hotkey_is_never_left_empty() {
        let mut c = Config { keyboard_hotkey: "F10".into(), stop_hotkey: "F10".into(), ..Config::default() };
        c.sanitize();
        assert_eq!(c.hotkeys(), ["F8", "F9", "F10"]);
    }

    #[test]
    fn reset_never_binds_a_hotkey() {
        let mut c = Config { stop_hotkey: "Q".into(), ..Config::default() };
        c.reset_bindings();
        assert!(c.bindings.iter().all(|b| b.key != "Q"));
        assert_eq!(c.bindings.len(), Config::default().bindings.len() - 1);
    }

    #[test]
    fn unusable_files_survive_the_next_save() {
        let mut utf16 = vec![0xFF, 0xFE];
        utf16.extend("always_on_top = true".encode_utf16().flat_map(u16::to_le_bytes));
        let big = vec![b'#'; MAX_FILE_BYTES as usize + 1];
        for (name, bytes) in [("utf16", utf16), ("big", big), ("toml", b"nope = = 1".to_vec())] {
            let dir = std::env::temp_dir().join(format!("vj-test-{}-{name}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            let p = dir.join(FILE_NAME);
            fs::write(&p, &bytes).unwrap();
            let l = load(&p);
            assert!(l.failed && l.can_save && !l.cfg.keyboard_on_at_start);
            l.cfg.save(&p).unwrap();
            assert!(!load(&p).failed);
            let kept = fs::read(p.with_extension("toml.bad")).unwrap();
            fs::remove_dir_all(&dir).unwrap();
            assert_eq!(kept, bytes, "{name}");
        }
    }
}
