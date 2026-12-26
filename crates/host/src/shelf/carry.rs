//! Files that are carried: put on the Shelf as one, left where they are, and
//! handed out together wherever they are let go.
//!
//! Only whoever uses Files carries. For everybody else each file is a thing of
//! its own on the Shelf. What somebody has put there as one stays one, also
//! when they no longer use Files.
//!
//! The Shelf changes no file. Whoever takes them moves or copies them, and may
//! do that a while later, so it is looked afterwards which of them have left.
use super::*;
use crate::steps::files::says;
use artifacts::{Carry, CARRIED};
use dragout::{Carried, Outcome, Wants};
use platform_win::exchange::{self, Offer, Ole};
use std::{collections::HashSet, io};

/// How long a drag waits to hear which of its files are still there. Where a
/// drive has not answered by then, whoever takes the files says what is
/// missing.
const LOOKS: Duration = Duration::from_millis(200);
/// When it is looked whether files that were let go somewhere have left.
const LEAVES: [Duration; 3] = [
    Duration::ZERO,
    Duration::from_millis(400),
    Duration::from_secs(2),
];
/// Seconds after which a file that is gone has not left with a drop.
const LATE: f64 = 600.;

/// How it stands with a file that lies on the Shelf.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stands {
    /// It is there, and whether it is a folder.
    Here(bool),
    Gone,
    /// Its whole drive is not there, and may come back.
    Away,
}
fn stands(path: &Path) -> Stands {
    let is_away = |e: &io::Error| {
        let top = path.ancestors().last().unwrap_or(path);
        // The drive is not ready.
        e.raw_os_error() == Some(21) || std::fs::symlink_metadata(top).is_err()
    };
    match std::fs::symlink_metadata(path) {
        Ok(meta) => Stands::Here(meta.is_dir()),
        Err(e) if is_away(&e) => Stands::Away,
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound) => Stands::Gone,
        // It may not be looked at, so it is there.
        Err(_) => Stands::Here(false),
    }
}
/// Files that are not there.
type Missing = Vec<(PathBuf, Stands)>;
/// Files that were let go somewhere, or lie on the clipboard as cut.
pub(super) struct Handed {
    id: u64,
    at: f64,
    /// Those that went along.
    files: Vec<PathBuf>,
    /// Those that were gone by then, while nobody knows yet whether the rest
    /// was let go anywhere: some that take files do not say so.
    missing: Missing,
    /// A worker looks at them just now.
    looks: bool,
}
/// What the Shelf calls files that lie on it as one, and the file it stands
/// for: the first whose name is text.
fn called(files: &[PathBuf]) -> (Box<str>, Option<PathBuf>) {
    let title = match files {
        [one] => {
            let name = one.file_name().unwrap_or(one.as_os_str());
            let name = name.to_string_lossy();
            name.chars().take(artifacts::TITLE).collect()
        }
        all => ::files::words::items(all.len()),
    };
    let text = files.iter().find(|f| f.to_str().is_some());
    (title.into(), text.cloned())
}
fn keep(writer: &Writer, files: &[PathBuf], list: &[u8], cut: bool) -> io::Result<Artifact> {
    let (id, dir) = writer.reserve()?;
    let (title, file) = called(files);
    let a = Artifact {
        id,
        kind: Made::File,
        at: artifacts::now_ms(),
        title,
        text: "".into(),
        file,
        w: 0,
        h: 0,
        dur_ms: 0,
        parent: None,
        pinned: false,
        source_key: None,
        carry: Some(Carry {
            files: files.len() as u32,
            cut,
        }),
    };
    let done = storage::save(&dir.join(CARRIED), list).and_then(|()| writer.commit(&a));
    if done.is_err() {
        // Nothing half made is left behind.
        let _ = std::fs::remove_dir_all(&dir);
    }
    done.map(|()| a)
}
fn is_cut(a: &Artifact) -> bool {
    a.carry.is_some_and(|c| c.cut)
}

impl Shelf {
    /// The files a record stands for, none of them on a drive that may not be
    /// read. None where its list cannot be read.
    fn files_of(&self, a: &Artifact) -> Option<Vec<PathBuf>> {
        let mut all = match a.carry {
            Some(_) => {
                let dir = self.store.as_ref()?.root().join(a.id.to_string());
                exchange::files_in(&std::fs::read(dir.join(CARRIED)).ok()?)
            }
            None => a.file.iter().cloned().collect(),
        };
        all.retain(|f| files::allowed(f));
        (!all.is_empty()).then_some(all)
    }
    /// Take a record off the Shelf, with what is kept of it here.
    pub(super) fn let_go(&mut self, id: u64) -> io::Result<bool> {
        let done = match &mut self.store {
            Some(store) => store.delete(id),
            None => Ok(false),
        };
        self.cells.remove(&id);
        self.asked.retain(|x| *x != id);
        self.handed.retain(|h| h.id != id);
        if self.preview.as_ref().is_some_and(|p| p.0 == id) {
            self.drop_preview()
        }
        done
    }
    /// These have left. The last of them takes its record along.
    fn without(&mut self, a: &Artifact, left: &HashSet<PathBuf>) -> io::Result<()> {
        let Some(mut files) = self.files_of(a) else {
            return Ok(());
        };
        files.retain(|f| !left.contains(f));
        if files.is_empty() {
            return self.let_go(a.id).map(|_| ());
        }
        let Some(store) = &mut self.store else {
            return Ok(());
        };
        let list = store.root().join(a.id.to_string()).join(CARRIED);
        storage::save(&list, &exchange::list_of(&files))?;
        store.edit(a.id, |a| {
            (a.title, a.file) = called(&files);
            if let Some(carry) = &mut a.carry {
                carry.files = files.len() as u32
            }
        })?;
        // Its picture was that of the first.
        self.cells.remove(&a.id);
        self.asked.retain(|x| *x != a.id);
        Ok(())
    }
}

impl App {
    /// Several files, or some that were cut, are on the Shelf as one.
    pub(super) fn carries(&self, a: &Artifact) -> bool {
        a.kind == Made::File && (a.carry.is_some() || self.uses_files())
    }

    // ---- Onto the Shelf ----

    /// Put files on the Shelf together. They stay where they are.
    pub(super) fn shelf_keep(&mut self, files: Vec<PathBuf>, cut: bool) {
        let (files, others): (Vec<_>, Vec<_>) = files.into_iter().partition(|f| files::allowed(f));
        if !others.is_empty() {
            self.files_tell(says::refused(&others))
        }
        if files.is_empty() || files.len() == 1 && !cut {
            return self.shelf_point_at(files);
        }
        let shelf = &self.bar.shelf;
        let (Some(store), Some(writer)) = (&shelf.store, shelf.writer()) else {
            return;
        };
        let new = Some(Carry {
            files: files.len() as u32,
            cut,
        });
        let alike: Vec<_> = store.rows().filter(|a| a.carry == new).collect();
        let alike: Vec<_> = alike.iter().map(|a| writer.dir(a.id)).collect();
        shelf.spawn(move |tx| {
            let list = exchange::list_of(&files);
            let is_it = |dir: &PathBuf| std::fs::read(dir.join(CARRIED)).is_ok_and(|l| l == list);
            if alike.iter().any(is_it) {
                return;
            }
            let _ = tx.send(match keep(&writer, &files, &list, cut) {
                Ok(a) => Ready::Carried(a),
                Err(e) => {
                    eprintln!("Shelf: {e}");
                    Ready::Failed("Couldn’t put the files on the Shelf. Try again.")
                }
            });
        })
    }
    /// Files lie on the clipboard that the Shelf would carry. Nobody is asked
    /// for them.
    pub(super) fn may_paste(&self) -> bool {
        self.uses_files() && self.bar.writable && exchange::holds_files()
    }
    /// Put what lies on the clipboard on the Shelf. Whoever has it there may
    /// take a while to say what it is.
    pub fn shelf_paste(&mut self) {
        if !self.may_paste() {
            return;
        }
        self.bar.shelf.spawn(|tx| {
            let Some(_ole) = Ole::begin() else { return };
            let Ok(offer) = Offer::clipboard() else {
                let _ = tx.send(Ready::Failed("Clipboard busy. Try again."));
                return;
            };
            if let Some(files) = offer.files() {
                // Whoever only allows a move wants no copy.
                let wants = offer.preferred().unwrap_or_default();
                let cut = wants & exchange::MOVE != 0 && wants & exchange::COPY == 0;
                let _ = tx.send(Ready::Pasted(files, cut));
            } else if offer.is_misnamed() {
                let _ = tx.send(Ready::Failed(
                    "Couldn’t put the files on the Shelf. Try again.",
                ));
            }
        })
    }

    // ---- Away from it ----

    /// See how it stands with these files, without waiting long for a drive.
    /// Those that are there come first, then those that are not.
    fn look_over(&self, files: Vec<PathBuf>) -> (Vec<Carried>, Missing) {
        let (tx, rx) = mpsc::channel();
        let names = files.clone();
        self.bar.shelf.spawn(move |_| {
            let all: Vec<_> = names.iter().map(|f| stands(f)).collect();
            let _ = tx.send(all);
        });
        let Ok(all) = rx.recv_timeout(LOOKS) else {
            return (files.into_iter().map(|f| (f, false)).collect(), vec![]);
        };
        let (mut here, mut missing) = (vec![], vec![]);
        for (file, stands) in files.into_iter().zip(all) {
            match stands {
                Stands::Here(folder) => here.push((file, folder)),
                Stands::Gone | Stands::Away => missing.push((file, stands)),
            }
        }
        (here, missing)
    }
    /// The files of a record that are there, and those that are not. Where
    /// there is none to give, that is said and there is nothing to do.
    fn at_hand(&mut self, a: &Artifact) -> Option<(Vec<Carried>, Missing)> {
        let Some(files) = self.bar.shelf.files_of(a) else {
            self.notice("Couldn’t find the files. Put them on the Shelf again.");
            return None;
        };
        let (here, missing) = self.look_over(files);
        if here.is_empty() {
            self.tell_missing(&missing, 0);
            return None;
        }
        Some((here, missing))
    }
    fn tell_missing(&mut self, missing: &[(PathBuf, Stands)], went: usize) {
        if !missing.is_empty() {
            let names: Vec<_> = missing.iter().map(|m| m.0.clone()).collect();
            self.files_tell(says::missing(&names, went))
        }
    }
    /// Drag all files of a record out at once. They do what they would do if
    /// they were dragged out of their folder, and move if they were cut.
    pub(super) fn carry_out(
        &mut self,
        hwnd: HWND,
        a: &Artifact,
        card: Option<(Arc<Image>, (i32, i32))>,
    ) -> Result<()> {
        let Some((here, missing)) = self.at_hand(a) else {
            return Ok(());
        };
        let wants = if is_cut(a) { Wants::Move } else { Wants::Usual };
        let outcome = self.hand_over(hwnd, &here, card, wants);
        if outcome != Outcome::Failed {
            let known = outcome != Outcome::Cancelled;
            self.handed(a.id, here, missing, known);
            self.look_after(a.id, &LEAVES)
        }
        // The drag ran a loop of its own. Catch up with what it missed.
        self.mark_docks();
        self.mark_notches();
        self.refresh_windows();
        self.shelf_tick(now())
    }
    /// Put all files of a record on the clipboard, as they were put there.
    fn carry_copy(&mut self, a: &Artifact) {
        let Some((here, missing)) = self.at_hand(a) else {
            return;
        };
        let files = here.iter().map(|f| f.0.clone()).collect();
        self.clip_files(files, is_cut(a));
        self.tell_missing(&missing, here.len());
        if is_cut(a) {
            // They leave when somebody pastes them.
            self.handed(a.id, here, vec![], false)
        }
    }
    /// These went along with a drag, and these did not. `known` where whoever
    /// took them has said so.
    fn handed(&mut self, id: u64, here: Vec<Carried>, missing: Missing, known: bool) {
        let shelf = &mut self.bar.shelf;
        shelf.handed.retain(|h| h.id != id);
        shelf.handed.push(Handed {
            id,
            at: now(),
            files: here.into_iter().map(|f| f.0).collect(),
            missing,
            looks: false,
        });
        if known {
            self.have_left(id, HashSet::new(), true)
        }
    }
    /// See which of the files that were let go have left by now, or do a
    /// little later.
    fn look_after(&mut self, id: u64, when: &'static [Duration]) {
        let shelf = &mut self.bar.shelf;
        let Some(h) = shelf.handed.iter_mut().find(|h| h.id == id && !h.looks) else {
            return;
        };
        h.looks = true;
        let files = h.files.clone();
        shelf.spawn(move |tx| {
            let mut left = HashSet::new();
            for pause in when {
                std::thread::sleep(*pause);
                let gone = files.iter().filter(|f| stands(f) == Stands::Gone);
                left = gone.cloned().collect();
                if left.len() == files.len() {
                    break;
                }
            }
            let _ = tx.send(Ready::Left(id, left));
        })
    }
    /// The Shelf is looked at, or a job with files is over: some that were let
    /// go before may have left since.
    pub fn look_again(&mut self) {
        let t = now();
        let shelf = &mut self.bar.shelf;
        shelf.handed.retain(|h| h.looks || t < h.at + LATE);
        let ids: Vec<_> = shelf.handed.iter().map(|h| h.id).collect();
        for id in ids {
            self.look_after(id, &LEAVES[..1])
        }
    }
    /// These have left with a drop, or `known` says that there was one. Now is
    /// the time to say which were not there for it.
    pub(super) fn have_left(&mut self, id: u64, mut left: HashSet<PathBuf>, known: bool) {
        let shelf = &mut self.bar.shelf;
        let Some(h) = shelf.handed.iter_mut().find(|h| h.id == id) else {
            return;
        };
        if !known {
            h.looks = false
        }
        if left.is_empty() && !known {
            return;
        }
        let (went, missing) = (h.files.len(), std::mem::take(&mut h.missing));
        h.files.retain(|f| !left.contains(f));
        self.tell_missing(&missing, went);
        // One whose drive is away stays, for that may come back.
        let gone = missing.into_iter().filter(|m| m.1 == Stands::Gone);
        left.extend(gone.map(|m| m.0));
        let shelf = &mut self.bar.shelf;
        let Some(a) = shelf.get(id).filter(|_| !left.is_empty()).cloned() else {
            return;
        };
        if let Err(e) = shelf.without(&a, &left) {
            eprintln!("Shelf: {e}")
        }
        self.shelf_changed()
    }

    // ---- What its menu does ----

    /// What the menu of files on the Shelf does for all of them. False where
    /// it does what it does for any other thing there.
    pub(super) fn carry_action(&mut self, a: &Artifact, action: Action) -> bool {
        let many = a.carry.is_some_and(|c| c.files > 1);
        match action {
            Action::CopyItem => self.carry_copy(a),
            Action::Primary | Action::Location if many => {
                if let Some((here, _)) = self.at_hand(a) {
                    self.show_in_folder(&here[0].0);
                }
            }
            _ => return false,
        }
        true
    }
}
#[cfg(test)]
pub(super) mod tests;
