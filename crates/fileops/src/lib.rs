//! Everything in Sable that changes a file.
//!
//! The rules are in `safety.md` of the Files design, and five sentences stand
//! behind all of them:
//!
//! 1. No flushed record, no step.
//! 2. Nothing of the user's is removed until another copy is proven, or it
//!    lies in the Recycle Bin, or the user has said yes to losing it.
//! 3. A name the user knows never holds half a file.
//! 4. A file of the user's own never carries a temporary name.
//! 5. What is checked and what is removed are the same open handle.
pub mod bin;
pub mod client;
#[cfg(test)]
mod disk;
pub mod engine;
pub mod guard;
pub mod job;
pub mod journal;
#[cfg(test)]
mod lab;
mod links;
pub mod names;
mod pipe;
pub mod plan;
mod prove;
mod real;
mod recover;
pub mod run;
mod shell;
pub mod sys;
mod taken;
pub mod talk;
#[cfg(test)]
mod tests;
mod undo;
pub mod wire;
pub mod work;
pub use real::Real;

/// Measured on this PC and checked by `tests::measure`: `CopyFile2` can read
/// a file that we hold open with the right to delete it, sharing reading only.
#[cfg(test)]
const COPIES_BESIDE: bool = true;
