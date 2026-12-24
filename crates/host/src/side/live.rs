//! Live: what is at work now, a row for each thing. A row says what state it
//! is in, what it is called, what it is doing and for how long. The one that
//! needs the owner comes first, on a plate of its own with its answers on it.
use super::*;
use std::fmt::Write as _;

/// What a row takes for another line of words, for a sub-agent, for the
/// progress of a research and for its buttons.
const LINE: f32 = 16.;
const KID: f32 = 20.;
const STEPS: f32 = 12.;
const ANSWER: f32 = 44.;
/// The most lines a request takes, and the most sub-agents named one by one.
const WANTS: u8 = 2;
const KIDS: usize = 3;

/// A sub-agent still at work.
#[derive(Clone, Debug, PartialEq)]
pub struct Kid {
    pub tone: Tone,
    pub title: String,
}
/// Which part of a view to draw. What moves on its own lies over what stands
/// still, so it can be drawn again without the rest.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Parts {
    Still,
    Moving,
}
impl Parts {
    pub fn still(self) -> bool {
        self == Self::Still
    }
    pub fn moving(self) -> bool {
        self == Self::Moving
    }
}
/// Words written without the heap: a time, or a count.
#[derive(Default)]
pub(super) struct Short([u8; 24], usize);
impl std::fmt::Write for Short {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let end = self.1 + s.len();
        let room = self.0.get_mut(self.1..end).ok_or(std::fmt::Error)?;
        room.copy_from_slice(s.as_bytes());
        self.1 = end;
        Ok(())
    }
}
impl std::ops::Deref for Short {
    type Target = str;
    fn deref(&self) -> &str {
        std::str::from_utf8(&self.0[..self.1]).unwrap_or("")
    }
}
pub(super) fn short(words: std::fmt::Arguments) -> Short {
    let mut out = Short::default();
    let _ = out.write_fmt(words);
    out
}
/// How long something has gone on. Seconds say nothing here and turn too
/// fast, so the first minute has no time.
fn lasted(seconds: u64) -> Option<Short> {
    let (h, m) = (seconds / 3600, seconds / 60);
    Some(match (h, m) {
        (_, 0) => return None,
        (0, m) => short(format_args!("{m}m")),
        (h, m) if h < 24 => short(format_args!("{h}h {:02}m", m % 60)),
        (h, _) => short(format_args!("{}d", h / 24)),
    })
}

impl Side {
    /// The row waits for the owner, and has a plate with its answers on it.
    pub(super) fn asks(item: &Item) -> bool {
        item.tone == Tone::Waiting && matches!(item.target, Target::Agent(_))
    }
    /// Seconds a row's time counts from, where it shows one.
    fn elapsed(&self, item: &Item) -> Option<Short> {
        let counts = matches!(item.tone, Tone::Working | Tone::Waiting)
            && matches!(item.target, Target::Agent(_))
            && item.since > 0;
        counts.then(|| lasted((self.now_ms / 1000).saturating_sub(item.since)))?
    }
    /// What the time takes from the first line of a title. It has the room of
    /// a longer one from the start, so that no title breaks as a minute goes
    /// by.
    fn beside(&self, item: &Item) -> f32 {
        let counts = matches!(item.tone, Tone::Working | Tone::Waiting) && item.since > 0;
        match self.elapsed(item) {
            Some(t) if t.len() > 3 => 52.,
            _ if counts => 34.,
            _ => 0.,
        }
    }
    /// The width of a title on one line.
    fn title_room(&self) -> f32 {
        self.panel - TEXT - INSET
    }
    /// Set the rows out. What needs the owner has the room it asks for, and a
    /// long title its second line. What is left goes to sub-agents.
    pub(super) fn lay_live(&self, page: &mut Page) {
        let mut spare = (self.limit as f32 - self.items.len() as f32) * ROW;
        let (mut y, mut more) = (0., 0.);
        for item in &self.items {
            let mut slot = Slot {
                x: PLATE,
                y,
                w: self.panel - 2. * PLATE,
                h: ROW,
                lines: 1,
                more: 0,
                kids: 0,
            };
            if Self::asks(item) {
                let room = self.title_room();
                let lines = self.letters.lines(&item.wants, (12., 0), (room, room));
                slot.more = lines.min(WANTS);
                let own = slot.more as f32 * LINE + ANSWER;
                slot.h += own;
                more += own
            }
            if item.target == Target::Research {
                slot.h += STEPS;
                more += STEPS
            }
            let kids = item.kids.len();
            if kids > 0 {
                let all = kids as f32 * KID;
                if kids <= KIDS && spare >= all {
                    slot.kids = kids as u8;
                    slot.h += all;
                    spare -= all
                } else {
                    slot.h += KID;
                    more += KID
                }
            }
            let room = self.title_room();
            let first = room - self.beside(item);
            let lines = self.letters.lines(&item.title, (13., 1), (first, room));
            if item.tone != Tone::Timer && lines > 1 {
                slot.lines = 2;
                slot.h += LINE;
                more += LINE
            }
            y += slot.h;
            page.slots.push(slot)
        }
        page.all = y;
        page.fit(self.limit as f32 * ROW + more, self.most())
    }
    /// The rows, from the view's own corner at (x, y), which has been moved
    /// by how far it is scrolled.
    pub(super) fn draw_rows(
        &self,
        c: &Canvas,
        (skin, hue): (Palette, u32),
        page: &Page,
        (x, y): (f32, f32),
        parts: Parts,
    ) {
        let from = page.scroll.x - 0.5;
        let to = from + page.seen + 1.;
        // How far each still has to go: down the list, or up it.
        let way = |i: usize| {
            let (slot, seat) = page.slots.get(i).zip(self.seats.get(i))?;
            let far = slot.y - seat.row.x;
            Some(if far.abs() < 0.5 { 0. } else { far })
        };
        let count = self.items.len().min(page.slots.len());
        let shuffled = (0..count).any(|i| way(i) != Some(0.));
        if shuffled && !parts.still() {
            return;
        }
        let draw = |i: usize| {
            let (Some(far), item) = (way(i), &self.items[i]) else {
                return;
            };
            let (slot, seat) = (&page.slots[i], &self.seats[i]);
            let top = seat.row.x;
            if top + slot.h < from || top > to {
                return;
            }
            // A row that has just arrived rises into its place, and one that
            // is scrolled out goes as it passes the edge.
            let rise = 8. * (1. - seat.age);
            let here = Slot { y: top, ..*slot };
            let at = (x, y + top + rise);
            // On its way it hides what it passes, so it stays whole.
            let share = if far == 0. {
                self.share(page, &here)
            } else {
                1.
            };
            c.fade(seat.age * share, || {
                let row = (i, item, seat, slot);
                if !shuffled {
                    return self.draw_row(c, (skin, hue), row, at, parts);
                }
                let under = (far.abs() / 14.).min(1.) * 0.92;
                self.backing(c, skin, (x + slot.x, at.1, slot.w, slot.h), under);
                self.draw_row(c, (skin, hue), row, at, Parts::Still);
                self.draw_row(c, (skin, hue), row, at, Parts::Moving)
            })
        };
        if shuffled {
            // Rows that change places pass over one another, so each is
            // drawn whole on a plate of its own. The one with the furthest
            // to go is over the ones that only make way for it, and one that
            // needs the owner is over them all.
            let over = |i: &usize| {
                let far = way(*i).unwrap_or(0.).abs();
                (far > 0. && Self::asks(&self.items[*i]), far)
            };
            let mut order: Vec<usize> = (0..count).collect();
            order.sort_by(|a, b| {
                let ((a, far), (b, wide)) = (over(a), over(b));
                a.cmp(&b).then(far.total_cmp(&wide))
            });
            order.into_iter().for_each(draw)
        } else {
            (0..count).for_each(draw)
        }
        for gone in &self.leaving {
            let left = 1. - gone.t;
            c.fade(left * left, || {
                let slot = Slot {
                    h: ROW,
                    lines: 1,
                    w: self.panel - 2. * PLATE,
                    x: PLATE,
                    ..Default::default()
                };
                let at = (x, y + gone.seat.row.x);
                let row = (usize::MAX, &gone.item, &gone.seat, &slot);
                self.draw_row(c, (skin, hue), row, at, parts)
            })
        }
    }
    /// What a row on the move hides of the ones it passes.
    fn backing(&self, c: &Canvas, skin: Palette, at: (f32, f32, f32, f32), a: f32) {
        if a > 0. {
            let r = self.plate_corner(c);
            c.inked(false, || {
                c.fill(at.0, at.1, at.2, at.3 - 4., r, skin.base, a)
            })
        }
    }
    fn draw_row(
        &self,
        c: &Canvas,
        (skin, hue): (Palette, u32),
        (i, item, seat, slot): (usize, &Item, &Seat, &Slot),
        (x, y): (f32, f32),
        parts: Parts,
    ) {
        let pale = skin.light;
        let dim = skin.secondary_ink();
        let over = matches!(self.over, Some(Hit::Row(k) | Hit::Decide(k, _)) if k == i);
        let asks = Self::asks(item) && slot.h > ROW;
        if asks && parts.still() {
            self.call_plate(c, skin, (x + slot.x, y, slot.w, slot.h - 4.), over)
        }
        // The state leads the row.
        if parts.moving() && i >= self.carried() {
            let pose = Pose {
                at: (x + SIGN, y + ROW / 2.),
                size: LISTED,
                part: 1.,
                row: true,
                free: false,
            };
            self.mark(c, skin, item, seat, pose)
        }
        let (left, wide) = (x + TEXT, self.title_room());
        if let Target::Timer(_, due, _) = item.target {
            let row = (item, due, over);
            return self.timer_row(c, skin, row, (left, y, wide), parts);
        }
        // How long it has been at it stands at the end of the title's line.
        if parts.still() {
            if let Some(time) = self.elapsed(item) {
                c.text_right(&time, left, y + 14., wide, 11.5, TABULAR, dim)
            }
            let first = wide - self.beside(item);
            let room = if slot.lines > 1 { wide } else { first };
            flow(
                c,
                &item.title,
                (first, room),
                (13., 1),
                slot.lines,
                |k, line, w| c.text(line, left, y + 14. + LINE * k as f32, w, 13., 1, WHITE),
            );
        }
        let under = y + 31. + LINE * (slot.lines.max(1) - 1) as f32;
        self.draw_words(
            c,
            (skin, hue),
            (item, seat),
            (left, under, wide),
            over,
            parts,
        );
        if item.target == Target::Research && parts.still() {
            use voice::research::Step;
            // The search, the pages it found, then the report.
            let part = match self.step {
                None => 0.16,
                Some(Step::Found(_)) => 0.5,
                Some(Step::Writing) => 0.84,
            };
            c.tick_gauge((left, under + 11., wide, 6.), part, None, hue, skin)
        }
        if !parts.still() {
            return;
        }
        let mut foot = under + 9.;
        if asks {
            let lines = slot.more;
            c.excerpt(&item.wants, left, foot + 10., wide, 12., lines, WHITE);
            foot += lines as f32 * LINE;
            self.draw_answers(c, (skin, hue), i, item, (left, foot, wide));
            foot += ANSWER
        }
        self.draw_kids(c, skin, item, slot, (x, foot, pale))
    }
    /// The second line: the app it runs in, what it is doing now or the state
    /// it is in, and where it works.
    fn draw_words(
        &self,
        c: &Canvas,
        (skin, hue): (Palette, u32),
        (item, seat): (&Item, &Seat),
        (left, y, wide): (f32, f32, f32),
        over: bool,
        parts: Parts,
    ) {
        let dim = skin.secondary_ink();
        let mut at = left;
        if let Some(brand) = item.brand {
            if parts.still() {
                c.brand(brand, left, c.snap(y - 6.5), 13.)
            }
            at += 19.
        }
        let room = left + wide - at;
        let words = match item.target {
            Target::Research => item.doing.as_str(),
            _ if item.tone == Tone::Working && !item.doing.is_empty() => &item.doing,
            _ => item.tone.word(),
        };
        let working = item.tone == Tone::Working;
        let w = c.measure(words, 12., u8::from(!working)).min(room);
        if working {
            if parts.moving() {
                // The light runs through what is being done, and starts over
                // when that changes. The row itself stays as it is.
                let time = self.mark_time(Tone::Working);
                let time = time.map(|t| (t - seat.said).rem_euclid(LOOP));
                c.passing_text(words, (at, y), w + 1., (12., 0), time, hue, skin)
            }
        } else if parts.still() {
            // On the light sheet a lit row is too deep for a coloured word.
            // Its sign still carries the colour.
            let ink = if over && skin.light {
                WHITE
            } else {
                item.tone.ink(skin.light, dim)
            };
            c.text(words, at, y, w + 1., 12., 1, ink)
        }
        // Beside a step there is room for the project and no more. A project
        // that would be cut is left out: the step says more than half a name.
        let place = at + w + 8.;
        let rest = left + wide - place;
        let detail = if item.doing.is_empty() || item.place.is_empty() {
            &item.detail
        } else {
            &item.place
        };
        if !parts.still() || detail.is_empty() {
            return;
        }
        if detail == &item.detail && rest > 38. || c.measure(detail, 12., 0) < rest {
            c.text(detail, place, y, rest, 12., 0, dim)
        }
    }
    fn timer_row(
        &self,
        c: &Canvas,
        skin: Palette,
        (item, due, over): (&Item, u64, bool),
        (left, y, wide): (f32, f32, f32),
        parts: Parts,
    ) {
        let mut buf = [0u8; 16];
        let rest = remaining_str(due.saturating_sub(self.now_ms), &mut buf);
        let room = c.measure(rest, 19., 1 | TABULAR) + 10.;
        if parts.moving() {
            c.text_right(rest, left, y + 22.5, wide, 19., 1 | TABULAR, WHITE)
        }
        if !parts.still() {
            return;
        }
        let dim = skin.secondary_ink();
        c.text(&item.title, left, y + 14., wide - room, 13., 1, WHITE);
        let under = if over { "Press to stop" } else { &item.detail };
        c.text(under, left, y + 31., wide - room, 12., 0, dim)
    }
    /// The plate of a row that waits: the one plate in the list, for it is
    /// the one with something to press.
    fn call_plate(
        &self,
        c: &Canvas,
        skin: Palette,
        (x, y, w, h): (f32, f32, f32, f32),
        over: bool,
    ) {
        let r = self.plate_corner(c);
        let ink = Tone::Waiting.ink(skin.light, 0);
        let lift = if over { self.glow.x } else { 0. };
        let (x, y, w, h) = (c.snap(x), c.snap(y), c.snap(w), c.snap(h));
        if skin.focus {
            c.fill(x, y, w, h, r, WHITE, 0.05 + 0.04 * lift)
        } else {
            c.fill(x, y, w, h, r, ink, 0.09 + 0.05 * lift)
        }
        let half = c.px / 2.;
        let edge = if skin.contrast {
            0.9
        } else {
            0.34 + 0.2 * lift
        };
        c.ring(
            x + half,
            y + half,
            w - c.px,
            h - c.px,
            r - half,
            ink,
            edge,
            c.px,
        )
    }
    /// The buttons of a row that waits, on the line below its request.
    pub(super) fn answers(&self, i: usize) -> [Option<(Hit, &'static str, f32, f32)>; 2] {
        let wide = self.title_room();
        match self.items.get(i) {
            // Which one agrees is to the right, and wider.
            Some(item) if item.asks => {
                let half = ((wide - 8.) / 2.).min(92.);
                [
                    Some((Hit::Decide(i, false), "Deny", 0., half - 12.)),
                    Some((Hit::Decide(i, true), "Approve", half - 4., half + 12.)),
                ]
            }
            Some(_) => [Some((Hit::Row(i), "Open to answer", 0., 124.)), None],
            None => [None, None],
        }
    }
    fn draw_answers(
        &self,
        c: &Canvas,
        (skin, hue): (Palette, u32),
        i: usize,
        item: &Item,
        (left, y, _): (f32, f32, f32),
    ) {
        for (hit, word, dx, w) in self.answers(i).into_iter().flatten() {
            let lead = hit != Hit::Decide(i, false);
            let glyph = if item.asks {
                None
            } else {
                Some(Glyph::External)
            };
            self.button(
                c,
                (skin, hue),
                hit,
                (left + dx, y + 6., w, 28.),
                (word, glyph),
                lead,
            )
        }
    }
    /// Where the buttons of a row start, down from its top.
    pub(super) fn answers_top(slot: &Slot) -> f32 {
        40. + LINE * (slot.lines.max(1) - 1 + slot.more) as f32 + 6.
    }
    /// Sub-agents hang from their session on a thin line, so they read as its
    /// own. With no room for each there is a cell for each and a count.
    fn draw_kids(
        &self,
        c: &Canvas,
        skin: Palette,
        item: &Item,
        slot: &Slot,
        (x, y, pale): (f32, f32, bool),
    ) {
        if item.kids.is_empty() {
            return;
        }
        let dim = skin.secondary_ink();
        let rail = c.snap(x + SIGN) + c.px / 2.;
        let (left, line) = (x + TEXT, if pale { 0.3 } else { 0.22 });
        let lines = slot.kids.max(1) as usize;
        let last = c.snap(y + KID * (lines as f32 - 0.5)) + c.px / 2.;
        c.line(rail, y - 3., rail, last, c.px, WHITE, line);
        for k in 0..lines {
            let mid = c.snap(y + KID * (k as f32 + 0.5)) + c.px / 2.;
            c.line(rail, mid, left - 6., mid, c.px, WHITE, line)
        }
        if slot.kids > 0 {
            for (k, kid) in item.kids.iter().enumerate() {
                let mid = y + KID * (k as f32 + 0.5);
                self.cell(c, skin, kid.tone, (left, mid - 3.));
                c.text(
                    &kid.title,
                    left + 13.,
                    mid,
                    self.title_room() - 13.,
                    12.,
                    0,
                    dim,
                )
            }
            return;
        }
        let mid = y + KID / 2.;
        let cells = item.kids.len().min(6);
        for (k, kid) in item.kids.iter().take(cells).enumerate() {
            self.cell(c, skin, kid.tone, (left + 9. * k as f32, mid - 3.))
        }
        let at = left + 9. * cells as f32 + 4.;
        let n = item.kids.len();
        let count = short(format_args!(
            "{n} sub-agent{}",
            if n == 1 { "" } else { "s" }
        ));
        c.text(&count, at, mid, x + self.panel - INSET - at, 12., 0, dim)
    }
}

/// Break words into at most `lines` lines, the first of which has a width of
/// its own, and hand each to `put` with its width. The canvas cuts the last
/// one short where it has to.
pub(super) fn flow(
    c: &Canvas,
    text: &str,
    (first, rest): (f32, f32),
    (size, weight): (f32, u8),
    lines: u8,
    mut put: impl FnMut(usize, &str, f32),
) {
    let (mut start, mut width, mut line) = (0, 0., 0usize);
    let room = |line: usize| if line == 0 { first } else { rest };
    if lines > 1 {
        for word in text.split_inclusive(' ') {
            let at = word.as_ptr() as usize - text.as_ptr() as usize;
            let w = c.measure(word, size, weight);
            let bare = w - if word.ends_with(' ') { size * 0.26 } else { 0. };
            if at > start && width + bare > room(line) && line + 1 < lines as usize {
                put(line, text[start..at].trim_end(), room(line));
                (start, width, line) = (at, 0., line + 1)
            }
            width += w
        }
    }
    put(line, &text[start..], room(line))
}

#[test]
fn a_time_shows_from_the_first_minute() {
    assert!(lasted(59).is_none());
    for (seconds, words) in [
        (60, "1m"),
        (3_599, "59m"),
        (3_840, "1h 04m"),
        (200_000, "2d"),
    ] {
        assert_eq!(&*lasted(seconds).unwrap(), words);
    }
}
#[test]
fn words_break_between_words_and_lose_nothing() {
    let (r, _) = headless(16, 16).unwrap();
    let text = "Rework the renderer so that every light lies on a whole pixel";
    r.snapshot(16., 16., 1., |c| {
        let mut lines = Vec::new();
        flow(c, text, (150., 180.), (13., 1), 9, |_, line, w| {
            assert!(c.measure(line, 13., 1) <= w + 0.5, "{line}");
            lines.push(line.to_owned())
        });
        assert!(lines.len() > 1);
        assert_eq!(lines.join(" "), text);
        let mut one = Vec::new();
        flow(c, text, (150., 180.), (13., 1), 1, |_, line, _| {
            one.push(line.to_owned())
        });
        assert_eq!(one, [text]);
    })
    .unwrap();
}
