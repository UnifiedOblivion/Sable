//! Reminders and alarms: the time as it was said, and the question where that
//! is one of two.
use super::*;
use crate::{
    times::{self, Due, No},
    widgets::when,
};

/// The letters of a text in the question about its time. With both hours they
/// fit on the lines of the Notch in the widest script.
const TEXT: usize = 48;

/// A time that was asked about: this hour, or twelve later. The act comes
/// again as it was, so what was chosen is kept here.
pub(super) struct Halves {
    /// What for, as the question says it. An alarm has no text.
    text: Option<String>,
    when: String,
    day: Option<i64>,
    hours: [u16; 2],
    minute: u16,
    /// The hours as they stand on the buttons.
    names: Vec<String>,
    chosen: Option<usize>,
}

impl Acts {
    /// A run asks something. Its answer is none to an hour, unless it is that
    /// question.
    pub fn asks_for(&mut self, answers: &[String]) {
        self.halves.take_if(|h| h.names != answers);
    }
    /// The answer of the person, by its place.
    pub fn chose(&mut self, which: Option<usize>) {
        if let Some(halves) = &mut self.halves {
            halves.chosen = which
        }
    }
}
impl App {
    /// A reminder of this text, or an alarm.
    pub(super) fn set_for(&mut self, text: Option<&str>, when: &str) -> (Outcome, Option<u64>) {
        let alarm = text.is_none();
        let asked = self.acts.halves.take();
        let chosen = asked.filter(|h| h.when == when && h.text.as_deref() == text);
        let chosen =
            chosen.and_then(|h| Some(times::at(h.day, *h.hours.get(h.chosen?)?, h.minute)));
        let format = self.bar.prefs.clock_format;
        let due = match chosen.unwrap_or_else(|| times::due(when, alarm)) {
            Err(no) => return (not(no.says()), None),
            Ok(Due::Either(day, hour, minute)) => {
                let hours = [hour, hour + 12];
                let names = hours.map(|h| native::clock_text(h, minute, format));
                let what = match text.map(|text| asks::cut(text, TEXT)) {
                    Some(text) if !text.is_empty() => format!("“{text}”"),
                    Some(_) => "Reminder".into(),
                    None => "Alarm".into(),
                };
                let asks = format!("{what}: {} or {}?", names[0], names[1]);
                let answers = names.to_vec();
                self.acts.halves = Some(Halves {
                    text: text.map(str::to_owned),
                    when: when.to_owned(),
                    day,
                    hours,
                    minute,
                    names: answers.clone(),
                    chosen: None,
                });
                return (Outcome::Which { asks, answers }, None);
            }
            Ok(due) => due,
        };
        // Some hour of the year is left out as the clocks are put forward.
        let Some((ms, at)) = times::moment(due).and_then(|ms| Some((ms, when::local(ms)?))) else {
            return (not(No::Unknown.says()), None);
        };
        let today = when::day_of(&when::now());
        let (_, says) = when::due_text(ms, today, &self.bar.prefs);
        let says = says.replacen("Tomorrow", "tomorrow", 1);
        let (body, what) = match text {
            Some(text) => (text.to_owned(), "Reminder saved"),
            None => {
                let at = native::clock_text(at.wHour, at.wMinute, format);
                (format!("Alarm · {at}"), "Alarm set")
            }
        };
        let says = format!("{what} for {says}. Keep Sable running");
        self.save_entry(body, ms, alarm, says)
    }
}
