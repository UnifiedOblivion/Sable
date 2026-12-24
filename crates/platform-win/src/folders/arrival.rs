//! Whether the file manager has a window for what it was asked to show.
//!
//! A window counts when it is new and belongs to what was started, and each
//! counts for one folder only. A file manager with tabs may have no new
//! window: then the title of one it had has to name the folder. An error box
//! never counts, nor does someone switching to the file manager meanwhile.
use super::{rules::Place, source::is, *};
use std::collections::{HashMap, HashSet};
use windows::Win32::Storage::Packaging::Appx::GetPackageFamilyName;

/// How the process behind a window belongs to one start of the file manager.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tie {
    None,
    /// The same program or package, started at some other time.
    Program,
    /// The process that was started, or one it started itself.
    Child,
}
/// One start of the file manager.
pub trait Started {
    /// Keep up with what it starts. Called at every look, because a launcher
    /// or its helper may be gone by the time a window comes.
    fn follow(&mut self);
    fn tie(&mut self, window: isize) -> Tie;
    /// It has handed the folder to a copy that was running, and ended.
    fn ended(&self) -> bool;
    /// The window, where it has said so itself.
    fn window(&self) -> Option<isize> {
        None
    }
}
/// Sable's own window, which was there when it answered.
pub struct Told(pub isize);
impl Started for Told {
    fn follow(&mut self) {}
    fn tie(&mut self, _: isize) -> Tie {
        Tie::None
    }
    fn ended(&self) -> bool {
        true
    }
    fn window(&self) -> Option<isize> {
        Some(self.0)
    }
}
/// The windows someone can see, with their titles.
pub type Shown = HashMap<isize, String>;

/// A window of the file manager that shows what it was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Came {
    pub window: isize,
    pub new: bool,
}
/// A start of the file manager that is still to show something.
pub struct Coming {
    before: Shown,
    /// What was in front when it was started.
    front: isize,
    since: Instant,
    /// What a title says when it names the folder. Nothing for Home.
    name: Option<String>,
    started: Box<dyn Started>,
}
/// A program that was started and stays may only be waiting for the copy that
/// was running. After this long that copy's new window counts as well.
const ALONE: Duration = Duration::from_secs(1);
impl Coming {
    /// `before` and `front` are from before the start.
    pub fn new(place: &Place, before: Shown, front: isize, started: Box<dyn Started>) -> Self {
        let name = match place {
            Place::Home => None,
            Place::Folder(path) => {
                let last = path.file_name().map(|n| n.to_string_lossy().into_owned());
                // A drive has no name of its own, only its letter.
                let drive = || path.to_string_lossy().trim_end_matches('\\').to_string();
                Some(last.unwrap_or_else(drive).to_lowercase())
            }
        };
        Self {
            before,
            front,
            since: Instant::now(),
            name,
            started,
        }
    }
    /// The window it has by now. A new one is taken from `claimed`, so that it
    /// never counts for another folder too.
    pub fn look(
        &mut self,
        now: &Shown,
        front: isize,
        claimed: &mut HashSet<isize>,
    ) -> Option<Came> {
        if let Some(window) = self.started.window() {
            let new = !self.before.contains_key(&window);
            return Some(Came { window, new });
        }
        self.started.follow();
        claimed.retain(|window| now.contains_key(window));
        let least = if self.started.ended() || self.since.elapsed() >= ALONE {
            Tie::Program
        } else {
            Tie::Child
        };
        let mut best: Option<(Tie, Came)> = None;
        for (&window, title) in now {
            let new = !self.before.contains_key(&window);
            if new && claimed.contains(&window) || !new && !self.names(window, title, front) {
                continue;
            }
            let tie = self.started.tie(window);
            let enough = tie >= if new { least } else { Tie::Program };
            // The one that was started itself, before any other of its kind.
            let rank = |tie: Tie, new: bool| (new, tie);
            if enough && best.is_none_or(|(t, came)| rank(t, came.new) < rank(tie, new)) {
                best = Some((tie, Came { window, new }))
            }
        }
        let (_, came) = best?;
        if came.new {
            claimed.insert(came.window);
        }
        Some(came)
    }
    /// Whether a window that was there before now shows what was asked for:
    /// its title names the folder, and it has changed or come to the front.
    fn names(&self, window: isize, title: &str, front: isize) -> bool {
        let changed = self.before.get(&window).is_some_and(|old| old != title);
        match &self.name {
            None => changed,
            Some(name) => {
                let forward = window == front && front != self.front;
                (changed || forward) && title.to_lowercase().contains(name)
            }
        }
    }
}

/// The windows on the desktop now: those that have a title and are not a tool
/// or a box that belongs to another window.
pub fn shown() -> Shown {
    unsafe extern "system" fn each(h: HWND, to: LPARAM) -> windows::core::BOOL {
        let shown = &mut *(to.0 as *mut Shown);
        let tool = GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_TOOLWINDOW.0 as isize != 0;
        // Some programs give their window an owner that is never seen.
        let owned = || GetWindow(h, GW_OWNER).is_ok_and(|o| IsWindowVisible(o).as_bool());
        if IsWindowVisible(h).as_bool()
            && !tool
            && !owned()
            && !is(h, "#32770")
            && !is(h, source::FOLDER_WINDOW)
        {
            let mut title = [0u16; 512];
            let len = GetWindowTextW(h, &mut title) as usize;
            if len > 0 {
                let title = String::from_utf16_lossy(&title[..len.min(title.len())]);
                shown.insert(h.0 as isize, title);
            }
        }
        true.into()
    }
    let mut shown = Shown::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&raw mut shown as isize));
    }
    shown
}

/// The program behind a process, by its full path.
pub fn program(pid: u32) -> Option<PathBuf> {
    unsafe {
        let process = Process(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        let to = PWSTR(path.as_mut_ptr());
        QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, to, &mut len).ok()?;
        Some(String::from_utf16_lossy(&path[..len as usize]).into())
    }
}
/// The package a process runs from, where it runs from one.
fn package(pid: u32) -> Option<String> {
    unsafe {
        let process = Process(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        let to = PWSTR(name.as_mut_ptr());
        let told = GetPackageFamilyName(process.0, &mut len, Some(to)).is_ok();
        told.then(|| String::from_utf16_lossy(&name[..(len as usize).clamp(1, name.len()) - 1]))
    }
}
/// What a process was started with, as Task Manager shows it.
pub fn command_line(pid: u32) -> Option<String> {
    windows_core::link!("ntdll.dll" "system" fn NtQueryInformationProcess(process: HANDLE, class: u32, to: *mut core::ffi::c_void, len: u32, used: *mut u32) -> i32);
    const COMMAND_LINE: u32 = 60;
    unsafe {
        let process = Process(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        // The text follows the header in the same block, as the header says.
        let mut block = vec![0u64; 8200];
        let size = size_of_val(&block[..]) as u32;
        let to = block.as_mut_ptr().cast();
        let told = NtQueryInformationProcess(process.0, COMMAND_LINE, to, size, &mut 0);
        if told != 0 {
            return None;
        }
        let text = &*block.as_ptr().cast::<UNICODE_STRING>();
        let text = std::slice::from_raw_parts(text.Buffer.0, text.Length as usize / 2);
        Some(String::from_utf16_lossy(text))
    }
}
/// Every process, each with the one that started it.
fn processes() -> Vec<(u32, u32)> {
    let mut all = vec![];
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map(Process) else {
            return all;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(list.0, &mut entry).is_ok();
        while more {
            all.push((entry.th32ProcessID, entry.th32ParentProcessID));
            more = Process32NextW(list.0, &mut entry).is_ok();
        }
    }
    all
}

/// The processes that belong to one start of the file manager. A launcher may
/// start the real program and end, so they are looked for as they come, and
/// what is known of a process is kept between looks.
pub struct Kin {
    manager: FileManager,
    process: Process,
    pids: HashSet<u32>,
    /// Programs and packages that what was started has started in turn.
    programs: Vec<PathBuf>,
    packages: HashSet<String>,
    known: HashMap<u32, Tie>,
    looked: Option<Instant>,
}
/// How often new processes are looked for while a window is awaited.
const LOOK: Duration = Duration::from_millis(100);
impl Kin {
    pub fn new(manager: FileManager, process: Process) -> Self {
        let mut kin = Self {
            manager,
            process,
            pids: HashSet::new(),
            programs: vec![],
            packages: HashSet::new(),
            known: HashMap::new(),
            looked: None,
        };
        // Nothing where Windows handed the folder to a running copy itself.
        let pid = unsafe { GetProcessId(kin.process.0) };
        if pid != 0 {
            kin.join(pid)
        }
        kin
    }
    fn join(&mut self, pid: u32) {
        self.pids.insert(pid);
        self.packages.extend(package(pid));
        // Anyone may start a program of Windows' own.
        self.programs
            .extend(program(pid).filter(|p| !is_windows_own(p)));
        // What was nobody's may be one of these.
        self.known.retain(|_, tie| *tie != Tie::None)
    }
    /// Take in every process that one of these has started.
    fn grow(&mut self, all: &[(u32, u32)]) {
        while let Some(&(pid, _)) = all
            .iter()
            .find(|(pid, parent)| self.pids.contains(parent) && !self.pids.contains(pid))
        {
            self.join(pid)
        }
    }
    fn catch_up(&mut self) {
        self.looked = Some(Instant::now());
        if !self.pids.is_empty() {
            self.grow(&processes())
        }
    }
    fn of(&mut self, pid: u32) -> Tie {
        if self.pids.contains(&pid) {
            return Tie::Child;
        }
        if let Some(tie) = self.known.get(&pid) {
            return *tie;
        }
        // It may have been started since the last look.
        self.catch_up();
        if self.pids.contains(&pid) {
            return Tie::Child;
        }
        let ours = |p: PathBuf| {
            self.manager.owns(&p) || self.programs.iter().any(|known| same_file(known, &p))
        };
        let same = program(pid).is_some_and(ours)
            || package(pid).is_some_and(|name| self.packages.contains(&name));
        let tie = if same { Tie::Program } else { Tie::None };
        self.known.insert(pid, tie);
        tie
    }
}
impl Started for Kin {
    fn follow(&mut self) {
        if self.looked.is_none_or(|t| t.elapsed() >= LOOK) {
            self.catch_up()
        }
    }
    fn tie(&mut self, window: isize) -> Tie {
        self.of(source::maker(handle(window)).1)
    }
    fn ended(&self) -> bool {
        self.process.0.is_invalid()
            || unsafe { WaitForSingleObject(self.process.0, 0) } == WAIT_OBJECT_0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A start with the ties of a few windows written down.
    struct Fake {
        ties: Vec<(isize, Tie)>,
        ended: bool,
    }
    impl Started for Fake {
        fn follow(&mut self) {}
        fn tie(&mut self, window: isize) -> Tie {
            let known = self.ties.iter().find(|(w, _)| *w == window);
            known.map_or(Tie::None, |(_, tie)| *tie)
        }
        fn ended(&self) -> bool {
            self.ended
        }
    }
    fn windows(list: &[(isize, &str)]) -> Shown {
        list.iter().map(|(w, t)| (*w, t.to_string())).collect()
    }
    fn coming(before: &[(isize, &str)], ties: &[(isize, Tie)], ended: bool) -> Coming {
        let started = Fake {
            ties: ties.to_vec(),
            ended,
        };
        let place = Place::Folder(r"C:\Work\Plans".into());
        Coming::new(&place, windows(before), 1, Box::new(started))
    }
    const NEW: fn(isize) -> Option<Came> = |window| Some(Came { window, new: true });
    const OLD: fn(isize) -> Option<Came> = |window| Some(Came { window, new: false });
    #[test]
    fn a_new_window_counts_for_one_folder() {
        let mut claimed = HashSet::new();
        // Two folders at the same moment, each started as a program of its
        // own. The first window is not the second folder's.
        let mut a = coming(&[], &[(10, Tie::Child), (20, Tie::Program)], false);
        let mut b = coming(&[], &[(20, Tie::Child), (10, Tie::Program)], false);
        let now = windows(&[(20, "Other")]);
        assert_eq!(a.look(&now, 1, &mut claimed), None);
        assert_eq!(b.look(&now, 1, &mut claimed), NEW(20));
        let now = windows(&[(20, "Other"), (10, "Plans")]);
        assert_eq!(a.look(&now, 1, &mut claimed), NEW(10));
        // One running copy opens both. Each window is still counted once.
        claimed.clear();
        let ties = [(10, Tie::Program), (20, Tie::Program)];
        let (mut a, mut b) = (coming(&[], &ties, true), coming(&[], &ties, true));
        let now = windows(&[(10, "Plans")]);
        assert_eq!(a.look(&now, 1, &mut claimed), NEW(10));
        assert_eq!(b.look(&now, 1, &mut claimed), None);
        let now = windows(&[(10, "Plans"), (20, "Other")]);
        assert_eq!(b.look(&now, 1, &mut claimed), NEW(20));
        // A number that is free again can come back as another window.
        assert_eq!(a.look(&windows(&[]), 1, &mut claimed), None);
        assert!(claimed.is_empty());
    }
    /// Sable has said which window it is, so nothing is made of titles.
    #[test]
    fn a_window_of_sables_own_is_believed_at_once() {
        let place = Place::Folder(r"C:\Work\Plans".into());
        let mut claimed = HashSet::new();
        for (window, new) in [(5, false), (9, true)] {
            let before = windows(&[(5, "Music")]);
            let mut c = Coming::new(&place, before, 1, Box::new(Told(window)));
            let came = c.look(&windows(&[(5, "Music")]), 1, &mut claimed);
            assert_eq!(came, Some(Came { window, new }));
        }
    }
    #[test]
    fn someone_switching_to_the_file_manager_is_no_arrival() {
        let mut claimed = HashSet::new();
        let ties = [(5, Tie::Program), (6, Tie::None)];
        let mut c = coming(&[(5, "Music"), (6, "Notes")], &ties, true);
        assert_eq!(c.look(&windows(&[(5, "Music")]), 5, &mut claimed), None);
        // It went to some other folder, which nobody asked for here.
        assert_eq!(c.look(&windows(&[(5, "Films")]), 5, &mut claimed), None);
        // A window of another program, new or not, says nothing either.
        let now = windows(&[(6, "Plans"), (7, "Plans")]);
        assert_eq!(c.look(&now, 7, &mut claimed), None);
    }
    #[test]
    fn a_file_manager_with_tabs_says_so_in_its_title() {
        let mut claimed = HashSet::new();
        let ties = [(5, Tie::Program)];
        // It adds a tab and stays behind.
        let mut c = coming(&[(5, "Music")], &ties, true);
        let now = windows(&[(5, "plans - Rival")]);
        assert_eq!(c.look(&now, 1, &mut claimed), OLD(5));
        // It has the folder open already, and only comes forward.
        let mut c = coming(&[(5, "Plans")], &ties, true);
        assert_eq!(c.look(&windows(&[(5, "Plans")]), 1, &mut claimed), None);
        assert_eq!(c.look(&windows(&[(5, "Plans")]), 5, &mut claimed), OLD(5));
        assert!(claimed.is_empty());
    }
    #[test]
    fn a_program_that_waits_for_its_running_copy_is_found_too() {
        let mut claimed = HashSet::new();
        let mut c = coming(&[], &[(10, Tie::Program)], false);
        let now = windows(&[(10, "Plans")]);
        assert_eq!(c.look(&now, 1, &mut claimed), None);
        c.since -= ALONE;
        assert_eq!(c.look(&now, 1, &mut claimed), NEW(10));
    }
    /// A launcher in one place starts the program in another, and ends.
    #[test]
    fn what_a_launcher_starts_belongs_to_it() {
        let me = unsafe { GetCurrentProcessId() };
        let parent = processes().iter().find(|(pid, _)| *pid == me).unwrap().1;
        let manager = FileManager::sample(r"C:\Rival\launcher.exe");
        let mut kin = Kin::new(manager, Process(HANDLE::default()));
        assert!(kin.ended());
        assert_eq!(kin.of(me), Tie::None);
        // Whoever runs this test stands for the launcher.
        kin.pids.insert(parent);
        kin.looked = None;
        kin.follow();
        assert_eq!(kin.of(me), Tie::Child);
        // Another copy of the same program was running before.
        let exe = program(me).unwrap();
        assert!(kin.programs.iter().any(|p| same_file(p, &exe)));
        kin.pids.clear();
        kin.known.clear();
        assert_eq!(kin.of(me), Tie::Program);
        // Grandchildren count, in whatever order they are listed.
        let mut kin = Kin::new(
            FileManager::sample(r"C:\Rival\launcher.exe"),
            Process(HANDLE::default()),
        );
        kin.pids.insert(4_000_000_001);
        kin.grow(&[
            (4_000_000_003, 4_000_000_002),
            (4_000_000_002, 4_000_000_001),
        ]);
        assert_eq!(kin.pids.len(), 3);
    }
    #[test]
    fn an_answer_about_a_process_is_kept_between_looks() {
        let manager = FileManager::sample(r"C:\Rival\rival.exe");
        let mut kin = Kin::new(manager, Process(HANDLE::default()));
        let me = unsafe { GetCurrentProcessId() };
        assert_eq!(kin.of(me), Tie::None);
        assert_eq!(kin.known.get(&me), Some(&Tie::None));
        // Were it asked again, this process would be found not to belong.
        kin.known.insert(me, Tie::Program);
        assert_eq!(kin.of(me), Tie::Program);
    }
    /// Neither an error box nor a tool nor Explorer itself is an arrival. The
    /// windows are this test's own, one point wide and off every display.
    #[test]
    fn a_box_is_not_a_window_of_its_own() {
        let make = |class, style, owner: Option<HWND>| {
            let shown = WS_POPUP | WS_VISIBLE;
            let title = windows::core::w!("Plans");
            let quiet = style | WS_EX_NOACTIVATE;
            Window(unsafe {
                CreateWindowExW(
                    quiet, class, title, shown, -32000, -32000, 1, 1, owner, None, None, None,
                )
                .unwrap()
            })
        };
        let none = WINDOW_EX_STYLE(0);
        let plain = make(windows::core::w!("STATIC"), none, None);
        let tool = make(windows::core::w!("STATIC"), WS_EX_TOOLWINDOW, None);
        let error = make(windows::core::w!("#32770"), none, None);
        let owned = make(windows::core::w!("STATIC"), none, Some(plain.0));
        let shown = shown();
        let is_shown = |w: &Window| shown.contains_key(&(w.0 .0 as isize));
        assert!(is_shown(&plain));
        assert!(!is_shown(&tool) && !is_shown(&error) && !is_shown(&owned));
    }
    #[test]
    fn this_process_is_found_with_its_command_line() {
        let pid = unsafe { GetCurrentProcessId() };
        assert_eq!(program(pid), std::env::current_exe().ok());
        assert_eq!(package(pid), None);
        let line = command_line(pid).unwrap();
        assert!(line.contains("platform_win"), "{line}");
    }
}
