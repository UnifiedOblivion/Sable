//! Switches that every app has for itself: its notifications, and whether it
//! starts with Windows. The app is found by the name that was said, among
//! the entries Windows has, and never made up.
use super::registry as reg;
use super::*;
use windows::Win32::System::Registry::REG_BINARY;

/// The letters and digits alone, so that "Apple Music" is `AppleMusic`.
fn plain(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
/// How well an entry fits: the name itself, a part of it that stands alone,
/// or somewhere inside.
fn fit(entry: &str, said: &str) -> u8 {
    let (whole, said_plain) = (plain(entry), plain(said));
    if said_plain.is_empty() {
        return 0;
    }
    if whole == said_plain {
        return 3;
    }
    let mut parts = entry.split(|c: char| !c.is_alphanumeric());
    if parts.any(|p| plain(p) == said_plain) {
        return 2;
    }
    // Two letters are inside of nearly everything.
    u8::from(said_plain.chars().count() > 2 && whole.contains(&said_plain))
}
/// The one entry that was meant, or all that could have been.
pub fn one_of(all: Vec<String>, said: &str) -> Res<String> {
    let best = all.iter().map(|e| fit(e, said)).max().unwrap_or(0);
    let mut found: Vec<_> = all
        .into_iter()
        .filter(|e| best > 0 && fit(e, said) == best)
        .collect();
    match found.len() {
        0 => Err(Fault::NotHere("that name")),
        1 => Ok(found.remove(0)),
        _ => Err(Fault::Which(found)),
    }
}

enum What {
    Notifications,
    Startup,
}
pub struct PerApp(What);
const NOTIFICATIONS: &str = r"C\Notifications\Settings\";
const RUN: &str = r"C\Run\";
const FOLDER: &str = r"C\Explorer\StartupApproved\StartupFolder\";
const APPROVED: &str = r"C\Explorer\StartupApproved\Run\";
/// Every user's own. Only an administrator changes those, on the page.
const EVERYONE: [&str; 2] = [
    r"L\SOFTWARE\Microsoft\Windows\CurrentVersion\Run\",
    r"L\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run\",
];
const STORE: &str = r"U\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData\";

/// An entry: what people may call it, and the value that is its switch.
struct Entry {
    names: Vec<String>,
    path: String,
}
fn notifications() -> Vec<Entry> {
    reg::keys(NOTIFICATIONS)
        .into_iter()
        .map(|id| {
            let title = reg::text(&format!(
                r"U\Software\Classes\AppUserModelId\{id}\DisplayName"
            ));
            let mut names = vec![id.split(['!', '_']).next().unwrap_or(&id).to_owned()];
            names.extend(title.filter(|t| !t.starts_with('@')));
            Entry {
                path: format!(r"{NOTIFICATIONS}{id}\Enabled"),
                names,
            }
        })
        .collect()
}
/// The name of the program in a command line.
fn program(command: &str) -> Option<String> {
    let path = match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => {
            let end = command.to_ascii_lowercase().find(".exe")? + 4;
            &command[..end]
        }
    };
    let name = std::path::Path::new(path).file_stem()?;
    Some(name.to_string_lossy().into_owned())
}
fn startup() -> Vec<Entry> {
    let mut all: Vec<Entry> = reg::names(RUN)
        .into_iter()
        .map(|name| Entry {
            path: format!("{APPROVED}{name}"),
            names: [
                Some(name.clone()),
                reg::text(&format!("{RUN}{name}")).and_then(|c| program(&c)),
            ]
            .into_iter()
            .flatten()
            .collect(),
        })
        .collect();
    all.extend(reg::names(FOLDER).into_iter().map(|name| Entry {
        names: vec![name.trim_end_matches(".lnk").to_owned()],
        path: format!("{FOLDER}{name}"),
    }));
    for package in reg::keys(STORE) {
        let name = package.split('_').next().unwrap_or(&package).to_owned();
        for task in reg::keys(&format!(r"{STORE}{package}\")) {
            let path = format!(r"{STORE}{package}\{task}\State");
            if reg::number(&path).is_some() {
                all.push(Entry {
                    names: vec![name.clone()],
                    path,
                })
            }
        }
    }
    all
}
impl PerApp {
    pub fn of(what: &str) -> Option<Self> {
        Some(Self(match what {
            "notifications" => What::Notifications,
            "startup" => What::Startup,
            _ => return None,
        }))
    }
    fn find(&self, said: &str) -> Res<String> {
        let all = match self.0 {
            What::Notifications => notifications(),
            What::Startup => startup(),
        };
        let score = |e: &Entry| e.names.iter().map(|n| fit(n, said)).max().unwrap_or(0);
        let best = all.iter().map(score).max().unwrap_or(0);
        let mut found: Vec<_> = all
            .iter()
            .filter(|e| best > 0 && score(e) == best)
            .collect();
        found.dedup_by(|a, b| a.path == b.path);
        match found[..] {
            [] => {
                let everyone = EVERYONE.iter().flat_map(|k| reg::names(k));
                if matches!(self.0, What::Startup)
                    && everyone.into_iter().any(|n| fit(&n, said) > 0)
                {
                    return Err(Fault::Refused);
                }
                Err(Fault::NotHere("that app in this list"))
            }
            [one] => Ok(one.path.clone()),
            _ => Err(Fault::Which(
                found
                    .iter()
                    .filter_map(|e| e.names.last().cloned())
                    .collect(),
            )),
        }
    }
    fn of_path(path: &str) -> Res<String> {
        let value = reg::raw(path)?.map(|(_, b)| b.iter().map(|b| format!("{b:02x}")).collect());
        Ok(format!(
            "{path}\n{}",
            value.unwrap_or(reg::ABSENT.to_owned())
        ))
    }
    /// A store app counts its states. The others have twelve bytes.
    fn is_store(path: &str) -> bool {
        path.starts_with(STORE)
    }
}
fn bytes(hex: &str) -> Res<Vec<u8>> {
    let pairs = hex.as_bytes().as_chunks::<2>();
    if !pairs.1.is_empty() {
        return Err(Fault::Page);
    }
    pairs
        .0
        .iter()
        .map(|p| {
            std::str::from_utf8(p)
                .ok()
                .and_then(|p| u8::from_str_radix(p, 16).ok())
                .ok_or(Fault::Page)
        })
        .collect()
}
impl Door for PerApp {
    fn read(&self, want: Option<&Value>) -> Res<String> {
        match want {
            Some(Value::App(name, _)) => Self::of_path(&self.find(name)?),
            // Named without an app: the page has the whole list.
            _ => Err(Fault::Page),
        }
    }
    fn again(&self, like: &str) -> Res<String> {
        Self::of_path(like.split('\n').next().unwrap_or_default())
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let (path, value) = state.split_once('\n').ok_or(Fault::Page)?;
        let ours = [NOTIFICATIONS, APPROVED, FOLDER, STORE];
        if !ours.iter().any(|p| path.starts_with(p)) {
            return Err(Fault::Page);
        }
        if value == reg::ABSENT {
            return reg::set_raw(path, None);
        }
        let value = bytes(value)?;
        if path.starts_with(APPROVED) || path.starts_with(FOLDER) {
            reg::set_raw(path, Some((REG_BINARY.0, &value)))
        } else {
            let value = value.as_slice().try_into().map_err(|_| Fault::Page)?;
            reg::set_number(path, u32::from_le_bytes(value))
        }
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        let Value::App(_, on) = want else {
            return Err(Fault::Page);
        };
        let is = matches!(self.means(now), Some(Value::App(_, is)) if is == *on);
        if is {
            return Ok(now.into());
        }
        let path = now.split('\n').next().unwrap_or_default();
        Ok(format!(
            "{path}\n{}",
            match (&self.0, on) {
                (What::Notifications, true) => "01000000",
                (What::Notifications, false) => "00000000",
                (What::Startup, true) if Self::is_store(path) => "02000000",
                (What::Startup, false) if Self::is_store(path) => "01000000",
                (What::Startup, true) => "020000000000000000000000",
                // Windows writes the time it was turned off behind it, for
                // its own list. It reads the first number alone.
                (What::Startup, false) => "030000000000000000000000",
            }
        ))
    }
    fn means(&self, state: &str) -> Option<Value> {
        let (path, value) = state.split_once('\n')?;
        let on = match value {
            // Not in the list of those turned off, or on.
            reg::ABSENT => true,
            hex => {
                let first = *bytes(hex).ok()?.first()?;
                match self.0 {
                    What::Notifications => first != 0,
                    What::Startup if Self::is_store(path) => first == 2 || first == 4,
                    What::Startup => first & 1 == 0,
                }
            }
        };
        let name = path
            .trim_end_matches(r"\Enabled")
            .trim_end_matches(r"\State");
        Some(Value::App(name.rsplit('\\').next()?.into(), on))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_name_that_was_said_finds_one_entry() {
        let all = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let list = all(&[
            "com.squirrel.Discord.Discord",
            "Spotify",
            "AppleInc.AppleMusic",
            "Steam",
        ]);
        for (said, right) in [
            ("discord", 0),
            ("Spotify", 1),
            ("apple music", 2),
            ("steam", 3),
        ] {
            assert_eq!(one_of(list.clone(), said).unwrap(), list[right], "{said}");
        }
        assert!(matches!(
            one_of(list.clone(), "slack"),
            Err(Fault::NotHere(_))
        ));
        // A name of its own before one that only holds it.
        let two = all(&["SteamVR", "Steam"]);
        assert_eq!(one_of(two, "steam").unwrap(), "Steam");
        // Two that fit alike are asked about.
        let two = all(&["Microsoft Teams", "Microsoft Store"]);
        assert!(matches!(one_of(two, "microsoft"), Err(Fault::Which(v)) if v.len() == 2));
        assert!(one_of(all(&["Edge"]), "").is_err() && one_of(all(&["Edge"]), "e").is_err());
    }
    #[test]
    fn startup_and_notifications_mean_what_windows_writes() {
        let startup = PerApp::of("startup").unwrap();
        let state = |v: &str| format!("{APPROVED}Discord\n{v}");
        let is = |door: &PerApp, s: &str| match door.means(s) {
            Some(Value::App(name, on)) => (name, on),
            other => panic!("{other:?}"),
        };
        assert_eq!(is(&startup, &state("-")), ("Discord".into(), true));
        assert!(is(&startup, &state("020000000000000000000000")).1);
        assert!(is(&startup, &state("060000000000000000000000")).1);
        assert!(!is(&startup, &state("0300000011223344aabbccdd")).1);
        let off = Value::App("discord".into(), false);
        let to = startup.aim(&off, &state("-")).unwrap();
        assert!(!is(&startup, &to).1 && to.starts_with(APPROVED));
        // Off already, with its time: not touched.
        let now = state("0300000011223344aabbccdd");
        assert_eq!(startup.aim(&off, &now).unwrap(), now);
        let bell = PerApp::of("notifications").unwrap();
        let state = format!(r"{NOTIFICATIONS}Discord\Enabled{}-", '\n');
        assert_eq!(is(&bell, &state), ("Discord".into(), true));
        assert!(bell.aim(&off, &state).unwrap().ends_with("\n00000000"));
    }
    #[test]
    fn the_program_of_a_command_line() {
        let name = |c| program(c).unwrap_or_default();
        assert_eq!(
            name(r#""C:\Apps\Update.exe" --processStart Discord.exe"#),
            "Update"
        );
        assert_eq!(name(r"C:\Program Files\Steam\steam.exe -silent"), "steam");
        assert_eq!(program("no program"), None);
    }
    #[test]
    fn a_state_from_outside_leads_nowhere_else() {
        let door = PerApp::of("startup").unwrap();
        // Refused before that in a test, and by the list of places after it.
        assert_eq!(door.write("C\\Run\\Evil\n00"), Err(Fault::Unarmed));
        assert!(bytes("0").is_err() && bytes("zz").is_err());
        assert_eq!(bytes("02ff").unwrap(), [2, 255]);
    }
}
