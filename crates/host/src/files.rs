//! Sable as the program that folders open with. Each of its roles is a file
//! of its own, and ends without ever becoming the shell.
pub mod ask;
mod here;
mod open;
mod serve;
mod show;
pub use here::{held_here, Here};
/// Files themselves: how they are named, found and copied.
pub use platform_win::files::*;

/// Do what this process was started for, where that is one of these roles.
pub fn role() -> Option<i32> {
    match std::env::args_os().nth(1)?.to_str()? {
        "--open" => Some(open::run()),
        _ => None,
    }
}
