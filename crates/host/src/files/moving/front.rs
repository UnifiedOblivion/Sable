//! To the program that has a file open.
use super::*;
use windows::{
    core::BOOL,
    Win32::System::{StationsAndDesktops::*, Threading::GetCurrentThreadId},
};

struct Search {
    process: u32,
    found: Option<HWND>,
}
unsafe extern "system" fn each(hwnd: HWND, search: LPARAM) -> BOOL {
    let search = &mut *(search.0 as *mut Search);
    let mut process = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut process));
    let tool = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TOOLWINDOW.0 as isize != 0;
    let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid());
    let is = process == search.process && IsWindowVisible(hwnd).as_bool() && !tool && !owned;
    if is {
        search.found = Some(hwnd)
    }
    // The first is the one that was used last.
    BOOL::from(!is)
}
/// The window of a program that a person would go to: the one that was used
/// last. Asks none of them, for the program may hang.
pub fn window_of(process: u32) -> Option<HWND> {
    let mut search = Search {
        process,
        found: None,
    };
    unsafe {
        let here = GetThreadDesktop(GetCurrentThreadId()).ok();
        let _ = EnumDesktopWindows(here, Some(each), LPARAM((&raw mut search) as isize));
    }
    search.found
}

impl Manager {
    /// Bring a program to the front that has a file open.
    pub(super) fn go_to_holder(&mut self, hwnd: HWND, number: u128, row: Option<u32>, i: usize) {
        let Some(moving) = &self.moving else { return };
        let Some(job) = moving.jobs.board.job(number) else {
            return;
        };
        let asked = row.and_then(|id| moving.who.get(&(number, id)).cloned());
        let who = asked.unwrap_or_else(|| {
            let all = asks::troubles(job);
            let of = all.iter().find(|t| row.is_none_or(|id| t.id == id));
            asks::holders(of.and_then(|t| t.why))
        });
        let Some((process, name)) = who.get(i) else {
            return;
        };
        let Some(to) = window_of(*process) else {
            return self.note(hwnd, said_as::no_window(name));
        };
        #[cfg(test)]
        {
            self.went_to = Some(to)
        }
        if self.show == SW_SHOWNA {
            // Nothing takes the keyboard there.
            return;
        }
        unsafe {
            if frame::minimized(to) {
                // It may hang, and then this thread must not wait for it.
                let _ = ShowWindowAsync(to, SW_RESTORE);
            }
            let _ = SetForegroundWindow(to);
        }
    }
}
