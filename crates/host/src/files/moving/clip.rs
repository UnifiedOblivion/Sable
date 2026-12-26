//! The clipboard. Another program may hold it, or take as long as it likes to
//! say what it has there, so none of that is asked on the thread of the
//! windows.
//!
//! Files that were copied or cut here lie there as an object of a thread of
//! its own, for as long as nobody copies something else. That thread hears
//! what another program has done with them.
use super::{
    spool::{self, Far, Fault, Spool},
    *,
};
use platform_win::{
    clipboard,
    exchange::{self, Offer, Ole, COPY, LINK, MOVE, NONE},
    listing::Identity,
};
use std::{
    cell::Cell,
    sync::{
        atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::SeqCst},
        Mutex,
    },
    time::{Duration, Instant},
};
use windows::Win32::System::Threading::GetCurrentThreadId;

/// Nobody has it any more, and the thread that gave it is done.
const GONE: u32 = WM_APP + 1;
/// It was pasted, and is not there for a second time.
const BACK: u32 = WM_APP + 2;
/// The process ends. What was copied stays.
const LEAVE: u32 = WM_APP + 3;
/// Another program holds the clipboard this often, a moment apart.
const TRIES: u32 = 40;
const MOMENT: Duration = Duration::from_millis(25);
/// So many may wait for an owner that does not answer.
const READERS: usize = 4;
/// Files are given away after this time at the latest, whether their drives
/// have said by then which ones they are or not.
const KNOWN: Duration = Duration::from_millis(400);

/// Files that were cut, by their folder.
pub type Cut = HashMap<PathBuf, HashSet<OsString>>;

/// What was on the clipboard, or was let go over a folder.
#[derive(Clone, Debug, PartialEq)]
pub enum Got {
    /// Files on a drive, and whether they are to be moved.
    Files(Vec<PathBuf>, bool),
    /// Files that lie in the spool now. With true somebody is to say what the
    /// one is called.
    Made(Vec<PathBuf>, bool),
    /// Shortcuts of ours, which lie there too.
    Links(Vec<PathBuf>),
    Nothing,
    Lost(Fault),
}
/// What a paste comes to.
pub struct Pasted {
    pub number: u128,
    pub to: PathBuf,
    /// Of the clipboard when it was read. None for a drop.
    pub seq: Option<u32>,
    pub got: Got,
}
struct Keeper {
    thread: Arc<AtomicU32>,
    over: mpsc::Receiver<()>,
}
pub struct Clip {
    post: Post,
    /// The number of what was given last. Of two that are given at once only
    /// the later is put there.
    last: Arc<AtomicU64>,
    putting: Arc<Mutex<()>>,
    keepers: Vec<Keeper>,
    readers: Arc<AtomicUsize>,
    listens: bool,
}
/// Says to a thread that nobody has its object any more.
struct Gone(u32);
impl Gone {
    /// A closure that named the number would hold that alone, and this would
    /// be dropped at once.
    fn is_back(&self) {
        tell(self.0, BACK)
    }
}
impl Drop for Gone {
    fn drop(&mut self) {
        tell(self.0, GONE)
    }
}
/// A test has a clipboard of its own, and never that of whoever uses the PC.
fn is_allowed() -> bool {
    #[cfg(test)]
    return super::tests::apart::is_apart();
    #[cfg(not(test))]
    true
}
fn tell(thread: u32, what: u32) {
    unsafe {
        let _ = PostThreadMessageW(thread, what, WPARAM(0), LPARAM(0));
    }
}
/// They are to be moved: whoever put them there wants no copy.
fn is_cut(effect: Option<u32>) -> bool {
    effect.is_some_and(|e| e & MOVE != 0 && e & COPY == 0)
}

impl Clip {
    pub fn new(post: Post) -> Self {
        Self {
            post,
            last: Default::default(),
            putting: Default::default(),
            keepers: vec![],
            readers: Default::default(),
            listens: false,
        }
    }
    /// Hear of what is copied anywhere, while there is a window.
    pub fn listen(&mut self, on: bool) {
        if self.listens != on && is_allowed() {
            self.listens = exchange::listen(HWND(self.post.hub as _), on) && on;
            if on {
                self.look()
            }
        }
    }
    /// Put files there, for any program to paste.
    pub fn give(&mut self, window: isize, files: Vec<PathBuf>, cut: bool) {
        debug_assert!(is_allowed());
        let number = self.last.fetch_add(1, SeqCst) + 1;
        let (last, putting) = (self.last.clone(), self.putting.clone());
        let (thread, post) = (Arc::new(AtomicU32::new(0)), self.post.clone());
        let (done, over) = mpsc::channel();
        // Those that are done have let go of the other end.
        let ended = |k: &Keeper| k.over.try_recv() == Err(mpsc::TryRecvError::Disconnected);
        self.keepers.retain(|k| !ended(k));
        self.keepers.push(Keeper {
            thread: thread.clone(),
            over,
        });
        work::away("clipboard", move || {
            let _done = done;
            let is_last = || last.load(SeqCst) == number;
            if !keep(&post, files, cut, (&putting, &is_last), &thread) {
                post.send(News::Note(window, said_as::NOT_COPIED))
            }
        })
    }
    /// The process ends. What was given stays there.
    pub fn leave(&mut self) {
        for k in &self.keepers {
            tell(k.thread.load(SeqCst), LEAVE)
        }
        for k in self.keepers.drain(..) {
            let _ = k.over.recv_timeout(Duration::from_secs(1));
        }
    }
    /// See which files are cut, whoever did that.
    pub fn look(&self) {
        let (post, seq) = (self.post.clone(), clipboard::sequence());
        if !exchange::may_be_cut() {
            return post.send(News::Cut(seq, Cut::new()));
        }
        let readers = self.readers.clone();
        if readers.fetch_add(1, SeqCst) >= READERS {
            // They stand there as if they were not cut, which is no harm.
            readers.fetch_sub(1, SeqCst);
            return;
        }
        work::away("cut files", move || {
            let _ole = Ole::begin();
            let mut cut = Cut::new();
            if let Ok(offer) = Offer::clipboard() {
                let files = is_cut(offer.preferred()).then(|| offer.files());
                for (folder, names) in by_folder(&files.flatten().unwrap_or_default()) {
                    cut.insert(folder, names.into_iter().collect());
                }
            }
            readers.fetch_sub(1, SeqCst);
            post.send(News::Cut(seq, cut))
        })
    }
    /// Read what is there, to put it into a folder.
    pub fn paste(&self, number: u128, to: PathBuf, spool: Spool, far: Arc<Far>) {
        debug_assert!(is_allowed());
        let post = self.post.clone();
        work::away("paste", move || {
            let _ole = Ole::begin();
            let seq = clipboard::sequence();
            if let Some(who) = exchange::owner().and_then(listing::program) {
                *far.who.lock().unwrap_or_else(|e| e.into_inner()) = Some(who)
            }
            let got = match Offer::clipboard() {
                Ok(offer) => take(&offer, &spool, &to, &far, is_cut(offer.preferred())),
                Err(_) => Got::Lost(Fault::Broke),
            };
            post.send(News::Pasted(Box::new(Pasted {
                number,
                to,
                seq: Some(seq),
                got,
            })))
        })
    }
    /// Files that were cut are where they were pasted. Whoever cut them hears
    /// that nothing is left to do, and they are pasted once only.
    pub fn is_settled(&self, seq: u32) {
        debug_assert!(is_allowed());
        work::away("pasted", move || {
            let _ole = Ole::begin();
            if clipboard::sequence() != seq {
                return;
            }
            if let Ok(offer) = Offer::clipboard() {
                offer.is_moved()
            }
            exchange::clear(seq)
        })
    }
}
/// Put files on the clipboard and stay for as long as they are there. False
/// where another program did not let go of it.
fn keep(
    post: &Post,
    files: Vec<PathBuf>,
    cut: bool,
    (putting, is_last): (&Mutex<()>, &dyn Fn() -> bool),
    thread: &AtomicU32,
) -> bool {
    let Some(_ole) = Ole::begin() else {
        return false;
    };
    let me = unsafe { GetCurrentThreadId() };
    let mut msg = MSG::default();
    unsafe {
        // From here on others can post to this thread.
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
    }
    thread.store(me, SeqCst);
    let list = exchange::list_of(&files);
    let files = if cut { given(&files) } else { Given::default() };
    {
        let _one = putting.lock().unwrap_or_else(|e| e.into_inner());
        if !is_last() {
            return true;
        }
        let (post, gone) = (post.clone(), Gone(me));
        let performed = Cell::new(NONE);
        let said = move |said| match said {
            exchange::Said::Performed(effect) => performed.set(effect),
            exchange::Said::Pasted(effect) => {
                // Only with both of them the files are left for us to remove.
                let ours = cut && effect == MOVE && performed.get() == MOVE;
                if ours {
                    left_to_us(post.clone(), files.clone())
                }
                if cut {
                    gone.is_back()
                }
            }
            // Only of a drag.
            exchange::Said::Read(_) => {}
        };
        let wants = if cut { MOVE } else { COPY | LINK };
        let object = exchange::give(list, Some(wants), said);
        let put = (0..TRIES).any(|_| {
            let put = exchange::put(&object).is_ok();
            if !put {
                std::thread::sleep(MOMENT)
            }
            put
        });
        if !put {
            return false;
        }
    }
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        match (msg.hwnd.is_invalid(), msg.message) {
            (true, GONE) => break,
            (true, BACK) => exchange::take_back(),
            (true, LEAVE) => {
                exchange::leave_it();
                break;
            }
            _ => unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            },
        }
    }
    true
}
/// Files that are given away, each with what tells it from any other.
pub type Given = Arc<Vec<(PathBuf, Identity)>>;
/// See which files these are, before anybody else has them. What a drive has
/// not told in time is not in there, and stays where it is whatever another
/// program says: later nobody could know whether it is still the same.
pub fn given(files: &[PathBuf]) -> Given {
    let (tell, told) = mpsc::channel();
    let all = files.to_vec();
    work::away("given", move || {
        for file in all {
            let Some(is) = listing::identity(&file) else {
                continue;
            };
            if tell.send((file, is)).is_err() {
                return;
            }
        }
    });
    let until = Instant::now() + KNOWN;
    let mut known = vec![];
    while let Ok(one) = told.recv_timeout(until.saturating_duration_since(Instant::now())) {
        known.push(one)
    }
    Arc::new(known)
}
/// Another program has copied files that were to be moved, and leaves it to us
/// to remove them. Only those very files: whoever moves them well has done so
/// already, and another one may have the name by now.
pub fn left_to_us(post: Post, files: Given) {
    work::away("taken", move || {
        let is_it = |g: &&(PathBuf, Identity)| listing::identity(&g.0) == Some(g.1);
        let left = files.iter().filter(is_it).map(|g| g.0.clone());
        post.send(News::Taken(left.collect()))
    })
}
/// Take what a program offers: files that are there, files it only promises,
/// or a picture or a text that becomes one. `moves` where files that are there
/// are to be moved.
pub fn take(offer: &Offer, spool: &Spool, to: &Path, far: &Far, moves: bool) -> Got {
    if let Some(files) = offer.files() {
        return Got::Files(files, moves);
    }
    if let Some(all) = offer.promised() {
        return match spool::promised(spool, offer, &all, to, far) {
            Ok(files) => Got::Made(files, false),
            Err(why) => Got::Lost(why),
        };
    }
    if offer.is_misnamed() {
        // Not its words or its picture in place of them either.
        return Got::Lost(Fault::Nowhere);
    }
    let (name, bytes) = if let Some(picture) = offer.picture() {
        let (bytes, ending) = picture.file();
        (format!("{}.{ending}", said_as::PICTURE), bytes)
    } else if let Some(text) = offer.text() {
        (format!("{}.txt", said_as::TEXT), text.into_bytes())
    } else if offer.has_any() {
        // It said there was something, and did not hand it over.
        return Got::Lost(Fault::Broke);
    } else {
        return Got::Nothing;
    };
    match spool::made(spool, &name, &bytes, offer.is_from_outside(), to) {
        Ok(files) => Got::Made(files, true),
        Err(why) => Got::Lost(why),
    }
}
