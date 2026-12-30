//! Shell-thread ownership of live agent state. Proofs never arm this monitor.
use super::*;
use platform_win::agents::{
    self as transport,
    launch::{Inventory, Task},
    Store, Watch,
};
use std::sync::Arc;
pub const CHANGED: u32 = WM_APP + 32;
pub const DISPATCHED: u32 = WM_APP + 78;
#[derive(Default)]
pub struct Monitor {
    pub watch: Option<Watch>,
    approvals: bool,
    pub t3: Option<transport::t3::Observer>,
    pub t3_status: &'static str,
    pub inventory: Inventory,
    pub(super) dispatch: Option<live::Worker<std::io::Result<&'static str>>>,
    pub draft: Option<AgentHarness>,
    pub notice: Option<(bool, String)>,
    pub enabled: Vec<AgentHarness>,
    /// A live record came from another copy of Sable: its hooks need a refresh.
    pub outdated: bool,
    pub(super) rows: Arc<[AgentSession]>,
    /// The hook records as last read, so an unchanged one is not read again.
    pub(super) records: transport::Records,
    wake: Option<u64>,
}
fn record_answer(store: &Store, session: &AgentSession, yes: bool) -> std::io::Result<()> {
    // The displayed record can also have activity hidden by preferences.
    // Validate the question against the latest unabridged row and keep
    // Store::decide's final equality and no-overwrite checks intact.
    let latest = store.get(&session.id)?;
    if !island::Approval::same_request(session, &latest, transport::seconds()) {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    store.decide(&latest, yes)
}

#[test]
fn direct_review_answers_the_current_record_only() {
    for yes in [false, true] {
        let root = std::env::temp_dir().join(transport::unique().unwrap());
        assert!(platform_win::files::allowed(&root));
        let store = Store::at(root.clone()).unwrap();
        let seen = AgentSession {
            id: "main".into(),
            state: AgentStatus::Waiting,
            project: "Studio".into(),
            updated_at: transport::seconds() - 2,
            approval_id: Some("before".into()),
            pending_prompt: Some("Build the index".into()),
            ..Default::default()
        };
        let mut current = seen.clone();
        current.updated_at += 1;
        current.activity = "Reviewing".into();
        current.children.push(Default::default());
        store
            .save(&AgentSession {
                approval_id: Some("replacement".into()),
                ..current.clone()
            })
            .unwrap();
        assert!(record_answer(&store, &seen, yes).is_err());
        store
            .save(&AgentSession {
                pending_prompt: Some("Replace the index".into()),
                ..current.clone()
            })
            .unwrap();
        assert!(record_answer(&store, &seen, yes).is_err());
        store.save(&current).unwrap();
        assert!(store.decide(&seen, yes).is_err());
        record_answer(&store, &seen, yes).unwrap();
        assert!(record_answer(&store, &seen, !yes).is_err());
        assert_eq!(
            store.snapshot(transport::seconds()).unwrap()[0].state,
            if yes {
                AgentStatus::Working
            } else {
                AgentStatus::Error
            }
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}

fn hooks_saved(h: AgentHarness, enable: bool, path: &std::path::Path) -> String {
    format!(
        "{} hooks {} in {}.{}",
        h.label(),
        if enable { "verified" } else { "removed" },
        path.display(),
        if !enable {
            ""
        } else if h == AgentHarness::Codex {
            " Review and trust the new commands in /hooks."
        } else {
            " Start a new session if your app loads hooks at startup."
        }
    )
}
/// Only T3 can say whether a hosted child is still running. A hook can
/// outlive that child or have arrived without a thread id. Two independent
/// sessions can legitimately use the same model in the same folder.
fn merge_observed(rows: &mut Vec<AgentSession>, snap: transport::t3::Snapshot, now: u64) {
    if snap.status.starts_with("Connected") {
        rows.retain(|r| {
            // Dispatch UUIDs do not have a provider prefix. Keep a launch
            // failure which the observer may never have had a run for.
            let hosted = r.host == AgentHost::T3Code
                && (r.state != AgentStatus::Error || r.main_state.is_some());
            r.source_thread.is_empty() && !hosted && !snap.native_hooks.contains(&r.id)
        });
    }
    rows.extend(snap.rows.into_iter().filter(|s| s.expires() > now));
}

#[test]
fn hosted_hooks_do_not_double_count_or_hide_another_app_in_the_same_project() {
    let now = transport::seconds();
    for harness in [AgentHarness::Codex, AgentHarness::Claude] {
        let row = |host, key| AgentSession {
            id: format!("{}-{key}", harness.slug()),
            harness,
            host,
            state: AgentStatus::Working,
            project: "C:/Work".into(),
            updated_at: now,
            via: transport::stamp(),
            ..Default::default()
        };
        let mut hooks = vec![
            row(AgentHost::T3Code, "hosted"),
            row(AgentHost::DesktopApp, "direct"),
            row(AgentHost::Orca, "orca"),
        ];
        hooks[1].via = "old".into();
        let observed = AgentSession {
            id: "t3:thread".into(),
            ..hooks[0].clone()
        };
        let connected = |rows| transport::t3::Snapshot {
            rows,
            status: "Connected · Read-only",
            native_hooks: vec![format!("{}-legacy", harness.slug())],
        };
        let mut fallback = hooks.clone();
        merge_observed(&mut fallback, Default::default(), now);
        assert_eq!(fallback, hooks);
        let mut active = hooks.clone();
        active.push(row(AgentHost::DesktopApp, "legacy"));
        let mut dispatch = hooks[0].clone();
        dispatch.id = transport::unique().unwrap();
        active.push(dispatch.clone());
        merge_observed(&mut active, connected(vec![observed.clone()]), now);
        assert_eq!(active, [hooks[1].clone(), hooks[2].clone(), observed]);
        dispatch.state = AgentStatus::Error;
        let mut failed = vec![dispatch.clone()];
        merge_observed(&mut failed, connected(vec![]), now);
        assert_eq!(failed, [dispatch]);
        merge_observed(&mut hooks, connected(vec![]), now);
        assert_eq!(hooks.len(), 2);
        assert!(hooks.iter().all(|r| r.host != AgentHost::T3Code));
    }
}
/// All that a resting Notch shows of the agents: whose mark is in its ear
/// and in what state, how many there are, and whether one has just finished.
fn in_ear(i: &Island) -> Option<(AgentStatus, AgentHost, AgentHarness, usize, bool)> {
    let first = i.agent_ear()?;
    let done = i
        .agents
        .rows
        .iter()
        .any(|s| s.state == AgentStatus::Completed && s.badge(i.agents.now));
    Some((
        first.state,
        first.host,
        first.harness,
        i.agents.badge_count(),
        done,
    ))
}
/// The state a Dock tile wears, by the Dock's own rule.
fn badge(rows: &[AgentSession], now: u64, tile: &dock::Tile) -> Option<AgentStatus> {
    rows.iter()
        .find(|s| tile.kind == ItemKind::App && s.badge(now) && s.matches(&tile.name))
        .map(|s| s.state)
}
impl App {
    pub fn monitor_agents(&mut self) {
        let active = self.bar.writable && self.bar.prefs.monitor_agents;
        if !active || self.agents.approvals != self.bar.prefs.agent_approvals {
            self.agents.watch = None;
        }
        if active && self.agents.watch.is_none() {
            self.agents.approvals = self.bar.prefs.agent_approvals;
            match Store::local().and_then(|s| {
                s.watch_with_approvals(
                    unsafe { GetCurrentThreadId() },
                    CHANGED,
                    self.agents.approvals,
                )
            }) {
                Ok(w) => self.agents.watch = Some(w),
                Err(e) => self.agents.notice = Some((false, e.to_string())),
            }
        }
        if !active || !self.bar.prefs.monitor_t3 {
            self.agents.t3 = None;
            self.agents.t3_status = "";
        } else if self.agents.t3.is_none() {
            match transport::t3::Observer::start(unsafe { GetCurrentThreadId() }, CHANGED) {
                Ok(w) => self.agents.t3 = Some(w),
                Err(e) => {
                    self.agents.t3_status = "Unavailable";
                    self.agents.notice = Some((false, e.to_string()));
                }
            }
        }
        // Both sources name the step an agent is on only while this is on.
        let steps = self.bar.prefs.agent_activity;
        if let Some(observer) = &self.agents.t3 {
            observer.follow_steps(steps)
        }
        // Hooks keep reporting while monitoring is off, so they are told as
        // long as any are set up.
        if active || !transport::hooks::installed().is_empty() {
            let _ = Store::local().and_then(|s| s.set_quiet(!steps));
        }
        self.refresh_agents();
    }
    pub fn refresh_agents(&mut self) {
        let now = transport::seconds();
        let mut rows = if self.agents.watch.is_some() {
            match Store::local().and_then(|s| s.snapshot_with(&mut self.agents.records, now)) {
                Ok(rows) => rows,
                Err(e) => {
                    if self.agents.wake.is_some_and(|t| now >= t) {
                        self.agents.wake = None;
                    }
                    self.agents.notice = Some((false, e.to_string()));
                    self.ui.dirty = true;
                    return;
                }
            }
        } else {
            vec![]
        };
        // Hooks keep the path of the copy that set them up. A record another
        // copy wrote means they still call it, and it may follow older rules.
        // Only a recent record counts: one left behind before the hooks were
        // set up again says nothing about them now.
        let mine = transport::stamp();
        let outdated = rows
            .iter()
            .any(|r| r.via != mine && now.saturating_sub(r.updated_at) < 600);
        if self.agents.outdated != outdated {
            self.agents.outdated = outdated;
            if self.ui.tab == webview_settings::AGENTS_PAGE {
                self.ui.dirty = true;
            }
        }
        if let Some(observer) = &self.agents.t3 {
            let snap = observer.snapshot();
            if self.agents.t3_status != snap.status {
                self.agents.t3_status = snap.status;
                if self.ui.tab == webview_settings::AGENTS_PAGE {
                    self.ui.dirty = true;
                }
            }
            merge_observed(&mut rows, snap, now);
        }
        for row in &mut rows {
            if !self.bar.prefs.agent_activity {
                row.activity.clear();
                for child in &mut row.children {
                    child.activity.clear();
                }
            }
            // An older hook could leave a harness message as the detail.
            if row.detail.trim_start().starts_with('<') {
                row.detail = "In progress".into()
            }
        }
        rows.sort_by(|a, b| {
            a.state
                .cmp(&b.state)
                .then(b.updated_at.cmp(&a.updated_at))
                .then(a.id.cmp(&b.id))
        });
        let asks = rows.iter().find(|s| {
            s.state == AgentStatus::Waiting
                && !self.agents.rows.iter().any(|old| {
                    old.id == s.id
                        && old.state == s.state
                        && old.approval_id == s.approval_id
                        && old.attention_key == s.attention_key
                })
        });
        if let Some(s) = asks {
            if self.bar.prefs.agent_attention_chime {
                self.cue(voice::tts::Cue::Alert);
            }
            if access::listening() {
                let name = access::agent_name(s);
                self.announce(&format!("{name} needs you"), true)
            }
        }
        // A session that was at work and has now finished or failed. One
        // seen for the first time already in that state says nothing new.
        for (state, cue) in [
            (AgentStatus::Completed, voice::tts::Cue::AgentDone),
            (AgentStatus::Error, voice::tts::Cue::AgentFailed),
        ] {
            if rows.iter().any(|s| {
                s.state == state
                    && self.agents.rows.iter().any(|old| {
                        old.id == s.id
                            && matches!(old.state, AgentStatus::Working | AgentStatus::Waiting)
                    })
            }) {
                self.cue(cue)
            }
        }
        self.agents.wake = rows.iter().map(|s| s.next_check(now)).min();
        if self.agents.rows.as_ref() != rows {
            self.agents.rows = rows.into();
            if self.ui.tab == webview_settings::AGENTS_PAGE {
                self.ui.dirty = true;
            }
        }
        self.sync_agents()
    }
    pub fn sync_agents(&mut self) {
        let now = transport::seconds();
        let current = |a: &island::Approval| {
            self.bar.writable && self.bar.prefs.agent_approvals && a.current(&self.agents.rows, now)
        };
        if self
            .side_notch
            .approval
            .as_ref()
            .is_some_and(|a| !current(a))
        {
            self.side_notch.set_approval(None);
            self.side.dirty = true;
        }
        for screen in &mut self.screens {
            if let Some((surface, i)) = &mut screen.notch {
                if i.agents.approval.as_ref().is_some_and(|a| !current(a)) {
                    i.agents.approval = None;
                    i.pressed = None;
                    surface.dirty = true;
                }
                let was = in_ear(i);
                let mut landed = false;
                let rows_changed = !Arc::ptr_eq(&i.agents.rows, &self.agents.rows);
                let badge_changed = !rows_changed
                    && i.agents.now != now
                    && i.agents
                        .rows
                        .iter()
                        .any(|s| s.badge(i.agents.now) != s.badge(now));
                let elapsed_changed = !rows_changed
                    && i.state == State::Expanded
                    && i.agents.now != now
                    && !i.agents.rows.is_empty();
                if rows_changed {
                    if matches!(
                        i.pressed,
                        Some(island::Control::Decision(..) | island::Control::FocusAgent(_))
                    ) {
                        i.pressed = None
                    }
                    if self.agents.rows.iter().any(|r| {
                        r.state == AgentStatus::Completed
                            && r.badge(now)
                            && !i.agents.rows.iter().any(|s| {
                                s.id == r.id && s.state == r.state && s.updated_at == r.updated_at
                            })
                    }) {
                        i.agents.time = 0.;
                        landed = true;
                    }
                    i.agents.rows = self.agents.rows.clone();
                    i.agents.page = i.agents.page.min(i.agents.pages() - 1);
                }
                i.agents.now = now;
                // An agent moves to its next step every second or two. At
                // rest the Notch says nothing of that, so it stays as drawn.
                surface.dirty |= if i.state == State::Rest {
                    landed || in_ear(i) != was
                } else {
                    rows_changed || badge_changed || elapsed_changed
                };
            }
            if let Some((surface, d)) = &mut screen.dock {
                // A Dock shows the state of each app's first agent, no more.
                surface.dirty |= d.apps.iter().any(|tile| {
                    badge(&d.agents, d.agent_now, tile) != badge(&self.agents.rows, now, tile)
                });
                d.agents = self.agents.rows.clone();
                d.agent_now = now;
            }
        }
        self.sync_side()
    }
    pub fn agent_clock(&mut self) {
        self.review_clock(std::time::Instant::now());
        if self.agents.rows.is_empty() {
            return;
        }
        let now = transport::seconds();
        if self.agents.wake.is_some_and(|t| now >= t) {
            self.refresh_agents();
            return;
        }
        for screen in &mut self.screens {
            if let Some((surface, i)) = &mut screen.notch {
                if i.state == State::Expanded && i.tab == 3 && i.agents.now != now {
                    surface.dirty = true;
                    i.agents.now = now
                }
            }
        }
    }
    pub(super) fn review_clock(&mut self, now: std::time::Instant) {
        if self.side_notch.unlock_review(now) {
            self.side.dirty = true;
            self.access.look_at = Some(0.);
        }
        for screen in &mut self.screens {
            if let Some((surface, i)) = &mut screen.notch {
                if i.agents.approval.as_mut().is_some_and(|a| a.tick(now)) {
                    surface.dirty = true;
                    self.access.look_at = Some(0.);
                }
            }
        }
    }
    pub fn agent_timeout(&self, timeout: f64) -> f64 {
        let next = self
            .screens
            .iter()
            .filter_map(|s| s.notch.as_ref()?.1.agents.approval.as_ref())
            .chain(self.side_notch.approval.as_ref())
            .filter_map(island::Approval::deadline)
            .min();
        let timeout = next.map_or(timeout, |at| {
            timeout.min(
                at.saturating_duration_since(std::time::Instant::now())
                    .as_secs_f64(),
            )
        });
        let Some(at) = self.agents.wake else {
            return timeout;
        };
        let timeout = timeout.min(at.saturating_sub(transport::seconds()) as f64);
        if self.screens.iter().any(|s| {
            s.notch
                .as_ref()
                .is_some_and(|(win, i)| win.shown && i.state == State::Expanded && i.tab == 3)
        }) && self.agents.rows.iter().any(|r| r.any_working())
        {
            timeout.min(1.)
        } else {
            timeout
        }
    }
    fn decide_agent(&mut self, session: &AgentSession, yes: bool) {
        if !self.bar.writable || !self.bar.prefs.agent_approvals || session.request().is_none() {
            return;
        }
        // The store checks the entire record again and never overwrites a decision.
        if Store::local()
            .and_then(|store| record_answer(&store, session, yes))
            .is_err()
        {
            self.notice("The request has changed. Review it in its own app.")
        }
        self.refresh_agents()
    }
    pub fn review_agent(&mut self, index: usize, side: bool) {
        let Some(s) = self.agents.rows.get(index) else {
            return;
        };
        if !self.bar.writable
            || !self.bar.prefs.agent_approvals
            || s.request().is_none()
            || s.expires() <= transport::seconds()
        {
            return;
        }
        let (width, rows) = if side {
            if !self.side_notch.open || self.side_notch.view != SideView::Live {
                return;
            }
            self.side_notch.review_size()
        } else {
            if self.island().state != State::Expanded || self.island().tab != 3 {
                return;
            }
            (420., 5)
        };
        let delay = Duration::from_millis(u64::from(unsafe { GetDoubleClickTime() }).max(400));
        let review = island::Approval::new(&self.renderer, s.clone(), width, rows, delay);
        if access::listening() {
            self.announce(&review.words, true);
        }
        if side {
            self.side_notch.set_approval(Some(review));
            self.side.dirty = true;
        } else {
            let n = self.island_mut();
            n.agents.approval = Some(review);
            n.hover.target = None;
            n.pressed = None;
            self.screens[self.notch_at].notch_surface_mut().dirty = true;
        }
    }
    pub fn review_press(&mut self, action: island::Review, side: bool) {
        use island::Review::*;
        let review = if side {
            self.side.dirty = true;
            if !self.side_notch.open || self.side_notch.view != SideView::Live {
                return;
            }
            self.side_notch.take_approval()
        } else {
            self.screens[self.notch_at].notch_surface_mut().dirty = true;
            let n = self.island_mut();
            if n.state != State::Expanded || n.tab != 3 {
                return;
            }
            n.agents.approval.take()
        };
        let Some(mut review) = review else { return };
        if !review.current(&self.agents.rows, transport::seconds()) {
            return;
        }
        match action {
            Cancel => return,
            Back | Next => review.turn(action == Next),
            Deny | Confirm if review.enabled(action) => {
                return self.decide_agent(&review.session, action == Confirm)
            }
            Deny | Confirm => {}
        }
        if side {
            self.side_notch.set_approval(Some(review));
        } else {
            self.island_mut().agents.approval = Some(review);
        }
    }
    pub fn agent_action(&mut self, index: usize, approve: Option<bool>) {
        let Some(s) = self.agents.rows.get(index) else {
            return;
        };
        match approve {
            Some(true) => return self.review_agent(index, false),
            Some(false) => return self.decide_agent(&s.clone(), false),
            None => {}
        }
        let opened = if s.observed() {
            let session = s.clone();
            let apps = self.bar.inventory.apps.clone();
            native::hand_off(native::OpenFailure::Window, move || {
                transport::t3::open_thread(&session) || transport::focus(&session, &apps)
            })
        } else {
            transport::focus(s, &self.bar.inventory.apps)
        };
        if !opened {
            self.launch_notice(native::OpenFailure::message(
                native::OpenFailure::Window as usize,
            ))
        } else if self
            .screens
            .get(self.notch_at)
            .and_then(|screen| screen.notch.as_ref())
            .is_some_and(|(_, i)| i.state == State::Expanded && i.tab == 3)
        {
            self.island_state(State::Rest)
        }
    }
    pub fn open_dispatch(&mut self, h: AgentHarness) -> Result<()> {
        self.agents.draft = Some(h);
        self.agents.notice = None;
        self.show_settings_tab(Some(webview_settings::AGENTS_PAGE))
    }
    pub fn configure_hooks(&mut self, h: AgentHarness, enable: bool) {
        if !self.bar.writable || self.ui.tab != webview_settings::AGENTS_PAGE {
            return;
        }
        self.agents.notice = Some(match transport::hooks::configure(h, enable) {
            Ok(path) => {
                self.agents.enabled = transport::hooks::installed();
                (true, hooks_saved(h, enable, &path))
            }
            Err(e) => (false, e.to_string()),
        });
        self.monitor_agents();
        self.ui.dirty = true
    }
    /// Bring what an older Sable set up to date. Codex runs a changed command
    /// only after the owner trusts it again, so that one is worth a line.
    pub fn upgrade_hooks(&mut self) {
        for h in [AgentHarness::OpenCode, AgentHarness::Codex] {
            let (fine, line) = match transport::hooks::upgrade(h) {
                Ok(Some(path)) if h == AgentHarness::Codex => (true, hooks_saved(h, true, &path)),
                Ok(_) => continue,
                Err(e) if h == AgentHarness::OpenCode => {
                    (false, format!("OpenCode plugin upgrade failed. {e}"))
                }
                Err(e) => (false, e.to_string()),
            };
            self.agents.notice = Some(match self.agents.notice.take() {
                Some((was, before)) => (was && fine, format!("{before} {line}")),
                None => (fine, line),
            })
        }
    }
    pub fn dispatch_agent_task(&mut self, task: Task) {
        if !self.bar.writable
            || self.ui.tab != webview_settings::AGENTS_PAGE
            || self.agents.dispatch.is_some()
        {
            return;
        }
        let tools = self.agents.inventory.clone();
        let connected = self.agents.t3_status.starts_with("Connected");
        self.agents.dispatch = Some(live::worker(
            DISPATCHED,
            COINIT_APARTMENTTHREADED,
            move || {
                task.dispatch(&tools, Store::local()?, connected)?;
                Ok(if task.host == AgentHost::T3Code {
                    "T3 Code"
                } else {
                    task.harness.label()
                })
            },
        ));
    }
    pub fn dispatched(&mut self) {
        if !self
            .agents
            .dispatch
            .as_ref()
            .is_some_and(live::Worker::is_finished)
        {
            return;
        }
        let Some(done) = self.agents.dispatch.take().and_then(live::Worker::join) else {
            return;
        };
        self.agents.notice = Some(match done {
            Ok(name) => {
                self.agents.draft = None;
                self.refresh_agents();
                (true, format!("Dispatched to {name}"))
            }
            Err(e) => (false, e.to_string()),
        });
        self.ui.dirty = true
    }
}
