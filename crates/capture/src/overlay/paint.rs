//! How the overlay is drawn. What lies on the desktop itself (the dim, the
//! line round a region, the pixels in the loupe) is set in whole screen
//! pixels. What floats over it is the shell's own: the same bodies, keys,
//! marks and travelling plate as its menus, in the style the user chose.
use super::*;
use crate::gfx::{blurred, identity, rectf, Dress, Frost, Gfx};
use render::{
    concentric, mix, Canvas, Lozenge, Moving, Palette, Path, World, INK, LIGHT, PEARL, TABULAR,
    WHITE,
};

/// Screen pixels across the loupe: odd, so one of them is the pointer's.
pub(super) const LOUPE: i32 = 17;
/// The crimson of a recording, for a region that is about to be one.
pub(crate) const CRIMSON: u32 = 0xf04858;
/// How far glass gathers the desktop from past its own edge.
const REACH: i32 = 28;

/// One piece of a line of help.
enum Say<'a> {
    Strong(&'a str),
    Quiet(&'a str),
    Figures(&'a str),
    Key(&'a str),
    Gap,
}
/// How strongly the desktop is dimmed round what is being taken.
fn shade(look: &Dress) -> f32 {
    match look.world() {
        _ if look.skin.contrast => 0.62,
        World::Gel => 0.5,
        World::Cells => 0.6,
        World::Line => 0.44,
    }
}

struct Painter<'a> {
    scene: &'a Scene,
    g: &'a Gfx,
    rt: &'a ID2D1RenderTarget,
    bmp: &'a ID2D1Bitmap,
    now: Option<Instant>,
    /// Whole screen pixels. Only for use outside `on`.
    c: Canvas<'a>,
    /// The colour of what is live.
    hue: u32,
}

/// Draws the scene over the frozen desktop. The caller begins and ends the
/// draw. `now` of `None` draws everything settled.
pub(super) fn paint(
    scene: &Scene,
    g: &Gfx,
    rt: &ID2D1RenderTarget,
    bmp: &ID2D1Bitmap,
    now: Option<Instant>,
) {
    let (w, h) = (scene.area.w() as f32, scene.area.h() as f32);
    unsafe {
        rt.SetDpi(96.0, 96.0);
        rt.SetTransform(&identity());
        rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        rt.DrawBitmap(
            bmp,
            Some(&rectf(0.0, 0.0, w, h)),
            1.0,
            D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            None,
        );
    }
    let Ok(c) = g.r.canvas(rt, 1.0, &g.res) else {
        return;
    };
    let recording = scene.intent == Intent::Record && !scene.look.skin.contrast;
    let p = Painter {
        scene,
        g,
        rt,
        bmp,
        now,
        c,
        hue: if recording { CRIMSON } else { scene.look.hue },
    };
    if scene.circle() {
        p.reference()
    } else {
        p.region()
    }
    p.bar()
}

impl Painter<'_> {
    /// A rectangle of the desktop, in the frame's own pixels.
    fn own(&self, r: Rect) -> D2D_RECT_F {
        let (x, y) = (self.scene.area.l, self.scene.area.t);
        rectf(
            (r.l - x) as f32,
            (r.t - y) as f32,
            (r.r - x) as f32,
            (r.b - y) as f32,
        )
    }
    /// Draw at `scale` with the origin at `at`, in the frame's pixels. This
    /// is where the shell's drawing is at home.
    fn on(&self, scale: f32, at: (f32, f32), draw: impl FnOnce(&Canvas)) {
        unsafe { self.rt.SetDpi(96.0 * scale, 96.0 * scale) }
        if let Ok(c) = self.g.r.canvas(self.rt, scale, &self.g.res) {
            c.transform(at.0 / scale, at.1 / scale, 1.0);
            draw(&c)
        }
        unsafe { self.rt.SetDpi(96.0, 96.0) }
        self.c.transform(0.0, 0.0, 1.0)
    }
    /// The desktop under a piece of glass, blurred once for each place the
    /// glass stands. Answers the picture and what it shows.
    fn frost(&self, of: Rect) -> Option<(ID2D1Bitmap, Rect)> {
        let mut kept = self.g.frost.borrow_mut();
        if let Some(f) = kept.iter().find(|f| f.of == of) {
            return Some((f.bitmap.clone(), f.from));
        }
        let from = Rect {
            l: of.l - REACH,
            t: of.t - REACH,
            r: of.r + REACH,
            b: of.b + REACH,
        }
        .intersect(&self.scene.area)?;
        let bitmap = blurred(self.rt, self.bmp, self.own(from))?;
        // The tools and one line of help are all that stand still.
        if kept.len() >= 2 {
            kept.remove(0);
        }
        kept.push(Frost {
            of,
            from,
            bitmap: bitmap.clone(),
        });
        Some((bitmap, from))
    }
    /// A floating body, from (x, y) on a canvas whose origin is at `at`. A
    /// glass one shows the desktop in `behind`, blurred. One that moves with
    /// the pointer has nothing behind it and is as good as solid.
    fn body(
        &self,
        c: &Canvas,
        at: (f32, f32),
        (x, y, w, h): (f32, f32, f32, f32),
        r: f32,
        behind: Option<Rect>,
    ) {
        let p = self.scene.look.skin;
        if !p.glass {
            return c.panel(x, y, w, h, r, p);
        }
        let Some(s) = c.round(x, y, w, h, r) else {
            return;
        };
        let b = (x, y, w, h);
        c.cast_shadow(&s, b, r, 18.0, Palette { glass: false, ..p });
        let shown = behind.and_then(|r| self.frost(r));
        c.inked(false, || match shown {
            Some((bitmap, from)) => unsafe {
                let size = bitmap.GetPixelSize();
                let own = self.own(from);
                let k = (from.w() as f32 / size.width as f32) * c.px;
                let v = (from.h() as f32 / size.height as f32) * c.px;
                if let Ok(brush) = self.rt.CreateBitmapBrush(&bitmap, None, None) {
                    let mut place = identity();
                    (place.M11, place.M22) = (k, v);
                    (place.M31, place.M32) = ((own.left - at.0) * c.px, (own.top - at.1) * c.px);
                    brush.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
                    brush.SetTransform(&place);
                    brush.SetOpacity(c.faded());
                    self.rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: rectf(x, y, x + w, y + h),
                            radiusX: r,
                            radiusY: r,
                        },
                        &brush,
                    )
                }
                // What it shows lies under the dim like the rest.
                if !p.light {
                    c.solid(&s, INK, shade(&self.scene.look), 0.0)
                }
            },
            None => c.solid(&s, p.base, 1.0, 0.0),
        });
        c.keyline(&s, p);
        c.material(&s, b, p);
        c.material_edge(&s, b, p)
    }
    /// Shade all of `all` but `hole`, as four bands on whole pixels, so the
    /// dim is the same everywhere and stops exactly at the edge.
    fn dim(&self, all: D2D_RECT_F, hole: D2D_RECT_F, a: f32) {
        let _own = self.c.own_colours();
        let (l, t) = (hole.left.max(all.left), hole.top.max(all.top));
        let (r, b) = (hole.right.min(all.right), hole.bottom.min(all.bottom));
        for (x, y, u, v) in [
            (all.left, all.top, all.right, t),
            (all.left, b, all.right, all.bottom),
            (all.left, t, l, b),
            (r, t, all.right, b),
        ] {
            if u > x && v > y {
                self.c.fill(x, y, u - x, v - y, 0.0, INK, a)
            }
        }
    }
    /// The line round what is taken: whole pixels just outside it, so it
    /// never covers one that will be kept. At the edge of the display, where
    /// there is no outside, it comes in.
    fn edge(&self, r: D2D_RECT_F, within: D2D_RECT_F, s: f32, n: u32) {
        let line = s.floor().max(1.0);
        let l = (r.left - line).max(within.left);
        let t = (r.top - line).max(within.top);
        let (u, v) = (
            (r.right + line).min(within.right),
            (r.bottom + line).min(within.bottom),
        );
        let _own = self.c.own_colours();
        for (x, y, w, h) in [
            (l, t, u - l, line),
            (l, v - line, u - l, line),
            (l, t + line, line, v - t - 2.0 * line),
            (u - line, t + line, line, v - t - 2.0 * line),
        ] {
            self.c.fill(x, y, w, h, 0.0, n, 1.0)
        }
    }

    // ---- A region or a window ----

    fn region(&self) {
        let s = self.scene;
        let whole = self.own(s.area);
        let sel = s.selection();
        let dragging = matches!(s.mode, Mode::Drag { .. });
        let focus = match sel {
            Some(r) => r,
            None if dragging => Rect {
                l: s.cx,
                t: s.cy,
                r: s.cx,
                b: s.cy,
            },
            None => s.highlight(self.now),
        };
        let dimmed = s.dimmed(self.now);
        self.dim(whole, self.own(focus), shade(&s.look) * dimmed);
        let mon = s.mon_of(&focus);
        let scale = mon.map_or(1.0, |m| m.scale);
        // A region that crosses displays has an outside on all of them.
        let within = mon
            .filter(|m| focus.intersect(&m.rect) == Some(focus))
            .map_or(whole, |m| self.own(m.rect));
        let pill = match sel {
            Some(r) => self.chosen(r, within, scale),
            None if dragging => None,
            None => {
                self.target(focus, within, scale);
                None
            }
        };
        let Some(m) = s.mon() else { return };
        if !matches!(s.mode, Mode::Chosen(_)) {
            self.crosshair(m, sel.is_some());
            if !s.dragged && !dragging {
                self.help(m, dimmed)
            }
        }
        self.loupe(pill, m.scale)
    }
    /// The window or display that a click would take.
    fn target(&self, r: Rect, within: D2D_RECT_F, s: f32) {
        if r.w() <= 0 || r.h() <= 0 {
            return;
        }
        let own = self.own(r);
        self.edge(own, within, s, mix(self.hue, WHITE, 0.25));
        self.brackets(own, within, s);
        if self.now.is_some_and(|n| self.scene.gliding(n)) {
            return;
        }
        let name = match self.scene.target {
            Some(Target::Window(i)) => short_title(&self.scene.wins[i].title),
            Some(Target::Monitor(i)) => format!("Display {}", i + 1),
            None => return,
        };
        let size = format!("{} × {}", r.w(), r.h());
        let runs = [Say::Strong(&name), Say::Figures(&size)];
        self.line(&runs, s, 1.0, false, |w, h| {
            let (x, y) = (own.left + 12.0 * s, own.top + 12.0 * s);
            let room = x + w + 12.0 * s <= own.right && y + h + 12.0 * s <= own.bottom;
            room.then_some((x, y))
        });
    }
    /// Marks at the corners of what is aimed at, inside its line.
    fn brackets(&self, r: D2D_RECT_F, within: D2D_RECT_F, s: f32) {
        let (w, h) = ((r.right - r.left) / s, (r.bottom - r.top) / s);
        let world = self.scene.look.world();
        if world == World::Line || w.min(h) < 72.0 {
            return;
        }
        let n = mix(self.hue, WHITE, 0.25);
        self.on(s, (r.left, r.top), |c| {
            let _own = c.own_colours();
            // Outside the line where there is an outside.
            let out = |edge: bool| if edge { 3.5 } else { -4.5 };
            let left = -out(r.left - 5.0 * s >= within.left);
            let top = -out(r.top - 5.0 * s >= within.top);
            let right = w + out(r.right + 5.0 * s <= within.right);
            let foot = h + out(r.bottom + 5.0 * s <= within.bottom);
            for (x, y, dx, dy) in [
                (left, top, 1.0, 1.0),
                (right, top, -1.0, 1.0),
                (right, foot, -1.0, -1.0),
                (left, foot, 1.0, -1.0),
            ] {
                if world == World::Cells {
                    for (i, j) in [(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (0.0, 1.0), (0.0, 2.0)] {
                        let (x, y) = (x + dx * i * 5.0, y + dy * j * 5.0);
                        c.fill(c.snap(x - 1.5), c.snap(y - 1.5), 3.0, 3.0, 0.0, n, 1.0)
                    }
                    continue;
                }
                let bend = 5.0;
                let k = bend * 0.4477;
                let path = [
                    Path::Line(x, y + dy * bend),
                    Path::Curve(x, y + dy * k, x + dx * k, y, x + dx * bend, y),
                    Path::Line(x + dx * 20.0, y),
                ];
                c.stroke(x, y + dy * 20.0, &path, n, 1.0, 2.5)
            }
        })
    }
    /// The region's line, its handles and its size. Answers where the size
    /// went.
    fn chosen(&self, r: Rect, within: D2D_RECT_F, s: f32) -> Option<Rect> {
        let own = self.own(r);
        self.edge(own, within, s, mix(self.hue, WHITE, 0.55));
        self.snapped(own);
        self.handles(own, s);
        self.size(r, s)
    }
    /// An edge that has caught on another lights for as long as it holds.
    fn snapped(&self, r: D2D_RECT_F) {
        let s = self.scene;
        let _own = self.c.own_colours();
        let (x, y) = ((s.cx - s.area.l) as f32, (s.cy - s.area.t) as f32);
        let n = if self.hue == WHITE { PEARL } else { self.hue };
        if s.snapped.0 {
            let (y, h) = (r.top - 1.0, r.bottom - r.top + 2.0);
            self.c.fill(x - 1.0, y, 2.0, h, 0.0, n, 1.0)
        }
        if s.snapped.1 {
            let (x, w) = (r.left - 1.0, r.right - r.left + 2.0);
            self.c.fill(x, y - 1.0, w, 2.0, 0.0, n, 1.0)
        }
    }
    /// What a region is taken hold of by, on its corners and on every side
    /// that has room. Each can be caught from well outside what is drawn.
    fn handles(&self, r: D2D_RECT_F, s: f32) {
        let scene = self.scene;
        if scene.circle() || !matches!(scene.mode, Mode::Chosen(_)) {
            return;
        }
        let held = scene.hold.map(|h| h.grip);
        // While one is held the rest step back from the pixels.
        let moving = scene.hold.is_some_and(|h| h.moved);
        let (l, t) = (r.left / s, r.top / s);
        let (w, h) = ((r.right - r.left) / s, (r.bottom - r.top) / s);
        let a = scene.bar_in(self.now);
        self.on(s, (0.0, 0.0), |c| {
            let _own = c.own_colours();
            for grip in Grip::EDGES {
                let Grip(gx, gy) = grip;
                let side = if gx == 0 { w } else { h };
                if (gx == 0 || gy == 0) && side < 64.0 {
                    continue;
                }
                let lit = held == Some(grip) || (held.is_none() && scene.over == Some(grip));
                if moving && !lit {
                    continue;
                }
                let at = |from: f32, long: f32, g: i8| from + long * (g + 1) as f32 / 2.0;
                let place = (at(l, w, gx), at(t, h, gy));
                c.fade(if moving { 1.0 } else { a }, || {
                    self.handle(c, place, grip, lit)
                })
            }
        })
    }
    fn handle(&self, c: &Canvas, (x, y): (f32, f32), Grip(gx, gy): Grip, lit: bool) {
        let corner = gx != 0 && gy != 0;
        // A bar lies along its side.
        let lying = |long: f32, thick: f32| {
            if gx == 0 {
                (long, thick)
            } else {
                (thick, long)
            }
        };
        let hue = self.hue;
        let look = &self.scene.look;
        if look.skin.contrast {
            let (w, h) = if corner {
                (11.0, 11.0)
            } else {
                lying(23.0, 9.0)
            };
            let (l, t) = (c.snap(x - w / 2.0), c.snap(y - h / 2.0));
            c.fill(l - 2.0, t - 2.0, w + 4.0, h + 4.0, 0.0, INK, 1.0);
            let n = if lit { hue } else { WHITE };
            return c.fill(l, t, w, h, 0.0, n, 1.0);
        }
        match look.world() {
            // A bead of glass on the line.
            World::Gel => {
                let grown = if lit { 3.0 } else { 0.0 };
                let (w, h) = if corner {
                    (11.0 + grown, 11.0 + grown)
                } else {
                    lying(21.0 + 2.0 * grown, 7.0 + grown * 0.5)
                };
                let r = w.min(h) / 2.0;
                let (l, t) = (x - w / 2.0, y - h / 2.0);
                c.shadow(l, t, w, h, r, 6.0);
                let body = [(0.0, WHITE, 1.0), (1.0, 0xd9d9e4, 1.0)];
                c.linear(l, t, w, h, r, false, &body);
                c.ring(l, t, w, h, r, INK, 0.3, c.px);
                if lit {
                    let (w, h) = if corner { (6.0, 6.0) } else { lying(15.0, 3.0) };
                    c.fill(x - w / 2.0, y - h / 2.0, w, h, w.min(h) / 2.0, hue, 1.0)
                }
            }
            // Cells of the page, lit.
            World::Cells => {
                let n = if lit { mix(hue, WHITE, 0.2) } else { WHITE };
                if corner {
                    let k = if lit { 10.0 } else { 8.0 };
                    let (l, t) = (c.snap(x - k / 2.0), c.snap(y - k / 2.0));
                    c.fill(l - 1.0, t - 1.0, k + 2.0, k + 2.0, 0.0, INK, 0.9);
                    return c.fill(l, t, k, k, 0.0, n, 1.0);
                }
                let (w, h) = lying(22.0, 6.0);
                let (l, t) = (c.snap(x - w / 2.0), c.snap(y - h / 2.0));
                c.fill(l, t, w, h, 0.0, INK, 0.9);
                for i in 0..4 {
                    let (dx, dy) = lying(1.0 + i as f32 * 5.0, 0.0);
                    let (dx, dy) = if gx == 0 { (dx, 1.0) } else { (1.0, dy) };
                    c.fill(l + dx, t + dy, 4.0, 4.0, 0.0, n, 1.0)
                }
            }
            // A stroke along the line.
            World::Line => {
                let long = if lit { 20.0 } else { 14.0 };
                let stroke = |l: f32, t: f32, w: f32, h: f32| {
                    let (l, t) = (c.snap(l), c.snap(t));
                    c.fill(l - 1.0, t - 1.0, w + 2.0, h + 2.0, 0.0, INK, 0.45);
                    (l, t, w, h)
                };
                let white = |(l, t, w, h)| c.fill(l, t, w, h, 0.0, WHITE, 1.0);
                if !corner {
                    let (w, h) = lying(long + 6.0, 3.0);
                    return white(stroke(x - w / 2.0, y - h / 2.0, w, h));
                }
                let (dx, dy) = (gx as f32, gy as f32);
                let from = |at: f32, d: f32| if d < 0.0 { at - 1.5 } else { at + 1.5 - long };
                let across = stroke(from(x, dx), y - 1.5, long, 3.0);
                let down = stroke(x - 1.5, from(y, dy), 3.0, long);
                white(across);
                white(down)
            }
        }
    }
    /// The region's size, live while it is drawn. Every figure is as wide as
    /// the next, so it holds still.
    fn size(&self, r: Rect, s: f32) -> Option<Rect> {
        let (w, h) = (r.w().to_string(), r.h().to_string());
        let mut at = None;
        self.line(
            &[Say::Figures(&w), Say::Quiet("×"), Say::Figures(&h)],
            s,
            1.0,
            false,
            |w, h| {
                let (w, h) = (w.ceil() as i32, h.ceil() as i32);
                let (x, y) = self.scene.pill(w, h)?;
                at = Some(Rect {
                    l: x,
                    t: y,
                    r: x + w,
                    b: y + h,
                });
                let own = self.own(at?);
                Some((own.left, own.top))
            },
        );
        at
    }
    /// Two hairlines across the pointer's display, light over dark so they
    /// read on a white page and a black terminal. They are clear at the
    /// pointer, bright beside it and quiet toward the bezel.
    fn crosshair(&self, m: &Monitor, quiet: bool) {
        let s = self.scene;
        let own = self.own(m.rect);
        let (px, py) = ((s.cx - s.area.l) as f32, (s.cy - s.area.t) as f32);
        let k = s.dimmed(self.now);
        let (near, far) = if quiet { (0.44, 0.13) } else { (0.6, 0.22) };
        let (gap, reach) = ((9.0 * m.scale).round(), (200.0 * m.scale).round());
        let _own = self.c.own_colours();
        self.c.fade(k, || {
            for (n, k, off) in [(0x000000, 0.7, 1.0), (WHITE, 1.0, 0.0)] {
                let out = [(0.0, n, near * k), (1.0, n, far * k)];
                let back = [(0.0, n, far * k), (1.0, n, near * k)];
                // Each arm fades over the same run, then stays as it is.
                for (from, to, d, along) in [
                    (px - gap, own.left, -1.0, true),
                    (px + gap + 1.0, own.right, 1.0, true),
                    (py - gap, own.top, -1.0, false),
                    (py + gap + 1.0, own.bottom, 1.0, false),
                ] {
                    if (to - from) * d <= 0.0 {
                        continue;
                    }
                    let bend = if d > 0.0 {
                        (from + reach).min(to)
                    } else {
                        (from - reach).max(to)
                    };
                    let place = |a: f32, b: f32| {
                        let (l, w) = (a.min(b), (b - a).abs());
                        if along {
                            (l, py + off, w, 1.0)
                        } else {
                            (px + off, l, 1.0, w)
                        }
                    };
                    let (x, y, w, h) = place(from, bend);
                    let run = if d > 0.0 { &out } else { &back };
                    self.c.linear(x, y, w, h, 0.0, along, run);
                    let (x, y, w, h) = place(bend, to);
                    if w > 0.0 && h > 0.0 {
                        self.c.fill(x, y, w, h, 0.0, n, far * k)
                    }
                }
            }
        })
    }
    /// The loupe: the frozen pixels round the pointer, each one a whole
    /// number of screen pixels wide, with the pointer's own in the middle
    /// and its place on the desktop underneath. What a region leaves out is
    /// dimmed here too, so an edge can be set on the exact pixel.
    fn loupe(&self, pill: Option<Rect>, s: f32) {
        let scene = self.scene;
        let cell = (7.0 * s).round().max(4.0) as i32;
        let (side, foot) = (LOUPE * cell, (25.0 * s).round() as i32);
        let Some((x, y)) = scene.loupe(side, side + foot, pill) else {
            return;
        };
        let place = Rect {
            l: x,
            t: y,
            r: x + side,
            b: y + side + foot,
        };
        let own = self.own(place);
        let (w, h) = (side as f32 / s, (side + foot) as f32 / s);
        let look = &scene.look;
        // Glass is round where a page is square.
        let r = match look.world() {
            World::Gel => 2.0 * self.c.pill(37.0),
            _ => self.c.pill(37.0),
        };
        let at = (own.left, own.top);
        self.on(s, at, |c| {
            self.body(c, at, (0.0, 0.0, w, h), r, None);
        });
        let round = D2D1_ROUNDED_RECT {
            rect: own,
            radiusX: r * s,
            radiusY: r * s,
        };
        unsafe {
            let Ok(shape) = self.g.d2d.CreateRoundedRectangleGeometry(&round) else {
                return;
            };
            let mut layer = D2D1_LAYER_PARAMETERS {
                contentBounds: own,
                geometricMask: std::mem::ManuallyDrop::new(shape.cast().ok()),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: identity(),
                opacity: 1.0,
                ..Default::default()
            };
            self.rt.PushLayer(&layer, None);
            self.magnified(
                rectf(own.left, own.top, own.right, own.top + side as f32),
                cell as f32,
            );
            self.rt.PopLayer();
            std::mem::ManuallyDrop::drop(&mut layer.geometricMask)
        }
        let skin = look.skin;
        self.on(s, at, |c| {
            let k = w;
            // The rim again, over the picture.
            let half = c.px / 2.0;
            let (rw, rh) = (w - c.px, h - c.px);
            {
                let _own = c.own_colours();
                let line = [(0.0, WHITE, 0.5), (0.4, WHITE, 0.2), (1.0, WHITE, 0.26)];
                if skin.contrast {
                    c.ring(half, half, rw, rh, r - half, WHITE, 1.0, c.px)
                } else {
                    c.ring_linear(half, half, rw, rh, r - half, &line, 1.0, c.px)
                }
                if look.world() == World::Gel && !skin.contrast {
                    // Light runs round inside the lens, as in a thick glass.
                    let glint = [(0.0, WHITE, 0.55), (0.5, WHITE, 0.14), (1.0, WHITE, 0.0)];
                    if let Some(lens) = c.round(1.5, 1.5, w - 3.0, h - 3.0, r - 1.5) {
                        let far = (w * 0.75, w * 0.75);
                        c.lit_radial_edge(&lens, (r * 0.4, 0.0), far, &glint, 0.9, 2.0)
                    }
                }
            }
            let _pale = c.pale_scope(skin.light);
            c.fill(0.0, k, w, c.px, 0.0, WHITE, 0.14);
            let text = format!("{}, {}", scene.cx, scene.cy);
            let mid = k + (h - k) / 2.0;
            c.text_center(&text, 0.0, mid - 0.5, w, 11.5, self.figures(), WHITE)
        })
    }
    /// The loupe's picture in `glass`, `cell` screen pixels to a pixel.
    fn magnified(&self, glass: D2D_RECT_F, cell: f32) {
        let (scene, c) = (self.scene, &self.c);
        let _own = c.own_colours();
        let (from_x, from_y) = (scene.cx - LOUPE / 2, scene.cy - LOUPE / 2);
        // Where the edge of a desktop pixel falls in the loupe.
        let at = |r: &Rect| {
            rectf(
                glass.left + (r.l - from_x) as f32 * cell,
                glass.top + (r.t - from_y) as f32 * cell,
                glass.left + (r.r - from_x) as f32 * cell,
                glass.top + (r.b - from_y) as f32 * cell,
            )
        };
        let side = glass.right - glass.left;
        c.fill(glass.left, glass.top, side, side, 0.0, INK, 1.0);
        let seen = Rect {
            l: from_x,
            t: from_y,
            r: from_x + LOUPE,
            b: from_y + LOUPE,
        };
        // Past the edge of the desktop there is nothing to show.
        if let Some(seen) = seen.intersect(&scene.area) {
            unsafe {
                self.rt.DrawBitmap(
                    self.bmp,
                    Some(&at(&seen)),
                    1.0,
                    D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                    Some(&self.own(seen)),
                )
            }
        }
        // Dither shows a desktop for what it is: cells on a grid.
        let grid = match scene.look.world() {
            World::Cells => 0.3,
            _ => 0.12,
        };
        for i in 1..LOUPE {
            let d = i as f32 * cell;
            c.fill(glass.left + d, glass.top, 1.0, side, 0.0, INK, grid);
            c.fill(glass.left, glass.top + d, side, 1.0, 0.0, INK, grid)
        }
        let ring = |r: D2D_RECT_F, grow: f32, n: u32, a: f32| {
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let (x, y) = (r.left - grow - 0.5, r.top - grow - 0.5);
            let (w, h) = (w + 2.0 * grow + 1.0, h + 2.0 * grow + 1.0);
            c.ring(x, y, w, h, 0.0, n, a, 1.0)
        };
        // The region's line runs on past the glass, and stops at its edge.
        let _in = c.clip_scope(glass.left, glass.top, side, side);
        if let Some(sel) = scene.selection() {
            let hole = at(&sel);
            self.dim(glass, hole, shade(&scene.look));
            ring(hole, 0.0, mix(self.hue, WHITE, 0.55), 1.0)
        }
        // The pointer's own pixel, ringed light inside dark.
        let mut own = at(&Rect {
            l: scene.cx,
            t: scene.cy,
            r: scene.cx + 1,
            b: scene.cy + 1,
        });
        (own.right, own.bottom) = (own.right + 1.0, own.bottom + 1.0);
        ring(own, 1.0, INK, 0.75);
        ring(own, 0.0, WHITE, 1.0)
    }

    // ---- Words ----

    /// The weight figures are set in: points in Dither's own face, and even
    /// ones of the interface face elsewhere.
    fn figures(&self) -> u8 {
        match self.scene.look.world() {
            World::Cells => 2,
            _ => 1 | TABULAR,
        }
    }
    /// One line of help on a body of its own. `place` is told how large it
    /// is in screen pixels and answers where it goes, or nowhere. `still`
    /// says it stays there, and so may be glass.
    fn line(
        &self,
        runs: &[Say],
        s: f32,
        alpha: f32,
        still: bool,
        place: impl FnOnce(f32, f32) -> Option<(f32, f32)>,
    ) {
        const SIZE: f32 = 12.5;
        let keyed = runs.iter().any(|r| matches!(r, Say::Key(_)));
        let (h, pad) = if keyed { (36.0, 14.0) } else { (28.0, 11.0) };
        let wide = |run: &Say| match run {
            Say::Strong(t) => self.c.measure(t, SIZE, 1),
            Say::Quiet(t) => self.c.measure(t, SIZE, 0),
            Say::Figures(t) => self.c.measure(t, SIZE - 0.5, self.figures()),
            Say::Key(t) => (self.c.measure(t, 11.0, 1) + 12.0).round().max(20.0),
            Say::Gap => 1.0,
        };
        // Parts of one phrase stand closer than two phrases do.
        let space = |a: &Say, b: &Say| match (a, b) {
            (Say::Gap, _) | (_, Say::Gap) => 12.0,
            (Say::Quiet("×"), _) | (_, Say::Quiet("×")) => 4.0,
            (_, Say::Figures(_)) => 9.0,
            _ => 5.0,
        };
        let w = runs.iter().map(wide).sum::<f32>()
            + runs.windows(2).map(|r| space(&r[0], &r[1])).sum::<f32>()
            + 2.0 * pad;
        let (w, h) = ((w * s).ceil(), (h * s).round());
        let Some((x, y)) = place(w, h) else { return };
        let (x, y) = (x.round(), y.round());
        let area = self.scene.area;
        let behind = still.then(|| Rect {
            l: x as i32 + area.l,
            t: y as i32 + area.t,
            r: (x + w) as i32 + area.l,
            b: (y + h) as i32 + area.t,
        });
        let skin = self.scene.look.skin;
        self.on(s, (x, y), |c| {
            let (w, h) = (w / s, h / s);
            c.fade(alpha, || {
                self.body(c, (x, y), (0.0, 0.0, w, h), c.pill(h), behind);
                let _pale = c.pale_scope(skin.light);
                let (mut at, mid) = (pad, h / 2.0 - 0.5);
                for (i, run) in runs.iter().enumerate() {
                    if i > 0 {
                        at += space(&runs[i - 1], run)
                    }
                    let w = wide(run);
                    let quiet = skin.secondary_ink();
                    match run {
                        Say::Strong(t) => c.text(t, at, mid, w + 2.0, SIZE, 1, WHITE),
                        Say::Quiet(t) => c.text(t, at, mid, w + 2.0, SIZE, 0, quiet),
                        Say::Figures(t) => {
                            c.text(t, at, mid, w + 2.0, SIZE - 0.5, self.figures(), WHITE)
                        }
                        Say::Key(t) => {
                            c.keycap(at, c.snap(mid - 9.5), w, 20.0, 0.0);
                            c.text_center(t, at, mid, w, 11.0, 1, WHITE)
                        }
                        Say::Gap => c.fill(c.snap(at), h / 2.0 - 7.0, c.px, 14.0, 0.0, WHITE, 0.16),
                    }
                    at += w
                }
            })
        })
    }
    /// What can be done, at the foot of the pointer's display.
    fn help(&self, m: &Monitor, alpha: f32) {
        let (first, then) = match self.scene.intent {
            Intent::Text => ("Drag", "over text"),
            Intent::Record => ("Drag", "to record"),
            _ => ("Drag", "to select"),
        };
        let own = self.own(m.rect);
        let middle = |w: f32| ((own.left + own.right - w) / 2.0).round();
        let s = m.scale;
        self.line(
            &[
                Say::Strong(first),
                Say::Quiet(then),
                Say::Gap,
                Say::Strong("Click"),
                Say::Quiet("a window"),
                Say::Gap,
                Say::Key("Esc"),
                Say::Quiet("to cancel"),
            ],
            s,
            alpha,
            true,
            |w, h| Some((middle(w), own.bottom - 64.0 * s - h)),
        );
        if self.scene.intent == Intent::Text {
            self.line(
                &[
                    Say::Strong("Capture text"),
                    Say::Quiet("select the text to copy"),
                ],
                s,
                alpha,
                true,
                |w, _| Some((middle(w), own.top + 24.0 * s)),
            )
        }
    }

    // ---- What can be done with it ----

    /// The tools under a chosen region: one body, and one plate on it that
    /// travels to the tool the pointer or the keyboard is on. At rest it
    /// stands on the one that Enter does.
    fn bar(&self) {
        let scene = self.scene;
        let Some(bar) = scene.bar() else { return };
        let s = scene.mon_of(&bar.rect).map_or(1.0, |m| scene.bar_scale(m));
        let (own, seated) = (self.own(bar.rect), scene.bar_in(self.now));
        let (w, h) = (bar.rect.w() as f32 / s, bar.rect.h() as f32 / s);
        let world = scene.look.world();
        // It grows out of the corner the region was drawn to. A page prints
        // it a cell at a time, and Focus only lets it appear.
        let grown = match world {
            World::Line => 1.0,
            _ => 0.6 + 0.4 * seated,
        };
        let mut left = w * (1.0 - grown);
        if world == World::Cells {
            left = (left / 4.0).round() * 4.0
        }
        let lift = match world {
            World::Gel => ((1.0 - seated) * 6.0 * s).round(),
            _ => 0.0,
        };
        let at = (own.left, own.top - lift);
        let r = self.c.pill(h);
        self.on(s, at, |c| {
            c.fade((seated * 1.6).min(1.0), || {
                self.body(c, at, (left, 0.0, w - left, h), r, Some(bar.rect));
                c.clip(left, -2.0, w - left, h + 4.0, || {
                    self.tools(c, &bar, s, (h, r))
                })
            })
        })
    }
    fn tools(&self, c: &Canvas, bar: &Bar, s: f32, (h, r): (f32, f32)) {
        let scene = self.scene;
        let Dress { skin, how, .. } = scene.look;
        let place = |r: &Rect| ((r.l - bar.rect.l) as f32 / s, r.w() as f32 / s);
        let _pale = c.pale_scope(skin.light);
        for pair in bar.buttons.windows(2) {
            if pair[1].0.opens_group() {
                let end = (pair[0].1.r + pair[1].1.l) as f32 / 2.0 - bar.rect.l as f32;
                let line = [(0.0, WHITE, 0.0), (0.5, WHITE, 0.2), (1.0, WHITE, 0.0)];
                c.linear(c.snap(end / s), 7.0, c.px, h - 14.0, 0.0, false, &line)
            }
        }
        let ((x, w), speed) = scene.plate(self.now);
        let (x, w) = (x / s, w / s);
        let (top, tall) = (PAD, h - 2.0 * PAD);
        let round = concentric(r, PAD).min(tall / 2.0);
        let still = how.calm || how.plays.is_none();
        let plate = Lozenge {
            x,
            y: top,
            w,
            h: tall,
            r: round,
            press: scene.pressed(self.now),
            pull: (if still { 0.0 } else { speed / s }, 0.0),
        };
        c.lozenge(plate, self.scene.look.hue, skin);
        if scene.keyed && scene.hot.is_some() {
            // The keyboard's own ring: a light line in a dark one, which
            // reads on every plate.
            let _own = c.own_colours();
            let (ink, line) = if skin.light {
                (WHITE, INK)
            } else {
                (INK, WHITE)
            };
            for (n, width) in [(ink, 4.0), (line, 2.0)] {
                c.ring(x, top, w, tall, round, n, 1.0, width)
            }
        }
        let mid = h / 2.0;
        for (act, place) in bar.buttons.iter().map(|(act, r)| (*act, place(r))) {
            let (l, wide) = place;
            let near = 1.0 - ((x - l).abs() / wide.max(1.0)).min(1.0);
            let quiet = skin.secondary_ink();
            let ink = mix(if act == Act::Cancel { quiet } else { LIGHT }, WHITE, near);
            let glyph = act.glyph();
            let mark = ((l + 9.0).round(), (mid - 8.0).round());
            match Moving::gesture_of(glyph).filter(|_| scene.hot == Some(act)) {
                Some(m) => {
                    let t = how.hover(m, scene.since(self.now));
                    c.moving(m, t, mark, 16.0, ink, how)
                }
                None => c.glyph(glyph, mark.0, mark.1, 16.0, ink),
            }
            let cap = act.cap();
            let end = l + wide - 7.0 - cap;
            c.text(
                act.label(),
                l + 31.0,
                mid - 0.5,
                end - l - 31.0,
                12.5,
                1,
                ink,
            );
            // Its key. The one on the plate stands up, the rest lie flat.
            c.fade(0.35 + 0.65 * near, || {
                c.keycap(end, mid - 9.0, cap, 18.0, 0.0)
            });
            c.text_center(
                act.key(),
                end,
                mid - 0.5,
                cap,
                10.5,
                1,
                mix(quiet, WHITE, near),
            )
        }
    }

    // ---- A loop drawn round something ----

    /// Follow the pointer until a loop closes, then show the exact crop.
    fn reference(&self) {
        let scene = self.scene;
        let sel = scene.selection();
        let Some(m) = sel
            .as_ref()
            .and_then(|r| scene.mon_of(r))
            .or_else(|| scene.mon())
        else {
            return;
        };
        let s = m.scale.min(m.rect.w() as f32 / 545.0);
        let chosen = matches!(scene.mode, Mode::Chosen(_));
        let (trace, whole) = (&scene.trace, self.own(scene.area));
        let xy = |p: (i32, i32)| ((p.0 - scene.area.l) as f32, (p.1 - scene.area.t) as f32);
        let line = |p: &(i32, i32)| {
            let (x, y) = xy(*p);
            Path::Line(x, y)
        };
        let dim = shade(&scene.look) + 0.08;
        match sel {
            None => {
                let k = 0.4 * dim * scene.dimmed(self.now);
                self.dim(whole, rectf(0.0, 0.0, 0.0, 0.0), k)
            }
            Some(r) if !trace.closed => {
                self.dim(whole, self.own(r), dim);
                self.chosen(r, whole, s);
            }
            Some(_) => {
                // Everything but the loop: a figure in a figure, even-odd.
                let (x, y) = xy(trace.points[0]);
                let mut path = vec![
                    Path::Line(whole.right, 0.0),
                    Path::Line(whole.right, whole.bottom),
                    Path::Line(0.0, whole.bottom),
                    Path::Move(x, y),
                ];
                path.extend(trace.points[1..].iter().map(line));
                let _own = self.c.own_colours();
                if let Some(shape) = self.c.outline(0.0, 0.0, &path, true) {
                    self.c.solid(&shape, INK, dim, 0.0)
                }
            }
        }
        self.trail(s, chosen, xy);
        if !chosen {
            return self.circle_hint(m, s);
        }
        let detail = if matches!(scene.intent, Intent::Circle { cloud: true }) {
            "Ask sends this crop on submit via OpenRouter"
        } else {
            "Ask uses your local vision model"
        };
        let runs = [
            Say::Strong("Only this area"),
            Say::Gap,
            Say::Quiet(detail),
            Say::Gap,
            Say::Quiet("Dictate reads it locally"),
        ];
        let own = self.own(m.rect);
        self.line(&runs, s, 1.0, true, |w, h| {
            let top = own.top + 24.0 * s;
            let avoid = |r: Rect| {
                let r = self.own(r);
                r.top < top + h + 6.0 * s && r.bottom > top
            };
            let taken = sel.is_some_and(avoid) || scene.bar().is_some_and(|bar| avoid(bar.rect));
            let y = if taken {
                own.bottom - h - 24.0 * s
            } else {
                top
            };
            Some((((own.left + own.right - w) / 2.0).round(), y))
        })
    }
    /// The line drawn so far. Its tail fades, which shows its direction. Once
    /// closed the whole of it holds, and it lights for a moment.
    fn trail(&self, s: f32, chosen: bool, xy: impl Fn((i32, i32)) -> (f32, f32)) {
        let (scene, c) = (self.scene, &self.c);
        let trace = &scene.trace;
        let _own = c.own_colours();
        let hue = self.hue;
        let pulse = if chosen {
            1.0 - scene.bar_in(self.now)
        } else {
            0.0
        };
        let plain = scene.look.skin.contrast || scene.look.world() != World::Gel;
        let glow = [
            (
                12.0 + 14.0 * pulse,
                hue,
                if plain { 0.0 } else { 0.14 + 0.18 * pulse },
            ),
            (5.0, mix(hue, INK, 0.12), if plain { 0.0 } else { 0.75 }),
            // A dark one under it, so it reads on a white page.
            (4.0, INK, if plain { 0.5 } else { 0.0 }),
            (2.0, mix(hue, WHITE, 0.82), 1.0),
        ];
        let strokes = glow.iter().filter(|g| g.2 > 0.0);
        if trace.closed {
            // One stroke keeps the outer light smooth where segments join.
            let (x, y) = xy(trace.points[0]);
            let path: Vec<_> = trace.points[1..]
                .iter()
                .map(|p| {
                    let (x, y) = xy(*p);
                    Path::Line(x, y)
                })
                .collect();
            if let Some(shape) = c.outline(x, y, &path, true) {
                for (width, n, a) in strokes {
                    c.solid(&shape, *n, *a, width * s)
                }
            }
        } else {
            let points = &trace.points;
            let line = &points[points.len().saturating_sub(120)..];
            for (width, n, a) in strokes {
                for (i, pair) in line.windows(2).enumerate() {
                    let alpha = ((i + 1) as f32 / line.len() as f32).sqrt();
                    let (from, to) = (xy(pair[0]), xy(pair[1]));
                    c.line(from.0, from.1, to.0, to.1, width * s, *n, a * alpha)
                }
            }
        }
        if !chosen && scene.selection().is_none() {
            let (x, y) = xy((scene.cx, scene.cy));
            if !plain {
                c.dot(x, y, 12.0 * s, hue, 0.27)
            }
            if scene.look.world() == World::Cells {
                let k = (5.0 * s).round();
                c.fill(
                    x - k - 1.0,
                    y - k - 1.0,
                    2.0 * k + 2.0,
                    2.0 * k + 2.0,
                    0.0,
                    INK,
                    0.9,
                );
                return c.fill(x - k, y - k, 2.0 * k, 2.0 * k, 0.0, hue, 1.0);
            }
            c.dot(x, y, 6.0 * s, hue, 1.0);
            let heart = if hue == WHITE { INK } else { PEARL };
            c.dot(x, y, 3.0 * s, heart, 1.0)
        }
    }
    /// What to do, said once and out of the way: one short line at the foot
    /// of the screen, or at the top while the pointer is low. It clears as
    /// the pointer sets off and is gone before a loop can close, so it never
    /// lies over the thing being circled.
    fn circle_hint(&self, m: &Monitor, s: f32) {
        let scene = self.scene;
        let alpha = hint_alpha(scene.trace.travel() / s, scene.dragged) * scene.dimmed(self.now);
        if alpha <= 0.01 {
            return;
        }
        let own = self.own(m.rect);
        let low = scene.cy > m.rect.t + m.rect.h() * 2 / 3;
        self.line(
            &[
                Say::Strong("Circle it"),
                Say::Quiet("or drag a box"),
                Say::Gap,
                Say::Key("Esc"),
            ],
            s,
            alpha,
            true,
            |w, h| {
                let y = if low {
                    own.top + 24.0 * s
                } else {
                    own.bottom - 64.0 * s - h
                };
                Some((((own.left + own.right - w) / 2.0).round(), y))
            },
        )
    }
}

/// How much of the Circle hint shows after the pointer has gone `travel`
/// pixels at 100% scale: all of it at first, none once a stroke is under way.
pub(super) fn hint_alpha(travel: f32, dragging: bool) -> f32 {
    if dragging {
        return 0.;
    }
    let t = ((travel - 70.) / 150.).clamp(0., 1.);
    1. - t * t * (3. - 2. * t)
}
