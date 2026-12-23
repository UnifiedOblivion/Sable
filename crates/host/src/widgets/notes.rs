//! Notes: the latest ones in a list, or one of them as a page to read.
use super::*;

const CARD: usize = 1;
const ROW: f32 = 36.;

#[derive(Clone, PartialEq)]
struct Note {
    id: u64,
    title: String,
    /// What follows the first line, for the page.
    rest: String,
    /// When it is due, where it is a reminder.
    due: String,
}
#[derive(Default)]
pub struct Notes {
    list: Vec<Note>,
    today: i64,
}
impl Notes {
    /// Where the first line of the list stands, how tall each is and how
    /// many there is room for.
    fn rows(&self, at: &Plan) -> (f32, f32, usize) {
        let (top, step, room) = match at.size {
            WidgetSize::Small => (36., 26., 3),
            WidgetSize::Medium => (44., 34., 3),
            WidgetSize::Large => (44., ROW, ((at.h - 52.) / ROW) as usize),
        };
        (top, step, self.list.len().min(room))
    }
    /// The note the page shows: the newest that is not a reminder.
    fn page(&self) -> Option<&Note> {
        let plain = self.list.iter().find(|n| n.due.is_empty());
        plain.or(self.list.first())
    }
    fn small(&self, v: &View, note: &Note) {
        let at = v.at;
        v.lines(&note.title, M, 24., at.room() - 4., HEAD, 3);
        let more = self.list.len() - 1;
        let y = at.foot() - 10.;
        if !note.due.is_empty() {
            v.text(&note.due, M, y, at.room() - 44., (LABEL, 1), v.quiet())
        } else if more > 0 {
            let n = Count::more(more);
            v.text(&n, M, y, 40., (LABEL, 1), v.quiet());
            let x = M + v.wide(&n, (LABEL, 1)) + 4.;
            v.text("more", x, y, 50., (LABEL, 1), v.quiet())
        }
    }
    fn list(&self, v: &View) {
        let at = v.at;
        let size = if at.large() { 17. } else { BODY };
        let y = if at.small() { M + 6. } else { 24. };
        v.text("Notes", M, y, 120., (size, 1), WHITE);
        let n = Count::new(self.list.len());
        let x = M + v.wide("Notes", (size, 1)) + 8.;
        v.text(&n, x, y, 40., (LABEL, 1 | TABULAR), v.quiet());
        let (top, step, count) = self.rows(&at);
        for (i, note) in self.list.iter().take(count).enumerate() {
            let y = top + step * i as f32;
            let action = Action::Note(note.id);
            v.lit(action, (8., y, at.w - 16., step), v.inner(8.).min(12.));
            let mid = y + step / 2.;
            if v.dither() {
                v.c.fill(M, v.c.snap(mid - 2.), 4., 4., 0., v.hue, 1.)
            } else {
                v.c.disc(M + 2., mid, 2., 2., v.hue, 1.)
            }
            // A small one has room for the name alone.
            let due = if at.small() { "" } else { &note.due };
            let wide = v.wide(due, (LABEL, 1 | TABULAR)).min(120.);
            v.right(
                due,
                at.right(),
                mid,
                wide + 1.,
                (LABEL, 1 | TABULAR),
                v.quiet(),
            );
            v.text(
                &note.title,
                M + 14.,
                mid,
                at.room() - 14. - wide - if wide > 0. { 12. } else { 0. },
                (BODY, 1),
                WHITE,
            )
        }
    }
    /// One note as a page: its first line, and as much of it as there is
    /// room for.
    fn card(&self, v: &View) {
        let at = v.at;
        let Some(note) = self.page() else {
            return;
        };
        if at.small() {
            return self.small(v, note);
        }
        let head = if at.large() { 17. } else { HEAD };
        v.text(&note.title, M, 26., at.room() - 44., (head, 1), WHITE);
        let foot = if note.due.is_empty() { 0. } else { 26. };
        let lines = ((at.h - 52. - M - foot) / 17.7).floor().max(1.) as u8;
        if !note.rest.is_empty() {
            v.lines(&note.rest, M, 58., at.room(), BODY, lines)
        }
        v.text(
            &note.due,
            M,
            at.foot() - 6.,
            at.room(),
            (LABEL, 1),
            v.quiet(),
        )
    }
    /// The button for a new note.
    fn add(at: &Plan) -> Box4 {
        if at.small() {
            (at.right() - 32., at.foot() - 28., 32., 32.)
        } else {
            (at.right() - 28., 10., 28., 28.)
        }
    }
}
impl Part for Notes {
    fn feed(&mut self, s: &Sources, _: &Plan) -> bool {
        let today = s.today();
        let mut list: Vec<_> = s
            .entries
            .iter()
            .filter(|e| !e.done && e.timer_ms == 0)
            .take(40)
            .map(|e| {
                let title = first_line(&e.body);
                let rest = e.body.split_once(title).map_or("", |(_, rest)| rest);
                Note {
                    id: e.id,
                    title: title.to_owned(),
                    // As much as the largest page could hold.
                    rest: rest.trim().chars().take(1200).collect(),
                    due: if e.due > s.ms {
                        when::due_text(e.due, today, s.prefs).1
                    } else {
                        String::new()
                    },
                }
            })
            .collect();
        list.retain(|n| !n.title.is_empty());
        let changed = list != self.list || today != self.today;
        (self.list, self.today) = (list, today);
        changed
    }
    fn due(&self, s: &Sources, _: &Plan) -> f64 {
        if self.list.iter().all(|n| n.due.is_empty()) {
            return f64::INFINITY;
        }
        // Tomorrow is today once the day turns.
        86_400.
            - f64::from(s.now.wHour) * 3600.
            - f64::from(s.now.wMinute) * 60.
            - f64::from(s.now.wSecond)
    }
    fn spots(&self, at: &Plan, out: &mut Vec<Spot>) {
        out.push(Spot {
            action: Action::NewNote,
            at: Self::add(at),
        });
        if at.face != CARD {
            let (top, step, count) = self.rows(at);
            out.extend(self.list.iter().take(count).enumerate().map(|(i, n)| Spot {
                action: Action::Note(n.id),
                at: (8., top + step * i as f32, at.w - 16., step),
            }))
        } else if let Some(n) = self.page() {
            out.push(Spot {
                action: Action::Note(n.id),
                at: (0., 0., at.w, at.h),
            })
        }
        out.push(Spot {
            action: Action::Open,
            at: (0., 0., at.w, at.h),
        })
    }
    fn called(&self, action: Action) -> Option<String> {
        let Action::Note(id) = action else {
            return None;
        };
        let note = self.list.iter().find(|n| n.id == id)?;
        Some(note.title.clone())
    }
    fn draw(&self, v: &View) {
        if self.list.is_empty() {
            v.empty(Glyph::Memo, "No notes yet", "Click + to write one");
        } else if v.at.face == CARD {
            self.card(v)
        } else {
            self.list(v)
        }
        v.round(Action::NewNote, Glyph::Plus, false)
    }
    fn natural(&self, at: &Plan) -> f32 {
        match (self.list.len(), at.face) {
            (0, _) => 164.,
            (n, 0) => 52. + n.min(8) as f32 * ROW,
            _ => at.h,
        }
    }
    fn glance(&self) -> Glance {
        let first = self.list.first();
        Glance {
            label: match self.list.len() {
                0 => String::new(),
                1 => "1 note".into(),
                n => format!("{n} notes"),
            },
            figure: String::new(),
            words: first.map_or_else(|| "No notes yet".into(), |n| n.title.clone()),
            picture: Picture::Mark(Glyph::Memo),
            action: first.map_or(Action::NewNote, |n| Action::Note(n.id)),
        }
    }
}
