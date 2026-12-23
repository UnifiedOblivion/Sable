//! The drives and the network: bars, a ring whose grains flow from one drive
//! to the next, and a map with a cell for every part of a drive.
use super::*;

const RINGS: usize = 1;
const MAP: usize = 2;
/// The heights of the network's line, of a drive with its bar, and of what
/// stands over them.
const LINE: f32 = 32.;
const DRIVE: f32 = 44.;
const HEADER: f32 = 40.;
/// Seconds the grains take from one drive to the next.
const FLOW: f32 = 0.7;
/// A drive that is nearly full.
const FULL: f32 = 0.9;

#[derive(Clone, PartialEq)]
struct Drive {
    name: String,
    /// `132 GB`, the same with `free` after it, and `of 931 GB`.
    free: String,
    left: String,
    whole: String,
    used: f32,
}
#[derive(Default)]
pub struct Storage {
    /// None until the drives have been read.
    drives: Option<Vec<Drive>>,
    link: (String, String),
    /// The drive the ring stands for, the shares it is leaving, and how far
    /// the grains have come.
    shown: usize,
    was: [f32; 2],
    flow: f32,
    lit: Option<u8>,
    /// It stands for This PC, which speaks of its drives alone.
    pc: bool,
}
impl Storage {
    pub fn this_pc() -> Self {
        Self {
            pc: true,
            ..Self::default()
        }
    }
}
fn shares(d: &Drive) -> [f32; 2] {
    [d.used, 1. - d.used]
}
impl Storage {
    fn hue(&self, v: &View, d: &Drive) -> u32 {
        if d.used > FULL {
            readable(ROSE, v.p)
        } else {
            v.hue
        }
    }
    fn show(&mut self, at: usize) -> bool {
        let Some(drives) = &self.drives else {
            return false;
        };
        if at == self.shown || at >= drives.len() {
            return false;
        }
        self.was = shares(&drives[self.shown.min(drives.len() - 1)]);
        self.shown = at;
        self.flow = 0.;
        true
    }
    /// A drive as a line: its name, the share in use, what is left of the
    /// whole, and a bar. What is left is what it is asked for.
    fn line(&self, v: &View, d: &Drive, y: f32) {
        let right = v.at.right();
        let quiet = v.quiet();
        v.text(&d.name, M, y + 14., 40., (BODY, 1), WHITE);
        let x = M + v.wide(&d.name, (BODY, 1)) + 7.;
        v.text(
            &Percent::new(d.used),
            x,
            y + 14.,
            40.,
            (LABEL, 1 | TABULAR),
            quiet,
        );
        self.left(v, d, right, y + 14.);
        v.bar((M, y + 26., v.at.room(), 9.), d.used, self.hue(v, d))
    }
    /// `132 GB free of 931 GB`, up to `right`. What is left is what a drive
    /// is asked for, so it is the part in full ink.
    fn left(&self, v: &View, d: &Drive, right: f32, y: f32) {
        let of = v.wide(&d.whole, (LABEL, 1));
        v.right(&d.whole, right, y, of + 1., (LABEL, 1), v.quiet());
        let wide = v.wide(&d.left, (BODY, 1)) + 1.;
        v.right(&d.left, right - of - 5., y, wide, (BODY, 1), WHITE)
    }
    fn bars(&self, v: &View, drives: &[Drive]) {
        let at = v.at;
        if at.small() {
            return self.one(v, &drives[0]);
        }
        let mut y = 12.;
        if at.large() {
            let title = if self.pc {
                "This PC"
            } else {
                "Storage & Network"
            };
            v.text(title, M, 21., 200., (LABEL, 1), v.quiet());
            y = HEADER;
            v.rule(y - 4.);
            if !self.pc {
                v.pair(&self.link.0, &self.link.1, y + 15.);
                y += LINE;
                v.rule(y - 1.)
            }
        }
        let rows = (((at.h - y - 4.) / DRIVE) as usize).clamp(1, drives.len());
        // A few drives stand further apart where there is room for more.
        let step = ((at.h - y - 4.) / rows as f32).floor().clamp(DRIVE, 64.);
        if at.medium() {
            y = ((at.h - step * rows as f32) / 2.).round()
        }
        y += ((step - DRIVE) / 2.).round();
        for d in drives.iter().take(rows) {
            self.line(v, d, y);
            y += step
        }
    }
    /// One drive alone, for a small widget.
    fn one(&self, v: &View, d: &Drive) {
        let at = v.at;
        v.text(&d.name, M, M + 6., 60., (LABEL, 1), v.quiet());
        v.right(
            &Percent::new(d.used),
            at.right(),
            M + 6.,
            44.,
            (LABEL, 1 | TABULAR),
            v.quiet(),
        );
        self.free(v, d, (M, 46.), 28.);
        v.text("free", M, 90., at.room(), (LABEL, 1), v.quiet());
        v.bar((M, 120., at.room(), 12.), d.used, self.hue(v, d))
    }
    /// What is left, large, with its unit beside it.
    fn free(&self, v: &View, d: &Drive, (x, top): (f32, f32), height: f32) {
        let (figure, unit) = d.free.split_once(' ').unwrap_or((&d.free, ""));
        let right = v.figure(figure, x, top, height);
        v.text(
            unit,
            right + 6.,
            top + height - 5.,
            40.,
            (BODY, 1),
            v.quiet(),
        )
    }
    fn ring(&self, v: &View, drives: &[Drive], (x, y, outer): (f32, f32, f32)) {
        let d = &drives[self.shown.min(drives.len() - 1)];
        let inner = outer * 0.66;
        v.c.grain_ring(
            GrainRing {
                x,
                y,
                outer,
                inner,
                shares: &shares(d),
                from: (self.flow < 1.).then_some((&self.was[..], self.flow)),
                lit: None,
            },
            self.hue(v, d),
            v.p,
        );
        let text = Percent::new(d.used);
        let height = if outer > 80. { 28. } else { 21. };
        let wide = v.figure_width(&text, height);
        v.figure(
            &text,
            (x - wide / 2.).round(),
            (y - height / 2. - 6.).round(),
            height,
        );
        v.centre(
            &d.name,
            x - 30.,
            y + height / 2. + 8.,
            60.,
            (LABEL, 1),
            v.quiet(),
        )
    }
    fn rings(&self, v: &View, drives: &[Drive]) {
        let at = v.at;
        match at.size {
            WidgetSize::Small => self.ring(v, drives, (82., 82., 66.)),
            WidgetSize::Medium => {
                self.ring(v, drives, (82., 82., 66.));
                self.list(v, drives)
            }
            WidgetSize::Large => {
                self.ring(v, drives, (at.w / 2., 108., 92.));
                self.list(v, drives)
            }
        }
    }
    /// Where the rows of drives stand beside or under the ring or the map.
    fn rows(&self, at: &Plan) -> (f32, f32, f32, usize) {
        let count = self.drives.as_ref().map_or(0, Vec::len);
        if at.medium() {
            let count = count.min(4);
            let top = (at.h - count as f32 * 34.) / 2.;
            (160., top, at.w - 160. - 8., count)
        } else {
            let top = 216.;
            let room = ((at.h - top - 8.) / 34.) as usize;
            (8., top, at.w - 16., count.min(room))
        }
    }
    fn list(&self, v: &View, drives: &[Drive]) {
        let (x, top, w, count) = self.rows(&v.at);
        for (i, d) in drives.iter().take(count).enumerate() {
            let y = top + i as f32 * 34.;
            let action = Action::Drive(i as u8);
            v.lit(action, (x, y, w, 34.), 10.);
            let mid = y + 17.;
            let here = i == self.shown;
            let (ink, a) = if here {
                (self.hue(v, d), 1.)
            } else {
                (WHITE, 0.28)
            };
            v.c.fill(x + 8., mid - 7., 3., 14., 1.5, ink, a);
            v.text(&d.name, x + 20., mid, 36., (BODY, 1), WHITE);
            let right = x + w - 8.;
            let free = v.wide("free", (LABEL, 1)) + 1.;
            v.right("free", right, mid, free, (LABEL, 1), v.quiet());
            v.right(
                &d.free,
                right - free - 3.,
                mid,
                w - 60. - free,
                (BODY, 1 | TABULAR),
                WHITE,
            )
        }
    }
    /// A cell for every part of the drive. The ones in use are lit from the
    /// first, and the edge of them is where the drive is now.
    fn cells(&self, v: &View, d: &Drive, (x, y, w, h): Box4, pitch: f32) {
        let (c, p) = (v.c, v.p);
        let hue = self.hue(v, d);
        let pitch = c.grid(pitch);
        let (cols, rows) = ((w / pitch) as usize, (h / pitch) as usize);
        let count = (cols * rows) as f32;
        let head = d.used * count;
        // It fills by columns, as a shelf does.
        let place = |i: usize, j: usize| (i * rows + j) as f32;
        let near = |n: f32| 1. - ((head - n) / count.max(1.) * 1.6).clamp(0., 1.);
        if v.dither() {
            let rest = v.waiting();
            return c.print(x, y, (cols, rows), pitch, 1., |i, j| {
                let n = place(i, j);
                if n < head {
                    Tone::new(0.45 + 0.5 * near(n), hue)
                } else {
                    rest
                }
            });
        }
        let side = pitch - 2.;
        let r = if p.focus { 1. } else { 2.5 };
        for i in 0..cols {
            for j in 0..rows {
                let n = place(i, j);
                let (x, y) = (x + i as f32 * pitch, y + j as f32 * pitch);
                if n < head {
                    let light = if p.focus { 0.9 } else { 0.5 + 0.5 * near(n) };
                    c.fill(x, y, side, side, r, hue, light)
                } else {
                    let rest = if p.contrast { 0.34 } else { 0.11 };
                    c.fill(x, y, side, side, r, WHITE, rest)
                }
            }
        }
    }
    fn map(&self, v: &View, drives: &[Drive]) {
        let at = v.at;
        let d = &drives[self.shown.min(drives.len() - 1)];
        match at.size {
            WidgetSize::Small => {
                v.text(&d.name, M, M + 6., 40., (LABEL, 1), v.quiet());
                let w = at.room() - 40.;
                v.right(&d.free, at.right(), M + 6., w, (LABEL, 1), WHITE);
                self.cells(v, d, (M, 40., at.room(), 110.), 12.)
            }
            WidgetSize::Medium => {
                self.cells(v, d, (M, M, 132., 132.), 12.);
                self.list(v, drives)
            }
            WidgetSize::Large => {
                v.text(&d.name, M, 26., 60., (17., 1), WHITE);
                let x = M + v.wide(&d.name, (17., 1)) + 8.;
                let text = Percent::new(d.used);
                v.text(&text, x, 27., 44., (LABEL, 1 | TABULAR), v.quiet());
                self.left(v, d, at.right(), 27.);
                self.cells(v, d, (M, 48., at.room(), 160.), 14.);
                self.list(v, drives)
            }
        }
    }
}
impl Part for Storage {
    fn feed(&mut self, s: &Sources, _: &Plan) -> bool {
        let Some(system) = s.drives else {
            return self.drives.take().is_some();
        };
        let link = system.link();
        let drives: Vec<_> = system
            .drives
            .iter()
            .map(|d| Drive {
                name: d.label(),
                free: files::size(d.free),
                left: format!("{} free", files::size(d.free)),
                whole: format!("of {}", files::size(d.total)),
                used: d.used(),
            })
            .collect();
        if self.drives.as_ref() == Some(&drives) && self.link == link {
            return false;
        }
        if self.shown >= drives.len() {
            self.shown = 0
        }
        if self.drives.is_none() {
            self.flow = 1.
        }
        self.drives = Some(drives);
        self.link = link;
        true
    }
    fn due(&self, _: &Sources, _: &Plan) -> f64 {
        // How full a drive is changes slowly. Reading it wakes the drive.
        600.
    }
    fn step(&mut self, dt: f32, motion: Motion) -> bool {
        self.flow = if motion == Motion::Reduced {
            1.
        } else {
            (self.flow + dt / FLOW).min(1.)
        };
        self.flow < 1.
    }
    fn spots(&self, at: &Plan, out: &mut Vec<Spot>) {
        if self.drives.is_some() && at.face != 0 && !at.small() {
            let (x, top, w, count) = self.rows(at);
            for i in 0..count {
                out.push(Spot {
                    action: Action::Drive(i as u8),
                    at: (x, top + i as f32 * 34., w, 34.),
                })
            }
        }
        out.push(Spot {
            action: Action::Open,
            at: (0., 0., at.w, at.h),
        })
    }
    fn point(&mut self, on: Option<Action>, _: bool) -> bool {
        self.lit = match on {
            Some(Action::Drive(i)) => Some(i),
            _ => None,
        };
        // The one pointed at last stays, so there is no way back to play.
        self.lit.is_some_and(|i| self.show(i.into()))
    }
    fn draw(&self, v: &View) {
        let Some(drives) = &self.drives else {
            return v.empty(Glyph::Drive, "Reading the drives", "This takes a moment");
        };
        if drives.is_empty() {
            return v.empty(
                Glyph::Drive,
                "No drives to show",
                "Sable shows the fixed drives of this PC",
            );
        }
        match v.at.face {
            RINGS => self.rings(v, drives),
            MAP => self.map(v, drives),
            _ => self.bars(v, drives),
        }
    }
    fn natural(&self, at: &Plan) -> f32 {
        let count = self.drives.as_ref().map_or(0, Vec::len);
        match at.face {
            _ if count == 0 => 164.,
            0 => HEADER + if self.pc { 0. } else { LINE } + count as f32 * DRIVE + 8.,
            _ => 216. + count.min(4) as f32 * 34. + 8.,
        }
    }
    fn glance(&self) -> Glance {
        let drive = self.drives.as_ref().and_then(|d| d.first());
        match drive {
            Some(d) => Glance {
                label: format!("{} free", d.name),
                figure: d.free.clone(),
                words: d.whole.clone(),
                picture: Picture::Ring(d.used),
                action: Action::Open,
            },
            None => Glance {
                label: String::new(),
                figure: String::new(),
                words: "Reading the drives".into(),
                picture: Picture::Mark(Glyph::Drive),
                action: Action::Open,
            },
        }
    }
}
