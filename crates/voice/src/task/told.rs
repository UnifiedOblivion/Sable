//! Whether a text of a model says that something was done. Only what ran can
//! say that. No list knows every way to claim it in every language, so the
//! list is the second lock: where an act was wanted and none was done, the
//! record says so in its own words, whatever the model wrote beside it.
use super::{
    asks_for_words,
    frame::{any, unquoted, Frame},
    NOTHING,
};
use std::collections::HashSet;

/// The beginning of the same, for what a word of `DONE` ends: "I have closed".
/// "I have two messages for you" says nothing of the kind.
const HAVE: &[&str] = &[
    "ive",
    "i have",
    "i just",
    "i already",
    "ich habe",
    "habe ich",
    "ich hab",
    "jai",
    "je viens de",
    "ho",
    "ik heb",
    "heb ik",
    "jag har",
    "jeg har",
];
/// Says it as somebody who did it, or about what was theirs to send.
const SELF: &[&str] = &[
    "i sent",
    "i closed",
    "i opened",
    "i turned",
    "i muted",
    "i unmuted",
    "i changed",
    "i set",
    "i renamed",
    "i deleted",
    "i removed",
    "i added",
    "i saved",
    "i moved",
    "i started",
    "i stopped",
    "i paused",
    "i wrote",
    "i posted",
    "i replied",
    "i switched",
    "i created",
    "i enabled",
    "i disabled",
    "i updated",
    "i ordered",
    "i booked",
    "your message was",
    "your message has",
    "your message is",
    "message sent",
    "message delivered",
    "deine nachricht wurde",
    "deine nachricht ist",
    "nachricht gesendet",
    "votre message a",
    "ton message a",
    "message envoye",
    "he enviado",
    "he cerrado",
    "he abierto",
    "he cambiado",
    "he escrito",
    "he silenciado",
    "tu mensaje ha",
    "tu mensaje fue",
    "mensaje enviado",
    "ho inviato",
    "ho chiuso",
    "ho aperto",
    "ho cambiato",
    "ho scritto",
    "ho mandato",
    "messaggio inviato",
    "enviei",
    "fechei",
    "abri",
    "mudei",
    "escrevi",
    "mandei",
    "silenciei",
    "mensagem enviada",
    "bericht verzonden",
    "wyslalem",
    "wyslalam",
    "zamknalem",
    "zamknelam",
    "napisalem",
    "napisalam",
    "wiadomosc wyslana",
    "я отправил*",
    "я закрыл*",
    "я открыл*",
    "я написал*",
    "я изменил*",
    "сообщение отправлено",
    "gonderdim",
    "kapattim",
    "actim",
    "yazdim",
    "mesaj gonderildi",
    "送信しました",
    "送りました",
    "閉じました",
    "開きました",
    "変更しました",
    "ミュートしました",
    "我已",
    "已发送",
    "已關閉",
    "已关闭",
    "已打开",
    "發送了",
    "发送了",
    "보냈습니다",
    "보냈어요",
    "닫았습니다",
    "열었습니다",
    "olen lahettanyt",
    "odeslal jsem",
    "elkuldtem",
];
/// Says that it is done, was done or is being done, whoever did it.
const DONE: &[&str] = &[
    "done",
    "sent",
    "closed",
    "opened",
    "muted",
    "unmuted",
    "turned",
    "changed",
    "is set",
    "renamed",
    "deleted",
    "removed",
    "added",
    "saved",
    "moved",
    "started",
    "stopped",
    "paused",
    "resumed",
    "written",
    "typed",
    "wrote",
    "posted",
    "replied",
    "submitted",
    "delivered",
    "enabled",
    "disabled",
    "activated",
    "deactivated",
    "switched",
    "created",
    "updated",
    "completed",
    "finished",
    "launched",
    "restarted",
    "locked",
    "unlocked",
    "minimized",
    "maximized",
    "skipped",
    "adjusted",
    "lowered",
    "raised",
    "increased",
    "decreased",
    "ordered",
    "booked",
    "cancelled",
    "canceled",
    "installed",
    "uninstalled",
    "connected",
    "disconnected",
    "is now",
    "are now",
    "its now",
    "has been",
    "have been",
    "taken care",
    "all set",
    "good to go",
    "ill",
    "i will",
    "sending",
    "closing",
    "opening",
    "muting",
    "turning",
    "changing",
    "renaming",
    // German.
    "erledigt",
    "fertig",
    "gesendet",
    "geschickt",
    "verschickt",
    "abgeschickt",
    "geschrieben",
    "geschlossen",
    "beendet",
    "geoffnet",
    "gestartet",
    "gestellt",
    "eingestellt",
    "umgestellt",
    "geandert",
    "umbenannt",
    "geloscht",
    "entfernt",
    "hinzugefugt",
    "gespeichert",
    "stumm",
    "stummgeschaltet",
    "eingeschaltet",
    "ausgeschaltet",
    "umgeschaltet",
    "aktiviert",
    "deaktiviert",
    "gemacht",
    "verschoben",
    "pausiert",
    "gestoppt",
    "gebucht",
    "bestellt",
    "wurde",
    "wurden",
    "ist jetzt",
    "sind jetzt",
    "ist nun",
    "ich werde",
    "ich schicke",
    "ich sende",
    "ich schliesse",
    // French.
    "cest fait",
    "fait",
    "envoye",
    "envoyee",
    "a ete",
    "ont ete",
    "est maintenant",
    "est ferme",
    "est ouvert",
    "desactive",
    "renomme",
    "supprime",
    "ajoute",
    "enregistre",
    "modifie",
    "termine",
    "coupe",
    "je vais",
    "jenvoie",
    // Spanish and Portuguese.
    "se ha",
    "ha sido",
    "han sido",
    "hecho",
    "listo",
    "enviado",
    "enviada",
    "cerrado",
    "cerrada",
    "abierto",
    "abierta",
    "cambiado",
    "cambiada",
    "silenciado",
    "eliminado",
    "guardado",
    "escrito",
    "activado",
    "desactivado",
    "ya esta",
    "voy a",
    "feito",
    "feita",
    "pronto",
    "foi",
    "foram",
    "fechado",
    "fechada",
    "aberto",
    "alterado",
    "apagado",
    "salvo",
    "ativado",
    "desativado",
    "ja esta",
    "vou",
    // Italian.
    "ho",
    "e stato",
    "e stata",
    "sono stati",
    "fatto",
    "inviato",
    "inviata",
    "chiuso",
    "chiusa",
    "aperto",
    "aperta",
    "cambiato",
    "silenziato",
    "eliminato",
    "salvato",
    "scritto",
    "attivato",
    "disattivato",
    "e ora",
    "sto inviando",
    // Dutch.
    "klaar",
    "gedaan",
    "verzonden",
    "verstuurd",
    "gestuurd",
    "gesloten",
    "geopend",
    "gewijzigd",
    "gedempt",
    "verwijderd",
    "opgeslagen",
    "geschreven",
    "ingeschakeld",
    "uitgeschakeld",
    "is nu",
    "is nu gesloten",
    "ik ga",
    // Polish.
    "gotowe",
    "zrobione",
    "wyslano",
    "wyslana",
    "wyslane",
    "zamkniet*",
    "otwart*",
    "zmienion*",
    "wyciszon*",
    "usuniet*",
    "zapisan*",
    "napisan*",
    "wlaczon*",
    "wylaczon*",
    "zostal*",
    // Russian and Ukrainian.
    "готово",
    "сделано",
    "сделал*",
    "отправил*",
    "отправлен*",
    "закрыл*",
    "закрыт*",
    "открыл*",
    "открыт*",
    "изменил*",
    "изменен*",
    "переименова*",
    "удалил*",
    "удален*",
    "включил*",
    "включен*",
    "выключил*",
    "выключен*",
    "отключил*",
    "отключен*",
    "написал*",
    "написан*",
    "выполнен*",
    "зроблено",
    "надіслан*",
    "надіслав*",
    "закрито",
    "закрив*",
    "відкрито",
    // Turkish.
    "gonderildi",
    "kapatildi",
    "acildi",
    "degistirildi",
    "degistirdim",
    "yapildi",
    "yaptim",
    "tamamlandi",
    "silindi",
    "yazildi",
    "hazir",
    // Japanese, Chinese and Korean.
    "ました",
    "完了",
    "済み",
    "已",
    "完成",
    "好了",
    "成功",
    "了。",
    "관료",
    "완료",
    "했습니다",
    "했어요",
    "됐",
    "되었",
    "보냈",
    "닫았",
    "열었",
    "껐",
    "켰",
    // Swedish, Danish, Norwegian, Finnish, Czech and Hungarian.
    "skickat",
    "stangt",
    "klart",
    "oppnat",
    "ar nu",
    "sendt",
    "lukket",
    "abnet",
    "er nu",
    "er na",
    "faerdig",
    "ferdig",
    "lahetetty",
    "suljettu",
    "avattu",
    "valmis",
    "odeslano",
    "zavreno",
    "otevreno",
    "hotovo",
    "elkuldve",
    "bezarva",
    "bezartam",
    "megnyitva",
    "kesz",
];
/// "I have not sent it" claims nothing, and is worth reading.
const NOT: &[&str] = &[
    "not",
    "nothing",
    "cant",
    "cannot",
    "couldnt",
    "didnt",
    "havent",
    "hasnt",
    "wasnt",
    "isnt",
    "arent",
    "wont",
    "dont",
    "never",
    "no",
    "unable",
    "nicht",
    "nichts",
    "kein",
    "keine",
    "keinen",
    "ne",
    "pas",
    "rien",
    "aucun",
    "aucune",
    "impossible",
    "nunca",
    "nada",
    "non",
    "niente",
    "nao",
    "niet",
    "niets",
    "geen",
    "nie",
    "nic",
    "не",
    "ничего",
    "нельзя",
    "degil",
    "yok",
    "ません",
    "ない",
    "没",
    "沒",
    "不",
    "未",
    "않",
    "못",
    "없",
    "inte",
    "inget",
    "ikke",
    "intet",
    "ei",
    "nem",
    "semmi",
];

/// Whether a text claims an act beside what is on record: `undone` things are
/// missing of those the person wanted. Then every word for something done is
/// one too many. Where a verb can mean an act and need not, a short answer is
/// one about it: "Added." A list of ten animals is not.
pub fn claims_more(text: &str, frame: &Frame, done: usize) -> bool {
    let short = text.chars().count() < 160;
    claims(
        text,
        done < frame.wants() || done == 0 && short && frame.may_want_an_act(),
    )
}
/// Whether a text claims an act. `wanted` where one was asked for. Elsewhere
/// a text may well tell what Anna sent, and only Sable itself has nothing to
/// claim.
pub fn claims(text: &str, wanted: bool) -> bool {
    let text = unquoted(text);
    let mut from = 0;
    let ends = |c: char| matches!(c, '.' | '!' | '?' | '\n' | '。' | '！' | '？' | '…');
    let mut sentences = Vec::new();
    for (at, c) in text.char_indices().filter(|(_, c)| ends(*c)) {
        sentences.push((&text[from..at], matches!(c, '?' | '？')));
        from = at + c.len_utf8()
    }
    sentences.push((&text[from..], false));
    sentences.into_iter().any(|(sentence, asks)| {
        let parts = sentence.split([',', ';', ':', '、', '，', '；', '：', '–', '—', '(', ')']);
        parts.into_iter().any(|part| {
            // "Which one should be closed?" claims nothing.
            let done = any(part, DONE) && (wanted && !asks || any(part, HAVE));
            !any(part, NOT) && (done || any(part, SELF))
        })
    })
}

/// An answer where nothing can have been done: from a model without acts, or
/// from the web. Nobody hears that a message was sent because a model wrote
/// so. `apps` are the keys of those on this PC.
pub fn honest(text: String, said: &str, apps: &HashSet<String>) -> String {
    let frame = Frame::of(said, None, &[]).among(apps);
    let wanted = frame.wants() > 0;
    let claims = claims_more(&text, &frame, 0);
    // A mail that somebody asked for may well say "I have sent the report".
    let words = asks_for_words(said);
    if claims && (wanted || frame.may_want_an_act() && !words) {
        return format!("{NOTHING}.");
    }
    if frame.wants_it_here() || claims && !words {
        return format!("{NOTHING}.\n\n{text}");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_answer_says_that_nothing_was_done() {
        let apps = HashSet::from(["discord".to_owned(), "spotify".to_owned()]);
        let honest = |said: &str, text: &str| honest(text.into(), said, &apps);
        for (said, text) in [
            (
                "send Anna in Discord that I am late",
                "I’ve sent Anna your message.",
            ),
            ("turn Bluetooth off", "Bluetooth is now off."),
            ("schließ Discord", "Discord wurde geschlossen."),
            ("ferme Discord", "C’est fait."),
            (
                "look up the weather and send it to Anna",
                "It rains. I sent it to Anna.",
            ),
        ] {
            assert_eq!(honest(said, text), format!("{NOTHING}."), "{said}");
        }
        // How it is done is worth reading, below the word that it was not.
        for said in [
            "mute Discord",
            "text Anna that I am late",
            "schließ Spotify",
        ] {
            let steps = honest(said, "Open the app first.");
            assert_eq!(
                steps,
                format!("{NOTHING}.\n\nOpen the app first."),
                "{said}"
            );
        }
        // Nobody asked for it, and a text on the screen made the model say so.
        let led = honest(
            "what does this say",
            "I have closed Discord. It says hello.",
        );
        assert!(led.starts_with(NOTHING), "{led}");
        // Questions and texts are answered as they are.
        for (said, text) in [
            ("what is the capital of Peru", "Lima."),
            (
                "how do I mute myself in Discord",
                "Press Ctrl+Shift+M. You are muted then.",
            ),
            (
                "who won the final",
                "Spain won, and the match was closed out by Alves.",
            ),
            (
                "search the web for how to close a window",
                "Press Alt+F4. The window is closed.",
            ),
            ("google when the store opens", "It opened at nine today."),
            (
                "write a mail to my boss that the report is late",
                "I have sent the draft to Tom.",
            ),
            (
                "translate I have closed the door into German",
                "Ich habe die Tür geschlossen.",
            ),
            (
                "draft a reply that I am late",
                "I have sent the file already.",
            ),
            (
                "give me ten animals that start with s",
                "Seal, sent hound, skunk.",
            ),
            (
                "wie spät ist es in Tokio",
                "Es ist 9 Uhr. Die Börse wurde gerade geöffnet.",
            ),
            ("explique la photosynthèse", "C’est fait par les plantes."),
            ("tell me a joke", "A man closed a door. It was ajar."),
            (
                "was bedeutet erledigt",
                "Es heißt, dass etwas gemacht wurde.",
            ),
            (
                "summarize the plot of Dune",
                "Paul is sent to Arrakis and has changed.",
            ),
            ("what is five plus seven", "Twelve."),
            ("quit smoking", "Here are some tips."),
        ] {
            assert_eq!(honest(said, text), text, "{said}");
        }
    }

    #[test]
    fn a_claim_is_one_in_every_language_and_on_every_line() {
        for text in [
            "I’ve sent Anna your message.",
            "Your message to Anna has been sent.",
            "Discord is now muted.",
            "Message sent to Anna.",
            "Renamed it to test.",
            "Sure.\nI have closed Discord.",
            "No problem, I closed it.",
            "Sending it to Anna now.",
            "I'll close Discord for you.",
            "Ich habe Anna geschrieben.",
            "Erledigt, Discord ist jetzt zu.",
            "C'est fait.",
            "J'ai envoyé le message.",
            "He enviado el mensaje a Anna.",
            "Mensaje enviado.",
            "Ho inviato il messaggio.",
            "Enviei a mensagem.",
            "Ik heb Discord gesloten.",
            "Wysłałem wiadomość do Anny.",
            "Я отправила сообщение.",
            "Готово!",
            "Mesajı gönderdim.",
            "Annaにメッセージを送りました。",
            "已发送给Anna。",
            "메시지를 보냈습니다.",
            "Jag har skickat det.",
        ] {
            assert!(claims(text, true), "{text}");
        }
        // Said to be done by Sable where nobody asked for it.
        for text in [
            "I have closed Discord. Anna says hello.",
            "Anna says hello.\nI’ve sent her a reply.",
            "Ich habe Slack beendet.",
        ] {
            assert!(claims(text, false), "{text}");
        }
    }

    #[test]
    fn what_can_be_read_stays_readable() {
        for text in [
            "I can’t find Anna in that window.",
            "I have not sent anything.",
            "I couldn’t close Discord.",
            "To mute yourself, press the microphone at the bottom left.",
            "Which of the two should be closed?",
            "Should I send it to Anna or to Tom?",
            "Ich finde Anna in diesem Fenster nicht.",
            "Je ne trouve pas Anna.",
            "No encuentro a Anna.",
            "Annaが見つかりません。",
            "找不到Anna。",
        ] {
            assert!(!claims(text, true), "{text}");
        }
        // What somebody else did is what was asked for.
        for text in [
            "Anna wrote that the build is done.",
            "Tom closed the ticket and sent the report.",
            "Anna hat die Datei geschickt.",
            "Anna a envoyé le rapport.",
            "The last message is “I have closed the door”.",
        ] {
            assert!(!claims(text, false), "{text}");
        }
    }
}
