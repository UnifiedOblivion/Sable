//! Files that are dragged out of a window, over one and into one. What is
//! our own and what comes from another program goes the same way here, up to
//! the moment it is let go. What another program has let go is taken in
//! [`drops`](super::drops).
//!
//! While something is dragged Windows has the thread. It calls the window
//! that is dragged over, and a clock has the windows draw meanwhile.
use super::{drops, *};
use ::files::{
    menu::{On, Picked, Wish},
    Cargo, May, Verb,
};
use platform_win::exchange::{
    self, Hand, Held, Lands, Mark, Offer, Said as Told, Words, COPY, LINK, MOVE, NONE,
};
use std::cell::Cell;
use windows::Win32::{Foundation::WAIT_OBJECT_0, System::Threading::WaitForSingleObject};

/// The windows are drawn this often while Windows has the thread, in
/// milliseconds.
const TICK: u32 = 10;
/// What stands for a person's hand in a test.
#[cfg(test)]
pub type Dragged = Box<dyn FnMut(HWND, &windows::Win32::System::Com::IDataObject) -> u32>;

#[derive(Default)]
pub struct Drags {
    /// Somebody has begun to drag these, and Windows does not know yet.
    begun: Option<Begun>,
    /// They are dragged just now.
    own: Option<Own>,
    /// Let go with the right button. A menu asks what to do with them.
    asked: Option<Asked>,
    /// What another program has let go is being taken, and that one waits.
    pub takes: bool,
    #[cfg(test)]
    pub hand: Option<Dragged>,
    /// What counts as the folder for temporary files in a test.
    #[cfg(test)]
    pub temp: Option<PathBuf>,
}
struct Begun {
    window: isize,
    picked: Picked,
    right: bool,
}
#[derive(Clone)]
struct Own {
    files: Arc<Vec<PathBuf>>,
    cargo: Rc<Cargo>,
    landed: Option<Landed>,
}
/// Where something was let go, and what is to be done with it there.
#[derive(Clone, Debug)]
pub struct Landed {
    pub window: isize,
    /// On the displays.
    pub at: (i32, i32),
    pub verb: Verb,
    pub to: PathBuf,
}
struct Asked {
    window: isize,
    to: PathBuf,
    /// Our own files. Those of another program are taken by whoever asked.
    files: Option<Arc<Vec<PathBuf>>>,
    chosen: Option<Verb>,
}
impl Drags {
    /// Another program waits for an answer about what it has let go here.
    pub fn is_busy(&self) -> bool {
        self.takes
    }
    /// Where programs write what they need for a moment. As Windows says it,
    /// which may be a short name or lead over a link.
    pub fn temp(&self) -> PathBuf {
        #[cfg(test)]
        if let Some(temp) = &self.temp {
            return temp.clone();
        }
        std::env::temp_dir()
    }
}

/// What a window hears of a drag.
pub struct Over {
    hwnd: isize,
    brought: RefCell<Option<Brought>>,
}
/// What is dragged over it just now.
#[derive(Clone)]
pub struct Brought {
    pub cargo: Rc<Cargo>,
    /// None where a program only promises some.
    pub files: Option<Arc<Vec<PathBuf>>>,
    own: bool,
    said: Option<Words>,
    /// What the person was last told a drop would do, and with which folder.
    /// None where that is nothing.
    shown: Option<(Verb, PathBuf)>,
    /// The keys that were held then.
    held: Held,
}
impl Over {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd: hwnd.0 as isize,
            brought: RefCell::default(),
        }
    }
    fn hwnd(&self) -> HWND {
        HWND(self.hwnd as _)
    }
    /// Asked of the other program before anything of ours is touched: it may
    /// call back.
    fn read(&self, offer: &Offer, hand: Hand) -> Option<Brought> {
        let own = |m: &mut Manager| m.moving.as_ref()?.drags.own.clone();
        if let Some(own) = manager(own).flatten() {
            return Some(Brought {
                cargo: own.cargo,
                files: Some(own.files),
                own: true,
                said: None,
                shown: None,
                held: hand.held,
            });
        }
        if !offer.has_any() {
            return None;
        }
        let files = offer.files();
        let all = files.as_deref().unwrap_or_default();
        let cargo = Cargo::new(all, may(hand), hand.held.right);
        Some(Brought {
            cargo: Rc::new(cargo),
            files: files.map(Arc::new),
            own: false,
            said: None,
            shown: None,
            held: hand.held,
        })
    }
}
/// What whoever drags them lets others do.
pub(super) fn may(hand: Hand) -> May {
    May {
        copy: hand.may & COPY != 0,
        moves: hand.may & MOVE != 0,
        link: hand.may & LINK != 0,
    }
}
pub(super) fn mods(hand: Hand) -> ::files::Mods {
    ::files::Mods {
        ctrl: hand.held.ctrl,
        shift: hand.held.shift,
        alt: hand.held.alt,
    }
}
impl Lands for Over {
    fn comes(&self, offer: &Offer, hand: Hand) -> u32 {
        let brought = self.read(offer, hand);
        self.brought.replace(brought);
        self.goes_on(offer, hand)
    }
    fn goes_on(&self, offer: &Offer, hand: Hand) -> u32 {
        let Some(mut b) = self.brought.borrow().clone() else {
            return NONE;
        };
        let over = manager(|m| m.dragged_over(self.hwnd(), hand, &b.cargo)).flatten();
        let Some((effect, words, shown)) = over else {
            b.shown = None;
            self.brought.replace(Some(b));
            return NONE;
        };
        let is_new = b.said.as_ref() != Some(&words);
        (b.shown, b.held) = (shown, hand.held);
        b.said = Some(words.clone());
        self.brought.replace(Some(b));
        if is_new {
            offer.describe(&words);
            // Who has no room for our words leaves them to us.
            let labelled = offer.is_labelled();
            manager(|m| m.drag_is_labelled(self.hwnd(), labelled));
        }
        effect
    }
    fn leaves(&self) {
        self.brought.take();
        manager(|m| m.drag_left(self.hwnd()));
    }
    fn lands(&self, offer: &Offer, hand: Hand) -> u32 {
        let Some(b) = self.brought.take() else {
            return NONE;
        };
        // A key may have come up together with the button. What that would do
        // nobody has seen, so it goes by the last label.
        let hand = Hand {
            held: b.held,
            ..hand
        };
        let shown = b.shown.clone();
        let landed = manager(|m| m.let_go_over(self.hwnd(), hand, &b.cargo, shown));
        let Some(landed) = landed.flatten() else {
            return NONE;
        };
        if b.own {
            // Windows' loop is still on this thread, and goes first. Nothing
            // is left to do for whoever dragged them.
            manager(|m| {
                let own = m.moving.as_mut().and_then(|m| m.drags.own.as_mut());
                if let Some(own) = own {
                    own.landed = Some(landed)
                }
            });
            return NONE;
        }
        drops::take(offer, b, landed, hand)
    }
}

impl Manager {
    /// A window takes what is dragged over it from here on.
    pub fn open_door(&mut self, i: usize) {
        if self.moving.is_none() {
            return;
        }
        if self.ole.is_none() {
            self.ole = exchange::Ole::begin()
        }
        let hwnd = self.windows[i].hwnd;
        self.windows[i].door = said(exchange::Door::open(hwnd, Over::new(hwnd)))
    }
    /// Somebody has begun to drag files of a window.
    pub fn drag(&mut self, hwnd: HWND, picked: Picked, right: bool) {
        if let Some(moving) = &mut self.moving {
            moving.drags.begun = Some(Begun {
                window: hwnd.0 as isize,
                picked,
                right,
            })
        }
    }
    /// The point of a window's own that a hand is over.
    fn point_in(hwnd: HWND, hand: Hand) -> (f32, f32) {
        let (x, y) = frame::in_window(hwnd, hand.at);
        let scale = frame::scale(hwnd);
        (x as f32 / scale, y as f32 / scale)
    }
    /// What a drop would do here: for whoever drags it, in words, and for us.
    #[allow(clippy::type_complexity)]
    fn dragged_over(
        &mut self,
        hwnd: HWND,
        hand: Hand,
        cargo: &Rc<Cargo>,
    ) -> Option<(u32, Words, Option<(Verb, PathBuf)>)> {
        if self.moving.as_ref()?.drags.takes {
            // One after the other: somebody waits for the last one.
            return None;
        }
        let i = self.at(hwnd)?;
        self.touched = now();
        self.rested = false;
        let w = &mut self.windows[i];
        w.files.now = now();
        let aimed = w
            .files
            .drag_over(Self::point_in(hwnd, hand), mods(hand), cargo);
        w.dirty = true;
        let mut words = Words::default();
        if let Some((text, name)) = w.files.drag_label() {
            (words.text, words.name) = (text.into(), name);
            words.mark = Mark::No
        }
        let Some((verb, _)) = aimed else {
            return Some((NONE, words, None));
        };
        let (mark, effect) = match verb {
            Verb::Move | Verb::Bin => (Mark::Move, MOVE),
            Verb::Copy => (Mark::Copy, COPY),
            Verb::Link => (Mark::Link, LINK),
        };
        words.mark = mark;
        Some((effect, words, aimed))
    }
    fn drag_is_labelled(&mut self, hwnd: HWND, labelled: bool) {
        if let Some(i) = self.at(hwnd) {
            let w = &mut self.windows[i];
            w.dirty |= w.files.drag_is_labelled(labelled)
        }
    }
    fn drag_left(&mut self, hwnd: HWND) {
        if let Some(i) = self.at(hwnd) {
            let w = &mut self.windows[i];
            w.files.now = now();
            w.files.drag_leaves();
            w.dirty = true
        }
    }
    /// They are let go over a window. What was `shown` last is what happens,
    /// whatever is under the pointer by now. None where nothing comes of that.
    fn let_go_over(
        &mut self,
        hwnd: HWND,
        hand: Hand,
        cargo: &Rc<Cargo>,
        shown: Option<(Verb, PathBuf)>,
    ) -> Option<Landed> {
        self.dragged_over(hwnd, hand, cargo)?;
        let (i, can) = (self.at(hwnd)?, self.can());
        // Nobody may have touched the window so far, and what comes may have
        // to be given a name.
        self.windows[i].files.can = can;
        self.drag_left(hwnd);
        shown.map(|(verb, to)| Landed {
            window: hwnd.0 as isize,
            at: hand.at,
            verb,
            to,
        })
    }
    /// Ask with a menu what to do with what was let go. `files` are our own.
    pub(super) fn ask_drop(
        &mut self,
        landed: &Landed,
        cargo: &Cargo,
        files: Option<Arc<Vec<PathBuf>>>,
    ) {
        let hwnd = HWND(landed.window as _);
        let (Some(i), Some(moving)) = (self.at(hwnd), &mut self.moving) else {
            return;
        };
        moving.drags.asked = Some(Asked {
            window: landed.window,
            to: landed.to.clone(),
            files,
            chosen: None,
        });
        if self.show == SW_SHOWNORMAL && !self.windows[i].files.active {
            // Or the menu would not have the keyboard, nor hear that somebody
            // has clicked elsewhere.
            frame::to_front(hwnd)
        }
        let hand = Hand {
            at: landed.at,
            ..Default::default()
        };
        let (x, y) = Self::point_in(hwnd, hand);
        let verbs = Files::verbs(cargo, &landed.to);
        let wish = Wish {
            on: On::Dropped(landed.to.clone(), verbs),
            at: ::files::Rect::new(x, y, 0., 0.),
            keys: false,
            whole: false,
            asks: None,
        };
        self.open_menu(hwnd, wish)
    }
    /// It was chosen in that menu.
    pub fn drop_chosen(&mut self, hwnd: HWND, verb: Verb) {
        let Some(moving) = &mut self.moving else {
            return;
        };
        let Some(asked) = &mut moving.drags.asked else {
            return;
        };
        if asked.window != hwnd.0 as isize {
            return;
        }
        asked.chosen = Some(verb);
        if let Some(files) = asked.files.take() {
            let to = asked.to.clone();
            moving.drags.asked = None;
            let by = self.by(hwnd);
            self.drop_files(by, files.to_vec(), to, verb, None)
        }
    }
    /// That menu is still open, and nothing was chosen.
    pub(super) fn is_asking_drop(&self) -> bool {
        let asked = self.moving.as_ref().and_then(|m| m.drags.asked.as_ref());
        asked.is_some_and(|a| a.chosen.is_none()) && self.menus.is_open()
    }
    pub(super) fn drop_answer(&mut self) -> Option<Verb> {
        self.moving.as_mut()?.drags.asked.take()?.chosen
    }
    /// Our own files were let go over a window of ours.
    fn land(&mut self, own: &Own, landed: &Landed) {
        if own.cargo.asks && landed.verb != Verb::Bin {
            return self.ask_drop(landed, &own.cargo, Some(own.files.clone()));
        }
        let by = self.by(HWND(landed.window as _));
        let files = own.files.to_vec();
        self.drop_files(by, files, landed.to.clone(), landed.verb, None)
    }
    /// Go on with the windows while Windows has the thread for a drag.
    pub fn tick(&mut self) {
        let (due, until) = self.plan();
        for (handle, bell) in due {
            let Bell::Draw(hwnd) = bell else { continue };
            let is_due = unsafe { WaitForSingleObject(handle, 0) } == WAIT_OBJECT_0;
            if let Some(i) = self.at(hwnd).filter(|_| is_due) {
                said(self.draw(i));
            }
        }
        if until.is_some_and(|t| t <= now()) {
            self.late();
        }
    }
}

/// Hand to Windows what somebody has begun to drag, and stay until it is let
/// go. Never while anybody does something with the windows. False when there
/// is nothing.
pub fn go_out() -> bool {
    let begun = |m: &mut Manager| {
        let drags = &mut m.moving.as_mut()?.drags;
        drags.begun.take().filter(|_| !drags.takes)
    };
    let Some(begun) = manager(begun).flatten() else {
        return false;
    };
    let hwnd = HWND(begun.window as _);
    let Some(_ole) = exchange::Ole::begin() else {
        return true;
    };
    let files = Arc::new(begun.picked.paths());
    let may = May {
        copy: true,
        moves: true,
        link: true,
    };
    let cargo = Rc::new(Cargo::new(&files, may, begun.right));
    // What whoever takes them says: with the end of the drag, beside it, and
    // where it went on reading, with the end of that. Only where every word is
    // for a move they are left to us, and then once.
    let words = Rc::new(Heard::default());
    let post = manager(|m| m.post.clone());
    let left = {
        let (words, given) = (words.clone(), clip::given(&files));
        move || {
            if words.is_moved() {
                if let Some(post) = post.clone() {
                    clip::left_to_us(post, given.clone())
                }
            }
        }
    };
    let left = Rc::new(left);
    let (hears, heard) = (left.clone(), words.clone());
    let object = exchange::give(exchange::list_of(&files), None, move |said| match said {
        Told::Performed(effect) => heard.performed.set(effect),
        Told::Read(effect) => {
            heard.read.set(Some(effect));
            hears()
        }
        Told::Pasted(_) => {}
    });
    let began = manager(|m| {
        let i = m.at(hwnd)?;
        if let Some((image, grip)) = m.windows[i].files.in_hand(&m.skin) {
            let size = (image.width, image.height);
            exchange::picture(&object, size, &image.pixels, grip)
        }
        m.moving.as_mut()?.drags.own = Some(Own {
            files,
            cargo,
            landed: None,
        });
        Some(m.post.hub)
    });
    let Some(hub) = began.flatten() else {
        return true;
    };
    // The button is Windows' from here on.
    frame::let_go(hwnd);
    let hub = HWND(hub as _);
    unsafe { SetTimer(Some(hub), 1, TICK, None) };
    let returned = drag(hwnd, &object, begun.right);
    unsafe {
        let _ = KillTimer(Some(hub), 1);
    }
    manager(|m| {
        let own = m.moving.as_mut().and_then(|m| m.drags.own.take());
        if let Some(own) = own {
            if let Some(landed) = own.landed.clone() {
                m.land(&own, &landed)
            } else {
                words.returned.set(Some(returned));
                if !exchange::is_being_read(&object) {
                    left()
                }
            }
        }
    });
    true
}
/// What another program has said of files that were dragged to it.
#[derive(Default)]
struct Heard {
    /// None while the drag lasts.
    returned: Cell<Option<u32>>,
    performed: Cell<u32>,
    /// None where it did not go on reading, or still does.
    read: Cell<Option<u32>>,
    /// It was settled, one way or the other.
    ended: Cell<bool>,
}
impl Heard {
    /// It has said to the end that it has moved them. True once.
    fn is_moved(&self) -> bool {
        let Some(returned) = self.returned.get() else {
            return false;
        };
        let all = [
            returned,
            self.performed.get(),
            self.read.get().unwrap_or(MOVE),
        ];
        !self.ended.replace(true) && all == [MOVE; 3]
    }
}
fn drag(hwnd: HWND, object: &windows::Win32::System::Com::IDataObject, right: bool) -> u32 {
    #[cfg(test)]
    {
        let hand = |m: &mut Manager| m.moving.as_mut()?.drags.hand.take();
        let _ = right;
        let mut hand = manager(hand).flatten().expect("a test drags by itself");
        hand(hwnd, object)
    }
    #[cfg(not(test))]
    {
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        // It may be up again by now, and then nobody would ever let go.
        let button = if right { VK_RBUTTON } else { VK_LBUTTON };
        // For somebody who has them the other way round.
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        let button = match (swapped, button) {
            (true, VK_LBUTTON) => VK_RBUTTON,
            (true, _) => VK_LBUTTON,
            _ => button,
        };
        if unsafe { GetAsyncKeyState(i32::from(button.0)) } >= 0 {
            return NONE;
        }
        exchange::drag(hwnd, object, COPY | MOVE | LINK)
    }
}
