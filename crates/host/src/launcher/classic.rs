//! The Classic list: every result on two lines of one height, with a word
//! about it at the end of its row. Picking an app for the Dock uses it too.
use super::*;

impl Launcher {
    pub(super) fn classic_list(&self, c: &Canvas, p: Palette, open: f32) {
        self.draw_plate(c, p);
        for at in self.visible() {
            let (offset, shown) = self.settle.seat(at.i);
            let y = at.y + offset;
            let e = self.search.entry(self.search.hits[at.i].id).unwrap();
            // Each row carries its own light: how far it has arrived, and
            // how much of it is inside the list.
            c.opacity(open * shown * self.edge(y, at.h).max(0.12));
            if at.head {
                self.classic_head(c, at.i, e, y, p)
            }
            let r = self.plate_radius(c, p);
            c.wash(at.x, y + 1., at.w, at.h - 2., r, self.warmth(at.i));
            self.classic_row(c, e, at.i, y + at.h / 2., p)
        }
        c.opacity(open)
    }
    fn classic_head(&self, c: &Canvas, i: usize, e: &Entry, y: f32, p: Palette) {
        let secondary = p.secondary_ink();
        let own = if self.direct(e).is_some_and(direct::Target::web) {
            "WEB"
        } else {
            kind_heading(e.kind, self.pinning.is_some())
        };
        let label = self.sections.get(i).copied().unwrap_or(own);
        if p.focus {
            return c.text(section_title(label), 26., y - 12., 260., 12., 1, secondary);
        }
        let rule = 36. + c.measure(label, 11.5, 1);
        c.text(label, 26., y - 12., 260., 11.5, 1, secondary);
        c.linear(
            rule,
            c.snap(y - 12.),
            (self.left() - 26. - rule).max(0.),
            c.px,
            0.,
            true,
            &[(0., WHITE, 0.11), (1., WHITE, 0.)],
        )
    }
    fn classic_row(&self, c: &Canvas, e: &Entry, i: usize, mid: f32, p: Palette) {
        let (left, secondary) = (self.left(), p.secondary_ink());
        let selected = self.search.index() == i;
        let app = self.app(e);
        if selected {
            c.fill(left - 54., mid - 11., 28., 22., 7., WHITE, 0.085);
            c.glyph(Glyph::Return, left - 49., mid - 9., 18., WHITE)
        }
        let compact = self.prefs.launcher_density == LauncherDensity::Compact;
        let size = if compact { 22. } else { 28. };
        let web = self.web_row && e.target.as_ref() == "web";
        if web {
            // The same globe the notch turns into while it searches.
            c.meridian_globe(26., mid - size / 2., size, 0.6, self.hue)
        } else {
            self.icon(c, e, (26., mid - size / 2., size), self.sheen(i), p)
        }
        if app.is_some_and(|a| !a.windows.is_empty()) {
            c.running(18., mid, 16., true, f32::from(selected), p)
        }
        if let Some(d) = self.direct(e) {
            let x = if compact { 62. } else { 72. };
            let room = left - x - 65.;
            c.text(&e.title, x, mid - 8., room, 13.5, 1, WHITE);
            c.text(&d.detail(), x, mid + 8., room, 12., 0, secondary);
            return;
        }
        if let Some(info) = e.file_info.as_deref() {
            return self.classic_file(c, e, info, mid, p);
        }
        // The home list is long, so it keeps to one line for each.
        let compact = compact || !self.sections.is_empty();
        c.label(
            &self.title(e),
            if compact { 62. } else { 72. },
            if compact { mid } else { mid - 9. },
            left - 230.,
            if compact { 13. } else { 13.5 },
            1,
            WHITE,
            &self.query,
            self.classic_mark(p),
        );
        if let Some(a) = self.artifact(e).filter(|_| !compact) {
            let (kind, size, age) = crate::shelf::caption(a);
            let y = mid + 9.;
            c.text(kind, 72., y, 164., 12., 0, secondary);
            if !size.is_empty() {
                c.text(&size, 154., y, 110., 11.5, 2, LIGHT);
            }
            c.text_right(&age, left - 234., y, 80., 11.5, 0, secondary);
        } else if !compact {
            let subtitle = if let Some(a) = app {
                if a.source == "MSIX" {
                    "Windows  ›  Packaged app".into()
                } else {
                    std::path::Path::new(&a.target)
                        .parent()
                        .map_or_else(|| a.source.to_owned(), |p| p.display().to_string())
                }
            } else if web {
                "Opens in your default browser".into()
            } else {
                description(e)
            };
            c.text(&subtitle, 72., mid + 9., left - 205., 12., 0, secondary);
        }
        if let Some(a) = self.artifact(e).filter(|a| a.kind == artifacts::Kind::Clip) {
            let time = Timecode::new(a.dur_ms.div_ceil(1000).max(1));
            c.clip_mark(left - 61., mid - 7., &time, 1., self.sheen(i))
        } else if let Some(k) = self.switch(e) {
            self.switch_view(c, k, self.switch_left(), mid, Hit::Toggle(i))
        } else {
            self.classic_hint(c, e, i, mid, web, p)
        }
    }
    /// Matched letters take the accent, or a paler one over glass.
    fn classic_mark(&self, p: Palette) -> u32 {
        mix(p.ink(), self.hue, if p.glass { 0.2 } else { 0.39 })
    }
    fn classic_file(&self, c: &Canvas, e: &Entry, info: &search::FileInfo, mid: f32, p: Palette) {
        let secondary = p.secondary_ink();
        let compact = self.prefs.launcher_density == LauncherDensity::Compact;
        let details = self.prefs.search_file_details;
        let (x, edge) = (if compact { 62. } else { 72. }, self.left() - 66.);
        let size = if compact { 13.5 } else { 15. };
        let room = edge - x - if details { 145. } else { 0. };
        let subtitle =
            !compact && !self.preview && self.sections.is_empty() && self.prefs.preview_paths;
        c.label(
            &e.title,
            x,
            if subtitle { mid - 9. } else { mid },
            room,
            size,
            1,
            WHITE,
            &self.query,
            self.classic_mark(p),
        );
        if subtitle {
            c.text(&e.synonym, x, mid + 9., room, 12., 0, secondary)
        }
        if details {
            let bytes = platform_win::files::size(info.bytes);
            let low = level(mid, size, 12.);
            c.text_right(&file_type(e), edge - 136., low, 58., 12., 1, secondary);
            let low = level(mid, size, 12.5);
            c.text_right(&bytes, edge - 73., low, 73., 12.5, 0, secondary);
        }
    }
    fn classic_hint(&self, c: &Canvas, e: &Entry, i: usize, mid: f32, web: bool, p: Palette) {
        let left = self.left();
        let mut hint = self.state(e);
        if self.pinning.is_some() {
            // What is on the Dock already says so.
            hint = if self.pinned(e) {
                "Pinned".into()
            } else {
                String::new()
            }
        } else if self.sections.get(i) == Some(&"RECENTLY OPENED") {
            let mins = search::timestamp().saturating_sub(self.search.last_opened(e.id)) / 60;
            hint = match mins {
                0 => "Just now".into(),
                1..60 => format!("{mins} min ago"),
                _ => format!("{} h ago", mins / 60),
            };
        } else if hint.is_empty()
            && e.kind == Kind::Settings
            && !p.focus
            && self.category == SearchCategory::All
        {
            hint = "Settings".into()
        } else if let Some(a) = self.artifact(e) {
            // The word its Shelf cell carries.
            hint = crate::shelf::tag(a.kind).into()
        } else if web {
            hint = "Web".into()
        }
        if hint.is_empty() {
            return;
        }
        let tagged = e.kind.artifact();
        if hint == "Settings" || hint == "Pinned" || web || tagged {
            let w = if web || tagged { 44. } else { 68. };
            c.ring(
                left - 101. - w / 2.,
                mid - 10.,
                w,
                20.,
                5.,
                WHITE,
                0.15,
                c.px,
            )
        }
        c.text_center(&hint, left - 145., mid, 88., 11.5, 1, LIGHT)
    }
}
