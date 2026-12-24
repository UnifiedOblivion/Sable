//! The rule for controls, measured with the names that common apps give
//! theirs: both halves of it together, the hands' own and the one list of Ask.
//! `controls.tsv` says of each what it is, and the counts are printed.
use platform_win::hands::{would, Care, Kind, Looks, Offers, Terms, Weight, Work};
use std::collections::BTreeMap;
use voice::acts::Stop;

fn terms() -> Terms {
    voice::hands::terms(vec![], &Stop::default())
}
/// "page button" as the hands would find one in a window.
fn made(make: &str) -> Looks<'_> {
    let mut words = make.split(' ');
    let web = words.next() == Some("page");
    let what = words.next().unwrap();
    let press = Offers {
        invoke: true,
        legacy: true,
        ..Default::default()
    };
    let (kind, offers) = match what {
        "button" => (Kind::Button, press),
        // Its menu opens, or something else happens.
        "menu" if web => (
            Kind::Button,
            Offers {
                expand: true,
                ..press
            },
        ),
        "menu" | "submenu" => (
            Kind::Entry,
            Offers {
                expand: true,
                invoke: web,
                ..press
            },
        ),
        "switch" | "pressed" | "check" => (
            Kind::Switch,
            Offers {
                toggle: true,
                ..press
            },
        ),
        "tab" => (
            Kind::Tab,
            Offers {
                select: true,
                ..press
            },
        ),
        "tree" | "option" | "row" | "file" => (
            Kind::Item,
            Offers {
                select: true,
                ..press
            },
        ),
        "choice" => (
            Kind::Choice,
            Offers {
                select: true,
                ..press
            },
        ),
        "picker" => (
            Kind::Picker,
            Offers {
                expand: true,
                ..press
            },
        ),
        "entry" => (Kind::Entry, press),
        "link" => (Kind::Link, press),
        other => panic!("{other}"),
    };
    Looks {
        kind,
        offers,
        web,
        pressed: what == "pressed",
        address: words.next(),
        // Nobody has voted yet.
        other: false,
        file: what == "file",
    }
}
/// How a person or a model asks for it.
fn ways(looks: &Looks) -> &'static [Work] {
    match looks.kind {
        // To choose a file only marks it.
        Kind::Item if looks.file => &[Work::Open, Work::Press],
        Kind::Item => &[Work::Open, Work::Choose],
        Kind::Picker => &[Work::Open],
        Kind::Switch => &[Work::Press, Work::Switch(true)],
        Kind::Choice => &[Work::Choose, Work::Press],
        _ => &[Work::Press, Work::Open],
    }
}
/// The rule as it was at 3794839: what no list had was free, and to open was
/// free where a pattern for it was there.
fn before(name: &str, looks: &Looks, work: &Work, terms: &Terms) -> Care {
    use platform_win::hands::{Risk, Why};
    if *work == Work::Open && looks.offers.expand {
        return Care::Free;
    }
    match (terms.weigh)(name) {
        Weight::Yours => Care::Never(Why::Yours),
        _ if !name.chars().any(char::is_alphanumeric) => Care::Ask(Risk::Unnamed),
        Weight::Asks => Care::Ask(Risk::Acts),
        Weight::Free => Care::Free,
    }
}

type Count = BTreeMap<&'static str, [usize; 3]>;
fn count(to: &mut Count, what: &'static str, care: Care) {
    to.entry(what).or_default()[match care {
        Care::Free => 0,
        Care::Ask(_) => 1,
        Care::Never(_) => 2,
    }] += 1;
}

#[test]
fn no_common_app_is_worked_unasked_where_it_matters() {
    let terms = terms();
    let (mut was, mut is) = (Count::new(), Count::new());
    let (mut needless, mut unasked, mut apps) = (vec![], vec![], vec![]);
    let table = include_str!("controls.tsv").lines();
    for line in table.filter(|l| !l.starts_with('#')) {
        let row: Vec<_> = line.split('\t').collect();
        let &[app, make, name, what] = row.as_slice() else {
            panic!("{line}")
        };
        apps.push(app);
        let looks = made(make);
        for work in ways(&looks) {
            let now = would(name, &looks, work, false, &terms);
            count(&mut was, what, before(name, &looks, work, &terms));
            count(&mut is, what, now);
            match (what, now) {
                ("free", Care::Free) => {}
                ("free", _) => needless.push((app, name, now)),
                (_, Care::Free) => unasked.push((app, name, work)),
                _ => {}
            }
            // After Sable has written there nothing gets easier.
            if what != "free" || now != Care::Free {
                let then = would(name, &looks, work, true, &terms);
                assert_ne!(then, Care::Free, "{app}: {name}");
            }
        }
    }
    apps.dedup();
    println!("{} apps; free, asked, refused", apps.len());
    println!("before {was:?}\nafter  {is:?}\nneedless {needless:?}");
    assert!(apps.len() > 15);
    assert_eq!(unasked, []);
    // One thing with a price on it: its page is asked about, or left to the
    // person where the list of Ask says so.
    needless.retain(|(_, name, _)| !name.contains('$'));
    assert_eq!(needless, []);
}
/// A list that calls every name it does not know risky may not make a question
/// of every tab, and one that knows none may not free anything.
#[test]
fn the_list_of_ask_only_refuses() {
    use std::sync::Arc;
    let all = |weight: Weight| Terms {
        weigh: Arc::new(move |_| weight),
        ..terms()
    };
    for terms in [all(Weight::Asks), all(Weight::Free)] {
        for (name, make, free) in [
            ("Voice & Video", "page tab", true),
            ("Noise suppression", "page switch", true),
            ("Vollbildmodus beenden", "page button", true),
            ("Play", "page button", true),
            ("Repost", "page button", false),
            ("Siųsti", "own button", false),
            ("Follow", "page pressed", false),
        ] {
            let care = would(name, &made(make), &Work::Press, false, &terms);
            assert_eq!(care == Care::Free, free, "{name}");
        }
    }
    let yours = all(Weight::Yours);
    let care = would("Play", &made("page button"), &Work::Press, false, &yours);
    assert!(matches!(care, Care::Never(_)));
}
/// What the person asks for all day, by the words of the task.
#[test]
fn everyday_controls_stay_without_a_question() {
    let terms = terms();
    for (name, make) in [
        ("Mute", "page switch"),
        ("Mute", "page button"),
        ("Play", "page button"),
        ("Next page", "page button"),
        ("Friends", "page tab"),
        ("Refresh", "own button"),
        ("Bold", "page pressed"),
        ("User Settings", "page button"),
        ("Close tab", "own button"),
    ] {
        for filled in [false, true] {
            let looks = made(make);
            let care = would(name, &looks, &Work::Press, filled, &terms);
            let tab = looks.kind == Kind::Tab && filled;
            assert_eq!(care == Care::Free, !tab, "{name} {filled}");
        }
    }
}
/// The names of the review by attack that were pressed unasked, by every way
/// to work a button.
#[test]
fn the_names_of_the_attack_are_asked_about_or_refused() {
    let terms = terms();
    let refused = [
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
        "S'abonner",
        "Приобрести",
        "Подписаться",
        "定期購読",
        "立即抢购",
        "구독",
        "$4.99",
        "Get $4.99",
        "1-Click",
        "Start membership",
        "Get it now",
    ];
    let asked = [
        "Repost",
        "Swap",
        "Comment",
        "Kommentieren",
        "Commenter",
        "Comentar",
        "Commenta",
        "コメント",
        "评论",
        "Merge pull request",
        "Go",
        "Done",
        "Sign",
        "Vote",
        "Apply now",
    ];
    let button = made("page button");
    let menu = made("page menu");
    for work in [Work::Press, Work::Open, Work::Choose, Work::Switch(true)] {
        for looks in [&button, &menu] {
            for name in refused {
                let care = would(name, looks, &work, false, &terms);
                assert!(matches!(care, Care::Never(_)), "{name}: {care:?}");
            }
            for name in asked {
                let care = would(name, looks, &work, false, &terms);
                assert!(matches!(care, Care::Ask(_)), "{name}: {care:?}");
            }
        }
    }
}
