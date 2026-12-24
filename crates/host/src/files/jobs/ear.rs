//! How a process that is at rest hears that files are being changed.
//!
//! It has no connection to a worker, because there is none. When one starts,
//! for whomever, it rings here, and each process with an [`Ear`] calls
//! [`Jobs::join`](super::Jobs::join). Until then nothing wakes and nothing is
//! asked again and again.
use std::{cell::RefCell, rc::Rc};
use windows::{
    core::{w, Result, PCWSTR},
    Win32::{Foundation::*, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*},
};

const CLASS: PCWSTR = w!("Sable.Files.Jobs");
const RUNG: u32 = WM_APP + 1;
type Hears = Rc<dyn Fn()>;
thread_local! {
    static HEARS: RefCell<Vec<(isize, Hears)>> = const { RefCell::new(vec![]) };
}
/// A window nobody sees. It lives on the thread that made it, which has to
/// take its messages.
pub struct Ear(HWND);
impl Ear {
    /// `hears` is called on this thread, between two messages of its own.
    pub fn new(hears: impl Fn() + 'static) -> Result<Self> {
        let hwnd = unsafe {
            let h = HINSTANCE(GetModuleHandleW(None)?.0);
            // Refused when it is there already, which is as good.
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(proc),
                hInstance: h,
                lpszClassName: CLASS,
                ..Default::default()
            });
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                CLASS,
                PCWSTR::null(),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(h),
                None,
            )?
        };
        HEARS.with_borrow_mut(|all| all.push((hwnd.0 as isize, Rc::new(hears))));
        Ok(Self(hwnd))
    }
}
impl Drop for Ear {
    fn drop(&mut self) {
        // Its thread may be at its end already, and the list gone with it.
        let _ = HEARS.try_with(|all| {
            all.borrow_mut().retain(|e| e.0 != self.0 .0 as isize);
        });
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg != RUNG {
        return DefWindowProcW(hwnd, msg, w, l);
    }
    let own = |e: &&(isize, Hears)| e.0 == hwnd.0 as isize;
    let hears = HEARS.with_borrow(|all| all.iter().find(own).map(|e| e.1.clone()));
    if let Some(hears) = hears {
        hears()
    }
    LRESULT(0)
}
/// A worker has started. Everybody who shows jobs may want to hear of it.
pub fn ring() {
    let mut last = None;
    while let Ok(ear) = unsafe { FindWindowExW(Some(HWND_MESSAGE), last, CLASS, None) } {
        unsafe {
            let _ = PostMessageW(Some(ear), RUNG, WPARAM(0), LPARAM(0));
        }
        last = Some(ear)
    }
}
