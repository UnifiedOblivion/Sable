//! Tabs, and the two panes a tab can have.
use crate::{pane::Then, words, Files, Pane, Part, Want, Whole};
use std::path::Path;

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
            self.leave_address();
            self.tab = tab;
            self.part = Part::List;
            self.wake()
        }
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
        let mut pane = Pane::new();
        let view = self.shared.borrow_mut().views.of(path);
        self.wants
            .extend(pane.go(path.into(), vec![], view, self.now));
        // Tabs opened one after another stand in that order.
        let at = if behind {
            let grown = self
                .grown
                .filter(|g| *g > self.tab && *g <= self.tabs.len());
            grown.unwrap_or(self.tab + 1)
        } else {
            self.tab + 1
        };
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
        self.leave_address();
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
            self.wants.extend(gone.let_go())
        } else {
            tab.panes.push(tab.panes[0].twin());
            tab.pane = 1;
            self.wake()
        }
        self.part = Part::List
    }
    pub(crate) fn turn_back(&mut self, forward: bool) {
        let then = if forward { Then::Forward } else { Then::Back };
        let (now, shared) = (self.now, self.shared.clone());
        let view = |p: &Path| shared.borrow_mut().views.of(p);
        let wants = self.pane_mut().turn(then, view, now);
        self.part = Part::List;
        self.wants.extend(wants)
    }
    /// The folder above, with the one a person comes from chosen in it.
    pub(crate) fn go_up(&mut self) {
        let path = self.pane().shown_path(self.now).to_owned();
        if let Some(above) = path.parent() {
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
            crate::Deed::Up => pane.shown_path(self.now).parent().is_some(),
            _ => true,
        }
    }
}
