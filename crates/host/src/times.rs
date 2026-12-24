//! Times as people say them, in the languages Ask is spoken to in most:
//! "half an hour", "tomorrow at 9", "um halb sieben", "17h30", "一个半小时".
//!
//! Every word has to be known and has to fit, or there is no time: a wrong one
//! is worse than none. All languages share one table, and where a word means
//! two things ("um" is "at" in German and "one" in Portuguese) the next one
//! decides. An hour that fits both halves of the day is asked about, unless
//! nobody would mean the other one.
use crate::widgets::when;

const SECOND: u64 = 1000;
const MINUTE: u64 = 60 * SECOND;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
/// The hour of a day that was named without one: "remind me tomorrow".
const NINE: u16 = 9;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Morning,
    Afternoon,
    Evening,
    Night,
}
use Part::*;
#[derive(Clone, Copy, Debug, PartialEq)]
enum Word {
    Number(f64),
    /// With a nought before it, as in "07:30".
    Two(u16),
    /// "17.30", which is a time of the day or a number.
    Dot(u16, u16),
    /// "A" and its like: one, where something that can be counted follows.
    One,
    Unit(u64),
    /// "час": one of them, in a language that has no article to say so.
    Lone(u64),
    Half,
    Quarter,
    /// "Halb", "wpół do": half an hour before what follows.
    HalfTo,
    And,
    /// The same where minutes can follow it: "siete y veinte".
    Plus,
    /// "Ten to six", and "seis menos cuarto".
    To,
    Less,
    Past,
    Colon,
    /// The hour before it is one of 24.
    Clock,
    /// "3時", which may be in either half of the day.
    Hour,
    Am,
    Pm,
    Of(Part),
    Noon,
    Midnight,
    /// Days from today.
    Day(i64),
    /// Nought is a Sunday.
    Weekday(i64),
    /// A length follows it, or came before it.
    In,
    At,
    /// The same in a language that writes its hours up to 24.
    Around,
    This,
    Next,
    Filler,
}
use Word::*;

/// Several words that are one.
const TOGETHER: &[(&str, &str)] = &[
    ("the day after tomorrow", "overmorrow"),
    ("day after tomorrow", "overmorrow"),
    ("depois de amanha", "overmorrow"),
    ("pasado manana", "overmorrow"),
    ("apres demain", "overmorrow"),
    ("in the morning", "morning"),
    ("de la manana", "morning"),
    ("por la manana", "morning"),
    ("en la manana", "morning"),
    ("am morgen", "morning"),
    ("in der fruh", "morning"),
    ("heute morgen", "today morning"),
    ("morgen fruh", "tomorrow morning"),
    ("in the afternoon", "afternoon"),
    ("en la tarde", "afternoon"),
    ("apres midi", "afternoon"),
    ("po poludniu", "afternoon"),
    ("ogleden sonra", "afternoon"),
    ("in the evening", "evening"),
    ("en la noche", "night"),
    ("in der nacht", "night"),
    ("w nocy", "night"),
    ("tonight", "today night"),
    ("stasera", "today evening"),
    ("stanotte", "today night"),
    ("gece yarisi", "midnight"),
    ("meia noite", "midnight"),
    ("meio dia", "noon"),
    ("wpol do", "halb"),
    ("i pol", "bucuk"),
    ("o clock", "oclock"),
    ("dentro de", "in"),
    ("daqui a", "in"),
    ("from now", "later"),
    ("por favor", "please"),
];

fn table(word: &str) -> Option<Word> {
    Some(match word {
        "zero" | "null" => Number(0.),
        "one" | "eins" | "uno" | "jeden" | "jedna" | "pierwsza" | "pierwszej" | "один" | "одна"
        | "одну" | "первого" | "een" => Number(1.),
        "two" | "zwei" | "zwo" | "dos" | "deux" | "dois" | "duas" | "due" | "dwa" | "dwie"
        | "druga" | "drugiej" | "два" | "две" | "второго" | "iki" | "twee" => {
            Number(2.)
        }
        "three" | "drei" | "tres" | "trois" | "tre" | "trzy" | "trzecia" | "trzeciej" | "три"
        | "третьего" | "uc" | "drie" => Number(3.),
        "four"
        | "vier"
        | "cuatro"
        | "quatre"
        | "quatro"
        | "quattro"
        | "cztery"
        | "czwarta"
        | "czwartej"
        | "четыре"
        | "четвертого"
        | "dort" => Number(4.),
        "five" | "funf" | "cinco" | "cinq" | "cinque" | "piec" | "piata" | "piatej" | "пять"
        | "пятого" | "bes" | "vijf" => Number(5.),
        "six" | "sechs" | "seis" | "sei" | "szesc" | "szosta" | "szostej" | "шесть" | "шестого"
        | "alti" | "zes" => Number(6.),
        "seven" | "sieben" | "siete" | "sept" | "sete" | "sette" | "siedem" | "siodma"
        | "siodmej" | "семь" | "седьмого" | "yedi" | "zeven" => Number(7.),
        "eight" | "acht" | "ocho" | "huit" | "oito" | "otto" | "osiem" | "osma" | "osmej"
        | "восемь" | "восьмого" | "sekiz" => Number(8.),
        "nine" | "neun" | "nueve" | "neuf" | "nove" | "dziewiec" | "dziewiata" | "dziewiatej"
        | "девять" | "девятого" | "dokuz" | "negen" => Number(9.),
        "ten" | "zehn" | "diez" | "dix" | "dez" | "dieci" | "dziesiec" | "dziesiata"
        | "dziesiatej" | "десять" | "десятого" | "tien" => Number(10.),
        "eleven"
        | "elf"
        | "once"
        | "onze"
        | "undici"
        | "jedenascie"
        | "jedenasta"
        | "jedenastej"
        | "одиннадцать"
        | "одиннадцатого" => Number(11.),
        "twelve"
        | "zwolf"
        | "doce"
        | "douze"
        | "doze"
        | "dodici"
        | "dwanascie"
        | "dwunasta"
        | "dwunastej"
        | "двенадцать"
        | "двенадцатого"
        | "twaalf" => Number(12.),
        "thirteen" | "dreizehn" | "trece" | "treize" | "treze" | "tredici" | "trzynastej" => {
            Number(13.)
        }
        "fourteen" | "vierzehn" | "catorce" | "quatorze" | "catorze" | "quattordici"
        | "czternastej" => Number(14.),
        "fifteen"
        | "funfzehn"
        | "quince"
        | "quinze"
        | "quindici"
        | "pietnascie"
        | "pietnastej"
        | "пятнадцать" => Number(15.),
        "sixteen" | "sechzehn" | "dieciseis" | "seize" | "dezesseis" | "dezasseis" | "sedici"
        | "szesnastej" => Number(16.),
        "seventeen" | "siebzehn" | "diecisiete" | "dezessete" | "dezassete" | "diciassette"
        | "siedemnastej" => Number(17.),
        "eighteen" | "achtzehn" | "dieciocho" | "dezoito" | "diciotto" | "osiemnastej" => {
            Number(18.)
        }
        "nineteen" | "neunzehn" | "diecinueve" | "dezenove" | "dezanove" | "diciannove"
        | "dziewietnastej" => Number(19.),
        "twenty" | "zwanzig" | "veinte" | "vingt" | "vinte" | "venti" | "dwadziescia"
        | "dwudziestej" | "двадцать" | "yirmi" => Number(20.),
        "veinticinco" | "venticinque" => Number(25.),
        "thirty" | "dreissig" | "treinta" | "trente" | "trinta" | "trenta" | "trzydziesci"
        | "тридцать" | "otuz" => Number(30.),
        "trentacinque" => Number(35.),
        "forty" | "vierzig" | "cuarenta" | "quarante" | "quarenta" | "quaranta"
        | "czterdziesci" | "сорок" | "kirk" => Number(40.),
        "quarantacinque" => Number(45.),
        "fifty" | "funfzig" | "cincuenta" | "cinquante" | "cinquenta" | "cinquanta"
        | "piecdziesiat" | "пятьдесят" | "elli" => Number(50.),
        "sixty" | "sechzig" | "sesenta" | "soixante" | "sessenta" | "sessanta" => Number(60.),
        "ninety" | "neunzig" | "noventa" | "novanta" => Number(90.),
        "a" | "an" | "ein" | "eine" | "einen" | "einer" | "un" | "una" | "une" | "um" | "uma"
        | "bir" => One,
        "anderthalb" | "eineinhalb" | "poltorej" | "полтора" | "полутора" => {
            Number(1.5)
        }
        "zweieinhalb" => Number(2.5),

        "h" | "hr" | "hrs" | "hour" | "hours" | "stunde" | "stunden" | "std" | "hora" | "horas"
        | "heure" | "heures" | "ora" | "ore" | "godzina" | "godziny" | "godzin" | "часа"
        | "часов" | "saat" => Unit(HOUR),
        "godzine" | "час" => Lone(HOUR),
        "m" | "min" | "mins" | "minute" | "minutes" | "minuten" | "minuto" | "minutos"
        | "minuti" | "minuta" | "minuty" | "minut" | "минута" | "минуты" | "минут" | "dakika" => {
            Unit(MINUTE)
        }
        "минуту" => Lone(MINUTE),
        "s" | "sec" | "secs" | "second" | "seconds" | "sekunde" | "sekunden" | "sek"
        | "segundo" | "segundos" | "seconde" | "secondes" | "secondo" | "secondi" | "sekunda"
        | "sekundy" | "sekund" | "секунда" | "секунду" | "секунды" | "секунд" | "saniye" => {
            Unit(SECOND)
        }
        "day" | "days" | "tag" | "tage" | "tagen" | "dia" | "dias" | "jour" | "jours"
        | "giorno" | "giorni" | "dzien" | "dni" | "день" | "дней" | "gun" => Unit(DAY),
        "week" | "weeks" | "woche" | "wochen" | "semana" | "semanas" | "semaine" | "semaines"
        | "settimana" | "settimane" | "tygodnie" | "недели" | "hafta" => Unit(7 * DAY),
        "tydzien" | "неделю" => Lone(7 * DAY),

        "half" | "halbe" | "halben" | "media" | "demi" | "demie" | "meia" | "mezza" | "mezzo"
        | "mezz" | "pol" | "yarim" | "bucuk" => Half,
        "quarter" | "quarters" | "viertel" | "cuarto" | "cuartos" | "quart" | "quarts"
        | "quarto" | "quarti" | "kwadrans" | "четверть" | "ceyrek" => Quarter,
        "halb" | "половина" | "половине" => HalfTo,
        "and" | "und" | "i" | "и" | "ve" => And,
        "y" | "et" | "e" => Plus,
        "to" | "till" | "vor" => To,
        "menos" | "moins" | "meno" => Less,
        "past" | "nach" => Past,

        "uhr" => Clock,
        "oclock" => Hour,
        "am" => Am,
        "pm" => Pm,
        "morning" | "morgens" | "vormittag" | "vormittags" | "fruh" | "matin" | "manha"
        | "mattina" | "mattino" | "rano" | "утра" | "утром" | "sabah" => Of(Morning),
        "afternoon" | "nachmittag" | "nachmittags" | "tarde" | "pomeriggio" | "popoludniu"
        | "дня" => Of(Afternoon),
        "evening" | "abend" | "abends" | "soir" | "sera" | "wieczorem" | "wieczor" | "вечера"
        | "вечером" | "aksam" => Of(Evening),
        "night" | "nachts" | "noche" | "nuit" | "noite" | "notte" | "ночи" | "gece" => {
            Of(Night)
        }
        "noon" | "midday" | "mittag" | "mittags" | "mediodia" | "midi" | "mezzogiorno"
        | "poludnie" | "полдень" | "oglen" => Noon,
        "midnight" | "mitternacht" | "medianoche" | "minuit" | "mezzanotte" | "polnoc"
        | "polnocy" | "полночь" => Midnight,

        "today" | "heute" | "hoy" | "aujourdhui" | "hoje" | "oggi" | "dzis" | "dzisiaj"
        | "сегодня" | "bugun" => Day(0),
        "tomorrow" | "morgen" | "manana" | "demain" | "amanha" | "domani" | "jutro" | "завтра"
        | "yarin" => Day(1),
        "overmorrow" | "ubermorgen" | "dopodomani" | "pojutrze" | "послезавтра" => {
            Day(2)
        }
        "sunday"
        | "sonntag"
        | "domingo"
        | "dimanche"
        | "domenica"
        | "niedziele"
        | "воскресенье"
        | "pazar" => Weekday(0),
        "monday"
        | "montag"
        | "lunes"
        | "lundi"
        | "segunda"
        | "lunedi"
        | "poniedzialek"
        | "понедельник"
        | "pazartesi" => Weekday(1),
        "tuesday" | "dienstag" | "martes" | "mardi" | "terca" | "martedi" | "wtorek"
        | "вторник" | "sali" => Weekday(2),
        "wednesday" | "mittwoch" | "miercoles" | "mercredi" | "quarta" | "mercoledi" | "srode"
        | "среду" | "carsamba" => Weekday(3),
        "thursday" | "donnerstag" | "jueves" | "jeudi" | "quinta" | "giovedi" | "czwartek"
        | "четверг" | "persembe" => Weekday(4),
        "friday" | "freitag" | "viernes" | "vendredi" | "sexta" | "venerdi" | "piatek"
        | "пятницу" | "cuma" => Weekday(5),
        "saturday" | "samstag" | "sonnabend" | "sabado" | "samedi" | "sabato" | "sobote"
        | "субботу" | "cumartesi" => Weekday(6),

        "in" | "en" | "em" | "dans" | "za" | "na" | "через" | "tra" | "fra" | "sonra" | "later" => {
            In
        }
        "at" | "as" => At,
        "alle" | "all" | "o" | "w" | "we" | "в" | "во" => Around,
        "this" | "esta" | "este" | "ce" | "cet" | "bu" => This,
        "next" | "nachste" | "nachsten" | "proxima" | "proximo" | "prochaine" | "prochain"
        | "prossima" | "prossimo" => Next,
        "of" | "the" | "de" | "da" | "do" | "d" | "l" | "la" | "las" | "le" | "les" | "il"
        | "el" | "al" | "ao" | "del" | "della" | "di" | "du" | "von" | "der" | "die" | "das"
        | "dem" | "te" | "ta" | "for" | "fur" | "para" | "per" | "por" | "pour" | "pendant"
        | "durante" | "please" | "bitte" | "feira" => Filler,
        _ => return None,
    })
}
/// The letters of the table: small, and in the Latin ones without marks.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'ą' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'ę' => 'e',
            'í' | 'ì' | 'î' | 'ï' | 'ı' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' | 'ć' => 'c',
            'ñ' | 'ń' => 'n',
            'ś' | 'ş' => 's',
            'ź' | 'ż' => 'z',
            'ğ' => 'g',
            'ł' => 'l',
            'ё' => 'е',
            'ß' => {
                out.push('s');
                's'
            }
            '：' => ':',
            '０'..='９' => (b'0' + (c as u32 - '０' as u32) as u8) as char,
            '\u{300}'..='\u{36f}' => continue,
            c => c,
        };
        out.push(c)
    }
    out
}

/// What there is in Chinese, Japanese and Korean, as words of the table.
const EAST: &[(&str, &str)] = &[
    ("半个小时", "30 min"),
    ("半個小時", "30 min"),
    ("半小时", "30 min"),
    ("半小時", "30 min"),
    ("半時間", "30 min"),
    ("반 시간", "30 min"),
    ("반시간", "30 min"),
    ("時間半", "h 30 min"),
    ("시간 반", "h 30 min"),
    ("시간반", "h 30 min"),
    ("个半小时", "h 30 min"),
    ("個半小時", "h 30 min"),
    ("一刻钟", "15 min"),
    ("一刻鐘", "15 min"),
    ("点半", "oclock 30"),
    ("點半", "oclock 30"),
    ("時半", "oclock 30"),
    ("시 반", "oclock 30"),
    ("시반", "oclock 30"),
    ("个小时", "h"),
    ("個小時", "h"),
    ("小时", "h"),
    ("小時", "h"),
    ("時間", "h"),
    ("시간", "h"),
    ("分钟", "min"),
    ("分鐘", "min"),
    ("分間", "min"),
    ("分", "min"),
    ("분", "min"),
    ("秒钟", "sec"),
    ("秒鐘", "sec"),
    ("秒間", "sec"),
    ("秒", "sec"),
    ("초", "sec"),
    ("天", "day"),
    ("日後", "day later"),
    ("일 후", "day later"),
    ("周", "week"),
    ("週間", "week"),
    ("주일", "week"),
    ("真夜中", "midnight"),
    ("午夜", "midnight"),
    ("半夜", "midnight"),
    ("자정", "midnight"),
    ("正午", "noon"),
    ("中午", "noon"),
    ("정오", "noon"),
    ("午前", "morning"),
    ("上午", "morning"),
    ("오전", "morning"),
    ("午後", "afternoon"),
    ("下午", "afternoon"),
    ("오후", "afternoon"),
    ("早上", "morning"),
    ("早晨", "morning"),
    ("朝", "morning"),
    ("아침", "morning"),
    ("晚上", "evening"),
    ("傍晚", "evening"),
    ("夜", "evening"),
    ("저녁", "evening"),
    ("今日", "today"),
    ("今天", "today"),
    ("오늘", "today"),
    ("今晚", "today evening"),
    ("今夜", "today evening"),
    ("오늘 밤", "today night"),
    ("明日", "tomorrow"),
    ("明天", "tomorrow"),
    ("내일", "tomorrow"),
    ("明早", "tomorrow morning"),
    ("明晚", "tomorrow evening"),
    ("明後日", "overmorrow"),
    ("后天", "overmorrow"),
    ("後天", "overmorrow"),
    ("모레", "overmorrow"),
    ("日曜", "sunday"),
    ("月曜", "monday"),
    ("火曜", "tuesday"),
    ("水曜", "wednesday"),
    ("木曜", "thursday"),
    ("金曜", "friday"),
    ("土曜", "saturday"),
    ("星期日", "sunday"),
    ("星期天", "sunday"),
    ("星期一", "monday"),
    ("星期二", "tuesday"),
    ("星期三", "wednesday"),
    ("星期四", "thursday"),
    ("星期五", "friday"),
    ("星期六", "saturday"),
    ("周日", "sunday"),
    ("周一", "monday"),
    ("周二", "tuesday"),
    ("周三", "wednesday"),
    ("周四", "thursday"),
    ("周五", "friday"),
    ("周六", "saturday"),
    ("일요일", "sunday"),
    ("월요일", "monday"),
    ("화요일", "tuesday"),
    ("수요일", "wednesday"),
    ("목요일", "thursday"),
    ("금요일", "friday"),
    ("토요일", "saturday"),
    ("点钟", "oclock"),
    ("點鐘", "oclock"),
    ("点", "oclock"),
    ("點", "oclock"),
    ("時", "oclock"),
    ("시", "oclock"),
    ("以后", "later"),
    ("之后", "later"),
    ("以後", "later"),
    ("之後", "later"),
    ("后", "later"),
    ("後", "later"),
    ("뒤", "later"),
    ("후", "later"),
    ("日", ""),
    ("に", ""),
    ("の", ""),
    ("で", ""),
    ("在", ""),
    ("에", ""),
    ("、", ""),
    // How hours are counted in Korean.
    ("한", "1"),
    ("두", "2"),
    ("세", "3"),
    ("네", "4"),
    ("다섯", "5"),
    ("여섯", "6"),
    ("일곱", "7"),
    ("여덟", "8"),
    ("아홉", "9"),
    ("열", "10"),
    ("열한", "11"),
    ("열두", "12"),
];
/// These languages have no spaces to go by: at every place the longest part
/// that is known is taken.
fn east(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let fits = |part: &&(&str, &str)| rest.starts_with(part.0);
        let part = EAST.iter().filter(fits).max_by_key(|(from, _)| from.len());
        match part {
            Some((from, to)) => {
                out.push(' ');
                out.push_str(to);
                out.push(' ');
                rest = &rest[from.len()..]
            }
            None => {
                out.push(c);
                rest = &rest[c.len_utf8()..]
            }
        }
    }
    digits(&out)
}
/// "十五" is 15, "二十五" and "이십오" are 25.
fn digits(text: &str) -> String {
    let digit = |c: char| {
        const SIGNS: [&str; 10] = [
            "〇零영",
            "一일",
            "二两兩이",
            "三삼",
            "四사",
            "五오",
            "六육",
            "七칠",
            "八팔",
            "九구",
        ];
        SIGNS.iter().position(|s| s.contains(c))
    };
    let counts = |c: &char| digit(*c).is_some() || matches!(c, '十' | '십');
    let mut out = String::new();
    let mut signs = text.chars().peekable();
    while let Some(c) = signs.next() {
        if !counts(&c) {
            out.push(c);
            continue;
        }
        let (mut all, mut last) = (0usize, 0usize);
        let mut at = Some(c);
        while let Some(c) = at {
            match digit(c) {
                Some(d) => last = last.saturating_mul(10).saturating_add(d),
                None => {
                    all = all.saturating_add(last.max(1).saturating_mul(10));
                    last = 0
                }
            }
            at = signs.next_if(counts)
        }
        out.push_str(&all.saturating_add(last).to_string())
    }
    out
}

/// The words of a time. `None` where one of them is not known.
fn words(spec: &str) -> Option<Vec<Word>> {
    let mut text = plain(spec);
    let eastern = |c: char| matches!(c as u32, 0x3040..=0x30FF | 0x3400..=0x9FFF | 0xAC00..=0xD7AF);
    if text.contains(eastern) {
        text = east(&text)
    }
    let text = text
        .replace("a.m", "am")
        .replace("p.m", "pm")
        .replace("aujourd'hui", "aujourdhui")
        .replace("aujourd’hui", "aujourdhui");
    let mut all = vec![];
    for part in text.split(|c: char| c.is_whitespace() || matches!(c, '\'' | '’')) {
        // Less than nothing is no time, and a dash alone is a slip.
        if part.starts_with('-') || part.contains("--") {
            return None;
        }
        part.split(['-', '–', '!', '?', ';'])
            .for_each(|part| split(part, &mut all))
    }
    // Before some of them are put together: "heute Morgen" is no English.
    let german = all.iter().any(|word| german(word));
    let mut text = format!(" {} ", all.join(" "));
    for (from, to) in TOGETHER {
        text = text.replace(&format!(" {from} "), &format!(" {to} "))
    }
    let parts: Vec<&str> = text.split_whitespace().collect();
    let mut out: Vec<Word> = vec![];
    for (i, part) in parts.iter().enumerate() {
        let next = parts.get(i + 1).copied();
        let word = match (*part, next) {
            ("half" | "halbe", Some(hour)) if half_before(hour, german) => HalfTo,
            _ => known(part, next)?,
        };
        // "forty five", "quarenta e cinco", "on beş".
        if let (Number(n), false) = (word, part.starts_with(|c: char| c.is_ascii_digit())) {
            let and = matches!(out.last(), Some(And | Plus));
            let at = out.len().checked_sub(1 + usize::from(and));
            if let Some((at, Number(tens))) = at.map(|at| (at, out[at])) {
                let turkish = tens == 10. && parts[i - 1] == "on";
                let joins = [20., 30., 40., 50.].contains(&tens) || turkish;
                if joins && (1. ..10.).contains(&n) && n.fract() == 0. {
                    out.truncate(at);
                    out.push(Number(tens + n));
                    continue;
                }
            }
        }
        out.push(word)
    }
    Some(out)
}
/// Whether a word around an hour is a Dutch or a German one.
fn german(word: &str) -> bool {
    const THEIRS: &[&str] = &[
        "om",
        "um",
        "uhr",
        "heute",
        "morgen",
        "morgens",
        "ubermorgen",
        "fruh",
        "vormittags",
        "mittags",
        "nachmittags",
        "abends",
        "nachts",
        "mittwoch",
    ];
    THEIRS.contains(&word) || word.ends_with("tag") || word.ends_with("abend")
}
/// Whether "half" before this hour takes half an hour from it. "Half eight" is
/// 8:30 in English, and "half acht" is 7:30 in Dutch and wherever a German
/// writes it so. The word for the hour tells which it is, and a digit leaves
/// that to the words around it. With none around it is English, as Sable is.
fn half_before(hour: &str, german: bool) -> bool {
    const ENGLISH: &[&str] = &[
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
        "twelve",
    ];
    match hour.starts_with(|c: char| c.is_ascii_digit()) {
        true => german,
        false => matches!(table(hour), Some(Number(_))) && !ENGLISH.contains(&hour),
    }
}
/// Letters and digits apart: "17h30", "10min", "7:30". "1.5" stays whole.
fn split(part: &str, out: &mut Vec<String>) {
    let mut now = String::new();
    let mut signs = part.chars().peekable();
    while let Some(c) = signs.next() {
        let number = now.starts_with(|c: char| c.is_ascii_digit());
        let decimal = signs.peek().is_some_and(char::is_ascii_digit) && !now.contains('.');
        match c {
            // "1,5 Stunden" has the other comma.
            '.' | ',' if number && decimal => now.push('.'),
            '.' | ',' | ':' => {
                out.push(std::mem::take(&mut now));
                if c == ':' {
                    out.push(":".into())
                }
            }
            c => {
                if number != c.is_ascii_digit() {
                    out.push(std::mem::take(&mut now))
                }
                now.push(c)
            }
        }
    }
    out.push(now)
}
fn known(part: &str, next: Option<&str>) -> Option<Word> {
    if part == ":" {
        return Some(Colon);
    }
    if part.starts_with(|c: char| c.is_ascii_digit()) {
        return Some(match part.split_once('.') {
            Some((h, m)) if m.len() == 2 => Dot(h.parse().ok()?, m.parse().ok()?),
            Some((_, m)) if m.len() != 1 => return None,
            None if part.len() == 2 && part.starts_with('0') => Two(part.parse().ok()?),
            _ => Number(part.parse().ok()?),
        });
    }
    let after = next.and_then(table);
    let counts = matches!(after, Some(Unit(_) | Lone(_) | Half | Quarter));
    match part {
        // Ten in Turkish, and what stands before a day in English.
        "on" => {
            let number = matches!(after, Some(Number(_) | One | Half | Unit(_)));
            return Some(if number { Number(10.) } else { Filler });
        }
        // "Um 6 Uhr am Abend", "am Freitag".
        "am" if next
            .is_some_and(|n| n.ends_with("tag") || n.ends_with("abend") || n == "mittwoch") =>
        {
            return Some(Filler)
        }
        // "A las 5", "um 7".
        "a" if !counts => return Some(At),
        "um" if !counts => return Some(Around),
        // "At" in Dutch. In Swedish it is "in": "om 10 min".
        "om" | "um" if next == Some("half") => return Some(Around),
        // "Bir buçuk saat" is one and a half, "eine halbe Stunde" is a half.
        "bir" if next == Some("bucuk") => return Some(Number(1.)),
        _ => {}
    }
    if let Some(word) = table(part) {
        return Some(word);
    }
    // "Fünfundvierzig".
    if let Some((one, tens)) = part.split_once("und") {
        return match (table(one)?, table(tens)?) {
            (Number(n), Number(tens)) if n < 10. && tens >= 20. => Some(Number(tens + n)),
            (One, Number(tens)) if tens >= 20. => Some(Number(tens + 1.)),
            _ => None,
        };
    }
    // "Beşte", "yedide", "onda": at that hour.
    let stem = ["de", "da", "te", "ta"]
        .iter()
        .find_map(|end| part.strip_suffix(end))?;
    match table(stem) {
        Some(n @ (Number(_) | Half)) => Some(n),
        None if stem == "on" => Some(Number(10.)),
        _ => None,
    }
}

/// One word that is a whole length.
const LENGTHS: &[(&str, &str)] = &[
    ("dreiviertelstunde", "45 min"),
    ("viertelstunde", "15 min"),
    ("полчаса", "30 min"),
];
/// How long a length is, in milliseconds. `None` where it is none, and for a
/// time of the day.
fn length_of(words: &[Word]) -> Option<u64> {
    let words: Vec<Word> = words
        .iter()
        .copied()
        .filter(|w| !matches!(w, In | Filler))
        .collect();
    let mut total = 0.;
    // What is counted until its unit comes, and the last unit there was.
    let (mut count, mut last): (Option<f64>, Option<u64>) = (None, None);
    let (mut article, mut lone) = (false, false);
    let mut before = Filler;
    for (i, word) in words.iter().enumerate() {
        let next = words.get(i + 1);
        match *word {
            And | Plus | Next => {}
            Number(_) | Two(_) | Dot(..) if count.is_some() || lone => return None,
            Number(n) => count = Some(n),
            Two(n) => count = Some(n.into()),
            Dot(whole, part) => count = Some(f64::from(whole) + f64::from(part) / 100.),
            One if count.is_some() => {}
            One => (count, article) = (Some(1.), true),
            Half | Quarter => {
                let part = if *word == Half { 0.5 } else { 0.25 };
                let unit = matches!(next, Some(Unit(_) | Lone(_) | One));
                match (count, last) {
                    // "An hour and a half", "hora y media".
                    (None, Some(of)) if !unit => total += part * of as f64,
                    (Some(_), Some(of)) if article && !unit => {
                        total += part * of as f64;
                        count = None
                    }
                    (None, _) => count = Some(part),
                    // "A half", "three quarters", "two and a half".
                    (Some(_), _) if article => count = Some(part),
                    (Some(n), _) if *word == Quarter && matches!(before, Number(_)) => {
                        count = Some(n * part)
                    }
                    (Some(n), _) => count = Some(n + part),
                }
                article = false
            }
            Unit(unit) | Lone(unit) => {
                if last.is_some_and(|last| unit >= last) {
                    return None;
                }
                let n = match count.take() {
                    Some(n) => n,
                    None => {
                        // "Через час", "hora y media", "next week".
                        let one = matches!(word, Lone(_)) || before == Next;
                        let half = matches!(next, Some(And | Plus | Half));
                        if last.is_some() || !one && !half {
                            return None;
                        }
                        lone = true;
                        1.
                    }
                };
                total += n * unit as f64;
                (last, article) = (Some(unit), false)
            }
            _ => return None,
        }
        before = *word
    }
    if matches!(before, And | Plus) {
        return None;
    }
    // "1h30".
    if let Some(n) = count {
        let below = match last? {
            HOUR => MINUTE,
            MINUTE => SECOND,
            _ => return None,
        };
        if article || n.fract() != 0. || n >= 60. {
            return None;
        }
        total += n * below as f64
    }
    (last.is_some() && total >= 1. && total <= 366. * DAY as f64).then_some(total.round() as u64)
}
/// The words of it, with those that are whole lengths taken apart.
fn read_words(spec: &str) -> Option<Vec<Word>> {
    let mut text = plain(spec);
    if let Some((word, minutes)) = LENGTHS.iter().find(|(word, _)| text.contains(word)) {
        // "Eine Viertelstunde" is one of them.
        let around = words(&text.replace(word, " "))?;
        if !around.iter().all(|w| matches!(w, In | Filler | One)) {
            return None;
        }
        text = format!("in {minutes}")
    }
    words(&text)
}
fn whole_length(words: &[Word]) -> Option<u64> {
    let clock = words.iter().any(|w| matches!(w, At | Around));
    (!clock).then(|| length_of(words)).flatten()
}
/// How long a timer runs, in milliseconds: from one second to a day.
pub fn length(spec: &str) -> Option<u64> {
    whole_length(&read_words(spec)?).filter(|ms| (SECOND..=DAY).contains(ms))
}

/// A time of a day, as far as it was said.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Said {
    /// The day, counted from today.
    day: Option<i64>,
    weekday: Option<i64>,
    /// 24 is the end of the day, and more is after it.
    hour: u16,
    minute: u16,
    /// It can only be in the one half of the day.
    sure: bool,
    /// Sure only as it was counted up to 24.
    counted: bool,
}
fn clock_of(words: &[Word]) -> Option<Said> {
    let (mut day, mut weekday, mut part) = (None, None, None);
    let (mut am, mut pm, mut at24, mut around, mut this) = (false, false, false, false, false);
    let mut rest = vec![];
    for (i, word) in words.iter().enumerate() {
        match *word {
            Day(n) if day.is_none() => day = Some(n),
            Weekday(n) if weekday.is_none() => weekday = Some(n),
            Of(p) if part.is_none() => part = Some(p),
            Am => am = true,
            Pm => pm = true,
            Around => around = true,
            This => this = true,
            At | Filler | Next => {}
            // "В час дня", and "saat 7", "alle ore 17".
            Lone(HOUR) if rest.is_empty() => {
                at24 = true;
                rest.extend([Number(1.), Colon])
            }
            Unit(HOUR) if rest.is_empty() => {}
            Clock | Unit(HOUR) | Lone(HOUR) => {
                at24 = true;
                rest.push(Colon)
            }
            Unit(MINUTE) if !rest.is_empty() => {}
            One => rest.push(Number(1.)),
            Plus if matches!(words.get(i + 1), Some(Number(_))) => {}
            Plus => rest.push(And),
            In | Day(_) | Weekday(_) | Of(_) | Unit(_) | Lone(_) => return None,
            word => rest.push(word),
        }
    }
    if this && day.is_none() && weekday.is_none() {
        day = Some(0)
    }
    let whole = |n: f64| (n.fract() == 0. && (0. ..60.).contains(&n)).then_some(n as u16);
    // The hour before one is twelve.
    let before = |h: f64| match whole(h)? {
        0 => None,
        1 => Some(12),
        h => Some(h - 1),
    };
    let mut two = false;
    let (hour, minute) = match rest.as_slice() {
        [] => match part {
            // "Tomorrow morning", "tonight".
            Some(Morning) => (NINE, 0),
            Some(Afternoon) => (15, 0),
            Some(Evening | Night) => (20, 0),
            None if day.is_some_and(|d| d > 0) || weekday.is_some() => (NINE, 0),
            None => return None,
        },
        [Noon] => (12, 0),
        [Midnight] => (24, 0),
        [Number(h)] | [Number(h), Colon | Hour] => (whole(*h)?, 0),
        [Dot(h, m)] | [Dot(h, m), Colon] => (*h, *m),
        [Two(h)] | [Two(h), Colon | Hour] => {
            two = true;
            (*h, 0)
        }
        [h @ (Number(_) | Two(_)), Colon | Hour, m @ (Number(_) | Two(_))]
        | [h @ (Number(_) | Two(_)), Colon | Hour, m @ (Number(_) | Two(_)), Colon] => {
            let of = |w: &Word| match w {
                Number(n) => whole(*n),
                Two(n) => Some(*n),
                _ => None,
            };
            two = matches!(h, Two(_));
            (of(h)?, of(m)?)
        }
        // "Seven thirty", and never "7 5".
        [Number(h), Number(m)] if *m >= 10. => (whole(*h)?, whole(*m)?),
        [Number(h), Half]
        | [Number(h), And, Half]
        | [Number(h), Colon, Half]
        | [Number(h), Colon, And, Half]
        | [Half, Past, Number(h)]
        | [Half, Number(h)] => (whole(*h)?, 30),
        [Number(h), Quarter]
        | [Number(h), And, Quarter]
        | [Number(h), Colon, And, Quarter]
        | [Quarter, Past, Number(h)]
        | [Number(1.), Quarter, Past, Number(h)] => (whole(*h)?, 15),
        [HalfTo, Number(h)] => (before(*h)?, 30),
        [Quarter, To, Number(h)]
        | [Number(1.), Quarter, To, Number(h)]
        | [Number(h), Less, Quarter]
        | [Number(h), Less, Number(1.), Quarter]
        | [Number(h), Colon, Less, Quarter] => (before(*h)?, 45),
        [Number(m), Past, Number(h)] => (whole(*h)?, whole(*m)?),
        [Number(m), To, Number(h)]
        | [Number(h), Less, Number(m)]
        | [Number(h), Colon, Less, Number(m)]
            if *m >= 1. =>
        {
            (before(*h)?, 60 - whole(*m)?)
        }
        _ => return None,
    };
    let named = matches!(rest.as_slice(), [] | [Noon | Midnight]);
    if hour > 24 || minute > 59 || hour == 24 && minute > 0 {
        return None;
    }
    if (am || pm) && !(1..=12).contains(&hour) {
        return None;
    }
    let written = around && matches!(rest.as_slice(), [_, Colon, ..] | [Dot(..), ..]);
    let exact = named || two || am || pm || hour > 12 || hour == 0;
    let mut said = Said {
        day,
        weekday,
        hour,
        minute,
        sure: exact || at24 || written || part.is_some(),
        counted: !exact && part.is_none(),
    };
    if am || pm {
        said.hour = hour % 12 + if pm { 12 } else { 0 }
    } else if let (Some(part), false, true) = (part, named, hour <= 12) {
        said.hour = match part {
            Morning => hour % 12,
            Afternoon => hour % 12 + 12,
            Evening if hour == 12 => 24,
            Evening => hour + 12,
            // "At 11 at night", "tonight at 1", "at 2 at night".
            Night if (6..12).contains(&hour) || day == Some(0) && hour == 5 => hour + 12,
            Night if hour == 12 || day == Some(0) => hour % 12 + 24,
            Night => hour,
        }
    }
    Some(said)
}

/// When something is to happen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Due {
    /// In so many milliseconds.
    In(u64),
    /// On this day, counted from the first of 1970, at this time.
    On(i64, u16, u16),
    /// At this hour or twelve later, on this day or the next time it is that.
    Either(Option<i64>, u16, u16),
}
/// Why there is no time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum No {
    Unknown,
    Past,
    Repeats,
}
impl No {
    pub fn says(self) -> &'static str {
        match self {
            No::Unknown => "Say a time like “in 15 minutes” or “at 7:30 PM”",
            No::Past => "That time has already passed",
            No::Repeats => "Sable can’t set repeating reminders yet. Say a single time",
        }
    }
}
/// Whether something is to come again and again, which no entry can.
fn repeats(spec: &str) -> bool {
    const EVERY: &[&str] = &[
        "every",
        "each",
        "daily",
        "weekly",
        "jede",
        "jeder",
        "taglich",
        "wochentlich",
        "cada",
        "todos",
        "todas",
        "chaque",
        "tous",
        "toutes",
        "ogni",
        "tutti",
        "codziennie",
        "kazdy",
        "каждый",
        "каждую",
        "каждое",
        "ежедневно",
        "her",
    ];
    let text = plain(spec);
    // "Jeden" is every in German, and one in Polish.
    let german = ["tag", "morgen", "abend", "woch"]
        .iter()
        .any(|w| text.contains(w));
    text.split(|c: char| !c.is_alphanumeric())
        .any(|w| EVERY.contains(&w) || w == "jeden" && german)
        || ["毎", "每", "매일", "매주"]
            .iter()
            .any(|w| text.contains(w))
}
/// The next time it is this late, or that time on that day.
fn on(day: Option<i64>, hour: u16, minute: u16, today: i64, now: (u16, u16)) -> Result<Due, No> {
    // Midnight is the end of a day.
    let (ahead, hour) = (i64::from(hour / 24), hour % 24);
    let over = (hour, minute) <= now;
    match day.map(|day| day + ahead) {
        Some(day) if day < today || day == today && over => Err(No::Past),
        Some(day) => Ok(Due::On(day, hour, minute)),
        None => Ok(Due::On(today + i64::from(over), hour, minute)),
    }
}
/// What somebody said, as seen from this day and minute. An alarm may well be
/// for five in the morning, and a reminder at five is not.
fn read(spec: &str, alarm: bool, today: i64, now: (u16, u16)) -> Result<Due, No> {
    if repeats(spec) {
        return Err(No::Repeats);
    }
    let words = read_words(spec).ok_or(No::Unknown)?;
    // "17h30" is a time of the day, and "1h30" a length.
    let clock = match words.as_slice() {
        [Number(h), Unit(HOUR)] => (13. ..24.).contains(h),
        [Number(h), Unit(HOUR), Number(_) | Two(_)] => (6. ..24.).contains(h),
        _ => false,
    };
    if let (Some(ms), false) = (whole_length(&words), clock) {
        return if ms >= SECOND {
            Ok(Due::In(ms))
        } else {
            Err(No::Unknown)
        };
    }
    let said = clock_of(&words).ok_or(No::Unknown)?;
    let (hour, minute) = (said.hour, said.minute);
    let day = match (said.day, said.weekday) {
        (Some(_), Some(_)) => return Err(No::Unknown),
        (Some(n), None) => Some(today + n),
        (None, Some(n)) => {
            // Friday on a Friday is the next one.
            let ahead = (n - when::weekday(today) as i64).rem_euclid(7);
            Some(today + if ahead == 0 { 7 } else { ahead })
        }
        (None, None) => None,
    };
    let later = day.is_some_and(|d| d > today);
    let small = !alarm && (1..=5).contains(&hour);
    if said.sure && !(said.counted && small) || hour == 12 {
        return on(day, hour, minute, today, now);
    }
    let hour = match hour {
        // Nobody is reminded of anything at three in the morning.
        1..=5 if !alarm => hour + 12,
        9..=11 if later => hour,
        4..=8 if later && alarm => hour,
        _ => {
            let halves = [hour, hour + 12].map(|h| on(day, h, minute, today, now).is_ok());
            match halves {
                [true, true] => return Ok(Due::Either(day, hour, minute)),
                [false, true] => hour + 12,
                _ => hour,
            }
        }
    };
    on(day, hour, minute, today, now)
}
fn seen_from() -> (i64, (u16, u16)) {
    let now = when::now();
    (when::day_of(&now), (now.wHour, now.wMinute))
}
/// What somebody said, as seen from now.
pub fn due(spec: &str, alarm: bool) -> Result<Due, No> {
    let (today, now) = seen_from();
    read(spec, alarm, today, now)
}
/// The hour that was chosen of the two.
pub fn at(day: Option<i64>, hour: u16, minute: u16) -> Result<Due, No> {
    let (today, now) = seen_from();
    on(day, hour, minute, today, now)
}
/// The moment of it. `None` while there are two, and for an hour that a day
/// does not have, as its clock was put forward.
pub fn moment(due: Due) -> Option<u64> {
    match due {
        Due::In(ms) => artifacts::now_ms().checked_add(ms),
        Due::On(day, hour, minute) => {
            let (year, month, date) = when::date(day);
            let local = windows::Win32::Foundation::SYSTEMTIME {
                wYear: year as u16,
                wMonth: month as u16,
                wDay: date as u16,
                wHour: hour,
                wMinute: minute,
                ..Default::default()
            };
            let ms = when::moment(&local)?;
            let back = when::local(ms)?;
            ((back.wHour, back.wMinute) == (hour, minute)).then_some(ms)
        }
        Due::Either(..) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_is_understood_as_people_say_it() {
        for (minutes, all) in [
            (
                10.,
                &[
                    "10 minutes",
                    "10 minute",
                    "ten minute",
                    "ten minutes",
                    "for 10 minutes",
                    "in 10 min",
                    "10min",
                    "10 Minuten",
                    "zehn Minuten",
                    "in 10 Minuten",
                    "diez minutos",
                    "10 minutos",
                    "en diez minutos",
                    "dentro de 10 minutos",
                    "dix minutes",
                    "dans 10 minutes",
                    "dieci minuti",
                    "tra 10 minuti",
                    "dez minutos",
                    "daqui a 10 minutos",
                    "10 minut",
                    "za dziesięć minut",
                    "10 минут",
                    "десять минут",
                    "через 10 минут",
                    "10 dakika",
                    "on dakika",
                    "on dakika sonra",
                    "10分",
                    "１０分",
                    "10分間",
                    "十分",
                    "十分钟",
                    "10分钟",
                    "10分鐘後",
                    "10분",
                    "십 분",
                    "10분 후",
                ][..],
            ),
            (
                30.,
                &[
                    "half an hour",
                    "a half hour",
                    "half hour",
                    "half-hour",
                    "in half an hour",
                    "eine halbe Stunde",
                    "in einer halben Stunde",
                    "media hora",
                    "en media hora",
                    "une demi-heure",
                    "dans une demi-heure",
                    "mezz'ora",
                    "tra mezz’ora",
                    "meia hora",
                    "pół godziny",
                    "полчаса",
                    "через полчаса",
                    "yarım saat",
                    "30分",
                    "半時間",
                    "半小时",
                    "半个小时",
                    "半小時",
                    "반 시간",
                    "삼십 분",
                ],
            ),
            (
                90.,
                &[
                    "an hour and a half",
                    "an hour and a half please",
                    "one and a half hours",
                    "1.5 hours",
                    "1,5 Stunden",
                    "anderthalb Stunden",
                    "eineinhalb Stunden",
                    "una hora y media",
                    "hora y media",
                    "une heure et demie",
                    "uma hora e meia",
                    "un'ora e mezza",
                    "półtorej godziny",
                    "полтора часа",
                    "bir buçuk saat",
                    "1時間半",
                    "一个半小时",
                    "한 시간 반",
                    "1h30",
                    "1 h 30 min",
                    "1 hour 30 minutes",
                ],
            ),
            (
                15.,
                &[
                    "a quarter of an hour",
                    "quarter of an hour",
                    "eine Viertelstunde",
                    "in einer Viertelstunde",
                    "un cuarto de hora",
                    "un quart d'heure",
                    "um quarto de hora",
                    "un quarto d'ora",
                    "fifteen minutes",
                    "on beş dakika",
                    "пятнадцать минут",
                    "十五分",
                    "一刻钟",
                    "15 min.",
                ],
            ),
            (
                45.,
                &[
                    "forty five minutes",
                    "forty-five minutes",
                    "three quarters of an hour",
                    "eine Dreiviertelstunde",
                    "fünfundvierzig Minuten",
                    "cuarenta y cinco minutos",
                    "quarante-cinq minutes",
                    "quarenta e cinco minutos",
                    "quarantacinque minuti",
                    "сорок пять минут",
                    "kırk beş dakika",
                    "四十五分钟",
                    "사십오 분",
                ],
            ),
            (
                1.5,
                &[
                    "90 seconds",
                    "a minute and a half",
                    "90 Sekunden",
                    "90秒",
                    "90s",
                ],
            ),
            (
                2.5,
                &[
                    "two and a half minutes",
                    "2.5 minutes",
                    "zweieinhalb Minuten",
                ],
            ),
            (
                60.,
                &[
                    "an hour",
                    "in an hour",
                    "an hour from now",
                    "eine Stunde",
                    "una hora",
                    "une heure",
                    "un'ora",
                    "godzinę",
                    "час",
                    "через час",
                    "bir saat",
                    "1時間",
                    "一小时",
                    "한 시간",
                    "1 hour please",
                ],
            ),
            (
                80.,
                &[
                    "1 hour 20 minutes",
                    "1 hour and 20 minutes",
                    "1h 20m",
                    "1 hour, 20 minutes",
                ],
            ),
            (25., &["twenty-five minutes", "in twenty-five minutes"]),
            (65., &["for 1 hour and 5 minutes"]),
            (70. / 60., &["1 minute 10 seconds"]),
            (135., &["two and a quarter hours"]),
            (660., &["十一个小时"]),
            (690., &["十一个半小时"]),
            (1440., &["24 hours", "24h", "a day"]),
        ] {
            for spec in all {
                let came = length(spec).map(|ms| ms as f64 / MINUTE as f64);
                assert_eq!(came, Some(minutes), "{spec}");
            }
        }
        for spec in [
            "",
            "45",
            "ten",
            "at 5",
            "at 4 pm",
            "5 PM",
            "17:30",
            "7 Uhr",
            "um 5",
            "saat 7",
            "tomorrow at 9",
            "0 minutes",
            "0 seconds",
            "25 hours",
            "2 days",
            "99999999999999999 hours",
            "-5 minutes",
            "in -5 minutes",
            "5 -- 6 minutes",
            "5-6 minutes",
            "5 or 6 minutes",
            "minutes",
            "10.000 minutes",
            "10 minutes to stretch",
            "5 minutes and open notes",
            "10 minutes 1 hour",
            "10 20 minutes",
            "0.2 seconds",
            "half",
            "two halves",
            "10 bananas",
            "an hour and",
        ] {
            assert_eq!(length(spec), None, "{spec}");
        }
    }

    /// A Thursday, at ten past two in the afternoon.
    const TODAY: i64 = 20_811;
    const NOW: (u16, u16) = (14, 10);
    fn at(spec: &str) -> Result<Due, No> {
        read(spec, false, TODAY, NOW)
    }
    #[test]
    fn a_time_is_understood_as_people_say_it() {
        assert_eq!(when::weekday(TODAY), 4);
        for ((day, hour, minute), all) in [
            (
                (0, 17, 30),
                &[
                    "17:30",
                    "at 17:30",
                    "5:30 PM",
                    "at 5:30 p.m.",
                    "at 5:30",
                    "at half past five",
                    "half five",
                    "five thirty",
                    "today at 5:30",
                    "um 17:30",
                    "17 Uhr 30",
                    "um 17.30 Uhr",
                    "um 5:30",
                    "halb sechs",
                    "um halb sechs",
                    "um halb sechs abends",
                    "a las 5 y media de la tarde",
                    "a las 17:30",
                    "à 17:30",
                    "à 17h30",
                    "17h30",
                    "à cinq heures et demie du soir",
                    "às 17h30",
                    "às cinco e meia da tarde",
                    "alle 17:30",
                    "alle cinque e mezza del pomeriggio",
                    "o 17:30",
                    "wpół do szóstej po południu",
                    "в 17:30",
                    "в половине шестого вечера",
                    "saat 17:30'da",
                    "beş buçukta",
                    "17時30分",
                    "午後5時半",
                    "下午5点半",
                    "下午五點半",
                    "오후 5시 반",
                    "오후 다섯 시 반",
                ][..],
            ),
            (
                (0, 17, 0),
                &[
                    "at 5",
                    "at five",
                    "5 pm",
                    "5PM",
                    "at 5 o'clock",
                    "at 5 in the afternoon",
                    "tonight at 5",
                    "17 Uhr",
                    "um 17 Uhr",
                    "um 5",
                    "um fünf",
                    "um 5 Uhr",
                    "a las cinco",
                    "a las 5 de la tarde",
                    "à 17 heures",
                    "à 17h",
                    "17h",
                    "às 17h",
                    "alle 5",
                    "alle ore 17",
                    "o piątej",
                    "o siedemnastej",
                    "в 5 вечера",
                    "в пять",
                    "saat 5'te",
                    "saat beşte",
                    "17時に",
                    "午後5時",
                    "下午5点",
                    "17点",
                    "오후 5시에",
                ],
            ),
            (
                (1, 9, 0),
                &[
                    "tomorrow at 9",
                    "tomorrow at 9 am",
                    "9 am tomorrow",
                    "tomorrow",
                    "tomorrow morning",
                    "at 9 am",
                    "9 Uhr",
                    "morgen um 9",
                    "morgen um 9 Uhr",
                    "morgen früh",
                    "um 9 am Morgen",
                    "mañana a las 9",
                    "mañana por la mañana",
                    "a las 9 de la mañana",
                    "demain à 9h",
                    "demain matin",
                    "amanhã às 9",
                    "domani alle 9",
                    "domani mattina",
                    "jutro o 9",
                    "jutro rano",
                    "завтра в 9",
                    "завтра утром",
                    "yarın 9'da",
                    "yarın saat 9'da",
                    "yarın sabah",
                    "明日9時",
                    "明日の朝9時に",
                    "明天9点",
                    "明天早上9点",
                    "내일 9시에",
                    "내일 아침 9시",
                    "on friday",
                    "friday at 9 am",
                    "am Freitag um 9",
                    "el viernes a las 9",
                    "vendredi à 9 heures",
                    "sexta-feira às 9",
                    "w piątek o 9",
                    "в пятницу",
                    "金曜日の9時",
                    "星期五9点",
                    "금요일 9시",
                ],
            ),
            (
                (1, 12, 0),
                &[
                    "at noon",
                    "noon",
                    "for noon",
                    "noon tomorrow",
                    "at 12",
                    "mittags",
                    "a mediodía",
                    "à midi",
                    "ao meio-dia",
                    "a mezzogiorno",
                    "w południe",
                    "正午",
                    "中午",
                    "정오에",
                ],
            ),
            ((1, 12, 30), &["halb eins", "at half past twelve"]),
            (
                (1, 0, 0),
                &[
                    "at midnight",
                    "tonight at midnight",
                    "tonight at 12",
                    "um Mitternacht",
                    "à minuit",
                    "午夜",
                    "12 am",
                ],
            ),
            (
                (1, 1, 0),
                &["tonight at 1", "at 1 at night", "в час ночи", "1 am"],
            ),
            (
                (1, 13, 0),
                &["a la una", "all'una", "um eins", "в час дня", "at one"],
            ),
            (
                (0, 20, 0),
                &[
                    "tonight",
                    "this evening",
                    "tonight at 8",
                    "heute Abend",
                    "heute Abend um 8",
                    "esta noche",
                    "ce soir",
                    "stasera",
                    "hoje à noite",
                    "dziś wieczorem",
                    "сегодня вечером",
                    "bu akşam",
                    "今晚",
                    "今晚8点",
                    "at 8 in the evening",
                    "at 8 at night",
                    "heute um 20 Uhr",
                    "夜の8時",
                ],
            ),
            (
                (4, 9, 0),
                &[
                    "on monday",
                    "next monday",
                    "am Montag",
                    "lundi",
                    "월요일",
                    "周一",
                ],
            ),
            ((7, 9, 0), &["on thursday"]),
            ((0, 19, 30), &["for 7:30 PM", "at 7:30 p.m."]),
            ((1, 8, 30), &["for 8:30 a.m."]),
            (
                (2, 18, 0),
                &["the day after tomorrow at 6 pm", "übermorgen um 18 Uhr"],
            ),
            (
                (1, 17, 0),
                &["tomorrow at 5", "5 tomorrow", "morgen um 5 Uhr"],
            ),
            (
                (1, 5, 0),
                &["5 am tomorrow", "tomorrow at 5 in the morning", "05:00"],
            ),
            (
                (0, 16, 45),
                &[
                    "at quarter to five",
                    "a quarter to 5",
                    "Viertel vor fünf",
                    "cinco menos cuarto",
                ],
            ),
            (
                (0, 17, 15),
                &[
                    "quarter past five",
                    "à cinq heures et quart",
                    "cinco y cuarto",
                ],
            ),
            (
                (0, 17, 20),
                &["twenty past five", "cinco y veinte", "zwanzig nach fünf"],
            ),
            (
                (0, 16, 50),
                &["ten to five", "cinco menos diez", "cinq heures moins dix"],
            ),
            (
                (1, 7, 30),
                &[
                    "07:30",
                    "um 7:30",
                    "7h30",
                    "à 7h30",
                    "7 Uhr 30",
                    "7:30 am",
                    "tomorrow at 7:30 am",
                ],
            ),
        ] {
            for spec in all {
                assert_eq!(at(spec), Ok(Due::On(TODAY + day, hour, minute)), "{spec}");
            }
        }
        for (spec, ms) in [
            ("in 20 minutes", 20 * MINUTE),
            ("15 minutes", 15 * MINUTE),
            ("in 1.5 hours", 90 * MINUTE),
            ("1h30", 90 * MINUTE),
            ("in 24 hours", DAY),
            ("in 2 days", 2 * DAY),
            ("in einer Woche", 7 * DAY),
            ("next week", 7 * DAY),
            ("3天后", 3 * DAY),
        ] {
            assert_eq!(at(spec), Ok(Due::In(ms)), "{spec}");
        }
        for spec in [
            "",
            "soon",
            "at",
            "at 25",
            "at 25:00",
            "at 5:75",
            "at 11:72 AM",
            "13 pm",
            "7 5",
            "in 5",
            "in 0 minutes",
            "in 999999999999999999 hours",
            "at five or six",
            "at 5 and 6",
            "at 9 to stand up",
            "yesterday at 9",
            "next week or so",
            "monday tomorrow",
            "7:30:15",
            "tomorrow in 2 hours",
            "-5",
        ] {
            assert_eq!(at(spec), Err(No::Unknown), "{spec}");
        }
        for spec in [
            "today at 9 am",
            "this morning",
            "today at 1",
            "heute um 9 Uhr",
        ] {
            assert_eq!(at(spec), Err(No::Past), "{spec}");
        }
        for spec in [
            "every day at 9",
            "jeden Tag um 9",
            "cada día a las 9",
            "tous les jours à 9h",
            "codziennie o 9",
            "каждый день в 9",
            "毎日9時",
            "每天9点",
        ] {
            assert_eq!(at(spec), Err(No::Repeats), "{spec}");
        }
    }
    #[test]
    fn where_both_halves_of_the_day_fit_there_are_two() {
        for spec in [
            "at 7",
            "at seven",
            "seven",
            "7",
            "for 7",
            "um 7",
            "a las 7",
            "alle 7",
            "saat 7'de",
            "7時",
            "7点",
            "7시에",
            "at 7 o'clock",
        ] {
            assert_eq!(at(spec), Ok(Due::Either(None, 7, 0)), "{spec}");
        }
        assert_eq!(at("at 7:30"), Ok(Due::Either(None, 7, 30)));
        assert_eq!(at("seven thirty"), Ok(Due::Either(None, 7, 30)));
        assert_eq!(at("at half past six"), Ok(Due::Either(None, 6, 30)));
        assert_eq!(at("tomorrow at 7"), Ok(Due::Either(Some(TODAY + 1), 7, 0)));
        // An alarm at five may be for the early bird, and one for tomorrow is.
        let alarm = |spec| read(spec, true, TODAY, NOW);
        assert_eq!(alarm("at 5"), Ok(Due::Either(None, 5, 0)));
        assert_eq!(alarm("um 5 Uhr"), Ok(Due::On(TODAY + 1, 5, 0)));
        assert_eq!(alarm("for 7 tomorrow"), Ok(Due::On(TODAY + 1, 7, 0)));
        assert_eq!(alarm("for 6:30 am"), Ok(Due::On(TODAY + 1, 6, 30)));
        // Only one of them is left of this day.
        assert_eq!(at("today at 7"), Ok(Due::On(TODAY, 19, 0)));
        let early = read("today at 7", false, TODAY, (5, 0));
        assert_eq!(early, Ok(Due::Either(Some(TODAY), 7, 0)));
        // The half that was chosen, as it is next.
        assert_eq!(on(None, 7, 0, TODAY, NOW), Ok(Due::On(TODAY + 1, 7, 0)));
        assert_eq!(on(None, 19, 0, TODAY, NOW), Ok(Due::On(TODAY, 19, 0)));
        assert_eq!(on(Some(TODAY), 7, 0, TODAY, NOW), Err(No::Past));
    }
    /// The attack: "half acht" is an hour late.
    #[test]
    fn half_goes_by_the_language_around_it() {
        for (spec, hour) in [
            ("half acht", 7),
            ("om half acht", 7),
            ("Om half 8", 7),
            ("half zeven", 6),
            ("om half negen", 8),
            ("om half tien", 9),
            ("half elf", 10),
            ("om half twaalf", 11),
            ("halb acht", 7),
            ("um halb acht", 7),
            ("um halb 8", 7),
            ("um half 8", 7),
            ("halbe acht", 7),
            ("half eight", 8),
            ("at half eight", 8),
            ("half-eight", 8),
            ("half past eight", 8),
            ("half ten", 10),
            ("half eleven", 11),
            ("half 8", 8),
            ("at half 8", 8),
            ("в половине восьмого", 7),
            ("wpół do ósmej", 7),
        ] {
            assert_eq!(at(spec), Ok(Due::Either(None, hour, 30)), "{spec}");
        }
        for (spec, day, hour) in [
            ("half een", 1, 12),
            ("half one", 1, 13),
            ("half twee", 1, 13),
            ("om half drie", 0, 14),
            ("om half vier", 0, 15),
            ("om half vijf", 0, 16),
            ("om half zes", 0, 17),
            ("at half eight pm", 0, 20),
            ("half acht pm", 0, 19),
            ("heute Abend half 8", 0, 19),
            ("tonight at half 8", 0, 20),
            ("morgen half 9 abends", 1, 20),
            ("heute morgen half 8", 0, 7),
            ("Freitag half 8 abends", 1, 19),
            ("tomorrow half 8 in the evening", 1, 20),
            ("в половине восьмого утра", 1, 7),
        ] {
            let came = read(spec, false, TODAY, NOW);
            let due = match (day, hour) {
                (0, ..=13) => Err(No::Past),
                _ => Ok(Due::On(TODAY + day, hour, 30)),
            };
            assert_eq!(came, due, "{spec}");
        }
        // It is no hour that follows, and no time that Dutch is half known in.
        assert_eq!(length("half an hour"), Some(30 * MINUTE));
        assert_eq!(length("eine halbe Stunde"), Some(30 * MINUTE));
        for spec in ["om 10 min", "om 8", "een half uur", "half acht uur"] {
            assert_eq!(at(spec), Err(No::Unknown), "{spec}");
        }
    }
    #[test]
    fn a_moment_is_on_the_clock_of_this_pc() {
        let now = artifacts::now_ms();
        let soon = moment(Due::In(MINUTE)).unwrap();
        assert!((now + MINUTE..now + MINUTE + 5000).contains(&soon));
        let today = when::day_of(&when::now());
        let noon = moment(Due::On(today + 1, 12, 0)).unwrap();
        let local = when::local(noon).unwrap();
        assert_eq!((local.wHour, local.wMinute), (12, 0));
        assert_eq!(when::day_of(&local), today + 1);
        assert_eq!(moment(Due::Either(None, 7, 0)), None);
    }
    /// Nobody says a time that long, and one that came from a model is no
    /// reason to be slow.
    #[test]
    fn a_long_text_is_over_at_once() {
        for part in ["on ", "halb ", "1h", "十", "9.", "in the "] {
            let started = std::time::Instant::now();
            let _ = due(&part.repeat(20_000), false);
            assert!(started.elapsed().as_secs() < 3, "{part}");
        }
    }
}
