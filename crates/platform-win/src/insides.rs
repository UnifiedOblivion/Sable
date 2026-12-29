//! What is in a file or a folder, for whoever only wants to look: the text it
//! holds, and what lies in a folder or ZIP. Images are in [`crate::pictures`].
//!
//! Nothing of this fetches what is only online, and nothing loads the code of
//! others. What does, or reads what is hard to read, is said so and belongs
//! into a process of its own: [`Document`], [`film`] and [`fetch`].
use crate::{
    listing::{kept_out, out_of_reach},
    pictures::{open, read, Made, Miss},
};
use std::path::Path;

mod archive;
mod film;
mod folder;
pub mod pages;
mod text;
pub use archive::{archive, Archive, Member};
pub use film::{fetch, film, is_film, Film};
pub use folder::{summary, Summary};
pub use pages::Document;
pub use text::{text, Coding, Text};

/// What Windows says of a file without opening it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Facts {
    pub folder: bool,
    pub size: u64,
    /// When it was last written, as a listing has it.
    pub time: i64,
    /// It is not on this PC.
    pub away: bool,
}
/// None where there is nothing any more, or nothing that may be read.
pub fn facts(path: &Path) -> Option<Facts> {
    use std::os::windows::fs::MetadataExt;
    use windows::Win32::Storage::FileSystem::*;
    crate::listing::waits::may();
    if kept_out(path) {
        return None;
    }
    let m = std::fs::symlink_metadata(path).ok()?;
    let away = FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
    Some(Facts {
        folder: m.file_attributes() & FILE_ATTRIBUTE_DIRECTORY.0 != 0,
        size: m.file_size(),
        time: crate::listing::known_time(m.last_write_time() as i64),
        away: m.file_attributes() & away.0 != 0,
    })
}
