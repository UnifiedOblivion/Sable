//! A look into a folder from outside of any window: what came last into it,
//! one of those looked at, and the way into all of it. The Dock has it on the
//! card over a folder.
//!
//! Like the window it asks nothing of a drive. It is told what a folder
//! holds, and says what is under a point and how large it is.
use crate::{
    draw::{line, marks, Skin},
    preview::{self, Clock, Press, Told, View, DOT},
    shown::Ground,
    tile::{tag_line, told},
    words, Choices, Rect,
};
use platform_win::{
    insides,
    listing::{Latest, Moment, Newest, Trouble, AWAY, FOLDER},
};
use render::{Canvas, Cut, Glyph, Image, InterfaceStyle, Line, Renderer, TABULAR, WHITE};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    sync::Arc,
};

/// So many files are named.
pub const NEWEST: usize = 6;
/// The longest side of the picture of a file, in units.
pub const PICTURE: f32 = 32.;
/// From the edge of the card to what is on it.
const PAD: f32 = 7.;
const WIDE: f32 = 352.;
const ROW: f32 = 44.;
/// What is so, where there are no files to name.
const SAID: f32 = 64.;
/// The folder itself, nearest to its icon in the Dock.
const FOOT: f32 = 40.;
/// Between the files and the folder.
const GAP: f32 = 5.;
/// Room for a file that is looked at, and the least it gets.
const LOOK: (f32, f32) = (460., 400.);
const LEAST: (f32, f32) = (300., 240.);
const TEXT: f32 = 13.;
const SMALL: f32 = 11.5;
/// The button that looks into a file.
const EYE: f32 = 28.;

// Words a person reads or hears.
pub const EMPTY: &str = "This folder is empty";
/// A folder of a cloud whose list of files is not on this PC.
pub const AWAY_FOLDER: &str = "This folder is online only";
pub const NO_ANSWER: &str = "No answer yet";
pub const BACK: &str = "Back";
pub const OPEN: &str = "Open";
pub fn look_at(name: &str) -> String {
    format!("Preview {name}")
}
pub fn open(name: &str) -> String {
    format!("Open {name}")
}
/// Beside the name of the folder.
pub fn holds(folders: usize, files: usize) -> String {
    let some = |n: usize, one: &str, many: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{} {many}", words::counted(n))),
    };
    let all = [
        some(files, "file", "files"),
        some(folders, "folder", "folders"),
    ];
    all.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

/// What of it can be pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// One of the files, counted from the newest.
    File(usize),
    /// The button at its end that looks into it.
    Eye(usize),
    /// The folder itself.
    Whole,
    /// Around the file that is looked at, and what can be pressed in it.
    Body,
    In(Press),
    Back,
    Open,
}
/// One of the newest files.
struct File {
    path: PathBuf,
    is: insides::Facts,
    name: String,
    /// Its real ending, where the name hides that.
    tag: Option<String>,
    /// Below the name: when it came and how large it is.
    said: String,
    icon: Option<Arc<Image>>,
    picture: Option<(Arc<Image>, Ground)>,
}
enum State {
    Waits,
    /// There is nothing to name, and why.
    Said(String),
    There,
}
/// The file that is looked at.
struct Look {
    of: usize,
    view: View,
}
pub struct Glance {
    pub path: PathBuf,
    pub name: String,
    state: State,
    files: Vec<File>,
    count: String,
    clock: Clock,
    /// What the person has chosen for the windows of Files. The card names
    /// files as they do.
    choices: Choices,
    /// It is on another PC, whose files are looked into only when somebody
    /// says so.
    closed: bool,
    pub over: Option<Spot>,
    /// The keyboard put it there.
    pub keyed: bool,
    look: Option<Look>,
    /// The most room there is for it.
    room: (f32, f32),
    /// What is to be found out, and the tickets nobody waits for.
    wants: (Vec<preview::Ask>, Vec<u64>),
}
fn facts(of: &Newest) -> insides::Facts {
    insides::Facts {
        folder: of.is(FOLDER),
        size: of.size,
        time: of.time,
        away: of.is(AWAY),
    }
}
/// The ending a file goes by.
fn ending(name: &OsStr) -> Option<String> {
    let ending = Path::new(name).extension()?;
    Some(format!(".{}", ending.to_string_lossy().to_lowercase()))
}
impl File {
    fn new(folder: &Path, of: &Newest, clock: Clock, choices: &Choices) -> Self {
        let is = facts(of);
        let name = choices.title_of(of.name.to_string_lossy(), is.folder);
        let (name, hides) = told(name);
        let mut said = String::new();
        if is.time > 0 {
            words::moment(
                Moment::of(is.time),
                clock.today,
                clock.day_first,
                clock.whole_day,
                &mut said,
            )
        }
        if !is.folder {
            if !said.is_empty() {
                said.push_str(DOT)
            }
            words::size(is.size, &mut said)
        }
        Self {
            path: folder.join(&of.name),
            tag: ending(&of.name).filter(|_| hides && !is.folder),
            name: name.into_owned(),
            is,
            said,
            icon: None,
            picture: None,
        }
    }
    /// It is the file it was.
    fn same(&self, other: &Self) -> bool {
        self.path == other.path && self.is == other.is
    }
}
impl Glance {
    /// A folder nobody has read yet. `room` is the most the card may take.
    pub fn new(path: PathBuf, name: String, clock: Clock, room: (f32, f32)) -> Self {
        Self {
            path,
            name,
            state: State::Waits,
            files: vec![],
            count: String::new(),
            clock,
            choices: Choices::default(),
            closed: false,
            over: None,
            keyed: false,
            look: None,
            room,
            wants: Default::default(),
        }
    }
    /// What the person has chosen for Files, for what is read from here on.
    /// `far` says that the folder is on another PC.
    pub fn choose(&mut self, choices: Choices, far: bool) {
        self.choices = choices;
        self.closed = far && !choices.network
    }
    /// What came of reading it. What is known already of a file that is still
    /// there stays.
    pub fn read(&mut self, found: &Result<Latest, Trouble>) {
        self.put_away();
        let was = std::mem::take(&mut self.files);
        self.count.clear();
        let all = match found {
            Ok(all) => all,
            Err(why) => {
                self.state = State::Said(words::trouble(why, &self.name).title);
                return;
            }
        };
        self.count = holds(all.folders, all.files);
        if all.newest.is_empty() {
            self.state = State::Said(EMPTY.into());
            return;
        }
        self.state = State::There;
        let newest = all.newest.iter().take(self.fits());
        for one in newest {
            let mut file = File::new(&self.path, one, self.clock, &self.choices);
            if let Some(old) = was.iter().find(|old| old.same(&file)) {
                file.icon = old.icon.clone();
                file.picture = old.picture.clone()
            }
            self.files.push(file)
        }
    }
    /// Its list of files is in a cloud, and to read it would fetch it.
    pub fn is_away(&mut self) {
        self.state = State::Said(AWAY_FOLDER.into())
    }
    pub fn waits(&self) -> bool {
        matches!(self.state, State::Waits)
    }
    /// How many files there is room for.
    fn fits(&self) -> usize {
        let left = self.room.1 - 2. * PAD - GAP - FOOT;
        ((left / ROW) as usize).clamp(1, NEWEST)
    }
    /// The icon of a file, or its picture, has come. False where it is not
    /// shown.
    pub fn icon(&mut self, path: &Path, icon: Arc<Image>) -> bool {
        let file = self.files.iter_mut().find(|f| f.path == path);
        file.map(|f| f.icon = Some(icon)).is_some()
    }
    pub fn picture(&mut self, path: &Path, picture: Arc<Image>) -> bool {
        let file = self.files.iter_mut().find(|f| f.path == path);
        let ground = Ground::of(&picture);
        file.map(|f| f.picture = Some((picture, ground))).is_some()
    }
    /// How many files are named.
    pub fn len(&self) -> usize {
        self.files.len()
    }
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
    /// The file of a spot, and whether it is a folder.
    pub fn file(&self, i: usize) -> Option<(&Path, bool)> {
        self.files.get(i).map(|f| (&*f.path, f.is.folder))
    }
    /// What it looks like in somebody's hand.
    pub fn in_hand(&self, i: usize) -> Option<Arc<Image>> {
        let file = self.files.get(i)?;
        let picture = file.picture.as_ref().map(|(image, _)| image);
        picture.or(file.icon.as_ref()).cloned()
    }
    /// Where the keyboard begins: on the newest file, or else on the folder.
    pub fn first(&self) -> Spot {
        match self.files.is_empty() {
            true => Spot::Whole,
            false => Spot::File(0),
        }
    }
    /// The file a spot is about.
    pub fn of(&self, spot: Spot) -> Option<usize> {
        match spot {
            Spot::File(i) | Spot::Eye(i) => Some(i),
            Spot::Whole => None,
            _ => self.look.as_ref().map(|l| l.of),
        }
    }
    /// The pointer or the keyboard is on something that would be another one
    /// if the files changed now.
    pub fn holds_still(&self) -> bool {
        self.look.is_some() || matches!(self.over, Some(Spot::File(_) | Spot::Eye(_)))
    }

    // ---- The file that is looked at ----

    pub fn looks_at(&self) -> Option<usize> {
        self.look.as_ref().map(|l| l.of)
    }
    /// All there is to be seen of it is there.
    pub fn is_whole(&self) -> bool {
        self.look.as_ref().is_some_and(|l| l.view.is_whole())
    }
    /// Look into a file, or into another one.
    pub fn look(&mut self, i: usize, now: f64) {
        let Some(file) = self.files.get(i) else {
            return;
        };
        // Over what is in it stands its whole name.
        let facts = preview::Facts {
            is: Some(file.is),
            closed: self.closed,
            ..preview::Facts::at(file.path.clone())
        };
        let clock = self.clock;
        let look = self.look.get_or_insert_with(|| Look {
            of: i,
            view: View::default(),
        });
        look.of = i;
        look.view.clock = clock;
        look.view.show(Some(facts), now);
        self.over = None
    }
    /// The one before it or after it. False at either end.
    pub fn look_on(&mut self, on: bool, now: f64) -> bool {
        let Some(at) = self.looks_at() else {
            return false;
        };
        let to = if on { Some(at + 1) } else { at.checked_sub(1) };
        let Some(to) = to.filter(|to| *to < self.files.len()) else {
            return false;
        };
        self.look(to, now);
        true
    }
    /// Back to the files. The one that was looked at.
    pub fn put_away(&mut self) -> Option<usize> {
        let mut look = self.look.take()?;
        look.view.show(None, 0.);
        self.keep_wants(&mut look.view);
        self.over = None;
        Some(look.of)
    }
    fn keep_wants(&mut self, view: &mut View) {
        let (asks, stops) = view.wants();
        // Somebody who has left never had to be asked for.
        self.wants.0.retain(|a| !stops.contains(&a.ticket));
        self.wants.0.extend(asks);
        self.wants.1.extend(stops)
    }
    /// What is to be found out now, and the tickets nobody waits for.
    pub fn wants(&mut self) -> (Vec<preview::Ask>, Vec<u64>) {
        std::mem::take(&mut self.wants)
    }
    /// An answer. False when nobody waits for it.
    pub fn told(&mut self, ticket: u64, told: Told, now: f64) -> bool {
        let look = self.look.as_mut();
        look.is_some_and(|l| l.view.told(ticket, told, now))
    }
    /// A turn of the wheel, in units.
    pub fn turn(&mut self, by: f64, whole: bool) -> bool {
        let Some(look) = self.look.as_mut().filter(|l| l.view.scrolls()) else {
            return false;
        };
        look.view.turn(by, whole);
        true
    }
    /// As much as is in sight, by a key.
    pub fn page(&mut self, down: bool, whole: bool) -> bool {
        let Some(look) = self.look.as_mut().filter(|l| l.view.scrolls()) else {
            return false;
        };
        look.view.page(down, whole);
        true
    }
    /// To its beginning, or its end.
    pub fn end(&mut self, last: bool) {
        if let Some(look) = &mut self.look {
            look.view.end(last)
        }
    }
    /// Where the thumb of its bar begins, and to have it begin elsewhere.
    pub fn thumb(&self) -> Option<f32> {
        self.look.as_ref()?.view.thumb().map(|at| at.y)
    }
    pub fn pull(&mut self, y: f32) {
        if let Some(look) = &mut self.look {
            look.view.thumb_to(y)
        }
    }
    pub fn press(&mut self, what: Press) {
        if let Some(look) = &mut self.look {
            look.view.press(what);
            let mut view = std::mem::take(&mut look.view);
            self.keep_wants(&mut view);
            if let Some(look) = &mut self.look {
                look.view = view
            }
        }
    }
    /// The next picture of it. True while something on it is on its way.
    pub fn step(&mut self, dt: f64, now: f64) -> bool {
        let look = self.look.as_mut();
        look.is_some_and(|l| l.view.step(dt, now))
    }
    /// When it looks different although nothing happens.
    pub fn wake_at(&self) -> Option<f64> {
        self.look.as_ref()?.view.wake_at()
    }

    // ---- Places ----

    /// How large it is now, in units.
    pub fn size(&self) -> (f32, f32) {
        let most = |want: f32, room: f32, least: f32| want.min(room).max(least);
        if self.look.is_some() {
            let (w, h) = (
                most(LOOK.0, self.room.0, LEAST.0),
                most(LOOK.1 + FOOT, self.room.1, LEAST.1),
            );
            return (w.round(), h.round());
        }
        let wide = most(WIDE, self.room.0, LEAST.0).round();
        (wide, 2. * PAD + self.high() + GAP + FOOT)
    }
    /// How high the files are, or what stands in their place.
    fn high(&self) -> f32 {
        match self.state {
            State::There => self.files.len() as f32 * ROW,
            _ => SAID,
        }
    }
    /// Lay the file that is looked at, which says what it has to know.
    pub fn lay(&mut self, scale: f32, r: &Renderer, now: f64) {
        let (w, h) = self.size();
        let Some(look) = &mut self.look else { return };
        let mut view = std::mem::take(&mut look.view);
        view.lay(Rect::new(0., 0., w, h - FOOT - PAD), scale, r, now);
        self.keep_wants(&mut view);
        if let Some(look) = &mut self.look {
            look.view = view
        }
    }
    /// Everything on it that can be pressed, and where. What lies over
    /// something else comes before it.
    pub fn spots(&self) -> Vec<(Spot, Rect)> {
        let (w, h) = self.size();
        let (x, wide, foot) = (PAD, w - 2. * PAD, h - PAD - FOOT);
        let Some(look) = &self.look else {
            let mut all = vec![];
            for i in 0..self.files.len() {
                let at = Rect::new(x, PAD + i as f32 * ROW, wide, ROW);
                let eye = Rect::new(at.right() - EYE - 8., at.mid() - EYE / 2., EYE, EYE);
                all.extend([(Spot::Eye(i), eye), (Spot::File(i), at)])
            }
            all.push((Spot::Whole, Rect::new(x, foot, wide, FOOT)));
            return all;
        };
        const BUTTON: (f32, f32) = (84., 32.);
        let y = foot + (FOOT - BUTTON.1) / 2.;
        let at = |x: f32| Rect::new(x, y, BUTTON.0, BUTTON.1);
        let inset = PAD + 5.;
        let mut all = vec![
            (Spot::Back, at(inset)),
            (Spot::Open, at(w - inset - BUTTON.0)),
        ];
        let presses = look.view.presses().into_iter();
        all.extend(presses.map(|(press, at, _)| (Spot::In(press), at)));
        all.push((Spot::Body, Rect::new(0., 0., w, foot)));
        all
    }
    pub fn place(&self, spot: Spot) -> Option<Rect> {
        let mut all = self.spots().into_iter();
        all.find(|s| s.0 == spot).map(|s| s.1)
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<Spot> {
        let mut all = self.spots().into_iter();
        all.find(|s| s.1.has((x, y))).map(|s| s.0)
    }

    // ---- What is said of it ----

    /// What the button is called over a file nobody has looked into yet.
    pub fn button(&self) -> &'static str {
        let look = self.look.as_ref();
        look.map_or("", |l| l.view.called(Press::Fetch))
    }
    /// What stands in the place of the files.
    pub fn says(&self) -> Option<&str> {
        match &self.state {
            State::Waits => Some(NO_ANSWER),
            State::Said(what) => Some(what),
            State::There => None,
        }
    }
    /// A file for a screen reader: its name, and what stands below that.
    pub fn spoken(&self, i: usize) -> Option<(String, String)> {
        let file = self.files.get(i)?;
        let mut name = file.name.clone();
        if let Some(tag) = &file.tag {
            // Whoever cannot see the mark has to hear of it.
            name = format!("{name}, {tag}")
        }
        let mut said = file.said.replace(DOT, ", ");
        if file.is.folder {
            said = format!("{}, {said}", words::FOLDER)
        } else if file.is.away {
            said = format!("{said}, {}", words::ONLINE_ONLY)
        }
        Some((name, said))
    }
    pub fn preview_name(&self, what: Press) -> String {
        self.look
            .as_ref()
            .map_or_else(String::new, |l| l.view.name_of(what))
    }
    /// The same for the file that is looked at, with what of a text is in
    /// sight.
    pub fn look_spoken(&self) -> Option<(String, Option<String>)> {
        let look = self.look.as_ref()?;
        Some((look.view.spoken(), look.view.reads()))
    }
    pub fn count(&self) -> &str {
        &self.count
    }

    // ---- How it is drawn ----

    /// What stands on the card. The card itself is somebody else's.
    pub fn draw(&self, c: &Canvas, s: &Skin) {
        let s = &s.there();
        let _ink = c.pale_scope(s.sheet.light);
        if let Some(look) = &self.look {
            let over = match self.over {
                Some(Spot::In(press)) => Some(press),
                _ => None,
            };
            look.view.draw(c, s, (0., 0.), over);
            for (spot, name, glyph) in [
                (Spot::Back, BACK, Some(Glyph::Left)),
                (Spot::Open, OPEN, None),
            ] {
                if let Some(at) = self.place(spot) {
                    self.draw_button(c, s, at, spot, name, glyph)
                }
            }
            return;
        }
        let (w, _) = self.size();
        for (i, file) in self.files.iter().enumerate() {
            self.draw_file(c, s, i, file)
        }
        if let Some(says) = self.says() {
            let wide = c.renderer().line_width(says, TEXT, 0).min(w - 4. * PAD);
            c.line_of(Line {
                cut: Cut::Middle,
                ..line(
                    says,
                    (w - wide) / 2.,
                    PAD + SAID / 2.,
                    wide + 1.,
                    TEXT,
                    s.quiet(),
                )
            });
        }
        self.draw_foot(c, s)
    }
    /// What the pointer or the keyboard is on.
    fn draw_plate(&self, c: &Canvas, s: &Skin, at: Rect) {
        if let Some(theme) = c.theme() {
            return c.inked(false, || {
                let (w, h) = (at.w - 1., at.h - 1.);
                c.ring(at.x + 0.5, at.y + 0.5, w, h, 0., theme.text, 1., 1.)
            });
        }
        let r = match s.body.style {
            InterfaceStyle::Dither => 0.,
            InterfaceStyle::Focus => 5.,
            InterfaceStyle::Sable => 9.,
        };
        c.fill(at.x, at.y, at.w, at.h, r, WHITE, 0.07);
        if s.is(InterfaceStyle::Sable) && !s.body.contrast {
            c.ring(at.x, at.y, at.w, at.h, r, WHITE, 0.06, c.px)
        }
    }
    fn draw_file(&self, c: &Canvas, s: &Skin, i: usize, file: &File) {
        let at = Rect::new(PAD, PAD + i as f32 * ROW, self.size().0 - 2. * PAD, ROW);
        let on = matches!(self.over, Some(Spot::File(k) | Spot::Eye(k)) if k == i);
        if on {
            self.draw_plate(c, s, at)
        }
        let square = Rect::new(at.x + 8., at.y + (ROW - PICTURE) / 2., PICTURE, PICTURE);
        self.draw_picture(c, s, file, square);
        // The button has its room whether it is there or not, so the name
        // never moves.
        let x = square.right() + 11.;
        let mut room = at.right() - EYE - 14. - x;
        let y = at.y + ROW / 2.;
        if let Some(tag) = &file.tag {
            let w = c.renderer().width_of(&tag_line(tag)) + 12.;
            marks::ending(c, tag, (x + room - w, y - 8.5), w, 16.);
            room -= w + 8.
        }
        c.line_of(Line {
            cut: Cut::Middle,
            ..line(&file.name, x, y - 8.5, room, TEXT, WHITE)
        });
        let mut from = x;
        if file.is.away {
            c.glyph_stamp(Glyph::Cloud, x, y + 2.5, 13., s.quiet());
            from += 18.
        }
        c.line_of(Line {
            weight: TABULAR,
            ..line(
                &file.said,
                from,
                y + 9.,
                room - (from - x),
                SMALL,
                s.quiet(),
            )
        });
        if on {
            let eye = Rect::new(at.right() - EYE - 8., at.mid() - EYE / 2., EYE, EYE);
            let hot = self.over == Some(Spot::Eye(i));
            marks::face(c, s, eye, if hot { 0.16 } else { 0.07 });
            let ink = if hot { WHITE } else { s.quiet() };
            c.glyph_stamp(Glyph::Eye, eye.x + 6., eye.y + 6., 16., ink)
        }
    }
    fn draw_picture(&self, c: &Canvas, s: &Skin, file: &File, at: Rect) {
        if let Some((image, ground)) = &file.picture {
            // A pixel for a pixel where it was made for this place.
            let k = c.px.min(at.w / image.width.max(image.height) as f32);
            let (w, h) = (image.width as f32 * k, image.height as f32 * k);
            let (x, y) = (
                c.snap(at.x + (at.w - w) / 2.),
                c.snap(at.y + (at.h - h) / 2.),
            );
            return marks::picture(c, s, (image, *ground), Rect::new(x, y, w, h), 1.);
        }
        if file.is.folder {
            let inset = 3.;
            let size = at.w - 2. * inset;
            return marks::folder(c, s, at.x + inset, at.y + inset, size, 1.);
        }
        match &file.icon {
            Some(icon) => {
                let size = icon.width as f32 * c.px;
                let gap = (at.w - size) / 2.;
                let (x, y) = (c.snap(at.x + gap), c.snap(at.y + gap));
                marks::icon(c, icon, (x, y), size, 1.)
            }
            None => c.glyph_stamp(Glyph::File, at.x + 4., at.y + 4., 24., s.quiet()),
        }
    }
    /// The folder: its name, what it holds and the way into it.
    fn draw_foot(&self, c: &Canvas, s: &Skin) {
        let Some(at) = self.place(Spot::Whole) else {
            return;
        };
        let y = c.snap(at.y - GAP / 2.);
        c.fill(at.x + 8., y, at.w - 16., c.px, 0., WHITE, 0.09);
        let on = self.over == Some(Spot::Whole);
        if on {
            self.draw_plate(c, s, at)
        }
        marks::folder(c, s, at.x + 14., at.mid() - 10., 20., 1.);
        let (x, end) = (at.x + 51., at.right() - 30.);
        let wide = c.renderer().line_width(&self.count, SMALL, TABULAR);
        // The name has what the count leaves, and never less than half.
        let room = (end - x - wide - 14.).max((end - x) / 2.);
        c.line_of(Line {
            weight: 1,
            cut: Cut::Middle,
            ..line(&self.name, x, at.mid(), room, TEXT, WHITE)
        });
        c.line_of(Line {
            weight: TABULAR,
            right: true,
            ..line(
                &self.count,
                x + room + 14.,
                at.mid(),
                end - x - room - 14.,
                SMALL,
                s.quiet(),
            )
        });
        let ink = if on { WHITE } else { s.quiet() };
        c.glyph_stamp(Glyph::Right, at.right() - 24., at.mid() - 7., 14., ink)
    }
    fn draw_button(
        &self,
        c: &Canvas,
        s: &Skin,
        at: Rect,
        spot: Spot,
        name: &str,
        glyph: Option<Glyph>,
    ) {
        let hot = self.over == Some(spot);
        marks::face(c, s, at, if hot { 0.15 } else { 0.085 });
        let wide = c.renderer().line_width(name, TEXT, 1);
        let lead = if glyph.is_some() { 16. } else { 0. };
        let x = at.x + (at.w - wide - lead) / 2.;
        if let Some(glyph) = glyph {
            c.glyph_stamp(glyph, x - 3., at.mid() - 6.5, 13., WHITE)
        }
        c.line_of(Line {
            weight: 1,
            ..line(name, x + lead, at.mid(), wide + 1., TEXT, WHITE)
        });
    }
}

#[cfg(test)]
mod tests;
