//! Regenerate the checked-in Marten art with `cargo run -p render --example sable_assets`.
//! Independent of the host build so it also bootstraps a missing icon.
use render::{avatar::Mood, encode_png, headless, Canvas, Image, Path::*, Renderer, VIOLET};
use std::{error::Error, fs, path::Path};

const EDGES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

fn tile(c: &Canvas, edge: f32) {
    c.local(0., 0., edge / 256., || {
        let Some(glass) = c.outline(
            128.,
            4.,
            &[
                Curve(235., 4., 252., 21., 252., 128.),
                Curve(252., 235., 235., 252., 128., 252.),
                Curve(21., 252., 4., 235., 4., 128.),
                Curve(4., 21., 21., 4., 128., 4.),
            ],
            true,
        ) else {
            return;
        };
        c.lit(
            &glass,
            (93., 3.),
            (168., 254.),
            &[
                (0., 0x27272d, 1.),
                (0.25, 0x0f0f14, 1.),
                (0.66, 0x07070a, 1.),
                (1., 0x0c0b10, 1.),
            ],
            1.,
            0.,
        );
        c.lit_radial(
            &glass,
            (113., 117.),
            (144., 124.),
            &[(0., VIOLET, 0.13), (0.63, VIOLET, 0.045), (1., VIOLET, 0.)],
            1.,
        );
        c.lit(
            &glass,
            (50., 5.),
            (194., 250.),
            &[
                (0., 0xf7faff, 0.58),
                (0.24, 0xb8b9cb, 0.24),
                (0.65, 0x817e98, 0.18),
                (1., 0xc1bbc9, 0.32),
            ],
            1.,
            (300. / edge).max(2.),
        );
    });
    let inset = if edge <= 32. { 0. } else { edge * 0.045 };
    c.avatar(
        inset,
        inset,
        edge - 2. * inset,
        Mood::Idle,
        0.,
        0.,
        0.,
        VIOLET,
    );
}

// Average premultiplied samples before PNG conversion to keep translucent
// edge pixels clean on both taskbar colours.
fn icon(r: &Renderer, edge: u32) -> Result<Image, Box<dyn Error>> {
    let side = edge as usize;
    let hi = r.snapshot(edge as f32, edge as f32, 4., |c| tile(c, edge as f32))?;
    let mut pixels = vec![0; side * side * 4];
    for (i, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let origin = ((i / side) * 4 * side + i % side) * 16;
        let mut sum = [0u16; 4];
        for y in 0..4 {
            let start = origin + y * side * 16;
            for (j, byte) in hi.pixels[start..start + 16].iter().enumerate() {
                sum[j % 4] += u16::from(*byte);
            }
        }
        pixel.copy_from_slice(&sum.map(|s| ((s + 8) / 16) as u8));
    }
    Ok(Image {
        width: edge,
        height: edge,
        pixels,
    })
}

fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let media = root.join("docs/media");
    fs::create_dir_all(&media)?;
    fs::create_dir_all(root.join("assets"))?;
    let (r, _) = headless(512, 512)?;
    let portrait = r.snapshot(512., 512., 1., |c| {
        c.avatar(0., 0., 512., Mood::Idle, 0., 0., 0., VIOLET)
    })?;
    fs::write(
        media.join("sable-avatar-512.png"),
        encode_png(&portrait).ok_or("Portrait PNG failed")?,
    )?;
    // ICONDIR, one 16-byte ICONDIRENTRY per resolution, then contiguous PNGs.
    let mut ico = vec![0, 0, 1, 0, EDGES.len() as u8, 0];
    ico.resize(6 + 16 * EDGES.len(), 0);
    for (i, edge) in EDGES.into_iter().enumerate() {
        let bytes = encode_png(&icon(&r, edge)?).ok_or("Icon PNG failed")?;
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
    fs::write(root.join("assets/sable.ico"), ico)?;
    Ok(())
}
