//! Publish only finished, explicitly kept captures. The Shelf still owns its
//! thumbnail and index entry, never the file in the user's capture folder.
use artifacts::{Artifact, Writer};
use fileops::{
    guard::{Guard, Will},
    names::{plain, same_path, wide, Name},
    sys::{File, Flush, Folder, How, Sys, VolumeId, Why},
    Real,
};
use platform_win::{apart, files, listing, storage};
use std::{
    fs::OpenOptions,
    io::Write,
    path::{Component, Path, PathBuf},
};

pub const FALLBACK: &str =
    "Couldn’t save to your capture folder, so Sable kept this capture on the Shelf instead.";

pub struct Saved {
    pub artifact: Artifact,
    pub fallback: bool,
}

pub(super) fn allowed(path: &Path) -> bool {
    files::allowed(path)
        && path.to_str().is_some()
        && path.components().all(|part| match part {
            Component::Normal(name) => Name::new(&wide(name)).is_ok(),
            _ => true,
        })
        && !apart::is_behind_a_link(path)
}

/// Resolve on a worker. Never redirect a broken preference to another folder.
pub fn folder(custom: &str) -> Option<PathBuf> {
    if !custom.is_empty() {
        let path = PathBuf::from(custom);
        return allowed(&path).then_some(path);
    }
    let portable = if storage::portable() {
        Some(storage::data_dir()?)
    } else {
        None
    };
    let path = default_folder(portable, || {
        let _apartment = platform_win::Apartment::enter();
        listing::Home::Pictures.path()
    })?;
    allowed(&path).then_some(path)
}

fn default_folder(
    portable: Option<PathBuf>,
    pictures: impl FnOnce() -> Option<PathBuf>,
) -> Option<PathBuf> {
    let root = match portable {
        Some(data) => data,
        None => pictures()?.join("Sable"),
    };
    Some(root.join("Captures"))
}

/// The drive letter is checked before opening anything. The guard checks the
/// resolved volume too, including drives known by serial number alone.
fn system(data: &Path) -> Option<Real> {
    if cfg!(test) {
        // A test can publish inside its own temporary tree alone.
        return Some(Real::new(Guard::only(data).ok()?));
    }
    let list = apart::list_in(data);
    if !list.known {
        return None;
    }
    let never = list.drives.iter().filter_map(|drive| {
        let (guid, serial) = drive.numbers()?;
        Some(VolumeId { guid, serial })
    });
    Some(Real::new(Guard::owner(never.collect())))
}

/// Browsing an existing folder never probes its write permissions or creates a file.
pub fn browse_folder(custom: &str) -> Option<PathBuf> {
    let path = folder(custom)?;
    if listing::out_of_reach(&path) {
        return None;
    }
    if !path.is_dir() {
        if !custom.is_empty() {
            return None;
        }
        let data = storage::data_dir()?;
        destination(&system(&data)?, &data.join("artifacts"), &path, true)?;
    }
    Some(path)
}

/// Check a picker result with the same permissions as a save. Only the
/// default folder is created automatically. A missing custom folder may be
/// on a removable drive or in a directory the user renamed.
pub fn usable(path: &Path) -> bool {
    if !allowed(path) {
        return false;
    }
    let Some(data) = storage::data_dir() else {
        return false;
    };
    let Some(sys) = system(&data) else {
        return false;
    };
    let create = folder("").is_some_and(|default| same_path(&default, path));
    let Some(dir) = destination(&sys, &data.join("artifacts"), path, create) else {
        return false;
    };
    // The directory can grant ADD_FILE even if a policy blocks creating
    // or renaming a file here. Ask for the same rights as a real save.
    let Some((file, _)) = temporary(&sys, &dir) else {
        return false;
    };
    sys.remove(file, None).is_ok()
}

fn destination(sys: &Real, store: &Path, path: &Path, create: bool) -> Option<Folder> {
    if !allowed(path) || !allowed(store) {
        return None;
    }
    // A record's whole directory is removed when it leaves the Shelf.
    // Don't allow even a junction into one of those directories.
    let shelf = sys.folder(store, Will::Read).ok()?;
    let outside = |dir: &Folder| !dir.place.ancestors().any(|p| same_path(p, &shelf.place));
    let mut missing = vec![];
    let mut at = path;
    let mut dir = loop {
        match sys.folder(at, Will::Change) {
            Ok(dir) => break dir,
            Err(e) if create && e.why() == Why::Missing => {
                missing.push(Name::of(at)?);
                at = at.parent()?;
            }
            Err(_) => return None,
        }
    };
    while let Some(name) = missing.pop() {
        if !outside(&dir) {
            return None;
        }
        if let Err(e) = sys.make_folder(&dir, &name) {
            if e.why() != Why::Taken {
                return None;
            }
        }
        let child = dir.place.join(name.os());
        if apart::is_behind_a_link(&child) {
            return None;
        }
        dir = sys.folder(&child, Will::Change).ok()?;
    }
    (outside(&dir) && !dir.volume.read_only && allowed(&plain(&dir.dos))).then_some(dir)
}

struct Target {
    sys: Real,
    dir: Folder,
}

fn temporary(sys: &Real, dir: &Folder) -> Option<(File, Name)> {
    let id = platform_win::agents::unique().ok()?;
    let name = Name::text(&format!(".sable-{id}-0.tmp")).ok()?;
    Some((sys.open(dir, &name, How::New).ok()?, name))
}

impl Target {
    fn open(writer: &Writer, custom: &str) -> Option<Self> {
        let path = folder(custom)?;
        let sys = system(writer.root().parent()?)?;
        let dir = destination(&sys, writer.root(), &path, custom.is_empty())?;
        Some(Self { sys, dir })
    }

    /// Rename the handle we flushed. No exists-then-overwrite race, even
    /// when two captures finish in the same second.
    fn publish(&self, file: &File, filename: &str) -> Option<PathBuf> {
        let first = Name::text(filename).ok()?;
        self.sys.flush(file, Flush::Disk).ok()?;
        for n in 1..=1000 {
            let name = if n == 1 {
                first.clone()
            } else {
                first.again(n, false)
            };
            match self.sys.rename(file, &self.dir, &name) {
                Ok(()) => return Some(plain(&self.dir.dos).join(name.os())),
                Err(e) if e.why() == Why::Taken => continue,
                Err(_) => break,
            }
        }
        None
    }

    /// A failed write or rename can only discard our new, still-open temp.
    fn write(
        &self,
        filename: &str,
        fill: impl FnOnce(&File, &Name) -> Option<()>,
    ) -> Option<(PathBuf, File)> {
        let (file, temp) = temporary(&self.sys, &self.dir)?;
        match fill(&file, &temp).and_then(|()| self.publish(&file, filename)) {
            Some(path) => Some((path, file)),
            None => {
                let _ = self.sys.remove(file, None);
                None
            }
        }
    }
}

/// A proof has no folder preference at all. It may only write in its store.
pub fn screenshot(
    writer: &Writer,
    mut artifact: Artifact,
    png: &[u8],
    filename: &str,
    custom: Option<&str>,
) -> Option<Saved> {
    let target = custom.and_then(|p| Target::open(writer, p));
    let published = target
        .as_ref()
        .and_then(|to| to.write(filename, |file, _| to.sys.write(file, 0, png).ok()));
    if let Some((path, _)) = &published {
        artifact.file = Some(path.clone());
    } else {
        let path = artifact.file.as_deref()?;
        if !allowed(path) {
            return None;
        }
        let mut file = std::fs::File::create_new(path).ok()?;
        file.write_all(png).ok()?;
        file.sync_all().ok()?;
    }
    // A published file belongs to the user even if indexing it fails.
    append(writer, &artifact)?.sync_all().ok()?;
    Some(Saved {
        artifact,
        fallback: custom.is_some() && published.is_none(),
    })
}

/// Distinguish a failed append (the old path is still on record) from a
/// failed flush (the new path may already be visible and must stay valid).
fn append(writer: &Writer, artifact: &Artifact) -> Option<std::fs::File> {
    let index = writer.root().join("index.jsonl");
    if !allowed(&index) {
        return None;
    }
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(index)
        .ok()?;
    writer.commit(artifact).ok()?;
    Some(file)
}

/// The child has finished and released this session's MP4. A capture that
/// was cancelled or failed never comes here. Keep its initial Shelf entry
/// recoverable while a slow destination is being opened or written.
pub fn recording(
    writer: &Writer,
    artifact: Artifact,
    bytes: u64,
    custom: Option<&str>,
) -> Option<Saved> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;

    let path = writer.dir(artifact.id).join("clip.mp4");
    if artifact.file.as_ref() != Some(&path) || !allowed(&path) {
        return None;
    }
    let staged = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(&path)
        .ok()?;
    let info = staged.metadata().ok()?;
    // A zero in the child's reply can mean its size query failed.
    if !info.is_file() || info.len() == 0 || (bytes != 0 && info.len() != bytes) {
        return None;
    }
    staged.sync_all().ok()?;
    append(writer, &artifact)?.sync_all().ok()?;
    drop(staged);
    let mut saved = Saved {
        artifact,
        fallback: custom.is_some(),
    };
    if let Some(to) = custom.and_then(|p| Target::open(writer, p)) {
        to.recording(writer, &mut saved, info.len());
    }
    Some(saved)
}

impl Saved {
    // After append the live index names the published file, even if the
    // subsequent flush fails. Only a durable entry permits deleting a copy.
    fn published(&mut self, indexed: Artifact, flush: std::io::Result<()>) -> bool {
        self.artifact = indexed;
        self.fallback = false;
        flush.is_ok()
    }
}

impl Target {
    fn recording(&self, writer: &Writer, saved: &mut Saved, bytes: u64) {
        let path = writer.dir(saved.artifact.id);
        let Ok(from) = self.sys.folder(&path, Will::Take) else {
            return;
        };
        let Ok(clip) = Name::text("clip.mp4") else {
            return;
        };
        let Ok(source) = self.sys.open(&from, &clip, How::Ours) else {
            return;
        };
        let look = source.look;
        if look.link() || look.directory() || look.links > 1 || look.stamp.size != bytes {
            return;
        }
        let filename = format!("{}.mp4", saved.artifact.title);
        if from.volume.id == self.dir.volume.id {
            let Some(path) = self.publish(&source, &filename) else {
                return;
            };
            let mut indexed = saved.artifact.clone();
            indexed.file = Some(path);
            let Some(index) = append(writer, &indexed) else {
                // Restore the staged entry if possible. If the move cannot
                // be undone, keep the real location available on the live Shelf.
                if self.sys.rename(&source, &from, &clip).is_err() {
                    saved.artifact = indexed;
                    saved.fallback = false;
                    if let Some(index) = append(writer, &saved.artifact) {
                        let _ = index.sync_all();
                    }
                }
                return;
            };
            saved.published(indexed, index.sync_all());
        } else {
            self.copy_recording(writer, saved, source, &filename);
        }
    }

    fn copy_recording(&self, writer: &Writer, saved: &mut Saved, source: File, filename: &str) {
        // Only our encoder's single stream is expected. Never discard an
        // unexpected stream, including one added while copying.
        let Ok(streams) = self.sys.streams(&source) else {
            return;
        };
        if !matches!(&streams[..], [s] if s.main() && s.size == source.stamp().size) {
            return;
        }
        let Some((path, published)) = self.write(filename, |out, name| {
            self.copy_and_check(&source, out, name)
        }) else {
            return;
        };
        let mut indexed = saved.artifact.clone();
        indexed.file = Some(path);
        let Some(index) = append(writer, &indexed) else {
            // The original is still there, already indexed. Don't remove a
            // finished file in the user's folder, even on an index error.
            return;
        };
        if saved.published(indexed, index.sync_all())
            && self.sys.flush(&published, Flush::Disk).is_ok()
            && self.sys.flush_folder(&self.dir).is_ok()
        {
            let _ = self.sys.remove(source, Some(&streams));
        }
    }

    /// A bounded copy and byte-for-byte readback past the Windows cache.
    /// Both handles stay locked against writers, renames and deletes until
    /// the final name and the matching Shelf record have been flushed.
    fn copy_and_check(&self, source: &File, out: &File, name: &Name) -> Option<()> {
        const PART: usize = 1 << 20;
        let size = source.stamp().size;
        let mut buf = vec![0; PART];
        let mut at = 0;
        while at < size {
            let n = self.sys.read(source, at, &mut buf).ok()?;
            if n == 0 {
                return None;
            }
            self.sys.write(out, at, &buf[..n]).ok()?;
            at += n as u64;
        }
        self.sys.flush(out, Flush::Disk).ok()?;
        let disk = self.sys.open(&self.dir, name, How::Disk).ok()?;
        if disk.stamp().size != size || disk.stamp().id != out.stamp().id {
            return None;
        }
        let mut block = vec![0u8; PART + 4096];
        let start = block.as_ptr().align_offset(4096);
        let readback = &mut block[start..start + PART];
        for at in (0..size).step_by(PART) {
            let n = self.sys.read(source, at, &mut buf).ok()?;
            let m = self.sys.read(&disk, at, readback).ok()?;
            if n != (size - at).min(PART as u64) as usize || m != n || readback[..n] != buf[..n] {
                return None;
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use artifacts::{Kind, Store};
    use platform_win::icons::Image;
    use std::fs;

    struct Room {
        root: PathBuf,
        out: PathBuf,
        writer: Writer,
    }

    impl Room {
        fn new() -> Self {
            let id = platform_win::agents::unique().unwrap();
            let root = std::env::temp_dir().join(format!("sable-save-{id}"));
            assert!(allowed(&root));
            fs::create_dir(&root).unwrap();
            Guard::only(&root).unwrap();
            let out = root.join("選択");
            fs::create_dir(&out).unwrap();
            let writer = Store::open(&root.join("artifacts"), storage::save)
                .unwrap()
                .writer();
            Self { root, out, writer }
        }

        fn reopen(&self) -> Store {
            Store::open(self.writer.root(), storage::save).unwrap()
        }

        fn clip(&self, bytes: &[u8]) -> Artifact {
            let (id, dir) = self.writer.reserve().unwrap();
            let path = dir.join("clip.mp4");
            fs::write(&path, bytes).unwrap();
            fs::write(dir.join("thumb.png"), b"thumb").unwrap();
            Artifact {
                id,
                kind: Kind::Clip,
                at: artifacts::now_ms(),
                title: "Recording 2026-02-03 04.05.06".into(),
                file: Some(path),
                text: "".into(),
                w: 320,
                h: 200,
                dur_ms: 1300,
                parent: None,
                pinned: false,
                source_key: None,
                carry: None,
            }
        }
    }

    impl Drop for Room {
        fn drop(&mut self) {
            Guard::only(&self.root).unwrap();
            fs::remove_dir_all(&self.root).unwrap();
        }
    }

    #[test]
    fn browsing_uses_an_existing_folder_and_never_recreates_a_custom_path() {
        let room = Room::new();
        assert_eq!(
            browse_folder(room.out.to_str().unwrap()),
            Some(room.out.clone())
        );
        assert_eq!(fs::read_dir(&room.out).unwrap().count(), 0);
        let absent = room.out.join("missing");
        assert_eq!(browse_folder(absent.to_str().unwrap()), None);
        assert!(!absent.exists());
    }

    #[test]
    fn defaults_follow_redirected_pictures_and_portable_uses_only_data() {
        let pictures = PathBuf::from("Redirected");
        assert_eq!(
            default_folder(None, || Some(pictures.clone())),
            Some(pictures.join("Sable").join("Captures"))
        );
        let data = PathBuf::from("Data");
        assert_eq!(
            default_folder(Some(data.clone()), || panic!("asked Windows for Pictures")),
            Some(data.join("Captures"))
        );
        assert!(default_folder(None, || None).is_none());
        for bad in [
            "relative",
            r"\\host\folder",
            r"C:\x\..\y",
            r"C:\x:stream",
            r"C:\NUL",
        ] {
            assert!(folder(bad).is_none());
        }
        for letter in apart::always() {
            assert!(folder(&format!(r"{letter}:\blocked")).is_none());
        }
    }

    #[test]
    fn create_only_the_default_and_never_publish_inside_an_artifact() {
        let room = Room::new();
        let sys = system(&room.root).unwrap();
        let path = room.root.join("Sable").join("Captures");
        let root = room.writer.root();
        assert!(destination(&sys, root, &path, false).is_none());
        assert!(!path.exists());
        assert!(destination(&sys, root, &path, true).is_some());
        assert!(path.is_dir());
        let (_, owned) = room.writer.reserve().unwrap();
        assert!(destination(&sys, root, &owned, false).is_none());
    }

    #[test]
    fn interrupted_publish_and_name_clash_leave_the_existing_file_intact() {
        let room = Room::new();
        let target = Target::open(&room.writer, room.out.to_str().unwrap()).unwrap();
        let original = room.out.join("capture.png");
        fs::write(&original, b"old").unwrap();
        assert!(target
            .write("capture.png", |file, _| {
                target.sys.write(file, 0, b"partial").unwrap();
                None
            })
            .is_none());
        assert_eq!(fs::read_dir(&room.out).unwrap().count(), 1);
        let (new, handle) = target
            .write("capture.png", |file, _| {
                target.sys.write(file, 0, b"new").ok()
            })
            .unwrap();
        drop(handle);
        assert_eq!(new, room.out.join("capture (2).png"));
        assert_eq!(fs::read(original).unwrap(), b"old");
        assert_eq!(fs::read(new).unwrap(), b"new");
    }

    #[test]
    fn annotation_preserves_parent_and_only_the_thumbnail_lives_on_the_shelf() {
        let room = Room::new();
        let image = Image {
            width: 2,
            height: 2,
            pixels: vec![255; 16],
        };
        let (original, _) = crate::shelf::save_shot(&room.writer, &image).unwrap();
        let (edited, png) = crate::shelf::save_shot_with_meta(
            &room.writer,
            &image,
            Some(original.id),
            Some(r"Annotated ..\a:b"),
            room.out.to_str(),
        )
        .unwrap();
        assert!(!edited.fallback);
        let id = edited.artifact.id;
        let path = edited.artifact.file.as_ref().unwrap();
        assert_eq!(path.parent(), Some(room.out.as_path()));
        assert!(path
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("Screenshot "));
        assert_eq!(fs::read(path).unwrap(), png);
        assert!(room.writer.dir(id).join("thumb.png").is_file());
        assert!(!room.writer.dir(id).join("shot.png").exists());
        let mut reopened = room.reopen();
        assert_eq!(
            reopened.child(original.id, Kind::Shot),
            Some(&edited.artifact)
        );
        assert!(reopened.delete(id).unwrap());
        assert_eq!(fs::read(path).unwrap(), png);
        assert!(original.file.unwrap().is_file());
    }

    #[test]
    fn unavailable_destination_keeps_both_payloads_and_rejects_unrelated_footage() {
        let room = Room::new();
        let missing = room.root.join("unavailable");
        let image = Image {
            width: 2,
            height: 2,
            pixels: vec![0; 16],
        };
        let (shot, png) =
            crate::shelf::save_shot_with_meta(&room.writer, &image, None, None, missing.to_str())
                .unwrap();
        assert!(shot.fallback);
        assert_eq!(fs::read(shot.artifact.file.as_ref().unwrap()).unwrap(), png);
        let clip = room.clip(b"movie");
        let mut wrong = clip.clone();
        wrong.file = shot.artifact.file.clone();
        assert!(recording(&room.writer, wrong, 5, room.out.to_str()).is_none());
        assert!(recording(&room.writer, clip.clone(), 4, room.out.to_str()).is_none());
        let saved = recording(&room.writer, clip.clone(), 5, missing.to_str()).unwrap();
        assert!(saved.fallback);
        assert_eq!(saved.artifact, clip);
        assert_eq!(room.reopen().get(clip.id), Some(&clip));
        assert_eq!(fs::read(clip.file.unwrap()).unwrap(), b"movie");
        assert!(!missing.exists());
        assert_eq!(fs::read_dir(&room.out).unwrap().count(), 0);
    }

    #[test]
    fn finished_recordings_get_distinct_names_and_one_live_entry_each() {
        let room = Room::new();
        for bytes in [b"first", b"other"] {
            let clip = room.clip(bytes);
            let saved = recording(&room.writer, clip.clone(), 5, room.out.to_str()).unwrap();
            assert!(!saved.fallback);
            assert_eq!(room.reopen().get(clip.id), Some(&saved.artifact));
            assert_eq!(fs::read(saved.artifact.file.unwrap()).unwrap(), bytes);
            assert!(!clip.file.unwrap().exists());
            assert!(room.writer.dir(clip.id).join("thumb.png").is_file());
        }
        assert_eq!(room.reopen().total(), 2);
        assert_eq!(fs::read_dir(&room.out).unwrap().count(), 2);
    }

    #[test]
    fn an_index_held_after_staging_leaves_the_recording_at_its_recoverable_path() {
        use std::os::windows::fs::OpenOptionsExt;
        use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;

        let room = Room::new();
        let clip = room.clip(b"movie");
        let mut saved = recording(&room.writer, clip.clone(), 5, None).unwrap();
        let target = Target::open(&room.writer, room.out.to_str().unwrap()).unwrap();
        let held = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ.0)
            .open(room.writer.root().join("index.jsonl"))
            .unwrap();
        target.recording(&room.writer, &mut saved, 5);
        drop(held);
        assert_eq!(room.reopen().get(clip.id), Some(&clip));
        assert_eq!(fs::read(clip.file.unwrap()).unwrap(), b"movie");
        assert_eq!(fs::read_dir(&room.out).unwrap().count(), 0);
    }

    #[test]
    fn a_failed_final_flush_keeps_the_live_path_and_prevents_staging_cleanup() {
        let room = Room::new();
        let clip = room.clip(b"movie");
        let mut saved = recording(&room.writer, clip.clone(), 5, None).unwrap();
        saved.fallback = true;
        let mut indexed = clip.clone();
        let dest = room.out.join("movie.mp4");
        fs::copy(clip.file.as_ref().unwrap(), &dest).unwrap();
        indexed.file = Some(dest.clone());
        let _index = append(&room.writer, &indexed).unwrap();
        assert!(!saved.published(indexed, Err(std::io::Error::other("flush failed"))));
        assert!(!saved.fallback);
        assert_eq!(saved.artifact.file.as_ref(), Some(&dest));
        assert_eq!(room.reopen().get(clip.id), Some(&saved.artifact));
        assert_eq!(
            fs::read(dest).unwrap(),
            fs::read(clip.file.unwrap()).unwrap()
        );
    }

    #[test]
    fn copy_checks_an_unaligned_last_block_before_removing_the_staging_file() {
        let room = Room::new();
        let data = vec![91; (1 << 20) + 31];
        let clip = room.clip(&data);
        let mut saved = recording(&room.writer, clip.clone(), data.len() as u64, None).unwrap();
        let target = Target::open(&room.writer, room.out.to_str().unwrap()).unwrap();
        let dir = target
            .sys
            .folder(&room.writer.dir(clip.id), Will::Take)
            .unwrap();
        let source = target
            .sys
            .open(&dir, &Name::text("clip.mp4").unwrap(), How::Ours)
            .unwrap();
        target.copy_recording(&room.writer, &mut saved, source, "test.mp4");
        let dest = room.out.join("test.mp4");
        assert_eq!(saved.artifact.file.as_ref(), Some(&dest));
        assert_eq!(fs::read(dest).unwrap(), data);
        assert_eq!(room.reopen().get(clip.id), Some(&saved.artifact));
        assert!(!clip.file.unwrap().exists());
    }
}
