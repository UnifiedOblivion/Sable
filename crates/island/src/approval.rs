//! One request takes the space of the list while it is being read. Cancel
//! stays first. A long request offers approval only on its last page.
use super::*;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Review {
    Cancel,
    Back,
    Next,
    Confirm,
}
impl Review {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cancel => "Cancel",
            Self::Back => "Back",
            Self::Next => "Next",
            Self::Confirm => "Approve",
        }
    }
    pub fn name(self) -> &'static str {
        if self == Self::Confirm {
            "Confirm approval"
        } else {
            self.label()
        }
    }
}
pub struct Approval {
    pub session: AgentSession,
    pub words: String,
    body: Option<Paragraph>,
    pub width: f32,
    rows: usize,
    page: usize,
    pages: usize,
    ready: Instant,
    delay: Duration,
}

const GAP: f32 = 12.;
const TOP: f32 = 39.;
const FALLBACK: &str = "Couldn’t show all of it here. Review it in its own app.";

impl Approval {
    pub fn new(
        r: &Renderer,
        session: AgentSession,
        width: f32,
        rows: usize,
        delay: Duration,
    ) -> Self {
        let who = session.harness.label();
        let valid = |t: &str| {
            !t.trim().is_empty()
                && !t.chars().any(|ch| {
                    ch.is_control() && !matches!(ch, '\n' | '\r' | '\t')
                        || matches!(ch, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                })
        };
        let prompt = session.pending_prompt.as_deref().unwrap_or("");
        let mut words = String::new();
        let body = if prompt.len() <= 1000
            && valid(prompt)
            && valid(&session.project)
            && session.project.len() <= 4096
        {
            let text = format!("{}\n\n{prompt}", session.project);
            words = format!("{who}\n{text}");
            Paragraph::new(r, &text, width - 2. * GAP - 5.)
        } else {
            None
        };
        if body.is_none() {
            words = format!("{who}. {FALLBACK}");
        }
        let pages = body.as_ref().map_or(1, |p| p.lines.div_ceil(rows));
        Self {
            session,
            words,
            body,
            width,
            rows,
            page: 0,
            pages,
            ready: Instant::now() + delay,
            delay,
        }
    }
    pub fn current(&self, rows: &[AgentSession], now: u64) -> bool {
        self.session.request().is_some()
            && self.session.expires() > now
            && rows.contains(&self.session)
    }
    pub fn height(&self) -> f32 {
        TOP + Paragraph::STEP * self.rows as f32 + 48.
    }
    pub fn buttons(&self) -> impl Iterator<Item = (Review, (f32, f32, f32, f32))> {
        let y = self.height() - 39.;
        let yes = if self.page + 1 < self.pages {
            Review::Next
        } else {
            Review::Confirm
        };
        let wide = (self.width - 2. * GAP - 12.).min(264.);
        let third = wide / 3.;
        let right = self.width - GAP;
        [
            Some((Review::Cancel, (GAP, y, third, 28.))),
            (self.page > 0)
                .then_some((Review::Back, (right - 2. * third - 6., y, third - 6., 28.))),
            self.body
                .is_some()
                .then_some((yes, (right - third - 6., y, third + 6., 28.))),
        ]
        .into_iter()
        .flatten()
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<Review> {
        self.buttons()
            .find(|(_, b)| panel::within(*b, x, y))
            .map(|(k, _)| k)
    }
    pub fn turn(&mut self, forward: bool) {
        let next = if forward {
            (self.page + 1).min(self.pages - 1)
        } else {
            self.page.saturating_sub(1)
        };
        if next != self.page {
            self.page = next;
            self.ready = Instant::now() + self.delay;
        }
    }
    pub fn can_confirm(&self, now: Instant) -> bool {
        self.body.is_some() && self.page + 1 == self.pages && now >= self.ready
    }
    pub fn draw(&self, c: &Canvas, p: Palette, x: f32, y: f32) {
        let (w, h) = (self.width, self.height());
        let r = c.pill(24.);
        c.fill(x, y, w, h, r, WHITE, 0.055);
        c.ring(
            x,
            y,
            w,
            h,
            r,
            WHITE,
            if p.contrast { 0.85 } else { 0.14 },
            c.px,
        );
        c.brand(self.session.harness.into(), x + GAP, y + 9., 22.);
        let who = self.session.harness.label();
        let room = w - if self.pages > 1 { 112. } else { 56. };
        let start = c.measure(who, 13.5, 1) + 10.;
        c.text(who, x + 42., y + 20., room, 13.5, 1, WHITE);
        if self.page > 0 && room - start >= 36. {
            c.text(
                self.session.project_name(),
                x + 42. + start,
                y + 20.,
                room - start,
                12.5,
                0,
                p.secondary_ink(),
            );
        }
        if self.pages > 1 {
            let place = format!("{} / {}", self.page + 1, self.pages);
            c.text_right(&place, x + w - 88., y + 20., 76., 12., 1, p.secondary_ink());
        }
        let height = self.rows as f32 * Paragraph::STEP;
        let at = y + TOP;
        if let Some(body) = &self.body {
            let _clip = c.clip_scope(x + GAP - 2., at, w - GAP * 2. + 2., height);
            body.draw(c, x + GAP, at, self.page * self.rows);
            if self.pages > 1 {
                let thumb = (height / self.pages as f32).max(10.);
                let top = (height - thumb) * self.page as f32 / (self.pages - 1) as f32;
                c.fill(x + w - GAP - 3., at + top, 3., thumb, 1.5, WHITE, 0.46)
            }
        } else {
            c.excerpt(FALLBACK, x + GAP, at + 10., w - GAP * 2., 13., 4, WHITE)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_whole_request_and_an_independent_press_are_required() {
        let (r, _) = headless(16, 16).unwrap();
        let session = AgentSession {
            state: AgentStatus::Waiting,
            project: "Studio".into(),
            updated_at: 10,
            pending_prompt: Some(format!("First\n{}\nLast", "M".repeat(950))),
            approval_id: Some("approval".into()),
            ..Default::default()
        };
        let delay = Duration::from_millis(500);
        let mut a = Approval::new(&r, session.clone(), 220., 5, delay);
        assert!(a.pages > 5);
        assert!(a.words.ends_with("Last"));
        assert!(!a.can_confirm(Instant::now() + delay));
        for _ in 1..a.pages {
            a.turn(true);
        }
        assert!(!a.can_confirm(Instant::now()));
        assert!(a.can_confirm(Instant::now() + delay));
        let rows = std::slice::from_ref(&session);
        assert!(a.current(rows, 609));
        assert!(!a.current(rows, 610));
        assert!(!a.current(&[], 10));
        let mut changed = session;
        changed.pending_prompt = Some("Another request".into());
        assert!(!a.current(std::slice::from_ref(&changed), 10));
        changed.pending_prompt = Some("cut\0off".into());
        let blocked = Approval::new(&r, changed, 220., 5, delay);
        assert_eq!(blocked.buttons().count(), 1);
        assert!(!blocked.can_confirm(Instant::now() + delay));
    }
}
