//! `sable.exe --files`: every window of Sable Files, in one process of their
//! own. A fault here ends no Dock and no Notch, and no file is changed here.
//!
//! One thread owns the windows and draws them. It asks nothing of the file
//! system or the shell, ever: whatever may wait is asked by a worker, which
//! leaves its answer in the inbox and rings [`frame::NEWS`]. At rest the
//! thread sleeps until Windows or a worker has something to say.
use super::{
    files::{
        ask::{self, Ask},
        choices, leaving, open,
        ready::Keeper,
        serve::Serving,
        show,
    },
    glass::{Backdrop, Glass, Inside},
    *,
};
use ::files::{words, Choices, Files, Pin, Shared, Skin, Spot, Tab, Want, Whole};
use platform_win::listing::{
    self, Home, Moment, Opened, Place, Trouble, TypesWatch, Watch, Whereabouts,
};
use render::chain::{Card, Composer, Engine, Screen};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    sync::{mpsc, Arc},
    time::Instant,
};

mod events;
mod frame;
mod hear;
mod icons;
mod ime;
mod input;
mod kept;
#[cfg(test)]
mod lab;
pub mod looks;
mod menu;
mod moving;
mod outside;
mod pictures;
mod session;
mod spoken;
#[cfg(test)]
pub mod stage;
#[cfg(test)]
mod tests;
mod turns;
#[cfg(test)]
mod weigh;
mod work;
/// For the Notch, which asks what is in front.
#[cfg(not(test))]
pub use frame::CLASS;
use hear::{News, Watched};
pub use input::order_of_dates;
use kept::Kept;
use outside::Asked;
pub(crate) use session::forget_session;
use session::Session;
use turns::Turns;
use work::Work;

/// A folder has this long before its window opens without it.
const PATIENCE: f64 = 0.15;
/// Once nobody has done anything for this long, what the next menu needs is
/// made ready.
const QUIET: f64 = 0.5;
/// After this long without a touch everything that can be let go is.
const REST: f64 = 30.;
/// This long after the last picture the device gives back what it keeps for
/// the next one: some five MiB for every window. That one takes a fifth of a
/// millisecond longer then.
const DRAWN: f64 = 1.;
/// The process ends this long after its last window. Until then the next one
/// opens in a fraction of the time. While folders open in Sable it stays.
const LINGER: f64 = 60.;
/// Types of files that lie in most people's folders. Windows takes some ten
/// milliseconds to find the icon of one for the first time.
const COMMON: [&str; 16] = [
    "txt", "pdf", "png", "jpg", "zip", "docx", "xlsx", "pptx", "mp3", "mp4", "html", "json", "csv",
    "md", "gif", "ini",
];
/// Windows is asked for the pinned folders and the drives no more often than
/// this.
const AGAIN: f64 = 2.;
/// What is left of the time somebody outside waits when a window is shown
/// without its folder. Then the folder may still come, and the window does.
const LAST_CALL: f64 = 0.04;

/// How a worker reaches the windows.
#[derive(Clone)]
struct Post {
    inbox: mpsc::Sender<News>,
    hub: isize,
}
impl Post {
    /// The inbox of this thread, which is to own the windows.
    fn new() -> Result<(Self, mpsc::Receiver<News>)> {
        let (inbox, news) = mpsc::channel();
        let hub = frame::hub()?.0 as isize;
        Ok((Self { inbox, hub }, news))
    }
    fn send(&self, news: News) {
        if self.inbox.send(news).is_ok() {
            unsafe {
                let _ = PostMessageW(Some(HWND(self.hub as _)), frame::NEWS, WPARAM(0), LPARAM(0));
            }
        }
    }
}

/// One window.
struct Win {
    hwnd: HWND,
    screen: Screen,
    files: Files,
    glass: Option<Inside>,
    dirty: bool,
    /// Something in it is on its way, so the next picture is due at once.
    moving: bool,
    /// When it was last drawn, and how long its display shows a picture.
    drawn: f64,
    period: f64,
    /// It is not shown yet, and is at this moment, folder or not.
    waits: Option<f64>,
    /// Who waits for it outside until then: one, or several for the same
    /// folder.
    asked: Vec<Arc<Asked>>,
    /// It was opened from here, so it comes whether they still wait or not.
    own: bool,
    /// When somebody last turned to it.
    used: f64,
    /// The one errand it was opened for, until somebody uses it.
    errand: Option<u128>,
    /// What Windows calls it: in the taskbar, and where windows are switched.
    title: String,
    /// When it looks different although nothing happens.
    wakes: Option<f64>,
    /// When screen readers hear what changed, and what they were told last.
    tells: Option<f64>,
    heard: spoken::Heard,
    /// It takes what is dragged over it.
    door: Option<platform_win::exchange::Door>,
    /// When each picture was begun and done, for the lab.
    #[cfg(test)]
    log: Vec<(f64, f64)>,
}
impl Win {
    /// Changing the active tab would commit a half-written name or discard a
    /// batch rename. A request from outside must also stay on this desktop.
    fn can_receive(&self) -> bool {
        self.files.accepts_folder() && !frame::is_elsewhere(self.hwnd)
    }
    /// Somebody outside waits for it, and only for so long.
    fn waits_for(&mut self, asked: Arc<Asked>) {
        let left = asked.by.saturating_duration_since(Instant::now());
        let last = now() + (left.as_secs_f64() - LAST_CALL).max(0.);
        self.waits = self.waits.map(|t| t.min(last));
        self.asked.push(asked)
    }
}
/// What it means when something this thread sleeps on wakes it.
#[derive(Clone, Copy)]
enum Bell {
    /// The next picture of a window is due.
    Draw(HWND),
    /// The Sable that keeps this process has ended, or keeps it no longer.
    Loose,
    /// Everybody should leave.
    Leave,
}
/// Every window of the process.
struct Manager {
    renderer: Rc<Renderer>,
    engine: Engine,
    composer: Composer,
    windows: Vec<Win>,
    turns: Turns,
    glass: Option<Glass>,
    news: mpsc::Receiver<News>,
    post: Post,
    work: Work,
    shared: Rc<RefCell<Shared>>,
    prefs: Preferences,
    skin: Skin,
    backdrop: Option<Backdrop>,
    motion: bool,
    kept: Kept,
    /// The last window that was closed, also while the process stays ready.
    session: Option<Arc<Session>>,
    /// What the user has chosen for every window, as all of them have it.
    chosen: Choices,
    /// The letters of the drives that are left alone.
    apart: Vec<char>,
    /// When Windows was last asked for the pinned folders and the drives, and
    /// whether there was no window for a while since.
    looked: f64,
    stale: bool,
    watched: Vec<Watched>,
    /// Hears when Sable's settings change.
    settings: Option<Watch>,
    /// Hears when a type of file gets another icon.
    types: Option<TypesWatch>,
    /// When something was last pressed, moved or scrolled.
    touched: f64,
    rested: bool,
    /// When the last picture was drawn, until the device has given back what
    /// it kept.
    drew: Option<f64>,
    /// Windows moves a window in a loop of its own, so ours stands still.
    looping: bool,
    /// Wakes this thread between two pictures, to the half millisecond.
    clock: Process,
    /// The menu of a right click, and what it needs.
    menus: menu::Menus,
    /// Changes to files. None in a test that makes none.
    moving: Option<moving::Moving>,
    /// What this thread needs to take what is dragged over a window. After
    /// the windows, for they go first.
    ole: Option<platform_win::exchange::Ole>,
    /// The window of the program that was gone to last.
    #[cfg(test)]
    went_to: Option<HWND>,
    /// When the last window was closed.
    empty: Option<f64>,
    /// Where others ask for a window. None in a test, and in a process that
    /// could not have the name.
    serving: Option<Serving>,
    /// The Sable that keeps this process, if there is one.
    keeper: Option<Keeper>,
    /// Set by Setup while everybody should leave.
    leaving: Option<Process>,
    /// How a window is shown. A test never takes the keyboard.
    show: SHOW_WINDOW_CMD,
}
thread_local! {
    static MANAGER: RefCell<Option<Manager>> = const { RefCell::new(None) };
}
/// Do something with the windows, unless that is being done already.
fn manager<T>(f: impl FnOnce(&mut Manager) -> T) -> Option<T> {
    MANAGER.with(|m| Some(f(m.try_borrow_mut().ok()?.as_mut()?)))
}
/// What went right, with a word about what did not.
fn said<T>(what: Result<T>) -> Option<T> {
    what.inspect_err(|e| eprintln!("Files: {e}")).ok()
}

/// The folder or the place that is asked for, and what is chosen in it.
/// Win+E, and Files without a folder, lead to where the user wants to start.
fn leads_to(ask: &Ask, start: Place) -> (PathBuf, Vec<std::ffi::OsString>) {
    let place = match ask {
        Ask::Folder(folder) => return (folder.clone(), vec![]),
        Ask::Select { folder, names } => return (folder.clone(), names.clone()),
        Ask::Home => start,
        Ask::Place(ask::Place::ThisPc) => Place::Pc,
        Ask::Place(ask::Place::Bin) => Place::Bin,
    };
    (place.path(), vec![])
}
/// What is read before there is a window.
#[derive(Default)]
struct Begin {
    prefs: Option<Preferences>,
    kept: Kept,
    session: Option<Session>,
    choices: Choices,
    apart: Vec<char>,
    profile: Option<PathBuf>,
}
impl Begin {
    fn read(data: Option<&Path>) -> Self {
        let (choices, found) = data.map(choices::read).unwrap_or_default();
        Self {
            prefs: data.and_then(work::settings),
            kept: data.map(Kept::read).unwrap_or_default(),
            session: data.and_then(|d| Session::read(d, choices.restore, found)),
            choices,
            apart: platform_win::apart::now(),
            profile: Home::Profile.path(),
        }
    }
}
impl Manager {
    /// `data` is Sable's own folder. A test has none, or one of its own.
    fn new(data: Option<PathBuf>, (post, news): (Post, mpsc::Receiver<News>)) -> Result<Self> {
        // The device of the first picture is made while the rest is read.
        let card = std::thread::spawn(|| Card::new(true));
        let own = data.clone();
        let begin = std::thread::spawn(move || Begin::read(own.as_deref()));
        let mut work = Work::new(post.clone(), data);
        work.places();
        // A window of just Home or This PC may never read a folder.
        work.watch_settings();
        let renderer = Rc::new(Renderer::new()?);
        let begin = begin.join().unwrap_or_default();
        work.held = begin.kept.held;
        let mut shared = Shared {
            profile: begin.profile,
            ..Default::default()
        };
        shared.choose(begin.choices);
        begin.kept.share(&mut shared);
        let card = card
            .join()
            .map_err(|_| windows::core::Error::from(E_FAIL))??;
        let prefs = begin.prefs.unwrap_or_default();
        let mut manager = Self {
            engine: Engine::new(&renderer, card)?,
            composer: Composer::new()?,
            renderer,
            windows: vec![],
            turns: Turns::default(),
            glass: None,
            news,
            post,
            work,
            shared: Rc::new(RefCell::new(shared)),
            skin: Skin::of(prefs.look(SurfaceId::Search), false, &prefs, None),
            backdrop: None,
            motion: true,
            menus: menu::Menus::new(&prefs),
            prefs,
            kept: begin.kept,
            session: begin.session.map(Arc::new),
            chosen: begin.choices,
            apart: begin.apart,
            looked: now(),
            stale: false,
            watched: vec![],
            settings: None,
            types: None,
            touched: now(),
            rested: false,
            drew: None,
            looping: false,
            clock: Process(unsafe {
                CreateWaitableTimerExW(
                    None,
                    None,
                    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                    TIMER_ALL_ACCESS.0,
                )?
            }),
            moving: None,
            ole: None,
            #[cfg(test)]
            went_to: None,
            // Until the first window it is as after the last.
            empty: Some(now()),
            serving: None,
            keeper: None,
            leaving: None,
            show: SW_SHOWNORMAL,
        };
        manager.dress(ContrastTheme::current());
        Ok(manager)
    }
    /// Take the look from Sable's settings and from Windows.
    fn dress(&mut self, theme: Option<ContrastTheme>) {
        let prefs = &self.prefs;
        // A test says itself how large text is, whatever is set on this PC.
        if !cfg!(test) {
            frame::set_text_size(settings::text_size())
        }
        self.motion = !prefs.effective_motion_reduction(reduced_motion());
        set_corners(prefs.corner_style);
        self.renderer.set_icon_accent(prefs.accent);
        self.renderer.set_pattern(prefs.print_pattern);
        self.renderer.set_theme(theme);
        let mut look = prefs.look(SurfaceId::Search);
        let opaque = prefs.effective_transparency_reduction(settings::reduced_transparency());
        if opaque && look.material.is_glass() {
            look.material = Material::Graphite
        }
        if !look.material.is_glass() || theme.is_some() {
            self.glass = None
        } else if self.glass.is_none() {
            self.glass = said(Glass::new())
        }
        self.skin = Skin::of(look, self.glass.is_some(), prefs, theme);
        let p = self.skin.body;
        // The menu may be of glass where the window is not.
        let clear = self.glass.is_some() && look.material.is_glass();
        self.backdrop = clear.then(|| Backdrop {
            saturation: look.saturation(),
            blur: look.extra_blur(),
            dim: p.dim,
            tone: p.tone,
            lens: 0.,
        });
        let mut shared = self.shared.borrow_mut();
        shared.saved_filters.clone_from(&prefs.files_filters);
        (shared.day_first, shared.whole_day) = input::order_of_dates();
        drop(shared);
        self.dress_menu(theme, opaque);
        for i in 0..self.windows.len() {
            self.dress_window(i)
        }
    }
    fn dress_window(&mut self, i: usize) {
        let w = &mut self.windows[i];
        w.dirty = true;
        w.files.motion = self.motion;
        // What it stands on may be printed or lit in another way now.
        w.screen.trim();
        frame::dark(w.hwnd, !self.skin.body.light);
        let (Some(glass), Some(backdrop)) = (&self.glass, self.backdrop) else {
            w.glass = None;
            return;
        };
        if w.glass.is_none() {
            w.glass = said(glass.inside(w.hwnd))
        }
        if let Some(inside) = &mut w.glass {
            said(glass.fill(inside, backdrop));
        }
    }

    /// Open a window for what someone wants to see.
    fn ask(&mut self, ask: Ask) -> Result<HWND> {
        let hwnd = self.open(ask)?;
        self.reveal_pages();
        Ok(hwnd)
    }
    /// The same, and it is shown later.
    fn open(&mut self, ask: Ask) -> Result<HWND> {
        // A second Win+E can arrive before the first folder has loaded.
        // Only the invisible warm-up window has no user waiting for it.
        let first = !self
            .windows
            .iter()
            .any(|w| w.waits.is_none() || w.own || !w.asked.is_empty());
        let hwnd = self.window(None, self.kept.size, None)?;
        if let Some(i) = self.at(hwnd) {
            let files = &mut self.windows[i].files;
            let session = self
                .session
                .as_ref()
                .filter(|_| first && self.chosen.restore && ask == Ask::Home);
            if !session.is_some_and(|s| s.restore(files, &self.apart)) {
                let (folder, names) = leads_to(&ask, self.chosen.start);
                files.show(&folder, names)
            }
        }
        self.serve(hwnd);
        Ok(hwnd)
    }
    /// Show the windows that open with a page. Nothing is read for one, but
    /// it is not shown before there is something on it.
    fn reveal_pages(&mut self) {
        let shared = self.shared.borrow();
        if shared.pins.is_empty() || shared.drives.is_empty() {
            return;
        }
        drop(shared);
        // From the last to the first, for one that comes too late is gone.
        for i in (0..self.windows.len()).rev() {
            let w = &self.windows[i];
            if w.waits.is_some() && w.files.pane().page.is_some() {
                self.reveal(i);
            }
        }
    }
    /// A page came up: see what is new. Whoever goes to and fro asks once.
    fn look(&mut self) {
        if now() - self.looked > AGAIN {
            self.looked = now();
            self.work.places()
        }
    }
    /// Go once through all that the first window needs, with one that nobody
    /// ever sees. What Windows loads and compiles for it is there then when
    /// somebody wants to see a folder.
    fn warm_up(&mut self, folder: PathBuf) -> Result<()> {
        let hwnd = self.ask(Ask::Folder(folder))?;
        if let Some(i) = self.at(hwnd) {
            // It is drawn like every other, and goes instead of being shown.
            let w = &mut self.windows[i];
            w.own = false;
            self.work.icons.learn(&COMMON, w.files.icon_px())
        }
        Ok(())
    }
    /// Somebody outside wants to see something, and waits for it. A window
    /// that shows it already comes to the front, as Windows does it for a
    /// folder that is opened a second time. If the user wants tabs, one that
    /// shows something else gets a new one.
    fn asked(&mut self, ask: Ask, asked: Arc<Asked>) {
        if asked.is_over() {
            return;
        }
        if self.is_leaving() {
            return asked.refuse();
        }
        let (folder, names) = leads_to(&ask, self.chosen.start);
        // Win+E opens one more each time, as it always has.
        let there = (ask != Ask::Home).then(|| self.showing(&folder)).flatten();
        let used = || self.chosen.tabs.then(|| self.used_last()).flatten();
        let Some(i) = there.or_else(used) else {
            let made = said(self.open(ask)).and_then(|hwnd| self.at(hwnd));
            let Some(w) = made.map(|i| &mut self.windows[i]) else {
                return asked.refuse();
            };
            (w.own, w.errand) = (false, Some(asked.number));
            w.waits_for(asked);
            return self.reveal_pages();
        };
        let w = &mut self.windows[i];
        let hwnd = w.hwnd;
        if w.waits.is_none() && !asked.may_show(hwnd) {
            return;
        }
        w.errand = None;
        w.files.now = now();
        w.dirty = true;
        if there.is_some() {
            w.files.point_out(&folder, names);
        } else {
            w.files.open_tab_with(&folder, names, false)
        }
        if w.waits.is_some() {
            w.waits_for(asked)
        } else {
            self.touched = now();
            if self.show == SW_SHOWNORMAL {
                frame::to_front(hwnd)
            }
            asked.is_shown();
        }
        self.serve(hwnd)
    }
    /// The window that shows a folder in one of its tabs: rather the one in
    /// use, and rather in the tab that is in sight.
    fn showing(&self, folder: &Path) -> Option<usize> {
        let open = |w: &Win| w.files.shows(folder).filter(|_| w.can_receive());
        let all = self.windows.iter().enumerate();
        let best = all.filter_map(|(i, w)| Some((open(w)?, w.files.active, i)));
        best.max().map(|(_, _, i)| i)
    }
    /// The window somebody used last, for one more tab. One on another
    /// desktop of Windows would take them away from where they are.
    fn used_last(&self) -> Option<usize> {
        let all = self.windows.iter().enumerate();
        let for_somebody = |w: &Win| w.waits.is_none() || w.own || !w.asked.is_empty();
        let here = all.filter(|(_, w)| for_somebody(w) && w.can_receive());
        here.max_by(|a, b| a.1.used.total_cmp(&b.1.used))
            .map(|(i, _)| i)
    }
    /// A window that is not shown yet, with a tab that was in another or an
    /// empty one.
    fn window(
        &mut self,
        tab: Option<Tab>,
        size: (f32, f32),
        at: Option<(i32, i32)>,
    ) -> Result<HWND> {
        let from = self.windows.last();
        let hwnd = frame::window(size, from.map(|w| w.hwnd), at)?;
        let (shared, r) = (self.shared.clone(), self.renderer.clone());
        let mut files = match tab {
            Some(tab) => Files::with(shared, r, tab),
            None => Files::new(shared, r),
        };
        match from {
            Some(w) => {
                files.folded = w.files.folded;
                files.turns = w.files.turns.clone();
                (files.beside.on, files.beside.width) = (w.files.beside.on, w.files.beside.width)
            }
            None => self.kept.dress(&mut files),
        }
        files.row = self.chosen.row;
        let (pixels, scale) = (frame::size(hwnd), frame::scale(hwnd));
        files.scale = scale;
        files.size = (pixels.0 as f32 / scale, pixels.1 as f32 / scale);
        files.now = now();
        files.lay();
        // Drives may have come and gone while nobody here would have heard.
        self.stale |= self.empty.take().is_some_and(|e| now() - e > AGAIN);
        self.touched = now();
        self.rested = false;
        self.windows.push(Win {
            screen: Screen::new(&self.composer, &self.engine, hwnd, pixels, scale)?,
            files,
            hwnd,
            glass: None,
            dirty: true,
            moving: false,
            drawn: 0.,
            period: frame::period(hwnd),
            waits: Some(now() + PATIENCE),
            asked: vec![],
            own: true,
            used: now(),
            errand: None,
            title: String::new(),
            wakes: None,
            tells: None,
            heard: Default::default(),
            door: None,
            #[cfg(test)]
            log: vec![],
        });
        self.dress_window(self.windows.len() - 1);
        Ok(hwnd)
    }
    fn at(&self, hwnd: HWND) -> Option<usize> {
        self.windows.iter().position(|w| w.hwnd == hwnd)
    }
    /// Draw a window that was not shown yet, and show it. False when it came
    /// too late for whoever asked: it is gone, and was never seen.
    fn reveal(&mut self, i: usize) -> bool {
        if self.windows[i].waits.take().is_none() {
            return true;
        }
        said(self.draw(i));
        let w = &mut self.windows[i];
        let (hwnd, own) = (w.hwnd, w.own);
        let mut asked = std::mem::take(&mut w.asked);
        if self.is_leaving() {
            // It would be closed again right away, and whoever asked would
            // have been told that the folder is open.
            asked.iter().for_each(|a| a.refuse())
        }
        asked.retain(|a| a.may_show(hwnd));
        if !own && asked.is_empty() {
            self.let_go(i);
            return false;
        }
        let first = self.windows.len() == 1;
        let how = if first && self.kept.maximized && self.show == SW_SHOWNORMAL {
            SW_SHOWMAXIMIZED
        } else {
            self.show
        };
        unsafe {
            let _ = ShowWindow(hwnd, how);
        }
        show::came(&self.windows[i].title);
        if !asked.is_empty() && self.show == SW_SHOWNORMAL {
            frame::to_front(hwnd)
        }
        // Showing it can take long on a busy PC. Whoever has gone on by now
        // has the folder elsewhere.
        asked.retain(|a| a.is_shown());
        if !own && asked.is_empty() {
            self.let_go(i);
            return false;
        }
        self.open_door(i);
        if let Some(moving) = &mut self.moving {
            moving.clip.listen(true)
        }
        // What nobody has answered in the last one comes back in this.
        self.show_asks();
        self.line_up(false);
        true
    }
    fn draw(&mut self, i: usize) -> Result<()> {
        let w = &mut self.windows[i];
        let at = now();
        w.dirty = false;
        w.files.now = at;
        let title = w.files.title(w.files.tab);
        if title != w.title {
            frame::set_title(w.hwnd, &title);
            w.title = title
        }
        if frame::minimized(w.hwnd) {
            w.moving = false;
            self.hide_pictures(i);
            return Ok(());
        }
        let (pixels, scale) = (frame::size(w.hwnd), frame::scale(w.hwnd));
        let f = &mut w.files;
        f.scale = scale;
        f.size = (pixels.0 as f32 / scale, pixels.1 as f32 / scale);
        f.today = Moment::now();
        f.maximized = frame::maximized(w.hwnd);
        // What begins to move has moved by one refresh in its first picture.
        let dt = if w.moving { at - w.drawn } else { w.period };
        w.moving = f.step(dt.clamp(0., 0.05));
        w.drawn = at;
        f.lay();
        for (file, image) in self.work.pictures.there(&f.pictureless(false)) {
            f.picture(&file, &image, true);
        }
        w.wakes = f.wake_at();
        let px = |u: f32| (u * scale).round() as i32;
        let zones = frame::Zones {
            height: px(::files::TITLE),
            tabs: px(f.layout.tabs),
            buttons: px(f.layout.captions),
            button: px(::files::CAPTION),
        };
        frame::set_zones(w.hwnd, scale, zones);
        frame::set_caret(w.hwnd, f.caret_at().map(|(x, y)| (px(x), px(y))));
        let (tools, skin) = ((&*self.renderer, &self.engine, &self.composer), self.skin);
        let drawn = w.screen.frame(tools, pixels, scale, |c| f.draw(c, &skin));
        // Behind the one in use it stays as it is, most often for long, and
        // needs nothing for a next picture.
        if !f.active && !w.moving && f.over.is_none() {
            w.screen.trim()
        }
        #[cfg(test)]
        w.log.push((at, now()));
        self.turns.drawn(w.hwnd, at);
        self.drew = Some(at);
        self.find_icons();
        self.drawn_for_access(i);
        let f = &self.windows[i].files;
        if f.is_looked_into() || f.is_dragged_over() || f.has_wants() {
            // A page of it came into sight, or it has other room. Or a folder
            // has opened under what is dragged. Or the keys have rested, and
            // other words are looked for.
            self.serve(self.windows[i].hwnd)
        }
        if drawn.is_err() && self.engine.lost() {
            return self.start_over();
        }
        drawn
    }
    /// Ask for the icons that are in sight and not there.
    fn find_icons(&self) {
        let (mut own, mut kinds) = (vec![], vec![]);
        for w in &self.windows {
            let (o, k) = w.files.missing();
            own.extend(o);
            kinds.extend(k)
        }
        self.work.icons.wanted(own, kinds);
        let seen = |w: &&Win| !frame::minimized(w.hwnd);
        let seen = self.windows.iter().filter(seen);
        let wanted = seen.flat_map(|w| w.files.pictureless(true)).collect();
        self.work.pictures.wanted(wanted)
    }
    /// Nobody sees a window now. What its pictures took is given back.
    fn hide_pictures(&mut self, i: usize) {
        self.windows[i].files.drop_pictures(false);
        self.windows[i].files.hide_views();
        self.serve(self.windows[i].hwnd);
        if self.windows.iter().all(|w| frame::minimized(w.hwnd)) {
            self.work.pictures.forget()
        }
        self.find_icons();
        self.drew = Some(now())
    }

    /// What to sleep on, and until when. The windows whose next picture is
    /// due go first, by what tells that they may be drawn.
    fn plan(&self) -> (Vec<(HANDLE, Bell)>, Option<f64>) {
        let at = now();
        let due = |w: &&Win| w.waits.is_none() && (w.dirty || w.moving);
        // Windows says when a picture may follow the last. A window nobody
        // sees is told so at once, and is held to the display's rate here.
        let next = |w: &Win| (w.drawn + w.period * 0.6, w.screen.ready(), w.hwnd);
        // The menu is over them, so its picture goes first.
        let windows = self.windows.iter().filter(due).map(next);
        let all = self.menus.due().into_iter().chain(windows);
        let (soon, later): (Vec<_>, Vec<_>) = all.partition(|d| d.0 <= at);
        let still = soon.is_empty() && later.is_empty();
        // Windows waits for 63 things at once and no more.
        let soon = soon.into_iter().take(60);
        let mut due: Vec<_> = soon.map(|d| (d.1, Bell::Draw(d.2))).collect();
        if let Some(t) = later.into_iter().map(|d| d.0).min_by(f64::total_cmp) {
            // The end of a wait may be off by a whole picture or two. This
            // clock is not.
            let after = -((t - at) * 1e7).max(1.) as i64;
            if unsafe { SetWaitableTimer(self.clock.0, &after, 0, None, None, false) }.is_ok() {
                due.push((self.clock.0, Bell::Draw(HWND::default())))
            }
        }
        due.extend(self.keeper.iter().map(|k| (k.handle(), Bell::Loose)));
        due.extend(self.leaving.iter().map(|e| (e.0, Bell::Leave)));
        let resting = self.rested;
        let times = self
            .windows
            .iter()
            .flat_map(|w| [w.waits, w.wakes, w.tells])
            .chain([
                // No change is made under a menu, so none is waited for.
                self.turns
                    .next(self.engine.warp, still && !self.menus.is_open()),
                (!resting).then_some(self.touched + REST),
                self.drew.map(|t| t + DRAWN),
                self.empty
                    .filter(|_| self.keeper.is_none())
                    .map(|e| e + LINGER),
                self.next_look(),
                self.next_line(),
                self.menus.wakes(),
                self.menu_is_due(),
            ])
            .flatten();
        (due, times.min_by(f64::total_cmp))
    }
    /// The time came for something. False when the process may end.
    fn late(&mut self) -> bool {
        let at = now();
        let over = self.empty.is_some_and(|e| e + LINGER <= at);
        if over && self.keeper.is_none() && self.may_end() {
            return false;
        }
        // From the last to the first, for one that comes too late is gone.
        for i in (0..self.windows.len()).rev() {
            if self.windows[i].waits.is_some_and(|t| t <= at) && !self.reveal(i) {
                continue;
            }
            let w = &mut self.windows[i];
            if w.wakes.is_some_and(|t| t <= at) {
                w.wakes = None;
                w.dirty = true
            }
            if w.tells.is_some_and(|t| t <= at) {
                self.tell(i)
            }
        }
        self.take_turns();
        if self.drew.take_if(|t| *t + DRAWN <= at).is_some() {
            self.engine.trim()
        }
        if !self.rested && self.touched + REST <= at {
            self.go_to_rest()
        }
        self.look_again();
        self.moving_late(at);
        self.menu_late(at);
        true
    }
    /// Whether nobody wants this process any more. Then nobody can ask it for
    /// anything either, and whoever comes now starts the next one.
    fn may_end(&mut self) -> bool {
        self.keeper = Keeper::found();
        if self.keeper.is_some() {
            return false;
        }
        if self.moving.as_ref().is_some_and(|m| !m.may_go()) {
            // A job that has not begun is known to nobody but this process.
            self.empty = Some(now());
            return false;
        }
        // The door is closed first. Somebody may have come in just before.
        let inside = self.serving.take().is_some_and(Serving::close);
        if inside {
            self.serving = self.post.serve();
            self.empty = Some(now())
        }
        !inside
    }
    /// The mark of the Sable that keeps this process has fallen.
    fn let_loose(&mut self) {
        // Whoever waits for a mark has it then, and this gives it back.
        if self.keeper.take_if(|k| k.is_gone()).is_some() && self.empty.is_some() {
            self.empty = Some(now())
        }
    }
    fn is_leaving(&self) -> bool {
        self.leaving.as_ref().is_some_and(leaving::is_set)
    }
    fn last_shown(&self) -> Option<usize> {
        self.windows
            .iter()
            .enumerate()
            .filter(|(_, w)| w.waits.is_none())
            .max_by(|a, b| a.1.used.total_cmp(&b.1.used))
            .map(|(i, _)| i)
    }
    /// Windows can terminate the process as soon as the last window
    /// returns from WM_ENDSESSION. Flush before returning, once per app.
    fn end_session(&mut self, hwnd: HWND) {
        if !self.chosen.restore {
            return;
        }
        if let Some(i) = self.last_shown().filter(|i| self.windows[*i].hwnd == hwnd) {
            self.remember_window(i);
            self.work.flush_kept();
        }
    }
    /// Everybody should leave: a new version waits, or Sable is removed.
    fn leave(&mut self) {
        // A bulk exit should leave the most recently used window last.
        let keep = self.last_shown();
        for i in (0..self.windows.len()).rev() {
            if Some(i) != keep {
                self.let_go(i);
            }
        }
        if !self.windows.is_empty() {
            self.close(0);
        }
    }
    fn go_to_rest(&mut self) {
        self.rested = true;
        for w in &mut self.windows {
            w.files.rest();
            w.files.drop_pictures(true);
            w.screen.trim()
        }
        self.work.pictures.forget();
        if !self.menus.is_open() {
            self.drop_menu()
        }
        self.serve_all();
        self.engine.trim();
        self.drew = None;
        let _ = release_free_heap();
    }
}

/// One round: take the messages, then draw what is due or sleep until there
/// is something to do. False when it is over.
fn turn() -> bool {
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            if msg.message == WM_QUIT {
                return false;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let Some((due, until)) = manager(|m| {
            m.take_up();
            m.plan()
        }) else {
            return false;
        };
        if moving::drag::go_out() {
            // Much may have happened meanwhile.
            return true;
        }
        let wait = until.map_or(INFINITE, |t| ((t - now()) * 1000.).ceil().max(0.) as u32);
        let handles: Vec<HANDLE> = due.iter().map(|d| d.0).collect();
        let woken =
            MsgWaitForMultipleObjectsEx(Some(&handles), wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        // A mark whose Sable has ended in the middle comes with a sign of
        // its own.
        let fallen = woken.0.checked_sub(WAIT_ABANDONED.0);
        let which = fallen.filter(|i| *i < 64).unwrap_or(woken.0);
        match due.get(which as usize).map(|d| d.1) {
            Some(Bell::Draw(hwnd)) => {
                manager(|m| match m.at(hwnd) {
                    Some(i) => {
                        said(m.draw(i));
                        m.take_turns()
                    }
                    None if m.menus.is(hwnd) => {
                        said(m.draw_menu());
                    }
                    None => {}
                });
            }
            Some(Bell::Loose) => {
                manager(|m| m.let_loose());
            }
            Some(Bell::Leave) => {
                manager(|m| m.leave());
                return false;
            }
            None => {}
        }
        if until.is_some_and(|t| t <= now()) {
            return manager(|m| m.late()) == Some(true);
        }
    }
    true
}
/// The role: until a minute after the last window is closed, and longer while
/// folders open in Sable. Started for the pipe, it opens nothing by itself.
pub fn role() -> AnyResult<()> {
    let ready = std::env::args_os().nth(2).is_some_and(|v| v == show::READY);
    let elsewhere = || {
        if !ready {
            open::run();
        }
        Ok(())
    };
    // No other program could drop a file on an administrator's window.
    if platform_win::pipe::elevated() {
        return elsewhere();
    }
    // It would only be in the way of whoever waits for all to be gone.
    let leaving = leaving::event();
    if leaving.as_ref().is_some_and(leaving::is_set) {
        return elsewhere();
    }
    let data = std::thread::spawn(storage::data_dir);
    let ask = (!ready).then(|| {
        // This asks the disk.
        let read = || ask::read_command_line(&open::command_line());
        std::thread::spawn(move || read().unwrap_or(Ask::Home))
    });
    let (post, news) = Post::new()?;
    // Whoever asks from here on waits in the inbox while the rest is made.
    let Some(serving) = post.serve() else {
        // All windows live in one process, and it is there.
        return elsewhere();
    };
    listing::waits::never_here();
    let data = data.join().ok().flatten();
    let mut manager = Manager::new(data.clone(), (post, news))?;
    if let Some(data) = &data {
        manager.join_moving(data)
    }
    manager.have_guest(data);
    manager.serving = Some(serving);
    manager.keeper = Keeper::found();
    manager.leaving = leaving;
    if show::is_watched() {
        manager.show = SW_SHOWNA
    }
    if let Some(ask) = ask {
        manager.ask(ask.join().unwrap_or(Ask::Home))?;
    } else if let Ok(own) = std::env::current_exe() {
        // Sable's own folder: always there, short, and with a program in it,
        // which has an icon of its own.
        said(manager.warm_up(own.parent().unwrap_or(&own).into()));
    }
    manager.work.watch_types();
    MANAGER.set(Some(manager));
    while turn() {}
    if let Some(mut m) = MANAGER.take() {
        m.serving = None;
        if let Some(moving) = &mut m.moving {
            moving.leave()
        }
        m.work.finish()
    }
    end()
}
/// End this process. Windows would let every library put itself away first,
/// and wait for a thread that is still inside its loader, however long a
/// driver or a drive that is gone keeps it there.
fn end() -> ! {
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), 0);
    }
    std::process::abort()
}

#[cfg(test)]
mod ends {
    use super::*;

    /// This process as one of Files with a thread that hangs in there.
    #[test]
    #[ignore = "Started by the other test here"]
    fn one_that_ends() {
        let Some(library) = std::env::var_os("SABLE_FILES_LOADS").map(PathBuf::from) else {
            return;
        };
        let noted = library.with_extension("noted");
        std::env::set_var("SABLE_ODD_MENU", &noted);
        std::env::set_var("SABLE_ODD_MENU_HANGS", "1");
        std::thread::spawn(move || unsafe {
            use windows::Win32::System::LibraryLoader::LoadLibraryW;
            let _ = LoadLibraryW(&windows::core::HSTRING::from(library.as_path()));
        });
        while !noted.exists() {
            std::thread::sleep(Duration::from_millis(5))
        }
        end()
    }
    #[test]
    fn nothing_that_hangs_keeps_the_process_of_the_windows() {
        let dir = stage::Scratch::new("ends");
        let me = std::env::current_exe().unwrap();
        let there = |d: &Path| Some(d.join(r"examples\odd_menu.dll")).filter(|f| f.exists());
        let library = me.ancestors().find_map(there);
        let library = library.expect("run `cargo build -p sable --example odd_menu` first");
        let own = dir.0.join("odd.dll");
        std::fs::copy(library, &own).unwrap();
        let mut child = std::process::Command::new(me)
            .args(["--exact", "files_window::ends::one_that_ends", "--ignored"])
            .env("SABLE_FILES_LOADS", &own)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        let ended = loop {
            if let Some(how) = child.try_wait().unwrap() {
                break how.success();
            }
            if Instant::now() > until {
                child.kill().unwrap();
                child.wait().unwrap();
                break false;
            }
            std::thread::sleep(Duration::from_millis(5))
        };
        assert!(ended && own.with_extension("noted").exists())
    }
}
