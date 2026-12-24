//! The line at the foot about a job that changes files: what it does, how far
//! it is, and the one or two things that can be done about it. Whoever owns
//! the window says what stands in it, and hears of a press as [`Want::Step`].
use crate::{
    layout::{Layout, FOOT, INSET},
    Files, Rect, Spot, Want,
};
use render::TABULAR;

/// What can be done about a job, by a button in its line or on its sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Cancel,
    /// Take back what was done, or do it again.
    Turn,
    /// Show what it asks.
    Decide,
    /// Show what was not done, and why.
    See,
    /// Try again what was not done.
    Again,
    /// Bring the program to the front that has this file open, by its place
    /// among those that are told.
    Holder(usize),
    /// It was read, and goes.
    Close,
    /// Show the job that is in the way of this one.
    Other,
}
/// A job as the window shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doing {
    pub number: u128,
    pub what: String,
    /// How far it is, how fast and how long. It changes all the time.
    pub far: String,
    /// From nought to one, while that is known.
    pub share: Option<f32>,
    pub steps: Vec<(Step, String)>,
    /// Somebody has to read it.
    pub loud: bool,
}
/// Where the parts of the line are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Line {
    pub at: Rect,
    pub what: Rect,
    pub far: Rect,
    pub bar: Option<Rect>,
}

pub(crate) const WORDS: f32 = 12.;
const BAR: f32 = 96.;
const BETWEEN: f32 = 12.;
/// The figures change all the time. The room they have grows in steps this
/// wide, so that nothing beside them trembles.
const GRAIN: f32 = 48.;
/// What the words of the folder keep at the left. With less they are left out.
const LEAST: f32 = 120.;

/// So many letters of a name are left at least, to know it by.
const TOLD_BY: usize = 12;
/// The words in so much room. A long name in them gives way in its middle, for
/// what is said about the file matters more. Nothing where all of it fits, or
/// where there is no name.
pub(crate) fn fitted(text: &str, room: f32, wide: impl Fn(&str) -> f32) -> Option<String> {
    if wide(text) <= room {
        return None;
    }
    // Between “ and ”. Of several names the longest.
    let names = text.match_indices('“').filter_map(|(i, sign)| {
        let from = i + sign.len();
        Some((from, from + text[from..].find('”')?))
    });
    let (from, to) = names.max_by_key(|(from, to)| to - from)?;
    let name: Vec<char> = text[from..to].chars().collect();
    let with = |letters: usize| {
        let tail = letters * 2 / 5;
        let (head, tail) = (&name[..letters - tail], &name[name.len() - tail..]);
        let part = |all: &[char]| all.iter().collect::<String>();
        let (before, after) = (&text[..from], &text[to..]);
        format!("{before}{}…{}{after}", part(head), part(tail))
    };
    let (mut few, mut many) = (TOLD_BY, name.len());
    if many <= few {
        return None;
    }
    while many - few > 1 {
        let half = (few + many) / 2;
        match wide(&with(half)) <= room {
            true => few = half,
            false => many = half,
        }
    }
    Some(with(few))
}

impl Files {
    pub fn doing(&self) -> Option<&Doing> {
        self.doing.as_ref()
    }
    /// Show another state of the job, another one, or none. True where that
    /// is to be seen.
    pub fn set_doing(&mut self, doing: Option<Doing>) -> bool {
        let new = self.doing != doing;
        self.doing = doing;
        if new && self.part == crate::Part::Foot && self.doing.is_none() {
            // Its button is gone from under the keyboard.
            self.part = crate::Part::List
        }
        new
    }
    pub(crate) fn step_of(&mut self, step: Step) {
        if let Some(d) = &self.doing {
            let number = d.number;
            self.want(Want::Step(number, step))
        }
    }
    pub(crate) fn lay_doing(&self, l: &mut Layout) {
        let Some(d) = &self.doing else { return };
        let r = &self.renderer;
        let foot = l.foot;
        let from = l.panes.first().map_or(l.side.right(), |p| p.sheet.x) + INSET;
        let right = foot.right() - 8. - 4.;
        let y = foot.y;
        let mut x = right;
        for (step, name) in d.steps.iter().rev() {
            let w = r.line_width(name, WORDS, 1).ceil() + 20.;
            x -= w;
            let at = Rect::new(x, y + 1., w, FOOT - 4.);
            l.add(Spot::Doing(*step), at, name.as_str());
            x -= 4.
        }
        let end = x - BETWEEN + 4.;
        let mut line = Line::default();
        let mut x = end;
        if !d.far.is_empty() {
            let w = r.line_width(&d.far, WORDS, TABULAR);
            let w = (w / GRAIN).ceil() * GRAIN;
            // Why it waits may be long. What it is about has its part too.
            let part = if d.share.is_some() { 1. } else { 0.6 };
            let w = w.min(((end - from) * part).max(0.));
            x -= w;
            line.far = Rect::new(x, y, w, FOOT - 2.);
            x -= BETWEEN
        }
        // What it is about says more than how it looks.
        if d.share.is_some() && x - BAR - from > 140. {
            x -= BAR;
            line.bar = Some(Rect::new(x, y, BAR, FOOT - 2.));
            x -= BETWEEN
        }
        let w = r.line_width(&d.what, WORDS, 0).ceil() + 1.;
        let w = w.min((x - from).max(0.));
        line.what = Rect::new(x - w, y, w, FOOT - 2.);
        line.at = Rect::new(x - w, y, right - (x - w), FOOT);
        l.doing = Some(line)
    }
    /// How far the words about the folder may go. None where they have no
    /// room at all beside a job.
    pub(crate) fn foot_ends(&self, from: f32, right: f32) -> Option<f32> {
        match &self.layout.doing {
            Some(line) => {
                let end = line.at.x - 24.;
                (end - from >= LEAST).then_some(end)
            }
            None => Some(right),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_name_gives_way_and_the_reason_stays() {
        let wide = |text: &str| text.chars().count() as f32;
        let text = "“Annual report 2025, final version.docx” is left. Word is using it";
        assert_eq!(fitted(text, 80., wide), None);
        let short = fitted(text, 48., wide).unwrap();
        assert_eq!(short, "“Annual repor…on.docx” is left. Word is using it");
        // Some of it is always there, and then the end of the words goes.
        let least = fitted(text, 20., wide).unwrap();
        assert!(least.starts_with("“Annual r…docx” is left"), "{least}");
        // The longer one of two, and no letter is cut in half.
        let two = "Moving “a.txt” to “ä🙂ööööööööööööööööööööö”";
        let short = fitted(two, 40., wide).unwrap();
        assert!(short.starts_with("Moving “a.txt” to “ä🙂ö") && wide(&short) <= 40.);
        for plain in [
            "Copying 1,204 files to Archive",
            "“a.txt” copied",
            "“no end",
        ] {
            assert_eq!(fitted(plain, 5., wide), None)
        }
    }
}
