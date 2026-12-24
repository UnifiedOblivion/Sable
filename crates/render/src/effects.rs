use super::*;
fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: rect(x, y, w, h),
        radiusX: r,
        radiusY: r,
    }
}
fn ellipse(x: f32, y: f32, rx: f32, ry: f32) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE {
        point: pt(x, y),
        radiusX: rx,
        radiusY: ry,
    }
}
fn key(values: &[(f32, u32, f32)]) -> u64 {
    values.iter().fold(0xcbf29ce484222325u64, |h, &(p, n, a)| {
        [p.to_bits(), n, a.to_bits()]
            .into_iter()
            .fold(h, |h, v| (h ^ v as u64).wrapping_mul(0x100000001b3))
    })
}
/// How deep a sheet's lens edge is drawn, nought to one. Only a glass has
/// one. Increased contrast takes it away with the rest of the decorative
/// rim, and Focus keeps it quiet beside its single edge.
fn lens_of(p: Palette) -> f32 {
    let lens = p.glass_lens;
    // Written so a value that is not a number counts as none.
    if p.glass && !p.contrast && lens > 0.004 {
        lens.min(1.) * if p.focus { 0.6 } else { 1. }
    } else {
        0.
    }
}
/// How far a lens band reaches into a sheet `h` tall.
fn lens_band(lens: f32, h: f32) -> f32 {
    (3. + 7. * lens).min(h * 0.22)
}
/// A band's fall from the rim inwards, as rings inside the outline: how much
/// of the band's width each covers, its share of the light that is there all
/// the way round, and of the light at the two shoulders. Together they rise
/// as a curve does, slowly at first and steeply at the rim. At 100% each is
/// about a pixel wider than the next, so no step shows as a line.
const LENS_FALLOFF: [(f32, f32, f32); 5] = [
    (1., 0.06, 0.2),
    (0.72, 0.13, 0.),
    (0.5, 0.2, 0.34),
    (0.32, 0.26, 0.),
    (0.16, 0.35, 0.46),
];
/// The two colours a rim's light splits into. White lies between them, so
/// where all three meet the rim is still white.
const SPLIT: (u32, u32) = (0x4fdcff, 0xe07cf0);
/// The same two in a depth that shows on a pale sheet.
const SPLIT_PALE: (u32, u32) = (0x12a9d6, 0xc24fd6);
/// The colour split at a rim, nought to one, by the same rules as `lens_of`.
fn dispersion_of(p: Palette) -> f32 {
    if p.glass && !p.contrast && p.dispersion > 0.004 {
        p.dispersion.min(1.) * if p.focus { 0.4 } else { 1. }
    } else {
        0.
    }
}
/// The light of a glint along an edge, from its centre out.
const GLINT: [(f32, u32, f32); 3] = [
    (0., 0xffffff, 0.86),
    (0.45, 0xffffff, 0.4),
    (1., 0xffffff, 0.),
];
/// The lamp's light on the face of a sheet, from its centre out.
const LAMP: [(f32, u32, f32); 4] = [
    (0., 0xffffff, 1.),
    (0.4, 0xffffff, 0.46),
    (0.74, 0xffffff, 0.12),
    (1., 0xffffff, 0.),
];
/// How much of the lamp a solid's face shows. Only Sable lights one, and a
/// blacker sheet shows less: Pitch has to meet the black edge of a display.
fn lamp_of(p: Palette) -> f32 {
    if p.glass || p.contrast || p.focus || p.style != InterfaceStyle::Sable {
        return 0.;
    }
    0.055 * ((p.raised >> 8 & 255) as f32 / 32.).min(1.)
}
/// Where that light falls on a box, and how far it reaches.
fn lamp_over((x, y, w, h): (f32, f32, f32, f32)) -> ((f32, f32), (f32, f32)) {
    ((x + w * 0.2, y - h * 0.2), (w * 0.8, h * 1.2))
}
/// Where the light meets a sheet and where it leaves. At rest it falls on
/// the upper left corner. To the right it runs along the top edge, to the
/// left it slides a little way down the near side, and what returns is
/// always at the point opposite.
fn lights(b: (f32, f32, f32, f32), p: Palette) -> ((f32, f32), (f32, f32)) {
    let (x, y, w, h) = b;
    let lean = if p.lean.is_finite() { p.lean } else { 0. };
    let (along, down) = (w * lean.clamp(0., 1.), h * 0.6 * (-lean).clamp(0., 1.));
    ((x + along, y + down), (x + w - along, y + h - down))
}
/// How much longer a glint runs along the top edge than round a corner. A
/// corner bends the light into a point. On the straight it spreads, and has
/// to: what leaned it there is a pointer, with an icon under it.
fn spread(p: Palette) -> f32 {
    let along = p.lean.clamp(0., 1.);
    1. + 7.6 * along * (1. - along)
}
/// The ends of a gradient that has run `far` of its length at the far end of
/// a box's upper edge and all of it at the opposite corner. An edge lit by
/// it changes along its length and not only from top to foot.
fn slant(b: (f32, f32, f32, f32), far: f32) -> ((f32, f32), (f32, f32)) {
    let (x, y, w, h) = (b.0, b.1, b.2.max(1.), b.3.max(1.));
    let (gx, gy) = (far / w, (1. - far) / h);
    let k = 1. / (gx * gx + gy * gy);
    ((x, y), (x + gx * k, y + gy * k))
}
/// A clip that lasts until it is dropped. See `Canvas::clip_scope`.
pub struct ClipScope<'a>(&'a ID2D1RenderTarget);
impl Drop for ClipScope<'_> {
    fn drop(&mut self) {
        unsafe { self.0.PopAxisAlignedClip() }
    }
}
/// A picture with every two by two pixels averaged into one. The pixels are
/// premultiplied, so a clear one adds no colour. An odd size is left alone.
fn halved(img: &Image) -> Option<Image> {
    let (w, h) = (img.width as usize, img.height as usize);
    if w < 2 || h < 2 || w % 2 + h % 2 > 0 || img.pixels.len() != w * h * 4 {
        return None;
    }
    let mut pixels = Vec::with_capacity(w * h);
    for y in (0..h).step_by(2) {
        for x in (0..w * 4).step_by(8) {
            for k in x..x + 4 {
                let at = |dx: usize, dy: usize| img.pixels[(y + dy) * w * 4 + k + dx] as u32;
                pixels.push(((at(0, 0) + at(4, 0) + at(0, 1) + at(4, 1) + 2) / 4) as u8)
            }
        }
    }
    Some(Image {
        pixels,
        width: img.width / 2,
        height: img.height / 2,
    })
}
/// Mix two 0xRRGGBB colors. `t` is the share of `b`.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0., 1.);
    let ch = |s: u32| {
        let (x, y) = ((a >> s & 255) as f32, (b >> s & 255) as f32);
        ((x + (y - x) * t).round() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}
impl Palette {
    /// How deep the sheet's edge is drawn, nought to one. See `lens_of`.
    pub fn lens(self) -> f32 {
        lens_of(self)
    }
}
/// How wide the wall of a glass sheet `h` tall is, from its rim to where the
/// flat face begins.
pub fn wall_depth(lens: f32, h: f32) -> f32 {
    lens_band(lens, h) * 0.62
}
/// The radius for a box set `inset` inside a corner of radius `outer`, so
/// both turn about one centre and the gap between them is even all the way
/// round. Use it for every plate, well and picture inside a sheet. A box set
/// too deep for that keeps a small corner of its own.
pub fn concentric(outer: f32, inset: f32) -> f32 {
    (outer - inset.max(0.)).max(outer.min(3.))
}
impl Renderer {
    /// An outline less a copy of itself drawn in by `depth` at the sides and
    /// the foot and by `top` above. It follows every corner, never touches
    /// what is beside the sheet and needs no layer to draw.
    fn band(
        &self,
        outline: &ID2D1Geometry,
        (x, y, w, h): (f32, f32, f32, f32),
        depth: f32,
        top: f32,
    ) -> Option<ID2D1Geometry> {
        if depth <= 0. || w <= 2. * depth || h <= 2. * depth {
            return None;
        }
        unsafe {
            let inner: ID2D1Geometry =
                if let Ok(round) = outline.cast::<ID2D1RoundedRectangleGeometry>() {
                    // The inner corner turns about the outer one's centre, so
                    // the band is as wide round it as along the sides.
                    let mut own = D2D1_ROUNDED_RECT::default();
                    round.GetRoundedRect(&mut own);
                    let r = (own.radiusX - depth).max(0.);
                    self.factory
                        .CreateRoundedRectangleGeometry(&rounded(
                            x + depth,
                            y + top,
                            w - 2. * depth,
                            h - top - depth,
                            r,
                        ))
                        .ok()?
                        .cast()
                        .ok()?
                } else {
                    // Any other outline is drawn in as a whole, which is close
                    // enough for a band this thin.
                    let (sx, sy) = ((w - 2. * depth) / w, (h - top - depth) / h);
                    self.factory
                        .CreateTransformedGeometry(
                            outline,
                            &Matrix3x2 {
                                M11: sx,
                                M22: sy,
                                M31: x + depth - x * sx,
                                M32: y + top - y * sy,
                                ..Default::default()
                            },
                        )
                        .ok()?
                        .cast()
                        .ok()?
                };
            let pair = [Some(outline.clone()), Some(inner)];
            self.factory
                .CreateGeometryGroup(D2D1_FILL_MODE_ALTERNATE, &pair)
                .ok()?
                .cast()
                .ok()
        }
    }
    /// A ring of a glass sheet's wall, for the compositor: from the rim to
    /// `reach` of the wall's depth. A sheet that starts at the top of its
    /// window hangs from the screen's edge, and has none there.
    pub fn wall(&self, o: &Outline, lens: f32, reach: f32) -> Option<ID2D1Geometry> {
        let b = o.bounds();
        let depth = wall_depth(lens, b.3) * reach;
        let top = if b.1 <= 0.5 { 0. } else { depth };
        self.band(&self.geometry(o, true)?, b, depth, top)
    }
}
/// Bitmaps of more pictures than this are never needed at once: they would
/// cover the largest display twice.
const MUCH: usize = 64 << 20;
impl Canvas<'_> {
    pub fn fade(&self, alpha: f32, draw: impl FnOnce()) {
        if alpha <= 0. {
            return;
        }
        let old = unsafe { self.brush.GetOpacity() };
        self.opacity(old * alpha.min(1.));
        draw();
        self.opacity(old)
    }
    /// How much of what is drawn now is seen, for a brush of the caller's
    /// own: `fade` only reaches the ones made here.
    pub fn faded(&self) -> f32 {
        unsafe { self.brush.GetOpacity() }
    }
    pub fn clip(&self, x: f32, y: f32, w: f32, h: f32, draw: impl FnOnce()) {
        unsafe {
            self.rt
                .PushAxisAlignedClip(&rect(x, y, w, h), D2D1_ANTIALIAS_MODE_ALIASED);
            draw();
            self.rt.PopAxisAlignedClip()
        }
    }
    /// The same as `clip`, for a long body: holds until the guard drops.
    pub fn clip_scope(&self, x: f32, y: f32, w: f32, h: f32) -> ClipScope<'_> {
        unsafe {
            self.rt
                .PushAxisAlignedClip(&rect(x, y, w, h), D2D1_ANTIALIAS_MODE_ALIASED)
        }
        ClipScope(self.rt)
    }
    /// Nearest device pixel, so one-pixel marks stay sharp at any scale.
    pub fn snap(&self, v: f32) -> f32 {
        (v / self.px).round() * self.px
    }
    fn with(&self, m: [f32; 6], draw: impl FnOnce()) {
        unsafe {
            let mut o = Matrix3x2::default();
            self.rt.GetTransform(&mut o);
            self.rt.SetTransform(&Matrix3x2 {
                M11: m[0] * o.M11 + m[1] * o.M21,
                M12: m[0] * o.M12 + m[1] * o.M22,
                M21: m[2] * o.M11 + m[3] * o.M21,
                M22: m[2] * o.M12 + m[3] * o.M22,
                M31: m[4] * o.M11 + m[5] * o.M21 + o.M31,
                M32: m[4] * o.M12 + m[5] * o.M22 + o.M32,
            });
            draw();
            self.rt.SetTransform(&o)
        }
    }
    pub fn local(&self, x: f32, y: f32, s: f32, draw: impl FnOnce()) {
        self.with([s, 0., 0., s, x, y], draw)
    }
    /// Scale each axis about a pivot. Used for the edge-on companion turn.
    pub fn stretch(&self, cx: f32, cy: f32, sx: f32, sy: f32, draw: impl FnOnce()) {
        self.with([sx, 0., 0., sy, cx * (1. - sx), cy * (1. - sy)], draw)
    }
    pub fn rotated(&self, degrees: f32, cx: f32, cy: f32, draw: impl FnOnce()) {
        let (s, c) = degrees.to_radians().sin_cos();
        self.with(
            [c, s, -s, c, cx - cx * c + cy * s, cy - cx * s - cy * c],
            draw,
        )
    }
    fn gradient<T>(
        &self,
        values: &[(f32, u32, f32)],
        f: impl FnOnce(&mut Gradient) -> Option<T>,
    ) -> Option<T> {
        let mut res = self.res.borrow_mut();
        // Animated stop positions make new keys every frame. Start over
        // before the table can hold more than a few frames of them.
        if res.gradients.len() > 192 {
            res.gradients.clear()
        }
        // The same stops are a different gradient on a pale sheet.
        let k = key(values)
            ^ if self.is_pale() {
                0x9e3779b97f4a7c15
            } else {
                0
            }
            ^ self.theme_key();
        match res.gradients.entry(k) {
            std::collections::hash_map::Entry::Occupied(mut slot) => f(slot.get_mut()),
            std::collections::hash_map::Entry::Vacant(slot) => {
                let stops = if values.len() <= 8 {
                    let mut buf = [D2D1_GRADIENT_STOP::default(); 8];
                    for (dst, &(position, n, a)) in buf.iter_mut().zip(values) {
                        *dst = D2D1_GRADIENT_STOP {
                            position,
                            color: self.shown(n, a),
                        };
                    }
                    unsafe {
                        self.rt.CreateGradientStopCollection(
                            &buf[..values.len()],
                            D2D1_GAMMA_2_2,
                            D2D1_EXTEND_MODE_CLAMP,
                        )
                    }
                    .ok()?
                } else {
                    let stops: Vec<_> = values
                        .iter()
                        .map(|&(position, n, a)| D2D1_GRADIENT_STOP {
                            position,
                            color: self.shown(n, a),
                        })
                        .collect();
                    unsafe {
                        self.rt.CreateGradientStopCollection(
                            &stops,
                            D2D1_GAMMA_2_2,
                            D2D1_EXTEND_MODE_CLAMP,
                        )
                    }
                    .ok()?
                };
                f(slot.insert(Gradient {
                    stops,
                    linear: None,
                    radial: None,
                }))
            }
        }
    }
    pub(crate) fn linear_brush(
        &self,
        from: (f32, f32),
        to: (f32, f32),
        values: &[(f32, u32, f32)],
        alpha: f32,
    ) -> Option<ID2D1Brush> {
        let opacity = alpha * unsafe { self.brush.GetOpacity() };
        if opacity <= 0. {
            return None;
        }
        self.gradient(values, |g| unsafe {
            if g.linear.is_none() {
                g.linear = self
                    .rt
                    .CreateLinearGradientBrush(&Default::default(), None, &g.stops)
                    .ok();
            }
            let b = g.linear.as_ref()?;
            b.SetStartPoint(pt(from.0, from.1));
            b.SetEndPoint(pt(to.0, to.1));
            b.SetOpacity(opacity);
            Some(b.clone().into())
        })
    }
    pub(crate) fn radial_brush(
        &self,
        center: (f32, f32),
        radius: (f32, f32),
        values: &[(f32, u32, f32)],
        alpha: f32,
    ) -> Option<ID2D1Brush> {
        let opacity = alpha * unsafe { self.brush.GetOpacity() };
        // These are pools of light. A contrast theme has none.
        if opacity <= 0. || self.theme().is_some() {
            return None;
        }
        self.gradient(values, |g| unsafe {
            if g.radial.is_none() {
                g.radial = self
                    .rt
                    .CreateRadialGradientBrush(&Default::default(), None, &g.stops)
                    .ok();
            }
            let b = g.radial.as_ref()?;
            b.SetCenter(pt(center.0, center.1));
            b.SetGradientOriginOffset(pt(0., 0.));
            b.SetRadiusX(radius.0);
            b.SetRadiusY(radius.1);
            b.SetOpacity(opacity);
            Some(b.clone().into())
        })
    }
    pub fn linear(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        horizontal: bool,
        values: &[(f32, u32, f32)],
    ) {
        let to = if horizontal { (x + w, y) } else { (x, y + h) };
        if let Some(b) = self.linear_brush((x, y), to, values, 1.) {
            unsafe { self.rt.FillRoundedRectangle(&rounded(x, y, w, h, r), &b) }
        }
    }
    /// Many rounded bars that share one gradient, such as a spectrum.
    pub fn bars(
        &self,
        bars: &[(f32, f32, f32, f32)],
        r: f32,
        from: (f32, f32),
        to: (f32, f32),
        values: &[(f32, u32, f32)],
        alpha: f32,
    ) {
        if let Some(b) = self.linear_brush(from, to, values, alpha) {
            for &(x, y, w, h) in bars {
                unsafe { self.rt.FillRoundedRectangle(&rounded(x, y, w, h, r), &b) }
            }
        }
    }
    /// A rounded rectangle lit by a radial gradient.
    pub fn radial(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        center: (f32, f32),
        radius: (f32, f32),
        values: &[(f32, u32, f32)],
        alpha: f32,
    ) {
        if let Some(b) = self.radial_brush(center, radius, values, alpha) {
            let lit = reach::pool(center, radius, values);
            self.within(lit, rect(x, y, w, h), || unsafe {
                self.rt.FillRoundedRectangle(&rounded(x, y, w, h, r), &b)
            })
        }
    }
    pub fn glow(&self, x: f32, y: f32, rx: f32, ry: f32, n: u32, a: f32) {
        if rx <= 0. || ry <= 0. {
            return;
        }
        // Close to a bell curve, so no ring shows where two stops meet.
        let stops = [
            (0., n, 1.),
            (0.2, n, 0.84),
            (0.42, n, 0.5),
            (0.64, n, 0.21),
            (0.84, n, 0.05),
            (1., n, 0.),
        ];
        if let Some(b) = self.radial_brush((x, y), (rx, ry), &stops, a) {
            unsafe {
                self.rt
                    .FillRectangle(&rect(x - rx, y - ry, 2. * rx, 2. * ry), &b)
            }
        }
    }
    pub fn disc(&self, x: f32, y: f32, rx: f32, ry: f32, n: u32, a: f32) {
        unsafe { self.rt.FillEllipse(&ellipse(x, y, rx, ry), self.ink(n, a)) }
    }
    pub fn circle(&self, x: f32, y: f32, rx: f32, ry: f32, n: u32, a: f32, width: f32) {
        let ink = self.ink(n, self.firm(a, width));
        unsafe {
            self.rt
                .DrawEllipse(&ellipse(x, y, rx, ry), ink, width, None)
        }
    }
    /// An ellipse filled with a radial gradient. `center` and `radius` place
    /// the light independently of the shape, as on a lit sphere.
    pub fn disc_radial(
        &self,
        x: f32,
        y: f32,
        rx: f32,
        ry: f32,
        center: (f32, f32),
        radius: (f32, f32),
        values: &[(f32, u32, f32)],
        alpha: f32,
    ) {
        if let Some(b) = self.radial_brush(center, radius, values, alpha) {
            unsafe { self.rt.FillEllipse(&ellipse(x, y, rx, ry), &b) }
        }
    }
    /// An ellipse outline stroked with a linear gradient.
    pub fn circle_linear(
        &self,
        x: f32,
        y: f32,
        rx: f32,
        ry: f32,
        from: (f32, f32),
        to: (f32, f32),
        values: &[(f32, u32, f32)],
        width: f32,
    ) {
        if let Some(b) = self.linear_brush(from, to, values, 1.) {
            unsafe { self.rt.DrawEllipse(&ellipse(x, y, rx, ry), &b, width, None) }
        }
    }
    /// A rounded outline stroked with a linear gradient.
    pub fn ring_linear(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        values: &[(f32, u32, f32)],
        alpha: f32,
        width: f32,
    ) {
        if let Some(b) = self.linear_brush((x, y), (x, y + h), values, alpha) {
            unsafe {
                self.rt
                    .DrawRoundedRectangle(&rounded(x, y, w, h, r), &b, width, None)
            }
        }
    }
    /// Edge light for a raised surface. The hairline is brightest along the
    /// top, where the specular rim sits, and falls away down the sides.
    pub fn lip(&self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        if self.theme().is_some() {
            return;
        }
        self.ring_linear(
            x,
            y,
            w,
            h,
            r,
            &[(0., WHITE, 0.3), (0.5, WHITE, 0.16), (1., WHITE, 0.1)],
            1.,
            self.px,
        );
        self.rim(x + r, y, w - r * 2.)
    }
    pub fn rim(&self, x: f32, y: f32, w: f32) {
        if self.theme().is_some() {
            return;
        }
        self.linear(
            x,
            y,
            w,
            self.px,
            0.,
            true,
            &[
                (0., WHITE, 0.),
                (0.1, WHITE, 0.26),
                (0.3, 0xffffff, 0.56),
                (0.66, LIGHT, 0.15),
                (1., WHITE, 0.),
            ],
        )
    }
    pub fn surface(&self, x: f32, y: f32, w: f32, h: f32, r: f32, p: Palette) {
        if p.glass {
            if let Some(s) = self.round(x, y, w, h, r) {
                self.material(&s, (x, y, w, h), p)
            }
            return;
        }
        self.linear(
            x,
            y,
            w,
            h,
            r,
            false,
            &[(0., p.raised, p.alpha), (1., p.base, p.alpha)],
        );
        let lamp = lamp_of(p);
        if lamp > 0. {
            let (at, reach) = lamp_over((x, y, w, h));
            self.radial(x, y, w, h, r, at, reach, &LAMP, lamp)
        }
        self.grain(x, y, w, h, r)
    }
    /// Fill an outline in its material. A solid is a lit gradient. A glass
    /// is a tint over the compositor's blur, a specular wash from the top
    /// and a grain of frost. `b` is the outline's box.
    pub fn material(&self, s: &Shape, b: (f32, f32, f32, f32), p: Palette) {
        let (x, y, w, h) = b;
        self.inked(false, || {
            if !p.glass {
                self.lit(
                    s,
                    (x, y),
                    (x, y + h),
                    &[(0., p.raised, 1.), (1., p.base, 1.)],
                    1.,
                    0.,
                );
                let lamp = lamp_of(p);
                if lamp > 0. {
                    let (at, reach) = lamp_over(b);
                    self.lit_radial(s, at, reach, &LAMP, lamp);
                    // Without a grain a slope this shallow shows its steps.
                    if let Some(grain) = self.grain_brush(0.008) {
                        self.paint_shape(s, &grain, 0.)
                    }
                }
                return self.bevel(s, b, p);
            }
            let ((light, _), _) = lights(b, p);
            let across = ((light - x) / w.max(1.)).clamp(0., 1.);
            self.solid(s, p.raised, p.alpha, 0.);
            if p.light {
                self.porcelain(s, b, p)
            }
            // The clear glass has a breath of light of its own, or it would
            // have no body over a black desktop. Smoke has none.
            if !p.light && p.smoke < 0.5 {
                self.solid(s, 0xffffff, 0.03, 0.)
            }
            // A dark glass is a smoked one: open under its upper edge and
            // deeper all the way down, as a thick sheet lit from above is.
            // Over a pale desktop that depth is what stops it from being
            // one flat grey, and over any other it brings the colour up.
            if p.smoke > 0. {
                self.lit(
                    s,
                    (x, y),
                    (x, y + h),
                    &[
                        (0., 0x010206, 0.3),
                        (0.3, 0x010206, 0.62),
                        (1., 0x010206, 1.),
                    ],
                    0.46 * p.smoke.min(1.),
                    0.,
                );
                // Some of the light that entered above gathers at the foot
                // of the far side, on its way out.
                self.lit_radial(
                    s,
                    (x + w * (0.8 - 0.6 * across), y + h * 1.1),
                    (w * 0.46, h * 0.7),
                    &LAMP,
                    (p.rim.0 * 0.12).min(0.07),
                )
            }
            // The tint is even. Light arrives from the upper left as a
            // single broad, faint wash. The centre stays clear for the
            // live desktop behind it.
            self.lit_radial(
                s,
                (x + w * (0.22 + 0.56 * across), y - h * 0.35),
                (w * 0.78, h * 1.25),
                &[
                    (0., 0xffffff, p.specular * 0.46),
                    (0.55, 0xffffff, p.specular * 0.12),
                    (1., 0xffffff, 0.),
                ],
                1.,
            );
            // The thickness of the sheet, inside its outline: a polished
            // upper edge and a shaded foot. Both are measured in pixels, so
            // a tall panel and a low dock show the same depth of glass, and
            // both follow the rim, so the edge highlight slider moves them.
            // The stops never change. Only the brush is placed, which keeps
            // a sheet that is changing size from building new gradients.
            let bevel = (h * 0.5).min(18.);
            // A deeper lens moves some of this flat light into the rolled
            // shoulder painted below, so the top edge does not burn out.
            let lens = lens_of(p);
            self.lit(
                s,
                (x, y),
                (x, y + bevel),
                &[
                    (0., 0xffffff, 1.),
                    (0.22, 0xffffff, 0.4),
                    (1., 0xffffff, 0.),
                ],
                (p.rim.0 * 0.22 + p.specular * 0.4) * (1. - 0.3 * lens),
                0.,
            );
            if !p.light && p.smoke <= 0. {
                let reach = (h * 0.6).min(40.);
                self.lit(
                    s,
                    (x, y + h - reach),
                    (x, y + h),
                    &[(0., 0, 0.), (1., 0, 1.)],
                    0.11,
                    0.,
                )
            }
            self.thickness(s, b, p, lens);
            if let Some(grain) = self.grain_brush(0.003 + 0.014 * p.frost) {
                self.paint_shape(s, &grain, 0.)
            }
        })
    }
    /// The band just inside an outline, `depth` wide. See `Renderer::band`.
    /// `b` may start above the outline, as a docked Notch's does. The part
    /// of the outline it hides has no band.
    fn band(&self, s: &Shape, b: (f32, f32, f32, f32), depth: f32) -> Option<Shape> {
        let own = unsafe { s.0.GetBounds(None) }.ok()?;
        let top = depth * (1. - (own.top - b.1) / 18.).clamp(0., 1.);
        self.r.band(&s.0, b, depth, top).map(Shape)
    }
    /// The machined edge of a solid: a line of light just inside its upper
    /// rim that thins down the sides and leaves the foot dark.
    fn bevel(&self, s: &Shape, b: (f32, f32, f32, f32), p: Palette) {
        if p.contrast || p.focus {
            return;
        }
        if let Some(band) = self.band(s, b, 1.75) {
            let (from, to) = slant(b, 0.3);
            self.lit(
                &band,
                from,
                to,
                &[
                    (0., 0xffffff, 1.),
                    (0.35, 0xffffff, 0.36),
                    (0.7, 0xffffff, 0.),
                    (1., 0xffffff, 0.16),
                ],
                p.rim.0 * 0.34,
                0.,
            )
        }
    }
    /// The body of a pale sheet. Over a dark desktop the tone alone leaves
    /// a flat middle grey, so the sheet carries light of its own: full under
    /// the upper edge, thinnest through the middle, and pooled again at the
    /// foot, where light that entered above leaves the glass. It only ever
    /// brightens, so dark ink reads better on it than without.
    fn porcelain(&self, s: &Shape, b: (f32, f32, f32, f32), p: Palette) {
        let (x, y, w, h) = b;
        // A clearer sheet carries less of it.
        let k = (p.alpha / 0.333).clamp(0., 1.);
        self.lit(
            s,
            (x, y),
            (x, y + h),
            &[
                (0., 0xffffff, 0.56),
                (0.3, 0xfcfcff, 0.44),
                (0.72, 0xfafaff, 0.42),
                (1., 0xffffff, 0.5),
            ],
            k,
            0.,
        );
        self.lit_radial(
            s,
            (x + w * 0.5, y + h * 1.06),
            (w * 0.62, (h * 0.62).min(90.)),
            &[
                (0., 0xffffff, 0.44),
                (0.5, 0xffffff, 0.17),
                (1., 0xffffff, 0.),
            ],
            k,
        )
    }
    /// The thickness of a glass sheet, painted where the rim would bend what
    /// is behind it. A thick sheet ends in a curve, and a curve gathers
    /// light: all the way round it brightens toward the rim, more and more
    /// steeply, with no line where it leaves the flat face. Under the near
    /// shoulder it gathers most, and again at the point opposite. The ramp
    /// lies on the rings the compositor lights and joins their steps. The
    /// light is the rim's own, so it goes where `lean` takes it. It is
    /// measured from the top of the box, like the bevel, so a docked Notch
    /// keeps it off screen. Painted with the sheet, never on a timer.
    fn thickness(&self, s: &Shape, b: (f32, f32, f32, f32), p: Palette, lens: f32) {
        let (_, _, w, h) = b;
        if lens <= 0. || w <= 0. || h <= 0. {
            return;
        }
        let (near, far) = lights(b, p);
        let k = (p.rim.0 / 0.75).min(1.);
        let deep = lens_band(lens, h);
        let (from, to) = slant(b, 0.36);
        // An ellipse of light resting on the upper edge: gone one bevel
        // below it, and still two fifths there at the far end.
        let depth = (h * 0.5).min(18.);
        // A light over the middle gathers there, or it would not seem to move.
        let long = spread(p);
        let spread = (w * (2.1 - 0.4 * long), depth + (near.1 - b.1));
        let light = (p.rim.0 * 0.22 + p.specular * 0.4) * 1.45 * lens;
        for (reach, ramp, share) in LENS_FALLOFF {
            let Some(band) = self.band(s, b, deep * reach) else {
                continue;
            };
            self.lit(
                &band,
                from,
                to,
                &[
                    (0., 0xffffff, 1.),
                    (0.4, 0xffffff, 0.42),
                    (0.7, 0xffffff, 0.34),
                    (1., 0xffffff, 0.8),
                ],
                lens * k * ramp * if p.light { 0.7 } else { 0.5 },
                0.,
            );
            if share <= 0. {
                continue;
            }
            self.lit_radial(
                &band,
                near,
                spread,
                &[
                    (0., 0xffffff, 1.),
                    (0.28, 0xffffff, 0.6),
                    (0.62, 0xffffff, 0.22),
                    (1., 0xffffff, 0.),
                ],
                light * share,
            );
            // What entered at the near shoulder leaves opposite it: softer,
            // held to its corner, and wider along the foot than up the side.
            let glint = (h * 0.6).clamp(14., 150.);
            self.lit_radial(
                &band,
                far,
                (glint * 1.9 * long, glint * 0.9),
                &GLINT,
                k * lens * 0.26 * share,
            )
        }
    }
    /// The keyline that keeps a pale sheet's edge on a desktop of its own
    /// tone. Draw it before `material`: the sheet then covers the half that
    /// falls inside the outline, and only a fine dark line outside the rim
    /// is left. Pass an open outline to leave a side clear, as with the rim.
    pub fn keyline(&self, s: &Shape, p: Palette) {
        if p.light && !p.contrast {
            let Ok(b) = (unsafe { s.0.GetBounds(None) }) else {
                return;
            };
            // Firmer at the foot, where the sheet turns away from the light.
            self.inked(false, || {
                self.lit(
                    s,
                    (b.left, b.top),
                    (b.left, b.bottom),
                    &[(0., 0x05070f, 0.2), (1., 0x05070f, 0.4)],
                    1.,
                    1.7,
                )
            })
        }
    }
    /// A glint with its light split. The two colours are the same glint
    /// moved a fraction of a pixel out and in along the light's own
    /// direction, under the white one, so colour shows only where the white
    /// is bright and only on its two sides.
    fn split(&self, s: &Shape, at: (f32, f32), radius: (f32, f32), k: f32, side: f32, p: Palette) {
        let amount = dispersion_of(p);
        if amount <= 0. {
            return;
        }
        // A pale sheet shows a colour sooner, and has no dark to lose it in.
        let ((outer, inner), off, strength) = if p.light {
            (SPLIT_PALE, 0.25 + 0.45 * amount, 0.42)
        } else {
            (SPLIT, 0.35 + 0.65 * amount, 0.8)
        };
        let off = off * side;
        for (hue, off) in [(outer, -off), (inner, off)] {
            let stops = [
                (0., hue, 1.),
                (0.4, hue, 0.55),
                (0.8, hue, 0.08),
                (1., hue, 0.),
            ];
            self.local(off, off, 1., || {
                self.lit_radial_edge(s, at, radius, &stops, k * amount * strength, 1.25)
            })
        }
    }
    /// Light the edge of an outline. Pass an open outline to leave a side
    /// unlit, as the Nook does along the screen edge.
    pub fn material_edge(&self, s: &Shape, b: (f32, f32, f32, f32), p: Palette) {
        let h = b.3;
        let (top, foot) = p.rim;
        self.inked(false, || {
            if let Some(theme) = self.theme() {
                return self.solid(s, theme.text, 1., 2.);
            }
            if p.contrast {
                // Replace the decorative rim. A white glint crossing the
                // dark keyline splits the edge on pale glass at 100% DPI.
                let (ink, a) = if p.light { (0, 0.62) } else { (0xffffff, 0.46) };
                return self.solid(s, ink, a, 2.);
            }
            if p.glass {
                // One light, upper left at rest. It catches the near shoulder
                // and returns, fainter, at the point opposite, and leaves the
                // middle of every side still. Each glint is held to its
                // corner and sized by the sheet's height, so a wide panel
                // is not outlined end to end and a long dock keeps a short
                // one. It runs further along the lit edge than down the
                // side. The sheet's thickness is painted inside the outline
                // by `material`, which keeps this line crisp.
                let near = (h * 0.6).clamp(14., 150.);
                let k = (top / 0.75).min(1.);
                let lens = lens_of(p);
                let (lit, back) = lights(b, p);
                let long = near * spread(p);
                self.split(s, lit, (long * 1.15, near * 0.72), k, 1., p);
                self.split(s, back, (long * 0.9, near * 0.56), k * 0.6, -1., p);
                self.lit_radial_edge(s, lit, (long * 1.7, near), &GLINT, k, 1.);
                self.lit_radial_edge(s, back, (long * 1.36, near * 0.8), &GLINT, k * 0.58, 1.);
                if lens > 0. && !p.light {
                    // A glint on a curved edge has a hot centre that swells
                    // and tapers. The hairline is already near white at its
                    // corner, so the centre is carried by width. A pale
                    // sheet keeps the hairline: a wider white would cross
                    // its keyline.
                    let core = [
                        (0., 0xffffff, 0.9),
                        (0.5, 0xffffff, 0.3),
                        (1., 0xffffff, 0.),
                    ];
                    let width = 1. + 1.2 * lens;
                    self.lit_radial_edge(
                        s,
                        lit,
                        (long * 0.8, near * 0.46),
                        &core,
                        k * lens * 0.6,
                        width,
                    );
                    self.lit_radial_edge(
                        s,
                        back,
                        (long * 0.62, near * 0.36),
                        &core,
                        k * lens * 0.34,
                        width,
                    )
                }
            } else if lamp_of(p) > 0. {
                // A solid is lit by the same lamp, as a fine edge on metal
                // is: one glint near it, and a breath of it opposite.
                let near = (h * 0.6).clamp(14., 150.);
                let (lit, back) = lights(b, p);
                let k = (top * 1.5).min(0.6);
                self.lit_radial_edge(s, lit, (near * 2.2, near), &GLINT, k, self.px);
                self.lit_radial_edge(s, back, (near * 1.7, near * 0.8), &GLINT, k * 0.4, self.px)
            }
            // The hairline itself is never even: it opens bright, goes quiet
            // along the far end of the top, and lifts a little where the
            // light leaves. Focus keeps the plain fall from top to foot.
            let even = if p.glass { 0.62 } else { 1. };
            let (from, to) = slant(b, if p.focus { 0. } else { 0.34 });
            let (open, rest, close) = if p.focus {
                (top, (top + foot) / 2.4, foot)
            } else {
                (top * 1.12, (top + foot) / 2.6, foot.max(top * 0.42))
            };
            self.lit(
                s,
                from,
                to,
                &[
                    (0., 0xffffff, (open * even).min(1.)),
                    (0.55, 0xffffff, rest * even),
                    (1., 0xffffff, close * even),
                ],
                1.,
                if p.glass { 1. } else { self.px },
            )
        })
    }
    /// Erase everything inside an outline. A glass sheet is see-through, so
    /// the shadow it casts must not also lie under it.
    pub fn punch(&self, s: &Shape) {
        unsafe {
            let Ok(dc) = self.rt.cast::<ID2D1DeviceContext>() else {
                return;
            };
            dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY);
            self.brush.SetColor(&color(0, 0.));
            let old = self.brush.GetOpacity();
            self.brush.SetOpacity(1.);
            self.rt.FillGeometry(&s.0, &self.brush, None);
            self.brush.SetOpacity(old);
            dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER)
        }
    }
    /// The shadow a surface casts, cleared from under a glass one.
    pub fn cast_shadow(&self, s: &Shape, b: (f32, f32, f32, f32), r: f32, depth: f32, p: Palette) {
        self.inked(false, || {
            self.shade(b, r, depth, p);
            if p.glass {
                self.punch(s)
            }
        })
    }
    /// A sheet's shadow at the depth its look asks for. A pale sheet casts a
    /// thinner, cooler one: it sits on bright desktops, where a black one is
    /// soot.
    pub(crate) fn shade(&self, b: (f32, f32, f32, f32), r: f32, depth: f32, p: Palette) {
        let k = p.shadow.clamp(0., 2.);
        if k <= 0. {
            return;
        }
        // Up to the designed strength a shadow thins. Past it, it also
        // reaches further, the way a higher sheet's would.
        let reach = depth * (0.7 + 0.3 * k);
        self.fade(k.min(1.), || self.fall(b, r, reach, p.light))
    }
    /// A whole rounded surface: shadow, material and edge.
    pub fn sheet(&self, x: f32, y: f32, w: f32, h: f32, r: f32, p: Palette, depth: f32) {
        if let Some(s) = self.round(x, y, w, h, r) {
            let b = (x, y, w, h);
            self.cast_shadow(&s, b, r, depth, p);
            self.keyline(&s, p);
            self.material(&s, b, p);
            self.material_edge(&s, b, p)
        }
    }
    pub fn wash(&self, x: f32, y: f32, w: f32, h: f32, r: f32, t: f32) {
        if t <= 0. {
            return;
        }
        let amount = t.min(1.);
        // Let the surface underneath provide the colour, even over glass.
        let strength = if t > 1. { 0.16 } else { 0.095 };
        self.fill(x, y, w, h, r, WHITE, strength * amount);
        self.ring(x, y, w, h, r, WHITE, 0.052 * amount, self.px)
    }
    /// An inset selection moves with the caller's spring. The darkest
    /// point is under the trailing accessories to keep shortcut hints legible.
    pub fn selection(&self, x: f32, y: f32, w: f32, h: f32, r: f32, hue: u32, skin: Palette) {
        if let Some(theme) = self.theme() {
            // A frame, so the words on it keep the colour they are read in.
            return self.inked(false, || {
                self.ring(x + 1., y + 1., w - 2., h - 2., r, theme.highlight, 1., 2.)
            });
        }
        if skin.focus {
            // A neutral face leaves the accent for matched text and actions.
            // The canvas maps white to dark ink on pale sheets.
            self.fill(x, y, w, h, r, WHITE, if skin.light { 0.085 } else { 0.105 });
            if skin.contrast {
                self.ring(x, y, w, h, r, WHITE, 0.45, self.px);
            }
            return;
        }
        // Use luminance for selection on black, reserving stronger color for icons.
        let hue = if self.is_pale() {
            hue
        } else {
            mix(hue, 0x888888, 0.72)
        };
        self.fill(
            x,
            y,
            w,
            h,
            r,
            WHITE,
            // Glass brings light of its own from behind.
            if self.is_pale() || skin.glass {
                0.045
            } else {
                0.067
            },
        );
        self.linear(
            x,
            y,
            w,
            h,
            r,
            true,
            &[(0., hue, 0.22), (0.65, hue, 0.14), (1., hue, 0.10)],
        );
        // A slope of a few levels across a wide row would show as stripes.
        if let Some(grain) = self.grain_brush(0.012) {
            unsafe {
                self.rt
                    .FillRoundedRectangle(&rounded(x, y, w, h, r), &grain)
            }
        }
        // A narrow reflection rolls across the same plate in Search,
        // menus and both Notches. Keep the centre clear for labels.
        // Light stays light on a pale sheet: turned to ink it was a smudge.
        if !skin.contrast && skin.glass_lens > 0. {
            self.inked(false, || {
                self.radial(
                    x,
                    y,
                    w,
                    h,
                    r,
                    (x + w * 0.28, y),
                    (w * 0.46, h * 0.45),
                    &[(0., WHITE, 0.15), (1., WHITE, 0.)],
                    skin.glass_lens * if skin.light { 2. } else { 1. },
                )
            });
        }
        if skin.contrast {
            return self.ring(x, y, w, h, r, WHITE, 0.48, self.px);
        }
        self.ring(x, y, w, h, r, hue, 0.24, self.px);
        // A raised plate of glass has the rim its sheet has, in small.
        if skin.glass_lens > 0. {
            self.inked(false, || {
                self.ring_linear(
                    x,
                    y,
                    w,
                    h,
                    r,
                    &[
                        (0., 0xffffff, 0.34),
                        (0.4, 0xffffff, 0.07),
                        (1., 0xffffff, 0.13),
                    ],
                    (0.5 + 0.5 * skin.glass_lens) * if skin.light { 1.8 } else { 1. },
                    self.px,
                )
            })
        }
    }
    /// The raised key-switch plate under a chosen row.
    pub fn plate(&self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        self.linear(
            x,
            y,
            w,
            h,
            r,
            false,
            &[(0., 0x202020, 1.), (1., 0x181818, 1.)],
        );
        self.ring(x, y, w, h, r, WHITE, 0.065, self.px);
        self.fill(x + r, y, w - 2. * r, self.px, 0., WHITE, 0.16)
    }
    /// A recessed well. Darker than its surface, with a lit lower lip.
    pub fn well(&self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        self.fill(x, y, w, h, r, 0x060607, 1.);
        // The shade under the upper lip. A shadow keeps its black on a pale
        // sheet, so there it is a breath of grey instead of a dark band.
        let shade = if self.is_pale() { 0.09 } else { 0.42 };
        self.linear(
            x,
            y,
            w,
            (h * 0.5).min(10.),
            r,
            false,
            &[(0., 0, shade), (1., 0, 0.)],
        );
        self.ring(x, y, w, h, r, WHITE, 0.075, self.px);
        self.fill(x + r, y + h, w - 2. * r, self.px, 0., WHITE, 0.05)
    }
    /// A lit well, the tile behind a glyph. A solid dark tile, tinted from
    /// the top down to a deep foot, with light pooled behind the glyph, a
    /// crisp top edge, a hairline rim and a dark lower lip. `hue` warms the
    /// graphite a little.
    pub fn lit_well(&self, x: f32, y: f32, s: f32, r: f32, hue: u32) {
        let body = mix(0x767682, hue, 0.3);
        self.fill(x, y, s, s, r, 0x0c0c0f, 1.);
        self.linear(
            x,
            y,
            s,
            s,
            r,
            false,
            &[(0., body, 0.3), (1., 0x121216, 0.9)],
        );
        self.radial(
            x,
            y,
            s,
            s,
            r,
            (x + s / 2., y + s * 0.52),
            (s * 0.62, s * 0.58),
            &[(0., body, 0.26), (0.74, body, 0.), (1., body, 0.)],
            1.,
        );
        self.ring(x, y, s, s, r, body, 0.2, self.px);
        self.fill(x + r, y, s - 2. * r, self.px, 0., 0xffffff, 0.26);
        self.fill(x + r, y + s - self.px, s - 2. * r, self.px, 0., 0, 0.5)
    }
    /// A small window under an app that has one. A second slides up behind
    /// it for `twin`, and the one in use, `front`, has its light on.
    pub fn window_tabs(
        &self,
        (x, y): (f32, f32),
        (twin, front, hot): (f32, f32, f32),
        p: Palette,
        hue: Option<u32>,
    ) {
        let ink = hue.unwrap_or(WHITE);
        let edge = if p.contrast { 1.55 } else { 1.18 };
        let left = x - 4. - 1.5 * twin;
        let top = y - 2.5 + twin;
        let alpha = if p.contrast {
            1.
        } else {
            0.72 + 0.28 * hot.max(front).clamp(0., 1.)
        };
        if twin > 0. {
            self.stroke(
                left + 3.,
                top - 2.,
                &[
                    Path::Line(left + 10., top - 2.),
                    Path::Line(left + 10., top + 2.),
                ],
                ink,
                twin * alpha,
                edge,
            );
        }
        if front > 0. {
            self.fill(left, top, 7.6, 4.8, 1.25, ink, front)
        }
        self.ring(left, top, 7.6, 4.8, 1.25, ink, alpha, edge);
        self.fill(left + 0.4, top, 6.8, 1.1, 0.5, ink, alpha);
    }
    pub fn running(&self, x: f32, y: f32, length: f32, vertical: bool, t: f32, p: Palette) {
        self.running_in(x, y, length, vertical, t, p, None)
    }
    /// The same bar in a colour that means something, such as amber for an
    /// app that asks for its user.
    #[allow(clippy::too_many_arguments)]
    pub fn running_in(
        &self,
        x: f32,
        y: f32,
        length: f32,
        vertical: bool,
        t: f32,
        p: Palette,
        hue: Option<u32>,
    ) {
        let t = t.clamp(0., 1.);
        let thickness = 2.5 + 0.7 * t;
        let (w, h) = if vertical {
            (thickness, length)
        } else {
            (length + 4. * t, thickness)
        };
        // Dither is a printed page: a mark is flat, square and on the pixels.
        if p.dither > 0. && !p.contrast {
            let (w, h) = (self.snap(w), self.snap(h.max(2.)));
            let (x, y) = (self.snap(x - w / 2.), self.snap(y - h / 2.));
            // Solid, so the printed light behind it does not show through.
            return self.fill(x, y, w, h, 0., hue.unwrap_or(mix(0xc4c4ca, WHITE, t)), 1.);
        }
        if p.glass && !p.light && !p.contrast {
            // What shows through can be as bright as the mark. A thin shade
            // round it keeps the two apart.
            let r = thickness / 2. + 1.;
            self.fill(x - w / 2. - 1., y - h / 2. - 1., w + 2., h + 2., r, 0, 0.26)
        } else if !p.contrast && !p.focus {
            let glow = hue.unwrap_or(PEARL);
            self.glow(x, y, w * 0.72 + 3., h * 0.72 + 3., glow, 0.32 + 0.18 * t);
        }
        self.fill(
            x - w / 2.,
            y - h / 2.,
            w,
            h,
            thickness / 2.,
            hue.unwrap_or(PEARL),
            if hue.is_some() { 1. } else { 0.77 + 0.23 * t },
        );
        if t > 0. && hue.is_none() {
            self.fill(x - w / 2., y - h / 2., w, h, thickness / 2., 0xffffff, t)
        }
    }
    pub(crate) fn bitmap(&self, img: &Image) -> Result<ID2D1Bitmap> {
        if !(1..=16384).contains(&img.width)
            || !(1..=16384).contains(&img.height)
            || img.pixels.len() as u64 != u64::from(img.width) * u64::from(img.height) * 4
        {
            return Err(windows::Win32::Foundation::E_INVALIDARG.into());
        }
        unsafe {
            self.rt.CreateBitmap(
                D2D_SIZE_U {
                    width: img.width,
                    height: img.height,
                },
                Some(img.pixels.as_ptr().cast()),
                img.width * 4,
                &D2D1_BITMAP_PROPERTIES {
                    pixelFormat: props(1.).pixelFormat,
                    dpiX: 96.,
                    dpiY: 96.,
                },
            )
        }
    }
    pub fn grain(&self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        if let Some(brush) = self.grain_brush(0.008).filter(|_| self.theme().is_none()) {
            unsafe {
                self.rt
                    .FillRoundedRectangle(&rounded(x, y, w, h, r), &brush)
            }
        }
    }
    fn grain_brush(&self, alpha: f32) -> Option<ID2D1Brush> {
        static NOISE: std::sync::LazyLock<Image> = std::sync::LazyLock::new(|| {
            let mut seed = 56789u32;
            let pixels = (0..4096)
                .flat_map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    let v = seed as u8;
                    [v, v, v, 255]
                })
                .collect();
            Image {
                pixels,
                width: 64,
                height: 64,
            }
        });
        unsafe {
            let cached = self.res.borrow().grain.clone();
            let brush = match cached {
                Some(b) => b,
                None => {
                    let bitmap = self.bitmap(&NOISE).ok()?;
                    let props = D2D1_BITMAP_BRUSH_PROPERTIES {
                        extendModeX: D2D1_EXTEND_MODE_WRAP,
                        extendModeY: D2D1_EXTEND_MODE_WRAP,
                        interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                    };
                    let b = self
                        .rt
                        .CreateBitmapBrush(&bitmap, Some(&props), None)
                        .ok()?;
                    self.res.borrow_mut().grain = Some(b.clone());
                    b
                }
            };
            brush.SetOpacity(alpha * self.brush.GetOpacity());
            brush.SetTransform(&Matrix3x2 {
                M11: self.px,
                M22: self.px,
                ..Default::default()
            });
            Some(brush.into())
        }
    }
    /// A picture clipped to an outline, such as a wallpaper behind glass.
    pub fn image_in(&self, s: &Shape, img: &Image, x: f32, y: f32, w: f32, h: f32) {
        unsafe {
            let Ok(bitmap) = self.bitmap(img) else { return };
            if let Ok(b) = self.rt.CreateBitmapBrush(&bitmap, None, None) {
                b.SetOpacity(self.brush.GetOpacity());
                b.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
                b.SetTransform(&Matrix3x2 {
                    M11: w / img.width as f32,
                    M22: h / img.height as f32,
                    M31: x,
                    M32: y,
                    ..Default::default()
                });
                self.paint_shape(s, &b, 0.)
            }
        }
    }
    pub(crate) fn cached_bitmap(&self, img: &std::sync::Arc<Image>) -> Result<ID2D1Bitmap> {
        self.kept_bitmap(img, Default::default(), |c| c.bitmap(img))
    }
    /// The bitmap of a picture, or of what `frame` makes of it, from the
    /// last time it was drawn.
    pub(crate) fn kept_bitmap(
        &self,
        img: &std::sync::Arc<Image>,
        frame: framed::Frame,
        make: impl FnOnce(&Self) -> Result<ID2D1Bitmap>,
    ) -> Result<ID2D1Bitmap> {
        let key = (std::sync::Arc::as_ptr(img) as usize, frame);
        if let Some(entry) = self.res.borrow().bitmaps.get(&key) {
            if entry.weak.strong_count() > 0 {
                return Ok(entry.bitmap.clone());
            }
        }
        let bitmap = make(self)?;
        let mut res = self.res.borrow_mut();
        let most = 64 + res.more_bitmaps;
        let full = |res: &Resources| res.bitmaps.len() >= most || res.bitmap_bytes > MUCH;
        if full(&res) {
            res.drop_dead();
            if full(&res) {
                res.bitmaps.clear();
                res.bitmap_bytes = 0
            }
        }
        res.bitmap_bytes += img.pixels.len();
        res.bitmaps.insert(
            key,
            CachedBitmap {
                weak: std::sync::Arc::downgrade(img),
                bitmap: bitmap.clone(),
                half: None,
                brush: None,
            },
        );
        Ok(bitmap)
    }
    /// The picture at half its size, or none where there is nothing to gain.
    /// A live surface samples four texels a pixel. Below half size that skips
    /// some, and an icon growing under the pointer shimmers.
    fn half_bitmap(&self, img: &std::sync::Arc<Image>, w: f32) -> Option<ID2D1Bitmap> {
        if self.context.is_some() || (w / self.px) * 2. > img.width as f32 {
            return None;
        }
        let key = (std::sync::Arc::as_ptr(img) as usize, Default::default());
        self.cached_bitmap(img).ok()?;
        if let Some(half) = &self.res.borrow().bitmaps.get(&key)?.half {
            return Some(half.clone());
        }
        let half = self.bitmap(&halved(img)?).ok()?;
        self.res.borrow_mut().bitmaps.get_mut(&key)?.half = Some(half.clone());
        Some(half)
    }
    fn cached_bitmap_brush(&self, img: &std::sync::Arc<Image>) -> Result<ID2D1BitmapBrush> {
        let key = (std::sync::Arc::as_ptr(img) as usize, Default::default());
        if let Some(entry) = self.res.borrow().bitmaps.get(&key) {
            if entry.weak.strong_count() > 0 {
                if let Some(b) = &entry.brush {
                    return Ok(b.clone());
                }
            }
        }
        let bitmap = self.cached_bitmap(img)?;
        let brush = unsafe { self.rt.CreateBitmapBrush(&bitmap, None, None)? };
        if let Some(entry) = self.res.borrow_mut().bitmaps.get_mut(&key) {
            if entry.weak.strong_count() > 0 {
                entry.brush = Some(brush.clone());
            }
        }
        Ok(brush)
    }
    fn draw_bitmap(&self, bitmap: &ID2D1Bitmap, x: f32, y: f32, w: f32, h: f32) {
        unsafe {
            if let Some(dc) = &self.context {
                dc.DrawBitmap(
                    bitmap,
                    Some(&rect(x, y, w, h)),
                    self.brush.GetOpacity(),
                    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                    None,
                    None,
                );
                return;
            }
            self.rt.DrawBitmap(
                bitmap,
                Some(&rect(x, y, w, h)),
                self.brush.GetOpacity(),
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            )
        }
    }
    pub fn image(&self, img: &Image, x: f32, y: f32, w: f32, h: f32) {
        if let Ok(bitmap) = self.bitmap(img) {
            self.draw_bitmap(&bitmap, x, y, w, h)
        }
    }
    pub fn image_arc(&self, img: &std::sync::Arc<Image>, x: f32, y: f32, w: f32, h: f32) {
        if let Some(half) = self.half_bitmap(img, w) {
            self.draw_bitmap(&half, x, y, w, h)
        } else if let Ok(bitmap) = self.cached_bitmap(img) {
            self.draw_bitmap(&bitmap, x, y, w, h)
        }
    }
    fn draw_rounded_brush(
        &self,
        b: &ID2D1BitmapBrush,
        img: &Image,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        gloss: bool,
    ) {
        unsafe {
            b.SetOpacity(self.brush.GetOpacity());
            b.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
            b.SetTransform(&Matrix3x2 {
                M11: w / img.width as f32,
                M22: h / img.height as f32,
                M31: x,
                M32: y,
                ..Default::default()
            });
            self.rt.FillRoundedRectangle(&rounded(x, y, w, h, r), b);
            if gloss {
                self.sheen(x, y, w, h, r)
            }
        }
    }
    pub fn rounded_image(&self, img: &Image, x: f32, y: f32, w: f32, h: f32, r: f32, gloss: bool) {
        unsafe {
            let Ok(bitmap) = self.bitmap(img) else { return };
            if let Ok(b) = self.rt.CreateBitmapBrush(&bitmap, None, None) {
                self.draw_rounded_brush(&b, img, x, y, w, h, r, gloss)
            }
        }
    }
    pub fn rounded_image_arc(
        &self,
        img: &std::sync::Arc<Image>,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        gloss: bool,
    ) {
        if let Ok(b) = self.cached_bitmap_brush(img) {
            self.draw_rounded_brush(&b, img, x, y, w, h, r, gloss)
        }
    }
    pub fn sheen(&self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        self.linear(
            x,
            y,
            w,
            h,
            r,
            false,
            &[
                (0., WHITE, 0.29),
                (0.12, WHITE, 0.08),
                (0.45, WHITE, 0.),
                (0.8, 0, 0.),
                (1., 0, 0.20),
            ],
        );
        self.ring(x + 0.5, y + 0.5, w - 1., h - 1., r - 0.5, WHITE, 0.31, 1.);
        self.rim(x + r, y, w - 2. * r)
    }
    /// A dashed hairline. `phase` slides the dashes along the outline.
    pub fn dashed(&self, x: f32, y: f32, w: f32, h: f32, r: f32, n: u32, a: f32, phase: f32) {
        let bits = phase.to_bits();
        let style = {
            let cached = self
                .r
                .dashed
                .borrow()
                .as_ref()
                .and_then(|(k, s)| (*k == bits).then(|| s.clone()));
            match cached {
                Some(s) => Some(s),
                None => unsafe {
                    self.r
                        .factory
                        .CreateStrokeStyle(
                            &D2D1_STROKE_STYLE_PROPERTIES {
                                dashStyle: D2D1_DASH_STYLE_CUSTOM,
                                dashCap: D2D1_CAP_STYLE_ROUND,
                                miterLimit: 1.,
                                dashOffset: phase,
                                ..Default::default()
                            },
                            Some(&[3.2, 3.6]),
                        )
                        .ok()
                        .inspect(|s| *self.r.dashed.borrow_mut() = Some((bits, s.clone())))
                },
            }
        };
        if let Some(style) = style {
            unsafe {
                self.rt.DrawRoundedRectangle(
                    &rounded(x, y, w, h, r),
                    self.ink(n, self.firm(a, 1.)),
                    1.,
                    &style,
                )
            }
        }
    }
}
