//! T21, read strictly from the log of all calls. Before a change comes the very
//! record that allows it, flushed. And no record says more than what is on the
//! disk by then: a name, a removal or a content that was not flushed yet is not
//! there for whoever comes after a power cut.
use super::{power::*, stops::*, world::*};
use crate::{job::*, journal, lab::*, sys::*};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::Path,
};

/// A path from the room on, in one way of writing it.
fn key(path: &Path) -> String {
    let text = path.to_string_lossy().to_lowercase().replace('/', "\\");
    let from = text.find("sable-fileops-").unwrap_or(0);
    text[from..].trim_end_matches('\\').to_owned()
}
/// Every place one item can be at.
struct Places {
    from: Option<String>,
    to: Option<String>,
    temp: Option<String>,
    parked: Option<String>,
    /// The old file, at its name and set aside.
    old: Option<String>,
    aside: Option<String>,
    home: Option<String>,
    volume: Option<VolumeId>,
}
fn places(job: &Job, n: usize) -> Places {
    let item = &job.plan.items[n];
    let at = |at: &At, name: &crate::names::Name| {
        let folder = &job.plan.folders[at.folder as usize].place;
        key(&folder.join(name.os()))
    };
    let old = item.old.and(job.old_name(n));
    let home = item.to.as_ref().map(|t| at(t, &aside(job.id)));
    let holds = item.to.as_ref().or(item.from.as_ref());
    Places {
        from: item.from.as_ref().map(|f| at(f, &f.name)),
        to: item.to.as_ref().map(|t| at(t, &t.name)),
        temp: item.to.as_ref().map(|t| at(t, &temporary(job.id, n))),
        parked: item.from.as_ref().map(|f| at(f, &parked(job.id, n))),
        old: item.to.as_ref().zip(old.as_ref()).map(|(t, o)| at(t, o)),
        aside: home
            .as_ref()
            .zip(old)
            .map(|(h, o)| format!("{h}\\{}", o.to_string().to_lowercase())),
        home,
        volume: holds.map(|a| job.plan.folders[a.folder as usize].volume),
    }
}

/// Drives on which this job changes something. A source that is only read stays
/// as it was.
fn changed(job: &Job) -> impl Iterator<Item = VolumeId> + '_ {
    let at = |i: &Item| {
        let reads = matches!(i.act, Act::Copy | Act::Folder);
        let from = i.from.clone().filter(|_| !reads);
        from.into_iter().chain(i.to.clone())
    };
    let all = job.plan.items.iter().flat_map(at);
    all.map(|a| job.plan.folders[a.folder as usize].volume)
}
/// All that a job has on this drive are protected folders, where only Windows'
/// engine writes. Nobody can flush there, and nothing there is called proven.
fn sealed(job: &Job, volume: VolumeId) -> bool {
    let asks = |f: u32| {
        let items = job.plan.items.iter();
        let mut there = items.filter(|i| i.to.as_ref().is_some_and(|t| t.folder == f));
        there.any(|i| i.writer == Writer::Asking)
    };
    let folders = job.plan.folders.iter().enumerate();
    let mut on = folders.filter(|f| f.1.volume == volume).peekable();
    on.peek().is_some() && on.all(|f| asks(f.0 as u32))
}

#[derive(Default)]
struct Reader {
    /// As the flushed records have them.
    jobs: Vec<Job>,
    /// Written to the journal and not flushed yet.
    said: Vec<(JobId, Record)>,
    /// Contents that were written and not flushed. True once they were sent.
    contents: BTreeMap<String, (VolumeId, bool)>,
    /// Names that were given or taken away since the last flush of a drive.
    names: HashMap<VolumeId, Vec<String>>,
    /// All that was removed.
    removed: BTreeSet<String>,
    /// New files on a stick that were not flushed again under their name.
    on_stick: BTreeMap<String, String>,
    /// The same from before a cut, when nobody knows whether they were.
    unsure: BTreeSet<String>,
    /// The same of the records that a new worker reads.
    doubted: bool,
    changes: usize,
}
impl Reader {
    fn name(&mut self, volume: Option<VolumeId>, what: &Path) {
        let volume = volume.expect("a change is on some drive");
        self.names.entry(volume).or_default().push(key(what))
    }
    /// What this drive was asked to keep, all names of it included.
    fn flushed(&mut self, volume: VolumeId, all: bool) {
        self.contents.retain(|_, (v, sent)| *v != volume || !*sent);
        if all {
            self.names.remove(&volume);
        }
    }
    /// Whether one of the jobs has an item of which this is true.
    fn any(&self, f: impl Fn(&Job, &Item, &State, &Places) -> bool) -> bool {
        self.jobs.iter().any(|j| {
            (0..j.plan.items.len()).any(|n| f(j, &j.plan.items[n], &j.state[n], &places(j, n)))
        })
    }
    fn on_disk(&self, path: &str) -> bool {
        let mine = |k: &&String| **k == path || k.starts_with(&format!("{path}:"));
        !self.contents.keys().any(|k| mine(&k))
    }
    fn journal(&mut self, l: &Line) -> Result<(), String> {
        match l.call {
            Call::Write => {
                let at = key(&l.at);
                if at.ends_with(".new") {
                    self.contents.insert(at, (l.volume.unwrap(), false));
                }
                self.said.extend(journal::said(&l.said));
                self.claims()
            }
            Call::Swap if !self.on_disk(&key(&l.at)) => Err(format!(
                "{:?} takes the place of the last one, and was not flushed",
                l.at
            )),
            Call::Flush => {
                self.contents.remove(&key(&l.at));
                self.flushed(l.volume.unwrap(), true);
                // The other file there holds no job.
                self.doubted &= key(&l.at).contains("\\never");
                for (id, record) in std::mem::take(&mut self.said) {
                    if let Record::Plan(plan) = record {
                        self.jobs.push(Job::new(id, *plan))
                    } else if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
                        job.take(record);
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
    /// What is about to be on record is so.
    fn claims(&self) -> Result<(), String> {
        for (id, record) in &self.said {
            let Some(job) = self.jobs.iter().find(|j| j.id == *id) else {
                continue;
            };
            let clean = |n: usize| {
                let v = places(job, n).volume.unwrap();
                match self.names.get(&v).filter(|_| !sealed(job, v)) {
                    Some(names) => Err(format!("{record:?} before {names:?} were flushed")),
                    None => Ok(()),
                }
            };
            let each = |all: Vec<usize>| all.into_iter().try_for_each(clean);
            let stamps = |all: &[(u32, Stamp)]| all.iter().map(|i| i.0 as usize).collect();
            let binned = |all: &[(u32, Binned)]| all.iter().map(|i| i.0 as usize).collect();
            match record {
                Record::Safe(all) => {
                    for (n, _) in all {
                        let temp = places(job, *n as usize).temp.unwrap();
                        if !self.on_disk(&temp) {
                            return Err(format!("{record:?} and its content was not flushed"));
                        }
                    }
                }
                Record::InPlace(all) | Record::Made(all) => each(stamps(all))?,
                Record::InBin(all) | Record::SourceBinned(all) => each(binned(all))?,
                // The name that an old file has now.
                Record::Noted(all) => {
                    let named = |n: &Note| matches!(n, Note::OldNamed(_));
                    let all = all.iter().filter(|i| i.1.iter().any(named));
                    each(all.map(|i| i.0 as usize).collect())?
                }
                Record::Settled(_) | Record::Cleared => {
                    each((0..job.plan.items.len()).collect())?;
                    let all = job.plan.folders.iter().map(|f| f.volume);
                    for v in all.filter(|v| !sealed(job, *v)) {
                        if let Some(names) = self.names.get(&v) {
                            return Err(format!("settled or cleared before {names:?}"));
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn change(&mut self, l: &Line) -> Result<(), String> {
        if !self.said.is_empty() {
            return Err(format!("{:?} was not flushed before {l:?}", self.said));
        }
        let changes = matches!(
            l.call,
            Call::Rename | Call::Remove | Call::MakeFolder | Call::Shell
        );
        if self.doubted && changes {
            return Err(format!("what it read was not flushed before {l:?}"));
        }
        self.changes += 1;
        let bad = |what: &str| Err(format!("{what}: {:?} {:?} to {:?}", l.call, l.at, l.to));
        match l.call {
            Call::Rename => {
                let (from, to) = (key(&l.at), key(l.to.as_ref().unwrap()));
                if !self.renames(&from, &to) {
                    return bad("no record allows it");
                }
                if !self.on_disk(&from) {
                    return bad("its content is not on the disk");
                }
                self.name(l.volume, l.to.as_ref().unwrap());
                self.unsure.remove(&to);
                // A new file, whose source may be about to go. For all other
                // names the flush of the drive has to do.
                if l.id == 0 && self.any(|_, _, _, p| p.temp.as_ref() == Some(&from)) {
                    self.on_stick.insert(from, to);
                }
            }
            Call::Remove => {
                let at = key(&l.at);
                self.removes(&at)
                    .or_else(|why| bad(&why.unwrap_or("no record allows it".into())))?;
                self.name(l.volume, &l.at);
                self.removed.insert(at);
            }
            Call::MakeFolder => {
                let at = key(&l.at);
                let planned = self.any(|_, i, s, p| {
                    // Under its own name only on a drive without lasting
                    // numbers. That it is so elsewhere, `round26` holds.
                    let named = [&p.temp, &p.to].iter().any(|p| p.as_ref() == Some(&at));
                    let ours = i.act == Act::Folder && named && s.making;
                    ours || p.home.as_ref() == Some(&at)
                });
                if !planned {
                    return bad("no record of a folder that will be there");
                }
                self.name(l.volume, &l.at)
            }
            Call::Shell => {
                for (from, to, copy) in &l.orders {
                    match (from, to) {
                        (Some(from), None) => {
                            let at = key(from);
                            if !self.recycles(&at) {
                                return Err(format!("no record lets {from:?} go to the bin"));
                            }
                            self.name(l.volume, from)
                        }
                        (Some(_), Some(to)) if *copy => {
                            let new = key(to);
                            let direct = |_: &Job, _: &Item, s: &State, p: &Places| {
                                p.temp.as_ref() == Some(&new)
                                    || (s.direct && p.to.as_ref() == Some(&new))
                            };
                            if !self.any(direct) {
                                return Err(format!("no record of a copy to {to:?}"));
                            }
                            self.contents.insert(new, (l.volume.unwrap(), false));
                            self.name(l.volume, to)
                        }
                        (Some(from), Some(to)) => {
                            if !self.renames(&key(from), &key(to)) {
                                return Err(format!("no record of {from:?} to {to:?}"));
                            }
                            self.name(l.volume, to)
                        }
                        (None, Some(to)) => self.name(l.volume, to),
                        (None, None) => unreachable!(),
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn renames(&self, from: &str, to: &str) -> bool {
        self.any(|_, i, s, p| {
            let is = |p: &Option<String>, at: &str| p.as_deref() == Some(at);
            // The old one is out of the way, if there was one.
            let free = i.old.is_none() || s.bin.is_some() || s.aside;
            (is(&p.temp, from) && is(&p.to, to) && s.safe.is_some() && free)
                || (is(&p.from, from) && is(&p.parked, to) && s.parking)
                || (is(&p.parked, from) && (is(&p.to, to) || is(&p.from, to)))
                || (i.act == Act::Rename && is(&p.from, from) && is(&p.to, to) && free)
                || (i.act == Act::Rename && is(&p.to, from) && is(&p.from, to))
                || (is(&p.old, from) && is(&p.aside, to) && s.aside)
                || (is(&p.aside, from) && s.aside)
        })
    }
    fn recycles(&self, at: &str) -> bool {
        self.any(|_, i, s, p| {
            let is = |p: &Option<String>| p.as_deref() == Some(at);
            let away = matches!(i.act, Act::Recycle | Act::Unmake);
            (is(&p.old) && s.to_bin)
                || (is(&p.from) && away && s.to_bin)
                || (is(&p.from) && i.act == Act::Carry && s.placed.is_some() && s.removing)
        })
    }
    /// What stands against it, or nothing in it when nothing allows it.
    fn removes(&self, at: &str) -> Result<(), Option<String>> {
        let is = |p: &Option<String>| p.as_deref() == Some(at);
        // Windows' note about something in the bin goes after that has gone.
        if let Some((bin, name)) = at.rsplit_once("\\$i") {
            let file = format!("{bin}\\$r{name}");
            let known = |_: &Job, i: &Item, _: &State, p: &Places| {
                i.known.is_some() && p.from.as_ref() == Some(&file)
            };
            if self.any(known) {
                let left = self.names.values().flatten().any(|n| *n == file);
                return if self.removed.contains(&file) && !left {
                    Ok(())
                } else {
                    Err(Some("what it is about is not gone on the disk".into()))
                };
            }
        }
        let mut why = None;
        let good = self.any(|j, i, _, p| {
            is(&p.temp)
                || (is(&p.aside) || is(&p.home)) && j.settled.is_some()
                || is(&p.from) && i.act == Act::Empty
        });
        for job in &self.jobs {
            for n in 0..job.plan.items.len() {
                let (i, s, p) = (&job.plan.items[n], &job.state[n], places(job, n));
                let mine = is(&p.from) && matches!(i.act, Act::Carry | Act::Delete | Act::Unmake);
                let made = is(&p.to) && i.act == Act::Folder;
                if made && s.made.is_some() || mine && i.act != Act::Carry && s.removing {
                    return Ok(());
                }
                if !mine || i.act != Act::Carry {
                    continue;
                }
                let to = p.to.as_ref().unwrap();
                let not = if !s.removing {
                    "its source goes without the record of that"
                } else if s.placed.is_none() {
                    "its source goes, and it is not in its place"
                } else if !s.proven {
                    "its source goes, and nobody has proven it"
                } else if self.names.contains_key(&p.volume.unwrap()) {
                    "its source goes, and its name is not on the disk"
                } else if self.on_stick.values().any(|t| t == to) || self.unsure.contains(to) {
                    "its source goes, and on a stick it was not flushed by its name"
                } else {
                    return Ok(());
                };
                why = Some(not.to_owned())
            }
        }
        if good && self.contents.is_empty() {
            return Ok(());
        }
        Err(why.or(good.then(|| "something was not flushed yet".to_owned())))
    }
    fn line(&mut self, l: &Line) -> Result<(), String> {
        let at = key(&l.at);
        if at.contains("\\home\\") {
            return self.journal(l);
        }
        match l.call {
            Call::Copy | Call::MakeLink => {
                let new = l.to.as_ref().unwrap_or(&l.at);
                self.contents.insert(key(new), (l.volume.unwrap(), false));
                self.name(l.volume, new);
                // Only ever under a name of ours.
                if !self.any(|_, _, _, p| p.temp.as_ref() == Some(&key(new))) {
                    return Err(format!("nobody has planned to write {new:?}"));
                }
                Ok(())
            }
            Call::Write => {
                self.contents.insert(at, (l.volume.unwrap(), false));
                Ok(())
            }
            Call::Flush if l.flush == Some(Flush::Later) => {
                self.contents
                    .iter_mut()
                    .filter(|(k, _)| **k == at || k.starts_with(&format!("{at}:")))
                    .for_each(|(_, v)| v.1 = true);
                Ok(())
            }
            Call::Flush => {
                self.contents
                    .retain(|k, _| *k != at && !k.starts_with(&format!("{at}:")));
                self.on_stick.remove(&at);
                self.unsure.remove(&at);
                // On a stick the flush of one file says nothing of others. The
                // log has a folder with its ID, and no file of a stick has one.
                self.flushed(l.volume.unwrap(), l.id != 0 || l.folder);
                Ok(())
            }
            _ => self.change(l),
        }
    }
}
/// How many changes there were, each with its record and its flush before it.
/// `before` are the jobs that the journal had at first, and `cut` when nobody
/// knows what of them is on the disk.
pub fn check(log: &[Line], before: Vec<Job>, cut: bool) -> Result<usize, String> {
    let mut reader = Reader {
        doubted: cut && before.iter().any(|j| !j.closed()),
        jobs: before,
        ..Reader::default()
    };
    if cut {
        for job in reader.jobs.iter().filter(|j| !j.closed()) {
            for (n, s) in job.state.iter().enumerate() {
                let stick = s.safe.is_some_and(|s| s.id == 0);
                if stick && job.plan.items[n].act == Act::Carry {
                    reader.unsure.extend(places(job, n).to)
                }
            }
        }
        let open = reader.jobs.iter().filter(|j| !j.closed());
        reader.names = open
            .flat_map(changed)
            .map(|v| (v, vec!["what was before the cut".to_owned()]))
            .collect()
    }
    for l in log.iter().filter(|l| l.ok) {
        reader
            .line(l)
            .map_err(|why| format!("call {}: {why}", l.n))?
    }
    if !reader.on_stick.is_empty() {
        return Err(format!("{:?} were not flushed again", reader.on_stick));
    }
    Ok(reader.changes)
}

/// The journal on a drive of its own: its flushes are nobody else's.
fn rules(case: &Case, set: &Set, without: Option<Step>) -> Rules {
    Rules {
        power: None,
        without,
        ..forgetful(case, &set.room, 0)
    }
}
/// One job of a case, from its beginning to its end.
pub fn in_order(case: &Case, part: Kind, without: Option<Step>) -> Result<usize, String> {
    let set = set(case, part);
    let before = journal::jobs_in(&set.room.at("home"));
    let world = go(case, part, &set, rules(case, &set, without)).unwrap();
    check(&world.lab.log(), before, false)
}
/// The same job stopped after a call, and what the next worker does then.
pub fn repair_in_order(
    case: &Case,
    part: Kind,
    n: u64,
    without: Option<Step>,
) -> Result<usize, String> {
    let set = set(case, part);
    let stop = Rules {
        stop: Some(Stop::After(n)),
        ..rules(case, &set, None)
    };
    drop(go(case, part, &set, stop));
    let before = journal::jobs_in(&set.room.at("home"));
    let world = World::new(&set.room, rules(case, &set, without)).unwrap();
    let _ = world.repair(case.answer);
    check(&world.lab.log(), before, true)
}
#[test]
fn every_change_has_its_flush_and_its_record_before_it() {
    let count = check_all(parts(), |(case, part)| {
        match in_order(case, part, None) {
            Ok(0) => Err("nothing was changed".into()),
            r => r.map(|n| n as u64),
        }
        .map_err(|e| format!("{} ({part:?}), {e}", case.name))
    });
    println!("{count} changes")
}
#[test]
fn so_has_every_change_of_a_repair() {
    let mut jobs = vec![];
    for (case, part) in parts() {
        jobs.extend((1..=calls(case, part)).map(|n| (case, part, n)))
    }
    let every = std::env::var("SABLE_FILES_ALL").map_or(5, |_| 1);
    let count = check_all(some_of(jobs, every), |(case, part, n)| {
        repair_in_order(case, part, n, None)
            .map(|n| n as u64)
            .map_err(|e| format!("{} ({part:?}) stopped after {n}, {e}", case.name))
    });
    println!("{count} changes")
}
