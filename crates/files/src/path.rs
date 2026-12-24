//! The one box above the files. At rest it is the path, a button for each
//! part. Written in, it takes a path, the name of a place or a folder, or,
//! behind `>`, a command, and shows below what it has understood.
use crate::{field::Did, ticket, words, Deed, Field, Files, Key, Mods, Part, Rect, Want};
use platform_win::listing::{Place, Trouble, Typed};
use std::path::{Path, PathBuf};

/// One part of the path.
#[derive(Clone, Debug, PartialEq)]
pub struct Crumb {
    pub name: String,
    pub path: PathBuf,
    pub at: Rect,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    /// A folder: what it is called, and the text that leads there.
    Folder {
        name: String,
        text: String,
    },
    Deed(Deed),
}
/// The box while it is open.
pub struct Address {
    pub pane: usize,
    pub field: Field,
    pub choices: Vec<Choice>,
    /// The suggestion Enter would take.
    pub at: Option<usize>,
    /// What is wrong with the text, with the text left as it is.
    pub trouble: Option<words::State>,
    /// It lists the folders behind a part of the path, from here on. Nothing
    /// is written then.
    pub under: Option<f32>,
    completing: u64,
    following: u64,
}
/// The list never covers more of the files than this many lines.
pub const MOST: usize = 9;

impl Files {
    /// The parts of a path. What lies in the user's own folder begins there.
    pub fn crumbs(&self, path: &Path) -> Vec<Crumb> {
        let shared = self.shared.borrow();
        let mut parts: Vec<Crumb> = vec![];
        for above in path.ancestors() {
            if above.as_os_str().is_empty() {
                break;
            }
            parts.push(Crumb {
                name: shared.name_of(above),
                path: above.into(),
                at: Rect::default(),
            });
            if shared.profile.as_deref() == Some(above) {
                break;
            }
        }
        parts.reverse();
        parts
    }
    /// A path as the box has it. A place goes by its name.
    pub fn path_text(&self, path: &Path) -> String {
        match Place::of(path) {
            Some(place) => words::place(place).into(),
            None => path.to_string_lossy().into_owned(),
        }
    }
    /// Open the box with the path in it, or with a text to begin with.
    pub fn write_path(&mut self, text: Option<&str>) {
        let here = self.path_text(self.pane().shown_path(self.now));
        let field = match text {
            Some(text) => {
                let mut field = Field::new(text.into());
                field.mark = field.caret;
                field
            }
            None => Field::new(here),
        };
        let command = text.is_some();
        self.part = Part::Bar;
        self.address = Some(Address {
            pane: self.at_pane(),
            field,
            choices: vec![],
            at: None,
            trouble: None,
            under: None,
            completing: 0,
            following: 0,
        });
        if command {
            self.suggest()
        }
    }
    /// List the folders in one part of the path, under that part.
    pub(crate) fn list_inside(&mut self, pane: usize, crumb: usize) {
        let Some(c) = self
            .layout
            .panes
            .get(pane)
            .and_then(|p| p.crumbs.get(crumb))
        else {
            return;
        };
        let (path, x) = (c.path.clone(), c.at.x);
        let ticket = ticket();
        let mut text = path.to_string_lossy().into_owned();
        if !text.ends_with('\\') {
            text.push('\\')
        }
        // What lies in a place is known already.
        let place = Place::of(&path);
        let choices = place.map_or(vec![], |p| inside(&self.shared.borrow(), p));
        if place.is_some() && choices.is_empty() {
            return;
        }
        self.address = Some(Address {
            pane,
            field: Field::default(),
            choices,
            at: None,
            trouble: None,
            under: Some(x),
            completing: ticket,
            following: 0,
        });
        if place.is_none() {
            self.want(Want::Complete {
                ticket,
                text,
                here: path,
            })
        }
    }
    pub fn leave_address(&mut self) {
        if self.address.take().is_some() && self.part == Part::Bar {
            self.part = Part::List
        }
    }
    /// Say what the text could mean.
    pub(crate) fn suggest(&mut self) {
        let here = self.pane().shown_path(self.now).to_owned();
        let Some(a) = self.address.as_mut() else {
            return;
        };
        a.trouble = None;
        a.at = None;
        a.completing = 0;
        let text = a.field.text.clone();
        if let Some(start) = text.strip_prefix('>') {
            // What is done with the bin is there where somebody can do it.
            let acts = self.shared.borrow().acts && Place::of(&here) == Some(Place::Bin);
            let found = deeds(start).into_iter().filter(|d| acts || !d.is_act());
            a.choices = found.map(Choice::Deed).collect();
            a.choices.truncate(MOST);
            a.at = (!a.choices.is_empty()).then_some(0);
            return;
        }
        a.choices = places(&self.shared.borrow(), &text);
        if !text.trim().is_empty() {
            let ticket = ticket();
            a.completing = ticket;
            self.want(Want::Complete { ticket, text, here })
        }
    }
    /// The answer to a [`Want::Complete`].
    pub fn completed(&mut self, ticket: u64, found: Vec<String>) {
        let Some(a) = self.address.as_mut().filter(|a| a.completing == ticket) else {
            return;
        };
        for text in found {
            let name = text.rsplit(['\\', '/']).next().unwrap_or(&text).to_owned();
            let choice = Choice::Folder { name, text };
            if a.choices.len() < MOST && !a.choices.contains(&choice) {
                a.choices.push(choice)
            }
        }
        if a.under.is_some() && a.choices.is_empty() {
            self.address = None
        }
    }
    pub(crate) fn take_choice(&mut self, i: usize) {
        let Some(a) = &self.address else { return };
        match a.choices.get(i).cloned() {
            Some(Choice::Deed(deed)) => {
                self.leave_address();
                self.act(deed)
            }
            Some(Choice::Folder { text, .. }) => self.follow(text),
            None => {}
        }
    }
    fn follow(&mut self, text: String) {
        let here = self.pane().path.clone();
        let ticket = ticket();
        if let Some(a) = self.address.as_mut() {
            if let Some(place) = words::place_called(&text) {
                self.tabs[self.tab].pane = a.pane;
                return self.show(&place.path(), vec![]);
            }
            a.following = ticket;
            self.want(Want::Follow { ticket, text, here })
        }
    }
    /// The answer to a [`Want::Follow`].
    pub fn followed(&mut self, ticket: u64, to: Typed) {
        let Some(a) = self.address.as_mut().filter(|a| a.following == ticket) else {
            return;
        };
        match to {
            Typed::Folder(path) => {
                self.tabs[self.tab].pane = a.pane;
                self.show(&path, vec![])
            }
            Typed::File(folder, name) => {
                self.tabs[self.tab].pane = a.pane;
                self.show(&folder, vec![name])
            }
            Typed::Program(name) => {
                let here = self.shared.borrow().base(&self.pane().path);
                self.leave_address();
                self.want(Want::Start(name, here))
            }
            Typed::Trouble(trouble) => {
                let text = a.field.text.trim();
                let name = text.trim_end_matches('\\').rsplit('\\').next();
                let name = name.filter(|n| !n.is_empty()).unwrap_or(text);
                a.trouble = Some(words::trouble(&trouble, name));
                a.choices.clear();
                a.at = None;
                if let Trouble::Gone(near) = trouble {
                    a.choices.push(Choice::Folder {
                        name: near.to_string_lossy().into_owned(),
                        text: near.to_string_lossy().into_owned(),
                    })
                }
            }
        }
    }
    /// A key while the box is open.
    pub(crate) fn address_key(&mut self, key: Key, m: Mods) -> bool {
        let Some(a) = self.address.as_mut() else {
            return false;
        };
        let n = a.choices.len();
        match key {
            Key::Escape => self.leave_address(),
            Key::Down if n > 0 => a.at = Some(a.at.map_or(0, |i| (i + 1) % n)),
            Key::Up if n > 0 => a.at = Some(a.at.map_or(n - 1, |i| (i + n - 1) % n)),
            Key::Enter => match a.at {
                Some(i) => self.take_choice(i),
                None if a.under.is_none() => {
                    let text = a.field.text.clone();
                    if text.trim().is_empty() {
                        self.leave_address()
                    } else {
                        self.follow(text)
                    }
                }
                None => {}
            },
            Key::Tab if !m.ctrl => match a.choices.get(a.at.unwrap_or(0)) {
                Some(Choice::Folder { text, .. }) if a.under.is_none() => {
                    let mut text = text.clone();
                    if !text.ends_with('\\') && words::place_called(&text).is_none() {
                        text.push('\\')
                    }
                    a.field.all();
                    a.field.write(&text);
                    self.suggest()
                }
                _ => self.leave_address(),
            },
            _ if a.under.is_some() => return false,
            _ => {
                let did = a.field.key(key, m);
                let (chosen, can) = (a.field.chosen().to_owned(), !a.field.marked().is_empty());
                match did {
                    Did::Nothing => return false,
                    Did::Moved => {}
                    Did::Changed => self.suggest(),
                    Did::Copy | Did::Cut if can => {
                        if did == Did::Cut {
                            a.field.write("");
                            self.suggest()
                        }
                        self.want(Want::Copy(chosen))
                    }
                    Did::Copy | Did::Cut => {}
                    Did::Paste => self.want(Want::Paste),
                }
            }
        }
        true
    }
}
/// Commands whose words all begin or hold what was typed.
fn deeds(start: &str) -> Vec<Deed> {
    let wanted = start.to_lowercase();
    let fits = |d: &Deed| {
        let name = words::deed(*d).0.to_lowercase();
        wanted.split_whitespace().all(|w| name.contains(w))
    };
    let mut found: Vec<Deed> = Deed::LISTED.into_iter().filter(fits).collect();
    // One that begins with it goes first.
    let first = wanted.trim();
    found.sort_by_key(|d| !words::deed(*d).0.to_lowercase().starts_with(first));
    found
}
/// The folders in a place: those that are pinned, or the drives.
fn inside(shared: &crate::Shared, place: Place) -> Vec<Choice> {
    let choice = |name: String, path: &Path| Choice::Folder {
        name,
        text: path.to_string_lossy().into_owned(),
    };
    let pins = shared.pins.iter();
    let drives = shared.drives.iter();
    match place {
        Place::Home => pins
            .map(|p| choice(shared.name_of(&p.path), &p.path))
            .collect(),
        Place::Pc => drives
            .map(|d| choice(words::drive(&d.label, d.letter), &d.root))
            .collect(),
        Place::Bin => vec![],
    }
}
/// The places, pinned folders and drives whose names begin with what was
/// typed.
fn places(shared: &crate::Shared, text: &str) -> Vec<Choice> {
    let wanted = text.trim().to_lowercase();
    if wanted.is_empty() {
        return vec![];
    }
    let places = Place::ALL.into_iter().map(|p| Choice::Folder {
        name: words::place(p).into(),
        text: words::place(p).into(),
    });
    let all = places
        .chain(inside(shared, Place::Home))
        .chain(inside(shared, Place::Pc));
    let fits = |c: &Choice| match c {
        Choice::Folder { name, .. } => name.to_lowercase().starts_with(&wanted),
        Choice::Deed(_) => false,
    };
    all.filter(fits).collect()
}
