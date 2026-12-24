//! `sable.exe --files-guest`: the one process in which other makers' code
//! runs. It has no window of its own and does nothing by itself. It ends with
//! the last window of Files, and whenever Files does.
use super::{
    cell::{has_windows, Adds, Bell, Cell, Hall, Job, Lists, Question},
    end, errands,
    known::{self, Extension, Kind},
    others,
    programs::Programs,
    talk::{Hear, Say, Step, Target, Who},
    verbs::Verbs,
    whole::{self, Show},
};
use platform_win::{pipe, Apartment, Process};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        atomic::{AtomicU16, AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};
use windows::Win32::System::{Diagnostics::Debug::*, Threading::*};

/// How long Files may take to answer the first call.
const COMES: Duration = Duration::from_secs(10);
/// Something that was chosen, shows no window and does not end is left behind
/// after this long.
pub const LOST: Duration = Duration::from_secs(if cfg!(test) { 8 } else { 60 });

/// The thread that finds out who is to be asked. It is not one of them.
const FINDER: u16 = 0;

type Made = (u128, Kind);
struct Guest {
    hall: Arc<Hall>,
    slots: AtomicU16,
    cells: Mutex<Cells>,
    left: Mutex<HashSet<u128>>,
    /// Counts the questions, so that one that is over is not looked into.
    asked: AtomicU64,
}
#[derive(Default)]
struct Cells {
    others: HashMap<Made, (u16, Cell)>,
    verbs: Option<(u16, Cell)>,
    programs: Option<(u16, Cell)>,
}
impl Cells {
    fn all(&self) -> impl Iterator<Item = &(u16, Cell)> {
        let own = self.verbs.iter().chain(&self.programs);
        self.others.values().chain(own)
    }
    /// Take a thread out of the list: it is asked nothing any more.
    fn take(&mut self, slot: u16) -> Option<Cell> {
        for one in [&mut self.verbs, &mut self.programs] {
            if let Some((_, cell)) = one.take_if(|c| c.0 == slot) {
                return Some(cell);
            }
        }
        let made = self.others.iter().find(|o| o.1 .0 == slot).map(|o| *o.0)?;
        self.others.remove(&made).map(|c| c.1)
    }
}
enum Find {
    /// Bring everything in that most menus need, before there is one.
    Warm,
    Ask(u64, u128, Target, u16),
    With(u64, u128, PathBuf, u16),
}

impl Guest {
    /// The number of a thread that is about to start.
    fn slot(&self) -> u16 {
        self.slots.fetch_add(1, Ordering::Relaxed)
    }
    fn start(
        &self,
        who: Who,
        made: impl FnOnce() -> Box<dyn Adds> + Send + 'static,
    ) -> Option<(u16, Cell)> {
        let slot = self.slot();
        let cell = Cell::start(self.hall.clone(), slot, who, made);
        cell.inspect_err(|e| eprintln!("Files: a guest's thread: {e}"))
            .ok()
            .map(|c| (slot, c))
    }
    /// The threads of all who add something to a menu for this, and who of
    /// them is left out.
    fn those_for(&self, sorts: &known::Sorts) -> (Vec<(u16, Cell)>, Vec<u128>) {
        // This opens the library of each of them, and one may lie on a drive
        // that does not answer. Nobody else waits for that.
        let all = known::extensions(sorts);
        let left = self.left.lock().unwrap().clone();
        let mut cells = self.cells.lock().unwrap();
        let (mut out, mut not) = (vec![], vec![]);
        for one in all {
            if left.contains(&one.who.class) {
                not.push(one.who.class);
                continue;
            }
            let made = (one.who.class, one.kind);
            if let Some(there) = cells.others.get(&made) {
                out.push(there.clone());
                continue;
            }
            let of: Extension = one.clone();
            if let Some(cell) = self.start(one.who, move || others::made(&of)) {
                cells.others.insert(made, cell.clone());
                out.push(cell)
            }
        }
        if cells.verbs.is_none() {
            cells.verbs = self.start(Who::default(), || Box::<Verbs>::default())
        }
        out.extend(cells.verbs.clone());
        (out, not)
    }
    fn find(&self, what: Find) {
        match what {
            Find::Warm => {
                // The first menu of a process takes half a second, most of it
                // Windows loading itself. It is made of this program and its
                // folder, for nobody.
                let program = std::env::current_exe().unwrap_or_default();
                let folder = program.parent().unwrap_or(&program);
                for on in [
                    Target::one(&program, false),
                    Target::one(folder, true),
                    Target::Space(folder.into()),
                ] {
                    let sorts = known::sorts(&on);
                    let cells = self.those_for(&sorts).0;
                    cells.iter().for_each(|c| c.1.put(Job::Load));
                    // Somebody asks by now, and that is as good.
                    if self.asked.load(Ordering::Relaxed) > 0 {
                        continue;
                    }
                    let Ok(lists) = Lists::of(&on) else { continue };
                    let question = Arc::new(Question {
                        number: 0,
                        on,
                        sorts,
                        lists,
                        px: 16,
                    });
                    for (_, cell) in cells {
                        cell.put(Job::Ask(question.clone()))
                    }
                }
            }
            Find::Ask(turn, number, on, px) => {
                if self.asked.load(Ordering::Relaxed) != turn {
                    return;
                }
                let sorts = known::sorts(&on);
                let who = Who::default();
                // A drive that does not answer holds up this one alone.
                let at = (number, FINDER);
                let lists = self.hall.step(at, Step::Answers, &who, || Lists::of(&on));
                let Ok(lists) = lists else {
                    return self.hall.say(number, &Hear::Asks(vec![], vec![]));
                };
                let (cells, left) = self.those_for(&sorts);
                let slots = cells.iter().map(|c| c.0).collect();
                self.hall.say(number, &Hear::Asks(slots, left));
                let question = Arc::new(Question {
                    number,
                    on,
                    sorts,
                    lists,
                    px: px.into(),
                });
                for (_, cell) in cells {
                    cell.put(Job::Ask(question.clone()))
                }
            }
            Find::With(turn, number, path, px) => {
                if self.asked.load(Ordering::Relaxed) != turn {
                    return;
                }
                let on = Target::one(&path, false);
                let at = (number, FINDER);
                let who = Who::default();
                let lists = self.hall.step(at, Step::Answers, &who, || Lists::of(&on));
                let Ok(lists) = lists else {
                    return self.hall.say(number, &Hear::With(vec![]));
                };
                let question = Question {
                    number,
                    sorts: known::sorts(&on),
                    on,
                    lists,
                    px: px.into(),
                };
                let mut cells = self.cells.lock().unwrap();
                if cells.programs.is_none() {
                    cells.programs = self.start(Who::default(), || Box::<Programs>::default())
                }
                match &cells.programs {
                    Some((_, cell)) => cell.put(Job::Ask(Arc::new(question))),
                    None => self.hall.say(number, &Hear::With(vec![])),
                }
            }
        }
    }
    /// Take the wishes of Files until it is gone, or wants this process to go.
    /// Whoever carries them out may hang, and this one hears on.
    fn listen(&self, wishes: &mpsc::Sender<(u128, Say)>) {
        while let Some((number, say)) = self.hall.next() {
            match say {
                Say::Leave => return,
                // It is one of those things from here on, or this process
                // could go before it has begun.
                Say::Do(..) | Say::Whole(..) | Say::Errand(..) => {
                    self.hall.busy.fetch_add(1, Ordering::Relaxed);
                }
                _ => {}
            }
            let _ = wishes.send((number, say));
        }
    }
    fn carry_out(&self, wishes: mpsc::Receiver<(u128, Say)>, finder: &mpsc::Sender<Find>) {
        let mut warm = false;
        for (number, say) in wishes {
            match say {
                Say::Rules { left, alone } => {
                    *self.left.lock().unwrap() = left.into_iter().collect();
                    self.hall.alone.store(alone, Ordering::Relaxed);
                    if !std::mem::replace(&mut warm, true) {
                        let _ = finder.send(Find::Warm);
                    }
                }
                Say::Ask(on, px) => {
                    let turn = self.asked.fetch_add(1, Ordering::Relaxed) + 1;
                    let _ = finder.send(Find::Ask(turn, number, on, px));
                }
                Say::With(path, px) => {
                    let turn = self.asked.load(Ordering::Relaxed);
                    let _ = finder.send(Find::With(turn, number, path, px));
                }
                Say::Forget => {
                    self.asked.fetch_add(1, Ordering::Relaxed);
                    let cells = self.cells.lock().unwrap();
                    cells.all().for_each(|c| c.1.put(Job::Forget))
                }
                Say::Do(id, at) => {
                    let (slot, id) = ((id >> 16) as u16, id as u16);
                    let mut cells = self.cells.lock().unwrap();
                    match cells.take(slot) {
                        Some(cell) => cell.put(Job::Do(number, id, at)),
                        None => {
                            self.hall.busy.fetch_sub(1, Ordering::Relaxed);
                        }
                    }
                    cells.all().for_each(|c| c.1.put(Job::Forget))
                }
                Say::Whole(on, look, mut out) => {
                    let cells = self.cells.lock().unwrap();
                    cells.all().for_each(|c| c.1.put(Job::Forget));
                    out.extend(self.left.lock().unwrap().iter());
                    let show = Show {
                        number,
                        on,
                        look,
                        out,
                    };
                    show.run(self.hall.clone(), self.slot())
                }
                Say::Errand(task, on, at) => {
                    errands::run(self.hall.clone(), (number, self.slot()), task, on, at)
                }
                Say::Leave => return,
            }
        }
    }
}
/// End this process once Files has gone, or `told` says that it is to go. This
/// takes no lock and asks nobody: whatever hangs in here may have any of them.
fn watch(hall: Arc<Hall>, files: u32, told: pipe::End) {
    std::thread::spawn(move || {
        match unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, files) } {
            Ok(files) => told.comes_before(&Process(files)),
            // It has gone already, and whoever listens finds that out.
            Err(_) => told.comes_within(INFINITE),
        };
        whole::close();
        stay(&hall);
        end::end()
    });
}
/// Wait until nothing that was begun is open any more: a dialog of an
/// extension, or Windows' own properties. What hangs without a window is not
/// waited for longer than [`LOST`].
fn stay(hall: &Hall) {
    let mut seen = Instant::now();
    loop {
        let busy = hall.busy.load(Ordering::Relaxed) > 0;
        if has_windows(false) {
            seen = Instant::now()
        } else if !busy || seen.elapsed() > LOST {
            return;
        }
        std::thread::sleep(Duration::from_millis(300))
    }
}
pub fn role() -> crate::AnyResult<()> {
    if pipe::elevated() {
        return Err("Other makers' code never runs as an administrator".into());
    }
    let name = std::env::args().nth(2).ok_or("Files starts this one")?;
    run(&name)
}
/// `name` is the pipe that Files waits at.
pub fn run(name: &str) -> crate::AnyResult<()> {
    unsafe {
        // Windows shows no box about it when an extension crashes. Files
        // names it instead.
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
    }
    end::begins();
    let pipe = pipe::Pipe::connect(name, Instant::now() + COMES)?;
    let (files, told) = (pipe.other, pipe::End::new()?);
    let hall = Arc::new(Hall::new(Arc::new(pipe)));
    watch(hall.clone(), files, told.clone());
    let guest = Arc::new(Guest {
        hall: hall.clone(),
        slots: AtomicU16::new(FINDER + 1),
        cells: Mutex::default(),
        left: Mutex::default(),
        asked: AtomicU64::new(0),
    });
    let (finder, questions) = mpsc::channel();
    let finds = guest.clone();
    std::thread::spawn(move || {
        let _apartment = Apartment::enter();
        questions.into_iter().for_each(|q| finds.find(q))
    });
    let (to, wishes) = mpsc::channel();
    let hand = guest.clone();
    std::thread::spawn(move || hand.carry_out(wishes, &finder));
    hall.say(0, &Hear::Ready);
    std::thread::spawn(move || {
        guest.listen(&to);
        told.end()
    });
    // This thread has an apartment, so it has a window that hears every
    // message Windows sends to all.
    let never = Bell::new()?;
    loop {
        never.wait(INFINITE)
    }
}
