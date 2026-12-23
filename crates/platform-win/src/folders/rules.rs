//! What becomes of a File Explorer window that has just been made, apart
//! from Windows, so every way it can go is tested without one.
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
    /// Something only Explorer has: Control Panel, a phone, a search.
    Other,
    At {
        place: Place,
        /// The first file or folder selected in it.
        chosen: Option<PathBuf>,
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
    path.filter(|p| folder && Path::new(p).is_absolute())
        .map(|p| Place::Folder(p.into()))
}

/// The places given to the file manager in the last few seconds. One that
/// comes back so soon was sent back by the file manager itself, or asked for
/// again by someone who wants Explorer.
pub struct Guard(Mutex<Vec<(Place, Instant)>>);
pub static GUARD: Guard = Guard(Mutex::new(Vec::new()));
const AGAIN: Duration = Duration::from_secs(4);
impl Guard {
    pub fn remember(&self, place: Place) {
        self.remember_at(place, Instant::now())
    }
    fn remember_at(&self, place: Place, now: Instant) {
        let mut all = self.0.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|(_, at)| now.duration_since(*at) < AGAIN);
        all.push((place, now))
    }
    fn holds(&self, place: &Place, now: Instant) -> bool {
        let same = |a: &Place| match (a, place) {
            (Place::Folder(a), Place::Folder(b)) => a
                .to_string_lossy()
                .trim_end_matches('\\')
                .eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches('\\')),
            (a, b) => a == b,
        };
        let all = self.0.lock().unwrap_or_else(|e| e.into_inner());
        all.iter()
            .any(|(p, at)| same(p) && now.duration_since(*at) < AGAIN)
    }
}

/// One Explorer window and the file manager, as the rules see them.
pub trait Desk {
    fn now(&self) -> Instant;
    /// Let a moment pass. False when the watch has ended or the window has
    /// been given back meanwhile.
    fn rest(&mut self) -> bool;
    fn look(&mut self) -> Look;
    fn start(&mut self, place: &Place, chosen: Option<&Path>) -> bool;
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
    NotClosed,
    Stopped,
}
/// How long each step may take. A window that is hidden is never kept so for
/// longer than these together.
const READ: Duration = Duration::from_millis(3000);
const CHOOSE: Duration = Duration::from_millis(1500);
const ARRIVE: Duration = Duration::from_millis(4000);
const LEAVE: Duration = Duration::from_millis(1500);
/// The longest a window can be on its way.
pub const LONGEST: Duration = Duration::from_millis(10500);

/// Give one Explorer window to the file manager. The window is closed only
/// once the file manager has shown its own.
pub fn hand_over(desk: &mut impl Desk, guard: &Guard) -> End {
    let from = desk.now();
    let (place, mut chosen, mut full) = loop {
        match desk.look() {
            Look::At {
                place,
                chosen,
                full,
            } => break (place, chosen, full),
            Look::Other => return End::NotAFolder,
            Look::Soon if desk.now() - from > READ => return End::Unreadable,
            Look::Soon => {}
        }
        if !desk.rest() {
            return End::Stopped;
        }
    };
    if guard.holds(&place, desk.now()) {
        return End::Again;
    }
    // Explorer selects a file only after its list has loaded.
    let from = desk.now();
    while place != Place::Home && chosen.is_none() && !full && desk.now() - from < CHOOSE {
        if !desk.rest() {
            return End::Stopped;
        }
        match desk.look() {
            Look::At {
                place: now,
                chosen: file,
                full: done,
            } if now == place => (chosen, full) = (file, done),
            // It went somewhere else while it was read.
            Look::At { .. } | Look::Other => return End::Unreadable,
            Look::Soon => {}
        }
    }
    guard.remember_at(place.clone(), desk.now());
    if !desk.start(&place, chosen.as_deref()) {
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

/// Whether a tab that appeared in an open Explorer window was sent there by
/// another program. A tab made while its window has been in front for a
/// while was made by the person using that window.
pub fn sent(front_for: Option<Duration>) -> bool {
    front_for.is_none_or(|t| t < Duration::from_millis(400))
}

#[cfg(test)]
mod tests {
    use super::*;
    const DIR: &str = r"C:\Work\Plans";
    fn at(chosen: Option<&str>, full: bool) -> Look {
        Look::At {
            place: Place::Folder(DIR.into()),
            chosen: chosen.map(PathBuf::from),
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
        started: Option<(Place, Option<PathBuf>)>,
        waited: usize,
        closed: bool,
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
            self.stop_at.is_none_or(|at| self.step < at)
        }
        fn look(&mut self) -> Look {
            self.looks[self.step.min(self.looks.len() - 1)].clone()
        }
        fn start(&mut self, place: &Place, chosen: Option<&Path>) -> bool {
            self.started = Some((place.clone(), chosen.map(Path::to_path_buf)));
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
    fn a_folder_goes_over_once_its_list_is_full() {
        let mut w = Fake::new(&[Look::Soon, at(None, false), at(None, false), at(None, true)]);
        assert_eq!(run(&mut w), End::Handed);
        assert_eq!(w.started, Some((Place::Folder(DIR.into()), None)));
        assert!(w.closed);
    }
    #[test]
    fn a_selection_that_comes_late_goes_with_it() {
        let file = r"C:\Work\Plans\one.txt";
        let mut looks = vec![at(None, false); 40];
        looks.push(at(Some(file), false));
        let mut w = Fake::new(&looks);
        assert_eq!(run(&mut w), End::Handed);
        assert_eq!(w.started.unwrap().1, Some(file.into()));
        // A list that never ends is not waited for without limit.
        let mut w = Fake::new(&[at(None, false)]);
        let start = w.time;
        assert_eq!(run(&mut w), End::Handed);
        assert_eq!(w.started.unwrap().1, None);
        assert!(w.time - start < CHOOSE + Duration::from_millis(100));
    }
    #[test]
    fn home_waits_for_no_selection() {
        let mut w = Fake::new(&[Look::At {
            place: Place::Home,
            chosen: None,
            full: false,
        }]);
        assert_eq!(run(&mut w), End::Handed);
        assert_eq!(w.started, Some((Place::Home, None)));
        assert!(w.step < 5);
    }
    /// Each way it can fail leaves the window open, and in good time.
    #[test]
    fn the_window_stays_when_anything_goes_wrong() {
        type Change = fn(&mut Fake);
        let cases: [(End, &[Look], Change); 7] = [
            (End::NotAFolder, &[Look::Soon, Look::Other], |_| {}),
            (End::Unreadable, &[Look::Soon], |_| {}),
            (End::Unreadable, &[at(None, false), Look::Other], |_| {}),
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
        assert!(READ + CHOOSE + ARRIVE + LEAVE < LONGEST);
    }
    #[test]
    fn a_folder_that_comes_straight_back_stays_with_explorer() {
        let guard = guard();
        let mut first = Fake::new(&[at(None, true)]);
        assert_eq!(hand_over(&mut first, &guard), End::Handed);
        let mut second = Fake::new(&[at(None, true)]);
        second.time = first.time + Duration::from_secs(1);
        assert_eq!(hand_over(&mut second, &guard), End::Again);
        assert_eq!(second.started, None);
        // Another folder is not held back, nor is this one some time later.
        let mut other = Fake::new(&[Look::At {
            place: Place::Folder(r"C:\Work".into()),
            chosen: None,
            full: true,
        }]);
        other.time = second.time;
        assert_eq!(hand_over(&mut other, &guard), End::Handed);
        let mut later = Fake::new(&[at(None, true)]);
        later.time = first.time + AGAIN;
        assert_eq!(hand_over(&mut later, &guard), End::Handed);
    }
    #[test]
    fn the_guard_knows_a_folder_however_it_is_written() {
        let (guard, now) = (guard(), Instant::now());
        guard.remember_at(Place::Folder(r"C:\Work\".into()), now);
        assert!(guard.holds(&Place::Folder(r"c:\work".into()), now));
        assert!(!guard.holds(&Place::Home, now));
        assert!(!guard.holds(&Place::Folder(r"C:\Work\a".into()), now));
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
    fn a_tab_opened_by_hand_is_told_from_one_sent_by_a_program() {
        assert!(sent(None));
        assert!(sent(Some(Duration::from_millis(30))));
        assert!(!sent(Some(Duration::from_secs(5))));
    }
}
