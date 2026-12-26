//! What a request comes to: every file one by one, what is in the way, and
//! what only the user can decide. Nothing on a disk is changed here.
use crate::{
    bin, guard::Will, job::*, names::*, prove, run::tell_apart, sys::*, taken::key, wire::wire,
};
use std::{
    collections::{hash_map::Entry, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

wire! {
/// What a window, the Dock or the Shelf can ask for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// With `both`, a name that is taken gets a number and no question: a
    /// copy beside its original.
    Copy = 1 (from: Vec<PathBuf>, to: PathBuf, both: bool),
    /// Only what its owner allows to be moved. Whoever takes a drop has to
    /// ask for a copy when the source does not offer a move.
    Move = 2 (from: Vec<PathBuf>, to: PathBuf),
    /// One or many, also in a circle.
    Rename = 3 (pairs: Vec<(PathBuf, Name)>),
    /// Takes the next free name when this one is taken.
    NewFolder = 4 (at: PathBuf, name: Name),
    Recycle = 5 (what: Vec<PathBuf>),
    /// For good. The user is asked first.
    Delete = 6 (what: Vec<PathBuf>),
    /// Out of the bin, to where they were. Each by its place there:
    /// `X:\$Recycle.Bin\<user>\$R…`. A folder that is gone is made again.
    Restore = 7 (what: Vec<PathBuf>),
    /// Everything that is in the bin of the drive of this path goes for good,
    /// or without one in those of all drives. The user is asked first, once
    /// and with a number and a size, and what comes into the bin after that
    /// stays.
    EmptyBin = 8 (drive: Option<PathBuf>),
}
}
impl About {
    /// As far as the request alone says it. What is in the bin has a name that
    /// tells nobody anything: where that was, the plan finds out.
    pub fn of(ask: &Ask) -> Self {
        let some = |all: &[PathBuf], to: Option<&PathBuf>| Self {
            first: all.first().map(|p| plain(p)).unwrap_or_default(),
            count: all.len() as u32,
            to: to.map(|p| plain(p)),
        };
        match ask {
            Ask::Copy(from, to, _) | Ask::Move(from, to) => some(from, Some(to)),
            Ask::Rename(pairs) => Self {
                count: pairs.len() as u32,
                ..some(pairs.first().map(|p| &p.0).cloned().as_slice(), None)
            },
            Ask::NewFolder(at, name) => some(&[at.join(name.os())], None),
            Ask::Recycle(what) | Ask::Delete(what) | Ask::Restore(what) => some(what, None),
            Ask::EmptyBin(drive) => some(drive.as_slice(), None),
        }
    }
    /// Where the first of them was to be, for a job of which nothing is done.
    pub fn place(&self) -> PathBuf {
        match (&self.to, self.first.file_name()) {
            (Some(to), Some(name)) => to.join(name),
            _ => self.first.clone(),
        }
    }
}
wire! {
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    /// To answer with.
    pub id: u32,
    pub from: PathBuf,
    pub to: Option<PathBuf>,
    pub clash: Clash,
    pub answers: Vec<Answer>,
}
}

/// A plan that may still have questions.
pub struct Draft {
    pub id: JobId,
    pub plan: Plan,
    pub questions: Vec<Question>,
    /// Which item each question is about.
    about: Vec<usize>,
    /// Asked for and not in the plan: nothing to do, or not possible.
    pub ended: Vec<(PathBuf, Ended)>,
    pub told: Vec<(PathBuf, Note)>,
    /// The whole of it cannot be done.
    pub refused: Option<Trouble>,
    /// An item goes with the one it needs.
    needs: Vec<Option<usize>>,
    dropped: Vec<Drop>,
    /// Folders this job makes: the one above, and the item that makes it.
    made: Vec<Option<(u32, usize)>>,
    /// What stands at an item's final name, and in which letters.
    there: HashMap<usize, (Stamp, Option<Name>)>,
    names: HashMap<(u32, Vec<u16>), usize>,
}

/// Whether an item is part of the plan.
#[derive(Clone, Copy, PartialEq)]
enum Drop {
    No,
    /// The user left it out, which is reported.
    Skipped,
    /// It went with another one, or others stand for it.
    Quiet,
}

/// A source folder, open.
#[derive(Clone)]
struct Src {
    n: u32,
    folder: Arc<Folder>,
}
/// A target folder. Not there yet when `folder` is empty.
#[derive(Clone)]
struct Dst {
    n: u32,
    folder: Option<Arc<Folder>>,
    volume: Arc<Volume>,
    place: PathBuf,
    shown: PathBuf,
}
impl Dst {
    /// The same for two names this folder takes for one. A new folder takes
    /// `readme` and `README` for one, wherever it is made.
    fn key(&self, name: &Name) -> Vec<u16> {
        self.folder
            .as_ref()
            .map_or_else(|| name.fold(), |f| f.key(name))
    }
}
struct Maker<'a> {
    sys: &'a dyn Sys,
    draft: Draft,
    index: HashMap<PathBuf, u32>,
    /// Folders of sources, by the path they were asked with.
    open: HashMap<(PathBuf, Will), Arc<Folder>>,
    /// Folders to which something goes back, by their path. With the item that
    /// makes one, or brings it back, when it is not there.
    homes: HashMap<Vec<u16>, (Dst, Option<usize>)>,
    /// Folders that come out of the bin themselves, by where they were.
    back: HashMap<Vec<u16>, usize>,
    moving: bool,
    both: bool,
    may_link: bool,
    /// Bytes that files with holes do not take.
    holes: u64,
    /// So many sources in a row could not be read by their drive.
    row: u32,
}

fn starts_with(path: &Path, base: &Path) -> bool {
    let key = |p: &Path| {
        p.components()
            .map(|c| fold(&wide(c.as_os_str())))
            .collect::<Vec<_>>()
    };
    key(path).starts_with(&key(base))
}

/// Where the sources lie that a plan has left out. Nothing may replace what is
/// there, or anything below it: the user thinks that this job takes it along.
#[derive(Default)]
pub(crate) struct Left {
    places: HashSet<Vec<u16>>,
    /// One of them lies nobody knows where, so it may be anywhere.
    anywhere: bool,
}
impl Left {
    pub(crate) fn of<'a>(sys: &dyn Sys, paths: impl Iterator<Item = &'a Path>) -> Self {
        let mut left = Self::default();
        // Most of a selection lies in one folder.
        let mut known: HashMap<PathBuf, Option<PathBuf>> = HashMap::new();
        for path in paths {
            left.places.insert(key(path));
            let full = verbatim(path);
            let parts = full.as_deref().and_then(|p| p.parent().zip(Name::of(p)));
            let Some((above, name)) = parts else {
                left.anywhere = true;
                break;
            };
            // Two ways can lead to one folder, so the folder itself is asked.
            if !known.contains_key(above) {
                let real = match sys.folder(above, Will::Read) {
                    Ok(f) => Some(f.place),
                    // Nothing is there, or nothing that this job could change.
                    Err(f) if matches!(f.why(), Why::Missing | Why::Denied) => None,
                    Err(f) if f.why().away() => None,
                    Err(_) => {
                        left.anywhere = true;
                        break;
                    }
                };
                known.insert(above.to_owned(), real);
            }
            if let Some(real) = &known[above] {
                left.add(real, &name)
            }
        }
        left
    }
    fn add(&mut self, folder: &Path, name: &Name) {
        // It may be the short name of another one, and nobody could look.
        let short = name.units().contains(&u16::from(b'~'));
        self.places.insert(if short {
            key(folder)
        } else {
            key(&folder.join(name.os()))
        });
    }
    pub(crate) fn holds(&self, at: &Place, name: &Name) -> bool {
        let is_in = |folder: &Path| {
            let path = folder.join(name.os());
            path.ancestors().any(|p| self.places.contains(&key(p)))
        };
        self.anywhere || (!self.places.is_empty() && (is_in(&at.place) || is_in(&at.shown)))
    }
}

/// Look at everything a request names. May take as long as the disk does.
pub fn make(sys: &dyn Sys, number: u128, ask: &Ask) -> Draft {
    let kind = match ask {
        Ask::Copy(..) => Kind::Copy,
        Ask::Move(..) => Kind::Move,
        Ask::Rename(_) => Kind::Rename,
        Ask::NewFolder(..) => Kind::NewFolder,
        Ask::Recycle(_) => Kind::Recycle,
        Ask::Delete(_) => Kind::Delete,
        Ask::Restore(_) => Kind::Restore,
        Ask::EmptyBin(_) => Kind::EmptyBin,
    };
    let mut maker = Maker {
        sys,
        draft: Draft::new(sys, number, kind),
        index: HashMap::new(),
        open: HashMap::new(),
        homes: HashMap::new(),
        back: HashMap::new(),
        moving: matches!(ask, Ask::Move(..)),
        both: matches!(ask, Ask::Copy(_, _, true)),
        may_link: sys.may_link(),
        holes: 0,
        row: 0,
    };
    maker.draft.plan.about = About::of(ask);
    let r = match ask {
        Ask::Copy(from, to, _) | Ask::Move(from, to) => maker.bring_all(from, to),
        Ask::Rename(pairs) => maker.rename(pairs),
        Ask::NewFolder(at, name) => maker.new_folder(at, name),
        Ask::Recycle(what) => maker.away(what, false),
        Ask::Delete(what) => maker.away(what, true),
        Ask::Restore(what) => maker.restore(what),
        Ask::EmptyBin(drive) => {
            maker.empty_bin(drive.as_deref());
            Ok(())
        }
    };
    let mut draft = maker.draft;
    if let Err(f) = r {
        draft.refused = Some(f.into())
    }
    // A request that is refused as a whole is so for either of its drives.
    let about = &draft.plan.about;
    let of = [Some(&about.first), about.to.as_ref()];
    for path in of.into_iter().flatten() {
        tell_apart(sys, draft.refused.iter_mut().map(|why| (&**path, why)))
    }
    let ended = draft.ended.iter_mut();
    let failed = ended.filter_map(|(path, e)| match &mut e.end {
        End::Failed(why) => Some((&**path, why)),
        _ => None,
    });
    tell_apart(sys, failed);
    draft
}

impl Draft {
    pub(crate) fn new(sys: &dyn Sys, number: u128, kind: Kind) -> Self {
        Self {
            id: sys.random(),
            plan: Plan {
                number,
                kind,
                about: About::default(),
                time: sys.now(),
                folders: vec![],
                items: vec![],
                of: None,
                not: vec![],
                not_folders: vec![],
            },
            questions: vec![],
            about: vec![],
            ended: vec![],
            told: vec![],
            refused: None,
            needs: vec![],
            dropped: vec![],
            made: vec![],
            there: HashMap::new(),
            names: HashMap::new(),
        }
    }
    /// A plan over folders that are known already.
    pub(crate) fn over(&mut self, folders: Vec<Place>) {
        self.made = vec![None; folders.len()];
        self.plan.folders = folders;
    }
    pub(crate) fn push(&mut self, item: Item, need: Option<usize>) -> usize {
        self.plan.items.push(item);
        self.needs.push(need);
        self.dropped.push(Drop::No);
        self.plan.items.len() - 1
    }
    fn shown(&self, at: &At) -> PathBuf {
        self.plan.folders[at.folder as usize]
            .shown
            .join(at.name.os())
    }
    pub(crate) fn ask(&mut self, n: usize, clash: Clash) {
        let item = &self.plan.items[n];
        let (from, to) = (
            item.from.as_ref().map(|a| self.shown(a)),
            item.to.as_ref().map(|a| self.shown(a)),
        );
        // Windows' engine in a protected folder can add, and not replace.
        let can = |a: &&Answer| !(item.writer == Writer::Asking && **a == Answer::Replace);
        self.questions.push(Question {
            id: self.about.len() as u32,
            from: from.or(to.clone()).unwrap_or_default(),
            to,
            answers: clash.answers(false).iter().filter(can).copied().collect(),
            clash,
        });
        self.about.push(n)
    }
    /// A name like this one that nothing has, on the disk or in this job.
    fn free(&self, sys: &dyn Sys, at: &At, folder: bool) -> Name {
        let open = self.made[at.folder as usize]
            .is_none()
            .then(|| {
                sys.folder(&self.plan.folders[at.folder as usize].place, Will::Read)
                    .ok()
            })
            .flatten();
        // A drive that cannot be asked now would say no to every name there is.
        // Should this one be taken, it is a late clash.
        let is_free = |f: &Fault| f.why() == Why::Missing || f.why().away() || f.is_the_drive();
        for n in 2.. {
            let name = at.name.again(n, folder);
            let keys = [name.fold(), name.units().to_vec()];
            let there =
                |f: &Folder| !matches!(sys.open(f, &name, How::Look), Err(f) if is_free(&f));
            let taken = keys
                .into_iter()
                .any(|k| self.names.contains_key(&(at.folder, k)))
                || open.as_ref().is_some_and(there);
            if !taken || n > 100_000 {
                return name;
            }
        }
        unreachable!()
    }
    /// Take in answers. Those that were not offered are left out, and what
    /// was not answered stays a question.
    pub fn answer(&mut self, sys: &dyn Sys, answers: &[(u32, Answer)]) {
        for (id, answer) in answers {
            let Some(q) = self
                .questions
                .iter()
                .position(|q| q.id == *id && q.answers.contains(answer))
            else {
                continue;
            };
            let q = self.questions.remove(q);
            let n = self.about[*id as usize];
            match (answer, &q.clash) {
                // It was asked about all of them.
                (Answer::Skip, Clash::EmptyBin(..)) => self.dropped.fill(Drop::Quiet),
                (Answer::Skip, _) => self.dropped[n] = Drop::Skipped,
                (Answer::Both, _) => {
                    let to = self.plan.items[n]
                        .to
                        .clone()
                        .expect("only a target has a name that is taken");
                    let name = self.free(sys, &to, self.plan.items[n].folder);
                    self.names.insert((to.folder, name.fold()), n);
                    self.plan.items[n].to = Some(At { name, ..to });
                }
                (Answer::Replace, Clash::Taken(_, _, _, undo)) => {
                    let goes = if *undo { Goes::Bin } else { Goes::Aside };
                    let (stamp, name) = self.there[&n].clone();
                    let item = &mut self.plan.items[n];
                    (item.old, item.old_name) = (Some(Old { stamp, goes }), name);
                }
                (Answer::Yes, Clash::NoBin) => match &mut self.plan.items[n] {
                    // It is about what gives way, for Redo of a Replace.
                    Item { old: Some(old), .. } => old.goes = Goes::Aside,
                    // What comes back in its place still does.
                    item if item.act == Act::Unmake => item.act = Act::Delete,
                    _ => self.for_good(sys, n),
                },
                (Answer::Yes, Clash::Encryption) => self.plan.items[n].open = true,
                (Answer::Yes, Clash::Streams(names)) => self.plan.items[n].without = names.clone(),
                _ => {}
            }
        }
    }
    /// What was to go to the bin goes for good, one by one.
    fn for_good(&mut self, sys: &dyn Sys, n: usize) {
        self.dropped[n] = Drop::Quiet;
        let from = self.plan.items[n]
            .from
            .clone()
            .expect("it came from somewhere");
        let was = self.plan.items[n].was.unwrap_or_default();
        let mut maker = Maker {
            sys,
            index: HashMap::new(),
            open: HashMap::new(),
            homes: HashMap::new(),
            back: HashMap::new(),
            draft: std::mem::replace(self, Draft::new(sys, 0, Kind::Delete)),
            moving: false,
            both: false,
            may_link: true,
            holes: 0,
            row: 0,
        };
        let place = maker.draft.plan.folders[from.folder as usize].clone();
        let shown = place.shown.join(from.name.os());
        let first = maker.draft.plan.items.len();
        let r = sys.folder(&place.place, Will::Take).and_then(|f| {
            let look = sys.open(&f, &from.name, How::Look)?.look;
            // Yes was said to what was shown.
            let now = prove::shown(sys, &f, &from.name, &look)?;
            let same = now.unchanged(&was) && now.hash == was.hash;
            if !(now.same_file(&was) || same) {
                return Err(Fault::new(Call::Open, CHANGED));
            }
            maker.forever(
                &Src {
                    n: from.folder,
                    folder: Arc::new(f),
                },
                &from.name,
                look,
                None,
            )
        });
        match r {
            // For Undo, it still has to do with that item of the first job, and
            // something may come back in its place.
            Ok(top) => {
                let items = &mut maker.draft.plan.items;
                let was = items[n].clone();
                let top = &mut items[top];
                (top.origin, top.back, top.old_name) = (was.origin, was.back, was.old_name)
            }
            Err(f) => {
                // All of it or nothing: a folder that is left holds what it held.
                maker.draft.dropped[first..].fill(Drop::Quiet);
                maker.draft.next_is(maker.draft.plan.items[n].folder);
                maker.end(shown, End::Failed(f.into()))
            }
        }
        *self = maker.draft;
    }
    /// Another item stands for this one.
    pub(crate) fn goes_along(&mut self, n: usize) {
        self.dropped[n] = Drop::Quiet
    }
    /// Leave out an item, and all that goes with it, because of this.
    pub(crate) fn leave_out(&mut self, n: usize, why: Trouble) {
        if self.dropped[n] != Drop::No {
            return;
        }
        self.dropped[n] = Drop::Quiet;
        let path = self.path(n);
        let ended = Ended {
            end: End::Failed(why),
            notes: vec![],
        };
        self.next_is(self.plan.items[n].folder);
        self.ended.push((path, ended))
    }
    /// Leave out all of these, and then whatever was to replace something that
    /// was asked for and is left out, for whatever reason. Without a bin it
    /// would be gone for good, and nobody has it yet. A run does the same where
    /// a copy fails.
    pub(crate) fn leave_out_all(&mut self, sys: &dyn Sys, all: Vec<(usize, Trouble)>) {
        let skipped = (0..self.dropped.len()).filter(|n| self.dropped[*n] == Drop::Skipped);
        let mut out: HashSet<usize> = all.iter().map(|(n, _)| *n).chain(skipped).collect();
        // Those that never became an item. Looked for only when they matter.
        let failed = |e: &&(PathBuf, Ended)| matches!(e.1.end, End::Failed(_));
        let mut left = if self.plan.items.iter().any(|item| item.old.is_some()) {
            Left::of(sys, self.ended.iter().filter(failed).map(|e| &*e.0))
        } else {
            Left::default()
        };
        all.into_iter().for_each(|(n, why)| self.leave_out(n, why));
        loop {
            let count = out.len();
            // What lies in a folder goes with it.
            for (n, needs) in self.needs.iter().enumerate() {
                if needs.is_some_and(|m| out.contains(&m)) {
                    out.insert(n);
                }
            }
            let (items, folders) = (&self.plan.items, &self.plan.folders);
            for from in out.iter().filter_map(|n| items[*n].from.as_ref()) {
                left.add(&folders[from.folder as usize].place, &from.name)
            }
            let replaces = |n: &usize| {
                let item = &items[*n];
                let to = item.to.as_ref().filter(|_| item.old.is_some());
                to.is_some_and(|to| {
                    let at = &folders[to.folder as usize];
                    // By both names, when it was asked for by the short one.
                    let mut names = [Some(&to.name), item.old_name.as_ref()].into_iter();
                    names.any(|name| name.is_some_and(|name| left.holds(at, name)))
                })
            };
            let more: Vec<_> = (0..items.len())
                .filter(|n| !out.contains(n) && replaces(n))
                .collect();
            for n in more {
                self.leave_out(n, Trouble::Needed);
                out.insert(n);
            }
            if out.len() == count {
                return;
            }
        }
    }
    /// What is told of next and is no item: a folder, or not.
    fn next_is(&mut self, folder: bool) {
        if folder {
            self.plan.not_folders.push(self.ended.len() as u32)
        }
    }
    /// What an item is about, for the user.
    pub(crate) fn path(&self, n: usize) -> PathBuf {
        self.plan.items[n].path(&self.plan.folders)
    }
    /// The plan as it is carried out: without what was left out, and with the
    /// names that were chosen. What was left out is in it as well, only to be
    /// told.
    pub fn ready(mut self) -> (JobId, Plan) {
        loop {
            let gone = |n: usize| self.dropped[n] != Drop::No;
            let more: Vec<_> = (0..self.dropped.len())
                .filter(|n| !gone(*n) && self.needs[*n].is_some_and(gone))
                .collect();
            if more.is_empty() {
                break;
            }
            more.into_iter().for_each(|n| self.dropped[n] = Drop::Quiet)
        }
        // Out of the bin, a folder is only made for what comes back into it.
        let mut used = HashSet::new();
        for n in (0..self.dropped.len()).rev() {
            let made = self.plan.kind == Kind::Restore && self.plan.items[n].act == Act::Folder;
            if made && !used.contains(&n) {
                self.dropped[n] = Drop::Quiet
            } else if self.dropped[n] == Drop::No {
                used.extend(self.needs[n])
            }
        }
        self.name_folders();
        for n in 0..self.plan.items.len() {
            if self.dropped[n] == Drop::Skipped {
                let skipped = Ended {
                    end: End::Skipped,
                    notes: vec![],
                };
                self.next_is(self.plan.items[n].folder);
                self.ended.push((self.path(n), skipped))
            }
        }
        let mut keep = self.dropped.iter().map(|d| *d == Drop::No);
        self.plan.items.retain(|_| keep.next().unwrap_or(false));
        self.plan.not = self.ended;
        (self.id, self.plan)
    }
    /// Below a folder that got another name, everything has another place.
    pub(crate) fn name_folders(&mut self) {
        for n in 0..self.plan.folders.len() {
            if let Some((above, item)) = self.made[n] {
                let name = self.plan.items[item]
                    .to
                    .as_ref()
                    .expect("a folder is made somewhere")
                    .name
                    .os();
                let above = self.plan.folders[above as usize].clone();
                let place = &mut self.plan.folders[n];
                (place.place, place.shown) = (above.place.join(&name), above.shown.join(&name));
            }
        }
    }
}

impl Maker<'_> {
    fn end(&mut self, path: PathBuf, end: End) {
        self.draft.ended.push((path, Ended { end, notes: vec![] }))
    }
    fn fail(&mut self, path: PathBuf, why: impl Into<Trouble>) {
        self.end(path, End::Failed(why.into()))
    }
    /// Before `end` and `fail`, wherever it is known what that is.
    fn on(&mut self, look: &Look) -> &mut Self {
        self.draft.next_is(look.folder());
        self
    }
    fn place(&mut self, folder: &Folder) -> u32 {
        if let Some(n) = self.index.get(&folder.place) {
            return *n;
        }
        let n = self.draft.plan.folders.len() as u32;
        self.draft.plan.folders.push(Place {
            place: folder.place.clone(),
            shown: plain(&folder.dos),
            volume: folder.volume.id,
        });
        self.draft.made.push(None);
        self.index.insert(folder.place.clone(), n);
        n
    }
    /// The folder of a source, its name, and what it is. By handle, so that
    /// the stamp is what the file has and not what its folder remembers.
    fn source(&mut self, path: &Path, will: Will) -> Result<(Src, Name, Look), Trouble> {
        let path = verbatim(path).ok_or(Trouble::BadName)?;
        let (Some(above), Some(name)) = (path.parent(), Name::of(&path)) else {
            return Err(Trouble::BadName);
        };
        // Most of a selection lies in one folder.
        let folder = match self.open.get(&(above.to_owned(), will)) {
            Some(f) => f.clone(),
            None => {
                let f = Arc::new(self.sys.folder(above, will)?);
                self.open.insert((above.to_owned(), will), f.clone());
                f
            }
        };
        let file = self.sys.open(&folder, &name, How::Look)?;
        // In the letters of the disk, and not in those it was asked by. That
        // may even have been the short form of the name.
        let own = self.sys.name(&file).ok().filter(|own| {
            let again = |own| self.sys.open(&folder, own, How::Look);
            let same = |f: File| f.stamp() == file.stamp();
            *own != name && again(own).is_ok_and(same)
        });
        Ok((
            Src {
                n: self.place(&folder),
                folder,
            },
            own.unwrap_or(name),
            file.look,
        ))
    }
    /// Take out everything from this item on: it came to nothing.
    fn forget(&mut self, first: usize) {
        let draft = &mut self.draft;
        draft.dropped[first..].fill(Drop::Quiet);
        draft.names.retain(|_, n| *n < first);
        draft
            .questions
            .retain(|q| draft.about[q.id as usize] < first)
    }
    /// Whether this name means the same as one of these, which differ from it
    /// in letters at most. Some servers tell those apart and do not say so.
    /// There one name in the list says that it is one file.
    fn is_one_of(&self, at: &Folder, name: &Name, all: &[Name]) -> bool {
        let one = || {
            let list = self.sys.list(at).unwrap_or_default();
            let like = |e: &&crate::sys::Entry| e.name.fold() == name.fold();
            list.iter().filter(like).count() == 1
        };
        all.contains(name) || (!at.cased && !all.is_empty() && one())
    }
    /// As in a run: a drive that fails for so many in a row is asked for nothing
    /// more, and the rest is said to be not tried. It is one count for all that
    /// was asked for, however deep it lies.
    fn rests(&self) -> bool {
        self.row >= IN_A_ROW
    }
    /// A source was looked at. If that failed, whether it was the drive.
    fn heard(&mut self, failed: Option<bool>) {
        if !self.rests() {
            match failed {
                None => self.row = 0,
                Some(drive) => self.row += u32::from(drive),
            }
        }
    }
    /// Every source there is, once. With `one`, those that lie inside of
    /// another source are left out: they go with it. Told by the folder they
    /// really are in, so that two ways to one file are one.
    fn tops(&mut self, from: &[PathBuf], will: Will, one: bool) -> Vec<(PathBuf, Src, Name, Look)> {
        let mut all = vec![];
        for path in from {
            if self.rests() {
                self.fail(path.clone(), Trouble::Failing);
                continue;
            }
            let found = self.source(path, will);
            let failed = found.as_ref().err();
            self.heard(failed.map(|why| matches!(why, Trouble::Broken(..))));
            match found {
                Ok((src, name, look)) => all.push((path.clone(), src, name, look)),
                Err(why) => self.fail(path.clone(), why),
            }
        }
        // By folded name, and then letter by letter.
        type Same = (Arc<Folder>, Vec<Name>);
        let mut known: HashMap<(PathBuf, Vec<u16>), Same> = HashMap::new();
        let (mut out, mut nothing) = (vec![], vec![]);
        for it in all {
            let (_, same) = known
                .entry((it.1.folder.place.clone(), it.2.fold()))
                .or_insert((it.1.folder.clone(), vec![]));
            if self.is_one_of(&it.1.folder, &it.2, same) {
                nothing.push(it)
            } else {
                same.push(it.2.clone());
                out.push(it)
            }
        }
        if one {
            let within = |src: &Src| {
                src.folder.place.ancestors().any(|p| {
                    let (Some(above), Some(name)) = (p.parent(), Name::of(p)) else {
                        return false;
                    };
                    known
                        .get(&(above.to_owned(), name.fold()))
                        .is_some_and(|(above, all)| self.is_one_of(above, &name, all))
                })
            };
            let (inside, rest): (Vec<_>, Vec<_>) = out.into_iter().partition(|it| within(&it.1));
            nothing.extend(inside);
            out = rest
        }
        for (path, .., look) in nothing {
            self.on(&look).end(path, End::Nothing)
        }
        out
    }

    fn bring_all(&mut self, from: &[PathBuf], to: &Path) -> Res<()> {
        let (folder, asking) = match self.sys.folder(to, Will::Change) {
            Ok(f) => (f, false),
            // It may be read and not written to: Windows' engine can ask.
            Err(f) if f.why() == Why::Denied => (self.sys.folder(to, Will::Take)?, true),
            Err(f) => return Err(f),
        };
        if folder.volume.read_only {
            self.draft.refused = Some(Trouble::Denied);
            return Ok(());
        }
        let folder = Arc::new(folder);
        let dst = Dst {
            n: self.place(&folder),
            volume: folder.volume.clone(),
            place: folder.place.clone(),
            shown: plain(&folder.dos),
            folder: Some(folder.clone()),
        };
        let will = if self.moving { Will::Take } else { Will::Read };
        for (path, src, name, look) in self.tops(from, will, self.moving) {
            if look.folder() && starts_with(&dst.place, &src.folder.place.join(name.os())) {
                self.on(&look).fail(path, Trouble::Itself)
            } else if self.rests() && look.folder() {
                self.on(&look).fail(path, Trouble::Failing)
            } else if asking {
                self.whole(&src, &name, look, &dst)
            } else if let Err(f) = self.bring(&src, &name, look, &dst, &name, None) {
                self.on(&look).fail(path, f)
            }
        }
        // What was named is what goes directly into this folder.
        for item in &mut self.draft.plan.items {
            if item.to.as_ref().is_some_and(|to| to.folder == dst.n) {
                item.asked = item.from.as_ref().map(|from| from.name.clone())
            }
        }
        // Counted as if nothing were freed on the way.
        let need: u64 = self
            .draft
            .plan
            .items
            .iter()
            .filter(|i| matches!(i.act, Act::Copy | Act::Carry))
            .map(|i| i.size)
            .sum();
        let need = need.saturating_sub(self.holes);
        if need > 0 && need > self.sys.space(&folder)? {
            self.draft.refused = Some(Trouble::Full);
        }
        self.given_up();
        self.can_be_undone()
    }
    /// A name that this job gives up counts as free: the file that has it goes
    /// first. Sent to the bin instead, it could no longer go where it was to.
    /// Should it stay after all, its name is a late clash.
    fn given_up(&mut self) {
        let key = |at: &At| (at.folder, at.name.fold());
        let items = &self.draft.plan.items;
        let moves = items.iter().filter(|i| i.act == Act::Rename);
        let leave: HashSet<_> = moves.filter_map(|i| i.from.as_ref()).map(key).collect();
        let about = &self.draft.about;
        self.draft.questions.retain(|q| {
            let item = &items[about[q.id as usize]];
            // New folders are made before anything moves.
            let waits = item.act != Act::Folder && matches!(q.clash, Clash::Taken(..));
            !(waits && item.to.as_ref().is_some_and(|to| leave.contains(&key(to))))
        })
    }
    /// Old files can go to the bin only if all of them fit.
    fn can_be_undone(&mut self) -> Res<()> {
        let mut need: HashMap<VolumeId, u64> = HashMap::new();
        let mut rooms: HashMap<VolumeId, BinRoom> = HashMap::new();
        let taken: Vec<_> = (0..self.draft.questions.len())
            .filter(|q| matches!(self.draft.questions[*q].clash, Clash::Taken(_, _, false, _)))
            .collect();
        for q in &taken {
            let to = self.draft.plan.items[self.draft.about[*q]]
                .to
                .clone()
                .expect("a taken name is a target");
            let place = self.draft.plan.folders[to.folder as usize].clone();
            if let Clash::Taken(size, ..) = self.draft.questions[*q].clash {
                let before = need.entry(place.volume).or_default();
                *before = size
                    + if takes(self.sys, Step::RoomInBin) {
                        *before
                    } else {
                        0
                    }
            }
            if let Entry::Vacant(room) = rooms.entry(place.volume) {
                let folder = self.sys.folder(&place.place, Will::Read)?;
                room.insert(self.sys.bin(&folder)?);
            }
        }
        for q in taken {
            let to = self.draft.plan.items[self.draft.about[q]]
                .to
                .clone()
                .expect("a taken name is a target");
            let place = &self.draft.plan.folders[to.folder as usize];
            let room = rooms[&place.volume];
            let fits = room.on
                && need[&place.volume] <= room.free
                && fits_bin(&place.shown.join(to.name.os()));
            if let Clash::Taken(_, _, _, undo) = &mut self.draft.questions[q].clash {
                *undo = fits
            }
        }
        Ok(())
    }
    fn enter(&self, above: &Folder, name: &Name, seen: &Look, will: Will) -> Res<Arc<Folder>> {
        enter(self.sys, above, name, seen, will).map(Arc::new)
    }
    /// What stands at a name, or nothing.
    fn there(&self, dst: &Dst, name: &Name) -> Res<Option<Look>> {
        let Some(folder) = &dst.folder else {
            return Ok(None);
        };
        match self.sys.open(folder, name, How::Look) {
            Ok(f) => Ok(Some(f.look)),
            Err(f) if f.why() == Why::Missing => Ok(None),
            Err(f) => Err(f),
        }
    }
    /// One file, link or folder to one name. What goes wrong with it stays
    /// with it; an error is for the one who asked for it.
    fn bring(
        &mut self,
        src: &Src,
        name: &Name,
        look: Look,
        dst: &Dst,
        new: &Name,
        need: Option<usize>,
    ) -> Res<()> {
        let shown = plain(&src.folder.dos.join(name.os()));
        let same_drive = src.folder.volume.id == dst.volume.id;
        let within = self.moving && same_drive;
        let foreign = !src.folder.volume.local || !dst.volume.local;
        let by_windows = (foreign || look.encrypted() || look.cloud()) && !look.link();
        // The files of a folder are asked about one by one, unless it is moved
        // as a whole.
        let windows = by_windows && !look.folder();
        let other_name =
            shell_reads_another(&shown) || shell_reads_another(&dst.shown.join(new.os()));
        if windows && other_name {
            self.fail(shown, Trouble::Name);
            return Ok(());
        }
        if !dst.volume.lasting_ids() && Name::new(new.units()).is_err() {
            self.on(&look).fail(shown, Trouble::BadName);
            return Ok(());
        }
        let there = self.there(dst, new)?;
        let itself = there.is_some_and(|t| t.stamp.same_file(&look.stamp))
            || (src.folder.place == dst.place && src.folder.key(name) == src.folder.key(new));
        let mut new = new.clone();
        let (mut there, mut twin) = (
            there,
            self.draft.names.get(&(dst.n, dst.key(&new))).copied(),
        );
        if (itself || there.is_some() || twin.is_some()) && self.both {
            new = self.draft.free(
                self.sys,
                &At {
                    folder: dst.n,
                    name: new,
                },
                look.folder(),
            );
            (there, twin) = (None, None);
        } else if itself {
            self.on(&look).end(shown, End::Nothing);
            return Ok(());
        }
        let was = Some(look.stamp);
        let from = Some(At {
            folder: src.n,
            name: name.clone(),
        });
        let to = Some(At {
            folder: dst.n,
            name: new.clone(),
        });
        let writer = if windows {
            Writer::Windows
        } else {
            Writer::Ours
        };
        if look.folder() {
            let first = self.draft.plan.items.len();
            let dress = Some(Dress {
                attrs: Some(look.attrs),
                written: Some(look.written),
                created: self.moving.then_some(look.created),
            });
            // Two folders of one name become one, on the disk or in this job.
            let made = twin.filter(|t| self.draft.plan.items[*t].act == Act::Folder);
            let below = match (there, made) {
                (Some(t), _) if t.folder() => {
                    let above = dst.folder.as_ref().expect("something stands in it");
                    let folder = self.enter(above, &new, &t, Will::Change)?;
                    Some(Dst {
                        n: self.place(&folder),
                        volume: folder.volume.clone(),
                        place: folder.place.clone(),
                        shown: plain(&folder.dos),
                        folder: Some(folder),
                    })
                }
                (None, Some(t)) => {
                    let n = self
                        .draft
                        .made
                        .iter()
                        .position(|m| m.is_some_and(|m| m.1 == t))
                        .expect("each has a folder") as u32;
                    let place = &self.draft.plan.folders[n as usize];
                    Some(Dst {
                        n,
                        folder: None,
                        volume: dst.volume.clone(),
                        place: place.place.clone(),
                        shown: place.shown.clone(),
                    })
                }
                _ => None,
            };
            let (below, need) = match below {
                Some(below) => (below, need),
                None if within && by_windows && other_name => {
                    self.on(&look).fail(shown, Trouble::Name);
                    return Ok(());
                }
                None if within => {
                    let n = self.draft.push(
                        Item {
                            from,
                            was,
                            to,
                            writer: if by_windows {
                                Writer::Windows
                            } else {
                                Writer::Ours
                            },
                            folder: true,
                            ..Item::new(Act::Rename)
                        },
                        need,
                    );
                    self.takes(n, dst, &new, there, twin);
                    return Ok(());
                }
                None => {
                    let n = self.draft.push(
                        Item {
                            from: from.clone(),
                            was,
                            to,
                            folder: true,
                            dress,
                            ..Item::new(Act::Folder)
                        },
                        need,
                    );
                    self.takes(n, dst, &new, there, twin);
                    let below = Place {
                        place: dst.place.join(new.os()),
                        shown: dst.shown.join(new.os()),
                        volume: dst.volume.id,
                    };
                    self.draft.plan.folders.push(below.clone());
                    self.draft.made.push(Some((dst.n, n)));
                    let at = self.draft.plan.folders.len() as u32 - 1;
                    (
                        Dst {
                            n: at,
                            folder: None,
                            volume: dst.volume.clone(),
                            place: below.place,
                            shown: below.shown,
                        },
                        Some(n),
                    )
                }
            };
            if let Err(f) = self.walk(&src.folder, name, &look, &below, need) {
                // Nothing of it was seen, so nothing of it is made.
                self.forget(first);
                return Err(f);
            }
            if self.moving {
                self.draft.push(
                    Item {
                        from,
                        was,
                        folder: true,
                        dress,
                        ..Item::new(Act::Empty)
                    },
                    need,
                );
            }
            return Ok(());
        }
        if look.stamp.size > dst.volume.largest() {
            self.fail(shown, Trouble::TooLarge);
            return Ok(());
        }
        if look.link()
            && !within
            && (!dst.volume.streams || (look.tag == 0xa000_000c && !self.may_link))
        {
            self.fail(shown, Trouble::Link);
            return Ok(());
        }
        if look.away() && !within {
            self.draft.told.push((shown.clone(), Note::Fetched))
        }
        let act = match (within, self.moving) {
            (true, _) => Act::Rename,
            (_, true) => Act::Carry,
            _ => Act::Copy,
        };
        let size = if within { 0 } else { look.stamp.size };
        if !within && dst.volume.holes() {
            self.holes += look.stamp.size.saturating_sub(look.room)
        }
        let item = Item {
            from,
            was,
            to,
            writer,
            link: look.link(),
            size,
            ..Item::new(act)
        };
        let n = self.draft.push(item, need);
        self.takes(n, dst, &new, there, twin);
        if look.encrypted() && !within && !dst.volume.encrypts {
            self.draft.ask(n, Clash::Encryption)
        }
        // The mark of the internet is told about when it is lost. What else
        // would go with the source is asked about.
        if act == Act::Carry && src.folder.volume.streams && !dst.volume.streams {
            let file = self.sys.open(&src.folder, name, How::Look)?;
            let names = self.draft.plan.items[n].loses(&dst.volume, &self.sys.streams(&file)?);
            if !names.is_empty() {
                self.draft.ask(n, Clash::Streams(names))
            }
        }
        Ok(())
    }
    /// This item takes this name, or asks for it.
    fn takes(
        &mut self,
        n: usize,
        dst: &Dst,
        name: &Name,
        there: Option<Look>,
        twin: Option<usize>,
    ) {
        if twin.is_some() {
            self.draft.ask(n, Clash::Twin)
        } else if let Some(t) = there {
            let known = dst
                .folder
                .as_ref()
                .and_then(|f| self.sys.name(&self.sys.open(f, name, How::Look).ok()?).ok())
                .filter(|k| k != name);
            // Yes will be for this very file. Without a lasting number it is
            // read for that, before anybody is asked.
            let shown = |f: &Arc<Folder>| prove::shown(self.sys, f, name, &t).ok();
            let is = dst.folder.as_ref().and_then(shown);
            let stamp = is.unwrap_or(t.stamp);
            self.draft.there.insert(n, (stamp, known.clone()));
            // A folder and a file never replace each other.
            let folder = t.directory() || self.draft.plan.items[n].folder;
            self.draft
                .ask(n, Clash::Taken(t.stamp.size, t.written, folder, true));
            // One that cannot be read could not be recognized again.
            if let (None, Some(q)) = (is, self.draft.questions.last_mut()) {
                q.answers.retain(|a| *a != Answer::Replace)
            }
            // The user hears which file would go: `LETTER~1.TXT` may be the
            // short name of another one.
            if let (Some(known), Some(q)) = (known, self.draft.questions.last_mut()) {
                q.to = Some(dst.shown.join(known.os()))
            }
        }
        self.draft.names.entry((dst.n, dst.key(name))).or_insert(n);
    }
    fn walk(
        &mut self,
        above: &Folder,
        name: &Name,
        seen: &Look,
        dst: &Dst,
        need: Option<usize>,
    ) -> Res<()> {
        let will = if self.moving { Will::Take } else { Will::Read };
        let entered = self.enter(above, name, seen, will);
        let listed = entered.and_then(|f| self.sys.list(&f).map(|all| (f, all)));
        self.heard(listed.as_ref().err().map(Fault::is_the_drive));
        let (folder, all) = listed?;
        let src = Src {
            n: self.place(&folder),
            folder,
        };
        for e in all {
            if self.rests() {
                let shown = plain(&src.folder.dos.join(e.name.os()));
                self.on(&e.look).fail(shown, Trouble::Failing);
                continue;
            }
            // What each file is has to be known exactly. A list may be old, as
            // for a file with several names.
            let look = if !e.look.folder() {
                let open = self.sys.open(&src.folder, &e.name, How::Look);
                self.heard(open.as_ref().err().map(Fault::is_the_drive));
                open.map(|f| f.look)
            } else {
                Ok(e.look)
            };
            let r = look.and_then(|look| self.bring(&src, &e.name, look, dst, &e.name, need));
            if let Err(f) = r {
                let shown = plain(&src.folder.dos.join(e.name.os()));
                self.on(&e.look).fail(shown, f)
            }
        }
        Ok(())
    }
    /// Into a protected folder: as one order, so that Windows asks once.
    fn whole(&mut self, src: &Src, name: &Name, look: Look, dst: &Dst) {
        let shown = plain(&src.folder.dos.join(name.os()));
        let mut sum = Sum {
            names: shell_reads_another(&shown) || shell_reads_another(&dst.shown.join(name.os())),
            ..Sum::default()
        };
        match sum.add(self.sys, &src.folder, name, look) {
            Err(f) => return self.on(&look).fail(shown, f),
            // It would follow links, and take one name for another.
            Ok(()) if sum.links || sum.names => {
                return self.on(&look).fail(
                    shown,
                    if sum.links {
                        Trouble::Link
                    } else {
                        Trouble::Name
                    },
                )
            }
            Ok(()) => {}
        }
        let there = match self.there(dst, name) {
            Ok(there) => there,
            Err(f) => return self.on(&look).fail(shown, f),
        };
        let within = self.moving && src.folder.volume.id == dst.volume.id;
        let act = match (within, self.moving) {
            (true, _) => Act::Rename,
            (_, true) => Act::Carry,
            _ => Act::Copy,
        };
        let item = Item {
            writer: Writer::Asking,
            from: Some(At {
                folder: src.n,
                name: name.clone(),
            }),
            was: Some(look.stamp),
            to: Some(At {
                folder: dst.n,
                name: name.clone(),
            }),
            folder: look.folder(),
            size: sum.size,
            ..Item::new(act)
        };
        let n = self.draft.push(item, None);
        let twin = self.draft.names.get(&(dst.n, dst.key(name))).copied();
        self.takes(n, dst, name, there, twin);
    }

    fn rename(&mut self, pairs: &[(PathBuf, Name)]) -> Res<()> {
        let mut all = vec![];
        for (path, new) in pairs {
            if Name::new(new.units()).is_err() {
                self.fail(path.clone(), Trouble::BadName);
                continue;
            }
            match self.source(path, Will::Change).or_else(|why| {
                if why == Trouble::Denied {
                    self.source(path, Will::Take)
                } else {
                    Err(why)
                }
            }) {
                Ok((_, name, look)) if name == *new => {
                    self.on(&look).end(path.clone(), End::Nothing)
                }
                Ok((src, name, look)) => all.push((path, src, name, look, new)),
                Err(why) => self.fail(path.clone(), why),
            }
        }
        // A name that one of these gives up is free for another.
        let given: Vec<_> = all
            .iter()
            .map(|(_, src, name, _, _)| (src.n, src.folder.key(name)))
            .collect();
        for (path, src, name, look, new) in all {
            let dst = Dst {
                n: src.n,
                volume: src.folder.volume.clone(),
                place: src.folder.place.clone(),
                shown: plain(&src.folder.dos),
                folder: Some(src.folder.clone()),
            };
            let there = match self.there(&dst, new) {
                Ok(there) => there.filter(|_| !given.contains(&(src.n, src.folder.key(new)))),
                Err(f) => {
                    self.on(&look).fail(path.clone(), f);
                    continue;
                }
            };
            let foreign = !src.folder.volume.local || look.cloud() || look.encrypted();
            let writer = match (src.folder.change, foreign) {
                (false, _) => Writer::Asking,
                (_, true) => Writer::Windows,
                _ => Writer::Ours,
            };
            let other = |n: &Name| shell_reads_another(&dst.shown.join(n.os()));
            if writer != Writer::Ours && (other(&name) || other(new)) {
                self.on(&look).fail(path.clone(), Trouble::Name);
                continue;
            }
            let twin = self.draft.names.get(&(dst.n, dst.key(new))).copied();
            let item = Item {
                folder: look.folder(),
                writer,
                from: Some(At {
                    folder: src.n,
                    name,
                }),
                was: Some(look.stamp),
                to: Some(At {
                    folder: src.n,
                    name: new.clone(),
                }),
                asked: Some(new.clone()),
                link: look.link(),
                ..Item::new(Act::Rename)
            };
            let n = self.draft.push(item, None);
            self.takes(n, &dst, new, there, twin);
        }
        self.can_be_undone()
    }
    fn new_folder(&mut self, at: &Path, name: &Name) -> Res<()> {
        let folder = self.sys.folder(at, Will::Change)?;
        let n = self.place(&folder);
        if Name::new(name.units()).is_err() {
            self.draft.refused = Some(Trouble::BadName);
            return Ok(());
        }
        let mut to = At {
            folder: n,
            name: name.clone(),
        };
        match self.sys.open(&folder, name, How::Look) {
            Err(f) if f.why() == Why::Missing => {}
            Err(f) if f.why().away() || f.is_the_drive() => return Err(f),
            _ => to.name = self.draft.free(self.sys, &to, true),
        }
        self.draft.push(
            Item {
                to: Some(to),
                asked: Some(name.clone()),
                folder: true,
                ..Item::new(Act::Folder)
            },
            None,
        );
        Ok(())
    }

    /// To the bin, or for good.
    fn away(&mut self, what: &[PathBuf], forever: bool) -> Res<()> {
        let mut need: HashMap<VolumeId, (u64, BinRoom)> = HashMap::new();
        let mut binned = vec![];
        for (path, src, name, look) in self.tops(what, Will::Take, true) {
            // Each of them is read whole here, or everything in it is.
            if self.rests() {
                self.on(&look).fail(path, Trouble::Failing);
                continue;
            }
            if forever {
                let first = self.draft.plan.items.len();
                let all = self.forever(&src, &name, look, None);
                self.heard(all.as_ref().err().map(Fault::is_the_drive));
                match all {
                    Ok(top) => {
                        self.draft.ask(top, Clash::Forever);
                        self.draft.needs[first..top].fill(Some(top))
                    }
                    Err(f) => {
                        self.draft.dropped[first..].fill(Drop::Quiet);
                        self.on(&look).fail(path, f)
                    }
                }
                continue;
            }
            let mut sum = Sum::default();
            let room = match need.get(&src.folder.volume.id) {
                Some((_, room)) => *room,
                None => self.sys.bin(&src.folder)?,
            };
            if let Err(f) = sum.add(self.sys, &src.folder, &name, look) {
                self.on(&look).fail(path, f);
                continue;
            }
            need.entry(src.folder.volume.id).or_insert((0, room)).0 += sum.size;
            let asking = matches!(self.sys.open(&src.folder, &name, How::Rename), Err(f) if f.why() == Why::Denied);
            let item = Item {
                writer: if asking {
                    Writer::Asking
                } else {
                    Writer::Windows
                },
                from: Some(At {
                    folder: src.n,
                    name: name.clone(),
                }),
                was: Some(look.stamp),
                link: look.link(),
                folder: look.folder(),
                size: sum.size,
                ..Item::new(Act::Recycle)
            };
            let n = self.draft.push(item, None);
            let fits = fits_bin(&src.folder.dos.join(name.os()));
            binned.push((n, src, name, look, fits));
        }
        for (n, src, name, look, fits) in binned {
            let (need, room) = need[&src.folder.volume.id];
            if !room.on || need > room.free || !fits {
                // Yes will be for this very file. One that cannot be read now
                // is not known again then, and stays.
                if let Ok(is) = prove::shown(self.sys, &src.folder, &name, &look) {
                    self.draft.plan.items[n].was = Some(is)
                }
                self.draft.ask(n, Clash::NoBin)
            }
        }
        Ok(())
    }
    /// Everything below a folder, then the folder. The number of its own item.
    fn forever(&mut self, src: &Src, name: &Name, look: Look, need: Option<usize>) -> Res<usize> {
        let was = prove::shown(self.sys, &src.folder, name, &look)?;
        let item = |act| Item {
            from: Some(At {
                folder: src.n,
                name: name.clone(),
            }),
            was: Some(was),
            link: look.link(),
            folder: look.folder(),
            size: look.stamp.size,
            ..Item::new(act)
        };
        if !look.folder() {
            return Ok(self.draft.push(item(Act::Delete), need));
        }
        let folder = self.enter(&src.folder, name, &look, Will::Take)?;
        let below = Src {
            n: self.place(&folder),
            folder,
        };
        for e in self.sys.list(&below.folder)? {
            let look = if e.look.folder() {
                e.look
            } else {
                self.sys.open(&below.folder, &e.name, How::Look)?.look
            };
            self.forever(&below, &e.name, look, need)?;
        }
        Ok(self.draft.push(item(Act::Empty), need))
    }

    // --- the bin -------------------------------------------------------------

    /// Where something in a bin was, from Windows' note beside it. On the drive
    /// that this bin is on: it may have had another letter then.
    fn was_at(&self, bin: &Folder, name: &Name) -> Result<PathBuf, Trouble> {
        let note = bin::note_of(name).ok_or(Trouble::NotInBin)?;
        let read = || -> Res<Vec<u8>> {
            let note = self.sys.open(bin, &note, How::ReadAnyway)?;
            let size = note.stamp().size.min(bin::LONGEST as u64);
            let mut text = vec![0; size as usize];
            let n = prove::fill(self.sys, &note, 0, &mut text)?;
            text.truncate(n);
            Ok(text)
        };
        let from = match read() {
            Ok(text) => bin::note_says(&text).ok_or(Trouble::NoNote)?,
            Err(f) if f.why() == Why::Missing => return Err(Trouble::NoNote),
            Err(f) => return Err(f.into()),
        };
        let bin = plain(&bin.dos);
        let root = bin.parent().and_then(Path::parent).ok_or(Trouble::NoNote)?;
        let skip = if starts_with(&from, root) {
            root.components().count()
        } else {
            2
        };
        let rest: PathBuf = from.components().skip(skip).collect();
        // One that leads somewhere else is none that Windows has written.
        let whole = verbatim(&root.join(rest)).filter(|_| from.is_absolute());
        whole.map(|p| plain(&p)).ok_or(Trouble::NoNote)
    }
    /// Whether this folder is the bin of this user that was asked for. A link in
    /// its place leads to something else, and be it the bin of another drive.
    fn is_bin(&self, asked: &Path, at: &Folder) -> bool {
        let asked = plain(asked);
        let bins = self.sys.bins(Some(&asked));
        same_path(&asked, &plain(&at.dos)) && bins.iter().any(|b| same_path(b, &asked))
    }
    fn restore(&mut self, what: &[PathBuf]) -> Res<()> {
        let mut all = vec![];
        let mut bins: HashMap<PathBuf, bool> = HashMap::new();
        for (path, src, name, look) in self.tops(what, Will::Take, false) {
            let asked = verbatim(&path).and_then(|p| Some(p.parent()?.to_owned()));
            let asked = asked.unwrap_or_default();
            let is_bin = bins.get(&asked).copied();
            let is_bin = is_bin.unwrap_or_else(|| self.is_bin(&asked, &src.folder));
            bins.insert(asked, is_bin);
            let from = if is_bin {
                self.was_at(&src.folder, &name)
            } else {
                Err(Trouble::NotInBin)
            };
            match from {
                Ok(from) => all.push((from, src, name, look)),
                Err(why) => self.on(&look).fail(path, why),
            }
        }
        for (_, ended) in &mut self.draft.ended {
            if ended.end == End::Failed(Trouble::Missing) {
                ended.end = End::Failed(Trouble::NotInBin)
            }
        }
        if let Some(first) = all.first() {
            self.draft.plan.about.first = first.0.clone()
        }
        // A folder comes before what had been thrown away out of it.
        all.sort_by_key(|it| it.0.components().count());
        for (from, src, name, look) in all {
            if let Err(why) = self.comes_back(&from, &src, &name, look) {
                self.on(&look).fail(from, why)
            }
        }
        self.can_be_undone()
    }
    /// One thing in the bin, to where it was.
    fn comes_back(
        &mut self,
        from: &Path,
        src: &Src,
        lies: &Name,
        look: Look,
    ) -> Result<(), Trouble> {
        let (Some(above), Some(name)) = (from.parent(), Name::of(from)) else {
            return Err(Trouble::NoNote);
        };
        // Before a folder is made for it.
        if shell_reads_another(from) {
            return Err(Trouble::Name);
        }
        let (dst, need) = self.home(above, src.folder.volume.id)?;
        if shell_reads_another(&dst.shown.join(name.os())) {
            return Err(Trouble::Name);
        }
        let there = self.there(&dst, &name)?;
        let twin = self.draft.names.get(&(dst.n, dst.key(&name))).copied();
        // Windows can ask where only an administrator may write.
        let asking = dst.folder.as_ref().is_some_and(|f| !f.change);
        let item = Item {
            writer: if asking { Writer::Asking } else { Writer::Ours },
            to: Some(At {
                folder: dst.n,
                name: name.clone(),
            }),
            back: Some(Binned {
                stamp: look.stamp,
                place: src.folder.place.join(lies.os()),
            }),
            known: Some(from.to_owned()),
            asked: Some(name.clone()),
            link: look.link(),
            folder: look.folder(),
            ..Item::new(Act::Restore)
        };
        let n = self.draft.push(item, need);
        if look.folder() {
            self.back.entry(key(from)).or_insert(n);
        }
        self.takes(n, &dst, &name, there, twin);
        Ok(())
    }
    /// The folder something was in, by its path. What of it is gone is made
    /// again, once for all that was in it, or comes out of the bin itself.
    fn home(&mut self, at: &Path, drive: VolumeId) -> Result<(Dst, Option<usize>), Trouble> {
        if let Some(home) = self.homes.get(&key(at)) {
            return Ok(home.clone());
        }
        let found = match self.sys.folder(at, Will::Change) {
            Err(f) if f.why() == Why::Denied => self.sys.folder(at, Will::Take),
            r => r,
        };
        let home = match found {
            Ok(folder) => {
                // By a link on the way it may be another drive by now.
                if folder.volume.id != drive && takes(self.sys, Step::SameDrive) {
                    return Err(Trouble::Folder);
                }
                let dst = Dst {
                    n: self.place(&folder),
                    volume: folder.volume.clone(),
                    place: folder.place.clone(),
                    shown: plain(&folder.dos),
                    folder: Some(Arc::new(folder)),
                };
                (dst, None)
            }
            Err(f) if f.why() == Why::Missing => {
                let (Some(above), Some(name)) = (at.parent(), Name::of(at)) else {
                    return Err(Trouble::Gone);
                };
                let (above, need) = self.home(above, drive)?;
                let n = match self.back.get(&key(at)) {
                    Some(n) => *n,
                    // Nobody can be asked for an administrator for that.
                    None if above.folder.as_ref().is_some_and(|f| !f.change) => {
                        return Err(Trouble::Denied)
                    }
                    None => {
                        let to = Some(At {
                            folder: above.n,
                            name: name.clone(),
                        });
                        let item = Item {
                            to,
                            folder: true,
                            ..Item::new(Act::Folder)
                        };
                        let n = self.draft.push(item, need);
                        self.draft.names.insert((above.n, above.key(&name)), n);
                        n
                    }
                };
                let place = Place {
                    place: above.place.join(name.os()),
                    shown: above.shown.join(name.os()),
                    volume: drive,
                };
                self.draft.plan.folders.push(place.clone());
                self.draft.made.push(Some((above.n, n)));
                let dst = Dst {
                    n: self.draft.plan.folders.len() as u32 - 1,
                    folder: None,
                    volume: above.volume,
                    place: place.place,
                    shown: place.shown,
                };
                (dst, Some(n))
            }
            // Something else has its name, say.
            Err(f) if f.why() == Why::Other => return Err(Trouble::Folder),
            Err(f) => return Err(f.into()),
        };
        self.homes.insert(key(at), home.clone());
        Ok(home)
    }

    /// All that lies in these bins now goes for good, each by what it is now.
    /// Only what has Windows' note beside it: all else is in nobody's list, so
    /// nobody can say yes to it, and it may be about to come or to go.
    fn empty_bin(&mut self, drive: Option<&Path>) {
        let mut tops = vec![];
        for bin in self.sys.bins(drive) {
            let root = bin.parent().and_then(Path::parent).unwrap_or(&bin);
            let folder = self.sys.folder(&bin, Will::Take);
            let listed = folder.and_then(|f| {
                if !self.is_bin(&bin, &f) {
                    return Err(Fault::new(Call::Folder, CHANGED));
                }
                Ok((self.sys.list(&f)?, f))
            });
            let (list, folder) = match listed {
                Ok(it) => it,
                // Nobody has thrown anything away on this drive.
                Err(f) if f.why() == Why::Missing => continue,
                Err(f) => {
                    self.fail(root.to_owned(), f);
                    continue;
                }
            };
            let src = Src {
                n: self.place(&folder),
                folder: Arc::new(folder),
            };
            for e in list {
                let from = match self.was_at(&src.folder, &e.name) {
                    Ok(from) => from,
                    Err(Trouble::NotInBin | Trouble::NoNote) => continue,
                    // It is one of those the user means, and it stays. Where it
                    // was, nobody can say just now.
                    Err(why) => {
                        let shown = plain(&src.folder.dos.join(e.name.os()));
                        self.on(&e.look).fail(shown, why);
                        continue;
                    }
                };
                match self.one_for_good(&src, &e, &from) {
                    Ok(top) => tops.push(top),
                    Err(f) => self.on(&e.look).fail(from, f),
                }
            }
        }
        let Some(first) = tops.first() else { return };
        let items = self.draft.plan.items.iter().zip(&self.draft.dropped);
        let size = items.filter(|i| *i.1 == Drop::No).map(|i| i.0.size).sum();
        let count = tops.len() as u32;
        self.draft.plan.about.count = count;
        self.draft.ask(*first, Clash::EmptyBin(count, size));
        if let Some(q) = self.draft.questions.last_mut() {
            q.from = drive.map(Path::to_owned).unwrap_or_default()
        }
    }
    /// One thing in a bin with everything in it, known by where it was.
    fn one_for_good(&mut self, src: &Src, e: &crate::sys::Entry, from: &Path) -> Res<usize> {
        let (items, folders) = (self.draft.plan.items.len(), self.draft.plan.folders.len());
        // A list may be old. What it is has to be known exactly.
        let look = self.sys.open(&src.folder, &e.name, How::Look)?.look;
        let top = self.forever(src, &e.name, look, None).inspect_err(|_| {
            // All of it or nothing: a folder that is left holds what it held.
            if takes(self.sys, Step::WholeFolder) {
                self.forget(items)
            }
        })?;
        self.draft.needs[items..top].fill(Some(top));
        self.draft.plan.items[top].known = Some(from.to_owned());
        let lies = src.folder.place.join(e.name.os());
        for place in &mut self.draft.plan.folders[folders..] {
            if let Ok(rest) = place.place.strip_prefix(&lies) {
                place.shown = from.join(rest)
            }
        }
        Ok(top)
    }
}
/// Into a folder that was seen in a list, or at its name. Opening it follows
/// links, so if a junction has taken its place since, that is no longer the
/// folder the user sees: what lies behind it is not in this tree. While it is
/// open nobody can put something else there.
fn enter(sys: &dyn Sys, above: &Folder, name: &Name, seen: &Look, will: Will) -> Res<Folder> {
    let folder = sys.folder(&above.place.join(name.os()), will)?;
    let now = sys.open(above, name, How::Look)?.look;
    let id = folder.stamp.id;
    let same = if id != 0 {
        now.stamp.id == id && seen.stamp.id == id
    } else {
        same_path(&folder.place, &above.place.join(name.os()))
    };
    if now.folder() && same {
        Ok(folder)
    } else {
        Err(Fault::new(Call::Folder, CHANGED))
    }
}
/// All of one thing together, with everything in it.
#[derive(Default)]
pub(crate) struct Sum {
    pub size: u64,
    links: bool,
    names: bool,
}
impl Sum {
    pub fn add(&mut self, sys: &dyn Sys, above: &Folder, name: &Name, look: Look) -> Res<()> {
        self.links |= look.link();
        self.names |= name.shell_gets_wrong();
        self.size += look.stamp.size;
        if look.folder() {
            let folder = enter(sys, above, name, &look, Will::Read)?;
            self.names |= folder.cased;
            for e in sys.list(&folder)? {
                self.add(sys, &folder, &e.name, e.look)?
            }
        }
        Ok(())
    }
}
/// Windows' engine takes neither such a name nor such a path to the bin.
pub(crate) fn fits_bin(path: &Path) -> bool {
    let path = plain(path);
    let device = Name::of(&path).is_some_and(|n| n.is_a_device());
    !shell_reads_another(&path) && !device && wide(path.as_os_str()).len() < 259
}
