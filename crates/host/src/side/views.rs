//! The four views of the open panel, its head and its foot. Recent items come
//! from the existing in-memory indexes. Only the full reader opens an answer
//! file.
use super::live::{flow, short};
use super::*;

/// The views' names, in the order of `SideView::ALL`.
pub(crate) const VIEWS: [&str; 4] = ["Live", "Ask", "Notes", "Tools"];
/// The countdown under the tools.
pub(super) const STRIP: f32 = 64.;
/// The lines of the paper notes are written on, its margin and where its
/// words start.
const RULE: f32 = 24.;
const MARGIN: f32 = 38.;
const WORDS: f32 = 46.;
/// A tool: its tile and the box it answers in.
const TILE: f32 = 40.;
const CELL: f32 = 86.;
/// A line of an answer, and the space round each.
const LINE: f32 = 16.;
const AIR: f32 = 11.;
/// The lengths a countdown starts with in one press, in minutes.
const LENGTHS: [u8; 3] = [5, 15, 25];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Destination {
    Page(usize, Option<u64>),
    Search,
    Shelf,
}
#[derive(Default)]
pub(super) struct Link {
    pub destination: Option<Destination>,
    pub title: String,
    pub detail: String,
    /// A tool's glyph, or what a note rings with.
    pub icon: Option<Glyph>,
    pub starred: bool,
    /// When an answer was given, in milliseconds.
    pub at: u64,
}
/// What keeps a view from having anything to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lack {
    /// Agents are kept out of the Side Notch.
    Hidden,
    /// No app has been connected yet.
    First,
    /// T3 Code does not answer.
    Cut,
    /// Asking needs a key, or a model on this PC.
    Key,
    Model,
}
#[derive(Clone, Copy, PartialEq)]
enum Art {
    Sphere,
    Paper,
    Tile(Glyph),
}
/// A view with nothing in it: what it is for, and the one thing to do.
#[derive(Clone, Copy)]
pub(crate) struct Blank {
    art: Art,
    pub title: &'static str,
    pub line: &'static str,
    /// Where the field below is what to do, there is no button.
    pub act: Option<(Glyph, &'static str)>,
}
impl Blank {
    pub(super) fn height(&self) -> f32 {
        if self.act.is_some() {
            172.
        } else {
            136.
        }
    }
}
/// One view as it is drawn: the one that is there, or the one on its way out.
struct Shown<'a> {
    below: f32,
    view: SideView,
    page: &'a Page,
    links: &'a [Link],
    current: bool,
}

fn line(s: &str) -> String {
    let mut text = String::new();
    for word in s.split_whitespace() {
        if !text.is_empty() {
            text.push(' ')
        }
        text.extend(word.chars().take(180));
        if text.len() >= 180 {
            break;
        }
    }
    text
}
fn recent<'a>(rows: impl Iterator<Item = &'a artifacts::Artifact>, excerpts: bool) -> Vec<Link> {
    rows.filter(|a| answers::native(a))
        .take(24)
        .map(|a| Link {
            title: line(&a.title),
            detail: if excerpts {
                line(&a.text)
            } else {
                String::new()
            },
            starred: a.pinned,
            at: a.at,
            destination: Some(Destination::Page(answers::PAGE, Some(a.id))),
            icon: None,
        })
        .collect()
}
/// How long ago, in as few letters as it takes.
fn ago(at: u64, now: u64) -> live::Short {
    let minutes = now.saturating_sub(at) / 60_000;
    match minutes {
        _ if at == 0 => short(format_args!("")),
        0 => short(format_args!("now")),
        1..60 => short(format_args!("{minutes}m")),
        60..1440 => short(format_args!("{}h", minutes / 60)),
        _ => short(format_args!("{}d", minutes / 1440)),
    }
}
fn when(ms: u64, format: ClockFormat) -> Option<String> {
    use windows::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTimeEx},
    };
    let stamp = ms.checked_add(11_644_473_600_000)?.checked_mul(10_000)?;
    let file = FILETIME {
        dwLowDateTime: stamp as u32,
        dwHighDateTime: (stamp >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut t = SYSTEMTIME::default();
    unsafe {
        FileTimeToSystemTime(&file, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTimeEx(None, &utc, &mut t).ok()?;
    }
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .get(t.wMonth as usize - 1)?;
    Some(format!(
        "{month} {} · {}",
        t.wDay,
        native::clock_text(t.wHour, t.wMinute, format)
    ))
}
pub(super) fn notes(entries: &[notebook::Entry], format: ClockFormat) -> Vec<Link> {
    let mut rows: Vec<_> = entries
        .iter()
        .filter(|n| !n.done && n.timer_ms == 0)
        .collect();
    rows.sort_by_key(|n| (n.due == 0, n.due, std::cmp::Reverse(n.id)));
    rows.into_iter()
        .take(24)
        .map(|n| {
            let (kind, icon) = if n.due == 0 {
                ("Note", None)
            } else if n.alarm {
                ("Alarm", Some(Glyph::Alarm))
            } else {
                ("Reminder", Some(Glyph::Clock))
            };
            let title = line(&n.body);
            let due = when(n.due, format).filter(|_| n.due > 0);
            Link {
                title: if title.is_empty() { kind.into() } else { title },
                detail: due.unwrap_or_default(),
                icon,
                destination: Some(Destination::Page(10, Some(n.id))),
                ..Default::default()
            }
        })
        .collect()
}
pub(super) fn tools() -> Vec<Link> {
    use Destination::*;
    [
        (
            "Search",
            "Find apps, files and actions",
            Glyph::Search,
            Search,
        ),
        (
            "Shelf",
            "Open recent captures and files",
            Glyph::Shelf,
            Shelf,
        ),
        (
            "Start a timer",
            "Choose a duration",
            Glyph::Timer,
            Page(10, Some(0)),
        ),
        (
            "Dictation history",
            "Review or retry a recording",
            Glyph::Wave,
            Page(dictations::PAGE, None),
        ),
        (
            "Memory",
            "Review saved preferences",
            Glyph::Memory,
            Page(12, None),
        ),
        (
            "Voice & Assistant",
            "Models and writing styles",
            Glyph::Mic,
            Page(4, None),
        ),
    ]
    .into_iter()
    .map(|(title, detail, icon, destination)| Link {
        title: title.into(),
        detail: detail.into(),
        icon: Some(icon),
        destination: Some(destination),
        ..Default::default()
    })
    .collect()
}

impl App {
    pub(crate) fn open_side_page(&mut self, view: SideView) {
        let n = &mut self.side_notch;
        let same = n.open && n.view == view;
        if !same {
            n.set_approval(None);
        }
        n.turn_to(view);
        if same {
            n.page.go(0.);
        }
        self.refresh_side_page()
    }
    pub(crate) fn refresh_side_page(&mut self) {
        let lack = self.side_lack();
        let n = &mut self.side_notch;
        n.links = if n.open && self.bar.writable && self.bar.prefs.side_notch {
            match n.view {
                SideView::Live => vec![],
                SideView::Ask => self
                    .bar
                    .shelf
                    .store
                    .as_ref()
                    .map(|s| recent(s.rows(), self.bar.prefs.side_notch_excerpts))
                    .unwrap_or_default(),
                SideView::Notes => notes(&self.notebook.entries, self.bar.prefs.clock_format),
                SideView::Tools => tools(),
            }
        } else {
            vec![]
        };
        n.lack = lack;
        n.notes_revision = self.notebook.revision;
        if n.open && n.grow.x > 0. {
            n.top = Some(n.panel_top());
        }
        n.lay();
        self.side.dirty = true;
    }
    /// What the open view cannot do without. Looked up only while it shows.
    pub(super) fn side_lack(&self) -> Option<Lack> {
        let (n, p) = (&self.side_notch, &self.bar.prefs);
        if !n.open || !self.bar.writable {
            return None;
        }
        match n.view {
            SideView::Live => {
                let status = self.agents.t3_status;
                if !(p.monitor_agents && p.side_notch_agents) {
                    return Some(Lack::Hidden);
                }
                if p.monitor_t3 {
                    return status.starts_with("Unavailable").then_some(Lack::Cut);
                }
                let none =
                    n.items.is_empty() && platform_win::agents::hooks::installed().is_empty();
                none.then_some(Lack::First)
            }
            SideView::Ask => match p.voice_mode {
                VoiceMode::Cloud => (!voice::secrets::has_key()).then_some(Lack::Key),
                // Without a model Ask can still act on the desktop.
                VoiceMode::Local => {
                    let none = p.local_llm_mode == LocalLlmMode::Off && !p.desktop_actions;
                    none.then_some(Lack::Model)
                }
            },
            _ => None,
        }
    }
    pub(super) fn follow_side_link(&mut self, target: Destination) -> Result<()> {
        self.side_notch.open = self.side_notch.pinned;
        match target {
            Destination::Page(tab, id) => self.show_settings_item(Some(tab), id)?,
            Destination::Search => self.open(false)?,
            Destination::Shelf => self.open_shelf(),
        }
        Ok(())
    }
    fn side_retry(&mut self) {
        self.agents.t3 = None;
        self.monitor_agents();
        self.sync_side()
    }
    /// The one thing an empty view offers to do, or the voice in its field.
    pub(super) fn side_act(&mut self) -> Result<()> {
        let n = &mut self.side_notch;
        let blank = n.blank().is_some();
        if blank && n.lack == Some(Lack::Cut) {
            self.side_retry();
            return Ok(());
        }
        let page = |page: usize| Destination::Page(page, None);
        match n.lack.filter(|_| blank) {
            Some(Lack::Hidden) => return self.follow_side_link(page(webview_settings::SIDE_PAGE)),
            Some(Lack::First) => return self.follow_side_link(page(webview_settings::AGENTS_PAGE)),
            Some(Lack::Key | Lack::Model) => return self.follow_side_link(page(4)),
            _ => {}
        }
        n.open = n.pinned;
        match n.view {
            SideView::Live => self.open_dispatch(self.bar.prefs.default_agent_harness),
            SideView::Ask => {
                self.toggle_voice_click(voice::pipeline::Mode::Ask { web_search: false });
                Ok(())
            }
            _ => Ok(()),
        }
    }
    pub(super) fn side_foot(&mut self) -> Result<()> {
        let n = &self.side_notch;
        let page = match n.view {
            SideView::Live if n.cut_off() => {
                self.side_retry();
                return Ok(());
            }
            SideView::Live if n.only_timers() => 10,
            SideView::Live => webview_settings::AGENTS_PAGE,
            SideView::Ask => answers::PAGE,
            SideView::Notes => 10,
            SideView::Tools => webview_settings::SIDE_PAGE,
        };
        self.follow_side_link(Destination::Page(page, None))
    }
}

/// Layout, and the words a screen reader is given.
impl Side {
    /// What `hit` answers within, for reading its targets.
    pub(crate) fn area(&self) -> (f32, f32) {
        (self.width(), self.high)
    }
    fn only_timers(&self) -> bool {
        !self.items.is_empty() && self.items.iter().all(|i| i.tone == Tone::Timer)
    }
    /// Other rows still show while T3 Code does not answer.
    fn cut_off(&self) -> bool {
        self.lack == Some(Lack::Cut) && !self.items.is_empty()
    }
    /// The words of a row as they stand on it: its name, its state, and what
    /// is under it.
    pub(crate) fn row_words(&self, i: usize) -> Option<[String; 3]> {
        if self.view != SideView::Live {
            let link = self.links.get(i)?;
            let state = match self.view {
                SideView::Ask if link.starred => "Starred",
                _ => "",
            };
            return Some([link.title.clone(), state.into(), link.detail.clone()]);
        }
        let item = self.items.get(i)?;
        let state = match item.target {
            Target::Timer(_, due, _) => remaining(due.saturating_sub(self.now_ms)),
            // It says itself how it stands.
            Target::Ask => return Some([item.title.clone(), item.doing.clone(), "Ask".into()]),
            _ => item.tone.word().into(),
        };
        let mut help = String::new();
        let kids = item.kids.iter().map(|k| k.title.as_str());
        let words = [item.wants.as_str(), &item.doing, &item.detail];
        for part in words.into_iter().chain(kids).filter(|s| !s.is_empty()) {
            if !help.is_empty() {
                help.push_str(", ")
            }
            help.push_str(part)
        }
        Some([item.title.clone(), state, help])
    }
    /// What is left on the countdown under the tools.
    pub(crate) fn clock_left(&self) -> Option<String> {
        let (_, due, _) = self.clock?;
        Some(remaining(due.saturating_sub(self.now_ms)))
    }
    /// How many rows the view has over all its pages.
    pub(crate) fn listed(&self) -> usize {
        self.count()
    }
    pub(crate) fn page_heading(&self) -> &'static str {
        match self.view {
            SideView::Live => "Live activity",
            SideView::Ask => "Recent questions",
            SideView::Notes => "Notes & reminders",
            SideView::Tools => "Quick tools",
        }
    }
    pub(crate) fn footer(&self) -> &'static str {
        self.foot_words(self.view).0
    }
    fn foot_words(&self, view: SideView) -> (&'static str, Glyph) {
        match view {
            SideView::Live if self.cut_off() => ("Reconnect T3 Code", Glyph::Restart),
            SideView::Live if self.only_timers() => ("Open Notes", Glyph::External),
            SideView::Live => ("Open Agents", Glyph::External),
            SideView::Ask => ("Open Ask history", Glyph::External),
            SideView::Notes => ("Open Notes & Alerts", Glyph::External),
            SideView::Tools => ("Side Notch settings", Glyph::External),
        }
    }
    pub(crate) fn blank(&self) -> Option<Blank> {
        if self.count() > 0 {
            return None;
        }
        let blank = |art, title, line, act| {
            Some(Blank {
                art,
                title,
                line,
                act,
            })
        };
        match (self.view, self.lack) {
            (SideView::Live, Some(Lack::Hidden)) => blank(
                Art::Tile(Glyph::Hide),
                "Agents are off",
                "Turn them on in Settings",
                Some((Glyph::Gear, "Open Settings")),
            ),
            (SideView::Live, Some(Lack::First)) => blank(
                Art::Tile(Glyph::Agents),
                "No agents connected",
                "Connect an app to see its agents here",
                Some((Glyph::Plus, "Connect an app")),
            ),
            (SideView::Live, Some(Lack::Cut)) => blank(
                Art::Tile(Glyph::Warning),
                "T3 Code isn’t responding",
                "Agents show here once it reconnects",
                Some((Glyph::Restart, "Try again")),
            ),
            (SideView::Live, _) => blank(
                Art::Sphere,
                "Nothing at work",
                "Agents and timers show here",
                Some((Glyph::Plus, "Start a task")),
            ),
            (SideView::Ask, Some(Lack::Key)) => blank(
                Art::Tile(Glyph::Lock),
                "Ask needs a key",
                "Add your OpenRouter key to ask from here",
                Some((Glyph::Plus, "Add a key")),
            ),
            (SideView::Ask, Some(Lack::Model)) => blank(
                Art::Tile(Glyph::Chip),
                "Ask needs a model",
                "Turn on the local server in Voice & Assistant",
                Some((Glyph::Gear, "Open Settings")),
            ),
            (SideView::Ask, _) => blank(
                Art::Sphere,
                "Ask anything",
                "Your answers are kept here",
                None,
            ),
            _ => blank(
                Art::Paper,
                "No notes yet",
                "Write a note below to save it here",
                None,
            ),
        }
    }
    /// The button of an empty view, down from the panel's corner.
    pub(super) fn act_box(&self, blank: &Blank) -> (f32, f32, f32, f32) {
        let words = blank.act.map_or("", |a| a.1);
        let w = (words.chars().count() as f32 * 6.8 + 52.).max(128.).round();
        ((self.panel - w) / 2., HEAD + 130., w, 30.)
    }
    /// The bottom of as many rows as Settings asks for.
    fn budget(&self, page: &Page) -> f32 {
        let last = page.slots.get(self.limit - 1).or(page.slots.last());
        last.map_or(0., |s| s.y + s.h)
    }
    /// Answers. A shorter list leaves room for more of each.
    pub(super) fn lay_answers(&self, page: &mut Page) {
        let slots = self.links.len().clamp(1, self.limit);
        let most = (1 + ((ROWS - slots) * 3) / slots).min(4) as u8;
        let wide = self.panel - 2. * INSET;
        let mut y = 0.;
        for link in &self.links {
            // The time, and a pin beside it, stand at the end of the first line.
            let first = wide - if link.starred { 57. } else { 40. };
            let lines = self.letters.lines(&link.title, (13., 1), (first, wide));
            let lines = lines.min(2);
            let more = match link.detail.as_str() {
                "" => 0,
                words => self.letters.lines(words, (12., 0), (wide, wide)).min(most),
            };
            let h = 2. * AIR + LINE * f32::from(lines + more);
            page.slots.push(Slot {
                x: PLATE,
                y,
                w: self.panel - 2. * PLATE,
                h,
                lines,
                more,
                kids: 0,
            });
            y += h
        }
        page.all = y;
        page.fit(self.budget(page), self.most() - self.below())
    }
    /// Notes, each on as many rules of the paper as it takes.
    pub(super) fn lay_notes(&self, page: &mut Page) {
        let wide = self.panel - WORDS - INSET;
        let mut y = 0.;
        for link in &self.links {
            let lines = self.letters.lines(&link.title, (13., 0), (wide, wide));
            let lines = lines.min(3);
            let more = u8::from(!link.detail.is_empty());
            let h = RULE * f32::from(lines + more);
            page.slots.push(Slot {
                x: PLATE,
                y,
                w: self.panel - 2. * PLATE,
                h,
                lines,
                more,
                kids: 0,
            });
            y += h
        }
        page.all = y;
        page.fit(self.budget(page), self.most() - self.below())
    }
    /// Tools stand three to a row.
    pub(super) fn lay_tools(&self, page: &mut Page) {
        let w = ((self.panel - 2. * PLATE) / 3.).floor();
        let left = (self.panel - 3. * w) / 2.;
        for i in 0..self.links.len() {
            page.slots.push(Slot {
                x: left + w * (i % 3) as f32,
                y: CELL * (i / 3) as f32,
                w,
                h: CELL,
                lines: 1,
                more: 0,
                kids: 0,
            })
        }
        page.all = CELL * self.links.len().div_ceil(3) as f32;
        let rows = CELL * self.limit.div_ceil(3) as f32;
        page.fit(rows, self.most() - STRIP)
    }
    /// The buttons of the countdown under the tools.
    pub(super) fn strip_box(&self, hit: Hit) -> Option<(f32, f32, f32, f32)> {
        if self.view != SideView::Tools {
            return None;
        }
        let mid = self.deep() - FOOT - STRIP + 30.;
        let right = self.panel - PLATE - 10.;
        match (hit, self.clock) {
            (Hit::Halt, Some(_)) => Some((right - 32., mid - 16., 32., 32.)),
            (Hit::Start(minutes), None) => {
                let i = LENGTHS.iter().position(|l| *l == minutes)?;
                let from_right = (LENGTHS.len() - i) as f32;
                Some((right + 6. - 54. * from_right, mid - 14., 48., 28.))
            }
            _ => None,
        }
    }
}

/// Pictures.
impl Side {
    /// The corner of a plate laid in the panel.
    pub(super) fn plate_corner(&self, c: &Canvas) -> f32 {
        c.pill(ROW).min(12.)
    }
    /// The panel's head, its view and its foot.
    pub(super) fn draw_panel(&self, c: &Canvas, look: (Palette, u32), parts: Parts) {
        let (skin, hue) = look;
        let at @ (x, top) = (self.left(), self.crown());
        if parts.still() {
            self.draw_head(c, look, at)
        }
        if let Some(a) = &self.approval {
            if parts.still() {
                a.draw(c, skin, x + PLATE, top + HEAD);
                for (key, (dx, dy, w, h)) in a.buttons() {
                    c.fade(a.opacity(key), || {
                        self.button(
                            c,
                            look,
                            Hit::Review(key),
                            (x + PLATE + dx, top + HEAD + dy, w, h),
                            (key.label(), None),
                            key == island::Review::Cancel,
                        )
                    })
                }
            }
            return;
        }
        let now = Shown {
            below: self.below(),
            view: self.view,
            page: &self.page,
            links: &self.links,
            current: true,
        };
        let past = self.old.as_ref().filter(|_| self.clarity() >= 1.);
        let Some(past) = past else {
            return self.draw_view(c, look, &now, at, parts);
        };
        if !parts.still() {
            return;
        }
        let was = Shown {
            below: past.below,
            view: past.view,
            page: &past.page,
            links: &past.links,
            current: false,
        };
        let area = (x, top + HEAD - 2., self.panel, self.deep() - HEAD + 2.);
        let whole = |c: &Canvas, view: &Shown| {
            let _ink = c.pale_scope(skin.light);
            self.draw_view(c, look, view, at, Parts::Still);
            self.draw_view(c, look, view, at, Parts::Moving)
        };
        c.view_change(
            self.change,
            area,
            self.swap,
            |c| whole(c, &was),
            |c| whole(c, &now),
            hue,
            skin,
        )
    }
    fn draw_head(&self, c: &Canvas, (skin, hue): (Palette, u32), (x, top): (f32, f32)) {
        let dim = skin.secondary_ink();
        let (l, y, w, h) = self.tabs_box();
        let (l, y) = (x + l, top + y);
        let (r, step) = (c.pill(h), w / 4.);
        c.fill(l, y, w, h, r, WHITE, 0.055);
        if skin.contrast || skin.focus {
            let edge = if skin.contrast { 0.8 } else { 0.12 };
            c.ring(l, y, w, h, r, WHITE, edge, c.px)
        }
        // One lozenge travels between the views, and is drawn out on its way.
        let seat = self.seat.x.clamp(-0.05, 3.05);
        let pull = if self.calm { 0. } else { self.seat.v * step };
        let pressed = matches!(self.gave, Some(Hit::View(_)));
        c.lozenge(
            Lozenge {
                x: l + step * seat + 2.,
                y: y + 2.,
                w: step - 4.,
                h: h - 4.,
                r: concentric(r, 2.),
                press: if pressed { self.held.x } else { 0. },
                pull: (pull, 0.),
            },
            hue,
            skin,
        );
        for (i, (&view, label)) in SideView::ALL.iter().zip(VIEWS).enumerate() {
            let left = l + i as f32 * step;
            let lit = view == self.view || self.over == Some(Hit::View(view));
            let ink = if lit { WHITE } else { dim };
            let waits = self.items.iter().any(|r| r.tone == Tone::Waiting);
            let mark = view == SideView::Live && view != self.view && waits;
            let shift = if mark { 5. } else { 0. };
            c.text_center(label, left - shift, y + h / 2., step, 12., 1, ink);
            if mark {
                // What waits is told on every view.
                let wide = c.measure(label, 12., 1);
                let at = left - shift + (step + wide) / 2. + 4.;
                self.cell(c, skin, Tone::Waiting, (at, y + h / 2. - 3.))
            }
        }
        self.draw_pin(c, (skin, hue), (x, top))
    }
    /// Pinned, the pin stands lit in the accent. It dips as it is pressed.
    fn draw_pin(&self, c: &Canvas, (skin, hue): (Palette, u32), (x, top): (f32, f32)) {
        let over = self.over == Some(Hit::Pin);
        let (l, t, w, h) = self.pin_box();
        let (l, t, w, h) = (x + l + 2., top + t + 2., w - 4., h - 4.);
        let s = self.give(Hit::Pin);
        c.stretch(l + w / 2., t + h / 2., s, s, || {
            let r = c.pill(h);
            if self.pinned {
                c.fill(l, t, w, h, r, hue, if over { 0.36 } else { 0.26 });
                c.ring(l, t, w, h, r, hue, 0.6, c.px)
            } else if over {
                c.fill(l, t, w, h, r, WHITE, 0.09)
            }
            let ink = if self.pinned || over {
                WHITE
            } else {
                skin.secondary_ink()
            };
            let play = self.play.filter(|p| p.0 == Hit::Pin);
            let part = play.map_or(0., |p| (p.1 / Moving::Pin.length()).min(1.));
            let at = (l + w / 2. - 8., t + h / 2. - 8.);
            c.moving(Moving::Pin, part, at, 16., ink, self.manner)
        })
    }
    fn draw_view(
        &self,
        c: &Canvas,
        look: (Palette, u32),
        shown: &Shown,
        at: (f32, f32),
        parts: Parts,
    ) {
        let (x, top) = at;
        let empty = match shown.view {
            SideView::Live => self.items.is_empty(),
            _ => shown.links.is_empty(),
        };
        // The view on its way out gives up room with the body it is on.
        let seen = shown.page.seen.min(self.page_room(shown.below));
        let (y, w) = (top + HEAD, self.panel);
        if parts.still() {
            if shown.current {
                self.draw_glow(c, look, at)
            }
            self.draw_foot(c, look, shown, at);
            match shown.view {
                SideView::Tools => self.draw_strip(c, look, at),
                view => {
                    let shut = self.blank().is_some_and(|b| b.act.is_some());
                    if !(shut && shown.current) {
                        self.draw_field(c, look, view, at)
                    }
                }
            }
            if empty {
                if let Some(blank) = self.blank().filter(|_| shown.current) {
                    self.draw_blank(c, look, &blank, (x, y))
                }
            }
        }
        if empty && self.leaving.is_empty() {
            return;
        }
        let _edge = c.clip_scope(x, y, w, seen);
        let from = (x, y - shown.page.scroll.x);
        match shown.view {
            SideView::Live => self.draw_rows(c, look, shown.page, from, parts),
            _ if !parts.still() => return,
            SideView::Ask => self.draw_asked(c, look, shown, from),
            SideView::Notes => self.draw_notes(c, look, shown, from),
            SideView::Tools => self.draw_tools(c, look, shown, from),
        }
        if parts.still() {
            self.draw_place(c, shown.page, (x, y, seen))
        }
    }
    /// Where the rows that show are among all of them, on the free side.
    pub(super) fn draw_place(&self, c: &Canvas, page: &Page, (x, y, seen): (f32, f32, f32)) {
        if !page.over() {
            return;
        }
        let side = if self.right { 2. } else { self.panel - 5. };
        let tall = (seen * page.seen / page.all).max(18.);
        let part = (page.scroll.x / page.rest()).clamp(0., 1.);
        let at = c.snap(y + (seen - tall) * part);
        c.fill(c.snap(x + side), at, 3., tall, 1.5, WHITE, 0.34)
    }
    /// The one light that glides over whatever the pointer is on.
    fn draw_glow(&self, c: &Canvas, (skin, hue): (Palette, u32), (x, top): (f32, f32)) {
        // The row that waits lights its own plate.
        if self.glow.x <= 0. || self.bare {
            return;
        }
        let [l, y, w, h] = self.lit.map(|s| s.x);
        let (l, y) = (x + l, top + y + 1.);
        let r = self.plate_corner(c);
        let s = 1. - 0.018 * self.held.x;
        c.fade(self.glow.x, || {
            c.stretch(l + w / 2., y + h / 2., s, s, || {
                c.selection(l, y, w, h - 2., r, hue, skin)
            })
        })
    }
    /// A button with a word on it, and a glyph before the word.
    pub(super) fn button(
        &self,
        c: &Canvas,
        (skin, hue): (Palette, u32),
        hit: Hit,
        (x, y, w, h): (f32, f32, f32, f32),
        (word, glyph): (&str, Option<Glyph>),
        lead: bool,
    ) {
        let over = self.over == Some(hit);
        let s = self.give(hit);
        let (x, y) = (c.snap(x), c.snap(y));
        c.stretch(x + w / 2., y + h / 2., s, s, || {
            let r = c.pill(h);
            let half = c.px / 2.;
            let (ink, fill, edge) = match (lead, over) {
                (true, false) => (hue, 0.24, 0.7),
                (true, true) => (hue, 0.4, 0.95),
                (false, false) => (WHITE, 0.06, 0.34),
                (false, true) => (WHITE, 0.13, 0.5),
            };
            c.fill(x, y, w, h, r, ink, fill);
            let edge = if skin.contrast { 1. } else { edge };
            c.ring(
                x + half,
                y + half,
                w - c.px,
                h - c.px,
                r - half,
                ink,
                edge,
                c.px,
            );
            let wide = c.measure(word, 12.5, 1);
            let lead = if glyph.is_some() { 20. } else { 0. };
            let left = x + (w - wide - lead) / 2.;
            if let Some(glyph) = glyph {
                c.glyph(glyph, left - 1., y + h / 2. - 7., 14., WHITE)
            }
            c.text(word, left + lead, y + h / 2., wide + 3., 12.5, 1, WHITE)
        })
    }
    fn draw_blank(&self, c: &Canvas, look: (Palette, u32), blank: &Blank, (x, y): (f32, f32)) {
        let (skin, hue) = look;
        let mid = x + self.panel / 2.;
        match blank.art {
            Art::Sphere => {
                let at = (mid - 26., y + 10.);
                c.sphere(at, 52., Sphere::default(), None, hue, skin)
            }
            Art::Paper => self.draw_paper(c, skin, (mid - 20., y + 12.)),
            Art::Tile(glyph) => {
                c.widget_icon(glyph, c.snap(mid - 20.), c.snap(y + 16.), 40., skin, false)
            }
        }
        c.text_center(blank.title, x, y + 82., self.panel, 14., 1, WHITE);
        let dim = skin.secondary_ink();
        let wide = self.panel - 2. * INSET;
        let two = u8::from(c.measure(blank.line, 12., 0) > wide) + 1;
        flow(c, blank.line, (wide, wide), (12., 0), two, |k, line, w| {
            let y = y + 101. + LINE * k as f32;
            c.text_center(line, x + INSET, y, w, 12., 0, dim)
        });
        if let Some((glyph, word)) = blank.act {
            let (l, t, w, h) = self.act_box(blank);
            let at = (x + l, y - HEAD + t, w, h);
            self.button(c, look, Hit::Act, at, (word, Some(glyph)), true)
        }
    }
    /// A sheet of the notes' own paper with nothing on it.
    fn draw_paper(&self, c: &Canvas, skin: Palette, (x, y): (f32, f32)) {
        let (x, y) = (c.snap(x), c.snap(y));
        let edge = if skin.contrast { 0.9 } else { 0.4 };
        c.fill(x, y, 40., 48., 4., WHITE, 0.05);
        c.ring(x, y, 40., 48., 4., WHITE, edge, c.px);
        c.fill(x + 9., y + 1., c.px, 46., 0., self.tint, 0.7);
        for k in 1..5 {
            let y = y + 9.6 * k as f32;
            c.fill(x + 1., c.snap(y), 38., c.px, 0., WHITE, 0.16)
        }
    }
    fn draw_asked(&self, c: &Canvas, (skin, _): (Palette, u32), shown: &Shown, (x, y): (f32, f32)) {
        let dim = skin.secondary_ink();
        let wide = self.panel - 2. * INSET;
        let left = x + INSET;
        for (link, slot) in shown.links.iter().zip(&shown.page.slots) {
            c.fade(self.share(shown.page, slot), || {
                let y = y + slot.y + AIR;
                let time = ago(link.at, self.now_ms);
                let mut beside = c.measure(&time, 11.5, TABULAR);
                c.text_right(&time, left, y + 8., wide, 11.5, TABULAR, dim);
                if link.starred {
                    beside += 17.;
                    c.glyph(Glyph::Pin, left + wide - beside, y + 1.5, 13., dim)
                }
                let first = wide - beside - 8.;
                flow(
                    c,
                    &link.title,
                    (first, wide),
                    (13., 1),
                    slot.lines,
                    |k, line, w| c.text(line, left, y + 8. + LINE * k as f32, w, 13., 1, WHITE),
                );
                if slot.more > 0 {
                    let under = y + 9. + LINE * f32::from(slot.lines);
                    c.excerpt(&link.detail, left, under, wide, 12., slot.more, dim)
                }
            })
        }
    }
    /// Notes are written on ruled paper, one after the other down the page.
    fn draw_notes(
        &self,
        c: &Canvas,
        (skin, hue): (Palette, u32),
        shown: &Shown,
        (x, y): (f32, f32),
    ) {
        let rule = if skin.contrast { 0.5 } else { 0.11 };
        let lines = (shown.page.all / RULE).round() as usize;
        for k in 1..=lines {
            let y = c.snap(y + RULE * k as f32) - c.px;
            c.fill(x + INSET, y, self.panel - 2. * INSET, c.px, 0., WHITE, rule)
        }
        // The margin runs down the whole sheet.
        let all = shown.page.all;
        c.fill(c.snap(x + MARGIN), y, c.px, all, 0., hue, 0.6);
        let dim = skin.secondary_ink();
        for (link, slot) in shown.links.iter().zip(&shown.page.slots) {
            c.fade(self.share(shown.page, slot), || {
                let (y, left) = (y + slot.y, x + WORDS);
                let wide = self.panel - WORDS - INSET;
                flow(
                    c,
                    &link.title,
                    (wide, wide),
                    (13., 0),
                    slot.lines,
                    |k, line, w| {
                        let y = y + RULE * k as f32 + RULE / 2. + 1.;
                        c.text(line, left, y, w, 13., 0, WHITE)
                    },
                );
                if let Some(icon) = link.icon {
                    c.glyph(icon, x + INSET + 2., y + 5., 14., dim)
                } else {
                    let r = if skin.dither > 0. { 0. } else { 2. };
                    let at = (c.snap(x + INSET + 7.), c.snap(y + 11.));
                    c.fill(at.0, at.1, 4., 4., r, dim, 0.9)
                }
                if slot.more > 0 {
                    let y = y + RULE * f32::from(slot.lines) + RULE / 2. + 1.;
                    let ink = Tone::Timer.ink(skin.light, 0);
                    c.text(&link.detail, left, y, wide, 12., TABULAR, ink)
                }
            })
        }
    }
    fn draw_tools(&self, c: &Canvas, (skin, _): (Palette, u32), shown: &Shown, (x, y): (f32, f32)) {
        let dim = skin.secondary_ink();
        for (i, (link, slot)) in shown.links.iter().zip(&shown.page.slots).enumerate() {
            let Some(icon) = link.icon else { continue };
            c.fade(self.share(shown.page, slot), || {
                let (l, y) = (x + slot.x, y + slot.y);
                let over = shown.current && self.over == Some(Hit::Row(i));
                // The glyph plays once as the pointer arrives.
                let play = self.play.filter(|p| shown.current && p.0 == Hit::Row(i));
                let pose = play.map_or((0., 0.), |(_, t)| {
                    ((t.min(1.) * std::f32::consts::PI).sin().max(0.), t)
                });
                let at = (c.snap(l + (slot.w - TILE) / 2.), c.snap(y + 9.));
                c.widget_pose(icon, at.0, at.1, TILE, skin, pose);
                let ink = if over { WHITE } else { dim };
                let wide = slot.w - 6.;
                let two = u8::from(c.measure(&link.title, 11.5, 1) > wide) + 1;
                flow(
                    c,
                    &link.title,
                    (wide, wide),
                    (11.5, 1),
                    two,
                    |k, line, w| {
                        let y = y + 60. + 13. * k as f32;
                        c.text_center(line, l + 3., y, w, 11.5, 1, ink)
                    },
                )
            })
        }
    }
    /// The countdown: what is left on it, or the lengths it can start with.
    fn draw_strip(&self, c: &Canvas, look: (Palette, u32), (x, top): (f32, f32)) {
        let skin = look.0;
        let y = top + self.deep() - FOOT - STRIP;
        let r = self.plate_corner(c);
        let (l, t) = (c.snap(x + PLATE), c.snap(y + 2.));
        let w = self.panel - 2. * PLATE;
        c.fill(l, t, w, 56., r, WHITE, 0.045);
        if skin.contrast || skin.focus {
            let edge = if skin.contrast { 0.8 } else { 0.12 };
            c.ring(l, t, w, 56., r, WHITE, edge, c.px)
        }
        let mid = t + 28.;
        let amber = Tone::Timer.ink(skin.light, 0);
        let gauge = |value: f32, r: f32| RingGauge {
            x: c.snap(l + 28.),
            y: c.snap(mid),
            r,
            width: 4.,
            value,
            done: 0.,
        };
        let Some((_, due, total)) = self.clock else {
            c.glyph(Glyph::Timer, c.snap(l + 15.), c.snap(mid - 11.), 22., WHITE);
            for minutes in LENGTHS {
                let hit = Hit::Start(minutes);
                if let Some((bx, by, bw, bh)) = self.strip_box(hit) {
                    let word = short(format_args!("{minutes} min"));
                    let at = (x + bx, top + by, bw, bh);
                    self.button(c, look, hit, at, (&word, None), false)
                }
            }
            return;
        };
        let share = self.arc(due, total) as f32 / ARC;
        c.ring_gauge(gauge(share, 15.), None, amber, skin);
        let mut buf = [0u8; 16];
        let rest = remaining_str(due.saturating_sub(self.now_ms), &mut buf);
        let (left, room) = (l + 58., w - 58. - 46.);
        if self.points && c.points_fit(21.) && c.matrix_width(rest, 21.) <= room {
            c.matrix_text(rest, c.snap(left), c.snap(mid - 10.5), 21., WHITE, None)
        } else {
            c.text(rest, left, mid, room, 26., 1 | TABULAR, WHITE)
        }
        if let Some((bx, by, bw, bh)) = self.strip_box(Hit::Halt) {
            let (bx, by) = (x + bx + 1., top + by + 1.);
            let (bw, bh) = (bw - 2., bh - 2.);
            let over = self.over == Some(Hit::Halt);
            let s = self.give(Hit::Halt);
            c.stretch(bx + bw / 2., by + bh / 2., s, s, || {
                let r = c.pill(bh);
                c.fill(bx, by, bw, bh, r, WHITE, if over { 0.16 } else { 0.08 });
                c.ring(bx, by, bw, bh, r, WHITE, 0.34, c.px);
                c.glyph(Glyph::Stop, bx + 8., by + 8., 14., WHITE)
            })
        }
    }
    /// How much of a row is inside the page. One that is only partly there
    /// is on its way in or out, and is as faint.
    pub(super) fn share(&self, page: &Page, slot: &Slot) -> f32 {
        let (from, to) = (page.scroll.x, page.scroll.x + page.seen);
        let inside = (slot.y + slot.h).min(to) - slot.y.max(from);
        let part = (inside / slot.h.min(page.seen).max(1.)).clamp(0., 1.);
        if part >= 0.99 {
            1.
        } else {
            part * part
        }
    }
    fn draw_foot(
        &self,
        c: &Canvas,
        (skin, _): (Palette, u32),
        shown: &Shown,
        (x, top): (f32, f32),
    ) {
        let y = top + self.deep() - FOOT;
        let dim = skin.secondary_ink();
        let pages = shown.page.over();
        let over = shown.current && self.over == Some(Hit::Foot);
        let (mut word, glyph) = self.foot_words(shown.view);
        let mut ink = if over { WHITE } else { dim };
        // A tool under the pointer says what it does.
        if let Some(Hit::Row(i)) = self.over.filter(|_| shown.view == SideView::Tools) {
            if let Some(link) = shown.links.get(i) {
                word = &link.detail;
                ink = WHITE
            }
        }
        let field = self.field().filter(|_| shown.current);
        if field.is_some_and(|f| f.failed) {
            word = "Couldn’t save the note";
            ink = Tone::Failed.ink(skin.light, 0)
        }
        let taken = if pages { 78. } else { 30. };
        let room = self.panel - 2. * INSET - taken + 14.;
        c.text(word, x + INSET, y + 20., room, 12., 1, ink);
        if !pages {
            let at = x + self.panel - INSET - 14.;
            return c.glyph(glyph, at, y + 13., 14., ink);
        }
        for hit in [Hit::Previous, Hit::Next] {
            let next = hit == Hit::Next;
            let page = shown.page;
            let on = if next {
                page.to < page.rest() - 0.5
            } else {
                page.to > 0.5
            };
            let (l, t, w, h) = self.pager_box(next);
            let (l, t) = (x + l + 1., top + t + 1.);
            let (w, h) = (w - 2., h - 2.);
            let over = on && shown.current && self.over == Some(hit);
            let s = self.give(hit);
            c.stretch(l + w / 2., t + h / 2., s, s, || {
                if over {
                    c.fill(l, t, w, h, c.pill(h), WHITE, 0.12)
                }
                let glyph = if next { Glyph::Down } else { Glyph::Up };
                c.fade(if on { 1. } else { 0.3 }, || {
                    c.glyph(glyph, l + 6., t + 6., 16., if over { WHITE } else { dim })
                })
            })
        }
    }
}

#[cfg(test)]
pub(super) fn preview(view: SideView) -> Vec<Link> {
    match view {
        SideView::Live => vec![],
        SideView::Tools => tools(),
        SideView::Ask => [
            (
                "Where is the review?",
                "Meet in Studio B at 10 AM. Bring the latest print samples.",
                4,
            ),
            (
                "What changed in the build?",
                "The export now includes captions and a separate audio track.",
                52,
            ),
            (
                "Which font did we pick?",
                "Source Serif for the headings.",
                190,
            ),
            (
                "What still needs approval before the printer can start?",
                "The cover and the title page.",
                2900,
            ),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (q, a, minutes))| Link {
            title: q.into(),
            detail: a.into(),
            starred: i == 1,
            at: 1_000_000_000 - minutes * 60_000,
            destination: Some(Destination::Page(11, None)),
            icon: None,
        })
        .collect(),
        SideView::Notes => notes(
            &[
                notebook::Entry {
                    id: 1,
                    body: "Call the printer".into(),
                    due: 1_800_000_000_000,
                    ..Default::default()
                },
                notebook::Entry {
                    id: 2,
                    body: "Bring the paper samples".into(),
                    ..Default::default()
                },
                notebook::Entry {
                    id: 3,
                    body: "Try a narrower margin on the left pages, and ask about the thread"
                        .into(),
                    ..Default::default()
                },
            ],
            ClockFormat::Hour12,
        ),
    }
}

#[test]
fn private_history_and_reminder_order() {
    let a:artifacts::Artifact=serde_json::from_value(serde_json::json!({"id":7,"kind":"Note","at":5,"title":"Where?","text":"Room\n12","pinned":true})).unwrap();
    let imported = artifacts::Artifact {
        source_key: Some("external".into()),
        ..a.clone()
    };
    let text = artifacts::Artifact {
        kind: artifacts::Kind::Text,
        ..a.clone()
    };
    let hidden = recent([&text, &imported, &a].into_iter(), false);
    assert_eq!(hidden.len(), 1);
    assert_eq!(hidden[0].destination, Some(Destination::Page(11, Some(7))));
    // With excerpts off, nothing of the answer is there.
    assert!(hidden[0].starred && hidden[0].detail.is_empty());
    let shown = recent(std::iter::repeat_n(&a, 30), true);
    assert_eq!(shown.len(), 24);
    assert_eq!(shown[0].detail, "Room 12");
    let rows = notes(
        &[
            notebook::Entry {
                id: 1,
                ..Default::default()
            },
            notebook::Entry {
                id: 2,
                done: true,
                ..Default::default()
            },
            notebook::Entry {
                id: 3,
                due: 300,
                timer_ms: 3,
                ..Default::default()
            },
            notebook::Entry {
                id: 4,
                due: 600,
                ..Default::default()
            },
            notebook::Entry {
                id: 5,
                due: 400,
                ..Default::default()
            },
            notebook::Entry {
                id: 6,
                ..Default::default()
            },
        ],
        ClockFormat::Hour24,
    );
    assert_eq!(
        rows.iter().map(|l| l.destination).collect::<Vec<_>>(),
        [5, 4, 6, 1].map(|id| Some(Destination::Page(10, Some(id))))
    );
    assert!(rows[0].detail.contains(':') && rows[2].detail.is_empty());
}
#[test]
fn an_answer_says_how_long_ago_it_was_in_a_word() {
    let now = 10 * 86_400_000;
    for (before, words) in [
        (10_000, "now"),
        (300_000, "5m"),
        (7_300_000, "2h"),
        (3 * 86_400_000, "3d"),
    ] {
        assert_eq!(&*ago(now - before, now), words)
    }
    assert_eq!(&*ago(0, now), "")
}
