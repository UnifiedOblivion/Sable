//! One widget, wherever it stands: on the desktop, above the Dock, or as a
//! tile in the Notch's Hub.
//!
//! Hand it `Sources`, what the shell knows now, with `feed`. It says when it
//! has to be fed again with `due`. Move it with `update`, which is true
//! while something on it is on its way, and draw it with `draw`. A place in
//! it answers the pointer with an `Action`, which `App::widget_action` runs.
//! It owns no window, no timer and no thread.
use super::*;
use island::Player;
use items::System;
use notebook::Entry;
use weather::WeatherReading;
use windows::Win32::Foundation::SYSTEMTIME;

mod agents;
mod battery;
mod calendar;
mod clock;
pub mod desk;
pub mod focus;
#[cfg(test)]
mod heap;
mod kit;
pub mod media;
mod notes;
pub mod pictures;
pub mod place;
#[cfg(test)]
mod review;
#[cfg(test)]
pub use review::pixels;
pub mod sample;
mod storage;
mod system;
#[cfg(test)]
pub mod tests;
mod timer;
pub mod weather_face;
pub mod when;
use focus::Focus;
pub use kit::*;

/// What a click on a widget asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Open what the widget is about, in Sable or in Windows.
    Open,
    /// Ask again for what did not arrive.
    Refresh,
    /// Point at an hour ahead, a week or a drive. These show something in
    /// the widget and ask for nothing.
    Hour(u8),
    Week(u8),
    Drive(u8),
    /// The next session's length, in minutes.
    Length(u16),
    Start,
    Pause,
    Resume,
    AddFive,
    Finish,
    Discard,
    /// Previous, play or pause, and next.
    Media(u8),
    /// A place in the track, in thousandths of it.
    Seek(u16),
    Agent(u8),
    Note(u64),
    NewNote,
}
impl Action {
    /// What it is called, for someone who hears the widget.
    pub fn label(self) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::Refresh => "Try again",
            Self::Hour(_) => "Show this hour",
            Self::Week(_) => "Show this week",
            Self::Drive(_) => "Show this drive",
            Self::Length(_) => "Set the length",
            Self::Start => "Start",
            Self::Pause => "Pause",
            Self::Resume => "Resume",
            Self::AddFive => "Add 5 minutes",
            Self::Finish => "Finish and log",
            Self::Discard => "Discard",
            Self::Media(0) => "Previous",
            Self::Media(1) => "Play or pause",
            Self::Media(_) => "Next",
            Self::Seek(_) => "Move in the track",
            Self::Agent(_) => "Open this agent",
            Self::Note(_) => "Open this note",
            Self::NewNote => "New note",
        }
    }
    /// Whether pointing is all there is to it.
    fn points(self) -> bool {
        matches!(self, Self::Hour(_) | Self::Week(_) | Self::Drive(_))
    }
    /// Whether it can be pressed with no place to point at. A place in the
    /// track cannot: the Notch has a slider for that.
    pub fn presses(self) -> bool {
        !self.points() && !matches!(self, Self::Seek(_))
    }
}

/// What the shell knows, for a widget to take what it shows from. It costs
/// nothing to make: everything in it is borrowed.
#[derive(Clone, Copy)]
pub struct Sources<'a> {
    pub prefs: &'a Preferences,
    pub now: SYSTEMTIME,
    /// The same moment in milliseconds since 1970.
    pub ms: u64,
    pub weather: Option<&'a WeatherReading>,
    /// The first reading of the weather is on its way.
    pub fetching: bool,
    pub entries: &'a [Entry],
    pub focus: &'a Focus,
    pub player: &'a Player,
    pub vitals: &'a system::History,
    pub power: Option<vitals::Power>,
    /// The drives and the network. None until they have been read.
    pub drives: Option<&'a System>,
    /// None while the user has agents switched off.
    pub agents: Option<&'a [AgentSession]>,
}
/// A shell that knows nothing, for a picture of one widget: fill in what it
/// is to show.
#[derive(Default)]
pub struct Blank {
    focus: Focus,
    player: Player,
    vitals: system::History,
}
impl Blank {
    pub fn sources<'a>(&'a self, prefs: &'a Preferences, now: SYSTEMTIME) -> Sources<'a> {
        Sources {
            prefs,
            now,
            ms: when::moment(&now).unwrap_or_default(),
            weather: None,
            fetching: false,
            entries: &[],
            focus: &self.focus,
            player: &self.player,
            vitals: &self.vitals,
            power: None,
            drives: None,
            agents: None,
        }
    }
}
impl Sources<'_> {
    fn today(&self) -> i64 {
        when::day_of(&self.now)
    }
    /// Seconds to the next minute of the clock.
    fn minute(&self) -> f64 {
        60. - f64::from(self.now.wSecond) - f64::from(self.now.wMilliseconds) / 1000.
    }
    /// Reminders, alarms and timers still to come, the nearest first.
    fn ahead(&self) -> Vec<&Entry> {
        let mut due: Vec<_> = self
            .entries
            .iter()
            .filter(|e| !e.done && e.due > self.ms)
            .collect();
        due.sort_by_key(|e| (e.due, e.id));
        due
    }
}

/// A widget at a glance, for a tile and for someone who hears it: what it is
/// about, one figure, a few words, and a small picture of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Glance {
    pub label: String,
    pub figure: String,
    pub words: String,
    pub picture: Picture,
    /// What a click on the whole tile does.
    pub action: Action,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Picture {
    None,
    /// A share of something, as a ring.
    Ring(f32),
    Bars(Vec<f32>, usize),
    Trace(Vec<f32>),
    Sky(WeatherSky),
    /// Seconds since midnight.
    Dial(f32),
    Mark(Glyph),
}
/// What a widget says to someone who hears it, and what they can do there.
#[derive(Clone, Debug, PartialEq)]
pub struct Spoken {
    pub name: &'static str,
    pub value: String,
    pub actions: Vec<(Action, String)>,
}

/// One kind of widget in one face. The widget around it owns the pointer and
/// the change from one face to another.
trait Part {
    /// Take what it shows. True when that changes the picture.
    fn feed(&mut self, s: &Sources, at: &Plan) -> bool;
    /// Seconds until it shows something else by the clock alone.
    fn due(&self, _s: &Sources, _at: &Plan) -> f64 {
        f64::INFINITY
    }
    fn draw(&self, v: &View);
    /// Move what is on its way. True while there is more to come.
    fn step(&mut self, _dt: f32, _motion: Motion) -> bool {
        false
    }
    fn spots(&self, _at: &Plan, _out: &mut Vec<Spot>) {}
    /// What it shows where this action is, if that says more than the
    /// action's own name.
    fn called(&self, _: Action) -> Option<String> {
        None
    }
    /// The pointer is on this spot, or on none, or has left. True when that
    /// changes the picture.
    fn point(&mut self, _on: Option<Action>, _here: bool) -> bool {
        false
    }
    /// The box that moves with the phase, where only a part of it does.
    fn live(&self, _at: &Plan) -> Option<Box4> {
        None
    }
    fn draw_live(&self, _v: &View) {}
    /// Whether the phase changes the picture while the pointer is on it, and
    /// whether it does so with no pointer at all.
    fn lights(&self) -> (bool, bool) {
        (false, false)
    }
    /// The height it wants where it may choose.
    fn natural(&self, at: &Plan) -> f32 {
        at.h
    }
    fn glance(&self) -> Glance;
}
fn part(kind: WidgetKind) -> Box<dyn Part> {
    match kind {
        WidgetKind::Clock => Box::<clock::Clock>::default(),
        WidgetKind::Weather => Box::<weather_face::Weather>::default(),
        WidgetKind::Calendar => Box::<calendar::Calendar>::default(),
        WidgetKind::Timer => Box::<timer::Timer>::default(),
        WidgetKind::Media => Box::<media::Media>::default(),
        WidgetKind::System => Box::<system::Load>::default(),
        WidgetKind::Battery => Box::<battery::Battery>::default(),
        WidgetKind::Storage => Box::<storage::Storage>::default(),
        WidgetKind::Agents => Box::<agents::Agents>::default(),
        WidgetKind::Notes => Box::<notes::Notes>::default(),
    }
}

/// The side of a small widget, the long side of the others, and the gap that
/// makes two small ones as wide as a medium one.
pub const SIDE: f32 = 164.;
pub const LONG: f32 = 340.;
pub const GAP: f32 = LONG - 2. * SIDE;
/// The corners of a widget on the desktop, and of a card above the Dock.
pub const SHEET: f32 = 24.;
pub const CARD: f32 = 18.;
pub fn extent(size: WidgetSize) -> (f32, f32) {
    match size {
        WidgetSize::Small => (SIDE, SIDE),
        WidgetSize::Medium => (LONG, SIDE),
        WidgetSize::Large => (LONG, LONG),
    }
}

/// Seconds the lights go on under a pointer that has stopped moving.
const WATCH: f32 = 12.;

pub struct Widget {
    pub kind: WidgetKind,
    pub at: Plan,
    part: Box<dyn Part>,
    spots: Vec<Spot>,
    over: Hover<Action>,
    pressed: Option<Action>,
    /// The pointer is on it, and for how long it has rested.
    here: bool,
    rest: f32,
    /// How fast its own time runs, nought to one, and how far it has come.
    pace: Spring,
    time: Option<f32>,
    motion: Motion,
    /// The face it is leaving, how, and for how many seconds.
    leaving: Option<(Box<dyn Part>, Plan, f32)>,
    asked: ViewChange,
    glance: Glance,
    due: f64,
}
impl Widget {
    /// A widget in a box of its own. Without a face it wears the one the
    /// user chose for its kind.
    pub fn new(kind: WidgetKind, size: WidgetSize, face: Option<u8>, s: &Sources) -> Self {
        let (w, h) = extent(size);
        Self::within(part(kind), (kind, size, face), (w, h, SHEET), s)
    }
    /// A card above the Dock: the whole story, `w` wide and as tall as it
    /// needs to be.
    pub fn card(kind: WidgetKind, w: f32, s: &Sources) -> Self {
        Self::carded(part(kind), kind, w, s)
    }
    /// The card of This PC: the drives, without the network.
    pub fn this_pc(w: f32, s: &Sources) -> Self {
        let part = Box::new(storage::Storage::this_pc());
        Self::carded(part, WidgetKind::Storage, w, s)
    }
    fn carded(part: Box<dyn Part>, kind: WidgetKind, w: f32, s: &Sources) -> Self {
        let what = (kind, WidgetSize::Large, None);
        let mut card = Self::within(part, what, (w, LONG, CARD), s);
        card.fit_card();
        card
    }
    fn fit_card(&mut self) {
        self.at.h = self.part.natural(&self.at).round();
        self.seat()
    }
    fn within(
        part: Box<dyn Part>,
        (kind, size, face): (WidgetKind, WidgetSize, Option<u8>),
        (w, h, r): (f32, f32, f32),
        s: &Sources,
    ) -> Self {
        let mut widget = Self {
            kind,
            at: Plan {
                size,
                face: face.map_or_else(|| s.prefs.face(kind), usize::from),
                w,
                h,
                r,
                matrix: false,
            },
            part,
            spots: vec![],
            over: Hover::default(),
            pressed: None,
            here: false,
            rest: 0.,
            pace: Spring::default(),
            time: None,
            motion: Motion::Full,
            leaving: None,
            asked: ViewChange::default(),
            glance: Glance {
                label: String::new(),
                figure: String::new(),
                words: String::new(),
                picture: Picture::None,
                action: Action::Open,
            },
            due: f64::INFINITY,
        };
        widget.feed(s);
        // What it was made with is not a change to play.
        widget.part.step(0., Motion::Reduced);
        widget
    }
    /// Give it what the shell knows now. True when it has to be drawn.
    pub fn feed(&mut self, s: &Sources) -> bool {
        let matrix = s.prefs.matrix_numerals();
        let changed = std::mem::replace(&mut self.at.matrix, matrix) != matrix;
        self.asked = s.prefs.view_change;
        let changed = self.part.feed(s, &self.at) | changed;
        self.due = self.part.due(s, &self.at);
        self.glance = self.part.glance();
        self.seat();
        changed
    }
    fn seat(&mut self) {
        self.spots.clear();
        self.part.spots(&self.at, &mut self.spots)
    }
    /// Take over from the card this one replaces, so fresh numbers arrive in
    /// it and nothing the pointer rests on is let go. True when it is drawn
    /// differently.
    pub fn renew(&mut self, s: &Sources) -> bool {
        let h = self.at.h;
        let changed = self.feed(s);
        self.fit_card();
        changed || h != self.at.h
    }
    /// Another size or face. The old one gives way in the theme's own way.
    pub fn wear(&mut self, size: WidgetSize, face: Option<u8>, s: &Sources) {
        let face = face.map_or_else(|| s.prefs.face(self.kind), usize::from);
        if (size, face) == (self.at.size, self.at.face) {
            return;
        }
        let old = std::mem::replace(&mut self.part, part(self.kind));
        self.leaving = Some((old, self.at, 0.));
        (self.at.w, self.at.h) = extent(size);
        (self.at.size, self.at.face) = (size, face);
        self.over = Hover::default();
        self.pressed = None;
        self.feed(s);
        self.part.step(0., Motion::Reduced);
    }
    /// Seconds, from when it was last fed, until it has to be fed again.
    pub fn due(&self) -> f64 {
        self.due
    }
    /// The spot at a place in the widget.
    pub fn hit(&self, x: f32, y: f32) -> Option<Action> {
        self.spots
            .iter()
            .find(|s| inside(s.at, x, y))
            .map(|s| s.action)
    }
    /// The pointer is at this place in the widget, or has left it. True when
    /// that changes the picture.
    pub fn point(&mut self, to: Option<(f32, f32)>) -> bool {
        let on = to.and_then(|(x, y)| self.hit(x, y));
        let here = to.is_some();
        self.rest = 0.;
        let entered = std::mem::replace(&mut self.here, here) != here;
        let moved = std::mem::replace(&mut self.over.target, on) != on;
        if self.part.point(on, here) {
            // What it says follows what it shows.
            self.glance = self.part.glance();
            return true;
        }
        moved || entered
    }
    /// Someone looks at it without pointing at it: at a card, from the
    /// instrument it hangs above.
    pub fn attend(&mut self) {
        self.here = true;
        self.rest = 0.;
        self.part.point(self.over.target, true);
    }
    /// The button went down at this place. True when that is a button.
    pub fn press(&mut self, x: f32, y: f32) -> bool {
        self.pressed = self.hit(x, y).filter(|a| !a.points());
        self.pressed.is_some()
    }
    pub fn let_go(&mut self) {
        self.pressed = None
    }
    /// The button came up. The action, when it went down on the same spot.
    pub fn release(&mut self, x: f32, y: f32) -> Option<Action> {
        let pressed = self.pressed.take()?;
        let spot = self.spots.iter().find(|s| s.action == pressed)?;
        if !inside(spot.at, x, y) {
            return None;
        }
        Some(match pressed {
            Action::Seek(_) => {
                Action::Seek((((x - spot.at.0) / spot.at.2).clamp(0., 1.) * 1000.) as u16)
            }
            other => other,
        })
    }
    /// Move it on by `dt` seconds. True while it needs every frame.
    pub fn update(&mut self, dt: f32, motion: Motion, p: Palette) -> bool {
        self.motion = motion;
        let still = motion == Motion::Reduced;
        let kind = p.view_change(self.asked);
        if let Some((.., t)) = &mut self.leaving {
            *t += dt;
            if still || *t >= view_change_seconds(kind) {
                self.leaving = None
            }
        }
        self.over.update(dt, still) | self.part.step(dt, motion) | self.leaving.is_some()
    }
    /// Whether its lights run now, so that `light` is owed a step.
    pub fn lit(&self) -> bool {
        let (near, always) = self.part.lights();
        self.motion != Motion::Reduced
            && (always || (near && (self.here && self.rest < WATCH)) || self.pace.x > 0.)
    }
    /// Move its own time on. The lights come up to speed under the pointer
    /// and slow to a stop when it leaves or rests, and stand where they are.
    pub fn light(&mut self, dt: f32) {
        let (near, always) = self.part.lights();
        self.rest += dt;
        let on = always || (near && self.here && self.rest < WATCH);
        self.pace.fade(on, 0.4, 0.8, dt, false);
        self.time = Some(self.time.unwrap_or(0.) + dt * self.pace.x)
    }
    fn view<'a, 'b>(&'a self, c: &'a Canvas<'b>, p: Palette, hue: u32) -> View<'a, 'b> {
        View {
            c,
            at: self.at,
            p,
            hue,
            phase: self.time.and_then(|t| self.motion.phase(t)),
            over: &self.over,
            pressed: self.pressed,
            spots: &self.spots,
            #[cfg(test)]
            log: None,
        }
    }
    /// The box that alone changes with its lights, and only while it stands
    /// still otherwise.
    pub fn live(&self) -> Option<Box4> {
        self.part.live(&self.at)
    }
    /// The whole of it. The shell's own windows keep the two parts of it
    /// apart, so only the pictures and the other surfaces call this.
    #[allow(dead_code)]
    pub fn draw(&self, c: &Canvas, p: Palette, hue: u32) {
        self.draw_base(c, p, hue);
        self.draw_live(c, p, hue)
    }
    /// Everything but the live box, from the widget's left upper corner. The
    /// sheet it lies on is the caller's.
    pub fn draw_base(&self, c: &Canvas, p: Palette, hue: u32) {
        let _ink = c.pale_scope(p.light);
        let Some((old, at, t)) = &self.leaving else {
            return self.part.draw(&self.view(c, p, hue));
        };
        let kind = p.view_change(self.asked);
        let none = Hover::default();
        c.view_change(
            kind,
            (0., 0., self.at.w.max(at.w), self.at.h.max(at.h)),
            t / view_change_seconds(kind),
            |c| {
                let v = View {
                    at: *at,
                    over: &none,
                    spots: &[],
                    ..self.view(c, p, hue)
                };
                old.draw(&v);
                old.draw_live(&v)
            },
            |c| {
                let v = self.view(c, p, hue);
                self.part.draw(&v);
                self.part.draw_live(&v)
            },
            hue,
            p,
        )
    }
    pub fn draw_live(&self, c: &Canvas, p: Palette, hue: u32) {
        if self.leaving.is_none() {
            let _ink = c.pale_scope(p.light);
            self.part.draw_live(&self.view(c, p, hue))
        }
    }
    /// Where every word goes, for the tests of the layout.
    #[cfg(test)]
    fn words(&self, c: &Canvas, p: Palette, hue: u32) -> Vec<(Box4, String)> {
        let log = std::cell::RefCell::new(vec![]);
        let v = View {
            log: Some(&log),
            ..self.view(c, p, hue)
        };
        self.part.draw(&v);
        self.part.draw_live(&v);
        log.into_inner()
    }
    /// What a tile of it shows. The Hub is the first to ask.
    #[allow(dead_code)]
    pub fn glance(&self) -> &Glance {
        &self.glance
    }
    /// What it says and what can be done there, as plain words.
    pub fn say(&self) -> Spoken {
        Spoken {
            name: self.kind.label(),
            value: self.value(),
            actions: self
                .spots
                .iter()
                .filter(|s| !s.action.points())
                .map(|s| (s.action, self.called(s.action)))
                .collect(),
        }
    }
    /// All it shows at a glance, in words.
    pub fn value(&self) -> String {
        let g = &self.glance;
        [&g.label, &g.figure, &g.words]
            .into_iter()
            .filter(|t| !t.is_empty())
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(", ")
    }
    /// What this action is called here.
    pub fn called(&self, action: Action) -> String {
        match action {
            Action::Length(minutes) => format!("{minutes} minutes"),
            other => self
                .part
                .called(other)
                .unwrap_or_else(|| other.label().into()),
        }
    }
}

/// The size a tile in the Hub is drawn for. Another works, down to 150x80.
#[allow(dead_code)]
pub const TILE: (f32, f32) = (190., 88.);
/// A widget as a small tile: its name, one figure, a few words and a
/// picture, in the face it wears. The tile's own body is the caller's.
#[allow(dead_code)]
pub fn draw_tile(
    c: &Canvas,
    g: &Glance,
    kind: WidgetKind,
    (w, h): (f32, f32),
    phase: Option<f32>,
    p: Palette,
    hue: u32,
) {
    let _ink = c.pale_scope(p.light);
    const IN: f32 = 12.;
    let quiet = p.secondary_ink();
    let side = h - 2. * IN - 4.;
    let (x, y) = (w - IN - side, IN + 2.);
    let (cx, cy, r) = (x + side / 2., y + side / 2., side / 2.);
    let wide = match &g.picture {
        Picture::None => w - 2. * IN,
        _ => x - IN - 8.,
    };
    let label = if g.label.is_empty() {
        kind.label()
    } else {
        &g.label
    };
    c.text(label, IN, IN + 6., wide, TINY, 1, quiet);
    let words = if g.figure.is_empty() {
        c.excerpt(&g.words, IN, h / 2. + 2., wide, BODY, 2, WHITE);
        ""
    } else {
        // The figure gives way before it is cut.
        let size = (20..=28)
            .rev()
            .step_by(2)
            .map(|s| s as f32)
            .find(|s| c.measure(&g.figure, *s, 1 | TABULAR) <= wide)
            .unwrap_or(18.);
        c.text(&g.figure, IN, h / 2. + 2., wide, size, 1 | TABULAR, WHITE);
        &g.words
    };
    c.text(words, IN, h - IN - 6., wide, TINY, 1, quiet);
    match &g.picture {
        Picture::None => {}
        Picture::Ring(value) => {
            let width = if p.focus { 3. } else { 6. };
            let mut ring = RingGauge {
                x: cx,
                y: cy,
                r: r - width / 2.,
                width,
                value: *value,
                done: 0.,
            };
            ring.r = r - ring.reach().min(r * 0.35);
            c.ring_gauge(ring, phase, hue, p)
        }
        Picture::Bars(values, lit) => {
            c.bar_gauge((x, y + 6., side, side - 12.), values, Some(*lit), hue, p)
        }
        Picture::Trace(values) => {
            c.trace((x, y + 10., side - 4., side - 20.), values, phase, hue, p)
        }
        Picture::Sky(sky) if p.style == InterfaceStyle::Dither => {
            let (mw, mh) = c.sky_points_size();
            c.local(cx - mw * 0.75, cy - mh * 0.75, 1.5, || {
                c.sky_points(*sky, 0., 0., 1.)
            })
        }
        Picture::Sky(sky) => c.weather_mark(*sky, x + 2., y + 2., side - 4., 0., 0., 0.),
        Picture::Dial(time) => c.dial(
            Dial {
                x: cx,
                y: cy,
                r: r - 2.,
                time: *time,
                seconds: false,
            },
            hue,
            p,
        ),
        Picture::Mark(glyph) => c.glyph(*glyph, cx - 14., cy - 14., 28., quiet),
    }
}
/// The mark of a kind of widget. The icons made for them take its place when
/// they are in the tree: this is the only thing that has to change.
pub fn kind_glyph(kind: WidgetKind) -> Glyph {
    match kind {
        WidgetKind::Clock => Glyph::Clock,
        WidgetKind::Weather => Glyph::Cloud,
        WidgetKind::Calendar => Glyph::Grid,
        WidgetKind::Timer => Glyph::Timer,
        WidgetKind::Media => Glyph::Wave,
        WidgetKind::System => Glyph::Sliders,
        WidgetKind::Battery => Glyph::Battery,
        WidgetKind::Storage => Glyph::Drive,
        WidgetKind::Agents => Glyph::Agents,
        WidgetKind::Notes => Glyph::Memo,
    }
}
