//! What other programs add to the menu: asked of the guest when the menu
//! opens, put into it whenever it comes, and remembered for the next one.
use super::*;
use crate::files::guest::{
    keeper::{Guest, Start, Told},
    talk::{Look, Target, Task, Whole, GIVEN},
};
use model::{words, Act, Asked, Do, Their};
use std::collections::HashMap;

/// So many kinds of things are remembered with what was added to them.
const KINDS: usize = 64;
/// An icon in a row, in units.
const ICON: f32 = render::MENU_MARK;

#[derive(Default)]
pub struct Others {
    pub guest: Option<Guest>,
    /// It was told that a window is open.
    called: bool,
    last: HashMap<String, Vec<Their>>,
    pub whole: Option<Shown>,
}
/// Windows' whole menu, which the guest shows.
pub struct Shown {
    number: u128,
    owner: HWND,
    /// Until it is known what was chosen in it.
    on: Option<On>,
}
/// What Files does for each of [`GIVEN`].
const DOES: [Do; GIVEN.len()] = [
    Do::Open,
    Do::Act(Act::Cut),
    Do::Act(Act::Copy),
    Do::Act(Act::Paste),
    Do::Act(Act::Rename),
    Do::Act(Act::Recycle),
];
/// The question an open menu has put to the guest.
#[derive(Default)]
pub struct Asking {
    number: Option<u128>,
    kind: String,
    /// Who is left out, in the order of the rows that name them.
    left: Vec<u128>,
}
fn target(on: &On) -> Option<Target> {
    if on.place().is_some() {
        return None;
    }
    match on {
        // Nobody is asked about files of several folders at once: a menu of
        // Windows is always that of one.
        On::Files(p) => Some(Target::Items {
            folder: p.folder.clone(),
            names: p.names()?,
            folders: p.folders as u32,
        }),
        On::Folder(path) => Some(Target::Space(path.clone())),
        On::Place(path) => Some(Target::one(path, true)),
        On::Binned(_) | On::Found(_) | On::Tab(..) | On::Dropped(..) => None,
    }
}
/// Things of one kind get the same entries, or nearly.
fn kind(on: &On) -> String {
    let is_drive = |path: &Path| path.parent().is_none();
    match on {
        On::Files(p) if p.files() == 0 => "folder".into(),
        On::Files(p) if p.folders > 0 => "mixed".into(),
        On::Files(p) => p
            .ending()
            .map_or("files".into(), |ending| format!(".{ending}")),
        On::Place(path) if is_drive(path) => "drive".into(),
        On::Place(_) => "folder".into(),
        On::Folder(_) | On::Tab(..) => "space".into(),
        On::Found(_) => "found".into(),
        On::Binned(_) => "bin".into(),
        On::Dropped(..) => "drop".into(),
    }
}
impl Others {
    /// What was added to something like this the last time.
    pub fn last(&self, on: &On) -> Option<Vec<Their>> {
        self.last.get(&kind(on)).cloned()
    }
    fn remember(&mut self, kind: &str, theirs: &[Their]) {
        if self.last.len() >= KINDS && !self.last.contains_key(kind) {
            self.last.clear()
        }
        self.last.insert(kind.into(), theirs.to_vec());
    }
    /// Whether Windows has a menu for this, and somebody to show it.
    pub fn shows(&self, on: &On) -> bool {
        let own = match on {
            On::Files(p) => p.scattered,
            On::Found(_) | On::Tab(..) | On::Dropped(..) => true,
            _ => false,
        };
        self.guest.is_some() && !own && on.place().is_none()
    }
    /// It is started in the first quiet moment after a window has opened.
    pub fn is_due(&self) -> bool {
        self.guest.is_some() && !self.called
    }
    pub fn call(&mut self) {
        if let Some(guest) = self.guest.as_ref().filter(|_| !self.called) {
            guest.wanted();
            self.called = true
        }
    }
    /// No window is open any more.
    pub fn leave(&mut self) {
        if let Some(guest) = self.guest.as_ref().filter(|_| self.called) {
            guest.leave()
        }
        self.called = false
    }
    /// Ask for a menu that has just opened.
    pub fn ask(&mut self, menu: &Menu, scale: f32) -> Asking {
        let kind = kind(&menu.wish.on);
        let on = target(&menu.wish.on).filter(|_| menu.asked == Asked::Waits);
        let (Some(guest), Some(on)) = (&self.guest, on) else {
            return Asking::default();
        };
        self.called = true;
        let px = (ICON * scale).round() as u16;
        let number = guest.ask(on, px);
        if menu.wants_with() {
            if let Some(path) = menu.wish.on.paths().pop() {
                guest.with(number, path, px)
            }
        }
        Asking {
            number: Some(number),
            kind,
            left: vec![],
        }
    }
}
impl Manager {
    /// Other makers' code may run, in a process of its own. `data` is Sable's
    /// own folder.
    pub fn have_guest(&mut self, data: Option<PathBuf>) {
        if let Some(start) = said(Start::own().map_err(Into::into)) {
            self.join_guest(start, data)
        }
        if let Some(start) = said(Start::pictures().map_err(Into::into)) {
            self.work.looks.join(start.clone());
            self.work.pictures.join(start)
        }
    }
    pub fn join_guest(&mut self, start: Start, data: Option<PathBuf>) {
        let post = self.post.clone();
        let told = move |told| post.send(News::Guest(told));
        let guest = Guest::new(start, data, told);
        self.menus.others.guest = said(guest.map_err(Into::into))
    }
    /// The guest says something.
    pub fn guest_told(&mut self, told: Told) {
        let of = |open: &Open, n: u128| open.asking.number == Some(n);
        let menu = match &told {
            Told::Fell(name) => {
                // Whoever chose it is looking at the window by now.
                let front = self.windows.iter().position(|w| w.files.active);
                if let Some(w) = self.windows.get_mut(front.unwrap_or(0)) {
                    w.files.note = Some(words::fell(name));
                    w.dirty = true
                }
                return;
            }
            Told::Whole(number, what) => return self.whole_told(*number, *what),
            Told::Found { number: n, .. } | Told::With(n, _) | Told::Again(n) => {
                self.menus.open.as_mut().filter(|o| of(o, *n))
            }
            #[cfg(test)]
            Told::Took(..) => return,
        };
        // It was closed meanwhile.
        let Some(open) = menu else { return };
        open.menu.now = now();
        open.dirty = true;
        let mut done = Said::Stay;
        match told {
            Told::Found {
                theirs, left, all, ..
            } => {
                let (classes, names) = left.into_iter().unzip();
                open.asking.left = classes;
                if all {
                    done = open.menu.answer(theirs, names);
                    self.menus
                        .others
                        .remember(&open.asking.kind, open.menu.theirs())
                } else {
                    done = open.menu.answer_so_far(theirs, names)
                }
            }
            Told::With(_, with) => open.menu.answer_with(with),
            Told::Again(_) => open.menu.ask_again(),
            _ => {}
        }
        self.menu_said(done);
        if access::listening() {
            self.tell_menu()
        }
    }
    /// What only the guest does, because it knows whom it has asked. False
    /// where it is something else.
    pub fn menu_of_others(&mut self, what: &Do) -> bool {
        let Some(open) = &mut self.menus.open else {
            return false;
        };
        let guest = self.menus.others.guest.as_ref();
        let (Some(guest), Some(number)) = (guest, open.asking.number) else {
            return false;
        };
        match what {
            Do::Theirs(id) | Do::With(id) => {
                guest.act(number, *id, open.corner);
                open.asking.number = None;
                self.close_menu(true)
            }
            Do::Again(i) => {
                if let Some(class) = open.asking.left.get(*i) {
                    open.menu.ask_again();
                    open.dirty = true;
                    guest.forgive(*class)
                }
            }
            Do::Whole => {
                let k = open.scale;
                let corner = open.corner;
                let (owner, wish) = (open.owner, open.menu.wish.clone());
                open.asking.number = None;
                self.close_menu(true);
                self.show_whole(owner, wish, k, Some((number, corner)))
            }
            _ => return false,
        }
        true
    }
    /// Have the guest show Windows' whole menu where ours would stand.
    /// A replacement inherits the card's actual corner. It may have moved
    /// away from the click to stay inside the monitor's work area.
    pub fn show_whole(
        &mut self,
        owner: HWND,
        wish: Wish,
        scale: f32,
        replacing: Option<(u128, (i32, i32))>,
    ) {
        let can = self.can();
        let bit = |(i, what): (usize, &Do)| u8::from(model::is_able(can, what)) << i;
        let others = &mut self.menus.others;
        let (Some(guest), Some(on)) = (&others.guest, target(&wish.on)) else {
            return;
        };
        let (number, at) = if let Some((number, (x, y))) = replacing {
            (Some(number), [x, y, x, y])
        } else {
            let px = |u: f32| (u * scale).round() as i32;
            let (x, y) = frame::on_screen(owner, (px(wish.at.x), px(wish.at.y)));
            (None, [x, y, x + px(wish.at.w), y + px(wish.at.h)])
        };
        let look = Look {
            at,
            keys: wish.keys,
            shift: wish.whole,
            dark: !self.menus.skin.skin.light,
            can: DOES.iter().enumerate().map(bit).sum(),
        };
        others.called = true;
        others.whole = Some(Shown {
            number: guest.whole(number, on, look),
            owner,
            on: Some(wish.on),
        });
        // As with a menu of ours.
        frame::keep_active(Some(owner))
    }
    /// The whole menu is closed, or something else has come in front of it.
    fn whole_told(&mut self, number: u128, what: Whole) {
        let whole = &mut self.menus.others.whole;
        let Some(shown) = whole.as_mut().filter(|w| w.number == number) else {
            return;
        };
        let (owner, on) = (shown.owner, shown.on.take());
        if what != Whole::Gone {
            *whole = None
        }
        frame::keep_active(None);
        let quiet = self.show == SW_SHOWNA;
        unsafe {
            if what == Whole::Gone {
                if GetForegroundWindow() != owner {
                    frame::is_left(owner)
                }
            } else if !quiet {
                let _ = SetForegroundWindow(owner);
            }
        }
        if let (Whole::Given(n), Some(on)) = (what, on) {
            if let Some(what) = DOES.get(usize::from(n)) {
                self.carry_out(owner, &on, what)
            }
        }
    }
    /// Something only the guest does, for Windows has a window for it in which
    /// others have a part.
    pub fn errand(&mut self, owner: HWND, what: Errand) {
        match what {
            Errand::Admin(path) => self.have_done(owner, Task::Admin, &[path]),
            Errand::Choose(path) => self.have_done(owner, Task::Choose, &[path]),
            Errand::Share(paths) => self.have_done(owner, Task::Share, &paths),
            Errand::Properties(paths) => self.have_done(owner, Task::Properties, &paths),
        }
    }
    /// A file that is opened by a library of another maker.
    pub fn open_in_guest(&mut self, owner: HWND, path: &Path) {
        self.have_done(owner, Task::Open, &[path.into()])
    }
    fn have_done(&mut self, owner: HWND, task: Task, paths: &[PathBuf]) {
        let Some(guest) = &self.menus.others.guest else {
            return;
        };
        if let Some(on) = Target::these(paths) {
            self.menus.others.called = true;
            let k = frame::scale(owner);
            let inside = |u: f32| (u * k) as i32;
            let at = frame::on_screen(owner, (inside(120.), inside(120.)));
            guest.errand(task, on, at)
        }
    }
    /// Another menu opens, or the window goes.
    pub fn forget_whole(&mut self, of: Option<HWND>) {
        let whole = &mut self.menus.others.whole;
        if whole.take_if(|w| of.is_none_or(|o| w.owner == o)).is_some() {
            frame::keep_active(None)
        }
    }
}
impl Asking {
    /// Nobody waits for it any more.
    pub fn is_over(&mut self, others: &Others) {
        if let (Some(guest), Some(number)) = (&others.guest, self.number.take()) {
            guest.forget(number)
        }
    }
}
