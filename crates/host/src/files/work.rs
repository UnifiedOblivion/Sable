//! Everything that may wait: folders, the shell, the clipboard, settings.
//! Each question has a thread of its own, so a drive that does not answer
//! holds up nobody but itself, and the answer goes into the inbox.
use super::{
    super::files::{choices, show},
    frame,
    icons::{Found, Icons},
    kept,
    looks::Looks,
    pictures::Pictures,
    session::{self, Session},
    News, Post,
};
use files::{Choices, First, Loaded, Ordered};
use platform_win::{
    apart, clipboard,
    listing::{self, *},
    storage, Apartment,
};
use render::{Image, Preferences};
use std::{
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc, Mutex, Weak,
    },
    time::{Duration, Instant},
};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, HWND};

/// A folder that is ready waits this long at most for its first icons.
pub const ICONS: Duration = Duration::from_millis(60);
/// A folder that takes longer than this says how far it is.
const LONG: Duration = Duration::from_millis(250);
/// After this long what has been read of a folder is shown, and once more
/// each time it has taken eight times as long. A hundred thousand files are
/// all there before that.
const PART: Duration = Duration::from_millis(80);
/// More answers than this are not waited for at once. A server that is gone
/// takes half a minute, and a person types on.
const TYPED: usize = 6;
/// The shell has this long to say what is pinned. Then the folders everybody
/// has stand there until it does.
const SHELL: Duration = Duration::from_millis(200);
/// Before the process ends it is waited for no longer than this.
const READS: Duration = Duration::from_secs(3);

/// More files than this are not looked for. Nobody reads as many, and each
/// takes about as much memory as one in a folder.
const MOST: usize = 100_000;
/// Between two parts of what a search has found, at least.
const BETWEEN: Duration = Duration::from_millis(60);

/// What is looked for in a folder and in all below it.
pub struct Hunt {
    pub ticket: u64,
    pub path: PathBuf,
    /// The words of the filter.
    pub text: String,
    pub sort: Sort,
    pub choices: Choices,
    /// Of an icon, in pixels.
    pub px: u32,
    pub hands: usize,
}
/// What will be seen of a folder first, by what the user has chosen.
#[derive(Clone, Debug)]
pub struct View {
    pub first: First,
    pub choices: Choices,
    /// The files in it may be read for their icons.
    pub may_look: bool,
}
/// A folder with everything its first picture needs.
pub struct Ready {
    pub loaded: Loaded,
    pub px: u32,
    pub kinds: Vec<(Box<str>, Kind)>,
    pub icons: Vec<Icon>,
    /// When it was last written before it was read.
    pub since: Option<i64>,
    /// Seconds from the question to this.
    pub took: f64,
}
/// A view may change while the last closed window is waiting to be written.
#[derive(Default)]
struct Keeping {
    views: Option<Vec<u8>>,
    /// Discarding a session cancels its queued write, even if the setting
    /// is turned back on before the worker wakes.
    session: Weak<Session>,
}
pub struct Work {
    post: Post,
    stops: HashMap<u64, Arc<AtomicBool>>,
    pub icons: Arc<Icons>,
    pub pictures: Arc<Pictures>,
    pub looks: Arc<Looks>,
    typed: Arc<AtomicUsize>,
    /// How many threads read what is pinned.
    reading: Arc<AtomicUsize>,
    /// How many parts searches have told. Each that still goes on has it too.
    #[cfg(test)]
    pub hunts: Arc<AtomicUsize>,
    keeping: Arc<Mutex<Option<Keeping>>>,
    /// Held by whoever writes that.
    writes: Arc<Mutex<()>>,
    /// What the windows remember could not be read, and stays as it is.
    pub held: bool,
    chosen: Arc<choices::Writer>,
    /// Sable's settings are watched already.
    settled: bool,
    /// Where Sable keeps its files. None in a test, which has none.
    data: Option<PathBuf>,
}
/// A thread for one question.
pub fn away(name: &str, work: impl FnOnce() + Send + 'static) {
    let made = std::thread::Builder::new()
        .name(format!("sable-files-{name}"))
        .spawn(move || {
            let _apartment = Apartment::enter();
            work()
        });
    if let Err(e) = made {
        eprintln!("Files: {name}: {e}")
    }
}
impl Work {
    pub fn new(post: Post, data: Option<PathBuf>) -> Self {
        Self {
            icons: Icons::new(post.clone()),
            pictures: Pictures::new(post.clone()),
            looks: {
                let post = post.clone();
                Looks::new(move |ticket, told| post.send(News::Looked(ticket, told)))
            },
            post,
            stops: HashMap::new(),
            typed: Default::default(),
            reading: Default::default(),
            #[cfg(test)]
            hunts: Default::default(),
            keeping: Default::default(),
            writes: Default::default(),
            held: false,
            chosen: Default::default(),
            settled: false,
            data,
        }
    }
    pub fn read(&mut self, ticket: u64, path: PathBuf, sort: Sort, view: View, restoring: bool) {
        let stop = Arc::new(AtomicBool::new(false));
        self.stops.insert(ticket, stop.clone());
        let (post, icons) = (self.post.clone(), self.icons.clone());
        away("read", move || {
            let began = Instant::now();
            let mut told = began + LONG - Duration::from_millis(100);
            let mut part = began + PART;
            let sofar = |list: &Listing| {
                if told.elapsed() > Duration::from_millis(100) {
                    told = Instant::now();
                    post.send(News::SoFar(ticket, list.len()))
                }
                if Instant::now() >= part {
                    part = began + began.elapsed() * 8;
                    let (path, list) = (path.clone(), list.clone());
                    let (post, icons, stop) = (post.clone(), icons.clone(), stop.clone());
                    let view = view.clone();
                    // The reading goes on meanwhile.
                    away("part", move || {
                        let some = ready(&path, (list, None), sort, &view, &icons, &stop, began);
                        post.send(News::Begun(ticket, Box::new(some)))
                    })
                }
            };
            let answer = if restoring {
                session::available(&path)
            } else {
                Ok(())
            }
            .and_then(|()| load(&path, sort, &view, &icons, &stop, sofar));
            if !stop.load(Ordering::Relaxed) {
                post.send(News::Loaded(ticket, Box::new(answer)))
            }
        })
    }
    /// Look for files in a folder and in all below it. What is found goes to
    /// the window in parts: the next one once the last was in a picture, and
    /// not before it has rested as long as eight of them take.
    pub fn below(&mut self, of: Hunt) {
        let stop = Arc::new(AtomicBool::new(false));
        self.stops.insert(of.ticket, stop.clone());
        let post = self.post.clone();
        #[cfg(test)]
        let hunts = self.hunts.clone();
        away("below", move || {
            #[cfg(test)]
            let _goes_on = hunts.clone();
            let Hunt {
                ticket,
                path,
                text,
                sort,
                ..
            } = of;
            let laid = |list: Listing| {
                let names = Arc::new(by_name(&list));
                let (order, groups) = in_order(&list, &names, sort, of.px);
                Loaded {
                    path: path.clone(),
                    list: Arc::new(list),
                    names,
                    order,
                    groups,
                    sort,
                    at: None,
                    free: None,
                }
            };
            let mut held = Arc::new(());
            let mut next = Instant::now() + BETWEEN;
            let mut tell = |list: &Listing, reached: Reached| {
                let began = Instant::now();
                if began < next || Arc::strong_count(&held) > 1 {
                    return false;
                }
                held = Arc::new(());
                let found = ::files::Found {
                    loaded: laid(list.clone()),
                    reached,
                    end: false,
                    held: held.clone(),
                };
                post.send(News::Below(ticket, Box::new(Ok(found))));
                next = Instant::now() + BETWEEN.max(began.elapsed() * 8);
                #[cfg(test)]
                hunts.fetch_add(1, Ordering::Relaxed);
                true
            };
            let seen = of.choices.seen();
            let below = Below {
                top: &path,
                hands: of.hands,
                most: MOST,
                seen: &|list, i| seen.shows(|mark| list.is(i, mark)),
                wanted: &|list| ::files::matches(list, &text),
            };
            let all = listing::below(&below, &stop, &mut tell);
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let all = all.map(|(list, reached)| ::files::Found {
                loaded: laid(list),
                reached,
                end: true,
                held: Arc::new(()),
            });
            post.send(News::Below(ticket, Box::new(all)))
        })
    }
    pub fn stop(&mut self, ticket: u64) {
        if let Some(stop) = self.stops.remove(&ticket) {
            stop.store(true, Ordering::Relaxed)
        }
    }
    /// The answer to a ticket has come.
    pub fn done(&mut self, ticket: u64) {
        self.stops.remove(&ticket);
    }
    pub fn order(
        &self,
        ticket: u64,
        list: Arc<Listing>,
        names: Arc<Vec<u32>>,
        sort: Sort,
        px: u32,
    ) {
        let post = self.post.clone();
        away("order", move || {
            let order = in_order(&list, &names, sort, px);
            post.send(News::Order(ticket, order))
        })
    }
    pub fn follow(&self, ticket: u64, text: String, here: PathBuf) {
        let post = self.post.clone();
        away("follow", move || {
            post.send(News::Followed(ticket, follow_typed(&text, &here)))
        })
    }
    pub fn complete(&self, ticket: u64, text: String, here: PathBuf) {
        if self.typed.fetch_add(1, Ordering::Relaxed) >= TYPED {
            self.typed.fetch_sub(1, Ordering::Relaxed);
            return;
        }
        let (post, typed) = (self.post.clone(), self.typed.clone());
        away("complete", move || {
            let found = completions(&text, &here, 9);
            typed.fetch_sub(1, Ordering::Relaxed);
            post.send(News::Completed(ticket, found))
        })
    }
    /// Start the programs of files, one after another.
    pub fn open(&self, hwnd: HWND, paths: Vec<PathBuf>) {
        if cfg!(test) {
            println!("OPENS {paths:?}");
            // Only the tour that looks for the code of others goes on. Its
            // file is of the tests' own type, which their own library opens.
            if std::env::var_os("SABLE_TOUR").is_none() {
                return;
            }
        }
        let (post, hwnd) = (self.post.clone(), hwnd.0 as isize);
        away("open", move || {
            for path in paths {
                if opens_inside(&path) {
                    // Another maker's library would come into this process.
                    post.send(News::OpensInside(hwnd, path));
                    continue;
                }
                if cfg!(test) {
                    continue;
                }
                let done = open_file(&path);
                post.send(News::Opened(hwnd, path, done))
            }
        })
    }
    /// Start a program where a folder is. Not every PC has the terminal.
    pub fn start(&self, hwnd: HWND, program: &'static str, folder: PathBuf) {
        #[cfg(test)]
        {
            let _ = hwnd;
            println!("STARTS {program} in {folder:?}")
        }
        #[cfg(not(test))]
        self.start_really(hwnd, program, folder)
    }
    #[cfg_attr(test, allow(dead_code))]
    fn start_really(&self, hwnd: HWND, program: &'static str, folder: PathBuf) {
        let (post, hwnd) = (self.post.clone(), hwnd.0 as isize);
        away("start", move || {
            // Never one that only lies in that folder under this name.
            let start = |name: &str, words| match program_called(name) {
                Some(path) => start_in(path.as_os_str(), words, &folder),
                None => Opened::Failed(ERROR_FILE_NOT_FOUND.0),
            };
            let words = (program == "wt").then_some("-d .");
            let mut done = start(program, words);
            if program == "wt" && matches!(done, Opened::Failed(_)) {
                done = start("powershell", None)
            }
            post.send(News::Opened(hwnd, program.into(), done))
        })
    }
    /// Start what somebody has written into the path box: a program, by its
    /// path, or a page of the web.
    pub fn run(&self, hwnd: HWND, what: OsString, folder: PathBuf) {
        #[cfg(test)]
        {
            let _ = hwnd;
            println!("RUNS {what:?} in {folder:?}")
        }
        #[cfg(not(test))]
        self.run_really(hwnd, what, folder)
    }
    #[cfg_attr(test, allow(dead_code))]
    fn run_really(&self, hwnd: HWND, what: OsString, folder: PathBuf) {
        let (post, hwnd) = (self.post.clone(), hwnd.0 as isize);
        away("start", move || {
            let done = start_in(&what, None, &folder);
            post.send(News::Opened(hwnd, what.into(), done))
        })
    }
    pub fn copy(&self, hwnd: HWND, text: String) {
        let hwnd = hwnd.0 as isize;
        away("copy", move || {
            if let Err(e) = clipboard::text(HWND(hwnd as _), &text) {
                eprintln!("Files: nothing was copied: {e}")
            }
        })
    }
    pub fn paste(&self, hwnd: HWND) {
        let (post, hwnd) = (self.post.clone(), hwnd.0 as isize);
        away("paste", move || {
            if let Some(text) = clipboard::read_text(HWND(hwnd as _), 32_768) {
                post.send(News::Paste(hwnd, text))
            }
        })
    }
    /// Hear of every change in a folder that was read. The bin is several, one
    /// on each drive.
    pub fn watch(&self, path: PathBuf, at: Option<Whereabouts>, since: Option<i64>) {
        let post = self.post.clone();
        away("watching", move || {
            let tell = || {
                let (to, changed) = (post.clone(), path.clone());
                move || to.send(News::Changed(changed.clone()))
            };
            let (all, shell) = if Place::of(&path) == Some(Place::Bin) {
                // Until the first item is recycled on a drive, this user has
                // no directory there to watch. Listen to the virtual bin too.
                let hub = HWND(post.hub as _);
                let shell = platform_win::recycle::Watch::new(hub, frame::BIN);
                let one = |bin: PathBuf| {
                    let since = written(&bin);
                    let read = read(&bin, &AtomicBool::new(false), |_| ());
                    watch(&bin, read.ok().and_then(|r| r.1), since, tell())
                };
                (bin_folders().into_iter().filter_map(one).collect(), shell)
            } else {
                (watch(&path, at, since, tell()).into_iter().collect(), None)
            };
            post.send(News::Watching(path, at, all, shell))
        })
    }
    /// What stands at the side and on the pages. A drive that does not answer
    /// keeps none of the others waiting, and neither does the shell.
    pub fn places(&self) {
        let post = self.post.clone();
        away("names", move || post.send(News::Called(Called::ask())));
        let (post, reading) = (self.post.clone(), self.reading.clone());
        away("places", move || {
            let known = |home: Home| Some((Some(home), home.path()?));
            let homes: Vec<_> = Home::PINNED.into_iter().filter_map(known).collect();
            let (send, answer) = mpsc::channel();
            reading.fetch_add(1, Ordering::Relaxed);
            away("quick", move || {
                // A test may end this process at any moment.
                let all = (!show::is_watched()).then(quick).flatten();
                reading.fetch_sub(1, Ordering::Relaxed);
                let _ = send.send(all);
            });
            let mut quick = answer.recv_timeout(SHELL).ok();
            if quick.is_none() {
                post.send(News::Pins(homes.clone()));
                quick = answer.recv().ok()
            }
            let quick = quick.flatten().unwrap_or_default();
            let named = |path: PathBuf| {
                let home = homes.iter().find(|h| h.1 == path);
                (home.and_then(|h| h.0), path)
            };
            let pins: Vec<_> = quick.pins.into_iter().map(named).collect();
            post.send(News::Used(quick.used));
            // Somebody who has taken all of them off gets those of everyone.
            post.send(News::Pins(if pins.is_empty() { homes } else { pins }))
        });
        self.drives()
    }
    /// Ask Windows to let a drive go. Whoever calls has let go of it, and
    /// what was still reading there is given a moment to notice.
    pub fn eject(&self, hwnd: HWND, root: PathBuf) {
        let (post, hwnd) = (self.post.clone(), hwnd.0 as isize);
        away("eject", move || {
            std::thread::sleep(Duration::from_millis(150));
            let how = eject(&root);
            post.send(News::Ejected(hwnd, root, how))
        })
    }
    pub fn drives(&self) {
        let post = self.post.clone();
        away("drives", move || {
            let all = drives();
            post.send(News::Drives(all.clone()));
            for drive in all {
                let post = post.clone();
                away("drive", move || post.send(News::Drive(drive.ask())))
            }
        })
    }
    /// How Sable looks, which is read here and never written, and what was
    /// chosen for Files.
    pub fn settings(&self) {
        let Some(data) = self.data.clone() else {
            return;
        };
        // While a choice is being written the file is read once more after it.
        let count = self.chosen.at_rest();
        let post = self.post.clone();
        away("settings", move || {
            let (choices, found) = choices::read(&data);
            let count = count.filter(|_| found != choices::Found::Held);
            let looks = settings(&data).map(Box::new);
            let choices = count.map(|count| (choices, count));
            apart::look_again();
            post.send(News::Settings(looks, choices, apart::now()))
        })
    }
    /// How often something was chosen here.
    pub fn count(&self) -> u64 {
        self.chosen.count()
    }
    /// Write down what was chosen by a key.
    pub fn choose(&self, what: choices::Names) {
        if let Some(data) = &self.data {
            let post = self.post.clone();
            // Settings may have written something in the same moment.
            self.chosen
                .put(data, what, move |_| post.send(News::Settled))
        }
    }
    /// Hear when a type of file gets another icon.
    pub fn watch_types(&self) {
        let post = self.post.clone();
        away("types", move || {
            let hub = HWND(post.hub as _);
            if let Some(watch) = TypesWatch::new(hub, frame::TYPES) {
                post.send(News::Listening(watch))
            }
        })
    }
    /// Hear when Sable's settings change.
    pub fn watch_settings(&mut self) {
        let Some(data) = self.data.clone().filter(|_| !self.settled) else {
            return;
        };
        self.settled = true;
        let post = self.post.clone();
        away("settings", move || {
            let since = written(&data);
            let read = platform_win::listing::read(&data, &AtomicBool::new(false), |_| ());
            let at = read.ok().and_then(|r| r.1);
            let to = post.clone();
            if let Some(watch) = watch(&data, at, since, move || to.send(News::Settled)) {
                post.send(News::Settling(watch))
            }
        })
    }
    /// Write down what the windows remember. Only the last of several is.
    pub fn keep(&self, what: Vec<u8>) {
        if !self.held {
            self.queue(|k| k.views = Some(what))
        }
    }
    pub fn remember(&self, session: &Arc<Session>) {
        self.queue(|k| k.session = Arc::downgrade(session))
    }
    fn queue(&self, change: impl FnOnce(&mut Keeping)) {
        let Some(data) = self.data.clone() else {
            return;
        };
        let mut waits = self.keeping.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(waiting) = waits.as_mut() {
            return change(waiting);
        }
        change(waits.get_or_insert_default());
        let (keeping, writes) = (self.keeping.clone(), self.writes.clone());
        away("keep", move || {
            std::thread::sleep(Duration::from_millis(400));
            write_kept(&keeping, &writes, &data)
        })
    }
    pub(super) fn flush_kept(&self) {
        if let Some(data) = &self.data {
            write_kept(&self.keeping, &self.writes, data)
        }
    }
    /// Write what is still to be written, before the process ends, and see
    /// that it does not end inside Windows' list for Quick access: every
    /// rename on this PC would wait for it (`guest/tests/places.rs`).
    pub fn finish(&self) {
        if let Some(data) = self.data.clone() {
            let (keeping, writes) = (self.keeping.clone(), self.writes.clone());
            let chosen = self.chosen.clone();
            let write = move || {
                chosen.write(&data);
                write_kept(&keeping, &writes, &data)
            };
            let _ = std::thread::spawn(write).join();
        }
        let until = Instant::now() + READS;
        while self.reading.load(Ordering::Relaxed) > 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5))
        }
    }
}
fn write_kept(keeping: &Mutex<Option<Keeping>>, writes: &Mutex<()>, data: &Path) {
    // Whoever ends the process waits for one that is at it.
    let _alone = writes.lock().unwrap_or_else(|e| e.into_inner());
    let Some(keeping) = keeping.lock().unwrap_or_else(|e| e.into_inner()).take() else {
        return;
    };
    if let Some(what) = keeping.views {
        if let Err(e) = storage::save(&data.join(kept::FILE), &what) {
            eprintln!("Files: what the windows remember was not kept: {e}")
        }
    }
    if let Some(session) = keeping.session.upgrade() {
        if let Err(e) = session.write(data) {
            eprintln!("Files: could not save the last window: {e}")
        }
    }
}
#[test]
fn forgetting_a_queued_session_does_not_cancel_a_view_change() {
    let data = super::stage::Scratch::new("session-queue");
    let mut enable = choices::Names::new();
    enable.insert("restore".into(), true.into());
    choices::write(&data.0, enable).unwrap();
    let file = data.0.join("files-session.json");
    let session = Arc::new(Session::default());
    let pending = Mutex::new(Some(Keeping {
        views: Some(b"{}".to_vec()),
        session: Arc::downgrade(&session),
    }));
    drop(session);
    // The next session is already there. An empty session would remove it.
    std::fs::write(&file, b"next").unwrap();
    write_kept(&pending, &Mutex::new(()), &data.0);
    assert_eq!(std::fs::read(&file).unwrap(), b"next");
    assert_eq!(std::fs::read(data.0.join(kept::FILE)).unwrap(), b"{}");
}
/// The settings in Sable's folder, if they can be read.
pub fn settings(data: &Path) -> Option<Preferences> {
    let bytes = storage::read(&data.join("state.json")).ok()?;
    Some(Preferences::restore(&bytes))
}

/// The entries as a column wants them, and in groups where there are to be
/// some.
fn in_order(list: &Listing, names: &Arc<Vec<u32>>, sort: Sort, px: u32) -> Ordered {
    // What Windows calls each ending, where that matters.
    let kinds = match sort.by == By::Kind || sort.group == Some(By::Kind) {
        true => list.kinds(),
        false => 0,
    };
    let words: Vec<Arc<str>> = (0..kinds)
        .map(|k| kind(list.extension(k as u16), px).words)
        .collect();
    let plain = Sort {
        group: None,
        ..sort
    };
    let order = if plain == Sort::default() {
        names.clone()
    } else {
        let ranks = if sort.by == By::Kind {
            ranks(&words)
        } else {
            vec![]
        };
        Arc::new(arranged(list, names, sort, &ranks))
    };
    match Groups::new(list, sort, &words, Moment::now()) {
        Some(groups) => (
            Arc::new(groups.arrange(list, &order)),
            Some(Arc::new(groups)),
        ),
        None => (order, None),
    }
}
/// The place of each extension's words among all of them.
fn ranks(words: &[Arc<str>]) -> Vec<u32> {
    let mut places: Vec<usize> = (0..words.len()).collect();
    places.sort_by(|a, b| compare(&words[*a], &words[*b]));
    let mut ranks = vec![0; words.len()];
    let mut rank = 0;
    for (i, place) in places.iter().enumerate() {
        // Two endings with the same words are one type to a person.
        if i > 0 && words[places[i - 1]] != words[*place] {
            rank += 1
        }
        ranks[*place] = rank
    }
    ranks
}
/// Read a folder, sort it and find the icons of the rows seen first.
pub fn load(
    path: &Path,
    sort: Sort,
    view: &View,
    icons: &Arc<Icons>,
    stop: &AtomicBool,
    sofar: impl FnMut(&Listing),
) -> Result<Ready, Trouble> {
    let began = Instant::now();
    if Place::of(path) == Some(Place::Bin) {
        let whole = (read_bin(stop)?, None);
        return Ok(ready(path, whole, sort, view, icons, stop, began));
    }
    let since = written(path);
    let whole = read(path, stop, sofar)?;
    Ok(Ready {
        since,
        ..ready(path, whole, sort, view, icons, stop, began)
    })
}
/// What was read, in its order and with the icons of the rows seen first.
fn ready(
    path: &Path,
    (list, at): (Listing, Option<Whereabouts>),
    sort: Sort,
    view: &View,
    icons: &Arc<Icons>,
    stop: &AtomicBool,
    began: Instant,
) -> Ready {
    let names = Arc::new(by_name(&list));
    let (order, groups) = in_order(&list, &names, sort, view.first.px);
    let list = Arc::new(list);
    let loaded = Loaded {
        path: path.into(),
        names,
        order,
        groups,
        sort,
        at,
        free: room(path).map(|r| r.0),
        list,
    };
    let (kinds, own) = if stop.load(Ordering::Relaxed) {
        Default::default()
    } else {
        first_icons(&loaded, view, icons)
    };
    Ready {
        loaded,
        px: view.first.px,
        kinds,
        icons: own,
        since: None,
        took: began.elapsed().as_secs_f64(),
    }
}
type Icon = (u32, Option<Arc<Image>>);
/// The icons of what is seen first. One that takes long comes later.
fn first_icons(l: &Loaded, v: &View, icons: &Arc<Icons>) -> (Vec<(Box<str>, Kind)>, Vec<Icon>) {
    let px = v.first.px;
    let seen = v.first.files(l, &v.choices).into_iter();
    let seen = seen.filter(|i| !l.list.is(*i as usize, FOLDER));
    let (send, found) = mpsc::channel();
    let (mut kinds, mut own) = (vec![], vec![]);
    let mut asked: Vec<&str> = vec![];
    let mut wait = 0;
    if v.choices.windows_icons {
        wait += usize::from(icons.kind(ANY_FOLDER, px, &send, &mut kinds))
    }
    for entry in seen {
        let i = entry as usize;
        let ending = l.list.extension(l.list.kind(i));
        if !asked.contains(&ending) {
            asked.push(ending);
            wait += usize::from(icons.kind(ending, px, &send, &mut kinds))
        }
        if v.may_look && has_own_icon(ending) && !l.list.is(i, AWAY) {
            let binned = l.list.binned(i).map(|b| b.place.clone());
            let path = binned.unwrap_or_else(|| l.list.path_in(&l.path, i));
            wait += usize::from(icons.own(&l.list, entry, path, px, &send, &mut own))
        }
    }
    drop(send);
    let end = Instant::now() + ICONS;
    while wait > 0 {
        let left = end.saturating_duration_since(Instant::now());
        match found.recv_timeout(left) {
            Ok(Found::Kind(ending, _, kind)) => kinds.push((ending, kind)),
            Ok(Found::Own(_, entry, _, icon)) => own.push((entry, icon)),
            Err(_) => break,
        }
        wait -= 1
    }
    (kinds, own)
}
