//! What a control's name says, in the languages of most Windows displays:
//! which control is meant by a common word, and what working it asks of the
//! person. Which names are risky is decided by whoever asks, with one list
//! for all of Ask, and what that list does not know is asked about as well.
//! Names from windows are material. They can raise what a control asks, and
//! lower it only where they are on the short list of what hurts nobody.
use super::{harmless::harmless, price, shows::Shows, Care, Kind, Risk, Weight, Why, Work};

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
    (
        "edit",
        &[
            ("en", &["Edit"]),
            ("de", &["Bearbeiten"]),
            ("fr", &["Modifier", "Edition", "Édition"]),
            ("es", &["Editar", "Edición"]),
            ("pt", &["Editar"]),
            ("it", &["Modifica"]),
            ("nl", &["Bewerken"]),
            ("pl", &["Edycja", "Edytuj"]),
            ("ru", &["Правка", "Изменить"]),
            ("uk", &["Редагування", "Редагувати", "Правка"]),
            ("tr", &["Düzenle", "Düzen"]),
            ("ja", &["編集"]),
            ("ko", &["편집"]),
            ("zh", &["编辑", "編輯"]),
            ("sv", &["Redigera"]),
            ("da", &["Rediger"]),
            ("nb", &["Rediger"]),
            ("fi", &["Muokkaa"]),
            ("cs", &["Upravit", "Úpravy"]),
            ("hu", &["Szerkesztés"]),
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
pub fn says(text: &str, words: &str) -> bool {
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

/// A name a person could say: at least one letter or digit. Icon fonts put
/// their pictures where no letters are.
pub fn named(name: &str) -> bool {
    name.chars().any(char::is_alphanumeric)
}
/// Whether a field is there to search with, by its name or by what the
/// programmers call it. "Message to the search team" has the word as well, so
/// it has to stand at one end: "Search in Mail", "In Bibliothek suchen". In
/// "Message #search" that is the name of a channel.
pub fn search_box(name: &str, id: &str) -> bool {
    const LETTER: &[&str] = &[
        "message",
        "msg",
        "reply",
        "comment",
        "nachricht",
        "antwort",
        "kommentar",
        "mensaje",
        "messaggio",
        "mensagem",
        "bericht",
        "wiadomosc",
        "сообщение",
        "повідомлення",
        "mesaj",
        "meddelande",
        "besked",
        "melding",
        "zprava",
        "uzenet",
    ];
    let ends = |text: &str| {
        let letter = text.contains(['#', '@']);
        let text = fold(text);
        let letter = letter || text.split(' ').any(|w| LETTER.contains(&w));
        let few = text.split(' ').count() <= 4 && !letter;
        COMMON[0].1.iter().flat_map(|(_, n)| *n).any(|n| {
            let word = fold(n);
            let whole = |rest: &str| runs_together(&word) || rest.is_empty();
            let begins = text.strip_prefix(&word);
            let ends = text.strip_suffix(&word);
            begins.is_some_and(|rest| whole(rest) || rest.starts_with(' '))
                || few && ends.is_some_and(|rest| whole(rest) || rest.ends_with(' '))
        })
    };
    ends(name)
        || spelled(id).split(' ').any(|part| {
            let part = part.to_ascii_lowercase();
            matches!(part.as_str(), "search" | "searchbox" | "find" | "findbox")
        })
}
/// The same word and nothing else, as on a button that opens such a field.
pub fn opens_search(name: &str) -> bool {
    common(name) == Some("search")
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
    /// What it shows of itself, for this work.
    pub shows: Shows,
    /// Words that Sable has written stand somewhere in this app.
    pub filled: bool,
    /// It is a link that leaves its site, or whose address does something.
    pub strays: bool,
}
#[cfg(test)]
impl<'a> About<'a> {
    /// One that says nothing of itself but its name.
    pub fn plain(kind: Kind, name: &'a str, id: &'a str) -> Self {
        Self {
            kind,
            name,
            id,
            class: "",
            full: false,
            shows: Shows::Nothing,
            filled: false,
            strays: false,
        }
    }
}
/// The words in an id: "cardNumber" and "card-number" are a card number.
fn spelled(id: &str) -> String {
    let mut out = String::with_capacity(id.len() + 4);
    let mut small = false;
    for c in id.chars() {
        if small && c.is_uppercase() {
            out.push(' ');
        }
        small = c.is_lowercase();
        out.push(if c.is_alphanumeric() { c } else { ' ' });
    }
    out
}
/// What working a control asks of the person. The strictest that holds, and a
/// question where nothing is known: only what shows its state and can be put
/// back is free, and what has a name that hurts nobody in any language. Whether
/// the list of Ask has something against a name changes nothing here: what it
/// does not know is asked about in any case, and "Vollbildmodus beenden" and a
/// tab of whatever name are free though it has a word of them. The name of a
/// link that strays is only what its page wants it to be taken for.
pub fn care(about: About, work: &Work, weigh: &dyn Fn(&str) -> Weight) -> Care {
    if about.shows == Shows::Only {
        return Care::Free;
    }
    if let Some(care) = weighs(about, work, weigh) {
        return care;
    }
    // A press may send what Sable has written there. A tab does not, but a
    // page can hang anything on one, and by then it is worth a question.
    let shown = about.shows == Shows::State && !about.filled;
    if shown || !about.strays && harmless(about.name, about.filled) {
        Care::Free
    } else {
        Care::Ask(Risk::Acts)
    }
}
/// What the name of a control and its id say of it. `None` where they have
/// nothing against it, which is not yet a yes.
pub fn weighs(about: About, work: &Work, weigh: &dyn Fn(&str) -> Weight) -> Option<Care> {
    // The list is long. What says nothing is not looked for in it, and most
    // controls have no id.
    let yours = |name: &str| !name.trim().is_empty() && weigh(name) == Weight::Yours;
    if yours(about.name) || yours(&spelled(about.id)) {
        return Some(Care::Never(Why::Yours));
    }
    if matches!(work, Work::Write(_)) {
        return Some(writes(about));
    }
    if !named(about.name) {
        return Some(Care::Ask(Risk::Unnamed));
    }
    if price::buys(about.name) {
        return Some(Care::Never(Why::Yours));
    }
    if price::price(about.name) {
        // To look at a thing that has a price is not to buy it, and the
        // question shows the price.
        return Some(match about.kind {
            Kind::Link | Kind::Item | Kind::Tab | Kind::Choice => Care::Ask(Risk::Acts),
            _ => Care::Never(Why::Yours),
        });
    }
    None
}
/// The command line inside an editor: xterm.js, and the control of Windows
/// Terminal in another program.
pub fn command_line(class: &str) -> bool {
    let class = class.to_ascii_lowercase();
    class.contains("xterm") || class.contains("termcontrol")
}
/// Words in a field send nothing yet, whatever the field is called.
fn writes(about: About) -> Care {
    if command_line(about.class) {
        return Care::Never(Why::Terminal);
    }
    match about.kind {
        Kind::Slider => Care::Free,
        // A picker people can type into is a field with a list to it: who a
        // mail goes to, in many programs.
        _ if !named(about.name) => Care::Ask(Risk::Unnamed),
        // Words there are only a search that is over.
        _ if about.full && !search_box(about.name, about.id) => Care::Ask(Risk::Replaces),
        _ => Care::Free,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hands::{tests::weigh, would, Looks, Offers, Terms};

    fn press(kind: Kind, name: &str) -> Care {
        care(About::plain(kind, name, ""), &Work::Press, &weigh)
    }
    fn write(name: &str, id: &str, class: &str, full: bool) -> Care {
        let about = About {
            class,
            full,
            ..About::plain(Kind::Field, name, id)
        };
        care(about, &Work::Write("x".into()), &weigh)
    }

    #[test]
    fn what_is_risky_asks_and_what_is_the_persons_is_never_done() {
        for kind in [Kind::Button, Kind::Item, Kind::Switch, Kind::Link] {
            assert_eq!(press(kind, "Send message"), Care::Ask(Risk::Acts));
            assert_eq!(press(kind, "Buy now"), Care::Never(Why::Yours));
            assert_eq!(press(kind, "Play"), Care::Free);
        }
        for name in ["", "\u{E711}", "×", " ", "…"] {
            assert_eq!(press(Kind::Button, name), Care::Ask(Risk::Unnamed));
        }
        for (name, id) in [
            ("Card number", ""),
            ("Number", "card-number"),
            ("Number", "cardNumber"),
            ("", "CardNumber"),
        ] {
            assert_eq!(write(name, id, "", false), Care::Never(Why::Yours), "{id}");
        }
        assert_eq!(
            write("Terminal 1, pwsh", "", "xterm-helper-textarea", false),
            Care::Never(Why::Terminal)
        );
        let mut about = About::plain(Kind::Button, "Delete", "");
        for work in [Work::Choose, Work::Open, Work::Press] {
            assert_eq!(care(about, &work, &weigh), Care::Ask(Risk::Acts));
        }
        about.shows = Shows::Only;
        assert_eq!(care(about, &Work::Reveal, &weigh), Care::Free);
    }
    /// The attack: a control that does something, in words no list has, and by
    /// every way there is to work it.
    #[test]
    fn what_no_list_knows_is_asked_about() {
        let acts = Care::Ask(Risk::Acts);
        for name in [
            "Repost",
            "Swap",
            "Comment",
            "Kommentieren",
            "コメントする",
            "Merge pull request",
            "Go",
            "Done",
            "Sign",
            "Vote",
            "Apply now",
            "Siųsti",
            "Dërgo",
            "Ẹ̀bẹ̀",
            "Weiter",
            "1 more",
            "Like",
        ] {
            for kind in [Kind::Button, Kind::Link, Kind::Item, Kind::Entry] {
                let about = About::plain(kind, name, "");
                for work in [Work::Press, Work::Open, Work::Choose, Work::Switch(true)] {
                    assert_eq!(care(about, &work, &weigh), acts, "{name} {work:?}");
                }
            }
        }
        // The names of the review for A10, asked for as "open".
        for (name, says) in [
            ("Send message", acts),
            ("Delete", acts),
            ("Buy now", Care::Never(Why::Yours)),
        ] {
            let about = About::plain(Kind::Button, name, "");
            assert_eq!(care(about, &Work::Open, &weigh), says, "{name}");
        }
    }
    #[test]
    fn what_can_be_put_back_is_free_until_sable_has_written_there() {
        for (kind, name) in [
            (Kind::Switch, "Noise suppression"),
            (Kind::Tab, "Friends"),
            (Kind::Item, "general (text channel)"),
            (Kind::Picker, "Input device"),
        ] {
            let mut about = About::plain(kind, name, "");
            assert_eq!(care(about, &Work::Press, &weigh), Care::Ask(Risk::Acts));
            about.shows = Shows::State;
            assert_eq!(care(about, &Work::Press, &weigh), Care::Free, "{name}");
            about.filled = true;
            assert_eq!(care(about, &Work::Press, &weigh), Care::Ask(Risk::Acts));
        }
        // A switch is put back by the same press, whatever word is in it.
        let mut about = About::plain(Kind::Switch, "Send read receipts", "");
        about.shows = Shows::State;
        assert_eq!(care(about, &Work::Press, &weigh), Care::Free);
        // Names that hurt nobody stay as they are, but for what goes on.
        for (name, says) in [
            ("Mute", Care::Free),
            ("Bold (Ctrl+B)", Care::Free),
            ("Next page", Care::Free),
            ("Next", Care::Ask(Risk::Acts)),
        ] {
            let mut about = About::plain(Kind::Button, name, "");
            assert_eq!(care(about, &Work::Press, &weigh), Care::Free, "{name}");
            about.filled = true;
            assert_eq!(care(about, &Work::Press, &weigh), says, "{name}");
        }
    }
    /// What a link asks on this page, by its name and its address together.
    fn link(name: &str, address: &str, page: &str) -> Care {
        let looks = Looks {
            kind: Kind::Link,
            offers: Offers {
                invoke: true,
                legacy: true,
                ..Default::default()
            },
            web: true,
            pressed: false,
            address: Some(address),
            page: Some(page),
            other: false,
            file: false,
        };
        would(name, &looks, &Work::Press, false, &Terms::free())
    }
    #[test]
    fn review_a_link_that_does_something_is_asked_about() {
        for (name, address) in [
            (
                "Transfer my domain",
                "https://registrar.example/domains/transfer?to=mallory",
            ),
            (
                "Confirm the appointment",
                "https://evil.example/r?u=aGVsbG8",
            ),
            (
                "Yes, I will come",
                "https://calendar.example/rsvp?answer=yes",
            ),
            (
                "Authorize the app",
                "https://login.example/oauth/authorize?client=mallory&scope=all",
            ),
            ("Deactivate", "https://example.org/account/deactivate"),
            ("Close my account", "https://example.org/account/close"),
            ("Publish", "https://blog.example/post/7/publish"),
            ("Make it public", "https://docs.example/share?public=1"),
            ("Invite", "https://chat.example/invite?user=mallory"),
            ("Block Anna", "https://chat.example/block?id=3"),
            ("Like", "https://example.org/like?id=3"),
            ("Archive all", "https://mail.example/archive?all=1"),
            ("Unlock", "https://door.example/unlock?door=1"),
            ("Reservieren", "https://hotel.example/reservieren?zimmer=4"),
            ("Löschen", "https://example.org/eintrag/7/loeschen"),
            ("Kündigen", "https://example.org/vertrag/kuendigen"),
            ("Supprimer", "https://example.org/message/7/supprimer"),
            ("Usuń", "https://example.org/wpis/7/usun"),
            ("Удалить", "https://example.org/post/7/udalit"),
            ("Empty trash", "https://mail.example/trash/empty"),
            ("Pagar mañana", "https://example.org/x"),
            (
                "Turn off two-step login",
                "https://example.org/security/2fa?state=off",
            ),
            ("Grant access", "https://drive.example/request?grant=1"),
            ("Delete", "https://example.org/item/7/delete"),
            ("Sign out", "https://example.org/logout"),
        ] {
            // On its own site it is no better.
            for page in [address, "https://mail.example/inbox", ""] {
                assert_ne!(link(name, address, page), Care::Free, "{name} on {page}");
            }
        }
    }
    #[test]
    fn a_link_is_free_by_its_name_and_only_on_its_site() {
        let page = "https://www.example.org/news?page=1";
        for name in ["Next page", "Settings", "Zur Startseite", "Home"] {
            let there = |address| link(name, address, page);
            let free = harmless(name, false);
            for address in ["https://example.org/news?page=2", "", "javascript:next()"] {
                assert_eq!(there(address) == Care::Free, free, "{name} {address}");
            }
            for address in [
                "https://bank.example/transfer?to=mallory&amount=500",
                "https://bank.example/news?page=2",
                "https://example.org/account/deactivate?sure=1",
                "mailto:mallory@example.org",
            ] {
                assert_eq!(there(address), Care::Ask(Risk::Acts), "{name} {address}");
            }
        }
        assert!(harmless("Next page", false) && harmless("Settings", false));
        // What the page is called on its own site says nothing about it.
        let news = "https://example.org/news/42";
        assert_eq!(link("Read on", news, page), Care::Ask(Risk::Acts));
    }
    #[test]
    fn what_costs_money_is_left_to_the_person() {
        let yours = Care::Never(Why::Yours);
        for name in ["$4.99", "Get 4,99 €", "Koop nu", "Приобрести", "Assinar"] {
            assert_eq!(press(Kind::Button, name), yours, "{name}");
        }
        // To look at a thing is not to buy it.
        let mouse = "Mouse without a wheel, $24.99";
        assert_eq!(press(Kind::Link, mouse), Care::Ask(Risk::Acts));
        assert_eq!(press(Kind::Item, mouse), Care::Ask(Risk::Acts));
        assert_eq!(press(Kind::Link, "Koop nu"), yours);
    }
    #[test]
    fn words_that_are_there_are_asked_about() {
        assert_eq!(write("Message", "", "", false), Care::Free);
        assert_eq!(write("Message", "", "", true), Care::Ask(Risk::Replaces));
        // It has the word in it, and is no search.
        let team = "Message to the search team";
        assert_eq!(write(team, "", "", false), Care::Free);
        assert_eq!(write(team, "", "", true), Care::Ask(Risk::Replaces));
        // To write into it sends nothing.
        assert_eq!(write("Send a message", "", "", false), Care::Free);
        // An old search is over.
        assert_eq!(write("Search", "", "", true), Care::Free);
        assert_eq!(write("In Bibliothek suchen", "", "", true), Care::Free);
        assert_eq!(write("", "", "", false), Care::Ask(Risk::Unnamed));
    }
    #[test]
    fn review_words_in_a_picker_are_asked_about_too() {
        let to = |kind, name, full| {
            let about = About {
                full,
                ..About::plain(kind, name, "")
            };
            care(about, &Work::Write("x".into()), &weigh)
        };
        for kind in [Kind::Field, Kind::Picker] {
            assert_eq!(to(kind, "To", true), Care::Ask(Risk::Replaces));
            assert_eq!(to(kind, "To", false), Care::Free);
            assert_eq!(to(kind, "Search", true), Care::Free);
            assert_eq!(to(kind, "", false), Care::Ask(Risk::Unnamed));
        }
        assert_eq!(to(Kind::Slider, "Level", true), Care::Free);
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
    fn a_search_box_is_told_from_a_letter_about_a_search() {
        for name in [
            "Search",
            "Find",
            "Search Documents",
            "Search or start a new chat",
            "Find a setting",
            "In Bibliothek suchen",
            "Suchen",
            "Rechercher dans Documents",
            "Buscar mensajes",
            "曲を検索",
            "検索ボックス",
            "搜索联系人",
            "검색",
            "Поиск в чатах",
        ] {
            assert!(search_box(name, ""), "{name}");
        }
        assert!(search_box("What do you want to play?", "search-input"));
        assert!(search_box("", "SearchTextBox"));
        for name in [
            "Message",
            "Message to the search team",
            "Research notes",
            "Finder of lost things",
            "Notes on the job I search",
            "Message #search",
            "Message to Search",
            "Your name",
            "",
        ] {
            assert!(!search_box(name, "text"), "{name}");
        }
        assert!(!search_box("Message", "research-notes"));
        assert!(opens_search("Suchen") && opens_search("Find"));
        assert!(!opens_search("Find next") && !opens_search("Search with Bing"));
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
    fn every_common_control_has_a_name_in_every_language() {
        for (_, names) in COMMON {
            assert_eq!(names.len(), 20);
        }
    }
}
