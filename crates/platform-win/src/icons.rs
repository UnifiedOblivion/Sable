use super::{discovery::Application, *};
use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use std::{
    collections::{HashMap, VecDeque},
    fs,
    io::{Read, Write},
    path::Path,
    sync::{mpsc, Arc},
};
use windows::{
    core::HSTRING,
    Win32::{Storage::FileSystem::FILE_ATTRIBUTE_NORMAL, System::Com::*, UI::Shell::*},
};

/// The source of an icon request that names a file and an index in it,
/// read from `Application::icon_location`, in place of a shell item.
pub const STOCK: &str = "Stock";
#[derive(Debug)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}
impl Image {
    pub fn accent(&self) -> u32 {
        let mut rgb = [0u64; 3];
        let mut sum = 0;
        for p in self.pixels.as_chunks::<4>().0.iter().step_by(4) {
            let weight =
                (p[..3].iter().max().unwrap() - p[..3].iter().min().unwrap()) as u64 * p[3] as u64;
            for i in 0..3 {
                rgb[i] += p[i] as u64 * weight
            }
            sum += weight;
        }
        if sum == 0 {
            return 0x9987ed;
        }
        ((rgb[2] / sum) << 16 | (rgb[1] / sum) << 8 | (rgb[0] / sum)) as u32
    }
}
fn pixels(b: &Bitmap) -> Option<Image> {
    unsafe {
        let mut bm = BITMAP::default();
        if GetObjectW(
            b.0.into(),
            size_of::<BITMAP>() as i32,
            Some((&raw mut bm).cast()),
        ) == 0
        {
            return None;
        }
        let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
        if !(1..=1024).contains(&w) || !(1..=1024).contains(&h) {
            return None;
        }
        let mut data = vec![0; (w * h * 4) as usize];
        let dc = MemoryDc(CreateCompatibleDC(None));
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        if GetDIBits(
            dc.0,
            b.0,
            0,
            h as u32,
            Some(data.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        ) != h
        {
            return None;
        }
        Some(Image {
            width: w as u32,
            height: h as u32,
            pixels: data,
        })
    }
}
fn repair(img: &mut Image, mask: Option<&Image>) -> bool {
    if img.pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
        let Some(mask) = mask.filter(|m| m.width == img.width && m.height >= img.height) else {
            return false;
        };
        for (p, m) in img
            .pixels
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(mask.pixels.as_chunks::<4>().0)
        {
            if m[0] == 0 {
                p[3] = 255
            } else {
                p.fill(0)
            }
        }
    }
    if img
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .any(|p| p[..3].iter().any(|v| *v > p[3]))
    {
        for p in img.pixels.as_chunks_mut::<4>().0 {
            let a = p[3] as u16;
            for v in &mut p[..3] {
                *v = ((*v as u16 * a + 127) / 255) as u8
            }
        }
    }
    img.pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 0)
}
pub fn fallback(path: &str) -> Option<Image> {
    shell_icon(path, false)
}
fn shell_icon(path: &str, by_type: bool) -> Option<Image> {
    if !by_type && crate::listing::is_icon_apart(Path::new(path)) {
        return None;
    }
    let _others = crate::listing::KeptOut::of_icon(Path::new(path));
    unsafe {
        let mut file = SHFILEINFOW::default();
        if SHGetFileInfoW(
            &HSTRING::from(path),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut file),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON
                | SHGFI_LARGEICON
                | if by_type {
                    SHGFI_USEFILEATTRIBUTES
                } else {
                    SHGFI_FLAGS(0)
                },
        ) == 0
        {
            return None;
        }
        drawn(&Icon(file.hIcon))
    }
}
/// A picture Windows handed over, with its clear parts put right.
pub fn image_of(bitmap: &Bitmap) -> Option<Image> {
    let mut img = pixels(bitmap)?;
    repair(&mut img, None).then_some(img)
}
/// The same for one that may have no clear parts, where Windows leaves out
/// that it is solid.
pub(crate) fn image_or_solid(bitmap: &Bitmap) -> Option<Image> {
    let mut img = pixels(bitmap)?;
    let all = img.pixels.as_chunks_mut::<4>().0;
    if all.iter().all(|p| p[3] == 0) {
        all.iter_mut().for_each(|p| p[3] = 255)
    }
    repair(&mut img, None).then_some(img)
}
/// A square picture made smaller.
pub fn smaller(img: Image, px: u32) -> Image {
    resized(img, px, px)
}
/// A picture in another size. Every new pixel is the mean of what it covers,
/// so no line of a small icon is lost between two samples.
pub fn resized(img: Image, wide: u32, high: u32) -> Image {
    if (img.width, img.height) == (wide, high) || wide == 0 || high == 0 {
        return img;
    }
    let (w, h) = (img.width as f32, img.height as f32);
    let cover = |i: u32, to: u32, from: f32| {
        let (a, b) = (
            i as f32 * from / to as f32,
            (i + 1) as f32 * from / to as f32,
        );
        (a.floor() as usize..(b.ceil() as usize).min(from as usize)).map(move |s| {
            let share = (b.min(s as f32 + 1.) - a.max(s as f32)).max(0.);
            (s, share)
        })
    };
    let mut pixels = Vec::with_capacity((wide * high * 4) as usize);
    for y in 0..high {
        for x in 0..wide {
            let (mut sum, mut all) = ([0f32; 4], 0f32);
            for (v, down) in cover(y, high, h) {
                for (u, across) in cover(x, wide, w) {
                    let share = down * across;
                    let at = (v * img.width as usize + u) * 4;
                    for (s, p) in sum.iter_mut().zip(&img.pixels[at..at + 4]) {
                        *s += *p as f32 * share
                    }
                    all += share
                }
            }
            pixels.extend(sum.map(|s| (s / all.max(1e-6)).round() as u8))
        }
    }
    Image {
        width: wide,
        height: high,
        pixels,
    }
}
pub(crate) fn drawn(icon: &Icon) -> Option<Image> {
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(icon.0, &mut info).ok()?;
        let (color, mask) = (Bitmap(info.hbmColor), Bitmap(info.hbmMask));
        let mut img = pixels(&color)?;
        repair(&mut img, pixels(&mask).as_ref()).then_some(img)
    }
}
/// Where Windows keeps one of its stock icons: a file and a resource index.
/// The user's own choice of icon, where they made one, is what comes back.
pub fn stock(id: SHSTOCKICONID) -> Option<(String, i32)> {
    let mut info = SHSTOCKICONINFO {
        cbSize: size_of::<SHSTOCKICONINFO>() as u32,
        ..Default::default()
    };
    unsafe { SHGetStockIconInfo(id, SHGSI_ICONLOCATION, &mut info).ok()? };
    let path = String::from_utf16_lossy(info.szPath.split(|v| *v == 0).next()?);
    (!path.is_empty() && crate::files::allowed(Path::new(&path))).then_some((path, info.iIcon))
}
/// The icon at one index of a file, drawn large.
pub fn located(path: &str, index: i32) -> Option<Image> {
    if !crate::files::allowed(Path::new(path)) {
        return None;
    }
    unsafe {
        let mut icon = HICON::default();
        if SHDefExtractIconW(&HSTRING::from(path), index, 0, Some(&mut icon), None, 128) != S_OK
            || icon.is_invalid()
        {
            return None;
        }
        drawn(&Icon(icon))
    }
}
/// The size up to which Windows shows an icon as it is. A file that holds
/// none larger has it set into the middle of a faint frame above that.
const SMALL: u32 = 48;
/// Whether a picture is such a frame, with the icon small in the middle.
fn framed(img: &Image) -> bool {
    let (w, h) = (img.width, img.height);
    let alpha = |x: u32, y: u32| img.pixels[(y * w + x) as usize * 4 + 3];
    if w != h || w <= SMALL || img.pixels.len() < (w * h) as usize * 4 {
        return false;
    }
    let faint = |a: u8| (1..96).contains(&a);
    let middle = (w - SMALL) / 2..(w + SMALL).div_ceil(2);
    (0..w).all(|i| {
        [(i, 0), (i, h - 1), (0, i), (w - 1, i)]
            .iter()
            .all(|&(x, y)| faint(alpha(x, y)))
    }) && (0..h)
        .all(|y| (0..w).all(|x| alpha(x, y) < 96 || middle.contains(&x) && middle.contains(&y)))
}
pub fn extract(path: &str) -> Option<Image> {
    if crate::listing::is_icon_apart(Path::new(path)) {
        return None;
    }
    let _others = crate::listing::KeptOut::of_icon(Path::new(path));
    unsafe {
        if let Ok(f) =
            SHCreateItemFromParsingName::<_, _, IShellItemImageFactory>(&HSTRING::from(path), None)
        {
            for size in [128, 96, SMALL as i32] {
                if let Ok(bitmap) = f
                    .GetImage(
                        SIZE { cx: size, cy: size },
                        SIIGBF_ICONONLY | SIIGBF_SCALEUP,
                    )
                    .map(Bitmap)
                {
                    if let Some(mut img) = pixels(&bitmap) {
                        if repair(&mut img, None) && !framed(&img) {
                            return Some(img);
                        }
                    }
                }
            }
        }
    }
    fallback(path)
}
fn key(app: &Application) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    let mut feed = |s: &[u8]| {
        for &v in s {
            hash = (hash ^ v as u64).wrapping_mul(0x100000001b3)
        }
    };
    feed(app.id.as_bytes());
    if app.package_modified != 0 {
        feed(&app.package_modified.to_le_bytes())
    }
    if let Some((_, index)) = app.icon_location.as_ref().filter(|_| app.source == STOCK) {
        feed(&index.to_le_bytes())
    }
    for path in [&app.icon, &app.executable] {
        feed(path.as_bytes());
        if let Ok(m) = fs::metadata(path).and_then(|m| m.modified()) {
            feed(
                &m.duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos()
                    .to_le_bytes(),
            )
        }
    }
    hash
}
fn encode(img: &Image) -> Option<Vec<u8>> {
    let mut z = ZlibEncoder::new(vec![], Compression::fast());
    z.write_all(&img.width.to_le_bytes()).ok()?;
    z.write_all(&img.height.to_le_bytes()).ok()?;
    z.write_all(&img.pixels).ok()?;
    z.finish().ok()
}
fn decode(data: &[u8]) -> Option<Image> {
    let mut z = ZlibDecoder::new(data);
    let mut header = [0; 8];
    z.read_exact(&mut header).ok()?;
    let width = u32::from_le_bytes(header[..4].try_into().ok()?);
    let height = u32::from_le_bytes(header[4..].try_into().ok()?);
    if !(1..=512).contains(&width) || !(1..=512).contains(&height) {
        return None;
    }
    let mut pixels = vec![0; (width * height * 4) as usize];
    z.read_exact(&mut pixels).ok()?;
    if z.read(&mut [0]).ok()? != 0 {
        return None;
    }
    // Versions before 0.8 kept icons in their frames. Those are read anew.
    Some(Image {
        width,
        height,
        pixels,
    })
    .filter(|img| !framed(img))
}
type Records = HashMap<u64, Vec<u8>>;
fn unpack(mut data: &[u8]) -> Option<Records> {
    data = data.strip_prefix(b"OBIC02")?;
    let mut map = Records::new();
    while !data.is_empty() {
        let id = u64::from_le_bytes(data.get(..8)?.try_into().ok()?);
        let len = u32::from_le_bytes(data.get(8..12)?.try_into().ok()?) as usize;
        if len > 1024 * 1024 || map.len() >= 2048 {
            return None;
        }
        map.insert(id, data.get(12..12 + len)?.to_vec());
        data = &data[12 + len..]
    }
    Some(map)
}
fn pack(map: &Records) -> Vec<u8> {
    let mut data = b"OBIC02".to_vec();
    for (id, buf) in map.iter().take(2048) {
        if data.len() + 12 + buf.len() > 32 * 1024 * 1024 {
            break;
        }
        data.extend(id.to_le_bytes());
        data.extend((buf.len() as u32).to_le_bytes());
        data.extend(buf)
    }
    data
}
fn load(path: &Path) -> Records {
    fs::metadata(path)
        .ok()
        .filter(|m| m.len() <= 32 * 1024 * 1024)
        .and_then(|_| fs::read(path).ok())
        .and_then(|data| unpack(&data))
        .unwrap_or_default()
}
/// How long the saved icons stay in memory after the last one asked for.
const KEEP_DISK: std::time::Duration = std::time::Duration::from_secs(20);
#[derive(Default, serde::Serialize)]
pub struct Counts {
    pub extracted: usize,
    pub hits: usize,
    pub failed: usize,
    pub persisted: usize,
    pub decoded_bytes: usize,
}
pub struct Cache {
    pub images: HashMap<String, Arc<Image>>,
    pub counts: Counts,
    order: VecDeque<String>,
    pending: std::collections::HashSet<String>,
    send: mpsc::Sender<Request>,
    receive: mpsc::Receiver<Reply>,
}
enum Request {
    Load(Box<Application>, bool),
    Promote(String),
}
fn enqueue(jobs: &mut VecDeque<Box<Application>>, request: Request) {
    match request {
        Request::Load(app, true) => jobs.push_front(app),
        Request::Load(app, false) => jobs.push_back(app),
        Request::Promote(id) => {
            if let Some(i) = jobs.iter().position(|a| a.id == id) {
                let job = jobs.remove(i).unwrap();
                jobs.push_front(job)
            }
        }
    }
}
struct Reply {
    id: String,
    image: Option<Image>,
    hit: bool,
    persisted: usize,
}
impl Cache {
    pub fn new(
        thread: u32,
        msg: u32,
        refresh: bool,
        directory: Option<std::path::PathBuf>,
    ) -> Self {
        let (send, requests) = mpsc::channel::<Request>();
        let (results, receive) = mpsc::channel();
        std::thread::spawn(move || {
            let Some(path) = directory.map(|p| p.join("icons_cache.bin")) else {
                return;
            };
            let mut disk = load(&path);
            loop {
                // Every icon ever drawn is in there, a few megabytes. Give
                // it up once no more are asked for, and read it again when
                // one is.
                let first = match requests.recv_timeout(KEEP_DISK) {
                    Ok(first) => first,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        drop(std::mem::take(&mut disk));
                        let Ok(first) = requests.recv() else { break };
                        disk = load(&path);
                        first
                    }
                };
                let mut jobs = VecDeque::new();
                enqueue(&mut jobs, first);
                if jobs.is_empty() {
                    continue;
                }
                if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
                    break;
                }

                let mut dirty = false;
                let mut completed = Vec::new();
                while !jobs.is_empty() {
                    for item in requests.try_iter() {
                        enqueue(&mut jobs, item)
                    }
                    let app = jobs.pop_front().unwrap();
                    let id = key(&app);
                    let cached = disk
                        .get(&id)
                        .filter(|_| !refresh)
                        .and_then(|bytes| decode(bytes));
                    let hit = cached.is_some();
                    let image = cached
                        .or_else(|| match &app.icon_location {
                            Some((path, index)) if app.source == STOCK => located(path, *index),
                            _ if app.source == "Scoped file" => shell_icon(&app.icon, true),
                            _ => extract(&app.icon),
                        })
                        .or_else(|| {
                            (!app.executable.is_empty())
                                .then(|| extract(&app.executable))
                                .flatten()
                        });
                    if !hit {
                        if let Some(data) = image.as_ref().and_then(encode) {
                            if disk.len() >= 2048 {
                                disk.clear()
                            }
                            disk.insert(id, data);
                            dirty = true
                        }
                    }
                    completed.push(Reply {
                        id: app.id,
                        image,
                        hit,
                        persisted: 0,
                    });
                    if jobs.is_empty() || completed.len() >= 4 {
                        if dirty && jobs.is_empty() {
                            if let Err(e) = storage::save(&path, &pack(&disk)) {
                                eprintln!("Icon cache: {e}")
                            }
                        }
                        for mut reply in completed.drain(..) {
                            reply.persisted = disk.len();
                            if results.send(reply).is_err() {
                                break;
                            }
                        }
                        unsafe {
                            let _ = PostThreadMessageW(thread, msg, WPARAM(0), LPARAM(0));
                        }
                    }
                }
                unsafe { CoUninitialize() }
            }
        });
        Self {
            images: HashMap::new(),
            order: VecDeque::new(),
            counts: Default::default(),
            pending: Default::default(),
            send,
            receive,
        }
    }
    pub fn invalidate(&mut self) {
        self.order.clear();
        self.images.clear();
        self.counts.decoded_bytes = 0;
    }
    pub fn request(&mut self, app: &Application, urgent: bool) {
        if self.images.contains_key(&app.id) {
            self.order.retain(|id| id != &app.id);
            self.order.push_back(app.id.clone());
            return;
        }
        if app.icon.is_empty()
            || [&app.icon, &app.executable]
                .iter()
                .any(|s| Path::new(s).is_absolute() && !crate::files::allowed(Path::new(s)))
        {
            return;
        }
        if self.pending.insert(app.id.clone()) {
            let _ = self.send.send(Request::Load(Box::new(app.clone()), urgent));
        } else if urgent {
            let _ = self.send.send(Request::Promote(app.id.clone()));
        }
    }
    pub fn drain(&mut self, wait: bool) {
        while !self.pending.is_empty() {
            let r = if wait {
                self.receive
                    .recv_timeout(std::time::Duration::from_secs(12))
                    .ok()
            } else {
                self.receive.try_recv().ok()
            };
            let Some(r) = r else { break };
            self.pending.remove(&r.id);
            self.counts.persisted = r.persisted;
            let Some(image) = r.image else {
                self.counts.failed += 1;
                continue;
            };
            if r.hit {
                self.counts.hits += 1
            } else {
                self.counts.extracted += 1
            }
            if image.pixels.len() > 2359296 {
                continue;
            }
            self.counts.decoded_bytes += image.pixels.len();
            self.order.push_back(r.id.clone());
            self.images.insert(r.id, Arc::new(image));
            while self.order.len() > 256 || self.counts.decoded_bytes > 2359296 {
                let oldest = self.order.pop_front().unwrap();
                self.counts.decoded_bytes -= self.images.remove(&oldest).unwrap().pixels.len();
            }
        }
    }
}
/// Held by each test that draws shell icons, so their counts of this
/// process's handles do not see one another.
#[cfg(test)]
pub(crate) static SHELL: std::sync::Mutex<()> = std::sync::Mutex::new(());
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visible_jobs_jump_the_queue() {
        let mut jobs = VecDeque::new();
        for id in ["A", "B", "C"] {
            enqueue(
                &mut jobs,
                Request::Load(
                    Box::new(Application {
                        id: id.into(),
                        ..Default::default()
                    }),
                    false,
                ),
            )
        }
        enqueue(&mut jobs, Request::Promote("C".into()));
        assert_eq!(jobs.len(), 3);
        assert_eq!(jobs[0].id, "C");
        assert_eq!(jobs[1].id, "A");
    }
    #[test]
    fn legacy_mask_and_straight_alpha() {
        let mut img = Image {
            width: 2,
            height: 1,
            pixels: vec![4, 5, 6, 0, 255, 255, 255, 0],
        };
        let mask = Image {
            width: 2,
            height: 1,
            pixels: vec![0, 0, 0, 0, 255, 255, 255, 0],
        };
        assert!(!repair(&mut img, None));
        assert!(repair(&mut img, Some(&mask)));
        assert_eq!(img.pixels, [4, 5, 6, 255, 0, 0, 0, 0]);
        img.pixels[4..].copy_from_slice(&[255, 128, 0, 128]);
        assert!(repair(&mut img, None));
        assert_eq!(&img.pixels[4..], &[128, 64, 0, 128]);
    }
    /// A small icon in the middle of a faint frame is no picture to keep. A
    /// plate, a mark with room round it and one with a shadow are.
    #[test]
    fn a_small_icon_in_a_frame_is_read_again() {
        let picture = |side: u32, alpha: &dyn Fn(u32, u32) -> u8| Image {
            width: side,
            height: side,
            pixels: (0..side * side)
                .flat_map(|i| [0, 0, 0, alpha(i % side, i / side)])
                .collect(),
        };
        let edge = |x: u32, y: u32| x.min(y) == 0 || x.max(y) == 127;
        let small = |x: u32, y: u32| (44..85).contains(&x) && (41..87).contains(&y);
        let icon = |x, y| if small(x, y) { 255 } else { 0 };
        let frame = picture(128, &|x, y| if edge(x, y) { 38 } else { icon(x, y) });
        assert!(framed(&frame) && decode(&encode(&frame).unwrap()).is_none());
        for whole in [
            picture(128, &|_, _| 255),
            picture(128, &icon),
            // Its shadow reaches the edge, and it is no small icon.
            picture(128, &|x, y| {
                let mark = (20..108).contains(&x) && (20..108).contains(&y);
                if mark {
                    255
                } else {
                    20
                }
            }),
            picture(48, &|x, y| if x.min(y) == 0 { 38 } else { 255 }),
        ] {
            assert!(!framed(&whole) && decode(&encode(&whole).unwrap()).is_some())
        }
    }
    #[test]
    fn roundtrip_and_corruption() {
        let img = Image {
            width: 1,
            height: 1,
            pixels: vec![2, 4, 8, 255],
        };
        let data = pack(&HashMap::from([(1, encode(&img).unwrap())]));
        assert_eq!(
            decode(&unpack(&data).unwrap()[&1]).unwrap().pixels,
            img.pixels
        );
        assert!(unpack(&data[..data.len() - 1]).is_none());
        assert!(decode(b"bad").is_none())
    }
    #[test]
    fn shell_handles() {
        // The counts below are of the whole process: one icon test at a time.
        let _one = SHELL.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let path = format!(r"{}\explorer.exe", std::env::var("WINDIR").unwrap());
            let shell = extract(&path).unwrap();
            assert_eq!((shell.width, shell.height), (128, 128));
            assert!(fallback(&path).is_some());
            // Other tests open objects of their own meanwhile, so a leak is
            // one that shows on every attempt.
            let clean = (0..4).any(|_| {
                let before = Stats::read().unwrap();
                for _ in 0..12 {
                    assert!(extract(&path).is_some());
                    assert!(fallback(&path).is_some());
                }
                let after = Stats::read().unwrap();
                after.gdi <= before.gdi && after.user <= before.user
            });
            assert!(clean);
            CoUninitialize();
        }
    }
}
