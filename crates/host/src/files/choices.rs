//! What the user has chosen for Files, in a file of its own beside Sable's
//! settings.
//!
//! `state.json` has one writer, which keeps all of it in memory. These are
//! changed by two processes: by the running Sable, for its Settings, and by
//! Files, for a key. So each change is read, made and written while the other
//! one waits, and only what was changed is touched. A name or a word that a
//! newer Sable has put there stays, and an older one never opens the file.
//!
//! A copy of the last whole one is kept beside it. A file that cannot be read
//! is set aside and not written over.
use ::files::{Choices, Value};
use platform_win::{storage, Process};
use std::{
    collections::HashMap,
    io,
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, MutexGuard,
    },
    time::{Duration, Instant},
};
use windows::{
    core::HSTRING,
    Win32::{Foundation::*, System::Threading::*},
};

pub const FILE: &str = "files-settings.json";
const COPY: &str = "files-settings.backup.json";
/// The other one is through within milliseconds.
const WAIT: Duration = Duration::from_secs(3);

/// The names of the drives in it.
const DRIVES: &str = "never_changed_names";

pub type Names = serde_json::Map<String, serde_json::Value>;

/// How the file was found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Found {
    #[default]
    Whole,
    /// It is damaged, and the copy stands in for it.
    Copied,
    /// It is damaged, and so is its copy.
    Lost,
    /// Another program holds it, or the disk does not answer.
    Held,
}
pub fn value(v: &serde_json::Value) -> Option<Value<'_>> {
    match v {
        serde_json::Value::Bool(on) => Some(Value::On(*on)),
        serde_json::Value::String(text) => Some(Value::Word(text)),
        _ => None,
    }
}
fn meant(names: &Names) -> Choices {
    let mut choices = Choices::default();
    for (name, v) in names {
        if let Some(v) = value(v) {
            choices.take(name, v);
        }
    }
    choices
}
/// One of the two files. None where there is none, and an error of its own
/// kind where what is in it is no list of names.
fn names(path: &Path) -> io::Result<Option<Names>> {
    match storage::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| io::ErrorKind::InvalidData.into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
fn found(data: &Path) -> (Names, Found) {
    match names(&data.join(FILE)) {
        Ok(names) => (names.unwrap_or_default(), Found::Whole),
        Err(e) if e.kind() == io::ErrorKind::InvalidData => match names(&data.join(COPY)) {
            Ok(Some(names)) => (names, Found::Copied),
            _ => (Names::default(), Found::Lost),
        },
        Err(_) => (Names::default(), Found::Held),
    }
}
pub fn read(data: &Path) -> (Choices, Found) {
    let (names, found) = found(data);
    (meant(&names), found)
}
/// Every value by its name, as the page in Settings and the file have it.
pub fn written(choices: &Choices) -> Names {
    let value = |v| match v {
        Value::On(on) => on.into(),
        Value::Word(text) => text.into(),
    };
    let each = choices.each().into_iter();
    each.map(|(name, v)| (name.into(), value(v))).collect()
}
/// What differs between two choices.
pub fn changed(old: &Choices, new: &Choices) -> Names {
    let old = written(old);
    let mut new = written(new);
    new.retain(|name, v| old.get(name) != Some(v));
    new
}
/// What was chosen here and is not written down yet. Whoever chooses never
/// waits for the disk.
#[derive(Default)]
pub struct Writer {
    /// The names and values that wait. None once nobody writes.
    waits: Mutex<Option<Names>>,
    /// Held by whoever writes.
    writes: Mutex<()>,
    count: AtomicU64,
}
impl Writer {
    fn waits(&self) -> MutexGuard<'_, Option<Names>> {
        self.waits.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Goes up with each choice. What was read of the file before that is
    /// older than the choice.
    pub fn count(&self) -> u64 {
        self.count.load(Ordering::SeqCst)
    }
    /// The same, as long as nothing is being written.
    pub fn at_rest(&self) -> Option<u64> {
        self.waits().is_none().then(|| self.count())
    }
    /// Write some values, together with all that come until then. `after`
    /// hears of it on another thread, and whether all of it was kept.
    pub fn put(
        self: &Arc<Self>,
        data: &Path,
        what: Names,
        after: impl FnOnce(bool) + Send + 'static,
    ) {
        if what.is_empty() {
            return;
        }
        self.count.fetch_add(1, Ordering::SeqCst);
        let mut waits = self.waits();
        if let Some(waits) = &mut *waits {
            return waits.extend(what);
        }
        *waits = Some(what);
        let (me, data) = (self.clone(), data.to_owned());
        let writes = move || after(me.write(&data));
        let made = std::thread::Builder::new()
            .name("sable-files-choices".into())
            .spawn(writes);
        if let Err(e) = made {
            eprintln!("Files: what was chosen is kept at the end: {e}")
        }
    }
    /// Until nothing waits any more. Whoever comes while another writes has
    /// it written when this returns.
    pub fn write(&self, data: &Path) -> bool {
        let _alone = self.writes.lock().unwrap_or_else(|e| e.into_inner());
        let mut kept = true;
        loop {
            let what = {
                let mut waits = self.waits();
                match waits.as_mut().map(std::mem::take) {
                    Some(what) if !what.is_empty() => what,
                    _ => {
                        *waits = None;
                        return kept;
                    }
                }
            };
            if let Err(e) = write(data, what) {
                eprintln!("Files: what was chosen was not kept: {e}");
                kept = false
            }
        }
    }
}
/// Write down some values. Those that mean nothing here are left out. Says
/// what holds from now on.
pub fn write(data: &Path, mut new: Names) -> io::Result<Choices> {
    new.retain(|name, v| value(v).is_some_and(|v| Choices::default().take(name, v)));
    change(data, |names| names.extend(new)).map(|names| meant(&names))
}
/// What the drives are called that are never changed. One that is not there
/// can still be told from the others by it.
pub fn drives(data: &Path) -> HashMap<String, String> {
    let (names, _) = found(data);
    let drives = names.get(DRIVES).and_then(|d| d.as_object());
    let each = drives.into_iter().flatten();
    each.filter_map(|(id, name)| Some((id.clone(), name.as_str()?.into())))
        .collect()
}
pub fn call_drives(data: &Path, drives: &HashMap<String, String>) -> io::Result<()> {
    let drives = serde_json::to_value(drives)?;
    change(data, |names| {
        names.insert(DRIVES.into(), drives);
    })
    .map(|_| ())
}
fn change(data: &Path, how: impl FnOnce(&mut Names)) -> io::Result<Names> {
    let _alone = Alone::on(data)?;
    let (mut names, found) = found(data);
    match found {
        // What is in it is not known, so nothing is written over it.
        Found::Held => return Err(io::ErrorKind::WouldBlock.into()),
        Found::Copied | Found::Lost => {
            storage::set_aside(&data.join(FILE), Duration::from_millis(400))?;
        }
        Found::Whole => {}
    }
    how(&mut names);
    let bytes = serde_json::to_vec(&names)?;
    storage::save(&data.join(FILE), &bytes)?;
    if let Err(e) = storage::save(&data.join(COPY), &bytes) {
        eprintln!("Files: no copy of its settings was kept: {e}")
    }
    Ok(names)
}

/// While this lives, no other process changes what several of them write in
/// Sable's folder: this file, and the list of who is left out of the menu.
pub struct Alone(Process);
impl Alone {
    pub fn on(data: &Path) -> io::Result<Self> {
        let folder = data.to_string_lossy().to_lowercase();
        let number = folder.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        });
        let name = HSTRING::from(format!(r"Local\Sable-files-settings-{number:016x}"));
        let until = Instant::now() + WAIT;
        unsafe {
            let mutex = Process(CreateMutexW(None, false, &name)?);
            let left = until.saturating_duration_since(Instant::now());
            // One whose owner has ended in the middle is as good: the file
            // was swapped in whole, or not at all.
            match WaitForSingleObject(mutex.0, left.as_millis() as u32) {
                WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Self(mutex)),
                _ => Err(io::ErrorKind::TimedOut.into()),
            }
        }
    }
}
impl Drop for Alone {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0 .0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    struct Data(PathBuf);
    impl Data {
        fn new(name: &str) -> Self {
            let id = platform_win::agents::unique().unwrap();
            let dir = std::env::temp_dir().join(format!("sable-choices-{name}-{id}"));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
        fn put(&self, text: &str) {
            fs::write(self.0.join(FILE), text).unwrap()
        }
        fn text(&self) -> serde_json::Value {
            serde_json::from_slice(&fs::read(self.0.join(FILE)).unwrap()).unwrap()
        }
        fn change(&self, how: impl FnOnce(&mut Choices)) -> io::Result<Choices> {
            let old = read(&self.0).0;
            let mut new = old;
            how(&mut new);
            write(&self.0, changed(&old, &new))
        }
        fn aside(&self) -> usize {
            let all = fs::read_dir(&self.0).unwrap();
            let name = |f: io::Result<fs::DirEntry>| f.unwrap().file_name();
            let all = all.map(name);
            all.filter(|n| n.to_string_lossy().contains("damaged"))
                .count()
        }
    }
    impl Drop for Data {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// An update, and the way back to an older Sable: neither loses what the
    /// other knows.
    #[test]
    fn what_another_version_wrote_stays_as_it_is() {
        let data = Data::new("versions");
        assert_eq!(read(&data.0), (Choices::default(), Found::Whole));
        data.put(
            r#"{"hidden":true,"rows":"gigantic","columns_of_later":[1,2],"ready":"sometimes"}"#,
        );
        let (choices, found) = read(&data.0);
        assert_eq!((choices.hidden, found), (true, Found::Whole));
        assert_eq!(
            (choices.row, choices.ready),
            (::files::Row::default(), true)
        );
        let now = data.change(|c| c.tabs = true).unwrap();
        assert!(now.tabs && now.hidden);
        let text = data.text();
        assert_eq!(text["columns_of_later"], serde_json::json!([1, 2]));
        assert_eq!(
            (&text["rows"], &text["tabs"]),
            (&"gigantic".into(), &true.into())
        );
        // Only what was changed is written, so another default can come.
        assert!(text.get("endings").is_none());
        data.change(|c| c.row = ::files::Row::Low).unwrap();
        assert_eq!(data.text()["rows"], "low")
    }
    /// Nobody writes what they cannot mean.
    #[test]
    fn a_page_cannot_write_what_files_does_not_know() {
        let data = Data::new("unknown");
        let new = serde_json::json!({"hidden":"yes","../x":true,"view":"none","tabs":true});
        let new = new.as_object().unwrap().clone();
        assert!(write(&data.0, new).unwrap().tabs);
        assert_eq!(data.text(), serde_json::json!({"tabs":true}))
    }
    #[test]
    fn a_damaged_file_is_set_aside_and_its_copy_stands_in() {
        let data = Data::new("damaged");
        data.change(|c| c.hidden = true).unwrap();
        data.put(r#"{"hidden":tr"#);
        let (choices, found) = read(&data.0);
        assert_eq!((choices.hidden, found), (true, Found::Copied));
        // To read it changes nothing.
        assert_eq!(data.aside(), 0);
        let now = data.change(|c| c.tabs = true).unwrap();
        assert!(now.hidden && now.tabs);
        assert_eq!((read(&data.0), data.aside()), ((now, Found::Whole), 1));
        // Both are gone: it is said, and what is left of them is kept.
        data.put("");
        fs::write(data.0.join(COPY), "[1]").unwrap();
        assert_eq!(read(&data.0), (Choices::default(), Found::Lost));
        assert!(!data.change(|c| c.tabs = true).unwrap().hidden);
        assert_eq!((read(&data.0).1, data.aside()), (Found::Whole, 2))
    }
    #[test]
    fn a_file_that_is_held_is_not_written_over() {
        use std::os::windows::fs::OpenOptionsExt;
        let data = Data::new("held");
        data.change(|c| c.hidden = true).unwrap();
        let before = fs::read(data.0.join(FILE)).unwrap();
        let holds = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(data.0.join(FILE))
            .unwrap();
        assert_eq!(read(&data.0).1, Found::Held);
        assert!(data.change(|c| c.tabs = true).is_err());
        drop(holds);
        assert_eq!(fs::read(data.0.join(FILE)).unwrap(), before);
        assert_eq!(data.aside(), 0)
    }
    /// Settings and a key at the same moment: neither undoes the other.
    #[test]
    fn two_that_write_at_once_both_come_through() {
        let data = Data::new("both");
        std::thread::scope(|s| {
            s.spawn(|| {
                for i in 0..40 {
                    data.change(|c| c.hidden = i % 2 == 0).unwrap();
                }
            });
            s.spawn(|| {
                for i in 0..40 {
                    data.change(|c| c.tabs = i % 2 == 0).unwrap();
                }
            });
        });
        data.change(|c| (c.hidden, c.tabs) = (true, true)).unwrap();
        let (choices, found) = read(&data.0);
        assert!(choices.hidden && choices.tabs && found == Found::Whole);
        // The last word of each is there, whatever the other did meanwhile.
        std::thread::scope(|s| {
            s.spawn(|| data.change(|c| c.hidden = false).unwrap());
            s.spawn(|| data.change(|c| c.tabs = false).unwrap());
        });
        let (choices, _) = read(&data.0);
        assert!(!choices.hidden && !choices.tabs)
    }
}
