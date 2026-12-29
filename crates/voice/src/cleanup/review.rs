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
        let data = json!({"source":source,"rewrite":rewrite,"style":style,"wish":wish,"concern":self.changes.message});
        if self.soft {
            (VERDICT, data, 12)
        } else {
            (
                REVIEW,
                data,
                (source.chars().count() + 300).clamp(600, 16_384),
            )
        }
    }
    pub fn answer(&self, draft: &str, response: &str, _edit: bool) -> Option<String> {
        if self.soft {
            return (response.trim() == "SAME").then(|| draft.to_owned());
        }
        (!matches!(response.trim(), "OK" | "SAME" | "DIFFERENT")).then(|| response.to_owned())
    }
    pub fn accepts(&self, source: &str, revision: &str) -> bool {
        self.soft || self.changes.covers(&concern(source, revision, ""))
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_verdict_never_supplies_new_words() {
        let s = "Please take a seat.";
        let draft = "Please sit down.";
        let check = Review::new(s, draft, "Check the facts");
        assert_eq!(check.answer(draft, "SAME", false).as_deref(), Some(draft));
        for answer in ["DIFFERENT", "OK", "SAME\nextra", "Same.", s, ""] {
            assert_eq!(check.answer(draft, answer, false), None);
        }
        let hard = Review::new(
            "Ask Mel on Monday.",
            "Ask Mel on Sunday.",
            "Keep dates and deadlines unchanged",
        );
        for answer in ["OK", "SAME", "DIFFERENT"] {
            assert_eq!(hard.answer("Ask Mel on Sunday.", answer, true), None);
        }
    }
}
