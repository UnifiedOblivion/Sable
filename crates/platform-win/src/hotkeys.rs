//! Unified keyboard shortcuts for Sable: canonical parsing/formatting, persisted
//! `HotkeyPrefs`, duplicate validation, `RegisterHotKey` registration with graceful
//! coexistence fallback, and routing metadata for modifier-only chords.

use serde::{Deserialize, Serialize};
use std::fmt;
use windows::{
    core::Result,
    Win32::{
        Foundation::{ERROR_HOTKEY_ALREADY_REGISTERED, E_INVALIDARG},
        UI::Input::KeyboardAndMouse::{
            RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL,
            MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
        },
    },
};

/// Generic modifier bits in `Shortcut::mods` (low nibble).
pub const SC_CTRL: u8 = 1 << 0;
pub const SC_WIN: u8 = 1 << 1;
pub const SC_ALT: u8 = 1 << 2;
pub const SC_SHIFT: u8 = 1 << 3;
/// Right-side-specific modifier bits in `Shortcut::mods` (high nibble, modifier-only chords).
pub const SC_RCTRL: u8 = 1 << 4;
pub const SC_RWIN: u8 = 1 << 5;
pub const SC_RALT: u8 = 1 << 6;
pub const SC_RSHIFT: u8 = 1 << 7;

/// Global actions. Append new ones to preserve existing WM_HOTKEY identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HotkeyAction {
    Search,
    Shelf,
    Dictate,
    Ask,
    CaptureOcr,
    CaptureScreen,
    CaptureRegion,
    RecordRegion,
    RecordScreen,
    Edit,
    Circle,
    /// Bring the keyboard to the Dock, the Notch and the Side Notch.
    Reach,
}

impl HotkeyAction {
    pub const ALL: [Self; 12] = [
        Self::Search,
        Self::Shelf,
        Self::Dictate,
        Self::Ask,
        Self::CaptureOcr,
        Self::CaptureScreen,
        Self::CaptureRegion,
        Self::RecordRegion,
        Self::RecordScreen,
        Self::Edit,
        Self::Circle,
        Self::Reach,
    ];

    pub const fn id(self) -> i32 {
        self as i32 + 1
    }

    pub fn from_id(id: usize) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.id() as usize == id)
    }

    pub const fn key_name(self) -> &'static str {
        match self {
            Self::Search => "search",
            Self::Shelf => "shelf",
            Self::Dictate => "dictate",
            Self::Ask => "ask",
            Self::Edit => "edit",
            Self::CaptureOcr => "capture_ocr",
            Self::CaptureScreen => "capture_screen",
            Self::CaptureRegion => "capture_region",
            Self::RecordRegion => "record_region",
            Self::RecordScreen => "record_screen",
            Self::Circle => "circle",
            Self::Reach => "reach",
        }
    }

    pub fn from_key_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.key_name() == name)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Search => "Search",
            Self::Shelf => "Notch Shelf",
            Self::Dictate => "Voice Dictate",
            Self::Ask => "Voice Ask",
            Self::Edit => "Edit selection",
            Self::CaptureOcr => "Capture Text (OCR)",
            Self::CaptureScreen => "Capture Screen",
            Self::CaptureRegion => "Capture Region",
            Self::RecordRegion => "Record Region",
            Self::RecordScreen => "Record Screen",
            Self::Circle => "Circle a reference",
            Self::Reach => "Dock and Notch",
        }
    }

    /// Flagship single-app muscle-memory default shortcut.
    pub const fn default_shortcut(self) -> &'static str {
        match self {
            Self::Search => "Alt+Space",
            Self::Shelf => "Alt+`",
            Self::Dictate => "Ctrl+Win",
            Self::Ask => "Ctrl+Win+Shift",
            Self::Edit => "Ctrl+Alt+E",
            Self::CaptureOcr => "Ctrl+Shift+2",
            Self::CaptureScreen => "Ctrl+Shift+3",
            Self::CaptureRegion => "Ctrl+Shift+4",
            Self::RecordRegion => "Ctrl+Shift+5",
            Self::RecordScreen => "Ctrl+Shift+6",
            Self::Circle => "Ctrl+Shift+1",
            Self::Reach => "Alt+Shift+`",
        }
    }

    /// Secondary shortcuts tried ONLY if Windows reports `ERROR_HOTKEY_ALREADY_REGISTERED`
    /// because a standalone app currently holds the primary chord.
    pub const fn fallbacks(self) -> &'static [&'static str] {
        match self {
            Self::Search => &["Ctrl+Alt+Space", "Ctrl+Shift+Space"],
            Self::Shelf => &["Ctrl+Alt+`", "Ctrl+Shift+`"],
            Self::Dictate => &["Ctrl+Alt+D"],
            Self::Ask => &["Ctrl+Alt+A"],
            Self::Edit => &["Ctrl+Alt+Shift+E"],
            Self::CaptureOcr => &["Ctrl+Alt+2"],
            Self::CaptureScreen => &["Ctrl+Alt+3"],
            Self::CaptureRegion => &["Ctrl+Alt+4"],
            Self::RecordRegion => &["Ctrl+Alt+5"],
            Self::RecordScreen => &["Ctrl+Alt+6"],
            Self::Circle => &["Ctrl+Alt+1"],
            Self::Reach => &["Ctrl+Alt+Shift+`", "Ctrl+Alt+F6"],
        }
    }

    /// Primary followed by fallbacks, in try order.
    pub const fn defaults(self) -> &'static [&'static str] {
        match self {
            Self::Search => &["Alt+Space", "Ctrl+Alt+Space", "Ctrl+Shift+Space"],
            Self::Shelf => &["Alt+`", "Ctrl+Alt+`", "Ctrl+Shift+`"],
            Self::Dictate => &["Ctrl+Win"],
            Self::Ask => &["Ctrl+Win+Shift"],
            Self::Edit => &["Ctrl+Alt+E", "Ctrl+Alt+Shift+E"],
            Self::CaptureOcr => &["Ctrl+Shift+2", "Ctrl+Alt+2"],
            Self::CaptureScreen => &["Ctrl+Shift+3", "Ctrl+Alt+3"],
            Self::CaptureRegion => &["Ctrl+Shift+4", "Ctrl+Alt+4"],
            Self::RecordRegion => &["Ctrl+Shift+5", "Ctrl+Alt+5"],
            Self::RecordScreen => &["Ctrl+Shift+6", "Ctrl+Alt+6"],
            Self::Circle => &["Ctrl+Shift+1", "Ctrl+Alt+1"],
            Self::Reach => &["Alt+Shift+`", "Ctrl+Alt+Shift+`", "Ctrl+Alt+F6"],
        }
    }
}

/// A parsed keyboard shortcut, either a standard `RegisterHotKey` chord (`vk != 0`)
/// or a modifier-only chord (`vk == 0`) routed through the lightweight `WH_KEYBOARD_LL` engine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub mods: u8,
    pub vk: u16,
}

const NAMED_KEYS: &[(u16, &str)] = &[
    (0x20, "Space"),
    (0xC0, "`"),
    (0x2C, "PrintScreen"),
    (0x0D, "Enter"),
    (0x09, "Tab"),
    (0x08, "Backspace"),
    (0x2D, "Insert"),
    (0x2E, "Delete"),
    (0x24, "Home"),
    (0x23, "End"),
    (0x21, "PageUp"),
    (0x22, "PageDown"),
    (0x25, "Left"),
    (0x26, "Up"),
    (0x27, "Right"),
    (0x28, "Down"),
    (0x13, "Pause"),
    (0x91, "ScrollLock"),
    (0x14, "CapsLock"),
    (0x5D, "Menu"),
    (0xBD, "-"),
    (0xBB, "="),
    (0xDB, "["),
    (0xDD, "]"),
    (0xDC, "\\"),
    (0xBA, ";"),
    (0xDE, "'"),
    (0xBC, ","),
    (0xBE, "."),
    (0xBF, "/"),
];

/// Whether `vk` is a bindable non-modifier key (never Escape, never a modifier).
pub fn is_bindable_vk(vk: u32) -> bool {
    if vk == 0 || vk == 0x1B || vk > u16::MAX as u32 {
        return false;
    }
    let vk16 = vk as u16;
    matches!(vk16, 0x30..=0x39 | 0x41..=0x5A | 0x60..=0x69 | 0x70..=0x87)
        || NAMED_KEYS.iter().any(|&(v, _)| v == vk16)
}

/// Keys safe to bind without any modifier (function keys and special hardware keys).
pub fn is_standalone_vk(vk: u16) -> bool {
    matches!(vk, 0x70..=0x87 | 0x2C | 0x13 | 0x91 | 0x2D)
}

pub fn vk_name(vk: u16) -> Option<String> {
    if let Some((_, name)) = NAMED_KEYS.iter().find(|&&(v, _)| v == vk) {
        return Some((*name).to_owned());
    }
    match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(vk as u32).map(String::from),
        0x70..=0x87 => Some(format!("F{}", vk - 0x6F)),
        0x60..=0x69 => Some(format!("Num{}", vk - 0x60)),
        _ => None,
    }
}

pub fn vk_from_name(raw: &str) -> Option<u16> {
    let part = raw.trim();
    if part.is_empty() {
        return None;
    }
    if let Some((v, _)) = NAMED_KEYS
        .iter()
        .find(|(_, name)| name.eq_ignore_ascii_case(part))
    {
        return Some(*v);
    }
    let up = part.to_ascii_uppercase();
    match up.as_str() {
        "GRAVE" | "BACKQUOTE" | "TILDE" | "OEM3" | "OEM_3" => return Some(0xC0),
        "PRTSC" | "PRTSCN" | "SNAPSHOT" => return Some(0x2C),
        "RETURN" => return Some(0x0D),
        "DEL" => return Some(0x2E),
        "INS" => return Some(0x2D),
        "PGUP" => return Some(0x21),
        "PGDN" => return Some(0x22),
        "MINUS" => return Some(0xBD),
        "EQUALS" | "EQUAL" => return Some(0xBB),
        "COMMA" => return Some(0xBC),
        "PERIOD" | "DOT" => return Some(0xBE),
        "SLASH" => return Some(0xBF),
        "SEMICOLON" => return Some(0xBA),
        "QUOTE" | "APOSTROPHE" => return Some(0xDE),
        "BACKSLASH" => return Some(0xDC),
        _ => {}
    }
    if up.len() == 1 {
        let b = up.as_bytes()[0];
        if b.is_ascii_uppercase() || b.is_ascii_digit() {
            return Some(b as u16);
        }
    }
    if let Some(num) = up.strip_prefix('F').and_then(|d| d.parse::<u16>().ok()) {
        if (1..=24).contains(&num) {
            return Some(0x6F + num);
        }
    }
    if let Some(num) = up.strip_prefix("NUM").and_then(|d| d.parse::<u16>().ok()) {
        if num <= 9 {
            return Some(0x60 + num);
        }
    }
    None
}

impl Shortcut {
    pub const fn is_modifier_only(self) -> bool {
        self.vk == 0
    }

    /// Number of distinct modifier families (Ctrl, Win, Alt, Shift) present.
    pub const fn mod_count(self) -> u32 {
        ((self.mods & 0x0f) | (self.mods >> 4)).count_ones()
    }

    /// Whether releasing this chord needs an unassigned VK mask so Win/Alt never
    /// pops the Start menu or focuses an application menu bar.
    pub const fn needs_mask(self) -> bool {
        (self.mods & (SC_WIN | SC_ALT | SC_RWIN | SC_RALT)) != 0
    }

    /// Whether this shortcut is safe and complete to bind globally.
    pub fn is_valid(self) -> bool {
        // Never allow both generic and right-specific bits for the same modifier family.
        if (self.mods & 0x0f) & (self.mods >> 4) != 0 {
            return false;
        }
        if self.vk == 0 {
            let count = self.mod_count();
            // Either 2+ distinct modifiers (Ctrl+Win, Ctrl+Win+Shift, ...) OR a single right-side modifier (RightCtrl).
            count >= 2 || (count == 1 && (self.mods & 0x0f) == 0 && (self.mods >> 4) != 0)
        } else {
            is_bindable_vk(self.vk as u32) && (self.mods != 0 || is_standalone_vk(self.vk))
        }
    }

    /// Parse a canonical or user-written shortcut string (`"Alt+Space"`, `"Alt+Grave"`,
    /// `"Ctrl+Win"`, `"Ctrl+Win+Shift"`, `"RightCtrl"`, `"Ctrl+Shift+4"`).
    pub fn parse(s: &str) -> Option<Self> {
        let mut mods = 0u8;
        let mut vk = 0u16;
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return None;
        }
        for raw_part in trimmed.split('+') {
            let part = raw_part.trim();
            if part.is_empty() {
                return None;
            }
            let add_mod = |m: &mut u8, bit: u8, conflict: u8| -> Option<()> {
                if (*m & (bit | conflict)) != 0 {
                    None
                } else {
                    *m |= bit;
                    Some(())
                }
            };
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => add_mod(&mut mods, SC_CTRL, SC_RCTRL)?,
                "win" | "super" | "meta" => add_mod(&mut mods, SC_WIN, SC_RWIN)?,
                "alt" => add_mod(&mut mods, SC_ALT, SC_RALT)?,
                "shift" => add_mod(&mut mods, SC_SHIFT, SC_RSHIFT)?,
                "rightctrl" | "rctrl" => add_mod(&mut mods, SC_RCTRL, SC_CTRL)?,
                "rightwin" | "rwin" => add_mod(&mut mods, SC_RWIN, SC_WIN)?,
                "rightalt" | "ralt" => add_mod(&mut mods, SC_RALT, SC_ALT)?,
                "rightshift" | "rshift" => add_mod(&mut mods, SC_RSHIFT, SC_SHIFT)?,
                _ => {
                    if vk != 0 {
                        return None;
                    }
                    vk = vk_from_name(part)?;
                }
            }
        }
        // Standard shortcuts register through Win32 RegisterHotKey, which is side-agnostic.
        if vk != 0 {
            mods = (mods & 0x0f) | (mods >> 4);
        }
        let sc = Self { mods, vk };
        sc.is_valid().then_some(sc)
    }

    /// Format a partial or complete shortcut in canonical `Ctrl, Win, Alt, Shift, Key` order.
    pub fn format_partial(self) -> String {
        let mut parts: Vec<String> = Vec::with_capacity(5);
        for (generic, right, gname, rname) in [
            (SC_CTRL, SC_RCTRL, "Ctrl", "RightCtrl"),
            (SC_WIN, SC_RWIN, "Win", "RightWin"),
            (SC_ALT, SC_RALT, "Alt", "RightAlt"),
            (SC_SHIFT, SC_RSHIFT, "Shift", "RightShift"),
        ] {
            if self.mods & generic != 0 {
                parts.push(gname.to_owned());
            } else if self.mods & right != 0 {
                parts.push(rname.to_owned());
            }
        }
        if self.vk != 0 {
            if let Some(name) = vk_name(self.vk) {
                parts.push(name);
            }
        }
        parts.join("+")
    }

    /// Win32 `RegisterHotKey` arguments for standard (non-modifier-only) shortcuts.
    pub fn win32_modifiers(self) -> Option<(HOT_KEY_MODIFIERS, u32)> {
        if self.vk == 0 || !self.is_valid() {
            return None;
        }
        let mut m = HOT_KEY_MODIFIERS(0);
        let all = (self.mods & 0x0f) | (self.mods >> 4);
        if all & SC_CTRL != 0 {
            m |= MOD_CONTROL;
        }
        if all & SC_WIN != 0 {
            m |= MOD_WIN;
        }
        if all & SC_ALT != 0 {
            m |= MOD_ALT;
        }
        if all & SC_SHIFT != 0 {
            m |= MOD_SHIFT;
        }
        Some((m, self.vk as u32))
    }

    /// Pack into 24 bits for lock-free `PostThreadMessageW` transport.
    pub const fn pack(self) -> usize {
        ((self.mods as usize) << 16) | (self.vk as usize)
    }

    pub const fn unpack(raw: usize) -> Self {
        Self {
            mods: ((raw >> 16) & 0xff) as u8,
            vk: (raw & 0xffff) as u16,
        }
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.format_partial())
    }
}

/// Legacy helper returning `(HOT_KEY_MODIFIERS, vk)` for standard `RegisterHotKey` shortcuts.
pub fn parse_hotkey(name: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    Shortcut::parse(name)?.win32_modifiers()
}

/// Persisted shortcut map stored inside `Preferences` (`state.json`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct HotkeyPrefs {
    pub search: String,
    pub shelf: String,
    pub dictate: String,
    pub ask: String,
    pub edit: String,
    pub capture_ocr: String,
    pub capture_screen: String,
    pub capture_region: String,
    pub record_region: String,
    pub record_screen: String,
    pub circle: String,
    pub reach: String,
}

impl Default for HotkeyPrefs {
    fn default() -> Self {
        use HotkeyAction::*;
        Self {
            search: Search.default_shortcut().into(),
            shelf: Shelf.default_shortcut().into(),
            dictate: Dictate.default_shortcut().into(),
            ask: Ask.default_shortcut().into(),
            edit: Edit.default_shortcut().into(),
            capture_ocr: CaptureOcr.default_shortcut().into(),
            capture_screen: CaptureScreen.default_shortcut().into(),
            capture_region: CaptureRegion.default_shortcut().into(),
            record_region: RecordRegion.default_shortcut().into(),
            record_screen: RecordScreen.default_shortcut().into(),
            circle: Circle.default_shortcut().into(),
            reach: Reach.default_shortcut().into(),
        }
    }
}

impl HotkeyPrefs {
    pub fn get(&self, action: HotkeyAction) -> &str {
        match action {
            HotkeyAction::Search => &self.search,
            HotkeyAction::Shelf => &self.shelf,
            HotkeyAction::Dictate => &self.dictate,
            HotkeyAction::Ask => &self.ask,
            HotkeyAction::Edit => &self.edit,
            HotkeyAction::CaptureOcr => &self.capture_ocr,
            HotkeyAction::CaptureScreen => &self.capture_screen,
            HotkeyAction::CaptureRegion => &self.capture_region,
            HotkeyAction::RecordRegion => &self.record_region,
            HotkeyAction::RecordScreen => &self.record_screen,
            HotkeyAction::Circle => &self.circle,
            HotkeyAction::Reach => &self.reach,
        }
    }

    pub fn set(&mut self, action: HotkeyAction, value: String) {
        match action {
            HotkeyAction::Search => self.search = value,
            HotkeyAction::Shelf => self.shelf = value,
            HotkeyAction::Dictate => self.dictate = value,
            HotkeyAction::Ask => self.ask = value,
            HotkeyAction::Edit => self.edit = value,
            HotkeyAction::CaptureOcr => self.capture_ocr = value,
            HotkeyAction::CaptureScreen => self.capture_screen = value,
            HotkeyAction::CaptureRegion => self.capture_region = value,
            HotkeyAction::RecordRegion => self.record_region = value,
            HotkeyAction::RecordScreen => self.record_screen = value,
            HotkeyAction::Circle => self.circle = value,
            HotkeyAction::Reach => self.reach = value,
        }
    }

    /// Find whether another Sable action already uses `shortcut`.
    pub fn find_duplicate(&self, target: HotkeyAction, shortcut: Shortcut) -> Option<HotkeyAction> {
        HotkeyAction::ALL
            .into_iter()
            .find(|&a| a != target && Shortcut::parse(self.get(a)) == Some(shortcut))
    }

    /// Strict validation used for Settings patches: every entry must be valid and unique.
    pub fn validate(&self) -> std::result::Result<Self, String> {
        let mut out = Self::default();
        let mut seen: Vec<(HotkeyAction, Shortcut)> = Vec::with_capacity(HotkeyAction::ALL.len());
        for action in HotkeyAction::ALL {
            let raw = self.get(action);
            let sc = Shortcut::parse(raw)
                .ok_or_else(|| format!("Invalid shortcut for {}: {raw}", action.label()))?;
            if let Some((other, _)) = seen.iter().find(|(_, prev)| *prev == sc) {
                return Err(format!("{sc} is already assigned to {}", other.label()));
            }
            seen.push((action, sc));
            out.set(action, sc.to_string());
        }
        Ok(out)
    }

    /// Lenient normalization used when restoring `state.json`: canonicalizes valid unique
    /// entries and restores defaults (or unused fallbacks) for corrupt or duplicate ones.
    pub fn sanitized(&self) -> Self {
        let mut out = Self::default();
        let mut used: Vec<Shortcut> = Vec::with_capacity(HotkeyAction::ALL.len());
        for action in HotkeyAction::ALL {
            let picked = Shortcut::parse(self.get(action))
                .filter(|sc| !used.contains(sc))
                .or_else(|| {
                    action
                        .defaults()
                        .iter()
                        .filter_map(|s| Shortcut::parse(s))
                        .find(|sc| !used.contains(sc))
                })
                .or_else(|| Shortcut::parse(action.default_shortcut()));
            if let Some(sc) = picked {
                used.push(sc);
                out.set(action, sc.to_string());
            }
        }
        out
    }
}

/// Live registration status for one action, safe to send to Settings UI.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ActionStatus {
    pub configured: String,
    pub active: String,
    pub fallback: bool,
    pub chord: bool,
}

/// Live global shortcut registrations owned by the UI thread.
#[derive(Default)]
pub struct Hotkey {
    /// The active shortcut that opens Search.
    pub name: String,
    /// Primary/fallback shortcuts another app currently holds.
    pub conflicts: Vec<String>,
    /// Every action that got an active shortcut (RegisterHotKey or Chord Engine).
    pub bound: Vec<(HotkeyAction, String)>,
    /// Win32 `RegisterHotKey` ids actually registered on this thread (released on Drop).
    registered_ids: Vec<i32>,
    /// Modifier-only bindings routed through the `WH_KEYBOARD_LL` chord engine.
    pub chords: Vec<(HotkeyAction, Shortcut)>,
    /// Active parsed shortcut for every bound action.
    pub active_shortcuts: Vec<(HotkeyAction, Shortcut)>,
    /// Per-action status for Settings UI.
    pub statuses: Vec<(HotkeyAction, ActionStatus)>,
}

impl Drop for Hotkey {
    fn drop(&mut self) {
        for &id in &self.registered_ids {
            unsafe {
                let _ = UnregisterHotKey(None, id);
            }
        }
    }
}

impl Hotkey {
    /// Register the flagship default shortcuts (falling back cleanly if a standalone app
    /// currently holds a `RegisterHotKey` chord). Search must bind one shortcut.
    pub fn register() -> Result<Self> {
        Self::register_prefs(&HotkeyPrefs::default(), true)
    }

    /// Register shortcuts from `prefs`. Standard chords use `RegisterHotKey` (with graceful
    /// fallback if `ERROR_HOTKEY_ALREADY_REGISTERED`); modifier-only chords route through
    /// the lightweight `WH_KEYBOARD_LL` chord engine.
    pub fn register_prefs(prefs: &HotkeyPrefs, require_search: bool) -> Result<Self> {
        let prefs = prefs.sanitized();
        let mut keys = Self::default();
        let override_key = std::env::var("SABLE_HOTKEY")
            .ok()
            .or_else(|| std::env::var("OBSIDIAN_HOTKEY").ok());

        // Resolve every action's configured primary first so fallbacks never steal another action's primary.
        let mut primaries: Vec<(HotkeyAction, Shortcut, String)> =
            Vec::with_capacity(HotkeyAction::ALL.len());
        for action in HotkeyAction::ALL {
            let raw = if action == HotkeyAction::Search {
                override_key.as_deref().unwrap_or_else(|| prefs.get(action))
            } else {
                prefs.get(action)
            };
            let Some(sc) = Shortcut::parse(raw) else {
                return Err(windows::core::Error::new(
                    E_INVALIDARG,
                    "Invalid SABLE_HOTKEY",
                ));
            };
            primaries.push((action, sc, sc.to_string()));
        }

        let mut used: Vec<Shortcut> = Vec::with_capacity(HotkeyAction::ALL.len());

        for (action, primary, primary_str) in &primaries {
            if primary.is_modifier_only() {
                keys.chords.push((*action, *primary));
                keys.bound.push((*action, primary_str.clone()));
                keys.active_shortcuts.push((*action, *primary));
                keys.statuses.push((
                    *action,
                    ActionStatus {
                        configured: primary_str.clone(),
                        active: primary_str.clone(),
                        fallback: false,
                        chord: true,
                    },
                ));
                used.push(*primary);
                continue;
            }

            let mut bound_shortcut: Option<(Shortcut, String, bool)> = None;
            if let Some((mods, vk)) = primary.win32_modifiers() {
                match unsafe { RegisterHotKey(None, action.id(), mods | MOD_NOREPEAT, vk) } {
                    Ok(()) => {
                        keys.registered_ids.push(action.id());
                        bound_shortcut = Some((*primary, primary_str.clone(), false));
                    }
                    Err(e) if e.code() == ERROR_HOTKEY_ALREADY_REGISTERED.to_hresult() => {
                        keys.conflicts.push(primary_str.clone());
                    }
                    Err(e) => return Err(e),
                }
            }

            if bound_shortcut.is_none() {
                for &fb_name in action.fallbacks() {
                    let Some(fb) = Shortcut::parse(fb_name) else {
                        continue;
                    };
                    if fb == *primary
                        || used.contains(&fb)
                        || primaries
                            .iter()
                            .any(|(other, p, _)| other != action && *p == fb)
                    {
                        continue;
                    }
                    let Some((mods, vk)) = fb.win32_modifiers() else {
                        continue;
                    };
                    match unsafe { RegisterHotKey(None, action.id(), mods | MOD_NOREPEAT, vk) } {
                        Ok(()) => {
                            keys.registered_ids.push(action.id());
                            bound_shortcut = Some((fb, fb.to_string(), true));
                            break;
                        }
                        Err(e) if e.code() == ERROR_HOTKEY_ALREADY_REGISTERED.to_hresult() => {
                            keys.conflicts.push(fb.to_string());
                        }
                        Err(e) => return Err(e),
                    }
                }
            }

            match bound_shortcut {
                Some((sc, name, fallback)) => {
                    used.push(sc);
                    keys.bound.push((*action, name.clone()));
                    keys.active_shortcuts.push((*action, sc));
                    keys.statuses.push((
                        *action,
                        ActionStatus {
                            configured: primary_str.clone(),
                            active: name,
                            fallback,
                            chord: false,
                        },
                    ));
                }
                None => {
                    keys.statuses.push((
                        *action,
                        ActionStatus {
                            configured: primary_str.clone(),
                            active: String::new(),
                            fallback: true,
                            chord: false,
                        },
                    ));
                }
            }
        }

        keys.name = keys
            .key(HotkeyAction::Search)
            .unwrap_or_default()
            .to_owned();
        if require_search && keys.name.is_empty() {
            return Err(windows::core::Error::new(
                ERROR_HOTKEY_ALREADY_REGISTERED.to_hresult(),
                "All search shortcuts are in use",
            ));
        }
        Ok(keys)
    }

    /// The active shortcut string an action got, if it got one.
    pub fn key(&self, action: HotkeyAction) -> Option<&str> {
        self.bound
            .iter()
            .find(|(a, _)| *a == action)
            .map(|(_, name)| name.as_str())
    }

    /// The active parsed `Shortcut` an action got, if any.
    pub fn shortcut(&self, action: HotkeyAction) -> Option<Shortcut> {
        self.active_shortcuts
            .iter()
            .find(|(a, _)| *a == action)
            .map(|(_, sc)| *sc)
    }

    /// Per-action status for Settings UI.
    pub fn status(&self, action: HotkeyAction) -> Option<&ActionStatus> {
        self.statuses
            .iter()
            .find(|(a, _)| *a == action)
            .map(|(_, st)| st)
    }

    pub fn has_chords(&self) -> bool {
        !self.chords.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Briefly registers and releases system hotkeys without sending input"]
    fn capture_shortcuts_register_and_release() {
        use HotkeyAction::*;
        for _ in 0..2 {
            let active = Hotkey::register_prefs(&HotkeyPrefs::default(), false).unwrap();
            for action in [
                CaptureOcr,
                CaptureScreen,
                CaptureRegion,
                RecordRegion,
                RecordScreen,
                Edit,
                Circle,
            ] {
                let shortcut = active
                    .key(action)
                    .expect("Both the shortcut and its fallback are in use");
                println!("{action:?} registered {shortcut}");
                assert!(active.registered_ids.contains(&action.id()));
                assert_eq!(HotkeyAction::from_id(action.id() as usize), Some(action));
            }
        }
    }
    #[test]
    fn flagship_defaults_are_valid_and_disjoint() {
        let prefs = HotkeyPrefs::default();
        let validated = prefs.validate().expect("default hotkeys must be valid");
        assert_eq!(validated, prefs);
        assert_eq!(prefs.search, "Alt+Space");
        assert_eq!(prefs.shelf, "Alt+`");
        assert_eq!(prefs.dictate, "Ctrl+Win");
        assert_eq!(prefs.ask, "Ctrl+Win+Shift");
        assert_eq!(prefs.capture_ocr, "Ctrl+Shift+2");
        assert_eq!(prefs.capture_screen, "Ctrl+Shift+3");
        assert_eq!(prefs.capture_region, "Ctrl+Shift+4");
        assert_eq!(prefs.record_region, "Ctrl+Shift+5");
        assert_eq!(prefs.record_screen, "Ctrl+Shift+6");

        let mut ids = Vec::new();
        let mut seen = Vec::new();
        for action in HotkeyAction::ALL {
            assert!(action.id() > 0 && !ids.contains(&action.id()));
            ids.push(action.id());
            assert_eq!(HotkeyAction::from_id(action.id() as usize), Some(action));
            assert_eq!(HotkeyAction::from_key_name(action.key_name()), Some(action));
            let sc = Shortcut::parse(prefs.get(action)).expect("parses");
            assert_eq!(sc.to_string(), prefs.get(action));
            assert!(!seen.contains(&sc), "duplicate default {sc}");
            seen.push(sc);
        }
        assert_eq!(HotkeyAction::from_id(0), None);
        assert_eq!(HotkeyAction::from_id(10), Some(HotkeyAction::Edit));
        assert_eq!(HotkeyAction::from_id(11), Some(HotkeyAction::Circle));
        assert_eq!(HotkeyAction::from_id(12), Some(HotkeyAction::Reach));
        assert_eq!(HotkeyAction::from_id(13), None);
        assert_eq!(HotkeyAction::Search.id(), 1);
    }

    #[test]
    fn parses_and_formats_standard_and_modifier_chords() {
        for (input, canonical, mod_only) in [
            ("Alt+Space", "Alt+Space", false),
            ("alt+grave", "Alt+`", false),
            ("Alt+`", "Alt+`", false),
            ("ctrl+alt+backquote", "Ctrl+Alt+`", false),
            ("ctrl+win", "Ctrl+Win", true),
            ("Shift+Win+Ctrl", "Ctrl+Win+Shift", true),
            ("RightCtrl", "RightCtrl", true),
            ("rctrl", "RightCtrl", true),
            ("ctrl+shift+4", "Ctrl+Shift+4", false),
            ("ctrl+prtsc", "Ctrl+PrintScreen", false),
            ("PrintScreen", "PrintScreen", false),
            ("F9", "F9", false),
            ("Alt+D", "Alt+D", false),
        ] {
            let sc = Shortcut::parse(input).unwrap_or_else(|| panic!("should parse {input}"));
            assert_eq!(sc.to_string(), canonical, "{input}");
            assert_eq!(sc.is_modifier_only(), mod_only, "{input}");
            assert_eq!(Shortcut::unpack(sc.pack()), sc, "{input}");
        }

        // Standard Win32 RegisterHotKey mapping works for non-modifier-only chords only.
        assert_eq!(parse_hotkey("Alt+Space"), Some((MOD_ALT, 0x20)));
        assert_eq!(parse_hotkey("Alt+`"), Some((MOD_ALT, 0xC0)));
        assert_eq!(
            parse_hotkey("Ctrl+Shift+4"),
            Some((MOD_CONTROL | MOD_SHIFT, b'4' as u32))
        );
        assert_eq!(parse_hotkey("Ctrl+Win"), None);
        assert_eq!(parse_hotkey("Ctrl+Win+Shift"), None);

        // Invalid shortcuts are rejected cleanly.
        for bad in [
            "",
            "Ctrl",
            "Win",
            "Alt",
            "Shift",
            "4",
            "A",
            "Space",
            "Esc",
            "Ctrl+Esc",
            "Ctrl+",
            "Ctrl+Alt+45",
            "Ctrl+A+B",
            "Ctrl+Ctrl+A",
            "not a key",
        ] {
            assert_eq!(Shortcut::parse(bad), None, "should reject {bad:?}");
        }
    }

    #[test]
    fn rejects_duplicates_and_sanitizes_corrupt_prefs() {
        let dup = HotkeyPrefs {
            shelf: "Alt+Space".into(),
            ..Default::default()
        };
        let err = dup.validate().unwrap_err();
        assert!(err.contains("Search"), "{err}");
        assert_eq!(
            dup.find_duplicate(HotkeyAction::Shelf, Shortcut::parse("Alt+Space").unwrap()),
            Some(HotkeyAction::Search)
        );

        let sanitized = dup.sanitized();
        assert_eq!(sanitized.search, "Alt+Space");
        assert_eq!(sanitized.shelf, "Alt+`");

        // Rebind Dictate to a standard shortcut and Ask to RightCtrl: valid roundtrip!
        let custom = HotkeyPrefs {
            dictate: "alt+d".into(),
            ask: "rctrl".into(),
            shelf: "ctrl+alt+grave".into(),
            ..Default::default()
        };
        let validated = custom.validate().unwrap();
        assert_eq!(validated.dictate, "Alt+D");
        assert_eq!(validated.ask, "RightCtrl");
        assert_eq!(validated.shelf, "Ctrl+Alt+`");
    }

    /// Settings saved before an action existed name no shortcut for it. Its
    /// default then gives way to a shortcut that is in use already.
    #[test]
    fn a_new_action_takes_no_shortcut_away() {
        let saved = r#"{"shelf":"Alt+Shift+`"}"#;
        let prefs: HotkeyPrefs = serde_json::from_str(saved).unwrap();
        let prefs = prefs.sanitized();
        assert_eq!(prefs.shelf, "Alt+Shift+`");
        assert_eq!(prefs.reach, "Ctrl+Alt+Shift+`");
        assert!(prefs.validate().is_ok());
    }
}
