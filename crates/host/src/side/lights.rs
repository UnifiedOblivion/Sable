//! The signs: one for each thing at work, in the light patterns the Notch and
//! the Dock use. Here they stand on the body itself, without a tile round
//! each, and their lights lie on whole pixels.
//!
//! What waits for the owner is the one solid thing in the column. All else is
//! drawn in lines of light, so it is found without reading.
use super::*;

const SIDE: usize = 9;
type Grid = [u8; SIDE * SIDE];
/// How long a sign takes to turn into the next, in seconds.
pub(super) const TURN: f32 = 0.36;

/// Which lights change first. The same order everywhere, so a sign that turns
/// back goes the way it came.
fn order(i: usize) -> f32 {
    const TILE: [[u8; 3]; 3] = [[0, 5, 2], [7, 3, 8], [4, 1, 6]];
    f32::from(TILE[i / SIDE % 3][i % SIDE % 3]) / 9.
}
/// A sign on its way to another. A light that has just changed is bright.
fn turned(from: &Grid, to: &Grid, t: f32) -> Grid {
    std::array::from_fn(|i| {
        let since = t * 1.35 - order(i);
        match since {
            s if s <= 0. => from[i],
            s if s < 0.18 && from[i] != to[i] && from[i].max(to[i]) > 5 => 15,
            _ => to[i],
        }
    })
}
/// The part of a sign that is lit yet, while it comes or goes.
fn partly(grid: &Grid, part: f32) -> Grid {
    std::array::from_fn(|i| if order(i) < part { grid[i] } else { 0 })
}

/// What one mark in the closed tab looks like now. Two marks with the same
/// key draw the same pixels.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum MarkKey {
    /// A sign, by its lights.
    Lights(Tone, bool, Grid),
    /// A drawn emblem or the sphere, by its clock.
    Drawn(Tone, Option<u32>),
    /// A countdown's ring, by the steps left on it.
    Ring(u32),
}
/// How a mark is drawn where it stands.
#[derive(Clone, Copy)]
pub(super) struct Pose {
    pub at: (f32, f32),
    /// The width asked for. A sign takes the nearest that gives each of its
    /// lights whole pixels.
    pub size: f32,
    /// How much of it is lit: nought is gone, one is there.
    pub part: f32,
    /// In a row the lights that are off show too.
    pub row: bool,
    /// It is on its way, and may stand between pixels.
    pub free: bool,
}

impl Tone {
    /// The light of this state: the colours of the Notch's tiles on a dark
    /// body, and deep ones that read on a pale sheet.
    fn light(self, tint: Option<u32>, pale: bool) -> u32 {
        let (dark, light) = match self {
            Self::Working => (0x80c6ff, 0x1c5f9e),
            Self::Waiting => (0xffbf45, 0xffb224),
            Self::Failed => (0xff5962, 0xc01f38),
            Self::Done => (0x40dc9c, 0x067a51),
            Self::Timer => (0xffb448, 0x9a4b06),
            Self::Idle | Self::Left => (0xa3abbd, 0x5a6274),
        };
        match tint.filter(|_| matches!(self, Self::Working | Self::Done)) {
            Some(tint) if pale => mix(tint, 0, 0.35),
            Some(tint) => tint,
            None if pale => light,
            None => dark,
        }
    }
}

impl Side {
    fn grid(&self, tone: Tone) -> Option<Grid> {
        if matches!(tone, Tone::Idle | Tone::Left) {
            // One line, at rest: neither a tick nor a cross.
            return Some(std::array::from_fn(|i| {
                let (x, y) = (i % SIDE, i / SIDE);
                if y == SIDE / 2 && (2..SIDE - 2).contains(&x) {
                    13
                } else {
                    0
                }
            }));
        }
        let status = tone.status()?;
        Some(Signal::agent(status).frame_lights(self.mark_time(tone), 0.))
    }
    /// The lights of a mark, part of the way from its last state.
    fn lights_of(&self, tone: Tone, seat: &Seat) -> Option<Grid> {
        let to = self.grid(tone)?;
        match seat.from.filter(|_| seat.turn < 1.) {
            Some(was) => Some(turned(
                &self.grid(was).unwrap_or([0; SIDE * SIDE]),
                &to,
                seat.turn,
            )),
            None => Some(to),
        }
    }
    pub(super) fn mark_key(&self, item: &Item, seat: &Seat) -> MarkKey {
        let tone = item.rail_tone();
        match &item.target {
            &Target::Timer(_, due, total) => MarkKey::Ring(self.arc(due, total)),
            Target::Agent(_) | Target::Ask if self.signal.enabled => {
                let grid = self.lights_of(tone, seat);
                MarkKey::Lights(tone, item.fresh, grid.unwrap_or([0; SIDE * SIDE]))
            }
            _ => MarkKey::Drawn(tone, self.mark_time(tone).map(f32::to_bits)),
        }
    }
    /// One mark: the sign of an agent's state, a countdown's ring, or the
    /// sphere where Sable itself is at work.
    pub(super) fn mark(&self, c: &Canvas, skin: Palette, item: &Item, seat: &Seat, pose: Pose) {
        if pose.part <= 0. {
            return;
        }
        let (x, y) = pose.at;
        let tone = if pose.row {
            item.tone
        } else {
            item.rail_tone()
        };
        // A drawn mark opens and closes about its middle.
        let grown = |draw: &dyn Fn()| {
            if pose.part >= 1. {
                return draw();
            }
            c.stretch(x, y, pose.part, pose.part, draw)
        };
        match &item.target {
            &Target::Timer(_, due, total) => grown(&|| {
                let hue = Tone::Timer.light(None, skin.light);
                let r = (pose.size * 0.4).round();
                let ring = RingGauge {
                    x: if pose.free { x } else { c.snap(x) },
                    y: if pose.free { y } else { c.snap(y) },
                    r,
                    width: (r * 0.26).max(2.),
                    value: self.arc(due, total) as f32 / ARC,
                    done: 0.,
                };
                c.ring_gauge(ring, None, hue, skin)
            }),
            Target::Research => grown(&|| {
                use voice::research::Step;
                let sphere = Sphere {
                    state: match self.step {
                        Some(Step::Writing) => SphereState::Thinking,
                        _ => SphereState::Searching,
                    },
                    ..Default::default()
                };
                let (left, top) = (x - pose.size / 2., y - pose.size / 2.);
                let time = self.mark_time(Tone::Working);
                c.sphere((left, top), pose.size, sphere, time, self.tint, skin)
            }),
            Target::Agent(_) | Target::Ask if !self.signal.enabled => {
                let turn = (seat.turn * 2. - 1.).abs();
                let tone = seat.from.filter(|_| seat.turn < 0.5).unwrap_or(tone);
                let s = pose.part * if seat.turn < 1. { turn } else { 1. };
                let Some(status) = tone.status() else {
                    let (w, ink) = (pose.size * 0.5 * s, tone.light(None, skin.light));
                    return c.fill(x - w / 2., y - 1., w, 2., 1., ink, 1.);
                };
                c.stretch(x, y, s, s, || {
                    let half = pose.size / 2.;
                    let time = self.mark_time(tone);
                    c.emblem(status, x - half, y - half, pose.size, time, self.quiet)
                })
            }
            Target::Agent(_) | Target::Ask => self.sign(c, skin, (tone, item.fresh), seat, pose),
        }
    }
    fn sign(
        &self,
        c: &Canvas,
        skin: Palette,
        (tone, fresh): (Tone, bool),
        seat: &Seat,
        pose: Pose,
    ) {
        let Some(grid) = self.lights_of(tone, seat) else {
            return;
        };
        let grid = if pose.part < 1. {
            partly(&grid, pose.part)
        } else {
            grid
        };
        // A sign is a picture of a state and keeps its colours, as the tiles
        // in the Notch do.
        let _own = c.own_colours();
        let _ink = c.pale_scope(false);
        let pale = skin.light;
        let side = SIDE as f32;
        let cell = if pose.free {
            pose.size / side
        } else {
            (pose.size / side / c.px).round().max(1.) * c.px
        };
        let size = cell * side;
        let set = |v: f32| if pose.free { v } else { c.snap(v) };
        let (x, y) = (set(pose.at.0 - size / 2.), set(pose.at.1 - size / 2.));

        let solid = |tone: Tone| tone == Tone::Waiting && !self.quiet;
        let was = seat.from.filter(|_| seat.turn < 1.);
        let plate = match (was.is_some_and(solid), solid(tone)) {
            (true, true) => 1.,
            (false, true) => (seat.turn * 1.4).min(1.),
            (true, false) => (1. - seat.turn * 1.4).max(0.),
            _ => 0.,
        } * pose.part;
        if plate > 0. {
            return self.call(c, (x, y, size), (cell, pose.row), plate, &grid, skin);
        }
        let ink = tone.light(self.lamp, pale);
        // What has been done a while steps back.
        let strong = match tone {
            Tone::Done if !fresh => 0.62,
            _ => 1.,
        };
        let dots = skin.dither <= 0. && !skin.contrast && cell / c.px >= 3.;
        if !dots && !pale && self.shine > 0. && pose.row && skin.dither <= 0. {
            c.glow(
                x + size / 2.,
                y + size / 2.,
                size,
                size,
                ink,
                0.1 * self.shine,
            )
        }
        // From three pixels up the lights that are off stand apart. Those
        // that are lit touch, so a line of them reads as a line.
        let apart = if cell / c.px >= 3. { c.px } else { 0. };
        for (i, &level) in grid.iter().enumerate() {
            let gap = if level > 0 { 0. } else { apart };
            let mark = cell - gap;
            let at = (
                x + (i % SIDE) as f32 * cell + gap / 2.,
                y + (i / SIDE) as f32 * cell + gap / 2.,
            );
            let at = if pose.free {
                at
            } else {
                (c.snap(at.0 - gap / 2.), c.snap(at.1 - gap / 2.))
            };
            let power = f32::from(level) / 15.;
            let (n, a) = if level > 0 {
                let hot = if pale { ink } else { mix(ink, 0xffffff, 0.7) };
                let n = mix(ink, hot, (power - 0.66).max(0.) * 1.6);
                (n, (0.3 + 0.7 * power) * strong)
            } else if pose.row && apart > 0. {
                (if pale { 0x101a3c } else { 0xffffff }, 0.07 * pose.part)
            } else {
                continue;
            };
            if dots {
                let r = mark / 2.;
                c.disc(at.0 + r, at.1 + r, r, r, n, a)
            } else {
                c.fill(at.0, at.1, mark, mark, 0., n, a)
            }
        }
    }
    /// What waits for the owner: a solid plate of light with the mark cut
    /// into it. The ring of the sign's own pattern is how it breathes.
    fn call(
        &self,
        c: &Canvas,
        (x, y, size): (f32, f32, f32),
        (cell, row): (f32, bool),
        t: f32,
        grid: &Grid,
        skin: Palette,
    ) {
        let (mx, my) = (x + size / 2., y + size / 2.);
        let half = (size / 2. + 2.) * (0.4 + 0.6 * t);
        let breath = f32::from(grid[SIDE * 4]) / 15.;
        let ink = Tone::Waiting.light(None, skin.light);
        let r = if skin.dither > 0. {
            half * 0.25
        } else {
            half * 0.52
        };
        let (l, w) = (mx - half, half * 2.);
        // The strip is too narrow for it: there it would only be cut.
        let shines = row && !skin.light && !skin.contrast && skin.dither <= 0. && !skin.focus;
        if self.shine > 0. && shines {
            c.glow(mx, my, w * 0.9, w * 0.9, ink, 0.2 * self.shine * breath * t)
        }
        c.fill(l, my - half, w, w, r, ink, (0.78 + 0.22 * breath) * t);
        // A stroke and a point, as wide as two lights.
        let bar = 2. * (cell * 0.75 / c.px).round().max(1.) * c.px;
        let tall = (cell * 5. / c.px).round() * c.px;
        let gap = (cell * 1.2 / c.px).round() * c.px;
        let top = my - (tall + gap + bar) / 2.;
        let top = if t < 1. { top } else { c.snap(top) };
        let round = if skin.dither > 0. { 0. } else { bar / 2. };
        let dark = 0x1b1204;
        c.fill(mx - bar / 2., top, bar, tall, round, dark, t);
        c.fill(mx - bar / 2., top + tall + gap, bar, bar, round, dark, t)
    }
    /// The small cell that stands for a sub-agent.
    pub(super) fn cell(&self, c: &Canvas, skin: Palette, tone: Tone, (x, y): (f32, f32)) {
        let _own = c.own_colours();
        let _ink = c.pale_scope(false);
        let n = tone.light(self.lamp, skin.light);
        let (x, y) = (c.snap(x), c.snap(y));
        let r = if skin.dither > 0. { 0. } else { 3. };
        let opacity = self
            .mark_time(tone)
            .map_or(0.95, |t| 0.75 + 0.2 * (t * std::f32::consts::PI).cos());
        c.fill(x, y, 6., 6., r, n, opacity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_sign_turns_into_the_next_one_light_at_a_time() {
        let lit = |tone: Tone| Signal::agent(tone.status().unwrap()).frame_lights(None, 0.);
        let (from, to) = (lit(Tone::Working), lit(Tone::Done));
        assert_eq!(turned(&from, &to, 0.), from);
        assert_eq!(turned(&from, &to, 1.), to);
        let half = turned(&from, &to, 0.5);
        assert!(half != from && half != to && half.iter().any(|v| *v > 8));
        assert_eq!(partly(&to, 0.), [0; 81]);
        assert_eq!(partly(&to, 1.), to);
    }
}
