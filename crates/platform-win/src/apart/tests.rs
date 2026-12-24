//! None of these looks at the real `D:`, nor whether there is one.
use super::*;
use crate::{agents::unique, files, listing, preferences::Preferences, recycle};
use std::{os::windows::fs::OpenOptionsExt, sync::atomic::AtomicBool};

struct Data(PathBuf);
impl Data {
    fn new(name: &str) -> Self {
        let id = unique().unwrap();
        // One more folder, so that the older profile beside it is a test's own.
        let dir = std::env::temp_dir().join(format!("sable-apart-{name}-{id}"));
        fs::create_dir_all(dir.join("Sable")).unwrap();
        Self(dir)
    }
    fn data(&self) -> PathBuf {
        self.0.join("Sable")
    }
    fn put(&self, name: &str, text: &str) {
        let at = self.0.join(name);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap()
    }
    fn list(&self) -> (Vec<String>, bool) {
        let list = list_in(&self.data());
        (list.drives.iter().map(Entry::key).collect(), list.known)
    }
}
impl Drop for Data {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
const STICK: (u128, u64) = (0x2a, 7);
fn stick() -> Entry {
    Entry::new(written(STICK), Some('E'), "Stick (E:)".into())
}
fn keys(all: &[&str]) -> Vec<String> {
    all.iter().map(|k| k.to_string()).collect()
}

/// Nothing changes for whoever has Sable already, and a new one begins with
/// nothing. Which it is stays written down.
#[test]
fn a_profile_of_0_8_begins_with_d_and_a_new_one_with_nothing() {
    for old in [
        "Sable/state.json",
        "Sable/state.backup.json",
        "ObsidianShell/state.json",
    ] {
        let data = Data::new("old");
        data.put(old, "{}");
        assert_eq!(data.list(), (keys(&["D:"]), true), "{old}");
        write_first(&data.data()).unwrap();
        // Its settings can go, and what the list says holds.
        fs::remove_file(data.0.join(old)).unwrap();
        assert_eq!(data.list(), (keys(&["D:"]), true), "{old}")
    }
    let new = Data::new("new");
    assert_eq!(new.list(), (vec![], true));
    write_first(&new.data()).unwrap();
    // The first settings are saved a moment later. That makes it no older.
    new.put("Sable/state.json", "{}");
    write_first(&new.data()).unwrap();
    assert_eq!(new.list(), (vec![], true));
    // What the user has made is not begun anew.
    keep(&new.data(), vec![stick()]).unwrap();
    write_first(&new.data()).unwrap();
    assert_eq!(new.list(), (vec![written(STICK)], true))
}
/// An empty list and one that nobody can read are not the same.
#[test]
fn a_list_that_cannot_be_read_counts_as_d_and_what_it_named_last() {
    let data = Data::new("damaged");
    keep(&data.data(), vec![stick()]).unwrap();
    let last = (keys(&["D:", &written(STICK)]), false);
    data.put("Sable/left-alone.json", "{\"drives\":[{\"id\"");
    assert_eq!(data.list(), last);
    data.put("Sable/left-alone.json", "[]");
    assert_eq!(data.list(), last);
    // Somebody has taken it away, but not its copy.
    fs::remove_file(data.data().join(FILE)).unwrap();
    assert_eq!(data.list(), last);
    data.put("Sable/left-alone.backup.json", "");
    data.put("Sable/left-alone.json", "");
    assert_eq!(data.list(), (keys(&["D:"]), false));
    // It is made again, and what could not be read is kept beside it.
    keep(&data.data(), vec![]).unwrap();
    assert_eq!(data.list(), (vec![], true));
    let aside = fs::read_dir(data.data()).unwrap().flatten();
    let aside = aside.filter(|f| f.file_name().to_string_lossy().contains("damaged"));
    assert_eq!(aside.count(), 1)
}
/// An update, and the way back: neither loses what the other knows.
#[test]
fn what_a_newer_sable_wrote_stays() {
    let data = Data::new("newer");
    let text = r#"{"drives":[{"letter":"G","only":"writing"},{"folder":"x"}],"later":[1]}"#;
    data.put("Sable/left-alone.json", text);
    let mut list = list_in(&data.data());
    assert!(list.known && list.drives.len() == 2);
    list.drives.push(stick());
    keep(&data.data(), list.drives).unwrap();
    let text = fs::read(data.data().join(FILE)).unwrap();
    let now: serde_json::Value = serde_json::from_slice(&text).unwrap();
    assert_eq!(now["later"], serde_json::json!([1]));
    assert_eq!(now["drives"][0]["only"], "writing");
    assert_eq!(now["drives"][1]["folder"], "x");
    assert_eq!(now["drives"][2]["name"], "Stick (E:)");
    assert_eq!(fs::read(data.data().join(COPY)).unwrap(), text)
}
/// The whole of the rule, without the letter that is still in the code.
#[test]
fn a_drive_goes_by_its_number_and_an_old_one_by_its_letter() {
    let there = bit('C') | bit('D') | bit('E') | bit('F');
    let numbers = |of: &'static [(char, u128)]| {
        move |letter: char| {
            assert!(letter != 'D', "it was asked");
            of.iter().find(|n| n.0 == letter).map(|n| n.1)
        }
    };
    let left = |list: &[Entry], of: &'static [(char, u128)]| {
        let mask = mask(list, (0, bit('C')), there, numbers(of));
        letters(mask).collect::<String>()
    };
    let d = Entry::only(OLD);
    // A new profile. Not even D is anything special, and nobody is asked.
    let nobody = |_| -> Option<u128> { panic!("it was asked") };
    assert_eq!(mask(&[], (0, 0), there, nobody), 0);
    assert_eq!(
        mask(std::slice::from_ref(&d), (0, 0), there, nobody),
        bit('D')
    );
    // The stick, under the letter it had, under another one, and not there.
    let list = [d, stick()];
    assert_eq!(left(&list, &[('C', 1), ('E', 0x2a), ('F', 3)]), "DE");
    assert_eq!(left(&list, &[('C', 1), ('E', 2), ('F', 0x2a)]), "DF");
    assert_eq!(left(&list, &[('C', 1), ('E', 2), ('F', 3)]), "D");
    // Its letter, on a drive that does not say which it is.
    assert_eq!(left(&list, &[('C', 1), ('F', 3)]), "DE");
    // The list is on this one, so it cannot be meant.
    assert_eq!(left(&list, &[('C', 0x2a), ('E', 2), ('F', 3)]), "D");
    // A share has no number of Windows', only one of its own.
    let share = Entry::new(written((0, 9)), Some('F'), String::new());
    assert_eq!(left(std::slice::from_ref(&share), &[]), "F");
    assert_eq!(
        share.key(),
        "00000000000000000000000000000000-0000000000000009"
    );
    assert!(meant("0-0").is_none() && meant("x").is_none() && meant("D:").is_none());
    assert_eq!(meant(&written(STICK)), Some(STICK))
}
#[test]
fn a_text_that_names_such_a_drive_is_found() {
    for text in [
        r"D:\x",
        "d:",
        "D:x.exe",
        r#"--open "D:\file""#,
        "--root=d:/x",
        r"tooD:\x",
        "file:///D:/x",
        r"\\?\D:\x",
    ] {
        assert!(is_named_in(text) && is_always_named_in(text), "{text}")
    }
    for text in ["", "D", "abcd://web", "add:one", r"C:\D\x", "D :", "ö:"] {
        assert!(!is_named_in(text) && !is_always_named_in(text), "{text}")
    }
    let wide: Vec<u8> = "xd:\\y".encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert!(is_named_in_bytes(&wide));
    // It can begin at any byte of what Windows wrote.
    assert!(is_named_in_bytes(&[&[7], &wide[..]].concat()));
    assert!(is_named_in_bytes(br"..D:/y") && !is_named_in_bytes(b"abcd://y"));
    assert!(!is_named_in_bytes(&wide[..6]))
}
/// All the ways into Sable, with a letter that no drive has. The only test
/// that changes what this process goes by, and it ends with nothing listed.
#[test]
fn nothing_leads_to_a_drive_in_the_list_and_each_process_hears_of_it() {
    let free: Vec<char> = letters(!there()).filter(|l| *l > 'E').collect();
    let [.., other, letter] = free[..] else {
        return println!("Every letter has a drive.");
    };
    let data = Data::new("all");
    let (root, inside) = (format!(r"{letter}:\"), format!(r"{letter}:\some\a.txt"));
    let (root, inside) = (Path::new(&root), Path::new(&inside));
    let elsewhere = PathBuf::from(format!(r"{other}:\some\a.txt"));
    let volume = Path::new(r"\\?\Volume{00000000-0000-0000-0000-00000000002a}\x");
    let trouble = |path: &Path| listing::read(path, &AtomicBool::new(false), |_| ()).map(|_| ());
    let ways = |apart: bool| {
        let says = format!("left alone: {apart}");
        assert_eq!(is(letter), apart, "{says}");
        assert_eq!(is(letter.to_ascii_lowercase()), apart, "{says}");
        assert_eq!(now().contains(&letter), apart, "{says}");
        for form in [
            root.to_owned(),
            inside.to_owned(),
            format!(r"\\?\{letter}:\x").into(),
            format!(r"\\.\{letter}:").into(),
            format!("{letter}:/x").into(),
        ] {
            assert_eq!(holds(&form), apart, "{form:?} {says}");
            assert_eq!(listing::kept_out(&form), apart, "{form:?} {says}")
        }
        assert_eq!(holds(volume), apart);
        // The file index, the Shelf, the wallpaper, the captures, the Dock.
        assert_eq!(files::allowed(inside), !apart);
        assert!(files::whole(inside));
        // Its space and its bin.
        assert_eq!(files::drive_root(root), !apart);
        assert_eq!(recycle::offered(&[inside.to_owned()]), !apart);
        // Folders.
        let kept_out = trouble(root) == Err(listing::Trouble::KeptOut);
        assert_eq!(kept_out, apart, "{says}");
        let typed = listing::follow_typed(&inside.to_string_lossy(), &data.0);
        let kept_out = typed == listing::Typed::Trouble(listing::Trouble::KeptOut);
        assert_eq!(kept_out, apart, "{says}");
        // What is started, and what the taskbar has pinned.
        assert_eq!(is_named_in(&format!("--file {}", inside.display())), apart);
        let bytes = inside.to_string_lossy().into_owned().into_bytes();
        assert_eq!(is_named_in_bytes(&bytes), apart);
        // Folders to search are kept, and not searched.
        let state = serde_json::json!({"search_scope":"Deep","search_roots":[inside, &elsewhere]});
        let prefs = Preferences::restore(&serde_json::to_vec(&state).unwrap());
        assert_eq!(prefs.search_roots.len(), 2, "{says}");
        assert_eq!(files::roots(&prefs).len(), 2 - usize::from(apart), "{says}")
    };
    let only = Entry::new(String::new(), Some(letter), String::new());
    let both = vec![only, Entry::new(written(STICK), None, String::new())];
    begin(&data.data());
    ways(false);
    keep(&data.data(), both.clone()).unwrap();
    ways(true);
    assert!(!is(other));

    // Another process empties it, and nobody says so here.
    let text = fs::read(data.data().join(FILE)).unwrap();
    let write = |bytes: &[u8]| {
        fs::write(data.data().join(COPY), bytes).unwrap();
        fs::write(data.data().join(FILE), bytes).unwrap()
    };
    let soon = || std::thread::sleep(Duration::from_millis(SOON + 50));
    write(br#"{"drives":[]}"#);
    soon();
    ways(false);
    // It puts the drives back. The file is held just then, and nothing
    // changes until it can be read.
    write(&text);
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(data.data().join(FILE))
        .unwrap();
    soon();
    ways(false);
    drop(held);
    soon();
    ways(true);
    // Damaged with its copy while this runs: what was read before holds.
    write(b"?");
    soon();
    ways(true);
    assert!(!list_in(&data.data()).known);
    assert_eq!(always(), ['D']);
    keep(&data.data(), vec![]).unwrap();
    ways(false);
    // What it costs, for it is asked with every path.
    let time = |what: &str| {
        let begun = std::time::Instant::now();
        let mut any = false;
        for _ in 0..100_000 {
            any |= std::hint::black_box(files::allowed(std::hint::black_box(inside)));
        }
        let each = begun.elapsed().as_secs_f64() * 1e9 / 1e5;
        println!("{what}: {each:.0} ns a path ({any})");
        each
    };
    time("nothing listed");
    keep(&data.data(), both).unwrap();
    assert!(time("one listed by its number") < 20_000.);
    keep(&data.data(), vec![]).unwrap()
}
/// Windows says which drive a letter stands for without asking the drive.
#[test]
fn a_real_drive_is_known_by_its_number() {
    let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
    let letter = letter_of(&windows).unwrap();
    let root = PathBuf::from(format!(r"{letter}:\"));
    let numbers = listing::numbers(&root).unwrap();
    assert_eq!(given_to(letter), Some(numbers.0));
    let drive = Entry::new(written(numbers), None, String::new());
    assert_eq!(drive.at(), Some(letter));
    let same = |l: char| given_to(l) == Some(numbers.0);
    let mask = mask(&[drive], (fixed(), 0), there(), given_to);
    assert_eq!(mask & !fixed(), bit(letter));
    assert!(same(letter) && stick().at().is_none())
}
