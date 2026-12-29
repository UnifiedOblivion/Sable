//! What the workers leave in the inbox, and the watch over the folders in
//! sight.
use super::*;
use ::files::{menu::Refusal, Choices};
use platform_win::listing::{Called, Drive, Ejected, Typed, Used};
use std::sync::Arc;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND};

/// A folder that changes all the time is read again this often at most.
const AGAIN: f64 = 0.3;

/// What a worker leaves in the inbox.
pub enum News {
    /// Somebody outside wants to see something, and waits for it.
    Ask(Ask, Arc<Asked>),
    /// The graphics card is ready to take over from the processor.
    Card(Result<Card>),
    Loaded(u64, Box<std::result::Result<work::Ready, Trouble>>),
    SoFar(u64, usize),
    /// The first files of a folder that takes long.
    Begun(u64, Box<work::Ready>),
    /// What a search below a folder has found so far, or all of it.
    Below(u64, Box<std::result::Result<::files::Found, Trouble>>),
    Order(u64, ::files::Ordered),
    Icon(icons::Found),
    Picture(pictures::Found),
    /// Nobody makes pictures of this type.
    Bare(Box<str>),
    /// What is in a file somebody looks at.
    Looked(u64, ::files::preview::Told),
    /// What came of new names, by the number of the change: the files that have
    /// not got theirs. Whoever carries it out says so in any case.
    Renamed(u64, Vec<(PathBuf, Refusal)>),
    /// The same of many at once. Which of them and why stands in the line of
    /// the job.
    NamesBack(u64, Vec<(PathBuf, Refusal)>),
    /// Folders that somebody stands in are somewhere else now.
    Along(moving::Ways),
    /// The worker that changes files has said something.
    Jobs,
    /// Such a worker has started for somebody.
    Worker,
    /// What is known of the files a job asks about.
    Found(Box<moving::Found>),
    /// Which files of another program are still there, for a job that needs
    /// them.
    Seen(moving::Seen),
    /// Something was not done that a window wanted. It says this at its foot.
    Note(isize, &'static str),
    /// The files that are cut, by the number the clipboard had then.
    Cut(u32, moving::clip::Cut),
    /// Files another program has pasted as moved, and that are still here.
    Taken(Vec<PathBuf>),
    /// What was on the clipboard, for the folder it goes to.
    Pasted(Box<moving::clip::Pasted>),
    Followed(u64, Typed),
    Completed(u64, Vec<String>),
    /// By the window it was opened from.
    Opened(isize, PathBuf, Opened),
    /// Only the guest may open this one.
    OpensInside(isize, PathBuf),
    Paste(isize, String),
    Watching(
        PathBuf,
        Option<Whereabouts>,
        Vec<Watch>,
        Option<platform_win::recycle::Watch>,
    ),
    /// Something changed in a folder.
    Changed(PathBuf),
    /// Windows says from now on when a type gets another icon.
    Listening(TypesWatch),
    /// What other programs add to the menu.
    Guest(crate::files::guest::keeper::Told),
    /// Sable's settings are watched, and may have changed.
    Settling(Watch),
    Settled,
    /// How Sable looks, and what is chosen for Files, with how often that had
    /// been changed here when it was read. None of what could not be read. And
    /// the letters of the drives that are left alone.
    Settings(Option<Box<Preferences>>, Option<(Choices, u64)>, Vec<char>),
    Pins(Vec<(Option<Home>, PathBuf)>),
    /// What Windows calls its own folders, This PC and the bin.
    Called(Called),
    /// What was used last.
    Used(Vec<Used>),
    Drives(Vec<Drive>),
    Drive(Drive),
    /// What came of taking a drive out, for the window that asked.
    Ejected(isize, PathBuf, Ejected),
}
/// A folder in sight, and who hears of its changes.
pub struct Watched {
    path: PathBuf,
    /// Which folder that was when it was read. Where this is not known, the
    /// watch holds the folder open.
    at: Option<Whereabouts>,
    /// Held for as long as the folder is in sight. None yet, one, or for the
    /// bin one on each drive.
    watch: Vec<Watch>,
    bin: Option<platform_win::recycle::Watch>,
    /// When it was last read, and how long that took.
    read: (f64, f64),
    /// Something changed since.
    due: bool,
}
impl Watched {
    #[cfg(test)]
    pub fn is_on(&self) -> bool {
        !self.watch.is_empty()
    }
    #[cfg(test)]
    pub fn hears_bin(&self) -> bool {
        self.bin.is_some()
    }
    #[cfg(test)]
    pub fn read_at(&self) -> f64 {
        self.read.0
    }
    /// When it may be read again. One that takes long to read waits longer.
    fn next(&self) -> f64 {
        self.read.0 + AGAIN.max(self.read.1 * 8.)
    }
}
impl Manager {
    pub fn take_news(&mut self) {
        while let Ok(news) = self.news.try_recv() {
            self.hear(news)
        }
    }
    fn draw_all(&mut self) {
        self.windows.iter_mut().for_each(|w| w.dirty = true)
    }
    fn hear(&mut self, news: News) {
        match news {
            News::Ask(ask, asked) => self.asked(ask, asked),
            News::Card(card) => self.came(card),
            News::Loaded(ticket, answer) => self.loaded(ticket, *answer),
            News::SoFar(ticket, n) => {
                for w in self.windows.iter_mut().filter(|w| w.files.awaits(ticket)) {
                    w.files.so_far(ticket, n);
                    let mut panes = w.files.panes().iter();
                    w.dirty |= panes.any(|p| p.is_slow(now()) || p.reads_on())
                }
            }
            News::Begun(ticket, some) => {
                let Some(i) = self.windows.iter().position(|w| w.files.awaits(ticket)) else {
                    return;
                };
                let w = &mut self.windows[i];
                let list = some.loaded.list.clone();
                self.shared.borrow_mut().kinds.add(some.px, some.kinds);
                w.files.now = now();
                w.files.begun(ticket, some.loaded);
                w.files.icons(&list, some.px, some.icons);
                w.dirty = true;
                let hwnd = w.hwnd;
                let shown = w.files.pane().reads_on();
                self.serve(hwnd);
                if shown {
                    self.reveal(i);
                }
            }
            News::Below(ticket, answer) => {
                if (*answer).as_ref().map_or(true, |found| found.end) {
                    self.work.done(ticket)
                }
                let mut all = self.windows.iter_mut();
                let Some(w) = all.find(|w| w.files.awaits(ticket)) else {
                    return;
                };
                w.files.now = now();
                w.files.found(ticket, *answer);
                w.dirty = true;
                let hwnd = w.hwnd;
                self.serve(hwnd)
            }
            News::Order(ticket, order) => {
                for w in &mut self.windows {
                    w.files.ordered(ticket, order.clone())
                }
                self.draw_all()
            }
            News::Icon(icons::Found::Kind(ending, px, kind)) => {
                let kinds = vec![(ending, kind)];
                self.shared.borrow_mut().kinds.add(px, kinds);
                self.draw_all()
            }
            News::Icon(icons::Found::Own(list, entry, px, icon)) => {
                for w in &mut self.windows {
                    w.files.icons(&list, px, vec![(entry, icon.clone())])
                }
                self.draw_all()
            }
            News::Picture((file, image)) => {
                for w in &mut self.windows {
                    w.files.now = now();
                    w.dirty |= w.files.picture(&file, &image, false)
                }
            }
            News::Bare(ending) => {
                self.shared.borrow_mut().bare.insert(ending);
            }
            News::Looked(ticket, told) => {
                for w in &mut self.windows {
                    w.files.now = now();
                    w.dirty |= w.files.peeked(ticket, told.clone())
                }
            }
            News::Renamed(number, refused) => {
                for w in &mut self.windows {
                    w.files.now = now();
                    w.files.renamed(number, &refused)
                }
                self.draw_all();
                self.serve_all()
            }
            News::NamesBack(number, refused) => {
                for w in &mut self.windows {
                    w.files.names_back(number, &refused)
                }
                self.draw_all();
                self.serve_all()
            }
            News::Along(ways) => self.go_along(&ways),
            News::Jobs => self.take_jobs(),
            News::Worker => {
                if let Some(moving) = &self.moving {
                    moving.jobs.join()
                }
            }
            News::Found(found) => self.found(*found),
            News::Seen(seen) => {
                self.is_seen(seen);
                self.serve_all()
            }
            News::Note(window, text) => self.note(HWND(window as _), text.into()),
            News::Cut(seq, cut) => self.cut_is(seq, cut),
            News::Taken(left) => self.are_taken(left),
            News::Pasted(pasted) => {
                self.pasted(*pasted);
                self.serve_all()
            }
            News::Followed(ticket, to) => {
                for w in &mut self.windows {
                    w.files.now = now();
                    w.files.followed(ticket, to.clone())
                }
                self.draw_all();
                self.serve_all()
            }
            News::Completed(ticket, found) => {
                for w in &mut self.windows {
                    w.files.completed(ticket, found.clone())
                }
                self.draw_all()
            }
            News::Opened(hwnd, path, done) => self.opened(HWND(hwnd as _), &path, done),
            News::OpensInside(hwnd, path) => self.open_in_guest(HWND(hwnd as _), &path),
            News::Paste(hwnd, text) => {
                let hwnd = HWND(hwnd as _);
                if let Some(i) = self.at(hwnd) {
                    self.windows[i].files.write(&text);
                    self.windows[i].dirty = true;
                    self.serve(hwnd)
                }
            }
            News::Watching(path, at, watch, bin) => {
                // Nobody may look at it any more by now, or it is another
                // folder with this name.
                let mut all = self.watched.iter_mut();
                if let Some(w) = all.find(|w| w.path == path && w.at == at) {
                    w.watch = watch;
                    w.bin = bin
                }
            }
            News::Changed(path) => {
                let all = self.watched.iter_mut();
                all.filter(|w| w.path == path).for_each(|w| w.due = true);
                self.look_again()
            }
            News::Listening(watch) => self.types = Some(watch),
            News::Settling(watch) => self.settings = Some(watch),
            News::Guest(told) => self.guest_told(told),
            News::Settled => {
                self.work.settings();
                self.menus.renew_guest()
            }
            News::Settings(prefs, choices, apart) => {
                // Whoever is in one of them leaves it, as when it is pulled out.
                let was = std::mem::replace(&mut self.apart, apart.clone());
                if was != apart {
                    for letter in apart.iter().filter(|a| !was.contains(a)) {
                        self.end_on(Path::new(&format!("{letter}:\\")))
                    }
                    self.work.places()
                }
                if let Some(prefs) = prefs.filter(|p| **p != self.prefs) {
                    self.prefs = *prefs;
                    self.dress(ContrastTheme::current())
                }
                // What was read before a key changed it is read again once
                // that is written.
                let new = choices.filter(|c| c.1 == self.work.count());
                if let Some((choices, _)) = new.filter(|c| c.0 != self.chosen) {
                    self.shared.borrow_mut().choose(choices);
                    self.take_choices();
                    self.serve_all()
                }
            }
            News::Pins(pins) => {
                let pin = |(home, path)| Pin { home, path };
                let pins: Vec<Pin> = pins.into_iter().map(pin).collect();
                self.known(|shared| std::mem::replace(&mut shared.pins, pins.clone()) != pins);
                self.reveal_pages()
            }
            News::Called(called) => {
                self.known(|shared| std::mem::replace(&mut shared.called, called.clone()) != called)
            }
            News::Used(used) => {
                self.known(|shared| std::mem::replace(&mut shared.used, used.clone()) != used)
            }
            News::Drives(all) => self.drives_are(all),
            News::Drive(d) => self.known(|shared| {
                let mut all = shared.drives.iter_mut();
                let old = all.find(|o| o.root == d.root && **o != d);
                old.map(|old| *old = d).is_some()
            }),
            News::Ejected(hwnd, root, how) => {
                let name = self.shared.borrow().name_of(&root);
                self.shared.borrow_mut().ejecting.retain(|r| *r != root);
                if how == Ejected::Done {
                    self.leave_drive(&root)
                }
                if let Some(i) = self.at(HWND(hwnd as _)) {
                    self.windows[i].files.ejected(&name, &how)
                }
                // Where it stays, its folders are watched again.
                self.serve_all();
                self.draw_all();
                self.work.drives()
            }
        }
    }
    /// Change what all windows know. They are drawn anew where it was news.
    fn known(&mut self, change: impl FnOnce(&mut Shared) -> bool) {
        let new = change(&mut self.shared.borrow_mut());
        if new {
            self.draw_all()
        }
    }
    /// The drives there are now. What was on one that has gone leads nowhere.
    fn drives_are(&mut self, mut all: Vec<Drive>) {
        let mut shared = self.shared.borrow_mut();
        for d in &mut all {
            // What is known of it stays until it has answered anew.
            if let Some(old) = shared.drives.iter().find(|o| o.root == d.root) {
                (d.label, d.room) = (old.label.clone(), old.room);
                d.comes_out = old.comes_out
            }
        }
        let gone = |d: &&Drive| !all.iter().any(|a| a.root == d.root);
        let gone = shared.drives.iter().filter(gone);
        let gone: Vec<_> = gone
            .map(|d| (d.root.clone(), words::drive(&d.label, d.letter)))
            .collect();
        shared.drives = all;
        drop(shared);
        for (root, name) in gone {
            for w in &mut self.windows {
                w.files.now = now();
                if w.files.drive_gone(&root) {
                    w.files.note = Some(words::drive_gone(&name))
                }
            }
        }
        self.serve_all();
        self.draw_all();
        self.reveal_pages();
        self.try_for_drives()
    }
    fn leave_drive(&mut self, root: &Path) {
        for w in &mut self.windows {
            w.files.now = now();
            w.files.drive_gone(root);
        }
    }
    /// Nobody reads on this drive any longer, and nobody searches it.
    fn end_on(&mut self, root: &Path) {
        for w in &mut self.windows {
            for ticket in w.files.stop_on(root) {
                self.work.stop(ticket)
            }
        }
    }
    /// Take a drive out for a window. Nothing of ours may hold it: no folder
    /// that is read, and none that is watched.
    pub fn eject(&mut self, hwnd: HWND, root: PathBuf) {
        self.end_on(&root);
        self.work.pictures.leave(&root);
        self.work.looks.leave(&root);
        self.watch();
        self.draw_all();
        self.work.eject(hwnd, root)
    }
    fn opened(&mut self, hwnd: HWND, path: &Path, done: Opened) {
        let Some(i) = self.at(hwnd) else { return };
        let w = &mut self.windows[i];
        w.files.now = now();
        match done {
            Opened::Started => return,
            Opened::Folder(to) => w.files.show(&to, vec![]),
            Opened::Failed(code) => {
                if [ERROR_FILE_NOT_FOUND.0, ERROR_PATH_NOT_FOUND.0].contains(&code) {
                    // What a search has found is not watched. It leaves the
                    // list when it turns out to be gone.
                    w.files.is_gone(path)
                }
                let name = path.file_name().unwrap_or(path.as_os_str());
                w.files.note = Some(words::not_opened(&name.to_string_lossy(), code))
            }
        }
        w.dirty = true;
        self.serve(hwnd)
    }
    fn loaded(&mut self, ticket: u64, answer: std::result::Result<work::Ready, Trouble>) {
        self.work.done(ticket);
        let Some(i) = self.windows.iter().position(|w| w.files.awaits(ticket)) else {
            return;
        };
        let f = &mut self.windows[i].files;
        f.now = now();
        match answer {
            Ok(ready) => {
                let l = &ready.loaded;
                let (path, at, list) = (l.path.clone(), l.at, l.list.clone());
                self.shared.borrow_mut().kinds.add(ready.px, ready.kinds);
                f.loaded(ticket, Ok(ready.loaded));
                f.icons(&list, ready.px, ready.icons);
                self.fresh(path, at, ready.since, ready.took)
            }
            Err(trouble) => {
                f.loaded(ticket, Err(trouble));
            }
        }
        self.windows[i].dirty = true;
        self.serve(self.windows[i].hwnd);
        self.reveal(i);
        // The first folder is in sight, so this keeps nobody waiting.
        self.work.watch_settings();
        if std::mem::take(&mut self.stale) {
            self.look()
        }
    }
    /// A folder was read just now: hear of its changes from then on.
    fn fresh(&mut self, path: PathBuf, at: Option<Whereabouts>, since: Option<i64>, took: f64) {
        let read = (now(), took);
        // One that has come here from elsewhere is watched anew.
        self.watched.retain(|w| w.path != path || w.at == at);
        if let Some(w) = self.watched.iter_mut().find(|w| w.path == path) {
            w.read = read;
            return;
        }
        let shows = |w: &Win| w.files.in_sight().any(|f| f.path == path);
        if self.windows.iter().any(shows) {
            self.hear_of(path, at, since, read)
        }
    }
    fn hear_of(
        &mut self,
        path: PathBuf,
        at: Option<Whereabouts>,
        since: Option<i64>,
        read: (f64, f64),
    ) {
        self.work.watch(path.clone(), at, since);
        self.watched.push(Watched {
            path,
            at,
            watch: vec![],
            bin: None,
            read,
            due: false,
        })
    }
    /// Keep a watch on every folder in sight, and on no other.
    pub fn watch(&mut self) {
        let mut seen: Vec<(PathBuf, Option<Whereabouts>)> = vec![];
        let ejecting = self.shared.borrow().ejecting.clone();
        // A drive that is to go is held by nobody here. The bin may lie on it.
        let held = |p: &Path| {
            let bin = Place::of(p) == Some(Place::Bin) && !ejecting.is_empty();
            bin || ejecting.iter().any(|root| p.starts_with(root))
        };
        for w in self.windows.iter().filter(|w| !frame::minimized(w.hwnd)) {
            for f in w.files.in_sight() {
                if !seen.iter().any(|s| s.0 == f.path) && !held(&f.path) {
                    seen.push((f.path.clone(), f.at))
                }
            }
        }
        self.watched.retain(|w| seen.iter().any(|s| s.0 == w.path));
        // Which folder it is comes with its files, and the watch then begins.
        let comes = |path: &Path| self.windows.iter().any(|w| w.files.reads(path));
        seen.retain(|(path, at)| at.is_some() || !comes(path));
        for (path, at) in seen {
            if !self.watched.iter().any(|w| w.path == path) {
                // It was out of sight, and may have changed since then.
                self.hear_of(path, at, None, (0., 0.))
            }
        }
    }
    /// Nothing is read again while someone draws a rectangle or holds the
    /// scroll bar: the rows stay under their hand. A folder whose files get
    /// new names keeps its order until the last of them is written.
    fn is_held(&self, folder: &Path) -> bool {
        self.windows.iter().map(|w| &w.files).any(|f| {
            let names = f.gives_names() && f.pane().path == folder;
            names || f.is_held()
        })
    }
    /// When a folder that changed is to be read again.
    pub fn next_look(&self) -> Option<f64> {
        let due = self.watched.iter().filter(|w| w.due);
        let due = due.filter(|w| !self.is_held(&w.path));
        due.map(Watched::next).min_by(f64::total_cmp)
    }
    /// A job has changed something in a folder. It is read again at once,
    /// however long ago it was read.
    pub fn is_new(&mut self, folder: &Path) {
        for w in self.watched.iter_mut().filter(|w| w.path == folder) {
            (w.due, w.read.0) = (true, 0.);
        }
    }
    pub fn look_again(&mut self) {
        let at = now();
        if self.next_look().is_none_or(|t| t > at) {
            return;
        }
        let due = self.watched.iter().filter(|w| w.due && w.next() <= at);
        let due = due.filter(|w| !self.is_held(&w.path));
        let due: Vec<PathBuf> = due.map(|w| w.path.clone()).collect();
        for w in self.watched.iter_mut().filter(|w| due.contains(&w.path)) {
            w.due = false;
            w.read.0 = at
        }
        for w in &mut self.windows {
            w.files.now = at;
            due.iter().for_each(|path| w.files.look_again(path))
        }
        self.serve_all()
    }
}
