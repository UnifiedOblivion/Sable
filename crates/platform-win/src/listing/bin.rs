//! What lies in the Recycle Bin, from the notes Windows keeps there: for each
//! file `$R…` a note `$I…` with its size, when it went and where it was. They
//! are read as they are, which takes a fraction of the time the shell needs.
//! Nothing here writes, restores or empties.
use super::*;
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

/// A file in the bin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binned {
    /// Where it lies now: `X:\$Recycle.Bin\<user>\$R…`.
    pub place: PathBuf,
    /// Where it was.
    pub from: PathBuf,
}
/// Where, when and how large, as a note has it. The first form had room for
/// 260 letters, the second says how many there are.
fn note(b: &[u8]) -> Option<(PathBuf, i64, u64)> {
    let number = |at: usize| Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?));
    let text = match number(0)? {
        1 => b.get(24..)?,
        2 => {
            let units = u32::from_le_bytes(b.get(24..28)?.try_into().ok()?) as usize;
            b.get(28..28 + units.checked_mul(2)?)?
        }
        _ => return None,
    };
    let units = text.as_chunks::<2>().0.iter();
    let units: Vec<u16> = units
        .map(|u| u16::from_le_bytes(*u))
        .take_while(|u| *u != 0)
        .collect();
    let from = PathBuf::from(std::ffi::OsString::from_wide(&units));
    let named = from.file_name().is_some() && from.is_absolute();
    named.then_some((from, number(16)? as i64, number(8)?))
}
/// The bins of this user, on every drive that may be asked.
fn bins() -> Vec<PathBuf> {
    let Some(user) = crate::pipe::user_id() else {
        return vec![];
    };
    let all = crate::recycle::roots().into_iter();
    all.map(|root| root.join("$Recycle.Bin").join(&user))
        .collect()
}
/// More notes than this are read by several threads.
const MANY: usize = 64;

/// Everything in the bin of this user.
pub fn read_bin(stop: &AtomicBool) -> std::result::Result<Listing, Trouble> {
    waits::may();
    Ok(read_bins(&bins(), stop))
}
/// The folders in which something changes when the bin does.
pub fn bin_folders() -> Vec<PathBuf> {
    waits::may();
    bins().into_iter().filter(|b| is_folder(b)).collect()
}
fn read_bins(bins: &[PathBuf], stop: &AtomicBool) -> Listing {
    let mut list = Listing::default();
    for bin in bins {
        // A drive on which this user has thrown nothing away has none.
        let Ok((here, _)) = read(bin, stop, |_| ()) else {
            continue;
        };
        // By what follows the two letters both names have in common.
        let mut files = HashMap::new();
        let mut notes = vec![];
        for i in 0..here.len() {
            match here.name(i) {
                [b'$', b'R', id @ ..] => drop(files.insert(id.to_owned(), i)),
                [b'$', b'I', id @ ..] => notes.push((i, id.to_owned())),
                _ => {}
            }
        }
        let one = |(at, id): &(usize, Vec<u8>)| {
            // One without its file is what a crash has left.
            let file = *files.get(id)?;
            if stop.load(Ordering::Relaxed) {
                return None;
            }
            let bytes = std::fs::read(bin.join(here.part(*at))).ok()?;
            let (from, time, size) = note(&bytes)?;
            let place = bin.join(here.part(file));
            let mut number = DefaultHasher::new();
            place.hash(&mut number);
            let attributes = if here.is(file, FOLDER) { 0x10 } else { 0 };
            let found = Found {
                size,
                time,
                born: 0,
                attributes,
                tag: 0,
                id: number.finish(),
            };
            Some((Binned { place, from }, found))
        };
        let read: Vec<_> = if notes.len() < MANY {
            notes.iter().filter_map(one).collect()
        } else {
            std::thread::scope(|s| {
                let one = &one;
                let parts = notes.chunks(notes.len().div_ceil(8));
                let hands: Vec<_> = parts
                    .map(|part| s.spawn(move || part.iter().filter_map(one).collect::<Vec<_>>()))
                    .collect();
                hands
                    .into_iter()
                    .flat_map(|h| h.join().unwrap_or_default())
                    .collect()
            })
        };
        for (binned, found) in read {
            let name = binned.from.file_name().unwrap_or_default();
            let wide: Vec<u16> = name.encode_wide().collect();
            list.push(&wide, found);
            list.binned.push(binned)
        }
    }
    list.trim();
    list
}
impl Listing {
    /// Where a file in the bin lies, and where it was. None for a file that
    /// is in no bin.
    pub fn binned(&self, i: usize) -> Option<&Binned> {
        self.binned.get(i)
    }
    /// The folder a file in the bin was in.
    pub fn was_in(&self, i: usize) -> Option<&Path> {
        self.binned(i)?.from.parent()
    }
    /// A bin made by hand, for tests and pictures: where each file was, its
    /// size, when it went, and its attributes.
    pub fn sample_bin<'a>(files: impl IntoIterator<Item = (&'a str, u64, i64, u32)>) -> Self {
        let files: Vec<_> = files.into_iter().collect();
        let name = |path: &'a str| path.rsplit('\\').next().unwrap_or(path);
        let named = files.iter().map(|f| (name(f.0), f.1, f.2, f.3));
        let mut list = Self::sample(named);
        let place = |i: usize| format!(r"C:\$Recycle.Bin\S-1-5-21\$R{i:06}").into();
        let binned = files.iter().enumerate().map(|(i, f)| Binned {
            place: place(i),
            from: f.0.into(),
        });
        list.binned = binned.collect();
        list
    }
}

#[cfg(test)]
mod tests {
    use super::{super::tests::Scratch, *};

    fn written(version: u64, from: &str, time: i64, size: u64) -> Vec<u8> {
        let units: Vec<u8> = from
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        let head = [version, size, time as u64].map(u64::to_le_bytes).concat();
        if version == 1 {
            let mut old = [head, units].concat();
            old.resize(544, 0);
            return old;
        }
        let count = (units.len() as u32 / 2).to_le_bytes().to_vec();
        [head, count, units].concat()
    }
    #[test]
    fn a_bin_is_read_with_where_each_file_was() {
        let (one, two) = (Scratch::new("bin"), Scratch::new("bin2"));
        let put = |bin: &Scratch, id: &str, bytes: &[u8]| {
            std::fs::write(bin.join(format!("$I{id}")), bytes).unwrap()
        };
        one.file("$RAAAAAA.txt", 3);
        put(
            &one,
            "AAAAAA.txt",
            &written(2, r"C:\Work\Über 日本.txt", 77, 3),
        );
        std::fs::create_dir(one.join("$RBBBBBB")).unwrap();
        put(&one, "BBBBBB", &written(1, r"C:\Work\Plans", 88, 4096));
        // What has no file, what is no note, and what says nothing useful.
        put(&one, "CCCCCC.txt", &written(2, r"C:\Work\gone.txt", 1, 1));
        one.file("desktop.ini", 5);
        one.file("$RDDDDDD.txt", 1);
        put(&one, "DDDDDD.txt", b"not a note");
        one.file("$REEEEEE.txt", 1);
        put(&one, "EEEEEE.txt", &written(2, r"C:\", 1, 1));
        two.file("$RAAAAAA.txt", 9);
        put(&two, "AAAAAA.txt", &written(2, r"C:\Work\two.txt", 99, 9));
        let gone = one.join("nothing here");
        let bins = [one.to_path_buf(), gone, two.to_path_buf()];
        let list = read_bins(&bins, &AtomicBool::new(false));
        assert_eq!(list.len(), 3);
        let at = |name: &str| list.find(name.as_bytes()).unwrap();
        let i = at("Über 日本.txt");
        assert_eq!((list.time(i), list.size(i)), (77, 3));
        assert_eq!(list.was_in(i), Some(Path::new(r"C:\Work")));
        assert_eq!(list.binned(i).unwrap().place, one.join("$RAAAAAA.txt"));
        assert!(list.is(at("Plans"), FOLDER));
        // The same letters on two drives are two files.
        assert_ne!(list.id(i), list.id(at("two.txt")));
        let from: Vec<String> = arranged(
            &list,
            &by_name(&list),
            Sort {
                by: By::From,
                ..Default::default()
            },
            &[],
        )
        .into_iter()
        .map(|i| list.shown(i as usize).into())
        .collect();
        assert_eq!(from[0], "Plans")
    }
    #[test]
    fn many_notes_are_read_side_by_side() {
        let bin = Scratch::new("many");
        for i in 0..300 {
            bin.file(&format!("$R{i:06}.txt"), 1);
            let was = format!(r"C:\Work\{}\file {i}.txt", i % 7);
            std::fs::write(
                bin.join(format!("$I{i:06}.txt")),
                written(2, &was, i, i as u64),
            )
            .unwrap()
        }
        let list = read_bins(&[bin.to_path_buf()], &AtomicBool::new(false));
        assert_eq!(list.len(), 300);
        let i = list.find(b"file 123.txt").unwrap();
        assert_eq!((list.time(i), list.size(i)), (123, 123));
        let sort = Sort {
            by: By::From,
            down: true,
            group: None,
        };
        let order = arranged(&list, &by_name(&list), sort, &[]);
        assert_eq!(
            list.was_in(order[0] as usize),
            Some(Path::new(r"C:\Work\6"))
        );
        assert!(read_bins(&[bin.to_path_buf()], &AtomicBool::new(true)).is_empty())
    }
}
