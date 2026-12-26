//! What another program has let go over a window of ours.
//!
//! That program waits for our answer, and may remove what it had as soon as
//! it has one: many write a file to a folder of their own for the drag alone.
//! So nothing is answered before every file is copied, or held open so that
//! nobody can take it away. As long as files are only held, the answer is that
//! nothing was done. A program that knows the way to be told later goes on at
//! once. No answer ever says that files were moved by it: we move them
//! ourselves, and it has nothing to remove.
use super::{
    clip::{Got, Pasted},
    drag::{may, mods, Brought, Landed},
    spool::{Far, Fault},
    *,
};
use ::files::{words, Cargo, Mods, Not, Verb};
use platform_win::exchange::{Hand, Offer, Ole, Sent, COPY, NONE};
use std::{
    fs::File,
    os::windows::fs::OpenOptionsExt,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
        Mutex, Weak,
    },
};
use windows::Win32::Storage::FileSystem::*;

/// With more files than this none is held, and the program waits until they
/// are copied. So it does for files that lie in the folder for temporary ones.
const HOLDS: usize = if cfg!(test) { 4 } else { 1000 };

/// What another program keeps for us, for as long as a job of ours needs it.
/// Goes with the last of these jobs.
pub struct Kept {
    /// It is told when all of it was read.
    later: Option<Sent>,
    /// What it is told where all of it went well.
    effect: u32,
    /// Something of it was not done.
    failed: Arc<AtomicBool>,
    /// Nobody can write to these or remove them.
    held: Mutex<Vec<File>>,
    /// The program does nothing else until it has its answer.
    waits: AtomicBool,
}
impl Kept {
    pub fn failed(&self) {
        self.failed.store(true, Relaxed)
    }
    pub fn stands_still(&self) -> bool {
        self.waits.load(Relaxed)
    }
}
/// So many programs are just being told how it ended.
static TOLD: AtomicUsize = AtomicUsize::new(0);
/// One of them, until it has heard it. Also where no thread can be made for
/// that.
struct Telling;
impl Telling {
    fn begin() -> Self {
        TOLD.fetch_add(1, Relaxed);
        Self
    }
}
impl Drop for Telling {
    fn drop(&mut self) {
        TOLD.fetch_sub(1, Relaxed);
    }
}
/// Before this process ends they have heard it, but for one that hangs.
pub fn are_told() {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(1);
    while TOLD.load(Relaxed) > 0 && std::time::Instant::now() < end {
        std::thread::sleep(std::time::Duration::from_millis(5))
    }
}
impl Drop for Kept {
    fn drop(&mut self) {
        let Some(sent) = self.later.take() else {
            return;
        };
        let (well, effect) = (!self.failed.load(Relaxed), self.effect);
        let telling = Telling::begin();
        // It may take its time to hear that.
        work::away("drop", move || {
            let _telling = telling;
            if let Ok(offer) = sent.offer() {
                offer.is_read(well, if well { effect } else { NONE })
            }
        })
    }
}

/// Take it, and stay until the program may do with it what it likes. Returns
/// what it is told.
pub fn take(offer: &Offer, brought: Brought, mut landed: Landed, hand: Hand) -> u32 {
    /// Another one may be let go here again.
    struct Taking;
    impl Drop for Taking {
        fn drop(&mut self) {
            manager(|m| m.moving.as_mut().map(|m| m.drags.takes = false));
        }
    }
    let _taking = Taking;
    manager(|m| m.moving.as_mut().map(|m| m.drags.takes = true));
    let (mut cargo, mut files) = (brought.cargo, None);
    // Not where it has only promised some: those are written to the spool.
    if brought.files.is_some() || offer.has_files() && !offer.has_promised() {
        let Some(named) = named_now(offer, &landed) else {
            return NONE;
        };
        cargo = Rc::new(Cargo::new(&named, may(hand), cargo.asks));
        match verb_now(&cargo, &landed.to, landed.verb, mods(hand)) {
            Ok(verb) => landed.verb = verb,
            Err(why) => {
                manager(|m| m.is_refused(&landed, why));
                return NONE;
            }
        }
        files = Some(named)
    }
    let verb = if cargo.asks && landed.verb != Verb::Bin {
        manager(|m| m.ask_drop(&landed, &cargo, None));
        meanwhile(|| manager(|m| m.is_asking_drop()) != Some(true));
        match manager(|m| m.drop_answer()).flatten() {
            Some(verb) => verb,
            None => return NONE,
        }
    } else {
        landed.verb
    };
    match files {
        Some(files) => take_files(offer, files, landed, verb),
        None => take_promised(offer, landed),
    }
}
/// What the program calls its files now that they are let go. An archive
/// program unpacks them for this question, and has named only a folder of its
/// own before. That takes its time, so the windows go on meanwhile, and
/// whoever does not want to wait says so in the line or closes the window.
/// None where nothing came, which the line says.
fn named_now(offer: &Offer, landed: &Landed) -> Option<Vec<PathBuf>> {
    let sent = offer.send();
    let window = HWND(landed.window as _);
    let begun = manager(|m| {
        let by = m.by(window);
        let (number, _) = m.begin_take(by)?;
        let temp = m.moving.as_ref()?.drags.temp();
        Some((number, temp, m.post.clone()))
    });
    let (number, temp, post) = begun.flatten()?;
    let (tell, told) = mpsc::channel();
    work::away("names", move || {
        let _ole = Ole::begin();
        let offer = sent.and_then(|s| s.offer()).ok();
        let files = match offer.as_ref().and_then(|o| o.files()) {
            Some(files) if !is_left_empty(&files, &temp) => Ok(files),
            None if offer.is_some_and(|o| o.is_misnamed()) => Err(Fault::Nowhere),
            _ => Err(Fault::Broke),
        };
        let _ = tell.send(files);
        post.send(News::Jobs)
    });
    let is_wanted = |m: &mut Manager| m.is_taking(number) && m.at(window).is_some();
    let mut named = None;
    meanwhile(|| {
        named = told.try_recv().ok();
        named.is_some() || manager(is_wanted) != Some(true)
    });
    if manager(is_wanted) != Some(true) {
        // Somebody has said no in the very turn in which they came.
        named = None
    }
    manager(|m| match &named {
        Some(Err(why)) => m.pasted(Pasted {
            number,
            to: landed.to.clone(),
            seq: None,
            got: Got::Lost(why.clone()),
        }),
        _ => drop(m.step_of_take(number)),
    });
    named?.ok()
}
/// The folder a file lies in, as Windows itself calls it: with long names, and
/// without a link on the way.
fn real_folder(file: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(file.parent()?).ok()
}
/// One of them lies below the folder for temporary files, whatever its path
/// says. Where nobody can tell, it is taken to be so. None of them is on a
/// drive that is left alone, and where that folder is, it is not looked at.
pub(super) fn is_any_in(files: &[PathBuf], temp: &Path) -> bool {
    if platform_win::listing::out_of_reach(temp) {
        return false;
    }
    let Ok(temp) = std::fs::canonicalize(temp) else {
        return true;
    };
    // Most lie in one folder, and it is asked for once.
    let mut known = HashSet::new();
    let new = files.iter().filter(|f| known.insert(f.parent()));
    new.map(|f| real_folder(f))
        .any(|at| at.is_none_or(|at| at.starts_with(&temp)))
}
/// All it names is what it has made for itself, with nothing in it: a folder
/// right in the one for temporary files. One that lies in an archive is
/// unpacked into such a folder.
fn is_left_empty(files: &[PathBuf], temp: &Path) -> bool {
    let is_far = platform_win::listing::out_of_reach;
    let is_empty = |f: &PathBuf| {
        !is_far(f) && std::fs::read_dir(f).is_ok_and(|mut inner| inner.next().is_none())
    };
    let real = (!is_far(temp)).then(|| std::fs::canonicalize(temp).ok());
    let Some(temp) = real.flatten() else {
        return false;
    };
    let is_own = |f: &PathBuf| real_folder(f).is_some_and(|at| at == temp);
    files.iter().all(|f| is_empty(f) && is_own(f))
}
/// What becomes of files that were named only when they were let go. While they
/// were dragged something else was `shown`, of whatever stood for them then. So
/// they go by the rule once more, but none leaves its place that was not shown
/// to.
pub(super) fn verb_now(
    cargo: &Cargo,
    to: &Path,
    shown: Verb,
    m: Mods,
) -> std::result::Result<Verb, Not> {
    match cargo.verb(to, m)? {
        Verb::Move if shown != Verb::Move && !cargo.asks => match cargo.may.copy {
            true => Ok(Verb::Copy),
            false => Err(Not::Allowed),
        },
        Verb::Bin if shown != Verb::Bin => Err(Not::Allowed),
        verb => Ok(verb),
    }
}
/// Go on with everything until something is so. The other program waits all
/// that time.
fn meanwhile(mut is: impl FnMut() -> bool) {
    while !is() {
        if !turn() {
            // Everything is to end, and whoever called this turns too.
            return unsafe { PostQuitMessage(0) };
        }
    }
}
/// Files that lie on a drive.
fn take_files(offer: &Offer, files: Vec<PathBuf>, landed: Landed, verb: Verb) -> u32 {
    let effect = if verb == Verb::Copy { COPY } else { NONE };
    // It has nothing to remove, whatever comes of this.
    offer.is_dropped();
    let later = offer.may_be_read_later();
    let sent = later.then(|| offer.send().ok()).flatten();
    if later && sent.is_none() {
        offer.is_read(false, NONE);
        return NONE;
    }
    // Until somebody has begun with it.
    let failed = Arc::new(AtomicBool::new(true));
    let kept = Arc::new(Kept {
        later: sent,
        effect,
        failed: failed.clone(),
        held: Mutex::default(),
        waits: AtomicBool::new(!later),
    });
    let left = Arc::downgrade(&kept);
    let hold = (!later && verb == Verb::Copy).then(|| files.clone());
    let ways = manager(|m| {
        kept.failed.store(false, Relaxed);
        let by = m.by(HWND(landed.window as _));
        m.drop_files(by, files, landed.to, verb, Some(kept));
        m.line_up(true);
        Some((m.post.clone(), m.moving.as_ref()?.drags.temp()))
    });
    if later {
        return effect;
    }
    if let (Some(files), Some((post, temp))) = (hold, ways.flatten()) {
        let left = left.clone();
        work::away("hold", move || {
            if hold_all(&files, &temp, &left) {
                // Whoever waits for that sleeps.
                post.send(News::Jobs)
            }
        })
    }
    // However long that is: a job that is held up has its line in the window,
    // and both of its steps bring this to an end.
    let waits = || left.upgrade().is_some_and(|k| k.stands_still());
    meanwhile(|| !waits());
    // Nobody knows what will come of its files before the job is over: they are
    // only held, or this process ends. A program that heard of a copy could
    // remove them once they are let go, also where the job has failed.
    if left.strong_count() > 0 || failed.load(Relaxed) {
        NONE
    } else {
        effect
    }
}
/// Hold every one of these files, and what lies in the folders. False where
/// that cannot be: then none is held.
fn hold_all(files: &[PathBuf], temp: &Path, kept: &Weak<Kept>) -> bool {
    let mut held = vec![];
    let mut all: Vec<PathBuf> = files.into();
    // The engine says no to those. Nobody opens them before it does.
    if all.iter().any(|p| platform_win::listing::out_of_reach(p)) {
        return false;
    }
    // An archive program removes what it has unpacked there right after our
    // answer, and only once. What was held then would stay there for good.
    if is_any_in(files, temp) {
        return false;
    }
    while let Some(path) = all.pop() {
        if held.len() == HOLDS || kept.strong_count() == 0 {
            return false;
        }
        let flags =
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL;
        let mut how = std::fs::OpenOptions::new();
        let how = how.read(true).share_mode(FILE_SHARE_READ.0);
        let Ok(file) = how.custom_flags(flags.0).open(&path) else {
            return false;
        };
        let Ok(is) = file.metadata() else {
            return false;
        };
        if is.is_dir() {
            let Ok(inner) = std::fs::read_dir(&path) else {
                return false;
            };
            for e in inner {
                match e {
                    Ok(e) => all.push(e.path()),
                    Err(_) => return false,
                }
            }
        }
        held.push(file)
    }
    let Some(kept) = kept.upgrade() else {
        return false;
    };
    *kept.held.lock().unwrap_or_else(|e| e.into_inner()) = held;
    kept.waits.store(false, Relaxed);
    true
}
/// Files that are not written yet, a picture or a text. They are here, whole
/// and on the disk, before the program hears anything.
fn take_promised(offer: &Offer, landed: Landed) -> u32 {
    let Ok(sent) = offer.send() else {
        return NONE;
    };
    let begun = manager(|m| {
        let by = m.by(HWND(landed.window as _));
        let (number, far) = m.begin_take(by)?;
        Some((number, far, m.spool()?, m.post.clone()))
    });
    let Some((number, far, spool, post)) = begun.flatten() else {
        return NONE;
    };
    let later = offer.may_be_read_later();
    let (goes, to) = (far.clone(), landed.to);
    work::away("drop", move || {
        let _ole = Ole::begin();
        let offer = sent.offer();
        let got = match &offer {
            Ok(offer) => {
                let got = clip::take(offer, &spool, &to, &far, false);
                offer.is_dropped();
                got
            }
            Err(_) => Got::Lost(Fault::Broke),
        };
        let is_made = matches!(got, Got::Made(..));
        let _telling = later.then(Telling::begin);
        post.send(News::Pasted(Box::new(Pasted {
            number,
            to,
            seq: None,
            got,
        })));
        if let Some(offer) = offer.ok().filter(|_| later) {
            let well = is_made && is_wanted(&far);
            offer.is_read(well, if well { COPY } else { NONE })
        }
    });
    if later {
        return COPY;
    }
    // Whoever does not want it any more says so in the line, and then the
    // program is not waited for.
    meanwhile(|| manager(|m| m.is_taking(number)) != Some(true));
    // All of it may have come and been thrown away, because somebody has said
    // no before anybody looked.
    if goes.here.load(Relaxed) {
        COPY
    } else {
        NONE
    }
}
/// Everything came. Stay until the windows have looked at it, and say whether
/// it was still wanted then.
fn is_wanted(far: &Arc<Far>) -> bool {
    // The line that waits for it has the other one.
    while Arc::strong_count(far) > 1 {
        std::thread::sleep(std::time::Duration::from_millis(5))
    }
    far.here.load(Relaxed)
}

impl Manager {
    /// Nothing is done with what was let go there, for the reason that would
    /// have stood beside the pointer.
    fn is_refused(&mut self, landed: &Landed, why: Not) {
        let why = match why {
            Not::Itself => words::INTO_ITSELF,
            Not::Allowed | Not::Found => words::NOT_LET,
            // They are there already.
            Not::Quietly => return,
        };
        self.note(HWND(landed.window as _), why.into())
    }
    /// Do with files what was wanted with a drop, or chosen after it.
    pub(super) fn drop_files(
        &mut self,
        by: By,
        mut files: Vec<PathBuf>,
        to: PathBuf,
        verb: Verb,
        kept: Option<Arc<Kept>>,
    ) {
        match verb {
            Verb::Bin => {
                let mine = Mine {
                    kept,
                    ..Default::default()
                };
                self.begin(by, Ask::Recycle(files), mine)
            }
            Verb::Link => self.link(by, files, to, kept),
            Verb::Copy => self.bring(by, files, to, false, None, kept),
            Verb::Move => {
                // Those are there already.
                let here = Some(jobs::key(&to));
                files.retain(|f| f.parent().map(jobs::key) != here);
                if !files.is_empty() {
                    self.bring(by, files, to, true, None, kept)
                }
            }
        }
    }
    /// A shortcut to each of them. They are written into the spool, and the
    /// engine brings them to their place.
    fn link(&mut self, by: By, files: Vec<PathBuf>, to: PathBuf, kept: Option<Arc<Kept>>) {
        let (Some(spool), Some((number, far))) = (self.spool(), self.begin_take(by)) else {
            return;
        };
        self.is_our_own(number);
        let post = self.post.clone();
        work::away("shortcuts", move || {
            let got = match spool::links(&spool, &files, &to, &far) {
                Ok(files) => Got::Links(files),
                Err(why) => {
                    if let Some(kept) = &kept {
                        kept.failed()
                    }
                    Got::Lost(why)
                }
            };
            drop(kept);
            post.send(News::Pasted(Box::new(Pasted {
                number,
                to,
                seq: None,
                got,
            })))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::jobs::room::Room;

    /// A junction in a folder that is held is held itself. What it leads to is
    /// neither opened nor looked through, wherever that is.
    #[test]
    fn what_a_junction_leads_to_is_not_held() {
        let room = Room::new("heldlink");
        let file = room.file("dropped/a.txt", "a");
        let far = room.file("temp/b.txt", "b");
        let way = room.at("dropped/way out");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([&way, &room.at("temp")])
            .output();
        assert!(made.unwrap().status.success());
        let kept = Arc::new(Kept {
            later: None,
            effect: COPY,
            failed: Default::default(),
            held: Mutex::default(),
            waits: AtomicBool::new(true),
        });
        let folder = [room.at("dropped")];
        let is_held = hold_all(&folder, &room.at("home"), &Arc::downgrade(&kept));
        let count = kept.held.lock().unwrap().len();
        let writes = |p: &Path| std::fs::OpenOptions::new().write(true).open(p).is_ok();
        let (near, beyond) = (writes(&file), writes(&far));
        drop(kept);
        std::fs::remove_dir(&way).unwrap();
        room.end();
        assert_eq!((is_held, count), (true, 3), "the folder, its file, the way");
        assert!(!near && beyond);
    }
}
