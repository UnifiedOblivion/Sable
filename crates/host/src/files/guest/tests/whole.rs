//! Windows' whole menu, as the guest shows it on the hidden desktop. Only
//! entries of our own extension are ever chosen in it.
use super::{
    super::{
        keeper::LIMIT,
        rows::label,
        talk::{Look, Whole, GIVEN},
        whole::CLASS,
    },
    *,
};
use windows::{
    core::BOOL,
    Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

/// Run `work` on a thread that stands on the hidden desktop: only there can
/// it reach the menu's window.
pub(super) fn there<T: Send>(s: &Stage, work: impl FnOnce() -> T + Send) -> T {
    let desk = s._desk.0 .0 as isize;
    std::thread::scope(|scope| {
        let work = move || {
            unsafe { SetThreadDesktop(HDESK(desk as _)) }.unwrap();
            work()
        };
        scope.spawn(work).join().unwrap()
    })
}
/// An open menu of Windows', as another program can see it.
#[derive(Clone, Copy)]
pub struct Popup {
    pub hwnd: HWND,
    menu: HMENU,
}
unsafe extern "system" fn any(hwnd: HWND, found: LPARAM) -> BOOL {
    let mut name = [0u16; 16];
    let n = GetClassNameW(hwnd, &mut name) as usize;
    let is = String::from_utf16_lossy(&name[..n]) == "#32768";
    if is && IsWindowVisible(hwnd).as_bool() {
        *(found.0 as *mut HWND) = hwnd;
        return false.into();
    }
    true.into()
}
impl Popup {
    pub fn now() -> Option<Self> {
        const MN_GETHMENU: u32 = 0x1e1;
        let mut hwnd = HWND::default();
        unsafe {
            let _ = EnumWindows(Some(any), LPARAM(&raw mut hwnd as isize));
            if hwnd.is_invalid() {
                return None;
            }
            let menu = SendMessageW(hwnd, MN_GETHMENU, None, None);
            (menu.0 != 0).then_some(Self {
                hwnd,
                menu: HMENU(menu.0 as _),
            })
        }
    }
    pub fn wait() -> Self {
        let until = Instant::now() + Duration::from_secs(12);
        loop {
            if let Some(it) = Self::now() {
                // Its window is there a little before its first picture.
                std::thread::sleep(Duration::from_millis(60));
                return it;
            }
            assert!(Instant::now() < until, "no menu came");
            std::thread::sleep(Duration::from_millis(5))
        }
    }
    fn count(&self) -> i32 {
        unsafe { GetMenuItemCount(Some(self.menu)) }
    }
    /// The words of its entries. A line has none.
    pub fn names(&self) -> Vec<String> {
        let one = |i| {
            let mut to = [0; 200];
            let n = unsafe { GetMenuStringW(self.menu, i, Some(&mut to), MF_BYPOSITION) };
            label(&String::from_utf16_lossy(&to[..n.max(0) as usize]))
        };
        (0..self.count() as u32).map(one).collect()
    }
    fn has(&self, name: &str) -> bool {
        self.names().iter().any(|n| n == name)
    }
    pub fn press(&self, key: VIRTUAL_KEY) {
        let key = WPARAM(key.0 as usize);
        unsafe { PostMessageW(Some(self.hwnd), WM_KEYDOWN, key, LPARAM(1)) }.unwrap();
        std::thread::sleep(Duration::from_millis(15))
    }
    fn lit(&self) -> Option<usize> {
        let lit = |i: &i32| unsafe {
            let state = GetMenuState(self.menu, *i as u32, MF_BYPOSITION);
            state != u32::MAX && state & MF_HILITE.0 != 0
        };
        (0..self.count()).find(lit).map(|i| i as usize)
    }
    /// Go to an entry with the keyboard alone and choose it.
    pub fn choose(&self, name: &str) {
        let at = self.names().iter().position(|n| n == name).unwrap();
        for _ in 0..80 {
            if self.lit() == Some(at) {
                return self.press(VK_RETURN);
            }
            self.press(VK_DOWN)
        }
        panic!("the keys do not lead to {name}")
    }
}
pub fn gone() {
    let until = Instant::now() + Duration::from_secs(5);
    while Popup::now().is_some() {
        assert!(Instant::now() < until, "the menu is still open");
        std::thread::sleep(Duration::from_millis(10))
    }
}
impl Stage {
    fn whole(&self, number: u128) -> Whole {
        loop {
            match self.next() {
                Told::Whole(n, what) if n == number => return what,
                _ => {}
            }
        }
    }
}
pub const LOOK: Look = Look {
    at: [200, 200, 200, 200],
    keys: true,
    shift: false,
    dark: true,
    can: 1,
};

#[test]
fn the_whole_menu_is_windows_own_with_others_in_it() {
    let others = running();
    let s = Stage::new(&[GOOD, COMMAND, SLOW]);
    let number = s.guest.whole(None, s.files(2), LOOK);
    there(&s, || {
        let menu = Popup::wait();
        for ours in ["Odd: count 2", "Odd: second", "Odd: more"] {
            assert!(menu.has(ours), "{ours} is not in {:?}", menu.names())
        }
        // Nothing stands there that Files cannot carry out.
        let taken = menu.names();
        assert!(taken
            .iter()
            .all(|n| !["Cut", "Copy", "Delete", "Rename"].contains(&&**n)));
        assert!(!taken.first().unwrap().is_empty() && !taken.last().unwrap().is_empty());
        assert!(taken
            .windows(2)
            .all(|w| !(w[0].is_empty() && w[1].is_empty())));
        // Whoever came with the keyboard stands on the first one.
        assert_eq!(menu.lit(), Some(0));
        menu.choose("Odd: second")
    });
    assert_eq!(s.noted(), "chosen 1 of 2");
    assert_eq!(s.whole(number), Whole::Back);
    // Closed with the keyboard: nothing is done.
    let number = s.guest.whole(None, s.files(1), LOOK);
    there(&s, || {
        let menu = Popup::wait();
        assert!(menu.has("Odd: count 1"));
        // The window it belongs to is nothing to look at.
        let owner = unsafe { FindWindowW(CLASS, None) }.unwrap();
        assert!(!unsafe { IsWindowVisible(owner) }.as_bool());
        menu.press(VK_ESCAPE);
        gone()
    });
    assert_eq!(s.whole(number), Whole::Back);
    assert!(!s.notes.exists());
    // What our menu has asked for the same files is not asked again.
    let (number, _) = s.ask(s.files(1));
    let all = Look {
        can: 0b1111_1111,
        ..LOOK
    };
    assert_eq!(s.guest.whole(Some(number), s.files(1), all), number);
    there(&s, || {
        let menu = Popup::wait();
        for ours in ["Cut", "Copy", "Delete", "Rename"] {
            assert!(menu.has(ours), "{ours} is not in {:?}", menu.names())
        }
        menu.choose("Rename")
    });
    let rename = GIVEN.iter().position(|g| *g == "rename").unwrap() as u8;
    assert_eq!(s.whole(number), Whole::Given(rename));
    // The empty space of a folder, and Files gone while it is open.
    let on = Target::Space(s.dir.clone());
    s.guest.whole(None, on, LOOK);
    there(&s, || {
        assert!(Popup::wait().has("New"));
        s.guest.leave();
        gone()
    });
    // Nothing keeps the guest once its menu is closed.
    let until = Instant::now() + Duration::from_secs(6);
    while running().iter().any(|p| !others.contains(p)) {
        assert!(Instant::now() < until, "the guest is still there");
        std::thread::sleep(Duration::from_millis(20))
    }
}
/// The one that hangs is not in it, and holds it up for a second at most.
#[test]
fn the_whole_menu_does_not_wait_for_one_that_hangs() {
    let s = Stage::new(&[GOOD, HANGS_WHEN_ASKED]);
    for most in [4000, 2000] {
        let from = Instant::now();
        let number = s.guest.whole(None, s.files(1), LOOK);
        there(&s, || {
            let menu = Popup::wait();
            let took = from.elapsed();
            println!("Windows' menu after {took:?}");
            assert!(took < Duration::from_millis(most), "{took:?}");
            assert_eq!(
                menu.names().iter().filter(|n| *n == "Odd: second").count(),
                1
            );
            // It is named while the menu is open, and that stays.
            std::thread::sleep(LIMIT + Duration::from_millis(500));
            assert!(Popup::now().is_some());
            menu.press(VK_ESCAPE);
            gone()
        });
        assert_eq!(s.whole(number), Whole::Back);
    }
    let (_, seen) = s.ask(s.files(1));
    assert_eq!(seen.left(), [name(HANGS_WHEN_ASKED)]);
}
#[test]
fn a_crash_out_of_the_whole_menu_is_told_and_files_goes_on() {
    let s = Stage::new(&[CRASHES_WHEN_CHOSEN]);
    let number = s.guest.whole(None, s.files(1), LOOK);
    there(&s, || Popup::wait().choose("Odd: second"));
    let (mut fell, mut back) = (false, false);
    while !fell || !back {
        match s.next() {
            Told::Fell(who) => fell = who == files::menu::words::REST,
            Told::Whole(n, what) => back = n == number && what == Whole::Back,
            _ => {}
        }
    }
    let (_, seen) = s.ask(s.files(1));
    assert_eq!(seen.names(), THREE)
}
