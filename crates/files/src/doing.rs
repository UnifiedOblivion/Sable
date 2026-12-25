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
    /// Show the next of those that wait to be read.
    More,
    /// Go where the person can go on from here.
    Way,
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
    /// Where they have no room beside another job, this stands for those that
    /// are about the job itself.
    pub brief: Option<(Step, String)>,
    /// Somebody has to read it.
    pub loud: bool,
}
impl Doing {
    /// How far it is, and in short without how fast and how long.
    pub(crate) fn how_far(&self, short: bool) -> &str {
        match self.far.split_once(", ") {
            Some((first, _)) if short => first,
            _ => &self.far,
        }
    }
    /// Its buttons, or those for little room.
    pub(crate) fn buttons(&self, brief: bool) -> Vec<&(Step, String)> {
        let Some(one) = self.brief.as_ref().filter(|_| brief) else {
            return self.steps.iter().collect();
        };
        let stays = |s: &&(Step, String)| matches!(s.0, Step::More | Step::Close);
        let mut all: Vec<_> = self.steps.iter().filter(stays).collect();
        let at = all.iter().position(|s| s.0 == Step::Close);
        all.insert(at.unwrap_or(all.len()), one);
        all
    }
}
/// Where the parts of the line are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Line {
    pub at: Rect,
    pub what: Rect,
    pub far: Rect,
    /// There is only room for the first of the figures, and for few buttons.
    pub short: bool,
    pub brief: bool,
    pub bar: Option<Rect>,
}

pub(crate) const WORDS: f32 = 12.;
const BAR: f32 = 96.;
const BETWEEN: f32 = 12.;
/// Between two jobs.
const APART: f32 = 24.;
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
    /// What stands before it: another job, that came to its end or calls for
    /// somebody while this one goes on.
    pub fn also(&self) -> Option<&Doing> {
        self.also.as_ref()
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
    /// The same for what stands before it.
    pub fn set_also(&mut self, also: Option<Doing>) -> bool {
        let new = self.also != also;
        self.also = also;
        new
    }
    pub(crate) fn step_of(&mut self, step: Step, also: bool) {
        let d = if also { &self.also } else { &self.doing };
        if let Some(d) = d {
            let number = d.number;
            self.want(Want::Step(number, step))
        }
    }
    pub(crate) fn lay_doing(&self, l: &mut Layout) {
        let from = l.panes.first().map_or(l.side.right(), |p| p.sheet.x) + INSET;
        let right = l.foot.right() - 8. - 4.;
        let Some(d) = &self.doing else { return };
        // The one that goes on stays where it is when another one comes and
        // goes. Each has half of the room, and what the other one leaves.
        let room = right - from;
        let part = self.also.as_ref().map_or(0., |also| {
            let wide = self.line_is_wide(also) + APART;
            wide.min(room / 2.)
        });
        let line = self.lay_line(l, d, from + part, right, false);
        l.doing = Some(line);
        if let Some(also) = &self.also {
            let line = self.lay_line(l, also, from, line.at.x - APART, true);
            l.also = Some(line)
        }
    }
    /// How much room its buttons want, and a line that has no figures.
    fn steps_are_wide(&self, d: &Doing) -> f32 {
        let wide = |s: &(Step, String)| self.renderer.line_width(&s.1, WORDS, 1).ceil() + 24.;
        d.steps.iter().map(wide).sum()
    }
    fn line_is_wide(&self, d: &Doing) -> f32 {
        let what = self.renderer.line_width(&d.what, WORDS, 0).ceil() + 1.;
        what + BETWEEN - 4. + self.steps_are_wide(d)
    }
    fn lay_line(&self, l: &mut Layout, d: &Doing, from: f32, right: f32, also: bool) -> Line {
        let r = &self.renderer;
        let y = l.foot.y;
        let mut x = right;
        let mut line = Line {
            brief: also && right - from - self.steps_are_wide(d) < LEAST,
            ..Default::default()
        };
        for (step, name) in d.buttons(line.brief).into_iter().rev() {
            let w = r.line_width(name, WORDS, 1).ceil() + 20.;
            x -= w;
            let at = Rect::new(x, y + 1., w, FOOT - 4.);
            let spot = match also {
                true => Spot::Also(*step),
                false => Spot::Doing(*step),
            };
            l.add(spot, at, name.as_str());
            x -= 4.
        }
        let end = x - BETWEEN + 4.;
        let mut x = end;
        let far = r.line_width(&d.far, WORDS, TABULAR);
        // What somebody has to read comes whole before any figures.
        let what = r.line_width(&d.what, WORDS, 0).ceil() + 1.;
        let fits = (far / GRAIN).ceil() * GRAIN + BETWEEN + what <= end - from;
        if !d.far.is_empty() && (fits || !d.loud) {
            let mut w = far;
            // How far it is says more than how fast and how long.
            line.short = d.share.is_some() && w > (end - from) * 0.6;
            if line.short {
                w = r.line_width(d.how_far(true), WORDS, TABULAR)
            }
            // Why it waits may be long. What it is about has its part too.
            let part = if d.share.is_some() { 1. } else { 0.6 };
            let w = (w / GRAIN).ceil() * GRAIN;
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
        let w = what.min((x - from).max(0.));
        line.what = Rect::new(x - w, y, w, FOOT - 2.);
        line.at = Rect::new(x - w, y, right - (x - w), FOOT);
        line
    }
    /// How far the words about the folder may go. None where they have no
    /// room at all beside a job.
    pub(crate) fn foot_ends(&self, from: f32, right: f32) -> Option<f32> {
        match self.layout.also.as_ref().or(self.layout.doing.as_ref()) {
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
