//! The apps of this PC by what people call them. One resolver for everything
//! that names one: opening, closing, windows, sound and players.
//!
//! Nothing here leaves the PC, and nothing is sent to a model.
use crate::{
    desktop::app_key as key,
    task::frame::{foreign, sounds_like},
};
use platform_win::discovery::{self, Application};
use std::{collections::HashSet, path::Path};

pub fn norm_path(path: &str) -> String {
    path.trim()
        .trim_matches('"')
        .trim_start_matches(r"\\?\")
        .replace('/', r"\")
        .to_lowercase()
}
pub fn exe_stem(path: &str) -> &str {
    Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
}
pub fn effective_exe_stem(app: &Application) -> String {
    if let Some(sq) = discovery::squirrel_target(&app.target, &app.args) {
        return exe_stem(&sq).to_lowercase();
    }
    let path = Path::new(&app.executable);
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    {
        exe_stem(&app.executable).to_lowercase()
    } else {
        String::new()
    }
}
pub fn known_app_keys(apps: &[Application]) -> HashSet<String> {
    let mut keys = HashSet::new();
    for a in apps {
        keys.extend([key(&a.name), key(&effective_exe_stem(a))]);
    }
    keys.remove("");
    keys
}
pub fn matches_app(query: &str, name: &str, exe: &str) -> bool {
    let q = key(query);
    !q.is_empty() && (q == key(name) || key(exe_stem(exe)) == q)
}
/// The key of the program behind an entry, where the entry stands for it. A
/// shortcut that hands its program something to do is known by its own name
/// alone: one for `python.exe tool.py` is not Python.
fn program_key(app: &Application) -> String {
    if !app.args.trim().is_empty() && discovery::squirrel_target(&app.target, &app.args).is_none() {
        return String::new();
    }
    key(&effective_exe_stem(app))
}
pub fn matches_inventory_app(query: &str, app: &Application) -> bool {
    let q = key(query);
    !q.is_empty() && (q == key(&app.name) || q == program_key(app))
}
/// How little an entry says about the app it opens. Windows keeps the last
/// two for the Run box, under the bare name of a file.
fn vagueness(a: &Application) -> u8 {
    match a.source {
        "App Paths" => 1,
        "Alias" => 2,
        "Folder" => 3,
        _ => 0,
    }
}
/// The package an app or a program came in, from its id or from where
/// Windows keeps it: `…\WindowsApps\Name_1.2.0.0_x64__hash\…` holds the
/// files, `…\WindowsApps\Name_hash\…` the ways in.
pub fn package_family(aumid: &str, path: &str) -> Option<String> {
    if let Some((family, _)) = aumid.split_once('!') {
        return Some(family.to_lowercase());
    }
    let path = norm_path(path);
    let (folder, _) = path.split_once(r"\windowsapps\")?.1.split_once('\\')?;
    let (name, _) = folder.split_once('_')?;
    let (_, hash) = folder.rsplit_once('_')?;
    Some(format!("{name}_{hash}"))
}
/// Canonical `(install_root, exe_filename)` for a Squirrel application, whether
/// represented by its `Update.exe --processStart <exe>` shortcut or its running
/// `<install_root>\app-<ver>\<exe>` executable.
pub fn squirrel_identity(target: &str, args: &str, executable: &str) -> Option<(String, String)> {
    if let Some(sq) = discovery::squirrel_target(target, args) {
        let root = Path::new(target)
            .parent()
            .map(|p| norm_path(&p.to_string_lossy()))
            .filter(|s| !s.is_empty())?;
        return Some((root, sq.to_lowercase()));
    }
    let exe_path = Path::new(executable);
    let file = exe_path.file_name()?.to_str()?.to_lowercase();
    if !file.ends_with(".exe") {
        return None;
    }
    let version_dir = exe_path.parent()?;
    let version_name = version_dir.file_name()?.to_str()?.to_ascii_lowercase();
    let rest = version_name.strip_prefix("app-")?;
    if !rest.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        return None;
    }
    let root = version_dir
        .parent()
        .map(|p| norm_path(&p.to_string_lossy()))
        .filter(|s| !s.is_empty())?;
    Some((root, file))
}
/// Whether two entries of one name open the same app.
fn same_app(a: &Application, b: &Application) -> bool {
    if !a.aumid.is_empty() && !b.aumid.is_empty() {
        return a.aumid.eq_ignore_ascii_case(&b.aumid);
    }
    let family = |a: &Application| package_family(&a.aumid, &a.executable);
    if let (Some(a), Some(b)) = (family(a), family(b)) {
        return a == b;
    }
    let squirrel = |a: &Application| squirrel_identity(&a.target, &a.args, &a.executable);
    if let (Some(a), Some(b)) = (squirrel(a), squirrel(b)) {
        return a == b;
    }
    if a.executable.is_empty() || norm_path(&a.executable) != norm_path(&b.executable) {
        return a.id == b.id;
    }
    // One program with two different things to do is two apps.
    let (a, b) = (a.args.trim(), b.args.trim());
    a.is_empty() || b.is_empty() || a.eq_ignore_ascii_case(b)
}
/// All entries Windows has of one app, the one to open first.
pub type Entries<'a> = Vec<&'a Application>;

/// The apps a spoken name can mean, the entries of each together. One app is
/// one app, however often it is listed.
pub fn named<'a>(apps: &'a [Application], name: &str) -> Vec<Entries<'a>> {
    let q = key(name);
    let found = apps.iter().filter(|a| matches_inventory_app(name, a));
    grouped(found.collect(), |a| key(&a.name) == q)
}
fn grouped<'a>(mut found: Entries<'a>, by_name: impl Fn(&Application) -> bool) -> Vec<Entries<'a>> {
    found.sort_by_key(|a| (vagueness(a), !by_name(a)));
    let mut all: Vec<Entries> = vec![];
    for a in found {
        if let Some(app) = all.iter_mut().find(|g| g.iter().any(|b| same_app(a, b))) {
            app.push(a)
        } else if all.first().is_none_or(|g| vagueness(g[0]) >= vagueness(a)) {
            all.push(vec![a])
        } else if let [app] = all.as_mut_slice() {
            // A bare file name beside the app that goes by it. Its windows,
            // if it has any, are that app's.
            app.push(a)
        }
    }
    // Called by its name goes before a program file that happens to be
    // called so.
    if all.iter().flatten().any(|a| by_name(a)) {
        all.retain(|g| g.iter().any(|a| by_name(a)))
    }
    for app in &mut all {
        app.sort_by_key(|a| {
            (
                a.windows.is_empty(),
                vagueness(a),
                a.source == discovery::RUNNING,
                !by_name(a),
                !a.args.trim().is_empty(),
            )
        })
    }
    all
}
/// What to call each of several apps so that the name leads to it alone. Two
/// that are written alike are told apart by where they come from.
pub fn labels(apps: &[Entries]) -> Vec<String> {
    let name = |app: &Entries| app[0].name.clone();
    apps.iter()
        .map(|app| {
            let mine = name(app);
            if apps.iter().filter(|other| name(other) == mine).count() < 2 {
                return mine;
            }
            let from = if app.iter().any(|a| !a.aumid.is_empty()) {
                "Store".to_owned()
            } else {
                let folder = Path::new(&app[0].executable).parent();
                folder
                    .and_then(|f| f.file_name())
                    .map_or(app[0].source.to_owned(), |f| {
                        f.to_string_lossy().into_owned()
                    })
            };
            let own = app[0].args.trim();
            if own.is_empty() {
                format!("{mine} ({from})")
            } else {
                format!("{mine} ({from}, {own})")
            }
        })
        .collect()
}
/// The one app of a name with all its entries, nothing where there is none,
/// or what to call those that share it.
pub fn one<'a>(apps: &'a [Application], name: &str) -> Result<Option<Entries<'a>>, Vec<String>> {
    let of = |mut all: Vec<Entries<'a>>| {
        let called = labels(&all);
        if let Some(i) = called.iter().position(|l| l == name) {
            return Ok(Some(all.swap_remove(i)));
        }
        match all.len() {
            0 | 1 => Ok(all.pop()),
            _ => Err(called),
        }
    };
    match of(named(apps, name)) {
        // "Spotify (Store)": what it was called when the person was asked.
        Ok(None) => match name.split_once(" (") {
            Some((plain, _)) => of(named(apps, plain)),
            None => Ok(None),
        },
        found => found,
    }
}

/// Which apps a loose name may mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Among {
    /// Every installed one: a wrong guess opens something at worst.
    Installed,
    /// Every installed one by its name or whole words of it. No guess.
    Named,
    /// A guess only among those that run. Another one is known by its name
    /// or by how that begins, to say that it is not on.
    Running,
    /// No guess at all.
    Exactly,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    One(String),
    /// Several fit alike, and the person says which.
    Several(Vec<String>),
    None,
}

/// The apps of this PC as a request can name them, made ready once for each
/// Ask.
#[derive(Clone, Debug, Default)]
pub struct Apps {
    all: Vec<Application>,
    known: Vec<Known>,
    keys: HashSet<String>,
}
#[derive(Clone, Debug)]
struct Known {
    name: String,
    program: String,
    /// The name in small letters, whole and in its words.
    plain: String,
    words: Vec<String>,
    running: bool,
}
fn words(name: &str) -> Vec<String> {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}
/// Words that stand in many names and mean no app by themselves.
const COMMON: &[&str] = &[
    "the",
    "a",
    "my",
    "new",
    "app",
    "apps",
    "pro",
    "game",
    "games",
    "launcher",
    "microsoft",
    "windows",
    "google",
    "adobe",
    "desktop",
    "file",
    "files",
    "folder",
    "player",
    "media",
    "studio",
    "server",
    "manager",
    "tool",
    "tools",
    "help",
    "uninstall",
    "setup",
    "update",
    "web",
    "website",
    "online",
    "home",
    "start",
    "control",
    "panel",
    "music",
    "video",
    "photo",
    "sound",
    "audio",
    "documentation",
    "manual",
    "support",
    "service",
    "system",
    "computer",
    "pc",
    "center",
    "editor",
    "viewer",
    "x64",
    "x86",
    "and",
    "of",
    "for",
    "to",
    "with",
    "on",
    "in",
    "bluetooth",
    "wifi",
    "network",
    "screen",
    "display",
    "mouse",
    "keyboard",
    "settings",
    "options",
    "command",
    "prompt",
    "user",
    "data",
    "remote",
    "connection",
    "live",
    "voice",
    "text",
    "note",
    "notes",
    "document",
    "documents",
    "browser",
    "power",
    "time",
    "world",
    "test",
];

/// The words of a name that can stand for the whole of it: "Photoshop".
pub(crate) fn telling(name: &str) -> impl Iterator<Item = String> {
    let all = words(name).into_iter();
    all.filter(|w| w.chars().count() > 3 && !COMMON.contains(&w.as_str()))
}

impl Apps {
    /// `running` are the names of the programs that run now, for those that
    /// have no window.
    pub fn new(all: Vec<Application>, running: &[String]) -> Self {
        let running: HashSet<String> = running.iter().map(|s| key(s)).collect();
        let known = all
            .iter()
            .map(|a| {
                let program = program_key(a);
                let words = words(&a.name);
                Known {
                    name: key(&a.name),
                    plain: words.concat(),
                    words,
                    running: !a.windows.is_empty()
                        || !program.is_empty() && running.contains(&program),
                    program,
                }
            })
            .collect();
        let mut keys = known_app_keys(&all);
        keys.extend(running);
        keys.remove("");
        Self { all, known, keys }
    }
    pub fn entries(&self) -> &[Application] {
        &self.all
    }
    /// The app a person means. The exact name goes first, then a beginning, a
    /// part of the name, one wrong letter, and what sounds the same.
    pub fn find(&self, said: &str, among: Among) -> Found {
        let q = key(said);
        if q.is_empty() || said.len() > 160 {
            return Found::None;
        }
        let exact = self.pick(|k| k.name == q || k.program == q);
        if !exact.is_empty() {
            return self.answer(exact, &q, usize::MAX);
        }
        // A name that was given to one of several, when the person was asked.
        if let Ok(Some(app)) = one(&self.all, said) {
            return Found::One(labels(&[app]).remove(0));
        }
        if among == Among::Exactly {
            return Found::None;
        }
        let fits = |k: &&Known| among != Among::Running || k.running;
        let said = words(said);
        let telling = |w: &String| !COMMON.contains(&w.as_str()) && w.chars().count() > 1;
        if !said.iter().any(telling) {
            return Found::None;
        }
        for part in [
            self.pick(|k| fits(&k) && k.words.starts_with(&said)),
            self.pick(|k| fits(&k) && k.words.windows(said.len()).any(|w| w == said)),
        ] {
            if !part.is_empty() {
                return self.answer(part, &q, 3);
            }
        }
        if among == Among::Named {
            return Found::None;
        }
        // From here on it is a guess, so it has to be the only one.
        let plain = said.concat();
        let long = plain.chars().count();
        for guess in [
            self.pick(|k| {
                let first = k.words.first().map_or("", |w| w.as_str());
                fits(&k) && long >= 4 && said.len() == 1 && first.starts_with(&plain)
            }),
            self.pick(|k| fits(&k) && long >= 5 && near(&plain, &k.plain)),
            self.pick(|k| fits(&k) && long >= 6 && sound(&plain) == sound(&k.plain)),
            // "Дискорд" and "디스코드", and "хром" for Google Chrome.
            self.pick(|k| {
                let word = |w: &String| w.len() > 3 && telling(w) && sounds_like(&plain, w);
                fits(&k)
                    && foreign(&plain)
                    && (sounds_like(&plain, &k.plain) || k.words.iter().any(word))
            }),
        ] {
            if !guess.is_empty() {
                return self.answer(guess, &q, 1);
            }
        }
        self.answer(self.pick(|k| k.words.starts_with(&said)), &q, 1)
    }
    fn pick(&self, fits: impl Fn(&Known) -> bool) -> Entries<'_> {
        let both = self.all.iter().zip(&self.known);
        both.filter(|(_, k)| fits(k)).map(|(a, _)| a).collect()
    }
    fn answer(&self, found: Entries<'_>, q: &str, most: usize) -> Found {
        let mut all = grouped(found, |a| key(&a.name) == q);
        // Of two that share a name the one that is open is meant.
        if all.len() > 1 {
            let mut open = all.iter().filter(|g| !g[0].windows.is_empty());
            if let (Some(one), None) = (open.next(), open.next()) {
                all = vec![one.clone()]
            }
        }
        match all.len() {
            0 => Found::None,
            1 => {
                // The label it has among all that share its name, or the next
                // look would find two again.
                let (name, id) = (&all[0][0].name, &all[0][0].id);
                let same = named(&self.all, name);
                let at = same.iter().position(|g| g.iter().any(|a| &a.id == id));
                let name = at.map_or(name.clone(), |i| labels(&same).swap_remove(i));
                Found::One(name)
            }
            n if n <= most => Found::Several(labels(&all)),
            _ => Found::None,
        }
    }
    /// Whether the app runs, with a window or without.
    pub fn runs(&self, name: &str) -> bool {
        let q = key(name);
        self.known
            .iter()
            .any(|k| k.running && (k.name == q || k.program == q))
    }
    /// The keys all apps go by, those that run and are not listed too.
    pub fn keys(&self) -> &HashSet<String> {
        &self.keys
    }
}
/// One letter more, one less, another one, or two that changed places.
fn near(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (a, b) = if a.len() > b.len() { (b, a) } else { (a, b) };
    // Nobody mishears how a name begins and gets the rest right.
    if b.len() - a.len() > 1 || a.len() < 4 || a.first() != b.first() {
        return false;
    }
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[same..], &b[same..]);
    match (a, b) {
        ([], _) => true,
        _ if a.len() < b.len() => a == &b[1..],
        _ => a[1..] == b[1..] || a.len() > 1 && a[0] == b[1] && a[1] == b[0] && a[2..] == b[2..],
    }
}
/// How a name sounds, roughly: "this cord" and "Discord" are one.
fn sound(plain: &str) -> String {
    let mut out = String::new();
    let mut rest = plain;
    while let Some(c) = rest.chars().next() {
        let (to, taken) = match c {
            't' if rest.starts_with("th") => ('d', 2),
            'p' if rest.starts_with("ph") => ('f', 2),
            'c' if rest.starts_with("ck") => ('k', 2),
            'c' | 'q' | 'k' => ('k', 1),
            'z' => ('s', 1),
            'e' if rest.starts_with("ee") || rest.starts_with("ea") => ('i', 2),
            'y' | 'i' => ('i', 1),
            'o' if rest.starts_with("oo") => ('u', 2),
            other => (other, other.len_utf8()),
        };
        if !out.ends_with(to) {
            out.push(to)
        }
        rest = &rest[taken..];
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn app(name: &str, exe: &str) -> Application {
        Application {
            id: format!("exe:{exe}"),
            name: name.into(),
            target: format!(r"C:\Apps\{name}\{exe}"),
            executable: format!(r"C:\Apps\{name}\{exe}").to_lowercase(),
            source: "Start Menu",
            ..Default::default()
        }
    }
    fn some() -> Apps {
        let list = [
            ("Discord", "Discord.exe"),
            ("Steam", "steam.exe"),
            ("Epic Games Launcher", "EpicGamesLauncher.exe"),
            ("Adobe Premiere Pro 2026", "Adobe Premiere Pro.exe"),
            ("Logitech G HUB", "lghub.exe"),
            ("Telegram Desktop", "Telegram.exe"),
            ("Bluetooth File Transfer", "fsquirt.exe"),
            ("Calculator", "CalculatorApp.exe"),
            ("Spotify", "Spotify.exe"),
            ("Sublime Text", "sublime_text.exe"),
            ("Sublime Merge", "sublime_merge.exe"),
        ];
        let all = list.iter().map(|(n, e)| app(n, e)).collect();
        Apps::new(all, &["Discord".into(), "Telegram".into()])
    }
    #[test]
    fn a_name_is_found_as_people_say_it() {
        let apps = some();
        for (said, name) in [
            ("discord", "Discord"),
            ("Discard", "Discord"),
            ("this cord", "Discord"),
            ("disc cord", "Discord"),
            ("Steem", "Steam"),
            ("Spot if i", "Spotify"),
            ("Epic", "Epic Games Launcher"),
            ("epic games", "Epic Games Launcher"),
            ("Premiere", "Adobe Premiere Pro 2026"),
            ("premiere pro", "Adobe Premiere Pro 2026"),
            ("G hub", "Logitech G HUB"),
            ("Telegram", "Telegram Desktop"),
            ("calc", "Calculator"),
        ] {
            assert_eq!(
                apps.find(said, Among::Installed),
                Found::One(name.into()),
                "{said}"
            );
        }
        // Ordinary words are no apps, even where a name has them in it.
        for said in [
            "Bluetooth",
            "games",
            "the desktop",
            "text",
            "file transfer protocol",
            "ended questions for an interview",
            "smoking tips",
            "motify",
            "the",
            "",
        ] {
            assert_eq!(apps.find(said, Among::Installed), Found::None, "{said}");
        }
        assert_eq!(
            apps.find("Sublime", Among::Installed),
            Found::Several(vec!["Sublime Text".into(), "Sublime Merge".into()])
        );
    }
    /// What closes is looked for among what runs. A guess never says that
    /// something else is meant.
    #[test]
    fn a_guess_at_what_to_close_is_one_that_runs() {
        let apps = some();
        let one = |s: &str| Found::One(s.into());
        assert_eq!(apps.find("Discard", Among::Running), one("Discord"));
        assert_eq!(apps.find("Steem", Among::Running), Found::None);
        assert_eq!(apps.find("transfer", Among::Running), Found::None);
        // By its own name it is known all the same, to say that it is not on.
        assert_eq!(apps.find("Steam", Among::Running), one("Steam"));
        let epic = one("Epic Games Launcher");
        assert_eq!(apps.find("Epic", Among::Running), epic);
        assert_eq!(apps.find("Epic", Among::Named), epic);
        assert_eq!(apps.find("Steem", Among::Named), Found::None);
        assert_eq!(apps.find("Discard", Among::Exactly), Found::None);
        assert!(apps.runs("Discord") && !apps.runs("Steam"));
    }
    #[test]
    fn two_apps_of_one_name_can_be_told_apart() {
        let store = Application {
            id: "msix:a".into(),
            name: "Spotify".into(),
            aumid: "spotifyab_hash!spotify".into(),
            source: "MSIX",
            ..Default::default()
        };
        let all = vec![store, app("Spotify", "Spotify.exe")];
        let names = one(&all, "Spotify").unwrap_err();
        assert_eq!(names, ["Spotify (Store)", "Spotify (spotify)"]);
        for (i, name) in names.iter().enumerate() {
            let app = one(&all, name).unwrap().unwrap();
            assert_eq!(app[0].id, all[i].id, "{name}");
        }
        let mut apps = Apps::new(all.clone(), &[]);
        assert_eq!(
            apps.find("Spotify", Among::Installed),
            Found::Several(names.clone())
        );
        // One of them is open: that is the one.
        apps.all[1].windows = vec![(1, 2)];
        let found = apps.find("Spotify", Among::Installed);
        assert_eq!(found, Found::One(names[1].clone()));
        assert!(one(&all, "Nothing").unwrap().is_none());
        assert!(one(&all, "Nothing (Store)").unwrap().is_none());
    }
}
