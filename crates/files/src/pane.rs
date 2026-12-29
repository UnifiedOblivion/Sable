//! One pane: the folder it shows, the one it is on its way to, and where it
//! has been. The old folder stays in sight until the new one is whole.
use crate::{
    below::{Below, Names, Sought},
    grid::LINE,
    shown::Drift,
    ticket, Choices, Field, Folder, Grid, Loaded, Page, Room, Shape, View, Want,
};
use platform_win::listing::{arranged, By, Groups, Head, Listing, Moment, Sort, Trouble};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Column {
    pub by: By,
    /// In units. The name has what the others leave.
    pub width: f32,
    pub on: bool,
}
/// The columns in their order.
#[derive(Clone, Debug, PartialEq)]
pub struct Columns(pub Vec<Column>);
impl Default for Columns {
    fn default() -> Self {
        let column = |by, width, on| Column { by, width, on };
        Self(vec![
            column(By::Name, 0., true),
            column(By::Modified, 148., true),
            // It gives way first where there is no room for all.
            column(By::Kind, 176., true),
            column(By::Size, 88., true),
        ])
    }
}
impl Columns {
    /// Those of the bin, where a person looks for what they threw away: what
    /// it was called, where it was, and when it went.
    pub fn bin() -> Self {
        let column = |by, width| Column {
            by,
            width,
            on: true,
        };
        Self(vec![
            column(By::Name, 0.),
            column(By::From, 240.),
            column(By::Modified, 148.),
            column(By::Kind, 160.),
            column(By::Size, 88.),
        ])
    }
    pub fn get_mut(&mut self, by: By) -> Option<&mut Column> {
        self.0.iter_mut().find(|c| c.by == by)
    }
    /// Put a column in the place another one has.
    pub fn move_to(&mut self, by: By, to: usize) {
        if let Some(from) = self.0.iter().position(|c| c.by == by) {
            let column = self.0.remove(from);
            self.0.insert(to.min(self.0.len()), column)
        }
    }
}
/// The files of a folder as a column wants them, and the groups they stand
/// in then.
pub type Ordered = (Arc<Vec<u32>>, Option<Arc<Groups>>);
/// A folder someone was in, and what it looked like then.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Visit {
    pub path: PathBuf,
    /// The first read after reopening a saved tab is restricted to local
    /// folders, even when the tab wakes much later than the window.
    restoring: bool,
    pub top: f64,
    pub chosen: Vec<OsString>,
    pub cursor: Option<OsString>,
    /// The groups that were folded.
    pub(crate) folded: Vec<Head>,
    /// How a place that is no folder was left.
    pub(crate) page: Option<Page>,
    /// It was looked below it as well, for this.
    pub(crate) below: Option<Sought>,
}
/// More names than this are not remembered with a folder.
const NAMES: usize = 1000;
/// Folders to go back to.
const VISITS: usize = 100;
/// Letters typed further apart than this begin a new word.
const WORD: f64 = 1.;
/// How long a sheet or a lens is on its way.
const SLIDE: f64 = 0.14;
/// The time in which a turned wheel covers two thirds of its way.
const GLIDE: f64 = 0.045;

/// Move something on to where a wheel was turned, for the next picture. True
/// once it is there. `px` is a pixel in units.
pub(crate) fn glided(top: &mut f64, to: f64, dt: f64, px: f64) -> bool {
    let left = to - *top;
    // The last pixels go in whole ones, or the end would crawl.
    let by = left * (1. - (-dt / GLIDE).exp());
    let by = by.abs().max(px).min(left.abs()) * left.signum();
    *top += by;
    let there = (to - *top).abs() < px / 2.;
    if there {
        *top = to
    }
    there
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Then {
    New,
    /// By so many folders.
    Back(usize),
    Forward(usize),
    /// The same folder, looked at again.
    Again,
}
/// A folder that is being read.
pub struct Going {
    pub ticket: u64,
    pub path: PathBuf,
    pub since: f64,
    pub so_far: usize,
    pub(crate) then: Then,
    view: View,
    visit: Visit,
}
/// Go so many steps along `from`. What is passed on the way is behind then,
/// and the last one is where the pane is.
fn pass(from: &mut Vec<Visit>, behind: &mut Vec<Visit>, steps: usize) {
    let passed = from.split_off(from.len().saturating_sub(steps));
    behind.extend(passed.into_iter().skip(1).rev())
}
/// The place the light of a chosen row slides from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Slide {
    pub from: (f32, f64),
    pub since: f64,
}
pub struct Pane {
    pub path: PathBuf,
    pub folder: Option<Folder>,
    /// In the place of a folder: Home or This PC.
    pub page: Option<Page>,
    pub trouble: Option<Trouble>,
    /// The folder whose files it had last. Of no other can it say that it was
    /// ever there.
    had: PathBuf,
    pub going: Option<Going>,
    /// What is in sight is only what was read of it so far.
    pub partly: bool,
    pub back: Vec<Visit>,
    pub forward: Vec<Visit>,
    pub columns: Columns,
    pub shape: Shape,
    /// How its files stood when they were last put in their places, and the
    /// size of their icons in pixels.
    grid: Option<Grid>,
    px: u32,
    pub(crate) drift: Drift,
    /// When the last of the pictures that come in is all there.
    pub(crate) fades: f64,
    /// Its text is the folder's filter.
    pub filter: Field,
    typed: String,
    typed_at: f64,
    order: Option<(u64, Sort)>,
    /// Where a turned wheel is taking it.
    glide: Option<f64>,
    pub(crate) slide: Option<Slide>,
    /// What it showed before its files were let go to save memory.
    rest: Option<Visit>,
    /// What a job that is over has done to its folder.
    pub(crate) expected: Option<crate::expect::Expected>,
    /// The filter goes on into the folders below. Then `folder` is what was
    /// found in all of them, once there is a word to look for.
    pub(crate) below: Option<Below>,
}
impl Default for Pane {
    fn default() -> Self {
        Self::new()
    }
}
impl Pane {
    pub fn new() -> Self {
        Self {
            path: PathBuf::new(),
            folder: None,
            page: None,
            trouble: None,
            had: PathBuf::new(),
            going: None,
            partly: false,
            back: vec![],
            forward: vec![],
            columns: Columns::default(),
            shape: Shape::default(),
            grid: None,
            px: 0,
            drift: Drift::default(),
            fades: 0.,
            filter: Field::default(),
            typed: String::new(),
            typed_at: 0.,
            order: None,
            glide: None,
            slide: None,
            rest: None,
            expected: None,
            below: None,
        }
    }
    /// A background tab that will first read its folder when it wakes.
    pub(crate) fn unread(path: PathBuf, restoring: bool) -> Self {
        Self {
            rest: Some(Visit {
                path: path.clone(),
                restoring,
                ..Default::default()
            }),
            path,
            ..Self::new()
        }
    }
    /// The same folder in another pane, which reads it for itself.
    pub fn twin(&self) -> Self {
        let mut rest = self.visit();
        if rest.below.take().is_some() {
            // As a filter, a search is that of its own pane, and nothing is
            // looked through that nobody asked for.
            rest.top = 0.
        }
        Self {
            path: self.path.clone(),
            back: self.back.clone(),
            forward: self.forward.clone(),
            columns: self.columns.clone(),
            shape: self.shape,
            rest: Some(rest),
            ..Self::new()
        }
    }
    /// How it is looked at.
    pub fn view(&self) -> View {
        View {
            sort: self.sort(),
            columns: self.columns.clone(),
            shape: self.shape,
        }
    }
    pub(crate) fn grid(&self, room: Room) -> Grid {
        let mut g = self.shape.grid(room);
        if self.is_found() && !g.is_list() {
            // Under its name stands the folder a file was found in.
            g.high += LINE
        }
        g
    }
    /// Its files are others from here on, which stand so. How the ones before
    /// stood says nothing about them.
    pub(crate) fn stands(&mut self, g: Grid) {
        self.grid = Some(g)
    }
    /// How its files stood in the last picture, and how wide their icons were
    /// in pixels.
    pub(crate) fn grid_now(&self) -> Option<Grid> {
        self.grid
    }
    pub(crate) fn icons_px(&self) -> u32 {
        self.px
    }
    /// The order that was asked for is that of other files.
    pub(crate) fn forget_order(&mut self) {
        self.order = None
    }
    /// The files are about to be put in their places. Where those are others
    /// than before, what was looked at stays in sight.
    pub(crate) fn refit(&mut self, room: Room, now: f64) {
        let new = self.grid(room);
        let px = self.shape.px(room.row, 1. / room.px);
        let same = std::mem::replace(&mut self.px, px) == px;
        let old = self.grid.replace(new);
        let Some(f) = &mut self.folder else { return };
        if !same {
            // Each is asked for in its new size.
            f.icons.clear()
        }
        if let Some(old) = old.filter(|old| *old != new) {
            f.refit(&old, &new, room.high);
            self.slide = None;
            self.glide = None
        }
        self.drift.follow(f.top, now)
    }
    /// The path a person takes it to be at. One that takes long is shown on
    /// its way.
    pub fn shown_path(&self, now: f64) -> &Path {
        match &self.going {
            Some(g) if self.is_slow(now) || self.path.as_os_str().is_empty() => &g.path,
            _ => &self.path,
        }
    }
    /// Where it is, or is on its way to.
    pub fn bound_for(&self) -> &Path {
        self.going.as_ref().map_or(&self.path, |g| &g.path)
    }
    /// Choose files by their names, and bring the first of them into the
    /// middle. False when one is not known here yet, and nothing was done.
    pub(crate) fn point_out(&mut self, names: &[OsString], room: Room) -> bool {
        if let Some(g) = self.going.as_mut().filter(|g| g.then == Then::New) {
            g.visit.cursor = names.first().cloned();
            g.visit.chosen = names.to_vec();
            return true;
        }
        let going_on = self.is_awaited();
        let Some(f) = self.folder.as_mut().filter(|_| !going_on) else {
            return false;
        };
        let found = f.find_names(names);
        if found.contains(&None) {
            return false;
        }
        // A folded group or a filter would keep them out of sight.
        let found: Vec<u32> = found.into_iter().flatten().collect();
        f.unfold_for(&found);
        if !f.filter.is_empty() && !f.shows_all(found.iter().copied()) {
            if self.below.is_some() {
                // They are looked for by other words. The folder has them.
                return false;
            }
            self.filter = Field::default();
            f.set_filter("")
        }
        f.choose_found(&found);
        self.glide = None;
        self.slide = None;
        if let Some(at) = f.cursor_row() {
            f.centre(at, &self.shape.grid(room), room.high)
        }
        true
    }
    /// How the folder behind a ticket will be shown, and from where on.
    pub(crate) fn bound_to(&self, ticket: u64) -> Option<(Shape, &Visit)> {
        let going = self.going.as_ref().filter(|g| g.ticket == ticket)?;
        Some((going.view.shape, &going.visit))
    }
    /// What is to be looked for below the folder that is on its way, and what
    /// was chosen of it.
    pub(crate) fn seeks(&self) -> Option<(Sought, Names)> {
        let g = self.going.as_ref().filter(|_| self.is_awaited())?;
        let chosen = (g.visit.chosen.clone(), g.visit.cursor.clone());
        Some((g.visit.below.clone()?, chosen))
    }
    /// Somebody waits for the folder. A second look at one that is in sight
    /// keeps nobody waiting.
    fn is_awaited(&self) -> bool {
        self.going
            .as_ref()
            .is_some_and(|g| g.then != Then::Again || self.folder.is_none())
    }
    /// The folder is taking so long that it says so.
    pub fn is_slow(&self, now: f64) -> bool {
        self.is_awaited() && self.wait_ends() - now < 1e-6
    }
    fn wait_ends(&self) -> f64 {
        let since = self.going.as_ref().map_or(0., |g| g.since);
        since + crate::PATIENCE
    }
    /// When it has to be drawn again although nothing happens.
    pub(crate) fn wake_at(&self, now: f64) -> Option<f64> {
        let waits = (self.is_awaited() && !self.is_slow(now)).then(|| self.wait_ends());
        let all = waits.into_iter().chain(self.below_wakes(now));
        all.min_by(f64::total_cmp)
    }
    fn visit(&self) -> Visit {
        if let Some(rest) = &self.rest {
            return rest.clone();
        }
        let mut visit = Visit {
            path: self.path.clone(),
            page: self.page.clone(),
            below: self.to_seek(),
            ..Default::default()
        };
        if let Some(f) = &self.folder {
            let name = |i: u32| f.known_as(i);
            visit.top = f.top;
            visit.folded = f.folded.clone();
            visit.cursor = f.cursor.map(name);
            if f.chosen.count() <= NAMES {
                visit.chosen = f.chosen.each().map(name).collect()
            }
        }
        visit
    }
    /// Whether the folder it is in was ever seen here.
    pub(crate) fn was_there(&self) -> bool {
        self.had == self.path
    }
    /// Let the files go. The pane reads them again when it is next seen.
    pub(crate) fn let_go(&mut self) -> Vec<Want> {
        let going = self.going.take();
        let mut stop: Vec<Want> = self.end_below().into_iter().collect();
        stop.extend(going.as_ref().map(|g| Want::Stop(g.ticket)));
        self.rest = Some(match going {
            Some(g) if g.then != Then::Again => {
                self.path = g.path;
                g.visit
            }
            _ => self.visit(),
        });
        self.folder = None;
        self.below = None;
        self.page = None;
        self.trouble = None;
        self.partly = false;
        stop
    }
    /// A folder was explicitly requested while its restored tab was
    /// asleep or waking. A guarded read already in flight needs restarting.
    pub(crate) fn requested(&mut self) -> bool {
        if let Some(rest) = &mut self.rest {
            rest.restoring = false;
        }
        self.going.as_ref().is_some_and(|g| g.visit.restoring)
    }
    /// Read again what was let go.
    pub(crate) fn wake(&mut self, view: View, now: f64) -> Vec<Want> {
        match self.rest.take() {
            Some(visit) if self.folder.is_none() && self.going.is_none() => {
                self.set_out(visit, Then::Again, view, now)
            }
            _ => vec![],
        }
    }
    fn set_out(&mut self, visit: Visit, then: Then, view: View, now: f64) -> Vec<Want> {
        let mut wants = vec![];
        if let Some(old) = self.going.take() {
            wants.push(Want::Stop(old.ticket))
        }
        if then != Then::Again {
            // Whoever goes elsewhere looks for nothing here.
            wants.extend(self.end_below())
        }
        if let Some(page) = Page::of(&visit) {
            // Nothing is read for it, so it is there already.
            if then != Then::Again || self.page.is_none() {
                self.land(then, visit.path, view);
                self.folder = None;
                self.trouble = None;
                self.partly = false;
                self.page = Some(page)
            }
            wants.push(Want::Look);
            return wants;
        }
        let ticket = ticket();
        wants.push(Want::Read {
            ticket,
            path: visit.path.clone(),
            restoring: visit.restoring,
            sort: view.sort,
        });
        self.going = Some(Going {
            ticket,
            path: visit.path.clone(),
            since: now,
            so_far: 0,
            then,
            view,
            visit,
        });
        self.typed.clear();
        wants
    }
    pub fn go(&mut self, path: PathBuf, names: Vec<OsString>, view: View, now: f64) -> Vec<Want> {
        let visit = Visit {
            path,
            cursor: names.first().cloned(),
            chosen: names,
            ..Default::default()
        };
        self.set_out(visit, Then::New, view, now)
    }
    /// Go back or forward by some folders, counted from the one that is shown.
    pub(crate) fn turn(
        &mut self,
        then: Then,
        view: impl FnOnce(&Path) -> View,
        now: f64,
    ) -> Vec<Want> {
        let (all, steps) = match then {
            Then::Back(n) => (&self.back, n),
            Then::Forward(n) => (&self.forward, n),
            _ => return vec![],
        };
        let at = all.len().checked_sub(steps);
        let Some(visit) = at.and_then(|at| all.get(at)).cloned() else {
            return vec![];
        };
        let view = view(&visit.path);
        self.set_out(visit, then, view, now)
    }
    /// One more folder back or forward. Whoever presses twice before the
    /// first one is there goes on from that one.
    pub(crate) fn one_more(&self, forward: bool) -> Option<Then> {
        let on_the_way = match self.going.as_ref().map(|g| g.then) {
            Some(Then::Back(n)) => -(n as isize),
            Some(Then::Forward(n)) => n as isize,
            _ => 0,
        };
        match on_the_way + if forward { 1 } else { -1 } {
            0 => None,
            n if n > 0 => Some(Then::Forward((n as usize).min(self.forward.len().max(1)))),
            n => Some(Then::Back(n.unsigned_abs().min(self.back.len().max(1)))),
        }
    }
    /// What it showed before its files were let go.
    pub(crate) fn rested(&self) -> Option<&Visit> {
        self.rest.as_ref()
    }
    /// Every folder it was in and can come back to.
    pub(crate) fn visits_mut(&mut self) -> impl Iterator<Item = &mut Visit> {
        let ways = self.back.iter_mut().chain(&mut self.forward);
        ways.chain(&mut self.rest)
    }
    /// The folder it is on its way to has another path now. What is read under
    /// the old one comes to nothing.
    pub(crate) fn go_on_to(&mut self, path: PathBuf, now: f64) -> Vec<Want> {
        let Some(going) = self.going.take() else {
            return vec![];
        };
        let visit = Visit {
            path,
            ..going.visit
        };
        let mut wants = vec![Want::Stop(going.ticket)];
        wants.extend(self.set_out(visit, going.then, going.view, now));
        wants
    }
    /// Look at the folder again. Nothing on screen changes until it is read.
    pub fn again(&mut self, now: f64) -> Vec<Want> {
        // It is being read already, and comes with what has changed.
        if self.going.is_some() || self.path.as_os_str().is_empty() {
            return vec![];
        }
        self.set_out(self.visit(), Then::Again, self.view(), now)
    }
    /// The same, where names are known that a reading under way may not have:
    /// it began before them, and is not waited for.
    pub(crate) fn again_from_now(&mut self, now: f64) -> Vec<Want> {
        let older = self.going.as_ref().is_some_and(|g| g.then == Then::Again);
        match older {
            true => self.set_out(self.visit(), Then::Again, self.view(), now),
            false => self.again(now),
        }
    }
    pub fn sort(&self) -> Sort {
        match (&self.order, &self.folder) {
            (Some((_, sort)), _) => *sort,
            (_, Some(f)) => f.sort,
            _ => Sort::default(),
        }
    }
    /// Stay where it is after all.
    pub(crate) fn stop(&mut self) -> Vec<Want> {
        let Some(going) = self.going.take() else {
            return vec![];
        };
        if self.folder.is_none() && self.page.is_none() && self.trouble.is_none() {
            // There was nothing before it to stay at.
            self.path = going.path;
            self.trouble = Some(Trouble::Away)
        }
        vec![Want::Stop(going.ticket)]
    }
    /// The rest of the folder in sight is still being read.
    pub fn reads_on(&self) -> bool {
        self.partly && self.going.is_some()
    }
    /// A folder takes long to read, and this much of it is there. It is
    /// shown while the rest follows, unless a file or a place in it is to be
    /// found again, which may be in the rest.
    pub(crate) fn begin(&mut self, some: Loaded, choices: Choices, room: Room) -> Option<Want> {
        let going = self.going.as_ref()?;
        if going.then == Then::Again && self.is_found() {
            return None;
        }
        let shown = self.folder.as_ref().map_or(0, |f| f.list.len());
        let v = &going.visit;
        let from_the_top = v.top == 0. && v.cursor.is_none() && v.chosen.is_empty();
        let from_the_top = from_the_top && v.below.is_none();
        let takes = if self.reads_on() && going.then == Then::Again {
            some.list.len() > shown
        } else {
            going.then != Then::Again && from_the_top
        };
        if !takes {
            return None;
        }
        let rest = Going {
            path: going.path.clone(),
            then: Then::Again,
            view: going.view.clone(),
            visit: going.visit.clone(),
            ..*going
        };
        let order = self.arrive(Ok(some), choices, room);
        (self.going, self.partly) = (Some(rest), true);
        order
    }
    /// What was read is here. It may still have to be put in the order that
    /// was asked for since.
    pub(crate) fn arrive(
        &mut self,
        answer: Result<Loaded, Trouble>,
        choices: Choices,
        room: Room,
    ) -> Option<Want> {
        let going = self.going.take()?;
        self.partly = false;
        if going.then == Then::Again && self.is_found() {
            return self.here_again(answer, room);
        }
        let sort = self.sort();
        self.order = None;
        if answer.is_ok() {
            self.had = going.path.clone()
        }
        if going.then == Then::Again && self.folder.is_some() {
            match answer {
                Ok(new) => {
                    let g = self.grid(room);
                    let f = self.folder.as_mut().expect("it was there");
                    f.follow(new, &g, None);
                    f.top = f.top.clamp(0., f.most(&g, room.high));
                    if std::mem::take(&mut f.renamed) {
                        // It may stand elsewhere with its new name.
                        if let Some(at) = f.cursor_row() {
                            f.reveal(at, &g, room.high)
                        }
                    }
                    // Rows came or went under the light.
                    self.slide = None;
                    if f.sort != sort {
                        return self.sort_by(sort, room);
                    }
                }
                Err(trouble) => {
                    self.folder = None;
                    self.trouble = Some(trouble)
                }
            }
            return None;
        }
        // It may have been looked below the old one while this was on its way.
        let stop = self.end_below();
        self.land(going.then, going.path, going.view);
        self.page = None;
        match answer {
            Ok(new) => {
                let mut f = Folder::new(new, choices);
                if !going.visit.folded.is_empty() {
                    f.folded = going.visit.folded;
                    f.arrange()
                }
                f.choose_names(&going.visit.chosen);
                if let Some(cursor) = &going.visit.cursor {
                    let bytes = cursor.to_string_lossy();
                    // Restoring the cursor must not undo the visibility check
                    // above. Enter would open a file with no row on screen.
                    let entry = f.list.find(bytes.as_bytes()).map(|i| i as u32);
                    if let Some(i) = entry.filter(|i| f.chosen.has(*i) || f.row_of(*i).is_some()) {
                        f.cursor = Some(i)
                    }
                }
                let g = self.grid(room);
                f.top = going.visit.top.clamp(0., f.most(&g, room.high));
                if let Some(at) = f.cursor_row().filter(|_| going.then == Then::New) {
                    f.centre(at, &g, room.high)
                }
                self.trouble = None;
                self.drift = Drift::from(f.top);
                self.folder = Some(f)
            }
            Err(trouble) => {
                self.folder = None;
                self.trouble = Some(trouble)
            }
        }
        stop
    }
    /// It is somewhere else now. Where it was goes on the way back or forward.
    fn land(&mut self, then: Then, path: PathBuf, view: View) {
        let was = self.visit();
        // From what was found below a folder, the folder itself is another
        // place, and there is a way back.
        let elsewhere = was.path != path || was.below.is_some();
        let push = |all: &mut Vec<Visit>| {
            if !was.path.as_os_str().is_empty() {
                all.push(was);
                if all.len() > VISITS {
                    all.remove(0);
                }
            }
        };
        match then {
            // A folder opened once more from itself is not one more step.
            Then::New if elsewhere => {
                push(&mut self.back);
                self.forward.clear()
            }
            Then::Back(steps) => {
                push(&mut self.forward);
                pass(&mut self.back, &mut self.forward, steps)
            }
            Then::Forward(steps) => {
                push(&mut self.back);
                pass(&mut self.forward, &mut self.back, steps)
            }
            _ => {}
        }
        self.path = path;
        self.order = None;
        self.rest = None;
        self.columns = view.columns;
        self.shape = view.shape;
        self.grid = None;
        self.filter = Field::default();
        self.below = None;
        self.glide = None;
        self.slide = None
    }
    /// Put the rows in another order. A short folder is there at once. A
    /// long one, or one whose types may not be known, keeps its rows until
    /// the new order is whole.
    pub(crate) fn sort_by(&mut self, sort: Sort, room: Room) -> Option<Want> {
        let f = self.folder.as_mut()?;
        let kinds = sort.by == By::Kind || sort.group == Some(By::Kind);
        if f.list.len() > 20_000 || kinds {
            let ticket = ticket();
            self.order = Some((ticket, sort));
            return Some(Want::Order {
                ticket,
                list: f.list.clone(),
                names: f.names.clone(),
                sort,
            });
        }
        let mut order = arranged(&f.list, &f.names, sort, &[]);
        let groups = Groups::new(&f.list, sort, &[], Moment::now());
        if let Some(groups) = &groups {
            order = groups.arrange(&f.list, &order)
        }
        f.resort(Arc::new(order), groups.map(Arc::new), sort);
        self.after_sort(room);
        None
    }
    pub(crate) fn ordered(&mut self, ticket: u64, (order, groups): &Ordered, room: Room) {
        if let (Some((_, sort)), Some(f)) =
            (self.order.take_if(|o| o.0 == ticket), self.folder.as_mut())
        {
            if order.len() == f.list.len() {
                f.resort(order.clone(), groups.clone(), sort);
                self.after_sort(room)
            }
        }
    }
    /// Its groups go by a day that is over.
    pub(crate) fn is_of_yesterday(&self, today: Moment) -> bool {
        let groups = self.folder.as_ref().and_then(|f| f.groups.as_ref());
        groups.is_some_and(|g| g.day < today.days) && self.sort().group == Some(By::Modified)
    }
    /// The file the keyboard is on stays in sight. Without one the new order
    /// is seen from its beginning.
    fn after_sort(&mut self, room: Room) {
        self.glide = None;
        self.slide = None;
        let g = self.grid(room);
        if let Some(f) = &mut self.folder {
            f.top = 0.;
            if let Some(at) = f.cursor_row() {
                f.centre(at, &g, room.high)
            }
        }
    }
    /// A letter on the list: go to the next file whose name begins with what
    /// was typed. The same letter again goes on to the next one.
    pub(crate) fn find(&mut self, c: char, now: f64) -> Option<usize> {
        let at = self.folder.as_ref()?.cursor_row();
        let sought = self.sought(c, now);
        let f = self.folder.as_ref()?;
        let from = |next| at.map_or(0, |r| r + usize::from(next));
        let mut sought = sought.into_iter().flatten();
        sought.find_map(|(text, next)| f.find_from(&text, from(next)))
    }
    /// What a letter makes of the word that is typed: what to look for, first
    /// one and then the other, and whether from the next name on.
    pub(crate) fn sought(&mut self, c: char, now: f64) -> [Option<(String, bool)>; 2] {
        if now - self.typed_at > WORD {
            self.typed.clear()
        }
        self.typed_at = now;
        self.typed.push(c);
        let one = self.typed.chars().count() == 1;
        // A name may begin with the same letter twice.
        let same = !one && self.typed.chars().all(|t| t == c);
        let next = same.then(|| (c.to_string(), true));
        [Some((self.typed.clone(), one)), next]
    }
    /// A word is being typed on the list, so a space belongs to it.
    pub(crate) fn is_finding(&self, now: f64) -> bool {
        !self.typed.is_empty() && now - self.typed_at <= WORD
    }

    /// How far it is scrolled, a folder or a page.
    pub fn top(&self) -> Option<f64> {
        let page = self.page.as_ref().map(|p| p.top);
        page.or(self.folder.as_ref().map(|f| f.top))
    }
    fn top_mut(&mut self) -> Option<&mut f64> {
        match (&mut self.page, &mut self.folder) {
            (Some(p), _) => Some(&mut p.top),
            (_, Some(f)) => Some(&mut f.top),
            _ => None,
        }
    }
    /// How far it can be scrolled.
    pub(crate) fn most(&self, room: Room) -> f64 {
        match (&self.page, &self.folder) {
            (Some(p), _) => p.most(room.high),
            (_, Some(f)) => f.most(&self.grid(room), room.high),
            _ => 0.,
        }
    }
    pub(crate) fn scroll_to(&mut self, top: f64, room: Room) {
        self.glide = None;
        let most = self.most(room);
        if let Some(at) = self.top_mut() {
            *at = top.clamp(0., most)
        }
    }
    /// A turn of the wheel. Whole notches glide there, so the eye keeps its
    /// place. The small steps of a touchpad are followed as they come.
    pub(crate) fn wheel(&mut self, by: f64, whole: bool, room: Room) {
        let Some(top) = self.top() else { return };
        if whole {
            let to = self.glide.unwrap_or(top) + by;
            self.glide = Some(to.clamp(0., self.most(room)))
        } else {
            self.scroll_to(top + by, room)
        }
    }
    pub(crate) fn reveal(&mut self, at: usize, room: Room) {
        self.glide = None;
        let g = self.grid(room);
        if let Some(f) = &mut self.folder {
            f.reveal(at, &g, room.high)
        }
    }
    /// Move what is on its way. True while there is more to come. `px` is a
    /// pixel in units.
    pub(crate) fn step(&mut self, now: f64, dt: f64, px: f64) -> bool {
        if let (Some(to), Some(top)) = (self.glide, self.top_mut()) {
            if glided(top, to, dt, px) {
                self.glide = None
            }
        }
        self.slide = self.slide.filter(|s| now - s.since < SLIDE);
        self.glide.is_some() || self.slide.is_some() || now < self.fades
    }
    /// How far the light of the chosen row still is from it, for one that
    /// lies at a place.
    pub(crate) fn slid(&self, (x, y): (f32, f64), now: f64) -> (f32, f32) {
        self.slide.map_or((0., 0.), |s| {
            let t = ((now - s.since) / SLIDE).clamp(0., 1.);
            let left = (1. - t).powi(3) as f32;
            ((s.from.0 - x) * left, (s.from.1 - y) as f32 * left)
        })
    }
    pub fn list(&self) -> Option<&Arc<Listing>> {
        self.folder.as_ref().map(|f| &f.list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{folder::tests::loaded, grid::tests::ROWS};

    fn files(names: &[&str]) -> Loaded {
        let files: Vec<_> = names.iter().map(|n| (*n, 1, 1, 0)).collect();
        loaded(&files, Sort::default())
    }
    fn go(p: &mut Pane, path: &str, names: &[&str]) {
        let wants = p.go(path.into(), vec![], View::default(), 0.);
        assert!(matches!(wants.last(), Some(Want::Read { .. })));
        p.arrive(Ok(files(names)), Choices::default(), ROWS);
    }
    #[test]
    fn pointing_out_several_names_keeps_a_filter_until_it_hides_one() {
        let mut p = Pane::new();
        go(&mut p, r"C:\work", &["z.txt", "b.png", "a.txt"]);
        p.folder.as_mut().unwrap().set_filter("txt");
        assert!(p.point_out(&["z.txt".into(), "a.txt".into()], ROWS));
        let f = p.folder.as_ref().unwrap();
        assert_eq!(f.filter, "txt");
        assert_eq!(f.picked(), [2, 0]);
        assert!(!p.point_out(&["a.txt".into(), "missing".into()], ROWS));
        assert_eq!(p.folder.as_ref().unwrap().picked(), [2, 0]);
        assert!(p.point_out(&["z.txt".into(), "b.png".into()], ROWS));
        let f = p.folder.as_ref().unwrap();
        assert!(f.filter.is_empty());
        assert_eq!(f.picked(), [1, 0]);
        assert_eq!(f.cursor, Some(1));
    }
    #[test]
    fn a_way_back_leads_to_what_was_there() {
        let names: Vec<String> = (0..100).map(|i| format!("{i}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut p = Pane::new();
        go(&mut p, r"C:\a", &names);
        assert!(p.back.is_empty());
        let f = p.folder.as_mut().unwrap();
        f.only(50);
        f.top = 1000.;
        go(&mut p, r"C:\b", &["x"]);
        go(&mut p, r"C:\b", &["x"]);
        assert_eq!((p.back.len(), p.forward.len()), (1, 0));
        p.turn(Then::Back(1), |_| View::default(), 0.);
        // Until it is there, the pane is where it was.
        assert_eq!((p.path.as_path(), p.back.len()), (Path::new(r"C:\b"), 1));
        p.arrive(Ok(files(&names)), Choices::default(), ROWS);
        let f = p.folder.as_ref().unwrap();
        assert_eq!((f.top, f.chosen.count(), f.cursor), (1000., 1, Some(50)));
        assert_eq!((p.back.len(), p.forward.len()), (0, 1));
        p.turn(Then::Forward(1), |_| View::default(), 0.);
        p.arrive(Err(Trouble::Refused), Choices::default(), ROWS);
        assert_eq!(p.trouble, Some(Trouble::Refused));
        assert_eq!((p.back.len(), p.forward.len()), (1, 0))
    }
    #[test]
    fn some_steps_at_once_are_as_many_single_ones() {
        let way = |p: &Pane| {
            let names = |all: &[Visit]| -> String {
                let last = |v: &Visit| v.path.to_string_lossy().chars().last().unwrap();
                all.iter().map(last).collect()
            };
            let here = p.path.to_string_lossy().chars().last().unwrap();
            format!("{}[{here}]{}", names(&p.back), names(&p.forward))
        };
        let mut p = Pane::new();
        for c in ["a", "b", "c", "d", "e"] {
            go(&mut p, &format!(r"C:\{c}"), &["1"])
        }
        let turn = |p: &mut Pane, then: Then| {
            p.turn(then, |_| View::default(), 0.);
            p.arrive(Ok(files(&["1"])), Choices::default(), ROWS);
        };
        assert_eq!(way(&p), "abcd[e]");
        turn(&mut p, Then::Back(3));
        assert_eq!(way(&p), "a[b]edc");
        turn(&mut p, Then::Forward(2));
        assert_eq!(way(&p), "abc[d]e");
        // There are not that many.
        assert!(p.turn(Then::Back(4), |_| View::default(), 0.).is_empty());
        // Pressed again before it is there, it goes on from where it leads.
        assert_eq!(p.one_more(false), Some(Then::Back(1)));
        p.turn(Then::Back(1), |_| View::default(), 0.);
        assert_eq!(p.one_more(false), Some(Then::Back(2)));
        assert_eq!(p.one_more(true), None);
        p.turn(Then::Back(3), |_| View::default(), 0.);
        assert_eq!(p.one_more(false), Some(Then::Back(3)));
        p.arrive(Ok(files(&["1"])), Choices::default(), ROWS);
        assert_eq!(way(&p), "[a]edcb");
        assert_eq!(p.one_more(true), Some(Then::Forward(1)))
    }
    #[test]
    fn a_folder_that_takes_long_says_so_once() {
        let mut p = Pane::new();
        go(&mut p, r"C:\a", &["1"]);
        p.go(r"\\far\away".into(), vec![], View::default(), 5.);
        assert_eq!((p.is_slow(5.1), p.wake_at(5.1)), (false, Some(5.3)));
        assert_eq!(p.shown_path(5.1), Path::new(r"C:\a"));
        assert_eq!((p.is_slow(5.3), p.wake_at(5.3)), (true, None));
        assert_eq!(p.shown_path(5.3), Path::new(r"\\far\away"));
        assert!(matches!(p.stop()[..], [Want::Stop(_)]));
        assert_eq!(p.shown_path(9.), Path::new(r"C:\a"));
        // A second look at the same folder never does.
        p.again(9.);
        assert!(!p.is_slow(99.) && p.again(99.).is_empty())
    }
    #[test]
    fn the_first_files_of_a_long_folder_are_shown_while_the_rest_is_read() {
        let mut p = Pane::new();
        go(&mut p, r"C:\a", &["1"]);
        p.go(r"C:\b".into(), vec![], View::default(), 5.);
        assert!(p
            .begin(files(&["b", "d", "f"]), Choices::default(), ROWS)
            .is_none());
        // It is there, though not whole, and nothing says that it takes long.
        assert_eq!((p.path.as_path(), p.back.len()), (Path::new(r"C:\b"), 1));
        assert!(p.reads_on() && !p.is_slow(99.));
        p.folder.as_mut().unwrap().only(1);
        let down = Sort {
            down: true,
            ..Default::default()
        };
        p.sort_by(down, ROWS);
        // More of it, and once more less, by a thread that was slow.
        p.begin(files(&["a", "b", "c", "d", "f"]), Choices::default(), ROWS);
        p.begin(files(&["b", "d", "f"]), Choices::default(), ROWS);
        let names = |p: &Pane| {
            let f = p.folder.as_ref().unwrap();
            let name = |i: &u32| f.list.shown(*i as usize).into_owned();
            let rows: Vec<String> = f.rows.iter().map(name).collect();
            (rows.concat(), f.cursor.map(|c| name(&c)))
        };
        assert_eq!(names(&p), ("fdcba".into(), Some("d".into())));
        p.arrive(
            Ok(files(&["a", "b", "c", "d", "e", "f"])),
            Choices::default(),
            ROWS,
        );
        assert_eq!(names(&p), ("fedcba".into(), Some("d".into())));
        assert!(!p.partly && p.going.is_none() && p.back.len() == 1);
        // Whoever stops it keeps what is there, and F5 reads it whole.
        p.go(r"C:\c".into(), vec![], View::default(), 9.);
        p.begin(files(&["b"]), Choices::default(), ROWS);
        assert!(matches!(p.stop()[..], [Want::Stop(_)]));
        assert!(p.partly && !p.reads_on() && names(&p).0 == "b");
        p.again(10.);
        p.arrive(Ok(files(&["a", "b"])), Choices::default(), ROWS);
        assert!(!p.partly && names(&p).0 == "ab");
        // A file that is to be chosen may be in the rest.
        p.go(r"C:\d".into(), vec!["x".into()], View::default(), 11.);
        p.begin(files(&["b"]), Choices::default(), ROWS);
        assert!(p.path == Path::new(r"C:\c") && !p.partly)
    }
    #[test]
    fn the_same_letter_goes_on_and_a_word_is_followed() {
        let mut p = Pane::new();
        go(&mut p, r"C:\a", &["aa", "ab", "ac", "b a", "bb"]);
        let mut find = |c: char, now: f64| {
            let row = p.find(c, now);
            if let (Some(r), Some(f)) = (row, p.folder.as_mut()) {
                f.only(f.rows[r])
            }
            row
        };
        assert_eq!(find('a', 0.), Some(0));
        // It is the begin of a name, and stays there.
        assert_eq!(find('a', 0.2), Some(0));
        assert_eq!(find('a', 0.4), Some(1));
        assert_eq!(find('a', 0.6), Some(2));
        assert_eq!(find('b', 2.), Some(3));
        assert_eq!(find(' ', 2.2), Some(3));
        assert_eq!(find('a', 2.4), Some(3));
        assert_eq!(find('q', 4.), None)
    }
    #[test]
    fn a_wheel_ends_where_it_was_turned_to() {
        let names: Vec<String> = (0..100).map(|i| format!("{i}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut p = Pane::new();
        go(&mut p, r"C:\a", &names);
        p.wheel(84., true, ROWS);
        p.wheel(84., true, ROWS);
        let (mut now, mut last, mut frames) = (0., 0., 0);
        while p.step(now, 1. / 144., 1.) {
            let top = p.folder.as_ref().unwrap().top;
            assert!(top > last && top <= 168.);
            (now, last, frames) = (now + 1. / 144., top, frames + 1)
        }
        assert_eq!(p.folder.as_ref().unwrap().top, 168.);
        assert!(frames < 40, "{frames} frames");
        p.wheel(-0.7, false, ROWS);
        assert_eq!(p.folder.as_ref().unwrap().top, 168. - 0.7)
    }
    #[test]
    fn a_resting_pane_comes_back_as_it_was() {
        let mut p = Pane::new();
        go(&mut p, r"C:\a", &["1", "2", "3"]);
        p.folder.as_mut().unwrap().only(1);
        p.let_go();
        assert!(p.folder.is_none());
        let wants = p.wake(View::default(), 1.);
        assert!(matches!(&wants[..], [Want::Read { .. }]));
        p.arrive(Ok(files(&["1", "2", "3"])), Choices::default(), ROWS);
        assert_eq!(p.folder.as_ref().unwrap().cursor, Some(1));
        assert!(p.back.is_empty() && p.wake(View::default(), 2.).is_empty())
    }
}
