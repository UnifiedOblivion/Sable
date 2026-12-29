//! What one pane shows of a folder: its rows in order, which are chosen,
//! where the keyboard is and how far it is scrolled. A file is known by its
//! place in the listing. Rows come and go with every sort and filter.
use crate::{
    choices::{Choices, Seen},
    groups::{Lines, Span},
    rename::{Called, Naming},
    Chosen, Grid, Mods, Picture,
};
use platform_win::listing::*;
use render::Image;
use std::{
    borrow::Cow,
    cell::RefCell,
    collections::{HashMap, HashSet},
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    sync::Arc,
};

/// A folder that a worker has read, sorted and found the first icons for.
#[derive(Clone)]
pub struct Loaded {
    pub path: PathBuf,
    pub list: Arc<Listing>,
    /// Every entry in the order of its name.
    pub names: Arc<Vec<u32>>,
    /// Every entry as `sort` wants it, and the groups they stand in then.
    pub order: Arc<Vec<u32>>,
    pub groups: Option<Arc<Groups>>,
    pub sort: Sort,
    pub at: Option<Whereabouts>,
    /// Bytes free where it is.
    pub free: Option<u64>,
}
#[derive(Clone, Default)]
pub struct Folder {
    /// Where it is. For what a search has found, the folder that was looked
    /// through: where each file lies, [`path_of`](Self::path_of) says.
    pub path: PathBuf,
    pub list: Arc<Listing>,
    pub names: Arc<Vec<u32>>,
    order: Arc<Vec<u32>>,
    pub(crate) groups: Option<Arc<Groups>>,
    pub sort: Sort,
    /// What is shown: the order without hidden files, what the filter leaves
    /// out and what lies in a folded group.
    pub rows: Arc<Vec<u32>>,
    /// The groups with files in them, from top to bottom.
    pub(crate) spans: Vec<Span>,
    pub(crate) lines: RefCell<Lines>,
    /// The groups of which only the heading is shown.
    pub(crate) folded: Vec<Head>,
    /// The group on whose heading the keyboard is.
    pub on_head: Option<usize>,
    pub chosen: Chosen,
    /// Files that were cut and wait to be pasted.
    pub cut: Chosen,
    pub cursor: Option<u32>,
    anchor: Option<u32>,
    /// How far the first row lies above the top edge, in units.
    pub top: f64,
    /// The file that kept its place when the grid changed, and how far down
    /// that was. While nobody scrolls, it is kept again.
    pub(crate) held: Option<(u32, f64)>,
    pub filter: String,
    pub free: Option<u64>,
    pub at: Option<Whereabouts>,
    /// Icons of files that each have their own. None says that one has none
    /// after all.
    pub icons: HashMap<u32, Option<Arc<Image>>>,
    /// Pictures of the files around what is in sight.
    pub pictures: HashMap<u32, Picture>,
    /// What the user wants to see of it, and how its files are called.
    pub choices: Choices,
    /// The files that may be shown at all.
    pub all: usize,
    /// The one whose name is being written.
    pub(crate) naming: Option<Naming>,
    /// Names that were given and that no reading of the folder has shown yet.
    pub(crate) called: HashMap<u32, Called>,
    /// Files that got another name behind this filter. Whether it matches or
    /// not, they stay until the filter is another one.
    pub(crate) stays: Chosen,
    /// The file under the keyboard has another name, and may go elsewhere
    /// with it. It is to stay in sight.
    pub(crate) renamed: bool,
    /// What a search has found and is there no more. With true that was so
    /// before the search began that goes on now, which is to say it anew.
    pub(crate) gone: HashMap<u32, bool>,
    /// Files that a program wrote anew since the list was read: what stands
    /// here is the old one of that name. The next reading goes by the name.
    pub(crate) renewed: HashSet<u32>,
    /// Which search has found this, by its ticket. In another one a file may
    /// have another number. Nought is a folder that was read.
    pub search: u64,
}
/// What a list is to the one it comes after.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Goes {
    /// The same folder, read again.
    Read,
    /// The same search, with more of what it finds.
    On,
    /// The first that another search has found.
    Anew,
}
/// How a rectangle of rows changes what was chosen before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Band {
    Alone,
    Toggle,
    Add,
}
impl Folder {
    pub fn new(l: Loaded, choices: Choices) -> Self {
        let mut folder = Self {
            path: l.path,
            list: l.list,
            names: l.names,
            order: l.order,
            groups: l.groups,
            sort: l.sort,
            free: l.free,
            at: l.at,
            choices,
            ..Default::default()
        };
        folder.arrange();
        folder
    }
    /// How many files `seen` would show.
    pub(crate) fn how_many(&self, seen: Seen) -> usize {
        let n = self.list.len();
        match seen {
            Seen::All => n,
            _ => (0..n).filter(|i| seen.takes(&self.list, *i)).count(),
        }
    }
    pub(crate) fn arrange(&mut self) {
        self.sift();
        self.split()
    }
    fn sift(&mut self) {
        let n = self.list.len();
        let seen = self.choices.seen();
        self.all = self.how_many(seen);
        if self.filter.trim().is_empty() && self.all == n && self.gone.is_empty() {
            self.rows = self.order.clone();
            return;
        }
        // All names are gone through as they lie, which takes half the time.
        let mut kept = matching(&self.list, n, |i| i, &self.filter);
        for (i, called) in &self.called {
            kept[*i as usize] = fits_filter(&called.name, &self.filter)
        }
        self.stays.each().for_each(|i| kept[i as usize] = true);
        if self.all < n {
            for (i, kept) in kept.iter_mut().enumerate() {
                *kept &= seen.takes(&self.list, i)
            }
        }
        for i in self.gone.keys().map(|i| *i as usize) {
            kept[i] = false;
            self.all -= usize::from(seen.takes(&self.list, i))
        }
        self.rows = Arc::new(those(&self.order, |i| kept[i as usize]))
    }
    /// Keep of what is shown what matches the filter.
    fn narrow(&mut self) {
        let at = |row: usize| self.rows[row] as usize;
        let kept = matching(&self.list, self.rows.len(), at, &self.filter);
        let mut kept = kept.iter();
        let rows = those(&self.rows, |i| {
            let kept = kept.next() == Some(&true);
            match self.called.get(&i) {
                Some(called) => fits_filter(&called.name, &self.filter),
                None => kept,
            }
        });
        self.rows = Arc::new(rows);
        self.split()
    }
    pub fn entry(&self, row: usize) -> Option<u32> {
        self.rows.get(row).copied()
    }
    pub fn row_of(&self, entry: u32) -> Option<usize> {
        self.rows.iter().position(|i| *i == entry)
    }
    /// The row in which a file stands that was in `row` a moment ago.
    pub(crate) fn row_with(&self, file: &Path, row: usize) -> Option<usize> {
        let is = |row: &usize| self.entry(*row).is_some_and(|e| self.path_of(e) == file);
        let near = Some(row).filter(is);
        near.or_else(|| (0..self.rows.len()).find(is))
    }
    pub fn cursor_row(&self) -> Option<usize> {
        self.cursor.and_then(|c| self.row_of(c))
    }
    /// The path of a file in it, as a person knows it: one in the bin goes by
    /// where it was. It comes from here and from nowhere else: of what a
    /// search has found, each may lie in another folder.
    pub fn path_of(&self, entry: u32) -> PathBuf {
        let i = entry as usize;
        if let Some(called) = self.called.get(&entry) {
            return self.list.folder_in(&self.path, i).join(&called.name);
        }
        match self.list.binned(i) {
            Some(binned) => binned.from.clone(),
            None => self.list.path_in(&self.path, i),
        }
    }
    /// The name a file is found by again: with the way to it before it, where
    /// it was found in a folder below.
    pub(crate) fn known_as(&self, entry: u32) -> OsString {
        let i = entry as usize;
        let name = match self.called.get(&entry) {
            Some(called) => called.name.clone().into(),
            None => self.list.part(i),
        };
        self.list.folder_in(Path::new(""), i).join(name).into()
    }
    /// The whole name of a file, as it can be read.
    pub fn shown(&self, entry: u32) -> Cow<'_, str> {
        match self.called.get(&entry) {
            Some(called) => Cow::Borrowed(&called.name),
            None => self.list.shown(entry as usize),
        }
    }
    /// What stands in the list for it: the same, or without its ending for
    /// those who want none.
    pub fn title(&self, entry: u32) -> Cow<'_, str> {
        let given = self.called.get(&entry).map(|c| &*c.name);
        self.choices.title(&self.list, entry, given)
    }
    /// The files that got another name since the list was read.
    pub fn given(&self) -> HashMap<u32, String> {
        let names = self.called.iter();
        names.map(|(i, c)| (*i, c.name.clone())).collect()
    }
    /// Where a file lies now, to look into it.
    pub fn lies_at(&self, entry: u32) -> PathBuf {
        match self.list.binned(entry as usize) {
            Some(binned) => binned.place.clone(),
            None => self.path_of(entry),
        }
    }
    pub fn is_bin(&self) -> bool {
        Place::of(&self.path) == Some(Place::Bin)
    }
    /// The chosen files, in the order they are shown.
    pub fn picked(&self) -> Vec<u32> {
        if self.chosen.count() == 0 {
            return vec![];
        }
        let rows = self.rows.iter().copied();
        rows.filter(|i| self.chosen.has(*i)).collect()
    }

    pub fn resort(&mut self, order: Arc<Vec<u32>>, groups: Option<Arc<Groups>>, sort: Sort) {
        let on = self.head_on();
        self.order = order;
        self.groups = groups;
        self.sort = sort;
        self.arrange();
        self.on_head = self.head_again(on)
    }
    fn head_on(&self) -> Option<Head> {
        Some(self.groups.as_ref()?.heads.get(self.on_head?)?.clone())
    }
    /// The same heading among other groups, while it is still there.
    fn head_again(&self, head: Option<Head>) -> Option<usize> {
        let (head, groups) = (head?, self.groups.as_ref()?);
        let of = groups.heads.iter().position(|h| *h == head)?;
        self.spans.iter().any(|s| s.of == of).then_some(of)
    }
    /// The keyboard is on a file, and on no heading.
    pub(crate) fn stand(&mut self, entry: Option<u32>) {
        self.cursor = entry;
        self.anchor = entry;
        self.on_head = None
    }
    /// Show only what matches. What is no longer in view is not chosen
    /// either: nobody may act on a file they cannot see.
    pub fn set_filter(&mut self, filter: &str) {
        if self.filter == filter {
            return;
        }
        // One letter more finds nothing that was not found before. A pattern
        // may: it is for the whole of a name.
        let old = std::mem::replace(&mut self.filter, filter.into());
        self.stays.clear();
        let on = !old.trim().is_empty() && filter.starts_with(&old) && self.folded.is_empty();
        if on && !filter.contains(['*', '?']) {
            self.narrow()
        } else {
            self.arrange()
        }
        self.only_visible()
    }
    /// The filter keeps one of these out of sight.
    pub(crate) fn hides(&self, files: &[u32]) -> bool {
        let seen = self.choices.seen();
        let shown = files
            .iter()
            .copied()
            .filter(|i| seen.takes(&self.list, *i as usize));
        !self.filter.is_empty() && !self.shows_all(shown)
    }
    pub(crate) fn shows_all(&self, files: impl Iterator<Item = u32>) -> bool {
        let mut out: HashSet<u32> = files.collect();
        if out.len() <= 1 {
            return out.iter().all(|i| self.row_of(*i).is_some());
        }
        for i in self.rows.iter() {
            if out.remove(i) && out.is_empty() {
                return true;
            }
        }
        false
    }
    /// Other files are to be shown, or their names in another way.
    pub fn choose_other(&mut self, choices: Choices) {
        let old = std::mem::replace(&mut self.choices, choices);
        if old.seen() != choices.seen() {
            self.arrange();
            self.only_visible()
        }
    }
    /// Keep the visible selection and return its first entry in display order.
    fn keep_visible(&mut self) -> Option<u32> {
        if self.chosen.count() == 0 {
            return None;
        }
        let old = std::mem::take(&mut self.chosen);
        let mut first = None;
        for &i in self.rows.iter().filter(|i| old.has(**i)) {
            first.get_or_insert(i);
            self.chosen.set(&self.list, i, true);
            if self.chosen.count() == old.count() {
                break;
            }
        }
        first
    }
    pub(crate) fn only_visible(&mut self) {
        self.keep_visible();
        if self.cursor.is_some_and(|c| self.row_of(c).is_none()) {
            self.cursor = self.rows.first().copied()
        }
        self.on_head = self.head_again(self.head_on())
    }
    /// Files of another listing that were given a name since, by where that
    /// name is now, in the same folder.
    fn named(&self, old: &Listing, called: &HashMap<u32, Called>) -> HashMap<u32, u32> {
        if called.is_empty() {
            return HashMap::new();
        }
        let mut names: HashMap<(&[u8], &[u8]), u32> = HashMap::new();
        for (i, c) in called {
            let slot = names.entry((old.way(*i as usize), c.name.as_bytes()));
            // Two may have had one name, the second when the first was gone.
            let slot = slot.or_insert(*i);
            if self.gone.contains_key(slot) {
                *slot = *i
            }
        }
        let is = |at: u32| {
            let i = at as usize;
            Some((*names.get(&(self.list.way(i), self.list.name(i)))?, at))
        };
        (0..self.list.len() as u32).filter_map(is).collect()
    }
    /// A search begins anew. What was learned of its files before is said by
    /// what it finds. What is learned from now on it may have passed already.
    pub(crate) fn looks_anew(&mut self) {
        self.called.values_mut().for_each(|c| c.before = true);
        self.gone.values_mut().for_each(|before| *before = true)
    }
    /// The same folder, read again. Every file keeps what it was: chosen,
    /// cut, under the keyboard. The row at the top stays where it is, or the
    /// one that is to be held, wherever others come between.
    pub fn follow(&mut self, new: Loaded, g: &Grid, hold: Option<u32>) {
        self.follow_as(new, g, hold, Goes::Read)
    }
    pub(crate) fn follow_as(&mut self, new: Loaded, g: &Grid, hold: Option<u32>, goes: Goes) {
        let hold = hold.and_then(|h| self.row_of(h));
        let first = hold.unwrap_or_else(|| self.seen(g, 0.).start);
        let rest = match self.rows.len() {
            0 => 0.,
            n => self.top - self.place(g, first.min(n - 1)).1,
        };
        self.held = None;
        let old = std::mem::replace(&mut self.list, new.list);
        let above = self.rows.clone();
        self.free = new.free;
        self.at = new.at;
        self.names = new.names;
        self.order = new.order;
        let on = self.head_on();
        self.groups = new.groups;
        self.sort = new.sort;
        let mut called = std::mem::take(&mut self.called);
        let named = self.named(&old, &called);
        if goes == Goes::Anew {
            // What was gone before this search began, it does not find.
            self.gone.retain(|_, before| !*before)
        }
        // These are files that got their names, and no others that had them.
        let mut given: HashMap<u32, u32> = HashMap::new();
        if goes == Goes::Anew {
            let done = |i: &&u32| called.get(i).is_some_and(|c| c.done);
            given.extend(named.keys().filter(done).map(|i| (named[i], *i)))
        }
        // A program wrote these anew. Their old number is that of a file that
        // has another name now.
        let renewed = std::mem::take(&mut self.renewed);
        let mut by_name: HashMap<&[u8], Option<u32>> = HashMap::new();
        // The name each has, and the one it had: that counts until the folder
        // has the new one.
        let its_names = |i: u32| {
            let was = old.name(i as usize).to_vec();
            let is = called.get(&i).map(|c| c.name.clone().into_bytes());
            (i, [is.unwrap_or_else(|| was.clone()), was])
        };
        let renewed: HashMap<u32, [Vec<u8>; 2]> = renewed.into_iter().map(its_names).collect();
        if !renewed.is_empty() {
            by_name.extend(renewed.values().flatten().map(|name| (&name[..], None)));
            for at in 0..self.list.len() {
                if let Some(slot) = by_name.get_mut(self.list.name(at)) {
                    *slot = Some(at as u32)
                }
            }
        }
        let search = goes != Goes::Read;
        // What a search has found is known by its folder and its name. One
        // that got another name since is known by that, for its old one may
        // be the name of another file by now.
        let known = called.clone();
        let place = |i: u32, to: Option<u32>| {
            let Some(c) = known.get(&i) else {
                return to.filter(|at| !given.contains_key(at));
            };
            let to = to.filter(|at| given.get(at).is_none_or(|by| *by == i));
            let now = named.get(&i).copied();
            // Whether the drive says that it is this file, or another.
            let says = |at: u32| match (old.id(i as usize), self.list.id(at as usize)) {
                (0, _) | (_, 0) => None,
                (was, is) => Some(was == is),
            };
            if goes == Goes::On {
                // One search adds to what it has found, and nothing in it
                // moves. A folder that was being read just then may have
                // given the file once more, with its new name.
                let again = now.filter(|at| c.done && *at as usize >= old.len());
                return again.or(to);
            }
            match (to, now) {
                // It had the new name before this search began.
                _ if c.done && c.before => now,
                (Some(a), Some(b)) if a != b => {
                    // There is a file with either name, and one of them is
                    // another. Without a number nobody can say which.
                    match (says(a) == Some(true), says(b) == Some(true)) {
                        (true, false) => Some(a),
                        (false, true) => Some(b),
                        // Nobody has said yet that it has the new one.
                        _ => (!c.done).then_some(a),
                    }
                }
                // The name it had may be that of another by now, and so may
                // the one it was to get.
                (Some(a), None) => Some(a).filter(|a| says(*a) != Some(false)),
                (_, b) => b.filter(|b| c.done || says(*b) != Some(false)),
            }
        };
        let map = |wanted: &[u32]| {
            let mut found = self.list.follow(&old, wanted);
            if search {
                for (i, to) in wanted.iter().zip(&mut found) {
                    *to = place(*i, *to)
                }
            } else if !named.is_empty() || !renewed.is_empty() {
                for (i, to) in wanted.iter().zip(&mut found) {
                    if let Some([is, was]) = renewed.get(i) {
                        *to = by_name[&is[..]].or(by_name[&was[..]]);
                        continue;
                    }
                    let named = named.get(i).copied();
                    // A drive that gives its files no numbers has only their
                    // names to know them by.
                    *to = match old.id(*i as usize) {
                        0 => named.or(*to),
                        _ => to.or(named),
                    }
                }
            }
            found
        };
        let over = |c: &mut Chosen| {
            if c.count() > 0 {
                let wanted: Vec<u32> = std::mem::take(c).each().collect();
                for i in map(&wanted).into_iter().flatten() {
                    c.set(&self.list, i, true)
                }
            }
        };
        over(&mut self.chosen);
        over(&mut self.cut);
        over(&mut self.stays);
        // Where the keyboard was, or the next file below that is still there.
        let near = |i: u32| {
            let row = above.iter().position(|r| *r == i)?;
            let below = &above[row..(row + 64).min(above.len())];
            let before: Vec<u32> = above[row.saturating_sub(64)..row]
                .iter()
                .rev()
                .copied()
                .collect();
            let found = map(below).into_iter().flatten().next();
            found.or_else(|| map(&before).into_iter().flatten().next())
        };
        let (cursor, anchor) = (self.cursor, self.anchor);
        self.cursor = cursor.and_then(near);
        self.anchor = anchor.and_then(near);
        let top = above.get(first).copied();
        let top = top.filter(|_| self.top > 0. || hold.is_some());
        let top = top.and_then(near);
        self.icons = moved(&mut self.icons, map);
        self.pictures = moved(&mut self.pictures, map);
        self.called = moved(&mut called, map);
        self.gone = match search {
            true => moved(&mut self.gone, map),
            // The folder has just been read, and says itself what is there.
            false => HashMap::new(),
        };
        // One that is not done yet still has its old name on the disk. A
        // search may have passed it before it got the new one.
        let list = &self.list;
        let differs = |i: u32, c: &Called| list.name(i as usize) != c.name.as_bytes();
        // What a search finds that began after a name was given, it says itself.
        let told = |c: &Called| match goes {
            Goes::Read => c.done,
            Goes::On => false,
            Goes::Anew => c.done && c.before,
        };
        self.called.retain(|i, c| !told(c) && differs(*i, c));
        if goes == Goes::On {
            // The old name of a file that was given twice is no file.
            let twice = known.iter().filter(|(i, c)| {
                let at = named.get(i).filter(|at| **at as usize >= old.len());
                c.done && at.is_some()
            });
            self.gone.extend(twice.map(|(i, _)| (*i, false)))
        }
        self.naming = self.naming.take().and_then(|n| n.follow(map));
        self.check_pictures();
        self.arrange();
        self.on_head = self.head_again(on);
        if let Some(at) = top.and_then(|t| self.row_of(t)) {
            self.top = self.place(g, at).1 + rest
        }
    }

    /// A press of the left button on a row, or of the space bar.
    pub fn press(&mut self, row: usize, m: Mods) {
        let Some(entry) = self.entry(row) else {
            return;
        };
        match (m.ctrl, m.shift) {
            (_, true) => self.reach(row, m.ctrl),
            (true, false) => {
                self.chosen.toggle(&self.list, entry);
                self.anchor = Some(entry)
            }
            _ => self.only(entry),
        }
        self.go_on(entry)
    }
    /// The keyboard goes on to a file. What it reaches from stays.
    pub(crate) fn go_on(&mut self, entry: u32) {
        self.cursor = Some(entry);
        self.on_head = None
    }
    pub fn only(&mut self, entry: u32) {
        self.chosen.clear();
        self.chosen.set(&self.list, entry, true);
        self.stand(Some(entry))
    }
    /// Choose everything from the anchor to a row.
    fn reach(&mut self, row: usize, add: bool) {
        let from = self
            .anchor
            .or(self.cursor)
            .and_then(|a| self.row_of(a))
            .unwrap_or(0);
        if !add {
            self.chosen.clear()
        }
        self.anchor = self.entry(from);
        for r in from.min(row)..=from.max(row) {
            self.chosen.set(&self.list, self.rows[r], true)
        }
    }
    /// A key that moves to a row. It chooses there, reaches there, or only
    /// goes there.
    pub fn go(&mut self, row: usize, m: Mods) {
        let Some(entry) = self.entry(row.min(self.rows.len().saturating_sub(1))) else {
            return;
        };
        match (m.ctrl, m.shift) {
            (true, false) => {}
            (add, true) => self.reach(row.min(self.rows.len() - 1), add),
            _ => return self.only(entry),
        }
        self.go_on(entry)
    }
    /// The rows under a rectangle, on top of what was chosen before it.
    pub fn band(&mut self, before: &Chosen, rows: impl Iterator<Item = usize>, how: Band) {
        self.chosen = if how == Band::Alone {
            Chosen::default()
        } else {
            before.clone()
        };
        for entry in rows.filter_map(|r| self.rows.get(r).copied()) {
            let on = how != Band::Toggle || !before.has(entry);
            self.chosen.set(&self.list, entry, on)
        }
    }
    /// The anchor stays where the rectangle began.
    pub fn band_from(&mut self, row: usize) {
        if let Some(entry) = self.entry(row.min(self.rows.len().saturating_sub(1))) {
            self.stand(Some(entry))
        }
    }
    pub fn choose_all(&mut self) {
        for i in self.rows.iter() {
            self.chosen.set(&self.list, *i, true)
        }
        self.cursor = self.cursor.or(self.entry(0))
    }
    pub fn invert(&mut self) {
        for i in self.rows.iter() {
            self.chosen.toggle(&self.list, *i)
        }
    }
    /// Files by their names: as they are, or as Windows takes them, in any
    /// capitals. In the bin also by the whole path where they were, and of two
    /// from one place the one that was thrown away last. What a search has
    /// found in a folder below has the way to it before its name; a name by
    /// itself is one in the folder that was looked through.
    pub fn find_names(&self, names: &[OsString]) -> Vec<Option<u32>> {
        if self.is_bin() && names.iter().any(|n| Path::new(n).has_root()) {
            return self.find_places(names);
        }
        let split = |name: &OsString| {
            let name = name.to_string_lossy().into_owned();
            match name.rsplit_once('\\') {
                Some((way, name)) => (way.to_owned(), name.to_owned()),
                None => (String::new(), name),
            }
        };
        let names: Vec<(String, String)> = names.iter().map(split).collect();
        // A handful of direct lookups cost less than hashing every entry.
        // For larger selections walk the listing just once.
        let mut found = if names.len() <= 6 {
            names
                .iter()
                .map(|(way, name)| {
                    self.list
                        .find_at(way.as_bytes(), name.as_bytes())
                        .map(|i| i as u32)
                })
                .collect()
        } else {
            let entries = (0..self.list.len()).map(|i| (self.list.way(i), self.list.name(i)));
            find_many(&names, entries)
        };
        let low = |(way, name): (&str, &str)| (way.to_lowercase(), name.to_lowercase());
        let missing: HashMap<(String, String), usize> = (0..names.len())
            .filter(|at| found[*at].is_none())
            .map(|at| (low((&names[at].0, &names[at].1)), at))
            .collect();
        // The whole folder is gone through once, however many there are.
        if !missing.is_empty() {
            for i in 0..self.list.len() {
                let way = String::from_utf8_lossy(self.list.way(i));
                if let Some(at) = missing.get(&low((&way, &self.list.shown(i)))) {
                    found[*at].get_or_insert(i as u32);
                }
            }
        }
        found
    }
    fn find_places(&self, places: &[OsString]) -> Vec<Option<u32>> {
        let low = |path: &OsStr| path.to_string_lossy().to_lowercase();
        let mut last: HashMap<String, u32> = HashMap::new();
        for i in 0..self.list.len() {
            let Some(b) = self.list.binned(i) else {
                continue;
            };
            let last = last.entry(low(b.from.as_os_str())).or_insert(i as u32);
            if self.list.time(*last as usize) < self.list.time(i) {
                *last = i as u32
            }
        }
        places.iter().map(|p| last.get(&low(p)).copied()).collect()
    }
    pub fn choose_names(&mut self, names: &[OsString]) {
        let found: Vec<u32> = self.find_names(names).into_iter().flatten().collect();
        self.unfold_for(&found);
        self.choose_found(&found)
    }
    pub(crate) fn choose_found(&mut self, found: &[u32]) {
        self.chosen.clear();
        for &i in found {
            self.chosen.set(&self.list, i, true)
        }
        let first = self.keep_visible();
        self.stand(first)
    }
    /// The next file whose name begins with what was typed, from a row on
    /// and round the end.
    pub fn find_from(&self, typed: &str, from: usize) -> Option<usize> {
        let wanted: Vec<char> = typed.chars().flat_map(char::to_lowercase).collect();
        let n = self.rows.len();
        (0..n)
            .map(|i| (from + i) % n)
            .find(|r| begins(self.called_now(self.rows[*r]), &wanted))
    }
}
/// Index only the requested names. The first exact match wins, even when a
/// search lists a file twice or the same name is requested more than once.
fn find_many<'a>(
    names: &[(String, String)],
    entries: impl Iterator<Item = (&'a [u8], &'a [u8])>,
) -> Vec<Option<u32>> {
    let keys = names
        .iter()
        .map(|(way, name)| (way.as_bytes(), name.as_bytes()));
    let mut wanted: HashMap<_, Option<u32>> = keys.clone().map(|key| (key, None)).collect();
    let mut left = wanted.len();
    for (i, key) in entries.enumerate() {
        if let Some(slot) = wanted.get_mut(&key).filter(|slot| slot.is_none()) {
            *slot = Some(i as u32);
            left -= 1;
            if left == 0 {
                break;
            }
        }
    }
    keys.map(|key| wanted[&key]).collect()
}
fn begins(name: &[u8], wanted: &[char]) -> bool {
    let plain = name.len() >= wanted.len()
        && wanted
            .iter()
            .zip(name)
            .all(|(w, b)| *w == b.to_ascii_lowercase() as char);
    if plain || name.is_ascii() {
        return plain;
    }
    let name = String::from_utf8_lossy(name);
    let mut letters = name.chars().flat_map(char::to_lowercase);
    wanted.iter().all(|w| letters.next() == Some(*w))
}
/// The entries that are kept, in their order. Every one is written down and
/// the next takes its place if it is not kept: with a question at each, the
/// processor would guess wrong half of the time.
fn those(all: &[u32], mut kept: impl FnMut(u32) -> bool) -> Vec<u32> {
    let (mut rows, mut n) = (vec![0; all.len()], 0);
    for i in all {
        rows[n] = *i;
        n += usize::from(kept(*i))
    }
    rows.truncate(n);
    rows.shrink_to_fit();
    rows
}
/// What a filter leaves of a listing, for whoever looks through many of them:
/// by the rules of the filter itself, and with no other hands than its own.
pub fn matches(list: &Listing, filter: &str) -> Vec<bool> {
    const PART: usize = 10_000;
    let parts = (0..list.len()).step_by(PART);
    let part = |from: usize| matching(list, PART.min(list.len() - from), |i| from + i, filter);
    parts.flat_map(part).collect()
}
/// Whether each of `n` files matches a filter: every word of it somewhere in
/// the name, or a pattern with `*` and `?` for the whole of it. `at` says
/// where each is in the list.
fn matching(
    list: &Listing,
    n: usize,
    at: impl Fn(usize) -> usize + Sync,
    filter: &str,
) -> Vec<bool> {
    let words: Vec<Word> = filter.split_whitespace().map(Word::new).collect();
    let mut kept = vec![true; n];
    if words.is_empty() {
        return kept;
    }
    // A long folder is gone through by several hands, so that every letter
    // is answered in the next picture. Plain words are found so fast that
    // calling the others takes longer than doing without them.
    let plain = words.iter().all(|w| w.text.is_ascii() && !w.pattern);
    let hands = match n {
        0..20_000 => 1,
        20_000..200_000 if plain => 1,
        _ => std::thread::available_parallelism().map_or(1, |n| n.get().min(8)),
    };
    let part = n.div_ceil(hands).max(1);
    let look = |from: usize, kept: &mut [bool]| {
        // One room for all names. With one for each, the hands would wait
        // for each other at the heap.
        let mut letters = vec![];
        for (i, kept) in kept.iter_mut().enumerate() {
            let i = at(from + i);
            let name = list.name(i);
            *kept = if plain && !hides_plain(name) || name.is_ascii() {
                // Most names are, and are compared where they lie.
                words.iter().all(|w| w.is_in_plain(name))
            } else {
                letters.clear();
                letters.extend(small(&list.shown(i)));
                words.iter().all(|w| w.is_in(&letters))
            }
        }
    };
    if hands == 1 {
        look(0, &mut kept);
        return kept;
    }
    let look = &look;
    std::thread::scope(|s| {
        for (hand, kept) in kept.chunks_mut(part).enumerate() {
            s.spawn(move || look(hand * part, kept));
        }
    });
    kept
}
/// The same for one name that no list has yet.
fn fits_filter(name: &str, filter: &str) -> bool {
    let letters: Vec<char> = small(name).collect();
    let mut words = filter.split_whitespace().map(Word::new);
    words.all(|w| w.is_in(&letters))
}
/// Two letters that are not plain have a plain one for their small letter:
/// the sign of Kelvin and the Turkish I with a dot. All others keep to
/// themselves, so a plain word is found among them as they lie.
fn hides_plain(name: &[u8]) -> bool {
    !name.is_ascii()
        && name
            .windows(2)
            .any(|w| matches!(w, [0x84, 0xaa] | [0xc4, 0xb0]))
}
/// The small letters of a text. Greek has two for one capital, and either is
/// found by either.
fn small(text: &str) -> impl Iterator<Item = char> + '_ {
    let one = |c| if c == 'ς' { 'σ' } else { c };
    text.chars().flat_map(char::to_lowercase).map(one)
}
/// One word of a filter, in small letters.
struct Word {
    text: String,
    letters: Vec<char>,
    pattern: bool,
}
impl Word {
    fn new(text: &str) -> Self {
        Self {
            text: small(text).collect(),
            letters: small(text).collect(),
            pattern: text.contains(['*', '?']),
        }
    }
    /// For a name that has no letters but the plain ones.
    fn is_in_plain(&self, name: &[u8]) -> bool {
        if self.pattern {
            fits(name, &self.letters, |b| b.to_ascii_lowercase() as char)
        } else {
            self.text.is_ascii() && holds(name, self.text.as_bytes())
        }
    }
    /// For any other, in small letters.
    fn is_in(&self, name: &[char]) -> bool {
        if self.pattern {
            fits(name, &self.letters, |c| *c)
        } else {
            name.windows(self.letters.len()).any(|w| w == self.letters)
        }
    }
}
/// Whether a name holds plain letters, in capitals or not.
fn holds(name: &[u8], word: &[u8]) -> bool {
    let Some(last) = name.len().checked_sub(word.len()) else {
        return false;
    };
    let same = |i: usize| name[i..i + word.len()].eq_ignore_ascii_case(word);
    let (first, end) = (word[0], word[word.len() - 1]);
    // Setting this bit makes a letter small, and changes no letter into
    // another. What it does to signs is settled by the whole comparison.
    let bit = |letter: u8| i8::from(letter.is_ascii_lowercase()) * 0x20;
    #[cfg(target_arch = "x86_64")]
    if last >= 15 {
        use std::arch::x86_64::*;
        // Sixteen places at once: those where the first and the last letter
        // of the word both fit are looked at more closely.
        let places = |from: usize| unsafe {
            // SAFETY: every x86-64 has these instructions, and both reads end
            // at `from + 15 + word.len()` at most, which is in the name.
            let at = name.as_ptr().add(from);
            let small = |at: *const u8, letter: u8| {
                let sixteen = _mm_or_si128(_mm_loadu_si128(at.cast()), _mm_set1_epi8(bit(letter)));
                _mm_cmpeq_epi8(sixteen, _mm_set1_epi8(letter as i8))
            };
            let both = _mm_and_si128(small(at, first), small(at.add(word.len() - 1), end));
            _mm_movemask_epi8(both) as u32
        };
        let mut from = 0;
        loop {
            let mut fit = places(from);
            while fit != 0 {
                if same(from + fit.trailing_zeros() as usize) {
                    return true;
                }
                fit &= fit - 1
            }
            if from + 15 >= last {
                return false;
            }
            // The last sixteen may have been looked at in part.
            from = (from + 16).min(last - 15)
        }
    }
    (0..=last).any(|i| name[i] | bit(first) as u8 == first && same(i))
}
fn fits<T>(name: &[T], pattern: &[char], letter: impl Fn(&T) -> char) -> bool {
    let same = |(n, p): (&T, &char)| *p == '?' || *p == letter(n);
    let Some(last) = pattern.iter().rposition(|c| *c == '*') else {
        return name.len() == pattern.len() && name.iter().zip(pattern).all(same);
    };
    // What follows the last star is how the name ends. Most names end in
    // another way, and those are done with here.
    let (pattern, end) = pattern.split_at(last + 1);
    let Some(rest) = name.len().checked_sub(end.len()) else {
        return false;
    };
    let (name, tail) = name.split_at(rest);
    if !tail.iter().zip(end).all(same) {
        return false;
    }
    let (mut n, mut p, mut star) = (0, 0, None);
    while n < name.len() && p < last {
        if pattern[p] == '*' {
            star = Some((p, n));
            p += 1
        } else if same((&name[n], &pattern[p])) {
            n += 1;
            p += 1
        } else if let Some((at, from)) = star {
            // The star takes one letter more.
            star = Some((at, from + 1));
            (n, p) = (from + 1, at + 1)
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

/// What was known of files, by where they are in another listing.
fn moved<T>(
    of: &mut HashMap<u32, T>,
    map: impl FnOnce(&[u32]) -> Vec<Option<u32>>,
) -> HashMap<u32, T> {
    let kept: Vec<u32> = of.keys().copied().collect();
    let to = map(&kept);
    kept.iter()
        .zip(to)
        .filter_map(|(a, b)| Some((b?, of.remove(a)?)))
        .collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::Ordered;

    /// What a worker makes of a folder, with made up words for the types.
    pub fn in_order(list: &Listing, names: &[u32], sort: Sort) -> Ordered {
        let kinds: Vec<u32> = (0..list.kinds() as u32).collect();
        let order = arranged(list, names, sort, &kinds);
        let word = |k| format!("{} File", list.extension(k).to_uppercase()).into();
        let words: Vec<Arc<str>> = (0..list.kinds() as u16).map(word).collect();
        match Groups::new(list, sort, &words, Moment::now()) {
            Some(g) => (Arc::new(g.arrange(list, &order)), Some(Arc::new(g))),
            None => (Arc::new(order), None),
        }
    }
    pub fn loaded(files: &[(&str, u64, i64, u32)], sort: Sort) -> Loaded {
        laid(Listing::sample(files.iter().copied()), sort)
    }
    pub fn laid(list: Listing, sort: Sort) -> Loaded {
        let names = by_name(&list);
        let (order, groups) = in_order(&list, &names, sort);
        Loaded {
            path: r"C:\some\folder".into(),
            list: Arc::new(list),
            names: Arc::new(names),
            order,
            groups,
            sort,
            at: None,
            free: Some(1 << 30),
        }
    }
    pub fn folder(names: &[&str]) -> Folder {
        let files: Vec<_> = names.iter().map(|n| (*n, 1, 1, 0)).collect();
        Folder::new(loaded(&files, Sort::default()), Choices::default())
    }
    fn picked(f: &Folder) -> Vec<String> {
        f.picked()
            .iter()
            .map(|i| f.list.shown(*i as usize).into())
            .collect()
    }
    const NONE: Mods = Mods {
        ctrl: false,
        shift: false,
        alt: false,
    };
    const CTRL: Mods = Mods { ctrl: true, ..NONE };
    const SHIFT: Mods = Mods {
        shift: true,
        ..NONE
    };
    const BOTH: Mods = Mods {
        ctrl: true,
        ..SHIFT
    };
    #[test]
    fn a_thousand_names_take_one_pass_up_to_the_last_match() {
        let names: Vec<_> = (0..10_000)
            .map(|i| (String::new(), format!("file {i}")))
            .collect();
        let mut visited = 0;
        let entries = names
            .iter()
            .map(|(way, name)| (way.as_bytes(), name.as_bytes()))
            .inspect(|_| visited += 1);
        let mut wanted = names[8000..9000].to_vec();
        wanted.reverse();
        let found = find_many(&wanted, entries);
        assert_eq!(visited, 9000);
        assert!(found.into_iter().eq((8000..9000).rev().map(Some)));
    }
    #[test]
    #[ignore = "Compare median exact-name lookup times on a large listing in a release build"]
    fn time_of_restoring_names() {
        let names: Vec<_> = (0..10_000)
            .map(|i| (String::new(), format!("file {i}")))
            .collect();
        let listing = Listing::sample(names.iter().map(|(_, name)| (name.as_str(), 1, 1, 0)));
        for count in [2, 10, 100, 1000] {
            let requested = &names[9000 - count..9000];
            let each = || {
                requested
                    .iter()
                    .map(|(way, name)| {
                        listing
                            .find_at(way.as_bytes(), name.as_bytes())
                            .map(|i| i as u32)
                    })
                    .collect::<Vec<_>>()
            };
            let batch = || {
                find_many(
                    requested,
                    (0..listing.len()).map(|i| (listing.way(i), listing.name(i))),
                )
            };
            assert_eq!(each(), batch());
            let mut separate = Vec::new();
            let mut together = Vec::new();
            let time = |work: &dyn Fn() -> Vec<Option<u32>>| {
                let start = std::time::Instant::now();
                std::hint::black_box(work());
                start.elapsed()
            };
            for i in 0..15 {
                if i % 2 == 0 {
                    separate.push(time(&each));
                    together.push(time(&batch));
                } else {
                    together.push(time(&batch));
                    separate.push(time(&each));
                }
            }
            separate.sort_unstable();
            together.sort_unstable();
            println!(
                "{count} exact names, separate {:?}, batch {:?}",
                separate[7], together[7]
            );
        }
    }

    #[test]
    fn a_batch_keeps_each_path_and_prefers_the_first_exact_match() {
        let list = Listing::sample_below([
            ("", "same.txt", 1, 0, 0),
            ("Old", "same.txt", 2, 0, 0),
            ("Old", "Same.txt", 3, 0, 0),
            ("Old", "Same.txt", 4, 0, 0),
            (r"Old\Photos", "same.txt", 5, 0, 0),
        ]);
        let f = Folder::new(laid(list, Sort::default()), Choices::default());
        let names = [
            r"Old\Same.txt",
            "same.txt",
            r"old\SAME.TXT",
            r"Old\Photos\same.txt",
            r"Old\Same.txt",
            r"Other\same.txt",
            r"Old\same.txt",
        ]
        .map(OsString::from);
        let expected = [Some(2), Some(0), Some(1), Some(4), Some(2), None, Some(1)];
        assert_eq!(f.find_names(&names[..6]), expected[..6]);
        assert_eq!(f.find_names(&names), expected);
    }
    #[test]
    fn restored_names_start_at_the_first_visible_row() {
        let files = [
            ("z.txt", 8, 0, 0),
            ("away.png", 32, 0, 0),
            ("a.txt", 4, 0, 0),
            ("hidden.txt", 1, 0, 2),
            ("b.txt", 16, 0, 0),
        ];
        let mut f = Folder::new(loaded(&files, Sort::default()), Choices::default());
        f.set_filter("txt");
        let names =
            ["z.txt", "away.png", "hidden.txt", "a.txt", "a.txt", "gone"].map(OsString::from);
        f.choose_names(&names);
        assert_eq!(picked(&f), ["a.txt", "z.txt"]);
        assert_eq!(
            (f.chosen.count(), f.chosen.bytes(), f.cursor),
            (2, 12, Some(2))
        );
        f.press(1, SHIFT);
        assert_eq!(picked(&f), ["a.txt", "b.txt"]);
        f.choose_names(&names[1..3]);
        assert_eq!((f.chosen.count(), f.cursor, f.anchor), (0, None, None));
    }
    #[test]
    fn a_choice_is_made_as_in_explorer() {
        let mut f = folder(&["a", "b", "c", "d", "e", "f"]);
        f.press(1, NONE);
        f.press(3, CTRL);
        assert_eq!(picked(&f), ["b", "d"]);
        // The range begins at what was pressed last.
        f.press(5, SHIFT);
        assert_eq!(picked(&f), ["d", "e", "f"]);
        f.press(0, SHIFT);
        assert_eq!(picked(&f), ["a", "b", "c", "d"]);
        f.press(5, CTRL);
        f.press(4, BOTH);
        assert_eq!(picked(&f), ["a", "b", "c", "d", "e", "f"]);
        f.press(2, CTRL);
        assert_eq!(picked(&f), ["a", "b", "d", "e", "f"]);
        f.press(2, NONE);
        assert_eq!(picked(&f), ["c"]);
        // The keyboard: move, reach, and walk without choosing.
        f.go(3, NONE);
        f.go(4, SHIFT);
        f.go(5, SHIFT);
        assert_eq!(picked(&f), ["d", "e", "f"]);
        f.go(4, SHIFT);
        assert_eq!(picked(&f), ["d", "e"]);
        f.go(0, CTRL);
        assert_eq!((picked(&f).len(), f.cursor_row()), (2, Some(0)));
        f.press(0, CTRL);
        assert_eq!(picked(&f), ["a", "d", "e"]);
        f.go(99, NONE);
        assert_eq!(picked(&f), ["f"]);
        f.invert();
        assert_eq!(f.chosen.count(), 5)
    }
    #[test]
    fn a_rectangle_replaces_adds_or_turns_over() {
        let mut f = folder(&["a", "b", "c", "d", "e"]);
        f.press(1, NONE);
        let before = f.chosen.clone();
        f.band(&before, 1..3, Band::Toggle);
        assert_eq!(picked(&f), ["c"]);
        f.band(&before, 2..4, Band::Add);
        assert_eq!(picked(&f), ["b", "c", "d"]);
        // Smaller again: what it left is as it was.
        f.band(&before, 2..3, Band::Add);
        assert_eq!(picked(&f), ["b", "c"]);
        f.band(&before, 3..99, Band::Alone);
        assert_eq!(picked(&f), ["d", "e"])
    }
    #[test]
    fn a_refresh_changes_nothing_a_person_did() {
        let names: Vec<String> = (0..100).map(|i| format!("file {i}")).collect();
        let files: Vec<_> = names
            .iter()
            .map(|n| (n.as_str(), 1u64, 1i64, 0u32))
            .collect();
        let mut f = Folder::new(loaded(&files, Sort::default()), Choices::default());
        f.press(40, NONE);
        f.press(42, CTRL);
        f.top = 38. * 28. + 5.;
        // Two above are gone, a new one has come, one that was chosen went.
        let mut now: Vec<_> = files.clone();
        now.remove(42);
        now.remove(10);
        now.remove(3);
        now.push(("a new one", 1, 1, 0));
        let new = loaded(&now, Sort::default());
        let rows = crate::Shape::Details.grid(crate::grid::tests::ROWS);
        f.follow(new, &rows, None);
        assert_eq!(picked(&f), ["file 40"]);
        // `file 38` is still the first in sight, five units past the edge.
        let first = f.entry((f.top / 28.) as usize).unwrap() as usize;
        assert_eq!(f.list.shown(first), "file 38");
        assert_eq!(f.top % 28., 5.);
        // The keyboard is on the one after the file that went.
        let at = f.cursor.unwrap() as usize;
        assert_eq!(f.list.shown(at), "file 43")
    }
    #[test]
    fn a_filter_takes_words_and_patterns() {
        let mut f = folder(&[
            "Report 2026.docx",
            "report final.DOCX",
            "photo.png",
            "Übersicht.txt",
            "[draft].txt",
        ]);
        let mut count = |filter: &str| {
            f.set_filter(filter);
            f.rows.len()
        };
        for (filter, n) in [
            ("REPORT", 2),
            ("rep docx", 2),
            ("docx 2026", 1),
            ("übers", 1),
            ("ÜBERS", 1),
            ("*.txt", 2),
            ("r*l.docx", 1),
            ("photo.p?g", 1),
            ("[", 1),
            ("{", 0),
            ("", 5),
            ("  ", 5),
        ] {
            assert_eq!(count(filter), n, "{filter:?}")
        }
        let fit = |name: &str, pattern: &str| {
            let letters: Vec<char> = pattern.chars().collect();
            fits(name.as_bytes(), &letters, |b| *b as char)
        };
        for (name, pattern) in [
            ("abc", "*"),
            ("abc", "**"),
            ("abc", "a*c"),
            ("abc", "abc*"),
            ("abc", "*abc"),
            ("aXbXc", "a*b*c"),
            ("ababab", "*abab"),
            ("abc", "?*?"),
            ("a.b.c", "*.?.c"),
        ] {
            assert!(fit(name, pattern), "{name} {pattern}")
        }
        for (name, pattern) in [
            ("abc", "ab"),
            ("ab", "a*b?"),
            ("a", "a*a"),
            ("abcd", "a*c"),
            ("aXc", "a*b*c"),
            ("abc", "abcd*"),
            ("", "?*"),
        ] {
            assert!(!fit(name, pattern), "{name} {pattern}")
        }
        // At every place of names of every length, as one letter after the
        // other finds it.
        let mut dice = 7usize;
        let mut roll = |n: usize| {
            dice = dice.wrapping_mul(1103515245).wrapping_add(12345) & 0x7fff_ffff;
            (dice >> 8) % n
        };
        for _ in 0..20_000 {
            let mut some = |least: usize, most: usize| -> Vec<u8> {
                let n = least + roll(most);
                (0..n).map(|_| b"aAbB1._"[roll(7)]).collect()
            };
            let (word, name) = (some(1, 5).to_ascii_lowercase(), some(0, 52));
            let slow = name
                .windows(word.len())
                .any(|w| w.eq_ignore_ascii_case(&word));
            assert_eq!(holds(&name, &word), slow, "{name:?} {word:?}")
        }
        // The sign of Kelvin and a Turkish capital, by their small letters.
        let mut signs = folder(&["300 \u{212a}.txt", "\u{130}zmir.txt", "é 30.txt"]);
        for (filter, n) in [("k", 1), ("300 k.t", 1), ("i", 1), ("30", 2), ("é", 1)] {
            signs.set_filter(filter);
            assert_eq!(signs.rows.len(), n, "{filter:?}")
        }
        // A capital that is one of two small letters.
        let mut greek = folder(&["ΟΔΟΣ.txt", "οδοσ.txt", "οδός.txt"]);
        for (filter, n) in [("οδος", 2), ("ΟΔΟΣ", 2), ("*ς.TXT", 3)] {
            greek.set_filter(filter);
            assert_eq!(greek.rows.len(), n, "{filter:?}")
        }
        // Several hands find in a long folder what one does.
        let names: Vec<String> = (0..25_000).map(|i| format!("Übung {i}.txt")).collect();
        let mut long: Vec<&str> = names.iter().map(String::as_str).collect();
        long.extend(["plain 24999.txt", "the last"]);
        let mut f = folder(&long);
        for (filter, n) in [
            ("24999", 2),
            ("ÜBUNG 7.t", 2500),
            ("*9999.txt", 2),
            ("last", 1),
        ] {
            f.set_filter(filter);
            assert_eq!(f.rows.len(), n, "{filter:?}")
        }
        // Typed letter by letter, and taken back, it finds the same.
        for word in ["übung 7.t", "9 1", "n 2*.txt", "last"] {
            let ends = word.char_indices().map(|(i, c)| i + c.len_utf8());
            let ends: Vec<usize> = ends.collect();
            for end in ends.iter().chain(ends.iter().rev()) {
                f.set_filter(&word[..*end]);
                let mut at_once = folder(&long);
                at_once.set_filter(&word[..*end]);
                assert_eq!(f.rows, at_once.rows, "{:?}", &word[..*end])
            }
        }
    }
    #[test]
    #[ignore = "Prints how long a filter over 100,000 names takes"]
    fn time_of_a_filter() {
        let names: Vec<String> = (0..100_000)
            .map(|i| {
                let word = ["Report", "photo", "Übersicht", "notes"][i % 4];
                format!("{word} {i} of the year.{}", ["txt", "png", "docx"][i % 3])
            })
            .collect();
        let mut f = folder(&names.iter().map(String::as_str).collect::<Vec<_>>());
        let list = f.list.clone();
        for filter in ["r", "report 7", "übers", "*", "*5", "*5?.png", "Üb*g"] {
            let time = |work: &mut dyn FnMut()| {
                let mut all: Vec<_> = (0..9)
                    .map(|_| {
                        let from = std::time::Instant::now();
                        work();
                        from.elapsed()
                    })
                    .collect();
                all.sort();
                (all[4], all[8])
            };
            let names = time(&mut || drop(matching(&list, list.len(), |i| i, filter)));
            let whole = time(&mut || {
                f.filter.clear();
                f.set_filter(filter)
            });
            println!("{filter:?}: names {names:.1?}, all {whole:.1?}")
        }
    }
    #[test]
    fn nothing_out_of_sight_stays_chosen() {
        let mut f = folder(&["one", "two", "three"]);
        f.choose_all();
        f.set_filter("t");
        assert_eq!(picked(&f), ["three", "two"]);
        f.set_filter("");
        assert_eq!(f.chosen.count(), 2);
        let files = [("seen", 1, 1, 0), ("unseen", 1, 1, 2), ("sys", 1, 1, 6)];
        let mut f = Folder::new(loaded(&files, Sort::default()), Choices::default());
        let choose = |f: &mut Folder, hidden, system| {
            f.choose_other(Choices {
                hidden,
                system,
                ..Default::default()
            });
            (f.rows.len(), f.all)
        };
        assert_eq!((f.rows.len(), f.all), (1, 1));
        // Those of Windows itself are shown to nobody who did not ask twice.
        assert_eq!(choose(&mut f, true, false), (2, 2));
        assert_eq!(choose(&mut f, true, true), (3, 3));
        f.choose_all();
        choose(&mut f, true, false);
        assert_eq!(picked(&f), ["seen", "unseen"]);
        assert_eq!(choose(&mut f, false, true), (1, 1));
        assert_eq!(picked(&f), ["seen"])
    }
    #[test]
    fn a_name_loses_its_ending_and_keeps_what_matters() {
        let names = ["letter.docx", "letter.exe", "photo.jpg.txt", "v1.2"];
        let mut files: Vec<_> = names.iter().map(|n| (*n, 1, 1, 0)).collect();
        files.push(("folder.old", 0, 1, 0x10));
        let choices = Choices {
            endings: false,
            ..Default::default()
        };
        let mut f = Folder::new(loaded(&files, Sort::default()), choices);
        let titles =
            |f: &Folder| -> Vec<String> { (0..5).map(|i| f.title(i).into_owned()).collect() };
        let all = [
            "letter",
            "letter.exe",
            "photo.jpg.txt",
            "v1.2",
            "folder.old",
        ];
        assert_eq!(titles(&f), all);
        // Whoever changes or copies a name has all of it.
        assert_eq!(f.shown(0), "letter.docx");
        assert!(f.path_of(0).ends_with("letter.docx"));
        f.choose_other(Choices::default());
        assert_eq!(titles(&f)[0], "letter.docx")
    }
    #[test]
    fn typing_finds_the_next_name() {
        let f = folder(&["Apple", "banana", "Bär", "bear", "Zebra"]);
        let name = |r: Option<usize>| r.map(|r| f.list.shown(f.rows[r] as usize).into_owned());
        assert_eq!(name(f.find_from("b", 0)).as_deref(), Some("banana"));
        assert_eq!(name(f.find_from("bä", 0)).as_deref(), Some("Bär"));
        assert_eq!(name(f.find_from("a", 1)).as_deref(), Some("Apple"));
        assert_eq!(name(f.find_from("be", 0)).as_deref(), Some("bear"));
        assert_eq!(f.find_from("q", 0), None);
        assert_eq!(folder(&[]).find_from("q", 0), None)
    }
}
