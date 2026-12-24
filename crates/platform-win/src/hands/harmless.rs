//! The names of controls that hurt nobody: play, next page, bold, close. A
//! list like this may only ever make something free. What is not on it is
//! asked about, so a gap costs a question and no more.
//!
//! It is the only one there is: what a model's steps are held against goes by
//! it as well.
//!
//! `harmless.txt` has what these controls are called in some hundred
//! languages, by the translations of Chromium and of pdf.js and, for what
//! those do not have, by hand. A name that also stands for something that
//! sends, buys, deletes, agrees or starts is not on it, in whatever language
//! that is: "Weiter" is "Next" and "Continue", "Ara" is "Search" and "Call".
use super::player::says;
use std::{collections::HashSet, sync::LazyLock};

/// One name to a line as [`flat`] makes it, in the order of its bytes. A mark
/// at the end stands for one that goes on to what comes next.
const LIST: &str = include_str!("harmless.txt");
const GOES_ON: char = '>';
/// What music players call the two entries that Sable uses in the menu of a
/// song, where the list has no such name. They play it, and open the list of
/// playlists.
static OF_PLAYERS: LazyLock<HashSet<String>> = LazyLock::new(|| {
    let all = says::PLAY.iter().chain(says::ADD);
    all.map(|name| flat(name)).collect()
});

/// A name as the list has it: small letters, one space between words and no
/// marks around them. Every sign that is part of a letter stays, also the ones
/// that are no letters by themselves: without them words of India and
/// Thailand are the same that are not.
pub fn flat(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.to_lowercase().chars() {
        // Parts of a word, dots over an i that has one, and what nobody sees.
        if matches!(c, '\'' | '’' | '\u{307}' | '\u{FEFF}')
            || matches!(c as u32, 0x200B..=0x200F | 0x2060..=0x2069)
        {
            continue;
        }
        let gap = c.is_ascii() && !c.is_ascii_alphanumeric()
            || c.is_whitespace()
            || matches!(c as u32, 0x2010..=0x205F)
            || "«»·¿¡、。・「」（）：！？，；".contains(c);
        if !gap {
            out.push(c)
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ')
        }
    }
    out.truncate(out.trim_end().len());
    out
}
/// Whether the list has it, and whether it goes on from there.
fn listed(name: &str) -> Option<bool> {
    if name.is_empty() {
        return None;
    }
    // The start of the first line that is not before the name.
    let (mut low, mut high) = (0, LIST.len());
    while low < high {
        // Both ends stand behind a break or at an end, and what is searched
        // for in between is one byte of its own: nothing is cut in a letter.
        let middle = low + (high - low) / 2;
        let start = LIST.as_bytes()[low..middle]
            .iter()
            .rposition(|b| *b == b'\n')
            .map_or(low, |at| low + at + 1);
        let end = LIST.as_bytes()[start..]
            .iter()
            .position(|b| *b == b'\n')
            .map_or(LIST.len(), |at| start + at);
        let line = LIST.get(start..end)?.trim_end_matches('\r');
        let bare = line.trim_end_matches(GOES_ON);
        match bare.cmp(name) {
            std::cmp::Ordering::Equal => return Some(bare.len() < line.len()),
            std::cmp::Ordering::Less => low = (end + 1).min(high),
            std::cmp::Ordering::Greater => high = start,
        }
    }
    None
}
/// A key as programs write it beside a name.
fn key(word: &str) -> bool {
    let word = word.trim().to_lowercase();
    let number = |rest: &str| rest.parse::<u8>().is_ok_and(|n| (1..=24).contains(&n));
    word.chars().count() == 1
        || word.strip_prefix('f').is_some_and(number)
        || matches!(
            word.as_str(),
            "ctrl"
                | "strg"
                | "control"
                | "cmd"
                | "alt"
                | "altgr"
                | "option"
                | "shift"
                | "umschalt"
                | "maj"
                | "mayús"
                | "maiusc"
                | "win"
                | "windows"
                | "esc"
                | "escape"
                | "space"
                | "leertaste"
                | "tab"
                | "up"
                | "down"
                | "left"
                | "right"
                | "home"
                | "end"
        )
}
/// "Bold (Ctrl+B)" and "Undo Ctrl+Z" without their keys. What else stands in
/// brackets is part of the name.
fn without_keys(name: &str) -> &str {
    let name = name.trim_end();
    if let Some((before, keys)) = name
        .strip_suffix(')')
        .and_then(|rest| rest.rsplit_once('('))
    {
        let all = |keys: &str| keys.split(['+', ' ']).filter(|k| !k.is_empty()).all(key);
        if !before.trim().is_empty() && !keys.trim().is_empty() && all(keys) {
            return before;
        }
    }
    match name.rsplit_once(' ') {
        Some((before, keys)) if keys.contains('+') && keys.split('+').all(key) => before,
        _ => name,
    }
}
/// Whether a control of this name hurts nobody. `filled`: Sable has written
/// into its window, and what goes on from there takes that along.
pub fn harmless(name: &str, filled: bool) -> bool {
    let bare = flat(without_keys(name));
    match listed(&bare) {
        Some(goes_on) => !(goes_on && filled),
        None => OF_PLAYERS.contains(&bare),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_in_order_and_every_line_of_it_is_found() {
        let lines: Vec<_> = LIST.lines().collect();
        assert!(lines.len() > 5000, "{}", lines.len());
        for line in &lines {
            let bare = line.trim_end_matches(GOES_ON);
            assert_eq!(flat(bare), bare);
            assert_eq!(listed(bare), Some(bare != *line), "{line}");
        }
        assert!(lines
            .windows(2)
            .all(|two| two[0].trim_end_matches(GOES_ON) < two[1].trim_end_matches(GOES_ON)));
        for name in ["", ">", "\n", "zzzz", "0", "pla", "plays", "play\npause"] {
            assert_eq!(listed(name), None, "{name:?}");
        }
    }
    #[test]
    fn what_people_use_all_day_is_on_it() {
        for name in [
            "Play",
            "Play (k)",
            "Pause (k)",
            "Mute (m)",
            "Mute",
            "Unmute",
            "Mute microphone",
            "Next page",
            "Previous page",
            "Refresh",
            "Reload",
            "Bold",
            "Bold (Ctrl+B)",
            "Undo Ctrl+Z",
            "Close",
            "Close tab",
            "User Settings",
            "Settings…",
            "Picture-in-picture",
            "Go back",
            "Show more",
            "Close window",
            "Library",
            "Filter",
            "Nächstes Lied",
            "Bibliothèque",
            "その他",
            // Other languages of Windows.
            "Wiedergeben",
            "Nächste Seite",
            "Fett (Strg+B)",
            "Neu laden",
            "Einstellungen",
            "Stummschalten",
            "Lecture",
            "Page suivante",
            "Paramètres",
            "Reproducir",
            "Configuración",
            "Riproduci",
            "Impostazioni",
            "Reproduzir",
            "Configurações",
            "Afspelen",
            "Instellingen",
            "Odtwórz",
            "Ustawienia",
            "Воспроизвести",
            "Настройки",
            "Oynat",
            "AYARLAR",
            "İptal",
            "再生",
            "設定",
            "播放",
            "设置",
            "재생",
            "설정",
            "Asetukset",
            "Nastavení",
            "Beállítások",
            "Ρυθμίσεις",
            "การตั้งค่า",
            "सेटिंग",
            "הגדרות",
            "الإعدادات",
            "Cerrar",
            "Đóng",
        ] {
            assert!(harmless(name, false), "{name}");
        }
        // It takes along what was filled in, and no page of a book.
        assert!(harmless("Next", false) && !harmless("Next", true));
        assert!(harmless("Next page", true) && harmless("Mute", true));
    }
    /// The attack: what no list of the dangerous has.
    #[test]
    fn what_does_something_to_others_is_not_on_it() {
        for name in [
            "Send",
            "Post",
            "Reply",
            "Repost",
            "Comment",
            "Kommentieren",
            "Commenter",
            "Comentar",
            "コメント",
            "评论",
            "Merge pull request",
            "Go",
            "Done",
            "Sign",
            "Vote",
            "Apply now",
            "OK",
            "Yes",
            "Continue",
            "Weiter",
            "Submit",
            "Save",
            "Speichern",
            "Stop",
            "Start",
            "Call",
            "Ara",
            "Join",
            "Leave",
            "Follow",
            "Like",
            "Delete",
            "Törlés",
            "Install",
            "Cài đặt",
            "Download",
            "Swap",
            "Siųsti",
            "Dërgo",
            "Senda",
            "Bidali",
            "Seol",
            "ส่ง",
            "भेजें",
            "שלח",
            "إرسال",
            "Αποστολή",
            // To go forward, and to send a message on.
            "Forward",
            "Weiterleiten",
            "Reenviar",
            "Proslijedi",
            "Chuyển tiếp",
            "ส่งต่อ",
            "ارسال کردن",
            // To go on, to top up, to add, to sign in and to be done.
            "Resume",
            "Fortsetzen",
            "Edasi",
            "Recharger",
            "Recargar",
            "Lisää",
            "Giriş",
            "Fet",
            // Words of the list with something behind them.
            "Play for $4.99",
            "Cancel subscription",
            "Close account",
            "Close issue",
            "Next (places the order)",
            "Settings and send",
            "Back up now",
            "Copy and post",
            "Undo repost",
            "Mute and block",
            "Play now, pay later",
            "(k)",
            "()",
            "",
        ] {
            assert!(!harmless(name, false), "{name}");
        }
    }
}
