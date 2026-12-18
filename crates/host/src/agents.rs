//! Shell-thread ownership of live agent state. Proofs never arm this monitor.
use super::*;
use platform_win::agents::{
    self as transport,
    launch::{Inventory, Task},
    Store, Watch,
};
use std::sync::Arc;
pub const CHANGED: u32 = WM_APP + 32;
#[derive(Default)]
pub struct Monitor {
    pub watch: Option<Watch>,
    pub inventory: Inventory,
    pub draft: Option<AgentHarness>,
    pub notice: Option<(bool, String)>,
    pub enabled: Vec<AgentHarness>,
    pub(super) rows: Arc<[AgentSession]>,
    wake: Option<u64>,
}
impl App {
    pub fn monitor_agents(&mut self) {
        self.agents.watch = None;
        if self.bar.writable && self.bar.prefs.monitor_agents {
            match Store::local().and_then(|s| s.watch(unsafe { GetCurrentThreadId() }, CHANGED)) {
                Ok(w) => self.agents.watch = Some(w),
                Err(e) => self.agents.notice = Some((false, e.to_string())),
            }
        }
        self.refresh_agents();
    }
    pub fn refresh_agents(&mut self) {
        let now = transport::seconds();
        let rows = if self.agents.watch.is_some() {
            match Store::local().and_then(|s| s.snapshot(now)) {
                Ok(rows) => rows,
                Err(e) => {
                    self.agents.notice = Some((false, e.to_string()));
                    self.ui.dirty = true;
                    return;
                }
            }
        } else {
            vec![]
        };
        if self.bar.prefs.agent_attention_chime
            && rows.iter().any(|s| {
                s.state == AgentStatus::Waiting
                    && !self.agents.rows.iter().any(|old| {
                        old.id == s.id && old.state == s.state && old.approval_id == s.approval_id
                    })
            })
        {
            self.cue(voice::tts::Cue::Alert);
        }
        self.agents.wake = rows
            .iter()
            .map(|s| {
                if s.state == AgentStatus::Completed && s.badge(now) {
                    s.updated_at + 6
                } else {
                    s.expires()
                }
            })
            .min();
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
        for screen in &mut self.screens {
            if let Some((surface, i)) = &mut screen.notch {
                if !Arc::ptr_eq(&i.agents.rows, &self.agents.rows) {
                    if matches!(
                        i.pressed,
                        Some(island::Control::Decision(..) | island::Control::FocusAgent(_))
                    ) {
                        i.pressed = None
                    }
                    i.agents.time = 0.;
                    i.agents.page = 0;
                    i.agents.rows = self.agents.rows.clone();
                }
                i.agents.now = now;
                surface.dirty = true;
            }
            if let Some((surface, d)) = &mut screen.dock {
                d.agents = self.agents.rows.clone();
                d.agent_now = now;
                surface.dirty = true;
            }
        }
    }
    pub fn agent_clock(&mut self) {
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
    pub fn agent_timeout(&self, timeout: f64) -> f64 {
        let Some(at) = self.agents.wake else {
            return timeout;
        };
        let timeout = timeout.min(at.saturating_sub(transport::seconds()) as f64);
        if self.screens.iter().any(|s| {
            s.notch
                .as_ref()
                .is_some_and(|(win, i)| win.shown && i.state == State::Expanded && i.tab == 3)
        }) && self
            .agents
            .rows
            .iter()
            .any(|r| r.state == AgentStatus::Working)
        {
            timeout.min(1.)
        } else {
            timeout
        }
    }
    pub fn agent_action(&mut self, index: usize, approve: Option<bool>) {
        let Some(s) = self.agents.rows.get(index) else {
            return;
        };
        if let Some(yes) = approve {
            if !self.bar.writable {
                return;
            }
            // A truncated or multiline request must be read in full before granting it.
            if yes
                && s.pending_prompt
                    .as_ref()
                    .is_none_or(|p| p.len() > 19 || p.chars().any(char::is_control))
            {
                let Some(p) = &s.pending_prompt else {
                    self.notice("Review this request in its host");
                    return;
                };
                if p.len() > 1000 || p.contains('\0') {
                    self.notice("Review this request in its host");
                    return;
                }
                let body = windows::core::HSTRING::from(format!(
                    "{} in {}\n\n{p}",
                    s.harness.label(),
                    s.project
                ));
                if unsafe {
                    MessageBoxW(
                        None,
                        &body,
                        windows::core::w!("Approve this request?"),
                        MB_YESNO | MB_DEFBUTTON2,
                    )
                } != IDYES
                {
                    return;
                }
            }
            if Store::local()
                .and_then(|store| store.decide(s, yes))
                .is_err()
            {
                self.notice("Request changed or unavailable")
            }
            self.refresh_agents()
        } else if transport::focus(s, &self.bar.inventory.apps) {
            self.island_state(State::Rest)
        } else {
            self.notice("Host window unavailable")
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
                self.agents.enabled.retain(|v| *v != h);
                if enable {
                    self.agents.enabled.push(h)
                }
                (
                    true,
                    format!(
                        "Hooks {} in {}",
                        if enable { "enabled" } else { "removed" },
                        path.display()
                    ),
                )
            }
            Err(e) => (false, e.to_string()),
        });
        self.ui.dirty = true
    }
    pub fn dispatch_agent_task(&mut self, task: Task) {
        if !self.bar.writable || self.ui.tab != webview_settings::AGENTS_PAGE {
            return;
        }
        self.agents.notice = Some(
            match Store::local().and_then(|store| task.dispatch(&self.agents.inventory, store)) {
                Ok(()) => {
                    self.agents.draft = None;
                    self.refresh_agents();
                    (true, format!("Dispatched to {}", task.harness.label()))
                }
                Err(e) => (false, e.to_string()),
            },
        );
        self.ui.dirty = true
    }
}
