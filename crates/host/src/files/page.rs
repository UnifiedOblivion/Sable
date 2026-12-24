//! What the page of Files in Settings shows and changes: what was chosen, the
//! drives that are never changed, and who is left out of the menu.
//!
//! It is there while that page is on screen, and at no other time. Whatever
//! may wait is asked on a thread of its own: the drives, the libraries of
//! other makers, and the engine, which has the list of drives and is the only
//! one that can say whether it could be read.
use super::{
    choices::{self, Found, Names, Writer},
    guest::left::Left,
};
use ::files::Choices;
use fileops::{client::Client, sys::VolumeId, talk::Hear};
use platform_win::listing::{self, Drive, DriveKind, Watch};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    io,
    path::PathBuf,
    sync::{atomic::AtomicBool, mpsc, Arc},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::{PostThreadMessageW, WM_APP},
};

/// Something was read, or the engine has answered.
pub const NEWS: u32 = WM_APP + 73;
/// A drive that has not answered by then cannot be chosen.
const ANSWERS: Duration = Duration::from_secs(4);

/// A drive that is there now.
struct Volume {
    name: String,
    kind: &'static str,
    /// None where it did not answer, or has nothing to be known by.
    id: Option<VolumeId>,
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
    Drives(Vec<Volume>),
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
/// The drives that are never changed, as the engine has them.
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
    /// What the drives in the list were called when they were put into it.
    names: HashMap<String, String>,
    engine: Client,
    list: List,
    /// The list that was made here last and is not confirmed yet.
    sent: Option<(u128, Vec<VolumeId>)>,
    /// The engine did not take it.
    refused: bool,
    _watch: Option<Watch>,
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
fn written(id: VolumeId) -> String {
    format!("{:032x}-{:016x}", id.guid, id.serial)
}
fn meant(text: &str) -> Option<VolumeId> {
    let (guid, serial) = text.split_once('-')?;
    Some(VolumeId {
        guid: u128::from_str_radix(guid, 16).ok()?,
        serial: u64::from_str_radix(serial, 16).ok()?,
    })
    .filter(|id| (id.guid, id.serial) != (0, 0))
}
/// The drives there are, each asked for its name and its numbers. One that
/// does not answer keeps the others waiting only so long.
fn drives() -> Vec<Volume> {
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
        name: ::files::words::drive(&d.label, d.letter),
        kind: kind(d),
        id: id
            .map(|(guid, serial)| VolumeId { guid, serial })
            .filter(|id| (id.guid, id.serial) != (0, 0)),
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
        let names = choices::drives(&data);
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
            names,
            engine,
            list: List::Asked,
            sent: None,
            refused: false,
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
        let post = self.post.clone();
        away(move || post.send(News::Drives(drives())))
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
                News::Drives(drives) => self.drives = Some(drives),
                News::Watching(watch) => self._watch = Some(watch),
                News::Changed => {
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
        // since.
        let mine = self.sent.as_ref().is_none_or(|s| s.0 == number);
        match hear {
            Hear::Never(drives, known) if mine || !known => {
                self.sent = None;
                self.list = if known {
                    List::Known(drives)
                } else {
                    List::Damaged
                }
            }
            Hear::Refused(_) if mine && self.sent.is_some() => {
                (self.sent, self.refused) = (None, true);
                self.engine.never(None);
            }
            Hear::NoWorker(_) => (self.sent, self.list) = (None, List::Nobody),
            _ => {}
        }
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
    fn listed(&self) -> Option<&[VolumeId]> {
        match (&self.sent, &self.list) {
            (Some((_, drives)), _) | (None, List::Known(drives)) => Some(drives),
            _ => None,
        }
    }
    /// Never change this drive, or change it again.
    pub fn never(&mut self, id: &str, on: bool) {
        let (Some(id), Some(listed)) = (meant(id), self.listed()) else {
            return;
        };
        let mut drives = listed.to_vec();
        drives.retain(|d| !d.either(&id));
        if on {
            drives.push(id)
        }
        self.send(drives)
    }
    /// The whole list, said again because the old one could not be read.
    pub fn never_only(&mut self, ids: &[String]) {
        self.send(ids.iter().filter_map(|id| meant(id)).collect())
    }
    /// Try to reach the engine once more.
    pub fn ask_engine(&mut self) {
        self.list = List::Asked;
        self.engine.never(None);
    }
    fn send(&mut self, drives: Vec<VolumeId>) {
        let there = self.drives.iter().flatten();
        let there = there.filter_map(|v| Some((written(v.id?), v.name.clone())));
        self.names.extend(there);
        let listed: Vec<String> = drives.iter().map(|d| written(*d)).collect();
        self.names.retain(|id, _| listed.contains(id));
        let (data, names) = (self.data.clone(), self.names.clone());
        away(move || {
            if let Err(e) = choices::call_drives(&data, &names) {
                eprintln!("The page of Files: names of drives: {e}")
            }
        });
        self.refused = false;
        self.sent = Some((self.engine.never(Some(drives.clone())), drives))
    }
    /// All of it, for the page.
    pub fn state(&self) -> Value {
        let listed = self.listed().unwrap_or_default();
        let there = self.drives.as_deref().unwrap_or_default();
        let is = |id: &VolumeId| listed.iter().any(|l| l.either(id));
        let mut drives: Vec<Value> = there
            .iter()
            .map(|v| {
                json!({"id":v.id.map(written),"name":v.name,"kind":v.kind,"here":true,
                    "never":v.id.is_some_and(|id| is(&id))})
            })
            .collect();
        let away = |id: &&VolumeId| !there.iter().any(|v| v.id.is_some_and(|v| v.either(id)));
        if self.drives.is_some() {
            drives.extend(listed.iter().filter(away).map(|id| {
                let id = written(*id);
                json!({"name":self.names.get(&id),"id":id,"kind":"away","here":false,"never":true})
            }))
        }
        let out = |o: &Out| json!({"id":o.id,"name":o.name,"file":o.file.to_string_lossy()});
        let list = match self.list {
            _ if self.sent.is_some() => "known",
            List::Asked => "asked",
            List::Known(_) => "known",
            List::Damaged => "damaged",
            List::Nobody => "nobody",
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
            "drives":self.drives.is_some().then_some(drives),
            "alone":listing::left_alone(),
            "list":list,
            "refused":self.refused,
            "out":self.out.iter().map(out).collect::<Vec<_>>(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fileops::{guard::Guard, work, Real};
    use std::{path::Path, sync::Mutex};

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
    fn the_drives_that_are_never_changed_are_the_engines_own_list() {
        let room = Room::new("never");
        let mut page = room.page();
        let state = until(&mut page, known);
        assert!(never(&state).is_empty());
        let drives = state["drives"].as_array().unwrap();
        assert!(drives
            .iter()
            .all(|d| !d["name"].as_str().unwrap().contains("(D:)")));
        let system = drives
            .iter()
            .find(|d| d["name"].as_str().unwrap().ends_with("(C:)"))
            .unwrap();
        let (id, name) = (system["id"].as_str().unwrap(), system["name"].clone());
        page.never(id, true);
        // It is shown at once, and the engine confirms it.
        assert_eq!(never(&page.state()).len(), 1);
        until(&mut page, |_| true);
        let end = Instant::now() + Duration::from_secs(10);
        while page.sent.is_some() && Instant::now() < end {
            until(&mut page, |_| true);
            std::thread::sleep(Duration::from_millis(5))
        }
        assert!(page.sent.is_none() && !page.refused);
        // Another drive that is not there today stays in it.
        page.never("0000000000000000000000000000002a-0000000000000007", true);
        until(&mut page, |s| never(s).len() == 2);
        while page.sent.is_some() {
            page.take_news();
            std::thread::sleep(Duration::from_millis(5))
        }
        drop(page);
        room.is_quiet();
        let mut page = room.page();
        let state = until(&mut page, |s| known(s) && never(s).len() == 2);
        let names: Vec<&Value> = never(&state).iter().map(|d| &d["name"]).collect();
        assert_eq!(names, [&name, &Value::Null]);
        assert_eq!(never(&state)[1]["here"], false);
        page.never(id, false);
        until(&mut page, |s| never(s).len() == 1);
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
        page.never("0000000000000000000000000000002a-0000000000000007", true);
        while page.sent.is_some() {
            page.take_news();
            std::thread::sleep(Duration::from_millis(5))
        }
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
        let state = until(&mut page, |s| {
            s["list"] == "damaged" && s["drives"].is_array()
        });
        assert!(never(&state).is_empty());
        // One switch alone does not say that the rest of the list is empty.
        page.never("0000000000000000000000000000002a-0000000000000007", true);
        assert_eq!(page.state()["list"], "damaged");
        page.never_only(&["0000000000000000000000000000002a-0000000000000007".into()]);
        let state = until(&mut page, |s| known(s) && !never(s).is_empty());
        assert_eq!(never(&state).len(), 1);
        while page.sent.is_some() {
            page.take_news();
            std::thread::sleep(Duration::from_millis(5))
        }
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
        page.never("0000000000000000000000000000002a-0000000000000007", true);
        assert_eq!(page.state()["list"], "nobody")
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
        let id = VolumeId { guid, serial };
        assert_eq!(meant(&written(id)), Some(id));
        assert_eq!(meant("0-0"), None);
        assert_eq!(meant("x"), None);
        assert_eq!(listing::numbers(Path::new(r"D:\")), None)
    }
}
