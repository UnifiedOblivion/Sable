//! The few names that go to a transcription model with a take, so that it
//! writes "Obsidian" and not "obsidian" or "of Sidian".
//!
//! They leave the PC with the sound, and a switch in Settings keeps them here.
//! The host says what it knows in `Known`: the apps that are open and the
//! person's own dictionary. Apps that are closed, playlists, contacts, window
//! titles, documents and addresses have no place in it. A short list that fits
//! the moment helps. A long one makes a model write names that nobody said.

use std::collections::HashSet;

/// Most names in one request.
pub const MOST: usize = 40;

/// What the host knows, the likeliest first in each list. It holds what is
/// on somebody's PC, so it prints as numbers only and never reaches a log.
#[derive(Clone, Default)]
pub struct Known {
    /// Apps with a window open.
    pub open: Vec<String>,
    /// Words the person put in the dictionary, as they are written.
    pub own: Vec<String>,
}

impl std::fmt::Debug for Known {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { open, own } = self;
        write!(f, "Known({:?})", [open.len(), own.len()])
    }
}

/// The names for one take.
pub fn fitting(known: &Known) -> Vec<String> {
    // How many of each at most. What one leaves free the other one takes.
    let lists = [(&known.own, 16), (&known.open, 24)];
    let mut seen = HashSet::new();
    let mut names = Vec::new();
    let mut take = |list: &Vec<String>, most: usize, names: &mut Vec<String>| {
        let end = (names.len() + most).min(MOST);
        for name in list {
            if names.len() >= end {
                break;
            }
            if let Some(name) = fit(name).filter(|n| !seen.contains(&n.to_lowercase())) {
                seen.insert(name.to_lowercase());
                names.push(name);
            }
        }
    };
    for (list, most) in lists {
        take(list, most, &mut names);
    }
    for (list, _) in lists {
        take(list, MOST, &mut names);
    }
    names
}

/// A name a model can listen for: up to five words and 49 letters, which is
/// what ElevenLabs takes. A number in it is somebody's, so it stays here.
fn fit(name: &str) -> Option<String> {
    // The maker's marks and the version after a name are never said.
    let name = name.split(" (").next().unwrap_or_default();
    let name: String = name
        .chars()
        .filter(|c| !matches!(c, '™' | '®' | '©'))
        .collect();
    let words: Vec<&str> = name.split_whitespace().collect();
    // Those of every script.
    let digits = name.chars().filter(|c| c.is_numeric()).count();
    let good = |c: char| c.is_alphanumeric() || " .-+&'’!#".contains(c);
    let fits = (1..=5).contains(&words.len())
        && (2..=49).contains(&name.chars().count())
        && digits <= 2
        && name.chars().any(char::is_alphabetic)
        && name.chars().all(good);
    fits.then(|| words.join(" "))
}

/// Models that list `keyterms` at OpenRouter on 2026-12-23. The others answer
/// 400 to a request that has them.
const TAKE_NAMES: &[&str] = &[
    "microsoft/mai-transcribe-2",
    "elevenlabs/scribe-v2",
    "elevenlabs/scribe-v3",
    "mistralai/voxtral-small-transcribe",
    "mistralai/voxtral-mini-transcribe",
    "openai/gpt-transcribe",
    "openai/gpt-4o-transcribe",
    "openai/gpt-4o-mini-transcribe",
    "openai/whisper-1",
    "google/gemini-3.5-transcribe",
    "assemblyai/universal-3-5-pro",
    "assemblyai/universal-3-6-pro",
    "deepgram/nova-3",
];

pub(crate) fn takes(model: &str) -> bool {
    TAKE_NAMES.iter().any(|m| model.starts_with(m))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(name: &str, n: usize) -> Vec<String> {
        // Letters for numbers: a name with a number in it does not go.
        (0..n)
            .map(|i| {
                format!(
                    "{name} {}{}",
                    (b'a' + (i / 26) as u8) as char,
                    (b'a' + (i % 26) as u8) as char
                )
            })
            .collect()
    }

    #[test]
    fn a_take_gets_a_short_list_that_fits_it() {
        for (open, own, gives) in [
            (50, 100, (24, 16)),
            // What one leaves free the other one takes.
            (14, 100, (14, 26)),
            (50, 3, (37, 3)),
            (5, 3, (5, 3)),
            (0, 0, (0, 0)),
        ] {
            let known = Known {
                open: list("Open", open),
                own: list("Own", own),
            };
            let names = fitting(&known);
            let of = |what| names.iter().filter(|n| n.starts_with(what)).count();
            assert_eq!((of("Open"), of("Own")), gives);
            // The likeliest of each list, and none twice.
            assert!(open == 0 || names.contains(&"Open aa".into()));
            assert_eq!(names.iter().collect::<HashSet<_>>().len(), names.len());
            assert!(names.len() <= MOST);
        }
    }

    #[test]
    fn numbers_and_long_lines_stay_on_the_pc() {
        let known = Known {
            own: [
                "+49 170 5550134",
                "4111 1111",
                "Invoice 2026-118",
                "12",
                "x",
                "mail@example.org",
                "A whole sentence that somebody put in here once",
                "line\nbreak {json}",
                "Kubernetes",
                "kubernetes",
                "C++",
                "7-Zip",
                "R&D",
            ]
            .map(String::from)
            .to_vec(),
            open: vec![
                "Paint (64-bit) 11.2".into(),
                "Code™ Studio".into(),
                "日本語入力".into(),
            ],
        };
        assert_eq!(
            fitting(&known),
            [
                "Kubernetes",
                "C++",
                "7-Zip",
                "R&D",
                "Paint",
                "Code Studio",
                "日本語入力"
            ]
        );
        // Nothing of it can be printed by mistake.
        assert_eq!(format!("{known:?}"), "Known([3, 13])");
    }

    #[test]
    fn only_a_model_that_lists_names_gets_them() {
        assert!(takes(crate::http::DEFAULT_STT_MODEL) && takes("elevenlabs/scribe-v3"));
        assert!(takes("mistralai/voxtral-small-transcribe-3-1"));
        for none in [
            "cohere/transcribe-2",
            "openai/whisper-large-v3",
            "nvidia/parakeet-tdt-0.6b-v3",
            "",
        ] {
            assert!(!takes(none), "{none}");
        }
    }
}
