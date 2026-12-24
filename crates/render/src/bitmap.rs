use super::*;
use platform_win::{Bitmap, MemoryDc};
use windows::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};
struct Overlay {
    /// Device-pixel dirty rectangle in `[0..size.cx, 0..size.cy]`.
    rect: RECT,
    /// Exact logical DIP rectangle matching `rect` (`rect / scale`).
    logical: D2D_RECT_F,
    /// Snapshot of the base render pass inside `rect`, taken before the overlay pass.
    bitmap: ID2D1Bitmap,
    /// Completed frames belong to this exact base. Repainting, resizing,
    /// hiding or trimming the surface drops the entire history.
    frames: Vec<OverlayFrame>,
}
struct OverlayFrame {
    key: Box<dyn std::any::Any>,
    pixels: Box<[u8]>,
}
pub struct Cache {
    // It goes first: Windows keeps a bitmap that a context still holds.
    dc: MemoryDc,
    size: SIZE,
    target: ID2D1RenderTarget,
    /// The picture itself, which the target draws into and `pixels` reads.
    _page: IWICBitmap,
    pixels: *mut u8,
    scale: f32,
    resources: std::cell::RefCell<Resources>,
    overlay: std::cell::RefCell<Option<Overlay>>,
    submitted: std::cell::Cell<Option<(POINT, u8)>>,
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
    fn ensure_surface<'a>(
        &self,
        cache: &'a mut Option<Cache>,
        bounds: RECT,
        scale: f32,
    ) -> Result<&'a mut Cache> {
        let w = bounds.right - bounds.left;
        let h = bounds.bottom - bounds.top;
        if cache
            .as_ref()
            .is_none_or(|c| c.size.cx != w || c.size.cy != h || c.scale != scale)
        {
            *cache = Some(self.surface(bounds, scale)?);
        }
        Ok(cache.as_mut().unwrap())
    }
    pub fn frame(
        &self,
        cache: &mut Option<Cache>,
        bounds: RECT,
        scale: f32,
        draw: impl FnOnce(&Canvas),
    ) -> Result<()> {
        let c = self.ensure_surface(cache, bounds, scale)?;
        *c.overlay.borrow_mut() = None;
        unsafe { GdiFlush().ok()? };
        // WIC exposes ID2D1DeviceContext but cubic interpolation there
        // runs in software. Use the linear sampler for the live surfaces.
        self.paint(&c.target, scale, &c.resources, false, draw)
    }
    /// Render a full frame in two ordered passes (`base` then `overlay`) and
    /// cache the rendered base pixels inside `patch` (logical DIPs `(x, y, w, h)`)
    /// so subsequent ambient frames can call [`Self::patch_overlay`] without
    /// re-rasterizing the stationary base surface.
    pub fn frame_with_overlay(
        &self,
        cache: &mut Option<Cache>,
        bounds: RECT,
        scale: f32,
        patch: (f32, f32, f32, f32),
        base: impl FnOnce(&Canvas),
        overlay: impl FnOnce(&Canvas),
    ) -> Result<()> {
        let w = bounds.right - bounds.left;
        let h = bounds.bottom - bounds.top;
        let left = (patch.0 * scale).floor().clamp(0., w as f32) as i32;
        let top = (patch.1 * scale).floor().clamp(0., h as f32) as i32;
        let right = ((patch.0 + patch.2) * scale).ceil().clamp(0., w as f32) as i32;
        let bottom = ((patch.1 + patch.3) * scale).ceil().clamp(0., h as f32) as i32;
        if right <= left || bottom <= top {
            return self.frame(cache, bounds, scale, |canvas| {
                base(canvas);
                overlay(canvas);
            });
        }
        let c = self.ensure_surface(cache, bounds, scale)?;
        let canvas = self.prepare_canvas(&c.target, scale, &c.resources, false)?;
        unsafe {
            GdiFlush().ok()?;
            c.target.BeginDraw();
            c.target
                .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            c.target.Clear(Some(&color(0, 0.)));
            canvas.transform(0., 0., 1.);
            canvas.begin();
            base(&canvas);
            let snap = (|| -> Result<Overlay> {
                c.target.Flush(None, None)?;
                let rw = (right - left) as u32;
                let rh = (bottom - top) as u32;
                let reuse = c
                    .overlay
                    .borrow()
                    .as_ref()
                    .filter(|o| {
                        o.rect.right - o.rect.left == right - left
                            && o.rect.bottom - o.rect.top == bottom - top
                    })
                    .map(|o| o.bitmap.clone());
                let bitmap = match reuse {
                    Some(b) => b,
                    None => c.target.CreateBitmap(
                        D2D_SIZE_U {
                            width: rw,
                            height: rh,
                        },
                        None,
                        0,
                        &D2D1_BITMAP_PROPERTIES {
                            pixelFormat: D2D1_PIXEL_FORMAT {
                                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                            },
                            dpiX: 96. * scale,
                            dpiY: 96. * scale,
                        },
                    )?,
                };
                let src = D2D_RECT_U {
                    left: left as u32,
                    top: top as u32,
                    right: right as u32,
                    bottom: bottom as u32,
                };
                bitmap.CopyFromRenderTarget(
                    Some(&D2D_POINT_2U { x: 0, y: 0 }),
                    &c.target,
                    Some(&src),
                )?;
                Ok(Overlay {
                    frames: Vec::new(),
                    rect: RECT {
                        left,
                        top,
                        right,
                        bottom,
                    },
                    logical: D2D_RECT_F {
                        left: left as f32 / scale,
                        top: top as f32 / scale,
                        right: right as f32 / scale,
                        bottom: bottom as f32 / scale,
                    },
                    bitmap,
                })
            })()
            .ok();
            canvas.brush.SetColor(&color(0, 1.));
            canvas.brush.SetOpacity(1.);
            canvas.pale.set(false);
            canvas.transform(0., 0., 1.);
            canvas.bare.set(false);
            overlay(&canvas);
            c.target.EndDraw(None, None)?;
            *c.overlay.borrow_mut() = snap
        }
        canvas.outcome()
    }
    /// Repaint only the cached overlay region previously captured by
    /// [`Self::frame_with_overlay`]. Restores the base snapshot inside the
    /// dirty rectangle with `D2D1_PRIMITIVE_BLEND_COPY`, draws `overlay` over
    /// it, and touches nothing outside that rectangle.
    /// Returns `Ok(None)` if no compatible overlay snapshot is cached.
    pub fn patch_overlay(
        &self,
        cache: &mut Option<Cache>,
        bounds: RECT,
        scale: f32,
        overlay: impl FnOnce(&Canvas),
    ) -> Result<Option<RECT>> {
        let w = bounds.right - bounds.left;
        let h = bounds.bottom - bounds.top;
        let Some(c) = cache.as_mut() else {
            return Ok(None);
        };
        if c.size.cx != w || c.size.cy != h || c.scale != scale {
            return Ok(None);
        }
        let (rect, logical, bitmap) = {
            let guard = c.overlay.borrow();
            let Some(o) = guard.as_ref() else {
                return Ok(None);
            };
            (o.rect, o.logical, o.bitmap.clone())
        };
        let Ok(dc) = c.target.cast::<ID2D1DeviceContext>() else {
            return Ok(None);
        };
        let canvas = self.prepare_canvas(&c.target, scale, &c.resources, false)?;
        unsafe {
            GdiFlush().ok()?;
            c.target.BeginDraw();
            c.target
                .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            canvas.transform(0., 0., 1.);
            c.target
                .PushAxisAlignedClip(&logical, D2D1_ANTIALIAS_MODE_ALIASED);
            dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY);
            c.target.DrawBitmap(
                &bitmap,
                Some(&logical),
                1.,
                D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                None,
            );
            dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
            overlay(&canvas);
            c.target.PopAxisAlignedClip();
            c.target.EndDraw(None, None)?
        }
        Ok(Some(rect))
    }
    /// For a repeating animation, the key describes every pixel that changes
    /// over this particular base. Continuous effects pass None.
    pub fn patch_cycle<K: Copy + PartialEq + 'static>(
        &self,
        cache: &mut Option<Cache>,
        bounds: RECT,
        scale: f32,
        key: Option<K>,
        overlay: impl FnOnce(&Canvas),
    ) -> Result<Option<RECT>> {
        let Some(key) = key else {
            return self.patch_overlay(cache, bounds, scale, overlay);
        };
        let Some(c) = cache.as_mut() else {
            return Ok(None);
        };
        if c.size.cx != bounds.right - bounds.left
            || c.size.cy != bounds.bottom - bounds.top
            || c.scale != scale
        {
            return Ok(None);
        }
        let Some(base) = c.overlay.get_mut() else {
            return Ok(None);
        };
        let rect = base.rect;
        let stride = c.size.cx as usize * 4;
        let width = (rect.right - rect.left) as usize * 4;
        let height = (rect.bottom - rect.top) as usize;
        let offset = rect.top as usize * stride + rect.left as usize * 4;
        // Compare the exact signal grids, never just a hash or a time bucket.
        if let Some(frame) = base
            .frames
            .iter()
            .find(|f| f.key.downcast_ref::<K>() == Some(&key))
        {
            // The next draw restores the entire patch from the stationary
            // base before drawing into it.
            unsafe {
                GdiFlush().ok()?;
                // frame_with_overlay clipped rect to this DIB, whose size
                // was checked above. The source is separate, packed storage.
                for (i, row) in frame.pixels.chunks_exact(width).enumerate() {
                    c.pixels
                        .add(offset + i * stride)
                        .copy_from_nonoverlapping(row.as_ptr(), width);
                }
            }
            return Ok(Some(rect));
        }
        // Only small patches benefit. Once full, keep the existing entries
        // and draw misses normally, without allocating on each cycle.
        let bytes = width * height;
        let limit = (256 * 1024 / (bytes + size_of::<K>())).min(32);
        let save = limit >= 4 && base.frames.len() < limit;
        let dirty = self.patch_overlay(cache, bounds, scale, overlay)?;
        if save && dirty.is_some() {
            let c = cache.as_mut().unwrap();
            let mut pixels = Vec::with_capacity(bytes);
            for row in c.pixels()[offset..].chunks(stride).take(height) {
                pixels.extend_from_slice(&row[..width]);
            }
            c.overlay
                .get_mut()
                .as_mut()
                .unwrap()
                .frames
                .push(OverlayFrame {
                    key: Box::new(key),
                    pixels: pixels.into_boxed_slice(),
                });
        }
        Ok(dirty)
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
            let (handle, extent) = (bitmap.0, (size.cx as u32, size.cy as u32));
            let page = page::page(bitmap, raw.cast(), extent);
            let target = self
                .factory
                .CreateWicBitmapRenderTarget(&page, &props(scale))?;
            if SelectObject(dc.0, handle.into()).is_invalid() {
                return Err(windows::core::Error::from_thread());
            }
            Ok(Cache {
                dc,
                target,
                _page: page,
                scale,
                pixels: raw.cast(),
                size,
                resources: std::cell::RefCell::new(Resources {
                    ground: ground::Ground::under(raw.cast(), (size.cx * size.cy * 4) as usize),
                    ..Default::default()
                }),
                overlay: Default::default(),
                submitted: Default::default(),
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
    assert_eq!(base64(b""), "");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"fo"), "Zm8=");
    assert_eq!(base64(b"foo"), "Zm9v");
    assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    let url = data_url(&img).unwrap();
    assert_eq!(
        url,
        format!(
            "data:image/png;base64,{}",
            base64(&encode_png(&img).unwrap())
        )
    );
}
fn push_base64(bytes: &[u8], out: &mut Vec<u8>) {
    const SET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (chunks, rem) = bytes.as_chunks::<3>();
    for &[a, b, c] in chunks {
        let n = ((a as u32) << 16) | ((b as u32) << 8) | (c as u32);
        out.extend_from_slice(&[
            SET[(n >> 18) as usize],
            SET[((n >> 12) & 63) as usize],
            SET[((n >> 6) & 63) as usize],
            SET[(n & 63) as usize],
        ]);
    }
    match *rem {
        [a] => {
            let n = (a as u32) << 16;
            out.extend_from_slice(&[
                SET[(n >> 18) as usize],
                SET[((n >> 12) & 63) as usize],
                b'=',
                b'=',
            ]);
        }
        [a, b] => {
            let n = ((a as u32) << 16) | ((b as u32) << 8);
            out.extend_from_slice(&[
                SET[(n >> 18) as usize],
                SET[((n >> 12) & 63) as usize],
                SET[((n >> 6) & 63) as usize],
                b'=',
            ]);
        }
        _ => {}
    }
}
pub fn base64(bytes: &[u8]) -> String {
    let mut out = Vec::with_capacity(bytes.len().div_ceil(3) * 4);
    push_base64(bytes, &mut out);
    String::from_utf8(out).expect("base64 is ASCII")
}
/// A picture as a `data:` address a web page can show without a request.
pub fn data_url(img: &Image) -> Option<String> {
    const PREFIX: &[u8] = b"data:image/png;base64,";
    let png = encode_png(img)?;
    let mut out = Vec::with_capacity(PREFIX.len() + png.len().div_ceil(3) * 4);
    out.extend_from_slice(PREFIX);
    push_base64(&png, &mut out);
    String::from_utf8(out).ok()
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
    /// transient highlighted-label layouts, and any cached overlay snapshot.
    pub fn trim_resources(&self) {
        self.resources.borrow_mut().trim();
        *self.overlay.borrow_mut() = None;
    }
    /// Whether this surface keeps its sheet. See `ground`.
    #[cfg(test)]
    pub(crate) fn has_ground(&self) -> bool {
        self.resources.borrow().ground.kept()
    }
    /// Whether this surface currently holds a cached overlay base snapshot.
    pub fn has_overlay(&self) -> bool {
        self.overlay.borrow().is_some()
    }
    /// Drop any cached overlay snapshot and the kept sheet, and force the
    /// next submit to update the full layered window.
    pub fn clear_overlay(&self) {
        *self.overlay.borrow_mut() = None;
        self.resources.borrow_mut().ground.drop_picture();
        self.submitted.set(None);
    }
    /// The most recently rendered premultiplied BGRA pixels, row-major top-down.
    pub fn pixels(&self) -> &[u8] {
        unsafe {
            std::slice::from_raw_parts(self.pixels, (self.size.cx * self.size.cy * 4) as usize)
        }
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
        let pos = POINT {
            x: r.left,
            y: r.top,
        };
        unsafe {
            UpdateLayeredWindow(
                hwnd,
                None,
                Some(&pos),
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
            )?;
        }
        self.submitted.set(Some((pos, alpha)));
        Ok(())
    }
    /// Submit only `dirty` when the layered window was already submitted at
    /// the same position and alpha, falling back to a full [`Self::submit`].
    pub fn submit_dirty(&self, hwnd: HWND, r: RECT, alpha: u8, dirty: Option<RECT>) -> Result<()> {
        let pos = POINT {
            x: r.left,
            y: r.top,
        };
        if let Some(rc) = dirty.filter(|_| self.submitted.get() == Some((pos, alpha))) {
            let src = POINT::default();
            let blend = BLENDFUNCTION {
                SourceConstantAlpha: alpha,
                AlphaFormat: AC_SRC_ALPHA as u8,
                ..Default::default()
            };
            let info = UPDATELAYEREDWINDOWINFO {
                cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                hdcDst: HDC::default(),
                pptDst: &pos,
                psize: &self.size,
                hdcSrc: self.dc.0,
                pptSrc: &src,
                crKey: COLORREF(0),
                pblend: &blend,
                dwFlags: ULW_ALPHA,
                prcDirty: &rc,
            };
            if unsafe { UpdateLayeredWindowIndirect(hwnd, &info) }.as_bool() {
                return Ok(());
            }
        }
        self.submit(hwnd, r, alpha)
    }
}

/// Direct2D draws into the very memory Windows takes: what is drawn is there
/// when the frame ends, what the shell writes there is drawn over, and all of
/// it goes with the surface.
#[test]
fn a_surface_keeps_one_picture() {
    let (r, bounds) = headless(203, 61).unwrap();
    let mut cache = None;
    r.frame(&mut cache, bounds, 1., |c| {
        c.fill(0., 0., 203., 61., 0., 0xffffff, 1.)
    })
    .unwrap();
    let c = cache.as_ref().unwrap();
    let handle = unsafe { GetCurrentObject(c.dc.0, OBJ_BITMAP) };
    let mut dib = DIBSECTION::default();
    let size = size_of::<DIBSECTION>() as i32;
    unsafe { GetObjectW(handle, size, Some((&raw mut dib).cast())) };
    assert_eq!(dib.dsBm.bmBits.cast(), c.pixels);
    assert!(c.pixels().iter().all(|v| *v == 255));

    // A row of the shell's own stays where the next patch does not reach.
    let patch = (20., 20., 40., 20.);
    r.frame_with_overlay(&mut cache, bounds, 1., patch, |_| {}, |_| {})
        .unwrap();
    let c = cache.as_ref().unwrap();
    unsafe { c.pixels.write_bytes(7, 203 * 4) };
    r.patch_overlay(&mut cache, bounds, 1., |c| {
        c.fill(0., 0., 203., 61., 0., 0xffffff, 1.)
    })
    .unwrap();
    let pixels = cache.as_ref().unwrap().pixels();
    for (i, p) in pixels.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (i % 203, i / 203);
        let inside = (20..60).contains(&x) && (20..40).contains(&y);
        let want = if inside { 255 } else { u8::from(y == 0) * 7 };
        assert_eq!(*p, [want; 4], "{x} {y}")
    }

    drop(cache);
    let gone = unsafe { GetObjectW(handle, size, Some((&raw mut dib).cast())) } == 0;
    assert!(gone, "the picture goes with its surface")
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

#[test]
fn overlay_patch_is_pixel_identical_across_palettes_scales_and_edges() {
    let style = SignalStyle::from_prefs(&Preferences::default(), VIOLET);
    for scale in [1.0_f32, 1.25, 1.3333, 1.5, 2.0] {
        let w = (240. * scale).round() as i32;
        let h = (140. * scale).round() as i32;
        let (r, bounds) = headless(w, h).unwrap();
        for material in [
            Material::PitchObsidian,
            Material::DarkLiquidGlass,
            Material::LightLiquidGlass,
        ] {
            let p = Palette::of(
                Look {
                    material,
                    ..Default::default()
                },
                true,
            );
            // Exercise both an interior patch and one touching the bottom-right corner.
            for &(ox, oy, patch) in &[
                (120., 46., (102., 28., 56., 56.)),
                (212., 112., (196., 96., 44., 44.)),
            ] {
                let draw_base = |c: &Canvas| {
                    c.panel(12., 12., 216., 116., 16., p);
                    c.inked(p.light, || {
                        c.text("Overlay base", 24., 32., 120., 13., 1, WHITE);
                    });
                };
                let draw_overlay = |c: &Canvas, t: f32| {
                    c.signal(ox, oy, 20., Signal::Coding, Some(t), 0., style);
                };
                let mut full_cache = None;
                let mut patch_cache = None;

                // Initial frame via frame_with_overlay matches single-pass frame bit-for-bit.
                r.frame(&mut full_cache, bounds, scale, |c| {
                    draw_base(c);
                    draw_overlay(c, 0.15);
                })
                .unwrap();
                r.frame_with_overlay(&mut patch_cache, bounds, scale, patch, draw_base, |c| {
                    draw_overlay(c, 0.15)
                })
                .unwrap();
                assert!(patch_cache.as_ref().unwrap().has_overlay());
                assert_eq!(
                    patch_cache.as_ref().unwrap().pixels(),
                    full_cache.as_ref().unwrap().pixels(),
                    "initial frame mismatch scale={scale} material={material:?} patch={patch:?}"
                );

                // Subsequent overlay updates match single-pass frame bit-for-bit.
                let mut draws = 0;
                for t in [0.42_f32, 0.87, 1.31, 0.15, 0.42, 0.87] {
                    r.frame(&mut full_cache, bounds, scale, |c| {
                        draw_base(c);
                        draw_overlay(c, t);
                    })
                    .unwrap();
                    let dirty = r
                        .patch_cycle(&mut patch_cache, bounds, scale, Some(t.to_bits()), |c| {
                            draws += 1;
                            draw_overlay(c, t)
                        })
                        .unwrap();
                    assert!(dirty.is_some());
                    assert_eq!(
                        patch_cache.as_ref().unwrap().pixels(),
                        full_cache.as_ref().unwrap().pixels(),
                        "patch mismatch t={t} scale={scale} material={material:?} patch={patch:?}"
                    );
                }

                assert_eq!(draws, 4, "repeated frames must not rasterize again");
                // A different base, even at the very same bounds, invalidates the cycle.
                r.frame_with_overlay(&mut patch_cache, bounds, scale, patch, |_| {}, |_| {})
                    .unwrap();
                r.patch_cycle(
                    &mut patch_cache,
                    bounds,
                    scale,
                    Some(0.42_f32.to_bits()),
                    |_| {
                        draws += 1;
                    },
                )
                .unwrap();
                assert_eq!(draws, 5);
                assert!(patch_cache
                    .as_ref()
                    .unwrap()
                    .pixels()
                    .iter()
                    .all(|&p| p == 0));

                // trim_resources drops the overlay and patch_overlay cleanly returns None.
                patch_cache.as_ref().unwrap().trim_resources();
                assert!(!patch_cache.as_ref().unwrap().has_overlay());
                assert!(r
                    .patch_overlay(&mut patch_cache, bounds, scale, |c| draw_overlay(c, 0.2))
                    .unwrap()
                    .is_none());
            }
        }
    }
}
