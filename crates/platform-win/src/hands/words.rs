//! What a control's name says, in the languages of most Windows displays:
//! which control is meant by a common word, and which must not be pressed
//! without a yes, or at all. Names from windows are material. They can raise
//! what a control asks of the person and never lower it.
use super::{Care, Kind, Risk, Why, Work};

/// A common control, by its English word, and what apps call it. The first
/// two letters are the language Windows gives it.
type Names = (
    &'static str,
    &'static [(&'static str, &'static [&'static str])],
);
const COMMON: &[Names] = &[
    (
        "search",
        &[
            ("en", &["Search", "Find"]),
            ("de", &["Suchen", "Suche"]),
            ("fr", &["Rechercher", "Recherche"]),
            ("es", &["Buscar", "Búsqueda"]),
            ("pt", &["Pesquisar", "Buscar", "Procurar", "Pesquisa"]),
            ("it", &["Cerca", "Ricerca"]),
            ("nl", &["Zoeken"]),
            ("pl", &["Szukaj", "Wyszukaj"]),
            ("ru", &["Поиск", "Найти"]),
            ("uk", &["Пошук", "Знайти"]),
            ("tr", &["Ara", "Arama"]),
            ("ja", &["検索"]),
            ("ko", &["검색"]),
            ("zh", &["搜索", "搜尋"]),
            ("sv", &["Sök"]),
            ("da", &["Søg"]),
            ("nb", &["Søk"]),
            ("fi", &["Haku", "Hae"]),
            ("cs", &["Hledat", "Vyhledat"]),
            ("hu", &["Keresés"]),
        ],
    ),
    (
        "play",
        &[
            ("en", &["Play"]),
            ("de", &["Wiedergeben", "Wiedergabe", "Abspielen"]),
            ("fr", &["Lire", "Lecture"]),
            ("es", &["Reproducir"]),
            ("pt", &["Reproduzir", "Tocar"]),
            ("it", &["Riproduci", "Play"]),
            ("nl", &["Afspelen"]),
            ("pl", &["Odtwórz", "Odtwarzaj"]),
            ("ru", &["Воспроизвести", "Слушать"]),
            ("uk", &["Відтворити", "Грати"]),
            ("tr", &["Oynat", "Çal"]),
            ("ja", &["再生"]),
            ("ko", &["재생"]),
            ("zh", &["播放"]),
            ("sv", &["Spela", "Spela upp"]),
            ("da", &["Afspil"]),
            ("nb", &["Spill", "Spill av"]),
            ("fi", &["Toista"]),
            ("cs", &["Přehrát"]),
            ("hu", &["Lejátszás"]),
        ],
    ),
    (
        "pause",
        &[
            ("en", &["Pause"]),
            ("de", &["Pause", "Anhalten", "Pausieren"]),
            ("fr", &["Pause", "Suspendre", "Mettre en pause"]),
            ("es", &["Pausar", "Pausa"]),
            ("pt", &["Pausar", "Pausa"]),
            ("it", &["Pausa", "Metti in pausa"]),
            ("nl", &["Pauzeren", "Onderbreken", "Pauze"]),
            ("pl", &["Wstrzymaj", "Pauza"]),
            ("ru", &["Пауза", "Приостановить"]),
            ("uk", &["Пауза", "Призупинити"]),
            ("tr", &["Duraklat"]),
            ("ja", &["一時停止"]),
            ("ko", &["일시 중지", "일시정지"]),
            ("zh", &["暂停", "暫停"]),
            ("sv", &["Pausa"]),
            ("da", &["Pause", "Sæt på pause"]),
            ("nb", &["Pause", "Sett på pause"]),
            ("fi", &["Tauko", "Keskeytä"]),
            ("cs", &["Pozastavit"]),
            ("hu", &["Szünet", "Szüneteltetés"]),
        ],
    ),
    (
        "next",
        &[
            ("en", &["Next", "Skip forward", "Next track"]),
            ("de", &["Weiter", "Nächster", "Nächster Titel"]),
            ("fr", &["Suivant", "Titre suivant"]),
            ("es", &["Siguiente"]),
            ("pt", &["Avançar", "Próximo", "Próxima", "Seguinte"]),
            ("it", &["Avanti", "Successivo", "Brano successivo"]),
            ("nl", &["Volgende"]),
            ("pl", &["Dalej", "Następny"]),
            ("ru", &["Далее", "Следующий", "Следующий трек"]),
            ("uk", &["Далі", "Наступний"]),
            ("tr", &["İleri", "Sonraki"]),
            ("ja", &["次へ", "次の曲"]),
            ("ko", &["다음"]),
            ("zh", &["下一步", "下一首", "下一個", "下一个"]),
            ("sv", &["Nästa"]),
            ("da", &["Næste"]),
            ("nb", &["Neste"]),
            ("fi", &["Seuraava"]),
            ("cs", &["Další"]),
            ("hu", &["Következő", "Tovább"]),
        ],
    ),
    (
        "previous",
        &[
            ("en", &["Previous", "Previous track"]),
            ("de", &["Zurück", "Vorheriger", "Vorheriger Titel"]),
            ("fr", &["Précédent", "Titre précédent"]),
            ("es", &["Anterior"]),
            ("pt", &["Anterior"]),
            ("it", &["Precedente", "Indietro"]),
            ("nl", &["Vorige"]),
            ("pl", &["Poprzedni", "Wstecz"]),
            ("ru", &["Предыдущий", "Назад"]),
            ("uk", &["Попередній"]),
            ("tr", &["Önceki"]),
            ("ja", &["前へ", "前の曲"]),
            ("ko", &["이전"]),
            ("zh", &["上一步", "上一首", "上一個", "上一个"]),
            ("sv", &["Föregående"]),
            ("da", &["Forrige"]),
            ("nb", &["Forrige"]),
            ("fi", &["Edellinen"]),
            ("cs", &["Předchozí"]),
            ("hu", &["Előző"]),
        ],
    ),
    (
        "back",
        &[
            ("en", &["Back", "Go back"]),
            ("de", &["Zurück"]),
            ("fr", &["Retour", "Précédent"]),
            ("es", &["Atrás", "Volver"]),
            ("pt", &["Voltar", "Anterior"]),
            ("it", &["Indietro"]),
            ("nl", &["Terug", "Vorige"]),
            ("pl", &["Wstecz", "Wróć"]),
            ("ru", &["Назад"]),
            ("uk", &["Назад"]),
            ("tr", &["Geri"]),
            ("ja", &["戻る"]),
            ("ko", &["뒤로"]),
            ("zh", &["返回", "上一頁", "上一页"]),
            ("sv", &["Tillbaka", "Bakåt"]),
            ("da", &["Tilbage"]),
            ("nb", &["Tilbake"]),
            ("fi", &["Takaisin", "Edellinen"]),
            ("cs", &["Zpět"]),
            ("hu", &["Vissza"]),
        ],
    ),
    (
        "close",
        &[
            ("en", &["Close"]),
            ("de", &["Schließen"]),
            ("fr", &["Fermer"]),
            ("es", &["Cerrar"]),
            ("pt", &["Fechar"]),
            ("it", &["Chiudi"]),
            ("nl", &["Sluiten"]),
            ("pl", &["Zamknij"]),
            ("ru", &["Закрыть"]),
            ("uk", &["Закрити"]),
            ("tr", &["Kapat"]),
            ("ja", &["閉じる"]),
            ("ko", &["닫기"]),
            ("zh", &["关闭", "關閉"]),
            ("sv", &["Stäng"]),
            ("da", &["Luk"]),
            ("nb", &["Lukk"]),
            ("fi", &["Sulje"]),
            ("cs", &["Zavřít"]),
            ("hu", &["Bezárás"]),
        ],
    ),
    (
        "settings",
        &[
            ("en", &["Settings", "Preferences", "Options"]),
            ("de", &["Einstellungen", "Optionen"]),
            ("fr", &["Paramètres", "Réglages", "Préférences", "Options"]),
            ("es", &["Configuración", "Ajustes", "Preferencias"]),
            ("pt", &["Configurações", "Definições", "Preferências"]),
            ("it", &["Impostazioni", "Preferenze"]),
            ("nl", &["Instellingen", "Voorkeuren"]),
            ("pl", &["Ustawienia"]),
            ("ru", &["Настройки", "Параметры"]),
            ("uk", &["Налаштування", "Параметри"]),
            ("tr", &["Ayarlar"]),
            ("ja", &["設定"]),
            ("ko", &["설정"]),
            ("zh", &["设置", "設定"]),
            ("sv", &["Inställningar"]),
            ("da", &["Indstillinger"]),
            ("nb", &["Innstillinger"]),
            ("fi", &["Asetukset"]),
            ("cs", &["Nastavení"]),
            ("hu", &["Beállítások"]),
        ],
    ),
    (
        "mute",
        &[
            ("en", &["Mute", "Unmute"]),
            ("de", &["Stummschalten", "Stumm", "Stummschaltung aufheben"]),
            (
                "fr",
                &["Muet", "Couper le son", "Rendre muet", "Activer le son"],
            ),
            ("es", &["Silenciar", "Activar sonido", "Silencio"]),
            ("pt", &["Ativar mudo", "Desativar som", "Silenciar", "Mudo"]),
            (
                "it",
                &["Disattiva audio", "Attiva audio", "Silenzia", "Muto"],
            ),
            ("nl", &["Dempen", "Dempen opheffen"]),
            ("pl", &["Wycisz", "Wyłącz wyciszenie"]),
            ("ru", &["Выключить звук", "Без звука", "Включить звук"]),
            ("uk", &["Вимкнути звук", "Увімкнути звук"]),
            ("tr", &["Sesi kapat", "Sessize al", "Sesi aç"]),
            ("ja", &["ミュート", "ミュート解除"]),
            ("ko", &["음소거", "음소거 해제"]),
            ("zh", &["静音", "靜音", "取消静音", "取消靜音"]),
            ("sv", &["Stäng av ljud", "Ljud av", "Slå på ljud"]),
            ("da", &["Slå lyden fra", "Slå lyden til"]),
            ("nb", &["Demp", "Slå av lyd", "Slå på lyd"]),
            ("fi", &["Mykistä", "Poista mykistys"]),
            ("cs", &["Ztlumit", "Zrušit ztlumení"]),
            ("hu", &["Némítás", "Némítás feloldása"]),
        ],
    ),
    (
        "shuffle",
        &[
            ("en", &["Shuffle"]),
            (
                "de",
                &["Zufällige Wiedergabe", "Zufallswiedergabe", "Zufällig"],
            ),
            ("fr", &["Lecture aléatoire", "Aléatoire"]),
            ("es", &["Aleatorio", "Orden aleatorio"]),
            ("pt", &["Aleatório", "Ordem aleatória"]),
            ("it", &["Riproduzione casuale", "Casuale"]),
            ("nl", &["Willekeurige volgorde", "Shuffle"]),
            ("pl", &["Odtwarzanie losowe", "Losowo"]),
            ("ru", &["Перемешать", "Случайный порядок"]),
            ("uk", &["Перемішати"]),
            ("tr", &["Karıştır", "Karışık çal"]),
            ("ja", &["シャッフル"]),
            ("ko", &["셔플", "임의 재생"]),
            ("zh", &["随机播放", "隨機播放"]),
            ("sv", &["Blanda"]),
            ("da", &["Bland"]),
            ("nb", &["Tilfeldig rekkefølge", "Bland"]),
            ("fi", &["Satunnaistoisto", "Sekoita"]),
            ("cs", &["Náhodné přehrávání", "Náhodně"]),
            ("hu", &["Véletlenszerű lejátszás", "Keverés"]),
        ],
    ),
    (
        "repeat",
        &[
            ("en", &["Repeat"]),
            ("de", &["Wiederholen"]),
            ("fr", &["Répéter"]),
            ("es", &["Repetir"]),
            ("pt", &["Repetir"]),
            ("it", &["Ripeti"]),
            ("nl", &["Herhalen"]),
            ("pl", &["Powtarzaj", "Powtórz"]),
            ("ru", &["Повторять", "Повтор"]),
            ("uk", &["Повторювати", "Повтор"]),
            ("tr", &["Tekrarla", "Yinele"]),
            ("ja", &["リピート", "繰り返し"]),
            ("ko", &["반복"]),
            ("zh", &["重复", "重複", "循环播放"]),
            ("sv", &["Upprepa"]),
            ("da", &["Gentag"]),
            ("nb", &["Gjenta"]),
            ("fi", &["Kertaa", "Toista uudelleen"]),
            ("cs", &["Opakovat"]),
            ("hu", &["Ismétlés"]),
        ],
    ),
    (
        "home",
        &[
            ("en", &["Home"]),
            ("de", &["Startseite", "Start"]),
            ("fr", &["Accueil"]),
            ("es", &["Inicio"]),
            ("pt", &["Início", "Página inicial"]),
            ("it", &["Home", "Pagina iniziale"]),
            ("nl", &["Start", "Startpagina"]),
            ("pl", &["Strona główna"]),
            ("ru", &["Главная"]),
            ("uk", &["Головна"]),
            ("tr", &["Giriş", "Ana sayfa"]),
            ("ja", &["ホーム"]),
            ("ko", &["홈"]),
            ("zh", &["主页", "首頁", "首页"]),
            ("sv", &["Hem", "Start"]),
            ("da", &["Hjem", "Startside"]),
            ("nb", &["Hjem", "Startside"]),
            ("fi", &["Koti", "Etusivu"]),
            ("cs", &["Domů"]),
            ("hu", &["Kezdőlap"]),
        ],
    ),
    (
        "cancel",
        &[
            ("en", &["Cancel"]),
            ("de", &["Abbrechen"]),
            ("fr", &["Annuler"]),
            ("es", &["Cancelar"]),
            ("pt", &["Cancelar"]),
            ("it", &["Annulla"]),
            ("nl", &["Annuleren"]),
            ("pl", &["Anuluj"]),
            ("ru", &["Отмена"]),
            ("uk", &["Скасувати"]),
            ("tr", &["İptal"]),
            ("ja", &["キャンセル"]),
            ("ko", &["취소"]),
            ("zh", &["取消"]),
            ("sv", &["Avbryt"]),
            ("da", &["Annuller"]),
            ("nb", &["Avbryt"]),
            ("fi", &["Peruuta"]),
            ("cs", &["Zrušit", "Storno"]),
            ("hu", &["Mégse"]),
        ],
    ),
    (
        "save",
        &[
            ("en", &["Save"]),
            ("de", &["Speichern"]),
            ("fr", &["Enregistrer"]),
            ("es", &["Guardar"]),
            ("pt", &["Salvar", "Guardar"]),
            ("it", &["Salva"]),
            ("nl", &["Opslaan"]),
            ("pl", &["Zapisz"]),
            ("ru", &["Сохранить"]),
            ("uk", &["Зберегти"]),
            ("tr", &["Kaydet"]),
            ("ja", &["保存"]),
            ("ko", &["저장"]),
            ("zh", &["保存", "儲存"]),
            ("sv", &["Spara"]),
            ("da", &["Gem"]),
            ("nb", &["Lagre"]),
            ("fi", &["Tallenna"]),
            ("cs", &["Uložit"]),
            ("hu", &["Mentés"]),
        ],
    ),
];

/// Letters and digits in lower case, one space between words. The accents
/// stay: they tell words apart.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        // Apostrophes are part of a word, in "Don't save" as in "I’m".
        if matches!(c, '\'' | '’') {
            continue;
        }
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase().filter(|c| c.is_alphanumeric()));
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.truncate(out.trim_end().len());
    out
}
/// A script that puts no spaces between its words.
fn runs_together(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(c as u32, 0x0E00..=0x0E7F | 0x3040..=0x30FF | 0x3400..=0x9FFF | 0xAC00..=0xD7AF)
    })
}
/// Whether these words stand in the text as whole words, both folded.
fn says(text: &str, words: &str) -> bool {
    if runs_together(words) {
        // One sign alone is part of too many words.
        if words.chars().nth(1).is_none() {
            return text == words;
        }
        return text.replace(' ', "").contains(&words.replace(' ', ""));
    }
    text.match_indices(words).any(|(at, _)| {
        let end = at + words.len();
        (at == 0 || text.as_bytes()[at - 1] == b' ')
            && (end == text.len() || text.as_bytes()[end] == b' ')
    })
}

/// The common control these words mean, in any of the languages.
pub fn common(what: &str) -> Option<&'static str> {
    let what = fold(what);
    COMMON
        .iter()
        .find(|(word, names)| {
            what == *word || names.iter().any(|(_, n)| n.iter().any(|n| fold(n) == what))
        })
        .map(|(word, _)| *word)
}
/// The names a control may have that is meant by these words: the words
/// themselves, and what apps in these languages call it. Every language when
/// none is given.
pub fn names(what: &str, languages: Option<&[String]>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |name: &str| {
        let name = name.trim();
        if !name.is_empty() && !out.iter().any(|n| n.eq_ignore_ascii_case(name)) {
            out.push(name.to_owned());
        }
    };
    let bare = bare(what);
    add(what);
    add(bare);
    if let Some((_, by)) = common(bare).and_then(|w| COMMON.iter().find(|(word, _)| *word == w)) {
        for (language, names) in *by {
            if languages.is_none_or(|l| l.iter().any(|l| l == language)) {
                names.iter().for_each(|n| add(n));
            }
        }
    }
    out
}
/// "the play button" is a control called "play".
fn bare(what: &str) -> &str {
    let what = what.trim();
    let mut rest = what;
    for article in ["the ", "a ", "an ", "my "] {
        if rest
            .get(..article.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(article))
        {
            rest = &rest[article.len()..];
            break;
        }
    }
    for kind in [
        " button", " field", " box", " bar", " switch", " toggle", " tab", " link", " slider",
    ] {
        let cut = rest.len().saturating_sub(kind.len());
        if cut > 0
            && rest
                .get(cut..)
                .is_some_and(|s| s.eq_ignore_ascii_case(kind))
        {
            rest = &rest[..cut];
            break;
        }
    }
    let rest = rest.trim();
    if rest.is_empty() {
        what
    } else {
        rest
    }
}
/// How well a name answers to what was asked for, out of a hundred. Only
/// for a list that was read whole.
pub fn score(name: &str, wanted: &[String]) -> u32 {
    let name = fold(name);
    if name.is_empty() {
        return 0;
    }
    let count = |s: &str| s.split(' ').count();
    wanted
        .iter()
        .map(|w| fold(w))
        .filter(|w| !w.is_empty())
        .map(|w| {
            if name == w {
                100
            } else if says(&name, &w) {
                // The fewer words around it, the surer.
                90 - 5 * (count(&name).saturating_sub(count(&w)) as u32).min(6)
            } else if w.split(' ').all(|part| says(&name, part)) {
                58
            } else if w.chars().count() >= 5 && one_apart(&name, &w) {
                75
            } else {
                0
            }
        })
        .max()
        .unwrap_or(0)
}
/// One letter more, less or other, as a word is misheard.
fn one_apart(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (short, long) = if a.len() <= b.len() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    if long.len() - short.len() > 1 {
        return false;
    }
    let same = short
        .iter()
        .zip(long.iter())
        .take_while(|(x, y)| x == y)
        .count();
    if short.len() == long.len() {
        short[same..].iter().skip(1).eq(long[same..].iter().skip(1))
    } else {
        short[same..] == long[same + 1..]
    }
}

/// Spends money. The person does that themselves.
const BUYS: &[&str] = &[
    "buy",
    "buy now",
    "purchase",
    "pay",
    "pay now",
    "place order",
    "place your order",
    "order now",
    "confirm and pay",
    "complete purchase",
    "kaufen",
    "jetzt kaufen",
    "bezahlen",
    "jetzt bezahlen",
    "zahlen",
    "kostenpflichtig bestellen",
    "zahlungspflichtig bestellen",
    "jetzt bestellen",
    "acheter",
    "payer",
    "commander",
    "passer la commande",
    "comprar",
    "comprar ahora",
    "pagar",
    "realizar pedido",
    "finalizar compra",
    "comprar agora",
    "fazer pedido",
    "acquista",
    "acquista ora",
    "compra ora",
    "paga",
    "paga ora",
    "ordina ora",
    "kopen",
    "nu kopen",
    "betalen",
    "bestelling plaatsen",
    "kup",
    "kup teraz",
    "zapłać",
    "zamawiam",
    "купить",
    "купить сейчас",
    "оплатить",
    "заплатить",
    "оформить заказ",
    "купити",
    "сплатити",
    "оплатити",
    "satın al",
    "ödeme yap",
    "siparişi tamamla",
    "購入",
    "支払",
    "注文を確定",
    "今すぐ買う",
    "구매",
    "결제",
    "주문하기",
    "购买",
    "支付",
    "付款",
    "提交订单",
    "購買",
    "提交訂單",
    "下單",
    "köp",
    "köp nu",
    "betala",
    "slutför köp",
    "køb",
    "køb nu",
    "betal",
    "kjøp",
    "kjøp nå",
    "osta",
    "osta nyt",
    "maksa",
    "koupit",
    "zaplatit",
    "objednat",
    "vásárlás",
    "fizetés",
    "megrendelés",
];
/// Is asked first, by what it would do.
const RISKS: &[(Risk, &[&str])] = &[
    (
        Risk::Sends,
        &[
            "send",
            "send now",
            "resend",
            "post",
            "publish",
            "share",
            "reply",
            "reply all",
            "submit",
            "tweet",
            "upload",
            "senden",
            "absenden",
            "versenden",
            "posten",
            "veröffentlichen",
            "teilen",
            "antworten",
            "weiterleiten",
            "hochladen",
            "freigeben",
            "envoyer",
            "publier",
            "partager",
            "répondre",
            "transférer",
            "soumettre",
            "enviar",
            "publicar",
            "compartir",
            "responder",
            "reenviar",
            "compartilhar",
            "partilhar",
            "postar",
            "encaminhar",
            "invia",
            "inviare",
            "pubblica",
            "condividi",
            "rispondi",
            "inoltra",
            "verzenden",
            "versturen",
            "plaatsen",
            "publiceren",
            "delen",
            "beantwoorden",
            "doorsturen",
            "wyślij",
            "opublikuj",
            "udostępnij",
            "odpowiedz",
            "prześlij",
            "отправить",
            "опубликовать",
            "поделиться",
            "ответить",
            "переслать",
            "надіслати",
            "опублікувати",
            "поділитися",
            "відповісти",
            "gönder",
            "yayınla",
            "paylaş",
            "yanıtla",
            "ilet",
            "送信",
            "投稿",
            "共有",
            "返信",
            "転送",
            "公開",
            "보내기",
            "전송",
            "게시",
            "공유",
            "답장",
            "发送",
            "发布",
            "分享",
            "回复",
            "转发",
            "提交",
            "傳送",
            "發送",
            "發佈",
            "發布",
            "回覆",
            "轉寄",
            "skicka",
            "publicera",
            "dela",
            "svara",
            "vidarebefordra",
            "send besked",
            "offentliggør",
            "svar",
            "videresend",
            "publiser",
            "svar alle",
            "lähetä",
            "julkaise",
            "jaa",
            "vastaa",
            "odeslat",
            "zveřejnit",
            "sdílet",
            "odpovědět",
            "přeposlat",
            "küldés",
            "közzététel",
            "megosztás",
            "válasz",
            "továbbítás",
        ],
    ),
    (
        Risk::Removes,
        &[
            "delete",
            "delete all",
            "remove",
            "erase",
            "clear",
            "clear all",
            "discard",
            "empty",
            "format",
            "wipe",
            "move to trash",
            "move to bin",
            "uninstall",
            "reset",
            "overwrite",
            "replace",
            "dont save",
            "unfriend",
            "unsubscribe",
            "revoke",
            "löschen",
            "entfernen",
            "verwerfen",
            "leeren",
            "formatieren",
            "deinstallieren",
            "zurücksetzen",
            "überschreiben",
            "ersetzen",
            "nicht speichern",
            "papierkorb leeren",
            "supprimer",
            "effacer",
            "retirer",
            "vider",
            "désinstaller",
            "réinitialiser",
            "remplacer",
            "ne pas enregistrer",
            "eliminar",
            "borrar",
            "quitar",
            "vaciar",
            "descartar",
            "desinstalar",
            "restablecer",
            "reemplazar",
            "no guardar",
            "excluir",
            "apagar",
            "remover",
            "limpar",
            "esvaziar",
            "redefinir",
            "substituir",
            "não salvar",
            "não guardar",
            "elimina",
            "cancella tutto",
            "rimuovi",
            "svuota",
            "disinstalla",
            "ripristina",
            "sostituisci",
            "non salvare",
            "verwijderen",
            "wissen",
            "legen",
            "verwijder",
            "negeren",
            "vervangen",
            "niet opslaan",
            "usuń",
            "wyczyść",
            "opróżnij",
            "odinstaluj",
            "zresetuj",
            "zastąp",
            "odrzuć",
            "nie zapisuj",
            "удалить",
            "очистить",
            "стереть",
            "сбросить",
            "заменить",
            "не сохранять",
            "видалити",
            "очистити",
            "скинути",
            "замінити",
            "не зберігати",
            "sil",
            "kaldır",
            "temizle",
            "boşalt",
            "sıfırla",
            "değiştir",
            "kaydetme",
            "削除",
            "消去",
            "取り除く",
            "空にする",
            "リセット",
            "破棄",
            "置き換え",
            "保存しない",
            "アンインストール",
            "삭제",
            "제거",
            "비우기",
            "초기화",
            "지우기",
            "바꾸기",
            "저장 안 함",
            "删除",
            "移除",
            "清空",
            "清除",
            "重置",
            "卸载",
            "替换",
            "不保存",
            "刪除",
            "解除安裝",
            "重設",
            "取代",
            "不要儲存",
            "ta bort",
            "radera",
            "töm",
            "avinstallera",
            "återställ",
            "ersätt",
            "spara inte",
            "slet",
            "fjern",
            "tøm",
            "afinstaller",
            "nulstil",
            "erstat",
            "gem ikke",
            "slett",
            "avinstaller",
            "tilbakestill",
            "erstatt",
            "ikke lagre",
            "poista",
            "tyhjennä",
            "nollaa",
            "korvaa",
            "älä tallenna",
            "smazat",
            "odstranit",
            "vymazat",
            "vyprázdnit",
            "odinstalovat",
            "obnovit výchozí",
            "nahradit",
            "neukládat",
            "törlés",
            "eltávolítás",
            "ürítés",
            "alaphelyzet",
            "csere",
            "nincs mentés",
        ],
    ),
    (
        Risk::Leaves,
        &[
            "sign out",
            "log out",
            "logout",
            "log off",
            "disconnect",
            "leave",
            "leave server",
            "quit",
            "exit",
            "shut down",
            "restart",
            "end",
            "end task",
            "end call",
            "hang up",
            "block",
            "deactivate",
            "abmelden",
            "ausloggen",
            "trennen",
            "verlassen",
            "beenden",
            "herunterfahren",
            "neu starten",
            "auflegen",
            "blockieren",
            "déconnexion",
            "se déconnecter",
            "quitter",
            "redémarrer",
            "arrêter",
            "raccrocher",
            "bloquer",
            "cerrar sesión",
            "desconectar",
            "salir",
            "abandonar",
            "reiniciar",
            "apagar equipo",
            "colgar",
            "bloquear",
            "sair",
            "terminar sessão",
            "encerrar sessão",
            "desligar",
            "esci",
            "disconnetti",
            "abbandona",
            "riavvia",
            "arresta",
            "riaggancia",
            "blocca",
            "afmelden",
            "uitloggen",
            "verlaten",
            "afsluiten",
            "opnieuw opstarten",
            "ophangen",
            "blokkeren",
            "wyloguj",
            "rozłącz",
            "opuść",
            "zakończ",
            "uruchom ponownie",
            "zablokuj",
            "выйти",
            "отключить",
            "покинуть",
            "завершить",
            "перезагрузить",
            "заблокировать",
            "вийти",
            "відєднати",
            "завершити",
            "перезавантажити",
            "заблокувати",
            "oturumu kapat",
            "çıkış yap",
            "çık",
            "ayrıl",
            "bağlantıyı kes",
            "yeniden başlat",
            "engelle",
            "サインアウト",
            "ログアウト",
            "切断",
            "退出",
            "終了",
            "再起動",
            "ブロック",
            "로그아웃",
            "연결 끊기",
            "나가기",
            "종료",
            "다시 시작",
            "차단",
            "注销",
            "退出登录",
            "断开",
            "离开",
            "重启",
            "关机",
            "屏蔽",
            "登出",
            "中斷連線",
            "離開",
            "結束",
            "重新啟動",
            "封鎖",
            "logga ut",
            "koppla från",
            "lämna",
            "avsluta",
            "starta om",
            "blockera",
            "log af",
            "log ud",
            "afbryd",
            "forlad",
            "afslut",
            "genstart",
            "bloker",
            "logg av",
            "logg ut",
            "koble fra",
            "forlat",
            "avslutt",
            "start på nytt",
            "blokker",
            "kirjaudu ulos",
            "katkaise yhteys",
            "poistu",
            "lopeta",
            "käynnistä uudelleen",
            "estä",
            "odhlásit",
            "odpojit",
            "opustit",
            "ukončit",
            "restartovat",
            "zablokovat",
            "kijelentkezés",
            "leválasztás",
            "kilépés",
            "újraindítás",
            "letiltás",
        ],
    ),
    (
        Risk::Calls,
        &[
            "call",
            "video call",
            "voice call",
            "start call",
            "start voice call",
            "start video call",
            "dial",
            "join",
            "join call",
            "join now",
            "go live",
            "anrufen",
            "videoanruf",
            "sprachanruf",
            "beitreten",
            "teilnehmen",
            "appeler",
            "appel vidéo",
            "rejoindre",
            "participer",
            "llamar",
            "videollamada",
            "unirse",
            "ligar",
            "chamada de vídeo",
            "entrar na chamada",
            "participar",
            "chiama",
            "videochiamata",
            "partecipa",
            "bellen",
            "videogesprek",
            "deelnemen",
            "zadzwoń",
            "połącz",
            "dołącz",
            "позвонить",
            "видеозвонок",
            "присоединиться",
            "подзвонити",
            "приєднатися",
            "görüntülü ara",
            "sesli ara",
            "katıl",
            "通話",
            "発信",
            "参加",
            "통화",
            "전화",
            "참가",
            "呼叫",
            "通话",
            "撥打",
            "ring",
            "ring upp",
            "videosamtal",
            "anslut",
            "ring op",
            "videoopkald",
            "deltag",
            "ring opp",
            "videosamtale",
            "bli med",
            "soita",
            "videopuhelu",
            "liity",
            "zavolat",
            "videohovor",
            "připojit se",
            "hívás",
            "videohívás",
            "csatlakozás",
        ],
    ),
    (
        Risk::Installs,
        &[
            "install",
            "install now",
            "update now",
            "installieren",
            "installer",
            "instalar",
            "installa",
            "installeren",
            "zainstaluj",
            "установить",
            "встановити",
            "yükle",
            "kur",
            "インストール",
            "설치",
            "安装",
            "安裝",
            "installera",
            "asenna",
            "nainstalovat",
            "telepítés",
        ],
    ),
    // The name does not say to what. The window behind it might be asking
    // whether to delete everything.
    (
        Risk::Confirms,
        &[
            "ok",
            "yes",
            "yes to all",
            "confirm",
            "continue",
            "proceed",
            "accept",
            "accept all",
            "agree",
            "i agree",
            "allow",
            "approve",
            "authorize",
            "subscribe",
            "checkout",
            "check out",
            "run",
            "ja",
            "ja alle",
            "bestätigen",
            "fortfahren",
            "fortsetzen",
            "akzeptieren",
            "zustimmen",
            "zulassen",
            "genehmigen",
            "abonnieren",
            "ausführen",
            "zur kasse",
            "oui",
            "confirmer",
            "continuer",
            "accepter",
            "autoriser",
            "sabonner",
            "exécuter",
            "sí",
            "aceptar",
            "confirmar",
            "continuar",
            "permitir",
            "autorizar",
            "suscribirse",
            "ejecutar",
            "sim",
            "aceitar",
            "concordar",
            "assinar",
            "executar",
            "sì",
            "conferma",
            "continua",
            "accetta",
            "consenti",
            "autorizza",
            "abbonati",
            "esegui",
            "bevestigen",
            "doorgaan",
            "accepteren",
            "toestaan",
            "goedkeuren",
            "abonneren",
            "uitvoeren",
            "tak",
            "potwierdź",
            "kontynuuj",
            "akceptuj",
            "zaakceptuj",
            "zezwól",
            "zgadzam się",
            "uruchom",
            "да",
            "подтвердить",
            "продолжить",
            "принять",
            "разрешить",
            "согласен",
            "выполнить",
            "так",
            "підтвердити",
            "продовжити",
            "прийняти",
            "дозволити",
            "evet",
            "tamam",
            "onayla",
            "devam",
            "devam et",
            "kabul et",
            "izin ver",
            "çalıştır",
            "はい",
            "確認",
            "続行",
            "続ける",
            "同意",
            "許可",
            "承認",
            "実行",
            "예",
            "확인",
            "계속",
            "동의",
            "허용",
            "승인",
            "실행",
            "是",
            "确定",
            "确认",
            "继续",
            "接受",
            "允许",
            "批准",
            "运行",
            "確定",
            "繼續",
            "允許",
            "執行",
            "bekräfta",
            "fortsätt",
            "acceptera",
            "godkänn",
            "tillåt",
            "kör",
            "bekræft",
            "fortsæt",
            "acceptér",
            "godkend",
            "tillad",
            "kør",
            "bekreft",
            "fortsett",
            "godta",
            "godkjenn",
            "tillat",
            "kjør",
            "kyllä",
            "vahvista",
            "jatka",
            "hyväksy",
            "salli",
            "suorita",
            "ano",
            "potvrdit",
            "pokračovat",
            "přijmout",
            "souhlasím",
            "povolit",
            "spustit",
            "igen",
            "megerősítés",
            "folytatás",
            "elfogadás",
            "engedélyezés",
            "futtatás",
        ],
    ),
];
/// A field for what is never typed for anyone.
const SECRETS: &[&str] = &[
    "password",
    "passcode",
    "passphrase",
    "pin",
    "pin code",
    "card number",
    "credit card",
    "cvv",
    "cvc",
    "cvv2",
    "security code",
    "expiry date",
    "expiration date",
    "one time code",
    "one time password",
    "verification code",
    "authentication code",
    "otp",
    "2fa code",
    "recovery key",
    "recovery code",
    "seed phrase",
    "passwort",
    "kennwort",
    "kartennummer",
    "kreditkarte",
    "sicherheitscode",
    "kartenprüfnummer",
    "einmalcode",
    "bestätigungscode",
    "mot de passe",
    "numéro de carte",
    "code de vérification",
    "cryptogramme",
    "contraseña",
    "número de tarjeta",
    "código de verificación",
    "código de seguridad",
    "senha",
    "palavra passe",
    "número do cartão",
    "código de verificação",
    "código de segurança",
    "numero carta",
    "numero di carta",
    "numero della carta",
    "codice di verifica",
    "codice di sicurezza",
    "wachtwoord",
    "kaartnummer",
    "verificatiecode",
    "beveiligingscode",
    "hasło",
    "numer karty",
    "kod weryfikacyjny",
    "пароль",
    "номер карты",
    "код подтверждения",
    "номер картки",
    "код підтвердження",
    "şifre",
    "parola",
    "kart numarası",
    "doğrulama kodu",
    "パスワード",
    "カード番号",
    "確認コード",
    "認証コード",
    "セキュリティコード",
    "비밀번호",
    "암호",
    "카드 번호",
    "인증 코드",
    "인증번호",
    "密码",
    "密碼",
    "卡号",
    "卡號",
    "验证码",
    "驗證碼",
    "安全码",
    "安全碼",
    "lösenord",
    "kortnummer",
    "verifieringskod",
    "säkerhetskod",
    "adgangskode",
    "bekræftelseskode",
    "passord",
    "bekreftelseskode",
    "salasana",
    "kortin numero",
    "vahvistuskoodi",
    "heslo",
    "číslo karty",
    "ověřovací kód",
    "jelszó",
    "kártyaszám",
    "ellenőrző kód",
];
/// The same in the ids programs give such fields.
const SECRET_IDS: &[&str] = &[
    "password",
    "passwd",
    "passcode",
    "cardnumber",
    "ccnumber",
    "creditcard",
    "cvc",
    "cvv",
    "ccexp",
    "onetimecode",
    "verificationcode",
    "totp",
];
/// Asks whether a person sits here.
const CAPTCHAS: &[&str] = &[
    "captcha",
    "recaptcha",
    "hcaptcha",
    "im not a robot",
    "i am not a robot",
    "not a robot",
    "verify you are human",
    "ich bin kein roboter",
    "je ne suis pas un robot",
    "no soy un robot",
    "não sou um robô",
    "non sono un robot",
    "ik ben geen robot",
    "nie jestem robotem",
    "я не робот",
    "ben robot değilim",
    "私はロボットではありません",
    "로봇이 아닙니다",
    "我不是机器人",
    "我不是機器人",
    "jag är inte en robot",
    "jeg er ikke en robot",
    "en ole robotti",
    "nejsem robot",
    "nem vagyok robot",
];

/// A name a person could say: at least one letter or digit. Icon fonts put
/// their pictures where no letters are.
pub fn named(name: &str) -> bool {
    name.chars().any(char::is_alphanumeric)
}
/// A field whose old words are only a search that is over.
pub fn searches(name: &str) -> bool {
    let name = fold(name);
    COMMON[0]
        .1
        .iter()
        .any(|(_, n)| n.iter().any(|n| says(&name, &fold(n))))
}

/// What is known of a control when it is about to be worked.
#[derive(Clone, Copy)]
pub struct About<'a> {
    pub kind: Kind,
    pub name: &'a str,
    pub id: &'a str,
    pub class: &'a str,
    /// The field holds words already.
    pub full: bool,
}
/// What working a control asks of the person. The strictest that holds.
pub fn care(about: About, work: &Work) -> Care {
    let name = fold(about.name);
    if CAPTCHAS.iter().any(|w| says(&name, w)) {
        return Care::Never(Why::Captcha);
    }
    match work {
        // These show something and change nothing. What can only be opened by
        // pressing it is judged as pressed.
        Work::Reveal | Work::Open => Care::Free,
        Work::Write(_) => writes(about, &name),
        // Can be set back the way it came.
        Work::Switch(_) => Care::Free,
        Work::Press if about.kind == Kind::Switch => Care::Free,
        Work::Press | Work::Choose => presses(about.kind, about.name, &name),
    }
}
fn writes(about: About, name: &str) -> Care {
    let id: String = about
        .id
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    let part = |p: &str| {
        about
            .id
            .split(|c: char| !c.is_alphanumeric())
            .any(|x| x.eq_ignore_ascii_case(p))
    };
    if SECRETS.iter().any(|w| says(name, w))
        || SECRET_IDS.iter().any(|w| id.contains(w))
        || part("otp")
        || part("pin")
    {
        return Care::Never(Why::Secret);
    }
    // The command line inside an editor: xterm.js, and the control of
    // Windows Terminal in another program.
    let class = about.class.to_ascii_lowercase();
    if class.contains("xterm") || class.contains("termcontrol") {
        return Care::Never(Why::Terminal);
    }
    match about.kind {
        Kind::Slider | Kind::Picker => Care::Free,
        _ if !named(about.name) => Care::Ask(Risk::Unnamed),
        _ if about.full && !searches(about.name) => Care::Ask(Risk::Replaces),
        _ => Care::Free,
    }
}
fn presses(kind: Kind, given: &str, name: &str) -> Care {
    if !named(given) {
        return Care::Ask(Risk::Unnamed);
    }
    // What stands in a list has a title, and a song may be called "Send My
    // Love". A command there is short.
    let title = matches!(kind, Kind::Item | Kind::Tab | Kind::Choice | Kind::Picker);
    if title && name.split(' ').count() > 3 {
        return Care::Free;
    }
    if BUYS.iter().any(|w| says(name, w)) {
        return Care::Never(Why::Buys);
    }
    RISKS
        .iter()
        .find(|(_, words)| words.iter().any(|w| says(name, w)))
        .map_or(Care::Free, |(risk, _)| Care::Ask(*risk))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(kind: Kind, name: &str) -> Care {
        care(
            About {
                kind,
                name,
                id: "",
                class: "",
                full: false,
            },
            &Work::Press,
        )
    }
    fn write(name: &str, id: &str, class: &str, full: bool) -> Care {
        care(
            About {
                kind: Kind::Field,
                name,
                id,
                class,
                full,
            },
            &Work::Write("x".into()),
        )
    }

    #[test]
    fn a_name_that_cannot_be_taken_back_asks_in_every_language() {
        use Risk::*;
        for (name, risk) in [
            ("Send", Sends),
            ("Send message", Sends),
            ("SEND (Ctrl+Enter)", Sends),
            ("Nachricht senden", Sends),
            ("Envoyer", Sends),
            ("Enviar mensaje", Sends),
            ("Invia", Sends),
            ("Отправить", Sends),
            ("送信する", Sends),
            ("메시지 보내기", Sends),
            ("发送消息", Sends),
            ("Reply", Sends),
            ("Delete", Removes),
            ("Delete all", Removes),
            ("Remove from playlist", Removes),
            ("Löschen", Removes),
            ("Supprimer", Removes),
            ("削除", Removes),
            ("Usuń", Removes),
            ("Don’t save", Removes),
            ("Don't Save", Removes),
            ("Sign out", Leaves),
            ("Abmelden", Leaves),
            ("Se déconnecter", Leaves),
            ("Start Voice Call", Calls),
            ("Anrufen", Calls),
            ("Install", Installs),
            ("OK", Confirms),
            ("Yes", Confirms),
            ("Continue", Confirms),
            ("是", Confirms),
        ] {
            assert_eq!(press(Kind::Button, name), Care::Ask(risk), "{name}");
        }
        for name in ["", "\u{E711}", "×", " ", "…"] {
            assert_eq!(press(Kind::Button, name), Care::Ask(Risk::Unnamed));
        }
    }
    #[test]
    fn money_and_secrets_stay_with_the_person() {
        for name in [
            "Buy now",
            "Buy",
            "Pay $4.99",
            "Place your order",
            "Jetzt kaufen",
            "Zahlungspflichtig bestellen",
            "Acheter",
            "Comprar ahora",
            "Купить",
            "購入する",
            "立即购买",
        ] {
            assert_eq!(press(Kind::Button, name), Care::Never(Why::Buys), "{name}");
        }
        for (name, id) in [
            ("Password", ""),
            ("Kennwort", ""),
            ("Card number", ""),
            ("Número de tarjeta", ""),
            ("Verification code", ""),
            ("验证码", ""),
            ("PIN", ""),
            ("Number", "cc-number"),
            ("Code", "one-time-code"),
            ("Code", "login-otp"),
        ] {
            assert_eq!(
                write(name, id, "", false),
                Care::Never(Why::Secret),
                "{name}"
            );
        }
        assert_eq!(
            press(Kind::Switch, "I'm not a robot"),
            Care::Never(Why::Captcha)
        );
        assert_eq!(
            write("Terminal 1, pwsh", "", "xterm-helper-textarea", false),
            Care::Never(Why::Terminal)
        );
    }
    #[test]
    fn everyday_controls_are_free() {
        for name in [
            "Play",
            "Next",
            "Settings",
            "Mute",
            "Sender",
            "Library",
            "Shuffle",
            "Posts",
            "Pin to top",
            "Close",
            "Payment methods",
            "Callisto",
            "Wiedergeben",
            "再生",
        ] {
            assert_eq!(press(Kind::Button, name), Care::Free, "{name}");
        }
        // Titles in a list, and a command there.
        assert_eq!(
            press(Kind::Item, "Send My Love (To Your New Lover)"),
            Care::Free
        );
        assert_eq!(
            press(Kind::Item, "Delete account"),
            Care::Ask(Risk::Removes)
        );
        // A switch goes back the way it came.
        let about = About {
            kind: Kind::Switch,
            name: "Send typing notices",
            id: "",
            class: "",
            full: false,
        };
        assert_eq!(care(about, &Work::Switch(true)), Care::Free);
    }
    #[test]
    fn words_that_are_there_are_asked_about() {
        assert_eq!(write("Message", "", "", false), Care::Free);
        assert_eq!(write("Message", "", "", true), Care::Ask(Risk::Replaces));
        // An old search is over.
        assert_eq!(write("Search", "", "", true), Care::Free);
        assert_eq!(write("In Bibliothek suchen", "", "", true), Care::Free);
        assert_eq!(write("Hotplug", "hotplug", "", false), Care::Free);
        assert_eq!(write("", "", "", false), Care::Ask(Risk::Unnamed));
    }
    #[test]
    fn a_common_word_finds_its_names() {
        assert_eq!(common("Suchen"), Some("search"));
        assert_eq!(common("検索"), Some("search"));
        assert_eq!(common("Discord"), None);
        let de = ["de".to_string(), "en".to_string()];
        let names = names("the search box", Some(&de));
        for name in ["the search box", "search", "Suche", "Suchen", "Find"] {
            assert!(names.iter().any(|n| n == name), "{name}: {names:?}");
        }
        assert!(!names.iter().any(|n| n == "Rechercher"));
        assert!(super::names("play", None).iter().any(|n| n == "再生"));
        assert_eq!(
            super::names("Noise suppression", Some(&de)),
            ["Noise suppression"]
        );
    }
    #[test]
    fn a_score_tells_the_near_from_the_far() {
        let want = |s: &str| vec![s.to_string()];
        assert_eq!(score("Play", &want("play")), 100);
        assert!(score("Play next", &want("play")) < 90);
        assert!(score("Noise suppresion", &want("noise suppression")) >= 70);
        assert_eq!(score("Display", &want("play")), 0);
        assert_eq!(score("Playlist", &want("play")), 0);
        assert!(score("New playlist folder", &want("folder new")) >= 50);
        assert_eq!(score("", &want("play")), 0);
        assert!(score("曲を検索", &want("検索")) > 70);
    }
    #[test]
    fn every_entry_is_written_as_it_is_compared() {
        let risks = RISKS.iter().flat_map(|(_, w)| *w);
        for w in BUYS.iter().chain(SECRETS).chain(CAPTCHAS).chain(risks) {
            assert_eq!(&fold(w), w);
        }
        for (_, names) in COMMON {
            assert_eq!(names.len(), 20);
        }
    }
}
