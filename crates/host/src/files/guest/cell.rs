//! A thread for one of those who add something to a menu. Whatever they do
//! in it, the others go on in theirs. Before anything of theirs runs Files is
//! told whose it is, so that it knows whom to name when nothing comes back.
use super::{
    known::Sorts,
    talk::{Entry, Hear, Program, Say, Step, Target, Who},
};
use platform_win::pipe::Pipe;
use std::{
    collections::VecDeque,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use windows::{
    core::{Result, BOOL, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        System::{
            Com::{CoInitializeEx, CoUninitialize, IDataObject, COINIT_APARTMENTTHREADED},
            Threading::*,
        },
        UI::{Shell::Common::ITEMIDLIST, Shell::*, WindowsAndMessaging::*},
    },
};

/// How long the other end may take to read what is said.
const HEARS: Duration = Duration::from_secs(5);
/// Something that was carried out may open its window a little later.
const AFTER: Duration = Duration::from_secs(2);

/// What a question is about, as the shell names it.
#[derive(Default)]
pub struct Lists {
    /// The folder they are in, from the desktop on.
    parent: Vec<u8>,
    /// Each by itself, below that.
    items: Vec<Vec<u8>>,
    /// The folder whose empty space it is.
    pub space: Option<Vec<u8>>,
}
fn list(bytes: &[u8]) -> *const ITEMIDLIST {
    bytes.as_ptr().cast()
}
unsafe fn bytes(list: *const ITEMIDLIST) -> Vec<u8> {
    let n = ILGetSize(Some(list)) as usize;
    std::slice::from_raw_parts(list.cast(), n).to_vec()
}
/// Lets go of a list when it is read.
unsafe fn taken(list: *mut ITEMIDLIST) -> Vec<u8> {
    let out = bytes(list);
    ILFree(Some(list));
    out
}
unsafe fn parsed(path: &std::path::Path) -> Result<Vec<u8>> {
    let mut list = std::ptr::null_mut();
    SHParseDisplayName(&HSTRING::from(path), None, &mut list, 0, None)?;
    Ok(taken(list))
}
/// The folder and the last part of a list from the desktop on.
unsafe fn split(whole: Vec<u8>) -> (Vec<u8>, Vec<u8>) {
    let last = bytes(ILFindLastID(list(&whole)));
    let mut parent = whole;
    let _ = ILRemoveLastID(Some(parent.as_mut_ptr().cast()));
    (parent, last)
}
impl Lists {
    /// Ask the shell for them. A file that is gone is left out.
    pub fn of(on: &Target) -> Result<Self> {
        unsafe {
            let (folder, names) = match on {
                Target::Space(path) => {
                    let space = parsed(path)?;
                    let (parent, last) = split(space.clone());
                    return Ok(Self {
                        parent,
                        items: vec![last],
                        space: Some(space),
                    });
                }
                Target::Items { folder, names, .. } => (folder, names),
            };
            if folder.as_os_str().is_empty() {
                if let [one] = &names[..] {
                    let (parent, last) = split(parsed(std::path::Path::new(one))?);
                    return Ok(Self {
                        parent,
                        items: vec![last],
                        space: None,
                    });
                }
                // Files of several folders have only the desktop in common,
                // and that is a list with nothing in it.
                let all = names.iter().map(std::path::Path::new);
                let items: Vec<_> = all.filter_map(|p| parsed(p).ok()).collect();
                if items.is_empty() {
                    return Err(ERROR_FILE_NOT_FOUND.into());
                }
                return Ok(Self {
                    parent: vec![0, 0],
                    items,
                    space: None,
                });
            }
            let parent = parsed(folder)?;
            let within: IShellFolder = SHBindToObject(None, list(&parent), None)?;
            let one = |name: &std::ffi::OsString| {
                let mut out = std::ptr::null_mut();
                let name = HSTRING::from(name.as_os_str());
                let none = HWND::default();
                within
                    .ParseDisplayName(none, None, &name, None, &mut out, std::ptr::null_mut())
                    .ok()?;
                Some(taken(out))
            };
            let items: Vec<_> = names.iter().filter_map(one).collect();
            if items.is_empty() {
                return Err(ERROR_FILE_NOT_FOUND.into());
            }
            Ok(Self {
                parent,
                items,
                space: None,
            })
        }
    }
    fn each(&self) -> Vec<*const ITEMIDLIST> {
        self.items.iter().map(|i| list(i)).collect()
    }
    /// What the old kind is given.
    pub fn data(&self) -> Result<IDataObject> {
        unsafe { SHCreateDataObject(Some(list(&self.parent)), Some(&self.each()), None) }
    }
    /// What the new kind is given.
    pub fn array(&self) -> Result<IShellItemArray> {
        let whole: Vec<Vec<u8>> = self
            .items
            .iter()
            .map(|i| {
                // A list ends with an empty part of two bytes.
                let mut all = self.parent[..self.parent.len() - 2].to_vec();
                all.extend(i);
                all
            })
            .collect();
        let each: Vec<_> = whole.iter().map(|i| list(i)).collect();
        unsafe { SHCreateShellItemArrayFromIDLists(&each) }
    }
    pub fn space(&self) -> Option<*const ITEMIDLIST> {
        self.space.as_deref().map(list)
    }
}

/// A question, with all that is the same for everybody who is asked.
pub struct Question {
    pub number: u128,
    pub on: Target,
    pub sorts: Sorts,
    pub lists: Lists,
    /// How wide an icon is on the display of the menu.
    pub px: u32,
}
pub enum Answer {
    Rows(Vec<Entry>),
    With(Vec<Program>),
}
/// One of those who add something. It lives on a thread of its own and never
/// leaves it.
pub trait Adds {
    /// Bring its code into the process.
    fn load(&mut self) -> Result<()>;
    fn answer(&mut self, question: &Arc<Question>) -> Result<Answer>;
    /// The menu is closed.
    fn forget(&mut self);
    /// Carry out what an entry of the last answer stands for.
    fn act(&mut self, id: u16, at: (i32, i32)) -> Result<()>;
}
pub enum Job {
    Load,
    Ask(Arc<Question>),
    Forget,
    /// The last thing this thread does: it may have a window open for hours.
    Do(u128, u16, (i32, i32)),
}

fn owned(h: HANDLE) -> OwnedHandle {
    unsafe { OwnedHandle::from_raw_handle(h.0) }
}
/// Wakes one thread.
pub struct Bell(OwnedHandle);
impl Bell {
    pub fn new() -> Result<Self> {
        unsafe { CreateEventW(None, false, false, None) }.map(|h| Self(owned(h)))
    }
    fn raw(&self) -> HANDLE {
        HANDLE(self.0.as_raw_handle())
    }
    pub fn ring(&self) {
        unsafe {
            let _ = SetEvent(self.raw());
        }
    }
    /// Wait for it, and let the windows of this thread live meanwhile. COM
    /// calls into a thread by way of them.
    pub fn wait(&self, milliseconds: u32) {
        unsafe { rest_for(&[self.raw()], milliseconds) }
    }
}
unsafe fn rest_for(handles: &[HANDLE], milliseconds: u32) {
    let handles = Some(handles).filter(|h| !h.is_empty());
    MsgWaitForMultipleObjectsEx(handles, milliseconds, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    let mut msg = MSG::default();
    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}
/// Let the windows of this thread live for a moment.
pub fn rest(milliseconds: u32) {
    unsafe { rest_for(&[], milliseconds) }
}
/// Something was carried out. It may open a window a little later, and that
/// lives on this thread until somebody closes it.
pub fn stay_for_windows() {
    let begun = Instant::now();
    while begun.elapsed() < AFTER || has_windows(true) {
        rest(200)
    }
}

/// What all threads of the guest share.
pub struct Hall {
    pipe: Arc<Pipe>,
    gate: Mutex<()>,
    /// Only one of them runs at a time, to find out who ends the process.
    pub alone: AtomicBool,
    turn: Mutex<()>,
    /// Things that were chosen and are not over.
    pub busy: AtomicUsize,
}
impl Hall {
    pub fn new(pipe: Arc<Pipe>) -> Self {
        Self {
            pipe,
            gate: Mutex::default(),
            alone: AtomicBool::new(false),
            turn: Mutex::default(),
            busy: AtomicUsize::new(0),
        }
    }
    pub fn say(&self, number: u128, hear: &Hear) {
        let Some(bytes) = hear.frame(number) else {
            return;
        };
        let _gate = self.gate.lock().unwrap();
        // When nobody hears, the thread that reads finds that out.
        let _ = self.pipe.write(&bytes, Instant::now() + HEARS);
    }
    /// Whether a window of Files is in front, or none is.
    pub fn is_in_front(&self) -> bool {
        let mut of = 0;
        let front = unsafe { GetForegroundWindow() };
        unsafe { GetWindowThreadProcessId(front, Some(&mut of)) };
        front.is_invalid() || of == self.pipe.other
    }
    /// Files may come to the front again, though it is this process that is
    /// there now.
    pub fn give_way(&self) {
        unsafe {
            let _ = AllowSetForegroundWindow(self.pipe.other);
        }
    }
    /// Blocks until Files has a wish. None once it is gone.
    pub fn next(&self) -> Option<(u128, Say)> {
        let day = Duration::from_secs(86_400);
        loop {
            let read = &mut |into: &mut [u8]| loop {
                match self.pipe.read(into, Instant::now() + day) {
                    Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                    r => break r,
                }
            };
            // One of a kind this program does not know is passed over.
            if let (number, Some(say)) = Say::next(read).ok()? {
                return Some((number, say));
            }
        }
    }
    /// Run something of somebody else's, and tell Files before and after.
    pub fn step<T>(
        &self,
        (number, slot): (u128, u16),
        step: Step,
        who: &Who,
        work: impl FnOnce() -> T,
    ) -> T {
        let alone = self.alone.load(Ordering::Relaxed) && step != Step::Does;
        let _turn = alone.then(|| self.turn.lock().unwrap());
        self.say(number, &Hear::Begins(slot, step, who.clone()));
        let out = work();
        self.say(number, &Hear::Ends(slot, step));
        out
    }
}

struct Queue {
    jobs: Mutex<VecDeque<Job>>,
    bell: Bell,
}
/// The way to such a thread.
#[derive(Clone)]
pub struct Cell(Arc<Queue>);
impl Cell {
    /// Start one. `made` is called on the new thread.
    pub fn start(
        hall: Arc<Hall>,
        slot: u16,
        who: Who,
        made: impl FnOnce() -> Box<dyn Adds> + Send + 'static,
    ) -> Result<Self> {
        let queue = Arc::new(Queue {
            jobs: Mutex::default(),
            bell: Bell::new()?,
        });
        let own = queue.clone();
        std::thread::Builder::new()
            .name(format!("guest {}", who.name))
            .spawn(move || unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                live(&hall, slot, &who, made(), &own);
                CoUninitialize()
            })
            .map_err(|e| windows::core::Error::new(E_FAIL, e.to_string()))?;
        Ok(Self(queue))
    }
    pub fn put(&self, job: Job) {
        self.0.jobs.lock().unwrap().push_back(job);
        self.0.bell.ring()
    }
}
fn live(hall: &Hall, slot: u16, who: &Who, mut one: Box<dyn Adds>, queue: &Queue) {
    let mut loaded = false;
    let mut load = |one: &mut Box<dyn Adds>, number| {
        // One that cannot be loaded says so each time, and adds nothing.
        loaded = loaded || {
            let ok = hall.step((number, slot), Step::Loads, who, || one.load());
            ok.is_ok()
        };
        loaded
    };
    loop {
        let job = queue.jobs.lock().unwrap().pop_front();
        match job {
            None => queue.bell.wait(INFINITE),
            Some(Job::Load) => {
                load(&mut one, 0);
            }
            Some(Job::Ask(q)) => {
                let newer = |j: &Job| matches!(j, Job::Ask(_));
                if queue.jobs.lock().unwrap().iter().any(newer) {
                    // Nobody waits for this one any more.
                    continue;
                }
                let there = load(&mut one, q.number);
                let answer = there.then(|| {
                    let at = (q.number, slot);
                    hall.step(at, Step::Answers, who, || one.answer(&q))
                });
                let hear = match answer {
                    Some(Ok(Answer::Rows(mut rows))) => {
                        number(&mut rows, slot);
                        Hear::Found(slot, rows)
                    }
                    Some(Ok(Answer::With(mut all))) => {
                        for p in &mut all {
                            p.id |= u32::from(slot) << 16
                        }
                        Hear::With(all)
                    }
                    _ => Hear::Found(slot, vec![]),
                };
                hall.say(q.number, &hear)
            }
            Some(Job::Forget) => one.forget(),
            Some(Job::Do(number, id, at)) => {
                let done = hall.step((number, slot), Step::Does, who, || one.act(id, at));
                if let Err(e) = done {
                    eprintln!("Files: {}: {e}", who.name)
                }
                stay_for_windows();
                hall.busy.fetch_sub(1, Ordering::Relaxed);
                return;
            }
        }
    }
}
/// The numbers of rows are one's own. With the thread's they are the guest's.
fn number(rows: &mut [Entry], slot: u16) {
    for row in rows {
        row.id |= u32::from(slot) << 16;
        number(&mut row.more, slot)
    }
}
/// Whether somebody can see a window of this process, or of this thread.
pub fn has_windows(of_thread: bool) -> bool {
    unsafe extern "system" fn seen(hwnd: HWND, found: LPARAM) -> BOOL {
        let mut process = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut process));
        let own = process == GetCurrentProcessId();
        // Windows puts some of its own into a process that nobody can see or
        // be in: they are empty, or never have the keyboard.
        let shown = || {
            let how = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let mut at = RECT::default();
            let _ = GetWindowRect(hwnd, &mut at);
            let empty = at.right <= at.left || at.bottom <= at.top;
            how & WS_EX_NOACTIVATE.0 == 0 && !empty
        };
        // A menu is closed with whatever it belongs to. One that stays open
        // without that hangs, and is nothing to wait for.
        let menu = || {
            let mut name = [0; 8];
            let n = GetClassNameW(hwnd, &mut name) as usize;
            name[..n] == *windows::core::w!("#32768").as_wide()
        };
        if own && IsWindowVisible(hwnd).as_bool() && shown() && !menu() {
            *(found.0 as *mut bool) = true;
            return false.into();
        }
        true.into()
    }
    let mut found = false;
    let to = LPARAM(&raw mut found as isize);
    unsafe {
        if of_thread {
            let _ = EnumThreadWindows(GetCurrentThreadId(), Some(seen), to);
        } else {
            let _ = EnumWindows(Some(seen), to);
        }
    }
    found
}
/// Something without a picture for a dialog to belong to, where the menu
/// was. No window of Files is ever given away.
pub struct Owner(pub HWND);
impl Owner {
    pub fn at((x, y): (i32, i32)) -> Result<Self> {
        let made = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                windows::core::w!("Static"),
                PCWSTR::null(),
                WS_POPUP,
                x,
                y,
                0,
                0,
                None,
                None,
                None,
                None,
            )
        };
        made.map(Self)
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}
