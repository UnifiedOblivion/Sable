//! What lies in a folder, in a few lines: how much there is, how large it is
//! with all that is below, and what was written last.
use super::Path;
use crate::listing::{read, Listing, Trouble, AWAY, FOLDER, HIDDEN, LINK};
use std::{
    ffi::OsString,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

/// So many of the newest are named.
const NEWEST: usize = 6;
/// All that is below is counted for so long. Then what was found is a part
/// of it, and is called that.
const LONG: Duration = Duration::from_secs(3);
/// Whoever looks sees the count grow this often.
const TELL: Duration = Duration::from_millis(120);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    /// Right in it. What is marked as hidden is counted apart.
    pub folders: usize,
    pub files: usize,
    pub hidden: usize,
    /// The newest first, with the time of each and whether it is a folder.
    pub newest: Vec<(OsString, i64, bool)>,
    /// Files in it and below, and how large they are together.
    pub below: (u64, u64),
    /// Nothing is left to count.
    pub whole: bool,
}
/// Look into a folder. `tell` hears what is known so far, at once when the
/// folder itself has been read, and then as the count below it grows. Where a
/// link leads is another place and is not counted.
pub fn summary(
    path: &Path,
    go_on: &dyn Fn() -> bool,
    tell: &mut dyn FnMut(&Summary),
) -> Result<Summary, Trouble> {
    let began = Instant::now();
    let stop = AtomicBool::new(false);
    let look = |path: &Path| {
        read(path, &stop, |_| {
            if !go_on() || began.elapsed() > LONG {
                stop.store(true, Ordering::Relaxed)
            }
        })
        .map(|r| r.0)
    };
    let list = look(path)?;
    let mut all = Summary {
        newest: newest(&list),
        ..Default::default()
    };
    let mut left: Vec<PathBuf> = vec![];
    for i in 0..list.len() {
        match (list.is(i, HIDDEN), list.is(i, FOLDER)) {
            (true, _) => all.hidden += 1,
            (_, true) => all.folders += 1,
            _ => all.files += 1,
        }
    }
    let mut near = count(path, &list, &mut all, &mut left);
    all.whole = near && left.is_empty();
    tell(&all);
    let mut told = Instant::now();
    while let Some(next) = left.pop() {
        if stop.load(Ordering::Relaxed) || !go_on() || began.elapsed() > LONG {
            return Ok(all);
        }
        // One that may not be read is not counted, and stops nothing.
        if let Ok(list) = look(&next) {
            near &= count(&next, &list, &mut all, &mut left)
        }
        if told.elapsed() > TELL {
            told = Instant::now();
            tell(&all)
        }
    }
    all.whole = near && !stop.load(Ordering::Relaxed);
    Ok(all)
}
/// Add what a folder holds, and what of it is still to be looked into. False
/// where a folder lies in a cloud: to look into one would fetch its names.
fn count(path: &Path, list: &Listing, all: &mut Summary, left: &mut Vec<PathBuf>) -> bool {
    let mut near = true;
    for i in 0..list.len() {
        if !list.is(i, FOLDER) {
            all.below.0 += 1;
            all.below.1 += list.size(i)
        } else if list.is(i, AWAY) {
            near = false
        } else if !list.is(i, LINK) {
            left.push(path.join(list.part(i)))
        }
    }
    near
}
fn newest(list: &Listing) -> Vec<(OsString, i64, bool)> {
    let mut all: Vec<usize> = (0..list.len()).filter(|i| !list.is(*i, HIDDEN)).collect();
    let time = |i: &usize| std::cmp::Reverse(list.time(*i));
    if all.len() > NEWEST {
        all.select_nth_unstable_by_key(NEWEST - 1, time);
        all.truncate(NEWEST)
    }
    all.sort_by_key(time);
    let one = |i: usize| (list.part(i), list.time(i), list.is(i, FOLDER));
    all.into_iter().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_counted_with_all_that_lies_below_it() {
        let own = std::env::temp_dir().join(format!("sable-insides-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&own);
        std::fs::create_dir_all(own.join("a").join("b")).unwrap();
        for (name, n) in [("one.txt", 10), ("a\\two.txt", 200), ("a\\b\\three", 3000)] {
            std::fs::write(own.join(name), vec![7; n]).unwrap()
        }
        for i in 0..9 {
            std::fs::write(own.join(format!("many {i}")), []).unwrap()
        }
        let mut told = vec![];
        let all = summary(&own, &|| true, &mut |s| told.push(s.clone())).unwrap();
        assert_eq!((all.folders, all.files, all.hidden), (1, 10, 0));
        assert_eq!((all.below, all.whole), ((12, 3210), true));
        assert_eq!(all.newest.len(), NEWEST);
        assert!(all.newest.is_sorted_by_key(|n| std::cmp::Reverse(n.1)));
        // The folder itself is told of before what is below is counted.
        assert_eq!((told[0].below.0, told[0].whole), (10, false));
        // Whoever gives up gets what was found.
        let some = summary(&own, &|| false, &mut |_| ()).unwrap();
        assert!(!some.whole);
        std::fs::remove_dir_all(&own).unwrap();
        assert!(summary(&own, &|| true, &mut |_| ()).is_err())
    }
}
