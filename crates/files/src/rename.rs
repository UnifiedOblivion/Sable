//! A new name for a file, written where the old one stands. The files keep
//! their order until the last name is written, so that Tab goes on to the
//! one that was seen below.
use crate::{
    layout::{Layout, GAP, INSET, TEXT},
    menu::{Change, Refusal},
    names::{self, Bad},
    ticket, words, Deed, Field, Files, Folder, Key, Mods, Part, Rect, Spot, Want,
};
use platform_win::listing::{By, FOLDER};
use std::{collections::HashMap, path::PathBuf, sync::Arc};

/// From the edge of the box to what is written in it, and how high it is.
pub(crate) const PAD: f32 = 6.;
const HIGH: f32 = 24.;
/// The least room to write in, and the most below a picture.
const LEAST: f32 = 96.;
const MOST: f32 = 300.;
/// What is said about a name, below its box: its letters and its width.
pub(crate) const NOTE: f32 = 12.;
const NOTE_WIDE: f32 = 380.;

/// A name that is being written.
#[derive(Clone)]
pub struct Naming {
    pub(crate) entry: u32,
    pub field: Field,
    /// As the file is called now.
    old: String,
    folder: bool,
    /// The files as they were shown when the first name was begun.
    order: Arc<Vec<u32>>,
    /// What there is to say about the name, below the box.
    pub note: Option<String>,
    /// It was said that the file gets another ending. The next Enter means
    /// it.
    warned: bool,
    /// How often F2 has marked another part of it.
    step: u8,
}
/// A name that was given, and the change it was given with.
#[derive(Clone)]
pub(crate) struct Called {
    pub name: String,
    /// The path it had before.
    pub from: PathBuf,
    pub number: u64,
    /// The file has it by now.
    pub done: bool,
    /// A search that goes on now began after it was given.
    pub before: bool,
}
impl Naming {
    /// The same file in another reading of its folder. None when it is gone.
    pub(crate) fn follow(mut self, map: impl Fn(&[u32]) -> Vec<Option<u32>>) -> Option<Self> {
        self.entry = map(&[self.entry])[0]?;
        self.order = Arc::new(map(&self.order).into_iter().flatten().collect());
        Some(self)
    }
    fn mark(&mut self) {
        let part = names::part(&self.field.text, self.folder, self.step);
        (self.field.mark, self.field.caret) = (part.start, part.end)
    }
    /// Another text in the box, marked as at the beginning.
    fn put(&mut self, text: String) {
        self.field = Field::new(text);
        self.step = 0;
        self.mark()
    }
}
impl Folder {
    /// Another file in the same folder has this name. Windows takes capitals
    /// and small letters for the same. Of a folder that was only searched not
    /// all are known here, and whoever gives the name looks again.
    fn is_taken(&self, name: &str, but: u32) -> bool {
        let plain = name.is_ascii();
        let is = |other: &[u8]| match (plain, other.is_ascii()) {
            // Most names differ in their length already.
            (true, true) => other.eq_ignore_ascii_case(name.as_bytes()),
            (false, false) => names::same(&String::from_utf8_lossy(other), name),
            _ => false,
        };
        let mut all = 0..self.list.len() as u32;
        all.any(|i| i != but && self.is_beside(i, but) && is(self.called_now(i)))
    }
    /// Both lie in one folder, and the first is still there.
    fn is_beside(&self, i: u32, other: u32) -> bool {
        self.list.folder(i as usize) == self.list.folder(other as usize)
            && !self.gone.contains_key(&i)
    }
    /// The name a file has now, as it lies in the list or was given since.
    pub(crate) fn called_now(&self, entry: u32) -> &[u8] {
        match self.called.get(&entry) {
            Some(called) => called.name.as_bytes(),
            None => self.list.name(entry as usize),
        }
    }
    /// What is wrong with a name for the file that is to get it.
    fn wrong(&self, n: &Naming, name: &str) -> Option<Bad> {
        names::wrong(name).or_else(|| self.is_taken(name, n.entry).then_some(Bad::Taken))
    }
    /// Files have new names from now on. What comes of that is told later.
    pub(crate) fn call(&mut self, names: Vec<(u32, String)>) -> Change {
        let number = ticket();
        let from: Vec<PathBuf> = names.iter().map(|n| self.path_of(n.0)).collect();
        let pairs = from.iter().cloned();
        let pairs = pairs.zip(names.iter().map(|n| n.1.clone())).collect();
        for ((entry, name), from) in names.into_iter().zip(from) {
            // It would be gone from under the eyes of whoever has named it.
            self.stays.set(&self.list, entry, true);
            let called = Called {
                name,
                from,
                number,
                done: false,
                before: false,
            };
            self.called.insert(entry, called);
        }
        self.renamed = true;
        Change::Rename(number, pairs)
    }
}
impl Files {
    pub fn is_naming(&self) -> bool {
        self.naming().is_some()
    }
    pub fn naming(&self) -> Option<&Naming> {
        self.pane().folder.as_ref()?.naming.as_ref()
    }
    pub(crate) fn naming_mut(&mut self) -> Option<&mut Naming> {
        self.pane_mut().folder.as_mut()?.naming.as_mut()
    }
    /// The files stay where they are for as long as names are written.
    pub fn gives_names(&self) -> bool {
        self.is_naming() || self.batch().is_some()
    }
    /// Write a new name for the chosen file, or new names for all of them.
    pub(crate) fn rename(&mut self) {
        let f = self.pane().folder.as_ref();
        let Some(f) = f.filter(|f| self.can.rename && !f.is_bin()) else {
            return;
        };
        let (all, order) = (f.picked(), f.rows.clone());
        match all[..] {
            [] => {}
            [one] => self.name(one, order),
            _ => self.begin_batch(all),
        }
    }
    /// Put the box where the name of a file stands.
    pub(crate) fn name(&mut self, entry: u32, order: Arc<Vec<u32>>) {
        self.leave_address();
        self.close_peek();
        self.part = Part::List;
        let room = self.room(self.at_pane());
        let pane = self.pane_mut();
        let Some(f) = &mut pane.folder else { return };
        let Some(row) = f.row_of(entry) else { return };
        let old = f.shown(entry).into_owned();
        let mut naming = Naming {
            entry,
            field: Field::default(),
            folder: f.list.is(entry as usize, FOLDER),
            old: old.clone(),
            order,
            note: None,
            warned: false,
            step: 0,
        };
        naming.put(old);
        f.only(entry);
        f.naming = Some(naming);
        pane.slide = None;
        pane.reveal(row, room)
    }
    /// A key while a name is written. False where it means something else, and
    /// the name is kept then.
    pub(crate) fn name_key(&mut self, key: Key, m: Mods, again: bool) -> bool {
        let Some(n) = self.naming_mut() else {
            return false;
        };
        match key {
            Key::Escape => self.drop_name(),
            Key::Enter if again => {}
            Key::Enter => {
                self.keep_name(true);
            }
            Key::Tab if !m.ctrl && !m.alt => self.name_next(m.shift),
            Key::F(2) if m == Mods::default() => {
                n.step += 1;
                n.mark()
            }
            _ if self.well_key(key, m) => {}
            _ if Deed::of(key, m).is_some() => {
                self.leave_name();
                return false;
            }
            _ => {}
        }
        true
    }
    /// The name is another one: say what is wrong with it, if anything is.
    pub(crate) fn name_changed(&mut self) {
        let Some(f) = self.pane().folder.as_ref() else {
            return;
        };
        let Some(n) = &f.naming else { return };
        let name = names::trimmed(&n.field.text);
        let note = match f.wrong(n, name) {
            // Everybody goes through that on the way to another name.
            Some(Bad::Empty) | None => None,
            Some(bad) => Some(words::bad_name(bad, name)),
        };
        if let Some(n) = self.naming_mut() {
            n.note = note;
            n.warned = false
        }
    }
    fn drop_name(&mut self) {
        if let Some(f) = &mut self.pane_mut().folder {
            f.naming = None
        }
    }
    /// Something else is done. The name is kept where nothing has to be asked
    /// about it, and otherwise the file keeps its own.
    pub fn leave_name(&mut self) {
        self.slow = None;
        if self.is_naming() {
            self.keep_name(false);
        }
    }
    /// Give the file its name. `asks` says that somebody is there to answer.
    /// False while there is something to answer.
    fn keep_name(&mut self, asks: bool) -> bool {
        let Some(f) = self.pane_mut().folder.as_mut() else {
            return true;
        };
        let Some(mut n) = f.naming.take() else {
            return true;
        };
        let name = names::trimmed(&n.field.text).to_owned();
        if n.old == n.field.text || n.old == name {
            return true;
        }
        let bad = f.wrong(&n, &name);
        let ending = |name: &str| names::fold(&name[names::ending_at(name, n.folder)..]);
        let other = !n.warned && ending(&name) != ending(&n.old);
        let say = match bad {
            Some(bad) => words::bad_name(bad, &name),
            None if other => words::OTHER_ENDING.into(),
            None => {
                let change = f.call(vec![(n.entry, name)]);
                self.want(Want::Change(change));
                return true;
            }
        };
        if !asks {
            self.note = Some(words::not_renamed(&n.old, &say));
            return true;
        }
        if bad == Some(Bad::Taken) {
            // The next Enter means the free one beside it.
            let free = names::free(&name, n.folder, |name| f.is_taken(name, n.entry));
            n.put(free)
        }
        n.warned = bad.is_none();
        n.note = Some(say);
        f.naming = Some(n);
        false
    }
    /// Keep the name, and go on to the next file or the one before.
    fn name_next(&mut self, back: bool) {
        let Some(n) = self.naming() else { return };
        let (entry, order) = (n.entry, n.order.clone());
        if !self.keep_name(true) {
            return;
        }
        let Some(at) = order.iter().position(|i| *i == entry) else {
            return;
        };
        let next = if back {
            at.checked_sub(1)
        } else {
            Some(at + 1)
        };
        if let Some(next) = next.and_then(|n| order.get(n).copied()) {
            self.name(next, order)
        }
    }
    /// What came of a change of names, where somebody else says which files have
    /// not got theirs, and why: these are called as before.
    pub fn names_back(&mut self, number: u64, refused: &[(PathBuf, Refusal)]) {
        self.take_names(number, refused);
    }
    /// What came of a change of names: the files that have not got theirs. A
    /// single one gets its box back, with what was written in it.
    pub fn renamed(&mut self, number: u64, refused: &[(PathBuf, Refusal)]) {
        let (all, of, lost) = self.take_names(number, refused);
        let Some((entry, name, why)) = lost.first() else {
            return;
        };
        let why = words::refused(*why, name);
        let here = self.pane().folder.as_ref();
        let here = here.filter(|f| all == 1 && Some(&f.path) == of.as_ref());
        let Some(f) = here else {
            self.note = Some(words::not_all_renamed(lost.len(), all));
            return;
        };
        if self.gives_names() || self.address.is_some() || f.row_of(*entry).is_none() {
            // Somebody is at another one by now, or it is there no more.
            self.note = Some(words::not_renamed(&f.shown(*entry), &why));
            return;
        }
        let order = f.rows.clone();
        self.name(*entry, order);
        if let Some(n) = self.naming_mut() {
            n.put(name.clone());
            n.note = Some(why)
        }
    }
    /// How many names were asked for, as far as they are not seen yet, and
    /// which files have not got theirs, with that name.
    fn take_names(
        &mut self,
        number: u64,
        refused: &[(PathBuf, Refusal)],
    ) -> (usize, Option<PathBuf>, Vec<(u32, String, Refusal)>) {
        let mut lost: Vec<(u32, String, Refusal)> = vec![];
        let (mut all, mut of) = (0, None);
        let refused: HashMap<&PathBuf, Refusal> = refused.iter().map(|r| (&r.0, r.1)).collect();
        for f in self.every_pane().filter_map(|p| p.folder.as_mut()) {
            for (i, c) in f.called.iter_mut().filter(|c| c.1.number == number) {
                all += 1;
                c.done = true;
                // A search that goes on may have passed it before that.
                c.before = false;
                if let Some(why) = refused.get(&c.from) {
                    // It is called as before, which may be a name that was
                    // given a moment ago.
                    let old = c.from.file_name().unwrap_or_default();
                    let old = old.to_string_lossy().into_owned();
                    lost.push((*i, std::mem::replace(&mut c.name, old), *why));
                    of = Some(f.path.clone())
                }
            }
        }
        (all, of, lost)
    }

    /// The box, while its file is in sight.
    pub(crate) fn lay_name(&self, l: &mut Layout) {
        let (i, r) = (self.at_pane(), &self.renderer);
        let Some(n) = self.naming() else { return };
        let Some(p) = l.panes.get(i) else { return };
        let row = self.pane().folder.as_ref().and_then(|f| f.row_of(n.entry));
        let Some(row) = row.filter(|row| p.rows.contains(row)) else {
            return;
        };
        let wide = r.line_width(&n.field.seen().text, TEXT, 0) + 2. * PAD + 8.;
        let at = match p.tiles.get(row - p.rows.start) {
            Some(t) => {
                let w = wide.clamp(t.at.w.max(LEAST), MOST.max(t.at.w));
                let least = p.list.x + 4.;
                let most = (p.list.right() - 16. - w).max(least);
                let x = (t.at.x + (t.at.w - w) / 2.).clamp(least, most);
                Rect::new(x.round(), t.words.y - 4., w.round(), HIGH)
            }
            None => {
                let name = p.columns.iter().find(|c| c.0 == By::Name);
                let Some((_, x, w)) = name else { return };
                // The letters stay where they stood.
                let from = x + INSET + self.row.icon();
                let place = self.place_in(i, p.list, row);
                let h = HIGH.min(place.h - 2.);
                let w = wide.max(LEAST).min(x + w - from);
                Rect::new(from - PAD, (place.mid() - h / 2.).floor(), w.round(), h)
            }
        };
        l.naming = Some(at);
        // Under the header or past the foot of the list nothing is pressed.
        let (y, foot) = (at.y.max(p.list.y), at.foot().min(p.list.foot()));
        if let Some(note) = &n.note {
            let w = r.line_width(note, NOTE, 0) + 20.;
            let w = w.min(NOTE_WIDE).min(self.size.0 - 2. * GAP);
            let x = at.x.min(self.size.0 - GAP - w).max(GAP);
            let below = at.foot() + 4.;
            let y = if below + HIGH <= p.list.foot() {
                below
            } else {
                at.y - 4. - HIGH
            };
            l.note = Some(Rect::new(x, y, w.round(), HIGH))
        }
        if foot > y {
            let seen = Rect::new(at.x, y, at.w, foot - y);
            l.add(Spot::Naming, seen, words::NEW_NAME)
        }
    }
}
