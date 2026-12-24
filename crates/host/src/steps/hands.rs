//! The Notch's part of the line round a window (see `hold`): it says that
//! Sable takes the keys before the line may close, carries the same line on
//! its rim, and has the stop on every display for as long as that is so.
use super::*;
use crate::hold::{self, line::Look, Motion, Told, Wear};
use island::grip::Grip;
use platform_win::hands::Ended;
use std::sync::mpsc::{channel, Receiver, Sender};

/// The plate for a display without a Notch: how tall, and the most room its
/// words get.
const PLATE: f32 = 26.;
const ROOM: f32 = 320.;

#[derive(Default)]
pub struct Hands {
    /// Made when something first asks for it. Until then there is nothing.
    line: Option<(Arc<hold::Line>, Receiver<Told>)>,
    /// The window it is about, and its app.
    window: isize,
    app: String,
    /// Waits to hear when the person could read it.
    owed: Option<Sender<Instant>>,
    /// The plate that was last drawn, with what it says.
    plate: Option<(String, Arc<Image>)>,
    /// The Notches of the other displays say it as well.
    echoes: bool,
}

impl App {
    /// What gives out the right to use real keys, for whatever works inside
    /// other apps. It can be asked on any thread but this one.
    pub fn deed_hold(&mut self) -> Arc<hold::Line> {
        if let Some((line, _)) = &self.deeds.hands.line {
            return line.clone();
        }
        let (tx, told) = channel();
        let shell = unsafe { GetCurrentThreadId() };
        let tell = move |what| {
            if tx.send(what).is_ok() {
                unsafe {
                    let _ = PostThreadMessageW(shell, native::VOICE_EVENT, WPARAM(0), LPARAM(0));
                }
            }
        };
        let line = Arc::new(hold::Line::new(self.deed_wear(), Arc::new(tell)));
        self.deeds.hands.line = Some((line.clone(), told));
        line
    }
    pub(super) fn deed_line_of(&self) -> Option<&hold::Line> {
        self.deeds.hands.line.as_ref().map(|l| &*l.0)
    }
    fn deed_wear(&mut self) -> Wear {
        let plate = self.deed_plate();
        let p = &self.palettes[NOTCH];
        let own = Look::of(World::of(p), self.bar.prefs.accent.ramp());
        let look = match self.theme {
            Some(theme) => Look::plain(theme.highlight, theme.window),
            None if p.contrast => Look::plain(own.core, own.edge),
            None => own,
        };
        let motion = match () {
            _ if self.reduce => Motion::Reduced,
            _ if self.bar.prefs.balanced_motion => Motion::Balanced,
            _ => Motion::Full,
        };
        let notches = self.screens.iter().filter(|s| s.connected);
        let notches = notches.filter_map(|s| {
            let at = s.notch.as_ref().filter(|n| n.0.shown)?.0.bounds;
            Some((hold::rect_of(s.rect), (at.left + at.right) / 2))
        });
        Wear {
            look,
            motion,
            notches: notches.collect(),
            plate,
        }
    }
    /// The display the window is on.
    fn deed_there(&self) -> Option<usize> {
        use windows::Win32::Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            let window = HWND(self.deeds.hands.window as _);
            let on = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
            GetMonitorInfoW(on, &mut info).ok().ok()?
        }
        let has = |s: &Screen| s.connected && s.rect == info.rcMonitor;
        self.screens.iter().position(has)
    }
    /// What the Notch says, for a display that has none to say it.
    fn deed_plate(&mut self) -> Option<Arc<Image>> {
        let grip = self.deed_steps().grip();
        let there = matches!(grip, Grip::Closed | Grip::Open).then(|| self.deed_there());
        let there = there.flatten().map(|s| &self.screens[s]);
        let told = there.is_none_or(|s| s.notch.as_ref().is_some_and(|n| n.0.shown));
        if told {
            self.deeds.hands.plate = None;
            return None;
        }
        let scale = there.map_or(1., |s| s.scale);
        // The key is only named where it is Sable's.
        let key = if self.deeds.escape { "Esc ends" } else { "" };
        let steps = self.deed_steps();
        let (says, face) = (steps.words(), steps.face().cloned());
        let is = format!("{says}\n{key}\n{scale}\n{}", face.is_some());
        if let Some((was, image)) = &self.deeds.hands.plate {
            if *was == is {
                return Some(image.clone());
            }
        }
        let mut wide = (0., 0.);
        // Only to measure with.
        let measured = self.renderer.snapshot(1., 1., 1., |c| {
            wide = (c.measure(&says, 12.5, 1).min(ROOM), c.measure(key, 12., 0));
        });
        measured.ok()?;
        let more = if key.is_empty() { 0. } else { wide.1 + 14. };
        let (w, p) = ((wide.0 + more + 44.).ceil(), self.palettes[NOTCH]);
        let image = self.renderer.snapshot(w, PLATE, scale, |c| {
            let r = c.pill(PLATE).min(10.);
            c.fill(0., 0., w, PLATE, r, 0, 1.);
            c.ring(0.5, 0.5, w - 1., PLATE - 1., r - 0.5, WHITE, 0.16, 1.);
            match &face {
                Some(Face::Image(img)) => c.image_arc(img, 8., 5., 16., 16.),
                Some(Face::Glyph(glyph)) => c.widget_icon(*glyph, 8., 5., 16., p, false),
                None => c.suite(8, 8., 5., 16.),
            }
            c.text(&says, 32., PLATE / 2. - 0.5, wide.0 + 2., 12.5, 1, WHITE);
            let at = 32. + wide.0 + 14.;
            c.text(key, at, PLATE / 2. - 0.5, wide.1 + 2., 12., 0, 0xb9b9c4)
        });
        let image = Arc::new(image.ok()?);
        self.deeds.hands.plate = Some((is, image.clone()));
        Some(image)
    }

    /// Take what the line has to say.
    pub(super) fn deed_heard(&mut self) {
        loop {
            let told = self.deeds.hands.line.as_ref().map(|l| l.1.try_recv());
            let Some(Ok(told)) = told else { return };
            match told {
                Told::Takes { window, app, said } => self.deed_takes(window, app, said),
                Told::Ended(how) => self.deed_let_go(how),
                Told::Left(window) if window == self.deeds.hands.window => {
                    self.deed_grip(Grip::Free)
                }
                Told::Left(_) => {}
            }
        }
    }
    /// Say that Sable takes the keys. The line waits until that can be read.
    fn deed_takes(&mut self, window: isize, app: String, said: Sender<Instant>) {
        let hands = &mut self.deeds.hands;
        hands.window = window;
        hands.owed = Some(said);
        hands.app = app.clone();
        self.deed_step(
            Line {
                says: format!("Using the keyboard in {app}"),
                app: Some(app),
                at: acts::At::Doing,
            },
            At::Doing,
            false,
        );
        self.deed_grip(Grip::Closed)
    }
    fn deed_let_go(&mut self, how: Ended) {
        self.deeds.hands.owed = None;
        let steps = self.deed_steps();
        if steps.grip() == Grip::Free {
            return;
        }
        let goes_on = steps.running() && !steps.asks();
        match how {
            Ended::Touched => {
                if goes_on {
                    let app = Some(self.deeds.hands.app.clone());
                    let says = "The keyboard is yours".into();
                    let at = acts::At::Doing;
                    self.deed_step(Line { says, app, at }, At::Doing, false)
                }
                self.deed_grip(Grip::Open)
            }
            Ended::Asked => self.deed_grip(Grip::Asks),
            Ended::Stopped => self.deed_grip(Grip::Free),
            // The line stands for a moment more: the next step may need it.
            Ended::Done => {}
        }
    }
    /// Nothing more is pressed or typed from here on.
    pub(super) fn deed_hands_off(&mut self) {
        // Whoever waits for the words waits in vain.
        self.deeds.hands.owed = None;
        if let Some(line) = self.deed_line_of() {
            line.stop()
        }
    }
    fn deed_grip(&mut self, grip: Grip) {
        if self.deed_steps().grip() != grip {
            self.deed_steps_mut().hold(grip);
            self.deed_shown()
        }
    }
    /// The Notch has just been drawn. Whoever waited for its words hears so.
    pub fn deed_read(&mut self) {
        if self.deeds.hands.owed.is_none() {
            return;
        }
        let read = match self.deed_home().map(|s| self.screens[s].notch_surface()) {
            Some(surface) => surface.shown && !surface.dirty,
            None if self.deed_beside().is_some() && !self.side_notch.away => {
                self.side.shown && self.side_notch.open && !self.side.dirty
            }
            // It stands on the line itself, which shows it before it closes.
            None => self.deeds.hands.plate.is_some(),
        };
        if read {
            if let Some(said) = self.deeds.hands.owed.take() {
                let _ = said.send(Instant::now());
            }
        }
    }
    /// The line of Ask has changed: so do the line round the window and the
    /// Notches of the other displays.
    pub(super) fn deed_hands_shown(&mut self) {
        let steps = self.deed_steps();
        let (shows, asks) = (steps.shows(), steps.asks());
        if steps.grip() == Grip::Asks && !asks {
            // It has its answer. The keys are the person's until the line
            // closes again.
            self.deed_steps_mut().hold(Grip::Open)
        }
        self.deed_echo();
        if self.deeds.hands.line.is_none() {
            return;
        }
        let wear = self.deed_wear();
        if let Some(line) = self.deed_line_of() {
            line.wear(wear);
            if !shows {
                line.leave()
            }
        }
    }
    /// While Sable has the keys every Notch says so and has the stop, as a
    /// recording is told of on every display.
    fn deed_echo(&mut self) {
        let steps = self.deed_steps();
        let on = steps.running() && !steps.asks() && steps.grip() != Grip::Free;
        if !on && !self.deeds.hands.echoes {
            return;
        }
        self.deeds.hands.echoes = on;
        let home = self.deed_home();
        let from = std::mem::take(self.deed_steps_mut());
        for (s, screen) in self.screens.iter_mut().enumerate() {
            let watched = screen.connected && screen.notch_wanted && !screen.fullscreen;
            let Some((surface, island)) = &mut screen.notch else {
                continue;
            };
            if home == Some(s) {
                continue;
            }
            if on && watched {
                island.steps.echo(&from)
            } else {
                island.steps.clear()
            }
            surface.dirty = true
        }
        *self.deed_steps_mut() = from
    }
}

#[cfg(test)]
mod tests;
