//! Sable as the program that folders open with. Each of its roles is a file
//! of its own, and ends without ever becoming the shell.
pub mod ask;
pub mod choices;
pub mod guest;
mod here;
mod hold;
pub mod jobs;
pub mod leaving;
pub mod open;
pub mod page;
pub mod ready;
pub mod serve;
pub mod show;
pub mod take;
pub use here::{held_here, Here};
pub use hold::watch_over;
/// Files themselves: how they are named, found and copied.
pub use platform_win::files::*;

/// Do what this process was started for, where that is one of these roles.
pub fn role() -> Option<i32> {
    match std::env::args_os().nth(1)?.to_str()? {
        "--open" => Some(open::run()),
        "--take-folders" => Some(take::take()),
        "--give-back" => Some(take::give_back()),
        "--hold-folders" => Some(hold::run()),
        _ => None,
    }
}
