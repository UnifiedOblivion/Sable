//! The pictures that stand still.
use super::*;
use cast::{Desktop, DESK};
use desk::{World, WORLDS};
use stage::{Shot, View};

/// A desktop at work: the Hub open under the Notch, the agents beside it and
/// three widgets on the right.
fn busy(land: &land::Land, world: World, k: f32) -> Desktop {
    let size = ((DESK.0 * k) as usize, (DESK.1 * k) as usize);
    let mut d = Desktop::new(land, world, View::whole(k), size);
    d.furnish();
    d.notch.set_player(d.set.player.clone());
    d.notch.state = State::Expanded;
    d.side.pull_out(SideView::Live);
    d.settle(2.);
    // Over one of Sable's own tools, not somebody's app.
    let at = d.icon(3);
    d.point(Some(at));
    d.settle(1.);
    d
}
/// Where one world gives way to the next: how far a point is past a seam
/// that leans to the right and crosses the Dock behind this icon. `view` is
/// how the desktop is drawn.
fn past(d: &Desktop, icon: usize) -> impl Fn(f32, f32) -> f32 + Sync + use<> {
    const LEAN: f32 = 0.24;
    let (view, foot) = (d.view, DESK.1 - 43.);
    let (x, _, w, _) = d.dock.tile_rect(icon).unwrap();
    let x = d.dock_at().0 + x + w;
    move |px, py| {
        let (left, top) = (view.x + px / view.k, view.y + py / view.k);
        (left - x - (foot - top) * LEAN) * view.k + 0.5
    }
}
/// One desktop whose light passes through the three styles. What stands on
/// it stands in one place in all of them, so it goes on across the seams.
#[test]
#[ignore = "Writes the picture at the top of the page"]
fn hero() {
    let land = lake();
    let k = if draft() { 1.5 } else { 2.5 };
    let mut worlds = WORLDS.map(|world| busy(&land, world, k));
    let seams = [1, 7].map(|icon| past(&worlds[0], icon));
    let [mut all, dither, focus] = worlds.each_mut().map(Desktop::draw);
    all.blend(&dither, &seams[0]);
    all.blend(&focus, &seams[1]);
    all.save(&out().join("hero.png"))
}
/// The picture a link to the project shows: the mark and the name over the
/// same desktop, large enough to be read where it is shown small.
#[test]
#[ignore = "Writes the picture for links"]
fn social() {
    let land = lake();
    let (view, size) = region((0., 80.), (DESK.0, 640.), 1.);
    let mut worlds = WORLDS.map(|world| {
        let mut d = Desktop::new(&land, world, view, size);
        (d.sided, d.notched) = (false, false);
        d.widget(WidgetKind::Weather, WidgetSize::Small, 0, (1076., 170.));
        d.widget(WidgetKind::Timer, WidgetSize::Small, 0, (1076., 346.));
        d.settle(2.);
        d
    });
    // The seams stand further to the right here, and leave the name alone.
    let seams = [4, 8].map(|icon| past(&worlds[0], icon));
    let [mut all, dither, focus] = worlds.each_mut().map(Desktop::draw);
    let mark = decode_png(include_bytes!(
        "../../../../docs/media/sable-lockup-dark.png"
    ));
    worlds[0].sign(&mut all, &mark.unwrap().into(), (330., 330.), 520., 1.);
    all.blend(&dither, &seams[0]);
    all.blend(&focus, &seams[1]);
    all.save(&out().join("social-preview.png"))
}
/// The seven looks: the three styles, and Sable in each of its materials.
/// Each has a strip of the desktop with the same two widgets on it.
#[test]
#[ignore = "Writes the picture of the seven looks"]
fn looks() {
    use Material::*;
    const ALL: [(World, Material); 7] = [
        (World::Sable, LiquidGlass),
        (World::Sable, LightLiquidGlass),
        (World::Sable, DarkLiquidGlass),
        (World::Sable, PureObsidian),
        (World::Sable, PitchObsidian),
        (World::Dither, PitchObsidian),
        (World::Focus, LightLiquidGlass),
    ];
    let land = lake();
    let k = 1.4;
    let (view, size) = region((0., 190.), (DESK.0, 420.), k);
    let wide = DESK.0 / ALL.len() as f32;
    let step = widgets::SIDE + widgets::GAP;
    let mut all: Option<Shot> = None;
    for (i, (world, material)) in ALL.into_iter().enumerate() {
        let mut d = Desktop::dressed(&land, desk::Skin::of(world, material), view, size);
        (d.sided, d.docked, d.notched) = (false, false, false);
        let x = wide * i as f32 + (wide - widgets::SIDE) / 2.;
        d.widget(WidgetKind::Weather, WidgetSize::Small, 0, (x, 230.));
        d.widget(WidgetKind::Clock, WidgetSize::Small, 0, (x, 230. + step));
        d.settle(1.);
        let shot = d.draw();
        match &mut all {
            Some(all) => all.blend(&shot, |x, _| x - wide * i as f32 * k + 0.5),
            None => all = Some(shot),
        }
    }
    all.unwrap().save(&out().join("looks.png"))
}
fn region(at: (f32, f32), size: (f32, f32), k: f32) -> (View, (usize, usize)) {
    let view = View {
        x: at.0,
        y: at.1,
        k,
        moves: false,
    };
    (view, ((size.0 * k) as usize, (size.1 * k) as usize))
}
/// Six kinds of widget, a row of them in each style, and in each row another
/// of their faces.
#[test]
#[ignore = "Writes the gallery of widgets"]
fn faces() {
    use WidgetKind::*;
    const KINDS: [WidgetKind; 6] = [Clock, Weather, Timer, Media, System, Calendar];
    let land = lake();
    let k = 1.6;
    let step = widgets::SIDE + widgets::GAP;
    let (wide, high) = (step * 6. - widgets::GAP + 48., step * 3. + 28.);
    let at = ((DESK.0 - wide) / 2., 70.);
    let (view, size) = region(at, (wide, high), k);
    let mut all: Option<Shot> = None;
    for (row, world) in WORLDS.into_iter().enumerate() {
        let mut d = Desktop::new(&land, world, view, size);
        (d.sided, d.docked, d.notched) = (false, false, false);
        let y = at.1 + 20. + step * row as f32;
        for (i, kind) in KINDS.into_iter().enumerate() {
            let x = at.0 + 24. + step * i as f32;
            d.widget(kind, WidgetSize::Small, row as u8, (x, y))
        }
        d.settle(1.);
        let shot = d.draw();
        let seam = (y - widgets::GAP / 2. - at.1) * k;
        match &mut all {
            Some(all) => all.blend(&shot, |_, y| y - seam + 0.5),
            None => all = Some(shot),
        }
    }
    all.unwrap().save(&out().join("widget-faces.png"))
}
/// The Dock three times, with every mark an icon can have: in use, open,
/// starting, asking for its user, and an agent's state.
#[test]
#[ignore = "Writes the picture of the Dock's marks"]
fn marks() {
    let land = lake();
    let k = 2.;
    let (view, size) = region((230., 596.), (820., 124.), k);
    let mut all = Shot::new(size.0, size.1 * 3);
    for (row, world) in WORLDS.into_iter().enumerate() {
        let mut d = Desktop::new(&land, world, view, size);
        (d.sided, d.notched) = (false, false);
        d.work_on_dock();
        // The light under the one that starts is at its brightest then.
        d.settle(2.);
        let shot = d.draw();
        let from = row * shot.px.len();
        all.px[from..from + shot.px.len()].copy_from_slice(&shot.px)
    }
    all.save(&out().join("dock-marks.png"))
}
/// Search with files in it.
#[test]
#[ignore = "Writes the picture of Search with files"]
fn files() {
    let land = lake();
    let (view, size) = region((250., 80.), (780., 510.), 2.);
    let mut d = Desktop::new(&land, World::Dither, view, size);
    (d.sided, d.docked) = (false, false);
    d.searching((270., 76.));
    d.typed("shoreline");
    d.settle(1.5);
    d.draw().save(&out().join("files.png"))
}
#[test]
#[ignore = "Writes the pictures of the three styles"]
fn styles() {
    let land = lake();
    for world in WORLDS {
        let shot = busy(&land, world, 1.5).draw();
        shot.save(&out().join(format!("styles-{}.png", world.name())))
    }
}
