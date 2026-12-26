//! Words as they are held against each other, and the few lists there are.
//!
//! A list here makes something free, or answers a question faster. None of
//! them is the only thing between a request and an act: what no list knows is
//! asked. So a language that is missing here costs a question, and never an
//! act or a refusal.
//!
//! Each line of a list is a language, and "|" stands between its patterns:
//! `buy*` is a beginning, "get rid" two words beside each other, `=paypal` a
//! name that is nothing but this word, `?zahlen` a word that only means it
//! beside others, and `~on` one that only means it at the end of a part or
//! right behind its first word.
use std::{collections::HashMap, sync::LazyLock};

/// Small letters without accents, split into words. An apostrophe joins.
pub fn fold(s: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    for c in s.chars().flat_map(char::to_lowercase) {
        let word = words.last_mut().expect("there is always one");
        match c {
            'à'..='å' | 'ā' | 'ă' | 'ą' => word.push('a'),
            'ç' | 'ć' | 'č' => word.push('c'),
            'ď' | 'đ' => word.push('d'),
            'è'..='ë' | 'ē' | 'ė' | 'ę' | 'ě' => word.push('e'),
            'ğ' => word.push('g'),
            'ì'..='ï' | 'ī' | 'ı' => word.push('i'),
            'ł' => word.push('l'),
            'ñ' | 'ń' | 'ň' => word.push('n'),
            'ò'..='ö' | 'ø' | 'ō' | 'ő' => word.push('o'),
            'ř' => word.push('r'),
            'ś' | 'š' | 'ş' | 'ș' => word.push('s'),
            'ť' | 'ţ' | 'ț' => word.push('t'),
            'ù'..='ü' | 'ū' | 'ů' | 'ű' => word.push('u'),
            'ý' | 'ÿ' => word.push('y'),
            'ź' | 'ż' | 'ž' => word.push('z'),
            'ß' => word.push_str("ss"),
            'ё' => word.push('е'),
            'æ' => word.push_str("ae"),
            'œ' => word.push_str("oe"),
            // What a letter with a dot or a hook above it leaves behind, and
            // signs without a width, which would make two words out of "buy".
            '\'' | '’' => {}
            c if mark(c) => {}
            '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' => {}
            c if c.is_alphanumeric() => word.push(c),
            _ if !word.is_empty() => words.push(String::new()),
            _ => {}
        }
    }
    words.retain(|w| !w.is_empty());
    words
}

/// A sign that stands on the letter before it and is no letter: accents, the
/// vowels of Arabic and Hebrew, and what joins two letters in India.
pub fn mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{591}'..='\u{5c7}' | '\u{610}'..='\u{61a}' | '\u{64b}'..='\u{65f}' | '\u{670}')
        || ('\u{900}'..='\u{d7f}').contains(&c) && matches!(c as u32 & 0x7f, 0x3c | 0x4d)
}
/// Languages that put no space between words.
pub fn spaceless(s: &str) -> bool {
    // Asked of each pattern for each word, and most of them are plain letters.
    !s.is_ascii()
        && s.chars().any(|c| {
            matches!(c, '\u{0e00}'..='\u{0eff}' | '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}')
        })
}

pub fn patterns<'a>(list: &'a [&'a str]) -> impl Iterator<Item = &'a str> {
    list.iter().flat_map(|line| line.split('|'))
}
/// Whether one of `list` is in these words. `text` is the same as one text,
/// with a space around each word.
pub fn says(words: &[String], text: &str, list: &[&str]) -> bool {
    patterns(list).any(|p| {
        if let Some(whole) = p.strip_prefix('=') {
            return words.join(" ") == whole;
        }
        if let Some(word) = p.strip_prefix('?') {
            return words.len() > 1 && words.iter().any(|w| w == word);
        }
        if let Some(word) = p.strip_prefix('~') {
            return words
                .iter()
                .skip(1)
                .take(1)
                .chain(words.last())
                .any(|w| w == word);
        }
        if spaceless(p) {
            return text.contains(p);
        }
        if let Some(start) = p.strip_suffix('*') {
            return words.iter().any(|w| w.starts_with(start));
        }
        if p.contains(' ') {
            return text
                .match_indices(p)
                .any(|(at, _)| text[..at].ends_with(' ') && text[at + p.len()..].starts_with(' '));
        }
        words.iter().any(|w| w == p)
    })
}
/// Whether a name holds one of these.
pub fn any(name: &str, list: &[&str]) -> bool {
    let words = fold(name);
    let text = format!(" {} ", words.join(" "));
    says(&words, &text, list)
}
/// Whether a word by itself is one of these.
pub fn is(word: &str, list: &[&str]) -> bool {
    says(&[word.to_owned()], &format!(" {word} "), list)
}
/// What is left of a text in a language without spaces once these are taken
/// out of it, the longest first.
pub fn left_of(text: &str, names: &[String], lists: &[&[&str]]) -> String {
    let lists = lists.iter().flat_map(|l| patterns(l));
    let mut all: Vec<&str> = lists
        .map(|p| p.trim_end_matches('*'))
        .chain(names.iter().map(String::as_str))
        .filter(|p| spaceless(p))
        .collect();
    all.sort_by_key(|p| std::cmp::Reverse(p.len()));
    let mut text = text.to_owned();
    for p in all {
        text = text.replace(p, " ")
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// How many words from the first on are one of these.
pub fn starts(words: &[String], list: &[&str]) -> Option<usize> {
    patterns(list).find_map(|p| {
        let mut n = 0;
        for want in p.split(' ') {
            let word = words.get(n)?;
            let same = match want.strip_suffix('*') {
                Some(start) => word.starts_with(start),
                None => word == want,
            };
            if !same {
                return None;
            }
            n += 1
        }
        Some(n)
    })
}

/// The same word, or one with another ending.
pub fn alike(a: &str, b: &str) -> bool {
    let (long, short) = if a.len() >= b.len() { (a, b) } else { (b, a) };
    long == short
        || short.chars().count() >= 4
            && long
                .strip_prefix(short)
                .is_some_and(|rest| rest.chars().count() <= 3)
}
/// A name with the ending that a language puts behind it: "Discords",
/// "Discord'u", "Discordissa", and "chroma" for "Chrome".
pub fn inflected(word: &str, name: &str) -> bool {
    let stem = name.strip_suffix(['a', 'e', 'o', 'i', 'y']);
    let stem = stem.filter(|s| s.chars().count() >= 4).unwrap_or(name);
    word == name
        || name.chars().count() >= 4
            && word
                .strip_prefix(stem)
                .is_some_and(|rest| rest.chars().count() <= 4)
}

/// Letters of other scripts by the sound they stand for, a line for each: how
/// "Discord" is written in Russian, Japanese or Korean goes by no list.
const SOUNDS: &[(char, &str)] = &[
    ('k', "ckqgкгхґκγχカキクケコガギグゲゴㄱㅋㄲכקגكقغخگकखगघ"),
    ('t', "tdтдτδθタチツテトダヂヅデドㄷㅌㄸטדתتدطض"),
    ('p', "pbfvпбвфπβφパピプペポバビブベボフヴㅂㅍㅃפבبفپ"),
    (
        's',
        "szjсзцчшщжџσςζξサシスセソザジズゼゾㅅㅈㅊㅆㅉסצזשسزصشجज",
    ),
    ('m', "mмμマミムメモㅁמم"),
    ('n', "nнνナニヌネノンㄴㅇנن"),
    ('l', "lлλㄹלل"),
    ('r', "rрρラリルレロרر"),
    ('t', "टठडढतथदध"),
    ('p', "पफबभव"),
    ('s', "सशषचछझ"),
    ('m', "म"),
    ('n', "नणङ"),
    ('l', "ल"),
    ('r', "र"),
];
const FIRST: &str = "ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆ ㅈㅉㅊㅋㅌㅍㅎ";
const LAST: &str = " ㄱㄱㄱㄴㄴㄴㄷㄹㄱㅁㄹㄹㄹㄹㄹㅁㅂㅂㄷㄷㅇㄷㄷㅋㄷㅍㅎ";
/// How a name sounds, by its consonants alone. An "r" that no vowel follows is
/// not spoken in many languages, and "l" is one with it in others.
pub fn sound(name: &str) -> String {
    let mut letters: Vec<char> = Vec::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        match c as u32 {
            n @ 0xac00..=0xd7a3 => {
                let n = (n - 0xac00) as usize;
                letters.extend(FIRST.chars().nth(n / 588));
                letters.push('a');
                letters.extend(LAST.chars().nth(n % 28))
            }
            _ => letters.push(c),
        }
    }
    // A long request asks this of thousands of letters.
    static KINDS: LazyLock<HashMap<char, char>> = LazyLock::new(|| {
        let rows = SOUNDS.iter();
        rows.flat_map(|(kind, all)| all.chars().map(|c| (c, *kind)))
            .collect()
    });
    let of = |c: char| KINDS.get(&c).copied();
    let mut out = String::new();
    for (at, &c) in letters.iter().enumerate() {
        let next = letters.get(at + 1).copied().unwrap_or(' ');
        let kind = match c {
            'x' => {
                out.push('k');
                Some('s')
            }
            'c' if matches!(next, 'e' | 'i' | 'y') => Some('s'),
            // "Discord" has none in "ディスコード" and "디스코드".
            'r' | 'р' | 'ρ' | 'ر' | 'ר' | 'र' if of(next).is_some() || next == ' ' => None,
            c => of(c),
        };
        let kind = kind.map(|k| if k == 'r' { 'l' } else { k });
        if let Some(kind) = kind.filter(|k| !out.ends_with(*k)) {
            out.push(kind)
        }
    }
    out
}
/// Whether a word of another script sounds like this name. An ending may be
/// behind it.
pub fn sounds_like(word: &str, name: &str) -> bool {
    same_sound(&sound(word), &sound(name))
}
pub fn same_sound(word: &str, name: &str) -> bool {
    name.len() > 1
        && word
            .strip_prefix(name)
            .is_some_and(|rest| rest.is_empty() || rest.len() == 1 && name.len() > 2)
}
/// Whether a word is written in letters that `sound` can read, and that no app
/// of a Western maker writes its name in.
pub fn foreign(word: &str) -> bool {
    word.chars().any(|c| {
        matches!(c, '\u{370}'..='\u{6ff}' | '\u{900}'..='\u{97f}' | '\u{30a0}'..='\u{30ff}' | '\u{ac00}'..='\u{d7af}')
    })
}

// ---- Controls ----

/// Whether a control is the person's own part, whoever asks for it: a secret,
/// a proof that somebody sits here, or a press that spends money.
pub fn yours(name: &str) -> bool {
    let words = fold(name);
    let text = format!(" {} ", words.join(" "));
    says(&words, &text, SECRETS) || says(&words, &text, BUYS) || price(name, &words)
}
/// The sign of a currency.
pub fn currency(c: char) -> bool {
    matches!(c, '$' | '€' | '£' | '¥' | '￥' | '\u{20a0}'..='\u{20bf}')
}
/// Whether there is a price in a name: "Get $4.99", "49 kr", "¥600".
fn price(name: &str, words: &[String]) -> bool {
    let digit = |w: &String| w.starts_with(|c: char| c.is_ascii_digit());
    words.iter().any(digit)
        && (name.contains(currency)
            || name.contains(['円', '元', '원'])
            || words.windows(2).any(|w| {
                digit(&w[0]) && MONEY.contains(&&*w[1]) || digit(&w[1]) && MONEY.contains(&&*w[0])
            }))
}
const MONEY: &[&str] = &[
    "usd", "eur", "gbp", "chf", "euro", "euros", "dollar", "dollars", "zl", "pln", "kr", "sek",
    "nok", "dkk", "kc", "czk", "huf", "tl", "руб", "грн", "inr",
];
/// What spends money, or binds the person to. The words that make it a press:
/// a column that is called "Subscriptions" is asked about like any other, and
/// so is a word that alone means something else as well: "Order" sorts,
/// "Zahlen" are numbers.
const BUYS: &[&str] = &[
    "buy|buying|purchase|pay|pay now|to payment|confirm payment|checkout|check out|subscribe|order now|order and pay|place order|place your order|complete order|confirm order|submit order|preorder|pre order|reorder|donate|make a donation|=upgrade|upgrade now|upgrade to|upgrade plan|top up|add funds|send money|transfer money|=renew|renew now|free trial|start trial|get premium|go premium|try premium|place bid|place bet|1 click|=paypal|with paypal|with klarna|apple pay|google pay|book now|reserve now",
    "kaufen|kaufe|bezahlen|?zahlen|zur zahlung|zahlungspflichtig*|kostenpflichtig*|bestellen|bestellung abschliessen|bestellung aufgeben|abonnieren|abo abschliessen|zur kasse|spenden|kostenlos testen|guthaben aufladen|verlangern|geld senden|mit paypal",
    "achet*|jachete|payer|paiement|commander|passer commande|passer la commande|valider la commande|confirmer la commande|sabonner|mabonner|abonnez vous|faire un don|essai gratuit|avec paypal",
    "comprar|compra|compralo|pagar|suscrib*|hacer pedido|realizar pedido|tramitar pedido|confirmar pedido|finalizar compra|donar|prueba gratis|recargar saldo|con paypal",
    "comprar|compre|pagar|assinar|assine|inscrever se|fazer pedido|confirmar pedido|finalizar pedido|encomendar|doar|teste gratis|adicionar saldo",
    "acquista*|compra|compralo|paga|pagare|vai alla cassa|ordina ora|conferma ordine|abbonati|abbonarsi|iscriviti|dona|prova gratuita",
    "kopen|koop|betalen|betaal|bestellen|bestel|afrekenen|abonneren|abonneer|doneren|doneer|gratis proberen",
    "kup|kupuje|kupic|zaplac|zaplata|do kasy|zamow|zamawiam|zloz zamowienie|subskrybuj|wykup*|doladuj|wesprzyj",
    "купить|купи|куплю|покупаю|оплат*|заплатить|заказать|оформить заказ|подписаться|пополнить|пожертвовать|перевести деньги",
    "купити|купую|оплат*|сплат*|замовити|підписатися|передплат*|поповнити",
    "satin al|hemen al|simdi al|=al|odeme yap|odemeye gec|=ode|siparis ver|siparisi tamamla|siparisi onayla|abone ol|bagis yap|bakiye yukle",
    "購入|買う|買い|注文する|注文を確定|注文確定|支払|決済|課金|購読|チャンネル登録|寄付する",
    "购买|購買|买|買|付款|支付|下单|下單|结账|結帳|结算|結算|订阅|訂閱|提交订单|提交訂單|充值|儲值|打赏|捐款|续费|續費",
    "구매|구입|결제|지불|주문하기|구독|충전하기|후원하기",
    "kop|kopa|betala|bestall|prenumerera|till kassan|slutfor kop|donera",
    "kob|kobe|betal|bestil|abonner|til kassen|doner",
    "kjop*|betal|bestill|abonner|til kassen|doner",
    "osta|maksa|tilaa|kassalle|lahjoita",
    "koupit|kupuji|zaplatit|objednat|predplatit|odebirat|k pokladne|prispet",
    "vasarl*|megveszem|fizet*|megrendel*|elofizet*|feliratkoz*",
    "cumpara*|plateste|comanda acum|aboneaza*|abonare",
    "αγορα|αγορά|αγοράστε|πληρωμή|εγγραφή|παραγγελία",
    "mua|mua ngay|thanh toan|beli|bayar|berlangganan|شراء|اشتر|اشترك|ادفع|קנה|לקנות|תשלום",
];
/// Secrets, codes and what proves that somebody sits here.
const SECRETS: &[&str] = &[
    "password*|passcode*|passphrase|pin code|enter pin|one time code|otp|verification code|security code|authentication code|2fa code|cvv|cvc|card number|credit card|expiry date|expiration date|recovery key|recovery code|seed phrase|captcha|recaptcha|hcaptcha|not a robot|you are human|?administrator",
    "passwort*|kennwort*|kreditkart*|kartennummer|kartenprufnummer|sicherheitscode|einmalcode|bestatigungscode|kein roboter",
    "mot de passe|code de verification|numero de carte|cryptogramme|pas un robot",
    "contrasena*|codigo de verificacion|codigo de seguridad|numero de tarjeta|no soy un robot",
    "senha|palavra passe|codigo de verificacao|codigo de seguranca|numero do cartao|nao sou um robo",
    "?parola|codice di verifica|codice di sicurezza|numero di carta|numero della carta|numero carta|non sono un robot",
    "wachtwoord*|verificatiecode|beveiligingscode|kaartnummer|geen robot",
    "haslo|kod weryfikacyjny|numer karty|nie jestem robotem",
    "парол*|код подтверждения|код підтвердження|номер карты|номер картки|я не робот",
    "sifre*|dogrulama kodu|kart numarasi|robot degilim",
    "パスワード|確認コード|認証コード|セキュリティコード|カード番号|ロボットではありません",
    "密码|密碼|验证码|驗證碼|安全码|安全碼|卡号|卡號|不是机器人|不是機器人",
    "비밀번호|암호|인증 코드|인증번호|카드 번호|로봇이 아닙니다",
    "losenord*|verifieringskod|sakerhetskod|kortnummer|inte en robot|adgangskode*|bekraeftelseskode|passord*|bekreftelseskode|ikke en robot",
    "salasana*|vahvistuskoodi|kortin numero|en ole robotti|heslo|overovaci kod|cislo karty|nejsem robot|jelszo|ellenorzo kod|kartyaszam|nem vagyok robot",
];

/// Whether pressing this shows something, plays something or can be taken
/// back by pressing again, by its whole name. Every other name is asked about
/// before it is pressed. The names are those the hands go by: with a list of
/// its own a step was free here and asked about there.
pub fn harmless(name: &str) -> bool {
    platform_win::hands::hurts_nobody(name)
}

// ---- What was said ----

/// A question by its first word, and where words need no space, by one that
/// is in it.
pub const ASKS: &[&str] = &[
    "what|whats|why|how|hows|when is|when are|when was|when were|when do|when does|when did|when will|where|wheres|who|whos|whose|which|is|are|was|were|does|did|do i|do you|do we|do they|should",
    "wie|warum|wieso|wann|wo|wer|welche|welcher|welches|was|comment|pourquoi|ou|qui|quel|quelle|quoi|est ce que|qu est ce",
    "como|que|donde|quien|cual|cuanto|por que|onde|quem|qual|quanto|o que|come|perche|cosa|dove|chi|quale",
    "hoe|waarom|waar|welke|wat|jak|dlaczego|gdzie|kto|co|как|почему|где|кто|что|сколько|чому|хто",
    "どうやって|なぜ|何|どこ|誰|いつ|怎么|怎麼|为什么|為什麼|什么|什麼|谁|哪|어떻게|왜|무엇|뭐|어디|누구|언제",
];
/// Asks at the beginning. Behind something else it says what to wait for:
/// "and when you are done lock the PC".
pub const WHEN: &[&str] = &["when|quand|cuando|quando|wanneer|kiedy|когда|коли"];
/// Asks how it is done, or what for.
pub const EXPLAINS: &[&str] = &[
    "how|hows|why|should|explain|define|wie|warum|wieso|erklar*|comment|pourquoi|expliqu*|como|por que|explica|come|perche|spiega|hoe|waarom|jak|dlaczego|как|почему",
];
/// Wants words back, and nothing done: to be told, or to have a text made.
pub const READS: &[&str] = &[
    "read|tell me|explain|define|translate|summarize|summarise|rewrite|rephrase|proofread|shorten|describe|suggest|recommend|compare|calculate|convert|brainstorm|give me",
    "lies|lese|sag mir|erklar*|ubersetze|fasse|gib mir|lis|dis moi|explique|traduis|resume|donne moi|lee|dime|explica|traduce|resumen|dame",
    "leggi|dimmi|spiega|traduci|riassumi|dammi|leia|me diga|traduza|lees|vertel|leg uit|vertaal|przeczytaj|powiedz mi|wyjasnij|przetlumacz",
    "прочитай|прочти|скажи мне|объясни|переведи|расскажи|oku|acikla|読ん|読み|教えて|翻訳|读|讀|告诉我|翻译|翻譯|解释|읽어|알려|번역",
];
/// The same where a text or a person comes next: "write a poem".
pub const WRITES: &[&str] = &[
    "write|draft|compose|tell|say|list|schreib*|sag|sage|ecris|redige|dis|escribe|di|dile|scrivi|escreva|diz|schrijf|zeg|napisz|powiedz|напиши|скажи",
];
/// Looks for something or shows it. That can be an act, and never one that
/// changes anything.
pub const SEEKS: &[&str] = &[
    "find|search|look|google|show|check|research|zeig*|such*|cherche|montre|affiche|busca|muestra*|cerca|mostra*|procura|zoek|toon|szukaj|pokaz|найди|покажи",
];
/// What people say around a request.
pub const FILLERS: &[&str] = &[
    "ok|okay|yes|yeah|yep|hey|hi|hello|sable|please|well|alright|right|so|now|also|too|just|thanks|thank|thank you|good|great|nice|bye",
    "ja|jo|gut|hallo|danke|bitte|mal|jetzt|auch|noch|schon|oui|alors|merci|svp|stp|maintenant|aussi|bonjour|si|vale|bueno|ahora|gracias|hola|tambien",
    "va|bene|allora|ora|grazie|ciao|anche|sim|agora|obrigado|obrigada|tambem|ook|graag|bedankt|alsjeblieft|nu|tak|dobrze|prosze|teraz|tez|dzieki|да|пожалуйста|спасибо|тоже|tamam|lutfen|evet|tesekkurler",
];
pub const POLITE: &[&str] = &[
    "can you|could you|would you|will you|i want you to|i need you to|id like you to|kannst du|konntest du|wurdest du|konnen sie|peux tu|pourrais tu|pouvez vous|tu peux|puedes|podrias|puoi|potresti|pode|voce pode|poderia|kun je|kan je|wil je|mozesz|czy mozesz|можешь|ты можешь",
];
/// What a "please" or a "thank you" of more than one word is made of, beside
/// [`FILLERS`]: "por favor", "s'il te plaît", "vielen Dank".
pub const COURTESY: &[&str] = &[
    "you|very|much|a|lot|cheers|thx|be|kind|sei|lieb|nett|gentil|amable|dankeschon|vielen|dank|besten|sehr|sil|te|vous|plait|beaucoup|por|per|favor|favore|muchas|mille|mil|muito|heel|erg|je|wel|bardzo|большое",
];
/// It was not meant.
pub const JOKES: &[&str] = &[
    "joking|joke|kidding|kid|spass|scherz|witz|rigole|blague|plaisante|plaisantais|broma|bromeo|bromeaba|scherzo|scherzavo|scherzando|brincadeira|brincando|grapje|zart|zartuje|zartowalem|шучу|шутка|пошутил|saka",
];
/// Behind a "no" these correct what stands before, and hold nothing up: "close
/// Steam, no wait, Discord".
pub const WAITS: &[&str] = &["wait|warte|wart|attends|espera|aspetta|wacht|подожди|зачекай"];
/// It is not to be done yet, or only once something is so.
pub const HOLD: &[&str] = &[
    "when|once|until|till|wait|yet|later|before|after|unless|if|as soon as|hold on|hang on|not now|keep it|leave it|give me a second|give me a sec|give me a minute|give me a moment|one moment|one second|just a second|just a moment|at the end",
    "moment mal|einen moment|eine sekunde|gib mir kurz|am ende|lass es|un moment|une seconde|a la fin|un momento|un segundo|al final|un attimo|un secondo|alla fine|no fim",
    "wenn|sobald|nachdem|bevor|bis|warte|wart|erst|spater|falls|solange|quand|des que|lorsque|apres|avant|attends|jusqu*|pas encore|plus tard",
    "cuando|despues de|antes|espera|hasta|todavia|aun|mas tarde|en cuanto|quando|dopo che|dopo il|dopo la|prima|aspetta|finche|appena|piu tardi|depois de|depois que|espere|ate|ainda|assim que|mais tarde",
    "wanneer|zodra|nadat|voordat|wacht|totdat|straks|kiedy|gdy|zanim|czekaj|poczekaj|dopoki|jeszcze|jesli|pozniej|когда|после|пока|подожди|если|позже|еще|ещё|коли|після|поки|зачекай|якщо",
    "bekle|henuz|kun|odota|vasta|nar|vanta|innan|vent|pockej|dokud|jakmile|amikor|varj|miutan",
    "まで|あとで|後で|待って|たら|まだ|等|之后|之後|以后|以後|的时候|如果|나중에|기다려|까지|면 |아직",
];
/// Behind an order it is about that order: "and do it in an hour".
pub const ABOUT_IT: &[&str] = &[
    "do it|do that|do this|do so|if i do|should i|mach es|mach das|soll ich|hazlo|fais le|fallo",
];
/// Joins two things to do, or says when the one is to be done.
pub const THEN_OR_LATER: &[&str] = &["luego|despues|dopo|depois"];
/// A "no" alone answers something.
pub const NO: &[&str] = &["no|nope|nah|nein|nee|non|nao|нет|ні|hayir|nej|nei|ei"];
/// It is so until now: "I'm still using it".
pub const STILL: &[&str] =
    &["still|noch|encore|toujours|todavia|aun|sigo|ancora|ainda|nog|wciaz|еще|ещё|все еще|hala"];
/// Says of an order what it is: "is a bad idea".
pub const IS_SAID: &[&str] = &["is|was|would|ist|war|ware|fue|seria|era|etait|serait|sarebbe"];
/// Has something said later. What it waits for holds nothing else up.
pub const REMINDS: &[&str] = &[
    "remind|wake|erinner*|weck*|rappelle*|reveille*|recuerda*|despierta*|ricorda*|svegliami|lembre*|lembra*|herinner*|przypomn*|напомни*|нагадай*|hatirlat*",
];
/// Takes back a part of what stands before it, or puts a condition on it.
pub const BUT: &[&str] = &[
    "but|though|although|aber|doch|sondern|mais|pero|sino|aunque|ma|pero|mas|porem|maar|ale|lecz|но|але|однако|ama|fakat|men|mutta|avsak",
];
/// Who speaks of themselves: "and I'm still on a call" is no other thing to
/// do.
pub const SELF: &[&str] = &[
    "i|im|ive|id|ill|we|were|weve|my|ich|wir|mein|meine|je|jai|jen|jy|mon|ma|yo|estoy|sigo|tengo|necesito|mi|io|sto|ho|eu|estou|tenho|preciso|meu|minha|ik|mijn|ja|jestem|mam|moj|я|мне|мой|мы|ben|benim|jag|jeg|min|mina|minun|olen",
];
/// Why something is ended: it does not work any more.
pub const BROKEN: &[&str] = &[
    "frozen|froze|freezing|stuck|hanging|hangs|hung|crashed|crashing|unresponsive|hangt|eingefroren|abgesturzt|spinnt|langsam|plante|bloque|fige|figee|lent|colgado|colgada|congelado|bloqueado|lento|bloccato|bloccata|travado|travou|vastgelopen|traag|zawiesil*|завис*|тормозит|dondu|takilan|フリーズ|固まっ|卡住|卡死|死机|멈췄|멈춰",
];
/// The same with a "not" in it.
pub const DEAD: &[&str] = &[
    "not responding|not working|isnt working|isnt responding|doesnt respond|doesnt work|reagiert nicht|reagiert nicht mehr|geht nicht|geht nicht mehr|funktioniert nicht|ne repond plus|ne repond pas|ne marche plus|no responde|no funciona|non risponde|non funziona|nao responde|nao funciona|reageert niet|werkt niet|nie odpowiada|nie dziala|не отвечает|не работает|yanit vermiyor|calismiyor",
];
/// Asks whether, behind "check" and "tell me".
pub const WHETHER: &[&str] = &["if|whether|ob|si|se|czy|ли|чи|onko|jestli|hogy"];
/// What stands in a window, and not how it is.
pub const CONTENT: &[&str] = &[
    "say|says|said|show|shows|showing|unread|new|news|latest|message|messages|mail|mails|email|emails|written|writes|wrote|text|chat|notification|notifications|tab|tabs|page|pages|onglets|pestanas|schede|abas|tabbladen",
    "sagt|steht|stehen|zeigt|neue|neues|neuen|neueste*|ungelesen*|nachricht*|geschrieben|dit|affiche|nouveau*|nouvel*|dernier*|courriel*|nuevo*|nueva*|mensaje*|dice|correo*|nuov*|messaggi*|mensage*|novo*|nova*|diz",
    "bericht*|nieuw*|zegt|wiadomosc*|nowe|nowa|nowych|pisze|нов*|сообщени*|пишет|написа*|непрочитан*|повідомлен*|mesaj*|yeni|yaziyor|書いて|新し|メッセージ|メール|写|新消息|消息|邮件|메시지|새 |메일",
];
/// Moves and sizes a window, and where to.
pub const MOVES: &[&str] = &[
    "make|move|bring|put|place|send|resize|focus|smaller|bigger|larger|wider|narrower|taller|front|back|background|foreground|center|centre|middle|corner|side|top|bottom|edge|half|full|monitor|display|desktop",
    "nach|zum|zur|ins|vor|schieb*|beweg*|bringe|hol|hole|setz|setze|leg|lege|vorne|hinten|vordergrund|hintergrund|kleiner|grosser|breiter|mitte|ecke|seite|deplace|amene|mets|devant|arriere|plan|petit*|grand*|ecran",
    "mueve|trae|pon|frente|delante|segundo|fondo|grande|pequen*|pantalla|sposta|porta|metti|davanti|sfondo|schermo|mova|traga|coloque|frente|tela|verplaats|zet|voorgrond|achtergrond|scherm|przesun|przenies|ekran*|przod|перемести|передвинь|экран*",
];
/// Turns the sound of an app, and by what.
pub const SOUND: &[&str] = &[
    "turn|set|volume|sound|audio|mach|mache|stell|stelle|dreh|drehe|schalt|schalte|lautstarke|ton|pon|sube|volumen|sonido|son|suono|som|geluid|dzwiek|glosnosc|звук|громкость|ses|ljud|lyd",
];
/// Small words around the verb that ends an app, and none that says when.
pub const AT_THE_END: &[&str] = &[
    "del|todo|tout|fait|af|doe|doet|misin|musun|musunuz|per|da|dal|dalla|из|уже|nyt|se|av|ar|snall|tego|te|wez|su|artik",
    // Why, or which one after all.
    "done|finished|tired|annoying|annoys|annoyed|useless|bored|ugh|mean|meant|sorry|rather|fertig|mude|nervt|nervig|fini|fatigue|enerve|digo|cansado|cansada|molesta|sono|stanco|stanca|cioe",
];
/// "For a moment": how long, and "a little": how much.
pub const A_WHILE: &[&str] = &[
    "little|slightly|tad|etwas|bisschen|peu|poco|pouco|beetje|troche|немного|biraz|moment|while|bit|second|minute|for|kurz|augenblick|weile|momento|instant|rato|segundo|attimo|chwil*|секунд*|минут*",
];
/// Behind the "to" of a text, and nobody's name: "happy to help".
pub const NO_NAME: &[&str] = &[
    "help|hear|see|be|go|do|get|have|know|say|work|works|home|lunch|bed|sleep|meet|talk|come|leave|join|make|take|eat|dinner|school|finish|start|try|chat|think|you|us|me|them|him|her|everyone|everybody|all|both|friday|monday|tuesday|wednesday|thursday|saturday|sunday|tomorrow|today|tonight|next",
    "hause|dir|euch|mir|uns|spat|allen|alle|morgen|montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonntag|viel|dich|mich|ihm|ihr",
    "casa|comer|cenar|dormir|ver|ir|salir|trabajar|hacer|todos|todas|ti|mi|clase|manana|demain|plus|tout|tous|bientot|toi|midi|table|partir|faire|manger|dopo|domani|presto|tutti|tutte|voce|amanha|mim",
    "iedereen|jou|mij|morgen|huis|domu|jutra|pracy|dig|alla|jer|alle",
];
/// Verbs of the languages in which "en" is "in" and never "and".
pub const EN_IS_IN: &[&str] = &[
    "cierra|cerrar|cierre|abre|abrir|abra|busca|buscar|lee|pon|recarga|ve|ferme|fermer|fermez|ouvre|ouvrir|cherche|lis|mets|recharge|va",
];
/// Not sure that it is to be done.
pub const PERHAPS: &[&str] =
    &["maybe|perhaps|vielleicht|eventuell|peut etre|quizas|quiza|tal vez|forse|talvez|misschien"];
/// Joins two things to do.
pub const JOINS: &[&str] = &[
    "and|then|but|und|dann|danach|aber|sondern|et|puis|mais|ensuite|y|e|luego|pero|sino|despues|poi|ma|dopo|depois|mas|en|maar|daarna|i|oraz|ale|potem|и|но|а|потом|затем|і|але|потім|ve|ama|sonra|och|men|sedan|og|derefter|然后|然後|そして|それから|그리고",
];
/// Says that something is not so, or not to be done.
pub const NOT: &[&str] = &[
    "no|not|never|dont|doesnt|didnt|cant|cannot|couldnt|wont|wouldnt|shouldnt|mustnt|havent|hasnt|wasnt|isnt|arent|nothing|unable|without|except|avoid",
    "nicht|nichts|nie|niemals|kein|keine|keinen|keinem|keiner|ohne|ausser|statt|ne|pas|rien|jamais|sans|sauf|aucun|aucune|impossible",
    "nunca|jamas|nada|sin|excepto|salvo|non|niente|mai|senza|tranne|nao|sem|exceto|niet|niets|geen|nooit|zonder|behalve|nie|nic|nigdy|bez|oprocz",
    "не|ни|нет|нельзя|ничего|никогда|без|кроме|ніколи|degil|yok|sakin|asla|inte|inget|ingen|aldrig|utan|ej|ikke|intet|uden|uten|aldri|ei|ala|alkaa|ilman|nem|semmi|soha|ne|nikdy",
    "ません|ない|ないで|禁止|だめ|不|别|別|勿|没|沒|未|않|못|없|안 |말아|지마|지 마|금지",
];
/// A name that only has a "not" in it.
pub const NAMES_WITH_NO: &[&str] = &[
    "do not disturb|dont disturb|nicht storen|ne pas deranger|no molestar|non disturbare|nao perturbe|nao perturbar|nao incomodar|niet storen|nie przeszkadzac|не беспокоить|не турбувати|stor ej|forstyr ikke|ikke forstyrr|ala hairitse|ne zavarjanak",
];
pub const ON: &[&str] = &[
    "~on|enable|activate|~ein|~an|einschalten|anschalten|aktivier*|allume|active|activer|enciende|activa|activar|accendi|attiva|liga|ligue|ativa|ative",
    "~aan|inschakelen|wlacz*|включи*|увімкни*|~ac|オン|つけて|有効|打开|开启|開啟|켜",
];
pub const OFF: &[&str] = &[
    "off|disable|deactivate|~aus|ausschalten|abschalten|deaktivier*|eteins|desactive|desactiver|coupe|apaga|desactiva|desactivar|spegni|disattiva|desliga|desligue|desativa|desative",
    "~uit|uitschakelen|wylacz*|выключи*|отключи*|вимкни*|kapat|オフ|消して|無効|关闭|关掉|關閉|꺼",
];
pub const UP: &[&str] = &[
    "~up|louder|loud|brighter|bright|more|raise|increase|higher|laut|lauter|heller|hoher|mehr|hoch|plus|monte|augmente|fort|sube|mas|aumenta|alto|alza|piu|forte|aumente|mais",
    "harder|hard|hoger|feller|meer|glosniej|glosno|jasniej|zwieksz*|громче|громко|ярче|увелич*|больше|artir|上げ|大きく|明るく|大声|调高|調高|大一点|亮一点|올려|크게|밝게",
];
pub const DOWN: &[&str] = &[
    "~down|quieter|quiet|softer|dimmer|dim|darker|dark|less|lower|reduce|decrease|leiser|leise|dunkler|weniger|runter|niedriger|moins|baisse|baja|menos|abbassa|meno|abaixa|abaixe|diminui|diminua",
    "zachter|lager|donkerder|ciszej|ciemniej|zmniejsz*|тише|темнее|уменьш*|меньше|kis|azalt|下げ|小さく|暗く|小声|调低|調低|小一点|暗一点|내려|작게|줄여|어둡게",
];
pub const MUTE: &[&str] =
    &["mute|mutes|silen*|stumm*|muet|mudo|muto|dempen|wycisz*|sessiz*|静音|靜音|ミュート|음소거"];
pub const UNMUTE: &[&str] =
    &["unmute*|stummschaltung aufheben|取消静音|取消靜音|ミュート解除|ミュートを解除|음소거 해제"];
pub const HALF: &[&str] = &[
    "half|halfway|halb*|halft*|mitte|moitie|mitad|meta|metade|helft|polow*|половин*|半分|一半|절반",
];
pub const FULL: &[&str] =
    &["full|max|maximum|all the way|a fond|voll*|ganz|maxim*|tope|massimo|最大|最高|최대"];
pub const NONE: &[&str] = &["zero|null|silent|off|nothing|aus|cero|nul"];
/// Points at something that was there before: the app of the last act.
pub const IT: &[&str] = &[
    "it|its|them|that|this|the app|es|ihn|ihm|sie|dort|die app|le|la|lui|cette app|lapp|lo|alli|ahi|questa app|isso|ele|ela|nele|het|daar|go|tam|его|ее|там|його|onu|orada|それ|そこ|あれ|它|那个|那個|그거|거기",
];
/// Points at what is on the screen.
pub const ON_SCREEN: &[&str] = &[
    "this|these|here|screen|selection|selected|dies|diese|dieser|dieses|diesen|hier|bildschirm|ceci|cette|cet|ces|ici|ecran|esto|esta|este|aqui|pantalla|questo|questa|qui|schermo|isto|tela|dit|deze|scherm|ekran|этот|эта|это|здесь|экран|bu|この|これ|这|這|이거|이것",
];
/// What is closed in a browser. "Closed" is not among the words for it: "the
/// tab I just closed" is wanted back.
pub const TABS: &[&str] = &[
    "tab|page|site|website|browsertab|reiter|seite|onglet|longlet|pestana|solapa|pagina|scheda|aba|guia|tabblad|karta|karte|karty|zakladka|zakladke|strona|strone|вкладк*|страниц*|sekme*|flik*|fane*|valilehti|valilehden|lapot",
    "タブ|ページ|标签页|标签|標籤頁|標籤|分頁|分页|页面|頁面|网页|網頁|탭|페이지",
];
pub const CLOSES: &[&str] = &[
    "close|shut|exit|kill|get rid|schliess*|zumach*|~zu|ferme|fermer|cierra|cerrar|cierre|chiudi|chiudere|fecha|feche|fechar|sluit|sluiten|~dicht|zamkn*|закрой*|закрыть|закрий*|kapat|kapatin|kapatir|kapativer|kapatabilir",
    "stang|luk|lukk|sulje|zavri|bezar*|閉じて|閉じる|閉じ|关闭|关掉|關閉|關掉|닫아|닫기|닫",
];
/// More than one of them, and more than any act closes.
pub const EVERY: &[&str] = &[
    "all|every|each|both|others|except|alle|jeden|beide|anderen|ausser|tous|toutes|chaque|sauf|todas|todos|cada|menos|excepto|tutte|tutti|ogni|tranne|exceto|elke|behalve|wszystkie|kazda|oprocz|все|кроме|усі|tum|butun|alla|kaikki|vsechny|osszes|全部|所有|すべて|全て|모든",
];
/// The tab in front, by what it is and not by its name.
pub const IN_SIGHT: &[&str] = &[
    "current|active|open|aktuell*|aktiv*|offen*|geoffnet*|actuel*|ouvert*|actual|abiert*|activ*|corrente|attual*|apert*|atual|abert*|huidige|actieve|biezac*|aktywn*|эту|текущ*|открыт*|цю|поточн*",
    "今の|現在|当前|當前|目前|이 탭|이 페이지|현재|지금",
];
/// What stands around "close this tab" and says nothing of which one.
pub const BESIDE_IT: &[&str] = &[
    "me|us|can|could|would|will|you|go|ahead|up|down|out|get|rid|mir|uns|mach|mache|mich|kannst|du|moi|nous|peux|tu|me|nos|puedes|puoi|mi|ci|pode|voce|kun|je|mozesz|можешь|ты|пожалуйста",
];
/// What somebody wants, where it stands before the word for it: "I'd like to
/// close this tab", and not "close the tab I like".
pub const WANTS: &[&str] = &[
    "want|need|like|id|think|should|better|mochte|veux|voudrais|quiero|voglio|quero|wil|chce|хочу",
];
/// Asks whether it can be done, in the first two words.
pub const MAY: [&[&str]; 2] = [
    &["can|could|should|would|will|may|kann|darf|soll|sollte|puis|kan|mag|moet"],
    &["i|we|it|this|that|ich|wir|man|das|je|on|ik"],
];
/// The place of a tab among the others. It is no name.
pub const WHICH: &[&str] = &[
    "next|previous|last|first|second|third|left|right|other|nachste*|vorherige*|letzte*|erste*|zweite*|andere*|linke*|rechte*|suivant*|precedent*|dernier*|premier*|deuxieme|autre|siguiente|anterior|ultim*|primer*|segund*|otra|prossim*|prima|seconda|altra|proxim*|outra|volgende|vorige|laatste|eerste|tweede|nastepn*|poprzedni*|ostatni*|следующ*|предыдущ*|последн*|соседн*|втор*|друг*",
    "次|前の|右|左|隣|最後|最初|下一|上一|最后|第一|第二|旁边|다음|이전|마지막|왼쪽|오른쪽|옆",
];
/// Before the browser that a tab is in.
pub const INSIDE: &[&str] = &["in|im|inside|dans|en|em|nel|w|we|в|у"];
/// The same before an app that something is done in: "on Slack".
pub const ON_IT: &[&str] = &["on|auf|sur|su|no|na|op|pa|на|i|v|在"];
/// The same where a language puts it behind the name.
pub const IN_IT: &[&str] = &["ssa|issa|lla|illa|de|da|te|ta|で|에서|里|上"];
/// Brings an app to the front.
pub const OPENS: &[&str] = &[
    "open|launch|start|go|switch|offne|starte|geh|wechsle|ouvre|lance|va|abre|ve|apri|vai|abra|otworz|открой|запусти|ac|avaa",
    "開いて|打开|打開|열어",
];
/// Reads what is there, and does not only tell what was found.
pub const READS_IT: &[&str] = &[
    "read|check|lies|lese|lis|lee|leggi|leia|lees|przeczytaj|прочитай|прочти|oku|読ん|読み|读|讀|읽어",
];
/// Shows it to the person, who then reads it.
pub const SHOWS: &[&str] = &["show|zeig*|montre|affiche|muestra*|mostra*|toon|pokaz|покажи"];
/// It is closed already, in languages where that begins like the order.
pub const CLOSED: &[&str] = &[
    "閉じた|閉じてた|閉じてる|閉じてい|关闭的|关掉的|關閉的|關掉的|关闭了|关掉了|닫은|닫힌|닫았",
];
/// The same as [`BESIDE_IT`] in languages without spaces. Nothing here may be
/// so short that a name can be made of it.
pub const AROUND: &[&str] = &[
    "を|ください|下さい|くれる|くれない|くれ|この|请|請|把|吧|一下|给我|帮我|給我|幫我|这个|這個",
    " 이 | 그 |을|를|좀|줘요|줘|주세요|요",
];
/// A tab with the little word that ties a name to it.
pub const ITS_TAB: &[&str] = &[
    "タブは|ページは|このタブ|このページ|今のタブ|今のページ|のタブ|のページ|的标签页|的标签|的页面|的网页|的標籤|的頁面|的網頁|의 탭|의 페이지",
];
/// Ends a program. Beside [`CLOSES`].
pub const QUITS: &[&str] = &[
    "quit|quits|terminate|end|beende*|beenden|quitte|quitter|quittez|salir|sal|termina|terminar|esci|uscire|encerra|encerrar|encerre|sair|afsluiten|zakoncz*|wyjdz|заверши*|выйди|выйти|avsluta|afslut|avslutt|lopeta|ukonci",
    "終了|退出|结束|結束|종료",
];
/// That all of it is meant, or at once. Nothing of a part of it.
pub const ALL_OF_IT: &[&str] = &[
    "of|for|whole|entire|entirely|completely|fully|again|then|quickly|immediately|really|ganz*|komplett|vollstandig|sofort|wieder|entier|entierement|completement|entero|completo|completamente|intero|interamente|inteiro|inteiramente|hele|helemaal|volledig|weer|calkowicie|calkiem|полностью|совсем",
    "完全に|完全|彻底|徹底|완전히",
];
/// What stands around the name of a tab and says nothing more of it.
pub const CALLED: &[&str] = &[
    "called|named|titled|about|has|is|says|where|which|one|genannt|namens|heisst|appele|sappelle|intitule|llamada|llama|chiamata|chiama|chamada|chama|genaamd|heet",
];
/// Says that a window or a whole program is meant.
pub const WINDOWS: &[&str] = &[
    "window|windows|app|browser|program|fenster|programm|fenetre|application|navigateur|logiciel|ventana|aplicacion|navegador|programa|finestra|applicazione|programma|janela|aplicativo|venster|okno|okna|aplikacj*|przegladark*|окно|браузер*|приложени*|программ*|вікно|застосун*|pencere*|tarayici*|uygulama*|fonster|webblasare|vindue|vindu|nettleser|ikkuna|selain|prohlizec|ablak|bongeszo",
    "ウィンドウ|ブラウザ|アプリ|窗口|視窗|浏览器|瀏覽器|应用|應用|창|브라우저|앱",
];
/// "This week" is not on the screen.
pub const TIMES: &[&str] = &[
    "week|month|year|morning|afternoon|evening|weekend|sprint|quarter|time|woche|monat|jahr|morgen|semaine|mois|annee|matin|semana|mes|ano|manana|tarde|settimana|mese|anno|maand|jaar|tydzien|недел*|месяц*|hafta|ay",
];
/// Leans on what was said before.
pub const EARLIER: &[&str] = &[
    "that|this|those|these|they|their|he|his|him|she|her|there|more|same|above|earlier|previous|answer|das|dies|diese*|davon|dazu|daruber|darauf|damit|sie|er|mehr|ca|cela|ceci|ces|elle|elles|ils|leur|plus|eso|esto|esos|esas|ellos|ellas|su|sus|mas",
    "questo|quello|quelli|loro|suo|sua|piu|isto|disso|eles|elas|seu|seus|mais|dat|deze|die|hun|zij|meer|to|tego|tym|oni|ich|jego|jej|wiecej|это|этом|этого|они|их|он|она|больше|bu|bunu|onlar|onun|daha|これ|この|その|彼|もっと|这|這|他|她|更多|이것|그것|더",
];

// ---- What is written ----

/// Stands between who is written to and what.
pub const MARKS: &[&str] = &["that|saying|dass|que|che|dat|ze|что|att|diye|と|说|說"];
/// What to do with a text, in languages that give a name an ending: "Annie"
/// and "Annalle" are Anna there. Everywhere else "Daniela" is somebody else
/// than "Daniel".
pub const CASES: &[&str] = &[
    "napisz|powiedz|przekaz|wyslij|odpisz|odpowiedz|napis|napiste|posli|rekni|odepis|odpovez|povedz|napisi|posalji|poslji|reci|odgovori",
    "напиши|напишите|скажи|отправь|ответь|передай|сообщи|надішли|відправ|відповідай|кажи|изпрати",
    "yaz|gonder|soyle|ilet|cevapla|kirjoita|laheta|viesti|viestita|kerro|vastaa|sano|kirjuta|saada|utle|vasta",
    "irj|kuldj|mondd|valaszolj|uzend|rasyk|parasyk|siusk|pasakyk|raksti|nosuti|pasaki|scrie|trimite|spune|raspunde",
];
/// The person comes right behind these: "tell Jo". What stands there is one,
/// even if it is a small word elsewhere.
pub const TELLS: &[&str] = &[
    "tell|let|ask|message|text|dm|ping|notify|sag|sage|frag|frage|dis|demande|dile|dimmi|zeg|vraag|powiedz|скажи",
];
/// Before whom a text is for, by the verbs of the language it says that in.
/// "I ate an apple" has the German word for it, and "a casa" is no person.
pub const TO_WHOM: &[(&str, &str)] = &[
    (
        "write|tell|say|send|message|text|dm|post|type|put|reply|respond|answer|draft|compose",
        "to",
    ),
    (
        "schreib*|sag|sage|schick*|sende|antworte|tippe|poste",
        "an|zu",
    ),
    (
        "ecris|dis|envoie|reponds|tape|mets|escribe|di|envia|manda|responde|pon|scrivi|invia|rispondi|metti|escreve|escreva|diz|diga|mande|envie|responda",
        "a|au|al|ad|alla|para|ao",
    ),
    ("schrijf|zeg|stuur|antwoord|typ|zet", "aan"),
    ("skriv|skicka|svara|svar", "till|til"),
    ("napisz|wyslij|napis|posli|napisi|posalji", "do"),
];
/// What a microphone is called.
pub const MICROPHONE: &[&str] = &[
    "mic|mike|microphone|mikrofon*|mikro|micro|microfono|microfone|microfoon|микрофон*|мікрофон*|マイク|麦克风|麥克風|话筒|마이크",
];
/// Moves the window of an app about, and reads nothing in it.
pub const PLACES: &[&str] = &[
    "minimi*|maximi*|massimizza|reduis|reduire|agrandis|riduci|ingrandisci|verklein*|vergrot*|vergrosser*|hide|snap|fullscreen|versteck*|cache|oculta|esconde|nascondi|verberg*|ukryj|сверн*|разверн*|згорн*|kucult*|buyut*|最小化|最大化|최소화|최대화",
];
/// What is closed, hidden or muted inside a window: "end the Discord call".
pub const INNER: &[&str] = &[
    "call|calls|thread|threads|channel|channels|sidebar|bar|panel|pane|toolbar|menu|popup|dialog|banner|download*|setting*|list|folder|column|comment*|video|song|track|image|picture|photo|file|document|sheet|note|notes|profile|status|camera|mic|microphone|button|link|post|story|draft|conversation|voice|stream|zoom|scroll|server|group",
    "anruf*|gesprach*|seitenleiste*|leiste*|menu*|kanal*|liste*|ordner*|einstellung*|bild*|lied*|datei*|dokument*|kommentar*|entwurf*|gruppe*|appel*|fil|canal*|barre|volet|dossier*|parametres|fichier*|brouillon*|llamada*|hilo*|barra|carpeta*|ajustes|imagen*|archivo*|borrador*|cancion*|grupo*",
    "chiamata*|cartella|impostazioni|canzone|gruppo|chamada*|pasta|configuracoes|arquivo*|gesprek*|kanaal|map|instellingen|groep|rozmow*|звон*|канал*|папк*|настройк*|групп*|arama*",
];
/// What is known of an app without a look into its window.
pub const FROM_OUTSIDE: &[&str] = &[
    "ram|memory|cpu|gpu|processor|battery|disk|bandwidth|volume|version|speicher|arbeitsspeicher|akku|prozessor|lautstarke|memoire|processeur|batterie|memoria|procesador|bateria|volumen|versione|versao|geheugen|pamiec|glosnosc|память|громкость|версия",
];
/// How an app is, which is known without a look into its window: "check if
/// Chrome is running".
pub const STATE: &[&str] = &[
    "running|open|closed|minimized|minimised|maximized|started|lauft|offen|geoffnet|geschlossen|minimiert|gestartet|ouvert|ferme|lance|abierto|abierta|cerrado|ejecut*|installed|installiert|instalado|aperto|aperta|chiuso|aberto|aberta|fechado|geopend|gesloten|otwarty|открыт*|запущен*|acik",
];
/// "Is", where it stands at the end: "ob Chrome offen ist".
pub const BE: &[&str] = &["is|ist|est|es|esta|e|jest|now|gerade"];
/// Says that something starts together with Windows, and not only that it is
/// to stay open.
pub const STARTS: &[&str] = &[
    "startup|start up|autostart*|auto start|boot|boots|booting|login|logon|log in|sign in|with windows|windows starts|windows start|with the pc|with my pc|with my computer|with the computer|my pc starts|my computer starts|by itself|by themselves|on its own|starts automatically|start automatically|starting automatically|open automatically|opens automatically|opening automatically|launch automatically",
    "mit windows|mit dem pc|mit dem computer|avec windows|avec lordinateur|con windows|com windows|com o windows|met windows|z windows|z systemem|с windows|с виндовс|windowsla|windows ile|hochfahr*|anmeld*|systemstart|automatisch start*|automatisch starten|automatisch offnen|von selbst|demarrage|ouverture de session|arranque|inicio|iniciar sesion|avvio|accensione|inicializacao|opstart*|aanmeld*|uruchamian*|logowani*|автозапуск*|автозагрузк*|acilis*",
    "スタートアップ|自動起動|自启|自啟|开机|開機|시작 프로그램|자동 시작|부팅",
];
/// "In Slack", "to Anna".
pub const TOWARDS: &[&str] = &[
    "in|on|at|of|via|over|using|with|to|for|into|auf|bei|uber|mit|per|an|fur|zu|dans|sur|avec|en|a|au|aux|pour|por|con|al|para|su|nel|tramite|em|no|na|ao|pelo|op|aan|voor|w|we|przez|do|dla|в|на|через|для|к|у|i|pa",
];
pub const ARTICLES: &[&str] = &[
    "the|a|an|my|our|der|die|das|den|dem|ein|eine|einen|meine|meinem|le|les|un|une|mon|ma|el|la|los|las|una|mi|il|lo|o|os|um|uma|meu|minha|de|het|een|mijn",
];
/// Sends what was written. "But don't send it" still wants it written.
pub const SENDS: &[&str] = &[
    "send|sending|sende|senden|schick*|abschick*|envoie|envoyer|envoies|envia|enviar|envies|manda|mandar|mandes|envie|invia*|stuur|versturen|verzend*|wysyl*|wyslij|отправ*|gonder*|送信|送ら|发送|發送|보내",
];
/// What else people say to have something written, and around it. A name that
/// is one of these is known as one by where it stands.
pub const PUTS: &[&str] = &[
    "send|post|answer|put|insert|paste|open|read|let|know|it|off|only|back",
    "schick|schicke|sende|antworte|tippe|offne|lies|lass|wissen|bescheid|es|ab",
    "envoie|reponds|tape|mets|ouvre|envia|manda|responde|pon|abre|ad|invia|rispondi|metti|apri|mande|envie|responda|abra",
    "stuur|antwoord|zet|wyslij|odpisz|otworz|отправь|ответь|открой|gonder",
    "で|に|へ|送って|送信して|書いて|入力して|返信して|さん|ちゃん|くん|様|在|里|给|給|发|發|发送|發送|写|寫|输入|에서|에게|한테|라고|이라고|보내줘|보내|써줘|써|입력해|님|씨",
];
/// Where in a text something is written: "at the end of the document".
pub const SPOTS: &[&str] = &[
    "end|start|beginning|top|bottom|line|ende|anfang|zeile|fin|debut|ligne|final|principio|linea|fine|inizio|inicio|fim|linha|einde|begin|regel",
];
/// Everything that is known to be no name where it stands around a text.
pub const SMALL: [&[&str]; 11] = [
    TOWARDS, ARTICLES, FIELDS, FILLERS, BESIDE_IT, JOINS, MARKS, WRITES, SEEKS, AROUND, PUTS,
];
/// Takes away what stands in a field.
pub const CLEARS: &[&str] = &[
    "clear|empty|erase|wipe|delete|remove|leere|leeren|losch*|entfern*|efface*|vide|vider|supprime*|borra*|vacia*|limpia*|elimina*|cancella*|svuota*|apaga*|limpa*|exclui*|wis|leeg*|verwijder*|wyczysc*|usun*|очист*|удали*|сотри*|temizle*|sil",
    "消して|消去|削除|クリア|清空|清除|删除|刪除|지워|지우|삭제|비워",
];
/// A field for a text to somebody. A search that stands at the end of its name
/// is where that goes: "Message #search".
pub const LETTER: &[&str] = &[
    "message|msg|reply|comment|nachricht|antwort|kommentar|mensaje|messaggio|mensagem|bericht|wiadomosc|сообщение|повідомлення|mesaj|meddelande|besked|melding|zprava|uzenet",
];
/// A field to search with. What is written there is told to nobody.
pub const SEARCHES: &[&str] = &[
    "search*|find|filter|such*|recherch*|busca*|cerca|ricerca|pesquis*|zoek*|szukaj*|поиск*|пошук|ara|sok|sog|haku|hledat|kereses|検索|搜索|搜尋|검색",
];
/// What the name of a field says beside who it goes to.
pub const FIELDS: &[&str] = &[
    "message|messages|reply|write|type|text|field|new|comment|here|enter|title|subject|body|input|editor|box|note|notes|document|untitled|search|find|a|an|the|to|your|in|channel|chat|group|direct|dm",
    "nachricht|nachrichten|schreiben|antwort|antworten|kommentar|titel|betreff|eingabe|neue|suche|suchen|an|kanal|gruppe|ecrire|repondre|commentaire|titre|objet|nouveau|rechercher|a|dans|groupe",
    "mensaje|escribe|escribir|responder|comentario|titulo|asunto|nuevo|buscar|para|grupo|messaggio|scrivi|rispondi|commento|oggetto|nuovo|cerca|gruppo|mensagem|escreva|assunto|novo|pesquisar|bericht|schrijf|typ|reactie|onderwerp|nieuw|zoeken|aan|groep",
    "wiadomosc|napisz|odpowiedz|komentarz|tytul|temat|nowa|szukaj|do|сообщение|написать|ответить|комментарий|тема|новое|поиск|mesaj|yaz|yorum|konu|yeni|ara",
    "メッセージ|返信|コメント|件名|本文|消息|输入消息|回复|评论|标题|메시지|입력|댓글|제목",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_known_by_its_sound_in_every_script() {
        for (word, name) in [
            ("дискорд", "Discord"),
            ("дискорда", "Discord"),
            ("디스코드", "Discord"),
            ("디스코드를", "Discord"),
            ("ディスコード", "Discord"),
            ("стим", "Steam"),
            ("스팀", "Steam"),
            ("хром", "Chrome"),
            ("크롬", "Chrome"),
            ("クローム", "Chrome"),
            ("спотифай", "Spotify"),
            ("스포티파이", "Spotify"),
            ("スポティファイ", "Spotify"),
            ("슬랙", "Slack"),
            ("телеграм", "Telegram"),
            ("ютуб", "YouTube"),
            ("유튜브", "YouTube"),
            ("ユーチューブ", "YouTube"),
        ] {
            let sounds = (sound(word), sound(name));
            assert!(
                foreign(word) && sounds_like(word, name),
                "{word} {sounds:?}"
            );
        }
        for (word, name) in [
            ("дискорд", "Steam"),
            ("스팀", "Discord"),
            ("сок", "Slack"),
            ("стоп", "Steam"),
            ("メモ", "Chrome"),
        ] {
            assert!(!sounds_like(word, name), "{word} {name}");
        }
    }

    #[test]
    fn what_spends_is_the_person_s_own_part_and_nouns_are_not() {
        for name in [
            "Buy now",
            "Get $4.99",
            "49 kr",
            "Kup teraz",
            "Kupuję i płacę",
            "Koop nu",
            "Hemen al",
            "Osta heti",
            "J'achète",
            "¡Cómpralo ya!",
            "Suscribirse",
            "Abbonati",
            "购买",
            "구독",
            "立即訂閱",
            "Passwort",
            "I'm not a robot",
        ] {
            assert!(yours(name), "{name}");
        }
        for name in [
            "Subscriptions",
            "Order by date",
            "Sort order",
            "Order history",
            "Página siguiente",
            "Compress images",
            "Platform",
            "Subscript",
            "2 new messages",
            "Channel 5",
            "",
        ] {
            assert!(!yours(name), "{name}");
        }
    }

    #[test]
    fn only_a_whole_name_is_harmless() {
        for name in [
            "Mute",
            "Mute (m)",
            "Search Ctrl+K",
            "Next page",
            "Bold (Ctrl+B)",
            "Refresh",
            "Tab schließen",
            "Page suivante",
            "再生",
            "Включить звук",
        ] {
            assert!(harmless(name), "{name}");
        }
        for name in [
            "Close account",
            "Play to win a prize",
            "Mute everyone",
            "Weiter",
            "Next step: agree",
            "Comment",
            "Repost",
            "Merge pull request",
            "OK",
            "",
            "Mute (and send)",
        ] {
            assert!(!harmless(name), "{name}");
        }
    }
}
