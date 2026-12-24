//! State-specific 9 × 9 light patterns. The shell supplies the clock; a still
//! frame is a complete glyph, never a paused transition or a blank display.
use super::{mix, AgentStatus, Canvas, Preferences, SignalColor, SignalMode};
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Listening,
    Searching,
    Thinking,
    Writing,
    Coding,
    Uploading,
    Syncing,
    Done,
    Attention,
    Speaking,
    Error,
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct SignalStyle {
    pub enabled: bool,
    pub animated: bool,
    tint: Option<u32>,
    glow: f32,
    /// What a voice meter is multiplied by before it fills a light.
    pub response: f32,
}
impl SignalStyle {
    pub fn from_prefs(p: &Preferences, accent: u32) -> Self {
        Self {
            response: p.signal_response.gain(),
            enabled: p.signal_mode != SignalMode::Classic,
            animated: p.signal_mode == SignalMode::Matrix
                && p.icon_micro_animations
                && !p.reduced_motion,
            tint: match p.signal_color {
                SignalColor::Spectrum => None,
                SignalColor::Accent => Some(accent),
                SignalColor::Pearl => Some(0xdce6f4),
            },
            glow: if p.increase_contrast {
                0.
            } else {
                p.signal_glow
            },
        }
    }
    /// The colour of a state's lights, and whether that colour is its
    /// meaning. Such a state keeps it when the lights take one colour.
    fn color(&self, kind: Signal) -> (u32, bool) {
        let own = STATES[kind as usize].1;
        let semantic = matches!(kind, Signal::Attention | Signal::Error);
        let one = self.tint.filter(|_| !semantic);
        (one.unwrap_or(own), semantic)
    }
}
const STATES: [(Signal, u32); 11] = [
    (Signal::Listening, 0xff7353),
    (Signal::Searching, 0x439dff),
    (Signal::Thinking, 0xffa024),
    (Signal::Writing, 0xc495ff),
    (Signal::Coding, 0x80c6ff),
    (Signal::Uploading, 0xffaf54),
    (Signal::Syncing, 0x9874ff),
    (Signal::Done, 0x40dc9c),
    (Signal::Attention, 0xffbf45),
    (Signal::Speaking, 0x42d6dc),
    (Signal::Error, 0xff5962),
];
const SIDE: usize = 9;
const PIXELS: usize = SIDE * SIDE;
const PERIOD: f32 = 1.6;

impl Signal {
    pub fn agent(state: AgentStatus) -> Self {
        match state {
            AgentStatus::Working => Self::Coding,
            AgentStatus::Waiting => Self::Attention,
            AgentStatus::Error => Self::Error,
            AgentStatus::Completed => Self::Done,
        }
    }

    /// The quantized 9 × 9 light intensities (0..=15) drawn for this state.
    /// Identical grids draw pixel-identical output for a fixed [`SignalStyle`].
    pub fn frame_lights(self, time: Option<f32>, level: f32) -> [u8; PIXELS] {
        self.lights(time, level)
    }

    /// Each pixel is lit to one of sixteen intensities. Avoid heap allocations
    /// and stateful animations in the native paint path.
    fn lights(self, time: Option<f32>, level: f32) -> [u8; PIXELS] {
        let phase = time.map_or(0.25, |s| (s / PERIOD).rem_euclid(1.));
        let theta = phase * TAU;
        let (sin, cos) = theta.sin_cos();
        let still = time.is_none();
        let volume = if still { 0.82 } else { level.clamp(0., 1.) };
        let mut heights = [0.; SIDE];
        if matches!(self, Self::Listening | Self::Speaking) {
            for (i, h) in heights.iter_mut().enumerate() {
                let f = i as f32 - 4.;
                let envelope = 1. - f.abs() * 0.17;
                let carrier = if still {
                    1.
                } else {
                    0.74 + 0.26 * (theta * 2. + f * 1.3).cos()
                };
                *h = 0.58 + 4.6 * volume * envelope * carrier;
            }
        }
        std::array::from_fn(|i| {
            let (col, row) = (i % SIDE, i / SIDE);
            let (x, y) = (col as f32 - 4., row as f32 - 4.);
            let r = (x * x + y * y).sqrt();
            let intensity = match self {
                Self::Listening | Self::Speaking => {
                    if col % 2 == 1 && self == Self::Listening {
                        0.
                    } else {
                        (heights[col] - y.abs()).clamp(0., 1.) * (1. - 0.07 * y.abs())
                    }
                }
                Self::Searching => {
                    // A magnifying glass. A glint runs round its rim, and the
                    // light it gathers wanders over what is under the lens.
                    let (lx, ly) = (x + 1., y + 1.);
                    let lens = (lx * lx + ly * ly).sqrt();
                    if x == y && (2. ..=4.).contains(&x) {
                        0.95
                    } else if (lens - 2.85).abs() < 0.5 {
                        if still {
                            0.84
                        } else {
                            let behind = (theta - ly.atan2(lx)).rem_euclid(TAU) / TAU;
                            0.46 + 0.54 * (1. - behind).powi(3)
                        }
                    } else if lens < 2. {
                        let (gx, gy) = if still {
                            (-0.8, -0.8)
                        } else {
                            (1.05 * cos, 1.05 * (theta * 2.).sin())
                        };
                        0.62 * (-((lx - gx).powi(2) + (ly - gy).powi(2)) * 0.9).exp()
                    } else {
                        0.
                    }
                }
                Self::Thinking => {
                    // It breathes and never closes to a lone point.
                    let radius = if still { 2.9 } else { 2.85 + 0.95 * sin };
                    ((radius + 0.62 - r) * 1.1).min(1.) * (0.82 + 0.18 * (r * 1.5 - theta).cos())
                }
                Self::Writing => {
                    let length = [9, 6, 8, 4][((row.saturating_sub(1)) / 2).min(3)];
                    if row % 2 == 1 && col < length {
                        let pen = (row / 2 * 9 + col) as f32;
                        if still {
                            0.95
                        } else {
                            // The page before sinks away under the first
                            // line of the next, so the text never blinks.
                            let fresh = (phase * 40. + 1. - pen).clamp(0., 1.);
                            let last = 1. - (phase / 0.2).min(1.);
                            0.18 + 0.82 * fresh.max(last * last)
                        }
                    } else {
                        0.
                    }
                }
                Self::Coding => {
                    // Two small angle brackets about a taller slash, a clear
                    // column apart so each reads at the smallest size. The
                    // three light in turn, left to right, each as a whole:
                    // no light outside the glyph and no dot on its own.
                    let bracket = x.abs() == 4. - y.abs() && y.abs() <= 1.;
                    let slash = y.abs() <= 2. && x == -(y * 0.5).round();
                    let part = if bracket {
                        Some(if x < 0. { 0.2 } else { 0.8 })
                    } else if slash {
                        Some(0.5)
                    } else {
                        None
                    };
                    match part {
                        None => 0.,
                        Some(_) if still => 0.92,
                        Some(at) => {
                            let from = (phase - at + 0.5).rem_euclid(1.) - 0.5;
                            0.5 + 0.5 * (-from * from / 0.018).exp()
                        }
                    }
                }
                Self::Uploading => {
                    // Lift the whole arrow and keep the tray anchored. Never
                    // wrap a half-arrow through the opposite side of the tile.
                    let h = y + 3. + if still { 0. } else { -cos };
                    if row == 8 {
                        0.78
                    } else if (h < 3.6 && (h - x.abs()).abs() <= 0.5)
                        || (x == 0. && (0. ..5.6).contains(&h))
                    {
                        1. - h * 0.08
                    } else {
                        0.
                    }
                }
                Self::Syncing => {
                    // One arrow out and one back. The figure stands still and
                    // a light runs down each shaft into its head.
                    // The row between them stays dark, so they read as two.
                    let out = y < 0.;
                    let (along, off) = if out { (x, y + 2.) } else { (-x, y - 2.) };
                    let shaft = off == 0.;
                    let head = along == 4. - off.abs();
                    if y == 0. || !shaft && !head {
                        0.
                    } else if still {
                        0.9
                    } else {
                        // The light has left the head before the next sets out.
                        let behind = phase * 13. - 5. - along;
                        let trail = if behind < 0. { 1.4 } else { 0.3 };
                        0.5 + 0.5 * (-behind.abs() * trail).exp()
                    }
                }
                Self::Done => {
                    let check = if x < -1. {
                        y == x + 3. && x >= -3.
                    } else {
                        y == 1. - x && x <= 4.
                    };
                    if check {
                        1.
                    } else if !still && (r - 4. * phase).abs() < 0.62 {
                        0.6 * (1. - phase)
                    } else {
                        0.
                    }
                }
                Self::Error => {
                    if x.abs() == y.abs() && x.abs() <= 3. {
                        1.
                    } else if (r - 4.).abs() < 0.48 {
                        if still {
                            0.30
                        } else {
                            0.30 + 0.15 * cos
                        }
                    } else {
                        0.
                    }
                }
                Self::Attention => {
                    if (x == 0. && (-3. ..=0.).contains(&y)) || (x == 0. && y == 2.) {
                        1.
                    } else if (r - 4.).abs() < 0.48 {
                        if still {
                            0.54
                        } else {
                            0.46 + 0.3 * sin
                        }
                    } else {
                        0.
                    }
                }
            };
            (intensity.clamp(0., 1.) * 15.).round() as u8
        })
    }

    /// Send one compact strip per state at Settings startup. Frame zero is
    /// static. The rest sample the same functions used on the desktop.
    pub fn previews() -> Vec<(String, u32, String)> {
        STATES
            .iter()
            .map(|&(state, hue)| {
                let mut frames = String::with_capacity(PIXELS * 33);
                for i in 0..=32 {
                    let t = (i as f32 - 1.) * PERIOD / 32.;
                    for pixel in
                        state.lights((i != 0).then_some(t), 0.76 + 0.19 * (t * TAU * 2.5).sin())
                    {
                        frames.push(b"0123456789abcdef"[pixel as usize] as char);
                    }
                }
                (format!("{state:?}"), hue, frames)
            })
            .collect()
    }
}

impl Canvas<'_> {
    pub fn signal(
        &self,
        x: f32,
        y: f32,
        size: f32,
        kind: Signal,
        time: Option<f32>,
        level: f32,
        style: SignalStyle,
    ) {
        if !style.enabled || size <= 0. {
            return;
        }
        let _ink = self.own_colours();
        let (color, semantic) = style.color(kind);
        // Callers advance their own animation clocks at the chosen speed.
        let pixels = kind.lights(time.filter(|_| style.animated), level);
        self.lights(x, y, size, &pixels, color, semantic, style)
    }

    /// A bright rim in the state's colour, just inside the tile `signal` drew
    /// there. It sets a small tile apart from a picture behind it.
    pub fn signal_rim(&self, x: f32, y: f32, size: f32, kind: Signal, style: SignalStyle) {
        if !style.enabled || size <= 0. {
            return;
        }
        let _ink = self.own_colours();
        let width = (size * 0.06).max(self.px);
        let (color, _) = style.color(kind);
        let (inset, w) = (width * 0.5, size - width);
        let edge = size * 0.26 - inset;
        self.ring(x + inset, y + inset, w, w, edge, color, 0.86, width)
    }

    /// The tile of the Circle control: a loop being drawn in the same lights
    /// as a state tile, in `accent` unless the lights take one color. At rest
    /// the loop is whole, with the pen at its upper right.
    pub fn loop_tile(
        &self,
        x: f32,
        y: f32,
        size: f32,
        time: Option<f32>,
        accent: u32,
        style: SignalStyle,
    ) {
        if !style.enabled || size <= 0. {
            return;
        }
        let _ink = self.own_colours();
        let pen = time
            .filter(|_| style.animated)
            .map(|s| (s / (PERIOD * 1.5)).rem_euclid(1.) * TAU - TAU / 8.);
        let pixels = std::array::from_fn(|i| {
            let (x, y) = ((i % SIDE) as f32 - 4., (i / SIDE) as f32 - 4.);
            let r = (x * x + y * y).sqrt();
            if (r - 3.45).abs() > 0.52 {
                return 0;
            }
            // How far behind the pen this light is, as a part of the loop.
            let behind = (pen.unwrap_or(-TAU / 8.) - y.atan2(x)).rem_euclid(TAU) / TAU;
            let power: f32 = match pen {
                Some(_) => 0.36 + 0.64 * (1. - behind).powi(3),
                None if behind < 0.04 => 1.,
                None => 0.78,
            };
            (power.clamp(0., 1.) * 15.).round() as u8
        });
        self.lights(
            x,
            y,
            size,
            &pixels,
            style.tint.unwrap_or(accent),
            false,
            style,
        )
    }

    /// A countdown as a tile of the same lights: a ring lit for the share
    /// still to run, clockwise from the top, about a pivot. `stop` shows
    /// the square that ends it in the ring's place. Amber, as a countdown
    /// is everywhere.
    pub fn countdown_tile(
        &self,
        x: f32,
        y: f32,
        size: f32,
        share: f32,
        stop: bool,
        style: SignalStyle,
    ) {
        if !style.enabled || size <= 0. {
            return;
        }
        let _ink = self.own_colours();
        let pixels = std::array::from_fn(|i| {
            let (px, py) = ((i % SIDE) as f32 - 4., (i / SIDE) as f32 - 4.);
            let r = (px * px + py * py).sqrt();
            let rim = (r - 3.45).abs() <= 0.52;
            let power: f32 = match (stop, rim) {
                (true, _) if px.abs() <= 1. && py.abs() <= 1. => 1.,
                (true, true) => 0.3,
                (false, true) if px.atan2(-py).rem_euclid(TAU) / TAU < share => 1.,
                (false, true) => 0.2,
                (false, false) if r < 0.5 => 0.62,
                _ => 0.,
            };
            (power * 15.).round() as u8
        });
        self.lights(x, y, size, &pixels, 0xffb448, true, style)
    }

    /// A lane of the same lights for work that has no level to show: two
    /// staggered rows from x = 0 about y = 0, with a packet of light that
    /// runs the lane and leaves a wake. Held still, the lane swells toward
    /// its middle. Every light stays inside `width`.
    pub fn led_lane(&self, width: f32, time: Option<f32>, accent: u32, style: SignalStyle) {
        const PITCH: f32 = 4.6;
        const WAKE: f32 = 13.;
        if !style.enabled || width < 4. * PITCH {
            return;
        }
        let color = style.tint.unwrap_or(accent);
        // White reads as the hot centre of a light on a dark sheet only.
        let hot = if self.is_pale() {
            color
        } else {
            mix(color, 0xffffff, 0.84)
        };
        let count = (width / PITCH).floor() as usize;
        let start = (width - (count - 1) as f32 * PITCH) * 0.5;
        let head = time
            .filter(|_| style.animated)
            .map(|s| (s / (PERIOD * 1.7)).rem_euclid(1.) * (count as f32 + WAKE) - 1.);
        for i in 0..count {
            let from = head.map(|h| i as f32 - h);
            let power = match from {
                // The wake behind the head, and one light's lead ahead of it.
                Some(d) if d <= 0. => (1. + d / WAKE).max(0.).powi(2),
                Some(d) => (1. - d).max(0.) * 0.5,
                None => {
                    let middle = (i as f32 / (count - 1) as f32 - 0.5) * 2.;
                    0.62 * (1. - middle * middle)
                }
            };
            // The lane thins out at both ends instead of stopping.
            let ends = (i.min(count - 1 - i) as f32 / 3.).min(1.);
            let x = start + i as f32 * PITCH;
            let y = if i % 2 == 0 { -2.3 } else { 2.3 };
            let radius = 1.05 + 0.5 * power;
            if power > 0.55 && style.glow > 0. {
                self.disc(x, y, 3.4, 3.4, color, 0.2 * style.glow * power * ends)
            }
            self.disc(
                x,
                y,
                radius,
                radius,
                mix(color, hot, power),
                (0.34 + 0.66 * power) * (0.35 + 0.65 * ends),
            )
        }
    }

    fn lights(
        &self,
        x: f32,
        y: f32,
        size: f32,
        pixels: &[u8; PIXELS],
        color: u32,
        semantic: bool,
        style: SignalStyle,
    ) {
        let pitch = size / 11.;
        let edge = size * 0.26;
        let center = size * 0.5;
        self.fill(x, y, size, size, edge, 0x090a0d, 1.);
        self.ring(
            x,
            y,
            size,
            size,
            edge,
            mix(0x4e5058, color, 0.32),
            0.56,
            self.px,
        );
        if style.glow > 0. {
            self.glow(
                x + center,
                y + center,
                size * 0.83,
                size * 0.83,
                color,
                0.25 * style.glow,
            );
        }
        let hot = mix(color, 0xffffff, if semantic { 0.24 } else { 0.84 });
        for (index, &pixel) in pixels.iter().enumerate() {
            let power = pixel as f32 / 15.;
            let cx = x + (index % SIDE) as f32 * pitch + 1.5 * pitch;
            let cy = y + (index / SIDE) as f32 * pitch + 1.5 * pitch;
            let radius = pitch * (0.29 + (if size <= 22. { 0.17 } else { 0.112 }) * power);
            if pixel >= 8 && style.glow > 0. {
                self.disc(
                    cx,
                    cy,
                    pitch * 0.74,
                    pitch * 0.74,
                    color,
                    power * style.glow * 0.3,
                )
            }
            let rgb = if pixel >= 11 {
                mix(color, hot, (power - 0.68) * 3.125)
            } else {
                color
            };
            self.disc(cx, cy, radius, radius, rgb, 0.13 + power * 0.87)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waiting_and_failure_have_distinct_symbols_and_colors() {
        let wait = Signal::agent(AgentStatus::Waiting);
        let error = Signal::agent(AgentStatus::Error);
        assert_eq!(STATES[wait as usize].1, 0xffbf45);
        assert_eq!(STATES[error as usize].1, 0xff5962);
        assert_ne!(wait.lights(None, 0.), error.lights(None, 0.));
    }
    #[test]
    fn every_state_has_a_readable_still_and_its_own_motion() {
        for (i, (kind, ..)) in STATES.into_iter().enumerate() {
            assert_eq!(kind as usize, i);
            let still = kind.lights(None, 0.);
            assert!(still.iter().filter(|&&v| v > 6).count() >= 4, "{kind:?}");
            assert!(STATES[..i]
                .iter()
                .all(|(previous, _)| previous.lights(None, 0.) != still));
            let start = kind.lights(Some(0.), 0.7);
            assert!((1..16).any(|f| kind.lights(Some(f as f32 * 0.1), 0.7) != start));
        }
        for (_, _, strip) in Signal::previews() {
            assert_eq!(strip.len(), 33 * PIXELS);
            assert!(strip
                .as_bytes()
                .as_chunks::<PIXELS>()
                .0
                .iter()
                .all(|frame| frame.iter().any(|v| *v > b'5')));
        }
    }
}
