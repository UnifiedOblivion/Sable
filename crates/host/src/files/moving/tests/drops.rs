//! What another program drags over a window of ours and lets go there. That
//! program is a process of its own, and waits for the answers.
use super::{
    apart::{apart, drags::Shown, Other},
    drag::{point, At, CTRL_KEY, LEFT, RIGHT},
    *,
};
use platform_win::exchange::{COPY, MOVE, NONE};
use std::sync::atomic::AtomicUsize;
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_DOWN, VK_ESCAPE, VK_RETURN};

/// The hand of another program.
pub struct Hand {
    pub other: Other,
    _shown: Shown,
}
impl Hand {
    /// `what` is as in [`apart::drags::run`], after the first word.
    pub fn new(what: &str, files: &[PathBuf]) -> Self {
        let target = |m: &mut Manager| m.windows[0].door.as_ref().unwrap().target.clone();
        let _shown = Shown::new(&manager(target).unwrap());
        let mut other = Other::new(&format!("drags {what}"), files);
        other.tell(&std::process::id().to_string());
        Self { other, _shown }
    }
    fn tell(&mut self, what: &str, at: At, keys: u32) {
        let at = manager(|m| point(m, 0, at)).unwrap();
        self.other.tell(&format!("{what} {} {} {keys}", at.x, at.y))
    }
    /// Over the window with it. What a drop would do there.
    pub fn over(&mut self, at: At, keys: u32) -> u32 {
        self.tell("over", at, keys);
        self.other.answers("over ").parse().unwrap()
    }
    /// It is let go there, and nobody waits for what comes of that.
    pub fn drops(&mut self, at: At) {
        self.tell("drop", at, 0)
    }
    /// What the program was told in the end.
    pub fn done(&self) -> u32 {
        self.other.answers("drop ").parse().unwrap()
    }
}
/// Try this again and again until it has worked, also while a drop has the
/// thread.
pub fn soon(work: impl FnMut() -> bool + 'static) {
    type Work = Box<dyn FnMut() -> bool>;
    thread_local!(static WORK: RefCell<Option<Work>> = const { RefCell::new(None) });
    unsafe extern "system" fn rings(_: HWND, _: u32, clock: usize, _: u32) {
        let Some(mut work) = WORK.take() else {
            return;
        };
        if work() {
            unsafe {
                let _ = KillTimer(None, clock);
            }
        } else {
            WORK.replace(Some(work));
        }
    }
    assert!(WORK.replace(Some(Box::new(work))).is_none());
    unsafe { SetTimer(None, 0, 20, Some(rings)) };
}
fn press(vk: VIRTUAL_KEY) {
    manager(|m| m.menu_event(frame::Event::Key(vk, false)));
}
pub fn comes(is: impl FnMut(&mut Manager) -> bool) {
    let there = until(12_000, is);
    assert!(there, "{}", manager(how_it_is).unwrap())
}
/// A room with files of another program, and a window on the folder beside.
pub fn begin(what: &str, names: &[&str]) -> (Arc<Room>, Vec<PathBuf>, HWND) {
    let room = Room::new(what);
    room.file("here/x.txt", "x");
    let file = |n: &&str| room.file(&format!("mail/{n}"), n);
    let files = names.iter().map(file).collect();
    let hwnd = open_in(&room, "here");
    (room, files, hwnd)
}
pub fn end(room: &Room) {
    leave();
    room.end()
}

/// Many programs write a file for the drag alone and remove it with the
/// answer. Few files are held until they are copied, and the program goes on
/// without hearing that they were. With more of them it is told only then.
#[test]
fn a_program_that_removes_its_files_at_once_takes_none_away() {
    apart(|| {
        for names in [&["a.txt", "b.txt"][..], &["a", "b", "c", "d", "e"]] {
            let (room, files, _) = begin("once", names);
            room.rules.slow.store(300, SeqCst);
            let mut hand = Hand::new("copies once", &files);
            assert_eq!(hand.over(At::Row("x.txt"), LEFT), COPY);
            hand.drops(At::Blank);
            assert_eq!(hand.other.answers("Performed DropEffect"), "0");
            let removed = hand.other.answers("removed");
            // Two are held, and copied after the answer.
            let all = names.len() > 2;
            assert_eq!(hand.done(), if all { COPY } else { NONE });
            assert_eq!(removed, all.to_string());
            comes(|m| no_jobs(m) && chosen(m) == names);
            for name in names {
                assert_eq!(room.read(&format!("here/{name}")), *name)
            }
            end(&room)
        }
    })
}

/// We move them ourselves, and the program hears that nothing is left to do.
#[test]
fn what_is_moved_here_was_moved_before_the_program_hears_of_it() {
    apart(|| {
        let (room, files, _) = begin("moved", &["a.txt", "b.txt"]);
        let mut hand = Hand::new("", &files);
        assert_eq!(hand.over(At::Blank, LEFT), MOVE);
        assert_eq!(hand.over(At::Blank, LEFT | CTRL_KEY), COPY);
        assert_eq!(hand.over(At::Blank, LEFT), MOVE);
        hand.other.tell("leave");
        hand.other.answers("leave");
        assert!(!manager(|m| m.windows[0].files.is_dragged_over()).unwrap());
        hand.over(At::Blank, LEFT);
        hand.drops(At::Blank);
        assert_eq!(hand.other.answers("Performed DropEffect"), "0");
        assert_eq!(hand.done(), NONE);
        assert_eq!(room.names("here"), ["a.txt", "b.txt", "x.txt"]);
        assert!(room.names("mail").is_empty());
        comes(|m| chosen(m) == ["a.txt", "b.txt"]);
        // It lies here now, so to let it go here once more does nothing.
        let mut hand = Hand::new("", &[room.at("here/a.txt")]);
        hand.over(At::Blank, LEFT);
        hand.drops(At::Blank);
        assert_eq!(hand.done(), NONE);
        assert!(manager(no_jobs).unwrap() && room.at("here/a.txt").exists());
        end(&room)
    })
}

/// A program that knows how is told at once that it can go on, and once more
/// when its files are read. It hears of a failure too.
#[test]
fn a_program_that_can_wait_is_told_when_its_files_were_read() {
    apart(|| {
        let (room, files, _) = begin("later", &["a.txt", "b.txt"]);
        room.rules.slow.store(500, SeqCst);
        let mut hand = Hand::new("copies later", &files);
        hand.over(At::Blank, LEFT);
        hand.drops(At::Blank);
        assert_eq!(hand.done(), COPY);
        assert!(!room.at("here/b.txt").exists(), "it had not to wait");
        assert_eq!(hand.other.answers("read"), "true 1");
        assert!(room.at("here/b.txt").exists());
        comes(|m| no_jobs(m) && chosen(m).len() == 2);
        // The next is called off.
        room.rules.slow.store(5000, SeqCst);
        let third = room.file("mail/c.txt", "c");
        let mut hand = Hand::new("copies later", &[third]);
        hand.over(At::Blank, LEFT);
        hand.drops(At::Blank);
        assert_eq!(hand.done(), COPY);
        comes(says("Cancel"));
        press_named("Cancel");
        assert_eq!(hand.other.answers("read"), "false 0");
        assert!(room.at("mail/c.txt").exists());
        end(&room)
    })
}

/// Files that are not written yet are here, whole, before the program hears
/// anything. They keep the mark of the internet.
#[test]
fn promised_files_are_whole_before_the_answer() {
    apart(|| {
        let (room, _, _) = begin("promised", &[]);
        let all = ["letter.eml>words".into(), "Trip/>".into()];
        let more = r"Trip\sea.txt>waves".into();
        let all = [&all[..], &[more]].concat();
        let mut hand = Hand::new("copies promises", &all);
        assert_eq!(hand.over(At::Blank, LEFT), COPY);
        hand.drops(At::Blank);
        assert_eq!(hand.done(), COPY);
        comes(|m| no_jobs(m) && chosen(m) == ["Trip", "letter.eml"]);
        assert_eq!(room.read("here/Trip/sea.txt"), "waves");
        assert!(room.read("here/letter.eml:Zone.Identifier").contains("3"));
        // A browser that goes on meanwhile.
        let mut hand = Hand::new("copies promises later", &["page.htm>all of it".into()]);
        hand.over(At::Blank, LEFT);
        hand.drops(At::Blank);
        assert_eq!(hand.other.answers("read"), "true 1");
        assert_eq!(hand.done(), COPY);
        comes(|m| no_jobs(m) && chosen(m) == ["page.htm"]);
        // One that stops in the middle: nothing comes of it, and nobody is
        // told that something did.
        let mut hand = Hand::new("copies promises", &["half.txt>only the first…".into()]);
        hand.over(At::Blank, LEFT);
        hand.drops(At::Blank);
        assert_eq!(hand.done(), NONE);
        comes(says("Close"));
        let line = manager(line_of).unwrap().unwrap();
        assert!(line.contains("stopped partway through"), "{line}");
        assert!(!room.at("here/half.txt").exists());
        end(&room)
    })
}

/// All of them are here already when somebody presses Cancel, and nobody has
/// looked at them yet. They are thrown away, so the program must not hear that
/// they were copied: not as its answer, and not later either.
#[test]
fn cancel_counts_also_where_promised_files_come_in_the_same_turn() {
    apart(|| {
        for later in [false, true] {
            let (room, ..) = begin("sameturn", &[]);
            let what = match later {
                true => "copies promises slow later",
                false => "copies promises slow",
            };
            let mut hand = Hand::new(what, &["page.htm>all of it".into()]);
            hand.over(At::Blank, LEFT);
            soon(|| {
                let can = manager(says("Cancel")) == Some(true);
                if can {
                    std::thread::sleep(super::apart::drags::UNPACKS + Duration::from_secs(1));
                    press_named("Cancel")
                }
                can
            });
            hand.drops(At::Blank);
            let told = match later {
                true => hand.other.answers("read"),
                false => hand.done().to_string(),
            };
            settle(300);
            comes(no_jobs);
            let here = room.names("here");
            drop(hand);
            end(&room);
            assert_eq!(here, ["x.txt"]);
            assert_eq!(told, if later { "false 0" } else { "0" });
        }
    })
}

#[test]
fn words_that_are_let_go_become_a_file() {
    apart(|| {
        let (room, _, _) = begin("words", &[]);
        let mut hand = Hand::new("words", &["Some words".into()]);
        assert_eq!(hand.over(At::Blank, LEFT), COPY);
        hand.drops(At::Blank);
        assert_eq!(hand.done(), COPY);
        comes(|m| m.windows[0].files.is_naming());
        assert!(room.read("here/Text.txt").ends_with("Some words"));
        end(&room)
    })
}

/// The program waits while the menu is open, and a second one gets no answer
/// before that.
#[test]
fn the_right_button_asks_while_the_program_waits() {
    apart(|| {
        let (room, files, _) = begin("asked", &["a.txt"]);
        let mut hand = Hand::new("", &files);
        hand.over(At::Blank, RIGHT);
        soon(|| {
            let open = manager(|m| m.menus.is_open()) == Some(true);
            if open {
                press(VK_ESCAPE)
            }
            open
        });
        hand.drops(At::Blank);
        assert_eq!(hand.done(), NONE);
        assert_eq!(room.names("here"), ["x.txt"]);
        let mut second = Hand::new("", &files);
        hand.over(At::Blank, RIGHT);
        let at = manager(|m| point(m, 0, At::Blank)).unwrap();
        let (mut told, mut looks) = (false, 0);
        // Its answers are heard here, where no window is waited for.
        soon(move || {
            if manager(|m| m.menus.is_open()) != Some(true) {
                return false;
            }
            if !told {
                told = true;
                let line = format!("over {} {} {LEFT}", at.x, at.y);
                second.other.tell(&line)
            }
            match second.other.heard("over ") {
                Some(effect) => assert_eq!(effect, "0"),
                None => {
                    looks += 1;
                    assert!(looks < 500);
                    return false;
                }
            }
            press(VK_DOWN);
            press(VK_DOWN);
            press(VK_RETURN);
            true
        });
        // So that the file is only held when the program hears of it.
        room.rules.slow.store(300, SeqCst);
        hand.drops(At::Blank);
        assert_eq!(hand.done(), NONE);
        comes(|m| no_jobs(m) && chosen(m) == ["a.txt"]);
        assert!(room.at("mail/a.txt").exists());
        end(&room)
    })
}

/// The law of the processes holds for all that is done here: files that are
/// copied, dragged out, dropped, promised, made shortcuts of and undone.
#[test]
fn no_code_of_others_comes_with_what_is_moved() {
    apart(|| {
        let (room, files, _) = begin("law", &["a.txt", "b.docx"]);
        manager(|m| m.moving.as_mut().unwrap().clip.listen(true));
        key(Key::Letter('A'), CTRL);
        key(Key::Letter('C'), CTRL);
        assert!(until(5000, |_| platform_win::exchange::holds()));
        key(Key::Letter('V'), CTRL);
        comes(|m| no_jobs(m) && chosen(m) == ["x (2).txt"]);
        // So that these are only held when the program hears of them.
        room.rules.slow.store(300, SeqCst);
        for (what, files, told) in [
            ("copies", files, NONE),
            ("promises", vec!["letter.eml>words".into()], COPY),
            ("words", vec!["Some words".into()], COPY),
        ] {
            let mut hand = Hand::new(what, &files);
            assert_eq!(hand.over(At::Blank, LEFT), COPY);
            hand.drops(At::Blank);
            assert_eq!(hand.done(), told);
            comes(no_jobs);
            settle(300);
            key(Key::Escape, PLAIN)
        }
        drag::drag_to("a.txt", At::Blank, LEFT | drag::ALT_KEY);
        comes(|m| no_jobs(m) && shown(m).0.iter().any(|n| n.contains("Shortcut")));
        key(Key::Letter('Z'), CTRL);
        comes(|m| no_jobs(m) && !shown(m).0.iter().any(|n| n.contains("Shortcut")));
        let strangers = crate::files_window::menu::tests::law::strangers();
        assert!(strangers.is_empty(), "{strangers:#?}");
        manager(|m| m.moving.as_mut().unwrap().clip.leave());
        end(&room)
    })
}

/// The window is closed while another program waits for its files to be
/// copied. That goes on, and the answer comes.
#[test]
fn a_window_that_is_closed_meanwhile_does_not_break_a_drop() {
    apart(|| {
        let (room, files, hwnd) = begin("closed", &["a", "b", "c", "d", "e"]);
        room.rules.slow.store(200, SeqCst);
        let mut hand = Hand::new("copies once", &files);
        hand.over(At::Blank, LEFT);
        let own = hwnd.0 as isize;
        soon(move || {
            let runs = manager(|m| !no_jobs(m) && !m.moving.as_ref().unwrap().may_go());
            if runs == Some(true) {
                let hwnd = HWND(own as _);
                unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() }
            }
            runs == Some(true)
        });
        hand.drops(At::Blank);
        assert_eq!(hand.other.answers("removed"), "true");
        assert_eq!(hand.done(), COPY);
        assert_eq!(manager(|m| m.windows.len()), Some(0));
        assert_eq!(room.names("here"), ["a", "b", "c", "d", "e", "x.txt"]);
        end(&room)
    })
}

const SIX: [&str; 6] = ["a", "b", "c", "d", "e", "f"];
/// A room with these, each so large that they arrive one after another.
fn six(what: &str) -> (Arc<Room>, Vec<PathBuf>, HWND) {
    let (room, _, hwnd) = begin(what, &[]);
    let text = "x".repeat((1 << 20) + 1);
    let file = |n: &&str| room.file(&format!("mail/{n}"), &text);
    let files = SIX.iter().map(file).collect();
    (room, files, hwnd)
}
fn is_held_up(m: &mut Manager) -> bool {
    let jobs = &m.moving.as_ref().unwrap().jobs.board.jobs;
    jobs.iter().any(Job::is_halted)
}
fn came(room: &Room) -> bool {
    SIX.iter().any(|n| room.at("here").join(n).exists())
}
pub fn close(window: isize) {
    let hwnd = HWND(window as _);
    unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() }
}
fn line_has(text: &str) -> impl Fn(&mut Manager) -> bool + '_ {
    move |m| line_of(m).is_some_and(|l| l.contains(text))
}
/// Another program lets six files go, and the drive they go to is pulled out
/// after the first. From then on this is tried until it has worked.
fn held_up(
    what: &str,
    how: &str,
    mut then: impl FnMut(&Room, isize) -> bool + 'static,
) -> (Arc<Room>, Hand) {
    let (room, files, hwnd) = six(what);
    room.rules.slow.store(150, SeqCst);
    let mut hand = Hand::new(how, &files);
    hand.over(At::Blank, LEFT);
    let (own, window, mut out) = (room.clone(), hwnd.0 as isize, false);
    soon(move || {
        if out {
            return manager(is_held_up) == Some(true) && then(&own, window);
        }
        out = came(&own);
        if out {
            *own.rules.gone.lock().unwrap() = Some(own.at("here"))
        }
        false
    });
    hand.drops(At::Blank);
    (room, hand)
}

/// A drive that goes in the middle ends no drop. The program may remove what
/// has not arrived as soon as it has an answer, so it gets none before
/// somebody has said what is to become of it.
#[test]
fn a_program_waits_while_its_drop_is_held_up() {
    apart(|| {
        for (step, told) in [("Try again", COPY), ("Cancel", NONE)] {
            let (mut looks, left) = (0, Arc::new(AtomicUsize::new(0)));
            let there = left.clone();
            let (room, hand) = held_up("heldup", "copies once", move |room, _| {
                looks += 1;
                if looks < 25 || manager(says(step)) != Some(true) {
                    return false;
                }
                there.store(room.names("mail").len(), SeqCst);
                room.rules.gone.lock().unwrap().take();
                press_named(step);
                true
            });
            assert_eq!(hand.other.answers("Performed DropEffect"), "0");
            assert_eq!(hand.done(), told, "{step}");
            assert_eq!(left.load(SeqCst), 6, "it had an answer before");
            comes(no_jobs);
            if told == COPY {
                assert_eq!(room.names("here"), [&SIX[..], &["x.txt"]].concat())
            }
            end(&room)
        }
    })
}

/// Without its window nobody can say what becomes of such a drop. The program
/// hears that nothing was done, so it has nothing to remove.
#[test]
fn a_program_that_waits_is_let_go_with_the_window() {
    apart(|| {
        let shut = |_: &Room, window| {
            close(window);
            true
        };
        let (room, hand) = held_up("letgo", "copies", shut);
        assert_eq!(hand.done(), NONE);
        assert_eq!(manager(|m| m.windows.len()), Some(0));
        assert_eq!(room.names("mail"), SIX);
        // Its window would be found by the next one.
        drop(hand);
        end(&room);
        // One that goes on beside it has heard nothing yet.
        let (room, hand) = held_up("letgo", "copies later", |_, _| true);
        assert_eq!(hand.done(), COPY);
        comes(is_held_up);
        settle(500);
        assert_eq!(hand.other.heard("read"), None);
        close(manager(|m| m.windows[0].hwnd.0 as isize).unwrap());
        assert_eq!(hand.other.answers("read"), "false 0");
        end(&room)
    })
}

/// The job of the drop asks nothing itself. It stands behind one that does, and
/// so it comes to no end either once the window is gone.
#[test]
fn a_program_behind_a_job_that_asks_is_let_go_too() {
    apart(|| {
        let (room, files, hwnd) = six("behind");
        let to = room.folder("to");
        *room.rules.other.lock().unwrap() = Some(to.clone());
        room.rules.slow.store(100, SeqCst);
        bring(Ask::Move(files.clone(), to));
        comes(|_| room.at("to/a").exists());
        // Somebody takes a name in the middle. One that has begun and asks
        // lets nobody else have its files.
        room.file("to/f", "another one");
        comes(asked);
        // The sheet goes, and the line at the foot stays.
        key(Key::Escape, PLAIN);
        comes(|m| !asked(m) && says("Decide")(m));
        let mut hand = Hand::new("copies", &files);
        hand.over(At::Blank, LEFT);
        let window = hwnd.0 as isize;
        soon(move || {
            let waits = |m: &mut Manager| {
                let jobs = &m.moving.as_ref().unwrap().jobs.board.jobs;
                jobs.iter().any(|j| j.state == State::Waits)
            };
            let waits = manager(waits) == Some(true);
            if waits {
                close(window)
            }
            waits
        });
        hand.drops(At::Blank);
        assert_eq!(hand.done(), NONE);
        assert_eq!(manager(|m| m.windows.len()), Some(0));
        assert_eq!(room.names("mail"), ["f"]);
        end(&room)
    })
}

/// It is looked whether the files are there before they are tried again. Who
/// presses twice meanwhile has asked for it once.
#[test]
fn a_file_that_is_tried_again_twice_comes_once() {
    on_stage(|| {
        let (room, files, _) = six("twice");
        *room.rules.broken.lock().unwrap() = Some(("a", 1117));
        // So that more than one stays in the list.
        std::fs::remove_file(&files[1]).unwrap();
        let number = manager(|m| {
            let by = m.by(m.windows[0].hwnd);
            let mine = Mine {
                by,
                brought: true,
                ..Default::default()
            };
            let to = room.at("here");
            let moving = m.moving.as_mut().unwrap();
            moving.begin(Ask::Copy(files, to, false), mine)
        });
        comes(|m| no_jobs(m) && says("Show")(m));
        *room.rules.broken.lock().unwrap() = None;
        manager(|m| {
            let by = m.by(m.windows[0].hwnd);
            let job = m.moving.as_ref().unwrap().jobs.board.job(number.unwrap());
            let all = asks::troubles(job.unwrap());
            let id = all.iter().find(|t| t.path.ends_with("a")).unwrap().id;
            m.again(by, number.unwrap(), Some(id));
            m.again(by, number.unwrap(), Some(id))
        });
        comes(|m| {
            assert!(m
                .moving
                .as_ref()
                .unwrap()
                .jobs
                .board
                .asking()
                .next()
                .is_none());
            no_jobs(m) && room.at("here/a").exists()
        });
        settle(500);
        assert_eq!(
            manager(|m| m.moving.as_ref().unwrap().jobs.board.asking().count()),
            Some(0)
        );
        end(&room)
    })
}

/// Files has to end in the middle, and the worker goes on alone. No program
/// hears that its files were copied, for nobody knows that yet.
#[test]
fn no_program_is_told_of_a_copy_that_is_not_done() {
    apart(|| {
        let (room, files, _) = six("ends");
        room.rules.slow.store(200, SeqCst);
        let mut hand = Hand::new("copies", &files);
        hand.over(At::Blank, LEFT);
        let own = room.clone();
        soon(move || {
            let runs = came(&own);
            if runs {
                unsafe { PostQuitMessage(0) }
            }
            runs
        });
        hand.drops(At::Blank);
        assert_eq!(hand.done(), NONE);
        comes(no_jobs);
        drop(hand);
        end(&room);
        let (room, files, _) = six("ends");
        room.rules.slow.store(200, SeqCst);
        let mut hand = Hand::new("copies later", &files);
        hand.over(At::Blank, LEFT);
        hand.drops(At::Blank);
        assert_eq!(hand.done(), COPY);
        comes(|_| came(&room));
        manager(|m| m.moving.as_mut().unwrap().leave());
        assert_eq!(hand.other.answers("read"), "false 0");
        comes(no_jobs);
        end(&room)
    })
}

/// To try again is offered only where that can work. What the other program
/// has taken away is said to be gone.
#[test]
fn files_that_were_taken_away_are_not_tried_again() {
    apart(|| {
        // While it is held up.
        let (room, hand) = held_up("taken", "copies later", |_, _| true);
        assert_eq!(hand.done(), COPY);
        comes(|m| is_held_up(m) && says("Try again")(m));
        for name in SIX {
            std::fs::remove_file(room.at("mail").join(name)).unwrap()
        }
        room.rules.gone.lock().unwrap().take();
        press_named("Try again");
        comes(line_has("not there any more"));
        comes(|m| says("Cancel")(m) && !says("Try again")(m));
        press_named("Cancel");
        comes(no_jobs);
        assert_eq!(hand.other.answers("read"), "false 0");
        drop(hand);
        end(&room);
        // And where it could not even begin.
        for names in [&SIX[..], &["a"]] {
            let (room, _, _) = begin("taken", &[]);
            let closed = room.folder("here/Closed");
            comes(|m| shown(m).0.len() == 2);
            let file = |n: &&str| room.file(&format!("mail/{n}"), n);
            let files: Vec<_> = names.iter().map(file).collect();
            *room.rules.closed.lock().unwrap() = Some(closed);
            let mut hand = Hand::new("copies later", &files);
            hand.over(At::Row("Closed"), LEFT);
            hand.drops(At::Row("Closed"));
            assert_eq!(hand.done(), COPY);
            assert_eq!(hand.other.answers("read"), "false 0");
            comes(says("Try again"));
            for file in &files {
                std::fs::remove_file(file).unwrap()
            }
            comes(line_has("not there any more"));
            comes(|m| says("Close")(m) && !says("Try again")(m));
            end(&room)
        }
    })
}

/// The folder goes away while the menu asks what to do with it.
#[test]
fn a_folder_that_goes_while_it_is_asked_costs_nothing() {
    apart(|| {
        let (room, files, _) = begin("went", &["a.txt"]);
        room.folder("here/Deep");
        comes(|m| shown(m).0.len() == 2);
        let mut hand = Hand::new("", &files);
        hand.over(At::Row("Deep"), RIGHT);
        let deep = room.at("here/Deep");
        soon(move || {
            let open = manager(|m| m.menus.is_open()) == Some(true);
            if open {
                std::fs::remove_dir(&deep).unwrap();
                press(VK_DOWN);
                press(VK_RETURN)
            }
            open
        });
        hand.drops(At::Row("Deep"));
        assert_eq!(hand.done(), NONE);
        comes(|m| no_jobs(m) && line_of(m).is_some());
        assert_eq!(room.read("mail/a.txt"), "a.txt");
        assert_eq!(room.names("here"), ["x.txt"]);
        end(&room)
    })
}
