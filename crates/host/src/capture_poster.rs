//! A still for a recording that has no picture of its own. The Files guest
//! owns COM and the thumbnail provider, and bounds the wait and the reply.
use crate::files::{self, guest::pictures::Maker};
use platform_win::{insides, listing};
use render::Image;
use std::{cell::Cell, fs::File, io::Read, os::windows::fs::OpenOptionsExt, path::Path};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_OPEN_NO_RECALL, FILE_SHARE_READ};

// One process for a run of clips. It goes with the gallery worker, or at
// once on a broken pipe or timeout. No file or picture is kept here.
thread_local!(static GUEST: Cell<Option<Maker>> = const { Cell::new(None) });

fn guest() -> Option<Maker> {
    #[cfg(not(test))]
    let start = files::guest::keeper::Start::pictures().ok()?;
    #[cfg(test)]
    let start = files::guest::tests::start_pictures(&crate::files_window::stage::name());
    Maker::new(&start).ok()
}

pub fn poster(path: &Path, edge: u32) -> Option<Image> {
    if edge == 0
        || !path.extension()?.to_str()?.eq_ignore_ascii_case("mp4")
        || listing::is_far(path)
        || !files::local(path)
    {
        return None;
    }
    let facts = insides::facts(path)?;
    if facts.folder || facts.away {
        return None;
    }
    // A recording starts with a file type box. Read only its header and
    // keep the file from being replaced while the guest opens it by name.
    let mut file = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .custom_flags(FILE_FLAG_OPEN_NO_RECALL.0)
        .open(path)
        .ok()?;
    let mut head = [0; 16];
    file.read_exact(&mut head).ok()?;
    let size = u32::from_be_bytes(head[..4].try_into().ok()?);
    if &head[4..8] != b"ftyp" || size < 16 || u64::from(size) >= facts.size {
        return None;
    }
    let maker = GUEST.take().or_else(guest)?;
    let image = maker.picture(path, edge.min(1024), &|| true).ok()?;
    GUEST.set(Some(maker));
    image
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files_window::stage::{on_stage, Scratch};

    #[test]
    fn invalid_clips_never_reach_the_guest() {
        let dir = Scratch::new("poster");
        let clip = dir.file("clip.mp4");
        assert!(poster(&clip, 128).is_none());
        std::fs::write(&clip, b"this is not a recording").unwrap();
        assert!(poster(&clip, 128).is_none());
        std::fs::write(&clip, b"\0\0\0\x20ftypmp42\0\0\0\0").unwrap();
        assert!(poster(&clip, 128).is_none());
        assert!(poster(Path::new(r"\\server\share\clip.mp4"), 128).is_none());
        assert!(GUEST.take().is_none());
    }

    #[test]
    fn a_still_from_the_offline_tour_fits_the_gallery() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap();
        let clip = root.join(r"docs\media\sable-v08-tour.mp4");
        // Create the guest's hidden desktop. The caller itself has no COM.
        on_stage(|| ());
        assert!(poster(&clip, 0).is_none());
        for edge in [192, 96] {
            let image = poster(&clip, edge).unwrap();
            assert!(image.width <= edge && image.width > image.height && image.height > 0);
            assert_eq!(
                image.pixels.len(),
                (image.width * image.height * 4) as usize
            );
            let pixels = image.pixels.as_chunks::<4>().0;
            assert!(pixels.iter().any(|p| *p != pixels[0]));
        }
    }
}
