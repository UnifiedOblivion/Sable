//! What the Notch says about files that are being changed, beside the words of
//! `files/jobs/words.rs`, which the windows of Files have as well. One line
//! has to name the file here, where a window shows it.
use super::*;
use crate::files::jobs::Ended;
use ::files::words::{counted, items, size};

/// Puts a question away. It waits behind the sign.
pub const LATER: &str = "Later";
/// Whose line it is, in the Side Notch.
pub const FILES: &str = "Files";

pub use words::plain;
/// What is asked about one file, or about several that ask the same.
pub fn asks(q: &Question, many: usize) -> String {
    let file = words::name(q.to.as_deref().unwrap_or(&q.from));
    let all = items(many);
    let one = many == 1;
    plain(match &q.clash {
        Clash::Taken(..) if one => words::asks(q, Some(&file)),
        Clash::Taken(..) => format!("{} names are already taken", counted(many)),
        Clash::Twin if one => format!("Two files are named “{file}”"),
        Clash::Twin => format!("{} files share a name", counted(many)),
        Clash::NoBin if one => format!("The Recycle Bin can’t take “{file}”"),
        Clash::NoBin => format!("The Recycle Bin can’t take {all}"),
        Clash::Forever if one => format!("Delete “{file}” permanently?"),
        Clash::Forever => format!("Delete {all} permanently?"),
        Clash::Streams(_) if one => format!("“{file}” would lose extra data stored with it"),
        Clash::Streams(_) => format!("{all} would lose extra data stored with them"),
        Clash::Stuck(32 | 33) if one => format!("Another app is using “{file}”"),
        Clash::Stuck(32 | 33) => format!("Other apps are using {all}"),
        Clash::Stuck(_) if one => format!("Windows can’t get past “{file}”"),
        Clash::Stuck(_) => format!("Windows can’t get past {all}"),
        Clash::Encryption if one => format!("The copy of “{file}” won’t be encrypted"),
        Clash::Encryption => format!("The copies of {all} won’t be encrypted"),
        Clash::EmptyBin(count, bytes) => {
            let mut text = format!("Delete {} permanently? ", items(*count as usize));
            size(*bytes, &mut text);
            text
        }
        // It is one question for so many files.
        Clash::Asks(1) => format!("Windows needs administrator permission for “{file}”"),
        Clash::Asks(count) => {
            let all = items(*count as usize);
            format!("Windows needs administrator permission for {all}")
        }
    })
}
/// An answer, by what it does to all of them.
pub fn answer(q: &Question, many: usize, reply: Reply) -> String {
    let good = !matches!(q.clash, Clash::Taken(_, _, false, false));
    match reply {
        Reply::Replace if good && many > 1 => "Replace all".into(),
        Reply::Replace if good => words::answer(&q.clash, reply).into(),
        Reply::Replace => "Replace permanently".into(),
        Reply::Skip if many > 1 => "Skip all".into(),
        _ => words::answer(&q.clash, reply).into(),
    }
}
/// Why one file is where it was, or what else there is to say about it. Only
/// the reason: the line has no room for more.
pub fn about(path: &Path, what: &str) -> String {
    let what = what.split(". ").next().unwrap_or_default();
    plain(format!("“{}”: {what}", words::name(path)))
}
/// A file of which there is only what has a name of ours, and where that lies.
/// The name comes last: the folder is what leads there.
pub fn half(job: &Job, path: &Path, e: &Ended) -> Option<String> {
    let (as_name, at) = (words::half(e)?, words::half_is_in(job, path));
    let file = words::name(path);
    Some(plain(match e.end {
        // All of it is there, and only its own name is not.
        Went::Failed(_) => format!("“{file}” is saved {at} as “{as_name}”"),
        _ => format!("Part of “{file}” may be left {at} as “{as_name}”"),
    }))
}
/// So many are named, which is what the line has room for, and the others
/// counted.
const NAMED: usize = 3;
fn named(files: &[PathBuf]) -> String {
    let some = files.iter().take(NAMED);
    let some: Vec<_> = some.map(|f| format!("“{}”", words::name(f))).collect();
    match files.len().saturating_sub(NAMED) {
        0 => some.join(", "),
        more => format!("{} and {} more", some.join(", "), counted(more)),
    }
}
/// Files of the Shelf that were gone when it was their turn, by name, and how
/// many went without them.
pub fn missing(gone: &[PathBuf], went: usize) -> Told {
    let (says, next) = match gone {
        [_] => {
            let next = match went {
                0 => String::new(),
                1 => "The other one went through".into(),
                n => format!("The other {} went through", counted(n)),
            };
            (format!("{} is no longer where it was", named(gone)), next)
        }
        all => (
            format!("{} are no longer where they were", items(all.len())),
            named(all),
        ),
    };
    (plain(says), plain(next))
}
/// Files the Shelf may not point at.
pub fn refused(files: &[PathBuf]) -> Told {
    let (says, next) = match files {
        [_] => (
            format!("{} can’t go on the Shelf", named(files)),
            String::new(),
        ),
        all => (
            format!("{} can’t go on the Shelf", items(all.len())),
            named(all),
        ),
    };
    (plain(says), plain(next))
}
/// How far a job is that stands below another one. Both share one line there,
/// and a long word about it would leave nothing of what it does.
pub fn beside(job: &Job, now: f64) -> String {
    match job.state {
        Stands::Waits | Stands::WaitsForWindows(_) if !job.stopping => "Waiting".into(),
        Stands::Leaves if !job.stopping => "Resumes later".into(),
        Stands::Halted(_) | Stands::Alone => "Stalled".into(),
        _ => {
            let far = words::how_far(job, now);
            far.split(", ").next().unwrap_or_default().into()
        }
    }
}
/// The sign on the resting line, for a screen reader.
pub fn sign(of: Errand) -> String {
    match of {
        Errand::Files(Some(share)) => format!("Changing files, {share}%"),
        Errand::Files(None) => "Changing files".into(),
        _ => "Files need a decision".into(),
    }
}
