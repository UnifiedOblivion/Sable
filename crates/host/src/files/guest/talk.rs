//! What Files and the guest say to each other. Each message has a length, a
//! version and the number of the question it belongs to, as in
//! [`ask`](super::super::ask).
//!
//! The guest runs other makers' code, so what comes from there is read as a
//! stranger's: nothing in it is believed to be whole, short or sensible.
use super::super::ask::{self, LIMIT};
use render::Image;
use std::{
    ffi::OsString,
    io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::Arc,
};

/// More rows than this are not taken from one program, wherever they stand.
pub const MOST: usize = 64;
/// Pages behind pages. Nobody has more.
pub const DEEP: usize = 4;
/// A name that is longer is cut.
pub const LONG: usize = 160;
/// An icon that is larger is none.
const WIDE: u32 = 64;

/// What a menu is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// These of one folder, and how many of them are folders. A drive is in
    /// none, and is named whole.
    Items {
        folder: PathBuf,
        names: Vec<OsString>,
        folders: u32,
    },
    /// The empty space of a folder.
    Space(PathBuf),
}
impl Target {
    /// One file, folder or drive.
    pub fn one(path: &Path, is_folder: bool) -> Self {
        let (folder, name) = match (path.parent(), path.file_name()) {
            (Some(folder), Some(name)) => (folder.into(), name.into()),
            _ => (PathBuf::new(), path.into()),
        };
        Self::Items {
            folder,
            names: vec![name],
            folders: is_folder.into(),
        }
    }
    #[cfg(test)]
    pub fn paths(&self) -> Vec<PathBuf> {
        match self {
            Self::Items { folder, names, .. } => names.iter().map(|n| folder.join(n)).collect(),
            Self::Space(path) => vec![path.clone()],
        }
    }
    /// The folder a program that is started stands in.
    pub fn folder(&self) -> &Path {
        match self {
            Self::Items { folder, .. } => folder,
            Self::Space(path) => path,
        }
    }
}
/// What is asked of the guest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Say {
    /// These classes are not asked and not loaded. `alone` has everybody asked
    /// one after the other, to find out who ends the process.
    Rules { left: Vec<u128>, alone: bool },
    /// What do others add to a menu for this? Icons are so many pixels wide.
    Ask(Target, u16),
    /// The programs a file can be opened with.
    With(PathBuf, u16),
    /// The menu is closed. What was held for it can go.
    Forget,
    /// This row was chosen, at this place on the displays.
    Do(u32, (i32, i32)),
    /// No window is left. Go, once nothing that was begun is still open.
    Leave,
}
/// Somebody whose code runs in the guest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Who {
    /// Its class. Nought is Windows itself.
    pub class: u128,
    pub name: String,
    /// The library, and when and how large it was written. Another one is
    /// given a new chance.
    pub file: PathBuf,
    pub stamp: (u64, u64),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Loads,
    Answers,
    /// Something that was chosen. It may have a window open for hours.
    Does,
}
/// A row that somebody adds.
#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub id: u32,
    pub name: String,
    pub icon: Option<Arc<Image>>,
    pub on: Option<bool>,
    pub off: bool,
    pub group: bool,
    pub more: Vec<Entry>,
}
#[derive(Clone, Debug)]
pub struct Program {
    pub id: u32,
    pub name: String,
    pub icon: Option<Arc<Image>>,
    pub usual: bool,
}
/// What the guest says.
#[derive(Clone, Debug)]
pub enum Hear {
    /// It hears questions now.
    Ready,
    /// These, by their number in the guest, are asked for this question. The
    /// others would have been, and are left out.
    Asks(Vec<u16>, Vec<u128>),
    Begins(u16, Step, Who),
    Ends(u16, Step),
    /// One of them has answered.
    Found(u16, Vec<Entry>),
    With(Vec<Program>),
}

/// Writes a message.
#[derive(Default)]
struct Put(Vec<u8>);
impl Put {
    fn n(&mut self, n: u32) {
        self.0.extend(n.to_le_bytes())
    }
    fn wide(&mut self, text: impl Iterator<Item = u16>) {
        let at = self.0.len();
        self.n(0);
        self.0.extend(text.flat_map(u16::to_le_bytes));
        let n = (self.0.len() - at - 4) as u32 / 2;
        self.0[at..at + 4].copy_from_slice(&n.to_le_bytes())
    }
    fn text(&mut self, text: &str) {
        self.wide(text.encode_utf16())
    }
    fn os(&mut self, text: impl AsRef<std::ffi::OsStr>) {
        self.wide(text.as_ref().encode_wide())
    }
    fn target(&mut self, on: &Target) {
        match on {
            Target::Items {
                folder,
                names,
                folders,
            } => {
                self.0.push(1);
                self.n(*folders);
                self.os(folder);
                self.n(names.len() as u32);
                names.iter().for_each(|n| self.os(n))
            }
            Target::Space(path) => {
                self.0.push(2);
                self.os(path)
            }
        }
    }
    fn icon(&mut self, icon: &Option<Arc<Image>>) {
        let fits =
            |i: &&Arc<Image>| (1..=WIDE).contains(&i.width) && (1..=WIDE).contains(&i.height);
        match icon.as_ref().filter(fits) {
            Some(i) => {
                self.0.extend([i.width as u8, i.height as u8]);
                self.0.extend(&i.pixels)
            }
            None => self.0.extend([0, 0]),
        }
    }
    fn entries(&mut self, all: &[Entry]) {
        self.n(all.len() as u32);
        for e in all {
            self.n(e.id);
            self.text(&e.name);
            self.icon(&e.icon);
            let on = e.on.map_or(0, |on| 1 | u8::from(on) << 1);
            self.0
                .push(on | u8::from(e.off) << 2 | u8::from(e.group) << 3);
            self.entries(&e.more)
        }
    }
}
/// Reads one. Nothing comes out of it once something was missing.
struct Take<'a>(&'a [u8]);
impl<'a> Take<'a> {
    fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let (now, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(now)
    }
    fn byte(&mut self) -> Option<u8> {
        self.bytes(1).map(|b| b[0])
    }
    fn n(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.bytes(4)?.try_into().ok()?))
    }
    fn short(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.bytes(2)?.try_into().ok()?))
    }
    fn long(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.bytes(8)?.try_into().ok()?))
    }
    fn class(&mut self) -> Option<u128> {
        Some(u128::from_le_bytes(self.bytes(16)?.try_into().ok()?))
    }
    /// How many follow, each of so many bytes at least. No room is made for
    /// more than can be there.
    fn count(&mut self, least: usize) -> Option<usize> {
        let n = self.n()? as usize;
        (n.checked_mul(least)? <= self.0.len()).then_some(n)
    }
    fn wide(&mut self) -> Option<Vec<u16>> {
        let n = self.count(2)?;
        let bytes = self.bytes(n * 2)?.as_chunks::<2>().0;
        Some(bytes.iter().map(|b| u16::from_le_bytes(*b)).collect())
    }
    fn os(&mut self) -> Option<OsString> {
        Some(OsString::from_wide(&self.wide()?))
    }
    fn name(&mut self) -> Option<String> {
        Some(clean(&String::from_utf16_lossy(&self.wide()?)))
    }
    fn target(&mut self) -> Option<Target> {
        match self.byte()? {
            1 => {
                let folders = self.n()?;
                let folder = self.os()?.into();
                let n = self.count(4)?;
                let names = (0..n).map(|_| self.os()).collect::<Option<_>>()?;
                Some(Target::Items {
                    folder,
                    names,
                    folders,
                })
            }
            2 => Some(Target::Space(self.os()?.into())),
            _ => None,
        }
    }
    fn icon(&mut self) -> Option<Option<Arc<Image>>> {
        let (width, height) = (u32::from(self.byte()?), u32::from(self.byte()?));
        if width == 0 && height == 0 {
            return Some(None);
        }
        if !(1..=WIDE).contains(&width) || !(1..=WIDE).contains(&height) {
            return None;
        }
        let pixels = self.bytes((width * height * 4) as usize)?.to_vec();
        Some(Some(Arc::new(Image {
            width,
            height,
            pixels,
        })))
    }
    /// `left` is how many may still come, over all pages.
    fn entries(&mut self, left: &mut usize, deep: usize) -> Option<Vec<Entry>> {
        // The number, an empty name, no icon, the marks and no more.
        let n = self.count(4 + 4 + 2 + 1 + 4)?;
        if n > *left || (n > 0 && deep == 0) {
            return None;
        }
        *left -= n;
        let one = |_| {
            let (id, name, icon, marks) = (self.n()?, self.name()?, self.icon()?, self.byte()?);
            Some(Entry {
                id,
                name,
                icon,
                on: (marks & 1 != 0).then_some(marks & 2 != 0),
                off: marks & 4 != 0,
                group: marks & 8 != 0,
                more: self.entries(left, deep.saturating_sub(1))?,
            })
        };
        (0..n).map(one).collect()
    }
}
/// A name as it can stand in one row: no line breaks, and none of the marks
/// that turn the text around them, which could make it read as another.
pub fn clean(name: &str) -> String {
    let turns = |c: &char| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let one = name.chars().filter(|c| !turns(c) && *c != '\u{feff}');
    let spaced = one.map(|c| if c.is_control() { ' ' } else { c });
    let text: String = spaced.take(LONG).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

type Read<'a> = &'a mut dyn FnMut(&mut [u8]) -> io::Result<()>;
impl Say {
    /// Nothing for one that is longer than a message may be.
    pub fn frame(&self, number: u128) -> Option<Vec<u8>> {
        let mut to = Put::default();
        match self {
            Self::Rules { left, alone } => {
                to.0.extend([1, u8::from(*alone)]);
                to.0.extend(left.iter().flat_map(|c| c.to_le_bytes()))
            }
            Self::Ask(on, px) => {
                to.0.push(2);
                to.0.extend(px.to_le_bytes());
                to.target(on)
            }
            Self::With(path, px) => {
                to.0.push(3);
                to.0.extend(px.to_le_bytes());
                to.os(path)
            }
            Self::Forget => to.0.push(4),
            Self::Do(id, (x, y)) => {
                to.0.push(5);
                to.n(*id);
                to.n(*x as u32);
                to.n(*y as u32)
            }
            Self::Leave => to.0.push(6),
        }
        whole(number, to)
    }
    fn parse(from: &[u8]) -> Option<Self> {
        let mut from = Take(from);
        let say = match from.byte()? {
            1 => {
                let alone = from.byte()? != 0;
                let n = from.0.len() / 16;
                let left = (0..n).map(|_| from.class()).collect::<Option<_>>()?;
                Self::Rules { left, alone }
            }
            2 => {
                let px = from.short()?;
                Self::Ask(from.target()?, px)
            }
            3 => {
                let px = from.short()?;
                Self::With(from.os()?.into(), px)
            }
            4 => Self::Forget,
            5 => {
                let id = from.n()?;
                Self::Do(id, (from.n()? as i32, from.n()? as i32))
            }
            6 => Self::Leave,
            _ => return None,
        };
        from.0.is_empty().then_some(say)
    }
    pub fn next(read: Read) -> io::Result<(u128, Option<Self>)> {
        ask::unframe(read, Self::parse)
    }
}
impl Step {
    const ALL: [Self; 3] = [Self::Loads, Self::Answers, Self::Does];
    fn of(n: u8) -> Option<Self> {
        Self::ALL.get(usize::from(n)).copied()
    }
}
impl Hear {
    pub fn frame(&self, number: u128) -> Option<Vec<u8>> {
        let mut to = Put::default();
        match self {
            Self::Ready => to.0.push(1),
            Self::Asks(who, left) => {
                to.0.push(2);
                to.n(who.len() as u32);
                to.0.extend(who.iter().flat_map(|w| w.to_le_bytes()));
                to.0.extend(left.iter().flat_map(|c| c.to_le_bytes()))
            }
            Self::Begins(slot, step, who) => {
                to.0.push(3);
                to.0.extend(slot.to_le_bytes());
                to.0.push(*step as u8);
                to.0.extend(who.class.to_le_bytes());
                to.text(&who.name);
                to.os(&who.file);
                to.0.extend(who.stamp.0.to_le_bytes());
                to.0.extend(who.stamp.1.to_le_bytes())
            }
            Self::Ends(slot, step) => {
                to.0.push(4);
                to.0.extend(slot.to_le_bytes());
                to.0.push(*step as u8)
            }
            Self::Found(slot, all) => {
                to.0.push(5);
                to.0.extend(slot.to_le_bytes());
                to.entries(all)
            }
            Self::With(all) => {
                to.0.push(6);
                to.n(all.len() as u32);
                for p in all {
                    to.n(p.id);
                    to.text(&p.name);
                    to.icon(&p.icon);
                    to.0.push(u8::from(p.usual))
                }
            }
        }
        whole(number, to)
    }
    fn parse(from: &[u8]) -> Option<Self> {
        let mut from = Take(from);
        let hear = match from.byte()? {
            1 => Self::Ready,
            2 => {
                let n = from.count(2)?;
                let who = (0..n).map(|_| from.short()).collect::<Option<_>>()?;
                let n = from.0.len() / 16;
                let left = (0..n).map(|_| from.class()).collect::<Option<_>>()?;
                Self::Asks(who, left)
            }
            3 => {
                let (slot, step) = (from.short()?, Step::of(from.byte()?)?);
                let who = Who {
                    class: from.class()?,
                    name: from.name()?,
                    file: from.os()?.into(),
                    stamp: (from.long()?, from.long()?),
                };
                Self::Begins(slot, step, who)
            }
            4 => Self::Ends(from.short()?, Step::of(from.byte()?)?),
            5 => {
                let slot = from.short()?;
                Self::Found(slot, from.entries(&mut { MOST }, DEEP)?)
            }
            6 => {
                // The number, an empty name, no icon and the mark.
                let n = from.count(4 + 4 + 2 + 1)?;
                let one = |_| {
                    Some(Program {
                        id: from.n()?,
                        name: from.name()?,
                        icon: from.icon()?,
                        usual: from.byte()? != 0,
                    })
                };
                Self::With((0..n.min(MOST)).map(one).collect::<Option<_>>()?)
            }
            _ => return None,
        };
        from.0.is_empty().then_some(hear)
    }
    pub fn next(read: Read) -> io::Result<(u128, Option<Self>)> {
        ask::unframe(read, Self::parse)
    }
}
fn whole(number: u128, body: Put) -> Option<Vec<u8>> {
    let all = ask::frame(number, &body.0);
    (all.len() <= LIMIT).then_some(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn there(say: &Say) -> Option<Say> {
        let bytes = say.frame(7)?;
        let mut from = &bytes[..];
        let (n, got) = Say::next(&mut |to| io::Read::read_exact(&mut from, to)).unwrap();
        assert!(n == 7 && from.is_empty());
        got
    }
    fn back(hear: &Hear) -> Option<Hear> {
        let bytes = hear.frame(8)?;
        let mut from = &bytes[..];
        let (n, got) = Hear::next(&mut |to| io::Read::read_exact(&mut from, to)).unwrap();
        assert_eq!(n, 8);
        got
    }
    fn icon(px: u32) -> Option<Arc<Image>> {
        Some(Arc::new(Image {
            width: px,
            height: px,
            pixels: vec![9; (px * px * 4) as usize],
        }))
    }
    fn said() -> Vec<Say> {
        let odd = OsString::from_wide(&[0x61, 0xd800, 0x62]);
        vec![
            Say::Rules {
                left: vec![1, u128::MAX],
                alone: true,
            },
            Say::Ask(
                Target::Items {
                    folder: r"C:\one".into(),
                    names: vec!["a b.txt".into(), odd],
                    folders: 1,
                },
                16,
            ),
            Say::Ask(Target::one(Path::new(r"D:\"), true), 32),
            Say::Ask(Target::Space(r"\\server\share".into()), 24),
            Say::With(r"C:\one\a.txt".into(), 16),
            Say::Forget,
            Say::Do(0x10002, (-7, 40)),
            Say::Leave,
        ]
    }
    fn heard() -> Vec<Hear> {
        let inner = Entry {
            id: 3,
            name: "In it".into(),
            off: true,
            ..Default::default()
        };
        let who = Who {
            class: 5,
            name: "Odd".into(),
            file: r"C:\odd.dll".into(),
            stamp: (6, 7),
        };
        vec![
            Hear::Ready,
            Hear::Asks(vec![1, 2, 700], vec![9, u128::MAX]),
            Hear::Begins(2, Step::Does, who),
            Hear::Ends(2, Step::Loads),
            Hear::Found(
                2,
                vec![Entry {
                    id: 2,
                    name: "Pack".into(),
                    icon: icon(16),
                    on: Some(true),
                    group: true,
                    more: vec![inner],
                    ..Default::default()
                }],
            ),
            Hear::With(vec![Program {
                id: 1,
                name: "Notepad".into(),
                icon: icon(20),
                usual: true,
            }]),
        ]
    }
    #[test]
    fn everything_arrives_as_it_was_said() {
        for say in said() {
            assert_eq!(there(&say).as_ref(), Some(&say))
        }
        for hear in heard() {
            let got = back(&hear).unwrap();
            assert_eq!(format!("{got:?}"), format!("{hear:?}"))
        }
        let drive = Target::one(Path::new(r"D:\"), true);
        assert_eq!(drive.paths(), [PathBuf::from(r"D:\")]);
        let file = Target::one(Path::new(r"C:\one\a.txt"), false);
        assert_eq!(file.paths(), [PathBuf::from(r"C:\one\a.txt")]);
    }
    /// Whatever stands in a message, it is read or it is not, and nothing
    /// falls over or takes the memory of the PC.
    #[test]
    fn a_broken_message_is_none() {
        let parse = |body: &[u8]| {
            let _ = (Say::parse(body), Hear::parse(body));
        };
        let frames = said().into_iter().filter_map(|s| s.frame(1));
        let frames = frames.chain(heard().into_iter().filter_map(|h| h.frame(1)));
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        for frame in frames {
            let body = &frame[22..];
            for n in 0..body.len() {
                parse(&body[..n]);
            }
            assert!(Say::parse(&[body, &[0]].concat()).is_none() || body[0] == 1);
            for _ in 0..2000 {
                let mut body = body.to_vec();
                for _ in 0..3 {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    let at = seed as usize % body.len();
                    body[at] = (seed >> 32) as u8
                }
                parse(&body)
            }
        }
        // It says that four thousand million follow.
        parse(&[5, 0, 0, 255, 255, 255, 255]);
        parse(&[2, 16, 0, 1, 255, 255, 255, 255]);
        // Pages without end, and more rows than anybody can use.
        let mut deep = Entry::default();
        for _ in 0..DEEP {
            deep = Entry {
                more: vec![deep],
                ..Default::default()
            }
        }
        assert!(back(&Hear::Found(1, vec![deep])).is_none());
        let many = vec![Entry::default(); MOST + 1];
        assert!(back(&Hear::Found(1, many)).is_none());
        // A list of files that is longer than a message is not sent at all.
        let names = vec![OsString::from("n".repeat(250)); 5000];
        let on = Target::Items {
            folder: r"C:\one".into(),
            names,
            folders: 0,
        };
        assert!(Say::Ask(on, 16).frame(1).is_none());
    }
    #[test]
    fn a_name_is_one_line_and_reads_as_it_is() {
        assert_eq!(clean(" Pack\tit\r\nnow "), "Pack it now");
        assert_eq!(clean("safe\u{202e}exe.txt"), "safeexe.txt");
        assert_eq!(clean("שיתוף"), "שיתוף");
        assert_eq!(clean(&"n".repeat(5000)).len(), LONG);
        assert_eq!(clean("\u{0}\u{7}"), "")
    }
}
