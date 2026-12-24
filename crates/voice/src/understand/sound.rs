//! Requests about sound, in any of the usual word orders.
use super::*;

/// "The volume", "Spotify", "Spotify's volume", "the sound in Slack". The
/// second value tells whether the words speak of sound at all.
fn of(p: Part, cx: &Context) -> Option<(Of, bool)> {
    let p = p.after(&["the", "my"]).unwrap_or(p);
    const SOUND: &[&str] = &["volume", "sound", "audio", "volume level"];
    if p.is(SOUND) {
        return Some((it(cx).unwrap_or(Of::Pc), true));
    }
    if p.is(&["it"]) {
        // Alone it can only be what is heard: nothing else was named.
        return Some((it(cx).unwrap_or(Of::Pc), false));
    }
    if p.is(&[
        "music",
        "song",
        "tunes",
        "music volume",
        "volume of the music",
    ]) {
        return Some((Of::Player, true));
    }
    if let Some(name) = p.after(&[
        "volume of",
        "volume in",
        "volume on",
        "volume for",
        "sound of",
        "sound in",
        "sound on",
        "sound from",
        "audio in",
        "audio of",
        "audio from",
    ]) {
        return Some((owner(name, cx)?, true));
    }
    if let Some(name) = p.before(SOUND) {
        return Some((owner(name, cx)?, true));
    }
    Some((owner(p, cx)?, false))
}
/// What "it" sounds like it means: the app the sentence has just named, or
/// whatever the last act turned up or down.
fn it(cx: &Context) -> Option<Of> {
    let last = cx.last?;
    match &last.act {
        Some(Act::Level { of, .. } | Act::Mute { of, .. }) if *of != Of::Screen => Some(of.clone()),
        Some(Act::Media { .. } | Act::Music { .. }) => Some(Of::Player),
        // A complaint named it: "Spotify is annoying, turn it down". After
        // "open Notepad" it is still the PC that is loud.
        None => last.app.clone().map(Of::App),
        _ => last.app.clone().filter(|a| task::is_player(a)).map(Of::App),
    }
}
fn owner(p: Part, cx: &Context) -> Option<Of> {
    let p = p.after(&["the", "my"]).unwrap_or(p);
    // The program of the clock is called "Time", and nobody turns that down.
    if p.is(&["time", "date"]) {
        return None;
    }
    if p.is(&[
        "pc",
        "computer",
        "laptop",
        "system",
        "windows",
        "master",
        "main",
        "everything",
        "speakers",
        "overall",
    ]) {
        return Some(Of::Pc);
    }
    if p.is(&["mic", "microphone", "mike"]) {
        return Some(Of::Microphone);
    }
    if p.is(&["music", "song", "player"]) {
        return Some(Of::Player);
    }
    if p.is(&[
        "this",
        "this video",
        "video",
        "this app",
        "this window",
        "this tab",
    ]) {
        return cx.front.map(|name| Of::App(name.to_owned()));
    }
    // "Discord's volume": the name without what makes it an owner.
    let words: Vec<Word> = p.words.iter().map(|w| w.owner(p.text)).collect();
    let p = Part::new(p.text, &words);
    let name = app(p, Among::Exactly, cx).or_else(|| app(p, Among::Running, cx))?;
    Some(Of::App(name))
}

/// How far one step goes, by the words around it.
const STEPS: &[(&[&str], i8)] = &[
    (
        &[
            "a little bit",
            "a tiny bit",
            "a little",
            "slightly",
            "a touch",
            "a tad",
        ],
        5,
    ),
    (&["a bit", "some", "a notch"], 10),
    (&["a lot", "way", "much", "a whole lot"], 20),
];

pub fn sound(p: Part, cx: &Context) -> Option<Act> {
    let mut p = p;
    let mut step = 10;
    if let Some((rest, by)) = p.parted(&["by"]).and_then(|(a, b)| Some((a, percent(b)?))) {
        (p, step) = (rest, i8::try_from(by).ok()?)
    } else if let Some((rest, by)) = STEPS
        .iter()
        .find_map(|(words, by)| Some((p.before(words)?, *by)))
    {
        (p, step) = (rest, by)
    }
    let level = |of: Of, to: Level| Some(Act::Level { of, to });
    let heard = || it(cx).unwrap_or(Of::Pc);
    let by = |of: Of, n: i8| level(of, Level::By(n));

    // Without a name, and without a verb.
    if p.is(&["louder", "make it louder", "it's too quiet", "too quiet"]) {
        return by(heard(), step);
    }
    if p.is(&[
        "quieter",
        "softer",
        "make it quieter",
        "make it softer",
        "it's too loud",
        "too loud",
        "that's too loud",
        "this is too loud",
        "it's so loud",
    ]) {
        return by(heard(), -step);
    }
    if p.is(&["max volume", "maximum volume", "full volume"]) {
        return level(Of::Pc, Level::To(100));
    }
    if p.is(&["half volume"]) {
        return level(Of::Pc, Level::To(50));
    }
    if p.is(&["half as loud", "make it half as loud"]) {
        return level(heard(), Level::Of(50));
    }
    if p.is(&["twice as loud", "make it twice as loud"]) {
        return level(heard(), Level::Of(200));
    }
    if p.is(&["mute", "unmute"]) {
        return Some(Act::Mute {
            of: Of::Pc,
            on: p.is(&["mute"]),
        });
    }

    // "Spotify is too loud".
    for (words, by) in [
        (&["is too loud", "is so loud", "is way too loud"][..], -step),
        (
            &["is too quiet", "is so quiet", "is way too quiet"][..],
            step,
        ),
    ] {
        if let Some(name) = p.before(words) {
            return level(of(name, cx)?.0, Level::By(by));
        }
    }

    for (verbs, on) in [
        (&["unmute"][..], false),
        (&["mute", "silence"][..], true),
        (&["turn off", "switch off"][..], true),
        (&["turn on", "switch on"][..], false),
    ] {
        if let Some(what) = p.after(verbs) {
            let (of, sound) = of(what, cx)?;
            // "Turn off Spotify" quits it. Only its sound is turned off here.
            let plain = matches!(verbs[0], "unmute" | "mute");
            return (plain || sound).then_some(Act::Mute { of, on });
        }
    }
    if let Some(what) = p.after(&["turn", "switch"]) {
        for (end, on) in [("off", true), ("back on", false), ("on", false)] {
            if let Some((of, true)) = what.before(&[end]).and_then(|w| of(w, cx)) {
                return Some(Act::Mute { of, on });
            }
        }
    }

    // A level. "Turn it up to 40" names one too.
    let said = p.after(&[
        "set", "change", "adjust", "put", "make", "turn", "bring", "drop",
    ]);
    if let Some((what, n)) = said.and_then(|said| said.parted(&["to", "at"])) {
        if let Some(n) = percent(n) {
            let turned = what.before(&["up", "down"]);
            // "Set it to 50" may mean anything that was talked about, and 100
            // may be loud.
            if turned.is_none() && what.is(&["it", "that"]) {
                return level(it(cx)?, Level::To(n));
            }
            return level(of(turned.unwrap_or(what), cx)?.0, Level::To(n));
        }
    }
    // "Volume 20" and "Spotify volume to 20" need no verb.
    if said.is_none() {
        if let Some(at) = p.last_of("volume").map(|at| at + 1) {
            if let Some((what, n)) = p.split_at(at) {
                let n = n.after(&["to", "at"]).unwrap_or(n);
                if let Some(n) = percent(n) {
                    return level(of(what, cx)?.0, Level::To(n));
                }
            }
        }
    }

    // A step: before the name, after it, or between the two.
    // "Bring up Spotify" shows it.
    let bring = p.after(&["bring"]);
    if let Some(what) = bring.or_else(|| p.after(&["turn", "crank", "dial"])) {
        for (way, n) in [("up", step), ("down", -step)] {
            let named = what
                .after(&[way])
                .or_else(|| what.before(&[way]))
                .and_then(|w| of(w, cx))
                .filter(|(_, sound)| *sound || bring.is_none());
            if let Some((of, _)) = named {
                return by(of, n);
            }
            // "Turn the volume up on Spotify".
            let on = [
                format!("{way} on"),
                format!("{way} in"),
                format!("{way} for"),
            ];
            let on: Vec<&str> = on.iter().map(String::as_str).collect();
            if let Some((what, name)) = what.parted(&on) {
                if what.is(&["volume", "the volume", "sound", "the sound", "it"]) {
                    return by(owner(name, cx)?, n);
                }
            }
        }
        return None;
    }
    if let Some(what) = p.after(&["make"]) {
        for (end, n) in [("louder", step), ("quieter", -step), ("softer", -step)] {
            if let Some(name) = what.before(&[end]) {
                return by(of(name, cx)?.0, n);
            }
        }
        for (end, n) in [("half as loud", 50), ("twice as loud", 200)] {
            if let Some(name) = what.before(&[end]) {
                return level(of(name, cx)?.0, Level::Of(n));
            }
        }
        return None;
    }
    // These verbs are for many things. Only a word for sound makes them this.
    for (verbs, n) in [
        (&["raise", "increase", "boost"][..], step),
        (&["lower", "decrease", "reduce"][..], -step),
    ] {
        if let Some(what) = p.after(verbs) {
            let (of, true) = of(what, cx)? else {
                return None;
            };
            return by(of, n);
        }
    }
    for (end, n) in [("up", step), ("down", -step)] {
        if let Some((of, true)) = p.before(&[end]).and_then(|w| of(w, cx)) {
            return by(of, n);
        }
    }
    None
}
