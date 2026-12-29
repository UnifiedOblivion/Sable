//! What a person has chosen for all windows of Files, in Settings or by a key.
//! How it is written down is told here too, one value by its name, so that
//! Settings, the file and the window can never mean different things.
use crate::{names, Row, Shape, GROUPS};
use platform_win::listing::{By, Listing, Place, FOLDER, HIDDEN, SYSTEM};
use std::borrow::Cow;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choices {
    /// What a window opens with when nobody names a folder.
    pub start: Place,
    /// A folder from outside comes into the window in use, as a tab.
    pub tabs: bool,
    /// Open the last window's folders again when no folder was named.
    pub restore: bool,
    /// While folders open in Sable, the process of the windows stays.
    pub ready: bool,
    pub row: Row,
    /// How a folder looks that has no view of its own.
    pub shape: Shape,
    pub group: Option<By>,
    pub hidden: bool,
    /// The files of Windows itself, among the hidden ones.
    pub system: bool,
    /// Names are shown with their ending.
    pub endings: bool,
    /// Folders, drives and places look as in Windows.
    pub windows_icons: bool,
    /// Files are shown as pictures of what is in them.
    pub pictures: bool,
    /// Files on other PCs are looked into as well.
    pub network: bool,
}
impl Default for Choices {
    fn default() -> Self {
        Self {
            start: Place::Home,
            tabs: false,
            restore: false,
            ready: true,
            row: Row::Middle,
            shape: Shape::Details,
            group: None,
            hidden: false,
            system: false,
            endings: true,
            windows_icons: false,
            pictures: true,
            network: true,
        }
    }
}
/// One value, as it is written down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value<'a> {
    On(bool),
    Word(&'a str),
}
const STARTS: [(&str, Place); 2] = [("home", Place::Home), ("this_pc", Place::Pc)];
const ROWS: [(&str, Row); 3] = [
    ("low", Row::Low),
    ("middle", Row::Middle),
    ("high", Row::High),
];
/// The sizes that have a name. A folder of its own may have others.
const SHAPES: [(&str, Shape); 4] = [
    ("details", Shape::Details),
    ("small", Shape::Icons(48)),
    ("medium", Shape::Icons(96)),
    ("large", Shape::Icons(192)),
];
/// In the order of [`GROUPS`].
const GROUPED: [&str; 4] = ["none", "type", "date", "size"];

fn word<T: PartialEq>(all: &[(&'static str, T)], is: &T) -> &'static str {
    all.iter().find(|a| a.1 == *is).map_or(all[0].0, |a| a.0)
}
fn meant<T: Copy>(all: &[(&str, T)], text: &str) -> Option<T> {
    all.iter().find(|a| a.0 == text).map(|a| a.1)
}
impl Choices {
    /// Every value by its name.
    pub fn each(&self) -> [(&'static str, Value<'static>); 13] {
        use Value::*;
        let group = GROUPS.iter().position(|g| *g == self.group).unwrap_or(0);
        [
            ("start", Word(word(&STARTS, &self.start))),
            ("tabs", On(self.tabs)),
            ("restore", On(self.restore)),
            ("ready", On(self.ready)),
            ("rows", Word(word(&ROWS, &self.row))),
            ("view", Word(word(&SHAPES, &self.shape))),
            ("group", Word(GROUPED[group])),
            ("hidden", On(self.hidden)),
            ("system", On(self.system)),
            ("endings", On(self.endings)),
            ("windows_icons", On(self.windows_icons)),
            ("pictures", On(self.pictures)),
            ("network", On(self.network)),
        ]
    }
    /// Take one value. False for a name or a word that is not known here: a
    /// newer Sable may have written it, and it means nothing then.
    pub fn take(&mut self, name: &str, value: Value) -> bool {
        use Value::*;
        let switch = match name {
            "tabs" => &mut self.tabs,
            "restore" => &mut self.restore,
            "ready" => &mut self.ready,
            "hidden" => &mut self.hidden,
            "system" => &mut self.system,
            "endings" => &mut self.endings,
            "windows_icons" => &mut self.windows_icons,
            "pictures" => &mut self.pictures,
            "network" => &mut self.network,
            _ => {
                let Word(text) = value else { return false };
                return self.take_word(name, text).is_some();
            }
        };
        let On(on) = value else { return false };
        *switch = on;
        true
    }
    fn take_word(&mut self, name: &str, text: &str) -> Option<()> {
        match name {
            "start" => self.start = meant(&STARTS, text)?,
            "rows" => self.row = meant(&ROWS, text)?,
            "view" => self.shape = meant(&SHAPES, text)?,
            "group" => self.group = GROUPS[GROUPED.iter().position(|g| *g == text)?],
            _ => return None,
        }
        Some(())
    }
    /// What stands in a list for a file: its name, or that without the ending
    /// for those who want none. `given` is one it got since the list was read.
    pub fn title<'a>(&self, list: &'a Listing, entry: u32, given: Option<&'a str>) -> Cow<'a, str> {
        let i = entry as usize;
        let name = given.map_or_else(|| list.shown(i), Cow::Borrowed);
        match given {
            _ if list.is(i, FOLDER) => name,
            Some(_) => self.title_of(name, false),
            None => self.without(name, list.extension(list.kind(i))),
        }
    }
    /// The same for a file that stands in no list.
    pub fn title_of<'a>(&self, name: Cow<'a, str>, folder: bool) -> Cow<'a, str> {
        if folder {
            return name;
        }
        let ending = &name[names::ending_at(&name, false)..];
        let ending = ending.trim_start_matches('.').to_lowercase();
        self.without(name, &ending)
    }
    /// The ending of a shortcut is shown to nobody, whatever was chosen.
    fn without<'a>(&self, name: Cow<'a, str>, ending: &str) -> Cow<'a, str> {
        match self.endings && ending != LINK {
            true => name,
            false => without_ending(name, ending),
        }
    }
    /// Which files of a folder are shown.
    pub fn seen(&self) -> Seen {
        match (self.hidden, self.system) {
            (false, _) => Seen::Plain,
            (_, false) => Seen::Hidden,
            _ => Seen::All,
        }
    }
}

/// Which files of a folder are shown, by what Windows has marked them as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Seen {
    /// None that are hidden.
    #[default]
    Plain,
    /// The hidden ones too, but not those that belong to Windows.
    Hidden,
    All,
}
impl Seen {
    pub(crate) fn takes(self, list: &Listing, i: usize) -> bool {
        self.shows(|mark| list.is(i, mark))
    }
    /// The same for a file with these marks, in a list or not.
    pub fn shows(self, is: impl Fn(u8) -> bool) -> bool {
        match self {
            Self::All => true,
            _ if !is(HIDDEN) => true,
            Self::Plain => false,
            Self::Hidden => !is(SYSTEM),
        }
    }
}

/// Files that do something when they are opened, or lead to one that does. A
/// name that hid this could pass for a letter or a picture.
const DO: [&str; 27] = [
    "exe", "com", "bat", "cmd", "scr", "pif", "msi", "msix", "appx", "ps1", "vbs", "vbe", "js",
    "jse", "wsf", "wsh", "hta", "cpl", "msc", "reg", "inf", "jar", "url", "scf", "chm", "iso",
    "dll",
];
/// A shortcut. It leads to a file, and has an arrow that says so.
pub(crate) const LINK: &str = "lnk";
/// A name without its ending, for whoever wants none. It stays where it says
/// something the person has to know: that a file does something, or that the
/// name without it would show another ending.
fn without_ending<'a>(name: Cow<'a, str>, ending: &str) -> Cow<'a, str> {
    let Some(dot) = name.rfind('.').filter(|at| *at > 0) else {
        return name;
    };
    let stem = &name[..dot];
    // Figures behind a dot are a version or a part, and no type.
    let is_type = |e: &str| e.contains(|c: char| c.is_alphabetic());
    let short = |e: &str| e.len() <= 5 && e.bytes().all(|b| b.is_ascii_alphanumeric());
    let another = stem.rsplit_once('.');
    let another = another.is_some_and(|e| is_type(e.1) && short(e.1));
    let stays = DO.contains(&ending) || another && ending != LINK;
    if !is_type(ending) || stays || stem.trim().is_empty() {
        return name;
    }
    match name {
        Cow::Borrowed(name) => Cow::Borrowed(&name[..dot]),
        Cow::Owned(mut name) => {
            name.truncate(dot);
            Cow::Owned(name)
        }
    }
}

#[test]
fn every_value_comes_back_as_it_was_written() {
    let odd = Choices {
        start: Place::Pc,
        tabs: true,
        restore: true,
        ready: false,
        row: Row::High,
        shape: Shape::Icons(192),
        group: Some(By::Size),
        hidden: true,
        system: true,
        endings: false,
        windows_icons: true,
        pictures: false,
        network: false,
    };
    let mut read = Choices::default();
    for (name, value) in odd.each() {
        assert!(read.take(name, value), "{name}")
    }
    assert_eq!(read, odd);
    // Every value differs from what is so for everybody, or this shows little.
    let plain = Choices::default().each();
    assert!(plain.iter().zip(odd.each()).all(|(a, b)| a.1 != b.1));
    for (name, value) in [
        ("rows", Value::Word("gigantic")),
        ("rows", Value::On(true)),
        ("hidden", Value::Word("true")),
        ("restore", Value::Word("true")),
        ("of a newer one", Value::On(true)),
    ] {
        assert!(!read.take(name, value), "{name}")
    }
    assert_eq!(read, odd)
}
#[test]
fn an_ending_is_left_out_only_where_nothing_is_lost() {
    for (name, ending, shown) in [
        ("letter.docx", "docx", "letter"),
        ("Übersicht 日本語.TXT", "txt", "Übersicht 日本語"),
        ("v1.2 notes.txt", "txt", "v1.2 notes"),
        ("v1.2", "2", "v1.2"),
        ("report 1.5.pdf", "pdf", "report 1.5"),
        // It does something, or says that it is something else.
        ("letter.exe", "exe", "letter.exe"),
        // Everybody knows a shortcut by its arrow.
        ("letter.lnk", "lnk", "letter"),
        ("photo.jpg.lnk", "lnk", "photo.jpg"),
        (".lnk", "lnk", ".lnk"),
        ("photo.jpg.txt", "txt", "photo.jpg.txt"),
        ("all.tar.gz", "gz", "all.tar.gz"),
        (".gitignore", "", ".gitignore"),
        ("LICENSE", "", "LICENSE"),
        (" .txt", "txt", " .txt"),
    ] {
        assert_eq!(without_ending(Cow::Borrowed(name), ending), shown);
        assert_eq!(without_ending(Cow::Owned(name.into()), ending), shown)
    }
}
