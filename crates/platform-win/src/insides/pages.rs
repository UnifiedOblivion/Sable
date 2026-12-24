//! The pages of a PDF, by the reader Windows brings.
//!
//! A document may have been made to do harm, and the reader is a large one.
//! So this is for the process that makes pictures, and for no window's own.
use super::*;
use crate::{icons::Image, pictures::Maker};
use windows::{
    core::{Interface, Result, HSTRING},
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Storage::Streams::{IRandomAccessStream, InMemoryRandomAccessStream},
    Win32::{
        Graphics::Imaging::CLSID_WICBmpEncoder,
        System::{Com::*, WinRT::*},
        UI::Shell::SHCreateStreamOnFileEx,
    },
};

/// So many pages are shown. Nobody goes through more of them in a preview.
pub const PAGES: usize = 500;
/// The highest picture of a page, and the most points in one.
pub const HIGH: u32 = 8192;
const POINTS: f64 = 12e6;

/// The apartment every thread is in that has none of its own, for as long as
/// this is there. The reader calls back into where its file was opened from,
/// and a thread with an apartment of its own could not answer while it waits.
struct Common(CO_MTA_USAGE_COOKIE);
impl Drop for Common {
    fn drop(&mut self) {
        let _ = unsafe { CoDecrementMTAUsage(self.0) };
    }
}
fn aside<T: Send>(work: impl FnOnce() -> T + Send) -> Option<T> {
    std::thread::scope(|s| s.spawn(work).join().ok())
}

/// A document that is open. The file can be renamed and deleted meanwhile.
pub struct Document {
    paper: PdfDocument,
    /// The last to go.
    _common: Common,
}
impl Document {
    pub fn open(path: &Path) -> Made<Self> {
        let common = Common(unsafe { CoIncrementMTAUsage() }?);
        let paper = aside(|| Self::opened(path)).ok_or(Miss::None)??;
        Ok(Self {
            paper,
            _common: common,
        })
    }
    fn opened(path: &Path) -> Made<PdfDocument> {
        // This one fetches nothing, and says whether it would have to be.
        let (file, _) = open(path)?;
        let how = STGM_READ | STGM_SHARE_DENY_NONE;
        let name = HSTRING::from(path);
        unsafe {
            let stream = SHCreateStreamOnFileEx(&name, how.0, 0, false, None)?;
            drop(file);
            let stream: IRandomAccessStream =
                CreateRandomAccessStreamOverStream(&stream, BSOS_DEFAULT)?;
            Ok(PdfDocument::LoadFromStreamAsync(&stream)?.join()?)
        }
    }
    /// How large each page is, in units of its own.
    pub fn sizes(&self) -> Vec<(f32, f32)> {
        let paper = &self.paper;
        aside(|| Self::sized(paper)).unwrap_or_default()
    }
    fn sized(paper: &PdfDocument) -> Vec<(f32, f32)> {
        let count = paper.PageCount().unwrap_or(0).min(PAGES as u32);
        let size = |n| {
            let size = paper.GetPage(n).and_then(|p| p.Size());
            let good = |v: f32| v.is_finite() && v >= 1.;
            let size = size.ok().filter(|s| good(s.Width) && good(s.Height));
            // One that cannot be read keeps its room, as large as a letter.
            size.map_or((816., 1056.), |s| (s.Width, s.Height))
        };
        (0..count).map(size).collect()
    }
    /// The picture of a page, so many pixels wide.
    pub fn page(&self, n: u32, wide: u32) -> Option<Image> {
        let paper = &self.paper;
        aside(|| Self::drawn(paper, n, wide).ok().flatten()).flatten()
    }
    fn drawn(paper: &PdfDocument, n: u32, wide: u32) -> Result<Option<Image>> {
        let page = paper.GetPage(n)?;
        let size = page.Size()?;
        let shape = f64::from(size.Height) / f64::from(size.Width).max(1.);
        let most = f64::from(HIGH) / shape.max(1e-6);
        let wide = f64::from(wide)
            .min(most)
            .min((POINTS / shape.max(1e-6)).sqrt());
        let (wide, high) = (wide.max(1.) as u32, (wide * shape).max(1.) as u32);
        let options = PdfPageRenderOptions::new()?;
        options.SetDestinationWidth(wide)?;
        options.SetDestinationHeight(high)?;
        // Paper stays paper, whatever the colours of the display.
        options.SetIsIgnoringHighContrast(true)?;
        options.SetBitmapEncoderId(CLSID_WICBmpEncoder)?;
        let to = InMemoryRandomAccessStream::new()?;
        page.RenderWithOptionsToStreamAsync(&to, &options)?.join()?;
        let size = to.Size()? as usize;
        let to: IRandomAccessStream = to.cast()?;
        to.Seek(0)?;
        let mut bytes = vec![0; size];
        unsafe {
            let from: IStream = CreateStreamOverRandomAccessStream(&to)?;
            let mut got = 0;
            from.Read(bytes.as_mut_ptr().cast(), size as u32, Some(&mut got))
                .ok()?;
            bytes.truncate(got as usize)
        }
        Ok(Maker::new()?.image(&bytes, (wide, high), &|| true).ok())
    }
}

/// A document with a page for each size, and a bar across the middle of it.
/// For tests, here and in the programs above.
pub fn sample(sizes: &[(u32, u32)]) -> Vec<u8> {
    let kids: String = (0..sizes.len())
        .map(|i| format!("{} 0 R ", 3 + i * 2))
        .collect();
    let mut parts = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", sizes.len()),
    ];
    for (i, (w, h)) in sizes.iter().enumerate() {
        parts.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Contents {} 0 R >>",
            4 + i * 2
        ));
        let drawn = format!("1 0 0 rg 0 {} {w} {} re f", h * 2 / 5, h / 5);
        parts.push(format!(
            "<< /Length {} >>\nstream\n{drawn}\nendstream",
            drawn.len()
        ))
    }
    let (mut out, mut at) = (String::from("%PDF-1.4\n"), vec![]);
    for (i, part) in parts.iter().enumerate() {
        at.push(out.len());
        out += &format!("{} 0 obj\n{part}\nendobj\n", i + 1)
    }
    let from = out.len();
    out += &format!("xref\n0 {}\n0000000000 65535 f \n", parts.len() + 1);
    for at in at {
        out += &format!("{at:010} 00000 n \n")
    }
    out += &format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{from}\n%%EOF\n",
        parts.len() + 1
    );
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::tests::Scratch;

    #[test]
    fn a_document_shows_its_pages_and_holds_no_file() {
        let _apartment = crate::Apartment::enter();
        let dir = Scratch::new("pages");
        let path = dir.join("paper.pdf");
        std::fs::write(&path, sample(&[(300, 400), (600, 300)])).unwrap();
        let paper = Document::open(&path).unwrap();
        let sizes = paper.sizes();
        assert_eq!(sizes.len(), 2);
        assert!((sizes[0].1 / sizes[0].0 - 4. / 3.).abs() < 0.01);
        assert!((sizes[1].1 / sizes[1].0 - 0.5).abs() < 0.01);
        let page = paper.page(0, 240).unwrap();
        assert_eq!((page.width, page.height), (240, 320));
        let at = |y: usize| &page.pixels[(y * 240 + 120) * 4..][..4];
        assert_eq!((at(20), at(160)), (&[255u8; 4][..], &[0, 0, 255, 255][..]));
        assert!(paper.page(2, 240).is_none());
        // Whoever looks at it can still rename it, and throw it away.
        let other = dir.join("other.pdf");
        std::fs::rename(&path, &other).unwrap();
        std::fs::remove_file(&other).unwrap();
        assert!(paper.page(1, 100).is_some());
        // What is none, or is broken off, is told apart from one.
        std::fs::write(&path, b"%PDF-1.4\nnothing").unwrap();
        assert!(Document::open(&path).is_err());
        assert!(Document::open(&dir.join("gone.pdf")).is_err())
    }
    /// Documents that were changed in places. None may take the process with
    /// it that would be missed here, and each comes to an end.
    #[test]
    fn a_broken_document_comes_to_an_end() {
        let _apartment = crate::Apartment::enter();
        let dir = Scratch::new("broken-pages");
        let whole = sample(&[(300, 400), (200, 200)]);
        let mut seed = 77_u64;
        let mut any = |most: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) as usize) % most
        };
        for n in 0..40 {
            let mut bytes = whole.clone();
            match n % 2 {
                0 => bytes.truncate(any(whole.len())),
                _ => (0..8).for_each(|_| bytes[any(whole.len())] = any(256) as u8),
            }
            let path = dir.join(format!("{n}.pdf"));
            std::fs::write(&path, &bytes).unwrap();
            if let Ok(paper) = Document::open(&path) {
                for (i, _) in paper.sizes().iter().enumerate() {
                    let _ = paper.page(i as u32, 64);
                }
            }
        }
    }
}
