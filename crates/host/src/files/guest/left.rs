//! Who is not asked any more, because it did not answer or ended the process.
//! It is kept from one time to the next in a file of its own, which only
//! Files writes. A library that was replaced since is given a new chance.
use super::{
    known,
    talk::{clean, Who},
};
use platform_win::storage;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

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
    file: Option<PathBuf>,
}
impl Left {
    pub fn read(data: Option<&Path>) -> Self {
        let file = data.map(|d| d.join(FILE));
        let bytes = file.as_deref().and_then(|f| storage::read(f).ok());
        let kept: Kept = bytes
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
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
        Self {
            all: kept.left.into_iter().take(MOST).filter_map(who).collect(),
            file,
        }
    }
    fn write(&self) {
        let Some(file) = &self.file else { return };
        let one = |w: &Who| One {
            class: known::braces(w.class),
            name: w.name.clone(),
            file: w.file.clone(),
            size: w.stamp.0,
            written: w.stamp.1,
        };
        let kept = Kept {
            left: self.all.iter().map(one).collect(),
        };
        let done = serde_json::to_vec(&kept)
            .map_err(std::io::Error::other)
            .and_then(|b| storage::save(file, &b));
        if let Err(e) = done {
            eprintln!("Files: who is left out of the menu was not kept: {e}")
        }
    }
    pub fn add(&mut self, who: &Who) {
        if self.all.iter().all(|w| w.class != who.class) {
            self.all.push(who.clone());
            self.write()
        }
    }
    pub fn remove(&mut self, class: u128) {
        let n = self.all.len();
        self.all.retain(|w| w.class != class);
        if self.all.len() != n {
            self.write()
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
