//! What a browser does for Sable without its window in front, without keys
//! and without the pointer. Its tabs take the commands that the extra keys of
//! a keyboard send, which Chromium and Firefox know in every language and
//! answer with whether they did it. And of a search that Sable has opened
//! there the first result can be opened: only on the page of that very
//! search, and only a link that stays on that site and leads to a result.
use super::{leads::Address, *};
use windows::Win32::Graphics::Gdi::ScreenToClient;

/// What the window of a browser can be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Steer {
    NewTab,
    CloseTab,
    Back,
    Forward,
    Reload,
}
/// Tells it once. Whether it did it: there may be no page to go back to.
pub fn steer(app: App, what: Steer, terms: &Terms) -> Result<bool, Why> {
    // One of an administrator takes nothing from here.
    let ward = ward(app, &terms.excluded)?;
    let h = ward.window();
    // As in winuser.h, where they are called APPCOMMAND_…
    let command: isize = match what {
        Steer::Back => 1,
        Steer::Forward => 2,
        Steer::Reload => 3,
        Steer::NewTab => 29,
        Steer::CloseTab => 31,
    };
    let mut did = 0usize;
    let sent = unsafe {
        SendMessageTimeoutW(
            h,
            WM_APPCOMMAND,
            WPARAM(app.window as usize),
            LPARAM(command << 16),
            SMTO_ABORTIFHUNG,
            SLOW,
            Some(&mut did),
        )
    };
    match sent.0 {
        0 => Err(Why::Hangs),
        // Of these commands Vivaldi does not know the two that turn pages.
        _ if did == 0 && ward.exe == "vivaldi" => match what {
            Steer::Back => turn(app, XBUTTON1, terms),
            Steer::Forward => turn(app, XBUTTON2, terms),
            _ => Ok(false),
        },
        _ => Ok(did != 0),
    }
}
/// The button at the side of a mouse that turns a page, told to this window
/// alone. Nothing answers that, and so it is seen by the address of the page.
fn turn(app: App, button: u16, terms: &Terms) -> Result<bool, Why> {
    let terms = terms.clone();
    ask(move |hands| {
        let ward = ward(app, &terms.excluded)?;
        let root = hands.root(&ward, &terms)?;
        hands.wake(&ward, &root, &terms)?;
        let before = hands.addresses(&root, false).map_err(fault)?;
        let window = ward.window();
        let mut size = RECT::default();
        unsafe { GetClientRect(window, &mut size).map_err(fault)? }
        if size.right == 0 || size.bottom == 0 || terms.stopped() {
            return Ok(false);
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
            let now = hands.addresses(&root, false).unwrap_or_default();
            if !now.is_empty() && now != before {
                return Ok(true);
            }
        }
        Ok(false)
    })
}

/// Which tab of a window is wanted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum To {
    /// By words of what it is called.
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
    /// More than one is called that.
    Several(Vec<String>),
    Missing,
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
    fn tab(&mut self, app: App, to: &To, terms: &Terms) -> Done<Tab> {
        let ward = ward(app, &terms.excluded)?;
        let root = self.root(&ward, terms)?;
        self.wake(&ward, &root, terms)?;
        let mut tabs = self.read(&ward, &root)?;
        // A page has tabs of its own, and they are none of the browser's.
        tabs.retain(|s| s.kind == Kind::Tab && !self.in_a_page(&root, s));
        let now = tabs.iter().position(|s| s.state == State::Chosen);
        let at = match (to, now) {
            (To::Named(words), _) => match which(tabs.iter().map(|s| s.name.as_str()), words) {
                Which::One(at) => at,
                Which::Several(names) => return Ok(Tab::Several(names)),
                Which::None => return Ok(Tab::Missing),
            },
            (_, None) => return Ok(Tab::Missing),
            (To::Next, Some(now)) => (now + 1) % tabs.len(),
            (To::Previous, Some(now)) => (now + tabs.len() - 1) % tabs.len(),
        };
        let name = tabs[at].short();
        if Some(at) == now {
            return Ok(Tab::Already(name));
        }
        let tab = tabs.swap_remove(at);
        // Those of Vivaldi are part of its page, and only a click brings one
        // to the front.
        if ward.exe == "vivaldi" {
            return self.click(&ward, &tab, terms).map(|seen| match seen {
                true => Tab::Chosen(name),
                false => Tab::Unseen(name),
            });
        }
        let view = self.hold(&ward, vec![tab], None, None, 0, terms);
        Ok(match self.work(view.id, 1, &Work::Choose, None, terms)? {
            Worked::Seen { .. } => Tab::Chosen(name),
            Worked::Already { .. } => Tab::Already(name),
            Worked::Stopped { .. } => Tab::Stopped,
            _ => Tab::Unseen(name),
        })
    }
}
impl Hands {
    /// A click on a tab of a window drawn by a page, told to that window
    /// alone: the pointer stays where it is. It goes to the words of the tab,
    /// for the cross that closes it stands at one end or the other. Without
    /// words in sight there is none. Whether the tab was seen to come.
    fn click(&self, ward: &Ward, tab: &list::Seen, terms: &Terms) -> Done<bool> {
        let (whole, words) = unsafe {
            let walker = self.uia.RawViewWalker().map_err(fault)?;
            let words = words_in(&walker, &tab.el, 4).ok_or(Why::NoWay)?;
            let place = |el: &IUIAutomationElement| el.CurrentBoundingRectangle().map_err(fault);
            (place(&tab.el)?, place(&words)?)
        };
        let place = on_the_words(whole, words).ok_or(Why::NoWay)?;
        if terms.stopped() {
            return Ok(false);
        }
        let window = ward.window();
        let mut at = place;
        unsafe {
            if !ScreenToClient(window, &mut at).as_bool() {
                return Err(Why::Gone);
            }
            let at = LPARAM(((at.y as isize) << 16) | (at.x as isize & 0xFFFF));
            // As winuser.h has it: the left button is down.
            const DOWN: usize = 1;
            for (message, buttons) in [(WM_MOUSEMOVE, 0), (WM_LBUTTONDOWN, DOWN), (WM_LBUTTONUP, 0)]
            {
                PostMessageW(Some(window), message, WPARAM(buttons), at).map_err(fault)?
            }
        }
        let end = Instant::now() + Duration::from_millis(1200);
        let chosen = UIA_SelectionItemIsSelectedPropertyId;
        while Instant::now() < end && !terms.stopped() {
            let now = unsafe { tab.el.GetCurrentPropertyValue(chosen) };
            if now.is_ok_and(|v| bool::try_from(&v).unwrap_or(false)) {
                return Ok(true);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        Ok(false)
    }
}
/// Where a tab is clicked: at the beginning of its words. A long name runs on
/// behind the end of its tab, where the cross that closes it lies on top of
/// it. Nowhere, where there is no room between the two.
fn on_the_words(tab: RECT, words: RECT) -> Option<POINT> {
    let high = words.bottom - words.top;
    let (left, right) = (words.left.max(tab.left), words.right.min(tab.right));
    let x = left + (high / 2).min((right - left) / 3);
    let clear = high > 0 && right - left >= 4 && x + 2 * high <= tab.right;
    let y = (words.top + words.bottom) / 2;
    (clear && (tab.top..tab.bottom).contains(&y)).then_some(POINT { x, y })
}
/// The first text in a control, as deep as this.
unsafe fn words_in(
    walker: &IUIAutomationTreeWalker,
    of: &IUIAutomationElement,
    deep: usize,
) -> Option<IUIAutomationElement> {
    let mut at = walker.GetFirstChildElement(of);
    while let Ok(el) = at {
        if el.CurrentControlType() == Ok(UIA_TextControlTypeId) {
            return Some(el);
        }
        let inside = (deep > 0).then(|| words_in(walker, &el, deep - 1));
        if let Some(found) = inside.flatten() {
            return Some(found);
        }
        at = walker.GetNextSiblingElement(&el)
    }
    None
}
#[derive(Debug, PartialEq, Eq)]
enum Which {
    One(usize),
    Several(Vec<String>),
    None,
}
/// The tab whose name has all these words in it. Of some with one name it is
/// the first.
fn which<'a>(names: impl Iterator<Item = &'a str>, words: &str) -> Which {
    let said = words::fold(words);
    let words: Vec<&str> = said.split(' ').filter(|w| !w.is_empty()).collect();
    let mut found: Vec<(usize, &str)> = vec![];
    for (at, name) in names.enumerate() {
        let low = words::fold(name);
        let has = !words.is_empty() && words.iter().all(|w| low.contains(w));
        if has && !found.iter().any(|(_, n)| *n == name) {
            found.push((at, name))
        }
    }
    // An answer to "Which tab?" is the whole name, and that may be a part of
    // another one.
    let whole = |(_, name): &&(usize, &str)| words::fold(&list::cut(name)) == said;
    if let Some((at, _)) = found.iter().find(whole) {
        return Which::One(*at);
    }
    match found.as_slice() {
        [] => Which::None,
        [(at, _)] => Which::One(*at),
        many => Which::Several(many.iter().take(5).map(|(_, n)| list::cut(n)).collect()),
    }
}

/// What came of the first result of a search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum First {
    /// It was opened, by the name it has there.
    Opened {
        name: String,
        seen: bool,
    },
    /// The page of the search did not come: a question about cookies may
    /// stand there.
    NoPage,
    /// The page is there, and none of its links leads to a result.
    NoResult,
    Stopped,
}
/// How long a page may take, its results once it is there, and the one that
/// was opened.
const PAGE: Duration = Duration::from_secs(10);
const RESULTS: Duration = Duration::from_secs(7);
const LEFT: Duration = Duration::from_secs(3);
const OPENS: Duration = Duration::from_secs(5);
const LOOK: Duration = Duration::from_millis(120);
/// How long the page before may take to come.
const TURNS: Duration = Duration::from_millis(2500);

/// Opens the first result of the search at `address`, which was opened in
/// this window just now. `mark` is what the address of a result has behind its
/// host.
pub fn first(app: App, address: &str, mark: &str, terms: &Terms) -> Result<First, Why> {
    let (address, mark, terms) = (address.to_owned(), mark.to_owned(), terms.clone());
    ask_for(REST, PAGE + RESULTS + OPENS + LIMIT, move |hands| {
        hands.first(app, &address, &mark, &terms)
    })
}
impl Hands {
    fn first(&mut self, app: App, address: &str, mark: &str, terms: &Terms) -> Done<First> {
        let ward = ward(app, &terms.excluded)?;
        let mut end = Instant::now() + PAGE;
        // When the page of the search was in sight last. The tab that was
        // there before may be a page of the same site.
        let mut there: Option<Instant> = None;
        // Why it could not be looked at the last time, if it could not.
        let mut unread;
        let (link, name) = loop {
            if terms.stopped() {
                return Ok(First::Stopped);
            }
            let shows = self.shows(&ward, terms, |page| same_search(page, address));
            unread = shows.as_ref().err().copied();
            match shows {
                Ok(true) => {
                    if there.is_none() {
                        end = Instant::now() + RESULTS
                    }
                    there = Some(Instant::now());
                    let root = self.root(&ward, terms)?;
                    // A page that builds itself has parts that are gone by
                    // the time they are asked.
                    if let Ok(Some(found)) = self.result(&root, address, mark) {
                        break found;
                    }
                }
                Ok(false) => {}
                // It is at work.
                Err(Why::Hangs | Why::Changed | Why::Unreadable) => {}
                Err(why) => return Err(why),
            }
            // Somebody may have gone on by hand meanwhile. A page that loads
            // is away for a moment too.
            let left = there.is_some_and(|there| there.elapsed() > LEFT);
            if left || Instant::now() >= end {
                return match (there, unread) {
                    (Some(_), _) if !left => Ok(First::NoResult),
                    (None, Some(why)) => Err(why),
                    _ => Ok(First::NoPage),
                };
            }
            std::thread::sleep(LOOK);
        };
        if terms.stopped() {
            return Ok(First::Stopped);
        }
        unsafe {
            link.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                .and_then(|p| p.Invoke())
                .map_err(fault)?
        }
        end = Instant::now() + OPENS;
        let there = |page: &str| is_result(page, address, mark);
        loop {
            // It was pressed, and nothing that is read now undoes that.
            let seen = self.shows(&ward, terms, there).unwrap_or(false);
            if seen || Instant::now() >= end || terms.stopped() {
                return Ok(First::Opened { name, seen });
            }
            std::thread::sleep(LOOK);
        }
    }
    /// Whether the page in sight is the one that is meant.
    fn shows(&mut self, ward: &Ward, terms: &Terms, is: impl Fn(&str) -> bool) -> Done<bool> {
        let root = self.root(ward, terms)?;
        self.wake(ward, &root, terms)?;
        let mut pages = self.addresses(&root, false).unwrap_or_default();
        if pages.is_empty() && ward.exe == "vivaldi" {
            // The page of a new tab comes once its window was read.
            self.read(ward, &root)?;
            pages = self.addresses(&root, false).unwrap_or_default()
        }
        Ok(pages.iter().any(|page| is(page)))
    }
    /// The first link of the page that leads to a result and has a name, in
    /// the order of the page. What was paid for leads to a counter first, and
    /// so it is none.
    fn result(
        &self,
        root: &IUIAutomationElement,
        address: &str,
        mark: &str,
    ) -> windows::core::Result<Option<(IUIAutomationElement, String)>> {
        unsafe {
            let ask = self.uia.CreateCacheRequest()?;
            for property in [UIA_NamePropertyId, UIA_ValueValuePropertyId] {
                ask.AddProperty(property)?
            }
            let links = self.is(
                UIA_ControlTypePropertyId,
                UIA_HyperlinkControlTypeId.0.into(),
            )?;
            let links = match root.FindAllBuildCache(TreeScope_Descendants, &links, &ask) {
                Ok(links) => links,
                // Nothing found is no array at all.
                Err(e) if e.code().is_ok() => return Ok(None),
                Err(e) => return Err(e),
            };
            for i in 0..links.Length()? {
                let link = links.GetElement(i)?;
                let to = list::address(&link);
                if !is_result(&to, address, mark) {
                    continue;
                }
                let name = list::tidy(&link.CachedName().unwrap_or_default().to_string());
                // The picture of a result is a link too, and is called
                // nothing, or by its length.
                let name = without_length(&name);
                if name.chars().any(char::is_alphabetic) && !self.is_paid(&link) {
                    return Ok(Some((link, name.to_owned())));
                }
            }
            Ok(None)
        }
    }
    /// Whether a link stands in an advertisement, by what the page calls the
    /// parts around it. Some lead to a film as the results do, and are called
    /// "Watch". A page that changes these names shows one again: that is a
    /// film nobody asked for, and nothing worse.
    fn is_paid(&self, link: &IUIAutomationElement) -> bool {
        const UP: usize = 12;
        unsafe {
            let Ok(walker) = self.uia.RawViewWalker() else {
                return false;
            };
            let mut at = link.clone();
            for _ in 0..UP {
                let Ok(up) = walker.GetParentElement(&at) else {
                    return false;
                };
                at = up;
                let class = at.CurrentClassName().unwrap_or_default().to_string();
                if ["ad-slot", "-ad-layout", "AdHolder", "promoted"]
                    .iter()
                    .any(|ad| class.contains(ad))
                {
                    return true;
                }
            }
        }
        false
    }
}
/// The name of a film without its length, which the page puts behind it: "10
/// minutes, 35 seconds", in the words of any language. Of one that is called
/// by its length alone nothing is left.
fn without_length(name: &str) -> &str {
    let number = |w: &str| w.chars().all(|c| c.is_ascii_digit() || c == ':');
    let words: Vec<(usize, &str)> = name
        .split(' ')
        .map(|w| (w.as_ptr() as usize - name.as_ptr() as usize, w))
        .collect();
    let mut from = words.len();
    // A number and its unit, and more of them before a comma.
    while let Some([(_, n), (_, unit)]) = words[..from].last_chunk::<2>() {
        let goes_on = from == words.len() || unit.ends_with(',');
        if !goes_on || !number(n) || !unit.starts_with(char::is_alphabetic) {
            break;
        }
        from -= 2
    }
    let whole = from == 0 || words.iter().all(|(_, w)| number(w));
    let several = words.len() - from > 2;
    match (whole, several) {
        (true, _) => "",
        (_, true) => name[..words[from].0].trim_end(),
        _ => name,
    }
}

/// The host without its "www", and the path without an end.
fn place<'a>(address: &Address<'a>) -> (String, &'a str) {
    let host = address.host.strip_prefix("www.").unwrap_or(&address.host);
    let path = address.rest.split(['?', '#']).next().unwrap_or_default();
    (host.to_owned(), path.trim_end_matches('/'))
}
/// Whether a page is the one of this search: the same place, and the words
/// that were looked for. The site may have added what it likes.
fn same_search(page: &str, search: &str) -> bool {
    let (Some(page), Some(search)) = (leads::parts(page.trim()), leads::parts(search)) else {
        return false;
    };
    let query = |a: &Address| {
        let query = a.rest.split_once('?').map_or("", |q| q.1);
        let query = query.split('#').next().unwrap_or_default();
        let pairs = query.split('&').filter_map(|p| p.split_once('='));
        pairs
            .map(|(k, v)| (k.to_owned(), plain(v)))
            .collect::<Vec<_>>()
    };
    let there = query(&page);
    leads::web(&page.kind)
        && place(&page) == place(&search)
        && query(&search).iter().all(|pair| there.contains(pair))
}
/// Whether a link of the page of a search, or a page, is one of its results.
fn is_result(to: &str, search: &str, mark: &str) -> bool {
    let (Some(to), Some(search)) = (leads::parts(to.trim()), leads::parts(search)) else {
        return false;
    };
    let path = to.rest.split(['?', '#']).next().unwrap_or_default();
    leads::web(&to.kind)
        && place(&to).0 == place(&search).0
        && (to.rest.starts_with(mark) || path.contains(mark))
}
/// The words of an address as somebody writes them.
fn plain(words: &str) -> String {
    let mut bytes = Vec::with_capacity(words.len());
    let mut rest = words.as_bytes();
    while let [b, after @ ..] = rest {
        let two = after.get(..2).and_then(|two| std::str::from_utf8(two).ok());
        let sign = two.and_then(|two| u8::from_str_radix(two, 16).ok());
        rest = after;
        bytes.push(match (b, sign) {
            (b'+', _) => b' ',
            (b'%', Some(sign)) => {
                rest = &after[2..];
                sign
            }
            _ => *b,
        })
    }
    let words = String::from_utf8_lossy(&bytes).to_lowercase();
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage;

    const SEARCH: &str = "https://www.youtube.com/results?search_query=cats%20%26%20dogs";

    #[test]
    fn a_page_is_the_one_of_the_search_that_was_opened() {
        for page in [
            SEARCH,
            "https://www.youtube.com/results?search_query=cats+%26+dogs",
            "https://youtube.com/results/?search_query=Cats%20%26%20dogs&sp=x#top",
        ] {
            assert!(same_search(page, SEARCH), "{page}");
        }
        for page in [
            // A tab that was open before.
            "https://www.youtube.com/watch?v=abc",
            "https://www.youtube.com/",
            "https://www.youtube.com/results?search_query=cats",
            "https://www.youtube.com/results?other=cats%20%26%20dogs",
            "https://www.youtube.com.evil.example/results?search_query=cats+%26+dogs",
            "https://evil.example/results?search_query=cats+%26+dogs",
            "file:///C:/results?search_query=cats+%26+dogs",
            "",
        ] {
            assert!(!same_search(page, SEARCH), "{page}");
        }
    }
    #[test]
    fn only_a_link_of_that_site_is_a_result() {
        let is = |to: &str| is_result(to, SEARCH, "/watch?v=");
        assert!(is("https://www.youtube.com/watch?v=abc&pp=x"));
        for to in [
            "https://www.youtube.com/shorts/abc",
            "https://www.youtube.com/@somebody",
            "https://www.googleadservices.com/pagead/aclk?u=/watch?v=abc",
            "https://evil.example/watch?v=abc",
            "javascript:play('/watch?v=abc')",
            "https://www.youtube.com/redirect?q=/watch?v=abc",
        ] {
            assert!(!is(to), "{to}");
        }
        let shop = "https://www.amazon.com/s?k=lamp";
        let is = |to: &str| is_result(to, shop, "/dp/");
        assert!(is(
            "https://www.amazon.com/Some-Lamp/dp/B0123/ref=sr_1_1?k=lamp"
        ));
        assert!(!is(
            "https://www.amazon.com/sspa/click?url=%2FLamp%2Fdp%2FB0"
        ));
        assert!(!is("https://www.amazon.com/sspa/click?url=/Lamp/dp/B0"));
    }
    #[test]
    fn the_length_of_a_film_is_not_its_name() {
        for (name, is) in [
            ("10:34", ""),
            ("12 minutes, 4 seconds", ""),
            ("45 seconds", ""),
            (
                "Big Buck Bunny 4K 1 hour, 2 minutes, 3 seconds",
                "Big Buck Bunny 4K",
            ),
            ("Top 10 Cars 5 Minuten, 3 Sekunden", "Top 10 Cars"),
            ("Big Buck Bunny", "Big Buck Bunny"),
            // It may be a part of the name as well.
            ("Top 10 Cars", "Top 10 Cars"),
            ("12 Angry Men", "12 Angry Men"),
        ] {
            assert_eq!(without_length(name), is, "{name}");
        }
    }
    /// The places are those of a tab that was closed by this once: its name is
    /// longer than itself.
    #[test]
    fn a_click_on_a_tab_stays_off_its_cross() {
        let rect = |left, right| RECT {
            left,
            top: 22,
            right,
            bottom: 39,
        };
        let tab = |left, right| RECT {
            top: 16,
            bottom: 46,
            ..rect(left, right)
        };
        let at = |tab, words| on_the_words(tab, words).map(|p| (p.x, p.y));
        assert_eq!(at(tab(387, 568), rect(415, 816)), Some((423, 30)));
        assert_eq!(at(tab(207, 388), rect(235, 325)), Some((243, 30)));
        // The cross is at the other end, before the name.
        assert_eq!(at(tab(387, 568), rect(440, 816)), Some((448, 30)));
        // So many tabs that the cross is all there is room for.
        assert_eq!(at(tab(387, 440), rect(415, 816)), None);
        assert_eq!(at(tab(387, 568), rect(600, 816)), None);
        assert_eq!(at(tab(387, 568), rect(415, 415)), None);
    }
    #[test]
    fn an_unarmed_program_tells_a_browser_nothing() {
        let app = App { window: 1, pid: 1 };
        assert_eq!(
            steer(app, Steer::CloseTab, &Terms::free()),
            Err(Why::Unarmed)
        );
        assert_eq!(
            first(app, SEARCH, "/watch?v=", &Terms::free()),
            Err(Why::Unarmed)
        );
    }

    /// A browser that is installed here, with an empty profile and without
    /// sound, on the desktop of the test. SABLE_BROWSER is its file.
    struct Browser {
        file: String,
        profile: std::path::PathBuf,
    }
    impl Browser {
        fn here() -> Self {
            let file = std::env::var("SABLE_BROWSER").expect("SABLE_BROWSER is not set");
            let name = format!("sable-browser-{}", std::process::id());
            let profile = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&profile).unwrap();
            Self { file, profile }
        }
        // It ends with the desktop it is on.
        #[allow(clippy::zombie_processes)]
        fn open(&self, address: &str) {
            assert!(stage::here());
            std::process::Command::new(&self.file)
                .arg(format!("--user-data-dir={}", self.profile.display()))
                .args(["--no-first-run", "--no-default-browser-check"])
                .args(["--mute-audio", "--disable-sync", address])
                .spawn()
                .unwrap();
        }
        fn window(&self, title: &str) -> App {
            let end = Instant::now() + Duration::from_secs(40);
            while Instant::now() < end {
                let mut all: Vec<isize> = Vec::new();
                unsafe extern "system" fn each(h: HWND, l: LPARAM) -> windows::core::BOOL {
                    (*(l.0 as *mut Vec<isize>)).push(h.0 as isize);
                    true.into()
                }
                let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut all as isize)) };
                for window in all {
                    let h = HWND(window as _);
                    let shown = unsafe { IsWindowVisible(h) }.as_bool();
                    if shown && super::super::title(h).contains(title) {
                        let mut pid = 0;
                        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
                        return App { window, pid };
                    }
                }
                std::thread::sleep(LOOK);
            }
            panic!("no window called {title}")
        }
    }
    /// Until its title has this in it.
    fn soon(app: App, title: &str) -> bool {
        let end = Instant::now() + Duration::from_secs(5);
        while !called(app).contains(title) {
            if Instant::now() > end {
                println!("it is still called {}", called(app));
                return false;
            }
            std::thread::sleep(LOOK);
        }
        true
    }
    #[test]
    #[ignore = "a real browser: set SABLE_BROWSER"]
    fn the_tabs_of_a_browser_are_worked_behind_its_back() {
        stage::run(
            "hands::browser::tests::the_tabs_of_a_browser_are_worked_behind_its_back",
            || {
                let browser = Browser::here();
                // A page may have tabs too, and links to where it is.
                for name in ["Alpha", "Beta", "Gamma"] {
                    let page = format!(
                        "<!doctype html><title>{name} page</title><h1>{name}</h1>\
                         <div role=tablist><button role=tab>Beta inside</button></div>\
                         <a href=\"Beta.html\">to beta</a>"
                    );
                    std::fs::write(browser.profile.join(format!("{name}.html")), page).unwrap();
                }
                let file = |name: &str| {
                    let page = browser.profile.join(format!("{name}.html"));
                    page.to_string_lossy().into_owned()
                };
                browser.open(&file("Alpha"));
                let app = browser.window("Alpha page");
                for name in ["Beta", "Gamma"] {
                    browser.open(&file(name));
                    assert!(soon(app, &format!("{name} page")), "{name}");
                }
                let terms = Terms::free();
                let to = |to: To| {
                    let start = Instant::now();
                    let came = tab(app, &to, &terms);
                    println!("{to:?}: {came:?}, {} ms", start.elapsed().as_millis());
                    came
                };
                let named = |name: &str| To::Named(name.to_owned());
                assert!(matches!(to(named("the nothing")), Ok(Tab::Missing)));
                assert!(matches!(to(named("page")), Ok(Tab::Several(all)) if all.len() == 3));
                assert!(matches!(to(named("alpha")), Ok(Tab::Chosen(_))));
                assert!(soon(app, "Alpha page"));
                assert!(matches!(to(named("Alpha page")), Ok(Tab::Already(_))));
                assert!(matches!(to(To::Next), Ok(Tab::Chosen(_))));
                assert!(soon(app, "Beta page"));
                assert!(matches!(to(To::Previous), Ok(Tab::Chosen(_))));
                assert!(soon(app, "Alpha page"));
                assert!(matches!(to(To::Previous), Ok(Tab::Chosen(_))));
                assert!(soon(app, "Gamma page"));

                assert_eq!(steer(app, Steer::Back, &terms), Ok(false));
                let view = look(app, Some("to beta"), &terms).unwrap();
                let link = view.items.iter().find(|i| i.kind == Kind::Link).unwrap();
                println!("the link leads to {:?}", link.leads);
                for field in look(app, None, &terms).unwrap().items {
                    if field.kind == Kind::Field {
                        println!("field {:?}", field.name)
                    }
                }
                assert_eq!(steer(app, Steer::Reload, &terms), Ok(true));
                assert_eq!(steer(app, Steer::NewTab, &terms), Ok(true));
                let end = Instant::now() + Duration::from_secs(5);
                while called(app).contains("Gamma page") && Instant::now() < end {
                    std::thread::sleep(LOOK)
                }
                assert!(!called(app).contains("Gamma page"), "{}", called(app));
                assert_eq!(steer(app, Steer::CloseTab, &terms), Ok(true));
                assert!(soon(app, "Gamma page"));
                assert_eq!(steer(app, Steer::CloseTab, &terms), Ok(true));
                assert!(soon(app, "Beta page"));
            },
        );
    }
    /// With the network, and with words that say nothing about anybody.
    #[test]
    #[ignore = "a real browser and the network: set SABLE_BROWSER"]
    fn the_first_film_of_a_search_is_opened() {
        stage::run(
            "hands::browser::tests::the_first_film_of_a_search_is_opened",
            || {
                let browser = Browser::here();
                let search = "https://www.youtube.com/results?search_query=big%20buck%20bunny";
                browser.open("https://example.com/");
                let app = browser.window("Example Domain");
                let start = Instant::now();
                browser.open(search);
                let terms = Terms::free();
                let came = first(app, search, "/watch?v=", &terms);
                println!("{:?} after {} ms", came, start.elapsed().as_millis());
                let Ok(First::Opened { name, seen: true }) = came else {
                    panic!("{came:?}, and it shows {}", called(app));
                };
                // No advertisement: those are called by what is to be done.
                assert!(name.to_lowercase().contains("bunny"), "{name}");
                assert!(soon(app, "Bunny") || soon(app, "bunny"));
                assert_eq!(steer(app, Steer::Back, &terms), Ok(true));
                assert!(soon(app, "big buck bunny"));
                assert_eq!(steer(app, Steer::Forward, &terms), Ok(true));
                // A tab that plays something looks another way.
                browser.open("https://example.com/");
                assert!(soon(app, "Example Domain"));
                let to = To::Named("bunny".into());
                let back = tab(app, &to, &terms);
                println!("{back:?}");
                assert!(soon(app, "Bunny"));
                assert!(matches!(back, Ok(Tab::Chosen(_))));
            },
        );
    }
    /// The same on other sites: SABLE_SEARCHES has the address of a search
    /// and the mark of its results in every line. Without a mark the page is
    /// only opened, to see what it is called. Says what came of each.
    #[test]
    #[ignore = "a real browser and the network: set SABLE_BROWSER and SABLE_SEARCHES"]
    fn the_first_result_of_other_sites_is_opened() {
        stage::run(
            "hands::browser::tests::the_first_result_of_other_sites_is_opened",
            || {
                let searches = std::env::var("SABLE_SEARCHES").unwrap();
                let browser = Browser::here();
                browser.open("https://example.com/");
                let app = browser.window("Example Domain");
                for line in searches.lines() {
                    let (search, mark) = line.split_once(' ').unwrap_or((line, ""));
                    let start = Instant::now();
                    browser.open(&search.replace('_', " "));
                    let came = match mark {
                        "" => {
                            std::thread::sleep(Duration::from_secs(4));
                            None
                        }
                        mark => Some(first(app, search, mark, &Terms::free())),
                    };
                    println!(
                        "{search}: {came:?} after {} ms",
                        start.elapsed().as_millis()
                    );
                    println!("    it shows {}", called(app));
                }
            },
        );
    }
}
