//! Ways to a control that worked before, so that the next time takes one
//! question to the app. What is kept is made by the app's programmers: ids
//! and kinds. No title, no name, no text and nothing the person said: what
//! was asked for is kept as a number, not in words.
use super::Kind;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const MOST: usize = 200;

/// Where a way holds: one kind of window of one app.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    /// The name of the program's file, without its folder.
    pub app: String,
    /// The language Windows speaks.
    pub language: String,
    class: String,
}
impl Place {
    /// WPF, MFC and Windows Forms add a mark of this start of the app to the
    /// class. With it no way would ever be found again.
    pub fn new(app: &str, language: &str, class: &str) -> Self {
        let end = ["[", ":", ".app."]
            .iter()
            .filter_map(|mark| class.find(mark))
            .min()
            .unwrap_or(class.len());
        Self {
            app: app.into(),
            language: language.into(),
            class: class[..end].into(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Way {
    #[serde(flatten)]
    pub place: Place,
    /// When the program's file was written. In another version the way is
    /// a hint, and the name has to fit as well.
    pub version: u64,
    /// What was asked for.
    wish: u64,
    pub id: String,
    pub kind: Kind,
    fails: u8,
}

/// One number for the words of a request.
pub fn wish(what: &str) -> u64 {
    let what = super::words::fold(what);
    let what = super::words::common(&what).unwrap_or(&what);
    what.bytes().fold(0xcbf29ce484222325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    })
}
/// An id a programmer wrote. One with a long number or a mark of a machine
/// in it names one message, one person or one start of the app.
fn lasting(id: &str) -> bool {
    let mut run = 0;
    let digits = id
        .chars()
        .map(|c| {
            run = if c.is_ascii_digit() { run + 1 } else { 0 };
            run
        })
        .max()
        .unwrap_or(0);
    (1..=64).contains(&id.len())
        && digits < 4
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

#[derive(Default)]
pub struct Ways {
    all: Vec<Way>,
    /// `None` keeps them only as long as the hands.
    file: Option<PathBuf>,
}
impl Ways {
    pub fn load(file: Option<PathBuf>) -> Self {
        let all = file
            .as_deref()
            .and_then(|f| crate::storage::read(f).ok())
            .and_then(|bytes| serde_json::from_slice::<Vec<Way>>(&bytes).ok())
            .unwrap_or_default();
        let mut ways = Self { all, file };
        // The file is the person's and may say anything.
        ways.all.retain(|w| lasting(&w.id));
        ways.trim();
        ways
    }
    fn trim(&mut self) {
        let over = self.all.len().saturating_sub(MOST);
        self.all.drain(..over);
    }
    fn at(&self, place: &Place, wish: u64) -> Option<usize> {
        self.all
            .iter()
            .position(|w| w.wish == wish && w.place == *place)
    }
    pub fn get(&self, place: &Place, wish: u64) -> Option<&Way> {
        self.at(place, wish).map(|i| &self.all[i])
    }
    /// Only after the state was read back. What stands in a list is never
    /// kept: the next time it is something else.
    pub fn learn(&mut self, place: Place, version: u64, wish: u64, id: &str, kind: Kind) {
        if !lasting(id) || matches!(kind, Kind::Item) {
            return;
        }
        let way = Way {
            place,
            version,
            wish,
            id: id.to_owned(),
            kind,
            fails: 0,
        };
        let old = self.at(&way.place, wish).map(|i| self.all.remove(i));
        let same = old.as_ref() == Some(&way);
        // The newest stands last, and the first goes when there are too many.
        self.all.push(way);
        self.trim();
        if !same {
            self.save();
        }
    }
    /// It led nowhere. The second time in a row it is thrown away.
    pub fn fail(&mut self, place: &Place, wish: u64) {
        let Some(i) = self.at(place, wish) else {
            return;
        };
        self.all[i].fails += 1;
        if self.all[i].fails >= 2 {
            self.all.remove(i);
        }
        self.save();
    }
    fn save(&self) {
        if let Some(file) = &self.file {
            if let Ok(bytes) = serde_json::to_vec(&self.all) {
                let _ = crate::storage::save(file, &bytes);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place() -> Place {
        Place::new("music", "de", "WinUIDesktopWin32WindowClass")
    }
    fn file(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("sable-ways-{}-{name}.json", std::process::id()))
    }

    #[test]
    fn a_way_is_kept_without_a_word_of_the_person() {
        let path = file("words");
        let mut ways = Ways::load(Some(path.clone()));
        let said = "the secret garden button";
        ways.learn(place(), 7, wish(said), "PlayButton", Kind::Button);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("PlayButton") && !text.to_lowercase().contains("garden"));
        let again = Ways::load(Some(path.clone()));
        assert_eq!(again.get(&place(), wish(said)).unwrap().id, "PlayButton");
        let _ = std::fs::remove_file(path);
    }
    #[test]
    fn an_id_made_by_a_machine_is_not_kept() {
        let mut ways = Ways::default();
        for id in [
            "",
            "chat-messages-102938475610293847",
            "message-20261223",
            ":r5:",
            "anna@example.com",
            "Row 12",
            "3f2504e0-4f89-41d3-9a0c-0305e82c3301",
        ] {
            ways.learn(place(), 1, wish("play"), id, Kind::Button);
            assert!(ways.get(&place(), wish("play")).is_none(), "{id}");
        }
        ways.learn(place(), 1, wish("play"), "row-1", Kind::Item);
        assert!(ways.get(&place(), wish("play")).is_none());
        ways.learn(place(), 1, wish("play"), "play-2", Kind::Button);
        assert!(ways.get(&place(), wish("Wiedergeben")).is_some());
        let other = Place {
            app: "other".into(),
            ..place()
        };
        assert!(ways.get(&other, wish("play")).is_none());
    }
    #[test]
    fn a_way_holds_when_the_app_starts_again() {
        let at = |class| Place::new("music", "en", class);
        // Each pair as two starts of one app gave it.
        for (first, again) in [
            (
                "HwndWrapper[Music.exe;;c42816b4-3023-4e4b-8a60-aac88fa28e06]",
                "HwndWrapper[Music.exe;;0b1f7c11-90de-4a55-b0a7-51f0a1c5b7f3]",
            ),
            (
                "WindowsForms10.Window.8.app.0.3cb410e_r8_ad1",
                "WindowsForms10.Window.8.app.0.8607bf_r8_ad1",
            ),
            ("Afx:00400000:b:00010003", "Afx:7ff60000:b:00010005"),
        ] {
            let mut ways = Ways::default();
            ways.learn(at(first), 1, wish("play"), "play", Kind::Button);
            assert!(ways.get(&at(again), wish("play")).is_some(), "{first}");
            assert!(ways.get(&at("Other"), wish("play")).is_none());
        }
        // Two kinds of window of one app stay two.
        assert_ne!(at("Qt663QWindowIcon"), at("Qt663QWindowToolSaveBits"));
    }
    #[test]
    fn two_failures_end_a_way_and_a_success_between_saves_it() {
        let mut ways = Ways::default();
        let learn = |w: &mut Ways| w.learn(place(), 1, wish("play"), "play", Kind::Button);
        learn(&mut ways);
        ways.fail(&place(), wish("play"));
        learn(&mut ways);
        ways.fail(&place(), wish("play"));
        assert!(ways.get(&place(), wish("play")).is_some());
        ways.fail(&place(), wish("play"));
        assert!(ways.get(&place(), wish("play")).is_none());
    }
    #[test]
    fn at_most_two_hundred_and_the_oldest_goes_first() {
        let mut ways = Ways::default();
        for i in 0..MOST as u64 + 5 {
            ways.learn(place(), 1, i, "play", Kind::Button);
        }
        assert_eq!(ways.all.len(), MOST);
        assert!(ways.get(&place(), 4).is_none() && ways.get(&place(), 5).is_some());
    }
    #[test]
    fn a_broken_file_is_an_empty_one() {
        let path = file("broken");
        std::fs::write(&path, b"[{\"app\":\"x\"").unwrap();
        assert!(Ways::load(Some(path.clone())).all.is_empty());
        let _ = std::fs::remove_file(path);
    }
}
