//! Taking a job back, and doing it again. Both are plans like any other: the
//! job turned round, from what is on record about it.
//!
//! Everything is looked at before anything is done. If one thing is no longer
//! what the job left, nothing is changed and the reasons are given.
use crate::{
    guard::Will,
    job::*,
    names::Name,
    plan::{fits_bin, Draft, Sum},
    prove,
    run::tell_apart,
    sys::*,
    taken::{above, below, key},
};
use std::{
    collections::{hash_map::Entry, HashMap},
    path::PathBuf,
    sync::Arc,
};

/// Whether this item of a settled job changed anything.
fn changed(job: &Job, n: usize) -> bool {
    let ends = job.settled.as_deref().unwrap_or_default();
    let done = ends.get(n).filter(|e| e.end == End::Done);
    done.is_some_and(|e| match job.plan.items[n].act {
        // It was there before, or it had to stay.
        Act::Folder => job.state[n].made.is_some(),
        Act::Empty => !e.notes.iter().any(|n| matches!(n, Note::Stays(_))),
        _ => true,
    })
}
/// For each item of a job that did something: the last job that changed it,
/// and which of its items that was. A job that could take back only some of
/// it leaves the others to the next one.
pub fn last<'a>(jobs: &'a [Job], first: &'a Job) -> Vec<Option<(&'a Job, usize)>> {
    let mut out: Vec<_> = (0..first.plan.items.len())
        .map(|n| changed(first, n).then_some((first, n)))
        .collect();
    for job in jobs.iter().filter(|j| j.plan.of == Some(first.id)) {
        for (n, item) in job.plan.items.iter().enumerate() {
            let origin = item.origin.and_then(|o| out.get_mut(o as usize));
            if let Some(it) = origin.filter(|_| changed(job, n)) {
                *it = Some((job, n))
            }
        }
    }
    out
}
/// Whether an item that a job of this kind changed last is taken back now.
pub fn is_back(job: &Job) -> bool {
    job.plan.kind == Kind::Undo
}

/// All of `first` that can be turned round now. `kind` is `Undo` or `Redo`.
pub fn turned(
    sys: &dyn Sys,
    number: u128,
    jobs: &[Job],
    first: &Job,
    kind: Kind,
) -> Result<Draft, Vec<(PathBuf, Trouble)>> {
    let shown = |at: &At| {
        first.plan.folders[at.folder as usize]
            .shown
            .join(at.name.os())
    };
    let mut draft = Draft::new(sys, number, kind);
    // Every job about this one has the same folders.
    draft.over(first.plan.folders.clone());
    draft.plan.of = Some(first.id);
    draft.plan.about = first.plan.about.clone();
    let folders = &first.plan.folders;
    let mut nears: HashMap<VolumeId, Option<Folder>> = HashMap::new();
    // Whether this is still in the bin. Where nobody can say, `refusals` finds
    // the reason.
    let mut lies = |b: &Binned| {
        let near = nears.entry(b.stamp.volume).or_insert_with(|| {
            let mut on = folders.iter().filter(|f| f.volume == b.stamp.volume);
            on.find_map(|f| sys.folder(&f.place, Will::Read).ok())
        });
        let found = near.as_ref().map(|near| in_bin(sys, near, b));
        !matches!(found, Some(Ok(false)))
    };
    let is_there = |(at, stamp): &(At, Stamp)| {
        let home = sys.folder(&folders[at.folder as usize].place, Will::Read);
        let file = home.and_then(|home| sys.open(&home, &at.name, How::Look));
        file.is_ok_and(|f| f.stamp().unchanged(stamp))
    };
    let mut bad = vec![];
    let mut all: Vec<_> = last(jobs, first).into_iter().enumerate().collect();
    // What came last goes first.
    if kind == Kind::Undo {
        all.reverse()
    }
    for (origin, it) in all {
        let Some((job, n)) = it.filter(|(job, _)| is_back(job) == (kind == Kind::Redo)) else {
            continue;
        };
        let ended = &job.settled.as_deref().unwrap_or_default()[n];
        let (item, state) = (&job.plan.items[n], &job.state[n]);
        let stays = ended.notes.iter().any(|n| matches!(n, Note::Stays(_)));
        let path = || {
            item.from
                .as_ref()
                .or(item.to.as_ref())
                .map(&shown)
                .unwrap_or_default()
        };
        // Written by Windows' engine where only an administrator may write.
        if item.writer == Writer::Asking {
            bad.push((path(), Trouble::Denied));
            continue;
        }
        // The user was told that this Replace is for good.
        if item.old.is_some() && state.bin.is_none() && state.first.is_none() {
            bad.push((path(), Trouble::NotInBin));
            continue;
        }
        let other = |act| Item {
            from: item.to.clone(),
            was: state.placed,
            link: item.link,
            folder: item.folder,
            writer: item.writer,
            ..Item::new(act)
        };
        // What stood there before comes out of the bin again.
        let old = state.bin.clone().filter(|_| item.old.is_some());
        // Taking an Undo back: what it had brought back gives way again.
        let returned = item.back.as_ref().filter(|_| {
            !ended
                .notes
                .iter()
                .any(|n| matches!(n, Note::OldInBin(_) | Note::OldNamed(_)))
        });
        let again = returned.map(|b| Old {
            stamp: b.stamp,
            goes: Goes::Bin,
        });
        let new = match item.act {
            Act::Folder => match state.made {
                Some(made) => Item {
                    was: Some(made),
                    first: item.from.clone().zip(item.was),
                    dress: item.dress,
                    ..other(Act::Empty)
                },
                None => continue,
            },
            Act::Copy => Item {
                first: item.from.clone().zip(job.was(n)),
                back: old,
                ..other(Act::Unmake)
            },
            Act::Carry if stays => Item {
                first: item.from.clone().zip(job.was(n)),
                back: old,
                ..other(Act::Unmake)
            },
            Act::Carry => Item {
                to: item.from.clone(),
                back: old,
                old: again,
                size: item.size,
                ..other(Act::Carry)
            },
            Act::Rename => Item {
                to: item.from.clone(),
                back: old,
                old: again,
                ..other(Act::Rename)
            },
            Act::Recycle => match &state.bin {
                Some(b) => Item {
                    to: item.from.clone(),
                    back: Some(b.clone()),
                    old: again,
                    folder: item.folder,
                    ..Item::new(Act::Restore)
                },
                None => {
                    bad.push((path(), Trouble::NotInBin));
                    continue;
                }
            },
            Act::Delete => {
                bad.push((path(), Trouble::NotInBin));
                continue;
            }
            // It was not removed, so there is nothing to make again.
            Act::Empty if stays => continue,
            // The bin had no room for it, and it went for good with all that
            // was in it.
            Act::Empty if !matches!(first.plan.items[origin].act, Act::Folder | Act::Empty) => {
                bad.push((path(), Trouble::NotInBin));
                continue;
            }
            Act::Empty => {
                let made = job.plan.items.iter().chain(&first.plan.items);
                let twin = made
                    .into_iter()
                    .find(|i| i.act == Act::Folder && i.from == item.from);
                Item {
                    to: item.from.clone(),
                    from: twin.and_then(|t| t.to.clone()),
                    dress: item.dress,
                    folder: true,
                    ..Item::new(Act::Folder)
                }
            }
            // When the bin was emptied since, it is copied once more, if there
            // is still something to copy.
            Act::Unmake => match (
                state.bin.as_ref().filter(|b| {
                    let first = item.first.as_ref();
                    lies(b) || !first.is_some_and(is_there)
                }),
                &item.first,
            ) {
                (Some(b), _) => Item {
                    to: item.from.clone(),
                    back: Some(b.clone()),
                    old: again,
                    ..Item::new(Act::Restore)
                },
                (None, Some((at, stamp))) => Item {
                    from: Some(at.clone()),
                    was: Some(*stamp),
                    to: item.from.clone(),
                    old: again,
                    link: item.link,
                    writer: item.writer,
                    size: item.size.max(stamp.size),
                    ..Item::new(Act::Copy)
                },
                (None, None) => {
                    bad.push((path(), Trouble::Lost));
                    continue;
                }
            },
            Act::Restore => {
                let named = ended.notes.iter().find_map(|n| {
                    if let Note::Named(n) = n {
                        Some(n.clone())
                    } else {
                        None
                    }
                });
                let at = item.to.clone().map(|at| At {
                    name: named.unwrap_or(at.name.clone()),
                    ..at
                });
                let was = item.back.as_ref().map(|b| b.stamp);
                Item {
                    from: at,
                    was,
                    back: old,
                    folder: item.folder,
                    writer: Writer::Windows,
                    ..Item::new(Act::Recycle)
                }
            }
        };
        // Whatever comes back or gives way again keeps its own letters.
        let old_name = if item.old.is_some() {
            job.old_name(n)
        } else {
            item.old_name.clone()
        };
        let new = Item {
            old_name,
            origin: Some(origin as u32),
            ..new
        };
        draft.push(new, None);
    }
    if draft.plan.items.is_empty() && bad.is_empty() {
        bad.push((first.plan.what(), Trouble::Missing))
    }
    let within = within(&draft.plan);
    let (not, no_bin) = refusals(sys, &draft, &within);
    bad.extend(not);
    if !bad.is_empty() {
        tell_apart(sys, bad.iter_mut().map(|(path, why)| (&**path, why)));
        return Err(bad);
    }
    // One answer for a folder and all that is in it.
    for (n, top) in within.iter().enumerate() {
        if top.is_some_and(|top| no_bin.contains(&top)) {
            draft.goes_along(n)
        }
    }
    no_bin.into_iter().for_each(|n| draft.ask(n, Clash::NoBin));
    Ok(draft)
}
/// For each item the outermost folder around it that goes to the bin as a
/// whole, if there is one: one that was restored, and other things into it.
fn within(plan: &Plan) -> Vec<Option<usize>> {
    let places: Vec<_> = plan.folders.iter().map(|f| key(&f.place)).collect();
    let all = plan.items.iter().enumerate();
    let tops: HashMap<_, _> = all
        .filter(|(_, i)| i.act == Act::Recycle && i.folder)
        .filter_map(|(n, i)| Some((n, i.from.as_ref()?)))
        .map(|(n, at)| (below(&places[at.folder as usize], &at.name), n))
        .collect();
    let around: Vec<_> = places
        .iter()
        .map(|p| above(p).chain([&p[..]]).find_map(|p| tops.get(p).copied()))
        .collect();
    let from = |i: &Item| i.from.as_ref().and_then(|at| around[at.folder as usize]);
    plan.items.iter().map(from).collect()
}
/// Whether this lies in the bin as it did.
fn in_bin(sys: &dyn Sys, near: &Folder, b: &Binned) -> Res<bool> {
    let found = sys.by_id(near, b.stamp.id)?;
    Ok(found.is_some_and(|f| f.bin && f.at.stamp.unchanged(&b.stamp)))
}

/// Everything that stands against it, and the items of which something can
/// only go for good, because the bin has no room for it: what was brought out
/// of it, an old file that gives way again, or a copy whose original is not
/// there any more as it was copied. Nothing is changed here.
fn refusals(
    sys: &dyn Sys,
    draft: &Draft,
    within: &[Option<usize>],
) -> (Vec<(PathBuf, Trouble)>, Vec<usize>) {
    let plan = &draft.plan;
    let (mut bad, mut no_bin) = (vec![], vec![]);
    let mut rooms: HashMap<VolumeId, BinRoom> = HashMap::new();
    let mut pins: HashMap<(u32, Will), Res<Arc<Folder>>> = HashMap::new();
    let mut folder = |n: u32, will: Will| {
        pins.entry((n, will))
            .or_insert_with(|| {
                sys.folder(&plan.folders[n as usize].place, will)
                    .map(Arc::new)
            })
            .clone()
    };
    // Folders and names that this job makes, brings back or gives up itself.
    let makes: Vec<PathBuf> = plan
        .items
        .iter()
        .filter(|i| i.act == Act::Folder || (i.act == Act::Restore && i.folder))
        .filter_map(|i| i.to.as_ref())
        .map(|t| plan.folders[t.folder as usize].place.join(t.name.os()))
        .collect();
    let gives: Vec<(u32, Vec<u16>)> = plan
        .items
        .iter()
        .filter(|i| i.act != Act::Copy)
        .filter_map(|i| i.from.as_ref())
        .map(|f| (f.folder, f.name.fold()))
        .collect();
    let mut need: HashMap<VolumeId, (u64, u64, u32)> = HashMap::new();
    for (n, item) in plan.items.iter().enumerate() {
        let shown = item
            .from
            .as_ref()
            .or(item.to.as_ref())
            .map(|a| plan.folders[a.folder as usize].shown.join(a.name.os()))
            .unwrap_or_default();
        let mut check = || -> Result<(), Trouble> {
            // What has to come out of the bin is asked for first.
            if let (Some(back), Some(at)) = (
                &item.back,
                if item.act == Act::Restore {
                    &item.to
                } else {
                    &item.from
                },
            ) {
                // Its folder may still have to be made: any on the drive does.
                let near = (at.folder..plan.folders.len() as u32)
                    .chain(0..at.folder)
                    .filter(|n| plan.folders[*n as usize].volume == back.stamp.volume)
                    .find_map(|n| folder(n, Will::Read).ok());
                let near = near.ok_or(Trouble::Gone)?;
                if !in_bin(sys, &near, back)? {
                    return Err(Trouble::NotInBin);
                }
            }
            let gives_way = item.old.filter(|o| o.goes == Goes::Bin);
            if let (Some(old), Some(to)) = (gives_way, &item.to) {
                let at = folder(to.folder, Will::Read)?;
                let name = item.old_name.as_ref().unwrap_or(&to.name);
                knows_room(sys, &mut rooms, &at)?;
                if !bin_takes(sys, &mut rooms, &at, name, old.stamp.size) {
                    no_bin.push(n)
                }
            }
            if item.act == Act::Empty {
                return Ok(());
            }
            if let (Some(from), Some(was), true) = (&item.from, &item.was, item.act != Act::Folder)
            {
                let at = folder(
                    from.folder,
                    if item.act == Act::Copy {
                        Will::Read
                    } else {
                        Will::Take
                    },
                )?;
                if !prove::is(sys, &at, &from.name, was)? {
                    return Err(Trouble::Changed);
                }
                // What is in a folder that goes as well is counted with that.
                if let (Act::Recycle, Some(top)) = (item.act, within[n]) {
                    if !fits_bin(&at.dos.join(from.name.os())) {
                        no_bin.push(top)
                    }
                } else if item.act == Act::Recycle {
                    // With all that was put into it since.
                    let look = sys.open(&at, &from.name, How::Look)?.look;
                    let mut sum = Sum::default();
                    sum.add(sys, &at, &from.name, look)?;
                    knows_room(sys, &mut rooms, &at)?;
                    if !bin_takes(sys, &mut rooms, &at, &from.name, sum.size) {
                        no_bin.push(n)
                    }
                }
            }
            if item.act == Act::Unmake {
                let (first, stamp) = item.first.as_ref().ok_or(Trouble::Lost)?;
                let from = item.from.as_ref().ok_or(Trouble::Lost)?;
                let at = folder(from.folder, Will::Take)?;
                let size = item.was.map_or(0, |w| w.size);
                // Whether the original still has all of it is looked at when
                // the copy is in hand. That it is another one is seen now.
                if !bin_takes(sys, &mut rooms, &at, &from.name, size) {
                    let there = folder(first.folder, Will::Read)
                        .and_then(|f| sys.open(&f, &first.name, How::Look));
                    if !there.is_ok_and(|f| f.stamp().unchanged(stamp)) {
                        no_bin.push(n)
                    }
                }
            }
            if let Some(to) = &item.to {
                let place = &plan.folders[to.folder as usize].place;
                if makes.contains(place) {
                    return Ok(());
                }
                let at = folder(to.folder, Will::Change)?;
                match sys.open(&at, &to.name, How::Look) {
                    Err(f) if f.why() == Why::Missing => {}
                    Err(f) => return Err(f.into()),
                    Ok(f) => {
                        let itself = item.was.is_some_and(|w| f.stamp().same_file(&w));
                        let agreed = item.old.is_some_and(|o| f.stamp().unchanged(&o.stamp));
                        let merge = item.act == Act::Folder && f.look.folder();
                        if !itself
                            && !agreed
                            && !merge
                            && !gives.contains(&(to.folder, to.name.fold()))
                        {
                            return Err(Trouble::Taken);
                        }
                    }
                }
                if matches!(item.act, Act::Copy | Act::Carry) {
                    need.entry(at.volume.id)
                        .or_insert((0, sys.space(&at)?, to.folder))
                        .0 += item.size
                }
            }
            Ok(())
        };
        if let Err(why) = check() {
            bad.push((shown, why))
        }
    }
    for (need, free, at) in need.into_values() {
        if need > free {
            bad.push((plan.folders[at as usize].shown.clone(), Trouble::Full))
        }
    }
    no_bin.sort_unstable();
    no_bin.dedup();
    (bad, no_bin)
}
/// Where Windows does not say how much room there is, that is no reason to offer
/// "for good" instead.
fn knows_room(sys: &dyn Sys, rooms: &mut HashMap<VolumeId, BinRoom>, at: &Folder) -> Res<()> {
    if let Entry::Vacant(room) = rooms.entry(at.volume.id) {
        room.insert(sys.bin(at)?);
    }
    Ok(())
}
/// Whether the bin takes this one, beside those that were counted before it.
pub fn bin_takes(
    sys: &dyn Sys,
    rooms: &mut HashMap<VolumeId, BinRoom>,
    at: &Folder,
    name: &Name,
    size: u64,
) -> bool {
    let none = BinRoom { on: false, free: 0 };
    let room = rooms
        .entry(at.volume.id)
        .or_insert_with(|| sys.bin(at).unwrap_or(none));
    let takes = room.on && size <= room.free && fits_bin(&at.dos.join(name.os()));
    if takes {
        room.free -= size
    }
    takes
}
