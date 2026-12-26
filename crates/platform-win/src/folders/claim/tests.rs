//! Taking folders and giving them back, on a key that each test makes for
//! itself. What Windows makes of it is asked of Windows: a process of the
//! test's own takes that key for the classes of the PC.
use super::*;
use std::{
    cell::RefCell,
    rc::Rc,
    sync::atomic::{AtomicUsize, Ordering::SeqCst},
};
use windows::Win32::System::Registry::{HKEY_CLASSES_ROOT, HKEY_CURRENT_USER};

const EXE: &str = r"C:\Program Files\Sable\sable.exe";
const RIVAL: &str = r"C:\Program Files\Rival Files\rival.exe";
/// Windows' own code for a folder, and for Win+E.
const EXPLORERS: [&str; 2] = [
    "{11dbb47c-a525-400b-9e80-a54615a090c0}",
    "{52205fd8-5dfb-447d-801a-d0b52f2e83e1}",
];
const CODE_OF_RIVAL: &str = "{aaaaaaaa-0000-0000-0000-00000000000a}";
const ALL: &[Class] = &Class::ALL;

/// Everything whose name has no "gone" in it is still there.
fn world() -> World<'static> {
    World {
        program: &|p| !p.to_string_lossy().contains("gone"),
        class: &|id| !id.contains("dead"),
        machine: &machine_has,
    }
}
fn claim_of(exe: &str) -> Claim<'_> {
    Claim {
        exe,
        copy: "1-1",
        classes: ALL,
    }
}
/// As a person asks for it: all of it, whoever has it.
fn take(pen: &Pen, claim: &Claim, world: &World, ready: &mut dyn FnMut(&str) -> Step) -> Step {
    super::take(pen, claim, &[], world, ready).map(|_| ())
}
fn takes(pen: &Pen) -> Step {
    take(pen, &claim_of(EXE), &world(), &mut |_| Ok(()))
}
fn state(own: &Own) -> Node {
    own.0.read("Classes").unwrap_or_default()
}
fn command(line: &str) -> Node {
    Node::default().holding("command", Node::default().with(string("", line)))
}
fn nothing_kept(own: &Own) -> bool {
    own.0.read("Sable").is_none()
}

/// The programs that may have folders already.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Rival {
    None,
    /// As the one on the owner's PC: a command for everything.
    Plain,
    /// A command, and half a dozen things that Sable never writes.
    Odd,
    /// Code of its own, which wins over any command beside it.
    Code,
    /// A verb of its own that a double click means. `open` is not touched.
    OwnVerb,
    /// Its uninstaller has left the verbs without a command.
    Husk,
}
const RIVALS: [Rival; 6] = [
    Rival::None,
    Rival::Plain,
    Rival::Odd,
    Rival::Code,
    Rival::OwnVerb,
    Rival::Husk,
];
fn install(own: &Own, rival: Rival, exe: &str) {
    let line = format!("\"{exe}\" \"%1\"");
    let choice = |verb: &str| Node::default().with(string("", verb));
    let coded = |id: &str| {
        let command = Node::default()
            .with(string("", &line))
            .with(string(CODE, id));
        Node::default().holding("command", command)
    };
    for class in ["Directory", "Drive"] {
        let shell = format!(r"Classes\{class}\shell");
        let at = |verb: &str| format!(r"{shell}\{verb}");
        match rival {
            Rival::None => {}
            Rival::Plain => {
                own.put(&at("open"), &command(&line));
                own.put(&at("explore"), &command(&line).with(string(UNSEEN, "")));
                own.put(&at("OpenInRival"), &command(&line));
                own.put(&shell, &choice("open"));
            }
            Rival::Odd => {
                let icon = ("Icon".into(), REG_EXPAND_SZ.0, string("", "%WINDIR%\\x").2);
                let odd = Node::default()
                    .with(string("", "Open it"))
                    .with(icon)
                    .with(number("Flags", 7))
                    .with(("raw".into(), REG_BINARY.0, vec![0, 9]))
                    .holding("ddeexec", Node::default().with(string("", "[x]")))
                    .holding(
                        "Command",
                        Node::default()
                            .with(string("", &line))
                            .with(string("extra", "y")),
                    );
                own.put(&at("Open"), &odd);
                own.put(&shell, &choice("Open"));
            }
            Rival::Code => {
                own.put(&at("open"), &coded(CODE_OF_RIVAL));
                own.put(&shell, &choice("open"));
            }
            Rival::OwnVerb => {
                own.put(&at("openinrival"), &command(&line));
                own.put(&shell, &choice("openinrival"));
            }
            Rival::Husk => own.put(&at("open"), &Node::default()),
        }
    }
    if matches!(rival, Rival::Plain | Rival::Code) {
        let at = format!(r"Classes\{}\shell\opennewwindow", Class::WinE.key());
        own.put(
            &at,
            &coded(if rival == Rival::Code {
                CODE_OF_RIVAL
            } else {
                ""
            }),
        )
    }
}

#[test]
fn gives_back_exactly_what_was_there() {
    for rival in RIVALS {
        let own = Own::new();
        install(&own, rival, RIVAL);
        // Something else in the same key, which nobody asks about.
        own.put(r"Classes\Directory\Background\shell\x", &command("x"));
        let before = state(&own);
        takes(&own.0).unwrap();
        assert_ne!(state(&own), before, "{rival:?}");
        // Twice must not take Sable's own values for the rival's, and moving
        // the program is a take-over by the new path.
        takes(&own.0).unwrap();
        let moved = claim_of(r"C:\Elsewhere\sable.exe");
        take(&own.0, &moved, &world(), &mut |_| Ok(())).unwrap();
        give_back(&own.0, &world()).unwrap();
        if rival == Rival::Husk {
            // It was broken before, and nobody misses that.
            assert_eq!(own.0.read(r"Classes\Directory\shell\open"), None);
        } else {
            assert_eq!(state(&own), before, "{rival:?}");
        }
        assert!(nothing_kept(&own));
        // Once more is nothing at all.
        own.0.stop(None);
        give_back(&own.0, &world()).unwrap();
        assert_eq!(own.0.writes(), 0);
    }
}
/// The keys of whoever runs this, read and copied. Theirs are not touched.
#[test]
fn gives_back_what_is_on_this_pc() {
    let own = Own::new();
    let real = Root::real();
    for class in Class::ALL {
        let at = format!(r"Classes\{}", class.key());
        if let Some(node) = real.read(&at) {
            own.put(&at, &node)
        }
    }
    let before = state(&own);
    own.0.stop(None);
    own.0.flushes();
    let start = Instant::now();
    takes(&own.0).unwrap();
    println!("taken: {} writes in {:?}", own.0.writes(), start.elapsed());
    own.0.stop(None);
    let start = Instant::now();
    give_back(&own.0, &World::real()).unwrap();
    println!("back: {} writes in {:?}", own.0.writes(), start.elapsed());
    assert_eq!(state(&own), before);
    assert!(nothing_kept(&own));
}

/// What happens to a Sable that was cut: the next one goes on with it.
fn next_start(own: &Own) {
    if matches!(standing(own), Standing::Held { .. }) {
        mend(&own.0, &world()).unwrap()
    }
    match standing(own) {
        Standing::Held { broken, .. } => assert!(!broken),
        Standing::Off => give_back(&own.0, &world()).unwrap(),
        Standing::Resting { .. } => {
            let claim = claim_of(EXE);
            let again = resume(&own.0, &claim, &world(), &mut |_| Ok(()));
            assert_eq!(again.as_deref(), Ok(ALL))
        }
    }
}
fn standing(own: &Own) -> Standing {
    Standing::read_in(&own.0, &world())
}
/// The same for each rival at once, for none of them knows of the others.
fn for_each_rival(test: impl Fn(Rival) + Sync) {
    std::thread::scope(|threads| {
        for rival in RIVALS.into_iter().filter(|r| *r != Rival::Husk) {
            let test = &test;
            threads.spawn(move || test(rival));
        }
    })
}
fn back(pen: &Pen) -> Step {
    give_back(pen, &world())
}
fn rests(pen: &Pen) -> Step {
    rest(pen, &world(), "1-1")
}
fn again(pen: &Pen) -> Step {
    let claim = claim_of(EXE);
    resume(pen, &claim, &world(), &mut |_| Ok(())).map(|_| ())
}
#[test]
fn a_cut_while_taking_is_repaired() {
    cut_at_every_write("take", takes, &[], false)
}
#[test]
fn a_cut_while_giving_back_is_repaired() {
    cut_at_every_write("give back", back, &[takes], false)
}
#[test]
fn a_cut_while_going_to_rest_is_repaired() {
    cut_at_every_write("rest", rests, &[takes], false)
}
#[test]
fn a_cut_after_a_rest_is_repaired() {
    cut_at_every_write("resume", again, &[takes, rests], false)
}
#[test]
#[ignore = "Takes three times as long as the four above it"]
fn every_cut_is_repaired_in_every_way() {
    cut_at_every_write("take", takes, &[], true);
    cut_at_every_write("give back", back, &[takes], true);
    cut_at_every_write("rest", rests, &[takes], true);
    cut_at_every_write("resume", again, &[takes, rests], true)
}
type Work = fn(&Pen) -> Step;
/// The power goes at every single write, and again at one of the repair:
/// not at all, early or late, by turns or each of them.
fn cut_at_every_write(name: &str, work: Work, first: &[Work], all: bool) {
    let cuts = std::sync::atomic::AtomicU32::new(0);
    for_each_rival(|rival| {
        let own = Own::new();
        install(&own, rival, RIVAL);
        let before = state(&own);
        takes(&own.0).unwrap();
        let held = state(&own);
        let kept = own.0.read("Sable");
        let begin = || {
            own.0.stop(None);
            back(&own.0).unwrap();
            first.iter().for_each(|first| first(&own.0).unwrap());
            own.0.stop(None)
        };
        begin();
        work(&own.0).unwrap();
        let writes = own.0.writes();
        assert!(writes > 10, "{name} {rival:?}: {writes}");
        for at in 0..writes {
            let ways = [None, Some(at / 3), Some(at)];
            let turn = |i: &usize| all || *i as u32 == at % 3;
            for more in (0..3).filter(turn).map(|i| ways[i]) {
                begin();
                own.0.stop(Some(Stop::After(at)));
                assert_eq!(work(&own.0), Err(Fault::Cut), "{name} {rival:?} {at}");
                if let Some(more) = more {
                    own.0.stop(Some(Stop::After(more)));
                    let _ = match more % 2 {
                        0 => give_back(&own.0, &world()),
                        _ => mend(&own.0, &world()),
                    };
                }
                own.0.stop(None);
                // The next start leaves all of it or nothing.
                next_start(&own);
                let now = state(&own);
                assert!(
                    now == held || now == before,
                    "{name} {rival:?}, cut {at} {more:?}"
                );
                if now == held {
                    assert_eq!(own.0.read("Sable"), kept);
                }
                // And from there the way back is as exact as ever.
                give_back(&own.0, &world()).unwrap();
                assert_eq!(state(&own), before, "{name} {rival:?}, cut {at} {more:?}");
                assert!(nothing_kept(&own));
                cuts.fetch_add(1, SeqCst);
            }
        }
    });
    println!("{name}: {} cuts repaired", cuts.load(SeqCst));
}
/// A killed process cannot show that something was not yet on the disk, so
/// the order of the writes is asked. Nothing of anybody's is changed before
/// the way back is there to stay, and the way back goes last.
#[test]
fn the_way_back_is_on_the_disk_first() {
    for_each_rival(|rival| {
        let own = Own::new();
        install(&own, rival, RIVAL);
        own.0.stop(None);
        takes(&own.0).unwrap();
        let log = own.0.log();
        let first = |log: &[String]| log.iter().position(|at| at.starts_with("Classes")).unwrap();
        let taken = first(&log);
        assert_eq!(&log[taken - 3..taken], ["", BEFORE, ""], "{rival:?}");
        // The copy had been flushed before its mark was set.
        let copy = &log[..taken - 3];
        assert!(copy.iter().all(|at| at.starts_with("Sable")));
        assert_eq!(log.last().unwrap(), "");
        own.0.stop(None);
        give_back(&own.0, &world()).unwrap();
        let log = own.0.log();
        assert_eq!(log[..2], [BEFORE, ""], "it says where it is going");
        let last = log
            .iter()
            .rposition(|at| at.starts_with("Classes"))
            .unwrap();
        assert_eq!(log[last + 1], "", "{rival:?}");
        assert!(log[last + 2..].iter().all(|at| at.starts_with("Sable")));
    })
}
/// Windows refuses one write and the program goes on: nothing is taken then.
#[test]
fn a_write_that_fails_takes_nothing() {
    for rival in RIVALS.into_iter().filter(|r| *r != Rival::Husk) {
        let own = Own::new();
        install(&own, rival, RIVAL);
        let before = state(&own);
        own.0.stop(None);
        takes(&own.0).unwrap();
        let writes = own.0.writes();
        for at in 0..writes {
            own.0.stop(None);
            give_back(&own.0, &world()).unwrap();
            own.0.stop(Some(Stop::At(at)));
            let taken = takes(&own.0);
            assert!(taken.is_err(), "{rival:?} {at}");
            own.0.stop(None);
            if Kept::read(&own.0).is_some_and(|kept| kept.whole) {
                panic!("{rival:?} {at}: still held")
            }
            assert_eq!(state(&own), before, "{rival:?} {at}");
        }
    }
    // The way back could not be written down: nothing was begun.
    let own = Own::new();
    install(&own, Rival::Plain, RIVAL);
    let before = state(&own);
    let refuses = &mut |_: &str| Err(Fault::Windows(112));
    let taken = take(&own.0, &claim_of(EXE), &world(), refuses);
    assert_eq!(taken, Err(Fault::Windows(112)));
    assert_eq!(state(&own), before);
    assert!(nothing_kept(&own));
}

/// It was removed while Sable held folders, or only half of it is left.
#[test]
fn a_program_that_is_gone_does_not_get_folders_back() {
    let gone = r"C:\gone\rival.exe";
    for (rival, exe, class) in [
        (Rival::Plain, gone, true),
        (Rival::Odd, gone, true),
        (Rival::OwnVerb, gone, true),
        // The program is there and its code is not. Windows would open
        // nothing.
        (Rival::Code, RIVAL, false),
    ] {
        let own = Own::new();
        let empty = state(&own);
        install(&own, rival, exe);
        takes(&own.0).unwrap();
        let now = World {
            class: &|_| class,
            ..world()
        };
        give_back(&own.0, &now).unwrap();
        for class in ["Directory", "Drive"] {
            let shell = own.0.read(&format!(r"Classes\{class}\shell"));
            let shell = shell.unwrap_or_default();
            assert_eq!(shell.value(""), None, "{rival:?}");
            assert!(shell.key("open").is_none() && shell.key("explore").is_none());
        }
        assert_eq!(empty, Node::default());
        assert!(nothing_kept(&own));
    }
    // With both there, it does.
    let own = Own::new();
    install(&own, Rival::Code, gone);
    let before = state(&own);
    takes(&own.0).unwrap();
    give_back(&own.0, &world()).unwrap();
    assert_eq!(state(&own), before);
}
/// One that came after Sable keeps what it took. The rest goes back.
#[test]
fn who_took_folders_after_sable_keeps_them() {
    let newer = r"C:\Newer\newer.exe";
    for first in [Rival::None, Rival::Plain, Rival::OwnVerb] {
        let own = Own::new();
        install(&own, first, RIVAL);
        takes(&own.0).unwrap();
        // It claims folders and leaves drives and Win+E alone.
        let shell = r"Classes\Directory\shell";
        own.remove(&format!(r"{shell}\open"));
        own.put(&format!(r"{shell}\open"), &command(newer));
        own.put(shell, &Node::default().with(string("", "open")));
        let Standing::Held { lost, broken, .. } = standing(&own) else {
            panic!("no longer held")
        };
        assert_eq!((lost, broken), (vec![Class::Folder], false));
        // Every start looks, and none of them fights.
        let theirs = state(&own);
        mend(&own.0, &world()).unwrap();
        assert_eq!(state(&own), theirs, "{first:?}");
        give_back(&own.0, &world()).unwrap();
        let open = own.0.read(&format!(r"{shell}\open")).unwrap();
        assert_eq!(open, command(newer), "{first:?}");
        assert_eq!(own.0.read(shell).unwrap().text("").unwrap(), "open");
        assert_eq!(
            own.0.read(r"Classes\Drive\shell\open").is_some(),
            first == Rival::Plain
        );
        assert!(nothing_kept(&own));
    }
    // The one from before may claim them again itself.
    let own = Own::new();
    install(&own, Rival::Plain, RIVAL);
    let before = state(&own);
    takes(&own.0).unwrap();
    install_over(&own, Rival::Plain);
    let theirs = state(&own);
    mend(&own.0, &world()).unwrap();
    assert_eq!(state(&own), theirs);
    give_back(&own.0, &world()).unwrap();
    assert_eq!(state(&own), before);
}
fn install_over(own: &Own, rival: Rival) {
    for class in ["Directory", "Drive"] {
        for verb in ["open", "explore"] {
            own.remove(&format!(r"Classes\{class}\shell\{verb}"))
        }
    }
    install(own, rival, RIVAL)
}
/// A cleaner, or an uninstaller of someone else's, has removed Sable's keys.
#[test]
fn what_has_gone_missing_is_written_again() {
    let own = Own::new();
    install(&own, Rival::Plain, RIVAL);
    let before = state(&own);
    takes(&own.0).unwrap();
    let held = state(&own);
    own.remove(r"Classes\Directory\shell\open");
    own.remove(r"Classes\Drive\shell");
    own.remove(r"Classes\CLSID");
    assert!(matches!(
        standing(&own),
        Standing::Held { broken: true, .. }
    ));
    mend(&own.0, &world()).unwrap();
    // The rival's own entry was in one of them. That is not Sable's to bring
    // back.
    let mut left = held.clone();
    let drive = left.keys.iter_mut().find(|k| k.0 == "Drive").unwrap();
    drive.1.keys[0].1.keys.retain(|k| k.0 != "OpenInRival");
    assert_eq!(state(&own), left);
    give_back(&own.0, &world()).unwrap();
    assert_eq!(
        own.0.read(r"Classes\Directory"),
        before.key("Directory").cloned()
    );
}

/// Sable's own note is gone, and with it what was there before. Its verbs go
/// all the same, and nobody else's.
#[test]
fn a_lost_copy_does_not_keep_folders() {
    let own = Own::new();
    install(&own, Rival::Plain, RIVAL);
    takes(&own.0).unwrap();
    own.remove("Sable");
    give_back(&own.0, &world()).unwrap();
    let ask = |class: &str, verb: &str, what| written(&own.0, class, verb, what);
    assert_eq!(check(ALL, EXE, &ask), Ok(()));
    assert_eq!(still_starts(EXE, &ask), Some(Class::Folder));
    // Another Sable's are not this one's.
    let held = state(&own);
    let me = |exe: &Path| exe == Path::new(EXE);
    let other = |exe: &Path| !me(exe);
    assert!(starts_any(&own.0, &me) && !starts_any(&own.0, &other));
    strip(&own.0, &world(), &other).unwrap();
    assert_eq!(state(&own), held);
    strip(&own.0, &world(), &me).unwrap();
    assert!(!starts_any(&own.0, &|_| true));
    assert_eq!(still_starts(EXE, &ask), None);
    for class in ["Directory", "Drive"] {
        let shell = own.0.read(&format!(r"Classes\{class}\shell")).unwrap();
        let left: Vec<_> = shell.keys.iter().map(|k| &*k.0).collect();
        assert_eq!((left, shell.values), (vec!["OpenInRival"], vec![]));
    }
    assert!(own.0.read(r"Classes\CLSID").is_none());
    // A choice that is another program's stays with its verb.
    let own = Own::new();
    takes(&own.0).unwrap();
    own.remove("Sable");
    own.remove(r"Classes\Drive\shell\open");
    own.put(r"Classes\Drive\shell\open", &command(RIVAL));
    strip(&own.0, &world(), &me).unwrap();
    let shell = own.0.read(r"Classes\Drive\shell").unwrap();
    assert_eq!(shell.text("").as_deref(), Some("open"));
    assert_eq!(shell.keys, [("open".to_string(), command(RIVAL))]);
}
/// A newer program names code of its own and leaves Sable's command beside
/// it. It keeps folders when Sable is closed or gives them back, and nothing
/// of Sable's is left there. Code that is gone opens nothing, so that goes.
#[test]
fn who_took_folders_by_code_keeps_them() {
    let at = r"Classes\Directory\shell\open\command";
    let code = |id: &str| Node::default().with(string(CODE, id));
    let ends: [fn(&Pen) -> Step; 2] = [rests, back];
    for (end, id) in ends.iter().flat_map(|end| {
        let ids = [CODE_OF_RIVAL, "{dead}"];
        ids.map(|id| (end, id))
    }) {
        let own = Own::new();
        takes(&own.0).unwrap();
        own.put(at, &code(id));
        assert!(own.0.read(at).unwrap().text("").is_some(), "Sable's");
        end(&own.0).unwrap();
        strip(&own.0, &world(), &|exe| exe == Path::new(EXE)).unwrap();
        let left = (id == CODE_OF_RIVAL).then(|| code(id));
        assert_eq!(own.0.read(at), left, "{id}");
        let ask = |class: &str, verb: &str, what| written(&own.0, class, verb, what);
        assert_eq!(still_starts(EXE, &ask), None, "{id}");
        assert!(!starts_any(&own.0, &|_| true), "{id}");
    }
}

/// A Sable that is not running, and one that starts again.
#[test]
fn a_rest_ends_as_it_began_unless_somebody_came() {
    let newer = r"C:\Newer\newer.exe";
    for rival in RIVALS.into_iter().filter(|r| *r != Rival::Husk) {
        let own = Own::new();
        install(&own, rival, RIVAL);
        let before = state(&own);
        takes(&own.0).unwrap();
        let held = state(&own);
        rests(&own.0).unwrap();
        assert_eq!(state(&own), before, "{rival:?}");
        let resting = |taken| Standing::Resting {
            exe: EXE.into(),
            copy: "1-1".into(),
            taken,
        };
        assert_eq!(standing(&own), resting(false));
        next_start(&own);
        assert_eq!(state(&own), held, "{rival:?}");
        // Meanwhile somebody else has come, for one of them.
        rests(&own.0).unwrap();
        let comes = |class: &str, verb: &str| {
            let verb = format!(r"Classes\{class}\shell\{verb}");
            own.remove(&verb);
            own.put(&verb, &command(newer))
        };
        comes("Drive", "open");
        let theirs = state(&own);
        assert_eq!(standing(&own), resting(false));
        let claim = claim_of(EXE);
        let resumes = || resume(&own.0, &claim, &world(), &mut |_| Ok(()));
        let has = resumes().unwrap();
        assert!(has.len() == ALL.len() - 1 && !has.contains(&Class::Drive));
        let open = |class: &str| own.0.read(&format!(r"Classes\{class}\shell\open"));
        assert_eq!(open("Drive").unwrap(), command(newer), "{rival:?}");
        assert!(has.iter().all(|class| starts(&own, *class)));
        // For all of them, and then nothing is Sable's any more.
        rests(&own.0).unwrap();
        assert_eq!(state(&own), theirs, "{rival:?}");
        for class in ["Directory", THIS_PC, BIN] {
            comes(class, "open")
        }
        comes(registry::WIN_E, "opennewwindow");
        let theirs = state(&own);
        assert_eq!(standing(&own), resting(true));
        assert_eq!(resumes(), Ok(vec![]));
        assert_eq!(state(&own), theirs);
        // Asked again by hand it takes them, and gives them back to the
        // newer one.
        takes(&own.0).unwrap();
        give_back(&own.0, &world()).unwrap();
        assert_eq!(state(&own), theirs);
    }
}
/// Folders alone, by a program that came after Sable.
fn newer_takes_folders(own: &Own) -> Node {
    let shell = r"Classes\Directory\shell";
    own.remove(&format!(r"{shell}\open"));
    own.put(&format!(r"{shell}\open"), &command(r"C:\Newer\newer.exe"));
    own.put(shell, &Node::default().with(string("", "open")));
    own.0.read(&format!(r"{shell}\open")).unwrap()
}
fn starts(own: &Own, class: Class) -> bool {
    let ask = |class: &str, verb: &str, what| written(&own.0, class, verb, what);
    check(&[class], EXE, &ask).is_ok()
}
/// Sable left it alone while it ran. An update, or the next morning, is no
/// reason to take it back.
#[test]
fn what_somebody_took_from_sable_stays_theirs_after_a_rest() {
    for first in [Rival::None, Rival::Plain, Rival::OwnVerb] {
        let own = Own::new();
        install(&own, first, RIVAL);
        takes(&own.0).unwrap();
        let theirs = newer_takes_folders(&own);
        for turn in 0..3 {
            rests(&own.0).unwrap();
            assert!(!starts(&own, Class::Drive), "{first:?}");
            again(&own.0).unwrap();
            let open = own.0.read(r"Classes\Directory\shell\open").unwrap();
            assert_eq!(open, theirs, "{first:?}, {turn}");
            assert!(starts(&own, Class::Drive) && starts(&own, Class::WinE));
            // It is said, so that a person can ask for it back.
            let Standing::Held { lost, broken, .. } = standing(&own) else {
                panic!("no longer held")
            };
            assert_eq!((lost, broken), (vec![Class::Folder], false), "{first:?}");
        }
        give_back(&own.0, &world()).unwrap();
        let open = own.0.read(r"Classes\Directory\shell\open").unwrap();
        assert_eq!(open, theirs, "{first:?}");
        assert!(nothing_kept(&own));
    }
}
/// The program from before is told to take folders again. It writes only its
/// command, as File Pilot has it, and Sable's own value stays beside that.
#[test]
fn who_had_folders_before_may_have_them_back_by_its_command_alone() {
    let line = format!("\"{RIVAL}\" \"%1\"");
    let own = Own::new();
    install(&own, Rival::Plain, RIVAL);
    takes(&own.0).unwrap();
    let mut both = vec![];
    for class in ["Directory", "Drive"] {
        for verb in ["open", "explore"] {
            let at = format!(r"Classes\{class}\shell\{verb}\command");
            own.put(&at, &Node::default().with(string("", &line)));
            assert!(own.0.read(&at).unwrap().text(CODE).is_some(), "{at}");
            both.push(at);
        }
    }
    let theirs = || {
        both.iter()
            .all(|at| own.0.read(at).unwrap().text("").as_ref() == Some(&line))
    };
    mend(&own.0, &world()).unwrap();
    assert!(theirs(), "the next start");
    for turn in 0..2 {
        rests(&own.0).unwrap();
        assert!(theirs(), "closed, {turn}");
        again(&own.0).unwrap();
        assert!(theirs(), "started, {turn}");
    }
}
/// The other program is removed while Sable is closed. Its keys go with it,
/// and that is nobody who has taken folders.
#[test]
fn a_program_that_goes_during_a_rest_takes_nothing() {
    for rival in [Rival::Plain, Rival::Odd, Rival::Code, Rival::OwnVerb] {
        let own = Own::new();
        install(&own, rival, RIVAL);
        takes(&own.0).unwrap();
        rests(&own.0).unwrap();
        own.remove("Classes");
        assert!(matches!(
            standing(&own),
            Standing::Resting { taken: false, .. }
        ));
        again(&own.0).unwrap();
        assert!(ALL.iter().all(|class| starts(&own, *class)), "{rival:?}");
        give_back(&own.0, &world()).unwrap();
        assert_eq!(state(&own), Node::default(), "{rival:?}");
    }
}
/// Turned off, and Windows refused the last of it. Sable is closed then, and
/// started: it stays off.
#[test]
fn a_rest_does_not_undo_that_it_was_turned_off() {
    let own = Own::new();
    install(&own, Rival::Plain, RIVAL);
    let before = state(&own);
    own.0.stop(None);
    takes(&own.0).unwrap();
    own.0.stop(None);
    give_back(&own.0, &world()).unwrap();
    for at in 1..own.0.writes() {
        own.0.stop(None);
        takes(&own.0).unwrap();
        own.0.stop(Some(Stop::After(at)));
        assert_eq!(give_back(&own.0, &world()), Err(Fault::Cut));
        own.0.stop(None);
        rests(&own.0).unwrap();
        assert_eq!(state(&own), before, "{at}");
        assert_eq!(standing(&own), Standing::Off, "{at}");
    }
}
/// A later Sable takes more than the one before it did. What somebody had
/// taken from that one is still not taken.
#[test]
fn what_is_new_is_taken_as_well() {
    let own = Own::new();
    install(&own, Rival::Plain, RIVAL);
    let before = state(&own);
    let older = Claim {
        classes: &[Class::Folder, Class::Drive],
        ..claim_of(EXE)
    };
    take(&own.0, &older, &world(), &mut |_| Ok(())).unwrap();
    let Standing::Held { has, lost, .. } = standing(&own) else {
        panic!("it is not held")
    };
    assert_eq!((has, lost), (older.classes.to_vec(), vec![]));
    let grows = |lost: &[Class]| {
        let claim = claim_of(EXE);
        super::take(&own.0, &claim, lost, &world(), &mut |_| Ok(())).unwrap()
    };
    assert_eq!(grows(&[]), ALL);
    give_back(&own.0, &world()).unwrap();
    assert_eq!(state(&own), before);
    take(&own.0, &older, &world(), &mut |_| Ok(())).unwrap();
    let theirs = newer_takes_folders(&own);
    assert_eq!(grows(&[Class::Folder]), ALL[1..]);
    let open = own.0.read(r"Classes\Directory\shell\open").unwrap();
    assert_eq!(open, theirs);
}
/// The note is gone, folders are taken once more, and the power goes in the
/// middle of that. Whatever is left then, the next start puts right.
#[test]
fn a_cut_without_a_note_leaves_no_verb_behind() {
    let own = Own::new();
    let begin = || {
        own.0.stop(None);
        own.remove("Sable");
        own.remove("Classes");
        install(&own, Rival::Plain, RIVAL);
        takes(&own.0).unwrap();
        own.remove("Sable");
        own.0.stop(None)
    };
    begin();
    takes(&own.0).unwrap();
    for at in 0..own.0.writes() {
        begin();
        own.0.stop(Some(Stop::After(at)));
        assert_eq!(takes(&own.0), Err(Fault::Cut));
        own.0.stop(None);
        next_start(&own);
        let held = matches!(standing(&own), Standing::Held { .. });
        if !held {
            strip(&own.0, &world(), &|_| true).unwrap()
        }
        for class in ALL {
            assert_eq!(starts(&own, *class), held, "{at}: {class:?}");
        }
        assert_eq!(starts_any(&own.0, &|_| true), held, "{at}");
    }
}
/// A cleaner has removed Sable's note, and it takes folders once more. Its
/// own verbs are not what was there before.
#[test]
fn sable_never_takes_folders_from_itself() {
    for exe in [EXE, r"C:\Elsewhere\sable.exe"] {
        let own = Own::new();
        install(&own, Rival::Plain, RIVAL);
        take(&own.0, &claim_of(exe), &world(), &mut |_| Ok(())).unwrap();
        own.remove("Sable");
        takes(&own.0).unwrap();
        assert!(ALL.iter().all(|class| starts(&own, *class)));
        give_back(&own.0, &world()).unwrap();
        let ask = |class: &str, verb: &str, what| written(&own.0, class, verb, what);
        assert_eq!(still_starts("sable.exe", &ask), None, "{exe}");
        for class in ["Directory", "Drive"] {
            let shell = own.0.read(&format!(r"Classes\{class}\shell")).unwrap();
            let left: Vec<_> = shell.keys.iter().map(|k| &*k.0).collect();
            assert_eq!((left, shell.values), (vec!["OpenInRival"], vec![]));
        }
    }
}
#[test]
fn only_what_was_asked_for_is_taken() {
    let own = Own::new();
    let claim = Claim {
        classes: &[Class::Folder, Class::Drive, Class::WinE],
        ..claim_of(EXE)
    };
    take(&own.0, &claim, &world(), &mut |_| Ok(())).unwrap();
    let ids = own.0.read(r"Classes\CLSID").unwrap();
    assert_eq!(ids.keys.len(), 1);
    assert!(own.0.read(&format!(r"Classes\{THIS_PC}")).is_none());
    give_back(&own.0, &world()).unwrap();
    assert_eq!(state(&own), Node::default());
}

/// Runs a test for each rival in a process of its own, where the classes of
/// the PC can be other ones.
fn in_a_process_for_each_rival(name: &str, test: impl FnOnce(Rival)) {
    const ALONE: &str = "SABLE_TEST_RIVAL";
    if let Ok(rival) = std::env::var(ALONE) {
        let known = RIVALS.into_iter().find(|r| format!("{r:?}") == rival);
        return test(known.unwrap());
    }
    for_each_rival(|rival| {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--nocapture", "--test-threads=1"])
            .arg(format!("folders::claim::tests::{name}"))
            .env(ALONE, format!("{rival:?}"))
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stdout).into_owned();
        print!("{said}");
        assert!(
            output.status.success() && said.contains("1 passed"),
            "{said}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    })
}
/// Windows, with a test's key for the user's classes. The entries of the PC
/// as a whole are the real ones, copied, and the user's win over them value by
/// value, as they do in `HKEY_CLASSES_ROOT`.
struct Judge {
    root: Root,
    machine: Vec<(String, Node)>,
}
impl Judge {
    fn new(own: &Own) -> Self {
        let mut all: Vec<_> = Class::ALL.iter().map(|class| class.key()).collect();
        all.push("Folder");
        let read = |key: &str| {
            let node = read(HKEY_LOCAL_MACHINE, &format!(r"Software\Classes\{key}"));
            Some((key.to_string(), node?))
        };
        Self {
            root: Root::clone(&own.0),
            machine: all.into_iter().filter_map(read).collect(),
        }
    }
    /// Let Windows look at the classes as they are now.
    fn look(&self) {
        let at = HSTRING::from(self.root.path("Merged"));
        unsafe {
            let _ = RegOverridePredefKey(HKEY_CLASSES_ROOT, None);
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &at);
            let mut key = HKEY::default();
            RegCreateKeyW(HKEY_CURRENT_USER, &at, &mut key)
                .ok()
                .unwrap();
            let user = self.root.read("Classes").unwrap_or_default();
            for (name, node) in self.machine.iter().chain(&user.keys) {
                write_all(key, name, node)
            }
            RegOverridePredefKey(HKEY_CLASSES_ROOT, Some(key))
                .ok()
                .unwrap();
            let _ = RegCloseKey(key);
        }
    }
    /// Who opens this: a command, or the class of code that wins over it.
    fn says(&self, class: &str, verb: &str) -> Option<String> {
        ask_windows(class, verb, ASSOCSTR_DELEGATEEXECUTE)
            .or_else(|| ask_windows(class, verb, ASSOCSTR_COMMAND))
    }
}
fn write_all(key: HKEY, at: &str, node: &Node) {
    for (name, kind, data) in &node.values {
        let (at, name) = (HSTRING::from(at), HSTRING::from(name));
        let (to, size) = (data.as_ptr().cast(), data.len() as u32);
        unsafe { RegSetKeyValueW(key, &at, &name, *kind, Some(to), size) }
            .ok()
            .unwrap()
    }
    let mut made = HKEY::default();
    unsafe {
        RegCreateKeyW(key, &HSTRING::from(at), &mut made)
            .ok()
            .unwrap();
        let _ = RegCloseKey(made);
    }
    for (name, node) in &node.keys {
        write_all(key, &format!(r"{at}\{name}"), node)
    }
}

/// Every way of asking, and who may answer: Sable, the rival, or Windows.
const ASKED: [(Class, &str); 9] = [
    (Class::Folder, ""),
    (Class::Folder, "open"),
    (Class::Folder, "explore"),
    (Class::Drive, ""),
    (Class::Drive, "open"),
    (Class::Drive, "explore"),
    (Class::WinE, "opennewwindow"),
    (Class::ThisPc, ""),
    (Class::Bin, ""),
];
/// After every single write Windows is asked who opens a folder, a drive, This
/// PC, the bin and Win+E, by a double click and by each verb. Somebody always
/// does.
#[test]
fn folders_open_at_every_stop() {
    in_a_process_for_each_rival("folders_open_at_every_stop", |rival| {
        let own = Own::new();
        install(&own, rival, RIVAL);
        let judge = Rc::new(Judge::new(&own));
        let seen: Rc<RefCell<Vec<String>>> = Rc::default();
        let look = {
            let (judge, seen) = (judge.clone(), seen.clone());
            move || {
                judge.look();
                for (class, verb) in ASKED {
                    let said = judge.says(class.name(), verb).unwrap_or_default();
                    let known = said == class.command(EXE)
                        || said == format!("\"{RIVAL}\" \"%1\"")
                        || said == r"C:\Newer\newer.exe"
                        || said == CODE_OF_RIVAL
                        || EXPLORERS.iter().any(|e| said.eq_ignore_ascii_case(e));
                    assert!(
                        known,
                        "{rival:?}: {class:?} {verb:?} is opened by {said:?}\n{:#?}",
                        judge.root.read("Classes")
                    );
                    seen.borrow_mut().push(said)
                }
            }
        };
        let answers = || {
            look();
            let mut seen = seen.borrow_mut();
            let now = seen[seen.len() - ASKED.len()..].to_vec();
            seen.clear();
            now
        };
        let before = answers();
        // What lies beside the classes changes nothing that Windows reads.
        let on = |own: &Own| own.0.after(Some(Box::new(look.clone())));
        on(&own);
        let mut stops = 0;
        let mut step = |work: &dyn Fn() -> Step| {
            own.0.stop(None);
            work().unwrap();
            stops += own.0.log().iter().filter(|at| at.starts_with("C")).count();
            answers()
        };
        let ours: Vec<_> = ASKED.map(|(class, _)| class.command(EXE)).into();
        let (world, claim) = (world(), claim_of(EXE));
        assert_eq!(step(&|| takes(&own.0)), ours);
        assert_eq!(check(ALL, EXE, &ask_windows), Ok(()));
        assert_eq!(still_starts(EXE, &ask_windows), Some(Class::Folder));
        assert_eq!(step(&|| rests(&own.0)), before);
        let again = || resume(&own.0, &claim, &world, &mut |_| Ok(())).map(|_| ());
        assert_eq!(step(&again), ours);
        // The program has moved. Windows starts it where it is now.
        let moved = r"C:\Elsewhere\sable.exe";
        own.0.after(None);
        take(&own.0, &claim_of(moved), &world, &mut |_| Ok(())).unwrap();
        judge.look();
        assert_eq!(check(ALL, moved, &ask_windows), Ok(()));
        takes(&own.0).unwrap();
        on(&own);
        assert_eq!(step(&|| give_back(&own.0, &world)), before);
        assert_eq!(still_starts(EXE, &ask_windows), None);
        assert_eq!(check(ALL, EXE, &ask_windows), Err(Class::Folder));
        // A newer program takes folders from Sable, which then rests and
        // starts again without them.
        step(&|| takes(&own.0));
        newer_takes_folders(&own);
        step(&|| rests(&own.0));
        step(&again);
        // Somebody removes the note, and folders are taken once more.
        own.remove("Sable");
        assert_eq!(step(&|| takes(&own.0)), ours);
        own.remove("Sable");
        step(&|| strip(&own.0, &world, &|_| true));
        own.0.after(None);
        unsafe {
            let _ = RegOverridePredefKey(HKEY_CLASSES_ROOT, None);
        }
        println!("{rival:?}: {stops} stops, and folders open at each of them");
    })
}
/// The file for the day on which Sable is gone, read by Windows' own tool.
/// The rival it was taken from is gone as well by then.
#[test]
fn the_file_gives_folders_back_without_sable() {
    in_a_process_for_each_rival("the_file_gives_folders_back_without_sable", |rival| {
        let own = Own::new();
        install(&own, rival, r"C:\gone\rival.exe");
        let mut text = String::new();
        let mut keep = |file: &str| {
            text = file.into();
            Ok(())
        };
        take(&own.0, &claim_of(EXE), &world(), &mut keep).unwrap();
        // This run may not touch the real ones, however it goes.
        assert!(!text.contains(r"Software\Classes") && text.contains(r"Software\SableTest\"));
        let id = windows::core::GUID::new().unwrap().to_u128();
        let file = std::env::temp_dir().join(format!("sable-folders-{id:x}.reg"));
        std::fs::write(&file, reg_file(&text)).unwrap();
        let imported = std::process::Command::new("reg")
            .arg("import")
            .arg(&file)
            .output()
            .unwrap();
        std::fs::remove_file(&file).unwrap();
        assert!(imported.status.success(), "{imported:?}");
        assert_eq!(standing(&own), Standing::Off);
        let judge = Judge::new(&own);
        judge.look();
        for (class, verb) in ASKED {
            let said = judge.says(class.name(), verb).unwrap_or_default();
            let windows = EXPLORERS.iter().any(|e| said.eq_ignore_ascii_case(e));
            assert!(windows, "{rival:?}: {class:?} {verb:?}: {said}");
        }
        unsafe {
            let _ = RegOverridePredefKey(HKEY_CLASSES_ROOT, None);
        }
    })
}
#[test]
fn the_file_for_the_real_classes_names_them() {
    let kept = Kept {
        exe: EXE.into(),
        copy: "1-1".into(),
        lost: vec![],
        whole: true,
        held: true,
        leaving: false,
        made: vec![],
        slots: spots(&[Class::Folder])
            .into_iter()
            .map(|(class, spot)| Slot {
                was: None,
                ours: ours(class, &spot, EXE),
                spot,
            })
            .collect(),
    };
    assert_eq!(
        way_back(&Root::real(), &kept).replace("\r\n", "\n"),
        r"Windows Registry Editor Version 5.00

[HKEY_CURRENT_USER\Software\Classes\Directory\shell]
@=-

[-HKEY_CURRENT_USER\Software\Classes\Directory\shell\explore]

[-HKEY_CURRENT_USER\Software\Classes\Directory\shell\open]

[-HKEY_CURRENT_USER\Software\Sable\Before]

[-HKEY_CURRENT_USER\Software\Sable\Resting]
"
    );
    assert_eq!(&reg_file("Wi")[..], [0xff, 0xfe, b'W', 0, b'i', 0]);
}
/// Setup looks at each of them once more, in a script that knows nothing of
/// this file.
#[test]
fn setup_looks_at_every_verb_that_is_written() {
    let script = include_str!("../../../../../scripts/folders.iss");
    let list = script.split_once("function FolderVerb").unwrap().1;
    let list = list.split_once("else").unwrap().0;
    let count = Class::ALL.iter().map(|class| {
        let one = |verb: &&str| {
            let (shell, other) = (
                format!("Shell := '{}'", class.key()),
                format!("Verb := '{verb}'"),
            );
            let named = |line: &str| line.contains(&shell);
            // `open` is what the script begins with.
            list.lines().any(|line| {
                named(line) && line.contains(&other)
                    || named(line) && *verb == "open" && !line.contains("Verb :=")
            })
        };
        assert!(class.verbs().iter().all(one), "{class:?}");
        class.verbs().len()
    });
    assert_eq!(list.matches("Shell := '").count(), count.sum::<usize>());
}
/// What this PC says of programs that are there, and of some that are not.
#[test]
fn a_program_is_alive_when_it_and_its_code_are_there() {
    let world = World::real();
    let alive = |node: &Node| world.answers(r"Directory\shell\nobody has this", node);
    let coded = |id: &str| {
        let command = Node::default()
            .with(string("", r"C:\Windows\explorer.exe"))
            .with(string(CODE, id));
        Node::default().holding("command", command)
    };
    assert!(alive(&command("explorer.exe \"%1\"")));
    assert!(alive(&command(r#""C:\Windows\explorer.exe" "%1""#)));
    assert!(!alive(&command(r#""C:\gone\rival.exe" "%1""#)));
    assert!(!alive(&command("no-such-program-at-all.exe %1")));
    let expand = |line: &str| {
        let line = (String::new(), REG_EXPAND_SZ.0, string("", line).2);
        Node::default().holding("command", Node::default().with(line))
    };
    assert!(alive(&expand(r"%WINDIR%\explorer.exe %1")));
    assert!(!alive(&expand(r"%WINDIR%\gone.exe %1")));
    // Windows' own is there. The program beside this other one is, too, and
    // Windows would still open nothing.
    assert!(alive(&coded(EXPLORERS[0])));
    assert!(!alive(&coded("{aaaaaaaa-0000-0000-0000-00000000000a}")));
    assert!(!alive(&Node::default()));
    assert!(world.answers(r"Folder\shell\open", &Node::default()));
}
/// Prover C: a rival is removed while Sable has folders, and its uninstaller
/// clears more or less of what is Sable's by then. Windows is asked who opens
/// folders until Sable's next start, and after it.
#[test]
fn proof_c_a_rival_leaves_while_sable_has_folders() {
    in_a_process_for_each_rival("proof_c_a_rival_leaves_while_sable_has_folders", |rival| {
        if rival != Rival::Plain {
            return;
        }
        type Clears = fn(&Own);
        let mut nobody = vec![];
        // Where only the verb goes, a double click still means `open` there.
        let ways: [(&str, Clears); 8] = [
            ("the verb of the bin", |own| {
                own.remove(&format!(r"Classes\{}\shell\open", Class::Bin.key()))
            }),
            ("the command of the bin", |own| {
                own.remove(&format!(r"Classes\{}\shell\open\command", Class::Bin.key()))
            }),
            ("the verb of This PC", |own| {
                own.remove(&format!(r"Classes\{}\shell\open", Class::ThisPc.key()))
            }),
            ("the command of open", |own| {
                own.remove(r"Classes\Directory\shell\open\command")
            }),
            ("the verb open", |own| {
                own.remove(r"Classes\Directory\shell\open")
            }),
            ("both verbs", |own| {
                own.remove(r"Classes\Directory\shell\open");
                own.remove(r"Classes\Directory\shell\explore")
            }),
            ("the shell key", |own| {
                own.remove(r"Classes\Directory\shell")
            }),
            ("the command of Win+E", |own| {
                own.remove(&format!(
                    r"Classes\{}\shell\opennewwindow\command",
                    Class::WinE.key()
                ))
            }),
        ];
        for (what, clears) in ways {
            let own = Own::new();
            install(&own, rival, RIVAL);
            let judge = Judge::new(&own);
            takes(&own.0).unwrap();
            let mut sable = Some(Running::start(&own));
            clears(&own);
            // A Sable that runs has heard it, and the next start does the rest.
            within("nobody is left", || !starts_nothing(&own.0, &world()));
            for (when, mended) in [("until the next start", false), ("after it", true)] {
                if mended {
                    assert!(!sable.take().unwrap().ends());
                    mend(&own.0, &world()).unwrap()
                }
                judge.look();
                let said: Vec<_> = ASKED
                    .iter()
                    .filter(|(class, _)| *class != Class::Drive)
                    .map(|(class, verb)| {
                        let said = judge.says(class.name(), verb).unwrap_or("NOBODY".into());
                        if said == "NOBODY" {
                            nobody.push(format!("{what}, {when}: {class:?} {verb:?}"))
                        }
                        format!("{class:?} {verb:?}: {said}")
                    })
                    .collect();
                println!("{what}, {when}: {said:#?}");
                if mended {
                    assert_eq!(check(ALL, EXE, &ask_windows), Ok(()), "{what}");
                }
            }
            unsafe {
                let _ = RegOverridePredefKey(HKEY_CLASSES_ROOT, None);
            }
        }
        assert!(nobody.is_empty(), "nobody opens it: {nobody:#?}");
    })
}
/// Prover C: a newer program takes folders by a class of code, and leaves the
/// command that Sable has put beside it. Then Sable is closed.
#[test]
fn proof_c_a_newer_program_by_code_keeps_folders_when_sable_closes() {
    let own = Own::new();
    takes(&own.0).unwrap();
    let at = r"Classes\Directory\shell\open\command";
    own.put(at, &Node::default().with(string(CODE, CODE_OF_RIVAL)));
    let code = || own.0.read(at)?.text(CODE);
    rests(&own.0).unwrap();
    assert_eq!(code().as_deref(), Some(CODE_OF_RIVAL), "after the rest");
    // What `Work::leaves_nothing` does next, each time Sable is closed.
    strip(&own.0, &world(), &|exe| exe == Path::new(EXE)).unwrap();
    assert_eq!(code().as_deref(), Some(CODE_OF_RIVAL), "after what follows");
}

/// Until something is so. Nothing here waits for a time to pass.
fn within(what: &str, so: impl Fn() -> bool) {
    let from = Instant::now();
    while !so() {
        assert!(from.elapsed() < Duration::from_secs(10), "{what}");
        std::thread::sleep(Duration::from_millis(5))
    }
}
/// The part of a running Sable that hears of a change, with a pen of its own
/// in place of a process of its own.
struct Running {
    end: crate::pipe::End,
    looks: Arc<AtomicUsize>,
    repairs: Arc<AtomicUsize>,
    /// Windows lets nothing be written, as often as this.
    refuses: Arc<AtomicUsize>,
    thread: std::thread::JoinHandle<keys::Over>,
}
const TRIES: usize = 3;
const REFUSED: Duration = Duration::from_millis(700);
impl Running {
    fn start(own: &Own) -> Self {
        let end = crate::pipe::End::new().unwrap();
        let (looks, repairs) = <(Arc<AtomicUsize>, Arc<AtomicUsize>)>::default();
        let (ends, looked, repaired) = (end.clone(), looks.clone(), repairs.clone());
        let refuses = Arc::new(AtomicUsize::new(0));
        let refused = refuses.clone();
        let root = Root::clone(&own.0);
        let thread = std::thread::spawn(move || {
            let pace = keys::Pace {
                quiet: Duration::from_millis(250),
                longest: Duration::from_secs(5),
                tries: (TRIES, Duration::from_secs(600)),
                refused: REFUSED,
            };
            let dead = || {
                looked.fetch_add(1, SeqCst);
                dead_verbs(&root, &world())
            };
            let repair = || {
                let left = refused.load(SeqCst);
                if left > 0 {
                    refused.store(left - 1, SeqCst);
                    return false;
                }
                mend(&root.pen().unwrap(), &world()).unwrap();
                repaired.fetch_add(1, SeqCst);
                true
            };
            keys::listen(&root, &ends, &pace, dead, repair)
        });
        let own = Self {
            end,
            looks,
            repairs,
            refuses,
            thread,
        };
        own.has_looked(0);
        own
    }
    fn looks(&self) -> usize {
        self.looks.load(SeqCst)
    }
    fn repairs(&self) -> usize {
        self.repairs.load(SeqCst)
    }
    /// It has heard of something since it had looked so often, and has made up
    /// its mind.
    fn has_looked(&self, before: usize) {
        within("it hears of a change", || self.looks() > before)
    }
    /// Whether it had given up.
    fn ends(self) -> bool {
        self.over() != keys::Over::Told
    }
    fn over(self) -> keys::Over {
        self.end.end();
        self.thread.join().unwrap()
    }
}
/// A program that has folders keeps them, and what Sable writes by itself is
/// nothing to put right.
#[test]
fn a_running_sable_takes_nothing_from_a_program_that_works() {
    for rival in RIVALS {
        let own = Own::new();
        install(&own, Rival::Plain, RIVAL);
        takes(&own.0).unwrap();
        let sable = Running::start(&own);
        let step = |what: &str, does: &dyn Fn()| {
            let before = (sable.looks(), state(&own));
            does();
            let left = state(&own);
            if left != before.1 {
                sable.has_looked(before.0)
            }
            assert_eq!(sable.repairs(), 0, "{rival:?}: {what}");
            assert_eq!(state(&own), left, "{rival:?}: {what}");
        };
        step("it is put right with nothing missing", &|| {
            mend(&own.0, &world()).unwrap()
        });
        step("the pause at quitting", &|| rests(&own.0).unwrap());
        step("an uninstaller in that pause", &|| {
            own.remove(r"Classes\Directory\shell\open\command")
        });
        step("it is taken again", &|| takes(&own.0).unwrap());
        // The whole verb is gone: Windows itself answers for it.
        step("a verb that is gone", &|| {
            own.remove(r"Classes\Directory\shell\explore")
        });
        step("it is taken once more", &|| takes(&own.0).unwrap());
        if !matches!(rival, Rival::None | Rival::Husk) {
            step("a newer program", &|| {
                own.remove(r"Classes\Directory");
                own.remove(r"Classes\Drive");
                install(&own, rival, r"C:\Newer\newer.exe")
            });
        }
        step("it is given back", &|| give_back(&own.0, &world()).unwrap());
        assert!(!sable.ends());
    }
}
/// It waits until the uninstaller is done, and at rest it does not even look.
#[test]
fn a_running_sable_waits_until_an_uninstaller_is_quiet() {
    let own = Own::new();
    takes(&own.0).unwrap();
    // This one had taken folders after Sable, with an icon of its own.
    let icon = Node::default().with(string("Icon", RIVAL));
    let line = format!("\"{RIVAL}\" \"%1\"");
    let theirs = icon.holding("command", Node::default().with(string("", &line)));
    own.put(r"Classes\Directory\shell\open", &theirs);
    let sable = Running::start(&own);
    assert_eq!(sable.repairs(), 0);
    let looks = sable.looks();
    std::thread::sleep(Duration::from_millis(800));
    assert_eq!(sable.looks(), looks, "nobody has written, and it looks");
    own.remove(r"Classes\Directory\shell\open\command");
    for i in 0..12 {
        own.put(
            r"Classes\Drive\shell\Rival",
            &Node::default().with(number("n", i)),
        );
        std::thread::sleep(Duration::from_millis(40));
        // On a PC that is busy this thread may have slept for longer.
        if sable.repairs() > 0 {
            println!("not quiet for long enough at {i}: this says nothing");
            break;
        }
    }
    own.remove(r"Classes\Drive\shell\Rival");
    within("it is put right", || sable.repairs() == 1);
    assert_eq!(check(ALL, EXE, &|c, v, w| written(&own.0, c, v, w)), Ok(()));
    // A class that goes as a whole is heard of too when it comes back.
    let looks = sable.looks();
    own.remove(r"Classes\Directory");
    sable.has_looked(looks);
    assert_eq!(sable.repairs(), 1, "Windows itself answers");
    own.put(r"Classes\Directory\shell\open", &Node::default());
    within("it is put right again", || sable.repairs() == 2);
    assert_eq!(check(ALL, EXE, &|c, v, w| written(&own.0, c, v, w)), Ok(()));
    assert!(!sable.ends());
}
/// Some tries, and then it is left as that program wants it.
#[test]
fn a_running_sable_does_not_fight() {
    let own = Own::new();
    takes(&own.0).unwrap();
    let sable = Running::start(&own);
    let at = r"Classes\Directory\shell\open\command";
    for n in 1..=TRIES {
        own.remove(at);
        within("it is put right", || sable.repairs() == n);
        within("all of it", || own.0.has(at));
    }
    own.remove(at);
    within("it gives up", || sable.thread.is_finished());
    assert_eq!(sable.repairs(), TRIES);
    assert!(!own.0.has(at));
    assert_eq!(sable.over(), keys::Over::Undone);
}
/// Windows refuses the write. That is nobody's doing, and it is not asked
/// again at once.
#[test]
fn a_running_sable_that_may_not_write_blames_nobody() {
    let own = Own::new();
    takes(&own.0).unwrap();
    let at = r"Classes\Directory\shell\open\command";
    // Not for a moment only.
    let sable = Running::start(&own);
    sable.refuses.store(usize::MAX, SeqCst);
    let from = Instant::now();
    own.remove(at);
    within("it gives up", || sable.thread.is_finished());
    // Never less, however busy the PC is.
    assert!(from.elapsed() >= REFUSED * 3, "all tries were gone at once");
    assert_eq!(sable.over(), keys::Over::Refused);
    // For a moment: then it is put right, and that was no fight.
    let sable = Running::start(&own);
    // Not once the key is there: what comes after that is written still.
    within("it is put right", || sable.repairs() == 1);
    for n in 2..=TRIES {
        sable.refuses.store(TRIES - 1, SeqCst);
        own.remove(at);
        within("it is put right again", || sable.repairs() == n);
    }
    assert_eq!(sable.over(), keys::Over::Told);
}
/// Prover C: one verb starts nothing, and a program that works has another one.
/// Putting the first right leaves the other alone.
#[test]
fn proof_c_a_repair_beside_a_program_that_works() {
    let own = Own::new();
    takes(&own.0).unwrap();
    let sable = Running::start(&own);
    let newer = format!("\"{RIVAL}\" \"%1\"");
    let at = r"Classes\Directory\shell\open\command";
    own.put(at, &Node::default().with(string("", &newer)));
    own.remove(r"Classes\Drive\shell\open\command");
    within("it is put right", || sable.repairs() == 1);
    assert!(own.0.has(r"Classes\Drive\shell\open\command"));
    let has = own.0.read(at).and_then(|node| node.text(""));
    assert_eq!(has.as_deref(), Some(&newer[..]));
    assert!(!sable.ends());
}
/// Prover C: one uninstaller that rests between the classes it clears uses up
/// all the tries, and the last of them stays dead.
#[test]
fn proof_c_a_slow_uninstaller_is_no_fight() {
    let own = Own::new();
    takes(&own.0).unwrap();
    let sable = Running::start(&own);
    for (n, at) in [
        r"Classes\Directory\shell\open\command",
        r"Classes\Directory\shell\explore\command",
        r"Classes\Drive\shell\open\command",
        r"Classes\Drive\shell\explore\command",
    ]
    .into_iter()
    .enumerate()
    {
        own.remove(at);
        within("it is put right or given up", || {
            sable.repairs() == n + 1 || sable.thread.is_finished()
        });
    }
    assert!(!sable.ends(), "it gave up on one uninstaller");
}
