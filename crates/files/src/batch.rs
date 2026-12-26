//! New names for several files at once: a pattern, what to find in the old
//! ones and what to put in its place, and the number to begin with. The old
//! and the new names stand side by side, and nothing is done before Enter.
use crate::{
    layout::{thumb, Layout, INSET, SMALL, TEXT},
    names::{self, Bad},
    pane::glided,
    sheet::Sheet,
    words, Chosen, Deed, Field, Files, Folder, Key, Mods, Part, Rect, Spot, Want,
};
use platform_win::listing::{Listing, FOLDER};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    path::PathBuf,
    sync::Arc,
};

/// The fields, in the order they are gone through.
pub(crate) const NAME: usize = 0;
pub(crate) const START: usize = 1;
pub(crate) const FIND: usize = 2;
pub(crate) const REPLACE: usize = 3;
pub(crate) const WELLS: [usize; 4] = [NAME, START, FIND, REPLACE];
/// The two buttons come after them.
const CANCEL: usize = 4;
const DO: usize = 5;
const STOPS: usize = 6;
/// More files than this are not renamed at once.
pub const MOST: usize = 20_000;

/// From the edge of a field to its text.
pub(crate) const PAD: f32 = 10.;
/// What stands on the sheet, from top to bottom.
const HEAD: f32 = 38.;
const LABEL: f32 = 18.;
const FIELD: f32 = 28.;
const BETWEEN: f32 = 8.;
const FOOT: f32 = 46.;
/// One old name and its new one.
pub(crate) const LINE: f32 = 26.;
const STARTS: f32 = 84.;

/// What can be pressed on the sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// The sheet itself.
    Sheet,
    Field(usize),
    /// Put the old name, or a number, where the caret is in the pattern.
    Old,
    Number,
    Cancel,
    Rename,
    Thumb,
    Track(bool),
}
/// Where everything on the sheet is.
#[derive(Clone, Debug, Default)]
pub struct Places {
    pub at: Rect,
    /// It is not on its way back.
    pub open: bool,
    pub fields: [Rect; 4],
    /// There is room for a word over each field.
    pub labels: bool,
    /// What has a word on it, and can be pressed.
    pub buttons: Vec<(Press, Rect, String)>,
    /// The names that are in sight, and where they are.
    pub list: Rect,
    pub rows: Range<usize>,
    pub thumb: Option<Rect>,
}
impl Places {
    /// The same so far away from its place.
    pub(crate) fn moved(&self, (x, y): (f32, f32)) -> Self {
        let by = |r: Rect| Rect::new(r.x + x, r.y + y, r.w, r.h);
        let mut all = self.clone();
        all.at = by(all.at);
        all.list = by(all.list);
        all.fields = all.fields.map(by);
        all.thumb = all.thumb.map(by);
        all.buttons.iter_mut().for_each(|b| b.1 = by(b.1));
        all
    }
}
/// A file, and what it is called.
struct Old {
    entry: u32,
    name: String,
    folder: bool,
}
pub struct Batch {
    pub(crate) sheet: Sheet,
    list: Arc<Listing>,
    /// The next reading goes by the names, as in the folder itself
    /// ([`Folder::renewed`]).
    by_name: bool,
    /// In the order they are shown.
    of: Vec<Old>,
    pub fields: [Field; 4],
    /// The field or the button the keyboard is on.
    pub at: usize,
    /// The new name of each, and what is wrong with it.
    new: Vec<(String, Option<Bad>)>,
    /// How many get another name, and how many cannot have theirs.
    pub changed: usize,
    pub bad: usize,
    pub top: f64,
    glide: Option<f64>,
}
/// Whether a letter may be written in a field.
pub(crate) fn may(field: usize, c: char) -> bool {
    match field {
        START => c.is_ascii_digit(),
        // These two stand for the old name and for a digit. No name has them.
        NAME if "*?".contains(c) => true,
        _ => !names::is_forbidden(c),
    }
}
/// A text with something else in the place of all that is sought in it, in
/// whatever capitals that is written.
fn replaced(text: &str, find: &str, with: &str) -> String {
    let wanted: Vec<char> = names::fold(find).chars().collect();
    if wanted.is_empty() {
        return text.into();
    }
    // One letter of the one is one of the other.
    let all: Vec<char> = text.chars().collect();
    let folded: Vec<char> = names::fold(text).chars().collect();
    let (mut out, mut i) = (String::new(), 0);
    while i < all.len() {
        if folded[i..].starts_with(&wanted) {
            out.push_str(with);
            i += wanted.len()
        } else {
            out.push(all[i]);
            i += 1
        }
    }
    out
}
/// A pattern with the old name and the number in it. One that has neither
/// gets the number at its end, or all files would be called the same.
fn filled(pattern: &str, old: &str, number: u64) -> String {
    let mut out = String::new();
    let mut letters = pattern.chars().peekable();
    while let Some(c) = letters.next() {
        match c {
            '*' => out.push_str(old),
            '?' => {
                let mut wide = 1;
                while letters.next_if_eq(&'?').is_some() {
                    wide += 1
                }
                out.push_str(&format!("{number:0wide$}"))
            }
            c => out.push(c),
        }
    }
    if !pattern.contains(['*', '?']) {
        out.push_str(&format!(" ({number})"))
    }
    out
}
impl Batch {
    /// The field that is written in, unless the keyboard is on a button.
    pub(crate) fn field_on(&self) -> Option<usize> {
        (self.at < WELLS.len()).then_some(self.at)
    }
    /// What the keyboard is on.
    pub fn on(&self) -> Option<Press> {
        match self.at {
            CANCEL => Some(Press::Cancel),
            DO => Some(Press::Rename),
            _ => self.field_on().map(Press::Field),
        }
    }
    pub fn count(&self) -> usize {
        self.of.len()
    }
    /// An old name, its new one, and what is wrong with that.
    pub fn line(&self, i: usize) -> (&str, &str, Option<Bad>) {
        (&self.of[i].name, &self.new[i].0, self.new[i].1)
    }
    /// What is in sight of a line.
    pub fn place(&self, l: &Places, i: usize) -> Rect {
        let y = l.list.y + (i as f64 * f64::from(LINE) - self.top) as f32;
        let (top, foot) = (y.max(l.list.y), (y + LINE).min(l.list.foot()));
        Rect::new(l.list.x, top, l.list.w, (foot - top).max(0.))
    }
    /// Nothing keeps the names from being given.
    pub fn is_ready(&self) -> bool {
        self.changed > 0 && self.bad == 0
    }
    fn most(&self, high: f32) -> f64 {
        (self.of.len() as f64 * f64::from(LINE) - f64::from(high)).max(0.)
    }
    /// The name one file gets.
    fn name(&self, i: usize) -> String {
        let old = &self.of[i];
        let text = |field: usize| self.fields[field].text.as_str();
        let (stem, ending) = old.name.split_at(names::ending_at(&old.name, old.folder));
        let stem = replaced(stem, text(FIND), text(REPLACE));
        let from = text(START).parse().unwrap_or(1u64);
        let pattern = match text(NAME) {
            "" => "*",
            pattern => pattern,
        };
        let new = filled(pattern, &stem, from.saturating_add(i as u64));
        if new.trim().is_empty() {
            // Its ending alone is no name.
            return String::new();
        }
        names::trimmed(&(new + ending)).into()
    }
    /// Work out all names anew, and which of them cannot be given.
    fn name_all(&mut self, f: &Folder) {
        let new: Vec<String> = (0..self.of.len()).map(|i| self.name(i)).collect();
        // Two files of different folders may well be called the same.
        let within = |entry: u32| f.list.folder(entry as usize);
        let mut there: HashMap<(u32, String), usize> = HashMap::new();
        for (old, name) in self.of.iter().zip(&new) {
            let place = (within(old.entry), names::fold(name));
            *there.entry(place).or_default() += 1
        }
        // The names of all others in the folder. Those of the files that are
        // renamed are free, for whichever of them wants one.
        let mut mine = Chosen::default();
        for old in &self.of {
            mine.set(&f.list, old.entry, true)
        }
        let mut taken: HashSet<(u32, String)> = HashSet::new();
        let mut at = (0, String::new());
        let others = |i: &u32| !mine.has(*i) && !f.gone.contains_key(i);
        for i in (0..f.list.len() as u32).filter(others) {
            at.0 = within(i);
            names::fold_into(&String::from_utf8_lossy(f.called_now(i)), &mut at.1);
            if there.contains_key(&at) {
                taken.insert(at.clone());
            }
        }
        let wrong = |entry: u32, name: &str| {
            let at = (within(entry), names::fold(name));
            names::wrong(name)
                .or_else(|| taken.contains(&at).then_some(Bad::Taken))
                .or_else(|| (there[&at] > 1).then_some(Bad::Twice))
        };
        let named = self.of.iter().zip(new);
        let named = named.map(|(old, name)| {
            let bad = wrong(old.entry, &name);
            (name, bad)
        });
        self.new = named.collect();
        self.bad = self.new.iter().filter(|n| n.1.is_some()).count();
        let others = self.of.iter().zip(&self.new);
        self.changed = others.filter(|(old, new)| old.name != new.0).count()
    }
    /// The folder was read once more while the sheet was open.
    fn follow(&mut self, f: &Folder) {
        if Arc::ptr_eq(&self.list, &f.list) {
            return;
        }
        let by_name = std::mem::take(&mut self.by_name);
        let now = if by_name || f.list.is_search() || self.list.is_search() {
            // By the name each has now: the old one of a file that was
            // renamed may be that of another.
            let mut slots: HashMap<PathBuf, usize> = HashMap::new();
            for (slot, old) in self.of.iter().enumerate() {
                let folder = self.list.folder_in(&f.path, old.entry as usize);
                slots.insert(folder.join(&old.name), slot);
            }
            let mut now = vec![None; self.of.len()];
            let there = (0..f.list.len() as u32).filter(|i| !f.gone.contains_key(i));
            for i in there {
                if let Some(slot) = slots.get(&f.path_of(i)) {
                    now[*slot] = Some(i)
                }
            }
            now
        } else {
            let entries: Vec<u32> = self.of.iter().map(|o| o.entry).collect();
            f.list.follow(&self.list, &entries)
        };
        self.list = f.list.clone();
        let of = std::mem::take(&mut self.of).into_iter().zip(now);
        self.of = of
            .filter_map(|(old, entry)| {
                let entry = entry?;
                let name = f.shown(entry).into_owned();
                Some(Old { entry, name, ..old })
            })
            .collect();
        self.name_all(f)
    }
}
impl Files {
    /// The sheet for new names, unless it is on its way back.
    pub fn batch(&self) -> Option<&Batch> {
        self.batch.as_ref().filter(|b| !b.sheet.is_leaving())
    }
    pub(crate) fn batch_mut(&mut self) -> Option<&mut Batch> {
        self.batch.as_mut().filter(|b| !b.sheet.is_leaving())
    }
    pub(crate) fn begin_batch(&mut self, all: Vec<u32>) {
        if all.len() > MOST {
            self.note = Some(words::too_many_names(MOST));
            return;
        }
        self.leave_address();
        self.close_peek();
        self.part = Part::List;
        let sheet = self.sheet();
        let Some(f) = self.pane().folder.as_ref() else {
            return;
        };
        let old = |entry: u32| Old {
            entry,
            name: f.shown(entry).into_owned(),
            folder: f.list.is(entry as usize, FOLDER),
        };
        let field = |text: &str| Field::new(text.into());
        let mut batch = Batch {
            sheet,
            list: f.list.clone(),
            by_name: !f.renewed.is_empty(),
            of: all.into_iter().map(old).collect(),
            fields: [field("*"), field("1"), field(""), field("")],
            at: NAME,
            new: vec![],
            changed: 0,
            bad: 0,
            top: 0.,
            glide: None,
        };
        batch.name_all(f);
        self.batch = Some(batch)
    }
    /// Something was written in one of the fields.
    pub(crate) fn batch_changed(&mut self) {
        let Some(mut batch) = self.batch.take() else {
            return;
        };
        if let Some(f) = &self.pane().folder {
            batch.name_all(f)
        }
        self.batch = Some(batch)
    }
    /// Put the sheet away. The names stay as they are.
    pub(crate) fn close_batch(&mut self) {
        let (now, motion, to) = (self.now, self.motion, self.place_of_choice());
        let stays = self
            .batch_mut()
            .is_none_or(|b| b.sheet.leave(to, now, motion));
        if !stays {
            self.batch = None
        }
    }
    /// Give all of them their names, if every one can have its own.
    fn give_names(&mut self) {
        // The folder may have been read since the last picture.
        if let Some(mut b) = self.batch.take() {
            let mut same = true;
            if let Some(f) = &self.pane().folder {
                let seen = |b: &Batch| -> Vec<(String, String)> {
                    let all = b.of.iter().zip(&b.new);
                    all.map(|(old, new)| (old.name.clone(), new.0.clone()))
                        .collect()
                };
                if !Arc::ptr_eq(&b.list, &f.list) {
                    let before = seen(&b);
                    b.follow(f);
                    same = before == seen(&b)
                }
            }
            self.batch = Some(b);
            if !same {
                // These are not the names that were agreed to.
                self.note = Some(words::OTHER_NAMES.into());
                return;
            }
        }
        let Some(b) = self.batch() else { return };
        if let Some(first) = b.new.iter().position(|n| n.1.is_some()) {
            return self.show_line(first);
        }
        let all = b.of.iter().zip(&b.new);
        let all = all.filter(|(old, new)| old.name != new.0);
        let all: Vec<_> = all.map(|(old, new)| (old.entry, new.0.clone())).collect();
        self.close_batch();
        if all.is_empty() {
            return;
        }
        if let Some(f) = &mut self.pane_mut().folder {
            let change = f.call(all);
            self.want(Want::Change(change))
        }
    }
    /// Scroll as little as brings a line into sight.
    fn show_line(&mut self, i: usize) {
        let high = self.layout.batch.as_ref().map_or(0., |l| l.list.h);
        if let Some(b) = self.batch_mut() {
            let top = i as f64 * f64::from(LINE);
            let least = top + f64::from(LINE - high);
            b.top = b.top.min(top).max(least).clamp(0., b.most(high));
            b.glide = None
        }
    }
    /// A key while the sheet is open. False where it means something else,
    /// and the sheet goes.
    pub(crate) fn batch_key(&mut self, key: Key, m: Mods, again: bool) -> bool {
        let high = self.layout.batch.as_ref().map_or(0., |l| l.list.h);
        let Some(b) = self.batch_mut() else {
            return false;
        };
        let plain = !m.ctrl && !m.alt;
        let page = f64::from((high - LINE).max(LINE));
        match key {
            Key::Escape => self.close_batch(),
            Key::Enter if again => {}
            Key::Enter if b.at == CANCEL => self.close_batch(),
            Key::Enter => self.give_names(),
            Key::Space if b.at == CANCEL => self.close_batch(),
            Key::Space if b.at == DO => self.give_names(),
            Key::Tab if plain => {
                let on = if m.shift { STOPS - 1 } else { 1 };
                b.at = (b.at + on) % STOPS;
                if let Some(field) = b.field_on() {
                    b.fields[field].all()
                }
            }
            // The names scroll while the caret stays where it is.
            Key::Up if plain => self.turn_batch(-f64::from(LINE), false),
            Key::Down if plain => self.turn_batch(f64::from(LINE), false),
            Key::PageUp if plain => self.turn_batch(-page, false),
            Key::PageDown if plain => self.turn_batch(page, false),
            _ if self.well_key(key, m) => {}
            _ if Deed::of(key, m).is_some() => {
                self.close_batch();
                return false;
            }
            _ => {}
        }
        true
    }
    /// Scroll the names by so much, or have them glide there.
    fn turn_batch(&mut self, by: f64, whole: bool) {
        let high = self.layout.batch.as_ref().map_or(0., |l| l.list.h);
        let Some(b) = self.batch_mut() else { return };
        let to = (b.glide.unwrap_or(b.top) + by).clamp(0., b.most(high));
        b.glide = whole.then_some(to);
        if !whole {
            b.top = to
        }
    }
    /// A turn of the wheel over the sheet. True where that was so.
    pub(crate) fn wheel_batch(&mut self, by: f64, whole: bool) -> bool {
        let at = self.layout.batch.as_ref().map(|l| l.at);
        let over = self.pointer.is_some_and(|p| at.is_some_and(|at| at.has(p)));
        if over {
            self.turn_batch(by, whole)
        }
        over
    }
    pub(crate) fn step_batch(&mut self, dt: f64) -> bool {
        let (now, px) = (self.now, 1. / f64::from(self.scale));
        let Some(b) = &mut self.batch else {
            return false;
        };
        if b.glide.is_some_and(|to| glided(&mut b.top, to, dt, px)) {
            b.glide = None
        }
        b.glide.is_some() || b.sheet.moves(now) || b.sheet.is_leaving()
    }
    /// The thumb beside the names is pulled to here.
    pub(crate) fn batch_thumb_to(&mut self, y: f32) {
        let Some(l) = &self.layout.batch else { return };
        let (list, thumb) = (l.list, l.thumb.map_or(0., |t| t.h));
        if let Some(b) = self.batch_mut() {
            let way = (list.h - 8. - thumb).max(1.);
            let part = ((y - list.y - 4.) / way).clamp(0., 1.);
            b.top = (f64::from(part) * b.most(list.h)).round();
            b.glide = None
        }
    }
    /// Something on the sheet was pressed.
    pub(crate) fn press_batch(&mut self, what: Press) {
        let page = self.layout.batch.as_ref().map_or(0., |l| l.list.h - LINE);
        let whole = self.motion;
        let Some(b) = self.batch_mut() else { return };
        let digits = b.of.len().to_string().len();
        match what {
            Press::Cancel => self.close_batch(),
            Press::Rename => self.give_names(),
            Press::Field(i) => b.at = i,
            Press::Old | Press::Number => {
                b.at = NAME;
                self.write(&match what {
                    Press::Old => "*".into(),
                    // As many as the last of them has.
                    _ => "?".repeat(digits),
                })
            }
            Press::Track(down) => {
                let by = f64::from(page) * if down { 1. } else { -1. };
                self.turn_batch(by, whole)
            }
            Press::Sheet | Press::Thumb => {}
        }
    }
    pub(crate) fn lay_batch(&mut self, l: &mut Layout) {
        if self.batch.as_ref().is_some_and(|b| self.is_over(&b.sheet)) {
            self.batch = None
        }
        let Some(mut b) = self.batch.take() else {
            return;
        };
        if let Some(f) = &self.pane().folder {
            b.follow(f)
        }
        let list = l.panes[self.at_pane().min(l.panes.len() - 1)].list;
        let p = self.places(&mut b, list);
        // While it goes back nothing on it can be pressed.
        if p.open {
            let mut press = |what: Press, at: Rect, name: &str| l.add(Spot::Batch(what), at, name);
            press(Press::Sheet, p.at, "");
            for i in WELLS {
                press(Press::Field(i), p.fields[i], words::BATCH[i])
            }
            for (what, at, name) in &p.buttons {
                press(*what, *at, name)
            }
            if let Some(t) = p.thumb {
                let bar = |y: f32, foot: f32| Rect::new(t.x - 4., y, 14., (foot - y).max(0.));
                press(Press::Track(false), bar(p.list.y, t.y), "");
                press(Press::Track(true), bar(t.foot(), p.list.foot()), "");
                press(Press::Thumb, bar(t.y, t.foot()), "")
            }
        }
        l.batch = Some(p);
        self.batch = Some(b)
    }
    fn places(&self, b: &mut Batch, list: Rect) -> Places {
        let r = &self.renderer;
        let at = b.sheet.lay(list);
        let inner = Rect::new(at.x + INSET + 4., at.y, at.w - 2. * INSET - 8., at.h);
        let labels = at.h >= 300.;
        let over = if labels { LABEL } else { 0. };
        let mut p = Places {
            at,
            open: !b.sheet.is_leaving(),
            labels,
            ..Default::default()
        };
        let mut y = at.y + HEAD + over;
        let first = (inner.w - STARTS - BETWEEN).max(80.);
        let half = (inner.w - BETWEEN) / 2.;
        for (row, (a, b), wide) in [(0, (NAME, START), first), (1, (FIND, REPLACE), half)] {
            let y = y + row as f32 * (over + FIELD + BETWEEN);
            p.fields[a] = Rect::new(inner.x, y, wide, FIELD);
            let x = inner.x + wide + BETWEEN;
            p.fields[b] = Rect::new(x, y, inner.right() - x, FIELD)
        }
        if labels {
            // Beside the word over the pattern, what may stand in it.
            let mut x = p.fields[NAME].right();
            let named = r.line_width(words::BATCH[NAME], SMALL, 0) + 12.;
            for (what, name) in [
                (Press::Number, words::NUMBER_SIGN),
                (Press::Old, words::OLD_SIGN),
            ] {
                let w = r.line_width(name, SMALL, 0) + 14.;
                x -= w;
                if x > inner.x + named {
                    let at = Rect::new(x, y - LABEL - 2., w, 18.);
                    p.buttons.push((what, at, name.into()))
                }
                x -= 4.
            }
        }
        y += over + 2. * FIELD + 2. * BETWEEN;
        let foot = at.foot() - FOOT;
        p.list = Rect::new(at.x, y, at.w, (foot - y).max(0.));
        b.top = b.top.clamp(0., b.most(p.list.h));
        let line = f64::from(LINE);
        let from = (b.top / line) as usize;
        let to = ((b.top + f64::from(p.list.h)) / line).ceil() as usize;
        p.rows = from..to.min(b.of.len());
        if p.list.h > LINE {
            p.thumb = thumb(p.list, b.top, b.most(p.list.h))
        }
        let mut x = inner.right();
        for (what, name) in [
            (Press::Rename, words::rename_all(b.changed)),
            (Press::Cancel, words::CANCEL.into()),
        ] {
            let w = r.line_width(&name, TEXT, 1).ceil() + 28.;
            x -= w;
            p.buttons
                .push((what, Rect::new(x, foot + 8., w, 30.), name));
            x -= BETWEEN
        }
        p
    }
    /// Bring the keyboard to a part of the sheet.
    pub(crate) fn reach_batch(&mut self, what: Press) {
        let Some(b) = self.batch_mut() else { return };
        match what {
            Press::Field(i) => b.at = i,
            Press::Cancel => b.at = CANCEL,
            Press::Rename => b.at = DO,
            _ => {}
        }
    }
    /// The button the keyboard is on.
    pub(crate) fn batch_stop(&self) -> Option<Press> {
        self.batch()?.on().filter(|p| !matches!(p, Press::Field(_)))
    }
}

#[test]
fn a_pattern_makes_a_name_of_the_old_one_and_a_number() {
    for (pattern, old, number, new) in [
        ("*", "a b", 1, "a b"),
        ("x * y", "a", 1, "x a y"),
        ("Holiday ???", "a", 7, "Holiday 007"),
        ("??-*", "a", 123, "123-a"),
        ("Holiday", "a", 2, "Holiday (2)"),
        ("**?", "a", 3, "aa3"),
        ("? ??", "a", 4, "4 04"),
        ("C# *", "日本", 1, "C# 日本"),
    ] {
        assert_eq!(filled(pattern, old, number), new, "{pattern}")
    }
}
#[test]
fn what_is_sought_is_found_in_any_capitals() {
    for (text, find, with, new) in [
        ("IMG_img_Img", "img", "x", "x_x_x"),
        ("aaa", "aa", "b", "ba"),
        ("ÄRGER ärger", "ärg", "", "ER er"),
        ("straße", "SS", "x", "straße"),
        ("a", "", "x", "a"),
        ("a", "abc", "x", "a"),
        ("a.b", ".", "", "ab"),
    ] {
        assert_eq!(replaced(text, find, with), new, "{text} {find}")
    }
}
