//! What a job leaves behind in a folder that somebody looks at: the files it
//! brought are chosen and in sight, where files have gone the next one is
//! chosen, and files that were cut stand there faded. Whoever has gone on to
//! something else meanwhile keeps what they have chosen.
use crate::{names, Chosen, Field, Files, Folder, Pane, Part, Room, Shared};
use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    path::{Path, PathBuf},
};

/// The folder is read again right after a job. One that takes longer than
/// this to show its new files has another reason.
const PATIENCE: f64 = 5.;

/// Files that were cut and wait to be pasted, by the folder they are in.
pub type Cut = std::collections::HashMap<PathBuf, HashSet<OsString>>;

/// What a pane waits for from the next reading of its folder.
pub(crate) struct Expected {
    what: What,
    /// How often something was done in the window when the job was asked for.
    acts: u64,
    until: f64,
}
enum What {
    /// These come. With true the first of them is to get its name then: it
    /// was made here, and nobody has said yet what it is called.
    Files(Vec<OsString>, bool),
    /// What was chosen goes.
    Next,
}
impl Folder {
    /// The files with exactly these names. The folder is gone through once,
    /// however many there are.
    fn named_so(&self, names: &HashSet<OsString>) -> Vec<u32> {
        let names: HashSet<&[u8]> = names.iter().map(|n| n.as_encoded_bytes()).collect();
        let is = |i: &u32| names.contains(self.list.name(*i as usize));
        (0..self.list.len() as u32).filter(is).collect()
    }
    /// The same where capitals and small letters are one. A file that was
    /// replaced keeps the letters of its name.
    fn called_so(&self, names: &HashSet<OsString>) -> Vec<u32> {
        let fold = |name: &OsString| names::fold(&name.to_string_lossy());
        let all: HashSet<String> = names.iter().map(fold).collect();
        let is = |i: &u32| all.contains(&names::fold(&self.list.shown(*i as usize)));
        (0..self.list.len() as u32).filter(is).collect()
    }
}
impl Pane {
    /// Those of its files that were cut stand there faded.
    pub(crate) fn mark_cut(&mut self, shared: &Shared) {
        let Some(f) = &mut self.folder else { return };
        let mut cut = Chosen::default();
        if f.list.is_search() && !shared.cut.is_empty() {
            // Each folder of what was found is asked about once.
            let mut known = HashMap::new();
            for i in 0..f.list.len() as u32 {
                let at = i as usize;
                let names = known
                    .entry(f.list.folder(at))
                    .or_insert_with(|| shared.cut.get(&f.list.folder_in(&f.path, at)));
                let is = |name: &OsString| name.as_encoded_bytes() == f.called_now(i);
                if names.is_some_and(|names| names.iter().any(is)) {
                    cut.set(&f.list, i, true)
                }
            }
        } else if let Some(names) = shared.cut.get(&f.path) {
            for i in f.named_so(names) {
                cut.set(&f.list, i, true)
            }
        }
        f.cut = cut
    }
    /// It waits for files, and somebody has to read its folder for them.
    pub(crate) fn expects(&self, now: f64) -> bool {
        self.expected.as_ref().is_some_and(|e| now <= e.until)
    }
    /// The folder was read again, or was so already when the job was over.
    /// Returns the file whose name is to be written now.
    pub(crate) fn meet(&mut self, acts: u64, now: f64, room: Room) -> Option<u32> {
        if self.is_found() {
            // Of what a search has found another may have the same name. The
            // folder itself says what came, once it is in sight again.
            return None;
        }
        let e = self.expected.take()?;
        let f = self.folder.as_mut()?;
        if e.acts != acts || now > e.until {
            return None;
        }
        let mut named = None;
        match &e.what {
            What::Files(names, new) => {
                let set: HashSet<OsString> = names.iter().cloned().collect();
                let mut found = f.named_so(&set);
                if found.len() < set.len() {
                    found = f.called_so(&set)
                }
                if found.len() < set.len() {
                    // The rest comes with the next reading.
                    self.expected = Some(e);
                    return None;
                }
                named = found.first().copied().filter(|_| *new);
                f.unfold_for(&found);
                if f.hides(&found) {
                    // Whoever has just made a file wants to see it.
                    self.filter = Field::default();
                    f.set_filter("")
                }
                f.chosen.clear();
                for i in &found {
                    f.chosen.set(&f.list, *i, true)
                }
                let first = f.rows.iter().position(|i| f.chosen.has(*i));
                f.stand(first.and_then(|r| f.entry(r)));
                f.only_visible()
            }
            What::Next => {
                if f.chosen.count() > 0 {
                    // They are still there.
                    self.expected = Some(e);
                    return None;
                }
                f.only(f.cursor?)
            }
        }
        self.slide = None;
        if let Some(at) = self.folder.as_ref().and_then(|f| f.cursor_row()) {
            self.reveal(at, room)
        }
        named
    }
}
impl Files {
    /// To say later whether anything was done here since.
    pub fn acts(&self) -> u64 {
        self.acts
    }
    pub(crate) fn acted(&mut self) {
        self.acts += 1
    }
    /// A job has brought files into a folder. `acts` is what
    /// [`acts`](Self::acts) said when it was asked for. With `new` the first
    /// gets its name as soon as it is there.
    pub fn brought(&mut self, folder: &Path, names: Vec<OsString>, acts: u64, new: bool) {
        if !names.is_empty() {
            self.expect(folder, acts, || What::Files(names.clone(), new))
        }
    }
    /// Folders in sight that wait for what a job has brought or taken.
    pub fn expects(&self) -> impl Iterator<Item = &Path> {
        let all = self.panes().iter().filter(|p| p.expects(self.now));
        all.map(|p| &*p.path)
    }
    /// Write the name of a file that has just come, in the pane that is used.
    pub(crate) fn begin_name(&mut self, entry: Option<u32>, folder: &Path) {
        let Some(entry) = entry.filter(|_| self.pane().path == folder && self.can.rename) else {
            return;
        };
        if self.part == Part::Filter && self.pane().filter.text.is_empty() {
            // It was there until the file came, and has nothing to say now.
            self.part = Part::List
        }
        let order = self.pane().folder.as_ref().map(|f| f.rows.clone());
        if let Some(order) = order.filter(|_| !self.is_written_in()) {
            self.name(entry, order)
        }
    }
    /// A job has taken away what was chosen in a folder.
    pub fn taken(&mut self, folder: &Path, acts: u64) {
        self.expect(folder, acts, || What::Next)
    }
    fn expect(&mut self, folder: &Path, acts: u64, what: impl Fn() -> What) {
        let (now, here) = (self.now, self.at_pane());
        let rooms: Vec<Room> = (0..self.panes().len()).map(|i| self.room(i)).collect();
        let (own, two) = (self.acts, self.panes().len() > 1);
        let mut named = None;
        for (i, pane) in self.panes_mut().iter_mut().enumerate() {
            // Where the same folder is in both panes, one of them is enough.
            if pane.path != folder || two && i != here && pane.expected.is_some() {
                continue;
            }
            // What a search has found hears of it by whole paths: a name says
            // nothing there (`Files::settled`).
            if pane.is_found() {
                continue;
            }
            pane.expected = Some(Expected {
                what: what(),
                acts,
                until: now + PATIENCE,
            });
            named = named.or(pane.meet(own, now, rooms[i]))
        }
        self.begin_name(named, folder)
    }
    /// Other files are cut now, or none.
    pub fn mark_cut(&mut self) {
        let shared = self.shared.clone();
        for pane in self.every_pane() {
            pane.mark_cut(&shared.borrow())
        }
    }
}
