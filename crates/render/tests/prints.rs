//! Warm prints cost no heap, and pictures of them for review.
use render::*;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};
thread_local! { static CALLS:Cell<usize>=const{Cell::new(0)}; }
struct Counter;
// SAFETY: allocation and deallocation are paired by the same system allocator.
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        CALLS.set(CALLS.get() + 1);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        unsafe { System.dealloc(p, layout) }
    }
}
#[global_allocator]
static HEAP: Counter = Counter;

#[test]
fn warmed_scenes_figures_and_fades_allocate_nothing() {
    let (r, bounds) = headless(600, 300).unwrap();
    let mut cache = None;
    for pattern in DitherPattern::ALL.iter().copied() {
        r.set_pattern(pattern);
        let mut draw = |t: f32| {
            r.frame(&mut cache, bounds, 1.5, |c| {
                for (i, sky) in WeatherSky::ALL.iter().enumerate() {
                    let from = Some((WeatherSky::Rain, t));
                    c.weather_scene(*sky, (0., 0., 280., 100.), Some(t * 9.), from);
                    c.sky_points(*sky, i as f32 * 30., 110., t)
                }
                c.dither_fade(0., 140., 200., 18., VIOLET, t);
                c.halftone(0., 160., 200., 20., VIOLET, t);
                c.matrix_text("8:39", 210., 120., 30., WHITE, None);
                c.matrix_text(
                    "24°",
                    210.,
                    160.,
                    30.,
                    WHITE,
                    Some(Scatter {
                        from: "19°",
                        t,
                        spark: VIOLET,
                    }),
                );
            })
            .unwrap()
        };
        draw(0.3);
        draw(0.6);
        CALLS.set(0);
        for i in 0..20 {
            draw(i as f32 / 20.)
        }
        assert_eq!(CALLS.get(), 0, "{pattern:?}")
    }
}

/// `SABLE_PRINTS_OUT=<dir> cargo test -p render --test prints -- --ignored`
#[test]
#[ignore]
fn pictures() {
    let Some(dir) = std::env::var_os("SABLE_PRINTS_OUT") else {
        return;
    };
    let dir = std::path::Path::new(&dir);
    let (r, _) = headless(16, 16).unwrap();
    let save = |name: &str, image: Image| {
        std::fs::write(dir.join(name), encode_png(&image).unwrap()).unwrap()
    };
    let well = |c: &Canvas, x: f32, y: f32| c.fill(x, y, 280., 104., 10., 0x060709, 1.);
    let stills = r
        .snapshot(880., 340., 2., |c| {
            c.fill(0., 0., 880., 340., 0., 0x121316, 1.);
            for (i, sky) in WeatherSky::ALL.iter().enumerate() {
                let (x, y) = (10. + (i % 3) as f32 * 290., 8. + (i / 3) as f32 * 111.);
                well(c, x, y);
                c.weather_scene(*sky, (x, y, 280., 104.), None, None)
            }
        })
        .unwrap();
    save("skies.png", stills);
    let prints = r
        .snapshot(1170., 440., 2., |c| {
            c.fill(0., 0., 1170., 440., 0., 0x121316, 1.);
            for (row, pattern) in DitherPattern::ALL.iter().enumerate() {
                let _print = c.pattern_scope(*pattern);
                let y = 8. + row as f32 * 108.;
                for (col, sky) in [WeatherSky::PartlyCloudy, WeatherSky::Storm]
                    .into_iter()
                    .enumerate()
                {
                    let x = 10. + col as f32 * 290.;
                    well(c, x, y);
                    c.weather_scene(sky, (x, y, 280., 104.), None, None)
                }
                c.dither_fade(600., y, 250., 18., 0xa698ff, 0.9);
                c.halftone(600., y + 24., 250., 34., 0xa698ff, 0.8);
                c.halftone(600., y + 66., 86., 9., 0xa698ff, 0.8);
                c.matrix_text("19:48", 880., y + 4., 36., WHITE, None);
                c.matrix_text("-12.5°C 73%", 880., y + 58., 20., WHITE, None)
            }
        })
        .unwrap();
    save("prints.png", prints);
    let film = r
        .snapshot(1200., 760., 1.5, |c| {
            c.fill(0., 0., 1200., 760., 0., 0x121316, 1.);
            for (row, sky) in [
                WeatherSky::Storm,
                WeatherSky::Rain,
                WeatherSky::Snow,
                WeatherSky::Fog,
            ]
            .into_iter()
            .enumerate()
            {
                for col in 0..8 {
                    let (x, y) = (
                        6. + (col % 4) as f32 * 298.,
                        6. + (row * 2 + col / 4) as f32 * 94.,
                    );
                    c.fill(x, y, 290., 88., 8., 0x060709, 1.);
                    c.weather_scene(sky, (x, y, 290., 88.), Some(col as f32 * 0.24), None)
                }
            }
        })
        .unwrap();
    save("film-skies.png", film);
    let change = r
        .snapshot(1200., 420., 1.5, |c| {
            c.fill(0., 0., 1200., 420., 0., 0x121316, 1.);
            for k in 0..12 {
                let t = k as f32 / 11.;
                let (x, y) = (8. + (k % 4) as f32 * 298., 8. + (k / 4) as f32 * 138.);
                c.fill(x, y, 290., 88., 8., 0x060709, 1.);
                c.weather_scene(
                    WeatherSky::Rain,
                    (x, y, 290., 88.),
                    Some(1.),
                    Some((WeatherSky::ClearDay, t)),
                );
                c.matrix_text(
                    "57°",
                    x + 6.,
                    y + 96.,
                    32.,
                    WHITE,
                    Some(Scatter {
                        from: "72°",
                        t,
                        spark: 0xffa62e,
                    }),
                )
            }
        })
        .unwrap();
    save("film-change.png", change)
}
