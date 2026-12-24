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
use super::*;
use windows::core::{w, PCWSTR};

/// Shorter than this is no waiting, for a person.
const MOMENT: u32 = 300;
/// One that hangs in there may not hold up everybody else for ever.
const PATIENCE: u32 = 60_000;

/// It is the turn of this thread, until this goes.
pub struct Turn(Option<Process>);
impl Turn {
    /// Blocks until it is. `waits` is called once, when that takes longer than
    /// a moment.
    pub fn take(waits: impl FnOnce()) -> Self {
        Self::of(w!("Local\\Sable-windows-file-engine"), waits)
    }
    fn of(name: PCWSTR, waits: impl FnOnce()) -> Self {
        let Ok(mutex) = (unsafe { CreateMutexW(None, false, name) }).map(Process) else {
            return Self(None);
        };
        // Whoever had it may be gone without a word. Then it is ours as well.
        let ours = |ms| {
            let how = unsafe { WaitForSingleObject(mutex.0, ms) };
            matches!(how, WAIT_OBJECT_0 | WAIT_ABANDONED)
        };
        let mine = ours(MOMENT) || {
            waits();
            ours(PATIENCE)
        };
        Self(mine.then_some(mutex))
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

    /// One after the other, whoever waits says so, and one that is gone with
    /// its turn holds nobody up.
    #[test]
    fn one_at_a_time() {
        // Not the real one, which somebody else may have just now.
        const NAME: PCWSTR = w!("Local\\Sable-test-of-turns");
        let (has, had) = channel();
        let first = std::thread::spawn(move || {
            let turn = Turn::of(NAME, || ());
            has.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(MOMENT as u64 * 2));
            // Its thread ends without giving it back.
            std::mem::forget(turn);
        });
        had.recv().unwrap();
        let (begun, mut said) = (Instant::now(), 0);
        let turn = Turn::of(NAME, || said += 1);
        let took = begun.elapsed().as_millis() as u32;
        assert!(turn.0.is_some() && said == 1, "{said}");
        assert!((MOMENT..PATIENCE / 2).contains(&took), "{took} ms");
        first.join().unwrap();
        drop(turn);
        drop(Turn::of(NAME, || panic!("nobody has it")));
    }
}
