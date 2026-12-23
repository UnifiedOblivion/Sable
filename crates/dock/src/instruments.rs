//! The instruments on the Dock's wing: the weather, the clock and whatever
//! else the user put there. Each is a small picture in the face the user
//! chose for its kind, with its reading beside it. One with nothing to say
//! folds up to its mark.
use super::*;

/// How many kinds of widget there are. What the Dock keeps for each of them
/// is found by `kind as usize`.
pub(crate) const KINDS: usize = WidgetKind::ALL.len();

/// What an instrument shows now. The clock takes the time from what the Dock
/// is drawn with, and the weather its sky from [`Dock::weather`].
#[derive(Clone, Debug, Default)]
pub struct Reading {
    /// The figure, as short as it reads: `24 min`, `38%`.
    pub figure: String,
    /// What it is a figure of, on a second line.
    pub words: String,
    /// Shares from nought to one: what a gauge, a cell or two rings show.
    pub values: Vec<f32>,
    /// Shares side by side: the hours ahead, the last loads, a track's wave.
    pub row: Vec<f32>,
    /// It has nothing to say: no track, no session, no battery.
    pub quiet: bool,
    /// It runs: a track plays, a session counts, a battery charges.
    pub on: bool,
    /// It has come to its end: a session that was just finished.
    pub done: bool,
    /// It runs out.
    pub low: bool,
    pub art: Option<Arc<Image>>,
}
impl PartialEq for Reading {
    fn eq(&self, o: &Self) -> bool {
        self.figure == o.figure
            && self.words == o.words
            && self.values == o.values
            && self.row == o.row
            && (self.quiet, self.on, self.done, self.low) == (o.quiet, o.on, o.done, o.low)
            && self.art.as_ref().map(Arc::as_ptr) == o.art.as_ref().map(Arc::as_ptr)
    }
}
impl Reading {
    fn value(&self, i: usize) -> f32 {
        self.values.get(i).copied().unwrap_or(0.)
    }
}

/// The name an instrument goes by among the Dock's items.
pub fn instrument_id(kind: WidgetKind) -> String {
    format!("dock:{}", kind.label())
}
/// The instrument an item's name belongs to.
pub fn instrument_of(id: &str) -> Option<WidgetKind> {
    let name = id.strip_prefix("dock:")?;
    let mut kinds = WidgetKind::ALL.iter().copied();
    kinds.find(|k| k.on_dock() && k.label() == name)
}

// The faces, by their place in `WidgetKind::faces`.
const DIAL: usize = 1;
const FLIP: usize = 2;
const POINTS: usize = 3;
const HOURS: usize = 1;
const GAUGE: usize = 2;
const TICKS: usize = 1;
const DOTS: usize = 2;
const WAVE: usize = 1;
const RECORD: usize = 2;
const BARS: usize = 1;
const TRACE: usize = 2;
const CELL_RING: usize = 1;
const CELL_TICKS: usize = 2;

/// Points across the timer's square of points.
const SQUARE: usize = 5;
/// Seconds a clock's digits take to turn over.
const TURN: f32 = 0.5;
/// Degrees a record turns in a second.
const SPIN: f32 = 72.;

/// Where one instrument stands on the wing, measured from the wing's start.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Seat {
    pub kind: WidgetKind,
    pub x: f32,
    /// How wide it is now, and how wide it is once it rests.
    pub w: f32,
    whole: f32,
    /// What its cell keeps clear on the left and on the right of its plate.
    lead: f32,
    trail: f32,
    /// It is on its way off the wing.
    gone: bool,
}
impl Seat {
    /// The box the pointer lights: its well in Separate, and in the other
    /// styles a plate laid inside its cell. Its left edge and its width.
    pub fn plate(&self) -> (f32, f32) {
        (
            self.x + self.lead,
            (self.w - self.lead - self.trail).max(0.),
        )
    }
}
/// The sizes one Dock style draws its instruments in.
#[derive(Clone, Copy)]
struct Scale {
    k: f32,
    /// The space on either side, the space between a picture and its
    /// reading, and how large a round picture is.
    pad: f32,
    gap: f32,
    sky: f32,
}
/// What every instrument is drawn with.
struct Pen<'a, 'b> {
    c: &'a Canvas<'b>,
    p: Palette,
    /// The accent, and how much of it the hover light takes.
    light: (u32, f32),
    /// The middle of the panel, and its height.
    y: f32,
    h: f32,
    scale: Scale,
    /// Two lines, and not one.
    split: bool,
    phase: Option<f32>,
}
/// How a line of text is set in the box it is given.
#[derive(Clone, Copy)]
struct Line {
    size: f32,
    weight: u8,
    centred: bool,
    alpha: f32,
}
impl Pen<'_, '_> {
    /// Ink on smoked glass carries a shade, so it reads over any desktop.
    fn line(&self, t: &str, (x, y, w): (f32, f32, f32), style: Line) {
        let c = self.c;
        let draw = |y: f32, n: u32| {
            if style.centred {
                c.text_center(t, x, y, w, style.size, style.weight, n)
            } else {
                c.text(t, x, y, w, style.size, style.weight, n)
            }
        };
        if self.p.glass && !self.p.light {
            c.fade(0.55 * style.alpha, || draw(y + 1., 0))
        }
        c.fade(style.alpha, || draw(y, WHITE))
    }
    /// The figure an instrument is read by.
    fn figure(&self) -> Line {
        Line {
            size: 13. * self.scale.k,
            weight: 1,
            centred: false,
            alpha: 1.,
        }
    }
    /// What it is a figure of. It comes up to full ink under the pointer.
    fn detail(&self, hot: f32) -> Line {
        Line {
            size: 10.5,
            weight: 0,
            centred: false,
            alpha: 0.81 + 0.19 * hot,
        }
    }
    fn wide(&self, t: &str, style: Line) -> f32 {
        self.c.measure(t, style.size, style.weight)
    }
    /// The second colour of two in one picture: ink, so they are told apart
    /// by more than their place.
    fn second(&self) -> u32 {
        if self.p.light {
            0x3a3f4c
        } else {
            0xcfd3de
        }
    }
    /// What is not lit yet of something that will be.
    fn waiting(&self) -> Tone {
        Tone::new(if self.p.contrast { 0.42 } else { 0.24 }, self.p.ink())
    }
}

impl Dock {
    /// Give an instrument what it shows now. True when that changes the
    /// picture. The wing eases to the room it needs.
    pub fn read(&mut self, kind: WidgetKind, now: Reading) -> bool {
        if self.readings[kind as usize] == now {
            return false;
        }
        let was = self.widths();
        self.readings[kind as usize] = now;
        self.reseat(was);
        true
    }
    pub fn reading(&self, kind: WidgetKind) -> &Reading {
        &self.readings[kind as usize]
    }
    /// The time changes from this one. A clock with digits that turn starts
    /// to turn them.
    pub fn turn_from(&mut self, time: &str) {
        let face = self.prefs.face(WidgetKind::Clock);
        if matches!(face, FLIP | POINTS) && self.prefs.show_clock {
            let old = meridiem(time).map_or(time, |t| t.0);
            self.turned = Some((old.to_owned(), 0.))
        }
    }
    /// Move the instruments one frame. `over` is the one under the pointer.
    pub(crate) fn move_instruments(
        &mut self,
        over: Option<WidgetKind>,
        dt: f32,
        reduce: bool,
        instant: bool,
    ) -> bool {
        let mut moving = false;
        for ease in &mut self.ease {
            moving |= ease.step(0., 22., dt, reduce)
        }
        let ease = &self.ease;
        self.leaving.retain(|(kind, _)| ease[*kind as usize].x > 0.);
        let feedback = self.prefs.dock_widget_hover != DockWidgetHover::Off;
        for kind in WidgetKind::ALL.iter().copied().filter(|k| k.on_dock()) {
            let i = kind as usize;
            moving |= self.utility_hot[i].fade(over == Some(kind), 0.125, 0.195, dt, instant);
            let pressed = feedback && self.utility_down == Some(kind);
            let to = if pressed { 1. } else { 0. };
            moving |= self.utility_press[i].step(to, 48., dt, instant)
        }
        if let Some((_, t)) = &mut self.turned {
            *t += dt / TURN;
            if *t >= 1. || reduce {
                self.turned = None
            }
            moving = true
        }
        // What runs is seen to run under the pointer and rests elsewhere.
        let animate = self.prefs.icon_micro_animations && !reduce;
        if animate && over.is_some_and(|kind| self.runs(kind)) {
            self.wing_time = (self.wing_time + dt * self.prefs.animation_speed.factor()) % 3600.;
            moving = true
        }
        moving
    }
    /// Whether the picture of this kind has something in it that moves.
    pub(crate) fn runs(&self, kind: WidgetKind) -> bool {
        let (r, face) = (&self.readings[kind as usize], self.prefs.face(kind));
        match kind {
            WidgetKind::Timer => r.on && face != DOTS,
            WidgetKind::Media => r.on && face != 0,
            WidgetKind::Battery => r.on && face != 0,
            WidgetKind::System => face == TRACE,
            _ => false,
        }
    }
    /// How far the instruments are from the room they will have.
    pub(crate) fn easing(&self) -> f32 {
        self.ease.iter().map(|e| e.x.abs()).sum()
    }

    // ---- The room each of them has ----

    /// How wide each instrument is now, by its kind.
    pub(crate) fn widths(&self) -> [f32; KINDS] {
        let mut all = [0.; KINDS];
        for seat in self.seats() {
            all[seat.kind as usize] = seat.w
        }
        all
    }
    /// Something changed the room the instruments need. They start from the
    /// widths they had. One that is gone gives up its room from where it
    /// stood: call this after `leave`.
    pub(crate) fn reseat(&mut self, was: [f32; KINDS]) {
        self.ease = [Spring::default(); KINDS];
        let now = self.widths();
        for (i, ease) in self.ease.iter_mut().enumerate() {
            ease.x = was[i] - now[i]
        }
    }
    /// Take new preferences. An instrument they no longer name keeps its
    /// place while it leaves.
    pub(crate) fn adopt(&mut self, prefs: &Preferences) {
        let was = self.widths();
        let stood: Vec<_> = self.seats().map(|s| s.kind).collect();
        self.prefs = prefs.clone();
        self.leaving = stood
            .into_iter()
            .enumerate()
            .filter(|(_, kind)| was[*kind as usize] > 0.)
            .filter(|(_, kind)| !prefs.dock_instruments().any(|k| k == *kind))
            .map(|(at, kind)| (kind, at))
            .collect();
        self.reseat(was)
    }
    /// Every instrument from left to right, with those that are leaving.
    pub(crate) fn seats(&self) -> impl Iterator<Item = Seat> {
        let mut all: [Option<Seat>; KINDS] = [None; KINDS];
        let blank = |kind, gone| Seat {
            kind,
            x: 0.,
            w: 0.,
            whole: 0.,
            lead: 0.,
            trail: 0.,
            gone,
        };
        let mut count = 0;
        for kind in self.prefs.dock_instruments().take(KINDS) {
            all[count] = Some(blank(kind, false));
            count += 1
        }
        let shown = count;
        for &(kind, at) in &self.leaving {
            let at = at.min(count);
            if count < KINDS && !all[..count].iter().flatten().any(|s| s.kind == kind) {
                all.copy_within(at..count, at + 1);
                all[at] = Some(blank(kind, true));
                count += 1
            }
        }
        // A well stands a full inset from the ends of the wing, and half the
        // gap from the edge of a cell it shares with another.
        let separate = self.prefs.dock_widget_style == DockWidgetStyle::Separate;
        let (inset, gap) = if separate {
            (WELL_INSET, WELL_GAP)
        } else {
            (PLATE_INSET, PLATE_GAP)
        };
        let (mut x, mut n) = (0., 0);
        for seat in all.iter_mut().flatten() {
            seat.lead = if n == 0 && !seat.gone {
                inset
            } else {
                gap / 2.
            };
            n += usize::from(!seat.gone);
            seat.trail = if n == shown && !seat.gone {
                inset
            } else {
                gap / 2.
            };
            let margins = if separate { seat.lead + seat.trail } else { 0. };
            seat.whole = self.body(seat.kind) + margins;
            let rest = if seat.gone { 0. } else { seat.whole };
            seat.x = x;
            seat.w = (rest + self.ease[seat.kind as usize].x).max(0.);
            x += seat.w
        }
        all.into_iter().flatten()
    }
    /// The room the instruments need at rest.
    #[cfg(test)]
    pub(crate) fn wing(&self) -> f32 {
        self.seats().filter(|s| !s.gone).map(|s| s.whole).sum()
    }
    /// The room they have now.
    pub fn utility_width(&self) -> f32 {
        self.seats().map(|s| s.w).sum()
    }
    /// Where the wing starts in the Dock's own coordinates.
    fn wing_start(&self) -> f32 {
        let l = self.layout();
        if self.leading() {
            l.left
        } else {
            l.divider
        }
    }
    /// The middle of one instrument in the Dock's own coordinates: where a
    /// popover about it hangs. An instrument that is hidden answers with the
    /// middle of the wing.
    pub fn utility_anchor(&self, kind: WidgetKind) -> f32 {
        let mut seats = self.seats().filter(|s| !s.gone);
        let Some(seat) = seats.find(|s| s.kind == kind) else {
            return self.utility_center();
        };
        let (x, w) = seat.plate();
        self.wing_start() + x + w * 0.5
    }
    pub fn utility_at(&self, x: f32) -> Option<WidgetKind> {
        let width = self.utility_width();
        let at = x - self.wing_start();
        if width < 1. || !(0. ..=width).contains(&at) {
            return None;
        }
        let seat = self.seats().filter(|s| s.w > 0.).find(|s| {
            // The last of them has the edge of the wing too.
            at < s.x + s.w || s.x + s.w >= width
        })?;
        (!seat.gone).then_some(seat.kind)
    }
    pub fn finish_utility(&mut self, x: f32) -> Option<WidgetKind> {
        let down = self.utility_down.take()?;
        (self.utility_at(x) == Some(down)).then_some(down)
    }
    /// The sizes of the chosen style. Compact scales with the row, and so
    /// does the Dial's round picture. The others are drawn at full size.
    fn scale(&self) -> Scale {
        let p = &self.prefs;
        let (k, pad, gap, sky) = match p.dock_widget_style {
            DockWidgetStyle::Integrated => (1., 9., 7., 25.),
            DockWidgetStyle::Separate => (1., 9., 6., 23.),
            DockWidgetStyle::Compact => {
                let k = Self::compact_scale(p);
                (k, 6. * k, 5. * k, 17. * k)
            }
            DockWidgetStyle::Dial => (1., DIAL_PAD, DIAL_GAP, Self::dial_size(p)),
        };
        Scale { k, pad, gap, sky }
    }
    /// How wide the picture of a kind is in the face it wears. None for a
    /// clock that is read from its digits.
    fn picture(&self, kind: WidgetKind, scale: Scale) -> f32 {
        let dial = self.prefs.dock_widget_style == DockWidgetStyle::Dial;
        // The Dial's round pictures are large already.
        let round = if dial {
            scale.sky
        } else {
            (scale.sky * 1.2).round()
        };
        let wide = (scale.sky.min(28.) * 1.5).round();
        let face = self.prefs.face(kind);
        match (kind, face) {
            (WidgetKind::Clock, 0) if dial => scale.sky,
            (WidgetKind::Clock, DIAL) => round,
            (WidgetKind::Clock, _) => 0.,
            (WidgetKind::Weather, HOURS) => wide,
            (WidgetKind::Weather, GAUGE) => round,
            (WidgetKind::Weather, _) => scale.sky,
            (WidgetKind::Timer, TICKS)
            | (WidgetKind::Media, WAVE)
            | (WidgetKind::System, TRACE)
            | (WidgetKind::Battery, CELL_TICKS) => wide,
            (WidgetKind::System, BARS) => (scale.sky.min(28.) * 0.72).round(),
            (WidgetKind::Battery, 0) => (scale.sky.min(28.) * 1.36).round(),
            _ => round,
        }
    }
    /// The room the reading of a kind is given. It is the same whatever the
    /// figure, so the icons stand still while the instruments count.
    fn words_room(&self, kind: WidgetKind, scale: Scale) -> f32 {
        use DockWidgetStyle::*;
        let p = &self.prefs;
        let style = p.dock_widget_style;
        let twelve = p.clock_format == ClockFormat::Hour12;
        let two = p.dock_details && style != Compact;
        let room = match kind {
            WidgetKind::Clock => match (p.face(kind), style) {
                (DIAL, _) if two => 40.,
                (DIAL, _) => 0.,
                (FLIP, _) => {
                    let own = self.flip_height(1.) * 3.44;
                    own + if twelve { 17. } else { 0. }
                }
                (POINTS, _) if twelve => 72.,
                (POINTS, _) => 54.,
                (_, Integrated) if twelve => 70.,
                (_, Integrated) => 47.,
                (_, Separate) if twelve => 58.,
                (_, Separate) => 46.,
                (_, Compact) if twelve => 56.,
                (_, Dial) if twelve => DIAL_READING.1,
                (_, Compact | Dial) => DIAL_READING.0,
            },
            WidgetKind::Weather => match style {
                Integrated | Separate => 33.,
                Compact => 28.,
                Dial => DIAL_READING.0,
            },
            WidgetKind::Media => self.name_room(kind, two, 104.),
            WidgetKind::Timer if two => self.name_room(kind, two, 80.),
            WidgetKind::Timer => 44.,
            _ if two => 54.,
            _ => 34.,
        };
        room * scale.k
    }
    /// The room for a name someone gave: about as wide as it is written, at
    /// most `most`. The layout has no canvas to measure it on.
    fn name_room(&self, kind: WidgetKind, two: bool, most: f32) -> f32 {
        let r = &self.readings[kind as usize];
        let figure = r.figure.chars().count() as f32 * 7.4;
        let words = r.words.chars().count() as f32 * if two { 5.7 } else { 0. };
        ((figure.max(words) / 6.).ceil() * 6.).clamp(48., most)
    }
    /// How tall the cards of a clock that turns them are.
    fn flip_height(&self, k: f32) -> f32 {
        match self.prefs.dock_widget_style {
            DockWidgetStyle::Compact => 17. * k,
            DockWidgetStyle::Dial => 24.,
            _ => 20.,
        }
    }
    /// The width of an instrument without what a well keeps clear of it.
    fn body(&self, kind: WidgetKind) -> f32 {
        let scale = self.scale();
        if self.readings[kind as usize].quiet {
            return (2. * scale.pad + scale.sky.min(28.)).round();
        }
        let (picture, words) = (self.picture(kind, scale), self.words_room(kind, scale));
        let gap = match (picture > 0., words > 0.) {
            (true, true) => scale.gap,
            // A dial alone stands as clear of its neighbours as text does.
            (true, false) => scale.pad,
            _ => 0.,
        };
        (2. * scale.pad + picture + gap + words).round()
    }
    /// How far above and below the middle of the panel the instruments reach.
    pub(crate) fn wing_reach(&self, h: f32) -> f32 {
        let (split, scale) = (self.detailed(h), self.scale());
        let words = match self.prefs.dock_widget_style {
            _ if split => 16.,
            DockWidgetStyle::Dial => 8.,
            DockWidgetStyle::Compact => 9.5 * scale.k,
            _ => 13.5,
        };
        self.seats().fold(words, |most, seat| {
            let picture = self.picture(seat.kind, scale).min(h - 24.).max(12.);
            let turns =
                seat.kind == WidgetKind::Clock && self.prefs.face(WidgetKind::Clock) == FLIP;
            let own = match self.tall(seat.kind) {
                _ if turns => self.flip_height(scale.k) * 0.5 + if split { 7. } else { 0. },
                Some(share) => picture * share * 0.5,
                None if picture > 12. => picture * 0.5 + 1.5,
                None => 0.,
            };
            most.max(own)
        })
    }
    /// How tall a wide picture is, as a share of its width. None for a round
    /// one, which is as tall as it is wide.
    fn tall(&self, kind: WidgetKind) -> Option<f32> {
        match (kind, self.prefs.face(kind)) {
            (WidgetKind::Weather, HOURS) => Some(0.56),
            (WidgetKind::Timer, TICKS) | (WidgetKind::Battery, CELL_TICKS) => Some(0.4),
            (WidgetKind::Media, WAVE) | (WidgetKind::System, TRACE) => Some(0.56),
            (WidgetKind::System, BARS) => Some(1.2),
            (WidgetKind::Battery, 0) => Some(0.5),
            _ => None,
        }
    }

    // ---- Drawing ----

    /// The instruments in the chosen style, from the wing's start.
    pub(crate) fn utilities(
        &self,
        c: &Canvas,
        p: Palette,
        time: &str,
        (start, top, h): (f32, f32, f32),
        light: (u32, f32),
    ) {
        let style = self.prefs.dock_widget_style;
        let separate = style == DockWidgetStyle::Separate;
        let dial = style == DockWidgetStyle::Dial;
        // A well is always there. A plate is there only under the pointer.
        let inset = if separate { WELL_INSET } else { PLATE_INSET };
        let pen = Pen {
            c,
            p,
            light,
            y: top + h * 0.5 - 1.,
            h,
            scale: self.scale(),
            split: self.detailed(h),
            phase: Motion::of(&self.prefs, self.reduced).phase(self.wing_time),
        };
        for seat in self.seats().filter(|s| s.w >= 1.) {
            let i = seat.kind as usize;
            let hot = self.utility_hot[i].x;
            let (x, w) = seat.plate();
            // One that comes or goes fades with the room it has.
            let there = if self.ease[i].x == 0. {
                1.
            } else {
                (1. - (seat.w - seat.whole).abs() / seat.whole.max(1.)).clamp(0., 1.)
            };
            if (separate || hot > 0.) && w > 4. {
                let press = self.utility_press[i].x.clamp(0., 1.);
                let shown = if seat.gone { there } else { 1. };
                // Dial carries the accent on its instruments instead, and
                // Dither in the light printed along the shelf.
                c.fade(shown, || {
                    self.ground(
                        c,
                        p,
                        (start + x, top + inset, w, h - 2. * inset),
                        (inset, separate, !dial && !self.prints(p)),
                        (hot, press),
                        light,
                    )
                })
            }
            // What it shows is laid out for the room it rests in, and stands
            // in the middle of the room it has.
            let whole = if separate {
                seat.whole - seat.lead - seat.trail
            } else {
                seat.whole
            };
            let from = if separate { x } else { seat.x };
            let have = if separate { w } else { seat.w };
            let cell = (start + from + (have - whole) * 0.5, whole);
            let draw = || self.instrument(&pen, seat.kind, time, cell, hot);
            if self.ease[i].x == 0. {
                draw()
            } else {
                c.clip(start + seat.x, top, seat.w, h, || c.fade(there, draw))
            }
        }
    }
    fn instrument(&self, pen: &Pen, kind: WidgetKind, time: &str, (x, w): (f32, f32), hot: f32) {
        let r = &self.readings[kind as usize];
        if r.quiet {
            let size = (pen.scale.sky.min(28.) * 0.76).round();
            let mark = match kind {
                WidgetKind::Timer => Glyph::Timer,
                WidgetKind::Media => Glyph::Music,
                WidgetKind::Battery => Glyph::Power,
                _ => Glyph::Vitals,
            };
            let (c, p) = (pen.c, pen.p);
            let ink = if p.contrast { 0.85 } else { 0.5 };
            let at = (c.snap(x + (w - size) / 2.), c.snap(pen.y + 0.5 - size / 2.));
            return c.fade(ink + (1. - ink) * hot, || {
                c.glyph(mark, at.0, at.1, size, WHITE)
            });
        }
        match kind {
            WidgetKind::Clock => self.clock(pen, time, (x, w), hot),
            WidgetKind::Weather => match &self.weather {
                Some((_, temp)) => {
                    // One line has no room for the unit, and 72° says enough.
                    let one = self.prefs.dock_widget_style == DockWidgetStyle::Compact;
                    let figure = if one {
                        temp.trim_end_matches(|ch: char| ch.is_ascii_alphabetic())
                    } else {
                        temp.as_str()
                    };
                    let words = self.weather.as_ref().map_or("", |w| condition(w.0));
                    self.block(pen, kind, (figure, words), (x, w), hot)
                }
                None => {
                    let style = Line {
                        centred: true,
                        ..pen.figure()
                    };
                    pen.line("—°", (x, pen.y, w), style)
                }
            },
            _ => self.block(pen, kind, (&r.figure, &r.words), (x, w), hot),
        }
    }
    /// A picture and its reading as one block, with both lines on one left
    /// edge. Dial starts the block at the cell's edge, so its instruments
    /// keep step. The others centre it.
    fn block(
        &self,
        pen: &Pen,
        kind: WidgetKind,
        (figure, words): (&str, &str),
        (x, w): (f32, f32),
        hot: f32,
    ) {
        let (c, scale) = (pen.c, pen.scale);
        let r = &self.readings[kind as usize];
        let (first, second) = (pen.figure(), pen.detail(hot));
        let split = pen.split && !words.is_empty();
        let room = self.words_room(kind, scale);
        let words = if split { words } else { "" };
        let picture = self.picture(kind, scale).min(match self.tall(kind) {
            Some(_) => f32::INFINITY,
            None => (pen.h - 24.).max(12.),
        });
        let wide = pen
            .wide(figure, first)
            .max(if split { pen.wide(words, second) } else { 0. });
        let from = if self.prefs.dock_widget_style == DockWidgetStyle::Dial {
            x + scale.pad
        } else {
            let own = picture + scale.gap + wide.min(room + 2.);
            c.snap(x + ((w - own) / 2.).max(4.))
        };
        self.paint(pen, kind, (from, pen.y + 0.5, picture), hot);
        let text = from + picture + scale.gap;
        // A name is cut where its room ends. A figure never is.
        let named = matches!(kind, WidgetKind::Media | WidgetKind::Timer);
        let room = if named {
            room + 1.
        } else {
            (x + w - text).max(room)
        };
        let ink = if kind == WidgetKind::Media && !r.on {
            0.72 + 0.28 * hot
        } else {
            1.
        };
        let at = if split { pen.y - 6. } else { pen.y };
        let first = Line {
            alpha: ink,
            ..first
        };
        pen.line(figure, (text, at, room), first);
        if split {
            pen.line(words, (text, pen.y + 9.5, room), second)
        }
    }
    /// The picture of a kind, `size` wide, with its left edge at `x` and its
    /// middle at `y`.
    fn paint(&self, pen: &Pen, kind: WidgetKind, (x, y, size): (f32, f32, f32), hot: f32) {
        let (c, p) = (pen.c, pen.p);
        let r = &self.readings[kind as usize];
        let face = self.prefs.face(kind);
        let tall = self.tall(kind).map_or(size, |share| size * share);
        let area = (x, c.snap(y - tall / 2.), size, tall);
        // Focus draws its gauges in ink, and these stand beside them.
        let hue = if r.low {
            [ASKS.0, ASKS.1][usize::from(p.light)]
        } else if p.focus {
            WHITE
        } else {
            pen.light.0
        };
        let phase = pen.phase.filter(|_| self.runs(kind));
        let ring = |value: f32, r_: f32, hue: u32| {
            let width = (size * 0.1).clamp(2., 3.5);
            let gauge = RingGauge {
                x: x + size / 2.,
                y,
                r: r_ - width / 2.,
                width,
                value,
                done: if r.done { 1. } else { 0. },
            };
            c.ring_gauge(gauge, phase, hue, p)
        };
        match (kind, face) {
            (WidgetKind::Weather, HOURS) if !r.row.is_empty() => {
                c.bar_gauge(area, &r.row, Some(0), hue, p)
            }
            (WidgetKind::Weather, _) => {
                let Some((sky, _)) = &self.weather else {
                    return;
                };
                let gauge = face == GAUGE && !r.values.is_empty();
                let mark = if gauge { (size * 0.5).round() } else { size };
                if gauge {
                    ring(r.value(0), size / 2., hue)
                } else if self.prefs.dock_widget_style == DockWidgetStyle::Dial
                    && hot > 0.
                    && !p.focus
                {
                    // The sky is the Dial's weather instrument. It takes
                    // the accent as the clock's rim does.
                    let (cx, far) = (x + size / 2., size * 0.74);
                    let strength = (0.34 * hot * pen.light.1).min(0.6);
                    c.glow(cx, y, far, far, hue, strength)
                }
                c.weather_mark(
                    *sky,
                    x + (size - mark) / 2.,
                    y - mark / 2.,
                    mark,
                    self.sky_motion.x,
                    self.icon_time,
                    self.dither(p),
                )
            }
            (WidgetKind::Timer, TICKS) | (WidgetKind::Battery, CELL_TICKS) => {
                c.tick_gauge(area, r.value(0), phase, hue, p)
            }
            (WidgetKind::Timer, DOTS) => {
                // What is left is lit, and goes out from the last to the
                // first.
                let pitch = c.grid((size / SQUARE as f32).floor());
                let side = pitch * SQUARE as f32;
                let left = (1. - r.value(0)) * (SQUARE * SQUARE) as f32;
                let rest = pen.waiting();
                // What is printed is not turned over on a pale sheet.
                let hue = if p.focus && !r.low { p.ink() } else { hue };
                let at = (x + (size - side) / 2., y - side / 2.);
                c.print(at.0, at.1, (SQUARE, SQUARE), pitch, 1., |i, j| {
                    let on = (left - (j * SQUARE + i) as f32).clamp(0., 1.);
                    if r.done {
                        Tone::new(0.9, hue)
                    } else if on > 0. {
                        Tone::new(rest.light + (0.9 - rest.light) * on, hue)
                    } else {
                        rest
                    }
                })
            }
            (WidgetKind::Media, WAVE) => self.track(pen, area, hue),
            (WidgetKind::Media, _) => self.cover(pen, (x, y, size), face == RECORD),
            (WidgetKind::System, BARS) if self.dither(p) > 0. => {
                c.bar_gauge(area, &r.values, Some(0), hue, p)
            }
            (WidgetKind::System, BARS) => {
                // Two columns that fill, each in a track as tall as they get.
                let thick = c.snap(size * 0.36);
                let far = c.snap(x + size - thick);
                let track = if p.contrast { 0.3 } else { 0.14 };
                for (left, share, ink) in [(x, r.value(0), hue), (far, r.value(1), pen.second())] {
                    let tall = c.snap((area.3 * share).clamp(thick, area.3));
                    let r = thick / 2.;
                    c.fill(left, area.1, thick, area.3, r, WHITE, track);
                    c.fill(left, area.1 + area.3 - tall, thick, tall, r, ink, 1.)
                }
            }
            (WidgetKind::System, TRACE) => {
                c.fill(x, c.snap(y + tall / 2.), size, c.px, 0., WHITE, 0.16);
                c.trace((x, area.1, size - 4., tall), &r.row, phase, hue, p)
            }
            (WidgetKind::System, _) => {
                ring(r.value(0), size / 2., hue);
                ring(r.value(1), size * 0.3, pen.second())
            }
            (WidgetKind::Battery, 0) => self.cell(pen, area, hue),
            (WidgetKind::Battery, CELL_RING) => {
                ring(r.value(0), size / 2., hue);
                if r.on {
                    let mark = (size * 0.44).round();
                    c.glyph(
                        Glyph::Power,
                        x + (size - mark) / 2.,
                        y - mark / 2.,
                        mark,
                        WHITE,
                    )
                }
            }
            _ => ring(r.value(0), size / 2., hue),
        }
    }
    /// The clock in its face. Digits stand in the middle of their cell, or
    /// beside a dial in the Dial's style.
    fn clock(&self, pen: &Pen, time: &str, (x, w): (f32, f32), hot: f32) {
        let (c, p, scale, y) = (pen.c, pen.p, pen.scale, pen.y);
        let face = self.prefs.face(WidgetKind::Clock);
        let dial = self.prefs.dock_widget_style == DockWidgetStyle::Dial;
        let dated = pen.split && !self.short_date.is_empty();
        let size = self
            .picture(WidgetKind::Clock, scale)
            .min(pen.h - 24.)
            .max(12.);
        let rim = |left: f32| {
            let at = (left + size / 2., y + 0.5, size / 2.);
            self.face(c, p, at, time, hot, pen.light)
        };
        if face == DIAL {
            // The dial is the reading. The day stands beside it.
            let day = Line {
                size: 11.5,
                weight: 1,
                ..pen.detail(hot)
            };
            let wide = if dated {
                scale.gap + pen.wide(&self.short_date, day)
            } else {
                0.
            };
            let from = c.snap(x + (w - size - wide) / 2.);
            rim(from);
            if dated {
                let text = from + size + scale.gap;
                pen.line(&self.short_date, (text, y, x + w - text), day)
            }
            return;
        }
        // Dial sets the time beside its face, on one left edge with the day.
        // The other styles centre both in the cell.
        let edge = (dial && face == 0).then(|| {
            rim(x + scale.pad);
            x + scale.pad + size + scale.gap
        });
        let (digits, half) = meridiem(time).unwrap_or((time, ""));
        let figure = pen.figure();
        let small = Line {
            size: 9.5 * scale.k,
            alpha: 0.78 + 0.22 * hot,
            ..figure
        };
        let gap = if half.is_empty() { 0. } else { 3. * scale.k };
        let b = if half.is_empty() {
            0.
        } else {
            pen.wide(half, small)
        };
        let tall = match face {
            FLIP => self.flip_height(scale.k).min(pen.h - 24.),
            _ => 14.,
        };
        let a = match face {
            FLIP => c.flip_width(digits, tall, p),
            POINTS => c.matrix_width(digits, tall),
            _ => pen.wide(digits, figure),
        };
        let from = edge.unwrap_or_else(|| c.snap(x + (w - a - gap - b) / 2.));
        // The middle of the digits, and of the day under them.
        let (at, day) = match face {
            FLIP if dated => (y - 6.5, y + tall / 2. + 2.5),
            _ if dated => (y - 6., y + 9.5),
            _ => (y, y),
        };
        // Digits that turn over, while they do.
        let turned = self.turned.as_ref().map(|(old, t)| (old.as_str(), *t));
        match face {
            FLIP => {
                let top = c.snap(at + 0.5 - tall / 2.);
                c.flip(digits, turned, (from, top), tall, pen.light.0, p)
            }
            POINTS => {
                let scatter = turned.map(|(from, t)| Scatter {
                    from,
                    t,
                    spark: pen.light.0,
                });
                let top = c.snap(at + 0.5 - c.matrix_height(tall) / 2.);
                c.matrix_text(digits, from, top, tall, WHITE, scatter)
            }
            _ if half.is_empty() && edge.is_none() => {
                let style = Line {
                    centred: true,
                    ..figure
                };
                pen.line(digits, (x, at, w), style)
            }
            _ => pen.line(digits, (from, at, a + 4.), figure),
        }
        // The digits carry the time. AM or PM is set small beside them, on
        // their baseline.
        if !half.is_empty() {
            let foot = match face {
                FLIP => at + tall / 2. - small.size * 0.62,
                POINTS => at + tall / 2. - small.size * 0.5,
                _ => at + figure.size * 0.1,
            };
            pen.line(half, (from + a + gap, foot, b + 4.), small)
        }
        if dated {
            let style = Line {
                centred: edge.is_none(),
                ..pen.detail(hot)
            };
            pen.line(&self.short_date, (edge.unwrap_or(x), day, w), style)
        }
    }
    /// The shape of the track. What has been heard is in the accent.
    fn track(&self, pen: &Pen, (x, y, w, h): (f32, f32, f32, f32), hue: u32) {
        let (c, p) = (pen.c, pen.p);
        let r = &self.readings[WidgetKind::Media as usize];
        let all = r.row.len().max(1);
        // A printed bar is at least a cell wide, with a cell clear beside
        // it. Where that is too much there are fewer bars.
        let printed = self.dither(p) > 0.;
        let pitch = c.grid((w / (all * 2 - 1) as f32).clamp(2., 4.));
        let count = if printed {
            all.min(((w / pitch) as usize).div_ceil(2)).max(1)
        } else {
            all
        };
        // Under the pointer a track that plays is seen to play.
        let level = |i: usize| {
            let own = r.row.get(i * all / count).copied().unwrap_or(0.2);
            let beat = pen.phase.filter(|_| r.on).map_or(0., |t| {
                (t * 6.1 + i as f32 * 1.9).sin() * (t * 2.3 + i as f32 * 0.7).cos()
            });
            let pace = self.utility_hot[WidgetKind::Media as usize].x;
            (own + 0.24 * beat * pace).clamp(0.14, 1.)
        };
        let heard = r.value(0) * count as f32;
        let quiet = if p.contrast { 0.7 } else { 0.42 };
        if printed {
            let rows = ((h / pitch) as usize) | 1;
            let middle = (rows / 2) as f32;
            let wide = pitch * (count * 2 - 1) as f32;
            let at = (x + (w - wide) / 2., y + (h - rows as f32 * pitch) / 2.);
            return c.print(at.0, at.1, (count * 2 - 1, rows), pitch, 1., |i, j| {
                let bar = i / 2;
                if i % 2 == 1 || (j as f32 - middle).abs() > level(bar) * middle {
                    Tone::NONE
                } else if (bar as f32) < heard {
                    Tone::new(0.94, hue)
                } else {
                    Tone::new(quiet, p.ink())
                }
            });
        }
        let step = w / count as f32;
        let thick = c.snap((step * 0.56).max(1.5));
        for i in 0..count {
            let tall = (level(i) * h).max(thick);
            let left = c.snap(x + step * i as f32 + (step - thick) / 2.);
            let (ink, alpha) = if (i as f32) < heard {
                (hue, 1.)
            } else {
                (WHITE, quiet)
            };
            c.fill(
                left,
                y + (h - tall) / 2.,
                thick,
                tall,
                thick / 2.,
                ink,
                alpha,
            )
        }
    }
    /// The cover of the track, in a square or in the middle of a record.
    fn cover(&self, pen: &Pen, (x, y, size): (f32, f32, f32), record: bool) {
        let c = pen.c;
        let r = &self.readings[WidgetKind::Media as usize];
        let (cx, half) = (x + size / 2., size / 2.);
        let dim = if r.on { 1. } else { 0.62 };
        if !record {
            let corner = (size * 0.24).round();
            let Some(art) = &r.art else {
                c.fill(x, y - half, size, size, corner, WHITE, 0.12);
                let mark = (size * 0.56).round();
                return c.fade(dim, || {
                    c.glyph(Glyph::Music, cx - mark / 2., y - mark / 2., mark, WHITE)
                });
            };
            let long = art.width.max(art.height).max(1) as f32;
            let (w, h) = (
                size * art.width as f32 / long,
                size * art.height as f32 / long,
            );
            let at = (cx - w / 2., y - h / 2.);
            return c.fade(dim, || {
                c.rounded_image_arc(art, at.0, at.1, w, h, corner, false);
                c.inked(false, || {
                    c.ring(at.0, at.1, w, h, corner, 0xffffff, 0.16, c.px)
                })
            });
        }
        let turn = pen.phase.map_or(0., |t| (t * SPIN) % 360.);
        c.fade(dim, || {
            c.inked(false, || {
                c.disc(cx, y, half, half, 0x0b0b0d, 1.);
                for (share, light) in [(0.94, 0.3), (0.8, 0.16), (0.67, 0.12)] {
                    let g = half * share;
                    let shine = [
                        (0., 0xffffff, 0.04),
                        (0.3, 0xffffff, light),
                        (0.5, 0xffffff, 0.04),
                        (0.72, 0xffffff, light * 0.7),
                        (1., 0xffffff, 0.04),
                    ];
                    c.circle_linear(cx, y, g, g, (cx - g, y - g), (cx + g, y + g), &shine, c.px)
                }
                let label = (half * 0.54).round();
                c.rotated(turn, cx, y, || match &r.art {
                    Some(art) => {
                        let at = (cx - label, y - label, label * 2.);
                        c.rounded_image_arc(art, at.0, at.1, at.2, at.2, label, false)
                    }
                    None => {
                        c.disc(cx, y, label, label, pen.light.0, 1.);
                        c.fill(
                            cx - label * 0.7,
                            y - 0.75,
                            label * 0.4,
                            1.5,
                            0.75,
                            0x0b0b0d,
                            0.7,
                        )
                    }
                });
                c.disc(cx, y, 1.5, 1.5, 0x0b0b0d, 1.)
            })
        })
    }
    /// A battery on its side: a wall, a tip, and what is in it.
    fn cell(&self, pen: &Pen, (x, y, w, h): (f32, f32, f32, f32), hue: u32) {
        let (c, p) = (pen.c, pen.p);
        let r = &self.readings[WidgetKind::Battery as usize];
        let share = r.value(0).clamp(0., 1.);
        let (tip, wall) = (2.5, c.snap(1.25).max(c.px));
        let (body, h) = (c.snap(w - tip - 1.), c.snap(h));
        let corner = h * 0.3;
        let alpha = if p.contrast { 0.95 } else { 0.5 };
        let ring = (body - wall, h - wall, corner - wall / 2.);
        c.ring(
            x + wall / 2.,
            y + wall / 2.,
            ring.0,
            ring.1,
            ring.2,
            WHITE,
            alpha,
            wall,
        );
        c.fill(
            x + body + 1.,
            y + h * 0.31,
            tip,
            h * 0.38,
            tip / 2.,
            WHITE,
            alpha,
        );
        let gap = wall + c.snap(1.5);
        let (ix, iy, iw, ih) = (x + gap, y + gap, body - 2. * gap, h - 2. * gap);
        if self.dither(p) > 0. {
            // What is in it breaks up toward its edge.
            let pitch = c.grid(2.);
            let (cols, rows) = ((iw / pitch) as usize, (ih / pitch) as usize);
            let head = share * cols as f32;
            c.print(ix, iy, (cols, rows), pitch, 1., |i, j| {
                let edge = ((i * 7 + j * 13) % 10) as f32 / 10. * 2. - 1.;
                if (i as f32) < head + edge * f32::from(share < 0.99) {
                    Tone::new(0.94, hue)
                } else {
                    Tone::NONE
                }
            })
        } else {
            let inner = concentric(corner, gap).min(ih / 2.);
            c.fill(ix, iy, (iw * share).max(inner * 2.), ih, inner, hue, 1.)
        }
        if r.on {
            // The bolt stands on the cell, cut clear of what is in it.
            let mark = (h * 0.86).round();
            let at = (x + (body - mark) / 2., y + (h - mark) / 2.);
            c.fade(0.55, || {
                c.glyph(Glyph::Power, at.0, at.1 + c.px, mark, 0x010106)
            });
            c.glyph(Glyph::Power, at.0, at.1, mark, WHITE)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use WidgetKind::*;

    fn said(figure: &str) -> Reading {
        Reading {
            figure: figure.into(),
            words: "Words".into(),
            values: vec![0.4, 0.6],
            row: vec![0.2, 0.6, 0.9, 0.5],
            ..Default::default()
        }
    }
    fn wing(kinds: &[WidgetKind]) -> Dock {
        let mut d = Dock::default();
        d.prefs.show_weather = true;
        d.prefs.show_clock = true;
        d.prefs.dock_widgets = kinds.to_vec();
        d.weather = Some((WeatherSky::Rain, "72°F".into()));
        d.short_date = "Thu 17".into();
        for kind in kinds {
            d.read(*kind, said("38%"));
        }
        d.update(1., true);
        d
    }

    #[test]
    fn every_instrument_has_a_name_of_its_own() {
        for kind in WidgetKind::ALL.iter().copied() {
            let back = instrument_of(&instrument_id(kind));
            assert_eq!(back, kind.on_dock().then_some(kind))
        }
        assert_eq!(instrument_of("widget:media"), None)
    }
    /// The cells stand side by side with nothing between them, each answers
    /// over the whole of its own, and what the pointer lights lies inside it.
    #[test]
    fn every_order_and_face_keeps_its_cells() {
        let kinds = [Timer, Weather, Media, Clock, System, Battery];
        for style in DockWidgetStyle::ALL {
            for face in 0..4 {
                let mut d = wing(&kinds);
                d.prefs.dock_widget_style = *style;
                for kind in kinds {
                    let face = face.min(kind.faces().len() - 1);
                    d.prefs.widget_faces.insert(kind, face as u8);
                }
                let seats: Vec<_> = d.seats().collect();
                assert!(seats.iter().map(|s| s.kind).eq(kinds));
                let mut x = 0.;
                let start = d.wing_start();
                for s in &seats {
                    assert_eq!(s.x, x, "{style:?} {face} {:?}", s.kind);
                    let (left, w) = s.plate();
                    assert!(left > s.x && left + w < s.x + s.w && s.w >= 24.);
                    for at in [0.5, s.w / 2., s.w - 0.5] {
                        assert_eq!(d.utility_at(start + s.x + at), Some(s.kind))
                    }
                    assert_eq!(d.utility_at(d.utility_anchor(s.kind)), Some(s.kind));
                    x += s.w
                }
                assert_eq!((d.utility_width(), d.wing()), (x, x));
                let l = d.layout();
                assert!((l.left + l.right - WIDTH).abs() < 0.01);
                assert!(l.left >= d.margin() && l.right <= WIDTH - d.margin())
            }
        }
    }
    /// A session that ends, and an instrument the user takes away, give up
    /// their room over a moment. The others close up without a jump.
    #[test]
    fn what_has_nothing_to_say_steps_back() {
        let mut d = wing(&[Weather, Timer, Clock]);
        let full = d.utility_width();
        assert!(!d.read(Timer, said("38%")), "the same reading is no news");
        assert!(d.read(Timer, said("37%")));
        assert_eq!(d.utility_width(), full, "a figure keeps its room");
        let quiet = Reading {
            quiet: true,
            ..Default::default()
        };
        assert!(d.read(Timer, quiet));
        assert_eq!(d.utility_width(), full);
        assert!(d.update(0.03, false));
        let part = d.utility_width();
        while d.update(1. / 120., false) {}
        let small = d.utility_width();
        assert!(small < part && part < full && small > full - 90.);
        let clock = d.seats().last().unwrap().x;

        let mut prefs = d.prefs.clone();
        prefs.dock_widgets = vec![Weather, Clock];
        d.restyle(&prefs);
        assert_eq!(d.utility_width(), small);
        assert_eq!(d.seats().last().unwrap().x, clock);
        assert_eq!(d.seats().count(), 3, "it stands while it leaves");
        let x = d.wing_start() + clock - 4.;
        assert_eq!(d.utility_at(x), None, "and does not answer");
        assert!(d.update(0.03, false));
        assert!(d.seats().last().unwrap().x < clock);
        while d.update(1. / 120., false) {}
        assert_eq!((d.seats().count(), d.utility_width()), (2, d.wing()));

        // One that is taken away and put back is not there twice.
        d.restyle(&Preferences {
            dock_widgets: vec![Clock],
            show_weather: false,
            ..prefs.clone()
        });
        d.restyle(&prefs);
        assert_eq!(d.seats().count(), 2);
        while d.update(1. / 120., false) {}
        assert_eq!(d.utility_width(), d.wing())
    }
    /// Every face paints its own picture on dark and pale sheets, in every
    /// interface style, and only what runs moves under the pointer.
    #[test]
    fn every_face_paints_apart() {
        let (renderer, _) = headless(WIDTH as i32, HEIGHT as i32).unwrap();
        for style in InterfaceStyle::ALL {
            for material in [Material::PitchObsidian, Material::LightLiquidGlass] {
                for kind in [Clock, Weather, Timer, Media, System, Battery] {
                    let mut d = wing(&[kind]);
                    d.prefs.show_clock = kind == Clock;
                    d.prefs.show_weather = kind == Weather;
                    d.prefs.interface_style = *style;
                    d.prefs.material = material;
                    let look = d.prefs.look(SurfaceId::Dock);
                    let p = Palette::for_preferences(look, false, &d.prefs, VIOLET);
                    let paint = |d: &Dock| {
                        renderer
                            .snapshot(WIDTH, HEIGHT, 1., |c| d.draw(c, p, "9:41 AM"))
                            .unwrap()
                            .pixels
                    };
                    let mut seen: Vec<Vec<u8>> = vec![];
                    for face in 0..kind.faces().len() {
                        d.prefs.widget_faces.insert(kind, face as u8);
                        d.update(1., true);
                        let one = paint(&d);
                        assert!(!seen.contains(&one), "{style:?} {kind:?} {face}");
                        seen.push(one)
                    }
                    let quiet = Reading {
                        quiet: true,
                        ..Default::default()
                    };
                    if !matches!(kind, Clock | Weather) {
                        d.read(kind, quiet);
                        d.update(1., true);
                        assert!(!seen.contains(&paint(&d)), "{style:?} {kind:?} quiet")
                    }
                }
            }
        }
    }
    #[test]
    fn only_what_runs_moves_and_only_under_the_pointer() {
        let mut d = wing(&[Weather, Timer, Clock]);
        d.prefs.icon_micro_animations = true;
        assert!(!d.update(0.1, false));
        d.hover = Some(d.utility_anchor(Timer));
        for _ in 0..200 {
            d.update(1. / 60., false);
        }
        assert!(!d.update(1. / 60., false), "a timer that waits is still");
        let mut counts = said("24 min");
        counts.on = true;
        d.read(Timer, counts);
        for _ in 0..200 {
            assert!(d.update(1. / 60., false))
        }
        d.hover = None;
        for _ in 0..200 {
            d.update(1. / 60., false);
        }
        assert!(!d.update(1. / 60., false))
    }
}
