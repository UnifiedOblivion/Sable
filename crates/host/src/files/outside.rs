//! Something that somebody outside asks for, and waits for only so long. Then
//! it is opened elsewhere, and a window that still came would be the second
//! one. So whoever asks and the window agree on one answer.
//!
//! Right before the window becomes visible it says so, and right after that
//! it says that it is. In between whoever asked waits a moment longer. The
//! one that is first with the next word has it: a window that nobody waits
//! for any more goes again.
use super::{
    super::files::{
        serve::{Errand, Serving},
        show,
    },
    ask::Ask,
    News, Post,
};
use std::{
    sync::{Arc, Condvar, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use windows::Win32::Foundation::HWND;

/// What Windows needs to make a window visible, on a busy PC.
const COMES: Duration = Duration::from_millis(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    Open,
    /// This window is becoming visible.
    Comes(isize),
    /// By this window.
    Shown(isize),
    /// Not now, and not later.
    No,
}
pub struct Asked {
    pub number: u128,
    pub by: Instant,
    answer: Mutex<Answer>,
    bell: Condvar,
}
impl Asked {
    pub fn new(Errand { number, by }: Errand) -> Arc<Self> {
        Arc::new(Self {
            number,
            by,
            answer: Mutex::new(Answer::Open),
            bell: Condvar::new(),
        })
    }
    fn answer(&self) -> MutexGuard<'_, Answer> {
        self.answer.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// The last word before a window becomes visible. False when it may not.
    pub fn may_show(&self, window: HWND) -> bool {
        let mut answer = self.answer();
        if *answer == Answer::Open && Instant::now() < self.by {
            *answer = Answer::Comes(window.0 as isize)
        } else {
            *answer = Answer::No
        }
        self.bell.notify_all();
        *answer != Answer::No
    }
    /// The window that might come is visible now. False when nobody has
    /// waited for it.
    pub fn is_shown(&self) -> bool {
        let mut answer = self.answer();
        if let Answer::Comes(window) = *answer {
            *answer = Answer::Shown(window)
        }
        self.bell.notify_all();
        *answer != Answer::No
    }
    /// It cannot be shown.
    pub fn refuse(&self) {
        *self.answer() = Answer::No;
        self.bell.notify_all()
    }
    /// Nobody waits for it any more, so no window need be made.
    pub fn is_over(&self) -> bool {
        *self.answer() == Answer::No || Instant::now() >= self.by
    }
    /// Blocks until there is an answer, or it is too late for one.
    pub fn wait(&self) -> Option<isize> {
        let mut answer = self.answer();
        loop {
            let end = match *answer {
                Answer::Open => self.by,
                Answer::Comes(_) => self.by + COMES,
                Answer::Shown(window) => return Some(window),
                Answer::No => return None,
            };
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                *answer = Answer::No;
                return None;
            }
            let woken = self.bell.wait_timeout(answer, left);
            answer = woken.unwrap_or_else(|e| e.into_inner()).0
        }
    }
}
impl Post {
    /// Show something in a window, in time. The answer is the window. Nothing
    /// means that none comes, now or later. For any thread but the one of the
    /// windows.
    pub fn show(&self, ask: Ask, errand: Errand) -> Option<isize> {
        let asked = Asked::new(errand);
        self.send(News::Ask(ask, asked.clone()));
        asked.wait()
    }
    /// Answer whoever asks this process for a window. Nothing where another
    /// process does that already.
    pub fn serve(&self) -> Option<Serving> {
        let post = self.clone();
        let show = move |ask: &Ask, errand: Errand| post.show(ask.clone(), errand);
        Serving::first(show::name()?, Arc::new(show))
    }
}

/// Whoever asked and the window, one word after the other, whatever the time.
#[test]
fn there_is_one_answer_and_both_have_it() {
    let window = HWND(7 as _);
    let after = |ms| Errand::within(Duration::from_millis(ms));
    // In time, and the word comes a little after it.
    let asked = Asked::new(after(40));
    std::thread::scope(|s| {
        let waits = s.spawn(|| asked.wait());
        std::thread::sleep(Duration::from_millis(20));
        assert!(asked.may_show(window));
        std::thread::sleep(Duration::from_millis(40));
        assert!(asked.is_shown());
        assert_eq!(waits.join().unwrap(), Some(7))
    });
    // It hangs while it becomes visible. It has to go when it goes on.
    let asked = Asked::new(after(10));
    assert!(asked.may_show(window));
    assert_eq!(asked.wait(), None);
    assert!(!asked.is_shown() && !asked.may_show(window));
    // Too late, and refused.
    let asked = Asked::new(after(0));
    assert!(!asked.may_show(window) && asked.is_over());
    assert_eq!(asked.wait(), None);
    let asked = Asked::new(after(5000));
    asked.refuse();
    assert_eq!((asked.wait(), asked.is_over()), (None, true))
}
