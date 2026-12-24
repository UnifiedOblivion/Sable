//! `sable.exe --open <folder>`: what Windows starts for every folder while
//! Sable has taken them over.
//!
//! It passes the folder on to the Sable that runs and ends. Whatever goes
//! wrong on the way, a folder is open at the end: this is all there is
//! between a double click and a PC on which no folder opens.
use super::{
    ask::{asked, read_command_line, Ask, Explorers, Place},
    serve::{ask_running, name, Errand, Told, LIMIT, RETURNS},
    show,
};
use platform_win::{folders::Leaves, pipe::elevated};
use std::{
    ffi::{OsStr, OsString},
    time::Instant,
};

/// Whom this process can turn to.
struct Ways<'a> {
    running: &'a dyn Fn(&Ask) -> Told,
    /// Files by itself. Not for an administrator's program, whose windows no
    /// other could drop a file on.
    alone: Option<&'a dyn Fn(&Ask) -> bool>,
    explorer: &'a dyn Fn(Leaves) -> bool,
}
pub fn run() -> i32 {
    // One number for all of it. A Sable can end after its window has come
    // and before it has said so, and Files alone must then not open another.
    let number = Errand::within(LIMIT).number;
    let running = running(name(), number);
    let alone = |ask: &Ask| {
        // A Sable that was ended may have left a window of Explorer's hidden.
        platform_win::folders::recover();
        show::show_alone(ask, number)
    };
    let ways = Ways {
        running: &running,
        alone: (!elevated()).then_some(&alone),
        explorer: &show::leave,
    };
    i32::from(!open(&command_line(), &ways))
}
/// The Sable that answers to this name. Its second begins when it is asked,
/// and not before: the disk may have taken longer to say what is there.
fn running(name: Option<String>, number: u128) -> impl Fn(&Ask) -> Told {
    move |ask| {
        let heard = Instant::now() + LIMIT;
        let errand = Errand {
            number,
            by: heard - RETURNS,
        };
        let ask = |name| ask_running(name, ask, errand, heard);
        name.as_deref().map_or(Told::Nobody, ask)
    }
}
/// All of it, as Windows wrote it.
pub fn command_line() -> OsString {
    use std::os::windows::ffi::OsStringExt;
    unsafe {
        let line = windows::Win32::System::Environment::GetCommandLineW();
        OsString::from_wide(line.as_wide())
    }
}
fn open(line: &OsStr, ways: &Ways) -> bool {
    let ask = match read_command_line(line) {
        Ok(ask) => ask,
        Err(Explorers::Known(ask)) => return to_explorer(&ask, ways.explorer),
        Err(Explorers::Text) => {
            let text = asked(line);
            return (ways.explorer)(Leaves::Text(&text.to_string_lossy()));
        }
    };
    let shown = match (ways.running)(&ask) {
        Told::Shown(_) => true,
        Told::No => false,
        Told::Nobody => ways.alone.is_some_and(|alone| alone(&ask)),
    };
    shown || to_explorer(&ask, ways.explorer)
}
fn to_explorer(ask: &Ask, explorer: &dyn Fn(Leaves) -> bool) -> bool {
    match ask {
        Ask::Folder(folder) => explorer(Leaves::Folder(folder)),
        Ask::Select { folder, names } => match names.first() {
            Some(name) => explorer(Leaves::File(&folder.join(name))),
            None => explorer(Leaves::Folder(folder)),
        },
        Ask::Place(Place::ThisPc) => explorer(Leaves::Text(super::ask::THIS_PC)),
        Ask::Place(Place::Bin) => explorer(Leaves::Text(super::ask::BIN)),
        Ask::Home => explorer(Leaves::Home),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, path::Path};

    /// Who was turned to for a line of Windows', in order, and whether
    /// something was open at the end.
    fn went(what: &str, told: Told, alone: Option<bool>) -> (Vec<String>, bool) {
        let went = RefCell::new(vec![]);
        let line = format!(r#""C:\Sable\sable.exe" --open "{what}""#);
        let files = |_: &Ask| {
            went.borrow_mut().push("alone".into());
            alone == Some(true)
        };
        let ways = Ways {
            running: &|_| {
                went.borrow_mut().push("running".into());
                told
            },
            alone: alone.is_some().then_some(&files),
            explorer: &|leaves| {
                went.borrow_mut().push(format!("{leaves:?}"));
                true
            },
        };
        let open = open(line.as_ref(), &ways);
        (went.into_inner(), open)
    }
    #[test]
    fn a_folder_is_open_at_the_end_in_every_case() {
        let explorer = r#"Folder("C:\\Gone\\Plans")"#;
        for (told, alone, way) in [
            (Told::Shown(7), Some(true), &["running"][..]),
            // Sable cannot, or hangs.
            (Told::No, Some(true), &["running", explorer]),
            // No Sable runs.
            (Told::Nobody, Some(true), &["running", "alone"]),
            (Told::Nobody, Some(false), &["running", "alone", explorer]),
            // An administrator's program asks, and no Sable runs.
            (Told::Nobody, None, &["running", explorer]),
        ] {
            let (went, open) = went(r"C:\Gone\Plans", told, alone);
            assert_eq!(went, way, "{told:?} {alone:?}");
            assert!(open);
        }
    }
    /// A disk that has to start turning says for seconds nothing of what is on
    /// it. The Sable that runs has its whole second after that.
    #[test]
    fn a_disk_that_sleeps_takes_no_time_from_sable() {
        let id = platform_win::agents::unique().unwrap();
        let name = platform_win::pipe::name("test", &std::env::temp_dir().join(id));
        let show: super::super::serve::Show = std::sync::Arc::new(|_, _| Some(7));
        let _serving = super::super::serve::Serving::start(name.clone(), show).unwrap();
        while running(Some(name.clone()), 1)(&Ask::Home) == Told::Nobody {
            std::thread::sleep(std::time::Duration::from_millis(1))
        }
        let running = running(Some(name), 2);
        std::thread::sleep(LIMIT + LIMIT / 5);
        assert_eq!(running(&Ask::Folder(r"C:\Plans".into())), Told::Shown(7));
    }
    /// It is decided here, and no Sable is asked first.
    #[test]
    fn what_only_explorer_has_goes_there_at_once() {
        for what in [
            "shell:Fonts",
            r"\\nas",
            "::{26EE0668-A00A-44D7-9371-BEB064C98683}",
        ] {
            let (went, open) = went(what, Told::Shown(7), Some(true));
            assert_eq!(went, [format!("Text({what:?})")]);
            assert!(open);
        }
    }
    /// A path stays one, so that Explorer opens that and nothing else. The
    /// drive is on the list of every test.
    #[test]
    fn what_sable_leaves_alone_opens_in_explorer() {
        for (what, is) in [
            (r"D:\", Leaves::Folder(Path::new(r"D:\"))),
            (r"d:\Work", Leaves::Folder(Path::new(r"d:\Work"))),
            (
                r"/select,D:\Work\a.txt",
                Leaves::File(Path::new(r"D:\Work\a.txt")),
            ),
        ] {
            let (went, open) = went(what, Told::Shown(7), Some(true));
            assert_eq!(went, [format!("{is:?}")]);
            assert!(open);
        }
    }
    #[test]
    fn explorer_gets_what_was_asked_for() {
        for (ask, is) in [
            (Ask::Home, "Home".to_string()),
            (
                Ask::Place(Place::Bin),
                r#"Text("::{645FF040-5081-101B-9F08-00AA002F954E}")"#.into(),
            ),
            (
                Ask::Place(Place::ThisPc),
                r#"Text("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}")"#.into(),
            ),
            (
                Ask::Select {
                    folder: r"C:\a".into(),
                    names: vec!["b.txt".into(), "c.txt".into()],
                },
                r#"File("C:\\a\\b.txt")"#.into(),
            ),
        ] {
            let went = RefCell::new(String::new());
            let to = |leaves: Leaves| {
                *went.borrow_mut() = format!("{leaves:?}");
                true
            };
            assert!(to_explorer(&ask, &to));
            assert_eq!(*went.borrow(), is);
        }
    }
}
