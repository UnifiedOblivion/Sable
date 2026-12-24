//! The one place where a window of Files reaches whoever changes files. What
//! the menu and its keys want done goes through [`Hands`] and nothing else,
//! and what no hands can do does not stand in the menu.
use files::menu::{Can, Change};
use platform_win::clipboard;
use std::path::PathBuf;
use windows::Win32::Foundation::HWND;

/// Carries out changes for a window. It may not hold up the window's thread:
/// it passes the change on and is done.
///
/// [`Change::Rename`] alone wants an answer. The files stand there under their
/// new names from the moment they were given, so whoever has carried it out
/// leaves [`News::Renamed`](super::News::Renamed) with the change's number,
/// also when every file got its name.
pub trait Hands {
    /// Which of them it can. Whether there is something to paste is asked
    /// separately.
    fn can(&self) -> Can;
    fn change(&mut self, window: HWND, what: Change);
}
/// While no process that changes files is joined: only what changes none.
/// Files are put on the clipboard, for any program to paste.
pub struct OnlyCopies;
impl Hands for OnlyCopies {
    fn can(&self) -> Can {
        Can {
            copy: true,
            ..Default::default()
        }
    }
    fn change(&mut self, window: HWND, what: Change) {
        if let Change::Copy(paths) = what {
            copy(window, paths)
        }
    }
}
/// The clipboard may be held by another program, so somebody else waits.
fn copy(window: HWND, paths: Vec<PathBuf>) {
    let window = window.0 as isize;
    std::thread::spawn(move || {
        if let Err(e) = clipboard::files(HWND(window as _), &paths) {
            eprintln!("Files: nothing was copied: {e}")
        }
    });
}
/// Whether the clipboard holds files. Windows knows without asking whoever
/// put them there.
pub fn holds_files() -> bool {
    use windows::Win32::System::{DataExchange::IsClipboardFormatAvailable, Ole::CF_HDROP};
    unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32) }.is_ok()
}
