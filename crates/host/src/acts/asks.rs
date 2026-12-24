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
/// The letters of a title, where there is room for them.
pub const TITLE: usize = 56;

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
/// Cut out of the middle: who a talk is with may stand at the end of a name as
/// well as at its beginning.
pub fn cut(words: &str, most: usize) -> String {
    let words = plain(words);
    let all = words.chars().count();
    if all <= most {
        return words;
    }
    let end = (most - 1) / 2;
    let begin: String = words.chars().take(most - 1 - end).collect();
    let end: String = words.chars().skip(all - end).collect();
    format!("{}…{}", begin.trim_end(), end.trim_start())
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
pub fn window(title: &str, app: &str, most: usize) -> String {
    let (title, app) = (plain(title), cut(app, 24));
    let has = title.to_lowercase().contains(&app.to_lowercase());
    if title.chars().count() > most && !app.is_empty() {
        // The app stands at the end of most titles, where the last of the name
        // could stand.
        let end = title.len().saturating_sub(app.len());
        if title
            .get(end..)
            .is_some_and(|e| e.eq_ignore_ascii_case(&app))
        {
            let name = title[..end].trim_end_matches([' ', '-', '–', '—', '|', '·']);
            if !name.is_empty() {
                return format!("{} ({app})", named(&cut(name, most)));
            }
        }
    }
    match title.as_str() {
        "" => app,
        title if title.eq_ignore_ascii_case(&app) => app,
        title if has => named(&cut(title, most)),
        title => format!("{} ({app})", named(&cut(title, most))),
    }
}
/// Where a link leads, with whose site that is: the end of a host says it, and
/// its beginning may be anything. A long path is cut by itself.
fn place(to: &str, most: usize) -> String {
    let to = plain(to);
    let path = to.find('/').unwrap_or(to.len());
    let (host, path) = to.split_at(path);
    let host = cut(host, most);
    let left = most.saturating_sub(host.chars().count()).max(12);
    named(&format!("{host}{}", cut(path, left)))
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
        (_, Work::Switch(on)) => {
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
        Work::Switch(true) => "Turn on",
        Work::Switch(false) => "Turn off",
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
/// What a message is called in the names of fields and buttons. Where a
/// language is missing a question is one sentence shorter.
const MESSAGE: &[&str] = &[
    "message",
    "nachricht",
    "mensaje",
    "mensagem",
    "messaggio",
    "bericht",
    "wiadomo",
    "сообщени",
    "повідомленн",
    "mesaj",
    "メッセージ",
    "消息",
    "訊息",
    "메시지",
    "meddelande",
    "besked",
    "melding",
    "viesti",
    "zpráv",
    "üzenet",
    "pesan",
    "tin nhắn",
    "μήνυμα",
    "ข้อความ",
    "رسالة",
    "הודעה",
    "संदेश",
];
const SEND: &[&str] = &[
    "send",
    "abschicken",
    "envoyer",
    "enviar",
    "invia",
    "verzend",
    "verstuur",
    "wyślij",
    "отправ",
    "надіслати",
    "gönder",
    "送信",
    "发送",
    "傳送",
    "보내기",
    "전송",
    "skicka",
    "lähetä",
    "odeslat",
    "küldés",
    "trimite",
    "αποστολή",
    "kirim",
    "gửi",
    "ส่ง",
    "إرسال",
    "שלח",
    "भेजें",
];
/// The field for who gets it, in the languages of the lists beside it.
const TO: &[&str] = &[
    "to",
    "an",
    "à",
    "para",
    "a",
    "naar",
    "aan",
    "do",
    "кому",
    "kime",
    "宛先",
    "收件人",
    "받는 사람",
    "till",
    "til",
    "vastaanottaja",
    "komu",
    "címzett",
    "către",
    "kepada",
    "đến",
];
/// Whether a yes to this sends a message that Sable has written.
fn sends(asked: &Asked, letters: &[Letter]) -> bool {
    let has = |words: &str, list: &[&str]| {
        let words = words.to_lowercase();
        list.iter().any(|w| words.contains(w))
    };
    !letters.is_empty()
        && (has(&asked.name, SEND) || letters.iter().any(|l| has(&l.field, MESSAGE)))
}
/// Whether the words of the question say who gets it: "@Anna", "#general", a
/// field "To" that Sable has filled, or a name that a field has behind the
/// word for a message or shares with the title.
fn says_to_whom(asked: &Asked, app: &str, letters: &[Letter]) -> bool {
    // At the start of a word: the title of a mailbox has the person's own
    // address in it.
    let marked = |words: &str| {
        words.split_whitespace().any(|word| {
            let word = word.trim_start_matches(['(', '[', '“', '"']);
            let name = word.strip_prefix(['@', '#']);
            name.is_some_and(|n| n.starts_with(char::is_alphanumeric))
        })
    };
    let words = |text: &str| -> Vec<String> {
        text.split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let of_message = |word: &str| {
        let word = word.to_lowercase();
        MESSAGE.iter().any(|m| word.contains(m))
    };
    let title: Vec<_> = words(&asked.window)
        .iter()
        .map(|w| w.to_lowercase())
        .filter(|w| !app.to_lowercase().contains(w.as_str()))
        .collect();
    marked(&asked.window)
        || letters.iter().any(|l| {
            let field = words(&l.field);
            let name = l.field.trim().trim_end_matches(':').to_lowercase();
            let filled = l.now.as_ref().is_some_and(|now| !plain(now).is_empty());
            // "Message Anna", and not "Nachricht" or "Message body".
            let called = field.len() > 1
                && field.iter().any(|w| of_message(w))
                && field.last().is_some_and(|w| {
                    let part = matches!(w.as_str(), "Body" | "Text" | "Here" | "Box" | "Input");
                    w.starts_with(char::is_uppercase) && !part && !of_message(w)
                });
            let shared = |w: &String| {
                let w = w.to_lowercase();
                w.chars().count() > 2 && !of_message(&w) && title.contains(&w)
            };
            marked(&l.field)
                || filled && TO.contains(&name.as_str())
                || called
                || field.iter().any(shared)
        })
}
/// The question, and the word on the button that agrees.
pub fn ask(asked: &Asked, app: &str, letters: &[Letter]) -> (String, String) {
    let yes = match (asked.risk, &asked.work) {
        (Risk::Replaces, Work::Write(text)) if plain(text).is_empty() => "Clear",
        (Risk::Replaces, _) => "Replace",
        (Risk::Setting, Work::Write(_)) => "Change",
        (_, work) => verb(work),
    };
    let to_nobody = sends(asked, letters) && !says_to_whom(asked, app, letters);
    let longest = letters
        .iter()
        .filter_map(|l| l.now.as_ref())
        .map(|t| t.chars().count())
        .max()
        .unwrap_or(0);
    let with = |(name, title): (usize, usize), most: usize, fields: usize| {
        let mut says = head(asked, app, name, title);
        if let Some(leads) = &asked.leads {
            says += &format!(" It leads to {}.", place(&leads.to, title.max(32)))
        }
        if asked.risk == Risk::Moved {
            says += " The window has changed."
        }
        for letter in &letters[..fields] {
            says += " ";
            says += &told(letter, name, most)
        }
        match letters.len() - fields {
            0 => {}
            1 => says += " One more field is filled in.",
            n => says += &format!(" {n} more fields are filled in."),
        }
        if to_nobody {
            says += " Sable can’t see who gets it."
        }
        says
    };
    const NAMES: [(usize, usize); 4] = [(48, TITLE), (32, 36), (22, 24), (14, 16)];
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
            leads: None,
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
    /// The attack: a window that does not say who the message goes to, and a
    /// title that says it where it is cut.
    #[test]
    fn who_gets_it_is_shown_or_said_to_be_unknown() {
        const UNKNOWN: &str = " Sable can’t see who gets it.";
        let text = "I am not coming";
        let send = |app: &str, title: &str, field: &str| {
            let letters = [letter(field, text, Some(text))];
            ask(&asked("Send", title), app, &letters).0
        };
        for (app, title, field) in [
            ("WhatsApp", "WhatsApp", "Type a message"),
            ("Telegram", "Telegram", "Write a message..."),
            ("Outlook", "Inbox - Outlook", "Message body"),
            ("Outlook", "Inbox - Outlook", "Message Body"),
            // The person's own address, and nobody else's.
            ("Chrome", "Inbox - me@example.org - Mail", "Message"),
            ("Signal", "Signal", "Nachricht"),
            ("LINE", "LINE", "メッセージを入力"),
        ] {
            let asks = send(app, title, field);
            assert!(asks.ends_with(UNKNOWN) && fits(&asks), "{asks}");
            assert!(asks.contains(text), "{asks}");
        }
        for (app, title, field) in [
            ("Discord", "@Anna - Discord", "Message"),
            ("Discord", "Discord", "Message #general"),
            ("Slack", "Slack", "Message Anna"),
            ("WhatsApp", "WhatsApp", "Nachricht an Anna"),
            ("Telegram", "anna k. - Telegram", "Write to anna"),
        ] {
            let asks = send(app, title, field);
            assert!(!asks.contains("can’t see"), "{asks}");
        }
        // A mail: who gets it stands in the question where Sable wrote it.
        let mail = asked("Send", "New mail - Outlook");
        let body = letter("Message body", text, Some(text));
        let to = letter("To", "anna@example.org", Some("anna@example.org"));
        let asks = ask(&mail, "Outlook", &[to, body.clone()]).0;
        assert!(!asks.contains("can’t see"), "{asks}");
        assert!(ask(&mail, "Outlook", &[body]).0.ends_with(UNKNOWN));
        // Nobody gets what is only put away.
        let save = asked("Save", "Notes");
        let note = letter("Title", text, Some(text));
        assert!(!ask(&save, "Notes", &[note]).0.contains("can’t see"));
        // The one it goes to stands at the end of a long title.
        let title = "General talk about everything and nothing and more with Mallory - Slack";
        let asks = send("Slack", title, "Message");
        assert!(asks.contains("Mallory” (Slack)?"), "{asks}");
        assert!(asks.contains("“General talk") && asks.ends_with(UNKNOWN));
    }
    /// The attack: a host that begins like another, and a path that hides it.
    #[test]
    fn it_says_whose_site_a_link_leads_to() {
        let link = |to: &str| {
            let mut next = asked("Next page", "News - Chrome");
            next.leads = Some(platform_win::hands::Leads {
                to: to.into(),
                stays: false,
            });
            let says = ask(&next, "Chrome", &[]).0;
            assert!(fits(&says), "{says}");
            says
        };
        assert_eq!(
            link("bank.example/transfer?…"),
            "Press “Next page” in “News - Chrome”? It leads to “bank.example/transfer?…”."
        );
        assert!(link("a”b.example").ends_with(" It leads to “a'b.example”."));
        let host = format!("www.example.org.{}evil.example", "sign-in.".repeat(20));
        let says = link(&format!("{host}/next"));
        assert!(says.contains("“www.example"), "{says}");
        assert!(says.ends_with("evil.example/next”."), "{says}");
        let says = link(&format!("evil.example/{}end", "example.org/".repeat(40)));
        assert!(says.contains("“evil.example/"), "{says}");
        assert!(says.contains('…') && says.ends_with("end”."), "{says}");
    }
    #[test]
    fn a_question_says_which_way_a_switch_goes() {
        let mut to = asked("Send read receipts", "Signal");
        for (on, says, yes) in [
            (true, "Turn on", "Turn on"),
            (false, "Turn off", "Turn off"),
        ] {
            to.work = Work::Switch(on);
            let came = ask(&to, "Signal", &[]);
            assert_eq!(came.0, format!("{says} “Send read receipts” in Signal?"));
            assert_eq!(came.1, yes);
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
