//! The pictures that stand still.
use super::*;
use cast::{Desktop, DESK};
use desk::{World, WORLDS};
use stage::View;

/// A desktop at work: the Hub open under the Notch, the agents beside it and
/// three widgets on the right.
fn busy(land: &land::Land, world: World, k: f32) -> Desktop {
    let size = ((DESK.0 * k) as usize, (DESK.1 * k) as usize);
    let mut d = Desktop::new(land, world, View::whole(k), size);
    let (x, y) = (DESK.0 - widgets::LONG - 24., 84.);
    let step = widgets::SIDE + widgets::GAP;
    d.widget(WidgetKind::Weather, WidgetSize::Medium, 0, (x, y));
    d.widget(WidgetKind::Clock, WidgetSize::Small, 0, (x, y + step));
    d.widget(WidgetKind::Battery, WidgetSize::Small, 0, (x + step, y + step));
    d.widget(WidgetKind::Timer, WidgetSize::Medium, 0, (x, y + 2. * step));
    d.notch.set_player(d.set.player.clone());
    d.notch.state = State::Expanded;
    d.side.pull_out(SideView::Live);
    d.settle(2.);
    let tile = d.dock.suite_count() + 1;
    let at = d.icon(tile);
    d.point(Some(at));
    d.settle(1.);
    d
}
/// Where one world gives way to the next: how far a point is past a seam
/// that leans to the right and crosses the middle of the desktop at `x`.
/// `k` is how large the desktop is drawn.
pub fn past(x: f32, k: f32) -> impl Fn(f32, f32) -> f32 + Sync {
    const LEAN: f32 = 0.24;
    move |px, py| px - (x + (DESK.1 / 2. - py / k) * LEAN) * k + 0.5
}
/// One desktop whose light passes through the three styles. What stands on
/// it stands in one place in all of them, so it goes on across the seams.
#[test]
#[ignore = "Writes the picture at the top of the page"]
fn hero() {
    let land = lake();
    let k = if draft() { 1.5 } else { 2.5 };
    let [mut all, dither, focus] = WORLDS.map(|world| busy(&land, world, k).draw());
    all.blend(&dither, past(DESK.0 * 0.345, k));
    all.blend(&focus, past(DESK.0 * 0.655, k));
    all.save(&out().join("hero.png"))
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
