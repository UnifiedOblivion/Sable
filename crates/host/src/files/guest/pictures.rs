//! `sable.exe --files-pictures`: has the makers of a type of file draw its
//! picture. It does one at a time, so whichever hangs or ends the process is
//! the one it was asked for, and costs that picture alone.
//!
//! It is no part of the guest of the menu, which is not to wait for a film.
//! [`Maker`] is Files' end of it. What comes from there is read as a
//! stranger's.
use super::keeper::{self, Start};
use platform_win::{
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
const LIMIT: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 6 });
const HEARS: Duration = Duration::from_secs(2);
/// The longest edge there is, and the longest path.
const WIDE: u32 = 2048;
const LONG: usize = 1 << 15;
/// How a question begins. Another copy of this program may be a newer one.
const VERSION: u16 = 1;

/// A process that makes pictures. It ends with this.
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
    /// Nothing where there is none. After an error it is not asked again.
    pub fn picture(&self, path: &Path, px: u32) -> io::Result<Option<Image>> {
        self.pipe
            .write(&question(path, px), Instant::now() + HEARS)?;
        let by = Instant::now() + LIMIT;
        let mut size = [0; 8];
        self.pipe.read(&mut size, by)?;
        let side = |i: usize| u32::from_le_bytes([0, 1, 2, 3].map(|k| size[i + k]));
        let (width, height) = (side(0), side(4));
        if width == 0 {
            return Ok(None);
        }
        let most = px.min(WIDE);
        if width > most || height == 0 || height > most {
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
fn question(path: &Path, px: u32) -> Vec<u8> {
    let path: Vec<u16> = path.as_os_str().encode_wide().take(LONG).collect();
    let mut all = VERSION.to_le_bytes().to_vec();
    all.extend((px.min(WIDE) as u16).to_le_bytes());
    all.extend((path.len() as u32).to_le_bytes());
    all.extend(path.into_iter().flat_map(u16::to_le_bytes));
    all
}
/// The next file that is asked for. Blocks until there is one, or until
/// nobody can ask any more.
fn asked(pipe: &Pipe) -> io::Result<(PathBuf, u32)> {
    let mut head = [0; 8];
    let day = Duration::from_secs(86_400);
    while let Err(e) = pipe.read(&mut head, Instant::now() + day) {
        if e.kind() != io::ErrorKind::TimedOut {
            return Err(e);
        }
    }
    let [a, b, c, d, len @ ..] = head;
    let len = u32::from_le_bytes(len) as usize;
    if u16::from_le_bytes([a, b]) != VERSION || len > LONG {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut path = vec![0; len * 2];
    pipe.read(&mut path, Instant::now() + HEARS)?;
    let wide = path.as_chunks::<2>().0.iter();
    let wide: Vec<u16> = wide.map(|two| u16::from_le_bytes(*two)).collect();
    let path = std::ffi::OsString::from_wide(&wide).into();
    Ok((path, u16::from_le_bytes([c, d]).into()))
}
fn answer(image: Option<Image>) -> Vec<u8> {
    let Some(image) = image else {
        return vec![0; 8];
    };
    let mut all = Vec::with_capacity(8 + image.pixels.len());
    all.extend(image.width.to_le_bytes());
    all.extend(image.height.to_le_bytes());
    all.extend(image.pixels);
    all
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
    let (to, files) = mpsc::channel::<(PathBuf, u32)>();
    let back = pipe.clone();
    std::thread::spawn(move || {
        let _apartment = Apartment::enter();
        for (path, px) in files {
            let image = pictures::extract(&path, px);
            if back.write(&answer(image), Instant::now() + HEARS).is_err() {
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
