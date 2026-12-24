//! The doors that are not a plain value in the registry, and what is done
//! rather than set. Each reads the thing itself where Windows says it, and
//! asks `may` before it writes.
use super::registry::{self as reg, Map, Reg, ABSENT};
use super::*;
use crate::discovery::take;
use windows::{
    core::{s, w, Interface, BOOL, GUID, HRESULT, HSTRING, PCSTR, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        System::{Com::*, LibraryLoader::*, Power::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

/// The door a piece of the table names. A piece nobody knows is no door, and
/// a test makes sure that there is none.
pub fn door(spec: &'static str, kind: Kind) -> Option<Box<dyn Door>> {
    if let Some(spec) = spec.strip_prefix('=') {
        return Some(Box::new(Shown(door(spec, kind)?)));
    }
    let (name, rest) = spec.split_once(':')?;
    let hex = |s: &str| u32::from_str_radix(s, 16).ok();
    Some(match name {
        "r" => Box::new(Reg::of(rest, kind, false)?),
        "z" => Box::new(Reg::of(rest, kind, true)?),
        "s" => {
            let mut parts = rest.split(':');
            Box::new(Spi {
                get: hex(parts.next()?)?,
                set: hex(parts.next()?)?,
                // `u`: the new value travels in the first parameter.
                first: parts.next()? == "u",
                map: Map(parts.next().unwrap_or(match kind {
                    Kind::Switch => "1/0",
                    _ => "",
                })),
                kind,
            })
        }
        "f" => {
            let mut parts = rest.split(':');
            Box::new(Flag {
                get: hex(parts.next()?)?,
                set: hex(parts.next()?)?,
                size: parts.next()?.parse().ok()?,
            })
        }
        "h" => Box::new(child::Handler::of(rest, kind)?),
        "x" => Box::new(Program(rest)),
        "q" => Box::new(facts::Health(rest)),
        "o" => own(rest, kind)?,
        _ => return None,
    })
}
fn own(spec: &'static str, kind: Kind) -> Option<Box<dyn Door>> {
    let (name, rest) = spec.split_once(':').unwrap_or((spec, ""));
    Some(match name {
        "dark" => Box::new(Dark(rest == "both")),
        "ui" => Box::new(Ui(rest)),
        "accent" => Box::new(Accent),
        "wallpaper" => Box::new(Wallpaper),
        "wallpaper_fit" => Box::new(WallpaperFit),
        "desktop_icons" => Box::new(DesktopIcons),
        "panel" => Box::new(screen::Panel),
        "ddc" => Box::new(screen::Ddc(rest == "contrast")),
        "night" => super::night::door(rest)?,
        "mode" => Box::new(screen::Mode::of(rest)?),
        "scale" => Box::new(screen::Scale),
        "hdr" => Box::new(screen::Hdr),
        "project" => Box::new(screen::Project),
        "main_display" => Box::new(screen::Main),
        "directx" => Box::new(DirectX(rest)),
        "sounds" => Box::new(Sounds),
        "radio" => Box::new(super::net::Radio(rest)),
        "airplane" => Box::new(super::net::Airplane),
        "wifi_join" => Box::new(super::net::Join),
        "metered" => Box::new(super::net::Metered),
        "proxy" => Box::new(super::net::Proxy),
        "dns" => Box::new(super::net::Dns),
        "network_profile" => Box::new(super::net::Profile),
        "quiet" => Box::new(Quiet),
        "apps" => Box::new(super::apps::PerApp::of(rest)?),
        "power_mode" => Box::new(PowerMode),
        "power_plan" => Box::new(PowerPlan),
        "plan" => Box::new(Plan::of(rest, kind)?),
        "awake" => Box::new(Awake),
        "shutdown_later" => Box::new(ShutDownLater),
        "saver" => Box::new(Saver),
        "saver_lock" => Box::new(SaverLock),
        "autohide" => Box::new(AutoHide),
        "edge" => Box::new(child::Edge),
        "shell" => Box::new(ShellState(rest.parse().ok()?)),
        "context_menu" => Box::new(ContextMenu),
        "mouse_precision" => Box::new(MousePrecision),
        "mouse_button" => Box::new(MouseButton),
        "double_click" => Box::new(DoubleClick),
        "touchpad" => Box::new(Touchpad(rest)),
        "filter" => Box::new(Filter),
        "time_zone" => Box::new(super::time::Zone),
        "clock" => Box::new(super::time::Clock),
        "first_day" => Box::new(super::time::FirstDay),
        _ => return None,
    })
}

/// A door that says how it is, and leaves the changing to the person.
struct Shown(Box<dyn Door>);
impl Door for Shown {
    fn read(&self, want: Option<&Value>) -> Res<String> {
        self.0.read(want)
    }
    fn write(&self, _: &str) -> Res<()> {
        Err(Fault::Page)
    }
    fn aim(&self, _: &Value, _: &str) -> Res<String> {
        Err(Fault::Page)
    }
    fn means(&self, state: &str) -> Option<Value> {
        self.0.means(state)
    }
    fn read_only(&self) -> bool {
        true
    }
}

pub fn bit(on: bool) -> String {
    if on { "1" } else { "0" }.into()
}
/// The state of a plain switch.
pub fn flag(want: &Value) -> Res<String> {
    match want {
        Value::On(on) => Ok(bit(*on)),
        _ => Err(Fault::Page),
    }
}
pub fn on(state: &str) -> Option<Value> {
    Some(Value::On(state == "1"))
}
/// A function before anybody said what it takes.
pub type Raw = unsafe extern "system" fn() -> isize;
/// A function of a library that Sable does not load at its start. It stays
/// loaded once it was needed: some do not survive being unloaded.
pub fn late(library: PCWSTR, name: PCSTR) -> Res<Raw> {
    unsafe {
        let library = LoadLibraryExW(library, None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        GetProcAddress(library, name).ok_or(Fault::NotHere(
            "support for this in this version of Windows",
        ))
    }
}
/// The same for a library by its whole path.
pub fn late_at(path: &std::path::Path, name: PCSTR) -> Res<Raw> {
    let path = HSTRING::from(path.as_os_str());
    late(PCWSTR(path.as_ptr()), name)
}
/// The place of a program of Windows, which is never looked up in the PATH.
pub fn system32(name: &str) -> std::path::PathBuf {
    let mut dir = [0u16; 260];
    let n =
        unsafe { windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut dir)) };
    std::path::PathBuf::from(String::from_utf16_lossy(
        &dir[..(n as usize).min(dir.len())],
    ))
    .join(name)
}
/// Open something of Windows: a page, or a program of its own folder.
pub fn start(what: &str, args: &str) -> Res<()> {
    may()?;
    let args = HSTRING::from(args);
    let done = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(what),
            &args,
            None,
            SW_SHOWNORMAL,
        )
    };
    match done.0 as isize {
        n if n > 32 => Ok(()),
        5 => Err(Fault::Refused),
        n => Err(Fault::Failed(n as u32)),
    }
}

/// A number or a switch of SystemParametersInfo.
struct Spi {
    get: u32,
    set: u32,
    first: bool,
    map: Map,
    kind: Kind,
}
/// Stored for the next session too, and told to every window.
const STORED: SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS =
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(SPIF_UPDATEINIFILE.0 | SPIF_SENDCHANGE.0);
fn ask_spi<T: Default>(action: u32, first: u32) -> Res<T> {
    let mut v = T::default();
    unsafe {
        SystemParametersInfoW(
            SYSTEM_PARAMETERS_INFO_ACTION(action),
            first,
            Some((&raw mut v).cast()),
            Default::default(),
        )?
    }
    Ok(v)
}
fn set_spi(action: u32, first: u32, second: Option<*mut core::ffi::c_void>) -> Res<()> {
    may()?;
    let action = SYSTEM_PARAMETERS_INFO_ACTION(action);
    unsafe { SystemParametersInfoW(action, first, second, STORED) }.map_err(Fault::from)
}
impl Door for Spi {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        Ok(ask_spi::<u32>(self.get, 0)?.to_string())
    }
    fn write(&self, state: &str) -> Res<()> {
        let n: u32 = state.parse().map_err(|_| Fault::Page)?;
        if self.first {
            set_spi(self.set, n, None)
        } else {
            // The value itself goes where others put a pointer to it.
            set_spi(self.set, 0, Some(n as usize as *mut _))
        }
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        // "On" keeps the length the pointer's trail has already.
        if self.means(now).as_ref() == Some(want) {
            return Ok(now.into());
        }
        self.map.text(want).ok_or(Fault::Page)
    }
    fn means(&self, state: &str) -> Option<Value> {
        self.map.value(self.kind, state)
    }
}

/// The first bit of a structure that begins with its own size and its flags.
/// The rest of it is written back as it was read.
struct Flag {
    get: u32,
    set: u32,
    size: u32,
}
impl Flag {
    fn all(&self) -> Res<[u64; 8]> {
        // Eight-byte parts, because one of the structures holds a pointer.
        let mut all = [0u64; 8];
        all[0] = u64::from(self.size);
        unsafe {
            SystemParametersInfoW(
                SYSTEM_PARAMETERS_INFO_ACTION(self.get),
                self.size,
                Some(all.as_mut_ptr().cast()),
                Default::default(),
            )?
        }
        Ok(all)
    }
}
impl Door for Flag {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        Ok(bit(self.all()?[0] >> 32 & 1 == 1))
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let mut all = self.all()?;
        all[0] = all[0] & !(1 << 32) | u64::from(state == "1") << 32;
        // The flash for sounds: on without a kind of flash shows nothing.
        const SOUND_SENTRY: u32 = 0x41;
        const WHOLE_SCREEN: u64 = 3;
        if self.set == SOUND_SENTRY && state == "1" && all[4] as u32 == 0 {
            all[4] |= WHOLE_SCREEN;
        }
        set_spi(self.set, self.size, Some(all.as_mut_ptr().cast()))
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        flag(want)
    }
    fn means(&self, state: &str) -> Option<Value> {
        on(state)
    }
}

/// Dark mode. The writing is `hardware`'s, for every part of Sable alike.
/// `true` is apps and Windows together.
struct Dark(bool);
const APPS: &str = r"C\Themes\Personalize\AppsUseLightTheme";
const WINDOWS: &str = r"C\Themes\Personalize\SystemUsesLightTheme";
impl Dark {
    fn paths(&self) -> &'static [&'static str] {
        if self.0 {
            &[APPS, WINDOWS]
        } else {
            &[WINDOWS]
        }
    }
}
impl Door for Dark {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let one = |p: &&str| reg::number(p).map_or(ABSENT.into(), |n| n.to_string());
        Ok(self.paths().iter().map(one).collect::<Vec<_>>().join(" "))
    }
    fn write(&self, state: &str) -> Res<()> {
        use hardware::{Action, Scope};
        may()?;
        let parts: Vec<_> = state.split(' ').collect();
        let set = |scope, dark| {
            // Telling every window takes as long as the slowest of them.
            // The value is there before that, and is read back meanwhile.
            std::thread::spawn(move || {
                hardware::apply(&Action::DarkMode { scope, dark }, &Default::default())
            });
        };
        match parts[..] {
            [a, b] if a == b && a != ABSENT => set(Scope::Both, a == "0"),
            _ => {
                for (path, part) in self.paths().iter().zip(parts) {
                    let scope = if *path == APPS {
                        Scope::Apps
                    } else {
                        Scope::Windows
                    };
                    if part == ABSENT {
                        reg::set_raw(path, None)?;
                        reg::tell('i')
                    } else {
                        set(scope, part == "0")
                    }
                }
            }
        }
        Ok(())
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        let light = match want {
            Value::Pick(n) => *n != 0,
            _ => return Err(Fault::Page),
        };
        Ok(vec![bit(light); self.paths().len()].join(" "))
    }
    fn means(&self, state: &str) -> Option<Value> {
        // Absent is light. Half dark is not dark: "dark mode" still has work.
        let mut parts = state.split(' ').map(|s| s == "0");
        let first = parts.next()?;
        parts
            .all(|p| p == first)
            .then_some(Value::Pick(u8::from(!first)))
    }
}

/// What Windows tells every app about text, transparency and scroll bars.
/// Its answers come from Windows itself, not from the value that was written.
struct Ui(&'static str);
impl Door for Ui {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let ui = windows::UI::ViewManagement::UISettings::new()?;
        Ok(match self.0 {
            "transparency" => bit(ui.AdvancedEffectsEnabled()?),
            "scroll_bars" => bit(ui.AutoHideScrollBars()?),
            _ => ((ui.TextScaleFactor()? * 100.).round() as i32).to_string(),
        })
    }
    fn write(&self, state: &str) -> Res<()> {
        use windows::UI::ViewManagement::Core::UISettingsController;
        may()?;
        let to = UISettingsController::RequestDefaultAsync()?.join()?;
        match self.0 {
            "transparency" => to.SetAdvancedEffectsEnabled(state == "1")?,
            "scroll_bars" => to.SetAutoHideScrollBars(state == "1")?,
            _ => {
                let percent: i32 = state.parse().map_err(|_| Fault::Page)?;
                to.SetTextScaleFactor(f64::from(percent) / 100.)?
            }
        }
        Ok(())
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        match want {
            Value::To(n) => Ok(n.to_string()),
            _ => flag(want),
        }
    }
    fn means(&self, state: &str) -> Option<Value> {
        match self.0 {
            "transparency" | "scroll_bars" => on(state),
            _ => Some(Value::To(state.parse().ok()?)),
        }
    }
}

/// The accent colour. Undocumented, in use since Windows 10.
struct Accent;
/// In the order of the names in the table, as blue, green and red.
const COLOURS: [u32; 9] = [
    0xd47800, 0x107c10, 0x2311e8, 0x0c63f7, 0x00b9ff, 0x981788, 0x8c00e3, 0x878303, 0x767676,
];
impl Door for Accent {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        type Get = unsafe extern "system" fn(*mut [u32; 2], BOOL) -> HRESULT;
        let get = late(w!("uxtheme.dll"), s!("GetUserColorPreference"))?;
        let mut pair = [0u32; 2];
        // The published shape of this call: two colours and a flag.
        unsafe { std::mem::transmute::<Raw, Get>(get)(&mut pair, false.into()) }.ok()?;
        Ok(format!("{:06x} {:06x}", pair[0], pair[1] & 0xff_ffff))
    }
    fn write(&self, state: &str) -> Res<()> {
        type Set = unsafe extern "system" fn(*const [u32; 2], BOOL) -> HRESULT;
        may()?;
        let mut pair = [0u32; 2];
        for (to, part) in pair.iter_mut().zip(state.split(' ')) {
            *to = u32::from_str_radix(part, 16).map_err(|_| Fault::Page)?;
        }
        const SET: PCSTR = PCSTR(122 as _);
        let set = late(w!("uxtheme.dll"), SET)?;
        let done = unsafe { std::mem::transmute::<Raw, Set>(set)(&pair, true.into()) };
        done.ok().map_err(Fault::from)
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        let Value::Pick(n) = want else {
            return Err(Fault::Page);
        };
        let first = now.split(' ').next().unwrap_or("000000");
        let colour = COLOURS.get(usize::from(*n)).ok_or(Fault::Page)?;
        Ok(format!("{first} {colour:06x}"))
    }
    fn means(&self, state: &str) -> Option<Value> {
        let colour = u32::from_str_radix(state.split(' ').nth(1)?, 16).ok()?;
        let n = COLOURS.iter().position(|c| *c == colour)?;
        Some(Value::Pick(n as u8))
    }
    fn fits(&self, want: &str, got: &str) -> bool {
        // Windows works the first of the two out by itself.
        want.split(' ').nth(1) == got.split(' ').nth(1)
    }
}

fn wallpaper() -> Res<IDesktopWallpaper> {
    Ok(unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)? })
}
/// The picture of each screen.
struct Wallpaper;
type Pictures = Vec<(String, String)>;
impl Door for Wallpaper {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let desk = wallpaper()?;
        // The pictures that Microsoft sends come by themselves, and no program
        // can switch them on again.
        const SPOTLIGHT: u32 = 3;
        let kind = reg::number(r"C\Explorer\Wallpapers\BackgroundType");
        let sent = reg::number(r"C\DesktopSpotlight\Settings\EnabledState");
        if kind == Some(SPOTLIGHT) || sent == Some(1) {
            return Err(Fault::Page);
        }
        unsafe {
            // One picture put in would end the show, and no way leads back.
            if desk.GetStatus()?.0 & DSS_SLIDESHOW.0 != 0 {
                return Err(Fault::Page);
            }
            let mut all: Pictures = vec![];
            for i in 0..desk.GetMonitorDevicePathCount()? {
                let screen = take(desk.GetMonitorDevicePathAt(i)?);
                // A screen that is unplugged keeps its place and has none.
                if let Ok(picture) = desk.GetWallpaper(&HSTRING::from(&screen)) {
                    all.push((screen, take(picture)))
                }
            }
            serde_json::to_string(&all).map_err(|_| Fault::Page)
        }
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let desk = wallpaper()?;
        let all: Pictures = serde_json::from_str(state).map_err(|_| Fault::Page)?;
        for (screen, picture) in all {
            unsafe { desk.SetWallpaper(&HSTRING::from(screen), &HSTRING::from(picture))? }
        }
        Ok(())
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        let Value::Name(path) = want else {
            return Err(Fault::Page);
        };
        let file = std::path::Path::new(path);
        const KINDS: [&str; 5] = ["jpg", "jpeg", "png", "bmp", "webp"];
        let kind = file.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !KINDS.iter().any(|k| kind.eq_ignore_ascii_case(k)) || !crate::files::local(file) {
            // Not a picture on this PC. The page shows those there are.
            return Err(Fault::Page);
        }
        let mut all: Pictures = serde_json::from_str(now).map_err(|_| Fault::Page)?;
        all.iter_mut().for_each(|(_, p)| *p = path.clone());
        serde_json::to_string(&all).map_err(|_| Fault::Page)
    }
    fn means(&self, state: &str) -> Option<Value> {
        let all: Pictures = serde_json::from_str(state).ok()?;
        let path = &all.first()?.1;
        let name = std::path::Path::new(path).file_name()?;
        Some(Value::Name(name.to_string_lossy().into_owned()))
    }
    fn fits(&self, want: &str, got: &str) -> bool {
        want.eq_ignore_ascii_case(got)
    }
}
struct WallpaperFit;
impl Door for WallpaperFit {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        Ok(unsafe { wallpaper()?.GetPosition()? }.0.to_string())
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let n = state.parse().map_err(|_| Fault::Page)?;
        unsafe { wallpaper()?.SetPosition(DESKTOP_WALLPAPER_POSITION(n)) }.map_err(Fault::from)
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        // Windows counts them in the order of the table.
        match want {
            Value::Pick(n) => Ok(n.to_string()),
            _ => Err(Fault::Page),
        }
    }
    fn means(&self, state: &str) -> Option<Value> {
        Some(Value::Pick(state.parse().ok()?))
    }
}

/// The icons on the desktop, by the view that draws them.
struct DesktopIcons;
fn desktop() -> Res<IFolderView2> {
    use windows::Win32::System::Variant::VARIANT;
    unsafe {
        let shell: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        const DESKTOP: i32 = 0;
        let (place, none, mut window) = (VARIANT::from(DESKTOP), VARIANT::default(), 0);
        let desk =
            shell.FindWindowSW(&place, &none, SWC_DESKTOP, &mut window, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = desk
            .cast::<IServiceProvider>()?
            .QueryService(&SID_STopLevelBrowser)?;
        Ok(browser.QueryActiveShellView()?.cast()?)
    }
}
impl Door for DesktopIcons {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let flags = unsafe { desktop()?.GetCurrentFolderFlags()? };
        Ok(bit(flags & FWF_NOICONS.0 as u32 == 0))
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let none = FWF_NOICONS.0 as u32;
        let flags = if state == "1" { 0 } else { none };
        unsafe { desktop()?.SetCurrentFolderFlags(none, flags) }.map_err(Fault::from)
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        flag(want)
    }
    fn means(&self, state: &str) -> Option<Value> {
        on(state)
    }
}

/// One entry of the list that Windows keeps for games in a single text, as
/// in `VRROptimizeEnable=1;AutoHDREnable=0;`.
struct DirectX(&'static str);
const DIRECTX: &str = r"M\DirectX\UserGpuPreferences\DirectXUserGlobalSettings";
impl Door for DirectX {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        Ok(match reg::raw(DIRECTX)? {
            None => ABSENT.into(),
            Some(_) => reg::text(DIRECTX).ok_or(Fault::Page)?,
        })
    }
    fn write(&self, state: &str) -> Res<()> {
        match state {
            ABSENT => reg::set_raw(DIRECTX, None),
            _ => reg::set_text(DIRECTX, state),
        }
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        let to = flag(want)?;
        if self.means(now) == Some(want.clone()) {
            return Ok(now.into());
        }
        let others = now
            .split(';')
            .filter(|p| !p.is_empty() && *p != ABSENT && p.split('=').next() != Some(self.0));
        let mut all: String = others.map(|p| format!("{p};")).collect();
        all.push_str(&format!("{}={to};", self.0));
        Ok(all)
    }
    fn means(&self, state: &str) -> Option<Value> {
        let mine = state
            .split(';')
            .find_map(|p| p.split_once('=').filter(|(n, _)| *n == self.0));
        Some(Value::On(mine.is_some_and(|(_, v)| v == "1")))
    }
}

/// The sounds of Windows: the scheme, and what each event plays now.
struct Sounds;
const SCHEME: &str = r"U\AppEvents\Schemes\";
impl Door for Sounds {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let mut all = vec![(SCHEME.to_owned(), reg::text(SCHEME))];
        let apps = format!(r"{SCHEME}Apps\");
        for app in reg::keys(&apps) {
            for event in reg::keys(&format!(r"{apps}{app}\")) {
                let path = format!(r"{apps}{app}\{event}\.Current\");
                if reg::exists(&path) {
                    let plays = reg::text(&path);
                    all.push((path, plays))
                }
            }
        }
        if all.len() < 2 {
            return Err(Fault::Page);
        }
        serde_json::to_string(&all).map_err(|_| Fault::Page)
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let all: Vec<(String, Option<String>)> =
            serde_json::from_str(state).map_err(|_| Fault::Page)?;
        for (path, plays) in all {
            // Only what this door reads itself is ever written.
            if !path.starts_with(SCHEME) {
                return Err(Fault::Page);
            }
            match plays {
                Some(file) => reg::set_text(&path, &file)?,
                None => reg::set_raw(&path, None)?,
            }
        }
        Ok(())
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        let Value::On(on) = want else {
            return Err(Fault::Page);
        };
        if self.means(now).as_ref() == Some(want) {
            return Ok(now.into());
        }
        let mut all: Vec<(String, Option<String>)> =
            serde_json::from_str(now).map_err(|_| Fault::Page)?;
        for (path, plays) in &mut all {
            *plays = Some(match (path == SCHEME, on) {
                (true, true) => ".Default".into(),
                (true, false) => ".None".into(),
                (false, true) => {
                    reg::text(&path.replace(".Current", ".Default")).unwrap_or_default()
                }
                (false, false) => String::new(),
            });
        }
        serde_json::to_string(&all).map_err(|_| Fault::Page)
    }
    fn means(&self, state: &str) -> Option<Value> {
        let all: Vec<(String, Option<String>)> = serde_json::from_str(state).ok()?;
        Some(Value::On(all.first()?.1.as_deref() != Some(".None")))
    }
}

/// Do not disturb. Undocumented, the same since 2019. The answer comes from
/// the part of Windows that holds notifications back.
#[windows::core::interface("6bff4732-81ec-4ffb-ae67-b6c1bc29631f")]
unsafe trait IQuietHoursSettings: windows::core::IUnknown {
    fn selected(&self, id: *mut PWSTR) -> HRESULT;
    fn select(&self, id: PCWSTR) -> HRESULT;
}
struct Quiet;
const PROFILE: &str = "Microsoft.QuietHoursProfile.";
fn quiet() -> Res<IQuietHoursSettings> {
    const CLASS: GUID = GUID::from_u128(0xf53321fa_34f8_4b7f_b9a3_361877cb94cf);
    Ok(unsafe { CoCreateInstance(&CLASS, None, CLSCTX_LOCAL_SERVER)? })
}
impl Door for Quiet {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let mut id = PWSTR::null();
        unsafe { quiet()?.selected(&mut id).ok()? };
        if id.is_null() {
            return Err(Fault::Page);
        }
        let id = take(id);
        id.strip_prefix(PROFILE)
            .map(str::to_owned)
            .ok_or(Fault::Page)
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let id = HSTRING::from(format!("{PROFILE}{state}"));
        let done = unsafe { quiet()?.select(PCWSTR(id.as_ptr())) };
        done.ok().map_err(Fault::from)
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        match want {
            // "Alarms only" is quiet too, and stays what the person chose.
            Value::On(true) if now != "Unrestricted" => Ok(now.into()),
            Value::On(true) => Ok("PriorityOnly".into()),
            Value::On(false) => Ok("Unrestricted".into()),
            _ => Err(Fault::Page),
        }
    }
    fn means(&self, state: &str) -> Option<Value> {
        Some(Value::On(state != "Unrestricted"))
    }
}

/// Whether this PC runs on its battery now. Its two halves of every power
/// setting are apart, and people mean the one they are in.
fn on_battery() -> bool {
    crate::vitals::power().is_some_and(|p| !p.plugged)
}
/// Best efficiency, balanced and best performance, in the table's order.
const MODES: [u128; 3] = [
    0x961cc777_2547_4f9d_8174_7d86181b8a7a,
    0,
    0xded574b5_45a0_4f42_8737_46345c09c238,
];
struct PowerMode;
impl PowerMode {
    fn call(name: PCSTR, id: &mut GUID) -> Res<()> {
        type Call = unsafe extern "system" fn(*mut GUID) -> u32;
        let call = late(w!("powrprof.dll"), name)?;
        let code = unsafe { std::mem::transmute::<Raw, Call>(call)(id) };
        WIN32_ERROR(code).ok().map_err(Fault::from)
    }
    fn of(half: &str) -> Res<String> {
        let mut id = GUID::zeroed();
        let name = if half == "battery" {
            s!("PowerGetUserConfiguredDCPowerMode")
        } else {
            s!("PowerGetUserConfiguredACPowerMode")
        };
        Self::call(name, &mut id)?;
        Ok(format!("{half} {:032x}", id.to_u128()))
    }
}
impl Door for PowerMode {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        Self::of(if on_battery() { "battery" } else { "mains" })
    }
    fn again(&self, like: &str) -> Res<String> {
        Self::of(like.split(' ').next().unwrap_or("mains"))
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let (half, id) = state.split_once(' ').ok_or(Fault::Page)?;
        let id = u128::from_str_radix(id, 16).map_err(|_| Fault::Page)?;
        let name = if half == "battery" {
            s!("PowerSetUserConfiguredDCPowerMode")
        } else {
            s!("PowerSetUserConfiguredACPowerMode")
        };
        Self::call(name, &mut GUID::from_u128(id))
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        let Value::Pick(n) = want else {
            return Err(Fault::Page);
        };
        let half = now.split(' ').next().unwrap_or("mains");
        let id = MODES.get(usize::from(*n)).ok_or(Fault::Page)?;
        Ok(format!("{half} {id:032x}"))
    }
    fn means(&self, state: &str) -> Option<Value> {
        let id = u128::from_str_radix(state.split_once(' ')?.1, 16).ok()?;
        Some(Value::Pick(MODES.iter().position(|m| *m == id)? as u8))
    }
}

/// Balanced, high performance, power saver and ultimate performance.
const PLANS: [u128; 4] = [
    0x381b4222_f694_41f0_9685_ff5bb260df2e,
    0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c,
    0xa1841308_3541_4fab_bc81_f71556f20b4a,
    0xe9a42b02_d5df_448d_aa00_03f14749eb61,
];
fn active_plan() -> Res<GUID> {
    unsafe {
        let mut id = std::ptr::null_mut();
        PowerGetActiveScheme(None, &mut id).ok()?;
        if id.is_null() {
            return Err(Fault::Page);
        }
        let plan = *id;
        let _ = LocalFree(Some(HLOCAL(id.cast())));
        Ok(plan)
    }
}
struct PowerPlan;
impl Door for PowerPlan {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        Ok(format!("{:032x}", active_plan()?.to_u128()))
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let id = u128::from_str_radix(state, 16).map_err(|_| Fault::Page)?;
        let done = unsafe { PowerSetActiveScheme(None, Some(&GUID::from_u128(id))) };
        done.ok().map_err(Fault::from)
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        let Value::Pick(n) = want else {
            return Err(Fault::Page);
        };
        let id = *PLANS.get(usize::from(*n)).ok_or(Fault::Page)?;
        // Most PCs have the first alone.
        let here = (0..).map_while(|i| unsafe {
            let (mut plan, mut size) = (GUID::zeroed(), size_of::<GUID>() as u32);
            let buffer = Some((&raw mut plan).cast());
            PowerEnumerate(None, None, None, ACCESS_SCHEME, i, buffer, &mut size)
                .is_ok()
                .then_some(plan)
        });
        if !here.into_iter().any(|p| p.to_u128() == id) {
            return Err(Fault::NotHere("that power plan"));
        }
        Ok(format!("{id:032x}"))
    }
    fn means(&self, state: &str) -> Option<Value> {
        let id = u128::from_str_radix(state, 16).ok()?;
        Some(Value::Pick(PLANS.iter().position(|p| *p == id)? as u8))
    }
}

/// A number of the active power plan: when the screen turns off, what the
/// lid does. The state holds the plan and both halves, plugged in first.
struct Plan {
    group: GUID,
    id: GUID,
    by: u32,
    kind: Kind,
}
impl Plan {
    const LID: u128 = 0x5ca83367_6e45_459f_a27b_476b1d01c936;
    fn of(spec: &str, kind: Kind) -> Option<Self> {
        let mut parts = spec.split('/');
        let mut guid = || {
            let digits = parts.next()?.replace('-', "");
            Some(GUID::from_u128(u128::from_str_radix(&digits, 16).ok()?))
        };
        let (group, id) = (guid()?, guid()?);
        Some(Self {
            group,
            id,
            by: parts.next()?.parse().ok()?,
            kind,
        })
    }
    fn state(&self, plan: GUID) -> Res<String> {
        let (mut mains, mut battery) = (0, 0);
        let (plan_, group, id) = (
            Some(&raw const plan),
            Some(&raw const self.group),
            Some(&raw const self.id),
        );
        unsafe {
            PowerReadACValueIndex(None, plan_, group, id, &mut mains).ok()?;
            WIN32_ERROR(PowerReadDCValueIndex(None, plan_, group, id, &mut battery)).ok()?;
        }
        Ok(format!("{:032x} {mains} {battery}", plan.to_u128()))
    }
    fn parts(state: &str) -> Res<(GUID, [u32; 2])> {
        let mut parts = state.split(' ');
        let plan = parts.next().and_then(|p| u128::from_str_radix(p, 16).ok());
        let mut number = || parts.next().and_then(|p| p.parse().ok());
        match (plan, number(), number()) {
            (Some(plan), Some(mains), Some(battery)) => {
                Ok((GUID::from_u128(plan), [mains, battery]))
            }
            _ => Err(Fault::Page),
        }
    }
}
impl Door for Plan {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        if self.id.to_u128() == Self::LID {
            let mut can = SYSTEM_POWER_CAPABILITIES::default();
            if !unsafe { GetPwrCapabilities(&mut can) } || !can.LidPresent {
                return Err(Fault::NotHere("a lid"));
            }
        }
        self.state(active_plan()?)
    }
    fn again(&self, like: &str) -> Res<String> {
        self.state(Self::parts(like)?.0)
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let (plan, [mains, battery]) = Self::parts(state)?;
        let (group, id) = (Some(&raw const self.group), Some(&raw const self.id));
        unsafe {
            PowerWriteACValueIndex(None, &plan, group, id, mains).ok()?;
            WIN32_ERROR(PowerWriteDCValueIndex(None, &plan, group, id, battery)).ok()?;
            // Windows reads a plan when it becomes the active one, and only
            // that one. Another that is active by now stays it.
            if active_plan()? == plan {
                PowerSetActiveScheme(None, Some(&plan)).ok()?
            }
        }
        Ok(())
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        let (plan, mut both) = Self::parts(now)?;
        both[usize::from(on_battery())] = match want {
            Value::Minutes(n) => n.checked_mul(self.by).ok_or(Fault::Page)?,
            Value::Pick(n) => u32::from(*n),
            _ => return Err(Fault::Page),
        };
        Ok(format!("{:032x} {} {}", plan.to_u128(), both[0], both[1]))
    }
    fn means(&self, state: &str) -> Option<Value> {
        let (_, both) = Self::parts(state).ok()?;
        let n = both[usize::from(on_battery())];
        Some(match self.kind {
            Kind::Pick(_) => Value::Pick(n as u8),
            _ if n == 0 => Value::Minutes(0),
            _ => Value::Minutes((n / self.by).max(1)),
        })
    }
}

/// Keeps the PC awake for as long as Sable holds this request. Windows lets
/// it go by itself when Sable ends.
struct Awake;
struct Request(HANDLE);
// A handle of the whole process, used by one thread at a time.
unsafe impl Send for Request {}
static AWAKE: Mutex<Option<Request>> = Mutex::new(None);
fn awake() -> std::sync::MutexGuard<'static, Option<Request>> {
    AWAKE.lock().unwrap_or_else(|e| e.into_inner())
}
impl Drop for Request {
    fn drop(&mut self) {
        unsafe {
            let _ = PowerClearRequest(self.0, PowerRequestSystemRequired);
            let _ = PowerClearRequest(self.0, PowerRequestDisplayRequired);
            let _ = CloseHandle(self.0);
        }
    }
}
/// Let the PC sleep again.
pub fn rest() {
    clock::cancel(clock::Key::Awake);
    *awake() = None
}
impl Door for Awake {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let left = clock::left(clock::Key::Awake).map(|t| t.as_secs().div_ceil(60));
        Ok(match (awake().is_some(), left) {
            (false, _) => "0".into(),
            (true, None) => "1".into(),
            (true, Some(minutes)) => format!("for {minutes}"),
        })
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        if state == "0" {
            rest();
            return Ok(());
        }
        let mut held = awake();
        if held.is_none() {
            let mut why: Vec<u16> = "Sable keeps this PC awake\0".encode_utf16().collect();
            let context = windows::Win32::System::Threading::REASON_CONTEXT {
                Version: windows::Win32::System::SystemServices::POWER_REQUEST_CONTEXT_VERSION,
                Flags: windows::Win32::System::Threading::POWER_REQUEST_CONTEXT_SIMPLE_STRING,
                Reason: windows::Win32::System::Threading::REASON_CONTEXT_0 {
                    SimpleReasonString: PWSTR(why.as_mut_ptr()),
                },
            };
            unsafe {
                let request = Request(PowerCreateRequest(&context)?);
                PowerSetRequest(request.0, PowerRequestSystemRequired)?;
                PowerSetRequest(request.0, PowerRequestDisplayRequired)?;
                *held = Some(request);
            }
        }
        drop(held);
        match state
            .strip_prefix("for ")
            .and_then(|n| n.parse::<u64>().ok())
        {
            Some(minutes) => clock::at(clock::Key::Awake, Duration::from_secs(60 * minutes)),
            None => {
                clock::cancel(clock::Key::Awake);
            }
        }
        Ok(())
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        Ok(match want {
            Value::Minutes(n) if *n > 0 => format!("for {n}"),
            _ => flag(want)?,
        })
    }
    fn means(&self, state: &str) -> Option<Value> {
        match state.strip_prefix("for ") {
            Some(n) => Some(Value::Minutes(n.parse().ok()?)),
            None => on(state),
        }
    }
    fn fits(&self, want: &str, got: &str) -> bool {
        // The minutes run while they are looked at.
        want == got || want.starts_with("for ") && got.starts_with("for ")
    }
}

/// A shutdown that is due later. Sable holds it, and it goes with Sable.
struct ShutDownLater;
impl Door for ShutDownLater {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let left = clock::left(clock::Key::ShutDown);
        Ok(left.map_or(ABSENT.into(), |t| t.as_secs().div_ceil(60).to_string()))
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        match state.parse::<u64>() {
            Ok(minutes) => clock::shut_down_in(Duration::from_secs(60 * minutes)),
            Err(_) => stay_on(),
        }
        Ok(())
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        match want {
            Value::Minutes(0) => Ok(ABSENT.into()),
            Value::Minutes(n) if *n <= 24 * 60 => Ok(n.to_string()),
            _ => Err(Fault::Wrong("1 minute to 24 hours".into())),
        }
    }
    fn means(&self, state: &str) -> Option<Value> {
        Some(Value::Minutes(state.parse().unwrap_or(0)))
    }
    fn fits(&self, want: &str, got: &str) -> bool {
        (want == ABSENT) == (got == ABSENT)
    }
    /// To leave the PC on is nobody's loss.
    fn gentle(&self, to: &str) -> bool {
        to == ABSENT
    }
}
pub fn shut_down_now() -> bool {
    power(hardware::Power::ShutDown).is_ok()
}

/// The screen saver. Windows says "on" where none was ever chosen.
struct Saver;
fn saver_chosen() -> bool {
    reg::text(r"U\Control Panel\Desktop\SCRNSAVE.EXE").is_some_and(|s| !s.is_empty())
}
impl Door for Saver {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        Ok(bit(
            saver_chosen() && ask_spi::<u32>(SPI_GETSCREENSAVEACTIVE.0, 0)? != 0
        ))
    }
    fn write(&self, state: &str) -> Res<()> {
        set_spi(SPI_SETSCREENSAVEACTIVE.0, u32::from(state == "1"), None)
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        if *want == Value::On(true) && !saver_chosen() {
            return Err(Fault::NotHere("a screen saver selected"));
        }
        flag(want)
    }
    fn means(&self, state: &str) -> Option<Value> {
        on(state)
    }
}
/// The password after it. Sable turns this protection on, never off.
struct SaverLock;
impl Door for SaverLock {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        Ok(bit(ask_spi::<u32>(SPI_GETSCREENSAVESECURE.0, 0)? != 0))
    }
    fn write(&self, state: &str) -> Res<()> {
        set_spi(SPI_SETSCREENSAVESECURE.0, u32::from(state == "1"), None)
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        match want {
            Value::On(true) => flag(want),
            _ => Err(Fault::Page),
        }
    }
    fn means(&self, state: &str) -> Option<Value> {
        on(state)
    }
}

/// The taskbar of Windows sliding away.
struct AutoHide;
fn taskbar(message: u32, value: u32) -> u32 {
    let mut data = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.unwrap_or_default(),
        lParam: LPARAM(value as isize),
        ..Default::default()
    };
    unsafe { SHAppBarMessage(message, &mut data) as u32 }
}
impl Door for AutoHide {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        Ok(bit(taskbar(ABM_GETSTATE, 0) & ABS_AUTOHIDE != 0))
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let to = if state == "1" {
            ABS_AUTOHIDE
        } else {
            ABS_ALWAYSONTOP
        };
        taskbar(ABM_SETSTATE, to);
        Ok(())
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        flag(want)
    }
    fn means(&self, state: &str) -> Option<Value> {
        on(state)
    }
}

/// Hidden files (1) and file endings (2), as File Explorer keeps them.
struct ShellState(u32);
impl Door for ShellState {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let mut all = SHELLSTATEA::default();
        unsafe { SHGetSetSettings(Some(&mut all), SSF_MASK(self.0), false) };
        // The two are the first two bits, in the order of their masks.
        Ok(bit(all._bitfield1 as u32 & self.0 != 0))
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let mut all = SHELLSTATEA {
            _bitfield1: if state == "1" { self.0 as i32 } else { 0 },
            ..Default::default()
        };
        unsafe { SHGetSetSettings(Some(&mut all), SSF_MASK(self.0), true) };
        reg::tell('a');
        Ok(())
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        flag(want)
    }
    fn means(&self, state: &str) -> Option<Value> {
        on(state)
    }
}

/// The right-click menu of Windows 10: a key of the person's own that stands
/// in front of Windows' new menu and is empty.
struct ContextMenu;
const MENU: &str = r"U\Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}\";
impl Door for ContextMenu {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        if !reg::exists(MENU) {
            return Ok("0".into());
        }
        let inside = format!(r"{MENU}InprocServer32\");
        // Another program's own work in there is not ours to remove.
        let ours = reg::keys(MENU) == ["InprocServer32"]
            && reg::names(MENU).is_empty()
            && reg::keys(&inside).is_empty()
            && reg::text(&inside).as_deref() == Some("");
        ours.then(|| "1".into()).ok_or(Fault::Page)
    }
    fn write(&self, state: &str) -> Res<()> {
        use windows::Win32::System::Registry::{RegDeleteTreeW, HKEY_CURRENT_USER};
        may()?;
        if state == "1" {
            return reg::set_text(&format!(r"{MENU}InprocServer32\"), "");
        }
        let key = HSTRING::from(MENU[2..].trim_end_matches('\\'));
        Ok(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &key) }.ok()?)
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        flag(want)
    }
    fn means(&self, state: &str) -> Option<Value> {
        on(state)
    }
}

/// Mouse acceleration is two thresholds and a switch.
struct MousePrecision;
impl Door for MousePrecision {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let [a, b, c]: [i32; 3] = ask_spi(SPI_GETMOUSE.0, 0)?;
        Ok(format!("{a} {b} {c}"))
    }
    fn write(&self, state: &str) -> Res<()> {
        let mut all = [0i32; 3];
        for (to, part) in all.iter_mut().zip(state.split(' ')) {
            *to = part.parse().map_err(|_| Fault::Page)?;
        }
        set_spi(SPI_SETMOUSE.0, 0, Some(all.as_mut_ptr().cast()))
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        if self.means(now).as_ref() == Some(want) {
            return Ok(now.into());
        }
        // What Windows' own page writes.
        Ok(if *want == Value::On(true) {
            "6 10 1"
        } else {
            "0 0 0"
        }
        .into())
    }
    fn means(&self, state: &str) -> Option<Value> {
        Some(Value::On(!state.ends_with(" 0")))
    }
}
struct MouseButton;
impl Door for MouseButton {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        Ok(bit(unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0))
    }
    fn write(&self, state: &str) -> Res<()> {
        set_spi(SPI_SETMOUSEBUTTONSWAP.0, u32::from(state == "1"), None)
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        flag(want)
    }
    fn means(&self, state: &str) -> Option<Value> {
        on(state)
    }
}
struct DoubleClick;
impl Door for DoubleClick {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
        Ok(unsafe { GetDoubleClickTime() }.to_string())
    }
    fn write(&self, state: &str) -> Res<()> {
        let ms = state.parse().map_err(|_| Fault::Page)?;
        set_spi(SPI_SETDOUBLECLICKTIME.0, ms, None)
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        Map("").text(want).ok_or(Fault::Page)
    }
    fn means(&self, state: &str) -> Option<Value> {
        Some(Value::To(state.parse().ok()?))
    }
}

/// The precision touchpad, as Windows documents it from 24H2 on. The crate
/// has no name for the structure yet.
struct Touchpad(&'static str);
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct TouchpadParameters {
    version: u32,
    contacts: u32,
    legacy: u32,
    /// Bit 0: there is one.
    here: u32,
    settings: u32,
    sensitivity: u32,
    speed: u32,
    rest: [u32; 4],
}
impl Touchpad {
    const GET: u32 = 0xae;
    const SET: u32 = 0xaf;
    fn all() -> Res<TouchpadParameters> {
        let size = size_of::<TouchpadParameters>() as u32;
        let mut all = TouchpadParameters {
            version: 1,
            ..Default::default()
        };
        unsafe {
            SystemParametersInfoW(
                SYSTEM_PARAMETERS_INFO_ACTION(Self::GET),
                size,
                Some((&raw mut all).cast()),
                Default::default(),
            )?
        }
        if all.here & 1 == 0 {
            return Err(Fault::NotHere("a touchpad"));
        }
        Ok(all)
    }
    fn mask(&self) -> u32 {
        1 << match self.0 {
            "mouse" => 0,
            "tap" => 2,
            // Reversed, by Windows' word: down on the pad moves the page up.
            _ => 9,
        }
    }
}
impl Door for Touchpad {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let all = Self::all()?;
        Ok(match self.0 {
            "speed" => all.speed.to_string(),
            _ => bit(all.settings & self.mask() != 0),
        })
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let mut all = Self::all()?;
        match self.0 {
            "speed" => all.speed = state.parse().map_err(|_| Fault::Page)?,
            _ if state == "1" => all.settings |= self.mask(),
            _ => all.settings &= !self.mask(),
        }
        let size = size_of::<TouchpadParameters>() as u32;
        set_spi(Self::SET, size, Some((&raw mut all).cast()))
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        match (self.0, want) {
            ("speed", Value::To(n)) => Ok(n.to_string()),
            ("scroll", Value::Pick(n)) => Ok(bit(*n == 1)),
            _ => flag(want),
        }
    }
    fn means(&self, state: &str) -> Option<Value> {
        match self.0 {
            "speed" => Some(Value::To(state.parse().ok()?)),
            "scroll" => Some(Value::Pick(u8::from(state == "1"))),
            _ => on(state),
        }
    }
}

/// The colour filter: whether, and which. In the order of the table after
/// "off": gray, inverted, red-green, green-red and blue-yellow.
struct Filter;
const FILTERS: [&str; 5] = ["0", "1", "3", "4", "5"];
const ACTIVE: &str = r"M\ColorFiltering\Active";
const FILTER: &str = r"M\ColorFiltering\FilterType";
impl Door for Filter {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let one = |p| reg::number(p).map_or(ABSENT.into(), |n| n.to_string());
        Ok([one(ACTIVE), one(FILTER)].join(" "))
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        for (path, part) in [FILTER, ACTIVE].iter().zip(state.split(' ').rev()) {
            match part.parse() {
                Ok(n) => reg::set_number(path, n)?,
                Err(_) => reg::set_raw(path, None)?,
            }
        }
        // The program that Windows' own shortcut starts reads both.
        quietly(
            "AtBroker.exe",
            &["/colorfiltershortcut", "/resettransferkeys"],
            None,
        )
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        let (active, filter) = now.split_once(' ').ok_or(Fault::Page)?;
        Ok(match want {
            Value::Pick(0) if active == ABSENT => now.into(),
            Value::Pick(0) => format!("0 {filter}"),
            Value::Pick(n) => {
                let n = usize::from(*n) - 1;
                format!("1 {}", FILTERS.get(n).ok_or(Fault::Page)?)
            }
            _ => return Err(Fault::Page),
        })
    }
    fn means(&self, state: &str) -> Option<Value> {
        let (active, filter) = state.split_once(' ')?;
        if active != "1" {
            return Some(Value::Pick(0));
        }
        let filter = if filter == ABSENT { "0" } else { filter };
        let n = FILTERS.iter().position(|f| *f == filter)?;
        Some(Value::Pick(n as u8 + 1))
    }
}

/// Magnifier, Narrator, captions: on while their program runs.
struct Program(&'static str);
/// The windows of these processes that a person could close.
fn windows_of(pids: &[u32]) -> Vec<HWND> {
    unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> BOOL {
        (*(l.0 as *mut Vec<HWND>)).push(h);
        true.into()
    }
    let mut all: Vec<HWND> = vec![];
    // Every window is noted before one is asked anything.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM((&raw mut all) as isize)) };
    all.retain(|h| {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(*h, Some(&mut pid)) };
        pids.contains(&pid) && unsafe { IsWindowVisible(*h) }.as_bool()
    });
    all
}
impl Program {
    fn runs(&self) -> Vec<u32> {
        use windows::Win32::System::Diagnostics::ToolHelp::*;
        let mut all = vec![];
        let Ok(list) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
            return all;
        };
        let list = crate::Process(list);
        let mut one = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = unsafe { Process32FirstW(list.0, &mut one) };
        while more.is_ok() {
            let end = one.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            let name = String::from_utf16_lossy(&one.szExeFile[..end]);
            if name.eq_ignore_ascii_case(self.0) {
                all.push(one.th32ProcessID)
            }
            more = unsafe { Process32NextW(list.0, &mut one) };
        }
        all
    }
}
impl Door for Program {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        if !system32(self.0).is_file() {
            return Err(Fault::NotHere(
                "support for this in this version of Windows",
            ));
        }
        Ok(bit(!self.runs().is_empty()))
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        if state == "1" {
            return start(&system32(self.0).to_string_lossy(), "");
        }
        // Asked to close, never ended. One that runs above Sable does not
        // hear it, and Windows' own handler is asked next.
        let mut asked = false;
        for window in windows_of(&self.runs()) {
            asked |= unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok()
        }
        asked.then_some(()).ok_or(Fault::Refused)
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        flag(want)
    }
    fn means(&self, state: &str) -> Option<Value> {
        on(state)
    }
}

/// Run a program of Windows without a window. With a limit, its answer is
/// waited for and has to be good.
pub fn quietly(name: &str, args: &[&str], limit: Option<(Duration, Wait)>) -> Res<()> {
    use std::os::windows::process::CommandExt;
    may()?;
    let mut child = std::process::Command::new(system32(name))
        .args(args)
        .creation_flags(windows::Win32::System::Threading::CREATE_NO_WINDOW.0)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| Fault::Failed(e.raw_os_error().unwrap_or(0) as u32))?;
    let Some((limit, wait)) = limit else {
        return Ok(());
    };
    match child::ended(&mut child, limit, wait)? {
        0 => Ok(()),
        code => Err(Fault::Failed(code)),
    }
}
fn power(kind: hardware::Power) -> Res<()> {
    may()?;
    let action = hardware::Action::Power {
        kind,
        confirmed: true,
    };
    hardware::apply(&action, &Default::default())
        .then_some(())
        .ok_or(Fault::Refused)
}
/// Do what a row says. `settle` is how long it may take to be seen.
pub fn act(spec: &str, settle: Duration, wait: Wait) -> Res<()> {
    may()?;
    if let Some(page) = spec.strip_prefix("open:") {
        return start(page, "");
    }
    if let Some(program) = spec.strip_prefix("run:") {
        let (name, args) = program.split_once(' ').unwrap_or((program, ""));
        return start(&system32(name).to_string_lossy(), args);
    }
    match spec.strip_prefix("do:").unwrap_or("") {
        "power:lock" => power(hardware::Power::Lock),
        "power:sleep" => power(hardware::Power::Sleep),
        "power:screen_off" => power(hardware::Power::DisplayOff),
        "power:restart" => power(hardware::Power::Restart),
        "power:shut_down" => power(hardware::Power::ShutDown),
        "power:sign_out" => power(hardware::Power::SignOut),
        "power:empty_bin" => {
            power(hardware::Power::EmptyBin)?;
            seen(settle, wait, || !crate::recycle::query().full())
        }
        "hibernate" => {
            let mut can = SYSTEM_POWER_CAPABILITIES::default();
            if !unsafe { GetPwrCapabilities(&mut can) } || !can.HiberFilePresent {
                return Err(Fault::NotHere("hibernation"));
            }
            unsafe { SetSuspendState(true, false, false) }
                .then_some(())
                .ok_or(Fault::Refused)
        }
        "dns_flush" => quietly("ipconfig.exe", &["/flushdns"], Some((settle, wait))),
        "next_wallpaper" => {
            let desk = wallpaper()?;
            unsafe {
                if desk.GetStatus()?.0 & DSS_SLIDESHOW.0 == 0 {
                    return Err(Fault::NotHere("a slideshow"));
                }
                let first = desk.GetMonitorDevicePathAt(0)?;
                let first = HSTRING::from(take(first));
                let was = take(desk.GetWallpaper(&first)?);
                desk.AdvanceSlideshow(None, DSD_FORWARD)?;
                seen(settle, wait, || {
                    desk.GetWallpaper(&first).is_ok_and(|p| take(p) != was)
                })
            }
        }
        "clipboard_clear" => clear_clipboard(settle, wait),
        "explorer" => restart_explorer(settle, wait),
        _ => Err(Fault::Page),
    }
}
/// Look until it is so.
fn seen(limit: Duration, wait: Wait, mut look: impl FnMut() -> bool) -> Res<()> {
    let end = Instant::now() + limit;
    loop {
        if look() {
            return Ok(());
        }
        if wait(LOOK) {
            return Err(Fault::Stopped);
        }
        if Instant::now() >= end {
            return Err(Fault::Refused);
        }
    }
}
fn clear_clipboard(settle: Duration, wait: Wait) -> Res<()> {
    use windows::ApplicationModel::DataTransfer::Clipboard;
    // This part of Windows answers only in an apartment of its own kind,
    // which `change` has entered.
    if Clipboard::IsHistoryEnabled()? && !Clipboard::ClearHistory()? {
        return Err(Fault::Refused);
    }
    Clipboard::Clear()?;
    use windows::Win32::System::DataExchange::CountClipboardFormats;
    seen(settle, wait, || unsafe { CountClipboardFormats() } == 0)
}
/// End File Explorer as Windows' own installers do, and start it again. The
/// Restart Manager asks its windows to close and brings back what was open.
fn restart_explorer(settle: Duration, wait: Wait) -> Res<()> {
    type Start = unsafe extern "system" fn(*mut u32, u32, *mut u16) -> u32;
    type Register = unsafe extern "system" fn(
        u32,
        u32,
        *const PCWSTR,
        u32,
        *const [u32; 3],
        u32,
        *const PCWSTR,
    ) -> u32;
    type Go = unsafe extern "system" fn(u32, u32, *const core::ffi::c_void) -> u32;
    type End = unsafe extern "system" fn(u32) -> u32;
    use windows::Win32::System::Threading::*;
    let library = w!("rstrtmgr.dll");
    let shell = || unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetShellWindow(), Some(&mut pid));
        pid
    };
    let old = shell();
    if old == 0 {
        return Err(Fault::NotHere("File Explorer"));
    }
    unsafe {
        // A process is named by its number and the moment it was made, so
        // that no other can be meant.
        let process = crate::Process(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, old)?);
        let (mut made, mut a, mut b, mut c) = Default::default();
        GetProcessTimes(process.0, &mut made, &mut a, &mut b, &mut c)?;
        let one = [old, made.dwLowDateTime, made.dwHighDateTime];
        let begin: Start = std::mem::transmute(late(library, s!("RmStartSession"))?);
        let register: Register = std::mem::transmute(late(library, s!("RmRegisterResources"))?);
        let down: Go = std::mem::transmute(late(library, s!("RmShutdown"))?);
        let up: Go = std::mem::transmute(late(library, s!("RmRestart"))?);
        let end: End = std::mem::transmute(late(library, s!("RmEndSession"))?);
        let (mut session, mut key) = (0, [0u16; 33]);
        WIN32_ERROR(begin(&mut session, 0, key.as_mut_ptr())).ok()?;
        let none = std::ptr::null();
        let mut code = register(session, 0, none, 1, &one, 0, none);
        if code == 0 {
            // Without force: a window that does not want to close stays.
            code = down(session, 0, std::ptr::null());
            // Whatever ended comes back, also after half a failure.
            let back = up(session, 0, std::ptr::null());
            code = if code == 0 { back } else { code };
        }
        end(session);
        if shell() == old {
            // It did not go. Nothing is missing.
            WIN32_ERROR(code).ok()?
        }
    }
    let back = seen(settle, wait, || shell() != 0 && shell() != old);
    if back.is_ok() || shell() != 0 {
        return back;
    }
    // A desktop without one has no taskbar. Whatever has kept it from coming
    // back, and whoever has stopped the wait, it is started here.
    if seen(settle, &patient, || shell() != 0).is_err() {
        let windows = system32("").parent().map(|dir| dir.join("explorer.exe"));
        start(&windows.ok_or(Fault::Page)?.to_string_lossy(), "")?;
        seen(settle, &patient, || shell() != 0)?
    }
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn a_game_setting_leaves_the_others_in_the_text_alone() {
        let door = DirectX("AutoHDREnable");
        let now = "VRROptimizeEnable=1;AutoHDREnable=0;SwapEffectUpgradeEnable=1;";
        let to = door.aim(&Value::On(true), now).unwrap();
        assert_eq!(
            to,
            "VRROptimizeEnable=1;SwapEffectUpgradeEnable=1;AutoHDREnable=1;"
        );
        assert_eq!(door.means(&to), Some(Value::On(true)));
        assert_eq!(door.aim(&Value::On(true), &to).unwrap(), to);
        // Nothing there yet, and nothing is written for "off".
        assert_eq!(
            door.aim(&Value::On(true), ABSENT).unwrap(),
            "AutoHDREnable=1;"
        );
        assert_eq!(door.aim(&Value::On(false), ABSENT).unwrap(), ABSENT);
    }
    #[test]
    fn half_dark_is_not_dark() {
        let door = Dark(true);
        assert_eq!(door.means("0 0"), Some(Value::Pick(0)));
        assert_eq!(door.means("1 1"), Some(Value::Pick(1)));
        assert_eq!(door.means("- -"), Some(Value::Pick(1)));
        assert_eq!(door.means("0 1"), None);
        assert_eq!(door.aim(&Value::Pick(0), "0 1").unwrap(), "0 0");
        assert_eq!(Dark(false).aim(&Value::Pick(1), "0").unwrap(), "1");
    }
    #[test]
    fn a_filter_remembers_which_it_was() {
        assert_eq!(Filter.aim(&Value::Pick(1), "0 3").unwrap(), "1 0");
        assert_eq!(Filter.aim(&Value::Pick(0), "1 3").unwrap(), "0 3");
        assert_eq!(Filter.aim(&Value::Pick(0), "- -").unwrap(), "- -");
        assert_eq!(Filter.means("1 3"), Some(Value::Pick(3)));
        assert_eq!(Filter.means("1 -"), Some(Value::Pick(1)));
        assert_eq!(Filter.means("- 3"), Some(Value::Pick(0)));
    }
    #[test]
    fn quiet_of_another_kind_stays_what_was_chosen() {
        assert_eq!(
            Quiet.aim(&Value::On(true), "AlarmsOnly").unwrap(),
            "AlarmsOnly"
        );
        assert_eq!(
            Quiet.aim(&Value::On(true), "Unrestricted").unwrap(),
            "PriorityOnly"
        );
        assert_eq!(Quiet.means("AlarmsOnly"), Some(Value::On(true)));
    }
    #[test]
    fn a_power_setting_changes_the_half_that_is_in_use() {
        let plan = Plan {
            group: GUID::zeroed(),
            id: GUID::zeroed(),
            by: 60,
            kind: Kind::Minutes { step: 5 },
        };
        let now = format!("{:032x} 600 300", 7);
        let to = plan.aim(&Value::Minutes(0), &now).unwrap();
        let (_, both) = Plan::parts(&to).unwrap();
        let used = usize::from(on_battery());
        assert_eq!((both[used], both[1 - used]), (0, [600, 300][1 - used]));
        assert_eq!(plan.means(&to), Some(Value::Minutes(0)));
        assert!(Plan::parts("7 600").is_err());
    }
    /// The documented size: eleven numbers of four bytes.
    #[test]
    fn the_touchpad_structure_is_as_long_as_windows_says() {
        assert_eq!(size_of::<TouchpadParameters>(), 44);
        assert_eq!(std::mem::offset_of!(TouchpadParameters, speed), 24);
    }
    #[test]
    fn nothing_is_done_by_a_test() {
        assert!(!hardware::armed());
        let limit = Duration::from_millis(1);
        for s in rows().iter().filter(|s| s.kind == Kind::Action) {
            assert_eq!(
                act(s.doors, limit, &patient),
                Err(Fault::Unarmed),
                "{}",
                s.id
            );
        }
        assert_eq!(start("ms-settings:display", ""), Err(Fault::Unarmed));
        assert!(!super::super::open("ms-settings:display"));
        assert!(!shut_down_now());
        assert_eq!(
            quietly("ipconfig.exe", &["/flushdns"], None),
            Err(Fault::Unarmed)
        );
    }
}
