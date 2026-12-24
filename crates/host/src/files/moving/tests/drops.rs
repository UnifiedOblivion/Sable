//! What another program drags over a window of ours and lets go there. That
//! program is a process of its own, and waits for the answers.
use super::{
    apart::{apart, drags::Shown, Other},
    drag::{point, At, CTRL_KEY, LEFT, RIGHT},
    *,
};
use platform_win::exchange::{COPY, MOVE, NONE};
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_DOWN, VK_ESCAPE, VK_RETURN};

/// The hand of another program.
struct Hand {
    other: Other,
    _shown: Shown,
}
impl Hand {
    /// `what` is as in [`apart::drags::run`], after the first word.
    fn new(what: &str, files: &[PathBuf]) -> Self {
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
    fn over(&mut self, at: At, keys: u32) -> u32 {
        self.tell("over", at, keys);
        self.other.answers("over ").parse().unwrap()
    }
    /// It is let go there, and nobody waits for what comes of that.
    fn drops(&mut self, at: At) {
        self.tell("drop", at, 0)
    }
    /// What the program was told in the end.
    fn done(&self) -> u32 {
        self.other.answers("drop ").parse().unwrap()
    }
}
/// Try this again and again until it has worked, also while a drop has the
/// thread.
fn soon(work: impl FnMut() -> bool + 'static) {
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
fn comes(is: impl FnMut(&mut Manager) -> bool) {
    let there = until(12_000, is);
    assert!(there, "{}", manager(how_it_is).unwrap())
}
/// A room with files of another program, and a window on the folder beside.
fn begin(what: &str, names: &[&str]) -> (Arc<Room>, Vec<PathBuf>, HWND) {
    let room = Room::new(what);
    room.file("here/x.txt", "x");
    let file = |n: &&str| room.file(&format!("mail/{n}"), n);
    let files = names.iter().map(file).collect();
    let hwnd = open_in(&room, "here");
    (room, files, hwnd)
}
fn end(room: &Room) {
    leave();
    room.end()
}

/// Many programs write a file for the drag alone and remove it with the
/// answer. Few files are held until they are copied, and with more of them
/// the program is told only then.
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
            assert_eq!(hand.done(), COPY);
            // Two are held, and copied after the answer.
            assert_eq!(removed, (names.len() > 2).to_string());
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
        assert!(line.contains("stopped in the middle"), "{line}");
        assert!(!room.at("here/half.txt").exists());
        end(&room)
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
        hand.drops(At::Blank);
        assert_eq!(hand.done(), COPY);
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
        for (what, files) in [
            ("copies", files),
            ("promises", vec!["letter.eml>words".into()]),
            ("words", vec!["Some words".into()]),
        ] {
            let mut hand = Hand::new(what, &files);
            assert_eq!(hand.over(At::Blank, LEFT), COPY);
            hand.drops(At::Blank);
            assert_eq!(hand.done(), COPY);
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
