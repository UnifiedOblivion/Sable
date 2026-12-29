//! Ultra-lightweight, zero-allocation `WH_KEYBOARD_LL` modifier-only chord engine
//! with an opt-in Alt+Tab switcher and Settings shortcut recorder.
//!
//! Ordinary keystrokes with no modifiers held take a lock-free atomic fast path
//! (~nanoseconds, zero heap allocations, zero locks) and return straight to
//! `CallNextHookEx`. While idle, the hook thread sleeps inside `GetMessageW`
//! at `0.0%` CPU and exits cleanly on `Drop`.

use crate::hotkeys::{
    is_bindable_vk, HotkeyAction, Shortcut, SC_ALT, SC_CTRL, SC_RALT, SC_RCTRL, SC_RSHIFT, SC_RWIN,
    SC_SHIFT, SC_WIN,
};
use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicU8, AtomicUsize, Ordering},
    Mutex,
};
use std::thread::JoinHandle;
use windows::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
            KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY,
        },
        WindowsAndMessaging::{
            CallNextHookEx, DispatchMessageW, GetMessageW, PeekMessageW, PostThreadMessageW,
            SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HC_ACTION, KBDLLHOOKSTRUCT,
            LLKHF_INJECTED, MSG, PM_NOREMOVE, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_QUIT,
            WM_SYSKEYDOWN, WM_SYSKEYUP,
        },
    },
};

mod switcher;
use switcher::Switcher;
pub use switcher::{cancel_switcher, set_switcher, SwitchEvent};

/// Unassigned virtual key code injected before releasing Win/Alt/Shift after a chord
/// so Windows never opens the Start menu, focuses an app menu bar, or flips layouts.
pub const VK_DUMMY: u16 = 0xE8;

const PHYS_LCTRL: u8 = 1 << 0;
const PHYS_RCTRL: u8 = 1 << 1;
const PHYS_LWIN: u8 = 1 << 2;
const PHYS_RWIN: u8 = 1 << 3;
const PHYS_LALT: u8 = 1 << 4;
const PHYS_RALT: u8 = 1 << 5;
const PHYS_LSHIFT: u8 = 1 << 6;
const PHYS_RSHIFT: u8 = 1 << 7;

const MAX_BINDINGS: usize = HotkeyAction::ALL.len();
const MAX_SWALLOWED: usize = 8;

#[inline]
const fn mod_bit_of(vk: u32) -> u8 {
    match vk {
        0xA2 | 0x11 => PHYS_LCTRL,
        0xA3 => PHYS_RCTRL,
        0x5B => PHYS_LWIN,
        0x5C => PHYS_RWIN,
        0xA4 | 0x12 => PHYS_LALT,
        0xA5 => PHYS_RALT,
        0xA0 | 0x10 => PHYS_LSHIFT,
        0xA1 => PHYS_RSHIFT,
        _ => 0,
    }
}

#[inline]
const fn phys_bit_vk(bit: u8) -> u16 {
    match bit {
        PHYS_LCTRL => 0xA2,
        PHYS_RCTRL => 0xA3,
        PHYS_LWIN => 0x5B,
        PHYS_RWIN => 0x5C,
        PHYS_LALT => 0xA4,
        PHYS_RALT => 0xA5,
        PHYS_LSHIFT => 0xA0,
        PHYS_RSHIFT => 0xA1,
        _ => 0,
    }
}

/// Convert a physical modifier bitmask into generic `SC_*` flags.
#[inline]
const fn phys_to_generic_mods(phys: u8) -> u8 {
    let mut out = 0u8;
    if phys & (PHYS_LCTRL | PHYS_RCTRL) != 0 {
        out |= SC_CTRL;
    }
    if phys & (PHYS_LWIN | PHYS_RWIN) != 0 {
        out |= SC_WIN;
    }
    if phys & (PHYS_LALT | PHYS_RALT) != 0 {
        out |= SC_ALT;
    }
    if phys & (PHYS_LSHIFT | PHYS_RSHIFT) != 0 {
        out |= SC_SHIFT;
    }
    out
}

/// Build the captured `Shortcut` from peak physical modifiers and optional non-mod key.
pub const fn shortcut_from_capture(peak_phys: u8, vk: u16) -> Shortcut {
    if vk != 0 {
        return Shortcut {
            mods: phys_to_generic_mods(peak_phys),
            vk,
        };
    }
    let mods = match peak_phys {
        PHYS_RCTRL => SC_RCTRL,
        PHYS_RWIN => SC_RWIN,
        PHYS_RALT => SC_RALT,
        PHYS_RSHIFT => SC_RSHIFT,
        _ => phys_to_generic_mods(peak_phys),
    };
    Shortcut { mods, vk: 0 }
}

/// Exact match between a modifier-only `Shortcut` and the currently held physical modifiers.
#[inline]
pub const fn phys_matches(sc: Shortcut, phys: u8) -> bool {
    if sc.vk != 0 || sc.mods == 0 {
        return false;
    }
    let held_generic = phys_to_generic_mods(phys);
    let req_generic = (sc.mods & 0x0f) | (sc.mods >> 4);
    if held_generic != req_generic {
        return false;
    }
    if sc.mods & SC_RCTRL != 0 && (phys & PHYS_RCTRL == 0 || phys & PHYS_LCTRL != 0) {
        return false;
    }
    if sc.mods & SC_RWIN != 0 && (phys & PHYS_RWIN == 0 || phys & PHYS_LWIN != 0) {
        return false;
    }
    if sc.mods & SC_RALT != 0 && (phys & PHYS_RALT == 0 || phys & PHYS_LALT != 0) {
        return false;
    }
    if sc.mods & SC_RSHIFT != 0 && (phys & PHYS_RSHIFT == 0 || phys & PHYS_LSHIFT != 0) {
        return false;
    }
    true
}

/// Whether `phys` is a valid non-empty prefix that could still grow into `sc`.
#[inline]
const fn phys_is_prefix(sc: Shortcut, phys: u8) -> bool {
    if sc.vk != 0 || sc.mods == 0 || phys == 0 {
        return false;
    }
    let held_generic = phys_to_generic_mods(phys);
    let req_generic = (sc.mods & 0x0f) | (sc.mods >> 4);
    if (held_generic & !req_generic) != 0 {
        return false;
    }
    if sc.mods & SC_RCTRL != 0 && (phys & PHYS_LCTRL) != 0 {
        return false;
    }
    if sc.mods & SC_RWIN != 0 && (phys & PHYS_LWIN) != 0 {
        return false;
    }
    if sc.mods & SC_RALT != 0 && (phys & PHYS_LALT) != 0 {
        return false;
    }
    if sc.mods & SC_RSHIFT != 0 && (phys & PHYS_LSHIFT) != 0 {
        return false;
    }
    true
}

/// Events posted from the hook thread to the host UI thread via `PostThreadMessageW`
/// with zero heap allocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChordEvent {
    Down(HotkeyAction),
    Up(HotkeyAction),
    /// Another key joined the chord (e.g. `Ctrl+Win+D` or `Ctrl+Win+Left`) or the chord
    /// upgraded to a more specific chord (`Ctrl+Win` -> `Ctrl+Win+Shift`).
    Abort(HotkeyAction),
    /// Live keys held while Settings is recording a new shortcut.
    CapturePreview(Shortcut),
    /// Completed shortcut captured in Settings once all keys were released.
    CaptureDone(Shortcut),
    /// Settings shortcut recording cancelled via Escape.
    CaptureCancelled,
}

impl ChordEvent {
    pub const fn encode(self) -> (usize, usize) {
        match self {
            Self::Down(a) => ((1 << 8) | a.id() as usize, 0),
            Self::Up(a) => ((2 << 8) | a.id() as usize, 0),
            Self::Abort(a) => ((3 << 8) | a.id() as usize, 0),
            Self::CapturePreview(sc) => (4 << 8, sc.pack()),
            Self::CaptureDone(sc) => (5 << 8, sc.pack()),
            Self::CaptureCancelled => (6 << 8, 0),
        }
    }

    pub fn decode(wparam: usize, lparam: usize) -> Option<Self> {
        let kind = wparam >> 8;
        let id = wparam & 0xff;
        match kind {
            1 => HotkeyAction::from_id(id).map(Self::Down),
            2 => HotkeyAction::from_id(id).map(Self::Up),
            3 => HotkeyAction::from_id(id).map(Self::Abort),
            4 => Some(Self::CapturePreview(Shortcut::unpack(lparam))),
            5 => Some(Self::CaptureDone(Shortcut::unpack(lparam))),
            6 => Some(Self::CaptureCancelled),
            _ => None,
        }
    }
}

/// Output of one `ChordEngine::on_key` transition (fixed size, `Copy`, zero allocations).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyOutcome {
    pub swallow: bool,
    pub inject_mask: bool,
    pub events: [Option<ChordEvent>; 2],
}

impl KeyOutcome {
    const fn pass() -> Self {
        Self {
            swallow: false,
            inject_mask: false,
            events: [None, None],
        }
    }

    fn push(&mut self, ev: ChordEvent) {
        if self.events[0].is_none() {
            self.events[0] = Some(ev);
        } else {
            self.events[1] = Some(ev);
        }
    }
}

/// Pure, allocation-free keyboard chord state machine.
pub struct ChordEngine {
    bindings: [Option<(HotkeyAction, Shortcut)>; MAX_BINDINGS],
    binding_len: usize,
    phys: u8,
    non_mod_down: bool,
    aborted_until_release: bool,
    active: Option<HotkeyAction>,
    mask_used: bool,
    capturing: bool,
    capture_phys: u8,
    capture_peak_phys: u8,
    capture_vk: u16,
    swallowed: [u32; MAX_SWALLOWED],
    swallowed_len: usize,
    switcher: Switcher,
}

impl Default for ChordEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl ChordEngine {
    pub const fn new() -> Self {
        Self {
            bindings: [None; MAX_BINDINGS],
            binding_len: 0,
            phys: 0,
            non_mod_down: false,
            aborted_until_release: false,
            active: None,
            mask_used: false,
            capturing: false,
            capture_phys: 0,
            capture_peak_phys: 0,
            capture_vk: 0,
            swallowed: [0; MAX_SWALLOWED],
            swallowed_len: 0,
            switcher: Switcher::new(),
        }
    }

    /// Replace the active modifier-only chord bindings, sorted most-specific first.
    pub fn set_bindings(&mut self, list: &[(HotkeyAction, Shortcut)]) {
        self.bindings = [None; MAX_BINDINGS];
        self.binding_len = 0;
        let mut items: [(HotkeyAction, Shortcut); MAX_BINDINGS] =
            [(HotkeyAction::Search, Shortcut::default()); MAX_BINDINGS];
        let mut n = 0usize;
        for &(action, sc) in list {
            if sc.is_modifier_only() && sc.is_valid() && n < MAX_BINDINGS {
                items[n] = (action, sc);
                n += 1;
            }
        }
        // Sort most-specific first (more modifiers, then right-side specific before generic).
        items[..n].sort_by(|a, b| {
            let ka = (a.1.mod_count(), (a.1.mods >> 4).count_ones());
            let kb = (b.1.mod_count(), (b.1.mods >> 4).count_ones());
            kb.cmp(&ka)
        });
        for i in 0..n {
            self.bindings[i] = Some(items[i]);
        }
        self.binding_len = n;
    }

    pub fn begin_capture(&mut self) {
        self.switcher.cancel();
        // Releases now go to the recorder, so do not leave an old Alt held in the engine.
        self.phys = 0;
        self.non_mod_down = false;
        self.aborted_until_release = false;
        self.capturing = true;
        self.capture_phys = 0;
        self.capture_peak_phys = 0;
        self.capture_vk = 0;
        self.active = None;
        self.mask_used = false;
    }

    pub fn cancel_capture(&mut self) {
        self.capturing = false;
        self.capture_phys = 0;
        self.capture_peak_phys = 0;
        self.capture_vk = 0;
    }

    pub fn is_capturing(&self) -> bool {
        self.capturing
    }

    pub fn held_mods(&self) -> u8 {
        self.phys | self.capture_phys
    }

    pub fn has_active_or_swallowed(&self) -> bool {
        self.active.is_some()
            || self.swallowed_len > 0
            || self.non_mod_down
            || self.mask_used
            || self.switcher.pending()
    }

    fn swallow_add(&mut self, vk: u32) {
        if self.swallowed[..self.swallowed_len].contains(&vk) {
            return;
        }
        if self.swallowed_len < MAX_SWALLOWED {
            self.swallowed[self.swallowed_len] = vk;
            self.swallowed_len += 1;
        }
    }

    fn swallow_remove(&mut self, vk: u32) -> bool {
        for i in 0..self.swallowed_len {
            if self.swallowed[i] == vk {
                self.swallowed_len -= 1;
                self.swallowed[i] = self.swallowed[self.swallowed_len];
                self.swallowed[self.swallowed_len] = 0;
                return true;
            }
        }
        false
    }

    fn swallow_has_non_mod(&self) -> bool {
        self.swallowed[..self.swallowed_len]
            .iter()
            .any(|&vk| mod_bit_of(vk) == 0)
    }

    fn purge_stale(
        &mut self,
        current_vk: u32,
        async_held: &impl Fn(u16) -> bool,
    ) -> Option<HotkeyAction> {
        if self.phys == 0 {
            return None;
        }
        let current_bit = mod_bit_of(current_vk);
        for shift in 0..8u8 {
            let bit = 1u8 << shift;
            if self.phys & bit != 0 && bit != current_bit {
                let bvk = phys_bit_vk(bit);
                if !async_held(bvk) {
                    self.phys &= !bit;
                }
            }
        }
        if self.phys == 0 {
            self.aborted_until_release = false;
            self.non_mod_down = false;
        }
        if let Some(active) = self.active {
            let still_held = self.bindings[..self.binding_len]
                .iter()
                .flatten()
                .any(|&(a, sc)| a == active && phys_matches(sc, self.phys));
            if !still_held {
                self.active = None;
                return Some(active);
            }
        }
        None
    }

    /// Advance the state machine for one key event.
    pub fn on_key(&mut self, vk: u32, down: bool, async_held: impl Fn(u16) -> bool) -> KeyOutcome {
        if vk == VK_DUMMY as u32 {
            return KeyOutcome::pass();
        }
        let mut out = KeyOutcome::pass();

        // Always swallow the release of a key whose press we swallowed (even if capture just ended).
        if !down && !self.capturing && self.swallow_remove(vk) {
            out.swallow = true;
            let bit = mod_bit_of(vk);
            if bit != 0 {
                self.phys &= !bit;
            }
            return out;
        }

        if self.capturing {
            return self.on_capture_key(vk, down);
        }

        let bit = mod_bit_of(vk);
        if down {
            if let Some(stale_abort) = self.purge_stale(vk, &async_held) {
                out.push(ChordEvent::Abort(stale_abort));
            }
            if bit != 0 {
                // Ignore modifier auto-repeat while held.
                if self.phys & bit != 0 {
                    return out;
                }
                self.phys |= bit;
                if self.non_mod_down || self.aborted_until_release {
                    return out;
                }
                let matched = self.bindings[..self.binding_len]
                    .iter()
                    .flatten()
                    .find(|&&(_, sc)| phys_matches(sc, self.phys))
                    .copied();
                if let Some((action, sc)) = matched {
                    if self.active != Some(action) {
                        if let Some(prev) = self.active {
                            out.push(ChordEvent::Abort(prev));
                        }
                        self.active = Some(action);
                        if sc.needs_mask() {
                            self.mask_used = true;
                        }
                        out.push(ChordEvent::Down(action));
                    }
                } else if let Some(active) = self.active {
                    let could_grow = self.bindings[..self.binding_len]
                        .iter()
                        .flatten()
                        .any(|&(_, sc)| phys_is_prefix(sc, self.phys));
                    if !could_grow {
                        self.active = None;
                        self.aborted_until_release = true;
                        self.mask_used = false;
                        out.push(ChordEvent::Abort(active));
                    }
                }
                out
            } else {
                // Non-modifier key pressed (e.g. D in Ctrl+Win+D or Left in Ctrl+Win+Left).
                self.non_mod_down = true;
                if self.phys != 0 {
                    self.aborted_until_release = true;
                    if let Some(active) = self.active.take() {
                        self.mask_used = false;
                        out.push(ChordEvent::Abort(active));
                    }
                }
                out
            }
        } else if bit != 0 {
            self.phys &= !bit;
            if let Some(active) = self.active {
                let still_held = self.bindings[..self.binding_len]
                    .iter()
                    .flatten()
                    .any(|&(a, sc)| a == active && phys_matches(sc, self.phys));
                if !still_held {
                    self.active = None;
                    out.push(ChordEvent::Up(active));
                }
            }
            let mask_trigger =
                PHYS_LWIN | PHYS_RWIN | PHYS_LALT | PHYS_RALT | PHYS_LSHIFT | PHYS_RSHIFT;
            if self.mask_used && (bit & mask_trigger) != 0 {
                self.mask_used = false;
                out.inject_mask = true;
            }
            if self.phys == 0 {
                self.aborted_until_release = false;
                self.non_mod_down = false;
            }
            out
        } else {
            self.non_mod_down = false;
            out
        }
    }

    fn on_capture_key(&mut self, vk: u32, down: bool) -> KeyOutcome {
        let mut out = KeyOutcome::pass();
        let bit = mod_bit_of(vk);
        let is_win = bit & (PHYS_LWIN | PHYS_RWIN) != 0;
        let swallow = bit == 0 || is_win;

        if down {
            // Escape alone cancels shortcut recording immediately.
            if vk == 0x1B && self.capture_phys == 0 {
                self.capturing = false;
                self.capture_peak_phys = 0;
                self.capture_vk = 0;
                self.swallow_add(vk);
                out.swallow = true;
                out.push(ChordEvent::CaptureCancelled);
                return out;
            }
            if swallow {
                self.swallow_add(vk);
                out.swallow = true;
            }
            if bit != 0 {
                let repeat = self.capture_phys & bit != 0;
                self.capture_phys |= bit;
                self.capture_peak_phys |= bit;
                if !repeat {
                    out.push(ChordEvent::CapturePreview(shortcut_from_capture(
                        self.capture_peak_phys,
                        self.capture_vk,
                    )));
                }
            } else if is_bindable_vk(vk) {
                let vk16 = vk as u16;
                let changed = self.capture_vk != vk16;
                self.capture_vk = vk16;
                if changed {
                    out.push(ChordEvent::CapturePreview(shortcut_from_capture(
                        self.capture_peak_phys,
                        self.capture_vk,
                    )));
                }
            }
            out
        } else {
            let was_swallowed = self.swallow_remove(vk);
            if was_swallowed {
                out.swallow = true;
            }
            // PrintScreen often arrives only as a key-up event on Windows.
            if vk == 0x2C && !was_swallowed && self.capture_vk == 0 {
                self.capture_vk = 0x2C;
                out.swallow = true;
            }
            if bit != 0 {
                self.capture_phys &= !bit;
            }
            let has_something = self.capture_peak_phys != 0 || self.capture_vk != 0;
            if has_something && self.capture_phys == 0 && !self.swallow_has_non_mod() {
                let peak = self.capture_peak_phys;
                let captured = shortcut_from_capture(peak, self.capture_vk);
                self.capturing = false;
                self.capture_peak_phys = 0;
                self.capture_vk = 0;
                if peak & (PHYS_LALT | PHYS_RALT) != 0 {
                    out.inject_mask = true;
                }
                out.push(ChordEvent::CaptureDone(captured));
            }
            out
        }
    }
}

// ---- Global WH_KEYBOARD_LL bridge (lock-free fast path for ordinary typing) ----

static ENGINE: Mutex<ChordEngine> = Mutex::new(ChordEngine::new());
static HELD_MODS: AtomicU8 = AtomicU8::new(0);
static CAPTURING: AtomicBool = AtomicBool::new(false);
static HAS_ACTIVE_OR_SWALLOWED: AtomicBool = AtomicBool::new(false);
static TARGET_TID: AtomicU32 = AtomicU32::new(0);
static TARGET_MSG: AtomicU32 = AtomicU32::new(0);
static HOOK_THREADS: AtomicUsize = AtomicUsize::new(0);

/// Number of `WH_KEYBOARD_LL` hook threads currently alive (`0` at rest in proofs and on exit).
pub fn active_threads() -> usize {
    HOOK_THREADS.load(Ordering::SeqCst)
}

fn sync_atomics(eng: &ChordEngine) {
    HELD_MODS.store(eng.held_mods(), Ordering::Release);
    CAPTURING.store(eng.is_capturing(), Ordering::Release);
    HAS_ACTIVE_OR_SWALLOWED.store(eng.has_active_or_swallowed(), Ordering::Release);
}

fn async_down(vk: u16) -> bool {
    unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
}

/// Inject an unassigned virtual key (`0xE8`) so releasing `Win` / `Alt` never opens
/// the Start menu or focuses an application menu bar.
pub fn send_dummy_key() {
    let mk = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(VK_DUMMY),
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let inputs = [mk(KEYBD_EVENT_FLAGS(0)), mk(KEYEVENTF_KEYUP)];
    unsafe {
        let _ = SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

/// Update the active modifier-only chord bindings read by `WH_KEYBOARD_LL`.
pub fn set_bindings(list: &[(HotkeyAction, Shortcut)]) {
    let mut eng = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    eng.set_bindings(list);
    sync_atomics(&eng);
}

/// Enter Settings shortcut-recording mode on the hook.
pub fn begin_capture() {
    let mut eng = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    eng.switcher.dismiss(post_event);
    eng.begin_capture();
    sync_atomics(&eng);
}

/// Exit Settings shortcut-recording mode cleanly.
pub fn cancel_capture() {
    let mut eng = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    eng.cancel_capture();
    sync_atomics(&eng);
}

fn post_event((w, l): (usize, usize)) -> bool {
    let tid = TARGET_TID.load(Ordering::Acquire);
    let msg = TARGET_MSG.load(Ordering::Acquire);
    tid != 0
        && msg != 0
        && unsafe { PostThreadMessageW(tid, msg, WPARAM(w), LPARAM(l as isize)).is_ok() }
}

fn physical_key(info: &KBDLLHOOKSTRUCT, msg: u32) -> Option<bool> {
    if info.flags.0 & LLKHF_INJECTED.0 != 0 || info.vkCode == VK_DUMMY as u32 {
        return None;
    }
    match msg {
        WM_KEYDOWN | WM_SYSKEYDOWN => Some(true),
        WM_KEYUP | WM_SYSKEYUP => Some(false),
        _ => None,
    }
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        if let Some(down) = physical_key(info, wparam.0 as u32) {
            let vk = info.vkCode;
            // Lock-free fast path: ordinary typing with no held modifiers never takes a lock.
            if mod_bit_of(vk) == 0
                && !CAPTURING.load(Ordering::Relaxed)
                && HELD_MODS.load(Ordering::Relaxed) == 0
                && !HAS_ACTIVE_OR_SWALLOWED.load(Ordering::Relaxed)
            {
                return CallNextHookEx(None, code, wparam, lparam);
            }
            let outcome = {
                let mut eng = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
                let o = eng.dispatch_key(vk, down, async_down, post_event);
                sync_atomics(&eng);
                o
            };
            if outcome.inject_mask {
                send_dummy_key();
            }
            for event in outcome.events.into_iter().flatten() {
                post_event(event.encode());
            }
            if outcome.swallow {
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

/// RAII owner of the dedicated `WH_KEYBOARD_LL` message-loop thread.
/// Unhooks and joins cleanly on `Drop`.
pub struct ChordHook {
    thread_id: u32,
    join: Option<JoinHandle<()>>,
}

impl ChordHook {
    /// Install `WH_KEYBOARD_LL` on a dedicated zero-idle-CPU thread posting chord and switch events
    /// as `(msg_id, WPARAM, LPARAM)` to `ui_thread`.
    pub fn start(ui_thread: u32, msg_id: u32) -> std::result::Result<Self, String> {
        TARGET_TID.store(ui_thread, Ordering::Release);
        TARGET_MSG.store(msg_id, Ordering::Release);
        let (tx, rx) = std::sync::mpsc::channel::<std::result::Result<u32, String>>();
        struct Guard;
        impl Drop for Guard {
            fn drop(&mut self) {
                HOOK_THREADS.fetch_sub(1, Ordering::SeqCst);
            }
        }
        HOOK_THREADS.fetch_add(1, Ordering::SeqCst);
        let spawned = std::thread::Builder::new()
            .name("sable-hotkeys".into())
            .spawn(move || unsafe {
                let _guard = Guard;
                let mut msg = MSG::default();
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                let module = GetModuleHandleW(None).ok().map(Into::into);
                let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), module, 0) {
                    Ok(h) => h,
                    Err(e) => {
                        let _ = tx.send(Err(format!("SetWindowsHookExW failed: {e}")));
                        return;
                    }
                };
                let _ = tx.send(Ok(GetCurrentThreadId()));
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let _ = UnhookWindowsHookEx(hook);
            });
        let join = match spawned {
            Ok(h) => h,
            Err(e) => {
                HOOK_THREADS.fetch_sub(1, Ordering::SeqCst);
                return Err(format!("Could not spawn hotkey hook thread: {e}"));
            }
        };
        match rx.recv() {
            Ok(Ok(thread_id)) => Ok(Self {
                thread_id,
                join: Some(join),
            }),
            Ok(Err(e)) => {
                let _ = join.join();
                Err(e)
            }
            Err(_) => {
                let _ = join.join();
                Err("Hotkey hook thread exited unexpectedly".into())
            }
        }
    }
}

impl Drop for ChordHook {
    fn drop(&mut self) {
        TARGET_TID.store(0, Ordering::Release);
        cancel_capture();
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        let mut eng = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
        eng.switcher = Switcher::new();
        sync_atomics(&eng);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_engine() -> ChordEngine {
        let mut eng = ChordEngine::new();
        eng.set_bindings(&[
            (HotkeyAction::Dictate, Shortcut::parse("Ctrl+Win").unwrap()),
            (
                HotkeyAction::Ask,
                Shortcut::parse("Ctrl+Win+Shift").unwrap(),
            ),
        ]);
        eng
    }

    #[test]
    fn ctrl_win_hold_and_release_masks_start_menu() {
        let mut eng = default_engine();
        let all_held = |_: u16| true;

        // Ctrl down: not complete yet.
        let o1 = eng.on_key(0xA2, true, all_held);
        assert_eq!(o1, KeyOutcome::pass());

        // Win down: matches Dictate (Ctrl+Win).
        let o2 = eng.on_key(0x5B, true, all_held);
        assert!(!o2.swallow && !o2.inject_mask);
        assert_eq!(
            o2.events,
            [Some(ChordEvent::Down(HotkeyAction::Dictate)), None]
        );

        // Auto-repeat on Win while held produces nothing.
        let o_rep = eng.on_key(0x5B, true, all_held);
        assert_eq!(o_rep, KeyOutcome::pass());

        // Release Ctrl first: Dictate finishes, Start mask waits for Win release!
        let o3 = eng.on_key(0xA2, false, all_held);
        assert!(!o3.inject_mask);
        assert_eq!(
            o3.events,
            [Some(ChordEvent::Up(HotkeyAction::Dictate)), None]
        );

        // Release Win: injects unassigned VK_DUMMY mask so Start menu never pops!
        let o4 = eng.on_key(0x5B, false, all_held);
        assert!(o4.inject_mask);
        assert_eq!(o4.events, [None, None]);
        assert_eq!(eng.held_mods(), 0);
    }

    #[test]
    fn ctrl_win_upgrades_cleanly_to_ctrl_win_shift() {
        let mut eng = default_engine();
        let all_held = |_: u16| true;

        eng.on_key(0xA2, true, all_held); // LCtrl down
        let o_win = eng.on_key(0x5B, true, all_held); // LWin down -> Down(Dictate)
        assert_eq!(
            o_win.events,
            [Some(ChordEvent::Down(HotkeyAction::Dictate)), None]
        );

        // LShift down -> upgrades cleanly: Abort(Dictate), Down(Ask)!
        let o_shift = eng.on_key(0xA0, true, all_held);
        assert_eq!(
            o_shift.events,
            [
                Some(ChordEvent::Abort(HotkeyAction::Dictate)),
                Some(ChordEvent::Down(HotkeyAction::Ask)),
            ]
        );

        // LShift up -> Up(Ask) + mask injected while Win is still held!
        let o_up = eng.on_key(0xA0, false, all_held);
        assert!(o_up.inject_mask);
        assert_eq!(o_up.events, [Some(ChordEvent::Up(HotkeyAction::Ask)), None]);

        // Releasing Win and Ctrl does not re-trigger Dictate or double-mask.
        assert_eq!(eng.on_key(0x5B, false, all_held), KeyOutcome::pass());
        assert_eq!(eng.on_key(0xA2, false, all_held), KeyOutcome::pass());
    }

    #[test]
    fn ctrl_win_d_and_ctrl_win_left_abort_silently() {
        let mut eng = default_engine();
        let all_held = |_: u16| true;

        for extra_vk in [b'D' as u32, 0x25 /* VK_LEFT */] {
            eng.on_key(0xA2, true, all_held);
            let down = eng.on_key(0x5B, true, all_held);
            assert_eq!(
                down.events,
                [Some(ChordEvent::Down(HotkeyAction::Dictate)), None]
            );

            // Pressing D or Left aborts silently without swallowing the OS shortcut.
            let abort = eng.on_key(extra_vk, true, all_held);
            assert!(!abort.swallow);
            assert_eq!(
                abort.events,
                [Some(ChordEvent::Abort(HotkeyAction::Dictate)), None]
            );

            // Releasing extra key and modifiers produces no Up or spurious Down.
            assert_eq!(eng.on_key(extra_vk, false, all_held), KeyOutcome::pass());
            assert_eq!(eng.on_key(0x5B, false, all_held), KeyOutcome::pass());
            assert_eq!(eng.on_key(0xA2, false, all_held), KeyOutcome::pass());
        }
    }

    #[test]
    fn right_ctrl_single_modifier_chord_is_side_specific() {
        let mut eng = ChordEngine::new();
        eng.set_bindings(&[(HotkeyAction::Dictate, Shortcut::parse("RightCtrl").unwrap())]);
        let all_held = |_: u16| true;

        // Left Ctrl does not trigger RightCtrl.
        assert_eq!(eng.on_key(0xA2, true, all_held), KeyOutcome::pass());
        assert_eq!(eng.on_key(0xA2, false, all_held), KeyOutcome::pass());

        // Right Ctrl triggers Dictate cleanly.
        let down = eng.on_key(0xA3, true, all_held);
        assert_eq!(
            down.events,
            [Some(ChordEvent::Down(HotkeyAction::Dictate)), None]
        );
        let up = eng.on_key(0xA3, false, all_held);
        assert_eq!(
            up.events,
            [Some(ChordEvent::Up(HotkeyAction::Dictate)), None]
        );
    }

    #[test]
    fn capture_records_standard_modifier_chords_and_escape_cancel() {
        let mut eng = default_engine();
        let all_held = |_: u16| true;

        // 1. Capture Ctrl+Win+Shift (Win swallowed, completed on release).
        eng.begin_capture();
        assert!(!eng.on_key(0xA2, true, all_held).swallow); // Ctrl
        assert!(eng.on_key(0x5B, true, all_held).swallow); // Win swallowed
        assert!(!eng.on_key(0xA0, true, all_held).swallow); // Shift
        assert!(eng.on_key(0x5B, false, all_held).swallow); // Win up swallowed
        eng.on_key(0xA0, false, all_held);
        let done = eng.on_key(0xA2, false, all_held);
        assert!(!eng.is_capturing());
        assert_eq!(
            done.events[0],
            Some(ChordEvent::CaptureDone(
                Shortcut::parse("Ctrl+Win+Shift").unwrap()
            ))
        );

        // 2. Capture Alt+` (grave swallowed, Alt masked on release).
        eng.begin_capture();
        eng.on_key(0xA4, true, all_held); // Alt
        let grave = eng.on_key(0xC0, true, all_held); // `
        assert!(grave.swallow);
        assert!(eng.on_key(0xC0, false, all_held).swallow);
        let done = eng.on_key(0xA4, false, all_held);
        assert!(done.inject_mask);
        assert_eq!(
            done.events[0],
            Some(ChordEvent::CaptureDone(Shortcut::parse("Alt+`").unwrap()))
        );

        // 3. Escape cancels cleanly and swallows Esc down + up.
        eng.begin_capture();
        let esc_down = eng.on_key(0x1B, true, all_held);
        assert!(esc_down.swallow);
        assert_eq!(esc_down.events[0], Some(ChordEvent::CaptureCancelled));
        assert!(!eng.is_capturing());
        assert!(eng.on_key(0x1B, false, all_held).swallow);
    }

    #[test]
    fn chord_event_encode_decode_roundtrip() {
        for ev in [
            ChordEvent::Down(HotkeyAction::Dictate),
            ChordEvent::Up(HotkeyAction::Ask),
            ChordEvent::Abort(HotkeyAction::Dictate),
            ChordEvent::CapturePreview(Shortcut::parse("Ctrl+Win").unwrap()),
            ChordEvent::CaptureDone(Shortcut::parse("Alt+`").unwrap()),
            ChordEvent::CaptureCancelled,
        ] {
            let (w, l) = ev.encode();
            assert_eq!(ChordEvent::decode(w, l), Some(ev));
        }
    }

    #[test]
    fn hook_installs_and_joins_cleanly_with_zero_leaked_threads() {
        let tid = unsafe { GetCurrentThreadId() };
        let hook = ChordHook::start(tid, 0x8000 + 99).expect("hook installs cleanly");
        assert_eq!(active_threads(), 1);
        drop(hook);
        assert_eq!(active_threads(), 0);
    }
}
