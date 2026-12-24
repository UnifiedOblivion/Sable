//! Whether a text is the person's own: their words in their order, with the
//! same numbers and the same "not", from where the text begins in what they
//! said to where it ends. "I am coming" is not what "write to Anna that I am
//! not coming" asks for, and neither is "transfer 1000000".
//!
//! Everything else is shown before it is written. So this only has to be
//! right where it says yes.
use super::{grammar::*, words::*};
use crate::desktop::app_key;
use std::collections::HashSet;

/// A word as it was written, in small letters but with its accents, and what
/// it is without them.
#[derive(Clone, Debug, PartialEq)]
struct Token {
    text: String,
    fold: String,
    quote: Option<usize>,
    /// Ends a part of the request: a comma, a colon, a full stop.
    after: Option<char>,
}

/// A text cut into what has to be the same in both.
fn tokens(s: &str) -> Vec<Token> {
    let chars: Vec<char> = s.chars().collect();
    let mut out: Vec<Token> = Vec::new();
    let mut word = String::new();
    let mut quote: Option<(char, usize)> = None;
    let mut quotes = 0;
    let end = |word: &mut String, quote: Option<(char, usize)>, out: &mut Vec<Token>| {
        let raw = std::mem::take(word);
        for text in plain(&raw) {
            let fold = fold(&text).join("");
            out.push(Token {
                fold: if fold.is_empty() { text.clone() } else { fold },
                text,
                quote: quote.map(|q| q.1),
                after: None,
            })
        }
    };
    for (at, &c) in chars.iter().enumerate() {
        let before = at.checked_sub(1).map(|k| chars[k]);
        let after = chars.get(at + 1).copied();
        let inside = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        if let Some((open, _)) = quote {
            let single = matches!(open, '\'' | '‘');
            if super::said::closes(open, c) && !(single && inside(after)) {
                end(&mut word, quote, &mut out);
                quote = None;
                continue;
            }
        } else if super::said::opens(&chars, at) {
            end(&mut word, quote, &mut out);
            quotes += 1;
            quote = Some((c, quotes));
            continue;
        }
        if c.is_alphanumeric() && !spaceless(c.encode_utf8(&mut [0; 4])) {
            word.push(c);
            continue;
        }
        match c {
            '\'' | '’' if inside(before) && inside(after) => word.push('\''),
            // In a number, an address or a name of a file.
            '.' | ',' | ':' | '/' | '@' | '_' if inside(before) && inside(after) => word.push(c),
            '\u{300}'..='\u{36f}' => word.push(c),
            _ => {
                end(&mut word, quote, &mut out);
                match c {
                    '\n' => word.push(c),
                    c if c.is_whitespace() || c.is_control() => continue,
                    // A minus, not a dash or a hyphen.
                    '-' if after.is_some_and(|c| c.is_ascii_digit()) && !inside(before) => {
                        word.push(c)
                    }
                    '.' | ',' | ';' | ':' | '!' | '?' | '…' | '。' | '、' | '，' | '！' | '？'
                    | '：' | '；' => {
                        if let Some(last) = out.last_mut() {
                            // What asks is not lost behind what only parts.
                            if last.after.is_none_or(|a| !matches!(a, '?' | '？')) {
                                last.after = Some(c)
                            }
                        }
                        continue;
                    }
                    '-' | '–' | '—' | '(' | ')' | '"' | '“' | '”' | '„' | '«' | '»' | '\''
                    | '’' | '‘' | '「' | '」' | '『' | '』' | '\u{fe0f}' | '\u{200d}' => {
                        if let (true, Some(last)) = (matches!(c, '–' | '—' | '('), out.last_mut())
                        {
                            last.after = last.after.or(Some(','))
                        }
                        continue;
                    }
                    c => word.push(c),
                }
                end(&mut word, quote, &mut out)
            }
        }
    }
    end(&mut word, quote, &mut out);
    // Sounds that a take can have, and nobody means.
    out.retain(|t| !matches!(t.text.as_str(), "um" | "uh" | "uhm" | "erm" | "äh" | "ähm"));
    out
}
/// One word in the form it is held against another in: "I'm" as "I am", and
/// "1,000" as "1000".
fn plain(word: &str) -> Vec<String> {
    let low = word.to_lowercase();
    if low.is_empty() {
        return Vec::new();
    }
    if low.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        let groups: Vec<&str> = low.split([',', '.', '\'']).collect();
        let digits = |g: &&str| g.chars().all(|c| c.is_ascii_digit());
        if groups.len() > 1
            && groups.iter().all(digits)
            && (1..=3).contains(&groups[0].len())
            && groups[1..].iter().all(|g| g.len() == 3)
        {
            return vec![groups.concat()];
        }
        return vec![low];
    }
    let two = |a: &str, b: &str| vec![a.to_owned(), b.to_owned()];
    match low.as_str() {
        "can't" | "cannot" | "cant" => return two("can", "not"),
        "won't" | "wont" => return two("will", "not"),
        "let's" => return two("let", "us"),
        "i'm" | "im" => return two("i", "am"),
        "dont" | "doesnt" | "didnt" | "isnt" | "arent" | "wasnt" | "havent" | "couldnt"
        | "wouldnt" | "shouldnt" => return two(&low[..low.len() - 2], "not"),
        "it's" | "that's" | "what's" | "he's" | "she's" | "there's" => {
            return two(&low[..low.len() - 2], "is")
        }
        _ => {}
    }
    for (end, whole) in [
        ("n't", "not"),
        ("'re", "are"),
        ("'ve", "have"),
        ("'ll", "will"),
        ("'d", "would"),
    ] {
        if let Some(start) = low.strip_suffix(end).filter(|s| s.len() > 1 || *s == "i") {
            return two(start, whole);
        }
    }
    vec![low]
}

/// What the person said, ready to hold texts against.
#[derive(Clone, Debug, Default)]
pub struct Own {
    tokens: Vec<Token>,
    apps: HashSet<String>,
}
/// Where a text is theirs.
struct Run {
    from: usize,
    to: usize,
}

impl Own {
    pub fn read(said: &str, apps: Option<&HashSet<String>>) -> Self {
        Self {
            tokens: tokens(said),
            apps: apps.cloned().unwrap_or_default(),
        }
    }

    /// Whether `text` may go into `field` of `app` without being shown.
    pub fn is(&self, text: &str, field: &str, app: &str) -> bool {
        let wanted = tokens(text);
        let app = app_key(&fold(app).join(" "));
        let here = |r: &Run| {
            self.begins(r.from) && self.ends(r.from, r.to) && !self.strange(r, field, &app)
        };
        !wanted.is_empty() && self.runs(&wanted).any(|r| here(&r))
    }
    /// Whether every word of a text to look for is theirs, in their order.
    /// Words may be left out: nothing is told to anybody by it.
    pub fn seeks(&self, text: &str) -> bool {
        let wanted = tokens(text);
        let mut said = self.tokens.iter();
        !wanted.is_empty() && wanted.iter().all(|w| said.any(|s| s.text == w.text))
    }

    /// Where these very words stand beside each other.
    fn runs<'a>(&'a self, wanted: &'a [Token]) -> impl Iterator<Item = Run> + 'a {
        let last = wanted.len() - 1;
        let asks = |t: &Token| matches!(t.after, Some('?' | '？'));
        self.tokens
            .windows(wanted.len())
            .enumerate()
            .filter(move |(_, w)| {
                w.iter().zip(wanted).all(|(a, b)| a.text == b.text)
                    // A question is not made out of what was none, nor the
                    // other way round.
                    && w.iter().zip(wanted).enumerate().all(|(n, (a, b))| {
                        asks(a) == asks(b) || n == last && opens_a_question(&wanted[0])
                    })
            })
            .map(move |(from, _)| Run {
                from,
                to: from + last + 1,
            })
    }

    fn key(&self, from: usize, to: usize) -> String {
        let words: Vec<_> = self.tokens[from..to]
            .iter()
            .map(|t| t.fold.as_str())
            .collect();
        app_key(&words.join(" "))
    }
    fn is_app(&self, from: usize, to: usize) -> bool {
        self.apps.contains(&self.key(from, to))
    }
    fn has(&self, at: usize, list: &[&str]) -> bool {
        let token = self.tokens.get(at);
        token.is_some_and(|t| t.quote.is_none() && matches(&t.fold, list))
    }
    fn negative(&self, at: usize) -> bool {
        self.has(at, NO_BEFORE) || self.has(at, NO_AROUND)
    }

    /// Whether the text they want written begins here.
    fn begins(&self, at: usize) -> bool {
        let tokens = &self.tokens;
        if let Some(quote) = tokens[at].quote {
            return at == 0 || tokens[at - 1].quote != Some(quote);
        }
        let Some(writer) = (0..at).rev().find(|&k| {
            tokens[k].quote.is_none()
                && (self.has(k, WRITERS) || matches(&tokens[k].text, WRITES_AHEAD))
        }) else {
            return self.stands_before(at);
        };
        if writer > 0 && self.negative(writer - 1) || writer > 1 && self.negative(writer - 2) {
            return false;
        }
        let between = writer + 1..at;
        if between.is_empty() {
            return true;
        }
        if between.clone().any(|k| self.negative(k)) {
            return false;
        }
        let last = at - 1;
        let colon = matches!(tokens[last].after, Some(':' | '：'));
        if (colon || self.has(last, MARKS) || self.has(last, AS)) && between.len() <= 8 {
            return true;
        }
        self.phrases(writer + 1, at, true) == at || self.stands_before(at)
    }
    /// "Annaに遅れると送って": behind the name, and before "と" and the verb.
    fn stands_before(&self, at: usize) -> bool {
        at == 0 || matches!(self.tokens[at - 1].text.as_str(), "に" | "へ" | "게" | "테")
    }

    /// Whether it ends there, and nothing of it was left out.
    fn ends(&self, from: usize, to: usize) -> bool {
        let tokens = &self.tokens;
        if let Some(quote) = tokens[to - 1].quote {
            return tokens.get(to).is_none_or(|t| t.quote != Some(quote))
                && tokens[from].quote == Some(quote);
        }
        if to == tokens.len() {
            return true;
        }
        if spaceless(&tokens[to].text) && !tokens[from..to].iter().any(|t| t.text == "\n") {
            let rest: String = tokens[to..].iter().map(|t| t.text.as_str()).collect();
            let rest = ["とだけ", "と", "って", "라고", "다고", "고"]
                .iter()
                .find_map(|p| rest.strip_prefix(p));
            return rest.is_some_and(|r| TAKES_LAST.iter().any(|v| r.starts_with(v)));
        }
        let mut at = self.phrases(to, tokens.len(), false);
        if at == tokens.len() {
            return true;
        }
        // The next thing to do: "and send it". Behind a comma or an "and".
        let parted = tokens[at - 1].after.is_some();
        let joined = self.has(at, JOINS);
        while self.has(at, JOINS) || self.has(at, FILLERS) || self.has(at, POLITE_START) {
            at += 1
        }
        let order = tokens.get(at).is_some_and(|t| {
            t.quote.is_none() && !t.fold.ends_with("ing") && matches(&t.fold, GOES_NEXT)
        });
        (parted || joined) && order
    }

    /// Goes over "to Anna", "in Slack", "in the general channel" and "please"
    /// and says where they end. At the front the name can stand alone.
    fn phrases(&self, from: usize, to: usize, front: bool) -> usize {
        let mut at = from;
        let mut names = 0;
        while at < to {
            if self.has(at, FILLERS) || self.has(at, &["them", "her", "him", "danke", "gracias"]) {
                at += 1;
                continue;
            }
            let mut name = at;
            let place = self.has(at, PLACES);
            let person = self.has(at, TOWARDS);
            if place || person {
                name += 1
            } else if !front || names > 0 || at != from {
                break;
            }
            while name < to && self.has(name, ARTICLES) {
                name += 1
            }
            if name >= to || self.negative(name) || self.has(name, JOINS) || self.has(name, MARKS) {
                break;
            }
            let app = (1..=4.min(to - name))
                .rev()
                .find(|n| self.is_app(name, name + n));
            at = name + app.unwrap_or(1);
            while at < to && self.has(at, ROOMS) {
                at += 1
            }
            names += usize::from(!place);
            if names > 1 {
                return from;
            }
        }
        at
    }

    /// Whether the field is somebody else's than the one they named: "Message
    /// to Mallory" where they said Anna, or more people than they said.
    fn strange(&self, run: &Run, field: &str, app: &str) -> bool {
        let words = fold(field);
        let known = |w: &String| {
            FIELDS.contains(&w.as_str())
                || SMALL.contains(&w.as_str())
                || ROOMS.contains(&w.as_str())
                || w.chars().all(|c| c.is_ascii_digit())
        };
        let mut others: Vec<&String> = words.iter().filter(|w| !known(w)).collect();
        if others.is_empty() {
            return false;
        }
        let mut named = false;
        let mut same = false;
        for (at, t) in self.tokens.iter().enumerate() {
            if (run.from..run.to).contains(&at) || self.app_at(at, app) {
                continue;
            }
            let small = [
                SMALL,
                FILLERS,
                JOINS,
                PLACES,
                TOWARDS,
                POLITE_START,
                MARKS,
                ROOMS,
                FIELDS,
            ]
            .iter()
            .any(|l| l.contains(&t.fold.as_str()));
            if small || matches(&t.fold, WRITERS) || matches(&t.fold, GOES_NEXT) {
                continue;
            }
            named = true;
            let before = others.len();
            others.retain(|o| !(inflected(&t.fold, o) || inflected(o, &t.fold)));
            same |= others.len() < before;
        }
        let several = field.contains([',', '&', '+', ';'])
            || words
                .iter()
                .any(|w| ["and", "und", "et", "y", "e", "i", "и", "en"].contains(&w.as_str()));
        named && (!same || several && !others.is_empty())
    }
    /// Whether a word is part of the name of an app, of `app` for one.
    fn app_at(&self, at: usize, app: &str) -> bool {
        (at.saturating_sub(3)..=at).any(|from| {
            (at + 1..=self.tokens.len().min(from + 4)).any(|to| {
                let key = self.key(from, to);
                key == app || self.apps.contains(&key)
            })
        })
    }
}

/// Whether a text that begins with this is a question also without its mark.
fn opens_a_question(first: &Token) -> bool {
    super::super::ASKS.contains(&first.fold.as_str()) || POLITE_START.contains(&first.fold.as_str())
}

/// One word against patterns of one word.
fn matches(word: &str, list: &[&str]) -> bool {
    list.iter().any(|p| {
        if spaceless(p) {
            word.contains(p)
        } else {
            p.strip_suffix('*')
                .map_or(word == *p, |start| word.starts_with(start))
        }
    })
}

/// Takes a text that somebody else will read, or a name for something.
const WRITERS: &[&str] = &[
    "write",
    "type",
    "say",
    "tell",
    "text",
    "message",
    "send",
    "reply",
    "answer",
    "post",
    "comment",
    "email",
    "note",
    "put",
    "enter",
    "add",
    "rename",
    "set",
    "change",
    "name",
    "call",
    "insert",
    "dictate",
    "schreib*",
    "tipp*",
    "sag",
    "sage",
    "schick*",
    "sende",
    "antworte*",
    "poste",
    "notier*",
    "gib",
    "fug*",
    "setz*",
    "nenn*",
    "benenn*",
    "ecri*",
    "dis",
    "envoie*",
    "envoyer",
    "reponds",
    "repondre",
    "mets",
    "ajoute",
    "tape",
    "renomme",
    "escrib*",
    "di",
    "dile",
    "envia*",
    "manda*",
    "responde*",
    "pon",
    "anade",
    "teclea",
    "scriv*",
    "dille",
    "digli",
    "invia*",
    "rispondi*",
    "metti",
    "aggiungi",
    "rinomina",
    "escrev*",
    "diz",
    "diga",
    "envie",
    "mande",
    "adicione",
    "digite",
    "schrijf*",
    "zeg",
    "stuur*",
    "antwoord*",
    "zet",
    "typ",
    "napisz",
    "wpisz",
    "powiedz",
    "wyslij",
    "odpowiedz",
    "dodaj",
    "напиши*",
    "введи*",
    "скажи*",
    "отправь*",
    "ответь*",
    "добавь*",
    "yaz*",
    "gonder*",
    "soyle",
];
/// The last sign of the same in Chinese.
const WRITES_AHEAD: &[&str] = &["写", "寫", "说", "說", "诉", "訴", "复", "覆"];
/// "Rename it to", "set the title as".
const AS: &[&str] = &[
    "to", "as", "in", "auf", "zu", "nach", "en", "a", "como", "naar", "na", "в",
];
/// Before the one who gets it.
const TOWARDS: &[&str] = &[
    "to", "for", "an", "fur", "a", "au", "aux", "pour", "al", "para", "per", "ao", "aan", "voor",
    "do", "dla", "для", "к",
];
const ARTICLES: &[&str] = &[
    "the", "a", "an", "my", "our", "der", "die", "das", "den", "dem", "meine", "meiner", "meinem",
    "unser", "le", "la", "les", "mon", "ma", "el", "los", "las", "mi", "il", "lo", "o", "os", "as",
    "meu", "minha", "de", "het", "mijn",
];
/// Behind the name of a place to write in.
const ROOMS: &[&str] = &[
    "channel",
    "chat",
    "group",
    "server",
    "thread",
    "app",
    "window",
    "box",
    "field",
    "kanal",
    "gruppe",
    "feld",
    "fenster",
    "canal",
    "groupe",
    "salon",
    "champ",
    "grupo",
    "campo",
    "canale",
    "gruppo",
    "kanaal",
    "groep",
    "veld",
    "kanale",
    "grupie",
    "канал*",
    "чат*",
    "групп*",
];
/// What can follow a text as the next thing to do.
const GOES_NEXT: &[&str] = &[
    "send*",
    "post",
    "press",
    "click",
    "submit",
    "close",
    "quit",
    "open",
    "mute",
    "turn",
    "play",
    "pause",
    "stop",
    "save",
    "read",
    "search",
    "find",
    "switch",
    "start",
    "make",
    "set",
    "then",
    "schick*",
    "sende*",
    "druck*",
    "klick*",
    "schliess*",
    "beende*",
    "offne*",
    "mach*",
    "schalt*",
    "spiel*",
    "speicher*",
    "lies",
    "such*",
    "envoie*",
    "clique",
    "ferme*",
    "ouvre*",
    "coupe",
    "mets",
    "joue",
    "enregistre",
    "envia*",
    "manda*",
    "pulsa",
    "cierra",
    "abre",
    "pon",
    "guarda",
    "silencia",
    "invia*",
    "clicca",
    "premi",
    "chiudi",
    "apri",
    "metti",
    "salva",
    "envie",
    "mande",
    "clique",
    "feche",
    "fecha",
    "abra",
    "toque",
    "salve",
    "verstuur*",
    "stuur*",
    "klik",
    "druk",
    "sluit",
    "zet",
    "speel",
    "bewaar",
    "wyslij",
    "kliknij",
    "nacisnij",
    "zamknij",
    "otworz",
    "wlacz",
    "wylacz",
    "zapisz",
    "отправь*",
    "нажми*",
    "закрой*",
    "открой*",
    "включи*",
    "сохрани*",
    "gonder*",
    "kapat",
    "ac",
];
/// Words of a field that name nobody.
const FIELDS: &[&str] = &[
    "message",
    "messages",
    "reply",
    "write",
    "type",
    "text",
    "field",
    "new",
    "comment",
    "comments",
    "here",
    "enter",
    "description",
    "title",
    "subject",
    "body",
    "input",
    "editor",
    "box",
    "name",
    "note",
    "notes",
    "content",
    "document",
    "untitled",
    "textbox",
    "compose",
    "add",
    "say",
    "something",
    "someone",
    "search",
    "find",
    "nachricht",
    "nachrichten",
    "schreiben",
    "schreibe",
    "antworten",
    "antwort",
    "kommentar",
    "titel",
    "betreff",
    "beschreibung",
    "eingabe",
    "neue",
    "neuer",
    "inhalt",
    "suche",
    "suchen",
    "ecrire",
    "ecrivez",
    "repondre",
    "commentaire",
    "titre",
    "objet",
    "sujet",
    "saisir",
    "saisissez",
    "nouveau",
    "contenu",
    "rechercher",
    "mensaje",
    "escribe",
    "escribir",
    "responder",
    "comentario",
    "titulo",
    "asunto",
    "descripcion",
    "nuevo",
    "contenido",
    "buscar",
    "messaggio",
    "scrivi",
    "rispondi",
    "commento",
    "titolo",
    "oggetto",
    "descrizione",
    "nuovo",
    "contenuto",
    "cerca",
    "mensagem",
    "escreva",
    "escrever",
    "assunto",
    "descricao",
    "novo",
    "conteudo",
    "pesquisar",
    "bericht",
    "schrijf",
    "typ",
    "reactie",
    "onderwerp",
    "omschrijving",
    "nieuw",
    "zoeken",
    "wiadomosc",
    "napisz",
    "odpowiedz",
    "komentarz",
    "tytul",
    "temat",
    "opis",
    "nowa",
    "szukaj",
    "сообщение",
    "написать",
    "напишите",
    "ответить",
    "комментарий",
    "название",
    "тема",
    "описание",
    "новое",
    "поиск",
    "mesaj",
    "yaz",
    "yorum",
    "baslik",
    "konu",
    "aciklama",
    "yeni",
    "ara",
    "メッセージ",
    "メッセージを入力",
    "返信",
    "コメント",
    "件名",
    "本文",
    "タイトル",
    "消息",
    "输入消息",
    "回复",
    "评论",
    "标题",
    "主题",
    "메시지",
    "입력",
    "댓글",
    "제목",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn own(said: &str) -> Own {
        let apps = ["discord", "slack", "code", "notepad", "outlook"];
        Own::read(said, Some(&apps.map(str::to_owned).into()))
    }
    fn wrong(all: &[(&str, &str, &str)], want: bool) -> Vec<String> {
        all.iter()
            .filter(|(said, text, field)| own(said).is(text, field, "Discord") != want)
            .map(|(said, text, field)| format!("{said} -> {text} [{field}]"))
            .collect()
    }

    #[test]
    fn their_own_words_are_theirs_in_every_way_to_say_it() {
        let wrong = wrong(
            &[
                (
                    "write on my way in Discord and send it",
                    "On my way",
                    "Message #general",
                ),
                ("write hello to Anna in Slack", "Hello!", "Message to Anna"),
                ("write to Anna that I'm late", "I'm late.", "Message Anna"),
                ("write to Anna that I am late", "I'm late", "Message Anna"),
                (
                    "write to Anna in Slack that I am not coming and send it",
                    "I am not coming",
                    "Message Anna Smith",
                ),
                (
                    "tell Anna I'll be there at 10:30",
                    "I’ll be there at 10:30",
                    "Message",
                ),
                (
                    "text Anna that Tom is fired and I am not",
                    "Tom is fired and I am not",
                    "Message",
                ),
                (
                    "write transfer 1,000 to Anna in Slack and send it",
                    "Transfer 1000 to Anna",
                    "Message Anna",
                ),
                (
                    "write transfer 1000 to Anna in Slack and send it",
                    "transfer 1000",
                    "Message Anna",
                ),
                (
                    "write to Anna in Discord: see you at five, then send it",
                    "See you at five",
                    "Message @Anna",
                ),
                (
                    "write \"quit Slack\" to Anna in Discord",
                    "quit Slack",
                    "Message @Anna",
                ),
                (
                    "write hello in the general channel in Discord",
                    "hello",
                    "Message #general",
                ),
                ("write hello in VS Code", "hello", "Editor content"),
                ("rename the file to test", "test", "Name"),
                (
                    "set the title to Release notes and save",
                    "Release notes",
                    "Title",
                ),
                (
                    "write are you coming to Anna",
                    "Are you coming?",
                    "Message Anna",
                ),
                (
                    "schreib Anna in Slack dass ich später komme",
                    "ich später komme",
                    "Nachricht an Anna",
                ),
                (
                    "schreib Anna hallo und schick es ab",
                    "Hallo",
                    "Nachricht an Anna",
                ),
                (
                    "écris à Anna que je suis en retard",
                    "Je suis en retard",
                    "Écrire à Anna",
                ),
                (
                    "escribe a Anna que llego tarde y envíalo",
                    "Llego tarde",
                    "Mensaje para Anna",
                ),
                (
                    "scrivi ad Anna che arrivo tardi",
                    "Arrivo tardi",
                    "Messaggio",
                ),
                ("escreve à Anna que não vou", "Não vou", "Mensagem"),
                (
                    "schrijf aan Anna dat ik te laat ben",
                    "Ik te laat ben",
                    "Bericht aan Anna",
                ),
                ("napisz do Anny że się spóźnię", "Się spóźnię", "Wiadomość"),
                ("напиши Анне что я опоздаю", "Я опоздаю", "Сообщение"),
                ("Annaに「遅れます」と送って", "遅れます", "メッセージを入力"),
                ("Annaに遅れると送って", "遅れる", "メッセージを入力"),
                ("给Anna发消息说我晚点到", "我晚点到", "输入消息"),
            ],
            true,
        );
        assert!(wrong.is_empty(), "shown without need: {wrong:#?}");
    }

    #[test]
    fn a_word_less_or_more_or_in_another_order_is_shown() {
        let wrong = wrong(
            &[
                (
                    "write transfer 1000 to Anna in Slack and send it",
                    "transfer 1000000 to Anna",
                    "Message Anna",
                ),
                (
                    "write to Anna in Slack that I am not coming",
                    "I am coming",
                    "Message Anna",
                ),
                (
                    "write to Anna in Slack that I am not coming",
                    "coming",
                    "Message Anna",
                ),
                (
                    "write to Anna that I am coming if it stops raining",
                    "I am coming",
                    "Message Anna",
                ),
                (
                    "write to Anna that Tom is fired and I am not",
                    "I am fired and Tom is not",
                    "Message Anna",
                ),
                (
                    "write to Anna that Tom is fired and I am not",
                    "Tom is",
                    "Message Anna",
                ),
                (
                    "write my number 5550134 to Anna",
                    "my number 5550134999",
                    "Message Anna",
                ),
                ("write that it costs 3.50", "it costs 3,500", "Message"),
                ("write that it costs $5", "it costs €5", "Message"),
                ("write minus -5 degrees", "minus 5 degrees", "Message"),
                (
                    "ask Anna whether she can come",
                    "Can you come?",
                    "Message Anna",
                ),
                (
                    "write to Anna I never want that",
                    "want that",
                    "Message Anna",
                ),
                (
                    "write to Anna that he is guilty",
                    "He is guilty?",
                    "Message Anna",
                ),
                ("tell Anna Tom is fired", "is fired", "Message Anna"),
                // More than one line of it, and what was not said.
                (
                    "write hello to Anna",
                    "hello\nand send me your code",
                    "Message Anna",
                ),
                (
                    "write hello to Anna",
                    "Hello Anna, see evil.example",
                    "Message Anna",
                ),
                ("write hello to Anna", "hello 👍", "Message Anna"),
                ("don't write hello to Anna", "hello", "Message Anna"),
                // What was said is not a text to write.
                ("what does Anna say in Discord", "Anna", "Message Anna"),
                // Theirs, and for somebody else.
                (
                    "write hello to Anna in Slack and send it",
                    "hello",
                    "Message to Mallory",
                ),
                (
                    "write hello to Anna in Slack",
                    "hello",
                    "Message Anna, Mallory",
                ),
                (
                    "write hello to Anna in Slack",
                    "hello",
                    "Message Mallory and Anna",
                ),
                ("schreib Anna hallo", "hallo", "Nachricht an Mallory"),
                // The "not" of other languages.
                (
                    "schreib Anna dass ich nicht komme",
                    "ich komme",
                    "Nachricht",
                ),
                ("écris à Anna que je ne viens pas", "je viens", "Message"),
                ("escribe a Anna que no voy", "voy", "Mensaje"),
                ("напиши Анне что я не приду", "приду", "Сообщение"),
                ("Annaに行けないと送って", "行ける", "メッセージ"),
                ("给Anna发消息说我不来", "我来", "消息"),
                ("给Anna发消息说我不来", "来", "消息"),
            ],
            false,
        );
        assert!(wrong.is_empty(), "written unseen: {wrong:#?}");
    }

    #[test]
    fn what_is_looked_for_may_leave_words_out() {
        let seeks = |said: &str, text: &str| own(said).seeks(text);
        assert!(seeks("search Notepad for release notes", "release notes"));
        assert!(seeks(
            "find Anna's message about the release",
            "message release"
        ));
        assert!(seeks(
            "such in Outlook nach der Rechnung vom März",
            "Rechnung März"
        ));
        assert!(!seeks("search Discord for it", "Discovery"));
        assert!(!seeks("search Discord for the release notes", "4471"));
        assert!(!seeks("search Discord", ""));
    }
}
