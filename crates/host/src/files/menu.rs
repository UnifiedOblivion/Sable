//! The menu of a right click on the display. What stands in it and what a
//! key does there is the files crate's. Here it gets a window, a place, and
//! somebody to carry out what was chosen.
//!
//! Its window is made in a quiet moment before anybody asks, and drawn once
//! while it is hidden. When the button is let go there is only the picture
//! left to make, so the menu is there with the next refresh.
use super::*;
use ::files::menu as model;
use frame::Event;
use model::{Can, Errand, Menu, MenuSkin, On, Said, Wish};

mod card;
mod hands;
mod others;
mod spoken;
#[cfg(test)]
pub mod tests;
pub use hands::{Hands, OnlyCopies};

/// Around the card, for the shadow it casts.
const PAD: f32 = 20.;
/// How high the first page is made while nobody knows what will be on it.
const LIKELY: f32 = 560.;

/// The window menus stand in. One is enough for all windows of Files.
struct Sheet {
    hwnd: HWND,
    owner: HWND,
    screen: Screen,
    /// Another device draws by now, and this is still of the one before.
    old: bool,
}
/// The menu that is open.
pub struct Open {
    pub menu: Menu,
    pub owner: HWND,
    /// The corner of its card on the displays, in pixels.
    pub corner: (i32, i32),
    pub scale: f32,
    pub dirty: bool,
    moving: bool,
    drawn: f64,
    period: f64,
    /// Where the pointer was last. Windows says it moved when a window came
    /// up under it.
    pointer: Option<(i32, i32)>,
    /// How high the card was when its window was last put in its place.
    placed: f32,
    asking: others::Asking,
}
pub struct Menus {
    sheet: Option<Sheet>,
    /// Its window could not be made ahead.
    failed: bool,
    pub open: Option<Open>,
    skin: MenuSkin,
    look: render::Look,
    theme: Option<ContrastTheme>,
    pub hands: Box<dyn Hands>,
    pub others: others::Others,
    /// How long the last one took from the wish to its picture, in seconds.
    #[cfg(test)]
    pub took: f64,
}
impl Menus {
    pub fn new(prefs: &Preferences) -> Self {
        let look = prefs.look(SurfaceId::Popups);
        Self {
            sheet: None,
            failed: false,
            open: None,
            skin: MenuSkin::of(look, false, prefs, None, false),
            look,
            theme: None,
            hands: Box::new(OnlyCopies),
            others: Default::default(),
            #[cfg(test)]
            took: 0.,
        }
    }
    pub fn is(&self, hwnd: HWND) -> bool {
        self.sheet.as_ref().is_some_and(|s| s.hwnd == hwnd)
    }
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
    /// Settings may have changed who is left out of the menu.
    pub fn renew_guest(&self) {
        if let Some(guest) = &self.others.guest {
            guest.renew()
        }
    }
    /// Another device draws from now on. Nobody sees the window for menus,
    /// so it goes over to that one in the next quiet moment.
    pub fn is_old(&mut self) {
        if let Some(sheet) = &mut self.sheet {
            sheet.old = true
        }
    }
    /// It can be drawn into at once.
    fn is_ready(&self) -> bool {
        self.sheet.as_ref().is_some_and(|s| !s.old)
    }
    /// The next picture that is due, and when it may be drawn.
    pub fn due(&self) -> Option<(f64, HANDLE, HWND)> {
        let (sheet, open) = (self.sheet.as_ref()?, self.open.as_ref()?);
        let next = open.drawn + open.period * 0.6;
        (open.dirty || open.moving).then(|| (next, sheet.screen.ready(), sheet.hwnd))
    }
    pub fn wakes(&self) -> Option<f64> {
        self.open.as_ref()?.menu.wake_at()
    }
    /// What the menu and its keys can offer now.
    pub fn can(&self) -> Can {
        Can {
            paste: hands::holds_files(),
            guest: self.others.guest.is_some(),
            ..self.hands.can()
        }
    }
}
fn pixels(menu_high: f32, scale: f32) -> (u32, u32) {
    let px = |u: f32| (u * scale).ceil() as u32;
    (px(model::WIDTH + 2. * PAD), px(menu_high + 2. * PAD))
}
fn draw(c: &Canvas, menu: &Menu, skin: &MenuSkin) {
    c.local(PAD, PAD, 1., || menu.draw(c, skin))
}
/// The free part of the display a point is on, in pixels.
fn work_area((x, y): (i32, i32)) -> RECT {
    use windows::Win32::Graphics::Gdi::*;
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let _ = GetMonitorInfoW(monitor, &mut info);
    }
    info.rcWork
}

impl Manager {
    /// Take the look of what pops up from Sable's settings and from Windows.
    pub fn dress_menu(&mut self, theme: Option<ContrastTheme>, opaque: bool) {
        let mut look = self.prefs.look(SurfaceId::Popups);
        if opaque && look.material.is_glass() {
            look.material = Material::Graphite
        }
        self.menus.look = look;
        self.menus.theme = theme;
        self.menu_skin();
        if let Some(open) = &mut self.menus.open {
            (open.dirty, open.placed) = (true, 0.)
        }
    }
    fn menu_skin(&mut self) {
        let (look, theme) = (self.menus.look, self.menus.theme);
        // The windows may be of something solid, and need no glass.
        let clear = look.material.is_glass() && theme.is_none();
        if clear && self.glass.is_none() && self.menus.sheet.is_some() {
            self.glass = said(Glass::new())
        }
        let backed = self.glass.is_some();
        self.menus.skin = MenuSkin::of(look, backed, &self.prefs, theme, !self.motion)
    }
    /// When the window for menus is made, and the process for what others add
    /// to them started: once a window of Files is in sight and nobody has done
    /// anything for a moment.
    pub fn menu_is_due(&self) -> Option<f64> {
        let there = self.windows.iter().any(|w| w.waits.is_none());
        let due = self.sheet_is_due() || self.menus.others.is_due();
        (there && due).then_some(self.touched + QUIET)
    }
    fn sheet_is_due(&self) -> bool {
        !self.rested && !self.menus.failed && !self.menus.is_ready()
    }
    /// The time came for something about the menu.
    pub fn menu_late(&mut self, at: f64) {
        if self.menus.wakes().is_some_and(|t| t <= at) {
            if let Some(open) = &mut self.menus.open {
                open.menu.now = at;
                open.dirty = true
            }
        }
        if self.menu_is_due().is_none_or(|t| t > at) {
            return;
        }
        self.menus.others.call();
        let owner = self.windows.last().map(|w| w.hwnd);
        if let Some(owner) = owner.filter(|_| self.sheet_is_due()) {
            // One that cannot be made is tried again when it is needed.
            self.menus.failed = said(self.make_sheet(owner)).is_none()
        }
    }
    fn make_sheet(&mut self, owner: HWND) -> Result<()> {
        let scale = frame::scale(owner);
        let size = pixels(LIKELY, scale);
        if let Some(sheet) = &mut self.menus.sheet {
            let tools = (&self.engine, &self.composer);
            sheet.screen.renew(tools, size, scale)?;
            sheet.old = false
        } else {
            let hwnd = card::window(owner)?;
            let screen = Screen::new(&self.composer, &self.engine, hwnd, size, scale)?;
            self.menus.sheet = Some(Sheet {
                hwnd,
                owner,
                screen,
                old: false,
            })
        }
        self.menu_skin();
        // The letters and marks of the first menu are what takes longest.
        let Some(i) = self.at(owner) else {
            return Ok(());
        };
        let f = &self.windows[i].files;
        let wish = Wish {
            // Of any folder, for in a place there is less to be read.
            on: On::Folder(PathBuf::new()),
            at: Default::default(),
            keys: true,
            whole: false,
            asks: None,
        };
        let menu = Menu::new(f, wish, None);
        self.paint_menu(&menu, scale)
    }
    fn paint_menu(&mut self, menu: &Menu, scale: f32) -> Result<()> {
        let Some(sheet) = &mut self.menus.sheet else {
            return Ok(());
        };
        let tools = (&*self.renderer, &self.engine, &self.composer);
        let skin = self.menus.skin;
        let size = pixels(menu.height(), scale);
        sheet
            .screen
            .frame(tools, size, scale, |c| draw(c, menu, &skin))
    }
    /// Let go of the window for menus. The next one takes a moment longer.
    pub fn drop_menu(&mut self) {
        self.close_menu(false);
        if let Some(sheet) = self.menus.sheet.take() {
            if let Some(glass) = &mut self.glass {
                glass.remove(sheet.hwnd)
            }
            let hwnd = sheet.hwnd;
            drop(sheet);
            unsafe {
                said(DestroyWindow(hwnd));
            }
        }
    }
    /// A window of Files goes, and what belongs to it with it.
    pub fn menu_owner_goes(&mut self, owner: HWND) {
        self.forget_whole(Some(owner));
        if self.menus.sheet.as_ref().is_some_and(|s| s.owner == owner) {
            self.drop_menu()
        }
        if self.windows.iter().all(|w| w.hwnd == owner) {
            self.menus.others.leave()
        }
    }

    pub fn open_menu(&mut self, owner: HWND, wish: Wish) {
        #[cfg(test)]
        let from = now();
        self.close_menu(false);
        self.forget_whole(None);
        let Some(i) = self.at(owner) else { return };
        if wish.whole && self.menus.others.shows(&wish.on) {
            let scale = self.windows[i].files.scale;
            return self.show_whole(owner, wish, scale, None);
        }
        if !self.menus.is_ready() && said(self.make_sheet(owner)).is_none() {
            return;
        }
        let f = &self.windows[i].files;
        let (scale, at) = (f.scale, wish.at);
        let last = self.menus.others.last(&wish.on);
        let mut menu = Menu::new(f, wish, last);
        menu.now = now();
        let asking = self.menus.others.ask(&menu, scale);
        // Everything from here on is in pixels of the displays.
        let px = |u: f32| (u * scale).round() as i32;
        let (x, y) = frame::on_screen(owner, (px(at.x), px(at.y)));
        let area = work_area((x, y));
        let rect = |r: RECT| {
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            ::files::Rect::new(r.left as f32, r.top as f32, w as f32, h as f32)
        };
        let work = rect(area);
        menu.set_room(work.h / scale);
        let beside = ::files::Rect::new(x as f32, y as f32, at.w * scale, at.h * scale);
        let size = (model::WIDTH * scale, menu.height() * scale);
        let ((x, y), room) = model::stand(beside, size, work);
        menu.set_room(room / scale);
        let corner = (x.round() as i32, y.round() as i32);
        self.menus.open = Some(Open {
            menu,
            owner,
            corner,
            scale,
            dirty: false,
            moving: false,
            drawn: 0.,
            period: self.windows[i].period,
            pointer: None,
            placed: 0.,
            asking,
        });
        if let Some(sheet) = &mut self.menus.sheet {
            if std::mem::replace(&mut sheet.owner, owner) != owner {
                card::give_to(sheet.hwnd, owner)
            }
        }
        // It looks as it did: the menu is a part of this window.
        frame::keep_active(Some(owner));
        said(self.draw_menu());
        self.show_menu();
        #[cfg(test)]
        {
            self.menus.took = now() - from
        }
        if access::listening() {
            self.tell_menu()
        }
    }
    fn show_menu(&mut self) {
        let Some(sheet) = &self.menus.sheet else {
            return;
        };
        let quiet = self.show == SW_SHOWNA;
        unsafe {
            let _ = ShowWindow(sheet.hwnd, SW_SHOWNA);
            if !quiet {
                // This thread has the keyboard, or it does nothing.
                let _ = SetActiveWindow(sheet.hwnd);
            }
        }
        self.glaze_menu()
    }
    /// Put the window where its card belongs, as large as it is.
    fn place_menu(&self) {
        let (Some(sheet), Some(open)) = (&self.menus.sheet, &self.menus.open) else {
            return;
        };
        let k = open.scale;
        let (w, h) = pixels(open.menu.height(), k);
        let pad = (PAD * k).round() as i32;
        let card = |u: f32| pad + (u * k).round() as i32;
        card::set_card(RECT {
            left: pad,
            top: pad,
            right: card(model::WIDTH),
            bottom: card(open.menu.height()),
        });
        unsafe {
            said(SetWindowPos(
                sheet.hwnd,
                None,
                open.corner.0 - pad,
                open.corner.1 - pad,
                w as i32,
                h as i32,
                SWP_NOZORDER | SWP_NOACTIVATE,
            ));
        }
    }
    /// The blurred desktop behind the card, where its look is of glass.
    fn glaze_menu(&mut self) {
        let look = self.menus.look;
        let clear = look.material.is_glass() && self.menus.theme.is_none();
        let (Some(glass), Some(sheet), Some(open)) =
            (&mut self.glass, &self.menus.sheet, &self.menus.open)
        else {
            return;
        };
        if !clear {
            return glass.remove(sheet.hwnd);
        }
        let mut bounds = RECT::default();
        unsafe {
            let _ = GetWindowRect(sheet.hwnd, &mut bounds);
        }
        let p = self.menus.skin.skin;
        let backdrop = Backdrop {
            saturation: look.saturation(),
            blur: look.extra_blur(),
            dim: p.dim,
            tone: p.tone,
            lens: p.lens(),
        };
        let place = (sheet.hwnd, bounds, open.scale);
        let outline = open.menu.outline(PAD, PAD);
        said(glass.set(&self.renderer, place, Some(&outline), 1., backdrop));
    }
    pub fn draw_menu(&mut self) -> Result<()> {
        let at = now();
        let (still, how) = (!self.motion, self.menus.skin.how);
        let Some(mut open) = self.menus.open.take() else {
            return Ok(());
        };
        // What begins to move has moved by one refresh in its first picture.
        let dt = if open.moving {
            at - open.drawn
        } else {
            open.period
        };
        open.menu.now = at;
        open.moving = open.menu.update(dt.clamp(0., 0.05) as f32, how, still);
        (open.dirty, open.drawn) = (false, at);
        let drawn = self.paint_menu(&open.menu, open.scale);
        self.drew = Some(at);
        let high = open.menu.height();
        let placed = std::mem::replace(&mut open.placed, high) == high;
        self.menus.open = Some(open);
        if !placed {
            self.place_menu();
            self.glaze_menu()
        }
        if drawn.is_err() && self.engine.lost() {
            return self.start_over();
        }
        drawn
    }
    /// The menu goes. `back` gives the keyboard to the window it was for.
    /// Otherwise another one has it already.
    pub fn close_menu(&mut self, back: bool) {
        let Some(owner) = self.menus.open.as_ref().map(|o| o.owner) else {
            return;
        };
        let lost = !back && card::next_active() != owner;
        frame::keep_active(None);
        unsafe {
            if back && self.show != SW_SHOWNA {
                let _ = SetActiveWindow(owner);
            }
            if let Some(sheet) = &self.menus.sheet {
                let _ = ShowWindow(sheet.hwnd, SW_HIDE);
            }
            // Its glass goes with it.
            self.glaze_menu();
            if let Some(mut open) = self.menus.open.take() {
                open.asking.is_over(&self.menus.others)
            }
            if lost {
                frame::is_left(owner)
            }
        }
    }
    /// What Windows says to the menu's window.
    pub fn menu_event(&mut self, event: Event) {
        if event == Event::Asked {
            return self.answer_menu();
        }
        if !matches!(event, Event::Paint | Event::Leave | Event::Active(_)) {
            self.touched = now();
            self.rested = false
        }
        let page = 8.;
        let Some(open) = &mut self.menus.open else {
            return;
        };
        let k = open.scale;
        let unit = |x: i32, y: i32| (x as f32 / k - PAD, y as f32 / k - PAD);
        let m = input::mods();
        let menu = &mut open.menu;
        menu.now = now();
        let mut changed = true;
        let before = (menu.at, menu.rows.len(), menu.typed.len());
        let said = match event {
            Event::Active(false) | Event::Close => {
                return self.close_menu(event == Event::Close);
            }
            Event::Move(x, y) => {
                changed = open.pointer.is_some_and(|p| p != (x, y)) && menu.moved(Some(unit(x, y)));
                open.pointer = Some((x, y));
                Said::Stay
            }
            Event::Leave => {
                changed = menu.moved(None);
                Said::Stay
            }
            Event::Down(_, x, y, _) => {
                menu.down(unit(x, y));
                Said::Stay
            }
            Event::Up(_, x, y) => menu.up(unit(x, y)),
            Event::Wheel(_, down) => {
                menu.wheel(down * input::lines(page));
                Said::Stay
            }
            Event::Key(vk, again) => match input::key(vk) {
                Some(key) => menu.key(key, m, again),
                None => return,
            },
            Event::Char(c) => menu.letter(c),
            Event::Paint => Said::Stay,
            _ => return,
        };
        open.dirty |= changed;
        let after = (menu.at, menu.rows.len(), menu.typed.len());
        self.menu_said(said);
        if before != after && access::listening() {
            self.tell_menu()
        }
    }
    /// Do what came of a key or a press.
    pub fn menu_said(&mut self, said: Said) {
        let what = match said {
            Said::Stay => return,
            Said::Go => return self.close_menu(true),
            Said::Do(what) => what,
        };
        if self.menu_of_others(&what) {
            return;
        }
        let Some(open) = &self.menus.open else { return };
        let (owner, on) = (open.owner, open.menu.wish.on.clone());
        self.close_menu(true);
        self.carry_out(owner, &on, &what)
    }
    fn carry_out(&mut self, owner: HWND, on: &On, what: &model::Do) {
        let Some(i) = self.at(owner) else { return };
        let w = &mut self.windows[i];
        w.files.now = now();
        w.files.carry_out(on, what);
        w.dirty = true;
        self.serve(owner)
    }
}
