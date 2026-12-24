//! Taking a job back, and doing it again. Both are plans like any other: the
//! job turned round, from what is on record about it.
//!
//! Everything is looked at before anything is done. If one thing is no longer
//! what the job left, nothing is changed and the reasons are given.
use crate::{
    guard::Will,
    job::*,
    plan::{fits_bin, Draft},
    prove,
    sys::*,
};
use std::{collections::HashMap, path::PathBuf, sync::Arc};

/// The settled job, turned round. `kind` is `Undo` or `Redo`, `of` the job the
/// user knows it by.
pub fn turned(
    sys: &dyn Sys,
    number: u128,
    job: &Job,
    kind: Kind,
    of: JobId,
) -> Result<Draft, Vec<(PathBuf, Trouble)>> {
    let shown = |at: &At| {
        job.plan.folders[at.folder as usize]
            .shown
            .join(at.name.os())
    };
    let mut draft = Draft::new(sys, number, kind);
    draft.over(job.plan.folders.clone());
    draft.plan.of = Some(of);
    let ends = job.settled.as_deref().unwrap_or_default();
    let mut bad = vec![];
    for (n, ended) in ends.iter().enumerate().rev() {
        let (item, state) = (&job.plan.items[n], &job.state[n]);
        if ended.end != End::Done {
            continue;
        }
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
            Act::Empty => {
                let twin = job
                    .plan
                    .items
                    .iter()
                    .find(|i| i.act == Act::Folder && i.from == item.from);
                Item {
                    to: item.from.clone(),
                    from: twin.and_then(|t| t.to.clone()),
                    dress: item.dress,
                    folder: true,
                    ..Item::new(Act::Folder)
                }
            }
            Act::Unmake => match (&state.bin, &item.first) {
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
        draft.push(Item { old_name, ..new }, None);
    }
    if draft.plan.items.is_empty() && bad.is_empty() {
        bad.push((PathBuf::new(), Trouble::Missing))
    }
    bad.extend(refusals(sys, &draft));
    if bad.is_empty() {
        Ok(draft)
    } else {
        Err(bad)
    }
}

/// Everything that stands against it. Nothing is changed here.
fn refusals(sys: &dyn Sys, draft: &Draft) -> Vec<(PathBuf, Trouble)> {
    let plan = &draft.plan;
    let mut bad = vec![];
    let mut pins: HashMap<(u32, Will), Res<Arc<Folder>>> = HashMap::new();
    let mut folder = |n: u32, will: Will| {
        pins.entry((n, will))
            .or_insert_with(|| {
                sys.folder(&plan.folders[n as usize].place, will)
                    .map(Arc::new)
            })
            .clone()
    };
    // Folders and names that this job makes or gives up itself.
    let makes: Vec<PathBuf> = plan
        .items
        .iter()
        .filter(|i| i.act == Act::Folder)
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
    for item in &plan.items {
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
                let found = sys.by_id(&near, back.stamp.id)?;
                if !found.is_some_and(|f| f.bin && f.at.stamp.unchanged(&back.stamp)) {
                    return Err(Trouble::NotInBin);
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
            }
            if item.act == Act::Unmake {
                let (first, stamp) = item.first.as_ref().ok_or(Trouble::Lost)?;
                let from = item.from.as_ref().ok_or(Trouble::Lost)?;
                let at = folder(from.folder, Will::Take)?;
                let there = folder(first.folder, Will::Read).is_ok_and(|f| {
                    prove::original(sys, (&f, &first.name), stamp, (&at, &from.name)).is_some()
                });
                if !there {
                    // Then it goes to the bin, if there is one that takes it.
                    let room = sys.bin(&at)?;
                    if !room.on
                        || item.was.is_some_and(|w| w.size > room.free)
                        || !fits_bin(&at.dos.join(from.name.os()))
                    {
                        return Err(Trouble::NoBin);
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
    bad
}
