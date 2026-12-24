//! The tray: the apps Windows keeps there, and the ways to leave the PC.
use super::*;
use crate::body::CORNER;
use crate::panel::{within, Box4, LEFT, TOP, WIDE};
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
/// Two columns, and what an app and a power choice take of them.
const COLUMN: f32 = 206.;
const APP: f32 = 38.;
const CHOICE: f32 = 44.;
const APART: f32 = 4.;
/// The way to an app's own menu, at the end of its row.
const MENU: f32 = 34.;
/// The line under them.
const LINE: f32 = 28.;
const HIDDEN: (f32, f32) = (LEFT - 6., 122.);
const POWER_KEY: (f32, f32) = (LEFT + 122., 118.);
const NEXT: (f32, f32) = (LEFT + WIDE - 76., 82.);

/// The box of cell `i` in rows `tall`.
fn cell(i: usize, tall: f32) -> Box4 {
    (
        LEFT + (i % 2) as f32 * (COLUMN + 8.),
        TOP + (i % PAGE / 2) as f32 * (tall + APART),
        COLUMN,
        tall,
    )
}
impl TrayPanel {
    fn pages(&self) -> usize {
        self.rows.len().div_ceil(PAGE).max(1)
    }
    pub fn next(&mut self) {
        self.page = (self.page + 1) % self.pages();
    }
    fn visible(&self) -> impl Iterator<Item = (usize, Box4)> + '_ {
        let start = self.page * PAGE;
        (start..(start + PAGE).min(self.rows.len())).map(|i| (i, cell(i, APP)))
    }
    /// The top of the line under what is on show.
    pub(super) fn foot(&self) -> f32 {
        let (rows, tall) = if self.power {
            (3, CHOICE)
        } else {
            // A page that is turned keeps the height of the first.
            (self.rows.len().min(PAGE).div_ceil(2), APP)
        };
        TOP + if rows == 0 {
            76.
        } else {
            rows as f32 * (tall + APART) + 4.
        }
    }
    pub(super) fn control(&self, x: f32, y: f32) -> Option<Control> {
        use Control::*;
        if self.power {
            let choice = (0..POWER.len()).find(|i| within(cell(*i, CHOICE), x, y));
            if let Some(i) = choice {
                return Some(PowerChoice(i));
            }
        } else if let Some((i, (l, _, w, _))) = self.visible().find(|(_, b)| within(*b, x, y)) {
            return Some(TrayItem(i, x >= l + w - MENU));
        }
        let top = self.foot();
        let key = |(l, w): (f32, f32)| within((l, top, w, LINE), x, y);
        if key(HIDDEN) {
            Some(HiddenIcons)
        } else if key(POWER_KEY) {
            Some(PowerOptions)
        } else if !self.power && self.pages() > 1 && key(NEXT) {
            Some(TrayPage)
        } else {
            None
        }
    }
}
impl Island {
    /// The power choices. One that ends work turns amber on the first click
    /// and says what the second will do.
    fn power_choices(&self, c: &Canvas, p: Palette) {
        let amber = self.word(c, if c.is_pale() { 0x87500b } else { 0xffc56b });
        let quiet = p.secondary_ink();
        let r = concentric(CORNER, 16.);
        for (i, (name, effect, glyph, _)) in POWER.into_iter().enumerate() {
            let k = Control::PowerChoice(i);
            let bounds @ (x, y, w, h) = cell(i, CHOICE);
            let armed = self.tray.armed == Some(i);
            self.button(c, k, bounds, r, || {
                self.plate(c, p, bounds, r, self.heat(k));
                if armed {
                    c.fill(x, y, w, h, r, amber, 0.12);
                    c.ring(x, y, w, h, r, amber, 0.7, 1.)
                }
                let ink = if armed { amber } else { WHITE };
                c.glyph(glyph, x + 13., y + h / 2. - 9., 18., ink);
                c.text(name, x + 43., y + 14.5, 156., 12.5, 1, WHITE);
                let (words, ink) = if armed {
                    ("Click again to confirm", amber)
                } else {
                    (effect, quiet)
                };
                c.text(words, x + 43., y + 30., 156., 11., 0, ink)
            })
        }
    }
    pub(super) fn tray_rows(&self, c: &Canvas, p: Palette) {
        use Control::*;
        let quiet = p.secondary_ink();
        if self.tray.power {
            self.power_choices(c, p)
        } else if self.tray.rows.is_empty() {
            let title = if self.tray.status.is_empty() {
                "No pinned tray apps"
            } else {
                self.tray.status
            };
            c.text_center(title, LEFT, TOP + 24., WIDE, 14., 1, WHITE);
            let hint = "Open hidden icons to see more apps in Windows.";
            c.text_center(hint, LEFT, TOP + 46., WIDE, 12., 0, quiet)
        }
        for (i, bounds) in self.tray.visible().filter(|_| !self.tray.power) {
            self.tray_app(c, p, i, bounds)
        }
        let mid = self.tray.foot() + LINE / 2.;
        let power = self.tray.power;
        for (k, (x, w), title, glyph) in [
            (HiddenIcons, HIDDEN, "Hidden icons", Glyph::Grid),
            // The same button opens the power choices and leads back.
            if power {
                (PowerOptions, POWER_KEY, "Back to tray", Glyph::Left)
            } else {
                (PowerOptions, POWER_KEY, "Power", Glyph::Power)
            },
        ] {
            let w = if title == "Power" { 74. } else { w };
            let bounds = (x, mid - LINE / 2., w, LINE);
            self.button(c, k, bounds, c.pill(LINE).min(10.), || {
                let ink = mix(quiet, WHITE, self.hover.amount(k));
                c.glyph(glyph, x + 6., mid - 7.5, 15., ink);
                c.text(title, x + 28., mid - 0.5, w - 30., 12., 1, ink)
            })
        }
        if !power && self.tray.pages() > 1 {
            let (x, w) = NEXT;
            let bounds = (x, mid - LINE / 2., w, LINE);
            self.button(c, TrayPage, bounds, c.pill(LINE).min(10.), || {
                let ink = mix(quiet, WHITE, self.hover.amount(TrayPage));
                let page = format!("{} / {}", self.tray.page + 1, self.tray.pages());
                c.text_right(&page, x, mid - 0.5, w - 26., 12., 1 | TABULAR, ink);
                c.glyph(Glyph::Right, x + w - 21., mid - 7., 14., ink)
            })
        }
    }
    /// An app: its icon and name, and its menu at the end of the row.
    fn tray_app(&self, c: &Canvas, p: Palette, i: usize, bounds: Box4) {
        let row = &self.tray.rows[i];
        let (x, y, w, h) = bounds;
        let mid = y + h / 2.;
        let r = concentric(CORNER, 16.).min(10.);
        let menu = Control::TrayItem(i, true);
        let k = Control::TrayItem(i, false);
        self.button(c, k, bounds, r, || {
            if let Some(img) = &row.icon {
                c.image_arc(img, x + 7., mid - 12., 24., 24.)
            } else {
                self.tray_letter(c, &row.name, (x + 6., mid - 13., 26.))
            }
            // What every tray app is needs no line of its own.
            let told = !matches!(row.status.as_str(), "" | "System tray");
            let (y, room) = (if told { mid - 8. } else { mid - 0.5 }, w - 44. - MENU);
            c.text(&row.name, x + 42., y, room, 12.5, 1, WHITE);
            if told {
                c.text(
                    &row.status,
                    x + 42.,
                    mid + 8.,
                    room,
                    11.,
                    0,
                    p.secondary_ink(),
                )
            }
        });
        let near = self.heat(k).max(self.heat(menu)).min(1.);
        let seat = (x + w - MENU + 2., mid - 14., 28., 28.);
        self.button(c, menu, seat, c.pill(28.), || {
            let ink = mix(p.secondary_ink(), WHITE, near);
            c.glyph(Glyph::More, seat.0 + 6., mid - 8., 16., ink)
        })
    }
    /// An app without an icon stands by its first letter, in a colour that
    /// stays its own.
    fn tray_letter(&self, c: &Canvas, name: &str, (x, y, size): (f32, f32, f32)) {
        let seed = name
            .bytes()
            .fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
        // The same five hues, deep enough to read on a pale sheet.
        let hue = if c.is_pale() {
            [0x175a86, 0x5c35a0, 0x12664a, 0x8a4410, 0x9a2450][seed % 5]
        } else {
            [0x8bcbef, 0xd1b6fe, 0x85ddbb, 0xf6bb8b, 0xf09bb5][seed % 5]
        };
        let letter = name.chars().find(|c| c.is_alphanumeric()).unwrap_or('•');
        c.fill(x, y, size, size, size * 0.28, hue, 0.16);
        let ink = self.word(c, hue);
        let letter = letter.to_uppercase().to_string();
        c.text_center(&letter, x, y + size / 2. - 0.5, size, 13.5, 1, ink)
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
    let mid = |i: usize, tall: f32| {
        let (x, y, w, h) = cell(i, tall);
        (x + w / 2., x + w - 8., y + h / 2.)
    };
    let (x, menu, y) = mid(0, APP);
    assert_eq!(tray.control(x, y), Some(Control::TrayItem(0, false)));
    assert_eq!(tray.control(menu, y), Some(Control::TrayItem(0, true)));
    let line = tray.foot() + LINE / 2.;
    assert_eq!(tray.control(NEXT.0 + 9., line), Some(Control::TrayPage));
    tray.next();
    assert_eq!(tray.control(x, y), Some(Control::TrayItem(PAGE, false)));
    assert_eq!(tray.control(mid(1, APP).0, y), None);
    // The line stays where it was, so the way on does not move.
    assert_eq!(tray.foot() + LINE / 2., line);
    assert_eq!(
        tray.control(HIDDEN.0 + 9., line),
        Some(Control::HiddenIcons)
    );
    assert_eq!(
        tray.control(POWER_KEY.0 + 9., line),
        Some(Control::PowerOptions)
    );
    // The power choices take the apps' place, and the page turn goes.
    tray.power = true;
    for i in 0..POWER.len() {
        let (x, _, y) = mid(i, CHOICE);
        assert_eq!(tray.control(x, y), Some(Control::PowerChoice(i)));
    }
    let line = tray.foot() + LINE / 2.;
    assert_eq!(tray.control(NEXT.0 + 9., line), None);
    assert_eq!(
        tray.control(POWER_KEY.0 + 9., line),
        Some(Control::PowerOptions)
    );
    assert!(POWER.iter().filter(|choice| choice.3).count() == 4);
}
