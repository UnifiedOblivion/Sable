//! How a window looks. One structure and three characters: the parts lie in
//! the same places in every style, and each style has its own body, its own
//! way to show a choice, its own folder and its own gauge.
use crate::{
    layout::{BAR, FOOT, INSET, TITLE},
    sheet::Sheet,
    words, Files, Part, Rect, Spot,
};
use platform_win::listing::{By, FOLDER, LINK};
use render::{
    mix, reading, Canvas, ContrastTheme, Cut, Glyph, InterfaceStyle, Line, Look, Palette,
    Preferences, DIM, INK, TABULAR, WHITE,
};

mod bars;
mod doing;
mod drag;
mod groups;
mod icons;
mod ledger;
pub(crate) mod marks;
mod names;
mod page;
mod rows;
mod side;

/// What one window is drawn with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skin {
    /// The window itself: the title, the path and the side stand on it.
    pub body: Palette,
    /// The raised sheet the files are read on.
    pub sheet: Palette,
    pub hue: u32,
    /// The ink of quiet words on each. It is as quiet as can still be read,
    /// whatever lies behind the window.
    quiet: u32,
    quiet_there: u32,
}
/// The least contrast of quiet words.
const READ: f64 = 4.6;
fn quietest(p: Palette, under: impl Fn(u32) -> u32) -> u32 {
    use render::accent::contrast;
    let loud = p.secondary_ink();
    if p.contrast {
        return loud;
    }
    let reads = |n: &u32| {
        let shown = if p.light { render::flip(*n) } else { *n };
        [0, 0xffffff]
            .into_iter()
            .all(|d| contrast(shown, under(d)) as f64 >= READ)
    };
    let steps = (0..10).map(|i| mix(DIM, loud, i as f32 / 10.));
    steps.into_iter().find(reads).unwrap_or(loud)
}
impl Skin {
    /// `backed` says that the desktop is blurred behind the window.
    pub fn of(look: Look, backed: bool, prefs: &Preferences, theme: Option<ContrastTheme>) -> Self {
        let live = prefs.accent.ramp().live;
        let mut body = Palette::for_preferences(look, backed, prefs, live);
        if let Some(theme) = theme {
            body = body.themed(theme)
        }
        let sheet = if body.glass {
            // The words at the side are read as well, over any desktop.
            body = reading(body);
            let mut sheet = body;
            sheet.alpha = 0.62;
            // Deeper than the glass around it, or paler where that is pale, so
            // that names stand out.
            let far = if sheet.light { WHITE } else { INK };
            sheet.raised = mix(sheet.raised, far, if sheet.light { 0.86 } else { 0.66 });
            sheet.base = mix(sheet.base, far, if sheet.light { 0.76 } else { 0.8 });
            sheet
        } else if body.style == InterfaceStyle::Sable && !body.contrast {
            body.lifted().lifted()
        } else {
            body
        };
        use render::accent::over;
        let low = |desktop| over(body.raised, body.seen(desktop), body.alpha as f64);
        let high = |desktop| over(sheet.raised, low(desktop), sheet.alpha as f64);
        Self {
            quiet: quietest(body, low),
            quiet_there: quietest(sheet, high),
            body,
            sheet,
            hue: live,
        }
    }
    /// For a card outside of any window: one sheet, and what is read lies
    /// right on it. `live` is the accent.
    pub fn on(card: Palette, live: u32) -> Self {
        use render::accent::over;
        let shown = |desktop| over(card.raised, card.seen(desktop), card.alpha as f64);
        let quiet = quietest(card, shown);
        Self {
            quiet,
            quiet_there: quiet,
            body: card,
            sheet: card,
            hue: live,
        }
    }
    /// The same for what is drawn on the sheet.
    pub(crate) fn there(&self) -> Self {
        Self {
            quiet: self.quiet_there,
            ..*self
        }
    }
    pub(crate) fn is(&self, style: InterfaceStyle) -> bool {
        self.body.style == style
    }
    /// The light on a chosen row goes with the pointer.
    pub fn follows_pointer(&self) -> bool {
        self.is(InterfaceStyle::Sable) && !self.body.contrast
    }
    /// Words that are there to be found, not to be read first.
    pub(crate) fn quiet(&self) -> u32 {
        self.quiet
    }
    /// Words that only explain what lies beside them.
    pub(crate) fn faint(&self) -> u32 {
        if self.body.contrast {
            return self.quiet();
        }
        mix(self.quiet(), self.body.raised_ink(), 0.18)
    }
}
/// The colour a word fades into, as the canvas counts colours: dark.
trait Fades {
    fn raised_ink(&self) -> u32;
}
impl Fades for Palette {
    fn raised_ink(&self) -> u32 {
        if self.light {
            render::flip(self.raised)
        } else {
            self.raised
        }
    }
}
/// A line of text the way almost all of them are set.
pub(crate) fn line(text: &str, x: f32, y: f32, w: f32, size: f32, ink: u32) -> Line<'_> {
    Line {
        text,
        x,
        y,
        w,
        size,
        weight: 0,
        ink,
        cut: Cut::End,
        right: false,
    }
}
/// The paper of what lies over files. Nothing blurs those, so nothing shows
/// through.
fn over_files(s: &Skin) -> Palette {
    let mut p = s.sheet.lifted().lifted();
    if p.glass && !p.light {
        p.raised = mix(p.raised, WHITE, 0.07);
        p.base = mix(p.base, WHITE, 0.05)
    }
    p.alpha = 1.;
    p
}
/// The body of the window and the sheets on it. They cover all of it several
/// times over, and stay the same while files are scrolled, chosen or
/// filtered. So they are drawn once and kept.
#[derive(Clone, Copy, PartialEq)]
struct Under {
    size: (f32, f32),
    skin: Skin,
    side: Rect,
    /// The room below the places at the side.
    grid: Rect,
    /// Each pane's, and whether it is the one of two with the keyboard.
    sheets: [Option<(Rect, bool)>; 2],
    /// That of the pane that shows what is in a file.
    beside: Option<Rect>,
}
impl Under {
    fn draw(c: &Canvas, u: Self) {
        let s = &u.skin;
        // The sheet itself is no ink, so it does not turn with it.
        c.surface(0., 0., u.size.0, u.size.1, 0., s.body);
        let _ink = c.pale_scope(s.body.light);
        if s.is(InterfaceStyle::Dither) && c.theme().is_none() {
            // The one line of the style, and the grid that fades below the
            // places at the side.
            let (x, y) = (c.snap(u.side.right()) - c.px, TITLE + BAR);
            let line = if s.body.contrast { 0.4 } else { 0.1 };
            c.fill(x, y, c.px, u.size.1 - y, 0., WHITE, line);
            if let Some(at) = u.beside {
                let x = c.snap(at.x) - c.px;
                c.fill(x, y, c.px, at.h, 0., WHITE, line)
            }
            marks::grid(c, s, u.grid)
        }
        for (at, mine) in u.sheets.into_iter().flatten() {
            rows::draw_paper(c, s, at, mine)
        }
        if let Some(at) = u.beside {
            rows::draw_paper(c, s, at, false)
        }
    }
}
impl Files {
    /// Draw the whole window. `lay` has put everything in its place.
    pub fn draw(&self, c: &Canvas, s: &Skin) {
        c.ground(self.under(s), Under::draw);
        let _ink = c.pale_scope(s.body.light);
        self.draw_title(c, s);
        self.draw_bar(c, s);
        self.draw_side(c, s);
        for i in 0..self.panes().len().min(self.layout.panes.len()) {
            self.draw_sheet(c, s, i)
        }
        self.draw_beside(c, s);
        self.draw_foot(c, s);
        self.draw_naming(c, s);
        self.draw_peek(c, s);
        self.draw_batch(c, s);
        self.draw_ledger(c, s);
        self.draw_choices(c, s);
        self.draw_focus(c, s);
        self.draw_drag(c, s)
    }
    /// A third of the window, for a device that draws it for the first time
    /// and would take too long for all of it at once.
    pub fn draw_part(&self, c: &Canvas, s: &Skin, part: u8) {
        if part == 0 {
            return c.ground(self.under(s), Under::draw);
        }
        let _ink = c.pale_scope(s.body.light);
        if part == 1 {
            self.draw_title(c, s);
            self.draw_bar(c, s);
            self.draw_side(c, s)
        } else {
            self.draw_sheet(c, s, 0);
            self.draw_foot(c, s)
        }
    }
    /// What everything else lies on, as it is now.
    fn under(&self, s: &Skin) -> Under {
        let l = &self.layout;
        let last = l
            .controls
            .iter()
            .filter(|c| matches!(c.spot, Spot::Pin(_) | Spot::Place(_) | Spot::Drive(_)))
            .map(|c| c.at.foot())
            .fold(l.side.y, f32::max);
        let two = self.panes().len() > 1;
        Under {
            size: self.size,
            skin: *s,
            side: l.side,
            grid: Rect::new(0., last + 16., l.side.w - 1., l.side.foot() - last - 16.),
            sheets: [0, 1].map(|i| {
                let l = l.panes.get(i).filter(|_| i < self.panes().len())?;
                Some((l.sheet, two && i == self.at_pane()))
            }),
            beside: l.beside,
        }
    }
    fn draw_beside(&self, c: &Canvas, s: &Skin) {
        if let (Some(_), Some(view)) = (self.layout.beside, self.view(false)) {
            view.draw(c, s, (0., 0.), self.pressed_in(false))
        }
    }
    /// What of a view the pointer is on.
    fn pressed_in(&self, over: bool) -> Option<crate::preview::Press> {
        match self.over {
            Some(Spot::LookAt(o, press)) if o == over => Some(press),
            _ => None,
        }
    }
    /// A sheet over the list, wherever it is on its way, with what is on it.
    /// That is told where the sheet is, and how much of it is to be seen.
    fn draw_over(&self, c: &Canvas, s: &Skin, sheet: &Sheet, what: impl FnOnce(Rect, f32)) {
        let (at, seen, words) = sheet.now(self.now);
        let (x, y) = (c.snap(at.x), c.snap(at.y));
        let at = Rect::new(x, y, c.snap(at.w), c.snap(at.h));
        c.fade(seen, || {
            marks::paper(c, over_files(s), at, 14.);
            let _clip = c.clip_scope(at.x, at.y, at.w, at.h);
            what(at, words)
        })
    }
    fn draw_peek(&self, c: &Canvas, s: &Skin) {
        let Some(peek) = &self.peek else { return };
        let to = peek.sheet.place();
        self.draw_over(c, s, &peek.sheet, |at, words| {
            let by = (at.x - to.x, at.y - to.y);
            c.fade(words, || peek.view.draw(c, s, by, self.pressed_in(true)));
            if let Some(b) = self.control(Spot::ClosePeek).map(|c| c.at) {
                let _ink = c.pale_scope(s.sheet.light);
                let b = Rect::new(b.x + at.right() - to.right(), b.y + at.y - to.y, b.w, b.h);
                let hot = self.over == Some(Spot::ClosePeek);
                if hot {
                    marks::face(c, s, b, 0.08)
                }
                let ink = if hot { WHITE } else { s.there().quiet() };
                c.glyph_stamp(Glyph::Close, b.x + (b.w - 14.) / 2., b.mid() - 7., 14., ink)
            }
        })
    }
    /// The keyboard's place where that is not the list.
    fn draw_focus(&self, c: &Canvas, s: &Skin) {
        if !self.by_keys || !self.active || self.address.is_some() || self.batch.is_some() {
            return;
        }
        if matches!(self.part, Part::List | Part::Filter) {
            return;
        }
        if let Some(at) = self.stop_at().and_then(|spot| self.control(spot)) {
            marks::ring(c, s, at.at)
        }
    }
    /// The face of a button under the pointer or a finger.
    fn draw_face(&self, c: &Canvas, s: &Skin, spot: Spot) {
        let Some(at) = self.control(spot).map(|c| c.at) else {
            return;
        };
        // It stays down for as long as its list is open.
        if [self.pressed(), self.listed()].contains(&Some(spot)) {
            marks::face(c, s, at, 0.14)
        } else if self.over == Some(spot) {
            marks::face(c, s, at, 0.08)
        }
    }
    /// A glyph in the middle of a control.
    fn draw_glyph(&self, c: &Canvas, s: &Skin, spot: Spot, g: Glyph, on: bool) {
        let Some(at) = self.control(spot).map(|c| c.at) else {
            return;
        };
        let ink = match (on, self.over == Some(spot)) {
            (false, _) => mix(s.quiet(), s.body.raised_ink(), 0.62),
            (_, true) => WHITE,
            _ => s.quiet(),
        };
        if on {
            self.draw_face(c, s, spot)
        }
        // A theme has one ink, so what cannot be pressed is a faint one there.
        let there = if on || c.theme().is_none() { 1. } else { 0.4 };
        c.fade(there, || {
            c.glyph_stamp(
                g,
                at.x + (at.w - 16.) / 2.,
                at.y + (at.h - 16.) / 2.,
                16.,
                ink,
            )
        })
    }
    /// A small window with a line in it, for the side bar and the panes.
    fn draw_window(&self, c: &Canvas, s: &Skin, spot: Spot, line: f32, on: bool) {
        let Some(at) = self.control(spot).map(|c| c.at) else {
            return;
        };
        self.draw_face(c, s, spot);
        let hot = self.over == Some(spot);
        let ink = if hot { WHITE } else { s.quiet() };
        marks::window(c, at.x + (at.w - 16.) / 2., at.mid() - 8., line, on, ink)
    }
    fn draw_foot(&self, c: &Canvas, s: &Skin) {
        let (l, foot) = (&self.layout, self.layout.foot);
        self.draw_window(c, s, Spot::Fold, 0.34, !self.is_folded());
        let y = foot.y + FOOT / 2. - 1.;
        let x = l.panes.first().map_or(0., |p| p.sheet.x) + INSET;
        let right = foot.right() - 8. - INSET;
        let pane = self.pane();
        self.draw_doing(c, s);
        let Some(mut end) = self.foot_ends(x, right) else {
            return;
        };
        let free = pane.folder.as_ref().and_then(|f| f.free);
        if let Some(free) = free.filter(|_| l.doing.is_none()) {
            let w = marks::figure(c, s, &words::free(free), right, y, true);
            end -= w + 24.
        }
        let (text, loud) = self.status();
        let ink = if loud { WHITE } else { s.quiet() };
        if loud {
            c.line_of(line(&text, x, y, end - x, 12., ink));
        } else {
            marks::figure(c, s, &text, x, y, false);
        }
    }
    /// The one line at the foot, and whether it wants to be read.
    pub fn status(&self) -> (String, bool) {
        if let Some(question) = self.question() {
            return (question, true);
        }
        if let Some(note) = &self.note {
            return (note.clone(), true);
        }
        let pane = self.pane();
        if self.has_page() {
            return (self.page_status(), false);
        }
        let Some(f) = pane.folder.as_ref().filter(|_| !pane.is_slow(self.now)) else {
            return (String::new(), false);
        };
        let text = if f.chosen.count() > 0 {
            words::selected(f.chosen.count(), f.count(), f.chosen.bytes())
        } else if !f.filter.trim().is_empty() {
            words::shown(f.count(), f.all)
        } else if let Some(going) = pane.going.as_ref().filter(|_| pane.partly) {
            words::reading(going.so_far.max(f.list.len()))
        } else if pane.partly {
            words::partly(f.count())
        } else {
            words::items(f.count())
        };
        (text, false)
    }
    /// What stands in a cell beside the name.
    pub fn cell(&self, f: &crate::Folder, entry: u32, by: By, out: &mut String) {
        out.clear();
        let i = entry as usize;
        let folder = f.list.is(i, FOLDER);
        match by {
            By::Name => out.push_str(&f.shown(entry)),
            By::From => {
                if let Some(folder) = f.list.was_in(i) {
                    out.push_str(&folder.to_string_lossy())
                }
            }
            By::Modified => {
                let time = f.list.time(i);
                // Nought is what a drive writes that keeps no dates.
                if time > 0 {
                    let shared = self.shared.borrow();
                    let (now, m) = (self.today, platform_win::listing::Moment::of(time));
                    words::moment(m, now, shared.day_first, shared.whole_day, out)
                }
            }
            By::Kind if folder => out.push_str(words::FOLDER),
            By::Kind => {
                let shared = self.shared.borrow();
                let ending = f.list.extension(f.list.kind(i));
                out.push_str(shared.kinds.words(ending).unwrap_or_default())
            }
            By::Size if !folder => words::size(f.list.size(i), out),
            By::Size => {}
        }
    }
    /// How wide the widest text in a column is, near what is in sight.
    pub(crate) fn widest(&self, pane: usize, by: By) -> f32 {
        let (Some(f), Some(l)) = (&self.panes()[pane].folder, self.layout.panes.get(pane)) else {
            return 0.;
        };
        let from = l.rows.start.saturating_sub(1000);
        let mut text = String::new();
        let head = words::column(by, f.is_bin());
        let head = self.renderer.line_width(head, 12., 0) + 18.;
        f.rows[from..(l.rows.end + 1000).min(f.rows.len())]
            .iter()
            .map(|entry| {
                self.cell(f, *entry, by, &mut text);
                self.renderer.line_width(&text, 12., TABULAR)
            })
            .fold(head, f32::max)
    }
    /// What a screen reader adds to a name.
    pub fn marks_of(&self, f: &crate::Folder, entry: u32) -> Vec<&'static str> {
        let i = entry as usize;
        let mut out = vec![];
        if f.list.is(i, FOLDER) {
            out.push(words::FOLDER)
        }
        if f.list.is(i, LINK) {
            out.push(words::LINK)
        }
        out.extend(words::cloud(&f.list, i));
        if f.list.is(i, platform_win::listing::HIDDEN) {
            out.push(words::HIDDEN)
        }
        if f.cut.has(entry) {
            out.push(words::CUT)
        }
        out
    }
}
