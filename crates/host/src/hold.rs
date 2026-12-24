//! The sign that Sable works in a window of another app, and the law that
//! goes with it: no line, no hands.
//!
//! While the line round the window is closed, Sable has the pointer and the
//! keys. When it opens, they are the person's. Whoever wants to press or type
//! asks [`Hold::take`], which comes back with a [`Pass`] only once the person
//! has read it on the Notch and the closed line stands on the screen. The
//! first touch, a question or a stop makes the pass void before anything is
//! drawn, and the line opens after it.
//!
//! The line has a thread of its own for as long as it is there. It opens
//! within a frame however busy the shell is, and at rest there is no window,
//! no hook, no timer and no thread.
pub mod line;
mod sheet;

use super::*;
use line::{Look, Plan, Pose, Rect, CLOSED, GONE, OPEN};
use platform_win::hands::{Ended, Hold, Pass, Why};
use sheet::{Curve, Sheet};
use std::cell::Cell;
use std::os::windows::io::AsRawHandle;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}
/// From the words on the Notch to the line setting off, and its way round.
const LEAD: Duration = ms(200);
const ROUND: Duration = ms(420);
/// Closed to open and back, home again, and the short stroke.
const HANDS: Duration = ms(240);
const HOME: Duration = ms(320);
const STROKE: Duration = ms(200);
/// A ring comes, and goes.
const RING: Duration = ms(120);
/// Balanced motion fades instead.
const FADE: Duration = ms(160);
/// Before a window that is dragged, and after it.
const DRAG: Duration = ms(80);
/// How long the shell may take to say it, and the line to close.
const SAID: Duration = ms(600);
const SHOWN: Duration = ms(1600);
/// A line that nobody ends goes by itself. Typing has limits far below.
const LONGEST: Duration = Duration::from_secs(90);
/// The person has two minutes to say "go on".
const YOURS: Duration = Duration::from_secs(120);
/// A closed line whose work is done waits so long for the next of the run
/// before it goes home, so a row of steps does not run round again for each.
const NEXT: Duration = ms(500);

/// Posted to the thread of the line: the pass has ended, and how.
const ENDED: u32 = WM_APP + 1;
/// Posted there when something was asked.
const ASKED: u32 = WM_APP + 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Motion {
    #[default]
    Full,
    Balanced,
    Reduced,
}
/// What the shell has on, for a thread that cannot ask it.
#[derive(Clone)]
pub struct Wear {
    pub look: Look,
    pub motion: Motion,
    /// The middle of each Notch, on the display it is on.
    pub notches: Vec<(Rect, i32)>,
    /// What the Notch would say, for a display without one: a small picture
    /// that stands on the line.
    pub plate: Option<Arc<Image>>,
}
impl Wear {
    fn same_as(&self, other: &Self) -> bool {
        let plate = match (&self.plate, &other.plate) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        plate
            && self.look == other.look
            && self.motion == other.motion
            && self.notches == other.notches
    }
}
/// What the line tells the shell.
pub enum Told {
    /// Say on the Notch that Sable takes the keys in this window of an app,
    /// and answer with the moment it could be read.
    Takes {
        window: isize,
        app: String,
        said: Sender<Instant>,
    },
    /// The person has them again.
    Ended(Ended),
    /// The line round this window is on its way home.
    Left(isize),
}
type Tell = Arc<dyn Fn(Told) + Send + Sync>;

enum Ask {
    /// Close, and say when it stands. False where it cannot.
    Close(Waits),
    /// What the closed line gave out.
    Pass(Given),
    /// Work without pointer and keys.
    Quiet,
    Ring(Option<(Rect, bool)>),
    /// Run home and be gone.
    Home,
    Wear,
    #[cfg(test)]
    Look(Sender<(State, Pose)>),
    #[cfg(test)]
    Drags(Sender<bool>),
}
/// The pass in the keeping of the line it was given for. Wherever the line
/// ends, and in whatever way, the pass ends with it.
struct Given(Pass);
impl Drop for Given {
    fn drop(&mut self) {
        self.0.end(Ended::Stopped)
    }
}
/// Somebody waits for the line to close. They hear a no wherever this is lost,
/// and only the first answer counts.
struct Waits(Sender<bool>);
impl Drop for Waits {
    fn drop(&mut self) {
        let _ = self.0.send(false);
    }
}
/// The line that is up, and the thread it is on.
struct Up {
    window: isize,
    thread: u32,
    ask: Sender<Ask>,
    join: JoinHandle<()>,
    pass: Option<Pass>,
}
impl Up {
    fn ask(&self, what: Ask) {
        // One that is just starting has no queue to post to yet, and looks
        // for what was asked before it waits.
        if self.ask.send(what).is_ok() {
            unsafe {
                let _ = PostThreadMessageW(self.thread, ASKED, WPARAM(0), LPARAM(0));
            }
        }
    }
}
/// The way to a line round a window. One at a time: Sable has two hands and
/// the person one pair of eyes.
pub struct Line {
    /// Held for a moment and never while anything waits: a stop comes through
    /// here while the line is still closing.
    up: Mutex<Option<Up>>,
    /// Held by the one who takes.
    taking: Mutex<()>,
    /// Tells whoever takes that the line stands, or that it will not.
    closing: Mutex<Option<Sender<bool>>>,
    /// Counts the stops: one that comes while the words are still being read
    /// finds no line to end.
    stops: AtomicU32,
    wear: Arc<Mutex<Wear>>,
    tell: Tell,
}

/// Whether anything of another app's may be worked. The interactive session
/// arms it, and a test may only on a desktop of its own.
fn may() -> bool {
    #[cfg(test)]
    if crate::stage::here() {
        return true;
    }
    hardware::armed()
}
fn held<T>(of: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    of.lock().unwrap_or_else(|e| e.into_inner())
}

impl Line {
    pub fn new(wear: Wear, tell: Tell) -> Self {
        Self {
            up: Mutex::new(None),
            taking: Mutex::new(()),
            closing: Mutex::new(None),
            stops: AtomicU32::new(0),
            wear: Arc::new(Mutex::new(wear)),
            tell,
        }
    }
    /// The line of this window, made where there is none. One round another
    /// window goes at once: a second one would say that Sable is in both.
    fn standing(&self, up: &mut Option<Up>, window: HWND) -> bool {
        let is = window.0 as isize;
        if up
            .as_ref()
            .is_some_and(|u| u.window == is && !u.join.is_finished())
        {
            return true;
        }
        if let Some(old) = up.take() {
            if let Some(pass) = &old.pass {
                pass.end(Ended::Stopped)
            }
            old.ask(Ask::Home);
        }
        let (ask, asked) = channel();
        let (wear, tell) = (self.wear.clone(), self.tell.clone());
        let made = std::thread::Builder::new()
            .name("sable-hold".into())
            .spawn(move || stand(is, wear, tell, asked));
        let Ok(join) = made else { return false };
        // Nothing waits for it here. Where it can show no line it ends, and
        // whoever asked it for something hears that.
        let thread = unsafe { GetThreadId(HANDLE(join.as_raw_handle())) };
        *up = Some(Up {
            window: is,
            thread,
            ask,
            join,
            pass: None,
        });
        true
    }
    /// Sable works in this window through the app's own controls. The
    /// person's pointer and keys are not touched.
    pub fn works(&self, window: HWND) {
        let mut up = held(&self.up);
        if may() && self.standing(&mut up, window) {
            if let Some(up) = up.as_ref() {
                up.ask(Ask::Quiet)
            }
        }
    }
    /// The person is asked something: until they have answered, the keys are
    /// theirs.
    pub fn asks(&self) {
        if let Some(pass) = held(&self.up).as_ref().and_then(|u| u.pass.as_ref()) {
            pass.end(Ended::Asked)
        }
    }
    /// A ring round the control that is worked next, or that is asked about.
    /// In screen pixels.
    // The hands do not say yet where a control is.
    #[allow(dead_code)]
    pub fn ring(&self, control: Option<(Rect, bool)>) {
        if let Some(up) = held(&self.up).as_ref() {
            up.ask(Ask::Ring(control));
        }
    }
    /// The person said stop: nothing more is pressed from here on.
    pub fn stop(&self) {
        self.stops.fetch_add(1, Ordering::SeqCst);
        // A line that is still being made cannot answer by itself.
        if let Some(waits) = held(&self.closing).take() {
            let _ = waits.send(false);
        }
        if let Some(pass) = held(&self.up).as_ref().and_then(|u| u.pass.as_ref()) {
            pass.end(Ended::Stopped)
        }
        self.leave()
    }
    /// There is nothing more to show.
    pub fn leave(&self) {
        if let Some(up) = held(&self.up).as_ref() {
            up.ask(Ask::Home);
        }
    }
    pub fn wear(&self, wear: Wear) {
        let mut now = held(&self.wear);
        if now.same_as(&wear) {
            return;
        }
        *now = wear;
        drop(now);
        if let Some(up) = held(&self.up).as_ref() {
            up.ask(Ask::Wear);
        }
    }
    fn taken(&self, window: HWND, app: &str) -> std::result::Result<Pass, Why> {
        let _one = held(&self.taking);
        let stops = self.stops.load(Ordering::SeqCst);
        let stopped = || self.stops.load(Ordering::SeqCst) != stops;
        // One pass at a time, and the one before is void.
        let old = held(&self.up).as_mut().and_then(|u| u.pass.take());
        if let Some(pass) = old {
            pass.end(Ended::Done)
        }
        // The person reads it before anything moves.
        let (tx, rx) = channel();
        (self.tell)(Told::Takes {
            window: window.0 as isize,
            app: app.to_owned(),
            said: tx,
        });
        let said = rx.recv_timeout(SAID).map_err(|_| Why::Unshown)?;
        let (tx, rx) = channel();
        *held(&self.closing) = Some(tx.clone());
        let thread = {
            let mut up = held(&self.up);
            if stopped() || !self.standing(&mut up, window) {
                return Err(Why::Unshown);
            }
            let up = up.as_ref().ok_or(Why::Unshown)?;
            up.ask(Ask::Close(Waits(tx)));
            up.thread
        };
        let stands = rx.recv_timeout(SHOWN);
        *held(&self.closing) = None;
        if stands != Ok(true) {
            self.leave();
            return Err(Why::Unshown);
        }
        let tell = self.tell.clone();
        let pass = Pass::shown(window, said, move |how| {
            // Maybe in the middle of a key of the person's: post, and no more.
            let how = match how {
                Ended::Touched => 0,
                Ended::Asked => 1,
                Ended::Stopped => 2,
                Ended::Done => 3,
            };
            unsafe {
                let _ = PostThreadMessageW(thread, ENDED, WPARAM(how), LPARAM(0));
            }
            tell(Told::Ended(ended(how)))
        });
        // Should the line have gone in this moment, the pass ends here.
        let given = Given(pass.clone());
        let mut up = held(&self.up);
        match up.as_mut().filter(|u| u.thread == thread && !stopped()) {
            Some(up) => {
                up.ask(Ask::Pass(given));
                up.pass = Some(pass.clone())
            }
            None => drop(given),
        }
        Ok(pass)
    }
}
fn ended(how: usize) -> Ended {
    match how {
        0 => Ended::Touched,
        1 => Ended::Asked,
        2 => Ended::Stopped,
        _ => Ended::Done,
    }
}
impl Hold for Line {
    fn take(&self, window: HWND, app: &str) -> std::result::Result<Pass, Why> {
        if !may() {
            return Err(Why::Unarmed);
        }
        self.taken(window, app)
            .inspect_err(|_| (self.tell)(Told::Ended(Ended::Stopped)))
    }
}
impl Drop for Line {
    fn drop(&mut self) {
        if let Some(up) = held(&self.up).take() {
            if let Some(pass) = &up.pass {
                pass.end(Ended::Stopped)
            }
            // The thread sees that nobody asks any more, and ends.
            drop(up.ask);
            unsafe {
                let _ = PostThreadMessageW(up.thread, ASKED, WPARAM(0), LPARAM(0));
            }
            let _ = up.join.join();
        }
    }
}

// ---- The thread of the line ----

const PLACE: u8 = 1;
const FRONT: u8 = 2;
const DRAGS: u8 = 4;
const DROPS: u8 = 8;
const AWAY: u8 = 16;
/// It is about to be minimized. Windows says so before it is, and may say
/// nothing more once it is.
const SINKS: u8 = 32;
thread_local! {
    /// The window this thread has a line round, and what Windows said of it.
    static ABOUT: Cell<isize> = const { Cell::new(0) };
    static NEWS: Cell<u8> = const { Cell::new(0) };
}
unsafe extern "system" fn on_event(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if hwnd.0 as isize != ABOUT.get() || object != OBJID_WINDOW.0 || child != 0 {
        return;
    }
    let news = match event {
        EVENT_OBJECT_LOCATIONCHANGE | EVENT_OBJECT_SHOW | EVENT_OBJECT_UNCLOAKED => PLACE,
        EVENT_SYSTEM_MINIMIZEEND => {
            NEWS.set(NEWS.get() & !SINKS);
            PLACE
        }
        EVENT_SYSTEM_MINIMIZESTART => SINKS,
        EVENT_SYSTEM_FOREGROUND | EVENT_OBJECT_REORDER => FRONT,
        EVENT_SYSTEM_MOVESIZESTART => DRAGS,
        EVENT_SYSTEM_MOVESIZEEND => DROPS,
        EVENT_OBJECT_DESTROY | EVENT_OBJECT_HIDE | EVENT_OBJECT_CLOAKED => AWAY,
        _ => return,
    };
    NEWS.set(NEWS.get() | news)
}
struct Hook(HWINEVENTHOOK);
impl Hook {
    fn of(from: u32, to: u32, process: u32) -> Option<Self> {
        let flags = WINEVENT_OUTOFCONTEXT;
        let hook = unsafe { SetWinEventHook(from, to, None, Some(on_event), process, 0, flags) };
        (!hook.is_invalid()).then_some(Self(hook))
    }
}
impl Drop for Hook {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWinEvent(self.0);
        }
    }
}

/// Where a window is seen, on which display, and how large that shows
/// things. None while it cannot be seen.
fn sight(window: HWND) -> Option<(Rect, Rect, f32)> {
    unsafe {
        if !IsWindow(Some(window)).as_bool()
            || !IsWindowVisible(window).as_bool()
            || IsIconic(window).as_bool()
        {
            return None;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        if cloaked != 0 {
            return None;
        }
        // Without the borders nobody sees.
        let mut frame = RECT::default();
        let read = DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut frame).cast(),
            size_of::<RECT>() as u32,
        );
        if read.is_err() {
            GetWindowRect(window, &mut frame).ok()?
        }
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(monitor, &mut info).ok().ok()?;
        let (mut x, mut y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        Some((rect_of(frame), rect_of(info.rcMonitor), x as f32 / 96.))
    }
}
pub fn rect_of(r: RECT) -> Rect {
    Rect {
        l: r.left,
        t: r.top,
        r: r.right,
        b: r.bottom,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    /// Nothing is there yet.
    New,
    Quiet,
    /// It sets off at this moment.
    Leads(Instant),
    Closing,
    Closed,
    /// Closed still, and its pass is spent.
    Spent,
    Open,
    Leaving,
}
struct Standing {
    window: HWND,
    sheet: Sheet,
    wear: Arc<Mutex<Wear>>,
    tell: Tell,
    /// The shell knows that it is on its way home.
    left: bool,
    /// It is open because the person is asked something.
    asks: bool,
    _hooks: [Hook; 2],
    state: State,
    since: Instant,
    pass: Option<Given>,
    waits: Option<Waits>,
    /// It went by fading, and is as it was under that.
    faded: bool,
    /// The window cannot be seen, and neither can the line.
    hidden: bool,
    /// The window is being dragged, or was until then.
    drag: Option<Option<Instant>>,
}
impl Drop for Standing {
    fn drop(&mut self) {
        self.tell_left()
    }
}
impl Standing {
    fn new(window: HWND, wear: Arc<Mutex<Wear>>, tell: Tell) -> Option<Self> {
        let now = held(&wear).clone();
        let plan = Self::plan(window, &now)?;
        ABOUT.set(window.0 as isize);
        NEWS.set(0);
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
        let hooks = [
            Hook::of(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, process)?,
            Hook::of(EVENT_OBJECT_DESTROY, EVENT_OBJECT_UNCLOAKED, process)?,
        ];
        Some(Self {
            window,
            sheet: Sheet::new(plan, now.look).ok()?,
            wear,
            tell,
            left: false,
            asks: false,
            _hooks: hooks,
            state: State::New,
            since: Instant::now(),
            pass: None,
            waits: None,
            faded: false,
            hidden: false,
            drag: None,
        })
    }
    fn plan(window: HWND, wear: &Wear) -> Option<Plan> {
        let (frame, display, s) = sight(window)?;
        let notch = wear.notches.iter().find(|n| n.0 == display);
        let notch = notch.map_or((display.l + display.r) / 2, |n| n.1);
        Plan::window(frame, display, notch, s, &wear.look)
    }
    fn tell_left(&mut self) {
        if !std::mem::replace(&mut self.left, true) {
            (self.tell)(Told::Left(self.window.0 as isize))
        }
    }
    fn motion(&self) -> Motion {
        held(&self.wear).motion
    }
    /// The window that has the keyboard is this one.
    fn front(&self) -> bool {
        unsafe { GetAncestor(GetForegroundWindow(), GA_ROOT) == self.window }
    }
    fn seat(&self) {
        // Sable is about to bring it forward. Until then the line says where.
        let takes = matches!(
            self.state,
            State::Leads(_) | State::Closing | State::Closed | State::Spent
        );
        self.sheet.seat(self.window, takes && !self.front())
    }
    fn to(&mut self, state: State) {
        self.state = state;
        self.since = Instant::now()
    }
    /// Take a form, in the motion that is worn.
    fn form(&mut self, to: Pose, long: Duration, curve: Curve) {
        let from_nothing = self.sheet.pose() == GONE;
        let _ = match self.motion() {
            Motion::Full => self.sheet.go(to, long, curve),
            Motion::Balanced if to == GONE => return self.fade_out(),
            Motion::Balanced => self.sheet.go(to, Duration::ZERO, curve).and_then(|_| {
                let from = if from_nothing { 0. } else { 0.35 };
                self.sheet.fade(from, 1., FADE)
            }),
            Motion::Reduced => self.sheet.go(to, Duration::ZERO, curve),
        };
    }
    fn fade_out(&mut self) {
        let _ = self.sheet.fade(1., 0., FADE);
        self.faded = true
    }
    /// It is wanted again while it was on its way out.
    fn again(&mut self) {
        self.left = false;
        if std::mem::take(&mut self.faded) {
            let _ = self.sheet.go(GONE, Duration::ZERO, Curve::Soft);
            let _ = self.sheet.fade(1., 1., Duration::ZERO);
        }
        if std::mem::take(&mut self.asks) {
            self.follow()
        }
    }
    /// The form it was given is there.
    fn stands(&self) -> bool {
        let fades = self.motion() == Motion::Balanced && self.since.elapsed() < FADE;
        self.sheet.stands() && !fades
    }
    fn end(&mut self, how: Ended) {
        if let Some(pass) = self.pass.take() {
            pass.0.end(how)
        }
        self.waits = None
    }

    fn asked(&mut self, ask: Ask) {
        match ask {
            Ask::Quiet if self.state == State::Quiet => self.since = Instant::now(),
            Ask::Quiet => {
                if matches!(self.state, State::New | State::Leaving | State::Open) {
                    self.again();
                    self.to(State::Quiet);
                    self.form(Pose::Stroke(1.), STROKE, Curve::Out);
                    self.seat();
                    self.sheet.show(!self.hidden)
                }
            }
            Ask::Close(waits) => {
                self.end(Ended::Done);
                self.again();
                self.waits = Some(waits);
                let there = self.sheet.pose() == CLOSED;
                let lead = match self.motion() {
                    Motion::Full if !there => LEAD,
                    _ => Duration::ZERO,
                };
                self.to(State::Leads(Instant::now() + lead));
                let wear = held(&self.wear).clone();
                self.plate(&wear);
                self.seat();
                self.sheet.show(!self.hidden)
            }
            Ask::Pass(pass) => {
                if self.state == State::Closed && !self.hidden {
                    self.pass = Some(pass)
                }
            }
            Ask::Ring(at) => {
                let long = match self.motion() {
                    Motion::Reduced => Duration::ZERO,
                    _ => RING,
                };
                let wear = held(&self.wear).clone();
                let plan = at.and_then(|(at, asks)| {
                    let (_, display, s) = sight(self.window)?;
                    Some((Plan::control(at, display, s, &wear.look)?, asks))
                });
                let asks = plan.is_some_and(|p| p.1);
                let _ = self.sheet.ring(plan.map(|p| p.0), asks, long);
                self.seat();
                self.sheet.show(!self.hidden)
            }
            Ask::Home => self.leave(),
            Ask::Wear => self.follow(),
            #[cfg(test)]
            Ask::Look(to) => {
                let _ = to.send((self.state, self.sheet.pose()));
            }
            #[cfg(test)]
            Ask::Drags(to) => {
                let _ = to.send(self.drag.is_some());
            }
        }
    }
    fn leave(&mut self) {
        self.end(Ended::Stopped);
        if self.state != State::Leaving {
            self.to(State::Leaving);
            self.tell_left();
            let _ = self.sheet.ring(None, false, RING);
            let _ = self.sheet.plate(None, &Rect::default());
            // An open line has let go already: it goes where it is.
            if self.sheet.pose() == OPEN {
                self.fade_out()
            } else {
                self.form(GONE, HOME, Curve::Soft)
            }
        }
    }
    /// The pass is over. That was so before anything here was drawn.
    fn ended(&mut self, how: Ended) {
        self.pass = None;
        match how {
            Ended::Touched | Ended::Asked => {
                self.to(State::Open);
                let _ = self.sheet.ring(None, false, RING);
                if how == Ended::Asked {
                    self.asks = true;
                    self.follow()
                }
                self.form(OPEN, HANDS, Curve::Out)
            }
            Ended::Done if self.state == State::Closed => self.to(State::Spent),
            Ended::Stopped | Ended::Done => self.leave(),
        }
    }
    /// The window is somewhere else, or as it was with another look.
    fn follow(&mut self) {
        let wear = held(&self.wear).clone();
        match Self::plan(self.window, &wear) {
            Some(plan) => {
                let look = match self.asks {
                    true => wear.look.asking(),
                    false => wear.look,
                };
                let _ = self.sheet.place(plan, look);
                self.plate(&wear);
                if self.hidden {
                    self.hidden = false;
                    self.sheet.show(true)
                }
                self.seat()
            }
            None => self.away(),
        }
    }
    fn plate(&mut self, wear: &Wear) {
        // It is only there with the closed line or the open one: words about
        // the keys.
        let speaks = !matches!(self.state, State::New | State::Quiet | State::Leaving);
        let image = wear.plate.as_ref().filter(|_| speaks);
        if let Some((_, display, _)) = sight(self.window) {
            if self.sheet.plate(image, &display).unwrap_or(false) {
                self.seat();
                self.sheet.show(!self.hidden)
            }
        }
    }
    /// Nobody can see the window, so Sable has no business in it.
    fn away(&mut self) {
        self.end(Ended::Stopped);
        self.hidden = true;
        self.sheet.show(false)
    }
    fn news(&mut self, news: u8) {
        if news & SINKS != 0 || news & AWAY != 0 && sight(self.window).is_none() {
            return self.away();
        }
        if news & DRAGS != 0 {
            // A line that lags behind would look as if it came off.
            let _ = self.sheet.fade(1., 0., DRAG);
            self.drag = Some(None)
        }
        if news & DROPS != 0 && self.drag.is_some() {
            self.drag = Some(Some(Instant::now() + FADE))
        }
        if news & PLACE != 0 {
            self.follow()
        } else if news & FRONT != 0 {
            self.seat()
        }
    }
    /// It is closed, whole, and where the window is.
    fn stands_closed(&self) -> bool {
        let wear = held(&self.wear).clone();
        !self.hidden
            && self.drag.is_none()
            && self.sheet.pose() == CLOSED
            && Self::plan(self.window, &wear) == Some(self.sheet.plan)
            && self.sheet.settled()
            && self.sheet.seen()
    }
    /// What the time does. False once there is nothing left to show.
    fn tick(&mut self) -> bool {
        self.sheet.sweep();
        if let Some(Some(at)) = self.drag {
            if Instant::now() >= at {
                self.drag = None;
                self.follow();
                let _ = self.sheet.fade(0., 1., FADE);
            }
        }
        match self.state {
            State::Leads(at) if Instant::now() >= at => {
                self.to(State::Closing);
                // From its corners it only has to meet in the middle, and
                // after the step before it stands there still.
                match self.sheet.pose() {
                    CLOSED => {}
                    OPEN => self.form(CLOSED, HANDS, Curve::Out),
                    _ => self.form(CLOSED, ROUND, Curve::Out),
                }
            }
            State::Closing if self.stands() => {
                let stands = self.stands_closed();
                self.to(if stands {
                    State::Closed
                } else {
                    State::Leaving
                });
                if let Some(waits) = self.waits.take() {
                    let _ = waits.0.send(stands);
                }
                if !stands {
                    self.sheet.show(false);
                    return false;
                }
            }
            State::Closed | State::Quiet if self.since.elapsed() >= LONGEST => self.leave(),
            State::Spent if self.since.elapsed() >= NEXT => self.leave(),
            State::Open if self.since.elapsed() >= YOURS => self.leave(),
            State::Leaving if self.stands() && self.since.elapsed() >= FADE => {
                return false;
            }
            _ => {}
        }
        true
    }
    fn due(&self) -> Duration {
        let left = |long: Duration| long.saturating_sub(self.since.elapsed());
        let state = match self.state {
            State::Leads(at) => at.saturating_duration_since(Instant::now()),
            // It moves in the compositor. Only its end is waited for.
            State::Closing | State::Leaving => self.sheet.left().max(left(FADE)),
            State::Closed | State::Quiet => left(LONGEST),
            State::Spent => left(NEXT),
            State::Open => left(YOURS),
            State::New => LONGEST,
        };
        let drag = self.drag.flatten();
        let drag = drag.map(|at| at.saturating_duration_since(Instant::now()));
        [drag, self.sheet.sweeps()]
            .into_iter()
            .flatten()
            .fold(state, Duration::min)
    }
}

fn stand(window: isize, wear: Arc<Mutex<Wear>>, tell: Tell, asked: Receiver<Ask>) {
    let window = HWND(window as _);
    unsafe {
        let mut message = MSG::default();
        // Makes the queue the others post to.
        let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
        let Some(mut it) = Standing::new(window, wear, tell) else {
            return;
        };
        let mut first = true;
        loop {
            if !std::mem::take(&mut first) {
                let wait = it.due().as_millis() as u32 + 1;
                MsgWaitForMultipleObjectsEx(None, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            }
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                match message.message {
                    ENDED if message.hwnd.is_invalid() => it.ended(ended(message.wParam.0)),
                    WM_QUIT => return,
                    _ => {
                        DispatchMessageW(&message);
                    }
                }
            }
            loop {
                match asked.try_recv() {
                    Ok(ask) => it.asked(ask),
                    Err(TryRecvError::Empty) => break,
                    // Nobody is left who could end it.
                    Err(TryRecvError::Disconnected) => {
                        it.end(Ended::Stopped);
                        return;
                    }
                }
            }
            match NEWS.take() {
                0 => {}
                news => it.news(news),
            }
            if !it.tick() {
                it.end(Ended::Stopped);
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests;
