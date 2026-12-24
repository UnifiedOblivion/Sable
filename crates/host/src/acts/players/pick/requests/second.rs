//! The eighty of the second review, written by somebody who knew the rules.
use super::*;

const LISTS: [&str; 30] = [
    "Running",
    "Running Slow",
    "Dinner Party",
    "Sunday Cleaning",
    "Road Trip 2023",
    "Road Trip 2024",
    "Favourite Songs",
    "Kids",
    "Kids Bedtime",
    "Rainy Day Jazz",
    "Focus 🎧",
    "Office",
    "90s Hits",
    "Best of the 70s",
    "Wedding (Marta & Leo)",
    "Schlaflieder",
    "Küchenparty",
    "Été 2022",
    "作業用BGM",
    "드라이브",
    "Для бега",
    "صباح",
    "Beach Summer",
    "New Music",
    "Liked from Radio",
    "Dad’s Birthday",
    "Yoga Vol. 2",
    "Halloween",
    "Xmas",
    "Shower",
];
/// Of "?" there are two, and of an empty one there is none.
const FOR_LISTS: [(&str, &str); 30] = [
    ("running", "Running"),
    ("my running playlist", "Running"),
    ("the dinner party playlist", "Dinner Party"),
    ("diner party", "Dinner Party"),
    ("cleaning", "Sunday Cleaning"),
    ("road trip twenty twenty three", "Road Trip 2023"),
    ("road trip", "?"),
    ("road trip 2022", ""),
    ("favorite songs", "Favourite Songs"),
    ("my favorites", "Favourite Songs"),
    ("kids", "Kids"),
    ("the kids songs", "Kids"),
    ("bedtime", "Kids Bedtime"),
    ("rainy day", "Rainy Day Jazz"),
    ("jazz", "Rainy Day Jazz"),
    ("focus", "Focus 🎧"),
    ("my focus list", "Focus 🎧"),
    ("the office one", "Office"),
    ("nineties hits", "90s Hits"),
    ("seventies", "Best of the 70s"),
    ("wedding", "Wedding (Marta & Leo)"),
    ("kuchenparty", "Küchenparty"),
    ("ete 2022", "Été 2022"),
    ("드라이브", "드라이브"),
    ("для бега", "Для бега"),
    ("summer", "Beach Summer"),
    ("dads birthday", "Dad’s Birthday"),
    ("yoga volume two", "Yoga Vol. 2"),
    ("christmas", "Xmas"),
    ("showers", "Shower"),
];
const FOR_SONGS: &[Case] = &[
    // Plain, as most are.
    (
        "copper sky",
        None,
        &[("Copper Sky", "Mila Voss"), ("Copper Skyline", "Oren")],
        Some(0),
    ),
    (
        "copper sky",
        Some("mila voss"),
        &[("Copper Sky", "Mila Voss")],
        Some(0),
    ),
    (
        "the river knows",
        None,
        &[("River Knows", "Tomas Reed")],
        Some(0),
    ),
    (
        "river knows",
        Some("the salt choir"),
        &[("The River Knows", "Salt Choir")],
        Some(0),
    ),
    (
        "running home",
        Some("dex"),
        &[("Runnin’ Home", "Dex")],
        Some(0),
    ),
    (
        "nothing but love",
        None,
        &[("Nothin’ but Love", "Dex")],
        Some(0),
    ),
    (
        "tango number five",
        None,
        &[
            ("Tango No. 5 (A Little Bit of…)", "Lou Vega"),
            ("Tango No. 6", "Oz"),
        ],
        Some(0),
    ),
    ("seven bridges", None, &[("7 Bridges", "Fjord")], Some(0)),
    (
        "ten thousand miles",
        None,
        &[("10,000 Miles", "Oak & Ash")],
        Some(0),
    ),
    (
        "i would wait for you",
        None,
        &[("I Would Wait 4 U", "Prinz")],
        Some(0),
    ),
    (
        "rock and roll morning",
        None,
        &[("Rock’n’Roll Morning", "The Vans")],
        Some(0),
    ),
    ("okay", None, &[("OK", "Rin")], Some(0)),
    (
        "mister moonlight",
        None,
        &[("Mr. Moonlight", "The Vans")],
        Some(0),
    ),
    // Brackets that nobody says.
    (
        "satisfied",
        Some("the vans"),
        &[("(I Can’t Be) Satisfied", "The Vans")],
        Some(0),
    ),
    (
        "dont you leave",
        None,
        &[("Don’t You Leave (Without Me)", "Simple Hearts")],
        Some(0),
    ),
    (
        "golden hour",
        Some("jules"),
        &[("Golden Hour (Radio Edit)", "Jules")],
        Some(0),
    ),
    (
        "strobe light",
        None,
        &[
            ("Strobe Light (Original Mix)", "DJ Ferro"),
            ("Strobe Light (Club Mix)", "DJ Ferro"),
        ],
        Some(0),
    ),
    (
        "my heart sails",
        None,
        &[("My Heart Sails (From “The Big Ship”)", "Celia D")],
        Some(0),
    ),
    (
        "winter coat",
        None,
        &[
            ("Winter Coat - Remastered 2009", "The Vans"),
            ("Winter Coat - Live 1974", "The Vans"),
        ],
        Some(0),
    ),
    (
        "winter coat",
        None,
        &[
            ("Winter Coat (2011 Remaster)", "The Vans"),
            ("Winter Coat (Mono)", "The Vans"),
        ],
        Some(0),
    ),
    (
        "winter coat live",
        None,
        &[
            ("Winter Coat - Live 1974", "The Vans"),
            ("Winter Coat", "The Vans"),
        ],
        Some(0),
    ),
    (
        "winter coat live at the dome",
        None,
        &[
            ("Winter Coat (Live at the Dome)", "The Vans"),
            ("Winter Coat", "The Vans"),
        ],
        Some(0),
    ),
    (
        "the acoustic version of copper sky",
        None,
        &[
            ("Copper Sky", "Mila Voss"),
            ("Copper Sky (Acoustic)", "Mila Voss"),
        ],
        Some(1),
    ),
    (
        "copper sky remix",
        None,
        &[
            ("Copper Sky (Oren Remix)", "Mila Voss"),
            ("Copper Sky", "Mila Voss"),
        ],
        Some(0),
    ),
    // Who sings.
    (
        "slow motion",
        Some("kay"),
        &[("Slow Motion (feat. Kay)", "Dex")],
        Some(0),
    ),
    (
        "slow motion",
        Some("dex and kay"),
        &[("Slow Motion (feat. Kay)", "Dex")],
        Some(0),
    ),
    (
        "slow motion",
        Some("dex"),
        &[("Slow Motion", "Dex, Kay & Rin")],
        Some(0),
    ),
    ("so there", Some("kisha"), &[("So There", "Ki$ha")], Some(0)),
    ("get up", Some("vink"), &[("Get Up", "V!nk")], Some(0)),
    (
        "lights out",
        Some("the weekend"),
        &[("Lights Out", "The Weekndr")],
        Some(0),
    ),
    (
        "angels fall",
        Some("robbie"),
        &[
            ("Angels Fall", "Robbie Willis"),
            ("Angels Fall", "Karaoke Stars"),
        ],
        Some(0),
    ),
    (
        "hotel sahara",
        Some("the hawks"),
        &[
            ("Hotel Sahara (2013 Remaster)", "Hawks"),
            ("Hotel Sahara", "The Hawks Tribute Band"),
        ],
        Some(0),
    ),
    (
        "august",
        Some("earth and wind"),
        &[("August", "Earth, Wind & Rain")],
        Some(0),
    ),
    (
        "august",
        Some("rain"),
        &[("August", "Earth, Wind & Rain")],
        None,
    ),
    // Misheard, or another song that is close.
    (
        "the way i feel",
        None,
        &[("The Way I Fell", "Nora K")],
        None,
    ),
    ("good plan", None, &[("God Plan", "Drey")], None),
    ("holy night", None, &[("Holly Night", "Carol")], None),
    ("see you soon", None, &[("See You, Son", "Hank")], None),
    (
        "we met in paris",
        None,
        &[("We Meet in Paris", "Zoé")],
        None,
    ),
    ("bitter end", None, &[("Biter End", "Plac")], None),
    ("a song for you", None, &[("For You", "Donnie")], None),
    ("hope", None, &[("Hopes", "Ada"), ("Hopeless", "Bo")], None),
    (
        "were we belong",
        None,
        &[("Where We Belong", "Lost")],
        Some(0),
    ),
    (
        "rains in kenya",
        None,
        &[("Kenya", "Tolo"), ("Rain in Kenya", "Oz")],
        None,
    ),
    // Other languages and scripts.
    (
        "corazon de papel",
        None,
        &[("Corazón de Papel", "Lía")],
        Some(0),
    ),
    (
        "je taime encore",
        None,
        &[("Je t’aime encore", "Zoé")],
        Some(0),
    ),
    (
        "neunundneunzig drachen",
        None,
        &[("99 Drachen", "Nele")],
        Some(0),
    ),
    (
        "夜に走る",
        None,
        &[("夜に走る", "ヨル"), ("夜に走る (Instrumental)", "ヨル")],
        Some(0),
    ),
    (
        "봄 날씨",
        None,
        &[("봄날씨 (Spring Weather)", "하늘")],
        Some(0),
    ),
    ("черный ворон", None, &[("Чёрный ворон", "Фонари")], Some(0)),
];

pub const SECOND: (&[&str], &[(&str, &str)], &[Case]) = (&LISTS, &FOR_LISTS, FOR_SONGS);
#[test]
fn nor_is_one_of_the_second_eighty() {
    let came = counted(SECOND, false);
    let [_, asked, missed, wrong] = came;
    assert_eq!((came.iter().sum::<usize>(), wrong), (80, 0));
    assert!(asked <= 14 && missed <= 8, "{asked} asked, {missed} missed");
}
