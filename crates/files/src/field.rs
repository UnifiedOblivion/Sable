//! A line of text to write in: the path box and the filter. Places in it are
//! counted in bytes and always stand between two letters as a person sees
//! them, so no key ever stops inside one.
use crate::{Key, Mods};
use std::{borrow::Cow, ops::Range};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    pub text: String,
    /// Where the next letter goes, and the other end of what is marked.
    pub caret: usize,
    pub mark: usize,
    /// How far the text is pushed to the left to keep the caret in view.
    pub shift: f32,
    /// What an input method is still putting together at the caret, and where
    /// in that it writes.
    made: (String, usize),
    past: Vec<(String, usize)>,
}
/// A field as it is seen while an input method is at work in it.
pub struct Seen<'a> {
    pub text: Cow<'a, str>,
    pub caret: usize,
    /// The part that is not written yet.
    pub made: Range<usize>,
}
/// What a key did to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Did {
    /// It is not a key of a field's.
    Nothing,
    Moved,
    Changed,
    Copy,
    Cut,
    Paste,
}
/// A letter that belongs to the one before it: an accent, a skin tone, a
/// joiner and what it joins.
fn joins(before: Option<char>, c: char) -> bool {
    let marks = matches!(c as u32,
        0x300..=0x36f | 0x483..=0x489 | 0x591..=0x5bd | 0x610..=0x61a | 0x64b..=0x65f
        | 0x93a..=0x94f | 0xe31 | 0xe34..=0xe3a | 0xe47..=0xe4e | 0x1ab0..=0x1aff
        | 0x1dc0..=0x1dff | 0x200d | 0x20d0..=0x20ff | 0xfe00..=0xfe0f | 0x1f3fb..=0x1f3ff
        | 0xe0020..=0xe007f);
    marks || before == Some('\u{200d}')
}
fn next(text: &str, at: usize) -> usize {
    let mut before = None;
    for (i, c) in text[at..].char_indices() {
        if i > 0 && !joins(before, c) {
            return at + i;
        }
        before = Some(c)
    }
    text.len()
}
fn previous(text: &str, at: usize) -> usize {
    let mut edge = 0;
    while edge < at {
        let to = next(text, edge);
        if to >= at {
            return edge;
        }
        edge = to
    }
    0
}
/// The begin of the word or of the part of a path before a place.
fn word_before(text: &str, at: usize) -> usize {
    let part = |c: char| c.is_whitespace() || "\\/.,-_".contains(c);
    let front = text[..at].trim_end_matches(part);
    front
        .char_indices()
        .rev()
        .find(|(_, c)| part(*c))
        .map_or(0, |(i, c)| i + c.len_utf8())
}
fn word_after(text: &str, at: usize) -> usize {
    let part = |c: char| c.is_whitespace() || "\\/.,-_".contains(c);
    let rest = text[at..].trim_start_matches(|c| !part(c));
    text.len() - rest.trim_start_matches(part).len()
}
impl Field {
    pub fn new(text: String) -> Self {
        Self {
            caret: text.len(),
            mark: 0,
            text,
            ..Default::default()
        }
    }
    /// The marked part, in order.
    pub fn marked(&self) -> Range<usize> {
        self.caret.min(self.mark)..self.caret.max(self.mark)
    }
    pub fn chosen(&self) -> &str {
        &self.text[self.marked()]
    }
    pub fn all(&mut self) {
        (self.mark, self.caret) = (0, self.text.len())
    }
    /// An input method puts letters together. They take the place of what is
    /// marked, and are written once it is done. Nothing ends it.
    pub fn compose(&mut self, text: &str, caret: usize) {
        if !text.is_empty() && !self.marked().is_empty() {
            self.write("")
        }
        let caret = (0..=caret.min(text.len())).rev();
        let caret = caret.into_iter().find(|i| text.is_char_boundary(*i));
        self.made = (text.into(), caret.unwrap_or(0))
    }
    pub fn seen(&self) -> Seen<'_> {
        let (made, at) = (&self.made.0, self.caret);
        if made.is_empty() {
            return Seen {
                text: Cow::Borrowed(&self.text),
                caret: at,
                made: at..at,
            };
        }
        Seen {
            text: [&self.text[..at], made, &self.text[at..]].concat().into(),
            caret: at + self.made.1,
            made: at..at + made.len(),
        }
    }
    fn go(&mut self, to: usize, keep: bool) {
        self.caret = to;
        if !keep {
            self.mark = to
        }
    }
    fn remember(&mut self) {
        if self.past.last().is_none_or(|(t, _)| *t != self.text) {
            self.past.push((self.text.clone(), self.caret))
        }
        if self.past.len() > 100 {
            self.past.remove(0);
        }
    }
    /// Put text in place of what is marked. Line ends become spaces.
    pub fn write(&mut self, new: &str) {
        self.remember();
        let new: String = new
            .trim_end_matches(['\r', '\n'])
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        let marked = self.marked();
        self.text.replace_range(marked.clone(), &new);
        self.go(marked.start + new.len(), false)
    }
    fn drop_to(&mut self, to: usize) {
        self.remember();
        if self.marked().is_empty() {
            self.mark = to
        }
        let marked = self.marked();
        self.text.replace_range(marked.clone(), "");
        self.go(marked.start, false)
    }
    pub fn key(&mut self, key: Key, m: Mods) -> Did {
        let old = self.text.len();
        let marked = self.marked();
        match key {
            Key::Left if m.alt => return Did::Nothing,
            Key::Right if m.alt => return Did::Nothing,
            Key::Left if !m.shift && !m.ctrl && !marked.is_empty() => self.go(marked.start, false),
            Key::Right if !m.shift && !m.ctrl && !marked.is_empty() => self.go(marked.end, false),
            Key::Left if m.ctrl => self.go(word_before(&self.text, self.caret), m.shift),
            Key::Right if m.ctrl => self.go(word_after(&self.text, self.caret), m.shift),
            Key::Left => self.go(previous(&self.text, self.caret), m.shift),
            Key::Right => self.go(next(&self.text, self.caret), m.shift),
            Key::Home => self.go(0, m.shift),
            Key::End => self.go(self.text.len(), m.shift),
            Key::Backspace => {
                let to = if m.ctrl {
                    word_before(&self.text, self.caret)
                } else {
                    previous(&self.text, self.caret)
                };
                self.drop_to(to);
                return Did::Changed;
            }
            Key::Delete => {
                let to = if m.ctrl {
                    word_after(&self.text, self.caret)
                } else {
                    next(&self.text, self.caret)
                };
                self.drop_to(to);
                return Did::Changed;
            }
            Key::Letter('A') if m.ctrl && !m.shift => self.all(),
            Key::Letter('C') if m.ctrl && !m.shift => return Did::Copy,
            Key::Letter('X') if m.ctrl && !m.shift => return Did::Cut,
            Key::Letter('V') if m.ctrl => return Did::Paste,
            Key::Letter('Z') if m.ctrl && !m.shift => {
                if let Some((text, caret)) = self.past.pop() {
                    self.text = text;
                    self.go(caret.min(self.text.len()), false)
                }
                return Did::Changed;
            }
            _ => return Did::Nothing,
        }
        debug_assert_eq!(old, self.text.len());
        Did::Moved
    }
    /// The word around a place, for a double click.
    pub fn word(&mut self, at: usize) {
        let part = |c: char| c.is_whitespace() || "\\/".contains(c);
        self.mark = self.text[..at].rfind(part).map_or(0, |i| {
            i + self.text[i..].chars().next().map_or(0, char::len_utf8)
        });
        self.caret = self.text[at..]
            .find(part)
            .map_or(self.text.len(), |i| at + i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Mods = Mods {
        ctrl: false,
        shift: false,
        alt: false,
    };
    const CTRL: Mods = Mods { ctrl: true, ..NONE };
    const SHIFT: Mods = Mods {
        shift: true,
        ..NONE
    };
    #[test]
    fn keys_never_stop_inside_a_letter() {
        let mut f = Field::new("a👩‍👩‍👧é".into());
        f.key(Key::End, NONE);
        let mut stops = vec![f.caret];
        while f.caret > 0 {
            f.key(Key::Left, NONE);
            stops.push(f.caret)
        }
        // The family is one letter, and so is an `e` with its accent.
        assert_eq!(stops.len(), 4);
        while f.caret < f.text.len() {
            f.key(Key::Right, NONE);
            assert!(stops.contains(&f.caret))
        }
        f.key(Key::Backspace, NONE);
        f.key(Key::Backspace, NONE);
        assert_eq!(f.text, "a")
    }
    #[test]
    fn a_path_is_edited_part_by_part() {
        let mut f = Field::new(r"C:\Users\Some One".into());
        assert_eq!(f.chosen(), f.text);
        f.key(Key::End, NONE);
        f.key(Key::Backspace, CTRL);
        assert_eq!(f.text, r"C:\Users\Some ");
        f.key(Key::Backspace, CTRL);
        assert_eq!(f.text, r"C:\Users\");
        f.write("Next\r\n");
        assert_eq!(f.text, r"C:\Users\Next");
        f.key(Key::Home, SHIFT);
        assert_eq!(f.chosen(), r"C:\Users\Next");
        f.write("D");
        assert_eq!((f.text.as_str(), f.caret), ("D", 1));
        f.key(Key::Letter('Z'), CTRL);
        assert_eq!(f.text, r"C:\Users\Next");
        f.word(5);
        assert_eq!(f.chosen(), "Users");
        assert_eq!(f.key(Key::Letter('V'), CTRL), Did::Paste);
        assert_eq!(f.key(Key::Enter, NONE), Did::Nothing)
    }
}
