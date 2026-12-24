//! What the page of Files in Settings shows and changes: what was chosen, the
//! drives that are left alone, and who is left out of the menu.
//!
//! It is there while that page is on screen, and at no other time. Whatever
//! may wait is asked on a thread of its own: the drives, the libraries of
//! other makers, and the engine.
//!
//! The list of drives is Sable's own, [`apart`]. The engine that changes files
//! has one as well, behind it: it changes nothing on those drives whoever
//! asks, and nothing at all where it cannot read its list. What is chosen here
//! goes into both, and a drive that is in one of them is shown as listed.
use super::{
    choices::{self, Found, Names, Writer},
    guest::left::Left,
};
use ::files::Choices;
use fileops::{client::Client, sys::VolumeId, talk::Hear};
use platform_win::{
    apart::{self, Entry},
    listing::{self, Drive, DriveKind, Watch},
};
use serde_json::{json, Value};
use std::{
    io,
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, mpsc, Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::{PostThreadMessageW, WM_APP},
};

/// Something was read, or the engine has answered.
pub const NEWS: u32 = WM_APP + 73;
/// A drive that has not answered by then goes by its letter.
const ANSWERS: Duration = Duration::from_secs(4);

/// A drive that is there now, and not left alone.
#[derive(Clone)]
struct Volume {
    /// How it would stand in the list.
    entry: Entry,
    kind: &'static str,
    /// Windows, the user's own folder or Sable is on it.
    needed: bool,
}
/// Somebody who is left out of the menu.
struct Out {
    id: String,
    name: String,
    file: PathBuf,
}
enum News {
    /// With how often something had been chosen when it was read.
    Chosen(Choices, Found, Option<u64>),
    Out(Vec<Out>),
    /// The drives there are, and the letters that those in the list have now.
    Drives(Vec<Volume>, Vec<(String, char)>),
    /// The list with this number was written down, or could not be.
    Listed(u64, bool),
    Watching(Watch),
    /// Something in Sable's folder has changed.
    Changed,
    Kept(bool),
    Heard(u128, Hear),
}
/// How a worker reaches the page.
#[derive(Clone)]
struct Post {
    to: mpsc::Sender<News>,
    thread: u32,
}
impl Post {
    fn send(&self, news: News) {
        if self.to.send(news).is_ok() {
            unsafe {
                let _ = PostThreadMessageW(self.thread, NEWS, WPARAM(0), LPARAM(0));
            }
        }
    }
}
/// A list that was made here and is not in both places yet.
struct Making {
    count: u64,
    entries: Vec<Entry>,
    /// The question to the engine, once Sable's own list is written.
    asked: Option<u128>,
}
/// The newest list and its number, for whoever writes it down.
type Newest = (u64, Vec<Entry>);
/// The drives that are left alone, as the engine has them.
enum List {
    /// It has not answered yet.
    Asked,
    Known(Vec<VolumeId>),
    /// It was there and could not be read. Nothing is changed on any drive
    /// before the user has said it again.
    Damaged,
    /// There is no engine to ask.
    Nobody,
}
pub struct Page {
    data: PathBuf,
    news: mpsc::Receiver<News>,
    post: Post,
    writer: Arc<Writer>,
    choices: Choices,
    found: Found,
    /// The last choice was written down.
    kept: bool,
    out: Vec<Out>,
    drives: Option<Vec<Volume>>,
    /// The letters that the drives in the list have now.
    letters: Vec<(String, char)>,
    /// Taken off the list just now. They keep their rows until the drives have
    /// been looked at again, and the keyboard its place.
    leaving: Vec<Entry>,
    own: apart::List,
    /// Letters that are left alone whatever the list says: none in a release.
    always: Vec<char>,
    engine: Client,
    list: List,
    making: Option<Making>,
    count: u64,
    waits: Arc<Mutex<Option<Newest>>>,
    /// The last list could not be kept.
    refused: bool,
    /// Something is left alone that was not, or the other way round.
    changed: bool,
    _watch: Option<Watch>,
}
fn held<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(|e| e.into_inner())
}
/// Whatever may wait does it there.
fn away(work: impl FnOnce() + Send + 'static) {
    let thread = std::thread::Builder::new().name("page of files".into());
    if let Err(e) = thread.spawn(move || {
        let _apartment = platform_win::Apartment::enter();
        work()
    }) {
        eprintln!("The page of Files: {e}")
    }
}
/// What the engine knows a drive by. It has no use for a letter.
fn volume(entry: &Entry) -> Option<VolumeId> {
    let (guid, serial) = entry.numbers()?;
    Some(VolumeId { guid, serial })
}
/// Whether both are the same drive.
fn is_same(a: &Entry, b: &Entry) -> bool {
    match (volume(a), volume(b)) {
        (Some(a), Some(b)) => a.either(&b),
        _ => a.letter.is_some() && a.letter == b.letter,
    }
}
/// The drives nobody can do without: those of Windows, of the user's own
/// folder and of Sable.
fn needed(data: &Path) -> Vec<char> {
    let named = ["SystemRoot", "USERPROFILE"];
    let named = named.into_iter().filter_map(std::env::var_os);
    let own = [Some(data.to_owned()), std::env::current_exe().ok()];
    let all = named.map(PathBuf::from).chain(own.into_iter().flatten());
    all.filter_map(|p| apart::letter_of(&p)).collect()
}
/// The drives there are, each asked for its name and its numbers. One that
/// does not answer keeps the others waiting only so long.
fn drives(needed: &[char]) -> Vec<Volume> {
    let all = listing::drives();
    let all: Vec<Drive> = all
        .into_iter()
        .filter(|d| d.kind != DriveKind::Disc)
        .collect();
    let (send, asked) = mpsc::channel();
    for (i, drive) in all.iter().cloned().enumerate() {
        let send = send.clone();
        away(move || {
            let id = listing::numbers(&drive.root);
            let _ = send.send((i, drive.ask(), id));
        })
    }
    drop(send);
    let kind = |d: &Drive| match d.kind {
        DriveKind::Removable => "removable",
        DriveKind::Network => "network",
        _ => "fixed",
    };
    let volume = |d: &Drive, id: Option<(u128, u64)>| Volume {
        entry: Entry::new(
            id.filter(|id| *id != (0, 0))
                .map_or(String::new(), apart::written),
            Some(d.letter),
            ::files::words::drive(&d.label, d.letter),
        ),
        kind: kind(d),
        needed: needed.contains(&d.letter),
    };
    let mut found: Vec<Volume> = all.iter().map(|d| volume(d, None)).collect();
    let end = Instant::now() + ANSWERS;
    while let Ok((i, drive, id)) = asked.recv_timeout(end.saturating_duration_since(Instant::now()))
    {
        found[i] = volume(&drive, id)
    }
    found
}
impl Page {
    /// `start` starts the engine, which changes files and has the list of
    /// drives it never does that on.
    pub fn open(data: PathBuf, start: impl Fn() -> io::Result<()> + Send + Sync + 'static) -> Self {
        let (to, news) = mpsc::channel();
        let thread = unsafe { GetCurrentThreadId() };
        let post = Post { to, thread };
        // It is small and lies beside the settings that are read here, too.
        let (choices, found) = choices::read(&data);
        let own = apart::list_in(&data);
        let heard = post.clone();
        let engine = Client::new(&fileops::work::home(&data), start, move |number, hear| {
            heard.send(News::Heard(number, hear))
        });
        engine.never(None);
        let mut page = Self {
            data,
            news,
            post,
            writer: Arc::default(),
            choices,
            found,
            kept: true,
            out: vec![],
            drives: None,
            letters: vec![],
            leaving: vec![],
            own,
            always: apart::always(),
            engine,
            list: List::Asked,
            making: None,
            count: 0,
            waits: Arc::default(),
            refused: false,
            changed: false,
            _watch: None,
        };
        page.look();
        page.look_at_others();
        page.watch();
        page
    }
    /// A key in Files changes some of this as well.
    fn watch(&self) {
        let (post, data) = (self.post.clone(), self.data.clone());
        away(move || {
            let since = listing::written(&data);
            let read = listing::read(&data, &AtomicBool::new(false), |_| ());
            let at = read.ok().and_then(|r| r.1);
            let to = post.clone();
            if let Some(watch) = listing::watch(&data, at, since, move || to.send(News::Changed)) {
                post.send(News::Watching(watch))
            }
        })
    }
    /// See which drives there are. One may have been plugged in.
    pub fn look(&mut self) {
        let (post, data) = (self.post.clone(), self.data.clone());
        away(move || {
            let listed = apart::list_in(&data).drives;
            let at = listed.iter().filter_map(|d| Some((d.key(), d.at()?)));
            let at = at.collect();
            post.send(News::Drives(drives(&needed(&data)), at))
        })
    }
    fn look_at_others(&self) {
        let (post, data) = (self.post.clone(), self.data.clone());
        away(move || {
            let left = Left::read(Some(&data));
            let out = |(id, who): (String, &super::guest::talk::Who)| Out {
                id,
                name: who.name.clone(),
                file: who.file.clone(),
            };
            post.send(News::Out(left.each().map(out).collect()))
        })
    }
    fn read_again(&self) {
        let (post, data) = (self.post.clone(), self.data.clone());
        let count = self.writer.at_rest();
        away(move || {
            let (choices, found) = choices::read(&data);
            post.send(News::Chosen(choices, found, count))
        })
    }
    /// Take what has come. False when nothing looks different for it.
    pub fn take_news(&mut self) -> bool {
        let mut new = false;
        while let Ok(news) = self.news.try_recv() {
            new = true;
            match news {
                News::Chosen(choices, found, count) => {
                    // One that is older than a choice made here is read again
                    // once that is written.
                    if count == Some(self.writer.count()) && found != Found::Held {
                        (self.choices, self.found) = (choices, found)
                    }
                }
                News::Out(out) => self.out = out,
                News::Drives(drives, at) => {
                    (self.drives, self.letters) = (Some(drives), at);
                    let making = self.making.as_ref();
                    if making.is_none_or(|m| m.asked.is_some()) {
                        self.leaving.clear()
                    }
                }
                News::Listed(count, kept) => self.listed_down(count, kept),
                News::Watching(watch) => self._watch = Some(watch),
                News::Changed => {
                    if self.making.is_none() {
                        self.own = apart::list_in(&self.data)
                    }
                    self.read_again();
                    self.look_at_others()
                }
                News::Kept(kept) => {
                    self.kept = kept;
                    self.read_again()
                }
                News::Heard(number, hear) => self.heard(number, hear),
            }
        }
        new
    }
    fn heard(&mut self, number: u128, hear: Hear) {
        // An answer to an older list says nothing about the one that was made
        // since. Nor does what a worker says of its own accord as it begins:
        // that its list is damaged is why another one is being made.
        let making = self.making.as_ref();
        let mine = making.is_none_or(|m| m.asked == Some(number));
        match hear {
            Hear::Never(drives, known) if mine => {
                self.making = None;
                self.list = if known {
                    List::Known(drives)
                } else {
                    List::Damaged
                }
            }
            Hear::Refused(_) if mine && making.is_some() => {
                (self.making, self.refused) = (None, true);
                self.engine.never(None);
            }
            Hear::NoWorker(_) => (self.making, self.list) = (None, List::Nobody),
            _ => {}
        }
    }
    /// Sable's own list is on the disk, or not. Then it is the engine's turn.
    fn listed_down(&mut self, count: u64, kept: bool) {
        self.changed |= kept;
        let Some(making) = self.making.as_mut().filter(|m| m.count == count) else {
            return;
        };
        if kept {
            self.own = apart::List {
                drives: making.entries.clone(),
                known: true,
            };
            let drives = making.entries.iter().filter_map(volume).collect();
            making.asked = Some(self.engine.never(Some(drives)))
        } else {
            (self.making, self.refused) = (None, true)
        }
        self.look()
    }
    /// Whether other drives are left alone since this was asked last.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }
    /// The user has chosen something. Says what holds now.
    pub fn choose(&mut self, what: Names) -> Choices {
        let old = self.choices;
        for (name, value) in &what {
            if let Some(value) = choices::value(value) {
                self.choices.take(name, value);
            }
        }
        let what = choices::changed(&old, &self.choices);
        let post = self.post.clone();
        let kept = move |kept| post.send(News::Kept(kept));
        self.writer.put(&self.data, what, kept);
        self.choices
    }
    /// Somebody who did not answer or ended the process is asked again, or
    /// everybody is.
    pub fn ask_again(&mut self, id: Option<String>) {
        let (post, data) = (self.post.clone(), self.data.clone());
        let all: Vec<String> = match id {
            Some(id) => vec![id],
            None => self.out.iter().map(|o| o.id.clone()).collect(),
        };
        self.out.retain(|o| !all.contains(&o.id));
        away(move || {
            let mut left = Left::read(Some(&data));
            all.iter().for_each(|id| left.remove_by(id));
            post.send(News::Changed)
        })
    }
    /// The list as the user has made it, confirmed or not.
    fn listed(&self) -> Vec<Entry> {
        if let Some(making) = &self.making {
            return making.entries.clone();
        }
        let mut all = self.own.drives.clone();
        if let List::Known(drives) = &self.list {
            for id in drives {
                let id = apart::written((id.guid, id.serial));
                let only = Entry::new(id, None, String::new());
                if !all.iter().any(|e| is_same(e, &only)) {
                    all.push(only)
                }
            }
        }
        all
    }
    /// The drive that this name stands for on the page.
    fn meant(&self, id: &str) -> Option<Entry> {
        let there = self.drives.iter().flatten().map(|v| v.entry.clone());
        let mut known = self.listed().into_iter().chain(there);
        let known = known.find(|e| e.key() == id);
        known.or_else(|| apart::meant(id).map(|_| Entry::new(id.into(), None, String::new())))
    }
    /// Whether it goes by its letter, and that is left alone in any case. It
    /// is not shown among those the user can choose.
    fn is_fixed(&self, entry: &Entry) -> bool {
        let always = |l| self.always.contains(&l);
        volume(entry).is_none() && entry.letter.is_some_and(always)
    }
    fn is_needed(&self, entry: &Entry) -> bool {
        let mut there = self.drives.iter().flatten();
        there.any(|v| v.needed && is_same(&v.entry, entry))
    }
    /// Leave this drive alone, or no longer.
    pub fn never(&mut self, id: &str, on: bool) {
        let known = self.own.known && matches!(self.list, List::Known(_));
        let Some(drive) = self.meant(id).filter(|_| known || self.making.is_some()) else {
            return;
        };
        let mut entries = self.listed();
        entries.retain(|e| !is_same(e, &drive));
        self.leaving.retain(|e| !is_same(e, &drive));
        if on {
            entries.push(drive)
        } else {
            self.leaving.push(drive)
        }
        self.send(entries)
    }
    /// The whole list, said again because the old one could not be read.
    pub fn never_only(&mut self, ids: &[String]) {
        let mut entries: Vec<Entry> = ids.iter().filter_map(|id| self.meant(id)).collect();
        // What the page does not show was not left out by the user.
        let hidden = self.own.drives.iter().filter(|e| self.is_fixed(e));
        let hidden = hidden.filter(|e| !entries.iter().any(|o| is_same(o, e)));
        let hidden: Vec<Entry> = hidden.cloned().collect();
        entries.extend(hidden);
        self.send(entries)
    }
    /// Try to reach the engine once more.
    pub fn ask_engine(&mut self) {
        self.list = List::Asked;
        self.engine.never(None);
    }
    fn send(&mut self, mut entries: Vec<Entry>) {
        entries.retain(|e| !self.is_needed(e));
        self.count += 1;
        self.refused = false;
        *held(&self.waits) = Some((self.count, entries.clone()));
        self.making = Some(Making {
            count: self.count,
            entries,
            asked: None,
        });
        let (post, data, waits) = (self.post.clone(), self.data.clone(), self.waits.clone());
        away(move || {
            // Whoever comes first writes the newest, and the others nothing.
            static ONE: Mutex<()> = Mutex::new(());
            let _alone = held(&ONE);
            let Some((count, entries)) = held(&waits).take() else {
                return;
            };
            let kept = apart::keep(&data, entries);
            if let Err(e) = &kept {
                eprintln!("The page of Files: the drives that are left alone: {e}")
            }
            post.send(News::Listed(count, kept.is_ok()))
        })
    }
    /// The drives on the page, by their letters. Those that are not there come
    /// last.
    fn rows(&self, there: &[Volume]) -> Vec<Value> {
        let listed: Vec<Entry> = self.listed();
        let at = |e: &Entry| self.letters.iter().find(|l| l.0 == e.key()).map(|l| l.1);
        let mut rows: Vec<(Option<char>, Value)> = vec![];
        for v in there {
            let is = listed.iter().any(|e| is_same(e, &v.entry));
            rows.push((
                v.entry.letter,
                json!({"id":v.entry.key(),"name":v.entry.name,"kind":v.kind,"never":is,
                    "needed":v.needed}),
            ))
        }
        let on = listed.iter().map(|e| (e, true));
        for (e, on) in on.chain(self.leaving.iter().map(|e| (e, false))) {
            if self.is_fixed(e) || there.iter().any(|v| is_same(&v.entry, e)) {
                continue;
            }
            let at = at(e);
            let name = Some(&e.name).filter(|n| !n.is_empty());
            let kind = if at.is_some() { "apart" } else { "away" };
            rows.push((
                at,
                json!({"id":e.key(),"name":name,"kind":kind,"never":on,"needed":false}),
            ))
        }
        rows.sort_by_key(|(at, _)| (at.is_none(), *at));
        rows.into_iter().map(|r| r.1).collect()
    }
    /// All of it, for the page.
    pub fn state(&self) -> Value {
        let drives = self.drives.as_deref().map(|there| self.rows(there));
        let out = |o: &Out| json!({"id":o.id,"name":o.name,"file":o.file.to_string_lossy()});
        let list = match self.list {
            _ if self.making.is_some() => "known",
            List::Nobody => "nobody",
            _ if !self.own.known => "damaged",
            List::Asked => "asked",
            List::Known(_) => "known",
            List::Damaged => "damaged",
        };
        json!({
            "choices":choices::written(&self.choices),
            "found":match self.found {
                Found::Whole => "whole",
                Found::Copied => "copied",
                Found::Lost => "lost",
                Found::Held => "held",
            },
            "kept":self.kept,
            "drives":drives,
            "alone":self.always,
            "list":list,
            // Nothing at all is changed before the list is made again.
            "stopped":matches!(self.list, List::Damaged) && self.making.is_none(),
            "refused":self.refused,
            "out":self.out.iter().map(out).collect::<Vec<_>>(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fileops::{guard::Guard, work, Real};

    /// Two drives that are not there.
    const STICK: &str = "0000000000000000000000000000002a-0000000000000007";
    const OTHER: &str = "0000000000000000000000000000002b-0000000000000008";
    /// Until a list that was made is in both places, or is refused.
    fn finish(page: &mut Page) {
        let end = Instant::now() + Duration::from_secs(20);
        while page.making.is_some() {
            assert!(Instant::now() < end, "{:#}", page.state());
            page.take_news();
            std::thread::sleep(Duration::from_millis(5))
        }
    }

    /// A folder below the system's temporary one, and an engine that cannot
    /// reach anything outside of it.
    struct Room {
        dir: PathBuf,
        workers: Arc<Mutex<Vec<std::thread::JoinHandle<()>>>>,
    }
    impl Room {
        fn new(name: &str) -> Self {
            let id = platform_win::agents::unique().unwrap();
            let temp = std::fs::canonicalize(std::env::temp_dir()).unwrap();
            let dir = temp.join(format!("sable-files-page-{name}-{id}"));
            std::fs::create_dir_all(fileops::work::home(&dir)).unwrap();
            Self {
                dir,
                workers: Arc::default(),
            }
        }
        fn page(&self) -> Page {
            let (dir, workers) = (self.dir.clone(), self.workers.clone());
            Page::open(self.dir.clone(), move || {
                let guard = Guard::only(&dir).map_err(|_| io::ErrorKind::NotFound)?;
                let home = work::home(&dir);
                let worker = std::thread::spawn(move || {
                    let sys = Arc::new(Real::new(guard));
                    work::run(sys, &home, Duration::from_millis(300)).unwrap();
                });
                workers.lock().unwrap().push(worker);
                Ok(())
            })
        }
        /// Until no worker is left.
        fn is_quiet(&self) {
            loop {
                let next = self.workers.lock().unwrap().pop();
                match next {
                    Some(worker) => worker.join().unwrap(),
                    None => return,
                }
            }
        }
    }
    impl Drop for Room {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
    fn until(page: &mut Page, is: impl Fn(&Value) -> bool) -> Value {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            page.take_news();
            let state = page.state();
            if is(&state) {
                return state;
            }
            assert!(Instant::now() < end, "{state:#}");
            std::thread::sleep(Duration::from_millis(5))
        }
    }
    fn known(state: &Value) -> bool {
        state["list"] == "known" && state["drives"].is_array()
    }
    fn never(state: &Value) -> Vec<&Value> {
        let drives = state["drives"].as_array().unwrap().iter();
        drives.filter(|d| d["never"] == true).collect()
    }

    #[test]
    fn the_drives_that_are_left_alone_are_in_both_lists() {
        let room = Room::new("never");
        let mut page = room.page();
        let state = until(&mut page, known);
        assert!(never(&state).is_empty());
        let row = |state: &Value, id: &str| {
            let mut rows = state["drives"].as_array().unwrap().iter();
            rows.find(|d| d["id"] == id).cloned()
        };
        // Those that nobody can do without cannot be chosen.
        let windows = std::env::var_os("SystemRoot").unwrap();
        let letter = apart::letter_of(Path::new(&windows)).unwrap();
        let system = listing::numbers(Path::new(&format!(r"{letter}:\"))).unwrap();
        let system = apart::written(system);
        assert_eq!(row(&state, &system).unwrap()["needed"], true);
        page.never(&system, true);
        assert!(never(&page.state()).is_empty());
        finish(&mut page);
        page.take_changed();

        // A stick, and a drive that does not answer. No drive has its letter.
        let used = listing::drives();
        let free = |l: &char| used.iter().all(|d| d.letter != *l);
        let mut free = ('G'..='Z').rev().filter(free);
        let (free, silent) = (free.next().unwrap(), free.next().unwrap());
        let named =
            |id: &str, letter| Entry::new(id.into(), Some(letter), format!("A drive ({letter}:)"));
        let volume = |entry| Volume {
            entry,
            kind: "removable",
            needed: false,
        };
        // Played here, for a test plugs nothing in.
        let there = vec![volume(named(STICK, free)), volume(named("", silent))];
        page.post.send(News::Drives(there, vec![]));
        let by_letter = format!("{silent}:");
        until(&mut page, |s| row(s, &by_letter).is_some());
        page.never(STICK, true);
        // It is shown at once.
        assert_eq!(row(&page.state(), STICK).unwrap()["never"], true);
        finish(&mut page);
        assert!(!page.refused && page.take_changed() && !page.take_changed());
        let own = || apart::list_in(&room.dir).drives;
        assert_eq!(own(), [named(STICK, free)]);
        let engines = |page: &Page| match &page.list {
            List::Known(all) => all.len(),
            _ => panic!(),
        };
        assert_eq!(engines(&page), 1);
        let away = until(&mut page, |s| row(s, &by_letter).is_none());
        assert_eq!(row(&away, STICK).unwrap()["kind"], "away");
        // The engine has no use for a letter, and Sable has. One that no drive
        // has cannot be chosen.
        page.never(&by_letter, true);
        assert!(page.making.is_none());
        let there = vec![volume(named("", silent))];
        page.post.send(News::Drives(there, vec![]));
        until(&mut page, |s| row(s, &by_letter).is_some());
        page.never(&by_letter, true);
        finish(&mut page);
        assert_eq!((own().len(), engines(&page)), (2, 1));
        drop(page);
        room.is_quiet();
        let mut page = room.page();
        let state = until(&mut page, |s| known(s) && never(s).len() == 2);
        let name = format!("A drive ({free}:)");
        assert_eq!(never(&state)[0]["name"], name);
        // Off the list its row stays until the drives have been looked at.
        page.never(&by_letter, false);
        assert_eq!(row(&page.state(), &by_letter).unwrap()["never"], false);
        until(&mut page, |s| row(s, &by_letter).is_none());
        finish(&mut page);
        assert_eq!(own().len(), 1);
        drop(page);
        room.is_quiet();
        // What only the engine knows of is shown as well, and nothing is lost
        // when the list is made from it.
        for file in ["left-alone.json", "left-alone.backup.json"] {
            std::fs::remove_file(room.dir.join(file)).unwrap()
        }
        let mut page = room.page();
        let state = until(&mut page, |s| known(s) && never(s).len() == 1);
        assert_eq!(row(&state, STICK).unwrap()["name"], Value::Null);
        drop(page);
        room.is_quiet()
    }
    /// Whoever has Sable already finds `D:` in the list, and can take it off.
    #[test]
    fn d_of_an_older_profile_is_a_drive_like_any_other_in_the_list() {
        let room = Room::new("older-user");
        std::fs::write(room.dir.join("state.json"), "{}").unwrap();
        apart::write_first(&room.dir).unwrap();
        let keys = || {
            let list = apart::list_in(&room.dir);
            list.drives.iter().map(Entry::key).collect::<Vec<_>>()
        };
        let mut page = room.page();
        // As in a release.
        page.always.clear();
        let state = until(&mut page, |s| known(s) && never(s).len() == 1);
        assert_eq!(never(&state)[0]["id"], "D:");
        assert_eq!(state["alone"], json!([]));
        // Another one beside it changes nothing about it.
        page.never(STICK, true);
        finish(&mut page);
        assert_eq!(keys(), ["D:", STICK]);
        page.never("D:", false);
        finish(&mut page);
        assert_eq!(keys(), [STICK]);
        // And it stays off, also once Sable starts again.
        apart::write_first(&room.dir).unwrap();
        assert_eq!(keys(), [STICK]);
        drop(page);
        room.is_quiet()
    }
    /// A test leaves it alone in any case, so there is no switch for it. The
    /// list has it all the same, whatever is chosen here.
    #[test]
    fn d_stays_in_the_list_of_an_older_profile() {
        let room = Room::new("older");
        std::fs::write(room.dir.join("state.json"), "{}").unwrap();
        let keys = || {
            let list = apart::list_in(&room.dir);
            list.drives.iter().map(Entry::key).collect::<Vec<_>>()
        };
        assert_eq!(keys(), ["D:"]);
        let mut page = room.page();
        let state = until(&mut page, known);
        assert!(never(&state).is_empty());
        assert_eq!(state["alone"], json!(["D"]));
        page.never(STICK, true);
        finish(&mut page);
        assert_eq!(keys(), ["D:", STICK]);
        page.never_only(&[]);
        finish(&mut page);
        assert_eq!(keys(), ["D:"]);
        drop(page);
        room.is_quiet()
    }
    /// An empty list and one that nobody can read are not the same. The
    /// second keeps every file as it is until it is said again.
    #[test]
    fn a_list_that_cannot_be_read_is_said_to_be_and_made_anew() {
        let room = Room::new("damaged");
        let mut page = room.page();
        until(&mut page, known);
        page.never(STICK, true);
        finish(&mut page);
        drop(page);
        room.is_quiet();
        // Sable's own one. The copy still names the drive.
        std::fs::write(room.dir.join("left-alone.json"), "{").unwrap();
        let mut page = room.page();
        let damaged = |s: &Value| s["list"] == "damaged" && s["drives"].is_array();
        let state = until(&mut page, damaged);
        assert_eq!((never(&state).len(), &state["stopped"]), (1, &json!(false)));
        page.never(STICK, false);
        assert_eq!(page.state()["list"], "damaged");
        page.never_only(&[STICK.into()]);
        finish(&mut page);
        assert!(known(&page.state()) && apart::list_in(&room.dir).known);
        drop(page);
        room.is_quiet();
        let home = work::home(&room.dir);
        for file in std::fs::read_dir(&home).unwrap().flatten() {
            if file.metadata().unwrap().is_file() && file.metadata().unwrap().len() > 24 {
                let mut bytes = std::fs::read(file.path()).unwrap();
                let end = bytes.len().min(400);
                bytes[20..end].iter_mut().for_each(|b| *b ^= 0x5a);
                std::fs::write(file.path(), bytes).unwrap()
            }
        }
        let mut page = room.page();
        let state = until(&mut page, damaged);
        assert_eq!((never(&state).len(), &state["stopped"]), (1, &json!(true)));
        // One switch alone does not say that the rest of the list is empty.
        page.never(OTHER, true);
        assert_eq!(page.state()["list"], "damaged");
        page.never_only(&[OTHER.into()]);
        finish(&mut page);
        let state = until(&mut page, known);
        assert_eq!((never(&state).len(), &state["stopped"]), (1, &json!(false)));
        assert_eq!(never(&state)[0]["id"], OTHER);
        drop(page);
        room.is_quiet();
        let mut page = room.page();
        until(&mut page, |s| known(s) && never(s).len() == 1);
        drop(page);
        room.is_quiet()
    }
    #[test]
    fn without_an_engine_the_page_says_so() {
        let room = Room::new("nobody");
        let mut page = Page::open(room.dir.clone(), || Err(io::ErrorKind::NotFound.into()));
        let state = until(&mut page, |s| s["list"] == "nobody");
        assert_eq!(state["choices"]["hidden"], false);
        page.never(STICK, true);
        assert_eq!(page.state()["list"], "nobody");
        assert!(apart::list_in(&room.dir).drives.is_empty())
    }
    /// Two windows side by side: Files with its keys, and Settings.
    #[test]
    fn what_a_key_changes_in_files_is_seen_and_quick_clicks_all_count() {
        let room = Room::new("both");
        let mut page = room.page();
        until(&mut page, |_| true);
        let end = Instant::now() + Duration::from_secs(10);
        while page._watch.is_none() && Instant::now() < end {
            until(&mut page, |_| true);
            std::thread::sleep(Duration::from_millis(5))
        }
        let on = |name: &str, on: bool| json!({name:on}).as_object().unwrap().clone();
        choices::write(&room.dir, on("hidden", true)).unwrap();
        until(&mut page, |s| s["choices"]["hidden"] == true);
        for i in 0..31 {
            page.choose(on("tabs", i % 2 == 0));
            page.take_news();
            assert_eq!(page.state()["choices"]["tabs"], i % 2 == 0);
            std::thread::sleep(Duration::from_millis(3))
        }
        // What means nothing here is not written.
        page.choose(on("nothing", true));
        std::thread::sleep(Duration::from_millis(300));
        let state = until(&mut page, |_| true);
        assert_eq!(
            (&state["choices"]["tabs"], &state["kept"]),
            (&json!(true), &json!(true))
        );
        let (now, _) = choices::read(&room.dir);
        assert!(now.tabs && now.hidden);
        drop(page);
        room.is_quiet()
    }
    #[test]
    fn a_drive_is_known_by_what_the_engine_knows_it_by() {
        let (guid, serial) = listing::numbers(Path::new(r"C:\")).unwrap();
        assert!(guid != 0 && serial != 0);
        let entry = Entry::new(apart::written((guid, serial)), None, String::new());
        assert_eq!(super::volume(&entry), Some(VolumeId { guid, serial }));
        assert_eq!(listing::numbers(Path::new(r"D:\")), None)
    }
    /// What a worker says while a list is being made, in every order,
    /// and a list that cannot be written: the page always comes to an end.
    #[test]
    fn a_list_being_made_always_comes_to_an_end() {
        let room = Room::new("ends");
        let mut page = room.page();
        until(&mut page, known);
        let making = |page: &Page| page.making.is_some();
        // Damaged by its own accord in the middle, again and again.
        page.never(STICK, true);
        let end = Instant::now() + Duration::from_secs(20);
        while making(&page) {
            assert!(Instant::now() < end, "it hangs: {:#}", page.state());
            page.heard(0, Hear::Never(vec![], false));
            page.take_news();
            std::thread::sleep(Duration::from_millis(2))
        }
        assert!(matches!(page.list, List::Known(_)) && !page.refused);
        assert!(apart::list_in(&room.dir)
            .drives
            .iter()
            .any(|d| d.key() == STICK));
        // Its own list cannot be written: not said to be kept.
        let copy = room.dir.join("left-alone.backup.json");
        let _ = std::fs::remove_file(&copy);
        std::fs::create_dir(&copy).unwrap();
        page.never(OTHER, true);
        page.heard(0, Hear::Never(vec![], false));
        finish(&mut page);
        assert!(
            page.refused
                && !apart::list_in(&room.dir)
                    .drives
                    .iter()
                    .any(|d| d.key() == OTHER)
        );
        let state = page.state();
        assert!(!never(&state).iter().any(|d| d["id"] == OTHER), "{state:#}");
        std::fs::remove_dir(&copy).unwrap();
        // Nobody answers any more, before and after it is on the disk.
        page.never(OTHER, true);
        page.heard(9, Hear::NoWorker(0));
        assert!(!making(&page) && page.state()["list"] == "nobody");
        drop(page);
        room.is_quiet()
    }
}
