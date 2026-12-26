//! The tabs of a browser, and the page in front. They take the commands that
//! the extra keys of a keyboard send, which Chromium and Firefox know in every
//! language and answer with whether they took it. That is not yet whether
//! anything came of it: a page can ask before it is left, and then nothing has
//! happened.
use super::*;
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;

/// What the window of a browser can be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Steer {
    NewTab,
    Back,
    Forward,
    Reload,
}
/// What came of that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Steered {
    Did,
    /// There may be no page to go back to.
    Not,
    /// The browser asks something, mostly whether the page may be left.
    /// Nothing was told to it after that.
    Asks,
    /// It took it, as it takes everything, and nothing was seen to come of it.
    Unseen,
    Stopped,
}
/// What came of closing a tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Closed {
    /// It is gone, by its name.
    Gone(String),
    /// It is still there, for its page asks first. Without a name: the browser
    /// was asking something before, and nothing was told to it.
    Asks(Option<String>),
    /// Several are selected, and the browser would close all of them.
    Many,
    /// It could not be brought to the front, and nothing was closed.
    Kept(String),
    /// More than one is called that.
    Alike(String),
    Missing,
    Unseen(String),
    Not,
    Stopped,
}
/// How long a page takes to ask whether it may be left.
const ASKS: Duration = Duration::from_millis(600);
/// How long a tab takes to go.
const GOES: Duration = Duration::from_millis(2500);
/// A page may call itself something else just as it asks.
const SETTLES: Duration = Duration::from_millis(150);
const GLANCE: Duration = Duration::from_millis(25);
/// How long a window that has just come back may tell of no tab.
const SHOWS: Duration = Duration::from_millis(500);
/// How long Firefox may take to say that it closes a tab, in milliseconds.
const SAYS: u32 = 800;

/// Whether a browser waits for an answer: its window takes nothing from the
/// person then. What is sent to it comes through all the same, and a second
/// "close" is taken for a yes.
fn asks(h: HWND) -> bool {
    unsafe { IsWindow(Some(h)).as_bool() && !IsWindowEnabled(h).as_bool() }
}
/// Sends a window the command of such a key, by its number in winuser.h,
/// where they are called APPCOMMAND_… Whether it was taken.
fn send(h: HWND, command: isize, wait: u32) -> Done<bool> {
    let mut took = 0usize;
    let sent = unsafe {
        SendMessageTimeoutW(
            h,
            WM_APPCOMMAND,
            WPARAM(h.0 as usize),
            LPARAM(command << 16),
            SMTO_ABORTIFHUNG,
            wait,
            Some(&mut took),
        )
    };
    match sent.0 {
        0 => Err(Why::Hangs),
        _ => Ok(took != 0),
    }
}
/// What a window shows, by its title: all but the name of the browser.
fn page_of(h: HWND) -> String {
    let title = list::tidy(&title(h));
    let ends = [" - ", " – ", " — "].iter().filter_map(|b| title.rfind(b));
    let end = ends.max().unwrap_or(title.len());
    title[..end].trim().to_owned()
}
/// The name of a tab without the memory it takes, which Chrome puts behind it
/// in the words of its language: "Inbox - Memory usage - 332 MB". That number
/// is another one by the time somebody has said which tab they mean.
pub(super) fn without_memory(name: &str) -> &str {
    let ends = |text: &str| {
        let all = [" - ", " – ", " — "].iter();
        all.filter_map(|b| text.rfind(b).map(|at| (at, at + b.len())))
            .max()
    };
    let Some((from, amount)) = ends(name) else {
        return name;
    };
    let amount = name[amount..].trim();
    let unit = amount.trim_start_matches(|c: char| !c.is_alphabetic());
    let is = amount.starts_with(|c: char| c.is_ascii_digit())
        && matches!(
            unit,
            "KB" | "MB" | "GB" | "kB" | "Ko" | "Mo" | "Go" | "КБ" | "МБ" | "ГБ"
        );
    match ends(&name[..from]).filter(|_| is) {
        Some((at, _)) => &name[..at],
        None => name,
    }
}
/// What a tab is known by here. The control keeps all of its name: by that it
/// is found again before anything is done with it.
fn called(tab: &list::Seen) -> &str {
    without_memory(&tab.name)
}
/// What a tab is called, for a person. Chrome has more behind its name, as
/// that it can be heard.
fn name_of(tab: &str, h: HWND) -> String {
    let page = page_of(h);
    match !page.is_empty() && tab.starts_with(&page) {
        true => list::cut(&page),
        false => list::cut(tab),
    }
}

/// Tells it once.
pub fn steer(app: App, what: Steer, terms: &Terms) -> Result<Steered, Why> {
    let terms = terms.clone();
    ask(move |hands| hands.steer(app, what, &terms))
}
/// Closes the tab in front, or the one that is called this, from its first
/// letter to its last.
pub fn close(app: App, name: Option<&str>, terms: &Terms) -> Result<Closed, Why> {
    let (name, terms) = (name.map(str::to_owned), terms.clone());
    ask(move |hands| hands.close(app, name.as_deref(), &terms))
}
/// What the tabs of a window are called. None of them, where the browser does
/// not show them, as in full screen.
pub fn names(app: App, terms: &Terms) -> Result<Vec<String>, Why> {
    let terms = terms.clone();
    ask(move |hands| {
        let end = Instant::now() + SHOWS;
        loop {
            let (ward, root) = hands.browser(app, &terms)?;
            let tabs = hands.tabs(&ward, &root)?;
            // Edge tells of them only a moment after it has come back.
            if !tabs.is_empty() || Instant::now() >= end || terms.stopped() {
                return Ok(tabs.iter().map(|t| called(t).to_owned()).collect());
            }
            std::thread::sleep(LOOK)
        }
    })
}
/// Whether a window of a browser is a private one, or why nobody can tell.
/// `inside`: Sable may read it, which wakes that of Vivaldi.
pub fn is_private(app: App, inside: bool, terms: &Terms) -> Result<bool, Why> {
    /// What is drawn is there to be read a moment after the first look.
    const DRAWN: Duration = Duration::from_millis(400);
    let terms = terms.clone();
    ask(move |hands| {
        if sealed::is_private(&title(HWND(app.window as _))) {
            return Ok(true);
        }
        // One that shows a page with passwords is closed to Sable, and can be
        // a private one or not.
        let ward = ward_unless(app, |_, _, _| None)?;
        let (root, name) = hands.patient(&ward, || unsafe {
            let root = hands.uia.ElementFromHandle(ward.window())?;
            let name = root.CurrentName()?.to_string();
            Ok((root, name))
        })?;
        if sealed::is_private(&name) {
            return Ok(true);
        }
        let mut told = hands.private(&ward, &root)?;
        if told.is_none() && inside {
            // It has drawn nothing yet that could be read. That it is sealed
            // is what is asked here, and no reason to stop.
            let _ = hands.wake(&ward, &root, &terms);
            told = hands.private(&ward, &root)?
        }
        let end = Instant::now() + DRAWN;
        while told.is_none() && Instant::now() < end && !terms.stopped() {
            std::thread::sleep(LOOK);
            told = hands.private(&ward, &root)?
        }
        told.ok_or(match ward.hidden {
            true => Why::Asleep,
            false => Why::Unclear,
        })
    })
}
impl Hands {
    /// A window of a browser, open to Sable and awake.
    fn browser(&mut self, app: App, terms: &Terms) -> Done<(Ward, IUIAutomationElement)> {
        // One of an administrator takes nothing from here.
        let ward = ward(app, &terms.excluded)?;
        let root = self.root(&ward, terms)?;
        self.wake(&ward, &root, terms)?;
        Ok((ward, root))
    }
    fn steer(&mut self, app: App, what: Steer, terms: &Terms) -> Done<Steered> {
        let ward = ward(app, &terms.excluded)?;
        let h = ward.window();
        if asks(h) {
            return Ok(Steered::Asks);
        }
        // A new tab has nothing to do with the page that is there.
        let root = match what {
            Steer::NewTab => None,
            _ => Some(self.browser(app, terms)?.1),
        };
        if let Some(root) = &root {
            if self.prompts(&ward, root, false)? {
                return Ok(Steered::Asks);
            }
        }
        let gecko = GECKO.contains(&ward.exe.as_str());
        if gecko && what == Steer::NewTab {
            return self.new_tab(app, h, terms);
        }
        let turns = matches!(what, Steer::Back | Steer::Forward);
        // Firefox takes these also where there is no page to turn to.
        let blind = turns && gecko;
        // There the page before may keep the title of the other for good, as
        // on YouTube. Its address is another one.
        let shows = || {
            let root = root.as_ref().filter(|_| blind)?;
            let all = self.addresses(root, false).ok()?;
            (!all.is_empty()).then_some(all)
        };
        let from = shows();
        if terms.stopped() {
            return Ok(Steered::Stopped);
        }
        let before = title(h);
        let took = send(
            h,
            match what {
                Steer::Back => 1,
                Steer::Forward => 2,
                Steer::Reload => 3,
                Steer::NewTab => 29,
            },
            SLOW,
        )?;
        if !took {
            // Of these commands Vivaldi does not know the two that turn pages.
            return match what {
                Steer::Back if ward.exe == "vivaldi" => self.turn(&ward, XBUTTON1, terms),
                Steer::Forward if ward.exe == "vivaldi" => self.turn(&ward, XBUTTON2, terms),
                _ => Ok(Steered::Not),
            };
        }
        let wait = match what {
            Steer::NewTab => Duration::ZERO,
            _ if blind => TURNS,
            _ => ASKS,
        };
        let end = Instant::now() + wait;
        let prompts = || {
            let root = root.as_ref();
            root.is_some_and(|root| self.prompts(&ward, root, false).unwrap_or(false))
        };
        loop {
            if asks(h) || prompts() {
                return Ok(Steered::Asks);
            }
            let turned = match &from {
                // The tab that was in front just before can still be there.
                Some(from) => shows().is_some_and(|now| now.iter().any(|a| !from.contains(a))),
                None => title(h) != before,
            };
            if turns && turned {
                return Ok(Steered::Did);
            }
            if Instant::now() >= end || terms.stopped() {
                return Ok(match blind {
                    true => Steered::Unseen,
                    false => Steered::Did,
                });
            }
            std::thread::sleep(if gecko { LOOK } else { GLANCE });
        }
    }
    /// Whether Firefox waits for an answer in this window. It asks inside of
    /// it, and only about the tab the question stands in. A second "close" is
    /// taken for a yes there too. `all`: in any tab, for the one that has just
    /// come to the front may not count as seen yet.
    fn prompts(&self, ward: &Ward, root: &IUIAutomationElement, all: bool) -> Done<bool> {
        if !GECKO.contains(&ward.exe.as_str()) {
            return Ok(false);
        }
        self.patient(ward, || unsafe {
            let is = |what, value: &str| self.is(what, windows::core::BSTR::from(value).into());
            let inside = |from: &IUIAutomationElement, is: &IUIAutomationCondition| {
                let all = match from.FindAll(TreeScope_Children, is) {
                    Ok(all) => all,
                    // Nothing found is no array at all.
                    Err(e) if e.code().is_ok() => return Ok(vec![]),
                    Err(e) => return Err(e),
                };
                (0..all.Length()?).map(|at| all.GetElement(at)).collect()
            };
            let every = match all {
                true => self.uia.CreateTrueCondition()?,
                false => self.is(UIA_IsOffscreenPropertyId, false.into())?,
            };
            // Never into the pages, which can be long: from what holds the
            // tabs to a tab, to the frame of a question, to the question.
            let mut at = vec![root.clone()];
            for step in [
                is(UIA_AutomationIdPropertyId, "tabbrowser-tabpanels")?,
                every,
                is(UIA_ClassNamePropertyId, "dialogFrame")?,
                is(UIA_AutomationIdPropertyId, "commonDialogWindow")?,
            ] {
                let mut next = vec![];
                for from in &at {
                    next.extend(inside(from, &step)?)
                }
                at = next
            }
            Ok(!at.is_empty())
        })
    }
    /// Firefox opens a tab and says that it did not. So they are counted, and
    /// in a window that may not be read its title has to do.
    fn new_tab(&mut self, app: App, h: HWND, terms: &Terms) -> Done<Steered> {
        let mut count = || {
            let (ward, root) = self.browser(app, terms).ok()?;
            let tabs = self.tabs(&ward, &root).ok()?.len();
            (tabs > 0).then_some(tabs)
        };
        let (many, was) = (count(), title(h));
        if terms.stopped() {
            return Ok(Steered::Stopped);
        }
        send(h, 29, SLOW)?;
        let end = Instant::now() + TURNS;
        loop {
            let new = match many {
                Some(many) => count().is_some_and(|now| now > many),
                None => title(h) != was,
            };
            if new {
                return Ok(Steered::Did);
            }
            if Instant::now() >= end || terms.stopped() {
                return Ok(Steered::Unseen);
            }
            std::thread::sleep(LOOK);
        }
    }
    /// The button at the side of a mouse that turns a page, told to this window
    /// alone. Nothing answers that, and so it is seen by the address of the
    /// page.
    fn turn(&self, ward: &Ward, button: u16, terms: &Terms) -> Done<Steered> {
        let root = self.root(ward, terms)?;
        let before = self.addresses(&root, false).map_err(fault)?;
        let window = ward.window();
        let mut size = RECT::default();
        unsafe { GetClientRect(window, &mut size).map_err(fault)? }
        if size.right == 0 || size.bottom == 0 {
            return Ok(Steered::Not);
        }
        if terms.stopped() {
            return Ok(Steered::Stopped);
        }
        // The page is in the middle, whatever stands around it.
        let at = LPARAM((((size.bottom / 2) as isize) << 16) | (size.right / 2) as isize);
        let which = (button as usize) << 16;
        // As winuser.h has them: the button that is down, beside which it is.
        let down = if button == XBUTTON1 { 0x20 } else { 0x40 };
        for (message, buttons) in [
            (WM_MOUSEMOVE, 0),
            (WM_XBUTTONDOWN, which | down),
            (WM_XBUTTONUP, which),
        ] {
            unsafe { PostMessageW(Some(window), message, WPARAM(buttons), at).map_err(fault)? }
        }
        let end = Instant::now() + TURNS;
        while Instant::now() < end && !terms.stopped() {
            std::thread::sleep(LOOK);
            if asks(window) {
                return Ok(Steered::Asks);
            }
            let now = self.addresses(&root, false).unwrap_or_default();
            if !now.is_empty() && now != before {
                return Ok(Steered::Did);
            }
        }
        Ok(Steered::Not)
    }
    fn close(&mut self, app: App, name: Option<&str>, terms: &Terms) -> Done<Closed> {
        // Vivaldi cannot be read while its page waits for an answer, and then
        // nobody knows whether the window is a private one either.
        let h = ward(app, &terms.excluded)?.window();
        if asks(h) {
            return Ok(Closed::Asks(None));
        }
        let (ward, root) = self.browser(app, terms)?;
        let tabs = self.tabs(&ward, &root)?;
        let before = tabs.len();
        let chosen = |t: &list::Seen| t.state == State::Chosen;
        if tabs.iter().filter(|t| chosen(t)).count() > 1 {
            return Ok(Closed::Many);
        }
        // Edge has more in its title than the page: "… and 4 more pages -
        // Personal". So a tab goes by its own name, where it is seen.
        let mut tab = tabs
            .iter()
            .find(|t| chosen(t))
            .map(|t| called(t).to_owned());
        if let Some(name) = name {
            let mut those = (0..before).filter(|at| called(&tabs[*at]) == name);
            let at = match (those.next(), those.next()) {
                (None, _) => return Ok(Closed::Missing),
                (_, Some(_)) => return Ok(Closed::Alike(list::cut(name))),
                (Some(at), None) => at,
            };
            if !chosen(&tabs[at]) {
                match self.choose(&ward, tabs, at, terms)? {
                    Tab::Chosen(_) | Tab::Already(_) => {}
                    Tab::Stopped => return Ok(Closed::Stopped),
                    _ => return Ok(Closed::Kept(list::cut(name))),
                }
            }
            tab = Some(name.to_owned())
        }
        if terms.stopped() {
            return Ok(Closed::Stopped);
        }
        if self.prompts(&ward, &root, name.is_some())? {
            return Ok(Closed::Asks(None));
        }
        let (page, was) = (page_of(h), title(h));
        if name.is_none() {
            // A tab that has just come is in the title before it is among the
            // tabs, and then the one before it still counts as the chosen one.
            let full = list::tidy(&was);
            tab = tab.filter(|t| full.starts_with(t.as_str()) || t.starts_with(&page));
        }
        let name = match &tab {
            Some(tab) => name_of(tab, h),
            None => list::cut(&page),
        };
        let same = |t: &list::Seen| {
            t.name.starts_with(&page) || tab.as_ref().is_some_and(|tab| t.name.starts_with(tab))
        };
        let gecko = GECKO.contains(&ward.exe.as_str());
        let took = match send(h, 31, if gecko { SAYS } else { SLOW }) {
            // Firefox says nothing before its question is answered, and now
            // and then that it did not where it did.
            Err(Why::Hangs) | Ok(false) if gecko => true,
            took => took?,
        };
        if !took {
            return Ok(Closed::Not);
        }
        let end = Instant::now() + GOES;
        while Instant::now() < end {
            if asks(h) || self.prompts(&ward, &root, false).unwrap_or(false) {
                return Ok(Closed::Asks(Some(name)));
            }
            if title(h) != was {
                std::thread::sleep(SETTLES);
                break;
            }
            std::thread::sleep(GLANCE)
        }
        // The next one can have the same name, and one that stays can change
        // its own. So they are counted, where they can be seen.
        let end = Instant::now() + ASKS;
        loop {
            // The last one takes its window with it.
            if !unsafe { IsWindow(Some(h)) }.as_bool() {
                return Ok(Closed::Gone(name));
            }
            if asks(h) || self.prompts(&ward, &root, false).unwrap_or(false) {
                return Ok(Closed::Asks(Some(name)));
            }
            let left = self
                .root(&ward, terms)
                .and_then(|root| self.tabs(&ward, &root));
            let changed = title(h) != was;
            let gone = match left {
                Ok(left) if before > 1 => {
                    // One that has just come may not have been counted. Firefox
                    // tells of all of them, and its question may come later.
                    let there = left.iter().any(same);
                    let new = changed && !there && !gecko;
                    left.len() < before || new
                }
                _ => changed,
            };
            if gone {
                return Ok(Closed::Gone(name));
            }
            if Instant::now() >= end {
                return Ok(Closed::Unseen(name));
            }
            std::thread::sleep(LOOK)
        }
    }
}
/// Firefox and those that are made of it.
const GECKO: [&str; 5] = ["firefox", "librewolf", "waterfox", "floorp", "zen"];

/// Which tab of a window is wanted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum To {
    /// By what it is called, from the first letter to the last.
    Named(String),
    Next,
    Previous,
}
/// What came of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tab {
    /// It is the one in front now, by its name.
    Chosen(String),
    /// It was before.
    Already(String),
    Missing,
    /// The browser shows no tabs, as in full screen.
    Hidden,
    /// It was asked for, and was not seen to come.
    Unseen(String),
    Stopped,
}
/// Brings a tab of this window to its front.
pub fn tab(app: App, to: &To, terms: &Terms) -> Result<Tab, Why> {
    let (to, terms) = (to.clone(), terms.clone());
    ask(move |hands| hands.tab(app, &to, &terms))
}
impl Hands {
    /// The tabs of the browser itself, with those it has no room for. A page
    /// can have tabs of its own.
    fn tabs(&self, ward: &Ward, root: &IUIAutomationElement) -> Done<Vec<list::Seen>> {
        let mut tabs = self.every(ward, root, UIA_TabItemControlTypeId)?;
        tabs.retain(|s| !self.in_a_page(root, s));
        // Edge tells of none while it is minimized.
        match tabs.is_empty() && ward.hidden {
            true => Err(Why::Asleep),
            false => Ok(tabs),
        }
    }
    fn tab(&mut self, app: App, to: &To, terms: &Terms) -> Done<Tab> {
        let (ward, root) = self.browser(app, terms)?;
        let tabs = self.tabs(&ward, &root)?;
        if tabs.is_empty() {
            return Ok(Tab::Hidden);
        }
        let now = tabs.iter().position(|s| s.state == State::Chosen);
        let at = match (to, now) {
            (To::Named(name), _) => match tabs.iter().position(|s| called(s) == name) {
                Some(at) => at,
                None => return Ok(Tab::Missing),
            },
            (_, None) => return Ok(Tab::Missing),
            (To::Next, Some(now)) => (now + 1) % tabs.len(),
            (To::Previous, Some(now)) => (now + tabs.len() - 1) % tabs.len(),
        };
        self.choose(&ward, tabs, at, terms)
    }
    fn choose(
        &mut self,
        ward: &Ward,
        mut tabs: Vec<list::Seen>,
        at: usize,
        terms: &Terms,
    ) -> Done<Tab> {
        let tab = tabs.swap_remove(at);
        let (is, h) = (called(&tab).to_owned(), ward.window());
        let name = || name_of(&is, h);
        if tab.state == State::Chosen {
            return Ok(Tab::Already(name()));
        }
        if terms.stopped() {
            return Ok(Tab::Stopped);
        }
        // Those of Vivaldi are part of its page, and only a click brings one
        // to the front. A window that is minimized takes none.
        if ward.exe == "vivaldi" {
            if ward.hidden {
                return Err(Why::Asleep);
            }
            return self.click(ward, &tab, terms).map(|seen| match seen {
                true => Tab::Chosen(name()),
                false => Tab::Unseen(name()),
            });
        }
        let view = self.hold(ward, vec![tab], None, None, 0, terms);
        self.strip = true;
        let did = self.work(view.id, 1, &Work::Choose, None, terms);
        self.strip = false;
        Ok(match did? {
            Worked::Seen { .. } => Tab::Chosen(name()),
            Worked::Already { .. } => Tab::Already(name()),
            Worked::Stopped { .. } => Tab::Stopped,
            _ => Tab::Unseen(name()),
        })
    }
}
