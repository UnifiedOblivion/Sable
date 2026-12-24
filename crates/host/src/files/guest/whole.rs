//! Windows' whole menu, as File Explorer has it: built, shown and carried
//! out here, with everybody in it who is not left out. It is a menu of
//! Windows' own, so the keyboard and screen readers know it.
use super::{
    cell::{self, Hall, Lists, Question},
    others::{opening, Filled},
    rows::{FIRST, LAST},
    talk::{Hear, Look, Step, Target, Who, Whole, GIVEN},
    verbs::windows_menu,
};
use platform_win::{listing::KeptOut, Apartment};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{atomic::Ordering, Arc},
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{LibraryLoader::*, Threading::GetCurrentProcessId},
        UI::{Input::KeyboardAndMouse::VK_DOWN, Shell::*, WindowsAndMessaging::*},
    },
};

/// The place of an entry in [`GIVEN`].
const RENAME: usize = 4;

/// The menu of a thread.
#[derive(Clone)]
struct Open {
    /// Whoever fills and draws it.
    by: IContextMenu,
    say: Rc<dyn Fn(Whole)>,
}
thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
}
/// Tests find the menu by its owner.
pub const CLASS: PCWSTR = w!("Sable.Files.Guest");

/// Messages about the menu go to those who put their entries into it.
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let open = || OPEN.with(|o| o.try_borrow().ok()?.clone());
    if msg == WM_ACTIVATE && w.0 as u32 & 0xffff == WA_INACTIVE {
        // Something was clicked beside the menu, or what was chosen in it has
        // opened a window.
        if let Some(open) = open() {
            (open.say)(Whole::Gone)
        }
    }
    if matches!(
        msg,
        WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR
    ) {
        if let Some(open) = open().map(|o| o.by) {
            if msg == WM_INITMENUPOPUP {
                opening(&open, HMENU(w.0 as _), l.0 as u32 & 0xffff);
                return LRESULT(0);
            }
            let mut out = LRESULT(0);
            if let Ok(open) = open.cast::<IContextMenu3>() {
                if open.HandleMenuMsg2(msg, w, l, Some(&mut out)).is_ok() {
                    return out;
                }
            } else if let Ok(open) = open.cast::<IContextMenu2>() {
                if msg != WM_MENUCHAR && open.HandleMenuMsg(msg, w, l).is_ok() {
                    return LRESULT(1);
                }
            }
        }
    }
    DefWindowProcW(hwnd, msg, w, l)
}
struct Owner(HWND);
impl Owner {
    fn new(at: RECT) -> Result<Self> {
        unsafe {
            let h = HINSTANCE(GetModuleHandleW(None)?.0);
            // It is there already from the second time on.
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: h,
                lpszClassName: CLASS,
                ..Default::default()
            });
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                CLASS,
                PCWSTR::null(),
                WS_POPUP,
                at.left,
                at.top,
                0,
                0,
                None,
                None,
                Some(h),
                None,
            )
            .map(Self)
        }
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}
/// Have Windows' menus of this process dark or light. The two functions have
/// a number and no name. File Explorer's own menu is dark by them.
fn dress(dark: bool) {
    type Prefer = unsafe extern "system" fn(i32) -> i32;
    type Flush = unsafe extern "system" fn();
    const FORCE_DARK: i32 = 2;
    const FORCE_LIGHT: i32 = 3;
    unsafe {
        let Ok(theme) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
        else {
            return;
        };
        let by = |n: usize| GetProcAddress(theme, PCSTR(n as *const u8));
        if let (Some(prefer), Some(flush)) = (by(135), by(136)) {
            let prefer: Prefer = std::mem::transmute(prefer);
            let flush: Flush = std::mem::transmute(flush);
            prefer(if dark { FORCE_DARK } else { FORCE_LIGHT });
            flush()
        }
    }
}

/// The menu that is wanted.
pub struct Show {
    pub number: u128,
    pub on: Target,
    pub look: Look,
    /// Who is not to be in it.
    pub out: Vec<u128>,
}
impl Show {
    fn can(&self, i: usize) -> bool {
        self.look.can & 1 << i != 0
    }
    fn at(&self) -> RECT {
        let [left, top, right, bottom] = self.look.at;
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }
    fn build(&self) -> Result<Filled> {
        let mut how = CMF_NORMAL;
        if self.look.shift {
            how |= CMF_EXTENDEDVERBS
        }
        if self.can(RENAME) {
            how |= CMF_CANRENAME
        }
        let question = Question {
            number: self.number,
            on: self.on.clone(),
            sorts: Default::default(),
            lists: Lists::of(&self.on)?,
            px: 16,
        };
        let open = Filled::new(windows_menu(&question)?, &Arc::new(question), how)?;
        self.tidy(&open);
        Ok(open)
    }
    /// Take out what changes files and Files cannot carry out yet, and the
    /// lines that then part nothing.
    fn tidy(&self, open: &Filled) {
        let menu = open.menu;
        let count = |menu| unsafe { GetMenuItemCount(Some(menu)) }.max(0) as u32;
        for i in (0..count(menu)).rev() {
            let given = given(open, unsafe { GetMenuItemID(menu, i as i32) });
            let out = given.is_some_and(|g| !self.can(g));
            // The tests look at nothing of this one, not even its words.
            #[cfg(test)]
            let out = out || {
                let mut name = [0; 64];
                let n = unsafe { GetMenuStringW(menu, i, Some(&mut name), MF_BYPOSITION) };
                let name = String::from_utf16_lossy(&name[..n as usize]);
                name.replace('&', "").to_lowercase().contains("file pilot")
            };
            if out {
                unsafe {
                    let _ = DeleteMenu(menu, i, MF_BYPOSITION);
                }
            }
        }
        let is_line = |i: u32| {
            let state = unsafe { GetMenuState(menu, i, MF_BYPOSITION) };
            // One that opens others has their number in the upper half.
            let opens = !unsafe { GetSubMenu(menu, i as i32) }.is_invalid();
            state != u32::MAX && !opens && state & MF_SEPARATOR.0 != 0
        };
        for i in (0..count(menu)).rev() {
            let alone = i == 0 || i + 1 == count(menu) || is_line(i - 1);
            if is_line(i) && alone {
                unsafe {
                    let _ = DeleteMenu(menu, i, MF_BYPOSITION);
                }
            }
        }
    }
    /// The entry that was chosen. Nought is none.
    fn ask(&self, open: &Filled, owner: HWND) -> u32 {
        let at = self.at();
        let beside = TPMPARAMS {
            cbSize: size_of::<TPMPARAMS>() as u32,
            rcExclude: at,
        };
        unsafe {
            let _ = SetForegroundWindow(owner);
            if self.look.keys {
                // The first entry is chosen, as whoever has no pointer needs.
                let down = WPARAM(VK_DOWN.0 as usize);
                let _ = PostMessageW(Some(owner), WM_KEYDOWN, down, LPARAM(1));
            }
            let mut how = TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_VERTICAL;
            if GetSystemMetrics(SM_MENUDROPALIGNMENT) != 0 {
                how |= TPM_RIGHTALIGN
            }
            let (x, y) = (at.left, at.bottom);
            TrackPopupMenuEx(open.menu, how.0, x, y, owner, Some(&beside)).0 as u32
        }
    }
    /// On a thread of its own, for it may be open for long.
    pub fn run(self, hall: Arc<Hall>, slot: u16) {
        std::thread::spawn(move || {
            let _apartment = Apartment::enter();
            let mut out = KeptOut::default();
            out.add(self.out.iter().copied());
            let number = self.number;
            let (at, who) = ((number, slot), Who::menu());
            let to = hall.clone();
            let say = move |what| {
                to.give_way();
                to.say(number, &Hear::Whole(what))
            };
            dress(self.look.dark);
            // Whoever is in it was asked alone before, and answered. So this
            // has a limit, and the open menu has none.
            let made = hall.step(at, Step::Answers, &who, || {
                Ok::<_, Error>((Owner::new(self.at())?, self.build()?))
            });
            match made {
                Err(e) => {
                    eprintln!("Files: Windows' menu: {e}");
                    say(Whole::Back)
                }
                // Somebody has gone elsewhere, and is not called back.
                Ok(_) if !hall.is_in_front() => say(Whole::Gone),
                Ok((owner, open)) => {
                    let (by, say) = (open.by.clone(), Rc::new(say));
                    OPEN.set(Some(Open {
                        by,
                        say: say.clone(),
                    }));
                    hall.step(at, Step::Does, &who, || self.show(&open, owner.0, &*say));
                    OPEN.set(None)
                }
            }
            hall.busy.fetch_sub(1, Ordering::Relaxed);
        });
    }
    fn show(&self, open: &Filled, owner: HWND, say: &dyn Fn(Whole)) {
        let id = self.ask(open, owner);
        // Whoever clicked into another window is there now.
        let here = || {
            let front = unsafe { GetForegroundWindow() };
            front == owner || front.is_invalid()
        };
        let back = || say(if here() { Whole::Back } else { Whole::Gone });
        if id == 0 {
            return back();
        }
        if let Some(given) = given(open, id) {
            return say(Whole::Given(given as u8));
        }
        let at = (self.look.at[0], self.look.at[1]);
        if let Err(e) = open.act_for(owner, (id - FIRST) as u16, at) {
            eprintln!("Files: an entry of Windows' menu: {e}")
        }
        // Without a window of its own it is over, and Files goes on.
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_millis(300) && here() {
            cell::rest(20)
        }
        back();
        cell::stay_for_windows()
    }
}
/// Close whatever menu is open: whoever wanted it is gone.
pub fn close() {
    let mut last = None;
    unsafe {
        while let Ok(owner) = FindWindowExW(None, last, CLASS, None) {
            let mut of = 0;
            GetWindowThreadProcessId(owner, Some(&mut of));
            if of == GetCurrentProcessId() {
                let _ = PostMessageW(Some(owner), WM_CANCELMODE, WPARAM(0), LPARAM(0));
            }
            last = Some(owner)
        }
    }
}
/// Which of the entries it is that Files carries out.
fn given(open: &Filled, id: u32) -> Option<usize> {
    // One that opens others has none.
    let id = id.checked_sub(FIRST).filter(|id| *id <= LAST)?;
    let verb = open.verb(id)?;
    GIVEN.iter().position(|g| verb.eq_ignore_ascii_case(g))
}
