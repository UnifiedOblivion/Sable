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
/// A clip that lasts until it is dropped. See `Canvas::clip_scope`.
pub struct ClipScope<'a>(&'a ID2D1RenderTarget);
impl Drop for ClipScope<'_> {
    fn drop(&mut self) {
        unsafe { self.0.PopAxisAlignedClip() }
    }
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
            };
        if let std::collections::hash_map::Entry::Vacant(slot) = res.gradients.entry(k) {
            let stops: Vec<_> = values
                .iter()
                .map(|&(position, n, a)| D2D1_GRADIENT_STOP {
                    position,
                    color: color(self.tone(n), a),
                })
                .collect();
            let stops = unsafe {
                self.rt
                    .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
            }
            .ok()?;
            slot.insert(Gradient {
                stops,
                linear: None,
                radial: None,
            });
        }
        f(res.gradients.get_mut(&k)?)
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
        if opacity <= 0. {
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
            unsafe { self.rt.FillRoundedRectangle(&rounded(x, y, w, h, r), &b) }
        }
    }
    pub fn glow(&self, x: f32, y: f32, rx: f32, ry: f32, n: u32, a: f32) {
        if rx <= 0. || ry <= 0. {
            return;
        }
        let stops = [(0., n, 1.), (0.46, n, 0.46), (0.82, n, 0.09), (1., n, 0.)];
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
        unsafe {
            self.rt
                .DrawEllipse(&ellipse(x, y, rx, ry), self.ink(n, a), width, None)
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
        self.linear(
            x,
            y,
            w,
            self.px,
            0.,
            true,
            &[
                (0., WHITE, 0.),
                (0.24, WHITE, 0.24),
                (0.53, 0xffffff, 0.63),
                (0.87, LIGHT, 0.17),
                (1., WHITE, 0.),
            ],
        )
    }
    pub fn shadow(&self, x: f32, y: f32, w: f32, h: f32, r: f32, d: f32) {
        for i in (1..=6).rev() {
            let t = i as f32 / 6.;
            let v = t * d;
            self.fill(
                x - v,
                y - v * 0.62 + d * 0.22,
                w + 2. * v,
                h + v * 1.53,
                r + v,
                0x010107,
                0.19 * (1. - t) + 0.019,
            )
        }
        self.fill(x - 1., y + 2., w + 2., h + 1., r + 1., 0x010106, 0.32)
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
        self.grain(x, y, w, h, r)
    }
    /// Fill an outline in its material. A solid is a lit gradient. A glass
    /// is a tint over the compositor's blur, a specular wash from the top
    /// and a grain of frost. `b` is the outline's box.
    pub fn material(&self, s: &Shape, b: (f32, f32, f32, f32), p: Palette) {
        let (x, y, _, h) = b;
        self.inked(false, || {
            if !p.glass {
                return self.lit(
                    s,
                    (x, y),
                    (x, y + h),
                    &[(0., p.raised, 1.), (1., p.base, 1.)],
                    1.,
                    0.,
                );
            }
            self.solid(s, p.raised, p.alpha, 0.);
            if p.specular > 0. {
                self.lit(
                    s,
                    (x, y),
                    (x, y + h),
                    &[(0., 0xffffff, p.specular), (0.5, 0xffffff, 0.)],
                    1.,
                    0.,
                )
            }
            if let Some(grain) = self.grain_brush(0.014 + 0.07 * p.frost) {
                self.paint_shape(s, &grain, 0.)
            }
        })
    }
    /// Light the edge of an outline. Pass an open outline to leave a side
    /// unlit, as the Nook does along the screen edge.
    pub fn material_edge(&self, s: &Shape, b: (f32, f32, f32, f32), p: Palette) {
        let (x, y, w, h) = b;
        let (top, foot) = p.rim;
        self.inked(false, || {
            if p.light {
                // A dark keyline outside the white rim keeps the sheet's
                // edge on a pale desktop.
                self.solid(s, 0, 0.22, 2.6)
            }
            if p.glass {
                // The thickness of the sheet: lit from above, shaded below.
                let (lit, shade) = if p.light { (0.34, 0.05) } else { (0.16, 0.16) };
                self.lit(
                    s,
                    (x, y),
                    (x, y + h),
                    &[
                        (0., 0xffffff, lit),
                        (0.4, 0xffffff, 0.),
                        (0.6, 0, 0.),
                        (1., 0, shade),
                    ],
                    1.,
                    3.,
                );
                // Light splits along a glass edge: cool on one end, warm on
                // the other.
                self.lit(
                    s,
                    (x, y),
                    (x + w, y),
                    &[
                        (0., 0x9db4ff, 0.42),
                        (0.34, 0x9db4ff, 0.),
                        (0.66, 0xffb38a, 0.),
                        (1., 0xffb38a, 0.36),
                    ],
                    (top / 0.8).min(1.2),
                    1.4,
                )
            }
            self.lit(
                s,
                (x, y),
                (x, y + h),
                &[
                    (0., 0xffffff, top),
                    (0.55, 0xffffff, (top + foot) / 2.4),
                    (1., 0xffffff, foot),
                ],
                1.,
                if p.glass { 1.2 } else { self.px },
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
            self.fade(if p.light { 0.5 } else { 1. }, || {
                self.shadow(b.0, b.1, b.2, b.3, r, depth)
            });
            if p.glass {
                self.punch(s)
            }
        })
    }
    /// A whole rounded surface: shadow, material and edge.
    pub fn sheet(&self, x: f32, y: f32, w: f32, h: f32, r: f32, p: Palette, depth: f32) {
        if let Some(s) = self.round(x, y, w, h, r) {
            let b = (x, y, w, h);
            self.cast_shadow(&s, b, r, depth, p);
            self.material(&s, b, p);
            self.material_edge(&s, b, p)
        }
    }
    pub fn wash(&self, x: f32, y: f32, w: f32, h: f32, r: f32, t: f32) {
        if t <= 0. {
            return;
        }
        self.fill(
            x,
            y,
            w,
            h,
            r,
            if t > 1. { 0x222227 } else { 0x19191d },
            t.min(1.),
        );
        self.ring(x, y, w, h, r, WHITE, 0.08 * t.min(1.), self.px)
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
            &[(0., 0x26262b, 1.), (1., 0x1f1f24, 1.)],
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
    pub fn running(&self, x: f32, y: f32, length: f32, vertical: bool, t: f32) {
        let (w, h) = if vertical {
            (2.5, length)
        } else {
            (length + 2. * t, 2.5)
        };
        self.glow(x, y, w * 0.72 + 3., h * 0.72 + 3., PEARL, 0.32 + 0.18 * t);
        self.fill(x - w / 2., y - h / 2., w, h, 1.25, PEARL, 0.77 + 0.23 * t);
        if t > 0. {
            self.fill(x - w / 2., y - h / 2., w, h, 1.25, 0xffffff, t)
        }
    }
    fn bitmap(&self, img: &Image) -> Result<ID2D1Bitmap> {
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
        if let Some(brush) = self.grain_brush(0.008) {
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
    pub fn image(&self, img: &Image, x: f32, y: f32, w: f32, h: f32) {
        if let Ok(bitmap) = self.bitmap(img) {
            unsafe {
                if let Some(dc) = &self.context {
                    dc.DrawBitmap(
                        &bitmap,
                        Some(&rect(x, y, w, h)),
                        self.brush.GetOpacity(),
                        D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                        None,
                        None,
                    );
                    return;
                }
                self.rt.DrawBitmap(
                    &bitmap,
                    Some(&rect(x, y, w, h)),
                    self.brush.GetOpacity(),
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                )
            }
        }
    }
    pub fn rounded_image(&self, img: &Image, x: f32, y: f32, w: f32, h: f32, r: f32, gloss: bool) {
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
                self.rt.FillRoundedRectangle(&rounded(x, y, w, h, r), &b);
                if gloss {
                    self.sheen(x, y, w, h, r)
                }
            }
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
        unsafe {
            if let Ok(style) = self.r.factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    dashStyle: D2D1_DASH_STYLE_CUSTOM,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    miterLimit: 1.,
                    dashOffset: phase,
                    ..Default::default()
                },
                Some(&[3.2, 3.6]),
            ) {
                self.rt
                    .DrawRoundedRectangle(&rounded(x, y, w, h, r), self.ink(n, a), 1., &style)
            }
        }
    }
}
