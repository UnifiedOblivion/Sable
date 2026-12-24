//! What the windows remember from one time to the next: how each folder is
//! looked at, whether the preview is on, and how big the last window was. It
//! is a file of its own, which only Files writes. What the user has chosen
//! for all of them is in another one (`files/choices.rs`).
use files::{Beside, Column, Columns, Files, Shape, Shared, View, GROUPS};
use platform_win::{
    listing::{By, Place, Sort},
    storage,
};
use serde::{Deserialize, Serialize};
use std::{io::ErrorKind, path::Path, time::Duration};

pub const FILE: &str = "files.json";

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Kept {
    /// It is there and could not be read, so it may not be written over.
    #[serde(skip)]
    pub held: bool,
    folded: bool,
    /// Whether the preview pane is on, and how wide it is.
    beside: (bool, f32),
    pub size: (f32, f32),
    pub maximized: bool,
    folders: Vec<Look>,
}
/// One folder. The names are short, because there may be hundreds.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
struct Look {
    path: String,
    by: char,
    down: bool,
    columns: Vec<(char, f32, bool)>,
    /// How large its icons are, or nought where it is shown in rows.
    #[serde(default, skip_serializing_if = "is_nought")]
    icons: u16,
    /// What its files are put together by, if by anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    group: Option<char>,
}
fn is_nought(size: &u16) -> bool {
    *size == 0
}
impl From<(&str, &View)> for Look {
    fn from((path, view): (&str, &View)) -> Self {
        let columns = view.columns.0.iter();
        Self {
            path: path.into(),
            by: letter(view.sort.by),
            down: view.sort.down,
            columns: columns.map(|c| (letter(c.by), c.width, c.on)).collect(),
            icons: view.shape.written(),
            group: view.sort.group.map(letter),
        }
    }
}
impl Default for Kept {
    fn default() -> Self {
        Self {
            held: false,
            folded: false,
            beside: (false, Beside::default().width),
            size: (1180., 760.),
            maximized: false,
            folders: vec![],
        }
    }
}
const LETTERS: [(By, char); 5] = [
    (By::Name, 'n'),
    (By::Modified, 'm'),
    (By::Kind, 'k'),
    (By::Size, 's'),
    (By::From, 'f'),
];
fn letter(by: By) -> char {
    LETTERS.iter().find(|l| l.0 == by).map_or('n', |l| l.1)
}
fn by(letter: char) -> Option<By> {
    LETTERS.iter().find(|l| l.1 == letter).map(|l| l.0)
}
impl Kept {
    pub fn read(data: &Path) -> Self {
        let file = data.join(FILE);
        let held = match storage::read(&file) {
            Ok(bytes) => match serde_json::from_slice::<Self>(&bytes) {
                Ok(kept) => return kept.sound(),
                // Nobody can read it. It is kept for whoever wants to try.
                Err(_) => storage::set_aside(&file, Duration::from_millis(400)).is_err(),
            },
            Err(e) => e.kind() != ErrorKind::NotFound,
        };
        Self {
            held,
            ..Default::default()
        }
    }
    /// Sizes nobody could have set are not taken.
    fn sound(mut self) -> Self {
        let good = |v: f32, least: f32| v.is_finite() && (least..=20_000.).contains(&v);
        if !good(self.size.0, 200.) || !good(self.size.1, 150.) {
            self.size = Self::default().size
        }
        if !good(self.beside.1, 1.) {
            self.beside.1 = Beside::default().width
        }
        self
    }
    pub fn of(files: &Files, size: (f32, f32), maximized: bool) -> Self {
        let shared = files.shared.borrow();
        Self {
            held: false,
            folded: files.folded,
            beside: (files.beside.on, files.beside.width),
            size,
            maximized,
            folders: shared.views.each().into_iter().map(Look::from).collect(),
        }
    }
    pub fn bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }
    /// What all windows share.
    pub fn share(&self, shared: &mut Shared) {
        for look in &self.folders {
            if let Some(view) = look.view() {
                shared.views.set(Path::new(&look.path), view)
            }
        }
    }
    pub fn dress(&self, files: &mut Files) {
        files.folded = self.folded;
        (files.beside.on, files.beside.width) = self.beside
    }
}
impl Look {
    fn view(&self) -> Option<View> {
        let mut columns = Columns(vec![]);
        for (letter, width, on) in &self.columns {
            let by = by(*letter)?;
            if columns.0.iter().any(|c| c.by == by) || !width.is_finite() {
                return None;
            }
            columns.0.push(Column {
                by,
                width: width.clamp(0., 480.),
                on: *on || by == By::Name,
            })
        }
        // The bin has one more than a folder: where a file was.
        let bin = Place::of(Path::new(&self.path)) == Some(Place::Bin);
        let of = if bin {
            Columns::bin()
        } else {
            Columns::default()
        };
        let has = |by| columns.0.iter().any(|c| c.by == by);
        let sort = by(self.by)?;
        let whole = columns.0.len() == of.0.len() && of.0.iter().all(|c| has(c.by));
        // A later Sable may know more ways. The rest of it still holds.
        let group = Some(self.group.and_then(by));
        (whole && has(sort)).then_some(View {
            sort: Sort {
                by: sort,
                down: self.down,
                group: group.filter(|g| GROUPS.contains(g)).flatten(),
            },
            columns,
            shape: Shape::read(self.icons),
        })
    }
}

/// Hundreds of folders are not forgotten because the file could not be read
/// once.
#[test]
fn a_file_that_cannot_be_read_is_never_written_over() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = super::stage::Scratch::new("kept");
    let file = dir.0.join(FILE);
    assert!(!Kept::read(&dir.0).held);
    std::fs::write(&file, r#"{"folded":true}"#).unwrap();
    let mut only = std::fs::OpenOptions::new();
    let holds = only.read(true).share_mode(0).open(&file).unwrap();
    assert!(Kept::read(&dir.0).held);
    drop(holds);
    assert!(Kept::read(&dir.0).folded);
    std::fs::write(&file, r#"{"folded":tr"#).unwrap();
    assert!(!Kept::read(&dir.0).held && !file.exists());
    let aside = std::fs::read(file.with_extension("damaged.json")).unwrap();
    assert_eq!(aside, br#"{"folded":tr"#)
}
#[test]
fn what_is_kept_comes_back_and_nonsense_does_not() {
    let mut shared = Shared::default();
    let mut view = View {
        sort: Sort {
            by: By::Size,
            down: true,
            group: Some(By::Kind),
        },
        ..Default::default()
    };
    view.columns.move_to(By::Size, 0);
    view.shape = Shape::Icons(128);
    shared.views.set(Path::new(r"C:\Photos"), view.clone());
    let mut thrown = View::bin();
    thrown.sort.by = By::From;
    shared.views.set(&Place::Bin.path(), thrown.clone());
    let look = |views: &files::Views| Kept {
        folded: true,
        folders: views.each().into_iter().map(Look::from).collect(),
        ..Default::default()
    };
    let bytes = look(&shared.views).bytes();
    let read: Kept = serde_json::from_slice(&bytes).unwrap();
    let mut again = Shared::default();
    read.share(&mut again);
    assert!(read.folded);
    assert_eq!(again.views.of(Path::new(r"C:\Photos\May")), view);
    assert_eq!(again.views.of(&Place::Bin.path()), thrown);
    // What an older Sable wrote says nothing of icons, and such a one reads
    // what this one writes of rows as it always was.
    let old = r#"{"folders":[{"path":"c:\\x","by":"s","down":true,"columns":
        [["n",0,true],["m",148,true],["k",176,true],["s",88,true]]}]}"#;
    let mut shared = Shared::default();
    let kept: Kept = serde_json::from_str(old).unwrap();
    kept.share(&mut shared);
    let read = shared.views.of(Path::new(r"C:\x"));
    assert_eq!((read.sort.by, read.shape), (By::Size, Shape::Details));
    let written = String::from_utf8(kept.bytes()).unwrap();
    assert!(!written.contains("icons") && !written.contains("group"));
    // A later one may group by what this one does not know.
    for by in ["z", "n"] {
        let new = old.replace(r#""down""#, &format!(r#""group":"{by}","down""#));
        let mut shared = Shared::default();
        let kept: Kept = serde_json::from_str(&new).unwrap();
        kept.share(&mut shared);
        assert_eq!(shared.views.of(Path::new(r"C:\x")), read)
    }
    // A file from another time, or one somebody wrote into.
    for bad in [
        r#"{"size":[1e99,5]}"#,
        r#"{"size":[-4,5],"later":{"a":1}}"#,
        r#"{"beside":[true,-1e30]}"#,
        r#"{"folders":[{"path":"c:\\x","by":"z","down":false,"columns":[]}]}"#,
        r#"{"folders":[{"path":"c:\\x","by":"f","down":false,"columns":
            [["n",0,true],["m",148,true],["k",176,true],["s",88,true]]}]}"#,
    ] {
        let kept = serde_json::from_str::<Kept>(bad).unwrap_or_default();
        let mut shared = Shared::default();
        kept.share(&mut shared);
        let kept = kept.sound();
        assert_eq!(kept.size, Kept::default().size, "{bad}");
        assert_eq!(kept.beside.1, Beside::default().width);
        assert_eq!(shared.views.of(Path::new(r"C:\x")), View::default())
    }
}
