//! Other makers' code in the menu of Files. It runs in one process of its
//! own, `sable.exe --files-guest`, and in no other of Sable's.
//!
//! [`keeper`] is Files' end and [`role`] the guest's. Between them goes what
//! stands in [`talk`]. The code that makes [`pictures`] of files has
//! processes of its own, so that the menu never waits for one.
mod cell;
mod end;
mod errands;
pub mod keeper;
mod known;
pub mod left;
mod others;
pub mod pictures;
mod programs;
pub mod role;
mod rows;
pub mod talk;
#[cfg(test)]
pub mod tests;
mod verbs;
mod whole;
