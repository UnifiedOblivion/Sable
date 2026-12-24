use super::*;
use windows::{
    core::{w, PCWSTR},
    Devices::Radios::*,
    Win32::{
        Devices::{Display::*, FunctionDiscovery::PKEY_Device_FriendlyName},
        Media::Audio::{Endpoints::IAudioEndpointVolume, *},
        System::{
            Com::{StructuredStorage::*, *},
            Registry::*,
        },
    },
};

/// One text per control: 0 Wi-Fi, 1 Bluetooth, 2 Dark Mode, 3 Brightness,
/// 7 output device, 8 input device, 9 volume, 10 mute, 12 microphone mute.
pub type States = [String; 13];
pub fn unknown() -> States {
    std::array::from_fn(|_| "Settings".into())
}
fn on(v: bool) -> String {
    if v { "On" } else { "Off" }.into()
}
const THEME: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
fn theme(k: PCWSTR) -> Option<u32> {
    number(THEME, k)
}
/// How large somebody has Windows make its text: 1, and up to 2.25.
pub fn text_size() -> f32 {
    let percent = number(
        w!("Software\\Microsoft\\Accessibility"),
        w!("TextScaleFactor"),
    );
    percent.unwrap_or(100).clamp(100, 225) as f32 / 100.
}
fn number(key: PCWSTR, k: PCWSTR) -> Option<u32> {
    let mut value = 0u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            k,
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
/// Only read the Windows personalization flag. Missing values keep the
/// normal Sable material so older versions of Windows still work.
pub fn reduced_transparency() -> bool {
    theme(w!("EnableTransparency")) == Some(0)
}
/// The other look for apps and Windows together, written by the one place
/// that writes it. Half of it is taken back.
fn dark() -> Option<()> {
    use hardware::{Action, Scope};
    let was = theme(w!("AppsUseLightTheme"))? == 0;
    let set = |scope, dark| hardware::apply(&Action::DarkMode { scope, dark }, &Default::default());
    if set(Scope::Both, !was) {
        return Some(());
    }
    set(Scope::Apps, was);
    None
}
fn radio(i: usize) -> Option<(Radio, bool)> {
    let r = radio_of(match i {
        0 => RadioKind::WiFi,
        1 => RadioKind::Bluetooth,
        _ => return None,
    })?;
    match r.State().ok()? {
        RadioState::On => Some((r, true)),
        RadioState::Off => Some((r, false)),
        _ => None,
    }
}
/// The radio of a kind: one that is on or off before one that is neither.
pub(crate) fn radio_of(kind: RadioKind) -> Option<Radio> {
    let mut other = None;
    for r in Radio::GetRadiosAsync().ok()?.join().ok()? {
        if r.Kind() == Ok(kind) {
            match r.State() {
                Ok(RadioState::On | RadioState::Off) => return Some(r),
                _ => other = Some(r),
            }
        }
    }
    other
}
/// Switch a radio. Only what the person asked for gets here.
pub(crate) fn set_radio(radio: &Radio, on: bool) -> Option<()> {
    if !hardware::armed() {
        return None;
    }
    if Radio::RequestAccessAsync().ok()?.join().ok()? != RadioAccessStatus::Allowed {
        return None;
    }
    let to = if on { RadioState::On } else { RadioState::Off };
    (radio.SetStateAsync(to).ok()?.join().ok()? == RadioAccessStatus::Allowed).then_some(())
}
fn endpoint(flow: EDataFlow) -> Result<IMMDevice> {
    unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)?;
        devices.GetDefaultAudioEndpoint(flow, eConsole)
    }
}
fn volume() -> Result<IAudioEndpointVolume> {
    unsafe { endpoint(eRender)?.Activate(CLSCTX_ALL, None) }
}
fn friendly_of(device: &IMMDevice) -> Result<String> {
    unsafe {
        let mut v = device
            .OpenPropertyStore(STGM_READ)?
            .GetValue(&PKEY_Device_FriendlyName)?;
        let name = PropVariantToStringAlloc(&v).map(discovery::take);
        let _ = PropVariantClear(&mut v);
        name
    }
}
/// The monitors behind a screen, open for questions over their cable.
pub(crate) struct Monitors(Vec<PHYSICAL_MONITOR>);
impl Drop for Monitors {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyPhysicalMonitors(&self.0);
        }
    }
}
impl Monitors {
    pub(crate) fn of(h: HMONITOR) -> Option<Self> {
        let mut n = 0;
        unsafe {
            GetNumberOfPhysicalMonitorsFromHMONITOR(h, &mut n).ok()?;
            let mut handles = vec![PHYSICAL_MONITOR::default(); n as usize];
            GetPhysicalMonitorsFromHMONITOR(h, &mut handles).ok()?;
            Some(Self(handles))
        }
    }
    /// The first that answers: its handle, and the least, the present and
    /// the most of its brightness or its contrast.
    pub(crate) fn ask(&self, contrast: bool) -> Option<(HANDLE, [u32; 3])> {
        self.0.iter().find_map(|m| {
            let (mut lo, mut value, mut hi) = (0, 0, 0);
            let h = m.hPhysicalMonitor;
            let answered = unsafe {
                if contrast {
                    GetMonitorContrast(h, &mut lo, &mut value, &mut hi)
                } else {
                    GetMonitorBrightness(h, &mut lo, &mut value, &mut hi)
                }
            };
            (answered != 0 && hi > lo).then_some((h, [lo, value, hi]))
        })
    }
}
fn brightness(set: Option<u32>) -> Option<u32> {
    let h = unsafe { MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY) };
    let monitors = Monitors::of(h)?;
    let (monitor, [lo, mut value, hi]) = monitors.ask(false)?;
    if let Some(p) = set {
        value = lo + ((hi - lo) as f64 * p as f64 / 100.).round() as u32;
        if unsafe { SetMonitorBrightness(monitor, value) } == 0 {
            return None;
        }
    }
    Some(((value.clamp(lo, hi) - lo) as f64 * 100. / (hi - lo) as f64).round() as u32)
}
pub fn read() -> States {
    let mut s = unknown();
    if let Ok(radios) = Radio::GetRadiosAsync().and_then(|op| op.join()) {
        let mut found = [None::<Option<bool>>; 2];
        for r in radios {
            let slot = match r.Kind() {
                Ok(RadioKind::WiFi) => 0,
                Ok(RadioKind::Bluetooth) => 1,
                _ => continue,
            };
            if found[slot].is_some() {
                continue;
            }
            match r.State() {
                Ok(RadioState::On) => found[slot] = Some(Some(true)),
                Ok(RadioState::Off) => found[slot] = Some(Some(false)),
                Ok(_) => {}
                Err(_) => found[slot] = Some(None),
            }
            if found[0].is_some() && found[1].is_some() {
                break;
            }
        }
        for (i, state) in found.into_iter().enumerate() {
            if let Some(Some(enabled)) = state {
                s[i] = on(enabled);
            }
        }
    }
    if let Some(value) = theme(w!("AppsUseLightTheme")) {
        s[2] = on(value == 0)
    }
    if let Some(value) = brightness(None) {
        s[3] = format!("{value}%")
    }
    unsafe {
        if let Ok(devices) = CoCreateInstance::<_, IMMDeviceEnumerator>(
            &MMDeviceEnumerator,
            None,
            CLSCTX_INPROC_SERVER,
        ) {
            if let Ok(render) = devices.GetDefaultAudioEndpoint(eRender, eConsole) {
                if let Ok(name) = friendly_of(&render) {
                    s[7] = name;
                }
                if let Ok(ep) = render.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                    if let Ok(n) = ep.GetMasterVolumeLevelScalar() {
                        s[9] = format!("{:.0}%", n * 100.);
                    }
                    if let Ok(m) = ep.GetMute() {
                        s[10] = on(m.as_bool());
                    }
                }
            }
            if let Ok(capture) = devices.GetDefaultAudioEndpoint(eCapture, eConsole) {
                if let Ok(name) = friendly_of(&capture) {
                    s[8] = name;
                }
                if let Ok(m) = capture
                    .Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
                    .and_then(|ep| ep.GetMute())
                {
                    s[12] = on(m.as_bool());
                }
            }
        }
    }
    s
}
fn microphone() -> Result<IAudioEndpointVolume> {
    unsafe { endpoint(eCapture)?.Activate(CLSCTX_ALL, None) }
}
#[derive(Debug, PartialEq)]
enum Action {
    Toggle(usize),
    Level(usize, u32),
}
fn parse(i: usize, value: &str) -> Option<Action> {
    match i {
        0..=2 | 10 | 12 if value.is_empty() => Some(Action::Toggle(i)),
        3 | 9 => value
            .trim()
            .trim_end_matches('%')
            .parse()
            .ok()
            .filter(|v| *v <= 100)
            .map(|v| Action::Level(i, v)),
        _ => None,
    }
}
// Only called from explicit interactive actions. Proofs use read() exclusively,
// and an unarmed process changes nothing even if it gets here.
pub fn apply(i: usize, value: &str) -> Option<()> {
    if !hardware::armed() {
        return None;
    }
    match parse(i, value)? {
        Action::Toggle(2) => dark(),
        Action::Toggle(12) => unsafe {
            let ep = microphone().ok()?;
            ep.SetMute(!ep.GetMute().ok()?.as_bool(), std::ptr::null())
                .ok()
        },
        Action::Toggle(10) => unsafe {
            let ep = volume().ok()?;
            ep.SetMute(!ep.GetMute().ok()?.as_bool(), std::ptr::null())
                .ok()
        },
        Action::Toggle(index) => {
            let (r, enabled) = radio(index)?;
            set_radio(&r, !enabled)
        }
        Action::Level(3, n) => brightness(Some(n)).map(|_| ()),
        Action::Level(_, n) => unsafe {
            volume()
                .ok()?
                .SetMasterVolumeLevelScalar(n as f32 / 100., std::ptr::null())
                .ok()
        },
    }
}
#[test]
fn operations() {
    assert_eq!(parse(9, "45%"), Some(Action::Level(9, 45)));
    assert_eq!(parse(2, ""), Some(Action::Toggle(2)));
    assert_eq!(parse(12, ""), Some(Action::Toggle(12)));
    for (i, v) in [
        (9, "101"),
        (3, "-1"),
        (10, "0"),
        (6, ""),
        (9, ""),
        (12, "1"),
    ] {
        assert_eq!(parse(i, v), None)
    }
    assert_eq!(on(false), "Off");
    // A test process is never armed: a well-formed change still does nothing.
    assert!(!hardware::armed());
    for (i, v) in [(2, ""), (10, ""), (12, ""), (9, "45"), (3, "50")] {
        assert_eq!(apply(i, v), None)
    }
}

use windows::Win32::NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp};
#[derive(Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct Network {
    pub has_wifi: bool,
    pub ethernet: Option<EthernetInfo>,
}
#[derive(Clone, PartialEq, Eq, serde::Serialize)]
pub struct EthernetInfo {
    pub name: String,
    pub connected: bool,
    pub speed: String,
}
fn adapters(rows: &[MIB_IF_ROW2]) -> Network {
    // The low bit is HardwareInterface. Exclude VPN, virtual switch and loopback rows.
    let physical = || {
        rows.iter()
            .filter(|r| r.InterfaceAndOperStatusFlags._bitfield & 1 != 0)
    };
    let has_wifi = physical().any(|r| r.Type == IF_TYPE_IEEE80211);
    let ethernet = physical()
        .filter(|r| r.Type == IF_TYPE_ETHERNET_CSMACD)
        .max_by_key(|r| (r.OperStatus == IfOperStatusUp, r.ReceiveLinkSpeed))
        .map(|r| {
            let name = String::from_utf16_lossy(r.Alias.split(|c| *c == 0).next().unwrap());
            let connected = r.OperStatus == IfOperStatusUp;
            let speed = match r.ReceiveLinkSpeed {
                _ if !connected => "Disconnected".into(),
                0 | u64::MAX => "Connected".into(),
                b if b >= 1_000_000_000 => format!("{} Gbps", b as f64 / 1e9),
                b => format!("{} Mbps", b / 1_000_000),
            };
            EthernetInfo {
                name,
                connected,
                speed,
            }
        });
    Network { has_wifi, ethernet }
}
/// The network adapters alone: one table read, and no question put to any
/// radio, monitor or audio device.
pub fn network() -> Network {
    let mut network = Network::default();
    unsafe {
        let mut t = std::ptr::null_mut();
        if GetIfTable2(&mut t).is_ok() && !t.is_null() {
            network = adapters(std::slice::from_raw_parts(
                std::ptr::addr_of!((*t).Table).cast(),
                (*t).NumEntries as usize,
            ));
            FreeMibTable(t.cast());
        }
    }
    network
}
pub fn hardware() -> (States, Network) {
    let states = read();
    let mut network = Network::default();
    unsafe {
        let mut t = std::ptr::null_mut();
        if GetIfTable2(&mut t).is_ok() && !t.is_null() {
            network = adapters(std::slice::from_raw_parts(
                std::ptr::addr_of!((*t).Table).cast(),
                (*t).NumEntries as usize,
            ));
            FreeMibTable(t.cast());
        }
    }
    network.has_wifi |= states[0] != "Settings";
    (states, network)
}
pub const CONTROLS: [(usize, &str); 6] = [
    (2, "Dark Mode"),
    (9, "Volume"),
    (11, "Ethernet"),
    (0, "Wi-Fi"),
    (1, "Bluetooth"),
    (3, "Brightness"),
];
use preferences::ControlId;
/// The slot a control reads its state from, and acts through. Slots past the
/// state table are actions with nothing to read.
pub fn slot(id: ControlId) -> usize {
    match id {
        ControlId::WiFi => 0,
        ControlId::Bluetooth => 1,
        ControlId::DarkMode => 2,
        ControlId::Brightness => 3,
        ControlId::OutputDevice => 7,
        ControlId::Volume => 9,
        ControlId::Ethernet => 11,
        ControlId::MicMute => 12,
        ControlId::Media => 13,
        ControlId::Lock => 14,
        ControlId::DisplayOff => 15,
    }
}
impl Network {
    pub fn status(&self, s: &States, i: usize) -> Option<String> {
        match i {
            11 => Some(self.ethernet.as_ref()?.speed.clone()),
            0 if !self.has_wifi => None,
            0 => Some(s[0].clone()),
            13..=15 => Some(String::new()),
            _ if s[i] != "Settings" => Some(s[i].clone()),
            _ => None,
        }
    }
    /// What a control shows on this PC, or nothing when the hardware it
    /// needs is absent: no Wi-Fi tile on a wired desktop, no brightness
    /// without a monitor that answers.
    pub fn available(&self, s: &States, id: ControlId) -> Option<String> {
        self.status(s, slot(id))
    }
}
#[test]
fn absent_hardware_is_hidden() {
    let mut s = unknown();
    let wired = Network {
        has_wifi: false,
        ethernet: Some(EthernetInfo {
            name: "Ethernet 2".into(),
            connected: true,
            speed: "2.5 Gbps".into(),
        }),
    };
    // Nothing answered yet: only the wired link and the plain actions show.
    for &id in ControlId::ALL {
        let shown = wired.available(&s, id).is_some();
        assert_eq!(
            shown,
            matches!(
                id,
                ControlId::Ethernet | ControlId::Media | ControlId::Lock | ControlId::DisplayOff
            ),
            "{id:?}"
        )
    }
    (s[2], s[9], s[7], s[12]) = ("On".into(), "40%".into(), "Speakers".into(), "Off".into());
    for id in [
        ControlId::DarkMode,
        ControlId::Volume,
        ControlId::OutputDevice,
        ControlId::MicMute,
    ] {
        assert!(wired.available(&s, id).is_some(), "{id:?}")
    }
    // No radio, no DDC/CI monitor: these stay hidden.
    for id in [ControlId::WiFi, ControlId::Bluetooth, ControlId::Brightness] {
        assert!(wired.available(&s, id).is_none(), "{id:?}")
    }
    assert_eq!(
        wired.available(&s, ControlId::Ethernet).unwrap(),
        "2.5 Gbps"
    );
    assert!(Network::default()
        .available(&s, ControlId::Ethernet)
        .is_none());
    let mut slots: Vec<_> = ControlId::ALL.iter().map(|id| slot(*id)).collect();
    slots.sort();
    slots.dedup();
    assert_eq!(slots.len(), ControlId::ALL.len())
}
#[test]
fn wired_only() {
    let mut r = MIB_IF_ROW2 {
        Type: IF_TYPE_ETHERNET_CSMACD,
        OperStatus: IfOperStatusUp,
        ReceiveLinkSpeed: 2_500_000_000,
        ..Default::default()
    };
    r.InterfaceAndOperStatusFlags._bitfield = 1;
    let n = adapters(&[
        r,
        MIB_IF_ROW2 {
            Type: IF_TYPE_IEEE80211,
            ..Default::default()
        },
    ]);
    assert!(!n.has_wifi);
    assert_eq!(n.ethernet.unwrap().speed, "2.5 Gbps");
    r.Type = IF_TYPE_IEEE80211;
    assert!(adapters(&[r]).has_wifi);
    assert!(adapters(&[]).ethernet.is_none());
}

// Read only the default input's level meter while the user has requested
// listening. No capture stream, recorded samples or device setting changes.
pub struct VoiceMeter(Endpoints::IAudioMeterInformation);
impl VoiceMeter {
    pub fn input() -> Option<Self> {
        unsafe {
            Some(Self(
                endpoint(eCapture).ok()?.Activate(CLSCTX_ALL, None).ok()?,
            ))
        }
    }
    pub fn level(&self) -> Option<f32> {
        unsafe {
            self.0
                .GetPeakValue()
                .ok()
                .map(|v| (v * 4.).clamp(0., 1.).sqrt())
        }
    }
}
