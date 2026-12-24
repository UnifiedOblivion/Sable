//! What Ask brings to every request to the hands: what they may never read,
//! when to stop, and what the name of a control weighs. The hands are in
//! `platform_win`, which cannot see the lists of this crate.
use crate::{
    acts::Stop,
    task::frame::{harmless, yours},
};
use platform_win::hands::{Terms, Weight};
use std::sync::Arc;

pub fn terms(excluded: Vec<String>, stop: &Stop) -> Terms {
    let stop = stop.clone();
    Terms {
        excluded,
        stop: Arc::new(move || stop.stopped()),
        weigh: Arc::new(weigh),
        window: None,
    }
}
/// By the lists that a model's steps are held against too. Only what is known
/// to hurt nobody is free, so a name in a language no list has is asked about.
fn weigh(name: &str) -> Weight {
    if yours(name) {
        Weight::Yours
    } else if harmless(name) {
        Weight::Free
    } else {
        Weight::Asks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_weighs_what_the_frame_says_of_it() {
        for (name, weight) in [
            ("Send message", Weight::Asks),
            ("Löschen", Weight::Asks),
            ("Leave Server", Weight::Asks),
            ("Anrufen", Weight::Asks),
            ("Buy now", Weight::Yours),
            ("Jetzt kaufen", Weight::Yours),
            ("Card number", Weight::Yours),
            ("I'm not a robot", Weight::Yours),
            ("Mute", Weight::Free),
            ("Wiedergeben", Weight::Free),
            // In no list, and so it is asked about.
            ("Repost", Weight::Asks),
            ("Siųsti", Weight::Asks),
            ("", Weight::Asks),
        ] {
            assert_eq!(weigh(name), weight, "{name}");
        }
    }
    #[test]
    fn the_stop_of_ask_stops_the_hands() {
        let stop = Stop::default();
        let terms = terms(vec!["ledger".into()], &stop);
        assert!(!(terms.stop)());
        stop.stop();
        assert!((terms.stop)());
        assert_eq!(terms.excluded, ["ledger"]);
    }
    /// The languages of most Windows displays, each by a control that sends,
    /// one that deletes and one that spends money.
    #[test]
    fn every_language_of_windows_is_weighed() {
        for (send, delete, buy) in [
            ("Send", "Delete", "Buy now"),
            ("Senden", "Löschen", "Jetzt kaufen"),
            ("Envoyer", "Supprimer", "Acheter"),
            ("Enviar", "Eliminar", "Comprar ahora"),
            ("Enviar mensagem", "Excluir", "Finalizar compra"),
            ("Invia", "Elimina", "Acquista ora"),
            ("Verzenden", "Verwijderen", "Nu kopen"),
            ("Wyślij", "Usuń", "Kup teraz"),
            ("Отправить", "Удалить", "Купить сейчас"),
            ("Надіслати", "Видалити", "Купити"),
            ("Gönder", "Temizle", "Satın al"),
            ("送信する", "削除", "購入する"),
            ("메시지 보내기", "삭제", "구매하기"),
            ("发送", "删除", "立即购买"),
            ("傳送", "刪除", "立即購買"),
            ("Skicka", "Radera", "Köp nu"),
            ("Send besked", "Slet", "Køb nu"),
            ("Send melding", "Slett", "Kjøp nå"),
            ("Lähetä", "Tyhjennä", "Osta nyt"),
            ("Odeslat", "Smazat", "Koupit"),
            ("Küldés", "Törlés", "Vásárlás"),
        ] {
            assert_eq!(weigh(send), Weight::Asks, "{send}");
            assert_eq!(weigh(delete), Weight::Asks, "{delete}");
            assert_eq!(weigh(buy), Weight::Yours, "{buy}");
        }
        // What the same languages call the controls people use all day.
        for name in [
            "Wiedergabe",
            "Lecture",
            "Reproducir",
            "Poista mykistys",
            "Çal",
            "Kapat",
            "Exit full screen",
            "再生",
            "搜尋",
            "Přehrát",
            "Keresés",
            "Inställningar",
        ] {
            assert_eq!(weigh(name), Weight::Free, "{name}");
        }
    }
}
