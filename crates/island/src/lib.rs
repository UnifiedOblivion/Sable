mod review;
mod status;
pub use review::ReviewMarks;
pub use status::{Countdown, Readout};
mod agents;
mod tray;
pub use tray::{TrayApp, TrayPanel, POWER};
mod connectors;
mod edge;
mod lane;
pub mod paper;
pub use agents::Agents;
pub use connectors::ConnectorCard;
pub use edge::Edge;
pub use lane::Lane;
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
}
pub const STATES: [State; 4] = [State::Rest, State::Glance, State::Active, State::Expanded];
impl State {
    pub fn size(self) -> (f32, f32) {
        match self {
            Self::Rest => (112., 24.),
            Self::Glance => (244., 36.),
            Self::Active => (372., 64.),
            Self::Expanded => (452., 244.),
        }
    }
}
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Control {
    Expand,
    StopTimer(u64),
    Tab(usize),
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
    SwitchHub,
    Scrub,
    Quick(usize),
    CustomizeStrip,
    /// The slider inside a volume or brightness quick control.
    Level(usize),
    Command(usize),
    Shelf,
    /// A cell of the Shelf grid.
    Item(usize),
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
    /// Shelf is open; without one the cell shows the glyph and the title.
    pub thumb: Option<std::sync::Arc<Image>>,
    pub glyph: Glyph,
    /// A short reading set on the cell beside its tag, such as a clip's
    /// length. Empty when there is nothing to say.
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
        const TROUBLE: [&str; 8] = [
            "unavailable",
            "could not",
            "Unable",
            "busy",
            "Nothing to",
            "No text",
            "No display",
            "Add OpenRouter",
        ];
        if TROUBLE.iter().any(|t| text.contains(t)) {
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
const TABS: [(&str, Glyph, f32, f32); 5] = [
    ("Hub", Glyph::Hub, 43., 62.),
    ("Shelf", Glyph::Shelf, 106., 70.),
    ("Controls", Glyph::Sliders, 177., 93.),
    ("Agents", Glyph::Agents, 271., 83.),
    ("Tray", Glyph::Tray, 355., 66.),
];
/// Live dictation / assistant preview strip tucked directly beneath the Active Notch.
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
    /// Show the blinking accent caret while dictation/streaming is live.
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
/// Native hit targets for the hub and connector confirmations.
#[derive(Clone, Copy)]
pub struct VoiceTargets {
    write: bool,
    top: f32,
    left: f32,
    split: f32,
    right: f32,
}
impl VoiceTargets {
    const HUB: Self = Self {
        write: false,
        top: 202.,
        left: 297.,
        split: 378.,
        right: 456.,
    };

    pub fn control(self, x: f32, y: f32) -> Option<Control> {
        if self.write {
            if !(self.top..self.top + 30.).contains(&y) {
                return None;
            }
            return match x {
                284.0..358.0 => Some(Control::WriteDecision(false)),
                368.0..467.0 => Some(Control::WriteDecision(true)),
                _ => None,
            };
        }
        if !(self.top..self.top + 24.).contains(&y) || !(self.left..self.right).contains(&x) {
            return None;
        }
        Some(if x < self.split {
            Control::VoiceEngine
        } else {
            Control::VoiceStyle
        })
    }
}
/// Characters a line of the live strip holds, and the lines it shows.
const STRIP_WRAP: (usize, usize) = (57, 4);
/// Size and line pitch of the live strip's text.
const STRIP_TEXT: f32 = 14.5;
const STRIP_LEAD: f32 = 21.;
/// The most a strip adds under the Notch: four lines and the hint.
const STRIP_MOST: f32 = 181.;
/// The Before and After switch of a review, by its left edge and width.
const COMPARE: (f32, f32) = (338., 132.);
const STRIP_FOOTER: f32 = 30.;
/// 34 px header, 7 px above and below the text, then the passive status line.
fn strip_height(lines: usize) -> f32 {
    48. + lines.clamp(1, STRIP_WRAP.1) as f32 * STRIP_LEAD + STRIP_FOOTER
}
/// The strip shows a review's text as it was before the edit.
fn lines_before(preview: &Option<LivePreview>) -> bool {
    preview.as_ref().is_some_and(|lp| lp.label == "Original")
}
/// Space between the screen edge and a floating notch.
pub const GAP: f32 = 6.;
/// Tiles the Controls drawer has room for.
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
/// The most favourites the Hub shows: two rows of four.
pub const FAVOURITES: usize = 8;
/// Quantized 9 × 9 LED intensities for visible Notch agent tiles (`Working`,
/// `Waiting`, `Completed`). Identical values draw pixel-identical output while
/// the rest of the Notch is stationary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AmbientLights {
    working: Option<[u8; 81]>,
    waiting: Option<[u8; 81]>,
    completed: Option<[u8; 81]>,
}
pub struct Island {
    pub agents: Agents,
    pub hover: Hover<Control>,
    pub pressed: Option<Control>,
    pub player: Player,
    /// The Hub's favourites, in order.
    pub hub: Vec<HubTile>,
    /// While something plays, a compact player sits with the favourites.
    /// Off, the player and the favourites take turns as before.
    pub beside: bool,
    pub prefer_shortcuts: bool,
    pub alternate_hub: bool,
    pub state: State,
    pub size: Spring2D,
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
    pub ear_reveal: Spring,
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
    pub mood: Mood,
    pub voice: VoiceVisual,
    pub animate: bool,
    pub hue: u32,
    /// The unmodified live accent. Text and controls use a darker step on pale glass.
    pub avatar_hue: Option<u32>,
    pub elapsed: f32,
    pub morph: Spring,
    pub hub_frame: std::cell::RefCell<Option<std::sync::Arc<Image>>>,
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
    pub indicator: Spring,
    pub content_alpha: f32,
    pub layers: Vec<(State, Mood, usize, f32)>,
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
    pub breath: f32,
    pub march: f32,
    pub switches: [Spring; 3],
    pub levels: [Spring; 3],
    /// The Shelf grid, newest first. Only the first `SHELF` have a cell.
    pub shelf: Vec<ShelfItem>,
    /// A short confirmation, such as `Saved to Shelf`, shown in the glance
    /// pill in place of the track. It does not animate: once the pill has
    /// opened the notch is still until the caller clears it.
    pub notice: Option<String>,
    /// A file is being dragged over the notch.
    pub dropping: bool,
    /// True while out-of-process screen recording (`--record-host`) is active.
    pub recording: bool,
    /// True briefly while `--record-host` is finalizing the MP4 after Stop.
    pub recording_saving: bool,
    /// Pure-Direct2D live dictation preview card tucked below the Active Notch.
    pub live_preview: Option<LivePreview>,
    pub connector: Option<ConnectorCard>,
    /// Smooth fade/slide reveal for `live_preview`.
    pub preview_reveal: Spring,
    /// The strip seating itself under the notch: 0 away, 1 in place, with
    /// a small overshoot on the way in.
    pub preview_seat: Spring,
    /// Height the strip is drawn at. It eases to the height of its text,
    /// so a line that wraps grows the card instead of jumping it.
    pub preview_height: Spring,
    /// The strip as last given, kept so it can fade out once the caller
    /// has cleared it, with the lines its text wraps to.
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
    /// Reduced motion, as the last update was given it. What pulses on
    /// its own holds still at full strength.
    pub reduced: bool,
    /// Balanced motion: lights step half as often and nothing moves only
    /// because the pointer rests somewhere.
    pub calm: bool,
    /// The last update moved nothing but status lights, which are drawn in
    /// steps. The host may then paint every few display frames, not each.
    pub ambient: bool,
    /// True after [`Self::update`] when the resting Notch is completely settled
    /// and only its right-ear agent emblem (Matrix or Classic) is animating.
    pub ambient_ear_only: bool,
    /// LED state tiles. Off, every surface keeps its own marks.
    pub signal: SignalStyle,
    /// Strength of the Dither style's halftone ridges, from 0 to 1. Zero
    /// draws none.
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
    /// The lines of the text the strip held before this one, and how far
    /// this one has taken over from them.
    pub faded_lines: Vec<String>,
    pub turn: f32,
    /// The thumb of the Before and After switch: 0 at Before, 1 at After.
    pub compare: Spring,
    /// How wide the track's title is in the full player and in the compact
    /// one, and how long one too long for its room has been running past.
    pub title_wide: (f32, f32),
    pub title_at: f32,
}
impl Default for Island {
    fn default() -> Self {
        Self {
            hover: Hover::default(),
            pressed: None,
            player: Player::default(),
            hub: HubAction::DEFAULTS.map(HubTile::tool).into(),
            beside: false,
            prefer_shortcuts: false,
            alternate_hub: false,
            state: State::Rest,
            size: Spring2D(Spring::new(112.), Spring::new(24.)),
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
            transcript_lines: STRIP_WRAP.1,
            ear_reveal: Spring::default(),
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
            mood: Mood::Listening,
            voice: VoiceVisual::Aurora,
            animate: true,
            hue: VIOLET,
            avatar_hue: None,
            elapsed: 0.,
            morph: Spring::default(),
            hub_frame: Default::default(),
            ground: Default::default(),
            bands: [0.; 28],
            peaks: [0.; 28],
            spectrum: None,
            peek: true,
            fades: true,
            peek_alpha: Spring::default(),
            indicator: Spring::default(),
            content_alpha: 1.,
            layers: vec![(State::Rest, Mood::Listening, 0, 1.)],
            energy: None,
            meter_level: 0.,
            style: NotchStyle::HardwareNotch,
            float: Spring::default(),
            tint: 1.,
            progress: 0.,
            level: None,
            press: Hover::default(),
            breath: 0.,
            march: 0.,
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
            preview_seat: Spring::default(),
            preview_height: Spring::new(strip_height(1)),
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
        }
    }
}
impl Island {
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
    /// A Player tile stands with the favourites where the two take turns.
    fn player_tile(&self) -> bool {
        !self.beside && !self.player.title.is_empty()
    }
    fn favourites(&self) -> usize {
        self.hub.len().min(FAVOURITES)
    }
    fn tile_count(&self) -> usize {
        self.favourites() + usize::from(self.player_tile())
    }
    /// Up to five tiles stand tall in one row. More make two rows of small
    /// tiles, and under the compact player there is one row of small ones.
    fn small_tiles(&self) -> bool {
        self.strip_visible() || self.tile_count() > 5
    }
    fn shortcut_bounds(&self, slot: usize) -> (f32, f32, f32, f32) {
        let count = self.tile_count().max(1);
        let centred = |step: f32, n: usize| 44. + ((416. - step * n as f32) / 2.).floor();
        if self.strip_visible() {
            let step = (416. / count as f32).floor().min(104.);
            return (
                centred(step, count) + slot as f32 * step,
                102.,
                step - 4.,
                48.,
            );
        }
        if count > 5 {
            let columns = count.div_ceil(2);
            let step = (416. / columns as f32).floor();
            let (row, column) = (slot / columns, slot % columns);
            // A shorter second row sits centred under the first.
            let here = if row == 0 { columns } else { count - columns };
            return (
                centred(step, here) + column as f32 * step,
                54. + 49. * row as f32,
                step - 4.,
                46.,
            );
        }
        let step = (416. / count as f32).floor().min(104.);
        let left = if count >= 4 {
            44.
        } else {
            centred(step, count)
        };
        (left + slot as f32 * step, 55., step - 4., 95.)
    }
    pub fn set_player(&mut self, player: Player) {
        if self.player.title.is_empty() || player.title.is_empty() {
            self.alternate_hub = false;
        }
        self.playing = player.rate > 0.;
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
        *self.hub_frame.get_mut() = None;
    }
    fn artwork(&self, c: &Canvas, x: f32, y: f32, size: f32) {
        if let Some(img) = &self.player.art {
            c.rounded_image_arc(img, x, y, size, size, (size * 0.22).min(15.), true);
        } else {
            c.well(x, y, size, size, (size * 0.22).min(15.));
            c.glyph(
                Glyph::Wave,
                x + size * 0.23,
                y + size * 0.23,
                size * 0.54,
                self.hue,
            );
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
    /// What the Active notch is doing in `mood`, as a tile. Nothing while it
    /// only stands ready.
    fn head_signal(&self, mood: Mood) -> Option<Signal> {
        Some(match mood {
            Mood::Listening => Signal::Listening,
            Mood::Speaking => Signal::Speaking,
            Mood::Searching => Signal::Searching,
            Mood::Thinking if self.transcribing == Some(VoiceMode::Cloud) => Signal::Uploading,
            Mood::Thinking if self.transcribing == Some(VoiceMode::Local) => Signal::Syncing,
            // An edit being made and dictated text being finished are both
            // text on its way out. Only an answer is thought about.
            Mood::Thinking if self.editing || !self.asking => Signal::Writing,
            Mood::Thinking => Signal::Thinking,
            Mood::Idle if self.is_reply() => Signal::Done,
            Mood::Idle => return None,
        })
    }
    /// The state tile of the Active head. It runs on the clocks the head
    /// already keeps, and a voice tile follows the meter the ribbon follows.
    fn head_tile(&self, c: &Canvas, kind: Signal, x: f32, y: f32) {
        let time = match kind {
            // An answer lands once, then is read.
            Signal::Done => self.signal_time(self.reply_age),
            _ => self.signal_time(self.icon_time),
        };
        let level = match kind {
            Signal::Listening | Signal::Speaking if time.is_some() => {
                Self::light_level(self.level(), self.signal.response)
            }
            Signal::Listening | Signal::Speaking => 0.5,
            _ => 0.,
        };
        c.signal(x, y, 18., kind, time, level, self.signal);
    }
    /// The level a voice tile shows for a meter reading. Speech into a
    /// headset reads between a quarter and a half of the meter, which left
    /// the bars a row or two tall where the preview in Settings fills the
    /// tile. So that range fills it here too, and silence keeps a low
    /// ripple that says the microphone is open. `response` is the Light
    /// response setting: 1.9 at Balanced, less at Calm, more at Lively.
    fn light_level(meter: f32, response: f32) -> f32 {
        0.16 + 0.84 * (meter * response).clamp(0., 1.)
    }
    fn can_circle(&self) -> bool {
        self.circle_enabled
            && self.state == State::Active
            && self.mood == Mood::Listening
            && !self.asking
            && !self.editing
            && !self.recording
    }
    pub fn control(&self, x: f32, y: f32) -> Option<Control> {
        if !self.hit(x, y) {
            return None;
        }
        use Control::*;
        let y = y - GAP * self.float.x;
        let inside =
            |l: f32, t: f32, w: f32, h: f32| (l..l + w).contains(&x) && (t..t + h).contains(&y);
        if self.can_circle() {
            let (l, t, w, h) = self.circle_bounds();
            if inside(l, t - 1., w, h + 2.) {
                return Some(CircleReference);
            }
        }
        if self.state == State::Active && self.preview_reveal.x > 0.90 {
            if let Some((action, left)) = self.strip_action() {
                if self.style_open && action == VoiceStyle && inside(30., self.size.1.x, 440., 33.)
                {
                    return Self::style_cells()
                        .find(|(_, l, w)| (*l..*l + *w).contains(&x))
                        .map(|(style, _, _)| ChooseStyle(style));
                }
                if action == FollowUp && inside(left - 88., self.size.1.x, 82., 33.) {
                    return Some(AskHistory);
                }
                if inside(left, self.size.1.x, 110., 33.) {
                    return Some(action);
                }
            }
        }
        if self.state == State::Active && self.reviewing && self.preview_reveal.x > 0.90 {
            for (key, _, x, w) in self.edit_actions() {
                if inside(x, 14., w, 36.) {
                    return Some(key);
                }
            }
            if inside(COMPARE.0, self.size.1.x, COMPARE.1, 33.) {
                return Some(EditCompare);
            }
        }
        if self.state == State::Active && self.preview_reveal.x > 0.90 {
            let foot =
                self.surface_size().1 - STRIP_FOOTER - if self.fallback_hint { 18. } else { 0. };
            for i in 0..self.source_chips() {
                let (left, w) = Self::source_cell(i);
                if inside(left, foot, w, STRIP_FOOTER) {
                    return Some(Source(i));
                }
            }
        }
        let buttons = self.recording || self.mood == Mood::Listening || self.is_reply();
        match self.state {
            State::Rest if y >= 0. && self.size.1.x >= 24. => self.readout.stop(x).or(Some(Expand)),
            State::Rest | State::Glance => Some(Expand),
            State::Active
                if (buttons || self.mood == Mood::Speaking)
                    && inside(self.dismiss_x() - 4., 11., 42., 42.) =>
            {
                Some(Close)
            }
            State::Active if buttons && inside(382. + self.action_offset(), 11., 42., 42.) => {
                Some(Accept)
            }
            State::Active
                if self.live_preview.is_some()
                    && self.preview_lines.len() > self.transcript_lines
                    && inside(
                        205.,
                        self.surface_size().1
                            - STRIP_FOOTER
                            - if self.fallback_hint { 18. } else { 0. },
                        121.,
                        STRIP_FOOTER,
                    ) =>
            {
                Some(History(x < 267.))
            }
            State::Active => self
                .voice_targets()
                .and_then(|targets| targets.control(x, y + GAP * self.float.x)),
            State::Expanded => {
                if self.tab == 0 && !self.engine_label.is_empty() {
                    if let Some(k) = VoiceTargets::HUB.control(x, y) {
                        return Some(k);
                    }
                }
                if self.tab == 0 {
                    if self.shortcuts_visible() {
                        if self.strip_visible() {
                            for (i, shown) in self.player.buttons.iter().enumerate() {
                                let (x, y, w, h) = Self::strip_button(i);
                                if *shown && inside(x, y, w, h) {
                                    return Some(Media(i));
                                }
                            }
                            let (x, y, w, h) = Self::strip_button(3);
                            if inside(x, y, w, h) {
                                return Some(SwitchHub);
                            }
                        }
                        let favourites = self.favourites();
                        for i in 0..self.tile_count() {
                            let (x, y, w, h) = self.shortcut_bounds(i);
                            if inside(x, y, w, h) {
                                return Some(if i == favourites {
                                    SwitchHub
                                } else {
                                    HubShortcut(i)
                                });
                            }
                        }
                    } else {
                        if inside(419., 52., 36., 36.) {
                            return Some(SwitchHub);
                        }
                        if self.player.seek && inside(161., 96., 292., 18.) {
                            return Some(Scrub);
                        }
                    }
                }
                if inside(425., 10., 32., 32.) {
                    return Some(Close);
                }
                for (i, (_, _, l, w)) in TABS.into_iter().enumerate() {
                    if inside(l, 13., w, 27.) {
                        return Some(Tab(i));
                    }
                }
                if self.tab == 4 {
                    return self.tray.control(x, y);
                }
                if self.tab == 3 {
                    return self.agents.control(x, y);
                }
                if self.tab == 0
                    && !self.engine_label.is_empty()
                    && x >= 289.
                    && (199.0..229.0).contains(&y)
                {
                    return None;
                }
                if inside(44., 199., 412., 30.) {
                    return Some(Shelf);
                }
                if self.tab == 1 {
                    for i in 0..self.shelf.len().min(SHELF) {
                        let (x, y, w, h) = Self::cell(i);
                        if inside(x, y, w, h) {
                            return Some(Item(i));
                        }
                    }
                }
                for i in 0..3 {
                    let cell = 44. + i as f32 * 140.;
                    if let Some((id, _, _)) = self.controls.get(i) {
                        // The icon end of the pill opens the control itself.
                        // The rest of it is the slider.
                        if matches!(id, 9 | 3) && inside(cell + 26., 158., 102., 35.) {
                            return Some(Level(i));
                        }
                        if inside(cell, 158., 132., 35.) {
                            return Some(Quick(i));
                        }
                    }
                    if self.tab == 0
                        && !self.shortcuts_visible()
                        && self.player.buttons[i]
                        && inside(249. + i as f32 * 41., 115., 34., 34.)
                    {
                        return Some(Media(i));
                    }
                    if self.tab == 2
                        && inside(
                            44.,
                            51. + i as f32 * 34.,
                            if self.drawer.is_empty() { 412. } else { 132. },
                            32.,
                        )
                    {
                        return Some(Command(i));
                    }
                }
                if self.controls.len() < 3 && inside(44., 158., 412., 35.) {
                    return Some(CustomizeStrip);
                }
                if self.tab == 2 {
                    for j in 0..self.drawer.len().min(DRAWER) {
                        let (x, y) = Self::tile(j);
                        if inside(x, y, 132., 32.) {
                            return Some(Quick(3 + j));
                        }
                    }
                }
                None
            }
        }
    }
    /// A Shelf cell: left, top, width and height. Four across and two down
    /// fill the body between the tab bar and the quick controls.
    pub fn cell(i: usize) -> (f32, f32, f32, f32) {
        (
            44. + 104.5 * (i % 4) as f32,
            51. + 54. * (i / 4) as f32,
            98.5,
            48.,
        )
    }
    /// Corner of a Controls drawer tile: two columns beside the commands.
    fn tile(j: usize) -> (f32, f32) {
        (184. + 140. * (j % 2) as f32, 51. + 34. * (j / 2) as f32)
    }
    /// The control behind a quick cell or a drawer tile: slot, name, value.
    pub fn quick(&self, i: usize) -> Option<&(usize, String, String)> {
        if i < 3 {
            self.controls.get(i)
        } else {
            self.drawer.get(i - 3).filter(|_| i - 3 < DRAWER)
        }
    }
    /// The notch outline in its window, for the glass behind it.
    pub fn outline(&self) -> Outline {
        let (w, h) = self.surface_size();
        let (_, start, path) = self.figure(w, h, 0.);
        Outline::Path {
            x: start.0,
            y: start.1,
            path: path.to_vec(),
        }
    }
    pub fn clip_at(&self, i: usize, x: f32, y: f32) -> Option<u64> {
        let item = self.shelf.get(i)?;
        let (left, top, w, h) = Self::cell(i);
        let y = y - GAP * self.float.x + 1.5 * self.hover.amount(Control::Item(i));
        let width = clip_width(&item.detail);
        (item.tag == "Clip"
            && !item.detail.is_empty()
            && (left + w - width - 5. ..left + w - 5.).contains(&x)
            && (top + h - 18. ..top + h - 4.).contains(&y))
        .then_some(item.id)
    }
    /// Follow the pointer while the scrub bar or a level slider is held.
    /// Returns whether a held control took the movement.
    pub fn drag(&mut self, x: f32) -> bool {
        match self.pressed {
            Some(Control::Scrub) => self.progress = ((x - 161.) / 292.).clamp(0., 1.),
            Some(Control::Level(i)) => {
                let Some((_, _, value)) = self.controls.get(i) else {
                    return false;
                };
                let (left, width) = Self::level_track(i);
                let v = ((x - left) / width).clamp(0., 1.);
                self.level = Some((i, v, value.clone()))
            }
            _ => return false,
        }
        true
    }
    /// The control id and value to apply when a level slider is let go.
    pub fn release(&self) -> Option<(usize, String)> {
        let (i, v, _) = self.level.as_ref()?;
        Some((self.controls.get(*i)?.0, format!("{}%", (v * 100.).round())))
    }
    /// What the Active head calls a state of the voice.
    pub fn mood_label(&self, m: Mood) -> &'static str {
        match m {
            Mood::Idle if self.is_reply() => "Sable",
            Mood::Idle => "Ready",
            Mood::Listening if self.clipboard_edit => "Edit clipboard",
            Mood::Listening if self.editing => "Edit selection",
            Mood::Listening if self.asking => "Ask Sable",
            Mood::Listening if self.hands_free && self.live_preview.is_none() => "Hands-free",
            Mood::Listening => "Listening",
            // Names the speaker, so it is not read as the user's turn.
            Mood::Speaking => "Sable speaking",
            Mood::Searching => "Searching web",
            Mood::Thinking if self.transcribing.is_some() => "Transcribing",
            Mood::Thinking if self.editing => "Editing",
            Mood::Thinking if !self.asking => "Finishing text",
            Mood::Thinking => "Thinking",
        }
    }
    /// The name of a tab, by its place in the bar.
    pub fn tab_name(i: usize) -> &'static str {
        TABS.get(i).map_or("", |t| t.0)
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
        if self.state == State::Rest {
            self.rest_size()
        } else {
            self.state.size()
        }
    }
    fn rest_size(&self) -> (f32, f32) {
        let (w, h) = (self.rest_width, State::Rest.size().1);
        let k = self.peek_alpha.x;
        let line = self.readout.width();
        let ears = self.agent_ear().is_some() || (self.side_ears && self.playing);
        if line > 0. {
            // A hairline opens only as far as the enabled content needs.
            let pad = if ears { 100. } else { 36. };
            return (w.max(line + pad) + 12. * k, if ears { 36. } else { 32. });
        }
        if ears {
            return (w.max(186.) + 12. * k, 36.);
        }
        if self.style == NotchStyle::MinimalHairline {
            // The hairline opens into the full resting pill under the pointer.
            (w * 4. / 7. + (w * 3. / 7. + 12.) * k, 5. + 19. * k)
        } else {
            (w + 12. * k, h)
        }
    }
    /// Each tab body on screen with its share of the Expanded layer. The
    /// tab bar and the strips under it are drawn once for all of them.
    fn bodies(&self) -> impl Iterator<Item = (usize, f32)> {
        let mut weights = [0.; TABS.len()];
        for &(_, _, tab, a) in self.layers.iter().filter(|l| l.0 == State::Expanded) {
            weights[tab] += a;
        }
        let total = weights.iter().sum::<f32>().max(f32::EPSILON);
        weights
            .into_iter()
            .enumerate()
            .filter(|b| b.1 > 0.)
            .map(move |(i, a)| (i, a / total))
    }
    pub fn update(&mut self, dt: f32, reduce: bool) -> bool {
        let instant = reduce || !self.fades;
        let mut moving = self.hover.update(dt, instant);
        let motion = dt * self.speed * self.transition_rate;
        if self.state != State::Active
            || !matches!(self.strip_action(), Some((Control::VoiceStyle, _)))
        {
            self.style_open = false;
            self.style_reveal = Spring::default();
        } else {
            moving |= self
                .style_reveal
                .fade(self.style_open, 0.15, 0.12, motion, instant);
        }
        let ear_state = (self.state == State::Rest)
            .then(|| self.agent_ear().map(|s| s.state))
            .flatten();
        let agent_ear = ear_state.is_some();
        let ears = self.side_ears && self.playing && self.state == State::Rest && !agent_ear;
        let agent_tab = self.state == State::Expanded && self.tab == 3;
        if agent_tab {
            moving |= self.agents.settle(motion, instant)
        } else {
            self.agents.unseat()
        }
        let mut stepped = false;
        let mut agent_clock_only = false;
        if self.micro
            && !reduce
            && (!self.signal.enabled || self.signal.animated)
            && (agent_ear || agent_tab)
            && self.agents.moving(ear_state)
        {
            self.agents.time = (self.agents.time + dt) % 1044.;
            // Status lights are drawn in steps. A drawn mark turns smoothly
            // and needs every frame.
            if self.signal.enabled {
                stepped = true
            } else {
                agent_clock_only = true
            }
        }
        moving |= self
            .ear_reveal
            .fade(ears || agent_ear, 0.23, 0.14, motion, instant);
        moving |= self.drop_bloom.sway(
            if self.dropping { 1. } else { 0. },
            21.,
            0.67,
            motion,
            reduce,
        );
        let clip = match self.hover.target {
            Some(Control::Item(i))
                if self.state == State::Expanded
                    && self.tab == 1
                    && self.shelf.get(i).is_some_and(|item| item.tag == "Clip") =>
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
            self.clip_started = (self.micro
                && !reduce
                && self.state == State::Expanded
                && self.tab == 1
                && age + dt < 1.)
                .then_some((id, age + dt));
            moving |= self.clip_started.is_some();
        }
        if clip.is_some() && self.micro && !reduce {
            self.clip_sheen = (self.clip_sheen + motion).min(1.);
            moving |= self.clip_sheen < 1.;
        } else {
            self.clip_sheen = 1.
        }
        let command = self.state == State::Expanded
            && self.tab == 2
            && matches!(self.hover.target, Some(Control::Command(0 | 2)));
        let animated = self.micro && !reduce;
        if animated && (command || ears || self.state == State::Active) {
            self.icon_time = (self.icon_time + motion) % 628.3185;
            moving |= command || ears;
        }
        self.press.target = self.pressed;
        moving |= self.press.update(dt, instant);
        moving |= self.float.step(
            if self.style == NotchStyle::HardwareNotch {
                0.
            } else {
                1.
            },
            15.,
            dt,
            reduce,
        );
        moving |= self.peek_alpha.fade(
            self.peek && self.state == State::Rest && self.hover.target == Some(Control::Expand),
            0.24,
            0.35,
            dt,
            instant,
        );
        if self.peek_alpha.x > 0. && !reduce && !self.calm {
            // A peeked notch breathes for as long as the pointer rests on it.
            self.breath = (self.breath + dt * 2.6) % TAU;
            moving = true
        } else {
            self.breath = 0.
        }
        if (self.hover.target == Some(Control::Shelf) || self.dropping) && !reduce {
            self.march = (self.march + dt * 10.) % 6.8;
            moving = true
        }
        // Width leads and height follows as the Notch opens, and the height
        // goes first as it closes. The one that follows is held softly to
        // begin with, so the shape is pulled out like a gel and settles with
        // a little overshoot instead of growing like a resized box.
        let (width, height) = self.target();
        let grow = self.size.0.x < width;
        self.lead = if self.layers.last().is_some_and(|l| l.0 != self.state) {
            0.
        } else {
            (self.lead + motion).min(1.)
        };
        let hold = {
            let q = (self.lead / 0.15).min(1.);
            0.5 + 0.5 * q * q * (3. - 2. * q)
        };
        moving |= self.size.0.sway(
            width,
            if grow { 20. } else { 17. * hold },
            0.94 - 0.31 * self.elasticity,
            motion,
            reduce,
        ) | self.size.1.sway(
            height,
            if grow { 18.5 * hold } else { 17. },
            0.97 - 0.2 * self.elasticity,
            motion,
            reduce,
        );
        moving |= self
            .indicator
            .sway(self.tab as f32, 26., 0.82, motion, instant);

        // Keep every partially visible layer on reversal. Their combined weight
        // stays one even when a second state change interrupts the first.
        let current = (self.state, self.mood, self.tab);
        if self
            .layers
            .last()
            .is_none_or(|&(s, m, t, _)| (s, m, t) != current)
        {
            let mut alpha = 0.;
            self.layers.retain(|&(s, m, t, a)| {
                if (s, m, t) == current {
                    alpha = a;
                    false
                } else {
                    true
                }
            });
            self.layers.push((self.state, self.mood, self.tab, alpha));
        }
        let (incoming, old) = self.layers.split_last_mut().unwrap();
        let prev = incoming.3;
        incoming.3 = if instant {
            1.
        } else {
            (prev + dt / 0.235).min(1.)
        };
        self.content_alpha = incoming.3;
        for (_, _, _, a) in old {
            *a *= (1. - incoming.3) / (1. - prev).max(f32::EPSILON);
        }
        if self.content_alpha == 1. {
            self.layers.drain(..self.layers.len() - 1);
        } else {
            moving = true;
        }
        // Quick control values ease to what the system reports. Follow a
        // held slider directly, and skip the work while the strip is hidden.
        let open = self.layers.iter().any(|l| l.0 == State::Expanded);
        if let Some((i, _, old)) = &self.level {
            let held = self.pressed == Some(Control::Level(*i));
            if !held && self.controls.get(*i).is_none_or(|c| c.2 != *old) {
                self.level = None
            }
        }
        for i in 0..3 {
            let Some((_, _, value)) = self.controls.get(i) else {
                continue;
            };
            let on = if value == "On" { 1. } else { 0. };
            let held = self.pressed == Some(Control::Level(i));
            let level = self.shown(i).unwrap_or(0.);
            moving |= self.switches[i].step(on, 30., dt, instant || !open);
            moving |= self.levels[i].step(level, 30., dt, instant || !open || held);
        }
        // A drawn agent mark turning in the ear keeps the Hub's picture,
        // as it did while that clock counted as movement.
        if !(moving || agent_clock_only) || self.hover.target.is_some() || self.tab != 0 {
            *self.hub_frame.get_mut() = None;
        }
        self.reduced = reduce;
        let active = self.state == State::Active;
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
        let show_preview = active && !self.recording && self.live_preview.is_some();
        // The strip's text is wrapped once when it changes, not per frame.
        if let Some(lp) = &self.live_preview {
            if self.preview_last.as_ref() != Some(lp) {
                if lp.header() == "Assistant reply"
                    && self
                        .preview_last
                        .as_ref()
                        .is_none_or(|last| last.header() != "Assistant reply")
                {
                    self.reply_age = 0.;
                    self.scroll = Some(0);
                }
                self.preview_count = lp.count_label();
                let lines = wrap_preview(&lp.combined(), STRIP_WRAP.0, usize::MAX);
                let lines = std::mem::replace(&mut self.preview_lines, lines);
                // Another kind of text takes over: an answer after its
                // question, or the other side of a review.
                let other = self
                    .preview_last
                    .as_ref()
                    .is_some_and(|last| last.header() != lp.header());
                if other && !instant && self.preview_reveal.x > 0. {
                    let first = (self.feed.x.round() as usize).min(lines.len());
                    self.faded_lines = lines;
                    self.faded_lines.drain(..first);
                    self.faded_lines.truncate(self.transcript_lines);
                    self.turn = 0.;
                    self.caret_to = None;
                    self.feed = Spring::new(self.first_line() as f32);
                }
                self.needs_measure = self.connector.is_none();
                self.preview_last = Some(lp.clone())
            }
        }
        if self.preview_last.is_some() {
            let tall = if self.connector.is_some() {
                180.
            } else {
                strip_height(self.preview_lines.len().min(self.transcript_lines))
                    + if self.fallback_hint { 18. } else { 0. }
            };
            self.edit_age = if reduce {
                1.
            } else {
                (self.edit_age + dt).min(1.)
            };
            moving |= show_preview && self.edit_age < 0.28;
            if show_preview && self.preview_reveal.x == 0. {
                // It arrives at its own height, with its text in place. Only
                // later changes ease.
                self.preview_height = Spring::new(tall);
                self.turn = 1.;
                self.follow_text(0., true);
            }
            // A new text is wrapped by its letters until the painter has
            // measured it. Following that guess would nudge the lines.
            if instant || !self.needs_measure {
                moving |= self.follow_text(dt, instant);
            }
            self.turn = if instant {
                1.
            } else {
                (self.turn + dt / 0.24).min(1.)
            };
            if self.turn < 1. {
                moving = true
            } else if !self.faded_lines.is_empty() {
                self.faded_lines = Vec::new()
            }
            let before = lines_before(&self.preview_last);
            moving |= self
                .compare
                .step(if before { 0. } else { 1. }, 26., dt, instant);
            moving |= self
                .preview_reveal
                .fade(show_preview, 0.2, 0.15, dt, instant)
                | self.preview_height.sway(tall, 24., 0.86, dt, instant)
                | self.preview_seat.sway(
                    if show_preview { 1. } else { 0. },
                    21.,
                    0.74,
                    dt,
                    instant,
                );
            if !show_preview && self.preview_reveal.x == 0. && self.live_preview.is_none() {
                // Faded out: nothing of it is kept.
                self.preview_last = None;
                self.preview_lines = Vec::new();
                self.faded_lines = Vec::new();
                self.caret_to = None;
                self.scroll = None;
                self.preview_seat = Spring::default()
            }
        }
        // A notice seats itself once, then is read, not watched: the pill
        // holds still under it.
        let noticed = self.state == State::Glance && self.notice.is_some();
        moving |= self
            .notice_pop
            .sway(if noticed { 1. } else { 0. }, 19., 0.62, dt, instant);
        let glance = self.state == State::Glance && self.playing && self.notice.is_none();
        let reply = show_preview
            && self
                .live_preview
                .as_ref()
                .is_some_and(|lp| lp.header() == "Assistant reply");
        if reply {
            self.reply_age = if animated {
                (self.reply_age + dt).min(1.27)
            } else {
                1.27
            };
            moving |= self.reply_age < 1.27;
        }
        let dictating =
            show_preview && animated && self.live_preview.as_ref().is_some_and(|lp| lp.streaming);
        if dictating {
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
        let pulse = !reduce && (running || glance || (ears && self.micro));
        if pulse {
            self.phase = (self.phase + dt * 6.) % 628.3185;
        }
        if self.state == State::Expanded
            && self.tab == 0
            && self.playing
            && (!self.shortcuts_visible() || self.strip_visible())
        {
            if self.pressed != Some(Control::Scrub) {
                self.progress = self.player.progress();
            }
            if !reduce {
                if self.micro {
                    self.phase = (self.phase + dt * 6.) % 628.3185;
                }
                moving |= self.micro || self.player.duration > 0.;
            }
            let (wide, room) = if self.shortcuts_visible() {
                (self.title_wide.1, Self::TITLES[1])
            } else {
                (self.title_wide.0, Self::TITLES[0])
            };
            if wide > room && !reduce && !self.calm {
                self.title_at += dt;
                moving = true
            } else {
                self.title_at = 0.
            }
        } else {
            self.title_at = 0.
        }
        moving |= self.morph.fade(
            active && self.mood == Mood::Searching,
            0.52,
            0.52,
            dt,
            reduce || !self.animate,
        );
        let energy = self.level();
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
        if active {
            let ribbon = self.ribbon();
            self.lane
                .update(dt, energy, &ribbon, &mut self.peaks, reduce);
        }
        moving |= self
            .edge
            .update(self.edge_mood(), energy, dt, reduce, instant, self.calm);
        let moving = moving | pulse | metering;
        self.ambient = stepped && !moving;
        self.ambient_ear_only = (stepped || agent_clock_only)
            && !moving
            && self.state == State::Rest
            && self.agent_ear().is_some()
            && self.layers.len() == 1
            && self.layers[0].0 == State::Rest
            && self.layers[0].3 == 1.
            && self.ear_reveal.x == 1.
            && self.preview_reveal.x <= 0.005
            && self.peek_alpha.x == 0.
            && self.drop_bloom.x == 0.;
        moving | stepped | agent_clock_only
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
    pub fn voice_targets(&self) -> Option<VoiceTargets> {
        if let Some(card) = &self.connector {
            return (self.state == State::Active
                && !self.recording
                && self.preview_reveal.x > 0.95
                && self.preview_height.x >= 168.
                && matches!(card, ConnectorCard::Write { .. }))
            .then_some(VoiceTargets {
                write: true,
                top: self.connector_top() + 138.,
                ..VoiceTargets::HUB
            });
        }
        None
    }
    fn action_offset(&self) -> f32 {
        if self.recording || self.connector.is_some() {
            0.
        } else {
            50. * self.preview_reveal.x
        }
    }
    /// Left edge of the `×`. It leaves room for the primary, and stands in
    /// the primary's place while there is none.
    fn dismiss_x(&self) -> f32 {
        let alone = self.mood == Mood::Speaking && !self.is_reply() && !self.recording;
        self.action_offset() + if alone { 386. } else { 335. }
    }
    /// The Active head is one row of columns: the companion, the state over
    /// its lane, the timer, then the actions. This is the lane, by its left
    /// edge and width. It gives way to the timer, which takes the room the
    /// actions leave while there are none.
    fn lane_bounds(&self) -> (f32, f32) {
        let x = 132. - self.action_offset();
        (x, self.timer_right() - 46. - x)
    }
    fn timer_right(&self) -> f32 {
        let free = 1. - self.actions.x.clamp(0., 1.);
        let own = 102. - 51. * self.share(Mood::Speaking);
        323. + self.action_offset() + own * free
    }
    /// How far the Active head has turned to `mood`, as it fades in.
    fn share(&self, mood: Mood) -> f32 {
        let (mut of, mut all) = (0., 0.);
        for &(_, m, _, a) in self.layers.iter().filter(|l| l.0 == State::Active) {
            all += a;
            of += if m == mood { a } else { 0. };
        }
        if all > 0. {
            of / all
        } else {
            f32::from(u8::from(self.mood == mood))
        }
    }
    /// The Circle chip ends where the lane ends, on the label's line. It has
    /// room for its name once the head has widened over a transcript.
    fn circle_bounds(&self) -> (f32, f32, f32, f32) {
        let (x, w) = self.lane_bounds();
        let wide = 26. + 50. * (self.action_offset() / 50.);
        (x + w - wide, 5., wide, 20.)
    }
    fn edit_actions(&self) -> impl Iterator<Item = (Control, &'static str, f32, f32)> + '_ {
        [
            // Cancel carries its key. The row ends on the right edge of the
            // strip's text, as the head's own two buttons do.
            (Control::EditCancel, "Cancel", 238., 92.),
            (Control::EditCopy, "Copy", 336., 56.),
            (Control::EditApply, "Apply", 398., 72.),
        ]
        .into_iter()
        .filter(move |(k, _, _, _)| !self.copy_only || *k != Control::EditApply)
        .map(move |(k, label, x, w)| (k, label, if self.copy_only { x + 78. } else { x }, w))
    }
    pub fn is_reply(&self) -> bool {
        self.live_preview
            .as_ref()
            .is_some_and(|lp| lp.header() == "Assistant reply")
    }
    pub fn surface_size(&self) -> (f32, f32) {
        let reveal = if self.connector.is_none() {
            self.preview_reveal.x
        } else {
            0.
        };
        let w = self.size.0.x;
        (
            w + (472. - w) * reveal,
            self.size.1.x + self.preview_height.x.min(STRIP_MOST) * reveal,
        )
    }
    /// The same track and thumb geometry drive drawing and pointer capture.
    fn rail(&self) -> Option<(f32, f32, f32, f32, usize)> {
        let end = self
            .preview_lines
            .len()
            .saturating_sub(self.transcript_lines);
        if self.state != State::Active
            || self.live_preview.is_none()
            || self.preview_reveal.x < 0.9
            || end == 0
        {
            return None;
        }
        let y = GAP * self.float.x + self.size.1.x + 37. - 4. * (1. - self.preview_seat.x);
        let h =
            self.preview_height.x - STRIP_FOOTER - 40. - if self.fallback_hint { 18. } else { 0. };
        if h < 16. {
            return None;
        }
        let thumb = (h * self.transcript_lines as f32 / self.preview_lines.len() as f32).max(12.);
        let start = (h - thumb) * self.scroll.unwrap_or(end).min(end) as f32 / end as f32;
        Some((y, h, thumb, start, end))
    }
    pub fn preview_pointer(&mut self, x: f32, y: f32, down: bool, held: bool) -> (bool, bool) {
        if !held && !down {
            self.scroll_grab = None;
        }
        let Some((top, h, thumb, start, end)) = self.rail() else {
            self.scroll_grab = None;
            return (false, false);
        };
        let over = (468.0..486.).contains(&x) && (top..top + h).contains(&y);
        let dy = y - top;
        if down && over {
            self.scroll_grab = Some(if (start..=start + thumb).contains(&dy) {
                dy - start
            } else {
                thumb / 2.
            });
        }
        if let Some(grab) = self.scroll_grab {
            let line = (((dy - grab) / (h - thumb)).clamp(0., 1.) * end as f32).round() as usize;
            self.scroll = (line < end).then_some(line);
            return (true, true);
        }
        (over, false)
    }

    pub fn scroll_preview(&mut self, delta: f32) {
        if self.live_preview.is_none() || delta == 0. {
            return;
        }
        let end = self
            .preview_lines
            .len()
            .saturating_sub(self.transcript_lines);
        let steps = (delta.signum() * delta.abs().ceil()) as isize;
        let at = self
            .scroll
            .unwrap_or(end)
            .min(end)
            .saturating_add_signed(steps.saturating_neg());
        self.scroll = (at < end).then_some(at);
    }
    /// Use the same DirectWrite advances as the word painter. Keep the start
    /// line fixed while reading history, and resume following at the bottom.
    pub fn measure_preview(&mut self, c: &Canvas) {
        if !std::mem::take(&mut self.needs_measure) {
            return;
        }
        let title = |size: f32| c.measure(&self.player.title, size, 1);
        self.title_wide = (title(17.), title(13.));
        let Some(lp) = &self.live_preview else { return };
        let measure = |word: &str| c.measure(word, STRIP_TEXT, 0);
        self.preview_lines = fit_lines(&lp.combined(), 432., measure);
        // The caret goes where the last word ends, as the painter sets it.
        let space = measure(" ");
        self.caret_to = self.preview_lines.last().map(|line| {
            let words = line.split_whitespace().map(|w| measure(w) + space);
            (self.preview_lines.len() - 1, words.sum())
        });
        if self.reviewing {
            self.review_marks
                .check_wrap(lp.label == "Original", &self.preview_lines);
        }
        if self
            .scroll
            .is_some_and(|i| i + self.transcript_lines >= self.preview_lines.len())
        {
            self.scroll = None;
        }
        if self.reduced {
            self.preview_height = Spring::new(
                strip_height(self.preview_lines.len().min(self.transcript_lines))
                    + if self.fallback_hint { 18. } else { 0. },
            );
            self.follow_text(0., true);
        }
    }
    /// The first line in view: the newest ones, unless the reader scrolled.
    fn first_line(&self) -> usize {
        let end = self
            .preview_lines
            .len()
            .saturating_sub(self.transcript_lines);
        self.scroll.unwrap_or(end).min(end)
    }
    /// Slide the lines and the caret to where the text now has them. On a
    /// new line the caret starts at once; along one it glides.
    fn follow_text(&mut self, dt: f32, instant: bool) -> bool {
        let first = self.first_line() as f32;
        let mut moving = self.feed.step(first, 21., dt, instant);
        if let Some((line, x)) = self.caret_to {
            let jump = instant || line != self.caret_line;
            self.caret_line = line;
            moving |= self.caret.step(x, 34., dt, jump);
        }
        moving
    }
    pub fn hit(&self, x: f32, y: f32) -> bool {
        if self.voice_targets().and_then(|t| t.control(x, y)).is_some() {
            return true;
        }
        let dx = (x - 250.).abs();
        let (width, h) = self.surface_size();
        let w = width / 2.;
        let f = self.float.x;
        if f > 0.5 {
            // The gap above a floating notch belongs to it, so the pointer
            // can be thrown at the screen edge. A hairline keeps a target
            // a hand can find.
            let (w, bottom) = (w.max(36.), (GAP * f + h).max(16.));
            let r = (h * 0.5).min(26.);
            return (0. ..bottom).contains(&y)
                && dx <= w
                && (y < bottom - r || dx < w - r || (dx - w + r).hypot(y - bottom + r) <= r);
        }
        let r = (h * 0.54).min(26.);
        y >= 0.
            && y < h
            && dx
                <= w + if y < 10. {
                    10. - (100. - (y - 10.).powi(2)).sqrt()
                } else {
                    0.
                }
            && (y < h - r || dx < w - r || (dx - w + r).powi(2) + (y - h + r).powi(2) <= r * r)
    }
    /// The notch outline, grown by `d` on every free side. Returns the
    /// lower corner radius, the start point and the closed path.
    ///
    /// The lower corners ease into the sides instead of meeting them at an
    /// arc's end, and the foot is two curves that meet in the middle, so it
    /// can hang while the Notch is still falling into its height.
    fn figure(&self, w: f32, h: f32, d: f32) -> (f32, (f32, f32), [Path; 9]) {
        let f = self.float.x.clamp(0., 1.);
        let (l, r) = (250. - w / 2. - d, 250. + w / 2. + d);
        let (top, bottom) = (f * (GAP - d), GAP * f + h + d);
        let height = bottom - top;
        let b = ((h * (0.54 - 0.04 * f)).min(26.) + d * 0.5)
            .min(height / 2.)
            .min((r - l) / 2.);
        // Above zero the top corners are concave shoulders that meet the
        // screen edge. Below zero they are the round corners of a pill.
        let e = ((11. + 13. * self.drop_bloom.x) * (1. - 2. * f).max(0.)
            - b * (2. * f - 1.).max(0.))
        .clamp(b - height, height - b);
        let (k, j) = if e >= 0. { (0.36, 0.27) } else { (0.4, 0.4) };
        let rise = e.abs();
        // How far along each side a corner starts to turn. With room it
        // starts early and turns slowly at first; the middle of the turn
        // stays where a round corner of `b` has it.
        let reach = (1.528 * b).min(height - rise).min((r - l) / 2.).max(b);
        let near = reach * (2.343 * b / reach.max(0.01) - 1.) / 3.;
        let mid = (l + r) / 2.;
        let low = bottom + self.sag();
        let run = (mid - l - reach) * 0.45;
        (
            b,
            (l - e, top),
            [
                Line(r + e, top),
                Curve(r + e * k, top, r, top + rise * j, r, top + rise),
                Line(r, bottom - reach),
                Curve(r, bottom - near, r - near, bottom, r - reach, bottom),
                Curve(r - reach - run, bottom, mid + run, low, mid, low),
                Curve(mid - run, low, l + reach + run, bottom, l + reach, bottom),
                Curve(l + near, bottom, l, bottom - near, l, bottom - reach),
                Line(l, top + rise),
                Curve(l, top + rise * j, l - e * k, top, l - e, top),
            ],
        )
    }
    /// How far the middle of the foot runs ahead of its ends, as a drop's
    /// does. It follows the speed of the height, so a settled Notch and one
    /// without stretch have a straight foot.
    fn sag(&self) -> f32 {
        (self.size.1.v * 0.0075 * self.elasticity).clamp(-3.5, 5.5)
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
    /// Quantized Matrix LED grids for visible agent tiles while [`Self::ambient`]
    /// is active. Identical values produce pixel-identical Notch output.
    pub fn ambient_lights(&self) -> Option<AmbientLights> {
        if !self.ambient
            || !self.signal.enabled
            || !self.signal.animated
            || !self.micro
            || self.reduced
        {
            return None;
        }
        let (working, waiting, completed) = if self.state == State::Rest {
            match self.agent_ear().map(|s| s.state) {
                Some(AgentStatus::Working) => (true, false, false),
                Some(AgentStatus::Waiting) => (false, true, false),
                Some(AgentStatus::Completed) => (false, false, true),
                _ => (false, false, false),
            }
        } else if self.state == State::Expanded && self.tab == 3 {
            self.agents.visible_states()
        } else {
            return None;
        };
        Some(AmbientLights {
            working: working.then(|| self.agent_signal_lights(AgentStatus::Working)),
            waiting: waiting.then(|| self.agent_signal_lights(AgentStatus::Waiting)),
            completed: completed.then(|| self.agent_signal_lights(AgentStatus::Completed)),
        })
    }
    #[allow(clippy::type_complexity)]
    fn rest_ear_geometry(&self) -> Option<((f32, f32, f32), (f32, f32, f32), AgentStatus)> {
        if !self.ambient_ear_only {
            return None;
        }
        let agent = self.agent_ear()?;
        let f = self.float.x.clamp(0., 1.);
        let (w, h) = self.surface_size();
        let top = GAP * f;
        let (mut sw, sh) = State::Rest.size();
        let readout_w = self.readout.width();
        if readout_w > 0. {
            sw = readout_w + 36. + 64. * self.ear_reveal.x;
        }
        let scale = (w / sw).min(h / sh).min(1.);
        let ox = 250. * (1. - scale);
        let oy = top + (h - sh * scale) * 0.5;
        let (ex, ey, ew) = if readout_w > 0. {
            let point = 250. - readout_w / 2. - 22. - self.ear_reveal.x * 5.;
            (500. - point - 10., 2., 20.)
        } else {
            let point = 250. - 40. - 29. * self.ear_reveal.x;
            (500. - point - 11., 1., 22.)
        };
        Some(((ox, oy, scale), (ex, ey, ew), agent.state))
    }
    /// Logical DIP patch covering the resting Notch's animated agent ear emblem.
    /// Pair with [`Self::draw_ear_base`] and [`Self::draw_ear_overlay`] via
    /// [`Renderer::frame_with_overlay`] / [`Renderer::patch_overlay`].
    pub fn ear_patch(&self) -> Option<(f32, f32, f32, f32)> {
        let ((ox, oy, scale), (ex, ey, ew), _) = self.rest_ear_geometry()?;
        let pad = ew * 0.40 + 2.;
        let l = (ox + (ex - pad) * scale).max(0.);
        let t = (oy + (ey - pad) * scale).max(0.);
        let r = (ox + (ex + ew + pad) * scale).min(500.);
        let b = (oy + (ey + ew + pad) * scale).min(266.);
        (r > l && b > t).then_some((l, t, r - l, b - t))
    }
    pub fn draw(&self, c: &Canvas, p: Palette) {
        c.clip(0., 0., 500., 266., || self.contents(c, p, false));
    }
    /// Base pass for settled resting agent-ear updates: draws everything except
    /// the right-ear agent emblem.
    pub fn draw_ear_base(&self, c: &Canvas, p: Palette) {
        let skip = self.rest_ear_geometry().is_some();
        c.clip(0., 0., 500., 266., || self.contents(c, p, skip));
    }
    /// Overlay pass for settled resting agent-ear updates: draws only the
    /// right-ear agent emblem at its exact resting transform.
    pub fn draw_ear_overlay(&self, c: &Canvas, p: Palette) {
        let Some(((ox, oy, scale), (ex, ey, ew), state)) = self.rest_ear_geometry() else {
            return;
        };
        c.clip(0., 0., 500., 266., || {
            c.inked(p.light, || {
                c.local(ox, oy, scale, || {
                    self.agent_emblem(c, state, ex, ey, ew);
                });
            });
        });
    }
    fn contents(&self, c: &Canvas, p: Palette, skip_rest_ear_emblem: bool) {
        let f = self.float.x.clamp(0., 1.);
        let peek = self.peek_alpha.x;
        let (width, h) = self.surface_size();
        let p = self.sheet(p, h);
        let w = width + 1.6 * peek * self.breath.sin();
        let l = 250. - w / 2.;
        let top = GAP * f;
        // Thin, closely spaced layers on a floating readout keep the
        // falloff smooth against bright wallpaper. Leave active HUD costs alone.
        let steps = if self.state == State::Rest && f > 0.5 && self.readout.width() > 0. {
            14
        } else if p.light {
            // Five would show as bands around a pale sheet.
            10
        } else {
            5
        };
        for layer in 0..steps {
            let t = (layer as f32 + 0.5) / steps as f32;
            let (d, a) = if steps == 5 {
                [
                    (1., 0.11),
                    (3., 0.09),
                    (6., 0.07),
                    (10., 0.045),
                    (13., 0.025),
                ][layer]
            } else {
                (t * 14., 0.728 / steps as f32 * (1. - t).powi(2))
            };
            // A floating notch throws its shadow down.
            let (_, start, path) = self.figure(w, h, d);
            c.shape(
                start.0,
                start.1 + f * d * 0.3,
                &path,
                0,
                a * (1. + 0.35 * f) * p.shadow.clamp(0., 2.),
                0.,
            )
        }
        let (b, start, path) = self.figure(w, h, 0.);
        let Some(body) = c.outline(start.0, start.1, &path, true) else {
            return;
        };
        let span = ((0., top), (0., top + h));
        if p.glass || p.focus || c.theme().is_some() {
            // The sheet is see-through, so its shadow stays outside it.
            if p.glass {
                c.punch(&body);
            }
            let b = (l, top, w, h);
            // Docked, the upper edge belongs to the screen, not the sheet.
            // The polished edge waits above the outline and comes into view
            // as the notch floats free.
            let lift = 18. * (1. - f);
            c.keyline(&body, p);
            c.material(&body, (l, top - lift, w, h + lift), p);
            c.material_edge(&body, b, p)
        } else {
            c.solid(&body, p.base, 1., 0.);
            c.lit(
                &body,
                (0., top - b),
                span.1,
                &[(0., p.raised, 1.), (1., p.base, 1.)],
                1.,
                0.,
            );
            c.grain(l, top, w, h, b);
            c.lit_radial(
                &body,
                (250., top),
                (w * 0.62, (h * 0.9).max(30.)),
                &[(0., WHITE, 0.055), (1., WHITE, 0.)],
                1.,
            );
            // The edge light of Pure Obsidian at the default sheen is the
            // measure. A darker material and a lower sheen catch less.
            let edge = (p.rim.0 / 0.24).clamp(0.2, 2.2);
            // Hanging from the edge, the lower lip catches the light.
            // Floating, the top edge does.
            c.lit(
                &body,
                span.0,
                span.1,
                &[(0., WHITE, 0.09), (0.6, WHITE, 0.17), (1., WHITE, 0.27)],
                (1. - f) * edge,
                c.px,
            );
            c.lit(
                &body,
                span.0,
                span.1,
                &[(0., WHITE, 0.3), (0.5, WHITE, 0.16), (1., WHITE, 0.1)],
                f * edge,
                c.px,
            );
            c.fade(0.5 * (1. - f) * edge.min(1.), || {
                c.rim(l + b, top + h - c.px, w - 2. * b)
            });
            c.fade(f * edge.min(1.), || c.rim(l + b, top, w - 2. * b))
        }
        let bloom = self.drop_bloom.x.clamp(0., 1.);
        if bloom > 0. {
            c.lit(
                &body,
                (l, top),
                (l + w, top + h),
                &[(0., 0xd7cdff, 1.), (0.46, 0x997bff, 1.), (1., 0xaaeeff, 1.)],
                bloom,
                1.6,
            );
            for x in [l, l + w] {
                c.glow(x, top, 23., 18., 0x997bff, 0.42 * bloom)
            }
        }
        c.inked(p.light, || {
            self.draw_edge(c, &body, &path, p);
            self.inside(c, &body, w, self.size.1.x, top, p, skip_rest_ear_emblem)
        });
        if self.preview_reveal.x > 0.005 {
            if let Some(card) = &self.connector {
                self.draw_connector(c, p, card)
            } else {
                c.clip(l + 2., top, w - 4., h, || {
                    self.draw_live_preview(c, p, top + self.size.1.x)
                });
            }
        }
    }
    /// The head's indicator when the status lights are classic icons: the
    /// drawn mark of what the notch is doing, centred on `(x, y)`. A search
    /// has none, since the avatar itself turns into the globe. Says whether
    /// it drew one.
    fn head_mark(&self, c: &Canvas, mood: Mood, x: f32, y: f32) -> bool {
        let live = self.micro && !self.reduced;
        let t = self.icon_time;
        let mark = match mood {
            Mood::Listening if self.asking => Mark::Ask(if live {
                0.5 + 0.5 * (t * 3.1).sin()
            } else {
                0.42
            }),
            Mood::Idle if self.is_reply() => {
                Mark::Reply(if live { self.reply_age / 1.27 } else { 0.47 })
            }
            Mood::Listening | Mood::Speaking => {
                for (i, band) in self.filaments.iter().enumerate() {
                    let h = if live {
                        3. + 10. * band.x + 2. * (self.phase * 1.5 - i as f32).sin()
                    } else {
                        4. + 8. * REST_BANDS[i]
                    };
                    c.fill(
                        x - 9. + i as f32 * 4.,
                        y - h / 2.,
                        2.2,
                        h,
                        1.1,
                        self.hue,
                        1.,
                    );
                }
                return true;
            }
            _ => return false,
        };
        c.mark(mark, x - 10., y - 10., 20.);
        true
    }
    /// Where dictation runs and how it is written up: two cells of the shelf
    /// row, in the hand of the quick controls above them.
    fn voice_cells(&self, c: &Canvas) {
        let VoiceTargets {
            top,
            left,
            split,
            right,
            ..
        } = VoiceTargets::HUB;
        let y = top + 12.;
        let (engine, mark) = match self.engine_label {
            "Cloud" => ("Cloud", Mark::Cloud),
            "Local Server" => ("Server", Mark::OnDevice),
            label => (label, Mark::OnDevice),
        };
        let style = self.style_label;
        for (key, x, w, mark, text) in [
            (Control::VoiceEngine, left, split - left, mark, engine),
            (
                Control::VoiceStyle,
                split,
                right - split,
                Mark::Quill,
                style,
            ),
        ] {
            c.fill(c.snap(x - 1.), y - 8., c.px, 16., 0., WHITE, 0.13);
            let cell = (x + 2., y - 14.5, w - 5., 29.);
            self.button(c, key, cell, c.pill(29.).min(11.), || {
                let span = c.measure(text, 11., 1).min(w - 30.);
                let start = x + (w - span - 19.) * 0.5;
                c.mark(mark, start, y - 7.5, 15.);
                c.text(text, start + 19., y, span + 2., 11., 1, WHITE);
            });
        }
    }

    /// Count stays anchored even when context is off or the app name is long.
    fn preview_footer(&self, c: &Canvas, x: f32, top: f32, w: f32) {
        let y = top + STRIP_FOOTER / 2.;
        c.fill(x, c.snap(top), w, c.px, 0., WHITE, 0.075);
        // What just happened to an answer takes the count's place where its
        // sources have the status line's.
        let news = !self.sources.is_empty()
            && self.is_reply()
            && !self.answer_status.is_empty()
            && !self.answer_status.contains("web source");
        if news {
            let ink = mix(LIGHT, self.hue, 0.4);
            c.text_right(&self.answer_status, x + w - 112., y, 112., 11., 1, ink)
        } else if self.show_word_count {
            c.text_right(&self.preview_count, x + w - 112., y, 112., 10.5, 2, DIM);
        }
        let history = self.preview_lines.len() > self.transcript_lines;
        if history {
            // One rim holds both directions, the width of their hit target.
            // The way that has nowhere left to go stands back.
            self.chip(c, (205., y - 10., 121., 20.), 0.);
            c.fill(c.snap(267.), y - 5., c.px, 10., 0., WHITE, 0.12);
            let r = (c.pill(20.) - 2.).max(0.);
            for (back, left, w, label) in
                [(true, 205., 62., "Earlier"), (false, 267., 59., "Latest")]
            {
                let enabled = if back {
                    self.scroll != Some(0)
                } else {
                    self.scroll.is_some()
                };
                let hot = if enabled {
                    self.hover.amount(Control::History(back)).min(1.)
                } else {
                    0.
                };
                c.fill(left + 2., y - 8., w - 4., 16., r, WHITE, hot * 0.09);
                c.fade(if enabled { 1. } else { 0.5 }, || {
                    c.text_center(
                        label,
                        left,
                        y,
                        w,
                        11.,
                        1,
                        if enabled { mix(LIGHT, WHITE, hot) } else { DIM },
                    )
                });
            }
        }
        let shown = self.source_chips();
        if shown > 0 {
            for (i, (site, _)) in self.sources.iter().take(shown).enumerate() {
                let (left, w) = Self::source_cell(i);
                let heat = self.heat(Control::Source(i)).min(1.);
                self.chip(c, (left, y - 10., w, 20.), heat);
                let ink = mix(LIGHT, WHITE, heat);
                c.text_center(site, left + 7., y, w - 14., 10.5, 1, ink)
            }
            let more = self.sources.len() - shown;
            if more > 0 {
                let (left, w) = Self::source_cell(shown - 1);
                let mut digits = *b"+00";
                digits[1] += (more.min(99) / 10) as u8;
                digits[2] += (more.min(99) % 10) as u8;
                if more < 10 {
                    digits.swap(0, 1);
                }
                let text = std::str::from_utf8(&digits[usize::from(more < 10)..]).unwrap();
                c.text(text, left + w + 8., y, 30., 10.5, 1, DIM)
            }
            return;
        }
        if self.is_reply() && !self.answer_status.is_empty() {
            c.text(
                &self.answer_status,
                x,
                y,
                if history { 170. } else { w - 110. },
                11.,
                1,
                LIGHT,
            );
            return;
        }
        if self.context_badge.is_empty() {
            return;
        }
        let protected = self.context_badge == "Protected";
        let offset = if protected {
            c.mark(Mark::Guard, x, y - 9., 18.);
            23.
        } else if let Some(icon) = &self.context_icon {
            c.image_arc(icon, x, y - 9., 18., 18.);
            23.
        } else {
            0.
        };
        c.text(
            &self.context_badge,
            x + offset,
            y,
            if history { 163. - offset } else { w - 143. },
            11.,
            1,
            if protected { LIGHT } else { DIM },
        );
    }
    /// How many of an answer's sources the footer shows. The pager takes
    /// their room while the answer is longer than the strip.
    fn source_chips(&self) -> usize {
        let room = if self.preview_lines.len() > self.transcript_lines {
            1
        } else {
            3
        };
        if self.is_reply() {
            self.sources.len().min(room)
        } else {
            0
        }
    }
    /// Left edge and width of a source's chip.
    fn source_cell(i: usize) -> (f32, f32) {
        (30. + 112. * i as f32, 106.)
    }
    // Keep the style picker in the strip. A separate window would steal focus
    // from the insertion target, especially if the user releases the hotkey here.
    fn style_cells() -> impl Iterator<Item = (CleanupStyle, f32, f32)> {
        use CleanupStyle::*;
        [Clean, Code, Email, Casual, Concise, Formal, Notes, Raw]
            .into_iter()
            .enumerate()
            .map(|(i, s)| (s, 30. + i as f32 * 55., 55.))
    }
    fn style_choices(&self, c: &Canvas, jy: f32, selected: &str) {
        let t = self.style_reveal.x;
        c.fade(t, || {
            let y = jy + 3. * (1. - t);
            self.chip(c, (30., y - 12., 440., 24.), 0.);
            let r = (c.pill(24.) - 2.).max(0.);
            for (style, x, w) in Self::style_cells() {
                let current = style.label() == selected
                    || (style == CleanupStyle::Clean && matches!(selected, "" | "Clean"));
                let hot = self.heat(Control::ChooseStyle(style)).min(1.);
                c.fill(
                    x + 2.,
                    y - 10.,
                    w - 4.,
                    20.,
                    r,
                    WHITE,
                    if current { 0.17 } else { 0.085 * hot },
                );
                if current {
                    c.ring(x + 2., y - 10., w - 4., 20., r, WHITE, 0.17, c.px);
                }
                c.text_center(
                    style.label(),
                    x,
                    y,
                    w,
                    11.,
                    1,
                    if current {
                        WHITE
                    } else {
                        mix(LIGHT, WHITE, hot)
                    },
                );
            }
        });
    }
    fn strip_action(&self) -> Option<(Control, f32)> {
        let lp = self.live_preview.as_ref()?;
        if self.connector.is_some() || self.editing || self.recording || self.reviewing {
            return None;
        }
        if self.is_reply() && !self.reply_question.is_empty() && !lp.text.is_empty() {
            Some((Control::FollowUp, 360.))
        } else if self.mood == Mood::Listening
            && lp.header() == "Live dictation"
            && lp.streaming
            && !self.asking
        {
            Some((
                Control::VoiceStyle,
                if self.hands_free { 258. } else { 360. },
            ))
        } else {
            None
        }
    }
    fn draw_live_preview(&self, c: &Canvas, p: Palette, notch_bottom: f32) {
        // What is showing, or what is fading out after the caller cleared
        // it. A strip drawn before any update wraps its text here.
        use std::borrow::Cow;
        let (lp, lines): (&LivePreview, Cow<[String]>) =
            match (&self.live_preview, &self.preview_last) {
                (Some(lp), Some(last)) if lp == last => (lp, Cow::Borrowed(&self.preview_lines)),
                (Some(lp), _) => (
                    lp,
                    Cow::Owned(wrap_preview(&lp.combined(), STRIP_WRAP.0, STRIP_WRAP.1)),
                ),
                (None, Some(last)) => (last, Cow::Borrowed(&self.preview_lines)),
                (None, None) => return,
            };
        let a = self.preview_reveal.x.clamp(0., 1.);
        // A strip that was never updated stands settled at its own height.
        let settled = self.preview_last.is_none();
        let seat = if settled { 1. } else { self.preview_seat.x };
        let card_w = 472.;
        let card_x = 250. - card_w / 2.;
        let hint = if self.fallback_hint { 18. } else { 0. };
        let card_h = if settled {
            strip_height(lines.len()) + hint
        } else {
            self.preview_height.x
        }
        .clamp(strip_height(1) + hint, strip_height(STRIP_WRAP.1) + 18.);
        let card_y = notch_bottom - 4. * (1. - seat);
        let live = lp.streaming && !self.reduced;
        // Its lines are as wide as the Notch will be, so they wait for it to
        // get there instead of being read with their ends cut off.
        let a = a * ((self.surface_size().0 - 396.) / 56.).clamp(0., 1.);
        c.fade(a, || {
            c.inked(p.light, || {
                let jy = card_y + 17.;
                let (body_x, body_w) = (card_x + 16., card_w - 32.);
                let edge = body_x + body_w;
                // Mode and status hold one row while the text scrolls beneath.
                // The row carries no fill: the mode recedes behind the words,
                // and every control keeps to the right edge of the text.
                let caution = self.reviewing && self.numbers_changed && lp.label == "Revision";
                let before = lp.label == "Original";
                let label = if self.reviewing {
                    self.compare_switch(c, jy);
                    match self.review_marks.note(before) {
                        "" => lp.header(),
                        note => note,
                    }
                } else if self.editing {
                    if lp.label == "Edited text" {
                        "Edited text"
                    } else {
                        "Edit instruction"
                    }
                } else {
                    lp.header()
                };
                self.style_choices(c, jy, &lp.style);
                c.fade((1. - self.style_reveal.x * 1.6).max(0.), || {
                    // The head's tile is the one indicator of the state. This
                    // row only names what the text below is.
                    let named = self.reviewing && !self.review_marks.note(before).is_empty();
                    if named {
                        // The colour the words below are marked in.
                        let ink = self.review_ink(c, before);
                        c.fill(body_x, jy - 3.5, 7., 7., 2.2, ink, 1.);
                    }
                    let body_x = body_x + if named { 13. } else { 0. };
                    c.text(label, body_x, jy, 220., 11.5, 1, LIGHT);
                    if let Some((action, left)) = self.strip_action() {
                        let follow = action == Control::FollowUp;
                        if follow {
                            let heat = self.heat(Control::AskHistory);
                            let ink = mix(LIGHT, WHITE, heat);
                            self.chip(c, (left - 88., jy - 11., 82., 22.), heat);
                            c.glyph(Glyph::Clock, left - 79., jy - 7., 14., ink);
                            c.text("History", left - 60., jy, 50., 11., 1, ink);
                        }
                        let name = if follow {
                            "Follow up"
                        } else if lp.style.is_empty() || lp.style == "Clean" {
                            "Default"
                        } else {
                            lp.style.as_str()
                        };
                        let hot = self.heat(action).min(1.);
                        self.chip(c, (left, jy - 11., 110., 22.), hot);
                        let tint = mix(LIGHT, WHITE, hot);
                        c.glyph(
                            if follow { Glyph::Mic } else { Glyph::Pencil },
                            left + 8.,
                            jy - 7.,
                            14.,
                            tint,
                        );
                        c.text_center(name, left + 23., jy, 67., 11.5, 1, tint);
                        if follow {
                            c.glyph(Glyph::Right, left + 89., jy - 6., 12., tint);
                        } else {
                            for dx in [-3., 3.] {
                                c.line(
                                    left + 95. + dx,
                                    jy - 1.5,
                                    left + 95.,
                                    jy + 1.5,
                                    1.4,
                                    tint,
                                    0.95,
                                );
                            }
                        }
                    }
                    if caution {
                        // The one warning on the row keeps a colour of its own.
                        let x = body_x + 10. + c.measure(label, 11.5, 1);
                        let tint = Tone::Fallback.tint(self.hue, c.is_pale());
                        let tint = self.word(c, tint);
                        c.glyph(
                            Glyph::Warning,
                            x,
                            jy - 6.5,
                            14.,
                            if p.contrast { WHITE } else { tint },
                        );
                        c.text("Check numbers", x + 18., jy, 130., 11.5, 1, tint);
                    }
                    if self.hands_free && self.mood == Mood::Listening {
                        let lx = edge - c.measure("Hands-free", 11., 1) - 18.;
                        c.ring(lx + 2., jy - 7., 7., 9., 3.5, self.hue, 1., 1.6);
                        c.fill(lx, jy - 2., 11., 8., 2.5, self.hue, 1.);
                        c.fill(lx + 4.5, jy, 2., 3., 1., INK, 0.8);
                        c.text_right("Hands-free", edge - 80., jy, 80., 11., 1, LIGHT);
                    }
                });
                // One even hairline, the width of the text and the weight of
                // the footer's.
                c.fill(body_x, c.snap(card_y + 33.), body_w, c.px, 0., WHITE, 0.075);
                let rms = if live {
                    (self.level() * 5.).clamp(0., 1.)
                } else {
                    0.
                };
                // Dither style: a low halftone ridge rests on the header rule.
                // It lifts with the voice the caret already follows, holds
                // still otherwise, and steps back under the style picker.
                let ridge = self.dither.clamp(0., 1.)
                    * (0.3 + 0.7 * rms)
                    * (1. - self.style_reveal.x * 1.6).clamp(0., 1.);
                if ridge > 0. {
                    let tint = if caution {
                        Tone::Fallback.tint(self.hue, c.is_pale())
                    } else {
                        self.hue
                    };
                    c.halftone(body_x, card_y + 27., body_w, 6., tint, ridge);
                }
                if rms > 0.001 {
                    for (i, band) in self.filaments.iter().enumerate() {
                        let strength = (band.x - 0.16).clamp(0., 1.) * rms;
                        let x = card_x
                            + 25.
                            + (card_w - 50.) * (i as f32 + 0.15 * (self.phase + i as f32).sin())
                                / 4.;
                        let y = c.snap(card_y + 33.);
                        c.glow(x, y, 43., 4., self.hue, 0.39 * strength);
                        c.glow(x, y, 32., 1.2, WHITE, 0.74 * strength);
                    }
                }
                let base_y = card_y + 41. + STRIP_LEAD / 2.;
                let footer = card_y + card_h - STRIP_FOOTER - hint;
                self.preview_footer(c, body_x, footer, body_w);
                if self.fallback_hint {
                    c.text(
                        "Using Windows Offline. Download Whisper in Settings > Voice.",
                        body_x,
                        card_y + card_h - 12.,
                        body_w,
                        10.5,
                        0,
                        DIM,
                    );
                }
                let committed = lp.text.split_whitespace().count();
                let end = lines.len().saturating_sub(self.transcript_lines);
                let start = self.scroll.unwrap_or(end).min(end);
                if let Some((top, rail, thumb, position, _)) = self.rail() {
                    // A neutral thumb on a faint rail. The accent stays with
                    // the caret and the words still arriving.
                    let x = card_x + card_w - 9.;
                    c.fill(x, top, 3., rail, 1.5, WHITE, 0.09);
                    c.fill(
                        x,
                        top + position,
                        if self.scroll_grab.is_some() { 4. } else { 3. },
                        thumb,
                        1.25,
                        LIGHT,
                        if self.scroll_grab.is_some() {
                            0.95
                        } else {
                            0.6
                        },
                    );
                }
                let marks = self.review_marks.words(before);
                // The first line may be on its way in or out, so the text
                // slides by whole lines and one more than fit is drawn.
                let feed = if settled { start as f32 } else { self.feed.x };
                let first = (feed.max(0.) as usize).min(lines.len());
                let last = (first + self.transcript_lines + 1).min(lines.len());
                let mut index = lines[..first]
                    .iter()
                    .map(|l| l.split_whitespace().count())
                    .sum::<usize>();
                let shown = &lines[first..last];
                let remaining = (1. - self.edit_age / 0.14).clamp(0., 1.).powi(3);
                let sweep = (self.edit_age / 0.28).clamp(0., 1.);
                let arriving = c.hot(self.hue, if p.light { 0.95 } else { 0.22 });
                let arriving = self.word(c, arriving);
                let full = if p.light { 0x18141f } else { WHITE };
                let turn = self.turn * self.turn * (3. - 2. * self.turn);
                let _text = c.clip_scope(
                    body_x - 4.,
                    card_y + 34.,
                    body_w + 8.,
                    (footer - card_y - 34.).max(0.),
                );
                if turn < 1. {
                    c.fade(handover(1. - turn, false), || {
                        for (i, line) in self.faded_lines.iter().enumerate() {
                            let y = base_y + i as f32 * STRIP_LEAD - 7. * turn;
                            c.text(line, body_x, y, body_w + 4., STRIP_TEXT, 0, WHITE)
                        }
                    })
                }
                let space = c.measure(" ", STRIP_TEXT, 0);
                let marked = |i: usize| self.reviewing && marks.get(i) == Some(&true);
                c.fade(handover(turn, true), || {
                    if lines.is_empty() {
                        let hint = "Words appear here as you speak";
                        return c.text(hint, body_x, base_y, body_w, STRIP_TEXT, 0, DIM);
                    }
                    for (i, line) in shown.iter().enumerate() {
                        let mut x = body_x;
                        let slide = (first + i) as f32 - feed;
                        let y = base_y + slide * STRIP_LEAD + 7. * (1. - turn);
                        let mut words = line.split_whitespace();
                        while let Some(word) = words.next() {
                            let w = c.measure(word, STRIP_TEXT, 0);
                            let tentative = index >= committed;
                            let fresh = !self.reduced && index >= self.preview_fresh && !tentative;
                            let rise = if fresh { remaining } else { 0. };
                            let edited = !tentative
                                && !self.reduced
                                && sweep < 1.
                                && self
                                    .preview_edits
                                    .iter()
                                    .any(|&(a, b)| a <= index && index < b);
                            if marked(index) {
                                // Words changed side by side share one mark,
                                // which the first of them draws.
                                if x == body_x || !marked(index - 1) {
                                    let more = words.clone().zip(index + 1..);
                                    let more = more.take_while(|(_, i)| marked(*i));
                                    let w = more.fold(w, |w, (word, _)| {
                                        w + space + c.measure(word, STRIP_TEXT, 0)
                                    });
                                    self.review_mark(c, (x, y, w), before, p.contrast)
                                }
                            } else if edited && !self.reviewing {
                                let opacity = (1. - sweep).sqrt();
                                c.clip(x - 2., y - 10., w + 4., 20., || {
                                    let hue = self.hue;
                                    c.fill(x - 2., y - 9., w + 4., 18., 4., hue, 0.065 * opacity);
                                    let at = x + w * sweep;
                                    c.glow(at, y, w * 0.59, 12., hue, 0.55 * opacity);
                                    c.glow(at, y, 10., 13., WHITE, 0.27 * opacity);
                                })
                            }
                            // A word arrives in the accent and settles into
                            // full ink once it is certain.
                            let ink = if tentative {
                                arriving
                            } else if fresh && sweep < 1. {
                                mix(arriving, full, sweep)
                            } else {
                                WHITE
                            };
                            c.fade(1. - 0.36 * rise, || {
                                c.text(word, x, y + 1.5 * rise, w + 2., STRIP_TEXT, 0, ink)
                            });
                            x += w + space;
                            if word != "…" || self.reviewing {
                                index += 1
                            }
                        }
                        if first + i + 1 == lines.len() && lp.streaming && start == end {
                            let x = match self.caret_to {
                                Some((line, _)) if line == self.caret_line && !settled => {
                                    body_x + self.caret.x
                                }
                                _ => x,
                            }
                            .min(body_x + body_w - 3.);
                            let pulse = if live {
                                0.62 + 0.16 * (self.phase * 0.6).cos() + 0.22 * rms
                            } else {
                                1.
                            };
                            c.glow(x + 1., y, 6. + rms * 3., 12., self.hue, 0.5 * pulse);
                            c.fill(x, y - 8.5, 2., 17., 1., self.hue, pulse);
                            c.fill(x + 0.5, y - 7., 1., 12., 0.5, WHITE, 0.65 * pulse);
                        }
                    }
                })
            })
        })
    }
    /// Rose for what an edit takes away, mint for what it puts in. Both
    /// deepen on a pale sheet.
    fn review_ink(&self, c: &Canvas, removed: bool) -> u32 {
        match (removed, c.is_pale()) {
            (true, false) => 0xff8f9c,
            (true, true) => 0xa81e3a,
            (false, false) => 0x74e0ae,
            (false, true) => 0x0c6b43,
        }
    }
    /// The mark on changed words, `w` wide from `x` about `y`: a line through
    /// what goes, a line under what comes. The line says which without its
    /// colour. The Dither style prints it in points.
    fn review_mark(&self, c: &Canvas, (x, y, w): (f32, f32, f32), removed: bool, firm: bool) {
        let ink = self.review_ink(c, removed);
        c.fill(x - 2., y - 9., w + 4., 18., 3.5, ink, 0.15);
        let line = c.snap(if removed { y + 1. } else { y + 8. });
        let ink = if firm { WHITE } else { ink };
        if self.dither > 0. {
            let mut points = [(0., 0.); 150];
            let count = ((w / 3.) as usize + 1).min(points.len());
            for (n, point) in points[..count].iter_mut().enumerate() {
                *point = (c.snap(x + 3. * n as f32), line)
            }
            return c.dots(&points[..count], 0.85, ink, 1.);
        }
        c.fill(
            x,
            line - 0.6,
            w,
            1.3,
            0.6,
            ink,
            if removed { 0.85 } else { 1. },
        )
    }
    /// Both sides of a review in one switch. The thumb slides to the side
    /// the text below shows.
    fn compare_switch(&self, c: &Canvas, y: f32) {
        let (x, w) = COMPARE;
        let heat = self.heat(Control::EditCompare).min(1.);
        self.chip(c, (x, y - 11., w, 22.), heat * 0.5);
        let (at, half) = (self.compare.x.clamp(0., 1.), w / 2.);
        let r = (c.pill(22.) - 2.).max(0.);
        let left = x + 2. + half * at;
        c.fill(left, y - 9., half - 4., 18., r, WHITE, 0.15 + 0.05 * heat);
        c.ring(left, y - 9., half - 4., 18., r, WHITE, 0.14, c.px);
        for (label, x, lit) in [("Before", x, 1. - at), ("After", x + half, at)] {
            c.text_center(label, x, y, half, 11.5, 1, mix(LIGHT, WHITE, lit))
        }
    }
    /// Everything drawn on the notch's surface.
    #[allow(clippy::too_many_arguments)]
    fn inside(
        &self,
        c: &Canvas,
        body: &Shape,
        w: f32,
        h: f32,
        top: f32,
        skin: Palette,
        skip_rest_ear_emblem: bool,
    ) {
        let peek = self.peek_alpha.x;
        if peek > 0. {
            let swell = 0.82 + 0.18 * self.breath.sin();
            c.solid(body, WHITE, 0.29 * peek, c.px);
            c.glow(
                250.,
                top + 8.,
                w * 0.54,
                21.,
                self.hue,
                (0.08 * peek * swell * self.tint).min(0.32),
            );
        }
        let mut drawn = [false; 4];
        let resting = self.rest_size();
        for &(state, ..) in &self.layers {
            // One pass per state. Moods and tabs blend inside it, which keeps
            // shared buttons, the waveform and the tab bar at full contrast.
            if std::mem::replace(&mut drawn[state as usize], true) {
                continue;
            }
            let weight: f32 = self
                .layers
                .iter()
                .filter(|l| l.0 == state)
                .map(|l| l.3)
                .sum();
            let (mut sw, sh) = state.size();
            if state == State::Rest && self.readout.width() > 0. {
                sw = self.readout.width() + 36. + 64. * self.ear_reveal.x;
            }
            let weight = weight.min(1.);
            // Both are on their way up: what leaves goes off the top, what
            // arrives comes into place.
            let arriving = state == self.state;
            let a = handover(weight, arriving);
            let rise = if arriving { 7. } else { -5. } * (1. - a);
            // The Notch opens over its contents more than it scales them:
            // they stand near their own size and its body cuts them off.
            let fit = (w / sw).min(h / sh).min(1.);
            let scale = if state == State::Rest {
                fit
            } else {
                0.86 + 0.14 * fit
            };
            let room = match state {
                State::Rest => h.min(resting.1),
                // A sheet comes down with its head already in place.
                State::Expanded => sh * scale,
                _ => h,
            };
            let y = top + (room - sh * scale) * 0.5 + rise;
            let foot = (self.surface_size().1 - 1.).max(0.);
            // The resting line comes in where the Hub has its tabs, so on the
            // way there the tabs go first.
            let head = if state == State::Expanded && self.state == State::Rest {
                46. * (5. * (1. - a)).min(1.)
            } else {
                0.
            };
            let _body = (scale < 1. || a < 1.)
                .then(|| c.clip_scope(250. - w / 2. + 1., top + head, w - 2., foot - head));
            c.fade(a, || {
                c.local(250. * (1. - scale), y, scale, || {
                    // Resample the stationary hub as one layer during the size
                    // morph. Switch back to live controls as soon as it settles.
                    if state == State::Expanded
                        && self.tab == 0
                        && self.hover.target.is_none()
                        && self.layers.iter().all(|l| l.2 == 0)
                        && (scale < 0.999 || self.content_alpha < 1.)
                    {
                        let mut frame = self.hub_frame.borrow_mut();
                        if frame.is_none() {
                            *frame = c
                                .renderer()
                                .snapshot(500., 266., 1. / c.px, |canvas| {
                                    canvas.inked(skin.light, || {
                                        self.layer(canvas, state, skin, false)
                                    })
                                })
                                .ok()
                                .map(std::sync::Arc::new);
                        }
                        if let Some(img) = frame.as_ref() {
                            // Out of focus until it lands: three faint copies
                            // close together, which draw together as it seats.
                            let soft = 1. - a;
                            if soft > 0.05 && !self.calm {
                                let (dy, ghost) = (2.6 * soft, 0.34 * soft);
                                for (dy, share) in
                                    [(-dy, ghost), (dy, ghost), (0., 1. - 0.4 * soft)]
                                {
                                    c.fade(share, || c.image_arc(img, 0., dy, 500., 266.))
                                }
                            } else {
                                c.image_arc(img, 0., 0., 500., 266.);
                            }
                            return;
                        }
                    }
                    self.layer(c, state, skin, skip_rest_ear_emblem)
                })
            });
        }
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
        let s = 1. - 0.06 * self.press.amount(k);
        c.stretch(x + w / 2., y + h / 2., s, s, || {
            c.wash(x, y, w, h, r, self.heat(k));
            draw()
        })
    }
    /// The seat of a quiet control on the strip: a faint well in a hairline
    /// rim. Both lift under the pointer, and both turn with the ink on a
    /// pale sheet.
    fn chip(&self, c: &Canvas, (x, y, w, h): (f32, f32, f32, f32), heat: f32) {
        let r = c.pill(h);
        c.fill(x, y, w, h, r, WHITE, 0.04 + 0.07 * heat);
        c.ring(x, y, w, h, r, WHITE, 0.1 + 0.08 * heat, c.px)
    }
    /// A key named inside the control it presses: the launcher's key, a size
    /// down.
    fn keycap(&self, c: &Canvas, x: f32, y: f32, w: f32, key: &str) {
        let r = c.pill(18.).min(5.);
        c.fill(x, y, w, 18., r, WHITE, 0.07);
        c.ring(x, y, w, 18., r, WHITE, 0.17, c.px);
        c.text_center(key, x, y + 9., w, 10., 1, LIGHT)
    }
    fn layer(&self, c: &Canvas, state: State, skin: Palette, skip_rest_ear_emblem: bool) {
        match state {
            State::Rest if self.readout.width() > 0. => {
                self.readout.draw(c, self);
                let a = self.ear_reveal.x;
                if a > 0. {
                    let point = 250. - self.readout.width() / 2. - 22. - a * 5.;
                    c.fade(a, || {
                        if let Some(agent) = self.agent_ear() {
                            self.agent_identity(c, agent, point, 22.);
                            if !skip_rest_ear_emblem {
                                self.agent_emblem(c, agent.state, 500. - point - 10., 2., 20.);
                            }
                        } else {
                            c.inked(false, || self.artwork(c, point - 10., 2., 20.));
                            c.mark(
                                Mark::Ears((self.micro && !self.reduced).then_some(self.icon_time)),
                                500. - point - 10.,
                                2.,
                                20.,
                            );
                        }
                    })
                }
            }
            State::Rest if self.ear_reveal.x > 0. => {
                let a = self.ear_reveal.x;
                let point = 250. - 40. - 29. * a;
                c.fade(a, || {
                    if let Some(s) = self.agent_ear() {
                        self.agent_identity(c, s, point, 24.);
                        if !skip_rest_ear_emblem {
                            self.agent_emblem(c, s.state, 500. - point - 11., 1., 22.);
                        }
                    } else {
                        c.inked(false, || self.artwork(c, point - 11., 1., 22.));
                        c.mark(
                            Mark::Ears((self.micro && !self.reduced).then_some(self.icon_time)),
                            500. - point - 11.,
                            1.,
                            22.,
                        );
                    }
                    c.inked(false, || {
                        c.dot(250., 12., 4.8, 0x666281, 0.52);
                        c.dot(250., 12., 4., 0x06060b, 1.);
                        c.dot(249., 10.5, 1.4, 0x53516d, 1.);
                    })
                })
            }
            State::Rest => {
                // A small grip that brightens and widens under the pointer.
                let k = self.peek_alpha.x;
                let half = 7. + 4. * k;
                c.glow(250., 7., 48., 13., LIGHT, 0.055 + 0.05 * k);
                c.fill(
                    250. - half,
                    14.5,
                    half * 2.,
                    2.5,
                    1.25,
                    WHITE,
                    0.14 + 0.5 * k,
                )
            }
            State::Glance if self.notice.is_some() => {
                let text = self.notice.as_deref().unwrap_or_default();
                // Glyph and text together, centred in the pill. The glyph
                // says how it went: a tick in the accent for done, in amber
                // for a safe fallback, and a rose cross for what failed.
                let tone = Tone::of(text);
                let tint = tone.tint(self.hue, c.is_pale());
                let (title, duration) = match text.strip_prefix("Saved recording ") {
                    Some(time) => ("Saved recording", time),
                    None => (text, ""),
                };
                let badge = if duration.is_empty() {
                    0.
                } else {
                    c.measure(duration, 11., 2) + 20.
                };
                let wide = c.measure(title, 13., 1).min(190. - badge);
                let left = 250. - (wide + badge + 24.) / 2.;
                // It lands with a little spring, and its light settles.
                let pop = self.notice_pop.x;
                let s = 0.72 + 0.28 * pop;
                c.glow(
                    left + 9.,
                    18.,
                    13.,
                    11.,
                    tint,
                    (0.2 * pop.clamp(0., 1.) * self.tint).min(0.5),
                );
                c.stretch(left + 9., 18., s, s, || {
                    c.glyph(
                        if tone == Tone::Trouble {
                            Glyph::Close
                        } else {
                            Glyph::Check
                        },
                        left,
                        9.,
                        18.,
                        tint,
                    )
                });
                c.text(
                    title,
                    left + 24. + 3. * (1. - pop.min(1.)),
                    17.,
                    wide + 2.,
                    13.,
                    1,
                    WHITE,
                );
                if !duration.is_empty() {
                    let x = left + 32. + wide;
                    c.fill(x, 8., badge - 8., 20., 6., WHITE, 0.08);
                    c.text_center(duration, x, 17., badge - 8., 11., 2, LIGHT);
                }
            }
            State::Glance => {
                if self.player.title.is_empty() {
                    c.text_center("No media playing", 139., 17., 222., 13., 1, DIM);
                } else {
                    self.artwork(c, 139., 6., 24.);
                    c.text(&self.player.title, 173., 17., 132., 13., 1, WHITE);
                    if self.playing {
                        bars(c, 316., 18., 9, 4., 17., self.phase)
                    } else {
                        c.glyph(Glyph::Pause, 329., 9., 18., DIM)
                    }
                }
            }
            State::Active => self.active(c),
            State::Expanded => {
                // Bodies first, so the cover's glow sits under the strips.
                for (tab, share) in self.bodies() {
                    let slide = (tab as f32 - self.indicator.x) * 16.;
                    c.fade(share, || c.local(slide, 0., 1., || self.body(c, tab, skin)))
                }
                self.chrome(c, skin)
            }
        }
    }
    fn active(&self, c: &Canvas) {
        if self.recording {
            self.active_recording(c);
            return;
        }
        let t = self.phase / 6.;
        let group = self.layers.iter().filter(|l| l.0 == State::Active);
        let total: f32 = group.clone().map(|l| l.3).sum();
        let thinking = self.share(Mood::Thinking);
        let live = self.animate && !self.reduced;
        let mut face = avatar::Expression::default();
        if live {
            for &(_, mood, _, weight) in group.clone() {
                face.add(mood, weight / total.max(f32::EPSILON));
            }
        } else {
            face = self.mood.into();
        }
        let offset = self.action_offset();
        c.avatar(
            74. - offset,
            6.,
            52.,
            face,
            if live { t * self.avatar_tempo } else { 0.7 },
            if live { self.level() } else { 0.6 },
            self.morph.v,
            self.avatar_hue.unwrap_or(self.hue),
        );
        if self.reviewing {
            let x = 130. - offset;
            // A review waits on a decision, as an agent's request does.
            let lead = if self.signal.enabled {
                c.signal(
                    x,
                    11.,
                    18.,
                    Signal::Attention,
                    self.attention_time(self.icon_time),
                    0.,
                    self.signal,
                );
                23.
            } else {
                0.
            };
            c.text("Review edit", x + lead, 20., 150. - lead, 13., 1, WHITE);
            if self.copy_only {
                // Says why Apply is missing: the result can only be copied.
                let tag = "Copy only";
                let tw = c.measure(tag, 9.5, 1) + 12.;
                let tx = x + lead + c.measure("Review edit", 13., 1) + 8.;
                c.fill(tx, 12.5, tw, 15., 4.5, WHITE, 0.06);
                c.ring(tx, 12.5, tw, 15., 4.5, WHITE, 0.14, c.px);
                c.text_center(tag, tx, 20., tw, 9.5, 1, LIGHT);
            }
            c.text(&self.reply_question, x, 41., 150., 11.5, 0, LIGHT);
            c.fade(self.preview_reveal.x, || {
                for (key, label, left, w) in self.edit_actions() {
                    let primary =
                        key == Control::EditApply || self.copy_only && key == Control::EditCopy;
                    let heat = self.heat(key).min(1.);
                    let r = c.pill(32.);
                    self.button(c, key, (left, 16., w, 32.), r, || {
                        if primary {
                            // The same pearl as the head's primary tile.
                            c.linear(
                                left,
                                16.,
                                w,
                                32.,
                                r,
                                false,
                                &[(0., 0xffffff, 1.), (1., PEARL, 1.)],
                            );
                            c.fill(left, 16., w, 32., r, 0xffffff, heat);
                            return c.text_center(label, left, 32., w, 12., 1, INK);
                        }
                        c.fill(left, 16., w, 32., r, WHITE, 0.06 + heat * 0.08);
                        c.ring(left, 16., w, 32., r, WHITE, 0.1 + heat * 0.1, c.px);
                        if key == Control::EditCancel {
                            // Esc cancels a review from any app.
                            c.text(label, left + 13., 32., w - 50., 12., 1, WHITE);
                            self.keycap(c, left + w - 36., 23., 29., "Esc");
                        } else {
                            c.text_center(label, left, 32., w, 12., 1, WHITE);
                        }
                    });
                }
            });
            return;
        }
        let (left, width) = self.lane_bounds();
        for &(_, m, _, a) in group {
            let label = self.mood_label(m);
            let tile = if self.signal.enabled {
                self.head_signal(m)
            } else {
                None
            };
            c.fade(
                handover(a / total.max(f32::EPSILON), m == self.mood),
                || {
                    // One indicator leads the label and fades with it, on the
                    // left edge the ribbon keeps: the state's tile, or its drawn
                    // mark when the lights are set to classic icons.
                    let y = if m == Mood::Idle { 23. } else { 16. };
                    let lead = if let Some(kind) = tile {
                        self.head_tile(c, kind, left, y - 9.);
                        23.
                    } else if !self.signal.enabled && self.head_mark(c, m, left + 9., y) {
                        23.
                    } else {
                        0.
                    };
                    c.text(label, left + lead, y, 150., 13., 1, WHITE)
                },
            );
        }
        if self.mood == Mood::Idle && self.is_reply() {
            let subtitle = if self.reply_question.is_empty() {
                "Ask Sable"
            } else {
                self.reply_question.as_str()
            };
            // The words the question came in, on the line the lane keeps.
            c.text(subtitle, left, 43., 323. + offset - left, 12., 0, LIGHT);
            c.local(offset, 0., 1., || {
                self.dismiss(c);
                self.primary(c, self.copy_glyph(), self.hue, INK);
            });
            return;
        }
        if self.can_circle() {
            self.circle_chip(c)
        }
        if self.asking && !self.editing {
            let working = thinking + self.share(Mood::Searching);
            c.fade(working, || self.answer_steps(c, left + width))
        }
        // The timer keeps a column of its own, level with the actions. Its
        // digits are all one width, so none of them moves as it counts.
        let seconds = self.elapsed as u32;
        let right = self.timer_right();
        c.text_right(&clock(seconds), right - 64., 32., 64., 12.5, 2, LIGHT);
        c.local(left, 42., 1., || {
            // With the status lights on, text being finished runs a lane of
            // the same lights in the ribbon's place. Otherwise a comet
            // crosses the ribbon. Both keep to the lane.
            let lights = if self.mood == Mood::Thinking && self.signal.enabled {
                thinking
            } else {
                0.
            };
            c.fade(1. - lights, || {
                c.visualizer(
                    self.voice,
                    &avatar::Voice {
                        t,
                        level: self.level().powf(0.72),
                        hue: self.hue,
                        width,
                        bands: &self.ribbon(),
                        peaks: &self.peaks,
                        crest: self.lane.crest,
                        rings: &self.lane.rings,
                    },
                )
            });
            if lights > 0. {
                c.fade(lights, || {
                    c.led_lane(width, self.signal_time(t), self.hue, self.signal)
                })
            } else if self.mood == Mood::Thinking {
                c.clip(0., -9., width, 18., || {
                    c.horizon(t, self.mood, self.hue, width)
                })
            } else if self.mood == Mood::Searching {
                c.horizon(t, self.mood, self.hue, width)
            }
        });
        c.local(offset, 0., 1., || {
            let show = self.actions.x;
            if self.is_reply() {
                self.dismiss(c);
                return self.primary(c, self.copy_glyph(), self.hue, INK);
            }
            // Read aloud, an answer can only be stopped. The `×` stands
            // where the primary would.
            c.fade(self.share(Mood::Speaking) * (1. - show), || {
                c.local(51., 0., 1., || self.dismiss(c))
            });
            c.fade(show, || {
                c.stretch(378., 32., 0.75 + 0.25 * show, 0.75 + 0.25 * show, || {
                    self.dismiss(c);
                    self.primary(c, Glyph::Check, self.hue, INK)
                })
            });
        })
    }
    /// The copy action says when it has been done.
    fn copy_glyph(&self) -> Glyph {
        if self.answer_status == "Answer copied" {
            Glyph::Check
        } else {
            Glyph::Copy
        }
    }
    /// Circle something on screen for Sable to look at. A chip of its icon
    /// alone, which gains its name where the head has room.
    fn circle_chip(&self, c: &Canvas) {
        let heat = self.heat(Control::CircleReference).clamp(0., 1.);
        let bounds @ (x, y, w, h) = self.circle_bounds();
        self.chip(c, bounds, heat);
        if self.signal.enabled {
            // The same lights as the state tile: a loop being drawn. It
            // moves under the pointer and holds still otherwise, so only
            // the state beside it animates on its own.
            let time = self.signal_time(self.icon_time).filter(|_| heat > 0.02);
            c.loop_tile(x + 5., y + 2., 16., time, self.hue, self.signal);
        } else {
            // Classic icons: the lasso from the same set as every glyph.
            let ink = mix(self.hue, WHITE, heat * 0.5);
            c.glyph(Glyph::Lasso, x + 5., y + 2., 16., ink);
        }
        let named = ((w - 56.) / 20.).clamp(0., 1.);
        c.fade(named, || {
            let ink = mix(LIGHT, WHITE, heat);
            c.text("Circle", x + 27., y + h / 2., 46., 11.5, 1, ink)
        })
    }
    /// How far an answer has come, on the label's line and ending at `right`:
    /// the question, a search once there is one, and the answer. Every mark
    /// stands for something that has happened or is happening now.
    fn answer_steps(&self, c: &Canvas, right: f32) {
        let now = if self.mood == Mood::Searching { 1 } else { 2 };
        let steps = [
            ("Question", true),
            ("Search", self.searched),
            ("Answer", true),
        ];
        let steps = || steps.iter().enumerate().filter(|s| s.1 .1);
        let wide: f32 = steps().map(|(_, s)| c.measure(s.0, 10.5, 1) + 34.).sum();
        // In the narrow head the marks stand alone.
        let named = wide - 20. <= right - self.lane_bounds().0 - 128.;
        let width = if named {
            wide - 20.
        } else {
            steps().count() as f32 * 24. - 14.
        };
        let mut x = right - width;
        for (n, (label, _)) in steps() {
            let (done, current) = (n < now, n == now);
            if done {
                c.glyph(Glyph::Check, x, 11., 10., self.hue)
            } else {
                let beat = if self.reduced || !current {
                    0.5
                } else {
                    0.5 + 0.5 * (self.phase * 0.9).sin()
                };
                let ink = if current { self.hue } else { DIM };
                c.glow(
                    x + 5.,
                    16.,
                    8.,
                    8.,
                    ink,
                    if current { 0.35 * beat } else { 0. },
                );
                c.dot(
                    x + 5.,
                    16.,
                    if current { 2.4 + 0.6 * beat } else { 1.8 },
                    ink,
                    1.,
                );
            }
            x += 10.;
            if named {
                let w = c.measure(label, 10.5, 1);
                let ink = if current { WHITE } else { DIM };
                c.text(label, x + 4., 16., w + 2., 10.5, 1, ink);
                x += w + 4.
            }
            if n < 2 {
                let (gap, ink) = if done { (0.6, self.hue) } else { (0.2, WHITE) };
                let (l, w) = if named { (6., 8.) } else { (3., 8.) };
                c.fill(x + l, c.snap(16.), w, c.px.max(1.), 0., ink, gap);
                x += if named { 20. } else { 14. }
            }
        }
    }
    /// The quiet `×` beside the primary: its tile lifts and its rim
    /// brightens under the pointer, and it dips while held.
    fn dismiss(&self, c: &Canvas) {
        let hot = self.hover.amount(Control::Close);
        let r = c.pill(34.);
        self.button(c, Control::Close, (335., 15., 34., 34.), r, || {
            c.fill(335., 15., 34., 34., r, WHITE, 0.08);
            c.ring(335., 15., 34., 34., r, WHITE, 0.07 + 0.11 * hot, c.px);
            c.ring(335., 15., 34., 34., r, WHITE, 0.12 * hot, 1.);
            c.glyph(Glyph::Close, 343., 23., 18., mix(LIGHT, WHITE, hot))
        })
    }
    /// The pearl primary of the Active notch: `glyph` in `ink`, which turns
    /// to `lit` under the pointer, on a tile that glows in `glow` and gives
    /// a little when it is pressed.
    fn primary(&self, c: &Canvas, glyph: Glyph, glow: u32, lit: u32) {
        let hot = self.hover.amount(Control::Accept);
        let held = self.press.amount(Control::Accept);
        let s = 1. + 0.045 * hot - 0.095 * held;
        c.stretch(403., 32., s, s, || {
            c.glow(
                403.,
                34.,
                27.,
                24.,
                glow,
                (0.32 * hot * self.tint).min(0.75),
            );
            // It stands a little proud of the notch until it is pressed in.
            let r = c.pill(34.);
            c.fill(386., 16.5, 34., 34., r, 0, 0.3 * (1. - held));
            c.linear(
                386.,
                15.,
                34.,
                34.,
                r,
                false,
                &[(0., 0xffffff, 1.), (1., PEARL, 1.)],
            );
            c.fill(386., 15., 34., 34., r, 0xffffff, hot);
            c.fill(386., 15., 34., 34., r, 0x8a8a96, 0.22 * held);
            c.glyph(glyph, 393., 22., 20., mix(INK, lit, hot.max(held)))
        })
    }
    /// The lens keeps its own black glass and metal even on a pale Notch.
    fn recording_lens(&self, c: &Canvas) {
        c.mark(
            Mark::Recording {
                elapsed: self.elapsed,
                live: self.micro && !self.reduced && !self.recording_saving,
            },
            -22.,
            -22.,
            44.,
        );
    }
    fn active_recording(&self, c: &Canvas) {
        let saving = self.recording_saving;
        c.inked(false, || c.local(98., 32., 1., || self.recording_lens(c)));

        let title = if saving {
            "Saving clip…"
        } else {
            "Recording"
        };
        c.text(title, 130., 22., 130., 13.5, 1, WHITE);
        // The clock keeps its right edge, in digits of one width.
        let seconds = self.elapsed as u32;
        c.text_right(&clock(seconds), 259., 32., 64., 13., 2, WHITE);
        // What it is, and the format it is written in as a tag.
        let what = if saving {
            "Finalizing"
        } else {
            "Screen capture"
        };
        let wide = c.measure(what, 11., 0).min(110.);
        c.text(what, 130., 43., wide + 2., 11., 0, DIM);
        let tag = "H.264 MP4";
        let tw = c.measure(tag, 9., 2) + 11.;
        let tx = 130. + wide + 8.;
        c.fill(tx, 35.5, tw, 15., 4.5, WHITE, 0.06);
        c.ring(tx, 35.5, tw, 15., 4.5, WHITE, 0.14, c.px);
        c.text_center(tag, tx, 43., tw, 9., 2, LIGHT);

        self.dismiss(c);
        self.primary(c, Glyph::Stop, CRIMSON, 0xd3283e)
    }
    /// Tab bar, quick controls and the shelf strip. Shared by every tab.
    fn chrome(&self, c: &Canvas, skin: Palette) {
        let at = self.indicator.x;
        let tabs = TABS;
        // Every tab keeps the same hit area throughout the slide.
        let start = (at as usize).min(TABS.len() - 2);
        let t = (at - start as f32).clamp(0., 1.);
        let from = tabs[start];
        let to = tabs[start + 1];
        let stretch = (self.indicator.v.abs() * 0.95).min(8.);
        let left = from.2 + (to.2 - from.2) * t - stretch / 2.;
        let width = from.3 + (to.3 - from.3) * t + stretch;
        // The plate is one body: the longer it is drawn out on its way, the
        // flatter it gets.
        let tall = 29. - stretch * 0.6;
        let y = 26.5 - tall / 2.;
        c.selection(left, y, width, tall, c.pill(tall), self.hue, skin);
        for (i, (title, icon, x, width)) in tabs.into_iter().enumerate() {
            let k = Control::Tab(i);
            // The label lights up as the plate arrives under it, and a
            // little under the pointer.
            let here = 1. - (at - i as f32).abs().min(1.);
            let hot = self.hover.amount(k);
            c.wash(x, 13., width, 27., c.pill(27.), self.heat(k) * (1. - here));
            let tint = mix(DIM, WHITE, here.max(0.6 * hot));
            let s = 1. - 0.05 * self.press.amount(k);
            c.stretch(x + width / 2., 26.5, s, s, || {
                c.glyph(icon, x + 10., 19., 15., tint);
                c.text(title, x + 31., 26., width - 32., 12., 1, tint)
            })
        }
        let (close, inner) = (c.pill(32.), c.pill(26.));
        self.button(c, Control::Close, (425., 10., 32., 32.), close, || {
            c.fill(428., 13., 26., 26., inner, WHITE, 0.065);
            c.ring(428., 13., 26., 26., inner, WHITE, 0.07, c.px);
            c.glyph(Glyph::Close, 433., 18., 16., DIM)
        });
        c.fill(44., 46., 412., c.px, 0., WHITE, 0.08);
        if self.tab >= 3 {
            return;
        }

        // Two rows of one card: the quick controls, then the shelf with the
        // voice beside it. A hairline parts them, inset as the cells are.
        let card = c.pill(35.).min(14.);
        c.fill(44., 158., 412., 73., card, WHITE, 0.05);
        c.ring(44., 158., 412., 73., card, WHITE, 0.076, c.px);
        c.fill(56., c.snap(196.), 388., c.px, 0., WHITE, 0.08);
        let strip = c.pill(29.).min(11.);
        if self.controls.len() < 3 {
            let x = 44. + 140. * self.controls.len() as f32;
            let w = 456. - x;
            let cell = (x + 3., 161., w - 6., 32.);
            self.button(c, Control::CustomizeStrip, cell, strip, || {
                let label = if self.controls.is_empty() {
                    "Add quick controls"
                } else {
                    "Add control"
                };
                let left = x + (w - c.measure(label, 12., 1) - 21.) * 0.5;
                c.glyph(Glyph::Plus, left, 167., 16., self.hue);
                c.text(label, left + 21., 175., w - 22., 12., 1, LIGHT);
            });
        }
        for (i, (id, label, value)) in self.controls.iter().take(3).enumerate() {
            let x = 44. + 140. * i as f32;
            let quick = Control::Quick(i);
            let slider = matches!(id, 3 | 9) && self.shown(i).is_some();
            if !slider {
                c.wash(x + 3., 161., 126., 32., strip, self.heat(quick));
            }
            if i > 0 {
                c.fill(c.snap(x - 4.), 168., c.px, 16., 0., WHITE, 0.13)
            }
            match (*id, self.shown(i)) {
                (0..=2 | 12, _) if value == "On" || value == "Off" => {
                    c.text(label, x + 11., 175., 81., 12., 1, WHITE);
                    c.switch(
                        x + 88.,
                        166.,
                        self.switches[i].x,
                        self.hover.target == Some(quick),
                        self.pressed == Some(quick),
                        self.hue,
                    )
                }
                (9 | 3, Some(_)) => {
                    let glyph = if *id == 9 { Glyph::Volume } else { Glyph::Sun };
                    self.level_pill(c, i, glyph)
                }
                (9 | 3, None) => {
                    c.widget_icon(
                        if *id == 9 { Glyph::Volume } else { Glyph::Sun },
                        x + 4.,
                        165.,
                        20.,
                        skin,
                        false,
                    );
                    c.text(value, x + 29., 175., 100., 11., 2, WHITE)
                }
                // An action has nothing to report: its glyph and name.
                _ if value.is_empty() => {
                    let wide = c.measure(label, 11.5, 1).min(92.);
                    let left = x + (132. - wide - 22.) / 2.;
                    c.widget_icon(action_glyph(*id), left - 2., 165., 20., skin, false);
                    c.text(label, left + 22., 175., wide + 2., 11.5, 1, WHITE)
                }
                // A device name fills the cell on its own.
                (7 | 8, _) => {
                    c.widget_icon(Glyph::Headphones, x + 6., 165., 20., skin, false);
                    c.text(value, x + 30., 175., 96., 11.5, 1, WHITE)
                }
                _ => {
                    let w = c.measure(value, 11., 2).min(66.);
                    c.text(label, x + 6., 175., 112. - w, 11.5, 1, WHITE);
                    c.text_right(value, x + 126. - w, 175., w, 11., 2, LIGHT);
                }
            }
        }
        // A file held over the notch lights the strip as the pointer does.
        let over = if self.dropping { 1. } else { 0. };
        let shelf = self.hover.amount(Control::Shelf).max(over);
        let sw = if self.tab == 0 && !self.engine_label.is_empty() {
            245.
        } else {
            412.
        };
        let cell = (47., 199.5, sw - 6., 29.);
        self.button(c, Control::Shelf, cell, strip, || {
            // The dashes stand for a file on its way: they march in with it
            // and are gone again when it is let go.
            let near = self.drop_bloom.x.clamp(0., 1.).max(over);
            if near > 0. {
                c.fill(47., 199.5, sw - 6., 29., strip, self.hue, 0.12 * near);
                let (w, ink) = (sw - 6., mix(self.hue, WHITE, 0.3));
                c.dashed(47., 199.5, w, 29., strip, ink, 0.75 * near, self.march);
            }
            let ink = mix(LIGHT, WHITE, shelf);
            c.glyph(Glyph::Shelf, 57., 206., 16., ink);
        });
        c.text("File Shelf", 81., 213.5, 130., 12., 1, WHITE);
        if self.tab == 0 && !self.engine_label.is_empty() {
            self.voice_cells(c)
        }
        let hint = if self.dropping {
            "Drop to add"
        } else {
            "Drop files here"
        };
        c.text_right(
            hint,
            44. + sw - 156.,
            213.5,
            144.,
            12.,
            0,
            mix(DIM, WHITE, over),
        )
    }
    /// Where a quick control's level is set: a pill as tall as a finger is
    /// wide, by its left edge. The fill ends where the pointer is.
    fn level_track(i: usize) -> (f32, f32) {
        (50. + 140. * i as f32, 120.)
    }
    /// A level as one body: its own fill carries its icon and its figure,
    /// and each turns to dark ink where the fill lies under it.
    fn level_pill(&self, c: &Canvas, i: usize, glyph: Glyph) {
        let k = Control::Level(i);
        let held = self.press.amount(k);
        let hot = self.hover.amount(k).max(held);
        let v = self.levels[i].x.clamp(0., 1.);
        let (x, w) = Self::level_track(i);
        let h = 22. + 2. * hot;
        let y = 175.5 - h / 2.;
        let r = c.pill(h);
        let edge = w * v;
        // The fill is white on every sheet, as light through a slot is.
        let pale = c.is_pale();
        c.fill(
            x,
            y,
            w,
            h,
            r,
            WHITE,
            if pale { 0.16 } else { 0.1 } + 0.03 * hot,
        );
        c.clip(x, y, edge, h, || {
            c.inked(false, || c.fill(x, y, w, h, r, PEARL, 0.9 + 0.1 * hot))
        });
        c.ring(x, y, w, h, r, WHITE, 0.1 + 0.1 * hot, c.px);
        // The end of the fill lights up while it is moved.
        c.glow(
            x + edge,
            175.5,
            9.,
            h * 0.6,
            self.hue,
            0.5 * hot * self.tint,
        );
        let mut figure = *b"  0%";
        let n = (v * 100.).round() as u32;
        for (at, unit) in [(0, 100), (1, 10), (2, 1)] {
            if n >= unit {
                figure[at] = b'0' + (n / unit % 10) as u8
            }
        }
        let figure = std::str::from_utf8(&figure).unwrap().trim_start();
        let face = |ink: u32| {
            c.glyph(glyph, x + 6.5, 168., 15., ink);
            c.text_right(figure, x + w - 52., 175., 43., 11., 2, ink)
        };
        c.clip(x + edge, y, w - edge, h, || face(WHITE));
        c.clip(x, y, edge, h, || face(if pale { WHITE } else { INK }));
    }
    /// The Shelf: a grid of what was captured or dropped, or with nothing
    /// on it the prompt to drop something.
    fn shelf(&self, c: &Canvas, skin: Palette) {
        if self.shelf.is_empty() {
            let near = self.drop_bloom.x.clamp(0., 1.);
            c.glow(250., 84., 58., 34., self.hue, 0.16 + 0.2 * near);
            let size = 44. + 4. * near;
            let at = (250. - size / 2., 83. - size / 2.);
            c.widget_icon(Glyph::Shelf, at.0, at.1, size, skin, false);
            c.text_center("File Shelf", 44., 124., 412., 15., 1, WHITE);
            let prompt = if self.dropping {
                "Drop to add it to the Shelf"
            } else {
                "Drop files here, or capture a region"
            };
            return c.text_center(prompt, 44., 142., 412., 12., 0, DIM);
        }
        for (i, item) in self.shelf.iter().take(SHELF).enumerate() {
            let (x, cell_y, w, h) = Self::cell(i);
            let k = Control::Item(i);
            let hot = self.hover.amount(k);
            // A cell under the pointer rises a little off the shelf.
            let y = cell_y - 1.5 * hot;
            if hot > 0. {
                c.glow(x + w / 2., cell_y + h - 1., w * 0.44, 6., 0, 0.55 * hot)
            }
            self.button(c, k, (x, y, w, h), 7., || {
                let pictured = item.thumb.is_some();
                match &item.thumb {
                    // A picture keeps its own colours on any sheet, and what
                    // is written over it stays pale.
                    Some(img) => c.inked(false, || {
                        c.rounded_image_arc(img, x, y, w, h, 7., false);
                        // A deep scrim rises from the foot, so the tag has
                        // dark ground under it even on a white page.
                        c.linear(
                            x,
                            y + h * 0.3,
                            w,
                            h * 0.7,
                            7.,
                            false,
                            &[
                                (0., 0, 0.),
                                (0.34, 0x040406, 0.34),
                                (0.68, 0x040406, 0.78),
                                (1., 0x040406, 0.93),
                            ],
                        );
                        c.text(item.tag, x + 9., y + h - 10., w - 18., 9.5, 1, 0xffffff)
                    }),
                    None => {
                        c.fill(x, y, w, h, 7., WHITE, 0.045 + 0.02 * hot);
                        if item.tag != "Clip" {
                            c.widget_icon(item.glyph, x + 5., y + 5., 19., skin, false);
                        }
                        c.text(&item.title, x + 28., y + 15., w - 34., 11., 0, WHITE);
                        // The title leads. Its kind is the quieter line.
                        c.text(
                            item.tag,
                            x + 9.,
                            y + h - 10.,
                            w - 18.,
                            9.5,
                            1,
                            mix(DIM, LIGHT, 0.35 + 0.65 * hot),
                        )
                    }
                }
                if item.tag == "Clip" {
                    let sheen =
                        if let Some((_, t)) = self.clip_started.filter(|(id, _)| *id == item.id) {
                            t
                        } else if self.clip_hover == Some(i) {
                            self.clip_sheen
                        } else {
                            1.
                        };
                    c.mark(
                        Mark::Clip((sheen * std::f32::consts::PI).sin()),
                        x + 7.,
                        y + 6.,
                        16.,
                    );
                    if !item.detail.is_empty() {
                        c.clip_mark(x + w - 5., y + h - 18., &item.detail, 1., sheen)
                    }
                }
                c.ring(
                    x,
                    y,
                    w,
                    h,
                    7.,
                    WHITE,
                    if pictured { 0.16 } else { 0.1 } + 0.24 * hot,
                    c.px,
                );
                // Its upper edge catches the light as it rises.
                c.fade(hot, || c.rim(x + 7., y, w - 14.))
            })
        }
    }
    /// A favourite's picture, `size` wide with its corner at `l`, `top`.
    fn hub_icon(&self, c: &Canvas, tile: &HubTile, l: f32, top: f32, size: f32, skin: Palette) {
        use HubAction::*;
        let plate = |glyph| c.widget_icon(glyph, l, top, size, skin, tile.on == Some(true));
        match &tile.icon {
            HubIcon::Tool(Search) => c.suite(2, l, top, size),
            HubIcon::Tool(Dictate) => c.suite(0, l, top, size),
            HubIcon::Tool(Capture) => c.suite(1, l, top, size),
            HubIcon::Tool(Settings) => c.suite(3, l, top, size),
            HubIcon::Tool(Ask) => c.mark(Mark::Ask(0.72), l, top, size),
            HubIcon::Tool(other) => plate(match other {
                ReadText => Glyph::TextScan,
                Agents => Glyph::Agents,
                Tray => Glyph::Tray,
                _ => Glyph::Lasso,
            }),
            HubIcon::Image(img) => c.image_arc(img, l, top, size, size),
            HubIcon::Glyph(glyph) => plate(*glyph),
        }
    }
    /// Where the compact player's buttons are: previous, play or pause,
    /// next, and the one that opens the full player.
    fn strip_button(i: usize) -> (f32, f32, f32, f32) {
        if i == 3 {
            (420., 59., 32., 32.)
        } else {
            (296. + 38. * i as f32, 59., 32., 32.)
        }
    }
    /// Room for a title in the full player and in the compact one.
    const TITLES: [f32; 2] = [251., 190.];
    /// The cover's own colour, thrown on the Notch around it. Left out in
    /// increased contrast, where nothing is tinted for its looks.
    fn cover_light(&self, c: &Canvas, (x, y): (f32, f32), (rx, ry): (f32, f32)) {
        if let Some(img) = &self.player.art {
            let ink = c.image_accent(img);
            let a = if c.is_pale() { 0.3 } else { 0.42 };
            c.glow(x, y, rx, ry, ink, a);
        }
    }
    /// A track's title. One that fits stands still. A longer one waits, runs
    /// past once and comes round to its start, while the track plays.
    fn title(&self, c: &Canvas, x: f32, y: f32, room: f32, size: f32, wide: f32) {
        const GAP: f32 = 38.;
        const PACE: f32 = 26.;
        const WAIT: f32 = 2.4;
        let title = &self.player.title;
        if wide <= room || self.title_at == 0. {
            return c.text(title, x, y, room, size, 1, WHITE);
        }
        let round = wide + GAP;
        let run = (self.title_at % (WAIT + round / PACE) - WAIT).max(0.) * PACE;
        // It thins out over the last few points at either end, as text that
        // runs on does, instead of being cut through a letter.
        let edge = [(0., 0.25), (4., 0.5), (8., 0.75)];
        let ends = edge.map(|(d, a)| (d, 4., a)).into_iter();
        let ends = ends.chain(edge.map(|(d, a)| (room - 4. - d, 4., a)));
        for (left, w, a) in ends.chain([(12., room - 24., 1.)]) {
            c.clip(x + left, y - size, w, size * 2., || {
                c.fade(a, || {
                    for at in [x - run, x - run + round] {
                        if at < x + left + w && at + wide > x + left {
                            c.text(title, at, y, wide + 6., size, 1, WHITE)
                        }
                    }
                })
            })
        }
    }
    /// The compact player: what plays, how far along it is, and its keys.
    fn player_strip(&self, c: &Canvas) {
        let player = &self.player;
        let p_light = c.is_pale();
        c.fill(44., 53., 412., 44., 12., WHITE, 0.045);
        if let Some(img) = &player.art {
            let (ink, a) = (c.image_accent(img), if p_light { 0.26 } else { 0.4 });
            let light = [(0., ink, 1.), (0.5, ink, 0.4), (1., ink, 0.)];
            c.radial(44., 53., 412., 44., 12., (67., 75.), (190., 60.), &light, a);
        }
        c.ring(44., 53., 412., 44., 12., WHITE, 0.07, c.px);
        self.artwork(c, 49., 57., 36.);
        self.title(c, 95., 68., Self::TITLES[1], 13., self.title_wide.1);
        c.text(&player.artist, 95., 83., 190., 11., 0, DIM);
        if player.duration > 0. {
            c.fill(95., 92., 190., 2., 1., WHITE, 0.13);
            c.linear(
                95.,
                92.,
                (190. * self.progress.clamp(0., 1.)).max(2.),
                2.,
                1.,
                true,
                &[(0., self.hue, 1.), (1., WHITE, 1.)],
            );
        }
        for (i, (glyph, inset, size)) in [
            (Glyph::Prev, 7., 18.),
            (
                if self.playing {
                    Glyph::Pause
                } else {
                    Glyph::Play
                },
                5.,
                22.,
            ),
            (Glyph::Next, 7., 18.),
        ]
        .into_iter()
        .enumerate()
        {
            if !player.buttons[i] {
                continue;
            }
            let bounds @ (x, y, _, _) = Self::strip_button(i);
            self.button(c, Control::Media(i), bounds, 8., || {
                c.glyph(glyph, x + inset, y + inset, size, WHITE)
            })
        }
        let bounds @ (x, y, _, _) = Self::strip_button(3);
        self.button(c, Control::SwitchHub, bounds, c.pill(32.), || {
            c.glyph(Glyph::External, x + 8., y + 8., 16., LIGHT)
        })
    }
    fn shortcuts(&self, c: &Canvas, skin: Palette) {
        if self.strip_visible() {
            self.player_strip(c)
        }
        let small = self.small_tiles();
        let favourites = self.favourites();
        for (i, tile) in self.hub.iter().take(favourites).enumerate() {
            let bounds @ (x, y, w, _) = self.shortcut_bounds(i);
            let k = Control::HubShortcut(i);
            self.button(c, k, bounds, if small { 12. } else { c.pill(38.) }, || {
                let mid = x + w * 0.5;
                let lift = if self.micro && !self.reduced && self.fades {
                    self.hover.amount(k) * if self.calm { 0.6 } else { 1.2 }
                } else {
                    0.
                };
                let (size, dy) = if small { (26., 4.) } else { (44., 11.) };
                // Lifted, it throws its light on the tile under it.
                let near = self.hover.amount(k) * self.tint;
                c.glow(mid, y + dy + size, size * 0.8, 7., self.hue, 0.3 * near);
                self.hub_icon(
                    c,
                    tile,
                    mid - size / 2. - lift,
                    y + dy - 1.4 * lift,
                    size + lift * 2.,
                    skin,
                );
                if small {
                    c.text_center(&tile.label, x + 1., y + 39., w - 2., 10.5, 1, WHITE)
                } else {
                    c.text_center(&tile.label, x, y + 73., w, 12.5, 1, WHITE)
                }
            })
        }
        if self.player_tile() {
            let bounds @ (x, y, w, _) = self.shortcut_bounds(favourites);
            self.button(
                c,
                Control::SwitchHub,
                bounds,
                if small { 12. } else { c.pill(38.) },
                || {
                    if small {
                        self.artwork(c, x + w / 2. - 13., y + 4., 26.);
                        c.text_center("Player", x + 1., y + 39., w - 2., 10.5, 1, WHITE)
                    } else {
                        self.artwork(c, x + w / 2. - 21., y + 12., 42.);
                        c.text_center("Player", x, y + 73., w, 12.5, 1, WHITE)
                    }
                },
            );
        }
    }
    fn body(&self, c: &Canvas, tab: usize, skin: Palette) {
        if tab == 4 {
            return self.tray_rows(c);
        }
        if tab == 3 {
            return self.agent_rows(c);
        }
        if tab == 0 {
            let player = &self.player;
            if self.shortcuts_visible() {
                return self.shortcuts(c, skin);
            }
            self.button(
                c,
                Control::SwitchHub,
                (419., 52., 36., 36.),
                c.pill(32.),
                || {
                    c.glyph(Glyph::Hub, 428., 61., 18., LIGHT);
                },
            );
            // The cover stands off the Notch: its light behind it, a shadow
            // under it and a lit upper edge.
            self.cover_light(c, (94., 104.), (210., 84.));
            c.shadow(46., 53., 96., 96., 15., 8.);
            self.artwork(c, 46., 53., 96.);
            c.ring(46., 53., 96., 96., 15., WHITE, 0.16, c.px);
            c.rim(61., 53., 66.);
            self.title(c, 161., 65., Self::TITLES[0], 17., self.title_wide.0);
            c.text(&player.artist, 161., 85., 227., 13., 0, DIM);
            if self.playing {
                bars(c, 392., 84., 5, 4., 13., self.phase);
            }
            if player.duration > 0. {
                // The scrub bar thickens under the pointer and its knob swells
                // again while it is held.
                let held = self.press.amount(Control::Scrub);
                let hot = self.hover.amount(Control::Scrub).max(held);
                let thick = 4. + 4. * hot;
                let (x, y) = (161. + 292. * self.progress.clamp(0., 1.), 106. - thick / 2.);
                c.fill(161., y, 292., thick, thick / 2., WHITE, 0.15);
                c.linear(
                    161.,
                    y,
                    (x - 161.).max(thick),
                    thick,
                    thick / 2.,
                    true,
                    &[(0., self.hue, 1.), (1., WHITE, 1.)],
                );
                if player.seek {
                    c.glow(x, 106., 14. + 5. * hot, 11. + 4. * hot, LIGHT, 0.73);
                    c.dot(x, 106., 3.4 + 3. * hot + 1.3 * held, WHITE, 1.);
                }
                c.text(
                    &clock((self.progress * player.duration) as u32),
                    161.,
                    132.,
                    56.,
                    11.,
                    2,
                    mix(DIM, WHITE, held),
                );
                c.text_right(&clock(player.duration as u32), 397., 132., 56., 11., 2, DIM);
            }
            for (i, (glyph, inset, size)) in [
                (Glyph::Prev, 7., 20.),
                (
                    if self.playing {
                        Glyph::Pause
                    } else {
                        Glyph::Play
                    },
                    4.,
                    26.,
                ),
                (Glyph::Next, 7., 20.),
            ]
            .into_iter()
            .enumerate()
            {
                if !player.buttons[i] {
                    continue;
                }
                let x = 249. + i as f32 * 41.;
                self.button(c, Control::Media(i), (x, 115., 34., 34.), 8., || {
                    c.glyph(glyph, x + inset, 115. + inset, size, WHITE)
                })
            }
        } else if tab == 1 {
            self.shelf(c, skin)
        } else {
            let wide = self.drawer.is_empty();
            for (i, (t, short, icon)) in [
                ("Start dictation", "Dictate", 0),
                ("Open Search", "Search", 2),
                if self.player.title.is_empty() {
                    ("Hub shortcuts", "Shortcuts", 6)
                } else {
                    ("Now playing", "Playing", 6)
                },
            ]
            .into_iter()
            .enumerate()
            {
                let y = 67. + 34. * i as f32;
                let k = Control::Command(i);
                let width = if wide { 412. } else { 132. };
                self.button(c, k, (44., y - 16., width, 32.), 8., || {
                    let heat = if self.micro && !self.reduced {
                        self.hover.amount(k)
                    } else {
                        0.
                    };
                    c.suite_pose(icon, 50., y - 12., 24., heat, self.icon_time, 1.);
                    if !wide {
                        return c.text(short, 85., y, 86., 13., 1, WHITE);
                    }
                    c.text(t, 85., y, width - 70., 14., 1, WHITE);
                    // The chevron leans toward where the row leads.
                    c.glyph(
                        Glyph::Right,
                        width + 15. + 3. * self.hover.amount(k),
                        y - 8.,
                        16.,
                        DIM,
                    )
                })
            }
            for (j, (id, name, value)) in self.drawer.iter().take(DRAWER).enumerate() {
                let (x, y) = Self::tile(j);
                let k = Control::Quick(3 + j);
                self.button(c, k, (x, y, 132., 32.), 8., || {
                    c.fill(x, y + 1., 132., 30., 8., WHITE, 0.045);
                    c.ring(x, y + 1., 132., 30., 8., WHITE, 0.07, c.px);
                    if value.is_empty() {
                        // An action: its glyph and name, nothing to report.
                        c.widget_icon(action_glyph(*id), x + 7., y + 6., 20., skin, false);
                        return c.text(name, x + 31., y + 16., 96., 12., 1, WHITE);
                    }
                    let value = match (*id, value.as_str()) {
                        (12, "On") => "Muted",
                        (12, "Off") => "Live",
                        (_, v) => v,
                    };
                    let width = c.measure(value, 11.5, 1).min(70.);
                    c.text(name, x + 10., y + 16., 116. - width, 12., 1, WHITE);
                    let lit = matches!(value, "On" | "Muted");
                    c.text_right(
                        value,
                        x + 122. - width - 2.,
                        y + 16.,
                        width + 2.,
                        11.5,
                        1,
                        if lit { self.word(c, self.hue) } else { LIGHT },
                    )
                })
            }
        }
    }
}
/// The glyph of a control that acts and reports nothing.
fn action_glyph(id: usize) -> Glyph {
    match id {
        13 => Glyph::Play,
        14 => Glyph::Lock,
        15 => Glyph::DisplayOff,
        _ => Glyph::Sliders,
    }
}
/// The strength of one side of a change that is `share` its own. What leaves
/// clears the way ahead of what arrives, so two lines of text are never read
/// through each other, and the two never fade out together.
fn handover(share: f32, arriving: bool) -> f32 {
    let q = if arriving {
        (share - 0.1) / 0.72
    } else {
        (share - 0.5) / 0.5
    }
    .clamp(0., 1.);
    q * q * (3. - 2. * q)
}
#[test]
fn something_is_always_in_view_through_a_change() {
    assert_eq!((handover(1., true), handover(1., false)), (1., 1.));
    assert_eq!((handover(0., true), handover(0., false)), (0., 0.));
    for n in 0..=100 {
        let q = n as f32 / 100.;
        assert!(handover(q, true).max(handover(1. - q, false)) > 0.25, "{q}");
    }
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

#[test]
fn ribbon_retains_loud_consonants_across_gain_settings() {
    for gain in [0.6, 1., 1.15, 2.] {
        let bar = |v| ribbon_level(mic_response(v, gain), 0.35);
        assert!(bar(0.55) < bar(0.72) && bar(0.72) < bar(0.92) && bar(0.92) < bar(1.));
        assert!(bar(1.) <= 1.);
        assert_eq!(ribbon_level(mic_response(0., gain), 0.), 0.);
    }
}

fn bars(c: &Canvas, x: f32, y: f32, count: usize, step: f32, h: f32, phase: f32) {
    let rects: [_; 9] = std::array::from_fn(|i| {
        let t = i as f32;
        let a = (t * 0.22 + phase).sin().abs() * (t * 0.58 - phase).cos().abs();
        let height = 3. + (h - 3.) * a.sqrt();
        (x + t * step, y - height / 2., 2.5, height)
    });
    c.bars(
        &rects[..count],
        1.25,
        (x, y - h / 2.),
        (x, y + h / 2.),
        &[(0., PEARL, 1.), (0.48, LIGHT, 1.), (1., DIM, 1.)],
        1.,
    )
}
#[cfg(test)]
fn sample_player() -> Player {
    Player {
        title: "Track".into(),
        duration: 100.,
        position: 20.,
        rate: 1.,
        at: None,
        seek: true,
        buttons: [true; 3],
        ..Default::default()
    }
}
#[test]
fn favourites_stand_in_one_row_two_rows_or_under_the_player() {
    let mut i = Island {
        state: State::Expanded,
        ..Default::default()
    };
    i.update(1., true);
    // Four tall tiles stand where they always did.
    assert_eq!(i.shortcut_bounds(0), (44., 55., 100., 95.));
    // Three are centred, never stretched.
    i.hub.truncate(3);
    assert_eq!(i.shortcut_bounds(0).0, 96.);
    // Eight make two rows of four small ones.
    i.hub = HubAction::ALL
        .iter()
        .take(FAVOURITES)
        .map(|a| HubTile::tool(*a))
        .collect();
    assert_eq!(i.shortcut_bounds(0), (44., 54., 100., 46.));
    assert_eq!(i.shortcut_bounds(4), (44., 103., 100., 46.));
    assert_eq!(i.control(60., 70.), Some(Control::HubShortcut(0)));
    assert_eq!(i.control(60., 120.), Some(Control::HubShortcut(4)));
    assert_eq!(i.control(440., 120.), Some(Control::HubShortcut(7)));
    // A ninth is never shown, however many the host hands over.
    i.hub.push(HubTile::tool(HubAction::Agents));
    assert_eq!(i.tile_count(), FAVOURITES);
    i.hub.pop();
    // Where the two take turns, the Player tile joins them as a ninth and
    // every tile stays inside the body, above the quick controls.
    i.prefer_shortcuts = true;
    i.set_player(sample_player());
    assert_eq!(i.tile_count(), FAVOURITES + 1);
    for slot in 0..i.tile_count() {
        let (x, y, w, h) = i.shortcut_bounds(slot);
        assert!(
            x >= 44. && x + w <= 460. && y >= 52. && y + h <= 152.,
            "{slot}"
        );
    }
    assert_eq!(i.control(370., 125.), Some(Control::SwitchHub));
    assert_eq!(i.control(100., 125.), Some(Control::HubShortcut(5)));
    // Beside the favourites, the player is a strip with its own keys and
    // the favourites one row under it.
    i.beside = true;
    assert!(i.strip_visible() && i.shortcuts_visible());
    assert_eq!(i.control(350., 75.), Some(Control::Media(1)));
    assert_eq!(i.control(436., 75.), Some(Control::SwitchHub));
    assert_eq!(i.control(60., 125.), Some(Control::HubShortcut(0)));
    assert_eq!(i.control(440., 125.), Some(Control::HubShortcut(7)));
    for slot in 0..i.tile_count() {
        let (x, y, w, h) = i.shortcut_bounds(slot);
        assert!(
            x >= 44. && x + w <= 460. && y >= 100. && y + h <= 152.,
            "{slot}"
        );
    }
    // Its last key opens the full player, whose own key comes back.
    i.alternate_hub = true;
    assert!(!i.strip_visible() && !i.shortcuts_visible());
    assert_eq!(i.control(438., 70.), Some(Control::SwitchHub));
    assert_eq!(i.control(262., 130.), Some(Control::Media(0)));
    // Nothing playing: the favourites alone, whatever was showing.
    i.set_player(Player::default());
    assert!(i.shortcuts_visible() && !i.strip_visible() && !i.alternate_hub);
}
#[test]
fn strip_actions_follow_recording_and_completed_answer() {
    let mut i = Island {
        state: State::Active,
        mood: Mood::Listening,
        hands_free: true,
        live_preview: Some(LivePreview {
            label: "Live dictation".into(),
            streaming: true,
            ..Default::default()
        }),
        ..Default::default()
    };
    i.update(1., true);
    let y = i.size.1.x + 17. + GAP * i.float.x;
    assert_eq!(i.control(300., y), Some(Control::VoiceStyle));
    i.hands_free = false;
    assert_eq!(i.control(419., y), Some(Control::VoiceStyle));
    i.style_open = true;
    i.update(0.06, false);
    assert!((0. ..1.).contains(&i.style_reveal.x));
    i.update(1., true);
    assert_eq!(i.style_reveal.x, 1.);
    for (style, x, w) in Island::style_cells() {
        assert_eq!(i.control(x + w * 0.5, y), Some(Control::ChooseStyle(style)));
    }
    i.editing = true;
    i.update(1., true);
    assert!(!i.style_open);
    assert_eq!(i.strip_action(), None);
    i.editing = false;
    i.mood = Mood::Idle;
    i.live_preview = Some(LivePreview {
        label: "Assistant reply".into(),
        text: "A short answer".into(),
        ..Default::default()
    });
    assert_eq!(i.strip_action(), None);
    i.reply_question = "How?".into();
    i.update(1., true);
    assert_eq!(i.control(419., y), Some(Control::FollowUp));
    assert_eq!(i.control(300., y), Some(Control::AskHistory));
}
#[test]
fn player_tracks_real_time_and_disappears_on_session_end() {
    let mut i = Island {
        state: State::Expanded,
        ..Default::default()
    };
    i.update(1., true);
    assert_eq!(i.control(307., 135.), Some(Control::HubShortcut(2)));
    assert_eq!(i.control(200., 105.), Some(Control::HubShortcut(1)));
    let player = sample_player();
    assert_eq!(player.fraction(5.), 0.25);
    assert_eq!(player.fraction(90.), 1.);
    i.set_player(player);
    assert!(i.playing);
    assert_eq!(i.control(438., 70.), Some(Control::SwitchHub));
    i.alternate_hub = true;
    assert_eq!(i.control(408., 100.), Some(Control::SwitchHub));
    assert_eq!(i.control(200., 105.), Some(Control::HubShortcut(1)));
    i.set_player(Player::default());
    assert!(!i.playing && i.progress == 0.);
    assert!(!i.alternate_hub && i.shortcuts_visible());
}
#[test]
fn shoulders() {
    let i = Island::default();
    assert!(i.hit(309., 1.));
    assert!(!i.hit(309., 11.));
    assert!(!i.hit(305., 23.));
}
#[test]
fn controls_follow_state() {
    use Control::*;
    let mut island = Island {
        state: State::Expanded,
        controls: vec![Default::default(); 3],
        player: sample_player(),
        ..Default::default()
    };
    island.update(1., true);
    for (x, y, k) in [
        (60., 26., Tab(0)),
        (215., 26., Tab(2)),
        (441., 26., Close),
        (267., 130., Media(0)),
        (307., 135., Media(1)),
        (349., 135., Media(2)),
        (120., 173., Quick(0)),
        (232., 173., Quick(1)),
        (360., 173., Quick(2)),
    ] {
        assert_eq!(island.control(x, y), Some(k))
    }
    island.set_player(Player::default());
    assert!(!island.playing);
    island.tab = 1;
    assert_eq!(island.control(307., 135.), None);
    island.state = State::Active;
    island.update(1., true);
    assert_eq!(island.control(351., 32.), Some(Close));
    assert_eq!(island.control(403., 32.), Some(Accept))
}

#[test]
fn uninterrupted_morph_and_peek() {
    let mut island = Island::default();
    island.hover.target = Some(Control::Expand);
    for _ in 0..120 {
        island.update(0.01, false);
    }
    assert!((island.size.0.x - 124.).abs() < 0.01);
    for state in [State::Expanded, State::Active, State::Rest, State::Glance] {
        island.state = state;
        for _ in 0..10 {
            island.update(0.01, false);
            assert!((island.layers.iter().map(|l| l.3).sum::<f32>() - 1.).abs() < 0.001);
            assert!(island.layers.iter().any(|l| l.3 > 0.2));
        }
    }
}
#[test]
fn acoustic_envelope() {
    let mut i = Island {
        state: State::Active,
        energy: Some(0.),
        ..Default::default()
    };
    i.update(1., true);
    assert!(i.bands.iter().all(|b| *b < 0.06));
    i.energy = Some(1.);
    i.update(0.01, false);
    assert!(i.bands.iter().all(|b| *b < 0.25));
    for _ in 0..25 {
        i.update(0.01, false);
    }
    assert!(i.bands.iter().any(|b| *b > 0.5));
    i.energy = Some(0.);
    i.update(0.01, false);
    assert!(i.bands.iter().any(|b| *b > 0.44));
    for _ in 0..150 {
        i.update(0.01, false);
    }
    assert!(i.bands.iter().all(|b| *b < 0.06));
}
#[test]
fn state_tiles_follow_the_real_state_and_hold_still_when_asked() {
    let mut i = Island::default();
    assert!(!i.signal.enabled && i.dither == 0.);
    assert!(matches!(
        i.head_signal(Mood::Listening),
        Some(Signal::Listening)
    ));
    assert!(matches!(
        i.head_signal(Mood::Speaking),
        Some(Signal::Speaking)
    ));
    assert!(matches!(
        i.head_signal(Mood::Searching),
        Some(Signal::Searching)
    ));
    i.transcribing = Some(VoiceMode::Cloud);
    assert_eq!(i.head_signal(Mood::Thinking), Some(Signal::Uploading));
    i.transcribing = Some(VoiceMode::Local);
    assert_eq!(i.head_signal(Mood::Thinking), Some(Signal::Syncing));
    i.transcribing = None;
    // Dictated text being finished is written, not thought about.
    assert!(matches!(
        i.head_signal(Mood::Thinking),
        Some(Signal::Writing)
    ));
    i.asking = true;
    assert!(matches!(
        i.head_signal(Mood::Thinking),
        Some(Signal::Thinking)
    ));
    i.editing = true;
    assert!(matches!(
        i.head_signal(Mood::Thinking),
        Some(Signal::Writing)
    ));
    // Standing ready is not a status.
    assert!(i.head_signal(Mood::Idle).is_none());
    i.live_preview = Some(LivePreview {
        label: "Assistant reply".into(),
        ..Default::default()
    });
    assert!(matches!(i.head_signal(Mood::Idle), Some(Signal::Done)));

    i.signal.animated = true;
    assert_eq!(i.signal_time(2.), Some(2.));
    assert_eq!(i.attention_time(2.), Some(2.));
    i.agents.style = AgentAttentionStyle::Quiet;
    assert_eq!(i.signal_time(2.), Some(2.));
    assert_eq!(i.attention_time(2.), None);
    i.reduced = true;
    assert_eq!(i.signal_time(2.), None);
    i.reduced = false;
    i.micro = false;
    assert_eq!(i.signal_time(2.), None);
    i.micro = true;
    i.signal.animated = false;
    assert_eq!(i.signal_time(2.), None);
}
#[cfg(test)]
mod tests {
    use super::*;
    use NotchStyle::*;
    #[test]
    fn replies_start_at_the_top_and_stay_interactive_after_speech() {
        for lines in 2..=4 {
            let mut i = Island {
                state: State::Active,
                asking: true,
                transcript_lines: lines,
                live_preview: Some(LivePreview {
                    label: "Assistant reply".into(),
                    text: "A long answer with enough words for a second page. ".repeat(14),
                    ..Default::default()
                }),
                ..Default::default()
            };
            for mood in [Mood::Speaking, Mood::Idle] {
                i.mood = mood;
                i.update(1., true);
                assert_eq!(i.scroll, Some(0));
                let dy = i.float.x * GAP;
                let foot = dy + i.surface_size().1 - STRIP_FOOTER / 2.;
                assert_eq!(i.control(223., foot), Some(Control::History(true)));
                assert_eq!(i.control(290., foot), Some(Control::History(false)));
                assert_eq!(i.control(403., 32. + dy), Some(Control::Close));
                assert_eq!(i.control(453., 32. + dy), Some(Control::Accept));
            }
            i.scroll_preview(-f32::MAX);
            assert_eq!(i.scroll, None);
        }
    }
    #[test]
    fn revision_controls_have_separate_hit_targets() {
        let mut island = Island {
            reviewing: true,
            editing: true,
            live_preview: Some(LivePreview {
                label: "Revision".into(),
                text: "Example".into(),
                ..Default::default()
            }),
            state: State::Active,
            ..Default::default()
        };
        island.preview_reveal = Spring::new(1.);
        island.size.0 = Spring::new(350.);
        island.size.1 = Spring::new(64.);
        let dy = GAP * island.float.x;
        for (x, y, key) in [
            (270., 32., Control::EditCancel),
            (350., 32., Control::EditCopy),
            (430., 32., Control::EditApply),
            (400., 80., Control::EditCompare),
        ] {
            assert_eq!(island.control(x, y + dy), Some(key));
        }
        island.copy_only = true;
        assert_eq!(island.control(430., 32. + dy), Some(Control::EditCopy));
    }
    #[test]
    fn transcript_scrolls_and_engine_controls_stay_in_the_hub() {
        for style in [HardwareNotch, FloatingPill] {
            let mut island = Island {
                style,
                state: State::Active,
                live_preview: Some(LivePreview::default()),
                context_badge: "VS Code".into(),
                engine_label: "Whisper",
                ..Default::default()
            };
            island.update(1., true);
            let y = 88. + GAP * island.float.x;
            assert_eq!(island.preview_count, "Listening…");
            let footer = y - 17. + strip_height(1) - STRIP_FOOTER / 2.;
            assert!(island.hit(41., footer));
            assert_eq!(island.control(409., y), None);
            island.live_preview.as_mut().unwrap().interim = "Hello ".repeat(80);
            island.update(1., true);
            assert_eq!(island.preview_count, "80 words");
            island.scroll_preview(1.);
            let (rail, h, thumb, start, _) = island.rail().unwrap();
            assert_eq!(
                island.preview_pointer(477., rail + start + thumb / 2., true, true),
                (true, true)
            );
            assert_eq!(
                island.preview_pointer(490., rail - 20., false, true),
                (true, true)
            );
            assert_eq!(island.scroll, Some(0));
            island.preview_pointer(477., rail + h + 20., false, true);
            assert_eq!(island.scroll, None);
            island.preview_pointer(477., rail, false, false);
            assert_eq!(island.scroll_grab, None);
            island.scroll_preview(1.);
            let anchor = island.scroll.unwrap();
            island
                .live_preview
                .as_mut()
                .unwrap()
                .interim
                .push_str(&"More ".repeat(60));
            island.update(1., true);
            assert_eq!(island.scroll, Some(anchor));
            island.scroll_preview(-50.);
            assert_eq!(island.scroll, None);
            island.mood = Mood::Thinking;
            island.update(1., true);
            assert_eq!(island.control(453., 32.), None);
            island.state = State::Expanded;
            island.tab = 0;
            island.update(1., true);
            let y = 26. + GAP * island.float.x;
            assert_eq!(island.control(330., y), Some(Control::Tab(3)));
            assert_eq!(island.control(398., y), Some(Control::Tab(4)));
            assert_eq!(island.control(330., y + 188.), Some(Control::VoiceEngine));
            assert_eq!(island.control(398., y + 188.), Some(Control::VoiceStyle));
            assert_eq!(island.control(250., y + 188.), Some(Control::Shelf));
            assert_eq!(
                island.control(250., y + 149.),
                Some(Control::CustomizeStrip)
            );
            assert_eq!(island.control(442., y), Some(Control::Close));
        }
    }

    /// Each resting style has its own shape and target, opens on hover the
    /// same way and offers the same controls once expanded.
    #[test]
    fn resting_styles() {
        for (style, size, float) in [
            (HardwareNotch, (112., 24.), 0.),
            (FloatingPill, (112., 24.), 1.),
            (MinimalHairline, (64., 5.), 1.),
        ] {
            let mut i = Island {
                style,
                ..Default::default()
            };
            assert!(!i.update(1., true));
            assert_eq!((i.size.0.x, i.size.1.x, i.float.x), (size.0, size.1, float));
            assert_eq!(i.control(250., 3.), Some(Control::Expand));
            assert_eq!(i.control(250., 40.), None);
            let (b, start, path) = i.figure(size.0, size.1, 0.);
            // Attached shoulders reach past the body at the screen edge.
            // A floating notch starts below the edge with round corners.
            assert_eq!(start.1, 6. * float);
            assert_eq!(start.0 < 250. - size.0 / 2., float == 0.);
            assert!(b <= size.1 / 2. + 1. && matches!(path[0], Line(..)));

            i.hover.target = Some(Control::Expand);
            for _ in 0..150 {
                assert!(i.update(0.01, false))
            }
            assert!((i.size.0.x - 124.).abs() < 0.01 && (i.size.1.x - 24.).abs() < 0.01);
            i.peek = false;
            i.update(1., true);
            assert_eq!((i.size.0.x, i.size.1.x), size);

            i.state = State::Expanded;
            i.update(1., true);
            let top = 6. * float;
            assert_eq!(i.control(60., 26. + top), Some(Control::Tab(0)));
            assert_eq!(i.control(441., 26. + top), Some(Control::Close));
            assert!(i.hit(250., 243. + top) && !i.hit(250., 245. + top))
        }
        // A hairline keeps a target a hand can find, and no more.
        let mut i = Island {
            style: MinimalHairline,
            ..Default::default()
        };
        i.update(1., true);
        assert!(i.hit(250., 12.) && i.hit(284., 0.));
        assert!(!i.hit(250., 17.) && !i.hit(290., 8.))
    }
    /// Changing the style mid-flight never tears the outline or drops content.
    #[test]
    fn style_change_cross_fades() {
        for state in STATES {
            for (from, to) in [
                (HardwareNotch, FloatingPill),
                (FloatingPill, MinimalHairline),
                (MinimalHairline, HardwareNotch),
            ] {
                let mut i = Island {
                    style: from,
                    state,
                    ..Default::default()
                };
                i.update(1., true);
                i.style = to;
                // Change state on the way, as a click during the change would.
                let mut last = i.float.x;
                let rising = to != HardwareNotch;
                for frame in 0..600 {
                    if frame == 6 {
                        i.state = STATES[(state as usize + 1) % 4]
                    }
                    let moving = i.update(1. / 120., false);
                    assert!((0. ..=1.).contains(&i.float.x));
                    assert!(if rising {
                        i.float.x >= last
                    } else {
                        i.float.x <= last
                    });
                    last = i.float.x;
                    let (w, h) = (i.size.0.x, i.size.1.x);
                    assert!(w > 40. && h > 4.);
                    for d in [0., 13.] {
                        let (b, start, path) = i.figure(w, h, d);
                        let (Line(right, _), Curve(.., corner), Line(_, side)) =
                            (path[0], path[1], path[2])
                        else {
                            panic!()
                        };
                        assert!(start.0 < right && corner <= side + 0.001 && b > 0.)
                    }
                    assert!((i.layers.iter().map(|l| l.3).sum::<f32>() - 1.).abs() < 0.001);
                    if !moving && i.state != State::Active && i.state != State::Glance {
                        break;
                    }
                    assert!(frame < 599 || matches!(i.state, State::Active | State::Glance))
                }
                assert_eq!(i.float.x, if rising { 1. } else { 0. })
            }
        }
    }
    #[test]
    fn tab_bodies_share_one_chrome() {
        let mut i = Island {
            state: State::Expanded,
            ..Default::default()
        };
        i.update(1., true);
        assert_eq!(i.bodies().collect::<Vec<_>>(), vec![(0, 1.)]);
        i.tab = 2;
        let (mut most, mut frames) = (0, 0);
        while i.update(1. / 120., false) {
            let b = i.bodies().collect::<Vec<_>>();
            assert!((b.iter().map(|b| b.1).sum::<f32>() - 1.).abs() < 0.001);
            if frames == 10 {
                // Reverse mid-fade. The first tab picks up where it left off.
                i.tab = 0
            }
            most = most.max(b.len());
            frames += 1;
            assert!(frames < 600)
        }
        assert_eq!(most, 2);
        assert_eq!(i.bodies().collect::<Vec<_>>(), vec![(0, 1.)]);
        assert_eq!(i.indicator.x, 0.)
    }
    /// The quick strip takes the first three notch placements and the
    /// Controls tab lays the drawer out as tiles beside the commands.
    #[test]
    fn placements_fill_strip_and_drawer() {
        use Control::*;
        let cell = |id: usize, name: &str, value: &str| (id, name.to_string(), value.to_string());
        let mut i = Island {
            state: State::Expanded,
            tab: 2,
            controls: vec![
                cell(9, "Volume", "40%"),
                cell(7, "Output device", "Speakers"),
                cell(12, "Mic mute", "Off"),
                // A fourth placement has no cell on the strip.
                cell(13, "Media", ""),
            ],
            ..Default::default()
        };
        i.update(1., true);
        // With no drawer the commands run the full width.
        assert_eq!(i.control(400., 67.), Some(Command(0)));
        assert_eq!(i.control(232., 173.), Some(Quick(1)));
        assert_eq!(i.control(360., 173.), Some(Quick(2)));
        assert_eq!(i.quick(2).unwrap().0, 12);
        assert!(i.quick(3).is_none());
        // The microphone switch follows its state like the other switches.
        assert_eq!(i.switches[2].x, 0.);
        i.controls[2].2 = "On".into();
        i.update(1., true);
        assert_eq!(i.switches[2].x, 1.);

        i.drawer = (0..8)
            .map(|n| cell(n, "Control", if n % 2 == 0 { "On" } else { "" }))
            .collect();
        assert_eq!(i.control(100., 67.), Some(Command(0)));
        assert_eq!(i.control(100., 135.), Some(Command(2)));
        // Six tiles in two columns. The seventh and eighth have no room.
        for j in 0..DRAWER {
            let (x, y) = Island::tile(j);
            assert_eq!(i.control(x + 66., y + 16.), Some(Quick(3 + j)));
            assert_eq!(i.quick(3 + j).unwrap().0, j);
            assert!(x >= 184. && x + 132. <= 456. && y + 32. <= 153.)
        }
        assert!(i.quick(3 + DRAWER).is_none());
        assert_eq!(i.control(180., 67.), None);
        // Tiles belong to the Controls tab only.
        i.tab = 1;
        assert_eq!(i.control(250., 67.), None);
        // Every placement draws on every material without a fault.
        let (r, bounds) = headless(500, 266).unwrap();
        i.tab = 2;
        i.update(1., true);
        let mut cache = None;
        for material in Material::ALL {
            let p = Palette::of(
                Look {
                    material: *material,
                    ..Default::default()
                },
                true,
            );
            r.frame(&mut cache, bounds, 1., |c| i.draw(c, p)).unwrap();
            assert!(cache.as_ref().unwrap().has_ink(452., 244.), "{material:?}")
        }
        let (x, y, w, h) = i.outline().bounds();
        assert!((w - 452.).abs() < 24. && (h - 244.).abs() < 1. && x < 30. && y == 0.)
    }
    /// The Shelf tab lays its items out four across and two down, each a
    /// control of its own, and with nothing on it asks for a drop.
    #[test]
    fn shelf_grid_and_notice() {
        use Control::*;
        let item = |id: u64, tag: &'static str, thumb: bool| ShelfItem {
            id,
            tag,
            title: format!("Item {id}"),
            thumb: thumb.then(|| {
                std::sync::Arc::new(Image {
                    width: 4,
                    height: 2,
                    pixels: [40, 120, 200, 255].repeat(8),
                })
            }),
            glyph: Glyph::File,
            // Every other pictured cell carries a clip's length.
            detail: if thumb && id.is_multiple_of(4) {
                "0:14".into()
            } else {
                String::new()
            },
        };
        let mut i = Island {
            state: State::Expanded,
            tab: 1,
            ..Default::default()
        };
        i.update(1., true);
        let (r, bounds) = headless(500, 266).unwrap();
        let p = Palette::of(Look::default(), false);
        let ink = |i: &Island| {
            let mut cache = None;
            r.frame(&mut cache, bounds, 1., |c| i.draw(c, p)).unwrap();
            cache.unwrap().has_ink(452., 244.)
        };
        // Empty: no cell answers, and the prompt still draws.
        assert_eq!(i.control(90., 75.), None);
        assert!(ink(&i));
        // Ten items: eight cells, in reading order, inside the body.
        i.shelf = (0..10)
            .map(|n| item(n, ["Shot", "OCR", "File"][n as usize % 3], n % 2 == 0))
            .collect();
        for n in 0..SHELF {
            let (x, y, w, h) = Island::cell(n);
            assert!(x >= 44. && x + w <= 456.5 && y >= 51. && y + h <= 153.);
            assert_eq!(i.control(x + w / 2., y + h / 2.), Some(Item(n)));
            assert_eq!(i.control(x + 1., y + 1.), Some(Item(n)));
            if n % 4 != 3 {
                // The gap between two cells belongs to neither.
                assert_eq!(i.control(x + w + 3., y + h / 2.), None);
            }
        }
        assert_eq!(Island::cell(4).1, Island::cell(0).1 + 54.);
        assert!(ink(&i));
        // Three items: the fourth cell is empty space.
        i.shelf.truncate(3);
        let (x, y, w, h) = Island::cell(3);
        assert_eq!(i.control(x + w / 2., y + h / 2.), None);
        // Cells belong to the Shelf tab; the strip under them to every tab.
        i.tab = 0;
        let (x, y, ..) = Island::cell(0);
        assert_ne!(i.control(x + 20., y + 20.), Some(Item(0)));
        assert_eq!(i.control(250., 214.), Some(Shelf));
        // A file held over the notch keeps the strip's dashes moving.
        i.tab = 1;
        i.update(1., true);
        assert!(!i.update(0.01, false));
        i.dropping = true;
        assert!(i.update(0.01, false));
        assert!(ink(&i));
        i.dropping = false;

        // A notice holds the glance pill still; a track keeps it pulsing.
        let mut g = Island {
            state: State::Glance,
            notice: Some("Copied 61 characters".into()),
            ..Default::default()
        };
        g.update(1., true);
        assert!(!g.update(0.01, false));
        assert!(ink(&g));
        g.notice = None;
        assert!(g.update(0.01, false));
    }
    #[test]
    fn scrub_and_level_follow_the_pointer() {
        use Control::*;
        let mut i = Island {
            player: sample_player(),
            state: State::Expanded,
            controls: vec![
                (9, "Volume".into(), "40%".into()),
                (2, "Dark Mode".into(), "On".into()),
                (3, "Brightness".into(), "70%".into()),
            ],
            ..Default::default()
        };
        i.update(1., true);
        assert_eq!(i.control(200., 105.), Some(Scrub));
        assert_eq!(i.control(94., 175.), Some(Level(0)));
        assert_eq!(i.control(52., 175.), Some(Quick(0)));
        assert_eq!(i.control(244., 175.), Some(Quick(1)));
        assert_eq!(i.control(374., 175.), Some(Level(2)));
        assert_eq!(
            (i.levels[0].x, i.levels[2].x, i.switches[1].x),
            (0.4, 0.7, 1.)
        );

        i.pressed = Some(Scrub);
        assert!(i.drag(161. + 146.));
        assert_eq!(i.progress, 0.5);
        i.drag(900.);
        assert_eq!(i.progress, 1.);
        i.drag(-50.);
        assert_eq!(i.progress, 0.);

        i.pressed = Some(Level(0));
        assert!(i.drag(50. + 120. * 0.8));
        i.update(0.01, false);
        // A held slider follows the pointer with no lag.
        assert!((i.levels[0].x - 0.8).abs() < 0.001);
        assert_eq!(i.release(), Some((9, "80%".into())));
        i.pressed = None;
        i.update(0.01, false);
        assert!(i.level.is_some());
        // The dragged level stays until the system reports its own.
        i.controls[0].2 = "80%".into();
        i.update(0.01, false);
        assert!(i.level.is_none() && (i.levels[0].x - 0.8).abs() < 0.001);
        i.pressed = Some(Tab(1));
        assert!(!i.drag(300.))
    }

    #[test]
    fn real_spectrum_drives_bands_directly() {
        let mut i = Island {
            state: State::Active,
            mood: Mood::Listening,
            spectrum: Some([0.; 28]),
            energy: Some(0.),
            ..Default::default()
        };
        i.update(0.1, true);
        assert!(i.bands.iter().all(|&b| b == 0.));
        assert_eq!(i.level(), 0.);

        let mut spec = [0.; 28];
        spec[14] = 0.92;
        i.spectrum = Some(spec);
        i.energy = Some(0.65);
        i.update(0.1, true);
        assert!((i.bands[14] - 0.92).abs() < 0.001);
        assert!(i.bands[0] == 0. && i.bands[27] == 0.);
        assert!((i.level() - 0.65).abs() < 0.001);

        i.mood = Mood::Speaking;
        i.energy = Some(0.42);
        i.update(0.1, true);
        assert!((i.level() - 0.42).abs() < 0.001);
        assert!((i.bands[14] - 0.92).abs() < 0.001);
    }

    #[test]
    fn scaled_shelf_and_control_hits() {
        let mut island = Island {
            state: State::Expanded,
            tab: 1,
            shelf: (0..8)
                .map(|id| ShelfItem {
                    id,
                    tag: "Clip",
                    title: "Clip".into(),
                    thumb: None,
                    glyph: Glyph::Film,
                    detail: "0:02".into(),
                })
                .collect(),
            ..Default::default()
        };
        for style in [
            NotchStyle::HardwareNotch,
            NotchStyle::FloatingPill,
            NotchStyle::MinimalHairline,
        ] {
            island.style = style;
            island.update(1., true);
            for scale in [
                NotchScale::Compact,
                NotchScale::Balanced,
                NotchScale::Expansive,
            ] {
                for dpi in [1., 1.25, 1.5, 2.] {
                    let k = scale.factor() * dpi;
                    let logical = |n: f32| (n * k).round() / k;
                    let gap = GAP * island.float.x;
                    for i in 0..SHELF {
                        let (x, y, w, h) = Island::cell(i);
                        let (u, v) = (logical(x + w - 15.), logical(y + h - 11. + gap));
                        assert_eq!(island.control(u, v), Some(Control::Item(i)));
                        assert_eq!(island.clip_at(i, u, v), Some(i as u64));
                        assert_eq!(island.clip_at(i, logical(x + 3.), v), None);
                        assert_eq!(island.control(logical(x + w + 3.), v), None);
                    }
                    assert_eq!(
                        island.control(logical(219.), logical(24. + gap)),
                        Some(Control::Tab(2))
                    );
                }
            }
        }
    }
    #[test]
    fn ears_and_reply_settle() {
        let mut island = Island::default();
        assert!(!island.update(1., false));
        island.set_player(sample_player());
        assert!(island.update(1., false));
        assert_eq!(island.target(), (186., 36.));
        assert!(!island.update(0., true));
        island.set_player(Player::default());
        assert!(!island.update(1., false));
        assert_eq!(island.ear_reveal.x, 0.);
        island.state = State::Active;
        island.live_preview = Some(LivePreview {
            label: "Assistant reply".into(),
            ..Default::default()
        });
        assert!(island.update(0.1, false));
        let before = island.reply_age;
        assert!(island.update(0.1, false));
        assert!(island.reply_age > before);
        assert!(!island.update(2., false));
        assert_eq!(island.reply_age, 1.27);
    }
    #[test]
    fn five_filaments_follow_separate_fft_regions() {
        let mut island = Island {
            state: State::Active,
            live_preview: Some(LivePreview {
                label: "Live dictation".into(),
                streaming: true,
                ..Default::default()
            }),
            ..Default::default()
        };
        for i in 0..5 {
            let mut fft = [0.; 28];
            fft[i * 28 / 5] = 1.;
            island.spectrum = Some(fft);
            island.update(1., false);
            for (j, band) in island.filaments.iter().enumerate() {
                assert!((band.x - if i == j { 1.14 } else { 0.16 }).abs() < 0.002)
            }
        }
    }
    #[test]
    fn preview_marks_and_lens_respect_motion() {
        let (r, _) = headless(48, 48).unwrap();
        for scale in [1., 2.] {
            // With classic icons the head draws the one mark of the state.
            let mark = |mood: Mood, label: &str, energy: f32, reduced: bool| {
                let mut island = Island {
                    state: State::Active,
                    mood,
                    asking: label != "Live dictation",
                    energy: Some(energy),
                    live_preview: Some(LivePreview {
                        label: label.into(),
                        streaming: true,
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                island.update(1., true);
                island.update(0.08, reduced);
                let drew = std::cell::Cell::new(false);
                let pixels = r
                    .snapshot(20., 20., scale, |c| {
                        drew.set(island.head_mark(c, mood, 10., 10.))
                    })
                    .unwrap()
                    .pixels;
                drew.get().then_some(pixels)
            };
            let wave = mark(Mood::Listening, "Live dictation", 0., true).unwrap();
            let ask = mark(Mood::Listening, "Voice Ask", 0., true).unwrap();
            let reply = mark(Mood::Idle, "Assistant reply", 0., true).unwrap();
            assert!(wave != ask && ask != reply && reply != wave);
            // Held still under reduced motion, and moved by the voice otherwise.
            assert_eq!(
                Some(&wave),
                mark(Mood::Listening, "Live dictation", 1., true).as_ref()
            );
            assert_eq!(
                Some(&ask),
                mark(Mood::Listening, "Voice Ask", 1., true).as_ref()
            );
            assert_ne!(
                mark(Mood::Listening, "Live dictation", 0., false),
                mark(Mood::Listening, "Live dictation", 1., false)
            );
            // A search has the globe the avatar turns into, and no second mark.
            assert!(mark(Mood::Searching, "Web Ask", 1., true).is_none());
            assert!(mark(Mood::Thinking, "Voice Ask", 1., true).is_none());

            let lens = |phase, reduced, recording_saving| {
                let island = Island {
                    elapsed: phase,
                    reduced,
                    recording_saving,
                    ..Default::default()
                };
                r.snapshot(48., 48., scale, |c| {
                    c.local(24., 24., 1., || island.recording_lens(c))
                })
                .unwrap()
                .pixels
            };
            assert_ne!(lens(0., false, false), lens(3., false, false));
            assert_eq!(lens(0., true, false), lens(3., true, false));
            assert_eq!(lens(0., false, true), lens(3., false, true));
        }
    }

    #[test]
    fn recording_notch_and_live_dictation_strip_render_cleanly() {
        let (r, bounds) = headless(500, 266).unwrap();
        let p = Palette::of(
            Look {
                material: Material::PitchObsidian,
                ..Default::default()
            },
            false,
        );

        // Recording Active Notch state
        let mut rec = Island {
            state: State::Active,
            recording: true,
            elapsed: 14.0,
            ..Default::default()
        };
        rec.update(1., true);
        assert_eq!(rec.control(351., 32.), Some(Control::Close));
        assert_eq!(rec.control(403., 32.), Some(Control::Accept));
        let mut cache = None;
        r.frame(&mut cache, bounds, 1., |c| rec.draw(c, p)).unwrap();
        assert!(cache.as_ref().unwrap().has_ink(372., 64.));

        // Live Dictation Preview Strip beneath Active Notch
        let lp = LivePreview {
            label: "Live dictation".into(),
            text: "Ship the Sable desktop Phase 2C recorder".into(),
            interim: "and annotation editor".into(),
            style: "Clean".into(),
            streaming: true,
        };
        assert_eq!(lp.word_count(), 10);
        assert_eq!(lp.header(), "Live dictation");
        assert_eq!(lp.count_label(), "10 words");
        assert!(wrap_preview(&lp.combined(), 24, 4).len() >= 2);

        let mut voice = Island {
            state: State::Active,
            mood: Mood::Listening,
            live_preview: Some(lp),
            elapsed: 4.0,
            ..Default::default()
        };
        voice.update(1., true);
        assert_eq!(voice.preview_reveal.x, 1.);
        let mut cache2 = None;
        r.frame(&mut cache2, bounds, 1., |c| voice.draw(c, p))
            .unwrap();
        assert!(cache2.as_ref().unwrap().has_ink(372., 180.));

        // Clearing preview fades cleanly back to 0.
        voice.live_preview = None;
        voice.update(1., true);
        assert_eq!(voice.preview_reveal.x, 0.);
    }
}
/// Stills of the states a craft pass looks at, on a dark and a pale
/// material. Set `OBSIDIAN_STILLS` to a folder and run
/// `cargo test -p island --release -- --ignored craft_stills`.
#[test]
#[ignore]
fn craft_stills() {
    let Some(dir) = std::env::var_os("OBSIDIAN_STILLS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let (r, _) = headless(500, 266).unwrap();
    let picture = |tone: [u8; 3]| {
        std::sync::Arc::new(Image {
            width: 4,
            height: 2,
            pixels: [tone[0], tone[1], tone[2], 255].repeat(8),
        })
    };
    let item = |id: u64, tag: &'static str, thumb: Option<[u8; 3]>, detail: &str| ShelfItem {
        id,
        tag,
        title: format!("Sable {id}"),
        thumb: thumb.map(picture),
        glyph: Glyph::File,
        detail: detail.into(),
    };
    let strip = |text: &str, style: &str| LivePreview {
        label: "Live dictation".into(),
        text: text.into(),
        interim: String::new(),
        style: style.into(),
        streaming: true,
    };
    let long = "Ship the out-of-process screen recorder and annotation editor cleanly with \
                zero idle overhead";
    let mut growing = Island {
        state: State::Active,
        live_preview: Some(strip("Ship the recorder", "Clean")),
        ..Default::default()
    };
    growing.update(1., true);
    growing.live_preview = Some(strip(long, "Clean"));
    // Part of the way to its new height: the card grows, it does not jump.
    for _ in 0..5 {
        growing.update(1. / 60., false);
    }
    let notice = |text: &str| Island {
        state: State::Glance,
        notice: Some(text.into()),
        ..Default::default()
    };
    let mut hovered = Island {
        state: State::Expanded,
        tab: 1,
        shelf: vec![
            item(1, "Shot", Some([255, 255, 255]), ""),
            item(2, "Note", None, ""),
            item(3, "Clip", Some([250, 250, 250]), "0:14"),
            item(4, "Clip", Some([90, 40, 60]), "1:02"),
            item(5, "OCR", None, ""),
        ],
        ..Default::default()
    };
    hovered.hover.target = Some(Control::Item(0));
    let mut cells: Vec<(&str, Island)> = vec![
        (
            "Recording",
            Island {
                state: State::Active,
                recording: true,
                elapsed: 74.,
                ..Default::default()
            },
        ),
        (
            "Saving",
            Island {
                state: State::Active,
                recording: true,
                recording_saving: true,
                elapsed: 75.,
                ..Default::default()
            },
        ),
        (
            "Strip, one line",
            Island {
                state: State::Active,
                live_preview: Some(strip("Deploy release notes", "Concise")),
                elapsed: 8.,
                energy: Some(0.6),
                ..Default::default()
            },
        ),
        (
            "Strip, three lines",
            Island {
                state: State::Active,
                live_preview: Some(strip(long, "Clean")),
                elapsed: 8.,
                energy: Some(0.6),
                ..Default::default()
            },
        ),
        ("Shelf, first cell hovered", hovered),
        ("Done", notice("Saved to Shelf")),
        ("Fallback", notice("Copied (elevated app)")),
        ("Trouble", notice("Recording could not be saved")),
    ];
    for (_, island) in &mut cells {
        island.update(1., true);
    }
    cells.insert(4, ("Strip, growing", growing));
    for (name, material) in [
        ("pitch", Material::PitchObsidian),
        ("glass", Material::LiquidGlass),
        ("light", Material::LightLiquidGlass),
    ] {
        let p = Palette::of(
            Look {
                material,
                ..Default::default()
            },
            true,
        );
        r.png(
            &dir.join(format!("island_{name}.png")),
            1540,
            290 * 3,
            |c| {
                // A desktop with something on it, so glass has ground to
                // show through.
                c.linear(
                    0.,
                    0.,
                    1540.,
                    870.,
                    0.,
                    true,
                    &[(0., 0x141a3c, 1.), (0.5, 0x3a2a78, 1.), (1., 0xd8d2ea, 1.)],
                );
                for (i, (label, island)) in cells.iter().enumerate() {
                    let (x, y) = (10. + 510. * (i % 3) as f32, 290. * (i / 3) as f32);
                    c.text(label, x + 8., y + 280., 300., 11., 1, 0xffffff);
                    c.local(x, y, 1., || island.draw(c, p))
                }
            },
        )
        .unwrap()
    }
}
/// Frame cost per state on the CPU surface. Run with
/// `cargo test -p island --release -- --ignored --nocapture bench`.
#[test]
#[ignore]
fn bench() {
    let (r, bounds) = headless(500, 266).unwrap();
    let p = Palette::of(Look::default(), false);
    for (state, mood, voice) in [
        (State::Rest, Mood::Idle, VoiceVisual::Aurora),
        (State::Glance, Mood::Idle, VoiceVisual::Aurora),
        (State::Active, Mood::Listening, VoiceVisual::Aurora),
        (State::Active, Mood::Speaking, VoiceVisual::Halftone),
        (State::Active, Mood::Listening, VoiceVisual::StudioBars),
        (State::Active, Mood::Listening, VoiceVisual::Horizon),
        (State::Active, Mood::Listening, VoiceVisual::Ripple),
        (State::Active, Mood::Thinking, VoiceVisual::Aurora),
        (State::Active, Mood::Searching, VoiceVisual::Aurora),
        (State::Expanded, Mood::Idle, VoiceVisual::Aurora),
    ] {
        let mut island = Island {
            state,
            mood,
            voice,
            energy: Some(0.8),
            controls: vec![
                (2, "Dark Mode".into(), "On".into()),
                (9, "Volume".into(), "68%".into()),
                (11, "Ethernet".into(), "2.5 Gbps".into()),
            ],
            ..Default::default()
        };
        island.update(1., true);
        let mut cache = None;
        let mut times = vec![];
        for _ in 0..200 {
            island.update(1. / 165., false);
            let t = std::time::Instant::now();
            r.frame(&mut cache, bounds, 1., |c| island.draw(c, p))
                .unwrap();
            times.push(t.elapsed().as_secs_f64() * 1000.);
        }
        times.sort_by(f64::total_cmp);
        println!(
            "{state:?} {mood:?} {voice:?}: p50 {:.3} p95 {:.3} ms",
            times[100], times[190]
        );
    }
}
/// The same second of opening, listening, answering, searching and the Hub
/// that `docs/performance.md` times on the desktop, on each material.
#[test]
#[ignore]
fn bench_morph() {
    let (r, bounds) = headless(500, 266).unwrap();
    for material in [
        Material::PitchObsidian,
        Material::DarkLiquidGlass,
        Material::LightLiquidGlass,
    ] {
        let look = Look {
            material,
            ..Default::default()
        };
        let p = Palette::of(look, true);
        let (mut times, mut cache) = (vec![], None);
        for _ in 0..5 {
            let mut island = Island {
                state: State::Glance,
                ..Default::default()
            };
            island.update(1., true);
            island.energy = Some(0.82);
            for frame in 0..60 {
                island.state = if frame < 42 {
                    State::Active
                } else {
                    State::Expanded
                };
                island.mood = match frame {
                    0..=12 => Mood::Listening,
                    13..=25 => Mood::Speaking,
                    _ => Mood::Searching,
                };
                let t = std::time::Instant::now();
                island.update(1. / 60., false);
                r.frame(&mut cache, bounds, 1., |c| island.draw(c, p))
                    .unwrap();
                times.push(t.elapsed().as_secs_f64() * 1000.);
            }
        }
        times.sort_by(f64::total_cmp);
        println!(
            "morph {material:?}: p50 {:.3} p95 {:.3} ms",
            times[150], times[285]
        );
    }
}

#[test]
fn ambient_ear_overlay_and_light_skip_are_pixel_identical() {
    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        let (r, bounds) =
            headless((500. * scale).round() as i32, (266. * scale).round() as i32).unwrap();
        for &(material, style, with_readout, mode) in &[
            (
                Material::PitchObsidian,
                NotchStyle::HardwareNotch,
                false,
                SignalMode::Matrix,
            ),
            (
                Material::DarkLiquidGlass,
                NotchStyle::FloatingPill,
                false,
                SignalMode::Matrix,
            ),
            (
                Material::LightLiquidGlass,
                NotchStyle::FloatingPill,
                true,
                SignalMode::Matrix,
            ),
            (
                Material::DarkLiquidGlass,
                NotchStyle::HardwareNotch,
                true,
                SignalMode::Classic,
            ),
        ] {
            let p = Palette::of(
                Look {
                    material,
                    ..Default::default()
                },
                true,
            );
            let prefs = Preferences {
                signal_mode: mode,
                ..Default::default()
            };
            let mut island = Island {
                state: State::Rest,
                style,
                signal: SignalStyle::from_prefs(&prefs, VIOLET),
                readout: if with_readout {
                    Readout {
                        time: "12:45 PM".into(),
                        sky: Some(WeatherSky::ClearDay),
                        temp: "72°".into(),
                        ..Default::default()
                    }
                } else {
                    Readout::default()
                },
                ..Default::default()
            };
            island.agents.rows = std::sync::Arc::from([AgentSession {
                state: AgentStatus::Working,
                host: AgentHost::T3Code,
                ..Default::default()
            }]);
            island.update(1., true);
            assert!(island.update(1. / 30., false));
            assert!(island.ambient_ear_only);
            let patch = island.ear_patch().unwrap();
            let mut full_cache = None;
            let mut patch_cache = None;

            r.frame(&mut full_cache, bounds, scale, |c| island.draw(c, p))
                .unwrap();
            r.frame_with_overlay(
                &mut patch_cache,
                bounds,
                scale,
                patch,
                |c| island.draw_ear_base(c, p),
                |c| island.draw_ear_overlay(c, p),
            )
            .unwrap();
            assert_eq!(
                patch_cache.as_ref().unwrap().pixels(),
                full_cache.as_ref().unwrap().pixels(),
                "initial mismatch scale={scale} material={material:?} style={style:?} readout={with_readout} mode={mode:?}"
            );

            let mut last_lights = island.ambient_lights();
            for step in 0..32 {
                assert!(island.update(1. / 60., false));
                assert!(island.ambient_ear_only);
                r.frame(&mut full_cache, bounds, scale, |c| island.draw(c, p))
                    .unwrap();
                let lights = island.ambient_lights();
                if lights.is_some() && lights == last_lights {
                    assert_eq!(
                        patch_cache.as_ref().unwrap().pixels(),
                        full_cache.as_ref().unwrap().pixels(),
                        "skip mismatch step={step} scale={scale}"
                    );
                } else {
                    last_lights = lights;
                    let dirty = r
                        .patch_cycle(&mut patch_cache, bounds, scale, lights, |c| {
                            island.draw_ear_overlay(c, p)
                        })
                        .unwrap();
                    assert!(dirty.is_some());
                    assert_eq!(
                        patch_cache.as_ref().unwrap().pixels(),
                        full_cache.as_ref().unwrap().pixels(),
                        "patch mismatch step={step} scale={scale} material={material:?} style={style:?} readout={with_readout} mode={mode:?}"
                    );
                }
            }
        }
    }
}
