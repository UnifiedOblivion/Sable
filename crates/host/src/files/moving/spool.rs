//! Files that another program has only promised, and those made of a picture
//! or a text. They are written whole into a folder of Sable's own beside the
//! engine's journal. From there the engine moves them to where they belong,
//! so there is no second way to change a folder of the user's.
use super::*;
use platform_win::exchange::{Offer, Promised};
use std::{
    io::{self, Write},
    os::windows::ffi::OsStrExt,
    result::Result,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        Mutex,
    },
    time::{Duration, SystemTime},
};

/// While it is written its folder has this ending, so one that was cut off is
/// known for that.
const PART: &str = "part";
/// A step back puts the files here again. After this long nobody asks for
/// them any more.
const KEPT: Duration = Duration::from_secs(30 * 24 * 3600);
/// Room that stays free on a drive.
const SPARE: u64 = 1 << 20;

/// How it goes with something another program gives.
#[derive(Default)]
pub struct Far {
    pub got: AtomicU64,
    pub all: AtomicU64,
    /// Who gives it, once that is known.
    pub who: Mutex<Option<String>>,
    /// Nobody wants it any more.
    pub stop: AtomicBool,
    /// It came, somebody still wanted it, and it goes to its place.
    pub here: AtomicBool,
}
/// Why nothing came of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Nobody wanted it any more.
    Ended,
    NoRoom,
    /// The program stopped in the middle, or has not given what it promised.
    Broke,
    /// It has named files, and of one of them not where it lies.
    Nowhere,
    /// A name that leads out of the folder, or is none.
    Name(String),
    /// It could not be written. The number is Windows'.
    Kept(u32),
}
impl From<io::Error> for Fault {
    fn from(e: io::Error) -> Self {
        match e.raw_os_error() {
            Some(112) => Self::NoRoom,
            code => Self::Kept(code.unwrap_or(0) as u32),
        }
    }
}

/// A part of a name from another program, as it can be written. None for one
/// that leads somewhere else.
fn part(units: &[u16]) -> Option<Name> {
    const DOT: u16 = b'.' as u16;
    // A colon would name another stream of a file, or a drive.
    if units.is_empty() || units.contains(&(b':' as u16)) || units.iter().all(|u| *u == DOT) {
        return None;
    }
    let bad = |u: &u16| *u < 32 || br#""*/<>?|"#.iter().any(|b| u16::from(*b) == *u);
    let mut out: Vec<u16> = units.iter().map(|u| if bad(u) { 95 } else { *u }).collect();
    out.truncate(255);
    while matches!(out.last(), Some(0x2e | 0x20)) {
        out.pop();
    }
    Name::new(&out).ok().or_else(|| {
        // The name of a device, with an ending or without.
        out.insert(0, 95);
        out.truncate(255);
        Name::new(&out).ok()
    })
}
/// The way of a promised file below its folder, part by part.
fn way(name: &std::ffi::OsStr) -> Option<Vec<Name>> {
    let units: Vec<u16> = name.encode_wide().collect();
    let all: Option<Vec<Name>> = units.split(|u| *u == b'\\' as u16).map(part).collect();
    all.filter(|a| !a.is_empty())
}
fn long(path: &Path) -> PathBuf {
    fileops::names::verbatim(path).unwrap_or_else(|| path.into())
}

pub struct Spool(PathBuf);
/// A folder that is being filled. Dropped before it is whole, it goes with
/// all that is in it.
struct Filling {
    at: PathBuf,
    whole: bool,
}
impl Drop for Filling {
    fn drop(&mut self) {
        if !self.whole {
            let _ = std::fs::remove_dir_all(long(&self.at));
        }
    }
}
impl Spool {
    /// `home` is the folder with the engine's journal.
    pub fn beside(home: &Path) -> Self {
        let name = home.file_name().unwrap_or_default().to_string_lossy();
        Self(home.with_file_name(format!("{name}-arriving")))
    }
    fn begin(&self) -> io::Result<Filling> {
        let number = windows::core::GUID::new()?.to_u128();
        let at = self.0.join(format!("{number:032x}.{PART}"));
        std::fs::create_dir_all(long(&at))?;
        Ok(Filling { at, whole: false })
    }
    /// Take away what was left by a run that was cut, and what a step back
    /// has put here long ago. Only for the one process that has the windows,
    /// before it takes anything.
    pub fn clean(&self, home: &Path) {
        let Ok(all) = std::fs::read_dir(&self.0) else {
            return;
        };
        // A job that goes on later may still want its files from here.
        let open = fileops::journal::has_open_jobs(home);
        for folder in all.flatten().map(|e| e.path()) {
            let cut = folder.extension().is_some_and(|e| e == PART);
            let empty = || std::fs::read_dir(&folder).is_ok_and(|mut d| d.next().is_none());
            let old = || {
                let written = std::fs::metadata(&folder).and_then(|m| m.modified());
                let since = written.map(|t| SystemTime::now().duration_since(t));
                since.is_ok_and(|s| s.is_ok_and(|s| s > KEPT))
            };
            if cut || !open && old() {
                let _ = std::fs::remove_dir_all(long(&folder));
            } else if !open && empty() && old() {
                let _ = std::fs::remove_dir(&folder);
            }
        }
    }
}
impl Filling {
    /// All of it is here and on the disk. Returns what lies in it.
    fn whole(mut self, names: Vec<Name>) -> Result<Vec<PathBuf>, Fault> {
        let to = self.at.with_extension("");
        std::fs::rename(long(&self.at), long(&to))?;
        self.whole = true;
        Ok(names.iter().map(|n| to.join(n.os())).collect())
    }
    /// One file, written by `fill` and then flushed.
    fn file(
        &self,
        path: &Path,
        outside: bool,
        written: Option<i64>,
        fill: impl FnOnce(&mut std::fs::File) -> Result<(), Fault>,
    ) -> Result<(), Fault> {
        let path = long(path);
        let mut file = std::fs::File::create_new(&path)?;
        fill(&mut file)?;
        if outside {
            // What Windows asks about before it starts such a file.
            let mut mark = path.clone().into_os_string();
            mark.push(":Zone.Identifier");
            let mut mark = std::fs::File::create(mark)?;
            mark.write_all(b"[ZoneTransfer]\r\nZoneId=3\r\n")?;
            mark.sync_all()?
        }
        if let Some(ticks) = written {
            // From 1601, as Windows counts, to 1970.
            let ticks = u64::try_from(ticks)
                .ok()
                .and_then(|t| t.checked_sub(116_444_736_000_000_000));
            if let Some(t) = ticks {
                let at = SystemTime::UNIX_EPOCH
                    + Duration::new(t / 10_000_000, (t % 10_000_000) as u32 * 100);
                let _ = file.set_modified(at);
            }
        }
        file.sync_all()?;
        Ok(())
    }
}
/// Nobody wants these any more. They were never anywhere else.
pub fn let_go(files: Vec<PathBuf>) {
    if !files.is_empty() {
        work::away("spool", move || {
            for path in files {
                let path = long(&path);
                let _ = std::fs::remove_file(&path).or_else(|_| std::fs::remove_dir_all(&path));
            }
        })
    }
}
/// There is room for this much here, and where it goes from here.
fn has_room(spool: &Path, to: &Path, all: u64) -> bool {
    let drive = |p: &Path| p.components().next().map(|c| c.as_os_str().to_owned());
    let fits = |p: &Path| listing::room(p).is_none_or(|(free, _)| free > all.saturating_add(SPARE));
    // On one drive it only gets another name.
    fits(spool) && (drive(spool) == drive(to) || fits(to))
}

/// Write everything a program has promised. All of it comes, or nothing.
pub fn promised(
    spool: &Spool,
    offer: &Offer,
    all: &[Promised],
    to: &Path,
    far: &Far,
) -> Result<Vec<PathBuf>, Fault> {
    let sum = all
        .iter()
        .filter_map(|p| p.size)
        .fold(0u64, u64::saturating_add);
    far.all.store(sum, Relaxed);
    let filling = spool.begin()?;
    if !has_room(&filling.at, to, sum) {
        return Err(Fault::NoRoom);
    }
    let outside = offer.is_from_outside();
    let ways: Vec<Vec<Name>> = all
        .iter()
        .map(|p| way(&p.name).ok_or_else(|| Fault::Name(p.name.to_string_lossy().into_owned())))
        .collect::<Result<_, _>>()?;
    let mut roots: Vec<Name> = vec![];
    let mut taken: HashSet<Vec<u16>> = HashSet::new();
    for (i, (p, way)) in all.iter().zip(&ways).enumerate() {
        if far.stop.load(Relaxed) {
            return Err(Fault::Ended);
        }
        let (last, above) = way.split_last().expect("a name has a part");
        let mut at = filling.at.clone();
        at.extend(above.iter().map(Name::os));
        std::fs::create_dir_all(long(&at))?;
        let key = |name: &Name| {
            fileops::names::fold(&fileops::names::wide(at.join(name.os()).as_os_str()))
        };
        let mut name = last.clone();
        if p.folder {
            std::fs::create_dir_all(long(&at.join(name.os())))?;
            taken.insert(key(&name));
        } else {
            // Two mails can have one subject.
            let mut n = 1;
            while !taken.insert(key(&name)) {
                n += 1;
                name = last.again(n, false)
            }
            let path = at.join(name.os());
            filling.file(&path, outside, p.written, |file| {
                let mut got = 0u64;
                let mut why = None;
                let took = offer.content(i, p.size, &mut |bytes| {
                    if far.stop.load(Relaxed) {
                        why = Some(Fault::Ended);
                        return Err(io::ErrorKind::Interrupted.into());
                    }
                    if let Err(e) = file.write_all(bytes) {
                        why = Some(e.into());
                        return Err(io::ErrorKind::Other.into());
                    }
                    got += bytes.len() as u64;
                    far.got.fetch_add(bytes.len() as u64, Relaxed);
                    Ok(())
                });
                let counted = took.map_err(|_| why.unwrap_or(Fault::Broke))?;
                match p.size {
                    Some(size) if counted && got < size => Err(Fault::Broke),
                    _ => Ok(()),
                }
            })?
        }
        let root = above.first().unwrap_or(&name);
        if !roots.iter().any(|r| r.fold() == root.fold()) {
            roots.push(root.clone())
        }
    }
    filling.whole(roots)
}
/// A file of its own for a picture or a text.
pub fn made(
    spool: &Spool,
    name: &str,
    bytes: &[u8],
    outside: bool,
    to: &Path,
) -> Result<Vec<PathBuf>, Fault> {
    let name = Name::text(name).map_err(|_| Fault::Name(name.into()))?;
    let filling = spool.begin()?;
    if !has_room(&filling.at, to, bytes.len() as u64) {
        return Err(Fault::NoRoom);
    }
    let path = filling.at.join(name.os());
    filling.file(&path, outside, None, |f| Ok(f.write_all(bytes)?))?;
    filling.whole(vec![name])
}

/// A shortcut to each of these files, wherever they are.
pub fn links(
    spool: &Spool,
    files: &[PathBuf],
    to: &Path,
    far: &Far,
) -> Result<Vec<PathBuf>, Fault> {
    let filling = spool.begin()?;
    // A shortcut takes a part of a drive that is some four thousand bytes.
    if !has_room(&filling.at, to, files.len() as u64 * 4096) {
        return Err(Fault::NoRoom);
    }
    let mut names: Vec<Name> = vec![];
    let mut taken: HashSet<Vec<u16>> = HashSet::new();
    for file in files {
        if far.stop.load(Relaxed) {
            return Err(Fault::Ended);
        }
        let first = link_name(file).ok_or_else(|| Fault::Name(said_as::name(file)))?;
        // From several folders they may have one name.
        let mut name = first.clone();
        let mut n = 1;
        while !taken.insert(name.fold()) {
            n += 1;
            name = first.again(n, false)
        }
        let path = long(&filling.at.join(name.os()));
        write_link(file, &path).map_err(io::Error::from)?;
        std::fs::File::options()
            .write(true)
            .open(&path)?
            .sync_all()?;
        names.push(name)
    }
    filling.whole(names)
}
/// `a.txt - Shortcut.lnk`, as Explorer calls it. The top of a drive goes by
/// its letter.
fn link_name(file: &Path) -> Option<Name> {
    let own: Vec<u16> = match file.file_name() {
        Some(name) => name.encode_wide().collect(),
        None => file.as_os_str().encode_wide().take(1).collect(),
    };
    let more: Vec<u16> = said_as::SHORTCUT.encode_utf16().collect();
    let mut keep = own.len().min(255 - more.len());
    // Never the half of a letter.
    if keep < own.len() && (0xd800..0xdc00).contains(&own[keep - 1]) {
        keep -= 1
    }
    Name::new(&[&own[..keep], &more].concat()).ok()
}
fn write_link(file: &Path, to: &Path) -> windows::core::Result<()> {
    use windows::{
        core::{Interface, HSTRING},
        Win32::{
            System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER},
            UI::Shell::{IShellLinkW, ShellLink},
        },
    };
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(file))?;
        if let Some(folder) = file.parent() {
            // Where a program that is started by it looks for its files.
            let _ = link.SetWorkingDirectory(&HSTRING::from(folder));
        }
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(to), true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::ffi::OsStringExt;

    #[test]
    fn a_shortcut_is_called_by_its_file() {
        let name = |file: &str| link_name(Path::new(file)).unwrap().to_string();
        assert_eq!(name(r"C:\a\b.txt"), "b.txt - Shortcut.lnk");
        assert_eq!(name(r"E:\"), "E - Shortcut.lnk");
        let long = name(&format!(r"C:\{}😀.txt", "x".repeat(300)));
        assert_eq!(long.encode_utf16().count(), 255);
        assert!(long.ends_with("x - Shortcut.lnk"))
    }

    #[test]
    fn no_name_leads_out_of_its_folder() {
        let way = |name: &str| {
            let way = way(std::ffi::OsStr::new(name))?;
            let all: Vec<String> = way.iter().map(ToString::to_string).collect();
            Some(all.join("|"))
        };
        for bad in [
            r"..\x", r"a\..\b", r"C:\x", r"\x", r"a\\b", "x:y", "", ".", r"\\s\x", "...",
            "x::$DATA",
        ] {
            assert_eq!(way(bad), None, "{bad}")
        }
        for (name, is) in [
            ("a.txt", "a.txt"),
            (r"Trip\sea.jpg", "Trip|sea.jpg"),
            ("Re: no", "-"),
            ("what? a/b.txt", "what_ a_b.txt"),
            ("dots. ", "dots"),
            ("nul.txt", "_nul.txt"),
            ("COM1", "_COM1"),
            ("a\u{7}b", "a_b"),
        ] {
            assert_eq!(way(name).as_deref().unwrap_or("-"), is, "{name}")
        }
        assert_eq!(way(&"x".repeat(300)).unwrap().len(), 255);
        // Half of a letter is a name all the same.
        let odd = OsString::from_wide(&[0xd83d, 0x41]);
        assert_eq!(super::way(&odd).unwrap()[0].os(), odd)
    }
}
