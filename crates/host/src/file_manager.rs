//! Folders that other programs send to File Explorer, handed to the program
//! this PC opens folders with, while the setting is on.
use super::files::take::{carry_out, End, Listening, Wish};
use super::*;
use platform_win::folders::{
    claim::{who, Class, Standing},
    keys::Over,
    Watch,
};
use std::path::Path;

/// A folder window that was hidden stays with File Explorer after all, so
/// the Dock has one more window to show.
pub const KEPT: u32 = WM_APP + 71;
/// A process that was to change who opens folders has ended, or Sable has
/// given up putting them right.
pub const FOLDERS: u32 = WM_APP + 72;

/// What the page of Files in Settings asks for.
#[derive(Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "what", rename_all = "snake_case")]
pub enum FilesChange {
    /// Some of what is chosen for its windows, by name.
    Choose {
        patch: serde_json::Map<String, serde_json::Value>,
    },
    /// Leave this drive alone, or no longer.
    Never { id: String, on: bool },
    /// The whole list of those, because the old one could not be read.
    NeverOnly { ids: Vec<String> },
    /// The engine did not answer, and is asked once more.
    AskEngine,
    /// Somebody who was left out of the menu, or everybody who was.
    AskAgain { id: Option<String> },
    /// The window is in use again. Drives may have come and gone.
    Look,
}
/// The watch on File Explorer's windows. With the setting off there is none:
/// no thread, no hook and nothing registered.
pub struct Handover<W = Watch> {
    watch: Option<W>,
    /// Only where folders open in Sable itself.
    here: Option<files::Here>,
    /// Hears when another program leaves nobody to open folders. Only while
    /// this Sable has them.
    listening: Option<Listening>,
    /// Folders are being taken, or given back, by a process of its own.
    work: Option<live::Worker<End>>,
    /// Why the last of these did not come about.
    trouble: Option<&'static str>,
    /// The page of Files in Settings, while it is on screen.
    page: Option<files::page::Page>,
    /// As if folders opened in Sable, with nobody told of it.
    #[cfg(test)]
    pub pretends: bool,
    /// The folders a test would have opened, and what it would have shown in
    /// the folder it lies in.
    #[cfg(test)]
    pub asked: [Vec<std::path::PathBuf>; 2],
    /// Where a test has written down what somebody chose for Files.
    #[cfg(test)]
    pub data: Option<std::path::PathBuf>,
}
impl<W> Default for Handover<W> {
    fn default() -> Self {
        Self {
            watch: None,
            here: None,
            listening: None,
            work: None,
            trouble: None,
            page: None,
            #[cfg(test)]
            pretends: false,
            #[cfg(test)]
            asked: Default::default(),
            #[cfg(test)]
            data: None,
        }
    }
}
impl<W> Handover<W> {
    /// Start or stop as the setting says. A proof, which is not `live`,
    /// never touches anyone's windows. With no watch yet, a copy of Sable that
    /// was ended may have left a window hidden, whatever the setting is now.
    fn sync(
        &mut self,
        wanted: bool,
        live: bool,
        recover: impl FnOnce(),
        start: impl FnOnce() -> Option<W>,
    ) {
        if live && self.watch.is_none() {
            recover()
        }
        if !live || !wanted {
            self.watch = None
        } else if self.watch.is_none() {
            self.watch = start()
        }
    }
}
impl Handover {
    /// What to say where verbs of Sable's that start nothing are not put right
    /// any more.
    fn given_up(&self) -> Option<&'static str> {
        match self.listening.as_ref()?.gave_up()? {
            Over::Refused => Some(NOT_ALLOWED),
            Over::Undone | Over::Told => Some(UNDONE),
        }
    }
    /// A window of some program has appeared.
    pub fn appeared(&self, window: isize) {
        if let Some(watch) = &self.watch {
            watch.appeared(window)
        }
    }
}
impl App {
    /// The same Files window and settings as Win+E, without taking over
    /// associations or starting the Explorer watcher.
    pub fn open_sable_files(&mut self) {
        if !self.bar.writable || cfg!(test) {
            return;
        }
        if platform_win::pipe::elevated() {
            self.notice("Sable Files isn’t available while Sable runs as administrator.");
            return;
        }
        if !native::hand_off(native::OpenFailure::Files, || {
            let request = files::serve::Errand::within(files::serve::LIMIT);
            files::show::show_alone(&files::ask::Ask::Home, request.number)
        }) {
            self.notice(native::OpenFailure::message(
                native::OpenFailure::Files as usize,
            ));
        }
    }
    /// Folders open in Sable, for somebody who chose that. What only a file
    /// manager in the shell can do is there for them and unseen by others.
    pub fn uses_files(&self) -> bool {
        #[cfg(test)]
        if self.handover.pretends {
            return true;
        }
        self.handover.here.is_some()
    }
    /// The folder where it is written down what the user has chosen for the
    /// windows of Files.
    #[cfg(not(test))]
    pub fn files_data(&self) -> Option<std::path::PathBuf> {
        platform_win::storage::data_dir()
    }
    /// A test never goes by what the user of this PC has chosen.
    #[cfg(test)]
    pub fn files_data(&self) -> Option<std::path::PathBuf> {
        self.handover.data.clone()
    }
    /// Open a folder in the program that opens folders here. False when it
    /// cannot be opened at all.
    #[cfg(not(test))]
    pub fn open_folder(&mut self, folder: &Path) -> bool {
        folders::open(folder)
    }
    /// Show a file or a folder where it lies, in the same program.
    #[cfg(not(test))]
    pub fn show_in_folder(&mut self, path: &Path) -> bool {
        native::show_in_folder(path)
    }
    /// A test asks for a window and gets none: it would be on the screen of
    /// whoever sits at this PC.
    #[cfg(test)]
    pub fn open_folder(&mut self, folder: &Path) -> bool {
        self.handover.asked[0].push(folder.into());
        true
    }
    #[cfg(test)]
    pub fn show_in_folder(&mut self, path: &Path) -> bool {
        self.handover.asked[1].push(path.into());
        true
    }
    /// At start, when the setting changes, and when folders are taken or
    /// given back.
    pub fn sync_handover(&mut self) {
        let live = self.bar.writable;
        // The watch asks who opens folders, so whoever does is there first.
        let held = live && files::held_here();
        if !held {
            self.handover.here = None
        } else if self.handover.here.is_none() {
            self.handover.here = files::Here::new()
        }
        let shell = unsafe { GetCurrentThreadId() };
        if !held {
            self.handover.listening = None
        } else if self.handover.listening.is_none() {
            self.handover.listening = Listening::new(move || unsafe {
                let _ = PostThreadMessageW(shell, FOLDERS, WPARAM(0), LPARAM(0));
            })
        }
        let kept = move || unsafe {
            let _ = PostThreadMessageW(shell, KEPT, WPARAM(0), LPARAM(0));
        };
        let start = || Watch::new(kept);
        let wanted = held || self.bar.prefs.replace_explorer;
        self.handover.sync(wanted, live, folders::recover, start);
        self.sync_files()
    }
    /// Once at start: take folders again after a rest, put right what was left
    /// half done, and have somebody watch over them until this Sable ends.
    /// A Sable that never had folders finds nothing in one look, and no
    /// thread or process is started for it.
    pub fn look_after_folders(&mut self) {
        if !self.bar.writable || !files::take::is_known() {
            return;
        }
        // It listens before Windows is told to ask it.
        self.handover.here = self.handover.here.take().or_else(files::Here::new);
        self.change_folders(|| {
            let again = files::take::needs_again();
            files::watch_over(again);
            if again {
                carry_out(Wish::Again)
            } else {
                End::Done
            }
        })
    }
    /// The switch in Settings.
    pub fn open_folders_here(&mut self, on: bool) {
        if !on {
            return self.change_folders(|| carry_out(Wish::GiveBack));
        }
        // It listens before Windows is told to ask it.
        let here = self.handover.here.take().or_else(files::Here::new);
        let probe = here.as_ref().map(files::Here::probe);
        self.handover.here = here;
        self.change_folders(move || {
            let Some(probe) = probe else {
                return End::Refused;
            };
            files::watch_over(true);
            let end = carry_out(Wish::Take);
            if end == End::Done && !probe.arrives() {
                carry_out(Wish::GiveBack);
                return End::Unheard;
            }
            end
        })
    }
    /// "Repair" in Settings: write again what is missing. What somebody else
    /// has taken is only taken back because it was asked for here.
    pub fn repair_folders(&mut self) {
        let Standing::Held { lost, .. } = files::take::standing() else {
            return;
        };
        if lost.is_empty() {
            self.change_folders(|| carry_out(Wish::Again))
        } else {
            self.open_folders_here(true)
        }
    }
    fn change_folders(&mut self, work: impl FnOnce() -> End + Send + 'static) {
        if !self.bar.writable || self.handover.work.is_some() {
            return;
        }
        self.handover.trouble = None;
        self.handover.work = live::Worker::start(FOLDERS, work).ok();
        self.folders_shown_again()
    }
    /// That has ended, one way or the other.
    pub fn folders_changed(&mut self) {
        let Some(work) = self.handover.work.take_if(|work| work.is_finished()) else {
            if let Some(why) = self.handover.given_up() {
                self.handover.trouble = Some(why);
                self.folders_shown_again()
            }
            return;
        };
        let end = work.join().unwrap_or(End::Failed);
        self.handover.trouble = trouble(end, &files::take::standing());
        // Somebody has asked for it, so it is tried again from here on.
        self.handover.listening.take_if(|it| it.gave_up().is_some());
        self.sync_handover();
        self.folders_shown_again()
    }
    /// Its page is on screen, or no longer. It has to do with the engine and
    /// the drives, so nothing of it is there at any other time.
    pub fn sync_file_page(&mut self, on: bool) {
        if !on || !self.bar.writable {
            self.handover.page = None
        } else if self.handover.page.is_none() {
            let data = platform_win::storage::data_dir();
            self.handover.page = data.map(|d| files::page::Page::open(d, files_work::start))
        }
    }
    /// What it shows. Null in a proof.
    pub fn file_page(&self) -> serde_json::Value {
        let page = self.handover.page.as_ref();
        page.map_or(serde_json::Value::Null, files::page::Page::state)
    }
    pub fn file_page_news(&mut self) {
        let Some(page) = &mut self.handover.page else {
            return;
        };
        self.ui.dirty |= page.take_news();
        if page.take_changed() {
            self.drives_left_alone()
        }
    }
    /// Other drives are left alone than before. What was found on them goes,
    /// and what is on the others is looked for.
    fn drives_left_alone(&mut self) {
        self.bar.files = Some(live::FileWorker::new(self.bar.prefs.clone()));
        self.ui.search_elsewhere();
        self.ui.invalidate_imports()
    }
    /// The user has changed something on it.
    pub fn change_files(&mut self, what: FilesChange) {
        let Some(page) = &mut self.handover.page else {
            return;
        };
        match what {
            FilesChange::Choose { patch } => {
                let ready = page.choose(patch).ready;
                if let Some(here) = &mut self.handover.here {
                    here.keep_ready(ready)
                }
            }
            FilesChange::Never { id, on } => page.never(&id, on),
            FilesChange::NeverOnly { ids } => page.never_only(&ids),
            FilesChange::AskEngine => page.ask_engine(),
            FilesChange::AskAgain { id } => page.ask_again(id),
            FilesChange::Look => return page.look(),
        }
        self.ui.dirty = true
    }
    /// Who opens folders, for the page that can change it.
    pub fn folder_opening(&self) -> serde_json::Value {
        if !self.bar.writable {
            return serde_json::Value::Null;
        }
        let exe = std::env::current_exe().unwrap_or_default();
        let standing = files::take::standing();
        let on = files::held_here();
        let repair = matches!(&standing, Standing::Held { lost, broken, .. }
            if on && (*broken || !lost.is_empty()));
        // All of it, while this Sable was closed. Then its start does nothing,
        // and nobody else says why the switch is off.
        let taken = matches!(&standing, Standing::Resting { exe: own, taken: true, .. }
            if files::take::is_me(own));
        let since = taken.then(|| trouble(End::Taken, &standing)).flatten();
        let who = [
            (Class::Folder, "Folders"),
            (Class::Drive, "Drives"),
            (Class::WinE, "Windows + E"),
            (Class::ThisPc, "This PC"),
            (Class::Bin, "Recycle Bin"),
        ]
        .map(|(class, what)| serde_json::json!({"what":what,"name":who(class)}));
        serde_json::json!({
            "on":on,
            "elevated":platform_win::pipe::elevated(),
            "busy":self.handover.work.is_some(),
            "why_not":files::take::may_hold(&exe, false).err(),
            "trouble":self.handover.trouble.or(since),
            "repair":repair,
            // Nobody gives folders back where the power is cut and this copy
            // is deleted before it has started again.
            "portable":!installed::is_installed(),
            "who":who,
        })
    }
}
/// Another program undoes it again and again.
const UNDONE: &str =
    "Another app keeps changing how folders open. Some may not open until you choose Repair.";
/// Windows does not let Sable put it right.
const NOT_ALLOWED: &str =
    "Windows didn’t let Sable repair how folders open. Some may not open until you choose Repair.";
/// What to say of it, where that is needed. `now` is how folders stand since.
fn trouble(end: End, now: &Standing) -> Option<&'static str> {
    match end {
        // Windows also refused the way back. Every folder still opens, for
        // this Sable runs, but not all of them alike.
        End::Failed | End::Unheard if matches!(now, Standing::Held { .. }) => {
            Some("Windows stopped the change halfway. Some folders open in Sable and others don’t. Try again.")
        }
        End::Done => None,
        End::Refused => Some("This copy of Sable can’t open your folders."),
        End::Failed => Some("Windows didn’t allow the change. Your folders open as before."),
        End::Unheard => Some("Windows still uses another app. Your folders open as before."),
        End::Taken => {
            Some("Another app has taken over folders since. Turn this on again to use Sable.")
        }
    }
}

#[test]
fn a_change_that_stopped_halfway_is_not_called_undone() {
    let halfway = Standing::Held {
        exe: "sable.exe".into(),
        copy: String::new(),
        has: vec![Class::Folder],
        lost: vec![],
        broken: true,
    };
    for end in [End::Failed, End::Unheard] {
        let says = |now: &Standing| trouble(end, now).unwrap().contains("as before");
        assert!(says(&Standing::Off));
        assert!(!says(&halfway), "{end:?}");
    }
    assert_eq!(trouble(End::Done, &halfway), None);
}
/// From a key that an uninstaller clears to the process that puts it right, and
/// from giving up to the message for the thread of the shell and its words.
#[test]
fn an_uninstaller_is_heard_and_what_came_of_it_is_said() {
    use super::files::take::tests::Held;
    use std::time::{Duration, Instant};
    let shell = unsafe { GetCurrentThreadId() };
    let tell = move || unsafe {
        let _ = PostThreadMessageW(shell, FOLDERS, WPARAM(0), LPARAM(0));
    };
    let told = || unsafe {
        let mut msg = MSG::default();
        PeekMessageW(&mut msg, None, FOLDERS, FOLDERS, PM_REMOVE).as_bool()
    };
    let within = |what: &str, so: &dyn Fn() -> bool| {
        let from = Instant::now();
        while !so() {
            assert!(from.elapsed() < Duration::from_secs(20), "{what}");
            std::thread::sleep(Duration::from_millis(10))
        }
    };
    told();
    let held = Held::default();
    let mut handover: Handover = Handover {
        listening: Some(held.heard(true, tell)),
        ..Default::default()
    };
    for n in 1..=3 {
        held.loses(Held::COMMAND);
        within("a process puts it right", &|| held.mended() == n);
        assert!(held.has(Held::COMMAND));
        assert!(!told() && handover.given_up().is_none());
    }
    held.loses(Held::COMMAND);
    within("it is told that it was given up", &told);
    assert_eq!(handover.given_up(), Some(UNDONE));
    // Windows refuses instead.
    handover.listening = Some(held.heard(false, tell));
    within("it is told again", &told);
    assert_eq!(handover.given_up(), Some(NOT_ALLOWED));
    assert!(!held.has(Held::COMMAND));
}
/// With a watch that only counts, so that no window of this PC is touched.
#[test]
fn nothing_watches_file_explorer_until_it_is_asked_to() {
    use std::cell::Cell;
    struct Counted<'a>(&'a Cell<i32>);
    impl Drop for Counted<'_> {
        fn drop(&mut self) {
            self.0.set(self.0.get() - 1)
        }
    }
    let (watches, looks) = (Cell::new(0), Cell::new(0));
    let (mut handover, mut prefs) = (Handover::default(), Preferences::default());
    // How many run after it, and how often hidden windows were looked for.
    let mut sync = |prefs: &Preferences, live| {
        let recover = || looks.set(looks.get() + 1);
        handover.sync(prefs.replace_explorer, live, recover, || {
            watches.set(watches.get() + 1);
            Some(Counted(&watches))
        });
        (watches.get(), looks.get())
    };
    prefs.replace_explorer = true;
    assert_eq!(sync(&prefs, false), (0, 0));
    // A window left hidden is found with the setting off too.
    prefs.replace_explorer = false;
    assert_eq!(sync(&prefs, true), (0, 1));
    prefs.replace_explorer = true;
    assert_eq!(sync(&prefs, true), (1, 2));
    assert_eq!(sync(&prefs, true), (1, 2));
    prefs.replace_explorer = false;
    assert_eq!(sync(&prefs, true), (0, 2));
}
