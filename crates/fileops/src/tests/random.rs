//! T13: random operations against a model that knows the right answer.
//!
//! The model is a list of paths and contents, and the rules a user would name:
//! what a copy, a move, a name and an answer do. It shares nothing with the
//! engine but `Name::again`. Where a request gets in its own way, the model
//! does not know the answer. Then the test asks what always has to hold:
//! nothing is lost, nothing foreign is there, nothing of ours is left.
use super::{changes::Until, stops::old_files_are_there, world::*};
use crate::{job::*, lab::*, names::*, plan::*, run::*, sys::Sys};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering::*},
    time::{Duration, Instant},
};

/// Paths below the room with `/`, a folder's with one at the end. As `seen`.
type Files = BTreeMap<String, String>;

/// The user's part of a room, without a look into the bins.
fn read(room: &Room) -> Files {
    fn walk(at: &Path, base: &str, out: &mut Files) {
        for e in fs::read_dir(at).unwrap().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name == "$Recycle.Bin" || (base.is_empty() && name == "home") {
                continue;
            }
            let key = format!("{base}{name}");
            if e.file_type().unwrap().is_dir() {
                walk(&e.path(), &format!("{key}/"), out);
                out.insert(format!("{key}/"), String::new());
            } else {
                out.insert(key, fs::read_to_string(e.path()).unwrap());
            }
        }
    }
    let mut out = Files::new();
    walk(room.path(), "", &mut out);
    out
}
fn low(s: &str) -> String {
    s.to_ascii_lowercase()
}
/// The folder of a path, with its `/`, and the name in it.
fn split(path: &str) -> (&str, &str) {
    let path = path.trim_end_matches('/');
    path.split_at(path.rfind('/').map_or(0, |n| n + 1))
}
/// What has this name in the letters of the disk, a folder with its `/`.
fn find(files: &Files, path: &str) -> Option<String> {
    let want = low(path.trim_end_matches('/'));
    files
        .keys()
        .find(|k| low(k.trim_end_matches('/')) == want)
        .cloned()
}
fn below(files: &Files, folder: &str) -> Vec<String> {
    files
        .keys()
        .filter(|k| folder.ends_with('/') && k.starts_with(folder) && k.len() > folder.len())
        .cloned()
        .collect()
}
/// Those directly in a folder.
fn inside(files: &Files, folder: &str) -> Vec<String> {
    below(files, folder)
        .into_iter()
        .filter(|k| split(k).0 == folder)
        .collect()
}
/// Everything at and below a path goes from here to there.
fn carry(files: &mut Files, from: &str, to: &str) {
    let all: Vec<_> = files
        .keys()
        .filter(|k| *k == from || (from.ends_with('/') && k.starts_with(from)))
        .cloned()
        .collect();
    for k in all {
        let v = files.remove(&k).unwrap();
        files.insert(format!("{to}{}", &k[from.len()..]), v);
    }
}
fn again(name: &str, n: u32, folder: bool) -> String {
    Name::text(name).unwrap().again(n, folder).to_string()
}

/// What there was, and what is there and should not be, or the other way.
fn differs(before: &Files, now: &Files, want: &Files) -> String {
    let not = |a: &Files, b: &Files| {
        shown(
            &a.iter()
                .filter(|(k, v)| b.get(*k) != Some(v))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        )
    };
    format!(
        "on {:?}: there is {:?}, and there should be {:?}",
        shown(before),
        not(now, want),
        not(want, now)
    )
}

/// Where a step goes to: a folder that is there, or one another step makes.
#[derive(Clone)]
enum Into {
    There(String),
    Made(usize),
}
#[derive(Clone, Copy, PartialEq)]
enum What {
    File,
    /// A folder with all that is in it, by its name alone.
    Whole,
    /// A new folder, for what comes into it.
    Folder,
    /// A folder that is left when all has moved out.
    Empty,
}
struct Step {
    what: What,
    from: String,
    into: Into,
    name: String,
    need: Option<usize>,
    /// What has the name: a path of the disk.
    clash: Option<String>,
    answer: Option<Answer>,
}
/// A request as the model sees it.
struct Way<'a> {
    files: &'a Files,
    steps: Vec<Step>,
    /// Names that are spoken for, by folder.
    names: BTreeSet<(String, String)>,
    moving: bool,
    both: bool,
    other_drive: bool,
}
impl Way<'_> {
    fn key(&self, into: &Into) -> String {
        match into {
            Into::There(p) => low(p),
            Into::Made(n) => format!("?{n}"),
        }
    }
    fn free(&self, into: &Into, name: &str, folder: bool) -> String {
        for n in 2.. {
            let new = again(name, n, folder);
            let there =
                matches!(into, Into::There(p) if find(self.files, &format!("{p}{new}")).is_some());
            if !there && !self.names.contains(&(self.key(into), low(&new))) {
                return new;
            }
        }
        unreachable!()
    }
    fn push(&mut self, step: Step) -> usize {
        self.names.insert((self.key(&step.into), low(&step.name)));
        self.steps.push(step);
        self.steps.len() - 1
    }
    fn bring(&mut self, from: &str, into: &Into, need: Option<usize>) {
        let (home, name) = split(from);
        let folder = from.ends_with('/');
        let mut name = name.to_owned();
        let mut clash = match into {
            Into::There(p) => find(self.files, &format!("{p}{name}")),
            Into::Made(_) => None,
        };
        let itself = matches!(into, Into::There(p) if low(p) == low(home));
        // One that came before may have been given this name.
        if self.both && (clash.is_some() || self.names.contains(&(self.key(into), low(&name)))) {
            name = self.free(into, &name, folder);
            clash = None
        } else if itself {
            return;
        }
        let step = |what, clash| Step {
            what,
            from: from.into(),
            into: into.clone(),
            name: name.clone(),
            need,
            clash,
            answer: None,
        };
        if !folder {
            self.push(step(What::File, clash));
            return;
        }
        let (below, need) = match clash {
            Some(c) if c.ends_with('/') => (Into::There(c), need),
            clash if self.moving && !self.other_drive => {
                self.push(step(What::Whole, clash));
                return;
            }
            clash => {
                let n = self.push(step(What::Folder, clash));
                (Into::Made(n), Some(n))
            }
        };
        for child in inside(self.files, from) {
            self.bring(&child, &below, need)
        }
        if self.moving {
            self.steps.push(Step {
                what: What::Empty,
                from: from.into(),
                into: into.clone(),
                name,
                need,
                clash: None,
                answer: None,
            })
        }
    }
    /// Names that others in this request give up are not in the way.
    fn given_up(&mut self) {
        let going = self.steps.iter().filter(|s| s.what != What::Empty);
        let leave: BTreeSet<_> = going.map(|s| low(&s.from)).collect();
        for s in &mut self.steps {
            if s.clash.as_ref().is_some_and(|c| leave.contains(&low(c))) {
                s.clash = None
            }
        }
    }
    fn dropped(&self, n: usize) -> bool {
        self.steps[n].answer == Some(Answer::Skip)
            || self.steps[n].need.is_some_and(|n| self.dropped(n))
    }
    fn target(&self, n: usize) -> String {
        let s = &self.steps[n];
        let slash = if s.what == What::File || !s.from.ends_with('/') {
            ""
        } else {
            "/"
        };
        match &s.into {
            Into::There(p) => format!("{p}{}{slash}", s.name),
            Into::Made(m) => format!("{}{}{slash}", self.target(*m), s.name),
        }
    }
    /// A step that takes from where another one puts: what comes first
    /// decides, and the model does not know that. Nor does it when a name was
    /// to be given up and then is not.
    fn tangled(&self) -> bool {
        let all: Vec<_> = (0..self.steps.len())
            .filter(|n| !self.dropped(*n) && self.steps[*n].what != What::Empty)
            .collect();
        let to: Vec<_> = all.iter().map(|n| low(&self.target(*n))).collect();
        let from = |n: &usize| {
            let from = low(&self.steps[*n].from);
            to.iter().any(|t| {
                *t == from
                    || (from.ends_with('/') && t.starts_with(&from))
                    || t.trim_end_matches('/') == from.trim_end_matches('/')
            })
        };
        (0..self.steps.len())
            .filter(|n| self.steps[*n].what != What::Empty)
            .any(|n| from(&n))
    }
}

/// Everything the test knows about one room.
struct Model {
    files: Files,
    /// Contents that have to be somewhere, in a folder or in a bin.
    alive: BTreeSet<String>,
    /// All contents there ever were.
    ever: BTreeSet<String>,
    next: u64,
    /// Jobs with what was there before and after, the newest last.
    jobs: Vec<Turned>,
    /// Nothing has happened since the last of these.
    fresh: bool,
}
struct Turned {
    id: JobId,
    before: Files,
    after: Files,
    undone: bool,
    /// All of it was done, and each time it was turned. What was gone by then
    /// does not come again.
    whole: bool,
    /// It put things into the bin, which gives each back as it went in.
    binned: bool,
}
impl Turned {
    /// It was turned, among these files and to these.
    fn turn(&mut self, was: Files, now: &Files, all: bool) {
        // A folder can hold more by now than the first time. What went into
        // the bin just now is what comes back. Of the other jobs one that was
        // turned among other files says nothing about the next time.
        let (from, to) = if self.undone {
            (&mut self.before, &mut self.after)
        } else {
            (&mut self.after, &mut self.before)
        };
        self.whole &= all && (self.binned || *from == was);
        if self.binned {
            (*from, *to) = (was, now.clone());
        }
        self.undone = !self.undone;
    }
}
impl Model {
    fn content(&mut self) -> String {
        self.next += 1;
        let c = format!("c{}", self.next);
        self.ever.insert(c.clone());
        self.alive.insert(c.clone());
        c
    }
    /// The user has given these up. Those that are elsewhere as well stay.
    fn give_up(&mut self, gone: impl IntoIterator<Item = String>) {
        for c in gone {
            if !self.files.values().any(|v| *v == c) {
                self.alive.remove(&c);
            }
        }
    }
}

/// Which drives there are: rules, and whether each of a, b, c has a bin.
type Place = (fn(&Room) -> Rules, [bool; 3]);
const PLACES: [Place; 4] = [
    (plain_rules, [true; 3]),
    (two_drives, [true; 3]),
    (two_drives_no_bin, [false; 3]),
    (a_stick, [true, false, true]),
];
#[derive(Default)]
struct Tally {
    /// Requests, those where the model knew every file, those that were
    /// stopped, cancelled, taken back, and refused to be taken back.
    all: AtomicU64,
    known: AtomicU64,
    stopped: AtomicU64,
    cancelled: AtomicU64,
    turned: AtomicU64,
    refused: AtomicU64,
}
impl Tally {
    fn text(&self) -> String {
        let n = |a: &AtomicU64| a.load(Relaxed);
        format!(
            "{} operations: {} known to every file, {} taken back or done again, {} of those refused, {} stopped, {} cancelled",
            n(&self.all),
            n(&self.known),
            n(&self.turned),
            n(&self.refused),
            n(&self.stopped),
            n(&self.cancelled)
        )
    }
}

/// One room and what happens in it. The same seed does the same again.
struct Life<'a> {
    dice: Dice,
    model: Model,
    world: Option<World>,
    place: usize,
    tally: &'a Tally,
    /// What happened, for whoever has to look for a fault.
    told: Vec<String>,
    /// What each item of the bins holds.
    bin: BTreeMap<PathBuf, Vec<String>>,
    room: Room,
}
const FILES: [&str; 5] = ["n.txt", "m.txt", "N.txt", "o", "n (2).txt"];
const FOLDERS: [&str; 4] = ["d", "e", "D", "o"];
const TOPS: [&str; 3] = ["a/", "b/", "c/"];

impl<'a> Life<'a> {
    fn new(seed: u64, tally: &'a Tally) -> Self {
        let room = Room::new("random");
        TOPS.iter()
            .for_each(|t| fs::create_dir(room.at(t)).unwrap());
        let files = read(&room);
        let model = Model {
            files,
            alive: BTreeSet::new(),
            ever: BTreeSet::new(),
            next: 0,
            jobs: vec![],
            fresh: false,
        };
        let mut life = Self {
            dice: Dice(seed | 1),
            model,
            world: None,
            place: 0,
            tally,
            told: vec![],
            bin: BTreeMap::new(),
            room,
        };
        // The first throws of like seeds are alike.
        for _ in 0..20 {
            life.dice.below(2);
        }
        life.place = life.dice.below(PLACES.len() as u64) as usize;
        life.open(None);
        life
    }
    fn rules(&self) -> Rules {
        PLACES[self.place].0(&self.room)
    }
    fn open(&mut self, stop: Option<Stop>) {
        self.world = None;
        self.world = World::new(
            &self.room,
            Rules {
                stop,
                ..self.rules()
            },
        )
        .ok();
    }
    fn world(&self) -> &World {
        self.world.as_ref().expect("it is open")
    }
    fn bin(&self, path: &str) -> bool {
        PLACES[self.place].1[usize::from(path.as_bytes()[0] - b'a')]
    }
    fn drive(&self, path: &str) -> bool {
        self.place != 0 && path.starts_with('b')
    }
    /// A folder, the tops more often than those deep down.
    fn folder(&mut self) -> String {
        let all: Vec<_> = self
            .model
            .files
            .keys()
            .filter(|k| k.ends_with('/'))
            .cloned()
            .collect();
        if self.dice.below(2) == 0 {
            return self.dice.of(&TOPS).to_string();
        }
        self.dice.of(&all).clone()
    }
    /// Some of what is in one folder, as a user selects it.
    fn some(&mut self) -> Vec<String> {
        for _ in 0..5 {
            let at = self.folder();
            let all = inside(&self.model.files, &at);
            if !all.is_empty() {
                let most = 1 + self.dice.below(3);
                let few: BTreeSet<_> = (0..most).map(|_| self.dice.of(&all).clone()).collect();
                return few.into_iter().collect();
            }
        }
        vec![]
    }

    /// Write down what happens next, and what there is before it.
    fn tell(&mut self, what: String) {
        let room = format!("{:?}", self.room.path());
        let what = what.replace(room.trim_matches('"'), "");
        self.told
            .push(format!("{:?}\n  {what}", shown(&self.model.files)))
    }
    /// One thing happens.
    fn step(&mut self) -> Result<(), String> {
        let many = self.model.files.len() > 26;
        let what = self.dice.below(100);
        if self.model.files.len() < 8 || what < 6 {
            return self.somebody();
        }
        self.tally.all.fetch_add(1, Relaxed);
        match what {
            _ if many => self.away(),
            0..=29 => self.bring(false),
            30..=54 => self.bring(true),
            55..=69 => self.rename(),
            70..=74 => self.new_folder(),
            75..=80 => self.away(),
            81..=84 => self.back(),
            85 => self.empty(),
            _ => self.turn(),
        }
    }
    /// Another program makes a file or writes into one.
    fn somebody(&mut self) -> Result<(), String> {
        self.model.fresh = false;
        let content = self.model.content();
        let at = self.folder();
        let path = format!("{at}{}", self.dice.of(&FILES));
        match find(&self.model.files, &path) {
            Some(p) if p.ends_with('/') => {
                self.model.alive.remove(&content);
            }
            there => {
                let path = there.unwrap_or(path);
                self.tell(format!("somebody writes {content} into {path}"));
                fs::write(self.room.at(&path), &content).unwrap();
                let old = self.model.files.insert(path, content);
                self.model.give_up(old)
            }
        }
        if self.dice.below(3) == 0 {
            let path = format!("{at}{}", self.dice.of(&FOLDERS));
            if find(&self.model.files, &path).is_none() {
                fs::create_dir(self.room.at(&path)).unwrap();
                self.model.files.insert(format!("{path}/"), String::new());
            }
        }
        Ok(())
    }

    fn bring(&mut self, moving: bool) -> Result<(), String> {
        let (from, to) = (self.some(), self.folder());
        let both = !moving && self.dice.below(4) == 0;
        let files = self.model.files.clone();
        let other_drive = from
            .first()
            .is_some_and(|f| self.drive(f) != self.drive(&to));
        let mut way = Way {
            files: &files,
            steps: vec![],
            names: BTreeSet::new(),
            moving,
            both,
            other_drive,
        };
        // A folder cannot go into itself. It remains a selected source,
        // so the other items cannot overwrite anything inside it either.
        let mut protected = false;
        for f in &from {
            if f.ends_with('/') && low(&to).starts_with(&low(f)) {
                protected = true;
            } else {
                way.bring(f, &Into::There(to.clone()), None)
            }
        }
        if moving && !other_drive {
            way.given_up()
        }
        let paths = from
            .iter()
            .map(|f| self.room.at(f.trim_end_matches('/')))
            .collect();
        let ask = if moving {
            Ask::Move(paths, self.room.at(&to))
        } else {
            Ask::Copy(paths, self.room.at(&to), both)
        };
        let draft = self.asked(&ask, &mut way)?;
        // Then what the user is to see.
        let mut now = files.clone();
        // Every copy is of what was there at first, whatever replaces it.
        let (mut gone, tangled) = (vec![], moving && way.tangled());
        // Folders are left last, when all that comes into them is there.
        let empty = |n: &usize| way.steps[*n].what == What::Empty;
        for n in (0..way.steps.len())
            .filter(|n| !empty(n))
            .chain((0..way.steps.len()).filter(empty))
        {
            if way.dropped(n) {
                continue;
            }
            let (step, to) = (&way.steps[n], way.target(n));
            if let (Some(Answer::Replace), Some(old)) = (step.answer, &step.clash) {
                if protected {
                    continue;
                }
                gone.extend(now.remove(old).filter(|_| !self.bin(old)))
            }
            match step.what {
                What::File | What::Whole if moving => carry(&mut now, &step.from, &to),
                What::Folder => drop(now.insert(to, String::new())),
                What::Empty => {
                    if below(&now, &step.from).is_empty() {
                        now.remove(&step.from);
                    }
                }
                _ => drop(now.insert(to, files[&step.from].clone())),
            }
        }
        self.done(&ask, draft, (!tangled).then_some(now), gone)
    }
    /// Plan it, compare the questions with those that the model expects, and
    /// answer them.
    fn asked(&mut self, ask: &Ask, way: &mut Way) -> Result<Draft, String> {
        let mut draft = self.world().engine.plan(self.model.next.into(), ask);
        if let Some(why) = &draft.refused {
            return Err(format!("{ask:?} was refused: {why:?}"));
        }
        let expected: BTreeSet<_> = way
            .steps
            .iter()
            .filter(|s| s.clash.is_some())
            .map(|s| self.room.at(s.from.trim_end_matches('/')))
            .collect();
        let asked: BTreeSet<_> = draft
            .questions
            .iter()
            .map(|q| q.from.components().collect())
            .collect();
        if expected
            .iter()
            .map(|p| p.components().collect())
            .collect::<BTreeSet<std::path::PathBuf>>()
            != asked
        {
            return Err(format!(
                "{ask:?} asked about {asked:#?}, and not about {expected:#?}"
            ));
        }
        for q in draft.questions.clone() {
            let from: std::path::PathBuf = q.from.components().collect();
            let mine = |s: &Step| {
                s.clash.is_some()
                    && self
                        .room
                        .at(s.from.trim_end_matches('/'))
                        .components()
                        .collect::<std::path::PathBuf>()
                        == from
            };
            let n = way.steps.iter().position(mine).unwrap();
            let step = &way.steps[n];
            let folder = step.from.ends_with('/') || step.clash.as_ref().unwrap().ends_with('/');
            if q.answers.contains(&Answer::Replace) == folder {
                return Err(format!("{q:?} has the wrong answers"));
            }
            let answer = *self.dice.of(&q.answers);
            if answer == Answer::Both {
                let name = way.free(&step.into, &step.name, step.from.ends_with('/'));
                way.names.insert((way.key(&step.into), low(&name)));
                way.steps[n].name = name
            }
            way.steps[n].answer = Some(answer);
            draft.answer(&*self.world().lab, &[(q.id, answer)]);
        }
        Ok(draft)
    }
    fn rename(&mut self) -> Result<(), String> {
        let at = self.folder();
        let all = inside(&self.model.files, &at);
        if all.is_empty() {
            return Ok(());
        }
        let olds: BTreeSet<_> = (0..1 + self.dice.below(3))
            .map(|_| self.dice.of(&all).clone())
            .collect();
        let mut news = BTreeSet::new();
        let mut pairs = vec![];
        for old in olds {
            // Often the name of another one there: swaps and circles.
            let new = match self.dice.below(2) {
                0 => split(self.dice.of(&all)).1.to_owned(),
                _ => self
                    .dice
                    .of(if old.ends_with('/') {
                        &FOLDERS[..]
                    } else {
                        &FILES[..]
                    })
                    .to_string(),
            };
            if news.insert(low(&new)) {
                pairs.push((old, new))
            }
        }
        let files = self.model.files.clone();
        let real: Vec<_> = pairs
            .iter()
            .filter(|(old, new)| split(old).1 != new)
            .collect();
        let given: BTreeSet<_> = real
            .iter()
            .map(|(old, _)| low(old.trim_end_matches('/')))
            .collect();
        let into = Into::There(at.clone());
        let mut way = Way {
            files: &files,
            steps: vec![],
            names: BTreeSet::new(),
            moving: true,
            both: false,
            other_drive: false,
        };
        for (old, new) in &real {
            let clash = find(&files, &format!("{at}{new}"))
                .filter(|c| !given.contains(&low(c.trim_end_matches('/'))));
            way.push(Step {
                what: What::Whole,
                from: old.clone(),
                into: into.clone(),
                name: new.clone(),
                need: None,
                clash,
                answer: None,
            });
        }
        let ask = Ask::Rename(
            pairs
                .iter()
                .map(|(old, new)| (self.room.at(old.trim_end_matches('/')), name(new)))
                .collect(),
        );
        let draft = self.asked(&ask, &mut way)?;
        // One that stays has a name that another one was to get.
        let stays: Vec<_> = (0..way.steps.len())
            .filter(|n| way.dropped(*n))
            .map(|n| low(way.steps[n].from.trim_end_matches('/')))
            .collect();
        let late = (0..way.steps.len())
            .any(|n| !way.dropped(n) && stays.contains(&low(way.target(n).trim_end_matches('/'))));
        let mut now = files.clone();
        let mut gone = vec![];
        let steps: Vec<_> = (0..way.steps.len()).filter(|n| !way.dropped(*n)).collect();
        for n in &steps {
            if let (Some(Answer::Replace), Some(old)) = (way.steps[*n].answer, &way.steps[*n].clash)
            {
                gone.extend(now.remove(old).filter(|_| !self.bin(old)))
            }
            carry(
                &mut now,
                &way.steps[*n].from,
                &format!(
                    "{n}?{}",
                    if way.steps[*n].from.ends_with('/') {
                        "/"
                    } else {
                        ""
                    }
                ),
            );
        }
        for n in &steps {
            let slash = if way.steps[*n].from.ends_with('/') {
                "/"
            } else {
                ""
            };
            carry(&mut now, &format!("{n}?{slash}"), &way.target(*n))
        }
        self.done(&ask, draft, (!late).then_some(now), gone)
    }
    fn new_folder(&mut self) -> Result<(), String> {
        let (at, new) = (self.folder(), self.dice.of(&FOLDERS).to_string());
        let mut now = self.model.files.clone();
        let mut free = new.clone();
        for n in 2.. {
            if find(&now, &format!("{at}{free}")).is_none() {
                break;
            }
            free = again(&new, n, true)
        }
        now.insert(format!("{at}{free}/"), String::new());
        let ask = Ask::NewFolder(self.room.at(&at), name(&new));
        let draft = self.world().engine.plan(0, &ask);
        self.done(&ask, draft, Some(now), vec![])
    }
    /// To the bin, or for good.
    fn away(&mut self) -> Result<(), String> {
        let mut what = self.some();
        what.extend(self.some());
        let forever = self.dice.below(3) == 0;
        let paths = what
            .iter()
            .map(|f| self.room.at(f.trim_end_matches('/')))
            .collect();
        let ask = if forever {
            Ask::Delete(paths)
        } else {
            Ask::Recycle(paths)
        };
        // Those inside of another one go with it, and each goes once.
        let tops: BTreeSet<_> = what
            .iter()
            .filter(|w| {
                !what
                    .iter()
                    .any(|o| o.ends_with('/') && w.len() > o.len() && w.starts_with(o))
            })
            .cloned()
            .collect();
        let mut draft = self.world().engine.plan(0, &ask);
        let mut now = self.model.files.clone();
        let mut gone = vec![];
        for top in tops {
            let at = self.room.at(top.trim_end_matches('/'));
            let q = draft
                .questions
                .iter()
                .find(|q| q.from.components().eq(at.components()))
                .cloned();
            if q.is_some() != (forever || !self.bin(&top)) {
                return Err(format!("{ask:?} asked {q:?} about {top}"));
            }
            let answer = q.as_ref().map(|q| *self.dice.of(&q.answers));
            if let (Some(q), Some(answer)) = (&q, answer) {
                draft.answer(&*self.world().lab, &[(q.id, answer)])
            }
            if answer == Some(Answer::Skip) {
                continue;
            }
            for k in below(&now, &top).into_iter().chain([top.clone()]) {
                let content = now.remove(&k).unwrap();
                gone.extend((q.is_some() && !content.is_empty()).then_some(content))
            }
        }
        if !draft.questions.is_empty() {
            return Err(format!("{ask:?} asked as well: {:?}", draft.questions));
        }
        self.done(&ask, draft, Some(now), gone)
    }

    /// Some of what is in the bins, to wherever it was, whoever put it there.
    fn back(&mut self) -> Result<(), String> {
        self.binned();
        let all: Vec<_> = self.bin.keys().cloned().collect();
        if all.is_empty() {
            return Ok(());
        }
        let most = 1 + self.dice.below(4);
        let what: BTreeSet<_> = (0..most).map(|_| self.dice.of(&all).clone()).collect();
        let ask = Ask::Restore(what.into_iter().collect());
        let mut draft = self.world().engine.plan(0, &ask);
        // Where a file has the name of a folder by now that it was in, it has
        // to stay.
        let stays = |(at, ended): &(PathBuf, Ended)| {
            let at = at.strip_prefix(self.room.path()).unwrap_or(at);
            let at = at.to_string_lossy().replace('\\', "/");
            let mut above = at.match_indices('/').map(|(n, _)| &at[..n]);
            let file = |p: &str| find(&self.model.files, p).is_some_and(|p| !p.ends_with('/'));
            ended.end == End::Failed(Trouble::Folder) && above.any(file)
        };
        if !draft.ended.iter().all(stays) || draft.refused.is_some() {
            return Err(format!("{ask:?}: {:?}, {:?}", draft.ended, draft.refused));
        }
        let mut gone = vec![];
        for q in draft.questions.clone() {
            let answer = *self.dice.of(&q.answers);
            if let (Answer::Replace, Clash::Taken(_, _, _, false)) = (answer, &q.clash) {
                gone.push(fs::read_to_string(q.to.unwrap()).unwrap())
            }
            draft.answer(&*self.world().lab, &[(q.id, answer)])
        }
        self.done(&ask, draft, None, gone)
    }
    /// One bin or all of them. What the user sees stays as it is.
    fn empty(&mut self) -> Result<(), String> {
        self.binned();
        let drive = (self.dice.below(2) == 0).then(|| self.room.at(self.dice.of(&TOPS)));
        let bins = self.world().lab.bins(drive.as_deref());
        let ask = Ask::EmptyBin(drive);
        let mut draft = self.world().engine.plan(0, &ask);
        let there = |b: &(&PathBuf, &Vec<String>)| bins.iter().any(|at| b.0.starts_with(at));
        let all: Vec<_> = self.bin.iter().filter(there).collect();
        let (count, size) = (
            all.len(),
            all.iter().flat_map(|b| b.1).map(String::len).sum(),
        );
        let mut gone: Vec<_> = all.into_iter().flat_map(|b| b.1).cloned().collect();
        let asked: Vec<_> = draft.questions.iter().map(|q| &q.clash).collect();
        let sum = |n: usize| Clash::EmptyBin(count as u32, n as u64);
        if asked != Vec::from_iter((count > 0).then(|| sum(size)).as_ref()) {
            return Err(format!("{ask:?} of {count} with {size} asked {asked:?}"));
        }
        for q in draft.questions.clone() {
            let answer = *self.dice.of(&q.answers);
            if answer == Answer::Skip {
                gone.clear()
            }
            draft.answer(&*self.world().lab, &[(q.id, answer)])
        }
        self.done(&ask, draft, Some(self.model.files.clone()), gone)
    }

    /// Carry it out, and compare. Now and then the process ends in the middle
    /// of it, or the user ends the job.
    fn done(
        &mut self,
        ask: &Ask,
        draft: Draft,
        want: Option<Files>,
        gone: Vec<String>,
    ) -> Result<(), String> {
        let before = self.model.files.clone();
        self.model.fresh = false;
        let how = self.dice.below(40);
        let word = ["stopped", "cancelled", ""][how.min(2) as usize];
        self.tell(format!("{ask:?} {word}, left out {:?}", draft.ended));
        let had = if how < 2 || want.is_none() {
            self.count()
        } else {
            0
        };
        match how {
            0 => return self.stopped(ask, had, gone),
            1 => return self.cancelled(ask, draft, had, gone),
            _ => {}
        }
        let nothing = draft.plan.items.is_empty();
        let late: fn(&Question) -> Answer = *self.dice.of(&[replace, both]);
        let report = match self.world().begin(draft, late) {
            Ok(r) => r,
            Err(Trouble::Missing) if nothing => return Ok(()),
            Err(why) => return Err(format!("{ask:?}: {why:?}")),
        };
        let now = read(&self.room);
        let Some(want) = want else {
            let about = format!(
                "\n  came to {:?}, {report:?}",
                differs(&before, &now, &before)
            );
            self.told.last_mut().expect("it was told").push_str(&about);
            self.model.files = now;
            self.model.jobs.push(Turned {
                id: report.id,
                before,
                after: self.model.files.clone(),
                undone: false,
                whole: report.all_done(),
                binned: matches!(ask, Ask::Recycle(_)),
            });
            let old = old_files_are_there(&self.world().engine, &report);
            return old
                .and_then(|()| self.none_went(had, gone))
                .map_err(|e| format!("{ask:?}: {e}; {report:?}"));
        };
        if now != want || !report.all_done() || !report.asked.is_empty() {
            return Err(format!(
                "{ask:?} {}; {report:?}",
                differs(&before, &now, &want)
            ));
        }
        self.model.files = now;
        self.model.give_up(gone);
        self.tally.known.fetch_add(1, Relaxed);
        if !report.ends.is_empty() {
            self.model.jobs.push(Turned {
                id: report.id,
                before,
                after: want,
                undone: false,
                whole: true,
                binned: matches!(ask, Ask::Recycle(_)),
            });
            self.model.fresh = true;
        }
        Ok(())
    }
    /// The same request again, in a process that ends somewhere on its way.
    fn stopped(&mut self, ask: &Ask, had: usize, gone: Vec<String>) -> Result<(), String> {
        let n = 5 + self.dice.below(90);
        let stop = *self
            .dice
            .of(&[Stop::Before(n), Stop::Middle(n), Stop::After(n)]);
        self.open(Some(stop));
        let mut agreed = gone;
        if let Some(w) = self.world.take() {
            let _ = w.job(ask, replace);
            self.tally
                .stopped
                .fetch_add(u64::from(w.lab.stopped()), Relaxed);
            agreed.append(&mut w.agreed.lock().unwrap());
        }
        self.open(None);
        self.world()
            .repair(both)
            .map_err(|t| format!("repair of {ask:?}, {stop:?}: {t:?}"))?;
        self.bin.clear();
        self.model.files = read(&self.room);
        self.none_went(had, agreed)
            .map_err(|e| format!("{ask:?}, {stop:?}: {e}"))
    }
    fn cancelled(
        &mut self,
        ask: &Ask,
        draft: Draft,
        had: usize,
        gone: Vec<String>,
    ) -> Result<(), String> {
        let n = self.dice.below(60);
        let w = self.world();
        let Ok((id, _)) = w.engine.begin(draft) else {
            return Ok(());
        };
        let mut r = Report {
            id,
            not: vec![],
            ends: vec![],
            asked: vec![],
        };
        if let Outcome::Waiting(_) =
            w.engine
                .run(id, &Until(w.lab.clone(), w.lab.count() + n), false)
        {
            w.finish(&mut r, both, false)
                .map_err(|t| format!("{ask:?}, cancelled: {t:?}"))?
        }
        self.tally.cancelled.fetch_add(1, Relaxed);
        self.bin.clear();
        self.model.files = read(&self.room);
        self.none_went(had, gone)
            .map_err(|e| format!("{ask:?}, cancelled after {n}: {e}"))
    }
    /// Take a job back or do it again: mostly the last one, sometimes any.
    fn turn(&mut self) -> Result<(), String> {
        if self.model.jobs.is_empty() {
            return Ok(());
        }
        let count = self.model.jobs.len();
        let n = if self.dice.below(4) == 0 {
            self.dice.below(count as u64) as usize
        } else {
            count - 1
        };
        let last = self.model.fresh && n == count - 1;
        let (id, undone) = (self.model.jobs[n].id, self.model.jobs[n].undone);
        let (from, to) = {
            let j = &self.model.jobs[n];
            let (from, to) = if undone {
                (&j.before, &j.after)
            } else {
                (&j.after, &j.before)
            };
            (from.clone(), to.clone())
        };
        let known = self.model.files == from && self.model.jobs[n].whole;
        let can = self
            .world()
            .engine
            .past()
            .iter()
            .find(|p| p.id == id)
            .is_some_and(|p| p.can && p.undone == undone);
        let kind = if undone { Kind::Redo } else { Kind::Undo };
        self.tally.turned.fetch_add(1, Relaxed);
        self.tell(format!(
            "{kind:?} of what came to {:?}",
            shown(&self.model.jobs[n].after)
        ));
        let r = self.world().turn(id, kind);
        let now = read(&self.room);
        match r {
            Err(why) if last && can => Err(format!(
                "{kind:?} was refused: {why:?}; {}",
                differs(&from, &now, &to)
            )),
            Err(why) => {
                self.tally.refused.fetch_add(1, Relaxed);
                (now == self.model.files).then_some(()).ok_or_else(|| {
                    format!("{kind:?} was refused, {why:?}, and something was changed")
                })
            }
            Ok(report) => {
                if last && !report.all_done() {
                    return Err(format!("{kind:?}: {report:#?}"));
                }
                // Whatever happened in between: what is as it was then
                // becomes what it was before.
                if known && report.all_done() && now != to {
                    return Err(format!(
                        "{kind:?} {}; {}",
                        differs(&from, &now, &to),
                        self.steps(&report)
                    ));
                }
                let was = std::mem::replace(&mut self.model.files, now);
                self.model.jobs[n].turn(was, &self.model.files, report.all_done());
                self.model.fresh = last;
                self.holds([])
                    .map_err(|e| format!("{kind:?}: {e}; {report:#?}"))
            }
        }
    }
    /// The contents of what is in the bins now. Nobody writes to it there, so
    /// each is read once, and again when a job was broken off: of a folder in a
    /// bin that was being emptied, some is gone by then.
    fn binned(&mut self) -> Vec<String> {
        let mut known = BTreeMap::new();
        for bin in ["", "b"].map(|d| {
            self.room
                .at(d)
                .join("$Recycle.Bin")
                .join("S-1-5-21-0-0-0-1")
        }) {
            for e in fs::read_dir(bin).into_iter().flatten().flatten() {
                let path = e.path();
                if !e.file_name().to_string_lossy().starts_with("$R") {
                    continue;
                }
                let has = self.bin.remove(&path).unwrap_or_else(|| {
                    let folder = e.file_type().unwrap().is_dir();
                    if folder {
                        let all = tree(&path).into_values();
                        all.filter(|c| !c.is_empty()).collect()
                    } else {
                        vec![fs::read_to_string(&path).unwrap()]
                    }
                });
                known.insert(path, has);
            }
        }
        self.bin = known;
        self.bin.values().flatten().cloned().collect()
    }
    /// What a job did, one line for each of its items.
    fn steps(&self, report: &Report) -> String {
        let job = self.world().engine.job(report.id).expect("it is on record");
        let at = |at: &Option<At>| {
            let at = at.as_ref()?;
            let path = job.plan.folders[at.folder as usize]
                .shown
                .join(at.name.os());
            Some(path.strip_prefix(self.room.path()).ok()?.to_owned())
        };
        let line = |(i, e): (&Item, &Ended)| {
            format!("{:?} {:?} to {:?}: {e:?}", i.act, at(&i.from), at(&i.to))
        };
        let all: Vec<_> = job.plan.items.iter().zip(&report.ends).map(line).collect();
        format!("the steps:\n{}", all.join("\n"))
    }
    /// How many files there are, those in the bins included.
    fn count(&mut self) -> usize {
        let binned = self.binned().len();
        binned + self.model.files.values().filter(|c| !c.is_empty()).count()
    }
    /// The same after something that takes no copy away. Two files can hold
    /// the same, and then one of them could go unseen.
    fn none_went(&mut self, had: usize, gone: Vec<String>) -> Result<(), String> {
        let late = self.world().agreed.lock().unwrap().len();
        let (now, may) = (self.count(), gone.len() + late);
        if now + may < had {
            return Err(format!(
                "there were {had} files, and there are {now}, and {may} were given up"
            ));
        }
        self.holds(gone)
    }
    /// What holds whatever has happened: every content that nobody gave up is
    /// somewhere, all there is was made by somebody, and nothing of ours is
    /// left.
    fn holds(&mut self, gone: impl IntoIterator<Item = String>) -> Result<(), String> {
        let now = read(&self.room);
        if let Some(left) = now.keys().find(|k| k.contains(".sable-")) {
            return Err(format!("{left} is left behind"));
        }
        let mut found = contents(&now);
        found.extend(self.binned());
        let late = std::mem::take(&mut *self.world().agreed.lock().unwrap());
        for c in gone.into_iter().chain(late) {
            if !found.contains(&c) {
                self.model.alive.remove(&c);
            }
        }
        if let Some(lost) = self.model.alive.difference(&found).next() {
            return Err(format!("{lost} is lost"));
        }
        if let Some(odd) = found.difference(&self.model.ever).next() {
            return Err(format!("nobody wrote {odd:?}"));
        }
        let open = self.world().engine.open_jobs();
        open.is_empty()
            .then_some(())
            .ok_or_else(|| format!("{open:?} are open"))
    }
    /// So many things happen, and the worker is another one now and then.
    fn live(&mut self, steps: u64) -> Result<(), String> {
        for n in 0..steps {
            self.step().map_err(|e| format!("step {n}: {e}"))?;
            if n % 100 == 99 {
                self.holds([]).map_err(|e| format!("after step {n}: {e}"))?;
                self.open(None)
            }
        }
        Ok(())
    }
}

/// Rooms with these seeds, on so many threads, until the time is over.
fn wander(threads: usize, first: u64, until: Instant, most: u64) -> String {
    let (tally, next) = (Tally::default(), AtomicU64::new(0));
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let n = next.fetch_add(1, Relaxed);
                if n >= most || Instant::now() > until {
                    return;
                }
                let seed = first.wrapping_add(n.wrapping_mul(0x9e37_79b9_7f4a_7c15));
                let mut life = Life::new(seed, &tally);
                if let Err(why) = life.live(400) {
                    next.store(most, Relaxed);
                    let last = life.told.len().saturating_sub(7);
                    panic!(
                        "seed {seed:#x} in place {}, {why}\nbefore that:\n{}",
                        life.place,
                        life.told[last..].join("\n")
                    )
                }
            });
        }
    });
    format!("{} rooms, {}", next.load(Relaxed).min(most), tally.text())
}
#[test]
fn t13_random_operations_for_a_moment() {
    println!(
        "{}",
        wander(2, 13, Instant::now() + Duration::from_secs(60), 8)
    );
}
/// Ten minutes, or as many seconds as `SABLE_FILES_SECONDS` says. With
/// `SABLE_FILES_SEED`, only the room of that seed.
#[test]
#[ignore = "takes ten minutes"]
fn t13_random_operations() {
    let get = |what: &str| std::env::var(what).ok();
    if let Some(seed) = get("SABLE_FILES_SEED") {
        let seed = u64::from_str_radix(seed.trim_start_matches("0x"), 16).unwrap();
        println!(
            "{}",
            wander(1, seed, Instant::now() + Duration::from_secs(600), 1)
        );
        return;
    }
    let seconds = get("SABLE_FILES_SECONDS").map_or(600, |s| s.parse().unwrap());
    println!(
        "{}",
        wander(
            4,
            Dice::fresh().0,
            Instant::now() + Duration::from_secs(seconds),
            1 << 40
        )
    );
}
