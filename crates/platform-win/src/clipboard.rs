//! Writing to the clipboard: text, a picture, or files.
//!
//! A picture goes on as `CF_DIB`, which every app reads, and as `PNG`,
//! which keeps what the picture really is for the apps that read it. The
//! clipboard is opened by a window of the calling thread and closed again
//! on every way out.
use super::*;
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};
use windows::Win32::System::{
    DataExchange::*,
    Memory::*,
    Ole::{CF_DIB, CF_HDROP, CF_UNICODETEXT, DROPEFFECT_MOVE},
};

/// The clipboard's sequence number after the shell last wrote a picture.
/// A PNG that is ready later is added only while nothing else has been
/// copied since.
static OURS: AtomicU32 = AtomicU32::new(0);

/// Formats that are GDI handles, not HGLOBAL memory, and cannot be copied byte-wise.
const NON_MEMORY_FORMATS: [u32; 6] = [2, 3, 9, 14, 0x0080, 0x0082];

struct Open;
impl Open {
    fn new(owner: HWND) -> Result<Self> {
        unsafe { OpenClipboard(Some(owner))? }
        Ok(Self)
    }
    fn retry(owner: HWND) -> Result<Self> {
        let mut last = None;
        for _ in 0..10 {
            match Self::new(owner) {
                Ok(g) => return Ok(g),
                Err(e) => {
                    last = Some(e);
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
        }
        Err(last.unwrap_or_else(|| E_FAIL.into()))
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}
/// Read only Unicode text. Bound the read to what the caller can display.
pub fn read_text(owner: HWND, max_units: usize) -> Option<String> {
    let _open = Open::retry(owner).ok()?;
    unsafe {
        let handle = HGLOBAL(GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?.0);
        let n = (GlobalSize(handle) / 2).min(max_units);
        let ptr = GlobalLock(handle).cast::<u16>();
        if ptr.is_null() {
            return None;
        }
        let units = std::slice::from_raw_parts(ptr, n);
        let end = units.iter().position(|&u| u == 0).unwrap_or(n);
        let text = String::from_utf16_lossy(&units[..end]);
        let _ = GlobalUnlock(handle);
        Some(text)
    }
}
/// A byte copy of every memory-backed clipboard format.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipboardSnapshot {
    pub items: Vec<(u32, Vec<u8>)>,
}
/// Current system clipboard change sequence number.
pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}
/// Snapshot all memory-backed clipboard formats so a transient paste can restore them.
pub fn snapshot(owner: HWND) -> Option<ClipboardSnapshot> {
    let _open = Open::retry(owner).ok()?;
    let mut items = Vec::new();
    let mut fmt = 0u32;
    loop {
        fmt = unsafe { EnumClipboardFormats(fmt) };
        if fmt == 0 {
            break;
        }
        if NON_MEMORY_FORMATS.contains(&fmt) {
            continue;
        }
        unsafe {
            let Ok(h) = GetClipboardData(fmt) else {
                continue;
            };
            let hg = HGLOBAL(h.0);
            let size = GlobalSize(hg);
            if size == 0 || size > 64 * 1024 * 1024 {
                continue;
            }
            let p = GlobalLock(hg) as *const u8;
            if p.is_null() {
                continue;
            }
            items.push((fmt, std::slice::from_raw_parts(p, size).to_vec()));
            let _ = GlobalUnlock(hg);
        }
    }
    Some(ClipboardSnapshot { items })
}
/// Restore a previously snapshotted clipboard.
pub fn restore(owner: HWND, snap: &ClipboardSnapshot) -> bool {
    let Ok(_open) = Open::retry(owner) else {
        return false;
    };
    unsafe {
        if EmptyClipboard().is_err() {
            return false;
        }
    }
    for (fmt, bytes) in &snap.items {
        let _ = put(*fmt, bytes);
    }
    true
}
/// The registered format apps look for a PNG under.
pub fn png_format() -> u32 {
    unsafe { RegisterClipboardFormatW(windows::core::w!("PNG")) }
}
/// Hand bytes to the open clipboard. It owns them once it has taken them.
fn put(format: u32, bytes: &[u8]) -> Result<()> {
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1))?;
        let dest = GlobalLock(h);
        if dest.is_null() {
            let e = windows::core::Error::from_thread();
            let _ = GlobalFree(Some(h));
            return Err(e);
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), dest.cast(), bytes.len());
        let _ = GlobalUnlock(h);
        if let Err(e) = SetClipboardData(format, Some(HANDLE(h.0))) {
            let _ = GlobalFree(Some(h));
            return Err(e);
        }
        Ok(())
    }
}
pub fn text(owner: HWND, text: &str) -> Result<()> {
    text_with_flags(owner, text, false)
}
/// Put text on the clipboard. When `private` is true, marks it so Windows
/// Clipboard History (Win+V) and Cloud Clipboard skip transient voice pastes.
pub fn text_with_flags(owner: HWND, text: &str, private: bool) -> Result<()> {
    write_text(owner, text, private, None).map(|_| ())
}
/// Compare inside the clipboard lock so a later copy is never overwritten.
pub fn replace_text(owner: HWND, text: &str, expected: u32) -> Result<bool> {
    write_text(owner, text, false, Some(expected))
}
fn write_text(owner: HWND, text: &str, private: bool, expected: Option<u32>) -> Result<bool> {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let bytes = unsafe { std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2) };
    let _open = Open::retry(owner)?;
    if expected.is_some_and(|v| v == 0 || v != sequence()) {
        return Ok(false);
    }
    unsafe { EmptyClipboard()? }
    put(CF_UNICODETEXT.0 as u32, bytes)?;
    if private {
        let zero = 0u32.to_le_bytes();
        for name in [
            windows::core::w!("ExcludeClipboardContentFromMonitorProcessing"),
            windows::core::w!("CanIncludeInClipboardHistory"),
            windows::core::w!("CanUploadToCloudClipboard"),
        ] {
            let fmt = unsafe { RegisterClipboardFormatW(name) };
            if fmt != 0 {
                let _ = put(fmt, &zero);
            }
        }
    }
    Ok(true)
}
/// A picture as the bytes of a `CF_DIB`: a header, then the rows from the
/// bottom up. `pixels` is premultiplied BGRA from the top down. Where the
/// picture is clear it is laid over white, as most readers ignore alpha.
pub fn dib(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    let header = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width as i32,
        biHeight: height as i32,
        biPlanes: 1,
        biBitCount: 32,
        biSizeImage: width * height * 4,
        ..Default::default()
    };
    let row = width as usize * 4;
    let mut out = Vec::with_capacity(size_of::<BITMAPINFOHEADER>() + pixels.len());
    out.extend_from_slice(unsafe {
        std::slice::from_raw_parts(
            (&raw const header).cast::<u8>(),
            size_of::<BITMAPINFOHEADER>(),
        )
    });
    if row == 0 {
        return out;
    }
    for line in pixels.chunks_exact(row).take(height as usize).rev() {
        let start = out.len();
        out.extend_from_slice(line);
        for p in out[start..].as_chunks_mut::<4>().0 {
            let rest = 255 - p[3];
            if rest != 0 {
                for v in &mut p[..3] {
                    *v = v.saturating_add(rest)
                }
                p[3] = 255
            }
        }
    }
    out
}
/// Put a picture on the clipboard, with its PNG where there is one.
pub fn image(
    owner: HWND,
    width: u32,
    height: u32,
    pixels: &[u8],
    png: Option<&[u8]>,
) -> Result<()> {
    if pixels.len() as u64 != u64::from(width) * u64::from(height) * 4 || pixels.is_empty() {
        return Err(E_INVALIDARG.into());
    }
    let bytes = dib(width, height, pixels);
    {
        let _open = Open::new(owner)?;
        unsafe { EmptyClipboard()? }
        put(CF_DIB.0 as u32, &bytes)?;
        if let Some(png) = png {
            let _ = put(png_format(), png);
        }
    }
    OURS.store(unsafe { GetClipboardSequenceNumber() }, Ordering::Relaxed);
    Ok(())
}
/// Add the PNG of the picture `image` put there, unless something else has
/// been copied since. True when it was added.
pub fn add_png(owner: HWND, png: &[u8]) -> bool {
    unsafe {
        if GetClipboardSequenceNumber() != OURS.load(Ordering::Relaxed) {
            return false;
        }
        let added = Open::new(owner).is_ok_and(|_open| put(png_format(), png).is_ok());
        OURS.store(GetClipboardSequenceNumber(), Ordering::Relaxed);
        added
    }
}
/// The bytes of a `CF_HDROP` naming these files: what Explorer's Copy puts
/// on the clipboard.
pub(crate) fn drop_list(paths: &[PathBuf]) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    // DROPFILES: where the names start, a point, and that they are wide.
    let mut bytes = Vec::new();
    for v in [20u32, 0, 0, 0, 1] {
        bytes.extend_from_slice(&v.to_le_bytes())
    }
    for path in paths {
        // Unit by unit: a name need not be good UTF-16 to belong to a file.
        for unit in path.as_os_str().encode_wide().chain([0]) {
            bytes.extend_from_slice(&unit.to_le_bytes())
        }
    }
    bytes.extend_from_slice(&[0, 0]);
    bytes
}
/// Put files on the clipboard, to paste into a folder or a chat. A file on
/// a drive that may not be read is not offered.
pub fn files(owner: HWND, paths: &[PathBuf]) -> Result<()> {
    files_for(owner, paths, false)
}
/// The same, and with `cut` whoever pastes them is to move them.
pub fn files_for(owner: HWND, paths: &[PathBuf], cut: bool) -> Result<()> {
    if paths.is_empty() || paths.iter().any(|p| !crate::files::allowed(Path::new(p))) {
        return Err(E_INVALIDARG.into());
    }
    let bytes = drop_list(paths);
    let _open = Open::new(owner)?;
    unsafe { EmptyClipboard()? }
    if cut {
        // First, so that no one finds the files without it.
        let preferred =
            unsafe { RegisterClipboardFormatW(windows::core::w!("Preferred DropEffect")) };
        put(preferred, &DROPEFFECT_MOVE.0.to_le_bytes())?
    }
    put(CF_HDROP.0 as u32, &bytes)
}
#[test]
fn clipboard_bytes() {
    let header = size_of::<BITMAPINFOHEADER>();
    // Two rows, from the top: the DIB holds them from the bottom.
    let solid = [1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 10, 11, 12, 255];
    let d = dib(2, 2, &solid);
    assert_eq!(d.len(), header + 16);
    assert_eq!(&d[..4], &(header as u32).to_le_bytes());
    assert_eq!(&d[4..12], &[2, 0, 0, 0, 2, 0, 0, 0]);
    assert_eq!(&d[header..header + 8], &[7, 8, 9, 255, 10, 11, 12, 255]);
    assert_eq!(&d[header + 8..], &[1, 2, 3, 255, 4, 5, 6, 255]);
    // Clear, and half clear, over white.
    let d = dib(2, 1, &[0, 0, 0, 0, 0, 64, 128, 128]);
    assert_eq!(&d[header..], &[255, 255, 255, 255, 127, 191, 255, 255]);
    let list = drop_list(&[r"C:\a.png".into(), r"C:\ö.txt".into()]);
    assert_eq!(&list[..4], &20u32.to_le_bytes());
    assert_eq!(list[16], 1);
    let names: Vec<u16> = list[20..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes(*b))
        .collect();
    assert_eq!(String::from_utf16_lossy(&names), "C:\\a.png\0C:\\ö.txt\0\0");
    // Nothing on the excluded drive is offered, and nothing is opened to
    // find that out.
    assert!(files(HWND::default(), &[r"D:\x.png".into()]).is_err());
    assert!(files(HWND::default(), &[]).is_err());
    assert!(image(HWND::default(), 2, 2, &[0; 4], None).is_err());
    assert_ne!(png_format(), 0)
}
