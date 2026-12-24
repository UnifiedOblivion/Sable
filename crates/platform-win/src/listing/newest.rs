//! What came last into a folder. It is read to its end, but only so many names
//! of it are ever kept, so a folder with a hundred thousand files costs a
//! moment and no memory.
use super::{entries::*, read::*};
use std::{
    cmp::Reverse,
    collections::BinaryHeap,
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

/// One file or folder of those that came last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Newest {
    pub name: OsString,
    /// When it was written or came here, whichever was later: a photo that is
    /// copied here today is new here, however old it is.
    pub time: i64,
    pub size: u64,
    /// The marks of a [`Listing`]: [`FOLDER`], [`AWAY`] and the others.
    pub flags: u8,
}
impl Newest {
    pub fn is(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }
}
/// What a folder holds, without what is not to be seen of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Latest {
    pub folders: usize,
    pub files: usize,
    /// The newest first.
    pub newest: Vec<Newest>,
    pub at: Option<Whereabouts>,
}

/// Look for the `most` that came last, among those with marks that are `seen`.
/// `stop` ends it early, with what was found until then.
pub fn newest(
    path: &Path,
    most: usize,
    seen: &dyn Fn(u8) -> bool,
    stop: &AtomicBool,
) -> std::result::Result<Latest, Trouble> {
    let folder = open(path)?;
    let mut all = Latest {
        at: whereabouts(&folder),
        ..Default::default()
    };
    // The oldest of those that are kept is on top, and goes when a newer one
    // comes. Of two that came at once the one first in the folder stays.
    type Kept = (i64, Reverse<usize>, Vec<u16>, u64, u8);
    let mut kept: BinaryHeap<Reverse<Kept>> = BinaryHeap::new();
    let mut nth = 0usize;
    each(
        path,
        &folder,
        None,
        &mut |name, found| {
            let flags = found.flags();
            if !seen(flags) {
                return;
            }
            if flags & FOLDER != 0 {
                all.folders += 1
            } else {
                all.files += 1
            }
            nth += 1;
            let time = found.time.max(found.born);
            let oldest = kept.peek().map(|Reverse((time, ..))| *time);
            if most == 0 || kept.len() == most && oldest.is_some_and(|t| t >= time) {
                return;
            }
            kept.push(Reverse((
                time,
                Reverse(nth),
                name.to_vec(),
                found.size,
                flags,
            )));
            if kept.len() > most {
                kept.pop();
            }
        },
        &mut || !stop.load(Ordering::Relaxed),
    )?;
    let sorted = kept.into_sorted_vec().into_iter();
    all.newest = sorted
        .map(|Reverse((time, _, name, size, flags))| Newest {
            name: OsString::from_wide(&name),
            time,
            size: if flags & FOLDER != 0 { 0 } else { size },
            flags,
        })
        .collect();
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::{
        super::{tests::Scratch, *},
        *,
    };
    use std::time::{Duration, SystemTime};

    const PLAIN: &dyn Fn(u8) -> bool = &|marks| marks & HIDDEN == 0;
    fn all(path: &Path, most: usize) -> std::result::Result<Latest, Trouble> {
        newest(path, most, PLAIN, &AtomicBool::new(false))
    }
    fn names(of: &Latest) -> Vec<String> {
        let name = |n: &Newest| n.name.to_string_lossy().into_owned();
        of.newest.iter().map(name).collect()
    }
    /// Windows gives a new file the present time, so those of this test are
    /// written in the years to come.
    fn dated(path: &Path, days: u64) {
        let time = SystemTime::now() + Duration::from_secs(days * 86_400);
        let mut how = std::fs::OpenOptions::new();
        let file = how.write(true).open(path).unwrap();
        file.set_modified(time).unwrap()
    }
    #[test]
    fn the_newest_come_first_and_the_hidden_not_at_all() {
        use std::os::windows::process::CommandExt;
        let dir = Scratch::new("newest");
        // Out of order, and more than one buffer holds.
        for i in 0..1200u64 {
            let file = dir.file(&format!("a file with quite a long name {i}.dat"), 5);
            dated(&file, 1 + i * 7919 % 1200)
        }
        dated(&dir.file("🦫 日本.md", 3), 5000);
        let hidden = dir.file("hidden.txt", 3);
        dated(&hidden, 6000);
        let made = std::process::Command::new("attrib")
            .arg("+h")
            .arg(&hidden)
            .creation_flags(0x0800_0000)
            .status();
        assert!(made.unwrap().success());
        std::fs::create_dir(dir.join("inner")).unwrap();
        let found = all(&dir, 5).unwrap();
        assert_eq!((found.folders, found.files), (1, 1201));
        assert_eq!(names(&found)[0], "🦫 日本.md");
        assert!(found.newest.is_sorted_by_key(|n| Reverse(n.time)));
        // The same as whoever keeps all of them would say.
        let (list, _) = read(&dir, &AtomicBool::new(false), |_| ()).unwrap();
        let mut every: Vec<usize> = (0..list.len()).filter(|i| !list.is(*i, HIDDEN)).collect();
        every.sort_by_key(|i| Reverse(list.time(*i)));
        let every: Vec<String> = every[..5].iter().map(|i| list.shown(*i).into()).collect();
        assert_eq!(names(&found), every);
        let with = newest(&dir, 1, &|_| true, &AtomicBool::new(false)).unwrap();
        assert_eq!((&*names(&with)[0], with.files), ("hidden.txt", 1202));
        assert!(all(&dir, 0).unwrap().newest.is_empty());
        assert_eq!(all(&dir, 5000).unwrap().newest.len(), 1202)
    }
    /// An old file that is brought here today is new here.
    #[test]
    fn a_file_is_as_new_as_its_coming() {
        let dir = Scratch::new("came");
        let old = dir.file("a photo of years ago.jpg", 9);
        let mut how = std::fs::OpenOptions::new();
        let file = how.write(true).open(&old).unwrap();
        let then = SystemTime::now() - Duration::from_secs(9 * 365 * 86_400);
        file.set_modified(then).unwrap();
        drop(file);
        let found = all(&dir, 3).unwrap();
        let day = 86_400 * 10_000_000;
        assert!((now_ticks() - found.newest[0].time).abs() < day)
    }
    #[test]
    fn a_folder_that_cannot_be_read_says_why() {
        let dir = Scratch::new("why");
        let file = dir.file("file.txt", 1);
        assert_eq!(all(&file, 3), Err(Trouble::NotFolder));
        assert_eq!(all(&dir.join("gone"), 3), Err(Trouble::Gone(dir.0.clone())));
        assert_eq!(all(Path::new(r"D:\some"), 3), Err(Trouble::KeptOut));
        assert_eq!(all(&dir, 3).map(|l| l.files), Ok(1));
        // Whoever gives up is not kept waiting.
        let some = newest(&dir, 3, PLAIN, &AtomicBool::new(true)).unwrap();
        assert!(some.files <= 1)
    }
}
