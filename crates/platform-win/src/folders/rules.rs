//! What becomes of a File Explorer window that has just been made, apart
//! from Windows, so every way it can go is tested without one.
//!
//! Where it is not clear who asked for a window or a tab, or whether the file
//! manager has shown it, the window stays with Explorer.
use super::*;
use std::sync::Mutex;

/// Where an Explorer window is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// A folder on a disk or a share.
    Folder(PathBuf),
    /// This PC or Home: what opens when no folder is named.
    Home,
}
/// What an Explorer window has shown so far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Look {
    /// Nothing yet: it is still being made.
    Soon,
    /// Something only Explorer can show, including an unreadable selection.
    Other,
    At {
        place: Place,
        /// Every selected file or folder, in Explorer's order.
        chosen: Vec<PathBuf>,
        /// Its list is complete, so a selection has had its chance.
        full: bool,
    },
}
/// This PC, Home and Quick access, by the names the shell parses.
const HOMES: [&str; 3] = [
    "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
    "::{F874310E-B6B7-47DC-BC84-B9E6B38F5903}",
    "::{679F85CB-0220-4080-B29B-5540CC05AAB6}",
];
/// Which place a shell name and its attributes stand for, or nothing where
/// only Explorer can show it. A zip archive is a file that lists like a
/// folder, and a library has a file behind it: neither is a folder on disk.
pub fn place(name: &str, attributes: u32, path: Option<&str>) -> Option<Place> {
    const FOLDER: u32 = 0x2000_0000; // SFGAO_FOLDER
    const ON_DISK: u32 = 0x4000_0000; // SFGAO_FILESYSTEM
    const STREAM: u32 = 0x0040_0000; // SFGAO_STREAM
    if HOMES.iter().any(|h| h.eq_ignore_ascii_case(name)) {
        return Some(Place::Home);
    }
    let folder = attributes & (FOLDER | ON_DISK | STREAM) == FOLDER | ON_DISK;
    // A folder on an excluded drive belongs to Explorer even where it came
    // straight from another app and no --open process marked it for us.
    path.filter(|p| folder && Path::new(p).is_absolute() && !crate::apart::holds(Path::new(p)))
        .map(|p| Place::Folder(p.into()))
}
/// Whether a shell name is of the Control Panel, one of its pages or one of
/// the folders that are a page of it: the network connections, the installed
/// programs and the printers.
pub fn settings(name: &str) -> bool {
    const PANEL: [&str; 6] = [
        "::{26EE0668-A00A-44D7-9371-BEB064C98683}",
        "::{21EC2020-3AEA-1069-A2DD-08002B30309D}",
        "::{5399E694-6CE5-4D6C-8FCE-1D8870FDCBA0}",
        "::{7007ACC7-3202-11D1-AAD2-00805FC1270E}",
        "::{7B81BE6A-CE2B-4676-A29E-EB907A5126C5}",
        "::{2227A280-3AEA-1069-A2DE-08002B30309D}",
    ];
    let name = name.to_uppercase();
    PANEL.iter().any(|p| name.contains(p))
}

/// The places given to the file manager in the last minute. One that comes
/// straight back was sent back by the file manager itself, or asked for again
/// by someone who wants Explorer. So was one that keeps coming back.
pub struct Guard(Mutex<Vec<Given>>);
struct Given {
    place: Place,
    /// When it was last given away, came back or was opened.
    at: Instant,
    /// Each time it came back.
    returns: Vec<Instant>,
}
pub static GUARD: Guard = Guard(Mutex::new(Vec::new()));
const AGAIN: Duration = Duration::from_secs(4);
const MINUTE: Duration = Duration::from_secs(60);
/// A slow file manager sends a folder back later than `AGAIN`. It gets it
/// once more, and not a third time.
const RETURNS: usize = 2;
impl Guard {
    /// The place is with the file manager now.
    pub fn remember(&self, place: &Place) {
        self.remember_at(place, Instant::now())
    }
    fn remember_at(&self, place: &Place, now: Instant) {
        self.given(place, now, |given, _| given.at = now)
    }
    /// Whether a place may go to the file manager. It looks and remembers in
    /// one step, so that two windows for one folder never both pass.
    fn admits(&self, place: &Place, now: Instant) -> bool {
        self.given(place, now, |given, new| {
            let soon = !new && now.duration_since(given.at) < AGAIN;
            given.at = now;
            if new {
                return true;
            }
            given.returns.push(now);
            !soon && given.returns.len() < RETURNS
        })
    }
    fn given<T>(&self, place: &Place, now: Instant, then: impl FnOnce(&mut Given, bool) -> T) -> T {
        let same = |a: &Place| match (a, place) {
            (Place::Folder(a), Place::Folder(b)) => a
                .to_string_lossy()
                .trim_end_matches('\\')
                .eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches('\\')),
            (a, b) => a == b,
        };
        let recent = |at: &Instant| now.duration_since(*at) < MINUTE;
        let mut all = self.0.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|given| recent(&given.at));
        let known = all.iter().position(|given| same(&given.place));
        let i = known.unwrap_or_else(|| {
            all.push(Given {
                place: place.clone(),
                at: now,
                returns: vec![],
            });
            all.len() - 1
        });
        all[i].returns.retain(recent);
        then(&mut all[i], known.is_none())
    }
}

/// What the user's hands were doing when Explorer made a window or a tab.
#[derive(Clone, Copy, Debug, Default)]
pub struct Hands {
    /// Held now. It keeps a folder with Explorer.
    pub shift: bool,
    /// Held now, or pressed a moment ago.
    pub ctrl: bool,
    pub button: bool,
    /// The window under the pointer.
    pub over: isize,
    /// Since the last key, click or movement.
    pub idle: Duration,
}
/// How long an answer to a key or a click may take to appear.
const ANSWER: Duration = Duration::from_millis(1500);
impl Hands {
    /// Whether a new window is the user's own doing: a tab dragged out, or a
    /// folder opened in a new window from `from`, the Explorer window they
    /// were working in. A click in any other program is that program's
    /// request, and is what the watch is for.
    pub fn made_window(&self, window: isize, from: Option<isize>) -> bool {
        self.shift
            || from.is_some_and(|from| {
                self.idle < ANSWER && (self.ctrl || self.over == from || self.over == window)
            })
    }
    /// Whether a tab in an open window is the user's own doing. `front` says
    /// how long the window had been in front, and whether a click on it is
    /// what brought it there.
    pub fn made_tab(&self, window: isize, front: Front) -> bool {
        let here = self.button && self.over == window || front.clicked;
        // Nobody makes a tab by hand in a minimized window, though Windows
        // may still call it the one in front.
        let working = !front.minimized && front.lasted.is_some_and(|t| t >= SENT);
        self.shift || self.ctrl || here || working
    }
}
/// A window that has only just come to the front came for the tab.
const SENT: Duration = Duration::from_millis(400);
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Front {
    /// Nothing where the window is not the one in front.
    pub lasted: Option<Duration>,
    pub clicked: bool,
    pub minimized: bool,
}

/// One Explorer window and the file manager, as the rules see them.
pub trait Desk {
    fn now(&self) -> Instant;
    /// Let a moment pass. False when `holds` is.
    fn rest(&mut self) -> bool;
    /// False once the watch has ended.
    fn holds(&self) -> bool;
    fn look(&mut self) -> Look;
    /// Only a tab, in a window that stays.
    fn tab(&self) -> bool;
    /// The user can see it, and so may be using it.
    fn in_sight(&self) -> bool;
    /// Something is being typed in it, such as a new name for a file.
    fn typing(&self) -> bool;
    /// Sable itself is the file manager. What it sends to Explorer is marked,
    /// so nothing has to be guessed from what comes back.
    fn ours(&self) -> bool {
        false
    }
    /// This was sent to Explorer, and is its own.
    fn sent(&mut self, _: &Place) -> bool {
        false
    }
    fn start(&mut self, place: &Place, chosen: &[PathBuf]) -> bool;
    /// The file manager has a window for it.
    fn arrived(&mut self) -> bool;
    fn close(&mut self);
    fn gone(&mut self) -> bool;
}
/// How it went. All but the first leave the window with Explorer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Handed,
    NotAFolder,
    Again,
    Unreadable,
    NotStarted,
    NoWindow,
    /// It was somewhere else, or in use, when it was to be closed.
    Changed,
    NotClosed,
    Stopped,
}
/// How long each step may take. A window that is hidden is never kept so for
/// longer than these together.
const READ: Duration = Duration::from_millis(3000);
/// The same where Sable is the file manager: it takes the PC's folders from
/// Explorer altogether, so a window that nobody can read is seen soon.
const READ_OURS: Duration = Duration::from_millis(1000);
const CHOOSE: Duration = Duration::from_millis(1500);
pub const ARRIVE: Duration = Duration::from_millis(4000);
const CHECK: Duration = Duration::from_millis(300);
const LEAVE: Duration = Duration::from_millis(1500);
/// The longest a window can be on its way.
pub const LONGEST: Duration = Duration::from_millis(10500);
/// A window may pass through Home on its way to a folder. It has to be there,
/// complete, for this long.
const SETTLED: Duration = Duration::from_millis(150);

/// Give one Explorer window, or one tab of it, to the file manager. It is
/// closed only once the file manager has shown its own.
pub fn hand_over(desk: &mut impl Desk, guard: &Guard) -> End {
    let (place, chosen) = match read(desk) {
        Ok(found) => found,
        Err(end) => return end,
    };
    if desk.sent(&place) {
        return End::Again;
    }
    // Home cannot show a selection. Other managers are started with at
    // most one file, and only Sable can take a list of names.
    if !chosen.is_empty() && (place == Place::Home || !desk.ours() && chosen.len() > 1) {
        return End::NotStarted;
    }
    if !desk.ours() && !guard.admits(&place, desk.now()) {
        return End::Again;
    }
    if !desk.start(&place, &chosen) {
        return End::NotStarted;
    }
    let from = desk.now();
    while !desk.arrived() {
        if desk.now() - from > ARRIVE {
            return End::NoWindow;
        }
        if !desk.rest() {
            return End::Stopped;
        }
    }
    // The file manager may only now send it back.
    guard.remember_at(&place, desk.now());
    // Meanwhile it can have gone somewhere else, or be in use.
    let from = desk.now();
    loop {
        if !desk.holds() {
            return End::Stopped;
        }
        match desk.look() {
            Look::At {
                place: now,
                chosen: files,
                ..
            } if now == place => {
                // A hidden window can acquire a selection late. Sable must
                // have received all of it, even when nobody could see it.
                let visible = desk.in_sight();
                if visible && desk.typing()
                    || files != chosen && (visible || desk.ours() || files.len() > 1)
                {
                    return End::Changed;
                }
                break;
            }
            Look::Soon if desk.now() - from < CHECK => {}
            _ => return End::Changed,
        }
        if !desk.rest() {
            return End::Stopped;
        }
    }
    desk.close();
    let from = desk.now();
    while !desk.gone() {
        if desk.now() - from > LEAVE {
            return End::NotClosed;
        }
        if !desk.rest() {
            return End::Stopped;
        }
    }
    End::Handed
}
/// Where it is and what is selected there, once that can be relied on.
fn read(desk: &mut impl Desk) -> std::result::Result<(Place, Vec<PathBuf>), End> {
    let start = desk.now();
    let limit = if desk.ours() { READ_OURS } else { READ };
    let mut at: Option<(Place, Instant)> = None;
    let mut complete = None;
    loop {
        let look = desk.look();
        let now = desk.now();
        match look {
            Look::Soon => complete = None,
            Look::Other => return Err(End::NotAFolder),
            Look::At {
                place,
                chosen,
                full,
            } => {
                // A new tab made by hand opens at Home.
                if place == Place::Home && desk.tab() {
                    return Err(End::NotAFolder);
                }
                let since = match &at {
                    Some((known, since)) if *known == place => *since,
                    None | Some((Place::Home, _)) => {
                        complete = None;
                        now
                    }
                    // It went somewhere else while it was read.
                    Some(_) => return Err(End::Unreadable),
                };
                at = Some((place.clone(), since));
                complete = full.then(|| complete.unwrap_or(now));
                let ready = match place {
                    Place::Home => complete.is_some_and(|c| now - c >= SETTLED),
                    // Explorer selects a file only after its list has loaded.
                    Place::Folder(_) => !chosen.is_empty() || full || now - since >= CHOOSE,
                };
                if ready {
                    return Ok((place, chosen));
                }
            }
        }
        let folder = matches!(at, Some((Place::Folder(_), _)));
        if now - start > if folder { limit + CHOOSE } else { limit } {
            return Err(End::Unreadable);
        }
        if !desk.rest() {
            return Err(End::Stopped);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DIR: &str = r"C:\Work\Plans";
    fn at(chosen: Option<&str>, full: bool) -> Look {
        Look::At {
            place: Place::Folder(DIR.into()),
            chosen: chosen.into_iter().map(PathBuf::from).collect(),
            full,
        }
    }
    fn home(full: bool) -> Look {
        Look::At {
            place: Place::Home,
            chosen: vec![],
            full,
        }
    }
    /// A window that goes through a list of looks, ten milliseconds each,
    /// and stays at the last.
    struct Fake {
        time: Instant,
        looks: Vec<Look>,
        step: usize,
        starts: bool,
        arrives_after: Option<usize>,
        closes: bool,
        stop_at: Option<usize>,
        started: Option<(Place, Vec<PathBuf>)>,
        waited: usize,
        closed: bool,
        tab: bool,
        in_sight: bool,
        typing: bool,
        /// What it shows once the file manager has been started.
        then: Option<Look>,
        ours: bool,
        sent: Option<Place>,
    }
    impl Fake {
        fn new(looks: &[Look]) -> Self {
            Self {
                time: Instant::now(),
                looks: looks.to_vec(),
                step: 0,
                starts: true,
                arrives_after: Some(3),
                closes: true,
                stop_at: None,
                started: None,
                waited: 0,
                closed: false,
                tab: false,
                in_sight: false,
                typing: false,
                then: None,
                ours: false,
                sent: None,
            }
        }
    }
    impl Desk for Fake {
        fn now(&self) -> Instant {
            self.time
        }
        fn rest(&mut self) -> bool {
            self.time += Duration::from_millis(10);
            self.step += 1;
            self.holds()
        }
        fn holds(&self) -> bool {
            self.stop_at.is_none_or(|at| self.step < at)
        }
        fn look(&mut self) -> Look {
            if let (Some(_), Some(then)) = (&self.started, &self.then) {
                return then.clone();
            }
            self.looks[self.step.min(self.looks.len() - 1)].clone()
        }
        fn tab(&self) -> bool {
            self.tab
        }
        fn in_sight(&self) -> bool {
            self.in_sight
        }
        fn typing(&self) -> bool {
            self.typing
        }
        fn ours(&self) -> bool {
            self.ours
        }
        fn sent(&mut self, place: &Place) -> bool {
            self.sent.take_if(|sent| sent == place).is_some()
        }
        fn start(&mut self, place: &Place, chosen: &[PathBuf]) -> bool {
            self.started = Some((place.clone(), chosen.to_vec()));
            self.starts
        }
        fn arrived(&mut self) -> bool {
            self.waited += 1;
            self.arrives_after.is_some_and(|n| self.waited > n)
        }
        fn close(&mut self) {
            assert!(self.started.is_some(), "closed before anything was started");
            self.closed = true
        }
        fn gone(&mut self) -> bool {
            self.closed && self.closes
        }
    }
    fn guard() -> Guard {
        Guard(Mutex::new(vec![]))
    }
    fn run(fake: &mut Fake) -> End {
        hand_over(fake, &guard())
    }
    #[test]
    fn the_watch_leaves_excluded_folders_in_explorer() {
        let letter = crate::apart::always()[0];
        for path in [format!(r"{letter}:\Work"), format!(r"\\?\{letter}:\Work")] {
            assert_eq!(place(&path, 0x6000_0000, Some(&path)), None);
        }
    }
    #[test]
    fn a_folder_goes_over_once_its_list_is_full() {
        let mut w = Fake::new(&[Look::Soon, at(None, false), at(None, false), at(None, true)]);
        assert_eq!(run(&mut w), End::Handed);
        assert_eq!(w.started, Some((Place::Folder(DIR.into()), vec![])));
        assert!(w.closed);
    }
    #[test]
    fn a_selection_that_comes_late_goes_with_it() {
        let file = r"C:\Work\Plans\one.txt";
        let mut looks = vec![at(None, false); 40];
        looks.push(at(Some(file), false));
        let mut w = Fake::new(&looks);
        assert_eq!(run(&mut w), End::Handed);
        assert_eq!(w.started.unwrap().1, [PathBuf::from(file)]);
        // A list that never ends is not waited for without limit.
        let mut w = Fake::new(&[at(None, false)]);
        let start = w.time;
        assert_eq!(run(&mut w), End::Handed);
        assert!(w.started.unwrap().1.is_empty());
        assert!(w.time - start < CHOOSE + Duration::from_millis(100));
    }
    #[test]
    fn only_sable_takes_a_whole_selection_and_only_if_it_stays_the_same() {
        let folder = Path::new(DIR);
        let selected = |second: &str| Look::At {
            place: Place::Folder(folder.into()),
            chosen: vec![folder.join("one"), folder.join(second)],
            full: true,
        };
        let mut w = Fake::new(&[at(None, false), selected("two")]);
        w.ours = true;
        assert_eq!(run(&mut w), End::Handed);
        assert_eq!(
            w.started.unwrap().1,
            [folder.join("one"), folder.join("two")]
        );
        assert!(w.closed);

        for visible in [false, true] {
            for then in [selected("three"), Look::Other] {
                let mut w = Fake::new(&[selected("two")]);
                w.ours = true;
                w.in_sight = visible;
                w.then = Some(then);
                assert_eq!(run(&mut w), End::Changed);
                assert!(w.started.is_some() && !w.closed);
            }
        }
        let mut w = Fake::new(&[selected("two")]);
        assert_eq!(run(&mut w), End::NotStarted);
        assert!(w.started.is_none() && !w.closed);
    }
    /// Home at first sight is not believed: a window can pass through it.
    #[test]
    fn home_has_to_be_complete_and_stay() {
        let mut w = Fake::new(&[home(false), home(true)]);
        let start = w.time;
        assert_eq!(run(&mut w), End::Handed);
        assert_eq!(w.started, Some((Place::Home, vec![])));
        assert!(w.time - start >= SETTLED);
        // On its way to a folder, for a moment even complete.
        let mut looks = vec![home(true); 10];
        looks.extend([home(false), at(None, true)]);
        let mut w = Fake::new(&looks);
        assert_eq!(run(&mut w), End::Handed);
        assert_eq!(w.started, Some((Place::Folder(DIR.into()), vec![])));
        // Never complete: something else is still to come.
        let mut w = Fake::new(&[home(false)]);
        assert_eq!(run(&mut w), End::Unreadable);
        assert_eq!(w.started, None);
    }
    /// Each way it can fail leaves the window open, and in good time.
    #[test]
    fn the_window_stays_when_anything_goes_wrong() {
        type Change = fn(&mut Fake);
        let cases: [(End, &[Look], Change); 7] = [
            (End::NotAFolder, &[Look::Soon, Look::Other], |_| {}),
            (End::Unreadable, &[Look::Soon], |_| {}),
            (End::NotAFolder, &[at(None, false), Look::Other], |_| {}),
            (End::NotStarted, &[at(None, true)], |w| w.starts = false),
            (End::NoWindow, &[at(None, true)], |w| w.arrives_after = None),
            (End::Stopped, &[at(None, false)], |w| w.stop_at = Some(4)),
            (End::Stopped, &[at(None, true)], |w| w.stop_at = Some(2)),
        ];
        for (end, looks, change) in cases {
            let mut w = Fake::new(looks);
            change(&mut w);
            let start = w.time;
            assert_eq!(run(&mut w), end);
            assert!(!w.closed, "{end:?}");
            assert!(w.time - start < LONGEST, "{end:?}");
        }
        // Explorer was asked to close and did not: the caller shows it.
        let mut w = Fake::new(&[at(None, true)]);
        w.closes = false;
        assert_eq!(run(&mut w), End::NotClosed);
        assert!(READ + CHOOSE + ARRIVE + CHECK + LEAVE < LONGEST);
    }
    /// It is looked at once more just before it is closed.
    #[test]
    fn a_window_that_was_used_meanwhile_is_not_closed() {
        let elsewhere = Look::At {
            place: Place::Folder(r"C:\Work".into()),
            chosen: vec![],
            full: true,
        };
        let file = Some(r"C:\Work\Plans\one.txt");
        type Change = fn(&mut Fake);
        let cases: [(Look, Change); 5] = [
            (elsewhere, |_| {}),
            (Look::Other, |_| {}),
            // It cannot be read any more.
            (Look::Soon, |_| {}),
            // In plain sight, someone has selected or is renaming a file.
            (at(file, true), |w| w.in_sight = true),
            (at(None, true), |w| (w.in_sight, w.typing) = (true, true)),
        ];
        for (then, change) in cases {
            let mut w = Fake::new(&[at(None, true)]);
            w.then = Some(then.clone());
            change(&mut w);
            assert_eq!(run(&mut w), End::Changed, "{then:?}");
            assert!(w.started.is_some() && !w.closed);
        }
        // Nobody can have used one that is hidden. What Explorer selected
        // late does not hold it back.
        let mut w = Fake::new(&[at(None, true)]);
        w.then = Some(at(file, true));
        assert_eq!(run(&mut w), End::Handed);
        // Given back while the file manager was on its way.
        let mut w = Fake::new(&[at(None, true)]);
        (w.arrives_after, w.stop_at) = (Some(0), Some(0));
        assert_eq!(run(&mut w), End::Stopped);
        assert!(!w.closed);
    }
    #[test]
    fn a_folder_that_comes_straight_back_stays_with_explorer() {
        let guard = guard();
        let mut first = Fake::new(&[at(None, true)]);
        // It took its time: the seconds count from when it was there.
        first.arrives_after = Some(350);
        assert_eq!(hand_over(&mut first, &guard), End::Handed);
        let mut second = Fake::new(&[at(None, true)]);
        second.time = first.time + Duration::from_secs(1);
        assert_eq!(hand_over(&mut second, &guard), End::Again);
        assert_eq!(second.started, None);
        // Another folder is not held back.
        let mut other = Fake::new(&[Look::At {
            place: Place::Folder(r"C:\Work".into()),
            chosen: vec![],
            full: true,
        }]);
        other.time = second.time;
        assert_eq!(hand_over(&mut other, &guard), End::Handed);
        // Nor is this one when it has been quiet for a while.
        let mut later = Fake::new(&[at(None, true)]);
        later.time = second.time + MINUTE;
        assert_eq!(hand_over(&mut later, &guard), End::Handed);
    }
    /// Sable says what it sends to Explorer. So a folder that is asked for
    /// again and again is Sable's each time, and only a marked one is not.
    #[test]
    fn sable_takes_every_folder_but_the_one_it_sent_away() {
        let guard = guard();
        let mut time = Instant::now();
        for round in 0..4 {
            let mut w = Fake::new(&[at(None, true)]);
            (w.ours, w.time) = (true, time);
            assert_eq!(hand_over(&mut w, &guard), End::Handed, "{round}");
            time = w.time;
        }
        let mut w = Fake::new(&[at(None, true)]);
        (w.ours, w.sent) = (true, Some(Place::Folder(DIR.into())));
        assert_eq!(hand_over(&mut w, &guard), End::Again);
        assert!(w.started.is_none() && !w.closed);
        // Another folder that comes in between goes over.
        let mut w = Fake::new(&[at(None, true)]);
        (w.ours, w.sent) = (true, Some(Place::Home));
        assert_eq!(hand_over(&mut w, &guard), End::Handed);
        // One that nobody can read is in sight after a second.
        let mut w = Fake::new(&[Look::Soon]);
        w.ours = true;
        let start = w.time;
        assert_eq!(hand_over(&mut w, &guard), End::Unreadable);
        assert!(w.time - start <= READ_OURS + Duration::from_millis(20));
    }
    /// A slow file manager that hands every folder back to Explorer gets it
    /// twice, and then Explorer keeps it.
    #[test]
    fn a_folder_that_keeps_coming_back_stays_with_explorer() {
        let (guard, start, place) = (guard(), Instant::now(), Place::Folder(DIR.into()));
        let at = |s| start + Duration::from_secs(s);
        assert!(guard.admits(&place, at(0)));
        assert!(guard.admits(&place, at(6)));
        for s in [12, 18, 24, 70, 100] {
            assert!(!guard.admits(&place, at(s)), "{s}");
        }
        assert!(guard.admits(&place, at(161)));
        // Coming back renews the time, so that it is never let through
        // while it keeps coming.
        for s in [164, 167, 170] {
            assert!(!guard.admits(&place, at(s)), "{s}");
        }
    }
    /// Two windows for one folder at the same moment: one goes over.
    #[test]
    fn two_windows_for_one_folder_do_not_both_pass() {
        let (guard, now) = (std::sync::Arc::new(guard()), Instant::now());
        let go = std::sync::Arc::new(std::sync::Barrier::new(8));
        let all: Vec<_> = (0..8)
            .map(|_| {
                let (guard, go) = (guard.clone(), go.clone());
                std::thread::spawn(move || {
                    go.wait();
                    guard.admits(&Place::Folder(DIR.into()), now)
                })
            })
            .collect();
        let passed = all.into_iter().map(|t| t.join().unwrap());
        assert_eq!(passed.filter(|&went| went).count(), 1);
    }
    #[test]
    fn the_guard_knows_a_folder_however_it_is_written() {
        let (guard, now) = (guard(), Instant::now());
        guard.remember_at(&Place::Folder(r"C:\Work\".into()), now);
        assert!(!guard.admits(&Place::Folder(r"c:\work".into()), now));
        assert!(guard.admits(&Place::Home, now));
        assert!(guard.admits(&Place::Folder(r"C:\Work\a".into()), now));
    }
    #[test]
    fn only_folders_on_disk_and_home_are_ordinary() {
        let (dir, zip) = (0x6000_0000, 0x6040_0000);
        let on = |p: &str| Some(Place::Folder(p.into()));
        assert_eq!(place(DIR, dir, Some(DIR)), on(DIR));
        assert_eq!(
            place(r"\\nas\films", dir, Some(r"\\nas\films")),
            on(r"\\nas\films")
        );
        for home in HOMES {
            assert_eq!(
                place(&home.to_lowercase(), 0x2000_0000, None),
                Some(Place::Home)
            );
        }
        let library = r"::{031E4825-7B94-4DC3-B131-E946B44C8DD5}\Documents.library-ms";
        for (name, attributes, path) in [
            (r"C:\Work\old.zip", zip, Some(r"C:\Work\old.zip")),
            (library, zip, Some(r"C:\Users\x\Documents.library-ms")),
            // Recycle Bin, Control Panel, Network, a phone and a search.
            (
                "::{645FF040-5081-101B-9F08-00AA002F954E}",
                0x2000_0000,
                None,
            ),
            (
                "::{26EE0668-A00A-44D7-9371-BEB064C98683}",
                0x2000_0000,
                None,
            ),
            (
                "::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}",
                0x2000_0000,
                None,
            ),
            (
                r"::{20D04FE0-3AEA-1069-A2D8-08002B30309D}\\\?\usb#vid",
                0x2000_0000,
                None,
            ),
            ("search-ms:displayname=plans", 0x2000_0000, None),
        ] {
            assert_eq!(place(name, attributes, path), None, "{name}");
        }
    }
    #[test]
    fn the_control_panel_is_told_from_folders() {
        for name in [
            "::{26EE0668-A00A-44D7-9371-BEB064C98683}",
            r"::{26ee0668-a00a-44d7-9371-beb064c98683}\3\::{7007acc7-3202-11d1-aad2-00805fc1270e}",
            r"::{26EE0668-A00A-44D7-9371-BEB064C98683}\0\::{025A5937-A6BE-4686-A844-36FE4BEC8B6D}",
            "::{21EC2020-3AEA-1069-A2DD-08002B30309D}",
        ] {
            assert!(settings(name), "{name}");
        }
        let folders = [r"C:\Control Panel", DIR, "search-ms:displayname=plans"];
        for name in HOMES.into_iter().chain(folders) {
            assert!(!settings(name), "{name}");
        }
    }
    const HERE: isize = 7;
    const ELSEWHERE: isize = 9;
    #[test]
    fn a_tab_the_user_makes_is_left_alone() {
        let ms = |t| Some(Duration::from_millis(t));
        let front = |lasted| Front {
            lasted,
            ..Default::default()
        };
        let rest = Hands {
            over: ELSEWHERE,
            idle: Duration::from_secs(9),
            ..Default::default()
        };
        // Sent by a program: the window was behind, or came forward for it.
        assert!(!rest.made_tab(HERE, front(None)));
        assert!(!rest.made_tab(HERE, front(ms(30))));
        let minimized = Front {
            minimized: true,
            ..front(ms(5000))
        };
        assert!(!rest.made_tab(HERE, minimized));
        // Made in the window someone is working in, also when Sable found it
        // in front at its start.
        assert!(rest.made_tab(HERE, front(ms(5000))));
        assert!(rest.made_tab(HERE, front(Some(Duration::MAX))));
        // "+" or a middle click in a window that was behind brings it to
        // the front as well. The click may be over when the tab is made.
        let click = Hands {
            button: true,
            over: HERE,
            ..rest
        };
        assert!(click.made_tab(HERE, front(ms(30))));
        let clicked = Front {
            clicked: true,
            ..front(ms(90))
        };
        assert!(rest.made_tab(HERE, clicked));
        // A click in another program is not one in this window.
        let other = Hands {
            over: ELSEWHERE,
            ..click
        };
        assert!(!other.made_tab(HERE, front(ms(30))));
        for key in [
            Hands { ctrl: true, ..rest },
            Hands {
                shift: true,
                ..rest
            },
        ] {
            assert!(key.made_tab(HERE, front(None)));
        }
    }
    #[test]
    fn a_window_the_user_makes_in_explorer_is_left_alone() {
        let now = Hands {
            over: ELSEWHERE,
            idle: Duration::from_millis(200),
            ..Default::default()
        };
        let (new, old) = (HERE, 8);
        // A tab dragged out lies under the pointer.
        let over = |over| Hands { over, ..now };
        assert!(over(new).made_window(new, Some(old)));
        // "Open in new window" was chosen in the old one, or Ctrl+N.
        assert!(over(old).made_window(new, Some(old)));
        assert!(Hands { ctrl: true, ..now }.made_window(new, Some(old)));
        // Clicked in another program, or in nothing at all lately.
        assert!(!over(new).made_window(new, None));
        assert!(!now.made_window(new, Some(old)));
        let idle = Hands {
            idle: Duration::from_secs(5),
            ..over(old)
        };
        assert!(!idle.made_window(new, Some(old)));
        // Shift keeps any folder with Explorer.
        assert!(Hands { shift: true, ..now }.made_window(new, None));
    }
    #[test]
    fn a_new_tab_at_home_is_the_users() {
        let mut w = Fake::new(&[home(true)]);
        (w.tab, w.in_sight) = (true, true);
        assert_eq!(run(&mut w), End::NotAFolder);
        assert_eq!(w.started, None);
    }
}
