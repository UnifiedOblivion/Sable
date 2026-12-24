//! `sable.exe --files-work`: the one process that changes files. All of it is
//! in `fileops`; here is only how it is started.
use crate::{
    files::{jobs, leaving},
    AnyResult,
};
use platform_win::{hardware, storage};
use std::{
    io,
    os::windows::process::CommandExt,
    process::{Command, Stdio},
};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// The role itself. Without a window, and without COM on this thread, which
/// only waits and would hold up every message Windows sends to all windows.
pub fn run() -> AnyResult<()> {
    let data = storage::data_dir().ok_or("Sable has no place for its data")?;
    hardware::arm();
    // Called once it can be reached.
    let ready = |leave| {
        jobs::ring();
        leaving::when_asked(leave)
    };
    Ok(fileops::work::main(&data, ready)?)
}
/// Another copy of this program in that role. It ends by itself.
pub fn start() -> io::Result<()> {
    let exe = std::env::current_exe()?;
    let mut worker = Command::new(&exe);
    worker
        .arg("--files-work")
        .creation_flags(CREATE_NO_WINDOW.0);
    // It keeps no folder of the user's open by standing in it.
    if let Some(dir) = exe.parent() {
        worker.current_dir(dir);
    }
    worker
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
}
/// What was cut last time is looked after now, and not when somebody opens a
/// window. This process never repairs anything itself.
pub fn repair() {
    let open = storage::data_dir()
        .is_some_and(|d| fileops::journal::has_open_jobs(&fileops::work::home(&d)));
    if open {
        let _ = start();
    }
}
