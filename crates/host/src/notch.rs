//! What the shell hands the Top Notch besides the agents, the media and the
//! voice: the widgets in its Hub, a recording for the other displays, and
//! what is under way or running out.
use super::*;
use crate::widgets::{draw_tile, Glance, Widget};
use island::{Errand, HubWidget};
use platform_win::vitals::{self, Power};
pub mod sample;

/// A battery at this charge or less is running out, and one that has come
/// back over the second is not.
const LOW: (u8, u8) = (20, 24);

/// A widget's tile needs this much width for words beside its picture. Three
/// in a row have less, so there the picture is a small sign beside the name,
/// in a tile of its own this tall, and the words have the whole width.
const NARROW: f32 = 150.;
const SIGN: f32 = 54.;

/// Enter at the top of this display. Once open, leave room for the whole
/// recording head, including the gap above a floating Notch.
fn recording_hit(pt: POINT, rect: RECT, work: RECT, scale: f32, band: u8, open: bool) -> bool {
    let (width, height) = State::Active.size();
    let bottom = if open {
        work.top + ((height + island::GAP + 8.) * scale).ceil() as i32
    } else {
        rect.top + (f32::from(band) * scale).ceil() as i32
    };
    (rect.left..rect.right).contains(&pt.x)
        && (rect.top..rect.bottom).contains(&pt.y)
        && (pt.x - (work.left + work.right) / 2).abs() as f32 <= width * 0.5 * scale
        && pt.y <= bottom
}

/// What a narrow tile says, under its name and its sign.
fn under_sign(c: &Canvas, g: &Glance, (w, h): (f32, f32), p: Palette) {
    const IN: f32 = 12.;
    let _ink = c.pale_scope(p.light);
    let wide = w - 2. * IN;
    if g.figure.is_empty() {
        return c.excerpt(&g.words, IN, h - 33., wide, 13., 2, WHITE);
    }
    let size = [22., 20., 18., 16.]
        .into_iter()
        .find(|s| c.measure(&g.figure, *s, 1 | TABULAR) <= wide)
        .unwrap_or(15.);
    c.text(&g.figure, IN, h - 36., wide, size, 1 | TABULAR, WHITE);
    // Two things stand two spaces apart. The second is left out before
    // either is cut.
    let first = g.words.split("  ").next().unwrap_or_default();
    let whole = c.measure(&g.words, 11., 1) <= wide;
    let words = if whole { &g.words } else { first };
    c.text(words, IN, h - 16., wide, 11., 1, p.secondary_ink())
}

/// A widget as the Hub is given it.
fn hub_widget(w: &Widget) -> HubWidget {
    let (kind, glance) = (w.kind, w.glance().clone());
    let mut sign = glance.clone();
    sign.figure.clear();
    sign.words.clear();
    HubWidget {
        name: kind.label(),
        words: w.say().value,
        draw: std::sync::Arc::new(move |c: &Canvas, size, p, hue| {
            if size.0 >= NARROW {
                return draw_tile(c, &glance, kind, size, None, p, hue);
            }
            // The name and the picture, and the rest under them.
            c.local(0., -2., 1., || {
                draw_tile(c, &sign, kind, (size.0, SIGN), None, p, hue)
            });
            under_sign(c, &glance, size, p)
        }),
    }
}

#[derive(Default)]
pub struct Extras {
    /// The widgets of an open Hub, in order. A closed one keeps none.
    widgets: Vec<Widget>,
    /// When the first of them has to be fed again.
    due: Option<f64>,
    battery: Battery,
    /// An update on its way, or a battery that runs out.
    errand: Option<Errand>,
}
impl Extras {
    /// When the open Hub next has something new to show.
    pub fn next(&self) -> Option<f64> {
        self.due
    }
}
/// What the Notch has to say of the battery.
#[derive(Default)]
struct Battery {
    low: bool,
    /// The charge it had when it was last read on mains power.
    filling: Option<u8>,
}
impl Battery {
    /// Take a reading. Returns the charge while it runs out, and whether the
    /// battery has just become full.
    fn read(&mut self, now: Option<Power>) -> (Option<u8>, bool) {
        let Some(p) = now else {
            *self = Self::default();
            return (None, false);
        };
        let most = if self.low { LOW.1 } else { LOW.0 };
        self.low = !p.plugged && p.charge <= most;
        let was = std::mem::replace(&mut self.filling, p.plugged.then_some(p.charge));
        let full = p.plugged && p.charge == 100 && was.is_some_and(|c| c < 100);
        (self.low.then_some(p.charge), full)
    }
}

impl App {
    /// The Hub is what an open Notch shows.
    fn hub_open(&self) -> bool {
        let mut notches = self.screens.iter().filter_map(|s| s.notch.as_ref());
        notches.any(|(_, n)| n.state == State::Expanded && n.tab == 0)
    }
    /// The Hub has come into view, or its list of widgets has changed: make
    /// them from what the shell knows now.
    pub fn open_hub_widgets(&mut self) {
        if !self.hub_open() {
            return;
        }
        let kinds = self.bar.prefs.hub_widgets.iter().take(HUB_WIDGETS);
        let new = |kind: &WidgetKind| Widget::new(*kind, WidgetSize::Medium, None, &self.sources());
        self.extras.widgets = kinds.map(new).collect();
        self.show_hub_widgets()
    }
    /// Hand every Notch the widgets as they stand.
    fn show_hub_widgets(&mut self) {
        let widgets = &self.extras.widgets;
        let shown: Vec<_> = widgets.iter().map(hub_widget).collect();
        let wait = widgets
            .iter()
            .map(Widget::due)
            .fold(f64::INFINITY, f64::min);
        self.extras.due = wait.is_finite().then(|| now() + wait + 0.01);
        for screen in &mut self.screens {
            if let Some((surface, island)) = &mut screen.notch {
                if shown.is_empty() && island.widgets.is_empty() {
                    continue;
                }
                island.widgets.clone_from(&shown);
                surface.dirty |= island.state == State::Expanded
            }
        }
    }
    /// Feed the widgets again once one of them is due. A Hub that has closed
    /// lets them go and asks for nothing.
    pub fn feed_hub_widgets(&mut self, t: f64) {
        if self.extras.due.is_none_or(|at| at > t) {
            return;
        }
        if !self.hub_open() {
            self.extras.widgets.clear();
            self.extras.due = None;
            return;
        }
        let mut widgets = std::mem::take(&mut self.extras.widgets);
        for w in &mut widgets {
            w.feed(&self.sources());
        }
        self.extras.widgets = widgets;
        self.show_hub_widgets()
    }
    /// A click on a widget in the Hub does what the whole of it stands for.
    pub fn hub_widget(&mut self, i: usize) -> Result<()> {
        let Some(widget) = self.extras.widgets.get(i) else {
            return Ok(());
        };
        let (kind, action) = (widget.kind, widget.glance().action);
        self.widget_action(kind, action)?;
        self.extras.due = self.extras.due.map(|_| now());
        Ok(())
    }

    /// Show what is under way or running out: an update on its way in, or a
    /// battery that is nearly empty. Read with the clock, and when Windows
    /// says that the power has changed.
    pub fn sync_errand(&mut self) {
        let (low, full) = self.extras.battery.read(vitals::power());
        let coming = self.updates.coming().map(Errand::Update);
        self.extras.errand = coming.or(low.map(Errand::LowBattery));
        self.show_errand();
        if full {
            self.notice("Battery full")
        }
    }
    /// Tell every Notch, together with what goes on with files. A question
    /// about them waits for somebody, and an update does not.
    pub fn show_errand(&mut self) {
        let files = self.files_sign();
        let asks = files.filter(|f| *f == Errand::FilesAsk);
        let errand = asks.or(self.extras.errand).or(files);
        for screen in &mut self.screens {
            if let Some((surface, island)) = &mut screen.notch {
                if island.errand != errand {
                    island.errand = errand;
                    surface.dirty = true
                }
            }
        }
    }
    /// A single set of recording controls follows the pointer or keyboard.
    /// Voice owns the active view until it has finished, including review.
    fn recording_home(&self, pt: Option<POINT>, key: Option<usize>) -> Option<usize> {
        let current = self.listener();
        if self.voice_engine.is_active()
            || current.is_some_and(|s| !self.screens[s].island().recording)
        {
            return None;
        }
        let available = |&s: &usize| {
            let screen = &self.screens[s];
            screen.connected
                && screen.notch_wanted
                && screen.notch.as_ref().is_some_and(|(_, n)| {
                    !n.dropping
                        && (n.recording_controls()
                            || matches!(n.state, State::Rest | State::Glance))
                })
        };
        let current = current.filter(available);
        if self.recorder.is_stopping() {
            return current;
        }
        if let Some(s) = key.filter(available) {
            return Some(s);
        }
        if !self.bar.prefs.record_hover {
            return current.or_else(|| {
                // A focus-following Notch may have moved while the voice
                // was on the old display. A brief notice gets to finish.
                let at = self.notch_at;
                if !self.screens[at].notch_wanted {
                    return (0..self.screens.len()).find(available);
                }
                Some(at).filter(available).filter(|&s| {
                    let n = self.screens[s].island();
                    n.state != State::Glance || n.notice.is_none()
                })
            });
        }
        if let Some(s) = current {
            if self.keyed(access::Place::Notch(s)) || self.screens[s].island().pressed.is_some() {
                return Some(s);
            }
        }
        let pt = pt?;
        (0..self.screens.len()).filter(available).find(|&s| {
            let screen = &self.screens[s];
            recording_hit(
                pt,
                screen.rect,
                screen.work,
                screen.notch_surface().scale,
                self.bar.prefs.edge_band,
                current == Some(s),
            )
        })
    }
    /// Called on start, on keyboard entry and with the edge watcher's
    /// existing pointer sample. No timer is needed to find a hidden Notch.
    pub(super) fn recording_panel(&mut self, pt: Option<POINT>, key: Option<usize>) {
        let home = self.recording_home(pt, key);
        for s in 0..self.screens.len() {
            let screen = &mut self.screens[s];
            let Some((surface, island)) = &mut screen.notch else {
                continue;
            };
            let show = home == Some(s);
            let changed = island.recording_controls() != show;
            if changed {
                island.set_recording_controls(show, self.recorder.elapsed());
                surface.dirty = true;
                if show {
                    self.notch_at = s;
                    self.hover_open = None;
                    self.hover_panel = None;
                }
            }
            if changed || screen.record_hover != self.bar.prefs.record_hover {
                // Render newly visible controls in this same input turn.
                let _ = self.reveal(s);
            }
        }
    }
    /// A pinned recording is told on every display, not only where it is stopped.
    /// Returns the seconds until the figures change.
    pub fn sync_recording(&mut self) -> f64 {
        let on = self.recorder.is_active() && !self.bar.prefs.record_hover;
        let seconds = if on { self.recorder.elapsed() } else { 0. };
        let mut wake = f64::INFINITY;
        for screen in &mut self.screens {
            let watched = screen.connected && screen.notch_wanted && !screen.fullscreen;
            let Some((surface, island)) = &mut screen.notch else {
                continue;
            };
            // Where it is stopped, the Notch keeps its own time.
            if island.state == State::Active || !on && !island.recording {
                continue;
            }
            let told = (island.recording, island.elapsed as u32);
            island.recording = on;
            island.elapsed = seconds;
            surface.dirty |= told != (on, seconds as u32);
            if on && watched {
                wake = 1. - f64::from(seconds.fract()) + 0.005
            }
        }
        wake
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recording_hover_reaches_both_buttons_from_the_physical_edge() {
        let rect = RECT {
            left: -1920,
            top: -1080,
            right: 0,
            bottom: 0,
        };
        let work = RECT {
            left: -1820,
            top: -1040,
            ..rect
        };
        let hit = |x, y, open| recording_hit(POINT { x, y }, rect, work, 1.5, 4, open);
        assert!(hit(-910, -1080, false));
        assert!(hit(-910, -1074, false));
        assert!(!hit(-910, -1073, false));
        assert!(!hit(-910, -1081, true));
        assert!(!hit(-500, -1080, false));
        assert!(hit(-910, -1060, true));
        assert!(hit(-750, -992, true));
        assert!(hit(-658, -953, true));
        assert!(!hit(-910, -900, true));
    }

    fn power(charge: u8, plugged: bool) -> Option<Power> {
        Some(Power {
            charge,
            charging: plugged && charge < 100,
            plugged,
            left: None,
        })
    }
    /// A battery is told of when it runs out and once when it has filled,
    /// and does not flicker about the line between.
    #[test]
    fn a_battery_is_told_of_at_either_end() {
        let mut b = Battery::default();
        assert_eq!(b.read(power(60, false)), (None, false));
        assert_eq!(b.read(power(20, false)), (Some(20), false));
        assert_eq!(b.read(power(22, false)), (Some(22), false));
        assert_eq!(b.read(power(22, true)), (None, false));
        assert_eq!(b.read(power(22, false)), (None, false));
        assert_eq!(b.read(power(99, true)), (None, false));
        assert_eq!(b.read(power(100, true)), (None, true));
        assert_eq!(b.read(power(100, true)), (None, false));
        // Started on a full battery, it has not just become full.
        let mut b = Battery::default();
        assert_eq!(b.read(power(100, true)), (None, false));
        assert_eq!(b.read(None), (None, false));
    }
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { windows::Win32::System::Com::CoUninitialize() }
        }
    }
    /// A shell that shows nothing, after what has to outlive it.
    fn shell() -> (Com, App) {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() }
        (Com, App::new(false).unwrap())
    }
    /// The Hub with the widgets themselves in it, in `SABLE_STILLS`.
    #[test]
    #[ignore = "writes pictures to SABLE_STILLS"]
    fn hub_widget_stills() {
        let dir = std::path::PathBuf::from(std::env::var("SABLE_STILLS").unwrap());
        let (_com, mut app) = shell();
        app.island_mut().tab = 0;
        for (name, style, material) in [
            ("sable", InterfaceStyle::Sable, Material::LiquidGlass),
            ("light", InterfaceStyle::Sable, Material::LightLiquidGlass),
            ("dither", InterfaceStyle::Dither, Material::DarkLiquidGlass),
            ("focus", InterfaceStyle::Focus, Material::PitchObsidian),
        ] {
            let prefs = &mut app.bar.prefs;
            prefs.interface_style = style;
            prefs.material = material;
            prefs.looks.notch.inherit = true;
            app.layout().unwrap();
            let sets: Vec<Vec<_>> = WidgetKind::ALL.chunks(3).map(|c| c.to_vec()).collect();
            let hubs: Vec<_> = sets
                .into_iter()
                .map(|set| {
                    app.bar.prefs.hub_widgets = set;
                    app.island_state(State::Expanded);
                    app.open_hub_widgets();
                    app.island_mut().update(1., true);
                    let p = app.palettes[NOTCH];
                    let draw = |c: &Canvas| app.island().draw(c, p);
                    app.renderer.snapshot(500., 266., 1.5, draw).unwrap()
                })
                .collect();
            let ground = if name == "light" { 0xaebfdc } else { 0x3a3560 };
            let still = app.renderer.snapshot(1000., 532., 1.5, |c| {
                c.fill(0., 0., 1000., 532., 0., ground, 1.);
                for (i, hub) in hubs.iter().enumerate() {
                    let at = ((i % 2) as f32 * 500., (i / 2) as f32 * 266.);
                    c.image(hub, at.0, at.1, 500., 266.)
                }
            });
            let png = render::encode_png(&still.unwrap()).unwrap();
            std::fs::write(dir.join(format!("widgets-{name}.png")), png).unwrap()
        }
    }
    /// The Hub's widgets are fed while it is open, and cost nothing once it
    /// has closed.
    #[test]
    fn hub_widgets_live_as_long_as_the_hub_is_open() {
        let (_com, mut app) = shell();
        app.island_state(State::Rest);
        app.bar.prefs.hub_widgets = vec![WidgetKind::Clock, WidgetKind::Weather];
        app.open_hub_widgets();
        assert!(app.extras.widgets.is_empty() && app.extras.next().is_none());
        app.island_mut().tab = 0;
        app.island_state(State::Expanded);
        assert_eq!(app.extras.widgets.len(), 2);
        assert_eq!(app.island().widgets.len(), 2);
        assert_eq!(app.island().widgets[0].name, WidgetKind::Clock.label());
        let due = app.extras.next().unwrap();
        app.feed_hub_widgets(due);
        assert!(app.extras.next().is_some());
        app.island_state(State::Rest);
        app.feed_hub_widgets(due + 120.);
        assert!(app.extras.widgets.is_empty() && app.extras.next().is_none());
    }
}
