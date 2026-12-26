//! The line at the foot about a job that changes files. It is as quiet as the
//! rest of the foot, unless somebody has to do something about it.
use super::{line, marks, Skin};
use crate::{
    doing::{fitted, Line as Place, WORDS},
    Doing, Files, Rect, Spot, Step,
};
use render::{mix, Canvas, Cut, InterfaceStyle, Line, TABULAR, WHITE};

impl Files {
    pub(super) fn draw_doing(&self, c: &Canvas, s: &Skin) {
        if let (Some(d), Some(l)) = (&self.doing, &self.layout.doing) {
            self.draw_line(c, s, d, l, Spot::Doing)
        }
        if let (Some(d), Some(l)) = (&self.also, &self.layout.also) {
            self.draw_line(c, s, d, l, Spot::Also)
        }
    }
    fn draw_line(&self, c: &Canvas, s: &Skin, d: &Doing, l: &Place, spot: fn(Step) -> Spot) {
        // On the line the words of the folder stand on.
        let y = l.at.y + l.at.h / 2. - 1.;
        let ink = if d.loud {
            WHITE
        } else {
            mix(s.quiet(), WHITE, 0.45)
        };
        let wide = |text: &str| self.renderer.line_width(text, WORDS, 0).ceil();
        let short = fitted(&d.what, l.what.w, wide);
        c.line_of(Line {
            // Once the name has given way, what is said begins with the reason.
            // And a short name that comes first is what one knows it by.
            cut: if short.is_some() || d.what.starts_with('“') {
                Cut::End
            } else {
                Cut::Middle
            },
            ..line(
                short.as_deref().unwrap_or(&d.what),
                l.what.x,
                y,
                l.what.w,
                WORDS,
                ink,
            )
        });
        if let (Some(at), Some(share)) = (l.bar, d.share) {
            draw_bar(c, s, at, share)
        }
        if l.far.w > 0. {
            c.line_of(Line {
                weight: TABULAR,
                ..line(d.how_far(l.short), l.far.x, y, l.far.w, WORDS, s.quiet())
            });
        }
        for (step, name) in d.buttons(l.brief) {
            let spot = spot(*step);
            let Some(at) = self.control(spot).map(|c| c.at) else {
                continue;
            };
            let a = match (self.pressed() == Some(spot), self.over == Some(spot)) {
                (true, _) => 0.18,
                (_, true) => 0.13,
                _ => 0.06,
            };
            marks::face(c, s, at, a);
            c.line_of(Line {
                weight: 1,
                ..line(name, at.x + 10., y, at.w, WORDS, WHITE)
            });
        }
    }
}
/// How far something is. Each style has its own, as for the room on a drive.
pub(super) fn draw_bar(c: &Canvas, s: &Skin, at: Rect, share: f32) {
    let share = share.clamp(0., 1.);
    let hue = match c.theme() {
        Some(t) => t.highlight,
        None => s.hue,
    };
    if s.is(InterfaceStyle::Dither) {
        let (cell, gap) = (c.snap(4.).max(c.px * 2.), c.snap(1.).max(c.px));
        let n = ((at.w + gap) / (cell + gap)) as usize;
        let lit = (share * n as f32) as usize;
        let (x, y) = (c.snap(at.x), c.snap(at.mid() - cell / 2.));
        for i in 0..n {
            let (ink, a) = if i < lit { (hue, 0.95) } else { (WHITE, 0.14) };
            c.fill(x + i as f32 * (cell + gap), y, cell, cell, 0., ink, a)
        }
        return;
    }
    let high = if s.is(InterfaceStyle::Focus) { 2. } else { 4. };
    let high = c.snap(high).max(c.px);
    let (x, y, w) = (c.snap(at.x), c.snap(at.mid() - high / 2.), c.snap(at.w));
    let r = if s.is(InterfaceStyle::Sable) {
        high / 2.
    } else {
        0.
    };
    c.fill(x, y, w, high, r, WHITE, 0.16);
    let ink = if s.is(InterfaceStyle::Focus) && c.theme().is_none() {
        mix(s.quiet(), WHITE, 0.5)
    } else {
        hue
    };
    let part = (w * share).max(high);
    if c.theme().is_some() {
        c.inked(false, || c.fill(x, y, part, high, r, ink, 1.))
    } else {
        c.fill(x, y, part, high, r, ink, 1.)
    }
}
