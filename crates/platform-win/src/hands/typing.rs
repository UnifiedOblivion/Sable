//! Typing with real keys, for the boxes that take nothing else: the message
//! box of a chat app is a small document whose app only listens to keys.
//!
//! Keys go wherever the keyboard is, and the keyboard is the person's. So
//! the order of events is fixed, and this is all of it:
//!
//! 1. Before anything moves, the text is made harmless: a line break or a
//!    tab in it would send the message or leave the box.
//! 2. Wait until nobody has touched anything for 700 ms, no key or button is
//!    down and no menu is open. After five seconds of that, give up.
//! 3. Set the watch: two low-level hooks on a thread that lives only now.
//!    From here on the first key, click or movement that is not Sable's own
//!    ends the work, wherever it stands. A touch between 2 and 3 is found by
//!    asking 2 once more.
//! 4. Take the pass. The person is told, and the line closes round the
//!    window. No line, no hands: letters go in only against a pass, and the
//!    first touch voids it inside the hook.
//! 5. Leave the person time to say no: nothing is typed sooner than 1.2 s
//!    after they were told. The keyboard is still theirs.
//! 6. Remember the window in front, and bring the right one there. Windows
//!    may refuse. Then nothing is typed.
//! 7. Put the keyboard into the box and see that it is there. Old words are
//!    chosen, so that the first letter replaces them. That needs a yes, and
//!    the caller has it.
//! 8. For every block of at most 16: is the keyboard in the box, is every key
//!    let go, and last and in one look, is the pass good, did nobody say
//!    stop, is the right window in front? One no ends it. Then the block goes
//!    in as one piece, every key down and up again, so that nothing of the
//!    person's comes between its letters and no key can stay down.
//! 9. The watch has to have heard Sable's own keys within a tenth of a
//!    second. Windows takes a slow hook away without a word, and without the
//!    watch nothing more is typed.
//! 10. Read the box.
//! 11. Give the keyboard back to the window that had it. Not when another
//!     window has it by now: that is where the person went.
//! 12. End the pass, and take the watch away. This comes last on every path.
//!
//! From 6 on a key of the person's goes nowhere. It meant "stop", and an
//! Enter would send half a message. Before that it goes to the window they
//! are in. Movement and clicks go where they point. Enter is never pressed:
//! there is no code for it here.
//!
//! One shortcut is, for an app whose search box is closed and has no button
//! that could be found: Ctrl+F. It goes the same way as the letters, without
//! 7, 10 and 11: there is no box yet, and the person asked for the window it
//! opens in.
use super::{Ended, Pass, Why};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Mutex,
    },
    thread::JoinHandle,
    time::Duration,
};
use windows::Win32::{
    Foundation::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

/// How long nobody may have touched anything.
const QUIET: Duration = Duration::from_millis(700);
/// How long that is waited for.
const PATIENCE: Duration = Duration::from_secs(5);
const LOOK: Duration = Duration::from_millis(50);
/// From the words on the Notch to the first key.
pub const WORDS: Duration = Duration::from_millis(1200);
/// How long Sable's own keys may take to come by the watch.
const ECHO: Duration = Duration::from_millis(100);
/// Letters that go in as one piece, in units of UTF-16.
const BLOCK: usize = 16;
/// Room for the app between two of them, and for the person to be heard.
const GAP: Duration = Duration::from_millis(12);
/// How long the box may take to show the text.
const READ: Duration = Duration::from_millis(600);
const MOST: usize = 4000;
/// Sable's own keys carry this.
const MARK: usize = 0x5AB1_E0C5;

/// What typing needs of the world. Tests put a person into it.
pub trait World {
    /// How long nobody has touched anything.
    fn still(&self) -> Duration;
    /// A key or a button is down, or a menu is open.
    fn engaged(&self) -> bool;
    fn watch(&mut self) -> bool;
    fn unwatch(&mut self);
    /// The person touched something since the watch was set.
    fn touched(&self) -> bool;
    /// The watch heard all that was sent.
    fn hears(&self) -> bool;
    /// Shows the line and takes the pass.
    fn take(&mut self, window: isize) -> Result<(), Why>;
    /// The pass is good, and how long ago the person was told.
    fn told(&self) -> Option<Duration>;
    fn end(&mut self, how: Ended);
    /// From now on the person's keys go nowhere.
    fn keep_keys(&mut self);
    fn front(&self) -> isize;
    fn bring(&mut self, window: isize) -> bool;
    /// Gives the keyboard to the window it was taken from.
    fn give_back(&mut self, window: isize);
    /// Puts the keyboard into the box.
    fn enter(&mut self) -> bool;
    /// The keyboard is in the box.
    fn inside(&self) -> bool;
    /// Chooses the words that are there.
    fn choose_all(&mut self) -> bool;
    fn send(&mut self, block: &[u16]) -> bool;
    /// Whether the keyboard is where a shortcut is one: in no command line
    /// and in no password.
    fn takes_shortcuts(&self) -> Result<(), Why>;
    /// Presses Ctrl+F.
    fn press_find(&mut self) -> bool;
    fn text(&self) -> Option<String>;
    fn stopped(&self) -> bool;
    fn wait(&self, time: Duration);
    /// The last look before letters go in, as short as it can be: nobody said
    /// stop, the right window is in front, the pass is good and the person
    /// has touched nothing. What comes after it meets one block at most.
    fn clear(&self, window: isize) -> bool {
        !self.stopped()
            && self.front() == window
            && self.told().is_some_and(|ago| ago >= WORDS)
            && !self.touched()
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    /// The box shows it.
    Seen,
    /// All of it was typed, and the box shows something else.
    Unseen,
    /// After so many letters.
    Stopped(usize),
    Not(Why),
}

/// One line without anything that acts: every break and tab is a space, and
/// so is what takes no room, which chat apps keep in an empty box.
pub fn harmless(text: &str) -> String {
    let empty = ['\u{200B}', '\u{2060}', '\u{FEFF}'];
    text.split(|c: char| c.is_control() || c.is_whitespace() || empty.contains(&c))
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
/// Never cuts a letter in two.
fn blocks(text: &str) -> Vec<(Vec<u16>, usize)> {
    let mut out: Vec<(Vec<u16>, usize)> = Vec::new();
    let mut pair = [0u16; 2];
    for c in text.chars() {
        let units = c.encode_utf16(&mut pair);
        match out.last_mut() {
            Some((block, letters)) if block.len() + units.len() <= BLOCK => {
                block.extend_from_slice(units);
                *letters += 1;
            }
            _ => out.push((units.to_vec(), 1)),
        }
    }
    out
}

pub fn write(world: &mut impl World, window: isize, text: &str, replace: bool) -> End {
    let text = harmless(text);
    if text.is_empty() || text.chars().count() > MOST {
        return End::Not(Why::Length);
    }
    guarded(world, window, |world| shown(world, window, &text, replace))
}
/// Presses Ctrl+F in a window, and leaves it in front. `Seen` says that the
/// keys went in, and nothing of what came of them.
pub fn find(world: &mut impl World, window: isize) -> End {
    guarded(world, window, |world| pressed(world, window))
}
/// What comes before the first key and after the last, whatever they are.
fn guarded<W: World>(world: &mut W, window: isize, keys: impl FnOnce(&mut W) -> End) -> End {
    let mut waited = Duration::ZERO;
    while world.still() < QUIET || world.engaged() {
        if world.stopped() {
            return End::Stopped(0);
        }
        if waited >= PATIENCE {
            return End::Not(Why::Busy);
        }
        world.wait(LOOK);
        waited += LOOK;
    }
    let end = if !world.watch() {
        End::Not(Why::Unwatched)
    } else if world.still() < QUIET {
        End::Stopped(0)
    } else {
        match world.take(window) {
            Err(why) => End::Not(why),
            Ok(()) => keys(world),
        }
    };
    world.end(match end {
        End::Stopped(_) => Ended::Stopped,
        _ => Ended::Done,
    });
    world.unwatch();
    end
}
fn over(world: &impl World) -> bool {
    world.touched() || world.stopped() || world.told().is_none()
}
/// The person has the time to say no. False where they did.
fn unopposed(world: &impl World) -> bool {
    while world.told().is_some_and(|ago| ago < WORDS) {
        if over(world) {
            return false;
        }
        world.wait(LOOK);
    }
    true
}
fn pressed(world: &mut impl World, window: isize) -> End {
    if !unopposed(world) {
        return End::Stopped(0);
    }
    world.keep_keys();
    if over(world) {
        return End::Stopped(0);
    }
    if world.front() != window && !world.bring(window) {
        return End::Not(Why::Behind);
    }
    if over(world) {
        return End::Stopped(0);
    }
    if let Err(why) = world.takes_shortcuts() {
        return End::Not(why);
    }
    if world.engaged() || !world.clear(window) {
        return End::Stopped(0);
    }
    if !world.press_find() {
        return End::Not(Why::Refuses);
    }
    world.wait(GAP);
    if !world.hears() || over(world) {
        return End::Stopped(0);
    }
    End::Seen
}
fn shown(world: &mut impl World, window: isize, text: &str, replace: bool) -> End {
    if !unopposed(world) {
        return End::Stopped(0);
    }
    let before = world.front();
    world.keep_keys();
    let end = typed(world, window, text, replace);
    if before != window && before != 0 && world.front() == window {
        world.give_back(before);
    }
    end
}
fn typed(world: &mut impl World, window: isize, text: &str, replace: bool) -> End {
    if over(world) {
        return End::Stopped(0);
    }
    if world.front() != window && !world.bring(window) {
        return End::Not(Why::Behind);
    }
    if over(world) {
        return End::Stopped(0);
    }
    if !world.enter() {
        return End::Not(Why::Outside);
    }
    if over(world) {
        return End::Stopped(0);
    }
    if replace && !world.choose_all() {
        return End::Not(Why::NoWay);
    }
    let mut typed = 0;
    for (block, letters) in blocks(text) {
        // The slow questions first.
        if !world.inside() || world.engaged() || !world.clear(window) {
            return End::Stopped(typed);
        }
        if !world.send(&block) {
            return match typed {
                0 => End::Not(Why::Refuses),
                _ => End::Stopped(typed),
            };
        }
        typed += letters;
        world.wait(GAP);
        if !world.hears() {
            return End::Stopped(typed);
        }
    }
    let mut waited = Duration::ZERO;
    while world.text().is_none_or(|now| harmless(&now) != text) {
        if waited >= READ || over(world) {
            return End::Unseen;
        }
        world.wait(GAP);
        waited += GAP;
    }
    End::Seen
}

static TOUCHED: AtomicBool = AtomicBool::new(false);
static KEEP: AtomicBool = AtomicBool::new(false);
static HEARD: AtomicU32 = AtomicU32::new(0);
/// The pass a touch voids. Held for a moment as it is set and never while
/// anything waits, so the hook only tries for it.
static PASS: Mutex<Option<Pass>> = Mutex::new(None);
static WATCHES: AtomicU32 = AtomicU32::new(0);
/// How many hooks of this kind are set now. None at rest.
pub fn watches() -> u32 {
    WATCHES.load(Ordering::SeqCst)
}
/// One event of the keyboard or the pointer. Whether it goes no further.
fn heard(mark: usize, key_down: bool) -> bool {
    if mark == MARK {
        HEARD.fetch_add(1, Ordering::SeqCst);
        return false;
    }
    // Before the pass is looked for: whoever sets one looks here after it.
    if !TOUCHED.swap(true, Ordering::SeqCst) {
        if let Ok(pass) = PASS.try_lock() {
            if let Some(pass) = pass.as_ref() {
                pass.end(Ended::Touched);
            }
        }
    }
    key_down && KEEP.load(Ordering::SeqCst)
}
unsafe extern "system" fn key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let info = &*(l.0 as *const KBDLLHOOKSTRUCT);
        let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if heard(info.dwExtraInfo, down) {
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, w, l)
}
unsafe extern "system" fn pointer(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let info = &*(l.0 as *const MSLLHOOKSTRUCT);
        heard(info.dwExtraInfo, false);
    }
    CallNextHookEx(None, code, w, l)
}
/// The two hooks and the thread they run on. Gone when dropped.
pub struct Watch {
    thread: u32,
    join: Option<JoinHandle<()>>,
}
impl Watch {
    pub fn set() -> Option<Self> {
        TOUCHED.store(false, Ordering::SeqCst);
        KEEP.store(false, Ordering::SeqCst);
        HEARD.store(0, Ordering::SeqCst);
        let (tx, rx) = std::sync::mpsc::channel();
        let join = std::thread::Builder::new()
            .name("sable-hands-watch".into())
            .spawn(move || unsafe {
                let mut message = MSG::default();
                // Makes the queue the end of this thread is posted to.
                let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
                let module = GetModuleHandleW(None).ok().map(Into::into);
                let keys = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key), module, 0);
                let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(pointer), module, 0);
                let both = keys.is_ok() && mouse.is_ok();
                WATCHES.fetch_add(1, Ordering::SeqCst);
                let _ = tx.send(both.then(|| GetCurrentThreadId()));
                while both && GetMessageW(&mut message, None, 0, 0).as_bool() {
                    DispatchMessageW(&message);
                }
                for hook in [keys, mouse].into_iter().flatten() {
                    let _ = UnhookWindowsHookEx(hook);
                }
                WATCHES.fetch_sub(1, Ordering::SeqCst);
            })
            .ok()?;
        match rx.recv() {
            Ok(Some(thread)) => Some(Self {
                thread,
                join: Some(join),
            }),
            _ => {
                let _ = join.join();
                None
            }
        }
    }
    pub fn touched(&self) -> bool {
        TOUCHED.load(Ordering::SeqCst)
    }
    /// The first touch from here on voids this pass, and one that was sooner
    /// does so now.
    pub fn guard(&self, pass: &Pass) {
        *PASS.lock().unwrap_or_else(|e| e.into_inner()) = Some(pass.clone());
        if self.touched() {
            pass.end(Ended::Touched);
        }
    }
    pub fn keep_keys(&self) {
        KEEP.store(true, Ordering::SeqCst);
    }
    /// Whether this many of Sable's own events came by in time.
    pub fn heard(&self, events: u32) -> bool {
        let start = std::time::Instant::now();
        loop {
            if HEARD.load(Ordering::SeqCst) >= events {
                return true;
            }
            if start.elapsed() >= ECHO {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        *PASS.lock().unwrap_or_else(|e| e.into_inner()) = None;
        unsafe {
            let _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// The window that has the keyboard.
pub fn front() -> isize {
    unsafe { GetAncestor(GetForegroundWindow(), GA_ROOT) }.0 as isize
}
/// Sends one block as it stands, on any keyboard layout.
pub fn send(pass: &Pass, block: &[u16]) -> bool {
    let keys = block.iter().flat_map(|unit| {
        [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP].map(|f| KEYBDINPUT {
            wScan: *unit,
            dwFlags: f,
            ..Default::default()
        })
    });
    put_in(pass, keys.collect())
}
/// How many events Ctrl+F is.
pub const FIND: u32 = 4;
/// Presses Ctrl+F, all of it as one piece, so that Ctrl cannot stay down.
pub fn send_find(pass: &Pass) -> bool {
    let down = KEYBD_EVENT_FLAGS(0);
    let keys: [_; FIND as usize] = [
        (VK_CONTROL, down),
        (VK_F, down),
        (VK_F, KEYEVENTF_KEYUP),
        (VK_CONTROL, KEYEVENTF_KEYUP),
    ];
    let keys = keys.map(|(key, flags)| KEYBDINPUT {
        wVk: key,
        dwFlags: flags,
        ..Default::default()
    });
    put_in(pass, keys.into())
}
/// The one place that presses keys in an app. Only against a pass, and only
/// while the window it is for has the keyboard. Windows takes nothing for the
/// window of an administrator, and nothing on another desktop.
fn put_in(pass: &Pass, keys: Vec<KEYBDINPUT>) -> bool {
    if !super::may() || !pass.fits(front()) {
        return false;
    }
    let events: Vec<INPUT> = keys
        .into_iter()
        .map(|key| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    dwExtraInfo: MARK,
                    ..key
                },
            },
        })
        .collect();
    unsafe { SendInput(&events, size_of::<INPUT>() as i32) as usize == events.len() }
}
/// An input that moves and presses nothing. Windows lets the program that
/// the last input came from give the keyboard to a window. Only for giving
/// back what was taken, and with a pass like any other input.
pub fn nothing(pass: &Pass) {
    if super::may() && pass.valid() {
        let event = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dwExtraInfo: MARK,
                    ..Default::default()
                },
            },
        };
        unsafe { SendInput(&[event], size_of::<INPUT>() as i32) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// The chat box is in window 1 and the person works in window 2.
    const CHAT: isize = 1;
    const WORK: isize = 2;
    /// A person who touches something at one moment, and the app's side.
    struct Play {
        /// Counts every question and every step.
        moment: Cell<u32>,
        /// When the person touches a key.
        touch: u32,
        /// When another window takes the front by itself.
        thief: u32,
        /// When the stop is pressed.
        stop: u32,
        /// When a question to the person ends the pass from outside.
        question: u32,
        /// The clock, which only runs while something waits.
        clock: Cell<Duration>,
        said: Duration,
        right: Option<Pass>,
        ended: std::sync::Arc<Mutex<Vec<Ended>>>,
        shows: bool,
        front: Cell<isize>,
        watching: bool,
        inside: bool,
        typed: RefCell<Vec<u16>>,
        /// Everything that was done, in order.
        did: RefCell<Vec<String>>,
        brings: bool,
        sends: bool,
        deaf: bool,
        old: &'static str,
        chosen: bool,
        command_line: bool,
    }
    impl Play {
        fn new() -> Self {
            Self {
                moment: Cell::new(0),
                touch: u32::MAX,
                thief: u32::MAX,
                stop: u32::MAX,
                question: u32::MAX,
                clock: Cell::default(),
                said: Duration::ZERO,
                right: None,
                ended: Default::default(),
                shows: true,
                front: Cell::new(WORK),
                watching: false,
                inside: false,
                typed: RefCell::default(),
                did: RefCell::default(),
                brings: true,
                sends: true,
                deaf: false,
                old: "",
                chosen: false,
                command_line: false,
            }
        }
        fn pass(&self) -> u32 {
            let now = self.moment.get() + 1;
            self.moment.set(now);
            if now == self.thief {
                self.front.set(9);
            }
            // The hook does this in the middle of anything.
            if let Some(right) = &self.right {
                if self.is_touched() && self.watching {
                    right.end(Ended::Touched);
                }
                if now >= self.question {
                    right.end(Ended::Asked);
                }
            }
            now
        }
        fn log(&self, what: impl Into<String>) {
            self.did.borrow_mut().push(what.into())
        }
        fn is_touched(&self) -> bool {
            self.moment.get() >= self.touch
        }
    }
    impl World for Play {
        fn still(&self) -> Duration {
            let now = self.pass();
            // Before the watch only the clock knows.
            if self.is_touched() && now < self.touch + 3 {
                Duration::ZERO
            } else {
                QUIET
            }
        }
        fn engaged(&self) -> bool {
            self.pass();
            false
        }
        fn watch(&mut self) -> bool {
            self.pass();
            self.watching = true;
            self.log("watch");
            true
        }
        fn unwatch(&mut self) {
            self.watching = false;
            self.log("unwatch");
        }
        fn touched(&self) -> bool {
            self.pass();
            assert!(self.watching);
            self.is_touched()
        }
        fn hears(&self) -> bool {
            !self.deaf
        }
        fn take(&mut self, window: isize) -> Result<(), Why> {
            assert!(self.watching, "took the keyboard without the watch");
            self.pass();
            if !self.shows {
                return Err(Why::Unshown);
            }
            self.log("take");
            // The line needs a while, and the words came before it.
            self.said = self.clock.get();
            self.clock.set(self.said + Duration::from_millis(640));
            let ended = self.ended.clone();
            self.right = Some(Pass::shown(
                HWND(window as _),
                std::time::Instant::now(),
                move |how| ended.lock().unwrap().push(how),
            ));
            Ok(())
        }
        fn told(&self) -> Option<Duration> {
            self.pass();
            let right = self.right.as_ref().filter(|r| r.valid())?;
            assert!(right.fits(CHAT));
            Some(self.clock.get() - self.said)
        }
        fn end(&mut self, how: Ended) {
            if let Some(right) = self.right.take() {
                right.end(how);
                self.log("end");
            }
        }
        fn keep_keys(&mut self) {
            self.log("keep");
        }
        fn front(&self) -> isize {
            self.pass();
            self.front.get()
        }
        fn bring(&mut self, window: isize) -> bool {
            self.pass();
            self.log(format!("bring {window}"));
            if self.brings {
                self.front.set(window);
            }
            self.brings
        }
        fn give_back(&mut self, window: isize) {
            assert!(self.watching, "gave back without the watch");
            self.bring(window);
        }
        fn enter(&mut self) -> bool {
            self.pass();
            self.inside = true;
            true
        }
        fn inside(&self) -> bool {
            self.pass();
            self.inside
        }
        fn choose_all(&mut self) -> bool {
            self.pass();
            self.chosen = true;
            true
        }
        fn send(&mut self, block: &[u16]) -> bool {
            // The laws of this file, whatever led here.
            assert!(self.watching, "typed without the watch");
            assert_eq!(self.front.get(), CHAT, "typed into another window");
            assert!(self.inside, "typed outside the box");
            assert!(!self.is_touched(), "typed after the person's hand");
            assert!(self.moment.get() < self.stop, "typed after the stop");
            let right = self.right.as_ref().expect("typed without the line");
            assert!(right.valid(), "typed against a void pass");
            assert!(self.clock.get() - self.said >= WORDS, "typed too soon");
            assert!(block.len() <= BLOCK);
            assert!(!block.iter().any(|u| *u < 32), "a key that acts");
            self.pass();
            if self.sends {
                self.typed.borrow_mut().extend_from_slice(block);
                self.log("send");
            }
            self.sends
        }
        fn takes_shortcuts(&self) -> Result<(), Why> {
            self.pass();
            match self.command_line {
                true => Err(Why::Terminal),
                false => Ok(()),
            }
        }
        fn press_find(&mut self) -> bool {
            // The same laws, but for the box: there is none yet.
            self.inside = true;
            let sent = self.send(&[]);
            self.inside = false;
            if sent {
                self.log("find")
            }
            sent
        }
        fn text(&self) -> Option<String> {
            self.pass();
            let typed = String::from_utf16(&self.typed.borrow()).unwrap();
            Some(if self.chosen {
                typed
            } else {
                format!("{}{typed}", self.old)
            })
        }
        fn stopped(&self) -> bool {
            self.pass() >= self.stop
        }
        fn wait(&self, time: Duration) {
            self.pass();
            self.clock.set(self.clock.get() + time);
        }
        /// One moment: nothing in it can be told apart from here.
        fn clear(&self, window: isize) -> bool {
            let told = self.told();
            self.moment.get() < self.stop
                && !self.is_touched()
                && self.front.get() == window
                && told.is_some_and(|ago| ago >= WORDS)
        }
    }
    const TEXT: &str = "I will be ten minutes late, sorry 🙂 see you there";

    #[test]
    fn it_types_in_blocks_reads_back_and_returns_the_keyboard() {
        let mut play = Play::new();
        assert_eq!(write(&mut play, CHAT, TEXT, false), End::Seen);
        assert_eq!(String::from_utf16(&play.typed.borrow()).unwrap(), TEXT);
        let did = play.did.borrow();
        // The person is told, has their time, and only then the window comes.
        assert_eq!(did[..4], ["watch", "take", "keep", "bring 1"]);
        assert_eq!(did[did.len() - 3..], ["bring 2", "end", "unwatch"]);
        assert_eq!(*play.ended.lock().unwrap(), [Ended::Done]);
        assert_eq!(
            did.iter().filter(|d| *d == "send").count(),
            TEXT.encode_utf16().count().div_ceil(BLOCK)
        );
    }
    /// The heart of it: a touch, a stop, a stolen front or a question at any
    /// moment at all. `Play::send` holds the laws.
    #[test]
    fn a_hand_at_any_moment_ends_it() {
        let mut calm = Play::new();
        write(&mut calm, CHAT, TEXT, false);
        let moments = calm.moment.get();
        assert!(moments > 30);
        for at in 1..=moments {
            for which in 0..4 {
                let mut play = Play::new();
                *[
                    &mut play.touch,
                    &mut play.stop,
                    &mut play.thief,
                    &mut play.question,
                ][which] = at;
                let end = write(&mut play, CHAT, TEXT, false);
                let typed = play.typed.borrow().len();
                if typed < TEXT.encode_utf16().count() {
                    assert!(
                        !matches!(end, End::Seen | End::Unseen),
                        "{which} at {at}: {end:?}"
                    );
                }
                let did = play.did.borrow();
                assert!(!play.watching);
                if let Some(last) = did.last() {
                    assert_eq!(last, "unwatch", "{which} at {at}");
                }
                // The person has the keyboard again, wherever they went.
                assert_ne!(play.front.get(), CHAT, "{which} at {at}");
                if which == 2 && did.iter().any(|d| d == "bring 1") && play.front.get() == 9 {
                    assert_ne!(
                        did[did.len() - 3],
                        "bring 2",
                        "took it from where they went"
                    );
                }
                // The line hears of its end once, and of the real reason.
                let ended = play.ended.lock().unwrap();
                assert!(ended.len() <= 1, "{ended:?}");
                assert_eq!(ended.len(), did.iter().filter(|d| *d == "take").count());
                match (which, ended.first()) {
                    (0, Some(how)) => assert!(matches!(how, Ended::Touched | Ended::Done)),
                    (3, Some(how)) => assert!(matches!(how, Ended::Asked | Ended::Done)),
                    _ => {}
                }
            }
        }
    }
    /// The attack on the one shortcut: it goes the way of the letters, and a
    /// hand at any moment before it keeps it back.
    #[test]
    fn a_shortcut_goes_the_way_of_the_letters() {
        let find_in = |play: &mut Play| find(play, CHAT);
        let mut calm = Play::new();
        assert_eq!(find_in(&mut calm), End::Seen);
        let all = [
            "watch", "take", "keep", "bring 1", "send", "find", "end", "unwatch",
        ];
        assert_eq!(*calm.did.borrow(), all);
        // The person asked for that window, so it stays in front.
        assert_eq!(calm.front.get(), CHAT);
        assert_eq!(*calm.ended.lock().unwrap(), [Ended::Done]);
        let moments = calm.moment.get();
        assert!(moments > 20);
        for at in 1..=moments {
            for which in 0..4 {
                let mut play = Play::new();
                *[
                    &mut play.touch,
                    &mut play.stop,
                    &mut play.thief,
                    &mut play.question,
                ][which] = at;
                let end = find_in(&mut play);
                let did = play.did.borrow();
                let sent = did.iter().any(|d| d == "find");
                assert!(sent || end != End::Seen, "{which} at {at}: {end:?}");
                assert!(!play.watching);
                assert_eq!(did.last().is_none_or(|d| d == "unwatch"), true);
                assert!(play.ended.lock().unwrap().len() <= 1);
            }
        }
        // In a command line the same keys are an order to it.
        let mut play = Play::new();
        play.command_line = true;
        assert_eq!(find_in(&mut play), End::Not(Why::Terminal));
        // No line, no hands.
        let mut dark = Play::new();
        dark.shows = false;
        assert_eq!(find_in(&mut dark), End::Not(Why::Unshown));
        for play in [play, dark] {
            assert!(!play.did.borrow().iter().any(|d| d == "send"));
        }
    }
    #[test]
    fn nothing_is_typed_where_windows_or_the_watch_says_no() {
        let mut play = Play::new();
        play.brings = false;
        assert_eq!(write(&mut play, CHAT, TEXT, false), End::Not(Why::Behind));
        assert!(play.typed.borrow().is_empty());

        let mut play = Play::new();
        play.sends = false;
        assert_eq!(write(&mut play, CHAT, TEXT, false), End::Not(Why::Refuses));
        assert_eq!(play.did.borrow().last().unwrap(), "unwatch");

        // No line, no hands: not even the window is brought forward.
        let mut play = Play::new();
        play.shows = false;
        assert_eq!(write(&mut play, CHAT, TEXT, false), End::Not(Why::Unshown));
        assert_eq!(*play.did.borrow(), ["watch", "unwatch"]);

        let mut play = Play::new();
        play.deaf = true;
        assert_eq!(write(&mut play, CHAT, TEXT, false), End::Stopped(16));
        assert_eq!(play.typed.borrow().len(), BLOCK);
    }
    #[test]
    fn a_line_break_never_becomes_a_key() {
        assert_eq!(harmless("\u{FEFF}\n"), "");
        for text in [
            "one\ntwo",
            "one\r\ntwo",
            "one\ttwo\n",
            "one\u{2028}two",
            "one\u{85}\u{0}two\u{1b}",
        ] {
            assert_eq!(harmless(text), "one two");
            let mut play = Play::new();
            assert_eq!(write(&mut play, CHAT, text, false), End::Seen);
        }
        assert_eq!(
            write(&mut Play::new(), CHAT, "\n", false),
            End::Not(Why::Length)
        );
        let long = "a".repeat(MOST + 1);
        assert_eq!(
            write(&mut Play::new(), CHAT, &long, false),
            End::Not(Why::Length)
        );
    }
    #[test]
    fn other_words_in_the_box_are_told() {
        let mut play = Play::new();
        play.old = "draft ";
        assert_eq!(write(&mut play, CHAT, TEXT, false), End::Unseen);
        let mut play = Play::new();
        play.old = "draft ";
        assert_eq!(write(&mut play, CHAT, TEXT, true), End::Seen);
    }
    #[test]
    fn a_letter_is_never_cut() {
        let text = "a".repeat(15) + "🙂b";
        let blocks = blocks(&text);
        assert_eq!(
            blocks.iter().map(|b| b.0.len()).collect::<Vec<_>>(),
            [15, 3]
        );
        for (block, _) in blocks {
            String::from_utf16(&block).unwrap();
        }
    }
    #[test]
    fn the_watch_tells_its_own_keys_and_holds_back_the_persons() {
        // No hook is set: Windows' calls are made by hand.
        let own = KBDLLHOOKSTRUCT {
            dwExtraInfo: MARK,
            flags: LLKHF_INJECTED,
            ..Default::default()
        };
        let theirs = KBDLLHOOKSTRUCT::default();
        let press = |k: &KBDLLHOOKSTRUCT, m: u32| unsafe {
            key(
                HC_ACTION as i32,
                WPARAM(m as usize),
                LPARAM(&raw const *k as isize),
            )
            .0
        };
        let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        TOUCHED.store(false, Ordering::SeqCst);
        HEARD.store(0, Ordering::SeqCst);
        KEEP.store(false, Ordering::SeqCst);
        let ended = std::sync::Arc::new(Mutex::new(Vec::new()));
        let told = ended.clone();
        let pass = Pass::shown(HWND::default(), std::time::Instant::now(), move |how| {
            told.lock().unwrap().push(how)
        });
        *PASS.lock().unwrap() = Some(pass.clone());
        assert_eq!(press(&own, WM_KEYDOWN), 0);
        assert!(!TOUCHED.load(Ordering::SeqCst) && HEARD.load(Ordering::SeqCst) == 1);
        assert!(pass.valid());
        // Still in their own window: it ends the work and is typed there.
        assert_eq!(press(&theirs, WM_KEYDOWN), 0);
        assert!(TOUCHED.load(Ordering::SeqCst) && !pass.valid());
        assert_eq!(*ended.lock().unwrap(), [Ended::Touched]);
        *PASS.lock().unwrap() = None;
        // Sent by another program and not by Sable: the person's as well.
        let sent = KBDLLHOOKSTRUCT {
            flags: LLKHF_INJECTED,
            ..Default::default()
        };
        TOUCHED.store(false, Ordering::SeqCst);
        KEEP.store(true, Ordering::SeqCst);
        assert_eq!(press(&sent, WM_KEYDOWN), 1);
        assert!(TOUCHED.load(Ordering::SeqCst));
        assert_eq!(press(&theirs, WM_KEYUP), 0);
        TOUCHED.store(false, Ordering::SeqCst);
        let moved = MSLLHOOKSTRUCT::default();
        let l = LPARAM(&raw const moved as isize);
        assert_eq!(
            unsafe { pointer(HC_ACTION as i32, WPARAM(WM_MOUSEMOVE as usize), l) }.0,
            0
        );
        assert!(TOUCHED.load(Ordering::SeqCst));
    }
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    #[test]
    fn nothing_is_sent_unarmed_or_against_a_void_pass() {
        assert!(!crate::hardware::armed());
        let pass = Pass::shown(HWND(front() as _), std::time::Instant::now(), |_| {});
        assert!(!send(&pass, &[b'x' as u16]));
        assert!(!send_find(&pass));
        crate::stage::run(
            "hands::typing::tests::nothing_is_sent_unarmed_or_against_a_void_pass",
            || {
                // Allowed here, and Windows itself takes no keys for a
                // desktop nobody sees.
                let pass = Pass::shown(HWND(front() as _), std::time::Instant::now(), |_| {});
                assert!(pass.fits(front()) && !send(&pass, &[b'x' as u16]));
                assert_eq!(unsafe { GetLastError() }, ERROR_ACCESS_DENIED);
                pass.end(Ended::Stopped);
                unsafe { SetLastError(WIN32_ERROR(0)) };
                assert!(!send(&pass, &[b'x' as u16]));
                assert!(!send_find(&pass));
                // Windows was not even asked.
                assert_ne!(unsafe { GetLastError() }, ERROR_ACCESS_DENIED);
            },
        );
    }
    #[test]
    fn the_watch_is_two_hooks_for_as_long_as_it_is_held() {
        // Its hooks would hear the user's own keys, so it is set where there
        // are none.
        crate::stage::run(
            "hands::typing::tests::the_watch_is_two_hooks_for_as_long_as_it_is_held",
            || {
                assert_eq!(watches(), 0);
                let watch = Watch::set().unwrap();
                assert_eq!(watches(), 1);
                assert!(!watch.touched());
                // Nothing came by, and it is noticed in time.
                let start = std::time::Instant::now();
                assert!(!watch.heard(1));
                assert!(start.elapsed() < Duration::from_millis(300));
                drop(watch);
                assert_eq!(watches(), 0);
            },
        );
    }
}
