//! Extra pages for the expanded Side Notch. Recent items come from the
//! existing in-memory indexes. Only the full reader opens an answer file.
use super::*;

/// The views' names, in the order of `SideView::ALL`.
pub(crate) const VIEWS: [&str; 4] = ["Live", "Ask", "Notes", "Tools"];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Destination {
    Page(usize, Option<u64>),
    Search,
    Shelf,
}

pub(super) struct Link {
    pub destination: Destination,
    title: String,
    detail: String,
    icon: Glyph,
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
            detail: if excerpts && !a.text.is_empty() {
                line(&a.text)
            } else if a.pinned {
                "Starred · Open answer".into()
            } else {
                "Open answer".into()
            },
            icon: if a.pinned { Glyph::Pin } else { Glyph::Reply },
            destination: Destination::Page(answers::PAGE, Some(a.id)),
        })
        .collect()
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
fn notes(entries: &[notebook::Entry], format: ClockFormat) -> Vec<Link> {
    let mut rows: Vec<_> = entries
        .iter()
        .filter(|n| !n.done && n.timer_ms == 0)
        .collect();
    rows.sort_by_key(|n| (n.due == 0, n.due, std::cmp::Reverse(n.id)));
    rows.into_iter()
        .take(24)
        .map(|n| {
            let (kind, icon) = if n.due == 0 {
                ("Note", Glyph::Memo)
            } else if n.alarm {
                ("Alarm", Glyph::Alarm)
            } else {
                ("Reminder", Glyph::Clock)
            };
            let title = line(&n.body);
            let detail = if n.due == 0 {
                kind.into()
            } else {
                when(n.due, format)
                    .map(|s| format!("{kind} · {s}"))
                    .unwrap_or_else(|| kind.into())
            };
            Link {
                title: if title.is_empty() { kind.into() } else { title },
                detail,
                icon,
                destination: Destination::Page(10, Some(n.id)),
            }
        })
        .collect()
}

fn tools() -> Vec<Link> {
    use Destination::*;
    [
        (
            "Search",
            "Find apps, files and actions",
            Glyph::Search,
            Search,
        ),
        (
            "File Shelf",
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
        icon,
        destination,
    })
    .collect()
}

impl App {
    pub(super) fn open_side_page(&mut self, view: SideView) {
        let n = &mut self.side_notch;
        n.top = n.open.then(|| n.panel_top());
        if n.open && n.view != view {
            n.page_in = Spring::new(0.);
        }
        n.open = true;
        n.view = view;
        n.offset = 0;
        self.refresh_side_page()
    }

    pub(crate) fn refresh_side_page(&mut self) {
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
        n.notes_revision = self.notebook.revision;
        if n.open {
            n.top = Some(n.panel_top());
        }
        n.clamp_page();
        n.pressed = None;
        n.over = None;
        n.glow = Spring::new(0.);
        self.side.dirty = true;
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
}

impl Side {
    // A shorter page leaves room for the replies, up to four lines each.
    // Compute it from the same row budget as Live to keep every control on screen.
    pub(super) fn detail_lines(&self, slot: usize) -> u8 {
        if self.view != SideView::Ask {
            return 1;
        }
        let Some(link) = self.links.get(self.offset + slot) else {
            return 1;
        };
        let slots = self.count().clamp(1, self.limit);
        let max = (1 + ((ROWS - slots) * 3) / slots).min(4);
        let cols = ((self.panel - 86.) / 6.) as usize;
        link.detail.chars().count().div_ceil(cols).clamp(1, max) as u8
    }
    pub(super) fn row_height(&self, slot: usize) -> f32 {
        ROW + (self.detail_lines(slot) - 1) as f32 * 16.
    }
    pub(super) fn row_offset(&self, slot: usize) -> f32 {
        (0..slot.min(self.limit)).map(|i| self.row_height(i)).sum()
    }
    pub(super) fn clamp_page(&mut self) {
        self.offset = (self.offset.min(self.count().saturating_sub(1)) / self.limit) * self.limit;
    }
    pub(super) fn page_by(&mut self, next: bool) {
        let old = self.offset;
        if next {
            self.offset += self.limit
        } else {
            self.offset = self.offset.saturating_sub(self.limit)
        }
        self.clamp_page();
        if self.offset != old {
            self.page_in = Spring::new(0.);
            self.glow = Spring::new(0.);
        }
    }
    /// What `hit` answers within, for reading its targets.
    pub(crate) fn area(&self) -> (f32, f32) {
        (self.width(), H)
    }
    /// The words of a row as they stand on it: its name, its state, and what
    /// is under it.
    pub(crate) fn row_words(&self, i: usize) -> Option<[String; 3]> {
        if self.view != SideView::Live {
            let link = self.links.get(i)?;
            return Some([link.title.clone(), String::new(), link.detail.clone()]);
        }
        let item = self.items.get(i)?;
        let state = match item.target {
            Target::Timer(_, due, _) => remaining(due.saturating_sub(self.now_ms)),
            _ => item.tone.word().into(),
        };
        Some([item.title.clone(), state, item.detail.clone()])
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
    pub(crate) fn footer(&self) -> (&'static str, usize) {
        match self.view {
            SideView::Ask => ("Open Ask history", answers::PAGE),
            SideView::Notes => ("Open Notes & Alerts", 10),
            SideView::Tools => ("Side Notch settings", webview_settings::SIDE_PAGE),
            SideView::Live
                if !self.items.is_empty() && self.items.iter().all(|i| i.tone == Tone::Timer) =>
            {
                ("Open Notes", 10)
            }
            SideView::Live => ("Open Agents", webview_settings::AGENTS_PAGE),
        }
    }
    pub(super) fn draw_tabs(&self, c: &Canvas, skin: Palette, hue: u32, x: f32, top: f32) {
        let (l, y, w) = (x + 8., top + 38., self.panel - 16.);
        let step = w / 4.;
        let dim = skin.secondary_ink();
        c.fill(l, y, w, 31., c.pill(31.), WHITE, 0.045);
        c.ring(l, y, w, 31., c.pill(31.), WHITE, 0.08, c.px);
        // One plate slides between the views. The further it is drawn out on
        // the way, the flatter it gets, as in the Hub.
        let out = (self.seat.v.abs() * 0.9).min(7.);
        let (tall, wide) = (27. - out * 0.6, step - 4. + out);
        let left = l + 2. + step * self.seat.x - out / 2.;
        let left = left.clamp(l + 2., l + w - 2. - wide);
        c.selection(
            left,
            y + 15.5 - tall / 2.,
            wide,
            tall,
            c.pill(tall),
            hue,
            skin,
        );
        for (i, (&view, label)) in SideView::ALL.iter().zip(VIEWS).enumerate() {
            let left = l + i as f32 * step;
            let selected = view == self.view;
            let hovered = self.over == Some(Hit::View(view));
            if hovered && !selected {
                c.fill(left + 2., y + 2., step - 4., 27., c.pill(27.), WHITE, 0.08);
            }
            let waiting = view == SideView::Live
                && !selected
                && self.items.iter().any(|r| r.tone == Tone::Waiting);
            let badge = if waiting { 14. } else { 0. };
            c.text_center(
                label,
                left,
                y + 15.5,
                step - badge,
                11.5,
                1,
                if selected || hovered { WHITE } else { dim },
            );
            if waiting {
                let icon = left + (step - badge) * 0.5 + 14.;
                c.emblem(AgentStatus::Waiting, icon, y + 8.5, 14., None, true);
            }
        }
    }
    /// A view with nothing in it: what will show here, and the one thing to
    /// do about it.
    pub(crate) fn empty(&self) -> (Glyph, &'static str, &'static str, Glyph, &'static str) {
        match self.view {
            SideView::Live => (
                Glyph::Agents,
                "Nothing at work",
                "Agents and timers show here",
                Glyph::Plus,
                "Start a task",
            ),
            SideView::Ask => (
                Glyph::Reply,
                "No saved answers",
                "What you ask is kept here",
                Glyph::Mic,
                "Ask Sable",
            ),
            SideView::Notes => (
                Glyph::Memo,
                "No notes or alerts",
                "Notes, alarms and reminders",
                Glyph::Pencil,
                "Add a note",
            ),
            SideView::Tools => (
                Glyph::Search,
                "No tools",
                "Find anything in Search",
                Glyph::Search,
                "Open Search",
            ),
        }
    }
    pub(super) fn draw_empty(&self, c: &Canvas, skin: Palette, hue: u32, x: f32, top: f32) {
        let (icon, title, line, glyph, action) = self.empty();
        let (mid, y) = (x + self.panel / 2., top + HEAD);
        c.glow(mid, y + 27., 46., 28., hue, 0.12);
        c.widget_icon(icon, mid - 18., y + 8., 36., skin, false);
        c.text_center(title, x, y + 63., self.panel, 13.5, 1, WHITE);
        let dim = skin.secondary_ink();
        c.text_center(line, x, y + 82., self.panel, 11.5, 0, dim);
        let (l, t, w, h) = self.act_bounds();
        let (l, t, r) = (x + l, top + t, c.pill(h));
        let hot = self.over == Some(Hit::Act);
        let s = self.give(Hit::Act);
        c.stretch(l + w / 2., t + h / 2., s, s, || {
            c.fill(l, t, w, h, r, hue, if hot { 0.34 } else { 0.2 });
            c.ring(l, t, w, h, r, hue, if hot { 0.6 } else { 0.38 }, c.px);
            let span = c.measure(action, 12., 1);
            let start = l + (w - span - 20.) / 2.;
            c.glyph(glyph, start, t + h / 2. - 7.5, 15., WHITE);
            c.text(action, start + 20., t + h / 2., span + 4., 12., 1, WHITE)
        })
    }
    pub(super) fn draw_links(&self, c: &Canvas, skin: Palette, x: f32, top: f32) {
        let dim = skin.secondary_ink();
        for (i, link) in self
            .links
            .iter()
            .skip(self.offset)
            .take(self.limit)
            .enumerate()
        {
            let y = top + HEAD + self.row_offset(i);
            let hot = self.over == Some(Hit::Row(i + self.offset));
            let lift = if hot && self.micro && !self.still {
                self.glow.x
            } else {
                0.
            };
            let size = 28. + 2. * lift;
            let (l, t) = (x + ICON - size / 2., y + 24. - size / 2.);
            c.widget_icon(link.icon, l, t, size, skin, false);
            let width = self.panel - TEXT - INSET - if hot { 18. } else { 0. };
            c.text(&link.title, x + TEXT, y + 16., width, 13., 1, WHITE);
            c.excerpt(
                &link.detail,
                x + TEXT,
                y + 32.5,
                width,
                11.5,
                self.detail_lines(i),
                dim,
            );
            if hot {
                // It comes in from the left as the row lights up.
                let at = x + self.panel - INSET - 14. - 3. * (1. - self.glow.x);
                c.glyph(Glyph::Right, at, y + 17., 14., dim);
            }
        }
    }
    pub(super) fn draw_footer(&self, c: &Canvas, skin: Palette, hue: u32, x: f32, y: f32) {
        let pages = self.count().div_ceil(self.limit);
        let dim = skin.secondary_ink();
        let width = self.panel;
        let end = x + width;
        c.text(
            self.footer().0,
            x + INSET,
            y + 21.,
            width - if pages > 1 { 127. } else { 54. },
            12.,
            1,
            WHITE,
        );
        if pages <= 1 {
            c.glyph(Glyph::External, end - INSET - 15., y + 13.5, 15., dim);
            return;
        }
        let page = self.offset / self.limit + 1;
        c.text_right(
            &format!("{page}/{pages}"),
            end - 108.,
            y + 21.,
            39.,
            11.,
            0,
            dim,
        );
        for (hit, icon, left, enabled) in [
            (Hit::Previous, Glyph::Left, end - 66., page > 1),
            (Hit::Next, Glyph::Right, end - 36., page < pages),
        ] {
            let hot = enabled && self.over == Some(hit);
            c.fill(
                left,
                y + 8.,
                26.,
                26.,
                c.pill(26.),
                if hot { hue } else { WHITE },
                if hot { 0.22 } else { 0.06 },
            );
            c.fade(if enabled { 1. } else { 0.28 }, || {
                c.glyph(icon, left + 6., y + 14., 14., if hot { WHITE } else { dim })
            });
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
            ),
            (
                "What changed in the build?",
                "The export now includes captions and a separate audio track.",
            ),
            ("Which font did we pick?", "Source Serif for the headings."),
            (
                "What still needs approval?",
                "The cover and the title page.",
            ),
        ]
        .into_iter()
        .map(|(q, a)| Link {
            title: q.into(),
            detail: a.into(),
            icon: Glyph::Reply,
            destination: Destination::Page(11, None),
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
                    body: "Try a narrower margin".into(),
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
    assert_eq!(hidden[0].destination, Destination::Page(11, Some(7)));
    assert_eq!(hidden[0].detail, "Starred · Open answer");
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
        [5, 4, 6, 1].map(|id| Destination::Page(10, Some(id)))
    );
    assert!(rows[0].detail.contains(':'));
}
