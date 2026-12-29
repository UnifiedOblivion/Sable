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
}

impl SwitchEvent {
    // ChordEvent uses kinds 1 through 6 in the upper bits of WPARAM.
    const KIND: usize = 7 << 8;

    const fn encode(self) -> (usize, usize) {
        (Self::KIND, self as usize)
    }

    pub fn decode(w: usize, l: usize) -> Option<Self> {
        if w != Self::KIND {
            return None;
        }
        [
            Self::Next,
            Self::Previous,
            Self::Accept,
            Self::Cancel,
            Self::Left,
            Self::Right,
            Self::Up,
            Self::Down,
        ]
        .get(l)
        .copied()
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

pub(super) struct Switcher {
    enabled: bool,
    active: bool,
    // One bit per switcher key. Independent of the Settings recorder's keys.
    swallowed: u8,
}

impl Switcher {
    pub(super) const fn new() -> Self {
        Self {
            enabled: false,
            active: false,
            swallowed: 0,
        }
    }

    pub(super) fn pending(&self) -> bool {
        self.active || self.swallowed != 0
    }

    fn set_enabled(&mut self, enabled: bool, post: impl FnMut((usize, usize)) -> bool) {
        self.enabled = enabled;
        if !enabled {
            self.dismiss(post);
        }
    }

    pub(super) fn cancel(&mut self) {
        self.active = false;
    }

    pub(super) fn dismiss(&mut self, mut post: impl FnMut((usize, usize)) -> bool) {
        if self.active {
            self.cancel();
            post(SwitchEvent::Cancel.encode());
        }
    }
}

const TAB: u32 = 0x09;
const ENTER: u32 = 0x0D;
const ESC: u32 = 0x1B;
const LEFT: u32 = 0x25;
const UP: u32 = 0x26;
const RIGHT: u32 = 0x27;
const DOWN: u32 = 0x28;

fn key_bit(vk: u32) -> u8 {
    match vk {
        TAB => 1,
        ENTER => 2,
        ESC => 4,
        LEFT..=DOWN => 8 << (vk - LEFT),
        _ => 0,
    }
}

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
        let key = key_bit(vk);
        let owned = self.switcher.swallowed & key != 0;
        if owned && (!down || !self.switcher.active) {
            if !down {
                self.switcher.swallowed &= !key;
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
        if !switch.active && (vk != TAB || !down) {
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
        if self.phys & !shift != PHYS_LALT
            || (key == 0 && modifier == 0)
            || (key != 0 && native_key(vk, owned, &async_held))
        {
            switch.dismiss(post);
            out.swallow = owned;
            return out;
        }

        let event = match vk {
            TAB if self.phys & shift != 0 || async_held(0x10) => SwitchEvent::Previous,
            TAB => SwitchEvent::Next,
            LEFT => SwitchEvent::Left,
            RIGHT => SwitchEvent::Right,
            UP => SwitchEvent::Up,
            DOWN => SwitchEvent::Down,
            ENTER => SwitchEvent::Accept,
            ESC => SwitchEvent::Cancel,
            _ => return out, // Alt repeat or a change of Shift
        };
        // An Alt+Shift binding may have fired before Tab. Send its abort
        // before switching. Ordinary chord messages stay outside the lock.
        for chord in out.events.iter_mut().filter_map(Option::take) {
            post(chord.encode());
        }
        if post(event.encode()) {
            // Mask Alt while it is still held, including if the host dismisses
            // us before Alt up. The actual injection happens outside the lock.
            out.inject_mask = !switch.active;
            switch.active = !matches!(event, SwitchEvent::Accept | SwitchEvent::Cancel);
            switch.swallowed |= key;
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
