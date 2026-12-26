//! A file in a grid: its picture, and below it its name in one line or two.
use crate::{
    grid::{ABOVE, BETWEEN, LINE},
    Folder, Grid, Rect,
};
use platform_win::listing::FOLDER;
use render::{Cut, Line, Renderer};
use std::borrow::Cow;

#[derive(Clone, Copy, Debug, Default)]
pub struct Tile {
    /// What lights up when the pointer is on it.
    pub at: Rect,
    pub picture: Rect,
    pub words: Rect,
    /// Where the second line of the name begins, in bytes, and how wide each
    /// of the two is.
    pub split: usize,
    pub wide: [f32; 2],
    /// How wide the folder is written in which it was found, in a line of its
    /// own under the name. Nought where there is none.
    pub way: f32,
}
/// The size of the letters below a picture.
const SIZE: f32 = 12.;
/// What a file is, where its name hides that.
const TAG: f32 = 11.;

/// The marks that turn text round or hide in it.
fn turns(c: char) -> bool {
    matches!(c, '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'
        | '\u{2066}'..='\u{2069}' | '\u{feff}' | '\u{61c}')
}
/// Whether a name holds such marks, for whoever only hears it.
pub fn has_hidden_signs(name: &str) -> bool {
    name.contains(turns)
}
/// A name without such marks, so its letters stand in the order they are in.
/// It is a new one only where there were any.
pub fn told(name: Cow<str>) -> (Cow<str>, bool) {
    if !name.contains(turns) {
        return (name, false);
    }
    let plain: String = name.chars().filter(|c| !turns(*c)).collect();
    (plain.into(), true)
}
/// The ending a file goes by, to be shown beside a name that hides it.
pub(crate) fn tag(f: &Folder, entry: u32) -> Option<String> {
    let e = entry as usize;
    let ending = f.list.extension(f.list.kind(e));
    let has = !ending.is_empty() && !f.list.is(e, FOLDER);
    has.then(|| format!(".{ending}"))
}
/// A line of a name, with its middle left out where it is too long, so that
/// the ending stays in sight.
pub(crate) fn line(text: &str, w: f32) -> Line<'_> {
    Line {
        text,
        x: 0.,
        y: 0.,
        w,
        size: SIZE,
        weight: 0,
        ink: 0,
        cut: Cut::Middle,
        right: false,
    }
}
pub(crate) fn tag_line(text: &str) -> Line<'_> {
    Line {
        size: TAG,
        weight: 1,
        ..line(text, 200.)
    }
}
/// The folder a file was found in. Both ends of the way say something.
pub(crate) fn way_line(text: &str, w: f32) -> Line<'_> {
    Line {
        size: TAG,
        ..line(text, w)
    }
}
/// Where a name goes on in a second line, in bytes: behind a word, before an
/// ending, or else where the first line is full.
fn split(r: &Renderer, name: &str, w: f32) -> usize {
    let fits = r.fitting(&line(name, w));
    let (head, rest) = name.split_at(fits);
    if rest.is_empty() || rest.starts_with([' ', '.']) {
        return fits;
    }
    let ends = head.char_indices().rev().find_map(|(i, c)| match c {
        ' ' | '-' | '_' | ',' | '+' | '&' => Some(i + 1),
        '.' | '(' | '[' => Some(i),
        _ => None,
    });
    // One short word would leave the second line with all the rest.
    let ends = ends.filter(|at| *at * 5 >= fits * 2);
    let first = name.chars().next().map_or(0, char::len_utf8);
    ends.unwrap_or(fits).max(first)
}
impl Tile {
    pub(crate) fn of(f: &Folder, row: usize, g: &Grid, list: Rect, r: &Renderer) -> Self {
        let (x, y) = f.place(g, row);
        let half = g.gap / 2.;
        let at = Rect::new(
            list.x + x + half,
            list.y + (y - f.top) as f32 + half,
            g.wide - g.gap,
            g.high - g.gap,
        );
        let (left, top) = (at.x + (at.w - g.size) / 2., at.y + ABOVE - half);
        let picture = Rect::new(left, top, g.size, g.size);
        let entry = f.rows[row];
        let (name, hides) = told(f.title(entry));
        let room = Self::room(at);
        let tag = hides.then(|| tag(f, entry)).flatten();
        // What the file is has the second line for itself.
        let split = match tag {
            Some(_) => name.len(),
            None => split(r, &name, room),
        };
        let wide = |text: &str| match text {
            "" => 0.,
            text => r.width_of(&line(text, room)),
        };
        let mut wide = Self::lines(&name, split).map(wide);
        if let Some(tag) = tag {
            wide[1] = r.width_of(&tag_line(&tag)) + 12.
        }
        let way = f.found_in(entry);
        let way = way.map_or(0., |way| r.width_of(&way_line(&way, room)));
        let w = wide[0].max(wide[1]).max(way);
        let lines = 1. + f32::from(wide[1] > 0.) + f32::from(way > 0.);
        let high = lines * LINE;
        Self {
            at,
            picture,
            words: Rect::new(at.x + (at.w - w) / 2., picture.foot() + BETWEEN, w, high),
            split,
            wide,
            way,
        }
    }
    /// Where the line with its folder begins, and the middle of its height.
    pub(crate) fn way_at(&self) -> (f32, f32) {
        let line = if self.wide[1] > 0. { 2.5 } else { 1.5 };
        let x = self.at.x + (self.at.w - self.way) / 2.;
        (x, self.words.y + line * LINE)
    }
    /// How wide a name may be in a place.
    pub(crate) fn room(at: Rect) -> f32 {
        at.w - 12.
    }
    /// A name in its two lines.
    pub(crate) fn lines(name: &str, split: usize) -> [&str; 2] {
        [name[..split].trim_end(), name[split..].trim_start()]
    }
    /// Where a line of the name begins, and the middle of its height.
    pub(crate) fn line_at(&self, i: usize) -> (f32, f32) {
        let x = self.at.x + (self.at.w - self.wide[i]) / 2.;
        (x, self.words.y + (i as f32 + 0.5) * LINE)
    }
}

#[test]
fn a_name_goes_on_behind_a_word_or_before_its_ending() {
    let (r, _) = render::headless(8, 8).unwrap();
    let lines = |name: &str, w: f32| {
        let at = split(&r, name, w);
        Tile::lines(name, at).map(str::to_owned)
    };
    assert_eq!(lines("photo.png", 100.), ["photo.png", ""]);
    assert_eq!(
        lines("Report of the year.docx", 80.),
        ["Report of the", "year.docx"]
    );
    assert_eq!(
        lines("holiday-pictures.jpg", 80.),
        ["holiday-", "pictures.jpg"]
    );
    // An ending is never cut from its dot.
    assert_eq!(
        lines("a_long_one_here.jpeg", 92.),
        ["a_long_one_here", ".jpeg"]
    );
    // Without a word to end with it is as full as it can be.
    let [first, second] = lines("abcdefghijklmnopqrstuvwxyz.txt", 80.);
    assert!(
        first.len() > 9 && second.ends_with("xyz.txt"),
        "{first} {second}"
    );
    let [first, second] = lines("とても長い名前のファイルです.png", 80.);
    assert!(
        first.chars().count() > 5 && second.ends_with(".png"),
        "{first}"
    );
    assert_eq!(lines("x", 1.), ["x", ""]);
    // The marks that turn a name round are not in what is told of it.
    let (name, hides) = told("cute\u{202e}gpj.exe".into());
    assert!(name == "cutegpj.exe" && hides);
    assert!(!told("cute.jpg".into()).1)
}
