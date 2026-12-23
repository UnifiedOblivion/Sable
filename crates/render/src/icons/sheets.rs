//! Offline pictures of the whole family, for a person to look at. Run with
//! `SABLE_SHOTS=<folder> cargo test -p render -- --ignored sheet_`. Every
//! picture is drawn at 100% and then magnified without smoothing, so a
//! pixel that is only half lit shows as one.
use super::*;

const SIZES: [f32; 6] = [16., 20., 24., 32., 48., 64.];
const NIGHT: u32 = 0x0c0c0e;
const PAPER: u32 = 0xededf1;

fn save(name: &str, image: &Image) {
    let dir = std::path::PathBuf::from(
        std::env::var("SABLE_SHOTS").expect("SABLE_SHOTS names the folder"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{name}.png")), encode_png(image).unwrap()).unwrap()
}
/// The same picture with every pixel `by` times as wide.
fn magnified(image: &Image, by: usize) -> Image {
    let row = image.width as usize * 4;
    let mut pixels = Vec::with_capacity(image.pixels.len() * by * by);
    for line in image.pixels.chunks_exact(row) {
        for _ in 0..by {
            for pixel in line.chunks_exact(4) {
                for _ in 0..by {
                    pixels.extend_from_slice(pixel)
                }
            }
        }
    }
    Image {
        width: image.width * by as u32,
        height: image.height * by as u32,
        pixels,
    }
}
/// `count` drawings at `size`, `cols` to a row, on one paper.
fn grid(
    name: &str,
    size: f32,
    (count, cols, by): (usize, usize, usize),
    paper: u32,
    draw: impl Fn(&Canvas, usize, f32, f32),
) {
    let (r, _) = headless(1, 1).unwrap();
    let cell = size + (size * 0.25).ceil();
    let (w, h) = (cell * cols as f32, cell * count.div_ceil(cols) as f32);
    let gap = ((cell - size) / 2.).floor();
    let image = r
        .snapshot(w, h, 1., |c| {
            c.fill(0., 0., w, h, 0., paper, 1.);
            for i in 0..count {
                let (col, row) = ((i % cols) as f32, (i / cols) as f32);
                draw(c, i, col * cell + gap, row * cell + gap)
            }
        })
        .unwrap();
    save(name, &magnified(&image, by))
}

#[test]
#[ignore]
fn sheet_glyphs() {
    let all = Glyph::ALL;
    for (size, by) in [
        (14., 6),
        (16., 6),
        (18., 5),
        (20., 5),
        (24., 4),
        (32., 3),
        (48., 2),
    ] {
        grid(
            &format!("glyphs-{size}"),
            size,
            (all.len(), 16, by),
            NIGHT,
            |c, i, x, y| c.glyph(all[i], x, y, size, WHITE),
        )
    }
    grid(
        "glyphs-paper-20",
        20.,
        (all.len(), 16, 5),
        PAPER,
        |c, i, x, y| c.glyph(all[i], x, y, 20., 0x16161a),
    )
}
/// The optical marks at every size, a row to a size.
#[test]
#[ignore]
fn sheet_optics() {
    let brands = [
        Brand::Claude,
        Brand::Codex,
        Brand::OpenCode,
        Brand::Kiro,
        Brand::Cursor,
        Brand::T3Code,
        Brand::Orca,
        Brand::GitHub,
        Brand::Gmail,
        Brand::Context7,
        Brand::Slack,
        Brand::Discord,
        Brand::Linear,
        Brand::Notion,
        Brand::Calendar,
        Brand::CustomMcp,
    ];
    let marks = [
        Mark::Ask(0.42),
        Mark::Web(12.),
        Mark::Reply(0.),
        Mark::Dictation(REST_BANDS),
        Mark::Recording {
            elapsed: 0.,
            live: false,
        },
        Mark::Clip(0.),
        Mark::Ears(None),
        Mark::FocusEye,
        Mark::Guard,
        Mark::OnDevice,
        Mark::Cloud,
        Mark::Quill,
    ];
    let states = [
        AgentStatus::Working,
        AgentStatus::Waiting,
        AgentStatus::Completed,
        AgentStatus::Error,
    ];
    for (paper, tag) in [(NIGHT, "night"), (PAPER, "paper")] {
        rows(&format!("tiles-{tag}"), 8, paper, |c, i, x, y, w| {
            c.suite(i, x, y, w)
        });
        rows(&format!("weather-{tag}"), 9, paper, |c, i, x, y, w| {
            c.inked(paper == PAPER, || {
                c.weather(WeatherSky::ALL[i], x, y, w, 0., 0.)
            })
        });
        rows(
            &format!("brands-{tag}"),
            brands.len(),
            paper,
            |c, i, x, y, w| c.brand(brands[i], x, y, w),
        );
        rows(
            &format!("marks-{tag}"),
            marks.len() + 4,
            paper,
            |c, i, x, y, w| {
                c.inked(paper == PAPER, || match marks.get(i) {
                    Some(mark) => c.mark(*mark, x, y, w),
                    None => c.emblem(states[i - marks.len()], x, y, w, None, false),
                })
            },
        );
    }
}
fn rows(name: &str, count: usize, paper: u32, draw: impl Fn(&Canvas, usize, f32, f32, f32)) {
    let (r, _) = headless(1, 1).unwrap();
    let w = 72. * count as f32;
    let h: f32 = SIZES.iter().map(|s| s + 8.).sum();
    let image = r
        .snapshot(w, h, 1., |c| {
            c.fill(0., 0., w, h, 0., paper, 1.);
            let mut y = 4.;
            for size in SIZES {
                for i in 0..count {
                    draw(c, i, 72. * i as f32 + 4., y, size)
                }
                y += size + 8.
            }
        })
        .unwrap();
    save(name, &magnified(&image, if count > 10 { 2 } else { 3 }))
}
