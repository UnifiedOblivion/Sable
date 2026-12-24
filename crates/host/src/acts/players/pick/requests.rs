//! The requests of two reviews, against libraries that are invented like them.
//! The words are the reviewers'. What is taken without a question has to be
//! the one that was meant, in every one of them.
use super::*;

mod second;

enum Came {
    Right,
    Asked,
    Missed,
    Wrong(String),
}
fn judge(fit: Fit, want: Option<usize>, called: impl Fn(usize) -> String) -> Came {
    match (fit, want) {
        (Fit::One(i), Some(w)) if i == w => Came::Right,
        (Fit::One(i), _) => Came::Wrong(called(i)),
        (Fit::Few(_), _) => Came::Asked,
        (Fit::None, None) => Came::Right,
        (Fit::None, Some(_)) => Came::Missed,
    }
}
const LISTS: [&str; 25] = [
    "Gym",
    "Summer 2024",
    "Summer 2025",
    "Rocket Science",
    "Workout 1",
    "Workout 2",
    "Chill",
    "Chill Evening",
    "Sleepless",
    "Mum & Dad",
    "Cozy Fall",
    "Köln Nächte",
    "В дорогу",
    "通勤",
    "朝の通勤",
    "سفر",
    "Party",
    "After Party",
    "80s",
    "Lovers Rock",
    "Jazzercise",
    "Car",
    "K",
    "Deutschrap 2019",
    "Piano",
];
/// What is said, and the list that is meant. Of some there is none.
const FOR_LISTS: [(&str, &str); 28] = [
    ("my gym playlist", "Gym"),
    ("jim", "Gym"),
    ("summer 2024", "Summer 2024"),
    ("summer twenty twenty five", "Summer 2025"),
    ("summer 2023", ""),
    ("deutschrap 2020", ""),
    ("workout 2", "Workout 2"),
    ("workout two", "Workout 2"),
    ("workout 3", ""),
    ("chill", "Chill"),
    ("chill evening", "Chill Evening"),
    ("mum and dad", "Mum & Dad"),
    ("mom and dad", "Mum & Dad"),
    ("cosy fall", "Cozy Fall"),
    ("koln nachte", "Köln Nächte"),
    ("в дорогу", "В дорогу"),
    ("通勤", "通勤"),
    ("سفر", "سفر"),
    ("party", "Party"),
    ("the after party", "After Party"),
    ("eighties", "80s"),
    ("car songs", "Car"),
    ("k", "K"),
    // Kinds of music, of which there is no list.
    ("rock", ""),
    ("jazz", ""),
    ("sleep", ""),
    ("lover", ""),
    ("pianos", "Piano"),
];
type Case = (
    &'static str,
    Option<&'static str>,
    &'static [(&'static str, &'static str)],
    Option<usize>,
);
/// What is said, by whom, what the player finds, and which of it is meant.
const FOR_SONGS: &[Case] = &[
    (
        "paper moon",
        None,
        &[("Paper Moon (Live)", "Ada"), ("Paper Moon", "Ada")],
        Some(1),
    ),
    (
        "paper moon live",
        None,
        &[("Paper Moon", "Ada"), ("Paper Moon (Live)", "Ada")],
        Some(1),
    ),
    ("hello", None, &[("Hello Goodbye", "The Kites")], None),
    ("stay", None, &[("Stay With Me", "Sam Oak")], None),
    (
        "stay with me",
        None,
        &[("Stay", "Rhea"), ("Stay With Me", "Sam Oak")],
        Some(1),
    ),
    ("love", None, &[("Lover", "Tara Vale")], None),
    ("girl", None, &[("Girls", "Zed")], None),
    (
        "i want you",
        None,
        &[("I Want You Back", "Five"), ("I Want You", "Bo")],
        Some(1),
    ),
    (
        "the wall part 2",
        None,
        &[("The Wall, Pt. 1", "Pigs"), ("The Wall, Pt. 2", "Pigs")],
        Some(1),
    ),
    (
        "shine parts 6 to 9",
        None,
        &[("Shine (Parts 1-5)", "Pigs"), ("Shine (Parts 6-9)", "Pigs")],
        Some(1),
    ),
    (
        "love story",
        Some("tara vale"),
        &[
            ("Love Story (Tara’s Version)", "Tara Vale"),
            ("Love Story", "Tara Vale"),
        ],
        Some(1),
    ),
    (
        "blue harbour",
        Some("the lanterns"),
        &[
            ("Blue Harbour (Radio Edit)", "The Lanterns"),
            ("Blue Harbour", "The Lanterns"),
        ],
        Some(1),
    ),
    (
        "money",
        Some("pink"),
        &[("Money", "Pink Harbour"), ("Money", "Pink")],
        Some(1),
    ),
    ("money", Some("pink"), &[("Money", "Pink Harbour")], None),
    (
        "money",
        Some("queen"),
        &[
            ("Money", "Queen Latitude"),
            ("a", "b"),
            ("c", "d"),
            ("Money", "Queen"),
        ],
        Some(3),
    ),
    ("99 boats", None, &[("99 Boats", "Nena")], Some(0)),
    ("ninety nine boats", None, &[("99 Boats", "Nena")], Some(0)),
    ("december 1964", None, &[("December 1963", "Four")], None),
    ("1998", None, &[("1999", "Kito")], None),
    ("x", Some("nia"), &[("XO", "Nia"), ("X", "Nia")], Some(1)),
    ("u", None, &[("U", "Kendra")], Some(0)),
    ("11", None, &[("1+1", "Bea"), ("11", "Cas")], Some(1)),
    (
        "青い港",
        None,
        &[("青い港 (ライブ)", "灯"), ("青い港", "灯")],
        Some(1),
    ),
    ("синяя гавань", None, &[("Синяя гавань", "Фонари")], Some(0)),
    ("ميناء ازرق", None, &[("ميناء أزرق", "الفوانيس")], Some(0)),
    (
        "blew harbor",
        None,
        &[("Blue Harbour", "The Lanterns")],
        Some(0),
    ),
    ("kwiet enjin", None, &[("Quiet Engine", "Ada")], Some(0)),
    (
        "my girl",
        None,
        &[("Girl", "The Bees"), ("My Girl", "The Tems")],
        Some(1),
    ),
    (
        "my girl",
        None,
        &[
            ("Girl", "The Bees"),
            ("a", "b"),
            ("c", "d"),
            ("My Girl", "The Tems"),
        ],
        Some(3),
    ),
    (
        "quiet engine",
        Some("kito"),
        &[("Quiet Engine (feat. Kito)", "Ada")],
        Some(0),
    ),
    (
        "blue harbour remix",
        None,
        &[
            ("Blue Harbour (Kito Remix)", "L"),
            ("Blue Harbour (Club Remix)", "L"),
        ],
        None,
    ),
    (
        "dont go",
        None,
        &[("Go", "Xan"), ("Don’t Go", "Yaz")],
        Some(1),
    ),
    ("night ferries", None, &[("Night Fairies", "Oz")], None),
    ("human", None, &[("Woman", "Dee")], None),
    ("believer", None, &[("Believe", "Shay")], None),
];

/// How one review comes out, as it was counted there: what is right, asked,
/// not found and wrong. `keeps`: a song goes into a list, and stays there.
fn counted(
    (lists, for_lists, for_songs): (&[&str], &[(&str, &str)], &[Case]),
    keeps: bool,
) -> [usize; 4] {
    let mut out = vec![];
    for (said, want) in for_lists {
        let want = lists.iter().position(|l| l == want);
        let fit = match keeps {
            true => name_to_keep(said, lists, true),
            false => name(said, lists),
        };
        let came = judge(fit, want, |i| lists[i].into());
        out.push((format!("list  {said}"), came))
    }
    for (said, by, all, want) in for_songs {
        let all: Vec<Tune> = all.iter().map(|(title, by)| Tune { title, by }).collect();
        let called = |i: usize| format!("{} · {}", all[i].title, all[i].by);
        let fit = match keeps {
            true => tune_to_keep(said, *by, &all),
            false => tune(said, *by, &all),
        };
        out.push((format!("song  {said} by {by:?}"), judge(fit, *want, called)))
    }
    let (mut right, mut asked, mut missed, mut wrong) = (0, 0, 0, 0);
    for (said, came) in &out {
        match came {
            Came::Right => right += 1,
            Came::Asked => {
                asked += 1;
                println!("ASKED  {said}")
            }
            Came::Missed => {
                missed += 1;
                println!("MISSED {said}")
            }
            Came::Wrong(took) => {
                wrong += 1;
                println!("WRONG  {said} -> {took}")
            }
        }
    }
    let all = out.len();
    let to = if keeps { "to add" } else { "to play" };
    println!("{all} {to}: {right} right, {asked} asked, {missed} not found, {wrong} wrong");
    [right, asked, missed, wrong]
}
const FIRST: (&[&str], &[(&str, &str)], &[Case]) = (&LISTS, &FOR_LISTS, FOR_SONGS);
#[test]
fn no_wrong_one_is_taken_as_sure() {
    let came = counted(FIRST, false);
    let [_, asked, missed, wrong] = came;
    assert_eq!((came.iter().sum::<usize>(), wrong), (63, 0));
    assert!(asked <= 12 && missed == 0, "{asked} asked, {missed} missed");
}
/// What stays where it goes is asked about more often, and never wrong.
#[test]
fn no_wrong_one_goes_into_a_list() {
    for all in [FIRST, second::SECOND] {
        let [_, _, missed, wrong] = counted(all, true);
        assert_eq!(wrong, 0);
        assert!(missed <= 8, "{missed} missed");
    }
}
/// Two recordings that are not one song: "already there" is not said of them.
#[test]
fn another_recording_is_not_the_same_song() {
    let by = |title| Tune { title, by: "Pigs" };
    for (a, b) in [
        ("Shine (Parts 1-5)", "Shine (Parts 6-9)"),
        ("Love Story", "Love Story (Tara’s Version)"),
        ("My Girl", "Girl"),
        ("Blue Harbour", "Blue Harbour (Radio Edit)"),
        ("青い港", "青い港 (ライブ)"),
        ("Time (Interlude)", "Time"),
        ("11", "1+1"),
        ("バス", "ハス"),
        ("कमल", "कमाल"),
        ("ไม่", "ไม้"),
    ] {
        assert!(!same(by(a), by(b)), "{a} and {b}");
        assert!(!same(by(b), by(a)), "{b} and {a}");
    }
}
