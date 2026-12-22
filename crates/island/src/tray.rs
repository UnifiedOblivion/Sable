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
    /// The power choices take the place of the apps.
    pub power: bool,
    /// A choice that ends work was clicked once and waits for the second.
    pub armed: Option<usize>,
    /// When it was clicked.
    pub armed_at: f64,
}
/// What the power panel offers, in the order it is laid out: the name, what
/// it does to open work, its glyph, and whether it asks for a second click.
pub const POWER: [(&str, &str, Glyph, bool); 6] = [
    ("Lock", "Everything keeps running", Glyph::Lock, false),
    ("Sleep", "Work stays open", Glyph::Moon, true),
    ("Sign out", "Closes your apps", Glyph::SignOut, true),
    ("Restart", "Closes your apps", Glyph::Restart, true),
    ("Shut down", "Closes your apps", Glyph::Power, true),
    ("Display off", "Screens only", Glyph::DisplayOff, false),
];
/// The corner of a cell in the panel's grid of two columns.
fn cell(i: usize) -> (f32, f32) {
    (
        44. + (i % 2) as f32 * 210.,
        51. + (i % PAGE / 2) as f32 * 48.,
    )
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
            let (x, y) = cell(i);
            (i, x, y)
        })
    }
    pub(super) fn control(&self, x: f32, y: f32) -> Option<Control> {
        use Control::*;
        if self.power {
            for i in 0..POWER.len() {
                let (l, t) = cell(i);
                if (l..l + 202.).contains(&x) && (t..t + 45.).contains(&y) {
                    return Some(PowerChoice(i));
                }
            }
        }
        for (i, l, t) in self.visible().filter(|_| !self.power) {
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
            if !self.power && self.pages() > 1 && (358.0..456.).contains(&x) {
                return Some(TrayPage);
            }
        }
        None
    }
}
impl Island {
    /// The power choices, in the cells the tray apps use. One that ends work
    /// turns amber on the first click and says what the second will do.
    fn power_choices(&self, c: &Canvas) {
        let amber = self.word(c, if c.is_pale() { 0x87500b } else { 0xffc56b });
        for (i, (name, effect, glyph, _)) in POWER.into_iter().enumerate() {
            let (x, y) = cell(i);
            let hot = self.heat(Control::PowerChoice(i));
            let armed = self.tray.armed == Some(i);
            let hue = if armed { amber } else { self.hue };
            c.fill(x, y, 202., 45., 14., WHITE, 0.042);
            c.ring(
                x,
                y,
                202.,
                45.,
                14.,
                if armed { amber } else { WHITE },
                if armed { 0.5 } else { 0.055 },
                c.px,
            );
            if armed {
                c.fill(x, y, 202., 45., 14., amber, 0.07)
            }
            c.wash(x, y, 202., 45., 14., hot);
            c.fill(x + 4., y + 6., 33., 33., 10., hue, 0.1 + hot * 0.08);
            c.ring(x + 4., y + 6., 33., 33., 10., hue, 0.16 + hot * 0.13, c.px);
            c.glyph(glyph, x + 11.5, y + 13.5, 18., mix(hue, WHITE, hot * 0.4));
            c.text(name, x + 46., y + 14.5, 150., 13., 1, WHITE);
            c.text(
                if armed {
                    "Click again to confirm"
                } else {
                    effect
                },
                x + 46.,
                y + 30.,
                150.,
                11.,
                0,
                if armed { amber } else { LIGHT },
            );
        }
    }
    pub(super) fn tray_rows(&self, c: &Canvas) {
        use Control::*;
        if self.tray.power {
            self.power_choices(c)
        } else if self.tray.rows.is_empty() {
            c.glyph(Glyph::Tray, 231., 74., 38., self.hue);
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
        for (i, x, y) in self.tray.visible().filter(|_| !self.tray.power) {
            let row = &self.tray.rows[i];
            let hot = self.heat(TrayItem(i, false));
            let menu = self.heat(TrayItem(i, true));
            let hue = row.icon.as_ref().map_or_else(
                || {
                    let seed = row
                        .name
                        .bytes()
                        .fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
                    // The same five hues, deep enough to read on a pale sheet.
                    if c.is_pale() {
                        [0x175a86, 0x5c35a0, 0x12664a, 0x8a4410, 0x9a2450][seed % 5]
                    } else {
                        [0x8bcbef, 0xd1b6fe, 0x85ddbb, 0xf6bb8b, 0xf09bb5][seed % 5]
                    }
                },
                |img| c.image_accent(img),
            );
            c.fill(x, y, 202., 45., 14., WHITE, 0.042);
            c.ring(x, y, 202., 45., 14., WHITE, 0.055, c.px);
            c.wash(x, y, 202., 45., 14., hot);
            c.fill(x + 4., y + 6., 33., 33., 10., hue, 0.1 + hot * 0.08);
            c.ring(x + 4., y + 6., 33., 33., 10., hue, 0.16 + hot * 0.13, c.px);
            if let Some(img) = &row.icon {
                let size = 22. + 2. * hot;
                c.image_arc(img, x + 20.5 - size / 2., y + 22.5 - size / 2., size, size);
            } else {
                let letter = row
                    .name
                    .chars()
                    .find(|c| c.is_alphanumeric())
                    .unwrap_or('•')
                    .to_uppercase()
                    .to_string();
                let ink = self.word(c, hue);
                c.text_center(&letter, x + 4., y + 22., 33., 16., 1, ink);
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
        let power = self.tray.power;
        if !power && self.tray.pages() == 1 && !self.tray.rows.is_empty() {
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
            // The same button opens the power choices and leads back.
            if power {
                (PowerOptions, 173., 119., "Back to tray", Glyph::Left)
            } else {
                (PowerOptions, 173., 119., "Power", Glyph::Power)
            },
        ] {
            c.fill(x, 201., w, 30., c.pill(30.), WHITE, 0.065);
            c.ring(x, 201., w, 30., c.pill(30.), WHITE, 0.075, c.px);
            c.wash(x, 201., w, 30., c.pill(30.), self.heat(k));
            c.glyph(glyph, x + 7., 208., 16., self.hue);
            c.text(title, x + 30., 216., w - 32., 12., 1, WHITE);
        }
        if !power && self.tray.pages() > 1 {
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
    // The power choices take the apps' cells, and the page turn goes.
    tray.power = true;
    assert_eq!(tray.control(50., 68.), Some(Control::PowerChoice(0)));
    assert_eq!(tray.control(439., 68.), Some(Control::PowerChoice(1)));
    assert_eq!(tray.control(300., 170.), Some(Control::PowerChoice(5)));
    assert_eq!(tray.control(410., 217.), None);
    assert_eq!(tray.control(218., 220.), Some(Control::PowerOptions));
    assert!(POWER.iter().filter(|choice| choice.3).count() == 4);
}
