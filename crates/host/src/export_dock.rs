//! Deterministic Dock motion export. No hotkeys, audio device, WebView or desktop session.
use super::*;
use std::{fs, path::Path, sync::Arc};
#[cfg(test)]
mod review;

const FRAMES: usize = 90;
const DT: f32 = 1. / 30.;
const WIDTH: f32 = 1040.;
const HEIGHT: f32 = 220.;
const SCALE: f32 = 1.5;

pub fn run(dir: &Path) -> AnyResult<()> {
    if !files::allowed(dir) {
        return Err("Dock export requires a safe local directory".into());
    }
    fs::create_dir_all(dir)?;
    let r = Renderer::new()?;
    let mut dock = Dock::default();
    fs::write(
        dir.join("dock-motion.json"),
        serde_json::to_vec_pretty(&Preferences::dock_motion_defaults())?,
    )?;
    dock.prefs.show_clock = true;
    dock.prefs.dock_suite = DockSuiteIcons::all(true);
    dock.weather = Some((WeatherSky::PartlyCloudy, "72°F".into()));
    dock.accent = dock.prefs.accent.ramp().live;

    let inventory = discovery::discover();
    let preferred = [
        "Vivaldi",
        "Discord",
        "Terminal",
        "File Explorer",
        "Google Chrome",
        "Visual Studio Code",
        "Spotify",
    ];
    let mut chosen = Vec::new();
    for name in preferred {
        if let Some(app) = inventory
            .apps
            .iter()
            .find(|a| a.source != "Folder" && a.name.eq_ignore_ascii_case(name))
        {
            chosen.push(app);
            if chosen.len() == 5 {
                break;
            }
        }
    }
    if chosen.len() < 5 {
        for app in inventory.apps.iter().filter(|a| a.source != "Folder") {
            if !chosen.iter().any(|c| c.id == app.id) {
                chosen.push(app);
                if chosen.len() == 5 {
                    break;
                }
            }
        }
    }
    let mut tiles = Vec::new();
    for (idx, app) in chosen.into_iter().enumerate() {
        let icon = platform_win::icons::extract(&app.icon)
            .or_else(|| {
                (!app.executable.is_empty())
                    .then(|| platform_win::icons::extract(&app.executable))
                    .flatten()
            })
            .map(Arc::new);
        tiles.push(dock::Tile {
            id: app.id.clone(),
            name: app.name.clone(),
            icon,
            windows: usize::from(idx == 0),
            kind: ItemKind::App,
            ..Default::default()
        });
    }
    tiles.push(dock::Tile {
        id: "spacer:1".into(),
        kind: ItemKind::Spacer,
        style: SpacerStyle::Divider,
        ..Default::default()
    });
    tiles.push(dock::Tile {
        id: dock::VOLUME.into(),
        name: "Volume 72%".into(),
        kind: ItemKind::Widget,
        level: 0.72,
        on: true,
        ..Default::default()
    });
    tiles.push(dock::Tile {
        id: dock::MEDIA.into(),
        name: "Playing".into(),
        kind: ItemKind::Widget,
        on: true,
        ..Default::default()
    });

    let app_count = tiles.iter().take_while(|t| t.kind == ItemKind::App).count();
    let total_tiles = dock.suite_count() + tiles.len();
    dock.set_apps(tiles);
    dock.update(1., true);

    let left_x = dock.center(0);
    let bounce_idx = dock.suite_count() + app_count.min(3).saturating_sub(1);
    let bounce_x = dock.center(bounce_idx);
    let right_x = dock.center(total_tiles.saturating_sub(1));

    let bg = proof::wallpaper(1560, 878);
    let palette = Palette::of(
        Look {
            material: Material::PureObsidian,
            ..Default::default()
        },
        false,
    );
    let dx = (WIDTH - dock::WIDTH) / 2.;
    let dy = HEIGHT - dock::FLOOR;

    for i in 0..FRAMES {
        step_choreography(&mut dock, i, left_x, bounce_x, right_x);
        let frame = r.snapshot(WIDTH, HEIGHT, SCALE, |c| {
            c.image(&bg, 0., HEIGHT - 585., WIDTH, 585.);
            c.fill(0., 0., WIDTH, HEIGHT, 0., 0x050506, 0.46);
            c.local(dx, dy, 1., || dock.draw(c, palette, "8:39 PM"));
        })?;
        fs::write(
            dir.join(format!("dock_frame_{i:03}.png")),
            encode_png(&frame).ok_or("Could not encode dock PNG")?,
        )?;
    }
    Ok(())
}

fn smoothstep(t: f32) -> f32 {
    let u = t.clamp(0., 1.);
    u * u * (3. - 2. * u)
}

fn step_choreography(dock: &mut Dock, i: usize, left_x: f32, bounce_x: f32, right_x: f32) {
    match i {
        0..=4 => {
            dock.hover = None;
        }
        5..=33 => {
            let t = smoothstep((i - 5) as f32 / 28.);
            dock.hover = Some(left_x + (bounce_x - left_x) * t);
        }
        34 => {
            dock.hover = Some(bounce_x);
            dock.start(bounce_x, 140.);
        }
        35 => {
            dock.hover = Some(bounce_x);
        }
        36 => {
            dock.hover = Some(bounce_x);
            dock.finish(bounce_x, 140.);
        }
        37..=60 => {
            let t = smoothstep((i - 37) as f32 / 23.);
            dock.hover = Some(bounce_x + (right_x - bounce_x) * t);
        }
        _ => {
            dock.hover = None;
        }
    }
    dock.update(DT, false);
}
