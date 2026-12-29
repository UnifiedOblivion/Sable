//! Tabs, and the two panes a tab can have.
use crate::{is_root, words, Files, Pane, Part, Want, Whole};
use platform_win::listing::Place;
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
        if tab != self.tab {
            self.choose_tab(tab)
        }
        self.part = Part::List;
        // One that could not be read may be there by now.
        if self.pane().trouble.is_some() && self.pane().going.is_none() {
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
        let tabs = folders.into_iter().map(|path| Tab::new(Pane::unread(path)));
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
