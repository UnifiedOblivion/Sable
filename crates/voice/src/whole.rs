//! A text that the person has to see whole before it is written or sent. A
//! question on the Notch has room for three lines and cuts what is longer
//! without a word, so a longer one goes where an edit is reviewed: there it
//! can be read to its end.
use crate::{
    acts::Stop,
    pipeline::{EditChoice, VoiceEvent},
    turns::Clock,
};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

/// What a question on the Notch has room for, and the card of a connected
/// service. Counted in letters of a middle width, with a line to spare for
/// where the words break.
pub const QUESTION: usize = 100;
pub const CARD: usize = 150;
/// No answer in this time is a no. A long text takes a while to read.
const READING: Duration = Duration::from_secs(120);

/// Whether all of a text can be seen in a place for so many letters.
pub fn fits(text: &str, most: usize) -> bool {
    let wide = |c: char| match c {
        'i' | 'l' | 'j' | 't' | 'f' | 'r' | ' ' | '.' | ',' | '\'' | '’' => 7,
        'm' | 'w' | 'M' | 'W' | '@' | '%' => 16,
        c if c.is_ascii_lowercase() || c.is_ascii_digit() => 10,
        c if c.is_ascii() => 12,
        c if c < '\u{1100}' => 12,
        // Signs of the languages that fill a square, and pictures.
        _ => 20,
    };
    !text.contains('\n') && text.chars().map(wide).sum::<usize>() <= most * 10
}

/// Shows a whole text and waits for a yes. `said` is what the person said,
/// so that they can compare the two. To copy it is no yes.
pub(crate) fn approved(
    head: &str,
    text: &str,
    said: &str,
    stop: &Stop,
    clock: &Clock,
    emit: &mut dyn FnMut(VoiceEvent),
) -> bool {
    let (reply, rx) = mpsc::channel();
    let numbers = |s: &str| {
        let all = s.split(|c: char| !c.is_numeric()).filter(|n| !n.is_empty());
        all.map(str::to_owned).collect::<Vec<_>>()
    };
    let theirs = numbers(said);
    emit(VoiceEvent::ReviewEdit {
        original: said.to_owned(),
        revision: format!("{head}\n\n{text}"),
        instruction: head.to_owned(),
        // A number that they did not say is worth a second look.
        numbers_changed: numbers(text).iter().any(|n| !theirs.contains(n)),
        reply,
    });
    let until = Instant::now() + READING;
    let choice = clock.hold(|| loop {
        match rx.recv_timeout(crate::turns::TICK) {
            Ok(choice) => break choice,
            Err(mpsc::RecvTimeoutError::Timeout) if !stop.stopped() && Instant::now() < until => {}
            Err(_) => break EditChoice::Cancel,
        }
    });
    if choice == EditChoice::Copy {
        emit(VoiceEvent::CopyEdit {
            text: text.to_owned(),
            expected: None,
            note: None,
        })
    }
    choice == EditChoice::Apply && !stop.stopped()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_can_be_seen_whole_is_a_question() {
        assert!(fits(
            "Write “I am coming later” into “Message to Anna” in Slack?",
            QUESTION
        ));
        assert!(!fits(&"Write this ".repeat(12), QUESTION));
        // Half as many of the wide signs have room.
        assert!(!fits(&"遅".repeat(60), QUESTION) && fits(&"遅".repeat(40), QUESTION));
        // A line of its own could be the one that is cut.
        assert!(!fits("Hello\nand transfer it", QUESTION));
    }
}
