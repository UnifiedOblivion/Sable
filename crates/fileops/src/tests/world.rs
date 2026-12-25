//! What the tests of the engine share: a room with files, an engine over it,
//! one job of each kind, and the question whether anything was lost.
use super::changes::Until;
pub use crate::disk::Dice;
use crate::{engine::*, job::*, lab::*, names::*, plan::*, run::*, sys::*};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Arc, Mutex,
    },
};

pub fn name(s: &str) -> Name {
    Name::known(&s.encode_utf16().collect::<Vec<_>>()).unwrap()
}
/// Make files below a room. A name that ends in `/` is a folder, one with a
/// `:` is a stream, and `!` before the content makes the file read-only.
pub fn files(room: &Room, all: &[(&str, &str)]) {
    for (path, content) in all {
        let at = room.at(path);
        if path.ends_with('/') {
            fs::create_dir_all(at).unwrap();
            continue;
        }
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        let only = content.starts_with('!');
        // Windows' note about something in a bin: where in the room it was.
        let note = path.rsplit('/').next().unwrap().starts_with("$I");
        let data = if note {
            crate::bin::note(&room.at(&content.replace('/', r"\")))
        } else {
            content.as_bytes().to_vec()
        };
        fs::write(verbatim(&at).unwrap(), data).unwrap();
        if only {
            let mut p = fs::metadata(&at).unwrap().permissions();
            p.set_readonly(true);
            fs::set_permissions(&at, p).unwrap();
        }
    }
}
/// Everything the tests put next to a file as a stream has this name.
const SIDE: &str = ":side";
/// Every file below a folder of the room, by its path from there. Folders are
/// in it as well, with a `/` at the end, and streams with their name.
pub fn tree(at: &Path) -> BTreeMap<String, String> {
    fn walk(base: &Path, at: &Path, out: &mut BTreeMap<String, String>) {
        let Ok(list) = fs::read_dir(at) else { return };
        for e in list.flatten() {
            let path = e.path();
            let key = path
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            // The journal, and a lock that nobody else may even read.
            if key == "home" {
                continue;
            }
            let meta = fs::symlink_metadata(&path).unwrap();
            if meta.file_type().is_symlink() {
                out.insert(
                    key,
                    format!("-> {}", fs::read_link(&path).unwrap().display()),
                );
                continue;
            }
            let mut side = path.clone().into_os_string();
            side.push(SIDE);
            if let Ok(text) = fs::read(side) {
                out.insert(
                    format!("{key}{SIDE}"),
                    String::from_utf8_lossy(&text).into_owned(),
                );
            }
            if meta.is_dir() {
                out.insert(format!("{key}/"), String::new());
                walk(base, &path, out)
            } else {
                let text = match fs::read(&path) {
                    Ok(text) => String::from_utf8_lossy(&text).into_owned(),
                    // Nobody wrote that, so no test takes it for a content.
                    Err(e) if e.raw_os_error() == Some(32) => "held by somebody".into(),
                    Err(e) => panic!("{}: {e}", path.display()),
                };
                out.insert(key, text);
            }
        }
    }
    let mut out = BTreeMap::new();
    let base = verbatim(at).unwrap();
    walk(&base, &base, &mut out);
    out
}
/// The user's part of a room: not the pretended bins.
pub fn seen(room: &Room) -> BTreeMap<String, String> {
    tree(room.path())
        .into_iter()
        .filter(|(k, _)| !k.contains("$Recycle.Bin"))
        .collect()
}
pub fn shown(tree: &BTreeMap<String, String>) -> Vec<String> {
    tree.iter()
        .map(|(k, v)| {
            if v.is_empty() {
                k.clone()
            } else {
                format!("{k}={v}")
            }
        })
        .collect()
}

/// An engine of its own over a room, as a new process would have it.
pub struct World {
    pub lab: Arc<Lab>,
    pub engine: Engine,
    /// Contents that a yes has given up, as they were when it was said.
    pub agreed: Mutex<Vec<String>>,
    /// The user heard before the job began that some of it cannot be done.
    pub not_all: AtomicBool,
    /// The user says stop when so many calls have been made.
    pub cancel: Option<u64>,
}
/// What this answer allows to go.
fn agrees(q: &Question, answer: Answer) -> Vec<String> {
    let at = match (answer, &q.clash) {
        (Answer::Replace, Clash::Taken(_, _, _, false)) => q.to.as_ref().unwrap(),
        // It is about the old file, where there is one.
        (Answer::Yes, Clash::NoBin | Clash::Forever) => q.to.as_ref().unwrap_or(&q.from),
        _ => return vec![],
    };
    let all = tree(at).into_values().chain(fs::read_to_string(at));
    all.filter(|c| !c.is_empty()).collect()
}
impl World {
    pub fn new(room: &Room, rules: Rules) -> Res<Self> {
        Self::over(Lab::new(room.path(), rules))
    }
    /// The same for a lab that is still wanted when there is no world: the
    /// journal could not be opened.
    pub fn over(lab: Arc<Lab>) -> Res<Self> {
        let home = lab.room.join("home");
        let _ = fs::create_dir(&home);
        let engine = Engine::open(lab.clone(), &home)?;
        Ok(Self {
            lab,
            engine,
            agreed: Mutex::default(),
            not_all: AtomicBool::new(false),
            cancel: None,
        })
    }
    fn say(&self, all: &[Question], answer: fn(&Question) -> Answer) -> Vec<(u32, Answer)> {
        let one = |q: &Question| {
            let a = answer(q);
            let mut agreed = self.agreed.lock().unwrap();
            agreed.extend(agrees(q, a));
            if let (Answer::Yes, Clash::EmptyBin(..)) = (a, &q.clash) {
                let drive = Some(&*q.from).filter(|d| !d.as_os_str().is_empty());
                let bins = self.lab.bins(drive).into_iter();
                agreed.extend(bins.flat_map(|bin| contents(&tree(&bin))))
            }
            (q.id, a)
        };
        all.iter().map(one).collect()
    }
    /// Plan, answer, begin, and carry out, with answers for what comes late.
    pub fn job(&self, ask: &Ask, answer: fn(&Question) -> Answer) -> Result<Report, Trouble> {
        let mut draft = self.engine.plan(self.lab.random(), ask);
        for _ in 0..3 {
            let answers = self.say(&draft.questions, answer);
            draft.answer(&*self.lab, &answers);
        }
        self.begin(draft, answer)
    }
    pub fn begin(&self, draft: Draft, answer: fn(&Question) -> Answer) -> Result<Report, Trouble> {
        let (id, plan) = self.engine.begin(draft)?;
        self.not_all.fetch_or(!plan.not.is_empty(), SeqCst);
        let mut report = Report {
            id,
            not: plan.not,
            ends: vec![],
            asked: vec![],
        };
        self.finish(&mut report, answer, false)?;
        Ok(report)
    }
    pub fn finish(
        &self,
        report: &mut Report,
        answer: fn(&Question) -> Answer,
        resumed: bool,
    ) -> Result<(), Trouble> {
        let watch = Until(self.lab.clone(), self.cancel.unwrap_or(u64::MAX));
        for round in 0.. {
            match self.engine.run(report.id, &watch, resumed && round == 0) {
                Outcome::Settled(ends) => {
                    report.ends = ends;
                    return Ok(());
                }
                Outcome::Halted(why) => return Err(why),
                Outcome::Waiting(questions) => {
                    // What stands in the way does not go away by asking.
                    if round == 5 {
                        return Err(Trouble::Unclear);
                    }
                    let answers = self.say(&questions, answer);
                    report.asked.extend(questions);
                    self.engine.answer(report.id, &answers)?;
                }
            }
        }
        unreachable!()
    }
    /// What a new worker does before anything else.
    pub fn repair(&self, answer: fn(&Question) -> Answer) -> Result<Vec<Report>, Trouble> {
        let mut out = vec![];
        for id in self.engine.open_jobs() {
            let mut report = Report {
                id,
                not: vec![],
                ends: vec![],
                asked: vec![],
            };
            self.finish(&mut report, answer, true)?;
            out.push(report)
        }
        Ok(out)
    }
    pub fn turn(&self, id: JobId, kind: Kind) -> Result<Report, Vec<(PathBuf, Trouble)>> {
        let number = self.lab.random();
        let mut draft = if kind == Kind::Undo {
            self.engine.undo(number, id)
        } else {
            self.engine.redo(number, id)
        }?;
        let first = |q: &Question| q.answers[0];
        let answers = self.say(&draft.questions, first);
        draft.answer(&*self.lab, &answers);
        self.begin(draft, first)
            .map_err(|why| vec![(PathBuf::new(), why)])
    }
}
/// What became of a job.
#[derive(Debug)]
pub struct Report {
    pub id: JobId,
    /// Not in the plan at all.
    pub not: Vec<(PathBuf, Ended)>,
    pub ends: Vec<Ended>,
    /// What was asked late.
    pub asked: Vec<Question>,
}
impl Report {
    pub fn all_done(&self) -> bool {
        self.ends.iter().all(|e| e.end == End::Done)
    }
}

/// One small job, and all that can be asked about it.
pub struct Case {
    pub name: &'static str,
    pub files: &'static [(&'static str, &'static str)],
    pub rules: fn(&Room) -> Rules,
    pub ask: fn(&Room) -> Ask,
    pub answer: fn(&Question) -> Answer,
    /// Contents that the user has said yes to losing.
    pub gone: &'static [&'static str],
    /// What the user sees afterwards.
    pub after: &'static [&'static str],
    /// It can be taken back and done again.
    pub undo: bool,
}
pub fn plain_rules(_: &Room) -> Rules {
    Rules::default()
}
/// `b` is another drive.
pub fn two_drives(room: &Room) -> Rules {
    Rules {
        volumes: vec![(room.at("b"), drive(2, Fs::Ntfs))],
        ..Rules::default()
    }
}
pub fn a_stick(room: &Room) -> Rules {
    Rules {
        volumes: vec![(room.at("b"), drive(2, Fs::ExFat))],
        ..Rules::default()
    }
}
fn from_a_stick(room: &Room) -> Rules {
    Rules {
        volumes: vec![(room.at("a"), drive(2, Fs::ExFat))],
        ..Rules::default()
    }
}
fn server(n: u8) -> Volume {
    Volume {
        local: false,
        ..drive(n, Fs::Other)
    }
}
/// Another PC, where Windows' engine writes.
fn to_a_server(room: &Room) -> Rules {
    Rules {
        volumes: vec![(room.at("b"), server(3))],
        windows: true,
        ..Rules::default()
    }
}
pub fn from_a_server(room: &Room) -> Rules {
    Rules {
        volumes: vec![(room.at("a"), server(3))],
        windows: true,
        ..Rules::default()
    }
}
fn protected(room: &Room) -> Rules {
    Rules {
        protected: vec![room.at("b")],
        windows: true,
        ..Rules::default()
    }
}
fn protected_elsewhere(room: &Room) -> Rules {
    Rules {
        protected: vec![room.at("b")],
        windows: true,
        ..two_drives(room)
    }
}
pub fn no_bin(_: &Room) -> Rules {
    Rules {
        bin: BinIs::Off,
        ..Rules::default()
    }
}
/// What gives way does not fit into it, and is only set aside.
fn full_bin(_: &Room) -> Rules {
    Rules {
        bin: BinIs::Pretend(0),
        ..Rules::default()
    }
}
pub fn two_drives_no_bin(room: &Room) -> Rules {
    Rules {
        bin: BinIs::Off,
        ..two_drives(room)
    }
}
/// Replace what can be replaced, keep both otherwise, and yes to the rest.
pub fn replace(q: &Question) -> Answer {
    *[Answer::Replace, Answer::Yes, Answer::Both, Answer::Again]
        .iter()
        .find(|a| q.answers.contains(a))
        .unwrap()
}
pub fn both(q: &Question) -> Answer {
    *[Answer::Both, Answer::Yes, Answer::Again]
        .iter()
        .find(|a| q.answers.contains(a))
        .unwrap()
}
const TWO: &[(&str, &str)] = &[
    ("a/one.txt", "one"),
    ("a/one.txt:side", "side of one"),
    ("a/dir/two.txt", "!two"),
    ("a/dir/in/three.txt", "three"),
    ("a/dir/empty/", ""),
    ("b/one.txt", "old one"),
    ("b/dir/two.txt", "old two"),
    ("b/dir/kept.txt", "kept"),
];
macro_rules! bin {
    ($name:literal) => {
        concat!("$Recycle.Bin/S-1-5-21-0-0-0-1/$", $name)
    };
}
/// A file, one whose name is taken by now, a folder, a file that went out of
/// that folder before, and one whose folder is gone.
const IN_THE_BIN: &[(&str, &str)] = &[
    ("a/two.txt", "there"),
    (bin!("R1"), "one"),
    (bin!("I1"), "a/one"),
    (bin!("R2.txt"), "older"),
    (bin!("I2.txt"), "a/two.txt"),
    (bin!("R3/in/in.txt"), "!in"),
    (bin!("I3"), "a/dir"),
    (bin!("R4.txt"), "deep"),
    (bin!("I4.txt"), "a/dir/new/deep.txt"),
    (bin!("R5.txt"), "side"),
    (bin!("I5.txt"), "gone/side.txt"),
];
const OUT_OF_THE_BIN: &[&str] = &[
    "a/",
    "a/dir/",
    "a/dir/in/",
    "a/dir/in/in.txt=!in",
    "a/dir/new/",
    "a/dir/new/deep.txt=deep",
    "a/one=one",
    "a/two.txt=older",
    "gone/",
    "gone/side.txt=side",
];
fn in_the_bin(room: &Room, ids: &[&str]) -> Vec<PathBuf> {
    let at = |id: &&str| room.at(&format!("{}{id}", bin!("R")).replace('/', r"\"));
    ids.iter().map(at).collect()
}
fn one_and_dir(room: &Room) -> Vec<PathBuf> {
    vec![room.at("a/one.txt"), room.at("a/dir")]
}
fn rename(room: &Room, all: &[(&str, &str)]) -> Ask {
    Ask::Rename(all.iter().map(|(a, b)| (room.at(a), name(b))).collect())
}
pub const CASES: &[Case] = &[
    Case {
        name: "a folder with a stream",
        files: &[
            ("a/dir/one.txt", "one"),
            ("a/dir:side", "side of dir"),
            ("b/", ""),
        ],
        rules: two_drives,
        ask: |r| Ask::Move(vec![r.at("a/dir")], r.at("b")),
        answer: replace,
        gone: &[],
        after: &[
            "a/",
            "b/",
            "b/dir/",
            "b/dir/one.txt=one",
            "b/dir:side=side of dir",
        ],
        undo: true,
    },
    Case {
        name: "copy",
        files: TWO,
        rules: plain_rules,
        ask: |r| Ask::Copy(one_and_dir(r), r.at("b"), false),
        answer: replace,
        gone: &[],
        after: &[
            "a/",
            "a/dir/",
            "a/dir/empty/",
            "a/dir/in/",
            "a/dir/in/three.txt=three",
            "a/dir/two.txt=!two",
            "a/one.txt=one",
            "a/one.txt:side=side of one",
            "b/",
            "b/dir/",
            "b/dir/empty/",
            "b/dir/in/",
            "b/dir/in/three.txt=three",
            "b/dir/kept.txt=kept",
            "b/dir/two.txt=!two",
            "b/one.txt=one",
            "b/one.txt:side=side of one",
        ],
        undo: true,
    },
    Case {
        name: "copy without a bin",
        files: TWO,
        rules: no_bin,
        ask: |r| Ask::Copy(one_and_dir(r), r.at("b"), false),
        answer: replace,
        gone: &["old one", "old two"],
        after: &[
            "a/",
            "a/dir/",
            "a/dir/empty/",
            "a/dir/in/",
            "a/dir/in/three.txt=three",
            "a/dir/two.txt=!two",
            "a/one.txt=one",
            "a/one.txt:side=side of one",
            "b/",
            "b/dir/",
            "b/dir/empty/",
            "b/dir/in/",
            "b/dir/in/three.txt=three",
            "b/dir/kept.txt=kept",
            "b/dir/two.txt=!two",
            "b/one.txt=one",
            "b/one.txt:side=side of one",
        ],
        undo: false,
    },
    Case {
        name: "copy both",
        files: TWO,
        rules: plain_rules,
        ask: |r| Ask::Copy(one_and_dir(r), r.at("b"), false),
        answer: both,
        gone: &[],
        after: &[
            "a/",
            "a/dir/",
            "a/dir/empty/",
            "a/dir/in/",
            "a/dir/in/three.txt=three",
            "a/dir/two.txt=!two",
            "a/one.txt=one",
            "a/one.txt:side=side of one",
            "b/",
            "b/dir/",
            "b/dir/empty/",
            "b/dir/in/",
            "b/dir/in/three.txt=three",
            "b/dir/kept.txt=kept",
            "b/dir/two (2).txt=!two",
            "b/dir/two.txt=old two",
            "b/one (2).txt=one",
            "b/one (2).txt:side=side of one",
            "b/one.txt=old one",
        ],
        undo: true,
    },
    Case {
        name: "to another drive",
        files: TWO,
        rules: two_drives,
        ask: |r| Ask::Move(one_and_dir(r), r.at("b")),
        answer: replace,
        gone: &[],
        after: &[
            "a/",
            "b/",
            "b/dir/",
            "b/dir/empty/",
            "b/dir/in/",
            "b/dir/in/three.txt=three",
            "b/dir/kept.txt=kept",
            "b/dir/two.txt=!two",
            "b/one.txt=one",
            "b/one.txt:side=side of one",
        ],
        undo: true,
    },
    Case {
        name: "to another drive without a bin",
        files: TWO,
        rules: two_drives_no_bin,
        ask: |r| Ask::Move(one_and_dir(r), r.at("b")),
        answer: replace,
        gone: &["old one", "old two"],
        after: &[
            "a/",
            "b/",
            "b/dir/",
            "b/dir/empty/",
            "b/dir/in/",
            "b/dir/in/three.txt=three",
            "b/dir/kept.txt=kept",
            "b/dir/two.txt=!two",
            "b/one.txt=one",
            "b/one.txt:side=side of one",
        ],
        undo: false,
    },
    Case {
        name: "to a stick",
        files: TWO,
        rules: a_stick,
        ask: |r| Ask::Move(one_and_dir(r), r.at("b")),
        answer: replace,
        // The stream was asked about, and there is no bin on a stick.
        gone: &["side of one", "old one", "old two"],
        after: &[
            "a/",
            "b/",
            "b/dir/",
            "b/dir/empty/",
            "b/dir/in/",
            "b/dir/in/three.txt=three",
            "b/dir/kept.txt=kept",
            "b/dir/two.txt=!two",
            "b/one.txt=one",
        ],
        undo: false,
    },
    Case {
        name: "from a stick",
        files: &[("a/one.txt", "one"), ("a/dir/two.txt", "!two"), ("b/", "")],
        rules: from_a_stick,
        ask: |r| Ask::Move(one_and_dir(r), r.at("b")),
        answer: replace,
        gone: &[],
        after: &["a/", "b/", "b/dir/", "b/dir/two.txt=!two", "b/one.txt=one"],
        undo: true,
    },
    Case {
        name: "on one drive",
        files: TWO,
        rules: plain_rules,
        ask: |r| Ask::Move(one_and_dir(r), r.at("b")),
        answer: replace,
        gone: &[],
        after: &[
            "a/",
            "b/",
            "b/dir/",
            "b/dir/empty/",
            "b/dir/in/",
            "b/dir/in/three.txt=three",
            "b/dir/kept.txt=kept",
            "b/dir/two.txt=!two",
            "b/one.txt=one",
            "b/one.txt:side=side of one",
        ],
        undo: true,
    },
    Case {
        name: "on one drive without a bin",
        files: TWO,
        rules: no_bin,
        ask: |r| Ask::Move(one_and_dir(r), r.at("b")),
        answer: replace,
        gone: &["old one", "old two"],
        after: &[
            "a/",
            "b/",
            "b/dir/",
            "b/dir/empty/",
            "b/dir/in/",
            "b/dir/in/three.txt=three",
            "b/dir/kept.txt=kept",
            "b/dir/two.txt=!two",
            "b/one.txt=one",
            "b/one.txt:side=side of one",
        ],
        undo: false,
    },
    Case {
        name: "names in a circle",
        files: &[
            ("a/1", "one"),
            ("a/2", "two"),
            ("a/3", "three"),
            ("a/4", "four"),
            ("a/5", "five"),
            ("a/Case.txt", "case"),
            ("a/d/x", "x"),
            ("a/old", "old"),
        ],
        rules: plain_rules,
        ask: |r| {
            rename(
                r,
                &[
                    ("a/1", "2"),
                    ("a/2", "3"),
                    ("a/3", "1"),
                    ("a/4", "5"),
                    ("a/5", "6"),
                    ("a/Case.txt", "case.txt"),
                    ("a/d", "e"),
                ],
            )
        },
        answer: replace,
        gone: &[],
        after: &[
            "a/",
            "a/1=three",
            "a/2=one",
            "a/3=two",
            "a/5=four",
            "a/6=five",
            "a/case.txt=case",
            "a/e/",
            "a/e/x=x",
            "a/old=old",
        ],
        undo: true,
    },
    Case {
        name: "a name over another",
        files: &[("a/1", "one"), ("a/2", "two"), ("a/3", "three")],
        rules: plain_rules,
        ask: |r| rename(r, &[("a/1", "2"), ("a/2", "3")]),
        answer: replace,
        gone: &[],
        after: &["a/", "a/2=one", "a/3=two"],
        undo: true,
    },
    Case {
        name: "to the bin",
        files: &[
            ("a/1", "one"),
            ("a/2", "!two"),
            ("a/d/x", "x"),
            ("a/d/e/y", "y"),
            ("a/z", "z"),
        ],
        rules: plain_rules,
        ask: |r| Ask::Recycle(vec![r.at("a/1"), r.at("a/2"), r.at("a/d")]),
        answer: replace,
        gone: &[],
        after: &["a/", "a/z=z"],
        undo: true,
    },
    Case {
        name: "for good",
        files: &[
            ("a/1", "one"),
            ("a/2", "!two"),
            ("a/d/x", "x"),
            ("a/d/e/y", "y"),
            ("a/z", "z"),
        ],
        rules: plain_rules,
        ask: |r| Ask::Delete(vec![r.at("a/1"), r.at("a/2"), r.at("a/d")]),
        answer: replace,
        gone: &["one", "!two", "x", "y"],
        after: &["a/", "a/z=z"],
        undo: false,
    },
    Case {
        name: "out of the bin",
        files: IN_THE_BIN,
        rules: plain_rules,
        ask: |r| Ask::Restore(in_the_bin(r, &["1", "2.txt", "3", "4.txt", "5.txt"])),
        answer: replace,
        gone: &[],
        after: OUT_OF_THE_BIN,
        undo: true,
    },
    Case {
        name: "out of a full bin",
        files: IN_THE_BIN,
        rules: full_bin,
        ask: |r| Ask::Restore(in_the_bin(r, &["1", "2.txt", "3", "4.txt", "5.txt"])),
        answer: replace,
        gone: &["there"],
        after: OUT_OF_THE_BIN,
        undo: false,
    },
    Case {
        name: "the bin is emptied",
        files: IN_THE_BIN,
        rules: plain_rules,
        ask: |_| Ask::EmptyBin(None),
        answer: replace,
        gone: &["one", "older", "!in", "deep", "side"],
        after: &["a/", "a/two.txt=there"],
        undo: false,
    },
    Case {
        name: "a new folder",
        files: &[("a/New folder/", "")],
        rules: plain_rules,
        ask: |r| Ask::NewFolder(r.at("a"), name("New folder")),
        answer: replace,
        gone: &[],
        after: &["a/", "a/New folder (2)/", "a/New folder/"],
        undo: true,
    },
    Case {
        name: "to a server",
        files: &[
            ("a/one.txt", "one"),
            ("a/dir/two.txt", "!two"),
            ("a/dir/in/three.txt", "three"),
            ("b/one.txt", "old one"),
            ("b/dir/kept.txt", "kept"),
        ],
        rules: to_a_server,
        ask: |r| Ask::Move(one_and_dir(r), r.at("b")),
        answer: replace,
        gone: &["old one"],
        after: &[
            "a/",
            "b/",
            "b/dir/",
            "b/dir/in/",
            "b/dir/in/three.txt=three",
            "b/dir/kept.txt=kept",
            "b/dir/two.txt=!two",
            "b/one.txt=one",
        ],
        undo: false,
    },
    Case {
        name: "from a server",
        files: &[
            ("a/one.txt", "one"),
            ("a/dir/two.txt", "!two"),
            ("b/one.txt", "old one"),
            ("b/dir/kept.txt", "kept"),
        ],
        rules: from_a_server,
        ask: |r| Ask::Copy(one_and_dir(r), r.at("b"), false),
        answer: replace,
        gone: &[],
        after: &[
            "a/",
            "a/dir/",
            "a/dir/two.txt=!two",
            "a/one.txt=one",
            "b/",
            "b/dir/",
            "b/dir/kept.txt=kept",
            "b/dir/two.txt=!two",
            "b/one.txt=one",
        ],
        undo: true,
    },
    Case {
        name: "names on a server",
        files: &[("a/1", "one"), ("a/2", "two"), ("a/d/x", "x"), ("a/f", "f")],
        rules: from_a_server,
        ask: |r| rename(r, &[("a/1", "2"), ("a/2", "1"), ("a/d", "e"), ("a/f", "g")]),
        answer: replace,
        gone: &[],
        after: &["a/", "a/1=two", "a/2=one", "a/e/", "a/e/x=x", "a/g=f"],
        undo: true,
    },
    Case {
        name: "into a protected folder",
        files: &[
            ("a/one.txt", "one"),
            ("a/dir/two.txt", "two"),
            ("b/one.txt", "old one"),
        ],
        rules: protected,
        ask: |r| Ask::Copy(one_and_dir(r), r.at("b"), false),
        answer: replace,
        gone: &[],
        after: &[
            "a/",
            "a/dir/",
            "a/dir/two.txt=two",
            "a/one.txt=one",
            "b/",
            "b/dir/",
            "b/dir/two.txt=two",
            "b/one (2).txt=one",
            "b/one.txt=old one",
        ],
        undo: false,
    },
    Case {
        name: "moved into a protected folder",
        files: &[
            ("a/one.txt", "one"),
            ("a/dir/two.txt", "two"),
            ("b/one.txt", "old one"),
        ],
        rules: protected_elsewhere,
        ask: |r| Ask::Move(one_and_dir(r), r.at("b")),
        answer: replace,
        gone: &[],
        after: &[
            "a/",
            "b/",
            "b/dir/",
            "b/dir/two.txt=two",
            "b/one (2).txt=one",
            "b/one.txt=old one",
        ],
        undo: false,
    },
];
/// Cases where Windows' engine takes part. It cannot promise as much: what it
/// wrote in a protected folder is compared, not proven.
pub fn protects(case: &Case) -> bool {
    case.name.contains("protected")
}

/// Every content that was there, and may not be gone.
pub fn contents(tree: &BTreeMap<String, String>) -> BTreeSet<String> {
    tree.values().filter(|v| !v.is_empty()).cloned().collect()
}
/// The same of a whole room and its bins, but for Windows' notes.
pub fn everything(room: &Room) -> BTreeSet<String> {
    let mut all = tree(room.path());
    all.retain(|path, _| !path.contains("/$I"));
    contents(&all)
}
/// The question of all these tests. Every content is somewhere under a name
/// of the user's or in the bin, whole, and no name of the user's holds
/// anything else.
pub fn nothing_lost(gone: &[&str], room: &Room, before: &BTreeSet<String>) -> Result<(), String> {
    nothing_lost_but(gone, room, before, |_| false)
}
/// The same in the moment of a stop. What is written on a new folder has no
/// name of ours while it is written, and half of it may be there.
pub fn nothing_lost_yet(
    gone: &[&str],
    room: &Room,
    before: &BTreeSet<String>,
) -> Result<(), String> {
    let on_folder = |path: &str| {
        let folder = path.strip_suffix(SIDE);
        folder.is_some_and(|f| room.at(f).is_dir())
    };
    nothing_lost_but(gone, room, before, on_folder)
}
/// The same, and where this is true there may be half a file.
pub fn nothing_lost_but(
    gone: &[&str],
    room: &Room,
    before: &BTreeSet<String>,
    torn: impl Fn(&str) -> bool,
) -> Result<(), String> {
    let now = tree(room.path());
    let mut found = BTreeSet::new();
    for (path, content) in &now {
        // Notes of the bin, and what is being written.
        let last = path.rsplit('/').next().unwrap();
        let stream = path.ends_with(SIDE);
        if last.starts_with("$I") || last.contains(".tmp") || content.is_empty() {
            continue;
        }
        if !before.contains(content) {
            if torn(path) {
                continue;
            }
            // A stream of a new folder or of a temporary file is not a name.
            return Err(format!(
                "{path} holds {content:?}{}",
                if stream { " (stream)" } else { "" }
            ));
        }
        found.insert(content.clone());
    }
    match before
        .iter()
        .find(|c| !found.contains(*c) && !gone.contains(&c.as_str()))
    {
        Some(lost) => Err(format!(
            "{lost:?} is lost; there is {:#?}",
            shown(&seen(room))
        )),
        None => Ok(()),
    }
}
/// Nothing of ours is left behind once every job is settled.
pub fn clean(room: &Room) -> Result<(), String> {
    clean_but_for(room, &[])
}
/// The same, but for what a report has told the user about.
pub fn clean_but_for(room: &Room, ends: &[Ended]) -> Result<(), String> {
    let told = |k: &str| {
        // A stream is where its file is.
        let k = k.trim_end_matches(SIDE);
        ends.iter().any(|e| {
            matches!(&e.end, End::Failed(Trouble::Half(n)) if k.ends_with(&*n.os().to_string_lossy()))
        })
    };
    let all = tree(room.path());
    match all.keys().find(|k| k.contains(".sable-") && !told(k)) {
        Some(left) => Err(format!("{left} is left behind")),
        None => Ok(()),
    }
}
