//! The coding agents at work: a list, or a grid of their lights. The one
//! that waits for an answer comes first.
use super::*;

const GRID: usize = 1;
const ROW: f32 = 44.;

#[derive(Clone, PartialEq)]
struct Row {
    /// Its place in the shell's own list, which is what a click names.
    index: usize,
    title: String,
    under: String,
    state: AgentStatus,
}
impl Row {
    fn session(index: usize, a: &AgentSession) -> Self {
        // One widget tile opens one session. When only the children work,
        // name the child whose light it carries instead of the idle parent.
        let (title, state, activity) = match a.main_signal() {
            Some(state) => (a.heading(), state, a.activity.as_str()),
            None => {
                let kid = a.children.iter().find(|c| c.state == AgentStatus::Working);
                let title = kid.map_or("", |c| c.title.as_str());
                (
                    if title.is_empty() { "Sub-agent" } else { title },
                    AgentStatus::Working,
                    kid.map_or("", |c| c.activity.as_str()),
                )
            }
        };
        let step = if activity.is_empty() || state != AgentStatus::Working {
            word(state)
        } else {
            activity
        };
        Self {
            index,
            title: first_line(title).to_owned(),
            under: match a.project_name() {
                "" => step.to_owned(),
                name => format!("{name}  ·  {step}"),
            },
            state,
        }
    }
}
#[derive(Default)]
pub struct Agents {
    /// None while the user has agents switched off.
    rows: Option<Vec<Row>>,
    /// How many wait, and how many work.
    count: (usize, usize),
    style: Option<SignalStyle>,
}
fn rank(state: AgentStatus) -> u8 {
    match state {
        AgentStatus::Waiting => 0,
        AgentStatus::Error => 1,
        AgentStatus::Working => 2,
        AgentStatus::Completed => 3,
    }
}
fn word(state: AgentStatus) -> &'static str {
    match state {
        AgentStatus::Waiting => "Waiting for you",
        AgentStatus::Error => "Stopped",
        AgentStatus::Working => "Working",
        AgentStatus::Completed => "Done",
    }
}
impl Agents {
    fn signal(&self, v: &View, (x, y, size): (f32, f32, f32), state: AgentStatus) {
        let Some(style) = self.style else {
            return;
        };
        // Only the ones at work and the ones that wait have a light to run.
        let time = v
            .phase
            .filter(|_| matches!(state, AgentStatus::Working | AgentStatus::Waiting));
        v.c.signal(x, y, size, Signal::agent(state), time, 0.7, style)
    }
    /// The rows of the list: where the first stands, how tall each is and
    /// how many there is room for.
    fn rows(&self, at: &Plan) -> (f32, f32, usize) {
        let count = self.rows.as_ref().map_or(0, Vec::len);
        if at.large() {
            (44., ROW, count.min(((at.h - 52.) / ROW) as usize))
        } else {
            (14., 46., count.min(3))
        }
    }
    /// The tiles of the grid, across and down.
    fn tiles(at: &Plan) -> (usize, usize) {
        match at.size {
            WidgetSize::Small => (2, 2),
            WidgetSize::Medium => (3, 2),
            WidgetSize::Large => (3, 3),
        }
    }
    fn tile(at: &Plan, i: usize) -> Box4 {
        let (cols, rows) = Self::tiles(at);
        let gap = 8.;
        let inset = 12.;
        let w = (at.w - 2. * inset - gap * (cols - 1) as f32) / cols as f32;
        let h = (at.h - 2. * inset - gap * (rows - 1) as f32) / rows as f32;
        (
            inset + (i % cols) as f32 * (w + gap),
            inset + (i / cols) as f32 * (h + gap),
            w,
            h,
        )
    }
    fn small(&self, v: &View, rows: &[Row]) {
        let (at, first) = (v.at, &rows[0]);
        self.signal(v, (M, M, 36.), first.state);
        let more = rows.len() - 1;
        if more > 0 {
            let right = at.right();
            v.right(
                &Count::more(more),
                right,
                34.,
                40.,
                (HEAD, 1 | TABULAR),
                v.quiet(),
            )
        }
        v.text(word(first.state), M, 72., at.room(), (LABEL, 1), v.quiet());
        v.lines(&first.title, M, 98., at.room(), BODY, 3)
    }
    fn list(&self, v: &View, rows: &[Row]) {
        let at = v.at;
        if at.small() {
            return self.small(v, rows);
        }
        if at.large() {
            v.text("Agents", M, 24., 120., (17., 1), WHITE);
            let (count, what) = match self.count {
                (0, 0) => (0, ""),
                (0, n) => (n, "working"),
                (n, _) => (n, "waiting"),
            };
            if count > 0 {
                let right = at.right();
                let wide = v.wide(what, (LABEL, 1)) + 1.;
                v.right(what, right, 24., wide, (LABEL, 1), v.quiet());
                let n = Count::new(count);
                v.right(&n, right - wide - 4., 24., 30., (LABEL, 1), v.quiet())
            }
        }
        let (top, step, count) = self.rows(&at);
        for (i, row) in rows.iter().take(count).enumerate() {
            let y = top + step * i as f32;
            let action = Action::Agent(row.index as u8);
            v.lit(action, (8., y, at.w - 16., step), v.inner(8.).min(12.));
            self.signal(v, (M, y + (step - 26.) / 2., 26.), row.state);
            let (x, w) = (54., at.right() - 54.);
            v.text(&row.title, x, y + step / 2. - 8., w, (BODY, 1), WHITE);
            v.text(&row.under, x, y + step / 2. + 9., w, (TINY, 1), v.quiet())
        }
    }
    fn grid(&self, v: &View, rows: &[Row]) {
        let at = v.at;
        let (cols, lines) = Self::tiles(&at);
        let r = v.inner(12.).max(8.);
        for i in 0..cols * lines {
            let (x, y, w, h) = Self::tile(&at, i);
            let Some(row) = rows.get(i) else {
                // A seat nobody has taken.
                v.c.fill(x, y, w, h, r, WHITE, 0.03);
                continue;
            };
            v.plate((x, y, w, h), r);
            v.lit(Action::Agent(row.index as u8), (x, y, w, h), r);
            if at.small() {
                let size = 36.;
                self.signal(
                    v,
                    (x + (w - size) / 2., y + (h - size) / 2., size),
                    row.state,
                );
                continue;
            }
            let (x, w) = (x + 8., w - 14.);
            if at.large() {
                // The tiles of a card are lower than those of a widget.
                let size = if h < 96. { 26. } else { 32. };
                self.signal(v, (x, y + 7., size), row.state);
                v.lines(&row.title, x, y + h - 45., w, TINY, 2);
                let y = y + h - 12.;
                v.text(word(row.state), x, y, w, (TINY, 1), v.quiet())
            } else {
                self.signal(v, (x, y + 6., 24.), row.state);
                v.lines(&row.title, x, y + 40., w, TINY, 2)
            }
        }
    }
}
impl Part for Agents {
    fn feed(&mut self, s: &Sources, _: &Plan) -> bool {
        let style = SignalStyle::from_prefs(s.prefs, s.prefs.accent.ramp().live);
        self.style = Some(style);
        let rows = s.agents.map(|list| {
            let mut rows: Vec<_> = list
                .iter()
                .enumerate()
                .take(usize::from(u8::MAX))
                .map(|(index, a)| Row::session(index, a))
                .collect();
            rows.sort_by_key(|r| rank(r.state));
            rows
        });
        let of = |state| {
            s.agents
                .unwrap_or_default()
                .iter()
                .take(usize::from(u8::MAX))
                .map(|a| a.agent_count(state))
                .sum()
        };
        let count = (of(AgentStatus::Waiting), of(AgentStatus::Working));
        let changed = rows != self.rows || self.count != count;
        self.count = count;
        self.rows = rows;
        changed
    }
    fn spots(&self, at: &Plan, out: &mut Vec<Spot>) {
        if let Some(rows) = self.rows.as_ref().filter(|r| !r.is_empty()) {
            let boxes: Vec<_> = if at.face == GRID {
                let (cols, lines) = Self::tiles(at);
                (0..rows.len().min(cols * lines))
                    .map(|i| Self::tile(at, i))
                    .collect()
            } else if at.small() {
                vec![(0., 0., at.w, at.h)]
            } else {
                let (top, step, count) = self.rows(at);
                (0..count)
                    .map(|i| (8., top + step * i as f32, at.w - 16., step))
                    .collect()
            };
            out.extend(boxes.into_iter().zip(rows).map(|(at, row)| Spot {
                action: Action::Agent(row.index as u8),
                at,
            }))
        }
        out.push(Spot {
            action: Action::Open,
            at: (0., 0., at.w, at.h),
        })
    }
    fn called(&self, action: Action) -> Option<String> {
        let Action::Agent(i) = action else {
            return None;
        };
        let row = self
            .rows
            .as_ref()?
            .iter()
            .find(|r| r.index == usize::from(i))?;
        Some(format!("{}, {}", row.title, word(row.state)))
    }
    fn lights(&self) -> (bool, bool) {
        (self.count != (0, 0), false)
    }
    fn draw(&self, v: &View) {
        match &self.rows {
            None => v.empty(
                Glyph::Agents,
                "Agents are off",
                "Turn them on in Agents settings",
            ),
            Some(rows) if rows.is_empty() => v.empty(
                Glyph::Agents,
                "No agents running",
                "Start one and it shows here",
            ),
            Some(rows) if v.at.face == GRID => self.grid(v, rows),
            Some(rows) => self.list(v, rows),
        }
    }
    fn natural(&self, at: &Plan) -> f32 {
        match (&self.rows, at.face) {
            (Some(rows), 0) if !rows.is_empty() => 52. + rows.len().min(6) as f32 * ROW,
            (Some(rows), _) if !rows.is_empty() => at.w,
            _ => 164.,
        }
    }
    fn glance(&self) -> Glance {
        let first = self.rows.as_ref().and_then(|r| r.first());
        let say = |words: &str| Glance {
            label: String::new(),
            figure: String::new(),
            words: words.into(),
            picture: Picture::Mark(Glyph::Agents),
            action: Action::Open,
        };
        match (first, &self.rows) {
            (Some(row), Some(rows)) => Glance {
                label: word(row.state).into(),
                figure: String::new(),
                words: match rows.len() - 1 {
                    0 => row.title.clone(),
                    n => format!("{}, and {n} more", row.title),
                },
                picture: Picture::Mark(Glyph::Agents),
                action: Action::Agent(row.index as u8),
            },
            (_, None) => say("Agents are off"),
            _ => say("No agents running"),
        }
    }
}

#[test]
fn widget_shows_the_active_child_and_opens_its_session() {
    let mut session = AgentSession {
        state: AgentStatus::Working,
        main_state: Some(AgentStatus::Completed),
        title: "Main".into(),
        activity: "Running a sub-agent".into(),
        children: vec![AgentChild {
            title: "Helper".into(),
            activity: "Thinking".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let row = Row::session(3, &session);
    assert_eq!(row.index, 3);
    assert_eq!(row.title, "Helper");
    assert_eq!(row.under, "Thinking");
    session.main_state = Some(AgentStatus::Working);
    assert_eq!(Row::session(3, &session).title, "Main");
    session.main_state = Some(AgentStatus::Error);
    assert_eq!(Row::session(3, &session).state, AgentStatus::Error);
}
