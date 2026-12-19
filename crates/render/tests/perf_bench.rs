use platform_win::icons::Image;
use render::*;
use std::{hint::black_box, sync::Arc, time::Instant};

fn sample_image(w: u32, h: u32, seed: u8) -> Arc<Image> {
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            pixels.push(((x * 7 + seed as u32) & 255) as u8);
            pixels.push(((y * 11 + seed as u32 * 3) & 255) as u8);
            pixels.push((((x ^ y) * 5 + seed as u32 * 7) & 255) as u8);
            pixels.push(255);
        }
    }
    Arc::new(Image {
        width: w,
        height: h,
        pixels,
    })
}

fn bench(name: &str, iters: usize, mut f: impl FnMut()) {
    for _ in 0..10 {
        f();
    }
    let mut times = Vec::with_capacity(iters);
    for _ in 0..iters {
        let t = Instant::now();
        f();
        times.push(t.elapsed().as_secs_f64() * 1000.);
    }
    times.sort_by(f64::total_cmp);
    println!(
        "{name}: p50 {:.3} p95 {:.3} ms",
        times[iters / 2],
        times[iters * 95 / 100]
    );
}

#[test]
#[ignore]
fn perf_bench_render() {
    let (r, bounds) = headless(960, 484).unwrap();
    let mut cache = None;
    let icons: Vec<Arc<Image>> = (0..15).map(|i| sample_image(64, 64, i as u8)).collect();
    let art = sample_image(200, 200, 42);
    let rows = [
        "Visual Studio Code",
        "Windows Terminal",
        "Microsoft Edge",
        "File Explorer",
        "Spotify Music",
        "Obsidian Shell",
        "Discord Chat",
        "GitHub Desktop",
        "Task Manager",
        "Control Panel",
    ];
    let query = "studio";

    bench("render_15_icons_uncached", 200, || {
        r.frame(&mut cache, bounds, 1., |c| {
            for (i, icon) in icons.iter().enumerate() {
                c.image(icon, 20. + i as f32 * 56., 40., 48., 48.);
            }
        })
        .unwrap();
    });

    bench("render_15_icons_cached", 200, || {
        r.frame(&mut cache, bounds, 1., |c| {
            for (i, icon) in icons.iter().enumerate() {
                c.image_arc(icon, 20. + i as f32 * 56., 40., 48., 48.);
            }
        })
        .unwrap();
    });

    bench("render_rounded_art_uncached", 200, || {
        r.frame(&mut cache, bounds, 1., |c| {
            c.rounded_image(&art, 40., 40., 96., 96., 15., true);
        })
        .unwrap();
    });

    bench("render_rounded_art_cached", 200, || {
        r.frame(&mut cache, bounds, 1., |c| {
            c.rounded_image_arc(&art, 40., 40., 96., 96., 15., true);
        })
        .unwrap();
    });

    bench("render_search_10_labels_and_caret", 200, || {
        r.frame(&mut cache, bounds, 1., |c| {
            let _ = black_box(c.renderer().caret_x("visual studio code", 10));
            let _ = black_box(c.renderer().caret_x("visual studio code", 10));
            for (i, row) in rows.iter().enumerate() {
                c.label(
                    row,
                    66.,
                    90. + i as f32 * 36.,
                    420.,
                    14.5,
                    1,
                    WHITE,
                    query,
                    0x997bff,
                );
            }
        })
        .unwrap();
    });

    bench("render_image_accent_6x_uncached", 200, || {
        let mut sum = 0u32;
        for icon in icons.iter().take(6) {
            sum ^= icon.accent();
        }
        black_box(sum);
    });

    bench("render_image_accent_6x_cached", 200, || {
        let mut sum = 0u32;
        for icon in icons.iter().take(6) {
            sum ^= r.image_accent(icon);
        }
        black_box(sum);
    });
}
