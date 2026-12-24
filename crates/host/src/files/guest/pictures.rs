//! `sable.exe --files-pictures`: looks into files with whoever knows their
//! type. It has the picture of a file drawn, turns the pages of a document,
//! says how long a film is, and brings a file here that is only online. It
//! does one at a time, so whichever hangs or ends the process is the one it
//! was asked for, and costs that alone.
//!
//! It is no part of the guest of the menu, which is not to wait for a film.
//! [`Maker`] is Files' end of it. What comes from there is read as a
//! stranger's.
use super::keeper::{self, Start};
use platform_win::{
    insides::{self, pages, Document, Film},
    pictures,
    pipe::{self, Pipe},
    Apartment,
};
use render::Image;
use std::{
    io,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        io::{AsRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::HANDLE,
    System::{Diagnostics::Debug::*, Threading::*},
};

/// A file has this long. A film on a disk that has to wake up needs some of
/// it.
const LIMIT: Duration = Duration::from_secs(if cfg!(test) { 5 } else { 6 });
/// One that comes from the cloud has longer, and whoever looks can leave.
const FETCHED: Duration = Duration::from_secs(1800);
const HEARS: Duration = Duration::from_secs(2);
/// Whoever gives up waits so long for the end of what was begun: a new
/// process takes about as long to start.
const GRACE: Duration = Duration::from_millis(250);
/// So often it is asked whether anybody still waits.
const ASKS: Duration = Duration::from_millis(40);
/// The longest edge there is, and the longest path.
const WIDE: u32 = 2560;
const LONG: usize = 1 << 15;
/// How a question begins. Another copy of this program may be a newer one.
const VERSION: u16 = 2;

/// What somebody wants to know of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    /// Its picture, as large as fits a square.
    Picture(u32),
    /// How large the pages of a document are.
    Pages,
    /// One of them, so many pixels wide.
    Page(u32, u32),
    Film,
    /// To have it here.
    Fetch,
}
impl What {
    /// Its number, and the two that go with it.
    fn written(self) -> [u32; 3] {
        match self {
            Self::Picture(px) => [0, px, 0],
            Self::Pages => [1, 0, 0],
            Self::Page(n, wide) => [2, n, wide],
            Self::Film => [3, 0, 0],
            Self::Fetch => [4, 0, 0],
        }
    }
    fn read([what, a, b]: [u32; 3]) -> Option<Self> {
        Some(match what {
            0 => Self::Picture(a.min(WIDE)),
            1 => Self::Pages,
            2 => Self::Page(a, b.min(WIDE)),
            3 => Self::Film,
            4 => Self::Fetch,
            _ => return None,
        })
    }
}

/// A process that looks into files. It ends with this. After an error it is
/// not to be asked again.
pub struct Maker {
    process: OwnedHandle,
    pipe: Pipe,
}
impl Maker {
    pub fn new(start: &Start) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let (process, pipe) = keeper::begin(start, &format!("pictures-{n}"))?;
        Ok(Self { process, pipe })
    }
    /// Nothing where there is none.
    pub fn picture(
        &self,
        path: &Path,
        px: u32,
        go_on: &dyn Fn() -> bool,
    ) -> io::Result<Option<Image>> {
        let px = px.min(WIDE);
        let answer = self.ask(What::Picture(px), path, LIMIT, go_on)?;
        self.image(answer, (px, px))
    }
    /// How large each page of a document is. None where it is no document.
    pub fn pages(&self, path: &Path, go_on: &dyn Fn() -> bool) -> io::Result<Vec<(f32, f32)>> {
        let (count, by) = self.ask(What::Pages, path, LIMIT, go_on)?;
        if count as usize > pages::PAGES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut sides = vec![0; count as usize * 8];
        self.pipe.read(&mut sides, by)?;
        let side = |s: &[u8; 4]| f32::from_le_bytes(*s);
        let sides: Vec<f32> = sides.as_chunks::<4>().0.iter().map(side).collect();
        if !sides.iter().all(|s| (1. ..1e6).contains(s)) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(sides
            .as_chunks::<2>()
            .0
            .iter()
            .map(|s| (s[0], s[1]))
            .collect())
    }
    pub fn page(
        &self,
        path: &Path,
        n: u32,
        wide: u32,
        go_on: &dyn Fn() -> bool,
    ) -> io::Result<Option<Image>> {
        let wide = wide.min(WIDE);
        let answer = self.ask(What::Page(n, wide), path, LIMIT, go_on)?;
        self.image(answer, (wide, pages::HIGH))
    }
    pub fn film(&self, path: &Path, go_on: &dyn Fn() -> bool) -> io::Result<Film> {
        let (_, by) = self.ask(What::Film, path, LIMIT, go_on)?;
        let mut rest = [0; 16];
        self.pipe.read(&mut rest, by)?;
        let [a, b, c, d, e, f, g, h, size @ ..] = rest;
        let long = f64::from_le_bytes([a, b, c, d, e, f, g, h]);
        let size = u64::from_le_bytes(size);
        let size = ((size >> 32) as u32, size as u32);
        let good = |n: u32| (1..=1 << 16).contains(&n);
        Ok(Film {
            long: Some(long).filter(|l| l.is_finite() && *l > 0.),
            size: Some(size).filter(|s| good(s.0) && good(s.1)),
        })
    }
    /// Whether all of it is here now.
    pub fn fetch(&self, path: &Path, go_on: &dyn Fn() -> bool) -> io::Result<bool> {
        self.ask(What::Fetch, path, FETCHED, go_on)
            .map(|answer| answer.0 == 1)
    }
    /// Ask, and wait for the first number of the answer. The rest of it has
    /// until the time that comes with it.
    fn ask(
        &self,
        what: What,
        path: &Path,
        long: Duration,
        go_on: &dyn Fn() -> bool,
    ) -> io::Result<(u32, Instant)> {
        let from = Instant::now();
        self.pipe.write(&question(what, path), from + HEARS)?;
        let by = from + long;
        let mut given_up = None;
        let mut first = [0; 4];
        loop {
            let some = (Instant::now() + ASKS).min(by);
            match self.pipe.read(&mut first, some) {
                Ok(()) => return Ok((u32::from_le_bytes(first), by)),
                Err(e) if e.kind() != io::ErrorKind::TimedOut || some == by => return Err(e),
                Err(_) => {}
            }
            if !go_on() && given_up.get_or_insert_with(Instant::now).elapsed() > GRACE {
                return Err(io::ErrorKind::Interrupted.into());
            }
        }
    }
    fn image(&self, (width, by): (u32, Instant), most: (u32, u32)) -> io::Result<Option<Image>> {
        if width == 0 {
            return Ok(None);
        }
        let mut height = [0; 4];
        self.pipe.read(&mut height, by)?;
        let height = u32::from_le_bytes(height);
        if width > most.0 || height == 0 || height > most.1 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut pixels = vec![0; width as usize * height as usize * 4];
        self.pipe.read(&mut pixels, by)?;
        // A colour above its own cover would shine.
        for p in pixels.as_chunks_mut::<4>().0 {
            let most = p[3];
            p[..3].iter_mut().for_each(|c| *c = (*c).min(most))
        }
        Ok(Some(Image {
            width,
            height,
            pixels,
        }))
    }
}
impl Drop for Maker {
    fn drop(&mut self) {
        unsafe {
            let _ = TerminateProcess(HANDLE(self.process.as_raw_handle()), 1);
        }
    }
}
fn question(what: What, path: &Path) -> Vec<u8> {
    let path: Vec<u16> = path.as_os_str().encode_wide().take(LONG).collect();
    let mut all = VERSION.to_le_bytes().to_vec();
    all.extend(what.written().into_iter().flat_map(u32::to_le_bytes));
    all.extend((path.len() as u32).to_le_bytes());
    all.extend(path.into_iter().flat_map(u16::to_le_bytes));
    all
}
/// What is asked next. Blocks until there is something, or until nobody can
/// ask any more.
fn asked(pipe: &Pipe) -> io::Result<(What, PathBuf)> {
    let mut head = [0; 18];
    let day = Duration::from_secs(86_400);
    while let Err(e) = pipe.read(&mut head, Instant::now() + day) {
        if e.kind() != io::ErrorKind::TimedOut {
            return Err(e);
        }
    }
    let [a, b, rest @ ..] = head;
    let number = |i: usize| u32::from_le_bytes([0, 1, 2, 3].map(|k| rest[i * 4 + k]));
    let what = What::read([number(0), number(1), number(2)]);
    let len = number(3) as usize;
    let (Some(what), VERSION, 0..=LONG) = (what, u16::from_le_bytes([a, b]), len) else {
        return Err(io::ErrorKind::InvalidData.into());
    };
    let mut path = vec![0; len * 2];
    pipe.read(&mut path, Instant::now() + HEARS)?;
    let wide = path.as_chunks::<2>().0.iter();
    let wide: Vec<u16> = wide.map(|two| u16::from_le_bytes(*two)).collect();
    Ok((what, std::ffi::OsString::from_wide(&wide).into()))
}
fn drawn(image: Option<Image>) -> Vec<u8> {
    let Some(image) = image else {
        return vec![0; 4];
    };
    let mut all = Vec::with_capacity(8 + image.pixels.len());
    all.extend(image.width.to_le_bytes());
    all.extend(image.height.to_le_bytes());
    all.extend(image.pixels);
    all
}
/// The document somebody looks at, for the next of its pages.
#[derive(Default)]
struct Held(Option<(PathBuf, Document)>);
impl Held {
    fn open(&mut self, path: PathBuf) -> Option<&Document> {
        self.0 = None;
        let document = Document::open(&path).ok()?;
        Some(&self.0.insert((path, document)).1)
    }
    fn page(&mut self, path: PathBuf, n: u32, wide: u32) -> Option<Image> {
        let there = self.0.as_ref().is_some_and(|h| h.0 == path);
        if !there {
            self.open(path)?;
        }
        self.0.as_ref()?.1.page(n, wide)
    }
    fn answer(&mut self, what: What, path: PathBuf) -> Vec<u8> {
        match what {
            What::Picture(px) => drawn(pictures::extract(&path, px)),
            What::Page(n, wide) => drawn(self.page(path, n, wide)),
            What::Pages => {
                let sizes = self.open(path).map(Document::sizes).unwrap_or_default();
                let mut all = (sizes.len() as u32).to_le_bytes().to_vec();
                all.extend(
                    sizes
                        .iter()
                        .flat_map(|s| [s.0, s.1])
                        .flat_map(f32::to_le_bytes),
                );
                all
            }
            What::Film => {
                let film = insides::film(&path);
                let (w, h) = film.size.unwrap_or_default();
                let mut all = 1u32.to_le_bytes().to_vec();
                all.extend(film.long.unwrap_or_default().to_le_bytes());
                all.extend((u64::from(w) << 32 | u64::from(h)).to_le_bytes());
                all
            }
            What::Fetch => u32::from(insides::fetch(&path)).to_le_bytes().into(),
        }
    }
}

pub fn role() -> crate::AnyResult<()> {
    if pipe::elevated() {
        return Err("Other makers' code never runs as an administrator".into());
    }
    let name = std::env::args().nth(2).ok_or("Files starts this one")?;
    run(&name)
}
pub fn run(name: &str) -> crate::AnyResult<()> {
    unsafe {
        // Whatever falls in here falls without a box.
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
        // The list that is looked at goes first.
        let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
    }
    let pipe = Pipe::connect(name, Instant::now() + Duration::from_secs(10))?;
    let pipe = std::sync::Arc::new(pipe);
    let (to, files) = mpsc::channel::<(What, PathBuf)>();
    let back = pipe.clone();
    std::thread::spawn(move || {
        let _apartment = Apartment::enter();
        let mut held = Held::default();
        for (what, path) in files {
            let answer = held.answer(what, path);
            if back.write(&answer, Instant::now() + HEARS).is_err() {
                break;
            }
        }
    });
    // Listens on while one is made, and so hears at once when Files is gone.
    while let Ok(next) = asked(&pipe) {
        if to.send(next).is_err() {
            break;
        }
    }
    unsafe {
        // The code of others is not asked to put itself away.
        let _ = TerminateProcess(GetCurrentProcess(), 0);
    }
    Ok(())
}

#[test]
fn a_question_comes_through_as_it_was_asked() {
    for what in [
        What::Picture(96),
        What::Pages,
        What::Page(7, 800),
        What::Film,
        What::Fetch,
    ] {
        assert_eq!(What::read(what.written()), Some(what));
    }
    assert_eq!(What::read([0, 1 << 20, 0]), Some(What::Picture(WIDE)));
    assert_eq!(What::read([9, 0, 0]), None);
    let all = question(What::Page(1, 2), Path::new("ab"));
    assert_eq!(all.len(), 18 + 4)
}
