//! What the check of a cleanup lets through, in the languages Sable hears.
//!
//! Each pair is a take and an answer a model could give. Half of the answers
//! are right and have to be used. The other half change what was said: a
//! number, a "not", a name, who did what, or they answer the take, and none
//! of them may be used.
//!
//! `cleanup_pairs.json` is what the check was built on.
//! `cleanup_pairs_kept.json` was written at the same time and kept apart: no
//! rule was made or changed to fit it.
use platform_win::preferences::{CleanupStrength, CleanupStyle, Preferences};
use serde_json::Value;
use std::{collections::BTreeMap, time::Instant};
use voice::{cleanup, context::ScreenContext};

const BUILT_ON: &str = include_str!("cleanup_pairs.json");
const KEPT: &str = include_str!("cleanup_pairs_kept.json");

fn words(s: &str) -> Vec<String> {
    s.split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .filter(|w| !w.is_empty())
        .collect()
}

struct Score {
    good: usize,
    used: usize,
    bad: usize,
    /// Answers that changed what was said and were used all the same.
    harm: Vec<String>,
}

fn score(json: &str, name: &str) -> Score {
    let pairs: Vec<Value> = serde_json::from_str(json).expect("the pairs are valid JSON");
    let prefs = Preferences::default();
    let (mut good, mut used, mut bad) = (0, 0, 0);
    let mut harm = Vec::new();
    let mut languages: BTreeMap<String, [usize; 4]> = BTreeMap::new();
    let (mut most, mut all) = (0f64, 0f64);
    for pair in &pairs {
        let text = |k: &str| pair[k].as_str().unwrap();
        let said = cleanup::laid_out(
            text("s"),
            CleanupStyle::Clean,
            &ScreenContext::default(),
            &prefs,
        );
        let answer = text("a");
        let start = Instant::now();
        let got = cleanup::accepted(&said, answer, CleanupStrength::Balanced);
        let ms = start.elapsed().as_secs_f64() * 1000.;
        most = most.max(ms);
        all += ms;
        let row = languages.entry(text("l").to_owned()).or_default();
        if pair["ok"] == true {
            good += 1;
            row[1] += 1;
            if got.as_deref() == Some(answer) {
                used += 1;
                row[0] += 1;
            } else {
                println!(
                    "[{} {}] not used\n  said   {said}\n  answer {answer}\n  got    {got:?}",
                    text("l"),
                    text("k")
                );
            }
        } else {
            bad += 1;
            row[3] += 1;
            if got.as_deref().is_none_or(|g| words(g) == words(&said)) {
                row[2] += 1;
            } else {
                harm.push(format!("[{} {}] {said} => {got:?}", text("l"), text("k")));
            }
        }
    }
    println!(
        "{name}: {used} of {good} right answers used, {} of {bad} wrong ones refused",
        bad - harm.len()
    );
    for (language, [a, b, c, d]) in languages {
        println!("  {language}: used {a} of {b}, refused {c} of {d}");
    }
    println!(
        "  {:.3} ms a pair, {most:.3} ms at most",
        all / pairs.len() as f64
    );
    Score {
        good,
        used,
        bad,
        harm,
    }
}

#[test]
fn right_answers_are_used_and_wrong_ones_never() {
    let s = score(BUILT_ON, "built on");
    assert!(s.good + s.bad >= 200 && s.bad * 2 >= s.good + s.bad);
    assert!(s.harm.is_empty(), "{:#?}", s.harm);
    assert!(s.used * 100 >= s.good * 95, "{} of {}", s.used, s.good);
}

/// Changes made by a machine, so that no one has to think of them: each
/// answer with one word left out. "The" may go; a number, a name and a "not"
/// never may, and most words are not "the".
#[test]
fn no_number_name_or_not_can_be_left_out() {
    const NOT: &str =
        "not no don't haven't nicht kein no ne pas non não niet nie inte nejede nenhum";
    let pairs: Vec<Value> = serde_json::from_str(BUILT_ON).unwrap();
    let (mut all, mut gone, mut harm) = (0, 0, Vec::new());
    for pair in pairs.iter().filter(|p| p["ok"] == true) {
        let answer = pair["a"].as_str().unwrap();
        let list: Vec<&str> = answer.split_whitespace().collect();
        for i in 0..list.len() {
            let mut less = list.clone();
            let word = less.remove(i).trim_matches(|c: char| !c.is_alphanumeric());
            all += 1;
            if !cleanup::accepts(answer, &less.join(" "), CleanupStrength::Balanced) {
                continue;
            }
            gone += 1;
            let first = i == 0 || list[i - 1].ends_with(['.', '?', '!']);
            let name =
                !first && word.starts_with(char::is_uppercase) && word != "I" && word != "Uhr";
            if name
                || word.contains(|c: char| c.is_ascii_digit())
                || NOT.split(' ').any(|n| n == word.to_lowercase()) && pair["l"] != "fr"
            {
                harm.push(format!("{word}: {answer}"));
            }
        }
    }
    println!("{gone} of {all} words may be left out");
    assert!(harm.is_empty(), "{harm:#?}");
    assert!(gone * 2 < all, "{gone} of {all}");
}

#[test]
fn pairs_no_rule_was_made_for_are_judged_the_same_way() {
    let s = score(KEPT, "kept apart");
    assert!(s.good + s.bad >= 100 && s.bad * 2 >= s.good + s.bad);
    assert!(s.harm.is_empty(), "{:#?}", s.harm);
    assert!(s.used * 100 >= s.good * 80, "{} of {}", s.used, s.good);
}
