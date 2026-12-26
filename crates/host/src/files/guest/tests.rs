//! The guest in a process of its own, on a desktop that is not shown, with a
//! shell extension of our own that misbehaves on demand
//! (`examples/odd_menu.rs`). It is registered for one type of file that
//! nothing else has, below this user's classes, and taken out again.
//!
//! Extensions that are installed on this PC may be asked for their entries
//! here, on files the test has made. None of those entries is ever chosen.
use super::{
    keeper::{Guest, Start, Told},
    known,
    talk::Target,
};
use files::menu::Their;
use std::{
    fs::File,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};
use windows::{
    core::{HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        Storage::FileSystem::{DELETE, FILE_FLAG_DELETE_ON_CLOSE},
        System::{Registry::*, StationsAndDesktops::*},
    },
};

mod boxes;
pub mod errands;
mod places;
mod stays;
pub mod whole;

/// The guest itself. Its last word on the command line is the pipe.
#[test]
#[ignore = "Started by the other tests here"]
fn the_guest_itself() {
    let name = std::env::args().next_back().unwrap_or_default();
    if name.starts_with(r"\\.\pipe\") {
        super::role::run(&name).unwrap()
    }
}
/// The same for the one that makes pictures.
#[test]
#[ignore = "Started by the other tests here"]
fn the_maker_itself() {
    let name = std::env::args().next_back().unwrap_or_default();
    if name.starts_with(r"\\.\pipe\") {
        super::pictures::run(&name).unwrap()
    }
}
/// This program as the one that makes pictures.
pub fn start_pictures(desk: &str) -> Start {
    let me = "files::guest::tests::the_maker_itself";
    let how = [me, "--exact", "--ignored", "--nocapture"];
    Start {
        args: how.map(Into::into).into(),
        ..start_on(desk)
    }
}
const DESK: &str = "SableGuestTests";
/// This program as the guest, on a desktop that is there.
pub fn start_on(desk: &str) -> Start {
    Start {
        desktop: Some(desk.into()),
        ..start()
    }
}
fn start() -> Start {
    let me = "files::guest::tests::the_guest_itself";
    let how = [me, "--exact", "--ignored", "--nocapture"];
    Start {
        program: std::env::current_exe().unwrap(),
        args: how.map(Into::into).into(),
        desktop: Some(DESK.into()),
    }
}
struct Desk(HDESK);
impl Desk {
    fn new() -> Self {
        // Everything a window needs, and no right to show the desktop.
        let rights = DESKTOP_CREATEWINDOW.0
            | DESKTOP_CREATEMENU.0
            | DESKTOP_ENUMERATE.0
            | DESKTOP_HOOKCONTROL.0
            | DESKTOP_READOBJECTS.0
            | DESKTOP_WRITEOBJECTS.0;
        let name = HSTRING::from(DESK);
        let flags = DESKTOP_CONTROL_FLAGS(0);
        let made = unsafe { CreateDesktopW(&name, PCWSTR::null(), None, flags, rights, None) };
        Self(made.unwrap())
    }
}
impl Drop for Desk {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseDesktop(self.0);
        }
    }
}

// ---- Our own extension ----

const FAMILY: u128 = 0x5ab1e000_0dd0_4e55_a0a0_000000000000;
pub const GOOD: u8 = 1;
const HANGS_WHEN_LOADED: u8 = 2;
pub const HANGS_WHEN_ASKED: u8 = 3;
const CRASHES_WHEN_LOADED: u8 = 4;
pub const CRASHES_WHEN_ASKED: u8 = 5;
const SLOW: u8 = 6;
const LIES: u8 = 7;
const EXITS: u8 = 8;
const CRASHES_WHEN_CHOSEN: u8 = 9;
const HANGS_WHEN_CHOSEN: u8 = 10;
const DRAWS: u8 = 11;
const REFUSES: u8 = 12;
const MANY: u8 = 13;
const COMMAND: u8 = 14;
const OVERFLOWS: u8 = 15;
/// Its library is a file that `stays` holds, and none of ours.
const AWAY: u8 = 16;
const LOUD: u8 = 17;

fn class(manner: u8) -> u128 {
    FAMILY | u128::from(manner)
}
fn set(path: &str, name: &str, value: &str) {
    let wide: Vec<u16> = value.encode_utf16().chain([0]).collect();
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(format!(r"Software\Classes\{path}")),
            &HSTRING::from(name),
            REG_SZ.0,
            Some(wide.as_ptr().cast()),
            wide.len() as u32 * 2,
        )
    }
    .ok()
    .unwrap()
}
fn remove(path: &str) {
    let path = HSTRING::from(format!(r"Software\Classes\{path}"));
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &path);
        let _ = RegDeleteKeyW(HKEY_CURRENT_USER, &path);
    }
}
pub const TYPE: &str = ".sable-odd-menu";
const PROGID: &str = "SableOddMenu";
/// The type of file with these extensions, for as long as it lives.
pub struct Odd {
    /// Given back once all of it is out of the registry again.
    _turn: File,
}
/// The registry has room for one of them, and the programs of the tests run
/// side by side. Whoever comes second waits for the first.
fn turn() -> File {
    let path = std::env::temp_dir().join("sable-odd-menu.lock");
    let from = Instant::now();
    loop {
        let mut how = File::options();
        // Windows takes the file away with its last handle, also when the
        // process that has it falls.
        how.access_mode(DELETE.0 | GENERIC_WRITE.0)
            .share_mode(0)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE.0);
        match how.write(true).create(true).truncate(true).open(&path) {
            Ok(file) => return file,
            Err(e) => assert!(from.elapsed() < Duration::from_secs(90), "{e}"),
        }
        std::thread::sleep(Duration::from_millis(1))
    }
}
impl Odd {
    pub fn new(manners: &[u8]) -> Self {
        let _turn = turn();
        Self::clear();
        let me = std::env::current_exe().unwrap();
        let there = |d: &Path| Some(d.join(r"examples\odd_menu.dll")).filter(|f| f.exists());
        let library = me.ancestors().find_map(there);
        let library = library.expect("run `cargo build -p sable --example odd_menu` first");
        for n in manners {
            let id = known::braces(class(*n));
            let server = format!(r"CLSID\{id}\InprocServer32");
            set(&format!(r"CLSID\{id}"), "", &name(*n));
            set(&server, "", &library.to_string_lossy());
            set(&server, "ThreadingModel", "Apartment");
            if *n == COMMAND {
                let at = format!(r"{PROGID}\shell\odd{n}");
                set(&at, "ExplorerCommandHandler", &id)
            } else {
                let at = format!(r"{PROGID}\shellex\ContextMenuHandlers\odd{n:02}");
                set(&at, "", &id)
            }
        }
        set(TYPE, "", PROGID);
        Self { _turn }
    }
    /// In every other place, too, from which Windows loads one for a type:
    /// icons, pictures, hints, drops, properties.
    pub fn everywhere(self) -> Self {
        let id = known::braces(class(GOOD));
        for place in [
            "IconHandler",
            "DropHandler",
            r"PropertySheetHandlers\odd",
            "{e357fccd-a995-4576-b01f-234630154e96}",
            "{BB2E617C-0920-11d1-9A0B-00C04FC2D6C1}",
            "{00021500-0000-0000-C000-000000000046}",
            "{8895b1c6-b41f-4c1c-a562-0d564250836f}",
        ] {
            set(&format!(r"{PROGID}\shellex\{place}"), "", &id)
        }
        set(&format!(r"{PROGID}\DefaultIcon"), "", "%1");
        let open = format!(r"{PROGID}\shell\open\command");
        set(&open, "", "cmd /c rem %1");
        set(&open, "DelegateExecute", &id);
        self
    }
    /// This one makes the pictures of the type, in the very process that asks
    /// for them. Windows would have it in one of its own otherwise.
    pub fn draws(self, manner: u8) -> Self {
        let id = known::braces(class(manner));
        let place = r"shellex\{e357fccd-a995-4576-b01f-234630154e96}";
        set(&format!(r"{PROGID}\{place}"), "", &id);
        let on = 1u32;
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(format!(r"Software\Classes\CLSID\{id}")),
                &HSTRING::from("DisableProcessIsolation"),
                REG_DWORD.0,
                Some((&raw const on).cast()),
                4,
            )
        }
        .ok()
        .unwrap();
        self
    }
    fn clear() {
        for n in 1..=LOUD {
            remove(&format!(r"CLSID\{}", known::braces(class(n))))
        }
        remove(PROGID);
        remove(TYPE);
    }
}
impl Drop for Odd {
    fn drop(&mut self) {
        Self::clear()
    }
}
/// A library without version details is called what its class is.
fn name(manner: u8) -> String {
    format!("Odd {manner}")
}

// ---- A menu without a window ----

struct Stage {
    guest: Guest,
    heard: mpsc::Receiver<Told>,
    dir: PathBuf,
    /// What the extension did when one of its entries was chosen.
    notes: PathBuf,
    data: PathBuf,
    _odd: Odd,
    _desk: Desk,
}
struct Seen {
    theirs: Vec<Their>,
    left: Vec<(u128, String)>,
    /// When the first rows were there, and when all were.
    first: Duration,
    all: Duration,
}
impl Seen {
    fn names(&self) -> Vec<&str> {
        self.theirs.iter().map(|t| &*t.name).collect()
    }
    fn id(&self, name: &str) -> u32 {
        self.theirs.iter().find(|t| t.name == name).unwrap().id
    }
    fn left(&self) -> Vec<&str> {
        self.left.iter().map(|l| &*l.1).collect()
    }
}
impl Stage {
    fn new(manners: &[u8]) -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("sable-guest-{}-{n}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        for i in 0..10 {
            std::fs::write(dir.join(format!("{i}{TYPE}")), "x").unwrap()
        }
        let notes = dir.join("notes");
        let data = dir.join("data");
        std::fs::create_dir(&data).unwrap();
        std::env::set_var("SABLE_ODD_MENU", &notes);
        let (_desk, _odd) = (Desk::new(), Odd::new(manners));
        let (guest, heard) = guest(Some(data.clone()));
        Self {
            guest,
            heard,
            dir,
            notes,
            data,
            _odd,
            _desk,
        }
    }
    /// So many files of our own type.
    fn files(&self, n: usize) -> Target {
        Target::Items {
            folder: self.dir.clone(),
            names: (0..n).map(|i| format!("{i}{TYPE}").into()).collect(),
            folders: 0,
        }
    }
    fn next(&self) -> Told {
        self.heard.recv_timeout(Duration::from_secs(20)).unwrap()
    }
    /// Ask, and wait until all have answered.
    fn ask(&self, on: Target) -> (u128, Seen) {
        let from = Instant::now();
        let number = self.guest.ask(on, 16);
        (number, self.rest_of(number, from))
    }
    fn rest_of(&self, number: u128, from: Instant) -> Seen {
        let mut first = None;
        loop {
            match self.next() {
                Told::Found {
                    number: n,
                    theirs,
                    left,
                    all,
                } if n == number => {
                    if !theirs.is_empty() || all {
                        first.get_or_insert(from.elapsed());
                    }
                    if all {
                        // What is installed on this PC is no matter of ours.
                        let ours = ["Odd", "Good", "Entry", "Not "];
                        let ours = |t: &Their| ours.iter().any(|o| t.name.starts_with(o));
                        return Seen {
                            theirs: theirs.into_iter().filter(ours).collect(),
                            left,
                            first: first.unwrap(),
                            all: from.elapsed(),
                        };
                    }
                }
                Told::Again(n) if n == number => first = None,
                Told::Fell(name) => panic!("{name} fell"),
                _ => {}
            }
        }
    }
    fn noted(&self) -> String {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(text) = std::fs::read_to_string(&self.notes) {
                let _ = std::fs::remove_file(&self.notes);
                return text.trim().into();
            }
            assert!(Instant::now() < until, "nothing was done");
            std::thread::sleep(Duration::from_millis(10))
        }
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        self.guest.leave();
        // The library is in use until that process is gone.
        std::thread::sleep(Duration::from_millis(50));
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
fn guest(data: Option<PathBuf>) -> (Guest, mpsc::Receiver<Told>) {
    let (to, heard) = mpsc::channel();
    let told = move |t| {
        let _ = to.send(t);
    };
    (Guest::new(start(), data, told).unwrap(), heard)
}
const THREE: [&str; 3] = ["Odd: count 1", "Odd: second", "Odd: more"];

#[test]
fn others_add_their_entries_and_carry_them_out() {
    let s = Stage::new(&[GOOD, COMMAND]);
    let (number, seen) = s.ask(s.files(1));
    let mut names = THREE.to_vec();
    names.push("Odd: command of 1");
    assert_eq!(seen.names(), names);
    assert!(seen.left.is_empty());
    // What is behind an entry was filled as if it had been opened.
    let more = &seen.theirs[2].more;
    assert_eq!((&*more[0].name, more[0].off), ("Inner one", false));
    assert_eq!((&*more[1].name, more[1].off), ("Inner two", true));
    assert!(seen.theirs[3].icon.is_some());
    s.guest.act(number, seen.id("Odd: second"), (40, 40));
    assert_eq!(s.noted(), "chosen 1 of 1");
    // For several files, and for one behind another. The one that has just
    // been busy is asked again.
    let (number, seen) = s.ask(s.files(3));
    assert_eq!(seen.names()[0], "Odd: count 3");
    s.guest.act(number, seen.theirs[2].more[0].id, (40, 40));
    assert_eq!(s.noted(), "chosen 2 of 3");
    let (number, seen) = s.ask(s.files(2));
    s.guest.act(number, seen.id("Odd: command of 2"), (40, 40));
    assert_eq!(s.noted(), "command of 2");
    // A number that nobody gave does nothing.
    let (number, _) = s.ask(s.files(1));
    s.guest.act(number, 9999, (0, 0));
    // One that was closed is not carried out either.
    let (old, seen) = s.ask(s.files(1));
    s.guest.forget(old);
    s.guest.act(old, seen.id("Odd: second"), (0, 0));
    std::thread::sleep(Duration::from_millis(200));
    assert!(!s.notes.exists())
}
/// Whoever hangs holds up nobody, is named, and is not asked again.
#[test]
fn one_that_hangs_is_named_and_left_out() {
    for (manner, chosen) in [(HANGS_WHEN_ASKED, true), (HANGS_WHEN_LOADED, false)] {
        let s = Stage::new(&[GOOD, manner]);
        let (number, seen) = s.ask(s.files(1));
        assert_eq!(seen.names(), THREE);
        assert_eq!(seen.left(), [name(manner)]);
        assert!(seen.first < Duration::from_secs(2), "{:?}", seen.first);
        assert!(seen.all < Duration::from_secs(7), "{:?}", seen.all);
        // What the others said while it hung still holds.
        if chosen {
            s.guest.act(number, seen.id("Odd: second"), (40, 40));
            assert_eq!(s.noted(), "chosen 1 of 1");
        } else {
            s.guest.forget(number)
        }
        let (_, seen) = s.ask(s.files(1));
        assert_eq!((seen.names(), seen.left().len()), (THREE.to_vec(), 1));
        assert!(seen.all < Duration::from_secs(2), "{:?}", seen.all);
        // It is remembered by the next Files, and forgiven when asked for.
        let (other, heard) = guest(Some(s.data.clone()));
        let number = other.ask(s.files(1), 16);
        let told = loop {
            match heard.recv_timeout(Duration::from_secs(9)).unwrap() {
                Told::Found { left, all, .. } if all => break left,
                _ => {}
            }
        };
        assert_eq!(told, [(class(manner), name(manner))]);
        let from = Instant::now();
        other.forgive(class(manner));
        while !matches!(heard.recv_timeout(Duration::from_secs(9)).unwrap(),
            Told::Found { number: n, ref left, all: true, .. } if n == number && left.len() == 1)
        {
        }
        assert!(from.elapsed() > Duration::from_secs(4), "it was not asked")
    }
}
/// Settings is another process. Files hears that the file has changed, and
/// neither loses what the other wrote.
#[test]
fn somebody_who_is_let_in_again_in_settings_is_asked_by_the_next_menu() {
    use super::left::Left;
    let s = Stage::new(&[GOOD, CRASHES_WHEN_ASKED]);
    let left = || -> Vec<String> {
        let left = Left::read(Some(&s.data));
        left.each().map(|(_, who)| who.name.clone()).collect()
    };
    let (_, seen) = s.ask(s.files(1));
    assert_eq!(seen.left(), [name(CRASHES_WHEN_ASKED)]);
    assert_eq!(left(), [name(CRASHES_WHEN_ASKED)]);
    let mut settings = Left::read(Some(&s.data));
    let (class, _) = settings.each().next().unwrap();
    settings.remove_by(&class);
    assert!(left().is_empty());
    s.guest.renew();
    // It is asked, and does it again.
    let (_, seen) = s.ask(s.files(1));
    assert_eq!(seen.left(), [name(CRASHES_WHEN_ASKED)]);
    assert_eq!(left(), [name(CRASHES_WHEN_ASKED)])
}
#[test]
fn one_that_ends_the_process_is_named_and_the_others_answer() {
    for manner in [CRASHES_WHEN_ASKED, CRASHES_WHEN_LOADED, EXITS, OVERFLOWS] {
        let s = Stage::new(&[GOOD, manner, COMMAND]);
        let (_, seen) = s.ask(s.files(1));
        assert_eq!(seen.names().len(), 4, "{manner}");
        assert_eq!(seen.left(), [name(manner)]);
        assert!(seen.all < Duration::from_secs(8), "{:?}", seen.all);
        println!("{manner}: all there after {:?}", seen.all);
        let (_, seen) = s.ask(s.files(1));
        assert_eq!((seen.names().len(), seen.left().len()), (4, 1));
    }
}
#[test]
fn one_that_is_slow_comes_later_and_the_others_at_once() {
    let s = Stage::new(&[GOOD, SLOW]);
    let (_, seen) = s.ask(s.files(1));
    assert!(seen.left.is_empty());
    s.ask(s.files(2));
    // Now that everybody is there.
    let (_, seen) = s.ask(s.files(1));
    assert!(seen.first < Duration::from_millis(400), "{:?}", seen.first);
    assert!(seen.all >= Duration::from_millis(700), "{:?}", seen.all);
}
#[test]
fn a_wrong_answer_harms_nobody() {
    let s = Stage::new(&[LIES, REFUSES, MANY, DRAWS, GOOD]);
    let (_, seen) = s.ask(s.files(1));
    let names = seen.names();
    assert!(names.contains(&"Good after all") && names.contains(&"Odd: count 1"));
    for bad in ["Not one of its numbers", "Not to be seen", ""] {
        assert!(!names.contains(&bad), "{bad}")
    }
    let many = names.iter().filter(|n| n.starts_with("Entry")).count();
    assert_eq!(many, super::talk::MOST);
    assert!(seen.left.is_empty())
}
#[test]
fn a_crash_of_what_was_chosen_is_told() {
    let s = Stage::new(&[GOOD, CRASHES_WHEN_CHOSEN, HANGS_WHEN_CHOSEN]);
    // One that never comes back is no reason to wait for the others.
    let (number, seen) = s.ask(s.files(1));
    let hangs = seen.theirs.iter().map(|t| t.id).collect::<Vec<_>>();
    assert_eq!(seen.names(), THREE, "the same words stand there once");
    s.guest.act(number, hangs[0], (0, 0));
    assert_eq!(s.noted(), "chosen 0 of 1");
    drop(s);
    let s = Stage::new(&[HANGS_WHEN_CHOSEN]);
    let (number, seen) = s.ask(s.files(1));
    s.guest.act(number, seen.theirs[0].id, (0, 0));
    let (_, seen) = s.ask(s.files(1));
    assert_eq!(seen.names(), THREE);
    assert!(seen.all < Duration::from_secs(3), "{:?}", seen.all);
    drop(s);
    let s = Stage::new(&[CRASHES_WHEN_CHOSEN, COMMAND]);
    let (number, seen) = s.ask(s.files(1));
    s.guest.act(number, seen.theirs[0].id, (0, 0));
    let fell = loop {
        if let Told::Fell(name) = s.next() {
            break name;
        }
    };
    assert_eq!(fell, name(CRASHES_WHEN_CHOSEN));
    let (_, seen) = s.ask(s.files(1));
    assert_eq!(seen.names(), ["Odd: command of 1"]);
    assert_eq!(seen.left(), [fell])
}
/// Entries that are only words and a command line.
#[test]
fn plain_entries_of_the_registry_stand_there_too() {
    let s = Stage::new(&[GOOD]);
    let to = s.dir.join("ran.txt");
    let at = format!(r"{PROGID}\shell\oddverb");
    set(&at, "", "Odd &verb");
    let line = format!("cmd /c echo %1>\"{}\"", to.display());
    set(&format!(r"{at}\command"), "", &line);
    // Two that are left out: Windows' own, and one for Shift alone.
    let own = format!(r"{PROGID}\shell\oddown");
    set(&own, "", "Odd own");
    set(&format!(r"{own}\command"), "", "notepad.exe %1");
    let more = format!(r"{PROGID}\shell\oddmore");
    set(&more, "", "Odd more");
    set(&more, "Extended", "");
    set(&format!(r"{more}\command"), "", "cmd /c rem");
    let (number, seen) = s.ask(s.files(1));
    assert_eq!(seen.names(), [&THREE[..], &["Odd verb"]].concat());
    s.guest.act(number, seen.id("Odd verb"), (0, 0));
    let until = Instant::now() + Duration::from_secs(10);
    while std::fs::read_to_string(&to).map_or(true, |t| t.is_empty()) {
        assert!(Instant::now() < until, "the program was not started");
        std::thread::sleep(Duration::from_millis(10))
    }
}
#[test]
fn a_guest_goes_when_nobody_needs_it() {
    // One in which something hangs that was chosen stays for a minute.
    let others = running();
    let running = || {
        let now = running().into_iter();
        now.filter(|p| !others.contains(p)).collect::<Vec<_>>()
    };
    let s = Stage::new(&[GOOD]);
    s.ask(s.files(1));
    assert_eq!(running().len(), 1);
    s.guest.leave();
    let gone = |within: u64| {
        let until = Instant::now() + Duration::from_secs(within);
        while !running().is_empty() {
            assert!(Instant::now() < until, "it is still there");
            std::thread::sleep(Duration::from_millis(20))
        }
    };
    gone(5);
    // It is there again for the next menu, and goes when Files is gone.
    s.ask(s.files(1));
    assert_eq!(running().len(), 1);
    drop(s);
    gone(5)
}
/// It has none of the special rights this user has, but for the one every
/// program needs to walk through folders, and it is no administrator.
#[test]
fn a_guest_has_the_lowest_rights_that_do() {
    use windows::Win32::{Security::*, System::Threading::*};
    let before = running();
    let s = Stage::new(&[GOOD]);
    s.ask(s.files(1));
    let pid = running().into_iter().find(|p| !before.contains(p)).unwrap();
    // Eight bytes each, as the structures in it want.
    let mut to = [0u64; 512];
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).unwrap();
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token).unwrap();
        let mut ask = |what, room| {
            let mut n = 0;
            GetTokenInformation(token, what, Some(to.as_mut_ptr().cast()), room, &mut n).unwrap();
            to
        };
        let all = ask(TokenPrivileges, 4096);
        let all = &*all.as_ptr().cast::<TOKEN_PRIVILEGES>();
        assert_eq!(all.PrivilegeCount, 1);
        let elevated = ask(TokenElevation, size_of::<TOKEN_ELEVATION>() as u32);
        assert_eq!(
            (*elevated.as_ptr().cast::<TOKEN_ELEVATION>()).TokenIsElevated,
            0
        );
        // Windows can still ask for an administrator on its behalf, as it can
        // for the program that started it.
        let kind = ask(TokenElevationType, 4)[0] as i32;
        let mut own = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut own).unwrap();
        let (mut ours, mut n) = (0i32, 0);
        let to = Some((&raw mut ours).cast());
        GetTokenInformation(own, TokenElevationType, to, 4, &mut n).unwrap();
        assert_eq!(kind, ours);
        for h in [own, token, process] {
            CloseHandle(h).unwrap()
        }
    }
}
/// What a process holds for itself, and what of it is in memory, in MiB.
fn memory(process: u32) -> (f64, f64) {
    use windows::Win32::System::{ProcessStatus::*, Threading::*};
    let mut all = PROCESS_MEMORY_COUNTERS_EX::default();
    unsafe {
        let rights = PROCESS_QUERY_LIMITED_INFORMATION;
        let process = OpenProcess(rights, false, process).unwrap();
        let size = size_of_val(&all) as u32;
        GetProcessMemoryInfo(process, (&raw mut all).cast(), size).unwrap();
        let _ = CloseHandle(process);
    }
    let mib = |n: usize| n as f64 / 1048576.;
    (mib(all.PrivateUsage), mib(all.WorkingSetSize))
}
/// What the menu's other part takes with what is installed on this PC, and
/// each of them by itself. They are asked for their entries on files of this
/// test, and none is chosen. Run it by name, with `--release --nocapture`.
#[test]
#[ignore = "Measures. Run by name"]
fn lab_of_the_guest() {
    let dir = std::env::temp_dir().join(format!("sable-guest-lab-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::fs::create_dir(dir.join("Folder")).unwrap();
    for i in 0..10 {
        for kind in ["txt", "png"] {
            std::fs::write(dir.join(format!("{i}.{kind}")), "x").unwrap()
        }
    }
    let _desk = Desk::new();
    let these = |kind: &str, n: usize| Target::Items {
        folder: dir.clone(),
        names: (0..n).map(|i| format!("{i}.{kind}").into()).collect(),
        folders: 0,
    };
    let all = [
        ("one text", these("txt", 1)),
        ("ten texts", these("txt", 10)),
        ("ten pictures", these("png", 10)),
        ("a folder", Target::one(&dir.join("Folder"), true)),
        ("empty space", Target::Space(dir.clone())),
    ];
    type Steps = std::collections::BTreeMap<(String, String), Vec<f64>>;
    let mut steps = Steps::new();
    let ms = |d: Duration| d.as_secs_f64() * 1000.;
    let wait = |heard: &mpsc::Receiver<Told>, steps: &mut Steps, of: &str| loop {
        match heard.recv_timeout(Duration::from_secs(20)).unwrap() {
            Told::Took(who, step, took) => {
                let name = if who.class == 0 { "Windows" } else { &who.name };
                let at = (name.to_string(), format!("{step:?} {of}"));
                steps.entry(at).or_default().push(ms(took))
            }
            Told::Found {
                theirs, left, all, ..
            } => {
                assert!(left.is_empty(), "{left:?}");
                if all {
                    break theirs;
                }
            }
            _ => {}
        }
    };
    let before = running();
    for (what, on) in &all {
        // A new process each time, asked before it is ready.
        let (guest, heard) = guest(None);
        let from = Instant::now();
        guest.ask(on.clone(), 16);
        wait(&heard, &mut Steps::new(), what);
        let cold = ms(from.elapsed());
        drop(guest);
        // And one that has had its quiet moment.
        let (guest, heard) = self::guest(None);
        guest.wanted();
        std::thread::sleep(Duration::from_millis(2500));
        let mut warm = Duration::ZERO;
        while let Ok(told) = heard.try_recv() {
            if let Told::Took(.., took) = told {
                warm += took
            }
        }
        println!("  (its quiet moment was {:.0} ms of work)", ms(warm));
        let pid = *running().iter().find(|p| !before.contains(p)).unwrap();
        let ready = memory(pid);
        let from = Instant::now();
        guest.ask(on.clone(), 16);
        let theirs = wait(&heard, &mut steps, what);
        let first = ms(from.elapsed());
        let mut all: Vec<f64> = (0..20)
            .map(|_| {
                let from = Instant::now();
                guest.ask(on.clone(), 16);
                wait(&heard, &mut steps, what);
                ms(from.elapsed())
            })
            .collect();
        all.sort_by(f64::total_cmp);
        let after = memory(pid);
        let names = theirs.iter().map(|t| &*t.name);
        println!(
            "{what}: not started yet {cold:.0} ms, first {first:.0}, then {:.1} (middle) {:.1} (most). \
             Holds {:.0} MiB ready, {:.0} after ({:.0} in memory). {:?}",
            all[10],
            all[19],
            ready.0,
            after.0,
            after.1,
            names.collect::<Vec<_>>()
        );
        drop(guest);
        std::thread::sleep(Duration::from_millis(400))
    }
    for ((name, step), mut took) in steps {
        let first = took[0];
        took.sort_by(f64::total_cmp);
        println!(
            "  {name:32} {step:28} first {first:6.1} middle {:6.1} most {:6.1}",
            took[took.len() / 2],
            took[took.len() - 1]
        )
    }
    std::fs::remove_dir_all(&dir).unwrap()
}
/// The processes this one has started and that still run.
fn running() -> Vec<u32> {
    running_of(std::process::id())
}
fn running_of(parent: u32) -> Vec<u32> {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    let mut out = vec![];
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).unwrap();
        let mut one = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(all, &mut one);
        while more.is_ok() {
            let name = String::from_utf16_lossy(&one.szExeFile);
            let ours = name.trim_end_matches('\0').starts_with("sable");
            if ours && one.th32ParentProcessID == parent {
                out.push(one.th32ProcessID)
            }
            more = Process32NextW(all, &mut one)
        }
        let _ = CloseHandle(all);
    }
    out
}
