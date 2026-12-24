//! One short-lived WinHTTP worker. Only the interactive shell arms it.
//! Keep SI values, formatting them only when preferences or conditions change.
//! What a reading looks like is in `widgets::weather_face`.
use super::*;
use serde_json::Value;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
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
    pub feels: f32,
    pub wind: f32,
    pub humidity: u8,
    pub visibility: Option<f32>,
    /// The chance of rain or snow in this hour.
    pub rain: Option<u8>,
    /// The most and the least of the day. Older replies hold neither.
    pub range: Option<(f32, f32)>,
    pub observed: Option<SYSTEMTIME>,
    /// The steps ahead, nearest first. As many as the reply holds.
    pub hours: Vec<Hour>,
}
/// One hour ahead. Only what a step is drawn with is required of a reply.
#[derive(Clone, Debug, PartialEq)]
pub struct Hour {
    pub hour: u16,
    pub sky: WeatherSky,
    pub c: f32,
    pub feels: Option<f32>,
    pub wind: Option<f32>,
    pub humidity: Option<u8>,
    pub visibility: Option<f32>,
    pub rain: Option<u8>,
}
/// How many steps a widget holds, and the hours between them.
const STEPS: usize = 6;
const STRIDE: usize = 3;
/// The provider returns a civil time in the requested city's time zone.
/// Validate the fields and obtain the weekday without converting zones.
pub fn observation(time: &str) -> Option<SYSTEMTIME> {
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
impl WeatherReading {
    /// What the reading says in words, for the Settings page.
    pub fn details(&self, p: &Preferences) -> Vec<(&'static str, String)> {
        let temp = |v| format_temp(v, p.temperature_unit);
        let sys = p.measurement_system;
        vec![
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
pub(crate) fn get(host: &str, path: &str, cancel: &AtomicBool) -> Option<Value> {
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
        // A reply can be JSON and not an object.
        (result.get_mut("results")?.get_mut(0)?.take(), "name")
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
    job: live::Worker<Option<WeatherReading>>,
}
#[derive(Default)]
pub struct Weather {
    location: String,
    last: Option<f64>,
    pending: Option<Pending>,
    pub reading: Option<WeatherReading>,
}
/// Whether anything on screen shows the weather: the Dock, the Notch, or a
/// widget on the desktop or in the Hub.
fn wanted(p: &Preferences) -> bool {
    let kind = WidgetKind::Weather;
    p.show_weather
        || p.notch_weather != NotchWeather::Off
        || p.hub_widgets.contains(&kind)
        || (!p.desk_widgets_hidden && p.desk_widgets.iter().any(|w| w.kind == kind))
}
/// Seconds between readings, and until another try after one that failed: a
/// PC that has just signed in is often not online yet.
const EVERY: f64 = 1800.;
const RETRY: f64 = 120.;
impl Weather {
    fn due(&self, t: f64, manual: bool) -> bool {
        self.pending.is_none()
            && self
                .last
                .is_none_or(|last| t - last >= if manual { 10. } else { EVERY })
    }
    /// A request has come back, with a reading or without.
    fn take(&mut self, reading: Option<WeatherReading>, t: f64) {
        match reading {
            Some(_) => self.reading = reading,
            None => self.last = Some(t - EVERY + RETRY),
        }
    }
    /// A reading is on its way.
    pub fn fetching(&self) -> bool {
        self.pending.is_some()
    }
    fn refresh(&mut self, live: bool, p: &Preferences, manual: bool) {
        let changed = self.location != p.weather_location;
        let enabled = wanted(p);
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
        self.last = Some(t);
        if let Ok(job) =
            live::Worker::start(native::WEATHER_READY, move || fetch(&location, &token))
        {
            self.pending = Some(Pending { cancel, job })
        }
    }
}
/// What the resting Notch says of the day, as Settings has it.
pub fn readout(
    p: &Preferences,
    reading: Option<&WeatherReading>,
    time: String,
    date: String,
) -> island::Readout {
    island::Readout {
        time: if p.notch_clock { time } else { String::new() },
        date: if p.notch_date { date } else { String::new() },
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
impl App {
    // Changing units only reformats the cached reading, even between the
    // cache expiring and the next minute tick.
    pub fn configure_weather(&mut self) {
        if !wanted(&self.bar.prefs)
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
        let date = if self.bar.writable {
            native::short_date()
        } else {
            "Mon 14".into()
        };
        let reading = self.weather.reading.as_ref();
        readout(&self.bar.prefs, reading, self.clock.clone(), date)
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
                && matches!(
                    dock::instrument_of(&id),
                    Some(WidgetKind::Weather | WidgetKind::Clock)
                )
                && s < self.screens.len()
            {
                let _ = self.show_card(s, &id);
            }
        }
        self.desk.stale(WidgetKind::Weather)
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
        let reading = pending.job.join().flatten();
        if !pending.cancel.load(Ordering::Acquire) {
            self.weather.take(reading, now())
        }
        self.configure_weather();
        self.ui.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The last request was taken without its message. That comes while the
    /// next one waits for the network, and the shell does not wait with it.
    #[test]
    fn a_late_message_waits_for_no_request() {
        let _com = events::Apartment::enter();
        let mut app = App::new(false).unwrap();
        let job = items::spawn(WM_NULL, || {
            std::thread::sleep(Duration::from_secs(2));
            None
        });
        let cancel = Default::default();
        app.weather.pending = Some(Pending { cancel, job });
        let took = events::hand_over(&mut app, &[native::WEATHER_READY]);
        assert!(took < 1. && app.weather.fetching(), "{took}");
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
        // A reply from before the hours were asked for is still a reading.
        assert!(r.hours.is_empty() && r.range.is_none() && r.rain.is_none());
        assert_eq!(r.sky, PartlyCloudyNight);
        let values = |p: &Preferences| r.details(p).into_iter().map(|l| l.1).collect::<Vec<_>>();
        let mut p = Preferences::default();
        assert_eq!(values(&p), ["72°F", "74°F", "6 mph", "48%", "10 mi"]);
        p.measurement_system = MeasurementSystem::Metric;
        p.temperature_unit = TemperatureUnit::Celsius;
        assert_eq!(values(&p), ["22°C", "23°C", "10 km/h", "48%", "16 km"]);
        assert!(observation("2026-02-30T21:00").is_none());
        assert_eq!(observation("2026-12-14T20:30").unwrap().wDayOfWeek, 1)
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
        // A widget on the desktop asks for the weather on its own, and
        // stops asking when the widgets are put away.
        p.desk_widgets.push(DeskWidget {
            kind: WidgetKind::Weather,
            ..Default::default()
        });
        w.refresh(false, &p, true);
        assert!(w.reading.is_some());
        p.desk_widgets_hidden = true;
        w.refresh(false, &p, true);
        assert!(w.reading.is_none());
        w.last = Some(10.);
        assert!(!w.due(1809., false) && w.due(1810., false));
        assert!(!w.due(19., true) && w.due(20., true));
        // Offline, the last reading stays and the next try is soon.
        w.take(Some(WeatherReading::sample()), 5000.);
        w.last = Some(5000.);
        w.take(None, 5010.);
        assert!(w.reading.is_some());
        assert!(!w.due(5129., false) && w.due(5130., false));
        w.last = Some(5000.);
        w.take(Some(WeatherReading::sample()), 5010.);
        assert!(!w.due(6799., false) && w.due(6800., false));
    }
}
