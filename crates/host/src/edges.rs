//! Edge reveal uses mouse input to wake the sleeping shell. Only transitions
//! request frames, including on vertical monitor stacks and negative origins.
use super::*;
use windows::Win32::UI::Input::{RegisterRawInputDevices, RAWINPUTDEVICE, RIDEV_INPUTSINK};

pub(super) fn watch_pointer(hwnd: HWND) -> Result<()> {
    let mouse = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: 2,
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: hwnd,
    };
    unsafe { RegisterRawInputDevices(&[mouse], size_of::<RAWINPUTDEVICE>() as u32) }
}

/// The no-activate notch may not receive WM_MOUSEWHEEL when inactive-window scrolling is off.
pub(super) fn raw_wheel(l: LPARAM) -> Option<f32> {
    use windows::Win32::UI::Input::*;
    unsafe {
        let mut packet = RAWINPUT::default();
        let mut size = size_of::<RAWINPUT>() as u32;
        let count = GetRawInputData(
            HRAWINPUT(l.0 as _),
            RID_INPUT,
            Some((&raw mut packet).cast()),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        );
        if count != size_of::<RAWINPUT>() as u32 || packet.header.dwType != RIM_TYPEMOUSE.0 {
            return None;
        }
        let btn = packet.data.mouse.Anonymous.Anonymous;
        (btn.usButtonFlags & 0x400 != 0).then_some(btn.usButtonData as i16 as f32 / 120.)
    }
}

/// Mouse reports can arrive much faster than the display. Keep only the
/// latest position for each frame and preserve the cadence after a late wake.
#[derive(Default)]
pub(super) struct DockClock {
    period: f64,
    last: Option<f64>,
    next: f64,
}
impl DockClock {
    pub fn set_rate(&mut self, hz: f64) {
        let hz = if (24.0..=540.).contains(&hz) {
            hz
        } else {
            120.
        };
        *self = Self {
            period: hz.recip(),
            ..Default::default()
        };
    }
    /// How many of this display's frames one step of stepped lights spans:
    /// the whole number that comes nearest thirty steps a second, so the
    /// steps land evenly on the display's own frames.
    pub fn stride(&self, reduce: bool) -> f64 {
        self.stride_at(if reduce { 60. } else { STEPPED })
    }
    /// The same for lights that step `steps` times a second.
    pub fn stride_at(&self, steps: f64) -> f64 {
        (1. / (steps * self.period.max(1e-4))).round().max(1.)
    }
    /// When a frame that comes once in `stride` display frames is due. Steps
    /// are counted from one moment for every surface, not from its own last
    /// paint, so the lights of all displays with the same rate fall due
    /// together and one wake of the loop draws them all.
    fn due(&self, stride: f64) -> f64 {
        match self.last {
            Some(last) if stride > 1. => {
                let beat = self.period * stride;
                // Painted a moment before a step is painted on it.
                (((last + self.period * 0.5) / beat).floor() + 1.) * beat
            }
            _ => self.next,
        }
    }
    /// The wait for a frame that comes once in `stride` display frames.
    pub fn wait_every(&self, now: f64, stride: f64) -> f64 {
        self.due(stride) - now
    }
    /// A frame once in `stride` display frames, for motion that is drawn in
    /// steps and reads the same at a lower rate. A stride of one is every
    /// frame, so a surface can ask for the next display frame at any time.
    pub fn frame_every(&mut self, now: f64, animating: bool, stride: f64) -> Option<f32> {
        let due = self.due(stride);
        if now + 0.0001 < due {
            return None;
        }
        let elapsed = self
            .last
            .replace(now)
            .map_or(self.period, |last| now - last);
        self.next = if now - due > self.period {
            now + self.period
        } else {
            due + self.period
        };
        // Stepped lights turn by the clock, whatever the time between two
        // steps. Fifteen steps a second are 67 ms apart: held to the limit
        // below, they ran slow beside the same lights elsewhere.
        if stride > 1. && animating {
            return Some(elapsed.min(self.period * stride * 2.) as f32);
        }
        // Never play a long idle interval on the first hover frame.
        Some(if !animating || elapsed > 0.080 {
            self.period
        } else {
            elapsed.min(0.050)
        } as f32)
    }
    /// The step of a spring that starts now, after lights that stepped.
    pub fn first(&self, elapsed: f32) -> f32 {
        elapsed.min(self.period as f32)
    }
}
/// The frames of a surface that belongs to no one display. Handing glass its
/// place wakes the loop, and a surface that drew on every wake would draw
/// several times for each frame a display shows.
#[derive(Default)]
pub(super) struct Pace {
    next: f64,
    /// Time that has gone by since the last frame.
    owed: f32,
}
impl Pace {
    pub fn wait(&self, now: f64) -> f64 {
        self.next - now
    }
    /// The step of the frame that is due, or nothing before it is. `now` is
    /// none where frames are counted and not timed: each of those is due.
    pub fn frame(&mut self, now: Option<f64>, dt: f32) -> Option<f32> {
        let Some(now) = now else {
            return Some(dt);
        };
        self.owed += dt;
        if now + 0.0001 < self.next {
            return None;
        }
        let every = native::frame_interval(false);
        self.next = if self.next + every < now {
            now + every
        } else {
            self.next + every
        };
        Some(std::mem::take(&mut self.owed).min(0.018))
    }
}
/// However often the loop wakes, a surface draws once for each frame, and
/// its motion takes as long as it would have.
#[test]
fn a_wake_between_frames_draws_nothing_and_loses_no_time() {
    let every = native::frame_interval(false);
    for wake in [0.0004, 0.0017, every, 0.012] {
        let mut pace = Pace::default();
        let (mut t, mut frames, mut played) = (10., 0, 0.);
        while t < 20. {
            t += wake;
            if let Some(dt) = pace.frame(Some(t), wake as f32) {
                assert!(pace.wait(t) > 0.);
                frames += 1;
                played += f64::from(dt)
            }
        }
        let most = 10. / wake.max(every);
        assert!((f64::from(frames) - most).abs() < 2., "{wake}: {frames}");
        assert!((played - 10.).abs() < 0.02, "{wake}: {played}");
    }
    assert_eq!(Pace::default().frame(None, 0.25), Some(0.25))
}
/// Stepped lights are drawn about this many times a second.
const STEPPED: f64 = 30.;
/// The Notch never drew faster than this, and still does not.
pub(super) const NOTCH_FASTEST: f64 = 165.;
#[test]
fn stepped_lights_take_a_whole_number_of_display_frames() {
    for (hz, steps) in [
        (60., 30.),
        (120., 30.),
        (144., 28.8),
        (165., 27.5),
        (240., 30.),
    ] {
        let mut c = DockClock::default();
        c.set_rate(hz);
        let stride = c.stride(false);
        assert!((hz / stride - steps).abs() < 0.01, "{hz}");
        let count = (0..4000)
            .filter(|n| {
                c.frame_every(10. + *n as f64 / 4000., true, stride)
                    .is_some()
            })
            .count();
        assert!((count as f64 - steps).abs() <= 1., "{hz}: {count}");
        // The pointer can still have the very next display frame.
        let late = 20.;
        c.frame_every(late, true, stride);
        assert!(c.frame_every(late + 1.2 / hz, true, stride).is_none());
        assert!(c.frame_every(late + 1.2 / hz, true, 1.).is_some());
        // Reduced motion keeps a live meter at sixty steps where it can.
        assert!((hz / c.stride(true) - 60f64.min(hz)).abs() < 12.5, "{hz}");
        // Balanced motion steps its lights half as often as Full.
        assert!((hz / c.stride_at(15.) - 15.).abs() < 0.75, "{hz}");
        assert!(c.stride_at(15.) > 1.5 * stride, "{hz}");
    }
}
#[test]
fn dock_clock_coalesces_mouse_reports_and_recovers_after_idle() {
    for hz in [60., 119.88, 144., 165., 240.] {
        let mut c = DockClock::default();
        c.set_rate(hz);
        let count = (0..1000)
            .filter(|n| c.frame_every(10. + *n as f64 / 1000., true, 1.).is_some())
            .count();
        assert!((count as f64 - hz).abs() <= 1.);
        assert!((c.frame_every(15., true, 1.).unwrap() as f64 - hz.recip()).abs() < 1e-6);
        assert!(c.frame_every(15.001, true, 1.).is_none());
        assert!(c.wait_every(15.001, 1.) > 0.);
        assert!((c.frame_every(15.046, false, 1.).unwrap() as f64 - hz.recip()).abs() < 1e-6);
    }
}
/// Two displays that began at different moments step their lights in the
/// same wakes, and the lights turn by the clock: a step is as long as the
/// time it stands for. A hover that follows a step starts one frame long.
#[test]
fn lights_of_two_displays_step_together_and_keep_time() {
    for (hz, steps) in [(60., 15.), (144., 15.), (165., 15.), (144., 30.)] {
        let mut clocks = [DockClock::default(), DockClock::default()];
        clocks.iter_mut().for_each(|c| c.set_rate(hz));
        let stride = clocks[0].stride_at(steps);
        clocks[0].frame_every(50.0013, true, 1.);
        clocks[1].frame_every(50.0301, true, 1.);
        let (mut wakes, mut played) = (0, 0.);
        let mut t = 50.0301;
        while t < 60. {
            t += clocks
                .iter()
                .map(|c| c.wait_every(t, stride))
                .fold(1., f64::min);
            let took: Vec<_> = clocks
                .iter_mut()
                .map(|c| c.frame_every(t, true, stride))
                .collect();
            wakes += 1;
            played += took[1].unwrap_or(0.) as f64;
        }
        assert!(
            (wakes as f64 - 10. * hz / stride).abs() <= 2.,
            "{hz}: {wakes}"
        );
        assert!((played - 10.).abs() < 0.1, "{hz}: {played} of 10 seconds");
        assert!(clocks[0].first(0.066) as f64 <= hz.recip() + 1e-6);
    }
}

pub(super) struct Edges {
    pub bottom: Spring,
    pub top: Spring,
    pub maximized: bool,
    pub exiting: bool,
    pub moving: bool,
    /// A slide owes the window a new position and alpha at its next
    /// display frame, even when the last spring step has just settled.
    pub dock_moved: bool,
    at_bottom: bool,
    pub(super) at_top: bool,
    /// The keyboard is on the Dock. It stays in reach until the keyboard has
    /// left it, over a full-screen app too.
    pub keyed: bool,
}
impl Default for Edges {
    fn default() -> Self {
        Self {
            bottom: Spring::new(1.),
            top: Spring::new(1.),
            maximized: false,
            exiting: false,
            moving: false,
            dock_moved: false,
            at_bottom: false,
            at_top: false,
            keyed: false,
        }
    }
}
impl Edges {
    fn pointer(&mut self, pt: POINT, rect: RECT, scale: f32, width: u16, offset: i32, band: u8) {
        let inside =
            pt.x >= rect.left && pt.x < rect.right && pt.y >= rect.top && pt.y < rect.bottom;
        let center = (rect.left + rect.right) / 2;
        let close = (pt.x - center).abs() as f32 <= scale * (width as f32 / 2. + 32.);
        let bottom = rect.bottom - pt.y;
        self.at_bottom = inside
            && (bottom <= (band as f32 * scale).ceil() as i32
                || (self.at_bottom && bottom <= offset + (143. * scale) as i32));
        self.at_top = inside
            && close
            && pt.y - rect.top
                <= (if self.at_top { 60. } else { band as f32 } * scale).ceil() as i32;
    }
}
impl App {
    pub(super) fn edge_tick(&mut self, dt: f32) -> Result<()> {
        if !self.bar.writable {
            return Ok(());
        }
        // When both surfaces stay visible, no hover panel/delay is pending,
        // Settings is closed (so visibility mode cannot flip mid-tick), and
        // every screen's edge springs are already settled at their targets,
        // pointer coordinates cannot affect any surface or spring. The two
        // pointer flags are still kept current: they carry their own latch
        // into the first full pass after a visibility setting changes.
        let p = &self.bar.prefs;
        let settled = !self.ui.visible()
            && p.dock_visibility == DockVisibility::Always
            && p.notch_visibility == NotchVisibility::Always
            && self.hover_panel.is_none()
            && self.hover_open.is_none()
            && self.screens.iter().all(|s| {
                if !s.connected {
                    return true;
                }
                let e = &s.edges;
                let target_bottom = if s.fullscreen && !e.keyed { 0. } else { 1. };
                // `Spring::fade` stores normalized time in `top.v` (1.0 once shown),
                // and resets `v = 1.0` whenever `x == 1.0`, so `top.x == 1.0` alone
                // means the top edge is settled.
                !e.moving
                    && !e.exiting
                    && e.bottom.v == 0.
                    && e.bottom.x == target_bottom
                    && e.top.x == 1.
            });
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return Ok(());
        }
        if self.recorder.is_active() {
            self.recording_panel(Some(pt), None);
        }
        let waits = self.awaits_apps();
        for s in 0..self.screens.len() {
            let screen = &mut self.screens[s];
            if !screen.connected {
                continue;
            }
            let p = &self.bar.prefs;
            let offset = if p.screen_edge {
                0
            } else {
                screen.rect.bottom - screen.work.bottom
            };
            let resting = screen.notch.as_ref().filter(|n| n.1.state == State::Rest);
            let width = resting
                .map_or(0., |n| n.1.surface_size().0)
                .max(p.notch_width as f32);
            let e = &mut screen.edges;
            let was_top = e.at_top;
            e.pointer(
                pt,
                screen.rect,
                screen.scale,
                (width * p.notch_scale.factor()) as u16,
                offset,
                p.edge_band,
            );
            if settled {
                continue;
            }
            // The recorder hides its window outright. Leave it seated and
            // ready for the pointer, with no slide running out of sight.
            let active = screen.record_hover
                || screen
                    .notch
                    .as_ref()
                    .is_some_and(|n| n.1.state != State::Rest || n.1.dropping || n.1.steps.shows());
            let held = screen
                .dock
                .as_ref()
                .is_some_and(|d| d.1.drag.is_some() || d.1.drop_on.is_some())
                || (self.dock_at == s && (self.previews.open() || self.menu.shown));
            let e = &mut screen.edges;
            if !active
                && p.notch_visibility == NotchVisibility::Edge
                && screen.notch_wanted
                && !screen.fullscreen
                && e.at_top
                && !was_top
            {
                self.hover_open = p
                    .notch_trigger
                    .hover_delay(p.hover_open_delay)
                    .map(|delay| (s, now() + delay));
            }
            if let Some((at, due)) = &mut self.hover_panel {
                if *at == s {
                    let inside = screen.notch.as_ref().is_some_and(|(surface, n)| {
                        let r = surface.bounds;
                        n.dropping
                            || n.pressed.is_some()
                            || (pt.x >= r.left
                                && pt.x < r.right
                                && pt.y >= r.top
                                && pt.y < r.bottom)
                    });
                    if inside {
                        *due = None;
                    } else if due.is_none() {
                        *due = Some(now() + p.hover_close_ms as f64 / 1000.);
                    }
                }
            }
            let dock = e.keyed
                || !waits
                    && !screen.fullscreen
                    && (held
                        || e.at_bottom
                        || match p.dock_visibility {
                            DockVisibility::Always => true,
                            DockVisibility::Smart => !e.maximized,
                            DockVisibility::Edge => false,
                        });
            let notch = active
                || match p.notch_visibility {
                    NotchVisibility::Always => true,
                    NotchVisibility::Edge => e.at_top,
                    // Music plays for hours, and is no reason to stay.
                    NotchVisibility::Activity => resting.is_some_and(|n| {
                        let first = n.1.activities().0;
                        first.is_some_and(|a| a != island::Activity::Music)
                    }),
                };
            let seconds = p.edge_ms as f32 / 1000.;
            let old = (e.bottom.x, e.top.x);
            // The Dock has independent, wall-clock durations. A spring
            // preserves velocity when the pointer reverses at the edge.
            let ms = if dock {
                p.dock_reveal_ms
            } else {
                p.dock_hide_ms
            };
            // An idle wait before the edge was crossed isn't part of the slide.
            let first = e.bottom.v == 0. && (e.bottom.x == 0. || e.bottom.x == 1.);
            let slide_dt = if first {
                dt.min(screen.dock_clock.period as f32)
            } else {
                dt
            };
            e.moving = e.bottom.step(
                if dock { 1. } else { 0. },
                5.83 / (ms as f32 * 0.001),
                slide_dt,
                self.reduce || !screen.dock_wanted,
            );
            let dt = dt * p.animation_speed.factor();
            if e.bottom.x == 0. {
                e.exiting = false;
            }
            e.moving |= e.top.fade(
                notch,
                seconds,
                p.edge_hide_ms as f32 / 1000.,
                dt,
                self.reduce || active || !screen.notch_wanted,
            );
            let changed = (old.0 != e.bottom.x, old.1 != e.top.x);
            if changed.0 {
                self.place_dock(s);
                let screen = &mut self.screens[s];
                if let Some((surface, _)) = &mut screen.dock {
                    // A newly shown Dock needs fresh contents. Subsequent
                    // steps only move the layered window and its glass.
                    surface.dirty |= !surface.shown;
                    screen.edges.dock_moved = true;
                }
            }
            if changed.1 {
                self.place_notch(s);
                if let Some((surface, _)) = &mut self.screens[s].notch {
                    surface.dirty = true;
                }
            }
            if changed.0 || changed.1 {
                self.show_screen(s);
            }
        }
        Ok(())
    }
}
#[test]
fn dock_slide_submits_the_last_position_and_honors_content_changes() {
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() }
    let _com = Com;
    let mut app = App::new(false).unwrap();
    let s = app.dock_at;
    app.reduce = true;
    app.tick(1. / 144.).unwrap();
    let pixels = |app: &App| {
        app.screens[s]
            .dock_surface()
            .cache
            .as_ref()
            .unwrap()
            .pixels()
            .to_vec()
    };
    let before = pixels(&app);
    let start = app.screens[s].dock_surface().bounds;
    // A frame deferred until after the spring stops is still owed.
    for alpha in [0.5, 1.] {
        app.screens[s].edges.bottom.x = alpha;
        app.screens[s].edges.dock_moved = true;
        app.place_dock(s);
        assert!(app.next_frame(0., 0.).is_some());
        app.tick(1. / 144.).unwrap();
        assert!(!app.screens[s].edges.dock_moved);
        let surface = app.screens[s].dock_surface();
        let mut actual = RECT::default();
        unsafe { GetWindowRect(surface.hwnd(), &mut actual).unwrap() }
        assert_eq!(actual, surface.bounds);
        assert_eq!(actual == start, alpha == 1.);
        assert!(pixels(&app) == before);
    }
    // A content edit arriving on the same frame must still repaint.
    app.screens[s].edges.dock_moved = true;
    app.screens[s]
        .dock_mut()
        .set_apps(vec![dock::Tile::default(); 3]);
    app.screens[s].dock_surface_mut().dirty = true;
    app.tick(1. / 144.).unwrap();
    assert!(pixels(&app) != before);
}
#[test]
fn edges_latch_across_the_taskbar_and_release_on_the_next_display() {
    let mut e = Edges::default();
    let r = RECT {
        left: -1920,
        top: -1080,
        right: 0,
        bottom: 0,
    };
    for (y, b, t) in [
        (-50, false, false),
        (-1, true, false),
        (-124, true, false),
        (0, false, false),
        (-1080, false, true),
        (-1040, false, true),
        (-900, false, false),
    ] {
        e.pointer(POINT { x: -960, y }, r, 1., 164, 48, 4);
        assert_eq!((e.at_bottom, e.at_top), (b, t));
    }
}
#[test]
fn top_fade_stays_settled_at_one_with_normalized_time_in_v() {
    let mut e = Edges::default();
    assert_eq!((e.top.x, e.top.v), (1., 0.));
    assert!(!e.top.fade(true, 0.2, 0.2, 1. / 60., false));
    assert_eq!((e.top.x, e.top.v), (1., 1.));
    assert!(!e.top.fade(true, 0.2, 0.2, 1. / 60., false));
    assert_eq!((e.top.x, e.top.v), (1., 1.));
    assert!(e.top.fade(false, 0.2, 0.2, 0.05, false));
    assert!(e.top.x < 1. && e.top.x > 0.);
}

#[test]
fn activity_visibility_reveals_notch_for_working_and_completed_agents() {
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() }
    let _com = Com;
    let mut app = App::new(false).unwrap();
    app.bar.writable = true;
    app.bar.prefs.notch_visibility = NotchVisibility::Activity;
    app.bar.prefs.monitor_agents = true;
    app.bar.prefs.agent_ear_priority = AgentEarPriority::AttentionFirst;
    app.apply_preferences();
    // Whatever this PC says about animations, it is there or gone at once.
    app.reduce = true;
    let s = app.notch_at;
    app.island_mut().state = State::Rest;
    app.island_mut().agents.now = 500;
    app.island_mut().agents.rows = std::sync::Arc::from([]);
    app.edge_tick(1. / 60.).unwrap();
    assert_eq!(app.screens[s].edges.top.x, 0., "hidden with no activity");

    // Working subagent-only session reveals the Top Notch.
    app.island_mut().agents.rows = std::sync::Arc::from([platform_win::agents::Session {
        state: platform_win::agents::Status::Working,
        main_state: Some(platform_win::agents::Status::Completed),
        started_at: 495,
        updated_at: 500,
        ..Default::default()
    }]);
    app.edge_tick(1. / 60.).unwrap();
    assert_eq!(app.screens[s].edges.top.x, 1., "shown while agent works");

    // Recently completed session stays revealed for its 6-second badge window, then hides.
    app.island_mut().agents.rows = std::sync::Arc::from([platform_win::agents::Session {
        state: platform_win::agents::Status::Completed,
        updated_at: 498,
        ..Default::default()
    }]);
    app.edge_tick(1. / 60.).unwrap();
    assert_eq!(app.screens[s].edges.top.x, 1., "shown for fresh completion");
    app.island_mut().agents.now = 505;
    app.edge_tick(1. / 60.).unwrap();
    assert_eq!(app.screens[s].edges.top.x, 0., "hidden after badge expires");

    // AgentEarPriority::Off keeps the Notch hidden even with a working agent.
    app.island_mut().agents.priority = AgentEarPriority::Off;
    app.island_mut().agents.rows = std::sync::Arc::from([platform_win::agents::Session {
        state: platform_win::agents::Status::Working,
        ..Default::default()
    }]);
    app.edge_tick(1. / 60.).unwrap();
    assert_eq!(app.screens[s].edges.top.x, 0., "ear off hides notch");
}
