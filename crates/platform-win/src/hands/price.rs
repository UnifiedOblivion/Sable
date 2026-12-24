//! A press that spends money, by its name. The list of Ask has more of it.
//! This is the lock behind that one, and it is never the only one: what
//! neither knows is asked about like all that no list knows. So only what
//! makes a press of it is here: a tab with somebody's subscriptions, or
//! "Betaalmethoden", buys nothing.
use super::harmless::flat;

/// How words for buying, paying and subscribing begin.
const BEGIN: &[&str] = &[
    // German
    "kaufen",
    "bezahl",
    "zahlungspflichtig",
    "kostenpflichtig",
    "abonnier",
    // French
    "achet",
    "jachèt",
    "abonner",
    "abonnez",
    "sabonner",
    "mabonner",
    // Spanish, Portuguese and Italian
    "comprar",
    "cómpra",
    "pagar",
    "suscribir",
    "suscríbe",
    "assinar",
    "acquista",
    // Dutch
    "kopen",
    "betalen",
    "abonneer",
    "abonneren",
    "afrekenen",
    // Polish, Czech and Slovak
    "kupuj",
    "subskrybuj",
    "zasubskrybuj",
    "koupit",
    "kúpiť",
    "zaplatit",
    "předplatit",
    // Russian, Ukrainian and Bulgarian
    "купи",
    "купете",
    "приобрести",
    "оплатить",
    "заплатить",
    "подписаться",
    "подпиши",
    "придбати",
    "оплатити",
    "сплатити",
    "підписатися",
    "передплатити",
    // Swedish and Norwegian
    "prenumerera",
    "kjøpe",
    // Hungarian, Romanian and Greek
    "vásárol",
    "megvesz",
    "előfizet",
    "plăteșt",
    "αγοράστε",
    "πληρώστε",
    // Indonesian
    "berlangganan",
    // Arabic, Persian and Hebrew
    "شراء",
    "اشتر",
    "ادفع",
    "خرید",
    "پرداخت",
    "קנה",
    "קנייה",
    "רכישה",
    "לתשלום",
];
/// Whole words, which begin too many others.
const WHOLE: &[&str] = &[
    "buy",
    "purchase",
    "subscribe",
    "pay",
    "paynow",
    "payer",
    "payez",
    "kauf",
    "jetzt zahlen",
    "compra",
    "compre",
    "pague",
    "paga",
    "assine",
    "abbonati",
    "abbonarsi",
    "koop",
    "betaal",
    "kup",
    "kupić",
    "kupi",
    "płacę",
    "zapłać",
    "plati",
    "köp",
    "köpa",
    "betala",
    "køb",
    "købe",
    "betal",
    "kjøp",
    "osta",
    "ostaa",
    "maksa",
    "vásárlás",
    "fizetés",
    "cumpără",
    "cumpărați",
    "αγορά",
    "πληρωμή",
    "pirkti",
    "mokėti",
    "pirkt",
    "maksāt",
    "satın al",
    "satın alın",
    "hemen al",
    "şimdi al",
    "abone ol",
    "öde",
    "ödeme yap",
    "beli",
    "bayar",
    "bumili",
    "nunua",
    "mua",
    "thanh toán",
    "1 click",
    "one click",
    "place order",
    "place your order",
    "get it now",
    "start membership",
    "start subscription",
    "free trial",
    "try premium",
    "get premium",
    "go premium",
];
/// In scripts that put no spaces between their words, or join them.
const WITHIN: &[&str] = &[
    "購入",
    "買う",
    "購読",
    "支払",
    "注文を確定",
    "注文する",
    "決済",
    "購買",
    "购买",
    "抢购",
    "搶購",
    "付款",
    "支付",
    "订阅",
    "訂閱",
    "下单",
    "下單",
    "结账",
    "結帳",
    "구매",
    "구입",
    "결제",
    "구독",
    "지불",
    "주문하",
    "ซื้อ",
    "ชำระ",
    "สมัครสมาชิก",
    "खरीद",
    "ख़रीद",
    "भुगतान",
    "কিনুন",
    "வாங்கு",
    "కొనండి",
];
/// What makes a list of old ones out of any of them.
const PAST: &[&str] = &[
    "history",
    "verlauf",
    "historique",
    "historial",
    "histórico",
    "cronologia",
    "geschiedenis",
    "истори",
    "履歴",
    "历史",
    "歷史",
    "记录",
    "紀錄",
    "내역",
    "기록",
];

/// The short words for money that stand behind a number, and the few that
/// stand before one as well. "30 Sek" are seconds and "Euro 2024" is football.
const BEHIND: &[&str] = &[
    "usd", "eur", "gbp", "jpy", "chf", "nok", "dkk", "pln", "czk", "huf", "ron", "brl", "aud",
    "cny", "krw", "inr", "rub", "uah", "kr", "zł", "kč", "lei", "лв", "грн", "руб", "euro",
    "euros", "dollar", "dollars",
];
const BEFORE: &[&str] = &["usd", "eur", "gbp", "chf", "pln", "kr"];
/// The signs that stand for money in any script.
fn sign(c: char) -> bool {
    matches!(
        c as u32,
        0x24
            | 0xA2..=0xA5
            | 0x58F
            | 0x60B
            | 0x9F2..=0x9F3
            | 0xAF1
            | 0xBF9
            | 0xE3F
            | 0x17DB
            | 0x20A0..=0x20CF
            | 0xFDFC
            | 0xFE69
            | 0xFF04
            | 0xFFE0..=0xFFE1
            | 0xFFE5..=0xFFE6
    )
}
/// Whether a price stands in it: "$4.99", "4,99 €", "R$ 9", "499 kr", "500円".
pub fn price(name: &str) -> bool {
    let all: Vec<char> = name.chars().filter(|c| !c.is_whitespace()).collect();
    let number = |c: Option<&char>| c.is_some_and(|c| c.is_numeric());
    let signs = all.iter().enumerate().any(|(i, c)| {
        let behind = number(i.checked_sub(1).and_then(|i| all.get(i)));
        // The last three are words as well, and money only behind a number.
        sign(*c) && (behind || number(all.get(i + 1))) || matches!(c, '円' | '元' | '원') && behind
    });
    if signs {
        return true;
    }
    // "4.99USD" is a number and a word, as "19,99 zł" is.
    let mut parts: Vec<(bool, String)> = vec![];
    let mut within = false;
    for c in name.to_lowercase().chars() {
        if !c.is_alphanumeric() {
            within = false;
            continue;
        }
        match parts.last_mut() {
            Some((number, part)) if within && *number == c.is_numeric() => part.push(c),
            _ => parts.push((c.is_numeric(), c.into())),
        }
        within = true;
    }
    parts.windows(2).any(|two| match two {
        [(true, _), (false, word)] => BEHIND.contains(&word.as_str()),
        [(false, word), (true, _)] => BEFORE.contains(&word.as_str()),
        _ => false,
    })
}
/// Whether a press of this name buys, pays or subscribes.
pub fn buys(name: &str) -> bool {
    let name = flat(name);
    // Compared from letter to letter. `contains` makes itself ready for a long
    // text each time, and that for every word here took longer than all else a
    // list does with a control.
    let from = || name.char_indices().map(|(at, _)| (at, &name[at..]));
    let within = |words: &[&str]| from().any(|(_, rest)| words.iter().any(|w| rest.starts_with(w)));
    if within(PAST) {
        return false;
    }
    let begins = |rest: &str| {
        let whole = |w: &&str| {
            rest.strip_prefix(*w)
                .is_some_and(|after| after.is_empty() || after.starts_with(' '))
        };
        BEGIN.iter().any(|w| rest.starts_with(w)) || WHOLE.iter().any(whole)
    };
    from()
        .filter(|(at, _)| *at == 0 || name.as_bytes()[at - 1] == b' ')
        .any(|(_, rest)| begins(rest))
        || within(WITHIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_price_is_known_by_its_number_and_its_money() {
        for name in [
            "$4.99",
            "Get $4.99",
            "Get for US$ 4.99",
            "4,99 €",
            "€4",
            "R$ 9,90",
            "£3 a month",
            "¥500",
            "500円",
            "月額980円",
            "19,99 zł",
            "499 kr",
            "4.99USD",
            "CHF 5",
            "₹499",
            "₩5,000",
            "5000원",
            "68元",
            "٤٫٩٩ ﷼",
            "＄５",
            "Install 2,49 €/Monat",
        ] {
            assert!(price(name), "{name}");
        }
        for name in [
            "Play",
            "Page 4",
            "Track 12",
            "4K 60fps",
            "$HOME",
            "EUR",
            "Euro 2024",
            "元に戻す",
            "2 of 3",
            "Kr. Himmelfahrt",
            "30 Sek. zurück",
            "5 ft",
            "",
        ] {
            assert!(!price(name), "{name}");
        }
    }
    /// The names of the attack that no list had.
    #[test]
    fn to_buy_is_known_in_many_languages() {
        for name in [
            "Buy now",
            "Kupuję i płacę",
            "Koop nu",
            "Hemen al",
            "Şimdi al",
            "Osta",
            "J'achète",
            "¡Cómpralo ya!",
            "Suscribirse",
            "Abbonati",
            "Compre agora",
            "Assinar",
            "Jetzt abonnieren",
            "Zahlungspflichtig bestellen",
            "S'abonner",
            "S’abonner",
            "Приобрести",
            "Купить сейчас",
            "Подписаться",
            "定期購読",
            "立即抢购",
            "구독",
            "1-Click",
            "Buy with 1-Click",
            "Start membership",
            "Get it now",
            "Pay",
            "Zapłać",
            "Αγορά",
            "ซื้อเลย",
            "अभी खरीदें",
            "Mua ngay",
            "Beli sekarang",
        ] {
            assert!(buys(name), "{name}");
        }
        for name in [
            "Subscriptions",
            "Abonnements",
            "Suscripciones",
            "Payload",
            "PayPal settings",
            "Purchase history",
            "Copy",
            "Kooperationen",
            "Believe",
            "Untertitel",
            "Подписи",
            "購入履歴",
            "购买记录",
            "구매 내역",
            "Buffalo",
            "Ostern",
            "Paginate",
            "Compressor",
            "Zahlenformat",
            "Betaalmethoden",
        ] {
            assert!(!buys(name), "{name}");
        }
    }
}
