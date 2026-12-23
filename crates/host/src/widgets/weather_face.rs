//! The weather: a sky with the figures for one time, the hours ahead as a
//! curve, and now as a gauge between the low and the high of the day.
//! Pointing at an hour shows that hour in place of now.
use super::*;
use crate::weather::Hour;

const HOURS: usize = 1;
const GAUGE: usize = 2;

/// How many hours ahead a widget holds.
const STEPS: usize = 6;
/// Seconds one sky takes to become another.
const CHANGE: f32 = 0.5;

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
/// `72°`, where the unit is said once elsewhere.
pub fn degrees(c: f32, unit: TemperatureUnit) -> String {
    let mut text = format_temp(c, unit);
    text.truncate(text.find('°').map_or(text.len(), |at| at + '°'.len_utf8()));
    text
}
/// An hour as short as it reads: `3 PM`, or `15:00`.
pub fn hour_text(hour: u16, format: ClockFormat) -> String {
    match format {
        ClockFormat::Hour24 => format!("{hour:02}:00"),
        ClockFormat::Hour12 => format!(
            "{} {}",
            (hour + 11) % 12 + 1,
            if hour < 12 { "AM" } else { "PM" }
        ),
    }
}

/// Everything the widget says about one time, in the units it is shown in.
/// Set when it is fed, so no frame writes a word.
#[derive(Clone, PartialEq)]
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
    c: f32,
    /// Rain, humidity and wind as shares, and what they read.
    shares: [Option<f32>; 3],
    rain: String,
}
/// A strong wind, where the gauge of it is full: 75 km/h, a gale.
const GALE: f32 = 75.;
impl Moment {
    fn new(h: &Hour, time: String, p: &Preferences) -> Self {
        let unknown = || "—".to_owned();
        let sys = p.measurement_system;
        let mut aside = h.feels.map_or_else(String::new, |v| {
            format!("Feels like {}", degrees(v, p.temperature_unit))
        });
        let falls = if h.sky == WeatherSky::Snow {
            "snow"
        } else {
            "rain"
        };
        if let Some(rain) = h.rain {
            if !aside.is_empty() {
                aside.push_str("  ·  ")
            }
            aside.push_str(&format!("{rain}% {falls}"))
        }
        let share = |v: Option<u8>| v.map(|v| f32::from(v) / 100.);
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
            c: h.c,
            shares: [share(h.rain), share(h.humidity), h.wind.map(|v| v / GALE)],
            rain: h.rain.map_or_else(unknown, |v| format!("{v}%")),
        }
    }
}

/// What it shows, set when it is fed.
#[derive(Clone, PartialEq)]
struct Facts {
    city: String,
    /// Now, and then each hour ahead.
    moments: Vec<Moment>,
    range: String,
    /// The high and the low as they were read.
    span: Option<(f32, f32)>,
    unit: &'static str,
    stamp: String,
    accent: u32,
    dither: f32,
    texture: DitherAccent,
    /// The sky is a printed scene, not the optical mark.
    scene: bool,
    motion: bool,
}
impl Facts {
    fn new(r: &WeatherReading, s: &Sources) -> Self {
        let p = s.prefs;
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
        let t = r.observed.unwrap_or(s.now);
        let day = format_date(
            t.wYear,
            t.wMonth,
            t.wDay,
            t.wDayOfWeek,
            p.measurement_system,
        );
        Self {
            city: r.city.clone(),
            moments: std::iter::once(Moment::new(&now, String::new(), p))
                .chain(
                    r.hours
                        .iter()
                        .take(STEPS)
                        .map(|h| Moment::new(h, hour_text(h.hour, p.clock_format), p)),
                )
                .collect(),
            range: r.range.map_or_else(String::new, |(high, low)| {
                let unit = p.temperature_unit;
                format!("H {}   L {}", degrees(high, unit), degrees(low, unit))
            }),
            span: r.range,
            unit: match p.temperature_unit {
                TemperatureUnit::Fahrenheit => "F",
                TemperatureUnit::Celsius => "C",
            },
            stamp: match r.observed {
                Some(t) => {
                    let time = native::clock_text(t.wHour, t.wMinute, p.clock_format);
                    format!("{day}  ·  {time}")
                }
                None => day,
            },
            accent: p.accent_on(SurfaceId::Popups),
            dither: p.dither(),
            texture: p.dither_accent,
            scene: p.halftone_weather(),
            motion: p.icon_micro_animations,
        }
    }
}

/// The heights of the measurements, of the row of hours and of the foot.
/// Space alone parts them: the widget has no rules.
const METRICS: f32 = 52.;
const ROW: f32 = 74.;
const FOOT: f32 = 30.;
/// The figures under a printed scene, and the line above it.
const UNDER: f32 = 58.;
const ABOVE: f32 = 38.;
/// What stands above the measurements where the sky is the optical mark.
const HEAD_MARK: f32 = 124.;
/// The height of a printed scene where nothing asks for another.
const SCENE: f32 = 108.;

pub struct Weather {
    facts: Option<Facts>,
    /// The first reading is on its way.
    waiting: bool,
    /// The row of hours is switched on.
    row: bool,
    /// The moment on show, and the sky it is taking the place of.
    shown: usize,
    was: WeatherSky,
    turn: Spring,
    figure: Reading,
    curve: Curve,
    line: Kept,
    face: usize,
}
impl Default for Weather {
    fn default() -> Self {
        Self {
            facts: None,
            waiting: false,
            row: true,
            shown: 0,
            was: WeatherSky::ClearDay,
            turn: Spring::new(1.),
            figure: Reading::default(),
            curve: Curve::default(),
            line: Kept::default(),
            face: 0,
        }
    }
}
impl Weather {
    fn now<'a>(&self, f: &'a Facts) -> &'a Moment {
        &f.moments[self.shown.min(f.moments.len() - 1)]
    }
    /// How many hours ahead stand at the foot.
    fn steps(&self) -> usize {
        self.facts
            .as_ref()
            .filter(|_| self.row || self.face == HOURS)
            .map_or(0, |f| f.moments.len() - 1)
    }
    fn show(&mut self, moment: usize) -> bool {
        let Some(f) = &self.facts else {
            return false;
        };
        let moment = if moment < f.moments.len() { moment } else { 0 };
        if moment == self.shown {
            return false;
        }
        let sky = self.now(f).sky;
        self.shown = moment;
        self.change(sky);
        true
    }
    /// The moment on show is another, or says something else, than `sky`.
    fn change(&mut self, sky: WeatherSky) {
        let Some(f) = &self.facts else {
            return;
        };
        let next = &f.moments[self.shown];
        if next.sky != sky && self.turn.x >= 0.5 {
            self.was = sky;
            self.turn = Spring::default()
        }
        self.figure.set(&next.figure)
    }

    // ---- The scene ----

    fn row_height(&self) -> f32 {
        if self.steps() > 0 && self.row {
            ROW
        } else {
            0.
        }
    }
    /// The well of the printed scene.
    fn well(&self, at: &Plan) -> Box4 {
        match at.size {
            WidgetSize::Small => (8., 8., at.w - 16., 84.),
            WidgetSize::Medium => (8., 8., at.h - 16., at.h - 16.),
            WidgetSize::Large => {
                let rest = ABOVE + UNDER + METRICS + self.row_height() + FOOT;
                (10., ABOVE, at.w - 20., (at.h - rest).clamp(60., 170.))
            }
        }
    }
    /// Where the measurements start in the large one.
    fn head(&self, at: &Plan) -> f32 {
        at.h - METRICS - self.row_height() - FOOT
    }
    fn figure(&self, v: &View, f: &Facts, x: f32, top: f32, height: f32) {
        // The unit stands beside it, so a long one is set lower.
        let fits = v.fit(&self.figure.text, v.at.right() - x - 14., height);
        let top = top + height - fits;
        let right = self.figure.draw(v, x, top, fits);
        v.text(f.unit, right + 4., top + 6., 16., (BODY, 1), v.quiet())
    }
    fn draw_scene_face(&self, v: &View, f: &Facts) {
        let (c, at, now) = (v.c, v.at, self.now(f));
        let quiet = v.quiet();
        if f.scene {
            self.draw_well(v)
        } else {
            self.pool(v, f)
        }
        match (at.size, f.scene) {
            (WidgetSize::Small, true) => {
                self.figure(v, f, M, 102., 28.);
                v.text(&now.says, M, at.foot() - 6., at.room(), (LABEL, 1), quiet)
            }
            (WidgetSize::Small, false) => {
                self.mark(v, f, (at.w - 76., 8., 64.));
                self.figure(v, f, M, 76., 42.);
                v.text(&now.says, M, at.foot() - 6., at.room(), (LABEL, 1), quiet)
            }
            (WidgetSize::Medium, _) => {
                let (x, y) = if f.scene { (at.h + 8., 0.) } else { (M, 0.) };
                let w = if f.scene { at.right() - x } else { 190. };
                v.text(&f.city, x, y + 24., w, (HEAD, 1), WHITE);
                self.figure(v, f, x, y + 42., 42.);
                v.text(&now.says, x, 106., w, (BODY, 1), WHITE);
                v.text(&f.range, x, 124., w, (LABEL, 1), quiet);
                v.text(&now.aside, x, 142., w, (LABEL, 1), quiet);
                if !f.scene {
                    self.mark(v, f, (at.w - 124., 20., 108.))
                }
            }
            (WidgetSize::Large, _) => {
                if f.scene {
                    self.head_scene(v, f)
                } else {
                    self.head_mark(v, f)
                }
                self.metrics(v, f, self.head(&at));
                if self.row_height() > 0. {
                    self.hours(v, f)
                }
                self.stamp(v, f);
                let _ = c;
            }
        }
    }
    fn stamp(&self, v: &View, f: &Facts) {
        let foot = v.at.h - 17.;
        v.text(&f.stamp, M, foot, v.at.room() - 80., (TINY, 1), v.quiet());
        v.right("Open-Meteo", v.at.right(), foot, 76., (TINY, 1), v.quiet())
    }
    /// A dark well holds the scene. The figures stand under it.
    fn draw_well(&self, v: &View) {
        let (c, p) = (v.c, v.p);
        c.inked(false, || {
            let (x, y, w, h) = self.well(&v.at);
            let r = v.inner(x);
            // On a pale sheet it is a screen of deep night, not a hole.
            let night = if p.light { 0x0c1019 } else { 0x050608 };
            c.fill(x, y, w, h, r, night, 1.);
            if p.contrast {
                return c.ring(x, y, w, h, r, WHITE, 0.6, 1.);
            }
            // The well is cut into the sheet: shaded under its upper edge,
            // and lit along the lower one.
            c.ring_linear(
                x + c.px / 2.,
                y + c.px / 2.,
                w - c.px,
                h - c.px,
                r,
                &[(0., 0xffffff, 0.05), (1., 0xffffff, 0.17)],
                1.,
                c.px,
            )
        })
    }
    fn head_scene(&self, v: &View, f: &Facts) {
        let (at, now) = (v.at, self.now(f));
        let right = at.right();
        let says = v.wide(&now.says, (LABEL, 1)).min(160.);
        v.text(&f.city, M, 21., at.room() - says - 14., (HEAD, 1), WHITE);
        v.right(&now.says, right, 21., 161., (LABEL, 1), v.quiet());
        let top = v.c.snap(self.head(&at) - 47.);
        self.figure(v, f, M, top, 35.);
        v.right(&f.range, right, top + 9., 150., (BODY, 1), WHITE);
        v.right(&now.aside, right, top + 29., 180., (LABEL, 1), v.quiet())
    }
    /// The light a sky throws on the sheet around its mark.
    fn pool(&self, v: &View, f: &Facts) {
        let (c, p, at) = (v.c, v.p, v.at);
        if p.contrast || p.focus {
            return;
        }
        let turn = self.turn.x;
        let (x, y) = (at.w - 67., 26.);
        let pool = |sky, share: f32| {
            let light = sky_light(sky);
            c.fade(share, || {
                c.radial(
                    0.,
                    0.,
                    at.w,
                    at.h,
                    at.r,
                    (x, y),
                    (at.w * 0.65, 127.),
                    &[(0., light, 0.28), (0.54, light, 0.1), (1., light, 0.)],
                    1.,
                )
            })
        };
        pool(self.now(f).sky, turn);
        pool(self.was, 1. - turn);
        if !at.large() {
            return;
        }
        let top = self.head(&at) - 36.;
        match f.texture {
            DitherAccent::Fade => {
                c.dither_fade(at.w - 169., top + 7., 156., 19., f.accent, f.dither * 0.75)
            }
            DitherAccent::Dots => c.halftone(at.w - 169., top, 156., 26., f.accent, f.dither),
            DitherAccent::Off => {}
        }
    }
    /// The optical mark. One hour's mark sinks away as the next one comes up
    /// in its place.
    fn mark(&self, v: &View, f: &Facts, (x, y, side): (f32, f32, f32)) {
        let c = v.c;
        let turn = self.turn.x;
        let dither = if v.p.contrast || v.p.focus {
            0.
        } else {
            f.dither
        };
        let mark = |sky, share: f32, low: f32| {
            let size = side * (0.9 + 0.1 * share);
            c.fade(share, || {
                c.weather_mark(
                    sky,
                    x + (side - size) / 2.,
                    y + low + (side - size) / 2.,
                    size,
                    if f.motion { 1. } else { 0. },
                    0.,
                    dither,
                )
            })
        };
        if turn < 1. {
            mark(self.was, (1. - turn * 2.).max(0.), 5. * turn)
        }
        mark(self.now(f).sky, (turn * 2. - 1.).max(0.), 5. * (1. - turn))
    }
    fn head_mark(&self, v: &View, f: &Facts) {
        let (at, now) = (v.at, self.now(f));
        let quiet = v.quiet();
        let head = self.head(&at);
        // What room there is over the least goes between the lines.
        let air = ((head - HEAD_MARK) / 2.).max(0.);
        let side = (84. + air).min(120.);
        self.mark(v, f, (at.w - 21. - side, 12., side));
        v.text(&f.city, M, 21., at.room() - side, (HEAD, 1), WHITE);
        self.figure(v, f, M, (36. + air * 0.6).round(), 35.);
        let y = head - 38.;
        v.text(&now.says, M, y, 172., (BODY, 1), WHITE);
        v.text(&f.range, M, y + 20., 92., (LABEL, 1), quiet);
        let left = v.wide(&f.range, (LABEL, 1)).min(92.) + 12.;
        v.right(
            &now.aside,
            at.right(),
            y + 20.,
            at.room() - left,
            (LABEL, 1),
            quiet,
        )
    }
    fn metrics(&self, v: &View, f: &Facts, y: f32) {
        let tint = if v.p.contrast { WHITE } else { f.accent };
        let step = v.at.room() / 3.;
        for (i, label) in ["Wind", "Humidity", "Visibility"].into_iter().enumerate() {
            let x = M + i as f32 * step;
            v.c.local(x, y + 9.5, 0.74, || metric_mark(v.c, i, tint));
            v.text(label, x + 20., y + 16., step - 22., (TINY, 1), v.quiet());
            v.text(
                &self.now(f).metrics[i],
                x,
                y + 36.,
                step - 6.,
                (HEAD, 1 | TABULAR),
                WHITE,
            )
        }
    }
    /// A small mark of a sky, printed or drawn.
    fn sky(&self, v: &View, f: &Facts, sky: WeatherSky, (x, y): (f32, f32), lit: f32) {
        let c = v.c;
        if f.scene {
            let (w, h) = c.sky_points_size();
            c.sky_points(sky, x - w / 2., y - h / 2., lit)
        } else {
            c.weather_mark(sky, x - 11., y - 11.5, 22., 0., 0., 0.)
        }
    }
    fn hours(&self, v: &View, f: &Facts) {
        for (i, hour) in f.moments.iter().skip(1).enumerate() {
            let action = Action::Hour(i as u8 + 1);
            let Some((x, y, w, h)) = v.spot(action) else {
                continue;
            };
            v.lit(action, (x + 1.5, y + 6., w - 3., h - 9.), 9.);
            let lit = v.over.amount(action);
            v.centre(&hour.time, x, y + 17., w, (TINY, 1), v.quiet());
            self.sky(v, f, hour.sky, (x + w / 2., y + 36.), lit);
            v.centre(&hour.figure, x + 1., y + 59., w, (BODY, 1 | TABULAR), WHITE)
        }
    }

    // ---- The hours as a curve ----

    /// The box of the curve: from the middle of the first column to the
    /// middle of the last, and how wide a column is.
    fn plot(&self, at: &Plan) -> (Box4, f32) {
        let count = self.steps() + 1;
        let col = at.room() / count as f32;
        let (top, h) = match at.size {
            WidgetSize::Small => return ((M, 60., at.room(), 56.), col),
            WidgetSize::Medium => (68., 30.),
            WidgetSize::Large => (128., at.h - 340. + 60.),
        };
        ((M + col / 2., top, at.room() - col, h), col)
    }
    fn draw_curve(&self, v: &View, f: &Facts, area: Box4) {
        let (c, p) = (v.c, v.p);
        let (x, y, w, h) = area;
        let count = f.moments.len().max(2) - 1;
        let place = |i: usize| x + w * i as f32 / count as f32;
        let colour = |along: f32| {
            let at = along * count as f32;
            let i = (at as usize).min(count - 1);
            let t = at - i as f32;
            let c = f.moments[i].c + (f.moments[i + 1].c - f.moments[i].c) * t;
            heat(c, p.light)
        };
        if v.dither() {
            let pitch = c.grid(4.);
            let (cols, rows) = ((w / pitch) as usize + 1, (h / pitch) as usize + 2);
            let left = x - pitch / 2.;
            let here = self.shown as f32 / count as f32;
            c.print(left, y - pitch / 2., (cols, rows), pitch, 1., |i, j| {
                let along = (i as f32 / (cols - 1).max(1) as f32).min(1.);
                let crest = ((1. - self.curve.at(along)) * (rows - 1) as f32).round();
                let deep = j as f32 - crest;
                let near = 1. - ((along - here).abs() * count as f32).min(1.);
                if deep < 0. {
                    Tone::NONE
                } else if deep == 0. {
                    Tone::new(0.8 + 0.2 * near, colour(along))
                } else {
                    let under = 1. - deep / rows as f32;
                    Tone::new((0.16 + 0.34 * near) * under, colour(along))
                }
            });
        } else {
            let sable = v.sable();
            self.line.with(
                area,
                || {
                    let (from, path) = self.curve.path(area);
                    let mut body = path.clone();
                    body.push(render::Path::Line(x + w, y + h + 10.));
                    body.push(render::Path::Line(x, y + h + 10.));
                    [
                        c.outline(from.0, from.1, &path, false),
                        c.outline(from.0, from.1, &body, true),
                    ]
                    .into_iter()
                    .flatten()
                    .collect()
                },
                |shapes| {
                    let [line, body] = shapes else {
                        return;
                    };
                    if sable && !p.contrast {
                        c.lit(
                            body,
                            (x, y),
                            (x, y + h + 10.),
                            &[(0., v.hue, 0.24), (1., v.hue, 0.)],
                            1.,
                            0.,
                        );
                    }
                    if sable {
                        let stop = |t: f32| (t, colour(t), 1.);
                        c.lit(
                            line,
                            (x, y),
                            (x + w, y),
                            &[stop(0.), stop(0.33), stop(0.67), stop(1.)],
                            1.,
                            2.4,
                        )
                    } else {
                        c.solid(line, WHITE, 0.8, 1.5)
                    }
                },
            )
        }
        // The hour on show stands on the curve.
        let i = self.shown.min(count);
        let (px, py) = (
            place(i),
            y + h * (1. - self.curve.at(i as f32 / count as f32)),
        );
        if v.dither() {
            return;
        }
        if v.sable() && !p.contrast {
            c.glow(px, py, 11., 11., colour(i as f32 / count as f32), 0.4)
        }
        c.disc(
            px,
            py,
            4.5,
            4.5,
            if p.light { 0xffffff } else { 0x101014 },
            1.,
        );
        c.disc(px, py, 3.2, 3.2, WHITE, 1.)
    }
    fn draw_hours_face(&self, v: &View, f: &Facts) {
        let (at, now, quiet) = (v.at, self.now(f), v.quiet());
        if f.moments.len() < 3 {
            // An old reply holds no hours. Now is all there is to say.
            return self.draw_gauge_face(v, f);
        }
        let (area, col) = self.plot(&at);
        match at.size {
            WidgetSize::Small => {
                self.figure(v, f, M, M, 28.);
                self.sky(v, f, now.sky, (at.right() - 14., 30.), 1.);
                self.draw_curve(v, f, area);
                let last = &f.moments[f.moments.len() - 1].time;
                let y = at.foot() - 5.;
                v.text("Now", M, y, 40., (TINY, 1), quiet);
                return v.right(last, at.right(), y, 60., (TINY, 1), quiet);
            }
            WidgetSize::Medium => {
                let right = self.figure.draw(v, M, M, 28.);
                let x = right + 12.;
                let w = at.right() - x;
                v.text(&now.says, x, 22., w, (BODY, 1), WHITE);
                v.text(&now.aside, x, 40., w, (LABEL, 1), quiet)
            }
            WidgetSize::Large => {
                v.text(&f.city, M, 22., at.room() - 100., (HEAD, 1), WHITE);
                v.right(&f.range, at.right(), 22., 98., (LABEL, 1), quiet);
                self.figure(v, f, M, 42., 42.);
                let x = M + v.figure_width(&now.figure, 42.).max(76.) + 28.;
                v.text(&now.says, x, 56., at.right() - x, (BODY, 1), WHITE);
                v.text(&now.aside, x, 76., at.right() - x, (LABEL, 1), quiet)
            }
        }
        for (i, hour) in f.moments.iter().enumerate() {
            let action = Action::Hour(i as u8);
            let x = M + col * i as f32;
            if let Some(spot) = v.spot(action) {
                v.lit(action, spot, 9.)
            }
            let name = if i == 0 { "Now" } else { &hour.time };
            let below = area.1 + area.3;
            let marks = if at.large() { 28. } else { 22. };
            self.sky(
                v,
                f,
                hour.sky,
                (x + col / 2., below + marks),
                v.over.amount(action),
            );
            v.centre(name, x, below + marks + 22., col, (TINY, 1), quiet);
            if at.large() {
                let y = area.1 + area.3 * (1. - self.curve.at(i as f32 / self.steps() as f32));
                v.centre(
                    &hour.figure,
                    x + 1.,
                    y - 15.,
                    col,
                    (LABEL, 1 | TABULAR),
                    WHITE,
                )
            }
        }
        self.draw_curve(v, f, area);
        if at.large() {
            self.metrics(v, f, at.h - FOOT - METRICS);
            self.stamp(v, f)
        }
    }

    // ---- Now as a gauge ----

    fn ring(&self, v: &View, f: &Facts, (x, y, r): (f32, f32, f32), width: f32) {
        let now = self.now(f);
        // Without the day's high and low it stands between frost and heat.
        let (high, low) = f.span.unwrap_or((40., -10.));
        v.c.ring_gauge(
            RingGauge {
                x,
                y,
                r,
                width,
                value: (now.c - low) / (high - low).max(1.),
                done: 0.,
            },
            v.phase,
            if v.sable() {
                heat(now.c, v.p.light)
            } else {
                v.hue
            },
            v.p,
        )
    }
    fn ring_figure(&self, v: &View, f: &Facts, (x, y, r): (f32, f32, f32)) {
        let height = if r > 60. { 35. } else { 28. };
        let wide = v.figure_width(&self.now(f).figure, height);
        // The sign hangs past the middle, so the digits stand on it.
        let lean = v.figure_width("°", height) * 0.4;
        self.figure.draw(
            v,
            (x - wide / 2. + lean).round(),
            y - height / 2. - 4.,
            height,
        );
        v.centre(
            condition(self.now(f).sky),
            x - r + 14.,
            y + height / 2. + 8.,
            r * 2. - 28.,
            (TINY, 1),
            v.quiet(),
        )
    }
    fn gauges(&self, v: &View, f: &Facts, (x, y, w): (f32, f32, f32), step: f32) {
        let now = self.now(f);
        let falls = if now.sky == WeatherSky::Snow {
            "Snow"
        } else {
            "Rain"
        };
        let rows = [
            (falls, &now.rain),
            ("Humidity", &now.metrics[1]),
            ("Wind", &now.metrics[0]),
        ];
        for (i, (label, reads)) in rows.into_iter().enumerate() {
            let y = y + i as f32 * step;
            v.text(label, x, y, w - 60., (LABEL, 1), v.quiet());
            v.right(reads, x + w, y, 60., (LABEL, 1 | TABULAR), WHITE);
            v.c.tick_gauge(
                (x, y + 12., w, 8.),
                now.shares[i].unwrap_or(0.),
                None,
                v.hue,
                v.p,
            )
        }
    }
    fn draw_gauge_face(&self, v: &View, f: &Facts) {
        let at = v.at;
        match at.size {
            WidgetSize::Small => {
                self.ring(v, f, (82., 82., 56.), 8.);
                self.ring_figure(v, f, (82., 82., 52.))
            }
            WidgetSize::Medium => {
                self.ring(v, f, (82., 82., 56.), 8.);
                self.ring_figure(v, f, (82., 82., 52.));
                self.gauges(v, f, (176., 26., at.right() - 176.), 44.)
            }
            WidgetSize::Large => {
                let now = self.now(f);
                self.ring(v, f, (92., 100., 66.), 9.);
                self.ring_figure(v, f, (92., 100., 62.));
                let (x, w) = (188., at.right() - 188.);
                v.text(&f.city, x, 60., w, (HEAD, 1), WHITE);
                v.text(&f.range, x, 84., w, (BODY, 1), WHITE);
                let (feels, rain) = now
                    .aside
                    .split_once("  ·  ")
                    .unwrap_or((now.aside.as_str(), ""));
                v.text(feels, x, 104., w, (LABEL, 1), v.quiet());
                v.text(rain, x, 122., w, (LABEL, 1), v.quiet());
                self.gauges(v, f, (M, 196., at.room()), 38.);
                self.stamp(v, f)
            }
        }
    }
}
impl Part for Weather {
    fn feed(&mut self, s: &Sources, at: &Plan) -> bool {
        self.face = at.face;
        let facts = s.weather.map(|r| Facts::new(r, s));
        let (waiting, row) = (s.fetching, s.prefs.weather_hours);
        if facts == self.facts && (waiting, row) == (self.waiting, self.row) {
            return false;
        }
        let sky = self.facts.as_ref().map(|f| self.now(f).sky);
        (self.facts, self.waiting, self.row) = (facts, waiting, row);
        self.line.clear();
        let Some(f) = &self.facts else {
            return true;
        };
        if self.shown >= f.moments.len() {
            self.shown = 0
        }
        let temps = || f.moments.iter().map(|m| m.c);
        let (low, high) = (
            temps().fold(f32::INFINITY, f32::min),
            temps().fold(f32::NEG_INFINITY, f32::max),
        );
        // A day of one temperature is a level line and not a mountain.
        let span = (high - low).max(4.);
        let middle = (high + low) / 2.;
        self.curve = Curve::new(temps().map(|c| 0.5 + (c - middle) / span).collect());
        // The first reading of all simply stands there.
        let sky = sky.unwrap_or(f.moments[self.shown].sky);
        self.change(sky);
        true
    }
    fn step(&mut self, dt: f32, motion: Motion) -> bool {
        let still = motion == Motion::Reduced;
        self.turn.fade(true, CHANGE, CHANGE, dt, still) | self.figure.update(dt, still)
    }
    fn spots(&self, at: &Plan, out: &mut Vec<Spot>) {
        if self.facts.is_none() {
            return out.push(Spot {
                action: Action::Refresh,
                at: (0., 0., at.w, at.h),
            });
        }
        let mut hours = |from: usize, x: f32, top: f32, w: f32, h: f32| {
            for i in from..=self.steps() {
                out.push(Spot {
                    action: Action::Hour(i as u8),
                    at: (x + (i - from) as f32 * w, top, w, h),
                })
            }
        };
        match (at.face, at.size) {
            (0, WidgetSize::Large) if self.row_height() > 0. => {
                // The whole column answers, so the row has no gaps.
                let w = ((at.w - 20.) / STEPS as f32).floor();
                let x = (at.w - w * STEPS as f32) / 2.;
                hours(1, x, self.head(at) + METRICS, w, ROW)
            }
            (HOURS, WidgetSize::Medium | WidgetSize::Large) if self.steps() > 1 => {
                let ((_, y, _, h), col) = self.plot(at);
                let (over, under) = if at.large() { (24., 60.) } else { (8., 54.) };
                hours(0, M, y - over, col, h + over + under)
            }
            _ => {}
        }
        out.push(Spot {
            action: Action::Open,
            at: (0., 0., at.w, at.h),
        })
    }
    fn point(&mut self, on: Option<Action>, _: bool) -> bool {
        self.show(match on {
            Some(Action::Hour(i)) => i.into(),
            _ => 0,
        })
    }
    fn lights(&self) -> (bool, bool) {
        let alive = self.facts.as_ref().is_some_and(|f| match self.face {
            0 => f.scene && f.motion,
            GAUGE => true,
            _ => false,
        });
        (alive, false)
    }
    fn live(&self, at: &Plan) -> Option<Box4> {
        self.facts
            .as_ref()
            .filter(|f| f.scene && at.face == 0)
            .map(|_| self.well(at))
    }
    fn draw_live(&self, v: &View) {
        let Some(f) = self.facts.as_ref().filter(|f| f.scene && v.at.face == 0) else {
            return;
        };
        let (x, y, w, h) = self.well(&v.at);
        let from = self.turn.x < 1.;
        // Its clock starts where its still stands, and a storm's with a
        // strike.
        let start = if f.moments[0].sky == WeatherSky::Storm {
            0.09
        } else {
            STILL
        };
        v.c.inked(false, || {
            v.c.weather_scene(
                self.now(f).sky,
                (x + 2., y + 2., w - 4., h - 4.),
                v.phase.map(|t| start + t),
                from.then_some((self.was, self.turn.v)),
            )
        })
    }
    fn draw(&self, v: &View) {
        let Some(f) = &self.facts else {
            return if self.waiting {
                v.empty(Glyph::Cloud, "Getting the weather", "This takes a moment")
            } else {
                v.empty(Glyph::CloudOff, "Weather unavailable", "Click to try again")
            };
        };
        match v.at.face {
            HOURS => self.draw_hours_face(v, f),
            GAUGE => self.draw_gauge_face(v, f),
            _ => self.draw_scene_face(v, f),
        }
    }
    fn natural(&self, at: &Plan) -> f32 {
        let Some(f) = &self.facts else {
            return 164.;
        };
        match at.face {
            HOURS => 340.,
            GAUGE => 324.,
            _ => {
                let head = if f.scene {
                    ABOVE + SCENE + UNDER
                } else {
                    HEAD_MARK
                };
                head + METRICS + self.row_height() + FOOT
            }
        }
    }
    fn glance(&self) -> Glance {
        let Some(f) = &self.facts else {
            return Glance {
                label: String::new(),
                figure: String::new(),
                words: if self.waiting {
                    "Getting the weather".into()
                } else {
                    "Weather unavailable".into()
                },
                picture: Picture::Mark(Glyph::Cloud),
                action: Action::Refresh,
            };
        };
        let now = self.now(f);
        Glance {
            label: f.city.clone(),
            figure: now.figure.clone(),
            words: if f.range.is_empty() {
                now.says.clone()
            } else {
                format!("{}  {}", now.says, f.range.replace("   ", " "))
            },
            picture: Picture::Sky(now.sky),
            action: Action::Open,
        }
    }
}
/// The colour of a temperature, from frost to heat. Deeper on a pale sheet.
fn heat(c: f32, light: bool) -> u32 {
    const STOPS: [(f32, u32); 5] = [
        (-10., 0x7f9bff),
        (5., 0x5cc3ff),
        (16., 0x74dcb4),
        (25., 0xffc95e),
        (36., 0xff7f50),
    ];
    let c = if c.is_finite() { c } else { 16. };
    let i = STOPS.iter().rposition(|s| c >= s.0).unwrap_or(0);
    let color = match STOPS.get(i + 1) {
        Some(next) => {
            let from = STOPS[i];
            mix(
                from.1,
                next.1,
                ((c - from.0) / (next.0 - from.0)).clamp(0., 1.),
            )
        }
        None => STOPS[i].1,
    };
    if light {
        mix(color, 0x101828, 0.46)
    } else {
        color
    }
}
/// The light a sky throws on the sheet around its mark.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::tests;
    #[test]
    fn hours_degrees_and_heat() {
        assert_eq!(hour_text(0, ClockFormat::Hour12), "12 AM");
        assert_eq!(hour_text(15, ClockFormat::Hour12), "3 PM");
        assert_eq!(hour_text(3, ClockFormat::Hour24), "03:00");
        assert_eq!(degrees(-3.6, TemperatureUnit::Celsius), "-4°");
        assert_eq!(heat(-40., false), 0x7f9bff);
        assert_eq!(heat(60., false), 0xff7f50);
        assert_eq!(heat(25., false), 0xffc95e);
        assert_eq!(heat(f32::NAN, false), 0x74dcb4)
    }
    #[test]
    fn pointing_at_an_hour_shows_it_and_leaving_returns_to_now() {
        let set = tests::Set::new(InterfaceStyle::Dither);
        let s = set.sources();
        let mut card = Widget::card(WidgetKind::Weather, 304., &s);
        let figure = |w: &Widget| w.glance().figure.clone();
        assert_eq!(figure(&card), "72°");
        // Every column of the row answers across its whole width.
        for i in 1..=6u8 {
            let spot = card.spots.iter().find(|s| s.action == Action::Hour(i));
            let (x, y, w, h) = spot.unwrap().at;
            for (px, py) in [(x + 0.5, y + 1.), (x + w - 0.5, y + h - 1.)] {
                assert_eq!(card.hit(px, py), Some(Action::Hour(i)))
            }
            assert!(x >= 8. && x + w <= 304. - 8. && w >= 40.)
        }
        let (x, y, ..) = card
            .spots
            .iter()
            .find(|s| s.action == Action::Hour(3))
            .unwrap()
            .at;
        assert!(card.point(Some((x + 4., y + 4.))));
        assert_eq!(figure(&card), "64°");
        let p = Palette::solid(0, 0);
        assert!(card.update(0.1, Motion::Full, p));
        // Fresh numbers under the pointer keep the hour it is on.
        card.renew(&s);
        assert_eq!(figure(&card), "64°");
        assert!(card.point(None));
        assert_eq!(figure(&card), "72°");
        // Reduced motion seats the change at once.
        assert!(!card.update(0., Motion::Reduced, p));
        // With the row switched off the card is shorter and holds now alone.
        let mut plain = tests::Set::new(InterfaceStyle::Dither);
        plain.prefs.weather_hours = false;
        let short = Widget::card(WidgetKind::Weather, 304., &plain.sources());
        assert_eq!(short.at.h + ROW, card.at.h);
        // Only the printed scene has a clock of its own.
        assert!(card.live().is_some() && card.part.lights().0);
        let optical = tests::Set::new(InterfaceStyle::Sable);
        let optical = Widget::card(WidgetKind::Weather, 304., &optical.sources());
        assert!(optical.live().is_none() && !optical.part.lights().0);
    }
}
