//! What each key does. The keys are Windows' own wherever it has one.
use crate::{
    groups::GROUPS, menu::Change, pane::Slide, preview::Press, words, Deed, Files, Key, Mods, Part,
    Row, Seen, Shape, Spot, Want, Whole,
};
use platform_win::listing::{By, Place, Sort, Trouble, FOLDER};
use std::path::PathBuf;

/// Confirmation must keep folders for tabs and files for their applications.
pub(super) struct Opening {
    folders: Vec<PathBuf>,
    files: Vec<PathBuf>,
}

impl Deed {
    /// It changes what lies in the bin, which is for the engine to do.
    pub(crate) fn is_act(self) -> bool {
        matches!(self, Self::Restore | Self::EmptyBin)
    }
    /// Those that can be found behind `>`, in the order they are listed.
    pub(crate) const LISTED: [Self; 61] = [
        Self::Undo,
        Self::Redo,
        Self::Restore,
        Self::EmptyBin,
        Self::NewTab,
        Self::NewWindow,
        Self::CloseTab,
        Self::ReopenTab,
        Self::Split,
        Self::OtherPane,
        Self::Preview,
        Self::Beside,
        Self::Terminal,
        Self::CopyPath,
        Self::Filter,
        Self::Below,
        Self::Reveal,
        Self::Refresh,
        Self::Hidden,
        Self::LOOKS[0],
        Self::LOOKS[1],
        Self::LOOKS[2],
        Self::LOOKS[3],
        Self::LOOKS[4],
        Self::Sort(By::Name),
        Self::Sort(By::Modified),
        Self::Sort(By::Kind),
        Self::Sort(By::Size),
        Self::Sort(By::From),
        Self::Group(GROUPS[0]),
        Self::Group(GROUPS[1]),
        Self::Group(GROUPS[2]),
        Self::Group(GROUPS[3]),
        Self::Show(By::Modified),
        Self::Show(By::Kind),
        Self::Show(By::Size),
        Self::Show(By::From),
        Self::Fit,
        Self::SelectAll,
        Self::SelectNone,
        Self::Invert,
        Self::Side,
        Self::Denser,
        Self::Looser,
        Self::FullScreen,
        Self::Back,
        Self::Forward,
        Self::Visits(false),
        Self::Visits(true),
        Self::Up,
        Self::Go(Place::Home),
        Self::Go(Place::Pc),
        Self::Go(Place::Bin),
        Self::EditPath,
        Self::Commands,
        Self::NextTab,
        Self::PreviousTab,
        Self::NextPart,
        Self::PreviousPart,
        Self::Tab(1),
        Self::Tab(9),
    ];
    /// The ways to show a folder that have a name. The wheel has more sizes.
    pub(crate) const LOOKS: [Self; 5] = [
        Self::Look(Shape::Details),
        Self::Look(Shape::Icons(32)),
        Self::Look(Shape::Icons(48)),
        Self::Look(Shape::Icons(96)),
        Self::Look(Shape::Icons(256)),
    ];
    /// What a key does wherever the keyboard is.
    pub fn of(key: Key, m: Mods) -> Option<Self> {
        let Mods { ctrl, shift, alt } = m;
        Some(match (key, ctrl, shift, alt) {
            (Key::Left, false, false, true) => Self::Back,
            (Key::Right, false, false, true) => Self::Forward,
            (Key::Up, false, false, true) => Self::Up,
            (Key::Home, false, false, true) => Self::Go(Place::Home),
            (Key::F(5), ..) | (Key::Letter('R'), true, false, false) => Self::Refresh,
            (Key::Letter('T'), true, false, false) => Self::NewTab,
            (Key::Letter('W'), true, false, false) | (Key::F(4), true, false, false) => {
                Self::CloseTab
            }
            (Key::Letter('T'), true, true, false) => Self::ReopenTab,
            (Key::Tab, true, false, false) | (Key::PageDown, true, false, false) => Self::NextTab,
            (Key::Tab, true, true, false) | (Key::PageUp, true, false, false) => Self::PreviousTab,
            (Key::Letter(c @ '1'..='9'), true, false, false) => Self::Tab(c as u8 - b'0'),
            // As in Explorer. Its lists and tiles, 5, 7 and 8, are not here.
            (Key::Letter('1'), true, true, false) => Self::LOOKS[4],
            (Key::Letter('2'), true, true, false) => Self::LOOKS[3],
            (Key::Letter('3'), true, true, false) => Self::LOOKS[2],
            (Key::Letter('4'), true, true, false) => Self::LOOKS[1],
            (Key::Letter('6'), true, true, false) => Self::LOOKS[0],
            (Key::Letter('N'), true, false, false) => Self::NewWindow,
            (Key::Letter('L'), true, false, false)
            | (Key::Letter('D'), false, false, true)
            | (Key::F(4), false, false, false) => Self::EditPath,
            (Key::Letter('P'), true, true, false) => Self::Commands,
            (Key::Letter('F'), true, false, false) | (Key::F(3), false, false, false) => {
                Self::Filter
            }
            (Key::Letter('A'), true, false, false) => Self::SelectAll,
            (Key::Letter('H'), true, false, false) => Self::Hidden,
            (Key::Letter('C'), true, true, false) => Self::CopyPath,
            (Key::Letter('B'), true, false, false) => Self::Side,
            (Key::Letter('\\'), true, _, false) => Self::Split,
            (Key::Letter('P'), false, false, true) => Self::Beside,
            (Key::Left | Key::Right, true, false, true) => Self::OtherPane,
            (Key::Letter('-'), true, false, false) => Self::Denser,
            (Key::Letter('='), true, _, false) => Self::Looser,
            (Key::Plus, true, false, false) => Self::Fit,
            (Key::F(11), ..) => Self::FullScreen,
            (Key::F(6), false, false, false) => Self::NextPart,
            (Key::F(6), false, true, false) => Self::PreviousPart,
            (Key::Letter('Z'), true, false, false) => Self::Undo,
            (Key::Letter('Y'), true, false, false) | (Key::Letter('Z'), true, true, false) => {
                Self::Redo
            }
            // The other keys that change files are none of these. They stand
            // in the menu and are read there, and do something only where
            // there is somebody who changes files. Space is the list's own,
            // for a button is pressed with it and a word has it in the middle.
            _ => return None,
        })
    }
}
impl Files {
    /// A key went down. `again` says it is held.
    pub fn key(&mut self, key: Key, m: Mods, again: bool) {
        self.by_keys = true;
        self.points = false;
        self.note = None;
        self.slow = None;
        self.acted();
        if self.well().is_some() && matches!(Deed::of(key, m), Some(Deed::Undo | Deed::Redo)) {
            // Whoever writes means what is written, and no file.
            return;
        }
        if let Some(opening) = self.asking.take() {
            // The question is about these files only while it is in sight.
            match key {
                Key::Enter if !again => return self.open_group(opening),
                Key::Escape => return,
                _ => {}
            }
        }
        if self.held.is_busy() && key == Key::Escape {
            return self.let_loose();
        }
        if self.address.is_some() && self.address_key(key, m) {
            return;
        }
        if self.ledger_key(key, m, again) {
            return;
        }
        if self.batch_key(key, m, again) || self.name_key(key, m, again) {
            return;
        }
        if self.part == Part::Filter && m.alt && !m.ctrl && !m.shift {
            if let Key::Letter(c @ '1'..='9') = key {
                let slot = (c as u8 - b'1') as usize;
                let saved = self.shared.borrow().saved_filters.get(slot).cloned();
                if let Some(text) = saved.filter(|s| !s.is_empty() && !again) {
                    self.mark_all();
                    self.write(&text);
                }
                return;
            }
        }
        if self.part == Part::Filter && self.filter_key(key, m) {
            return;
        }
        if self.peek_key(key, m, again) {
            return;
        }
        if self.menu_key(key, m, again) {
            return;
        }
        if let Some(deed) = Deed::of(key, m) {
            return self.act(deed);
        }
        match self.part {
            Part::List | Part::Filter => self.list_key(key, m, again),
            _ => self.part_key(key, m, again),
        }
    }
    /// A letter, after the keyboard and the input method have made one.
    pub fn letter(&mut self, c: char) {
        if c.is_control() {
            return;
        }
        self.points = false;
        let text = &mut [0; 4];
        if self.listed().is_some() {
            return self.find_choice(c);
        }
        if self.well().is_some() {
            self.write(c.encode_utf8(text))
        } else if self.part == Part::List && self.batch().is_none() && self.ledger().is_none() {
            self.slow = None;
            let now = self.now;
            // A space by itself is kept for the preview.
            if c == ' ' && !self.pane().is_finding(now) {
                return;
            }
            if self.has_page() {
                return self.find_cell(c);
            }
            if let Some(row) = self.pane_mut().find(c, now) {
                self.go_to(row, Mods::default())
            }
        }
    }
    fn filter_key(&mut self, key: Key, m: Mods) -> bool {
        match key {
            Key::Escape if self.pane().is_below() => {
                // The search goes first, and the filter stays.
                self.leave_below();
                return true;
            }
            Key::Escape => {
                self.clear_filter();
                return true;
            }
            Key::Enter if !m.ctrl && !m.alt && self.offers_below() => {
                self.turn_below();
                return true;
            }
            Key::Tab if m.shift && !m.ctrl && !m.alt => {
                self.next_part(true);
                return true;
            }
            // From the filter on to what it has left.
            Key::Enter | Key::Down | Key::Tab if !m.ctrl && !m.alt => {
                self.part = Part::List;
                if self.has_page() {
                    if self.cell_on(self.at_pane()).is_none() {
                        self.go_to_cell(self.at_pane(), 0)
                    }
                } else if self
                    .pane()
                    .folder
                    .as_ref()
                    .is_some_and(|f| f.chosen.count() == 0)
                {
                    self.go_to(0, Mods::default())
                }
                return true;
            }
            _ => {}
        }
        self.well_key(key, m)
    }
    /// The keyboard writes in the filter from now on.
    pub(crate) fn begin_filter(&mut self) {
        self.leave_address();
        self.part = Part::Filter;
        self.pane_mut().filter.all()
    }
    /// Nothing here matches, and the step below is what the empty list offers.
    pub(crate) fn offers_below(&self) -> bool {
        let p = self.pane();
        let empty = p.folder.as_ref().is_some_and(|f| f.is_empty());
        let word = !p.filter.text.trim().is_empty();
        empty && word && !p.is_below() && p.may_look_below()
    }
    pub(crate) fn refilter(&mut self) {
        let room = self.room(self.at_pane());
        let (g, now) = (self.grid(self.at_pane()), self.now);
        let pane = self.pane_mut();
        pane.slide = None;
        if let Some(f) = &mut pane.folder {
            f.set_filter(&pane.filter.text);
            f.top = f.top.min(f.most(&g, room.high))
        }
        let wants = pane.seek_other(now, room);
        self.wants.extend(wants)
    }
    pub(crate) fn clear_filter(&mut self) {
        if self.pane().is_below() {
            self.leave_below()
        }
        self.pane_mut().filter = Default::default();
        self.part = Part::List;
        self.refilter();
        // The chosen file is where the eye was.
        if let Some(at) = self.pane().folder.as_ref().and_then(|f| f.cursor_row()) {
            let room = self.room(self.at_pane());
            self.pane_mut().reveal(at, room)
        }
    }
    /// Move to a row, and keep it in sight.
    pub(crate) fn go_to(&mut self, at: usize, m: Mods) {
        let room = self.room(self.at_pane());
        let pane = self.pane_mut();
        pane.slide = None;
        if let Some(f) = &mut pane.folder {
            if f.rows.is_empty() {
                return;
            }
            let at = at.min(f.rows.len() - 1);
            f.go(at, m);
            pane.reveal(at, room)
        }
    }
    fn list_key(&mut self, key: Key, m: Mods, again: bool) {
        if self.group_key(key, m, again) {
            return;
        }
        if key == Key::Space && m == Mods::default() {
            // Of a word that is being typed it is a letter.
            let typed = self.part != Part::List || self.pane().is_finding(self.now);
            if !typed && !again {
                self.act(Deed::Preview)
            }
            return;
        }
        if self.has_page() {
            return self.page_key(key, m, again);
        }
        let (g, high) = (self.grid(self.at_pane()), self.room(self.at_pane()).high);
        let Some(f) = self.pane().folder.as_ref() else {
            // A state offers its next step to the keyboard too.
            return match key {
                Key::Enter if !again => self.next_step(self.at_pane()),
                Key::Backspace => self.turn_back(false),
                Key::Escape if self.pane().is_slow(self.now) => self.stop(),
                Key::Tab => self.next_part(m.shift),
                _ => {}
            };
        };
        if let Some(to) = f.next(key, &g, high) {
            return self.go_to(to, m);
        }
        let n = f.count();
        match key {
            Key::Space if m.ctrl => {
                if let Some(r) = f.cursor_row() {
                    let m = Mods { alt: false, ..m };
                    self.press_row(r, m)
                }
            }
            Key::Enter if n == 0 && !again => self.next_step(self.at_pane()),
            Key::Enter if !again && !m.alt => self.open_chosen(m.ctrl),
            Key::Backspace => self.turn_back(false),
            Key::Escape => self.step_back(),
            // Between two panes, or else through the parts of the window.
            Key::Tab if self.panes().len() > 1 => self.act(Deed::OtherPane),
            Key::Tab => self.next_part(m.shift),
            _ => {}
        }
    }
    /// Escape: first the search below goes, then the filter, then the choice.
    fn step_back(&mut self) {
        if self.pane().is_slow(self.now) {
            return self.stop();
        }
        if self.pane().is_below() {
            return self.leave_below();
        }
        if !self.pane().filter.text.is_empty() {
            return self.clear_filter();
        }
        if self.pane().reads_on() {
            return self.stop();
        }
        if let Some(f) = &mut self.pane_mut().folder {
            f.chosen.clear()
        }
    }
    pub(crate) fn stop(&mut self) {
        let wants = self.pane_mut().stop();
        self.wants.extend(wants)
    }
    /// The one thing a state offers.
    pub(crate) fn next_step(&mut self, pane: usize) {
        use platform_win::listing::Trouble::*;
        let now = self.now;
        self.tabs[self.tab].pane = pane;
        self.part = Part::List;
        let p = self.pane();
        if p.is_slow(now) {
            return self.stop();
        }
        match &p.trouble {
            Some(Gone(near)) => {
                let near = near.clone();
                self.show(&near, vec![])
            }
            Some(Refused | NotFolder | KeptOut) if !p.back.is_empty() => self.turn_back(false),
            Some(Refused | NotFolder | KeptOut) => self.go_up(),
            Some(_) => {
                let path = p.path.clone();
                self.show(&path, vec![])
            }
            None if self.offers_below() => self.turn_below(),
            None if p.looks_below() => self.leave_below(),
            None if !p.filter.text.is_empty() => self.clear_filter(),
            None if Place::of(&p.path).is_some() => self.act(Deed::Go(Place::Home)),
            None => self.go_up(),
        }
    }
    /// What a pane without rows says.
    pub fn state(&self, pane: usize) -> Option<words::State> {
        let p = &self.panes()[pane];
        if p.is_slow(self.now) {
            let going = p.going.as_ref()?;
            return Some(words::slow(&self.name_of(&going.path), going.so_far));
        }
        if let Some(trouble) = &p.trouble {
            let name = self.name_of(&p.path);
            let mut state = match trouble {
                Trouble::Gone(near) if !p.was_there() => {
                    words::not_found(&name, Some(&words::last_of(near)))
                }
                trouble => words::trouble(trouble, &name),
            };
            if state.step == words::GO_BACK && p.back.is_empty() {
                state.step = words::GO_UP
            }
            return Some(state);
        }
        if let Some(page) = &p.page {
            return self.page_state(page, &p.filter.text);
        }
        let f = p.folder.as_ref()?;
        if !f.is_empty() {
            return None;
        }
        let word = f.filter.trim();
        if p.looks_below() && !word.is_empty() {
            // Most searches have found something before anybody could read it.
            return p.looks_long(self.now).then(|| words::looking(word));
        }
        if let Some((reached, stopped)) = p.reached().filter(|_| !word.is_empty()) {
            return Some(words::none_below(word, reached, stopped));
        }
        Some(if f.filter.trim().is_empty() && f.is_bin() {
            words::empty_bin()
        } else if f.filter.trim().is_empty() {
            // What Ctrl+H would bring, and what only Settings would.
            let system = f.choices.system;
            let with = match system {
                true => Seen::All,
                false => Seen::Hidden,
            };
            words::empty(f.how_many(with) - f.all, f.list.len() - f.how_many(with))
        } else {
            words::no_match(&f.filter, p.may_look_below())
        })
    }

    /// Open what is chosen, or the file the keyboard is on.
    pub(crate) fn open_chosen(&mut self, new_tab: bool) {
        let Some(f) = self.pane().folder.as_ref() else {
            return;
        };
        let mut picked = f.picked();
        if picked.is_empty() {
            picked.extend(f.cursor)
        }
        if f.is_bin() {
            // Opened from there it would be changed where nobody finds it.
            if !picked.is_empty() {
                self.note = Some(words::RESTORE_FIRST.into())
            }
            return;
        }
        let is_folder = |i: &u32| f.list.is(*i as usize, FOLDER);
        let (folders, files): (Vec<u32>, Vec<u32>) = picked.iter().partition(|i| is_folder(i));
        let folders: Vec<_> = folders.into_iter().map(|i| f.path_of(i)).collect();
        let files: Vec<_> = files.into_iter().map(|i| f.path_of(i)).collect();
        if folders.len() + files.len() > crate::MANY {
            self.asking = Some(Opening { folders, files });
        } else if folders.len() == 1 && files.is_empty() && !new_tab {
            self.show(&folders[0], vec![])
        } else {
            self.open_group(Opening { folders, files })
        }
    }
    fn open_group(&mut self, Opening { folders, files }: Opening) {
        if folders.len() > crate::MANY {
            self.open_unread(folders)
        } else {
            for path in folders {
                self.open_tab(&path, true)
            }
        }
        if !files.is_empty() {
            self.want(Want::Open(files))
        }
    }
    /// The question in the status line, if there is one.
    pub fn question(&self) -> Option<String> {
        self.asking
            .as_ref()
            .map(|a| words::open_many(a.folders.len() + a.files.len()))
    }

    pub fn act(&mut self, deed: Deed) {
        self.leave_name();
        self.close_batch();
        match deed {
            Deed::Back => self.turn_back(false),
            Deed::Forward => self.turn_back(true),
            Deed::Up => self.go_up(),
            Deed::Refresh => self.refresh(),
            Deed::NewTab => {
                let path = self.pane().shown_path(self.now).to_owned();
                self.open_tab(&path, false)
            }
            Deed::CloseTab => self.close_tab(self.tab),
            Deed::ReopenTab => self.reopen_tab(),
            Deed::NextTab => self.choose_tab((self.tab + 1) % self.tabs.len()),
            Deed::PreviousTab => {
                let n = self.tabs.len();
                self.choose_tab((self.tab + n - 1) % n)
            }
            // The ninth is the last, however many there are.
            Deed::Tab(9) => self.choose_tab(self.tabs.len() - 1),
            Deed::Tab(n) => self.choose_tab(n as usize - 1),
            Deed::NewWindow => {
                let path = self.pane().shown_path(self.now).to_owned();
                self.want(Want::Window(Whole::New(Some(path))))
            }
            Deed::EditPath => self.write_path(None),
            Deed::Commands => self.write_path(Some(">")),
            // Pressed once more where it is written, it goes on below.
            Deed::Filter
                if self.part == Part::Filter
                    && self.address.is_none()
                    && self.pane().may_look_below()
                    && !self.pane().is_below() =>
            {
                self.turn_below()
            }
            Deed::Filter => self.begin_filter(),
            Deed::Below => self.turn_below(),
            Deed::Reveal => self.reveal_found(),
            Deed::SelectAll => self.choose(|f| f.choose_all()),
            Deed::SelectNone => self.choose(|f| f.chosen.clear()),
            Deed::Invert => self.choose(|f| f.invert()),
            Deed::Hidden => {
                self.decide(|c| c.hidden = !c.hidden);
                let shown = self.choices().hidden;
                self.told = Some(words::hidden_files(shown, &self.tally()))
            }
            Deed::CopyPath => self.copy_path(),
            Deed::Side => {
                self.folded = !self.folded;
                // The button itself says so to whoever is on it.
                let told = words::side_bar(!self.is_folded());
                self.told = (self.stop_at() != Some(Spot::Fold)).then(|| told.into());
                self.want(Want::Keep)
            }
            Deed::Split => self.split(),
            Deed::Preview => self.preview(),
            Deed::Beside => {
                self.beside.on = !self.beside.on;
                let told = words::preview_pane(self.beside.on);
                self.told = (self.stop_at() != Some(Spot::Preview)).then(|| told.into());
                self.want(Want::Keep)
            }
            Deed::OtherPane => {
                if self.panes().len() > 1 {
                    self.leave_address();
                    self.tabs[self.tab].pane ^= 1;
                    self.part = Part::List
                }
            }
            Deed::Look(shape) => self.look(shape),
            // Pictures have sizes of their own.
            Deed::Denser | Deed::Looser if self.pane().shape != Shape::Details => {
                self.look(self.pane().shape.next(deed == Deed::Looser))
            }
            Deed::Denser => self.set_row(match self.row {
                Row::High => Row::Middle,
                _ => Row::Low,
            }),
            Deed::Looser => self.set_row(match self.row {
                Row::Low => Row::Middle,
                _ => Row::High,
            }),
            Deed::Fit => {
                for by in [By::From, By::Modified, By::Kind, By::Size] {
                    self.fit(self.at_pane(), by)
                }
            }
            Deed::FullScreen => self.want(Want::Window(Whole::Full)),
            Deed::NextPart => self.next_part(false),
            Deed::PreviousPart => self.next_part(true),
            Deed::Terminal => {
                let here = self.shared.borrow().base(&self.pane().path);
                self.want(Want::Start("wt", here))
            }
            Deed::Go(place) => self.show(&place.path(), vec![]),
            Deed::Restore => {
                let f = self.pane().folder.as_ref();
                let what: Vec<_> = f.map_or(vec![], |f| {
                    let binned = |i: u32| f.list.binned(i as usize).cloned();
                    f.picked().into_iter().filter_map(binned).collect()
                });
                if !what.is_empty() && self.can.bin {
                    self.want(Want::Change(Change::Restore(what)))
                }
            }
            Deed::EmptyBin => {
                if self.can.bin {
                    self.want(Want::Change(Change::EmptyBin))
                }
            }
            Deed::Undo | Deed::Redo => {
                if self.can.change {
                    self.want(Want::Turn(deed == Deed::Redo))
                }
            }
            Deed::Sort(by) => self.sort(self.at_pane(), by),
            Deed::Group(by) => self.group(by),
            Deed::Show(by) => {
                if let Some(c) = self.pane_mut().columns.get_mut(by) {
                    c.on = !c.on;
                    let on = c.on;
                    // In the list of the columns its own line says so.
                    let name = self.choice_name(&crate::Choice::Column(by));
                    let told = words::column_shown(&name, on);
                    self.told = self.listed().is_none().then_some(told)
                }
                self.keep_view()
            }
            Deed::Visits(forward) => self.list_by_key(match forward {
                true => Spot::Forward,
                false => Spot::Back,
            }),
        }
    }
    fn choose(&mut self, how: impl FnOnce(&mut crate::Folder)) {
        self.part = Part::List;
        let pane = self.pane_mut();
        pane.slide = None;
        if let Some(f) = &mut pane.folder {
            how(f);
            self.told = Some(self.tally())
        }
    }
    pub fn refresh(&mut self) {
        let now = self.now;
        if self.pane().trouble.is_some() {
            let path = self.pane().path.clone();
            return self.show(&path, vec![]);
        }
        let pane = self.pane_mut();
        let wants = match pane.is_below() && !pane.filter.text.trim().is_empty() {
            // The folder itself is read when somebody comes back to it.
            true => {
                pane.is_stale();
                pane.look_anew(now)
            }
            false => pane.again(now),
        };
        self.wants.extend(wants)
    }
    fn copy_path(&mut self) {
        let pane = self.pane();
        let mut picked = pane.folder.as_ref().map_or(vec![], |f| {
            f.picked().into_iter().map(|i| f.path_of(i)).collect()
        });
        picked.extend(
            pane.page
                .as_ref()
                .and_then(|p| Some(p.on.as_ref()?.1.clone())),
        );
        if picked.is_empty() && Place::of(&pane.path).is_some() {
            // A place has no path that would lead another program there.
            return;
        }
        let quoted = |p: &std::path::Path| format!("\"{}\"", p.display());
        let text = if picked.is_empty() {
            quoted(&pane.path)
        } else {
            let all: Vec<_> = picked.iter().map(|p| quoted(p)).collect();
            all.join("\r\n")
        };
        self.want(Want::Copy(text));
        self.note = Some(words::copied(picked.len()))
    }
    fn set_row(&mut self, row: Row) {
        self.decide(|c| c.row = row)
    }
    /// Show the folder in rows or as pictures from now on. A page looks as it
    /// does.
    fn look(&mut self, shape: Shape) {
        let pane = self.pane_mut();
        if pane.page.is_none() && pane.shape != shape {
            pane.shape = shape;
            self.told = Some(words::deed(Deed::Look(shape)).0.into());
            self.keep_view()
        }
        if self.part == Part::Header {
            self.part = Part::List
        }
    }
    /// Sort by a column, or the other way round where it is that already.
    /// Names begin at A. Dates and sizes begin with the most.
    pub(crate) fn sort(&mut self, pane: usize, by: By) {
        let room = self.room(pane);
        let p = &mut self.panes_mut()[pane];
        let old = p.sort();
        let down = if old.by == by {
            !old.down
        } else {
            matches!(by, By::Modified | By::Size)
        };
        let want = p.sort_by(Sort { by, down, ..old }, room);
        self.wants.extend(want);
        self.tabs[self.tab].pane = pane;
        let column = self.choice_name(&crate::Choice::Column(by));
        self.told = Some(words::by_order(&column, words::sorted(by, down)));
        self.keep_view()
    }
    /// The folder is looked at in this way from now on.
    pub(crate) fn keep_view(&mut self) {
        let p = self.pane();
        if p.page.is_some() {
            return;
        }
        let (view, path) = (p.view(), p.path.clone());
        self.shared.borrow_mut().views.set(&path, view);
        self.want(Want::Keep)
    }
    /// Give a column the width its widest text wants.
    pub(crate) fn fit(&mut self, pane: usize, by: By) {
        let wide = self.widest(pane, by);
        if let Some(c) = self.panes_mut()[pane].columns.get_mut(by) {
            c.width = (wide + 24.).clamp(crate::under::WIDTHS.0, 400.)
        }
        self.keep_view()
    }

    /// The controls of the part the keyboard is in, in their order.
    pub fn stops(&self) -> Vec<Spot> {
        let pane = self.at_pane();
        let mine = |s: &Spot| match (self.part, *s) {
            (Part::Tabs, Spot::Tab(_) | Spot::NewTab) => true,
            (Part::Bar, Spot::Back) => self.can(Deed::Back),
            (Part::Bar, Spot::Forward) => self.can(Deed::Forward),
            (Part::Bar, Spot::Up) => self.can(Deed::Up),
            (Part::Bar, Spot::Crumb(i, _) | Spot::Inside(i, _)) => i == pane,
            (Part::Bar, Spot::Below(i)) => i == pane,
            (Part::Bar, Spot::View | Spot::Split | Spot::Preview) => true,
            (Part::Side, Spot::Pin(_) | Spot::Place(_) | Spot::Drive(_)) => true,
            (Part::Side, Spot::Eject(_) | Spot::Fold) => true,
            (Part::Header, Spot::Column(i, _)) => i == pane,
            (Part::Foot, Spot::Doing(_) | Spot::Also(_)) => true,
            (Part::Look, Spot::LookAt(over, Press::Fetch)) => over == self.peeks(),
            (Part::Look, Spot::ClosePeek) => true,
            _ => false,
        };
        let all = self.layout.controls.iter().map(|c| c.spot);
        all.filter(mine).collect()
    }
    /// The control the keyboard is on, where that is not the list.
    pub fn stop_at(&self) -> Option<Spot> {
        if self.part == Part::Look {
            let over = self.peeks();
            if let Some(press) = self.view(over).and_then(|v| v.stop()) {
                return Some(Spot::LookAt(over, press));
            }
        }
        let stops = self.stops();
        stops
            .get(self.place.min(stops.len().saturating_sub(1)))
            .copied()
    }
    pub(crate) fn next_part(&mut self, back: bool) {
        const ROUND: [Part; 8] = [
            Part::List,
            Part::Look,
            Part::Foot,
            Part::Side,
            Part::Tabs,
            Part::Bar,
            Part::Filter,
            Part::Header,
        ];
        self.leave_address();
        let mut at = ROUND.iter().position(|p| *p == self.part).unwrap_or(0);
        for _ in ROUND {
            at = (at + if back { ROUND.len() - 1 } else { 1 }) % ROUND.len();
            self.part = ROUND[at];
            let there = match self.part {
                Part::List | Part::Filter => true,
                // It is read there, whether there is a button in it or not.
                Part::Look => self.looks_in(),
                _ => !self.stops().is_empty(),
            };
            if there {
                break;
            }
        }
        self.place = match self.part {
            Part::Tabs => self.tab,
            // At the folder one is in, and not at the way back.
            Part::Bar => {
                let stops = self.stops();
                let last = stops.iter().rposition(|s| matches!(s, Spot::Crumb(..)));
                last.unwrap_or(0)
            }
            _ => 0,
        }
    }
    fn part_key(&mut self, key: Key, m: Mods, again: bool) {
        let n = self.stops().len();
        let at = self.place.min(n.saturating_sub(1));
        if self.part == Part::Header && self.header_key(key, m) {
            return;
        }
        if self.part == Part::Look && self.look_key(key, m) {
            return;
        }
        if let (Key::Down, Part::Bar) = (key, self.part) {
            // As a button of Windows' with a list does.
            let lists = |s: &Spot| {
                matches!(
                    s,
                    Spot::Back | Spot::Forward | Spot::Inside(..) | Spot::View
                )
            };
            if let Some(spot) = self.stop_at().filter(lists) {
                return self.list_by_key(spot);
            }
        }
        match key {
            Key::Left | Key::Up => self.place = at.saturating_sub(1),
            Key::Right | Key::Down => self.place = (at + 1).min(n.saturating_sub(1)),
            Key::Home => self.place = 0,
            Key::End => self.place = n.saturating_sub(1),
            Key::Escape => self.part = Part::List,
            Key::Tab => self.next_part(m.shift),
            Key::Enter | Key::Space if !again => {
                if let Some(spot) = self.stop_at() {
                    self.press(spot, m)
                }
            }
            _ => {}
        }
        if self.part == Part::Tabs && matches!(key, Key::Left | Key::Right | Key::Home | Key::End) {
            // A tab is shown as the keyboard comes to it, as in Windows.
            if let Some(Spot::Tab(i)) = self.stop_at() {
                self.choose_tab(i);
                self.part = Part::Tabs
            }
        }
    }
    /// Choose a row by the pointer or by Ctrl+Space. The light of a single
    /// choice slides there from where it was.
    pub(crate) fn press_row(&mut self, at: usize, m: Mods) {
        let (now, motion) = (self.now, self.motion);
        let (g, high) = (self.grid(self.at_pane()), self.room(self.at_pane()).high);
        let pane = self.pane_mut();
        let Some(f) = &mut pane.folder else { return };
        let old = (f.chosen.count() == 1)
            .then(|| f.chosen.each().next().and_then(|i| f.row_of(i)))
            .flatten();
        f.press(at, m);
        let alone = !m.ctrl && !m.shift;
        pane.slide = old
            .filter(|old| motion && alone && *old != at)
            .map(|old| f.place(&g, old))
            // From out of sight it would only fly past.
            .filter(|from| (from.1 - f.place(&g, at).1).abs() < high as f64)
            .map(|from| Slide { from, since: now })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys as the list of commands writes them.
    fn read(text: &str) -> Option<(Key, Mods)> {
        let mut m = Mods::default();
        let mut key = None;
        for part in text.replace("Num +", "Plus").split('+') {
            match part {
                "Ctrl" => m.ctrl = true,
                "Shift" => m.shift = true,
                "Alt" => m.alt = true,
                "Left" => key = Some(Key::Left),
                "Right" => key = Some(Key::Right),
                "Up" => key = Some(Key::Up),
                "Home" => key = Some(Key::Home),
                "Tab" => key = Some(Key::Tab),
                "Plus" => key = Some(Key::Plus),
                f if f.len() > 1 && f.starts_with('F') => key = f[1..].parse().ok().map(Key::F),
                one => key = one.chars().next().map(Key::Letter),
            }
        }
        key.map(|k| (k, m))
    }
    #[test]
    fn every_command_has_the_keys_it_says() {
        for deed in Deed::LISTED {
            let (name, keys) = words::deed(deed);
            assert!(!name.is_empty());
            // Space does it in the list only.
            if keys.is_empty() || deed == Deed::Preview {
                continue;
            }
            let (key, m) = read(keys.split(" to ").next().unwrap()).unwrap();
            if deed != Deed::Tab(9) {
                assert_eq!(Deed::of(key, m), Some(deed), "{keys}")
            }
        }
    }
    #[test]
    fn keys_that_change_files_are_read_with_the_menu() {
        let ctrl = Mods {
            ctrl: true,
            ..Default::default()
        };
        for c in "CXV".chars() {
            assert_eq!(Deed::of(Key::Letter(c), ctrl), None)
        }
        for key in [Key::F(2), Key::Delete] {
            assert_eq!(Deed::of(key, Mods::default()), None)
        }
    }
}
