//! Words for the search box of an app. The box may be there, behind a button
//! or a menu, or come only with Ctrl+F, and that is the order they are tried
//! in: from what nobody notices to what needs the keyboard. It is the same
//! way into a window as any other, with the same wards, and what was written
//! is read back.
use super::{
    list::{self, Seen},
    typing, words,
    work::{self, Body, Letter},
    *,
};

/// More is no search.
const MOST: usize = 400;
/// How long a box may take to come after it was asked for.
const COMES: Duration = Duration::from_millis(1000);
const LOOK: Duration = Duration::from_millis(40);

/// Programs in which Ctrl+F is something else: a mail is passed on, the last
/// effect is used again, a folder is opened.
fn has_its_own(exe: &str) -> bool {
    matches!(
        exe,
        "outlook"
            | "olk"
            | "hxoutlook"
            | "photoshop"
            | "paintdotnet"
            | "krita"
            | "vlc"
            | "audacity"
    ) || exe.starts_with("gimp")
}

impl Hands {
    /// The two that use the keyboard are always those of `typing`, but for a
    /// test that has none.
    pub(super) fn search(
        &mut self,
        app: App,
        text: &str,
        line: &dyn Hold,
        terms: &Terms,
        find: impl FnOnce(&mut Body, isize) -> typing::End,
        write: impl FnOnce(&mut Body, isize, &str, bool) -> typing::End,
    ) -> Done<Worked> {
        if terms.stopped() {
            return Ok(Worked::Stopped { typed: 0 });
        }
        let ward = ward(app, &terms.excluded)?;
        let text = typing::harmless(text);
        if text.is_empty() || text.chars().count() > MOST {
            return Err(Why::Length);
        }
        let root = self.root(&ward, terms)?;
        self.wake(&ward, &root, terms)?;
        let all = self.read(&ward, &root)?;
        let mut found = self.search_box(&ward, &root, &all, terms);
        // A page of a browser may have a button of that name, which is the
        // page's own.
        if found.is_none() && !sealed::browser(&ward.exe) {
            found = self.behind_a_button(&ward, &all, terms)?;
        }
        if found.is_none() && !terms.stopped() {
            if has_its_own(&ward.exe) {
                return Err(Why::NoBox);
            }
            let mut body = Body::new(self, &root, &ward.exe, line, terms);
            match find(&mut body, app.window) {
                typing::End::Stopped(_) => return Ok(Worked::Stopped { typed: 0 }),
                typing::End::Not(why) => return Err(why),
                typing::End::Seen | typing::End::Unseen => {}
            }
            found = self.box_comes(&ward, terms)?;
        }
        if terms.stopped() {
            return Ok(Worked::Stopped { typed: 0 });
        }
        let field = found.ok_or(Why::NoBox)?;
        let el = field.el.clone();
        let view = self.hold(&ward, vec![field], None, None, 0, terms);
        let done = match self.work(view.id, 1, &Work::Write(text.clone()), None, terms)? {
            Worked::Keys { view, on, .. } => {
                let letter = Letter {
                    view,
                    on,
                    text,
                    yes: None,
                };
                self.type_in(letter, line, terms, write)?
            }
            done => done,
        };
        if matches!(done, Worked::Seen { .. } | Worked::Already { .. }) {
            // The person goes on from there: with Enter, or by looking.
            if crate::places::front(app.window) {
                let inside = || unsafe { el.CurrentHasKeyboardFocus() }.is_ok_and(|b| b.as_bool());
                work::focus(&el, inside);
            } else {
                crate::places::ask_for_the_person(ward.window());
            }
        }
        Ok(done)
    }
    /// The box to search with among what can be used now: the one with the
    /// plainest name, or the first of those.
    pub(super) fn search_box(
        &self,
        ward: &Ward,
        root: &IUIAutomationElement,
        all: &[Seen],
        terms: &Terms,
    ) -> Option<Seen> {
        let browser = sealed::browser(&ward.exe);
        let mut best: Option<(bool, Seen)> = None;
        for s in all {
            let field = matches!(s.kind, Kind::Field | Kind::Picker) && !s.offers.read_only;
            if !field || !words::search_box(&s.name, &s.id) {
                continue;
            }
            // In a browser that is its own Find bar alone: no box of a page,
            // and not the one for addresses, which goes to the web.
            if browser && (address_bar(s) || self.in_a_page(root, s)) {
                continue;
            }
            let mut s = s.clone();
            let full = list::text(&s.el).is_some_and(|t| !list::blank(&t));
            s.state = if full { State::Full } else { State::Empty };
            // One that would have to be asked about is another kind of field.
            if ward.care(&self.uia, &s, &Work::Write(String::new()), terms) != Care::Free {
                continue;
            }
            let plain = words::opens_search(&s.name);
            if best.as_ref().is_none_or(|(was, _)| plain && !was) {
                best = Some((plain, s))
            }
        }
        best.map(|(_, s)| s)
    }
    /// Whether a control is part of what a browser shows, and not of itself.
    pub(super) fn in_a_page(&self, root: &IUIAutomationElement, s: &Seen) -> bool {
        const UP: usize = 60;
        unsafe {
            let Ok(walker) = self.uia.RawViewWalker() else {
                return true;
            };
            let mut at = s.el.clone();
            for _ in 0..UP {
                let Ok(up) = walker.GetParentElement(&at) else {
                    return true;
                };
                at = up;
                if at.CurrentControlType() == Ok(UIA_DocumentControlTypeId) {
                    return !list::draws_a_browser(&list::address(&at));
                }
                let top = self.uia.CompareElements(&at, root);
                if top.is_ok_and(|b| b.as_bool()) {
                    return false;
                }
            }
        }
        // Whoever is so deep in it is no part of the browser.
        true
    }
    /// Presses what is called "Search" and nothing else, or "Find" in the
    /// menu "Edit". Only where the name asks nothing of the person.
    fn behind_a_button(&mut self, ward: &Ward, all: &[Seen], terms: &Terms) -> Done<Option<Seen>> {
        let uia = self.uia.clone();
        let free = |s: &&Seen| ward.care(&uia, s, &Work::Press, terms) == Care::Free && s.enabled;
        let opens = |s: &&Seen| {
            let kind = matches!(
                s.kind,
                Kind::Button | Kind::Switch | Kind::Tab | Kind::Link | Kind::Item | Kind::Entry
            );
            kind && words::opens_search(&s.name)
        };
        // By its name first: to weigh one may ask the app for more of it.
        if let Some(button) = all.iter().filter(opens).find(free).cloned() {
            let page = all.iter().map(Seen::trace).collect();
            if self.press_once(ward, button, Some(page), terms)? {
                if let Some(found) = self.box_comes(ward, terms)? {
                    return Ok(Some(found));
                }
            }
        }
        // A menu of Windows' own opens with a click alone.
        let menu = |s: &&Seen| {
            s.kind == Kind::Entry
                && s.offers.expand
                && !s.classic
                && words::common(&s.name) == Some("edit")
        };
        let Some(menu) = all.iter().find(menu).cloned() else {
            return Ok(None);
        };
        if terms.stopped() {
            return Ok(None);
        }
        let leaf = |open: bool| unsafe {
            let pattern = menu
                .el
                .GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                    UIA_ExpandCollapsePatternId,
                );
            pattern
                .and_then(|p| if open { p.Expand() } else { p.Collapse() })
                .is_ok()
        };
        if !leaf(true) {
            return Ok(None);
        }
        let end = Instant::now() + COMES / 2;
        let mut entry = None;
        while entry.is_none() && Instant::now() < end && !terms.stopped() {
            std::thread::sleep(LOOK);
            // The open menu may be a window of its own.
            for window in work::windows_of(ward.app.pid) {
                let of = App { window, ..ward.app };
                let Ok(there) = super::ward(of, &terms.excluded) else {
                    continue;
                };
                let all = self.root(&there, terms).and_then(|r| self.read(&there, &r));
                let named = |s: &&Seen| s.kind == Kind::Entry && words::opens_search(&s.name);
                entry = all
                    .unwrap_or_default()
                    .iter()
                    .filter(named)
                    .find(free)
                    .cloned();
                if entry.is_some() {
                    break;
                }
            }
        }
        let pressed = match entry {
            Some(entry) => self.press_once(ward, entry, None, terms)?,
            None => false,
        };
        if !pressed {
            // It is left as it was found.
            leaf(false);
            return Ok(None);
        }
        self.box_comes(ward, terms)
    }
    /// Whether it was pressed. `page` is what the window had just now.
    fn press_once(
        &mut self,
        ward: &Ward,
        s: Seen,
        page: Option<Vec<(Kind, String, State)>>,
        terms: &Terms,
    ) -> Done<bool> {
        // One that is on already has its box out, and there is none.
        if matches!(s.state, State::On | State::Chosen) {
            return Ok(false);
        }
        let view = self.hold(ward, vec![s], page, None, 0, terms);
        match self.work(view.id, 1, &Work::Press, None, terms) {
            Ok(Worked::Seen { .. } | Worked::Unseen { .. }) => Ok(true),
            Ok(_) => Ok(false),
            Err(Why::Hangs) => Err(Why::Hangs),
            Err(_) => Ok(false),
        }
    }
    /// Waits for the box that was asked for.
    fn box_comes(&mut self, ward: &Ward, terms: &Terms) -> Done<Option<Seen>> {
        let end = Instant::now() + COMES;
        loop {
            // Whatever has come, it is a window of now that is looked at.
            let root = self.root(ward, terms)?;
            let all = self.read(ward, &root)?;
            let found = self.search_box(ward, &root, &all, terms);
            if found.is_some() || Instant::now() >= end || terms.stopped() {
                return Ok(found);
            }
            std::thread::sleep(LOOK);
        }
    }
}
/// The field for addresses of Chromium's browsers, of Vivaldi and of Firefox.
fn address_bar(s: &Seen) -> bool {
    s.class.contains("Omnibox")
        || s.class.contains("UrlBar-")
        || s.id.contains("urlbar")
        || s.id.contains("searchbar")
}
