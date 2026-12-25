//! Every word about a job, for the windows of Files and for the Notch alike.
use super::*;
use ::files::words::{counted, items, size};

pub const UNDO: &str = "Undo";
pub const REDO: &str = "Redo";
pub const CANCEL: &str = "Cancel";
pub const AGAIN: &str = "Try again";
/// For every file of a list.
pub const AGAIN_ALL: &str = "Try all again";
/// Beside a line that waits for an answer.
pub const DECIDE: &str = "Decide";
/// While a step back was asked for, and something newer is not done yet.
pub const BUSY: &str = "This can be undone once it is finished, or cancel it first";
pub const NO_UNDO: &str = "There is nothing to undo";
pub const NO_REDO: &str = "There is nothing to redo";
/// Lists what was not done, and puts away what was read.
pub const SEE: &str = "Show";
pub const CLOSE: &str = "Close";
/// What a folder is called until somebody says otherwise.
pub const NEW_FOLDER: &str = "New folder";
/// What the sheet about the bin has as a name.
pub const BIN: &str = "Recycle Bin";
/// So many others wait to be read or answered. It shows the next of them.
pub fn more(n: usize) -> String {
    format!("{} more", counted(n))
}
/// Leads to the job that is in the way of this one.
pub const OTHER: &str = "Show that job";
/// Nobody goes on with a job that has begun.
const ALONE: &str = "Sable can’t go on with this just now. It is not lost";
/// The list of drives that are never changed was damaged.
pub const DRIVES: &str =
    "Sable can’t read which drives are never to be changed, so it changes nothing";
/// Beside that line, and over the sheet it opens.
pub const CHOOSE: &str = "Choose drives";
pub const WHICH: &str = "Which drives may Sable change?";
pub const MAY: &str = "May be changed";
pub const NEVER: &str = "Never change it";
/// One of the drives that were chosen went away before it was read.
pub const NO_DRIVE: &str = "A drive could not be read. Connect it and choose again";
/// Files that a damaged record still named: over their list, and beside each.
pub fn lost(n: usize) -> String {
    format!(
        "Sable’s record of a change was damaged. Look at {}",
        items(n)
    )
}
pub const LOST: &str = "It was being changed. See if it is as you want it";
pub const LOST_RECORD: &str = "This is the record itself. Nobody can say which changes were open";
/// Changes that were begun by another version of Sable and may not be done.
pub fn strange(n: usize) -> String {
    match n {
        1 => {
            "A change was begun by another version of Sable. Only that version can finish it".into()
        }
        n => format!(
            "{} changes were begun by another version of Sable. Only that version can finish them",
            counted(n)
        ),
    }
}
/// Leads to where a file is.
pub const WHERE: &str = "Show in its folder";
/// Leads to files that a step back could not bring out of the bin.
pub const IN_BIN: &str = "Show in the Recycle Bin";
/// Brings the program to the front that has a file open.
pub fn go_to(program: &str) -> String {
    plain(format!("Go to {program}"))
}
pub fn no_window(program: &str) -> String {
    plain(format!("{program} has no window to go to"))
}

/// What a file is called that is made of a picture or a text, until somebody
/// says otherwise.
pub const PICTURE: &str = "Picture";
pub const TEXT: &str = "Text";
/// Another program did not let go of the clipboard.
pub const NOT_COPIED: &str = "Nothing was copied. Another program is using the clipboard";
/// What follows the name of a file in that of a shortcut to it.
pub const SHORTCUT: &str = " - Shortcut.lnk";
/// While many of them are written.
pub const LINKS: &str = "Making shortcuts";
/// It was emptied since the menu was opened.
pub const NOTHING: &str = "There is nothing to paste";
/// While another program is asked for files, and while they come.
pub fn takes(who: Option<&str>, comes: bool) -> String {
    let who = who.unwrap_or("the other program");
    match comes {
        true => format!("Receiving files from {who}"),
        false => format!("Waiting for {who}"),
    }
}
/// How much of them is here. `all` is nought where the program has not said.
pub fn so_much(got: u64, all: u64) -> String {
    let mut text = String::new();
    size(got, &mut text);
    if all > 0 {
        text.push_str(" of ");
        size(all.max(got), &mut text)
    }
    text
}
pub fn broke(who: Option<&str>) -> String {
    let who = who.unwrap_or("The other program");
    format!("{who} stopped in the middle, so nothing was copied. Try again there")
}
pub fn bad_name(who: Option<&str>, name: &str) -> String {
    let who = who.unwrap_or("The other program");
    plain(format!(
        "Nothing was copied. {who} calls a file “{name}”, which no folder can take"
    ))
}

/// A line with nothing in it that turns its letters round: a name comes from
/// whoever made the file.
pub fn plain(text: String) -> String {
    ::files::told(text.into()).0.into_owned()
}
/// The name of a file as a person knows it. Not every name is text, and the
/// top of a drive has none.
pub fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    plain(name.to_string_lossy().into_owned())
}
/// One file by its name, and several by their number.
fn what(about: &About) -> String {
    match about.count {
        0 if about.first.as_os_str().is_empty() => "files".into(),
        0 | 1 => format!("“{}”", name(&about.first)),
        n => items(n),
    }
}
/// What it does, in the middle of doing it.
pub fn doing(job: &Job) -> String {
    does(job.kind, &job.about)
}
/// What the job does that Windows is at work for before this one. Its names
/// are cut in the middle, for this stands beside another line.
pub fn behind(other: &Job) -> String {
    const LONG: usize = 24;
    let short = |path: &Path| {
        let name: Vec<char> = name(path).chars().collect();
        let cut = name.len() > LONG;
        let (from, to) = name.split_at(if cut { LONG / 2 } else { name.len() });
        let to = &to[to.len().saturating_sub(LONG / 2 - 1)..];
        let mark = if cut { "…" } else { "" };
        PathBuf::from(from.iter().collect::<String>() + mark + &to.iter().collect::<String>())
    };
    let about = About {
        first: short(&other.about.first),
        to: other.about.to.as_deref().map(short),
        ..other.about.clone()
    };
    format!(
        "Waiting for Windows to finish: {}",
        does(other.kind, &about)
    )
}
fn does(kind: Option<Kind>, about: &About) -> String {
    let what = what(about);
    let to = about.to.as_deref().map(name);
    let to = to.map_or_else(String::new, |to| format!(" to {to}"));
    match kind {
        Some(Kind::Copy) => format!("Copying {what}{to}"),
        Some(Kind::Move) => format!("Moving {what}{to}"),
        Some(Kind::Rename) => format!("Renaming {what}"),
        Some(Kind::NewFolder) => "Making a folder".into(),
        Some(Kind::Recycle) => format!("Moving {what} to the Recycle Bin"),
        Some(Kind::Delete) => format!("Deleting {what}"),
        Some(Kind::Restore) => format!("Restoring {what}"),
        Some(Kind::EmptyBin) => "Emptying the Recycle Bin".into(),
        Some(Kind::Undo) => "Undoing the last change".into(),
        Some(Kind::Redo) => "Doing the last change again".into(),
        None => "Changing files".into(),
    }
}
/// How long something still takes. Never to the second, for nobody knows that.
pub fn left(seconds: f64) -> String {
    let minutes = (seconds / 60.).round() as u64;
    match seconds {
        s if s < 10. => "a few seconds left".into(),
        s if s < 55. => format!("{} seconds left", (s / 10.).ceil() as u64 * 10),
        _ if minutes < 2 => "1 minute left".into(),
        _ if minutes < 90 => format!("{minutes} minutes left"),
        _ => format!("{} hours left", (minutes + 30) / 60),
    }
}
/// How far it is, how fast and how long, or why it does not go on.
pub fn how_far(job: &Job, now: f64) -> String {
    let far = match &job.state {
        _ if job.stopping && !job.is_over() => return "Stopping".into(),
        State::Looks => return "Looking at the files".into(),
        State::Waits => return "Waiting for another job with the same files".into(),
        State::WaitsForWindows(_) => return "Waiting for Windows to finish another job".into(),
        State::Leaves => return "Stops here, and goes on when Sable is back".into(),
        State::Alone => return ALONE.into(),
        State::Asks(all) => return waits(all),
        State::Halted(why) => return trouble(why),
        State::Over(_) => return over(job),
        State::Works(far) => far,
    };
    let mut parts = vec![];
    if far.checking {
        parts.push("Checking".into())
    }
    if let Some(share) = job.share() {
        // A hundred is said when it is so.
        parts.push(format!("{}%", ((share * 100.) as u32).min(99)))
    }
    if let Some(speed) = job.speed(now) {
        let mut text = String::new();
        size(speed as u64, &mut text);
        parts.push(format!("{text}/s"))
    }
    if let Some(seconds) = job.left(now) {
        parts.push(left(seconds))
    }
    parts.join(", ")
}
/// That a job waits for an answer. About the bin there is one for all of it.
pub fn waits(all: &[Question]) -> String {
    match all {
        [one] if matches!(one.clash, Clash::EmptyBin(..) | Clash::Asks(_)) => question(one),
        _ => questions(all.len()),
    }
}
fn questions(n: usize) -> String {
    match n {
        1 => "1 file needs an answer".into(),
        n => format!("{} files need an answer", counted(n)),
    }
}
/// That a job was refused as a whole. A step back also says which file is
/// why, and how many more there are: the others were not brought back either.
pub fn nothing(job: &Job) -> String {
    let nothing = match job.kind {
        Some(Kind::Undo) => "Nothing was undone",
        Some(Kind::Redo) => "Nothing was done again",
        Some(Kind::NewFolder) => return not_made(&job.about.first),
        _ => return "Nothing was changed".into(),
    };
    let State::Over(Over::Refused(why)) = &job.state else {
        return nothing.into();
    };
    // Not every reason is about a file.
    let mut files = why.iter().filter(|w| !w.0.as_os_str().is_empty());
    let Some(first) = files.next().map(|w| name(&w.0)) else {
        return nothing.into();
    };
    match files.count() {
        0 => format!("{nothing} because of “{first}”"),
        more => format!("{nothing} because of “{first}” and {} more", counted(more)),
    }
}
/// How it ended, in one line. Nothing is called done that is not.
pub fn over(job: &Job) -> String {
    match &job.state {
        State::Over(Over::Done(_)) => {}
        State::Over(Over::Refused(why)) => {
            let nothing = nothing(job);
            return match why.first() {
                Some((_, why)) => format!("{nothing}. {}", trouble(why)),
                None => nothing,
            };
        }
        State::Over(Over::Dropped) => return "Cancelled. Nothing was changed".into(),
        State::Over(Over::Nobody(_)) => {
            return "Sable can’t change files just now. Try again in a moment".into()
        }
        _ => return String::new(),
    }
    let (sum, named) = (&job.sum, job.about.count);
    // The engine also counts what lies in a folder, and folders it has made
    // on the way. Where all of it went well, that many were chosen. And where
    // nobody has chosen a folder, each of them is known.
    let known = match (job.kind, named) {
        (Some(Kind::EmptyBin), _) => Some(sum.done),
        (Some(Kind::Undo | Kind::Redo), _) if !sum.whole => None,
        (_, 0) if sum.whole => Some(sum.done),
        (_, named) if sum.whole => Some(sum.done.min(named)),
        _ => (sum.each && sum.done + sum.not == named).then_some(sum.done),
    };
    // Of a folder of which only a part is done, the files in it are counted.
    let files = job.files().filter(|_| known.is_none());
    let mut out = match (sum.done, known, files) {
        (0, ..) => String::new(),
        (_, Some(done), _) => did(job, done),
        (.., Some(files)) => done_to(job.kind, &self::files(files.done)),
        _ => in_part(job),
    };
    let ended = match (known, files) {
        // Where no file is left, it is a folder that is still to be emptied.
        (None, Some(files)) if files.cancelled > 0 => {
            format!("{} cancelled", counted(files.cancelled))
        }
        (None, _) if sum.done > 0 => "the rest cancelled".into(),
        _ => format!("{} cancelled", counted(sum.cancelled)),
    };
    for (n, text) in [
        (sum.failed, format!("{} not", counted(sum.failed))),
        (sum.skipped, format!("{} skipped", counted(sum.skipped))),
        (sum.cancelled, ended),
    ] {
        if n > 0 {
            out.push_str(if out.is_empty() { "" } else { ", " });
            out.push_str(&text)
        }
    }
    match out.is_empty() {
        true => "Nothing to do".into(),
        false => out,
    }
}
fn files(n: usize) -> String {
    match n {
        1 => "1 file".into(),
        n => format!("{} files", counted(n)),
    }
}
/// Some of it is done and some is not, and how many files that is nobody knows:
/// a folder that goes as a whole counts as one of them.
fn in_part(job: &Job) -> String {
    let did = match job.kind {
        Some(Kind::Copy) => "copied",
        Some(Kind::Move) => "moved",
        Some(Kind::Rename) => "renamed",
        Some(Kind::NewFolder) => "made",
        Some(Kind::Recycle) => "moved to the Recycle Bin",
        Some(Kind::Delete) => "deleted",
        Some(Kind::Restore) => "restored",
        Some(Kind::EmptyBin) => "deleted for good",
        Some(Kind::Undo) => return "Undone in part".into(),
        Some(Kind::Redo) => return "Done again in part".into(),
        None => return "Done in part".into(),
    };
    match job.about.count {
        1 => format!("{} {did} in part", what(&job.about)),
        _ => format!("Some of it {did}"),
    }
}
fn did(job: &Job, done: usize) -> String {
    let what = match job.about.count {
        1 => what(&job.about),
        _ => items(done),
    };
    match job.kind {
        Some(Kind::EmptyBin) => format!("{} deleted for good", items(done)),
        kind => done_to(kind, &what),
    }
}
fn done_to(kind: Option<Kind>, what: &str) -> String {
    match kind {
        Some(Kind::Copy) => format!("{what} copied"),
        Some(Kind::Move) => format!("{what} moved"),
        Some(Kind::Rename) => format!("{what} renamed"),
        Some(Kind::NewFolder) => "Folder made".into(),
        Some(Kind::Recycle) => format!("{what} moved to the Recycle Bin"),
        Some(Kind::Delete) => format!("{what} deleted"),
        Some(Kind::Restore) => format!("{what} restored"),
        Some(Kind::EmptyBin) => format!("{what} deleted for good"),
        Some(Kind::Undo) => "Undone".into(),
        Some(Kind::Redo) => "Done again".into(),
        None => "Done".into(),
    }
}
/// What a step back would take back, for a menu and a button.
pub fn turn(turn: &Turn) -> String {
    let what = match turn.count {
        0 | 1 => format!("“{}”", name(&turn.first)),
        n => items(n),
    };
    let did = match turn.kind {
        Kind::Copy => format!("copying {what}"),
        Kind::Move => format!("moving {what}"),
        Kind::Rename => format!("renaming {what}"),
        Kind::NewFolder => format!("making {what}"),
        Kind::Recycle => format!("deleting {what}"),
        Kind::Restore => format!("restoring {what}"),
        Kind::Delete | Kind::EmptyBin | Kind::Undo | Kind::Redo => what,
    };
    format!("{} {did}", if turn.redo { REDO } else { UNDO })
}
/// Why something was not done, and the next step where there is one.
pub fn trouble(why: &Trouble) -> String {
    plain(match why {
        Trouble::Busy(who) => match &who[..] {
            [] => "Another program is using it. Close it there and try again".into(),
            [one] => format!("{} is using it. Close it there and try again", one.name),
            [one, more @ ..] => format!(
                "{} and {} more are using it. Close it there and try again",
                one.name,
                counted(more.len())
            ),
        },
        Trouble::Denied => "Windows doesn’t allow this here".into(),
        Trouble::Full => "There is not enough room on the drive. Make room and try again".into(),
        Trouble::Gone => "The drive is not here. Connect it again to go on".into(),
        Trouble::Changed => "It was changed since. Look at it and try again".into(),
        Trouble::Missing => "It is not here any more".into(),
        Trouble::Taken => "The name is taken".into(),
        Trouble::Itself => "A folder can’t go into itself".into(),
        Trouble::Never => "Sable leaves this drive alone. You can change that in Settings".into(),
        Trouble::BadName => "Windows can’t use this name".into(),
        Trouble::TooLarge => "The file is too large for this drive".into(),
        Trouble::Link => "Windows doesn’t let you make this link".into(),
        Trouble::Folder => "Its folder could not be made".into(),
        Trouble::NotEmpty => "The folder is not empty".into(),
        Trouble::Name => "This name can’t be used there. Rename it first".into(),
        Trouble::Differs => {
            "The copy was not the same as the file. The file is where it was".into()
        }
        // Whoever knows the job says after this where that is.
        Trouble::Half(name) => {
            format!("The file it came from is gone. What was copied is kept as “{name}”")
        }
        Trouble::Lost => "It is neither where it was nor where it was going".into(),
        Trouble::Left => "It was not deleted. Delete it again if it should go".into(),
        Trouble::Other(code) => format!("Windows gives error {code}"),
        Trouble::Journal(code) => {
            format!("Sable can’t keep its record of this. Windows gives error {code}")
        }
        Trouble::NotInBin => "It is not in the Recycle Bin any more".into(),
        Trouble::NoBin => "The Recycle Bin can’t take it. It could only go for good".into(),
        Trouble::Unclear => "More than one file could be it, so none was touched".into(),
        Trouble::Needed => "The file it was to replace could not be copied first".into(),
        Trouble::Unknown => "Windows didn’t say what became of it. It is still there".into(),
        Trouble::Streams => "Something kept with the file would be lost".into(),
        Trouble::Unconfirmed => DRIVES.into(),
        Trouble::Encryption => "It is encrypted, and the copy would not be".into(),
        Trouble::InJob(_) => {
            "Another job that is not done needs this file. Let it finish, or cancel it".into()
        }
        Trouble::NoNote => "Windows kept no note of where it was. You can move it out".into(),
        Trouble::Broken(side, code) => {
            use fileops::job::Side;
            let what = match side {
                Side::Read => "The drive could not read this file",
                Side::Write => "The drive could not write this file",
                // In the middle of a copy Windows does not say which of the
                // two it was.
                Side::Either => "A drive could not read or write this file",
            };
            format!("{what}. Windows gives error {code}")
        }
        Trouble::Failing => {
            "The drive has trouble with one file after another. Look at it before you try again"
                .into()
        }
    })
}
/// Said about a file that was done.
pub fn note(note: &Note) -> String {
    plain(match note {
        Note::InUse => "A program was writing to it, so the copy may be incomplete".into(),
        Note::Newer => "It was changed meanwhile, and the newer one was taken".into(),
        Note::Mark => "The mark that it came from the internet was left out".into(),
        Note::Streams => "Something kept with the file did not fit on the drive".into(),
        Note::Binned => "It went to the Recycle Bin".into(),
        Note::Stays(why) => format!("It is still where it was. {}", trouble(why)),
        Note::OldNamed(name) => format!("The old file is now called “{name}”"),
        Note::OldAside(name) => format!("The old file is in the folder “{name}”"),
        Note::Named(name) => format!("It is called “{name}”, for its name was taken"),
        Note::Unproven => "Windows copied it, and Sable could not check it".into(),
        Note::OldInBin(why) => {
            format!("The old file is in the Recycle Bin. {}", trouble(why))
        }
        Note::Fetched => "It was downloaded first".into(),
        Note::Left(name) => format!("What was written of it is kept as “{name}”"),
        Note::Day => "The drive did not keep the day it was made".into(),
        Note::Elsewhere(at) => {
            let folder = at.parent().unwrap_or(at).to_string_lossy();
            format!("Its old folder leads somewhere else now. It is in {folder}")
        }
    })
}
/// What there is of a file under a name of ours, because it did not arrive
/// whole or could not have its own.
pub fn half(e: &Ended) -> Option<&Name> {
    let left = |n: &Note| matches!(n, Note::Left(_));
    match (&e.end, e.notes.iter().find(|n| left(n))) {
        (End::Failed(Trouble::Half(name)), _) | (_, Some(Note::Left(name))) => Some(name),
        _ => None,
    }
}
/// The folder that lies in: the one the file was on its way to.
pub fn half_is_in(job: &Job, path: &Path) -> String {
    let about = &job.about;
    let Some(to) = &about.to else {
        return "where it was going".into();
    };
    let top = about.first.parent();
    let deep = top.and_then(|top| path.parent()?.strip_prefix(top).ok());
    match deep {
        Some(deep) if deep.as_os_str().is_empty() => format!("in “{}”", name(to)),
        // One folder was chosen, so what lay in it goes as deep again.
        Some(deep) if about.count == 1 => {
            let at = Path::new(to.file_name().unwrap_or(to.as_os_str())).join(deep);
            format!("in “{}”", plain(at.to_string_lossy().into_owned()))
        }
        // Of several nobody can say here which one it came from.
        _ => format!("somewhere in “{}”", name(to)),
    }
}
/// The same in one sentence, for a line that also says what became of the
/// others. None where nothing of the file is there.
pub fn half_left(job: &Job, path: &Path, e: &Ended) -> Option<String> {
    let (as_name, at) = (half(e)?, half_is_in(job, path));
    Some(plain(format!(
        "What was written of “{}” is kept {at} as “{as_name}”",
        name(path)
    )))
}
/// Over a list of questions.
pub fn title(all: &[Question]) -> String {
    let taken = |q: &Question| matches!(q.clash, Clash::Taken(..));
    match all {
        [one] => question(one),
        _ if all.iter().all(taken) => {
            format!("{} names are taken already", counted(all.len()))
        }
        _ => questions(all.len()),
    }
}
/// The same where there is only one, so its buttons are the answer.
fn question(q: &Question) -> String {
    match q.clash {
        Clash::Taken(_, _, false, _) => "There is a file with this name already".into(),
        Clash::Taken(_, _, true, _) => "There is a folder with this name already".into(),
        Clash::Twin => "Two of the files have the same name".into(),
        Clash::NoBin => "The Recycle Bin can’t take this".into(),
        Clash::Forever => "Delete this for good?".into(),
        Clash::Streams(_) => "Something kept with the file would be lost".into(),
        Clash::Stuck(_) => "Windows doesn’t get past this file".into(),
        Clash::Encryption => "The copy would not be encrypted".into(),
        Clash::EmptyBin(count, _) => {
            format!("Delete {} for good?", items(count as usize))
        }
        Clash::Asks(_) => "Windows will ask for an administrator".into(),
    }
}
/// What is asked about one file. `there` is the true name of the file that
/// would go, where it is not the same.
pub fn asks(q: &Question, there: Option<&str>) -> String {
    let into = q.to.as_deref().or(Some(&q.from)).and_then(Path::parent);
    let into = into.map(name).unwrap_or_default();
    match (&q.clash, there) {
        (Clash::Taken(_, _, folder, undo), there) => {
            let what = if *folder { "a folder" } else { "a file" };
            let mut text = match there {
                Some(there) => format!("“{there}” is in “{into}” already"),
                None => format!("“{into}” has {what} with this name"),
            };
            if !undo && !folder {
                text.push_str(". Replacing it can’t be undone")
            }
            text
        }
        (Clash::Twin, _) => format!("Another one of the files has this name. Both go to “{into}”"),
        // Done again, a file gives way that is not the one that comes.
        (Clash::NoBin, _) if q.to.is_some() => {
            format!("“{into}” has a file with this name. It can only be deleted for good")
        }
        (Clash::NoBin, _) => "It can only be deleted for good".into(),
        (Clash::Forever, _) => "This can’t be undone".into(),
        (Clash::Streams(names), _) => {
            plain(format!("“{into}” can’t keep {} of it", names.join(", ")))
        }
        (Clash::Stuck(32 | 33), _) => "Another program is using it".into(),
        (Clash::Stuck(code), _) => format!("Windows gives error {code}"),
        (Clash::Encryption, _) => format!("Whoever has the drive of “{into}” could read it"),
        (Clash::EmptyBin(_, bytes), _) => {
            let mut text = String::new();
            size(*bytes, &mut text);
            text.push_str(". This can’t be undone");
            text
        }
        (Clash::Asks(_), _) => {
            "This was cut short, and Windows doesn’t let it go on unasked".into()
        }
    }
}
pub fn answer(clash: &Clash, answer: Answer) -> &'static str {
    match (answer, clash) {
        (Answer::Both, _) => "Keep both",
        (Answer::Replace, _) => "Replace",
        (Answer::Skip, _) => "Skip",
        (Answer::Again, _) => AGAIN,
        (Answer::Yes, Clash::EmptyBin(..)) => "Empty the Recycle Bin",
        (Answer::Yes, Clash::NoBin | Clash::Forever) => "Delete for good",
        (Answer::Yes, Clash::Encryption) => "Copy anyway",
        (Answer::Yes, Clash::Asks(_)) => "Go on",
        (Answer::Yes, _) => "Go on without it",
    }
}
/// Files of another program that are not where they were, so nobody can try
/// again. Said instead of the reason, which would tell the person to do so.
const TAKEN: &str = "The files that are left are not there any more. The program they came from may have removed them";
pub const TAKEN_ONE: &str =
    "It is not there any more. The program it came from may have removed it";
/// The same for the line of a job. `one` is the only file that is left of it.
pub fn taken(job: &Job, one: Option<&Path>) -> String {
    let what = match (&job.state, one) {
        (State::Over(_), Some(one)) => return format!("“{}” is left. {TAKEN_ONE}", name(one)),
        (State::Over(Over::Refused(_)), _) => nothing(job),
        (State::Over(_), _) => over(job),
        _ => doing(job),
    };
    format!("{what}. {TAKEN}")
}
/// The one file that was not done, and why, for the line at the foot. Where
/// nobody has said which one it was, it is said of the job.
pub fn failed(job: &Job, path: &Path, why: &Trouble) -> String {
    let what = match job.kind {
        _ if path.as_os_str().is_empty() => return over(job),
        // It never was there.
        Some(Kind::NewFolder) => not_made(path),
        _ => format!("“{}” is left", name(path)),
    };
    format!("{what}. {}", reason(job, path, why))
}
fn not_made(path: &Path) -> String {
    match path.as_os_str().is_empty() {
        true => "The folder was not made".into(),
        false => format!("“{}” was not made", name(path)),
    }
}
/// All there is to say about one file of the report of a job.
pub fn ended(job: &Job, path: &Path, e: &Ended) -> String {
    let end = match &e.end {
        End::Done => None,
        End::Nothing => Some("It is the same file".into()),
        End::Skipped => Some("Skipped".into()),
        End::Cancelled => Some("Cancelled".into()),
        End::Failed(why) => Some(reason(job, path, why)),
    };
    let notes = e.notes.iter().map(|n| match n {
        Note::Left(_) => format!("{} {}", note(n), half_is_in(job, path)),
        n => note(n),
    });
    end.into_iter().chain(notes).collect::<Vec<_>>().join(". ")
}
/// Why this file of a job was not done.
fn reason(job: &Job, path: &Path, why: &Trouble) -> String {
    match why {
        Trouble::Half(_) => format!("{} {}", trouble(why), half_is_in(job, path)),
        why => trouble(why),
    }
}
