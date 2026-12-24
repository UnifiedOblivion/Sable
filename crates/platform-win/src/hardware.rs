//! What the Hardware cockpit reads from this PC, and the changes it can
//! ask for. Reading never changes anything. A change runs only after
//! `arm()`, which the interactive shell calls once and the proofs and
//! tests never do.
use super::*;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::{
    core::{w, Interface, GUID, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Devices::{Display::*, FunctionDiscovery::PKEY_Device_FriendlyName},
        Media::Audio::{Endpoints::*, *},
        NetworkManagement::IpHelper::*,
        Networking::WinSock::{AF_INET, SOCKADDR_IN},
        Security::*,
        System::{
            Com::{StructuredStorage::*, *},
            Power::*,
            Registry::*,
            Shutdown::*,
        },
    },
};

static ARMED: AtomicBool = AtomicBool::new(false);
/// Allow changes for the rest of this process. Only the interactive
/// session calls this, once it knows it is not running a proof.
pub fn arm() {
    ARMED.store(true, Ordering::Release)
}
pub fn armed() -> bool {
    ARMED.load(Ordering::Acquire)
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub default: bool,
}
/// One app with sound open, across every output it plays to.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct AudioSession {
    pub pid: u32,
    pub name: String,
    /// Lower-case image path, for matching the app's icon.
    #[serde(skip)]
    pub exe: String,
    pub volume: u32,
    pub muted: bool,
    pub active: bool,
    pub device: String,
}
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct MonitorInfo {
    /// The GDI device, such as `\\.\DISPLAY1`. Names the monitor in an action.
    pub device: String,
    pub name: String,
    pub detail: String,
    pub primary: bool,
    /// The monitor answered a DDC/CI brightness read.
    pub ddc: bool,
    pub brightness: Option<u32>,
    #[serde(skip)]
    pub range: (u32, u32),
    /// Milliseconds the DDC/CI probe took.
    pub probe_ms: f64,
}
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Hardware {
    pub outputs: Vec<AudioDevice>,
    pub inputs: Vec<AudioDevice>,
    pub volume: Option<u32>,
    pub muted: Option<bool>,
    pub mic_muted: Option<bool>,
    pub sessions: Vec<AudioSession>,
    pub monitors: Vec<MonitorInfo>,
    pub dark_apps: bool,
    pub dark_windows: bool,
    pub ipv4: Option<String>,
    pub has_bluetooth: bool,
    pub has_battery: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scope {
    Apps,
    Windows,
    Both,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Power {
    Lock,
    Sleep,
    Restart,
    DisplayOff,
    EmptyBin,
    ShutDown,
    SignOut,
}
impl Power {
    /// Actions that end work or delete things ask twice.
    pub fn needs_confirmation(self) -> bool {
        matches!(
            self,
            Self::Sleep | Self::Restart | Self::EmptyBin | Self::ShutDown | Self::SignOut
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaKey {
    Prev,
    PlayPause,
    Next,
}
impl MediaKey {
    pub fn virtual_key(self) -> u16 {
        match self {
            Self::Prev => VK_MEDIA_PREV_TRACK.0,
            Self::PlayPause => VK_MEDIA_PLAY_PAUSE.0,
            Self::Next => VK_MEDIA_NEXT_TRACK.0,
        }
    }
}
/// A change the cockpit can ask for. Unknown fields and values are refused
/// when the message is decoded.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    OutputDevice { id: String },
    InputDevice { id: String },
    Volume { level: u32 },
    Mute { on: bool },
    MicMute { on: bool },
    AppVolume { pid: u32, level: u32 },
    AppMute { pid: u32, on: bool },
    Brightness { monitor: String, level: u32 },
    DarkMode { scope: Scope, dark: bool },
    Power { kind: Power, confirmed: bool },
    Media { key: MediaKey },
}
impl Action {
    /// Check the action against what was last read from this PC. A device,
    /// app or monitor the shell did not list itself is never acted on.
    pub fn check(&self, known: &Hardware) -> std::result::Result<(), &'static str> {
        let level = |v: u32| {
            if v <= 100 {
                Ok(())
            } else {
                Err("Level out of range")
            }
        };
        match self {
            Self::OutputDevice { id } => known
                .outputs
                .iter()
                .any(|d| d.id == *id && !id.is_empty())
                .then_some(())
                .ok_or("Unknown output device"),
            Self::InputDevice { id } => known
                .inputs
                .iter()
                .any(|d| d.id == *id && !id.is_empty())
                .then_some(())
                .ok_or("Unknown input device"),
            Self::Volume { level: v } => level(*v),
            Self::Mute { .. } => Ok(()),
            Self::MicMute { .. } => known.mic_muted.map(|_| ()).ok_or("No microphone to mute"),
            Self::AppVolume { pid, level: v } => {
                level(*v)?;
                known.session(*pid).map(|_| ()).ok_or("Unknown app")
            }
            Self::AppMute { pid, .. } => known.session(*pid).map(|_| ()).ok_or("Unknown app"),
            Self::Brightness { monitor, level: v } => {
                level(*v)?;
                known
                    .monitors
                    .iter()
                    .any(|m| m.device == *monitor && m.ddc)
                    .then_some(())
                    .ok_or("Monitor has no DDC/CI brightness")
            }
            Self::DarkMode { .. } | Self::Media { .. } => Ok(()),
            Self::Power { kind, confirmed } => {
                if kind.needs_confirmation() && !confirmed {
                    Err("Needs confirmation")
                } else {
                    Ok(())
                }
            }
        }
    }
}
impl Hardware {
    pub fn session(&self, pid: u32) -> Option<&AudioSession> {
        self.sessions.iter().find(|s| s.pid == pid && pid != 0)
    }
    /// Whether a monitor exists whose brightness the shell can set.
    pub fn any_ddc(&self) -> bool {
        self.monitors.iter().any(|m| m.ddc)
    }
}

fn wide(s: &[u16]) -> String {
    String::from_utf16_lossy(s.split(|v| *v == 0).next().unwrap_or_default())
}
fn devices() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}
fn device_id(d: &IMMDevice) -> Option<String> {
    unsafe { d.GetId().ok().map(discovery::take) }
}
fn device_name(d: &IMMDevice) -> String {
    unsafe {
        let Ok(mut v) = d
            .OpenPropertyStore(STGM_READ)
            .and_then(|s| s.GetValue(&PKEY_Device_FriendlyName))
        else {
            return String::new();
        };
        let name = PropVariantToStringAlloc(&v)
            .map(discovery::take)
            .unwrap_or_default();
        let _ = PropVariantClear(&mut v);
        name
    }
}
fn each_endpoint(flow: EDataFlow, mut f: impl FnMut(&IMMDevice, &str)) -> Option<String> {
    unsafe {
        let all = devices().ok()?;
        let default = all
            .GetDefaultAudioEndpoint(flow, eConsole)
            .ok()
            .and_then(|d| device_id(&d));
        let list = all.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE).ok()?;
        for i in 0..list.GetCount().ok()? {
            let Ok(d) = list.Item(i) else { continue };
            if let Some(id) = device_id(&d) {
                f(&d, &id)
            }
        }
        default
    }
}
/// Active playback or recording devices, with the default one marked.
pub fn endpoints(output: bool) -> Vec<AudioDevice> {
    let mut out = vec![];
    let default = each_endpoint(if output { eRender } else { eCapture }, |d, id| {
        let name = device_name(d);
        out.push(AudioDevice {
            id: id.into(),
            name: if name.is_empty() {
                "Unnamed device".into()
            } else {
                name
            },
            default: false,
        })
    });
    for d in &mut out {
        d.default = Some(&d.id) == default.as_ref()
    }
    // The default first, then by name, so the list does not shuffle.
    out.sort_by(|a, b| b.default.cmp(&a.default).then_with(|| a.name.cmp(&b.name)));
    out
}
fn endpoint_volume(flow: EDataFlow) -> Result<IAudioEndpointVolume> {
    unsafe {
        devices()?
            .GetDefaultAudioEndpoint(flow, eConsole)?
            .Activate(CLSCTX_ALL, None)
    }
}
fn process_image(pid: u32) -> String {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map(Process) else {
            return String::new();
        };
        let mut buf = [0u16; 2048];
        let mut n = buf.len() as u32;
        if QueryFullProcessImageNameW(p.0, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n)
            .is_err()
        {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..n as usize])
    }
}
/// A readable name for a session: its own display name when it is plain
/// text, the image name otherwise.
fn session_name(display: &str, image: &str) -> String {
    let display = display.trim();
    if !display.is_empty() && !display.starts_with('@') {
        return display.into();
    }
    let stem = std::path::Path::new(image)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut chars = stem.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => "Unknown app".into(),
    }
}
fn collect_device_sessions(
    d: &IMMDevice,
    name: &str,
    mut f: impl FnMut(&str, u32, &IAudioSessionControl2, &ISimpleAudioVolume),
) {
    unsafe {
        let Ok(manager) = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
            return;
        };
        let Ok(list) = manager.GetSessionEnumerator() else {
            return;
        };
        let own_pid = GetCurrentProcessId();
        for i in 0..list.GetCount().unwrap_or(0) {
            let Ok(control) = list.GetSession(i) else {
                continue;
            };
            let (Ok(info), Ok(volume)) = (
                control.cast::<IAudioSessionControl2>(),
                control.cast::<ISimpleAudioVolume>(),
            ) else {
                continue;
            };
            // S_OK marks the system sounds session. It has no app to name.
            if info.IsSystemSoundsSession().0 == 0
                || info.GetState() == Ok(AudioSessionStateExpired)
            {
                continue;
            }
            let pid = info.GetProcessId().unwrap_or(0);
            if pid != 0 && pid != own_pid {
                f(name, pid, &info, &volume)
            }
        }
    }
}
fn each_session(mut f: impl FnMut(&str, u32, &IAudioSessionControl2, &ISimpleAudioVolume)) {
    each_endpoint(eRender, |d, _| {
        let name = device_name(d);
        collect_device_sessions(d, &name, &mut f);
    });
}
fn record_session(
    out: &mut Vec<AudioSession>,
    device: &str,
    pid: u32,
    info: &IAudioSessionControl2,
    volume: &ISimpleAudioVolume,
) {
    unsafe {
        let level = (volume.GetMasterVolume().unwrap_or(1.) * 100.).round() as u32;
        let muted = volume.GetMute().is_ok_and(|m| m.as_bool());
        let active = info.GetState() == Ok(AudioSessionStateActive);
        if let Some(s) = out.iter_mut().find(|s| s.pid == pid) {
            // One process can hold a session per device. Show the loudest.
            s.volume = s.volume.max(level);
            s.muted &= muted;
            s.active |= active;
            return;
        }
        let image = process_image(pid);
        let display = info
            .GetDisplayName()
            .map(discovery::take)
            .unwrap_or_default();
        out.push(AudioSession {
            pid,
            name: session_name(&display, &image),
            exe: image.to_lowercase(),
            volume: level,
            muted,
            active,
            device: device.into(),
        })
    }
}
/// Apps with sound open on any active output, one row per process.
pub fn sessions() -> Vec<AudioSession> {
    let mut out: Vec<AudioSession> = vec![];
    each_session(|device, pid, info, volume| record_session(&mut out, device, pid, info, volume));
    out.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

struct Physical(Vec<PHYSICAL_MONITOR>);
impl Drop for Physical {
    fn drop(&mut self) {
        if !self.0.is_empty() {
            unsafe {
                let _ = DestroyPhysicalMonitors(&self.0);
            }
        }
    }
}
fn physical(h: HMONITOR) -> Physical {
    unsafe {
        let mut n = 0;
        if GetNumberOfPhysicalMonitorsFromHMONITOR(h, &mut n).is_err() || n == 0 {
            return Physical(vec![]);
        }
        let mut handles = vec![PHYSICAL_MONITOR::default(); n as usize];
        if GetPhysicalMonitorsFromHMONITOR(h, &mut handles).is_err() {
            return Physical(vec![]);
        }
        Physical(handles)
    }
}
fn screens() -> Vec<(HMONITOR, MONITORINFOEXW)> {
    crate::screens::handles()
}
/// The monitor's own name and refresh rate, by GDI device. The same read
/// of the display configuration the shell places its surfaces by.
fn display_names() -> Vec<(String, String, f64)> {
    crate::screens::targets()
        .into_iter()
        .map(|t| (t.device, t.key.name, t.hz))
        .collect()
}
/// The name to show for a monitor. Windows reports many as a generic
/// monitor. Those take the place they hold on the desktop instead.
pub fn monitor_name(friendly: &str, description: &str, index: usize, primary: bool) -> String {
    let plain = |s: &str| {
        let s = s.trim();
        (!s.is_empty() && !s.to_ascii_lowercase().contains("generic")).then(|| s.to_string())
    };
    plain(friendly)
        .or_else(|| plain(description))
        .unwrap_or_else(|| {
            if primary {
                "Main monitor".into()
            } else if index == 1 {
                "Second monitor".into()
            } else {
                format!("Monitor {}", index + 1)
            }
        })
}
/// Percent of a monitor's own brightness range, and back.
pub fn to_percent(lo: u32, value: u32, hi: u32) -> u32 {
    if hi <= lo {
        return 0;
    }
    ((value.clamp(lo, hi) - lo) as f64 * 100. / (hi - lo) as f64).round() as u32
}
pub fn from_percent(lo: u32, hi: u32, percent: u32) -> u32 {
    lo + (hi.saturating_sub(lo) as f64 * percent.min(100) as f64 / 100.).round() as u32
}
/// Every connected monitor, with a DDC/CI brightness read of each. A read
/// asks the monitor for its current value and changes nothing.
pub fn monitors() -> Vec<MonitorInfo> {
    let names = display_names();
    let mut out = vec![];
    let mut list = screens();
    // The primary first, then left to right.
    list.sort_by_key(|(_, info)| {
        (
            info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY == 0,
            info.monitorInfo.rcMonitor.left,
        )
    });
    for (index, (handle, info)) in list.into_iter().enumerate() {
        let device = wide(&info.szDevice);
        let primary = info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0;
        let r = info.monitorInfo.rcMonitor;
        let (friendly, hz) = names
            .iter()
            .find(|n| n.0 == device)
            .map_or((String::new(), 0.), |n| (n.1.clone(), n.2));
        let start = counter();
        let handles = physical(handle);
        let mut description = String::new();
        let mut reading = None;
        for m in &handles.0 {
            // A packed struct: copy the field out before reading it.
            let raw = m.szPhysicalMonitorDescription;
            if description.is_empty() {
                description = wide(&raw)
            }
            let (mut lo, mut value, mut hi) = (0, 0, 0);
            if unsafe { GetMonitorBrightness(m.hPhysicalMonitor, &mut lo, &mut value, &mut hi) }
                != 0
                && hi > lo
            {
                reading = Some((lo, value, hi));
                break;
            }
        }
        let mut detail = format!("{} × {}", r.right - r.left, r.bottom - r.top);
        if hz > 1. {
            detail.push_str(&format!(" at {:.0} Hz", hz))
        }
        out.push(MonitorInfo {
            name: monitor_name(&friendly, &description, index, primary),
            device,
            detail,
            primary,
            ddc: reading.is_some(),
            brightness: reading.map(|(lo, v, hi)| to_percent(lo, v, hi)),
            range: reading.map_or((0, 0), |(lo, _, hi)| (lo, hi)),
            probe_ms: elapsed_ms(start),
        })
    }
    out
}

const THEME: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
const APPS: PCWSTR = w!("AppsUseLightTheme");
const SYSTEM: PCWSTR = w!("SystemUsesLightTheme");
fn theme(key: PCWSTR) -> Option<u32> {
    let mut value = 0u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            THEME,
            key,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut 4),
        )
        .ok()
        .ok()?;
    }
    Some(value)
}
/// Whether apps, and Windows itself, are dark. A missing value is light.
pub fn dark() -> (bool, bool) {
    (
        theme(APPS).unwrap_or(1) == 0,
        theme(SYSTEM).unwrap_or(1) == 0,
    )
}
/// The registry values a dark mode change writes: name and value, in order.
pub fn dark_writes(scope: Scope, dark: bool) -> Vec<(&'static str, u32)> {
    let value = u32::from(!dark);
    let mut out = vec![];
    if scope != Scope::Windows {
        out.push(("AppsUseLightTheme", value))
    }
    if scope != Scope::Apps {
        out.push(("SystemUsesLightTheme", value))
    }
    out
}
fn ipv4(alias: &str) -> Option<String> {
    unsafe {
        let mut size = 16 * 1024u32;
        let mut buf = vec![0u64; size as usize / 8];
        let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
        let mut code = GetAdaptersAddresses(
            AF_INET.0 as u32,
            flags,
            None,
            Some(buf.as_mut_ptr().cast()),
            &mut size,
        );
        if code == ERROR_BUFFER_OVERFLOW.0 {
            buf = vec![0u64; size as usize / 8 + 1];
            code = GetAdaptersAddresses(
                AF_INET.0 as u32,
                flags,
                None,
                Some(buf.as_mut_ptr().cast()),
                &mut size,
            )
        }
        if code != 0 {
            return None;
        }
        let mut next: *const IP_ADAPTER_ADDRESSES_LH = buf.as_ptr().cast();
        while !next.is_null() {
            let a = &*next;
            if !a.FriendlyName.is_null()
                && a.FriendlyName.to_string().ok().as_deref() == Some(alias)
            {
                let unicast = a.FirstUnicastAddress;
                if unicast.is_null() {
                    return None;
                }
                let socket = (*unicast).Address.lpSockaddr;
                if socket.is_null() || (*socket).sa_family != AF_INET {
                    return None;
                }
                let v = (*socket.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_un_b;
                return Some(format!("{}.{}.{}.{}", v.s_b1, v.s_b2, v.s_b3, v.s_b4));
            }
            next = a.Next
        }
        None
    }
}
/// Read everything the cockpit shows. `ethernet` is the adapter's alias.
pub fn read(ethernet: Option<&str>) -> Hardware {
    let (dark_apps, dark_windows) = dark();
    let mut hw = Hardware {
        monitors: monitors(),
        dark_apps,
        dark_windows,
        ipv4: ethernet.and_then(ipv4),
        ..Default::default()
    };
    unsafe {
        if let Ok(all) = devices() {
            let default_render = all.GetDefaultAudioEndpoint(eRender, eConsole).ok();
            let default_render_id = default_render.as_ref().and_then(device_id);
            if let Some(v) = default_render
                .as_ref()
                .and_then(|d| d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok())
            {
                hw.volume = v
                    .GetMasterVolumeLevelScalar()
                    .ok()
                    .map(|n| (n * 100.).round() as u32);
                hw.muted = v.GetMute().ok().map(|m| m.as_bool());
            }
            if let Ok(list) = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) {
                for i in 0..list.GetCount().unwrap_or(0) {
                    let Ok(d) = list.Item(i) else { continue };
                    let Some(id) = device_id(&d) else { continue };
                    let raw_name = device_name(&d);
                    collect_device_sessions(&d, &raw_name, |dev, pid, info, vol| {
                        record_session(&mut hw.sessions, dev, pid, info, vol)
                    });
                    hw.outputs.push(AudioDevice {
                        default: Some(&id) == default_render_id.as_ref(),
                        id,
                        name: if raw_name.is_empty() {
                            "Unnamed device".into()
                        } else {
                            raw_name
                        },
                    });
                }
            }
            hw.outputs
                .sort_by(|a, b| b.default.cmp(&a.default).then_with(|| a.name.cmp(&b.name)));
            hw.sessions.sort_by(|a, b| {
                b.active
                    .cmp(&a.active)
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });

            let default_capture = all.GetDefaultAudioEndpoint(eCapture, eConsole).ok();
            let default_capture_id = default_capture.as_ref().and_then(device_id);
            if let Some(v) = default_capture
                .as_ref()
                .and_then(|d| d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok())
            {
                hw.mic_muted = v.GetMute().ok().map(|m| m.as_bool());
            }
            if let Ok(list) = all.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE) {
                for i in 0..list.GetCount().unwrap_or(0) {
                    let Ok(d) = list.Item(i) else { continue };
                    let Some(id) = device_id(&d) else { continue };
                    let raw_name = device_name(&d);
                    hw.inputs.push(AudioDevice {
                        default: Some(&id) == default_capture_id.as_ref(),
                        id,
                        name: if raw_name.is_empty() {
                            "Unnamed device".into()
                        } else {
                            raw_name
                        },
                    });
                }
            }
            hw.inputs
                .sort_by(|a, b| b.default.cmp(&a.default).then_with(|| a.name.cmp(&b.name)));
        }
        let mut power = SYSTEM_POWER_STATUS::default();
        // Bit 7 of the battery flag means no system battery.
        hw.has_battery = GetSystemPowerStatus(&mut power).is_ok()
            && power.BatteryFlag != 255
            && power.BatteryFlag & 128 == 0;
    }
    hw
}

/// CPolicyConfigClient and IPolicyConfig, the interface the Windows sound
/// page uses to choose the default device.
const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const IPOLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
/// Slot of SetDefaultEndpoint: IUnknown's three, then GetMixFormat,
/// GetDeviceFormat, ResetDeviceFormat, SetDeviceFormat, GetProcessingPeriod,
/// SetProcessingPeriod, GetShareMode, SetShareMode, GetPropertyValue and
/// SetPropertyValue.
const SET_DEFAULT_ENDPOINT: usize = 13;
fn set_default(id: &str) -> Result<()> {
    unsafe {
        let unknown: windows::core::IUnknown = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL)?;
        let mut raw = std::ptr::null_mut();
        unknown.query(&IPOLICY_CONFIG, &mut raw).ok()?;
        if raw.is_null() {
            return Err(E_NOINTERFACE.into());
        }
        let table = *(raw as *const *const usize);
        type Set = unsafe extern "system" fn(
            *mut core::ffi::c_void,
            PCWSTR,
            i32,
        ) -> windows::core::HRESULT;
        type Release = unsafe extern "system" fn(*mut core::ffi::c_void) -> u32;
        let set: Set = std::mem::transmute(*table.add(SET_DEFAULT_ENDPOINT));
        let release: Release = std::mem::transmute(*table.add(2));
        let id = HSTRING::from(id);
        let mut result = Ok(());
        // Every role, as the sound page does.
        for role in [eConsole, eMultimedia, eCommunications] {
            let hr = set(raw, PCWSTR(id.as_ptr()), role.0);
            if hr.is_err() {
                result = Err(hr.into())
            }
        }
        release(raw);
        result
    }
}
fn set_dark(scope: Scope, dark: bool) -> bool {
    let mut ok = true;
    for (name, value) in dark_writes(scope, dark) {
        ok &= unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                THEME,
                &HSTRING::from(name),
                REG_DWORD.0,
                Some((&raw const value).cast()),
                4,
            )
            .is_ok()
        }
    }
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(w!("ImmersiveColorSet").as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            1500,
            None,
        );
    }
    ok
}
fn set_brightness(device: &str, level: u32) -> bool {
    for (handle, info) in screens() {
        if wide(&info.szDevice) != device {
            continue;
        }
        let handles = physical(handle);
        for m in &handles.0 {
            let (mut lo, mut value, mut hi) = (0, 0, 0);
            unsafe {
                if GetMonitorBrightness(m.hPhysicalMonitor, &mut lo, &mut value, &mut hi) != 0
                    && hi > lo
                {
                    return SetMonitorBrightness(m.hPhysicalMonitor, from_percent(lo, hi, level))
                        != 0;
                }
            }
        }
    }
    false
}
/// Restart or shut down, as the Start menu does: apps with unsaved work may
/// still hold Windows back, and nothing is forced.
fn restart() -> bool {
    leave(EWX_REBOOT)
}
fn leave(how: EXIT_WINDOWS_FLAGS) -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        )
        .is_err()
        {
            return false;
        }
        let token = Process(token);
        let mut privileges = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            ..Default::default()
        };
        privileges.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        if LookupPrivilegeValueW(
            None,
            w!("SeShutdownPrivilege"),
            &mut privileges.Privileges[0].Luid,
        )
        .is_err()
            || AdjustTokenPrivileges(token.0, false, Some(&privileges), 0, None, None).is_err()
        {
            return false;
        }
        ExitWindowsEx(how, SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED).is_ok()
    }
}
fn power(kind: Power) -> bool {
    unsafe {
        match kind {
            Power::Lock => LockWorkStation().is_ok(),
            Power::Sleep => SetSuspendState(false, false, false),
            Power::Restart => restart(),
            // With fast startup where Windows has it on, as Start does.
            Power::ShutDown => leave(EWX_SHUTDOWN | EWX_HYBRID_SHUTDOWN),
            // Signing out needs no privilege.
            Power::SignOut => ExitWindowsEx(
                EWX_LOGOFF,
                SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED,
            )
            .is_ok(),
            Power::DisplayOff => SendNotifyMessageW(
                HWND_BROADCAST,
                WM_SYSCOMMAND,
                WPARAM(SC_MONITORPOWER as usize),
                LPARAM(2),
            )
            .is_ok(),
            // No confirmation or progress window of its own: Settings asked.
            // Drive by drive over the allowed drives, never every drive at once.
            Power::EmptyBin => recycle::empty(),
        }
    }
}
fn media(key: MediaKey) -> bool {
    let tap = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(key.virtual_key()),
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let keys = [tap(KEYBD_EVENT_FLAGS(0)), tap(KEYEVENTF_KEYUP)];
    unsafe { SendInput(&keys, size_of::<INPUT>() as i32) == 2 }
}
/// How loud something is, as Windows tells it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Loudness {
    pub level: u32,
    pub muted: bool,
}
/// A change of sound, for the PC or for one app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    Level(u32),
    By(i32),
    Mute(bool),
}
impl Sound {
    /// What the change comes to from where things stand. Asked to be heard,
    /// it is no longer muted, as with the volume keys of a keyboard.
    pub fn from(self, now: Loudness) -> Loudness {
        let level = |n: i32| n.clamp(0, 100) as u32;
        match self {
            Self::Level(n) => Loudness {
                level: n.min(100),
                muted: now.muted && n == 0,
            },
            Self::By(n) => Loudness {
                level: level(now.level as i32 + n),
                muted: now.muted && n <= 0,
            },
            Self::Mute(on) => Loudness { muted: on, ..now },
        }
    }
}
/// One sound before and after a change. `now` is what Windows said when it
/// was asked once more, never what was meant to be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Heard {
    pub was: Loudness,
    pub meant: Loudness,
    pub now: Loudness,
    /// It makes sound at present.
    pub active: bool,
}
impl Heard {
    /// Some outputs have steps of their own and land beside the figure.
    pub fn done(&self) -> bool {
        self.now.muted == self.meant.muted && self.now.level.abs_diff(self.meant.level) <= 2
    }
}
fn scalar(level: u32) -> f32 {
    level as f32 / 100.
}
fn hundredths(level: f32) -> u32 {
    (level.clamp(0., 1.) * 100.).round() as u32
}
/// Change the sound of the PC and read it back. Nothing without an output,
/// and nothing in a process that is not armed.
pub fn set_pc_sound(change: Sound) -> Option<Heard> {
    if !armed() {
        return None;
    }
    let read = || unsafe {
        let v = endpoint_volume(eRender).ok()?;
        Some(Loudness {
            level: hundredths(v.GetMasterVolumeLevelScalar().ok()?),
            muted: v.GetMute().ok()?.as_bool(),
        })
    };
    let was = read()?;
    let meant = change.from(was);
    let v = endpoint_volume(eRender).ok()?;
    unsafe {
        if meant.level != was.level {
            let _ = v.SetMasterVolumeLevelScalar(scalar(meant.level), std::ptr::null());
        }
        if meant.muted != was.muted {
            let _ = v.SetMute(meant.muted, std::ptr::null());
        }
    }
    Some(Heard {
        was,
        meant,
        now: read()?,
        active: true,
    })
}
/// Change every sound these processes have open and read each one back. One
/// app can have several, on more than one output. Nothing in a process that
/// is not armed.
pub fn set_app_sound(pids: &[u32], change: Sound) -> Option<Vec<Heard>> {
    armed().then(|| change_sessions(pids, change))
}
fn change_sessions(pids: &[u32], change: Sound) -> Vec<Heard> {
    let read = |v: &ISimpleAudioVolume| unsafe {
        Some(Loudness {
            level: hundredths(v.GetMasterVolume().ok()?),
            muted: v.GetMute().ok()?.as_bool(),
        })
    };
    let name = |info: &IAudioSessionControl2| unsafe {
        info.GetSessionInstanceIdentifier()
            .ok()
            .map(discovery::take)
    };
    let mut all: Vec<(String, Heard)> = vec![];
    each_session(|_, pid, info, volume| {
        if !pids.contains(&pid) {
            return;
        }
        let (Some(id), Some(was)) = (name(info), read(volume)) else {
            return;
        };
        // Each moves from where it is. Were they all set to one level, a
        // silent one that stands high would make "down" louder.
        let meant = change.from(was);
        unsafe {
            if meant.level != was.level {
                let _ = volume.SetMasterVolume(scalar(meant.level), std::ptr::null());
            }
            if meant.muted != was.muted {
                let _ = volume.SetMute(meant.muted, std::ptr::null());
            }
        }
        all.push((
            id,
            Heard {
                was,
                meant,
                now: was,
                active: unsafe { info.GetState() } == Ok(AudioSessionStateActive),
            },
        ));
    });
    // Asked anew, not from what was just set. One that has gone meanwhile
    // has no sound left to speak of.
    let mut heard = vec![];
    each_session(|_, pid, info, volume| {
        if !pids.contains(&pid) {
            return;
        }
        let id = name(info);
        if let Some((_, h)) = all.iter().find(|(i, _)| Some(i) == id.as_ref()) {
            if let Some(now) = read(volume) {
                heard.push(Heard { now, ..*h })
            }
        }
    });
    heard
}
/// Carry out a change. Refused unless the session is armed and the action
/// passes `check` against what was last read.
pub fn apply(action: &Action, known: &Hardware) -> bool {
    if !armed() || action.check(known).is_err() {
        return false;
    }
    unsafe {
        match action {
            Action::OutputDevice { id } | Action::InputDevice { id } => set_default(id).is_ok(),
            Action::Volume { level } => endpoint_volume(eRender).is_ok_and(|v| {
                v.SetMasterVolumeLevelScalar(*level as f32 / 100., std::ptr::null())
                    .is_ok()
            }),
            Action::Mute { on } => {
                endpoint_volume(eRender).is_ok_and(|v| v.SetMute(*on, std::ptr::null()).is_ok())
            }
            Action::MicMute { on } => {
                endpoint_volume(eCapture).is_ok_and(|v| v.SetMute(*on, std::ptr::null()).is_ok())
            }
            Action::AppVolume { pid, level } => {
                let mut done = false;
                each_session(|_, id, _, volume| {
                    if id == *pid {
                        done |= volume
                            .SetMasterVolume(*level as f32 / 100., std::ptr::null())
                            .is_ok()
                    }
                });
                done
            }
            Action::AppMute { pid, on } => {
                let mut done = false;
                each_session(|_, id, _, volume| {
                    if id == *pid {
                        done |= volume.SetMute(*on, std::ptr::null()).is_ok()
                    }
                });
                done
            }
            Action::Brightness { monitor, level } => set_brightness(monitor, *level),
            Action::DarkMode { scope, dark } => set_dark(*scope, *dark),
            Action::Power { kind, .. } => power(*kind),
            Action::Media { key } => media(*key),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn known() -> Hardware {
        Hardware {
            outputs: vec![AudioDevice {
                id: "{out}".into(),
                name: "Speakers".into(),
                default: true,
            }],
            inputs: vec![AudioDevice {
                id: "{in}".into(),
                name: "Microphone".into(),
                default: true,
            }],
            mic_muted: Some(false),
            sessions: vec![AudioSession {
                pid: 4242,
                name: "Vivaldi".into(),
                volume: 80,
                ..Default::default()
            }],
            monitors: vec![
                MonitorInfo {
                    device: r"\\.\DISPLAY1".into(),
                    ddc: true,
                    brightness: Some(20),
                    range: (0, 100),
                    ..Default::default()
                },
                MonitorInfo {
                    device: r"\\.\DISPLAY2".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }
    fn decode(v: serde_json::Value) -> Option<Action> {
        serde_json::from_value(v).ok()
    }
    /// Every change is decoded strictly and checked against what the shell
    /// itself listed. Nothing here touches the PC.
    #[test]
    fn actions_are_decoded_and_checked() {
        let hw = known();
        let ok = |v| decode(v).is_some_and(|a| a.check(&hw).is_ok());
        assert!(ok(json!({"action":"output_device","id":"{out}"})));
        assert!(ok(json!({"action":"input_device","id":"{in}"})));
        assert!(ok(json!({"action":"volume","level":0})));
        assert!(ok(json!({"action":"volume","level":100})));
        assert!(ok(json!({"action":"mute","on":true})));
        assert!(ok(json!({"action":"mic_mute","on":true})));
        assert!(ok(json!({"action":"app_volume","pid":4242,"level":35})));
        assert!(ok(json!({"action":"app_mute","pid":4242,"on":true})));
        assert!(ok(
            json!({"action":"brightness","monitor":r"\\.\DISPLAY1","level":45})
        ));
        assert!(ok(json!({"action":"dark_mode","scope":"Apps","dark":true})));
        assert!(ok(json!({"action":"media","key":"PlayPause"})));
        assert!(ok(
            json!({"action":"power","kind":"Lock","confirmed":false})
        ));
        assert!(ok(
            json!({"action":"power","kind":"DisplayOff","confirmed":false})
        ));
        assert!(ok(
            json!({"action":"power","kind":"Restart","confirmed":true})
        ));
        for refused in [
            // A device, app or monitor the shell did not list.
            json!({"action":"output_device","id":"{in}"}),
            json!({"action":"input_device","id":"{out}"}),
            json!({"action":"output_device","id":""}),
            json!({"action":"app_volume","pid":7,"level":35}),
            json!({"action":"app_mute","pid":0,"on":true}),
            json!({"action":"brightness","monitor":r"\\.\DISPLAY2","level":45}),
            json!({"action":"brightness","monitor":r"\\.\DISPLAY9","level":45}),
            // Out of range.
            json!({"action":"volume","level":101}),
            json!({"action":"app_volume","pid":4242,"level":900}),
            json!({"action":"brightness","monitor":r"\\.\DISPLAY1","level":101}),
            // Ending work or deleting things without the second step.
            json!({"action":"power","kind":"Restart","confirmed":false}),
            json!({"action":"power","kind":"Sleep","confirmed":false}),
            json!({"action":"power","kind":"EmptyBin","confirmed":false}),
        ] {
            assert!(!ok(refused.clone()), "{refused}")
        }
        for malformed in [
            json!({"action":"volume"}),
            json!({"action":"volume","level":-1}),
            json!({"action":"volume","level":"50"}),
            json!({"action":"volume","level":50,"extra":1}),
            json!({"action":"power","kind":"Shutdown","confirmed":true}),
            json!({"action":"power","kind":"Restart"}),
            json!({"action":"dark_mode","scope":"Everything","dark":true}),
            json!({"action":"media","key":"Stop"}),
            json!({"action":"format_disk"}),
            json!({"level":50}),
        ] {
            assert!(decode(malformed.clone()).is_none(), "{malformed}")
        }
        let mut no_mic = known();
        no_mic.mic_muted = None;
        assert!(Action::MicMute { on: true }.check(&no_mic).is_err());
        assert!(hw.any_ddc() && hw.session(4242).is_some() && hw.session(0).is_none());
    }
    /// A test process is never armed, so even a well-formed, checked action
    /// changes nothing.
    #[test]
    fn nothing_runs_unarmed() {
        assert!(!armed());
        let hw = known();
        for action in [
            Action::Volume { level: 50 },
            Action::Mute { on: true },
            Action::MicMute { on: true },
            Action::OutputDevice { id: "{out}".into() },
            Action::AppVolume {
                pid: 4242,
                level: 10,
            },
            Action::Brightness {
                monitor: r"\\.\DISPLAY1".into(),
                level: 50,
            },
            Action::DarkMode {
                scope: Scope::Both,
                dark: false,
            },
            Action::Power {
                kind: Power::Lock,
                confirmed: false,
            },
            Action::Power {
                kind: Power::Restart,
                confirmed: true,
            },
            Action::Power {
                kind: Power::EmptyBin,
                confirmed: true,
            },
            Action::Media {
                key: MediaKey::PlayPause,
            },
        ] {
            assert!(action.check(&hw).is_ok());
            assert!(!apply(&action, &hw))
        }
        assert_eq!(set_pc_sound(Sound::Mute(true)), None);
        assert_eq!(set_app_sound(&[4242], Sound::Level(10)), None);
        assert!(!armed())
    }
    #[test]
    fn a_change_of_sound_starts_from_what_is_heard() {
        let at = |level, muted| Loudness { level, muted };
        assert_eq!(Sound::Level(30).from(at(80, false)), at(30, false));
        assert_eq!(Sound::By(10).from(at(95, false)), at(100, false));
        assert_eq!(Sound::By(-10).from(at(5, false)), at(0, false));
        // Louder, or a level, is asked for to be heard. Quieter is not.
        assert_eq!(Sound::By(10).from(at(20, true)), at(30, false));
        assert_eq!(Sound::Level(30).from(at(20, true)), at(30, false));
        assert_eq!(Sound::By(-10).from(at(20, true)), at(10, true));
        assert_eq!(Sound::Mute(true).from(at(20, false)), at(20, true));
        let heard = |now| Heard {
            meant: at(30, false),
            now,
            ..Default::default()
        };
        assert!(heard(at(31, false)).done());
        assert!(!heard(at(80, false)).done() && !heard(at(30, true)).done());
    }
    /// Not a test: a program with two silent sounds open, for the next one.
    /// Windows keeps nothing of their volume.
    #[test]
    #[ignore = "The program the next test starts"]
    fn silent_stand_in() {
        if std::env::var("SABLE_SILENT").is_err() {
            return;
        }
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            let device = devices()
                .and_then(|d| d.GetDefaultAudioEndpoint(eRender, eConsole))
                .unwrap();
            let mut open = vec![];
            for i in 0..2 {
                let client: IAudioClient = device.Activate(CLSCTX_ALL, None).unwrap();
                let format = client.GetMixFormat().unwrap();
                let session = GUID::from_u128(0x5ab1e000_0000_4000_8000_0000000000a0 + i);
                client
                    .Initialize(
                        AUDCLNT_SHAREMODE_SHARED,
                        AUDCLNT_STREAMFLAGS_NOPERSIST,
                        10_000_000,
                        0,
                        format,
                        Some(&session),
                    )
                    .unwrap();
                CoTaskMemFree(Some(format as _));
                open.push(client);
            }
            std::thread::sleep(std::time::Duration::from_secs(20));
        }
    }
    /// Every sound of one program is changed and read back, on a program of
    /// this test's own. No other sound on the PC moves.
    #[test]
    fn every_sound_of_a_program_is_set_and_read_back() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        if endpoints(true).is_empty() {
            return;
        }
        struct Child(std::process::Child);
        impl Drop for Child {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let child = Child(
            std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "hardware::tests::silent_stand_in", "--ignored"])
                .env("SABLE_SILENT", "1")
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap(),
        );
        let pid = child.0.id();
        let of = |change| change_sessions(&[pid], change);
        let began = std::time::Instant::now();
        while of(Sound::By(0)).len() < 2 {
            assert!(began.elapsed().as_secs() < 15, "no sound came up");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let before = sessions();
        // One of the two is set apart first.
        let mut first = true;
        each_session(|_, id, _, volume| {
            if id == pid && std::mem::take(&mut first) {
                unsafe { volume.SetMasterVolume(0.4, std::ptr::null()).unwrap() }
            }
        });
        let levels = |heard: Vec<Heard>| {
            assert!(heard.iter().all(Heard::done), "{heard:?}");
            let mut n: Vec<_> = heard.iter().map(|h| (h.now.level, h.now.muted)).collect();
            n.sort_unstable();
            n
        };
        assert_eq!(levels(of(Sound::By(-10))), [(30, false), (90, false)]);
        assert_eq!(levels(of(Sound::Mute(true))), [(30, true), (90, true)]);
        assert_eq!(levels(of(Sound::Level(55))), [(55, false), (55, false)]);
        // A program without sound is no success.
        assert!(change_sessions(&[std::process::id()], Sound::Level(1)).is_empty());
        for s in sessions().iter().filter(|s| s.pid != pid) {
            if let Some(was) = before.iter().find(|b| b.pid == s.pid) {
                assert_eq!((s.volume, s.muted), (was.volume, was.muted));
            }
        }
    }
    #[test]
    fn dark_mode_split_and_media_keys() {
        // Dark writes 0. Each scope writes only its own value.
        assert_eq!(dark_writes(Scope::Apps, true), [("AppsUseLightTheme", 0)]);
        assert_eq!(
            dark_writes(Scope::Windows, false),
            [("SystemUsesLightTheme", 1)]
        );
        assert_eq!(
            dark_writes(Scope::Both, true),
            [("AppsUseLightTheme", 0), ("SystemUsesLightTheme", 0)]
        );
        assert_eq!(MediaKey::Prev.virtual_key(), 0xB1);
        assert_eq!(MediaKey::PlayPause.virtual_key(), 0xB3);
        assert_eq!(MediaKey::Next.virtual_key(), 0xB0);
        assert!(Power::Restart.needs_confirmation() && Power::EmptyBin.needs_confirmation());
        assert!(Power::ShutDown.needs_confirmation() && Power::SignOut.needs_confirmation());
        assert!(!Power::Lock.needs_confirmation() && !Power::DisplayOff.needs_confirmation());
    }
    #[test]
    fn names_and_brightness_math() {
        assert_eq!(
            monitor_name("ED273UR", "Generic PnP Monitor", 0, true),
            "ED273UR"
        );
        assert_eq!(monitor_name("", "Dell U2720Q", 1, false), "Dell U2720Q");
        assert_eq!(
            monitor_name("", "Generic PnP Monitor", 0, true),
            "Main monitor"
        );
        assert_eq!(
            monitor_name(" ", "Generic PnP Monitor", 1, false),
            "Second monitor"
        );
        assert_eq!(monitor_name("", "", 2, false), "Monitor 3");
        assert_eq!(to_percent(0, 20, 100), 20);
        assert_eq!(to_percent(10, 60, 110), 50);
        assert_eq!(to_percent(5, 5, 5), 0);
        assert_eq!(from_percent(10, 110, 50), 60);
        assert_eq!(from_percent(0, 255, 100), 255);
        assert_eq!(from_percent(0, 255, 400), 255);
        for p in 0..=100 {
            assert_eq!(to_percent(0, from_percent(0, 100, p), 100), p)
        }
        assert_eq!(session_name("", r"C:\Apps\vivaldi.exe"), "Vivaldi");
        assert_eq!(
            session_name("@%SystemRoot%\\x.dll,-1", r"C:\discord.exe"),
            "Discord"
        );
        assert_eq!(session_name("Spotify Premium", "x.exe"), "Spotify Premium");
        assert_eq!(session_name("", ""), "Unknown app");
    }
    /// Read-only probes of the real PC. They list what is there and change
    /// nothing, so they run anywhere, including a PC with no sound card.
    #[test]
    fn live_reads_change_nothing() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let before = dark();
        let hw = read(None);
        assert_eq!((hw.dark_apps, hw.dark_windows), before);
        assert_eq!(dark(), before);
        for list in [&hw.outputs, &hw.inputs] {
            assert!(list.iter().filter(|d| d.default).count() <= 1);
            assert!(list.iter().all(|d| !d.id.is_empty() && !d.name.is_empty()))
        }
        assert_eq!(hw.outputs.is_empty(), hw.volume.is_none());
        assert!(hw.volume.is_none_or(|v| v <= 100));
        assert!(hw.sessions.iter().all(|s| s.pid != 0 && s.volume <= 100));
        for m in &hw.monitors {
            assert!(!m.name.is_empty() && m.device.starts_with(r"\\.\"));
            assert_eq!(m.ddc, m.brightness.is_some());
            assert!(m.brightness.is_none_or(|b| b <= 100))
        }
        assert!(hw.monitors.iter().filter(|m| m.primary).count() <= 1);
        assert!(!armed())
    }
}
