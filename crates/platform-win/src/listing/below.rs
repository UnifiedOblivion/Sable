//! Looking for files in a folder and in all that lie below it. A few hands go
//! through them side by side, the nearest folders first, and what they find is
//! handed over in parts.
//!
//! Nothing is entered that leads elsewhere: no link, no mounted folder, no
//! drive that is left alone. So every folder is read once, and there are no
//! circles. One whose content lies in a cloud is not entered either: that
//! would fetch it.
use super::{read::*, *};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc, Arc, Condvar, Mutex, MutexGuard,
    },
    time::Duration,
};
use windows::Win32::System::{Threading::*, IO::CancelSynchronousIo};

/// So often whoever waits for the hands looks whether it is to end.
const LOOK: Duration = Duration::from_millis(20);

/// What is looked for, and where.
pub struct Below<'a> {
    pub top: &'a Path,
    /// So many folders are read at once.
    pub hands: usize,
    /// No more than this is found.
    pub most: usize,
    /// Whether an entry is shown at all. A folder that is not is not entered.
    pub seen: &'a (dyn Fn(&Listing, usize) -> bool + Sync),
    /// Which entries of one folder are wanted.
    pub wanted: &'a (dyn Fn(&Listing) -> Vec<bool> + Sync),
}
/// What a search did not look into, and how far it came.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reached {
    /// Folders that were gone through.
    pub folders: u32,
    /// Folders that could not be opened, or not be read to their end.
    pub shut: u32,
    /// Folders whose content lies in a cloud.
    pub away: u32,
    /// There may be more than was allowed.
    pub full: bool,
}

/// A folder on the way down. Each knows the one above it, so no name is kept
/// twice.
struct Way {
    above: Option<Arc<Way>>,
    name: Vec<u16>,
}
impl Way {
    /// The way from the top, with a backslash between two.
    fn text(&self) -> Vec<u16> {
        let mut parts = vec![];
        let mut at = Some(self);
        while let Some(way) = at {
            parts.push(&way.name[..]);
            at = way.above.as_deref()
        }
        // The top has no name.
        parts.pop();
        parts.reverse();
        parts.join(&92)
    }
}
#[derive(Default)]
struct Queue {
    next: VecDeque<Arc<Way>>,
    /// How many are being read, each of which may add some.
    busy: usize,
}
struct Hunt<'a> {
    of: &'a Below<'a>,
    /// What Windows calls the top. Nothing where a drive does not say.
    real: Vec<u16>,
    queue: Mutex<Queue>,
    bell: Condvar,
    stop: &'a AtomicBool,
    /// Enough was found, or its drive is gone.
    over: AtomicBool,
    folders: AtomicU32,
    shut: AtomicU32,
    away: AtomicU32,
    /// The hands that are at it. One that waits for its drive is called back
    /// by its number.
    hands: Mutex<Vec<u32>>,
}
/// What was found in one folder.
type Part = (Vec<u8>, Listing);

/// Look for files below a folder. `tell` sees all that was found so far, again
/// and again until it says that it has taken it, and then once there is more.
/// An entry keeps its place from one time to the next. After `stop` no thread
/// of this is left, and nothing of it is open.
pub fn below(
    of: &Below,
    stop: &AtomicBool,
    tell: &mut dyn FnMut(&Listing, Reached) -> bool,
) -> std::result::Result<(Listing, Reached), Trouble> {
    let (_, real) = open_named(of.top)?;
    let top = Way {
        above: None,
        name: vec![],
    };
    let hunt = Hunt {
        of,
        real,
        queue: Mutex::new(Queue {
            next: [Arc::new(top)].into(),
            busy: 0,
        }),
        bell: Condvar::new(),
        stop,
        over: AtomicBool::new(false),
        folders: AtomicU32::new(0),
        shut: AtomicU32::new(0),
        away: AtomicU32::new(0),
        hands: Mutex::default(),
    };
    let mut found = Listing::of_search();
    let mut full = false;
    let (send, parts) = mpsc::channel::<Part>();
    std::thread::scope(|scope| {
        let mut any = false;
        for _ in 0..of.hands.max(1) {
            let (hunt, send) = (&hunt, send.clone());
            let hand = std::thread::Builder::new().name("sable-files-below".into());
            any |= hand.spawn_scoped(scope, move || hunt.work(send)).is_ok()
        }
        drop(send);
        if !any {
            return Err(Trouble::Other(ERROR_NOT_ENOUGH_MEMORY.0));
        }
        let mut fresh = false;
        loop {
            match parts.recv_timeout(LOOK) {
                Ok((way, part)) if !full => {
                    let folder = found.add_folder(&way);
                    let room = of.most - found.len();
                    for i in 0..part.len().min(room) {
                        found.take(&part, i, folder)
                    }
                    full = part.len() > room;
                    fresh = true;
                    if full {
                        hunt.end()
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                _ => {}
            }
            if hunt.is_over() {
                hunt.end();
                hunt.call_back()
            } else if fresh {
                fresh = !tell(&found, hunt.reached(full))
            }
        }
        Ok(())
    })?;
    found.trim();
    Ok((found, hunt.reached(full)))
}
/// Whoever panicked beside this one has changed nothing halfway.
fn held<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(|e| e.into_inner())
}
impl Hunt<'_> {
    fn is_over(&self) -> bool {
        self.stop.load(Ordering::Relaxed) || self.over.load(Ordering::Relaxed)
    }
    fn end(&self) {
        self.over.store(true, Ordering::Relaxed);
        held(&self.queue).next.clear();
        self.bell.notify_all()
    }
    /// A hand that waits for a drive or a server waits no longer.
    fn call_back(&self) {
        for hand in held(&self.hands).iter() {
            unsafe {
                if let Ok(thread) = OpenThread(THREAD_TERMINATE, false, *hand) {
                    // There may be nothing it waits for.
                    let _ = CancelSynchronousIo(thread);
                    let _ = CloseHandle(thread);
                }
            }
        }
    }
    fn reached(&self, full: bool) -> Reached {
        Reached {
            folders: self.folders.load(Ordering::Relaxed),
            shut: self.shut.load(Ordering::Relaxed),
            away: self.away.load(Ordering::Relaxed),
            full,
        }
    }
    /// The next folder to read. None when there will be none any more.
    fn next(&self) -> Option<Arc<Way>> {
        let mut queue = held(&self.queue);
        loop {
            if self.is_over() {
                return None;
            }
            if let Some(way) = queue.next.pop_front() {
                queue.busy += 1;
                return Some(way);
            }
            if queue.busy == 0 {
                return None;
            }
            queue = self.bell.wait(queue).unwrap_or_else(|e| e.into_inner())
        }
    }
    fn work(&self, send: mpsc::Sender<Part>) {
        let own = unsafe {
            // Whatever else the PC does comes first.
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
            GetCurrentThreadId()
        };
        held(&self.hands).push(own);
        let _leaves = Leaves(self, own);
        let mut all = Listing::default();
        while let Some(way) = self.next() {
            let at_it = Busy(self);
            let text = way.text();
            all.clear();
            let whole = self.read(&text, &mut all);
            if self.is_over() {
                break;
            }
            match whole {
                Ok(true) => _ = self.folders.fetch_add(1, Ordering::Relaxed),
                // It is a link by now, or has gone.
                Ok(false) | Err(Trouble::Gone(_) | Trouble::NotFolder | Trouble::KeptOut) => {}
                Err(trouble) => {
                    self.shut.fetch_add(1, Ordering::Relaxed);
                    if trouble == Trouble::Away && !is_folder(self.of.top) {
                        // None of the others could be opened either.
                        let left = held(&self.queue).next.len() as u32;
                        self.shut.fetch_add(left, Ordering::Relaxed);
                        self.end()
                    }
                }
            }
            self.go_down(&way, &all);
            let wanted = (self.of.wanted)(&all);
            let wanted = |i: &usize| wanted[*i] && (self.of.seen)(&all, *i);
            let mut found = Listing::default();
            for i in (0..all.len()).filter(wanted) {
                found.take(&all, i, 0)
            }
            drop(at_it);
            if !found.is_empty() {
                let mut way = vec![];
                narrow(&text, &mut way);
                if send.send((way, found)).is_err() {
                    break;
                }
            }
        }
    }
    /// Read one folder. False where it is another place than it was.
    fn read(&self, way: &[u16], all: &mut Listing) -> std::result::Result<bool, Trouble> {
        use std::os::windows::ffi::OsStringExt;
        let mut path = PathBuf::from(self.of.top);
        let mut real = (!self.real.is_empty()).then(|| self.real.clone());
        if !way.is_empty() {
            path.push(std::ffi::OsString::from_wide(way));
            if let Some(real) = &mut real {
                // The root of a drive ends in one already.
                if real.last() != Some(&92) {
                    real.push(92)
                }
                real.extend(way)
            }
        }
        let folder = match way {
            // The person has opened this one, through a link or not.
            [] => open(&path).map(Some),
            _ => open_below(&path, real.as_deref()),
        };
        let Some(folder) = folder? else {
            return Ok(false);
        };
        let mut push = |name: &[u16], found| all.push(name, found);
        each(&path, &folder, None, &mut push, &mut || !self.is_over())?;
        Ok(true)
    }
    /// The folders in one that was read come after those that wait already.
    fn go_down(&self, way: &Arc<Way>, all: &Listing) {
        let mut down = vec![];
        for i in (0..all.len()).filter(|i| all.is(*i, FOLDER) && !all.is(*i, LINK)) {
            if !(self.of.seen)(all, i) {
                continue;
            }
            if all.is(i, AWAY) {
                self.away.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            let mut name = vec![];
            widen(all.name(i), &mut name);
            down.push(Arc::new(Way {
                above: Some(way.clone()),
                name,
            }))
        }
        if !down.is_empty() {
            let mut queue = held(&self.queue);
            if !self.is_over() {
                queue.next.extend(down);
                self.bell.notify_all()
            }
        }
    }
}
/// A folder is being read. However that ends, nobody waits for it for ever.
struct Busy<'a, 'b>(&'a Hunt<'b>);
impl Drop for Busy<'_, '_> {
    fn drop(&mut self) {
        let mut queue = held(&self.0.queue);
        queue.busy -= 1;
        if queue.busy == 0 && queue.next.is_empty() {
            self.0.bell.notify_all()
        }
    }
}
/// A hand that has ended is not called back: its number may be given to a
/// thread of somebody else.
struct Leaves<'a, 'b>(&'a Hunt<'b>, u32);
impl Drop for Leaves<'_, '_> {
    fn drop(&mut self) {
        held(&self.0.hands).retain(|hand| *hand != self.1)
    }
}

#[cfg(test)]
mod tests;
