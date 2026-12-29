//! Images that are read here, preferring the decoders Windows itself brings.
use super::{
    fit,
    head::{passes, Form, Head},
    turned, Image,
};
use crate::listing::{out_of_reach, verbatim, waits};
use std::{fs::File, io::Read, os::windows::io::FromRawHandle, path::Path, sync::Mutex};
use windows::{
    core::{Interface, Result, GUID, PCWSTR},
    Win32::{
        Foundation::{GENERIC_READ, HANDLE},
        Graphics::Imaging::*,
        Storage::FileSystem::*,
        System::Com::*,
    },
};

/// A file that is larger is not read for a picture.
const BYTES: u64 = 64 << 20;
/// An image of more points is not opened, and one that has to be held whole
/// not above the second. That is some 160 MB for a moment. Above the third
/// one of them waits for the other.
const POINTS: u64 = 160_000_000;
const WHOLE: u64 = 40_000_000;
const MUCH: u64 = 12_000_000;
const PASSES: usize = 100;
/// Up to so many points, and bytes, an image is made in a moment.
const QUICK: u64 = 2_000_000;
/// What says how large an image is stands in its first part, and so does the
/// small picture of a camera.
const BEGIN: usize = 128 << 10;
/// Lines of the result that are asked for in one go.
const LINES: u32 = 16;

/// Why there is no picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Miss {
    /// It is damaged, or no image, or cannot be read.
    None,
    /// It is a sound one as far as is known, and more than is read here.
    Large,
    /// It is not on this PC, and would have to be fetched.
    Away,
    /// Whoever asked has given up.
    Over,
}
impl From<windows::core::Error> for Miss {
    fn from(_: windows::core::Error) -> Self {
        Self::None
    }
}
impl From<std::io::Error> for Miss {
    fn from(_: std::io::Error) -> Self {
        Self::None
    }
}
pub type Made<T> = std::result::Result<T, Miss>;

/// A file as it is, whoever else has it open. One that lies in a cloud is
/// not fetched by this, even if it went there a moment ago.
pub fn open(path: &Path) -> Made<(File, u64)> {
    waits::may();
    if out_of_reach(path) {
        return Err(Miss::None);
    }
    let name = verbatim(path);
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let flags = FILE_FLAG_OPEN_NO_RECALL | FILE_FLAG_SEQUENTIAL_SCAN;
    unsafe {
        let handle = CreateFileW(
            PCWSTR(name.as_ptr()),
            GENERIC_READ.0,
            share,
            None,
            OPEN_EXISTING,
            flags,
            None,
        )?;
        let file = File::from_raw_handle(handle.0);
        let mut what = FILE_ATTRIBUTE_TAG_INFO::default();
        GetFileInformationByHandleEx(
            HANDLE(handle.0),
            FileAttributeTagInfo,
            (&raw mut what).cast(),
            size_of_val(&what) as u32,
        )?;
        let away = FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_OPEN
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
        if what.FileAttributes & away.0 != 0 {
            return Err(Miss::Away);
        }
        let mut size = 0;
        GetFileSizeEx(HANDLE(handle.0), &mut size)?;
        Ok((file, size as u64))
    }
}
/// Reads on to so many bytes, or to the end.
pub fn read(from: &mut File, to: &mut Vec<u8>, n: usize, go_on: &dyn Fn() -> bool) -> Made<()> {
    while to.len() < n {
        if !go_on() {
            return Err(Miss::Over);
        }
        let step = (n - to.len()).min(1 << 20) as u64;
        if from.by_ref().take(step).read_to_end(to)? == 0 {
            break;
        }
    }
    Ok(())
}
/// How large the image in a file is as it is seen, by its first bytes.
pub fn size(path: &Path) -> Option<(u32, u32)> {
    let (mut file, _) = open(path).ok()?;
    let mut bytes = vec![];
    // Some cameras write megabytes about themselves before they say it.
    for n in [BEGIN, 4 << 20] {
        read(&mut file, &mut bytes, n, &|| true).ok()?;
        if let Some(head) = Head::read(&bytes) {
            return Some(lying(head.size, head.turn));
        }
    }
    None
}

/// Makes pictures out of images. Each thread has its own.
pub struct Maker(IWICImagingFactory);
impl Maker {
    /// The thread is in an [`Apartment`](crate::Apartment).
    pub fn new() -> Result<Self> {
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map(Self) }
    }
    /// The image in a file, as large as fits a box. `go_on` is asked every
    /// few milliseconds.
    pub fn picture(&self, path: &Path, room: (u32, u32), go_on: &dyn Fn() -> bool) -> Made<Image> {
        self.picture_or(path, room, go_on, &|| None)
    }
    /// The same. `there` may know one that was made before, and is asked where
    /// that is less work than to make it: Windows needs some three
    /// milliseconds to say that it has none, and most images take less.
    pub fn picture_or(
        &self,
        path: &Path,
        room: (u32, u32),
        go_on: &dyn Fn() -> bool,
        there: &dyn Fn() -> Option<Image>,
    ) -> Made<Image> {
        let (mut file, size) = open(path)?;
        let mut bytes = vec![];
        read(&mut file, &mut bytes, BEGIN, go_on)?;
        if let Some(small) = self.small(&bytes, room, go_on)? {
            return Ok(small);
        }
        let head = Head::read(&bytes);
        if head.is_none() && !bytes.starts_with(&[0xff, 0xd8, 0xff]) {
            return Err(Miss::None);
        }
        let points = head.map_or(u64::MAX, |h| u64::from(h.size.0) * u64::from(h.size.1));
        if points > QUICK || size > QUICK {
            if let Some(image) = there() {
                return Ok(image);
            }
        }
        if size > BYTES {
            return Err(Miss::Large);
        }
        read(&mut file, &mut bytes, size as usize, go_on)?;
        self.image(&bytes, room, go_on)
    }
    /// The one a camera has put into its photo, where it is large enough and
    /// shows the same. It costs a hundredth of the whole.
    fn small(
        &self,
        begin: &[u8],
        room: (u32, u32),
        go_on: &dyn Fn() -> bool,
    ) -> Made<Option<Image>> {
        let found = || {
            let head = Head::read(begin)?;
            let of = begin.get(head.small.clone()?)?;
            let small = Head::read(of)?;
            // Some have bars above and below, and some were left as they
            // were when the photo was cut.
            let shape = |(w, h): (u32, u32)| w as f32 / h as f32;
            let same = (shape(small.size) / shape(head.size) - 1.).abs() < 0.02;
            let room = lying(room, head.turn);
            let to = fit(head.size, room);
            let enough = small.size.0 >= to.0 && small.size.1 >= to.1;
            (same && enough).then_some((of, small, room, head.turn))
        };
        let Some((of, small, room, turn)) = found() else {
            return Ok(None);
        };
        match self.decode(of, &small, room, go_on) {
            Ok(image) => Ok(Some(turned(image, turn))),
            Err(Miss::Over) => Err(Miss::Over),
            Err(_) => Ok(None),
        }
    }
    /// The image that these bytes are.
    pub fn image(&self, bytes: &[u8], room: (u32, u32), go_on: &dyn Fn() -> bool) -> Made<Image> {
        let head = Head::read(bytes).ok_or(Miss::None)?;
        let image = self.decode(bytes, &head, lying(room, head.turn), go_on)?;
        Ok(turned(image, head.turn))
    }
    fn decode(
        &self,
        bytes: &[u8],
        head: &Head,
        room: (u32, u32),
        go_on: &dyn Fn() -> bool,
    ) -> Made<Image> {
        fits(head.size, head.whole)?;
        if head.form == Form::Jpeg && head.whole && passes(bytes) > PASSES {
            return Err(Miss::None);
        }
        static HELD: Mutex<()> = Mutex::new(());
        let much = head.whole && u64::from(head.size.0) * u64::from(head.size.1) > MUCH;
        let _held = much.then(|| HELD.lock().unwrap_or_else(|e| e.into_inner()));
        if !go_on() {
            return Err(Miss::Over);
        }
        let class: &GUID = match head.form {
            Form::Jpeg => &CLSID_WICJpegDecoder,
            Form::Png => &CLSID_WICPngDecoder,
            Form::Gif => &CLSID_WICGifDecoder,
            Form::Bmp => &CLSID_WICBmpDecoder,
            Form::Webp => &CLSID_WICWebpDecoder,
        };
        unsafe {
            // It reads from the bytes, which outlive all of these.
            let stream = self.0.CreateStream()?;
            stream.InitializeFromMemory(bytes)?;
            let decoder: IWICBitmapDecoder =
                match CoCreateInstance(class, None, CLSCTX_INPROC_SERVER) {
                    Ok(decoder) => decoder,
                    // The WebP extension is optional, including on Windows Server.
                    Err(_) if head.form == Form::Webp => return self.webp(bytes, room, go_on),
                    Err(e) => return Err(e.into()),
                };
            decoder.Initialize(&stream, WICDecodeMetadataCacheOnDemand)?;
            let frame = decoder.GetFrame(0)?;
            let mut size = (0, 0);
            frame.GetSize(&mut size.0, &mut size.1)?;
            // What the decoder has read has the last word.
            fits(size, head.whole)?;
            let to = fit(size, room);
            // What may be clear is mixed as it is seen. The others are made
            // small first, which is less to turn.
            let source: IWICBitmapSource = frame.cast()?;
            let source = match head.form {
                Form::Jpeg => self.as_drawn(&self.sized(&source, size, to)?)?,
                _ => self.sized(&self.as_drawn(&source)?, size, to)?,
            };
            lines(&source, to, go_on)
        }
    }
    /// Without the Windows extension, read just the first frame. Limit the
    /// fallback more tightly because the codec and WIC both hold the frame.
    fn webp(&self, bytes: &[u8], room: (u32, u32), go_on: &dyn Fn() -> bool) -> Made<Image> {
        if bytes.len() as u64 > BYTES {
            return Err(Miss::Large);
        }
        let mut decoder =
            image_webp::WebPDecoder::new(std::io::Cursor::new(bytes)).map_err(|_| Miss::None)?;
        let size @ (w, h) = decoder.dimensions();
        fits(size, true)?;
        if u64::from(w) * u64::from(h) > MUCH {
            return Err(Miss::Large);
        }
        if !go_on() {
            return Err(Miss::Over);
        }
        let (format, stride) = if decoder.has_alpha() {
            (GUID_WICPixelFormat32bppRGBA, w * 4)
        } else {
            (GUID_WICPixelFormat24bppRGB, w * 3)
        };
        let mut data = vec![0; decoder.output_buffer_size().ok_or(Miss::Large)?];
        decoder.read_image(&mut data).map_err(|_| Miss::None)?;
        if !go_on() {
            return Err(Miss::Over);
        }
        let to = fit(size, room);
        unsafe {
            let frame = self
                .0
                .CreateBitmapFromMemory(w, h, &format, stride, &data)?;
            let source = self.as_drawn(&frame.cast()?)?;
            lines(&self.sized(&source, size, to)?, to, go_on)
        }
    }
    unsafe fn as_drawn(&self, from: &IWICBitmapSource) -> Result<IWICBitmapSource> {
        let turn = self.0.CreateFormatConverter()?;
        turn.Initialize(
            from,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.,
            WICBitmapPaletteTypeCustom,
        )?;
        turn.cast()
    }
    unsafe fn sized(
        &self,
        from: &IWICBitmapSource,
        size: (u32, u32),
        to: (u32, u32),
    ) -> Result<IWICBitmapSource> {
        if size == to {
            return Ok(from.clone());
        }
        let small = self.0.CreateBitmapScaler()?;
        small.Initialize(from, to.0, to.1, WICBitmapInterpolationModeFant)?;
        small.cast()
    }
}
/// A box laid on its side with the picture that is to stand in it.
fn lying((w, h): (u32, u32), turn: u8) -> (u32, u32) {
    if turn >= 5 {
        (h, w)
    } else {
        (w, h)
    }
}
fn fits((w, h): (u32, u32), whole: bool) -> Made<()> {
    let most = if whole { WHOLE } else { POINTS };
    if w == 0 || h == 0 {
        return Err(Miss::None);
    }
    if u64::from(w) * u64::from(h) > most {
        return Err(Miss::Large);
    }
    Ok(())
}
unsafe fn lines(
    from: &IWICBitmapSource,
    (w, h): (u32, u32),
    go_on: &dyn Fn() -> bool,
) -> Made<Image> {
    let across = w as usize * 4;
    let mut pixels = vec![0; across * h as usize];
    for (i, some) in pixels.chunks_mut(across * LINES as usize).enumerate() {
        if !go_on() {
            return Err(Miss::Over);
        }
        let at = WICRect {
            X: 0,
            Y: (i as u32 * LINES) as i32,
            Width: w as i32,
            Height: (some.len() / across) as i32,
        };
        from.CopyPixels(&at, across as u32, some)?
    }
    // One that shows nothing would look as if there were no file.
    if pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
        return Err(Miss::None);
    }
    Ok(Image {
        width: w,
        height: h,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::{super::sample, *};
    use crate::listing::tests::Scratch;
    use std::time::Instant;

    const ALL: [Form; 5] = [Form::Jpeg, Form::Png, Form::Gif, Form::Bmp, Form::Webp];
    const BOX: (u32, u32) = (96, 96);
    fn on() -> bool {
        true
    }
    fn made<T>(work: impl FnOnce(&Maker) -> T) -> T {
        let _apartment = crate::Apartment::enter();
        work(&Maker::new().unwrap())
    }
    /// The colour in the middle of one of the eight bands of a sample, by
    /// where it is of the whole.
    fn at(i: &Image, x: f32, y: f32) -> [i32; 3] {
        let (x, y) = (i.width as f32 * x, i.height as f32 * y);
        let p = (y as u32 * i.width + x as u32) as usize * 4;
        [0, 1, 2].map(|k| i32::from(i.pixels[p + k]))
    }
    fn near(a: [i32; 3], b: [i32; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 26)
    }

    #[test]
    fn the_common_images_are_made_small() {
        made(|m| {
            for form in ALL {
                let bytes = sample::image(form, (640, 480), 3).unwrap();
                let image = m
                    .image(&bytes, BOX, &on)
                    .unwrap_or_else(|e| panic!("{form:?}: {e:?}"));
                if form == Form::Webp {
                    assert_eq!((image.width, image.height), (1, 1));
                    continue;
                }
                assert_eq!((image.width, image.height), (96, 72), "{form:?}");
                assert_eq!(image.pixels.len(), 96 * 72 * 4);
                if form != Form::Gif {
                    // Blue, green and red of the third band.
                    let is = at(&image, 0.31, 0.5);
                    assert!(
                        near(is, [97 * 5 % 256, 100, 53 * 5 % 256]),
                        "{form:?} {is:?}"
                    )
                }
            }
        })
    }
    #[test]
    fn webp_without_the_windows_extension() {
        made(|m| {
            let bytes = sample::image(Form::Webp, (1, 1), 0).unwrap();
            let image = m.webp(&bytes, BOX, &on).unwrap();
            assert_eq!((image.width, image.height), (1, 1));
            assert_eq!(image.pixels[3], 255);
            assert_eq!(m.webp(&bytes, BOX, &|| false).err(), Some(Miss::Over));
            assert_eq!(m.webp(&bytes[..20], BOX, &on).err(), Some(Miss::None));
        })
    }
    #[test]
    fn a_photo_stands_upright_and_its_small_one_is_taken() {
        let dir = Scratch::new("photo");
        made(|m| {
            // Six is a camera held upright: what lies left comes to the top.
            let held = sample::photo((640, 480), 6, (160, 120), 3).unwrap();
            let path = dir.join("held.jpg");
            std::fs::write(&path, &held).unwrap();
            let image = m.picture(&path, BOX, &on).unwrap();
            assert_eq!((image.width, image.height), (72, 96));
            let is = at(&image, 0.5, 0.31);
            assert!(near(is, [229, 100, 9]), "{is:?}");
            // The small one is of another colour here, to know it by.
            let other = sample::photo((640, 480), 1, (160, 120), 3).unwrap();
            let small = sample::image(Form::Jpeg, (160, 120), 40).unwrap();
            let mut two = sample::photo((640, 480), 1, (160, 120), 40).unwrap();
            let from = Head::read(&two).unwrap().small.unwrap();
            assert_eq!(&two[from.clone()], &small[..]);
            let whole = &other[Head::read(&other).unwrap().small.unwrap().end..];
            two.truncate(from.end);
            two.extend(whole);
            std::fs::write(&path, &two).unwrap();
            let image = m.picture(&path, BOX, &on).unwrap();
            let is = at(&image, 0.31, 0.5);
            assert!(near(is, [97 * 42 % 256, 100, 53 * 42 % 256]), "{is:?}");
            // It is too small for a large one, which comes from the whole.
            let image = m.picture(&path, (256, 256), &on).unwrap();
            assert_eq!(image.width, 256);
            assert!(near(at(&image, 0.31, 0.5), [229, 100, 9]));
            // One of another shape is not of this photo.
            let cut = sample::photo((640, 640), 1, (160, 120), 3).unwrap();
            std::fs::write(&path, &cut).unwrap();
            assert_eq!(m.picture(&path, BOX, &on).unwrap().height, 96)
        })
    }
    /// Images that are cut off, changed in places or longer than they say.
    /// Every one comes back as a picture or as none, in a short time.
    #[test]
    fn a_broken_image_does_no_harm() {
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut any = move |most: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % most.max(1) as u64) as usize
        };
        // By hand: SABLE_BROKEN=20000 cargo test ... a_broken_image
        let times = std::env::var("SABLE_BROKEN").ok();
        let times = times.and_then(|t| t.parse().ok()).unwrap_or(120);
        made(|m| {
            let mut slowest = 0.;
            for form in ALL {
                let whole = [
                    sample::image(form, (64, 48), 1).unwrap(),
                    sample::image(form, (301, 199), 2).unwrap(),
                ];
                let (mut some, mut none) = (0, 0);
                for n in 0..times {
                    let mut bytes = whole[n % 2].clone();
                    match n % 4 {
                        0 => bytes.truncate(any(bytes.len())),
                        // Most of what decides is at the beginning.
                        1 => (0..1 + any(6)).for_each(|_| {
                            let i = any(bytes.len().min(200));
                            bytes[i] = any(256) as u8
                        }),
                        2 => (0..1 + any(40)).for_each(|_| {
                            let i = any(bytes.len());
                            bytes[i] = any(256) as u8
                        }),
                        _ => {
                            // A piece of it a second time, somewhere else.
                            let (a, b) = (any(bytes.len()), any(bytes.len()));
                            let piece = bytes[a.min(b)..a.max(b)].to_vec();
                            let to = any(bytes.len());
                            bytes.splice(to..to, piece);
                        }
                    }
                    let from = Instant::now();
                    match m.image(&bytes, BOX, &on) {
                        Ok(i) => {
                            assert!(i.width <= 96 && i.height <= 96);
                            assert_eq!(i.pixels.len() as u32, i.width * i.height * 4);
                            some += 1
                        }
                        Err(_) => none += 1,
                    }
                    slowest = f64::max(slowest, from.elapsed().as_secs_f64())
                }
                println!("{form:?}: {some} still show something, {none} do not");
                assert!(none > 0)
            }
            println!("the slowest took {:.0} ms", slowest * 1000.);
            assert!(slowest < 5.)
        })
    }
    #[test]
    fn one_that_says_it_is_huge_is_not_opened() {
        made(|m| {
            // A few bytes that would fill the memory of any PC.
            let mut png = sample::image(Form::Png, (64, 48), 1).unwrap();
            png[16..24].copy_from_slice(&[0, 0, 0xff, 0xff, 0, 0, 0xff, 0xff]);
            assert_eq!(m.image(&png, BOX, &on).unwrap_err(), Miss::Large);
            let mut gif = sample::image(Form::Gif, (64, 48), 1).unwrap();
            gif[6..10].fill(0xff);
            assert_eq!(m.image(&gif, BOX, &on).unwrap_err(), Miss::Large);
            // A small one that is gone through again and again.
            let mut jpeg = b"\xff\xd8\xff\xc2\0\x0b\x08\x08\0\x08\0\x01\x01\x11\0".to_vec();
            jpeg.extend(b"\xff\xda\0\x08\x01\x01\0\0\0\0".repeat(5000));
            assert_eq!(m.image(&jpeg, BOX, &on).unwrap_err(), Miss::None)
        })
    }
    #[test]
    fn whoever_waits_can_give_up() {
        made(|m| {
            let large = sample::image(Form::Png, (2000, 1500), 1).unwrap();
            let asked = std::cell::Cell::new(0);
            let twice = || {
                asked.set(asked.get() + 1);
                asked.get() < 3
            };
            assert_eq!(m.image(&large, BOX, &twice).unwrap_err(), Miss::Over);
            assert_eq!(asked.get(), 3)
        })
    }
    #[test]
    fn what_is_no_image_or_not_here_has_no_picture() {
        let dir = Scratch::new("none");
        made(|m| {
            let none = |name: &str, bytes: &[u8]| {
                let path = dir.join(name);
                std::fs::write(&path, bytes).unwrap();
                m.picture(&path, BOX, &on).unwrap_err()
            };
            assert_eq!(none("empty.jpg", b""), Miss::None);
            assert_eq!(none("words.png", b"These are words."), Miss::None);
            assert_eq!(
                m.picture(&dir.join("gone.jpg"), BOX, &on).unwrap_err(),
                Miss::None
            );
            assert_eq!(m.picture(&dir, BOX, &on).unwrap_err(), Miss::None);
            assert_eq!(
                m.picture(Path::new(r"D:\a.jpg"), BOX, &on).unwrap_err(),
                Miss::None
            );
            // As one that lies in a cloud is marked. Windows lets a test set
            // no other of these.
            let path = dir.join("away.png");
            std::fs::write(&path, sample::image(Form::Png, (64, 48), 1).unwrap()).unwrap();
            assert!(m.picture(&path, BOX, &on).is_ok());
            let name = verbatim(&path);
            unsafe { SetFileAttributesW(PCWSTR(name.as_ptr()), FILE_ATTRIBUTE_OFFLINE) }.unwrap();
            assert_eq!(m.picture(&path, BOX, &on).unwrap_err(), Miss::Away)
        })
    }
    /// What each way to a picture takes, one after another on one thread.
    #[test]
    #[ignore = "Measures. Run by name, in a release build"]
    fn lab_of_pictures() {
        let dir = Scratch::new("lab");
        let time = |what: &str, n: usize, work: &mut dyn FnMut(usize)| {
            let from = Instant::now();
            (0..n).for_each(work);
            println!(
                "{what}: {:.2} ms",
                from.elapsed().as_secs_f64() * 1000. / n as f64
            )
        };
        made(|m| {
            let store = super::super::Store::new().unwrap();
            for (name, bytes) in [
                (
                    "12 MP photo",
                    sample::photo((4000, 3000), 6, (160, 120), 3).unwrap(),
                ),
                (
                    "12 MP png",
                    sample::image(Form::Png, (4000, 3000), 3).unwrap(),
                ),
                (
                    "1 MP png",
                    sample::image(Form::Png, (1200, 900), 3).unwrap(),
                ),
                (
                    "12 MP bmp",
                    sample::image(Form::Bmp, (4000, 3000), 3).unwrap(),
                ),
                (
                    "4 MP gif",
                    sample::image(Form::Gif, (2000, 2000), 3).unwrap(),
                ),
            ] {
                let path = dir.join(name);
                println!("{name}, {} KB", bytes.len() / 1024);
                std::fs::write(&path, &bytes).unwrap();
                for px in [96, 256, 1600] {
                    time(&format!("  {px} px"), 6, &mut |_| {
                        m.picture(&path, (px, px), &on).unwrap();
                    })
                }
                time("  not in the store", 20, &mut |_| {
                    assert!(store.find(&path, 96).is_none())
                })
            }
        })
    }
}
