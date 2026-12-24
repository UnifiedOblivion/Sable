//! The lists that open under a control: where the arrows lead, and the
//! columns. They are drawn and reached as the suggestions of the path box
//! are, and nothing is written while one is open.
use crate::{
    groups::GROUPS,
    layout::HEAD,
    pane::{Then, Visit},
    path::{Address, MOST},
    words, Choice, Deed, Files, Key, Mods, Part, Rect, Spot,
};
use platform_win::listing::By;

/// An arrow that is held down this long lists where it leads.
pub(crate) const LONG: f64 = 0.5;
/// How far one key makes a column wider.
const WIDER: f32 = 8.;
/// No column is narrower or wider than this.
pub(crate) const WIDTHS: (f32, f32) = (48., 480.);

/// Where a list is, and the control that opened it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Under {
    pub at: (f32, f32),
    pub by: Spot,
}
impl Files {
    /// The control whose list is open.
    pub fn listed(&self) -> Option<Spot> {
        Some(self.address.as_ref()?.under?.by)
    }
    /// What a screen reader calls the list that is open.
    pub fn choices_name(&self) -> &'static str {
        match self.listed() {
            Some(Spot::Back) => words::VISITS.0,
            Some(Spot::Forward) => words::VISITS.1,
            Some(Spot::Column(..)) => words::COLUMNS,
            Some(Spot::View) => words::VIEW,
            _ => words::SUGGESTIONS,
        }
    }
    /// Close such a list, and leave the path box as it is.
    pub fn leave_list(&mut self) {
        if self.listed().is_some() {
            self.address = None
        }
    }
    /// List the folders this pane was in before, or those it came back from.
    /// The nearest one is on top.
    pub(crate) fn list_visits(&mut self, forward: bool) {
        let (pane, p) = (self.at_pane(), self.pane());
        let (by, all) = match forward {
            true => (Spot::Forward, &p.forward),
            false => (Spot::Back, &p.back),
        };
        let Some(at) = self.control(by).map(|c| c.at).filter(|_| !all.is_empty()) else {
            return;
        };
        let choice = |(i, v): (usize, &Visit)| Choice::Visit {
            name: self.name_of(&v.path),
            path: v.path.clone(),
            steps: i + 1,
        };
        let choices = all.iter().rev().take(MOST).enumerate().map(choice);
        let choices = choices.collect();
        let at = (at.x, at.foot() + 5.);
        self.address = Some(Address::list(pane, choices, Under { at, by }))
    }
    /// List the columns under the header, with a mark at those that are
    /// shown. It stays open, for whoever wants to change more than one.
    pub(crate) fn list_columns(&mut self, pane: usize, by: By, x: f32) {
        let Some(l) = self.layout.panes.get(pane) else {
            return;
        };
        let at = (x, l.header.y + HEAD + 2.);
        self.tabs[self.tab].pane = pane;
        let columns = self.pane().columns.0.iter();
        // Without its name a file could not be told from another.
        let columns = columns.map(|c| c.by).filter(|by| *by != By::Name);
        let mut choices: Vec<_> = columns.map(Choice::Column).collect();
        choices.push(Choice::Deed(Deed::Fit));
        let by = Spot::Column(pane, by);
        self.address = Some(Address::list(pane, choices, Under { at, by }))
    }
    /// List the ways to show this folder under their button.
    fn list_looks(&mut self) {
        let by = Spot::View;
        let Some(at) = self.control(by).map(|c| c.at) else {
            return;
        };
        if self.pane().page.is_some() {
            // A page has one look, and it is its own.
            return;
        }
        let groups = GROUPS.map(Deed::Group);
        let choices = Deed::LOOKS.into_iter().chain(groups).map(Choice::Deed);
        let choices = choices.collect();
        let at = (at.x, at.foot() + 5.);
        let pane = self.at_pane();
        self.address = Some(Address::list(pane, choices, Under { at, by }))
    }
    /// The line of a list that says how things are now.
    pub fn is_on(&self, choice: &Choice) -> bool {
        match choice {
            Choice::Deed(Deed::Look(shape)) => {
                // The wheel has sizes between those that are listed.
                words::deed(Deed::Look(*shape)) == words::deed(Deed::Look(self.pane().shape))
            }
            Choice::Deed(Deed::Group(by)) => self.pane().sort().group == *by,
            _ => false,
        }
    }
    /// A column of the list: whether it is shown, and whether there is room
    /// for it.
    pub fn column_state(&self, by: By) -> (bool, bool) {
        let pane = self.at_pane();
        let on = self.pane().columns.0.iter().any(|c| c.by == by && c.on);
        let l = self.layout.panes.get(pane);
        let fits = l.is_some_and(|l| l.columns.iter().any(|c| c.0 == by));
        (on, fits)
    }
    /// Open the list a control has: with the right button, a long press or a
    /// key.
    pub(crate) fn list_of(&mut self, spot: Spot, x: f32) {
        match spot {
            Spot::Back => self.list_visits(false),
            Spot::Forward => self.list_visits(true),
            Spot::Column(pane, by) => self.list_columns(pane, by, x),
            Spot::Inside(pane, crumb) => self.list_inside(pane, crumb),
            Spot::View => self.list_looks(),
            _ => {}
        }
    }
    /// The same by a key, which goes on in the list from what is so now.
    pub(crate) fn list_by_key(&mut self, spot: Spot) {
        let x = self.control(spot).map_or(0., |c| c.at.x);
        self.list_of(spot, x);
        let all = self.address.iter().flat_map(|a| &a.choices);
        let on = all.into_iter().position(|c| self.is_on(c));
        if let Some(a) = self.address.as_mut().filter(|a| !a.choices.is_empty()) {
            a.at = Some(on.unwrap_or(0))
        }
    }
    /// Go back or forward by some folders at once.
    pub(crate) fn turn(&mut self, then: Then) {
        let (now, shared) = (self.now, self.shared.clone());
        let view = |p: &std::path::Path| shared.borrow_mut().views.of(p);
        let wants = self.pane_mut().turn(then, view, now);
        self.part = Part::List;
        self.wants.extend(wants)
    }
    /// A letter while a list is open goes to the next line that begins with
    /// it.
    pub(crate) fn find_choice(&mut self, c: char) {
        let begins = |choice: &Choice| {
            let name = self.choice_name(choice).to_lowercase();
            name.starts_with(&c.to_lowercase().to_string())
        };
        let Some(a) = &self.address else { return };
        let from = a.at.map_or(0, |i| i + 1);
        let n = a.choices.len();
        let mut all = (0..n).map(|i| (from + i) % n);
        if let (Some(i), Some(a)) = (all.find(|i| begins(&a.choices[*i])), &mut self.address) {
            a.at = Some(i)
        }
    }
    /// What a line of a list says.
    pub(crate) fn choice_name(&self, choice: &Choice) -> String {
        match choice {
            Choice::Folder { name, .. } | Choice::Visit { name, .. } => name.clone(),
            Choice::Deed(d) => words::deed(*d).0.into(),
            Choice::Column(by) => {
                let bin = self.pane().folder.as_ref().is_some_and(|f| f.is_bin());
                words::column(*by, bin).into()
            }
        }
    }
    /// A key on the header of a column that does more than go to the next:
    /// Ctrl moves the column, Shift makes it wider or narrower, and Down
    /// lists all of them.
    pub(crate) fn header_key(&mut self, key: Key, m: Mods) -> bool {
        let Some(Spot::Column(pane, by)) = self.stop_at() else {
            return false;
        };
        let right = key == Key::Right;
        match key {
            Key::Down => self.list_by_key(Spot::Column(pane, by)),
            Key::Left | Key::Right if m.ctrl => {
                let shown = &self.layout.panes[pane].columns;
                let Some(at) = shown.iter().position(|c| c.0 == by) else {
                    return true;
                };
                let to = if right {
                    Some(at + 1)
                } else {
                    at.checked_sub(1)
                };
                let Some((next, ..)) = to.and_then(|to| shown.get(to)).copied() else {
                    return true;
                };
                self.move_column(pane, by, next);
                self.place = if right { at + 1 } else { at - 1 }
            }
            Key::Left | Key::Right if m.shift => {
                if by == By::Name {
                    // It has what the others leave.
                    return true;
                }
                if let Some(c) = self.panes_mut()[pane].columns.get_mut(by) {
                    let wide = c.width + if right { WIDER } else { -WIDER };
                    c.width = wide.clamp(WIDTHS.0, WIDTHS.1)
                }
                self.keep_view()
            }
            _ => return false,
        }
        true
    }
    /// Put a column in the place of another one.
    pub(crate) fn move_column(&mut self, pane: usize, by: By, to: By) {
        let columns = &mut self.panes_mut()[pane].columns;
        if let Some(at) = columns.0.iter().position(|c| c.by == to) {
            columns.move_to(by, at)
        }
        self.keep_view()
    }
    /// How wide a list is, and from where on: as wide as its lines need, and
    /// never past the edge of the window.
    pub(crate) fn list_at(&self, under: Under, choices: &[Choice]) -> Rect {
        let r = &self.renderer;
        let text = |c: &Choice| {
            let name = r.line_width(&self.choice_name(c), crate::layout::TEXT, 0);
            let more = match c {
                Choice::Visit { path, .. } => {
                    let path = path.to_string_lossy();
                    r.line_width(&path, crate::layout::SMALL, 0).min(260.) + 14.
                }
                Choice::Deed(d) => r.line_width(words::deed(*d).1, crate::layout::SMALL, 0) + 24.,
                _ => 0.,
            };
            name + more
        };
        let wide = choices.iter().map(text).fold(0., f32::max) + 32. + 8. + 18.;
        let most = (self.size.0 - 2. * crate::layout::GAP).max(0.);
        let w = wide.clamp(200., 520.).min(most);
        let x = under.at.0.min(self.size.0 - w - crate::layout::GAP);
        Rect::new(x.max(crate::layout::GAP), under.at.1, w, 0.)
    }
}
