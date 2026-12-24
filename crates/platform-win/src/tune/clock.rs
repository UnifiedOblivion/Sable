//! What is due later: a screen that goes back, a PC that may sleep again, a
//! shutdown in half an hour. The thread is there while something is due and
//! ends with the last of it.
use super::News;
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;
use windows::Win32::System::SystemInformation::GetTickCount64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Undo this change.
    Return(u64),
    /// Let the PC sleep again.
    Awake,
    /// Say that the PC is about to shut down.
    Warn,
    ShutDown,
}
/// How long the person can still say no to a shutdown.
const WARNS: Duration = Duration::from_secs(60);
/// A shutdown that is later than this was slept through. Whoever is at the PC
/// by then has begun something new.
const LATE: Duration = Duration::from_secs(60);
/// A wait does not count the time a PC sleeps. While a shutdown is due the
/// clock is looked at this often, and what was slept through is found soon.
const LOOK: Duration = Duration::from_secs(30);

/// Since Windows started, with the time it slept.
fn now() -> Duration {
    let now = Duration::from_millis(unsafe { GetTickCount64() });
    #[cfg(test)]
    let now = now + *tests::SLEPT.lock().unwrap_or_else(|e| e.into_inner());
    now
}
struct Due {
    list: Vec<(Key, Duration)>,
    runs: bool,
}
static DUE: Mutex<Due> = Mutex::new(Due {
    list: vec![],
    runs: false,
});
static BELL: Condvar = Condvar::new();
fn due() -> MutexGuard<'static, Due> {
    DUE.lock().unwrap_or_else(|e| e.into_inner())
}
/// Do this after so long. A second time for the same key moves it.
pub fn at(key: Key, after: Duration) {
    let mut due = due();
    due.list.retain(|(k, _)| *k != key);
    due.list.push((key, now() + after));
    if !due.runs {
        due.runs = std::thread::Builder::new()
            .name("sable-due".into())
            .spawn(run)
            .is_ok();
    }
    BELL.notify_all()
}
/// A shutdown, and the word of it a minute before.
pub fn shut_down_in(after: Duration) {
    cancel(Key::Warn);
    at(Key::ShutDown, after);
    if after > WARNS {
        at(Key::Warn, after - WARNS)
    }
}
/// False when it was not due any more.
pub fn cancel(key: Key) -> bool {
    let mut due = due();
    let before = due.list.len();
    due.list.retain(|(k, _)| *k != key);
    BELL.notify_all();
    due.list.len() < before
}
/// How long until this, when it is due at all.
pub fn left(key: Key) -> Option<Duration> {
    due()
        .list
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, at)| at.saturating_sub(now()))
}
/// Everything that is due, taken off the list.
pub fn take() -> Vec<Key> {
    let list = std::mem::take(&mut due().list);
    BELL.notify_all();
    list.into_iter().map(|(k, _)| k).collect()
}
fn run() {
    let mut held = due();
    loop {
        // The one that was due first. After a sleep it can be several.
        let first = (0..held.list.len()).min_by_key(|i| held.list[*i].1);
        let Some(i) = first else {
            held.runs = false;
            return;
        };
        let (key, at) = held.list[i];
        let now = now();
        if at <= now {
            held.list.swap_remove(i);
            // Never under the lock: what is done may ask for the clock.
            drop(held);
            ring(key, now - at);
            held = due();
            continue;
        }
        let slept = held.list.iter().any(|(k, _)| *k == Key::ShutDown);
        let wait = if slept { LOOK } else { Duration::MAX };
        held = BELL
            .wait_timeout(held, wait.min(at - now))
            .unwrap_or_else(|e| e.into_inner())
            .0;
    }
}
fn ring(key: Key, late: Duration) {
    match key {
        #[cfg(test)]
        Key::Return(n) if n >= tests::MINE => tests::RUNG
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(n),
        Key::Return(change) => super::returned(change),
        Key::Awake => super::doors::rest(),
        // Both of them are late then.
        Key::Warn if late > WARNS + LATE => {
            cancel(Key::ShutDown);
            super::tell(News::Missed)
        }
        // The minute is a whole one, however long the PC slept before it.
        Key::Warn => {
            at(Key::ShutDown, WARNS);
            super::tell(News::Leaves)
        }
        Key::ShutDown if late > LATE => super::tell(News::Missed),
        Key::ShutDown => {
            super::doors::shut_down_now();
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::time::Instant;
    /// Numbers no journal has, for this test alone.
    pub const MINE: u64 = 1 << 40;
    pub static RUNG: Mutex<Vec<u64>> = Mutex::new(vec![]);
    /// What was told of a shutdown.
    pub static TOLD: Mutex<Vec<News>> = Mutex::new(vec![]);
    /// There is one clock. Tests that look at it take turns.
    pub static ONE: Mutex<()> = Mutex::new(());
    fn until(so: impl Fn() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(5);
        while !so() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        so()
    }
    #[test]
    fn what_is_due_is_done_once_in_order_and_the_thread_ends() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let key = |n| Key::Return(MINE + n);
        at(key(1), Duration::from_millis(60));
        at(key(2), Duration::from_millis(20));
        at(key(3), Duration::from_millis(40));
        assert!(left(key(1)).is_some_and(|t| t <= Duration::from_millis(60)));
        assert!(cancel(key(3)), "it was still due");
        assert!(!cancel(key(3)), "and is not any more");
        until(|| !due().runs && RUNG.lock().unwrap().len() >= 2);
        assert_eq!(*RUNG.lock().unwrap(), [MINE + 2, MINE + 1]);
        assert!(!due().runs, "a thread is left with nothing to do");
    }
    /// How long the PC has slept so far, as this process is to see it.
    pub static SLEPT: Mutex<Duration> = Mutex::new(Duration::ZERO);
    fn slept(long: Duration) {
        *SLEPT.lock().unwrap() += long;
        BELL.notify_all();
    }
    #[test]
    fn a_shutdown_is_announced_and_one_that_was_slept_through_is_dropped() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let told = || std::mem::take(&mut *TOLD.lock().unwrap());
        told();
        shut_down_in(Duration::from_secs(3600));
        assert!(left(Key::Warn).is_some_and(|t| t <= Duration::from_secs(3540)));
        // Half an hour of sleep changes nothing but what is left.
        slept(Duration::from_secs(1800));
        std::thread::sleep(Duration::from_millis(50));
        assert!(told().is_empty() && left(Key::Warn).is_some());
        // It wakes in the last minute, and that minute is a whole one.
        slept(Duration::from_secs(1780));
        assert!(until(|| left(Key::Warn).is_none()));
        assert!(until(
            || left(Key::ShutDown).is_some_and(|t| t.as_secs() >= 58)
        ));
        assert_eq!(told(), [News::Leaves]);
        // It falls asleep within that minute, and it is morning.
        slept(Duration::from_secs(3 * 3600));
        assert!(until(|| left(Key::ShutDown).is_none()));
        assert!(until(|| *TOLD.lock().unwrap() == [News::Missed]));
        told();
        // The whole of it was slept through: one word, and no shutdown.
        shut_down_in(Duration::from_secs(3600));
        slept(Duration::from_secs(4 * 3600));
        assert!(until(|| !due().runs), "it is still due");
        assert_eq!(told(), [News::Missed]);
    }
}
