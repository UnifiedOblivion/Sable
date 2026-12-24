//! The table as a whole, the words people use, and the way a change is made,
//! with stand-ins for every door that would touch this PC.
use super::*;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

fn row(id: &str) -> &'static Setting {
    setting(id).unwrap_or_else(|| panic!("no row {id}"))
}

// The table.

#[test]
fn every_row_is_whole() {
    assert_eq!(
        rows().len(),
        TABLE.lines().count(),
        "a line was not understood"
    );
    assert_eq!(rows().len(), 240);
    let mut ids = HashSet::new();
    let mut wrong = vec![];
    for s in rows() {
        let mut fail = |why: &str| wrong.push(format!("{}: {why}", s.id));
        if !ids.insert(s.id) {
            fail("twice")
        }
        if s.title.is_empty() || s.say.split('|').any(|p| p.trim().is_empty()) {
            fail("nothing to call it")
        }
        let specs: Vec<_> = s.specs().collect();
        let real = |spec: &&&str| {
            !matches!(**spec, "p" | "sound" | "dictation" | "windows")
                && !["do:", "open:", "run:"].iter().any(|k| spec.starts_with(k))
                && !(s.kind == Kind::Fact && spec.starts_with("q:"))
        };
        for spec in specs.iter().filter(real) {
            if doors::door(spec, s.kind).is_none() {
                fail(&format!("no such door: {spec}"))
            }
        }
        // A way back, or the reason why there is none.
        let good = match s.back {
            Back::Undo => s.changeable() && !matches!(s.kind, Kind::Action | Kind::Fact),
            Back::Read => s.kind == Kind::Fact && s.doors.starts_with("q:"),
            Back::Page => !s.changeable(),
            Back::Gone => s.kind == Kind::Action && s.risk == Risk::Ask,
            Back::Opens => s.doors.starts_with("open:") || s.doors.starts_with("run:"),
            Back::Ends | Back::Nothing => s.kind == Kind::Action && s.changeable(),
        };
        if !good {
            fail(&format!("{:?} does not fit {}", s.back, s.doors))
        }
        if s.risk == Risk::Never && s.changeable() {
            fail("never, and has a door")
        }
        if s.admin && s.risk == Risk::Never {
            fail("never, and for the administrator")
        }
        if !(s.build == 0 || s.build > 22621) {
            fail("every supported Windows has this build")
        }
        if s.settle > Duration::from_secs(20) {
            fail("nobody waits so long")
        }
        match s.kind {
            Kind::Level { lo, hi, step, .. } if lo >= hi || step < 1 => fail("no scale"),
            Kind::Pick(names) if options(names).count() < 2 => fail("no choice"),
            _ => {}
        }
        for phrase in s.say.split('|') {
            let Some((_, implied)) = phrase.split_once('=') else {
                continue;
            };
            let known = match s.kind {
                Kind::Switch | Kind::Awhile | Kind::App => matches!(implied, "on" | "off"),
                Kind::Pick(names) => options(names).any(|o| o.split(',').any(|n| n == implied)),
                Kind::Level { .. } => {
                    implied == "+" || implied == "-" || implied.parse::<i32>().is_ok()
                }
                Kind::Minutes { .. } => matches!(implied, "never" | "+" | "-"),
                Kind::Name => !implied.is_empty(),
                _ => false,
            };
            if !known {
                fail(&format!("{phrase}: no such value"))
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let count = |r| rows().iter().filter(|s| s.risk == r).count();
    // The classes were decided with the research. A row that moves between
    // them is a decision and not a slip.
    assert_eq!(
        (count(Risk::Free), count(Risk::Ask), count(Risk::Never)),
        (183, 45, 12)
    );
    let back = |b| rows().iter().filter(|s| s.returns && s.back == b).count();
    assert_eq!(
        back(Back::Undo),
        7,
        "the screen changes that go back by themselves"
    );
}
/// Protection, accounts and passwords stay the person's, whatever a model
/// says and whoever said yes.
#[test]
fn what_is_never_done_is_not_done() {
    let _own = journal::tests::Own::new("never");
    for id in [
        "antivirus",
        "firewall",
        "uac",
        "memory_integrity",
        "device_encryption",
        "reset_pc",
        "network_reset",
        "sign_in_options",
        "accounts",
        "default_browser",
        "default_apps",
        "taskbar_pins",
    ] {
        let s = row(id);
        assert_eq!(s.risk, Risk::Never, "{id}");
        for want in [Value::On(false), Value::Do, Value::Name("x".into())] {
            match change(s, &want, true, &patient) {
                // A test opens nothing either.
                Outcome::Page { opened: false, .. } => {}
                other => panic!("{id}: {other:?}"),
            }
        }
    }
    assert!(last().is_empty(), "something was written down as changed");
}
fn values(kind: Kind) -> Vec<Value> {
    match kind {
        Kind::Switch | Kind::Awhile => vec![Value::On(true), Value::On(false)],
        Kind::Pick(names) => (0..options(names).count() as u8).map(Value::Pick).collect(),
        Kind::Level { lo, hi, .. } => vec![Value::To(lo), Value::To((lo + hi) / 2), Value::To(hi)],
        Kind::Minutes { .. } => vec![Value::Minutes(0), Value::Minutes(1), Value::Minutes(90)],
        _ => vec![],
    }
}
/// The real PC, only read. Each value of each row has a state, and that
/// state means the value again: reading back would see it.
#[test]
fn every_value_is_read_back_as_what_it_is() {
    let _own = com();
    let mut wrong = vec![];
    let mut read = 0;
    for s in rows()
        .iter()
        .filter(|s| s.back == Back::Undo && s.part().is_none())
    {
        for door in s.ways().iter().filter(|d| !d.read_only()) {
            let Ok(now) = door.read(None) else { continue };
            read += 1;
            if !door.fits(&now, &now) {
                wrong.push(format!("{}: its own state does not fit", s.id))
            }
            for v in values(s.kind) {
                let Ok(to) = door.aim(&v, &now) else { continue };
                let means = door.means(&to);
                let near = match (&means, &v) {
                    // Windows has its own steps on some scales.
                    (Some(Value::To(a)), Value::To(b)) => (a - b).abs() < 26 || s.id == "scale",
                    (a, b) => a.as_ref() == Some(b),
                };
                if !near && !matches!(s.id, "refresh_rate") {
                    wrong.push(format!("{}: {v:?} is read as {means:?}", s.id))
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(read > 60, "only {read} rows of this PC could be read");
}
/// The one guard, at every door there is. What is written is what is there
/// anyway: should a guard be missing, the test fails and the PC is the same.
#[test]
fn no_door_changes_anything_for_a_test() {
    let _own = com();
    assert!(!hardware::armed());
    let mut tried = 0;
    for s in rows() {
        for door in s.ways().iter().filter(|d| !d.read_only()) {
            let Ok(now) = door.read(None) else { continue };
            let done = door.write(&now);
            assert!(
                matches!(done, Err(Fault::Unarmed | Fault::Page)),
                "{}: {done:?}",
                s.id
            );
            tried += 1
        }
    }
    assert!(tried > 60, "{tried}");
}
#[test]
fn a_whole_change_is_refused_for_a_test() {
    let _own = journal::tests::Own::new("refused");
    let mut tried = 0;
    for id in [
        "clock_seconds",
        "mouse_speed",
        "power_mode",
        "wallpaper_fit",
        "taskbar_hide",
    ] {
        let s = row(id);
        let _own = com();
        let (Ok((_, was)), Some(other)) = (state(s), trial::other(s)) else {
            continue;
        };
        let done = change(s, &other, true, &patient);
        assert!(matches!(done, Outcome::Not { .. }), "{id}: {done:?}");
        assert_eq!(state(s).unwrap().1, was, "{id}");
        tried += 1
    }
    assert!(tried > 2, "{tried}");
    assert!(
        last().is_empty(),
        "a change that never was is in the journal"
    );
}

// The words.

/// The same way to say it for two settings would always ask back. These few
/// are meant: the rest of the sentence tells them apart.
#[test]
fn no_two_settings_share_a_way_to_say_them() {
    const MEANT: [(&str, &str); 5] = [
        ("night_light", "night_light_warmth"),
        ("time_zone", "time_sync"),
        ("shut_down", "shut_down_later"),
        ("screen_off", "screen_off_time"),
        ("sleep_time", "sleep"),
    ];
    let mut seen: HashMap<Vec<u32>, &str> = HashMap::new();
    let mut wrong = vec![];
    for s in rows() {
        for phrase in s.say.split('|') {
            let phrase = phrase.split('=').next().unwrap_or_default();
            let bag = words::bag(phrase);
            match seen.insert(bag, s.id) {
                Some(other) if other != s.id => {
                    let pair =
                        |(a, b): &(&str, &str)| [(*a, *b), (*b, *a)].contains(&(other, s.id));
                    if !MEANT.iter().any(pair) {
                        wrong.push(format!("{phrase}: {other} and {}", s.id))
                    }
                }
                _ => {}
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
#[test]
fn every_way_in_the_table_finds_its_row() {
    let mut wrong = vec![];
    for s in rows() {
        for phrase in s.say.split('|') {
            let said = phrase.split('=').next().unwrap_or_default();
            let said = said.replacen("{}", "discord", 1).replace("{}", "zebra");
            let said = match said.strip_prefix('?') {
                Some(asked) => format!("{asked}?"),
                None => said,
            };
            let found = find(&said);
            if !found.iter().any(|w| w.setting.id == s.id) {
                let found: Vec<_> = found.iter().map(|w| w.setting.id).collect();
                wrong.push(format!("{}: {said} -> {found:?}", s.id))
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of them\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// One line of the lists: what was said, which setting, and what of it.
struct Heard {
    said: &'static str,
    ids: Vec<&'static str>,
    want: &'static str,
}
fn heard(list: &'static str) -> Vec<Heard> {
    list.lines()
        .map(|line| {
            let mut parts = line.split('\t');
            let (said, ids) = (parts.next().unwrap(), parts.next().unwrap());
            Heard {
                said,
                ids: if ids == "-" {
                    vec![]
                } else {
                    ids.split('|').collect()
                },
                want: parts.next().unwrap_or(""),
            }
        })
        .collect()
}
/// Whether what was found is what the line asks for.
fn right(h: &Heard, found: &[Wish]) -> bool {
    if h.ids.is_empty() || found.is_empty() {
        return h.ids.is_empty() && found.is_empty();
    }
    // Nothing that was not meant, and each of those that were.
    found.iter().all(|w| h.ids.contains(&w.setting.id)) && {
        let first = &found[0];
        found.iter().any(|w| wanted(w, h.want)) || wanted(first, h.want)
    }
}
fn wanted(w: &Wish, want: &str) -> bool {
    let british = |s: &str| s.replace("grey", "gray").replace("centre", "center");
    let (_, to) = w.said();
    // A microphone that is off is one that is muted: the row is called after
    // the mute.
    if w.setting.id == "mic_mute" && want == "off" {
        return to == "on";
    }
    match want {
        "?" => w.want == Want::Read,
        "…" => w.want == Want::Unsaid,
        "+" => matches!(w.want, Want::Be(Value::By(n)) if n > 0),
        "-" => matches!(w.want, Want::Be(Value::By(n)) if n < 0),
        want => {
            if let Some(name) = want.strip_prefix('"') {
                let (name, rest) = name.split_once('"').unwrap();
                let rest = rest.trim();
                return match &w.want {
                    Want::Be(Value::Name(n)) => n == name && rest.is_empty(),
                    Want::Be(Value::App(n, on)) => {
                        n == name && rest == if *on { "on" } else { "off" }
                    }
                    _ => false,
                };
            }
            let want = want.strip_prefix('=').unwrap_or(want);
            if british(want) == british(&to) {
                return true;
            }
            // An option by any of its names.
            let Kind::Pick(names) = w.setting.kind else {
                return false;
            };
            let Want::Be(Value::Pick(n)) = w.want else {
                return false;
            };
            let option = options(names).nth(usize::from(n)).unwrap_or_default();
            option.split(',').any(|o| british(o) == british(want))
        }
    }
}
fn score(name: &str, list: &'static str) -> f32 {
    let all = heard(list);
    let mut wrong = vec![];
    let mut harm = 0;
    for h in &all {
        let found = find(h.said);
        if right(h, &found) {
            continue;
        }
        // Worse than not understanding: something else would be changed.
        let other = found.len() == 1
            && matches!(found[0].want, Want::Be(_))
            && !h.ids.contains(&found[0].setting.id);
        harm += usize::from(other);
        let got: Vec<_> = found
            .iter()
            .map(|w| format!("{} {:?} {:.2}", w.setting.id, w.want, w.score))
            .collect();
        wrong.push(format!(
            "{}{} -> {} {} but {}",
            if other { "! " } else { "" },
            h.said,
            h.ids.join("|"),
            h.want,
            got.join(", ")
        ));
    }
    let share = 1. - wrong.len() as f32 / all.len() as f32;
    println!(
        "{name}: {} of {} right ({:.1} %), {harm} would change something else\n{}",
        all.len() - wrong.len(),
        all.len(),
        share * 100.,
        wrong.join("\n")
    );
    share
}
#[test]
fn what_people_say_is_understood() {
    assert!(score("tuned on", include_str!("heard.tsv")) >= 0.97);
}
/// This half was written before the first line of the matcher and is never
/// tuned on. Only its count is looked at.
#[test]
fn what_people_say_is_understood_in_words_nobody_tuned_on() {
    let all = heard(include_str!("heard_apart.tsv"));
    let right = all.iter().filter(|h| right(h, &find(h.said))).count();
    println!(
        "kept apart: {right} of {} right ({:.1} %)",
        all.len(),
        right as f32 * 100. / all.len() as f32
    );
    assert!(right * 100 >= all.len() * 70, "{right} of {}", all.len());
}
#[test]
fn a_question_never_changes_anything() {
    for about in [
        "dark mode",
        "the taskbar",
        "my brightness",
        "bluetooth",
        "night light",
        "sleep",
    ] {
        for ask in [
            "how do i turn on {}",
            "how can i change {}",
            "what is {}",
            "why is {} on",
            "should i turn off {}",
            "where do i find {}",
            "explain {}",
            "is {} on",
            "what happens if i turn off {}",
            "tell me about {}",
            "can i change {}",
        ] {
            let said = ask.replace("{}", about);
            for w in find(&said) {
                assert!(
                    !matches!(w.want, Want::Be(_)),
                    "{said}: {} {:?}",
                    w.setting.id,
                    w.want
                );
            }
        }
    }
}
/// A release ends at the first slip of an index. Sentences nobody would say,
/// from every word the table knows, in an order that is the same each time.
#[test]
fn no_sentence_ends_the_program() {
    let mut words: Vec<&str> = TABLE
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    words.extend(
        "a an and half hundred by x to at not never 0 1 7 480 1080 9999 1.1. ' % ’s é ? {} 4k 30m"
            .split(' '),
    );
    words.sort();
    words.dedup();
    let mut seed = 7u32;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % n
    };
    for _ in 0..3000 {
        let n = 1 + next(9);
        let said: Vec<_> = (0..n).map(|_| words[next(words.len())]).collect();
        let said = said.join(" ");
        for wish in find(&said) {
            let (name, to) = wish.said();
            assert!(resolve(&name, &to).is_some(), "{said}");
        }
        let row = &rows()[next(rows().len())];
        let _ = resolve(row.id, &said);
    }
}
#[test]
fn long_or_strange_words_do_no_harm() {
    let long = "turn on dark mode ".repeat(200);
    for said in [
        "",
        " ",
        "?",
        "\0",
        "💡🌙",
        "=",
        "{}",
        "%",
        "99999999999999999999",
        &long,
        "ß’s",
    ] {
        assert!(find(said).is_empty(), "{said:.20}");
        let _ = pages(said);
    }
}
#[test]
fn words_are_found_in_less_than_a_millisecond() {
    let all: Vec<_> = heard(include_str!("heard.tsv"))
        .into_iter()
        .map(|h| h.said)
        .collect();
    let first = Instant::now();
    find("warm up");
    let first = first.elapsed();
    let mut each: Vec<_> = all
        .iter()
        .map(|said| {
            let t = Instant::now();
            std::hint::black_box(find(said));
            t.elapsed()
        })
        .collect();
    each.sort();
    println!(
        "first {first:?}, half {:?}, slowest {:?}",
        each[each.len() / 2],
        each[each.len() - 1]
    );
    // A build for tests is many times slower than the one people get.
    let most = Duration::from_millis(if cfg!(debug_assertions) { 20 } else { 1 });
    assert!(each[each.len() / 2] < most, "{:?}", each[each.len() / 2]);
}

// The way a change is made.

/// What a stand-in does when it is written to.
#[derive(Clone, Copy, PartialEq)]
enum Plays {
    Obeys,
    Refuses,
    /// Says yes and does nothing.
    Lies,
    /// Is seen only after so many looks.
    Slow(u32),
    /// Lands somewhere else, and comes back when it is told.
    Misses,
    /// Lands somewhere else and stays there.
    Stuck,
    /// Obeys, and has a name of its own.
    Named,
}
struct Thing {
    plays: Plays,
    now: String,
    next: Option<(u32, String)>,
    writes: Vec<String>,
    gentle: bool,
}
#[derive(Clone)]
struct Fake(Rc<RefCell<Thing>>);
impl Fake {
    fn new(plays: Plays, now: &str) -> Self {
        Self(Rc::new(RefCell::new(Thing {
            plays,
            now: now.into(),
            next: None,
            writes: vec![],
            gentle: false,
        })))
    }
    fn way(&self) -> Vec<Box<dyn Door>> {
        vec![Box::new(self.clone())]
    }
    fn now(&self) -> String {
        self.0.borrow().now.clone()
    }
    fn writes(&self) -> usize {
        self.0.borrow().writes.len()
    }
}
impl Door for Fake {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let mut t = self.0.borrow_mut();
        if let Some((looks, to)) = t.next.take() {
            if looks == 0 {
                t.now = to
            } else {
                t.next = Some((looks - 1, to))
            }
        }
        Ok(t.now.clone())
    }
    fn write(&self, state: &str) -> Res<()> {
        let mut t = self.0.borrow_mut();
        t.writes.push(state.into());
        match t.plays {
            Plays::Obeys | Plays::Named => t.now = state.into(),
            Plays::Refuses => return Err(Fault::Refused),
            Plays::Lies => {}
            Plays::Slow(looks) => t.next = Some((looks, state.into())),
            Plays::Misses if t.writes.len() == 1 => t.now = "7".into(),
            Plays::Misses => t.now = state.into(),
            Plays::Stuck => t.now = "7".into(),
        }
        Ok(())
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        match want {
            Value::To(n) => Ok(n.to_string()),
            _ => doors::flag(want),
        }
    }
    fn means(&self, state: &str) -> Option<Value> {
        match state {
            // Windows' default for this one is off.
            registry::ABSENT | "0" => Some(Value::On(false)),
            "1" => Some(Value::On(true)),
            _ => None,
        }
    }
    fn gentle(&self, _: &str) -> bool {
        self.0.borrow().gentle
    }
    fn about(&self, state: &str) -> Option<String> {
        let named = self.0.borrow().plays == Plays::Named;
        state.split(' ').next().filter(|_| named).map(str::to_owned)
    }
}
const ON: Value = Value::On(true);
/// A row with a door of its own in the table, and the stand-in in its place.
fn try_with(
    fakes: &[&Fake],
    id: &str,
    own: &journal::tests::Own,
    yes: bool,
    wait: Wait,
) -> Outcome {
    let ways: Vec<_> = fakes.iter().flat_map(|f| f.way()).collect();
    turn(
        row(id),
        &ways,
        &journal::Journal::at(&own.0),
        &ON,
        yes,
        wait,
    )
}

#[test]
fn a_change_is_done_when_it_was_seen_and_undone_exactly() {
    let own = journal::tests::Own::new("done");
    let j = journal::Journal::at(&own.0);
    // Absent, and back to absent: a default that is written down is another
    // state.
    for (plays, was) in [(Plays::Obeys, "-"), (Plays::Slow(3), "0")] {
        let door = Fake::new(plays, was);
        let done = try_with(&[&door], "clock_seconds", &own, false, &patient);
        let Outcome::Changed {
            change: Some(id),
            returns: None,
            says,
        } = done
        else {
            panic!("{done:?}")
        };
        assert!(says.contains("now on"), "{says}");
        assert_eq!((door.now().as_str(), door.writes()), ("1", 1));
        let entry = j.find(None).unwrap();
        assert_eq!(
            (entry.id, entry.was.as_str(), entry.to.as_str()),
            (id, was, "1")
        );
        let back = back(row("clock_seconds"), &door, &j, &entry, &patient);
        assert!(matches!(back, Outcome::Changed { .. }), "{back:?}");
        // The slow one needs its looks again.
        while door.read(None).unwrap() != was {}
        assert!(j.find(Some(id)).is_none(), "undone, and offered again");
    }
}
#[test]
fn what_is_so_already_is_left_alone() {
    let own = journal::tests::Own::new("already");
    let door = Fake::new(Plays::Obeys, "1");
    let done = try_with(&[&door], "clock_seconds", &own, false, &patient);
    assert!(matches!(done, Outcome::Already { .. }), "{done:?}");
    assert_eq!(door.writes(), 0);
    assert!(last().is_empty());
}
#[test]
fn a_door_that_fails_leads_to_the_next_and_the_last_to_the_page() {
    let own = journal::tests::Own::new("next");
    for bad in [Plays::Refuses, Plays::Lies, Plays::Misses] {
        let (first, second) = (Fake::new(bad, "0"), Fake::new(Plays::Obeys, "0"));
        let t = Instant::now();
        let done = try_with(&[&first, &second], "clock_seconds", &own, false, &patient);
        assert!(matches!(done, Outcome::Changed { .. }), "{done:?}");
        // The first is as it was. A lie costs its time and no more.
        assert_eq!((first.now().as_str(), second.now().as_str()), ("0", "1"));
        assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
        // Nobody writes the same wish to a door twice.
        let wishes = first.0.borrow().writes.iter().filter(|w| *w == "1").count();
        assert_eq!(wishes, 1);
    }
    let door = Fake::new(Plays::Refuses, "0");
    let done = try_with(&[&door], "clock_seconds", &own, false, &patient);
    let Outcome::Page {
        says,
        page: Some(page),
        opened: false,
    } = done
    else {
        panic!("{done:?}")
    };
    assert!(
        says.contains("wasn’t changed") && page == "ms-settings:taskbar",
        "{says}"
    );
}
/// It landed elsewhere and does not come back: that is said, and the way
/// back is kept for later.
#[test]
fn a_change_that_nobody_can_vouch_for_is_called_that() {
    let own = journal::tests::Own::new("unseen");
    let (door, next) = (Fake::new(Plays::Stuck, "0"), Fake::new(Plays::Obeys, "0"));
    let done = try_with(&[&door, &next], "clock_seconds", &own, false, &patient);
    let Outcome::Unseen { says, change } = done else {
        panic!("{done:?}")
    };
    assert!(!says.contains("now"), "{says}");
    assert_eq!(next.writes(), 0, "tried again by another door");
    let entry = &last()[0];
    assert_eq!(
        (entry.was.as_str(), entry.stage, Some(entry.id)),
        ("0", journal::Stage::Done, change)
    );
    // What it was left at is nobody's change, and it goes back once it can.
    let s = row("clock_seconds");
    let j = journal::Journal::at(&own.0);
    let door = Fake::new(Plays::Stuck, &door.now());
    let again = back(s, &door, &j, entry, &patient);
    assert!(matches!(again, Outcome::Unseen { .. }), "{again:?}");
    let door = Fake::new(Plays::Obeys, &door.now());
    let entry = j.find(change).expect("it is lost after one try");
    let done = back(s, &door, &j, &entry, &patient);
    assert!(matches!(done, Outcome::Changed { .. }), "{done:?}");
    assert_eq!((door.now().as_str(), j.find(change)), ("0", None));
}
#[test]
fn a_yes_is_only_good_for_what_was_shown() {
    let own = journal::tests::Own::new("about");
    let ask = |door: &Fake, yes| try_with(&[door], "hotspot", &own, yes, &patient);
    let asks = |came: &Outcome| match came {
        Outcome::Ask { asks, .. } => asks.clone(),
        other => panic!("{other:?}"),
    };
    let home = Fake::new(Plays::Named, "home 0");
    assert!(asks(&ask(&home, false)).contains("home"));
    // By the time of the yes the PC is somewhere else.
    let cafe = Fake::new(Plays::Named, "cafe 0");
    assert!(asks(&ask(&cafe, true)).contains("cafe"));
    assert_eq!((home.writes(), cafe.writes()), (0, 0));
    let done = ask(&cafe, true);
    assert!(matches!(done, Outcome::Changed { .. }), "{done:?}");
}
/// It is asked before it, said with what it depends on, and stopped at once.
#[test]
fn a_shutdown_for_later_is_told_as_one() {
    let s = row("shut_down_later");
    let door = doors::door(s.doors, s.kind).unwrap();
    let half = Value::Minutes(30);
    let to = door.aim(&half, registry::ABSENT).unwrap();
    assert!(s.risk == Risk::Ask && !door.gentle(&to));
    assert_eq!(
        say::asks(s, &half, None),
        "Shut down this PC in 30 minutes?"
    );
    assert!(say::changed(s, &half).contains("if Sable stays running"));
    let stays = door.aim(&Value::Minutes(0), &to).unwrap();
    assert!(door.gentle(&stays), "it is asked before the PC stays on");
    assert_eq!(
        say::changed(s, &Value::Minutes(0)),
        "Scheduled shutdown cancelled."
    );
    // To take it back is said in the same words.
    assert_eq!(
        say::back(s, door.means(&stays).as_ref()),
        "Scheduled shutdown cancelled."
    );
}
/// The screen had been seen at 144, and somebody chose 75 after the crash.
#[test]
fn a_start_leaves_what_was_chosen_by_hand() {
    let own = journal::tests::Own::new("hand");
    let j = journal::Journal::at(&own.0);
    let s = row("refresh_rate");
    let id = j.begin(s.id, 0, "60", "144").unwrap();
    j.done(id, Some(RETURNS));
    let door = Fake::new(Plays::Obeys, "75");
    mend(s, &door, &j, &j.open()[0]);
    assert_eq!((door.writes(), door.now().as_str()), (0, "75"));
    assert!(j.open().is_empty() && j.find(Some(id)).is_none());
}
#[test]
fn a_stop_ends_it_and_takes_it_back() {
    let own = journal::tests::Own::new("stop");
    // Before anything was done.
    let door = Fake::new(Plays::Obeys, "0");
    let done = try_with(&[&door], "clock_seconds", &own, false, &|_| true);
    assert_eq!((done, door.writes()), (Outcome::Stopped, 0));
    // In the middle: it was written and not seen yet.
    let door = Fake::new(Plays::Lies, "0");
    let looks = RefCell::new(0);
    let stop = |time: Duration| {
        *looks.borrow_mut() += usize::from(!time.is_zero());
        *looks.borrow() > 2
    };
    let t = Instant::now();
    let done = try_with(&[&door], "clock_seconds", &own, false, &stop);
    assert_eq!((done, door.now().as_str()), (Outcome::Stopped, "0"));
    assert!(
        t.elapsed() < Duration::from_millis(500),
        "{:?}",
        t.elapsed()
    );
    assert!(last().is_empty());
}
#[test]
fn a_question_comes_before_the_first_write() {
    let own = journal::tests::Own::new("ask");
    let door = Fake::new(Plays::Obeys, "0");
    let done = try_with(&[&door], "bluetooth", &own, false, &patient);
    assert!(matches!(done, Outcome::Ask { .. }), "{done:?}");
    assert_eq!((door.writes(), last().len()), (0, 0));
    let done = try_with(&[&door], "bluetooth", &own, true, &patient);
    assert!(matches!(done, Outcome::Changed { .. }), "{done:?}");
    // Harmless by itself: nothing hangs on it.
    let door = Fake::new(Plays::Obeys, "0");
    door.0.borrow_mut().gentle = true;
    let done = try_with(&[&door], "bluetooth", &own, false, &patient);
    assert!(matches!(done, Outcome::Changed { .. }), "{done:?}");
    // What deletes asks as well, and says that nothing brings it back.
    for s in rows().iter().filter(|s| s.back == Back::Gone) {
        let done = change(s, &Value::Do, false, &patient);
        assert!(
            matches!(&done, Outcome::Ask { asks, .. } if asks.contains("can’t be undone")),
            "{done:?}"
        );
    }
}
#[test]
fn what_somebody_changed_since_is_theirs() {
    let own = journal::tests::Own::new("theirs");
    let j = journal::Journal::at(&own.0);
    let door = Fake::new(Plays::Obeys, "0");
    try_with(&[&door], "clock_seconds", &own, false, &patient);
    door.0.borrow_mut().now = "5".into();
    let entry = j.find(None).unwrap();
    let done = back(row("clock_seconds"), &door, &j, &entry, &patient);
    assert!(matches!(done, Outcome::Over { .. }), "{done:?}");
    assert_eq!((door.now().as_str(), door.writes()), ("5", 1));
    assert!(j.find(None).is_none(), "it stays theirs");
    // Put back by hand: said, and nothing is written.
    try_with(&[&door], "clock_seconds", &own, false, &patient);
    let entry = j.find(None).unwrap();
    door.0.borrow_mut().now = entry.was.clone();
    let writes = door.writes();
    let done = back(row("clock_seconds"), &door, &j, &entry, &patient);
    assert!(matches!(done, Outcome::Already { .. }), "{done:?}");
    assert_eq!(door.writes(), writes);
}
#[test]
fn a_crash_in_the_middle_is_put_right_at_the_next_start() {
    let own = journal::tests::Own::new("crash");
    let j = journal::Journal::at(&own.0);
    let s = row("clock_seconds");
    // Cut off before the write, after it, and where it had landed elsewhere.
    for (now, after, kept) in [("0", "0", false), ("1", "1", true), ("5", "0", false)] {
        let id = j.begin(s.id, 0, "0", "1").unwrap();
        let door = Fake::new(Plays::Obeys, now);
        let open = j.open();
        assert_eq!(open.iter().map(|c| c.id).collect::<Vec<_>>(), [id]);
        mend(s, &door, &j, &open[0]);
        assert_eq!(door.now(), after);
        // One that was done can still be undone.
        assert_eq!(j.find(Some(id)).is_some(), kept);
        assert!(j.open().is_empty());
        j.drop(id);
    }
    // A screen nobody kept goes back, whole as it is.
    let s = row("refresh_rate");
    let id = j.begin(s.id, 0, "60", "144").unwrap();
    j.done(id, Some(RETURNS));
    let door = Fake::new(Plays::Obeys, "144");
    mend(s, &door, &j, &j.open()[0]);
    assert_eq!(door.now(), "60");
    // No prompt of Windows out of nowhere at a start.
    let s = row("fast_startup");
    let id = j.begin(s.id, 0, "1", "0").unwrap();
    let door = Fake::new(Plays::Obeys, "5");
    mend(s, &door, &j, &j.open()[0]);
    assert_eq!(door.writes(), 0);
    assert!(j.find(Some(id)).is_some());
}
#[test]
fn a_screen_goes_back_by_itself_unless_it_is_kept() {
    let _clock = clock::tests::ONE.lock().unwrap_or_else(|e| e.into_inner());
    let own = journal::tests::Own::new("screen");
    let j = journal::Journal::at(&own.0);
    let s = row("hdr");
    assert!(s.returns);
    let changed = |door: &Fake| {
        let done = try_with(&[door], "hdr", &own, false, &patient);
        let Outcome::Changed {
            change: Some(id),
            returns,
            ..
        } = done
        else {
            panic!("{done:?}")
        };
        assert_eq!(returns, Some(RETURNS));
        id
    };
    let door = Fake::new(Plays::Obeys, "0");
    let id = changed(&door);
    let left = clock::left(clock::Key::Return(id)).expect("nothing waits to put it back");
    assert!(
        left <= RETURNS && left > RETURNS - Duration::from_secs(2),
        "{left:?}"
    );
    assert_eq!(j.open().len(), 1, "a crash would forget it");
    // What the clock does when the time is over.
    let entry = j.find(Some(id)).unwrap();
    back(s, &door, &j, &entry, &patient);
    assert_eq!(door.now(), "0");
    assert!(clock::left(clock::Key::Return(id)).is_none());
    // Kept: nothing waits any more, and an undo still can.
    let id = changed(&door);
    assert!(keep(id) && !keep(id));
    assert!(clock::left(clock::Key::Return(id)).is_none() && j.open().is_empty());
    assert!(j.find(Some(id)).is_some());
}
#[test]
fn a_step_starts_at_what_is_there_and_ends_on_the_scale() {
    let s = row("mouse_speed");
    let Kind::Level { lo, hi, step, .. } = s.kind else {
        panic!()
    };
    let door = doors::door("s:70:71:v", s.kind).unwrap();
    let to = |now: &str, v: Value| settled(s, door.as_ref(), &v, now);
    assert_eq!(to("10", Value::By(step)), Ok(Value::To(10 + step)));
    assert_eq!(to("19", Value::By(step * 3)), Ok(Value::To(hi)));
    assert_eq!(to("2", Value::By(-9)), Ok(Value::To(lo)));
    // Off the scale is said, with the scale.
    assert_eq!(
        to("10", Value::To(50)),
        Err(Fault::Wrong(format!("{lo} to {hi}")))
    );
    let s = row("sleep_time");
    let door = doors::door(s.doors.split(" + ").next().unwrap(), s.kind).unwrap();
    let never = format!("{:032x} 0 0", 1);
    assert_eq!(
        settled(s, door.as_ref(), &Value::By(15), &never),
        Ok(Value::Minutes(0))
    );
    assert_eq!(to("10", Value::Flip), Err(Fault::Page));
}
/// Rows of the sound track are pointed at, and never touched here.
#[test]
fn sound_and_dictation_are_somebody_else_s() {
    for s in rows().iter().filter(|s| s.part().is_some()) {
        assert!(s.ways().is_empty(), "{}", s.id);
        assert_eq!(read(s), Outcome::Elsewhere(s.part().unwrap()));
        assert_eq!(
            change(s, &ON, true, &patient),
            Outcome::Elsewhere(s.part().unwrap())
        );
    }
    assert_eq!(row("volume").part(), Some(Part::Sound));
    assert_eq!(row("voice_typing").part(), Some(Part::Dictation));
}
