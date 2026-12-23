//! What the instruments on the Dock say. Each is read from its widget when
//! what it shows can have changed, and only while a Dock can be seen. The
//! Dock is drawn again only when a reading differs from the last one.
use super::*;
use dock::Reading;
use widgets::{focus, focus::Stage, Sources, Widget};

const KINDS: usize = WidgetKind::ALL.len();
/// How many bars a track's wave has, and how many loads a trace holds.
const WAVE: usize = 9;
const TRACE: usize = 24;
/// The faces that need more than a figure, by their place in
/// `WidgetKind::faces`.
const HOURS: usize = 1;
const TRACK: usize = 1;
const PAST: usize = 2;
/// The charge below which a battery asks for its cable.
const LOW: u8 = 20;

/// When each kind has to be read again, by the clock of `now`. Nought is
/// at once.
#[derive(Default)]
pub struct Instruments {
    due: [f64; KINDS],
}
impl Instruments {
    /// Read them all again: the settings changed, or there is a new Dock.
    pub fn reset(&mut self) {
        self.due = [0.; KINDS]
    }
}

/// What one kind says now, and the seconds until it says something else by
/// the clock alone.
fn read(kind: WidgetKind, s: &Sources) -> (Reading, f64) {
    let face = s.prefs.face(kind);
    let never = f64::INFINITY;
    let quiet = Reading {
        quiet: true,
        ..Default::default()
    };
    // The words are the widget's own.
    let glance = || {
        let widget = Widget::new(kind, WidgetSize::Small, None, s);
        let g = widget.glance();
        (g.figure.clone(), g.label.clone(), widget.due())
    };
    match kind {
        WidgetKind::Weather => {
            let mut out = Reading::default();
            if let Some(now) = s.weather {
                let least = now.hours.iter().map(|h| h.c).fold(now.c, f32::min);
                let most = now.hours.iter().map(|h| h.c).fold(now.c, f32::max);
                let (low, high) = now.range.unwrap_or((most, least));
                // A day of one temperature stands in the middle.
                let share = |c: f32, low: f32, high: f32| {
                    let span = (high - low).max(4.);
                    (0.5 + (c - (high + low) / 2.) / span).clamp(0., 1.)
                };
                out.values = vec![share(now.c, low.min(high), low.max(high))];
                if face == HOURS && !now.hours.is_empty() {
                    let ahead = now.hours.iter().take(6).map(|h| h.c);
                    // The coldest hour is still a bar.
                    let bar = |c| 0.2 + 0.8 * share(c, least, most);
                    out.row = std::iter::once(now.c).chain(ahead).map(bar).collect()
                }
            }
            (out, never)
        }
        WidgetKind::Timer => {
            let now = s.focus.now(s.ms);
            let minutes = |ms: u64| ms.div_ceil(focus::MINUTE);
            // It counts minutes, and seconds only in the last one: a number
            // that changes every second is the loudest thing on a desktop.
            let left = minutes(now.left);
            let last = now.left <= focus::MINUTE;
            let figure = match (now.stage, left) {
                (Stage::Idle, _) => return (quiet, never),
                (Stage::Done, _) => "Done".into(),
                _ if last => format!("{} s", now.left.div_ceil(1000)),
                (_, 0..60) => format!("{left} min"),
                _ => format!("{} h {}", left / 60, left % 60),
            };
            let runs = now.stage == Stage::Running;
            let step = if last { 1000 } else { focus::MINUTE };
            let wait = match now.left % step {
                _ if !runs => never,
                0 => 0.02,
                ms => ms as f64 / 1000. + 0.02,
            };
            let done = now.stage == Stage::Done;
            let gone = 1. - left as f32 / minutes(now.total).max(1) as f32;
            let reading = Reading {
                figure,
                words: match now.stage {
                    Stage::Paused => "Paused".into(),
                    _ if now.name.is_empty() => "Focus".into(),
                    _ => now.name,
                },
                values: vec![if done { 1. } else { gone }],
                on: runs,
                done,
                ..Default::default()
            };
            (reading, wait)
        }
        WidgetKind::Media => {
            let p = s.player;
            if p.title.is_empty() {
                return (quiet, never);
            }
            let on = p.rate > 0.;
            let mut out = Reading {
                figure: p.title.clone(),
                words: p.artist.clone(),
                art: p.art.clone(),
                on,
                ..Default::default()
            };
            let mut wait = never;
            if face == TRACK {
                let whole = widgets::media::wave(&p.title, &p.artist);
                let part = whole.len().div_ceil(WAVE).max(1);
                let most = |bars: &[f32]| bars.iter().copied().fold(0., f32::max);
                out.row = whole.chunks(part).map(most).collect();
                // It goes from bar to bar, a few times in a track.
                let since = p.at.map_or(0., |at| at.elapsed().as_secs_f32());
                let bars = p.fraction(since) * out.row.len() as f32;
                out.values = vec![bars.floor() / out.row.len() as f32];
                if on && p.duration > 0. {
                    let bar = p.duration / out.row.len() as f32 / p.rate;
                    wait = f64::from((1. - bars.fract()) * bar).max(0.5)
                }
            }
            (out, wait)
        }
        WidgetKind::System => {
            let (figure, words, due) = glance();
            let h = s.vitals;
            // A step that cannot be seen in so small a picture is none.
            let step = |v: f32| (v * 40.).round() / 40.;
            let from = h.cpu.len().saturating_sub(TRACE);
            let row = if face == PAST {
                h.cpu[from..].to_vec()
            } else {
                vec![]
            };
            let reading = Reading {
                figure,
                words,
                values: vec![step(h.last.cpu), step(h.last.memory)],
                row,
                ..Default::default()
            };
            (reading, due)
        }
        WidgetKind::Battery => {
            let Some(power) = s.power else {
                return (quiet, never);
            };
            let (figure, words, due) = glance();
            let reading = Reading {
                figure,
                words,
                values: vec![f32::from(power.charge) / 100.],
                on: power.charging,
                low: !power.plugged && power.charge <= LOW,
                ..Default::default()
            };
            (reading, due)
        }
        _ => (Reading::default(), never),
    }
}

impl App {
    /// Whether anyone can see a Dock.
    fn docks_seen(&self) -> bool {
        let shown = |s: &Screen| s.dock.is_some() && s.dock_visible();
        !self.seen.hidden() && self.screens.iter().any(shown)
    }
    /// When an instrument next has to be read.
    pub fn instruments_due(&self) -> Option<f64> {
        if !self.docks_seen() {
            return None;
        }
        self.bar
            .prefs
            .dock_instruments()
            .map(|kind| self.instruments.due[kind as usize])
            .filter(|due| due.is_finite())
            .reduce(f64::min)
    }
    /// Read the instruments whose time has come, and give every Dock what
    /// they say.
    pub fn read_instruments(&mut self, t: f64) {
        for kind in self.desk.told() {
            self.instruments.due[kind as usize] = 0.
        }
        if !self.docks_seen() {
            return;
        }
        for &kind in WidgetKind::ALL {
            if self.instruments.due[kind as usize] > t
                || !self.bar.prefs.dock_instruments().any(|k| k == kind)
            {
                continue;
            }
            if kind == WidgetKind::System {
                self.desk.vitals.read(t);
            }
            let (reading, wait) = read(kind, &self.sources());
            self.instruments.due[kind as usize] = t + wait;
            for (surface, dock) in self.screens.iter_mut().filter_map(|s| s.dock.as_mut()) {
                surface.dirty |= dock.read(kind, reading.clone())
            }
        }
    }
    /// What an instrument says to someone who hears it: its card's words.
    pub fn instrument_words(&self, kind: WidgetKind) -> String {
        Widget::new(kind, WidgetSize::Small, None, &self.sources()).value()
    }
}

/// Give a Dock in a picture what its instruments say.
#[cfg(test)]
pub fn dress(d: &mut Dock, s: &Sources) {
    for kind in s.prefs.dock_instruments() {
        d.read(kind, read(kind, s).0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use widgets::{when, Blank};

    #[test]
    fn a_session_counts_in_minutes_and_then_in_seconds() {
        let (prefs, blank) = (Preferences::default(), Blank::default());
        let s = blank.sources(&prefs, when::now());
        let (idle, wait) = read(WidgetKind::Timer, &s);
        assert!(idle.quiet && wait.is_infinite());

        let running = focus::Focus::sample(Stage::Running, s.ms);
        let at = |later: u64| {
            read(
                WidgetKind::Timer,
                &Sources {
                    focus: &running,
                    ms: s.ms + later,
                    ..s
                },
            )
        };
        let (r, wait) = at(0);
        assert_eq!((r.figure.as_str(), r.on), ("10 min", true));
        assert_eq!(r.values, [1. - 10. / 25.]);
        assert!((wait - 32.02).abs() < 0.001, "{wait}");
        assert_eq!(at(31_999).0, r, "nothing changes until then");
        assert_eq!(at(32_000).0.figure, "9 min");
        let (r, wait) = at(9 * 60_000);
        assert_eq!(r.figure, "32 s");
        assert!(wait <= 1.03);

        for (stage, figure, words) in [
            (Stage::Paused, "10 min", "Paused"),
            (Stage::Done, "Done", "Draft the launch plan"),
        ] {
            let focus = focus::Focus::sample(stage, s.ms);
            let (r, wait) = read(WidgetKind::Timer, &Sources { focus: &focus, ..s });
            assert_eq!((r.figure.as_str(), r.words.as_str()), (figure, words));
            assert!(wait.is_infinite() && !r.on)
        }
    }
    #[test]
    fn a_track_moves_on_a_few_times_and_silence_steps_back() {
        let mut prefs = Preferences::default();
        let blank = Blank::default();
        let s = blank.sources(&prefs, when::now());
        assert!(read(WidgetKind::Media, &s).0.quiet);
        assert!(read(WidgetKind::Battery, &s).0.quiet);
        let player = island::Player {
            title: "Night train".into(),
            artist: "The Quiet Hours".into(),
            duration: 180.,
            position: 30.,
            rate: 1.,
            ..Default::default()
        };
        let (r, wait) = read(
            WidgetKind::Media,
            &Sources {
                player: &player,
                ..s
            },
        );
        assert_eq!((r.figure.as_str(), r.on), ("Night train", true));
        assert!(wait.is_infinite(), "a cover has nothing that moves");
        prefs.widget_faces.insert(WidgetKind::Media, TRACK as u8);
        let s = blank.sources(&prefs, when::now());
        let (r, wait) = read(
            WidgetKind::Media,
            &Sources {
                player: &player,
                ..s
            },
        );
        assert_eq!((r.row.len(), r.values[0]), (WAVE, 1. / WAVE as f32));
        assert!((wait - 10.).abs() < 0.01, "{wait}");
    }
    #[test]
    fn a_low_battery_asks_for_its_cable() {
        let (prefs, blank) = (Preferences::default(), Blank::default());
        let s = blank.sources(&prefs, when::now());
        let with = |charge, plugged| {
            let power = Some(platform_win::vitals::Power {
                charge,
                charging: plugged,
                plugged,
                left: None,
            });
            read(WidgetKind::Battery, &Sources { power, ..s }).0
        };
        let full = with(82, false);
        assert_eq!(
            (full.figure.as_str(), full.low, full.on),
            ("82%", false, false)
        );
        assert!(with(12, false).low && !with(12, true).low && with(12, true).on)
    }
    #[test]
    fn the_weather_stands_between_the_least_and_the_most() {
        let mut prefs = Preferences::default();
        prefs.widget_faces.insert(WidgetKind::Weather, HOURS as u8);
        let set = widgets::tests::Set::new(InterfaceStyle::Sable);
        let s = Sources {
            prefs: &prefs,
            ..set.sources()
        };
        let (r, wait) = read(WidgetKind::Weather, &s);
        assert!(wait.is_infinite() && (0. ..=1.).contains(&r.values[0]));
        assert!(r.row.len() > 3 && r.row.iter().all(|v| (0.19..=1.).contains(v)))
    }
}
