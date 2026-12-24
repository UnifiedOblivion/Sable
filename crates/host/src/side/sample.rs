//! The picture of the Side Notch in Settings. The work and the notes in it
//! are made up. How they are listed, named and drawn is the shell's own.
use super::*;
use crate::notch::sample::Still;
use platform_win::agents::Session;
use serde::{Deserialize, Serialize};

const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;
/// How many rows a view has where there is little room to show them.
const FEW: usize = 3;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Shot {
    /// The view its panel is open on. At rest it has none.
    pub view: Option<SideView>,
    #[serde(default)]
    pub few: bool,
}
/// What stands on its body, and nothing of the body: the page draws that
/// itself, so that the panel can grow out of the tab there too.
pub fn picture(
    r: &Renderer,
    p: &Preferences,
    (palette, hue): (Palette, u32),
    (shot, now_ms): (&Shot, u64),
    scale: f32,
) -> Option<Still> {
    let n = sample(r, p, (&palette, hue), shot, now_ms);
    let (x, y, w, h, _) = n.shape();
    let draw = |c: &Canvas| c.local(-x, -y, 1., || n.draw_contents(c, reading(palette), hue));
    let spots = n.signs(shot.view).enumerate().map(|(i, (sx, sy, size))| {
        // A sign that calls stands on a plate, which is a little larger.
        let half = size * 11. / MARK;
        let at = [sx - x - half, sy - y - half, 2. * half, 2. * half];
        (format!("sign{i}"), at)
    });
    Some(Still {
        spots: spots.collect(),
        image: r.snapshot(w, h, scale, draw).ok()?,
        size: (w, h),
        frames: 0,
        strips: vec![],
    })
}
impl Side {
    /// The middle and the size of each sign, in the tab or in the rows. The
    /// page moves them from the one to the other, as `carry` does.
    fn signs(&self, view: Option<SideView>) -> impl Iterator<Item = (f32, f32, f32)> + '_ {
        let rows = self.page.slots.iter().filter(|s| s.y < self.page.seen);
        let count = match view {
            None => self.items.len(),
            Some(SideView::Live) => rows.count().min(self.items.len()),
            Some(_) => 0,
        };
        (0..count.min(LIGHTS)).map(move |i| {
            if view.is_none() {
                return (self.rail_x(), self.mid + self.rail_at(i), MARK);
            }
            let top = self.crown() + HEAD + self.page.slots[i].y;
            (self.left() + SIGN, top + ROW / 2., LISTED)
        })
    }
}
/// A Side Notch that has come to rest, set as Settings has it.
fn sample(
    r: &Renderer,
    p: &Preferences,
    (palette, hue): (&Palette, u32),
    shot: &Shot,
    now_ms: u64,
) -> Side {
    let agents = p.monitor_agents && p.side_notch_agents;
    let mut sessions = if agents {
        sessions(now_ms / 1000, p.agent_activity)
    } else {
        vec![]
    };
    if shot.few {
        // With the timer after them.
        sessions.truncate(FEW - 1)
    }
    let timer = notebook::Entry {
        id: 1,
        body: "Focus".into(),
        due: now_ms + 18 * MINUTE + 24_000,
        timer_ms: 25 * MINUTE,
        ..Default::default()
    };
    let timers = std::slice::from_ref(&timer);
    let timers = if p.side_notch_timers { timers } else { &[] };
    let wide = p.side_notch_width as f32;
    let mut n = Side {
        items: items(&sessions, timers, now_ms, p.agent_approvals),
        panel: wide,
        asked: wide,
        room: wide,
        pull: Spring::new(wide),
        limit: p.side_notch_rows as usize,
        away: false,
        reveal: Spring::new(1.),
        now_ms,
        // The signs of agents at work are easy to tell at this moment.
        time: 0.42,
        ..Default::default()
    };
    n.wear(p, palette, hue, !p.fades);
    n.learn(r);
    if let Some(view) = shot.view {
        n.turn_to(view);
        n.links = match view {
            SideView::Live => vec![],
            SideView::Ask => answers(now_ms, p.side_notch_excerpts),
            SideView::Notes => views::notes(&notes(now_ms), p.clock_format),
            SideView::Tools => views::tools(),
        };
        if shot.few && view != SideView::Tools {
            n.links.truncate(FEW)
        }
        n.lack = (view == SideView::Live && !agents).then_some(Lack::Hidden);
        n.lay()
    }
    n.update(0., true);
    n
}
/// A morning's work, for the Side Notch and the Notch above it. `steps` says
/// whether each names what it is doing now.
pub fn sessions(now: u64, steps: bool) -> Vec<Session> {
    use AgentHarness::*;
    use AgentHost::{DesktopApp, T3Code, WindowsTerminal as Terminal};
    use Status::*;
    [
        (
            Waiting,
            Codex,
            Terminal,
            "Review the release notes",
            "sable",
            4,
            "May I edit the change log?",
        ),
        (
            Working,
            Claude,
            T3Code,
            "Tidy the search index",
            "sable",
            26,
            "Editing index.rs",
        ),
        (
            Working,
            Cursor,
            DesktopApp,
            "Draw the store page",
            "storefront",
            7,
            "Running a command",
        ),
        (
            Completed,
            Claude,
            Terminal,
            "Check the new icons",
            "sable",
            1,
            "",
        ),
        (
            Error,
            Codex,
            T3Code,
            "Publish the preview",
            "storefront",
            2,
            "",
        ),
    ]
    .into_iter()
    .enumerate()
    .map(
        |(i, (state, harness, host, title, project, minutes, says))| Session {
            id: format!("sample-{i}"),
            harness,
            host,
            title: title.into(),
            project: format!(r"C:\Projects\{project}"),
            state,
            started_at: now - minutes * 60,
            updated_at: now - minutes * 60,
            activity: if steps { says.into() } else { String::new() },
            pending_prompt: Some(says.into()),
            approval_id: Some("sample".into()),
            ..Default::default()
        },
    )
    .collect()
}
fn answers(now: u64, excerpts: bool) -> Vec<Link> {
    [
        (
            "When is the design review?",
            "Friday at 10 AM, in the studio.",
            12 * MINUTE,
        ),
        (
            "How far is the moon?",
            "About 239,000 miles on average. Over a month it comes as near as 226,000 miles and \
             goes as far as 252,000.",
            3 * HOUR,
        ),
        (
            "What rhymes with silver?",
            "Almost nothing. “Chilver” is one.",
            26 * HOUR,
        ),
        (
            "Convert 12 stone to kilos",
            "12 stone is 76.2 kg.",
            50 * HOUR,
        ),
    ]
    .into_iter()
    .map(|(title, detail, ago)| Link {
        title: title.into(),
        detail: if excerpts {
            detail.into()
        } else {
            String::new()
        },
        at: now - ago,
        ..Default::default()
    })
    .collect()
}
fn notes(now: u64) -> Vec<notebook::Entry> {
    let hour = now / HOUR;
    [
        ("Bring the new samples", hour + 2, true),
        ("Call the studio back", hour + 25, false),
        (
            "Color names to try: moss, slate, tin and one more",
            0,
            false,
        ),
        ("Books to return", 0, false),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (body, due, alarm))| notebook::Entry {
        // The newest first, as the notebook keeps them.
        id: 9 - i as u64,
        body: body.into(),
        due: due * HOUR,
        alarm,
        ..Default::default()
    })
    .collect()
}
