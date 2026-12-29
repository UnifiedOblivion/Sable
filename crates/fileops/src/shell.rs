//! The bridge to Windows' own engine, `IFileOperation`.
//!
//! What it is known to get wrong is caught here (research/shell.md 2.3): names
//! it would take for others never reach it, a delete that would destroy is
//! refused in the sink, a taken name is never overwritten, and the result of
//! each item is what counts, not the one of the whole.
use crate::{
    names::*,
    sys::{
        Arrived, Binned, Call, Fault, Folder, May, Order, Res, Still, ToldOfAll, IN_A_ROW,
        NO_ANSWER, NO_BIN, REFUSED, UNTRIED,
    },
};
use platform_win::turn::Turn;
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::*},
        mpsc::*,
        Arc, Mutex,
    },
    time::Duration,
};
use windows::{
    core::{implement, Ref, Result, HRESULT, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        System::Com::*,
        UI::Shell::{PropertiesSystem::*, *},
    },
};

/// One order, with nothing borrowed, for the thread that runs it.
#[derive(Clone)]
struct Item {
    kind: Kind,
    from: PathBuf,
    /// The folder it goes to, and the name there.
    to: Option<PathBuf>,
    name: Vec<u16>,
}
impl Item {
    /// One of its two paths would mean another file to Windows' engine. The
    /// planner knows as well; nothing passes here that it might have missed.
    fn is_read_as_another(&self) -> bool {
        use std::os::windows::ffi::OsStringExt;
        let name = || std::ffi::OsString::from_wide(&self.name);
        let folder = self.to.as_deref().or(self.from.parent());
        let to = folder
            .filter(|_| self.kind != Kind::Recycle)
            .map(|t| t.join(name()));
        shell_reads_another(&self.from) || to.is_some_and(|to| shell_reads_another(&to))
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Copy,
    Move,
    Rename,
    Recycle,
}
/// What the sink was told about one item: a result, and what it became.
type Said = (HRESULT, Option<PathBuf>);
struct Task {
    items: Vec<Item>,
    asking: bool,
    shared: Arc<Shared>,
    answer: Sender<Vec<Option<Said>>>,
}
struct Shared {
    done: AtomicU64,
    /// How many items have an answer.
    said: AtomicU32,
    stop: AtomicBool,
    /// Asked before every item, and in the middle of a large one.
    still: Still,
    /// It has said no.
    refused: AtomicBool,
    /// Counted on from one queue to the next.
    row: Arc<InARow>,
}
/// Orders that failed one after the other, because the drive could not read or
/// write what they are about.
#[derive(Default)]
pub struct InARow(AtomicU32);
impl InARow {
    pub fn saw(&self, code: Option<u32>) {
        match code.map(|code| Fault::new(Call::Shell, code)) {
            None => self.0.store(0, Relaxed),
            Some(f) if f.is_the_drive() => {
                self.0.fetch_add(1, Relaxed);
            }
            Some(_) => {}
        }
    }
    /// Nothing more is begun.
    pub fn over(&self) -> bool {
        self.0.load(Relaxed) >= IN_A_ROW
    }
}
impl Shared {
    fn new(still: Still, row: Arc<InARow>) -> Arc<Self> {
        Arc::new(Self {
            done: AtomicU64::new(0),
            said: AtomicU32::new(0),
            stop: AtomicBool::new(false),
            still,
            refused: AtomicBool::new(false),
            row,
        })
    }
    /// Once it was refused, this queue is over.
    fn goes_on(&self) -> bool {
        if !(self.still)() {
            self.refused.store(true, Relaxed)
        }
        !self.refused.load(Relaxed)
    }
}

/// An apartment for this thread, in a COM that stays up as long as the process.
///
/// No thread of the worker lives as long as it does. When the last one with an
/// apartment ended while the next one asked the shell for something, COM
/// answered that it was stopping, and a library of Windows ended the whole
/// process over that (measured: within a minute of one after the other).
pub fn apartment() -> platform_win::Apartment {
    static UP: std::sync::Once = std::sync::Once::new();
    // Never given back. Should it fail, all is as it was without it.
    UP.call_once(|| {
        let _ = unsafe { CoIncrementMTAUsage() };
    });
    platform_win::Apartment::enter()
}

/// Threads that Windows' engine may run on, kept for the next order. It wants
/// an apartment of its own, and making one each time would load and unload
/// the shell's libraries.
#[derive(Default)]
pub struct Shell(Mutex<Vec<Sender<Task>>>);
impl Shell {
    fn thread() -> Sender<Task> {
        let (to, tasks) = channel::<Task>();
        std::thread::spawn(move || {
            let _own = apartment();
            for task in tasks {
                let said = perform(&task.items, task.asking, &task.shared);
                let _ = task.answer.send(said);
            }
        });
        to
    }
    /// One result for each order. `seen` opens what the bin's report names.
    /// From the moment that `still` says no, no item is begun, and all without
    /// an answer have been refused.
    pub fn run(
        &self,
        orders: &[Order],
        asking: bool,
        told: ToldOfAll,
        may: May,
        still: Still,
        seen: &dyn Fn(&Folder, &Path) -> Option<Binned>,
    ) -> Vec<Res<Arrived>> {
        let fault = |code| Fault::new(Call::Shell, code);
        let mut results: Vec<Option<Res<Arrived>>> = orders.iter().map(|_| None).collect();
        let mut items = vec![];
        for (n, order) in orders.iter().enumerate() {
            let join = |f: &Folder, n: &Name| plain(&f.dos.join(n.os()));
            let item = match order {
                Order::Copy {
                    from: (f, n),
                    to: (t, new),
                } => Item {
                    kind: Kind::Copy,
                    from: join(f, n),
                    to: Some(plain(&t.dos)),
                    name: new.units().into(),
                },
                Order::Rename {
                    from: (a, from),
                    to: (b, to),
                } => {
                    if a.volume.id != b.volume.id {
                        results[n] = Some(Err(fault(ERROR_NOT_SAME_DEVICE.0)));
                        continue;
                    }
                    let here = a.place == b.place;
                    let kind = if here { Kind::Rename } else { Kind::Move };
                    Item {
                        kind,
                        from: join(a, from),
                        to: (!here).then(|| plain(&b.dos)),
                        name: to.units().into(),
                    }
                }
                Order::Recycle { at, name } => Item {
                    kind: Kind::Recycle,
                    from: join(at, name),
                    to: None,
                    name: vec![],
                },
                Order::Restore { bin, to: (t, name) } => {
                    // The bin lies on the drive of the folder it goes back to.
                    let drive: PathBuf = t.dos.components().take(2).collect();
                    let rest: PathBuf = bin.components().skip(2).collect();
                    Item {
                        kind: Kind::Move,
                        from: plain(&drive.join(rest)),
                        to: Some(plain(&t.dos)),
                        name: name.units().into(),
                    }
                }
            };
            if item.is_read_as_another() {
                results[n] = Some(Err(fault(ERROR_INVALID_NAME.0)));
            } else {
                items.push((n, item));
            }
        }
        let mut again = items;
        // A refusal ends the queue, so the rest is queued again, as long as
        // each round brings at least one answer.
        let row = Arc::<InARow>::default();
        while !again.is_empty() {
            if row.over() {
                for (n, _) in &again {
                    results[*n] = Some(Err(fault(UNTRIED)))
                }
                break;
            }
            // One kind at a time: the flags are for all of a queue.
            let kind = again[0].1.kind;
            let (now, later): (Vec<_>, Vec<_>) = again.into_iter().partition(|i| i.1.kind == kind);
            // Nobody waits for a copy. Whoever can still say no is asked while
            // this waits, and once more when nothing is in the way any more.
            let shared = Shared::new(still.clone(), row.clone());
            let waits = || shared.goes_on() && may(true);
            let turn = (kind != Kind::Copy).then(|| Turn::take(waits));
            if matches!(turn, Some(None)) || !shared.goes_on() || !may(false) {
                let why = if shared.goes_on() {
                    ERROR_CANCELLED.0
                } else {
                    REFUSED
                };
                for (n, _) in now.iter().chain(&later) {
                    results[*n] = Some(Err(fault(why)))
                }
                break;
            }
            let before = results.iter().flatten().count() as u32;
            let told = |bytes, said| told(bytes, before + said);
            let all = now.iter().map(|i| i.1.clone()).collect();
            let (said, stopped) = self.once(all, asking, shared.clone(), &told);
            let refused = shared.refused.load(Relaxed);
            // Those were not begun, and the one it stopped at was not done.
            let untried = row.over();
            again = later;
            let stuck = stopped || said.iter().all(Option::is_none);
            for ((n, item), said) in now.into_iter().zip(said) {
                results[n] = match said {
                    // Whoever breaks off is told so for the item it was at.
                    None if refused => Some(Err(fault(REFUSED))),
                    Some((hr, _)) if refused && is_broken_off(hr) => Some(Err(fault(REFUSED))),
                    None if untried => Some(Err(fault(UNTRIED))),
                    Some((hr, _)) if untried && is_broken_off(hr) => Some(Err(fault(UNTRIED))),
                    Some((hr, _)) if hr.is_err() => Some(Err(fault(hr.0 as u32))),
                    Some((_, at)) => {
                        Some(arrived(&orders[n], at, seen).ok_or(fault(ERROR_FILE_NOT_FOUND.0)))
                    }
                    None if stopped => Some(Err(fault(COPYENGINE_E_USER_CANCELLED.0 as u32))),
                    None if stuck => Some(Err(fault(NO_ANSWER))),
                    None => {
                        again.push((n, item));
                        continue;
                    }
                };
            }
        }
        results
            .into_iter()
            .map(|r| r.expect("every order has an answer"))
            .collect()
    }
    /// The answers, and whether the user stopped it.
    fn once(
        &self,
        items: Vec<Item>,
        asking: bool,
        shared: Arc<Shared>,
        told: ToldOfAll,
    ) -> (Vec<Option<Said>>, bool) {
        let count = items.len();
        let thread = self.0.lock().unwrap().pop().unwrap_or_else(Self::thread);
        let (answer, wait) = channel();
        let sent = thread.send(Task {
            items,
            asking,
            shared: shared.clone(),
            answer,
        });
        if sent.is_err() {
            return (vec![None; count], false);
        }
        loop {
            match wait.recv_timeout(Duration::from_millis(50)) {
                Ok(said) => {
                    self.0.lock().unwrap().push(thread);
                    return (said, shared.stop.load(Relaxed));
                }
                Err(RecvTimeoutError::Timeout) => {
                    if !told(shared.done.load(Relaxed), shared.said.load(Relaxed)) {
                        shared.stop.store(true, Relaxed)
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return (vec![None; count], false),
            }
        }
    }
}
/// What Windows says about an item that did not go on because we said no.
fn is_broken_off(hr: HRESULT) -> bool {
    let all = [E_ABORT, COPYENGINE_E_USER_CANCELLED, COPYENGINE_E_CANCELLED];
    all.contains(&hr) || hr == ERROR_CANCELLED.to_hresult()
}
fn arrived(
    order: &Order,
    at: Option<PathBuf>,
    seen: &dyn Fn(&Folder, &Path) -> Option<Binned>,
) -> Option<Arrived> {
    match order {
        Order::Recycle { at: folder, .. } => seen(folder, &at?).map(Arrived::Binned),
        _ => Name::of(&at?).map(Arrived::Named),
    }
}

fn text(it: Option<&IShellItem>, form: SIGDN) -> Option<PathBuf> {
    unsafe {
        let p: PWSTR = it?.GetDisplayName(form).ok()?;
        let s: std::ffi::OsString = std::os::windows::ffi::OsStringExt::from_wide(p.as_wide());
        CoTaskMemFree(Some(p.0.cast()));
        Some(s.into())
    }
}
struct Log {
    /// Items still to be told of, by their path.
    wait: HashMap<Vec<u16>, VecDeque<usize>>,
    said: Vec<Option<Said>>,
    shared: Arc<Shared>,
}
impl Log {
    /// Windows may add `\\?\` to a long path.
    fn key(path: &Path) -> Vec<u16> {
        fold(&wide(plain(path).as_os_str()))
    }
    /// A long path can also come back with short names. Ask the very item
    /// queued, while even a file about to be moved is still there.
    fn expect(&mut self, n: usize, path: &Path, item: &IShellItem) {
        let key = Self::key(path);
        if key.len() >= MAX_PATH as usize {
            if let Some(other) = text(Some(item), SIGDN_FILESYSPATH).map(|p| Self::key(&p)) {
                if other != key {
                    self.wait.entry(other).or_default().push_back(n);
                }
            }
        }
        self.wait.entry(key).or_default().push_back(n);
    }
    fn waiting(&mut self, path: &Path) -> Option<usize> {
        let wait = self.wait.get_mut(&Self::key(path))?;
        // Its other name may already have answered for this order.
        while let Some(n) = wait.pop_front() {
            if self.said[n].is_none() {
                return Some(n);
            }
        }
        None
    }
    fn say(&mut self, item: &Ref<IShellItem>, hr: HRESULT, new: Option<PathBuf>) {
        // What lies inside of an item is told of too, and is not asked about.
        let mut paths = [SIGDN_FILESYSPATH, SIGDN_DESKTOPABSOLUTEPARSING]
            .into_iter()
            .filter_map(|form| text(item.as_ref(), form));
        if let Some(n) = paths.find_map(|p| self.waiting(&p)) {
            self.said[n] = Some((hr, new));
            self.shared.said.fetch_add(1, Relaxed);
            self.shared.row.saw(hr.is_err().then_some(hr.0 as u32));
        }
    }
}
#[implement(IFileOperationProgressSink)]
struct Sink(Rc<RefCell<Log>>);
impl Sink {
    fn named(&self, item: &Ref<IShellItem>, hr: HRESULT, new: &Ref<IShellItem>) -> Result<()> {
        // Only the new name matters here. Asking for the whole path can
        // shorten it too, including the temporary name we need to check.
        let new = text(new.as_ref(), SIGDN_PARENTRELATIVEPARSING)
            .or_else(|| text(new.as_ref(), SIGDN_FILESYSPATH));
        self.0.borrow_mut().say(item, hr, new);
        Ok(())
    }
    /// The last moment before an item is touched. A no ends the whole queue.
    fn pre(&self) -> Result<()> {
        let shared = self.0.borrow().shared.clone();
        if shared.goes_on() && !shared.row.over() {
            Ok(())
        } else {
            Err(E_ABORT.into())
        }
    }
}
type R<'a> = Ref<'a, IShellItem>;
impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: R, _: &PCWSTR) -> Result<()> {
        self.pre()
    }
    fn PostRenameItem(&self, _: u32, i: R, _: &PCWSTR, hr: HRESULT, new: R) -> Result<()> {
        self.named(&i, hr, &new)
    }
    fn PreMoveItem(&self, _: u32, _: R, _: R, _: &PCWSTR) -> Result<()> {
        self.pre()
    }
    fn PostMoveItem(&self, _: u32, i: R, _: R, _: &PCWSTR, hr: HRESULT, new: R) -> Result<()> {
        self.named(&i, hr, &new)
    }
    fn PreCopyItem(&self, _: u32, _: R, _: R, _: &PCWSTR) -> Result<()> {
        self.pre()
    }
    fn PostCopyItem(&self, _: u32, i: R, _: R, _: &PCWSTR, hr: HRESULT, new: R) -> Result<()> {
        self.named(&i, hr, &new)
    }
    /// The last moment to say no. Without this mark the item would not go to
    /// the bin but be destroyed, whatever was asked for.
    fn PreDeleteItem(&self, flags: u32, i: R) -> Result<()> {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            self.0.borrow_mut().say(&i, HRESULT(NO_BIN as i32), None);
            return Err(E_ABORT.into());
        }
        self.pre()
    }
    fn PostDeleteItem(&self, _: u32, i: R, hr: HRESULT, new: R) -> Result<()> {
        let new = text(new.as_ref(), SIGDN_FILESYSPATH);
        self.0.borrow_mut().say(&i, hr, new);
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: R, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: R,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: R,
    ) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}
/// A progress window that is never shown. It is how Windows' engine can be
/// asked to stop in the middle of a file.
#[implement(IOperationsProgressDialog)]
struct Unseen(Arc<Shared>);
impl IOperationsProgressDialog_Impl for Unseen_Impl {
    fn StartProgressDialog(&self, _: HWND, _: u32) -> Result<()> {
        Ok(())
    }
    fn StopProgressDialog(&self) -> Result<()> {
        Ok(())
    }
    fn SetOperation(&self, _: SPACTION) -> Result<()> {
        Ok(())
    }
    fn SetMode(&self, _: u32) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u64, _: u64, size: u64, _: u64, _: u64, _: u64) -> Result<()> {
        self.0.done.store(size, Relaxed);
        Ok(())
    }
    fn UpdateLocations(&self, _: R, _: R, _: R) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
    fn GetMilliseconds(&self, a: *mut u64, b: *mut u64) -> Result<()> {
        unsafe {
            for p in [a, b] {
                if !p.is_null() {
                    *p = 0
                }
            }
        }
        Ok(())
    }
    fn GetOperationStatus(&self) -> Result<PDOPSTATUS> {
        Ok(if self.0.stop.load(Relaxed) || !self.0.goes_on() {
            PDOPS_CANCELLED
        } else {
            PDOPS_RUNNING
        })
    }
}

/// One queue on this thread. No answer for an item means it was never begun.
fn perform(items: &[Item], asking: bool, shared: &Arc<Shared>) -> Vec<Option<Said>> {
    let log = Rc::new(RefCell::new(Log {
        wait: HashMap::new(),
        said: vec![None; items.len()],
        shared: shared.clone(),
    }));
    let run = || -> Result<()> {
        unsafe {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            // No window, no question, and no code of other programs. A taken
            // name gets another one: without that flag it would be replaced.
            let mut flags = FOF_SILENT
                | FOF_NOERRORUI
                | FOF_NOCONFIRMMKDIR
                | FOF_NOCONFIRMATION
                | FOFX_NOCOPYHOOKS;
            flags |= if items[0].kind == Kind::Recycle {
                FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE
            } else {
                // Not FOFX_PRESERVEFILEEXTENSIONS: with it, a rename of `a.txt`
                // to `a.md` gives `a.txt` again. Measured.
                FOF_RENAMEONCOLLISION
            };
            if asking {
                flags |= FOFX_SHOWELEVATIONPROMPT
            }
            op.SetOperationFlags(flags)?;
            let sink: IFileOperationProgressSink = Sink(log.clone()).into();
            op.Advise(&sink)?;
            let unseen: IOperationsProgressDialog = Unseen(shared.clone()).into();
            op.SetProgressDialog(&unseen)?;
            let parse = |p: &Path| {
                SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(p.as_os_str()), None)
            };
            let mut folders: HashMap<&Path, IShellItem> = HashMap::new();
            for (n, item) in items.iter().enumerate() {
                let name = HSTRING::from_wide(&item.name);
                let mut queue = || -> Result<()> {
                    let from = parse(&item.from)?;
                    log.borrow_mut().expect(n, &item.from, &from);
                    let to = match &item.to {
                        Some(to) if !folders.contains_key(&**to) => {
                            folders.entry(to).or_insert(parse(to)?).clone()
                        }
                        Some(to) => folders[&**to].clone(),
                        None => from.clone(),
                    };
                    match item.kind {
                        Kind::Copy => op.CopyItem(&from, &to, &name, None),
                        Kind::Move => op.MoveItem(&from, &to, &name, None),
                        Kind::Rename => op.RenameItem(&from, &name, None),
                        Kind::Recycle => op.DeleteItem(&from, None),
                    }
                };
                if let Err(e) = queue() {
                    log.borrow_mut().said[n] = Some((e.code(), None));
                }
            }
            op.PerformOperations()
        }
    };
    let ended = run();
    let mut said = log.take_said();
    // Nothing was begun at all: that is the answer for every item.
    if let (Err(e), true) = (&ended, said.iter().all(Option::is_none)) {
        said.fill(Some((e.code(), None)));
    }
    said
}
trait TakeSaid {
    fn take_said(&self) -> Vec<Option<Said>>;
}
impl TakeSaid for Rc<RefCell<Log>> {
    fn take_said(&self) -> Vec<Option<Said>> {
        std::mem::take(&mut self.borrow_mut().said)
    }
}

/// A rename by a program that is not Sable and knows nothing of turns.
#[cfg(test)]
pub fn by_another_program(from: &Path, name: &str) {
    let _own = apartment();
    let item = Item {
        kind: Kind::Rename,
        from: from.to_owned(),
        to: None,
        name: name.encode_utf16().collect(),
    };
    let shared = Shared::new(Arc::new(|| true), Arc::default());
    let said = perform(&[item], false, &shared);
    assert!(
        matches!(&said[..], [Some((hr, _))] if hr.is_ok()),
        "{said:?}"
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lab::Room;

    /// Give the sink a short spelling even on volumes without DOS aliases.
    #[test]
    fn two_spellings_give_one_answer_per_order() {
        let room = Room::new("sink-long");
        let short = room.at("LETTER~1.TXT");
        let long = room.at(&"folder\\".repeat(40)).join("a letter.txt");
        std::fs::write(&short, b"x").unwrap();
        let _own = apartment();
        let item: IShellItem =
            unsafe { SHCreateItemFromParsingName(&HSTRING::from(short.as_os_str()), None) }
                .unwrap();
        let mut log = Log {
            wait: HashMap::new(),
            said: vec![None; 2],
            shared: Shared::new(Arc::new(|| true), Arc::default()),
        };
        log.expect(0, &long, &item);
        log.expect(1, &long, &item);
        let log = Rc::new(RefCell::new(log));
        let sink: IFileOperationProgressSink = Sink(log.clone()).into();
        unsafe { sink.PostCopyItem(0, &item, None, PCWSTR::null(), E_FAIL, None) }.unwrap();
        let mut log = log.borrow_mut();
        assert_eq!(log.said, [Some((E_FAIL, None)), None]);
        assert_eq!(log.waiting(&long.join("child")), None);
        assert_eq!(log.waiting(&verbatim(&long).unwrap()), Some(1));
    }

    /// The last net before a file is destroyed in place of going to the bin.
    /// The sink is asked just as Windows' engine asks it, and nothing goes
    /// anywhere. That Windows does ask it is in `tests::measure`.
    #[test]
    fn what_would_be_destroyed_is_refused() {
        let room = Room::new("sink");
        let at = room.at("f");
        std::fs::write(&at, b"x").unwrap();
        let _own = apartment();
        let log = Rc::new(RefCell::new(Log {
            wait: HashMap::from([(Log::key(&at), [0].into())]),
            said: vec![None],
            shared: Shared::new(Arc::new(|| true), Arc::default()),
        }));
        let sink: IFileOperationProgressSink = Sink(log.clone()).into();
        let item: IShellItem =
            unsafe { SHCreateItemFromParsingName(&HSTRING::from(at.as_os_str()), None) }.unwrap();
        let ask = |flags: i32| unsafe { sink.PreDeleteItem(flags as u32, &item) };
        assert!(ask(TSF_DELETE_RECYCLE_IF_POSSIBLE.0).is_ok());
        assert_eq!(log.borrow().said, [None], "it goes to the bin");
        assert!(ask(TSF_NORMAL.0).is_err());
        let said = log.take_said();
        assert_eq!(said, [Some((HRESULT(NO_BIN as i32), None))]);
    }
    /// B-2: so many in a row that the drive could not read or write, and
    /// Windows' engine hears no before the next one. One that went well, or
    /// that somebody has open, is not one of a row.
    #[test]
    fn no_more_is_begun_on_a_drive_that_fails_for_one_after_the_other() {
        let many = 2 * IN_A_ROW as usize;
        let room = Room::new("sink-row");
        let paths: Vec<_> = (0..many).map(|n| room.at(&n.to_string())).collect();
        paths.iter().for_each(|p| std::fs::write(p, b"x").unwrap());
        let _own = apartment();
        let keys = paths.iter().enumerate();
        let log = Rc::new(RefCell::new(Log {
            wait: keys.map(|(n, p)| (Log::key(p), [n].into())).collect(),
            said: vec![None; many],
            shared: Shared::new(Arc::new(|| true), Arc::default()),
        }));
        let sink: IFileOperationProgressSink = Sink(log.clone()).into();
        let bad = ERROR_IO_DEVICE.to_hresult();
        let busy = ERROR_SHARING_VIOLATION.to_hresult();
        let mut said = [bad, busy, S_OK].into_iter().chain([bad; 7]);
        let mut begun = 0;
        for path in &paths {
            let item: IShellItem =
                unsafe { SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None) }
                    .unwrap();
            let flags = TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32;
            if unsafe { sink.PreDeleteItem(flags, &item) }.is_err() {
                break;
            }
            begun += 1;
            let hr = said.next().unwrap_or(bad);
            unsafe { sink.PostDeleteItem(flags, &item, hr, None) }.unwrap()
        }
        // One, one that is busy, one that went well, and then a row.
        assert_eq!(begun, 3 + IN_A_ROW);
    }
}
