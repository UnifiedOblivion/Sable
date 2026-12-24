//! Catches the folders that reach File Explorer all the same.
//!
//! Programs start `explorer.exe` by name, and some places are Explorer's
//! whatever Windows' own setting says. While the watch is on, a new Explorer
//! window for an ordinary folder is hidden as it is made, read, and closed
//! once the file manager has opened the same folder.
//!
//! It all happens on one thread that sleeps until Explorer reports that it
//! has made a window. Each window is then followed on a thread of its own,
//! which is the only one that waits for Explorer to answer.
pub use super::veil::{held, let_go_all};
use super::{
    arrival::{command_line, program, Coming},
    leave::Marks,
    rules::{Desk, End, Front, Hands, Look, Place, GUARD},
    source::{is, maker, open_windows, tabs, Explorer, Source},
    veil::Veil,
    *,
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
        mpsc, Arc, Condvar, Mutex, MutexGuard,
    },
};
use windows::Win32::{System::Threading::*, UI::Accessibility::*};

/// The host says that a window has appeared: `wparam` is the window.
const APPEARED: u32 = WM_APP + 1;
/// One more window stays with Explorer: its tabs are to be heard.
const KEPT: u32 = WM_APP + 2;
/// One of those has closed.
const CLOSED: u32 = WM_APP + 3;
/// How often a window on its way is looked at.
const STEP: Duration = Duration::from_millis(30);
/// How many windows are remembered as having been in front.
const FRONTS: usize = 8;
/// How many of them are offered the keyboard of a hidden window. Each may
/// take a moment to answer.
const TRIES: usize = 3;

/// What the watch knows about Explorer's windows.
#[derive(Default)]
struct Windows {
    /// Left with Explorer: open before the watch began, or kept for a reason
    /// of its own.
    kept: HashMap<isize, Kept>,
    /// On their way to the file manager.
    busy: HashSet<isize>,
    front: Option<InFront>,
    /// The windows that were in front, the latest last. None of them was on
    /// its way at that time.
    fronts: Vec<isize>,
    /// Which window was given the keyboard in place of each hidden one.
    given: HashMap<isize, isize>,
}
struct Kept {
    /// The thread that made it. A window's number is used again once it has
    /// closed, and then by another thread.
    thread: u32,
    since: Instant,
}
struct InFront {
    window: isize,
    /// Nothing where it was there before the watch began.
    since: Option<Instant>,
    /// A click on it brought it there.
    clicked: bool,
}
impl Windows {
    /// Whether a window that has come to the front, or into sight, is new
    /// and so to be followed. One the user made stays with Explorer.
    fn takes(&mut self, window: isize, thread: u32, by_hand: bool, now: Instant) -> bool {
        let known = self.kept.get(&window).is_some_and(|k| k.thread == thread);
        if known || self.busy.contains(&window) {
            return false;
        }
        if by_hand {
            self.keep(window, thread, now);
            return false;
        }
        self.busy.insert(window)
    }
    fn keep(&mut self, window: isize, thread: u32, since: Instant) {
        self.busy.remove(&window);
        self.kept.insert(window, Kept { thread, since });
    }
    fn comes_forward(&mut self, window: isize, clicked: bool, now: Instant) {
        self.front = Some(InFront {
            window,
            since: Some(now),
            clicked,
        });
        if window != 0 && !self.busy.contains(&window) && self.fronts.last() != Some(&window) {
            self.fronts.push(window);
            let more = self.fronts.len().saturating_sub(FRONTS);
            self.fronts.drain(..more);
        }
    }
    /// The Explorer window someone was working in when this one was made.
    fn made_from(&self, window: isize) -> Option<isize> {
        let last = self.fronts.iter().rev().find(|w| **w != window)?;
        self.kept.contains_key(last).then_some(*last)
    }
    /// How an open window came to be in front, for a tab made in it. Nothing
    /// where it is not kept, or for the first tab of a new window, which is
    /// that window's and follows it.
    fn front_of(&self, window: isize, made: Instant) -> Option<Front> {
        let kept = self.kept.get(&window)?;
        (kept.since < made).then(|| {
            let front = self.front.as_ref().filter(|f| f.window == window);
            Front {
                lasted: front.map(|f| match f.since {
                    Some(since) => made.saturating_duration_since(since),
                    None => Duration::MAX,
                }),
                clicked: front.is_some_and(|f| f.clicked),
                minimized: false,
            }
        })
    }
}
struct Shared {
    source: Box<dyn Source>,
    windows: Mutex<Windows>,
    /// Another window has come to the front, or the watch ends.
    moved: Condvar,
    /// New windows of the file manager's that were counted for a folder.
    claimed: Mutex<HashSet<isize>>,
    /// Whether there was a file manager that can be followed, when that was
    /// last asked.
    follows: AtomicBool,
    stopped: AtomicBool,
    /// How many threads follow a window now.
    followers: AtomicU32,
    /// The thread that listens.
    thread: u32,
}
impl Shared {
    fn new(source: Box<dyn Source>, thread: u32) -> Arc<Self> {
        Arc::new(Self {
            source,
            windows: Default::default(),
            moved: Default::default(),
            claimed: Default::default(),
            follows: Default::default(),
            stopped: Default::default(),
            followers: Default::default(),
            thread,
        })
    }
    fn windows(&self) -> MutexGuard<'_, Windows> {
        self.windows.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// The watch has ended, or all of Sable.
    fn stopped(&self) -> bool {
        self.stopped.load(SeqCst) || veil::ended()
    }
    fn tell(&self, message: u32) {
        unsafe {
            let _ = PostThreadMessageW(self.thread, message, WPARAM(0), LPARAM(0));
        }
    }
    fn keep(&self, raw: isize) {
        let (thread, _) = maker(handle(raw));
        self.windows().keep(raw, thread, Instant::now());
        self.tell(KEPT)
    }
    /// Work on a thread that the end of the watch waits for.
    fn apart(self: &Arc<Self>, work: impl FnOnce(&Arc<Self>) + Send + 'static) -> bool {
        /// Counted until the thread is done, however it ends.
        struct Follower(Arc<Shared>);
        impl Drop for Follower {
            fn drop(&mut self) {
                self.0.followers.fetch_sub(1, SeqCst);
            }
        }
        self.followers.fetch_add(1, SeqCst);
        let me = Follower(self.clone());
        apart(move || work(&me.0))
    }
}
impl FileManager {
    /// Whether a window is this file manager's.
    pub fn owns_window(&self, raw: isize) -> bool {
        program(maker(handle(raw)).1).is_some_and(|p| self.owns(&p))
    }
}
/// Show every folder window that a copy of Sable left hidden. This asks
/// Explorer nothing.
pub fn recover() {
    let explorer = Explorer(None);
    let [class, _] = explorer.classes();
    for h in open_windows(class) {
        if explorer.trusts(maker(h).1) {
            veil::recover(h)
        }
    }
}
/// Whether a window can be given the keyboard back.
fn takes_keys(raw: isize) -> bool {
    let (h, mut cloaked) = (handle(raw), 0u32);
    unsafe {
        let to = (&raw mut cloaked).cast();
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, to, 4);
        IsWindowVisible(h).as_bool()
            && IsWindowEnabled(h).as_bool()
            && !IsIconic(h).as_bool()
            && cloaked == 0
            && !held(raw)
    }
}

/// An Explorer window, or a tab in one, on its way to the file manager.
struct OnItsWay {
    shared: Arc<Shared>,
    /// Nothing until it has been asked for, which is after the window is
    /// hidden.
    manager: Option<FileManager>,
    window: isize,
    /// The tab that is read. One window may hold several folders, and each
    /// goes by itself.
    tab: Option<isize>,
    /// Only that tab goes, and the window stays.
    only: bool,
    veil: Option<Veil>,
    reader: Option<Box<dyn FnMut() -> Look>>,
    /// Explorer has shown the window, seen or not.
    shown: bool,
    coming: Option<Coming>,
    /// The tab that was told to close, where that was not the whole window.
    closing: Option<isize>,
    /// What was asked for was a folder, and not just Home.
    folder: bool,
}
impl OnItsWay {
    fn tabs(&self) -> Vec<isize> {
        let [_, class] = self.shared.source.classes();
        let all = tabs(handle(self.window), class);
        all.iter().map(|h| h.0 as isize).collect()
    }
    /// A window that is already open stays in sight: only its tab goes.
    fn hide(&mut self) {
        if self.only || self.veil.is_some() {
            return;
        }
        self.veil = Veil::new(handle(self.window));
        // The thread that listens counts from here how long it is hidden.
        self.shared.tell(WM_NULL);
        self.shared.quiet(self.window)
    }
    /// The next folder in the same window, once one of them is through.
    fn next(&mut self) -> bool {
        if self.only || self.closing.take().is_none() {
            return false;
        }
        self.tab = self.tabs().first().copied();
        (self.reader, self.coming) = (None, None);
        self.tab.is_some()
    }
    /// The window is seen again, if it is still there. Where it stays, it has
    /// the keyboard as it would have had, unless someone went on meanwhile.
    fn finish(mut self, end: End) -> End {
        let hidden = !self.in_sight();
        self.veil = None;
        let given = self.shared.windows().given.remove(&self.window);
        let source = &self.shared.source;
        let stays = end != End::Handed && hidden && !self.shared.stopped();
        if stays && given.is_some_and(|w| w == source.front()) {
            source.bring(self.window);
        }
        end
    }
}
impl Desk for OnItsWay {
    fn now(&self) -> Instant {
        Instant::now()
    }
    fn rest(&mut self) -> bool {
        let moved = &self.shared.moved;
        drop(moved.wait_timeout(self.shared.windows(), STEP));
        self.shared.quiet(self.window);
        // One that was given back is left as Explorer made it.
        drop(self.veil.take_if(|veil| !veil.holds()));
        self.shown |= unsafe { IsWindowVisible(handle(self.window)) }.as_bool();
        self.holds()
    }
    fn holds(&self) -> bool {
        !self.shared.stopped()
    }
    fn look(&mut self) -> Look {
        if self.tab.is_none() {
            // From here on it is this one that is read and closed. Where
            // there are more, they have their turn after it.
            self.tab = self.tabs().first().copied();
            if self.tab.is_some() {
                self.reader = None
            }
        }
        let (source, window, tab) = (&self.shared.source, self.window, self.tab);
        self.reader
            .get_or_insert_with(|| source.reader(window, tab))()
    }
    fn tab(&self) -> bool {
        self.only
    }
    fn in_sight(&self) -> bool {
        !self.veil.as_ref().is_some_and(Veil::holds)
    }
    fn typing(&self) -> bool {
        self.shared.source.typing(self.window)
    }
    fn ours(&self) -> bool {
        self.manager.as_ref().is_some_and(|m| m.own)
    }
    fn sent(&mut self, place: &Place) -> bool {
        self.shared.source.sent(place)
    }
    fn start(&mut self, place: &Place, chosen: Option<&Path>) -> bool {
        let Some(manager) = &self.manager else {
            return false;
        };
        let source = &self.shared.source;
        let (before, front) = (source.shown(), source.front());
        let started = source.start(manager, place, chosen);
        self.coming = started.map(|started| Coming::new(place, before, front, started));
        self.folder = *place != Place::Home;
        self.coming.is_some()
    }
    fn arrived(&mut self) -> bool {
        let source = &self.shared.source;
        let (now, front) = (source.shown(), source.front());
        let mut claimed = self
            .shared
            .claimed
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let look = |coming: &mut Coming| coming.look(&now, front, &mut claimed);
        let Some(came) = self.coming.as_mut().and_then(look) else {
            return false;
        };
        // It comes forward in place of the window it stands for, but not in
        // front of anything the user has turned to since.
        let given = self.shared.windows().given.get(&self.window).copied();
        if front == self.window || given == Some(front) {
            source.bring(came.window);
        }
        true
    }
    fn close(&mut self) {
        /// Explorer's own command for Ctrl+W, sent to the tab itself.
        const CLOSE_TAB: usize = 0xa021;
        // Another folder may have come as a tab meanwhile. Closing the window
        // would take it along.
        let alone = self.tabs().iter().all(|tab| Some(*tab) == self.tab);
        self.closing = self.tab.filter(|_| self.only || !alone);
        unsafe {
            let _ = match self.closing {
                Some(tab) => {
                    PostMessageW(Some(handle(tab)), WM_COMMAND, WPARAM(CLOSE_TAB), LPARAM(1))
                }
                None => PostMessageW(Some(handle(self.window)), WM_CLOSE, WPARAM(0), LPARAM(0)),
            };
        }
    }
    fn gone(&mut self) -> bool {
        let window = handle(self.window);
        if !unsafe { IsWindow(Some(window)) }.as_bool() {
            return true;
        }
        match self.closing {
            Some(tab) => !self.tabs().contains(&tab),
            // Explorer may keep a closed window, hidden, for the next time.
            // One that was never shown may still be on its way up.
            None => self.shown && !unsafe { IsWindowVisible(window) }.as_bool(),
        }
    }
}
impl Shared {
    /// Follow a window, or only one tab of it, to its end.
    fn follow(self: &Arc<Self>, window: isize, tab: Option<isize>) -> End {
        if self.stopped() {
            return End::Stopped;
        }
        let mut way = OnItsWay {
            shared: self.clone(),
            manager: None,
            window,
            tab,
            only: tab.is_some(),
            veil: None,
            reader: None,
            shown: false,
            coming: None,
            closing: None,
            folder: false,
        };
        // Explorer shows it any moment now. It is hidden first and shown
        // again when the answer is no, unless that was the last one too. One
        // that Sable has sent to Explorer is never hidden, and until it is
        // read this may be that one.
        let sending = self.source.sending();
        if self.follows.load(SeqCst) && !sending {
            way.hide()
        }
        way.manager = self.manager();
        // The watch may have ended just before the window was hidden.
        if self.stopped() {
            return way.finish(End::Stopped);
        }
        let Some(manager) = way.manager.clone() else {
            return way.finish(End::NotStarted);
        };
        if !sending {
            way.hide()
        }
        let end = loop {
            let end = rules::hand_over(&mut way, &GUARD);
            if way.folder && matches!(end, End::Handed | End::NoWindow) {
                manager.came(end == End::Handed)
            }
            if end != End::Handed || !way.next() {
                break end;
            }
        };
        way.finish(end)
    }
    /// The file manager, where it can be followed.
    fn manager(&self) -> Option<FileManager> {
        let manager = self.source.manager().filter(|m| m.follows);
        self.follows.store(manager.is_some(), SeqCst);
        manager
    }
    /// A hidden window must not have the keyboard. Delete, meant for another
    /// program, would take the file that is selected in this one. Where it
    /// cannot be given to anyone else, the window is not hidden any longer.
    fn quiet(&self, window: isize) {
        let source = &self.source;
        if !held(window) || source.front() != window {
            return;
        }
        let fronts = self.windows().fronts.clone();
        // One that is just closing may not take it, and then the one that was
        // in front before that has it. Once the hidden window is no longer in
        // front nobody else is asked: on a busy PC a program takes the
        // keyboard a moment late, and someone may have gone on by themselves.
        let before = fronts.iter().rev().copied();
        let to = before
            .filter(|&w| w != window && takes_keys(w))
            .take(TRIES)
            .find(|&w| source.bring(w) || source.front() != window);
        if let Some(to) = to {
            self.windows().given.insert(window, to);
        }
        if source.front() == window {
            veil::lift(window)
        }
    }
    fn is_folder_window(&self, h: HWND) -> bool {
        is(h, self.source.classes()[0]) && self.source.trusts(maker(h).1)
    }
    fn begin(self: &Arc<Self>, raw: isize, hands: &Hands) {
        let (thread, _) = maker(handle(raw));
        let mut windows = self.windows();
        let by_hand = hands.made_window(raw, windows.made_from(raw));
        let taken = windows.takes(raw, thread, by_hand, Instant::now());
        drop(windows);
        if !taken {
            if by_hand {
                self.tell(KEPT)
            }
            return;
        }
        let started = self.apart(move |me| {
            let end = me.follow(raw, None);
            // One that Windows only made ready is looked at when it is shown.
            let seen = unsafe { IsWindowVisible(handle(raw)) }.as_bool();
            if end != End::Handed && seen {
                me.keep(raw)
            } else {
                me.windows().busy.remove(&raw);
            }
        });
        if !started {
            self.keep(raw)
        }
    }
    /// A window has come to the front.
    fn comes_forward(self: &Arc<Self>, raw: isize) {
        let hands = self.source.hands();
        // Explorer brings a new window to the front before it shows it, so
        // this is the first that is heard of one.
        if self.is_folder_window(handle(raw)) {
            self.begin(raw, &hands)
        }
        // Windows reports one too that was refused the front, or never asked
        // for it. Nobody was working in that, nor in a new tab, which is a
        // window by itself until Explorer has joined it to its own.
        let [_, tab] = self.source.classes();
        if self.source.front() == raw && !is(handle(raw), tab) {
            let clicked = hands.button && hands.over == raw;
            self.windows().comes_forward(raw, clicked, Instant::now());
            // Whoever follows it may be waiting for Explorer to answer, and
            // that can take a second. The keyboard cannot wait for that.
            if held(raw) {
                self.apart(move |me| me.quiet(raw));
            }
        }
        self.moved.notify_all()
    }
    /// A tab was made. In a window that is open already, it may be a folder
    /// that another program asked for.
    fn tab(self: &Arc<Self>, raw: isize) {
        let (made, hands) = (Instant::now(), self.source.hands());
        if self.windows().kept.is_empty() {
            return;
        }
        self.apart(move |me| {
            // It is made apart from the window and joined to it, unless it is
            // gone again by then.
            let end = made + Duration::from_millis(500);
            let window = loop {
                let root = unsafe { GetAncestor(handle(raw), GA_ROOT) };
                if is(root, me.source.classes()[0]) {
                    break root.0 as isize;
                }
                let there = unsafe { IsWindow(Some(handle(raw))) }.as_bool();
                if !there || me.stopped() || Instant::now() >= end {
                    return;
                }
                std::thread::sleep(Duration::from_millis(8))
            };
            let minimized = unsafe { IsIconic(handle(window)) }.as_bool();
            // Coming to the front is part of the same request. Give it time
            // to be reported.
            std::thread::sleep(Duration::from_millis(50));
            let Some(front) = me.windows().front_of(window, made) else {
                return;
            };
            if !hands.made_tab(window, Front { minimized, ..front }) {
                me.follow(window, Some(raw));
            }
        });
    }
    /// Any program has shown a window. Explorer's is caught here where it did
    /// not come to the front first.
    fn appeared(self: &Arc<Self>, raw: isize) {
        if self.is_folder_window(handle(raw)) {
            return self.begin(raw, &self.source.hands());
        }
        // Most windows end here, for the price of one name.
        let process = maker(handle(raw)).1;
        if program(process).is_some_and(|p| selects(&p)) {
            self.apart(move |me| {
                let owner = me.source.manager().filter(|m| m.owns_window(raw));
                let asked = owner.zip(command_line(process)).and_then(|(m, line)| {
                    let folder = m.folder_in(&line);
                    let folder = folder.filter(|f| crate::listing::is_folder(f))?;
                    let file = stand::asked_for(&folder, handle(raw), &me.stopped)?;
                    Some((m, Place::Folder(folder), file))
                });
                if let Some((manager, place, file)) = asked {
                    me.show_again(&manager, raw, &place, &file)
                }
            });
        }
    }
    /// Open the folder of a window that has just opened again, with this file
    /// selected, and close the first window once there is a second one.
    fn show_again(&self, manager: &FileManager, first: isize, place: &Place, file: &Path) {
        let (before, front) = (self.source.shown(), self.source.front());
        let Some(started) = self.source.start(manager, place, Some(file)) else {
            return;
        };
        let mut coming = Coming::new(place, before, front, started);
        let end = Instant::now() + rules::ARRIVE;
        while !self.stopped() && Instant::now() < end {
            let mut claimed = self.claimed.lock().unwrap_or_else(|e| e.into_inner());
            let came = coming.look(&self.source.shown(), self.source.front(), &mut claimed);
            drop(claimed);
            // A file manager that shows the file in its first window has no
            // other, and that one stays.
            if came.is_some_and(|came| came.new && came.window != first) {
                unsafe {
                    let _ = PostMessageW(Some(handle(first)), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                return;
            }
            std::thread::sleep(STEP)
        }
    }
    /// Hear of new tabs in the windows that stay with Explorer. Each of them
    /// may be in a process of its own. With none open there is no hook.
    fn hear_tabs(self: &Arc<Self>, hooks: &mut HashMap<u32, Option<Hook>>) {
        let mut windows = self.windows();
        windows
            .kept
            .retain(|raw, k| maker(handle(*raw)).0 == k.thread);
        let open: HashSet<u32> = windows
            .kept
            .keys()
            .map(|raw| maker(handle(*raw)).1)
            .collect();
        drop(windows);
        hooks.retain(|process, _| open.contains(process));
        for process in open {
            hooks.entry(process).or_insert_with(|| {
                Hook::new(EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY, process, self)
            });
        }
    }
}

thread_local! {
    /// What the thread that listens hands its events to.
    static LISTENS: RefCell<Option<Arc<Shared>>> = const { RefCell::new(None) };
}
unsafe extern "system" fn heard(
    _: HWINEVENTHOOK,
    event: u32,
    h: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if object != OBJID_WINDOW.0 || child != 0 {
        return;
    }
    let Some(shared) = LISTENS.with_borrow(Option::clone) else {
        return;
    };
    let raw = h.0 as isize;
    match event {
        EVENT_SYSTEM_FOREGROUND => shared.comes_forward(raw),
        EVENT_OBJECT_CREATE if is(h, shared.source.classes()[1]) => shared.tab(raw),
        // It is on its way out, but may still be there for a moment.
        EVENT_OBJECT_DESTROY if shared.windows().kept.remove(&raw).is_some() => shared.tell(CLOSED),
        _ => {}
    }
}
struct Hook {
    handle: HWINEVENTHOOK,
    /// As long as there is a hook, there is what it reports to.
    _shared: Arc<Shared>,
}
impl Hook {
    fn new(first: u32, last: u32, process: u32, shared: &Arc<Shared>) -> Option<Self> {
        let flags = WINEVENT_OUTOFCONTEXT;
        let handle = unsafe { SetWinEventHook(first, last, None, Some(heard), process, 0, flags) };
        (!handle.is_invalid()).then(|| Self {
            handle,
            _shared: shared.clone(),
        })
    }
}
impl Drop for Hook {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWinEvent(self.handle);
        }
    }
}

/// The watch, from when it is made until it is dropped. Nothing of it is
/// left while the setting is off.
pub struct Watch {
    shared: Arc<Shared>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Watch {
    /// `kept` is called when a window that was on its way, or could have been,
    /// stays with Explorer after all.
    pub fn new(kept: impl Fn() + Send + 'static) -> Option<Self> {
        Self::over(Box::new(Explorer(Marks::watched())), kept)
    }
    fn over(source: Box<dyn Source>, kept: impl Fn() + Send + 'static) -> Option<Self> {
        let (tell, told) = mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("folder watch".into())
            .spawn(move || listen(source, &tell, &kept))
            .ok()?;
        Some(Self {
            shared: told.recv().ok()?,
            worker: Some(worker),
        })
    }
    /// A window of any program has appeared.
    pub fn appeared(&self, window: isize) {
        unsafe {
            let to = self.shared.thread;
            let _ = PostThreadMessageW(to, APPEARED, WPARAM(window as _), LPARAM(0));
        }
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.shared.tell(WM_QUIT);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
fn listen(source: Box<dyn Source>, tell: &mpsc::Sender<Arc<Shared>>, kept: &dyn Fn()) {
    let mut msg = MSG::default();
    let thread = unsafe {
        // A thread has a queue once it has looked for one.
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        GetCurrentThreadId()
    };
    let shared = Shared::new(source, thread);
    shared.manager();
    LISTENS.set(Some(shared.clone()));
    // Whatever is in front now has been there for a while.
    let front = shared.source.front();
    {
        let mut windows = shared.windows();
        windows.comes_forward(front, false, Instant::now());
        windows.front = Some(InFront {
            window: front,
            since: None,
            clicked: false,
        });
    }
    for h in open_windows(shared.source.classes()[0]) {
        if !shared.is_folder_window(h) {
            continue;
        }
        veil::recover(h);
        if unsafe { IsWindowVisible(h) }.as_bool() {
            let (thread, _) = maker(h);
            shared.windows().keep(h.0 as isize, thread, Instant::now())
        }
    }
    // Any window coming to the front is reported, which is about once for
    // each time someone switches. `explorer.exe <folder>` makes its window in
    // a new process every time, so there is no single one to listen to.
    let forward = EVENT_SYSTEM_FOREGROUND;
    let front = Hook::new(forward, forward, 0, &shared);
    let mut tabs = HashMap::new();
    shared.hear_tabs(&mut tabs);
    unsafe {
        let _ = tell.send(shared.clone());
        'listen: loop {
            wait(veil::let_go_late().unwrap_or(INFINITE));
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                match msg.message {
                    WM_QUIT => break 'listen,
                    APPEARED if msg.hwnd.is_invalid() => shared.appeared(msg.wParam.0 as _),
                    KEPT if msg.hwnd.is_invalid() => {
                        shared.hear_tabs(&mut tabs);
                        kept()
                    }
                    CLOSED if msg.hwnd.is_invalid() => shared.hear_tabs(&mut tabs),
                    _ => {
                        DispatchMessageW(&msg);
                    }
                }
            }
        }
    }
    drop((front, tabs));
    LISTENS.set(None);
    // Whatever is under way stops, and its window is back at once.
    shared.stopped.store(true, SeqCst);
    shared.moved.notify_all();
    veil::lift_all();
    // A thread that was about to hide a window sees that it is over, and one
    // that has put an entry in Windows' list takes it out: left there, it
    // would hold up every later "Show in folder" for that folder. Sable may
    // be closing, so they are waited for, but not for an Explorer that hangs.
    let end = Instant::now() + Duration::from_millis(500);
    while shared.followers.load(SeqCst) > 0 && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5))
    }
    veil::lift_all()
}

#[cfg(test)]
mod tests;
