//! Which name of a player somebody means, found on this PC and without a
//! model. What they said was heard by a machine, so it is held against the
//! names by its letters and by its sound: "jim" is the list "Gym". One name
//! that fits better than the others is taken. Where some fit alike the person
//! is asked, and where none does nobody guesses.

/// From here on a name fits, and names so close to the best fit as well.
const FITS: f32 = 0.72;
const ALIKE: f32 = 0.06;
/// The most that anybody is asked about at once.
const MOST: usize = 3;
/// How much less a version fits that nobody has asked for.
const OTHER: f32 = 0.3;
/// So many rows further down, a song of the same name by somebody else is not
/// what most people mean by it: players show the known one first.
const FURTHER: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fit {
    One(usize),
    /// These fit alike, or the only ones there are other versions.
    Few(Vec<usize>),
    None,
}
/// A song or an album as a player shows it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tune<'a> {
    pub title: &'a str,
    /// Empty where the player does not say.
    pub by: &'a str,
}

/// Small letters without accents. An apostrophe parts no word.
fn words(text: &str) -> Vec<String> {
    let text = text.replace(['\'', '’'], "");
    text.split(|c: char| !c.is_alphanumeric())
        .map(|w| search::fold(w).to_string())
        .filter(|w| !w.is_empty())
        .collect()
}
/// "Twenty twenty five" is 2025: a year is heard as words or as a number.
fn years(words: Vec<String>) -> Vec<String> {
    const DIGITS: [&str; 10] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
    ];
    let mut out = vec![];
    let mut at = 0;
    while at < words.len() {
        if words[at] != "twenty" || words.get(at + 1).is_none_or(|w| w != "twenty") {
            out.push(words[at].clone());
            at += 1;
            continue;
        }
        let digit = words
            .get(at + 2)
            .and_then(|w| DIGITS.iter().position(|d| d == w));
        out.push(format!("202{}", digit.unwrap_or(0)));
        at += 2 + digit.iter().count()
    }
    out
}
/// Without the words people put round a name, while something is left.
fn core(text: &str) -> Vec<String> {
    let small = |w: &String| {
        matches!(
            w.as_str(),
            "my" | "the" | "a" | "some" | "called" | "named" | "please"
        )
    };
    let kind = |w: &String| {
        matches!(
            w.as_str(),
            "playlist" | "playlists" | "song" | "songs" | "music"
        )
    };
    let without = |all: Vec<String>, around: &dyn Fn(&String) -> bool| {
        let rest: Vec<String> = all.iter().filter(|w| !around(w)).cloned().collect();
        if rest.is_empty() {
            all
        } else {
            rest
        }
    };
    without(without(years(words(text)), &small), &kind)
}
/// A rough key of how a word sounds: jim and gym, fone and phone.
fn sound(word: &str) -> String {
    let word = match word.strip_suffix('e') {
        Some(rest) if word.len() > 3 => rest,
        _ => word,
    };
    let mut word = word.to_owned();
    for (written, heard) in [
        ("ph", "f"),
        ("ck", "k"),
        ("ght", "t"),
        ("gh", "g"),
        ("wr", "r"),
        ("kn", "n"),
        // A "w" behind a vowel only makes it longer: blew and blue.
        ("aw", "a"),
        ("ew", "e"),
        ("ow", "o"),
    ] {
        word = word.replace(written, heard)
    }
    let letters: Vec<char> = word.chars().collect();
    let mut out = String::new();
    for (i, &c) in letters.iter().enumerate() {
        let soft = matches!(letters.get(i + 1), Some('e' | 'i' | 'y'));
        let heard = match c {
            'g' if soft => 'j',
            'c' if soft => 's',
            'c' | 'q' => 'k',
            'z' => 's',
            'a' | 'e' | 'i' | 'o' | 'u' | 'y' => '*',
            'h' if i > 0 => continue,
            c => c,
        };
        if !out.ends_with(heard) {
            out.push(heard)
        }
    }
    out
}
/// How many letters have to change to make one word the other.
fn apart(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for j in 0..b.len() {
            let above = row[j + 1];
            row[j + 1] = (corner + usize::from(x != b[j]))
                .min(row[j] + 1)
                .min(above + 1);
            corner = above
        }
    }
    row[b.len()]
}
fn near(a: &str, b: &str) -> f32 {
    if a == b {
        return 1.;
    }
    let (x, y) = (a.chars().count(), b.chars().count());
    let most = x.max(y);
    if x.abs_diff(y) * 10 > most * 4 {
        return 0.;
    }
    let same = 1. - apart(a, b) as f32 / most as f32;
    if most >= 3 && sound(a) == sound(b) {
        same.max(0.85)
    } else if same >= 0.7 {
        same * 0.95
    } else {
        0.
    }
}
/// How well words fit a name, up to one.
fn score(said: &[String], name: &[String]) -> f32 {
    if said.is_empty() || name.is_empty() {
        return 0.;
    }
    let (whole, all) = (said.concat(), name.concat());
    if whole == all {
        return 1.;
    }
    if whole.chars().count() > 3 && all.starts_with(&whole) {
        return 0.75 + 0.25 * whole.len() as f32 / all.len() as f32;
    }
    let best = |a: &String, of: &[String]| of.iter().map(|b| near(a, b)).fold(0., f32::max);
    let mean = |of: &[String], against: &[String]| {
        of.iter().map(|a| best(a, against)).sum::<f32>() / of.len() as f32
    };
    mean(said, name) * 0.75 + mean(name, said) * 0.25
}

/// A list, an artist or a player by what somebody calls it.
pub fn name(said: &str, all: &[&str]) -> Fit {
    let said = core(said);
    let fits = |(i, name): (usize, &&str)| (score(&said, &core(name)), i);
    close(all.iter().enumerate().map(fits).collect())
}
fn close(mut all: Vec<(f32, usize)>) -> Fit {
    all.retain(|(fit, _)| *fit >= FITS);
    // Those that fit alike stay in the order of the player.
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    let Some((best, first)) = all.first().copied() else {
        return Fit::None;
    };
    let alike = all.iter().take_while(|(fit, _)| best - fit < ALIKE);
    let alike: Vec<usize> = alike.take(MOST).map(|(_, i)| *i).collect();
    match alike.len() {
        1 => Fit::One(first),
        _ => Fit::Few(alike),
    }
}

/// Words behind a title that make it another recording.
const VERSIONS: &[&str] = &[
    "live",
    "vivo",
    "remix",
    "remixed",
    "mix",
    "rework",
    "bootleg",
    "mashup",
    "medley",
    "acoustic",
    "akustik",
    "acoustique",
    "acustico",
    "acustica",
    "unplugged",
    "stripped",
    "session",
    "sessions",
    "instrumental",
    "karaoke",
    "cover",
    "tribute",
    "demo",
    "slowed",
    "sped",
    "nightcore",
    "reverb",
    "8d",
    "extended",
    "orchestral",
    "lullaby",
    "acapella",
    "cappella",
    "rerecorded",
];
fn version(word: &str) -> bool {
    VERSIONS.contains(&word)
}
/// The same in the name of who made it, where it is no part of a band's name.
fn makes_copies(word: &str) -> bool {
    matches!(
        word,
        "karaoke" | "tribute" | "cover" | "covers" | "lullaby" | "nightcore" | "8d"
    )
}
/// The title itself, and what stands behind it: "(Live)", "- 2011 Remaster".
/// Who sings along, a remaster and "Deluxe Edition" make it no other song.
struct Title {
    base: Vec<String>,
    all: Vec<String>,
    versions: Vec<String>,
}
fn title(text: &str) -> Title {
    let behind = ["(", "[", "（", " - ", " – ", " — "];
    let at = behind.iter().filter_map(|b| text.find(b)).min();
    let (base, rest) = text.split_at(at.unwrap_or(text.len()));
    let (base, rest) = match words(base).is_empty() {
        true => (text, ""),
        false => (base, rest),
    };
    Title {
        base: core(base),
        all: core(text),
        versions: words(rest).into_iter().filter(|w| version(w)).collect(),
    }
}
/// How well an artist fits, of whom several can stand in one line.
fn artist(said: &str, by: &str) -> f32 {
    let said = core(said);
    let parts = by.split([',', '&', '/', ';']);
    let parts = parts.flat_map(|p| p.split(" feat"));
    let parts = parts.flat_map(|p| p.split(" and "));
    let whole = std::iter::once(by);
    let fits = whole.chain(parts).map(|part| score(&said, &core(part)));
    fits.fold(0., f32::max)
}

/// A song or an album by its title. The plain one is meant, unless the words
/// ask for another version.
pub fn tune(said: &str, by: Option<&str>, all: &[Tune]) -> Fit {
    let whole = core(said);
    let asked: Vec<&String> = whole.iter().filter(|w| version(w)).collect();
    let rest: Vec<String> = whole
        .iter()
        .filter(|w| !version(w) && !matches!(w.as_str(), "version" | "of"))
        .cloned()
        .collect();
    // How well it fits, whether it is another version than was asked for,
    // and which song it is, whatever it stands on.
    let mut fits: Vec<(f32, bool, usize, String)> = vec![];
    for (i, tune) in all.iter().enumerate() {
        let mut title = title(tune.title);
        let copies = words(tune.by).into_iter().filter(|w| makes_copies(w));
        // Who asks for them by their name means them.
        title.versions.extend(copies.filter(|_| by.is_none()));
        let is = |w: &&String| title.versions.contains(w);
        let (fit, other) = if !asked.is_empty() && asked.iter().any(is) {
            (
                score(&rest, &title.base).max(score(&whole, &title.all)),
                false,
            )
        } else {
            let fit = score(&whole, &title.base).max(score(&whole, &title.all));
            // "Live Forever" has the word in its name.
            let none = !asked.is_empty() && !asked.iter().any(|w| title.all.contains(w));
            let other = !title.versions.is_empty() || none;
            (fit - if other { OTHER } else { 0. }, other)
        };
        let whose = match by {
            Some(by) if !tune.by.is_empty() => artist(by, tune.by),
            _ => FITS,
        };
        // Another version is worth a question, however well its name fits.
        if whose >= FITS && fit >= FITS - if other { OTHER } else { 0. } {
            let of = format!("{} {}", title.base.concat(), words(tune.by).concat());
            fits.push((fit, other, i, of))
        }
    }
    if fits.iter().any(|f| !f.1) {
        fits.retain(|f| !f.1)
    }
    fits.sort_by(|a, b| b.0.total_cmp(&a.0));
    let Some(best) = fits.first().cloned() else {
        return Fit::None;
    };
    // The same song on another album is no other song, but another version of
    // it is.
    let mut alike: Vec<(usize, String)> = vec![];
    for (fit, other, i, of) in fits {
        let known = !other && alike.iter().any(|(_, k)| *k == of);
        if best.0 - fit < ALIKE && !known {
            alike.push((i, of))
        }
    }
    let first = alike[0].0;
    if !best.1 && alike[1..].iter().all(|(i, _)| *i >= first + FURTHER) {
        return Fit::One(first);
    }
    Fit::Few(alike.into_iter().take(MOST).map(|(i, _)| i).collect())
}
/// Whether two titles by somebody are the same song, as a player writes them
/// in two places.
pub fn same(a: Tune, b: Tune) -> bool {
    let (x, y) = (title(a.title), title(b.title));
    let by =
        a.by.is_empty() || b.by.is_empty() || artist(a.by, b.by).max(artist(b.by, a.by)) >= FITS;
    by && x.versions == y.versions && x.base == y.base
}
/// Whether the words are about a list and no song: "my gym playlist".
pub fn is_list(said: &str) -> bool {
    words(said)
        .iter()
        .any(|w| matches!(w.as_str(), "playlist" | "playlists"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named<'a>(said: &str, all: &[&'a str]) -> Vec<&'a str> {
        match name(said, all) {
            Fit::One(i) => vec![all[i]],
            Fit::Few(few) => few.iter().map(|i| all[*i]).collect(),
            Fit::None => vec![],
        }
    }
    #[test]
    fn a_list_is_found_as_people_say_and_machines_hear_it() {
        let lists = [
            "Gym",
            "Gym 2025",
            "Road Trip",
            "Chill Evening",
            "Workout Hits",
            "Sunday Morning",
            "Party Mix",
            "Party 90s",
            "Naïve Nights",
            "K-Pop",
        ];
        for (said, found) in [
            ("my gym playlist", &["Gym"][..]),
            ("jim", &["Gym"]),
            ("gym twenty twenty five", &["Gym 2025"]),
            ("gym 2025", &["Gym 2025"]),
            ("the road trip playlist", &["Road Trip"]),
            ("rode trip", &["Road Trip"]),
            ("chill", &["Chill Evening"]),
            ("workout", &["Workout Hits"]),
            ("work out", &["Workout Hits"]),
            ("party", &["Party Mix", "Party 90s"]),
            ("sunday mornings", &["Sunday Morning"]),
            ("kpop", &["K-Pop"]),
            ("k pop", &["K-Pop"]),
            ("naive nights", &["Naïve Nights"]),
            ("running", &[]),
            ("sleep", &[]),
            ("", &[]),
            ("?!", &[]),
        ] {
            assert_eq!(named(said, &lists), found, "{said}");
        }
        // One that is there twice is asked about, and one called "Music" can
        // still be named.
        assert_eq!(named("gym", &["Gym", "Rock", "Gym"]), ["Gym", "Gym"]);
        assert_eq!(named("my music", &["Music", "Gym"]), ["Music"]);
        assert_eq!(named("ランニング", &["ランニング", "通勤"]), ["ランニング"]);
    }

    const ALL: [Tune; 9] = [
        song("Blue Harbour (Live at the Pier)", "The Lanterns"),
        song("Blue Harbour - 2011 Remaster", "The Lanterns"),
        song("Blue Harbour", "The Lanterns"),
        song("Blue Harbour (Club Remix)", "The Lanterns & Kito"),
        song("Live Forever", "Ada Quill"),
        song("Paper Moon", "Ada Quill"),
        song("Paper Moon", "The Lanterns"),
        song("Quiet Engine (Karaoke Version)", "Sing Along"),
        song("Don’t Stop (feat. Kito)", "Ada Quill"),
    ];
    const fn song(title: &'static str, by: &'static str) -> Tune<'static> {
        Tune { title, by }
    }
    #[test]
    fn the_plain_song_is_meant_unless_the_words_ask_for_another() {
        for (said, by, fit) in [
            // A remaster is the song itself, and the first of them is taken.
            ("blue harbour", Some("the lanterns"), Fit::One(1)),
            ("blue harbor", Some("lanterns"), Fit::One(1)),
            ("blue harbour live", Some("the lanterns"), Fit::One(0)),
            ("the live version of blue harbour", None, Fit::One(0)),
            ("blue harbour club remix", None, Fit::One(3)),
            ("blue harbour remix", Some("kito"), Fit::One(3)),
            ("live forever", None, Fit::One(4)),
            ("dont stop", None, Fit::One(8)),
            // Two people have made one, and stand beside each other.
            ("paper moon", None, Fit::Few(vec![5, 6])),
            ("paper moon", Some("ada quill"), Fit::One(5)),
            // Nobody has asked for a karaoke version, and it is all there is.
            ("quiet engine", None, Fit::Few(vec![7])),
            ("quiet engine karaoke", None, Fit::One(7)),
            // As a machine writes down what it hears.
            ("blew harbor", None, Fit::One(1)),
            // No version like that, so the plain one is not what was meant.
            ("paper moon acoustic", Some("ada quill"), Fit::Few(vec![5])),
            ("blue harbour", Some("somebody else"), Fit::None),
            ("silver engine", None, Fit::None),
            ("", None, Fit::None),
        ] {
            assert_eq!(tune(said, by, &ALL), fit, "{said} by {by:?}");
        }
    }
    #[test]
    fn a_namesake_far_down_is_not_asked_about() {
        let mut all = vec![song("Paper Moon", "Ada Quill")];
        all.extend((0..4).map(|_| song("Other", "Somebody")));
        all.push(song("Paper Moon", "The Cover Band"));
        assert_eq!(tune("paper moon", None, &all), Fit::One(0));
        // Nor is one who only sings after others, wherever that stands.
        let kings = song("Paper Moon", "Karaoke Kings");
        let both = [kings, song("Paper Moon", "Ada Quill")];
        assert_eq!(tune("paper moon", None, &both), Fit::One(1));
        assert_eq!(
            tune("paper moon", Some("karaoke kings"), &both),
            Fit::One(0)
        );
    }
    #[test]
    fn one_song_is_itself_in_two_places() {
        let one = song("Blue Harbour", "The Lanterns");
        for (title, by, is) in [
            ("Blue Harbour", "The Lanterns", true),
            ("Blue Harbour - 2011 Remaster", "The Lanterns & Kito", true),
            ("Blue Harbour", "", true),
            ("Blue Harbour (Live)", "The Lanterns", false),
            ("Blue Harbour", "Ada Quill", false),
            ("Blue", "The Lanterns", false),
        ] {
            assert_eq!(same(one, Tune { title, by }), is, "{title} by {by}");
        }
        assert!(is_list("my gym playlist") && !is_list("gym"));
    }
    #[test]
    fn a_big_library_takes_no_time() {
        let names: Vec<String> = (0..10_000)
            .map(|i| {
                let colour = ["Blue", "Silent", "Golden", "Broken", "Electric"][i % 5];
                let thing = ["River", "Mirror", "Summer", "Engine"][i / 5 % 4];
                format!("{colour} {thing} {i}")
            })
            .collect();
        let all: Vec<&str> = names.iter().map(String::as_str).collect();
        let start = std::time::Instant::now();
        assert_eq!(named("silent mirror 4206", &all), ["Silent Mirror 4206"]);
        // 40 ms in a release build, on a quiet PC.
        let took = start.elapsed();
        assert!(took < std::time::Duration::from_secs(5), "{took:?}");
    }
}
