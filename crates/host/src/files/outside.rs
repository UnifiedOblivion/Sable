//! A folder that somebody outside asks for, and waits for only so long. Then
//! it is opened elsewhere, and a window that still came would be the second
//! one. So whoever asks and the window agree on one answer: right before the
//! window becomes visible it is taken, or it is too late for good.
use super::{ask::Ask, News, Post};
use std::{
    sync::{Arc, Condvar, Mutex, MutexGuard},
    time::Instant,
};
use windows::Win32::Foundation::HWND;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    Open,
    /// By this window.
    Shown(isize),
    /// Not now, and not later.
    No,
}
pub struct Asked {
    by: Instant,
    answer: Mutex<Answer>,
    bell: Condvar,
}
impl Asked {
    pub fn new(by: Instant) -> Arc<Self> {
        Arc::new(Self {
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
            *answer = Answer::Shown(window.0 as isize)
        } else {
            *answer = Answer::No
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
        while *answer == Answer::Open {
            let left = self.by.saturating_duration_since(Instant::now());
            if left.is_zero() {
                *answer = Answer::No
            } else {
                let woken = self.bell.wait_timeout(answer, left);
                answer = woken.unwrap_or_else(|e| e.into_inner()).0
            }
        }
        match *answer {
            Answer::Shown(window) => Some(window),
            _ => None,
        }
    }
}
impl Post {
    /// Show something in a window of its own, by then at the latest. The
    /// answer is the window. Nothing means that none comes, now or later. For
    /// any thread but the one of the windows.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the pipe of the take-over track asks here")
    )]
    pub fn show(&self, ask: Ask, by: Instant) -> Option<isize> {
        let asked = Asked::new(by);
        self.send(News::Ask(ask, asked.clone()));
        asked.wait()
    }
}
