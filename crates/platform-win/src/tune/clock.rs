//! What is due later: a screen that goes back, a PC that may sleep again, a
//! shutdown in half an hour. The thread is there while something is due and
//! ends with the last of it.
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Undo this change.
    Return(u64),
    /// Let the PC sleep again.
    Awake,
    ShutDown,
}
struct Due {
    list: Vec<(Key, Instant)>,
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
    due.list.push((key, Instant::now() + after));
    if !due.runs {
        due.runs = std::thread::Builder::new()
            .name("sable-due".into())
            .spawn(run)
            .is_ok();
    }
    BELL.notify_all()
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
        .map(|(_, at)| at.saturating_duration_since(Instant::now()))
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
        let now = Instant::now();
        if let Some(i) = held.list.iter().position(|(_, at)| *at <= now) {
            let (key, _) = held.list.swap_remove(i);
            // Never under the lock: what is done may ask for the clock.
            drop(held);
            ring(key);
            held = due();
            continue;
        }
        let Some(next) = held.list.iter().map(|(_, at)| *at).min() else {
            held.runs = false;
            return;
        };
        held = BELL
            .wait_timeout(held, next - now)
            .unwrap_or_else(|e| e.into_inner())
            .0;
    }
}
fn ring(key: Key) {
    match key {
        #[cfg(test)]
        Key::Return(n) if n >= tests::MINE => tests::RUNG
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(n),
        Key::Return(change) => super::returned(change),
        Key::Awake => super::doors::rest(),
        Key::ShutDown => {
            super::doors::shut_down_now();
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    /// Numbers no journal has, for this test alone.
    pub const MINE: u64 = 1 << 40;
    pub static RUNG: Mutex<Vec<u64>> = Mutex::new(vec![]);
    /// There is one clock. Tests that look at it take turns.
    pub static ONE: Mutex<()> = Mutex::new(());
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
        let end = Instant::now() + Duration::from_secs(5);
        while (due().runs || RUNG.lock().unwrap().len() < 2) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(*RUNG.lock().unwrap(), [MINE + 2, MINE + 1]);
        assert!(!due().runs, "a thread is left with nothing to do");
    }
}
