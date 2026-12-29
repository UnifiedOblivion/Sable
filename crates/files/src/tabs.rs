//! Tabs, and the two panes a tab can have.
use crate::{is_root, words, Files, Pane, Part, Want, Whole};
use platform_win::listing::{Place, Trouble};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

pub struct Tab {
    /// One, or two side by side.
    pub panes: Vec<Pane>,
    /// The one the keyboard is in.
    pub pane: usize,
    /// How much of the width the first of two has.
    pub share: f32,
}
/// Closed tabs that can be brought back.
const SHUT: usize = 20;

impl Tab {
    pub fn new(pane: Pane) -> Self {
        Self {
            panes: vec![pane],
            pane: 0,
            share: 0.5,
        }
    }
    /// Only the folder a pane has reached, or one set aside for later. An
    /// address still being typed or read might even name a file.
    pub fn folder(&self, index: usize) -> Option<&Path> {
        let pane = self.panes.get(index)?;
        match &pane.trouble {
            Some(Trouble::Away | Trouble::Locked | Trouble::SignIn) => return Some(&pane.path),
            Some(_) => return None,
            None => {}
        }
        let waking = pane
            .going
            .as_ref()
            .is_some_and(|g| g.then == crate::pane::Then::Again);
        let known =
            pane.folder.is_some() || pane.page.is_some() || pane.rested().is_some() || waking;
        known.then_some(&pane.path)
    }
    /// Start with empty visits. Only the chosen tab will ask for its folders.
    pub fn unread(left: PathBuf, right: Option<PathBuf>, pane: usize, share: f32) -> Self {
        let mut tab = Self::new(Pane::unread(left, true));
        if let Some(right) = right {
            tab.panes.push(Pane::unread(right, true));
            tab.pane = pane.min(1);
            if share.is_finite() {
                tab.share = share.clamp(0.25, 0.75)
            }
        }
        tab
    }
}
impl Files {
    /// What a tab says: the folder of the pane its keyboard is in.
    pub fn title(&self, tab: usize) -> String {
        let t = &self.tabs[tab];
        let path = t.panes[t.pane].shown_path(self.now);
        if path.as_os_str().is_empty() {
            return words::NEW_TAB.into();
        }
        self.name_of(path)
    }
    /// Go to a tab. Its files are there at once, unless they were let go.
    pub fn choose_tab(&mut self, tab: usize) {
        if tab < self.tabs.len() {
            self.leave_wells();
            self.tab = tab;
            self.part = Part::List;
            self.wake()
        }
    }
    /// The tab and the pane that show a folder, or are about to: the one the
    /// keyboard is in before all others.
    fn find(&self, folder: &Path) -> Option<(usize, usize)> {
        // Windows takes a name in any capitals, with a `\` at its end or not.
        let low = |p: &Path| p.to_string_lossy().trim_end_matches('\\').to_lowercase();
        let wanted = low(folder);
        let at = |tab: usize| {
            let t = &self.tabs[tab];
            let mut panes = std::iter::once(t.pane).chain(0..t.panes.len());
            let pane = panes.find(|p| low(t.panes[*p].bound_for()) == wanted);
            pane.map(|p| (tab, p))
        };
        at(self.tab).or_else(|| (0..self.tabs.len()).find_map(at))
    }
    /// An outside request must not finish an edit, answer a question about
    /// another selection or put the requested file behind a sheet.
    pub fn accepts_folder(&self) -> bool {
        !self.is_written_in() && self.asking.is_none() && self.ledger().is_none() && !self.peeks()
    }
    /// Whether a folder is open here, and then whether it is in sight.
    pub fn shows(&self, folder: &Path) -> Option<bool> {
        self.find(folder).map(|(tab, _)| tab == self.tab)
    }
    /// Go to a folder that is open here. False when none of the tabs has it.
    pub fn turn_to(&mut self, folder: &Path) -> bool {
        let Some((tab, pane)) = self.find(folder) else {
            return false;
        };
        self.leave_wells();
        self.tabs[tab].pane = pane;
        // Only this pane was requested. Its sibling still needs the
        // safeguards for reading an unattended folder from a saved session.
        let restart = self.tabs[tab].panes[pane].requested();
        if tab != self.tab {
            self.choose_tab(tab)
        }
        self.part = Part::List;
        // One that could not be read may be there by now.
        if restart || (self.pane().trouble.is_some() && self.pane().going.is_none()) {
            self.show_again(vec![])
        }
        true
    }
    /// Read the folder of this pane once more, by the name it has here.
    fn show_again(&mut self, names: Vec<OsString>) {
        let path = self.pane().bound_for().to_owned();
        self.show(&path, names)
    }
    /// Go to a folder that is open here, and choose files in it by name.
    pub fn point_out(&mut self, folder: &Path, names: Vec<OsString>) -> bool {
        if !self.turn_to(folder) {
            return false;
        }
        let room = self.room(self.at_pane());
        if !names.is_empty() && !self.pane_mut().point_out(&names, room) {
            // One of them came just now, or the files were let go.
            self.show_again(names)
        }
        true
    }
    /// Read the folders in sight that were let go, or never read.
    pub fn wake(&mut self) {
        let now = self.now;
        for pane in &mut self.tabs[self.tab].panes {
            let view = self.shared.borrow_mut().views.of(&pane.path);
            self.wants.extend(pane.wake(view, now))
        }
    }
    /// A new tab beside this one, with a folder. `behind` leaves the present
    /// one in sight.
    pub fn open_tab(&mut self, path: &Path, behind: bool) {
        self.open_tab_with(path, vec![], behind)
    }
    /// Tabs opened one after another stand in that order.
    fn behind(&self) -> usize {
        self.grown
            .filter(|g| *g > self.tab && *g <= self.tabs.len())
            .unwrap_or(self.tab + 1)
    }
    /// A large selection must not start a worker for every folder at once.
    pub(crate) fn open_unread(&mut self, folders: Vec<PathBuf>) {
        let at = self.behind();
        self.grown = Some(at + folders.len());
        let tabs = folders
            .into_iter()
            .map(|path| Tab::new(Pane::unread(path, false)));
        self.tabs.splice(at..at, tabs);
    }
    /// The same, with some of its files chosen.
    pub fn open_tab_with(&mut self, path: &Path, names: Vec<OsString>, behind: bool) {
        let mut pane = Pane::new();
        let view = self.shared.borrow_mut().views.of(path);
        self.wants
            .extend(pane.go(path.into(), names, view, self.now));
        let at = if behind { self.behind() } else { self.tab + 1 };
        self.tabs.insert(at, Tab::new(pane));
        if behind {
            self.grown = Some(at + 1)
        } else {
            self.choose_tab(at)
        }
    }
    pub fn close_tab(&mut self, tab: usize) {
        if tab >= self.tabs.len() {
            return;
        }
        if self.tabs.len() == 1 {
            return self.want(Want::Window(Whole::Close));
        }
        self.leave_wells();
        let mut shut = self.tabs.remove(tab);
        for pane in &mut shut.panes {
            self.wants.extend(pane.let_go())
        }
        self.shut.push(shut);
        if self.shut.len() > SHUT {
            self.shut.remove(0);
        }
        if self.tab > tab || self.tab == self.tabs.len() {
            self.tab -= 1
        }
        self.choose_tab(self.tab)
    }
    pub fn reopen_tab(&mut self) {
        if let Some(tab) = self.shut.pop() {
            self.tabs.insert(self.tab + 1, tab);
            self.choose_tab(self.tab + 1)
        }
    }
    /// Take a tab out for a window of its own.
    pub(crate) fn take_tab(&mut self, tab: usize) -> Option<Tab> {
        if self.tabs.len() < 2 {
            return None;
        }
        let out = self.tabs.remove(tab);
        if self.tab > tab || self.tab == self.tabs.len() {
            self.tab -= 1
        }
        self.choose_tab(self.tab);
        Some(out)
    }
    pub(crate) fn split(&mut self) {
        self.leave_address();
        let tab = &mut self.tabs[self.tab];
        if tab.panes.len() > 1 {
            // The pane with the keyboard stays.
            let mut gone = tab.panes.remove(1 - tab.pane);
            tab.pane = 0;
            self.wants.extend(gone.let_go());
            self.told = Some(words::JOIN.into())
        } else {
            tab.panes.push(tab.panes[0].twin());
            tab.pane = 1;
            self.told = Some(words::SPLIT.into());
            self.wake()
        }
        self.part = Part::List
    }
    pub(crate) fn turn_back(&mut self, forward: bool) {
        self.leave_list();
        match self.pane().one_more(forward) {
            Some(then) => self.turn(then),
            // The way back from where it was going to: it stays.
            None => self.stop(),
        }
    }
    /// The folder above, with the one a person comes from chosen in it. The
    /// drives lie in This PC.
    pub(crate) fn go_up(&mut self) {
        let path = self.pane().shown_path(self.now).to_owned();
        if is_root(&path) {
            self.show(&Place::Pc.path(), vec![path.into()])
        } else if let Some(above) = above(&path) {
            let from = path.file_name().map(Into::into);
            self.show(above, from.into_iter().collect())
        }
    }
    /// The folder can be gone up from, back from, or forward from.
    pub fn can(&self, deed: crate::Deed) -> bool {
        let pane = self.pane();
        match deed {
            crate::Deed::Back => !pane.back.is_empty(),
            crate::Deed::Forward => !pane.forward.is_empty(),
            crate::Deed::Up => {
                let here = pane.shown_path(self.now);
                is_root(here) || above(here).is_some()
            }
            // The last change may be one of yesterday, which nobody has asked
            // about yet.
            crate::Deed::Undo => {
                self.can.change && self.turns.as_ref().is_none_or(|t| t[0].is_some())
            }
            crate::Deed::Redo => {
                self.can.change && self.turns.as_ref().is_some_and(|t| t[1].is_some())
            }
            _ => true,
        }
    }
}
/// The folder that holds another. Nothing holds a place.
fn above(path: &Path) -> Option<&Path> {
    path.parent().filter(|p| !p.as_os_str().is_empty())
}

#[test]
fn an_explicit_open_only_lifts_the_restore_guard_for_its_own_pane() {
    let mut f = crate::tests::Stage::new().f;
    let left = PathBuf::from(r"C:\one");
    let right = PathBuf::from(r"C:\two");
    f.tabs
        .push(Tab::unread(left.clone(), Some(right.clone()), 0, 0.5));
    assert!(f.point_out(&left, vec![]));
    let waking = f.wants();
    assert!(waking
        .iter()
        .any(|w| matches!(w, Want::Read {path, restoring: false, ..} if path == &left)));
    assert!(waking
        .iter()
        .any(|w| matches!(w, Want::Read {path, restoring: true, ..} if path == &right)));
    let guarded = f.tabs[1].panes[1].going.as_ref().unwrap().ticket;
    assert!(f.point_out(&right, vec![]));
    let reopened = f.wants();
    assert!(reopened
        .iter()
        .any(|w| matches!(w, Want::Stop(t) if *t == guarded)));
    assert!(reopened
        .iter()
        .any(|w| matches!(w, Want::Read {path, restoring: false, ..} if path == &right)));
    assert!(!f.loaded(guarded, Err(Trouble::Away)));
}

#[test]
fn restored_panes_are_read_only_when_chosen_and_have_fresh_visits() {
    let mut f = crate::tests::Stage::new().f;
    let left = PathBuf::from(r"C:\one");
    let right = PathBuf::from(r"C:\two");
    let split = Tab::unread(left.clone(), Some(right.clone()), usize::MAX, 9.);
    let single = Tab::unread(Place::Pc.path(), None, 1, f32::NAN);
    f.tabs = vec![single, split];
    f.wake();
    assert_eq!((f.at_pane(), f.tabs[0].share), (0, 0.5));
    assert!(matches!(f.wants()[..], [Want::Look]));
    assert_eq!(f.tabs[1].folder(0), Some(left.as_path()));
    f.tabs[1].panes[0].trouble = Some(Trouble::Locked);
    assert_eq!(f.tabs[1].folder(0), Some(left.as_path()));
    f.tabs[1].panes[0].trouble = Some(Trouble::KeptOut);
    assert!(f.tabs[1].folder(0).is_none());
    f.tabs[1].panes[0].trouble = None;
    f.choose_tab(1);
    assert_eq!((f.at_pane(), f.tabs[1].share), (1, 0.75));
    assert_eq!(f.tabs[1].folder(1), Some(right.as_path()));
    assert_eq!(f.tickets().len(), 2);
    assert_eq!(
        f.wants()
            .iter()
            .filter(|w| matches!(
                w,
                Want::Read {
                    restoring: true,
                    ..
                }
            ))
            .count(),
        2
    );
    assert!(f
        .panes()
        .iter()
        .all(|p| p.back.is_empty() && p.filter.text.is_empty()));
    f.open_tab(Path::new(r"C:\unconfirmed.txt"), false);
    assert!(f.tabs[f.tab].folder(0).is_none());
    f.open_unread(vec![PathBuf::from(r"C:\chosen")]);
    f.choose_tab(f.tab + 1);
    assert!(f.wants().iter().any(|w| matches!(w, Want::Read { restoring: false, path, .. } if path == Path::new(r"C:\chosen"))));
}
