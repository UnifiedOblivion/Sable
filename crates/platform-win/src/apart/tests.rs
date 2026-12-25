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
/// The settings can be lost, and the rest of the folder still be there.
#[test]
fn what_an_older_sable_has_left_tells_of_it() {
    for name in LEFT {
        let data = Data::new("left");
        data.put(&format!("Sable/{name}"), "{}");
        assert_eq!(data.list(), (keys(&["D:"]), true), "{name}")
    }
    // What is there on the first day of a new one.
    let data = Data::new("first day");
    data.put("Sable/files.json", "{}");
    assert_eq!(data.list(), (vec![], true))
}
/// A drive has a second letter, or a folder of it one, or no letter at all.
/// The answers are those that Windows gives. No letter is made for this.
#[test]
fn every_name_of_a_listed_drive_is_one_of_it() {
    let stands = |name: &str| -> Option<String> {
        let to = match name {
            "C:" => r"\Device\HarddiskVolume3",
            "E:" | "K:" | "Volume{2a}" => r"\Device\HarddiskVolume7",
            "F:" => r"\??\E:\",
            "G:" => r"\??\F:\some folder",
            "H:" => r"\??\C:\some folder",
            "I:" => r"\??\Volume{2a}\some folder",
            "J:" => r"\Device\LanmanRedirector\;J:000\server\share",
            "L:" => r"\??\UNC\server\share",
            _ => return None,
        };
        Some(to.into())
    };
    let there = letters(u32::MAX).filter(|l| stands(&format!("{l}:")).is_some());
    let there = there.fold(0, |all, l| all | bit(l));
    let all = |mask: u32| letters(with_others(mask, there, &stands)).collect::<String>();
    assert_eq!(all(bit('E')), "EFGIK");
    assert_eq!(all(bit('K')), "EFGIK");
    // Whoever lists the letter of a folder means the folder, not its drive.
    assert_eq!(all(bit('G')), "G");
    assert_eq!(all(bit('C')), "CH");
    assert_eq!(all(bit('J')), "J");
    assert_eq!(all(0), "");
    let by_number = stands("Volume{2a}").unwrap();
    assert!(is_one_of(&by_number, bit('E'), &stands));
    assert!(!is_one_of(&by_number, bit('C') | bit('G'), &stands));
    // The names that Windows really has.
    let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
    let letter = letter_of(&windows).unwrap();
    let mut name = [0u16; 64];
    let root = HSTRING::from(format!(r"{letter}:\"));
    unsafe { GetVolumeNameForVolumeMountPointW(&root, &mut name) }.unwrap();
    let name = String::from_utf16_lossy(&name);
    let name = name.trim_matches(['\\', '?', '\0']);
    assert_eq!(stands_for(name), stands_for(&format!("{letter}:")));
    assert!(is_one_of(
        &stands_for(name).unwrap(),
        bit(letter),
        &stands_for
    ))
}
/// A junction, also to a place that is not there.
pub(crate) fn junction(at: &Path, to: &Path) {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::{
        Foundation::HANDLE,
        System::{Ioctl::FSCTL_SET_REPARSE_POINT, IO::DeviceIoControl},
    };
    fs::create_dir(at).unwrap();
    let units = |text: String| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let real = units(format!(r"\??\{}", to.display()));
    let shown = units(to.display().to_string());
    let (r, s) = (real.len() * 2, shown.len() * 2);
    let mut data = 0xa000_0003u32.to_le_bytes().to_vec();
    for n in [8 + r + s, 0, 0, r - 2, r, s - 2] {
        data.extend((n as u16).to_le_bytes())
    }
    data.extend(real.iter().chain(&shown).flat_map(|u| u.to_le_bytes()));
    let mut how = fs::OpenOptions::new();
    let how = how.write(true).custom_flags(0x0200_0000 | 0x0020_0000);
    let link = how.open(at).unwrap();
    let (link, len) = (HANDLE(link.as_raw_handle()), data.len() as u32);
    let from = Some(data.as_ptr().cast());
    unsafe {
        DeviceIoControl(
            link,
            FSCTL_SET_REPARSE_POINT,
            from,
            len,
            None,
            0,
            None,
            None,
        )
    }
    .unwrap()
}
/// Shortcuts and links on a good drive that lead to this one.
struct Leads {
    /// Whose icons Windows would take from there.
    icons: Vec<PathBuf>,
    link: PathBuf,
    /// The same, to a drive that nobody has listed.
    good: Vec<PathBuf>,
}
impl Leads {
    fn new(dir: &Path, letter: char) -> Self {
        use windows::{
            core::Interface,
            Win32::{System::Com::*, UI::Shell::*},
        };
        let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let program = windows.join("explorer.exe");
        let there = |name: &str| PathBuf::from(format!(r"{letter}:\some\{name}"));
        let shortcut = |name: &str, to: &Path, icon: Option<&str>| unsafe {
            let at = dir.join(name);
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.SetPath(&HSTRING::from(to)).unwrap();
            if let Some(icon) = icon {
                link.SetIconLocation(&HSTRING::from(icon), 0).unwrap()
            }
            let file: IPersistFile = link.cast().unwrap();
            file.Save(&HSTRING::from(at.as_path()), true).unwrap();
            at
        };
        let link = dir.join("link");
        junction(&link, &there(""));
        let own = dir.join("own look");
        fs::create_dir(&own).unwrap();
        let look = |icon: &str| format!("[.ShellClassInfo]\r\nIconResource={icon},0\r\n");
        fs::write(
            own.join("desktop.ini"),
            look(&there("a.ico").to_string_lossy()),
        )
        .unwrap();
        let web = |name: &str, icon: &str| {
            let text = format!("[InternetShortcut]\r\nURL=https://a.b/\r\nIconFile={icon}\r\n");
            fs::write(dir.join(name), text).unwrap();
            dir.join(name)
        };
        let good_icon = program.to_string_lossy();
        // A link that leads round, and one that leads to a good folder.
        let (round, fine) = (dir.join("round"), dir.join("fine"));
        junction(&round, &round);
        assert!(listing::out_of_reach(&round));
        let real = dir.join("real");
        fs::create_dir(&real).unwrap();
        fs::copy(windows.join(r"System32\where.exe"), real.join("a.exe")).unwrap();
        junction(&fine, &real);
        Self {
            icons: vec![
                shortcut("to it.lnk", &there("a.exe"), None),
                shortcut(
                    "icon.lnk",
                    &program,
                    Some(&there("a.ico").to_string_lossy()),
                ),
                shortcut("behind.lnk", &link.join("a.exe"), None),
                web("web.url", &there("a.ico").to_string_lossy()),
                own,
                link.clone(),
                there("a.exe"),
            ],
            link,
            good: vec![
                shortcut("good.lnk", &program, None),
                shortcut("env.lnk", &program, Some(r"%SystemRoot%\explorer.exe")),
                shortcut("fine.lnk", &fine.join("a.exe"), None),
                web("good.url", &good_icon),
                fine,
                program,
            ],
        }
    }
    fn check(&self, apart: bool) {
        for path in &self.icons {
            assert_eq!(listing::is_icon_apart(path), apart, "{path:?}");
            if apart {
                assert!(listing::own_icon(path, 32).is_none(), "{path:?}");
                assert!(crate::icons::extract(&path.to_string_lossy()).is_none())
            }
        }
        for path in &self.good {
            assert!(!listing::is_icon_apart(path), "{path:?}");
            assert!(!listing::out_of_reach(path), "{path:?}")
        }
        assert!(listing::own_icon(&self.good[0], 32).is_some());
        for way in [self.link.clone(), self.link.join(r"a\b.txt")] {
            assert_eq!(listing::out_of_reach(&way), apart, "{way:?}");
            assert!(!apart || !listing::is_folder(&way))
        }
        let says = listing::read(&self.link, &AtomicBool::new(false), |_| ()).map(|_| ());
        assert_eq!(says == Err(listing::Trouble::KeptOut), apart, "{says:?}")
    }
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
    let _apartment = crate::Apartment::enter();
    let leads = Leads::new(&data.0, letter);
    ways(false);
    leads.check(false);
    keep(&data.data(), both.clone()).unwrap();
    ways(true);
    leads.check(true);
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
    // The list is on this drive, so it cannot be meant, in no form of a path.
    let own = letter_of(&data.0).unwrap();
    let guid = given_to(own).unwrap();
    keep(
        &data.data(),
        vec![Entry::new(written((guid, 1)), None, String::new())],
    )
    .unwrap();
    let text = written((guid, 0));
    let [a, b, c, d, e] = [0..8, 8..12, 12..16, 16..20, 20..32].map(|r| &text[r]);
    let form = PathBuf::from(format!(r"\\?\Volume{{{a}-{b}-{c}-{d}-{e}}}\x"));
    let Some(Component::Prefix(prefix)) = form.components().next() else {
        panic!("{form:?}")
    };
    assert_eq!(number_in(&prefix.as_os_str().to_string_lossy()), Some(guid));
    assert!(!is(own) && !holds(&data.0) && !holds(&form), "{form:?}");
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
