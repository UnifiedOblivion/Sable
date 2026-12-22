//! A single resting line. The clock and weather share the space between
//! activity icons. A countdown borrows this line until its deadline.
use super::*;

#[derive(Clone, PartialEq)]
pub struct Readout {
    pub time: String,
    pub date: String,
    /// The weather icon and the temperature. Each shows without the other.
    pub sky: Option<WeatherSky>,
    pub temp: String,
    /// The parts from left to right. An empty part takes no room.
    pub order: [NotchPart; 4],
    pub countdown: Option<Countdown>,
    /// Set the clock and the countdown in lit points.
    pub matrix: bool,
}
impl Default for Readout {
    fn default() -> Self {
        Self {
            time: String::new(),
            date: String::new(),
            sky: None,
            temp: String::new(),
            order: NotchPart::DEFAULTS,
            countdown: None,
            matrix: false,
        }
    }
}
/// One piece of the line between two hairlines. The icon and the
/// temperature make one piece while they stand side by side.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cell {
    Date,
    Clock,
    Sky,
    Temp,
    SkyTemp,
    TempSky,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Countdown {
    pub id: u64,
    pub seconds: u32,
    pub total: u32,
}
impl Countdown {
    fn wide(self) -> bool {
        self.total >= 3600
    }
    fn width(self) -> f32 {
        if self.wide() {
            124.
        } else {
            100.
        }
    }
    fn stop_x(self) -> f32 {
        250. + self.width() / 2. - 12.
    }
    fn draw(self, c: &Canvas, island: &Island) {
        let hot = island.heat(Control::StopTimer(self.id)).clamp(0., 1.);
        let amber = if c.is_pale() { 0x994307 } else { 0xffb448 };
        let x = 250. - self.width() / 2. + 10.;
        // A ring that empties clockwise from the top, with a point of light
        // where the time has got to. The figures beside it say the rest.
        let r = 7.6;
        c.circle(x, 12., r, r, amber, 0.2, 2.4);
        let share = (self.seconds as f32 / self.total.max(1) as f32).clamp(0., 1.);
        let mut arc = [Line(0., 0.); 36];
        let steps = (share * 36.).ceil().max(1.) as usize;
        for (i, part) in arc[..steps].iter_mut().enumerate() {
            let a = share * TAU * (i + 1) as f32 / steps as f32;
            *part = Line(x + r * a.sin(), 12. - r * a.cos())
        }
        c.stroke(x, 12. - r, &arc[..steps], amber, 1., 2.4);
        let a = share * TAU;
        let (hx, hy) = (x + r * a.sin(), 12. - r * a.cos());
        c.glow(hx, hy, 5., 5., amber, 0.55);
        c.dot(hx, hy, 1.9, if c.is_pale() { amber } else { 0xffe3b8 }, 1.);
        c.dot(x, 12., 1.7, amber, 0.85);
        let secs = self.seconds.min(86400);
        let mut digits = *b"00:00:00";
        for (i, n) in [(0, secs / 3600), (3, secs / 60 % 60), (6, secs % 60)] {
            digits[i] += (n / 10) as u8;
            digits[i + 1] += (n % 10) as u8
        }
        let text = std::str::from_utf8(&digits[if self.wide() { 0 } else { 3 }..]).unwrap();
        // Set on the room noughts take, so the figures keep their place as
        // they count.
        let noughts = if self.wide() { "00:00:00" } else { "00:00" };
        let middle = x + 11. + (self.width() - 47.) / 2.;
        let set = Figures::new(c, island.readout.matrix);
        set.draw(c, text, middle + set.width(c, noughts) / 2.);
        let stop = self.stop_x();
        c.fill(
            stop - 10.,
            2.,
            20.,
            20.,
            c.pill(20.),
            amber,
            0.14 + hot * 0.16,
        );
        c.ring(
            stop - 10.,
            2.,
            20.,
            20.,
            c.pill(20.),
            amber,
            0.20 + hot * 0.36,
            c.px,
        );
        let side = 8. + hot;
        c.fill(stop - side / 2., 12. - side / 2., side, side, 2., amber, 1.);
    }
}
/// The face of the clock and the countdown. A point is a whole number of
/// device pixels, so on a display at 100% the line is too low for points
/// that can be read and the interface face stands in.
#[derive(Clone, Copy)]
enum Figures {
    Text,
    Points,
}
impl Figures {
    const TALL: f32 = 10.;
    fn new(c: &Canvas, matrix: bool) -> Self {
        if matrix && c.matrix_height(Self::TALL) >= 9. {
            Self::Points
        } else {
            Self::Text
        }
    }
    fn width(self, c: &Canvas, text: &str) -> f32 {
        match self {
            Self::Text => c.measure(text, 13.5, 1),
            Self::Points => c.matrix_width(text, Self::TALL),
        }
    }
    /// `text`, ending at `right` in the middle of the line.
    fn draw(self, c: &Canvas, text: &str, right: f32) {
        match self {
            Self::Text => c.text_right(text, right - 80., 12., 80., 13.5, 1, WHITE),
            Self::Points => {
                let x = c.snap(right - self.width(c, text));
                let y = c.snap(12. - c.matrix_height(Self::TALL) / 2.);
                c.matrix_text(text, x, y, Self::TALL, WHITE, None)
            }
        }
    }
}
impl Readout {
    pub(super) fn stop(&self, x: f32) -> Option<Control> {
        let t = self.countdown?;
        ((x - t.stop_x()).abs() <= 13.).then_some(Control::StopTimer(t.id))
    }
    /// The pieces in order, each with its width, and how many there are.
    fn cells(&self) -> ([(Cell, f32); 4], usize) {
        // Room for the figures: the icon takes 20 and stands 3 away.
        let figures = if self.temp.len() > 5 { 46. } else { 34. };
        let mut cells = [(Cell::Date, 0.); 4];
        let mut n = 0usize;
        for part in self.order {
            let cell = match part {
                NotchPart::Date if !self.date.is_empty() => (Cell::Date, 42.),
                NotchPart::Clock if !self.time.is_empty() => {
                    (Cell::Clock, if self.time.contains(' ') { 61. } else { 39. })
                }
                NotchPart::Sky if self.sky.is_some() => (Cell::Sky, 20.),
                NotchPart::Temp if !self.temp.is_empty() => (Cell::Temp, figures),
                _ => continue,
            };
            match (n.checked_sub(1).map(|last| cells[last].0), cell.0) {
                (Some(Cell::Sky), Cell::Temp) => cells[n - 1] = (Cell::SkyTemp, 23. + figures),
                (Some(Cell::Temp), Cell::Sky) => cells[n - 1] = (Cell::TempSky, 23. + figures),
                _ if n < cells.len() => {
                    cells[n] = cell;
                    n += 1
                }
                _ => {}
            }
        }
        (cells, n)
    }
    /// Each piece with its left edge and width, 17 apart for the hairline.
    fn places(&self) -> ([(Cell, f32, f32); 4], usize) {
        let (cells, n) = self.cells();
        let mut x = 250. - self.width() / 2.;
        let mut places = [(Cell::Date, 0., 0.); 4];
        for (place, (cell, w)) in places.iter_mut().zip(&cells[..n]) {
            *place = (*cell, x, *w);
            x += w + 17.
        }
        (places, n)
    }
    pub(super) fn width(&self) -> f32 {
        if let Some(timer) = self.countdown {
            return timer.width();
        }
        let (cells, n) = self.cells();
        cells[..n].iter().map(|c| c.1).sum::<f32>() + n.saturating_sub(1) as f32 * 17.
    }
    pub(super) fn draw(&self, c: &Canvas, i: &Island) {
        if let Some(t) = self.countdown {
            return t.draw(c, i);
        }
        let (places, n) = self.places();
        let set = Figures::new(c, self.matrix);
        let sky = |x: f32| {
            if let Some(sky) = self.sky {
                c.weather_mark(
                    sky,
                    x,
                    2.,
                    20.,
                    if i.micro { i.peek_alpha.x } else { 0. },
                    i.breath,
                    i.dither,
                )
            }
        };
        for (at, &(cell, x, w)) in places[..n].iter().enumerate() {
            if at > 0 {
                c.fill(c.snap(x - 8.5), 6.5, c.px, 11., 0., WHITE, 0.22)
            }
            match cell {
                Cell::Date => c.text_center(&self.date, x - 2., 12., w + 4., 11.5, 1, LIGHT),
                Cell::Clock => {
                    if let Some((digits, ap)) = self.time.split_once(' ') {
                        // The figures and their half of the day stand in the
                        // middle of the cell together. The room is measured
                        // on noughts, so no minute moves them.
                        let noughts = if digits.len() > 4 { "00:00" } else { "0:00" };
                        let wide = set.width(c, noughts);
                        let left = x + (w - wide - 3. - c.measure(ap, 10., 1)) / 2.;
                        set.draw(c, digits, left + wide);
                        c.text(ap, left + wide + 3., 12.8, 20., 10., 1, LIGHT)
                    } else {
                        let wide = set.width(c, &self.time);
                        set.draw(c, &self.time, x + (w + wide) / 2.)
                    }
                }
                Cell::Sky => sky(x),
                Cell::Temp => c.text_center(&self.temp, x - 2., 12., w + 4., 12.5, 1, WHITE),
                Cell::SkyTemp => {
                    sky(x);
                    c.text(&self.temp, x + 23., 12., w - 19., 12.5, 1, WHITE)
                }
                // The same piece turned round: the figures end 3 short of
                // the icon.
                Cell::TempSky => {
                    c.text_right(&self.temp, x - 4., 12., w - 19., 12.5, 1, WHITE);
                    sky(x + w - 20.)
                }
            }
        }
    }
}

/// The line as it was laid out when its order was fixed: date, clock,
/// then the icon with its temperature. Each piece's left edge and width.
#[cfg(test)]
fn fixed_line(date: &str, time: &str, weather: Option<&str>) -> Vec<(f32, f32)> {
    let sizes = [
        if date.is_empty() { 0. } else { 42. },
        if time.is_empty() {
            0.
        } else if time.contains(' ') {
            61.
        } else {
            39.
        },
        match weather {
            None => 0.,
            Some("") => 20.,
            Some(t) if t.len() > 5 => 69.,
            Some(_) => 57.,
        },
    ];
    let count = sizes.iter().filter(|w| **w > 0.).count();
    let width = sizes.iter().sum::<f32>() + count.saturating_sub(1) as f32 * 17.;
    let mut x = 250. - width / 2.;
    let mut out = Vec::new();
    for w in sizes.into_iter().filter(|w| *w > 0.) {
        if !out.is_empty() {
            x += 17.
        }
        out.push((x, w));
        x += w
    }
    out
}

#[test]
fn the_usual_order_stands_exactly_where_it_did() {
    for date in ["", "Wed 23"] {
        for time in ["", "20:39", "11:59 PM"] {
            for weather in [None, Some(""), Some("5°C"), Some("72°F"), Some("-100°F")] {
                let line = Readout {
                    time: time.into(),
                    date: date.into(),
                    sky: weather.map(|_| WeatherSky::Rain),
                    temp: weather.unwrap_or_default().into(),
                    ..Default::default()
                };
                let (places, n) = line.places();
                let now: Vec<_> = places[..n].iter().map(|p| (p.1, p.2)).collect();
                let then = fixed_line(date, time, weather);
                assert_eq!(now, then, "{date:?} {time:?} {weather:?}");
                assert_eq!(
                    line.width(),
                    then.last().map_or(0., |l| l.0 + l.1) - then.first().map_or(0., |f| f.0)
                );
                let kinds: Vec<_> = places[..n].iter().map(|p| p.0).collect();
                let mut want = Vec::new();
                if !date.is_empty() {
                    want.push(Cell::Date)
                }
                if !time.is_empty() {
                    want.push(Cell::Clock)
                }
                match weather {
                    Some("") => want.push(Cell::Sky),
                    Some(_) => want.push(Cell::SkyTemp),
                    None => {}
                }
                assert_eq!(kinds, want);
            }
        }
    }
}

#[test]
fn parts_stand_in_any_order_and_the_weather_joins_side_by_side() {
    use NotchPart::*;
    let line = |order, sky: bool, temp: &str| Readout {
        time: "9:41".into(),
        date: "Wed 23".into(),
        sky: sky.then_some(WeatherSky::ClearDay),
        temp: temp.into(),
        order,
        ..Default::default()
    };
    let kinds = |r: &Readout| {
        let (cells, n) = r.cells();
        cells[..n].to_vec()
    };
    // The temperature alone, and first.
    let alone = line([Temp, Clock, Date, Sky], false, "72°F");
    assert_eq!(
        kinds(&alone),
        [(Cell::Temp, 34.), (Cell::Clock, 39.), (Cell::Date, 42.)]
    );
    assert_eq!(alone.width(), 34. + 39. + 42. + 2. * 17.);
    // Side by side they are one piece either way round, as wide as ever.
    let joined = line([Clock, Sky, Temp, Date], true, "72°F");
    let turned = line([Clock, Temp, Sky, Date], true, "72°F");
    assert_eq!(kinds(&joined)[1], (Cell::SkyTemp, 57.));
    assert_eq!(kinds(&turned)[1], (Cell::TempSky, 57.));
    assert_eq!(joined.width(), turned.width());
    // A hidden part between them does not keep them apart.
    let mut close = line([Sky, Clock, Temp, Date], true, "-100°F");
    close.time.clear();
    assert_eq!(kinds(&close), [(Cell::SkyTemp, 69.), (Cell::Date, 42.)]);
    // Apart, each is its own piece with a hairline between.
    let apart = line([Sky, Clock, Temp, Date], true, "-100°F");
    assert_eq!(
        kinds(&apart),
        [
            (Cell::Sky, 20.),
            (Cell::Clock, 39.),
            (Cell::Temp, 46.),
            (Cell::Date, 42.)
        ]
    );
    // Pieces never overlap and the line stays centred on the Notch.
    for r in [&alone, &joined, &turned, &close, &apart] {
        let (places, n) = r.places();
        for pair in places[..n].windows(2) {
            assert_eq!(pair[0].1 + pair[0].2 + 17., pair[1].1);
        }
        let (first, last) = (places[0], places[n - 1]);
        assert_eq!(first.1 + (last.1 + last.2 - first.1) / 2., 250.);
    }
}

#[test]
fn readout_fits_narrow_notches_and_only_exposes_stop_at_rest() {
    for style in [
        NotchStyle::MinimalHairline,
        NotchStyle::FloatingPill,
        NotchStyle::HardwareNotch,
    ] {
        let mut island = Island {
            style,
            rest_width: 92.,
            ..Default::default()
        };
        island.readout = Readout {
            time: "11:59 PM".into(),
            date: "Wed 23".into(),
            sky: Some(WeatherSky::Snow),
            temp: "-100°F".into(),
            ..Default::default()
        };
        island.update(1., true);
        assert!(island.size.0.x >= island.readout.width() + 30.);
        let timer = Countdown {
            id: 789,
            seconds: 3599,
            total: 3600,
        };
        island.readout.countdown = Some(timer);
        island.update(1., true);
        assert_eq!(island.control(250., 15.), Some(Control::Expand));
        assert_eq!(
            island.control(timer.stop_x(), 15.),
            Some(Control::StopTimer(789))
        );
        island.state = State::Expanded;
        island.update(1., true);
        assert_ne!(
            island.control(timer.stop_x(), 15.),
            Some(Control::StopTimer(789))
        );
        island.state = State::Rest;
        island.readout = Readout::default();
        island.update(1., true);
        assert!(island.size.0.x <= 92.);
    }
}
