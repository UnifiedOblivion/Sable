//! A verdict can confirm different wording. A concrete discrepancy
//! requires a replacement that passes the same checks as a first draft.
use super::{changes::Changes, concern, REVIEW, VERDICT};
use serde_json::{json, Value};

pub(crate) struct Review {
    soft: bool,
    changes: Changes,
}
impl Review {
    pub fn new(source: &str, draft: &str, reason: &str) -> Self {
        Self {
            soft: reason == "Check the facts",
            changes: concern(source, draft, reason),
        }
    }
    pub fn request(
        &self,
        source: &str,
        rewrite: &str,
        style: &str,
        wish: &str,
    ) -> (&'static str, Value, usize) {
        // Repeating excerpts can obscure the clauses between them. Keep
        // the full source once and point to the relevant sentence instead.
        let clues = if self.soft
            && self.changes.message.len() > 1024
            && !self.changes.by_sentence.is_empty()
        {
            &self.changes.by_sentence
        } else {
            &self.changes.message
        };
        let data =
            json!({"source":source,"rewrite":rewrite,"style":style,"wish":wish,"concern":clues});
        if self.soft {
            (VERDICT, data, 100)
        } else {
            (
                REVIEW,
                data,
                (source.chars().count() + 300).clamp(600, 16_384),
            )
        }
    }
    pub fn answer(&self, draft: &str, response: &str) -> Option<String> {
        if self.soft {
            // The explanation is never a replacement, even if it quotes the text.
            let line = response.trim();
            return (line.lines().count() == 1
                && line.split_whitespace().next_back() == Some("PASS")
                && !line.contains("REJECT"))
            .then(|| draft.to_owned());
        }
        (!matches!(response.trim(), "OK" | "PASS" | "REJECT")).then(|| response.to_owned())
    }
    pub fn accepts(&self, source: &str, revision: &str) -> bool {
        self.soft || self.changes.covers(&concern(source, revision, ""))
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_comparisons_keep_the_full_source_once() {
        let context =
            "The painter worked on the north wall of the building until the sun went down, "
                .repeat(10);
        let source = format!("Call me. {context}then packed his brushes.");
        let draft = format!("Call me. {context}then gathered his equipment.");
        let review = Review::new(&source, &draft, "Check the facts");
        let (_, data, _) = review.request(&source, &draft, "Default", "");
        assert_eq!(data["source"], source);
        let clues = data["concern"].as_str().unwrap();
        assert!(
            clues.contains("source sentence 2")
                && clues.contains("brushes")
                && clues.contains("equipment"),
            "{clues}"
        );
        assert!(!clues.contains("north wall"));
    }

    #[test]
    fn a_verdict_never_supplies_new_words() {
        let s = "Please take a seat.";
        let draft = "Please sit down.";
        let check = Review::new(s, draft, "Check the facts");
        assert_eq!(
            check.answer(draft, "faithful PASS").as_deref(),
            Some(draft)
        );
        for answer in [
            "REJECT",
            "OK",
            "PASS\nextra",
            "REJECT PASS",
            "Total loss BYPASS",
            s,
            "",
        ] {
            assert_eq!(check.answer(draft, answer), None);
        }
        let hard = Review::new(
            "Ask Mel on Monday.",
            "Ask Mel on Sunday.",
            "Keep dates and deadlines unchanged",
        );
        for answer in ["OK", "PASS", "REJECT"] {
            assert_eq!(hard.answer("Ask Mel on Sunday.", answer), None);
        }
    }
}
