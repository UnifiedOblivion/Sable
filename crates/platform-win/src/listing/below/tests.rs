use super::{super::tests::Scratch, *};
use crate::apart::{self, tests::junction};
use std::{fs, os::windows::fs::OpenOptionsExt};
use windows::{core::HSTRING, Win32::Storage::FileSystem::*};

fn is_plain(list: &Listing, i: usize) -> bool {
    !list.is(i, HIDDEN)
}
fn named(what: &'static [u8]) -> impl Fn(&Listing) -> Vec<bool> + Sync {
    move |list| {
        let holds = |i| list.name(i).windows(what.len()).any(|w| w == what);
        (0..list.len()).map(holds).collect()
    }
}
/// All that is found, by its path from the top, in the order of the paths.
fn found(top: &Path, what: &'static [u8]) -> (Vec<String>, Reached) {
    found_as(top, what, &is_plain)
}
fn found_as(
    top: &Path,
    what: &'static [u8],
    seen: &(dyn Fn(&Listing, usize) -> bool + Sync),
) -> (Vec<String>, Reached) {
    let of = Below {
        top,
        hands: 4,
        most: 1000,
        seen,
        wanted: &named(what),
    };
    let (list, reached) = below(&of, &AtomicBool::new(false), &mut |_, _| true).unwrap();
    (paths(top, &list), reached)
}
fn paths(top: &Path, list: &Listing) -> Vec<String> {
    let mut all: Vec<_> = (0..list.len()).map(|i| list.path_in(top, i)).collect();
    all.iter().for_each(|p| assert!(p.exists(), "{p:?}"));
    all.sort();
    let short = |p: PathBuf| p.strip_prefix(top).unwrap().display().to_string();
    all.into_iter().map(short).collect()
}
fn folder(dir: &Scratch, way: &str) -> PathBuf {
    let path = dir.join(way);
    fs::create_dir_all(&path).unwrap();
    path
}
fn mark(path: &Path, as_: FILE_FLAGS_AND_ATTRIBUTES) {
    unsafe { SetFileAttributesW(&HSTRING::from(path), as_) }.unwrap()
}

#[test]
fn all_that_lies_below_is_found_and_each_by_its_own_path() {
    let dir = Scratch::new("below");
    for way in ["a", r"a\ä b", r"a\ä b\🦫", "b"] {
        folder(&dir, way);
        dir.file(&format!(r"{way}\same.txt"), 1);
    }
    dir.file("same.txt", 1);
    dir.file("other.txt", 1);
    folder(&dir, "the same");
    let (all, reached) = found(&dir, b"same");
    assert_eq!(
        all,
        [
            r"a\same.txt",
            r"a\ä b\same.txt",
            r"a\ä b\🦫\same.txt",
            r"b\same.txt",
            "same.txt",
            "the same"
        ]
    );
    let whole = Reached {
        folders: 6,
        ..Default::default()
    };
    assert_eq!(reached, whole);
    // A drive's root has a backslash of its own, and a path may be written in
    // other capitals than the drive has them.
    let written = PathBuf::from(dir.to_string_lossy().to_uppercase());
    assert_eq!(found(&written, b"same").0.len(), 6);
    let gone = found_in(&dir.join("not there"));
    assert_eq!(gone, Err(Trouble::Gone(dir.to_path_buf())))
}
fn found_in(top: &Path) -> std::result::Result<Reached, Trouble> {
    let of = Below {
        top,
        hands: 2,
        most: 9,
        seen: &is_plain,
        wanted: &named(b"x"),
    };
    below(&of, &AtomicBool::new(false), &mut |_, _| true).map(|f| f.1)
}
/// A link to the folder above it would be a circle, one to its neighbour the
/// same files twice, and one to a drive that is left alone the end of it.
#[test]
fn nothing_that_leads_elsewhere_is_entered() {
    let dir = Scratch::new("below-links");
    let real = folder(&dir, "real");
    dir.file(r"real\same.txt", 1);
    junction(&dir.join("same circle"), &dir);
    junction(&dir.join("same twice"), &real);
    let apart = PathBuf::from(format!(r"{}:\some", apart::always()[0]));
    junction(&dir.join("same apart"), &apart);
    let (list, reached) = {
        let of = Below {
            top: &dir,
            hands: 4,
            most: 1000,
            seen: &is_plain,
            wanted: &named(b"same"),
        };
        below(&of, &AtomicBool::new(false), &mut |_, _| true).unwrap()
    };
    let mut names: Vec<_> = (0..list.len()).map(|i| list.shown(i)).collect();
    names.sort();
    // The links have the word in their names, and are found by them.
    assert_eq!(
        names,
        ["same apart", "same circle", "same twice", "same.txt"]
    );
    assert_eq!((reached.folders, reached.shut, reached.away), (2, 0, 0));
    // Through a link that somebody has opened all is found below it.
    let (all, reached) = found(&dir.join("same twice"), b"same");
    assert_eq!((all, reached.folders), (vec!["same.txt".to_owned()], 1));
    // One that has become a link since its folder was read.
    let name = open_named(&dir).unwrap().1;
    let below = |way: &str| {
        let real: Vec<u16> = name
            .iter()
            .copied()
            .chain(format!(r"\{way}").encode_utf16())
            .collect();
        open_below(&dir.join(way), Some(&real)).map(|open| open.is_some())
    };
    folder(&dir, r"real\deep");
    assert_eq!(below(r"real\deep"), Ok(true));
    assert_eq!(below("same twice"), Ok(false));
    assert_eq!(below("same apart"), Ok(false));
    // The same one step above it.
    assert_eq!(below(r"same twice\deep"), Ok(false));
    // Where the drive has no name for it, each link on the way is read first.
    let way = dir.join(r"same apart\deep");
    assert!(matches!(open_below(&way, None), Err(Trouble::KeptOut)))
}
#[test]
fn a_hidden_folder_is_entered_only_where_hidden_files_are_shown() {
    let dir = Scratch::new("below-hidden");
    folder(&dir, r"inner\more");
    dir.file(r"inner\same.txt", 1);
    dir.file(r"inner\more\same.txt", 1);
    mark(&dir.join("inner"), FILE_ATTRIBUTE_HIDDEN);
    assert_eq!(found(&dir, b"same").0, [""; 0]);
    let (all, _) = found_as(&dir, b"same", &|_, _| true);
    assert_eq!(all, [r"inner\more\same.txt", r"inner\same.txt"])
}
/// Windows has the same mark for a file on a tape as for one in a cloud.
#[test]
fn a_folder_in_a_cloud_is_counted_and_not_entered() {
    let dir = Scratch::new("below-cloud");
    let cloud = folder(&dir, "the same cloud");
    dir.file(r"the same cloud\same.txt", 1);
    dir.file("same.txt", 1);
    mark(&cloud, FILE_ATTRIBUTE_OFFLINE);
    let (all, reached) = found(&dir, b"same");
    assert_eq!(all, ["same.txt", "the same cloud"]);
    assert_eq!((reached.folders, reached.shut, reached.away), (1, 0, 1));
    // It went there after the folder above it was read.
    assert!(open_below(&cloud, None).unwrap().is_none());
    mark(&cloud, FILE_ATTRIBUTE_NORMAL)
}
#[test]
fn a_folder_that_cannot_be_opened_is_counted_and_stops_nothing() {
    let dir = Scratch::new("below-shut");
    let shut = folder(&dir, "a shut");
    for way in ["a shut", "b"] {
        folder(&dir, way);
        dir.file(&format!(r"{way}\same.txt"), 1);
    }
    // Somebody has it to themselves.
    let mut alone = fs::OpenOptions::new();
    let alone = alone.read(true).share_mode(0).custom_flags(0x0200_0000);
    let alone = alone.open(&shut).unwrap();
    let (all, reached) = found(&dir, b"same");
    assert_eq!(all, [r"b\same.txt"]);
    assert_eq!((reached.folders, reached.shut), (2, 1));
    drop(alone);
    assert_eq!(found(&dir, b"same").1.shut, 0)
}
#[test]
fn what_is_found_is_told_while_it_goes_on_and_keeps_its_place() {
    let dir = Scratch::new("below-parts");
    for i in 0..60 {
        folder(&dir, &format!("f{i}"));
        dir.file(&format!(r"f{i}\same.txt"), 1);
    }
    let of = Below {
        top: &dir,
        hands: 2,
        most: 1000,
        seen: &is_plain,
        wanted: &named(b"same"),
    };
    let mut told: Vec<Vec<PathBuf>> = vec![];
    let mut turn = 0;
    let all = |list: &Listing| -> Vec<PathBuf> {
        (0..list.len()).map(|i| list.path_in(&dir, i)).collect()
    };
    let (list, reached) = below(&of, &AtomicBool::new(false), &mut |list, _| {
        turn += 1;
        told.push(all(list));
        // What is not taken is told again.
        turn % 3 == 0
    })
    .unwrap();
    let end = all(&list);
    assert_eq!((end.len(), reached.full), (60, false));
    assert!(!told.is_empty());
    for part in told {
        assert_eq!(part[..], end[..part.len()])
    }
}
#[test]
fn no_more_is_found_than_is_allowed_and_that_is_said() {
    let dir = Scratch::new("below-most");
    for i in 0..30 {
        folder(&dir, &format!("f{i}"));
        dir.file(&format!(r"f{i}\same.txt"), 1);
    }
    let find = |most| {
        let of = Below {
            top: &dir,
            hands: 4,
            most,
            seen: &is_plain,
            wanted: &named(b"same"),
        };
        let (list, reached) = below(&of, &AtomicBool::new(false), &mut |_, _| true).unwrap();
        (paths(&dir, &list).len(), reached.full)
    };
    assert_eq!(find(12), (12, true));
    assert_eq!(find(30), (30, false));
    assert_eq!(find(29), (29, true))
}
/// After it is ended nothing of it is left: the folders it was in can be
/// renamed and deleted at once, and no hand is there any more.
#[test]
fn it_ends_when_it_is_told_to() {
    let dir = Scratch::new("below-stop");
    for i in 0..40 {
        let way = format!(r"f{i}\g\h");
        folder(&dir, &way);
        dir.file(&format!(r"{way}\same.txt"), 1);
    }
    let stop = AtomicBool::new(false);
    let hands = AtomicU32::new(0);
    let wanted = |list: &Listing| {
        // In the middle of it, by one of the hands.
        if hands.fetch_add(1, Ordering::Relaxed) == 20 {
            stop.store(true, Ordering::Relaxed)
        }
        vec![true; list.len()]
    };
    let of = Below {
        top: &dir,
        hands: 4,
        most: 1000,
        seen: &is_plain,
        wanted: &wanted,
    };
    let (_, reached) = below(&of, &stop, &mut |_, _| true).unwrap();
    // The four that were at it, and none after them.
    assert!(reached.folders <= 24, "{reached:?}");
    let other = dir.with_extension("gone");
    fs::rename(&*dir, &other).unwrap();
    fs::remove_dir_all(&other).unwrap();
    // Told before it began, it opens nothing below the top.
    fs::create_dir(&*dir).unwrap();
    let of = Below {
        wanted: &|_: &Listing| panic!("a folder was read"),
        ..of
    };
    let (list, reached) = below(&of, &stop, &mut |_, _| true).unwrap();
    assert!(list.is_empty() && reached == Reached::default())
}
/// One that waits for a drive that does not answer is called back. A pipe
/// stands in for the drive: nobody writes into it.
#[test]
fn a_hand_that_waits_for_its_drive_is_called_back() {
    use std::io::Read;
    let dir = Scratch::new("below-waits");
    dir.file("same.txt", 1);
    let (mut quiet, _writes) = std::io::pipe().unwrap();
    let waits = Mutex::new(&mut quiet);
    let stop = AtomicBool::new(false);
    let wanted = |list: &Listing| {
        stop.store(true, Ordering::Relaxed);
        let ended = waits.lock().unwrap().read(&mut [0]);
        assert!(ended.is_err());
        vec![false; list.len()]
    };
    let of = Below {
        top: &dir,
        hands: 1,
        most: 9,
        seen: &is_plain,
        wanted: &wanted,
    };
    let (list, _) = below(&of, &stop, &mut |_, _| true).unwrap();
    assert!(list.is_empty())
}
