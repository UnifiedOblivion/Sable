//! LocalAgreement-2. The decoder may reconsider its suffix. Only the common
//! prefix of two successive hypotheses advances the stable word boundary.
use crate::{cleanup, context::ScreenContext};
use platform_win::preferences::CleanupStyle;

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub committed: String,
    pub tentative: String,
    /// Half-open word ranges in the new display text. The host timestamps
    /// them on presentation, not when the decoder thread scheduled the update.
    pub edits: Vec<(usize, usize)>,
    pub fresh: usize,
}

#[derive(Default)]
pub struct Stabilizer {
    previous: Vec<String>,
    stable: Vec<String>,
    display: String,
    committed: usize,
}

fn edits(old: &str, new: &str) -> Vec<(usize, usize)> {
    let a: Vec<_> = old.split_whitespace().collect();
    let b: Vec<_> = new.split_whitespace().collect();
    let mut spans = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            i += 1;
            j += 1;
            continue;
        }
        let start = j;
        // Find the nearest shared word after a replacement/insertion/deletion.
        let next = (0..=(a.len() - i).min(8))
            .flat_map(|x| (0..=(b.len() - j).min(8)).map(move |y| (x, y)))
            .filter(|&(x, y)| i + x < a.len() && j + y < b.len() && a[i + x] == b[j + y])
            .min_by_key(|(x, y)| x + y);
        if let Some((x, y)) = next {
            i += x;
            j += y
        } else {
            i += 1;
            j += 1
        }
        spans.push((start, j.max(start + 1)));
    }
    if i < a.len() && !b.is_empty() {
        spans.push((b.len() - 1, b.len()))
    }
    spans
}

impl Stabilizer {
    pub fn update(&mut self, raw: &str, style: CleanupStyle, screen: &ScreenContext) -> Frame {
        self.observe(raw);
        self.restyle(style, screen)
    }
    fn observe(&mut self, raw: &str) {
        let words: Vec<_> = raw.split_whitespace().map(String::from).collect();
        let common = self
            .previous
            .iter()
            .zip(&words)
            .take_while(|(a, b)| a == b)
            .count();
        // A provider may revise even a previously repeated word.
        self.stable = words[..common].to_vec();
        self.previous = words;
    }
    /// Retain the recognizer's words so rules can be changed while speaking.
    /// If the committed boundary splits a phrase, show that phrase as tentative.
    pub fn dictation(
        &mut self,
        raw: Option<&str>,
        style: CleanupStyle,
        screen: &ScreenContext,
        prefs: &platform_win::preferences::Preferences,
    ) -> Frame {
        if let Some(raw) = raw {
            self.observe(raw);
        }
        if style == CleanupStyle::Raw {
            return self.restyle(style, screen);
        }
        let full = cleanup::dictation_so_far(&self.previous.join(" "), style, screen, prefs);
        if self.previous.len() == self.stable.len() {
            return self.present(full, String::new());
        }
        let partial = cleanup::dictation_so_far(&self.stable.join(" "), style, screen, prefs);
        let mut split = 0;
        for (a, b) in full.split_whitespace().zip(partial.split_whitespace()) {
            if a != b {
                break;
            }
            split = full.len() - full[split..].trim_start().len() + a.len();
        }
        self.present(full[..split].to_string(), full[split..].trim_start().into())
    }
    pub fn restyle(&mut self, style: CleanupStyle, screen: &ScreenContext) -> Frame {
        let committed = cleanup::format(&self.stable.join(" "), style, screen);
        let tentative = self
            .previous
            .get(self.stable.len()..)
            .unwrap_or_default()
            .join(" ");
        let tentative = if style == CleanupStyle::Raw {
            tentative
        } else {
            cleanup::correct_terms(&tentative, &screen.terms)
        };
        self.present(committed, tentative)
    }
    pub fn finish(&mut self, final_text: &str) -> Frame {
        self.present(final_text.trim().into(), String::new())
    }
    fn present(&mut self, committed: String, tentative: String) -> Frame {
        let display = format!("{committed} {tentative}");
        let fresh = self.committed;
        self.committed = committed.split_whitespace().count();
        let edits = edits(&self.display, &display);
        self.display = display;
        Frame {
            committed,
            tentative,
            edits,
            fresh,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_words_are_replaced_when_a_provider_revises_them() {
        let mut stream = Stabilizer::default();
        let sc = ScreenContext::default();
        for _ in 0..2 {
            stream.update("five old words", CleanupStyle::Raw, &sc);
        }
        let revised = stream.update("five new words", CleanupStyle::Raw, &sc);
        assert_eq!(revised.committed, "five");
        assert_eq!(revised.tentative, "new words");
    }
    #[test]
    fn a_name_can_span_the_live_commit_boundary() {
        let mut flow = Stabilizer::default();
        let p = platform_win::preferences::Preferences::default();
        let sc = ScreenContext::default();
        flow.dictation(Some("open 11"), CleanupStyle::Clean, &sc, &p);
        let f = flow.dictation(Some("open 11 labs"), CleanupStyle::Clean, &sc, &p);
        assert_eq!(f.committed, "Open");
        assert_eq!(f.tentative, "ElevenLabs");
        let f = flow.dictation(None, CleanupStyle::Raw, &sc, &p);
        assert_eq!(f.committed, "open 11");
        assert_eq!(f.tentative, "labs");
    }
    #[test]
    fn two_observations_then_local_rewrite_and_final_diff() {
        let mut stream = Stabilizer::default();
        let sc = ScreenContext {
            terms: vec!["OpenRouter".into(), "useEffect".into()],
            ..Default::default()
        };
        let mut feed = |s: &str| stream.update(s, CleanupStyle::Clean, &sc);
        let first = feed("um the the open router comma use effect now");
        assert!(first.committed.is_empty());
        let second = feed("um the the open router comma use effect later");
        assert_eq!(second.committed, "The OpenRouter, useEffect");
        assert_eq!(second.tentative, "later");
        assert!(!second.edits.is_empty());
        let f = stream.finish("The OpenRouter, useEffect later.");
        assert_eq!(f.edits, [(3, 4)]);
        assert!(f.tentative.is_empty());
        assert_eq!(
            edits("one bad three four wrong", "one good three four right"),
            [(1, 2), (4, 5)]
        );
    }
}
