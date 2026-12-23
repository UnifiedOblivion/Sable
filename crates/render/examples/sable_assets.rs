//! Regenerate the checked-in Marten art with `cargo run -p render --example sable_assets`.
//! Independent of the host build so it also bootstraps a missing icon.
//!
//! `assets/sable.ico` holds the frames Windows asks for at 100% to 250%. Up to
//! `CREST` pixels a frame is the crest, drawn for that size on whole pixels.
//! From there on it is the whole marten. `assets/sable-mark.svg` is the crest
//! in one colour, and the lockups are for the README on dark and light pages.
use render::{
    avatar::{crest_svg, Mood},
    encode_png, headless, mix, Canvas, Image,
    Path::*,
    Renderer, VIOLET, WHITE,
};
use std::{error::Error, fs, path::Path};

const EDGES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];
/// The widest frame that shows the crest.
const CREST: u32 = 40;

/// The tile Sable's tools stand on, lit from below in Sable's violet.
fn tile(c: &Canvas, edge: f32) {
    c.local(0., 0., edge / 256., || {
        let Some(glass) = c.outline(
            128.,
            0.,
            &[
                Curve(238., 0., 256., 18., 256., 128.),
                Curve(256., 238., 238., 256., 128., 256.),
                Curve(18., 256., 0., 238., 0., 128.),
                Curve(0., 18., 18., 0., 128., 0.),
            ],
            true,
        ) else {
            return;
        };
        let body = [
            (0., mix(0x363640, VIOLET, 0.1), 1.),
            (0.5, mix(0x1b1b22, VIOLET, 0.05), 1.),
            (1., mix(0x101015, VIOLET, 0.1), 1.),
        ];
        c.lit(&glass, (128., 0.), (128., 256.), &body, 1., 0.);
        let lamp = [
            (0., mix(VIOLET, WHITE, 0.4), 1.),
            (0.3, VIOLET, 0.92),
            (0.6, VIOLET, 0.4),
            (0.82, VIOLET, 0.1),
            (1., VIOLET, 0.),
        ];
        c.lit_radial(&glass, (128., 292.), (170., 190.), &lamp, 0.8);
        // One pixel of light along the upper lip and the lower one.
        let line = (256. / edge).max(3.);
        let lip = [
            (0., WHITE, 0.5),
            (0.2, WHITE, 0.14),
            (0.45, WHITE, 0.04),
            (0.78, WHITE, 0.03),
            (1., mix(VIOLET, WHITE, 0.62), 0.8),
        ];
        let inner = line / 2.;
        c.stretch(128., 128., 1. - inner / 128., 1. - inner / 128., || {
            c.lit(&glass, (128., 0.), (128., 256.), &lip, 1., line)
        })
    });
}
fn mark(c: &Canvas, edge: f32) {
    tile(c, edge);
    if edge <= CREST as f32 {
        return c.crest(0., 0., edge, VIOLET);
    }
    let inset = (edge * 0.045).round();
    let wide = edge - 2. * inset;
    c.avatar(inset, inset, wide, Mood::Idle, 0., 0., 0., VIOLET)
}
fn portrait(r: &Renderer) -> Result<Image, Box<dyn Error>> {
    Ok(r.snapshot(512., 512., 1., |c| {
        c.avatar(0., 0., 512., Mood::Idle, 0., 0., 0., VIOLET)
    })?)
}
/// The mark and the name beside it, on a clear ground.
fn lockup(r: &Renderer, ink: u32) -> Result<Image, Box<dyn Error>> {
    Ok(r.snapshot(284., 88., 3., |c| {
        c.local(4., 4., 1., || mark(c, 80.));
        c.text("Sable", 102., 44., 180., 60., 1, ink)
    })?)
}

fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let (media, assets) = (root.join("docs/media"), root.join("assets"));
    fs::create_dir_all(&media)?;
    fs::create_dir_all(&assets)?;
    let (r, _) = headless(512, 512)?;
    let png = |image: &Image| encode_png(image).ok_or("PNG failed");
    fs::write(media.join("sable-avatar-512.png"), png(&portrait(&r)?)?)?;
    for (name, ink) in [("dark", 0xf4f4f8), ("light", 0x17171c)] {
        let path = media.join(format!("sable-lockup-{name}.png"));
        fs::write(path, png(&lockup(&r, ink)?)?)?;
    }
    fs::write(assets.join("sable-mark.svg"), crest_svg("#17171c"))?;
    fs::write(assets.join("sable-mark-light.svg"), crest_svg("#f4f4f8"))?;
    // ICONDIR, one 16-byte ICONDIRENTRY per resolution, then contiguous PNGs.
    let mut ico = vec![0, 0, 1, 0, EDGES.len() as u8, 0];
    ico.resize(6 + 16 * EDGES.len(), 0);
    for (i, edge) in EDGES.into_iter().enumerate() {
        let image = r.snapshot(edge as f32, edge as f32, 1., |c| mark(c, edge as f32))?;
        let bytes = png(&image)?;
        if edge == 256 {
            fs::write(media.join("sable-icon-256.png"), &bytes)?;
        }
        let offset = u32::try_from(ico.len())?;
        let entry = &mut ico[6 + 16 * i..][..16];
        // 256 is represented by zero in both byte-sized dimensions.
        entry[..8].copy_from_slice(&[edge as u8, edge as u8, 0, 0, 1, 0, 32, 0]);
        entry[8..12].copy_from_slice(&u32::try_from(bytes.len())?.to_le_bytes());
        entry[12..16].copy_from_slice(&offset.to_le_bytes());
        ico.extend_from_slice(&bytes);
    }
    fs::write(assets.join("sable.ico"), ico)?;
    Ok(())
}
