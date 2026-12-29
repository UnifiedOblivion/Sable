//! What is in a ZIP, gone through like folders. All of it is known from the
//! first moment, and by its names alone: nothing in it is opened or taken
//! out, and no name in it is ever a path on this PC.
use super::*;
use crate::Key;
use platform_win::{insides::Archive, listing::compare};
use std::{borrow::Cow, ops::Range};

// Words a person reads or hears.
/// Over the files and folders the ZIP itself holds.
pub(super) const CONTENTS: &str = "Contents";
pub const EMPTY: &str = "This ZIP is empty";
/// Below the last one, where a ZIP holds more than is read of it.
pub const NOT_ALL: &str = "Not all items are listed";
fn files(n: usize) -> String {
    match n {
        1 => "1 file".into(),
        n => format!("{} files", words::counted(n)),
    }
}
/// How large all of it is once it is taken out.
fn unpacked(bytes: u64) -> String {
    format!("{} unpacked", size(bytes))
}
fn first_of(listed: usize, total: u64) -> String {
    let (listed, total) = (words::counted(listed), words::counted(total as usize));
    format!("first {listed} of {total} items")
}
fn back_to(name: &str) -> String {
    format!("Back to {name}")
}

/// A line with a file or a folder on it, and the one that stays above them.
pub(super) const MEMBER: f32 = 28.;
const WAY: f32 = 34.;
/// From what stands in a line to the edge of its light.
pub(super) const SIDE: f32 = 8.;
/// How far away the lines of the next folder come from.
const SLIDE: f32 = 14.;
/// One long name can stand for hundreds of folders. All of them together
/// make no more than this.
const MOST: usize = 10_000;

fn size(bytes: u64) -> String {
    let mut out = String::new();
    words::size(bytes, &mut out);
    out
}

/// A file or a folder in a ZIP.
pub(super) struct Item {
    name: String,
    /// The folder it lies in.
    up: u32,
    pub folder: bool,
    /// That of a folder is the size of all that is below it.
    pub size: u64,
    /// What lies in it.
    pub all: Vec<u32>,
}
impl Item {
    fn new(name: &str, up: u32) -> Self {
        Self {
            name: name.into(),
            up,
            folder: false,
            size: 0,
            all: vec![],
        }
    }
    /// A mark that turns letters round must not make a program look like a
    /// letter.
    pub fn called(&self) -> Cow<'_, str> {
        crate::tile::told(Cow::Borrowed(&*self.name)).0
    }
}
/// A ZIP as folders in folders, and where somebody is in it.
pub(super) struct Inside {
    /// The first one is the ZIP itself. A folder stands before what is in it.
    items: Vec<Item>,
    /// How many of its entries are in there, of how many.
    listed: usize,
    total: u64,
    files: usize,
    at: u32,
    /// The line the keyboard is on. None is the way back.
    on: Option<usize>,
    /// How far each folder on the way here was scrolled.
    tops: Vec<f64>,
    /// When its lines began to come in, and from which side. None until the
    /// next picture.
    since: Option<f64>,
    from: f32,
}
impl Inside {
    pub fn new(of: &Archive) -> Self {
        let mut items = vec![Item {
            folder: true,
            ..Item::new("", 0)
        }];
        let mut known: HashMap<(u32, &str), u32> = HashMap::new();
        let mut listed = 0;
        'entries: for entry in &of.entries {
            let parts = entry.path.split(['/', '\\']);
            let mut parts = parts.filter(|p| !matches!(*p, "" | ".")).peekable();
            let mut at = 0;
            while let Some(name) = parts.next() {
                let next = match known.get(&(at, name)) {
                    Some(next) => *next,
                    None if items.len() > MOST => break 'entries,
                    None => {
                        let next = items.len() as u32;
                        items.push(Item::new(name, at));
                        items[at as usize].all.push(next);
                        known.insert((at, name), next);
                        next
                    }
                };
                let item = &mut items[next as usize];
                if entry.folder || parts.peek().is_some() {
                    (item.folder, item.size) = (true, 0)
                } else if !item.folder {
                    item.size = entry.size
                }
                at = next
            }
            listed += 1
        }
        for i in (1..items.len()).rev() {
            let (up, size) = (items[i].up as usize, items[i].size);
            // A ZIP may claim any size.
            items[up].size = items[up].size.saturating_add(size)
        }
        let mut new = Self {
            files: items.iter().filter(|i| !i.folder).count(),
            items,
            listed,
            total: of.total,
            at: 0,
            on: None,
            tops: vec![],
            since: Some(f64::NEG_INFINITY),
            from: 0.,
        };
        new.enter(0);
        new
    }
    /// Not all that is in it was read.
    pub fn is_cut(&self) -> bool {
        self.total > self.listed as u64
    }
    /// In one of its folders.
    pub fn is_below(&self) -> bool {
        self.at != 0
    }
    pub fn item(&self, n: u32) -> &Item {
        &self.items[n as usize]
    }
    /// What lies in the folder somebody is in.
    pub fn rows(&self) -> &[u32] {
        &self.item(self.at).all
    }
    /// The line that says where one is.
    pub fn has_way(&self) -> bool {
        self.is_below() || !self.rows().is_empty()
    }
    /// What is said where there are no lines.
    pub fn nothing(&self) -> Option<&'static str> {
        self.rows().is_empty().then(|| {
            if self.is_cut() {
                // It may hold what was not read.
                NOT_ALL
            } else if self.is_below() {
                crate::glance::EMPTY
            } else {
                EMPTY
            }
        })
    }
    /// The folders one has gone through, down to the one one is in.
    fn way(&self) -> Vec<u32> {
        let (mut way, mut at) = (vec![], self.at);
        while at != 0 {
            way.push(at);
            at = self.item(at).up
        }
        way.reverse();
        way
    }
    /// The same by their names.
    pub fn names(&self) -> Vec<Cow<'_, str>> {
        self.way().iter().map(|n| self.item(*n).called()).collect()
    }
    /// Folders come first, in the order Windows has for names.
    fn enter(&mut self, at: u32) {
        let mut rows = std::mem::take(&mut self.items[at as usize].all);
        rows.sort_by(|a, b| {
            let (a, b) = (self.item(*a), self.item(*b));
            let first = b.folder.cmp(&a.folder);
            first
                .then_with(|| compare(&a.name, &b.name))
                .then_with(|| a.name.cmp(&b.name))
        });
        self.on = (!rows.is_empty()).then_some(0);
        self.items[at as usize].all = rows;
        self.at = at
    }
    /// The ZIP was written and read again. Go where somebody was in it, as far
    /// as that is still there. `top` is how far that was scrolled, and what
    /// comes back is how far this is.
    pub fn follow(&mut self, was: &Self, top: f64) -> f64 {
        let mut tops = was.tops.iter().copied().chain([top]);
        let mut top = tops.next().unwrap_or(0.);
        for n in was.way() {
            let name = &was.item(n).name;
            let is = |k: &u32| self.item(*k).folder && self.item(*k).name == *name;
            let Some(next) = self.rows().iter().copied().find(is) else {
                break;
            };
            self.tops.push(top);
            self.enter(next);
            top = tops.next().unwrap_or(0.)
        }
        if let Some(n) = was.on.and_then(|k| was.rows().get(k)) {
            let name = &was.item(*n).name;
            let mut rows = self.rows().iter();
            self.on = rows.position(|k| self.item(*k).name == *name).or(self.on)
        }
        top
    }
    /// What is known of all of it.
    pub fn told(&self) -> Vec<String> {
        if self.is_cut() {
            return vec![first_of(self.listed, self.total)];
        }
        match self.files {
            0 => vec![],
            n => vec![files(n), unpacked(self.item(0).size)],
        }
    }
    /// Where in it somebody is, and how much there is, for a screen reader.
    pub fn here(&self) -> Vec<String> {
        let names = self.names().into_iter().map(Cow::into_owned);
        let mut all: Vec<String> = names.collect();
        match self.nothing() {
            Some(nothing) => all.push(nothing.into()),
            None if self.is_below() && !self.is_cut() => all.push(words::items(self.rows().len())),
            None => {}
        }
        all
    }
}

impl View {
    /// The part of it that is scrolled. In a ZIP a line stays above that.
    pub(super) fn rolls(&self) -> Rect {
        let way = match &self.inside {
            Some(inside) if inside.has_way() => WAY,
            _ => 0.,
        };
        Rect {
            y: self.inner.y + way,
            h: (self.inner.h - way).max(1.),
            ..self.inner
        }
    }
    /// How high all the lines are.
    pub(super) fn members_high(&self) -> f64 {
        let Some(inside) = &self.inside else {
            return 0.;
        };
        let more = usize::from(inside.is_cut() && !inside.rows().is_empty());
        (inside.rows().len() + more) as f64 * f64::from(MEMBER)
    }
    /// What stands in a line. The bar at the side has room beside it.
    pub(super) fn member_at(&self, k: usize) -> Rect {
        let room = self.rolls();
        let y = (k as f64 * f64::from(MEMBER) - self.top) as f32;
        let bar = if self.scrolls() { SIDE } else { 0. };
        Rect::new(room.x, room.y + y, (room.w - bar).max(1.), MEMBER)
    }
    pub(super) fn members_seen(&self) -> Range<usize> {
        let all = self.inside.as_ref().map_or(0, |i| i.rows().len());
        let (line, room) = (f64::from(MEMBER), f64::from(self.rolls().h));
        let from = (self.top / line) as usize;
        let to = ((self.top + room) / line).ceil() as usize;
        from.min(all)..to.min(all)
    }
    /// The line above them, and the button on it. Its glyph stands over the
    /// icons, and the name of the folder over the names.
    pub(super) fn way_at(&self) -> Rect {
        Rect {
            y: self.inner.y,
            h: 28.,
            ..self.member_at(0)
        }
    }
    pub(super) fn out_at(&self) -> Rect {
        Rect::new(self.inner.x - 6., self.inner.y, 28., 28.)
    }
    pub(super) fn member_presses(&self) -> Vec<(Press, Rect)> {
        let Some(inside) = &self.inside else {
            return vec![];
        };
        let mut all = vec![];
        if inside.is_below() {
            all.push((Press::Out, self.out_at()))
        }
        let room = self.rolls();
        for k in self.members_seen() {
            let at = lit(self.member_at(k));
            let (y, foot) = (at.y.max(room.y), at.foot().min(room.foot()));
            let at = Rect {
                y,
                h: foot - y,
                ..at
            };
            all.push((Press::Member(inside.rows()[k]), at))
        }
        all
    }
    /// What a screen reader calls something that can be pressed. It is
    /// [`Self::called`] with the names in a ZIP.
    pub fn name_of(&self, press: Press) -> String {
        let Some(inside) = &self.inside else {
            return self.called(press).into();
        };
        match press {
            Press::Out => match inside.item(inside.at).up {
                0 => back_to(self.facts.as_ref().map_or("", |f| &f.name)),
                up => back_to(&inside.item(up).called()),
            },
            Press::Member(n) => {
                let Some(item) = inside.items.get(n as usize) else {
                    return String::new();
                };
                let name = item.called();
                match (item.folder, inside.is_cut()) {
                    (true, true) => format!("{name}, {}", words::FOLDER),
                    (true, _) => {
                        let items = words::items(item.all.len());
                        format!("{name}, {}, {items}", words::FOLDER)
                    }
                    _ => format!("{name}, {}", size(item.size)),
                }
            }
            _ => self.called(press).into(),
        }
    }
    /// What of a ZIP the keyboard is on: a line, or the way back.
    pub fn stop(&self) -> Option<Press> {
        let inside = self.inside.as_ref()?;
        let row = inside.on.and_then(|k| inside.rows().get(k));
        row.map(|n| Press::Member(*n))
            .or(inside.is_below().then_some(Press::Out))
    }
    /// Bring the keyboard to one of them. False where that is not there.
    pub fn reach(&mut self, what: Press) -> bool {
        let Some(inside) = &mut self.inside else {
            return false;
        };
        let on = match what {
            Press::Out if inside.is_below() => None,
            Press::Member(n) => match inside.rows().iter().position(|k| *k == n) {
                Some(k) => Some(k),
                None => return false,
            },
            _ => return false,
        };
        inside.on = on;
        self.reveal(false);
        true
    }
    /// A key while the keyboard is in a ZIP. False for one that is not its
    /// own. Enter and Space press [`Self::stop`], as they press any button.
    pub fn key(&mut self, key: Key, whole: bool) -> bool {
        let page = ((self.rolls().h / MEMBER) as usize).max(2) - 1;
        let Some(inside) = &mut self.inside else {
            return false;
        };
        let Some(last) = inside.rows().len().checked_sub(1) else {
            // Of an empty folder there is only the way back.
            if key == Key::Left {
                self.go_out()
            }
            return matches!(key, Key::Left | Key::Right | Key::Up | Key::Down);
        };
        let below = inside.is_below();
        inside.on = match (key, inside.on) {
            (Key::Up, Some(0)) if below => None,
            (Key::Up, on) => on.map(|k| k.saturating_sub(1)),
            (Key::Down, on) => Some(on.map_or(0, |k| (k + 1).min(last))),
            (Key::PageUp, on) => Some(on.unwrap_or(0).saturating_sub(page)),
            (Key::PageDown, on) => Some((on.unwrap_or(0) + page).min(last)),
            (Key::Home, _) => Some(0),
            (Key::End, _) => Some(last),
            (Key::Left, _) => {
                self.go_out();
                return true;
            }
            (Key::Right, on) => {
                let n = on.map(|k| inside.rows()[k]);
                if let Some(n) = n.filter(|n| inside.item(*n).folder) {
                    self.go_in(n)
                }
                return true;
            }
            _ => return false,
        };
        self.reveal(whole);
        true
    }
    /// The line the keyboard is on comes into sight.
    fn reveal(&mut self, whole: bool) {
        let Some(inside) = &self.inside else { return };
        let Some(k) = inside.on else { return };
        let (line, room) = (f64::from(MEMBER), f64::from(self.rolls().h));
        let y = k as f64 * line;
        // Below the last one it may say that there are more.
        let foot = match k + 1 == inside.rows().len() {
            true => self.members_high(),
            false => y + line,
        };
        let top = self.glide.unwrap_or(self.top);
        let to = top.max(foot - room).min(y).clamp(0., self.most());
        if to == top {
            return;
        }
        if whole {
            self.glide = Some(to)
        } else {
            (self.glide, self.top) = (None, to)
        }
    }
    /// Into a folder. A file is only gone to: nothing in a ZIP is opened.
    pub(super) fn go_in(&mut self, n: u32) {
        let top = self.glide.unwrap_or(self.top);
        let Some(inside) = &mut self.inside else {
            return;
        };
        let Some(k) = inside.rows().iter().position(|k| *k == n) else {
            return;
        };
        if !inside.item(n).folder {
            inside.on = Some(k);
            return;
        }
        inside.tops.push(top);
        inside.enter(n);
        (self.glide, self.top) = (None, 0.);
        self.comes_from(1.)
    }
    /// Out of a folder, to where it lies in the one around it.
    pub(super) fn go_out(&mut self) {
        let Some(inside) = self.inside.as_mut().filter(|i| i.is_below()) else {
            return;
        };
        let was = inside.at;
        inside.at = inside.item(was).up;
        inside.on = inside.rows().iter().position(|k| *k == was);
        let top = inside.tops.pop().unwrap_or(0.);
        (self.glide, self.top) = (None, top);
        self.reveal(false);
        self.comes_from(-1.)
    }
    fn comes_from(&mut self, side: f32) {
        let still = self.still;
        if let Some(inside) = &mut self.inside {
            inside.from = side;
            inside.since = still.then_some(f64::NEG_INFINITY)
        }
    }
    /// The lines of another folder begin to come with the next picture, and
    /// not when somebody pressed: nobody may have looked at a clock then.
    pub(super) fn begin(&mut self) {
        if let Some(inside) = &mut self.inside {
            inside.since.get_or_insert(self.now);
        }
    }
    /// How much of the lines is there, and how far they still have to go.
    pub(super) fn comes(&self) -> (f32, f32) {
        let Some(inside) = &self.inside else {
            return (1., 0.);
        };
        let since = inside.since.unwrap_or(self.now);
        let part = ((self.now - since) / FADE).clamp(0., 1.) as f32;
        (part, inside.from * SLIDE * (1. - part).powi(3))
    }
}
/// The light of a line reaches past what stands in it.
pub(super) fn lit(at: Rect) -> Rect {
    Rect::new(at.x - SIDE, at.y, at.w + 2. * SIDE, at.h)
}
