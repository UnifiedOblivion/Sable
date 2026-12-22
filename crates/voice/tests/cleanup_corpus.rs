//! What the local cleanup does to realistic takes, against what a careful
//! person would have typed.
//!
//! `cleanup_corpus.json` holds the takes the rules were built on.
//! `cleanup_unseen.json` holds takes written after them, which no rule was
//! changed to fit. A miss leaves a speech habit in the text. A false deletion
//! takes out something that was meant, and none is allowed.
use platform_win::preferences::{CleanupStrength, CleanupStyle, Preferences};
use serde_json::Value;
use voice::{cleanup, context::ScreenContext};

const SEEN: &str = include_str!("cleanup_corpus.json");
const UNSEEN: &str = include_str!("cleanup_unseen.json");
const FRESH: &str = include_str!("cleanup_fresh.json");
const ANSWERS: &str = include_str!("cleanup_answers.json");

fn takes(json: &str) -> Vec<Value> {
    serde_json::from_str::<Vec<Value>>(json).expect("the corpus is valid JSON")
}

fn text<'a>(take: &'a Value, key: &str) -> Option<&'a str> {
    take[key].as_str()
}

fn clean(said: &str, strength: CleanupStrength) -> String {
    let prefs = Preferences {
        cleanup_strength: strength,
        ..Default::default()
    };
    cleanup::dictation(said, CleanupStyle::Clean, &ScreenContext::default(), &prefs)
}

fn words(s: &str) -> Vec<String> {
    s.split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .filter(|w| !w.is_empty())
        .collect()
}

/// Words the careful text has and the cleanup lost.
fn lost(want: &str, got: &str) -> Vec<String> {
    let mut left = words(got);
    // The numbers that open list items were never said.
    let said: Vec<_> = want
        .lines()
        .map(|l| {
            l.split_once(". ")
                .filter(|(n, _)| n.parse::<u8>().is_ok())
                .map_or(l, |x| x.1)
        })
        .collect();
    words(&said.join(" "))
        .into_iter()
        .filter(|w| match left.iter().position(|x| x == w) {
            Some(i) => {
                left.swap_remove(i);
                false
            }
            None => true,
        })
        .collect()
}

/// Exact matches, takes, and each false deletion.
fn score(json: &str, strength: CleanupStrength, key: &str) -> (usize, usize, Vec<String>) {
    let all = takes(json);
    let mut exact = 0;
    let mut harm = Vec::new();
    for take in &all {
        let said = text(take, "said").unwrap();
        let want = text(take, key).or(text(take, "want")).unwrap_or(said);
        let got = clean(said, strength);
        if got == want {
            exact += 1;
            continue;
        }
        println!(
            "[{}]\n  said {said}\n  want {want}\n  got  {got}",
            take["kind"]
        );
        let lost = lost(want, &got);
        if !lost.is_empty() {
            harm.push(format!("{said} lost {lost:?}"));
        }
    }
    println!("{strength:?}: {exact} of {} exact", all.len());
    (exact, all.len(), harm)
}

#[test]
fn balanced_writes_what_a_careful_person_would_have_typed() {
    let (exact, all, harm) = score(SEEN, CleanupStrength::Balanced, "balanced");
    assert!(all >= 80);
    assert!(harm.is_empty(), "false deletions: {harm:#?}");
    assert!(exact * 100 >= all * 95, "{exact} of {all}");
}

#[test]
fn takes_no_rule_was_written_for_keep_what_was_meant() {
    let (exact, all, harm) = score(UNSEEN, CleanupStrength::Balanced, "balanced");
    assert!(harm.is_empty(), "false deletions: {harm:#?}");
    assert!(exact * 100 >= all * 80, "{exact} of {all}");
}

#[test]
fn a_second_set_of_new_takes_keeps_what_was_meant() {
    let (exact, all, harm) = score(FRESH, CleanupStrength::Balanced, "balanced");
    assert!(harm.is_empty(), "false deletions: {harm:#?}");
    assert!(exact * 100 >= all * 80, "{exact} of {all}");
}

/// Written prose has no speech habits to take out, so every sentence the
/// rules shorten is a false deletion. Point `SABLE_PROSE` at any plain text
/// to list them: a book of dialogue finds more than a manual does.
#[test]
#[ignore]
fn prose_comes_back_whole() {
    let path = std::env::var("SABLE_PROSE").expect("SABLE_PROSE names a text file");
    let strength = match std::env::var("SABLE_STRENGTH").as_deref() {
        Ok("thorough") => CleanupStrength::Thorough,
        _ => CleanupStrength::Balanced,
    };
    let book = std::fs::read_to_string(path).unwrap().replace('\r', "");
    let (mut all, mut cut) = (0, 0);
    for paragraph in book.split("\n\n") {
        let said = paragraph.split_whitespace().collect::<Vec<_>>().join(" ");
        if !(4..=120).contains(&said.split(' ').count()) || said.contains(['_', '[', '*']) {
            continue;
        }
        all += 1;
        let got = clean(&said, strength);
        let lost = lost(&said, &got);
        if !lost.is_empty() {
            cut += 1;
            println!("lost {lost:?}\n  {said}\n  {got}");
        } else if got != said {
            println!("changed\n  {said}\n  {got}");
        }
    }
    println!("{cut} of {all} paragraphs lost a word");
}

/// Two finished sentences that open alike, an apology, and a further point
/// are not a false start, a correction and a second try. Taking one of them
/// out would lose or turn around what was said.
#[test]
fn what_was_finished_is_never_taken_back() {
    let whole = [
        // Finished before the next one opened alike.
        "I'll do what I can. I'll call you tomorrow.",
        "I'll do what I can, I'll call you tomorrow.",
        "It is what it is. It is too late to change it.",
        "I think we can. I think we should start.",
        "I know they are. I know it for sure.",
        "I had to, I had no choice.",
        "That's all I need, that's all I want from you.",
        "It's the one I want, it's the one I need for work.",
        "What do you need, what do you want for dinner?",
        "I like the book, I like the film too.",
        "I got an A, I got a B in maths.",
        "It was anything but. It was a disaster.",
        "I have a lot to give, I have a lot of love.",
        "I can write, I can build, I can do anything you need.",
        "He's the man I work with, he's the man I told you about.",
        // The first ends on the words the second opens with.
        "Stay where you are. You are welcome to wait.",
        "You should do what you can. You can ask Sam for help.",
        "Do what you can, you can always ask Sam.",
        "That's how it is. It is fine.",
        "I know what we need, we need more chairs.",
        "I gave it to you. To you it means nothing.",
        "So you don't, don't you?",
        "It was, was it?",
        "Ask her what she wants to do, she wants to do something fun.",
        "Tell me what it is. It is important.",
        "I told him I will. I will do it tonight.",
        "I'd like to. I'd like that very much.",
        // An apology, or one more.
        "I can't do Monday, sorry. Thursday instead?",
        "I can't do Monday, sorry, Tuesday.",
        "I'll take Monday, sorry, Tuesday too.",
        "We should invite Pat. Actually, we should invite Kim too.",
        "We should call Pat. Actually, we should call Kim first.",
        "We need milk. Actually, we need to talk.",
        // "Um" and "er" are words in these.
        "Eu quero um café.",
        "Er kommt morgen um acht Uhr.",
        "Ich komme um acht.",
        "Um acht Uhr.",
        "Hoje tem um jogo.",
        "Is er nog koffie voor ons?",
    ];
    let mut wrong = Vec::new();
    for said in whole {
        for strength in [CleanupStrength::Balanced, CleanupStrength::Thorough] {
            let got = clean(said, strength);
            if got != said {
                wrong.push(format!("{strength:?}\n  said {said}\n  got  {got}"));
            }
        }
    }
    let prefs = Preferences::default();
    let code =
        |said| cleanup::dictation(said, CleanupStyle::Code, &ScreenContext::default(), &prefs);
    assert!(code("Eu quero um café").contains("um"));
    assert!(!code("um rename the file").contains("um"));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Light takes out sounds and stutters and leaves every other word.
#[test]
fn light_leaves_corrections_restarts_and_asides() {
    for (said, want) in [
        ("Um, I I think we should, uh, go.", "I think we should go."),
        (
            "Let's meet on Tuesday, no wait, Wednesday.",
            "Let's meet on Tuesday, no wait, Wednesday.",
        ),
        (
            "Can you send, can you forward the lease?",
            "Can you send, can you forward the lease?",
        ),
        (
            "We should, you know, call them.",
            "We should, you know, call them.",
        ),
        (
            "I need it by. Friday morning.",
            "I need it by. Friday morning.",
        ),
        (
            "can you water the plants while I'm away",
            "Can you water the plants while I'm away?",
        ),
    ] {
        assert_eq!(clean(said, CleanupStrength::Light), want);
    }
    // Whatever the take, Light loses no more words than Balanced does.
    for set in [SEEN, UNSEEN, FRESH] {
        for take in takes(set) {
            let said = text(&take, "said").unwrap();
            let light = words(&clean(said, CleanupStrength::Light)).len();
            let balanced = words(&clean(said, CleanupStrength::Balanced)).len();
            let laid = clean(said, CleanupStrength::Balanced).contains("\n1. ");
            assert!(laid || light >= balanced, "{said}");
        }
    }
}

/// The take Settings works through beside the strength: `ui/src/Cleanup.svelte`
/// shows these words, so they have to be the ones Sable would write.
#[test]
fn the_example_in_settings_is_what_cleanup_writes() {
    let page = include_str!("../../../ui/src/Cleanup.svelte");
    let said = "Um, send it Tuesday, no wait, Wednesday. We, we need the samples. We need the print samples first.";
    for &strength in CleanupStrength::ALL {
        let wrote = clean(said, strength);
        assert!(
            page.contains(&format!("{strength:?}: '{wrote}'")),
            "{strength:?}: {wrote}"
        );
    }
}

#[test]
fn thorough_joins_a_point_made_twice_in_a_row() {
    for set in [SEEN, UNSEEN, FRESH] {
        let (_, _, harm) = score(set, CleanupStrength::Thorough, "thorough");
        assert!(harm.is_empty(), "false deletions: {harm:#?}");
    }
    for take in takes(SEEN) {
        if let Some(want) = text(&take, "thorough") {
            let said = text(&take, "said").unwrap();
            assert_eq!(clean(said, CleanupStrength::Thorough), want);
        }
    }
}

/// A model's answer is used whole, without its faulty sentences, or not at
/// all, and the text that is used never lost a condition, a number, a
/// negation or a question.
#[test]
fn answers_are_used_only_where_they_say_what_was_said() {
    let mut wrong = Vec::new();
    for case in takes(ANSWERS) {
        let strength = match text(&case, "strength") {
            Some("Thorough") => CleanupStrength::Thorough,
            _ => CleanupStrength::Balanced,
        };
        let said = clean(text(&case, "said").unwrap(), CleanupStrength::Balanced);
        let answer = text(&case, "answer").unwrap();
        let got = cleanup::accepted(&said, answer, strength);
        let want = match text(&case, "use").unwrap() {
            "none" => None,
            _ => Some(text(&case, "want").unwrap_or(answer)),
        };
        if got.as_deref() != want {
            wrong.push(format!(
                "{}\n  said {said}\n  answer {answer}\n  got {got:?}",
                case["why"]
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
