//! What a window and the worker say to each other, and how it looks on the
//! pipe: a length, a version, a number, and one of these.
use crate::{engine::Past, job::*, plan::*, run::Progress, sys::*, wire, wire::wire};
use std::{io, path::PathBuf};

/// The newest version of these messages this program speaks. The worker says
/// its own first, and a newer window then keeps to that.
pub const VERSION: u16 = 1;
/// Longer than anything can sensibly be. Four million paths fit.
pub const LIMIT: usize = 1 << 30;
/// What goes in one part. A longer message comes in several.
const PART: usize = 16 << 20;
/// Set in the length of a part that another one follows.
const MORE: u32 = 1 << 31;
/// Version and number.
const HEAD: usize = 18;

wire! {
/// From a window. The number of the message names the job, so that the same
/// request can be sent again without being done again.
#[derive(Clone, Debug, PartialEq)]
pub enum Say {
    /// A job. The answer is `Asked`, `Begun` or `Refused`.
    Ask = 1 (ask: Ask),
    Undo = 2 (id: JobId),
    Redo = 3 (id: JobId),
    /// To what `Asked` asked, with its round. One that comes too late, for a
    /// round that is over, is left out.
    Answer = 4 (round: u64, answers: Vec<(u32, Answer)>),
    /// End it. What was not answered yet is forgotten.
    Cancel = 5,
    /// Try jobs again that wait for their drive or for the journal, but for one
    /// whose drive fails for file after file. The answer is `Hello` with this
    /// number. A worker that is just going gives none, and the next one has to
    /// hear it.
    Resume = 6,
    Past = 7,
    /// Who has this file open.
    Holders = 8 (path: PathBuf),
    /// Which jobs use this drive. Nothing else of the worker does.
    OnDrive = 9 (path: PathBuf),
    /// The user has seen what a damaged journal still named, and that there are
    /// jobs of another version: after `Lost` and `Strange`.
    SeenLost = 10,
    /// The drives that are never changed. Without a list, only ask for it.
    Never = 11 (drives: Option<Vec<VolumeId>>),
    /// The report of this job was shown to the user. Until a window says so,
    /// each one that comes gets it.
    Seen = 12 (id: JobId),
    /// The program is to be replaced or removed: see `work::make_way`.
    Leave = 13,
    /// The user has pressed "Try again" for this job. As `Resume`, and with the
    /// same answer, but this job goes on whatever it waits for.
    Again = 14 (job: u128),
}
}
wire! {
/// From the worker. What is about a job goes to every window, with the number
/// the job was asked with. A window that comes later first gets every `Ended`
/// that nobody has seen, and then, for each job that is not over, `Begun` and
/// the last thing that was said about it.
#[derive(Clone, Debug, PartialEq)]
pub enum Hear {
    /// First of all, with the newest version it speaks. Also the answer to
    /// `Resume`, with its number, which only the client hears.
    Hello = 1 (version: u16),
    /// Another job uses the same files. This one comes after it.
    Queued = 2,
    /// Nothing goes on with these before they are answered. `begun` is false
    /// while nothing at all has been changed.
    Asked = 3 (round: u64, questions: Vec<Question>, begun: bool),
    /// It is on record now, and will come to its end whatever happens. Only
    /// when `Halted` with `Journal` comes next, nobody can say yet whether it
    /// is, and nothing was changed.
    Begun = 4 (id: JobId, kind: Kind, about: About, told: Vec<(PathBuf, Note)>),
    Progress = 5 (progress: Progress, about: About),
    /// Settled: on the disk, and nothing more will happen.
    Ended = 6 (report: Report),
    /// Nothing was changed.
    Refused = 7 (why: Vec<(PathBuf, Trouble)>),
    /// It stays on record and waits for its drive or the journal.
    Halted = 8 (why: Trouble),
    /// Ended by the user before it began.
    Dropped = 9,
    Past = 10 (jobs: Vec<Past>),
    Holders = 11 (who: Vec<Holder>),
    OnDrive = 12 (numbers: Vec<u128>),
    /// Files that a damaged journal still named, for the user to look at. The
    /// journal itself is among them when it was gone: then nobody knows which
    /// jobs were open.
    Lost = 13 (files: Vec<PathBuf>),
    /// The drives that are never changed. `known` is false when that list was
    /// damaged, and then it also comes without being asked for. Nothing at all
    /// is changed before the user has said it again.
    Never = 14 (drives: Vec<VolumeId>, known: bool),
    /// The worker did not understand. It is older than this window.
    Unknown = 15,
    /// Never sent: the client says it when there is no worker to be had. What
    /// had begun is still on record, and so is that the user has ended it.
    NoWorker = 16 (code: u32),
    /// Sable is to be replaced or the user signs out. What is at work stops at
    /// its next safe place, and the next worker goes on with it. Until then
    /// this one still hears `Cancel`.
    Leaving = 17,
    /// Windows' own engine does something for the job with this number, and
    /// this one comes after it. Without a number that is some other part of
    /// Sable. There is no longest wait: Windows may have asked somebody
    /// something that nobody has answered. It goes on by itself, and `Cancel`
    /// is heard meanwhile. Over as soon as anything else is said about it, and
    /// said again when it is behind another one.
    Waits = 18 (behind: Option<u128>),
    /// So many jobs were begun by another version of Sable, and this one cannot
    /// read them: they may not have come to their end, and nobody goes on with
    /// them here. That version does. Told once, until `SeenLost`.
    Strange = 19 (count: u32),
}
}
wire! {
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    /// To take it back with.
    pub id: JobId,
    pub kind: Kind,
    /// How many went well.
    pub done: u32,
    /// All there is something to say about, with its path: not done, or done
    /// with a word to it. What only has another name now (`Ended::well`) is in
    /// here and in `done`.
    pub rest: Vec<(PathBuf, Ended)>,
    /// How many of `done` are more than a folder that was made for others, or
    /// was removed when they had left it. What moved or went to the bin as a
    /// whole is one of these, also when it is a folder.
    pub files: u32,
    /// The places in `rest` that are folders. Of what could not even be looked
    /// at nobody knows, and it is not among them.
    pub folders: Vec<u32>,
}
}

/// Bytes of one message.
pub fn frame(number: u128, it: &impl wire::Wire) -> Vec<u8> {
    let body = wire::bytes(it);
    let mut all = Vec::with_capacity(body.len() + 22);
    let mut parts = body.chunks(PART).peekable();
    while let Some(part) = parts.next() {
        let more = parts.peek().map_or(0, |_| MORE);
        all.extend(((part.len() + HEAD) as u32 | more).to_le_bytes());
        all.extend(VERSION.to_le_bytes());
        all.extend(number.to_le_bytes());
        all.extend(part)
    }
    all
}
/// One message from wherever bytes come. Nothing inside when it is of a
/// version, or of a kind, that this program does not know.
pub fn unframe<T: wire::Wire>(
    mut read: impl FnMut(&mut [u8]) -> io::Result<()>,
) -> io::Result<(u128, Option<T>)> {
    let bad = || io::Error::from(io::ErrorKind::InvalidData);
    let mut first = None;
    let mut body = vec![];
    loop {
        let (mut len, mut head) = ([0; 4], [0; HEAD]);
        read(&mut len)?;
        let len = u32::from_le_bytes(len);
        let more = len & MORE != 0;
        let part = ((len & !MORE) as usize).checked_sub(HEAD).ok_or_else(bad)?;
        // All parts are of the same message.
        if part > PART || body.len() + part > LIMIT || (more && part < PART) {
            return Err(bad());
        }
        read(&mut head)?;
        if *first.get_or_insert(head) != head {
            return Err(bad());
        }
        // Little by little, so that a length alone cannot take the memory.
        let end = body.len() + part;
        while body.len() < end {
            let from = body.len();
            body.resize(end.min(from + (1 << 20)), 0);
            read(&mut body[from..])?
        }
        if more {
            continue;
        }
        let version = u16::from_le_bytes([head[0], head[1]]);
        let number = u128::from_le_bytes(head[2..].try_into().expect("sixteen bytes"));
        let it = (version == VERSION).then(|| wire::whole(&body)).flatten();
        return Ok((number, it));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn read<T: wire::Wire>(all: &[u8]) -> io::Result<(u128, Option<T>)> {
        let mut at = 0;
        unframe(|into| {
            let from = all
                .get(at..at + into.len())
                .ok_or(io::ErrorKind::UnexpectedEof)?;
            into.copy_from_slice(from);
            at += into.len();
            Ok(())
        })
    }
    #[test]
    fn a_message_comes_back_as_it_was() {
        let all = [
            Say::Ask(Ask::Copy(vec![r"C:\a".into()], r"C:\b".into(), true)),
            Say::Answer(9, vec![(3, Answer::Both)]),
            Say::Cancel,
            Say::Never(None),
        ];
        for say in all {
            assert_eq!(read::<Say>(&frame(7, &say)).unwrap(), (7, Some(say)));
        }
    }
    #[test]
    fn what_is_not_one_is_refused() {
        let good = frame(7, &Say::Ask(Ask::Recycle(vec![r"C:\a".into()])));
        // Cut anywhere, it never comes.
        for n in 0..good.len() {
            assert!(read::<Say>(&good[..n]).is_err(), "{n}");
        }
        let with = |at: usize, b: &[u8]| {
            let mut bad = good.clone();
            bad[at..at + b.len()].copy_from_slice(b);
            read::<Say>(&bad)
        };
        // Too long, or too short to be one.
        assert!(with(0, &(LIMIT as u32 + 1).to_le_bytes()).is_err());
        assert!(with(0, &u32::MAX.to_le_bytes()).is_err());
        assert!(with(0, &3u32.to_le_bytes()).is_err());
        // A part that is not full, and another one is to follow.
        assert!(with(3, &[0x80]).is_err());
        // Another version, and a kind that is not known: the number is, so it
        // can be answered.
        assert_eq!(with(4, &9u16.to_le_bytes()).unwrap(), (7, None));
        assert_eq!(with(22, &[200]).unwrap(), (7, None));
        // A name in it that is none.
        let bad = frame(
            7,
            &Say::Ask(Ask::NewFolder(
                r"C:\a".into(),
                crate::names::Name::text("ok").unwrap(),
            )),
        );
        let at = bad.len() - 4;
        let mut bad = bad;
        bad[at..].copy_from_slice(&[b'.', 0, b'.', 0]);
        assert_eq!(read::<Say>(&bad).unwrap(), (7, None));
    }
}
