//! The field under Ask and Notes. It is one line until more is typed, and
//! then grows with it. Enter sends, Shift and Enter start a new line, and
//! what is not sent yet stays where it is when the panel closes.
use super::*;

/// One line of the field, what each further one adds, and how many show.
const TALL: f32 = 36.;
const LINE: f32 = 18.;
const LINES: usize = 4;
/// The space over and under the field.
pub(super) const GAP: f32 = 10.;
/// The size of what is typed, and the size a caret is measured in.
const SIZE: f32 = 13.;
const LARGE: f32 = 21.;
/// The words' margin, the button that sends them and the most that is taken.
const PAD: f32 = 13.;
const SEND: f32 = 28.;
const MOST_TYPED: usize = 4000;

#[derive(Default)]
pub(super) struct Field {
    pub text: String,
    /// The caret and the other end of what is selected, in bytes.
    at: usize,
    from: usize,
    /// Where each line starts and ends, in bytes, and the width that is for.
    lines: Vec<(usize, usize)>,
    width: f32,
    /// The first line that shows.
    first: usize,
    /// How many lines show, on the way from one to the next.
    tall: Spring,
    pub blink: f32,
    /// What was typed could not be kept.
    pub failed: bool,
    /// The first half of a letter that comes in two parts.
    high: Option<u16>,
}
/// Break `text` into lines no wider than `width`. `x` says how far along a
/// line the caret stands before a letter.
fn wrap(text: &str, width: f32, x: &dyn Fn(&str, usize) -> f32) -> Vec<(usize, usize)> {
    let mut lines = Vec::new();
    let mut start = 0;
    loop {
        let rest = &text[start..];
        let end = rest.find('\n').unwrap_or(rest.len());
        // No line holds more letters than this, however thin they are.
        let some = rest[..end].char_indices().nth(160).map_or(end, |(i, _)| i);
        let line = &rest[..some];
        let count = line.chars().count();
        if x(line, count) <= width && some == end {
            lines.push((start, start + end));
            if start + end == text.len() {
                return lines;
            }
            start += end + 1;
            continue;
        }
        let mut fits = (1..=count).take_while(|n| x(line, *n) <= width).count();
        fits = fits.max(1);
        let byte = |n: usize| line.char_indices().nth(n).map_or(line.len(), |(i, _)| i);
        // After the last space that fits, or in the middle of a long word.
        let cut = byte(fits);
        let space = line[..cut].rfind(' ').map(|i| i + 1).filter(|i| *i > 0);
        let to = start + space.unwrap_or(cut);
        lines.push((start, to));
        start = to
    }
}
impl Field {
    pub fn height(&self) -> f32 {
        TALL + LINE * (self.tall.x - 1.).max(0.)
    }
    fn shown(&self) -> usize {
        self.lines.len().clamp(1, LINES)
    }
    pub fn step(&mut self, dt: f32, reduce: bool) -> bool {
        self.tall.step(self.shown() as f32, 26., dt, reduce)
    }
    fn wrapped(&mut self, r: &Renderer, width: f32) {
        self.width = width;
        self.lines = wrap(&self.text, width, &|line, n| {
            r.caret_x(line, n) * SIZE / LARGE
        });
        let line = self.line_of(self.at);
        let last = self.lines.len().saturating_sub(LINES);
        let low = (line + 1).saturating_sub(LINES);
        self.first = self.first.clamp(low, line.max(low)).min(last)
    }
    fn line_of(&self, at: usize) -> usize {
        let line = self.lines.iter().rposition(|(from, _)| *from <= at);
        line.unwrap_or(0)
    }
    fn selected(&self) -> (usize, usize) {
        (self.at.min(self.from), self.at.max(self.from))
    }
    fn set(&mut self, at: usize, more: bool) {
        self.at = at;
        if !more {
            self.from = at
        }
        self.blink = 0.
    }
    fn put(&mut self, words: &str) {
        let (a, b) = self.selected();
        let room = MOST_TYPED.saturating_sub(self.text.len() - (b - a));
        let words: String = words
            .chars()
            .filter(|c| *c == '\n' || !c.is_control())
            .scan(room, |room, c| {
                *room = room.checked_sub(c.len_utf8())?;
                Some(c)
            })
            .collect();
        self.text.replace_range(a..b, &words);
        self.failed = false;
        self.set(a + words.len(), false)
    }
    fn next(&self, at: usize) -> usize {
        self.text[at..]
            .chars()
            .next()
            .map_or(at, |c| at + c.len_utf8())
    }
    fn before(&self, at: usize) -> usize {
        self.text[..at]
            .chars()
            .next_back()
            .map_or(at, |c| at - c.len_utf8())
    }
    /// The start of the word before the caret, or the start of the next.
    fn word(&self, at: usize, on: bool) -> usize {
        if on {
            let rest = &self.text[at..];
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let more = rest[end..].find(|c: char| !c.is_whitespace());
            return at + end + more.unwrap_or(rest.len() - end);
        }
        let head = self.text[..at].trim_end();
        head.rfind(char::is_whitespace).map_or(0, |i| self.next(i))
    }
    fn erase(&mut self, on: bool, word: bool) {
        if self.at == self.from {
            self.at = match (word, on) {
                (true, _) => self.word(self.at, on),
                (_, true) => self.next(self.at),
                (_, false) => self.before(self.at),
            }
        }
        self.put("")
    }
    /// The caret a line up or down, as near below or above as it can be.
    fn climb(&mut self, r: &Renderer, down: bool, more: bool) {
        let line = self.line_of(self.at);
        let to = if down { line + 1 } else { line.wrapping_sub(1) };
        if to >= self.lines.len() {
            return self.set(if down { self.text.len() } else { 0 }, more);
        }
        let (from, end) = self.lines[line];
        let before = self.text[from..self.at].chars().count();
        let x = r.caret_x(&self.text[from..end], before);
        self.set(self.at_x(r, to, x), more)
    }
    /// The place in a line nearest to `x`, in the size carets are measured in.
    fn at_x(&self, r: &Renderer, line: usize, x: f32) -> usize {
        let Some(&(from, end)) = self.lines.get(line) else {
            return self.text.len();
        };
        let words = self.text[from..end].trim_end_matches(['\n', ' ']);
        let n = r.caret_hit(words, x.max(0.));
        let within = words.char_indices().nth(n).map_or(words.len(), |(i, _)| i);
        from + within
    }
}

impl Side {
    pub(super) fn field(&self) -> Option<&Field> {
        Some(&self.fields[field_of(self.view)?])
    }
    pub(super) fn field_mut(&mut self) -> Option<&mut Field> {
        Some(&mut self.fields[field_of(self.view)?])
    }
    /// The field is there: the view has one, and nothing keeps it from use.
    fn field_open(&self) -> Option<&Field> {
        let shut = self.blank().is_some_and(|b| b.act.is_some());
        self.field().filter(|_| !shut)
    }
    pub(super) fn field_box(&self) -> Option<(f32, f32, f32, f32)> {
        let h = self.field_open()?.height();
        let y = self.deep() - FOOT - h - 2.;
        Some((PLATE, y, self.panel - 2. * PLATE, h))
    }
    pub(super) fn send_box(&self) -> Option<(f32, f32, f32, f32)> {
        let (x, y, w, h) = self.field_box()?;
        // Notes have no voice to start with while nothing is typed.
        let empty = self.field()?.text.is_empty() && self.view == SideView::Notes;
        (!empty).then_some((x + w - SEND - 4., y + h - SEND - 4., SEND, SEND))
    }
    fn words_width(&self) -> f32 {
        self.panel - 2. * PLATE - PAD - SEND - 10.
    }
    /// Break what is typed into lines, once it or the panel has changed.
    pub(super) fn wrap_field(&mut self, r: &Renderer) {
        let width = self.words_width();
        if let Some(field) = self.field_mut() {
            if field.width != width || field.lines.is_empty() {
                field.wrapped(r, width)
            }
        }
    }
    pub(crate) fn typed(&self) -> &str {
        self.field().map_or("", |f| &f.text)
    }
    pub(crate) fn write_hint(&self) -> &'static str {
        match self.view {
            SideView::Notes => "Write a note",
            _ => "Ask Sable",
        }
    }
    pub(super) fn draw_field(
        &self,
        c: &Canvas,
        (skin, hue): (Palette, u32),
        view: SideView,
        (x, top): (f32, f32),
    ) {
        let Some(field) = field_of(view).map(|i| &self.fields[i]) else {
            return;
        };
        let current = view == self.view;
        let h = field.height();
        let (l, w) = (x + PLATE, self.panel - 2. * PLATE);
        let y = top + self.deep() - FOOT - h - 2.;
        let (l, y, h) = (c.snap(l), c.snap(y), c.snap(h));
        let r = c.pill(TALL).min(TALL / 2.);
        let on = current && self.typing;
        let over = current && matches!(self.over, Some(Hit::Write));
        c.fill(l, y, w, h, r, WHITE, if over || on { 0.075 } else { 0.05 });
        let half = c.px / 2.;
        let (ink, edge) = if field.failed {
            (Tone::Failed.ink(skin.light, 0), 0.9)
        } else if on {
            (hue, 0.95)
        } else {
            (WHITE, if skin.contrast { 0.9 } else { 0.3 })
        };
        c.ring(
            l + half,
            y + half,
            w - c.px,
            h - c.px,
            r - half,
            ink,
            edge,
            c.px,
        );
        let (left, room) = (l + PAD, self.words_width());
        let first = y + TALL / 2.;
        c.clip(left - 2., y + 2., room + 6., h - 4., || {
            self.draw_typed(c, (skin, hue), field, on, (left, first, room))
        });
        if field.text.is_empty() {
            let hint = match view {
                SideView::Notes => "Write a note",
                _ => "Ask Sable",
            };
            c.text(hint, left, first, room, SIZE, 0, skin.secondary_ink())
        }
        self.draw_send(
            c,
            (skin, hue),
            view,
            field,
            (l + w - SEND - 4., y + h - SEND - 4.),
        )
    }
    fn draw_typed(
        &self,
        c: &Canvas,
        (_, hue): (Palette, u32),
        field: &Field,
        on: bool,
        (left, first, room): (f32, f32, f32),
    ) {
        let (a, b) = field.selected();
        let x = |from: usize, end: usize, at: usize| {
            c.measure(&field.text[from..at.clamp(from, end)], SIZE, 0)
        };
        let shown = field.lines.iter().enumerate().skip(field.first);
        for (i, &(from, end)) in shown.take(LINES) {
            let y = first + LINE * (i - field.first) as f32;
            if on && a < b && a <= end && b > from {
                let (l, r) = (x(from, end, a), x(from, end, b));
                c.fill(left + l, y - 9., (r - l).max(3.), 18., 3., hue, 0.4)
            }
            let words = field.text[from..end].trim_end_matches('\n');
            c.text(words, left, y, room + 8., SIZE, 0, WHITE);
            let here = field.line_of(field.at) == i;
            let shows = field.blink < BLINK || self.still;
            if on && here && shows {
                let at = c.snap(left + x(from, end, field.at));
                c.fill(at, y - 8., (1.5_f32).max(c.px), 16., 0., hue, 1.)
            }
        }
    }
    /// What sends the words, or the voice while there are none.
    fn draw_send(
        &self,
        c: &Canvas,
        (skin, hue): (Palette, u32),
        view: SideView,
        field: &Field,
        (x, y): (f32, f32),
    ) {
        let empty = field.text.is_empty();
        if empty && view == SideView::Notes {
            return;
        }
        let hit = if empty { Hit::Act } else { Hit::Send };
        let over = view == self.view && self.over == Some(hit);
        let s = self.give(hit);
        c.stretch(x + SEND / 2., y + SEND / 2., s, s, || {
            let r = c.pill(SEND);
            if !empty {
                c.fill(x, y, SEND, SEND, r, hue, if over { 0.5 } else { 0.34 });
                c.ring(x, y, SEND, SEND, r, hue, 0.7, c.px)
            } else if over {
                c.fill(x, y, SEND, SEND, r, WHITE, 0.1)
            }
            let (glyph, ink) = match (empty, over) {
                (true, false) => (Glyph::Mic, skin.secondary_ink()),
                (true, true) => (Glyph::Mic, WHITE),
                (false, _) => (Glyph::Return, WHITE),
            };
            c.glyph(glyph, x + 6., y + 6., 16., ink)
        })
    }
}
fn field_of(view: SideView) -> Option<usize> {
    match view {
        SideView::Ask => Some(0),
        SideView::Notes => Some(1),
        _ => None,
    }
}

impl App {
    /// Whether the keyboard is in the Side Notch's field.
    pub fn side_typing(&self) -> bool {
        self.keyed(access::Place::Side)
            && self.keyed_to(access::What::Side(Hit::Write))
            && self.side_notch.field_open().is_some()
    }
    fn side_edited(&mut self) {
        let width = self.side_notch.words_width();
        if let Some(field) = self.side_notch.field_mut() {
            field.wrapped(&self.renderer, width)
        }
        self.side.dirty = true
    }
    /// Put the caret where the pointer is. `more` carries the selection on.
    pub(super) fn side_caret(&mut self, (x, y): (f32, f32), more: bool) {
        let n = &mut self.side_notch;
        let Some((l, t, ..)) = n.field_box() else {
            return;
        };
        let (x, y) = (x - n.left() - l - PAD, y - n.crown() - t);
        let Some(field) = n.field_mut() else { return };
        let row = ((y - (TALL - LINE) / 2.) / LINE).floor().max(0.) as usize;
        let line = (field.first + row).min(field.lines.len().saturating_sub(1));
        let at = field.at_x(&self.renderer, line, x * LARGE / SIZE);
        field.set(at, more);
        self.side_edited()
    }
    /// A key came while the field has the keyboard. True where it was meant
    /// for the field, which is all but those that lead away from it.
    pub fn side_key(&mut self, key: VIRTUAL_KEY, ctrl: bool, shift: bool) -> Result<bool> {
        let hwnd = self.side.hwnd();
        let r = &self.renderer;
        let Some(field) = self.side_notch.field_mut() else {
            return Ok(false);
        };
        let copy = matches!(key, VK_C | VK_INSERT | VK_X);
        match key {
            VK_ESCAPE | VK_TAB | VK_APPS | VK_F10 => return Ok(false),
            VK_RETURN if shift => field.put("\n"),
            VK_RETURN => {
                self.side_send()?;
                return Ok(true);
            }
            VK_BACK => field.erase(false, ctrl),
            VK_DELETE if !shift => field.erase(true, ctrl),
            VK_LEFT if !shift && !ctrl && field.at != field.from => {
                field.set(field.selected().0, false)
            }
            VK_RIGHT if !shift && !ctrl && field.at != field.from => {
                field.set(field.selected().1, false)
            }
            VK_LEFT if ctrl => field.set(field.word(field.at, false), shift),
            VK_RIGHT if ctrl => field.set(field.word(field.at, true), shift),
            VK_LEFT => field.set(field.before(field.at), shift),
            VK_RIGHT => field.set(field.next(field.at), shift),
            VK_UP => field.climb(r, false, shift),
            VK_DOWN => field.climb(r, true, shift),
            VK_HOME if ctrl => field.set(0, shift),
            VK_END if ctrl => field.set(field.text.len(), shift),
            VK_HOME => {
                let (from, _) = field.lines[field.line_of(field.at)];
                field.set(from, shift)
            }
            VK_END => {
                let (from, end) = field.lines[field.line_of(field.at)];
                let line = field.text[from..end].trim_end_matches([' ', '\n']);
                field.set(from + line.len(), shift)
            }
            VK_A if ctrl => (field.from, field.at) = (0, field.text.len()),
            _ if (ctrl && key == VK_V) || (shift && key == VK_INSERT) => {
                if let Some(words) = clipboard::read_text(hwnd, MOST_TYPED) {
                    field.put(&words)
                }
            }
            _ if (ctrl && copy) || (shift && key == VK_DELETE) => {
                let (a, b) = field.selected();
                let taken = a < b && clipboard::text(hwnd, &field.text[a..b]).is_ok();
                if taken && matches!(key, VK_X | VK_DELETE) {
                    field.put("")
                }
            }
            // A letter comes on its own, as a character.
            _ => return Ok(true),
        }
        self.side_edited();
        Ok(true)
    }
    /// A letter for the field, which may come in two parts.
    pub fn side_char(&mut self, unit: u16) {
        if !self.side_typing() {
            return;
        }
        let Some(field) = self.side_notch.field_mut() else {
            return;
        };
        if (0xd800..=0xdbff).contains(&unit) {
            field.high = Some(unit);
            return;
        }
        let units = field.high.take().into_iter().chain([unit]);
        let letter = char::decode_utf16(units).next().and_then(|c| c.ok());
        if let Some(letter) = letter.filter(|c| !c.is_control()) {
            field.put(letter.encode_utf8(&mut [0; 4]));
            self.side_edited()
        }
    }
    /// Take what a screen reader wrote into the field.
    pub fn side_write(&mut self, words: &str) {
        if let Some(field) = self.side_notch.field_mut() {
            (field.from, field.at) = (0, field.text.len());
            field.put(words);
            self.side_edited()
        }
    }
    /// Ask what is typed, or keep it as a note.
    pub(super) fn side_send(&mut self) -> Result<()> {
        let view = self.side_notch.view;
        let words = self.side_notch.typed().trim().to_owned();
        if words.is_empty() {
            return Ok(());
        }
        let sent = match view {
            SideView::Ask => self.ask_typed(words),
            _ => self.notebook.edit(0, words, 0, false, false),
        };
        let Some(field) = self.side_notch.field_mut() else {
            return Ok(());
        };
        if sent {
            (field.from, field.at) = (0, field.text.len());
            field.put("");
        }
        // A question that is not taken has said why in the Notch.
        field.failed = !sent && view == SideView::Notes;
        self.side_edited();
        if sent && view == SideView::Notes {
            self.ui.dirty = true;
            self.refresh_side_page()
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn field(text: &str, width: f32) -> (Field, Renderer) {
        let (r, _) = headless(16, 16).unwrap();
        let mut f = Field::default();
        f.put(text);
        f.wrapped(&r, width);
        (f, r)
    }
    #[test]
    fn it_grows_with_what_is_typed_and_loses_nothing() {
        let (mut f, r) = field("", 160.);
        f.step(0., true);
        assert_eq!((f.lines.len(), f.height()), (1, TALL));
        let text = "Which of these papers folds best, and how much does it weigh?";
        f.put(text);
        f.wrapped(&r, 160.);
        f.step(0., true);
        assert!(f.lines.len() > 1);
        assert_eq!(f.height(), TALL + LINE * (f.shown() - 1) as f32);
        let whole: String = f.lines.iter().map(|(a, b)| &f.text[*a..*b]).collect();
        assert_eq!(whole, text);
        for &(a, b) in &f.lines {
            let line = f.text[a..b].trim_end();
            assert!(r.caret_x(line, line.chars().count()) * SIZE / LARGE <= 160.5);
        }
        // More lines than show: the caret's own is always among them.
        f.put(&"\nmore".repeat(9));
        f.wrapped(&r, 160.);
        assert_eq!(f.shown(), LINES);
        assert_eq!(f.first + LINES, f.lines.len());
        f.set(0, false);
        f.wrapped(&r, 160.);
        assert_eq!(f.first, 0);
        // One long word still breaks.
        let (f, _) = field(&"w".repeat(90), 120.);
        assert!(f.lines.len() > 2);
    }
    #[test]
    fn keys_move_and_erase_by_letter_and_by_word() {
        let (mut f, r) = field("one two né", 400.);
        assert_eq!(f.at, f.text.len());
        assert_eq!(f.word(f.at, false), 8);
        assert_eq!(f.word(0, true), 4);
        f.erase(false, false);
        assert_eq!(f.text, "one two n");
        f.erase(false, true);
        assert_eq!(f.text, "one two ");
        f.set(4, false);
        f.set(7, true);
        f.put("six");
        assert_eq!((f.text.as_str(), f.at), ("one six ", 7));
        f.set(0, false);
        f.put("a\nb");
        f.wrapped(&r, 400.);
        assert_eq!(f.lines.len(), 2);
        f.climb(&r, false, false);
        assert_eq!(f.line_of(f.at), 0);
        f.climb(&r, true, false);
        assert_eq!(f.line_of(f.at), 1);
        // It takes no more than it can keep.
        f.put(&"é".repeat(MOST_TYPED));
        assert!(f.text.len() <= MOST_TYPED);
    }
}
