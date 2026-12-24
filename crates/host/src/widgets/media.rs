//! What is playing: its cover, a wave that is also the way through it, or a
//! record that turns. The artwork gives the widget its colour.
use super::*;
use std::sync::Arc;

const WAVE: usize = 1;
const RECORD: usize = 2;
/// The most bars a wave is drawn with.
const BARS: usize = 80;
/// Degrees a record turns in a second. Slower than a real one: it is seen
/// from across a desk and not listened to.
const TURN: f32 = 24.;

#[derive(Default)]
pub struct Media {
    title: String,
    artist: String,
    art: Option<Arc<Image>>,
    playing: bool,
    seek: bool,
    buttons: [bool; 3],
    /// How far through it is, and how many steps the way there is shown in.
    share: f32,
    duration: f32,
    /// How far, and how long it is, in minutes and seconds.
    gone: String,
    whole: String,
    /// A shape that is always the same for the same track.
    wave: Vec<f32>,
    here: bool,
    face: usize,
}
fn time(seconds: f32) -> String {
    let s = seconds.max(0.) as u32;
    match s / 3600 {
        0 => format!("{}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}
/// The bars of a track: quiet at both ends, with a rise and fall that comes
/// from its name. Windows gives no picture of the sound itself.
pub fn wave(title: &str, artist: &str) -> Vec<f32> {
    let mut seed = title
        .bytes()
        .chain(artist.bytes())
        .fold(0x811c_9dc5_u32, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
        });
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed & 0xffff) as f32 / 65535.
    };
    let phases = [next(), next(), next()].map(|v| v * std::f32::consts::TAU);
    (0..BARS)
        .map(|i| {
            let t = i as f32 / BARS as f32;
            let slow = 0.5
                + 0.24 * (t * 9. + phases[0]).sin()
                + 0.16 * (t * 21. + phases[1]).sin()
                + 0.1 * (t * 4. + phases[2]).cos();
            let ends = (t.min(1. - t) * 12.).min(1.);
            ((slow * 0.62 + next() * 0.38) * (0.3 + 0.7 * ends)).clamp(0.1, 1.)
        })
        .collect()
}
impl Media {
    /// How many steps the way through is drawn in, so it is drawn again only
    /// when it would look another.
    fn steps(at: &Plan) -> f32 {
        match (at.face, at.size) {
            (RECORD, WidgetSize::Small) | (0, WidgetSize::Small) => 1.,
            (WAVE, WidgetSize::Small) => 26.,
            (WAVE, _) => 60.,
            _ => 80.,
        }
    }
    fn hue(&self, v: &View) -> u32 {
        self.art
            .as_ref()
            .map_or(v.hue, |art| readable(v.c.image_accent(art), v.p))
    }
    /// The disc of the record: its middle and radius.
    fn disc(at: &Plan) -> (f32, f32, f32) {
        match at.size {
            WidgetSize::Small => (70., 66., 54.),
            WidgetSize::Medium => (82., 82., 66.),
            WidgetSize::Large => (at.w / 2., 122., 106.),
        }
    }
    /// The picture in a square, whole, whatever its shape.
    fn cover(&self, v: &View, (x, y, side): (f32, f32, f32)) {
        let c = v.c;
        let r = v.inner(x.min(y)).max(6.).min(side / 5.);
        let Some(art) = &self.art else {
            v.plate((x, y, side, side), r);
            let mark = (side * 0.34).round();
            let at = (x + (side - mark) / 2., y + (side - mark) / 2.);
            return c.glyph(Glyph::Wave, at.0, at.1, mark, v.quiet());
        };
        let long = art.width.max(art.height).max(1) as f32;
        let (w, h) = (
            side * art.width as f32 / long,
            side * art.height as f32 / long,
        );
        let y = y + (side - h) / 2.;
        c.rounded_image_arc(art, x, y, w, h, r, false);
        c.inked(false, || c.ring(x, y, w, h, r, 0xffffff, 0.14, c.px))
    }
    /// The colour of the picture, falling on the sheet from where it stands.
    fn light(&self, v: &View, hue: u32) {
        let (at, p) = (v.at, v.p);
        if self.art.is_none() || p.contrast || !v.sable() {
            return;
        }
        let a = if p.light { 0.2 } else { 0.26 };
        v.c.radial(
            0.,
            0.,
            at.w,
            at.h,
            at.r,
            (at.h * 0.3, at.h * 0.25),
            (at.w * 0.9, at.h * 0.95),
            &[(0., hue, a), (0.5, hue, a * 0.4), (1., hue, 0.)],
            1.,
        )
    }
    fn names(&self, v: &View, (x, y, w): (f32, f32, f32), large: bool) {
        let (size, step) = if large { (17., 22.) } else { (HEAD, 20.) };
        v.text(&self.title, x, y, w, (size, 1), WHITE);
        v.text(&self.artist, x, y + step, w, (LABEL, 1), v.quiet())
    }
    fn controls(&self, v: &View) {
        let play = if self.playing {
            Glyph::Pause
        } else {
            Glyph::Play
        };
        v.round(Action::Media(0), Glyph::Prev, false);
        v.round(Action::Media(1), play, true);
        v.round(Action::Media(2), Glyph::Next, false)
    }
    /// The way through it, with both ends in figures.
    fn way(&self, v: &View, hue: u32) {
        if let Some((x, y, w, h)) = v.spot(Action::Seek(0)) {
            v.bar((x, y + h / 2. - 4., w, 8.), self.share, hue)
        }
    }
    /// How far it has come shows under the pointer. At rest only the length
    /// stands there, and nothing has to count.
    fn times(&self, v: &View, y: f32) {
        let type_ = (TINY, 1 | TABULAR);
        if self.here {
            v.text(&self.gone, M, y, 60., type_, v.quiet())
        }
        v.right(&self.whole, v.at.right(), y, 60., type_, v.quiet())
    }
    fn bars(&self, v: &View, (x, y, w, h): Box4, hue: u32) {
        let (c, p) = (v.c, v.p);
        let count = ((w / 5.) as usize).min(BARS);
        // A few bars about the head rise with the sound while it is watched.
        let lift = |i: usize| {
            let far = (i as f32 + 0.5) / count as f32 - self.share;
            let near = (1. - (far * count as f32 / 5.).abs()).max(0.);
            let beat = v
                .phase
                .filter(|_| self.playing)
                .map_or(0., |t| 0.5 + 0.5 * (t * 7. + i as f32 * 1.9).sin());
            1. + 0.35 * near * beat
        };
        let tall = |i: usize| {
            let from = i * BARS / count;
            (self.wave.get(from).copied().unwrap_or(0.1) * 0.74 * lift(i)).min(1.)
        };
        let head = self.share * count as f32;
        if v.dither() {
            let pitch = c.grid(w / count as f32);
            let rows = ((h / pitch) as usize) | 1;
            let left = x + (w - pitch * count as f32) / 2.;
            let top = y + (h - pitch * rows as f32) / 2.;
            let rest = v.waiting();
            return c.print(left, top, (count, rows), pitch, 1., |i, j| {
                let half = (rows / 2) as f32;
                let away = (j as f32 - half).abs() / (half + 0.5);
                if away > tall(i) {
                    return Tone::NONE;
                }
                let on = (head - i as f32).clamp(0., 1.);
                Tone::new(
                    (rest.light * 2.).max((0.9 - 0.4 * away) * on),
                    if on > 0.3 { hue } else { rest.color },
                )
            });
        }
        let pitch = w / count as f32;
        let wide = if p.focus { 1.5 } else { 3. };
        for i in 0..count {
            let on = (head - i as f32).clamp(0., 1.);
            let tall = (h * tall(i)).max(wide);
            let (x, y) = (
                x + pitch * i as f32 + (pitch - wide) / 2.,
                y + (h - tall) / 2.,
            );
            if on < 1. {
                c.fill(x, y, wide, tall, wide / 2., WHITE, 0.2 * (1. - on))
            }
            if on > 0. {
                let near = (1. - (head - i as f32) / 14.).clamp(0., 1.);
                let light = if p.focus { 1. } else { 0.62 + 0.38 * near };
                c.fill(x, y, wide, tall, wide / 2., hue, on * light)
            }
        }
    }
    /// A record, with the picture as its label. The light on it stands
    /// still while it turns.
    fn record(&self, v: &View, hue: u32) {
        let (c, p) = (v.c, v.p);
        let (x, y, r) = Self::disc(&v.at);
        let label = (r * 0.44).round();
        let turned = v.phase.map_or(0., |t| (t * TURN) % 360.);
        c.inked(false, || {
            c.disc(x, y, r, r, 0x0b0b0d, 1.);
            if v.dither() {
                // The grooves are rows of marks that thin toward the label.
                let pitch = c.grid(4.);
                let cells = ((r * 2. / pitch) as usize) | 1;
                let half = (cells / 2) as f32;
                let left = x - pitch * cells as f32 / 2.;
                c.print(
                    left,
                    y - pitch * cells as f32 / 2.,
                    (cells, cells),
                    pitch,
                    1.,
                    |i, j| {
                        let (u, w) = (i as f32 - half, j as f32 - half);
                        let away = u.hypot(w) * pitch;
                        if away > r - 3. || away < label + 3. {
                            return Tone::NONE;
                        }
                        // Two fans of light lie across it, as on vinyl.
                        let fan = ((2. * w.atan2(u) + 1.6).cos().max(0.)).powi(3);
                        let groove = if ((away / 8.) as usize).is_multiple_of(2) {
                            1.
                        } else {
                            0.4
                        };
                        Tone::new(0.16 + 0.6 * fan * groove, mix(hue, 0xffffff, 0.3))
                    },
                )
            } else {
                let grooves = if p.focus { 3 } else { 7 };
                for i in 0..grooves {
                    let t = (i as f32 + 1.) / (grooves + 1) as f32;
                    let g = label + (r - label) * t;
                    if p.focus {
                        c.circle(x, y, g, g, 0xffffff, 0.12, c.px)
                    } else {
                        c.circle_linear(
                            x,
                            y,
                            g,
                            g,
                            (x - g, y - g),
                            (x + g, y + g),
                            &[
                                (0., 0xffffff, 0.02),
                                (0.3, 0xffffff, 0.24),
                                (0.5, 0xffffff, 0.03),
                                (0.72, 0xffffff, 0.16),
                                (1., 0xffffff, 0.02),
                            ],
                            1.,
                        )
                    }
                }
                c.circle(x, y, r - 0.5, r - 0.5, 0xffffff, 0.16, c.px)
            }
            c.rotated(turned, x, y, || match &self.art {
                Some(art) => {
                    // The middle of the picture fills the label.
                    c.rounded_image_arc(
                        art,
                        x - label,
                        y - label,
                        label * 2.,
                        label * 2.,
                        label,
                        false,
                    )
                }
                None => {
                    c.disc(x, y, label, label, hue, 1.);
                    c.fill(x - label * 0.6, y - 1., label * 0.3, 2., 1., 0x0b0b0d, 0.7)
                }
            });
            c.circle(x, y, label, label, 0x000000, 0.5, 1.);
            c.disc(x, y, 3., 3., 0x0b0b0d, 1.);
            c.disc(x, y, 1.5, 1.5, 0xffffff, 0.8)
        })
    }
}
impl Part for Media {
    fn feed(&mut self, s: &Sources, at: &Plan) -> bool {
        let p = s.player;
        self.face = at.face;
        let elapsed = p.at.map_or(0., |t| t.elapsed().as_secs_f32());
        let share = p.fraction(elapsed);
        let steps = Self::steps(at);
        let same_art = match (&self.art, &p.art) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        let playing = p.rate > 0. && !p.title.is_empty();
        let named = self.title == p.title && self.artist == p.artist;
        if !named {
            self.title.clone_from(&p.title);
            self.artist.clone_from(&p.artist);
            self.wave = wave(&p.title, &p.artist)
        }
        let gone = if self.here && p.duration > 0. {
            time(share * p.duration)
        } else {
            String::new()
        };
        let changed = !named
            || !same_art
            || playing != self.playing
            || (share * steps) as u32 != (self.share * steps) as u32
            || gone != self.gone
            || p.buttons != self.buttons
            || p.seek != self.seek
            || p.duration != self.duration;
        self.art.clone_from(&p.art);
        (self.playing, self.seek, self.buttons) = (playing, p.seek, p.buttons);
        (self.share, self.duration, self.gone) = (share, p.duration, gone);
        self.whole = if p.duration > 0. {
            time(p.duration)
        } else {
            String::new()
        };
        changed
    }
    fn due(&self, s: &Sources, at: &Plan) -> f64 {
        let steps = Self::steps(at);
        if !self.playing || self.duration <= 0. || (steps <= 1. && !self.here) {
            return f64::INFINITY;
        }
        if self.here && steps > 1. {
            // It counts while someone looks.
            return 1.;
        }
        let into = (self.share * steps).fract();
        let one = self.duration / steps / s.player.rate.max(0.1);
        f64::from((1. - into) * one).max(1.)
    }
    fn spots(&self, at: &Plan, out: &mut Vec<Spot>) {
        if self.title.is_empty() {
            return;
        }
        let mut put = |action, x: f32, y: f32, w: f32, h: f32| {
            let shown = match action {
                Action::Media(i) if i != 1 => self.buttons[usize::from(i)],
                Action::Seek(_) => self.seek && self.duration > 0.,
                _ => true,
            };
            if shown {
                out.push(Spot {
                    action,
                    at: (x, y, w, h),
                })
            }
        };
        let [prev, play, next] = [0, 1, 2].map(Action::Media);
        let right = at.right();
        match (at.size, at.face) {
            (WidgetSize::Small, WAVE) => {
                put(prev, M, 114., 32., 32.);
                put(play, 64., 112., 36., 36.);
                put(next, 116., 114., 32., 32.);
                put(Action::Seek(0), M, 52., at.room(), 52.)
            }
            (WidgetSize::Small, RECORD) => put(play, right - 36., 112., 36., 36.),
            (WidgetSize::Small, _) => put(play, right - 40., 38., 40., 40.),
            (WidgetSize::Medium, WAVE) => {
                put(prev, right - 116., 22., 32., 32.);
                put(play, right - 78., 20., 36., 36.);
                put(next, right - 32., 22., 32., 32.);
                put(Action::Seek(0), M, 72., at.room(), 72.)
            }
            (WidgetSize::Medium, _) => {
                put(prev, 164., 112., 32., 32.);
                put(play, 206., 108., 40., 40.);
                put(next, 256., 112., 32., 32.);
                put(Action::Seek(0), 164., 68., right - 164., 24.)
            }
            (WidgetSize::Large, WAVE) => {
                let x = at.w / 2.;
                put(prev, x - 84., at.h - 66., 40., 40.);
                put(play, x - 28., at.h - 74., 56., 56.);
                put(next, x + 44., at.h - 66., 40., 40.);
                put(Action::Seek(0), M, 120., at.room(), at.h - 236.)
            }
            (WidgetSize::Large, RECORD) => {
                put(prev, right - 120., 248., 32., 32.);
                put(play, right - 80., 244., 40., 40.);
                put(next, right - 32., 248., 32., 32.);
                put(Action::Seek(0), M, 292., at.room(), 24.)
            }
            (WidgetSize::Large, _) => {
                let x = (M + Self::side(at) + at.w) / 2.;
                let y = M + Self::side(at) / 2.;
                put(prev, x - 20., y - 84., 40., 40.);
                put(play, x - 28., y - 28., 56., 56.);
                put(next, x - 20., y + 44., 40., 40.);
                put(Action::Seek(0), M, at.h - 62., at.room(), 24.)
            }
        }
        put(Action::Open, 0., 0., at.w, at.h)
    }
    fn point(&mut self, _: Option<Action>, here: bool) -> bool {
        std::mem::replace(&mut self.here, here) != here
    }
    fn lights(&self) -> (bool, bool) {
        let on = self.playing;
        (on && self.face != 0, on && self.face == RECORD)
    }
    fn live(&self, at: &Plan) -> Option<Box4> {
        let (x, y, r) = Self::disc(at);
        (at.face == RECORD && !self.title.is_empty()).then_some((
            x - r - 1.,
            y - r - 1.,
            2. * r + 2.,
            2. * r + 2.,
        ))
    }
    fn draw_live(&self, v: &View) {
        if v.at.face == RECORD && !self.title.is_empty() {
            self.record(v, self.hue(v))
        }
    }
    fn draw(&self, v: &View) {
        if self.title.is_empty() {
            return v.empty(
                Glyph::Wave,
                "Nothing playing",
                "Play something and it shows here",
            );
        }
        let (at, hue) = (v.at, self.hue(v));
        let room = at.room();
        self.light(v, hue);
        match (at.size, at.face) {
            (WidgetSize::Small, WAVE) => {
                v.text(&self.title, M, 22., room, (BODY, 1), WHITE);
                v.text(&self.artist, M, 40., room, (LABEL, 1), v.quiet());
                self.bars(v, (M, 52., room, 52.), hue)
            }
            (WidgetSize::Small, RECORD) => v.text(&self.title, M, 140., 88., (LABEL, 1), WHITE),
            (WidgetSize::Small, _) => {
                self.cover(v, (M, M, 80.));
                v.text(&self.title, M, 118., room, (BODY, 1), WHITE);
                v.text(&self.artist, M, 137., room, (LABEL, 1), v.quiet())
            }
            (WidgetSize::Medium, WAVE) => {
                self.cover(v, (M, M, 44.));
                self.names(v, (72., 29., at.right() - 72. - 128.), false);
                self.bars(v, (M, 72., room, 72.), hue)
            }
            (WidgetSize::Medium, face) => {
                if face == 0 {
                    self.cover(v, (M, M, 132.))
                }
                self.names(v, (164., 28., at.right() - 164.), false);
                self.way(v, hue)
            }
            (WidgetSize::Large, WAVE) => {
                self.cover(v, (M, M, 88.));
                self.names(v, (120., 50., at.right() - 120.), true);
                self.bars(v, (M, 120., room, at.h - 236.), hue);
                self.times(v, at.h - 98.)
            }
            (WidgetSize::Large, RECORD) => {
                self.names(v, (M, 254., room - 132.), true);
                self.way(v, hue);
                self.times(v, 322.)
            }
            (WidgetSize::Large, _) => {
                let side = Self::side(&at);
                self.cover(v, (M, M, side));
                self.names(v, (M, at.h - 98., room), true);
                self.way(v, hue);
                self.times(v, at.h - 22.)
            }
        }
        self.controls(v)
    }
    fn natural(&self, _: &Plan) -> f32 {
        if self.title.is_empty() {
            164.
        } else {
            340.
        }
    }
    fn glance(&self) -> Glance {
        if self.title.is_empty() {
            return Glance {
                label: String::new(),
                figure: String::new(),
                words: "Nothing playing".into(),
                picture: Picture::Mark(Glyph::Wave),
                action: Action::Open,
            };
        }
        Glance {
            label: if self.playing { "Playing" } else { "Paused" }.into(),
            figure: String::new(),
            words: if self.artist.is_empty() {
                self.title.clone()
            } else {
                format!("{}, {}", self.title, self.artist)
            },
            picture: Picture::Ring(self.share),
            action: Action::Media(1),
        }
    }
}
impl Media {
    /// The side of the cover in the large one.
    fn side(at: &Plan) -> f32 {
        (at.h - 136.).min(at.w - 128.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_track_keeps_its_wave_and_another_has_another() {
        let one = wave("Night train", "The Quiet Hours");
        assert_eq!(one, wave("Night train", "The Quiet Hours"));
        assert_ne!(one, wave("Night trains", "The Quiet Hours"));
        assert_eq!(one.len(), BARS);
        assert!(one.iter().all(|v| (0.1..=1.).contains(v)));
        assert_eq!((time(61.4), time(3725.)), ("1:01".into(), "1:02:05".into()))
    }
}
