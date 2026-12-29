//! Files' end of the guest: starts it, asks it, and watches it. The guest is
//! not believed about itself. It says what it is about to run and when that
//! is over, and whoever does not come back in time, or was running when the
//! process ended, is named here and not asked any more.
//!
//! All of it happens on a thread of its own. The windows put something into
//! its queue and go on.
use super::{
    end,
    left::Left,
    talk::{Entry, Hear, Look, Say, Step, Target, Task, Who, Whole},
};
use files::menu::{words, Their, With};
use platform_win::pipe::{self, End, Pipe, Server};
use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use windows::{
    core::{HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*, Security::*, System::Threading::*,
        UI::WindowsAndMessaging::AllowSetForegroundWindow,
    },
};

/// Whoever takes longer for one step is left out from then on.
pub const LIMIT: Duration = Duration::from_secs(5);
/// All are asked at once, but on a busy PC they do not all begin at once.
const NEARLY: Duration = Duration::from_secs(1);
/// To find out who is to be asked, the guest reads the registry and the file
/// of each. It has just begun, or a file lies on a drive that is gone.
const FINDS: Duration = Duration::from_secs(10);
/// Answers that come within this time are shown together.
const TOGETHER: Duration = Duration::from_millis(120);
/// Windows' whole menu does not wait longer than this for those who have not
/// answered by themselves yet. It opens without them.
const PATIENCE: Duration = Duration::from_secs(1);
/// How long the guest may take to come up.
const COMES: Duration = Duration::from_secs(10);
/// How long it may take to read what is said.
const HEARS: Duration = Duration::from_secs(2);
/// Whoever was running in so many crashes is the one, even if others were
/// running as well.
const OFTEN: u32 = 3;
/// A guest that ends so many times in a minute, with nobody to name, is not
/// started again.
const ENDS: usize = 3;

/// What a window hears of it.
#[derive(Debug)]
pub enum Told {
    /// What others add, so far or at last, and who is left out.
    Found {
        number: u128,
        theirs: Vec<Their>,
        left: Vec<(u128, String)>,
        all: bool,
    },
    With(u128, Vec<With>),
    /// What became of Windows' whole menu. It comes again when a window that
    /// was opened from there is closed.
    Whole(u128, Whole),
    /// The answers so far are worth nothing: everybody is asked once more.
    Again(u128),
    /// Something that was chosen ended with a crash of this program.
    Fell(String),
    /// How long one of them took for a step.
    #[cfg(test)]
    Took(Who, Step, Duration),
}
/// How a guest is started.
#[derive(Clone, Debug)]
pub struct Start {
    pub program: PathBuf,
    /// Before the name of the pipe.
    pub args: Vec<OsString>,
    /// The desktop its windows are on, where it is another one than ours.
    pub desktop: Option<String>,
}
impl Start {
    /// Another copy of this program.
    pub fn own() -> io::Result<Self> {
        Self::role("--files-guest")
    }
    /// The same for one that makes pictures of files.
    pub fn pictures() -> io::Result<Self> {
        Self::role("--files-pictures")
    }
    fn role(name: &str) -> io::Result<Self> {
        Ok(Self {
            program: std::env::current_exe()?,
            args: vec![name.into()],
            desktop: None,
        })
    }
}

enum In {
    /// A window is open, and somebody will soon want to know.
    Wanted,
    Say(u128, Say),
    /// Ask this one again that was left out.
    Forgive(u128),
    /// Settings may have said so of somebody.
    Renew,
    /// The last window is closed.
    Leave,
    Heard(u64, u128, Hear),
    /// A guest is gone, or says things nobody can read.
    Broke(u64),
    End,
}
/// The way to the guest, whether there is one or not.
pub struct Guest {
    to: mpsc::Sender<In>,
    next: AtomicU64,
}
impl Guest {
    /// `data` is Sable's own folder, where it is remembered who is left out.
    /// `told` is called on a thread of this one and must not take long.
    pub fn new(
        start: Start,
        data: Option<PathBuf>,
        told: impl Fn(Told) + Send + 'static,
    ) -> io::Result<Self> {
        let (to, inbox) = mpsc::channel();
        let own = to.clone();
        std::thread::Builder::new()
            .name("sable-files-guest".into())
            .spawn(move || {
                let mut keeper = Keeper {
                    inbox,
                    own,
                    start,
                    told: Box::new(told),
                    left: Left::read(data.as_deref()),
                    life: None,
                    wanted: false,
                    alone: false,
                    crashes: HashMap::new(),
                    ends: vec![],
                    question: None,
                };
                keeper.run()
            })?;
        Ok(Self {
            to,
            next: AtomicU64::new(1),
        })
    }
    fn put(&self, what: In) {
        // Its thread lives as long as this does.
        let _ = self.to.send(what);
    }
    /// Start it, for a menu may be asked for soon.
    pub fn wanted(&self) {
        self.put(In::Wanted)
    }
    /// What do others add to a menu for this? Comes back as `Found`, once or
    /// several times, with the number that is given here.
    pub fn ask(&self, on: Target, px: u16) -> u128 {
        let number = self.number();
        self.put(In::Say(number, Say::Ask(on, px)));
        number
    }
    fn number(&self) -> u128 {
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        u128::from(std::process::id()) << 64 | u128::from(number)
    }
    /// Show Windows' whole menu. `number` is that of our menu for the same
    /// things, where one was open.
    pub fn whole(&self, number: Option<u128>, on: Target, look: Look) -> u128 {
        let number = number.unwrap_or_else(|| self.number());
        self.put(In::Say(number, Say::Whole(on, look, vec![])));
        number
    }
    pub fn errand(&self, task: Task, on: Target, at: (i32, i32)) {
        self.put(In::Say(self.number(), Say::Errand(task, on, at)))
    }
    /// The programs a file can be opened with, for the menu with this number.
    pub fn with(&self, number: u128, path: PathBuf, px: u16) {
        self.put(In::Say(number, Say::With(path, px)))
    }
    /// The menu is closed, and nothing in it was chosen.
    pub fn forget(&self, number: u128) {
        self.put(In::Say(number, Say::Forget))
    }
    /// Carry out what a row stands for.
    pub fn act(&self, number: u128, id: u32, at: (i32, i32)) {
        self.put(In::Say(number, Say::Do(id, at)))
    }
    pub fn forgive(&self, class: u128) {
        self.put(In::Forgive(class))
    }
    /// Something in Sable's folder has changed. Settings may have said that
    /// somebody is to be asked again.
    pub fn renew(&self) {
        self.put(In::Renew)
    }
    /// No window is open any more.
    pub fn leave(&self) {
        self.put(In::Leave)
    }
}
impl Drop for Guest {
    fn drop(&mut self) {
        self.put(In::End)
    }
}

/// A guest that runs.
struct Life {
    /// No other of this process had this number, so that news of the last
    /// one are not taken for those of this one.
    n: u64,
    process: OwnedHandle,
    born: Instant,
    id: u32,
    pipe: Arc<Pipe>,
    /// What runs in it, since when, and for which question.
    begun: HashMap<(u16, Step), (Who, Instant)>,
    /// Somebody hangs in it. It is replaced when nobody looks.
    sick: bool,
}
impl Life {
    fn say(&self, number: u128, say: &Say) -> bool {
        // When it does not hear, the thread that reads finds that out.
        let bytes = say.frame(number);
        bytes.is_some_and(|b| self.pipe.write(&b, Instant::now() + HEARS).is_ok())
    }
    /// What it opens may come to the front.
    fn may_come(&self) {
        unsafe {
            let _ = AllowSetForegroundWindow(self.id);
        }
    }
    fn does(&self) -> impl Iterator<Item = &(Who, Instant)> {
        let does = self.begun.iter().filter(|b| b.0 .1 == Step::Does);
        does.map(|b| b.1)
    }
}
/// The menu that is open.
struct Question {
    number: u128,
    ask: Say,
    with: Option<Say>,
    since: Instant,
    /// When the guest was given it.
    given: Option<Instant>,
    /// The guest did not even say who is asked.
    mute: bool,
    /// Who is asked, in the order of their rows, once the guest has said so.
    order: Option<Vec<u16>>,
    waits: HashSet<u16>,
    found: Vec<(u16, Vec<Entry>)>,
    /// Those that are left out and would have added something.
    left: Vec<u128>,
    /// What the numbers stand for that the menu was given: the guest they
    /// are of, and its own number.
    ids: Vec<(u64, u32)>,
    /// The first rows were shown.
    shown: bool,
    over: bool,
    whole: Wanted,
}
/// Windows' whole menu for the things of a question.
#[derive(Clone, Copy, Default)]
enum Wanted {
    #[default]
    No,
    /// Once those in it have answered by themselves, or have been given up.
    Since(Instant, Look),
    /// The guest is at it.
    Shows,
}
impl Question {
    fn new(number: u128, ask: Say) -> Self {
        Self {
            number,
            ask,
            with: None,
            since: Instant::now(),
            given: None,
            mute: false,
            order: None,
            waits: HashSet::new(),
            found: vec![],
            left: vec![],
            ids: vec![],
            shown: false,
            over: false,
            whole: Wanted::No,
        }
    }
    /// Until when the guest may take to say who is asked.
    fn known_by(&self) -> Option<Instant> {
        let open = self.order.is_none() && !self.over;
        self.given.filter(|_| open).map(|g| g + FINDS)
    }
    /// Ask it once more, of another guest.
    fn renew(&mut self) {
        let (with, whole) = (self.with.take(), self.whole);
        let ids = std::mem::take(&mut self.ids);
        *self = Self::new(self.number, self.ask.clone());
        // Numbers are not given twice within one menu.
        (self.with, self.whole, self.ids) = (with, whole, ids)
    }
}
struct Keeper {
    inbox: mpsc::Receiver<In>,
    own: mpsc::Sender<In>,
    start: Start,
    told: Box<dyn Fn(Told) + Send>,
    left: Left,
    life: Option<Life>,
    wanted: bool,
    alone: bool,
    /// Who was running in how many crashes.
    crashes: HashMap<u128, u32>,
    /// When it ended with nobody to name.
    ends: Vec<Instant>,
    question: Option<Question>,
}
impl Keeper {
    fn run(&mut self) {
        loop {
            let next = match self.due() {
                Some(at) => self
                    .inbox
                    .recv_timeout(at.saturating_duration_since(Instant::now())),
                None => self
                    .inbox
                    .recv()
                    .map_err(|_| mpsc::RecvTimeoutError::Disconnected),
            };
            match next {
                Ok(In::End) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return self.let_go();
                }
                Ok(what) => self.take(what),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            self.look()
        }
    }
    /// When something has to be looked at though nobody says anything.
    fn due(&self) -> Option<Instant> {
        let sick = self.life.as_ref().is_none_or(|l| l.sick);
        let begun = self.life.iter().flat_map(|l| &l.begun);
        let begun = begun.filter(|b| !sick && b.0 .1 != Step::Does);
        let shows = self.question.as_ref();
        let shows = shows.filter(|q| !q.shown && !q.over && !q.found.is_empty());
        let whole = self.question.as_ref().and_then(|q| match q.whole {
            // Once it is known who is asked.
            Wanted::Since(since, _) if q.order.is_some() => Some(since + PATIENCE),
            _ => None,
        });
        begun
            .map(|b| b.1 .1 + LIMIT)
            .chain(shows.map(|q| q.since + TOGETHER))
            .chain(self.question.as_ref().and_then(Question::known_by))
            .chain(whole)
            .min()
    }
    fn take(&mut self, what: In) {
        match what {
            In::Wanted => {
                self.wanted = true;
                self.live()
            }
            In::Say(number, say) => self.say(number, say),
            In::Forgive(class) => {
                self.crashes.remove(&class);
                self.ends.clear();
                self.left.remove(class);
                self.replace();
                self.ask_again()
            }
            In::Renew => {
                let free = self.left.renew();
                if !free.is_empty() {
                    self.crashes.retain(|class, _| !free.contains(class));
                    // The next menu asks them. An open one stays as it is.
                    self.rules()
                }
            }
            In::Leave => {
                self.wanted = false;
                self.question = None;
                self.let_go()
            }
            In::Heard(n, number, hear) => {
                if self.life.as_ref().is_some_and(|l| l.n == n) {
                    self.hear(number, hear)
                }
            }
            In::Broke(n) => {
                if self.life.as_ref().is_some_and(|l| l.n == n) {
                    self.broke()
                }
            }
            In::End => {}
        }
    }
    fn say(&mut self, number: u128, say: Say) {
        match say {
            Say::Ask(..) => {
                self.question = Some(Question::new(number, say));
                if self.life.as_ref().is_some_and(|l| l.sick) {
                    self.replace()
                }
                self.ask()
            }
            Say::With(..) => {
                let Some(q) = self.question.as_mut().filter(|q| q.number == number) else {
                    return;
                };
                let heard = self.life.as_ref().is_some_and(|l| l.say(number, &say));
                q.with = Some(say);
                if !heard {
                    // Without a guest there is no list. Windows' own choice
                    // stays.
                    (self.told)(Told::With(number, vec![]))
                }
            }
            Say::Forget => {
                if self.question.take_if(|q| q.number == number).is_none() {
                    return;
                }
                match &self.life {
                    Some(l) if l.sick => {
                        self.replace();
                        self.live()
                    }
                    Some(l) => {
                        l.say(number, &say);
                    }
                    None => {}
                }
            }
            Say::Do(id, at) => {
                let Some(q) = self.question.take_if(|q| q.number == number) else {
                    return;
                };
                let of = (id as usize).checked_sub(1).and_then(|i| q.ids.get(i));
                if let (Some((n, id)), Some(life)) = (of, &self.life) {
                    if *n == life.n {
                        life.may_come();
                        life.say(number, &Say::Do(*id, at));
                    }
                }
                if let Some(life) = self.life.take_if(|l| l.sick) {
                    // It carries this out, and then it goes by itself.
                    life.say(0, &Say::Leave);
                    self.live()
                }
            }
            Say::Whole(on, look, _) => {
                let whole = Wanted::Since(Instant::now(), look);
                match self.question.as_mut().filter(|q| q.number == number) {
                    Some(q) => q.whole = whole,
                    None => {
                        self.say(number, Say::Ask(on, 16));
                        // Without a guest there is none.
                        if let Some(q) = &mut self.question {
                            q.whole = whole
                        }
                    }
                }
                self.show_whole()
            }
            Say::Errand(..) => {
                self.live();
                if let Some(life) = &self.life {
                    life.may_come();
                    life.say(number, &say);
                }
            }
            Say::Rules { .. } | Say::Leave => {}
        }
    }
    /// Have the guest show Windows' menu, if it is time.
    fn show_whole(&mut self) {
        let Some(q) = &self.question else { return };
        let Wanted::Since(since, look) = q.whole else {
            return;
        };
        let mut out = vec![];
        if q.over {
            if self.life.as_ref().is_some_and(|l| l.sick) {
                self.replace()
            }
            self.live()
        } else if q.order.is_some() && since.elapsed() >= PATIENCE {
            let begun = self.life.iter().flat_map(|l| &l.begun);
            let slow = begun.filter(|b| q.waits.contains(&b.0 .0) && b.0 .1 != Step::Does);
            out.extend(slow.map(|b| b.1 .0.class).filter(|c| *c != 0))
        } else {
            return;
        }
        let (Some(q), Some(life)) = (&mut self.question, &self.life) else {
            return self.whole_is_over();
        };
        let Say::Ask(on, _) = &q.ask else { return };
        q.whole = Wanted::Shows;
        life.may_come();
        if !life.say(q.number, &Say::Whole(on.clone(), look, out)) {
            self.whole_is_over()
        }
    }
    /// It is not shown, or not any more.
    fn whole_is_over(&mut self) {
        if let Some(q) = self.question.take() {
            (self.told)(Told::Whole(q.number, Whole::Back))
        }
        self.recover()
    }
    /// See that a guest in which somebody hangs is not asked again.
    fn recover(&mut self) {
        if self.life.as_ref().is_some_and(|l| l.sick) {
            self.replace();
            self.live()
        }
    }
    /// See that there is a guest.
    fn live(&mut self) {
        if self.life.is_some() || self.ends.len() >= ENDS {
            return;
        }
        static LIVES: AtomicU64 = AtomicU64::new(1);
        match self.begin(LIVES.fetch_add(1, Ordering::Relaxed)) {
            Ok(life) => {
                self.life = Some(life);
                self.rules()
            }
            Err(e) => {
                eprintln!("Files: no process for other apps: {e}");
                self.ends.push(Instant::now())
            }
        }
    }
    fn begin(&self, n: u64) -> io::Result<Life> {
        let born = Instant::now();
        let (process, pipe) = begin(&self.start, &format!("guest-{n}"))?;
        let (id, pipe) = (pipe.other, Arc::new(pipe));
        let (from, to) = (pipe.clone(), self.own.clone());
        std::thread::spawn(move || {
            let day = Duration::from_secs(86_400);
            let mut read = |into: &mut [u8]| loop {
                match from.read(into, Instant::now() + day) {
                    Err(e) if e.kind() == io::ErrorKind::TimedOut => {}
                    r => break r,
                }
            };
            while let Ok((number, hear)) = Hear::next(&mut read) {
                // One of a kind this program does not know is passed over.
                let Some(hear) = hear else { continue };
                if to.send(In::Heard(n, number, hear)).is_err() {
                    return;
                }
            }
            let _ = to.send(In::Broke(n));
        });
        Ok(Life {
            n,
            process,
            born,
            id,
            pipe,
            begun: HashMap::new(),
            sick: false,
        })
    }
    fn rules(&self) {
        if let Some(life) = &self.life {
            let rules = Say::Rules {
                left: self.left.classes(),
                alone: self.alone,
            };
            life.say(0, &rules);
        }
    }
    /// The guest goes once nothing that was chosen in it is open any more.
    fn let_go(&mut self) {
        if let Some(life) = self.life.take() {
            life.say(0, &Say::Leave);
            if life.sick && life.does().next().is_none() {
                end::see_to(&life.process, life.born)
            }
        }
    }
    /// End this guest. One that has something open goes when that is closed.
    fn replace(&mut self) {
        if let Some(life) = &mut self.life {
            life.sick = true
        }
        self.let_go()
    }
    /// Put the open question to the guest.
    fn ask(&mut self) {
        self.live();
        let Some(q) = &mut self.question else { return };
        let heard = self.life.as_ref().is_some_and(|l| {
            let ok = l.say(q.number, &q.ask);
            if let Some(with) = &q.with {
                l.say(q.number, with);
            }
            ok
        });
        q.given = heard.then(Instant::now);
        if !heard {
            q.over = true;
            // Nobody can say who it was, but it can be tried again.
            let left = if self.ends.len() >= ENDS {
                vec![(0, words::REST.into())]
            } else {
                vec![]
            };
            (self.told)(Told::Found {
                number: q.number,
                theirs: vec![],
                left,
                all: true,
            })
        }
    }
    fn ask_again(&mut self) {
        if let Some(q) = &mut self.question {
            q.renew();
            self.ask()
        } else if self.wanted {
            self.live()
        }
    }

    fn hear(&mut self, number: u128, hear: Hear) {
        let Some(life) = &mut self.life else { return };
        let q = self.question.as_mut().filter(|q| q.number == number);
        match hear {
            Hear::Ready => {}
            Hear::Begins(slot, step, who) => {
                life.begun.insert((slot, step), (who, Instant::now()));
            }
            Hear::Ends(slot, step) => {
                let _it = life.begun.remove(&(slot, step));
                #[cfg(test)]
                if let Some((who, since)) = _it {
                    (self.told)(Told::Took(who, step, since.elapsed()))
                }
            }
            Hear::Asks(slots, left) => {
                if let Some(q) = q {
                    q.waits = slots.iter().copied().collect();
                    (q.order, q.left) = (Some(slots), left);
                    self.tell()
                }
            }
            Hear::Found(slot, rows) => {
                if let Some(q) = q {
                    if q.waits.remove(&slot) {
                        q.found.push((slot, rows));
                        self.tell()
                    }
                }
            }
            Hear::With(all) => {
                if let Some(q) = q {
                    let n = life.n;
                    let one = |p: super::talk::Program| {
                        q.ids.push((n, p.id));
                        With {
                            id: q.ids.len() as u32,
                            name: p.name,
                            icon: p.icon,
                            usual: p.usual,
                        }
                    };
                    let all = all.into_iter().map(one).collect();
                    (self.told)(Told::With(number, all))
                }
            }
            Hear::Whole(what) => {
                (self.told)(Told::Whole(number, what));
                if self.question.take_if(|q| q.number == number).is_some() {
                    self.recover()
                }
            }
        }
    }
    /// Show what is known. Those that answer quickly are shown together.
    fn tell(&mut self) {
        let (Some(q), Some(life)) = (&mut self.question, &self.life) else {
            return;
        };
        let Some(order) = q.order.as_ref().filter(|_| !q.over) else {
            return;
        };
        let all = q.waits.is_empty();
        if !all && !q.shown && q.since.elapsed() < TOGETHER {
            return;
        }
        (q.shown, q.over) = (true, all);
        let mut theirs: Vec<Their> = vec![];
        for slot in order {
            let of = q.found.iter().filter(|f| f.0 == *slot);
            for row in of.flat_map(|f| &f.1) {
                // The same program may have an entry of the old and of the
                // new kind.
                if theirs.iter().all(|t| t.name != row.name) {
                    theirs.push(their(row, life.n, &mut q.ids))
                }
            }
        }
        let left = q.left.iter().filter_map(|c| self.left.name(*c));
        // Nobody can say who it was, but it can be tried again.
        let left = left.chain(q.mute.then(|| (0, words::REST.into())));
        let told = Told::Found {
            number: q.number,
            theirs,
            left: left.collect(),
            all,
        };
        (self.told)(told);
        if all && self.alone {
            // Nobody ended it one by one. Together they are quicker.
            self.alone = false;
            self.rules()
        }
        if all {
            self.show_whole()
        }
    }

    /// Look for those who take too long.
    fn look(&mut self) {
        let shows = self.question.as_ref();
        if shows.is_some_and(|q| !q.shown && !q.found.is_empty() && q.since.elapsed() >= TOGETHER) {
            self.tell()
        }
        let known_by = self.question.as_ref().and_then(Question::known_by);
        if known_by.is_some_and(|t| t <= Instant::now()) {
            if let Some(life) = &mut self.life {
                life.sick = true
            }
            if let Some(q) = &mut self.question {
                (q.mute, q.order) = (true, Some(vec![]))
            }
            self.tell()
        }
        self.show_whole();
        let Some(life) = self.life.as_ref().filter(|l| !l.sick) else {
            return;
        };
        let steps = || life.begun.iter().filter(|b| b.0 .1 != Step::Does);
        if steps().all(|b| b.1 .1.elapsed() < LIMIT) {
            return;
        }
        // Windows' own part waits for one that hangs, and may have begun a
        // moment before it. It has no name, so whoever has taken nearly as
        // long is looked at with it, or nobody would be left out.
        let late: Vec<(u16, Who)> = steps()
            .filter(|b| b.1 .1.elapsed() >= LIMIT - NEARLY)
            .map(|b| (b.0 .0, b.1 .0.clone()))
            .collect();
        if late.iter().any(|l| l.1.is_menu()) {
            // Everybody in it has answered alone, so nobody can be named.
            if let Some(life) = &mut self.life {
                life.sick = true
            }
            (self.told)(Told::Fell(words::REST.into()));
            return self.whole_is_over();
        }
        let named: Vec<Who> = late.iter().map(|l| l.1.clone()).collect();
        let named: Vec<Who> = named.into_iter().filter(|w| w.class != 0).collect();
        if named.len() > 1 && !self.alone {
            // One of them may hold what the others wait for.
            self.alone = true;
            self.replace();
            return self.once_more();
        }
        for who in &named {
            self.left.add(who)
        }
        if let Some(life) = &mut self.life {
            // The others in it are well, and what they said still holds.
            life.sick = true
        }
        match &mut self.question {
            Some(q) => {
                q.left.extend(named.iter().map(|w| w.class));
                q.waits.clear();
                // Not even who is to be asked was found out in time.
                q.order.get_or_insert_default();
                self.tell()
            }
            None => {
                self.replace();
                self.live()
            }
        }
    }
    /// The process is gone. Whoever was running in it is named, or everybody
    /// who was is asked again one by one.
    fn broke(&mut self) {
        let Some(life) = self.life.take() else { return };
        end::see_to(&life.process, life.born);
        let running = life.begun.iter().filter(|b| b.0 .1 != Step::Does);
        let running: Vec<&Who> = running.map(|b| &b.1 .0).filter(|w| w.class != 0).collect();
        let menu = life.begun.values().map(|b| &b.0).find(|w| w.is_menu());
        let last = life.does().max_by_key(|d| d.1).map(|d| &d.0);
        let last = last.or(menu).cloned();
        match (&running[..], last) {
            ([one], _) => self.left.add(one),
            ([], Some(who)) => {
                // A dialog of Windows' own has the pages of others in it.
                let name = if who.class == 0 {
                    words::REST.into()
                } else {
                    self.left.add(&who);
                    who.name
                };
                (self.told)(Told::Fell(name))
            }
            ([], None) => {
                self.ends.retain(|e| e.elapsed() < Duration::from_secs(60));
                self.ends.push(Instant::now())
            }
            (several, _) => {
                for who in several {
                    let n = self.crashes.entry(who.class).or_default();
                    *n += 1;
                    if *n >= OFTEN {
                        self.left.add(who)
                    }
                }
                self.alone = true
            }
        }
        self.once_more()
    }
    /// Go on with a new guest.
    fn once_more(&mut self) {
        let shows = |q: &Question| matches!(q.whole, Wanted::Shows);
        if self.question.as_ref().is_some_and(shows) {
            // It is not opened a second time by itself.
            self.whole_is_over();
            return self.live();
        }
        if let Some(q) = self.question.as_ref() {
            (self.told)(Told::Again(q.number));
        }
        self.ask_again()
    }
}
fn their(row: &Entry, n: u64, ids: &mut Vec<(u64, u32)>) -> Their {
    ids.push((n, row.id));
    Their {
        id: ids.len() as u32,
        name: row.name.clone(),
        icon: row.icon.clone(),
        on: row.on,
        off: row.off,
        group: row.group,
        more: row.more.iter().map(|m| their(m, n, ids)).collect(),
    }
}
fn raw(h: &OwnedHandle) -> HANDLE {
    HANDLE(h.as_raw_handle())
}
/// A token without a linked token can still belong to an administrator, for
/// instance when UAC is off. Removing privileges leaves group membership
/// intact. Check the actual elevation before launch and again in each guest.
fn user_token(rights: TOKEN_ACCESS_MASK) -> io::Result<OwnedHandle> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), rights, &mut token)?;
        let token = OwnedHandle::from_raw_handle(token.0);
        let mut elevation = TOKEN_ELEVATION::default();
        let mut size = 0;
        GetTokenInformation(
            raw(&token),
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        )?;
        if !ordinary(elevation, size) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Other makers' code never runs as an administrator",
            ));
        }
        Ok(token)
    }
}
fn ordinary(elevation: TOKEN_ELEVATION, size: u32) -> bool {
    size == size_of::<TOKEN_ELEVATION>() as u32 && elevation.TokenIsElevated == 0
}
pub(super) fn require_user() -> io::Result<()> {
    user_token(TOKEN_QUERY).map(drop)
}
/// Start a guest and wait until it has come to its pipe. `what` tells it from
/// every other this process has.
pub(super) fn begin(start: &Start, what: &str) -> io::Result<(OwnedHandle, Pipe)> {
    let folder = start.program.parent().unwrap_or(Path::new(""));
    let name = pipe::name(&format!("files-{what}-{}", std::process::id()), folder);
    let late = End::new()?;
    // The pipe is there first, so nobody else can be the one it finds.
    let mut server = Server::new(&name, late.clone())?;
    let born = Instant::now();
    let (process, id) = launch(start, &name)?;
    let watched = process.try_clone()?;
    std::thread::spawn(move || {
        // It has ended, or it does not come: nobody waits for it.
        unsafe { WaitForSingleObject(raw(&watched), COMES.as_millis() as u32) };
        late.end()
    });
    loop {
        match server.accept() {
            Ok(Some(pipe)) if pipe.other == id => return Ok((process, pipe)),
            Ok(_) => {}
            Err(e) => {
                end::see_to(&process, born);
                return Err(e);
            }
        }
    }
}
/// Start it with the rights of this user and none of the special ones: it
/// can open and change what the user can, but not the clock, not other
/// programs' memory, and nothing that is an administrator's.
fn launch(start: &Start, pipe: &str) -> io::Result<(OwnedHandle, u32)> {
    let own = |h: HANDLE| unsafe { OwnedHandle::from_raw_handle(h.0) };
    let mut line = format!("\"{}\"", start.program.display());
    for arg in &start.args {
        line.push(' ');
        line.push_str(&arg.to_string_lossy())
    }
    line.push(' ');
    line.push_str(pipe);
    let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
    let desktop = start.desktop.as_ref();
    let mut desktop: Option<Vec<u16>> = desktop.map(|d| d.encode_utf16().chain([0]).collect());
    unsafe {
        let token = user_token(TOKEN_QUERY | TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY)?;
        let mut less = HANDLE::default();
        CreateRestrictedToken(
            raw(&token),
            DISABLE_MAX_PRIVILEGE,
            None,
            None,
            None,
            &mut less,
        )?;
        let less = own(less);
        let how = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            lpDesktop: desktop
                .as_mut()
                .map_or(PWSTR::null(), |d| PWSTR(d.as_mut_ptr())),
            // The pointer does not say that something is being started.
            dwFlags: STARTF_FORCEOFFFEEDBACK,
            ..Default::default()
        };
        let folder = start.program.parent().map(HSTRING::from);
        let mut made = PROCESS_INFORMATION::default();
        CreateProcessAsUserW(
            Some(raw(&less)),
            &HSTRING::from(start.program.as_path()),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_NO_WINDOW,
            None,
            folder
                .as_ref()
                .map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr())),
            &how,
            &mut made,
        )?;
        drop(own(made.hThread));
        Ok((own(made.hProcess), made.dwProcessId))
    }
}

#[test]
fn a_guest_must_know_it_is_not_an_administrator() {
    let size = size_of::<TOKEN_ELEVATION>() as u32;
    let user = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let admin = TOKEN_ELEVATION { TokenIsElevated: 1 };
    assert!(ordinary(user, size));
    assert!(!ordinary(admin, size));
    assert!(!ordinary(user, 0));
    // A real token without permission to query its elevation.
    assert!(user_token(TOKEN_DUPLICATE).is_err());
}
