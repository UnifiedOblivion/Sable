//! Who is not asked any more, because it did not answer or ended the process.
//! It is kept from one time to the next in a file of its own. Files adds to
//! it, and Settings, in another process, takes somebody out of it. So it is
//! read again before each change, while the other one waits. A library that
//! was replaced since is given a new chance.
use super::{
    super::choices::Alone,
    known,
    talk::{clean, Who},
};
use platform_win::storage;
use serde::{Deserialize, Serialize};
use std::{
    io,
    path::{Path, PathBuf},
};

pub const FILE: &str = "files-menu.json";
/// Nobody has so many. A longer list is not one of ours.
const MOST: usize = 200;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
struct Kept {
    left: Vec<One>,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
struct One {
    class: String,
    name: String,
    file: PathBuf,
    size: u64,
    written: u64,
}
pub struct Left {
    all: Vec<Who>,
    data: Option<PathBuf>,
}
/// Who is in the file. An error only where it is there and cannot be read
/// now: then it may not be written over.
fn kept(data: &Path) -> io::Result<Vec<Who>> {
    let bytes = match storage::read(&data.join(FILE)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        bytes => bytes?,
    };
    let kept: Kept = serde_json::from_slice(&bytes).unwrap_or_default();
    let who = |one: One| {
        let class = known::guid(&one.class).filter(|c| *c != 0)?;
        let stamp = (one.size, one.written);
        (known::stamp(&one.file) == stamp).then(|| Who {
            class,
            name: clean(&one.name),
            file: one.file,
            stamp,
        })
    };
    Ok(kept.left.into_iter().take(MOST).filter_map(who).collect())
}
fn write(data: &Path, all: &[Who]) -> io::Result<()> {
    let one = |w: &Who| One {
        class: known::braces(w.class),
        name: w.name.clone(),
        file: w.file.clone(),
        size: w.stamp.0,
        written: w.stamp.1,
    };
    let kept = Kept {
        left: all.iter().map(one).collect(),
    };
    storage::save(&data.join(FILE), &serde_json::to_vec(&kept)?)
}
impl Left {
    pub fn read(data: Option<&Path>) -> Self {
        Self {
            all: data.and_then(|d| kept(d).ok()).unwrap_or_default(),
            data: data.map(Path::to_owned),
        }
    }
    /// Read it again, for Settings may have changed it. Says who may be asked
    /// again since.
    pub fn renew(&mut self) -> Vec<u128> {
        let Some(Ok(now)) = self.data.as_deref().map(kept) else {
            return vec![];
        };
        let was = std::mem::replace(&mut self.all, now);
        let gone = was.into_iter().map(|w| w.class);
        gone.filter(|c| self.all.iter().all(|w| w.class != *c))
            .collect()
    }
    fn change(&mut self, how: impl Fn(&mut Vec<Who>)) {
        let done = self.data.clone().map(|data| {
            let _alone = Alone::on(&data)?;
            let mut now = kept(&data)?;
            how(&mut now);
            write(&data, &now)?;
            self.all = now;
            io::Result::Ok(())
        });
        if let Some(Err(e)) = &done {
            eprintln!("Files: who is left out of the menu was not kept: {e}")
        }
        // It holds until this process ends, kept or not.
        how(&mut self.all)
    }
    pub fn add(&mut self, who: &Who) {
        if self.all.iter().all(|w| w.class != who.class) {
            self.change(|all| {
                if all.iter().all(|w| w.class != who.class) {
                    all.push(who.clone())
                }
            })
        }
    }
    pub fn remove(&mut self, class: u128) {
        if self.all.iter().any(|w| w.class == class) {
            self.change(|all| all.retain(|w| w.class != class))
        }
    }
    /// All of them, with the class as the registry writes it.
    pub fn each(&self) -> impl Iterator<Item = (String, &Who)> {
        self.all.iter().map(|w| (known::braces(w.class), w))
    }
    /// Somebody by that, as the page in Settings has it.
    pub fn remove_by(&mut self, class: &str) {
        if let Some(class) = known::guid(class) {
            self.remove(class)
        }
    }
    pub fn classes(&self) -> Vec<u128> {
        self.all.iter().map(|w| w.class).collect()
    }
    pub fn name(&self, class: u128) -> Option<(u128, String)> {
        let who = self.all.iter().find(|w| w.class == class)?;
        Some((class, who.name.clone()))
    }
}
