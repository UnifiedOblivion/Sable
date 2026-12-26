//! Folders as a file manager needs them: read in one go into a few blocks of
//! memory, put in Windows' own order, watched for changes, and with the icon
//! and the words Windows has for each type.
//!
//! All of it may wait for a disk, a network or somebody's shell extension, so
//! none of it may run on a thread that owns a window. See [`waits`].
use super::*;

mod below;
mod bin;
mod eject;
mod entries;
mod groups;
mod kinds;
mod moment;
mod names;
mod newest;
mod open;
mod others;
mod places;
mod quick;
mod read;
mod sort;
mod typed;
pub mod waits;
mod watch;
pub use below::*;
pub use bin::*;
pub use eject::*;
pub use entries::*;
pub use groups::*;
pub use kinds::*;
pub use moment::*;
pub use names::*;
pub use newest::*;
pub use open::*;
pub use others::*;
pub use places::*;
pub use quick::*;
pub use read::*;
pub use sort::*;
pub use typed::*;
pub use watch::*;

#[cfg(test)]
pub(crate) mod tests {
    use std::path::{Path, PathBuf};

    /// A folder of the test's own under the system's temporary one, gone when
    /// the test ends. Nothing outside it is ever touched.
    pub struct Scratch(pub PathBuf);
    impl Scratch {
        pub fn new(name: &str) -> Self {
            let id = crate::agents::unique().unwrap();
            let dir = std::env::temp_dir().join(format!("sable-files-{name}-{id}"));
            std::fs::create_dir(&dir).unwrap();
            assert!(!super::kept_out(&dir));
            Self(dir)
        }
        pub fn file(&self, name: &str, bytes: usize) -> PathBuf {
            let path = self.0.join(name);
            std::fs::write(&path, vec![0; bytes]).unwrap();
            path
        }
    }
    impl std::ops::Deref for Scratch {
        type Target = Path;
        fn deref(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}
