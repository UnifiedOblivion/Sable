//! The Recycle Bin of the Dock, for whoever uses Files.
//!
//! The page that empties it is the question of the engine: that counts what is
//! in there as soon as the page opens, and a yes is to just this. What comes
//! into the bin afterwards stays. Until it has counted, the page says what the
//! Dock knows. If that was not right and somebody was quick, the Notch asks
//! once more.
//!
//! Files that are dropped on its tile go there by the engine too, so that no
//! window of Windows' stands in the way of every other job.
use super::*;
use crate::files::jobs::Ask as Wish;
use ::files::words::{items, size};

pub(super) struct Page {
    number: u128,
    /// Yes was said, to so many things of that size.
    agreed: Option<(u64, u64)>,
}
impl Work {
    /// Nobody is told of this one: the page in the menu asks it, or was closed
    /// without a yes.
    pub(super) fn is_quiet(&self, number: u128) -> bool {
        let asks = self.bin.as_ref().is_some_and(|b| b.number == number);
        asks || self.quiet.contains(&number)
    }
    /// A quiet one is over. True when there is still somebody to tell of it.
    pub(super) fn bin_is_over(&mut self, number: u128) -> bool {
        let agreed = self.bin.take_if(|b| b.number == number);
        self.quiet.retain(|n| *n != number);
        agreed.is_some_and(|b| b.agreed.is_some())
    }
    /// What the engine asks: the number of the question, how many things and
    /// how large they are.
    fn bin_asks(&self) -> Option<(u32, u64, u64)> {
        let job = self.job(self.bin.as_ref()?.number)?;
        job.questions().iter().find_map(|q| match q.clash {
            Clash::EmptyBin(count, bytes) => Some((q.id, count.into(), bytes)),
            _ => None,
        })
    }
}

impl App {
    /// Files were dropped on the bin's tile. What it cannot take is asked on
    /// the Notch, while the other jobs go on, and there it is taken back.
    pub fn bin_takes(&mut self, files: Vec<PathBuf>) {
        if let Some(jobs) = self.files_jobs() {
            jobs.ask(Wish::Recycle(files));
        }
    }
    /// The page that empties the bin opens.
    pub fn bin_opens(&mut self) {
        if !self.uses_files() {
            return;
        }
        self.bin_closes();
        let Some(jobs) = self.files_jobs() else {
            return;
        };
        let number = jobs.ask(Wish::EmptyBin(None));
        self.deeds.files.bin = Some(Page {
            number,
            agreed: None,
        })
    }
    /// It was closed without a yes.
    fn bin_closes(&mut self) {
        let work = &mut self.deeds.files;
        let Some(page) = work.bin.take() else { return };
        // Somebody may have said yes to it in a window of Files.
        let open = work.job(page.number).is_some_and(|j| !j.begun);
        if let Some(jobs) = work.jobs.as_mut().filter(|_| open) {
            jobs.cancel(page.number);
            work.quiet.push(page.number)
        }
    }
    /// How much the page says that would go.
    pub fn bin_holds(&self) -> String {
        match self.deeds.files.bin_asks() {
            Some((_, count, bytes)) => {
                let mut text = items(count as usize);
                text.push_str(", ");
                size(bytes, &mut text);
                text
            }
            None => self.items.bin.count(),
        }
    }
    /// Yes, to what the page said.
    pub fn bin_empties(&mut self) {
        if self.deeds.files.bin.is_none() {
            self.bin_opens()
        }
        let said = self.deeds.files.bin_asks().map(|asks| (asks.1, asks.2));
        let bin = self.items.bin;
        let said = said.unwrap_or((bin.items, bin.bytes));
        let work = &mut self.deeds.files;
        if let Some(page) = &mut work.bin {
            page.agreed = Some(said);
            self.bin_tick()
        }
    }
    /// The page and its job come together again.
    pub(super) fn bin_tick(&mut self) {
        let work = &mut self.deeds.files;
        let Some((number, agreed)) = work.bin.as_ref().map(|b| (b.number, b.agreed)) else {
            return;
        };
        let asks = work.bin_asks();
        let Some(said) = agreed else {
            let holds = self.bin_holds();
            let menu = self.popup.as_mut();
            match menu.and_then(|m| m.empties(&holds)) {
                Some(new) => self.menu.dirty |= new,
                None => self.bin_closes(),
            }
            return;
        };
        // From here on it is a job like any other. Where there is more or less
        // than was said, or something else, its question is still open.
        if let Some((id, count, bytes)) = asks {
            work.bin = None;
            let same = (count, bytes) == said;
            if let Some(jobs) = work.jobs.as_mut().filter(|_| same) {
                jobs.answer(number, vec![(id, Reply::Yes)])
            }
        } else if work.job(number).is_none_or(|j| j.begun) {
            work.bin = None
        }
    }
}
