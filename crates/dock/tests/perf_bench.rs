use dock::{Dock, Tile};
use render::*;
use std::{sync::Arc, time::Instant};

fn sample_icon(seed: u8) -> Arc<Image> {
    let mut pixels = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64u32 {
        for x in 0..64u32 {
            pixels.push(((x * 7 + seed as u32) & 255) as u8);
            pixels.push(((y * 11 + seed as u32 * 3) & 255) as u8);
            pixels.push((((x ^ y) * 5 + seed as u32 * 7) & 255) as u8);
            pixels.push(255);
        }
    }
    Arc::new(Image {
        width: 64,
        height: 64,
        pixels,
    })
}

#[test]
#[ignore]
fn perf_bench_dock() {
    let (r, bounds) = headless(1180, 202).unwrap();
    let mut d = Dock::default();
    let apps: Vec<Tile> = (0..12)
        .map(|i| Tile {
            id: format!("app-{i}"),
            name: format!("Application {i}"),
            icon: Some(sample_icon(i as u8)),
            windows: if i % 2 == 0 { 1 } else { 0 },
            ..Default::default()
        })
        .collect();
    d.set_apps(apps);
    d.prefs.dock_suite = DockSuiteIcons::all(true);
    d.weather = Some((WeatherSky::PartlyCloudy, "72°F".into()));
    d.hover = Some(d.center(6));
    d.update(1., true);
    // The first is the one recorded in docs/performance.md.
    let glass = Material::LiquidGlass;
    for (name, style, material) in [
        ("", InterfaceStyle::Sable, Material::PureObsidian),
        ("_glass", InterfaceStyle::Sable, glass),
        ("_dither", InterfaceStyle::Dither, Material::PureObsidian),
        ("_dither_glass", InterfaceStyle::Dither, glass),
    ] {
        d.prefs.interface_style = style;
        d.prefs.material = material;
        let look = d.prefs.look(SurfaceId::Dock);
        let palette = Palette::for_preferences(look, true, &d.prefs, VIOLET);
        let mut cache = None;
        for _ in 0..10 {
            d.update(1. / 120., false);
            r.frame(&mut cache, bounds, 1., |c| d.draw(c, palette, "12:45 PM"))
                .unwrap();
        }
        let mut times = Vec::with_capacity(200);
        for i in 0..200 {
            d.hover = Some(d.center(4 + (i % 8)));
            d.update(1. / 120., false);
            let t = Instant::now();
            r.frame(&mut cache, bounds, 1., |c| d.draw(c, palette, "12:45 PM"))
                .unwrap();
            times.push(t.elapsed().as_secs_f64() * 1000.);
        }
        times.sort_by(f64::total_cmp);
        println!(
            "dock_12_apps_hover_wave{name}: p50 {:.3} p95 {:.3} ms",
            times[100], times[190]
        );
    }
}
