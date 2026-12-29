//! The Dock, the Top Notch and the Side Notch from the keyboard.
//!
//! One shortcut goes to the Dock, and again to the Notch and the Side Notch.
//! The surface then has the keyboard until Esc, which gives it back to the
//! window it came from. The keys walk the same list a screen reader reads,
//! and pressing one of its elements does what a click there does.
use super::*;
use ::files::glance::Spot as At;
use dock::Dock;
use island::Control;
use menu::Action;
use window_preview::Spot;

/// The surfaces the shortcut goes round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Dock(usize),
    Notch(usize),
    Side,
}
/// The keyboard while it is on one of the shell's surfaces.
pub struct Keys {
    pub(super) place: Place,
    /// The element it is on: its number, what it does, and where it is on
    /// screen. Number 0 is none yet, while a surface is still opening.
    pub(super) id: i32,
    pub(super) what: What,
    pub(super) at: RECT,
    /// The window the keyboard came from, and the field in it.
    back: isize,
    target: Option<Target>,
    /// The surface was opened for the keyboard, and closes after it.
    opened: bool,
    /// A menu was opened from here. The keyboard returns when it closes.
    menu: bool,
    /// The previews of an app's windows are open above its tile.
    pub preview: Option<usize>,
}
impl Keys {
    /// The keyboard on an element of a surface that no app shows.
    #[cfg(test)]
    pub fn on_element(place: Place, tree: &Tree, e: &Element) -> Self {
        Self {
            place,
            id: e.id,
            what: e.what.expect("the keyboard can be on it"),
            at: ringed(tree, e),
            back: 0,
            target: None,
            opened: false,
            menu: false,
            preview: None,
        }
    }
    pub fn back(&self) -> HWND {
        HWND(self.back as _)
    }
    /// Whether the element it is on is in this window.
    pub fn on(&self, app: &App, hwnd: HWND) -> bool {
        match self.what {
            What::Preview(_) => app.previews.hwnd() == Some(hwnd),
            _ => app.place_window(self.place) == Some(hwnd),
        }
    }
    /// The box to ring on a surface, in that surface's own units. A Dock's
    /// tile grows and moves with the wave, so its ring is read from the
    /// Dock as it is drawn.
    pub fn ring(&self, place: Place, frame: (RECT, f32), dock: Option<&Dock>) -> Option<Ring> {
        if self.place != place || self.id == 0 {
            return None;
        }
        if let (What::Tile(i), Some(dock)) = (self.what, dock) {
            let layout = dock.layout();
            let slot = layout.slots.iter().find(|s| s.index == i)?;
            return Some(Ring {
                x: slot.x - slot.size / 2.,
                y: slot.y,
                w: slot.size,
                h: slot.size,
            });
        }
        if matches!(self.what, What::Preview(_)) {
            return None;
        }
        let ((b, s), r) = (frame, self.at);
        Some(Ring {
            x: (r.left - b.left) as f32 / s,
            y: (r.top - b.top) as f32 / s,
            w: (r.right - r.left) as f32 / s,
            h: (r.bottom - r.top) as f32 / s,
        })
    }
}

/// What a key asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
    /// The ends of the group.
    First,
    Last,
    /// The groups on either side.
    Next,
    Back,
}
fn way(key: VIRTUAL_KEY, shift: bool) -> Option<Way> {
    Some(match key {
        VK_LEFT => Way::Left,
        VK_RIGHT => Way::Right,
        VK_UP => Way::Up,
        VK_DOWN => Way::Down,
        VK_HOME => Way::First,
        VK_END => Way::Last,
        VK_TAB if shift => Way::Back,
        VK_TAB => Way::Next,
        _ => return None,
    })
}
/// The element a key leads to, by its place in the list.
pub fn step(tree: &Tree, from: usize, way: Way) -> Option<usize> {
    let stop = |i: &usize| {
        let e = &tree.items[*i];
        e.reachable() && e.bounds.right > e.bounds.left
    };
    let mut all = (1..tree.items.len()).filter(stop);
    let home = tree.items[from].parent;
    match way {
        Way::First => all.find(|i| tree.items[*i].parent == home),
        Way::Last => all.rfind(|i| tree.items[*i].parent == home),
        Way::Next | Way::Back => {
            let mut groups: Vec<usize> = Vec::new();
            for i in all {
                let group = tree.items[i].parent;
                if !groups.contains(&group) {
                    groups.push(group)
                }
            }
            let here = groups.iter().position(|g| *g == home)?;
            let by = if way == Way::Next {
                1
            } else {
                groups.len() - 1
            };
            entry(tree, groups[(here + by) % groups.len()])
        }
        _ => all
            .filter(|i| *i != from)
            .filter_map(|i| {
                Some((
                    i,
                    distance(&tree.items[from].bounds, &tree.items[i].bounds, way)?,
                ))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i),
    }
}
/// Where the keyboard enters a group: at what is chosen in it, or at its
/// first element.
fn entry(tree: &Tree, group: usize) -> Option<usize> {
    let mut inside = (1..tree.items.len())
        .filter(|i| tree.items[*i].parent == group && tree.items[*i].reachable());
    let chosen = inside.clone().find(|i| tree.items[*i].chosen == Some(true));
    chosen.or_else(|| inside.next())
}
/// The box that is ringed for an element. A level and the icon before it are
/// two controls drawn as one pill, and the level's ring goes round all of it.
fn ringed(tree: &Tree, e: &Element) -> RECT {
    let Some(What::Notch(Control::Level(i))) = e.what else {
        return e.bounds;
    };
    let icon = Some(What::Notch(Control::Quick(i)));
    let icon = tree.items.iter().find(|e| e.what == icon);
    RECT {
        left: icon.map_or(e.bounds.left, |icon| icon.bounds.left),
        ..e.bounds
    }
}
/// How far one box is from another in a direction. None where it is not that
/// way. What is out of line counts double, so a row is walked to its end
/// before another is entered.
fn distance(from: &RECT, to: &RECT, way: Way) -> Option<f32> {
    let within = |a: &RECT, b: &RECT| {
        a.left >= b.left && a.right <= b.right && a.top >= b.top && a.bottom <= b.bottom
    };
    // Turn every direction into the same one: along, then across.
    let flat = |r: &RECT| match way {
        Way::Left => (-r.right, -r.left, r.top, r.bottom),
        Way::Up => (-r.bottom, -r.top, r.left, r.right),
        Way::Down => (r.top, r.bottom, r.left, r.right),
        _ => (r.left, r.right, r.top, r.bottom),
    };
    let (a, b) = (flat(from), flat(to));
    // A button that lies on a row is to the right of the row's own middle.
    let nested = matches!(way, Way::Left | Way::Right) && (within(from, to) || within(to, from));
    if b.0 + b.1 <= a.0 + a.1 || (b.0 < a.1 - 2 && !nested) {
        return None;
    }
    let gap = (b.0 - a.1).max(0) as f32;
    let aside = (b.2 - a.3).max(a.2 - b.3).max(0) as f32;
    let middle = ((b.2 + b.3) - (a.2 + a.3)).abs() as f32 / 2.;
    Some(gap + aside * 2. + middle * 0.05)
}

impl App {
    fn place_window(&self, place: Place) -> Option<HWND> {
        match place {
            Place::Dock(s) => self.screens.get(s)?.dock.as_ref().map(|d| d.0.hwnd()),
            Place::Notch(s) => self.screens.get(s)?.notch.as_ref().map(|n| n.0.hwnd()),
            Place::Side => Some(self.side.hwnd()),
        }
    }
    fn place_of(&self, hwnd: HWND) -> Option<Place> {
        match self.role(hwnd)? {
            Role::Dock(s) => Some(Place::Dock(s)),
            Role::Notch(s) => Some(Place::Notch(s)),
            Role::Side => Some(Place::Side),
            _ => None,
        }
    }
    /// The keyboard is on this surface, which then stays where it is.
    pub fn keyed(&self, place: Place) -> bool {
        self.access.keys.as_ref().is_some_and(|k| k.place == place)
    }
    /// The keyboard is on this target.
    pub fn keyed_to(&self, what: What) -> bool {
        let keys = self.access.keys.as_ref();
        keys.is_some_and(|k| k.id != 0 && k.what == what)
    }
    /// Bring the keyboard to one target of a surface.
    pub fn keys_on(&mut self, place: Place, what: What) -> Result<()> {
        let tree = self.place_window(place).map(|hwnd| self.list_of(hwnd));
        let to = tree.and_then(|t| Some(t.items.iter().find(|e| e.what == Some(what))?.id));
        self.keys_enter(place, to)
    }
    /// The surfaces that can be gone to now, on the display being used.
    fn places(&self) -> Vec<Place> {
        let order = self.connected();
        let rects: Vec<RECT> = order.iter().map(|s| self.screens[*s].rect).collect();
        let here = screens::pointer(&rects).map(|i| order[i]);
        let on = |has: &dyn Fn(usize) -> bool| {
            here.filter(|s| has(*s))
                .or_else(|| order.iter().copied().find(|s| has(*s)))
        };
        let dock = on(&|s| self.screens[s].dock.is_some() && self.screens[s].dock_wanted);
        let has_notch = |s: usize| self.screens[s].notch.is_some() && self.screens[s].notch_wanted;
        let notch = self
            .listener()
            .filter(|&s| has_notch(s))
            .or_else(|| on(&has_notch));
        let side = self.bar.prefs.side_notch && self.side_notch.wanted();
        [
            dock.map(Place::Dock),
            notch.map(Place::Notch),
            side.then_some(Place::Side),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
    /// The shortcut: to the first surface, then on to the next.
    pub fn reach(&mut self) -> Result<()> {
        let places = self.places();
        let at = self.access.keys.as_ref().map(|k| k.place);
        let next = match at.and_then(|at| places.iter().position(|p| *p == at)) {
            Some(i) => places.get((i + 1) % places.len()),
            None => places.first(),
        };
        match next.copied() {
            Some(place) => self.keys_enter(place, None),
            None => Ok(()),
        }
    }
    /// Bring the keyboard to a surface, and to one element of it.
    fn keys_enter(&mut self, place: Place, to: Option<i32>) -> Result<()> {
        let (back, target) = match self.access.keys.take() {
            Some(k) if k.place == place => {
                self.access.keys = Some(k);
                self.keys_aim(to);
                return Ok(());
            }
            Some(k) => {
                self.keys_close(&k);
                (k.back, k.target)
            }
            None => {
                if self.visible {
                    self.close(true, false)?
                }
                (
                    unsafe { GetForegroundWindow() }.0 as isize,
                    Target::capture(),
                )
            }
        };
        self.dismiss_popup();
        self.hide_card();
        let opened = match place {
            Place::Dock(s) => {
                self.dock_at = s;
                self.screens[s].edges.keyed = true;
                let surface = self.screens[s].dock_surface_mut();
                surface.dirty = true;
                surface.show_quiet();
                false
            }
            Place::Notch(s) => {
                self.notch_at = s;
                self.hover_panel = None;
                if self.recorder.is_active() {
                    self.recording_panel(None, Some(s));
                }
                let rest = matches!(self.island().state, State::Rest | State::Glance);
                let steps = &self.island().steps;
                if rest && steps.shows() {
                    // What Ask says comes first: what can be done about it
                    // stands on the line, or its steps under it.
                    if steps.speaks() && steps.listed() > 0 {
                        self.island_state(State::Steps)
                    }
                } else if rest {
                    self.open_default_tab()
                }
                rest
            }
            Place::Side => {
                let shut = !self.side_notch.open;
                if shut {
                    self.open_side()
                }
                shut
            }
        };
        self.access.keys = Some(Keys {
            place,
            id: 0,
            what: What::Tile(0),
            at: RECT::default(),
            back,
            target,
            opened,
            menu: false,
            preview: None,
        });
        if let Some(hwnd) = self.place_window(place) {
            self.take_front(hwnd)
        }
        self.keys_aim(to);
        Ok(())
    }
    /// Only the interactive shell ever takes the keyboard from an app.
    pub fn take_front(&self, hwnd: HWND) {
        if self.items.live {
            unsafe {
                let _ = SetForegroundWindow(hwnd);
                let _ = SetFocus(Some(hwnd));
            }
        }
    }
    fn keys_tree(&self) -> Option<Tree> {
        let k = self.access.keys.as_ref()?;
        let hwnd = match k.what {
            What::Preview(_) => self.previews.hwnd(),
            _ => self.place_window(k.place),
        };
        Some(self.list_of(hwnd?))
    }
    /// Go to an element by its number, or to where the surface begins.
    fn keys_aim(&mut self, to: Option<i32>) {
        let Some(tree) = self.keys_tree() else { return };
        // While the Notch opens, its controls appear from the middle out. The
        // keyboard waits for the tab instead of taking whichever is first, and
        // under a question for the safe answer. Wait for Save even if
        // Discard comes into reach a frame earlier.
        let recording = matches!(k_place(self), Some(Place::Notch(s)) if
            self.screens[s].island().recording_controls());
        let tabbed = matches!(k_place(self), Some(Place::Notch(s)) if {
            let island = self.screens[s].island();
            island.state == State::Expanded
                || island.state == State::Steps && island.steps.asks()
        });
        let start = || {
            // The tab of an open view, or the first tool or app of the Dock,
            // even where the clock stands before it.
            let first = |e: &Element| {
                (e.part == Part::Tab && e.chosen == Some(true))
                    || recording && e.what == Some(What::Notch(Control::Accept))
                    || matches!(
                        e.what,
                        Some(What::Tile(_) | What::Notch(Control::Answer(0)))
                    )
            };
            let mut all = (1..tree.items.len()).filter(|i| tree.items[*i].reachable());
            all.clone()
                .find(|i| first(&tree.items[*i]))
                .or_else(|| all.next().filter(|_| !tabbed && !recording))
        };
        if let Some(i) = to.and_then(|id| tree.find(id)).or_else(start) {
            self.keys_to(&tree, &tree.items[i])
        }
        self.keys_told()
    }
    /// The keyboard is on an element. It lights up as under the pointer.
    fn keys_to(&mut self, tree: &Tree, e: &Element) {
        let (Some(what), Some(k)) = (e.what, &mut self.access.keys) else {
            return;
        };
        (k.id, k.what, k.at) = (e.id, what, ringed(tree, e));
        match (k.place, what) {
            (Place::Dock(s), What::Tile(i)) => {
                self.hide_card();
                let dock = self.screens[s].dock_mut();
                dock.hover = Some(dock.center(i))
            }
            (Place::Dock(s), What::Instrument(part)) => {
                self.hide_card();
                let dock = self.screens[s].dock_mut();
                dock.hover = Some(dock.utility_anchor(part))
            }
            (Place::Notch(s), What::Notch(control)) => {
                let island = self.screens[s].island_mut();
                island.hover.target = Some(control);
                // A power choice waits for its second press only while the
                // keyboard is on it.
                if !matches!(control, Control::PowerChoice(i) if island.tray.armed == Some(i)) {
                    island.tray.armed = None
                }
            }
            (Place::Side, What::Side(hit)) => self.side_notch.over = Some(hit),
            (_, What::Preview(spot)) => self.previews.choose(Some(spot)),
            _ => {}
        }
        self.keys_dirty()
    }
    /// The surface the keyboard is on is drawn again.
    fn keys_dirty(&mut self) {
        match self.access.keys.as_ref().map(|k| k.place) {
            Some(Place::Dock(s)) => self.screens[s].dock_surface_mut().dirty = true,
            Some(Place::Notch(s)) => self.screens[s].notch_surface_mut().dirty = true,
            Some(Place::Side) => self.side.dirty = true,
            None => {}
        }
    }
    /// Tell a client at once where the keyboard is now.
    fn keys_told(&mut self) {
        if !listening() {
            return;
        }
        let hwnd = self.access.keys.as_ref().and_then(|k| match k.what {
            What::Preview(_) => self.previews.hwnd(),
            _ => self.place_window(k.place),
        });
        if let Some(hwnd) = hwnd {
            self.tell(&record(hwnd))
        }
    }
    /// The surface may have changed under the keyboard: rows come and go, and
    /// what opens takes a moment. Keep to the same element, or go to the one
    /// nearest to where it was.
    pub fn keys_settle(&mut self) {
        let Some(tree) = self.keys_tree() else { return };
        let Some(k) = &self.access.keys else { return };
        let (id, was) = (k.id, k.at);
        // During the first frames of an expanding card, its buttons can
        // still be outside the panel. Wait for Close rather than moving
        // to the nearest tab (or the button at the previous location).
        let reviewing = match k.place {
            Place::Notch(s) => self.screens[s].island().agents.approval.is_some(),
            Place::Side => self.side_notch.approval.is_some(),
            _ => false,
        };
        // Next locks while the new page is being read. Keep its focus
        // until the button disappears on the final page.
        if reviewing
            && tree.find(id).is_none_or(|i| {
                let e = &tree.items[i];
                !e.reachable()
                    && !matches!(
                        e.what,
                        Some(
                            What::Notch(Control::Review(island::Review::Next))
                                | What::Side(side::Hit::Review(island::Review::Next))
                        )
                    )
            })
        {
            if let Some(cancel) = tree.items.iter().find(|e| {
                matches!(
                    e.what,
                    Some(
                        What::Notch(Control::Review(island::Review::Cancel))
                            | What::Side(side::Hit::Review(island::Review::Cancel))
                    )
                )
            }) {
                self.keys_to(&tree, cancel);
            }
            return;
        }
        if id == 0 {
            return self.keys_aim(None);
        }
        let to = tree.find(id).or_else(|| {
            let far = |r: &RECT| {
                let (x, y) = (r.left + r.right, r.top + r.bottom);
                (x - was.left - was.right).abs() + (y - was.top - was.bottom).abs()
            };
            (1..tree.items.len())
                .filter(|i| tree.items[*i].reachable())
                .min_by_key(|i| far(&tree.items[*i].bounds))
        });
        if let Some(e) = to.map(|i| &tree.items[i]) {
            if e.id != id || ringed(&tree, e) != was {
                self.keys_to(&tree, e)
            }
        }
    }
    /// A menu opened from a surface gives the keyboard back to it.
    pub(super) fn keys_pass(&mut self) -> Result<()> {
        let Some(k) = self.access.keys.as_mut().filter(|k| k.menu) else {
            return Ok(());
        };
        if self.popup.is_some() {
            return Ok(());
        }
        k.menu = false;
        let place = k.place;
        let front = unsafe { GetForegroundWindow() };
        if front == self.menu.hwnd() || front.is_invalid() || !self.items.live {
            if let Some(hwnd) = self.place_window(place) {
                self.take_front(hwnd)
            }
            self.keys_told()
        } else if self.place_window(place) != Some(front) {
            self.keys_leave(false)
        }
        Ok(())
    }
    /// A surface's window has lost the keyboard.
    pub fn keys_lost(&mut self, hwnd: HWND) {
        let front = unsafe { GetForegroundWindow() };
        let ours = self
            .access
            .keys
            .as_ref()
            .is_some_and(|k| self.place_window(k.place) == Some(hwnd));
        if ours && front != hwnd && front != self.menu.hwnd() {
            self.keys_leave(false)
        }
    }
    /// Take the keyboard off the shell's surfaces, and close what was opened
    /// for it. `restore` gives it back to the window it came from.
    pub fn keys_leave(&mut self, restore: bool) {
        let Some(k) = self.access.keys.take() else {
            return;
        };
        if restore {
            self.keys_return(&k)
        }
        self.keys_close(&k)
    }
    fn keys_return(&self, k: &Keys) {
        if !self.items.live {
            return;
        }
        let front = unsafe { GetForegroundWindow() };
        if self.owns(front.0 as isize) || front.is_invalid() {
            unsafe {
                match k.target {
                    Some(target) => {
                        let _ = target.restore(front, false);
                    }
                    // An elevated window's field cannot be read. It is still
                    // the window to go back to.
                    None if IsWindow(Some(k.back())).as_bool() => {
                        let _ = SetForegroundWindow(k.back());
                    }
                    None => {
                        let _ = SetForegroundWindow(GetShellWindow());
                    }
                }
            }
        }
    }
    fn keys_close(&mut self, k: &Keys) {
        if k.preview.is_some() {
            self.close_preview(false)
        }
        match k.place {
            Place::Dock(s) => {
                self.hide_card();
                self.screens[s].edges.keyed = false;
                if let Some((surface, dock)) = &mut self.screens[s].dock {
                    dock.hover = None;
                    surface.dirty = true
                }
            }
            Place::Notch(s) => {
                let Some((surface, island)) = &mut self.screens[s].notch else {
                    return;
                };
                island.hover.target = None;
                surface.dirty = true;
                let list = island.state == State::Steps && !island.steps.asks();
                if k.opened && (island.state == State::Expanded || list) {
                    self.notch_at = s;
                    self.island_state(State::Rest)
                }
            }
            Place::Side => {
                self.side_notch.over = None;
                if k.opened && !self.side_notch.pinned {
                    self.side_notch.open = false
                }
                self.side.dirty = true
            }
        }
    }
    /// Where a menu opens: at the element the keyboard is on, or else at the
    /// pointer.
    pub fn menu_point(&self) -> Option<POINT> {
        if let Some(k) = self.access.keys.as_ref().filter(|k| k.id != 0) {
            return Some(POINT {
                x: (k.at.left + k.at.right) / 2,
                y: (k.at.top + k.at.bottom) / 2,
            });
        }
        let mut at = POINT::default();
        unsafe { GetCursorPos(&mut at) }.is_ok().then_some(at)
    }

    /// A key came to a surface the keyboard is on.
    pub fn keys_key(
        &mut self,
        key: VIRTUAL_KEY,
        ctrl: bool,
        shift: bool,
        held: bool,
    ) -> Result<()> {
        if self.side_typing() && self.side_key(key, ctrl, shift)? {
            return Ok(());
        }
        let Some(k) = &self.access.keys else {
            return Ok(());
        };
        let (what, preview) = (k.what, k.preview);
        if let What::Preview(Spot::Folder(spot)) = what {
            return self.keys_in_folder(spot, key, ctrl, shift, held);
        }
        let review = match k.place {
            Place::Notch(s) if self.screens[s].island().agents.approval.is_some() => Some(false),
            Place::Side if self.side_notch.approval.is_some() => Some(true),
            _ => None,
        };
        if let Some(side) = review {
            let action = match key {
                VK_ESCAPE => Some(island::Review::Cancel),
                VK_NEXT | VK_PRIOR if held => return Ok(()),
                VK_NEXT => Some(island::Review::Next),
                VK_PRIOR => Some(island::Review::Back),
                _ => None,
            };
            if let Some(action) = action {
                self.review_press(action, side);
                self.keys_settle();
                self.keys_told();
                return Ok(());
            }
        }
        match key {
            VK_ESCAPE if preview.is_some() => {
                self.keys_preview_done();
                return Ok(());
            }
            VK_ESCAPE if self.card.is_some() => {
                self.hide_card();
                return Ok(());
            }
            VK_ESCAPE => {
                let notch = matches!(k.place, Place::Notch(_));
                self.keys_leave(true);
                if notch {
                    self.deed_escaped()
                }
                return Ok(());
            }
            // Held down, it is one press.
            VK_RETURN | VK_SPACE if held => return Ok(()),
            VK_RETURN | VK_SPACE => return self.keys_press(ctrl),
            VK_APPS => return self.keys_menu(),
            VK_F10 if shift => return self.keys_menu(),
            _ => {}
        }
        // The card of a folder that is not there yet is not waited for by
        // somebody who goes on.
        if preview.is_some() && !matches!(what, What::Preview(_)) && key != VK_UP {
            if let Some(k) = &mut self.access.keys {
                k.preview = None
            }
            self.close_preview(false)
        }
        let Some(k) = &self.access.keys else {
            return Ok(());
        };
        if let (Place::Notch(_), Some(i)) = (k.place, self.deed_digit(key)) {
            // The window it is done to has the keyboard back first.
            if !held && self.deed_steps().settled() {
                self.keys_leave(true);
                self.deed_answer(Some(i))
            }
            return Ok(());
        }
        if let (Place::Notch(s), VK_V, true) = (k.place, key, ctrl) {
            if !held && self.shelf_shows(s) {
                self.shelf_paste()
            }
            return Ok(());
        }
        let Some(tree) = self.keys_tree() else {
            return Ok(());
        };
        let Some(from) = tree.find(k.id) else {
            self.keys_settle();
            return Ok(());
        };
        let e = &tree.items[from];
        let steps = match key {
            VK_UP => 1.,
            VK_DOWN => -1.,
            VK_PRIOR => 5.,
            VK_NEXT => -5.,
            _ => 0.,
        };
        if let Some(level) = e.level.filter(|_| steps != 0.) {
            let to = (level.now + steps * level.step).clamp(0., level.most);
            self.set_level(k.place, what, to)?;
            self.keys_told();
            return Ok(());
        }
        match (key, what) {
            (VK_UP, What::Tile(i)) => return self.keys_preview(i),
            (VK_DOWN, What::Preview(_)) => {
                self.keys_preview_done();
                return Ok(());
            }
            _ => {}
        }
        let to = way(key, shift).and_then(|way| step(&tree, from, way));
        if let Some(to) = to.map(|i| &tree.items[i]) {
            let along = e.part == Part::Tab && to.part == Part::Tab;
            self.keys_to(&tree, to);
            // Going along the tabs shows each, as tabs do everywhere.
            if along {
                self.press(k_place(self), to.what, false)?;
                self.keys_settle()
            }
            self.keys_told()
        }
        Ok(())
    }
    /// The windows of the app the keyboard is on, above its tile, or what came
    /// last into the folder there.
    fn keys_preview(&mut self, tile: usize) -> Result<()> {
        let Some(Place::Dock(s)) = k_place(self) else {
            return Ok(());
        };
        let key = cockpit::tile_key(s, tile);
        if !self.bar.prefs.window_previews || !self.has_preview(key) {
            return Ok(());
        }
        self.previews.phase = window_preview::Phase::Open { tile: key };
        if self.folder_under(key).is_some() {
            // The keyboard goes up when there is a card to go to.
            if let Some(k) = &mut self.access.keys {
                k.preview = Some(key)
            }
            self.open_folder_card(key, now());
            return Ok(());
        }
        self.open_preview(key)?;
        let Some(k) = self
            .access
            .keys
            .as_mut()
            .filter(|_| self.previews.card().is_some())
        else {
            return Ok(());
        };
        k.preview = Some(key);
        k.what = What::Preview(Spot::Tile(0));
        self.keys_aim(None);
        Ok(())
    }
    /// Back down from the previews to the tile they are of.
    fn keys_preview_done(&mut self) {
        let Some(k) = &mut self.access.keys else {
            return;
        };
        let Some(key) = k.preview.take() else { return };
        self.close_preview(false);
        self.keys_onto(What::Tile(cockpit::tile_of(key).1))
    }
    /// Put the keyboard on something, wherever it was.
    fn keys_onto(&mut self, what: What) {
        let Some(k) = &mut self.access.keys else {
            return;
        };
        k.what = what;
        let Some(tree) = self.keys_tree() else { return };
        if let Some(e) = tree.items.iter().find(|e| e.what == Some(what)) {
            self.keys_to(&tree, e)
        }
        self.keys_told()
    }
    /// The card of a folder is there. The keyboard goes onto it where it is
    /// what asked for it.
    pub fn keys_on_card(&mut self, tile: usize, spot: At) {
        let keys = self.access.keys.as_ref();
        if keys.is_some_and(|k| k.preview == Some(tile)) {
            self.keys_onto(What::Preview(Spot::Folder(spot)))
        }
    }
    /// A key on the card of a folder. The newest file is on top, and the
    /// folder at the foot, nearest to the Dock.
    fn keys_in_folder(
        &mut self,
        on: At,
        key: VIRTUAL_KEY,
        ctrl: bool,
        shift: bool,
        held: bool,
    ) -> Result<()> {
        let Some((card, ..)) = self.previews.glance() else {
            self.keys_preview_done();
            return Ok(());
        };
        if ctrl && key == VK_C {
            let file = card.of(on).and_then(|i| card.file(i));
            if let Some(file) = file.map(|f| f.0.to_path_buf()).filter(|_| !held) {
                self.copy_files(vec![file])
            }
            return Ok(());
        }
        if matches!(key, VK_RETURN | VK_SPACE) && held {
            return Ok(());
        }
        if let Some(i) = card.looks_at() {
            return self.keys_in_file(i, on, key, shift);
        }
        let row = |i: usize| match i < card.len() {
            true => At::File(i),
            false => At::Whole,
        };
        let at = card.of(on).unwrap_or(card.len());
        let to = match key {
            VK_ESCAPE => None,
            VK_DOWN if on == At::Whole => None,
            VK_DOWN => Some(row(at + 1)),
            VK_UP => Some(row(at.saturating_sub(1))),
            VK_HOME => Some(row(0)),
            VK_END => Some(At::Whole),
            VK_RIGHT if on == At::File(at) => Some(At::Eye(at)),
            VK_LEFT if on == At::Eye(at) => Some(At::File(at)),
            VK_TAB if on == At::Whole => Some(row(0)),
            VK_TAB => Some(At::Whole),
            VK_SPACE | VK_RETURN if on == At::Eye(at) => return self.keys_look(at),
            VK_SPACE if on != At::Whole => return self.keys_look(at),
            VK_SPACE | VK_RETURN => return self.keys_press(false),
            _ => return Ok(()),
        };
        match to {
            Some(to) => self.keys_onto(What::Preview(Spot::Folder(to))),
            None => self.keys_preview_done(),
        }
        Ok(())
    }
    /// Look into a file of the card that the keyboard is on.
    fn keys_look(&mut self, i: usize) -> Result<()> {
        self.card_press(At::Eye(i))?;
        self.keys_onto(What::Preview(Spot::Folder(At::Body)));
        Ok(())
    }
    /// A key while a file is looked at. The arrows go on to the next one.
    fn keys_in_file(&mut self, i: usize, on: At, key: VIRTUAL_KEY, shift: bool) -> Result<()> {
        let glides = !self.reduce;
        match key {
            VK_SPACE | VK_RETURN if on == At::Open => return self.keys_press(false),
            VK_RETURN if on == At::Body => {
                self.keys_onto(What::Preview(Spot::Folder(At::Open)));
                return self.keys_press(false);
            }
            VK_ESCAPE | VK_SPACE | VK_RETURN if key == VK_ESCAPE || !matches!(on, At::In(_)) => {
                self.card_press(At::Back)?;
                self.keys_onto(What::Preview(Spot::Folder(At::File(i))))
            }
            VK_SPACE | VK_RETURN => {
                self.card_press(on)?;
                self.keys_onto(What::Preview(Spot::Folder(At::Body)))
            }
            VK_UP | VK_LEFT | VK_DOWN | VK_RIGHT => {
                let on = matches!(key, VK_DOWN | VK_RIGHT);
                if self.previews.change(|g| g.look_on(on, now())) == Some(true) {
                    self.keys_onto(What::Preview(Spot::Folder(At::Body)))
                }
            }
            VK_PRIOR | VK_NEXT => {
                self.previews.change(|g| g.page(key == VK_NEXT, glides));
            }
            VK_HOME | VK_END => {
                self.previews.change(|g| g.end(key == VK_END));
            }
            VK_TAB => {
                let Some(tree) = self.keys_tree() else {
                    return Ok(());
                };
                let all: Vec<_> = tree.items.iter().filter_map(|e| e.what).collect();
                let at = all.iter().position(|w| Some(*w) == self.keys_what());
                let by = if shift { all.len() - 1 } else { 1 };
                if let Some(at) = at {
                    self.keys_onto(all[(at + by) % all.len()])
                }
            }
            _ => {}
        }
        Ok(())
    }
    /// What the keyboard is on.
    pub fn keys_what(&self) -> Option<What> {
        self.access.keys.as_ref().map(|k| k.what)
    }
    fn keys_press(&mut self, ctrl: bool) -> Result<()> {
        let Some(k) = &self.access.keys else {
            return Ok(());
        };
        let (place, what) = (Some(k.place), Some(k.what));
        if k.id == 0 {
            return Ok(());
        }
        if self.stays(k.place, k.what) {
            self.press(place, what, ctrl)?;
            if let Some(k) = &mut self.access.keys {
                k.menu |= self.popup.is_some()
            }
            self.keys_settle();
            self.keys_told();
            return Ok(());
        }
        // What it does is done to, or over, the window the keyboard came
        // from, as it is for a click. So that window has it back first.
        if let Some(k) = self.access.keys.take() {
            self.keys_return(&k);
            let done = self.press(place, what, ctrl);
            self.keys_close(&k);
            return done;
        }
        Ok(())
    }
    /// Whether the keyboard stays on the surface after this is pressed.
    fn stays(&self, place: Place, what: What) -> bool {
        use side::Hit;
        match (place, what) {
            (Place::Dock(s), What::Tile(i)) => {
                let dock = self.screens[s].dock();
                let tile = dock.apps.get(i.wrapping_sub(dock.suite_count()));
                tile.is_some_and(|t| t.kind == ItemKind::Widget)
            }
            (_, What::Instrument(_)) => true,
            (_, What::Preview(spot)) => match spot {
                Spot::Close(_) => true,
                // What opens takes the keyboard with it.
                Spot::Folder(spot) => !matches!(spot, At::File(_) | At::Whole | At::Open),
                Spot::Tile(_) => false,
            },
            (Place::Notch(s), What::Notch(control)) => {
                let island = self.screens[s].island();
                match control {
                    Control::HubShortcut(i) => island.hub.get(i).is_some_and(|t| t.on.is_some()),
                    Control::Quick(i) => island
                        .quick(i)
                        .is_some_and(|q| matches!(q.2.as_str(), "On" | "Off")),
                    // It does nothing yet, so the keyboard waits with it.
                    Control::Answer(_) => !island.steps.settled(),
                    Control::Expand
                    | Control::Steps
                    | Control::Jobs
                    | Control::Command(2)
                    | Control::Tab(_)
                    | Control::Widget(_)
                    | Control::Item(_)
                    | Control::SwitchHub
                    | Control::CustomizeStrip
                    | Control::Scrub
                    | Control::Level(_)
                    | Control::Media(_)
                    | Control::StopTimer(_)
                    | Control::TrayPage
                    | Control::PowerOptions
                    | Control::PowerChoice(_)
                    | Control::AgentPage
                    | Control::Decision(..)
                    | Control::Review(_)
                    | Control::History(_)
                    | Control::EditCompare
                    | Control::VoiceEngine
                    | Control::VoiceStyle
                    | Control::ChooseStyle(_) => true,
                    _ => false,
                }
            }
            (_, What::Side(hit)) => match hit {
                Hit::View(_)
                | Hit::Previous
                | Hit::Next
                | Hit::Pin
                | Hit::Tab
                | Hit::Write
                | Hit::Send
                | Hit::Start(_)
                | Hit::Halt
                | Hit::Decide(..)
                | Hit::Review(_)
                | Hit::Choose(..) => true,
                Hit::Row(i) => {
                    let n = &self.side_notch;
                    let timer = |t: &side::Item| matches!(t.target, side::Target::Timer(..));
                    n.view == SideView::Live && n.items.get(i).is_some_and(timer)
                }
                _ => false,
            },
            _ => false,
        }
    }
    /// The menu of the element the keyboard is on.
    fn keys_menu(&mut self) -> Result<()> {
        let Some(k) = &self.access.keys else {
            return Ok(());
        };
        match (k.place, k.what) {
            (Place::Dock(s), What::Tile(i)) => {
                self.dock_at = s;
                self.show_popup(i)?
            }
            (Place::Dock(s), What::Instrument(part)) => {
                self.dock_at = s;
                let x = self.dock().utility_anchor(part);
                self.show_surface_popup(x)?
            }
            (Place::Notch(s), What::Notch(control)) => {
                self.notch_at = s;
                match control {
                    Control::Quick(0..=2) | Control::Level(_) | Control::CustomizeStrip => {
                        self.strip_menu()?
                    }
                    Control::HubShortcut(i) => self.shortcut_menu(i)?,
                    Control::TrayItem(i, _) => self.tray_action(Some((i, true))),
                    Control::Item(i) => self.shelf_menu(s, i)?,
                    _ if self.shelf_shows(s) => self.shelf_space_menu()?,
                    _ => {}
                }
            }
            _ => {}
        }
        if let Some(k) = &mut self.access.keys {
            k.menu |= self.popup.is_some()
        }
        Ok(())
    }

    // ---- What a press does, from a key or from a screen reader ----

    fn press(&mut self, place: Option<Place>, what: Option<What>, ctrl: bool) -> Result<()> {
        match (place, what) {
            (Some(Place::Dock(s)), Some(What::Tile(i))) => {
                self.dock_at = s;
                let dock = self.dock_mut();
                // The icon gives and hops as it does under a click.
                let (over, x) = (dock.hover, dock.center(i));
                dock.start(x, dock::FLOOR);
                dock.finish(x, dock::FLOOR);
                dock.hover = over;
                let tool = dock.suite_slot_at(i);
                self.screens[s].dock_surface_mut().dirty = true;
                match tool {
                    Some(slot) => self.suite(slot),
                    None => self.dock_app(i, if ctrl { Action::New } else { Action::Primary }),
                }
            }
            (Some(Place::Dock(s)), Some(What::Instrument(part))) => {
                self.dock_at = s;
                self.open_instrument(s, part)
            }
            (Some(Place::Notch(s)), Some(What::Notch(control))) => {
                self.notch_at = s;
                self.screens[s].notch_surface_mut().dirty = true;
                self.island_click(control)
            }
            (_, Some(What::Side(hit))) => self.side_press(hit),
            (_, Some(What::Search(hit))) => {
                if let launcher::Hit::Row(i) = hit {
                    self.bar.select(i)
                }
                self.search.dirty = true;
                self.bar_click(hit)
            }
            (_, Some(What::Menu(i))) => {
                if let Some(m) = &mut self.popup {
                    m.selected = i
                }
                self.popup_action()
            }
            (_, Some(What::Preview(spot))) => self.preview_press(spot),
            (_, Some(What::Capture(act))) => {
                capture::overlay::press(act);
                Ok(())
            }
            _ => Ok(()),
        }
    }
    /// Set what a slider sets.
    fn set_level(&mut self, place: Place, what: What, to: f64) -> Result<()> {
        match (place, what) {
            (Place::Dock(s), What::Tile(i)) => {
                let dock = self.screens[s].dock();
                let tile = dock.apps.get(i.wrapping_sub(dock.suite_count()));
                if tile.is_some_and(|t| t.id == dock::VOLUME) {
                    self.set_volume(to as f32 / 100.)
                }
            }
            (Place::Notch(s), What::Notch(Control::Level(i))) => {
                let island = self.screens[s].island_mut();
                let Some((id, _, shown)) = island.quick(i).cloned() else {
                    return Ok(());
                };
                if self.control.is_some() || !self.bar.writable {
                    return Ok(());
                }
                // It shows at once, and Windows' own answer replaces it.
                island.level = Some((i, to as f32 / 100., shown));
                self.screens[s].notch_surface_mut().dirty = true;
                self.change_control(id, format!("{}%", to.round()))
            }
            (Place::Notch(s), What::Notch(Control::Scrub)) => {
                let island = self.screens[s].island_mut();
                let part = (to as f32 / island.player.duration.max(1.)).clamp(0., 1.);
                island.progress = part;
                self.screens[s].notch_surface_mut().dirty = true;
                self.media.seek(part)
            }
            _ => {}
        }
        Ok(())
    }
    /// Do what a client asked of an element.
    pub(super) fn access_do(&mut self, hwnd: HWND, e: &Element, verb: Verb) -> Result<()> {
        if let Some(What::Switcher(index)) = e.what {
            if self.switcher.owns(hwnd) {
                match verb {
                    Verb::Press => self.switch_choose(index, true),
                    Verb::Choose | Verb::Focus => self.switch_choose(index, false),
                    _ => {}
                }
            }
            return Ok(());
        }
        let place = self.place_of(hwnd);
        match verb {
            // It is as asked already.
            Verb::Open(on) if e.open == Some(on) => Ok(()),
            Verb::Choose if e.chosen == Some(true) => Ok(()),
            Verb::Choose if matches!(e.what, Some(What::Search(launcher::Hit::Row(_)))) => {
                self.access_focus(place, e)
            }
            Verb::Choose if matches!(e.what, Some(What::Preview(_))) => {
                if let Some(What::Preview(spot)) = e.what {
                    self.previews.choose(Some(spot))
                }
                Ok(())
            }
            Verb::Press | Verb::Flip | Verb::Choose | Verb::Open(_) => match e.what {
                Some(What::Widget(action)) => self.widget_press(hwnd, action),
                what => self.press(place, what, false),
            },
            Verb::Focus => self.access_focus(place, e),
            // Only long lists have more than one chosen, or rows out of
            // sight. The shell has none.
            Verb::Add(_) | Verb::Reveal => Ok(()),
            Verb::Level(to) => match (place, e.what) {
                (Some(place), Some(what)) => self.set_level(place, what, to),
                _ => Ok(()),
            },
            Verb::Write(text) if place == Some(Place::Side) => {
                self.side_write(&text);
                Ok(())
            }
            Verb::Write(text) => {
                match &mut self.bar.argument {
                    Some(argument) => *argument = text,
                    None => self.bar.set(&text),
                }
                self.search.dirty = true;
                Ok(())
            }
        }
    }
    fn access_focus(&mut self, place: Option<Place>, e: &Element) -> Result<()> {
        match e.what {
            Some(What::Search(launcher::Hit::Row(i))) => {
                self.bar.select(i);
                self.access.in_results = true;
                self.search.dirty = true
            }
            Some(What::Search(launcher::Hit::Input)) => self.access.in_results = false,
            Some(What::Menu(i)) => {
                if let Some(m) = &mut self.popup {
                    m.selected = i;
                    self.menu.dirty = true
                }
            }
            Some(What::Preview(spot)) => self.previews.choose(Some(spot)),
            _ => {
                if let Some(place) = place {
                    return self.keys_enter(place, Some(e.id));
                }
            }
        }
        Ok(())
    }
}
fn k_place(app: &App) -> Option<Place> {
    app.access.keys.as_ref().map(|k| k.place)
}
