//! The Notch and the real worker, on files in a room of the test. The shell
//! shows nothing, and nobody's keyboard or pointer is touched.
use super::super::tests::{line, shell, stood, wait, Com};
use super::*;
use crate::files::jobs::{self, room::Room, Ask as Wish, Name};
use std::time::Duration;

/// A shell that uses Files, with the jobs of this room.
struct Stage {
    app: App,
    room: Arc<Room>,
    _com: Com,
}
impl Stage {
    fn new(what: &str) -> Self {
        Self::of(Room::new(what))
    }
    fn of(room: Arc<Room>) -> Self {
        let (com, mut app) = shell();
        app.handover.pretends = true;
        let ring = app.deeds.files.ring();
        app.deeds.files.jobs = Some(Jobs::new(&room.home(), room.start(), ring));
        Self {
            app,
            room,
            _com: com,
        }
    }
    fn jobs(&mut self) -> &mut Jobs {
        self.app.deeds.files.jobs.as_mut().unwrap()
    }
    fn job(&self, number: u128) -> Option<&Job> {
        self.app.deeds.files.job(number)
    }
    /// The loop goes round until something is so.
    fn until(&mut self, what: &str, is: impl Fn(&App) -> bool) {
        let end = Instant::now() + Duration::from_secs(15);
        loop {
            // A shell that shows nothing puts it away each time.
            self.app.side_notch.away = false;
            self.app.deed_tick(now());
            if is(&self.app) {
                return;
            }
            let says = self.app.deed_steps().words();
            assert!(Instant::now() < end, "{what}: “{says}”");
            std::thread::sleep(Duration::from_millis(5))
        }
    }
    fn says(&mut self, words: &str) {
        self.until(words, |app| app.deed_steps().words() == words)
    }
    fn asks(&mut self) {
        self.until("a question", |app| app.deed_steps().asks());
        stood(&mut self.app, 1.)
    }
    fn answers(&self) -> Vec<String> {
        match &self.app.deed_steps().ask {
            Some(Ask::Which(all)) => all.iter().map(|a| a.name.clone()).collect(),
            _ => vec![],
        }
    }
    fn slow(&self, ms: u32) {
        self.room.rules.slow.store(ms, SeqCst)
    }
    /// Files in `a`, each a step of its own on the way to `b`.
    fn large(&self, n: usize) -> Vec<PathBuf> {
        let text = "x".repeat((1 << 20) + 1);
        self.room.folder("b");
        let file = |i| self.room.file(&format!("a/{i}.txt"), &text);
        (0..n).map(file).collect()
    }
    fn copy(&mut self, from: Vec<PathBuf>, to: &str) -> u128 {
        let to = self.room.at(to);
        self.jobs().ask(Wish::Copy(from, to, false))
    }
    /// A file `x.txt` on its way to a folder that has one.
    fn clash(&mut self) -> u128 {
        let from = self.room.file("a/x.txt", "new");
        self.room.file("b/x.txt", "old");
        self.copy(vec![from], "b")
    }
    /// Both hear the same worker from here on. Whoever comes to it later is
    /// not told what was asked before.
    fn meet(&mut self, window: &mut Other) {
        for i in 0..50 {
            self.jobs().join();
            let name = Name::text(&format!("met {i}")).unwrap();
            let n = window.jobs.ask(Wish::NewFolder(self.room.at(""), name));
            window.until(|b| b.job(n).is_some_and(Job::is_over));
            std::thread::sleep(Duration::from_millis(20));
            let heard = self.jobs().take_up(now()).contains(&Said::Over(n));
            self.jobs().seen(n);
            if heard {
                return;
            }
        }
        panic!("they never met")
    }
    fn errand(&self) -> Option<Errand> {
        self.app.island().errand
    }
    fn end(self) {
        let Self { app, room, _com } = self;
        drop(app);
        room.end()
    }
}
/// Another program with the same worker, as a window of Files is one.
struct Other {
    jobs: Jobs,
}
impl Other {
    fn new(room: &Arc<Room>) -> Self {
        Self {
            jobs: Jobs::new(&room.home(), room.start(), || {}),
        }
    }
    fn until(&mut self, is: impl Fn(&jobs::Board) -> bool) {
        let end = Instant::now() + Duration::from_secs(15);
        while !is(&self.jobs.board) {
            assert!(Instant::now() < end);
            self.jobs.take_up(now());
            std::thread::sleep(Duration::from_millis(5))
        }
    }
}
/// Another display, with a Notch of its own at rest.
fn second(app: &mut App) -> usize {
    let mut screen = Screen::new();
    (screen.connected, screen.notch_wanted) = (true, true);
    let island = Island {
        state: State::Rest,
        ..Default::default()
    };
    screen.notch = Some((Surface::new(false).unwrap(), island));
    app.screens.push(screen);
    app.screens.len() - 1
}

#[test]
fn an_end_is_told_and_can_be_taken_back_for_ten_seconds() {
    let mut s = Stage::new("notch-end");
    let from = s.room.file("a/one.txt", "one");
    s.room.folder("b");
    s.copy(vec![from], "b");
    s.says("“one.txt” copied");
    let steps = s.app.deed_steps();
    assert_eq!((steps.mark(), steps.key()), (At::Seen, Some(&Key::Undo)));
    assert_eq!(steps.span.long, BACK);
    assert_eq!(s.errand(), None, "so short a job has no sign");
    wait(&mut s.app, TOLD + 0.1);
    let steps = s.app.deed_steps();
    assert!(
        steps.shows() && !steps.speaks(),
        "only the way back is left"
    );
    s.app.deed_press(Control::Undo);
    s.says("Undone");
    assert_eq!(s.app.deed_steps().key(), None);
    assert_eq!(s.room.names("b"), [""; 0]);
    wait(&mut s.app, TOLD + 0.1);
    assert!(!s.app.deed_steps().shows());
    // Nobody hears of them again.
    s.until("nothing", |app| {
        app.deeds.files.jobs.as_ref().unwrap().board.jobs.is_empty()
    });
    assert_eq!(s.app.deed_due(), None, "nothing is left to wait for");
    s.end()
}
#[test]
fn the_way_back_goes_when_its_time_is_over() {
    let mut s = Stage::new("notch-late");
    let from = s.room.file("a/one.txt", "one");
    s.room.folder("b");
    s.copy(vec![from], "b");
    s.says("“one.txt” copied");
    wait(&mut s.app, TOLD + 0.1);
    stood(&mut s.app, BACK + 0.1);
    wait(&mut s.app, 0.1);
    assert!(!s.app.deed_steps().shows());
    s.app.deed_press(Control::Undo);
    s.app.deed_tick(now());
    assert_eq!(s.room.names("b"), ["one.txt"]);
    s.end()
}
/// Two jobs are one sign. It says how far they are, and once it is pressed the
/// line says what they do.
#[test]
fn jobs_are_one_sign_until_somebody_asks() {
    let mut s = Stage::new("notch-sign");
    s.slow(120);
    let from = s.large(20);
    let to = s.room.folder("c");
    let one = s.copy(from.clone(), "b");
    let two = s.jobs().ask(Wish::Copy(from, to, false));
    s.until("a sign", |app| app.island().errand.is_some());
    assert!(!s.app.deed_steps().shows(), "nothing is said unasked");
    s.until("figures", |app| {
        matches!(app.island().errand, Some(Errand::Files(Some(1..))))
    });
    s.app.island_click(Control::Jobs).unwrap();
    let steps = s.app.deed_steps();
    assert!(steps.files && steps.running());
    assert!(steps.words().starts_with("Copying 20 items to b"));
    assert_eq!(steps.listed(), 1);
    assert_eq!(steps.run[0].says, "Copying 20 items to c");
    assert_eq!(s.app.island().state, State::Steps);
    assert!(!s.app.deeds.escape);
    // The Ask key and Esc end a run of Ask's, and never this.
    assert!(!s.app.deed_key() && !s.app.deed_stop());
    s.app.deed_escaped();
    assert!(!s.app.deed_steps().shows());
    assert!(!s.job(one).unwrap().stopping);
    // Its own button does.
    s.app.island_click(Control::Jobs).unwrap();
    s.app.deed_press(Control::StopRun);
    assert!(s.job(one).unwrap().stopping);
    s.until("the end of it", |app| {
        let steps = app.deed_steps();
        steps.mark() == At::Left && steps.words().contains("cancelled")
    });
    s.jobs().cancel(two);
    s.until("rest", |app| app.island().errand.is_none());
    s.end()
}
/// A job below another one has one line for all of it. The word about how far
/// it is is a short one there, so that what it does can be read.
#[test]
fn a_job_below_another_says_what_it_does() {
    let mut s = Stage::new("notch-below");
    s.slow(120);
    let from = s.large(20);
    let to = s.room.folder("c");
    let one = s.copy(from.clone(), "b");
    let two = s.jobs().ask(Wish::Move(from, to));
    s.until("one waits for the other", |app| {
        let job = app.deeds.files.job(two);
        job.is_some_and(|j| matches!(j.state, Stands::Waits))
    });
    s.app.island_click(Control::Jobs).unwrap();
    let below = &s.app.deed_steps().run[0];
    assert_eq!(below.says, "Moving 20 items to c");
    assert_eq!(below.far, "Waiting");
    s.jobs().cancel(one);
    s.jobs().cancel(two);
    s.until("rest", |app| app.island().errand.is_none());
    s.end()
}
/// Where Windows does something for another job, the line is about the one that
/// goes on. Where all of them wait there is no figure, since it would stand
/// still, and the line says what for.
#[test]
fn a_job_that_waits_does_not_look_stuck() {
    let mut s = Stage::new("notch-behind");
    s.room.rules.turn.store(true, SeqCst);
    let old = s.room.file("a/old.txt", "old");
    s.app.recycle(vec![old.clone()]);
    let waits = |app: &App| {
        let mut open = app.deeds.files.open();
        open.any(|j| matches!(j.state, Stands::WaitsForWindows(_)))
    };
    s.until("it waits", |app| {
        waits(app) && app.island().errand.is_some()
    });
    assert_eq!(s.errand(), Some(Errand::Files(None)));
    s.app.island_click(Control::Jobs).unwrap();
    let words = s.app.deed_steps().words();
    assert!(words.starts_with("Moving “old.txt” to the Recycle Bin"));
    assert!(words.contains("Waiting for Windows to finish another job"));
    s.app.deed_escaped();
    s.slow(120);
    let from = s.large(20);
    let two = s.copy(from, "b");
    s.until("a figure", |app| {
        matches!(app.island().errand, Some(Errand::Files(Some(_))))
    });
    assert!(waits(&s.app));
    s.app.island_click(Control::Jobs).unwrap();
    let steps = s.app.deed_steps();
    assert!(steps.words().starts_with("Copying 20 items to b"));
    assert_eq!(steps.run[0].says, "Moving “old.txt” to the Recycle Bin");
    assert_eq!(steps.run[0].far, "Waiting");
    // It goes on by itself, and can be taken back like any other.
    s.jobs().cancel(two);
    s.room.rules.turn.store(false, SeqCst);
    s.until("the end of both", |app| app.island().errand.is_none());
    assert_eq!(s.room.in_bin(), [old]);
    s.end()
}
/// The harmless answer is the first, and what was chosen is what is done.
#[test]
fn a_question_has_its_real_answers() {
    for (i, there, files) in [
        (0, "old", &["x (2).txt", "x.txt"][..]),
        (1, "old", &["x.txt"][..]),
        (2, "new", &["x.txt"][..]),
    ] {
        let mut s = Stage::new("notch-asks");
        s.clash();
        s.asks();
        assert_eq!(s.app.deed_steps().words(), "“x.txt” is in “b” already");
        assert_eq!(s.answers(), ["Keep both", "Skip", "Replace"]);
        assert_eq!(s.app.island().state, State::Steps);
        s.app.island_click(Control::Answer(i)).unwrap();
        assert!(!s.app.deed_steps().asks());
        assert_eq!(s.app.island().state, State::Rest);
        s.until("the end", |app| {
            app.deeds.files.open().next().is_none() && app.deeds.files.ends.is_empty()
        });
        assert_eq!(s.room.names("b"), files);
        assert_eq!(s.room.read("b/x.txt"), there);
        s.end()
    }
}
/// Files that ask the same have one answer, and those that ask something else
/// another.
#[test]
fn many_files_are_asked_about_together() {
    let mut s = Stage::new("notch-many");
    let mut from = vec![];
    for i in 0..5 {
        from.push(s.room.file(&format!("a/{i}.txt"), "new"));
        s.room.file(&format!("b/{i}.txt"), "old");
    }
    // A file never takes the place of a folder.
    s.room.file("b/five/there.txt", "old");
    from.push(s.room.file("a/five", "new"));
    let n = s.copy(from, "b");
    s.asks();
    assert_eq!(s.app.deed_steps().words(), "5 names are already taken");
    assert_eq!(s.answers(), ["Keep both", "Skip all", "Replace all"]);
    s.app.deed_press(Control::Answer(2));
    // Nothing goes to the engine before the last one is answered.
    assert!(s.app.deed_steps().asks() && !s.job(n).unwrap().begun);
    assert_eq!(s.app.deed_steps().words(), "“five” is in “b” already");
    assert_eq!(s.answers(), ["Keep both", "Skip"]);
    // What was on its way to the first question is no answer to this one.
    s.app.deed_press(Control::Answer(1));
    assert!(s.app.deed_steps().asks());
    stood(&mut s.app, 1.);
    s.app.deed_press(Control::Answer(1));
    s.until("the end", |app| app.deed_steps().key().is_some());
    assert_eq!(s.room.read("b/4.txt"), "new");
    assert_eq!(s.room.names("b/five"), ["there.txt"]);
    s.end()
}
/// Time answers nothing. The question waits behind the sign, on every
/// display, and comes back when that is pressed.
#[test]
fn a_question_nobody_answers_waits_behind_its_sign() {
    let mut s = Stage::new("notch-waits");
    let two = second(&mut s.app);
    let one = s.app.notch_at;
    let n = s.clash();
    s.asks();
    // Under the pointer it stays.
    s.app.screens[one].notch_surface_mut().shown = true;
    let home = s.app.deed_home().unwrap();
    s.app.screens[home].island_mut().hover.target = Some(Control::Answer(0));
    s.app.screens[home].notch_surface_mut().shown = true;
    wait(&mut s.app, WAITS + 1.);
    assert!(s.app.deed_steps().asks());
    s.app.screens[home].island_mut().hover.target = None;
    wait(&mut s.app, 1.);
    wait(&mut s.app, WAITS - 1.);
    assert!(s.app.deed_steps().asks());
    wait(&mut s.app, 2.);
    assert!(!s.app.deed_steps().shows());
    assert!(!s.job(n).unwrap().questions().is_empty());
    for at in [one, two] {
        let errand = s.app.screens[at].island().errand;
        assert_eq!(errand, Some(Errand::FilesAsk))
    }
    wait(&mut s.app, 60.);
    assert!(!s.app.deed_steps().shows(), "it does not come by itself");
    // It comes to the display whose sign was pressed, and to no other.
    for at in [two, one] {
        s.app.notch_at = at;
        s.app.island_click(Control::Jobs).unwrap();
        assert_eq!(s.app.deed_home(), Some(at));
        assert!(s.app.screens[at].island().steps.asks());
        let other = if at == one { two } else { one };
        assert!(!s.app.screens[other].island().steps.shows());
        if at == two {
            // Put away with the cross at its end.
            s.app.deed_press(Control::Dismiss);
            assert!(!s.app.deed_steps().shows())
        }
    }
    stood(&mut s.app, 1.);
    s.app.deed_press(Control::Answer(0));
    s.until("the end", |app| app.deed_steps().key().is_some());
    assert_eq!(s.room.names("b"), ["x (2).txt", "x.txt"]);
    s.end()
}
/// Somebody ends the job in a window of Files while the Notch asks. The
/// question goes, and an answer that was on its way does nothing.
#[test]
fn a_job_that_ends_takes_its_question_with_it() {
    let mut s = Stage::new("notch-ends");
    let mut window = Other::new(&s.room);
    let from = s.room.file("a/x.txt", "new");
    s.room.file("b/x.txt", "old");
    let to = s.room.at("b");
    s.meet(&mut window);
    let n = window.jobs.ask(Wish::Copy(vec![from], to, false));
    window.until(|b| b.asking().next().is_some());
    s.asks();
    window.jobs.cancel(n);
    window.until(|b| b.job(n).is_some_and(Job::is_over));
    // The press comes before the news.
    s.app.deed_press(Control::Answer(2));
    s.until("rest", |app| {
        !app.deed_steps().shows() && app.island().errand.is_none()
    });
    assert_eq!(s.app.island().state, State::Rest);
    assert_eq!(s.room.read("b/x.txt"), "old");
    assert_eq!(s.room.names("b"), ["x.txt"]);
    drop(window);
    s.end()
}
/// It is answered in a window: the Notch stops asking, and says how it ended.
#[test]
fn an_answer_from_a_window_counts_here() {
    let mut s = Stage::new("notch-else");
    let mut window = Other::new(&s.room);
    let from = s.room.file("a/x.txt", "new");
    s.room.file("b/x.txt", "old");
    let to = s.room.at("b");
    s.meet(&mut window);
    let n = window.jobs.ask(Wish::Copy(vec![from], to, false));
    window.until(|b| b.asking().next().is_some());
    s.asks();
    let id = window.jobs.board.job(n).unwrap().questions()[0].id;
    window.jobs.answer(n, vec![(id, Reply::Both)]);
    // The engine says to everybody which file it is about.
    s.says("“x.txt” copied");
    assert_eq!(s.app.deed_steps().key(), Some(&Key::Undo));
    s.app.deed_press(Control::Undo);
    s.says("Undone");
    assert_eq!(s.room.names("b"), ["x.txt"]);
    drop(window);
    s.end()
}
/// A shell that was started anew in the middle of a job has never heard of
/// it, and says all the same how far it is and how it ends.
#[test]
fn a_shell_that_starts_in_the_middle_of_a_job_goes_on_with_it() {
    let mut s = Stage::new("notch-anew");
    // The shell needs a moment to come up again.
    s.slow(400);
    let from = s.large(12);
    let n = s.copy(from, "b");
    s.until("some of it", |app| {
        let job = app.deeds.files.job(n);
        job.and_then(Job::share).is_some_and(|share| share > 0.1)
    });
    let room = s.room.clone();
    drop(s);
    let mut s = Stage::of(room);
    s.jobs().look();
    s.until("a sign", |app| {
        matches!(app.island().errand, Some(Errand::Files(_)))
    });
    let job = s.app.deeds.files.open().next().unwrap();
    assert!(!job.own && job.number == n);
    s.says("12 items copied");
    assert_eq!(s.errand(), None);
    assert_eq!(s.room.names("b").len(), 12);
    s.end()
}
/// A job of a window that is closed by now, some of it done, and its worker is
/// a process that can be ended.
fn left_by_a_window(what: &str) -> (Stage, u128) {
    let mut s = Stage::new(what);
    s.room.rules.apart.store(true, SeqCst);
    s.slow(60);
    let from = s.large(30);
    let mut window = Other::new(&s.room);
    let to = s.room.at("b");
    let n = window.jobs.ask(Wish::Copy(from, to, false));
    window.until(|b| b.job(n).is_some_and(|j| j.begun));
    // As when its worker rings.
    s.jobs().join();
    s.until("some of it", |app| {
        let job = app.deeds.files.job(n);
        job.and_then(Job::share).is_some_and(|share| share > 0.1)
    });
    s.until("the sign", |app| {
        matches!(app.island().errand, Some(Errand::Files(_)))
    });
    drop(window);
    (s, n)
}
/// Its worker dies after the window was closed. The shell notices, and has
/// another one go on with it.
#[test]
fn a_worker_that_dies_is_followed_by_another_one() {
    let (mut s, n) = left_by_a_window("notch-dies");
    s.app.island_click(Control::Jobs).unwrap();
    assert!(s.app.deed_steps().shows());
    s.room.rules.dies.store(true, SeqCst);
    s.room.end_workers();
    // Nothing is said to go on while nothing does.
    s.until("no sign", |app| app.island().errand.is_none());
    assert!(!s.app.deed_steps().shows());
    assert!(!s.job(n).unwrap().is_over());
    s.room.rules.dies.store(false, SeqCst);
    s.until("the end", |app| {
        app.deed_steps().words() == "30 items copied"
    });
    assert_eq!(s.room.names("b").len(), 30);
    assert_eq!(s.errand(), None);
    s.end()
}
/// One that dies again and again is started three times and no more. The Notch
/// says so, and one press tries it once more.
#[test]
fn a_worker_that_always_dies_is_not_started_for_ever() {
    let (mut s, n) = left_by_a_window("notch-dies-again");
    s.room.rules.dies.store(true, SeqCst);
    s.room.end_workers();
    // It was started for the third time a moment ago.
    let t = now();
    s.app
        .deeds
        .files
        .alive
        .has_started(&[t - 300., t - 200., t - 1.]);
    let before = s.room.rules.started.load(SeqCst);
    let again = Key::Offer(words::AGAIN.into());
    s.until("that nobody does", |app| {
        app.deed_steps().key() == Some(&again)
    });
    assert_eq!(s.errand(), Some(Errand::FilesAsk));
    assert_eq!(s.job(n).unwrap().state, Stands::Alone);
    assert_eq!(s.room.rules.started.load(SeqCst), before);
    s.room.rules.dies.store(false, SeqCst);
    s.app.deed_press(Control::Offer);
    s.says("30 items copied");
    assert_eq!(s.room.names("b").len(), 30);
    s.end()
}
/// A drive fails for one file after the other, and the job waits. Whoever joins
/// asks nothing more of that drive. The button of the Notch does.
#[test]
fn only_the_button_goes_on_with_a_drive_that_fails() {
    let mut s = Stage::new("notch-fails");
    let file = |i| s.room.file(&format!("a/{i}.txt"), "x");
    let from = (0..20).map(file).collect();
    s.room.folder("b");
    *s.room.rules.broken.lock().unwrap() = Some(("*", 1117));
    let n = s.copy(from, "b");
    let again = Key::Offer(words::AGAIN.into());
    s.until("the button", |app| app.deed_steps().key() == Some(&again));
    let failing = Stands::Halted(fileops::job::Trouble::Failing);
    assert_eq!(s.job(n).unwrap().state, failing);
    // From here on every file that is tried is copied.
    *s.room.rules.broken.lock().unwrap() = None;
    s.jobs().join();
    wait(&mut s.app, 0.5);
    assert_eq!(s.room.names("b"), [""; 0]);
    s.app.deed_press(Control::Offer);
    s.until("the end", |app| {
        app.deeds.files.job(n).is_some_and(Job::is_over)
    });
    // Four are read at once, so up to three more than eight had failed.
    assert!((9..=12).contains(&s.room.names("b").len()));
    s.end()
}
/// A stick comes back while nobody listens here, and a window has its job done
/// with it. Whoever joins later is told of open jobs alone, so it asks for the
/// one it knew.
#[test]
fn a_job_that_ended_unheard_does_not_wait_for_ever() {
    let mut s = Stage::new("notch-unheard");
    s.slow(60);
    let from = s.large(12);
    let to = s.room.at("b");
    let mut window = Other::new(&s.room);
    let n = window.jobs.ask(Wish::Copy(from, to.clone(), false));
    window.until(|b| b.job(n).is_some_and(|j| j.begun));
    s.jobs().join();
    s.until("some of it", |app| {
        let job = app.deeds.files.job(n);
        job.and_then(Job::share).is_some_and(|share| share > 0.1)
    });
    *s.room.rules.gone.lock().unwrap() = Some(to);
    s.until("the sign", |app| {
        app.island().errand == Some(Errand::FilesAsk)
    });
    window.until(|b| b.job(n).is_some_and(Job::is_halted));
    // Nobody holds a worker for that.
    s.room.is_quiet();
    *s.room.rules.gone.lock().unwrap() = None;
    s.slow(0);
    window.jobs.again(n);
    window.until(|b| b.job(n).is_some_and(Job::is_over));
    window.jobs.seen(n);
    // Only now does the ring come through.
    s.jobs().join();
    s.until("no sign", |app| app.island().errand.is_none());
    s.says("12 items copied");
    drop(window);
    s.end()
}
/// Ask has the line whenever it needs it. The question comes back when Ask is
/// done, and nothing of either is lost.
#[test]
fn ask_takes_the_line_and_gives_it_back() {
    let mut s = Stage::new("notch-ask");
    s.clash();
    s.asks();
    s.app.deed_line(line("Opening Music", acts::At::Doing));
    let steps = s.app.deed_steps();
    assert!(!steps.files && steps.running() && !steps.asks());
    assert_eq!(
        (steps.words().as_str(), steps.listed()),
        ("Opening Music", 0)
    );
    s.app.deed_tick(now());
    assert_eq!(s.app.deed_steps().words(), "Opening Music");
    assert_eq!(s.errand(), Some(Errand::FilesAsk), "its sign is beside it");
    // The sign takes nothing from Ask either.
    s.app.deed_press(Control::Jobs);
    assert_eq!(s.app.deed_steps().words(), "Opening Music");
    // A question of Ask's stands for as long as it likes.
    let ask = Outcome::Which {
        asks: "Which Teams?".into(),
        answers: vec!["Teams".into(), "Teams (work)".into()],
    };
    let act = Act::Open {
        app: "Teams".into(),
    };
    assert!(s.app.deed_outcome(&act, ask, Sent::Words));
    for _ in 0..20 {
        wait(&mut s.app, 0.5)
    }
    assert_eq!(s.app.deed_steps().words(), "Which Teams?");
    stood(&mut s.app, 1.);
    s.app.deed_answer(Some(0));
    assert_eq!(s.app.deeds.chosen.take(), Some(Chosen::Which(Some(0))));
    let done = Outcome::Done {
        says: "Opened Teams".into(),
        undo: None,
    };
    s.app.deed_outcome(&act, done, Sent::Words);
    s.app.deed_tick(now());
    assert_eq!(s.app.deed_steps().words(), "Opened Teams");
    wait(&mut s.app, TOLD + 0.1);
    assert!(s.app.deed_steps().asks() && s.app.deed_steps().files);
    assert_eq!(s.app.deed_steps().words(), "“x.txt” is in “b” already");
    stood(&mut s.app, 1.);
    s.app.deed_press(Control::Answer(1));
    s.until("rest", |app| app.island().errand.is_none());
    s.end()
}
/// A window of Files in front has its own sheet and its own line. When the
/// user has gone on to something else, the Notch asks.
#[test]
fn a_window_in_front_says_it_itself() {
    let mut s = Stage::new("notch-front");
    let mut window = Other::new(&s.room);
    s.app.deeds.files.in_front = true;
    let from = s.room.file("a/x.txt", "new");
    s.room.file("b/x.txt", "old");
    let to = s.room.at("b");
    s.meet(&mut window);
    let n = window.jobs.ask(Wish::Copy(vec![from], to, false));
    window.until(|b| b.asking().next().is_some());
    s.until("the sign", |app| {
        app.island().errand == Some(Errand::FilesAsk)
    });
    assert!(!s.app.deed_steps().shows());
    s.app.deeds.files.in_front = false;
    s.asks();
    s.app.deeds.files.in_front = true;
    s.app.deed_press(Control::Answer(0));
    window.until(|b| b.job(n).is_some_and(Job::is_over));
    s.until("rest", |app| app.deeds.files.open().next().is_none());
    s.app.deed_tick(now());
    assert!(!s.app.deed_steps().shows(), "the window has said it");
    assert!(s.app.deeds.files.ends.is_empty());
    drop(window);
    s.end()
}
/// What went wrong is read in the window that is in front. When that goes
/// before anybody can have read it, it is the Notch's to tell.
#[test]
fn a_window_that_goes_leaves_it_to_the_notch() {
    let mut s = Stage::new("notch-left");
    let mut window = Other::new(&s.room);
    s.app.deeds.files.in_front = true;
    let there = s.room.file("a/there.txt", "x");
    let gone = s.room.at("a/gone.txt");
    let to = s.room.folder("b");
    s.meet(&mut window);
    for stays in [false, true] {
        let from = vec![there.clone(), gone.clone()];
        let n = window.jobs.ask(Wish::Copy(from, to.clone(), true));
        window.until(|b| b.job(n).is_some_and(Job::is_over));
        s.until("the end", |app| !app.deeds.files.ends.is_empty());
        std::thread::sleep(Duration::from_millis(700));
        s.app.deed_tick(now());
        assert_eq!(s.app.deed_steps().words(), "", "the window says it");
        if stays {
            s.app.deed_tick(now() + READS);
            assert!(s.app.deeds.files.ends.is_empty())
        }
        s.app.deeds.files.in_front = false;
        s.app.deed_tick(now());
        assert_eq!(s.app.deed_steps().shows(), !stays);
        s.app.deeds.files.in_front = true;
        if !stays {
            assert_eq!(s.app.deed_steps().mark(), At::Failed);
            s.app.deed_press(Control::Undo);
            s.says("Undone");
            s.app.files_give_way()
        }
    }
    drop(window);
    s.end()
}
/// The page in the menu of the bin's tile, with so much in the bin as far as
/// the Dock knows.
fn bin_page(s: &mut Stage, items: u64, bytes: u64) {
    use crate::menu::{Item, Menu};
    s.app.items.bin = recycle::Bin { items, bytes };
    s.app.bin_opens();
    let rows: Vec<Item> = crate::menu::confirm_empty_items(&s.app.bin_holds());
    s.app.popup = Some(Menu::new(rows, Some(0), 0))
}
fn page_says(app: &App) -> &str {
    app.popup.as_ref().unwrap().rows[1].label()
}
fn thrown(s: &mut Stage, names: &[&str]) {
    let file = |name: &&str| s.room.file(&format!("a/{name}"), name);
    let files = names.iter().map(file).collect();
    let n = s.jobs().ask(Wish::Recycle(files));
    s.until("it is in the bin", |app| {
        app.deeds.files.job(n).is_some_and(Job::is_over)
    });
    s.until("the end", |app| app.deed_steps().shows());
    s.app.files_give_way()
}
/// A yes to the page is one to what the page said. What came into the bin
/// after that stays there.
#[test]
fn the_bin_loses_what_the_page_has_said() {
    let mut s = Stage::new("notch-bin");
    thrown(&mut s, &["1.txt", "2.txt"]);
    assert_eq!(s.room.in_bin().len(), 2);
    bin_page(&mut s, 3, 1);
    assert_eq!(page_says(&s.app), "Empty 3 items");
    s.until("the engine has counted", |app| {
        page_says(app) == "Empty 2 items, 10 B"
    });
    // The page asks, and nobody else.
    std::thread::sleep(Duration::from_millis(900));
    s.app.deed_tick(now());
    assert!(!s.app.deed_steps().shows() && s.errand().is_none());
    let late = s.room.file("a/late.txt", "late");
    let mut other = Other::new(&s.room);
    let n = other.jobs.ask(Wish::Recycle(vec![late.clone()]));
    other.until(|b| b.job(n).is_some_and(Job::is_over));
    s.app.popup = None;
    s.app.empty_bin();
    s.says("2 items permanently deleted");
    assert_eq!(s.app.deed_steps().key(), None);
    assert_eq!(s.room.in_bin(), [late]);
    drop(other);
    s.end()
}
/// A page that is closed again has asked nothing, and one that nobody opens
/// costs nothing.
#[test]
fn a_page_that_is_closed_empties_nothing() {
    let mut s = Stage::new("notch-page");
    s.app.handover.pretends = false;
    s.app.items.bin = recycle::Bin { items: 7, bytes: 1 };
    s.app.bin_opens();
    assert!(s.app.deeds.files.bin.is_none());
    assert_eq!(s.app.bin_holds(), "7 items");
    s.app.handover.pretends = true;
    thrown(&mut s, &["1.txt"]);
    for counted in [true, false] {
        bin_page(&mut s, 1, 1);
        if counted {
            s.until("the engine has counted", |app| {
                page_says(app) == "Empty 1 item, 5 B"
            })
        }
        s.app.popup = None;
        s.until("it is over", |app| {
            app.deeds.files.quiet.is_empty() && app.deeds.files.bin.is_none()
        });
        assert!(s.jobs().board.jobs.is_empty());
        assert!(!s.app.deed_steps().shows() && s.errand().is_none());
        assert_eq!(s.room.in_bin().len(), 1)
    }
    s.end()
}
/// Somebody is quicker than the engine. Where the Dock knew how many there
/// are and how large, that is a yes to them, and otherwise the Notch asks with
/// the right figures.
#[test]
fn a_quick_yes_is_to_what_was_said() {
    let mut s = Stage::new("notch-quick");
    // As many as before may be others by now.
    for (said, bytes, asks) in [(2, 10, false), (1, 10, true), (2, 900, true)] {
        thrown(&mut s, &["1.txt", "2.txt"]);
        bin_page(&mut s, said, bytes);
        s.app.popup = None;
        s.app.empty_bin();
        if asks {
            s.asks();
            let words = s.app.deed_steps().words();
            assert_eq!(words, "Delete 2 items permanently? 10 B");
            assert_eq!(s.answers(), ["Skip", "Empty Recycle Bin"]);
            assert_eq!(s.room.in_bin().len(), 2);
            s.app.deed_press(Control::Answer(1))
        }
        s.says("2 items permanently deleted");
        assert!(s.room.in_bin().is_empty());
        s.app.files_give_way()
    }
    s.end()
}
/// What is dropped on the bin's tile goes there by the engine, all together,
/// and can be taken back. For everybody else no job begins, and a name that
/// may not go there is no job either.
#[test]
fn files_dropped_on_the_bin_can_be_taken_back() {
    let mut s = Stage::new("notch-drop");
    let file = |name: &str| s.room.file(&format!("a/{name}"), name);
    let files = vec![file("1.txt"), file("2.txt")];
    s.app.handover.pretends = false;
    s.app.recycle(files.clone());
    s.app.handover.pretends = true;
    s.app
        .recycle(vec![files[0].clone(), r"D:\Old\file.txt".into()]);
    s.app.recycle(vec![]);
    assert!(s.jobs().board.jobs.is_empty());
    s.app.recycle(files.clone());
    s.says("2 items moved to the Recycle Bin");
    assert_eq!(s.app.deed_steps().key(), Some(&Key::Undo));
    assert_eq!(s.room.in_bin(), files);
    s.app.deed_press(Control::Undo);
    s.says("Undone");
    assert!(s.room.in_bin().is_empty());
    assert_eq!(s.room.names("a"), ["1.txt", "2.txt"]);
    s.end()
}
/// A file that another program has open stays where it is and is named. What
/// the bin cannot take is asked on the Notch, and nothing goes for good
/// without a yes to that. Another job goes on while the question stands there.
#[test]
fn the_bin_asks_and_holds_nobody_up() {
    use std::os::windows::fs::OpenOptionsExt;
    let mut s = Stage::new("notch-held");
    let free = s.room.file("a/free.txt", "free");
    let used = s.room.file("a/used.txt", "used");
    let open = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&used)
        .unwrap();
    s.app.recycle(vec![free.clone(), used.clone()]);
    s.until("the end", |app| app.deed_steps().mark() == At::Failed);
    let words = s.app.deed_steps().words();
    assert!(words.contains("“used.txt”: Another app is using it"));
    assert_eq!(s.room.in_bin(), [free]);
    assert_eq!(s.room.names("a"), ["used.txt"]);
    drop(open);
    s.app.deed_press(Control::Undo);
    s.says("Undone");
    s.app.files_give_way();
    s.room.rules.no_bin.store(true, SeqCst);
    s.room.folder("b");
    let large = s.room.file("a/large.txt", "large");
    for (i, stays) in [(0, true), (1, false)] {
        s.app.recycle(vec![large.clone()]);
        s.asks();
        let words = s.app.deed_steps().words();
        assert_eq!(words, "The Recycle Bin can’t take “large.txt”");
        assert_eq!(s.answers(), ["Skip", "Delete permanently"]);
        let name = format!("other {i}.txt");
        let other = s.room.file(&format!("a/{name}"), &name);
        let n = s.copy(vec![other], "b");
        s.until("the other job", |app| {
            app.deeds.files.job(n).is_none_or(Job::is_over)
        });
        assert_eq!(s.room.read(&format!("b/{name}")), name);
        assert!(s.app.deed_steps().asks() && large.exists());
        s.app.deed_press(Control::Answer(i));
        s.until("the end", |app| {
            app.deeds.files.open().next().is_none() && app.deeds.files.ends.is_empty()
        });
        assert_eq!(large.exists(), stays);
        s.app.files_give_way()
    }
    s.end()
}
#[test]
fn what_failed_is_named_and_shown_where_it_is() {
    let mut s = Stage::new("notch-fails");
    let there = s.room.file("a/there.txt", "x");
    let gone = s.room.at("a/gone.txt");
    s.room.folder("b");
    s.copy(vec![there, gone.clone()], "b");
    s.says("1 item copied, 1 failed. “gone.txt”: It’s no longer there");
    let steps = s.app.deed_steps();
    // What was done can still be taken back.
    assert_eq!((steps.mark(), steps.key()), (At::Failed, Some(&Key::Undo)));
    s.app.deed_press(Control::Undo);
    s.says("Undone");
    // Nothing at all was done here.
    s.copy(vec![gone.clone()], "b");
    s.until("the end", |app| app.deed_steps().mark() == At::Failed);
    let see = Key::Offer(words::SEE.into());
    assert_eq!(s.app.deed_steps().key(), Some(&see));
    s.app.deed_press(Control::Offer);
    assert_eq!(s.app.handover.asked[1], [gone]);
    assert!(!s.app.deed_steps().shows());
    s.end()
}
/// What failed is not lost because Ask spoke in between.
#[test]
fn what_failed_is_told_again_after_ask() {
    let mut s = Stage::new("notch-again");
    let gone = s.room.at("a/gone.txt");
    s.room.folder("a");
    s.room.folder("b");
    s.copy(vec![gone], "b");
    s.until("the end", |app| app.deed_steps().mark() == At::Failed);
    let says = s.app.deed_steps().words();
    let done = Outcome::Done {
        says: "Volume at 40%".into(),
        undo: None,
    };
    let act = Act::Mute {
        of: Of::Screen,
        on: true,
    };
    s.app.deed_outcome(&act, done, Sent::Words);
    s.app.deed_tick(now());
    assert_eq!(s.app.deed_steps().words(), "Volume at 40%");
    wait(&mut s.app, TOLD + 0.1);
    assert_eq!(s.app.deed_steps().words(), says);
    s.end()
}
#[test]
fn a_job_whose_drive_has_gone_can_be_tried_again() {
    let mut s = Stage::new("notch-gone");
    s.slow(60);
    let from = s.large(12);
    let to = s.room.at("b");
    let n = s.copy(from, "b");
    s.until("some of it", |app| {
        let job = app.deeds.files.job(n);
        job.and_then(Job::share).is_some_and(|share| share > 0.1)
    });
    *s.room.rules.gone.lock().unwrap() = Some(to);
    let again = Key::Offer(words::AGAIN.into());
    s.until("the trouble", |app| app.deed_steps().key() == Some(&again));
    let halted = |app: &App| {
        let job = app.deeds.files.job(n).unwrap();
        matches!(job.state, Stands::Halted(_))
    };
    assert!(halted(&s.app));
    assert_eq!(s.errand(), Some(Errand::FilesAsk));
    // Once it was read it waits behind the sign.
    wait(&mut s.app, BACK as f64 + 0.1);
    wait(&mut s.app, 1.);
    assert!(!s.app.deed_steps().shows());
    s.app.island_click(Control::Jobs).unwrap();
    // Not back yet, and it says so once more.
    s.app.deed_press(Control::Offer);
    assert!(!s.app.deed_steps().shows());
    s.until("the trouble again", |app| {
        app.deed_steps().key() == Some(&again)
    });
    *s.room.rules.gone.lock().unwrap() = None;
    s.app.deed_press(Control::Offer);
    s.says("12 items copied");
    assert_eq!(s.room.names("b").len(), 12);
    s.end()
}
/// It is called off instead. The half file that stays on the drive is named,
/// with where it lies, beside what had moved by then.
#[test]
fn a_half_file_is_named_when_a_job_is_called_off() {
    let mut s = Stage::new("notch-half");
    s.slow(100);
    let from = s.large(8);
    let to = s.room.at("b");
    *s.room.rules.other.lock().unwrap() = Some(to.clone());
    let n = s.jobs().ask(Wish::Move(from, to.clone()));
    s.until("some of it", |app| {
        let job = app.deeds.files.job(n);
        job.and_then(Job::share).is_some_and(|share| share > 0.3)
    });
    *s.room.rules.gone.lock().unwrap() = Some(to);
    let again = Key::Offer(words::AGAIN.into());
    s.until("the trouble", |app| app.deed_steps().key() == Some(&again));
    s.jobs().cancel(n);
    s.until("the end", |app| app.deed_steps().key() == Some(&Key::Undo));
    let words = s.app.deed_steps().words();
    for part in [
        "moved, ",
        " cancelled. Part of “",
        ".txt” is saved in “b” as “.sable-",
    ] {
        assert!(words.contains(part), "{words}")
    }
    s.end()
}
/// Files are dropped on the Dock's bin while a job is held up. One that the
/// job needs stays where it is, and that is said at once. What did go is said
/// too, with the step that takes it back, and then the job calls again.
#[test]
fn what_the_bin_did_is_said_while_a_job_is_held_up() {
    let mut s = Stage::new("notch-needed");
    s.slow(60);
    let from = s.large(12);
    let to = s.room.at("b");
    let n = s.copy(from.clone(), "b");
    s.until("some of it", |app| {
        let job = app.deeds.files.job(n);
        job.and_then(Job::share).is_some_and(|share| share > 0.1)
    });
    *s.room.rules.gone.lock().unwrap() = Some(to);
    let again = Key::Offer(words::AGAIN.into());
    let held = |app: &App| app.deed_steps().key() == Some(&again);
    s.until("the trouble", held);
    let free = s.room.file("c/free.txt", "free");
    s.app.recycle(vec![from[11].clone()]);
    s.app.recycle(vec![free.clone()]);
    s.until("why it stays", |app| {
        let words = app.deed_steps().words();
        words.contains("“11.txt”: Another job that is not done needs this file")
    });
    let read = s.app.deeds.files.later.contains(&n);
    assert!(!read, "it did not wait until the job was read");
    s.until("that the other one went", |app| {
        app.deeds.files.ends.len() == 1 || app.deed_steps().key() == Some(&Key::Undo)
    });
    // It is said once the first was read, however long that takes.
    wait(&mut s.app, BACK as f64 + 0.1);
    s.says("“free.txt” moved to the Recycle Bin");
    assert_eq!(s.app.deed_steps().key(), Some(&Key::Undo));
    assert_eq!(s.room.in_bin(), [free]);
    assert!(from[11].exists());
    wait(&mut s.app, TOLD + 0.1);
    stood(&mut s.app, BACK + 0.1);
    s.until("the job again", held);
    s.end()
}
/// No window of Files is open when the stick is put in again. Windows tells
/// the shell, and the job goes on without anybody having to say so.
#[test]
fn a_stick_that_comes_back_is_enough() {
    let mut s = Stage::new("notch-stick");
    s.slow(60);
    let from = s.large(12);
    let to = s.room.at("b");
    let n = s.copy(from, "b");
    s.until("some of it", |app| {
        let job = app.deeds.files.job(n);
        job.and_then(Job::share).is_some_and(|share| share > 0.1)
    });
    *s.room.rules.gone.lock().unwrap() = Some(to);
    s.until("the trouble", |app| {
        app.island().errand == Some(Errand::FilesAsk)
    });
    // The worker has nothing to do meanwhile.
    s.room.is_quiet();
    *s.room.rules.gone.lock().unwrap() = None;
    s.slow(0);
    let (before, hwnd) = (s.room.rules.started.load(SeqCst), s.app.search.hwnd());
    let tell = |what: u32| unsafe {
        SendMessageW(hwnd, WM_DEVICECHANGE, Some(WPARAM(what as usize)), None);
    };
    // Another one that goes is nothing to it.
    tell(DBT_DEVICEREMOVECOMPLETE);
    s.app.deed_tick(now());
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(s.room.rules.started.load(SeqCst), before);
    tell(DBT_DEVICEARRIVAL);
    s.says("12 items copied");
    assert_eq!(s.room.names("b").len(), 12);
    // Nobody is woken for one that no job waits for.
    s.room.is_quiet();
    let before = s.room.rules.started.load(SeqCst);
    tell(DBT_DEVICEARRIVAL);
    s.app.deed_tick(now());
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(s.room.rules.started.load(SeqCst), before);
    s.end()
}
/// Behind a full-screen app and beside a voice nothing about a file is said.
#[test]
fn a_file_waits_behind_a_film() {
    let mut s = Stage::new("notch-film");
    let at = s.app.notch_at;
    s.app.screens[at].fullscreen = true;
    s.clash();
    s.until("the question", |app| {
        app.deeds.files.open().any(|j| !j.questions().is_empty())
    });
    s.app.deed_tick(now());
    assert!(!s.app.deed_steps().shows() && !s.app.screens[at].notch_visible());
    s.app.screens[at].fullscreen = false;
    s.app.deed_tick(now());
    assert!(s.app.deed_steps().asks());
    s.end()
}
/// Without a Notch the Side Notch has the line, and says how far it is.
#[test]
fn the_side_notch_stands_in() {
    let mut s = Stage::new("notch-side");
    for screen in &mut s.app.screens {
        screen.notch_wanted = false
    }
    s.app.side_notch.away = false;
    s.slow(120);
    let from = s.large(16);
    let n = s.copy(from, "b");
    s.until("the line", |app| app.deed_beside().is_some());
    assert!(s.app.deed_steps().running() && !s.app.deed_calls());
    wait(&mut s.app, 100.);
    assert!(
        s.app.deed_beside().is_some(),
        "there is no sign to go behind"
    );
    s.app.side_notch.away = false;
    s.app.deed_pick(0);
    assert!(s.job(n).unwrap().stopping);
    s.until("its end", |app| app.deed_steps().mark() == At::Left);
    s.slow(0);
    s.clash();
    s.until("the question", |app| app.deed_steps().asks());
    assert!(s.app.deed_calls());
    stood(&mut s.app, 1.);
    // The last button is none of the answers.
    s.app.deed_pick(3);
    assert!(!s.app.deed_steps().shows());
    s.end()
}
/// Nobody who does not use Files has a window, a thread or a sign of it.
#[test]
fn who_does_not_use_files_has_nothing_of_it() {
    let (_com, mut app) = shell();
    app.sync_files();
    app.deed_tick(now());
    let work = &app.deeds.files;
    assert!(work.ear.is_none() && work.jobs.is_none() && app.deed_due().is_none());
    // Whoever does has an ear and nothing else until a worker comes.
    app.handover.pretends = true;
    app.deeds.files.ear = Ear::new(|| {}).ok();
    app.deed_tick(now());
    assert!(app.deeds.files.jobs.is_none() && app.deed_due().is_none());
    app.handover.pretends = false;
    app.sync_files();
    assert!(app.deeds.files.ear.is_none());
}
#[test]
fn no_name_turns_the_letters_of_a_line_round() {
    let q = |clash| Question {
        id: 1,
        from: "C:\\a\\bill\u{202e}fdp.exe".into(),
        to: Some("C:\\b\\bill\u{202e}fdp.exe".into()),
        clash,
        answers: vec![],
    };
    let turns = |s: &str| s.contains('\u{202e}');
    for clash in [
        Clash::Taken(1, 1, false, true),
        Clash::Twin,
        Clash::NoBin,
        Clash::Forever,
        Clash::Streams(vec![]),
        Clash::Stuck(32),
        Clash::Stuck(5),
        Clash::Encryption,
    ] {
        let q = q(clash);
        let says = says::asks(&q, 1);
        assert!(says.contains("billfdp.exe") && !turns(&says), "{says}");
        assert!(!says::asks(&q, 3).contains("bill"));
    }
    let about = says::about(Path::new("bill\u{202e}fdp.exe"), "Gone. Look for it");
    assert_eq!(about, "“billfdp.exe”: Gone");
    // Where it cannot be taken back the button says so.
    let gone = q(Clash::Taken(1, 1, false, false));
    assert_eq!(
        says::answer(&gone, 1, Reply::Replace),
        "Replace permanently"
    );
}
