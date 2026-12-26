//! Files that are dragged over a window: where they would go, what would
//! become of them there, and what the window does meanwhile. A folder that is
//! held under opens, and a list goes on where its edge is reached.
//!
//! Nobody here knows where they come from. Whoever drags them says what may
//! be done with them, and that is never gone past.
use crate::{mouse::pane_of, words, Files, Mods, Spot};
use platform_win::listing::Place;
use std::{
    collections::HashSet,
    ffi::OsString,
    path::{Component, Path, PathBuf},
    rc::Rc,
};

/// A folder opens after this long under the pointer.
pub const OPENS: f64 = 0.7;
/// So near the edge of a list it goes on, and as fast as this at the very
/// edge, in units and units a second.
const EDGE: f32 = 32.;
const FAST: f32 = 900.;
/// The pointer has to go this far before what came up under it opens as well.
const AWAY: f32 = 6.;

/// What a drop does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Move,
    Copy,
    /// A shortcut to each of them.
    Link,
    /// Into the bin.
    Bin,
}
/// What whoever drags them lets others do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct May {
    pub copy: bool,
    pub moves: bool,
    pub link: bool,
}
/// Two paths of one file are the same however their letters are written.
fn key(path: &Path) -> OsString {
    let name = path.as_os_str().to_ascii_lowercase();
    let short = name.to_str().map(|n| n.trim_end_matches('\\'));
    short.map_or_else(|| name.clone(), OsString::from)
}
/// The drive or the share a path is on, as far as its letters say.
fn drive(path: &Path) -> Option<OsString> {
    match path.components().next()? {
        Component::Prefix(p) => Some(p.as_os_str().to_ascii_lowercase()),
        _ => None,
    }
}
/// What is dragged, as far as it says where it can go.
#[derive(Clone, Debug, Default)]
pub struct Cargo {
    files: HashSet<OsString>,
    /// The folders they lie in, and the drives of those.
    from: HashSet<OsString>,
    drives: HashSet<OsString>,
    pub may: May,
    /// With the right button: what to do is asked when they are let go.
    pub asks: bool,
}
/// Why nothing would come of a drop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Not {
    /// They are there already, or it is no place for files.
    Quietly,
    /// A folder does not go into itself.
    Itself,
    /// Whoever drags them does not let us.
    Allowed,
    /// What a search has found lies in several folders, and is none itself.
    Found,
}
impl Cargo {
    /// `files` lie on a drive. There are none where a program only promises
    /// some, or drags a picture or a text.
    pub fn new(files: &[PathBuf], may: May, asks: bool) -> Self {
        let from: HashSet<&Path> = files.iter().filter_map(|f| f.parent()).collect();
        Self {
            files: files.iter().map(|f| key(f)).collect(),
            drives: files
                .first()
                .into_iter()
                .chain(files.iter().filter(|f| f.parent().is_none()))
                .map(|p| p.as_path())
                .chain(from.iter().copied())
                .filter_map(drive)
                .collect(),
            from: from.into_iter().map(key).collect(),
            may,
            asks,
        }
    }
    fn is_loose(&self) -> bool {
        self.files.is_empty()
    }
    /// All of them lie there.
    pub fn is_in(&self, folder: &Path) -> bool {
        self.from.len() == 1 && self.from.contains(&key(folder))
    }
    /// It is one of them, or below one.
    fn has(&self, folder: &Path) -> bool {
        folder.ancestors().any(|a| self.files.contains(&key(a)))
    }
    /// Windows' rule: on one drive they are moved, and to another copied.
    /// Shift moves, Ctrl copies, and both or Alt make shortcuts.
    pub fn verb(&self, to: &Path, m: Mods) -> Result<Verb, Not> {
        match Place::of(to) {
            Some(Place::Bin) if !self.is_loose() && self.may.moves => return Ok(Verb::Bin),
            Some(_) => return Err(Not::Quietly),
            None => {}
        }
        let one = self.drives.len() == 1 && drive(to).is_some_and(|d| self.drives.contains(&d));
        let wish = match (m.ctrl, m.shift, m.alt) {
            (true, true, _) | (_, _, true) => Verb::Link,
            (true, ..) => Verb::Copy,
            (_, true, _) => Verb::Move,
            _ if one => Verb::Move,
            _ => Verb::Copy,
        };
        let may = |v: &Verb| match v {
            Verb::Move => self.may.moves && !self.is_loose(),
            Verb::Link => self.may.link && !self.is_loose(),
            _ => self.may.copy,
        };
        // What is not allowed becomes what loses nothing.
        let all = [wish, Verb::Copy, Verb::Link];
        let verb = all.into_iter().find(may).ok_or(Not::Allowed)?;
        match verb {
            Verb::Link => {}
            _ if self.has(to) => return Err(Not::Itself),
            Verb::Move if self.is_in(to) && !self.asks => return Err(Not::Quietly),
            _ => {}
        }
        Ok(verb)
    }
}
/// What is dragged over the window just now.
pub(crate) struct Over {
    cargo: Rc<Cargo>,
    at: (f32, f32),
    m: Mods,
    /// What it is over, and the folder that leads to.
    pub spot: Option<Spot>,
    to: Option<PathBuf>,
    pub verb: Result<Verb, Not>,
    /// Since when it is over that.
    since: f64,
    /// What came up under the pointer stays shut until it has gone on from
    /// here.
    rests: Option<(f32, f32)>,
    /// Whoever drags it shows no label beside the pointer.
    pub bare: bool,
}
impl Files {
    /// Files are dragged over this point. What a drop would do there, and
    /// with which folder.
    pub fn drag_over(
        &mut self,
        at: (f32, f32),
        m: Mods,
        cargo: &Rc<Cargo>,
    ) -> Option<(Verb, PathBuf)> {
        let old = self.drag.take();
        let (spot, since, rests, bare) = match &old {
            Some(o) => (o.spot, o.since, o.rests, o.bare),
            None => (None, self.now, None, false),
        };
        self.note = None;
        self.by_keys = false;
        self.pointer = Some(at);
        self.drag = Some(Over {
            cargo: cargo.clone(),
            at,
            m,
            spot,
            to: None,
            verb: Err(Not::Quietly),
            since,
            rests,
            bare,
        });
        self.aim();
        self.aimed()
    }
    /// What can be done with them in a folder, for the menu of the right
    /// button. The first is what would be done without one.
    pub fn verbs(cargo: &Cargo, to: &Path) -> Vec<Verb> {
        let keys = |ctrl, shift| Mods {
            ctrl,
            shift,
            alt: false,
        };
        let all = [(false, false), (true, false), (false, true), (true, true)];
        let mut out = vec![];
        for (ctrl, shift) in all {
            if let Ok(verb) = cargo.verb(to, keys(ctrl, shift)) {
                let here = verb == Verb::Move && cargo.is_in(to);
                if !here && !out.contains(&verb) {
                    out.push(verb)
                }
            }
        }
        out
    }
    /// What a drop would do now.
    pub fn aimed(&self) -> Option<(Verb, PathBuf)> {
        let drag = self.drag.as_ref()?;
        Some((drag.verb.ok()?, drag.to.clone()?))
    }
    /// Files are dragged over it.
    pub fn is_dragged_over(&self) -> bool {
        self.drag.is_some()
    }
    /// Whether whoever drags them shows by itself what we say of it.
    pub fn drag_is_labelled(&mut self, labelled: bool) -> bool {
        let Some(drag) = &mut self.drag else {
            return false;
        };
        std::mem::replace(&mut drag.bare, !labelled) == labelled
    }
    /// They were dragged on, or let go.
    pub fn drag_leaves(&mut self) {
        if self.drag.take().is_some() {
            self.leave()
        }
    }
    /// Find out what is under them, which changes without the pointer too.
    pub(crate) fn aim(&mut self) {
        let Some(mut drag) = self.drag.take() else {
            return;
        };
        let takes = self.takes_at(drag.at);
        let found = match takes {
            Some((Spot::Blank(i), _)) => self.panes()[i].is_found(),
            _ => false,
        };
        let (spot, to) = takes.filter(|_| !found).unzip();
        if spot != drag.spot {
            (drag.spot, drag.since) = (spot, self.now)
        }
        let far = |from: (f32, f32)| {
            let (x, y) = (drag.at.0 - from.0, drag.at.1 - from.1);
            x.abs().max(y.abs()) > AWAY
        };
        if drag.rests.is_some_and(far) {
            (drag.rests, drag.since) = (None, self.now)
        }
        drag.verb = match &to {
            Some(to) => drag.cargo.verb(to, drag.m),
            None if found => Err(Not::Found),
            None => Err(Not::Quietly),
        };
        self.over = spot.filter(|s| !matches!(s, Spot::Blank(_)));
        drag.to = to;
        self.drag = Some(drag)
    }
    /// What a drop at a point is for, and the folder that is.
    fn takes_at(&self, at: (f32, f32)) -> Option<(Spot, PathBuf)> {
        let spot = self.spot(at);
        let pane = match spot {
            // Whatever lies over the files has to be done with first.
            Some(
                Spot::Look(true)
                | Spot::LookAt(true, _)
                | Spot::ClosePeek
                | Spot::Batch(_)
                | Spot::Ledger(_)
                | Spot::Choice(_)
                | Spot::Naming,
            ) => return None,
            Some(Spot::Tab(i) | Spot::CloseTab(i)) => {
                let tab = self.tabs.get(i)?;
                let path = tab.panes[tab.pane].bound_for().to_owned();
                return Some((Spot::Tab(i), path));
            }
            Some(Spot::Eject(i)) => {
                let spot = Spot::Drive(i);
                return Some((spot, self.leads_to(spot)?));
            }
            Some(spot) => {
                if let Some(path) = self.leads_to(spot) {
                    let spot = match spot {
                        Spot::Beside(i, row) => Spot::Row(i, row),
                        spot => spot,
                    };
                    return Some((spot, path));
                }
                pane_of(spot)
            }
            None => None,
        };
        let on = |p: &crate::PaneLayout| p.sheet.has(at);
        let pane = pane.or_else(|| self.layout.panes.iter().position(on))?;
        // A page shows places, and is no folder.
        let folder = self.panes().get(pane)?.folder.as_ref()?;
        Some((Spot::Blank(pane), folder.path.clone()))
    }
    /// When the folder under them opens.
    fn opens_at(&self) -> Option<f64> {
        let drag = self.drag.as_ref().filter(|d| d.rests.is_none())?;
        let to = drag.to.as_ref()?;
        let opens = match drag.spot? {
            Spot::Blank(_) => false,
            Spot::Tab(i) => i != self.tab,
            // It would show what is in it, and that cannot go there.
            _ => drag.verb != Err(Not::Itself) && self.pane().bound_for() != to,
        };
        opens.then_some(drag.since + OPENS)
    }
    pub(crate) fn drag_wakes(&self) -> Option<f64> {
        self.opens_at()
    }
    /// How fast the list under them goes on, and which.
    fn goes_on(&self) -> Option<(usize, f32)> {
        let at = self.drag.as_ref()?.at;
        let i = self.layout.panes.iter().position(|p| p.list.has(at))?;
        let list = self.layout.panes[i].list;
        let edge = EDGE.min(list.h / 4.);
        let up = (list.y + edge - at.1).max(0.);
        let down = (at.1 - (list.foot() - edge)).max(0.);
        let share = (down - up) / edge;
        (share != 0.).then_some((i, share * share.abs() * FAST))
    }
    /// True while a list goes on.
    pub(crate) fn step_drag(&mut self, dt: f64) -> bool {
        if self.opens_at().is_some_and(|t| t - self.now < 1e-3) {
            self.open_under()
        }
        let Some((i, fast)) = self.goes_on() else {
            return false;
        };
        let room = self.room(i);
        let pane = &mut self.panes_mut()[i];
        let Some(top) = pane.folder.as_ref().map(|f| f.top) else {
            return false;
        };
        pane.scroll_to(top + f64::from(fast) * dt, room);
        let moved = pane.folder.as_ref().map(|f| f.top) != Some(top);
        if moved {
            self.lay();
            self.aim()
        }
        moved
    }
    fn open_under(&mut self) {
        let Some(drag) = &mut self.drag else { return };
        drag.rests = Some(drag.at);
        let (spot, to) = (drag.spot, drag.to.clone());
        let (Some(spot), Some(to)) = (spot, to) else {
            return;
        };
        if let Spot::Tab(i) = spot {
            self.choose_tab(i)
        } else {
            if let Some(i) = pane_of(spot) {
                self.tabs[self.tab].pane = i
            }
            self.show(&to, vec![])
        }
        self.lay();
        self.aim()
    }
    /// What a label beside the pointer says, in two parts: the words, with
    /// `%1` for the second.
    pub fn drag_label(&self) -> Option<(&'static str, String)> {
        let drag = self.drag.as_ref()?;
        match drag.verb {
            Ok(verb) => {
                let to = drag.to.as_ref()?;
                Some((words::dropped(verb), self.shared.borrow().name_of(to)))
            }
            Err(Not::Itself) => Some((words::INTO_ITSELF, String::new())),
            Err(Not::Allowed) => Some((words::NOT_LET, String::new())),
            Err(Not::Found) => Some((words::NO_DROP, String::new())),
            Err(Not::Quietly) => None,
        }
    }
    /// Where that label stands when nobody else shows it: below the pointer,
    /// as Windows has it, and inside the window.
    pub(crate) fn label_at(&self, w: f32) -> Option<(f32, f32)> {
        let drag = self.drag.as_ref().filter(|d| d.bare)?;
        let x = (drag.at.0 + 14.).min(self.size.0 - w - 8.).max(8.);
        let below = drag.at.1 + 22.;
        let y = if below + LABEL > self.size.1 - 8. {
            drag.at.1 - LABEL - 10.
        } else {
            below
        };
        Some((x, y))
    }
}
/// How high the label is.
pub(crate) const LABEL: f32 = 28.;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{tests::*, Button, Want};

    /// What Windows writes on a folder.
    const DIR: u32 = 0x10;
    pub(crate) const ALL: May = May {
        copy: true,
        moves: true,
        link: true,
    };
    const ALT: Mods = Mods { alt: true, ..NONE };
    const BOTH: Mods = Mods {
        ctrl: true,
        ..SHIFT
    };
    pub(crate) fn cargo(files: &[&str]) -> Rc<Cargo> {
        let files: Vec<PathBuf> = files.iter().map(|f| f.into()).collect();
        Rc::new(Cargo::new(&files, ALL, false))
    }
    fn to(c: &Cargo, folder: &str, m: Mods) -> Result<Verb, Not> {
        c.verb(Path::new(folder), m)
    }

    #[test]
    fn the_drive_and_the_keys_say_what_is_done() {
        let c = cargo(&[r"C:\a\one.txt", r"C:\a\two"]);
        for (folder, m, verb) in [
            (r"c:\b", NONE, Verb::Move),
            (r"E:\b", NONE, Verb::Copy),
            (r"\\server\share\b", NONE, Verb::Copy),
            (r"E:\b", SHIFT, Verb::Move),
            (r"C:\b", CTRL, Verb::Copy),
            (r"C:\b", BOTH, Verb::Link),
            (r"C:\b", ALT, Verb::Link),
            // A copy beside itself, and a shortcut there.
            (r"C:\a", CTRL, Verb::Copy),
            (r"C:\A\", ALT, Verb::Link),
            ("shell:RecycleBinFolder", CTRL, Verb::Bin),
        ] {
            assert_eq!(to(&c, folder, m), Ok(verb), "{folder} {m:?}")
        }
        assert_eq!(to(&c, r"C:\A\", NONE), Err(Not::Quietly));
        assert_eq!(to(&c, "shell:Home", NONE), Err(Not::Quietly));
        // From two drives there is no one drive to stay on.
        let two = cargo(&[r"C:\a\one.txt", r"E:\a\two"]);
        assert_eq!(to(&two, r"C:\b", NONE), Ok(Verb::Copy))
    }
    #[test]
    fn a_folder_never_goes_into_itself() {
        let c = cargo(&[r"C:\a\Trip", r"C:\a\x.txt"]);
        for m in [NONE, CTRL, SHIFT] {
            assert_eq!(to(&c, r"C:\a\trip", m), Err(Not::Itself));
            assert_eq!(to(&c, r"C:\a\Trip\sea\far", m), Err(Not::Itself))
        }
        assert_eq!(to(&c, r"C:\a\Trips", NONE), Ok(Verb::Move));
        assert_eq!(to(&c, r"C:\a\Trip", ALT), Ok(Verb::Link))
    }
    #[test]
    fn nothing_is_done_that_whoever_drags_it_does_not_allow() {
        let files = [PathBuf::from(r"C:\a\one.txt")];
        let only = |may| Cargo::new(&files, may, false);
        let copy = May {
            copy: true,
            ..Default::default()
        };
        for m in [NONE, SHIFT, CTRL, ALT] {
            assert_eq!(to(&only(copy), r"C:\b", m), Ok(Verb::Copy));
            assert_eq!(
                to(&only(May::default()), r"C:\b", m),
                Err(Not::Allowed),
                "{m:?}"
            )
        }
        let bin = "shell:RecycleBinFolder";
        assert_eq!(to(&only(copy), bin, NONE), Err(Not::Quietly));
        let link = May {
            link: true,
            ..Default::default()
        };
        assert_eq!(to(&only(link), r"C:\b", SHIFT), Ok(Verb::Link));
        // What is only promised can be nothing but copied.
        let loose = Cargo::new(&[], ALL, false);
        for m in [NONE, SHIFT, ALT] {
            assert_eq!(to(&loose, r"C:\b", m), Ok(Verb::Copy))
        }
        assert_eq!(to(&loose, bin, NONE), Err(Not::Quietly))
    }

    #[test]
    fn the_right_button_asks_for_what_can_be_done() {
        let all = |may, to: &str| {
            let files = [PathBuf::from(r"C:\a\one.txt")];
            Files::verbs(&Cargo::new(&files, may, true), Path::new(to))
        };
        assert_eq!(all(ALL, r"C:\b"), [Verb::Move, Verb::Copy, Verb::Link]);
        assert_eq!(all(ALL, r"E:\b"), [Verb::Copy, Verb::Move, Verb::Link]);
        // Where they are already they cannot be moved to.
        assert_eq!(all(ALL, r"C:\a"), [Verb::Copy, Verb::Link]);
        let copy = May {
            copy: true,
            ..Default::default()
        };
        assert_eq!(all(copy, r"C:\b"), [Verb::Copy]);
        // The bin asks nothing.
        assert_eq!(all(ALL, "shell:RecycleBinFolder"), [Verb::Bin])
    }

    fn row(s: &Stage, i: usize) -> (f32, f32) {
        s.row(i, false)
    }
    fn stage() -> Stage {
        let mut s = Stage::new();
        let files = [
            ("Far", 0, 1, DIR),
            ("Near", 0, 1, DIR),
            ("a.txt", 1, 1, 0),
            ("b.txt", 1, 1, 0),
        ];
        s.show(r"C:\work", &files);
        s
    }
    #[test]
    fn a_press_that_moves_drags_what_is_chosen() {
        let mut s = stage();
        let drags = |s: &mut Stage, b, from: usize| {
            let at = row(s, from);
            s.f.down(b, at, 1, NONE);
            s.f.moved((at.0 + 2., at.1), NONE);
            assert!(s.f.wants().is_empty(), "it only shook");
            s.f.moved((at.0 + 9., at.1), NONE);
            let wants = s.f.wants();
            let Some(Want::Drag(picked, right)) = wants.into_iter().next() else {
                panic!("nothing is dragged")
            };
            assert!(!s.f.is_held());
            (picked.paths(), right)
        };
        // One that was not chosen is chosen with the press.
        let a = [PathBuf::from(r"C:\work\a.txt")];
        assert_eq!(drags(&mut s, Button::Left, 2), (a.to_vec(), false));
        assert_eq!(s.chosen(), ["a.txt"]);
        // On the name of the one that is chosen, too.
        assert_eq!(drags(&mut s, Button::Left, 2).0, a);
        s.key(crate::Key::Letter('A'), CTRL);
        assert_eq!(drags(&mut s, Button::Left, 3).0.len(), 4);
        assert_eq!(s.chosen().len(), 4);
        assert_eq!(drags(&mut s, Button::Right, 3).0.len(), 4);
        assert!(drags(&mut s, Button::Right, 1).1);
        // Without a move the press ends as it always has.
        let at = row(&s, 3);
        s.click(at, NONE);
        assert_eq!(s.chosen(), ["b.txt"]);
        s.click(at, CTRL);
        assert_eq!(s.chosen(), [""; 0])
    }
    #[test]
    fn it_goes_into_the_folder_under_the_pointer_or_the_open_one() {
        let mut s = stage();
        let c = cargo(&[r"C:\else\x.txt"]);
        let over = |s: &mut Stage, at| s.f.drag_over(at, NONE, &c);
        let near = Some((Verb::Move, PathBuf::from(r"C:\work\Near")));
        let work = Some((Verb::Move, PathBuf::from(r"C:\work")));
        let at = row(&s, 1);
        assert_eq!(over(&mut s, at), near);
        assert_eq!(s.f.drag_label().unwrap().1, "Near");
        // On a file, and beside all of them, it is the open one.
        let at = row(&s, 2);
        assert_eq!(over(&mut s, at), work);
        let list = s.f.layout.panes[0].list;
        assert_eq!(over(&mut s, (list.x + 40., list.foot() - 60.)), work);
        let at = s.middle(Spot::Pin(1));
        let downloads = PathBuf::from(r"C:\Users\one\Downloads");
        assert_eq!(over(&mut s, at), Some((Verb::Move, downloads)));
        let at = s.middle(Spot::Drive(0));
        assert_eq!(over(&mut s, at).unwrap().1, Path::new(r"C:\"));
        let at = s.middle(Spot::Place(0));
        assert_eq!(over(&mut s, at), None, "Home is no folder");
        // The title bar takes nothing.
        assert_eq!(over(&mut s, (900., 8.)), None);
        s.f.drag_leaves();
        assert!(s.f.aimed().is_none() && s.f.over.is_none())
    }
    #[test]
    fn a_folder_opens_after_a_while_and_what_comes_up_does_not() {
        let mut s = stage();
        let c = cargo(&[r"C:\else\x.txt"]);
        let at = row(&s, 1);
        s.f.drag_over(at, NONE, &c);
        assert_eq!(s.f.wake_at(), Some(s.f.now + OPENS));
        s.f.now += OPENS - 0.05;
        s.f.drag_over((at.0 + 3., at.1), NONE, &c);
        s.f.step(0.01);
        assert!(s.f.wants().is_empty());
        s.f.now += 0.06;
        s.f.step(0.01);
        let inner = [("One", 0, 1, DIR), ("Two", 0, 1, DIR)];
        assert_eq!(s.answer(&inner), Path::new(r"C:\work\Near"));
        // A folder lies under the pointer now, and nobody went there.
        s.f.now += 5.;
        s.f.step(0.01);
        assert!(s.f.wants().is_empty());
        let it = s.f.drag_over((at.0 + 3., at.1), NONE, &c).unwrap();
        assert_eq!(it.1, Path::new(r"C:\work\Near\Two"));
        s.f.drag_over((at.0 + 20., at.1), NONE, &c);
        s.f.now += OPENS;
        s.f.step(0.01);
        assert_eq!(s.answer(&[]), Path::new(r"C:\work\Near\Two"))
    }
    #[test]
    fn a_folder_that_is_dragged_does_not_open_under_itself() {
        let mut s = stage();
        let c = cargo(&[r"C:\work\Near"]);
        let at = row(&s, 1);
        assert_eq!(s.f.drag_over(at, NONE, &c), None);
        assert_eq!(s.f.drag_label().unwrap().0, words::INTO_ITSELF);
        assert_eq!(s.f.wake_at(), None);
        // Where it lies already nothing is said at all.
        let at = row(&s, 2);
        assert_eq!(s.f.drag_over(at, NONE, &c), None);
        assert_eq!(s.f.drag_label(), None)
    }
    #[test]
    fn a_long_list_goes_on_at_its_edge() {
        let mut s = Stage::new();
        let names: Vec<String> = (0..500).map(|i| format!("{i:03}.txt")).collect();
        let files: Vec<_> = names.iter().map(|n| (n.as_str(), 1, 1, 0)).collect();
        s.show(r"C:\work", &files);
        let c = cargo(&[r"C:\else\x.txt"]);
        let list = s.f.layout.panes[0].list;
        let top = |s: &Stage| s.f.pane().folder.as_ref().unwrap().top;
        s.f.drag_over((list.x + 50., list.mid()), NONE, &c);
        assert!(!s.f.step(0.02) && top(&s) == 0.);
        s.f.drag_over((list.x + 50., list.foot() - 4.), NONE, &c);
        assert!(s.f.step(0.02) && top(&s) > 0.);
        for _ in 0..2000 {
            s.f.step(0.02);
        }
        assert!(!s.f.step(0.02), "it is at its end");
        let far = top(&s);
        s.f.drag_over((list.x + 50., list.y + 4.), NONE, &c);
        assert!(s.f.step(0.02) && top(&s) < far)
    }
    #[test]
    fn a_tab_comes_forward() {
        let mut s = stage();
        s.f.open_tab(Path::new(r"C:\other"), true);
        s.answer(&[]);
        assert_eq!(s.f.tab, 0);
        let c = cargo(&[r"C:\else\x.txt"]);
        let at = s.middle(Spot::Tab(1));
        let it = s.f.drag_over(at, NONE, &c).unwrap();
        assert_eq!(it.1, Path::new(r"C:\other"));
        s.f.now += OPENS;
        s.f.step(0.01);
        assert_eq!(s.f.tab, 1)
    }
}
