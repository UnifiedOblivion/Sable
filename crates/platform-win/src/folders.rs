//! Who opens folders on this PC, and how to ask them to.
//!
//! Windows lets a program take folders over from File Explorer. Everything
//! here goes by what Windows says at that moment, so it holds for whichever
//! file manager someone has, and nothing here writes to the registry.
use super::*;
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use windows::{
    core::{HSTRING, PCWSTR, PWSTR},
    Win32::{
        System::{Com::*, SystemInformation::GetSystemWindowsDirectoryW},
        UI::Shell::{Common::ITEMIDLIST, *},
    },
};

mod arrival;
pub mod claim;
mod drives;
mod explorer;
pub mod keys;
mod leave;
pub mod registry;
mod rules;
mod source;
mod stand;
mod veil;
mod watch;
pub use drives::{is_built_in, is_locked, is_near};
pub use leave::{to_explorer, Leaves};
pub use stand::Waiting;
pub use watch::{held, let_go_all, recover, Watch};

/// File managers that select a file when they are started with its path. Any
/// other is given the folder: one that cannot do this might open the file,
/// or nothing. Each entry says how it was checked.
const SELECTS: &[&str] = &[
    // 0.8.5, 23 December 2026: started with a file in a folder of three, its
    // window showed the folder with that file selected.
    "fpilot.exe",
];
/// The class behind Win+E and the taskbar's File Explorer button.
const WIN_E: &str = "{52205fd8-5dfb-447d-801a-d0b52f2e83e1}";

/// The program that opens folders where that is not File Explorer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileManager {
    /// What Windows calls it.
    pub name: String,
    /// Whether it can be told when its window has opened. Where it cannot,
    /// no window of Explorer's is hidden or closed for it.
    pub follows: bool,
    /// It is this very program. Then nothing is started: it is told.
    pub own: bool,
    /// Empty where Windows alone can start it.
    exe: PathBuf,
    /// Its command line after the program, with Windows' own placeholder.
    folder: String,
    /// What Win+E starts it with, where it took that over as well.
    home: String,
}

/// Whether a window of Explorer's shows Windows' settings and no files. One
/// that does not say where it is could.
pub(crate) fn shows_settings(window: HWND) -> bool {
    explorer::shows_settings(window).unwrap_or(true)
}

/// A question to Windows: a class, a verb and what is asked about them.
type Ask<'a> = &'a dyn Fn(&str, &str, ASSOCSTR) -> Option<String>;

/// Without a verb, about the one that a double click means.
pub fn ask_windows(class: &str, verb: &str, what: ASSOCSTR) -> Option<String> {
    let chosen = verb.is_empty();
    let (class, verb) = (HSTRING::from(class), HSTRING::from(verb));
    let verb = if chosen {
        PCWSTR::null()
    } else {
        PCWSTR(verb.as_ptr())
    };
    let mut text = [0u16; 2048];
    let mut len = text.len() as u32;
    let told = unsafe {
        AssocQueryStringW(
            // A folder with no entry of its own is opened as any `Folder`.
            ASSOCF_INIT_DEFAULTTOFOLDER,
            what,
            PCWSTR(class.as_ptr()),
            verb,
            Some(PWSTR(text.as_mut_ptr())),
            &mut len,
        )
    };
    let text = String::from_utf16_lossy(&text[..(len as usize).clamp(1, text.len()) - 1]);
    (told.is_ok() && !text.is_empty()).then_some(text)
}
/// The program at the front of a command line, and what follows it.
fn split(command: &str) -> Option<(PathBuf, &str)> {
    let line = command.trim();
    let (exe, rest) = if let Some(quoted) = line.strip_prefix('"') {
        quoted.split_once('"')?
    } else {
        // Without quotes a path may still hold spaces.
        let end = line
            .to_ascii_lowercase()
            .match_indices(".exe")
            .map(|(at, _)| at + 4)
            .find(|&end| line[end..].is_empty() || line[end..].starts_with(' '))?;
        line.split_at(end)
    };
    (!exe.is_empty()).then(|| (PathBuf::from(exe), rest.trim()))
}
fn named(path: &Path, name: &str) -> bool {
    path.file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case(name))
}
/// Whether a program selects a file it is started with.
fn selects(program: &Path) -> bool {
    SELECTS.iter().any(|name| named(program, name))
}
/// Where the folder goes in a command line. Every mark is two letters long.
fn mark(args: &str) -> Option<usize> {
    ["%1", "%L", "%l", "%V", "%v"]
        .iter()
        .filter_map(|m| args.find(m))
        .min()
}

impl FileManager {
    /// The program Windows opens folders with, or nothing when that is File
    /// Explorer or a handler of Windows' own.
    pub fn current() -> Option<Self> {
        Self::from(&ask_windows)
    }
    fn from(ask: Ask) -> Option<Self> {
        let command = ask("Directory", "open", ASSOCSTR_COMMAND)?;
        let (exe, folder) = split(&command)?;
        if named(&exe, "explorer.exe") {
            return None;
        }
        let home = ask(WIN_E, "opennewwindow", ASSOCSTR_COMMAND)
            .filter(|_| ask(WIN_E, "opennewwindow", ASSOCSTR_DELEGATEEXECUTE).is_none())
            .and_then(|c| split(&c).map(|(exe, args)| (exe, args.to_string())))
            .filter(|(other, _)| other.as_os_str().eq_ignore_ascii_case(exe.as_os_str()))
            // Windows names no folder here, but the class itself.
            .map(|(_, args)| fill(&args, &format!("::{}", WIN_E.to_uppercase())))
            .unwrap_or_default();
        let name = ask("Directory", "open", ASSOCSTR_FRIENDLYAPPNAME)
            .or_else(|| Some(exe.file_stem()?.to_string_lossy().into_owned()))?;
        // A handler that is not a command line is code that only Windows can
        // call. It is named here, and cannot be started.
        let handler = ask("Directory", "open", ASSOCSTR_DELEGATEEXECUTE).is_some();
        // `cmd /c` and its like open the window through someone else.
        let direct = exe.is_absolute() && !is_windows_own(&exe);
        let own = std::env::current_exe().is_ok_and(|me| same_file(&me, &exe));
        let known = if own {
            here().is_some()
        } else {
            direct && !given_up(&exe)
        };
        Some(Self {
            name,
            follows: known && !handler,
            own,
            folder: folder.to_string(),
            exe: if handler { PathBuf::new() } else { exe },
            home,
        })
    }
    /// Remember whether a window came when one was asked for. One that stays
    /// out twice in a row opens its folders in some way that cannot be told.
    fn came(&self, came: bool) {
        // A program that was tried out by hand has a window. It is only slow.
        if self.own || selects(&self.exe) {
            return;
        }
        let mut lost = LOST.lock().unwrap_or_else(|e| e.into_inner());
        let known = lost.iter().position(|(exe, _)| *exe == self.exe);
        match (known, came) {
            (Some(i), true) => drop(lost.swap_remove(i)),
            (Some(i), false) => lost[i].1 += 1,
            (None, true) => {}
            (None, false) => lost.push((self.exe.clone(), 1)),
        }
    }
    fn start(&self, args: &str) -> Option<Process> {
        self.exe
            .is_file()
            .then(|| launch(self.exe.as_os_str(), args))?
    }
    fn open(&self, folder: &Path) -> Option<Process> {
        let path = folder.to_string_lossy();
        whole(&path).then(|| self.start(&fill(&self.folder, &path)))?
    }
    fn open_home(&self) -> Option<Process> {
        self.start(&self.home)
    }
    /// Show a file in its folder: selected where the program is known to do
    /// that. A folder is shown in the one that holds it.
    fn show(&self, path: &Path) -> Option<Process> {
        if selects(&self.exe) && path.is_file() {
            return self.open(path);
        }
        self.open(path.parent().unwrap_or(path))
    }
    /// The folder a running copy was started with, from its command line.
    fn folder_in(&self, command: &str) -> Option<PathBuf> {
        let (_, args) = split(command)?;
        let at = mark(&self.folder)?;
        let path = args
            .strip_prefix(&self.folder[..at])?
            .strip_suffix(&self.folder[at + 2..])?;
        Some(PathBuf::from(path)).filter(|p| p.is_absolute())
    }
    /// Whether a program belongs to this file manager. Some are started
    /// through a small helper that lies beside them.
    fn owns(&self, program: &Path) -> bool {
        let folder = |p: &Path| p.parent().map(|p| p.as_os_str().to_ascii_lowercase());
        same_file(&self.exe, program)
            || !is_windows_own(&self.exe)
                && folder(&self.exe).is_some_and(|own| Some(own) == folder(program))
    }
}
/// Shows a folder in this program itself, or its home where there is none,
/// with these in it selected. The answer is the window that shows it.
pub type Here = dyn Fn(Option<&Path>, &[OsString]) -> Option<isize> + Send + Sync;
static HERE: Mutex<Option<Arc<Here>>> = Mutex::new(None);
/// From now on this program can show folders, or no longer.
pub fn show_here(show: Option<Arc<Here>>) {
    *HERE.lock().unwrap_or_else(|e| e.into_inner()) = show
}
fn here() -> Option<Arc<Here>> {
    HERE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
/// Show a file in its folder, or the folder where there is no file.
fn told_here(folder: Option<&Path>, file: Option<&Path>) -> Option<isize> {
    let name = file.and_then(Path::file_name).map(OsString::from);
    here()?(folder, name.as_slice())
}

/// How often in a row each program was asked for a window that never came.
static LOST: Mutex<Vec<(PathBuf, u8)>> = Mutex::new(Vec::new());
fn given_up(exe: &Path) -> bool {
    let lost = LOST.lock().unwrap_or_else(|e| e.into_inner());
    lost.iter()
        .any(|(known, times)| known == exe && *times >= 2)
}
fn same_file(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}
/// The folder Windows is in.
pub(crate) fn windows_folder() -> PathBuf {
    let mut path = [0u16; 260];
    let len = unsafe { GetSystemWindowsDirectoryW(Some(&mut path)) } as usize;
    String::from_utf16_lossy(&path[..len.min(path.len())]).into()
}
fn is_windows_own(program: &Path) -> bool {
    let lower = |p: &Path| PathBuf::from(p.as_os_str().to_ascii_lowercase());
    lower(program).starts_with(lower(&windows_folder()))
}
/// Whether a path is only a path in a command line. No file can have a `"` in
/// its name, but not everything the shell calls a path is a file.
fn whole(path: &str) -> bool {
    !path.contains('"')
}
/// A command line with the path in the place Windows would put it, or at the
/// end where the line has no place for one.
fn fill(args: &str, path: &str) -> String {
    match mark(args) {
        Some(at) => format!("{}{path}{}", &args[..at], &args[at + 2..]),
        None if path.is_empty() => args.to_string(),
        None => format!("{args} \"{path}\"").trim_start().to_string(),
    }
}
/// Start a program. Windows does not always say which process it became.
fn launch(program: &std::ffi::OsStr, args: &str) -> Option<Process> {
    let (program, args) = (HSTRING::from(program), HSTRING::from(args));
    let owner = crate::shell::Owner::new(crate::shell::Prompt::Security);
    let mut info = SHELLEXECUTEINFOW {
        hwnd: owner.0,
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // The thread that asks may end at once, and a failure is answered
        // by the caller, not with a box from Windows.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOCLOSEPROCESS,
        lpFile: PCWSTR(program.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.ok()?;
    Some(Process(info.hProcess))
}
/// Open a folder as a double click does: in the program Windows asks.
pub fn as_windows_does(folder: &Path) -> bool {
    let _com = Apartment::enter();
    launch(folder.as_os_str(), "").is_some()
}
/// A window by its number, which unlike its handle can go between threads.
fn handle(raw: isize) -> HWND {
    HWND(raw as _)
}
/// Run work that talks to the shell on a thread of its own.
fn apart(work: impl FnOnce() + Send + 'static) -> bool {
    std::thread::Builder::new()
        .name("folders".into())
        .spawn(move || unsafe {
            if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() {
                work();
                CoUninitialize()
            }
        })
        .is_ok()
}
/// Sleep until there is something in this thread's queue, or the time is up.
/// A message that is there already counts, also one that an earlier look, or
/// a call to another program, has left there: the plainer form of this call
/// sleeps on those.
fn wait(milliseconds: u32) {
    unsafe {
        MsgWaitForMultipleObjectsEx(None, milliseconds, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    }
}
/// Open a folder in the program that opens folders here. Where that is this
/// very program nothing is started for it: a window that waits shows it.
/// Returns at once: a slow drive never holds the caller. False when the path
/// cannot be opened at all.
pub fn open(folder: &Path) -> bool {
    let folder = folder.to_path_buf();
    folder.is_absolute()
        && !crate::apart::holds(&folder)
        && apart(move || {
            if crate::listing::out_of_reach(&folder) {
                return;
            }
            let own = here().is_some() && FileManager::current().is_some_and(|m| m.own);
            let shown = if own {
                told_here(Some(&folder), None).is_some()
            } else {
                as_windows_does(&folder)
            };
            if !shown {
                to_explorer(Leaves::Folder(&folder));
            }
        })
}
/// Show a file or a folder where it lies, in the program that opens folders
/// here. Returns at once: a slow drive never holds the caller. False when
/// the path cannot be shown at all.
pub fn reveal(path: &Path) -> bool {
    let path = path.to_path_buf();
    path.is_absolute()
        && whole(&path.to_string_lossy())
        && !crate::apart::holds(&path)
        && apart(move || {
            reveal_on_worker(&path);
        })
}
/// Called on a shell STA, where the result can be reported to the user.
pub fn reveal_on_worker(path: &Path) -> bool {
    show_if_present(path, |path| {
        let shown = FileManager::current().is_some_and(|m| {
            let folder = path.parent().unwrap_or(path);
            if m.own {
                return told_here(Some(folder), Some(path)).is_some();
            }
            rules::GUARD.remember(&rules::Place::Folder(folder.to_path_buf()));
            m.show(path).is_some()
        });
        shown || to_explorer(Leaves::File(path))
    })
}
fn show_if_present(path: &Path, show: impl FnOnce(&Path) -> bool) -> bool {
    path.is_absolute()
        && whole(&path.to_string_lossy())
        && !crate::listing::out_of_reach(path)
        && path.exists()
        && show(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn second_missing_file_never_reaches_the_manager() {
        let root = std::env::temp_dir().join(crate::agents::unique().unwrap());
        assert!(crate::files::allowed(&root));
        let mut called = false;
        assert!(!show_if_present(&root, |_| {
            called = true;
            true
        }));
        assert!(!called);
        std::fs::create_dir(&root).unwrap();
        assert!(show_if_present(&root, |path| path == root));
        std::fs::remove_dir(root).unwrap();
    }
    const EXE: &str = r"C:\Program Files\Rival\rival.exe";
    impl FileManager {
        /// One that opens a folder it is started with.
        pub fn sample(exe: &str) -> Self {
            Self {
                name: "x".into(),
                follows: true,
                own: false,
                exe: exe.into(),
                folder: r#""%1""#.into(),
                home: String::new(),
            }
        }
    }
    /// Windows' own handler for a folder.
    const EXECUTE_FOLDER: &str = "{11dbb47c-a525-400b-9e80-a54615a090c0}";
    /// Windows' answers from a list, for a PC that is not this one.
    fn answers<'a>(
        list: &'a [(&'a str, &'a str, ASSOCSTR, &'a str)],
    ) -> impl Fn(&str, &str, ASSOCSTR) -> Option<String> + 'a {
        move |class, verb, what| {
            list.iter()
                .find(|a| (a.0, a.1, a.2) == (class, verb, what))
                .map(|a| a.3.to_string())
        }
    }
    #[test]
    fn explorer_and_windows_own_handlers_are_no_file_manager() {
        let stock = [
            (
                "Directory",
                "open",
                ASSOCSTR_COMMAND,
                r"C:\WINDOWS\Explorer.exe",
            ),
            (
                "Directory",
                "open",
                ASSOCSTR_DELEGATEEXECUTE,
                EXECUTE_FOLDER,
            ),
        ];
        assert_eq!(FileManager::from(&answers(&stock)), None);
        // Some tools put Explorer back by name, with no handler at all.
        let named = [(
            "Directory",
            "open",
            ASSOCSTR_COMMAND,
            r#"explorer.exe "%1""#,
        )];
        assert_eq!(FileManager::from(&answers(&named)), None);
        assert_eq!(FileManager::from(&answers(&[])), None);
    }
    #[test]
    fn a_file_manager_is_read_from_its_command() {
        let command = format!(r#""{EXE}" /open "%1""#);
        let home = format!(r#""{EXE}" "%1""#);
        let list = [
            ("Directory", "open", ASSOCSTR_COMMAND, &*command),
            ("Directory", "open", ASSOCSTR_FRIENDLYAPPNAME, "Rival Files"),
            (WIN_E, "opennewwindow", ASSOCSTR_COMMAND, &*home),
        ];
        let m = FileManager::from(&answers(&list)).unwrap();
        assert_eq!((&*m.name, &*m.exe), ("Rival Files", Path::new(EXE)));
        assert_eq!(fill(&m.folder, r"C:\a b"), r#"/open "C:\a b""#);
        // Nothing in particular is asked for as Win+E asks for it.
        assert_eq!(m.home, r#""::{52205FD8-5DFB-447D-801A-D0B52F2E83E1}""#);
        // Win+E still goes to Windows: the program is started by itself.
        let list = [
            list[0],
            (WIN_E, "opennewwindow", ASSOCSTR_COMMAND, &*home),
            (WIN_E, "opennewwindow", ASSOCSTR_DELEGATEEXECUTE, WIN_E),
        ];
        let m = FileManager::from(&answers(&list)).unwrap();
        assert_eq!((&*m.name, &*m.home), ("rival", ""));
    }
    #[test]
    fn a_command_line_is_split_with_and_without_quotes() {
        let at =
            |s: &str| split(s).map(|(exe, rest)| (exe.display().to_string(), rest.to_string()));
        let made = |exe: &str, rest: &str| Some((exe.to_string(), rest.to_string()));
        assert_eq!(
            at(r#""C:\a b\c.exe" "%1""#),
            made(r"C:\a b\c.exe", r#""%1""#)
        );
        assert_eq!(at(r"C:\a b\c.EXE %1"), made(r"C:\a b\c.EXE", "%1"));
        assert_eq!(at(r"C:\x.exe.d\c.exe"), made(r"C:\x.exe.d\c.exe", ""));
        assert_eq!(at(r#""C:\open"#), None);
        assert_eq!(at(""), None);
    }
    #[test]
    fn a_running_copy_says_which_folder_it_was_started_with() {
        let m = |folder: &str| FileManager {
            folder: folder.into(),
            ..FileManager::sample(EXE)
        };
        let line = |args: &str| format!("\"{EXE}\" {args}");
        let dir = PathBuf::from(r"C:\a b");
        assert_eq!(
            m(r#""%1""#).folder_in(&line(r#""C:\a b""#)),
            Some(dir.clone())
        );
        assert_eq!(
            m(r#"/n "%V" /x"#).folder_in(&line(r#"/n "C:\a b" /x"#)),
            Some(dir)
        );
        assert_eq!(
            m(r#""%1""#).folder_in(&line(r#""C:\""#)),
            Some(r"C:\".into())
        );
        // Started some other way: by itself, or with a switch of its own.
        assert_eq!(m(r#""%1""#).folder_in(&line("")), None);
        assert_eq!(m(r#""%1""#).folder_in(&line("--quiet")), None);
    }
    #[test]
    fn a_helper_beside_the_program_counts_as_the_program() {
        let m = FileManager::sample(r"C:\Rival\helper.exe");
        assert!(m.owns(Path::new(r"c:\rival\Rival.exe")));
        assert!(!m.owns(Path::new(r"C:\Windows\explorer.exe")));
        assert!(!selects(&m.exe));
        assert!(selects(Path::new(r"D:\Tools\FPilot.exe")));
        // Every program of Windows' own lies beside `cmd.exe`.
        let cmd = windows_folder().join(r"System32\cmd.exe");
        let m = FileManager::sample(&cmd.to_string_lossy());
        assert!(m.owns(&cmd));
        assert!(!m.owns(&cmd.with_file_name("notepad.exe")));
    }
    /// Such a program is named, so that Settings can say so, and no window is
    /// ever hidden for it.
    #[test]
    fn a_program_whose_window_cannot_be_told_is_not_followed() {
        let at = |command: &str, more: &[(&str, &str, ASSOCSTR, &str)]| {
            let mut list = vec![("Directory", "open", ASSOCSTR_COMMAND, command)];
            list.extend_from_slice(more);
            let found = FileManager::from(&answers(&list))?;
            Some((found.name, found.follows, found.exe))
        };
        let rival = format!(r#""{EXE}" "%1""#);
        assert_eq!(at(&rival, &[]), Some(("rival".into(), true, EXE.into())));
        let cmd = windows_folder().join(r"System32\cmd.exe");
        let through = format!(r#""{}" /c start "" "%1""#, cmd.display());
        assert_eq!(at(&through, &[]), Some(("cmd".into(), false, cmd)));
        // Started by its bare name it could be any program.
        let bare = at(r#"rival.exe "%1""#, &[]).unwrap();
        assert!(!bare.1);
        // Only Windows can call a handler: it is named and never started.
        let handler = ("Directory", "open", ASSOCSTR_DELEGATEEXECUTE, "{1}");
        assert_eq!(
            at(&rival, &[handler]),
            Some(("rival".into(), false, PathBuf::new()))
        );
    }
    #[test]
    fn a_program_that_never_shows_a_window_is_given_up() {
        let m = FileManager::sample(r"C:\Rival\never.exe");
        let given_up = || given_up(&m.exe);
        m.came(false);
        assert!(!given_up());
        // It came after all: the count begins again.
        m.came(true);
        m.came(false);
        assert!(!given_up());
        m.came(false);
        assert!(given_up());
        // One that was tried out by hand is only slow.
        let known = FileManager::sample(r"C:\Tools\fpilot.exe");
        (0..5).for_each(|_| known.came(false));
        assert!(!super::given_up(&known.exe));
    }
    /// Sable itself opens folders here. It is followed once it can show them,
    /// and is never started for one.
    #[test]
    fn sable_is_told_and_not_started() {
        let _alone = veil::alone();
        let exe = std::env::current_exe().unwrap();
        let command = format!(r#""{}" --open "%1""#, exe.display());
        let list = [("Directory", "open", ASSOCSTR_COMMAND, &*command)];
        let found = || FileManager::from(&answers(&list)).unwrap();
        assert!(found().own && !found().follows);
        let told = Arc::new(Mutex::new(vec![]));
        let to = told.clone();
        show_here(Some(Arc::new(move |folder, names| {
            let folder = folder.map(Path::to_path_buf);
            to.lock().unwrap().push((folder, names.to_vec()));
            Some(7)
        })));
        assert!(found().follows);
        assert_eq!(told_here(None, None), Some(7));
        let (folder, file) = (Path::new(r"C:\a"), Path::new(r"C:\a\b.txt"));
        assert_eq!(told_here(Some(folder), Some(file)), Some(7));
        show_here(None);
        assert_eq!(told_here(None, None), None);
        assert!(!found().follows);
        let is = [
            (None, vec![]),
            (Some(folder.to_path_buf()), vec!["b.txt".into()]),
        ];
        assert_eq!(*told.lock().unwrap(), is);
        // Another copy of Sable is a file manager like any other.
        let other = r#""C:\Other\sable.exe" --open "%1""#;
        let list = [("Directory", "open", ASSOCSTR_COMMAND, other)];
        let found = FileManager::from(&answers(&list)).unwrap();
        assert!(!found.own && found.follows);
    }
    /// A `"` would end the path early and make the rest of it switches.
    #[test]
    fn a_path_with_a_quote_in_it_is_refused() {
        let exe = std::env::current_exe().unwrap();
        let m = FileManager::sample(&exe.to_string_lossy());
        assert!(m.open(Path::new(r#"C:\a" /x "b"#)).is_none());
        assert!(!reveal(Path::new(r#"C:\a" /x "b"#)));
    }
    #[test]
    fn a_message_that_was_seen_before_still_ends_the_wait() {
        let mut msg = MSG::default();
        unsafe {
            PostThreadMessageW(GetCurrentThreadId(), WM_APP, WPARAM(0), LPARAM(0)).unwrap();
            assert!(PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE).as_bool());
        }
        let start = Instant::now();
        wait(2000);
        assert!(start.elapsed() < Duration::from_millis(1000));
        unsafe {
            assert!(PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool());
        }
    }
    /// What Windows says on this PC. It changes nothing and starts nothing.
    #[test]
    #[ignore = "Prints this PC's own file manager"]
    fn this_pc() {
        for (class, verb) in [
            ("Directory", "open"),
            ("Drive", "open"),
            (WIN_E, "opennewwindow"),
        ] {
            for (what, name) in [
                (ASSOCSTR_COMMAND, "command"),
                (ASSOCSTR_DELEGATEEXECUTE, "handler"),
                (ASSOCSTR_FRIENDLYAPPNAME, "name"),
            ] {
                println!(
                    "{class} {verb} {name}: {:?}",
                    ask_windows(class, verb, what)
                );
            }
        }
        let start = Instant::now();
        let found = FileManager::current();
        println!("{found:?} in {:?}", start.elapsed());
    }
}
