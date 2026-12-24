//! Icons, asked of the shell by a few threads. What is in sight is asked
//! first: a page scrolled past is forgotten before its turn. The threads end
//! when nothing has been asked for a while, so a window at rest has none.
use super::{News, Post};
use platform_win::{listing::*, Apartment};
use render::Image;
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{mpsc, Arc, Condvar, Mutex, MutexGuard},
    time::Duration,
};

/// A shell extension that hangs holds one of these, not all.
const THREADS: usize = 4;
const IDLE: Duration = Duration::from_secs(4);
/// Icons of single files that are remembered.
const KEPT: usize = 1024;

pub enum Found {
    Kind(Box<str>, u32, Kind),
    /// One file of a folder, the size that was asked for, and its icon.
    Own(Arc<Listing>, u32, u32, Option<Arc<Image>>),
}
enum What {
    Kind(Box<str>, u32),
    Own(Arc<Listing>, u32, PathBuf, u32),
}
impl What {
    fn is(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Kind(a, p), Self::Kind(b, q)) => a == b && p == q,
            (Self::Own(a, i, _, p), Self::Own(b, k, _, q)) => Arc::ptr_eq(a, b) && i == k && p == q,
            _ => false,
        }
    }
}
/// Somebody waits for it, or it goes into the inbox.
type Asker = Option<mpsc::Sender<Found>>;
#[derive(Default)]
struct Queue {
    jobs: VecDeque<(Arc<What>, Asker)>,
    busy: Vec<Arc<What>>,
    threads: usize,
    kept: HashMap<(PathBuf, u32), Dated>,
}
/// An icon, with the time and the size its file had then.
type Dated = (i64, u64, Option<Arc<Image>>);
pub struct Icons {
    queue: Mutex<Queue>,
    bell: Condvar,
    post: Post,
}
impl Icons {
    pub fn new(post: Post) -> Arc<Self> {
        Arc::new(Self {
            queue: Default::default(),
            bell: Condvar::new(),
            post,
        })
    }
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// The type of an ending. True when it has to be waited for.
    pub fn kind(
        self: &Arc<Self>,
        ending: &str,
        px: u32,
        send: &mpsc::Sender<Found>,
        there: &mut Vec<(Box<str>, Kind)>,
    ) -> bool {
        if let Some(kind) = known_kind(ending, px) {
            there.push((ending.into(), kind));
            return false;
        }
        self.ask(What::Kind(ending.into(), px), Some(send.clone()));
        true
    }
    /// The icon of one file. True when it has to be waited for.
    pub fn own(
        self: &Arc<Self>,
        list: &Arc<Listing>,
        entry: u32,
        path: PathBuf,
        px: u32,
        send: &mpsc::Sender<Found>,
        there: &mut Vec<(u32, Option<Arc<Image>>)>,
    ) -> bool {
        let i = entry as usize;
        let key = (path, px);
        let found = self.queue().kept.get(&key).cloned();
        if let Some((_, _, icon)) = found.filter(|f| (f.0, f.1) == (list.time(i), list.size(i))) {
            there.push((entry, icon));
            return false;
        }
        self.ask(
            What::Own(list.clone(), entry, key.0, px),
            Some(send.clone()),
        );
        true
    }
    fn ask(self: &Arc<Self>, what: What, asker: Asker) {
        let mut q = self.queue();
        q.jobs.push_front((Arc::new(what), asker));
        self.hire(q)
    }
    /// What is in sight and has no icon yet. It takes the place of what was
    /// in sight before.
    pub fn wanted(self: &Arc<Self>, own: Vec<::files::Iconless>, kinds: Vec<(Box<str>, u32)>) {
        let mut q = self.queue();
        q.jobs.retain(|(_, asker)| asker.is_some());
        let kinds = kinds.into_iter().map(|(k, px)| What::Kind(k, px));
        let own = own.into_iter().flat_map(|own| {
            let file = move |(entry, path)| What::Own(own.list.clone(), entry, path, own.px);
            own.files.into_iter().map(file)
        });
        for what in kinds.chain(own) {
            let asked = q.busy.iter().any(|b| b.is(&what)) || q.jobs.iter().any(|j| j.0.is(&what));
            if !asked {
                q.jobs.push_back((Arc::new(what), None))
            }
        }
        if !q.jobs.is_empty() {
            self.hire(q)
        }
    }
    /// Find the icons of these types when there is nothing better to do, for
    /// a window that is to come.
    pub fn learn(self: &Arc<Self>, kinds: &[&str], px: u32) {
        // Nobody listens for them, and they are remembered all the same.
        let (nobody, _) = mpsc::channel();
        let mut q = self.queue();
        for kind in kinds {
            let what = Arc::new(What::Kind((*kind).into(), px));
            q.jobs.push_back((what, Some(nobody.clone())))
        }
        self.hire(q)
    }
    fn hire(self: &Arc<Self>, mut q: MutexGuard<'_, Queue>) {
        while q.threads < THREADS && q.threads - q.busy.len() < q.jobs.len() {
            q.threads += 1;
            let icons = self.clone();
            let made = std::thread::Builder::new()
                .name("sable-files-icon".into())
                .spawn(move || icons.serve());
            if made.is_err() {
                q.threads -= 1;
                break;
            }
        }
        drop(q);
        self.bell.notify_all()
    }
    fn serve(&self) {
        let _apartment = Apartment::enter();
        let mut q = self.queue();
        loop {
            let Some((what, asker)) = q.jobs.pop_front() else {
                let (back, waited) = self
                    .bell
                    .wait_timeout_while(q, IDLE, |q| q.jobs.is_empty())
                    .unwrap_or_else(|e| e.into_inner());
                q = back;
                if waited.timed_out() && q.jobs.is_empty() {
                    q.threads -= 1;
                    return;
                }
                continue;
            };
            q.busy.push(what.clone());
            drop(q);
            let found = match &*what {
                What::Kind(ending, px) => Found::Kind(ending.clone(), *px, kind(ending, *px)),
                What::Own(list, entry, path, px) => {
                    let icon = own_icon(path, *px).map(Arc::new);
                    Found::Own(list.clone(), *entry, *px, icon)
                }
            };
            q = self.queue();
            q.busy.retain(|b| !Arc::ptr_eq(b, &what));
            if let (What::Own(list, entry, path, px), Found::Own(.., icon)) = (&*what, &found) {
                if q.kept.len() >= KEPT {
                    q.kept.clear()
                }
                let i = *entry as usize;
                let of = (list.time(i), list.size(i), icon.clone());
                q.kept.insert((path.clone(), *px), of);
            }
            drop(q);
            // Whoever asked may have gone on without it.
            let late = match asker {
                Some(asker) => asker.send(found).err().map(|e| e.0),
                None => Some(found),
            };
            if let Some(found) = late {
                self.post.send(News::Icon(found))
            }
            q = self.queue()
        }
    }
    /// Everything is asked anew, because the types or the size changed.
    pub fn forget(&self) {
        self.queue().kept.clear();
        forget_kinds()
    }
}
