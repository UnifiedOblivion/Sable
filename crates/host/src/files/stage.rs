//! A desktop of Windows' that nobody is looking at. Every window a test opens
//! stands there, so nothing appears in front of whoever uses the PC.
use super::*;
use windows::{
    core::{Owned, PCWSTR},
    Win32::{
        Graphics::Gdi::*,
        Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS},
        System::StationsAndDesktops::*,
    },
};

struct Desk(HDESK);
impl Drop for Desk {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseDesktop(self.0);
        }
    }
}
/// Run `work` on a thread of its own whose windows open on the test desktop.
pub fn on_stage<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| {
        s.spawn(|| unsafe {
            let name: Vec<u16> = "SableFilesTests\0".encode_utf16().collect();
            // Everything a window needs, and no right to show the desktop.
            let rights = [
                DESKTOP_CREATEWINDOW,
                DESKTOP_CREATEMENU,
                DESKTOP_ENUMERATE,
                DESKTOP_HOOKCONTROL,
                DESKTOP_READOBJECTS,
                DESKTOP_WRITEOBJECTS,
            ];
            let desk = Desk(
                CreateDesktopW(
                    PCWSTR(name.as_ptr()),
                    PCWSTR::null(),
                    None,
                    DESKTOP_CONTROL_FLAGS(0),
                    rights.iter().fold(0, |all, r| all | r.0),
                    None,
                )
                .unwrap(),
            );
            SetThreadDesktop(desk.0).unwrap();
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let done = work();
            CoUninitialize();
            done
        })
        .join()
        .unwrap()
    })
}
/// Let the windows of this thread take their messages for a while.
pub fn settle(ms: u64) {
    let end = std::time::Instant::now() + Duration::from_millis(ms);
    while std::time::Instant::now() < end {
        turn();
        std::thread::sleep(Duration::from_millis(1))
    }
}
pub fn turn() {
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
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
