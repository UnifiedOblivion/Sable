//! Where the window and its menu meet: what asks for a menu, and what a
//! window does of what was chosen in one. The same is done by the keys that
//! stand beside the rows, with no menu open.
use super::*;
use crate::{words as said, Files, Part, Spot, Want, Whole};
use std::path::Path;

impl Files {
    /// A menu for what lies under a point. False where there is none.
    pub(crate) fn ask_menu(&mut self, over: Option<Spot>, at: (f32, f32), m: Mods) {
        let on = match over {
            Some(Spot::Row(..) | Spot::Beside(..)) => self.picked(),
            Some(Spot::Group(..) | Spot::FoldGroup(..)) => self.picked(),
            Some(Spot::Blank(_)) => self.open_folder(),
            Some(spot) => self.at_spot(spot),
            None => None,
        };
        if let Some(on) = on {
            self.want(Want::Menu(Wish {
                on,
                at: Rect::new(at.0, at.1, 0., 0.),
                keys: false,
                whole: m.shift && self.can.guest,
                asks: None,
            }))
        }
    }
    /// The same for whatever the keyboard is on.
    fn ask_menu_by_keys(&mut self, asks: Option<Act>) {
        let stop = self.stop_at().filter(|_| self.part != Part::List);
        if let Some(s @ (Spot::Back | Spot::Forward | Spot::Column(..))) = stop {
            // These have a list of their own, as for the right button.
            return self.list_by_key(s);
        }
        let control = |f: &Self, spot| f.control(spot).map(|c| c.at);
        let place = stop.and_then(|s| Some((self.at_spot(s)?, control(self, s)?)));
        let cell = || {
            let pane = self.at_pane();
            let spot = Spot::Cell(pane, self.cell_on(pane)?);
            let list = self.layout.panes.get(pane)?.list;
            // One that was scrolled away is not what the eye is on.
            let at = control(self, spot).unwrap_or(list.corner());
            Some((self.at_spot(spot)?, at))
        };
        let row = || {
            let on = self.picked()?;
            let pane = self.at_pane();
            let (l, f) = (self.layout.panes.get(pane)?, self.pane().folder.as_ref()?);
            // One that was scrolled away is not what the eye is on.
            let seen = |r: &usize| l.rows.contains(r);
            let cursor = f.cursor_row().filter(seen);
            let row = cursor.or_else(|| l.rows.clone().find(|r| f.chosen.has(f.rows[*r])));
            let at = match row {
                // Beside its picture, or from the edge of its row on.
                Some(r) => {
                    let at = self.place(pane, r);
                    let tile = l.tiles.get(r - l.rows.start);
                    let x = tile.map_or(l.list.x + crate::layout::INSET, |t| t.picture.x);
                    Rect::new(x, at.y.max(l.list.y), 0., at.h)
                }
                None => l.list.corner(),
            };
            Some((on, at))
        };
        let space = || {
            let l = self.layout.panes.get(self.at_pane())?;
            Some((self.open_folder()?, l.list.corner()))
        };
        let on = place.or_else(cell).or_else(row).or_else(space);
        if let Some((on, at)) = on {
            self.want(Want::Menu(Wish {
                on,
                at,
                keys: true,
                whole: false,
                asks,
            }))
        }
    }
    /// The chosen files, or what is chosen on a page, if there is any.
    pub(crate) fn picked(&self) -> Option<On> {
        if self.has_page() {
            let pane = self.at_pane();
            return self.at_spot(Spot::Cell(pane, self.cell_on(pane)?));
        }
        let f = self.pane().folder.as_ref()?;
        let rows = f.picked();
        if rows.is_empty() {
            return None;
        }
        let picked = Picked::of(f, rows);
        Some(if f.is_bin() {
            On::Binned(picked)
        } else {
            On::Files(picked)
        })
    }
    /// The open folder, once it is there.
    fn open_folder(&self) -> Option<On> {
        let f = self.pane().folder.as_ref()?;
        Some(match f.list.is_search() {
            true => On::Found(f.path.clone()),
            false => On::Folder(f.path.clone()),
        })
    }
    fn at_spot(&self, spot: Spot) -> Option<On> {
        match spot {
            Spot::Tab(i) | Spot::CloseTab(i) => {
                let tab = self.tabs.get(i)?;
                let path = tab.panes[tab.pane].shown_path(self.now);
                Some(On::Tab(i, path.to_owned()))
            }
            Spot::Pin(_) | Spot::Place(_) | Spot::Drive(_) => self.leads_to(spot).map(On::Place),
            // The button to take a drive out is a part of the drive.
            Spot::Eject(i) => self.at_spot(Spot::Drive(i)),
            Spot::Out(pane, k) => self.at_spot(Spot::Cell(pane, k)),
            Spot::Cell(pane, k) => match self.leads_to(spot) {
                Some(folder) => Some(On::Place(folder)),
                None => Picked::one(&self.cell_at(pane, k)?.path).map(On::Files),
            },
            _ => None,
        }
    }
    /// What the chosen files can be done with, or else the open folder.
    fn here(&self) -> Option<On> {
        self.picked().or_else(|| self.open_folder())
    }
    /// The keys that open the menu, and those of its rows that no command
    /// has. A key for what nobody would carry out does nothing.
    pub(crate) fn menu_key(&mut self, key: Key, m: Mods, again: bool) -> bool {
        let shift = Mods {
            shift: true,
            ..Default::default()
        };
        if key == Key::Menu || (key == Key::F(10) && m == shift) {
            if !again {
                self.ask_menu_by_keys(None)
            }
            return true;
        }
        if self.part != Part::List || again {
            return false;
        }
        let Some(keys) = words::keys_of(key, m) else {
            return false;
        };
        let what = if keys == words::PROPERTIES_KEYS {
            Do::Properties
        } else {
            const ALL: [Act; 7] = [
                Act::Cut,
                Act::Copy,
                Act::Paste,
                Act::Rename,
                Act::Recycle,
                Act::Delete,
                Act::NewFolder,
            ];
            match ALL.into_iter().find(|a| words::act_keys(*a) == keys) {
                Some(act) => Do::Act(act),
                None => return false,
            }
        };
        let into = matches!(what, Do::Act(Act::Paste | Act::NewFolder));
        if into && self.can.change && self.takes_nothing() {
            return true;
        }
        let on = match &what {
            Do::Act(Act::Paste | Act::NewFolder) => self.open_folder(),
            Do::Act(_) => self.picked(),
            _ => self.here(),
        };
        // In the bin and among the places there is less to be done.
        let stands = |on: &On| rows::own(self, on).iter().any(|r| r.what == what);
        if let Some(on) = on.filter(stands) {
            if what == Do::Act(Act::Delete) {
                // For good only after a question, and that is in the menu.
                self.ask_menu_by_keys(Some(Act::Delete))
            } else {
                self.carry_out(&on, &what);
            }
        }
        true
    }
    pub(super) fn can_reopen(&self) -> bool {
        !self.shut.is_empty()
    }
    /// The files of a menu are the ones that are chosen, or it is for none.
    fn is_chosen(&self, on: &On) -> bool {
        let (On::Files(p) | On::Binned(p)) = on else {
            return true;
        };
        let (mut now, mut then) = (self.chosen_paths(), p.paths());
        now.sort();
        then.sort();
        now == then
    }
    fn chosen_paths(&self) -> Vec<PathBuf> {
        let Some(f) = self.pane().folder.as_ref() else {
            return vec![];
        };
        f.picked().into_iter().map(|i| f.path_of(i)).collect()
    }
    /// Do what was chosen in a menu for `on`. False for what only the menu's
    /// owner can: it knows the programs that were asked.
    pub fn carry_out(&mut self, on: &On, what: &Do) -> bool {
        let path = on.folder().clone();
        // These are done with what is chosen now. Where that is not what the
        // menu was opened for, its files have gone, and no other takes their
        // place.
        let by_choice = matches!(what, Do::Open | Do::Deed(_) | Do::Act(Act::Rename));
        if by_choice && !self.has_page() && !self.is_chosen(on) {
            let now = self.chosen_paths();
            if let Some(gone) = on.paths().iter().find(|p| !now.contains(p)) {
                let name = gone.file_name().unwrap_or(gone.as_os_str());
                self.note = Some(said::not_opened(&name.to_string_lossy(), 2))
            }
            return true;
        }
        match what {
            Do::Open => match on {
                On::Files(p) if self.has_page() => self.want(Want::Open(p.paths())),
                On::Files(_) | On::Binned(_) => self.open_chosen(false),
                _ => self.show(&path, vec![]),
            },
            Do::OpenTab => self.open_tab(&one(on), true),
            Do::OpenWindow => {
                let to = Whole::New(Some(one(on)));
                self.want(Want::Window(to))
            }
            Do::Deed(deed) => self.act(*deed),
            Do::CloseTab => self.close_tab(tab(on)),
            Do::CloseOthers => {
                self.choose_tab(tab(on));
                for i in (0..self.tabs.len()).rev().filter(|i| *i != tab(on)) {
                    self.close_tab(i)
                }
            }
            Do::CloseRight => {
                for i in (tab(on) + 1..self.tabs.len()).rev() {
                    self.close_tab(i)
                }
            }
            Do::TabWindow => {
                if let Some(tab) = self.take_tab(tab(on)) {
                    // As if it had been pulled out and let go a little lower.
                    let to = Whole::Out(Box::new(tab), 120., 80.);
                    self.want(Want::Window(to))
                }
            }
            Do::Act(Act::Paste | Act::NewFolder) if matches!(on, On::Found(_)) => {
                self.takes_nothing();
            }
            Do::Act(act) => {
                let change = match act {
                    Act::Cut => Change::Cut(on.paths()),
                    Act::Copy => Change::Copy(on.paths()),
                    Act::Paste => Change::Paste(one(on)),
                    // The new names are written first, and here.
                    Act::Rename => {
                        self.rename();
                        return true;
                    }
                    Act::Recycle => Change::Recycle(on.paths()),
                    Act::Delete => Change::Delete(on.paths()),
                    Act::NewFolder => Change::NewFolder(path),
                    Act::Restore => match on {
                        On::Binned(p) => Change::Restore(p.binned()),
                        _ => return true,
                    },
                    Act::EmptyBin => Change::EmptyBin,
                };
                self.want(Want::Change(change))
            }
            Do::Drop(verb) => self.want(Want::Drop(*verb)),
            Do::CopyPath => {
                let quoted = |p: &PathBuf| format!("\"{}\"", p.display());
                let all: Vec<String> = on.paths().iter().map(quoted).collect();
                self.want(Want::Copy(all.join("\r\n")));
                self.note = Some(said::copied(all.len()))
            }
            Do::Terminal => self.want(Want::Start("wt", one(on))),
            Do::Admin => self.want(Want::Errand(Errand::Admin(one(on)))),
            Do::Choose => self.want(Want::Errand(Errand::Choose(one(on)))),
            Do::Share => self.want(Want::Errand(Errand::Share(on.paths()))),
            Do::Properties => self.want(Want::Errand(Errand::Properties(on.paths()))),
            Do::With(_) | Do::Whole | Do::Theirs(_) | Do::Again(_) => return false,
            Do::Page(_) | Do::Back | Do::Leave | Do::Nothing => {}
        }
        true
    }
}
/// Whether there is somebody who does it.
pub fn is_able(can: Can, what: &Do) -> bool {
    match what {
        Do::Act(Act::Copy) => can.copy,
        Do::Act(Act::Rename) => can.rename,
        Do::Act(Act::Paste) => can.change && can.paste,
        Do::Act(Act::Restore | Act::EmptyBin) => can.bin,
        Do::Act(_) => can.change,
        Do::Admin | Do::Choose | Do::Share | Do::Properties => can.guest,
        _ => true,
    }
}
/// The one file or folder a row is about.
fn one(on: &On) -> PathBuf {
    match on {
        On::Files(p) | On::Binned(p) => p.paths().swap_remove(0),
        _ => Path::to_owned(on.folder()),
    }
}
fn tab(on: &On) -> usize {
    match on {
        On::Tab(i, _) => *i,
        _ => 0,
    }
}
impl Rect {
    /// Its upper left corner, a little way in.
    fn corner(&self) -> Self {
        Self::new(self.x + 24., self.y + 12., 0., 0.)
    }
}
