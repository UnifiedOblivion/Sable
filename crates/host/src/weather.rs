//! One short-lived WinHTTP worker. Only the interactive shell arms it.
//! Keep SI values, formatting them only when preferences or conditions change.
use super::*;
use menu::{Card, Line};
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
    observed: Option<SYSTEMTIME>,
}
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
fn condition(sky: WeatherSky) -> &'static str {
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
            observed: None,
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
        let visibility = (|| {
            let hour = current["time"].as_str()?.get(..13)?;
            let hourly = &data["hourly"];
            let i = hourly["time"]
                .as_array()?
                .iter()
                .position(|t| t.as_str().is_some_and(|v| v.starts_with(hour)))?;
            hourly["visibility"][i].as_f64().map(|m| m as f32 / 1000.)
        })();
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
            visibility,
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
        card.weather = Some(Face {
            sky: r.sky,
            stamp,
            accent: p.accent_on(SurfaceId::Popups),
            dither: p.dither(),
            texture: p.dither_accent,
            motion: p.icon_micro_animations,
        });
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

pub const HEIGHT: f32 = 240.;

pub struct Face {
    sky: WeatherSky,
    stamp: String,
    accent: u32,
    dither: f32,
    texture: DitherAccent,
    motion: bool,
}

impl Face {
    pub fn draw(&self, c: &Canvas, card: &Card, skin: Palette) {
        use WeatherSky::*;
        let light = match self.sky {
            ClearDay | PartlyCloudy => 0xffad37,
            ClearNight | PartlyCloudyNight | Storm => 0x9691ff,
            Rain => 0x49b4ff,
            Snow | Cloudy | Fog => 0x9dcbea,
        };
        let quiet = skin.contrast || skin.focus;
        let dither = if quiet { 0. } else { self.dither };
        let ink = skin.secondary_ink();
        let tint = if skin.contrast { WHITE } else { self.accent };
        let t = if self.motion {
            card.reveal.x.clamp(0., 1.)
        } else {
            0.
        };
        // The glow and the sun rise together during the existing card fade.
        // The finished card has no animation clock of its own.
        if !quiet {
            c.radial(
                0.,
                0.,
                menu::WIDTH,
                HEIGHT,
                18.,
                (237., 26.),
                (197., 127.),
                &[(0., light, 0.28), (0.54, light, 0.1), (1., light, 0.)],
                1.,
            );
            match self.texture {
                DitherAccent::Fade => c.dither_fade(135., 87., 156., 19., tint, dither * 0.75),
                DitherAccent::Dots => c.halftone(135., 80., 156., 26., tint, dither),
                DitherAccent::Off => {}
            }
        }
        let rise = if self.motion { 6. * (1. - t) } else { 0. };
        c.weather_mark(self.sky, 201., 16. + rise, 74., t, 0., dither);
        let temp = card.lines.first().map_or("—", |line| line.value.as_str());
        c.text(&card.title, 19., 21., 171., 14., 1, WHITE);
        c.text(temp, 17., 55., 176., 36., 1, WHITE);
        c.text(condition(self.sky), 19., 87., 166., 13., 1, ink);
        for (i, metric) in card.lines.iter().skip(1).take(4).enumerate() {
            let x = if i % 2 == 0 { 19. } else { 163. };
            let y = 124. + (i / 2) as f32 * 48.;
            c.local(x, y + 1., 1., || metric_mark(c, i, tint));
            c.text(&metric.label, x + 28., y, 96., 11.5, 1, ink);
            c.text(&metric.value, x + 28., y + 19., 96., 15., 1, WHITE);
        }
        c.text(&self.stamp, 19., HEIGHT - 19., 183., 11., 1, ink);
        c.text_right("Open-Meteo", 204., HEIGHT - 19., 81., 10.5, 1, ink);
    }
}

/// A thermometer, two currents, a droplet and an eye. The order matches
/// WeatherReading::details after the headline temperature.
fn metric_mark(c: &Canvas, i: usize, n: u32) {
    use render::Path::{Curve, Line};
    let stroke = |x, y, path: &[render::Path]| c.stroke(x, y, path, n, 1., 1.55);
    match i {
        0 => {
            stroke(
                6.,
                11.,
                &[
                    Line(6., 4.),
                    Curve(6., 0., 12., 0., 12., 4.),
                    Line(12., 11.),
                    Curve(17., 16., 11., 22., 6.5, 18.5),
                    Curve(4., 16.5, 4., 13., 6., 11.),
                ],
            );
            c.line(9., 7., 9., 15., 1.5, n, 1.);
            c.dot(9., 15., 2., n, 1.);
        }
        1 => {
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
            c.line(4., 4., 9., 4., 1.5, n, 1.);
        }
        2 => {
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
            c.circle(9.5, 10., 2.7, 2.7, n, 1., 1.5);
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
         &hourly=visibility&forecast_days=1&timezone=auto"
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
        if let Some((s, id)) = self.items.over.clone() {
            if self.card.is_some()
                && matches!(id.as_str(), dock::UTILITY | items::CLOCK)
                && s < self.screens.len()
            {
                let _ = self.show_card(s, &id);
            }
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
        let (r, _) = headless(16, 16).unwrap();
        let old = menu::SKIN.get();
        let image = r
            .snapshot(1008., 3. * 354., 1., |c| {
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
                    assert_eq!(face.height(), HEIGHT);
                    face.x = 16.;
                    face.y = 16.;
                    face.reveal = Spring::new(1.);
                    c.local(col as f32 * 336., (i / 3) as f32 * 354., 1., || {
                        c.fill(
                            0.,
                            0.,
                            336.,
                            354.,
                            0.,
                            if pale { 0xd0d9ed } else { 0x20232c },
                            1.,
                        );
                        face.draw(c, VIOLET);
                        c.panel(16., 278., menu::WIDTH, 60., 16., skin);
                        c.inked(pale, || {
                            for (j, mark) in WeatherSky::ALL.iter().copied().enumerate() {
                                c.weather_mark(
                                    mark,
                                    26. + 32. * j as f32,
                                    297.,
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
        let face = us.weather.unwrap();
        assert_eq!(face.sky, PartlyCloudyNight);
        assert_eq!(condition(face.sky), "Partly cloudy");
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
