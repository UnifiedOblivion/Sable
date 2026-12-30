//! One request takes the space of the list while it is being read. Close
//! stays first. A long request offers both answers only on its last page.
use super::*;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Review {
    Cancel,
    Back,
    Next,
    Deny,
    Confirm,
}
impl Review {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cancel => "Close",
            Self::Back => "Back",
            Self::Next => "Next",
            Self::Deny => "Deny",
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
    project_in_header: bool,
    pub width: f32,
    rows: usize,
    page: usize,
    pages: usize,
    reading: Reading,
    wheel: f32,
    delay: Duration,
}

#[derive(Clone, Copy)]
enum Reading {
    Unpainted,
    Until(Instant),
    Ready,
}

impl Island {
    /// A partially opened panel can still clip the last lines of the page.
    pub fn review_painted(&mut self, now: Instant) {
        if self.agents.approval.is_none()
            || self.state != State::Expanded
            || self.tab != 3
            || !self.views.settled()
            || self.views.aim() != self.state
            || !self.tabs.settled()
            || self.tabs.aim() != self.tab
        {
            return;
        }
        let (w, h) = self.target();
        if self.size.0.x + 0.5 >= w && self.size.1.x + 0.5 >= h {
            if let Some(card) = &mut self.agents.approval {
                card.painted(now);
            }
        }
    }
}

const GAP: f32 = 12.;
const TOP: f32 = 39.;
const FALLBACK: &str = "Couldn’t show all of it here. Review it in its own app.";

impl Approval {
    fn header_room(width: f32, paged: bool) -> f32 {
        width - if paged { 138. } else { 56. }
    }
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
                        // An invisible instruction or a directional mark
                        // can change the meaning of the text on screen.
                        || matches!(ch,
                            '\u{00ad}' | '\u{034f}' | '\u{061c}' | '\u{115f}'..='\u{1160}'
                            | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                            | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}'
                            | '\u{feff}' | '\u{ffa0}' | '\u{fff9}'..='\u{fffb}' | '\u{1bca0}'..='\u{1bca3}'
                            | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
                })
        };
        let prompt = session.pending_prompt.as_deref().unwrap_or("");
        let mut words = String::new();
        let mut project_in_header = false;
        let body = if prompt.len() <= 1000
            && valid(prompt)
            && valid(&session.project)
            && session.project.len() <= 4096
        {
            let text = format!("{}\n\n{prompt}", session.project);
            words = format!("{who}\n{text}");
            // Use the header only when it can show the complete project
            // alongside the harness and, for longer requests, the page count.
            let body_width = width - 2. * GAP - 5.;
            let body = Paragraph::new(r, prompt, body_width);
            let agent = r.measure(who, 13.5, 1);
            let project = r.measure(&session.project, 12.5, 0);
            project_in_header = !session.project.contains(['\r', '\n', '\t'])
                && agent > 0.
                && project > 0.
                && body.as_ref().is_some_and(|p| {
                    agent + 10. + project + 2. <= Self::header_room(width, p.lines > rows)
                });
            if project_in_header {
                body
            } else {
                Paragraph::new(r, &text, body_width)
            }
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
            project_in_header,
            width,
            rows,
            page: 0,
            pages,
            reading: Reading::Unpainted,
            wheel: 0.,
            delay,
        }
    }
    /// Progress, timestamps and the list of helpers can all change while
    /// the same person is reading the same question.
    pub fn same_request(seen: &AgentSession, row: &AgentSession, now: u64) -> bool {
        seen.id == row.id
            && seen.harness == row.harness
            && seen.host == row.host
            && seen.request().is_some()
            && seen.request() == row.request()
            && seen.pending_prompt == row.pending_prompt
            && seen.project == row.project
            && row.expires() > now
    }
    pub fn current(&self, rows: &[AgentSession], now: u64) -> bool {
        rows.iter()
            .any(|row| Self::same_request(&self.session, row, now))
    }
    pub fn height(&self) -> f32 {
        TOP + Paragraph::STEP * self.rows as f32 + 48.
    }
    pub fn buttons(&self) -> impl Iterator<Item = (Review, (f32, f32, f32, f32))> {
        let y = self.height() - 39.;
        let last = self.page + 1 == self.pages;
        // Spend more of the narrow Side panel on the longer labels.
        let gap = 4.;
        let share = ((self.width - 2. * GAP - 3. * gap) / 4.).min(84.);
        let right = self.width - GAP;
        let end = right - share - 10.;
        let deny = end - gap - (share - 4.);
        let back = deny - gap - (share - 8.);
        [
            Some((Review::Cancel, (GAP, y, share + 2., 28.))),
            (self.page > 0).then_some((Review::Back, (back, y, share - 8., 28.))),
            self.body.is_some().then_some((
                if last { Review::Deny } else { Review::Next },
                (deny, y, share - 4., 28.),
            )),
            (last && self.body.is_some()).then_some((Review::Confirm, (end, y, share + 10., 28.))),
        ]
        .into_iter()
        .flatten()
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<Review> {
        self.buttons()
            .find(|(_, b)| panel::within(*b, x, y))
            .map(|(k, _)| k)
    }
    /// Discard momentum during the reading interval. Partial touchpad
    /// reports on a new page must add up to a whole wheel step.
    pub fn wheel(&mut self, notches: f32) -> bool {
        if !matches!(self.reading, Reading::Ready) {
            return false;
        }
        self.wheel += notches;
        if self.wheel.abs() < 1. - 0.00001 {
            return false;
        }
        let forward = self.wheel < 0.;
        self.wheel = 0.;
        let before = self.page;
        self.turn(forward);
        self.page != before
    }
    pub fn turn(&mut self, forward: bool) {
        if forward && !self.enabled(Review::Next) {
            return;
        }
        let next = if forward {
            (self.page + 1).min(self.pages - 1)
        } else {
            self.page.saturating_sub(1)
        };
        if next != self.page {
            self.page = next;
            self.reading = Reading::Unpainted;
            self.wheel = 0.;
        }
    }
    /// Only a successfully submitted frame starts the clock. Repaints
    /// leave it running. Every route forward goes through turn.
    pub fn painted(&mut self, now: Instant) {
        if self.body.is_some() && matches!(self.reading, Reading::Unpainted) {
            self.reading = Reading::Until(now + self.delay);
        }
    }
    pub fn deadline(&self) -> Option<Instant> {
        match self.reading {
            Reading::Until(at) => Some(at),
            _ => None,
        }
    }
    /// Change hit handling, paint and the accessibility tree together,
    /// once, on the first clock tick after the double-click interval.
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.deadline().is_some_and(|at| now >= at) {
            self.reading = Reading::Ready;
            return true;
        }
        false
    }
    pub fn enabled(&self, action: Review) -> bool {
        let ready = matches!(self.reading, Reading::Ready);
        match action {
            Review::Cancel | Review::Back => true,
            Review::Next => ready && self.page + 1 < self.pages,
            Review::Confirm | Review::Deny => ready && self.page + 1 == self.pages,
        }
    }
    pub fn opacity(&self, action: Review) -> f32 {
        if self.enabled(action) {
            1.
        } else {
            0.42
        }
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
        c.brand(Agents::brand(&self.session), x + GAP, y + 9., 22.);
        let who = self.session.harness.label();
        let room = Self::header_room(w, self.pages > 1);
        let start = c.measure(who, 13.5, 1) + 10.;
        c.text(who, x + 42., y + 20., room, 13.5, 1, WHITE);
        if self.project_in_header || self.page > 0 && room - start >= 36. {
            c.text(
                if self.project_in_header {
                    &self.session.project
                } else {
                    self.session.project_name()
                },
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
    fn request() -> AgentSession {
        AgentSession {
            id: "question".into(),
            state: AgentStatus::Waiting,
            approval_id: Some("request".into()),
            project: "Studio".into(),
            pending_prompt: Some("Read the next line.\n".repeat(32)),
            ..Default::default()
        }
    }
    #[test]
    fn third_a_short_project_leaves_all_the_lines_for_the_request() {
        let (r, _) = headless(16, 16).unwrap();
        for (width, rows) in [(420., 5), (264., 10)] {
            let mut row = request();
            let prompt = vec!["a line"; rows].join("\n");
            row.pending_prompt = Some(prompt.clone());
            let card = Approval::new(&r, row.clone(), width, rows, Duration::ZERO);
            assert_eq!(card.pages, 1);
            assert!(card.words.ends_with(&format!("Studio\n\n{prompt}")));
            for project in ["Studio\nProject".to_owned(), "Project name ".repeat(15)] {
                row.project = project;
                let card = Approval::new(&r, row.clone(), width, rows, Duration::ZERO);
                assert!(card.pages > 1 && card.words.contains(&row.project));
            }
        }
    }
    #[test]
    fn third_invisible_controls_in_an_approval_reason_are_blocked() {
        let (r, _) = headless(16, 16).unwrap();
        for ch in ('\u{1d173}'..='\u{1d17a}')
            .chain('\u{1bca0}'..='\u{1bca3}')
            .chain('\u{fff9}'..='\u{fffb}')
        {
            let mut row = request();
            row.pending_prompt = Some(format!("cargo test\n\nBuild {ch}now?"));
            let card = Approval::new(&r, row, 420., 5, Duration::ZERO);
            assert!(
                card.body.is_none() && card.words.ends_with(FALLBACK),
                "{ch:?}"
            );
        }
    }
    #[test]
    fn second_invisible_text_in_the_prompt_or_project_blocks_both_answers() {
        let (r, _) = headless(16, 16).unwrap();
        for (start, end) in [
            (0x00ad, 0x00ad),
            (0x034f, 0x034f),
            (0x061c, 0x061c),
            (0x115f, 0x1160),
            (0x180b, 0x180f),
            (0x200b, 0x200f),
            (0x2028, 0x202e),
            (0x2060, 0x206f),
            (0x2800, 0x2800),
            (0x3164, 0x3164),
            (0xfe00, 0xfe0f),
            (0xfeff, 0xfeff),
            (0xffa0, 0xffa0),
            (0xe0000, 0xe0fff),
        ] {
            for ch in (start..=end).filter_map(char::from_u32) {
                for project in [false, true] {
                    let mut row = request();
                    let text = format!("copy {ch}2 > 1{ch} end");
                    if project {
                        row.project = text;
                    } else {
                        row.pending_prompt = Some(text);
                    }
                    let card = Approval::new(&r, row, 420., 5, Duration::ZERO);
                    assert!(
                        card.body.is_none() && card.words.ends_with(FALLBACK),
                        "{ch:?}"
                    );
                    assert_eq!(card.buttons().count(), 1);
                    assert!(!card.enabled(Review::Confirm) && !card.enabled(Review::Deny));
                }
            }
        }
    }
    #[test]
    fn second_a_page_must_be_painted_before_advancing() {
        let (r, _) = headless(16, 16).unwrap();
        let mut card = Approval::new(&r, request(), 420., 5, Duration::from_millis(500));
        for _ in 0..32 {
            card.turn(true);
        }
        assert_eq!(card.page, 0);
        assert!(!card.tick(Instant::now() + Duration::from_secs(60)));
        assert!(!card.enabled(Review::Confirm) && !card.enabled(Review::Deny));
        let now = Instant::now();
        card.painted(now);
        for _ in 0..12 {
            assert!(!card.wheel(-4. / 120.));
        }
        assert!(card.tick(now + Duration::from_millis(500)));
        for _ in 0..29 {
            assert!(!card.wheel(-4. / 120.));
        }
        assert_eq!(card.page, 0);
        assert!(card.wheel(-4. / 120.));
        assert_eq!(card.page, 1);
        assert!(!card.wheel(-3.));
        assert_eq!(card.page, 1);
        assert!(card.deadline().is_none());
        card.painted(now);
        assert!(card.tick(now + Duration::from_millis(500)));
        assert!(card.wheel(3.));
        assert_eq!(card.page, 0);
    }
    #[test]
    fn second_next_never_occupies_the_approve_button() {
        let (r, _) = headless(16, 16).unwrap();
        for width in [220., 264., 420.] {
            let mut card = Approval::new(&r, request(), width, 5, Duration::ZERO);
            let next = card.buttons().find(|(k, _)| *k == Review::Next).unwrap().1;
            card.page = card.pages - 1;
            let deny = card.buttons().find(|(k, _)| *k == Review::Deny).unwrap().1;
            let yes = card
                .buttons()
                .find(|(k, _)| *k == Review::Confirm)
                .unwrap()
                .1;
            assert_eq!(next, deny);
            assert!(next.0 + next.2 < yes.0);
            assert_eq!(card.buttons().next().unwrap().0.label(), "Close");
        }
    }
    #[test]
    fn direct_review_survives_progress_but_not_a_different_request() {
        let (r, _) = headless(16, 16).unwrap();
        let mut row = AgentSession {
            id: "main".into(),
            state: AgentStatus::Waiting,
            project: "Studio".into(),
            updated_at: 10,
            approval_id: Some("request".into()),
            pending_prompt: Some("Build the index".into()),
            ..Default::default()
        };
        let review = Approval::new(&r, row.clone(), 420., 5, Duration::ZERO);
        row.updated_at += 60;
        row.activity = "Checking".into();
        row.children.push(Default::default());
        let matches = |row| review.current(&[row], 620);
        assert!(matches(row.clone()));
        assert!(!matches(AgentSession {
            approval_id: Some("new".into()),
            ..row.clone()
        }));
        assert!(!matches(AgentSession {
            pending_prompt: Some("Replace the index".into()),
            ..row.clone()
        }));
        assert!(!matches(AgentSession {
            project: "Elsewhere".into(),
            ..row.clone()
        }));
        assert!(!matches(AgentSession {
            id: "other".into(),
            ..row.clone()
        }));
        assert!(!matches(AgentSession {
            state: AgentStatus::Completed,
            ..row
        }));
    }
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
        assert!(!a.enabled(Review::Confirm));
        assert!(!a.enabled(Review::Deny));
        assert!(a
            .buttons()
            .all(|(k, _)| !matches!(k, Review::Deny | Review::Confirm)));
        let mut now = Instant::now();
        for page in 1..a.pages {
            assert!(a.deadline().is_none());
            a.painted(now);
            now += delay;
            a.painted(now);
            assert!(!a.tick(now - Duration::from_millis(1)));
            a.turn(true);
            assert_eq!(a.page, page - 1);
            assert!(a.tick(now));
            a.turn(true);
            assert_eq!(a.page, page);
        }
        assert!(a.deadline().is_none());
        a.painted(now);
        let deadline = a.deadline().unwrap();
        assert!(!a.tick(deadline - Duration::from_millis(1)));
        assert!(!a.enabled(Review::Confirm));
        assert!(!a.enabled(Review::Deny));
        assert!(a.opacity(Review::Confirm) < 1.);
        assert!(a.tick(deadline));
        assert!(!a.tick(deadline));
        assert!(a.enabled(Review::Confirm) && a.enabled(Review::Deny));
        assert_eq!(a.opacity(Review::Confirm), 1.);
        let mut end = 0.;
        for (key, (x, y, w, h)) in a.buttons() {
            assert!(x >= end && x + w <= a.width);
            assert_eq!(a.hit(x + w / 2., y + h / 2.), Some(key));
            end = x + w;
        }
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
        assert!(!blocked.enabled(Review::Confirm) && !blocked.enabled(Review::Deny));
    }
}
