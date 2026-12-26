//! Files on their way to another program and from one, as the windows see it:
//! what is given to the clipboard, what is pasted, and what is said while
//! another program takes its time.
use super::{
    clip::{Got, Pasted},
    spool::{self, Far, Fault, Spool},
    *,
};
use ::files::Doing;
use platform_win::{clipboard, exchange};
use std::sync::atomic::Ordering::Relaxed;

/// Something another program is asked for, until it is here.
pub struct Take {
    pub number: u128,
    pub by: By,
    pub since: f64,
    pub far: Arc<Far>,
    /// Nobody is asked: these are shortcuts that are being written.
    own: bool,
    /// Nothing came of it, and why.
    lost: Option<String>,
}
impl Take {
    pub fn is_lost(&self) -> bool {
        self.lost.is_some()
    }
    fn who(&self) -> Option<String> {
        let who = self.far.who.lock();
        who.unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub fn line(&self) -> Doing {
        let who = self.who();
        let (got, all) = (self.far.got.load(Relaxed), self.far.all.load(Relaxed));
        let mut d = Doing {
            number: self.number,
            ..Default::default()
        };
        if let Some(lost) = &self.lost {
            d.what = lost.clone();
            d.loud = true;
            d.steps.push((Step::Close, said_as::CLOSE.into()));
            return d;
        }
        d.what = match self.own {
            true => said_as::LINKS.into(),
            false => said_as::takes(who.as_deref(), got > 0),
        };
        d.steps.push((Step::Cancel, said_as::CANCEL.into()));
        if got > 0 {
            d.far = said_as::so_much(got, all);
            d.share = (all > 0).then(|| (got as f64 / all as f64).min(1.) as f32)
        }
        d
    }
}
fn lost(why: &Fault, who: Option<&str>) -> Option<String> {
    Some(match why {
        Fault::Ended => return None,
        Fault::NoRoom => said_as::trouble(&Trouble::Full),
        Fault::Broke => said_as::broke(who),
        Fault::Nowhere => said_as::nowhere(who),
        Fault::Name(name) => said_as::bad_name(who, name),
        Fault::Kept(code) => said_as::trouble(&Trouble::Other(*code)),
    })
}

impl Manager {
    /// Where files lie until the engine moves them to their place.
    pub(super) fn spool(&self) -> Option<Spool> {
        Some(Spool::beside(self.moving.as_ref()?.jobs.home()))
    }
    /// Somebody has copied something, here or elsewhere.
    pub fn clip_changed(&self) {
        if let Some(moving) = &self.moving {
            moving.clip.look()
        }
    }
    /// These are cut now. They stand there faded in every window.
    pub fn cut_is(&mut self, seq: u32, cut: clip::Cut) {
        if seq != clipboard::sequence() || self.shared.borrow().cut == cut {
            return;
        }
        self.shared.borrow_mut().cut = cut;
        for w in &mut self.windows {
            w.files.mark_cut();
            w.dirty = true
        }
    }
    pub(super) fn give(&mut self, hwnd: HWND, files: Vec<PathBuf>, cut: bool) {
        if let Some(moving) = self.moving.as_mut().filter(|_| !files.is_empty()) {
            moving.clip.give(hwnd.0 as isize, files, cut)
        }
    }
    /// Another program has pasted files that were cut here, and leaves it to
    /// us to remove them. They go to the bin, for it may be wrong.
    pub fn are_taken(&mut self, left: Vec<PathBuf>) {
        if !left.is_empty() {
            self.begin(By::default(), Ask::Recycle(left), Mine::default())
        }
    }
    /// Ask another program for something. What comes of it is told by the
    /// number.
    pub(super) fn begin_take(&mut self, by: By) -> Option<(u128, Arc<Far>)> {
        let number = windows::core::GUID::new().ok()?.to_u128();
        let far: Arc<Far> = Default::default();
        self.moving.as_mut()?.takes.push(Take {
            number,
            by,
            since: now(),
            far: far.clone(),
            own: false,
            lost: None,
        });
        Some((number, far))
    }
    /// It is no other program that takes its time.
    pub(super) fn is_our_own(&mut self, number: u128) {
        let takes = self.moving.iter_mut().flat_map(|m| &mut m.takes);
        for take in takes.filter(|t| t.number == number) {
            take.own = true
        }
    }
    /// It is not here yet, and somebody still wants it.
    pub(super) fn is_taking(&self, number: u128) -> bool {
        let mut takes = self.moving.iter().flat_map(|m| &m.takes);
        takes.any(|t| t.number == number && !t.is_lost())
    }
    pub(super) fn paste(&mut self, hwnd: HWND, to: PathBuf) {
        let by = self.by(hwnd);
        let (Some(spool), Some((number, far))) = (self.spool(), self.begin_take(by)) else {
            return;
        };
        if let Some(moving) = &self.moving {
            moving.clip.paste(number, to, spool, far)
        }
    }
    /// What another program was asked for is here, or will not come.
    pub fn pasted(&mut self, p: Pasted) {
        let Some(moving) = &mut self.moving else {
            return;
        };
        let Some(i) = moving.takes.iter().position(|t| t.number == p.number) else {
            // Nobody waits for it any more.
            return spool::let_go(match p.got {
                Got::Made(files, _) | Got::Links(files) => files,
                _ => vec![],
            });
        };
        let by = moving.takes[i].by;
        if let Got::Lost(why) = &p.got {
            match lost(why, moving.takes[i].who().as_deref()) {
                Some(text) => moving.takes[i].lost = Some(text),
                None => drop(moving.takes.remove(i)),
            }
            return self.line_up(true);
        }
        if matches!(p.got, Got::Made(..)) {
            // Before it goes: whoever waits for that looks here then.
            moving.takes[i].far.here.store(true, Relaxed)
        }
        moving.takes.remove(i);
        match p.got {
            Got::Files(files, moves) => self.bring(by, files, p.to, moves, p.seq, None),
            Got::Links(files) => {
                let mine = Mine {
                    own: Own::Both,
                    spooled: true,
                    links: true,
                    ..Default::default()
                };
                self.begin(by, Ask::Move(files, p.to), mine)
            }
            Got::Made(files, new) => {
                let mine = Mine {
                    new,
                    own: if new { Own::Both } else { Own::None },
                    spooled: true,
                    ..Default::default()
                };
                self.begin(by, Ask::Move(files, p.to), mine)
            }
            Got::Nothing => self.note(HWND(by.window as _), said_as::NOTHING.into()),
            Got::Lost(_) => {}
        }
        self.line_up(true)
    }
    /// Files that lie on a drive come into a folder. What is copied to where
    /// it is gets a number.
    pub(super) fn bring(
        &mut self,
        by: By,
        files: Vec<PathBuf>,
        to: PathBuf,
        moves: bool,
        cut: Option<u32>,
        kept: Option<Arc<drops::Kept>>,
    ) {
        if moves {
            let mine = Mine {
                cut,
                kept,
                ..Default::default()
            };
            return self.begin(by, Ask::Move(files, to), mine);
        }
        let here = jobs::key(&to);
        let is_here = |p: &PathBuf| p.parent().is_some_and(|p| jobs::key(p) == here);
        let (beside, others): (Vec<_>, Vec<_>) = files.into_iter().partition(is_here);
        for (files, both) in [(others, false), (beside, true)] {
            if !files.is_empty() {
                let mine = Mine {
                    kept: kept.clone(),
                    ..Default::default()
                };
                self.begin(by, Ask::Copy(files, to.clone(), both), mine)
            }
        }
    }
    /// A job with files of the spool or of the clipboard is over.
    pub(super) fn settle_take(
        &mut self,
        cut: Option<u32>,
        spooled: Option<Ask>,
        did: Option<&Did>,
    ) {
        if let (Some(seq), Some(moving)) = (cut, &self.moving) {
            if did.is_some_and(|d| !d.was.is_empty()) {
                moving.clip.is_settled(seq)
            }
        }
        if let Some(Ask::Move(files, _)) = spooled {
            // What the user left out is kept by nobody.
            let gone = |f: &PathBuf| did.is_some_and(|d| d.was.contains(f));
            spool::let_go(files.into_iter().filter(|f| !gone(f)).collect())
        }
    }
    /// Something was pressed in the line of a take. False where the number is
    /// that of a job.
    pub(super) fn step_of_take(&mut self, number: u128) -> bool {
        let Some(moving) = &mut self.moving else {
            return false;
        };
        let Some(i) = moving.takes.iter().position(|t| t.number == number) else {
            return false;
        };
        // It may wait for a program that never answers, and is not waited for.
        moving.takes.remove(i).far.stop.store(true, Relaxed);
        self.line_up(true);
        true
    }
    /// Files or something that becomes one lies on the clipboard.
    pub(super) fn can_paste() -> bool {
        exchange::holds()
    }
}
