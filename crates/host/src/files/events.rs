//! What Windows says to a window, handed on to what it shows, and what that
//! wants done in return.
use super::{
    frame::{Caption, Event, Pointer},
    *,
};

/// Take up what Windows said.
pub fn take_up() {
    manager(|m| m.take_up());
}
impl Manager {
    pub fn take_up(&mut self) {
        while let Some((hwnd, event)) = frame::next() {
            self.event(hwnd, event)
        }
        if self.looping {
            for i in 0..self.windows.len() {
                if self.windows[i].dirty && self.windows[i].waits.is_none() {
                    said(self.draw(i));
                }
            }
        }
    }
    fn event(&mut self, hwnd: HWND, event: Event) {
        if self.menus.is(hwnd) {
            return self.menu_event(event);
        }
        match event {
            Event::News => return self.take_news(),
            Event::Look => return self.dress(ContrastTheme::current()),
            // Every window hears of it, and one of them asks.
            Event::Drives if self.at(hwnd) == Some(0) => return self.work.drives(),
            Event::Drives => return,
            Event::Types => return self.new_types(),
            Event::Bin => return self.post.send(News::Changed(Place::Bin.path())),
            Event::Copied => return self.clip_changed(),
            Event::Tick => return self.tick(),
            Event::Asked => return self.answer_access(hwnd),
            Event::Loop(on) => {
                self.looping = on;
                // It may stand on another display now.
                if let Some(i) = self.at(hwnd) {
                    self.windows[i].period = frame::period(hwnd)
                }
                return;
            }
            Event::Close => {
                if let Some(i) = self.at(hwnd) {
                    self.close(i)
                }
                return;
            }
            Event::Unheard(number) => {
                let meant = |w: &Win| w.errand.is_some_and(|e| e as usize == number);
                if let Some(i) = self.at(hwnd).filter(|i| meant(&self.windows[*i])) {
                    self.let_go(i)
                }
                return;
            }
            _ => {}
        }
        let Some(i) = self.at(hwnd) else { return };
        // What nobody does to it, like being drawn anew, wakes nothing.
        let quiet = matches!(
            event,
            Event::Paint | Event::Leave | Event::Over(None) | Event::Active(false) | Event::Lost
        );
        if !quiet {
            self.touched = now();
            self.rested = false
        }
        let scale = frame::scale(hwnd);
        let unit = |x: i32, y: i32| (x as f32 / scale, y as f32 / scale);
        let m = input::mods();
        let light = self.skin.follows_pointer();
        // The next thing may be a menu, or one of the keys that stand in it.
        let asks = matches!(event, Event::Key(..) | Event::Up(..));
        let can = asks.then(|| self.can());
        let w = &mut self.windows[i];
        let f = &mut w.files;
        f.now = now();
        f.can = can.unwrap_or(f.can);
        let mut changed = true;
        let names = f.gives_names();
        if matches!(
            event,
            Event::Down(..) | Event::Wheel(..) | Event::Key(..) | Event::Pressed(_)
        ) {
            // Somebody uses it, so it stays whatever becomes of the errand.
            w.errand = None
        }
        match event {
            Event::Size => {
                if w.waits.is_none() {
                    // Now, or the old picture is stretched for a moment.
                    said(self.draw(i));
                }
                // Nobody has to hear of a folder in a minimized window.
                return self.watch();
            }
            Event::Scale(r) => unsafe {
                said(SetWindowPos(
                    hwnd,
                    None,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                ));
            },
            Event::Active(on) => {
                f.set_active(on);
                f.double = f64::from(unsafe { GetDoubleClickTime() }) / 1000.;
                if on {
                    self.windows[i].used = now()
                }
                let any = self.windows.iter().any(|w| w.files.active);
                listing::watch_closely(any)
            }
            Event::Move(x, y) => {
                let was = f.over;
                f.moved(unit(x, y), m);
                let on_row = matches!(
                    f.over,
                    Some(Spot::Row(..) | Spot::Beside(..) | Spot::Cell(..))
                );
                changed = was != f.over || f.is_held() || light && on_row
            }
            Event::Leave | Event::Over(None) => f.leave(),
            Event::Down(b, x, y, n) => f.down(input::button(b), unit(x, y), n, m),
            Event::Up(b, x, y) => f.up(input::button(b), unit(x, y), m),
            Event::Wheel(0., down) => {
                let page = f.lines_in_sight().floor() - 1.;
                f.wheel(down, input::lines(page), m)
            }
            // Nothing here is wider than the window.
            Event::Wheel(..) => changed = false,
            Event::Key(vk, again) => match input::shortcut(vk, m) {
                Some(key) => f.key(key, m, again),
                None => changed = false,
            },
            Event::Char(c) => f.letter(c),
            Event::Made => {
                let (text, caret) = frame::made(hwnd);
                f.compose(&text, caret)
            }
            Event::Over(Some(c)) => {
                if let Some(at) = middle(f, c) {
                    f.moved(at, m)
                }
            }
            Event::Pressed(c) => {
                if let Some(at) = middle(f, c) {
                    f.down(::files::Button::Left, at, 1, m)
                }
            }
            Event::Released(Some(c)) => {
                if let Some(at) = middle(f, c) {
                    f.up(::files::Button::Left, at, m)
                }
            }
            Event::Released(None) | Event::Lost => f.let_loose(),
            _ => {}
        }
        let w = &mut self.windows[i];
        w.dirty |= changed;
        let names = names || w.files.gives_names();
        if changed && (names || w.files.is_looked_into()) {
            // The next click may come before the next picture, and must not
            // land on a box that is gone.
            w.files.lay()
        }
        let pointer = match (w.files.sizes(), w.files.writes()) {
            (true, _) => Pointer::Across,
            (_, true) => Pointer::Text,
            _ => Pointer::Arrow,
        };
        frame::set_pointer(hwnd, pointer);
        self.serve(hwnd)
    }
    /// Files of some type have another icon now.
    fn new_types(&mut self) {
        self.work.icons.forget();
        self.work.pictures.new_types();
        for w in &mut self.windows {
            w.files.forget_icons();
            w.dirty = true
        }
    }
    /// The size a window goes back to. It is not known while it fills the
    /// display.
    fn own_size(&self, hwnd: HWND, f: &Files) -> (f32, f32) {
        if frame::maximized(hwnd) || frame::is_full(hwnd) {
            self.kept.size
        } else {
            f.size
        }
    }
    pub fn close(&mut self, i: usize) {
        self.remember_window(i);
        let w = &self.windows[i];
        let size = self.own_size(w.hwnd, &w.files);
        self.kept = Kept::of(&w.files, size, frame::maximized(w.hwnd));
        self.work.keep(self.kept.bytes());
        self.let_go(i)
    }
    /// End a window without a word about how it was left.
    pub fn let_go(&mut self, i: usize) {
        self.menu_owner_goes(self.windows[i].hwnd);
        let w = self.windows.remove(i);
        for ticket in w.files.tickets() {
            self.work.stop(ticket)
        }
        // Whoever waits for it need not wait until their time is over.
        w.asked.iter().for_each(|a| a.refuse());
        let hwnd = w.hwnd;
        drop(w);
        unsafe {
            said(DestroyWindow(hwnd));
        }
        self.window_went(hwnd);
        self.watch();
        if self.windows.is_empty() {
            self.empty = Some(now());
            // Sable may have been started, or told to open folders, since.
            self.keeper = self.keeper.take().or_else(Keeper::found);
            self.go_to_rest()
        }
    }
    pub fn serve_all(&mut self) {
        let all: Vec<HWND> = self.windows.iter().map(|w| w.hwnd).collect();
        for hwnd in all {
            self.serve(hwnd)
        }
    }
    /// Do what a window wants done.
    pub fn serve(&mut self, hwnd: HWND) {
        while let Some(i) = self.at(hwnd) {
            let wants = self.windows[i].files.wants();
            if wants.is_empty() {
                break;
            }
            for want in wants {
                self.want(hwnd, want)
            }
        }
        self.watch()
    }
    fn want(&mut self, hwnd: HWND, want: Want) {
        let Some(i) = self.at(hwnd) else { return };
        let f = &self.windows[i].files;
        match want {
            Want::Read {
                ticket,
                path,
                sort,
                restoring,
            } => {
                // Somebody may have gone on elsewhere in the same breath.
                let Some(first) = f.first(ticket) else { return };
                let shared = self.shared.borrow();
                let view = work::View {
                    first,
                    choices: shared.choices,
                    may_look: shared.may_look(&path),
                };
                drop(shared);
                self.work.read(ticket, path, sort, view, restoring)
            }
            Want::Below {
                ticket,
                path,
                text,
                sort,
            } => {
                if !f.awaits(ticket) {
                    return;
                }
                let shared = self.shared.borrow();
                let of = work::Hunt {
                    ticket,
                    hands: shared.hands(&path),
                    choices: shared.choices,
                    px: f.icon_px(),
                    path,
                    text,
                    sort,
                };
                drop(shared);
                self.work.below(of)
            }
            Want::Stop(ticket) => self.work.stop(ticket),
            Want::Order {
                ticket,
                list,
                names,
                sort,
            } => self.work.order(ticket, list, names, sort, f.icon_px()),
            Want::Follow { ticket, text, here } => self.work.follow(ticket, text, here),
            Want::Complete { ticket, text, here } => self.work.complete(ticket, text, here),
            Want::Open(paths) => self.work.open(hwnd, paths),
            Want::Start(program, folder) => self.work.start(hwnd, program, folder),
            Want::Run(program, folder) => self.work.run(hwnd, program.into(), folder),
            Want::Page(address) => self.work.run(hwnd, address.into(), PathBuf::new()),
            Want::Copy(text) => self.work.copy(hwnd, text),
            Want::Paste => self.work.paste(hwnd),
            Want::Look => self.look(),
            Want::Peek(ask) => self.work.looks.ask(ask),
            Want::Unpeek(ticket) => self.work.looks.stop(ticket),
            Want::Eject(root) => self.eject(hwnd, root),
            Want::Menu(wish) => self.open_menu(hwnd, wish),
            Want::Change(what) => self.change(hwnd, what),
            Want::Turn(redo) => self.step(hwnd, redo),
            Want::Step(number, step) => self.step_of_job(hwnd, number, step),
            Want::About(number, id, step) => self.step_of_row(hwnd, number, id, step),
            Want::Answer(number, picks) => self.answered(hwnd, number, picks),
            Want::Errand(what) => self.errand(hwnd, what),
            Want::Keep => self.keep(hwnd, i),
            Want::Choose => {
                let new = self.shared.borrow().choices;
                self.work.choose(choices::changed(&self.chosen, &new));
                self.take_choices()
            }
            Want::Window(what) => self.whole(hwnd, i, what),
            Want::Drag(picked, right) => self.drag(hwnd, picked, right),
            Want::Drop(verb) => self.drop_chosen(hwnd, verb),
        }
    }
    fn keep(&mut self, hwnd: HWND, i: usize) {
        let f = &self.windows[i].files;
        self.kept = Kept::of(f, self.own_size(hwnd, f), frame::maximized(hwnd));
        self.work.keep(self.kept.bytes())
    }
    /// Something was chosen for all windows, here or in Settings.
    pub fn take_choices(&mut self) {
        self.chosen = self.shared.borrow().choices;
        if !self.chosen.restore {
            self.session = None;
        }
        for w in &mut self.windows {
            w.files.now = now();
            w.files.take_choices();
            w.dirty = true
        }
    }
    fn whole(&mut self, hwnd: HWND, i: usize, what: Whole) {
        match what {
            Whole::Least => frame::command(hwnd, Caption::Least),
            Whole::Most => frame::command(hwnd, Caption::Most),
            Whole::Close => frame::command(hwnd, Caption::Close),
            Whole::Full => {
                said(frame::fill_display(hwnd));
            }
            Whole::New(path) => {
                self.kept.size = self.own_size(hwnd, &self.windows[i].files);
                // The path of a place leads there as that of a folder does.
                let ask = path.map_or(Ask::Home, Ask::Folder);
                said(self.ask(ask));
            }
            Whole::Out(tab, x, y) => {
                let f = &self.windows[i].files;
                let (size, scale) = (self.own_size(hwnd, f), f.scale);
                let (x, y) = frame::on_screen(hwnd, ((x * scale) as i32, (y * scale) as i32));
                // It hangs from the pointer by its tab.
                let at = (x - (80. * scale) as i32, y - (18. * scale) as i32);
                let Some(new) = said(self.window(Some(*tab), size, Some(at))) else {
                    return;
                };
                if let Some(k) = self.at(new) {
                    self.windows[k].files.wake();
                    // Its files are there already.
                    self.reveal(k);
                }
                self.serve(new)
            }
        }
    }
}
/// The middle of one of the window's own buttons.
fn middle(f: &Files, c: Caption) -> Option<(f32, f32)> {
    let spot = match c {
        Caption::Least => Spot::Least,
        Caption::Most => Spot::Most,
        Caption::Close => Spot::Close,
    };
    let at = f.control(spot)?.at;
    Some((at.x + at.w / 2., at.mid()))
}
