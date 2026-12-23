//! How much room words take. Rows are set out before they are drawn, so what
//! they hold has to be known ahead of the canvas.
use super::*;

/// The letters that are measured, in the order of their codes.
const PLAIN: &str = concat!(
    " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`",
    "abcdefghijklmnopqrstuvwxyz{|}~"
);
const MEASURED: usize = PLAIN.len();
/// What any other letter counts as, and all of them before they are measured.
const AVERAGE: f32 = 0.54;
/// Heavier letters are this much wider.
const HEAVY: f32 = 1.06;

/// How wide each letter is at a size of one.
pub(super) struct Letters {
    wide: [f32; MEASURED],
    known: bool,
}
impl Default for Letters {
    fn default() -> Self {
        Self {
            wide: [AVERAGE; MEASURED],
            known: false,
        }
    }
}
impl Letters {
    fn of(&self, letter: char) -> f32 {
        let place = (letter as usize).wrapping_sub(b' ' as usize);
        self.wide.get(place).copied().unwrap_or(AVERAGE)
    }
    fn width(&self, text: &str, size: f32, weight: u8) -> f32 {
        let heavy = if weight > 0 { HEAVY } else { 1. };
        text.chars().map(|l| self.of(l)).sum::<f32>() * size * heavy
    }
    /// How many lines `text` takes, broken between words. The first line may
    /// have less room than the rest.
    pub fn lines(&self, text: &str, (size, weight): (f32, u8), (first, rest): (f32, f32)) -> u8 {
        let (mut lines, mut at, mut room) = (1u8, 0., first);
        for word in text.split_inclusive(' ') {
            let bare = self.width(word.trim_end(), size, weight);
            if at > 0. && at + bare > room {
                (lines, at, room) = (lines.saturating_add(1), 0., rest)
            }
            // A word longer than a line runs on over the next ones.
            while at + bare > room && room > 0. && lines < u8::MAX && bare > rest {
                (lines, at) = (lines + 1, at - room);
                room = rest
            }
            at += self.width(word, size, weight)
        }
        lines
    }
}
impl Side {
    /// Measure the letters once, and set the page out again with them.
    pub(super) fn learn(&mut self, r: &Renderer) {
        if self.letters.known {
            return;
        }
        let mut from = r.caret_x(PLAIN, 0);
        for (i, wide) in self.letters.wide.iter_mut().enumerate() {
            let to = r.caret_x(PLAIN, i + 1);
            (*wide, from) = ((to - from) / composer::LARGE, to)
        }
        self.letters.known = true;
        self.lay()
    }
}

#[test]
fn letters_measure_as_they_are_drawn() {
    let (r, _) = headless(16, 16).unwrap();
    let mut n = Side::default();
    n.learn(&r);
    for (text, size, weight) in [
        ("Review the migration", 13., 1),
        ("Work out why the export drops the last frame", 13., 1),
        ("May I run the migration on the local database?", 12., 0),
        ("MWmw illicit fjord 1,024.50 (GPU)", 13., 0),
    ] {
        let mut drawn = 0.;
        r.snapshot(8., 8., 1., |c| drawn = c.measure(text, size, weight))
            .unwrap();
        let ratio = n.letters.width(text, size, weight) / drawn;
        assert!((0.97..1.04).contains(&ratio), "{text}: {ratio}");
    }
    let lines = |text, room| n.letters.lines(text, (12., 0), (room, room));
    assert_eq!(lines("", 100.), 1);
    assert_eq!(lines("Two words", 200.), 1);
    assert_eq!(lines("Two words", 40.), 2);
    // One long word is broken where the line ends.
    assert!(lines(&"w".repeat(60), 100.) >= 4);
}
