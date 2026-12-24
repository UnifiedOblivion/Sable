//! Images for tests, here and in the crates above: what a camera or a
//! program would have written.
use super::head::Form;
use windows::{
    core::{Result, GUID},
    Win32::{
        Graphics::Imaging::*,
        System::Com::{StructuredStorage::*, *},
    },
};

/// An image of this form with bands of colour in it, and none twice.
pub fn image(form: Form, (w, h): (u32, u32), seed: u32) -> Result<Vec<u8>> {
    let (bpp, format, container) = match form {
        Form::Jpeg => (3, GUID_WICPixelFormat24bppBGR, GUID_ContainerFormatJpeg),
        Form::Bmp => (3, GUID_WICPixelFormat24bppBGR, GUID_ContainerFormatBmp),
        Form::Png => (4, GUID_WICPixelFormat32bppBGRA, GUID_ContainerFormatPng),
        Form::Gif => (1, GUID_WICPixelFormat8bppIndexed, GUID_ContainerFormatGif),
        // Windows reads these and does not write them. This one is a point.
        Form::Webp => {
            return Ok(
                b"RIFF\x24\0\0\0WEBPVP8 \x18\0\0\0\x30\x01\0\x9d\x01\x2a\x01\0\x01\0\x02\0\
                \x34\x25\xa4\0\x03\x70\0\xfe\xfb\x94\0\0"
                    .to_vec(),
            )
        }
    };
    let across = (w as usize * bpp).next_multiple_of(4);
    let mut pixels = vec![0u8; across * h as usize];
    for (y, line) in pixels.chunks_mut(across).enumerate() {
        for (x, p) in line.chunks_exact_mut(bpp).enumerate() {
            let band = (x * 8 / w as usize) as u32 + seed;
            let light = (y * 200 / h as usize) as u8;
            let of = [
                band.wrapping_mul(97) as u8,
                light,
                band.wrapping_mul(53) as u8,
                255,
            ];
            p.copy_from_slice(&of[..bpp])
        }
    }
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let to = CreateStreamOnHGlobal(Default::default(), true)?;
        let none: *const GUID = std::ptr::null();
        let encoder = factory.CreateEncoder(&container, none)?;
        encoder.Initialize(&to, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.expect("a frame was made");
        frame.Initialize(None)?;
        frame.SetSize(w, h)?;
        if form == Form::Gif {
            let palette = factory.CreatePalette()?;
            palette.InitializePredefined(WICBitmapPaletteTypeFixedHalftone256, false)?;
            frame.SetPalette(&palette)?
        }
        let mut format = format;
        frame.SetPixelFormat(&mut format)?;
        frame.WritePixels(h, across as u32, &pixels)?;
        frame.Commit()?;
        encoder.Commit()?;
        let mut n = 0;
        to.Seek(0, STREAM_SEEK_END, Some(&mut n))?;
        to.Seek(0, STREAM_SEEK_SET, None)?;
        let mut all = vec![0; n as usize];
        to.Read(all.as_mut_ptr().cast(), n as u32, None).ok()?;
        Ok(all)
    }
}
/// A photo as a camera writes it: held in this way, with a small one inside.
pub fn photo(size: (u32, u32), turn: u16, small: (u32, u32), seed: u32) -> Result<Vec<u8>> {
    let (photo, small) = (
        image(Form::Jpeg, size, seed)?,
        image(Form::Jpeg, small, seed)?,
    );
    let exif = exif(turn, &small);
    let len = (exif.len() as u16 + 2).to_be_bytes();
    Ok([&photo[..2], &[0xff, 0xe1], &len, &exif, &photo[2..]].concat())
}
/// What a camera writes down, with these bytes as the small picture.
pub(super) fn exif(turn: u16, small: &[u8]) -> Vec<u8> {
    let mut all = b"Exif\0\0MM\0\x2a\0\0\0\x08".to_vec();
    let note = |to: &mut Vec<u8>, about: u16, kind: u16, value: u32| {
        to.extend(about.to_be_bytes());
        to.extend(kind.to_be_bytes());
        to.extend(1u32.to_be_bytes());
        to.extend(value.to_be_bytes())
    };
    all.extend(1u16.to_be_bytes());
    note(&mut all, 0x112, 3, u32::from(turn) << 16);
    all.extend(26u32.to_be_bytes());
    all.extend(2u16.to_be_bytes());
    note(&mut all, 0x201, 4, 56);
    note(&mut all, 0x202, 4, small.len() as u32);
    all.extend([0; 4]);
    all.extend(small);
    all
}
