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
/// Whether there is a price in a name: "Get $4.99", "49 kr", "¥600".
fn price(name: &str, words: &[String]) -> bool {
    let digit = |w: &String| w.starts_with(|c: char| c.is_ascii_digit());
    let sign = |c: char| matches!(c, '$' | '€' | '£' | '¥' | '￥' | '\u{20a0}'..='\u{20bf}');
    words.iter().any(digit)
        && (name.contains(sign)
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
/// before it is pressed.
pub fn harmless(name: &str) -> bool {
    // "Mute (m)", "Search Ctrl+K": the keys for it say nothing else.
    let key = |w: &String| {
        w.chars().count() == 1 && w.is_ascii() || matches!(&**w, "ctrl" | "strg" | "shift" | "alt")
    };
    let mut words = fold(name);
    while words.last().is_some_and(key) {
        words.pop();
    }
    let whole = words.join(" ");
    !whole.is_empty() && patterns(HARMLESS).any(|p| p == whole)
}
/// What people press all day, in the languages of Windows. A word that also
/// agrees, installs or renews in its language is not here: "Weiter", "更新".
const HARMLESS: &[&str] = &[
    "search|find|play|pause|resume|next|next page|next track|next song|next tab|previous|previous page|previous track|previous song|previous tab|back|go back|close|close tab|close window|close menu|settings|user settings|preferences|options|more options|more|more actions|menu|main menu|mute|unmute|deafen|undeafen|shuffle|repeat|home|library|cancel|edit|view|refresh|reload|reload page|bold|italic|underline|zoom in|zoom out|full screen|fullscreen|exit full screen|minimize|maximize|show more|show less|expand|collapse|sort|filter|volume up|volume down",
    "suchen|suche|abspielen|wiedergabe|wiedergeben|pause|pausieren|anhalten|fortsetzen|nachster titel|nachstes lied|nachste seite|vorheriger titel|vorheriges lied|vorherige seite|zuruck|schliessen|tab schliessen|fenster schliessen|einstellungen|optionen|weitere optionen|mehr|menu|stumm|stummschalten|stummschaltung aufheben|zufallige wiedergabe|zufallswiedergabe|wiederholen|startseite|bibliothek|abbrechen|bearbeiten|ansicht|neu laden|fett|kursiv|unterstrichen|vergrossern|verkleinern|vollbild|minimieren|maximieren|mehr anzeigen|weniger anzeigen|sortieren|filtern",
    "rechercher|recherche|lire|lecture|pause|mettre en pause|suivant|page suivante|titre suivant|precedent|page precedente|titre precedent|retour|fermer|fermer longlet|parametres|reglages|preferences|options|plus doptions|plus|menu|muet|couper le son|rendre muet|activer le son|lecture aleatoire|repeter|accueil|bibliotheque|annuler|modifier|affichage|actualiser|recharger|gras|italique|souligne|zoom avant|zoom arriere|plein ecran|reduire|agrandir|afficher plus|trier|filtrer",
    "buscar|busqueda|reproducir|pausar|pausa|siguiente|pagina siguiente|siguiente cancion|anterior|pagina anterior|atras|volver|cerrar|cerrar pestana|configuracion|ajustes|preferencias|opciones|mas opciones|mas|menu|silenciar|silencio|activar sonido|aleatorio|orden aleatorio|repetir|inicio|biblioteca|cancelar|editar|ver|volver a cargar|recargar|negrita|cursiva|subrayado|acercar|alejar|pantalla completa|minimizar|maximizar|mostrar mas|ordenar|filtrar",
    "pesquisar|pesquisa|procurar|reproduzir|tocar|proxima|proximo|proxima pagina|proxima faixa|seguinte|voltar|fechar|fechar guia|configuracoes|definicoes|preferencias|opcoes|mais opcoes|mais|mudo|ativar mudo|desativar som|ativar som|aleatorio|ordem aleatoria|pagina inicial|recarregar|negrito|italico|sublinhado|tela cheia|ecra inteiro",
    "cerca|ricerca|riproduci|metti in pausa|successivo|brano successivo|pagina successiva|precedente|brano precedente|pagina precedente|indietro|chiudi|chiudi scheda|impostazioni|preferenze|opzioni|altre opzioni|altro|disattiva audio|attiva audio|silenzia|muto|riproduzione casuale|ripeti|pagina iniziale|libreria|annulla|modifica|visualizza|ricarica pagina|grassetto|corsivo|sottolineato|schermo intero|riduci a icona|ingrandisci",
    "zoeken|afspelen|pauzeren|pauze|volgende|volgende pagina|volgende nummer|vorige|vorige pagina|terug|sluiten|tabblad sluiten|instellingen|voorkeuren|opties|meer opties|meer|dempen|dempen opheffen|willekeurige volgorde|herhalen|startpagina|bibliotheek|annuleren|bewerken|beeld|opnieuw laden|vet|cursief|onderstrepen|inzoomen|uitzoomen|volledig scherm|minimaliseren|maximaliseren",
    "szukaj|wyszukaj|odtworz|odtwarzaj|wstrzymaj|pauza|nastepny|nastepna strona|nastepny utwor|poprzedni|poprzednia strona|wstecz|wroc|zamknij|zamknij karte|ustawienia|opcje|wiecej opcji|wiecej|wycisz|wylacz wyciszenie|odtwarzanie losowe|losowo|powtarzaj|strona glowna|biblioteka|anuluj|edytuj|edycja|widok|odswiez|pogrubienie|kursywa|podkreslenie|powieksz|pomniejsz|pelny ekran",
    "поиск|найти|воспроизвести|слушать|пауза|приостановить|следующий|следующий трек|следующая страница|предыдущий|предыдущий трек|назад|закрыть|закрыть вкладку|настройки|параметры|еще|меню|выключить звук|включить звук|без звука|перемешать|повторять|повтор|главная|отмена|изменить|правка|вид|полужирный|курсив|подчеркнутый|увеличить|уменьшить|во весь экран|свернуть|развернуть",
    "пошук|знайти|відтворити|грати|призупинити|наступний|попередній|закрити|налаштування|параметри|ще|вимкнути звук|увімкнути звук|перемішати|повторювати|головна|скасувати|редагувати|вигляд",
    "ara|arama|oynat|cal|duraklat|sonraki|sonraki sayfa|sonraki parca|onceki|onceki sayfa|geri|kapat|sekmeyi kapat|ayarlar|secenekler|diger secenekler|daha fazla|sesi kapat|sesi ac|sessize al|karistir|karisik cal|tekrarla|ana sayfa|giris|iptal|duzenle|gorunum|kalin|italik|alti cizili|yakinlastir|uzaklastir|tam ekran",
    "検索|再生|一時停止|次の曲|次のページ|前の曲|前のページ|前へ|戻る|閉じる|タブを閉じる|設定|オプション|その他のオプション|その他|メニュー|ミュート|ミュート解除|シャッフル|リピート|繰り返し|ホーム|ライブラリ|キャンセル|編集|表示|再読み込み|太字|斜体|下線|拡大|縮小|全画面|全画面表示|最小化|最大化",
    "검색|재생|일시 중지|일시정지|다음|다음 곡|다음 페이지|이전|이전 곡|뒤로|닫기|탭 닫기|설정|옵션|더보기|메뉴|음소거|음소거 해제|셔플|임의 재생|반복|홈|라이브러리|취소|편집|보기|새로고침|굵게|기울임꼴|밑줄|확대|축소|전체 화면|최소화|최대화",
    "搜索|搜尋|播放|暂停|暫停|下一首|下一页|下一頁|上一首|上一页|上一頁|返回|后退|关闭|關閉|关闭标签页|设置|設定|选项|選項|更多选项|更多選項|更多|菜单|選單|静音|靜音|取消静音|取消靜音|随机播放|隨機播放|循环播放|重复|重複|主页|首页|首頁|取消|编辑|編輯|查看|刷新|重新加载|重新整理|加粗|粗体|斜体|下划线|放大|缩小|全屏|全螢幕|最小化|最大化",
    "sok|spela|spela upp|pausa|nasta|nasta sida|nasta lat|foregaende|tillbaka|stang|stang flik|installningar|alternativ|fler alternativ|mer|meny|stang av ljud|sla pa ljud|ljud av|blanda|upprepa|hem|bibliotek|avbryt|redigera|visa|ladda om|fetstil|kursiv|understruken|zooma in|zooma ut|helskarm",
    "sog|afspil|saet pa pause|naeste|naeste side|naeste nummer|forrige|tilbage|luk|luk fane|indstillinger|indstillinger|flere indstillinger|mere|sla lyden fra|sla lyden til|bland|gentag|hjem|annuller|rediger|vis|genindlaes|fed|understreget|fuld skaerm",
    "sok|spill|spill av|sett pa pause|neste|neste side|neste spor|forrige|tilbake|lukk|lukk fanen|innstillinger|alternativer|flere alternativer|mer|demp|sla av lyd|sla pa lyd|tilfeldig rekkefolge|gjenta|hjem|avbryt|rediger|last inn pa nytt|fet|fullskjerm",
    "haku|hae|toista|tauko|keskeyta|seuraava|seuraava sivu|edellinen|takaisin|sulje|sulje valilehti|asetukset|lisaa|valikko|mykista|poista mykistys|satunnaistoisto|sekoita|kertaa|koti|etusivu|kirjasto|peruuta|muokkaa|nayta|lataa uudelleen|lihavointi|kursivointi|alleviivaus|koko naytto",
    "hledat|vyhledat|prehrat|pozastavit|dalsi stranka|dalsi skladba|predchozi|zpet|zavrit|zavrit kartu|nastaveni|moznosti|dalsi moznosti|ztlumit|zrusit ztlumeni|nahodne prehravani|nahodne|opakovat|domu|knihovna|zrusit|upravit|zobrazit|nacist znovu|tucne|kurziva|podtrzeni|cela obrazovka",
    "kereses|lejatszas|szunet|szuneteltetes|kovetkezo|kovetkezo oldal|elozo|elozo oldal|vissza|bezaras|lap bezarasa|beallitasok|tovabbi lehetosegek|nemitas|nemitas feloldasa|veletlenszeru lejatszas|keveres|ismetles|kezdolap|konyvtar|megse|szerkesztes|nezet|ujratoltes|felkover|dolt|alahuzott|teljes kepernyo",
];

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
/// Not sure that it is to be done.
pub const PERHAPS: &[&str] = &["maybe"];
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
/// "In Slack", "to Anna".
pub const TOWARDS: &[&str] = &[
    "in|on|at|of|via|over|using|with|to|for|into|auf|bei|uber|mit|per|an|fur|zu|dans|sur|avec|en|a|au|aux|pour|por|con|al|para|su|nel|tramite|em|no|na|ao|pelo|op|aan|voor|w|we|przez|do|dla|в|на|через|для|к|у|i|pa",
];
pub const ARTICLES: &[&str] = &[
    "the|a|an|my|our|der|die|das|den|dem|ein|eine|einen|meine|meinem|le|les|un|une|mon|ma|el|la|los|las|una|mi|il|lo|o|os|um|uma|meu|minha|de|het|een|mijn",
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
