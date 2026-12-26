//! The way out: what Sable cannot show, or did not show in time, goes to File
//! Explorer.
//!
//! Explorer has a verb that Sable never takes, `opennewwindow` on a folder.
//! Started with the name of a place, `explorer.exe` would ask whoever has
//! taken that place, and that may be Sable: the two would go on asking each
//! other.
//!
//! A Sable that watches Explorer's windows would take the new one straight
//! back. So whoever sends something here leaves a mark first, where every
//! Sable of this session can see it.
use super::*;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use windows::Win32::System::{Memory::*, SystemInformation::GetTickCount64};

/// What goes to Explorer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaves<'a> {
    Folder(&'a Path),
    /// A file, shown in its folder.
    File(&'a Path),
    /// What opens when nothing in particular is asked for.
    Home,
    /// A text of Windows' own, such as `shell:Fonts`.
    Text(&'a str),
}
const HOME: &str = "::{F874310E-B6B7-47DC-BC84-B9E6B38F5903}";
/// One start: a verb, what it is done to, and what follows that.
#[derive(Debug, PartialEq, Eq)]
struct Start {
    verb: &'static str,
    what: String,
    args: String,
    /// Where the window will be, or nothing where no Sable would take it.
    place: Option<rules::Place>,
}
/// What is tried, one after the other until one of them starts.
///
/// None of it can start a file, whatever a path turns out to be by then: a
/// server may say "folder" to one question and "program" to the next. The
/// verb is one that only folders have, `/select,` opens the folder around
/// what it names, and `explorer.exe` with a path of somebody else's, which
/// starts a file as a double click does, is not among them.
fn ways(leaves: Leaves) -> Vec<Start> {
    let at = |path: &str| Some(rules::Place::Folder(path.into()));
    let verb = |what: &str, place| Start {
        verb: "opennewwindow",
        what: what.into(),
        args: String::new(),
        place,
    };
    let explorer = |args: String, place| Start {
        verb: "",
        what: windows_folder().join("explorer.exe").display().to_string(),
        args,
        place,
    };
    let folder = |path: &str| verb(path, at(path));
    let select = |path: &str| {
        let around = Path::new(path).parent().unwrap_or(Path::new(path));
        explorer(format!("/select,\"{path}\""), at(&around.to_string_lossy()))
    };
    // A folder that is always there. Nobody is asked who opens it.
    let last = || {
        let user = std::env::var("USERPROFILE").unwrap_or_else(|_| r"C:\".into());
        explorer(format!("\"{user}\""), at(&user))
    };
    match leaves {
        Leaves::Folder(path) if whole(&path.to_string_lossy()) => {
            let (path, _) = readable(path);
            vec![folder(&path), select(&path), last()]
        }
        Leaves::File(path) if whole(&path.to_string_lossy()) => match readable(path) {
            (path, true) => {
                let around = Path::new(&path).parent().unwrap_or(Path::new(&path));
                let around = folder(&around.to_string_lossy());
                vec![select(&path), around, last()]
            }
            (around, false) => vec![folder(&around), last()],
        },
        // The watch reads This PC as Home, so the mark has to say the same.
        Leaves::Text(text) if whole(text) && is_place(text) => {
            vec![verb(text, rules::place(text, 0, None)), last()]
        }
        Leaves::Home => vec![verb(HOME, Some(rules::Place::Home)), last()],
        // Nothing with a `"` in it is a path. The rest of it could be a switch.
        _ => vec![last()],
    }
}
/// Whether a text names a place of Windows' own, or a server. In the list of
/// all apps the verb starts one, so nothing in a `shell:` folder is named.
fn is_place(text: &str) -> bool {
    let shell = text
        .get(..6)
        .is_some_and(|start| start.eq_ignore_ascii_case("shell:"));
    let known = shell && (text[6..].starts_with("::") || !text.contains('\\'));
    known || text.starts_with("::") || text.starts_with(r"\\")
}
/// A path as Explorer reads one, and whether it is still the same. The shell
/// takes none that begins with `\\?\`. A dot or a space at the end of a name
/// it leaves out, and that is another folder: so it is given the last folder
/// before such a name.
fn readable(path: &Path) -> (String, bool) {
    let text = path.to_string_lossy();
    let plain = match text.get(..8) {
        Some(start) if start.eq_ignore_ascii_case(r"\\?\UNC\") => format!(r"\\{}", &text[8..]),
        _ => text.trim_start_matches(r"\\?\").to_string(),
    };
    let share = plain.starts_with(r"\\");
    let parts: Vec<_> = plain.trim_start_matches('\\').split('\\').collect();
    let cut = |part: &&str| part.ends_with(['.', ' ']) && !matches!(*part, "." | "..");
    // Without these there is no folder.
    let least = if share { 2 } else { 1 };
    let Some(at) = parts.iter().skip(least).position(cut) else {
        return (plain, true);
    };
    let before = parts[..least + at].join(r"\");
    let before = match (share, at) {
        (true, _) => format!(r"\\{before}"),
        // The drive alone.
        (false, 0) => before + r"\",
        (false, _) => before,
    };
    (before, false)
}
/// Let Explorer show it. False only where Windows starts nothing at all.
pub fn to_explorer(leaves: Leaves) -> bool {
    let marks = Marks::known(MARKS);
    let _com = Apartment::enter();
    // Without the right that this process has from a click or a key, the new
    // window would open behind the others.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    ways(leaves).iter().any(|way| {
        if let Some(marks) = &marks {
            marks.leave(way.place.as_ref())
        }
        start(way).is_ok()
    })
}
fn start(way: &Start) -> windows::core::Result<()> {
    let [verb, what, args] = [way.verb, &way.what, &way.args].map(HSTRING::from);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: if way.verb.is_empty() {
            PCWSTR::null()
        } else {
            PCWSTR(verb.as_ptr())
        },
        lpFile: PCWSTR(what.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }
}

// ---- Marks ----

const MARKS: &str = r"Local\Sable-to-explorer";
/// How long a mark counts. Explorer takes up to a second on a busy PC.
const FRESH: Duration = Duration::from_secs(10);
/// More at once than this, and the oldest go.
const ROOM: usize = 64;
/// What has been sent to Explorer lately, in memory that every Sable of this
/// session shares. It is there for as long as one of them watches.
#[repr(C)]
struct Board {
    next: AtomicU64,
    /// What was sent, and when. Nothing where the time is 0.
    all: [(AtomicU64, AtomicU64); ROOM],
}
pub struct Marks {
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    _memory: Process,
}
// The board holds nothing but atomics, and its address does not change.
unsafe impl Send for Marks {}
unsafe impl Sync for Marks {}
impl Drop for Marks {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(self.view);
        }
    }
}
impl Marks {
    /// For one that watches.
    pub fn watched() -> Option<Self> {
        Self::made(MARKS)
    }
    fn made(name: &str) -> Option<Self> {
        let size = size_of::<Board>() as u32;
        let memory = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                None,
                PAGE_READWRITE,
                0,
                size,
                &HSTRING::from(name),
            )
        };
        Self::of(Process(memory.ok()?))
    }
    /// Nothing where nobody watches: then nobody needs a mark.
    fn known(name: &str) -> Option<Self> {
        let rights = (FILE_MAP_READ | FILE_MAP_WRITE).0;
        let memory = unsafe { OpenFileMappingW(rights, false, &HSTRING::from(name)) };
        Self::of(Process(memory.ok()?))
    }
    fn of(memory: Process) -> Option<Self> {
        let rights = FILE_MAP_READ | FILE_MAP_WRITE;
        let view = unsafe { MapViewOfFile(memory.0, rights, 0, 0, size_of::<Board>()) };
        (!view.Value.is_null()).then_some(Self {
            view,
            _memory: memory,
        })
    }
    fn board(&self) -> &Board {
        // It is as large as this, begins at a page, and is zero when new.
        unsafe { &*self.view.Value.cast() }
    }
    /// The number that stands for a place, however it is written.
    fn number(place: Option<&rules::Place>) -> u64 {
        let text = match place {
            Some(rules::Place::Folder(path)) => {
                let path = path.to_string_lossy().to_lowercase();
                let plain = path.strip_prefix(r"\\?\unc\").map(|p| format!(r"\\{p}"));
                let plain = plain.unwrap_or_else(|| path.trim_start_matches(r"\\?\").into());
                // Explorer leaves out a dot at the end, as all of Windows.
                plain.trim_end_matches(['\\', '.', ' ']).to_string()
            }
            Some(rules::Place::Home) => "home".into(),
            None => "other".into(),
        };
        let step = |h: u64, b: u8| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
        text.bytes().fold(0xcbf2_9ce4_8422_2325, step)
    }
    fn leave(&self, place: Option<&rules::Place>) {
        let board = self.board();
        let at = board.next.fetch_add(1, SeqCst) as usize % ROOM;
        let (what, when) = &board.all[at];
        when.store(0, SeqCst);
        what.store(Self::number(place), SeqCst);
        when.store(unsafe { GetTickCount64() }.max(1), SeqCst)
    }
    fn fresh(when: u64) -> bool {
        let now = unsafe { GetTickCount64() };
        when != 0 && now.saturating_sub(when) < FRESH.as_millis() as u64
    }
    /// Whether anything is on its way to Explorer now. A new window of its
    /// may be that one, and is not hidden.
    pub fn any(&self) -> bool {
        self.board()
            .all
            .iter()
            .any(|m| Self::fresh(m.1.load(SeqCst)))
    }
    /// Whether this place was sent to Explorer. A mark counts for one window.
    pub fn takes(&self, place: &rules::Place) -> bool {
        let number = Self::number(Some(place));
        self.board().all.iter().any(|(what, when)| {
            let at = when.load(SeqCst);
            Self::fresh(at)
                && what.load(SeqCst) == number
                && when.compare_exchange(at, 0, SeqCst, SeqCst).is_ok()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rules::Place;
    fn explorer() -> String {
        windows_folder().join("explorer.exe").display().to_string()
    }
    fn all(leaves: Leaves) -> Vec<(String, String)> {
        let one = |s: Start| match s.verb {
            "" => {
                assert_eq!(s.what, explorer());
                ("explorer".into(), s.args)
            }
            verb => (verb.into(), s.what + &s.args),
        };
        ways(leaves).into_iter().map(one).collect()
    }
    #[test]
    fn a_folder_goes_by_the_verb_that_is_never_taken() {
        let way = |how: &str, what: &str| (how.to_string(), what.to_string());
        let user = format!("\"{}\"", std::env::var("USERPROFILE").unwrap());
        assert_eq!(
            all(Leaves::Folder(Path::new(r"C:\a b"))),
            [
                way("opennewwindow", r"C:\a b"),
                way("explorer", r#"/select,"C:\a b""#),
                way("explorer", &user)
            ]
        );
        assert_eq!(
            all(Leaves::File(Path::new(r"C:\a b\c.txt")))[..2],
            [
                way("explorer", r#"/select,"C:\a b\c.txt""#),
                way("opennewwindow", r"C:\a b")
            ]
        );
        assert_eq!(
            all(Leaves::Home),
            [way("opennewwindow", HOME), way("explorer", &user)]
        );
        // Sable may have taken one of these: `explorer.exe` would ask it.
        for place in [
            "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
            "Shell:Fonts",
            r"shell:::{20D04FE0-3AEA-1069-A2D8-08002B30309D}\x",
            r"\\nas",
        ] {
            assert_eq!(
                all(Leaves::Text(place)),
                [way("opennewwindow", place), way("explorer", &user)]
            );
        }
        // Each leaves a mark for where its own window will be.
        let places = |leaves| ways(leaves).into_iter().map(|w| w.place);
        let at = |path: &str| Some(Place::Folder(path.into()));
        let home = at(user.trim_matches('"'));
        assert!(places(Leaves::Folder(Path::new(r"\\?\C:\a b\c"))).eq([
            at(r"C:\a b\c"),
            at(r"C:\a b"),
            home.clone()
        ]));
        assert!(places(Leaves::File(Path::new(r"C:\a b\c.txt"))).eq([
            at(r"C:\a b"),
            at(r"C:\a b"),
            home.clone()
        ]));
        assert!(places(Leaves::Home).eq([Some(Place::Home), home.clone()]));
        assert!(places(Leaves::Text("shell:Fonts")).eq([None, home]));
        // The rest of it would be a switch.
        for odd in [
            Leaves::Text(r#"a" /x "b"#),
            Leaves::Folder(Path::new("a\"")),
        ] {
            assert_eq!(all(odd), [way("explorer", &user)]);
        }
    }
    /// Everything that is tried where the shell refuses the verb, and of the
    /// rest whatever begins with `refused`.
    fn tried(leaves: Leaves, refused: &str) -> Vec<Start> {
        let mut all = vec![];
        ways(leaves).into_iter().any(|way| {
            let went = way.verb.is_empty() && !way.args.starts_with(refused);
            all.push(way);
            went
        });
        all
    }
    /// A server says that this is a folder until the shell asks, and that it
    /// is a program from then on. Whatever the shell answers, `explorer.exe`
    /// is never given a path that it would start.
    #[test]
    fn no_file_is_ever_started_on_the_way_out() {
        let user = format!("\"{}\"", std::env::var("USERPROFILE").unwrap());
        let folder = |path| Leaves::Folder(Path::new(path));
        for leaves in [
            folder(r"\\host\share\Plans.exe"),
            folder(r"C:\x\Plans.exe"),
            folder(r"\\?\C:\x\Plans.exe"),
            Leaves::File(Path::new(r"\\host\share\Plans.exe")),
            Leaves::Text(r"\\host"),
            Leaves::Text(r"\\host\share\Plans.exe|"),
            Leaves::Text("calc.exe"),
            Leaves::Text("https://example.com/"),
            // The one class of Windows' own besides folders that has the
            // verb: an app in the list of all apps.
            Leaves::Text(r"shell:AppsFolder\Rival!App"),
            Leaves::Text(r"shell:Downloads\Plans.exe"),
            Leaves::Home,
        ] {
            for refused in ["", "/select,", "\""] {
                for start in tried(leaves, refused) {
                    let shows = match start.verb {
                        "opennewwindow" => !["calc", "https", "shell:Apps", "shell:Down"]
                            .iter()
                            .any(|other| start.what.starts_with(other)),
                        "" => start.args == user || start.args.starts_with("/select,\""),
                        _ => false,
                    };
                    assert!(shows, "{leaves:?}: {start:?}");
                }
            }
        }
    }
    /// The verb itself, on a file with the name of a program: this PC's shell
    /// knows none for it, and does not look for another one. There is nothing
    /// in the file that could start.
    #[test]
    fn a_file_has_no_such_verb() {
        let id = crate::agents::unique().unwrap();
        let dir = std::env::temp_dir().join(format!("sable-leave-{id}"));
        std::fs::create_dir(&dir).unwrap();
        for name in ["Plans.exe", "Plans.lnk", "Plans.txt", "Plans"] {
            let file = dir.join(name);
            std::fs::write(&file, "").unwrap();
            let _com = Apartment::enter();
            let went = start(&Start {
                verb: "opennewwindow",
                what: file.display().to_string(),
                args: String::new(),
                place: None,
            });
            let why = went.expect_err(name).code();
            // This link leads nowhere, and the shell looks there first.
            if name != "Plans.lnk" {
                assert_eq!(why, ERROR_NO_ASSOCIATION.to_hresult(), "{name}");
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
    /// The shell refuses every path that begins with `\\?\`, and reads a dot
    /// at the end of a name as none. That is another folder, so Explorer is
    /// given the last one before it.
    #[test]
    fn explorer_is_given_a_path_that_it_can_read() {
        let first = |leaves| ways(leaves).swap_remove(0);
        for (path, is) in [
            (r"\\?\C:\a b\c", r"C:\a b\c"),
            (r"\\?\UNC\nas\films\a", r"\\nas\films\a"),
            (r"\\?\C:\x\dot.", r"C:\x"),
            (r"\\?\C:\x\dot.\sub", r"C:\x"),
            (r"\\?\C:\end \sub", r"C:\"),
            (r"\\?\UNC\nas\films\dot.\sub", r"\\nas\films"),
            (r"C:\", r"C:\"),
        ] {
            assert_eq!(first(Leaves::Folder(Path::new(path))).what, is, "{path}");
        }
        let select = |path| first(Leaves::File(Path::new(path)));
        let file = select(r"\\?\C:\x\a.txt");
        assert_eq!(file.args, r#"/select,"C:\x\a.txt""#);
        // A name that it would read as another file's.
        for path in [r"\\?\C:\x\dot.", r"\\?\C:\x\dot.\a.txt"] {
            let shown = select(path);
            assert_eq!((shown.verb, &*shown.what), ("opennewwindow", r"C:\x"));
        }
        // This PC's shell takes what it is given, on a real disk.
        let id = crate::agents::unique().unwrap();
        let dir = std::env::temp_dir().join(format!("sable-leave-{id}"));
        let dotted = PathBuf::from(format!(r"\\?\{}\dot.\sub", dir.display()));
        std::fs::create_dir_all(&dotted).unwrap();
        let what = first(Leaves::Folder(&dotted)).what;
        let _com = Apartment::enter();
        let read = |path: &str| unsafe {
            let mut list = std::ptr::null_mut();
            let read = SHParseDisplayName(&HSTRING::from(path), None, &mut list, 0, None);
            CoTaskMemFree(Some(list.cast()));
            read.is_ok()
        };
        let both = [read(&what), read(&dotted.to_string_lossy())];
        std::fs::remove_dir_all(format!(r"\\?\{}", dir.display())).unwrap();
        assert_eq!(both, [true, false], "{what}");
    }
    /// What Windows does with that verb on this PC, whoever opens folders
    /// here. It is only asked, and nothing starts.
    #[test]
    fn the_verb_is_explorers_on_this_pc() {
        for class in ["Directory", "Drive", "Folder"] {
            let code = ask_windows(class, "opennewwindow", ASSOCSTR_DELEGATEEXECUTE);
            let code = code.unwrap_or_default().to_lowercase();
            assert_eq!(code, "{11dbb47c-a525-400b-9e80-a54615a090c0}", "{class}");
        }
    }
    #[test]
    fn a_mark_is_seen_by_everyone_and_counts_once() {
        let name = format!(r"Local\{}", crate::agents::unique().unwrap());
        assert!(Marks::known(&name).is_none(), "nobody watches yet");
        let (watcher, folder) = (Marks::made(&name).unwrap(), |path: &str| {
            Place::Folder(path.into())
        });
        assert!(!watcher.any());
        // Another process, by its own view of the same memory.
        let other = Marks::known(&name).unwrap();
        other.leave(Some(&folder(r"\\?\C:\Work\dot.")));
        assert!(watcher.any());
        assert!(!watcher.takes(&folder(r"C:\Work")));
        assert!(watcher.takes(&folder(r"c:\work\DOT\")));
        assert!(!watcher.takes(&folder(r"C:\Work\dot")) && !watcher.any());
        // Two for the same folder are two windows.
        (0..2).for_each(|_| other.leave(Some(&Place::Home)));
        assert!(watcher.takes(&Place::Home) && watcher.takes(&Place::Home));
        assert!(!watcher.takes(&Place::Home));
        // What no Sable would take is only not hidden.
        other.leave(None);
        assert!(watcher.any() && !watcher.takes(&Place::Home));
        // More than there is room for.
        (0..200).for_each(|i| other.leave(Some(&folder(&format!(r"C:\{i}")))));
        assert!(watcher.takes(&folder(r"C:\199")) && !watcher.takes(&folder(r"C:\100")));
        // An old one counts no more.
        let long = FRESH.as_millis() as u64;
        for (_, when) in &watcher.board().all {
            let at = when.load(SeqCst);
            when.store(at.saturating_sub(long), SeqCst)
        }
        assert!(!watcher.any() && !watcher.takes(&folder(r"C:\198")));
        // The memory goes with the last one who holds it.
        drop((watcher, other));
        assert!(Marks::known(&name).is_none());
    }
    /// Prover C: This PC goes to Explorer where Sable was too slow to show it.
    /// The Sable that watches knows that window for one it has sent away.
    #[test]
    fn proof_c_this_pc_that_was_sent_away_stays_with_explorer() {
        let name = format!(r"Local\{}", crate::agents::unique().unwrap());
        let watcher = Marks::made(&name).unwrap();
        let id = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
        // As the watch reads the window that Explorer opens for it.
        let seen = rules::place(id, 0x2000_0000, None);
        assert_eq!(seen, Some(Place::Home));
        for leaves in [Leaves::Home, Leaves::Text(id)] {
            Marks::known(&name)
                .unwrap()
                .leave(ways(leaves)[0].place.as_ref());
            assert!(
                watcher.takes(seen.as_ref().unwrap()),
                "{leaves:?} is taken back from Explorer"
            );
        }
    }
    /// Prover C: what `--open` hands on for a drive that is left alone or
    /// locked, and for other texts that only Explorer can show.
    #[test]
    fn proof_c_what_only_explorer_has_opens_as_itself() {
        let mut wrong = vec![];
        // Paths come here as paths, and nothing is asked of the drive.
        for (leaves, verb, is) in [
            (Leaves::Folder(Path::new("D:\\")), "opennewwindow", "D:\\"),
            (
                Leaves::Folder(Path::new("D:\\Work")),
                "opennewwindow",
                "D:\\Work",
            ),
            (Leaves::Folder(Path::new("E:\\")), "opennewwindow", "E:\\"),
            (
                Leaves::File(Path::new("D:\\Work\\a.txt")),
                "",
                "D:\\Work\\a.txt",
            ),
        ] {
            let first = &ways(leaves)[0];
            println!("{leaves:?}: {} {} {}", first.verb, first.what, first.args);
            if first.verb != verb || !(first.what == is || first.args.contains(is)) {
                wrong.push(format!("{leaves:?} -> {first:?}"))
            }
        }
        // What Sable has taken, and gives to Explorer where it cannot show it.
        for class in [
            "{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
            "{645FF040-5081-101B-9F08-00AA002F954E}",
            "{F874310E-B6B7-47DC-BC84-B9E6B38F5903}",
        ] {
            let name = format!("::{class}");
            let first = &ways(Leaves::Text(&name))[0];
            let code = ask_windows(class, "opennewwindow", ASSOCSTR_DELEGATEEXECUTE);
            println!("{name}: {} {}, by {code:?}", first.verb, first.what);
            if first.verb != "opennewwindow" || code.is_none() {
                wrong.push(format!("{name} -> {first:?} by {code:?}"))
            }
        }
        // Read, and not called wrong: a name in a `shell:` folder may be a
        // program, so none is handed on.
        for text in [
            "shell:Downloads\\x",
            "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}\\C:\\Windows",
            "shell:Fonts",
        ] {
            let first = &ways(Leaves::Text(text))[0];
            println!("{text}: {} {} {}", first.verb, first.what, first.args);
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
