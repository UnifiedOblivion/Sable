//! What other programs add to the menu: asked of the guest when the menu
//! opens, put into it whenever it comes, and remembered for the next one.
use super::*;
use crate::files::guest::{
    keeper::{Guest, Start, Told},
    talk::Target,
};
use model::{words, Asked, Do, Their};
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
}
/// The question an open menu has put to the guest.
#[derive(Default)]
pub struct Asking {
    number: Option<u128>,
    kind: String,
    /// Who is left out, in the order of the rows that name them.
    left: Vec<u128>,
}
fn target(on: &On) -> Option<Target> {
    match on {
        On::Files(p) => Some(Target::Items {
            folder: p.folder.clone(),
            names: p.names(),
            folders: p.folders as u32,
        }),
        On::Folder(path) => Some(Target::Space(path.clone())),
        On::Place(path) => Some(Target::one(path, true)),
        On::Tab(..) => None,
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
            _ => return false,
        }
        true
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
