//! A finite command grammar for Sable settings. Never deserialize a spoken
//! key, a file path, a transcript value or a completion as a settings patch.
use platform_win::preferences::Preferences;
use serde_json::{json, Value};
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Apply(Value, String),
    Explain(String),
    Show(usize),
    AppStyle(String, AppRule),
    /// "Undo last setting": the last setting, whatever was asked since.
    Undo,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppRule {
    Automatic,
    Default,
    Style(platform_win::preferences::CleanupStyle),
}
use Change::*;
fn apply(key: &str, value: Value, label: &str, reading: &str) -> Change {
    Apply(json!({(key):value}), format!("{label} set to {reading}."))
}
fn normalize(s: &str) -> String {
    let mut q = s
        .trim()
        .trim_end_matches(['.', '!', '?'])
        .to_lowercase()
        .replace(['-', ','], " ");
    for prefix in ["hey sable ", "sable ", "could you ", "can you ", "please "] {
        if let Some(rest) = q.strip_prefix(prefix) {
            q = rest.trim_start().to_owned();
        }
    }
    q.replace("sable's ", "")
        .replace("sable’s ", "")
        .replace(" in sable", "")
        .replace(" the ", " ")
        .replace(" my ", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
/// "Dark mode" is Windows', and stands in the table of its settings. Sable's
/// own is asked for by its name: "Sable's dark mode", "make Sable dark". A
/// name said first only calls Sable.
fn dark_mode(input: &str) -> Option<Change> {
    let said = input.trim().trim_end_matches(['.', '!', '?']);
    let whole = said.to_lowercase().replace('’', "'");
    let own = [
        "sable's",
        "sable dark",
        "sable light",
        "sable to dark",
        "sable to light",
        "in sable",
        "for sable",
    ]
    .iter()
    .any(|s| whole.contains(s));
    let said = crate::desktop::after_address(crate::desktop::without_manners(said));
    let words = said
        .to_lowercase()
        .replace(['-', ','], " ")
        .split_whitespace()
        .filter(|w| {
            !matches!(
                w.trim_end_matches("'s").trim_end_matches("’s"),
                "the" | "my" | "to" | "in" | "for" | "windows" | "sable" | "pc" | "computer"
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    // Only "make Windows dark" says it without the word mode.
    let words = match words.replacen(" mode", "", 1) {
        w if w != words => w,
        w if w == "make dark" || w == "make light" => w,
        _ => return None,
    };
    let (dark, name) = match () {
        _ if words.contains("dark") => (true, "dark"),
        _ if words.contains("light") => (false, "light"),
        _ => return None,
    };
    let on = match words.replacen(name, "*", 1).as_str() {
        "*" | "* on" | "turn on *" | "turn * on" | "switch *" | "switch on *" | "switch * on"
        | "enable *" | "use *" | "set *" | "change *" | "make *" | "go *" | "activate *" => true,
        "* off" | "turn off *" | "turn * off" | "switch off *" | "switch * off" | "disable *" => {
            false
        }
        _ => return None,
    };
    let dark = dark == on;
    own.then(|| {
        apply(
            "settings_theme",
            json!(if dark { "Dark" } else { "Light" }),
            "dark mode",
            if dark { "on" } else { "off" },
        )
    })
}
pub fn parse(input: &str, p: &Preferences) -> Option<Change> {
    if input.contains(['\n', '\r', ';'])
        || input
            .as_bytes()
            .windows(2)
            .any(|w| w[0] == b'-' && w[1].is_ascii_digit())
    {
        return None;
    }
    if let Some(change) = dark_mode(input) {
        return Some(change);
    }
    let norm = normalize(input);
    let q = norm.as_str();
    match q {
        "undo last setting" | "undo last settings change" | "undo last sable change" => {
            return Some(Undo)
        }
        "open settings" | "open sable settings" | "show settings" => return Some(Show(0)),
        "open ask history" | "show ask history" | "show previous answers" => return Some(Show(11)),
        "open memory" | "show memory" | "open assistant memory" | "show my memories" => {
            return Some(Show(12))
        }
        "open dock settings" => return Some(Show(1)),
        "open notch settings" | "open top notch settings" => return Some(Show(2)),
        "open side notch settings" => return Some(Show(14)),
        "open ask settings" | "show ask settings" => return Some(Show(16)),
        "open dictation history" | "show dictation history" => return Some(Show(13)),
        "open search settings" => return Some(Show(3)),
        "open voice settings" | "open dictation settings" => return Some(Show(4)),
        "open agents settings" | "open agent settings" => return Some(Show(7)),
        "open keyboard shortcuts" => return Some(Show(3)),
        "make dock bigger" | "make dock larger" => {
            return Some(apply(
                "dock_icon_size",
                json!("Large"),
                "Dock icons",
                "large",
            ))
        }
        "make dock smaller" => {
            return Some(apply(
                "dock_icon_size",
                json!("Compact"),
                "Dock icons",
                "compact",
            ))
        }
        "make animations faster"
        | "speed up animations"
        | "make animations slower"
        | "slow down animations" => {
            use platform_win::preferences::AnimationSpeed::*;
            let speeds = [Relaxed, Fluid, Gentle, Balanced, Brisk, Snappy, Swift];
            let i = speeds.iter().position(|s| *s == p.animation_speed)?;
            let faster = q.contains("faster") || q.contains("speed up");
            let speed = speeds[if faster {
                (i + 1).min(speeds.len() - 1)
            } else {
                i.saturating_sub(1)
            }];
            return Some(apply(
                "animation_speed",
                json!(speed),
                "Animation speed",
                &format!("{speed:?}"),
            ));
        }
        _ => {}
    }
    for (prefix, step) in [
        ("increase ", 5),
        ("decrease ", -5),
        ("raise ", 5),
        ("lower ", -5),
    ] {
        if let Some(rest) = q.strip_prefix(prefix) {
            let (name, by) = rest.split_once(" by ").unwrap_or((rest, "5"));
            let by = by
                .trim_end_matches(" percent")
                .trim_end_matches('%')
                .trim()
                .parse::<i32>()
                .ok()?
                .clamp(1, 100);
            let (present, lo, hi) = match name {
                "dock magnification" | "hover magnification" | "magnification" => {
                    ((p.magnification * 100.).round() as i32, 0, 80)
                }
                "hover lift" | "dock lift" => (p.hover_lift as i32, 0, 85),
                "indicator intensity" => (p.indicator_intensity as i32, 10, 160),
                "speech volume" | "voice volume" | "assistant volume" => {
                    (p.speech_volume as i32, 0, 100)
                }
                "speech speed" => (p.speech_speed as i32, 70, 120),
                "sound volume" => (p.sound_volume as i32, 0, 100),
                "notch width" => (p.notch_width as i32, 92, 340),
                _ => return None,
            };
            let n = (present + if step > 0 { by } else { -by }).clamp(lo, hi);
            return parse(&format!("set {name} to {n}"), p);
        }
    }
    let toggles = [
        ("live transcript", "voice_live_preview"),
        ("live dictation preview", "voice_live_preview"),
        ("word count", "show_word_count"),
        ("icon animations", "icon_micro_animations"),
        ("avatar animations", "animate_avatar"),
        ("animations", "motion"),
        ("reduced motion", "reduced"),
        ("clock", "show_clock"),
        ("dock clock", "show_clock"),
        ("notch clock", "notch_clock"),
        ("notch date", "notch_date"),
        ("notch weather icon", "notch_sky"),
        ("notch temperature", "notch_temp"),
        ("notch countdown", "notch_timer"),
        ("side notch", "side_notch"),
        ("side notch timers", "side_notch_timers"),
        ("agent monitoring", "monitor_agents"),
        ("monitor agents", "monitor_agents"),
        ("dock agent badges", "dock_agent_badges"),
        ("agent activity", "agent_activity"),
        ("agent chime", "agent_attention_chime"),
        ("attention chime", "agent_attention_chime"),
        ("dock weather", "show_weather"),
        ("dock details", "dock_details"),
        ("capture sounds", "cue_capture"),
        ("success sounds", "cue_success"),
        ("search filters", "search_filters"),
        ("search preview", "preview_pane"),
        ("answer excerpts", "answer_excerpts"),
        ("increased contrast", "increase_contrast"),
        ("keyboard hints", "show_shortcut_hints"),
        ("automatic styles", "automatic_styles"),
        ("circle during dictation", "circle_while_dictating"),
        ("spoken replies", "voice_speak_replies"),
        ("assistant voice", "voice_speak_replies"),
        ("dock auto hide", "hide"),
        ("live preview", "voice_live_preview"),
        ("window previews", "window_previews"),
        ("transitions", "fades"),
    ];
    for (label, key) in toggles {
        for (verb, on) in [
            ("turn on", true),
            ("turn off", false),
            ("enable", true),
            ("disable", false),
            ("show", true),
            ("hide", false),
        ] {
            if q != format!("{verb} {label}")
                && !(verb.starts_with("turn ") && q == format!("turn {label} {}", &verb[5..]))
            {
                continue;
            }
            let state = if on { "on" } else { "off" };
            return Some(match key {
                "motion" | "reduced" => Apply(
                    json!({"follow_windows_motion":false,"balanced_motion":false,"reduced_motion":on==(key=="reduced")}),
                    format!("{label} is {state}."),
                ),
                "voice_speak_replies" if on && p.speech_provider!=platform_win::preferences::SpeechProvider::Windows && !p.voice_speak_replies=>Explain("Turn on cloud speech in Voice settings to confirm use of your speech provider.".into()),
                "hide" => apply(
                    "dock_visibility",
                    json!(if on { "Smart" } else { "Always" }),
                    label,
                    state,
                ),
                _ => apply(key, json!(on), label, state),
            });
        }
    }
    let body = ["set ", "change ", "switch ", "make ", "adjust "]
        .iter()
        .find_map(|v| q.strip_prefix(v))?;
    let body = body.strip_prefix("sable ").unwrap_or(body);
    let (name, value) = body.split_once(" to ").or_else(|| body.rsplit_once(' '))?;
    if let Some(app) = name
        .strip_prefix("writing style for ")
        .or_else(|| name.strip_prefix("dictation style for "))
        .filter(|s| !s.is_empty())
    {
        use platform_win::preferences::CleanupStyle as Style;
        let rule = match value {
            "automatic" | "auto" => AppRule::Automatic,
            "default" | "use default" => AppRule::Default,
            "coding" | "code" => AppRule::Style(Style::Code),
            "clean" => AppRule::Style(Style::Clean),
            _ => match Style::ALL
                .iter()
                .find(|s| s.label().eq_ignore_ascii_case(value))
            {
                Some(style) => AppRule::Style(*style),
                None => {
                    return Some(Explain(
                        "Choose a writing style, Default or Automatic.".to_owned(),
                    ))
                }
            },
        };
        return Some(AppStyle(app.to_owned(), rule));
    }
    let bad = |choices: &str| Some(Explain(format!("For {name}, choose {choices}.")));
    if matches!(name, "motion" | "motion mode" | "animation mode") {
        return match value {
            "full" | "full motion" | "balanced" | "reduced" | "windows" | "follow windows" => {
                Some(Apply(
                    json!({"follow_windows_motion":value.ends_with("windows"),"reduced_motion":value=="reduced","balanced_motion":value=="balanced"}),
                    format!("Motion set to {value}."),
                ))
            }
            _ => bad("Full, Balanced, Reduced or Windows"),
        };
    }
    let (key, options) = match name {
        "theme" | "settings theme" | "appearance" => ("settings_theme", "Light|Dark|System"),
        "interface style" => ("interface_style", "Sable|Focus|Dither"),
        "status indicators" | "status lights" => ("signal_mode", "Matrix|Still|Classic"),
        "indicator color" | "indicator colour" => ("signal_color", "Spectrum|Accent|Pearl"),
        "animation speed" | "animations" => (
            "animation_speed",
            "Swift|Snappy|Brisk|Balanced|Gentle|Fluid|Relaxed",
        ),
        "notch scale" | "notch size" => {
            ("notch_scale", "Small|Compact|Balanced|Expansive|Large|Wide")
        }
        "side notch scale" | "side notch size" | "side dock size" => (
            "side_notch_scale",
            "Small|Compact|Balanced|Expansive|Large|Wide|ExtraLarge|Max",
        ),
        "side notch view" => ("side_notch_view", "Live|Ask|Notes|Tools"),
        "side notch edge" | "side notch side" => ("side_notch_edge", "Left|Right"),
        "side notch visibility" => ("side_notch_show", "Always|Active"),
        "agent side ears" | "agent ears" => ("agent_ear_priority", "AttentionFirst|AlwaysShow|Off"),
        "agent attention style" | "attention style" => ("agent_attention_style", "SoftTint|Quiet"),
        "agent rows" | "agents per page" | "sessions per page" => {
            ("agent_rows", "Comfortable|Compact")
        }
        "hover open delay" | "hover delay" => (
            "hover_open_delay",
            "Instant|Quick|Natural|Deliberate|Patient",
        ),
        "control corners" | "corners" => ("corner_style", "Subtle|Rounded|Capsule"),
        "icon style" | "dock icon style" => (
            "icon_style",
            "Native|SquircleGlass|Porcelain|Carbon|Monochrome",
        ),
        "running indicator" => ("running_indicator", "LuminousBar|SubtleDot|MinimalLine"),
        "tool icons" | "widget icons" | "widget icon style" => {
            ("widget_icons", "Theme|Color|Accent|Outline")
        }
        "dock shape" => ("dock_shape", "Pill|Nook|Rectangular"),
        "dock size" | "dock icon size" => ("dock_icon_size", "Compact|Standard|Large"),
        "dock spacing" => ("dock_spacing", "Tight|Balanced|Airy"),
        "dock visibility" => ("dock_visibility", "Smart|Always|Edge"),
        "dock widget hover" => ("dock_widget_hover", "Off|Highlight|Detail"),
        "notch weather" => ("notch_weather", "Off|Symbol|Temperature"),
        "notch visibility" => ("notch_visibility", "Always|Edge|Activity"),
        "notch style" => ("notch_style", "HardwareNotch|FloatingPill|MinimalHairline"),
        "waveform" | "visualizer" => ("visualizer", "StudioBars|Aurora|Halftone|Horizon|Ripple"),
        "dictation style"
        | "default writing style"
        | "writing style"
        | "default dictation style" => (
            "voice_cleanup_style",
            "Clean|Code|ConciseCode|Concise|Formal|Email|Notes|Casual|Raw",
        ),
        "search layout" => ("search_layout", "Streamlined|Classic"),
        "dock widgets" | "dock widget style" => {
            ("dock_widget_style", "Integrated|Separate|Compact|Dial")
        }
        "sound palette" | "sound style" => ("cue_palette", "Soft|Glass|Wood|Pulse|Studio"),
        "dictation gesture" | "hands free gesture" => {
            ("dictation_gesture", "DoubleTap|SingleTap|Hold")
        }
        "hover curve" => ("hover_curve", "Linear|Smooth|Steep"),
        "preview lighting" | "icon lighting" | "preview glow" => {
            ("preview_light", "Off|Icon|Accent|Neutral")
        }
        "preview rows" | "detail rows" => ("preview_rows", "Plain|Rules|Tinted"),
        "settings density" => ("settings_density", "Regular|Compact|Spacious"),
        "launch bounce" => ("launch_bounce", "Lively|Subtle|Off"),
        _ => ("", ""),
    };
    if !key.is_empty() {
        let mut normalized = value.replace(' ', "");
        if key == "voice_cleanup_style" {
            normalized = match normalized.as_str() {
                "default" => "clean".into(),
                "coding" => "code".into(),
                "concisecoding" => "concisecode".into(),
                _ => normalized,
            }
        }
        if key == "preview_light" && normalized == "iconcolor" {
            normalized = "icon".into()
        }
        if key == "preview_rows" && normalized == "lines" {
            normalized = "rules".into()
        }
        if key == "launch_bounce" && normalized == "gentle" {
            normalized = "subtle".into()
        }
        if key == "settings_density" && normalized == "comfortable" {
            normalized = "regular".into()
        }
        if key == "icon_style" && normalized == "glass" {
            normalized = "squircleglass".into()
        }
        if key == "running_indicator" && matches!(normalized.as_str(), "windowtabs" | "tabs") {
            normalized = "subtledot".into()
        }
        if key == "side_notch_show"
            && matches!(
                normalized.as_str(),
                "whilesomethingruns" | "whenactive" | "activity"
            )
        {
            normalized = "active".into()
        }
        if key == "agent_rows" {
            normalized = match normalized.as_str() {
                "three" => "comfortable".into(),
                "five" => "compact".into(),
                _ => normalized,
            }
        }
        let Some(choice) = options
            .split('|')
            .find(|c| c.eq_ignore_ascii_case(&normalized))
        else {
            if key == "voice_cleanup_style" {
                let names = platform_win::preferences::CleanupStyle::ALL
                    .iter()
                    .map(|s| s.label())
                    .collect::<Vec<_>>();
                return bad(&names.join(", "));
            }
            return bad(&options.replace('|', ", "));
        };
        // The Notch's weather is two switches now. Naming both lets
        // "already set" and undo see the temperature standing alone.
        if key == "notch_weather" {
            return Some(Apply(
                json!({"notch_weather":choice,"notch_sky":choice!="Off","notch_temp":choice=="Temperature"}),
                format!("{name} set to {value}."),
            ));
        }
        return Some(apply(key, json!(choice), name, value));
    }
    let (key, lo, hi) = match name {
        "dock magnification" | "hover magnification" | "magnification" => ("magnification", 0, 80),
        "hover lift" | "dock lift" => ("hover_lift", 0, 85),
        "indicator intensity" | "running indicator intensity" => ("indicator_intensity", 10, 160),
        "preview icon size" => ("preview_icon_size", 48, 88),
        "glow intensity" | "preview glow intensity" => ("preview_intensity", 0, 100),
        "answer text size" => ("answer_text_size", 13, 18),
        "notch width" => ("notch_width", 92, 340),
        "transcript lines" => ("transcript_lines", 2, 4),
        "sound volume" | "sound effects volume" => ("sound_volume", 0, 100),
        "speech volume" | "assistant volume" | "voice volume" => ("speech_volume", 0, 100),
        "speech speed" | "voice speed" => ("speech_speed", 70, 120),
        "waveform gain" => ("waveform_gain", 40, 220),
        "reply duration" => ("reply_seconds", 5, 60),
        _ => return None,
    };
    let percent = !matches!(
        key,
        "notch_width"
            | "transcript_lines"
            | "reply_seconds"
            | "answer_text_size"
            | "preview_icon_size"
    );
    let stripped = value
        .trim_end_matches(" percent")
        .trim_end_matches('%')
        .trim_end_matches(" pixels")
        .trim_end_matches(" seconds")
        .trim();
    let Ok(n) = stripped.parse::<u16>() else {
        return bad(&format!("a number from {lo} to {hi}"));
    };
    if !(lo..=hi).contains(&n) {
        return bad(&format!("a number from {lo} to {hi}"));
    }
    Some(apply(
        key,
        if key == "magnification" {
            json!(n as f32 / 100.)
        } else {
            json!(n)
        },
        name,
        &format!("{n}{}", if percent { "%" } else { "" }),
    ))
}
#[test]
fn only_known_settings_are_writable() {
    let p = Preferences::default();
    for words in [
        "turn on Sable's dark mode",
        "set hover magnification to 80 percent",
        "set the sound palette to glass",
        "set dock widgets to separate",
        "turn on increased contrast",
        "set the hands-free gesture to double tap",
        "set the launch bounce to gentle",
        "set settings density to comfortable",
        "set assistant volume to 15",
        "set the dock shape to nook",
        "set notch scale to expansive",
        "set side notch size to large",
        "set side notch size to max",
        "set side notch view to ask",
        "set the waveform to aurora",
        "set the visualizer to horizon",
        "set the icon style to porcelain",
        "set the search layout to classic",
        "set preview lighting to icon color",
        "set glow intensity to 35 percent",
        "set answer text size to 17",
        "set detail rows to lines",
        "set dock spacing to tight",
        "set motion to full",
        "make animations slower",
        "set speech speed to 110 percent",
        "Set my writing style to coding.",
        "Set my writing style to concise coding.",
        "Please change the control corners to subtle",
        "Set hover lift to 80%",
        "set the running indicator to luminous bar",
        "set the running indicator to window tabs",
        "set widget icons to outline",
        "set tool icons to outline",
        "set the interface style to dither",
        "set status indicators to still",
        "set indicator color to pearl",
        "turn the live transcript off",
        "turn on side notch",
        "set side notch edge to right",
        "set side notch visibility to active",
        "set agent side ears to always show",
        "set agent attention style to quiet",
        "set sessions per page to five",
        "set agents per page to five",
        "set sound palette to studio",
        "set notch weather to symbol",
        "set notch weather to temperature",
    ] {
        let Some(Apply(patch, _)) = parse(words, &p) else {
            panic!("{words}")
        };
        let bytes = p.merge(&[]);
        let mut v: Value = serde_json::from_slice(&bytes).unwrap();
        for (key, val) in patch.as_object().unwrap() {
            v[key] = val.clone()
        }
        let actual = Preferences::restore(&serde_json::to_vec(&v).unwrap());
        let value = serde_json::to_value(actual).unwrap();
        for (key, v) in patch.as_object().unwrap() {
            assert_eq!(&value[key], v)
        }
    }
    assert!(matches!(
        parse("set hover lift to 99 percent", &p),
        Some(Explain(_))
    ));
    assert!(matches!(
        parse("set writing style for Writer to concise coding", &p),
        Some(AppStyle(app, AppRule::Style(platform_win::preferences::CleanupStyle::ConciseCode))) if app == "writer"
    ));
    assert!(matches!(
        parse("set writing style to unknown", &p),
        Some(Explain(s)) if s.contains("Concise coding") && !s.contains("ConciseCode")
    ));
    // The older weather choice names both switches, so the temperature
    // standing alone is neither "already set" nor lost on undo.
    for (words, patch) in [
        (
            "set notch weather to off",
            json!({"notch_weather":"Off","notch_sky":false,"notch_temp":false}),
        ),
        (
            "set notch weather to temperature",
            json!({"notch_weather":"Temperature","notch_sky":true,"notch_temp":true}),
        ),
        ("turn on notch temperature", json!({"notch_temp":true})),
        ("hide notch weather icon", json!({"notch_sky":false})),
    ] {
        assert!(
            matches!(parse(words, &p), Some(Apply(found, _)) if found == patch),
            "{words}"
        );
    }
    for s in [
        "Should I turn off live transcript?",
        "set assistant volume to -5",
        "set voice mode to cloud",
        "disable edit review",
        "enable screen context",
        "change speech provider to ElevenLabs",
    ] {
        assert!(parse(s, &p).is_none())
    }
}
#[test]
fn dark_mode_is_windows_unless_sable_is_named() {
    let p = Preferences::default();
    // Those are in the table of Windows' settings.
    for words in [
        "Turn on dark mode",
        "Turn dark mode on.",
        "Light mode",
        "Switch to dark mode",
        "Switch Windows to light mode",
        "Make Windows dark",
        "Can you turn on dark mode for me, please?",
        // Said first, the name only calls.
        "Hey Sable, turn on dark mode",
        "Sable, dark mode on",
    ] {
        assert_eq!(parse(words, &p), None, "{words}");
    }
    for (words, theme) in [
        ("Turn on Sable's dark mode", "Dark"),
        ("Turn off Sable’s dark mode", "Light"),
        ("Make Sable dark", "Dark"),
        ("Make Sable light, please", "Light"),
        ("Sable dark mode", "Dark"),
        ("Turn on dark mode in Sable", "Dark"),
        ("Set the theme to dark", "Dark"),
    ] {
        assert!(
            matches!(parse(words, &p), Some(Apply(patch, _)) if patch == json!({"settings_theme":theme})),
            "{words}"
        );
    }
    for words in [
        "Should I turn on dark mode?",
        "Explain how to turn on dark mode",
        "Dark mode is better than light mode",
        "Make it dark",
        "Turn on the light",
        "A dark mode for my website",
    ] {
        assert_eq!(parse(words, &p), None, "{words}");
    }
    // "That" may be anything Ask did, and its journal knows it.
    assert_eq!(parse("Undo that.", &p), None);
    assert_eq!(parse("Undo last setting", &p), Some(Undo));
}
