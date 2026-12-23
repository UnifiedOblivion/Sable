//! One short-lived WinHTTP worker. Only the interactive shell arms it.
//! Keep SI values, formatting them only when preferences or conditions change.
use super::*;
use cards::{Card, Line, Reading};
use serde_json::Value;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread::JoinHandle,
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::Networking::WinHttp::*,
};

#[derive(Clone, Debug)]
pub struct WeatherReading {
    pub city: String,
    pub sky: WeatherSky,
    pub c: f32,
    feels: f32,
    wind: f32,
    humidity: u8,
    visibility: Option<f32>,
    /// The chance of rain or snow in this hour.
    rain: Option<u8>,
    /// The most and the least of the day. Older replies hold neither.
    range: Option<(f32, f32)>,
    observed: Option<SYSTEMTIME>,
    /// The steps ahead, nearest first. As many as the reply holds.
    hours: Vec<Hour>,
}
/// One hour ahead. Only what a step is drawn with is required of a reply.
#[derive(Clone, Debug, PartialEq)]
struct Hour {
    hour: u16,
    sky: WeatherSky,
    c: f32,
    feels: Option<f32>,
    wind: Option<f32>,
    humidity: Option<u8>,
    visibility: Option<f32>,
    rain: Option<u8>,
}
/// How many steps the foot of the card holds, and the hours between them.
const STEPS: usize = 6;
const STRIDE: usize = 3;
/// The provider returns a civil time in the requested city's time zone.
/// Validate the fields and obtain the weekday without converting zones.
fn observation(time: &str) -> Option<SYSTEMTIME> {
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime};
    let (day, clock) = time.split_once('T')?;
    let mut date = day.split('-');
    let mut parts = clock.split(':');
    let mut local = SYSTEMTIME {
        wYear: date.next()?.parse().ok()?,
        wMonth: date.next()?.parse().ok()?,
        wDay: date.next()?.parse().ok()?,
        wHour: parts.next()?.parse().ok()?,
        wMinute: parts.next()?.parse().ok()?,
        ..Default::default()
    };
    let mut stamp = FILETIME::default();
    unsafe {
        SystemTimeToFileTime(&local, &mut stamp).ok()?;
        FileTimeToSystemTime(&stamp, &mut local).ok()?;
    }
    Some(local)
}
fn sky(code: u64, day: bool) -> WeatherSky {
    use WeatherSky::*;
    match code {
        0 if day => ClearDay,
        0 => ClearNight,
        1 | 2 if day => PartlyCloudy,
        1 | 2 => PartlyCloudyNight,
        45 | 48 => Fog,
        51..=67 | 80..=82 => Rain,
        71..=77 | 85 | 86 => Snow,
        95 | 96 | 99 => Storm,
        _ => Cloudy,
    }
}
pub fn condition(sky: WeatherSky) -> &'static str {
    use WeatherSky::*;
    match sky {
        ClearDay | ClearNight => "Clear",
        PartlyCloudy | PartlyCloudyNight => "Partly cloudy",
        Cloudy => "Cloudy",
        Rain => "Rain",
        Storm => "Thunderstorm",
        Snow => "Snow",
        Fog => "Fog",
    }
}
impl WeatherReading {
    pub fn details(&self, p: &Preferences) -> Vec<Line> {
        let temp = |v| format_temp(v, p.temperature_unit);
        let sys = p.measurement_system;
        [
            ("Temperature", temp(self.c)),
            ("Feels like", temp(self.feels)),
            ("Wind", format_wind(self.wind, sys)),
            ("Humidity", format!("{}%", self.humidity)),
            (
                "Visibility",
                self.visibility
                    .map_or_else(|| "—".to_owned(), |v| format_distance(v, sys)),
            ),
        ]
        .into_iter()
        .map(|(label, value)| Line {
            label: label.into(),
            value,
            bar: None,
        })
        .collect()
    }
    pub fn sample() -> Self {
        Self {
            city: "New York".into(),
            sky: WeatherSky::PartlyCloudy,
            c: 22.,
            feels: 23.3,
            wind: 10.,
            humidity: 48,
            visibility: Some(16.),
            rain: Some(10),
            range: Some((24., 13.)),
            observed: None,
            hours: [
                (12, WeatherSky::ClearDay, 24., 5),
                (15, WeatherSky::Cloudy, 21., 30),
                (18, WeatherSky::Rain, 18., 70),
                (21, WeatherSky::Storm, 16., 85),
                (0, WeatherSky::PartlyCloudyNight, 14., 20),
                (3, WeatherSky::ClearNight, 13., 5),
            ]
            .into_iter()
            .map(|(hour, sky, c, rain)| Hour {
                hour,
                sky,
                c,
                feels: Some(c - 1.),
                wind: Some(8. + rain as f32 / 5.),
                humidity: Some(40 + rain / 2),
                visibility: Some(16. - rain as f32 / 10.),
                rain: Some(rain),
            })
            .collect(),
        }
    }
    fn parse(city: String, data: &Value) -> Option<Self> {
        let current = data.get("current")?;
        let number = |key: &str| {
            current[key]
                .as_f64()
                .map(|v| v as f32)
                .filter(|v| v.is_finite())
        };
        // Use the location's local hour, even when the PC is in another zone.
        let hourly = &data["hourly"];
        let this = (|| {
            let hour = current["time"].as_str()?.get(..13)?;
            hourly["time"]
                .as_array()?
                .iter()
                .position(|t| t.as_str().is_some_and(|v| v.starts_with(hour)))
        })();
        let at = |key: &str, i: usize| {
            hourly[key][i]
                .as_f64()
                .map(|v| v as f32)
                .filter(|v| v.is_finite())
        };
        let share = |key: &str, i: usize| at(key, i).map(|v| v.clamp(0., 100.).round() as u8);
        let hour = |i: usize| {
            let time = observation(hourly["time"][i].as_str()?)?;
            // A reply without day and night is read by the clock.
            let day = hourly["is_day"][i]
                .as_u64()
                .map_or((6..20).contains(&time.wHour), |v| v != 0);
            Some(Hour {
                hour: time.wHour,
                sky: sky(hourly["weather_code"][i].as_u64()?, day),
                c: at("temperature_2m", i)?,
                feels: at("apparent_temperature", i),
                wind: at("wind_speed_10m", i),
                humidity: share("relative_humidity_2m", i),
                visibility: at("visibility", i).map(|m| m / 1000.),
                rain: share("precipitation_probability", i),
            })
        };
        let daily = |key: &str| {
            data["daily"][key][0]
                .as_f64()
                .map(|v| v as f32)
                .filter(|v| v.is_finite())
        };
        Some(Self {
            city,
            sky: sky(
                current["weather_code"].as_u64()?,
                current["is_day"].as_u64()? != 0,
            ),
            c: number("temperature_2m")?,
            observed: current["time"].as_str().and_then(observation),
            feels: number("apparent_temperature")?,
            wind: number("wind_speed_10m")?,
            humidity: current["relative_humidity_2m"].as_u64()?.min(100) as u8,
            visibility: this.and_then(|i| at("visibility", i)).map(|m| m / 1000.),
            rain: this.and_then(|i| share("precipitation_probability", i)),
            range: daily("temperature_2m_max").zip(daily("temperature_2m_min")),
            // The first gap ends the row: a step never stands for another.
            hours: this
                .into_iter()
                .flat_map(|i| (1..=STEPS).map(move |k| i + k * STRIDE))
                .map_while(hour)
                .collect(),
        })
    }
}

pub fn card(reading: Option<&WeatherReading>, p: &Preferences, date: String, at: usize) -> Card {
    let mut lines = Vec::new();
    if let Some(r) = reading.filter(|_| p.show_weather) {
        let mut card = Card::new(&r.city, r.details(p), (at, menu::CHROME));
        let stamp = r.observed.map_or(date, |t| {
            let day = format_date(
                t.wYear,
                t.wMonth,
                t.wDay,
                t.wDayOfWeek,
                p.measurement_system,
            );
            let time = native::clock_text(t.wHour, t.wMinute, p.clock_format);
            format!("{day}  ·  {time}")
        });
        card.weather = Some(Face::new(r, p, stamp));
        return card;
    } else if p.show_weather {
        lines.push(Line {
            label: "Weather".into(),
            value: "Unavailable".into(),
            bar: None,
        });
    }
    Card::new(&date, lines, (at, menu::CHROME))
}

/// Everything the card says about one time, in the units it is shown in.
/// Set once when the card is made, so no frame writes a word.
struct Moment {
    sky: WeatherSky,
    /// `3 PM`, on an hour ahead.
    time: String,
    /// The condition, with the hour it is for.
    says: String,
    /// The temperature with its sign and without its unit.
    figure: String,
    /// What it feels like, and the chance of rain.
    aside: String,
    metrics: [String; 3],
}
impl Moment {
    fn new(h: &Hour, time: String, p: &Preferences) -> Self {
        let unknown = || "—".to_owned();
        let sys = p.measurement_system;
        let mut aside = h.feels.map_or_else(String::new, |v| {
            format!("Feels like {}", degrees(v, p.temperature_unit))
        });
        if let Some(rain) = h.rain {
            if !aside.is_empty() {
                aside.push_str("  ·  ")
            }
            let falls = if h.sky == WeatherSky::Snow {
                "snow"
            } else {
                "rain"
            };
            aside.push_str(&format!("{rain}% {falls}"))
        }
        Self {
            sky: h.sky,
            says: if time.is_empty() {
                condition(h.sky).to_owned()
            } else {
                format!("{}  ·  {time}", condition(h.sky))
            },
            time,
            figure: degrees(h.c, p.temperature_unit),
            aside,
            metrics: [
                h.wind.map_or_else(unknown, |v| format_wind(v, sys)),
                h.humidity.map_or_else(unknown, |v| format!("{v}%")),
                h.visibility
                    .map_or_else(unknown, |v| format_distance(v, sys)),
            ],
        }
    }
}
/// `72°`, where the unit is said once elsewhere.
fn degrees(c: f32, unit: TemperatureUnit) -> String {
    let mut text = format_temp(c, unit);
    text.truncate(text.find('°').map_or(text.len(), |at| at + '°'.len_utf8()));
    text
}
/// An hour as short as it reads: `3 PM`, or `15:00`.
fn hour_text(hour: u16, format: ClockFormat) -> String {
    match format {
        ClockFormat::Hour24 => format!("{hour:02}:00"),
        ClockFormat::Hour12 => format!(
            "{} {}",
            (hour + 11) % 12 + 1,
            if hour < 12 { "AM" } else { "PM" }
        ),
    }
}

/// The well of the scene, in the card.
const WELL: (f32, f32, f32, f32) = (10., 38., menu::WIDTH - 20., 108.);
/// The height of the row of hours, and of the foot. Space alone parts them:
/// the card has no rules.
const HOURS: f32 = 74.;
const FOOT: f32 = 30.;
const METRICS: f32 = 52.;
/// The left edge of the first step, and the width of each.
const STEP: (f32, f32) = (11., 47.);

/// The weather card: a sky, the figures for one time, and the hours ahead.
/// Pointing at an hour shows that hour in place of now.
pub struct Face {
    /// Now, and then each step.
    moments: Vec<Moment>,
    range: String,
    unit: &'static str,
    stamp: String,
    accent: u32,
    dither: f32,
    texture: DitherAccent,
    /// The sky is a printed scene, not the optical mark.
    scene: bool,
    /// The temperature is set in points.
    matrix: bool,
    motion: bool,
    /// The moment on show, and the sky it is taking the place of.
    shown: usize,
    was: WeatherSky,
    turn: Spring,
    figure: Reading,
    steps: Hover<usize>,
    /// The scene's own clock. None until it first moves: its still.
    time: Option<f32>,
}
/// Seconds one sky takes to become another.
const CHANGE: f32 = 0.5;

impl Face {
    fn new(r: &WeatherReading, p: &Preferences, stamp: String) -> Self {
        let now = Hour {
            hour: 0,
            sky: r.sky,
            c: r.c,
            feels: Some(r.feels),
            wind: Some(r.wind),
            humidity: Some(r.humidity),
            visibility: r.visibility,
            rain: r.rain,
        };
        let ahead = r.hours.iter().take(STEPS).filter(|_| p.weather_hours);
        let moments: Vec<_> = std::iter::once(Moment::new(&now, String::new(), p))
            .chain(ahead.map(|h| Moment::new(h, hour_text(h.hour, p.clock_format), p)))
            .collect();
        Self {
            figure: Reading::new(moments[0].figure.as_str()),
            moments,
            range: r.range.map_or_else(String::new, |(high, low)| {
                let unit = p.temperature_unit;
                format!("H {}   L {}", degrees(high, unit), degrees(low, unit))
            }),
            unit: match p.temperature_unit {
                TemperatureUnit::Fahrenheit => "F",
                TemperatureUnit::Celsius => "C",
            },
            stamp,
            accent: p.accent_on(SurfaceId::Popups),
            dither: p.dither(),
            texture: p.dither_accent,
            scene: p.halftone_weather(),
            matrix: p.matrix_numerals(),
            motion: p.icon_micro_animations,
            shown: 0,
            was: r.sky,
            turn: Spring::new(1.),
            steps: Hover::default(),
            time: None,
        }
    }
    /// The sky now and at each step ahead, for a screen reader. The figures
    /// for now are the card's own lines.
    pub fn words(&self) -> impl Iterator<Item = String> + '_ {
        self.moments.iter().map(|m| {
            if m.time.is_empty() {
                m.says.clone()
            } else {
                format!("{}, {}, {}", m.time, m.figure, condition(m.sky))
            }
        })
    }
    fn now(&self) -> &Moment {
        &self.moments[self.shown]
    }
    /// Where the figures end and the measurements start.
    fn head(&self) -> f32 {
        if self.scene {
            204.
        } else {
            124.
        }
    }
    fn has_hours(&self) -> bool {
        self.moments.len() > 1
    }
    pub fn height(&self) -> f32 {
        self.head() + METRICS + if self.has_hours() { HOURS } else { 0. } + FOOT
    }
    pub fn scene_box(&self) -> Option<(f32, f32, f32, f32)> {
        self.scene.then_some(WELL)
    }
    /// Take over from the card this one replaces: the hour on show, the
    /// change under way and the scene's clock go on.
    pub fn carry(&mut self, old: &Self) {
        self.time = old.time;
        self.figure = old.figure.clone();
        self.turn = old.turn;
        self.was = old.was;
        self.steps.target = old.steps.target;
        // The last sky shown is the one to change from, wherever it was.
        let sky = old.now().sky;
        self.shown = old.shown;
        if self.shown >= self.moments.len() {
            self.shown = 0;
            self.steps.target = None
        }
        self.change(sky)
    }
    /// The moment on show is another, or says something else, than `sky`.
    fn change(&mut self, sky: WeatherSky) {
        let next = self.moments[self.shown].sky;
        if next != sky && self.turn.x >= 0.5 {
            self.was = sky;
            self.turn = Spring::default()
        }
        self.figure.set(&self.moments[self.shown].figure)
    }
    fn show(&mut self, moment: usize) -> bool {
        if moment == self.shown || moment >= self.moments.len() {
            return false;
        }
        let sky = self.now().sky;
        self.shown = moment;
        self.change(sky);
        true
    }
    /// The step at (x, y) of the card. The whole column answers, from the
    /// measurements down, so the row has no gaps.
    fn step_at(&self, x: f32, y: f32) -> Option<usize> {
        let top = self.head() + METRICS;
        if !self.has_hours() || !(top..top + HOURS).contains(&y) || x < STEP.0 {
            return None;
        }
        Some(((x - STEP.0) / STEP.1) as usize).filter(|i| *i + 1 < self.moments.len())
    }
    /// The pointer moved over the card, or left it, which returns to now.
    pub fn point(&mut self, at: Option<(f32, f32)>) -> bool {
        let step = at.and_then(|(x, y)| self.step_at(x, y));
        let changed = std::mem::replace(&mut self.steps.target, step) != step;
        self.show(step.map_or(0, |i| i + 1)) | changed
    }
    pub fn update(&mut self, dt: f32, still: bool) -> bool {
        self.turn.fade(true, CHANGE, CHANGE, dt, still)
            | self.figure.update(dt, still)
            | self.steps.update(dt, still)
    }
    /// Whether the scene has a clock to run.
    pub fn alive(&self) -> bool {
        self.scene && self.motion
    }
    /// Move the scene on. Its clock starts where its still stands, and a
    /// storm's with a strike.
    pub fn advance(&mut self, dt: f32) {
        let start = if self.now().sky == WeatherSky::Storm {
            0.09
        } else {
            STILL
        };
        self.time = Some(self.time.unwrap_or(start) + dt)
    }
    pub fn draw_scene(&self, c: &Canvas) {
        let (x, y, w, h) = WELL;
        let from = (self.turn.x < 1.).then_some((self.was, self.turn.v));
        c.inked(false, || {
            c.weather_scene(
                self.now().sky,
                (x + 2., y + 2., w - 4., h - 4.),
                self.time,
                from,
            )
        })
    }
    pub fn draw(&self, c: &Canvas, card: &Card, skin: Palette) {
        let ink = skin.secondary_ink();
        let tint = if skin.contrast { WHITE } else { self.accent };
        if self.scene {
            self.head_scene(c, card, skin, tint)
        } else {
            self.head_mark(c, card, skin, tint)
        }
        let y = self.head();
        for (i, label) in ["Wind", "Humidity", "Visibility"].into_iter().enumerate() {
            let x = cards::EDGE + i as f32 * 93.;
            c.local(x, y + 9.5, 0.74, || metric_mark(c, i, tint));
            c.text(label, x + 20., y + 16., 70., 11., 1, ink);
            c.text(&self.now().metrics[i], x, y + 36., 88., 14.5, 1, WHITE);
        }
        if self.has_hours() {
            self.draw_hours(c, y + METRICS, skin)
        }
        let foot = self.height() - 17.;
        c.text(&self.stamp, cards::EDGE, foot, 183., 11., 1, ink);
        c.text_right("Open-Meteo", 204., foot, 81., 10.5, 1, ink);
    }
    /// A dark well holds the scene. The figures stand under it.
    fn head_scene(&self, c: &Canvas, card: &Card, skin: Palette, tint: u32) {
        let ink = skin.secondary_ink();
        let now = self.now();
        let right = menu::WIDTH - cards::EDGE;
        let says = c.measure(&now.says, 12., 1).min(150.);
        c.text(
            &card.title,
            cards::EDGE,
            21.,
            right - cards::EDGE - says - 14.,
            14.,
            1,
            WHITE,
        );
        c.text_right(&now.says, right - 160., 21.5, 160., 12., 1, ink);
        c.inked(false, || {
            let (x, y, w, h) = WELL;
            // On a pale sheet it is a screen of deep night, not a hole.
            let night = if skin.light { 0x0c1019 } else { 0x050608 };
            c.fill(x, y, w, h, 11., night, 1.);
            if !skin.contrast {
                // The well is cut into the card: shaded under its upper
                // edge, and lit along the lower one.
                c.ring_linear(
                    x + c.px / 2.,
                    y + c.px / 2.,
                    w - c.px,
                    h - c.px,
                    11.,
                    &[(0., 0xffffff, 0.05), (1., 0xffffff, 0.17)],
                    1.,
                    c.px,
                )
            } else {
                c.ring(x, y, w, h, 11., WHITE, 0.6, 1.)
            }
        });
        let unit = if self.matrix {
            let top = c.snap(157.);
            self.figure.points(c, cards::EDGE, top, 35., tint)
        } else {
            self.figure.text(c, cards::EDGE - 2., 176., 120., 42.);
            cards::EDGE - 2. + c.measure(&self.figure.text, 42., 1)
        };
        c.text(self.unit, unit + 4., 164., 20., 13., 1, ink);
        c.text_right(&self.range, right - 150., 166., 150., 13., 1, WHITE);
        c.text_right(&now.aside, right - 170., 186., 170., 11.5, 1, ink);
    }
    /// The optical mark stands in the light it throws, beside the figures.
    fn head_mark(&self, c: &Canvas, card: &Card, skin: Palette, tint: u32) {
        let ink = skin.secondary_ink();
        let quiet = skin.contrast || skin.focus;
        let dither = if quiet { 0. } else { self.dither };
        let now = self.now();
        let t = if self.motion {
            card.reveal.x.clamp(0., 1.)
        } else {
            0.
        };
        let turn = self.turn.x;
        if !quiet {
            let pool = |sky, share: f32| {
                let light = sky_light(sky);
                c.fade(share, || {
                    c.radial(
                        0.,
                        0.,
                        menu::WIDTH,
                        self.height(),
                        18.,
                        (237., 26.),
                        (197., 127.),
                        &[(0., light, 0.28), (0.54, light, 0.1), (1., light, 0.)],
                        1.,
                    )
                })
            };
            pool(now.sky, turn);
            pool(self.was, 1. - turn);
            match self.texture {
                DitherAccent::Fade => c.dither_fade(135., 95., 156., 19., tint, dither * 0.75),
                DitherAccent::Dots => c.halftone(135., 88., 156., 26., tint, dither),
                DitherAccent::Off => {}
            }
        }
        // The mark rises with the card, and one hour's mark sinks away as
        // the next one comes up in its place.
        let mark = |sky, share: f32, low: f32| {
            let size = 84. * (0.9 + 0.1 * share);
            c.fade(share, || {
                c.weather_mark(
                    sky,
                    241. - size / 2.,
                    12. + low + (84. - size) / 2.,
                    size,
                    t,
                    0.,
                    dither,
                )
            })
        };
        let rise = if self.motion { 6. * (1. - t) } else { 0. };
        if turn < 1. {
            mark(self.was, (1. - turn * 2.).max(0.), rise + 5. * turn)
        }
        mark(now.sky, (turn * 2. - 1.).max(0.), rise + 5. * (1. - turn));
        c.text(&card.title, cards::EDGE, 21., 171., 14., 1, WHITE);
        let unit = if self.matrix {
            self.figure.points(c, cards::EDGE, c.snap(37.), 35., tint)
        } else {
            self.figure.text(c, cards::EDGE - 2., 54., 140., 42.);
            cards::EDGE - 2. + c.measure(&self.figure.text, 42., 1)
        };
        c.text(self.unit, unit + 4., 43., 20., 13., 1, ink);
        c.text(&now.says, cards::EDGE, 86., 172., 13., 1, WHITE);
        c.text(&self.range, cards::EDGE, 106., 92., 12., 1, ink);
        let right = menu::WIDTH - cards::EDGE;
        c.text_right(&now.aside, right - 172., 106., 172., 11.5, 1, ink);
    }
    fn draw_hours(&self, c: &Canvas, top: f32, skin: Palette) {
        let ink = skin.secondary_ink();
        let marks = c.sky_points_size();
        for (i, hour) in self.moments.iter().skip(1).enumerate() {
            let (x, w) = (STEP.0 + i as f32 * STEP.1, STEP.1);
            let lit = self.steps.amount(i);
            if lit > 0. {
                let (px, py, pw, ph) = (x + 1.5, top + 6., w - 3., HOURS - 9.);
                c.fill(px, py, pw, ph, 9., WHITE, 0.09 * lit);
                if !skin.focus {
                    c.ring(px, py, pw, ph, 9., WHITE, 0.1 * lit, c.px)
                }
            }
            c.text_center(&hour.time, x, top + 17., w, 10.5, 1, ink);
            if lit > 0. {
                c.fade(lit, || {
                    c.text_center(&hour.time, x, top + 17., w, 10.5, 1, WHITE)
                })
            }
            let (middle, y) = (x + w / 2., top + 36.);
            if self.scene {
                c.sky_points(hour.sky, middle - marks.0 / 2., y - marks.1 / 2., lit)
            } else {
                c.weather_mark(hour.sky, middle - 11., y - 11.5, 22., 0., 0., 0.)
            }
            c.text_center(&hour.figure, x + 1., top + 59., w, 12.5, 1, WHITE);
        }
    }
}
/// The light a sky throws on the card around its mark.
fn sky_light(sky: WeatherSky) -> u32 {
    use WeatherSky::*;
    match sky {
        ClearDay | PartlyCloudy => 0xffad37,
        ClearNight | PartlyCloudyNight | Storm => 0x9691ff,
        Rain => 0x49b4ff,
        Snow | Cloudy | Fog => 0x9dcbea,
    }
}

/// Two currents, a droplet and an eye, for the three measurements.
fn metric_mark(c: &Canvas, i: usize, n: u32) {
    use render::Path::{Curve, Line};
    let stroke = |x, y, path: &[render::Path]| c.stroke(x, y, path, n, 1., 1.9);
    match i {
        0 => {
            stroke(
                1.,
                8.,
                &[
                    Line(14., 8.),
                    Curve(20., 8., 18., 0., 13.5, 2.5),
                    Curve(12.5, 3., 12., 4., 12., 5.),
                ],
            );
            stroke(
                0.,
                12.,
                &[
                    Line(12., 12.),
                    Curve(18., 12., 16., 20., 11., 18.),
                    Curve(10., 17.5, 10., 17., 10., 16.),
                ],
            );
            c.line(4., 4., 9., 4., 1.9, n, 1.);
        }
        1 => {
            stroke(
                9.,
                1.,
                &[
                    Curve(7., 4., 2.5, 9., 2.5, 12.5),
                    Curve(2.5, 21., 15.5, 21., 15.5, 12.5),
                    Curve(15.5, 9., 11., 4., 9., 1.),
                ],
            );
            stroke(6., 12., &[Curve(6., 14., 7., 15.5, 9., 15.5)]);
        }
        _ => {
            stroke(
                0.,
                10.,
                &[
                    Curve(5., 2., 14., 2., 19., 10.),
                    Curve(14., 18., 5., 18., 0., 10.),
                ],
            );
            c.circle(9.5, 10., 2.7, 2.7, n, 1., 1.9);
        }
    }
}

struct Handle(*mut std::ffi::c_void);
impl Handle {
    fn new(h: *mut std::ffi::c_void) -> Option<Self> {
        if h.is_null() {
            None
        } else {
            Some(Self(h))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}
fn get(host: &str, path: &str, cancel: &AtomicBool) -> Option<Value> {
    if cfg!(test) || cancel.load(Ordering::Acquire) {
        return None;
    }
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("Sable/0.1"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 4000, 4000, 4000, 4000).ok()?;
        let conn = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), 443, 0))?;
        let req = Handle::new(WinHttpOpenRequest(
            conn.0,
            w!("GET"),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        if cancel.load(Ordering::Acquire) {
            return None;
        }
        WinHttpSendRequest(req.0, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(req.0, std::ptr::null_mut()).ok()?;
        let mut status = 0u32;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut 4,
            std::ptr::null_mut(),
        )
        .ok()?;
        if status != 200 {
            return None;
        }
        let mut data = Vec::new();
        let mut block = [0u8; 4096];
        while !cancel.load(Ordering::Acquire) && data.len() <= 128 * 1024 {
            let mut len = 0;
            WinHttpReadData(
                req.0,
                block.as_mut_ptr().cast(),
                block.len() as u32,
                &mut len,
            )
            .ok()?;
            if len == 0 {
                return serde_json::from_slice(&data).ok();
            }
            data.extend_from_slice(&block[..len as usize]);
        }
    }
    None
}
fn encoded(city: &str) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for b in city.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char)
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}
fn fetch(location: &str, cancel: &AtomicBool) -> Option<WeatherReading> {
    let (place, key) = if location.is_empty() {
        (get("get.geojs.io", "/v1/ip/geo.json", cancel)?, "city")
    } else {
        let path = format!(
            "/v1/search?name={}&count=1&language=en&format=json",
            encoded(location)
        );
        let mut result = get("geocoding-api.open-meteo.com", &path, cancel)?;
        (result["results"].get_mut(0)?.take(), "name")
    };
    let coord = |k: &str| {
        place[k]
            .as_f64()
            .or_else(|| place[k].as_str()?.parse().ok())
    };
    let (lat, lon) = (coord("latitude")?, coord("longitude")?);
    if !(-90. ..=90.).contains(&lat) || !(-180. ..=180.).contains(&lon) {
        return None;
    }
    let city = place[key]
        .as_str()?
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect();
    let path = format!(
        "/v1/forecast?latitude={lat}&longitude={lon}\
         &current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m,is_day\
         &hourly=visibility,temperature_2m,weather_code,is_day,precipitation_probability,\
         apparent_temperature,relative_humidity_2m,wind_speed_10m\
         &daily=temperature_2m_max,temperature_2m_min&forecast_days=2&timezone=auto"
    );
    WeatherReading::parse(city, &get("api.open-meteo.com", &path, cancel)?)
}

struct Pending {
    cancel: Arc<AtomicBool>,
    job: JoinHandle<Option<WeatherReading>>,
}
#[derive(Default)]
pub struct Weather {
    location: String,
    last: Option<f64>,
    pending: Option<Pending>,
    pub reading: Option<WeatherReading>,
}
impl Weather {
    fn due(&self, t: f64, manual: bool) -> bool {
        self.pending.is_none()
            && self
                .last
                .is_none_or(|last| t - last >= if manual { 10. } else { 1800. })
    }
    fn refresh(&mut self, live: bool, p: &Preferences, manual: bool) {
        let changed = self.location != p.weather_location;
        let enabled = p.show_weather || p.notch_weather != NotchWeather::Off;
        if changed || !enabled || !live {
            if let Some(pending) = &self.pending {
                pending.cancel.store(true, Ordering::Release)
            }
            self.location.clone_from(&p.weather_location);
            self.last = None;
            self.reading = None;
        }
        if !enabled {
            return;
        }
        if !live {
            self.reading = Some(WeatherReading::sample());
            return;
        }
        // Initial layout runs before shell startup. Never present its proof
        // sample as a local observation while the first live request is pending.
        if self.last.is_none() {
            self.reading = None;
        }
        if cfg!(test) {
            return;
        }
        let t = now();
        if !self.due(t, manual) {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let token = Arc::clone(&cancel);
        let location = self.location.clone();
        let id = unsafe { GetCurrentThreadId() };
        self.last = Some(t);
        if let Ok(job) = std::thread::Builder::new().spawn(move || {
            let result = fetch(&location, &token);
            unsafe {
                let _ = PostThreadMessageW(id, native::WEATHER_READY, WPARAM(0), LPARAM(0));
            }
            result
        }) {
            self.pending = Some(Pending { cancel, job })
        }
    }
}
impl App {
    // Changing units only reformats the cached reading, even between the
    // cache expiring and the next minute tick.
    pub fn configure_weather(&mut self) {
        if (!self.bar.prefs.show_weather && self.bar.prefs.notch_weather == NotchWeather::Off)
            || self.weather.last.is_none()
            || self.weather.location != self.bar.prefs.weather_location
        {
            self.refresh_weather(false);
        } else {
            self.update_weather();
        }
    }
    pub fn refresh_weather(&mut self, manual: bool) {
        self.weather.refresh(
            self.items.live && self.bar.writable,
            &self.bar.prefs,
            manual,
        );
        self.update_weather();
    }
    pub fn rest_readout(&self) -> island::Readout {
        let p = &self.bar.prefs;
        let reading = self.weather.reading.as_ref();
        island::Readout {
            time: if p.notch_clock {
                self.clock.clone()
            } else {
                String::new()
            },
            date: if !p.notch_date {
                String::new()
            } else if self.bar.writable {
                native::short_date()
            } else {
                "Mon 14".into()
            },
            sky: reading.filter(|_| p.notch_sky).map(|r| r.sky),
            temp: reading
                .filter(|_| p.notch_temp)
                .map(|r| format_temp(r.c, p.temperature_unit))
                .unwrap_or_default(),
            order: NotchPart::order(&p.notch_order),
            countdown: None,
            matrix: p.matrix_numerals(),
        }
    }
    fn update_weather(&mut self) {
        let pill = self
            .weather
            .reading
            .as_ref()
            .map(|r| (r.sky, format_temp(r.c, self.bar.prefs.temperature_unit)));
        let readout = self.rest_readout();
        for screen in &mut self.screens {
            if let Some((surface, island)) = &mut screen.notch {
                let mut next = readout.clone();
                next.countdown = island.readout.countdown;
                if next != island.readout {
                    island.readout = next;
                    surface.dirty = true;
                }
            }
            if let Some((surface, dock)) = &mut screen.dock {
                if dock.weather != pill {
                    dock.weather.clone_from(&pill);
                    surface.dirty = true;
                }
            }
        }
        // The card on show, whether the pointer is on its instrument or on
        // the card itself.
        if let Some((s, id)) = self.items.shown.clone() {
            if self.card.is_some()
                && matches!(id.as_str(), dock::UTILITY | items::CLOCK)
                && s < self.screens.len()
            {
                let _ = self.show_card(s, &id);
            }
        }
    }
    /// Collect a finished request without waiting for its message.
    pub fn poll_weather(&mut self) {
        if self
            .weather
            .pending
            .as_ref()
            .is_some_and(|p| p.job.is_finished())
        {
            self.weather_ready()
        }
    }
    pub fn weather_ready(&mut self) {
        let Some(pending) = self.weather.pending.take() else {
            return;
        };
        if let Ok(Some(reading)) = pending.job.join() {
            if !pending.cancel.load(Ordering::Acquire) {
                self.weather.reading = Some(reading)
            }
        }
        self.configure_weather();
        self.ui.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weather_faces_and_instruments() {
        const TALL: f32 = 470.;
        let (r, _) = headless(16, 16).unwrap();
        let old = menu::SKIN.get();
        let image = r
            .snapshot(1008., 3. * TALL, 1.5, |c| {
                for (i, sky) in WeatherSky::ALL.iter().copied().enumerate() {
                    let col = i % 3;
                    let pale = col == 1;
                    let p = Preferences {
                        interface_style: [
                            InterfaceStyle::Dither,
                            InterfaceStyle::Sable,
                            InterfaceStyle::Focus,
                        ][col],
                        focus_desktop: true,
                        ..Default::default()
                    };
                    let skin = Palette::for_preferences(
                        Look {
                            material: if pale {
                                Material::LightLiquidGlass
                            } else {
                                Material::DarkLiquidGlass
                            },
                            ..Default::default()
                        },
                        true,
                        &p,
                        VIOLET,
                    );
                    menu::SKIN.set(skin.lifted());
                    let mut sample = WeatherReading::sample();
                    sample.sky = sky;
                    sample.observed = observation("2026-12-14T20:30");
                    if i == 4 {
                        sample.city = "San Fernando del Valle de Catamarca".into();
                        sample.c = -75.;
                        sample.visibility = None;
                    }
                    let mut face = card(Some(&sample), &p, String::new(), 0);
                    // The printed scene stands in a well of its own.
                    assert_eq!(face.scene_box().is_some(), col == 0);
                    assert!(face.height() < TALL - 100.);
                    face.x = 16.;
                    face.y = 16.;
                    face.reveal = Spring::new(1.);
                    c.local(col as f32 * 336., (i / 3) as f32 * TALL, 1., || {
                        c.fill(
                            0.,
                            0.,
                            336.,
                            TALL,
                            0.,
                            if pale { 0xd0d9ed } else { 0x20232c },
                            1.,
                        );
                        face.draw(c, VIOLET);
                        c.panel(16., 384., menu::WIDTH, 60., 16., skin);
                        c.inked(pale, || {
                            for (j, mark) in WeatherSky::ALL.iter().copied().enumerate() {
                                c.weather_mark(
                                    mark,
                                    26. + 32. * j as f32,
                                    403.,
                                    22.,
                                    0.,
                                    0.,
                                    p.dither(),
                                )
                            }
                        });
                    });
                }
            })
            .unwrap();
        menu::SKIN.set(old);
        if let Some(path) = std::env::var_os("SABLE_WEATHER_SHEET") {
            std::fs::write(path, encode_png(&image).unwrap()).unwrap();
        }
    }
    #[test]
    fn conditions_hours_and_units() {
        use WeatherSky::*;
        for (code, expected) in [
            (0, ClearDay),
            (2, PartlyCloudy),
            (3, Cloudy),
            (45, Fog),
            (63, Rain),
            (85, Snow),
            (95, Storm),
        ] {
            assert_eq!(sky(code, true), expected);
        }
        assert_eq!(sky(0, false), ClearNight);
        assert_eq!(sky(1, false), PartlyCloudyNight);
        let data = serde_json::json!({"current":{"time":"2026-12-14T20:30","temperature_2m":22,"apparent_temperature":23.3,"wind_speed_10m":10,"relative_humidity_2m":48,"weather_code":2,"is_day":0},"hourly":{"time":["2026-12-14T00:00","2026-12-14T20:00"],"visibility":[500,16000]}});
        let r = WeatherReading::parse("New York".into(), &data).unwrap();
        assert_eq!(r.visibility, Some(16.));
        assert!(WeatherReading::parse(String::new(), &Value::Null).is_none());
        assert_eq!(encoded("São &"), "S%C3%A3o%20%26");
        let mut p = Preferences::default();
        let us = card(Some(&r), &p, "Mon, Dec 14".into(), 0);
        // A reply from before the hours were asked for still makes a card.
        assert!(r.hours.is_empty() && r.range.is_none() && r.rain.is_none());
        let face = us.weather.unwrap();
        assert_eq!(face.now().sky, PartlyCloudyNight);
        assert_eq!(face.now().says, "Partly cloudy");
        assert_eq!((face.now().figure.as_str(), face.unit), ("72°", "F"));
        assert_eq!(face.now().aside, "Feels like 74°");
        assert!(!face.has_hours() && face.range.is_empty());
        assert!(face.stamp.starts_with("Mon, Dec 14"));
        assert_eq!(
            us.lines
                .iter()
                .map(|l| l.value.as_str())
                .collect::<Vec<_>>(),
            ["72°F", "74°F", "6 mph", "48%", "10 mi"]
        );
        p.measurement_system = MeasurementSystem::Metric;
        p.temperature_unit = TemperatureUnit::Celsius;
        p.clock_format = ClockFormat::Hour24;
        let metric = card(Some(&r), &p, "Tue, 15 Dec".into(), 0);
        assert_eq!(metric.weather.unwrap().stamp, "Mon, 14 Dec  ·  20:30");
        assert!(observation("2026-02-30T21:00").is_none());
        assert_eq!(metric.lines[0].value, "22°C");
        assert_eq!(metric.lines[4].value, "16 km");
    }
    /// Two days of hours, as the provider answers now.
    fn reply() -> Value {
        let hours = |f: &dyn Fn(usize) -> Value| -> Value { (0..48).map(f).collect() };
        serde_json::json!({
            "current":{"time":"2026-12-14T20:30","temperature_2m":22,"apparent_temperature":23.3,
                "wind_speed_10m":10,"relative_humidity_2m":48,"weather_code":2,"is_day":0},
            "hourly":{
                "time":hours(&|i| format!("2026-12-{:02}T{:02}:00", 14 + i / 24, i % 24).into()),
                "visibility":hours(&|i| (i * 1000).into()),
                "temperature_2m":hours(&|i| (i as f32 / 2.).into()),
                "weather_code":hours(&|i| if i == 26 { 71.into() } else { 0.into() }),
                "is_day":hours(&|i| usize::from((7..18).contains(&(i % 24))).into()),
                "precipitation_probability":hours(&|i| i.into()),
            },
            "daily":{"temperature_2m_max":[27.4,9],"temperature_2m_min":[16,3]}
        })
    }
    #[test]
    fn the_steps_ahead_cross_midnight_in_the_citys_own_time() {
        use WeatherSky::*;
        let r = WeatherReading::parse("Kyoto".into(), &reply()).unwrap();
        assert_eq!(r.range, Some((27.4, 16.)));
        assert_eq!((r.rain, r.visibility), (Some(20), Some(20.)));
        assert_eq!(
            r.hours.iter().map(|h| h.hour).collect::<Vec<_>>(),
            [23, 2, 5, 8, 11, 14]
        );
        assert_eq!(
            r.hours.iter().map(|h| h.sky).collect::<Vec<_>>(),
            [ClearNight, Snow, ClearNight, ClearDay, ClearDay, ClearDay]
        );
        assert_eq!((r.hours[0].c, r.hours[0].rain), (11.5, Some(23)));
        // What the reply leaves out is not made up.
        assert!(r.hours[0].wind.is_none() && r.hours[0].feels.is_none());
        // A hole in a needed column ends the row before it. The rest of the
        // card is as it was.
        let mut torn = reply();
        torn["hourly"]["temperature_2m"][29] = Value::Null;
        torn["daily"] = Value::Null;
        let torn = WeatherReading::parse("Kyoto".into(), &torn).unwrap();
        assert_eq!((torn.hours.len(), torn.range), (2, None));
        let mut late = reply();
        late["hourly"].as_object_mut().unwrap().remove("is_day");
        late["hourly"]["time"].as_array_mut().unwrap().truncate(30);
        let late = WeatherReading::parse("Kyoto".into(), &late).unwrap();
        assert_eq!(late.hours.len(), 3);
        assert_eq!(late.hours[0].sky, ClearNight);
        assert_eq!(hour_text(0, ClockFormat::Hour12), "12 AM");
        assert_eq!(hour_text(15, ClockFormat::Hour12), "3 PM");
        assert_eq!(hour_text(3, ClockFormat::Hour24), "03:00");
        assert_eq!(degrees(-3.6, TemperatureUnit::Celsius), "-4°");
    }
    #[test]
    fn pointing_at_an_hour_shows_it_and_leaving_returns_to_now() {
        let p = Preferences {
            interface_style: InterfaceStyle::Dither,
            temperature_unit: TemperatureUnit::Celsius,
            ..Default::default()
        };
        let make = |p: &Preferences| card(Some(&WeatherReading::sample()), p, String::new(), 0);
        let mut card = make(&p);
        let face = card.weather.as_mut().unwrap();
        assert!(face.scene && face.matrix && face.has_hours());
        let top = face.head() + METRICS;
        let step = |i: usize| (STEP.0 + (i as f32 + 0.5) * STEP.1, top + 30.);
        // Every column answers across its whole width, and only there.
        for i in 0..STEPS {
            assert_eq!(face.step_at(step(i).0, step(i).1), Some(i));
            assert!(step(i).0 + STEP.1 / 2. <= menu::WIDTH - 9.)
        }
        assert_eq!(face.step_at(step(0).0, top - 1.), None);
        assert_eq!(face.step_at(step(0).0, top + HOURS), None);
        assert_eq!(face.step_at(4., top + 30.), None);
        assert!(!face.point(Some((100., 80.))));
        assert_eq!(face.now().figure, "22°");
        assert!(face.point(Some(step(2))));
        assert_eq!(face.now().figure, "18°");
        assert_eq!(face.now().says, "Rain  ·  6 PM");
        assert_eq!(
            (face.was, face.now().sky),
            (WeatherSky::PartlyCloudy, WeatherSky::Rain)
        );
        assert!(face.update(0.1, false));
        // Fresh numbers under the pointer keep the hour it is on.
        let mut next = make(&p);
        next.carry(&card);
        let face = next.weather.as_mut().unwrap();
        assert_eq!((face.shown, face.now().figure.as_str()), (3, "18°"));
        assert!(face.point(None));
        assert_eq!((face.shown, face.now().figure.as_str()), (0, "22°"));
        // Reduced motion seats the change at once.
        assert!(!face.update(0., true));
        // With the row switched off the card is shorter and holds now alone.
        let plain = make(&Preferences {
            weather_hours: false,
            ..p.clone()
        });
        assert_eq!(plain.height() + HOURS, next.height());
        // The optical mark has no clock of its own.
        let optical = make(&Preferences {
            interface_style: InterfaceStyle::Sable,
            ..p.clone()
        });
        assert!(!optical.weather.as_ref().unwrap().alive() && optical.scene_box().is_none());
        assert!(next.weather.as_ref().unwrap().alive() && next.scene_box().is_some());
    }
    #[test]
    fn no_network_or_polling_in_tests_proofs_or_disabled_mode() {
        let mut w = Weather::default();
        let mut p = Preferences::default();
        w.refresh(false, &p, true);
        assert!(w.reading.is_some() && w.pending.is_none() && w.last.is_none());
        // Handoff to the real shell, offline: the sample must disappear.
        w.refresh(true, &p, false);
        assert!(w.reading.is_none() && w.pending.is_none() && w.last.is_none());
        w.reading = Some(WeatherReading::sample());
        w.last = Some(10.);
        p.temperature_unit = TemperatureUnit::Celsius;
        w.refresh(true, &p, false);
        assert!(w.reading.is_some() && w.pending.is_none() && w.last == Some(10.));
        p.weather_location = "Berlin".into();
        w.refresh(true, &p, false);
        assert!(w.reading.is_none() && w.last.is_none() && w.pending.is_none());
        p.show_weather = false;
        w.refresh(true, &p, true);
        assert!(w.reading.is_none() && w.pending.is_none());
        p.notch_weather = NotchWeather::Symbol;
        w.refresh(false, &p, true);
        assert!(w.reading.is_some());
        p.notch_weather = NotchWeather::Off;
        w.refresh(false, &p, true);
        assert!(w.reading.is_none());
        w.last = Some(10.);
        assert!(!w.due(1809., false) && w.due(1810., false));
        assert!(!w.due(19., true) && w.due(20., true));
    }
}
