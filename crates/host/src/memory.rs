//! A user-bound, encrypted store, separate from preferences and the answer Shelf.
//! No transcript is kept here. Suggestions can only be fixed preference IDs.
use super::{storage, App};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::PathBuf;
use voice::memory::{Context, Entry, Preference};
use windows::Win32::{
    Foundation::{LocalFree, HLOCAL},
    Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    },
};

pub const PAGE: usize = 12;
const BLOCKED: &str = "Memory is unavailable. The saved file was left untouched.";
const LIMIT: usize = 128;

#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize, PartialEq)]
pub enum Learn {
    Manual,
    #[default]
    Suggest,
    Repeated,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Book {
    paused: bool,
    learn: Learn,
    cloud_default: bool,
    next: u64,
    rows: Vec<Entry>,
    pending: Vec<Preference>,
    dismissed: Vec<Preference>,
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Edit {
    List,
    Pause {
        value: bool,
    },
    Learn {
        value: Learn,
    },
    CloudDefault {
        value: bool,
    },
    Save {
        id: u64,
        body: String,
        topics: String,
        cloud: bool,
    },
    Enable {
        id: u64,
        value: bool,
    },
    Forget {
        id: u64,
    },
    Accept {
        key: Preference,
    },
    Dismiss {
        key: Preference,
    },
    ResetDismissed,
    Clear,
}
impl std::fmt::Debug for Edit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Memory edit")
    }
}
fn same(a: &str, b: &str) -> bool {
    a.trim_end_matches(['.', '!']).to_lowercase() == b.trim_end_matches(['.', '!']).to_lowercase()
}
impl Book {
    fn insert(
        &mut self,
        body: String,
        topics: String,
        cloud: bool,
        automatic: bool,
    ) -> Result<(), &'static str> {
        if self.rows.len() >= LIMIT {
            return Err("Memory is full. Forget an entry before adding another.");
        }
        if self.rows.iter().any(|e| same(&body, &e.body)) {
            return Err("That memory is already saved.");
        }
        self.next += 1;
        self.rows.insert(
            0,
            Entry {
                id: self.next,
                body,
                topics,
                enabled: true,
                cloud,
                automatic,
            },
        );
        Ok(())
    }
    fn entry(&mut self, id: u64) -> Result<&mut Entry, &'static str> {
        self.rows
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or("This memory was already removed.")
    }
    fn edit(&mut self, change: Edit) -> Result<&'static str, &'static str> {
        match change {
            Edit::List => Ok(""),
            Edit::Pause { value } => {
                self.paused = value;
                Ok(if value {
                    "Memory paused"
                } else {
                    "Memory resumed"
                })
            }
            Edit::Learn { value } => {
                self.learn = value;
                if value == Learn::Manual {
                    self.pending.clear();
                }
                Ok("Learning updated")
            }
            Edit::CloudDefault { value } => {
                self.cloud_default = value;
                Ok("Default for new entries updated")
            }
            Edit::Save {
                id,
                body,
                topics,
                cloud,
            } => {
                let body = body.trim().to_string();
                if body.is_empty()
                    || body.chars().count() > 320
                    || body.chars().any(|c| c.is_control() && c != '\n')
                {
                    return Err("Enter a memory of up to 320 characters.");
                }
                let topics = topics.trim();
                let keys: Vec<_> = topics.split(',').map(str::trim).collect();
                if topics.chars().count() > 100
                    || (!topics.is_empty()
                        && (keys.len() > 5
                            || keys.iter().any(|k| !k.chars().any(char::is_alphanumeric))))
                {
                    return Err("Use up to five topics separated by commas.");
                }
                if self.rows.iter().any(|e| e.id != id && same(&body, &e.body)) {
                    return Err("That memory is already saved.");
                }
                self.pending.retain(|k| !same(k.label(), &body));
                if id == 0 {
                    self.insert(body, topics.into(), cloud, false)?
                } else {
                    let e = self.entry(id)?;
                    e.body = body;
                    e.topics = topics.into();
                    e.cloud = cloud;
                    e.automatic = false;
                }
                Ok("Memory saved")
            }
            Edit::Enable { id, value } => {
                self.entry(id)?.enabled = value;
                Ok(if value {
                    "Memory enabled"
                } else {
                    "Memory paused"
                })
            }
            Edit::Forget { id } => {
                let entry = self.entry(id)?;
                let pref = Preference::detect(&entry.body);
                self.rows.retain(|e| e.id != id);
                if let Some(p) = pref {
                    self.dismiss(p)
                }
                Ok("Memory forgotten")
            }
            Edit::Dismiss { key } => {
                self.dismiss(key);
                Ok("Suggestion dismissed")
            }
            Edit::Accept { key } => {
                if !self.pending.contains(&key) {
                    return Err("This suggestion is no longer available.");
                }
                self.insert(key.label().into(), String::new(), false, false)?;
                self.pending.retain(|k| *k != key);
                Ok("Saved on this PC")
            }
            Edit::ResetDismissed => {
                self.dismissed.clear();
                Ok("Suggestions reset")
            }
            Edit::Clear => {
                self.rows.clear();
                self.pending.clear();
                self.dismissed.clear();
                self.learn = Learn::Manual;
                self.cloud_default = false;
                Ok("Memories cleared and learning turned off")
            }
        }
    }
    fn dismiss(&mut self, p: Preference) {
        self.pending.retain(|k| *k != p);
        if !self.dismissed.contains(&p) {
            self.dismissed.push(p)
        }
    }
    fn observe(&mut self, p: Preference) -> Option<&'static str> {
        if self.paused
            || self.learn == Learn::Manual
            || self.dismissed.contains(&p)
            || self
                .rows
                .iter()
                .any(|e| same(&e.body, p.label()) || Preference::detect(&e.body) == Some(p))
        {
            return None;
        }
        if !self.pending.contains(&p) {
            self.pending.push(p);
            return Some("Preference to review");
        }
        if self.learn != Learn::Repeated
            || p.opposite().is_some_and(|other| {
                self.pending.contains(&other)
                    || self
                        .rows
                        .iter()
                        .any(|e| Preference::detect(&e.body) == Some(other))
            })
        {
            return None;
        }
        self.insert(p.label().into(), String::new(), false, true)
            .ok()?;
        self.pending.retain(|k| *k != p);
        Some("Preference saved locally")
    }
}

fn protect(bytes: &[u8], encrypt: bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into().ok()?,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // DPAPI owns the output buffer until LocalFree. Use the current Windows
    // user (never LOCAL_MACHINE), and don't show a prompt in the shell.
    unsafe {
        if encrypt {
            CryptProtectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        }
        .ok()?;
        if out.pbData.is_null() {
            return None;
        }
        let data = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let result = data.to_vec();
        if !encrypt {
            for byte in data {
                std::ptr::write_volatile(byte, 0)
            }
        }
        let _ = LocalFree(Some(HLOCAL(out.pbData.cast())));
        Some(result)
    }
}

#[derive(Default)]
pub struct Store {
    path: Option<PathBuf>,
    book: Book,
    draft: Option<String>,
    /// The file is there and has not been read: see `App::open_stores`.
    pub held: bool,
}
impl Store {
    pub fn open(live: bool) -> Self {
        live.then(storage::data_dir)
            .flatten()
            .and_then(|d| Self::load(d.join("memory.v1")))
            .unwrap_or_default()
    }
    fn load(path: PathBuf) -> Option<Self> {
        let book = match storage::read_once(&path) {
            Ok(bytes) => serde_json::from_slice::<Book>(&protect(&bytes, false)?).ok()?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Book::default(),
            Err(_) => {
                return Some(Self {
                    held: true,
                    ..Self::default()
                })
            }
        };
        Some(Self {
            path: Some(path),
            book,
            draft: None,
            held: false,
        })
    }
    fn commit(&mut self, next: Book) -> Result<(), &'static str> {
        let path = self.path.as_ref().ok_or(BLOCKED)?;
        let encrypted =
            protect(&serde_json::to_vec(&next).map_err(|_| BLOCKED)?, true).ok_or(BLOCKED)?;
        storage::save(path, &encrypted)
            .map_err(|_| "Couldn’t save memory. Check available disk space.")?;
        self.book = next;
        Ok(())
    }
    pub fn context(&self) -> Context {
        if self.book.paused {
            Context::default()
        } else {
            Context(self.book.rows.clone())
        }
    }
    pub fn forget_draft(&mut self) {
        self.draft = None
    }
}
impl App {
    /// Look again at a file that was held.
    pub fn reopen_memory(&mut self) {
        if !self.memory.held {
            return;
        }
        let next = Store::open(true);
        if !next.held {
            let draft = self.memory.draft.take();
            self.memory = Store { draft, ..next };
            if self.ui.visible() && self.ui.tab == PAGE {
                self.send_memory(Ok(""))
            }
        }
    }
    fn send_memory(&mut self, result: Result<&str, &str>) {
        let (message, error) = match result {
            Ok(s) => (s, ""),
            Err(e) => ("", e),
        };
        let store = &mut self.memory;
        let book = &store.book;
        let pending: Vec<_> = book
            .pending
            .iter()
            .map(|key| json!({"key":key,"body":key.label()}))
            .collect();
        self.ui.send(json!({"memory":{
            "rows":book.rows,"pending":pending,"dismissed":book.dismissed.len(),
            "paused":book.paused,"learn":book.learn,"cloud_default":book.cloud_default,
            "available":store.path.is_some(),"draft":store.draft.take(),"message":message,"error":error
        }}))
    }
    pub fn memory_action(&mut self, op: Edit) {
        if self.ui.tab != PAGE {
            return;
        }
        if op == Edit::List {
            self.send_memory(Ok(""));
            return;
        }
        let mut next = self.memory.book.clone();
        let result = next
            .edit(op)
            .and_then(|message| self.memory.commit(next).map(|_| message));
        self.send_memory(result)
    }
    pub fn remember_draft(&mut self, text: String) {
        if text.chars().count() > 320 {
            self.notice("Too long for Memory. Keep it to 320 characters.");
            return;
        }
        self.memory.draft = Some(text);
        if self.ui.visible() && self.ui.tab == PAGE {
            self.send_memory(Ok(""));
            return;
        }
        if self.show_settings_tab(Some(PAGE)).is_err() || !self.ui.visible() {
            self.memory.forget_draft();
            self.notice("Couldn’t open Memory. Open it from Settings.")
        }
    }
    pub fn preference_heard(&mut self, p: Preference) -> Option<&'static str> {
        self.memory.path.as_ref()?;
        let mut next = self.memory.book.clone();
        let message = next.observe(p)?;
        if self.memory.commit(next).is_err() {
            return Some("Memory couldn’t be saved");
        }
        if self.ui.visible() && self.ui.tab == PAGE {
            self.send_memory(Ok(message))
        }
        Some(message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn learn_is_limited_and_revocable() {
        let mut book = Book::default();
        assert!(book.observe(Preference::Metric).is_some());
        assert!(book.observe(Preference::Metric).is_none());
        assert!(book.rows.is_empty());
        book.edit(Edit::Learn {
            value: Learn::Repeated,
        })
        .unwrap();
        book.edit(Edit::CloudDefault { value: true }).unwrap();
        assert!(book.observe(Preference::Metric).is_some());
        assert!(book.rows[0].automatic && !book.rows[0].cloud);
        assert!(book.observe(Preference::Imperial).is_some());
        assert!(book.observe(Preference::Imperial).is_none());
        assert_eq!(book.rows.len(), 1);
        book.edit(Edit::Forget { id: 1 }).unwrap();
        assert!(book.observe(Preference::Metric).is_none());
        book.edit(Edit::Pause { value: true }).unwrap();
        assert!(book.observe(Preference::Brief).is_none());
        book.edit(Edit::Learn {
            value: Learn::Manual,
        })
        .unwrap();
        assert!(book.pending.is_empty());
        book.edit(Edit::Clear).unwrap();
        assert!(!book.cloud_default && book.rows.is_empty() && book.dismissed.is_empty());
    }
    #[test]
    fn encrypted_round_trip_invalid_data_fails_closed() {
        let path = std::env::temp_dir().join(format!(
            "sable-{}-{}.v1",
            std::process::id(),
            artifacts::now_ms()
        ));
        let mut store = Store::load(path.clone()).unwrap();
        let save = |body: &str| Edit::Save {
            id: 0,
            body: body.into(),
            topics: "code".into(),
            cloud: false,
        };
        let mut next = store.book.clone();
        assert!(next.edit(save(" ")).is_err());
        next.edit(save("Private fixture")).unwrap();
        assert!(next.edit(save("private fixture.")).is_err());
        store.commit(next).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("Private fixture"));
        let mut reopened = Store::load(path.clone()).unwrap();
        assert_eq!(
            reopened.context().select("code", false),
            ["Private fixture"]
        );
        assert!(reopened.context().select("code", true).is_empty());
        // Held by another program it is not empty and not damaged. Nothing
        // is saved until it has been read.
        use std::os::windows::fs::OpenOptionsExt;
        let alone = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        let mut held = Store::load(path.clone()).unwrap();
        assert!(held.held && held.context().0.is_empty());
        drop(alone);
        assert_eq!(held.commit(Book::default()), Err(BLOCKED));
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert!(!Store::load(path.clone()).unwrap().held);
        let mut next = reopened.book.clone();
        next.edit(Edit::Pause { value: true }).unwrap();
        reopened.commit(next).unwrap();
        assert!(reopened.context().0.is_empty());
        std::fs::write(&path, [1, 2, 3]).unwrap();
        assert!(Store::load(path.clone()).is_none());
        std::fs::remove_file(path).unwrap()
    }
}
