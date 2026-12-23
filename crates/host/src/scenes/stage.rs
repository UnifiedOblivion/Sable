//! Puts the shell's own pictures together the way Windows does: each surface
//! draws in a window of its own, a glass plate goes under it, and both are
//! laid over the desktop. The compositor's part is stood in for on the CPU
//! with the numbers a live plate has. No window is made.
use super::*;
use desk::Skin;
use land::{grain, in_rows};
use std::io::Write;

/// A finished picture: opaque pixels, blue first.
#[derive(Clone)]
pub struct Shot {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}
impl Shot {
    pub fn new(w: usize, h: usize) -> Self {
        let px = [0, 0, 0, 255].repeat(w * h);
        Self { w, h, px }
    }
    pub fn image(&self) -> Image {
        Image {
            width: self.w as u32,
            height: self.h as u32,
            pixels: self.px.clone(),
        }
    }
    pub fn save(&self, path: &std::path::Path) {
        std::fs::write(path, encode_png(&self.image()).unwrap()).unwrap()
    }
    /// One that nothing is on yet, so that a page shows through it.
    pub fn clear(w: usize, h: usize) -> Self {
        let px = vec![0; w * h * 4];
        Self { w, h, px }
    }
    /// Take its corners off.
    pub fn round(&mut self, r: f32) {
        let (w, h) = (self.w as f32, self.h as f32);
        for (i, point) in self.px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = ((i % self.w) as f32 + 0.5, (i / self.w) as f32 + 0.5);
            let (dx, dy) = ((r - x.min(w - x)).max(0.), (r - y.min(h - y)).max(0.));
            let there = (r - dx.hypot(dy) + 0.5).clamp(0., 1.);
            if there < 1. {
                *point = point.map(|v| (f32::from(v) * there).round() as u8)
            }
        }
    }
    /// Set a smaller picture into this one, its left upper corner here.
    pub fn set(&mut self, part: &Shot, (x, y): (usize, usize)) {
        for (row, line) in part.px.chunks(part.w * 4).enumerate() {
            let from = ((y + row) * self.w + x) * 4;
            self.px[from..from + line.len()].copy_from_slice(line)
        }
    }
    /// Leave this much of the light.
    pub fn dim(&mut self, light: f32) {
        let light = light.clamp(0., 1.);
        if light < 1. {
            // An eye finds the middle of the way darker than it is.
            let light = light * light * (3. - 2. * light);
            for (i, v) in self.px.iter_mut().enumerate().filter(|(i, _)| i % 4 != 3) {
                *v = (f32::from(*v) * light + 0.5 * grain(i, i / self.w)).round() as u8
            }
        }
    }
    /// Lay `over` on this one as far as `share` says at each point.
    pub fn blend(&mut self, over: &Shot, share: impl Fn(f32, f32) -> f32 + Sync) {
        let (points, w) = (self.px.as_chunks_mut::<4>().0, self.w);
        in_rows(points, w, |x, y, point| {
            let t = share(x as f32 + 0.5, y as f32 + 0.5).clamp(0., 1.);
            if t > 0. {
                let from = &over.px[(y * w + x) * 4..][..3];
                for k in 0..3 {
                    let (a, b) = (f32::from(point[k]), f32::from(from[k]));
                    point[k] = (a + (b - a) * t).round() as u8
                }
            }
        })
    }
}
/// The part of the desktop that is seen: its left upper corner, and how many
/// pixels one unit of the desktop takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub x: f32,
    pub y: f32,
    pub k: f32,
    /// The camera moves. Nothing is then held to whole pixels, or it would
    /// tremble.
    pub moves: bool,
}
impl View {
    pub fn whole(k: f32) -> Self {
        Self {
            x: 0.,
            y: 0.,
            k,
            moves: false,
        }
    }
    /// Where a place on the desktop is in the picture.
    pub fn at(&self, (x, y): (f32, f32)) -> (f32, f32) {
        ((x - self.x) * self.k, (y - self.y) * self.k)
    }
}

/// A desktop as a glass shows it, face and wall, at a quarter of the size: a
/// blurred picture has no detail to lose.
pub struct Backs {
    w: usize,
    h: usize,
    face: Vec<[f32; 3]>,
    wall: Vec<[f32; 3]>,
}
const QUARTER: usize = 4;
impl Backs {
    pub fn of(shot: &Shot, back: glass::Backdrop, k: f32) -> Self {
        let (w, h) = (shot.w.div_ceil(QUARTER), shot.h.div_ceil(QUARTER));
        let mut small = vec![[0f32; 3]; w * h];
        in_rows(&mut small, w, |x, y, point| {
            let (mut sum, mut n) = ([0f32; 3], 0.);
            for j in y * QUARTER..((y + 1) * QUARTER).min(shot.h) {
                for i in x * QUARTER..((x + 1) * QUARTER).min(shot.w) {
                    let from = &shot.px[(j * shot.w + i) * 4..][..3];
                    for c in 0..3 {
                        sum[c] += f32::from(from[2 - c])
                    }
                    n += 255.
                }
            }
            *point = sum.map(|v| v / n)
        });
        let through = |b: glass::Backdrop| {
            let b = b.rich();
            let mut picture = small.clone();
            // The compositor's own blur is broad. The frost adds to it.
            let reach = (7. + b.blur * 0.5) * k / QUARTER as f32;
            soften(&mut picture, w, h, reach.round().max(1.) as usize);
            in_rows(&mut picture, w, |_, _, v| *v = toned(*v, b));
            picture
        };
        Self {
            w,
            h,
            face: through(back),
            wall: back.wall().map_or(vec![], through),
        }
    }
    fn at(&self, of: &[[f32; 3]], x: f32, y: f32) -> [f32; 3] {
        let place = |v: f32, n: usize| (v / QUARTER as f32 - 0.5).clamp(0., n as f32 - 1.001);
        let (x, y) = (place(x, self.w), place(y, self.h));
        let (i, j) = (x as usize, y as usize);
        let (fx, fy) = (x - i as f32, y - j as f32);
        let p = |i: usize, j: usize| of[j * self.w + i];
        let (a, b, c, d) = (p(i, j), p(i + 1, j), p(i, j + 1), p(i + 1, j + 1));
        [0, 1, 2].map(|k| {
            let (top, foot) = (a[k] + (b[k] - a[k]) * fx, c[k] + (d[k] - c[k]) * fx);
            top + (foot - top) * fy
        })
    }
}
/// What the compositor makes of one colour of a desktop: its saturation, the
/// dimming of what is too bright, and the tone.
fn toned([r, g, b]: [f32; 3], back: glass::Backdrop) -> [f32; 3] {
    let grey = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let saturation = back.saturation.min(2.);
    let v = [r, g, b].map(|c| (grey + (c - grey) * saturation).clamp(0., 1.));
    let light: f32 = v
        .iter()
        .zip([0.2126, 0.7152, 0.0722])
        .map(|(c, share)| c.powf(2.2) * share)
        .sum();
    let keep = (back.dim[0] * light.max(1e-6).powf(-back.dim[1])).min(1.);
    v.map(|c| (back.tone[0] * (c * keep).powf(back.tone[1]) + back.tone[2]).clamp(0., 1.))
}
/// Three passes of a box stand in for a Gaussian.
fn soften(p: &mut [[f32; 3]], w: usize, h: usize, r: usize) {
    let mut line = vec![[0f32; 3]; w.max(h)];
    let mut pass = |p: &mut [[f32; 3]], n: usize, step: usize, start: usize| {
        let at = |i: isize| start + i.clamp(0, n as isize - 1) as usize * step;
        let mut sum = [0f32; 3];
        for i in -(r as isize)..=r as isize {
            for k in 0..3 {
                sum[k] += p[at(i)][k]
            }
        }
        for (i, out) in line.iter_mut().take(n).enumerate() {
            *out = sum.map(|v| v / (2 * r + 1) as f32);
            for k in 0..3 {
                sum[k] += p[at(i as isize + r as isize + 1)][k] - p[at(i as isize - r as isize)][k]
            }
        }
        for (i, v) in line.iter().take(n).enumerate() {
            p[start + i * step] = *v
        }
    };
    for _ in 0..3 {
        for y in 0..h {
            pass(p, w, 1, y * w)
        }
        for x in 0..w {
            pass(p, h, w, x)
        }
    }
}

/// One surface of the shell in a window of its own.
pub struct Sheet<'a> {
    /// What it is, so that its window is kept from frame to frame.
    pub key: &'static str,
    pub at: (f32, f32),
    pub size: (f32, f32),
    pub alpha: f32,
    /// The outlines a glass plate lies under, how much of each is there, and
    /// how deep its wall is.
    pub plates: &'a [(Outline, f32, f32)],
    pub draw: &'a dyn Fn(&Canvas),
}
/// Draws the surfaces of one style.
pub struct Stage {
    pub r: Renderer,
    windows: std::collections::HashMap<(&'static str, bool), Option<Cache>>,
}
impl Stage {
    pub fn new(prefs: &Preferences) -> Self {
        let (r, _) = headless(8, 8).unwrap();
        r.set_icon_accent(prefs.accent);
        r.set_tools(prefs);
        r.set_pattern(prefs.print_pattern);
        render::set_corners(prefs.corner_style);
        Self {
            r,
            windows: Default::default(),
        }
    }
    /// Lay a surface over the picture, with what a glass shows under it.
    pub fn put(&mut self, shot: &mut Shot, view: View, skin: &Skin, backs: &Backs, sheet: &Sheet) {
        let (x, y) = view.at(sheet.at);
        let whole = if view.moves {
            (x.floor(), y.floor())
        } else {
            (x.round(), y.round())
        };
        let rest = if view.moves {
            ((x - whole.0) / view.k, (y - whole.1) / view.k)
        } else {
            (0., 0.)
        };
        let bounds = RECT {
            left: 0,
            top: 0,
            right: (sheet.size.0 * view.k).ceil() as i32 + 1,
            bottom: (sheet.size.1 * view.k).ceil() as i32 + 1,
        };
        let at = (whole.0 as i32, whole.1 as i32);
        if skin.palette.glass && !sheet.plates.is_empty() {
            let cache = self.windows.entry((sheet.key, true)).or_default();
            let drawn = self.r.frame(cache, bounds, view.k, |c| {
                c.local(rest.0, rest.1, 1., || {
                    for (outline, there, lens) in sheet.plates {
                        c.fade(*there, || {
                            if let Some(s) = c.shape_of(outline, true) {
                                c.solid(&s, 0, 1., 0.)
                            }
                            for (reach, share) in glass::WALL.into_iter().filter(|_| *lens > 0.) {
                                if let Some(s) = c.wall_of(outline, *lens, reach) {
                                    c.fade(share, || c.solid(&s, 0xffffff, 1., 0.))
                                }
                            }
                        })
                    }
                })
            });
            drawn.unwrap();
            plate(
                shot,
                cache.as_ref().unwrap().pixels(),
                bounds,
                at,
                backs,
                sheet.alpha,
            )
        }
        let cache = self.windows.entry((sheet.key, false)).or_default();
        let drawn = self.r.frame(cache, bounds, view.k, |c| {
            c.local(rest.0, rest.1, 1., || (sheet.draw)(c))
        });
        drawn.unwrap();
        lay(
            shot,
            cache.as_ref().unwrap().pixels(),
            bounds,
            at,
            sheet.alpha,
        )
    }
}
/// The rows and columns a window and the picture share: where they start in
/// the picture, how many there are, and where they start in the window.
fn common(shot: &Shot, bounds: RECT, at: (i32, i32)) -> ([usize; 2], [usize; 2], [usize; 2]) {
    let part = |at: i32, long: i32, most: usize| {
        let (from, to) = (at.max(0), (at + long).min(most as i32));
        (
            from as usize,
            (to - from).max(0) as usize,
            (from - at) as usize,
        )
    };
    let (x, w, i) = part(at.0, bounds.right, shot.w);
    let (y, h, j) = part(at.1, bounds.bottom, shot.h);
    // One that is past an edge shares nothing.
    let h = if w == 0 { 0 } else { h };
    ([x, y], [w, h], [i, j])
}
fn lay(shot: &mut Shot, from: &[u8], bounds: RECT, at: (i32, i32), alpha: f32) {
    let ([x, y], [w, h], [i, j]) = common(shot, bounds, at);
    for row in 0..h {
        let over = &from[((j + row) * bounds.right as usize + i) * 4..][..w * 4];
        let under = &mut shot.px[((y + row) * shot.w + x) * 4..][..w * 4];
        let pairs = under.as_chunks_mut::<4>().0.iter_mut();
        for (u, o) in pairs.zip(over.as_chunks::<4>().0) {
            if o[3] == 0 {
                continue;
            }
            let keep = 1. - f32::from(o[3]) / 255. * alpha;
            for k in 0..3 {
                u[k] = (f32::from(u[k]) * keep + f32::from(o[k]) * alpha + 0.5).min(255.) as u8
            }
        }
    }
}
fn plate(shot: &mut Shot, mask: &[u8], bounds: RECT, at: (i32, i32), backs: &Backs, alpha: f32) {
    let ([x, y], [w, h], [i, j]) = common(shot, bounds, at);
    for row in 0..h {
        for col in 0..w {
            let m = &mask[((j + row) * bounds.right as usize + i + col) * 4..][..4];
            if m[3] == 0 {
                continue;
            }
            let (px, py) = (x + col, y + row);
            let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
            let mut c = backs.at(&backs.face, fx, fy);
            let wall = f32::from(m[0]) / f32::from(m[3]);
            if wall > 0. && !backs.wall.is_empty() {
                let rich = backs.at(&backs.wall, fx, fy);
                for k in 0..3 {
                    c[k] += (rich[k] - c[k]) * wall
                }
            }
            let there = f32::from(m[3]) / 255. * alpha;
            let u = &mut shot.px[(py * shot.w + px) * 4..][..3];
            for k in 0..3 {
                let under = f32::from(u[2 - k]);
                let v = under + (c[k] * 255. - under) * there + 0.5 * grain(px, py);
                u[2 - k] = v.round().clamp(0., 255.) as u8
            }
        }
    }
}

/// A film on its way to disk with nothing lost. ffmpeg packs it.
pub struct Film {
    child: std::process::Child,
    size: (usize, usize),
}
impl Film {
    pub fn new(name: &str, w: usize, h: usize) -> Self {
        let ffmpeg = std::env::var("SABLE_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
        let child = std::process::Command::new(ffmpeg)
            .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "bgr0"])
            .args(["-s", &format!("{w}x{h}"), "-r", "60", "-i", "-"])
            .args(["-c:v", "libx264rgb", "-qp", "0", "-preset", "ultrafast"])
            .args(["-threads", "4", "-pix_fmt", "bgr24"])
            .arg(out().join(format!("{name}.mkv")))
            .stdin(std::process::Stdio::piped())
            .spawn()
            .expect("ffmpeg packs the frames");
        let size = (w, h);
        Self { child, size }
    }
    pub fn add(&mut self, shot: &Shot) {
        // One of another size would push all after it aside.
        assert_eq!(
            (self.size, shot.px.len()),
            ((shot.w, shot.h), shot.w * shot.h * 4)
        );
        self.child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(&shot.px)
            .unwrap()
    }
    pub fn end(mut self) {
        drop(self.child.stdin.take());
        assert!(self.child.wait().unwrap().success())
    }
}
