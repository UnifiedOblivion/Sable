//! A reader for Ask's existing Shelf items. Full text lives in the Settings
//! process only while this page is open. No independent history database.
use super::*;
use artifacts::{Artifact, Kind};
use serde::Serialize;
use serde_json::json;
use std::{io::Read, path::Path};

pub const PAGE: usize = 11;

#[derive(Serialize)]
pub struct Turn {
    id: u64,
    at: u64,
    question: String,
    answer: String,
    parent: Option<u64>,
    starred: bool,
    partial: bool,
}

fn read(path: &Path, limit: u64) -> Option<String> {
    if !files::local(path) {
        return None;
    }
    let mut s = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_string(&mut s)
        .ok()?;
    (s.len() <= limit as usize).then_some(s)
}

pub(super) fn native(a: &Artifact) -> bool {
    a.kind == Kind::Note && a.source_key.is_none()
}

fn load(root: &Path, a: &Artifact) -> Turn {
    let dir = root.join(a.id.to_string());
    let answer = read(&dir.join("text.txt"), 128 * 1024);
    let question =
        read(&dir.join("question.txt"), 128 * 1024).unwrap_or_else(|| a.title.to_string());
    Turn {
        id: a.id,
        at: a.at,
        question,
        partial: answer.is_none(),
        answer: answer.unwrap_or_else(|| a.text.to_string()),
        starred: a.pinned,
        parent: a.parent,
    }
}

/// The address of a report's numbered source, when it is safe to open: an
/// https page with nothing a shell or a browser could read as a second argument.
fn source_address(answer: &str, number: &str) -> Option<String> {
    let n: usize = number.parse().ok()?;
    let listed = voice::research::listed_sources(answer);
    let url = &listed.get(n.checked_sub(1)?)?.url;
    safe_address(url).then(|| url.clone())
}
pub(super) fn safe_address(url: &str) -> bool {
    url.starts_with("https://") && !url.contains(['"', '\'', '`', '<', '>'])
}
/// The sources of an answer as its card names them: each site once, with the
/// first of its pages. A page that is not safe to open is left out.
pub(super) fn card_sources(pages: &[(String, String)]) -> Vec<(String, String)> {
    let mut sites: Vec<(String, String)> = Vec::new();
    for (url, _) in pages.iter().filter(|p| safe_address(&p.0)) {
        let site = voice::research::domain(url);
        if !site.is_empty() && !sites.iter().any(|s| s.0 == site) {
            sites.push((site, url.clone()))
        }
    }
    sites
}

#[test]
fn a_card_names_each_safe_site_once() {
    let page = |url: &str| (url.to_owned(), "Title".to_owned());
    let sites = card_sources(&[
        page("https://www.example.com/a"),
        page("https://example.com/b"),
        page("http://plain.example/"),
        page("https://x.example/\"calc"),
        page("https://docs.example.org/c"),
    ]);
    assert_eq!(
        sites,
        [
            ("example.com".into(), "https://www.example.com/a".into()),
            (
                "docs.example.org".into(),
                "https://docs.example.org/c".into()
            ),
        ]
    );
}

#[test]
fn a_source_opens_only_as_a_listed_https_page() {
    let report = "# T\n\nGas costs less [1].\n\n## Sources\n1. [State office](https://energy.example/gas?a=1%20b)\n2. [Old](http://plain.example/)\n3. [Odd](https://x.example/\"calc)\n\n---\n_Researched 18 December 2026_";
    assert_eq!(
        source_address(report, "1").as_deref(),
        Some("https://energy.example/gas?a=1%20b")
    );
    for n in ["0", "2", "3", "4", "-1", "https://evil.example", ""] {
        assert_eq!(source_address(report, n), None, "{n}");
    }
    assert_eq!(source_address("See [1](https://loose.example).", "1"), None);
}

impl App {
    pub fn request_answers(&mut self) {
        self.ui.reader_generation = self.ui.reader_generation.wrapping_add(1);
        let token = self.ui.reader_generation;
        if self.ui.tab != PAGE || !self.ui.visible() {
            return;
        }
        let Some(store) = self.bar.shelf.store.as_ref() else {
            self.ui.send(
                json!({"reader":{"rows":[],"message":"The local Shelf could not be opened."}}),
            );
            return;
        };
        let notes: Vec<_> = store.rows().filter(|a| native(a)).cloned().collect();
        let root = store.root().to_owned();
        self.bar.shelf.spawn(move |tx| {
            let turns = notes.iter().map(|a| load(&root, a)).collect();
            let _ = tx.send(shelf::Ready::Answers(token, turns));
        });
    }

    pub fn answer_action(&mut self, id: u64, action: &str, route: &str) -> &'static str {
        if self.ui.tab != PAGE || !self.bar.writable {
            return "Open Ask history to use this action.";
        }
        let Some(a) = self.bar.shelf.get(id).filter(|a| native(a)) else {
            return "Answer no longer available.";
        };
        if action == "star" || action == "delete" {
            let store = self.bar.shelf.store.as_mut().unwrap();
            let result = if action == "star" {
                store.edit(id, |a| a.pinned = !a.pinned)
            } else {
                store.delete(id)
            };
            if !matches!(result, Ok(true)) {
                return "Couldn’t update the Shelf.";
            }
            if action == "delete" {
                self.bar.shelf.drop_preview();
            }
            self.shelf_changed();
            return if action == "delete" {
                "Removed from history and Shelf."
            } else {
                ""
            };
        }
        let Some(t) = self.ui.turns.iter().find(|t| t.id == a.id) else {
            return "Select the answer again.";
        };
        if t.partial {
            return "The complete answer is unavailable.";
        }
        match action {
            "copy" => {
                if clipboard::text(self.search.hwnd(), &t.answer).is_ok() {
                    "Answer copied."
                } else {
                    "Clipboard busy. Try again."
                }
            }
            "note" => {
                if t.answer.chars().count() > 8000 {
                    return "This answer exceeds the 8,000 character note limit.";
                }
                if self.notebook.edit(0, t.answer.clone(), 0, false, false) {
                    self.ui.dirty = true;
                    "Saved in Notes & Alerts."
                } else {
                    "Couldn’t save the note. Check the notes limit."
                }
            }
            // The page names a source by its number. The address comes from the
            // saved report, and only a web address is handed to the browser.
            "source" => match source_address(&t.answer, route) {
                Some(url) if native::launch(&url, "") => "",
                Some(_) => "Couldn’t open your browser.",
                None => "That source is not in this report.",
            },
            "continue" => {
                let prefs = &self.bar.prefs;
                let cloud = prefs.voice_mode == VoiceMode::Cloud;
                let expected = if cloud {
                    "OpenRouter"
                } else {
                    prefs.local_llm_url.as_str()
                };
                if expected != route {
                    return "Provider changed. Review the destination again.";
                }
                if !cloud && prefs.local_llm_mode == LocalLlmMode::Off {
                    return "Enable a local server in Voice & Assistant first.";
                }
                if self.continue_answer(id, t.question.clone(), t.answer.clone()) {
                    "Listening. Press Ask again to finish."
                } else {
                    "Finish any active recording and check Voice & Assistant."
                }
            }
            _ => "Unknown history action.",
        }
    }
}

#[test]
fn long_questions_and_linked_turns_survive_restart() {
    let path = std::env::temp_dir().join(format!(
        "sable-turns-{}-{}",
        std::process::id(),
        artifacts::now_ms()
    ));
    let store = artifacts::Store::open(&path, storage::save).unwrap();
    let q = "How should I check this? ".repeat(16);
    let body = "A long answer. ".repeat(120);
    let first = store.writer().note(&q, &body).unwrap();
    let second = store
        .writer()
        .answer("Why?", "Because.", Some(first.id))
        .unwrap();
    let mut store = artifacts::Store::open(&path, storage::save).unwrap();
    store.edit(first.id, |a| a.pinned = true).unwrap();
    let mut store = artifacts::Store::open(&path, storage::save).unwrap();
    assert_eq!(store.rows().filter(|a| native(a)).count(), 2);
    let t = load(&path, store.get(first.id).unwrap());
    assert!(t.starred && !t.partial);
    assert_eq!(t.question, q.trim());
    assert_eq!(t.answer, body);
    assert_eq!(load(&path, &second).parent, Some(first.id));
    store.delete(first.id).unwrap();
    assert!(load(&path, &first).partial);
    assert_eq!(load(&path, &second).answer, "Because.");
    assert!(path.starts_with(std::env::temp_dir()));
    std::fs::remove_dir_all(path).unwrap();
}
