//! One thread at a time in Windows' own file engine, over all processes of
//! Sable.
//!
//! When Windows renames, moves, deletes or brings back a file, it also goes
//! through Explorer's list for Quick access. That list has one lock for the
//! whole PC. Whoever writes waits up to 30 seconds for each reader, and the
//! place of a reader that was ended in the middle stays taken for as long as
//! anybody has the lock open. One of ours after the other lets go of it in
//! between, and then it is whole again. Several beside each other never do,
//! and every rename on the PC stands still with them (measured 2026-12-24).
//!
//! A copy does not touch the list and needs no turn: nobody waits for a large
//! one. Nor does anything Sable does without that engine.
//!
//! There is no longest wait. Whoever has the turn may have a question of
//! Windows on the screen, for an administrator say, and nobody knows when it
//! is answered. To go in beside it is what the turn is there to prevent, and
//! once several had waited in vain, all of them were inside and the lock never
//! came to rest (seen 2026-12-24). So whoever waits says so, can be told to
//! give up at any moment, and goes on when the other one is done or gone.
use super::*;
use windows::core::{w, PCWSTR};

/// Shorter than this is no waiting, for a person.
const MOMENT: u32 = 300;
/// How often whoever waits is asked whether to wait on.
const LOOK: u32 = 100;

/// It is the turn of this thread, until this goes.
pub struct Turn(Option<Process>);
impl Turn {
    /// Blocks until it is. When that takes longer than a moment, `waits_on` is
    /// asked, again and again. Nothing when it says no.
    pub fn take(waits_on: impl FnMut() -> bool) -> Option<Self> {
        Self::of(w!("Local\\Sable-windows-file-engine"), waits_on)
    }
    fn of(name: PCWSTR, mut waits_on: impl FnMut() -> bool) -> Option<Self> {
        let Ok(mutex) = (unsafe { CreateMutexW(None, false, name) }).map(Process) else {
            return Some(Self(None));
        };
        let mut wait = MOMENT;
        loop {
            let how = unsafe { WaitForSingleObject(mutex.0, wait) };
            // Whoever had it may be gone without a word. Then it is ours as
            // well.
            if matches!(how, WAIT_OBJECT_0 | WAIT_ABANDONED) {
                return Some(Self(Some(mutex)));
            }
            // Nobody can wait for it, so it keeps nobody out.
            if how != WAIT_TIMEOUT {
                return Some(Self(None));
            }
            if !waits_on() {
                return None;
            }
            wait = LOOK
        }
    }
}
impl Drop for Turn {
    fn drop(&mut self) {
        if let Some(mutex) = &self.0 {
            let _ = unsafe { ReleaseMutex(mutex.0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc::channel, time::*};

    /// One after the other, whoever waits is asked meanwhile, and one that is
    /// gone with its turn holds nobody up.
    #[test]
    fn one_at_a_time() {
        // Not the real one, which somebody else may have just now.
        const NAME: PCWSTR = w!("Local\\Sable-test-of-turns");
        let (has, had) = channel();
        let first = std::thread::spawn(move || {
            let turn = Turn::of(NAME, || true).unwrap();
            has.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(MOMENT as u64 * 2));
            // Its thread ends without giving it back.
            std::mem::forget(turn);
        });
        had.recv().unwrap();
        let (begun, mut asked) = (Instant::now(), 0);
        let turn = Turn::of(NAME, || {
            asked += 1;
            true
        });
        let took = begun.elapsed().as_millis() as u32;
        assert!(turn.as_ref().is_some_and(|t| t.0.is_some()) && asked > 0);
        assert!(took >= MOMENT, "{took} ms");
        first.join().unwrap();
        drop(turn);
        assert!(Turn::of(NAME, || panic!("nobody has it")).is_some());
    }
    /// Whoever waits can be told to give up, and has nothing after that.
    #[test]
    fn a_wait_can_be_given_up() {
        const NAME: PCWSTR = w!("Local\\Sable-test-of-waits");
        let first = Turn::of(NAME, || true).unwrap();
        let waits = std::thread::spawn(|| {
            let mut asked = 0;
            let turn = Turn::of(NAME, || {
                asked += 1;
                asked < 3
            });
            (turn.is_none(), asked)
        });
        assert_eq!(waits.join().unwrap(), (true, 3));
        drop(first);
        assert!(Turn::of(NAME, || panic!("nobody has it")).is_some());
    }
    /// However long somebody has it, nobody goes in beside them.
    #[test]
    #[ignore = "takes more than a minute"]
    fn nobody_goes_in_beside_another() {
        const NAME: PCWSTR = w!("Local\\Sable-test-of-patience");
        let first = Turn::of(NAME, || true).unwrap();
        std::thread::scope(|s| {
            let second = s.spawn(|| Turn::of(NAME, || true).is_some());
            std::thread::sleep(Duration::from_secs(63));
            assert!(!second.is_finished(), "two are inside");
            drop(first);
            assert!(second.join().unwrap())
        })
    }
}
