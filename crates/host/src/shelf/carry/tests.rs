//! Files on the Shelf and away from it again, on files in a room of the test.
//! Nothing is dragged with a pointer and nobody's clipboard is touched: what a
//! test does in place of a drag is a closure of its own.
use super::*;
use crate::files::jobs::{room::Room, Answer, Ask, Jobs, State as Goes};
use std::{cell::RefCell, ffi::OsString, os::windows::ffi::OsStringExt, time::Instant};

type Hand = Box<dyn FnMut(&[Carried], Wants) -> Outcome>;
thread_local! {
    static HAND: RefCell<Option<Hand>> = const { RefCell::new(None) };
}
/// Where the files are let go in place of a drag. Without a hand it is given
/// up.
pub(in crate::shelf) fn let_go(files: &[Carried], wants: Wants) -> Outcome {
    HAND.with_borrow_mut(|hand| match hand {
        Some(hand) => hand(files, wants),
        None => Outcome::Cancelled,
    })
}
fn hand(does: impl FnMut(&[Carried], Wants) -> Outcome + 'static) {
    HAND.set(Some(Box::new(does)))
}
/// What went along with the last drag.
type Went = std::rc::Rc<RefCell<Vec<(Vec<PathBuf>, Wants)>>>;

struct Com;
impl Drop for Com {
    fn drop(&mut self) {
        HAND.set(None);
        unsafe { CoUninitialize() }
    }
}
/// A shell that uses Files, with a Shelf in this room.
struct Stage {
    app: App,
    room: Arc<Room>,
    /// What the Notch has said, one after another.
    heard: Vec<String>,
    _com: Com,
}
impl Stage {
    fn new(what: &str) -> Self {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() }
        let _com = Com;
        let mut app = App::new(false).unwrap();
        app.handover.pretends = true;
        app.island_state(State::Rest);
        app.screens[app.notch_at].notch_surface_mut().shown = true;
        let room = Room::new(what);
        let mut stage = Self {
            app,
            room,
            heard: vec![],
            _com,
        };
        stage.reopen();
        stage
    }
    /// As after a new start of the shell.
    fn reopen(&mut self) {
        self.app.bar.shelf.handed.clear();
        let store = Store::open(&self.room.at("shelf"), storage::save).unwrap();
        self.app.bar.shelf.store = Some(store);
        self.app.shelf_changed()
    }
    fn files(&self, names: &[&str]) -> Vec<PathBuf> {
        let file = |name: &&str| self.room.file(&format!("a/{name}"), name);
        names.iter().map(file).collect()
    }
    fn drop(&mut self, files: Vec<PathBuf>) {
        self.app.shelf_drop(self.app.notch_at, files);
        self.rests()
    }
    /// Files that were cut elsewhere are pasted on the Shelf.
    fn paste(&mut self, files: Vec<PathBuf>, cut: bool) {
        let _ = self.app.bar.shelf.tx.send(Ready::Pasted(files, cut));
        self.tick();
        self.rests()
    }
    fn tick(&mut self) {
        self.app.side_notch.away = false;
        self.app.shelf_tick(now()).unwrap();
        self.app.deed_tick(now());
        let says = self.app.deed_steps().words();
        if !says.is_empty() && self.heard.last() != Some(&says) {
            self.heard.push(says)
        }
    }
    fn until(&mut self, what: &str, is: impl Fn(&Self) -> bool) {
        // A hundred thousand files take half of this on a PC with much to do.
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            self.tick();
            if is(self) {
                return;
            }
            let (items, heard) = (self.items(), &self.heard);
            assert!(Instant::now() < end, "{what}: {items:?}, {heard:?}");
            std::thread::sleep(Duration::from_millis(5))
        }
    }
    /// This is said, and it is all that was said until now.
    fn hears(&mut self, says: &str) {
        self.until("a word", |s| !s.heard.is_empty());
        assert_eq!(self.heard, [says])
    }
    /// No worker is left, and what they said is taken up.
    fn rests(&mut self) {
        let own = |s: &Self| Arc::strong_count(&s.app.bar.shelf.working);
        self.until("rest", |s| own(s) == 1);
        self.tick()
    }
    /// What the Shelf shows: the names, the word beside each, and whether it
    /// is a pile.
    fn items(&self) -> Vec<(String, &'static str, bool)> {
        let items = self.app.bar.shelf.items().into_iter();
        items.map(|i| (i.title, i.tag, i.pile)).collect()
    }
    /// The files behind the first thing on the Shelf.
    fn first(&self) -> Vec<PathBuf> {
        let shelf = &self.app.bar.shelf;
        let a = shelf.store.as_ref().unwrap().rows().next().unwrap();
        shelf.files_of(a).unwrap()
    }
    /// Drag the first thing out. It is moved into `to`, or copied, as it
    /// wants, and the drag says that `outcome` came of it.
    fn drag(&mut self, to: &str, outcome: Outcome) -> Vec<(Vec<PathBuf>, Wants)> {
        let (went, to) = (Went::default(), self.room.folder(to));
        let has = went.clone();
        hand(move |files, wants| {
            let names = files.iter().map(|f| f.0.clone()).collect();
            has.borrow_mut().push((names, wants));
            for (file, folder) in files.iter().filter(|_| outcome != Outcome::Cancelled) {
                assert_eq!(*folder, file.is_dir());
                let to = to.join(file.file_name().unwrap());
                match outcome {
                    Outcome::Copied => std::fs::copy(file, to).map(|_| ()),
                    _ => std::fs::rename(file, to),
                }
                .unwrap()
            }
            outcome
        });
        self.app.drag_out(self.app.notch_at, 0).unwrap();
        went.take()
    }
    fn menu(&mut self, action: Action) {
        let shelf = &self.app.bar.shelf;
        let id = shelf.store.as_ref().unwrap().rows().next().unwrap().id;
        self.app.shelf_action(id, action).unwrap()
    }
    fn end(mut self) {
        self.rests();
        let Self {
            app, room, _com, ..
        } = self;
        drop(app);
        room.end()
    }
}
fn pile(title: &str, tag: &'static str) -> (String, &'static str, bool) {
    (title.into(), tag, true)
}
fn alone(title: &str, tag: &'static str) -> (String, &'static str, bool) {
    (title.into(), tag, false)
}

/// Files that are dropped together are one thing on the Shelf, once, and are
/// still that after a new start. One by itself is what it always was.
#[test]
fn files_go_on_the_shelf_as_one() {
    let mut s = Stage::new("one");
    let mut files = s.files(&["a.txt", "b.txt"]);
    files.push(s.room.folder("a/folder"));
    // A name that is no text comes back unit for unit.
    let odd = OsString::from_wide(&[0x61, 0xd800, 0x62]);
    let odd = s.room.at("a").join(odd);
    std::fs::write(&odd, "odd").unwrap();
    files.insert(0, odd);
    s.drop(files.clone());
    assert_eq!(s.items(), [pile("4 items", "File")]);
    s.drop(files.clone());
    s.drop(vec![files[1].clone()]);
    s.drop(vec![files[1].clone()]);
    let both = [alone("a.txt", "File"), pile("4 items", "File")];
    assert_eq!(s.items(), both);
    assert!(files.iter().all(|f| f.exists()));
    s.reopen();
    assert_eq!(s.items(), both);
    s.menu(Action::Delete);
    assert_eq!(s.first(), files);
    // What it stands for has a name that is text.
    let shelf = &s.app.bar.shelf;
    let a = shelf.store.as_ref().unwrap().rows().next().unwrap();
    assert_eq!(a.file.as_ref(), Some(&files[1]));
    s.menu(Action::Delete);
    assert_eq!(s.items(), []);
    assert!(files.iter().all(|f| f.exists()));
    let kept: Vec<_> = s.room.names("shelf");
    assert_eq!(kept, ["index.jsonl"]);
    s.end()
}
/// Whoever does not use Files has every file by itself, and nothing else.
#[test]
fn others_have_each_by_itself() {
    let mut s = Stage::new("others");
    s.app.handover.pretends = false;
    let mut files = s.files(&["a.txt", "b.txt"]);
    files.push(PathBuf::from(r"\\server\share\c.txt"));
    s.drop(files);
    assert_eq!(s.items(), [alone("b.txt", "File"), alone("a.txt", "File")]);
    assert!(!s.app.may_paste());
    let went = s.drag("b", Outcome::Copied);
    assert_eq!(went, [(vec![s.room.at("a/b.txt")], Wants::Copy)]);
    assert!(s.app.bar.shelf.handed.is_empty());
    assert!(s.heard.is_empty());
    s.end()
}
/// They stay where they are until they are dropped, and then go together. The
/// Shelf has them no longer.
#[test]
fn they_go_together() {
    let mut s = Stage::new("together");
    let files = s.files(&["a.txt", "b.txt", "c.txt"]);
    s.drop(files.clone());
    assert_eq!(s.room.names("a"), ["a.txt", "b.txt", "c.txt"]);
    // It is given up once, which changes nothing.
    let went = s.drag("b", Outcome::Cancelled);
    assert_eq!(went, [(files.clone(), Wants::Usual)]);
    s.rests();
    assert_eq!(s.items(), [pile("3 items", "File")]);
    let went = s.drag("b", Outcome::Moved);
    assert_eq!(went, [(files, Wants::Usual)]);
    s.rests();
    assert_eq!(s.items(), []);
    assert_eq!(s.room.names("b"), ["a.txt", "b.txt", "c.txt"]);
    assert!(s.heard.is_empty());
    s.end()
}
/// One that is gone by then is said by name. The others go without it, and it
/// is on the Shelf no longer.
#[test]
fn one_that_is_gone_is_said_by_name() {
    let mut s = Stage::new("gone");
    let files = s.files(&["a.txt", "b.txt", "c.txt"]);
    s.drop(files.clone());
    std::fs::remove_file(&files[1]).unwrap();
    // Nothing is said where nothing is dropped.
    s.drag("b", Outcome::Cancelled);
    s.rests();
    assert!(s.heard.is_empty());
    assert_eq!(s.items(), [pile("3 items", "File")]);
    let went = s.drag("b", Outcome::Copied);
    let rest = vec![files[0].clone(), files[2].clone()];
    assert_eq!(went, [(rest.clone(), Wants::Usual)]);
    s.hears("“b.txt” is no longer where it was. The other 2 went through");
    s.rests();
    assert_eq!(s.items(), [pile("2 items", "File")]);
    assert_eq!(s.first(), rest);
    s.end()
}
/// With all of them gone there is nothing to drag. They are named, and stay
/// until somebody takes them off.
#[test]
fn all_of_them_are_gone() {
    let mut s = Stage::new("none");
    let files = s.files(&["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"]);
    s.drop(files.clone());
    files.iter().for_each(|f| std::fs::remove_file(f).unwrap());
    assert_eq!(s.drag("b", Outcome::Moved), []);
    s.hears("5 items are no longer where they were. “a.txt”, “b.txt”, “c.txt” and 2 more");
    assert_eq!(s.items(), [pile("5 items", "File")]);
    // The list itself can be gone as well.
    let shelf = &s.app.bar.shelf;
    let store = shelf.store.as_ref().unwrap();
    let id = store.rows().next().unwrap().id;
    let list = store.root().join(id.to_string()).join(CARRIED);
    std::fs::remove_file(list).unwrap();
    assert_eq!(s.drag("b", Outcome::Moved), []);
    s.menu(Action::Delete);
    assert_eq!(s.items(), []);
    s.end()
}
/// Files that were cut are to be moved. Whoever takes them says nothing and
/// moves them a while later, and one of them not at all.
#[test]
fn cut_files_leave_a_while_later() {
    let mut s = Stage::new("cut");
    let files = s.files(&["a.txt", "b.txt", "c.txt"]);
    s.paste(files.clone(), true);
    assert_eq!(s.items(), [pile("3 items", "Cut")]);
    assert_eq!(
        s.drag("b", Outcome::Cancelled).pop().unwrap().1,
        Wants::Move
    );
    let (from, to) = (files.clone(), s.room.at("b"));
    let slow = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        for file in &from[..2] {
            std::fs::rename(file, to.join(file.file_name().unwrap())).unwrap()
        }
    });
    s.until("two have left", |s| s.items() == [alone("c.txt", "Cut")]);
    slow.join().unwrap();
    // The last leaves long after that. It is seen when a job is over or the
    // Shelf is looked at.
    std::fs::rename(&files[2], s.room.at("b/c.txt")).unwrap();
    s.app.look_again();
    s.until("the last has left", |s| s.items().is_empty());
    assert!(s.heard.is_empty());
    // One by itself that was cut is not lost among those that were not.
    let one = s.files(&["d.txt"]);
    s.paste(one.clone(), true);
    s.paste(one, false);
    assert_eq!(s.items(), [alone("d.txt", "File"), alone("d.txt", "Cut")]);
    s.end()
}
/// The way without a pointer: its menu puts all of them on the clipboard, as
/// they came, and shows where they lie.
#[test]
fn a_menu_takes_all_of_them() {
    let mut s = Stage::new("menu");
    let files = s.files(&["a.txt", "b.txt"]);
    s.paste(files.clone(), false);
    s.menu(Action::CopyItem);
    assert_eq!(s.app.bar.shelf.copied, Some(Copied::Files(files.clone())));
    assert!(s.app.bar.shelf.handed.is_empty());
    s.menu(Action::Delete);
    s.paste(files.clone(), true);
    for action in [Action::Primary, Action::Location] {
        s.menu(action);
        assert_eq!(s.app.handover.asked[1].pop(), Some(files[0].clone()))
    }
    s.menu(Action::CopyItem);
    assert_eq!(s.app.bar.shelf.copied, Some(Copied::Cut(files.clone())));
    // Somebody pastes them.
    files.iter().for_each(|f| std::fs::remove_file(f).unwrap());
    s.app.look_again();
    s.until("they have left", |s| s.items().is_empty());
    let rows = |many, cut| {
        let rows = menu::carried_items(many, cut);
        rows.iter().map(|r| r.action).collect::<Vec<_>>()
    };
    use Action::*;
    assert_eq!(rows(true, true), [Location, CopyItem, Delete]);
    assert_eq!(rows(false, true), [Primary, CopyItem, Location, Delete]);
    assert_eq!(menu::carried_items(true, true)[1].label(), "Cut");
    s.end()
}
/// What the Shelf may not point at is named, and the rest goes on it. No drive
/// is asked for that.
#[test]
fn what_it_does_not_take_is_named() {
    let mut s = Stage::new("refused");
    let mut files = s.files(&["a.txt", "b.txt"]);
    let taken = files.clone();
    files.insert(1, r"\\no-such-server\share\c.txt".into());
    s.drop(files);
    assert_eq!(s.items(), [pile("2 items", "File")]);
    assert_eq!(s.first(), taken);
    s.hears("“c.txt” can’t go on the Shelf");
    // Nor does it take such a path from a list that somebody has changed.
    let shelf = &s.app.bar.shelf;
    let store = shelf.store.as_ref().unwrap();
    let id = store.rows().next().unwrap().id;
    let list = store.root().join(id.to_string()).join(CARRIED);
    let odd = [r"\\no-such-server\share\c.txt".into(), taken[0].clone()];
    std::fs::write(list, exchange::list_of(&odd)).unwrap();
    assert_eq!(s.first(), taken[..1]);
    s.end()
}
/// The files of a drive that is not there are not gone: they may come back.
#[test]
fn a_drive_that_is_away_comes_back() {
    let mut s = Stage::new("away");
    let there = unsafe { windows::Win32::Storage::FileSystem::GetLogicalDrives() };
    let free = (b'E'..=b'Z').find(|l| there & (1 << (l - b'A')) == 0);
    let Some(free) = free else { return };
    let mut files = s.files(&["a.txt"]);
    files.push(format!(r"{}:\b.txt", free as char).into());
    assert_eq!(stands(&files[1]), Stands::Away);
    s.drop(files.clone());
    let went = s.drag("b", Outcome::Copied);
    assert_eq!(went, [(files[..1].to_vec(), Wants::Usual)]);
    s.hears("“b.txt” is no longer where it was. The other one went through");
    s.rests();
    assert_eq!(s.first(), files);
    s.end()
}
/// The real worker moves them, and asks about one. That stays where it is, and
/// on the Shelf.
#[test]
fn a_job_moves_them() {
    let mut s = Stage::new("job");
    let files = s.files(&["a.txt", "b.txt", "c.txt"]);
    s.room.file("b/b.txt", "another");
    s.drop(files.clone());
    let jobs = Jobs::new(&s.room.home(), s.room.start(), || {});
    let jobs = std::rc::Rc::new(RefCell::new(jobs));
    let number = std::rc::Rc::new(RefCell::new(0));
    let (has, is, to) = (jobs.clone(), number.clone(), s.room.at("b"));
    hand(move |files, _| {
        let files = files.iter().map(|f| f.0.clone()).collect();
        *is.borrow_mut() = has.borrow_mut().ask(Ask::Move(files, to.clone()));
        // The window that takes them does the moving itself.
        Outcome::Cancelled
    });
    s.app.drag_out(s.app.notch_at, 0).unwrap();
    let number = *number.borrow();
    let goes = |is: fn(&Goes) -> bool| {
        let jobs = jobs.clone();
        move |_: &Stage| {
            let mut jobs = jobs.borrow_mut();
            jobs.take_up(now());
            jobs.board.job(number).is_some_and(|j| is(&j.state))
        }
    };
    s.until("a question", goes(|g| matches!(g, Goes::Asks(_))));
    // The question stands there for longer than anybody looks by themselves.
    s.rests();
    let id = {
        let jobs = jobs.borrow();
        jobs.board.job(number).unwrap().questions()[0].id
    };
    jobs.borrow_mut().answer(number, vec![(id, Answer::Skip)]);
    s.until("the end", goes(|g| matches!(g, Goes::Over(_))));
    s.app.look_again();
    s.until("one is left", |s| s.items() == [alone("b.txt", "File")]);
    assert_eq!(s.room.names("a"), ["b.txt"]);
    assert_eq!(s.room.read("b/b.txt"), "another");
    HAND.set(None);
    drop(jobs);
    s.end()
}
/// A hundred thousand files are one thing on the Shelf as well, and a drag
/// does not wait until each was looked at.
#[test]
fn a_hundred_thousand() {
    let mut s = Stage::new("many");
    let folder = s.room.folder("a");
    let files: Vec<_> = (0..100_000)
        .map(|n| folder.join(format!("a file with a longer name {n}.txt")))
        .collect();
    let start = Instant::now();
    s.app.shelf_drop(s.app.notch_at, files.clone());
    let dropped = start.elapsed();
    s.rests();
    assert_eq!(s.items(), [pile("100,000 items", "File")]);
    let went = Went::default();
    let has = went.clone();
    let start = Instant::now();
    hand(move |files, wants| {
        let names = files.iter().map(|f| f.0.clone()).collect();
        has.borrow_mut().push((names, wants));
        Outcome::Failed
    });
    s.app.drag_out(s.app.notch_at, 0).unwrap();
    let dragged = start.elapsed();
    println!("dropped in {dropped:?}, dragged after {dragged:?}");
    // All were looked at in time and none is there, or they go as they are.
    let went = went.take();
    assert!(went.is_empty() || went[0].0.len() == files.len());
    assert!(dropped < Duration::from_millis(500), "{dropped:?}");
    assert!(dragged < Duration::from_millis(1500), "{dragged:?}");
    s.end()
}
