use super::*;
const PAGE: usize = 6;

pub struct TrayApp {
    pub name: String,
    pub status: String,
    pub icon: Option<std::sync::Arc<Image>>,
}
#[derive(Default)]
pub struct TrayPanel {
    pub rows: Vec<TrayApp>,
    pub page: usize,
    pub status: &'static str,
}
impl TrayPanel {
    fn pages(&self) -> usize {
        self.rows.len().div_ceil(PAGE).max(1)
    }
    pub fn next(&mut self) {
        self.page = (self.page + 1) % self.pages();
    }
    fn visible(&self) -> impl Iterator<Item = (usize, f32, f32)> + '_ {
        let start = self.page * PAGE;
        (start..(start + PAGE).min(self.rows.len())).map(|i| {
            (
                i,
                44. + (i % 2) as f32 * 210.,
                51. + (i % PAGE / 2) as f32 * 48.,
            )
        })
    }
    pub(super) fn control(&self, x: f32, y: f32) -> Option<Control> {
        use Control::*;
        for (i, l, t) in self.visible() {
            if (l..l + 202.).contains(&x) && (t..t + 45.).contains(&y) {
                return Some(TrayItem(i, x >= l + 169.));
            }
        }
        if (201.0..231.).contains(&y) {
            if (44.0..167.).contains(&x) {
                return Some(HiddenIcons);
            }
            if (173.0..292.).contains(&x) {
                return Some(PowerOptions);
            }
            if self.pages() > 1 && (358.0..456.).contains(&x) {
                return Some(TrayPage);
            }
        }
        None
    }
}
impl Island {
    pub(super) fn tray_rows(&self, c: &Canvas) {
        use Control::*;
        if self.tray.rows.is_empty() {
            c.glyph(Glyph::Grid, 231., 74., 38., self.hue);
            c.text_center(
                if self.tray.status.is_empty() {
                    "No pinned tray apps"
                } else {
                    self.tray.status
                },
                44.,
                137.,
                412.,
                15.,
                1,
                WHITE,
            );
            c.text_center(
                "Open hidden icons to see more apps in Windows.",
                44.,
                161.,
                412.,
                12.,
                0,
                DIM,
            );
        }
        for (i, x, y) in self.tray.visible() {
            let row = &self.tray.rows[i];
            let hot = self.heat(TrayItem(i, false));
            let menu = self.heat(TrayItem(i, true));
            let hue = row.icon.as_ref().map_or_else(
                || {
                    let seed = row
                        .name
                        .bytes()
                        .fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
                    [0x8bcbef, 0xd1b6fe, 0x85ddbb, 0xf6bb8b, 0xf09bb5][seed % 5]
                },
                |img| img.accent(),
            );
            c.fill(x, y, 202., 45., 14., WHITE, 0.042);
            c.ring(x, y, 202., 45., 14., WHITE, 0.055, c.px);
            c.wash(x, y, 202., 45., 14., hot);
            c.fill(x + 4., y + 6., 33., 33., 10., hue, 0.1 + hot * 0.08);
            c.ring(x + 4., y + 6., 33., 33., 10., hue, 0.16 + hot * 0.13, c.px);
            if let Some(img) = &row.icon {
                let size = 22. + 2. * hot;
                c.image(img, x + 20.5 - size / 2., y + 22.5 - size / 2., size, size);
            } else {
                let letter = row
                    .name
                    .chars()
                    .find(|c| c.is_alphanumeric())
                    .unwrap_or('•')
                    .to_uppercase()
                    .to_string();
                c.text_center(&letter, x + 4., y + 22., 33., 16., 1, hue);
            }
            c.text(&row.name, x + 46., y + 14.5, 121., 13., 1, WHITE);
            c.text(
                if menu > 0.5 { "App menu" } else { &row.status },
                x + 46.,
                y + 30.,
                121.,
                11.,
                0,
                LIGHT,
            );
            c.fill(x + 173., y + 10., 25., 25., c.pill(25.), WHITE, 0.058);
            c.ring(x + 173., y + 10., 25., 25., c.pill(25.), WHITE, 0.065, c.px);
            c.wash(x + 169., y + 6., 33., 33., c.pill(33.), menu);
            c.glyph(Glyph::More, x + 177., y + 14., 17., mix(DIM, WHITE, menu));
        }
        c.fill(44., 196., 412., c.px, 0., WHITE, 0.12);
        if self.tray.pages() == 1 && !self.tray.rows.is_empty() {
            let n = self.tray.rows.len();
            c.text_right(
                &format!("{n} {}", if n == 1 { "icon" } else { "icons" }),
                353.,
                216.,
                97.,
                11.,
                1,
                DIM,
            );
        }
        for (k, x, w, title, glyph) in [
            (HiddenIcons, 44., 123., "Hidden icons", Glyph::Grid),
            (PowerOptions, 173., 119., "Power menu", Glyph::Gear),
        ] {
            c.fill(x, 201., w, 30., c.pill(30.), WHITE, 0.065);
            c.ring(x, 201., w, 30., c.pill(30.), WHITE, 0.075, c.px);
            c.wash(x, 201., w, 30., c.pill(30.), self.heat(k));
            c.glyph(glyph, x + 7., 208., 16., self.hue);
            c.text(title, x + 30., 216., w - 32., 12., 1, WHITE);
        }
        if self.tray.pages() > 1 {
            c.wash(358., 201., 98., 30., 8., self.heat(TrayPage));
            c.text_center(
                &format!("{}  /  {}", self.tray.page + 1, self.tray.pages()),
                358.,
                216.,
                72.,
                12.,
                1,
                WHITE,
            );
            c.glyph(Glyph::Right, 431., 208., 16., DIM);
        }
    }
}
#[test]
fn tray_hit_tests_follow_the_page_and_separate_native_menus() {
    let mut tray = TrayPanel::default();
    for i in 0..=PAGE {
        tray.rows.push(TrayApp {
            name: i.to_string(),
            status: "Test".into(),
            icon: None,
        });
    }
    assert_eq!(tray.control(50., 68.), Some(Control::TrayItem(0, false)));
    assert_eq!(tray.control(439., 68.), Some(Control::TrayItem(1, true)));
    assert_eq!(tray.control(410., 217.), Some(Control::TrayPage));
    tray.next();
    assert_eq!(tray.control(51., 75.), Some(Control::TrayItem(PAGE, false)));
    assert_eq!(tray.control(439., 68.), None);
    assert_eq!(tray.control(108., 220.), Some(Control::HiddenIcons));
    assert_eq!(tray.control(218., 220.), Some(Control::PowerOptions));
}
