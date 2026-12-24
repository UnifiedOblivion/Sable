//! The watch on windows of these tests' own: one point wide, off every
//! display, and of classes no other program has. What is hidden, closed and
//! waited for is real. Explorer, the file manager and the keyboard are not.
use super::*;
use crate::folders::arrival::{Shown, Started, Tie};
use std::sync::atomic::AtomicIsize;

const FOLDER: &str = "SableTestFolder";
const TAB: &str = "SableTestTab";

#[derive(Default)]
struct Fake {
    /// What each tab shows.
    looks: Mutex<HashMap<isize, Look>>,
    /// How often any of them was read.
    read: AtomicU32,
    /// Explorer does not answer as long as this is held.
    answer: Mutex<()>,
    hands: Mutex<Hands>,
    front: AtomicIsize,
    /// Who was given the keyboard, in order.
    brought: Mutex<Vec<isize>>,
    refuses: AtomicBool,
    /// This one alone does not take the keyboard.
    closing: AtomicIsize,
    /// This one takes it later. Until then nobody is in front.
    late: AtomicIsize,
    distrusts: AtomicBool,
    unsupported: AtomicBool,
    started: Mutex<Vec<(Place, Option<PathBuf>)>>,
    /// The file manager takes its time: its windows come with `arrive`.
    slow: AtomicBool,
    shown: Mutex<Shown>,
    /// Whoever asks for the file manager waits as long as this is held.
    gate: Mutex<()>,
    asked: AtomicU32,
    /// The file manager is Sable itself.
    ours: AtomicBool,
    /// What was sent to Explorer and has not come yet.
    sent: Mutex<Vec<Place>>,
}
/// The file manager's windows are numbers from here on.
const MANAGER: isize = 0x7000_0000;
struct Own(Arc<Fake>);
struct Copy(isize);
impl Started for Copy {
    fn follow(&mut self) {}
    fn tie(&mut self, window: isize) -> Tie {
        if window == self.0 {
            Tie::Child
        } else {
            Tie::Program
        }
    }
    fn ended(&self) -> bool {
        false
    }
}
impl Fake {
    fn arrive(&self) {
        self.slow.store(false, SeqCst);
        let count = self.started.lock().unwrap().len() as isize;
        let windows = (0..count).map(|i| (MANAGER + i, "x".to_string()));
        self.shown.lock().unwrap().extend(windows)
    }
    fn folders(&self) -> Vec<Place> {
        let started = self.started.lock().unwrap();
        started.iter().map(|(place, _)| place.clone()).collect()
    }
}
impl Source for Own {
    fn classes(&self) -> [&'static str; 2] {
        [FOLDER, TAB]
    }
    fn trusts(&self, process: u32) -> bool {
        process == unsafe { GetCurrentProcessId() } && !self.0.distrusts.load(SeqCst)
    }
    fn manager(&self) -> Option<FileManager> {
        self.0.asked.fetch_add(1, SeqCst);
        drop(self.0.gate.lock());
        Some(FileManager {
            follows: !self.0.unsupported.load(SeqCst),
            own: self.0.ours.load(SeqCst),
            // One that is not given up when it shows nothing in time.
            ..FileManager::sample(r"C:\nowhere\fpilot.exe")
        })
    }
    fn reader(&self, window: isize, tab: Option<isize>) -> Box<dyn FnMut() -> Look> {
        let fake = self.0.clone();
        Box::new(move || {
            fake.read.fetch_add(1, SeqCst);
            drop(fake.answer.lock());
            let looks = fake.looks.lock().unwrap();
            looks
                .get(&tab.unwrap_or(window))
                .cloned()
                .unwrap_or(Look::Soon)
        })
    }
    fn hands(&self) -> Hands {
        *self.0.hands.lock().unwrap()
    }
    fn front(&self) -> isize {
        self.0.front.load(SeqCst)
    }
    fn bring(&self, window: isize) -> bool {
        let gives = !self.0.refuses.load(SeqCst) && self.0.closing.load(SeqCst) != window;
        let late = self.0.late.load(SeqCst) == window;
        if gives {
            self.0.brought.lock().unwrap().push(window);
            let front = if late { 0 } else { window };
            self.0.front.store(front, SeqCst)
        }
        gives && !late
    }
    fn typing(&self, _: isize) -> bool {
        false
    }
    fn start(
        &self,
        _: &FileManager,
        place: &Place,
        chosen: Option<&Path>,
    ) -> Option<Box<dyn Started>> {
        let mut started = self.0.started.lock().unwrap();
        started.push((place.clone(), chosen.map(Path::to_path_buf)));
        let window = MANAGER + started.len() as isize - 1;
        drop(started);
        if !self.0.slow.load(SeqCst) {
            self.0.arrive()
        }
        Some(Box::new(Copy(window)))
    }
    fn shown(&self) -> Shown {
        self.0.shown.lock().unwrap().clone()
    }
    fn sending(&self) -> bool {
        !self.0.sent.lock().unwrap().is_empty()
    }
    fn sent(&self, place: &Place) -> bool {
        let mut sent = self.0.sent.lock().unwrap();
        let at = sent.iter().position(|p| p == place);
        at.map(|at| sent.remove(at)).is_some()
    }
}

unsafe extern "system" fn procedure(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // Explorer's command to close a tab.
    if msg == WM_COMMAND && w.0 == 0xa021 {
        let _ = DestroyWindow(h);
        return LRESULT(0);
    }
    DefWindowProcW(h, msg, w, l)
}
fn make(class: &str, style: WINDOW_STYLE, parent: Option<HWND>) -> isize {
    static CLASSES: std::sync::Once = std::sync::Once::new();
    CLASSES.call_once(|| {
        for class in [FOLDER, TAB] {
            let name = HSTRING::from(class);
            let class = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                lpszClassName: PCWSTR(name.as_ptr()),
                ..Default::default()
            };
            assert_ne!(unsafe { RegisterClassW(&class) }, 0);
        }
    });
    let quiet = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let class = HSTRING::from(class);
    let made = unsafe {
        CreateWindowExW(
            quiet,
            &class,
            None,
            style | WS_VISIBLE,
            -32000,
            -32000,
            1,
            1,
            parent,
            None,
            None,
            None,
        )
    };
    made.unwrap().0 as isize
}
/// A folder window, or one of another program for the other class.
fn window() -> isize {
    make(FOLDER, WS_POPUP, None)
}
fn is_open(raw: isize) -> bool {
    unsafe { IsWindow(Some(handle(raw))) }.as_bool()
}
fn style_of(raw: isize) -> isize {
    unsafe { GetWindowLongPtrW(handle(raw), GWL_EXSTYLE) }
}
/// Nothing of the watch's is left on a window, and it can be seen.
fn is_untouched(raw: isize) -> bool {
    let plain = style_of(raw) & WS_EX_LAYERED.0 as isize == 0;
    plain && !held(raw) && unsafe { IsWindowVisible(handle(raw)) }.as_bool()
}
/// Answer for this thread's windows until something is so, for three seconds
/// at the most.
fn until(so: impl Fn() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(3);
    let mut msg = MSG::default();
    while !so() && Instant::now() < end {
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(1))
    }
    so()
}
fn at(folder: &str) -> Look {
    Look::At {
        place: place(folder),
        chosen: None,
        full: true,
    }
}
fn place(folder: &str) -> Place {
    Place::Folder(format!(r"C:\Sable's tests\{folder}").into())
}

/// What the watch is made of, without the thread that listens.
struct Desktop {
    fake: Arc<Fake>,
    shared: Arc<Shared>,
    _alone: MutexGuard<'static, ()>,
}
impl Desktop {
    fn new() -> Self {
        let _alone = veil::alone();
        let fake = Arc::new(Fake::default());
        let shared = Shared::new(Box::new(Own(fake.clone())), 0);
        shared.follows.store(true, SeqCst);
        Self {
            fake,
            shared,
            _alone,
        }
    }
    fn tab(&self, window: isize, look: Look) -> isize {
        let tab = make(TAB, WS_CHILD, Some(handle(window)));
        self.shows(tab, look);
        tab
    }
    fn shows(&self, tab: isize, look: Look) {
        self.fake.looks.lock().unwrap().insert(tab, look);
    }
    /// Follow a window as the watch does, and say how it went.
    fn follow(&self, window: isize, tab: Option<isize>) -> mpsc::Receiver<End> {
        let (tell, told) = mpsc::channel();
        assert!(self.shared.apart(move |me| {
            let _ = tell.send(me.follow(window, tab));
        }));
        told
    }
    fn end(&self, told: &mpsc::Receiver<End>) -> End {
        let end = std::cell::Cell::new(None);
        until(|| {
            end.set(end.get().or(told.try_recv().ok()));
            end.get().is_some()
        });
        end.get().expect("still on its way")
    }
    fn starts(&self, count: usize) -> bool {
        until(|| self.fake.started.lock().unwrap().len() == count)
    }
    fn watch(&self) -> Watch {
        Watch::over(Box::new(Own(self.fake.clone())), || {}).unwrap()
    }
}

#[test]
fn a_window_is_taken_once_and_never_when_the_user_made_it() {
    let now = Instant::now();
    let mut w = Windows::default();
    assert!(w.takes(1, 7, false, now));
    // It is reported when it comes to the front and again when shown.
    assert!(!w.takes(1, 7, false, now));
    w.keep(1, 7, now);
    assert!(!w.takes(1, 7, false, now));
    // Shift keeps it, also after the key is up.
    assert!(!w.takes(2, 8, true, now));
    assert!(!w.takes(2, 8, false, now));
    // A new window with an old number is a new window.
    assert!(w.takes(2, 9, false, now));
}
#[test]
fn a_tab_is_judged_by_how_long_its_window_was_in_front() {
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let lasted = |w: &Windows, ms| w.front_of(1, at(ms)).map(|f| f.lasted);
    let mut w = Windows::default();
    assert_eq!(lasted(&w, 10), None);
    w.keep(1, 7, at(100));
    // The first tab of a window that was then kept is not a new one.
    assert_eq!(lasted(&w, 90), None);
    assert_eq!(lasted(&w, 200), Some(None));
    w.comes_forward(1, true, at(500));
    assert_eq!(lasted(&w, 700), Some(Some(Duration::from_millis(200))));
    assert!(w.front_of(1, at(700)).unwrap().clicked);
    // It came forward just after the tab was made, for that tab.
    assert_eq!(lasted(&w, 450), Some(Some(Duration::ZERO)));
    w.comes_forward(2, false, at(800));
    assert_eq!(lasted(&w, 900), Some(None));
}
#[test]
fn only_an_explorer_window_that_stays_counts_as_worked_in() {
    let now = Instant::now();
    let mut w = Windows::default();
    w.keep(1, 7, now);
    w.comes_forward(1, false, now);
    assert_eq!(w.made_from(5), Some(1));
    // One on its way is never written down, whatever comes to the front.
    assert!(w.takes(5, 8, false, now));
    w.comes_forward(5, false, now);
    assert_eq!(w.fronts, [1]);
    w.comes_forward(2, false, now);
    assert_eq!(w.made_from(6), None);
    (10..30).for_each(|i| w.comes_forward(i, false, now));
    assert_eq!(w.fronts.len(), FRONTS);
}
#[test]
fn a_window_that_was_refused_the_front_is_not_worked_in() {
    let desk = Desktop::new();
    let shared = &desk.shared;
    shared.keep(1);
    desk.fake.front.store(2, SeqCst);
    shared.comes_forward(1);
    assert_eq!(shared.windows().made_from(5), None);
    desk.fake.front.store(1, SeqCst);
    shared.comes_forward(1);
    assert_eq!(shared.windows().made_from(5), Some(1));
}

/// A program opens one folder, and another right after it. Explorer puts the
/// second into the hidden window as a tab.
#[test]
fn a_second_folder_in_the_same_window_is_not_lost() {
    let desk = Desktop::new();
    let w = window();
    let a = desk.tab(w, at("two a"));
    desk.fake.slow.store(true, SeqCst);
    let told = desk.follow(w, None);
    assert!(desk.starts(1));
    let b = desk.tab(w, at("two b"));
    desk.fake.arrive();
    // Only the first tab goes, and then the second has its turn.
    assert!(until(|| !is_open(a)));
    assert_eq!(desk.end(&told), End::Handed);
    assert_eq!(desk.fake.folders(), [place("two a"), place("two b")]);
    assert!(!is_open(b) && !is_open(w));
}
/// The other tab is something only Explorer has.
#[test]
fn a_tab_that_stays_keeps_its_window() {
    let desk = Desktop::new();
    let w = window();
    let a = desk.tab(w, at("stays a"));
    desk.fake.slow.store(true, SeqCst);
    let told = desk.follow(w, None);
    assert!(desk.starts(1));
    let b = desk.tab(w, Look::Other);
    desk.fake.arrive();
    assert_eq!(desk.end(&told), End::NotAFolder);
    assert!(!is_open(a) && is_open(b) && is_untouched(w));
    assert_eq!(desk.fake.folders(), [place("stays a")]);
    // A tab that is followed by itself leaves the window alone too, also
    // where it was the last one read.
    let c = desk.tab(w, at("stays c"));
    let told = desk.follow(w, Some(c));
    assert_eq!(desk.end(&told), End::Handed);
    assert!(!is_open(c) && is_open(b) && is_untouched(w));
    unsafe { DestroyWindow(handle(w)).unwrap() }
}

/// Sable has sent a folder to Explorer. The window that comes for it is never
/// hidden and stays, and one for another folder that comes first goes over.
#[test]
fn a_folder_that_sable_sent_away_stays_with_explorer() {
    let desk = Desktop::new();
    desk.fake.ours.store(true, SeqCst);
    desk.fake.sent.lock().unwrap().push(place("sent"));
    for (folder, end) in [("other", End::Handed), ("sent", End::Again)] {
        let w = window();
        let tab = desk.tab(w, Look::Soon);
        let told = desk.follow(w, None);
        let read = desk.fake.read.load(SeqCst);
        assert!(until(|| desk.fake.read.load(SeqCst) > read + 1));
        assert!(is_untouched(w), "{folder} was hidden");
        desk.shows(tab, at(folder));
        assert_eq!(desk.end(&told), end);
        assert_eq!(is_open(w), folder == "sent");
        if is_open(w) {
            assert!(is_untouched(w));
            unsafe { DestroyWindow(handle(w)).unwrap() }
        }
    }
    // The mark is used up: the next one goes over, hidden, and so does the
    // same folder right after it.
    for _ in 0..2 {
        let w = window();
        let tab = desk.tab(w, Look::Soon);
        let told = desk.follow(w, None);
        assert!(until(|| held(w)));
        desk.shows(tab, at("sent"));
        assert_eq!(desk.end(&told), End::Handed);
    }
    let all = ["other", "sent", "sent"].map(place);
    assert_eq!(desk.fake.folders(), all);
}

/// The hidden window has the keyboard when Explorer shows it. It is given
/// back at once, again each time, and goes to the file manager in the end.
#[test]
fn a_hidden_window_never_keeps_the_keyboard() {
    let desk = Desktop::new();
    // Whoever had it before. The one after that has closed.
    let (before, closed) = (window(), window());
    unsafe { DestroyWindow(handle(closed)).unwrap() }
    desk.shared.windows().fronts = vec![before, closed];
    let w = window();
    let tab = desk.tab(w, Look::Soon);
    desk.fake.front.store(w, SeqCst);
    let told = desk.follow(w, None);
    let brought = || desk.fake.brought.lock().unwrap().clone();
    assert!(until(|| brought() == [before]));
    assert!(held(w) && desk.fake.started.lock().unwrap().is_empty());
    desk.fake.front.store(w, SeqCst);
    desk.shared.moved.notify_all();
    assert!(until(|| brought() == [before; 2]));
    desk.shows(tab, at("keys"));
    assert_eq!(desk.end(&told), End::Handed);
    assert_eq!(brought(), [before, before, MANAGER]);
    // Where someone went on to another window meanwhile, that one keeps it.
    let w = window();
    desk.tab(w, at("keys later"));
    desk.fake.front.store(before + 1, SeqCst);
    let told = desk.follow(w, None);
    assert_eq!(desk.end(&told), End::Handed);
    assert_eq!(brought().len(), 3);
    unsafe { DestroyWindow(handle(before)).unwrap() }
}
/// A new tab is in front by itself before Explorer joins it to its window,
/// and a window that is closing may not answer. The keyboard goes back to
/// where someone was working, and Explorer's window stays hidden.
#[test]
fn the_keyboard_goes_back_to_where_someone_was_working() {
    let desk = Desktop::new();
    let (before, closing, w) = (window(), window(), window());
    let tab = make(TAB, WS_POPUP, None);
    for raw in [before, closing] {
        desk.shared.keep(raw)
    }
    for front in [before, closing, tab] {
        desk.fake.front.store(front, SeqCst);
        desk.shared.comes_forward(front)
    }
    assert_eq!(desk.shared.windows().fronts, [before, closing]);
    desk.fake.closing.store(closing, SeqCst);
    desk.tab(w, Look::Soon);
    desk.fake.front.store(w, SeqCst);
    let told = desk.follow(w, None);
    assert!(until(|| *desk.fake.brought.lock().unwrap() == [before]));
    assert!(held(w));
    desk.shared.stopped.store(true, SeqCst);
    assert_eq!(desk.end(&told), End::Stopped);
    for raw in [before, closing, tab, w] {
        unsafe { DestroyWindow(handle(raw)).unwrap() }
    }
}
/// On a busy PC a program takes the keyboard a moment late, and until then
/// Windows names nobody. Another program is not asked in its place, and the
/// file manager still comes forward in the end.
#[test]
fn a_program_that_is_late_is_not_passed_over() {
    let desk = Desktop::new();
    let (before, browser, w) = (window(), window(), window());
    desk.shared.windows().fronts = vec![before, browser];
    desk.fake.late.store(browser, SeqCst);
    let tab = desk.tab(w, Look::Soon);
    desk.fake.front.store(w, SeqCst);
    let told = desk.follow(w, None);
    let brought = || desk.fake.brought.lock().unwrap().clone();
    let read = || desk.fake.read.load(SeqCst);
    assert!(until(|| !brought().is_empty()));
    let from = read();
    assert!(until(|| read() > from + 1));
    assert_eq!(brought(), [browser]);
    assert!(held(w));
    desk.fake.front.store(browser, SeqCst);
    desk.shows(tab, at("late"));
    assert_eq!(desk.end(&told), End::Handed);
    assert_eq!(brought(), [browser, MANAGER]);
    for raw in [before, browser] {
        unsafe { DestroyWindow(handle(raw)).unwrap() }
    }
}
/// Windows can refuse, and there may be nobody to give it to. Then the window
/// is in plain sight.
#[test]
fn a_window_that_keeps_the_keyboard_is_not_hidden() {
    let desk = Desktop::new();
    let before = window();
    for (refuses, fronts) in [(true, vec![before]), (false, vec![])] {
        let w = window();
        let tab = desk.tab(w, Look::Soon);
        desk.fake.refuses.store(refuses, SeqCst);
        desk.fake.front.store(w, SeqCst);
        desk.shared.windows().fronts = fronts;
        let told = desk.follow(w, None);
        // By the time it is read, it was hidden and shown again.
        let read = desk.fake.read.load(SeqCst);
        assert!(until(|| desk.fake.read.load(SeqCst) > read));
        assert!(!held(w));
        assert!(until(|| is_untouched(w)));
        // It goes over all the same.
        desk.shows(tab, at(&format!("plain {refuses}")));
        assert_eq!(desk.end(&told), End::Handed);
        assert!(!is_open(w));
    }
    unsafe { DestroyWindow(handle(before)).unwrap() }
}
/// It stays with Explorer after all, and has the keyboard as it would have.
#[test]
fn a_window_that_stays_gets_the_keyboard_back() {
    let desk = Desktop::new();
    let (before, w) = (window(), window());
    desk.shared.windows().fronts = vec![before];
    desk.tab(w, Look::Other);
    desk.fake.front.store(w, SeqCst);
    let told = desk.follow(w, None);
    assert_eq!(desk.end(&told), End::NotAFolder);
    assert_eq!(*desk.fake.brought.lock().unwrap(), [before, w]);
    assert!(is_untouched(w));
    for raw in [before, w] {
        unsafe { DestroyWindow(handle(raw)).unwrap() }
    }
}

/// A window that Explorer never lists: it is hidden while it is read, and
/// back in sight at once when the watch ends.
#[test]
fn a_window_on_its_way_is_back_when_the_watch_ends() {
    let desk = Desktop::new();
    let w = window();
    let before = style_of(w);
    let told = desk.follow(w, None);
    let clear = || {
        let mut alpha = 255;
        let known = unsafe { GetLayeredWindowAttributes(handle(w), None, Some(&mut alpha), None) };
        known.is_ok() && alpha == 0
    };
    assert!(until(clear) && held(w));
    // Giving it back does not wait for the window, which is not answering
    // now.
    let start = Instant::now();
    desk.shared.stopped.store(true, SeqCst);
    veil::lift_all();
    assert!(!held(w) && !clear());
    assert!(start.elapsed() < Duration::from_millis(100));
    // Whoever was following it stops, and leaves it as it was.
    assert_eq!(desk.end(&told), End::Stopped);
    assert_eq!(style_of(w), before);
    assert!(is_untouched(w));
    unsafe { DestroyWindow(handle(w)).unwrap() }
}
/// Explorer shows a new window within milliseconds, and to ask Windows for the
/// file manager takes as long. Where the last answer was that there is none
/// that can be followed, it is the other way round.
#[test]
fn a_window_is_hidden_before_anything_is_asked() {
    let desk = Desktop::new();
    let watch = desk.watch();
    let asked = || desk.fake.asked.load(SeqCst);
    assert_eq!(asked(), 1);
    let gate = desk.fake.gate.lock().unwrap();
    let w = window();
    desk.tab(w, at("hidden first"));
    watch.appeared(w);
    assert!(until(|| asked() == 2));
    assert!(held(w));
    // The answer is no: it is in sight again.
    desk.fake.unsupported.store(true, SeqCst);
    drop(gate);
    assert!(until(|| is_untouched(w)));
    let gate = desk.fake.gate.lock().unwrap();
    let next = window();
    watch.appeared(next);
    assert!(until(|| asked() == 3));
    assert!(is_untouched(next));
    drop(gate);
    drop(watch);
    for raw in [w, next] {
        unsafe { DestroyWindow(handle(raw)).unwrap() }
    }
}
/// Explorer takes its time to answer, and shows the window meanwhile. The
/// keyboard is not left with it for that long.
#[test]
fn the_keyboard_does_not_wait_for_explorer() {
    let desk = Desktop::new();
    let before = window();
    desk.shared.windows().fronts = vec![before];
    for refuses in [false, true] {
        let answer = desk.fake.answer.lock().unwrap();
        let w = window();
        desk.tab(w, at(&format!("no answer {refuses}")));
        desk.shared.windows().busy.insert(w);
        let read = desk.fake.read.load(SeqCst);
        let told = desk.follow(w, None);
        assert!(until(|| desk.fake.read.load(SeqCst) > read));
        assert!(held(w));
        desk.fake.refuses.store(refuses, SeqCst);
        desk.fake.front.store(w, SeqCst);
        desk.shared.comes_forward(w);
        if refuses {
            assert!(until(|| !held(w)));
        } else {
            assert!(until(|| *desk.fake.brought.lock().unwrap() == [before]));
            assert!(held(w));
        }
        drop(answer);
        assert_eq!(desk.end(&told), End::Handed);
    }
    unsafe { DestroyWindow(handle(before)).unwrap() }
}
/// The switch goes off, or Sable closes, while a window has only just been
/// hidden. It is seen again at once, and the end waits for the thread that
/// follows it.
#[test]
fn the_end_waits_for_whoever_follows_a_window() {
    let desk = Desktop::new();
    let watch = desk.watch();
    // Windows may report the window by itself as soon as it is made.
    let gate = desk.fake.gate.lock().unwrap();
    let w = window();
    desk.tab(w, at("late"));
    watch.appeared(w);
    assert!(until(|| desk.fake.asked.load(SeqCst) == 2));
    let shared = watch.shared.clone();
    let ended = std::thread::spawn(move || drop(watch));
    assert!(until(|| shared.stopped() && !held(w)));
    assert!(!until_soon(|| ended.is_finished()));
    drop(gate);
    assert!(until(|| ended.is_finished()));
    // Not one thread is left that could still do something.
    assert_eq!(shared.followers.load(SeqCst), 0);
    assert!(is_untouched(w));
    assert!(desk.fake.started.lock().unwrap().is_empty());
    // The same without the end having waited: it sees that it is over.
    let told = {
        let (tell, told) = mpsc::channel();
        shared.apart(move |me| tell.send(me.follow(w, None)).unwrap());
        told
    };
    assert_eq!(desk.end(&told), End::Stopped);
    assert!(is_untouched(w));
    unsafe { DestroyWindow(handle(w)).unwrap() }
}
fn until_soon(so: impl Fn() -> bool) -> bool {
    std::thread::sleep(Duration::from_millis(60));
    so()
}

/// The whole watch: a window is handed over, one stays, and in the end not a
/// hook, a thread or a hidden window is left.
#[test]
fn the_watch_leaves_nothing_behind() {
    let desk = Desktop::new();
    let open = window();
    desk.tab(open, at("open before"));
    let watch = desk.watch();
    let shared = watch.shared.clone();
    let kept = |raw| shared.windows().kept.contains_key(&raw);
    assert!(kept(open));
    // The watch, its thread twice, the test, and two hooks: one for what
    // comes to the front, one for tabs in the window that stays.
    let held_by = |count| until(|| Arc::strong_count(&shared) == count);
    assert!(held_by(6), "{}", Arc::strong_count(&shared));
    let w = window();
    desk.tab(w, at("whole"));
    watch.appeared(w);
    assert!(until(|| !is_open(w)));
    assert_eq!(desk.fake.folders(), [place("whole")]);
    // Closed by the user: there is nothing to listen to any more.
    unsafe { DestroyWindow(handle(open)).unwrap() }
    assert!(until(|| !kept(open)));
    let left = || {
        let windows = shared.windows();
        let kept: Vec<_> = windows.kept.keys().collect();
        let followers = shared.followers.load(SeqCst);
        format!(
            "{} hold it, {followers} follow, kept {kept:x?}, busy {:x?}, open {open:x}, w {w:x}",
            Arc::strong_count(&shared),
            windows.busy
        )
    };
    assert!(held_by(5), "{}", left());
    // One is still on its way when the watch ends.
    let last = window();
    watch.appeared(last);
    assert!(until(|| held(last)));
    let ended = std::thread::spawn(move || drop(watch));
    assert!(until(|| ended.is_finished()));
    assert_eq!(Arc::strong_count(&shared), 1);
    assert!(is_untouched(last));
    unsafe { DestroyWindow(handle(last)).unwrap() }
}
#[test]
fn a_window_that_is_not_to_be_followed_is_never_touched() {
    let desk = Desktop::new();
    let watch = desk.watch();
    let shared = watch.shared.clone();
    let fake = &desk.fake;
    let check = |why: &str, kept: bool| {
        let w = window();
        desk.tab(w, at(why));
        watch.appeared(w);
        // It answers in turn, so the first one is through by then.
        let mark = window();
        until(|| shared.windows().kept.contains_key(&w) || !kept && until_soon(|| true));
        assert_eq!(shared.windows().kept.contains_key(&w), kept, "{why}");
        assert!(is_untouched(w), "{why}");
        for raw in [w, mark] {
            unsafe { DestroyWindow(handle(raw)).unwrap() }
        }
    };
    // Another program that calls its window what Explorer calls its own.
    fake.distrusts.store(true, SeqCst);
    check("stranger", false);
    fake.distrusts.store(false, SeqCst);
    // It cannot be told when the file manager has a window.
    fake.unsupported.store(true, SeqCst);
    check("unsupported", true);
    fake.unsupported.store(false, SeqCst);
    // Dragged out of an Explorer window that stays.
    let from = window();
    let thread = maker(handle(from)).0;
    let mut windows = shared.windows();
    windows.keep(from, thread, Instant::now());
    windows.fronts = vec![from];
    drop(windows);
    *fake.hands.lock().unwrap() = Hands {
        over: from,
        ..Default::default()
    };
    check("dragged out", true);
    unsafe { DestroyWindow(handle(from)).unwrap() }
    assert!(fake.started.lock().unwrap().is_empty());
    drop(watch)
}
/// Sable starts while someone works in an Explorer window. A tab they make in
/// it is theirs from the first one on.
#[test]
fn the_window_in_front_at_the_start_has_been_there_for_long() {
    let desk = Desktop::new();
    let w = window();
    desk.tab(w, at("first tab"));
    desk.fake.front.store(w, SeqCst);
    let watch = desk.watch();
    let made = Instant::now() + Duration::from_millis(10);
    let front = watch.shared.windows().front_of(w, made).unwrap();
    assert!(Hands::default().made_tab(w, front));
    assert_eq!(watch.shared.windows().made_from(1), Some(w));
    drop(watch);
    unsafe { DestroyWindow(handle(w)).unwrap() }
}
/// The file was shown in the only window there is. That one stays.
#[test]
fn a_first_window_is_only_closed_for_a_second() {
    let desk = Desktop::new();
    let first = window();
    desk.fake.shown.lock().unwrap().insert(first, "x".into());
    desk.fake.slow.store(true, SeqCst);
    let run = |shared: &Arc<Shared>| {
        let (tell, told) = mpsc::channel();
        shared.apart(move |me| {
            let manager = FileManager::sample(r"C:\nowhere\fpilot.exe");
            let file = Path::new(r"C:\Sable's tests\again\a.txt");
            me.show_again(&manager, first, &place("again"), file);
            let _ = tell.send(End::Handed);
        });
        told
    };
    let told = run(&desk.shared);
    assert!(desk.starts(1));
    // It names the folder now, and has come forward.
    desk.fake
        .shown
        .lock()
        .unwrap()
        .insert(first, "again".into());
    desk.fake.front.store(first, SeqCst);
    until(|| until_soon(|| true));
    assert!(told.try_recv().is_err() && is_open(first));
    desk.fake.arrive();
    assert_eq!(desk.end(&told), End::Handed);
    assert!(until(|| !is_open(first)));
}
/// The watch sleeps until a window comes to the front, so its thread uses no
/// processor cycle at all while nobody switches windows.
#[test]
#[ignore = "Takes ten seconds, in which no window may come to the front"]
fn the_watch_costs_nothing_at_rest() {
    windows_core::link!("kernel32.dll" "system" fn QueryThreadCycleTime(thread: HANDLE, cycles: *mut u64) -> windows::core::BOOL);
    let desk = Desktop::new();
    let watch = desk.watch();
    let used = || unsafe {
        let access = THREAD_QUERY_LIMITED_INFORMATION;
        let thread = Process(OpenThread(access, false, watch.shared.thread).unwrap());
        let mut cycles = 0;
        assert!(QueryThreadCycleTime(thread.0, &mut cycles).as_bool());
        cycles
    };
    std::thread::sleep(Duration::from_millis(500));
    let before = used();
    std::thread::sleep(Duration::from_secs(10));
    assert_eq!(used() - before, 0);
}
/// Only Windows' own Explorer is believed.
#[test]
fn a_program_of_the_same_name_is_not_explorer() {
    let own = windows_folder();
    assert!(source::is_explorer(&own.join("Explorer.EXE")));
    assert!(!source::is_explorer(&own.join(r"Temp\explorer.exe")));
    assert!(!source::is_explorer(Path::new(r"C:\Rival\explorer.exe")));
    assert!(!Explorer(None).trusts(unsafe { GetCurrentProcessId() }));
    let shell = unsafe { GetShellWindow() };
    if !shell.is_invalid() {
        assert!(Explorer(None).trusts(maker(shell).1));
    }
}
