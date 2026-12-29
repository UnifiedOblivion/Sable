//! The list while something is typed. The best match stands on a plate of
//! its own with its picture, what it is and what Enter does with it. The
//! rest are one quiet line each. The plate and the word beside Enter are one
//! body that travels: they stand on whatever is chosen.
use super::places::{Form, Place};
use super::*;

/// The selection: where its plate stands, how far in from the plate's right
/// end the word beside Enter is, and how wide that is.
#[derive(Default)]
pub struct Plate {
    pub x: Spring,
    pub y: Spring,
    pub w: Spring,
    pub h: Spring,
    tail: Spring,
    chip: Spring,
}
/// Where the plate is going.
#[derive(Clone, Copy)]
pub(super) struct Goal {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    tail: f32,
    chip: f32,
}
impl Plate {
    pub(super) fn seat(&mut self, to: Goal) {
        self.x = Spring::new(to.x);
        self.y = Spring::new(to.y);
        self.w = Spring::new(to.w);
        self.h = Spring::new(to.h);
        self.tail = Spring::new(to.tail);
        self.chip = Spring::new(to.chip)
    }
    /// It slides to the chosen place and settles with a slight give.
    pub(super) fn step(&mut self, to: Goal, pace: f32, give: f32, dt: f32, reduce: bool) -> bool {
        self.y.sway(to.y, pace, give, dt, reduce)
            | self.x.step(to.x, pace, dt, reduce)
            | self.w.step(to.w, pace, dt, reduce)
            | self.h.step(to.h, pace, dt, reduce)
            | self.tail.step(to.tail, pace, dt, reduce)
            | self.chip.step(to.chip, pace, dt, reduce)
    }
}
/// The picture in a row, and where its middle stands: under the middle of
/// the best match's own.
const ICON: f32 = 24.;
const COLUMN: f32 = 48.;
/// Where every name starts.
const NAME: f32 = 86.;
/// The best match's picture.
const FACE: f32 = 44.;
/// From the end of a plate to what stands at the end of its row.
const TAIL: f32 = 14.;
/// A switch, and the room between it and what stands before it.
const SWITCH: f32 = 34.;
const BESIDE: f32 = 12.;

/// The room for the word beside Enter. The words are few, so the plate can
/// be placed, and pressed, before anything is measured.
fn chip_room(word: &str) -> f32 {
    match word {
        "Set level" => 98.,
        "Turn off" | "Turn on" => 92.,
        "Switch" => 84.,
        _ => 74.,
    }
}
impl Launcher {
    /// The row that offers to look for what was typed on the web.
    fn web_row_is(&self, e: &Entry) -> bool {
        self.web_row && e.target.as_ref() == "web"
    }
    /// What Enter does with what is chosen, in a word or two.
    pub(super) fn verb(&self) -> &'static str {
        let Some(e) = self.selected().filter(|_| self.answer.is_none()) else {
            return self.primary();
        };
        match self.primary() {
            "Toggle" => match self.switch(e) {
                Some(i) if self.states[i] == "On" => "Turn off",
                _ => "Turn on",
            },
            "Open" if self.ask_row_is(e) => "Ask",
            "Open" if e.kind == Kind::Command && !self.web_row_is(e) => "Run",
            word => word,
        }
    }
    pub(super) fn goal(&self) -> Goal {
        let Some(p) = self.place(self.search.index()) else {
            return Goal {
                x: 12.,
                y: 92.,
                w: self.left() - 24.,
                h: self.row_height(),
                tail: TAIL,
                chip: 0.,
            };
        };
        let switch = self
            .search
            .entry(self.search.hits[p.i].id)
            .is_some_and(|e| self.switch(e).is_some());
        let row = self.streamlined() && matches!(p.form, Form::Row | Form::Lead);
        Goal {
            x: p.x,
            y: p.y,
            w: p.w,
            h: p.h,
            tail: TAIL + if switch { SWITCH + BESIDE } else { 0. },
            chip: if row { chip_room(self.verb()) } else { 0. },
        }
    }
    /// How much of the plate lies on a place: one once it has come to rest.
    pub(super) fn near(&self, p: &Place) -> f32 {
        let (x, y) = (
            (self.plate.x.x - p.x).abs() / p.w.max(1.),
            (self.plate.y.x - self.scroll.x - p.y).abs() / p.h.max(1.),
        );
        (1. - x.max(y)).clamp(0., 1.)
    }
    pub(super) fn plate_radius(&self, c: &Canvas, p: Palette) -> f32 {
        if p.focus {
            c.pill(29.)
        } else {
            concentric(24., 12.)
        }
    }
    pub(super) fn draw_plate(&self, c: &Canvas, p: Palette) {
        let l = &self.plate;
        // It reaches a little toward the place it is gliding to, and is
        // whole again as it settles there.
        let reach = (l.y.v * 0.011).clamp(-7., 7.);
        let y = l.y.x - self.scroll.x;
        c.fade(self.edge(y, l.h.x), || {
            c.selection(
                l.x.x,
                y + 1. + reach.min(0.),
                l.w.x,
                l.h.x - 2. + reach.abs(),
                self.plate_radius(c, p),
                self.hue,
                p,
            )
        });
    }
    /// The list box of the streamlined layout.
    pub(super) fn draw_list(&self, c: &Canvas, p: Palette, open: f32) {
        if self.leads() {
            self.lead_light(c, p)
        }
        self.draw_plate(c, p);
        for (id, at, shown) in self.settle.leaving() {
            if let Some(e) = self.search.entry(id) {
                let at = Place {
                    y: at.y - self.scroll.x,
                    head: false,
                    ..at
                };
                c.opacity(open * shown * self.edge(at.y, at.h));
                self.quiet(c, e, &at, None, p)
            }
        }
        for at in self.visible() {
            let (offset, shown) = self.settle.seat(at.i);
            let at = Place {
                y: at.y + offset,
                ..at
            };
            let e = self.search.entry(self.search.hits[at.i].id).unwrap();
            // Each row carries its own light: how far it has arrived, and
            // how much of it is inside the list.
            c.opacity(open * shown * self.edge(at.y, at.h));
            if at.head {
                c.text(
                    self.heading(at.i, e),
                    if at.form == Form::Tile {
                        at.x + 10.
                    } else {
                        26.
                    },
                    at.y - 12.,
                    260.,
                    12.,
                    1,
                    p.secondary_ink(),
                )
            }
            match at.form {
                Form::Lead => self.lead(c, e, &at, p),
                Form::Tile => self.tile(c, e, &at, p),
                Form::Control => self.quick(c, e, &at, p),
                _ => {
                    let hot = self.warmth(at.i);
                    let r = self.plate_radius(c, p);
                    c.wash(at.x, at.y + 1., at.w, at.h - 2., r, hot);
                    self.quiet(c, e, &at, Some(at.i), p)
                }
            }
        }
        c.opacity(open);
        self.draw_chip(c, p)
    }
    pub(super) fn warmth(&self, i: usize) -> f32 {
        self.hover
            .amount(Hit::Row(i))
            .max(self.hover.amount(Hit::Toggle(i)))
    }
    /// The best match throws the colour of its own picture on its plate.
    fn lead_light(&self, c: &Canvas, p: Palette) {
        let Some(at) = self.visible().next().filter(|p| p.form == Form::Lead) else {
            return;
        };
        let Some(e) = self.search.entry(self.search.hits[at.i].id) else {
            return;
        };
        if p.contrast || p.focus {
            return;
        }
        let hue = self.face(e).map_or(self.hue, |img| c.image_accent(img));
        let on = 0.35 + 0.65 * self.near(&at);
        let shown = self.settle.seat(at.i).1 * self.edge(at.y, at.h);
        if p.dither > 0. {
            // Points stand under the picture alone, clear of its name.
            return c.halftone(
                at.x + 4.,
                at.y + 6.,
                NAME - at.x - 10.,
                at.h - 12.,
                hue,
                p.dither * 0.62 * on * shown,
            );
        }
        let r = self.plate_radius(c, p);
        let power = if p.light { 0.26 } else { 0.42 };
        c.radial(
            at.x,
            at.y + 1.,
            at.w,
            at.h - 2.,
            r,
            (COLUMN, at.y + at.h * 0.62),
            (at.w * 0.5, at.h * 1.1),
            &[(0., hue, power), (0.45, hue, power * 0.36), (1., hue, 0.)],
            on * shown,
        )
    }
    /// The picture that stands for a result, where it has one of its own.
    pub(super) fn face(&self, e: &Entry) -> Option<&Arc<Image>> {
        let images = &self.icons.as_ref()?.images;
        self.app(e)
            .and_then(|a| images.get(&a.id))
            .or_else(|| images.get(e.target.as_ref()))
    }
    /// The room at the end of a row that the word beside Enter takes while
    /// the plate is on it.
    fn chip_share(&self, at: &Place) -> f32 {
        self.near(at) * (self.plate.chip.x + BESIDE)
    }
    fn lead(&self, c: &Canvas, e: &Entry, at: &Place, p: Palette) {
        let tall = at.h > 60.;
        let mid = at.y + at.h / 2.;
        let size = if tall { FACE } else { 36. };
        let hot = self.warmth(at.i);
        c.wash(
            at.x,
            at.y + 1.,
            at.w,
            at.h - 2.,
            self.plate_radius(c, p),
            hot,
        );
        let seat = (COLUMN - size / 2., mid - size / 2., size);
        let web = self.web_row_is(e);
        let shot = self
            .artifact(e)
            .and_then(|a| self.shelf.cards.get(&a.id))
            .filter(|_| tall);
        if web {
            c.meridian_globe(seat.0, seat.1, size, 0.6, self.hue)
        } else if let Some(img) = shot {
            // A capture is its own picture, at the shape its card keeps.
            let (w, h) = (64., 32.);
            let (x, y) = (COLUMN - w / 2. + 2., mid - h / 2.);
            c.inked(false, || {
                c.shadow(x, y, w, h, 6., 6.);
                c.rounded_image_arc(img, x, y, w, h, 6., false);
                c.ring(x, y, w, h, 6., WHITE, 0.2, c.px)
            })
        } else {
            self.icon(c, e, seat, self.sheen(at.i), p)
        }
        self.running_beside(c, e, (COLUMN - size / 2. - 6., mid, 20.), at, p);
        let (title, about) = (self.title(e), self.about(e, web));
        let x = NAME;
        let mut end = at.x + at.w - TAIL;
        if let Some(k) = self.switch(e) {
            end -= SWITCH;
            self.bare_switch(c, k, end, mid, Hit::Toggle(at.i));
            end -= BESIDE
        }
        end -= self.chip_share(at);
        // A level is read off its rule before its number.
        if let Some(level) = self.level_of(e) {
            end -= 132.;
            c.tick_gauge((end, mid - 8., 120., 16.), level, None, self.hue, p)
        }
        let room = (end - x).max(40.);
        let (big, small) = if tall { (19., 13.) } else { (16., 12.) };
        let gap = if tall { 12. } else { 9.5 };
        let lift = if about.is_empty() { 0. } else { gap };
        self.name(c, &title, (x, mid - lift), room, big, p);
        c.text(
            &about,
            x,
            mid + gap - 0.5,
            room,
            small,
            0,
            p.secondary_ink(),
        )
    }
    /// A name with what was typed in it at full strength, and the rest a
    /// step quieter.
    fn name(&self, c: &Canvas, title: &str, (x, y): (f32, f32), w: f32, size: f32, p: Palette) {
        let marked = !self.query.trim().is_empty() && !p.contrast;
        let ink = if marked { LIGHT } else { WHITE };
        // Accent over ink in glass, plain ink where the page is print. With
        // a bright desktop behind it, less of the accent still reads.
        let mark = if p.style == InterfaceStyle::Sable {
            mix(self.hue, p.ink(), if p.glass { 0.84 } else { 0.72 })
        } else {
            p.ink()
        };
        c.label(title, x, y, w, size, 1, ink, self.query.trim(), mark)
    }
    /// A mark at the outer side of an app that is open.
    fn running_beside(
        &self,
        c: &Canvas,
        e: &Entry,
        (x, mid, length): (f32, f32, f32),
        at: &Place,
        p: Palette,
    ) {
        if self.app(e).is_some_and(|a| !a.windows.is_empty()) {
            c.running(x, mid, length, true, self.near(at), p)
        }
    }
    /// One result on one quiet line. `i` is its place in the list, and none
    /// for one that has just left it.
    fn quiet(&self, c: &Canvas, e: &Entry, at: &Place, i: Option<usize>, p: Palette) {
        let secondary = p.secondary_ink();
        let mid = at.y + at.h / 2.;
        let compact = at.h < 38.;
        let size = if compact { 13.5 } else { 14.5 };
        let icon = if compact { 20. } else { ICON };
        let seat = (COLUMN - icon / 2., mid - icon / 2., icon);
        let web = self.web_row_is(e);
        if web {
            c.meridian_globe(seat.0, seat.1, icon, 0.6, self.hue)
        } else {
            self.icon(c, e, seat, i.map_or(1., |i| self.sheen(i)), p)
        }
        self.running_beside(c, e, (COLUMN - icon / 2. - 8., mid, 14.), at, p);
        let mut end = at.x + at.w - TAIL;
        let switch = self.switch(e).zip(i);
        if let Some((k, i)) = switch {
            self.bare_switch(c, k, end - SWITCH, mid, Hit::Toggle(i));
            end -= SWITCH + BESIDE
        }
        if i.is_some() {
            end -= self.chip_share(at)
        }
        let low = level(mid, size, 12.5);
        let mut facts = |text: &str, w: f32, weight: u8| {
            c.text_right(text, end - w, low, w, 12.5, weight, secondary);
            end -= w
        };
        if let Some(info) = e.file_info.as_deref() {
            if self.prefs.search_file_details {
                facts(&platform_win::files::size(info.bytes), 68., 0);
                facts(&file_type(e), 52., 1);
            }
        } else if let Some(a) = self.artifact(e) {
            facts(&crate::shelf::age(a.at), 84., 0)
        } else if switch.is_none() && !web {
            let state = self.state(e);
            let said = if !state.is_empty() {
                state
            } else if e.kind == Kind::Settings {
                place_of(e)
            } else {
                String::new()
            };
            if !said.is_empty() {
                let w = (c.measure(&said, 12.5, 0) + 2.).min(170.);
                facts(&said, w, 0)
            }
        }
        let room = (end - BESIDE - NAME).max(40.);
        self.name(c, &self.title(e), (NAME, mid), room, size, p)
    }
    /// A switch without its word. The plate says what a press will do.
    pub(super) fn bare_switch(&self, c: &Canvas, k: usize, x: f32, mid: f32, hit: Hit) {
        let hot = self.hover.amount(hit);
        let held = self.pressed == Some(hit);
        c.switch(x, mid - 9.5, self.knobs[k].x, hot > 0.5, held, self.hue)
    }
    /// Where a switch can be pressed: its row's height, and past its ends.
    pub(super) fn on_switch(&self, at: &Place, x: f32, y: f32) -> bool {
        let start = at.x + at.w - TAIL - SWITCH;
        let mid = at.y + at.h / 2.;
        (start - 6. ..at.x + at.w).contains(&x) && (mid - 17. ..mid + 17.).contains(&y)
    }
    /// A share of the whole, where the state is a level.
    pub(super) fn level_of(&self, e: &Entry) -> Option<f32> {
        let share = self.state(e);
        let share = share.strip_suffix('%')?.parse::<f32>().ok()?;
        Some(share / 100.)
    }
    /// What the best match is and where it stands, on one line.
    pub(super) fn about(&self, e: &Entry, web: bool) -> String {
        if let Some(d) = self.direct(e) {
            return d.detail();
        }
        let mut line = String::new();
        let mut add = |part: &str| {
            if !part.is_empty() {
                line.push_str(if line.is_empty() { "" } else { "  ·  " });
                line.push_str(part)
            }
        };
        if web {
            return "Opens in your default browser".into();
        }
        if self.ask_row_is(e) {
            return if self.request {
                "Runs on this PC. Shown in the Notch"
            } else {
                "Answered in the Notch"
            }
            .into();
        }
        let details = self.prefs.search_file_details;
        if self.prefs.search_type_labels && !(details && e.file_info.is_some()) {
            add(match (self.artifact(e), e.kind) {
                (Some(a), _) => crate::shelf::caption(a).0,
                (_, Kind::App) => "App",
                (_, Kind::Settings) => "Windows setting",
                (_, Kind::Toggle) => "Quick control",
                (_, Kind::File) if e.file_info.is_none() => "Folder",
                (_, Kind::File) => "File",
                _ => "Sable command",
            })
        }
        if let Some(info) = e.file_info.as_deref() {
            if details {
                add(&file_type(e));
                add(&platform_win::files::size(info.bytes))
            }
            if self.prefs.preview_paths {
                add(&e.synonym)
            }
            add(&info.modified_ms.map_or_else(String::new, crate::shelf::age))
        } else if let Some(a) = self.artifact(e) {
            let (_, size, age) = crate::shelf::caption(a);
            add(&size);
            add(&age)
        } else if let Some(a) = self.app(e) {
            match a.windows.len() {
                0 => (),
                1 => add("1 window open"),
                n => add(&format!("{n} windows open")),
            }
        } else {
            if matches!(e.kind, Kind::Settings | Kind::Toggle) {
                add(&place_of(e))
            }
            add(&self.state(e))
        }
        line
    }
    /// The word beside Enter, at the end of the plate it travels with.
    fn draw_chip(&self, c: &Canvas, p: Palette) {
        let l = &self.plate;
        let w = l.chip.x;
        if w < 40. || self.menu.is_some() {
            return;
        }
        let y = l.y.x - self.scroll.x;
        let shown = self.edge(y, l.h.x);
        // It stands taller on the best match than on a row.
        let h = 26. + 8. * ((l.h.x - 40.) / 32.).clamp(0., 1.);
        let (x, mid) = (l.x.x + l.w.x - l.tail.x - w, y + l.h.x / 2.);
        let press = f32::from(self.pressed == Some(Hit::Row(self.search.index())));
        c.fade(shown, || {
            c.lozenge(
                Lozenge {
                    x,
                    y: mid - h / 2.,
                    w,
                    h,
                    r: c.pill(h).min(10.),
                    press,
                    pull: (0., 0.),
                },
                self.hue,
                p,
            );
            let size = 12.5 + 0.5 * ((h - 26.) / 8.);
            c.text(self.verb(), x + 12., mid - 0.5, w - 38., size, 1, WHITE);
            c.glyph(Glyph::Return, x + w - 26., mid - 8., 16., p.secondary_ink())
        })
    }
    /// The name over a group.
    fn heading(&self, i: usize, e: &Entry) -> &'static str {
        match self.sections.get(i).copied() {
            Some("RECENTLY OPENED") if self.stage() => "Recent",
            Some(name) => section_title(name),
            None => section_title(kind_heading(e.kind, false)),
        }
    }
}
/// The part of Windows a setting belongs to.
fn place_of(e: &Entry) -> String {
    let whole = description(e);
    whole.split('›').next().unwrap_or("").trim().to_owned()
}
