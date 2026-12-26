//! Looking below the open folder as well. It begins only when somebody asks
//! for it, with the words of the filter. A worker goes through the folders and
//! hands over what it has found, again and again, and the pane shows that in
//! the place of its folder: the same rows, in the same order and size. The
//! folder itself is kept, for when the search is over.
//!
//! Where a file lies, only [`Folder::path_of`] says. Nothing here puts a
//! folder and a name together.
use crate::{
    along, folder::Goes, names, rename::Called, shown::Drift, ticket, words, Field, Files, Folder,
    Loaded, Pane, Part, Room, Spot, Want,
};
use platform_win::listing::{Reached, Trouble};
use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    path::{Path, PathBuf},
    sync::Arc,
};

/// The keys have rested this long when other words are looked for.
const REST: f64 = 0.25;

/// What a search has found so far.
pub struct Found {
    pub loaded: Loaded,
    pub reached: Reached,
    /// It is over, and this is all.
    pub end: bool,
    /// While somebody has this, no other part is made. So there is never more
    /// than one on its way, however long the window takes.
    pub held: Arc<()>,
}
/// What was looked for below a folder somebody was in, and how far below the
/// top edge the file under the keyboard stood.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Sought {
    pub text: String,
    pub down: f64,
}
/// The names of what was chosen, and of the file the keyboard was on.
pub(crate) type Names = (Vec<OsString>, Option<OsString>);
/// The files that were chosen when somebody went away from a search. They are
/// chosen again as they are found, unless something else was done meanwhile.
struct Seek {
    chosen: Vec<OsString>,
    cursor: Option<OsString>,
    down: f64,
    acts: u64,
}
/// A pane looks below its folder.
pub(crate) struct Below {
    /// What is shown was found by these words. Nothing where that is not
    /// whole, and never will be.
    asked: String,
    ticket: Option<u64>,
    /// Since when it looks.
    since: f64,
    /// When to look anew, once the keys rest.
    due: Option<f64>,
    /// The folder itself, while what was found stands in its place, and how
    /// wide its icons were in pixels.
    here: Option<Box<Folder>>,
    px: u32,
    /// It has changed since.
    stale: bool,
    /// Nothing has come yet of the search that goes on.
    fresh: bool,
    reached: Reached,
    /// It was ended before it was over.
    stopped: bool,
    /// What came while somebody held a button down.
    waits: Option<Found>,
    /// The last part was not drawn yet.
    held: Option<Arc<()>>,
    seek: Option<Seek>,
}
impl Below {
    fn new() -> Self {
        Self {
            asked: String::new(),
            ticket: None,
            since: 0.,
            due: None,
            here: None,
            px: 0,
            stale: false,
            fresh: false,
            reached: Reached::default(),
            stopped: false,
            waits: None,
            held: None,
            seek: None,
        }
    }
    fn looks(&self) -> bool {
        self.ticket.is_some() || self.due.is_some()
    }
    /// Nothing that was found is still valid but as a part.
    fn end(&mut self) -> Option<Want> {
        self.due = None;
        self.waits = None;
        self.ticket.take().map(Want::Stop)
    }
}
/// A word with one of these is for the whole of a name, and another letter in
/// it may find what was not found before.
fn is_pattern(text: &str) -> bool {
    text.contains(['*', '?'])
}

impl Pane {
    /// There is something below what it shows.
    pub(crate) fn may_look_below(&self) -> bool {
        self.page.is_none() && self.folder.as_ref().is_some_and(|f| !f.is_bin())
    }
    /// Files in the folders below are looked for as well, or will be with the
    /// next letter.
    pub fn is_below(&self) -> bool {
        self.below.is_some()
    }
    /// It shows what a search has found, and not its folder.
    pub fn is_found(&self) -> bool {
        self.folder.as_ref().is_some_and(|f| f.list.is_search())
    }
    /// A search goes on.
    pub fn looks_below(&self) -> bool {
        self.below.as_ref().is_some_and(Below::looks)
    }
    pub(crate) fn below_ticket(&self) -> Option<u64> {
        self.below.as_ref()?.ticket
    }
    /// What is said of a search beside how much it has found.
    pub(crate) fn reached(&self) -> Option<(Reached, bool)> {
        self.below.as_ref().map(|b| (b.reached, b.stopped))
    }
    /// What to remember of it with the folder.
    pub(crate) fn to_seek(&self) -> Option<Sought> {
        self.below.as_ref()?;
        let place = || {
            let (f, g) = (self.folder.as_ref()?, self.grid_now()?);
            Some(f.place(&g, f.cursor_row()?).1 - f.top)
        };
        Some(Sought {
            text: self.filter.text.clone(),
            down: place().unwrap_or(0.),
        })
    }
    /// Look below as well from now on.
    pub(crate) fn look_below(&mut self, now: f64) -> Vec<Want> {
        if self.below.is_none() && self.may_look_below() {
            self.below = Some(Below::new());
            return self.look_anew(now);
        }
        vec![]
    }
    /// Somebody comes back to a search. What was chosen in it is chosen again
    /// once it is found.
    pub(crate) fn look_again_for(
        &mut self,
        sought: &Sought,
        (chosen, cursor): Names,
        acts: u64,
        now: f64,
    ) -> Vec<Want> {
        self.filter = Field::new(sought.text.clone());
        if let Some(f) = &mut self.folder {
            f.set_filter(&sought.text);
            f.top = 0.
        }
        let wants = self.look_below(now);
        if let Some(b) = &mut self.below {
            b.seek = Some(Seek {
                chosen,
                cursor,
                down: sought.down,
                acts,
            })
        }
        wants
    }
    /// Go through the folders once more.
    pub(crate) fn look_anew(&mut self, now: f64) -> Vec<Want> {
        let text = self.filter.text.clone();
        let sort = self.sort();
        let path = self.path.clone();
        let (Some(b), Some(f)) = (&mut self.below, &mut self.folder) else {
            return vec![];
        };
        let going = b.looks();
        let mut wants: Vec<Want> = b.end().into_iter().collect();
        if text.trim().is_empty() {
            return wants;
        }
        f.looks_anew();
        let ticket = ticket();
        if !going {
            b.since = now
        }
        (b.ticket, b.fresh, b.stopped) = (Some(ticket), true, false);
        b.reached = Reached::default();
        b.asked = text.clone();
        wants.push(Want::Below {
            ticket,
            path,
            text,
            sort,
        });
        wants
    }
    /// The words are others now. What they leave of what was found is shown
    /// already. More letters find nothing new; for others it is looked anew.
    pub(crate) fn seek_other(&mut self, now: f64, room: Room) -> Vec<Want> {
        let text = &self.filter.text;
        let Some(b) = &mut self.below else {
            return vec![];
        };
        b.seek = None;
        if text.trim().is_empty() {
            // It waits for a word, and shows its folder until there is one.
            let mut wants: Vec<Want> = b.end().into_iter().collect();
            b.asked.clear();
            wants.extend(self.show_here(now, room));
            return wants;
        }
        let more = !b.asked.trim().is_empty() && text.starts_with(&b.asked);
        if more && !is_pattern(text) && !b.reached.full {
            b.due = None;
            return vec![];
        }
        if !b.looks() {
            b.since = now
        }
        let stop = b.end();
        b.asked.clear();
        b.due = Some(now + REST);
        stop.into_iter().collect()
    }
    /// The keys have rested, or the last search has found too much to say what
    /// these words would find.
    pub(crate) fn step_below(&mut self, now: f64) -> Vec<Want> {
        if let Some(b) = &mut self.below {
            // What came before this picture is in it.
            b.held = None
        }
        let due = self.below.as_ref().and_then(|b| b.due);
        match due.is_some_and(|due| due - now < 1e-3) {
            true => self.look_anew(now),
            false => vec![],
        }
    }
    /// When something about it changes by the clock alone.
    pub(crate) fn below_wakes(&self, now: f64) -> Option<f64> {
        let b = self.below.as_ref()?;
        // Then it says that it is still looking.
        let slow = b.since + crate::PATIENCE;
        let slow = (b.looks() && slow > now).then_some(slow);
        b.due.into_iter().chain(slow).min_by(f64::total_cmp)
    }
    /// It has looked for so long that it says so where there are no rows.
    pub(crate) fn looks_long(&self, now: f64) -> bool {
        let since = self.below.as_ref().map_or(now, |b| b.since);
        since + crate::PATIENCE - now < 1e-6
    }
    /// Its drive is to go, or it goes elsewhere. What was found stays in sight.
    pub(crate) fn end_below(&mut self) -> Option<Want> {
        let b = self.below.as_mut()?;
        b.stopped |= b.looks();
        b.end()
    }
    /// Look no further than the folder itself. The filter stays, and what is
    /// chosen of what lies here.
    pub(crate) fn leave_below(&mut self, now: f64, room: Room) -> Vec<Want> {
        let mut wants: Vec<Want> = self.end_below().into_iter().collect();
        wants.extend(self.show_here(now, room));
        self.below = None;
        wants
    }
    /// The folder itself stands in its place again.
    fn show_here(&mut self, now: f64, room: Room) -> Vec<Want> {
        let Some(b) = &mut self.below else {
            return vec![];
        };
        let (stale, px) = (std::mem::take(&mut b.stale), b.px);
        let Some(here) = b.here.take() else {
            return vec![];
        };
        let sort = self.sort();
        let Some(found) = self.folder.replace(*here) else {
            return vec![];
        };
        let (g, wide) = (self.grid(room), self.icons_px());
        self.stands(g);
        let f = self.folder.as_mut().expect("it was put there");
        if px != wide {
            f.icons.clear()
        }
        f.take_back(&found);
        f.set_filter(&self.filter.text);
        f.top = f.top.clamp(0., f.most(&g, room.high));
        let known = !f.called.is_empty() || !f.gone.is_empty() || !f.renewed.is_empty();
        let changed = stale || known;
        self.slide = None;
        self.drift = Drift::from(f.top);
        self.forget_order();
        let mut wants = vec![];
        if self.sort() != sort {
            wants.extend(self.sort_by(sort, room))
        }
        if changed {
            wants.extend(self.again_from_now(now))
        }
        wants
    }
    /// The folder has another path now. All that lies below it is looked for
    /// there, and the folder itself is read when somebody comes back to it.
    pub(crate) fn search_goes_along(&mut self, now: f64) -> Vec<Want> {
        let path = self.path.clone();
        if let Some(b) = &mut self.below {
            b.stale = true;
            if let Some(here) = &mut b.here {
                here.path = path;
                here.at = None
            }
        }
        match self.is_found() || self.looks_below() {
            true => self.look_anew(now),
            false => self.again(now),
        }
    }
    /// Its folder has changed on the drive while something else is shown.
    pub(crate) fn is_stale(&mut self) {
        if let Some(b) = &mut self.below {
            b.stale = true
        }
    }
    /// The folder itself was read again, while what was found is in sight.
    pub(crate) fn here_again(
        &mut self,
        answer: Result<Loaded, Trouble>,
        room: Room,
    ) -> Option<Want> {
        let g = self.grid(room);
        match answer {
            Ok(new) => {
                let here = self.below.as_mut().and_then(|b| b.here.as_mut());
                if let Some(here) = here {
                    here.follow(new, &g, None)
                }
                None
            }
            Err(trouble) => {
                let stop = self.end_below();
                self.below = None;
                self.folder = None;
                self.trouble = Some(trouble);
                stop
            }
        }
    }
    /// More was found, or all. `hold` is the file that stays where it is in
    /// sight, whatever comes above it.
    fn take_found(
        &mut self,
        found: Found,
        hold: Option<u32>,
        room: Room,
        acts: u64,
    ) -> Option<Want> {
        // As it stands now. What is found may need more room, and is then put
        // in its places by `refit`.
        let g = self.grid_now().unwrap_or_else(|| self.grid(room));
        let sort = self.sort();
        let px = self.icons_px();
        let (b, f) = (self.below.as_mut()?, self.folder.as_mut()?);
        b.reached = found.reached;
        // No other part is made before this one was in a picture.
        b.held = Some(found.held);
        let by = b.ticket;
        if found.end {
            b.ticket = None;
            if found.reached.full && self.filter.text != b.asked {
                // With more letters there is room for others.
                b.due = Some(0.)
            }
        }
        // While it goes through what is known already, that stays.
        if !found.end && found.loaded.list.len() < f.rows.len() {
            return None;
        }
        if !f.list.is_search() {
            let mut here = f.clone();
            here.naming = None;
            (b.here, b.px) = (Some(Box::new(here)), px)
        }
        let on = !std::mem::take(&mut b.fresh) && by == Some(f.search);
        let goes = if on { Goes::On } else { Goes::Anew };
        let (at, free) = (f.at, f.free);
        f.follow_as(found.loaded, &g, hold, goes);
        // The folder that is watched is the same, on the same drive.
        (f.at, f.free) = (at, free);
        f.search = by.unwrap_or(f.search);
        if let Some(seek) = b.seek.take_if(|s| found.end || s.acts != acts) {
            if seek.acts == acts {
                f.seek(&seek, &g)
            }
        } else if let Some(seek) = &b.seek {
            f.seek(seek, &g)
        }
        f.top = f.top.clamp(0., f.most(&g, room.high));
        if std::mem::take(&mut f.renamed) {
            if let Some(at) = f.cursor_row() {
                f.reveal(at, &g, room.high)
            }
        }
        self.slide = None;
        self.forget_order();
        if self.sort() != sort {
            return self.sort_by(sort, room);
        }
        None
    }
    /// The file that stays where it is while others come above it: the one
    /// under the pointer, or under the keyboard where that is in sight.
    fn holds(&self, over: Option<usize>, keys: bool, room: Room) -> Option<u32> {
        let f = self.folder.as_ref()?;
        if let Some(entry) = over.and_then(|row| f.entry(row)) {
            return Some(entry);
        }
        let at = f.cursor.filter(|c| keys || f.chosen.has(*c))?;
        let g = self.grid(room);
        let y = f.place(&g, f.row_of(at)?).1 - f.top;
        let seen = y + g.high as f64 > 0. && y < f64::from(room.high);
        seen.then_some(at)
    }
}
impl Folder {
    /// The way to the folder of a file, as it stands after its name. None for
    /// one that lies in the folder itself.
    pub fn found_in(&self, entry: u32) -> Option<String> {
        let way = self.list.way(entry as usize);
        (!way.is_empty()).then(|| words::found_in(&String::from_utf8_lossy(way)))
    }
    /// Choose what somebody has chosen before, as far as it is found by now.
    fn seek(&mut self, seek: &Seek, g: &crate::Grid) {
        for i in self.find_names(&seek.chosen).into_iter().flatten() {
            self.chosen.set(&self.list, i, true)
        }
        let cursor = seek.cursor.iter().cloned().collect::<Vec<_>>();
        let cursor = self.find_names(&cursor).into_iter().flatten().next();
        if let Some(row) = cursor.and_then(|c| self.row_of(c)) {
            self.stand(cursor);
            self.top = self.place(g, row).1 - seek.down
        }
        self.only_visible()
    }
    /// Which of its files are the ones that a search has found in the folder
    /// itself. It may have been read before that, and names may have changed
    /// since: so the number that the drive gives a file says which it is. A
    /// name does where there is none, or where a program wrote a new file in
    /// place of the old one.
    fn same_here(&self, found: &Folder) -> HashMap<u32, u32> {
        let own = (0..found.list.len() as u32).filter(|i| found.list.way(*i as usize).is_empty());
        let own: Vec<u32> = own.collect();
        // None for a number or a name that is there twice.
        let mut ids: HashMap<u64, Option<u32>> = HashMap::new();
        let mut names: HashMap<&[u8], Option<u32>> = HashMap::new();
        for i in &own {
            ids.insert(found.list.id(*i as usize), None);
            names.insert(found.list.name(*i as usize), None);
            names.insert(found.called_now(*i), None);
        }
        ids.remove(&0);
        // A number that two of them have says nothing: the file has two names.
        let mut twice = HashSet::new();
        let mut once = HashSet::new();
        for i in own.iter().filter(|i| !found.gone.contains_key(i)) {
            let id = found.list.id(*i as usize);
            if !once.insert(id) {
                twice.insert(id);
            }
        }
        for at in 0..self.list.len() {
            let id = self.list.id(at);
            if let Some(slot) = ids.get_mut(&id) {
                if slot.replace(at as u32).is_some() {
                    twice.insert(id);
                }
            }
            if let Some(slot) = names.get_mut(self.list.name(at)) {
                *slot = Some(at as u32)
            }
        }
        let one = |i: u32| {
            let id = found.list.id(i as usize);
            if let Some(at) = ids.get(&id).copied().flatten() {
                if !twice.contains(&id) {
                    return Some(at);
                }
            }
            // By its name, unless that is another of the files found.
            let free = |at: &u32| {
                let its = self.list.id(*at as usize);
                its == id || !ids.contains_key(&its)
            };
            let by = |name: &[u8]| names.get(name).copied().flatten().filter(free);
            let now = by(found.called_now(i));
            let then = by(found.list.name(i as usize));
            match (now, then) {
                (Some(a), Some(b)) if a != b => None,
                (a, b) => a.or(b),
            }
        };
        own.iter().filter_map(|i| Some((*i, one(*i)?))).collect()
    }
    /// The folder itself comes back from behind what was found below it. What
    /// was chosen there stays so where it lies here, and what was learned of
    /// it goes along.
    fn take_back(&mut self, found: &Folder) {
        self.choices = found.choices;
        let list = self.list.clone();
        let same = self.same_here(found);
        let here = |all: Vec<u32>| -> Vec<Option<u32>> {
            let to = all.iter().map(|i| same.get(i).copied());
            to.collect()
        };
        let mut there = HashSet::new();
        self.renewed.clear();
        for (i, to) in same.iter().filter(|(i, _)| !found.gone.contains_key(i)) {
            there.insert(*to);
            let (id, its) = (found.list.id(*i as usize), list.id(*to as usize));
            if id != 0 && its != 0 && id != its {
                self.renewed.insert(*to);
            }
            let name = found.called_now(*i);
            if name == list.name(*to as usize) {
                self.called.remove(to);
                continue;
            }
            // The folder still has the name of before, until it is read again.
            let called = found.called.get(i).cloned().unwrap_or_else(|| Called {
                name: String::from_utf8_lossy(name).into_owned(),
                from: self.path.join(&*list.shown(*to as usize)),
                number: 0,
                done: true,
                before: false,
            });
            self.called.insert(*to, called);
        }
        let gone = here(found.gone.keys().copied().collect());
        // One that was found once more with its new name is there.
        let gone = gone.into_iter().flatten().filter(|i| !there.contains(i));
        self.gone = gone.map(|i| (i, false)).collect();
        self.chosen.clear();
        for i in here(found.chosen.each().collect()).into_iter().flatten() {
            self.chosen.set(&list, i, true)
        }
        let cursor = here(found.cursor.into_iter().collect());
        if let Some(cursor) = cursor.into_iter().flatten().next() {
            self.stand(Some(cursor))
        }
        self.arrange();
        self.only_visible()
    }
    /// Which of what was found stands at each of these paths, by the name it
    /// has now: what is there, or with `gone` what was.
    fn stand_at(&self, paths: &[PathBuf], gone: bool) -> Vec<Option<u32>> {
        let mut out = vec![None; paths.len()];
        let mut wanted: HashMap<Vec<u8>, Vec<(String, usize)>> = HashMap::new();
        for (k, path) in paths.iter().enumerate() {
            if let Some((way, name)) = self.way_to(path) {
                wanted.entry(name).or_default().push((way, k))
            }
        }
        if wanted.is_empty() {
            return out;
        }
        let all = 0..self.list.len() as u32;
        for i in all.filter(|i| self.gone.contains_key(i) == gone) {
            for (way, k) in wanted.get(self.called_now(i)).into_iter().flatten() {
                let own = String::from_utf8_lossy(self.list.way(i as usize));
                if names::same(&own, way) {
                    out[*k] = Some(i)
                }
            }
        }
        out
    }
    /// The way to a file's folder from the one that was looked through, and
    /// its name. None where it lies elsewhere.
    fn way_to(&self, path: &Path) -> Option<(String, Vec<u8>)> {
        let rest = along::below(path, &self.path)?;
        let name = rest.file_name()?.as_encoded_bytes().to_vec();
        let way = rest.parent().unwrap_or(Path::new(""));
        Some((way.to_string_lossy().into_owned(), name))
    }
    /// What was found in one of these folders, or below one.
    fn lie_below(&self, paths: &[PathBuf]) -> Vec<u32> {
        let folders: HashSet<String> = paths
            .iter()
            .filter_map(|p| {
                let rest = along::below(p, &self.path)?;
                let whole = names::fold(&rest.to_string_lossy());
                (!whole.is_empty()).then_some(whole)
            })
            .collect();
        if folders.is_empty() {
            return vec![];
        }
        let mut known: HashMap<u32, bool> = HashMap::new();
        let is = |i: &u32| {
            let at = *i as usize;
            *known.entry(self.list.folder(at)).or_insert_with(|| {
                let way = names::fold(&String::from_utf8_lossy(self.list.way(at)));
                let mut above = Path::new(&way).ancestors();
                above.any(|a| folders.contains(&*a.to_string_lossy()))
            })
        };
        (0..self.list.len() as u32).filter(is).collect()
    }
    /// Files have left these paths, and stand at those now: the first of the
    /// ones at the first of the others, where there are as many. `mine` says
    /// that it was done with what is chosen here, and nothing since. True
    /// where only another search can say what is where.
    fn settle(&mut self, left: &[PathBuf], came: &[PathBuf], mine: bool) -> bool {
        let (from, to) = (self.stand_at(left, false), self.stand_at(came, true));
        let pairs = left.len() == came.len();
        // What lies in a folder went with it, and is found again where that
        // stands now.
        let mut lost = self.lie_below(left);
        let anew = pairs && !lost.is_empty() || !self.lie_below(came).is_empty();
        let mut named = vec![];
        for (k, path) in left.iter().enumerate() {
            let new = came.get(k).filter(|_| pairs);
            let beside = new.filter(|new| new.parent() == path.parent());
            let Some(name) = beside.and_then(|new| new.file_name()) else {
                lost.extend(from[k]);
                continue;
            };
            let name = name.to_string_lossy().into_owned();
            let has = |c: &Called| c.from == *path && c.name == name;
            // Whoever has given the name here knows it already.
            if !self.called.values().any(has) {
                named.extend(from[k].map(|i| (i, name, path.clone())))
            }
        }
        for (i, name, from) in named {
            if self.list.name(i as usize) == name.as_bytes() {
                self.called.remove(&i);
                continue;
            }
            let called = Called {
                name,
                from,
                number: 0,
                done: true,
                before: false,
            };
            self.called.insert(i, called);
            self.stays.set(&self.list, i, true)
        }
        let back: Vec<u32> = to.into_iter().flatten().collect();
        for i in &back {
            self.gone.remove(i);
        }
        lost.retain(|i| !self.gone.contains_key(i));
        self.lose(&lost, &back, mine);
        anew
    }
    /// These are there no more, and those are there again.
    fn lose(&mut self, lost: &[u32], back: &[u32], mine: bool) {
        if lost.is_empty() && back.is_empty() {
            return;
        }
        let was = self.chosen.count();
        let out: HashSet<u32> = lost.iter().copied().collect();
        // The next one below, or above where there is none.
        let next = self.cursor_row().and_then(|row| {
            let stays = |i: &&u32| !out.contains(i);
            let below = self.rows[row..].iter().find(stays);
            below
                .or_else(|| self.rows[..row].iter().rev().find(stays))
                .copied()
        });
        for i in lost {
            self.gone.insert(*i, false);
            self.chosen.set(&self.list, *i, false)
        }
        self.arrange();
        if self.cursor.is_some_and(|c| out.contains(&c)) {
            self.stand(next)
        }
        if mine && !back.is_empty() {
            self.chosen.clear();
            for i in back {
                self.chosen.set(&self.list, *i, true)
            }
            let first = self.rows.iter().find(|i| self.chosen.has(**i)).copied();
            self.stand(first)
        } else if mine && was > 0 && self.chosen.count() == 0 {
            if let Some(next) = next {
                self.only(next)
            }
        }
        self.only_visible()
    }
}
impl Files {
    /// More of what a search has found. False when nobody waits for it.
    pub fn found(&mut self, ticket: u64, answer: Result<Found, Trouble>) -> bool {
        let held = self.is_held() || self.gives_names() || self.is_dragged_over();
        let now = self.now;
        let waits = |p: &Pane| p.below_ticket() == Some(ticket);
        let mut all = self.tabs.iter().enumerate();
        let at = all.find_map(|(t, tab)| Some((t, tab.panes.iter().position(waits)?)));
        let Some((tab, pane)) = at else { return false };
        let room = self.room(if tab == self.tab { pane } else { 0 });
        let p = &mut self.tabs[tab].panes[pane];
        match answer {
            Ok(found) => {
                if let Some(b) = &mut p.below {
                    b.waits = Some(found)
                }
                if !held || tab != self.tab {
                    self.take_waiting(tab, pane)
                }
            }
            Err(_) => {
                // The folder itself is not to be read any more, and says why.
                if let Some(b) = &mut p.below {
                    b.ticket = None
                }
                p.is_stale();
                let wants = p.leave_below(now, room);
                let again = wants.is_empty().then(|| p.again(now));
                self.wants
                    .extend(wants.into_iter().chain(again.into_iter().flatten()))
            }
        }
        true
    }
    /// What came while a hand held something down.
    pub(crate) fn take_all_waiting(&mut self) {
        if self.is_held() || self.gives_names() || self.is_dragged_over() {
            return;
        }
        let tab = self.tab;
        for pane in 0..self.panes().len() {
            self.take_waiting(tab, pane)
        }
    }
    fn take_waiting(&mut self, tab: usize, pane: usize) {
        let waits = |p: &mut Pane| p.below.as_mut()?.waits.take();
        let Some(found) = waits(&mut self.tabs[tab].panes[pane]) else {
            return;
        };
        let seen = tab == self.tab;
        let room = self.room(if seen { pane } else { 0 });
        let over = self.over.filter(|_| seen && self.points);
        let over = over.and_then(|spot| match spot {
            Spot::Row(i, row) | Spot::Beside(i, row) if i == pane => Some(row),
            _ => None,
        });
        let here = seen && pane == self.at_pane();
        let keys = here && self.part == Part::List;
        let (end, acts) = (found.end, self.acts());
        let shared = self.shared.clone();
        let p = &mut self.tabs[tab].panes[pane];
        let first = p.below.as_ref().is_some_and(|b| b.fresh);
        let hold = p.holds(over, keys, room);
        let want = p.take_found(found, hold, room, acts);
        p.mark_cut(&shared.borrow());
        self.wants.extend(want);
        if here && first {
            // The file of a name that waits for its box may be another one. As
            // long as one search goes on, each keeps its number.
            self.slow = None
        }
        if here && end && !self.pane().looks_below() {
            // Once, however often something came.
            self.told = Some(match self.state(pane) {
                Some(state) if state.more.is_empty() => state.title,
                Some(state) => format!("{}. {}", state.title, state.more),
                None => self.tally(),
            })
        }
        if let Some(at) = self.pointer.filter(|_| seen && !self.is_dragged_over()) {
            // Another file may be under it now.
            self.over = self.spot(at)
        }
    }
    /// The filter goes on into the folders below, or no further than this one.
    pub(crate) fn turn_below(&mut self) {
        self.leave_address();
        let now = self.now;
        let pane = self.pane_mut();
        if pane.is_below() {
            return self.leave_below();
        }
        let wants = pane.look_below(now);
        if !self.pane().is_below() {
            self.note = Some(words::NOTHING_BELOW.into());
            return;
        }
        self.wants.extend(wants);
        self.told = Some(words::AND_BELOW.into());
        self.part = Part::Filter
    }
    pub(crate) fn leave_below(&mut self) {
        let (now, room) = (self.now, self.room(self.at_pane()));
        let wants = self.pane_mut().leave_below(now, room);
        self.wants.extend(wants);
        self.slow = None;
        let row = self.pane().folder.as_ref().and_then(|f| f.cursor_row());
        if let Some(at) = row {
            self.pane_mut().reveal(at, room)
        }
        self.told = Some(self.tally())
    }
    /// Go to the folder in which a file was found, and choose it there.
    pub(crate) fn reveal_found(&mut self) {
        let found = self.pane().folder.as_ref().filter(|f| f.list.is_search());
        let Some(f) = found else {
            self.note = Some(words::NOT_FOUND_BELOW.into());
            return;
        };
        let mut picked = f.picked();
        if picked.is_empty() {
            picked.extend(f.cursor)
        }
        let paths: Vec<PathBuf> = picked.iter().map(|i| f.path_of(*i)).collect();
        let Some(folder) = paths.first().and_then(|p| p.parent()) else {
            return;
        };
        if paths.iter().any(|p| p.parent() != Some(folder)) {
            self.note = Some(words::SEVERAL_FOLDERS.into());
            return;
        }
        let names = paths.iter().filter_map(|p| p.file_name());
        let names = names.map(OsString::from).collect();
        let folder = folder.to_owned();
        self.show(&folder, names)
    }
    /// Nothing can be put among what a search has found. True where that was
    /// so, and is said.
    pub(crate) fn takes_nothing(&mut self) -> bool {
        let found = self.pane().is_found();
        if found {
            self.note = Some(words::NO_PLACE.into())
        }
        found
    }
    /// Files have left these paths and stand at those now, wherever that was
    /// done. Among what a search has found nobody else hears of it. `acts` is
    /// what [`acts`](Self::acts) said when it was asked for here.
    pub fn settled(&mut self, gone: &[PathBuf], here: &[PathBuf], acts: Option<u64>) {
        let now = self.now;
        let own = (self.tab, self.at_pane());
        let mine = acts == Some(self.acts());
        let room = self.room(self.at_pane());
        let mut wants = vec![];
        for (t, tab) in self.tabs.iter_mut().enumerate() {
            for (i, pane) in tab.panes.iter_mut().enumerate().filter(|p| p.1.is_found()) {
                let mine = mine && own == (t, i);
                let g = pane.grid(room);
                let Some(f) = &mut pane.folder else { continue };
                let anew = f.settle(gone, here, mine);
                f.top = f.top.min(f.most(&g, room.high));
                pane.slide = None;
                if mine {
                    if let Some(row) = pane.folder.as_ref().and_then(|f| f.cursor_row()) {
                        pane.reveal(row, room)
                    }
                }
                if anew {
                    wants.extend(pane.look_anew(now))
                }
            }
        }
        self.wants.extend(wants)
    }
    /// A file that was used is there no more.
    pub fn is_gone(&mut self, path: &Path) {
        self.settled(&[path.into()], &[], None)
    }
    /// Everything that somebody still works on for a window.
    pub fn tickets(&self) -> Vec<u64> {
        let panes = self.tabs.iter().chain(&self.shut).flat_map(|t| &t.panes);
        let of = |p: &Pane| [p.going.as_ref().map(|g| g.ticket), p.below_ticket()];
        panes.flat_map(of).flatten().collect()
    }
    /// It can be looked below the folder in sight, or is so already.
    pub(crate) fn looks_further(&self, pane: usize) -> Option<bool> {
        let p = &self.panes()[pane];
        (p.is_below() || p.may_look_below()).then(|| p.is_below())
    }
}
