//! Whether anyone can see the desktop, and whether the PC is asked to spare
//! its battery or its connection. Windows says when either changes. Nothing
//! here is asked on a timer.
use windows::core::{BOOL, GUID};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Power::{
    RegisterPowerSettingNotification, UnregisterPowerSettingNotification, HPOWERNOTIFY,
    POWERBROADCAST_SETTING,
};
use windows::Win32::System::SystemServices::{
    GUID_POWER_SAVING_STATUS, GUID_SESSION_DISPLAY_STATUS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, DEVICE_NOTIFY_WINDOW_HANDLE, PBT_POWERSETTINGCHANGE, SM_REMOTESESSION,
    WM_POWERBROADCAST, WM_WTSSESSION_CHANGE, WTS_CONSOLE_CONNECT, WTS_CONSOLE_DISCONNECT,
    WTS_REMOTE_CONNECT, WTS_REMOTE_DISCONNECT, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};

/// One thing Windows said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The displays went off, or came back.
    Dark(bool),
    /// The PC was locked, or unlocked.
    Locked(bool),
    /// Another account took the screen, or this one has it again.
    Away(bool),
    /// Energy saver was switched on, or off.
    Saving(bool),
}
impl Change {
    /// What a message to the watched window says, if it is one of these.
    ///
    /// # Safety
    /// The message must be one Windows is delivering now: a power notice
    /// points at memory that is only there until it is answered.
    pub unsafe fn read(message: u32, w: WPARAM, l: LPARAM) -> Option<Self> {
        match message {
            WM_POWERBROADCAST if w.0 as u32 == PBT_POWERSETTINGCHANGE && l.0 != 0 => {
                let notice = &*(l.0 as *const POWERBROADCAST_SETTING);
                Self::power(notice.PowerSetting, notice.Data[0])
            }
            WM_WTSSESSION_CHANGE => Self::session(w.0 as u32),
            _ => None,
        }
    }
    fn power(setting: GUID, value: u8) -> Option<Self> {
        match setting {
            // Two is a display that has dimmed, which can still be seen.
            GUID_SESSION_DISPLAY_STATUS => Some(Self::Dark(value == 0)),
            GUID_POWER_SAVING_STATUS => Some(Self::Saving(value != 0)),
            _ => None,
        }
    }
    fn session(event: u32) -> Option<Self> {
        match event {
            WTS_SESSION_LOCK => Some(Self::Locked(true)),
            WTS_SESSION_UNLOCK => Some(Self::Locked(false)),
            WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT => Some(Self::Away(true)),
            WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT => Some(Self::Away(false)),
            _ => None,
        }
    }
    /// The change as one number, for a message to the loop.
    pub fn code(self) -> usize {
        let (kind, on) = match self {
            Self::Dark(on) => (0, on),
            Self::Locked(on) => (1, on),
            Self::Away(on) => (2, on),
            Self::Saving(on) => (3, on),
        };
        kind << 1 | on as usize
    }
    pub fn from_code(code: usize) -> Option<Self> {
        let on = code & 1 == 1;
        Some(match code >> 1 {
            0 => Self::Dark(on),
            1 => Self::Locked(on),
            2 => Self::Away(on),
            3 => Self::Saving(on),
            _ => return None,
        })
    }
}

/// What is known so far. All false is an ordinary desktop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    dark: bool,
    locked: bool,
    away: bool,
    saving: bool,
    remote: bool,
}
impl Seen {
    /// Take in one change. A session that moved to another screen may have
    /// become a remote one, or stopped being one.
    pub fn take(&mut self, change: Change) {
        match change {
            Change::Dark(on) => self.dark = on,
            Change::Locked(on) => self.locked = on,
            Change::Away(on) => {
                self.away = on;
                self.remote = remote()
            }
            Change::Saving(on) => self.saving = on,
        }
    }
    /// Nobody can see the desktop.
    pub fn hidden(self) -> bool {
        self.dark || self.locked || self.away
    }
    /// The desktop is seen, but every picture of it costs battery or goes
    /// over a network.
    pub fn sparing(self) -> bool {
        self.saving || self.remote
    }
}
fn remote() -> bool {
    unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 }
}

// Two calls, declared here: the bindings for the rest of that DLL would be
// built into every crate for them.
windows_core::link!("wtsapi32.dll" "system" fn WTSRegisterSessionNotification(window: HWND, flags: u32) -> BOOL);
windows_core::link!("wtsapi32.dll" "system" fn WTSUnRegisterSessionNotification(window: HWND) -> BOOL);

/// Asks Windows to tell one window of every change, for as long as it is
/// kept. A part Windows refuses is a part that never reports: the lights
/// then run as they would without it.
pub struct Watch {
    window: HWND,
    power: [Option<HPOWERNOTIFY>; 2],
    session: bool,
}
impl Watch {
    /// Windows answers at once with how the display and energy saver stand.
    pub fn new(window: HWND) -> (Self, Seen) {
        const THIS_SESSION: u32 = 0;
        let power = [GUID_SESSION_DISPLAY_STATUS, GUID_POWER_SAVING_STATUS].map(|setting| unsafe {
            RegisterPowerSettingNotification(
                HANDLE(window.0),
                &setting,
                DEVICE_NOTIFY_WINDOW_HANDLE,
            )
            .ok()
        });
        let session = unsafe { WTSRegisterSessionNotification(window, THIS_SESSION) }.as_bool();
        let seen = Seen {
            remote: remote(),
            ..Default::default()
        };
        (
            Self {
                window,
                power,
                session,
            },
            seen,
        )
    }
    /// Every part of the watch is in place.
    pub fn whole(&self) -> bool {
        self.session && self.power.iter().all(Option::is_some)
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            for notice in self.power.iter().flatten() {
                let _ = UnregisterPowerSettingNotification(*notice);
            }
            if self.session {
                let _ = WTSUnRegisterSessionNotification(self.window);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn after(changes: &[Change]) -> Seen {
        let mut seen = Seen::default();
        changes.iter().for_each(|c| seen.take(*c));
        seen
    }
    #[test]
    fn a_desktop_is_hidden_until_the_last_reason_is_gone() {
        use Change::*;
        assert!(!after(&[]).hidden());
        // Locked, then the display times out, then a key wakes it to the
        // lock screen: still nobody at the desktop.
        assert!(after(&[Locked(true), Dark(true), Dark(false)]).hidden());
        assert!(!after(&[Locked(true), Dark(true), Dark(false), Locked(false)]).hidden());
        assert!(after(&[Away(true)]).hidden());
        // Energy saver hides nothing.
        let saving = after(&[Saving(true)]);
        assert!(saving.sparing() && !saving.hidden());
    }
    #[test]
    fn notices_are_read_by_what_they_name() {
        assert_eq!(
            Change::power(GUID_SESSION_DISPLAY_STATUS, 0),
            Some(Change::Dark(true))
        );
        // A dimmed display can be seen.
        for on in [1, 2] {
            assert_eq!(
                Change::power(GUID_SESSION_DISPLAY_STATUS, on),
                Some(Change::Dark(false))
            );
        }
        assert_eq!(
            Change::power(GUID_POWER_SAVING_STATUS, 1),
            Some(Change::Saving(true))
        );
        assert_eq!(Change::power(GUID::zeroed(), 1), None);
        assert_eq!(
            Change::session(WTS_SESSION_UNLOCK),
            Some(Change::Locked(false))
        );
        // Signing in says nothing about who can see the desktop.
        assert_eq!(Change::session(5), None);
        for change in [
            Change::Dark(true),
            Change::Away(false),
            Change::Saving(true),
        ] {
            assert_eq!(Change::from_code(change.code()), Some(change));
        }
        assert_eq!(Change::from_code(99), None);
    }
}
