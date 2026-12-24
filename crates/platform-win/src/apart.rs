//! The drives that Sable leaves alone in everything it does. None of them is
//! listed, read, searched, asked for its space or its bin, or written to.
//! Every rule about a path asks here, and nothing else knows a letter.
//!
//! The list is a file of its own in Sable's folder, with a copy beside it. The
//! user makes it in Settings. A drive in it goes by the number Windows has
//! given it, so it is left alone under any letter. One of which only the
//! letter is known goes by that. Neither way asks the drive itself.
//!
//! Up to 0.8 there was no list, and `D:` was left out on every PC. So a
//! profile from then begins with `D:` in it, and a new one with nothing. A
//! list that cannot be read counts as `D:` and all that it named last.
//!
//! Each process reads the list as it starts, and again when it has changed.
use super::*;
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf, Prefix},
    sync::{
        atomic::{AtomicU32, AtomicU64, Ordering::*},
        Mutex, MutexGuard,
    },
    time::Duration,
};
use windows::{
    core::HSTRING,
    Win32::{
        Storage::FileSystem::{GetLogicalDrives, GetVolumeNameForVolumeMountPointW},
        System::SystemInformation::GetTickCount64,
    },
};

/// `D:`, the drive that Sable up to 0.8 left alone.
const OLD: char = 'D';
/// Left alone on every PC, whatever the list says.
///
/// This is the old rule, and it waits for the owner's word. With a nought here
/// in a release the list alone counts, for all of Sable. A test build keeps
/// it: no test goes near `D:` on the PC where this is built. What else says
/// `D:` has to change with it: `PRODUCT.md`, `docs/performance.md`, and the
/// message in `main.rs` about a profile that does not open. The engine's guard
/// knows drives by their numbers only, so it has to ask [`holds`] as well.
const ALWAYS: u32 = bit(OLD);

const FILE: &str = "left-alone.json";
const COPY: &str = "left-alone.backup.json";
/// So often a process looks whether another one has changed the list, and only
/// while it asks about paths at all. In milliseconds.
const SOON: u64 = 1000;
/// No drive goes by its number, so it is all the same which letters there are.
const ANY: u32 = u32::MAX;

const fn bit(letter: char) -> u32 {
    let i = (letter as u32).wrapping_sub('A' as u32);
    if i < 26 {
        1 << i
    } else {
        0
    }
}
fn letters(mask: u32) -> impl Iterator<Item = char> {
    ('A'..='Z').filter(move |l| mask & bit(*l) != 0)
}
fn there() -> u32 {
    unsafe { GetLogicalDrives() }
}

type Names = serde_json::Map<String, serde_json::Value>;
/// One drive in the list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// The two numbers of [`crate::listing::numbers`], as text. Empty where
    /// only the letter is known.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// The one it had when it was put into the list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter: Option<char>,
    /// What it was called then. One that is not there can be told from the
    /// others by it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// What a newer Sable has written there.
    #[serde(flatten)]
    more: Names,
}
impl Entry {
    pub fn new(id: String, letter: Option<char>, name: String) -> Self {
        Self {
            id,
            letter,
            name,
            more: Names::new(),
        }
    }
    fn only(letter: char) -> Self {
        Self::new(String::new(), Some(letter), String::new())
    }
    pub fn numbers(&self) -> Option<(u128, u64)> {
        meant(&self.id)
    }
    /// What it goes by in the list: its numbers, or its letter as `D:`.
    pub fn key(&self) -> String {
        match (self.id.as_str(), self.letter) {
            ("", Some(letter)) => format!("{letter}:"),
            (id, _) => id.into(),
        }
    }
    /// The number that Windows has given it. A share has none.
    fn given(&self) -> Option<u128> {
        self.numbers().map(|n| n.0).filter(|n| *n != 0)
    }
    fn bit(&self) -> u32 {
        self.letter.map_or(0, |l| bit(l.to_ascii_uppercase()))
    }
    /// The letter this drive has now, if it is there.
    pub fn at(&self) -> Option<char> {
        let Some(number) = self.given() else {
            return letters(self.bit() & there()).next();
        };
        let unasked = by_letter(&rule().list.drives, ALWAYS);
        letters(there() & !unasked).find(|l| given_to(*l) == Some(number))
    }
}
/// The numbers of a drive as the list and the page in Settings write them.
pub fn written((guid, serial): (u128, u64)) -> String {
    format!("{guid:032x}-{serial:016x}")
}
pub fn meant(text: &str) -> Option<(u128, u64)> {
    let (guid, serial) = text.split_once('-')?;
    let guid = u128::from_str_radix(guid, 16).ok()?;
    let serial = u64::from_str_radix(serial, 16).ok()?;
    Some((guid, serial)).filter(|n| *n != (0, 0))
}

#[derive(Clone, Debug, PartialEq)]
pub struct List {
    pub drives: Vec<Entry>,
    /// False where it could not be read. Then `D:` is in it, and what its
    /// copy still names.
    pub known: bool,
}
#[derive(Default, Serialize, Deserialize)]
struct Whole {
    drives: Vec<Entry>,
    #[serde(flatten)]
    more: Names,
}
/// How a file is read: at once, or with patience where somebody holds it.
type Open = fn(&Path) -> io::Result<Vec<u8>>;
/// One of the two files. None where there is none, and an error of its own
/// kind where what is in it is no list.
fn whole(path: &Path, open: Open) -> io::Result<Option<Whole>> {
    match open(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| io::ErrorKind::InvalidData.into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
fn is_damaged(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::InvalidData
}
/// Whether this folder holds the settings of a Sable that had no list yet.
/// One that cannot be looked at may.
fn is_older(data: &Path) -> bool {
    let old = data.with_file_name("ObsidianShell");
    let state = |dir: &Path, name: &str| dir.join(name).try_exists().unwrap_or(true);
    state(data, "state.json") || state(data, "state.backup.json") || state(&old, "state.json")
}
/// The list as it is on the disk. An error only while the file cannot be
/// opened, which another program may be the reason for.
fn read(data: &Path, open: Open) -> io::Result<List> {
    let known = |drives| {
        Ok(List {
            drives,
            known: true,
        })
    };
    match whole(&data.join(FILE), open) {
        Ok(Some(list)) => known(list.drives),
        Ok(None) => match whole(&data.join(COPY), open) {
            Ok(None) if is_older(data) => known(vec![Entry::only(OLD)]),
            Ok(None) => known(vec![]),
            _ => Ok(last_in(data, open)),
        },
        Err(e) if is_damaged(&e) => Ok(last_in(data, open)),
        Err(e) => Err(e),
    }
}
/// What counts where the list cannot be read.
fn last_in(data: &Path, open: Open) -> List {
    let copy = whole(&data.join(COPY), open).ok().flatten();
    let mut drives = copy.unwrap_or_default().drives;
    if !drives.iter().any(|d| d.key() == Entry::only(OLD).key()) {
        drives.insert(0, Entry::only(OLD))
    }
    List {
        drives,
        known: false,
    }
}
/// When the file was written, and how long it is. None where there is none.
type Stamp = Option<(u64, u64)>;
fn stamp(data: &Path) -> Stamp {
    let found = fs::metadata(data.join(FILE)).ok()?;
    Some((found.last_write_time(), found.len()))
}
/// What is left alone by its letter, and so not even looked up.
fn by_letter(list: &[Entry], always: u32) -> u32 {
    let each = list.iter().filter(|d| d.given().is_none());
    each.fold(always, |all, d| all | d.bit())
}
/// The letters to leave alone. `own` is where Sable's folder is: the list is
/// on it, so that one cannot be meant.
fn mask(
    list: &[Entry],
    (always, own): (u32, u32),
    there: u32,
    given_to: impl Fn(char) -> Option<u128>,
) -> u32 {
    let mut mask = by_letter(list, always);
    let numbers: Vec<&Entry> = list.iter().filter(|d| d.given().is_some()).collect();
    if !numbers.is_empty() {
        for letter in letters(there & !mask) {
            let number = given_to(letter);
            // One that does not say which it is may be the one that was there.
            let is = |d: &&Entry| match number {
                Some(_) => d.given() == number,
                None => d.bit() == bit(letter),
            };
            if numbers.iter().any(is) {
                mask |= bit(letter)
            }
        }
    }
    (mask & !own) | always
}
/// The number Windows has given to the drive with this letter. Windows keeps
/// it itself, and the drive is not asked.
fn given_to(letter: char) -> Option<u128> {
    let (root, mut name) = (HSTRING::from(format!(r"{letter}:\")), [0u16; 64]);
    unsafe { GetVolumeNameForVolumeMountPointW(&root, &mut name) }.ok()?;
    number_in(&String::from_utf16_lossy(&name))
}
/// The number in `\\?\Volume{…}\`.
pub(crate) fn number_in(name: &str) -> Option<u128> {
    let number = name.split_once('{')?.1.split_once('}')?.0.replace('-', "");
    u128::from_str_radix(&number, 16).ok()
}

/// What this process goes by.
struct Rule {
    /// Sable's folder. None before [`begin`].
    data: Option<PathBuf>,
    list: List,
    /// Of the file that was read. None where it has to be read again.
    stamp: Option<Stamp>,
}
static RULE: Mutex<Rule> = Mutex::new(Rule {
    data: None,
    list: List {
        drives: vec![],
        known: false,
    },
    stamp: None,
});
/// A bit for each letter that is left alone. Before the list was read it
/// counts as one that cannot be.
static MASK: AtomicU32 = AtomicU32::new(ALWAYS | bit(OLD));
/// The letters there were when that was made, or [`ANY`].
static THERE: AtomicU32 = AtomicU32::new(ANY);
/// When the file was last looked at. Nought before [`begin`].
static LOOKED: AtomicU64 = AtomicU64::new(0);

fn rule() -> MutexGuard<'static, Rule> {
    RULE.lock().unwrap_or_else(|e| e.into_inner())
}
fn tick() -> u64 {
    unsafe { GetTickCount64() }.max(1)
}
impl Rule {
    fn go_by(&mut self, mut list: List, stamp: Option<Stamp>) {
        if !list.known {
            // This process may have read it before it was damaged.
            let new = |d: &&Entry| !list.drives.iter().any(|l| l.key() == d.key());
            let last: Vec<Entry> = self.list.drives.iter().filter(new).cloned().collect();
            list.drives.extend(last)
        }
        (self.list, self.stamp) = (list, stamp);
        self.find()
    }
    /// See which letters the drives have now.
    fn find(&self) {
        let own = self.data.as_deref().and_then(letter_of).map_or(0, bit);
        let (drives, there) = (&self.list.drives, there());
        MASK.store(mask(drives, (ALWAYS, own), there, given_to), Release);
        let by_number = drives.iter().any(|d| d.given().is_some());
        THERE.store(if by_number { there } else { ANY }, Release)
    }
    /// Read the list again if the file is another one. While somebody else
    /// holds it nothing changes, and the next look finds it.
    fn look(&mut self) {
        let Some(data) = self.data.clone() else {
            return;
        };
        LOOKED.store(tick(), Release);
        let now = stamp(&data);
        if self.stamp == Some(now) {
            return;
        }
        if let Ok(list) = read(&data, |path| fs::read(path)) {
            self.go_by(list, Some(now))
        }
    }
}
/// The first thing a process of Sable does that is going to touch any path.
pub fn begin(data: &Path) {
    let mut rule = rule();
    rule.data = Some(data.into());
    let now = stamp(data);
    match read(data, storage::read) {
        Ok(list) => rule.go_by(list, Some(now)),
        Err(_) => rule.go_by(last_in(data, storage::read), None),
    }
    LOOKED.store(tick(), Release)
}
/// The shell alone, before it saves anything: write down what the list begins
/// with. From then on nobody has to ask how old the profile is.
pub fn write_first(data: &Path) -> io::Result<()> {
    let there = |name: &str| data.join(name).try_exists().unwrap_or(true);
    if there(FILE) || there(COPY) {
        return Ok(());
    }
    keep(data, read(data, storage::read)?.drives)
}
/// Look now whether the list or a letter has changed, and not a moment later.
pub fn look_again() {
    let mut rule = rule();
    rule.look();
    if rule.data.is_some() {
        rule.find()
    }
}
/// The list in this folder. That of this process knows more of one that was
/// damaged while it ran.
pub fn list_in(data: &Path) -> List {
    let mut rule = rule();
    if rule.data.as_deref() == Some(data) {
        rule.look();
        return rule.list.clone();
    }
    read(data, storage::read).unwrap_or_else(|_| last_in(data, storage::read))
}
/// Make this the list, on the disk and for this process. The others follow
/// within a second. The copy is written first: whatever happens, no drive
/// that was put in is forgotten.
pub fn keep(data: &Path, drives: Vec<Entry>) -> io::Result<()> {
    let mut rule = rule();
    let file = data.join(FILE);
    let more = match whole(&file, storage::read) {
        Ok(list) => list.unwrap_or_default().more,
        Err(e) if is_damaged(&e) => {
            storage::set_aside(&file, Duration::from_millis(400))?;
            Names::new()
        }
        // What is in it is not known, so nothing is written over it.
        Err(e) => return Err(e),
    };
    let list = Whole { drives, more };
    let bytes = serde_json::to_vec(&list)?;
    storage::save(&data.join(COPY), &bytes)?;
    storage::save(&file, &bytes)?;
    if rule.data.as_deref() == Some(data) {
        let list = List {
            drives: list.drives,
            known: true,
        };
        rule.go_by(list, Some(stamp(data)))
    }
    Ok(())
}

/// The letters that are left alone at this moment. Asked for every path, so
/// it costs next to nothing.
fn current() -> u32 {
    let last = LOOKED.load(Acquire);
    if last != 0 {
        let now = tick();
        let due = now.saturating_sub(last) >= SOON;
        // One thread looks, and the others go on.
        if due && LOOKED.compare_exchange(last, now, AcqRel, Acquire).is_ok() {
            rule().look()
        }
    }
    let before = THERE.load(Acquire);
    // A drive has come, and it may be one of them.
    if before != ANY && before != there() {
        rule().find()
    }
    MASK.load(Acquire)
}
/// Whether the drive with this letter is left alone.
pub fn is(letter: char) -> bool {
    current() & bit(letter.to_ascii_uppercase()) != 0
}
/// All letters that are left alone, whether there is such a drive or not.
pub fn now() -> Vec<char> {
    letters(current()).collect()
}
/// The letters that are left alone on every PC.
pub fn always() -> Vec<char> {
    letters(ALWAYS).collect()
}
/// The letter of the drive that a path names, whatever its form.
pub fn letter_of(path: &Path) -> Option<char> {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return None;
    };
    let letter = match prefix.kind() {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => letter,
        // `\\.\X:`, the drive itself.
        Prefix::DeviceNS(name) => match name.to_str()?.as_bytes() {
            [letter, b':'] => *letter,
            _ => return None,
        },
        _ => return None,
    };
    Some(char::from(letter).to_ascii_uppercase())
}
/// Whether a path is on a drive that is left alone.
pub fn holds(path: &Path) -> bool {
    if let Some(letter) = letter_of(path) {
        return is(letter);
    }
    // `\\?\Volume{…}\` names a drive by its number.
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    let (Prefix::Verbatim(name) | Prefix::DeviceNS(name)) = prefix.kind() else {
        return false;
    };
    let number = name.to_str().filter(|n| n.starts_with("Volume{"));
    let number = number.and_then(number_in);
    number.is_some() && rule().list.drives.iter().any(|d| d.given() == number)
}
/// Whether a path is on a drive that is left alone on every PC. Sable's own
/// folder is only asked this: the list is in it.
pub fn holds_always(path: &Path) -> bool {
    letter_of(path).is_some_and(|l| ALWAYS & bit(l) != 0)
}

/// Whether a text of any kind, such as a word of a command, names a drive that
/// is left alone.
pub fn is_named_in(text: &str) -> bool {
    names(text, is)
}
/// The same for the drives that are left alone on every PC.
pub fn is_always_named_in(text: &str) -> bool {
    names(text, |l| ALWAYS & bit(l.to_ascii_uppercase()) != 0)
}
fn names(text: &str, is: impl Fn(char) -> bool) -> bool {
    let units: Vec<u16> = text.encode_utf16().collect();
    let letter = |i: usize| char::from_u32(units[i].into()).filter(char::is_ascii_alphanumeric);
    let names = |i: usize| {
        let begins = i == 0 || letter(i - 1).is_none();
        begins && units.get(i + 1) == Some(&58) && letter(i).is_some_and(&is)
    };
    (0..units.len()).any(names) || has_path(&units, &is)
}
/// The same for a path in what Windows keeps in a form of its own, where text
/// is in bytes or in units of two.
pub fn is_named_in_bytes(bytes: &[u8]) -> bool {
    let narrow: Vec<u16> = bytes.iter().map(|b| (*b).into()).collect();
    let wide = |from: usize| -> Vec<u16> {
        let units = bytes.get(from..).unwrap_or_default().as_chunks::<2>().0;
        units.iter().map(|u| u16::from_le_bytes(*u)).collect()
    };
    [narrow, wide(0), wide(1)].iter().any(|u| has_path(u, &is))
}
/// `X:\` or `X:/` anywhere, but for the end of `http://`.
fn has_path(units: &[u16], is: &impl Fn(char) -> bool) -> bool {
    const BACK: u16 = b'\\' as u16;
    const SLASH: u16 = b'/' as u16;
    units.windows(3).enumerate().any(|(i, w)| {
        let path = match w[2] {
            BACK => true,
            SLASH => units.get(i + 3) != Some(&SLASH),
            _ => false,
        };
        path && w[1] == 58 && char::from_u32(w[0].into()).is_some_and(is)
    })
}

#[cfg(test)]
mod tests;
