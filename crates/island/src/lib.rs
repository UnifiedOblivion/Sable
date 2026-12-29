//! The Top Notch. It is one body in every state: hardware at rest, a line of
//! what is under way, a voice with its words, or a panel. This file holds
//! what it is told and how it moves. `body` draws the body, `status` the
//! resting line, `voice` the voice, and `panel` what opens.
mod agents;
mod approval;
mod body;
mod connectors;
mod edge;
pub mod grip;
mod lane;
pub mod notice;
mod panel;
pub mod paper;
mod review;
mod status;
pub mod steps;
#[cfg(test)]
mod tests;
mod tray;
mod turn;
mod viz;
mod voice;
pub use agents::Agents;
pub use approval::{Approval, Review};
pub use connectors::ConnectorCard;
pub use edge::Edge;
pub use lane::Lane;
pub use review::ReviewMarks;
pub use status::{Activity, Countdown, Errand, Readout};
pub use tray::{TrayApp, TrayPanel, POWER};
pub use turn::Turn;

use body::{HEAD, MIDDLE};
use render::avatar::Mood;
use render::{Path::*, *};
use std::f32::consts::TAU;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum State {
    #[default]
    Rest,
    Glance,
    Active,
    Expanded,
    /// The resting line with a sheet under it: what Ask has done so far, or
    /// what it has to be told. See `steps`.
    Steps,
}
/// The states a Notch can be put in as it is. `Steps` needs something to show.
pub const STATES: [State; 4] = [State::Rest, State::Glance, State::Active, State::Expanded];
impl State {
    /// The largest each state gets on its own. A resting Notch is as wide as
    /// its line, and a panel only as tall as its view.
    pub fn size(self) -> (f32, f32) {
        match self {
            Self::Rest => (112., 24.),
            Self::Glance => (252., 40.),
            Self::Active => (372., 64.),
            Self::Expanded => (452., 244.),
            Self::Steps => (420., 178.),
        }
    }
}
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Control {
    Expand,
    StopTimer(u64),
    Tab(usize),
    /// Sable's own settings, from the panel's signs.
    Settings,
    TrayItem(usize, bool),
    HiddenIcons,
    PowerOptions,
    /// One of the tray's power choices, by its place in `tray::POWER`.
    PowerChoice(usize),
    TrayPage,
    History(bool),
    FollowUp,
    AskHistory,
    /// One of the pages an answer came from, by its place in `sources`.
    Source(usize),
    Dispatch,
    AgentPage,
    FocusAgent(usize),
    Decision(usize, bool),
    Review(Review),
    Close,
    Accept,
    EditApply,
    EditCopy,
    EditCancel,
    EditCompare,
    VoiceEngine,
    VoiceStyle,
    CircleReference,
    ChooseStyle(CleanupStyle),
    WriteDecision(bool),
    Media(usize),
    HubShortcut(usize),
    /// A widget in the Hub, by its place in `widgets`.
    Widget(usize),
    SwitchHub,
    Scrub,
    Quick(usize),
    CustomizeStrip,
    /// The slider inside a volume or brightness quick control.
    Level(usize),
    Command(usize),
    /// A cell of the Shelf grid.
    Item(usize),
    /// The line of what Ask does: it opens the steps, and closes them.
    Steps,
    /// The sign of jobs that change files: it says what they do.
    Jobs,
    StopRun,
    Undo,
    /// The nearest thing to what could not be done.
    Offer,
    /// An answer to Ask's question, by its place. The first is the safe one
    /// where the question is whether something may be done.
    Answer(usize),
    /// None of the answers.
    Dismiss,
}
/// Cells the Shelf grid has room for: four across, two down.
pub const SHELF: usize = 8;
/// One thing on the Shelf, as the notch shows it.
#[derive(Clone)]
pub struct ShelfItem {
    pub id: u64,
    /// What it is, in a word: `Shot`, `OCR`, `File`.
    pub tag: &'static str,
    pub title: String,
    /// Its picture, already cut to the cell's shape. Loaded only while the
    /// Shelf is open; without one the cell shows the glyph.
    pub thumb: Option<std::sync::Arc<Image>>,
    pub glyph: Glyph,
    /// Several files that lie there as one.
    pub pile: bool,
    /// A short reading set on the cell, such as a clip's length. Empty when
    /// there is nothing to say.
    pub detail: String,
}
/// What a notice reports, which decides the glyph beside it and its tint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// It was done as asked.
    Done,
    /// It was done another, safer way: copied where it could not be pasted.
    Fallback,
    /// It could not be done.
    Trouble,
}
/// The warm amber of a safe fallback.
pub const AMBER: u32 = 0xf2b25c;
/// The amber light of a countdown.
const AMBER_LIGHT: u32 = 0xffb448;
/// The rose of something that could not be done.
const ROSE: u32 = 0xe87c86;
/// The crimson of a recording in progress.
const CRIMSON: u32 = 0xf04858;
impl Tone {
    /// Read the tone from the words of a notice. The shell's own notices
    /// are fixed phrases, so the phrase says which it is.
    pub fn of(text: &str) -> Self {
        // A parenthesized reason means the text was kept, not pasted.
        if text.starts_with("Copied (") {
            return Self::Fallback;
        }
        const TROUBLE: [&str; 6] = [
            "unavailable",
            "could not",
            "ouldn’t",
            "Unable",
            "busy",
            "Nothing to",
        ];
        // What goes on to say what to do could not be done. Only a write
        // called off says more after it went as asked.
        let more = text.contains(". ") && !text.starts_with("Write cancelled");
        if more || TROUBLE.iter().any(|t| text.contains(t)) {
            Self::Trouble
        } else {
            Self::Done
        }
    }
    /// The glyph's colour. The accent already suits the sheet it is on;
    /// amber and rose deepen on a pale one so they still read there.
    fn tint(self, accent: u32, pale: bool) -> u32 {
        let own = match self {
            Self::Done => return accent,
            Self::Fallback => AMBER,
            Self::Trouble => ROSE,
        };
        if pale {
            mix(own, 0x3a1200, 0.62)
        } else {
            own
        }
    }
}
/// The media session chosen by Windows. An absent title means no player.
#[derive(Clone, Default)]
pub struct Player {
    pub title: String,
    pub artist: String,
    pub art: Option<std::sync::Arc<Image>>,
    pub duration: f32,
    pub position: f32,
    pub at: Option<std::time::Instant>,
    pub rate: f32,
    pub seek: bool,
    pub buttons: [bool; 3],
}
impl Player {
    pub fn fraction(&self, elapsed: f32) -> f32 {
        if self.duration <= 0. {
            return 0.;
        }
        ((self.position + elapsed * self.rate) / self.duration).clamp(0., 1.)
    }
    fn progress(&self) -> f32 {
        self.fraction(self.at.map_or(0., |t| t.elapsed().as_secs_f32()))
    }
}
/// The words under an Active Notch: a dictation, a question or an answer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LivePreview {
    /// Mode title, e.g. `"Live dictation"` or `"Assistant reply"`.
    pub label: String,
    /// Confirmed transcript or answer text.
    pub text: String,
    /// Optional streaming interim words appended after `text`.
    pub interim: String,
    /// Active cleanup style chip label (`Clean`, `Raw`, `Concise`, `Email`, `Code`).
    pub style: String,
    /// Show the accent caret while dictation/streaming is live.
    pub streaming: bool,
}
impl LivePreview {
    pub fn combined(&self) -> String {
        let a = self.text.trim();
        let b = self.interim.trim();
        match (a.is_empty(), b.is_empty()) {
            (true, true) => String::new(),
            (false, true) => a.to_owned(),
            (true, false) => b.to_owned(),
            (false, false) => format!("{a} {b}"),
        }
    }
    pub fn word_count(&self) -> usize {
        self.text.split_whitespace().count() + self.interim.split_whitespace().count()
    }
    pub fn header(&self) -> &str {
        if self.label.is_empty() {
            "Live dictation"
        } else {
            self.label.as_str()
        }
    }
    fn count_label(&self) -> String {
        match self.word_count() {
            0 => "Listening…".into(),
            1 => "1 word".into(),
            n => format!("{n} words"),
        }
    }
}
/// Break preview text into wrapped lines (keeping the newest `max_lines` so the live caret stays in view).
pub fn wrap_preview(text: &str, max_chars: usize, max_lines: usize) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split_whitespace() {
            if line.is_empty() {
                line.push_str(word);
            } else if line.chars().count() + 1 + word.chars().count() <= max_chars {
                line.push(' ');
                line.push_str(word);
            } else {
                all.push(std::mem::take(&mut line));
                line.push_str(word);
            }
        }
        if !line.is_empty() {
            all.push(line);
        }
    }
    if all.len() > max_lines {
        let start = all.len() - max_lines;
        let mut tail = all.split_off(start);
        if let Some(first) = tail.first_mut() {
            *first = format!("… {first}");
        }
        tail
    } else {
        all
    }
}
fn fit_lines(text: &str, width: f32, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines = Vec::new();
    let space = measure(" ");
    for paragraph in text.lines() {
        let mut line = String::new();
        let mut used = 0.;
        for word in paragraph.split_whitespace() {
            let w = measure(word);
            if !line.is_empty() && used + space + w > width {
                lines.push(std::mem::take(&mut line));
                used = 0.;
            }
            if !line.is_empty() {
                line.push(' ');
                used += space;
            }
            if w <= width {
                line.push_str(word);
                used += w;
            } else {
                for ch in word.chars() {
                    let advance = measure(ch.encode_utf8(&mut [0; 4]));
                    if used + advance > width && !line.is_empty() {
                        lines.push(std::mem::take(&mut line));
                        used = 0.;
                    }
                    line.push(ch);
                    used += advance;
                }
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
    }
    lines
}
/// Native hit targets of a connector's confirmation, by their top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceTargets {
    top: f32,
}
impl VoiceTargets {
    pub fn control(self, x: f32, y: f32) -> Option<Control> {
        if !(self.top..self.top + 30.).contains(&y) {
            return None;
        }
        match x {
            284.0..358.0 => Some(Control::WriteDecision(false)),
            368.0..467.0 => Some(Control::WriteDecision(true)),
            _ => None,
        }
    }
}
/// Space between the screen edge and a floating notch.
pub const GAP: f32 = 6.;
/// Tiles the Controls view has room for.
pub const DRAWER: usize = 6;
/// One favourite as the Hub draws it. The host says what it stands for.
#[derive(Clone)]
pub struct HubTile {
    pub label: String,
    pub icon: HubIcon,
    /// A switch's state, where the favourite is one: lit while on.
    pub on: Option<bool>,
}
#[derive(Clone)]
pub enum HubIcon {
    /// One of Sable's own tools, drawn with its own mark.
    Tool(HubAction),
    /// An app's or a folder's own icon.
    Image(std::sync::Arc<Image>),
    Glyph(Glyph),
}
impl HubIcon {
    pub fn same_as(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Tool(a), Self::Tool(b)) => a == b,
            (Self::Image(a), Self::Image(b)) => std::sync::Arc::ptr_eq(a, b),
            (Self::Glyph(a), Self::Glyph(b)) => a == b,
            _ => false,
        }
    }
}
impl HubTile {
    pub fn same_as(&self, other: &Self) -> bool {
        self.on == other.on && self.label == other.label && self.icon.same_as(&other.icon)
    }
    pub fn tool(action: HubAction) -> Self {
        Self {
            label: action.label().into(),
            icon: HubIcon::Tool(action),
            on: None,
        }
    }
}
/// True when two Hub tile lists draw identically (same labels, states and icons).
pub fn hub_tiles_equal(a: &[HubTile], b: &[HubTile]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.same_as(y))
}
/// Draws a widget in a box of the given size at the origin.
pub type DrawWidget = dyn Fn(&Canvas, (f32, f32), Palette, u32);
/// A widget the user put in the Hub. The shell owns what it knows and how
/// it is drawn. The Notch gives it a place and the pointer.
#[derive(Clone)]
pub struct HubWidget {
    pub name: &'static str,
    /// What it shows, in words, for a screen reader.
    pub words: String,
    pub draw: std::sync::Arc<DrawWidget>,
}
/// The most favourites the Hub shows: two rows of four.
pub const FAVOURITES: usize = 8;
/// All that changes on the Notch while [`Island::ambient`] holds: the lights
/// of the agents on show, and the step of the music's meter or of the track.
/// Equal values draw pixel-identical output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AmbientLights {
    working: Option<[u8; 81]>,
    waiting: Option<[u8; 81]>,
    completed: Option<[u8; 81]>,
    step: u32,
}
/// What has the resting line and what keeps it company.
type Pair = (Option<Activity>, Option<Activity>);
pub struct Island {
    pub agents: Agents,
    pub hover: Hover<Control>,
    pub pressed: Option<Control>,
    pub player: Player,
    /// The Hub's favourites, in order.
    pub hub: Vec<HubTile>,
    /// The Hub's widgets, in order. They stand where the player would while
    /// nothing plays.
    pub widgets: Vec<HubWidget>,
    /// While something plays, a compact player sits with the favourites.
    /// Off, the player and the favourites take turns as before.
    pub beside: bool,
    pub prefer_shortcuts: bool,
    pub alternate_hub: bool,
    pub state: State,
    pub size: Spring2D,
    /// How tall the hardware is, down to where the sheet starts.
    pub bar: Spring,
    pub phase: f32,
    pub tab: usize,
    pub tray: TrayPanel,
    pub playing: bool,
    pub side_ears: bool,
    pub micro: bool,
    pub speed: f32,
    pub transition_rate: f32,
    pub elasticity: f32,
    pub avatar_tempo: f32,
    pub transcript_lines: usize,
    pub drop_bloom: Spring,
    pub filaments: [Spring; 5],
    pub reply_age: f32,
    pub answer_status: String,
    pub reply_question: String,
    pub icon_time: f32,
    pub clip_sheen: f32,
    pub clip_started: Option<(u64, f32)>,
    pub clip_hover: Option<usize>,
    pub preview_count: String,
    /// The quick strip: slot, name and value of up to three controls.
    pub controls: Vec<(usize, String, String)>,
    /// The Controls drawer, in the same form.
    pub drawer: Vec<(usize, String, String)>,
    pub rest_width: f32,
    pub readout: Readout,
    /// Something under way that nothing else on the Notch shows.
    pub errand: Option<Errand>,
    pub mood: Mood,
    pub voice: VoiceVisual,
    pub animate: bool,
    pub hue: u32,
    /// The unmodified live accent. Text and controls use a darker step on pale glass.
    pub avatar_hue: Option<u32>,
    /// The two inks of the line that tells who has the keys. See `grip`.
    pub thread: (u32, u32),
    pub elapsed: f32,
    pub morph: Spring,
    /// The hardest colour the words being drawn may stand on. See `paper`.
    pub ground: std::cell::Cell<u32>,
    pub bands: [f32; 28],
    pub peaks: [f32; 28],
    /// Live 28-band FFT input from the real audio engine. When `Some`, Aurora
    /// Silk, Halftone Matrix, and Studio Bars track these bands instead of
    /// synthetic formant synthesis.
    pub spectrum: Option<[f32; 28]>,
    pub peek: bool,
    pub fades: bool,
    pub peek_alpha: Spring,
    /// The lozenge under the chosen sign: its left edge and its width.
    pub indicator: Spring,
    pub indicator_wide: Spring,
    /// How far each view is named beside its sign.
    pub names: [Spring; panel::VIEWS],
    /// The state, the view of the panel, what the voice does, and what has
    /// the resting line, each on its way from the one before.
    pub views: Turn<State>,
    pub tabs: Turn<usize>,
    pub moods: Turn<Mood>,
    pub lives: Turn<Pair>,
    /// How one view gives way to the next.
    pub change: ViewChange,
    pub shoulders: NotchShoulder,
    /// Who keeps the voice company.
    pub company: Companion,
    /// How small marks move here.
    pub manner: Manner,
    /// Seconds since the pointer came to what it is on, and since the player
    /// last started or stopped, both up to one.
    pub attended: f32,
    pub play_age: f32,
    pub energy: Option<f32>,
    /// Display envelope between microphone / playback packets. Never fed back to audio capture.
    pub meter_level: f32,
    pub style: NotchStyle,
    /// 0 while the notch hangs from the screen edge, 1 once it floats.
    pub float: Spring,
    /// Strength of hover light, from the Hover tint setting.
    pub tint: f32,
    /// Position in the current track, from 0 to 1.
    pub progress: f32,
    /// A level set by dragging, kept until the system reports a new value.
    /// Holds the quick control slot, the level and the text it replaced.
    pub level: Option<(usize, f32, String)>,
    // Public so a caller can build an island with struct update syntax.
    pub press: Hover<Control>,
    pub switches: [Spring; 3],
    pub levels: [Spring; 3],
    /// The Shelf grid, newest first. Only the first `SHELF` have a cell.
    pub shelf: Vec<ShelfItem>,
    /// A short confirmation, such as `Saved to Shelf`, shown in the glance
    /// pill in place of the track. Its icon acts once: after that the notch
    /// is still until the caller clears it.
    pub notice: Option<String>,
    /// A file is being dragged over the notch.
    pub dropping: bool,
    /// The recording controls, or a recording indicator on the resting line.
    /// The active voice view never borrows the screen recorder's clock.
    pub recording: bool,
    /// True briefly while `--record-host` is finalizing the MP4 after Stop.
    pub recording_saving: bool,
    /// The words under the Active Notch.
    pub live_preview: Option<LivePreview>,
    pub connector: Option<ConnectorCard>,
    /// How far the sheet with the words has come out from under the head.
    pub preview_reveal: Spring,
    /// Height the words are given. It eases to the height of the text, so a
    /// line that wraps grows the sheet instead of jumping it.
    pub preview_height: Spring,
    /// The words as last given, kept so they can leave once the caller has
    /// cleared them, with the lines the text wraps to.
    pub preview_last: Option<LivePreview>,
    pub preview_lines: Vec<String>,
    pub context_icon: Option<std::sync::Arc<Image>>,
    pub hands_free: bool,
    pub circle_enabled: bool,
    pub style_open: bool,
    pub style_reveal: Spring,
    pub waveform_gain: f32,
    pub show_word_count: bool,
    pub editing: bool,
    pub reviewing: bool,
    pub transcribing: Option<VoiceMode>,
    pub numbers_changed: bool,
    pub review_marks: ReviewMarks,
    pub clipboard_edit: bool,
    pub copy_only: bool,
    pub asking: bool,
    pub scroll: Option<usize>,
    pub scroll_grab: Option<f32>,
    pub needs_measure: bool,
    pub actions: Spring,
    pub engine_label: &'static str,
    pub style_label: &'static str,
    pub context_badge: String,
    pub fallback_hint: bool,
    pub preview_edits: Vec<(usize, usize)>,
    pub preview_fresh: usize,
    pub edit_age: f32,
    /// A notice seating itself in the glance pill: 0 away, 1 in place.
    pub notice_pop: Spring,
    /// Seconds its icon has been acting for. Start it again for a new one.
    pub notice_age: f32,
    /// Reduced motion, as the last update was given it. What pulses on
    /// its own holds still at full strength.
    pub reduced: bool,
    /// Balanced motion: lights step half as often, nothing bounces, and
    /// nothing moves only because the pointer rests somewhere.
    pub calm: bool,
    /// The last update moved nothing but lights that are drawn in steps. The
    /// host may then paint every few display frames, not each.
    pub ambient: bool,
    /// True after [`Self::update`] when the resting Notch is completely settled
    /// and only one piece of its line moves: an agent's lights or the meter.
    pub ambient_ear_only: bool,
    /// LED state tiles. Off, every surface keeps its own marks.
    pub signal: SignalStyle,
    /// Strength of the Dither style's prints, from 0 to 1. Zero draws none.
    pub dither: f32,
    /// Seconds since the state changed, up to one.
    pub lead: f32,
    pub lane: Lane,
    /// The light on the rim while Sable works.
    pub edge: Edge,
    /// The answer being worked on has had a web search in it.
    pub searched: bool,
    /// Where an answer came from: each site and its address.
    pub sources: Vec<(String, String)>,
    /// The first line in view, which eases as the text moves on.
    pub feed: Spring,
    /// How far along its line the caret is, and the line it is on.
    pub caret: Spring,
    pub caret_line: usize,
    pub caret_to: Option<(usize, f32)>,
    /// The lines of the text that was there before this one, and how far
    /// this one has taken over from them.
    pub faded_lines: Vec<String>,
    pub turn: f32,
    /// The thumb of the Before and After switch: 0 at Before, 1 at After.
    pub compare: Spring,
    /// How wide the track's title is in the full player and in the compact
    /// one, and how long one too long for its room has been running past.
    pub title_wide: (f32, f32),
    pub title_at: f32,
    /// What Ask does for the person.
    pub steps: steps::Steps,
}
impl Default for Island {
    fn default() -> Self {
        let mut island = Self {
            hover: Hover::default(),
            pressed: None,
            player: Player::default(),
            hub: HubAction::DEFAULTS.map(HubTile::tool).into(),
            widgets: vec![],
            beside: false,
            prefer_shortcuts: false,
            alternate_hub: false,
            state: State::Rest,
            size: Spring2D(Spring::new(112.), Spring::new(24.)),
            bar: Spring::new(24.),
            phase: 0.,
            tab: 0,
            tray: TrayPanel::default(),
            playing: false,
            side_ears: true,
            agents: Default::default(),
            micro: true,
            speed: 1.,
            transition_rate: 1.,
            elasticity: 0.45,
            avatar_tempo: 1.,
            transcript_lines: voice::WRAP.1,
            drop_bloom: Spring::default(),
            filaments: REST_BANDS.map(Spring::new),
            reply_age: 1.27,
            answer_status: String::new(),
            reply_question: String::new(),
            icon_time: 0.,
            clip_sheen: 1.,
            clip_started: None,
            clip_hover: None,
            preview_count: String::new(),
            controls: vec![],
            drawer: vec![],
            rest_width: 112.,
            readout: Readout::default(),
            errand: None,
            mood: Mood::Listening,
            voice: VoiceVisual::Aurora,
            animate: true,
            hue: VIOLET,
            avatar_hue: None,
            thread: (0xb0a9fc, 0xd9d8ff),
            elapsed: 0.,
            morph: Spring::default(),
            ground: Default::default(),
            bands: [0.; 28],
            peaks: [0.; 28],
            spectrum: None,
            peek: true,
            fades: true,
            peek_alpha: Spring::default(),
            indicator: Spring::default(),
            indicator_wide: Spring::default(),
            names: Default::default(),
            views: Turn::new(State::Rest),
            tabs: Turn::new(0),
            moods: Turn::new(Mood::Listening),
            lives: Turn::new((None, None)),
            change: ViewChange::Morph,
            shoulders: NotchShoulder::Natural,
            company: Companion::Marten,
            manner: Manner {
                plays: Some(IconMotion::Lively),
                ..Default::default()
            },
            attended: 1.,
            play_age: 1.,
            energy: None,
            meter_level: 0.,
            style: NotchStyle::HardwareNotch,
            float: Spring::default(),
            tint: 1.,
            progress: 0.,
            level: None,
            press: Hover::default(),
            switches: [Spring::default(); 3],
            levels: [Spring::default(); 3],
            shelf: vec![],
            notice: None,
            dropping: false,
            recording: false,
            recording_saving: false,
            live_preview: None,
            preview_reveal: Spring::default(),
            connector: None,
            preview_height: Spring::new(voice::text_height(1)),
            preview_last: None,
            preview_lines: vec![],
            context_icon: None,
            hands_free: false,
            circle_enabled: false,
            style_open: false,
            style_reveal: Spring::default(),
            waveform_gain: 1.,
            show_word_count: true,
            editing: false,
            reviewing: false,
            transcribing: None,
            numbers_changed: false,
            review_marks: ReviewMarks::default(),
            clipboard_edit: false,
            copy_only: false,
            asking: false,
            scroll: None,
            scroll_grab: None,
            needs_measure: false,
            actions: Spring::new(1.),
            engine_label: "",
            style_label: "Default",
            context_badge: String::new(),
            fallback_hint: false,
            preview_edits: Vec::new(),
            preview_fresh: usize::MAX,
            edit_age: 1.,
            notice_pop: Spring::default(),
            notice_age: 0.,
            reduced: false,
            calm: false,
            ambient: false,
            ambient_ear_only: false,
            signal: Default::default(),
            dither: 0.,
            lead: 1.,
            lane: Lane::default(),
            edge: Edge::default(),
            searched: false,
            sources: Vec::new(),
            feed: Spring::default(),
            caret: Spring::default(),
            caret_line: 0,
            caret_to: None,
            faded_lines: Vec::new(),
            turn: 1.,
            compare: Spring::new(1.),
            title_wide: (0., 0.),
            title_at: 0.,
            steps: Default::default(),
        };
        island.seat_tabs(0., true);
        island
    }
}
impl Island {
    /// What the preferences say of how views, marks and the body move here.
    pub fn wear(&mut self, prefs: &Preferences) {
        let p = Palette {
            style: match prefs.interface_style {
                InterfaceStyle::Focus if !prefs.desktop_focus() => InterfaceStyle::Sable,
                style => style,
            },
            focus: prefs.desktop_focus(),
            contrast: prefs.increase_contrast,
            dither: prefs.dither(),
            ..Palette::solid(0, 0)
        };
        self.change = p.view_change(prefs.view_change);
        self.manner = Manner::new(&p, prefs, false);
        self.shoulders = prefs.notch_shoulder;
        self.company = prefs.companion
    }
    /// How small marks move now. With motion reduced, which each update is
    /// told, they are only where they end.
    fn marks(&self) -> Manner {
        Manner {
            plays: self.manner.plays.filter(|_| !self.reduced),
            ..self.manner
        }
    }
    pub fn shortcuts_visible(&self) -> bool {
        self.player.title.is_empty()
            || if self.beside {
                !self.alternate_hub
            } else {
                self.prefer_shortcuts != self.alternate_hub
            }
    }
    /// The compact player above the favourites: something plays, the two
    /// share the Hub, and the full player has not been asked for.
    pub fn strip_visible(&self) -> bool {
        self.beside && !self.player.title.is_empty() && !self.alternate_hub
    }
    pub fn set_player(&mut self, player: Player) {
        if self.player.title.is_empty() || player.title.is_empty() {
            self.alternate_hub = false;
        }
        let playing = player.rate > 0.;
        if playing != self.playing {
            self.play_age = 0.
        }
        self.playing = playing;
        if (!player.seek || player.title != self.player.title)
            && self.pressed == Some(Control::Scrub)
        {
            self.pressed = None;
        }
        if player.title != self.player.title {
            self.needs_measure |= !player.title.is_empty();
            self.title_wide = (0., 0.);
            self.title_at = 0.;
        }
        self.player = player;
        if self.pressed != Some(Control::Scrub) {
            self.progress = self.player.progress();
        }
    }
    /// A tile's clock, in seconds. Absent, the tile holds one still frame:
    /// under reduced motion, with small motion off, or when its own
    /// animation is off.
    fn signal_time(&self, seconds: f32) -> Option<f32> {
        (self.signal.animated && self.micro && !self.reduced).then_some(self.stepped(seconds))
    }
    /// A light's clock under Balanced motion: it moves on fifteen times a
    /// second, so a light steps at that pace however often the Notch is
    /// painted for something else.
    fn stepped(&self, seconds: f32) -> f32 {
        if self.calm {
            (seconds * 15.).floor() / 15.
        } else {
            seconds
        }
    }
    /// The clock of a tile that waits on a decision. The quiet attention
    /// style holds it still, as it holds the beacon.
    fn attention_time(&self, seconds: f32) -> Option<f32> {
        if self.agents.style == AgentAttentionStyle::Quiet {
            None
        } else {
            self.signal_time(seconds)
        }
    }
    pub fn recording_controls(&self) -> bool {
        self.state == State::Active && self.recording
    }
    /// The voice and recording views share two button positions. A press
    /// that began on one must never finish on the other.
    pub fn set_recording_controls(&mut self, show: bool, seconds: f32) {
        self.hover.target = None;
        self.pressed = None;
        self.recording = show;
        self.recording_saving = false;
        self.state = if show { State::Active } else { State::Rest };
        if show {
            self.live_preview = None;
            self.elapsed = seconds;
        }
    }
    /// What the pointer is on. Drawing asks the same places.
    pub fn control(&self, x: f32, y: f32) -> Option<Control> {
        if !self.hit(x, y) {
            return None;
        }
        let y = y - GAP * self.float.x;
        match self.state {
            State::Rest if y >= 0. && self.size.1.x >= 24. => Some(self.rest_control(x)),
            State::Rest | State::Glance => Some(Control::Expand),
            State::Active => self.voice_control(x, y),
            State::Expanded => self.panel_control(x, y),
            State::Steps => self.deed_control(x, y),
        }
    }
    /// The control id and value to apply when a level slider is let go.
    pub fn release(&self) -> Option<(usize, String)> {
        let (i, v, _) = self.level.as_ref()?;
        Some((self.controls.get(*i)?.0, format!("{}%", (v * 100.).round())))
    }
    /// A quick control's level from 0 to 1, if its value is a percentage.
    pub fn shown(&self, i: usize) -> Option<f32> {
        if let Some((slot, v, _)) = &self.level {
            if *slot == i {
                return Some(*v);
            }
        }
        let value = &self.controls.get(i)?.2;
        Some(value.trim_end_matches('%').parse::<f32>().ok()? / 100.)
    }
    /// Size the notch is heading for.
    fn target(&self) -> (f32, f32) {
        match self.state {
            State::Rest => self.rest_size(),
            State::Expanded => (self.state.size().0, self.panel_height()),
            State::Glance => self
                .notice
                .as_deref()
                .map_or(State::Glance.size(), notice::size),
            State::Steps => self.deed_size(self.line_wide()),
            State::Active => State::Active.size(),
        }
    }
    /// How far down the hardware goes for a Notch that is to be `height`
    /// tall.
    fn bar_target(&self, height: f32) -> f32 {
        match self.state {
            State::Expanded => HEAD,
            State::Steps => self.deed_head(),
            _ => height,
        }
    }
    /// Carry the lozenge and the names to the chosen view.
    fn seat_tabs(&mut self, dt: f32, instant: bool) -> bool {
        let (x, w) = self.tab_cell(self.tab);
        let bounce = if self.calm { 0.999 } else { 0.8 };
        let mut moving = self.indicator.sway(x, 24., bounce, dt, instant)
            | self.indicator_wide.sway(w, 24., bounce, dt, instant);
        for (i, name) in self.names.iter_mut().enumerate() {
            let open = if i == self.tab { 1. } else { 0. };
            moving |= name.step(open, 26., dt, instant)
        }
        moving
    }
    /// Move the body toward the size its state asks for. Width leads and
    /// height follows as the Notch opens, and the height goes first as it
    /// closes. The one that follows is held softly to begin with, so the
    /// shape is pulled out like a gel instead of growing like a resized box.
    fn grow(&mut self, dt: f32, reduce: bool) -> bool {
        let (width, height) = self.target();
        let grow = self.size.0.x < width;
        let hold = {
            let q = (self.lead / 0.15).min(1.);
            0.5 + 0.5 * q * q * (3. - 2. * q)
        };
        // Balanced arrives without a bounce. Full has a settle to it.
        let settle = |least: f32, give: f32| {
            if self.calm {
                0.999
            } else {
                least - give * self.elasticity
            }
        };
        let (across, down) = (settle(0.94, 0.31), settle(0.97, 0.2));
        let bar = self.bar_target(height);
        let (w, h) = if grow {
            (20., 18.5 * hold)
        } else {
            (17. * hold, 17.)
        };
        self.size.0.sway(width, w, across, dt, reduce)
            | self.size.1.sway(height, h, down, dt, reduce)
            | self.bar.step(bar, 20., dt, reduce)
    }
    pub fn update(&mut self, dt: f32, reduce: bool) -> bool {
        let instant = reduce || !self.fades;
        self.reduced = reduce;
        if self
            .hover
            .target
            .is_some_and(|k| self.hover.amount(k) == 0.)
        {
            self.attended = 0.
        }
        let mut moving = self.hover.update(dt, instant);
        let motion = dt * self.speed * self.transition_rate;
        let active = self.state == State::Active;
        let open = self.state == State::Expanded;
        let animated = self.micro && !reduce;

        moving |= self.turn_views(motion, instant);
        moving |= self.seat_tabs(motion, instant);
        moving |= self.play_marks(dt, open);
        if self.strip_action() != Some(Control::VoiceStyle) || !active {
            self.style_open = false;
            self.style_reveal = Spring::default();
        } else {
            moving |= self
                .style_reveal
                .fade(self.style_open, 0.15, 0.12, motion, instant);
        }

        // Lights that are drawn in steps, and one drawn mark that is not.
        let (mut stepped, mut smooth) = self.light_agents(dt, motion, instant, animated);
        let resting = self.state == State::Rest;
        let meter = animated
            && ((resting && self.lives.aim().0 == Some(Activity::Music))
                || (self.state == State::Glance && self.playing && self.notice.is_none()));
        if animated && (meter || active) {
            self.icon_time = (self.icon_time + motion) % 628.3185
        }
        stepped |= meter;
        let (moves, passes) = self.step_deed(motion, instant, animated);
        moving |= moves;
        stepped |= passes;

        let bloom = if self.dropping { 1. } else { 0. };
        let give = if self.calm { 0.999 } else { 0.67 };
        moving |= self.drop_bloom.sway(bloom, 21., give, motion, reduce);
        moving |= self.play_clips(dt, motion, animated && open && self.tab == 1);
        self.press.target = self.pressed;
        moving |= self.press.update(dt, instant);
        let float = if self.style == NotchStyle::HardwareNotch {
            0.
        } else {
            1.
        };
        moving |= self.float.step(float, 15., dt, reduce);
        let line = [Control::Expand, Control::Steps, Control::Jobs];
        let near = self.hover.target.is_some_and(|k| line.contains(&k));
        moving |= self
            .peek_alpha
            .fade(self.peek && resting && near, 0.24, 0.35, dt, instant);
        moving |= self.grow(motion, reduce);
        moving |= self.ease_levels(
            dt,
            instant || !(open || self.views.share(State::Expanded) > 0.),
        );
        self.searched = match self.mood {
            Mood::Searching => true,
            Mood::Thinking => self.searched && active,
            _ => false,
        };
        moving |= self.actions.fade(
            self.recording || self.mood == Mood::Listening || self.is_reply(),
            0.16,
            0.115,
            dt,
            instant,
        );
        moving |= self.update_text(dt, instant, reduce);
        moving |= self.step_notice(dt, instant);
        moving |= self.update_voice(dt, animated, reduce);
        let (steps, runs) = self.follow_track(dt, reduce, open);
        stepped |= steps;
        moving |= runs;
        moving |= self.morph.fade(
            active && self.mood == Mood::Searching,
            0.52,
            0.52,
            dt,
            reduce || !self.animate,
        );
        smooth &= !moving;
        self.ambient = stepped && !moving && !smooth;
        self.ambient_ear_only = (stepped || smooth)
            && !moving
            && resting
            && self.views.settled()
            && self.lives.settled()
            && self.preview_reveal.x <= 0.005
            && self.peek_alpha.x == 0.
            && self.drop_bloom.x == 0.
            && self.ear_moves();
        moving | stepped | smooth
    }
    /// Move each view on toward the one that is asked for.
    fn turn_views(&mut self, dt: f32, instant: bool) -> bool {
        let part = dt / view_change_seconds(self.change);
        self.lead = if self.views.aim() != self.state {
            0.
        } else {
            (self.lead + dt).min(1.)
        };
        let mut moving = self.views.step(self.state, part, instant);
        // One change at a time: a panel on its way in comes with the view it
        // is asked for.
        let whole = self.views.settled() && self.state == State::Expanded;
        moving |= self.tabs.step(self.tab, part, instant || !whole);
        let whole = self.views.settled() && self.state == State::Active;
        moving |= self.moods.step(self.mood, dt / 0.26, instant || !whole);
        let lives = self.activities();
        // The line stays as a sheet comes out under it, so it goes on
        // changing meanwhile.
        let whole = self.on_line();
        moving | self.lives.step(lives, dt / 0.32, instant || !whole)
    }
    /// The clocks of marks that move once and then stop.
    fn play_marks(&mut self, dt: f32, open: bool) -> bool {
        let run = |age: &mut f32, long: f32| {
            let on = *age < long;
            *age = (*age + dt * self.speed).min(1.);
            on
        };
        let mut moving = false;
        if self.play_age < 1. {
            moving |= run(&mut self.play_age, Moving::PlayPause.length()) && open
        }
        if self.attended < 1. {
            let gear = self.hover.target == Some(Control::Settings);
            moving |= run(&mut self.attended, Moving::Gear.length()) && gear
        }
        moving && self.marks().plays.is_some()
    }
    /// Run the agents' lights where one is on show. Returns whether they
    /// move in steps, and whether a drawn mark turns smoothly.
    fn light_agents(
        &mut self,
        dt: f32,
        motion: f32,
        instant: bool,
        animated: bool,
    ) -> (bool, bool) {
        let ear = (self.state == State::Rest)
            .then(|| self.agent_ear().map(|s| s.state))
            .flatten();
        let tab = self.state == State::Expanded && self.tab == 3;
        let seats = if tab {
            self.agents.settle(motion, instant)
        } else {
            self.agents.approval = None;
            self.agents.unseat();
            false
        };
        let lit = animated
            && (!self.signal.enabled || self.signal.animated)
            && (ear.is_some() || tab)
            && self.agents.moving(ear);
        if lit {
            self.agents.time = (self.agents.time + dt) % 1044.
        }
        // Status lights are drawn in steps. A drawn mark turns smoothly and
        // needs every frame, and so does a row on its way to its seat.
        (
            lit && self.signal.enabled && !seats,
            seats || (lit && !self.signal.enabled),
        )
    }
    /// The glint on a clip under the pointer, and on one that was started.
    fn play_clips(&mut self, dt: f32, motion: f32, on: bool) -> bool {
        let clip = match self.hover.target {
            Some(Control::Item(i))
                if on && self.shelf.get(i).is_some_and(|item| item.tag == "Clip") =>
            {
                Some(i)
            }
            _ => None,
        };
        if self.clip_hover != clip {
            self.clip_hover = clip;
            self.clip_sheen = 0.
        }
        if let Some((id, age)) = self.clip_started {
            self.clip_started = (on && age + dt < 1.).then_some((id, age + dt))
        }
        self.clip_sheen = if clip.is_some() {
            (self.clip_sheen + motion).min(1.)
        } else {
            1.
        };
        self.clip_started.is_some() || self.clip_sheen < 1.
    }
    /// Quick control values ease to what the system reports. A held slider
    /// is followed directly.
    fn ease_levels(&mut self, dt: f32, instant: bool) -> bool {
        if let Some((i, _, old)) = &self.level {
            let held = self.pressed == Some(Control::Level(*i));
            if !held && self.controls.get(*i).is_none_or(|c| c.2 != *old) {
                self.level = None
            }
        }
        let mut moving = false;
        for i in 0..3 {
            let Some((_, _, value)) = self.controls.get(i) else {
                continue;
            };
            let on = if value == "On" { 1. } else { 0. };
            let held = self.pressed == Some(Control::Level(i));
            let level = self.shown(i).unwrap_or(0.);
            moving |= self.switches[i].step(on, 30., dt, instant);
            moving |= self.levels[i].step(level, 30., dt, instant || held);
        }
        moving
    }
    /// The track's place while the Hub shows it. It moves on by less than a
    /// pixel at a time, so it is stepped like a light. A title too long for
    /// its room runs past, and needs every frame.
    fn follow_track(&mut self, dt: f32, reduce: bool, open: bool) -> (bool, bool) {
        let card = self.strip_visible();
        if !(open && self.tab == 0 && self.playing && (card || !self.shortcuts_visible())) {
            self.title_at = 0.;
            return (false, false);
        }
        if self.pressed != Some(Control::Scrub) {
            self.progress = self.player.progress();
        }
        let (wide, room) = if card {
            (self.title_wide.1, panel::TITLES[1])
        } else {
            (self.title_wide.0, panel::TITLES[0])
        };
        let runs = wide > room && !reduce && !self.calm;
        self.title_at = if runs { self.title_at + dt } else { 0. };
        (!reduce && self.player.duration > 0., runs)
    }
    /// The voice's meter, its lane and the light on the rim.
    fn update_voice(&mut self, dt: f32, animated: bool, reduce: bool) -> bool {
        let active = self.state == State::Active;
        let mut moving = false;
        let shown = active && !self.recording && self.live_preview.is_some();
        let reply = shown && self.is_reply();
        if reply {
            self.reply_age = if animated {
                (self.reply_age + dt).min(1.27)
            } else {
                1.27
            };
            moving |= self.reply_age < 1.27;
        }
        if shown && animated && self.live_preview.as_ref().is_some_and(|lp| lp.streaming) {
            for (i, band) in self.filaments.iter_mut().enumerate() {
                let sample = self.spectrum.map_or(self.energy.unwrap_or(0.), |spec| {
                    let slice = &spec[i * 28 / 5..(i + 1) * 28 / 5];
                    slice.iter().copied().fold(0., f32::max)
                });
                let target = 0.16 + 0.98 * mic_response(sample, self.waveform_gain);
                moving |= band.sway(target, 23., 0.67, dt, false);
            }
        }
        let running = active && !self.recording_saving && (!reply || self.mood == Mood::Speaking);
        // Audio arrives through atomics, not window messages. Keep sampling it
        // even when Windows disables the decorative animation clock.
        let metering = active
            && !self.recording
            && self.spectrum.is_some()
            && matches!(self.mood, Mood::Listening | Mood::Speaking);
        if metering {
            let sample = self.energy.unwrap_or_default().clamp(0., 1.);
            let rate = if sample > self.meter_level { 32. } else { 13. };
            self.meter_level +=
                (sample - self.meter_level) * if reduce { 1. } else { 1. - (-dt * rate).exp() };
        } else {
            self.meter_level = 0.;
        }
        if !reduce && running {
            self.phase = (self.phase + dt * 6.) % 628.3185;
            moving = true
        }
        let energy = self.level();
        if active {
            self.move_bands(dt, energy, reduce);
            let ribbon = self.ribbon();
            self.lane
                .update(dt, energy, &ribbon, &mut self.peaks, reduce);
        }
        let instant = reduce || !self.fades;
        moving |= self
            .edge
            .update(self.edge_mood(), energy, dt, reduce, instant, self.calm);
        moving | metering
    }
    fn move_bands(&mut self, dt: f32, energy: f32, reduce: bool) {
        let t = self.phase;
        let voice_c0 = 0.26 + 0.09 * t.sin();
        let voice_c1 = 0.52 + 0.08 * (1.4 * t).cos();
        let voice_c2 = 0.76 + 0.04 * (0.81 * t).sin();
        let search_c = 0.5 - 0.47 * (t * 0.61).cos();
        for (i, band) in self.bands.iter_mut().enumerate() {
            let target = match (self.mood, self.spectrum) {
                (Mood::Listening, Some(spec)) => mic_response(spec[i], self.waveform_gain),
                (Mood::Speaking, Some(spec)) => spec[i],
                _ => {
                    let x = (i as f32 + 0.5) / 28.;
                    let taper = (x * std::f32::consts::PI).sin().max(0.).sqrt();
                    let formant = |c: f32, r: f32| (-((x - c) / r).powi(2)).exp();
                    taper
                        * match self.mood {
                            Mood::Listening | Mood::Speaking => {
                                let voice = 0.23
                                    + 0.73 * formant(voice_c0, 0.12)
                                    + 0.65 * formant(voice_c1, 0.135)
                                    + 0.61 * formant(voice_c2, 0.09);
                                let ripple = 0.77
                                    + 0.16 * (37. * x - 2.3 * t).cos()
                                    + 0.07 * (81. * x + t).sin();
                                0.034 + 0.018 * (t * 0.42 + 5. * x).sin() + energy * voice * ripple
                            }
                            Mood::Thinking => 0.14 + 0.18 * (t * 0.7 - x * 9.).sin().powi(2),
                            Mood::Searching => 0.035 + 0.64 * formant(search_c, 0.07),
                            Mood::Idle => 0.05 + 0.02 * (t * 0.35 + x * 4.).cos(),
                        }
                }
            };
            let rate = if target > *band { 22. } else { 9. };
            *band +=
                (target.clamp(0., 1.) - *band) * if reduce { 1. } else { 1. - (-dt * rate).exp() };
        }
    }
    /// The bands as the lane draws them. The measured levels stay as they
    /// are for analysis. Quieter voices are lifted in the drawing only, with
    /// headroom kept for consonants.
    fn ribbon(&self) -> [f32; 28] {
        let (energy, t) = (self.level().powf(0.72), self.phase / 6.);
        std::array::from_fn(|i| {
            if self.spectrum.is_some() {
                let body = 0.38 + 0.19 * (i as f32 * 0.51 - t * 1.3).sin();
                ribbon_level(self.bands[i], energy * body)
            } else {
                self.bands[i]
            }
        })
    }
    fn level(&self) -> f32 {
        let t = self.phase;
        match self.mood {
            Mood::Listening | Mood::Speaking
                if self.spectrum.is_some() && self.energy.is_some() =>
            {
                self.meter_level
            }
            Mood::Speaking => self.energy.map(|e| e.clamp(0., 1.)).unwrap_or_else(|| {
                (0.32 + 0.68 * (t * 0.57).sin().abs())
                    * (0.32 + 0.68 * (t * 1.91 + 0.46 * (t * 1.2).sin()).sin().abs())
            }),
            Mood::Listening => self.energy.unwrap_or(0.).clamp(0., 1.),
            _ => 0.18,
        }
    }
    fn agent_signal_lights(&self, state: AgentStatus) -> [u8; 81] {
        let t = self.agents.time * self.speed;
        let time = match state {
            AgentStatus::Waiting => self.attention_time(t),
            AgentStatus::Working => self.signal_time(t),
            AgentStatus::Completed => self.signal_time(self.agents.time).filter(|t| *t < 0.78),
            AgentStatus::Error => None,
        };
        Signal::agent(state).frame_lights(time, 0.)
    }
    /// What is lit while only [`Self::ambient`] lights move. Identical values
    /// produce pixel-identical Notch output.
    pub fn ambient_lights(&self) -> Option<AmbientLights> {
        if !self.ambient || !self.micro || self.reduced {
            return None;
        }
        let states = match self.state {
            State::Rest => {
                let ear = self.agent_ear().map(|s| s.state);
                let is = |state| ear == Some(state);
                (
                    is(AgentStatus::Working),
                    is(AgentStatus::Waiting),
                    is(AgentStatus::Completed),
                )
            }
            State::Expanded if self.tab == 3 => self.agents.visible_states(),
            _ => (false, false, false),
        };
        let lit = |on: bool, state| on.then(|| self.agent_signal_lights(state));
        Some(AmbientLights {
            working: lit(states.0, AgentStatus::Working),
            waiting: lit(states.1, AgentStatus::Waiting),
            completed: lit(states.2, AgentStatus::Completed),
            step: match self.state {
                State::Expanded if self.tab == 0 => self.track_step(),
                State::Expanded => 0,
                State::Rest | State::Steps if self.steps.works() => self.steps.pass(),
                _ => self.meter_step(),
            },
        })
    }

    // ---- Drawing ----

    pub fn draw(&self, c: &Canvas, p: Palette) {
        c.clip(0., 0., 500., 266., || self.contents(c, p, false));
    }
    fn contents(&self, c: &Canvas, p: Palette, skip_moving: bool) {
        let top = GAP * self.float.x.clamp(0., 1.);
        let (w, h) = self.surface_size();
        let p = self.sheet(p, h);
        let Some((body, path)) = self.paint(c, p, (w, h)) else {
            return;
        };
        {
            let _own = c.pale_scope(p.light && self.preview_reveal.x > 0.5);
            self.draw_edge(c, &body, &path, p);
            self.draw_grip(c, &path, p)
        }
        let (from, to, t) = self.views.views();
        if self.views.settled() || self.on_line() {
            self.state_view(c, p, to, (w, top), skip_moving)
        } else {
            // The body cuts off what it has no room for yet.
            let _body = self.inside(c, top);
            c.view_change(
                self.change,
                (0., 0., 500., 266.),
                t,
                |c| self.state_view(c, p, from, (w, top), false),
                |c| self.state_view(c, p, to, (w, top), false),
                self.hue,
                p,
            )
        }
        self.under_head(c, p, (w, h), top)
    }
    /// The words, or the card of a connector, that hang under the head.
    fn under_head(&self, c: &Canvas, p: Palette, (w, h): (f32, f32), top: f32) {
        if self.steps.open.x > 0.005 {
            let _body = c.clip_scope(MIDDLE - w / 2. + 2., top, w - 4., h);
            c.local(0., top, 1., || self.deed_sheet(c, p))
        }
        if self.preview_reveal.x > 0.005 {
            let _body = c.clip_scope(MIDDLE - w / 2. + 2., top, w - 4., h);
            c.local(0., top, 1., || match &self.connector {
                Some(card) => self.draw_connector(c, p, card),
                None => self.draw_text(c, p),
            })
        }
    }
    /// All that stands on the body once it is still, and the light on its
    /// rim, without the body itself. Settings lays it on a body of its own.
    pub fn draw_content(&self, c: &Canvas, p: Palette) {
        let top = GAP * self.float.x.clamp(0., 1.);
        let (w, h) = self.surface_size();
        let p = self.sheet(p, h);
        let (_, start, path) = self.figure(w, h);
        if let Some(body) = c.outline(start.0, start.1, &path, true) {
            let _own = c.pale_scope(p.light && self.preview_reveal.x > 0.5);
            self.draw_edge(c, &body, &path, p)
        }
        self.state_view(c, p, self.state, (w, top), false);
        self.under_head(c, p, (w, h), top)
    }
    /// One state's content on a body `w` wide that starts at `top`.
    fn state_view(
        &self,
        c: &Canvas,
        p: Palette,
        state: State,
        (w, top): (f32, f32),
        skip_moving: bool,
    ) {
        match state {
            State::Rest | State::Steps => {
                let (_own, p) = body::on_hardware(c, p);
                self.draw_line(c, p, w, skip_moving)
            }
            State::Glance => c.local(0., top, 1., || self.glance(c, p)),
            State::Active => c.local(0., top, 1., || self.draw_head(c, p)),
            State::Expanded => c.local(0., top, 1., || self.draw_panel(c, p)),
        }
    }
    /// A message, or the track that has just started.
    fn glance(&self, c: &Canvas, p: Palette) {
        let (_own, p) = body::on_hardware(c, p);
        let mid = State::Glance.size().1 / 2.;
        let Some(text) = self.notice.as_deref() else {
            if self.player.title.is_empty() {
                return c.text_center("No media playing", 134., mid - 0.5, 232., 13.5, 1, DIM);
            }
            self.artwork(c, 134., mid - 13., 26., 7.);
            c.text(&self.player.title, 171., mid - 0.5, 158., 13.5, 1, WHITE);
            if self.playing {
                c.local(0., mid - 12., 1., || self.draw_meter(c, p, 346., 20.))
            } else {
                c.glyph(Glyph::Pause, 347., mid - 9., 18., DIM)
            }
            return;
        };
        self.draw_notice(c, text, p)
    }
    /// The accent as it is lit on the hardware, which is black under every
    /// sheet. `hue` is the step of it that reads on the sheet.
    fn lamp(&self) -> u32 {
        self.avatar_hue.unwrap_or(self.hue)
    }
    fn heat(&self, k: Control) -> f32 {
        self.hover.amount(k) + 0.9 * self.press.amount(k)
    }
    /// A control's hover wash, with a small dip about its center while held.
    fn button(
        &self,
        c: &Canvas,
        k: Control,
        (x, y, w, h): (f32, f32, f32, f32),
        r: f32,
        draw: impl FnOnce(),
    ) {
        let s = 1. - 0.05 * self.press.amount(k);
        c.stretch(x + w / 2., y + h / 2., s, s, || {
            c.wash(x, y, w, h, r, self.heat(k));
            draw()
        })
    }
    /// A key named inside the control it presses: the launcher's key, a size
    /// down.
    fn keycap(&self, c: &Canvas, x: f32, y: f32, w: f32, key: &str) {
        let r = c.pill(18.).min(5.);
        c.fill(x, y, w, 18., r, WHITE, 0.12);
        c.text_center(key, x, y + 8.5, w, 10., 1, LIGHT)
    }
}
/// The strength of one side of a change that is `share` its own. What leaves
/// clears the way ahead of what arrives, so two lines of text are never read
/// through each other.
fn handover(share: f32, arriving: bool) -> f32 {
    let q = if arriving {
        (share - 0.26) / 0.6
    } else {
        (share - 0.58) / 0.42
    }
    .clamp(0., 1.);
    q * q * (3. - 2. * q)
}
fn clock(seconds: u32) -> Timecode {
    Timecode::new(seconds)
}
/// Amplify quiet bands without clipping the top of a syllable at high gain.
/// At unity the measured FFT passes through unchanged.
fn mic_response(sample: f32, gain: f32) -> f32 {
    let x = sample.clamp(0., 1.);
    x * gain / (1. + x * (gain - 1.).max(0.))
}
fn ribbon_level(raw: f32, floor: f32) -> f32 {
    let x = raw.clamp(0., 1.).powf(0.66);
    let lifted = x * (1. + 0.48 * (1. - x));
    lifted + (1. - lifted) * floor
}
