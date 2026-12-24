//! One pane: the folder it shows, the one it is on its way to, and where it
//! has been. The old folder stays in sight until the new one is whole.
use crate::{ticket, Field, Folder, Loaded, Page, View, Want};
use platform_win::listing::{By, Listing, Sort, Trouble};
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
/// A folder someone was in, and what it looked like then.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Visit {
    pub path: PathBuf,
    pub top: f64,
    pub chosen: Vec<OsString>,
    pub cursor: Option<OsString>,
    /// How a place that is no folder was left.
    pub(crate) page: Option<Page>,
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
    pub from: f64,
    pub since: f64,
}
pub struct Pane {
    pub path: PathBuf,
    pub folder: Option<Folder>,
    /// In the place of a folder: Home or This PC.
    pub page: Option<Page>,
    pub trouble: Option<Trouble>,
    pub going: Option<Going>,
    /// What is in sight is only what was read of it so far.
    pub partly: bool,
    pub back: Vec<Visit>,
    pub forward: Vec<Visit>,
    pub columns: Columns,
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
            going: None,
            partly: false,
            back: vec![],
            forward: vec![],
            columns: Columns::default(),
            filter: Field::default(),
            typed: String::new(),
            typed_at: 0.,
            order: None,
            glide: None,
            slide: None,
            rest: None,
        }
    }
    /// The same folder in another pane, which reads it for itself.
    pub fn twin(&self) -> Self {
        Self {
            path: self.path.clone(),
            back: self.back.clone(),
            forward: self.forward.clone(),
            columns: self.columns.clone(),
            rest: Some(self.visit()),
            ..Self::new()
        }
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
    pub(crate) fn point_out(&mut self, names: &[OsString], row: f32, view: f32) -> bool {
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
        // A filter would keep them out of sight.
        let shown = |i: &u32| f.row_of(*i).is_some();
        if !f.filter.is_empty() && !found.iter().flatten().all(shown) {
            self.filter = Field::default();
            f.set_filter("")
        }
        f.choose_names(names);
        self.glide = None;
        self.slide = None;
        if let Some(at) = f.cursor_row() {
            f.centre(at, row, view)
        }
        true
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
        (self.is_awaited() && !self.is_slow(now)).then(|| self.wait_ends())
    }
    fn visit(&self) -> Visit {
        if let Some(rest) = &self.rest {
            return rest.clone();
        }
        let mut visit = Visit {
            path: self.path.clone(),
            page: self.page.clone(),
            ..Default::default()
        };
        if let Some(f) = &self.folder {
            let name = |i: u32| f.list.part(i as usize);
            visit.top = f.top;
            visit.cursor = f.cursor.map(name);
            if f.chosen.count() <= NAMES {
                visit.chosen = f.chosen.each().map(name).collect()
            }
        }
        visit
    }
    /// Let the files go. The pane reads them again when it is next seen.
    pub(crate) fn let_go(&mut self) -> Option<Want> {
        let going = self.going.take();
        let stop = going.as_ref().map(|g| Want::Stop(g.ticket));
        self.rest = Some(match going {
            Some(g) if g.then != Then::Again => {
                self.path = g.path;
                g.visit
            }
            _ => self.visit(),
        });
        self.folder = None;
        self.page = None;
        self.trouble = None;
        self.partly = false;
        stop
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
            sort: view.sort,
            top: visit.top,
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
    /// Look at the folder again. Nothing on screen changes until it is read.
    pub fn again(&mut self, now: f64) -> Vec<Want> {
        // It is being read already, and comes with what has changed.
        if self.going.is_some() || self.path.as_os_str().is_empty() {
            return vec![];
        }
        let view = View {
            sort: self.sort(),
            columns: self.columns.clone(),
        };
        self.set_out(self.visit(), Then::Again, view, now)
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
    pub(crate) fn begin(
        &mut self,
        some: Loaded,
        hidden: bool,
        row: f32,
        view: f32,
    ) -> Option<Want> {
        let going = self.going.as_ref()?;
        let shown = self.folder.as_ref().map_or(0, |f| f.list.len());
        let v = &going.visit;
        let from_the_top = v.top == 0. && v.cursor.is_none() && v.chosen.is_empty();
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
        let order = self.arrive(Ok(some), hidden, row, view);
        (self.going, self.partly) = (Some(rest), true);
        order
    }
    /// What was read is here. It may still have to be put in the order that
    /// was asked for since.
    pub(crate) fn arrive(
        &mut self,
        answer: Result<Loaded, Trouble>,
        hidden: bool,
        row: f32,
        view: f32,
    ) -> Option<Want> {
        let going = self.going.take()?;
        let sort = self.sort();
        self.order = None;
        self.partly = false;
        if going.then == Then::Again && self.folder.is_some() {
            match answer {
                Ok(new) => {
                    let f = self.folder.as_mut().expect("it was there");
                    f.follow(new, row);
                    f.top = f.top.clamp(0., f.most(row, view));
                    // Rows came or went under the light.
                    self.slide = None;
                    if f.sort != sort {
                        return self.sort_by(sort, row, view);
                    }
                }
                Err(trouble) => {
                    self.folder = None;
                    self.trouble = Some(trouble)
                }
            }
            return None;
        }
        self.land(going.then, going.path, going.view);
        self.page = None;
        match answer {
            Ok(new) => {
                let mut f = Folder::new(new, hidden);
                f.choose_names(&going.visit.chosen);
                if let Some(cursor) = &going.visit.cursor {
                    let bytes = cursor.to_string_lossy();
                    if let Some(i) = f.list.find(bytes.as_bytes()) {
                        f.cursor = Some(i as u32)
                    }
                }
                f.top = going.visit.top.clamp(0., f.most(row, view));
                if let Some(at) = f.cursor_row().filter(|_| going.then == Then::New) {
                    f.centre(at, row, view)
                }
                self.trouble = None;
                self.folder = Some(f)
            }
            Err(trouble) => {
                self.folder = None;
                self.trouble = Some(trouble)
            }
        }
        None
    }
    /// It is somewhere else now. Where it was goes on the way back or forward.
    fn land(&mut self, then: Then, path: PathBuf, view: View) {
        let was = self.visit();
        let elsewhere = was.path != path;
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
        self.filter = Field::default();
        self.glide = None;
        self.slide = None
    }
    /// Put the rows in another order. A short folder is there at once. A
    /// long one, or one whose types may not be known, keeps its rows until
    /// the new order is whole.
    pub(crate) fn sort_by(&mut self, sort: Sort, row: f32, view: f32) -> Option<Want> {
        let f = self.folder.as_mut()?;
        if f.list.len() > 20_000 || sort.by == By::Kind {
            let ticket = ticket();
            self.order = Some((ticket, sort));
            return Some(Want::Order {
                ticket,
                list: f.list.clone(),
                names: f.names.clone(),
                sort,
            });
        }
        let order = platform_win::listing::arranged(&f.list, &f.names, sort, &[]);
        f.resort(Arc::new(order), sort);
        self.after_sort(row, view);
        None
    }
    pub(crate) fn ordered(&mut self, ticket: u64, order: &Arc<Vec<u32>>, row: f32, view: f32) {
        if let (Some((_, sort)), Some(f)) =
            (self.order.take_if(|o| o.0 == ticket), self.folder.as_mut())
        {
            if order.len() == f.list.len() {
                f.resort(order.clone(), sort);
                self.after_sort(row, view)
            }
        }
    }
    /// The file the keyboard is on stays in sight. Without one the new order
    /// is seen from its beginning.
    fn after_sort(&mut self, row: f32, view: f32) {
        self.glide = None;
        self.slide = None;
        if let Some(f) = &mut self.folder {
            f.top = 0.;
            if let Some(at) = f.cursor_row() {
                f.centre(at, row, view)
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
    pub(crate) fn most(&self, row: f32, view: f32) -> f64 {
        match (&self.page, &self.folder) {
            (Some(p), _) => p.most(view),
            (_, Some(f)) => f.most(row, view),
            _ => 0.,
        }
    }
    pub(crate) fn scroll_to(&mut self, top: f64, row: f32, view: f32) {
        self.glide = None;
        let most = self.most(row, view);
        if let Some(at) = self.top_mut() {
            *at = top.clamp(0., most)
        }
    }
    /// A turn of the wheel. Whole notches glide there, so the eye keeps its
    /// place. The small steps of a touchpad are followed as they come.
    pub(crate) fn wheel(&mut self, by: f64, whole: bool, row: f32, view: f32) {
        let Some(top) = self.top() else { return };
        if whole {
            let to = self.glide.unwrap_or(top) + by;
            self.glide = Some(to.clamp(0., self.most(row, view)))
        } else {
            self.scroll_to(top + by, row, view)
        }
    }
    pub(crate) fn reveal(&mut self, at: usize, row: f32, view: f32) {
        self.glide = None;
        if let Some(f) = &mut self.folder {
            f.reveal(at, row, view)
        }
    }
    /// Move what is on its way. True while there is more to come. `px` is a
    /// pixel in units.
    pub(crate) fn step(&mut self, now: f64, dt: f64, px: f64) -> bool {
        if let (Some(to), Some(top)) = (self.glide, self.top_mut()) {
            let left = to - *top;
            // The last pixels go in whole ones, or the end would crawl.
            let by = left * (1. - (-dt / GLIDE).exp());
            let by = by.abs().max(px).min(left.abs()) * left.signum();
            *top += by;
            if (to - *top).abs() < px / 2. {
                *top = to;
                self.glide = None
            }
        }
        self.slide = self.slide.filter(|s| now - s.since < SLIDE);
        self.glide.is_some() || self.slide.is_some()
    }
    /// Where the light of the chosen row is, for one that lies at `y`.
    pub(crate) fn slid(&self, y: f64, now: f64) -> f64 {
        self.slide.map_or(y, |s| {
            let t = ((now - s.since) / SLIDE).clamp(0., 1.);
            let left = (1. - t).powi(3);
            y + (s.from - y) * left
        })
    }
    pub fn list(&self) -> Option<&Arc<Listing>> {
        self.folder.as_ref().map(|f| &f.list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::tests::loaded;

    fn files(names: &[&str]) -> Loaded {
        let files: Vec<_> = names.iter().map(|n| (*n, 1, 1, 0)).collect();
        loaded(&files, Sort::default())
    }
    fn go(p: &mut Pane, path: &str, names: &[&str]) {
        let wants = p.go(path.into(), vec![], View::default(), 0.);
        assert!(matches!(wants.last(), Some(Want::Read { .. })));
        p.arrive(Ok(files(names)), false, 28., 280.);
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
        p.arrive(Ok(files(&names)), false, 28., 280.);
        let f = p.folder.as_ref().unwrap();
        assert_eq!((f.top, f.chosen.count(), f.cursor), (1000., 1, Some(50)));
        assert_eq!((p.back.len(), p.forward.len()), (0, 1));
        p.turn(Then::Forward(1), |_| View::default(), 0.);
        p.arrive(Err(Trouble::Refused), false, 28., 280.);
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
            p.arrive(Ok(files(&["1"])), false, 28., 280.);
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
        p.arrive(Ok(files(&["1"])), false, 28., 280.);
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
        assert!(p.begin(files(&["b", "d", "f"]), false, 28., 280.).is_none());
        // It is there, though not whole, and nothing says that it takes long.
        assert_eq!((p.path.as_path(), p.back.len()), (Path::new(r"C:\b"), 1));
        assert!(p.reads_on() && !p.is_slow(99.));
        p.folder.as_mut().unwrap().only(1);
        let down = Sort {
            down: true,
            ..Default::default()
        };
        p.sort_by(down, 28., 280.);
        // More of it, and once more less, by a thread that was slow.
        p.begin(files(&["a", "b", "c", "d", "f"]), false, 28., 280.);
        p.begin(files(&["b", "d", "f"]), false, 28., 280.);
        let names = |p: &Pane| {
            let f = p.folder.as_ref().unwrap();
            let name = |i: &u32| f.list.shown(*i as usize).into_owned();
            let rows: Vec<String> = f.rows.iter().map(name).collect();
            (rows.concat(), f.cursor.map(|c| name(&c)))
        };
        assert_eq!(names(&p), ("fdcba".into(), Some("d".into())));
        p.arrive(Ok(files(&["a", "b", "c", "d", "e", "f"])), false, 28., 280.);
        assert_eq!(names(&p), ("fedcba".into(), Some("d".into())));
        assert!(!p.partly && p.going.is_none() && p.back.len() == 1);
        // Whoever stops it keeps what is there, and F5 reads it whole.
        p.go(r"C:\c".into(), vec![], View::default(), 9.);
        p.begin(files(&["b"]), false, 28., 280.);
        assert!(matches!(p.stop()[..], [Want::Stop(_)]));
        assert!(p.partly && !p.reads_on() && names(&p).0 == "b");
        p.again(10.);
        p.arrive(Ok(files(&["a", "b"])), false, 28., 280.);
        assert!(!p.partly && names(&p).0 == "ab");
        // A file that is to be chosen may be in the rest.
        p.go(r"C:\d".into(), vec!["x".into()], View::default(), 11.);
        p.begin(files(&["b"]), false, 28., 280.);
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
        p.wheel(84., true, 28., 280.);
        p.wheel(84., true, 28., 280.);
        let (mut now, mut last, mut frames) = (0., 0., 0);
        while p.step(now, 1. / 144., 1.) {
            let top = p.folder.as_ref().unwrap().top;
            assert!(top > last && top <= 168.);
            (now, last, frames) = (now + 1. / 144., top, frames + 1)
        }
        assert_eq!(p.folder.as_ref().unwrap().top, 168.);
        assert!(frames < 40, "{frames} frames");
        p.wheel(-0.7, false, 28., 280.);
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
        p.arrive(Ok(files(&["1", "2", "3"])), false, 28., 280.);
        assert_eq!(p.folder.as_ref().unwrap().cursor, Some(1));
        assert!(p.back.is_empty() && p.wake(View::default(), 2.).is_empty())
    }
}
