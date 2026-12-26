//! How a process with other makers' code in it ends. Nobody in there is asked
//! to put itself away, for that is where it would hang.
//!
//! It is never ended in its first second. Windows still sets itself up in it
//! then, and may have a lock that every program on this PC shares. One that is
//! ended with a place in the lock of Quick access has every rename wait half a
//! minute, in all of them. The guest itself does not read that list
//! (`tests/places.rs`), and nobody knows of those who are loaded into it.
use platform_win::Process;
use std::{
    os::windows::io::{AsRawHandle, OwnedHandle},
    sync::LazyLock,
    time::{Duration, Instant},
};
use windows::{
    core::{Result, PCWSTR},
    Win32::{
        Foundation::HANDLE,
        System::{Diagnostics::Debug::*, JobObjects::*, Threading::*},
    },
};

const YOUNG: Duration = Duration::from_secs(1);
/// One that hears that it is not needed any more goes by itself in this time,
/// or it hangs.
const GOES: Duration = Duration::from_millis(500);

static BORN: LazyLock<Instant> = LazyLock::new(Instant::now);
/// The first thing such a process does.
pub fn begins() {
    LazyLock::force(&BORN);
    if let Err(e) = quiet() {
        eprintln!("Files: a crash in here may show a box: {e}")
    }
}
/// Windows shows no box when this process crashes. Files names whoever did it
/// instead.
///
/// The error mode alone does not hold. It is one for all threads, and
/// `PathFileExistsW` and others of Windows' own put another one there for a
/// moment: with two threads in them at once, the second puts back what the
/// first had set. So the process is in a job as well that says the same, and
/// nobody gets out of a job. What is started from here is not in it.
pub fn quiet() -> Result<()> {
    let mut how = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    how.BasicLimitInformation.LimitFlags =
        JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK;
    unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
        let job = Process(CreateJobObjectW(None, PCWSTR::null())?);
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            (&raw const how).cast(),
            size_of_val(&how) as u32,
        )?;
        AssignProcessToJobObject(job.0, GetCurrentProcess())
    }
}
/// End this process.
pub fn end() -> ! {
    std::thread::sleep(YOUNG.saturating_sub(BORN.elapsed()));
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), 0);
    }
    std::process::abort()
}
/// See that one ends that was started at `born` and has just been told to go.
/// Nobody waits for that.
pub fn see_to(process: &OwnedHandle, born: Instant) {
    let Ok(process) = process.try_clone() else {
        return;
    };
    let wait = GOES.max(YOUNG.saturating_sub(born.elapsed()) + GOES);
    std::thread::spawn(move || unsafe {
        let process = HANDLE(process.as_raw_handle());
        WaitForSingleObject(process, wait.as_millis() as u32);
        // Nothing happens to one that has gone.
        let _ = TerminateProcess(process, 1);
    });
}
