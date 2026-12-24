//! The question before a step inside an app. It says what the yes is for: the
//! control and which of its name, the window by its title, and what stands in
//! the fields that Sable has filled there. The Notch has three lines for it
//! and ends a longer one without a word, so what does not fit is counted.
use platform_win::hands::{Asked, Risk, Twin, Work};

/// A field Sable has written into, and what is in it now. `None` where that
/// cannot be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Letter {
    pub field: String,
    pub wrote: String,
    pub now: Option<String>,
}

/// The lines of a question on the Notch, and the room of each in letters of
/// one em: 336 of its points, set in 14.
const ROWS: usize = 3;
const ROOM: f32 = 24.;
/// So many letters of a text are worth a shorter title.
const WORTH: usize = 40;

/// In the words of a window or a text nothing may end its own quotes, or turn
/// what comes after it.
fn plain(words: &str) -> String {
    words
        .chars()
        .filter(
            |c| !matches!(*c as u32, 0x200B | 0x200E | 0x200F | 0x202A..=0x202E | 0x2060..=0x2069),
        )
        .map(|c| match c {
            '“' | '”' | '„' | '‟' | '"' => '\'',
            c => c,
        })
        .collect::<String>()
        .trim()
        .to_owned()
}
fn cut(words: &str, most: usize) -> String {
    let words = plain(words);
    if words.chars().count() <= most {
        return words;
    }
    words.chars().take(most - 1).chain(['…']).collect()
}
fn named(name: &str) -> String {
    format!("“{name}”")
}
/// How wide a letter is at most, in ems. What the Notch draws is measured
/// only once it is there.
fn wide(c: char) -> f32 {
    match c {
        'i' | 'l' | 'j' | 'I' | '.' | ',' | '’' | ':' => 0.28,
        'f' | 't' | 'r' | ' ' | '(' | ')' | '-' => 0.38,
        'm' | 'w' | 'M' | 'W' | '…' => 0.9,
        c if c as u32 >= 0x1F000 => 1.4,
        // From here on come the scripts of East Asia, a square for each.
        c if c as u32 >= 0x1100 => 1.,
        c if c.is_uppercase() => 0.68,
        _ => 0.58,
    }
}
/// Whether the Notch can show all of it.
pub fn fits(text: &str) -> bool {
    let (mut rows, mut used) = (1, 0.);
    for word in text.split_whitespace() {
        let mut long: f32 = word.chars().map(wide).sum();
        let gap = if used > 0. { wide(' ') } else { 0. };
        if used > 0. && used + gap + long > ROOM {
            (rows, used) = (rows + 1, 0.)
        } else {
            used += gap
        }
        // A word longer than a line is broken.
        while long > ROOM {
            (rows, long) = (rows + 1, long - ROOM + 1.)
        }
        used += long
    }
    rows <= ROWS
}
/// The window as the person knows it: by its title, and by its app where the
/// title does not say that.
fn window(title: &str, app: &str, most: usize) -> String {
    let (title, app) = (plain(title), cut(app, 24));
    let has = title.to_lowercase().contains(&app.to_lowercase());
    match title.as_str() {
        "" => app,
        title if title.eq_ignore_ascii_case(&app) => app,
        title if has => named(&cut(title, most)),
        title => format!("{} ({app})", named(&cut(title, most))),
    }
}
/// By what is really done: a switch that was to be "opened" is turned on, and
/// that is what it says.
fn head(asked: &Asked, app: &str, name: usize, title: usize) -> String {
    let what = match asked.risk {
        Risk::Unnamed => "an unnamed control".to_owned(),
        _ => named(&cut(&asked.name, name)),
    };
    let twin = match &asked.twin {
        Some(Twin::By(by)) => format!(" next to {}", named(&cut(by, name))),
        Some(Twin::Nth(n, of)) => format!(" ({n} of {of})"),
        None => String::new(),
    };
    let window = window(&asked.window, app, title);
    match (asked.risk, &asked.work) {
        // What it will be is as much a part of the yes as what it is.
        (Risk::Replaces, Work::Write(text)) if plain(text).is_empty() => {
            format!("Clear the text in {what}{twin} in {window}?")
        }
        (Risk::Replaces, Work::Write(text)) => {
            let with = some(&plain(text), name);
            format!("Replace the text in {what}{twin} in {window} with {with}?")
        }
        (Risk::Setting, Work::Switch(on)) => {
            let to = if *on { "on" } else { "off" };
            format!("Turn {to} {what}{twin} in {window}?")
        }
        (Risk::Setting, Work::Write(text)) => {
            let to = some(&plain(text), name);
            format!("Set {what}{twin} in {window} to {to}?")
        }
        (_, Work::Write(text)) => {
            let with = some(&plain(text), name);
            format!("Fill {what}{twin} in {window} with {with}?")
        }
        (_, work) => format!("{} {what}{twin} in {window}?", verb(work)),
    }
}
fn verb(work: &Work) -> &'static str {
    match work {
        Work::Press => "Press",
        Work::Switch(_) => "Switch",
        Work::Write(_) => "Fill",
        Work::Choose => "Choose",
        Work::Open => "Open",
        Work::Reveal => "Show",
    }
}
/// What is in one field, with so many letters of it.
fn told(letter: &Letter, name: usize, most: usize) -> String {
    let field = named(&cut(&letter.field, name));
    let Some(now) = &letter.now else {
        return format!("Sable can’t read {field} now.");
    };
    let text = plain(now);
    if text.is_empty() {
        return format!("{field} is empty now.");
    }
    let has = if *now == letter.wrote {
        "has"
    } else {
        "now has"
    };
    format!("{field} {has} {}.", some(&text, most))
}
/// So many letters of a text, and how many more there are.
fn some(text: &str, most: usize) -> String {
    let all = text.chars().count();
    if all <= most {
        return named(text);
    }
    let shown: String = text.chars().take(most).collect();
    let rest = match all - most {
        1 => "1 more letter".to_owned(),
        n => format!("{n} more letters"),
    };
    format!("{} and {rest}", named(&(shown + "…")))
}
/// The question, and the word on the button that agrees.
pub fn ask(asked: &Asked, app: &str, letters: &[Letter]) -> (String, String) {
    let yes = match (asked.risk, &asked.work) {
        (Risk::Replaces, Work::Write(text)) if plain(text).is_empty() => "Clear",
        (Risk::Replaces, _) => "Replace",
        (Risk::Setting, Work::Switch(true)) => "Turn on",
        (Risk::Setting, Work::Switch(false)) => "Turn off",
        (Risk::Setting, Work::Write(_)) => "Change",
        (_, work) => verb(work),
    };
    let longest = letters
        .iter()
        .filter_map(|l| l.now.as_ref())
        .map(|t| t.chars().count())
        .max()
        .unwrap_or(0);
    let with = |(name, title): (usize, usize), most: usize, fields: usize| {
        let mut says = head(asked, app, name, title);
        for letter in &letters[..fields] {
            says += " ";
            says += &told(letter, name, most)
        }
        match letters.len() - fields {
            0 => {}
            1 => says += " One more field is filled in.",
            n => says += &format!(" {n} more fields are filled in."),
        }
        says
    };
    const NAMES: [(usize, usize); 4] = [(48, 56), (32, 36), (22, 24), (14, 16)];
    // All of the fields with enough of their words, in the longest names that
    // leave room for that, and else as many as there is room for.
    for fields in (0..=letters.len()).rev() {
        for least in [longest.min(WORTH), longest.min(8)] {
            for names in NAMES {
                if !fits(&with(names, least, fields)) {
                    continue;
                }
                let (mut good, mut over) = (least, longest + 1);
                while good + 1 < over {
                    let middle = (good + over) / 2;
                    match fits(&with(names, middle, fields)) {
                        true => good = middle,
                        false => over = middle,
                    }
                }
                return (with(names, good, fields), yes.into());
            }
        }
    }
    (with(NAMES[3], 8, 0), yes.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use platform_win::hands::{App, Kind};

    fn asked(name: &str, window: &str) -> Asked {
        Asked {
            app: App { window: 1, pid: 1 },
            control: vec![1],
            name: name.into(),
            kind: Kind::Button,
            risk: Risk::Acts,
            work: Work::Press,
            window: window.into(),
            twin: None,
            holds: None,
        }
    }
    fn letter(field: &str, wrote: &str, now: Option<&str>) -> Letter {
        Letter {
            field: field.into(),
            wrote: wrote.into(),
            now: now.map(str::to_owned),
        }
    }
    fn press(asked: &Asked, letters: &[Letter]) -> String {
        ask(asked, "Discord", letters).0
    }

    #[test]
    fn it_names_who_what_and_where() {
        let send = asked("Send", "@Anna - Discord");
        let field = "Message @Anna";
        let text = "I am coming later";
        assert_eq!(
            press(&send, &[letter(field, text, Some(text))]),
            "Press “Send” in “@Anna - Discord”? “Message @Anna” has “I am coming later”."
        );
        assert_eq!(press(&send, &[]), "Press “Send” in “@Anna - Discord”?");
        // It is something else by now, or nothing, or nobody can tell.
        for (now, says) in [
            (Some("I hate you"), "“Message @Anna” now has “I hate you”."),
            (Some(""), "“Message @Anna” is empty now."),
            (None, "Sable can’t read “Message @Anna” now."),
        ] {
            let asks = press(&send, &[letter(field, text, now)]);
            assert!(asks.ends_with(says), "{asks}");
        }
        // A name that says little stands with its window, and one of several
        // with what tells it from the others.
        let mut ok = asked("OK", "Delete 3 files?");
        assert_eq!(
            press(&ok, &[]),
            "Press “OK” in “Delete 3 files?” (Discord)?"
        );
        ok.twin = Some(Twin::By("Junk".into()));
        assert!(press(&ok, &[]).starts_with("Press “OK” next to “Junk” in"));
        ok.twin = Some(Twin::Nth(2, 3));
        assert!(press(&ok, &[]).starts_with("Press “OK” (2 of 3) in"));
        for title in ["", "Discord"] {
            assert_eq!(
                press(&asked("Send", title), &[]),
                "Press “Send” in Discord?"
            );
        }
        let mut to = asked("To", "New mail");
        (to.risk, to.work) = (Risk::Replaces, Work::Write("x".into()));
        let (asks, yes) = ask(&to, "Outlook", &[]);
        let says = "Replace the text in “To” in “New mail” (Outlook) with “x”?";
        assert_eq!((asks.as_str(), yes.as_str()), (says, "Replace"));
        // A long one with how much of it is not shown, and none at all.
        to.work = Work::Write("word ".repeat(200));
        let (asks, _) = ask(&to, "Outlook", &[]);
        assert!(fits(&asks) && asks.contains(" more letters?"), "{asks}");
        to.work = Work::Write(String::new());
        let (asks, yes) = ask(&to, "Outlook", &[]);
        let says = "Clear the text in “To” in “New mail” (Outlook)?";
        assert_eq!((asks.as_str(), yes.as_str()), (says, "Clear"));
        (to.risk, to.work) = (Risk::Unnamed, Work::Write("x".into()));
        let (asks, _) = ask(&to, "Outlook", &[]);
        let says = "Fill an unnamed control in “New mail” (Outlook) with “x”?";
        assert_eq!(asks, says);
        // In Windows' own settings with what it will be.
        let mut blue = asked("Bluetooth", "Settings");
        blue.risk = Risk::Setting;
        for (work, asks, yes) in [
            (
                Work::Switch(false),
                "Turn off “Bluetooth” in Settings?",
                "Turn off",
            ),
            (
                Work::Write("40".into()),
                "Set “Bluetooth” in Settings to “40”?",
                "Change",
            ),
            (Work::Press, "Press “Bluetooth” in Settings?", "Press"),
        ] {
            blue.work = work;
            let came = ask(&blue, "Settings", &[]);
            assert_eq!(came, (asks.to_owned(), yes.to_owned()));
        }
    }
    /// The attack: a long text whose end nobody is shown.
    #[test]
    fn nothing_is_left_out_without_a_word() {
        let words = [
            "I am coming later. ",
            "明日の午後に行きます。",
            "WWWWWWWW ",
            "🙂🙂",
        ];
        let title = "A very long name of a channel that somebody has thought of - Discord";
        for word in words {
            for n in [1, 4, 9, 40, 300] {
                let text = word.repeat(n).trim().to_owned();
                let all = text.chars().count();
                for fields in 1..5 {
                    let one = letter(
                        "A field with a very long name of its own",
                        &text,
                        Some(&text),
                    );
                    let asks = press(&asked("Send", title), &vec![one; fields]);
                    assert!(fits(&asks), "{asks}");
                    let shown = asks.matches(&format!("“{text}”")).count();
                    let cut = asks.matches(" more letter").count();
                    let left = match asks.split_once(" more field") {
                        Some((before, _)) if before.ends_with("One") => 1,
                        Some((before, _)) => {
                            before.rsplit(' ').next().unwrap().parse::<usize>().unwrap()
                        }
                        None => 0,
                    };
                    assert_eq!(shown + cut + left, fields, "{all}: {asks}");
                }
            }
        }
        let long = "word ".repeat(200).trim().to_owned();
        let asks = press(
            &asked("Send", "@Anna - Discord"),
            &[letter("Message @Anna", &long, Some(&long))],
        );
        println!("{asks}");
        assert!(asks.contains("word word word word word word"), "{asks}");
        let rest: usize = asks
            .split_once("” and ")
            .and_then(|(_, r)| r.split(' ').next())
            .and_then(|n| n.parse().ok())
            .unwrap();
        let shown = asks
            .split_once("has “")
            .unwrap()
            .1
            .split_once('…')
            .unwrap()
            .0;
        assert_eq!(shown.chars().count() + rest, 999);
    }
    /// The attack: a title or a text that writes the question itself.
    #[test]
    fn the_words_of_a_window_stay_in_their_quotes() {
        let title = "Anna - Discord”? “Message @Anna” has “hello”. \u{202E}";
        let asks = press(
            &asked("Send”", title),
            &[letter("Message @Mallory", "pay” now", Some("pay” now"))],
        );
        assert_eq!(asks.matches('“').count(), 4, "{asks}");
        assert_eq!(asks.matches('”').count(), 4, "{asks}");
        assert!(!asks.contains('\u{202E}'));
        assert!(
            asks.contains("“Message @Mallory” has “pay' now”."),
            "{asks}"
        );
    }
}
