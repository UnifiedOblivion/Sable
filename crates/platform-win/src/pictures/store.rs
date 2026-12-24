//! The pictures Windows keeps of files it has shown before, and the programs
//! that make them.
use super::{fit, Image};
use crate::{
    icons::{self, resized},
    listing::{out_of_reach, waits},
    Bitmap,
};
use std::{
    collections::HashMap,
    mem::ManuallyDrop,
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};
use windows::{
    core::{w, Result, HSTRING, PCWSTR, PWSTR},
    Win32::{Foundation::S_OK, System::Com::*, UI::Shell::*},
};

/// Windows' store. Each thread has its own way to it.
pub struct Store(IThumbnailCache);
impl Store {
    /// The thread is in an [`Apartment`](crate::Apartment).
    pub fn new() -> Result<Self> {
        unsafe { CoCreateInstance(&LocalThumbnailCache, None, CLSCTX_INPROC_SERVER).map(Self) }
    }
    /// The picture of a file as it is now, if there is one of that size.
    /// Nothing is made or written for it.
    pub fn find(&self, path: &Path, px: u32) -> Option<Image> {
        self.ask(path, px, WTS_INCACHEONLY)
    }
    fn ask(&self, path: &Path, px: u32, how: WTS_FLAGS) -> Option<Image> {
        waits::may();
        if out_of_reach(path) {
            return None;
        }
        unsafe {
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
            let (mut shared, mut said) = (None, WTS_CACHEFLAGS::default());
            self.0
                .GetThumbnail(&item, px, how, Some(&mut shared), Some(&mut said), None)
                .ok()?;
            // It has a smaller one only.
            if how == WTS_INCACHEONLY && said.contains(WTS_LOWQUALITY) {
                return None;
            }
            let shared: ISharedBitmap = shared?;
            // The bitmap stays theirs.
            let bitmap = ManuallyDrop::new(Bitmap(shared.GetSharedBitmap().ok()?));
            let image = icons::image_or_solid(&bitmap)?;
            let (w, h) = fit((image.width, image.height), (px, px));
            Some(resized(image, w, h))
        }
    }
}
/// Have whoever knows this type of file make its picture. That may be other
/// makers' code, and may never come back. Nothing is kept of it.
pub fn extract(path: &Path, px: u32) -> Option<Image> {
    let store = Store::new().ok()?;
    store.ask(path, px, WTS_EXTRACTDONOTCACHE)
}

/// Whether anybody makes pictures of this type of file. Only the registry is
/// asked, and what it said is known for a while.
pub fn has_picture(ending: &str) -> bool {
    const LASTS: Duration = Duration::from_secs(30);
    type Known = HashMap<Box<str>, (Instant, bool)>;
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    if ending.is_empty() {
        return false;
    }
    let known = || KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let last = known().as_ref().and_then(|k| k.get(ending).copied());
    if let Some((_, is)) = last.filter(|(at, _)| at.elapsed() < LASTS) {
        return is;
    }
    let is = [
        w!("{e357fccd-a995-4576-b01f-234630154e96}"),
        // As it was before Vista. Some still are.
        w!("{BB2E617C-0920-11d1-9A0B-00C04FC2D6C1}"),
    ]
    .into_iter()
    .any(|what| is_named(ending, what));
    let mut known = known();
    let all = known.get_or_insert_default();
    if all.len() >= 512 {
        all.clear()
    }
    all.insert(ending.into(), (Instant::now(), is));
    is
}
/// Windows' own wallpapers: whether it has pictures of them, and how long it
/// takes to say so. Nothing is made for it.
#[test]
#[ignore = "Measures. Run by name, in a release build"]
fn lab_of_the_store() {
    let _apartment = crate::Apartment::enter();
    let store = Store::new().unwrap();
    let mut folders = vec![std::path::PathBuf::from(r"C:\Windows\Web")];
    let mut all = vec![];
    while let Some(folder) = folders.pop() {
        for file in std::fs::read_dir(folder).unwrap().flatten() {
            if file.path().is_dir() {
                folders.push(file.path())
            } else {
                all.push(file.path())
            }
        }
    }
    for px in [96, 256] {
        let (mut hits, mut misses) = (vec![], vec![]);
        for path in &all {
            let from = Instant::now();
            let found = store.find(path, px);
            let ms = from.elapsed().as_secs_f64() * 1000.;
            if let Some(i) = &found {
                assert!(i.width <= px && i.height <= px);
                hits.push(ms)
            } else {
                misses.push(ms)
            }
        }
        for (what, mut times) in [("there", hits), ("not there", misses)] {
            times.sort_by(f64::total_cmp);
            let middle = times.get(times.len() / 2);
            println!("{px} px, {} {what}: {middle:.2?} ms", times.len())
        }
    }
    for ending in [
        "jpg", "mp4", "pdf", "docx", "mp3", "heic", "tif", "svg", "txt", "zip", "exe",
    ] {
        println!("{ending}: {}", has_picture(ending))
    }
}
fn is_named(ending: &str, what: PCWSTR) -> bool {
    let mut to = [0u16; 64];
    let mut n = to.len() as u32;
    let ending = HSTRING::from(format!(".{ending}"));
    let out = Some(PWSTR(to.as_mut_ptr()));
    let how = ASSOCF_NOTRUNCATE;
    let part = ASSOCSTR_SHELLEXTENSION;
    unsafe { AssocQueryStringW(how, part, &ending, what, out, &mut n) == S_OK }
}
