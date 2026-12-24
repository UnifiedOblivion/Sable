//! The process of the windows, kept there while folders open in Sable.
//!
//! The Sable that runs holds a mark that Windows knows by name. As long as it
//! is held, the process of the windows does not end when its last window is
//! closed. The mark falls by itself when that Sable ends in any way, and the
//! process hears of it at once. A Sable without folders has neither the mark
//! nor the thread that holds it.
use super::show::{self, WINDOWS};
use platform_win::{pipe::End, Process};
use std::time::{Duration, Instant};
use windows::{
    core::HSTRING,
    Win32::{Foundation::*, System::Threading::*},
};

/// The process is started this long after Sable. Until then the PC is busy
/// with what else starts, and a folder that is opened starts it at once.
const FIRST: Duration = Duration::from_secs(2);
/// It is waited for as long as this.
const STARTS: Duration = Duration::from_secs(20);
/// Between one that ended and the next. One that ends again and again waits
/// longer each time, up to the second of these.
const PAUSE: (Duration, Duration) = (Duration::from_secs(1), Duration::from_secs(600));
/// One that lived this long did not end for something it always does.
const LIVED: Duration = Duration::from_secs(60);

/// What the mark of a Sable in this folder is called. Another version has
/// another one: after an update the old process hears that nobody keeps it,
/// and the next is of the new version.
fn mark() -> Option<HSTRING> {
    let name = show::name()?;
    let name = name.rsplit('\\').next()?;
    let version = env!("CARGO_PKG_VERSION");
    Some(HSTRING::from(format!(r"Local\{name}-kept-{version}")))
}
/// From when it is made until it is dropped, the process is there.
pub struct Ready(End);
impl Ready {
    pub fn new() -> Option<Self> {
        let (end, name) = (End::new().ok()?, mark()?);
        let ended = end.clone();
        let there = || {
            let id = WINDOWS.there(Instant::now() + STARTS)?;
            unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, id) }
                .ok()
                .map(Process)
        };
        std::thread::Builder::new()
            .name("files kept ready".into())
            .spawn(move || keep(&name, &ended, FIRST, there))
            .ok()?;
        Some(Self(end))
    }
}
impl Drop for Ready {
    fn drop(&mut self) {
        // The thread may be waiting for a process that does not answer, and
        // nobody waits for the thread.
        self.0.end()
    }
}
/// Hold the mark, and see that the process is there. Sleeps until one of
/// them ends.
fn keep(name: &HSTRING, end: &End, first: Duration, there: impl Fn() -> Option<Process>) {
    let Ok(held) = (unsafe { CreateMutexW(None, true, name) }).map(Process) else {
        return;
    };
    let mine = unsafe {
        // The Sable before this one may have ended without a word.
        GetLastError() != ERROR_ALREADY_EXISTS
            || [WAIT_OBJECT_0, WAIT_ABANDONED].contains(&WaitForSingleObject(held.0, 3000))
    };
    let millis = |time: Duration| time.as_millis() as u32;
    let (mut pause, mut next) = (first, PAUSE.0);
    while !end.comes_within(millis(pause)) {
        let from = Instant::now();
        if let Some(process) = there() {
            if end.comes_before(&process) {
                break;
            }
        }
        if from.elapsed() > LIVED {
            next = PAUSE.0
        }
        pause = next;
        next = (next * 2).min(PAUSE.1)
    }
    if mine {
        unsafe {
            let _ = ReleaseMutex(held.0);
        }
    }
}

/// A running Sable that keeps this process, as this process sees it.
pub struct Keeper(Process);
impl Keeper {
    /// Nothing where nobody does. That can change at any time.
    pub fn found() -> Option<Self> {
        Self::named(&mark()?)
    }
    fn named(name: &HSTRING) -> Option<Self> {
        let rights = SYNCHRONIZATION_SYNCHRONIZE | MUTEX_MODIFY_STATE;
        let keeper = Self(Process(unsafe { OpenMutexW(rights, false, name) }.ok()?));
        (!keeper.is_gone()).then_some(keeper)
    }
    /// Wakes the thread that waits for it when nobody keeps this process any
    /// more. That thread asks `is_gone` then.
    pub fn handle(&self) -> HANDLE {
        self.0 .0
    }
    pub fn is_gone(&self) -> bool {
        unsafe {
            let gone = WaitForSingleObject(self.0 .0, 0);
            // Whoever waits for a mark has it once it falls, and a Sable that
            // starts now wants it. So it is let go as often as it was got.
            while ReleaseMutex(self.0 .0).is_ok() {}
            [WAIT_OBJECT_0, WAIT_ABANDONED].contains(&gone)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        process::{Command, Stdio},
        sync::{
            atomic::{AtomicU32, Ordering::SeqCst},
            Arc,
        },
    };

    /// The process is there while it is kept, comes back when it ends, and
    /// hears when nobody keeps it any more.
    #[test]
    fn a_process_is_kept_until_nobody_wants_it() {
        let id = platform_win::agents::unique().unwrap();
        let name = HSTRING::from(format!(r"Local\sable-test-{id}"));
        assert!(Keeper::named(&name).is_none());
        let (end, starts) = (End::new().unwrap(), Arc::new(AtomicU32::new(0)));
        let (ended, count, held) = (end.clone(), starts.clone(), name.clone());
        let worker = std::thread::spawn(move || {
            keep(&held, &ended, Duration::ZERO, || {
                count.fetch_add(1, SeqCst);
                let mut child = Command::new("cmd")
                    .args(["/c", "exit"])
                    .stdin(Stdio::null())
                    .spawn()
                    .unwrap();
                let _ = child.wait();
                use std::os::windows::io::IntoRawHandle;
                Some(Process(HANDLE(child.into_raw_handle())))
            })
        });
        let until = |what: &str, is: &dyn Fn() -> bool| {
            let from = Instant::now();
            while !is() {
                assert!(from.elapsed() < Duration::from_secs(10), "{what}");
                std::thread::sleep(Duration::from_millis(5))
            }
        };
        until("it is kept", &|| Keeper::named(&name).is_some());
        let keeper = Keeper::named(&name).unwrap();
        assert!(!keeper.is_gone());
        until("it came back", &|| starts.load(SeqCst) >= 2);
        end.end();
        worker.join().unwrap();
        assert!(keeper.is_gone());
        assert!(Keeper::named(&name).is_none());
    }
    /// A Sable that is ended in the middle says nothing. Windows does.
    #[test]
    fn a_mark_falls_with_whoever_held_it() {
        let id = platform_win::agents::unique().unwrap();
        let name = HSTRING::from(format!(r"Local\sable-test-{id}"));
        let held = name.clone();
        let (tell, told) = std::sync::mpsc::channel();
        let holds = std::thread::spawn(move || {
            let mutex = unsafe { CreateMutexW(None, true, &held) }.map(Process);
            tell.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(50));
            // Its handle stays with the process, as after a fault.
            std::mem::forget(mutex.unwrap())
        });
        told.recv().unwrap();
        let keeper = Keeper::named(&name).unwrap();
        holds.join().unwrap();
        assert!(keeper.is_gone());
    }
}
