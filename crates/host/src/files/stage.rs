//! A desktop of Windows' that nobody is looking at. Every window a test opens
//! stands there, so nothing appears in front of whoever uses the PC.
use super::*;
use windows::{
    core::{Owned, HSTRING, PCWSTR},
    Win32::{
        Graphics::Gdi::*,
        Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS},
        System::StationsAndDesktops::*,
    },
};

/// What it is called. Tests of several programs run side by side, and Windows
/// refuses a desktop that another one is just letting go.
pub fn name() -> String {
    format!("SableFilesTests-{}", std::process::id())
}
/// The one of this process. Windows takes it away when the process ends.
fn desk() -> HDESK {
    static DESK: std::sync::OnceLock<isize> = std::sync::OnceLock::new();
    let made = DESK.get_or_init(|| {
        // Everything a window needs, and no right to show the desktop.
        let rights = [
            DESKTOP_CREATEWINDOW,
            DESKTOP_CREATEMENU,
            DESKTOP_ENUMERATE,
            DESKTOP_HOOKCONTROL,
            DESKTOP_READOBJECTS,
            DESKTOP_WRITEOBJECTS,
        ];
        let rights = rights.iter().fold(0, |all, r| all | r.0);
        let (name, flags) = (HSTRING::from(name()), DESKTOP_CONTROL_FLAGS(0));
        let made = unsafe { CreateDesktopW(&name, PCWSTR::null(), None, flags, rights, None) };
        made.unwrap().0 as isize
    });
    HDESK(*made as _)
}
/// Run `work` on a thread of its own whose windows open on the test desktop.
pub fn on_stage<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| {
        s.spawn(|| unsafe {
            SetThreadDesktop(desk()).unwrap();
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let done = work();
            CoUninitialize();
            done
        })
        .join()
        .unwrap()
    })
}
/// Run `work` on another thread of the same desktop, while the windows of
/// this one live on. A screen reader stands there.
pub fn beside<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    let desk = unsafe { GetThreadDesktop(GetCurrentThreadId()) }.unwrap().0 as isize;
    std::thread::scope(|s| {
        let other = s.spawn(move || unsafe {
            SetThreadDesktop(HDESK(desk as _)).unwrap();
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            let done = work();
            CoUninitialize();
            done
        });
        while !other.is_finished() {
            settle(5)
        }
        other.join().unwrap()
    })
}
/// The windows of this thread with the first of them, which shows a folder.
/// Sable's settings on this PC are not read.
pub fn open(folder: &Path, prefs: Preferences) -> HWND {
    begin(Ask::Folder(folder.into()), prefs)
}
/// The same with whatever is asked for.
pub fn begin(ask: Ask, prefs: Preferences) -> HWND {
    begin_in(None, ask, prefs)
}
/// The same with a folder of the test's own for what is kept.
pub fn begin_in(data: Option<&Path>, ask: Ask, prefs: Preferences) -> HWND {
    let mut m = Manager::new(data.map(PathBuf::from), Post::new().unwrap()).unwrap();
    m.show = SW_SHOWNA;
    m.turns.cards = false;
    m.prefs = prefs;
    m.dress(None);
    let hwnd = m.ask(ask).unwrap();
    MANAGER.set(Some(m));
    hwnd
}
/// Close every window and forget them.
pub fn leave() {
    if let Some(m) = MANAGER.take() {
        for w in &m.windows {
            unsafe {
                let _ = DestroyWindow(w.hwnd);
            }
        }
    }
}
/// Let the windows live until something is so. False when it is not after
/// this many milliseconds.
pub(super) fn until(ms: u64, mut is: impl FnMut(&mut Manager) -> bool) -> bool {
    let end = std::time::Instant::now() + Duration::from_millis(ms);
    // At rest they would sleep for good, so a clock looks in.
    let clock = unsafe { SetTimer(None, 0, 5, None) };
    let mut done = false;
    while !done && std::time::Instant::now() < end {
        turn();
        done = manager(&mut is) == Some(true)
    }
    unsafe {
        let _ = KillTimer(None, clock);
    }
    done
}
pub fn settle(ms: u64) {
    until(ms, |_| false);
}
/// The first window has its folder and is shown.
pub(super) fn is_there(m: &mut Manager) -> bool {
    let w = &m.windows[0];
    w.waits.is_none() && w.files.pane().folder.is_some() && !w.dirty
}
/// A folder of the test's own under the system's temporary one, gone when
/// the test ends.
pub struct Scratch(pub PathBuf);
impl Scratch {
    pub fn new(name: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let id = format!("sable-files-window-{name}-{}-{n}", std::process::id());
        let dir = std::env::temp_dir().join(id);
        assert!(!listing::kept_out(&dir));
        std::fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    pub fn file(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, name).unwrap();
        path
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
/// A window as Windows' compositor has it.
pub fn photograph(hwnd: HWND) -> Image {
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(hwnd, &mut r).unwrap();
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let screen = GetDC(None);
        let dc = MemoryDc(CreateCompatibleDC(Some(screen)));
        ReleaseDC(None, screen);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let page =
            Owned::new(CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap());
        SelectObject(dc.0, (*page).into());
        // PW_RENDERFULLCONTENT.
        assert!(PrintWindow(hwnd, dc.0, PRINT_WINDOW_FLAGS(2)).as_bool());
        let _ = GdiFlush();
        let pixels = std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize).to_vec();
        Image {
            width: w as u32,
            height: h as u32,
            pixels,
        }
    }
}
