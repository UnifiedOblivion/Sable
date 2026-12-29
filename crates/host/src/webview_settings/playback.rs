//! One local recording or full-size screenshot for the Settings document. Only the private
//! shell pipe supplies a path. The browser can select bytes, never a file.
use crate::capture_storage;
use fileops::names::{fold, verbatim, wide};
use platform_win::{apart, files, insides, listing};
use std::{
    cell::RefCell,
    ffi::c_void,
    fs::File,
    os::windows::{
        fs::{FileExt, MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::PathBuf,
    rc::Rc,
    sync::{Arc, Mutex},
};
use webview2_com::{self as wv, Microsoft::Web::WebView2::Win32::*};
use windows::{
    core::{implement, w, Ref, Result, HRESULT, HSTRING, PCWSTR, PWSTR},
    Win32::{Foundation::*, Storage::FileSystem::*, System::Com::*},
};

const FILTER: PCWSTR = w!("https://*");
const PREFIX: &str = "https://sable-captures.invalid/v/";
const MEDIA: &str =
    "Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nAccept-Ranges: bytes\r\n";

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Video,
    Image,
}

impl Format {
    fn url(self, id: &str) -> Option<String> {
        let key = id.parse::<u64>().ok()?;
        (key.to_string() == id).then(|| match self {
            Self::Video => format!("{PREFIX}{key}.mp4"),
            Self::Image => format!("https://sable-captures.invalid/i/{key}.png"),
        })
    }

    fn valid(self, file: &File, len: u64) -> bool {
        match self {
            Self::Video => {
                // Like capture_poster, require a complete file type box.
                let mut head = [0; 8];
                file.seek_read(&mut head, 0).ok() == Some(head.len())
                    && &head[4..] == b"ftyp"
                    && (16..len).contains(&u64::from(u32::from_be_bytes(
                        head[..4].try_into().unwrap(),
                    )))
            }
            Self::Image => {
                // Limit decoded size from the opened PNG itself, independent
                // of the dimensions previously recorded on the Shelf.
                let mut head = [0; 24];
                if len > 170_000_000
                    || file.seek_read(&mut head, 0).ok() != Some(head.len())
                    || &head[..16] != b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"
                {
                    return false;
                }
                let w = u32::from_be_bytes(head[16..20].try_into().unwrap());
                let h = u32::from_be_bytes(head[20..24].try_into().unwrap());
                (1..=40_000_000).contains(&(u64::from(w) * u64::from(h)))
            }
        }
    }
}

pub(super) struct Clip {
    url: String,
    format: Format,
    drive: char,
    size: u64,
    // Browsers can hold old response streams long after leaving the page.
    // Revocation takes the file away from all of them without waiting for I/O.
    file: Mutex<Option<Arc<File>>>,
}

pub(super) fn open(id: &str, path: PathBuf) -> Option<Clip> {
    local(id, path, Format::Video)
}

pub(super) fn detail(id: &str, path: PathBuf) -> Option<Clip> {
    local(id, path, Format::Image)
}

/// Run on the pipe reader. Open once and deny writes for the lifetime
/// of the grant. No range request resolves the path again.
fn local(id: &str, path: PathBuf, format: Format) -> Option<Clip> {
    let url = format.url(id)?;
    let ext = if format == Format::Video {
        "mp4"
    } else {
        "png"
    };
    if !path.extension()?.eq_ignore_ascii_case(ext)
        || !files::allowed(&path)
        || listing::is_far(&path)
        || !files::direct(&path)
        || !capture_storage::allowed(&path)
    {
        return None;
    }
    let facts = insides::facts(&path)?;
    if facts.folder || facts.away || facts.size == 0 {
        return None;
    }
    let file = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .custom_flags((FILE_FLAG_OPEN_NO_RECALL | FILE_FLAG_OPEN_REPARSE_POINT).0)
        .open(&path)
        .ok()?;
    let meta = file.metadata().ok()?;
    let skip = FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_REPARSE_POINT
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
    if !meta.is_file() || meta.file_attributes() & skip.0 != 0 || meta.len() != facts.size {
        return None;
    }
    // OPEN_REPARSE_POINT covers the leaf. Reject a directory redirected
    // between the walk and the open, before reading any of the recording.
    let expected = wide(verbatim(&path)?.as_os_str());
    let mut actual = vec![0; expected.len() + 1];
    let length = unsafe {
        GetFinalPathNameByHandleW(
            HANDLE(file.as_raw_handle()),
            &mut actual,
            FILE_NAME_NORMALIZED,
        )
    } as usize;
    if length != expected.len() || fold(&actual[..length]) != fold(&expected) || apart::holds(&path)
    {
        return None;
    }
    if !format.valid(&file, meta.len()) {
        return None;
    }
    Some(Clip {
        url,
        format,
        drive: apart::letter_of(&path)?,
        size: meta.len(),
        file: Mutex::new(Some(Arc::new(file))),
    })
}

#[derive(Default)]
struct Current(RefCell<Option<Arc<Clip>>>);

impl Current {
    fn clear(&self) {
        if let Some(old) = self.0.take() {
            if let Ok(mut file) = old.file.lock() {
                file.take();
            }
        }
    }

    fn grant(&self, id: &str, clip: Option<Clip>) -> Option<String> {
        self.clear();
        let clip = clip.filter(|clip| !apart::is(clip.drive))?;
        let url = clip.format.url(id)?;
        if clip.url != url {
            return None;
        }
        self.0.replace(Some(Arc::new(clip)));
        Some(url)
    }

    fn get(&self, uri: &str) -> Option<Arc<Clip>> {
        self.0
            .borrow()
            .as_ref()
            .filter(|clip| clip.url == uri && !apart::is(clip.drive))
            .cloned()
    }
}

pub(super) struct Player {
    core: ICoreWebView2,
    token: i64,
    current: Rc<Current>,
}

impl Player {
    pub(super) fn grant(&self, id: &str, clip: Option<Clip>) -> Option<String> {
        self.current.grant(id, clip)
    }

    pub(super) fn clear(&self) {
        self.current.clear();
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.clear();
        unsafe {
            let _ = self.core.remove_WebResourceRequested(self.token);
            let _ = self
                .core
                .RemoveWebResourceRequestedFilter(FILTER, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
        }
    }
}

/// Install on the Settings STA before navigation. Intercept the entire
/// HTTPS scheme so even a malformed URL stays offline.
pub(super) unsafe fn install(
    core: &ICoreWebView2,
    env: &ICoreWebView2Environment,
) -> Result<Player> {
    let denied = env.CreateWebResourceResponse(
        None,
        404,
        w!("Not Found"),
        w!("Cache-Control: no-store\r\nContent-Length: 0\r\n"),
    )?;
    let current = Rc::new(Current::default());
    let active = current.clone();
    let env = env.clone();
    let handler = wv::WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
        let args = args.ok_or(E_POINTER)?;
        // Never return early with an unset response, even on a COM error.
        response(&args, &active, &env)
            .and_then(|reply| args.SetResponse(&reply))
            .or_else(|_| args.SetResponse(&denied))
    }));
    core.AddWebResourceRequestedFilter(FILTER, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
    let mut token = 0;
    if let Err(error) = core.add_WebResourceRequested(&handler, &mut token) {
        let _ =
            core.RemoveWebResourceRequestedFilter(FILTER, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
        return Err(error);
    }
    Ok(Player {
        core: core.clone(),
        token,
        current,
    })
}

unsafe fn response(
    args: &ICoreWebView2WebResourceRequestedEventArgs,
    current: &Current,
    env: &ICoreWebView2Environment,
) -> Result<ICoreWebView2WebResourceResponse> {
    let request = args.Request()?;
    let mut raw = PWSTR::null();
    request.Uri(&mut raw)?;
    let clip = current.get(&wv::take_pwstr(raw)).ok_or(E_ACCESSDENIED)?;
    request.Method(&mut raw)?;
    let method = wv::take_pwstr(raw);
    let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
    args.ResourceContext(&mut context)?;
    let expected = match clip.format {
        Format::Video => COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA,
        Format::Image => COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
    };
    if context != expected || !matches!(method.as_str(), "GET" | "HEAD") {
        return Err(E_ACCESSDENIED.into());
    }
    let headers = request.Headers()?;
    let mut present = false.into();
    headers.Contains(w!("Range"), &mut present)?;
    let range = if method == "GET" && present.as_bool() {
        headers.GetHeader(w!("Range"), &mut raw)?;
        Some(wv::take_pwstr(raw))
    } else {
        None
    };
    let reply = reply(clip, method == "HEAD", range.as_deref());
    env.CreateWebResourceResponse(
        reply.body.as_ref(),
        reply.status,
        reply.reason,
        &HSTRING::from(reply.headers),
    )
}

// A single HTTP byte range, inclusive on the wire. Chromium asks for a new
// range when seeking or reading an index at the end of a recording.
fn bytes(value: &str, size: u64) -> Option<(u64, u64)> {
    let (unit, range) = value.trim().split_once('=')?;
    if !unit.eq_ignore_ascii_case("bytes") || size == 0 {
        return None;
    }
    let number = |part: &str| {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        part.parse::<u64>().ok()
    };
    let (start, end) = range.split_once('-')?;
    let (start, end) = if start.is_empty() {
        (size.saturating_sub(number(end)?), size - 1)
    } else {
        (
            number(start)?,
            if end.is_empty() {
                size - 1
            } else {
                number(end)?.min(size - 1)
            },
        )
    };
    (start <= end).then_some((start, end))
}

struct Reply {
    status: i32,
    reason: PCWSTR,
    headers: String,
    body: Option<IStream>,
}

fn reply(clip: Arc<Clip>, head: bool, range: Option<&str>) -> Reply {
    let size = clip.size;
    let mime = match clip.format {
        Format::Video => "video/mp4",
        Format::Image => "image/png",
    };
    let (status, reason, start, len, content_range) = match range.filter(|_| !head) {
        None => (200, w!("OK"), 0, size, String::new()),
        Some(range) => match bytes(range, size) {
            Some((start, end)) => (
                206,
                w!("Partial Content"),
                start,
                end - start + 1,
                format!("Content-Range: bytes {start}-{end}/{size}\r\n"),
            ),
            None => (
                416,
                w!("Range Not Satisfiable"),
                0,
                0,
                format!("Content-Range: bytes */{size}\r\n"),
            ),
        },
    };
    Reply {
        status,
        reason,
        headers: format!("{MEDIA}Content-Type: {mime}\r\n{content_range}Content-Length: {len}\r\n"),
        body: (!head && len != 0).then(|| {
            Body {
                clip,
                start,
                len,
                at: Mutex::new(0),
            }
            .into()
        }),
    }
}

// WebView2 pulls response data on its background thread. Each agile stream
// has a range-relative cursor. Positional reads share just one file handle.
#[implement(IStream)]
struct Body {
    clip: Arc<Clip>,
    start: u64,
    len: u64,
    at: Mutex<u64>,
}

impl ISequentialStream_Impl for Body_Impl {
    fn Read(&self, dst: *mut c_void, count: u32, read: *mut u32) -> HRESULT {
        if !read.is_null() {
            unsafe { read.write(0) };
        }
        if count == 0 {
            return S_OK;
        }
        if dst.is_null() {
            return E_POINTER;
        }
        let Ok(mut at) = self.at.lock() else {
            return STG_E_READFAULT;
        };
        let wanted = (self.len - *at).min(u64::from(count)) as usize;
        let mut done = 0;
        while done < wanted {
            let Some(file) = self.clip.file.lock().ok().and_then(|file| file.clone()) else {
                return E_ABORT;
            };
            if apart::is(self.clip.drive) {
                return E_ABORT;
            }
            let chunk = (wanted - done).min(64 * 1024);
            // COM supplies count writable bytes, possibly uninitialized. Give
            // FileExt a valid slice and read directly into the caller's buffer.
            let buf = unsafe {
                let p = dst.cast::<u8>().add(done);
                p.write_bytes(0, chunk);
                std::slice::from_raw_parts_mut(p, chunk)
            };
            match file.seek_read(buf, self.start + *at) {
                Ok(0) | Err(_) => return STG_E_READFAULT,
                Ok(n) => {
                    *at += n as u64;
                    done += n;
                    if !read.is_null() {
                        unsafe { read.write(done as u32) };
                    }
                }
            }
        }
        if done == count as usize {
            S_OK
        } else {
            S_FALSE
        }
    }

    fn Write(&self, _: *const c_void, _: u32, _: *mut u32) -> HRESULT {
        STG_E_ACCESSDENIED
    }
}

impl IStream_Impl for Body_Impl {
    fn Seek(&self, delta: i64, origin: STREAM_SEEK, out: *mut u64) -> Result<()> {
        let mut at = self.at.lock().map_err(|_| STG_E_READFAULT)?;
        let base = match origin {
            STREAM_SEEK_SET => 0,
            STREAM_SEEK_CUR => *at,
            STREAM_SEEK_END => self.len,
            _ => return Err(E_INVALIDARG.into()),
        };
        *at = base
            .checked_add_signed(delta)
            .filter(|pos| *pos <= self.len)
            .ok_or(E_INVALIDARG)?;
        if !out.is_null() {
            unsafe { out.write(*at) };
        }
        Ok(())
    }

    fn Stat(&self, out: *mut STATSTG, _: &STATFLAG) -> Result<()> {
        if out.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe {
            out.write(STATSTG {
                r#type: STGTY_STREAM.0 as u32,
                cbSize: self.len,
                ..Default::default()
            })
        }
        Ok(())
    }

    fn Clone(&self) -> Result<IStream> {
        Ok(Body {
            clip: self.clip.clone(),
            start: self.start,
            len: self.len,
            at: Mutex::new(*self.at.lock().map_err(|_| STG_E_READFAULT)?),
        }
        .into())
    }
    fn Commit(&self, _: &STGC) -> Result<()> {
        Ok(())
    }
    fn SetSize(&self, _: u64) -> Result<()> {
        Err(STG_E_ACCESSDENIED.into())
    }
    fn CopyTo(&self, _: Ref<IStream>, _: u64, _: *mut u64, _: *mut u64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn Revert(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn LockRegion(&self, _: u64, _: u64, _: &LOCKTYPE) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn UnlockRegion(&self, _: u64, _: u64, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files_window::stage::Scratch;
    use std::fs;

    const SAMPLE: &[u8] = b"\0\0\0\x10ftypmp42\0\0\0\0abcdefghij";

    fn sample(dir: &Scratch) -> PathBuf {
        let path = dir.0.join("example.MP4");
        fs::write(&path, SAMPLE).unwrap();
        path
    }

    #[test]
    fn only_an_exact_grant_for_a_local_recording() {
        let dir = Scratch::new("play-grant");
        let path = sample(&dir);
        let active = Current::default();
        let src = "https://sable-captures.invalid/v/42.mp4";
        assert!(active.get(src).is_none());
        for id in ["", "+1", " 1", "01", "-1", "1/2", "18446744073709551616"] {
            assert!(open(id, path.clone()).is_none());
        }
        assert!(Format::Video.url("0").is_some());
        assert!(Format::Video.url("18446744073709551615").is_some());
        assert!(open("42", PathBuf::from(r"\\server\share\fake.mp4")).is_none());
        assert!(open("42", dir.0.join("missing.mp4")).is_none());
        assert!(open("42", dir.file("wrong.mp4")).is_none());
        assert!(open("42", dir.file("example.txt")).is_none());
        assert!(open("42", dir.0.join("sub").join("..").join("example.MP4")).is_none());

        let granted = active.grant("42", open("42", path.clone()));
        assert_eq!(granted.as_deref(), Some(src));
        for other in ["042.mp4", "43.mp4", "42.mp4?x", "../42.mp4", "%34%32.mp4"] {
            assert!(active.get(&format!("{PREFIX}{other}")).is_none());
        }
        assert!(active.get(src).is_some());
        assert!(active.grant("43", open("42", path.clone())).is_none());
        assert!(active.get(src).is_none());
        active.grant("42", open("42", path)).unwrap();
        assert!(active.grant("42", None).is_none());
        assert!(active.get(src).is_none());
    }

    #[test]
    fn zoom_only_serves_a_bounded_local_png_until_released() {
        let dir = Scratch::new("zoom-grant");
        let path = dir.0.join("detail.PNG");
        let png = render::encode_png(&render::Image {
            width: 3,
            height: 2,
            pixels: vec![255; 24],
        })
        .unwrap();
        fs::write(&path, &png).unwrap();
        let active = Current::default();
        assert!(open("8", path.clone()).is_none());
        let src = active.grant("8", detail("8", path.clone())).unwrap();
        assert_eq!(src, "https://sable-captures.invalid/i/8.png");
        assert!(active
            .get("https://sable-captures.invalid/v/8.mp4")
            .is_none());
        let response = reply(active.get(&src).unwrap(), false, None);
        assert!(response.headers.contains("Content-Type: image/png\r\n"));
        active.clear();
        assert!(active.get(&src).is_none());
        let mut wide = png;
        wide[16..20].copy_from_slice(&40_000_000u32.to_be_bytes());
        fs::write(&path, wide).unwrap();
        assert!(detail("8", path.clone()).is_none());
        fs::write(&path, SAMPLE).unwrap();
        assert!(detail("8", path).is_none());
    }

    #[test]
    fn a_recording_marked_offline_is_not_opened() {
        let dir = Scratch::new("play-offline");
        let path = sample(&dir);
        let name = HSTRING::from(path.as_os_str());
        unsafe { SetFileAttributesW(&name, FILE_ATTRIBUTE_OFFLINE) }.unwrap();
        assert!(open("1", path).is_none());
    }

    #[test]
    fn single_ranges_are_inclusive_and_unsatisfiable_ranges_report_size() {
        for (value, wanted) in [
            ("bytes=0-0", (0, 0)),
            ("bytes=1-", (1, 25)),
            ("bytes=-3", (23, 25)),
            ("bytes=-27", (0, 25)),
            ("Bytes=22-999", (22, 25)),
            ("bytes=0-25", (0, 25)),
        ] {
            assert_eq!(bytes(value, 26), Some(wanted));
        }
        assert_eq!(
            bytes("bytes=4294967296-", 1 << 33),
            Some((1 << 32, (1 << 33) - 1))
        );
        assert_eq!(bytes("bytes=0-", 0), None);
        let dir = Scratch::new("play-http");
        let clip = Arc::new(open("1", sample(&dir)).unwrap());
        let get = reply(clip.clone(), false, None);
        assert_eq!(get.status, 200);
        assert!(get.body.is_some());
        assert!(get.headers.contains("Content-Length: 26\r\n"));
        assert!(get.headers.contains("Accept-Ranges: bytes\r\n"));
        assert!(get.headers.contains("Cache-Control: no-store\r\n"));
        let head = reply(clip.clone(), true, Some("bytes=1-"));
        assert_eq!((head.status, head.headers), (get.status, get.headers));
        assert!(head.body.is_none());
        for invalid in [
            "bytes=26-",
            "bytes=5-4",
            "bytes=0-1,3-4",
            "bytes=+1-2",
            "bytes=-0",
            "bytes=1--1",
            "items=0-3",
            "bytes=-",
            "bytes=18446744073709551616-",
            "",
        ] {
            let error = reply(clip.clone(), false, Some(invalid));
            assert_eq!(error.status, 416, "{invalid}");
            assert!(error.headers.contains("Content-Range: bytes */26\r\n"));
            assert!(error.headers.contains("Content-Length: 0\r\n"));
            assert!(error.body.is_none());
        }
    }

    #[test]
    fn a_large_read_ends_at_the_range_boundary() {
        let dir = Scratch::new("play-blocks");
        let path = sample(&dir);
        let mut data = SAMPLE.to_vec();
        data.extend((0..150_000).map(|i| i as u8));
        fs::write(&path, &data).unwrap();
        let clip = Arc::new(open("1", path).unwrap());
        let stream = reply(clip, false, Some("bytes=26-140025")).body.unwrap();
        let mut buf = vec![0xffu8; 140_001];
        let mut count = 0;
        let status =
            unsafe { stream.Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut count)) };
        assert_eq!((status, count), (S_FALSE, 140_000));
        assert_eq!(&buf[..140_000], &data[26..140_026]);
        assert_eq!(buf[140_000], 0xff);
    }

    #[test]
    fn seeks_are_relative_to_each_response_and_clear_cancels_live_reads() {
        let dir = Scratch::new("play-seek");
        let path = sample(&dir);
        let active = Current::default();
        let src = active.grant("7", open("7", path.clone())).unwrap();
        let get = |range| reply(active.get(&src).unwrap(), false, Some(range));
        let part = get("bytes=17-21");
        assert_eq!(part.status, 206);
        assert!(part.headers.contains("Content-Range: bytes 17-21/26\r\n"));
        assert!(part.headers.contains("Content-Length: 5\r\n"));
        let stream = part.body.unwrap();
        let tail = get("bytes=-3").body.unwrap();
        let read = |s: &IStream, n| {
            let mut out = [0u8; 8];
            let mut count = u32::MAX;
            let status = unsafe { s.Read(out.as_mut_ptr().cast(), n, Some(&mut count)) };
            (status, out[..count as usize].to_vec())
        };
        unsafe {
            let mut stat = STATSTG::default();
            stream.Stat(&mut stat, STATFLAG_NONAME).unwrap();
            assert_eq!(stat.cbSize, 5);
            assert_eq!(read(&stream, 2), (S_OK, b"bc".to_vec()));
            let copy = stream.Clone().unwrap();
            assert_eq!(read(&tail, 8), (S_FALSE, b"hij".to_vec()));
            let mut pos = 0;
            stream.Seek(-1, STREAM_SEEK_END, Some(&mut pos)).unwrap();
            assert_eq!(pos, 4);
            assert_eq!(read(&stream, 8), (S_FALSE, b"f".to_vec()));
            assert_eq!(read(&stream, 1), (S_FALSE, vec![]));
            assert_eq!(read(&copy, 2), (S_OK, b"de".to_vec()));
            stream.Seek(-3, STREAM_SEEK_CUR, None).unwrap();
            assert!(stream.Seek(-3, STREAM_SEEK_CUR, None).is_err());
            assert!(stream.Seek(6, STREAM_SEEK_SET, None).is_err());
            assert_eq!(read(&stream, 1), (S_OK, b"d".to_vec()));
            stream.Seek(0, STREAM_SEEK_SET, None).unwrap();
            let next = active.grant("8", open("8", path.clone())).unwrap();
            assert!(active.get(&src).is_none());
            assert_eq!(read(&stream, 1), (E_ABORT, vec![]));
            assert_eq!(read(&copy, 1), (E_ABORT, vec![]));
            let next = reply(active.get(&next).unwrap(), false, None).body.unwrap();
            active.clear();
            assert_eq!(read(&next, 1), (E_ABORT, vec![]));
            // Both cancelled generations are still held by their consumers.
            fs::write(path, b"released").unwrap();
        }
    }
}
