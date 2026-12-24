//! What people ask for, and where each request ends. Every line of
//! `requests.tsv` goes through the real Ask pipeline, typed, with a stand-in
//! for the network and the host: nothing is opened, closed or changed.
//!
//! A request that is not understood goes to the model and costs an answer. One
//! that does the wrong thing costs more, so none may, whether it is on the
//! list of what works or not.
use std::{
    collections::{BTreeMap, HashSet},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use voice::{
    desktop::{app_key, current_window, Command, Media},
    http::{AskReply, AskRequest, Routed, SttRequest, Transport, VoiceError},
    pipeline::{DesktopPrep, Engine, Mode, PipelineConfig, VoiceEvent},
    spoken_settings::Change,
};

/// kind, request, what should happen, what it needs.
const REQUESTS: &str = include_str!("requests.tsv");
/// The apps of a made-up ordinary PC: name in the Start menu, program file.
const APPS: &str = include_str!("request_apps.tsv");

/// Understood on the PC since 0.8.1: the sound of the PC and of an app in any
/// word order, the player, and dark mode as Windows' own.
const SINCE_0_8_1: [&str; 53] = [
    "Turn the volume up",
    "Turn up the volume",
    "Turn it up",
    "Turn it down a little",
    "Volume up",
    "Louder",
    "Set the volume to 50 percent",
    "Set volume to 50",
    "Set the volume to fifty",
    "Volume 20",
    "Put the volume at 40",
    "Max volume",
    "Lower the volume",
    "Lower the volume by 15 percent",
    "Mute",
    "Mute my computer",
    "Unmute",
    "Turn Apple Music down",
    "Turn Apple Music down a bit",
    "Turn down the volume on Apple Music",
    "Turn the Apple Music volume down",
    "Change the volume of Apple Music to 30 percent",
    "Set Apple Music to 30 percent",
    "Set the volume of Apple Music to 30",
    "Set Apple Music's volume to thirty percent",
    "Set Apple Music volume at 30 percent",
    "Make Spotify louder",
    "Make Discord quieter",
    "Lower Discord's volume by 20",
    "Lower the volume of Chrome",
    "Turn Discord up",
    "Mute Discord",
    "Mute Chrome for me",
    "Unmute Spotify",
    "Set Spotify to half volume",
    "Pause",
    "Pause the music",
    "Play",
    "Resume the music",
    "Play some music",
    "Stop the music",
    "Next song",
    "Skip this song",
    "Skip",
    "Go back a song",
    "Play the previous track",
    "Turn on dark mode",
    "Dark mode on",
    "Turn dark mode on",
    "Switch to dark mode",
    "Switch Windows to light mode",
    "Turn off dark mode",
    "Undo that",
];
/// Known to end elsewhere than wanted, as in 0.8.0, and harmless there: a
/// search box, the web, a word that no such app is here, or a time that can't
/// be read. A new one does not join them unseen.
const ELSEWHERE: [&str; 7] = [
    "Search for a playlist called Night Drive in Apple Music",
    "Search for a song",
    "Look up Fleetwood Mac in Spotify",
    "Search for lofi beats on YouTube",
    "Quit all my apps",
    "Can you set a timer for ten minutes for me",
    "Remind me tomorrow morning to take out the trash",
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
}

/// A command as the list writes it down.
fn written(c: &Command) -> String {
    use Command::*;
    let level = |n: &i32, step: &bool| match (step, n) {
        (true, 1..) => format!("+{n}"),
        (true, _) => n.to_string(),
        (false, _) => format!("={n}"),
    };
    let on = |on: &bool| if *on { "on" } else { "off" };
    match c {
        Settings(Change::Apply(v, _)) => {
            format!(
                "sable-setting:{}",
                v.as_object().unwrap().keys().next().unwrap()
            )
        }
        Settings(Change::WindowsDark(dark)) => format!("windows-dark:{}", on(dark)),
        Settings(Change::UndoThat) => "undo".into(),
        Settings(other) => format!("sable:{other:?}"),
        Open(a) => format!("open:{}", app_key(a)),
        Close(a) => format!("close:{}", app_key(a)),
        Quit(a) => format!("quit:{}", app_key(a)),
        ForceQuit(a) => format!("force-quit:{}", app_key(a)),
        Minimize(a) => format!("minimize:{}", app_key(a)),
        Find(a, q) => format!("find:{}:{}", app_key(a), q.to_lowercase()),
        Volume(a, n, step) => format!("volume:{}:{}", app_key(a), level(n, step)),
        Mute(a, off) => format!("mute-app:{}:{}", app_key(a), on(off)),
        PcVolume(n, step) => format!("system-volume:{}", level(n, step)),
        PcMute(off) => format!("mute:{}", on(off)),
        Media(want) => format!(
            "media:{}",
            match want {
                self::Media::Play => "play",
                self::Media::Pause => "pause",
                self::Media::Next => "next",
                self::Media::Previous => "previous",
            }
        ),
        Photo(q) => format!("photo:{q}"),
        Playlist(q) => format!("playlist:{q}"),
        Note(_) => "note".into(),
        Reminder(_, when) => format!("reminder:{when}"),
        Alarm(when) => format!("alarm:{when}"),
        Timer(when) => format!("timer:{when}"),
        StopTimer => "stoptimer".into(),
        Notebook => "notebook".into(),
    }
}
fn known() -> HashSet<String> {
    APPS.lines()
        .skip(1)
        .flat_map(|line| {
            let (name, exe) = line.split_once('\t').unwrap();
            [app_key(name), app_key(exe.trim_end_matches(".exe"))]
        })
        .filter(|k| !k.is_empty())
        .collect()
}
/// Where one request ends.
fn ends(engine: &mut Engine, said: &str, known: &HashSet<String>) -> String {
    let beyond = Arc::new(Beyond::default());
    let config = PipelineConfig {
        typed: Some(said.into()),
        known_apps: known.clone(),
        speak_replies: false,
        audible_tts: false,
        ..Default::default()
    };
    let mut nothing = voice::pipeline::synthetic_capture(500., 1);
    nothing.samples.clear();
    nothing.wav.clear();
    let ask = Mode::Ask { web_search: false };
    engine.submit_capture(nothing, ask, config, None, beyond.clone());
    let named = |c: &Command| match c {
        Command::Open(a)
        | Command::Close(a)
        | Command::Quit(a)
        | Command::ForceQuit(a)
        | Command::Minimize(a)
        | Command::Find(a, _)
        | Command::Mute(a, _)
        | Command::Volume(a, ..) => current_window(a) || known.contains(&app_key(a)),
        _ => true,
    };
    let mut got = None;
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(10) {
        for event in engine.drain() {
            match event {
                VoiceEvent::PrepareDesktop(c, reply) => {
                    assert!(named(&c), "{said}: no such app");
                    got = Some(written(&c));
                    let _ = reply.send(DesktopPrep::Immediate("ok".into()));
                }
                VoiceEvent::Desktop(c, reply) => {
                    assert!(named(&c), "{said}: no such app");
                    got = Some(written(&c));
                    let _ = reply.send("ok".into());
                }
                VoiceEvent::MemoryDraft(_) => got = Some("memory-draft".into()),
                VoiceEvent::Research(_) => got = Some("research".into()),
                VoiceEvent::StopResearch => got = Some("stop-research".into()),
                VoiceEvent::Answered { answer, .. } if got.is_none() => {
                    let door = *beyond.0.lock().unwrap();
                    got = Some(door.map_or_else(|| format!("says:{answer}"), str::to_owned));
                }
                VoiceEvent::Done => return got.unwrap_or_default(),
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_micros(250));
    }
    panic!("{said}: no end")
}

#[test]
fn every_request_ends_where_it_should_or_with_the_model() {
    let known = known();
    let mut engine = Engine::new(Arc::new(|| {}));
    let mut done: BTreeMap<&str, usize> = BTreeMap::new();
    let mut wrong = vec![];
    let mut understood = HashSet::new();
    for line in REQUESTS.lines().skip(1).filter(|l| !l.trim().is_empty()) {
        let mut field = line.split('\t');
        let (kind, said, wanted) = (
            field.next().unwrap(),
            field.next().unwrap(),
            field.next().unwrap(),
        );
        let got = ends(&mut engine, said, &known);
        if wanted.split('|').any(|w| w == got) {
            *done.entry(kind).or_default() += 1;
            understood.insert(said);
        } else if kind == "must not act" || (got != "model" && !ELSEWHERE.contains(&said)) {
            wrong.push(format!("{kind}: “{said}” wanted {wanted}, got {got}"));
        }
    }
    println!("{done:?}");
    assert!(wrong.is_empty(), "{wrong:#?}");
    let lost: Vec<_> = SINCE_0_8_1
        .iter()
        .filter(|said| !understood.contains(*said))
        .collect();
    assert!(lost.is_empty(), "not understood: {lost:#?}");
    // All sixteen that must not act are left alone, and the 74 others that
    // ended well before are still understood beside what came since.
    assert_eq!(done["must not act"], 16);
    let sum: usize = done.values().sum();
    assert!(sum >= 16 + 74 + SINCE_0_8_1.len(), "{sum}: {done:?}");
}
