//! Every sentence about a setting. Each is made from the state that was read
//! back, and none from what was hoped for.
use super::*;

/// The value as one text that `resolve` reads back exactly.
pub fn exact(s: &Setting, v: &Value) -> String {
    match v {
        Value::On(true) => "on".into(),
        Value::On(false) => "off".into(),
        Value::Flip => "other".into(),
        Value::Pick(n) => match s.kind {
            Kind::Pick(names) => first_name(names, *n).into(),
            _ => n.to_string(),
        },
        Value::To(n) => n.to_string(),
        Value::By(n) => format!("{n:+}"),
        Value::Minutes(0) => "never".into(),
        Value::Minutes(n) => format!("{n}m"),
        Value::Name(name) => name.clone(),
        Value::App(name, on) => format!("{name}: {}", if *on { "on" } else { "off" }),
        Value::Do => "do".into(),
    }
}
fn first_name(names: &'static str, n: u8) -> &'static str {
    let option = options(names).nth(usize::from(n)).unwrap_or_default();
    option.split(',').next().unwrap_or_default()
}
/// The value as a person reads it.
fn shown(s: &Setting, v: &Value) -> String {
    match (v, s.kind) {
        (Value::To(n), Kind::Level { unit, .. }) => format!("{n}{unit}"),
        (Value::Minutes(0), _) => "never".into(),
        (Value::Minutes(n), _) => time(*n),
        (Value::App(name, on), _) => format!("{} for {name}", if *on { "on" } else { "off" }),
        _ => exact(s, v),
    }
}
/// Minutes in the words of a clock: `45 minutes`, `2 hours`, `1 hour 30 minutes`.
pub fn time(minutes: u32) -> String {
    let some = |n: u32, one: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {one}s")),
    };
    let all = [
        some(minutes / (24 * 60), "day"),
        some(minutes / 60 % 24, "hour"),
        some(minutes % 60, "minute"),
    ];
    let all: Vec<_> = all.into_iter().flatten().collect();
    if all.is_empty() {
        return "less than a minute".into();
    }
    all.join(" ")
}
/// A shutdown that is due later is no setting that is this or that.
fn later(s: &Setting, v: &Value) -> Option<u32> {
    match v {
        Value::Minutes(n) if s.id == "shut_down_later" => Some(*n),
        _ => None,
    }
}
/// What a setting is.
pub fn is(s: &Setting, v: &Value) -> String {
    match later(s, v) {
        Some(0) => return "No shutdown is planned.".into(),
        Some(n) => return format!("This PC shuts down in {}.", time(n)),
        None => {}
    }
    format!("{}: {}.", s.title, shown(s, v))
}
/// What happens by itself. Nothing is said where a screen went back: the
/// person sees it.
pub fn news(news: News) -> &'static str {
    match news {
        News::Back(_) => "",
        News::Leaves => "This PC shuts down in a minute",
        News::Missed => "The PC was asleep when it was to shut down, so it stays on",
    }
}
pub fn standard(s: &Setting) -> String {
    format!("{}: set to something Sable has no name for.", s.title)
}
pub fn changed(s: &Setting, v: &Value) -> String {
    match later(s, v) {
        Some(0) => return "The shutdown is off.".into(),
        // It is Sable that waits for it.
        Some(n) => return format!("This PC shuts down in {}, if Sable still runs.", time(n)),
        None => {}
    }
    let mut says = match v {
        Value::Do => format!("{}: done.", s.title),
        v => format!("{} is now {}.", s.title, shown(s, v)),
    };
    if s.later {
        says.push_str(" You see it after the next sign-in.")
    }
    says
}
pub fn opened(s: &Setting) -> String {
    format!("Opened: {}.", s.title)
}
/// `about` is the one thing it is asked for, where there could be another.
pub fn asks(s: &Setting, v: &Value, about: Option<&str>) -> String {
    if let Some(n) = later(s, v) {
        return format!("Shut down this PC in {}?", time(n));
    }
    match (v, about) {
        (Value::Do, _) if s.back == Back::Gone => {
            format!("{}? This cannot be undone.", s.title)
        }
        (Value::Do, _) => format!("{}?", s.title),
        (v, Some(about)) => format!("Change {} to {} for {about}?", s.title, shown(s, v)),
        (v, None) => format!("Change {} to {}?", s.title, shown(s, v)),
    }
}
/// The button of that question.
pub fn yes(s: &Setting, v: &Value) -> String {
    match v {
        Value::Do => s.title.into(),
        _ if later(s, v).is_some() => "Shut down".into(),
        _ => "Change".into(),
    }
}
pub fn which(s: &Setting) -> String {
    format!("Which one do you mean for {}?", s.title)
}
pub fn unseen(s: &Setting) -> String {
    format!(
        "Sable tried to change {}, and could not see whether it worked.",
        s.title
    )
}
pub fn unsaved(s: &Setting) -> String {
    format!(
        "{} was not changed: Sable could not save what it was before.",
        s.title
    )
}
/// Why nothing was changed.
pub fn fault(s: &Setting, why: &Fault) -> String {
    let title = s.title;
    match why {
        Fault::Unarmed => format!("{title} was not changed: this is a test."),
        Fault::NotHere(what) => format!("{title} was not changed: this PC does not have {what}."),
        Fault::Wrong(can) => format!("{title} was not changed. It can be {can}."),
        Fault::Which(_) => which(s),
        Fault::Refused => format!("{title} was not changed: Windows did not allow it."),
        Fault::Page => by_hand(s),
        Fault::Declined => format!("{title} was not changed: you said no."),
        Fault::Stopped => format!("{title} was not changed: stopped."),
        Fault::Failed(_) => format!("{title} was not changed: Windows did not do it."),
    }
}
pub fn by_hand(s: &Setting) -> String {
    format!(
        "You can change {} on this page. Sable changed nothing.",
        s.title
    )
}
/// Protection, accounts and passwords.
pub fn never(s: &Setting) -> String {
    format!(
        "Sable does not change {}. This is the page for it.",
        s.title
    )
}
pub fn newer(s: &Setting) -> String {
    format!("{} needs a newer Windows. Nothing was changed.", s.title)
}
pub fn back(s: &Setting, v: Option<&Value>) -> String {
    if let Some(v) = v.filter(|v| later(s, v).is_some()) {
        return changed(s, v);
    }
    match v {
        Some(v) => format!("{} is {} again.", s.title, shown(s, v)),
        None => format!("{} is as it was before.", s.title),
    }
}
/// Somebody changed it since.
pub fn theirs(s: &Setting) -> String {
    format!("{} was changed since then. Sable left it alone.", s.title)
}
pub fn nothing_to_undo() -> String {
    "There is no change to undo.".into()
}

/// The answers that are only read.
pub mod fact {
    use super::time;
    pub fn battery(charge: u8, charging: bool, plugged: bool, left: Option<u32>) -> String {
        let how = match (charging, plugged, left) {
            (true, ..) => ", charging".into(),
            (_, true, _) => ", plugged in".into(),
            (.., Some(seconds)) => format!(", about {} left", time(seconds / 60)),
            _ => String::new(),
        };
        format!("Battery: {charge}%{how}.")
    }
    pub fn address(address: &str) -> String {
        format!("Your IP address is {address}. It is the one inside your own network.")
    }
    pub fn space(drives: &[(String, String, String)]) -> String {
        let one =
            |(drive, free, all): &(String, String, String)| format!("{drive} {free} free of {all}");
        format!("{}.", drives.iter().map(one).collect::<Vec<_>>().join(", "))
    }
    pub fn memory(used: &str, all: &str, percent: u32) -> String {
        format!("Memory: {used} of {all} in use ({percent}%).")
    }
    pub fn version(name: &str, release: &str, build: &str) -> String {
        format!("{name}, version {release}, build {build}.")
    }
    pub fn devices(names: &[String]) -> String {
        match names {
            [] => "Sable sees no USB devices.".into(),
            names => format!("Plugged in: {}.", names.join(", ")),
        }
    }
    pub fn internet(on: bool) -> String {
        if on {
            "You are online."
        } else {
            "This PC has no internet connection."
        }
        .into()
    }
    pub fn wifi(name: Option<&str>) -> String {
        match name {
            Some(name) => format!("You are on the Wi-Fi network {name}."),
            None => "This PC is not on Wi-Fi.".into(),
        }
    }
    pub fn restart(needed: bool) -> String {
        if needed {
            "Windows waits for a restart."
        } else {
            "No restart is needed."
        }
        .into()
    }
    pub fn apps(count: usize) -> String {
        format!("{count} apps are installed.")
    }
    pub fn name(name: &str) -> String {
        format!("This PC is called {name}.")
    }
    pub fn processor(name: &str) -> String {
        format!("Processor: {name}.")
    }
    pub fn uptime(minutes: u32) -> String {
        format!("Windows has been running for {}.", time(minutes))
    }
    pub fn may(what: &str, yes: bool) -> String {
        if yes {
            format!("Sable may use the {what}.")
        } else {
            format!("Windows does not let Sable use the {what}.")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_time_is_said_like_on_a_clock() {
        for (minutes, says) in [
            (0, "less than a minute"),
            (1, "1 minute"),
            (45, "45 minutes"),
            (60, "1 hour"),
            (90, "1 hour 30 minutes"),
            (24 * 60 * 2 + 60, "2 days 1 hour"),
        ] {
            assert_eq!(time(minutes), says);
        }
    }
    /// "Not changed" is said for every fault, and "is now" for none.
    #[test]
    fn a_fault_never_sounds_like_a_change() {
        let s = setting("dark_mode").unwrap();
        for why in [
            Fault::Unarmed,
            Fault::NotHere("it"),
            Fault::Wrong("1 to 2".into()),
            Fault::Refused,
            Fault::Page,
            Fault::Declined,
            Fault::Stopped,
            Fault::Failed(5),
        ] {
            let says = fault(s, &why);
            assert!(
                says.contains("not changed") || says.contains("changed nothing"),
                "{says}"
            );
            assert!(!says.contains("is now"), "{says}");
        }
    }
}
