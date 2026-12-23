//! The film: one evening at the lake in three styles. Sable is seen with a
//! camera that glides, Dither in hard cuts, and Focus without a move. It
//! begins close to the resting Notch and ends as a timer closes its ring.
use super::*;
use cast::{Beat, Desktop, DESK, FRAME};
use desk::{World, WORLDS};
use loops::{approve, dawn, dictation, grown, hang, quiet, taking, turning, typing};
use play::Play;
use sound::{Ring, Sound};
use stage::{Film, Shot, View};

/// Pixels to a unit where the whole desktop is seen.
const WHOLE: f32 = 1.5;
/// Everything is this much smaller in a draft.
fn small() -> f32 {
    if draft() {
        0.5
    } else {
        1.
    }
}
fn size() -> (usize, usize) {
    let k = WHOLE * small();
    ((DESK.0 * k) as usize, (DESK.1 * k) as usize)
}
/// A camera over the desktop that looks at the middle of this place, and
/// never past an edge.
fn over((x, y): (f32, f32), k: f32, moves: bool) -> View {
    let k = k.max(WHOLE);
    let part = WHOLE / k;
    let (w, h) = (DESK.0 * part, DESK.1 * part);
    View {
        x: (x - w / 2.).clamp(0., DESK.0 - w),
        y: (y - h / 2.).clamp(0., DESK.1 - h),
        k: k * small(),
        moves,
    }
}
/// Where the camera is at some moments: when, over what, and how near.
struct Glide(&'static [(f32, (f32, f32), f32)]);
impl Glide {
    /// It passes each place without stopping, and rests at both ends.
    fn at(&self, t: f32) -> View {
        let keys = self.0;
        let i = keys.iter().rposition(|k| k.0 <= t).unwrap_or(0);
        let i = i.min(keys.len() - 2);
        let long = keys[i + 1].0 - keys[i].0;
        let s = ((t - keys[i].0) / long).clamp(0., 1.);
        let through = |of: &dyn Fn(usize) -> f32| {
            let slope = |n: usize| {
                if n == 0 || n + 1 == keys.len() {
                    0.
                } else {
                    (of(n + 1) - of(n - 1)) / (keys[n + 1].0 - keys[n - 1].0) * long
                }
            };
            let (a, b, u, v) = (of(i), of(i + 1), slope(i), slope(i + 1));
            let (s2, s3) = (s * s, s * s * s);
            a * (2. * s3 - 3. * s2 + 1.)
                + u * (s3 - 2. * s2 + s)
                + b * (3. * s2 - 2. * s3)
                + v * (s3 - s2)
        };
        let k = through(&|n| keys[n].2.ln()).exp();
        over(
            (through(&|n| keys[n].1 .0), through(&|n| keys[n].1 .1)),
            k,
            true,
        )
    }
}
/// The film as far as it has been shot.
struct Reel {
    film: Film,
    frames: usize,
    sound: Sound,
}
impl Reel {
    fn now(&self) -> f32 {
        self.frames as f32 * FRAME
    }
    fn shoot(&mut self, seconds: f32, mut frame: impl FnMut(usize) -> Shot) {
        for n in 0..(seconds / FRAME).round() as usize {
            self.film.add(&frame(n));
            self.frames += 1
        }
    }
    /// Shoot a desktop as it goes through a play.
    fn follow(&mut self, d: &mut Desktop, play: &Play, seconds: f32) {
        self.shoot(seconds, |n| {
            play.frame(d, n);
            d.draw()
        })
    }
    /// A cue, so long after the shot that comes next has begun.
    fn cue(&mut self, after: f32, cue: (&str, &str), loud: f32, side: f32) {
        self.sound.play(self.now() + after, cue, loud, side)
    }
}

#[test]
#[ignore = "Writes the film and its sound"]
fn tour() {
    let land = lake();
    let (w, h) = size();
    let mut reel = Reel {
        film: Film::new("tour", w, h),
        frames: 0,
        sound: Sound::default(),
    };
    awake(&land, &mut reel);
    along_the_dock(&land, &mut reel);
    turn(&land, &mut reel, (World::Sable, World::Dither), 0.35);
    let dither = reel.now() - 1.;
    in_dither(&land, &mut reel);
    turn(&land, &mut reel, (World::Dither, World::Focus), 0.2);
    let focus = reel.now() - 1.;
    in_focus(&land, &mut reel);
    let last = home(&land, &mut reel);
    let end = reel.now();
    // Every world has a bed of its own: a step down, one up, and home.
    let (glass, pulse) = (Ring::of("glass", 947.), Ring::of("pulse", 879.));
    let soft = Ring::of("soft", 624.);
    let sound = &mut reel.sound;
    // The three rings are not equally loud. These bring them level.
    sound.lie((0., dither), &glass, 220., 0.0028);
    sound.lie((dither - 1., focus), &pulse, 196., 0.0023);
    sound.lie((focus - 1., last + 0.8), &soft, 246.9, 0.0072);
    sound.lie((last, end - 0.1), &glass, 220., 0.0028);
    reel.sound.save(&out().join("tour.wav"), end);
    reel.film.end()
}
/// Close to the hardware at dusk. A hand comes, the Notch opens, and the
/// camera steps back until the sun is in the picture.
fn awake(land: &land::Land, reel: &mut Reel) {
    const EYE: Glide = Glide(&[
        (0., (640., 0.), 5.),
        (2.3, (640., 0.), 4.5),
        (4., (640., 0.), 2.6),
        (5.6, (640., 0.), 2.2),
    ]);
    let mut d = quiet(land, World::Sable, WHOLE * small(), 14);
    let play = Play::from((716., 260.))
        .go((1.3, 2.2), (654., 15.))
        .act(2.45, |d| d.notch.state = State::Expanded)
        .go((3.1, 3.9), (756., 82.));
    reel.cue(2.45, ("glass", "listen"), 0.6, 0.);
    reel.shoot(5.6, |n| {
        let t = n as f32 * FRAME;
        play.frame(&mut d, n);
        d.look(land, EYE.at(t));
        let mut shot = d.draw();
        // It comes up out of the dark.
        shot.dim(t / 0.9);
        shot
    })
}
/// Along the Dock with the pointer, and up as a window grows out of it.
fn along_the_dock(land: &land::Land, reel: &mut Reel) {
    const EYE: Glide = Glide(&[
        (0., (800., 720.), 3.),
        (0.6, (770., 720.), 3.),
        (1.8, (440., 720.), 2.9),
        (2.8, (520., 720.), 2.6),
        (4.4, (560., 720.), 2.1),
    ]);
    let mut d = quiet(land, World::Sable, WHOLE * small(), 14);
    let first = d.dock.suite_count();
    let (last, look, far) = (d.icon(first + 4), d.icon(first), d.icon(0));
    let play = Play::from((last.0 + 60., last.1 - 60.))
        .go((0., 0.5), (last.0 + 6., last.1 + 4.))
        .slide((0.55, 1.75), (far.0, far.1 + 2.))
        .slide((1.8, 2.5), (look.0, look.1 + 3.))
        .act(2.75, move |d| d.look_at(first));
    reel.cue(2.75, ("glass", "submit"), 0.4, -0.15);
    reel.shoot(4.4, |n| {
        play.frame(&mut d, n);
        d.look(land, EYE.at(n as f32 * FRAME));
        d.draw()
    })
}
/// The whole desktop, as the light of the sun takes it from one world into
/// the next.
fn turn(land: &land::Land, reel: &mut Reel, (from, to): (World, World), wait: f32) {
    /// How far the light has come on the film's poster.
    const POSTER: f32 = 0.5;
    let k = WHOLE * small();
    let first = from == World::Sable;
    let [from, to] = [from, to].map(|world| quiet(land, world, k, 14).surfaces());
    let set = if first { "glass" } else { "pulse" };
    reel.cue(wait, (set, "answer_ready"), 0.6, 0.1);
    let at = |share: f32| {
        let mut shot = from.clone();
        if share > 0. {
            shot.blend(&to, dawn(grown(share), k))
        }
        shot
    };
    if first {
        at(POSTER).save(&out().join("tour-poster.png"))
    }
    reel.shoot(wait + 1.65, |n| at((n as f32 * FRAME - wait) / 1.2))
}
/// Three hard cuts: a sentence, an agent's question, and a wall of widgets.
fn in_dither(land: &land::Land, reel: &mut Reel) {
    let k = WHOLE * small();
    let mut d = Desktop::new(land, World::Dither, over((640., 0.), 3., false), size());
    d.notch.set_player(d.set.player.clone());
    d.settle(1.);
    reel.cue(0.15, ("pulse", "listen"), 0.6, 0.);
    reel.cue(3., ("pulse", "success"), 0.5, 0.);
    reel.follow(&mut d, &dictation(0.15, 0.16), 3.5);

    let mut d = quiet(land, World::Dither, k, 14);
    d.look(land, over((320., 372.), 3., false));
    let play = Play::from((330., 470.))
        .go((0., 0.45), (14., 372.))
        .act(0.55, |d| d.side.pull_out(SideView::Live))
        .go((0.85, 1.35), approve(land))
        .act(1.6, |d| d.side.pressed = d.side.over)
        .act(1.7, |d| {
            d.side.pressed = None;
            d.agents(Beat::Allowed)
        })
        .act(2.4, |d| d.agents(Beat::Finished));
    reel.cue(1.7, ("pulse", "submit"), 0.45, -0.4);
    reel.cue(2.4, ("pulse", "agent_done"), 0.6, -0.4);
    reel.follow(&mut d, &play, 3.3);

    let view = over((640., 358.), 2.3, false);
    let mut d = Desktop::new(land, World::Dither, view, size());
    hang(&mut d);
    d.leave(9 * 60 + 32);
    reel.follow(&mut d, &turning(0.3, 1), 2.3)
}
/// Without a move: a word is typed, a picture is taken, and time runs out.
fn in_focus(land: &land::Land, reel: &mut Reel) {
    let view = over((640., 336.), 2.1, false);
    let mut d = Desktop::new(land, World::Focus, view, size());
    (d.sided, d.docked) = (false, false);
    d.searching((270., 76.));
    d.settle(1.);
    reel.follow(&mut d, &typing(0.3, 1.75), 2.9);

    // The capture begins as the hand is already on its way.
    const LATE: usize = 26;
    let mut frame = taking(land, over((640., 0.), 1280. * WHOLE / 900., false), size());
    for n in 0..LATE {
        frame(n);
    }
    reel.cue(3.2 - LATE as f32 * FRAME, ("wood", "capture"), 0.7, 0.);
    reel.shoot(3.9, |n| frame(n + LATE));

    let mut d = quiet(land, World::Focus, WHOLE * small(), 2);
    d.look(land, over((1086., 518.), 4.2, false));
    reel.cue(2., ("wood", "timer_done"), 0.7, 0.);
    reel.follow(&mut d, &Play::default(), 3.3)
}
/// Back to where it began, and into the dark with the mark. Says when the
/// light has come back.
fn home(land: &land::Land, reel: &mut Reel) -> f32 {
    const LONG: f32 = 5.;
    let start = reel.now();
    let k = WHOLE * small();
    let [mut sable, _, mut focus] = WORLDS.map(|world| quiet(land, world, k, 2));
    // The timer that has just run out has run out in both.
    for d in [&mut sable, &mut focus] {
        d.settle(1.);
        d.pass(2);
        d.settle(2.)
    }
    let (from, to) = (focus.surfaces(), sable.surfaces());
    let mark = decode_png(include_bytes!(
        "../../../../docs/media/sable-lockup-dark.png"
    ));
    let mark = std::sync::Arc::new(mark.unwrap());
    reel.cue(0.3, ("glass", "answer_ready"), 0.6, 0.1);
    reel.cue(3.2, ("glass", "report_ready"), 0.55, 0.);
    reel.shoot(LONG, |n| {
        let t = n as f32 * FRAME;
        let mut shot = from.clone();
        shot.blend(&to, dawn(grown((t - 0.3) / 1.4), k));
        shot.dim(1. - (t - 2.7) / 0.8);
        let there = ((t - 3.2) / 0.5).clamp(0., 1.) * ((LONG - 0.1 - t) / 0.5).clamp(0., 1.);
        if there > 0. {
            sable.sign(&mut shot, &mark, (DESK.0 / 2., DESK.1 / 2.), 380., there)
        }
        shot
    });
    start + 0.8
}
