//! The system volume, for the Dock's volume widget. Windows calls back
//! when the level, the mute state or the default output changes, so the
//! widget is told and never asks on a timer. Made only while a Dock holds
//! the widget, and dropped with it.
use super::*;
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
    Arc,
};
use windows::{
    core::{implement, Interface, PCWSTR},
    Win32::{
        Media::Audio::{Endpoints::*, *},
        System::Com::*,
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Level {
    /// 0 to 1.
    pub level: f32,
    pub muted: bool,
    /// Whether there is an output device to speak of.
    pub present: bool,
}
struct Shared {
    level: AtomicU32,
    muted: AtomicBool,
    /// The default output changed: the listener must move to the new one.
    stale: AtomicBool,
    thread: u32,
    message: u32,
}
impl Shared {
    fn wake(&self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread, self.message, WPARAM(0), LPARAM(0));
        }
    }
}
#[implement(IAudioEndpointVolumeCallback, IMMNotificationClient)]
struct Listener(Arc<Shared>);
impl IAudioEndpointVolumeCallback_Impl for Listener_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        if let Some(data) = unsafe { data.as_ref() } {
            let level = data.fMasterVolume.clamp(0., 1.).to_bits();
            let muted = data.bMuted.as_bool();
            // A slider being dragged reports many times with one value.
            let moved = self.0.level.swap(level, Ordering::AcqRel) != level;
            let flipped = self.0.muted.swap(muted, Ordering::AcqRel) != muted;
            if moved || flipped {
                self.0.wake()
            }
        }
        Ok(())
    }
}
impl IMMNotificationClient_Impl for Listener_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eConsole && !self.0.stale.swap(true, Ordering::AcqRel) {
            self.0.wake()
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}
/// A listener on the default output's volume. Create and drop it on one
/// thread with COM set up: the shell's main thread.
pub struct Volume {
    devices: IMMDeviceEnumerator,
    endpoint: Option<IAudioEndpointVolume>,
    callback: IAudioEndpointVolumeCallback,
    client: IMMNotificationClient,
    shared: Arc<Shared>,
}
impl Volume {
    /// Listen, and post `message` to `thread` whenever something changes.
    pub fn new(thread: u32, message: u32) -> Option<Self> {
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER).ok()?;
            let shared = Arc::new(Shared {
                level: AtomicU32::new(0),
                muted: AtomicBool::new(false),
                stale: AtomicBool::new(false),
                thread,
                message,
            });
            let callback: IAudioEndpointVolumeCallback = Listener(shared.clone()).into();
            let client: IMMNotificationClient = callback.cast().ok()?;
            devices.RegisterEndpointNotificationCallback(&client).ok()?;
            let mut volume = Self {
                devices,
                endpoint: None,
                callback,
                client,
                shared,
            };
            volume.bind();
            Some(volume)
        }
    }
    fn release(&mut self) {
        if let Some(endpoint) = self.endpoint.take() {
            unsafe {
                let _ = endpoint.UnregisterControlChangeNotify(&self.callback);
            }
        }
    }
    /// Attach to the output that is the default now, and read it once.
    fn bind(&mut self) {
        self.release();
        self.shared.stale.store(false, Ordering::Release);
        unsafe {
            let endpoint = self
                .devices
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .and_then(|d| d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None))
                .ok();
            if let Some(endpoint) = &endpoint {
                let _ = endpoint.RegisterControlChangeNotify(&self.callback);
                if let Ok(level) = endpoint.GetMasterVolumeLevelScalar() {
                    self.shared
                        .level
                        .store(level.clamp(0., 1.).to_bits(), Ordering::Release)
                }
                if let Ok(muted) = endpoint.GetMute() {
                    self.shared.muted.store(muted.as_bool(), Ordering::Release)
                }
            }
            self.endpoint = endpoint
        }
    }
    /// What the listener last heard. Follows a change of default output
    /// first. No device is asked unless that output changed.
    pub fn level(&mut self) -> Level {
        if self.shared.stale.load(Ordering::Acquire) {
            self.bind()
        }
        Level {
            level: f32::from_bits(self.shared.level.load(Ordering::Acquire)),
            muted: self.shared.muted.load(Ordering::Acquire),
            present: self.endpoint.is_some(),
        }
    }
    /// Mute or unmute. Runs only in an armed process.
    pub fn toggle_mute(&mut self) -> bool {
        if !hardware::armed() {
            return false;
        }
        let now = self.level();
        let Some(endpoint) = &self.endpoint else {
            return false;
        };
        unsafe { endpoint.SetMute(!now.muted, std::ptr::null()).is_ok() }
    }
    /// Raise or lower the level by a part of the whole range. Runs only in
    /// an armed process.
    pub fn nudge(&mut self, by: f32) -> bool {
        if !hardware::armed() {
            return false;
        }
        let now = self.level();
        let Some(endpoint) = &self.endpoint else {
            return false;
        };
        unsafe {
            endpoint
                .SetMasterVolumeLevelScalar(stepped(now.level, by), std::ptr::null())
                .is_ok()
        }
    }
}
/// The level after a nudge, kept on whole percents and inside the range.
pub fn stepped(level: f32, by: f32) -> f32 {
    (((level + by).clamp(0., 1.) * 100.).round() / 100.).clamp(0., 1.)
}
impl Drop for Volume {
    fn drop(&mut self) {
        self.release();
        unsafe {
            let _ = self
                .devices
                .UnregisterEndpointNotificationCallback(&self.client);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steps_stay_in_range() {
        assert_eq!(stepped(0.5, 0.02), 0.52);
        assert_eq!(stepped(0.99, 0.02), 1.);
        assert_eq!(stepped(0.01, -0.02), 0.);
        assert_eq!(stepped(0.333, 0.), 0.33);
    }
    /// Listening reads the level and changes nothing, an unarmed process
    /// cannot mute or move it, and dropping the listener frees it.
    #[test]
    fn listening_changes_nothing() {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let thread = GetCurrentThreadId();
            let Some(mut volume) = Volume::new(thread, WM_APP + 90) else {
                CoUninitialize();
                return;
            };
            let before = volume.level();
            assert!((0. ..=1.).contains(&before.level));
            assert!(!hardware::armed());
            assert!(!volume.toggle_mute() && !volume.nudge(0.1));
            assert_eq!(volume.level(), before);
            drop(volume);
            // Other tests open handles of their own meanwhile, so a leak
            // is one that shows on every attempt, not on one. A busy PC also
            // closes a listener's own handles a moment late.
            let mut growth = vec![];
            while growth.len() < 12 && !growth.iter().any(|g| *g <= 4) {
                if !growth.is_empty() {
                    std::thread::sleep(std::time::Duration::from_millis(80));
                }
                let handles = Stats::read().unwrap().handles;
                for _ in 0..8 {
                    drop(Volume::new(thread, WM_APP + 90));
                }
                growth.push(Stats::read().unwrap().handles.saturating_sub(handles));
            }
            assert!(growth.iter().any(|g| *g <= 4), "{growth:?}");
            CoUninitialize();
        }
    }
}
