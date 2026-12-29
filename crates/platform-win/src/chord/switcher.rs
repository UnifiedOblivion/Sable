//! Optional Alt+Tab routing on the existing chord thread.

use super::{
    mod_bit_of, post_event, sync_atomics, ChordEngine, KeyOutcome, ENGINE, PHYS_LALT, PHYS_LSHIFT,
    PHYS_RSHIFT,
};

/// Commands for the host's window switcher, sharing the chord message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchEvent {
    Next,
    Previous,
    Accept,
    Cancel,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Find,
    Backspace,
    Character(char),
}

impl SwitchEvent {
    // ChordEvent uses kinds 1 through 6 in the upper bits of WPARAM.
    const KIND: usize = 7 << 8;
    // Command numbers stay below the printable ASCII range.
    const COMMANDS: &[Self] = &[
        Self::Next,
        Self::Previous,
        Self::Accept,
        Self::Cancel,
        Self::Left,
        Self::Right,
        Self::Up,
        Self::Down,
        Self::Home,
        Self::End,
        Self::PageUp,
        Self::PageDown,
        Self::Find,
        Self::Backspace,
    ];

    fn encode(self) -> (usize, usize) {
        let code = match self {
            Self::Character(c) => c as usize,
            _ => Self::COMMANDS.iter().position(|&e| e == self).unwrap(),
        };
        (Self::KIND, code)
    }

    pub fn decode(w: usize, l: usize) -> Option<Self> {
        if w != Self::KIND {
            return None;
        }
        match l {
            0x20 | 0x30..=0x39 | 0x41..=0x5A => Some(Self::Character(l as u8 as char)),
            _ => Self::COMMANDS.get(l).copied(),
        }
    }
}

/// Opt into Left Alt+Tab. Right Alt stays with Windows for AltGr layouts.
pub fn set_switcher(enabled: bool) {
    let mut eng = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    eng.switcher.set_enabled(enabled, post_event);
    sync_atomics(&eng);
}

/// The host dismissed the popup or made a mouse choice. Keep consuming releases
/// of keys we took, but do not reopen on repeat or accept again on Alt up.
pub fn cancel_switcher() {
    let mut eng = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    eng.switcher.cancel();
    sync_atomics(&eng);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Gesture {
    Idle,
    Switching,
    Finding,
}

pub(super) struct Switcher {
    enabled: bool,
    gesture: Gesture,
    // One bit per virtual key. No text lives on the hook thread.
    swallowed: u128,
    // Consume repeats of the opening Space and any keys from a past gesture
    // until their physical releases, even if a new gesture has started.
    draining: u128,
}

impl Switcher {
    pub(super) const fn new() -> Self {
        Self {
            enabled: false,
            gesture: Gesture::Idle,
            swallowed: 0,
            draining: 0,
        }
    }

    pub(super) fn pending(&self) -> bool {
        self.gesture != Gesture::Idle || self.swallowed != 0
    }

    fn set_enabled(&mut self, enabled: bool, post: impl FnMut((usize, usize)) -> bool) {
        self.enabled = enabled;
        if !enabled {
            self.dismiss(post);
        }
    }

    pub(super) fn cancel(&mut self) {
        self.gesture = Gesture::Idle;
        self.draining = self.swallowed;
    }

    pub(super) fn dismiss(&mut self, mut post: impl FnMut((usize, usize)) -> bool) {
        if self.gesture != Gesture::Idle {
            self.cancel();
            post(SwitchEvent::Cancel.encode());
        }
    }
}

const BACKSPACE: u32 = 0x08;
const TAB: u32 = 0x09;
const ENTER: u32 = 0x0D;
const ESC: u32 = 0x1B;
const SPACE: u32 = 0x20;
const PAGE_UP: u32 = 0x21;
const PAGE_DOWN: u32 = 0x22;
const END: u32 = 0x23;
const HOME: u32 = 0x24;
const LEFT: u32 = 0x25;
const UP: u32 = 0x26;
const RIGHT: u32 = 0x27;
const DOWN: u32 = 0x28;

// A modifier can predate the hook. Also leave an already delivered press and
// its repeats with Windows, even if the setting changed while it was held.
fn native_key(vk: u32, owned: bool, held: &impl Fn(u16) -> bool) -> bool {
    held(0x11) || held(0x5B) || held(0x5C) || held(0xA5) || (!owned && held(vk as u16))
}

impl ChordEngine {
    /// Use the same transition for the hook and offline tests. The nonblocking
    /// post must succeed before a new key can be claimed on behalf of the host.
    pub(super) fn dispatch_key(
        &mut self,
        vk: u32,
        down: bool,
        async_held: impl Fn(u16) -> bool,
        mut post: impl FnMut((usize, usize)) -> bool,
    ) -> KeyOutcome {
        if !self.switcher.pending() && (!self.switcher.enabled || vk != TAB || !down) {
            return self.on_key(vk, down, async_held);
        }
        let key = 1u128.checked_shl(vk).unwrap_or(0);
        let owned = self.switcher.swallowed & key != 0;
        if owned && (!down || self.switcher.draining & key != 0) {
            if !down {
                self.switcher.swallowed &= !key;
                self.switcher.draining &= !key;
                self.non_mod_down = false;
            }
            return KeyOutcome {
                swallow: true,
                ..KeyOutcome::pass()
            };
        }

        // Give Settings priority even on the keystroke that ends recording.
        let recording = self.capturing;
        let mut out = self.on_key(vk, down, &async_held);
        let switch = &mut self.switcher;
        if recording || out.swallow || !switch.enabled {
            return out;
        }
        if switch.gesture == Gesture::Idle && (vk != TAB || !down) {
            return out;
        }

        let modifier = mod_bit_of(vk);
        if !down {
            if modifier == PHYS_LALT {
                if post(SwitchEvent::Accept.encode()) {
                    switch.cancel();
                } else {
                    switch.dismiss(post);
                }
            }
            return out;
        }

        // on_key purged any stale modifier before this press. Check for Ctrl,
        // Win and AltGr already held when the hook started only on candidates.
        let shift = PHYS_LSHIFT | PHYS_RSHIFT;
        if self.phys & !shift != PHYS_LALT || (modifier == 0 && native_key(vk, owned, &async_held))
        {
            switch.dismiss(post);
            out.swallow = owned;
            return out;
        }

        let finding = switch.gesture == Gesture::Finding;
        let event = match vk {
            TAB if self.phys & shift != 0 || async_held(0x10) => SwitchEvent::Previous,
            TAB => SwitchEvent::Next,
            LEFT => SwitchEvent::Left,
            RIGHT => SwitchEvent::Right,
            UP => SwitchEvent::Up,
            DOWN => SwitchEvent::Down,
            HOME => SwitchEvent::Home,
            END => SwitchEvent::End,
            PAGE_UP => SwitchEvent::PageUp,
            PAGE_DOWN => SwitchEvent::PageDown,
            ENTER => SwitchEvent::Accept,
            ESC => SwitchEvent::Cancel,
            SPACE if !finding => SwitchEvent::Find,
            BACKSPACE if finding => SwitchEvent::Backspace,
            SPACE | 0x30..=0x39 | 0x41..=0x5A if finding => {
                SwitchEvent::Character(vk as u8 as char)
            }
            0x60..=0x69 if finding => SwitchEvent::Character((b'0' + (vk - 0x60) as u8) as char),
            _ if modifier != 0 => return out, // Alt repeat or a change of Shift
            _ => {
                switch.dismiss(post);
                return out;
            }
        };
        // An Alt+Shift binding may have fired before Tab. Send its abort
        // before switching. Ordinary chord messages stay outside the lock.
        for chord in out.events.iter_mut().filter_map(Option::take) {
            post(chord.encode());
        }
        if post(event.encode()) {
            // Mask Alt while it is still held, including if the host dismisses
            // us before Alt up. The actual injection happens outside the lock.
            out.inject_mask = switch.gesture == Gesture::Idle;
            switch.swallowed |= key;
            match event {
                SwitchEvent::Accept | SwitchEvent::Cancel => switch.cancel(),
                SwitchEvent::Find => {
                    switch.gesture = Gesture::Finding;
                    switch.draining |= key;
                }
                _ if switch.gesture == Gesture::Idle => switch.gesture = Gesture::Switching,
                _ => {}
            }
            out.swallow = true;
        } else {
            // Windows sees this down, so its matching up must also pass.
            switch.swallowed &= !key;
            switch.dismiss(post);
        }
        out
    }
}

#[cfg(test)]
mod tests;
