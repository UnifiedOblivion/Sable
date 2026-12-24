//! The pictures that move, each a film with nothing lost. The script packs
//! them for the page.
use super::*;
use crate::side::Hit;
use cast::{Beat, Desktop, DESK, FRAME};
use desk::{World, WORLDS};
use play::Play;
use stage::{Film, Shot, View};

/// How far a point is inside a circle of this radius round the sun, for the
/// light that takes one world into the next.
pub fn dawn(radius: f32, k: f32) -> impl Fn(f32, f32) -> f32 + Sync {
    let x = DESK.0 / 2. + land::SUN.0 * DESK.1;
    let y = (land::HORIZON - land::SUN.1) * DESK.1;
    move |px, py| (radius - (px / k - x).hypot(py / k - y)) * k + 0.5
}
/// The circle's radius a share of the way: it grows slowly at first, so that
/// the eye finds it.
pub fn grown(share: f32) -> f32 {
    const ALL: f32 = 810.;
    let t = share.clamp(0., 1.);
    ALL * t * t * (3. - 2. * t)
}
/// Where the pointer has to go to say yes to the first agent.
pub fn approve(land: &land::Land) -> (f32, f32) {
    let mut d = Desktop::new(land, World::Sable, View::whole(0.1), (128, 72));
    d.side.pull_out(SideView::Live);
    d.settle(1.5);
    d.spot(Hit::Decide(0, true)).unwrap()
}
/// A desktop at rest with three widgets on it, and a session of focus that
/// has this many seconds to run.
pub fn quiet(land: &land::Land, world: World, k: f32, left: u64) -> Desktop {
    let size = ((DESK.0 * k) as usize, (DESK.1 * k) as usize);
    let mut d = Desktop::new(land, world, View::whole(k), size);
    d.furnish();
    d.notch.set_player(d.set.player.clone());
    d.leave(left);
    d.settle(2.);
    d
}

/// The heart of the page. One hand opens the Notch, runs along the Dock and
/// looks into a window, and says yes to an agent; then a timer runs out.
/// Meanwhile the light of the sun takes the desktop from one style to the
/// next, and back to where it began.
#[test]
#[ignore = "Writes the film at the heart of the page"]
fn motion() {
    const LONG: f32 = 16.;
    /// When the light sets out, and how long it takes.
    const DAWNS: [f32; 3] = [6.9, 11.7, 15.];
    const TAKES: f32 = 0.95;
    let land = lake();
    let k = if draft() { 0.75 } else { 1. };
    let mut worlds = WORLDS.map(|world| quiet(&land, world, k, 14));
    let home = (846., 520.);
    let yes = approve(&land);
    let first = worlds[0].dock.suite_count();
    let (last, look) = (worlds[0].icon(first + 4), worlds[0].icon(first));
    let far = worlds[0].icon(0);
    let play = Play::from(home)
        .go((0.25, 0.95), (668., 17.))
        .act(1.15, |d| d.notch.state = State::Expanded)
        .go((1.45, 2.1), (756., 82.))
        .go((2.75, 3.45), (last.0 + 8., last.1 + 4.))
        .act(3., |d| d.notch.state = State::Rest)
        .slide((3.55, 4.5), (far.0, far.1 + 2.))
        .slide((4.55, 5.2), (look.0, look.1 + 3.))
        .act(5.5, move |d| d.look_at(first))
        .go((6.85, 7.6), (14., 372.))
        .act(6.95, Desktop::look_away)
        .act(7.8, |d| d.side.pull_out(SideView::Live))
        .go((8.5, 9.1), yes)
        .act(9.45, |d| d.side.pressed = d.side.over)
        .act(9.57, |d| {
            d.side.pressed = None;
            d.agents(Beat::Allowed)
        })
        .act(10.6, |d| d.agents(Beat::Finished))
        .go((11.3, 12.2), home)
        .act(11.75, |d| d.side.open = false);
    // The first world as it was before anything happened, to end on.
    let mut again = quiet(&land, World::Sable, k, 14);
    again.point(Some(home));
    let start = again.surfaces();
    let mut film = Film::new("sable-motion", start.w, start.h);
    for n in 0..(LONG / FRAME).round() as usize {
        let t = n as f32 * FRAME;
        for d in &mut worlds {
            play.frame(d, n)
        }
        let now = DAWNS.iter().filter(|at| **at + TAKES <= t).count();
        let mut shot = shown(&mut worlds, now, &start);
        if let Some(at) = DAWNS.get(now).filter(|at| **at < t) {
            let next = shown(&mut worlds, now + 1, &start);
            shot.blend(&next, dawn(grown((t - at) / TAKES), k))
        }
        worlds[0].draw_pointer(&mut shot);
        film.add(&shot)
    }
    film.end()
}
fn shown(worlds: &mut [Desktop; 3], which: usize, start: &Shot) -> Shot {
    match worlds.get_mut(which) {
        Some(d) => d.surfaces(),
        None => start.clone(),
    }
}

/// Part of a desktop, from this corner and this large in its units, so many
/// pixels to a unit.
fn part(at: (f32, f32), size: (f32, f32), k: f32) -> (View, (usize, usize)) {
    let k = if draft() { k * 0.6 } else { k };
    let even = |v: f32| (v * k / 2.).round() as usize * 2;
    let view = View {
        x: at.0,
        y: at.1,
        k,
        moves: false,
    };
    (view, (even(size.0), even(size.1)))
}
/// Films one desktop. What breathes on its own is not where it was at the
/// end, so the last frames melt into the first.
fn take(name: &str, d: &mut Desktop, play: &Play, seconds: f32) {
    record(name, seconds, |n| {
        play.frame(d, n);
        d.draw()
    })
}
fn record(name: &str, seconds: f32, mut frame: impl FnMut(usize) -> Shot) {
    const MELT: usize = 16;
    let all = (seconds / FRAME).round() as usize;
    let first = frame(0);
    let mut film = Film::new(name, first.w, first.h);
    film.add(&first);
    for n in 1..all {
        let mut shot = frame(n);
        if n + MELT > all {
            let share = (n + MELT - all) as f32 / (MELT + 1) as f32;
            shot.blend(&first, |_, _| share)
        }
        film.add(&shot)
    }
    film.end()
}
/// The Dock rises under the pointer like water, and a window grows out of
/// its icon.
#[test]
#[ignore = "Writes the Dock's loop"]
fn dock() {
    let land = lake();
    let (view, size) = part((196., 356.), (888., 364.), 1.4);
    let mut d = Desktop::new(&land, World::Sable, view, size);
    d.sided = false;
    d.settle(1.);
    let first = d.dock.suite_count();
    let (last, look, far) = (d.icon(first + 4), d.icon(first), d.icon(0));
    let away = (1110., 500.);
    let play = Play::from(away)
        .go((0.1, 0.75), (last.0 + 6., last.1 + 4.))
        .slide((0.8, 1.8), (far.0, far.1 + 2.))
        .slide((1.85, 2.6), (look.0, look.1 + 3.))
        .act(2.9, move |d| d.look_at(first))
        .go((4.3, 5.), away)
        .act(4.4, Desktop::look_away);
    take("dock", &mut d, &play, 5.6)
}
/// The Notch opens and hears a sentence, word by word.
#[test]
#[ignore = "Writes the Notch's loop"]
fn notch() {
    let land = lake();
    let (view, size) = part((300., 0.), (680., 384.), 1.8);
    let mut d = Desktop::new(&land, World::Dither, view, size);
    (d.sided, d.docked) = (false, false);
    d.settle(1.);
    let play = dictation(0.4, 0.2).act(4.75, Desktop::heard);
    take("notch", &mut d, &play, 5.8)
}
/// A sentence said to the Notch from this moment on, with so long to a word.
pub fn dictation(from: f32, pace: f32) -> Play {
    const SAID: &str = "Ferry at nine, lunch by the water, then we walk the north shore.";
    let ends: Vec<usize> = SAID
        .match_indices(' ')
        .map(|at| at.0)
        .chain([SAID.len()])
        .collect();
    let mut play = Play::default().act(from, |d| d.hears("", ""));
    for (i, end) in ends.iter().copied().enumerate() {
        // The last two words are still being weighed.
        let sure = if i < 2 { 0 } else { ends[i - 2] };
        play = play.act(from + 0.55 + pace * i as f32, move |d| {
            d.hears(&SAID[..sure], SAID[sure..end].trim_start())
        })
    }
    let said = from + 0.55 + pace * ends.len() as f32;
    play.act(said + 0.15, |d| d.hears(SAID, ""))
        .act(said + 0.6, |d| d.notch.mood = avatar::Mood::Thinking)
}
/// An agent asks, is told yes, and is done.
#[test]
#[ignore = "Writes the Side Notch's loop"]
fn side_notch() {
    let land = lake();
    let (view, size) = part((0., 170.), (620., 380.), 1.9);
    let mut d = Desktop::new(&land, World::Focus, view, size);
    d.docked = false;
    d.settle(1.);
    let home = (450., 500.);
    let play = Play::from(home)
        .go((0.15, 0.85), (14., 372.))
        .act(1.1, |d| d.side.pull_out(SideView::Live))
        .go((1.7, 2.3), approve(&land))
        .act(2.6, |d| d.side.pressed = d.side.over)
        .act(2.72, |d| {
            d.side.pressed = None;
            d.agents(Beat::Allowed)
        })
        .act(3.7, |d| d.agents(Beat::Finished))
        .go((4.4, 5.1), home)
        .act(4.85, |d| d.side.open = false)
        .act(5.5, |d| d.agents(Beat::Asks));
    take("side-notch", &mut d, &play, 6.)
}
/// Search finds as it is typed.
#[test]
#[ignore = "Writes Search's loop"]
fn search() {
    let land = lake();
    let (view, size) = part((250., 80.), (780., 510.), 1.5);
    let mut d = Desktop::new(&land, World::Sable, view, size);
    (d.sided, d.docked) = (false, false);
    d.searching((270., 76.));
    d.settle(1.);
    let play = typing(0.5, 2.3).act(4.2, |d| d.typed(""));
    take("search", &mut d, &play, 5.1)
}
/// A word is typed from one moment on, never quite evenly, and from another
/// on the arrow key goes down the list.
pub fn typing(from: f32, then: f32) -> Play {
    const WORD: &str = "shoreline";
    let after = [0., 0.14, 0.25, 0.41, 0.52, 0.66, 0.75, 0.86, 1.];
    let mut play = Play::default();
    for (end, after) in (1..=WORD.len()).zip(after) {
        play = play.act(from + after, move |d| d.typed(&WORD[..end]))
    }
    for i in 0..3 {
        play = play.act(then + 0.3 * i as f32, move |d| {
            if let Some((bar, _)) = &mut d.search {
                bar.select(i + 1)
            }
        })
    }
    play
}
/// Each widget turns to another of its faces, and a timer runs out.
#[test]
#[ignore = "Writes the widgets' loop"]
fn widgets() {
    let (view, size) = part((WALL.0 - 44., WALL.1 - 40.), (780., 420.), 1.55);
    let mut d = Desktop::new(&lake(), World::Dither, view, size);
    hang(&mut d);
    let play = turning(0.6, 1)
        .and(turning(3.5, 0))
        .act(4.9, |d| d.leave(4));
    take("widgets", &mut d, &play, 6.)
}
/// Where six widgets hang close together, and what they are. A session of
/// focus has three seconds left.
pub const WALL: (f32, f32) = (294., 190.);
pub fn hang(d: &mut Desktop) {
    use WidgetKind::*;
    (d.sided, d.docked) = (false, false);
    let ((x, y), side) = (WALL, widgets::SIDE + widgets::GAP);
    let long = widgets::LONG + widgets::GAP;
    d.widget(Clock, WidgetSize::Small, 0, (x, y));
    d.widget(Weather, WidgetSize::Medium, 0, (x + side, y));
    d.widget(Battery, WidgetSize::Small, 0, (x + side + long, y));
    d.widget(Timer, WidgetSize::Medium, 0, (x, y + side));
    d.widget(System, WidgetSize::Small, 0, (x + long, y + side));
    d.widget(Calendar, WidgetSize::Small, 0, (x + long + side, y + side));
    d.leave(3);
    d.settle(2.)
}
/// All of them but the timer turn to this face, one after another.
pub fn turning(from: f32, face: u8) -> Play {
    let turns = [1, 0, 2, 4, 5].into_iter().enumerate();
    turns.fold(Play::default(), |play, (i, which)| {
        play.act(from + 0.25 * i as f32, move |d| d.wear(which, face))
    })
}
/// A piece of the desktop is taken, and flies into the Notch.
#[test]
#[ignore = "Writes Capture's loop"]
fn capture() {
    let (view, size) = part((190., 0.), (900., 506.), 1.4);
    record("capture", 5.8, taking(&lake(), view, size))
}
/// The frames of a capture, one after another.
pub fn taking(
    land: &land::Land,
    view: View,
    size: (usize, usize),
) -> impl FnMut(usize) -> Shot + use<> {
    use ::capture::overlay::{still_at, Mods, Scene};
    use ::capture::{flight, Frame, Monitor, Rect};
    use std::time::{Duration, Instant};
    /// The overlay's own time to come up, and a picture's to fly.
    const DIM: f32 = 0.13;
    const FLIES: f32 = 0.44;
    /// It is called, the button goes down and up again, and Copy is chosen.
    const UP: f32 = 0.7;
    const DOWN: f32 = 1.15;
    const LET: f32 = 2.1;
    const CHOSEN: f32 = 3.2;
    let k = view.k;
    let mut d = Desktop::new(land, World::Focus, view, size);
    (d.sided, d.docked) = (false, false);
    d.notch.set_player(d.set.player.clone());
    d.settle(1.);
    let area = Rect {
        l: 0,
        t: 0,
        r: size.0 as i32,
        b: size.1 as i32,
    };
    let frame = Frame::new(area, d.surfaces().px).unwrap();
    let dress = d.skin.capture();
    let fresh = |(x, y): (i32, i32)| {
        let screen = Monitor {
            rect: area,
            work: area,
            scale: k,
            hmon: 0,
        };
        let mut s = Scene::new(vec![screen], vec![], ::capture::Intent::Capture, x, y);
        s.look = dress;
        s
    };
    let px = move |at: (f32, f32)| {
        let (x, y) = view.at(at);
        (x.round() as i32, y.round() as i32)
    };
    let (from, to) = ((478., 218.), (902., 432.));
    const FREE: Mods = Mods {
        shift: false,
        alt: true,
    };
    // Try it once, to know where the button comes up.
    let copy = {
        let (mut s, a, b) = (fresh(px(from)), px(from), px(to));
        s.down(a.0, a.1);
        s.moved(b.0, b.1, FREE);
        s.up(b.0, b.1);
        let (x, y) = s.bar().unwrap().buttons[0].1.center();
        (x as f32 / k + view.x, y as f32 / k + view.y)
    };
    let home = (430., 440.);
    let hand = Play::from(home)
        .go((0.2, 1.05), from)
        .go((1.2, 2.05), to)
        .go((2.35, 2.95), copy)
        .go((3.8, 4.6), home);
    let said = Play::default()
        .act(CHOSEN + FLIES, |d| {
            d.notch.notice = Some("Copied".into());
            d.notch.notice_age = 0.;
            d.notch.state = State::Glance
        })
        .act(5., |d| {
            d.notch.notice = None;
            d.notch.state = State::Rest
        });
    let taken = {
        let ((l, t), (r, b)) = (px(from), px(to));
        Rect { l, t, r, b }
    };
    let picture = std::sync::Arc::new(frame.crop(taken).unwrap());
    let keeper = {
        let (w, h) = State::Glance.size();
        let ((l, t), (r, b)) = (
            px((DESK.0 / 2. - w / 2., 0.)),
            px((DESK.0 / 2. + w / 2., h)),
        );
        Rect { l, t, r, b }
    };
    let mut scene = fresh(px(home));
    // The overlay times what moves in it by the PC's clock. A film has its
    // own, so each move is timed from the moment it began in both.
    let mut mark = (Instant::now(), 0.);
    move |n| {
        let t = n as f32 * FRAME;
        said.frame(&mut d, n);
        let at = hand.at(t).unwrap();
        d.pointer = Some(at);
        let mut shot = d.surfaces();
        let on = |at: f32| (at / FRAME).round() as usize == n;
        if (UP..CHOSEN + DIM).contains(&t) {
            let (x, y) = px(at);
            let before = (scene.hot(), scene.bar().is_some());
            scene.moved(x, y, FREE);
            if on(DOWN) {
                scene.down(x, y);
            }
            if on(LET) {
                scene.up(x, y);
            }
            if before != (scene.hot(), scene.bar().is_some()) {
                mark = (Instant::now(), t)
            }
            let now = mark.0 + Duration::from_secs_f32((t - mark.1).max(0.));
            let over = still_at(&scene, &frame, Some(now)).unwrap();
            let over = Shot {
                w: size.0,
                h: size.1,
                px: over.pixels,
            };
            let there = ((t - UP) / DIM).min((CHOSEN + DIM - t) / DIM);
            shot.blend(&over, |_, _| there)
        }
        if (CHOSEN..CHOSEN + FLIES).contains(&t) {
            let pose = flight::pose(taken, keeper, (t - CHOSEN) / FLIES);
            d.fly(&mut shot, &picture, pose)
        }
        if !(UP..CHOSEN + DIM).contains(&t) {
            d.draw_pointer(&mut shot)
        }
        shot
    }
}
