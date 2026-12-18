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
}
fn sky(code: u64, day: bool) -> WeatherSky {
    use WeatherSky::*;
    match code {
        0 if day => ClearDay,
        0 => ClearNight,
        1 | 2 => PartlyCloudy,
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
        PartlyCloudy => "Partly cloudy",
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
        card.weather = Some((r.sky, condition(r.sky), date));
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
            weather: self
                .weather
                .reading
                .as_ref()
                .and_then(|r| match p.notch_weather {
                    NotchWeather::Off => None,
                    NotchWeather::Symbol => Some((r.sky, String::new())),
                    NotchWeather::Temperature => {
                        Some((r.sky, format_temp(r.c, p.temperature_unit)))
                    }
                }),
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
        let data = serde_json::json!({"current":{"time":"2026-12-14T20:30","temperature_2m":22,"apparent_temperature":23.3,"wind_speed_10m":10,"relative_humidity_2m":48,"weather_code":2,"is_day":0},"hourly":{"time":["2026-12-14T00:00","2026-12-14T20:00"],"visibility":[500,16000]}});
        let r = WeatherReading::parse("New York".into(), &data).unwrap();
        assert_eq!(r.visibility, Some(16.));
        assert!(WeatherReading::parse(String::new(), &Value::Null).is_none());
        assert_eq!(encoded("São &"), "S%C3%A3o%20%26");
        let mut p = Preferences::default();
        let us = card(Some(&r), &p, "Mon, Dec 14".into(), 0);
        assert_eq!(
            us.weather,
            Some((PartlyCloudy, "Partly cloudy", "Mon, Dec 14".into()))
        );
        assert_eq!(
            us.lines
                .iter()
                .map(|l| l.value.as_str())
                .collect::<Vec<_>>(),
            ["72°F", "74°F", "6 mph", "48%", "10 mi"]
        );
        p.measurement_system = MeasurementSystem::Metric;
        p.temperature_unit = TemperatureUnit::Celsius;
        let metric = card(Some(&r), &p, "Mon, 14 Dec".into(), 0);
        assert_eq!(
            metric.weather,
            Some((PartlyCloudy, "Partly cloudy", "Mon, 14 Dec".into()))
        );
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
