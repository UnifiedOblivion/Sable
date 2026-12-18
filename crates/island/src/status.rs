//! A single resting line. The clock and weather share the space between
//! activity icons. A countdown borrows this line until its deadline.
use super::*;

#[derive(Default, Clone, PartialEq)]
pub struct Readout {
    pub time: String,
    pub date: String,
    pub weather: Option<(WeatherSky, String)>,
    pub countdown: Option<Countdown>,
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
        let r = 7.2;
        c.circle(x, 12., r, r, amber, 0.23, 2.);
        let share = (self.seconds as f32 / self.total.max(1) as f32).clamp(0., 1.);
        let mut arc = [Line(0., 0.); 36];
        let steps = (share * 36.).ceil().max(1.) as usize;
        let mut last = (x, 12. - r);
        for (i, part) in arc[..steps].iter_mut().enumerate() {
            let a = share * TAU * (i + 1) as f32 / steps as f32;
            last = (x + r * a.sin(), 12. - r * a.cos());
            *part = Line(last.0, last.1)
        }
        c.stroke(x, 12. - r, &arc[..steps], amber, 1., 2.);
        c.dot(last.0, last.1, 1., amber, 1.);
        let secs = self.seconds.min(86400);
        let mut digits = *b"00:00:00";
        for (i, n) in [(0, secs / 3600), (3, secs / 60 % 60), (6, secs % 60)] {
            digits[i] += (n / 10) as u8;
            digits[i + 1] += (n % 10) as u8
        }
        let text = std::str::from_utf8(&digits[if self.wide() { 0 } else { 3 }..]).unwrap();
        c.text_center(text, x + 11., 12., self.width() - 47., 13.5, 1, WHITE);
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
impl Readout {
    pub(super) fn stop(&self, x: f32) -> Option<Control> {
        let t = self.countdown?;
        ((x - t.stop_x()).abs() <= 13.).then_some(Control::StopTimer(t.id))
    }
    fn cells(&self) -> [f32; 3] {
        [
            if self.date.is_empty() { 0. } else { 42. },
            if self.time.is_empty() {
                0.
            } else if self.time.contains(' ') {
                61.
            } else {
                39.
            },
            match &self.weather {
                None => 0.,
                Some((_, t)) if t.is_empty() => 20.,
                Some((_, t)) => {
                    if t.len() > 5 {
                        69.
                    } else {
                        57.
                    }
                }
            },
        ]
    }
    pub(super) fn width(&self) -> f32 {
        if let Some(timer) = self.countdown {
            return timer.width();
        }
        let sizes = self.cells();
        let count = sizes.iter().filter(|w| **w > 0.).count();
        sizes.iter().sum::<f32>() + count.saturating_sub(1) as f32 * 17.
    }
    pub(super) fn draw(&self, c: &Canvas, i: &Island) {
        if let Some(t) = self.countdown {
            return t.draw(c, i);
        }
        let mut x = 250. - self.width() / 2.;
        let mut first = true;
        for (cell, w) in self.cells().into_iter().enumerate() {
            if w == 0. {
                continue;
            }
            if !first {
                c.fill(c.snap(x + 8.5), 6.5, c.px, 11., 0., WHITE, 0.22);
                x += 17.;
            }
            match cell {
                0 => c.text_center(&self.date, x - 2., 12., w + 4., 11.5, 1, LIGHT),
                1 => {
                    if let Some((digits, ap)) = self.time.split_once(' ') {
                        c.text_right(digits, x - 2., 12., 42., 13.5, 1, WHITE);
                        c.text(ap, x + 43., 12.8, 20., 10., 1, LIGHT)
                    } else {
                        c.text_center(&self.time, x - 2., 12., w + 4., 13.5, 1, WHITE)
                    }
                }
                _ => {
                    if let Some((sky, temp)) = &self.weather {
                        c.weather(*sky, x, 2., 20., i.peek_alpha.x, i.breath);
                        if !temp.is_empty() {
                            c.text(temp, x + 23., 12., w - 19., 12.5, 1, WHITE)
                        }
                    }
                }
            }
            x += w;
            first = false;
        }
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
            weather: Some((WeatherSky::Snow, "-100°F".into())),
            countdown: None,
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
