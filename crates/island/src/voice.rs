//! The voice: who is listening, what was heard, and what came back.
//!
//! The head stands on the hardware. The companion, what it is doing, the
//! voice itself and the way out are all there is on it. The words come out
//! under it on the sheet, and one quiet line at the foot says where they go.
use super::*;
use crate::body::on_hardware;
use crate::panel::{within, Box4};

/// Characters a line of the text holds before it is measured, and the most
/// lines in view.
pub(super) const WRAP: (usize, usize) = (57, 4);
/// Size and line pitch of the text.
pub(super) const TEXT: f32 = 15.;
pub(super) const LEAD: f32 = 22.;
/// From the head to the first line, and the line at the foot.
const OVER: f32 = 10.;
pub(super) const FOOT: f32 = 42.;
/// A note under the foot, when there is one.
pub(super) const NOTE: f32 = 18.;
/// The text's left edge and width, once the Notch has opened over it.
const TEXT_LEFT: f32 = 32.;
const TEXT_WIDE: f32 = 436.;
/// How wide the Notch is over a text, and how tall a connector's card is.
const OPEN: f32 = 472.;
pub(super) const CARD: f32 = 180.;
/// The Before and After switch of a review, by its left edge and width.
const COMPARE: (f32, f32) = (338., 132.);
/// Room for a source's name.
const SOURCE: f32 = 112.;

/// How much `lines` of text add under the head.
pub(super) fn text_height(lines: usize) -> f32 {
    OVER + lines.clamp(1, WRAP.1) as f32 * LEAD + FOOT
}
/// The text under review is as it was before the edit.
fn before(preview: &Option<LivePreview>) -> bool {
    preview.as_ref().is_some_and(|lp| lp.label == "Original")
}

/// One thing at the trailing end of the foot. The way that has nowhere left
/// to go is still there, and stands back.
#[derive(Clone, Copy, PartialEq)]
enum Foot {
    Action(Control),
    HandsFree,
    Count,
}
impl Foot {
    fn width(self) -> f32 {
        match self {
            Foot::Action(Control::VoiceStyle) => 138.,
            Foot::Action(Control::FollowUp) => 92.,
            Foot::Action(Control::AskHistory) => 78.,
            Foot::Action(_) => 26.,
            Foot::HandsFree => 86.,
            Foot::Count => 74.,
        }
    }
}

impl Island {
    pub fn is_reply(&self) -> bool {
        self.live_preview
            .as_ref()
            .is_some_and(|lp| lp.header() == "Assistant reply")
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
    /// How large the Notch is with what hangs under its head.
    pub fn surface_size(&self) -> (f32, f32) {
        let reveal = self.preview_reveal.x;
        let w = self.size.0.x;
        (
            w + (OPEN - w) * reveal,
            self.size.1.x + self.preview_height.x * reveal,
        )
    }
    /// How tall what hangs under the head is once it has settled.
    pub(super) fn text_target(&self) -> f32 {
        match &self.connector {
            Some(ConnectorCard::Write { .. }) => return CARD,
            Some(ConnectorCard::Read(_)) => return self.reading_height(),
            None => {}
        }
        text_height(self.preview_lines.len().min(self.transcript_lines))
            + if self.fallback_hint { NOTE } else { 0. }
    }
    pub fn voice_targets(&self) -> Option<VoiceTargets> {
        let write = matches!(self.connector, Some(ConnectorCard::Write { .. }));
        (write
            && self.state == State::Active
            && !self.recording
            && self.preview_reveal.x > 0.95
            && self.preview_height.x >= CARD - 12.)
            .then(|| VoiceTargets {
                top: self.connector_top() + 138.,
            })
    }
    fn action_offset(&self) -> f32 {
        if self.recording {
            0.
        } else {
            50. * self.preview_reveal.x
        }
    }
    /// Left edge of the `×`. It leaves room for the primary, and stands in
    /// the primary's place while there is none.
    fn dismiss_x(&self) -> f32 {
        let alone = self.mood == Mood::Speaking && !self.is_reply() && !self.recording;
        self.action_offset() + if alone { 384. } else { 340. }
    }
    /// The Active head is one row: the companion, the state over its lane,
    /// the timer, then the actions. This is the lane, by its left edge and
    /// width. It gives way to the timer, which takes the room the actions
    /// leave while there are none.
    fn lane_bounds(&self) -> (f32, f32) {
        let x = 134. - self.action_offset();
        (x, self.timer_right() - 48. - x)
    }
    /// The lane with the room its lights take, down from the Notch's top.
    pub fn lane_box(&self) -> (f32, f32, f32, f32) {
        let (x, w) = self.lane_bounds();
        (x, 28., w, 26.)
    }
    fn timer_right(&self) -> f32 {
        let free = 1. - self.actions.x.clamp(0., 1.);
        let own = 94. - 44. * self.moods.share(Mood::Speaking);
        326. + self.action_offset() + own * free
    }
    /// The Circle chip ends where the lane ends, on the label's line. It has
    /// room for its name once the head has widened over a transcript.
    fn circle_bounds(&self) -> Box4 {
        let (x, w) = self.lane_bounds();
        let wide = 26. + 46. * (self.action_offset() / 50.);
        (x + w - wide, 7., wide, 24.)
    }
    pub(super) fn can_circle(&self) -> bool {
        self.circle_enabled
            && self.state == State::Active
            && self.mood == Mood::Listening
            && !self.asking
            && !self.editing
            && !self.recording
    }
    fn edit_actions(&self) -> impl Iterator<Item = (Control, &'static str, f32, f32)> + '_ {
        [
            // Cancel carries its key. The row ends on the right edge of the
            // text, as the head's own two buttons do.
            (Control::EditCancel, "Cancel", 236., 92.),
            (Control::EditCopy, "Copy", 334., 58.),
            (Control::EditApply, "Apply", 398., 70.),
        ]
        .into_iter()
        .filter(move |(k, _, _, _)| !self.copy_only || *k != Control::EditApply)
        .map(move |(k, label, x, w)| (k, label, if self.copy_only { x + 76. } else { x }, w))
    }
    /// What the foot offers for the text above it.
    pub(super) fn strip_action(&self) -> Option<Control> {
        let lp = self.live_preview.as_ref()?;
        if self.connector.is_some() || self.editing || self.recording || self.reviewing {
            return None;
        }
        if self.is_reply() && !self.reply_question.is_empty() && !lp.text.is_empty() {
            Some(Control::FollowUp)
        } else if self.mood == Mood::Listening
            && lp.header() == "Live dictation"
            && lp.streaming
            && !self.asking
        {
            Some(Control::VoiceStyle)
        } else {
            None
        }
    }
    /// The top of the line at the foot, from the top of the Notch.
    pub(super) fn foot_top(&self) -> f32 {
        self.surface_size().1 - FOOT - if self.fallback_hint { NOTE } else { 0. }
    }
    fn pages(&self) -> bool {
        self.preview_lines.len() > self.transcript_lines
    }
    /// The trailing end of the foot, from right to left, each with its left
    /// edge. Drawing and the pointer both ask here.
    fn foot(&self) -> impl Iterator<Item = (Foot, f32)> + '_ {
        let action = self.strip_action();
        let reply = action == Some(Control::FollowUp);
        let mut x = TEXT_LEFT + TEXT_WIDE + 2.;
        [
            action.map(Foot::Action),
            reply.then_some(Foot::Action(Control::AskHistory)),
            self.pages()
                .then_some(Foot::Action(Control::History(false))),
            self.pages().then_some(Foot::Action(Control::History(true))),
            (self.hands_free && self.mood == Mood::Listening).then_some(Foot::HandsFree),
            // An answer is counted in the head, where its clock has gone.
            (self.show_word_count && !self.is_reply()).then_some(Foot::Count),
        ]
        .into_iter()
        .flatten()
        .filter(|_| !self.reviewing)
        .map(move |item| {
            x -= item.width() + 4.;
            (item, x + 4.)
        })
    }
    /// How many of an answer's sources the foot shows, and where each is.
    fn source_chips(&self) -> usize {
        if !self.is_reply() {
            return 0;
        }
        let room = if self.pages() { 1 } else { 2 };
        self.sources.len().min(room)
    }
    fn source_cell(i: usize) -> (f32, f32) {
        (TEXT_LEFT - 6. + (SOURCE + 2.) * i as f32, SOURCE)
    }
    // Keep the style picker in the foot. A separate window would steal focus
    // from the insertion target, especially if the user releases the hotkey here.
    pub(super) fn style_cells() -> impl Iterator<Item = (CleanupStyle, f32, f32)> {
        use CleanupStyle::*;
        [
            (Clean, 48.),
            (Code, 45.),
            (ConciseCode, 87.),
            (Email, 38.),
            (Casual, 43.),
            (Concise, 50.),
            (Formal, 46.),
            (Notes, 40.),
            (Raw, 35.),
        ]
        .into_iter()
        .scan(34., |left, (style, width)| {
            let x = *left;
            *left += width;
            Some((style, x, width))
        })
    }

    /// What is at a place on the voice view, measured from the Notch's top.
    pub(super) fn voice_control(&self, x: f32, y: f32) -> Option<Control> {
        use Control::*;
        let at = |b: Box4| within(b, x, y);
        if self.can_circle() && at(self.circle_bounds()) {
            return Some(CircleReference);
        }
        let open = self.preview_reveal.x > 0.9;
        if open && self.reviewing {
            let key = self
                .edit_actions()
                .find(|(_, _, l, w)| at((*l, 14., *w, 36.)));
            if let Some((key, ..)) = key {
                return Some(key);
            }
        }
        if let Some(hit) = self
            .voice_targets()
            .and_then(|t| t.control(x, y + self.drop()))
        {
            return Some(hit);
        }
        if open && self.connector.is_none() && self.live_preview.is_some() {
            if let Some(hit) = self.foot_control(x, y) {
                return Some(hit);
            }
        }
        let buttons = self.recording || self.mood == Mood::Listening || self.is_reply();
        if (buttons || self.mood == Mood::Speaking) && at((self.dismiss_x() - 3., 12., 40., 40.)) {
            return Some(Close);
        }
        (buttons && at((381. + self.action_offset(), 12., 40., 40.))).then_some(Accept)
    }
    /// How far a floating Notch stands off the display's edge.
    fn drop(&self) -> f32 {
        GAP * self.float.x
    }
    fn foot_control(&self, x: f32, y: f32) -> Option<Control> {
        use Control::*;
        let top = self.foot_top();
        if !(top..top + FOOT).contains(&y) {
            return None;
        }
        let over = |l: f32, w: f32| (l..l + w).contains(&x);
        if self.reviewing {
            return over(COMPARE.0, COMPARE.1).then_some(EditCompare);
        }
        if self.style_open {
            return Self::style_cells()
                .find(|(_, l, w)| over(*l, *w))
                .map(|(style, ..)| ChooseStyle(style));
        }
        let action = self.foot().find_map(|(item, l)| match item {
            Foot::Action(k) if over(l, item.width()) => Some(k),
            _ => None,
        });
        action.or_else(|| {
            (0..self.source_chips())
                .find(|i| {
                    let (l, w) = Self::source_cell(*i);
                    over(l, w)
                })
                .map(Source)
        })
    }
    /// The same track and thumb geometry drive drawing and pointer capture.
    pub(super) fn rail(&self) -> Option<(f32, f32, f32, f32, usize)> {
        let end = self.last_line();
        if self.state != State::Active
            || self.live_preview.is_none()
            || self.connector.is_some()
            || self.preview_reveal.x < 0.9
            || end == 0
        {
            return None;
        }
        let y = self.drop() + self.size.1.x + OVER;
        let h = self.drop() + self.foot_top() - y - 2.;
        if h < 16. {
            return None;
        }
        let thumb = (h * self.transcript_lines as f32 / self.preview_lines.len() as f32).max(12.);
        let start = (h - thumb) * self.first_line() as f32 / end as f32;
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
        let over = (469.0..486.).contains(&x) && (top..top + h).contains(&y);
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
        let end = self.last_line();
        let steps = (delta.signum() * delta.abs().ceil()) as isize;
        let at = self
            .first_line()
            .saturating_add_signed(steps.saturating_neg());
        self.scroll = (at < end).then_some(at);
    }
    /// Use the same DirectWrite advances as the word painter. Keep the start
    /// line fixed while reading history, and resume following at the bottom.
    pub fn measure_preview(&mut self, c: &Canvas) {
        if !std::mem::take(&mut self.needs_measure) {
            return;
        }
        self.measure_deed(c);
        let title = |size: f32| c.measure(&self.player.title, size, 1);
        self.title_wide = (title(17.), title(14.));
        let Some(lp) = &self.live_preview else { return };
        let measure = |word: &str| c.measure(word, TEXT, 0);
        self.preview_lines = fit_lines(&lp.combined(), TEXT_WIDE - 6., measure);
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
            self.preview_height = Spring::new(self.text_target());
            self.follow_text(0., true);
        }
    }
    /// The first line of the last page.
    fn last_line(&self) -> usize {
        self.preview_lines
            .len()
            .saturating_sub(self.transcript_lines)
    }
    /// The first line in view: the newest ones, unless the reader scrolled.
    pub(super) fn first_line(&self) -> usize {
        let end = self.last_line();
        self.scroll.unwrap_or(end).min(end)
    }
    /// Slide the lines and the caret to where the text now has them. On a
    /// new line the caret starts at once; along one it glides.
    pub(super) fn follow_text(&mut self, dt: f32, instant: bool) -> bool {
        let first = self.first_line() as f32;
        let mut moving = self.feed.step(first, 21., dt, instant);
        if let Some((line, x)) = self.caret_to {
            let jump = instant || line != self.caret_line;
            self.caret_line = line;
            moving |= self.caret.step(x, 34., dt, jump);
        }
        moving
    }

    /// Step what hangs under the head: its text, its height and its marks.
    pub(super) fn update_text(&mut self, dt: f32, instant: bool, reduce: bool) -> bool {
        let mut moving = false;
        let show = self.state == State::Active && !self.recording && self.live_preview.is_some();
        self.take_text(instant);
        if self.preview_last.is_none() {
            return false;
        }
        let tall = self.text_target();
        self.edit_age = if reduce {
            1.
        } else {
            (self.edit_age + dt).min(1.)
        };
        moving |= show && self.edit_age < 0.28;
        if show && self.preview_reveal.x == 0. {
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
        let side = if before(&self.preview_last) { 0. } else { 1. };
        moving |= self.compare.step(side, 26., dt, instant);
        let settle = if self.calm { 0.999 } else { 0.86 };
        moving |= self.preview_reveal.fade(show, 0.26, 0.18, dt, instant)
            | self.preview_height.sway(tall, 24., settle, dt, instant);
        if !show && self.preview_reveal.x == 0. && self.live_preview.is_none() {
            // Faded out: nothing of it is kept.
            self.preview_last = None;
            self.preview_lines = Vec::new();
            self.faded_lines = Vec::new();
            self.caret_to = None;
            self.scroll = None
        }
        moving
    }
    /// The text is wrapped once when it changes, not per frame.
    fn take_text(&mut self, instant: bool) {
        let Some(lp) = &self.live_preview else {
            return;
        };
        if self.preview_last.as_ref() == Some(lp) {
            return;
        }
        let was = self
            .preview_last
            .as_ref()
            .map(|last| last.header() == lp.header());
        if lp.header() == "Assistant reply" && was != Some(true) {
            self.reply_age = 0.;
            self.scroll = Some(0);
        }
        self.preview_count = lp.count_label();
        let lines = wrap_preview(&lp.combined(), WRAP.0, usize::MAX);
        let lines = std::mem::replace(&mut self.preview_lines, lines);
        // Another kind of text takes over: an answer after its question, or
        // the other side of a review.
        if was == Some(false) && !instant && self.preview_reveal.x > 0. {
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

    // ---- The head ----

    /// What the head is doing in `mood`, as a tile. Nothing while it only
    /// stands ready.
    pub(super) fn head_signal(&self, mood: Mood) -> Option<Signal> {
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
    /// The state as a tile of lights. It runs on the clocks the head already
    /// keeps, and a voice tile follows the meter the lane follows.
    fn head_tile(&self, c: &Canvas, kind: Signal, x: f32, y: f32, size: f32) {
        let time = match kind {
            // An answer lands once, then is read.
            Signal::Done => self.signal_time(self.reply_age),
            Signal::Attention => self.attention_time(self.icon_time),
            _ => self.signal_time(self.icon_time),
        };
        let level = match kind {
            Signal::Listening | Signal::Speaking if time.is_some() => {
                Self::light_level(self.level(), self.signal.response)
            }
            Signal::Listening | Signal::Speaking => 0.5,
            _ => 0.,
        };
        c.signal(x, y, size, kind, time, level, self.signal);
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
    /// Who keeps the voice company, in a square `size` wide: the marten, the
    /// sphere, or the state's own sign.
    fn companion(&self, c: &Canvas, p: Palette, x: f32, y: f32, size: f32) {
        let live = self.animate && !self.reduced;
        let (from, to, t) = self.moods.views();
        let hue = self.lamp();
        match self.company {
            Companion::Sphere => {
                // It is round to its edge, where the marten has air.
                let (x, y, size) = (x + 3., y + 3., size - 6.);
                let state = |mood| match mood {
                    Mood::Listening => SphereState::Listening,
                    Mood::Speaking => SphereState::Speaking,
                    Mood::Searching => SphereState::Searching,
                    Mood::Thinking => SphereState::Thinking,
                    Mood::Idle => SphereState::Rest,
                };
                let ball = Sphere {
                    state: state(to),
                    from: (!self.moods.settled()).then(|| (state(from), t)),
                    level: self.level(),
                };
                let seconds = self.stepped(self.phase / 6. * self.avatar_tempo);
                c.sphere((x, y), size, ball, live.then_some(seconds), hue, p)
            }
            Companion::Sign if self.signal.enabled => {
                let side = size * 0.8;
                let at = (x + (size - side) / 2., y + (size - side) / 2.);
                for (mood, share) in [(from, 1. - t), (to, t)] {
                    let kind = if self.reviewing {
                        Some(Signal::Attention)
                    } else {
                        self.head_signal(mood)
                    };
                    let share = if self.moods.settled() { t } else { share };
                    if let Some(kind) = kind.filter(|_| share > 0.) {
                        c.fade(share, || self.head_tile(c, kind, at.0, at.1, side))
                    }
                    if self.moods.settled() {
                        break;
                    }
                }
            }
            // The lights are off, so the sign is the state's drawn mark.
            Companion::Sign => c.local(x + size / 2., y + size / 2., 1.6, || {
                if !self.head_mark(c, self.mood, 0., 0.) {
                    c.mark(Mark::Ask(0.42), -10., -10., 20.)
                }
            }),
            Companion::Marten => {
                let mut face = avatar::Expression::default();
                if live {
                    face.add(from, 1. - t);
                    face.add(to, t)
                } else {
                    face = self.mood.into()
                }
                c.avatar(
                    x,
                    y,
                    size,
                    face,
                    if live {
                        self.phase / 6. * self.avatar_tempo
                    } else {
                        0.7
                    },
                    if live { self.level() } else { 0.6 },
                    self.morph.v,
                    hue,
                )
            }
        }
    }
    /// The state's drawn mark, centred on `(x, y)`. A search has none, since
    /// the marten itself turns into the globe. Says whether it drew one.
    pub(super) fn head_mark(&self, c: &Canvas, mood: Mood, x: f32, y: f32) -> bool {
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
                    let left = x - 9. + i as f32 * 4.;
                    c.fill(left, y - h / 2., 2.2, h, 1.1, self.lamp(), 1.)
                }
                return true;
            }
            _ => return false,
        };
        c.mark(mark, x - 10., y - 10., 20.);
        true
    }
    pub(super) fn draw_head(&self, c: &Canvas, p: Palette) {
        let (_own, p) = on_hardware(c, p);
        if self.recording {
            return self.recording_head(c);
        }
        let offset = self.action_offset();
        self.companion(c, p, 74. - offset, 6., 52.);
        if self.reviewing {
            return self.review_head(c, offset);
        }
        let (left, width) = self.lane_bounds();
        // One line says what it is doing. The next takes over from it.
        let (from, to, _) = self.moods.views();
        for mood in [from, to] {
            // Turned back, it goes the way it came.
            let arriving = mood == to;
            let share = self.moods.share(mood);
            let y = if mood == Mood::Idle { 23. } else { 19. };
            c.fade(handover(share, arriving), || {
                c.text(self.mood_label(mood), left, y, 160., 13.5, 1, WHITE)
            });
            if from == to {
                break;
            }
        }
        if self.mood == Mood::Idle && self.is_reply() {
            // The words the question came in, on the line the lane keeps.
            let asked = if self.reply_question.is_empty() {
                "Ask Sable"
            } else {
                self.reply_question.as_str()
            };
            let counted = self.show_word_count && self.connector.is_none();
            let room = if counted { 74. } else { 0. };
            let right = 328. + offset;
            c.text(asked, left, 42., right - left - room, 12., 0, LIGHT);
            if counted {
                c.text_right(&self.preview_count, right - 70., 42., 70., 11., TAB, DIM)
            }
            return c.local(offset, 0., 1., || {
                self.dismiss(c);
                self.primary(c, self.copy_glyph(), self.lamp(), INK);
            });
        }
        if self.can_circle() {
            self.circle_chip(c)
        }
        if self.asking && !self.editing {
            let working = self.moods.share(Mood::Thinking) + self.moods.share(Mood::Searching);
            c.fade(working, || self.answer_steps(c, left + width))
        }
        // The timer keeps a column of its own, level with the actions. Its
        // digits are all one width, so none of them moves as it counts.
        let right = self.timer_right();
        let time = clock(self.elapsed as u32);
        c.text_right(&time, right - 64., 31.5, 64., 13., TAB, LIGHT);
        c.local(left, 41., 1., || self.lane(c, p, width));
        c.local(offset, 0., 1., || self.head_actions(c))
    }
    /// The lane under the state's name: the voice, or work in progress.
    fn lane(&self, c: &Canvas, p: Palette, width: f32) {
        let (t, hue) = (self.phase / 6., self.lamp());
        // With the status lights on, text being finished runs a lane of the
        // same lights. Otherwise a comet crosses the voice's line.
        let lights = if self.signal.enabled {
            self.moods.share(Mood::Thinking)
        } else {
            0.
        };
        c.fade(1. - lights, || {
            self.visualizer(
                c,
                p,
                &avatar::Voice {
                    t,
                    level: self.level().powf(0.72),
                    hue,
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
                c.led_lane(width, self.signal_time(t), hue, self.signal)
            })
        } else if self.mood == Mood::Thinking {
            c.clip(0., -9., width, 18., || c.horizon(t, self.mood, hue, width))
        } else if self.mood == Mood::Searching {
            c.horizon(t, self.mood, hue, width)
        }
    }
    fn head_actions(&self, c: &Canvas) {
        let show = self.actions.x;
        if self.is_reply() {
            self.dismiss(c);
            return self.primary(c, self.copy_glyph(), self.lamp(), INK);
        }
        // Read aloud, an answer can only be stopped. The `×` stands where
        // the primary would.
        c.fade(self.moods.share(Mood::Speaking) * (1. - show), || {
            c.local(44., 0., 1., || self.dismiss(c))
        });
        c.fade(show, || {
            let s = 0.75 + 0.25 * show;
            c.stretch(379., 32., s, s, || {
                self.dismiss(c);
                self.primary(c, Glyph::Check, self.lamp(), INK)
            })
        })
    }
    fn review_head(&self, c: &Canvas, offset: f32) {
        let x = 134. - offset;
        c.text("Review edit", x, 21., 150., 13.5, 1, WHITE);
        if self.copy_only {
            // Says why Apply is missing: the result can only be copied.
            let from = x + c.measure("Review edit", 13.5, 1) + 8.;
            c.text("Copy only", from, 21., 70., 11., 1, AMBER)
        }
        c.text(&self.reply_question, x, 42., 236. - x, 12., 0, LIGHT);
        c.fade(self.preview_reveal.x, || {
            for (key, label, left, w) in self.edit_actions() {
                let primary =
                    key == Control::EditApply || self.copy_only && key == Control::EditCopy;
                let heat = self.heat(key).min(1.);
                let r = c.pill(32.);
                self.button(c, key, (left, 16., w, 32.), r, || {
                    if primary {
                        // The same pearl as the head's primary.
                        let pearl = [(0., 0xffffff, 1.), (1., PEARL, 1.)];
                        c.linear(left, 16., w, 32., r, false, &pearl);
                        c.fill(left, 16., w, 32., r, 0xffffff, heat);
                        return c.text_center(label, left, 31.5, w, 12.5, 1, INK);
                    }
                    c.fill(left, 16., w, 32., r, WHITE, 0.1 + heat * 0.08);
                    if key == Control::EditCancel {
                        // Esc cancels a review from any app.
                        c.text(label, left + 13., 31.5, w - 50., 12.5, 1, WHITE);
                        self.keycap(c, left + w - 36., 23., 29., "Esc")
                    } else {
                        c.text_center(label, left, 31.5, w, 12.5, 1, WHITE)
                    }
                })
            }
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
    /// Circle something on screen for Sable to look at: a sign, which gains
    /// its name where the head has room.
    fn circle_chip(&self, c: &Canvas) {
        let heat = self.heat(Control::CircleReference).clamp(0., 1.);
        let bounds @ (x, y, w, h) = self.circle_bounds();
        self.button(c, Control::CircleReference, bounds, c.pill(h), || {
            let ink = mix(LIGHT, WHITE, heat);
            c.glyph(Glyph::Lasso, x + 5., y + h / 2. - 8., 16., ink);
            let named = ((w - 52.) / 20.).clamp(0., 1.);
            c.fade(named, || {
                c.text("Circle", x + 26., y + h / 2. - 0.5, 44., 12., 1, ink)
            })
        })
    }
    /// How far an answer has come, on the label's line and ending at `right`:
    /// the question, a search once there is one, and the answer. Every mark
    /// stands for something that has happened or is happening now.
    fn answer_steps(&self, c: &Canvas, right: f32) {
        let now = if self.mood == Mood::Searching { 1 } else { 2 };
        let steps = [true, self.searched, true];
        let count = steps.iter().filter(|s| **s).count();
        let hue = self.lamp();
        let mut x = right - (count as f32 * 24. - 14.);
        for n in (0..steps.len()).filter(|n| steps[*n]) {
            let (done, current) = (n < now, n == now);
            if done {
                c.glyph(Glyph::Check, x, 14., 10., hue)
            } else {
                let beat = if self.reduced || !current {
                    0.5
                } else {
                    0.5 + 0.5 * (self.phase * 0.9).sin()
                };
                let (ink, r) = if current {
                    (hue, 2.4 + 0.6 * beat)
                } else {
                    (DIM, 1.8)
                };
                c.dot(x + 5., 19., r, ink, 1.)
            }
            x += 10.;
            if n < 2 {
                let (ink, a) = if done { (hue, 0.6) } else { (WHITE, 0.2) };
                c.fill(x + 3., c.snap(19.), 8., c.px.max(1.), 0., ink, a);
                x += 14.
            }
        }
    }
    /// The quiet `×` beside the primary: its seat lifts under the pointer
    /// and dips while held.
    fn dismiss(&self, c: &Canvas) {
        let hot = self.hover.amount(Control::Close);
        let bounds @ (x, y, w, h) = (340., 15., 34., 34.);
        let r = c.pill(h);
        self.button(c, Control::Close, bounds, r, || {
            c.fill(x, y, w, h, r, WHITE, 0.12 + 0.05 * hot);
            c.glyph(Glyph::Close, x + 9., y + 9., 16., mix(LIGHT, WHITE, hot))
        })
    }
    /// The pearl primary: `glyph` in ink, which turns to `lit` under the
    /// pointer, on a face that glows in `glow` and gives a little when it is
    /// pressed.
    fn primary(&self, c: &Canvas, glyph: Glyph, glow: u32, lit: u32) {
        let hot = self.hover.amount(Control::Accept);
        let held = self.press.amount(Control::Accept);
        let s = 1. + 0.045 * hot - 0.095 * held;
        let (x, y, side) = (384., 15., 34.);
        let mid = (x + side / 2., y + side / 2.);
        c.stretch(mid.0, mid.1, s, s, || {
            let light = (0.32 * hot * self.tint).min(0.75);
            c.glow(mid.0, mid.1 + 2., 27., 24., glow, light);
            let r = c.pill(side);
            let pearl = [(0., 0xffffff, 1.), (1., PEARL, 1.)];
            c.linear(x, y, side, side, r, false, &pearl);
            c.fill(x, y, side, side, r, 0xffffff, hot);
            c.fill(x, y, side, side, r, 0x8a8a96, 0.22 * held);
            c.glyph(glyph, x + 7., y + 7., 20., mix(INK, lit, hot.max(held)))
        })
    }
    /// The lens keeps its own black glass and metal.
    pub(super) fn recording_lens(&self, c: &Canvas) {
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
    fn recording_head(&self, c: &Canvas) {
        let saving = self.recording_saving;
        c.local(98., 32., 1., || self.recording_lens(c));
        let (title, what) = if saving {
            ("Saving clip…", "Finalizing")
        } else {
            ("Recording", "Screen capture")
        };
        c.text(title, 134., 22., 130., 13.5, 1, WHITE);
        c.text(what, 134., 41.5, 130., 12., 0, DIM);
        // The clock keeps its right edge, in digits of one width.
        let time = clock(self.elapsed as u32);
        c.text_right(&time, 246., 31.5, 80., 17., TAB, WHITE);
        self.dismiss(c);
        self.primary(c, Glyph::Stop, CRIMSON, 0xd3283e)
    }

    // ---- The words ----

    /// The text under the head, and the line at its foot.
    pub(super) fn draw_text(&self, c: &Canvas, p: Palette) {
        // What is showing, or what is fading out after the caller cleared
        // it. A text drawn before any update wraps here.
        use std::borrow::Cow;
        let (lp, lines): (&LivePreview, Cow<[String]>) =
            match (&self.live_preview, &self.preview_last) {
                (Some(lp), Some(last)) if lp == last => (lp, Cow::Borrowed(&self.preview_lines)),
                (Some(lp), _) => (lp, Cow::Owned(wrap_preview(&lp.combined(), WRAP.0, WRAP.1))),
                (None, Some(last)) => (last, Cow::Borrowed(&self.preview_lines)),
                (None, None) => return,
            };
        let _ink = c.pale_scope(p.light);
        // Its lines are as wide as the Notch will be, so they wait for it to
        // get there instead of being read with their ends cut off.
        let wide = ((self.surface_size().0 - 410.) / 50.).clamp(0., 1.);
        let come = self.preview_reveal.x.clamp(0., 1.) * wide;
        let settled = self.preview_last.is_none();
        let top = self.size.1.x + 6. * (1. - come);
        c.fade(come, || {
            self.draw_foot(c, p, lp, self.foot_top());
            self.draw_rail(c);
            let room = (self.foot_top() - self.size.1.x).max(0.);
            let _text = c.clip_scope(TEXT_LEFT - 4., self.size.1.x, TEXT_WIDE + 8., room);
            self.draw_lines(c, p, lp, &lines, top + OVER + LEAD / 2., settled)
        })
    }
    fn draw_rail(&self, c: &Canvas) {
        let Some((top, rail, thumb, start, _)) = self.rail() else {
            return;
        };
        // A neutral thumb on a faint rail. The accent stays with the caret
        // and the words still arriving.
        let (x, top) = (476., top - self.drop());
        let held = self.scroll_grab.is_some();
        c.fill(x, top, 3., rail, 1.5, WHITE, 0.09);
        let (w, a) = if held { (4., 0.95) } else { (3., 0.6) };
        c.fill(x, top + start, w, thumb, 1.5, LIGHT, a)
    }
    /// The words themselves. A word arrives out of focus in the accent and
    /// settles into full ink once it is certain. Lines that are full never
    /// move, except to make room at the foot.
    fn draw_lines(
        &self,
        c: &Canvas,
        p: Palette,
        lp: &LivePreview,
        lines: &[String],
        base: f32,
        settled: bool,
    ) {
        let x0 = TEXT_LEFT;
        let turn = self.turn * self.turn * (3. - 2. * self.turn);
        if turn < 1. {
            c.fade(handover(1. - turn, false), || {
                for (i, line) in self.faded_lines.iter().enumerate() {
                    let y = base + i as f32 * LEAD - 5. * turn;
                    c.text(line, x0, y, TEXT_WIDE + 4., TEXT, 0, WHITE)
                }
            })
        }
        if lines.is_empty() {
            let hint = "Words appear here as you speak";
            return c.text(hint, x0, base, TEXT_WIDE, TEXT, 0, p.secondary_ink());
        }
        let old = lp.label == "Original";
        let marks = self.review_marks.words(old);
        // The first line may be on its way in or out, so the text slides by
        // whole lines and one more than fit is drawn.
        let feed = if settled {
            self.first_line() as f32
        } else {
            self.feed.x
        };
        let first = (feed.max(0.) as usize).min(lines.len());
        let last = (first + self.transcript_lines + 1).min(lines.len());
        let committed = lp.text.split_whitespace().count();
        let mut index = lines[..first]
            .iter()
            .map(|l| l.split_whitespace().count())
            .sum::<usize>();
        let remaining = (1. - self.edit_age / 0.18).clamp(0., 1.).powi(2);
        let sweep = (self.edit_age / 0.28).clamp(0., 1.);
        let arriving = c.hot(self.hue, if p.light { 0.95 } else { 0.22 });
        let arriving = self.word(c, arriving);
        let full = if p.light { 0x18141f } else { WHITE };
        let space = c.measure(" ", TEXT, 0);
        let marked = |i: usize| self.reviewing && marks.get(i) == Some(&true);
        let live = lp.streaming && !self.reduced;
        c.fade(handover(turn, true), || {
            for (i, line) in lines[first..last].iter().enumerate() {
                let mut x = x0;
                let slide = (first + i) as f32 - feed;
                let y = base + slide * LEAD + 5. * (1. - turn);
                let mut words = line.split_whitespace();
                while let Some(word) = words.next() {
                    let w = c.measure(word, TEXT, 0);
                    let tentative = index >= committed;
                    let fresh = !self.reduced && index >= self.preview_fresh;
                    let rise = if fresh { remaining } else { 0. };
                    let edited = !tentative
                        && !self.reduced
                        && sweep < 1.
                        && self
                            .preview_edits
                            .iter()
                            .any(|&(a, b)| a <= index && index < b);
                    if marked(index) {
                        // Words changed side by side share one mark, which
                        // the first of them draws.
                        if x == x0 || !marked(index - 1) {
                            let more = words.clone().zip(index + 1..);
                            let more = more.take_while(|(_, i)| marked(*i));
                            let w =
                                more.fold(w, |w, (word, _)| w + space + c.measure(word, TEXT, 0));
                            self.review_mark(c, (x, y, w), old, p)
                        }
                    } else if edited && !self.reviewing {
                        let a = 0.3 * (1. - sweep).sqrt();
                        c.fill(x - 3., y - 10., w + 6., 20., 5., self.hue, a)
                    }
                    let ink = if tentative {
                        arriving
                    } else if fresh && sweep < 1. {
                        mix(arriving, full, sweep)
                    } else {
                        WHITE
                    };
                    c.fade(1. - 0.6 * rise, || {
                        c.text(word, x, y + 2. * rise, w + 2., TEXT, 0, ink)
                    });
                    x += w + space;
                    if word != "…" || self.reviewing {
                        index += 1
                    }
                }
                let end = first + i + 1 == lines.len() && self.scroll.is_none();
                if end && lp.streaming {
                    let x = match self.caret_to {
                        Some((line, _)) if line == self.caret_line && !settled => x0 + self.caret.x,
                        _ => x,
                    };
                    self.draw_caret(c, x.min(x0 + TEXT_WIDE - 3.), y, live)
                }
            }
        })
    }
    /// Where the next word goes. It breathes with the voice.
    fn draw_caret(&self, c: &Canvas, x: f32, y: f32, live: bool) {
        let loud = if live {
            (self.level() * 5.).clamp(0., 1.)
        } else {
            0.
        };
        let pulse = if live {
            0.62 + 0.16 * (self.phase * 0.6).cos() + 0.22 * loud
        } else {
            1.
        };
        if self.dither <= 0. && self.tint > 0. {
            c.glow(x + 1., y, 6. + loud * 3., 12., self.hue, 0.4 * pulse)
        }
        let tall = 17. + 2. * loud;
        c.fill(x, y - tall / 2., 2., tall, 1., self.hue, pulse)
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
    fn review_mark(&self, c: &Canvas, (x, y, w): (f32, f32, f32), removed: bool, p: Palette) {
        let ink = self.review_ink(c, removed);
        c.fill(x - 3., y - 10., w + 6., 20., 5., ink, 0.15);
        let line = c.snap(if removed { y + 1. } else { y + 8. });
        let ink = if p.contrast { WHITE } else { ink };
        if self.dither > 0. {
            let mut points = [(0., 0.); 150];
            let count = ((w / 3.) as usize + 1).min(points.len());
            for (n, point) in points[..count].iter_mut().enumerate() {
                *point = (c.snap(x + 3. * n as f32), line)
            }
            return c.dots(&points[..count], 0.85, ink, 1.);
        }
        let a = if removed { 0.85 } else { 1. };
        c.fill(x, line - 0.6, w, 1.3, 0.6, ink, a)
    }

    // ---- The foot ----

    /// Where the words go, and what can be done with them: one line without
    /// a rule over it.
    fn draw_foot(&self, c: &Canvas, p: Palette, lp: &LivePreview, top: f32) {
        let y = top + FOOT / 2. + 1.;
        if self.fallback_hint {
            let hint = "Using Windows Offline. Download Whisper in Voice & Assistant.";
            let quiet = p.secondary_ink();
            c.text(hint, TEXT_LEFT, top + FOOT + 1., TEXT_WIDE, 11., 0, quiet)
        }
        if self.reviewing {
            return self.review_foot(c, lp, y);
        }
        self.style_choices(c, p, y, &lp.style);
        c.fade((1. - self.style_reveal.x * 1.6).max(0.), || {
            let mut left = TEXT_LEFT + TEXT_WIDE;
            for (item, x) in self.foot() {
                left = x;
                self.foot_item(c, p, lp, item, x, y)
            }
            self.foot_place(c, p, y, left - TEXT_LEFT - 10.)
        })
    }
    fn foot_item(&self, c: &Canvas, p: Palette, lp: &LivePreview, item: Foot, x: f32, y: f32) {
        let (w, quiet) = (item.width(), p.secondary_ink());
        let k = match item {
            Foot::Action(k) => k,
            Foot::HandsFree => {
                c.glyph(Glyph::Lock, x + 4., y - 6.5, 13., quiet);
                return c.text("Hands-free", x + 21., y, 66., 11., 1, quiet);
            }
            Foot::Count => {
                // With nothing after it, it ends under the clock.
                let last = x + w > TEXT_LEFT + TEXT_WIDE;
                let wide = if last { w } else { w - 8. };
                return c.text_right(&self.preview_count, x, y, wide, 11., TAB, quiet);
            }
        };
        let hot = self.heat(k).min(1.);
        let ink = mix(quiet, WHITE, hot);
        let bounds = (x, y - 13., w, 26.);
        let r = c.pill(26.);
        if let Control::History(back) = k {
            let more = if back {
                self.scroll != Some(0)
            } else {
                self.scroll.is_some()
            };
            return self.button(c, k, bounds, r, || {
                c.fade(if more { 1. } else { 0.4 }, || {
                    let sign = if back { Glyph::Up } else { Glyph::Down };
                    c.glyph(sign, x + 6., y - 7., 14., ink)
                })
            });
        }
        let (sign, name) = match k {
            Control::FollowUp => (Glyph::Mic, "Follow up"),
            Control::AskHistory => (Glyph::Clock, "History"),
            _ if lp.style.is_empty() || lp.style == "Clean" => (Glyph::Pencil, "Default"),
            _ => (Glyph::Pencil, lp.style.as_str()),
        };
        self.button(c, k, bounds, r, || {
            // The one that carries the talk on has a seat of its own.
            if k != Control::AskHistory {
                self.plate(c, p, bounds, r, hot)
            }
            c.glyph(sign, x + 9., y - 7., 14., ink);
            let turns = k == Control::VoiceStyle;
            let room = w - 34. - if turns { 14. } else { 0. };
            c.text(name, x + 27., y - 0.5, room, 12., 1, ink);
            if turns {
                c.glyph(Glyph::Down, x + w - 19., y - 5.5, 11., ink)
            }
        })
    }
    /// The leading end: an answer's sources or what became of it, or the app
    /// the words go to.
    fn foot_place(&self, c: &Canvas, p: Palette, y: f32, room: f32) {
        let (x, quiet) = (TEXT_LEFT, p.secondary_ink());
        // What just happened to an answer is said before where it came from.
        let news = self.is_reply()
            && !self.answer_status.is_empty()
            && (self.sources.is_empty() || !self.answer_status.contains("web source"));
        if news {
            return c.text(&self.answer_status, x, y, room, 11.5, 1, quiet);
        }
        let shown = self.source_chips();
        if shown > 0 {
            for (i, (site, _)) in self.sources.iter().take(shown).enumerate() {
                let (left, w) = Self::source_cell(i);
                let k = Control::Source(i);
                self.button(c, k, (left, y - 13., w, 26.), c.pill(26.), || {
                    let ink = mix(quiet, WHITE, self.heat(k).min(1.));
                    c.glyph(Glyph::External, left + 6., y - 6., 12., ink);
                    c.text(site, left + 23., y - 0.5, w - 28., 11.5, 1, ink)
                })
            }
            let more = self.sources.len() - shown;
            if more > 0 {
                let mut digits = *b"+00";
                digits[1] += (more.min(99) / 10) as u8;
                digits[2] += (more.min(99) % 10) as u8;
                if more < 10 {
                    digits.swap(0, 1);
                }
                let text = std::str::from_utf8(&digits[usize::from(more < 10)..]);
                let (left, w) = Self::source_cell(shown - 1);
                c.text(
                    text.unwrap_or_default(),
                    left + w + 4.,
                    y - 0.5,
                    30.,
                    11.,
                    1,
                    quiet,
                )
            }
            return;
        }
        if self.context_badge.is_empty() {
            return;
        }
        let offset = if self.context_badge == "Protected" {
            c.glyph(Glyph::Shield, x, y - 7., 14., quiet);
            20.
        } else if let Some(icon) = &self.context_icon {
            c.image_arc(icon, x, y - 8., 16., 16.);
            23.
        } else {
            0.
        };
        let room = room - offset;
        c.text(
            &self.context_badge,
            x + offset,
            y - 0.5,
            room,
            11.5,
            1,
            quiet,
        )
    }
    /// What an edit changed, and both sides of it in one switch.
    fn review_foot(&self, c: &Canvas, lp: &LivePreview, y: f32) {
        let old = lp.label == "Original";
        let note = self.review_marks.note(old);
        let mut x = TEXT_LEFT;
        if !note.is_empty() {
            // The colour the words above are marked in.
            c.fill(x, y - 4., 7., 7., 2.2, self.review_ink(c, old), 1.);
            x += 14.
        }
        let note = if note.is_empty() { lp.header() } else { note };
        c.text(note, x, y - 0.5, 190., 12., 1, WHITE);
        if self.numbers_changed && lp.label == "Revision" {
            // The one warning on the line keeps a colour of its own.
            let x = x + 12. + c.measure(note, 12., 1);
            let ink = self.word(c, Tone::Fallback.tint(self.hue, c.is_pale()));
            c.glyph(Glyph::Warning, x, y - 7.5, 14., ink);
            c.text("Check numbers", x + 18., y - 0.5, 130., 12., 1, ink)
        }
        let (x, w) = COMPARE;
        let heat = self.heat(Control::EditCompare).min(1.);
        let (at, half) = (self.compare.x.clamp(0., 1.), w / 2.);
        let r = c.pill(26.);
        c.fill(x, y - 13., w, 26., r, WHITE, 0.07 + 0.04 * heat);
        let inner = (r - 2.).max(0.);
        let left = x + 2. + half * at;
        c.fill(
            left,
            y - 11.,
            half - 4.,
            22.,
            inner,
            WHITE,
            0.17 + 0.05 * heat,
        );
        for (label, x, lit) in [("Before", x, 1. - at), ("After", x + half, at)] {
            c.text_center(label, x, y - 0.5, half, 12., 1, mix(LIGHT, WHITE, lit))
        }
    }
    fn style_choices(&self, c: &Canvas, p: Palette, y: f32, selected: &str) {
        let t = self.style_reveal.x;
        c.fade(t, || {
            for (style, x, w) in Self::style_cells() {
                let current = style.label() == selected
                    || (style == CleanupStyle::Clean && matches!(selected, "" | "Clean"));
                let k = Control::ChooseStyle(style);
                let hot = self.heat(k).min(1.);
                let bounds = (x + 1., y - 13., w - 2., 26.);
                self.button(c, k, bounds, c.pill(26.), || {
                    if current {
                        self.plate(c, p, bounds, c.pill(26.), 1.)
                    }
                    let ink = mix(
                        p.secondary_ink(),
                        WHITE,
                        hot.max(f32::from(u8::from(current))),
                    );
                    c.text_center(style.label(), x, y - 0.5, w, 11., 1, ink)
                })
            }
        })
    }
}
/// Small figures that keep their place as they change.
const TAB: u8 = 1 | TABULAR;

#[cfg(test)]
mod tests {
    use super::*;
    use NotchStyle::*;

    fn voice(label: &str, text: &str) -> Island {
        Island {
            state: State::Active,
            live_preview: Some(LivePreview {
                label: label.into(),
                text: text.into(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }
    /// The middle of the foot, and of the head, in the window.
    fn rows(i: &Island) -> (f32, f32) {
        (i.drop() + i.foot_top() + FOOT / 2., i.drop() + 32.)
    }
    /// The middle of what the foot offers for `k`.
    fn place(i: &Island, k: Control) -> f32 {
        let item = i.foot().find(|(item, _)| *item == Foot::Action(k));
        let (item, x) = item.unwrap();
        x + item.width() / 2.
    }

    #[test]
    fn the_foot_follows_a_dictation_and_a_finished_answer() {
        let mut i = voice("Live dictation", "");
        i.live_preview.as_mut().unwrap().streaming = true;
        i.hands_free = true;
        i.update(1., true);
        for hands_free in [true, false] {
            i.hands_free = hands_free;
            let x = place(&i, Control::VoiceStyle);
            assert_eq!(i.control(x, rows(&i).0), Some(Control::VoiceStyle));
        }
        i.style_open = true;
        i.update(0.06, false);
        assert!((0. ..1.).contains(&i.style_reveal.x));
        i.update(1., true);
        assert_eq!(i.style_reveal.x, 1.);
        assert_eq!(Island::style_cells().count(), CleanupStyle::ALL.len());
        for (style, x, w) in Island::style_cells() {
            let k = Some(Control::ChooseStyle(style));
            assert_eq!(i.control(x + w * 0.5, rows(&i).0), k);
        }
        i.editing = true;
        i.update(1., true);
        assert!(!i.style_open);
        assert_eq!(i.strip_action(), None);
        i.editing = false;
        i.mood = Mood::Idle;
        i.live_preview = voice("Assistant reply", "A short answer").live_preview;
        assert_eq!(i.strip_action(), None);
        i.reply_question = "How?".into();
        i.update(1., true);
        for k in [Control::FollowUp, Control::AskHistory] {
            assert_eq!(i.control(place(&i, k), rows(&i).0), Some(k));
        }
    }
    #[test]
    fn answers_start_at_the_top_and_stay_in_reach_after_speech() {
        for lines in 2..=4 {
            let text = "A long answer with enough words for a second page. ".repeat(14);
            let mut i = voice("Assistant reply", &text);
            i.asking = true;
            i.transcript_lines = lines;
            for mood in [Mood::Speaking, Mood::Idle] {
                i.mood = mood;
                i.update(1., true);
                assert_eq!(i.scroll, Some(0));
                let (foot, head) = rows(&i);
                for back in [true, false] {
                    let k = Control::History(back);
                    assert_eq!(i.control(place(&i, k), foot), Some(k));
                }
                assert_eq!(i.control(403., head), Some(Control::Close));
                assert_eq!(i.control(453., head), Some(Control::Accept));
            }
            i.scroll_preview(-f32::MAX);
            assert_eq!(i.scroll, None);
        }
    }
    #[test]
    fn a_review_has_separate_targets() {
        let mut i = voice("Revision", "Example");
        i.reviewing = true;
        i.editing = true;
        i.update(1., true);
        let (foot, head) = rows(&i);
        for (x, y, k) in [
            (270., head, Control::EditCancel),
            (350., head, Control::EditCopy),
            (430., head, Control::EditApply),
            (400., foot, Control::EditCompare),
        ] {
            assert_eq!(i.control(x, y), Some(k));
        }
        i.copy_only = true;
        assert_eq!(i.control(430., head), Some(Control::EditCopy));
    }
    #[test]
    fn the_text_scrolls_by_wheel_rail_and_grab() {
        for style in [HardwareNotch, FloatingPill] {
            let mut i = voice("Live dictation", "");
            i.style = style;
            i.context_badge = "VS Code".into();
            i.update(1., true);
            assert_eq!(i.preview_count, "Listening…");
            assert!(i.hit(41., rows(&i).0));
            i.live_preview.as_mut().unwrap().interim = "Hello ".repeat(80);
            i.update(1., true);
            assert_eq!(i.preview_count, "80 words");
            i.scroll_preview(1.);
            let (rail, h, thumb, start, _) = i.rail().unwrap();
            assert_eq!(
                i.preview_pointer(477., rail + start + thumb / 2., true, true),
                (true, true)
            );
            assert_eq!(
                i.preview_pointer(490., rail - 20., false, true),
                (true, true)
            );
            assert_eq!(i.scroll, Some(0));
            i.preview_pointer(477., rail + h + 20., false, true);
            assert_eq!(i.scroll, None);
            i.preview_pointer(477., rail, false, false);
            assert_eq!(i.scroll_grab, None);
            // Reading back holds its place while more words arrive.
            i.scroll_preview(1.);
            let anchor = i.scroll.unwrap();
            let more = &"More ".repeat(60);
            i.live_preview.as_mut().unwrap().interim.push_str(more);
            i.update(1., true);
            assert_eq!(i.scroll, Some(anchor));
            i.scroll_preview(-50.);
            assert_eq!(i.scroll, None);
            i.mood = Mood::Thinking;
            i.update(1., true);
            assert_eq!(i.control(453., rows(&i).1), None);
        }
    }
    /// The text is on the one body, inside it, at every count of lines.
    #[test]
    fn the_body_holds_its_words() {
        for lines in 1..=6 {
            let mut i = voice("Live dictation", &"word ".repeat(10 * lines));
            i.transcript_lines = 4;
            i.update(1., true);
            let shown = i.preview_lines.len().min(4);
            let (w, h) = i.surface_size();
            assert_eq!((w, h), (OPEN, 64. + text_height(shown)));
            assert!(h <= 244.);
            assert!(i.foot_top() >= 64. + OVER + shown as f32 * LEAD - 0.01);
        }
    }
    #[test]
    fn state_tiles_follow_the_real_state_and_hold_still_when_asked() {
        let mut i = Island::default();
        assert!(!i.signal.enabled && i.dither == 0.);
        for (mood, tile) in [
            (Mood::Listening, Signal::Listening),
            (Mood::Speaking, Signal::Speaking),
            (Mood::Searching, Signal::Searching),
            // Dictated text being finished is written, not thought about.
            (Mood::Thinking, Signal::Writing),
        ] {
            assert_eq!(i.head_signal(mood), Some(tile));
        }
        i.transcribing = Some(VoiceMode::Cloud);
        assert_eq!(i.head_signal(Mood::Thinking), Some(Signal::Uploading));
        i.transcribing = Some(VoiceMode::Local);
        assert_eq!(i.head_signal(Mood::Thinking), Some(Signal::Syncing));
        i.transcribing = None;
        i.asking = true;
        assert_eq!(i.head_signal(Mood::Thinking), Some(Signal::Thinking));
        i.editing = true;
        assert_eq!(i.head_signal(Mood::Thinking), Some(Signal::Writing));
        // Standing ready is not a status.
        assert!(i.head_signal(Mood::Idle).is_none());
        i.live_preview = voice("Assistant reply", "").live_preview;
        assert_eq!(i.head_signal(Mood::Idle), Some(Signal::Done));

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
    #[test]
    fn marks_and_lens_respect_motion() {
        let (r, _) = headless(48, 48).unwrap();
        for scale in [1., 2.] {
            // With classic icons the head draws the one mark of the state.
            let mark = |mood: Mood, label: &str, energy: f32, reduced: bool| {
                let mut i = voice(label, "");
                i.mood = mood;
                i.asking = label != "Live dictation";
                i.energy = Some(energy);
                i.live_preview.as_mut().unwrap().streaming = true;
                i.update(1., true);
                i.update(0.08, reduced);
                let drew = std::cell::Cell::new(false);
                let pixels = r
                    .snapshot(20., 20., scale, |c| {
                        drew.set(i.head_mark(c, mood, 10., 10.))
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
            for (kind, still) in [("Live dictation", &wave), ("Voice Ask", &ask)] {
                let loud = mark(Mood::Listening, kind, 1., true);
                assert_eq!(Some(still), loud.as_ref());
            }
            assert_ne!(
                mark(Mood::Listening, "Live dictation", 0., false),
                mark(Mood::Listening, "Live dictation", 1., false)
            );
            // A search has the globe the avatar turns into, and no second mark.
            assert!(mark(Mood::Searching, "Web Ask", 1., true).is_none());
            assert!(mark(Mood::Thinking, "Voice Ask", 1., true).is_none());
            let lens = |elapsed, reduced, recording_saving| {
                let i = Island {
                    elapsed,
                    reduced,
                    recording_saving,
                    ..Default::default()
                };
                r.snapshot(48., 48., scale, |c| {
                    c.local(24., 24., 1., || i.recording_lens(c))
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
    fn a_recording_and_a_dictation_draw_and_leave() {
        let (r, bounds) = headless(500, 266).unwrap();
        let p = Palette::of(Look::default(), false);
        let drawn = |i: &Island, h: f32| {
            let mut cache = None;
            r.frame(&mut cache, bounds, 1., |c| i.draw(c, p)).unwrap();
            cache.unwrap().has_ink(372., h)
        };
        let mut i = Island {
            state: State::Active,
            recording: true,
            elapsed: 14.,
            ..Default::default()
        };
        i.update(1., true);
        assert_eq!(i.control(351., 32.), Some(Control::Close));
        assert_eq!(i.control(403., 32.), Some(Control::Accept));
        assert!(drawn(&i, 64.));

        let words = LivePreview {
            label: "Live dictation".into(),
            text: "Ship the Sable desktop Phase 2C recorder".into(),
            interim: "and annotation editor".into(),
            style: "Clean".into(),
            streaming: true,
        };
        assert_eq!(
            (words.word_count(), words.count_label()),
            (10, "10 words".into())
        );
        assert!(wrap_preview(&words.combined(), 24, 4).len() >= 2);
        let mut i = voice("", "");
        i.live_preview = Some(words);
        for company in Companion::ALL {
            i.company = *company;
            i.update(1., true);
            assert_eq!(i.preview_reveal.x, 1.);
            assert!(drawn(&i, i.surface_size().1));
        }
        i.live_preview = None;
        i.update(1., true);
        assert_eq!(i.preview_reveal.x, 0.);
        assert!(i.preview_last.is_none() && i.preview_lines.is_empty());
    }
    #[test]
    fn five_filaments_follow_separate_parts_of_the_voice() {
        let mut i = voice("Live dictation", "");
        i.live_preview.as_mut().unwrap().streaming = true;
        for n in 0..5 {
            let mut fft = [0.; 28];
            fft[n * 28 / 5] = 1.;
            i.spectrum = Some(fft);
            i.update(1., false);
            for (j, band) in i.filaments.iter().enumerate() {
                assert!((band.x - if n == j { 1.14 } else { 0.16 }).abs() < 0.002)
            }
        }
    }
}
