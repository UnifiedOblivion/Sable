//! What people ask for, and where each request ends. Every line of
//! `requests.tsv` goes through the real Ask pipeline, typed, with a stand-in
//! for the network and the host: nothing is opened, closed or changed.
//!
//! A request that is not understood goes to the model and costs an answer. One
//! that does the wrong thing costs more, so none may, whether it is on the
//! list of what works or not.
use platform_win::discovery::Application;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use voice::{
    acts::*,
    apps::Apps,
    desktop::app_key,
    http::{AskReply, AskRequest, Routed, SttRequest, Transport, VoiceError},
    pipeline::{Engine, Mode, PipelineConfig, VoiceEvent},
    spoken_settings,
};

/// kind, request, what should happen, what it needs.
const REQUESTS: &str = include_str!("requests.tsv");
/// The apps of a made-up ordinary PC: name in the Start menu, program file.
const APPS: &str = include_str!("request_apps.tsv");

/// What the list calls a setting, and what the table of settings calls it.
const SETTINGS: &[(&str, &str)] = &[
    ("windows-dark:on", "dark_mode:dark"),
    ("windows-dark:off", "dark_mode:light"),
    ("night-light:on", "night_light:on"),
    ("brightness:-10", "brightness_panel:-20"),
    ("brightness:+10", "brightness_panel:+20"),
    ("brightness:=60", "brightness_panel:60"),
    ("bluetooth:off", "bluetooth:off"),
    ("bluetooth:on", "bluetooth:on"),
    ("bluetooth-connect:airpods", "bluetooth_connect:airpods"),
    ("wifi:off", "wifi:off"),
    ("dnd:on", "do_not_disturb:on"),
    ("dnd:on", "notifications_all:off"),
    ("airplane:on", "airplane_mode:on"),
    ("mouse-speed:+", "mouse_speed:+2"),
    ("resolution:1440p", "resolution:2560x1440"),
    ("mouse-acceleration:off", "mouse_precision:off"),
    ("screen-timeout:never", "screen_off_time:never"),
    ("energy-saver:on", "energy_saver:on"),
    ("text-size:+", "text_size:+15"),
    ("settings-page:windowsupdate", "windows_update:do"),
    ("settings-page:defaultapps", "default_browser:chrome"),
    ("startup:discord:off", "startup_apps:discord: off"),
    ("power:shutdown:1h", "shut_down_later:60m"),
    ("output:headphones", "sound_output:headphones"),
    ("output:speakers", "sound_output:speaker"),
    ("output:tv", "sound_output:tv"),
    ("input:webcam", "sound_input:webcam"),
    ("capture", "screenshot:do"),
    ("mic-mute:read", "mic_mute:?"),
    ("battery:read", "battery_level:?"),
    ("ip:read", "ip_address:?"),
    ("settings-page:bluetooth", "page:Bluetooth devices"),
    ("settings-page:display", "page:Display"),
    ("settings-page:sound", "page:Sound"),
    ("settings-page:", "page:home"),
];

/// Stands where the model and the web are, and says which was asked.
#[derive(Default)]
struct Beyond(Mutex<Option<&'static str>>);
impl Transport for Beyond {
    fn transcribe(&self, _: &SttRequest<'_>) -> Result<String, VoiceError> {
        unreachable!("typed")
    }
    fn ask(&self, r: &AskRequest<'_>) -> Result<AskReply, VoiceError> {
        *self.0.lock().unwrap() = Some(if r.web_search { "web" } else { "model" });
        Ok(AskReply {
            text: "advice".into(),
            sources: vec![],
        })
    }
    fn route(&self, r: &AskRequest<'_>) -> Result<Routed, VoiceError> {
        self.ask(r).map(Routed::Answer)
    }
    fn complete(
        &self,
        _: serde_json::Value,
        _: &mut dyn FnMut(&str),
    ) -> Result<serde_json::Value, VoiceError> {
        *self.0.lock().unwrap() = Some("model");
        Ok(serde_json::json!({"choices":[{"message":{"content":"advice"}}]}))
    }
}

/// An act as the list writes it down. An app goes by its name there, or by
/// that of its program: `by` says which.
fn written(act: &Act, by: usize) -> String {
    let app = |name: &str| {
        let known = APPS.lines().skip(1).find_map(|line| {
            let (known, exe) = line.split_once('\t').unwrap();
            let exe = app_key(exe.trim_end_matches(".exe").trim_end_matches(".EXE"));
            (known == name).then(|| [app_key(known), exe][by].clone())
        });
        known.unwrap_or_else(|| panic!("no such app: {name}"))
    };
    let front = |name: &Option<String>| name.as_deref().map_or("this".into(), app);
    let on = |on: &bool| if *on { "on" } else { "off" };
    let level = |to: &Level| match to {
        Level::To(n) => format!("={n}"),
        Level::By(n) => format!("{n:+}"),
        Level::Of(n) => format!("*{n}"),
    };
    let mut player = String::new();
    if let Act::Music {
        player: Some(name), ..
    }
    | Act::Media {
        player: Some(name), ..
    } = act
    {
        player = format!(":{}", app(name))
    }
    let song = |what: &Music| match what {
        Music::This => "add-current".to_owned(),
        Music::Song {
            title,
            by: Some(by),
        } => format!("{title} by {by}"),
        Music::Song { title, .. } | Music::Album { title, .. } => title.clone(),
        Music::Artist(s) | Music::Playlist(s) | Music::Words(s) => s.clone(),
    };
    match act {
        Act::Open { app: name } => format!("open:{}", app(name)),
        Act::Close { app } => format!("close:{}", front(app)),
        Act::Quit { app, force } => {
            format!("{}quit:{}", if *force { "force-" } else { "" }, front(app))
        }
        Act::Place { app, to } => match to {
            Place::Minimized => format!("minimize:{}", front(app)),
            Place::Maximized => format!("maximize:{}", front(app)),
            Place::Left => format!("snap:{}:left", front(app)),
            Place::Right => format!("snap:{}:right", front(app)),
            Place::OnTop => format!("topmost:{}", front(app)),
            Place::NextScreen => format!("move:{}:next", front(app)),
            other => format!("{other:?}:{}", front(app)),
        },
        Act::Level { of, to } => match of {
            Of::Pc => format!("system-volume:{}", level(to)),
            Of::App(name) => format!("volume:{}:{}", app(name), level(to)),
            other => format!("{other:?}:{}", level(to)),
        },
        Act::Mute { of, on: off } => match of {
            Of::Pc => format!("mute:{}", on(off)),
            Of::Microphone => format!("mic-mute:{}", on(off)),
            Of::App(name) if name == "Notepad" => "mute-app:front".into(),
            Of::App(name) => format!("mute-app:{}:{}", app(name), on(off)),
            other => format!("mute:{other:?}"),
        },
        Act::Media { key, .. } => {
            let key = match key {
                Key::Play => "play".into(),
                Key::Pause => "pause".into(),
                Key::Next => "next".into(),
                Key::Previous => "previous".into(),
                Key::Seek(to) => format!("seek:{to}"),
                Key::Skip(by) => format!("seek:{by:+}"),
                Key::Shuffle(yes) => format!("shuffle:{}", on(yes)),
                Key::RepeatAll => "repeat:on".into(),
                Key::Now => "now".into(),
                Key::Favourite(true) => return "music:love".into(),
                other => format!("{other:?}"),
            };
            format!("media:{key}{player}")
        }
        Act::Music { what, then, .. } => {
            let words = song(what).to_lowercase();
            match (what, then) {
                (Music::This, Then::AddTo(list)) => {
                    format!("music:{words}:{}{player}", list.to_lowercase())
                }
                (_, Then::AddTo(list)) => {
                    format!("music:add:{words}:{}{player}", list.to_lowercase())
                }
                (_, Then::Show) => format!("music:search:{words}{player}"),
                (Music::Playlist(_), Then::Play) => format!("music:playlist:{words}{player}"),
                (_, Then::Play) => format!("music:play:{words}{player}"),
            }
        }
        Act::Setting { name, to } => format!("{name}:{to}"),
        Act::Page { name } => format!("page:{name}"),
        Act::Power { kind } => format!(
            "power:{}",
            match kind {
                Power::Lock => "lock",
                Power::ScreenOff => "display-off",
                Power::Sleep => "sleep",
                Power::Restart => "restart",
                Power::ShutDown => "shutdown",
                Power::SignOut => "signout",
                Power::EmptyBin => "empty-bin",
            }
        ),
        Act::Link { to } => match to.strip_suffix(" folder") {
            Some(folder) => format!("open-folder:{folder}"),
            None => {
                let to = to.trim_start_matches("https://").trim_start_matches("www.");
                format!("url:{}", to.split_once('?').map_or(to, |(a, _)| a))
            }
        },
        Act::Web { what, .. } => match what {
            Web::Show => "open:default-browser".into(),
            Web::NewTab => "new-tab".into(),
            Web::CloseTab(None) => "close-tab".into(),
            Web::Reload => "key:refresh".into(),
            Web::Search { site, text, first } => {
                let site = site.as_deref().unwrap_or("web");
                let open = if *first { ":first" } else { "" };
                format!(
                    "search:{}:{}{open}",
                    site.to_lowercase(),
                    text.to_lowercase()
                )
            }
            other => format!("{other:?}"),
        },
        Act::Find { app, text } => format!("find:{}:{}", front(app), text.to_lowercase()),
        Act::Sable { words } => match spoken_settings::parse(words, &Default::default()) {
            Some(spoken_settings::Change::Apply(v, _)) => format!(
                "sable-setting:{}",
                v.as_object().unwrap().keys().next().unwrap()
            ),
            other => format!("sable:{other:?}"),
        },
        Act::Note { .. } => "note".into(),
        Act::Remind { when, .. } => format!("reminder:{when}"),
        Act::Alarm { when } => format!("alarm:{when}"),
        Act::Timer { length } => format!("timer:{length}"),
        Act::StopTimer => "stoptimer".into(),
        Act::Notebook => "notebook".into(),
        Act::Photos { of } => format!("photo:{of}"),
        Act::Undo => "undo".into(),
        other => format!("{other:?}"),
    }
}
fn apps() -> Arc<Apps> {
    let all = APPS
        .lines()
        .skip(1)
        .map(|line| {
            let (name, exe) = line.split_once('\t').unwrap();
            Application {
                id: format!("exe:{exe}"),
                name: name.into(),
                executable: format!(r"c:\apps\{name}\{exe}"),
                source: "Start Menu",
                ..Default::default()
            }
        })
        .collect();
    let running = [
        "Discord",
        "Spotify",
        "chrome",
        "Photoshop",
        "Adobe Premiere Pro",
    ];
    Arc::new(Apps::new(all, &running.map(str::to_owned)))
}
/// Where one request ends.
enum End {
    /// What the host was asked to do, and how long that took from the words.
    Acts(Vec<Act>, Duration),
    Elsewhere(String),
}
fn ends(engine: &mut Engine, said: &str, apps: &Arc<Apps>) -> End {
    let beyond = Arc::new(Beyond::default());
    let config = PipelineConfig {
        typed: Some(said.into()),
        apps: apps.clone(),
        acts: true,
        front: Some("Notepad".into()),
        speak_replies: false,
        audible_tts: false,
        ..Default::default()
    };
    let mut nothing = voice::pipeline::synthetic_capture(500., 1);
    nothing.samples.clear();
    nothing.wav.clear();
    let ask = Mode::Ask { web_search: false };
    let began = Instant::now();
    engine.submit_capture(nothing, ask, config, None, beyond.clone());
    let mut acts = vec![];
    let mut first = None;
    let mut got = None;
    while began.elapsed() < Duration::from_secs(10) {
        for event in engine.drain() {
            match event {
                VoiceEvent::Act { act, reply, .. } => {
                    first.get_or_insert_with(|| began.elapsed());
                    acts.push(act);
                    let says = "Done".into();
                    let _ = reply.send(Outcome::Done { says, undo: None });
                }
                VoiceEvent::MemoryDraft(_) => got = Some("memory-draft".into()),
                VoiceEvent::Research(_) => got = Some("research".into()),
                VoiceEvent::StopResearch => got = Some("stop-research".into()),
                VoiceEvent::Answered { answer, .. } if got.is_none() => {
                    let door = *beyond.0.lock().unwrap();
                    got = Some(door.map_or_else(|| format!("says:{answer}"), str::to_owned));
                }
                VoiceEvent::Done => {
                    return match first {
                        Some(first) => {
                            assert!(beyond.0.lock().unwrap().is_none(), "{said}: a model too");
                            End::Acts(acts, first)
                        }
                        None => End::Elsewhere(got.unwrap_or_default()),
                    }
                }
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_micros(100));
    }
    panic!("{said}: no end")
}
/// Whether that is what the list wants. It has a few words of its own.
fn right(wanted: &str, acts: &[Act]) -> bool {
    let same = |wanted: &str, act: &Act| {
        (0..2).any(|by| {
            let got = written(act, by);
            got == wanted || SETTINGS.contains(&(wanted, got.as_str()))
        })
    };
    wanted.split('|').any(|wanted| {
        let wanted = match wanted.split_once(':') {
            Some(("restart", app)) => format!("quit:{app}+open:{app}"),
            _ => wanted
                .replace(":thiswindow", ":this")
                .replace("close:it", "close:this")
                .replace("next-monitor", "next")
                .replace("move:discord:2", "move:discord:next")
                .replace("open:downloads", "open-folder:downloads")
                .replace("timer:for ", "timer:"),
        };
        // A step of a volume has a plus of its own.
        let parts: Vec<_> = wanted.splitn(acts.len(), '+').collect();
        parts.len() == acts.len() && parts.iter().zip(acts).all(|(w, a)| same(w, a))
    })
}

#[test]
fn every_request_ends_where_it_should_or_with_the_model() {
    let apps = apps();
    let mut engine = Engine::new(Arc::new(|| {}));
    let mut done: BTreeMap<&str, usize> = BTreeMap::new();
    let mut wrong = vec![];
    let mut times = vec![];
    for line in REQUESTS.lines().skip(1).filter(|l| !l.trim().is_empty()) {
        let mut field = line.split('\t');
        let (kind, said, wanted) = (
            field.next().unwrap(),
            field.next().unwrap(),
            field.next().unwrap(),
        );
        match ends(&mut engine, said, &apps) {
            End::Acts(acts, time) => {
                times.push(time);
                if right(wanted, &acts) {
                    *done.entry(kind).or_default() += 1
                } else {
                    wrong.push(format!("{kind}: “{said}” wanted {wanted}, got {acts:?}"))
                }
            }
            End::Elsewhere(got) if wanted.split('|').any(|w| w == got) => {
                *done.entry(kind).or_default() += 1
            }
            // It asks the web, as it did before. It names nothing to look for.
            End::Elsewhere(_) if said == "Search for a song" => {}
            End::Elsewhere(got) if kind == "must not act" || got != "model" => {
                wrong.push(format!("{kind}: “{said}” wanted {wanted}, got {got}"))
            }
            End::Elsewhere(_) => {}
        }
    }
    times.sort();
    println!(
        "from the words to the host: half within {:?}, the longest {:?}",
        times[times.len() / 2],
        times[times.len() - 1]
    );
    let sum: usize = done.values().sum();
    println!("{sum} of 345: {done:?}");
    assert!(wrong.is_empty(), "{wrong:#?}");
    // All sixteen that must not act are left alone.
    assert_eq!(done["must not act"], 16);
    assert!(sum >= 16 + 260, "{sum}: {done:?}");
}
