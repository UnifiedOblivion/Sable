use super::*;
use platform_win::{Bitmap, MemoryDc};
use windows::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};
pub struct Cache {
    dc: MemoryDc,
    _bitmap: Bitmap,
    size: SIZE,
    target: ID2D1RenderTarget,
    source: IWICBitmap,
    pixels: *mut u8,
    scale: f32,
    resources: std::cell::RefCell<Resources>,
}
impl Renderer {
    pub(crate) fn raster(
        &self,
        w: u32,
        h: u32,
        scale: f32,
        draw: impl FnOnce(&Canvas),
        data: &mut [u8],
    ) -> Result<()> {
        unsafe {
            let bitmap = self.wic.CreateBitmap(
                w,
                h,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnLoad,
            )?;
            let rt = self
                .factory
                .CreateWicBitmapRenderTarget(&bitmap, &props(scale))?;
            self.paint(&rt, scale, &Default::default(), true, draw)?;
            bitmap.CopyPixels(std::ptr::null(), w * 4, data)
        }
    }
    pub fn snapshot(
        &self,
        width: f32,
        height: f32,
        scale: f32,
        draw: impl FnOnce(&Canvas),
    ) -> Result<Image> {
        let width = (width * scale).ceil() as u32;
        let height = (height * scale).ceil() as u32;
        let mut pixels = vec![0; (width * height * 4) as usize];
        self.raster(width, height, scale, draw, &mut pixels)?;
        Ok(Image {
            width,
            height,
            pixels,
        })
    }
    pub fn frame(
        &self,
        cache: &mut Option<Cache>,
        bounds: RECT,
        scale: f32,
        draw: impl FnOnce(&Canvas),
    ) -> Result<()> {
        let w = bounds.right - bounds.left;
        let h = bounds.bottom - bounds.top;
        if cache
            .as_ref()
            .is_none_or(|c| c.size.cx != w || c.size.cy != h || c.scale != scale)
        {
            *cache = Some(self.surface(bounds, scale)?);
        }
        let c = cache.as_mut().unwrap();
        // WIC exposes ID2D1DeviceContext but cubic interpolation there
        // runs in software. Use the linear sampler for the live surfaces.
        self.paint(&c.target, scale, &c.resources, false, draw)?;
        // The selected top-down DIB stays alive for the entire cache lifetime.
        unsafe {
            GdiFlush().ok()?;
            c.source.CopyPixels(
                std::ptr::null(),
                w as u32 * 4,
                std::slice::from_raw_parts_mut(c.pixels, (w * h * 4) as usize),
            )
        }
    }
    fn surface(&self, bounds: RECT, scale: f32) -> Result<Cache> {
        unsafe {
            let size = SIZE {
                cx: bounds.right - bounds.left,
                cy: bounds.bottom - bounds.top,
            };

            let dc = MemoryDc(CreateCompatibleDC(None));
            if dc.0.is_invalid() {
                return Err(windows::core::Error::from_thread());
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size.cx,
                    biHeight: -size.cy,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut raw = std::ptr::null_mut();
            let bitmap = Bitmap(CreateDIBSection(
                Some(dc.0),
                &info,
                DIB_RGB_COLORS,
                &mut raw,
                None,
                0,
            )?);
            let source = self.wic.CreateBitmap(
                size.cx as u32,
                size.cy as u32,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnLoad,
            )?;
            let target = self
                .factory
                .CreateWicBitmapRenderTarget(&source, &props(scale))?;
            if SelectObject(dc.0, bitmap.0.into()).is_invalid() {
                return Err(windows::core::Error::from_thread());
            }
            Ok(Cache {
                dc,
                _bitmap: bitmap,
                source,
                target,
                scale,
                pixels: raw.cast(),
                size,
                resources: Default::default(),
            })
        }
    }
    pub fn png(
        &self,
        path: &std::path::Path,
        w: u32,
        h: u32,
        draw: impl FnOnce(&Canvas),
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut data = vec![0; (w * h * 16) as usize];
        self.raster(w * 2, h * 2, 2., draw, &mut data)?;
        straight(&mut data);
        let mut png = png::Encoder::new(
            std::io::BufWriter::new(std::fs::File::create(path)?),
            w * 2,
            h * 2,
        );
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        png.set_compression(png::Compression::Fast);
        let mut writer = png.write_header()?;
        writer.write_image_data(&data)?;
        writer.finish()?;
        Ok(())
    }
}
impl Renderer {
    /// Read a picture file, scaled to fit `edge` on its longer side. Used
    /// for the desktop wallpaper behind the Settings stage.
    pub fn picture(&self, path: &std::path::Path, edge: u32) -> Option<Image> {
        scaled_picture(&self.wic, path, edge).map(|p| p.image)
    }
}
pub struct Thumbnail {
    pub image: Image,
    pub original: (u32, u32),
}
/// A worker owns a short-lived decoder. Never share a renderer or
/// its Direct2D resources between the UI and thumbnail threads.
pub fn file_thumbnail(path: &std::path::Path) -> Option<Thumbnail> {
    use windows::Win32::System::Com::*;
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().ok()?;
        let _apt = Apartment;
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        scaled_picture(&wic, path, 768)
    }
}
fn scaled_picture(
    wic: &IWICImagingFactory,
    path: &std::path::Path,
    edge: u32,
) -> Option<Thumbnail> {
    unsafe {
        let decoder = wic
            .CreateDecoderFromFilename(
                &windows::core::HSTRING::from(path.as_os_str()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 || w > 32768 || h > 32768 || u64::from(w) * u64::from(h) > 100_000_000 {
            return None;
        }
        let k = (edge as f32 / w.max(h) as f32).min(1.);
        let (width, height) = (
            ((w as f32 * k).round() as u32).max(1),
            ((h as f32 * k).round() as u32).max(1),
        );
        let scaler = wic.CreateBitmapScaler().ok()?;
        scaler
            .Initialize(&frame, width, height, WICBitmapInterpolationModeFant)
            .ok()?;
        let converter = wic.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                &scaler,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
        let mut pixels = vec![0; (width * height * 4) as usize];
        converter
            .CopyPixels(std::ptr::null(), width * 4, &mut pixels)
            .ok()?;
        Some(Thumbnail {
            original: (w, h),
            image: Image {
                width,
                height,
                pixels,
            },
        })
    }
}
/// Premultiplied BGRA to the straight RGBA a PNG holds.
fn straight(data: &mut [u8]) {
    for p in data.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        let a = p[3] as u32;
        if a != 0 && a != 255 {
            for v in &mut p[..3] {
                *v = ((*v as u32 * 255 + a / 2) / a).min(255) as u8
            }
        }
    }
}
/// A picture as PNG bytes.
pub fn encode_png(img: &Image) -> Option<Vec<u8>> {
    if img.pixels.len() as u64 != u64::from(img.width) * u64::from(img.height) * 4 {
        return None;
    }
    let mut data = img.pixels.clone();
    straight(&mut data);
    let mut out = vec![];
    let mut png = png::Encoder::new(&mut out, img.width, img.height);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.set_compression(png::Compression::Fast);
    let mut writer = png.write_header().ok()?;
    writer.write_image_data(&data).ok()?;
    writer.finish().ok()?;
    Some(out)
}
/// PNG bytes as a picture, premultiplied BGRA. It touches no window and no
/// COM object, so a worker thread can call it.
pub fn decode_png(bytes: &[u8]) -> Option<Image> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let (width, height) = reader.info().size();
    if !(1..=16384).contains(&width) || !(1..=16384).contains(&height) {
        return None;
    }
    let mut data = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut data).ok()?;
    let data = &data[..frame.buffer_size()];
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    let mut push = |r: u8, g: u8, b: u8, a: u8| {
        let k = |v: u8| ((v as u32 * a as u32 + 127) / 255) as u8;
        pixels.extend([k(b), k(g), k(r), a])
    };
    match frame.color_type {
        png::ColorType::Rgba => data
            .as_chunks::<4>()
            .0
            .iter()
            .for_each(|p| push(p[0], p[1], p[2], p[3])),
        png::ColorType::Rgb => data
            .as_chunks::<3>()
            .0
            .iter()
            .for_each(|p| push(p[0], p[1], p[2], 255)),
        png::ColorType::GrayscaleAlpha => data
            .as_chunks::<2>()
            .0
            .iter()
            .for_each(|p| push(p[0], p[0], p[0], p[1])),
        png::ColorType::Grayscale => data.iter().for_each(|g| push(*g, *g, *g, 255)),
        png::ColorType::Indexed => return None,
    }
    (pixels.len() == width as usize * height as usize * 4).then_some(Image {
        width,
        height,
        pixels,
    })
}
/// A picture survives its PNG: opaque pixels exactly, and what is not a
/// PNG at all is refused.
#[test]
fn png_round_trip() {
    let img = Image {
        width: 3,
        height: 2,
        pixels: vec![
            10, 20, 30, 255, 64, 32, 16, 128, 0, 0, 0, 0, 255, 255, 255, 255, 1, 2, 3, 255, 9, 8,
            7, 255,
        ],
    };
    let back = decode_png(&encode_png(&img).unwrap()).unwrap();
    assert_eq!((back.width, back.height), (3, 2));
    assert_eq!(back.pixels[..4], [10, 20, 30, 255]);
    assert_eq!(back.pixels[12..], img.pixels[12..]);
    // Half-transparent pixels come back within a step of what went in.
    assert_eq!(back.pixels[7], 128);
    for c in 4..7 {
        assert!((back.pixels[c] as i32 - img.pixels[c] as i32).abs() <= 1)
    }
    assert_eq!(back.pixels[8..12], [0, 0, 0, 0]);
    assert!(decode_png(b"not a picture").is_none());
    assert!(decode_png(&[]).is_none());
}
pub fn base64(bytes: &[u8]) -> String {
    const SET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            out.push(if i <= c.len() {
                SET[(n >> shift & 63) as usize] as char
            } else {
                '='
            })
        }
    }
    out
}
/// A picture as a `data:` address a web page can show without a request.
pub fn data_url(img: &Image) -> Option<String> {
    Some(format!(
        "data:image/png;base64,{}",
        base64(&encode_png(img)?)
    ))
}
/// The same picture in greys, a little brighter, for the monochrome dock.
pub fn monochrome(img: &Image) -> Image {
    let mut pixels = img.pixels.clone();
    for p in pixels.as_chunks_mut::<4>().0 {
        // Premultiplied, so the grey can never pass the alpha.
        let grey = (p[2] as u32 * 54 + p[1] as u32 * 183 + p[0] as u32 * 19) >> 8;
        let v = (grey * 5 / 4).min(p[3] as u32) as u8;
        (p[0], p[1], p[2]) = (v, v, v)
    }
    Image {
        width: img.width,
        height: img.height,
        pixels,
    }
}
/// A soft blur: three box passes each way. Used to stand in for the
/// compositor's blur where there is no desktop to blur, as in a still.
pub fn blurred(img: &Image, radius: usize) -> Image {
    let (w, h) = (img.width as usize, img.height as usize);
    let mut a = img.pixels.clone();
    if radius == 0 || w == 0 || h == 0 || a.len() != w * h * 4 {
        return Image {
            width: img.width,
            height: img.height,
            pixels: a,
        };
    }
    let mut b = vec![0u8; a.len()];
    let pass = |src: &[u8], dst: &mut [u8], len: usize, lines: usize, step: usize, line: usize| {
        let span = (2 * radius + 1) as u32;
        for l in 0..lines {
            for ch in 0..4 {
                let at =
                    |i: isize| src[l * line + i.clamp(0, len as isize - 1) as usize * step + ch];
                let mut sum: u32 = (-(radius as isize)..=radius as isize)
                    .map(|i| at(i) as u32)
                    .sum();
                for i in 0..len {
                    dst[l * line + i * step + ch] = (sum / span) as u8;
                    sum += at(i as isize + radius as isize + 1) as u32;
                    sum -= at(i as isize - radius as isize) as u32
                }
            }
        }
    };
    for _ in 0..3 {
        pass(&a, &mut b, w, h, 4, w * 4);
        pass(&b, &mut a, h, w, w * 4, 4)
    }
    Image {
        width: img.width,
        height: img.height,
        pixels: a,
    }
}
#[test]
fn pictures_for_the_page() {
    assert_eq!(base64(b""), "");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"fo"), "Zm8=");
    assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    let img = Image {
        width: 2,
        height: 1,
        // Half-clear red and solid blue, premultiplied BGRA.
        pixels: vec![0, 0, 128, 128, 255, 0, 0, 255],
    };
    let png = encode_png(&img).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let mut reader = png::Decoder::new(std::io::Cursor::new(&png))
        .read_info()
        .unwrap();
    let mut back = vec![0; 8];
    reader.next_frame(&mut back).unwrap();
    assert_eq!(back, [255, 0, 0, 128, 0, 0, 255, 255]);
    assert!(data_url(&img)
        .unwrap()
        .starts_with("data:image/png;base64,iVBOR"));
    assert!(encode_png(&Image {
        width: 2,
        height: 2,
        pixels: vec![0; 4]
    })
    .is_none());
    let grey = monochrome(&img);
    assert!(grey.pixels[..3].iter().all(|v| *v == grey.pixels[0]) && grey.pixels[3] == 128);
    assert!(grey.pixels[0] <= 128);
    // A blur keeps the total light and spreads a point.
    let mut dot = Image {
        width: 9,
        height: 9,
        pixels: vec![0; 9 * 9 * 4],
    };
    dot.pixels[(4 * 9 + 4) * 4 + 3] = 255;
    let soft = blurred(&dot, 1);
    assert!(soft.pixels[(4 * 9 + 4) * 4 + 3] < 255 && soft.pixels[(4 * 9 + 3) * 4 + 3] > 0);
    assert_eq!(blurred(&dot, 0).pixels, dot.pixels);
}
/// Window-free drawing for tests and frame benches in the surface crates.
pub fn headless(width: i32, height: i32) -> Result<(Renderer, RECT)> {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
    }
    Ok((
        Renderer::new()?,
        RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        },
    ))
}
impl Cache {
    /// Release cached D2D bitmaps whose source images have been dropped,
    /// and drop transient highlighted-label layouts on an idle surface.
    pub fn trim_resources(&self) {
        self.resources.borrow_mut().trim();
    }
    /// Sample only the interior, excluding the rim and shadow. A blank
    /// obsidian surface has no bright content in this region.
    pub fn has_ink(&self, width: f32, height: f32) -> bool {
        let stride = self.size.cx as usize;
        let pixels = unsafe {
            std::slice::from_raw_parts(self.pixels, (self.size.cy * self.size.cx * 4) as usize)
        };
        let dx = ((width * 0.5 - 16.) * self.scale) as usize;
        let y0 = (4. * self.scale).ceil() as usize;
        let y1 = ((height - 4.) * self.scale) as usize;
        pixels
            .chunks_exact(stride * 4)
            .take(y1)
            .skip(y0)
            .any(|row| {
                row[(stride / 2).saturating_sub(dx) * 4..(stride / 2 + dx).min(stride) * 4]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[0].max(p[1]).max(p[2]) > 80)
            })
    }
    pub fn submit(&self, hwnd: HWND, r: RECT, alpha: u8) -> Result<()> {
        unsafe {
            UpdateLayeredWindow(
                hwnd,
                None,
                Some(&POINT {
                    x: r.left,
                    y: r.top,
                }),
                Some(&self.size),
                Some(self.dc.0),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&BLENDFUNCTION {
                    SourceConstantAlpha: alpha,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                    ..Default::default()
                }),
                ULW_ALPHA,
            )
        }
    }
}

#[test]
fn cached_render_resources_are_pixel_identical() {
    use std::sync::Arc;
    let (r, bounds) = headless(320, 200).unwrap();
    let sample = |seed: u8| {
        let mut pixels = Vec::with_capacity(48 * 48 * 4);
        for y in 0..48u32 {
            for x in 0..48u32 {
                pixels.push(((x * 9 + seed as u32) & 255) as u8);
                pixels.push(((y * 7 + seed as u32 * 5) & 255) as u8);
                pixels.push((((x ^ y) * 11 + seed as u32 * 3) & 255) as u8);
                pixels.push(255);
            }
        }
        Arc::new(Image {
            width: 48,
            height: 48,
            pixels,
        })
    };
    let img = sample(11);
    let img2 = sample(29);
    assert_eq!(r.image_accent(&img), img.accent());
    assert_eq!(r.image_accent(&img), img.accent());
    assert_eq!(r.image_accent(&img2), img2.accent());

    let frame_pixels = |cache: &mut Option<Cache>, draw: &dyn Fn(&Canvas)| -> Vec<u8> {
        r.frame(cache, bounds, 1., draw).unwrap();
        let c = cache.as_ref().unwrap();
        unsafe {
            std::slice::from_raw_parts(c.pixels, (c.size.cx * c.size.cy * 4) as usize).to_vec()
        }
    };

    // Uncached image/rounded_image vs cached image_arc/rounded_image_arc across multiple frames.
    let mut uncached = None;
    let mut cached = None;
    let expected = frame_pixels(&mut uncached, &|c| {
        c.image(&img, 10., 10., 40., 40.);
        c.fade(0.6, || c.image(&img, 60., 10., 32., 32.));
        c.rounded_image(&img, 100., 10., 48., 48., 10., true);
        c.fade(0.75, || {
            c.rounded_image(&img2, 160., 10., 40., 40., 8., false)
        });
    });
    for _ in 0..3 {
        let got = frame_pixels(&mut cached, &|c| {
            c.image_arc(&img, 10., 10., 40., 40.);
            c.fade(0.6, || c.image_arc(&img, 60., 10., 32., 32.));
            c.rounded_image_arc(&img, 100., 10., 48., 48., 10., true);
            c.fade(0.75, || {
                c.rounded_image_arc(&img2, 160., 10., 40., 40., 8., false)
            });
        });
        assert_eq!(got, expected);
    }

    // Highlighted labels, glyphs, dashed strokes, and globe stay identical across cache hits.
    let draw_scene = |c: &Canvas| {
        c.label(
            "Visual Studio Code",
            10.,
            24.,
            260.,
            14.5,
            1,
            WHITE,
            "studio",
            0x997bff,
        );
        c.inked(true, || {
            c.fade(0.7, || {
                c.label(
                    "Visual Studio Code",
                    10.,
                    52.,
                    260.,
                    14.5,
                    1,
                    WHITE,
                    "studio",
                    0x997bff,
                )
            })
        });
        for (i, g) in [
            Glyph::Wifi,
            Glyph::Moon,
            Glyph::Night,
            Glyph::BellOff,
            Glyph::Volume,
            Glyph::VolumeLow,
            Glyph::Mic,
            Glyph::Power,
            Glyph::Lock,
            Glyph::Restart,
            Glyph::Shield,
            Glyph::Lasso,
            Glyph::Play,
            Glyph::Next,
            Glyph::Prev,
        ]
        .into_iter()
        .enumerate()
        {
            let x = 10. + (i % 8) as f32 * 28.;
            let y = 76. + (i / 8) as f32 * 28.;
            c.fade(0.65, || c.glyph(g, x, y, 20., WHITE));
        }
        c.dashed(10., 140., 220., 28., 8., WHITE, 0.4, 0.);
        c.meridian_globe(250., 130., 36., 0.6, 0x997bff);
    };
    let mut fresh_a = None;
    let first = frame_pixels(&mut fresh_a, &draw_scene);
    let second = frame_pixels(&mut fresh_a, &draw_scene);
    assert_eq!(first, second);
    fresh_a.as_ref().unwrap().trim_resources();
    let after_trim = frame_pixels(&mut fresh_a, &draw_scene);
    assert_eq!(first, after_trim);

    // Cached input_layout keeps caret_x identical across repeated and changed queries.
    let x1 = r.caret_x("visual studio code", 7);
    let x2 = r.caret_x("visual studio code", 7);
    let x3 = r.caret_x("terminal", 4);
    let x4 = r.caret_x("visual studio code", 7);
    assert_eq!(x1, x2);
    assert_eq!(x1, x4);
    assert!(x1 > 0. && x3 > 0.);
}
