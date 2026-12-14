//! Text recognition with Windows' own engine (Windows.Media.Ocr): on the PC,
//! in the languages the user has installed, with nothing downloaded and
//! nothing resident. The engine is made for one request on a thread of its
//! own, and both are gone when the request is answered.

use super::frame::{downscale, upscale2};
use super::Image;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::JoinHandle;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

static WORKERS: AtomicUsize = AtomicUsize::new(0);
/// Recognition threads alive now. Zero at rest.
pub fn workers() -> usize {
    WORKERS.load(Ordering::SeqCst)
}

/// Reads the text in `img` on a thread made for it, hands the answer to
/// `done` there, and ends the thread. Join the handle to know it is gone.
pub fn start(
    img: Image,
    done: impl FnOnce(Result<String, String>) + Send + 'static,
) -> std::io::Result<JoinHandle<()>> {
    struct Alive;
    impl Drop for Alive {
        fn drop(&mut self) {
            WORKERS.fetch_sub(1, Ordering::SeqCst);
        }
    }
    WORKERS.fetch_add(1, Ordering::SeqCst);
    let alive = Alive;
    std::thread::Builder::new()
        .name("sable-ocr".into())
        .spawn(move || {
            let _alive = alive;
            let on = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
            let text = recognize(&img);
            drop(img);
            if on {
                unsafe { RoUninitialize() }
            }
            done(text)
        })
}

/// Recognises the text in `img`, one line of text per line. Blocks for as
/// long as the engine takes, so call it off the interface thread.
pub fn recognize(img: &Image) -> Result<String, String> {
    if img.width == 0
        || img.height == 0
        || img.pixels.len() < img.width as usize * img.height as usize * 4
    {
        return Err("There is no picture to read.".into());
    }
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| no_language())?;
    let k = scale_for(img.width, img.height, max_dimension());
    let scaled;
    let src = if (k - 1.0).abs() < 0.01 {
        img
    } else if k > 1.0 {
        scaled = upscale2(img);
        &scaled
    } else {
        scaled = downscale(
            img,
            (img.width as f32 * k) as u32,
            (img.height as f32 * k) as u32,
        );
        &scaled
    };
    let writer = DataWriter::new().map_err(err)?;
    writer.WriteBytes(&src.pixels).map_err(err)?;
    let buf = writer.DetachBuffer().map_err(err)?;
    let bmp = SoftwareBitmap::CreateCopyFromBuffer(
        &buf,
        BitmapPixelFormat::Bgra8,
        src.width as i32,
        src.height as i32,
    )
    .map_err(err)?;
    let result = engine
        .RecognizeAsync(&bmp)
        .map_err(err)?
        .join()
        .map_err(err)?;
    let mut out = String::new();
    for line in result.Lines().map_err(err)? {
        let text = line.Text().map_err(err)?.to_string();
        if !out.is_empty() {
            out.push('\n')
        }
        out.push_str(text.trim_end())
    }
    let _ = bmp.Close();
    Ok(out)
}

fn max_dimension() -> u32 {
    OcrEngine::MaxImageDimension().unwrap_or(2600)
}

/// The scale a reading uses. Interface text is small, and doubling it reads
/// markedly better; larger pictures are brought down to what the engine
/// accepts.
fn scale_for(w: u32, h: u32, max: u32) -> f32 {
    let (big, max) = (w.max(h) as f32, max as f32);
    let k: f32 = if h <= 900 && big * 2.0 <= max {
        2.0
    } else {
        1.0
    };
    if big * k > max {
        max / big
    } else {
        k
    }
}

fn err(e: windows::core::Error) -> String {
    format!("Text recognition failed ({})", e.message())
}

fn no_language() -> String {
    "Windows has no text-recognition language installed. Add one in Settings, Time & language, Language & region.".into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;
    use windows::Win32::Foundation::{COLORREF, RECT};
    use windows::Win32::Graphics::Gdi::*;

    /// Black interface-sized text on white, drawn by GDI.
    pub(crate) fn page(lines: &[&str], w: i32, h: i32) -> Image {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            let old = SelectObject(dc, bmp.into());
            let all = RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            };
            FillRect(dc, &all, HBRUSH(GetStockObject(WHITE_BRUSH).0));
            let font = CreateFontW(
                -22,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                0,
                w!("Segoe UI"),
            );
            let old_font = SelectObject(dc, font.into());
            SetTextColor(dc, COLORREF(0x202020));
            SetBkMode(dc, TRANSPARENT);
            for (i, line) in lines.iter().enumerate() {
                let mut wide: Vec<u16> = line.encode_utf16().collect();
                let mut r = RECT {
                    left: 24,
                    top: 20 + i as i32 * 40,
                    right: w,
                    bottom: h,
                };
                DrawTextW(dc, &mut wide, &mut r, DT_LEFT | DT_SINGLELINE | DT_NOPREFIX);
            }
            let mut pixels =
                std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec();
            crate::frame::opaque(&mut pixels);
            SelectObject(dc, old_font);
            let _ = DeleteObject(font.into());
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(dc);
            Image {
                width: w as u32,
                height: h as u32,
                pixels,
            }
        }
    }

    #[test]
    fn scales() {
        // Interface-sized text is doubled, a tall page is read as it is, and
        // a picture past the engine's limit is brought down to it.
        assert_eq!(scale_for(640, 200, 2600), 2.0);
        assert_eq!(scale_for(1920, 1080, 2600), 1.0);
        assert_eq!(scale_for(1400, 600, 2600), 1.0);
        assert!((scale_for(5120, 1440, 2600) - 2600.0 / 5120.0).abs() < 1e-6);
    }

    /// The engine reads a known page exactly, line for line, on a thread
    /// that is gone once it has answered.
    #[test]
    fn reads_a_known_page_exactly() {
        let _gui = crate::GUI.lock().unwrap_or_else(|e| e.into_inner());
        let lines = ["Sable reads this line", "Invoice 4821 is due on Friday"];
        let img = page(&lines, 520, 120);
        let (tx, rx) = std::sync::mpsc::channel();
        let job = start(img, move |r| {
            let _ = tx.send(r);
        })
        .unwrap();
        let text = rx
            .recv_timeout(std::time::Duration::from_secs(30))
            .expect("the engine answers")
            .expect("a recognition language is installed");
        assert_eq!(text, lines.join("\n"));
        job.join().unwrap();
        assert_eq!(workers(), 0);
        assert_eq!(
            recognize(&Image {
                width: 0,
                height: 0,
                pixels: vec![]
            }),
            Err("There is no picture to read.".into())
        );
    }
}
