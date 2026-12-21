/// Changed words on both sides of an Edit review. Contains no source text.
/// Calculated once on arrival, so switching sides and painting are cheap.
#[derive(Default)]
pub struct ReviewMarks {
    original: Vec<bool>,
    revision: Vec<bool>,
    /// What each side is marked for, as the header says it.
    removed: String,
    added: String,
}

impl ReviewMarks {
    pub fn compare(original: &str, revision: &str) -> Self {
        let mut marks = Self::mark(original, revision);
        let note = |marks: &[bool], verb: &str| match marks.iter().filter(|m| **m).count() {
            0 => format!("Nothing {verb}"),
            1 => format!("1 word {verb}"),
            n => format!("{n} words {verb}"),
        };
        if !(marks.original.is_empty() && marks.revision.is_empty()) {
            marks.removed = note(&marks.original, "removed");
            marks.added = note(&marks.revision, "added");
        }
        marks
    }
    /// How many words this side loses or gains. Empty where the two texts
    /// were too far apart to compare.
    pub(super) fn note(&self, original: bool) -> &str {
        if original {
            &self.removed
        } else {
            &self.added
        }
    }
    fn mark(original: &str, revision: &str) -> Self {
        let a: Vec<_> = original.split_whitespace().collect();
        let b: Vec<_> = revision.split_whitespace().collect();
        let mut marks = Self {
            original: vec![false; a.len()],
            revision: vec![false; b.len()],
            ..Default::default()
        };
        // Strip shared ends before finding a longest common subsequence.
        // Even an edit deep in a long selection usually needs only a few cells.
        let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
        let (a, b) = (&a[prefix..], &b[prefix..]);
        let suffix = a
            .iter()
            .rev()
            .zip(b.iter().rev())
            .take_while(|(x, y)| x == y)
            .count();
        let (a, b) = (&a[..a.len() - suffix], &b[..b.len() - suffix]);
        let stride = b.len() + 1;
        let cells = (a.len() + 1).saturating_mul(stride);
        // Always allow comparing the full texts. Skip marks for a large rewrite
        // instead of delaying the review or guessing which words correspond.
        if cells > 256 * 1024 {
            return Self::default();
        }
        let mut lengths = vec![0u16; cells];
        for (i, x) in a.iter().enumerate() {
            for (j, y) in b.iter().enumerate() {
                let k = (i + 1) * stride + j + 1;
                lengths[k] = if x == y {
                    lengths[k - stride - 1] + 1
                } else {
                    lengths[k - 1].max(lengths[k - stride])
                };
            }
        }
        let (mut i, mut j) = (a.len(), b.len());
        while i > 0 || j > 0 {
            let k = i * stride + j;
            if i > 0 && j > 0 && a[i - 1] == b[j - 1] {
                i -= 1;
                j -= 1;
            } else if i > 0 && (j == 0 || lengths[k - stride] >= lengths[k - 1]) {
                i -= 1;
                marks.original[prefix + i] = true;
            } else {
                j -= 1;
                marks.revision[prefix + j] = true;
            }
        }
        marks
    }

    // A token wider than the whole strip can wrap into multiple pieces.
    // Skip that side's highlights if word indices no longer correspond.
    pub(super) fn check_wrap(&mut self, original: bool, lines: &[String]) {
        let marks = if original {
            &mut self.original
        } else {
            &mut self.revision
        };
        if marks.len()
            != lines
                .iter()
                .map(|s| s.split_whitespace().count())
                .sum::<usize>()
        {
            marks.clear()
        }
    }

    pub(super) fn words(&self, original: bool) -> &[bool] {
        if original {
            &self.original
        } else {
            &self.revision
        }
    }
}

#[test]
fn review_marks_follow_edits_in_both_directions() {
    let m = ReviewMarks::compare("Please ship on May 12 today", "Ship on May 14 today please");
    assert_eq!(m.original, [true, true, false, false, true, false]);
    assert_eq!(m.revision, [true, false, false, true, false, true]);
    assert_eq!(
        (m.note(true), m.note(false)),
        ("3 words removed", "3 words added")
    );
    let m = ReviewMarks::compare("hello\nthere", "hello there");
    assert_eq!(m.original, [false, false]);
    assert_eq!(m.revision, [false, false]);
    let m = ReviewMarks::compare("text", "");
    assert_eq!(m.original, [true]);
    assert!(m.revision.is_empty());
    let m = ReviewMarks::compare(&"a ".repeat(700), &"b ".repeat(700));
    assert!(m.original.is_empty() && m.revision.is_empty());
}
