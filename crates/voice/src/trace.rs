//! How long Ask takes, stage by stage, in a file of this PC. Written by a
//! debug build and by `sable.exe --ask-trace`, and by nothing else.
//!
//! A line holds names of stages and milliseconds since the words ended. A
//! stage is one of a closed list, so no word that was said, no name of an app
//! and no answer can get into it.
use std::{
    cell::RefCell,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Instant,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    /// The words are there as text.
    Heard,
    /// It is known what they ask for, or that a model has to say.
    Understood,
    /// The host has been given an act, and has told what came of it.
    Act,
    Acted,
    /// The answer is on its way to the Notch.
    Told,
}

/// At this size the file starts over.
const MOST: u64 = 64 * 1024;
static TO: OnceLock<PathBuf> = OnceLock::new();
/// When the words ended, and each stage with its milliseconds since then.
type Stages = (Instant, Vec<(Stage, u128)>);
thread_local! {
    static TURN: RefCell<Option<Stages>> = const { RefCell::new(None) };
}

/// Write to this file from now on. Only `main` says so, never a test.
pub fn to(file: PathBuf) {
    let _ = TO.set(file);
}

/// One turn, on the thread that carries it. Its line is written when it ends,
/// however it ends.
pub(crate) struct Turn(());
pub(crate) fn turn(words_end: Instant) -> Option<Turn> {
    TO.get()?;
    TURN.set(Some((words_end, vec![])));
    Some(Turn(()))
}
pub(crate) fn mark(stage: Stage) {
    TURN.with_borrow_mut(|turn| {
        if let Some((from, stages)) = turn {
            stages.push((stage, from.elapsed().as_millis()))
        }
    })
}
impl Drop for Turn {
    fn drop(&mut self) {
        if let (Some(file), Some((_, stages))) = (TO.get(), TURN.take()) {
            // A trace that cannot be written is no reason to say anything.
            let _ = write(file, &stages);
        }
    }
}
fn write(file: &Path, stages: &[(Stage, u128)]) -> std::io::Result<()> {
    let full = fs::metadata(file).is_ok_and(|m| m.len() > MOST);
    let mut out = OpenOptions::new()
        .create(true)
        .write(true)
        .append(!full)
        .truncate(full)
        .open(file)?;
    let line: Vec<_> = stages.iter().map(|(s, ms)| format!("{s:?} {ms}")).collect();
    writeln!(out, "{}", line.join("\t"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_stages_and_milliseconds_and_the_file_stays_small() {
        // Nobody has asked for one, so none is kept.
        assert!(turn(Instant::now()).is_none());
        mark(Stage::Heard);
        assert!(TURN.with_borrow(Option::is_none));

        let file = std::env::temp_dir().join(format!("sable-trace-{}", std::process::id()));
        let line = [(Stage::Heard, 0), (Stage::Act, 12), (Stage::Acted, 95)];
        write(&file, &line).unwrap();
        write(&file, &line[..1]).unwrap();
        let text = fs::read_to_string(&file).unwrap();
        assert_eq!(text, "Heard 0\tAct 12\tActed 95\nHeard 0\n");
        fs::write(&file, vec![b'x'; MOST as usize + 1]).unwrap();
        write(&file, &line[..1]).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "Heard 0\n");
        fs::remove_file(&file).unwrap();
    }
}
