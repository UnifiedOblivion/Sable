//! Gauges for widgets, timers and transfers: a ring, a rule of ticks, bars
//! and a trace of what a reading has been.
//!
//! Each has three drawings. In Sable it is a tube of light in glass, in
//! Dither marks that wait and marks that are lit, and in Focus a plain line.
//! They take a value and a phase. They own no clock: with no phase they hold
//! a finished still, and equal values draw equal pictures.
use super::board::{soft, streak, unit, Board, Inks};
use super::halftone::{threshold, Nib};
use super::*;
use std::f32::consts::TAU;

/// A round gauge about (x, y), in the canvas's units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RingGauge {
    pub x: f32,
    pub y: f32,
    /// To the middle of the band.
    pub r: f32,
    pub width: f32,
    /// How much of the way round it has come, nought to one.
    pub value: f32,
    /// How far it has closed into a check. Bring the value to one first,
    /// then run this over about 0.4 s, and fade the figure inside the ring by
    /// `1. - 2. * done`.
    pub done: f32,
}
impl RingGauge {
    /// How far the light of the head reaches past `r`. Leave this much room.
    pub fn reach(&self) -> f32 {
        self.width * 1.7 + self.r * 0.16 + 2.
    }
}
/// A check in a box `size` wide about (x, y), drawn as far as `t`: the short
/// arm, then the long one.
fn check(b: &mut Board, (x, y): (f32, f32), size: f32, width: f32, t: f32, color: u32) {
    let at = |u: f32, v: f32| (x + u * size, y + v * size);
    let (start, foot, end) = (at(-0.36, 0.03), at(-0.1, 0.28), at(0.38, -0.26));
    let part =
        |a: (f32, f32), b: (f32, f32), t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    let (short, long) = (unit(t * 3.), unit(t * 1.5 - 0.5));
    if short > 0. {
        b.line(start, part(start, foot, short), width, color, 1.)
    }
    if long > 0. {
        b.line(foot, part(foot, end, long), width, color, 1.)
    }
}
/// The same check on a grid: five marks across and four down.
const CHECK: [(usize, usize); 5] = [(0, 2), (1, 3), (2, 2), (3, 1), (4, 0)];

impl Canvas<'_> {
    /// Progress round a ring, for a download, a timer or a goal. The head is
    /// hot, throws a flare and drops a few sparks while `phase` runs. Pass
    /// seconds of the caller's own time, or none to hold it still.
    pub fn ring_gauge(&self, g: RingGauge, phase: Option<f32>, hue: u32, p: Palette) {
        if !(g.r > 1. && g.width > 0.) {
            return;
        }
        let ink = Inks::of(p, hue);
        let g = RingGauge {
            value: unit(g.value),
            done: unit(g.done),
            ..g
        };
        let far = g.r + g.reach();
        let area = (g.x - far, g.y - far, far * 2., far * 2.);
        match p.style {
            InterfaceStyle::Sable => self.board(area, 1., |b| tube(b, g, phase, ink)),
            InterfaceStyle::Focus => self.board(area, 1., |b| hoop(b, g, ink)),
            // Too small for a grid to look round: points along the circle.
            InterfaceStyle::Dither if g.r < 18. => self.board(area, 1., |b| beads(b, g, ink)),
            InterfaceStyle::Dither => {
                // Two cells to the band, so its edge still reads as round.
                let pitch = (g.width / 2.).clamp(3., 8.);
                let nib = Nib::firm(self.r.pattern());
                self.printed(area, 1., nib, pitch, |b| cells(b, g, phase, ink))
            }
        }
    }
    /// Progress along a rule of ticks, for a timer or a track. It fills
    /// whole ticks and the one in hand by its share. `phase` runs a light
    /// down the ticks that are lit.
    pub fn tick_gauge(
        &self,
        (x, y, w, h): (f32, f32, f32, f32),
        value: f32,
        phase: Option<f32>,
        hue: u32,
        p: Palette,
    ) {
        let (value, ink) = (unit(value), Inks::of(p, hue));
        // The light under the head spreads below the ticks.
        let room = if p.style == InterfaceStyle::Sable {
            h * 0.5
        } else {
            0.
        };
        self.board(
            (x - room, y - room, w + 2. * room, h + 2. * room),
            1.,
            |b| {
                let (left, top) = b.at(x, y);
                let (left, top) = (left.round() as i32, top.round() as i32);
                let (wide, tall) = (b.px(w), b.px(h));
                // A tick, and from one to the next, in whole pixels.
                let (tick, step) = match p.style {
                    InterfaceStyle::Sable => (b.px(2.), b.px(6.)),
                    InterfaceStyle::Dither => (b.px(1.), b.px(4.)),
                    InterfaceStyle::Focus => (b.px(1.), b.px(6.)),
                };
                let count = ((wide - tick) / step).max(0) + 1;
                let head = value * count as f32;
                if p.style == InterfaceStyle::Sable && ink.glow && value > 0. {
                    let at = left as f32 + (head * step as f32).min(wide as f32);
                    let glow = (tall as f32 * 1.4, tall as f32);
                    b.glow(at, (top + tall / 2) as f32, glow.0, glow.1, hue, 0.3)
                }
                for i in 0..count {
                    let lit = (head - i as f32).clamp(0., 1.);
                    // How near the head this tick is, and the light passing it.
                    let near = (1. - (i as f32 + 0.5 - head).abs() / 4.).clamp(0., 1.);
                    let pass = phase.map_or(0., |t| {
                        let run = (t * 0.45).fract() * (count as f32 + 24.) - 12.;
                        (1. - (i as f32 - run).abs() / 8.).max(0.) * lit
                    });
                    let share = match p.style {
                        InterfaceStyle::Sable => 0.66 + 0.34 * near * near * f32::from(value > 0.),
                        InterfaceStyle::Dither => 1.,
                        // The one that is next stands a little taller.
                        InterfaceStyle::Focus => {
                            0.72 + 0.28 * f32::from(u8::from(i == head as i32 && value > 0.))
                        }
                    };
                    let high =
                        ((tall as f32 * share / 2.).round() as i32 * 2).clamp(2, tall.max(2));
                    let color = match p.style {
                        InterfaceStyle::Focus => ink.ink,
                        InterfaceStyle::Dither if near > 0.8 => mix(hue, ink.hot, 0.4),
                        InterfaceStyle::Dither => mix(ink.ink, hue, pass * 0.8),
                        InterfaceStyle::Sable => mix(hue, ink.hot, (near * near).max(pass * 0.6)),
                    };
                    let strength = match p.style {
                        InterfaceStyle::Focus => 0.84,
                        _ => 0.86 + 0.14 * near.max(pass),
                    };
                    let (i, j) = (left + i * step, top + (tall - high) / 2);
                    b.block(i, j, tick, high, ink.ink, ink.wait * (1. - lit));
                    b.block(i, j, tick, high, color, strength * lit)
                }
            },
        )
    }
    /// A few amounts side by side, such as the days of a week. Each is a
    /// share of the box's height. `lit` is the one that is now or chosen.
    /// An empty one keeps a dash at its foot, so a day with nothing is seen.
    pub fn bar_gauge(
        &self,
        (x, y, w, h): (f32, f32, f32, f32),
        values: &[f32],
        lit: Option<usize>,
        hue: u32,
        p: Palette,
    ) {
        if values.is_empty() {
            return;
        }
        let ink = Inks::of(p, hue);
        self.board((x, y, w, h), 1., |b| {
            let (left, top) = b.at(x, y);
            let foot = (top + h * b.k).round() as i32;
            let (wide, tall) = (b.px(w), b.px(h));
            let step = wide as f32 / values.len() as f32;
            let bar = ((step * 0.62) as i32).clamp(2, b.px(14.));
            for (i, value) in values.iter().enumerate() {
                let middle = left + step * (i as f32 + 0.5);
                let from = (middle - bar as f32 / 2.).round() as i32;
                let now = lit.is_none_or(|k| k == i);
                let value = unit(*value);
                let at = (from, foot, bar, tall);
                match p.style {
                    InterfaceStyle::Dither => stack(b, at, value, now, ink),
                    _ => pillar(b, at, value, now, ink, p),
                }
            }
        })
    }
    /// What a reading has been, oldest first: processor, memory, a voice or
    /// a price. Values are shares of the box's height. The newest end is
    /// marked, and beats while `phase` runs.
    pub fn trace(
        &self,
        (x, y, w, h): (f32, f32, f32, f32),
        values: &[f32],
        phase: Option<f32>,
        hue: u32,
        p: Palette,
    ) {
        if values.len() < 2 {
            return;
        }
        let ink = Inks::of(p, hue);
        // Room for the dot at the end and the light about it.
        let room = 5.;
        let area = (x - 1., y - room, w + room + 1., h + 2. * room);
        let height = |b: &Board, at: f32| {
            let along = unit(at) * (values.len() - 1) as f32;
            let i = (along as usize).min(values.len() - 2);
            // Level at each reading, so the line never passes one.
            let v =
                unit(values[i]) + (unit(values[i + 1]) - unit(values[i])) * soft(along - i as f32);
            b.at(x, y + h * (1. - v)).1
        };
        let beat = phase.map_or(0., |t| 0.5 - 0.5 * (t * TAU * 0.8).cos());
        if p.style == InterfaceStyle::Dither {
            let nib = Nib::firm(self.r.pattern());
            return self.printed(area, 1., nib, 3., |b| {
                let (cols, rows) = b.cells();
                let foot = b.at(x, y + h).1;
                let (left, wide) = (b.at(x, y).0, w * b.k);
                let mut before = None;
                for i in 0..cols {
                    let across = (b.middle(i, 0).0 - left) / wide;
                    if !(0. ..=1.).contains(&across) {
                        continue;
                    }
                    // Older light has faded further.
                    let age = 0.4 + 0.6 * across;
                    let row = (height(b, across) / b.pitch() as f32) as usize;
                    let crest = row.min(rows.saturating_sub(1));
                    // A steep step is climbed cell by cell, with no gap.
                    let last = before.replace(crest).unwrap_or(crest);
                    let line = if last < crest {
                        last + 1..=crest
                    } else {
                        crest..=crest.max(last.saturating_sub(1))
                    };
                    for j in *line.start()..rows {
                        if b.middle(i, j).1 > foot + 1. {
                            break;
                        }
                        let deep = j.saturating_sub(crest) as f32 / 9.;
                        if line.contains(&j) {
                            let color = mix(hue, ink.hot, soft(across * 8. - 7.));
                            b.mark(i, j, 1., color, age)
                        } else if j > crest && (0.9 - deep) * age > threshold(i, j) {
                            b.mark(i, j, 0.5, hue, (0.6 - 0.4 * deep) * age)
                        }
                    }
                }
            });
        }
        let sable = p.style == InterfaceStyle::Sable;
        self.board(area, 1., |b| {
            let foot = b.at(x, y + h).1;
            let (left, wide) = (b.at(x, y).0, w * b.k);
            let half = if sable { 0.9 } else { 0.7 } * b.k.max(1.);
            let color = if sable { hue } else { ink.ink };
            for i in 0..b.w as i32 {
                let across = (i as f32 + 0.5 - left) / wide;
                if !(0. ..=1.).contains(&across) {
                    continue;
                }
                let top = height(b, across);
                let slope = (height(b, across + 0.5 / wide) - height(b, across - 0.5 / wide)).abs();
                let lean = (1. + slope * slope).sqrt();
                let age = 0.4 + 0.6 * across;
                let reach = (half + 1.) * lean;
                if sable && ink.glow {
                    for j in top as i32..foot as i32 {
                        let deep = (j as f32 - top) / (foot - top).max(1.);
                        b.over(i, j, hue, 0.26 * (1. - deep).powi(2) * age)
                    }
                }
                for j in (top - reach) as i32..=(top + reach) as i32 {
                    let away = (j as f32 + 0.5 - top).abs() / lean;
                    b.over(i, j, color, (half + 0.5 - away).clamp(0., 1.) * age)
                }
            }
            let end = (left + wide, height(b, 1.));
            if sable && ink.glow {
                let r = (3.6 + beat) * b.k;
                b.glow(end.0, end.1, r, r, hue, 0.55)
            }
            let r = if sable { 1.9 } else { 1.7 } * b.k;
            b.dot(end.0, end.1, r, if sable { ink.hot } else { ink.ink }, 1.)
        })
    }
}
/// The colour of a tube of light at `off` across it, from -1 on the inside to
/// 1 on the outside: a line of the lamp runs along its upper side.
fn gloss(color: u32, off: f32, ink: Inks) -> u32 {
    let near = (1. - ((off - 0.25) / 0.75).powi(2)).max(0.);
    mix(color, ink.hot, near * 0.2)
}
/// The ring in Sable: light in a glass tube.
fn tube(b: &mut Board, g: RingGauge, phase: Option<f32>, ink: Inks) {
    let (at, r, width) = (b.at(g.x, g.y), g.r * b.k, g.width * b.k);
    let around = TAU * r;
    let full = g.value >= 1.;
    b.band(at, r, width, |_, _| (ink.ink, ink.wait * 0.8));
    let head = g.value * TAU;
    let tip = (at.0 + r * head.sin(), at.1 - r * head.cos());
    let along = (head.cos(), head.sin());
    // Once it is whole there is no head, and the light goes to the middle.
    let heat = (1. - g.done * 2.).max(0.) * soft(g.value * 30.);
    if heat > 0. && ink.glow {
        let long = r * 0.62;
        let back = (tip.0 - along.0 * long * 0.16, tip.1 - along.1 * long * 0.16);
        b.flare(back, along, (long, width * 1.5), ink.hue, 0.42 * heat)
    }
    // How long the hot part of the tail is, as a share of the way round.
    let tail = (0.34 / TAU + width * 1.2 / around).min(0.3);
    b.band(at, r, width, |turn, off| {
        let ends = if full {
            1.
        } else {
            let from = (turn * around + 0.5).min(1.);
            from * ((g.value - turn) * around + 0.5).clamp(0., 1.)
        };
        // Deeper toward where it set out, until the two ends meet.
        let along = turn / g.value.max(1e-3);
        let deep = 0.34 * (1. - along) * (1. - soft(g.value * 6. - 5.));
        let hot = unit((turn - g.value + tail) / tail) * heat;
        let color = mix(mix(ink.hue, 0, deep), ink.hot, hot * hot);
        (gloss(color, off * 2. / width, ink), ends)
    });
    if g.value > 0. && !full {
        b.dot(tip.0, tip.1, width / 2., ink.hot, 1.)
    }
    if heat > 0. {
        halo(b, tip, along, (r * 0.5, width * 1.9), heat, ink);
        if let Some(t) = phase.filter(|_| ink.glow) {
            sparks(b, at, (r, width), head, t, heat, ink)
        }
    }
    // Where it set out from stays marked until it is whole.
    let start = 1. - soft(g.done * 3.);
    b.line(
        (at.0, at.1 - r - width * 0.32),
        (at.0, at.1 - r + width * 0.32),
        (width * 0.3).max(1.),
        ink.hot,
        0.9 * start,
    );
    if g.done > 0. {
        let t = soft(g.done * 1.4);
        let size = r * 0.36 * (0.7 + 0.3 * t);
        if ink.glow {
            b.glow(at.0, at.1, size * 1.9, size * 1.9, ink.hue, 0.3 * t)
        }
        b.dot(at.0, at.1, size, mix(ink.hue, 0, 0.62), 0.8 * t);
        // Lit from the rim inwards, as a bead of glass is.
        b.band(at, size * 0.72, size * 0.56, |_, off| {
            (
                ink.hue,
                0.42 * t * (off / (size * 0.56) + 0.5).clamp(0., 1.),
            )
        });
        b.band(at, size - 0.5, 1.2_f32.max(b.k), |turn, _| {
            let lamp = 0.5 + 0.5 * ((turn + 0.12) * TAU).cos();
            (mix(ink.hue, 0xffffff, 0.5 * lamp), t)
        });
        check(
            b,
            at,
            size,
            (size * 0.14).max(1.5),
            g.done * 1.5 - 0.5,
            0xffffff,
        )
    }
}
/// The flare's own halftone: fine points on a grid that stays where it is
/// while the head passes over it.
fn halo(
    b: &mut Board,
    tip: (f32, f32),
    along: (f32, f32),
    (long, wide): (f32, f32),
    heat: f32,
    ink: Inks,
) {
    if !ink.glow {
        return;
    }
    let step = b.px(3.).max(3);
    let point = (step / 3).max(1);
    for j in (0..b.h as i32).step_by(step as usize) {
        for i in (0..b.w as i32).step_by(step as usize) {
            let from = (i as f32 + 0.5 - tip.0, j as f32 + 0.5 - tip.1);
            let light = streak(from, along, long, wide) * heat;
            if light > 0.04 {
                b.block(i, j, point, point, ink.hot, light * 0.8)
            }
        }
    }
}
/// Specks that leave the head, fall behind it and drift inward.
fn sparks(
    b: &mut Board,
    at: (f32, f32),
    (r, width): (f32, f32),
    head: f32,
    t: f32,
    heat: f32,
    ink: Inks,
) {
    for n in 0..7 {
        let life = t * (0.5 + 0.3 * board::chance(n)) + board::chance(n + 40);
        let (turn, age) = (life as u32, life.fract());
        let own = board::chance(n * 31 + turn * 7);
        let back = head - age * (0.3 + 0.6 * own);
        let away = r - width * (0.7 + age * (0.6 + 1.7 * own));
        // It comes up quickly and goes slowly.
        let light = (age * 9.).min(1.) * (1. - age * age) * heat;
        let place = (at.0 + away * back.sin(), at.1 - away * back.cos());
        let size = (0.6 + 0.4 * own) * b.k.max(1.) * (1. - 0.4 * age);
        b.dot(place.0, place.1, size, ink.hot, light)
    }
}
/// The ring in Dither: cells of the print, waiting and lit.
fn cells(b: &mut Board, g: RingGauge, phase: Option<f32>, ink: Inks) {
    let (at, r, width) = (b.at(g.x, g.y), g.r * b.k, g.width * b.k);
    let head = g.value * TAU;
    let tip = (at.0 + r * head.sin(), at.1 - r * head.cos());
    let along = (head.cos(), head.sin());
    let heat = (1. - g.done * 2.).max(0.) * soft(g.value * 30.);
    let (cols, rows) = b.cells();
    // One turn of the head's own light every two seconds.
    let beat = phase.map_or(0.5, |t| 0.5 + 0.5 * (t * TAU * 0.5).sin());
    let step = b.pitch() as f32 / (TAU * r);
    for j in 0..rows {
        for i in 0..cols {
            let (x, y) = b.middle(i, j);
            let (u, v) = (x - at.0, y - at.1);
            let away = u.hypot(v);
            if (away - r).abs() <= width / 2. {
                let turn = (u.atan2(-v) / TAU).rem_euclid(1.);
                // Cells near the head come on in the order of the tile.
                let order = turn + (threshold(i, j) - 0.5) * step * 3.;
                if order < g.value || g.value >= 1. {
                    let near = (1. - (g.value - turn) / (step * 7.)).clamp(0., 1.) * heat;
                    b.mark(i, j, 1., mix(ink.hue, ink.hot, near), 1.)
                } else {
                    b.mark(i, j, 0.12, ink.ink, ink.wait * 4.2)
                }
            } else if heat > 0. && ink.glow {
                let wide = width * (1.5 + 0.5 * beat);
                let light = streak((x - tip.0, y - tip.1), along, r * 0.62, wide);
                if light > threshold(i, j) * 0.6 + 0.05 {
                    b.mark(i, j, light * 0.55, ink.hue, 0.75 * heat)
                }
            }
        }
    }
    check_in_cells(b, at, r, g.done, ink)
}
/// A check of whole cells, one after another from the short arm to the end
/// of the long.
fn check_in_cells(b: &mut Board, at: (f32, f32), r: f32, done: f32, ink: Inks) {
    let side = ((r * 0.17).round() as i32).max(b.px(2.));
    let gap = if side > 3 { (side / 4).max(1) } else { 0 };
    let (left, top) = (
        (at.0 - (side * 5 - gap) as f32 / 2.).round() as i32,
        (at.1 - (side * 4 - gap) as f32 / 2.).round() as i32,
    );
    for (n, (i, j)) in CHECK.into_iter().enumerate() {
        if done * 5.5 > n as f32 + 0.5 {
            let (x, y) = (left + i as i32 * side, top + j as i32 * side);
            b.block(x, y, side - gap, side - gap, ink.hot, 1.)
        }
    }
}
/// A small ring in Dither: square points evenly round a circle, each on
/// whole pixels, the last lit one the hottest.
fn beads(b: &mut Board, g: RingGauge, ink: Inks) {
    let (at, r) = (b.at(g.x, g.y), g.r * b.k);
    let side = b.px(g.width * 0.62).max(b.px(1.));
    let count = ((TAU * r / (side as f32 + b.px(1.) as f32)) as i32 / 4 * 4).max(8);
    let lit = g.value * count as f32;
    for i in 0..count {
        let (sin, cos) = (i as f32 / count as f32 * TAU).sin_cos();
        let corner = |v: f32| (v - side as f32 / 2.).round() as i32;
        let (x, y) = (corner(at.0 + r * sin), corner(at.1 - r * cos));
        let share = (lit - i as f32).clamp(0., 1.);
        let head = share > 0. && lit - (i as f32) <= 1. && g.value < 1.;
        b.block(x, y, side, side, ink.ink, ink.wait * 1.7 * (1. - share));
        b.block(
            x,
            y,
            side,
            side,
            if head { ink.hot } else { ink.hue },
            share,
        )
    }
    check_in_cells(b, at, r, g.done, ink)
}
/// The ring in Focus: one line for what is done and a fainter one for the
/// rest.
fn hoop(b: &mut Board, g: RingGauge, ink: Inks) {
    let (at, r) = (b.at(g.x, g.y), g.r * b.k);
    let width = (g.width * 0.42).clamp(1.5, 3.) * b.k;
    let around = TAU * r;
    b.band(at, r, width, |turn, _| {
        let lit = if g.value >= 1. {
            1.
        } else {
            ((g.value - turn) * around + 0.5).clamp(0., 1.)
        };
        (ink.ink, ink.wait + (0.92 - ink.wait) * lit)
    });
    if g.value > 0. && g.value < 1. {
        let head = g.value * TAU;
        let tip = (at.0 + r * head.sin(), at.1 - r * head.cos());
        b.dot(tip.0, tip.1, width * 0.9, ink.ink, 1.)
    }
    if g.done > 0. {
        check(b, at, r * 0.8, 1.75 * b.k.max(1.), g.done, ink.ink)
    }
}
/// One bar in Dither: a stack of short rows, those above the value waiting.
fn stack(b: &mut Board, (x, foot, wide, tall): (i32, i32, i32, i32), v: f32, now: bool, ink: Inks) {
    let (row, step) = (b.px(2.), b.px(3.).max(b.px(2.) + 1));
    let count = (tall / step).max(1);
    let lit = v * count as f32;
    for i in 0..count {
        let share = (lit - i as f32).clamp(0., 1.);
        let y = foot - i * step - row;
        let color = match (now, lit - i as f32) {
            // The top of the one that is now is the hottest.
            (true, up) if up <= 1. => ink.hot,
            (true, _) => ink.hue,
            _ => ink.ink,
        };
        let wait = ink.wait * if i == 0 { 1.8 } else { 0.6 };
        b.block(x, y, wide, row, ink.ink, wait * (1. - share));
        b.block(x, y, wide, row, color, share * if now { 1. } else { 0.5 })
    }
}
/// One bar in Sable and in Focus: a column with a round top.
fn pillar(
    b: &mut Board,
    (x, foot, wide, tall): (i32, i32, i32, i32),
    v: f32,
    now: bool,
    ink: Inks,
    p: Palette,
) {
    let dash = b.px(2.);
    if v <= 0.004 {
        return b.block(x, foot - dash, wide, dash, ink.ink, ink.wait * 1.6);
    }
    let sable = p.style == InterfaceStyle::Sable;
    let high = ((tall as f32 * v).round() as i32).max(dash);
    let r = if sable {
        (wide as f32 / 2.).min(4. * b.k)
    } else {
        1.5 * b.k
    }
    .min(high as f32 / 2.);
    let top = foot - high;
    for j in top..foot {
        let deep = (j - top) as f32 / high as f32;
        for i in x..x + wide {
            let (u, v) = (i as f32 + 0.5 - x as f32, j as f32 + 0.5 - top as f32);
            let (du, dv) = (
                (r - u).max(u - (wide as f32 - r)).max(0.),
                (r - v).max(v - (high as f32 - r)).max(0.),
            );
            let cover = (r + 0.5 - du.hypot(dv)).clamp(0., 1.);
            let (color, a) = match (sable, now) {
                // Lit from below in its own colour, with the lamp on its cap.
                (true, true) => (mix(ink.hot, ink.hue, soft(deep * 2.2)), 1. - 0.36 * deep),
                (true, false) => (ink.ink, 0.42 - 0.2 * deep),
                (false, true) => (ink.ink, 0.9),
                (false, false) => (ink.ink, 0.3),
            };
            b.over(i, j, color, a * cover)
        }
    }
}
