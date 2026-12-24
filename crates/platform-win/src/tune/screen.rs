//! Screens: how bright, how large, how fast, which way up and which first.
//!
//! "The screen" is the one the window in front is on. A state begins with
//! that screen's name, so that the way back leads to the same one, wherever
//! the person is by then.
use super::doors::{bit, flag, on};
use super::*;
use crate::{screens, settings::Monitors};
use windows::{
    core::{BSTR, HSTRING},
    Win32::{
        Devices::Display::*,
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, Ole::*, Variant::*, Wmi::*},
        UI::WindowsAndMessaging::GetForegroundWindow,
    },
};

fn text(units: &[u16]) -> String {
    let end = units.iter().position(|c| *c == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}
/// The screen the person looks at, by Windows' name for it.
fn here() -> Res<String> {
    let front = unsafe { MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY) };
    screens::handles()
        .into_iter()
        .find(|(h, _)| *h == front)
        .map(|(_, info)| text(&info.szDevice))
        .ok_or(Fault::NotHere("a display"))
}
fn handle(device: &str) -> Res<HMONITOR> {
    screens::handles()
        .into_iter()
        .find(|(_, info)| text(&info.szDevice) == device)
        .map(|(h, _)| h)
        .ok_or(Fault::NotHere("that display connected"))
}
/// The screen a state is about, and the rest of it.
fn parts(state: &str) -> Res<(&str, &str)> {
    state.split_once(' ').ok_or(Fault::Page)
}

/// Brightness of a built-in panel, by the driver that dims it.
pub struct Panel;
fn wmi() -> Res<IWbemServices> {
    let none = BSTR::new();
    unsafe {
        let at: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let place = BSTR::from(r"ROOT\WMI");
        let to = at.ConnectServer(&place, &none, &none, &none, 0, &none, None)?;
        const WINNT: u32 = 10;
        CoSetProxyBlanket(
            &to,
            WINNT,
            0,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )?;
        Ok(to)
    }
}
/// The first object of a class. A PC without a panel has none.
fn first(wmi: &IWbemServices, query: &str) -> Res<IWbemClassObject> {
    let (mut found, mut n) = ([None], 0);
    unsafe {
        let how = WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY;
        let all = wmi.ExecQuery(&BSTR::from("WQL"), &BSTR::from(query), how, None)?;
        let _ = all.Next(2000, &mut found, &mut n);
    }
    let [one] = found;
    one.ok_or(Fault::NotHere("a built-in display"))
}
fn field(o: &IWbemClassObject, name: &str) -> Res<VARIANT> {
    let mut v = VARIANT::default();
    unsafe { o.Get(&HSTRING::from(name), 0, &mut v, None, None)? };
    Ok(v)
}
impl Door for Panel {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let query = "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE";
        let now = field(&first(&wmi()?, query)?, "CurrentBrightness")?;
        // A byte by its class, which WMI hands over as one.
        let n = u32::try_from(&now).or_else(|_| unsafe { VariantToUInt32(&now) })?;
        Ok(n.min(100).to_string())
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let level: u8 = state.parse().map_err(|_| Fault::Page)?;
        let wmi = wmi()?;
        let query = "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE";
        let panel = first(&wmi, query)?;
        unsafe {
            let class = BSTR::from("WmiMonitorBrightnessMethods");
            let method = BSTR::from("WmiSetBrightness");
            let mut shape = None;
            wmi.GetObject(&class, Default::default(), None, Some(&mut shape), None)?;
            let mut arguments = None;
            let none = std::ptr::null_mut();
            shape
                .ok_or(Fault::Page)?
                .GetMethod(&method, 0, &mut arguments, none)?;
            let arguments = arguments.ok_or(Fault::Page)?.SpawnInstance(0)?;
            arguments.Put(&HSTRING::from("Timeout"), 0, &VARIANT::from(0i32), 0)?;
            arguments.Put(&HSTRING::from("Brightness"), 0, &VARIANT::from(level), 0)?;
            let path = BSTR::try_from(&field(&panel, "__PATH")?)?;
            wmi.ExecMethod(
                &path,
                &method,
                Default::default(),
                None,
                &arguments,
                None,
                None,
            )?;
        }
        Ok(())
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        let Value::To(n) = want else {
            return Err(Fault::Page);
        };
        // Panels know a list of levels, and take the nearest by themselves.
        Ok(levels()
            .into_iter()
            .min_by_key(|l| (i32::from(*l) - n).abs())
            .map_or(*n, i32::from)
            .to_string())
    }
    fn means(&self, state: &str) -> Option<Value> {
        Some(Value::To(state.parse().ok()?))
    }
    fn next(&self, now: &str, up: bool) -> Option<i32> {
        let now: i32 = now.parse().ok()?;
        beside(levels().into_iter().map(i32::from), now, up)
    }
}
fn levels() -> Vec<u8> {
    let query = "SELECT Level FROM WmiMonitorBrightness WHERE Active=TRUE";
    let list = || {
        let v = field(&first(&wmi().ok()?, query).ok()?, "Level").ok()?;
        // An array of bytes by its class. Anything else is no list.
        unsafe {
            let inner = &v.Anonymous.Anonymous;
            if inner.vt != VARENUM(VT_ARRAY.0 | VT_UI1.0) {
                return None;
            }
            let array = inner.Anonymous.parray;
            let n = SafeArrayGetUBound(array, 1).ok()? + 1;
            let mut data = std::ptr::null_mut();
            SafeArrayAccessData(array, &mut data).ok()?;
            let all = std::slice::from_raw_parts(data.cast::<u8>(), n.max(0) as usize).to_vec();
            let _ = SafeArrayUnaccessData(array);
            Some(all)
        }
    };
    list().unwrap_or_default()
}
/// The nearest number above or below.
fn beside(all: impl Iterator<Item = i32>, now: i32, up: bool) -> Option<i32> {
    if up {
        all.filter(|n| *n > now).min()
    } else {
        all.filter(|n| *n < now).max()
    }
}

/// Brightness or contrast (`true`) of a monitor, over its cable. The state
/// is the monitor's own number between its own two ends.
pub struct Ddc(pub bool);
impl Ddc {
    fn of(&self, device: &str) -> Res<String> {
        let monitors = Monitors::of(handle(device)?).ok_or(Fault::NotHere(
            "a monitor that supports brightness controls",
        ))?;
        let (_, [lo, value, hi]) = monitors.ask(self.0).ok_or(Fault::NotHere(
            "a monitor that supports brightness controls",
        ))?;
        Ok(format!("{device} {value} {lo} {hi}"))
    }
    fn numbers(rest: &str) -> Res<[i32; 3]> {
        let all: Vec<_> = rest.split(' ').filter_map(|n| n.parse().ok()).collect();
        <[i32; 3]>::try_from(all).map_err(|_| Fault::Page)
    }
}
impl Door for Ddc {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        self.of(&here()?)
    }
    fn again(&self, like: &str) -> Res<String> {
        self.of(parts(like)?.0)
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let (device, rest) = parts(state)?;
        let [value, ..] = Self::numbers(rest)?;
        let monitors = Monitors::of(handle(device)?).ok_or(Fault::Refused)?;
        let (monitor, _) = monitors.ask(self.0).ok_or(Fault::Refused)?;
        let done = unsafe {
            if self.0 {
                SetMonitorContrast(monitor, value as u32)
            } else {
                SetMonitorBrightness(monitor, value as u32)
            }
        };
        (done != 0).then_some(()).ok_or(Fault::Refused)
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        let (device, rest) = parts(now)?;
        let ([_, lo, hi], Value::To(n)) = (Self::numbers(rest)?, want) else {
            return Err(Fault::Page);
        };
        let value = lo + (f64::from(hi - lo) * f64::from(*n) / 100.).round() as i32;
        Ok(format!("{device} {value} {lo} {hi}"))
    }
    fn means(&self, state: &str) -> Option<Value> {
        let [value, lo, hi] = Self::numbers(parts(state).ok()?.1).ok()?;
        let share = f64::from(value - lo) / f64::from((hi - lo).max(1));
        Some(Value::To((share * 100.).round() as i32))
    }
}

/// The mode a screen runs in: its size, its rate or which way up it is.
pub struct Mode(Part);
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Size,
    Rate,
    Turn,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shape {
    w: u32,
    h: u32,
    hz: u32,
    /// Quarter turns.
    turn: u32,
}
impl Shape {
    fn of(m: &DEVMODEW) -> Self {
        Self {
            w: m.dmPelsWidth,
            h: m.dmPelsHeight,
            hz: m.dmDisplayFrequency,
            // The half of the union that a screen has, and not a printer.
            turn: unsafe { m.Anonymous1.Anonymous2.dmDisplayOrientation.0 },
        }
    }
    fn parse(rest: &str) -> Res<Self> {
        let all: Vec<u32> = rest.split(' ').filter_map(|n| n.parse().ok()).collect();
        let [w, h, hz, turn] = all[..] else {
            return Err(Fault::Page);
        };
        Ok(Self { w, h, hz, turn })
    }
    fn text(self, device: &str) -> String {
        format!("{device} {} {} {} {}", self.w, self.h, self.hz, self.turn)
    }
}
fn mode(device: &str, which: ENUM_DISPLAY_SETTINGS_MODE) -> Option<DEVMODEW> {
    let mut m = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    unsafe { EnumDisplaySettingsW(&HSTRING::from(device), which, &mut m) }
        .as_bool()
        .then_some(m)
}
/// Every mode this screen offers, the way up it is now.
fn offered(device: &str) -> Vec<Shape> {
    (0..)
        .map_while(|i| mode(device, ENUM_DISPLAY_SETTINGS_MODE(i)))
        .map(|m| Shape::of(&m))
        .collect()
}
impl Mode {
    pub fn of(what: &str) -> Option<Self> {
        Some(Self(match what {
            "size" => Part::Size,
            "rate" => Part::Rate,
            "turn" => Part::Turn,
            _ => return None,
        }))
    }
    fn set(state: &str, how: CDS_TYPE) -> Res<()> {
        may()?;
        let (device, rest) = parts(state)?;
        let to = Shape::parse(rest)?;
        let mut m =
            mode(device, ENUM_CURRENT_SETTINGS).ok_or(Fault::NotHere("that display connected"))?;
        m.dmPelsWidth = to.w;
        m.dmPelsHeight = to.h;
        m.dmDisplayFrequency = to.hz;
        m.Anonymous1.Anonymous2.dmDisplayOrientation = DEVMODE_DISPLAY_ORIENTATION(to.turn);
        m.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY | DM_DISPLAYORIENTATION;
        let device = HSTRING::from(device);
        // Asked first: a mode that the screen cannot show is never tried.
        for how in [CDS_TEST, how] {
            let done = unsafe { ChangeDisplaySettingsExW(&device, Some(&m), None, how, None) };
            if done != DISP_CHANGE_SUCCESSFUL {
                return Err(Fault::Refused);
            }
        }
        Ok(())
    }
}
/// Apart from the door for a test: the mode that was meant, of those a
/// screen has.
fn choose(part: Part, want: &Value, now: Shape, all: &[Shape]) -> Res<Shape> {
    match (part, want) {
        (Part::Turn, Value::Pick(n)) => {
            let turn = u32::from(*n) & 3;
            // Lying and standing screens have their sides swapped.
            let (w, h) = if (turn ^ now.turn) & 1 == 1 {
                (now.h, now.w)
            } else {
                (now.w, now.h)
            };
            Ok(Shape { w, h, turn, ..now })
        }
        (Part::Rate, Value::To(n)) => {
            let mut rates: Vec<_> = all
                .iter()
                .filter(|s| (s.w, s.h) == (now.w, now.h) && s.hz > 1)
                .map(|s| s.hz)
                .collect();
            rates.sort();
            rates.dedup();
            // 59 and 60 are the same to people, and so are 143 and 144.
            let near = rates.iter().filter(|r| r.abs_diff(*n as u32) <= 1);
            let hz = match near.min_by_key(|r| r.abs_diff(*n as u32)) {
                Some(hz) => *hz,
                // "The highest" is the end of the table's scale.
                None if *n >= 1000 => *rates.last().ok_or(Fault::Page)?,
                None => {
                    let list: Vec<_> = rates.iter().map(u32::to_string).collect();
                    return Err(Fault::Wrong(format!("{} Hz", list.join(", "))));
                }
            };
            Ok(Shape { hz, ..now })
        }
        (Part::Size, Value::Name(said)) => {
            let mut sizes: Vec<_> = all.iter().map(|s| (s.w, s.h)).collect();
            sizes.sort_by_key(|(w, h)| std::cmp::Reverse((w * h, *w)));
            sizes.dedup();
            let numbers = said.split_once('x').and_then(|(w, h)| {
                Some((w.trim().parse::<u32>().ok()?, h.trim().parse::<u32>().ok()?))
            });
            let meant = match (said.as_str(), numbers) {
                ("highest" | "native" | "recommended" | "best", _) => sizes.first().copied(),
                (_, Some((w, h))) => [(w, h), (h, w)].into_iter().find(|s| sizes.contains(s)),
                _ => return Err(Fault::Page),
            };
            let Some((w, h)) = meant else {
                let list = sizes.iter().take(5).map(|(w, h)| format!("{w} x {h}"));
                return Err(Fault::Wrong(list.collect::<Vec<_>>().join(", ")));
            };
            // As fast as before where it can, and else as fast as it goes.
            let fast = all.iter().filter(|s| (s.w, s.h) == (w, h)).map(|s| s.hz);
            let hz = fast
                .max_by_key(|hz| (hz.abs_diff(now.hz) <= 1, *hz))
                .ok_or(Fault::Page)?;
            Ok(Shape { w, h, hz, ..now })
        }
        _ => Err(Fault::Page),
    }
}
impl Door for Mode {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        self.again(&format!("{} ", here()?))
    }
    fn again(&self, like: &str) -> Res<String> {
        let device = parts(like)?.0;
        let m =
            mode(device, ENUM_CURRENT_SETTINGS).ok_or(Fault::NotHere("that display connected"))?;
        Ok(Shape::of(&m).text(device))
    }
    fn write(&self, state: &str) -> Res<()> {
        // For this session alone. A start of Windows would undo it as well.
        Self::set(state, CDS_TYPE(0))
    }
    fn keep(&self, state: &str) -> Res<()> {
        Self::set(state, CDS_UPDATEREGISTRY)
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        let (device, rest) = parts(now)?;
        let to = choose(self.0, want, Shape::parse(rest)?, &offered(device))?;
        Ok(to.text(device))
    }
    fn means(&self, state: &str) -> Option<Value> {
        let s = Shape::parse(parts(state).ok()?.1).ok()?;
        Some(match self.0 {
            Part::Size => Value::Name(format!("{} x {}", s.w, s.h)),
            Part::Rate => Value::To(s.hz as i32),
            Part::Turn => Value::Pick(s.turn as u8 & 3),
        })
    }
    fn fits(&self, want: &str, got: &str) -> bool {
        // Windows reads 59.94 out as 59 or as 60.
        let of = |s| {
            let (device, rest) = parts(s).ok()?;
            Some((device, Shape::parse(rest).ok()?))
        };
        match (of(want), of(got)) {
            (Some((a, x)), Some((b, y))) => {
                a == b && Shape { hz: y.hz, ..x } == y && x.hz.abs_diff(y.hz) <= 1
            }
            _ => false,
        }
    }
    fn next(&self, now: &str, up: bool) -> Option<i32> {
        let (device, rest) = parts(now).ok()?;
        let s = Shape::parse(rest).ok()?;
        let all = offered(device).into_iter();
        let same = all
            .filter(|m| (m.w, m.h) == (s.w, s.h))
            .map(|m| m.hz as i32);
        beside(same, s.hz as i32, up)
    }
}

/// The active path that ends at this screen.
fn path(device: &str) -> Res<DISPLAYCONFIG_PATH_INFO> {
    unsafe {
        let (mut p, mut m) = (0, 0);
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut p, &mut m).ok()?;
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); p as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); m as usize];
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut p,
            paths.as_mut_ptr(),
            &mut m,
            modes.as_mut_ptr(),
            None,
        )
        .ok()?;
        paths.truncate(p as usize);
        paths
            .into_iter()
            .find(|p| {
                let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                    header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                        size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                        adapterId: p.sourceInfo.adapterId,
                        id: p.sourceInfo.id,
                    },
                    ..Default::default()
                };
                DisplayConfigGetDeviceInfo(&mut source.header) == 0
                    && text(&source.viewGdiDeviceName) == device
            })
            .ok_or(Fault::NotHere("that display connected"))
    }
}
/// One record about a screen, as plain numbers: some of them have no name in
/// Windows' documents. `target` asks the monitor's end of the path.
fn record<const N: usize>(
    device: &str,
    kind: i32,
    target: bool,
    set: Option<u32>,
) -> Res<[u32; N]> {
    let p = path(device)?;
    let (adapter, id) = if target {
        (p.targetInfo.adapterId, p.targetInfo.id)
    } else {
        (p.sourceInfo.adapterId, p.sourceInfo.id)
    };
    let mut all = [0u32; N];
    let head = [
        kind as u32,
        (N * 4) as u32,
        adapter.LowPart,
        adapter.HighPart as u32,
        id,
    ];
    all[..5].copy_from_slice(&head);
    let code = unsafe {
        match set {
            Some(value) => {
                may()?;
                all[5] = value;
                DisplayConfigSetDeviceInfo(all.as_ptr().cast())
            }
            None => DisplayConfigGetDeviceInfo(all.as_mut_ptr().cast()),
        }
    };
    WIN32_ERROR(code as u32).ok()?;
    Ok(all)
}

/// How large everything is. Undocumented, the same since Windows 10: how
/// many steps this screen is away from what is recommended for it.
pub struct Scale;
const SCALES: [i32; 12] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];
impl Scale {
    /// The recommended step on the list, the step now, and the last one.
    fn steps(device: &str) -> Res<[i32; 3]> {
        let all = record::<8>(device, -3, false, None)?;
        let [least, now, most] = [all[5] as i32, all[6] as i32, all[7] as i32];
        // Nobody has promised what is in it.
        let last = SCALES.len() as i32;
        if least > most || least < -last || most > last {
            return Err(Fault::Page);
        }
        Ok([-least, now.clamp(least, most) - least, most - least])
    }
}
impl Door for Scale {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        self.again(&format!("{} ", here()?))
    }
    fn again(&self, like: &str) -> Res<String> {
        let device = parts(like)?.0;
        let [_, now, last] = Self::steps(device)?;
        let at = |i: i32| SCALES.get(usize::try_from(i).ok()?);
        let (now, last) = (at(now).ok_or(Fault::Page)?, at(last).ok_or(Fault::Page)?);
        Ok(format!("{device} {now} {last}"))
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let (device, rest) = parts(state)?;
        let percent: i32 = rest
            .split(' ')
            .next()
            .and_then(|n| n.parse().ok())
            .ok_or(Fault::Page)?;
        let step = SCALES
            .iter()
            .position(|s| *s == percent)
            .ok_or(Fault::Page)?;
        let [recommended, ..] = Self::steps(device)?;
        record::<6>(device, -4, false, Some((step as i32 - recommended) as u32)).map(|_| ())
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        let (device, rest) = parts(now)?;
        let last: i32 = rest
            .split(' ')
            .nth(1)
            .and_then(|n| n.parse().ok())
            .ok_or(Fault::Page)?;
        let Value::To(n) = want else {
            return Err(Fault::Page);
        };
        // The nearest there is. What it became is said, not what was asked.
        let to = SCALES
            .iter()
            .filter(|s| **s <= last)
            .min_by_key(|s| (*s - n).abs())
            .ok_or(Fault::Page)?;
        Ok(format!("{device} {to} {last}"))
    }
    fn means(&self, state: &str) -> Option<Value> {
        let now = parts(state).ok()?.1.split(' ').next()?;
        Some(Value::To(now.parse().ok()?))
    }
    fn next(&self, now: &str, up: bool) -> Option<i32> {
        let Some(Value::To(now)) = self.means(now) else {
            return None;
        };
        beside(SCALES.into_iter(), now, up)
    }
}

/// HDR has a record of its own from 24H2 on. The older one calls a screen
/// capable that only shows more colours.
pub struct Hdr;
impl Door for Hdr {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        self.again(&format!("{} ", here()?))
    }
    fn again(&self, like: &str) -> Res<String> {
        let device = parts(like)?.0;
        let (has, is) = if build() >= 26100 {
            let all = record::<9>(device, 15, true, None)?;
            const HDR: u32 = 2;
            (all[5] >> 4 & 1 == 1, all[8] == HDR)
        } else {
            let all = record::<8>(device, 9, true, None)?;
            (all[5] & 1 == 1 && all[5] & 4 == 0, all[5] & 2 != 0)
        };
        if !has {
            return Err(Fault::NotHere("an HDR display"));
        }
        Ok(format!("{device} {}", bit(is)))
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let (device, to) = parts(state)?;
        let kind = if build() >= 26100 { 16 } else { 10 };
        record::<6>(device, kind, true, Some(u32::from(to == "1"))).map(|_| ())
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        Ok(format!("{} {}", parts(now)?.0, flag(want)?))
    }
    fn means(&self, state: &str) -> Option<Value> {
        on(parts(state).ok()?.1)
    }
}

/// One screen, the same on both, one desktop over both, or the other alone.
/// In the order of the table, as Windows numbers them.
pub struct Project;
const TOPOLOGIES: [u32; 4] = [1, 2, 4, 8];
/// Screens that are plugged in, whether they show something or not.
fn connected() -> usize {
    unsafe {
        let (mut p, mut m) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ALL_PATHS, &mut p, &mut m).is_err() {
            return 0;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); p as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); m as usize];
        let (paths_at, modes_at) = (paths.as_mut_ptr(), modes.as_mut_ptr());
        if QueryDisplayConfig(QDC_ALL_PATHS, &mut p, paths_at, &mut m, modes_at, None).is_err() {
            return 0;
        }
        let mut all: Vec<_> = paths[..p as usize]
            .iter()
            .filter(|p| p.targetInfo.targetAvailable.as_bool())
            .map(|p| (p.targetInfo.adapterId.LowPart, p.targetInfo.id))
            .collect();
        all.sort();
        all.dedup();
        all.len()
    }
}
impl Door for Project {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        unsafe {
            let (mut p, mut m) = (0, 0);
            GetDisplayConfigBufferSizes(QDC_DATABASE_CURRENT, &mut p, &mut m).ok()?;
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); p as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); m as usize];
            let mut now = DISPLAYCONFIG_TOPOLOGY_ID::default();
            QueryDisplayConfig(
                QDC_DATABASE_CURRENT,
                &mut p,
                paths.as_mut_ptr(),
                &mut m,
                modes.as_mut_ptr(),
                Some(&mut now),
            )
            .ok()?;
            Ok(now.0.to_string())
        }
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let n: u32 = state.parse().map_err(|_| Fault::Page)?;
        if !TOPOLOGIES.contains(&n) {
            return Err(Fault::Page);
        }
        // Windows' own last arrangement of that kind, as with Win+P.
        let how = SET_DISPLAY_CONFIG_FLAGS(n) | SDC_APPLY;
        WIN32_ERROR(unsafe { SetDisplayConfig(None, None, how) } as u32).ok()?;
        Ok(())
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        let Value::Pick(n) = want else {
            return Err(Fault::Page);
        };
        if *n > 0 && connected() < 2 {
            return Err(Fault::NotHere("a second display"));
        }
        let to = TOPOLOGIES.get(usize::from(*n)).ok_or(Fault::Page)?;
        Ok(to.to_string())
    }
    fn means(&self, state: &str) -> Option<Value> {
        let n: u32 = state.parse().ok()?;
        Some(Value::Pick(TOPOLOGIES.iter().position(|t| *t == n)? as u8))
    }
}

/// Which screen comes first. Every other one moves along with it, so that
/// they stay where they stand to each other.
pub struct Main;
/// Each screen's name for Windows, its name for people, and its place.
fn places() -> Vec<(String, String, POINT)> {
    let names = screens::targets();
    screens::handles()
        .into_iter()
        .map(|(_, info)| {
            let device = text(&info.szDevice);
            let known = names.iter().find(|t| t.device == device);
            let name = known.map(|t| t.key.name.clone()).filter(|n| !n.is_empty());
            let at = info.monitorInfo.rcMonitor;
            let place = POINT {
                x: at.left,
                y: at.top,
            };
            (device.clone(), name.unwrap_or(device), place)
        })
        .collect()
}
impl Door for Main {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        places()
            .into_iter()
            .find(|(_, _, at)| (at.x, at.y) == (0, 0))
            .map(|(device, ..)| device)
            .ok_or(Fault::Page)
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let all = places();
        let to = all
            .iter()
            .find(|(device, ..)| device == state)
            .ok_or(Fault::NotHere("that display connected"))?
            .2;
        for (device, _, at) in &all {
            let mut m = mode(device, ENUM_CURRENT_SETTINGS).ok_or(Fault::Refused)?;
            m.Anonymous1.Anonymous2.dmPosition = POINTL {
                x: at.x - to.x,
                y: at.y - to.y,
            };
            m.dmFields = DM_POSITION;
            let mut how = CDS_UPDATEREGISTRY | CDS_NORESET;
            if device == state {
                how |= CDS_SET_PRIMARY
            }
            let name = HSTRING::from(device);
            let done = unsafe { ChangeDisplaySettingsExW(&name, Some(&m), None, how, None) };
            if done != DISP_CHANGE_SUCCESSFUL {
                return Err(Fault::Refused);
            }
        }
        // Only now Windows moves them, all at once.
        let none = windows::core::PCWSTR::null();
        let done = unsafe { ChangeDisplaySettingsExW(none, None, None, CDS_TYPE(0), None) };
        (done == DISP_CHANGE_SUCCESSFUL)
            .then_some(())
            .ok_or(Fault::Refused)
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        let Value::Name(said) = want else {
            return Err(Fault::Page);
        };
        let all = places();
        if all.len() < 2 {
            return Err(Fault::NotHere("a second display"));
        }
        let others: Vec<_> = all.iter().filter(|(device, ..)| device != now).collect();
        match (said.as_str(), &others[..]) {
            ("this" | "this one" | "it", _) => here(),
            ("second" | "other" | "the other" | "external", [one]) => Ok(one.0.clone()),
            _ => {
                let name = apps::one_of(all.iter().map(|(_, n, _)| n.clone()).collect(), said)?;
                all.into_iter()
                    .find(|(_, n, _)| *n == name)
                    .map(|(device, ..)| device)
                    .ok_or(Fault::Page)
            }
        }
    }
    fn means(&self, state: &str) -> Option<Value> {
        let all = places();
        let (_, name, _) = all.into_iter().find(|(device, ..)| device == state)?;
        Some(Value::Name(name))
    }
}

/// Windows' taskbar, by the edge it lies on. The message says it for the
/// screen that comes first, whichever way it was put there.
pub fn taskbar_edge() -> Res<u32> {
    use windows::Win32::UI::Shell::*;
    let mut data = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        ..Default::default()
    };
    (unsafe { SHAppBarMessage(ABM_GETTASKBARPOS, &mut data) } != 0)
        .then_some(data.uEdge)
        .ok_or(Fault::NotHere("a Windows taskbar"))
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: Shape = Shape {
        w: 2560,
        h: 1440,
        hz: 144,
        turn: 0,
    };
    fn all() -> Vec<Shape> {
        let one = |w, h, hz| Shape { w, h, hz, turn: 0 };
        vec![
            one(2560, 1440, 60),
            one(2560, 1440, 119),
            one(2560, 1440, 144),
            one(1920, 1080, 60),
            one(1920, 1080, 143),
            one(1280, 720, 60),
        ]
    }
    fn name(s: &str) -> Value {
        Value::Name(s.into())
    }
    #[test]
    fn a_size_keeps_the_rate_where_the_screen_can() {
        let to = |s| choose(Part::Size, &name(s), NOW, &all());
        assert_eq!(
            to("1920x1080").map(|s| (s.w, s.h, s.hz)),
            Ok((1920, 1080, 143))
        );
        assert_eq!(
            to("1280x720").map(|s| (s.w, s.h, s.hz)),
            Ok((1280, 720, 60))
        );
        assert_eq!(to("highest").unwrap(), NOW);
        // What it cannot show is said, with what it can.
        assert_eq!(
            to("3840x2160"),
            Err(Fault::Wrong("2560 x 1440, 1920 x 1080, 1280 x 720".into()))
        );
    }
    #[test]
    fn a_rate_is_one_of_the_screen_at_this_size() {
        let to = |n| choose(Part::Rate, &Value::To(n), NOW, &all()).map(|s| s.hz);
        assert_eq!((to(60), to(120), to(1000)), (Ok(60), Ok(119), Ok(144)));
        assert_eq!(to(75), Err(Fault::Wrong("60, 119, 144 Hz".into())));
    }
    #[test]
    fn a_turned_screen_has_its_sides_swapped_once() {
        let to = |n, now| choose(Part::Turn, &Value::Pick(n), now, &[]).unwrap();
        let up = to(1, NOW);
        assert_eq!((up.w, up.h, up.turn), (1440, 2560, 1));
        assert_eq!(to(0, up), NOW);
        assert_eq!((to(3, up).w, to(2, NOW).w), (1440, 2560));
    }
    #[test]
    fn a_state_holds_its_screen_and_a_rate_may_be_one_off() {
        let mode = Mode(Part::Rate);
        let state = NOW.text(r"\\.\DISPLAY1");
        assert_eq!(state, r"\\.\DISPLAY1 2560 1440 144 0");
        assert!(mode.fits(&state, r"\\.\DISPLAY1 2560 1440 143 0"));
        assert!(!mode.fits(&state, r"\\.\DISPLAY2 2560 1440 144 0"));
        assert!(!mode.fits(&state, r"\\.\DISPLAY1 1920 1440 144 0"));
        assert_eq!(mode.means(&state), Some(Value::To(144)));
    }
    #[test]
    fn a_scale_is_the_nearest_this_screen_has() {
        let now = r"\\.\DISPLAY1 150 225";
        let to = |n| Scale.aim(&Value::To(n), now).unwrap();
        assert_eq!(to(130), r"\\.\DISPLAY1 125 225");
        assert_eq!(to(400), r"\\.\DISPLAY1 225 225");
        assert_eq!(Scale.next(now, true), Some(175));
        assert_eq!(Scale.next(r"\\.\DISPLAY1 250 500", true), Some(300));
        assert_eq!(Scale.next(r"\\.\DISPLAY1 100 225", false), None);
    }
    #[test]
    fn a_monitor_s_own_scale_is_people_s_percent() {
        let to = Ddc(false)
            .aim(&Value::To(50), r"\\.\DISPLAY1 20 10 110")
            .unwrap();
        assert_eq!(to, r"\\.\DISPLAY1 60 10 110");
        assert_eq!(Ddc(false).means(&to), Some(Value::To(50)));
        assert_eq!(Ddc(false).means(r"\\.\DISPLAY1 x"), None);
    }
    /// Reads of this PC's own screens, whatever they are.
    #[test]
    fn a_change_is_refused_for_a_real_screen() {
        let Ok(now) = Mode(Part::Rate).read(None) else {
            return;
        };
        assert_eq!(Mode(Part::Rate).write(&now), Err(Fault::Unarmed));
        assert_eq!(Mode(Part::Rate).keep(&now), Err(Fault::Unarmed));
        assert_eq!(Main.write(r"\\.\DISPLAY1"), Err(Fault::Unarmed));
        assert_eq!(Project.write("4"), Err(Fault::Unarmed));
        assert_eq!(Scale.write(r"\\.\DISPLAY1 100 225"), Err(Fault::Unarmed));
        assert_eq!(Hdr.write(r"\\.\DISPLAY1 1"), Err(Fault::Unarmed));
        assert_eq!(Panel.write("50"), Err(Fault::Unarmed));
        assert_eq!(
            Ddc(true).write(r"\\.\DISPLAY1 1 0 100"),
            Err(Fault::Unarmed)
        );
    }
}
