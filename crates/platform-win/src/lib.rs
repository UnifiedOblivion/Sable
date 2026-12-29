pub mod accent;
pub mod agents;
pub mod apart;
pub mod chord;
pub mod clipboard;
pub mod contrast;
pub mod discovery;
pub mod dragout;
pub mod exchange;
pub mod files;
mod focus;
pub mod folders;
pub mod hands;
pub mod hardware;
pub mod hotkeys;
pub mod icons;
pub mod insert;
pub mod insides;
pub mod listing;
pub mod pictures;
pub mod pipe;
pub mod places;
pub mod players;
pub mod preferences;
pub mod recycle;
pub mod screens;
pub mod seen;
pub mod settings;
pub mod shell;
pub mod shortcuts;
pub mod sound;
#[cfg(test)]
mod stage;
pub mod storage;
pub mod taskbar;
pub mod tune;
pub mod turn;
pub mod vitals;
pub mod volume;
pub mod widgets;
pub use focus::*;
pub use hotkeys::*;
use windows::{
    core::Result,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{
            Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
            Diagnostics::ToolHelp::*,
            Performance::*,
            ProcessStatus::*,
            Threading::*,
        },
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

macro_rules! owner {
    ($name:ident,$ty:ty,$release:expr) => {
        pub struct $name(pub $ty);
        impl Drop for $name {
            fn drop(&mut self) {
                if !self.0.is_invalid() {
                    unsafe {
                        let _ = ($release)(self.0);
                    }
                }
            }
        }
    };
}
owner!(Window, HWND, DestroyWindow);
owner!(MemoryDc, HDC, DeleteDC);
owner!(Bitmap, HBITMAP, |v: HBITMAP| DeleteObject(v.into()));
owner!(Brush, HBRUSH, |v: HBRUSH| DeleteObject(v.into()));
owner!(Region, HRGN, |v: HRGN| DeleteObject(v.into()));
owner!(Icon, HICON, DestroyIcon);
owner!(Process, HANDLE, CloseHandle);
/// A COM apartment of this thread's own, for as long as it asks the shell
/// for something. The shell's libraries stay loaded only while some thread
/// has an apartment. One that asks without any can lose the code it is
/// running in when another thread closes the last: the whole program ends.
pub struct Apartment(bool);
impl Apartment {
    pub fn enter() -> Self {
        // A thread that already has one of the other kind keeps it, and is
        // as safe with that.
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}
pub fn dpi_aware() -> Result<()> {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }
}
#[derive(Clone, Copy)]
pub struct Monitor {
    pub work: RECT,
    pub screen: RECT,
    pub scale: f32,
}
impl Monitor {
    pub fn current(cursor: bool) -> Result<Self> {
        unsafe {
            let m = if cursor {
                let mut pt = POINT::default();
                GetCursorPos(&mut pt)?;
                MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST)
            } else {
                MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY)
            };
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            GetMonitorInfoW(m, &mut info).ok()?;
            let (mut x, mut y) = (96, 96);
            GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y)?;
            Ok(Self {
                work: info.rcWork,
                screen: info.rcMonitor,
                scale: x as f32 / 96.,
            })
        }
    }
    pub fn rect(self, width: f32, height: f32, anchor: f32) -> RECT {
        let w = (width * self.scale).round() as i32;
        let h = (height * self.scale).round() as i32;
        let left = (self.work.left + self.work.right - w) / 2;
        let top = self.work.top + ((self.work.bottom - self.work.top - h) as f32 * anchor) as i32;
        RECT {
            left,
            top,
            right: left + w,
            bottom: top + h,
        }
    }
}
#[test]
fn dpi_placement() {
    let monitor = Monitor {
        screen: RECT::default(),
        work: RECT {
            left: -2560,
            top: -200,
            right: 0,
            bottom: 1200,
        },
        scale: 1.5,
    };
    let b = monitor.rect(680., 484., 1.);
    assert_eq!((b.left, b.right, b.bottom), (-1790, -770, 1200));
    assert_eq!(monitor.rect(112., 24., 0.).top, -200)
}
pub fn reduced_motion() -> bool {
    unsafe {
        let mut on = 1i32;
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        on == 0
    }
}
/// Remove every Windows 11 DWM frame, rounded-corner shell, outer border
/// outline, shadow, and transition box from a custom-shaped floating surface
/// so DWM never draws a visible rectangle around transparent HWND bounds.
pub fn frameless(hwnd: HWND) {
    unsafe {
        let no_round = DWMWCP_DONOTROUND.0;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const no_round).cast(),
            4,
        );
        let no_border = DWMWA_COLOR_NONE;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, (&raw const no_border).cast(), 4);
        let no_nc = DWMNCRP_DISABLED.0;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_NCRENDERING_POLICY, (&raw const no_nc).cast(), 4);
        let no_anim = 1i32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&raw const no_anim).cast(),
            4,
        );
    }
}
/// Give a window that draws its own frame the round corners and the shadow of
/// any other window. Windows leaves them out where nothing of its own frame
/// is seen. A maximized window has square corners all the same.
pub fn rounded(hwnd: HWND) {
    let round = DWMWCP_ROUND.0;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const round).cast(),
            4,
        );
    }
}
pub fn backdrop(hwnd: HWND, acrylic: bool, mica: bool) -> bool {
    unsafe {
        let set =
            |attr, n: i32| DwmSetWindowAttribute(hwnd, attr, (&raw const n).cast(), 4).is_ok();
        let dark = set(DWMWA_USE_IMMERSIVE_DARK_MODE, 1);
        let mode = if !acrylic {
            DWMSBT_NONE
        } else if mica {
            DWMSBT_MAINWINDOW
        } else {
            DWMSBT_TRANSIENTWINDOW
        };
        if !acrylic {
            frameless(hwnd);
            let _ = set(DWMWA_SYSTEMBACKDROP_TYPE, mode.0);
            return false;
        }
        let nc = set(DWMWA_NCRENDERING_POLICY, DWMNCRP_USEWINDOWSTYLE.0);
        let border = DWMWA_COLOR_DEFAULT;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, (&raw const border).cast(), 4);
        let corners = set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0);
        set(DWMWA_SYSTEMBACKDROP_TYPE, mode.0) && dark && nc && corners
    }
}
fn frequency() -> i64 {
    unsafe {
        static FREQ: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
        *FREQ.get_or_init(|| {
            let mut f = 0;
            QueryPerformanceFrequency(&mut f).unwrap();
            f
        })
    }
}
pub fn counter() -> i64 {
    let mut n = 0;
    unsafe {
        QueryPerformanceCounter(&mut n).unwrap();
    }
    n
}
pub fn elapsed_ms(start: i64) -> f64 {
    (counter() - start) as f64 * 1000. / frequency() as f64
}
pub fn now() -> f64 {
    counter() as f64 / frequency() as f64
}
fn ticks(t: FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}
fn times(p: HANDLE) -> Result<(u64, u64)> {
    unsafe {
        let mut t = [FILETIME::default(); 4];
        GetProcessTimes(p, &mut t[0], &mut t[1], &mut t[2], &mut t[3])?;
        Ok((ticks(t[0]), ticks(t[2]) + ticks(t[3])))
    }
}
pub fn cpu_time() -> Result<u64> {
    unsafe { Ok(times(GetCurrentProcess())?.1) }
}
pub fn process_age_ms() -> Result<f64> {
    unsafe {
        Ok(
            ticks(windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime())
                .saturating_sub(times(GetCurrentProcess())?.0) as f64
                / 10000.,
        )
    }
}
// Count this instance and its live helpers. A running desktop and an offline
// proof can share a filename without sharing a process tree.
fn tree_size(root: u32, processes: &[(u32, u32)]) -> u32 {
    let mut tree = vec![root];
    let mut next = 0;
    while next < tree.len() {
        for &(pid, parent) in processes {
            if parent == tree[next] && !tree.contains(&pid) {
                tree.push(pid);
            }
        }
        next += 1;
    }
    tree.len() as u32
}

#[test]
fn process_samples_include_helpers_but_exclude_other_sessions() {
    let list = [(9, 7), (8, 7), (7, 3), (1, 0), (2, 1), (3, 1), (5, 2)];
    assert_eq!(tree_size(3, &list), 4);
    assert_eq!(tree_size(5, &list), 1);
    assert_eq!(tree_size(1, &[(1, 2), (2, 1)]), 2);
}

pub fn process_count() -> Result<u32> {
    unsafe {
        let snap = Process(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?);
        let mut p = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut processes = Vec::new();
        Process32FirstW(snap.0, &mut p)?;
        loop {
            processes.push((p.th32ProcessID, p.th32ParentProcessID));
            if Process32NextW(snap.0, &mut p).is_err() {
                break;
            }
        }
        Ok(tree_size(GetCurrentProcessId(), &processes))
    }
}
#[derive(serde::Serialize, Debug)]
pub struct Stats {
    pub ws_mib: f64,
    pub private_mib: f64,
    pub gdi: u32,
    pub user: u32,
    pub handles: u32,
    pub processes: u32,
}
fn memory() -> Result<PROCESS_MEMORY_COUNTERS_EX> {
    let mut mem = PROCESS_MEMORY_COUNTERS_EX::default();
    unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&raw mut mem).cast(),
            size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        )?
    };
    Ok(mem)
}
/// The memory in use alone, in MiB. [`Stats::read`] also lists every process
/// on the PC, which takes milliseconds.
pub fn working_set_mib() -> Result<f64> {
    Ok(memory()?.WorkingSetSize as f64 / 1048576.)
}
/// Give Windows back the pages of the heap that nothing is in. Work that is
/// over leaves them behind, and the heap keeps them for the next.
pub fn release_free_heap() -> Result<()> {
    use windows::Win32::System::{
        Memory::{HeapOptimizeResources, HeapSetInformation},
        SystemServices::{
            HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, HEAP_OPTIMIZE_RESOURCES_INFORMATION,
        },
    };
    let how = HEAP_OPTIMIZE_RESOURCES_INFORMATION {
        Version: HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION,
        Flags: 0,
    };
    // No heap named is every heap there is.
    unsafe {
        HeapSetInformation(
            None,
            HeapOptimizeResources,
            Some((&raw const how).cast()),
            size_of_val(&how),
        )
    }
}
impl Stats {
    pub fn read() -> Result<Self> {
        unsafe {
            let processes = process_count()?;
            let p = GetCurrentProcess();
            let mem = memory()?;
            let mut handles = 0;
            GetProcessHandleCount(p, &mut handles)?;
            Ok(Self {
                ws_mib: mem.WorkingSetSize as f64 / 1048576.,
                private_mib: mem.PrivateUsage as f64 / 1048576.,
                gdi: GetGuiResources(p, GR_GDIOBJECTS),
                user: GetGuiResources(p, GR_USEROBJECTS),
                handles,
                processes,
            })
        }
    }
}
