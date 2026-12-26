//! Reading a window: its usable controls in one request, the one that was
//! asked for, and the numbered list.
// UI Automation's own names for its kinds and states.
#![allow(non_upper_case_globals)]
use super::{
    leads::leads,
    shows::{shows, Looks, Shows},
    words, *,
};
use std::time::Instant;
use windows::{
    core::{Result as Told, BSTR},
    Win32::System::Variant::VARIANT,
};

/// The most a list holds, and with a word to look for.
const MOST: usize = 80;
const MOST_FOUND: usize = 120;
/// Between so many the person can still choose.
const TWINS: usize = 8;
/// Letters of a name that leave this file.
const NAME: usize = 60;
/// A list is as good as the window behind it, and windows move on.
pub const FRESH: Duration = Duration::from_secs(30);
/// How long the page of a sleeping Chromium window may take to answer.
const WAKE: Duration = Duration::from_millis(1200);

/// What a control lets others do with it.
#[derive(Clone, Copy, Default)]
pub struct Offers {
    pub invoke: bool,
    pub toggle: bool,
    pub select: bool,
    pub expand: bool,
    pub value: bool,
    pub range: bool,
    pub scroll: bool,
    pub text: bool,
    /// The older interface has something to do for a plain use of it.
    pub legacy: bool,
    pub read_only: bool,
    /// Setting its text does not reach the app: a document inside a page.
    pub keys: bool,
    /// A picker that gives a few words to choose from and takes no others.
    pub fixed: bool,
}
/// One control as it was read.
#[derive(Clone)]
pub struct Seen {
    pub el: IUIAutomationElement,
    pub kind: Kind,
    /// The whole name, tidied but not cut.
    pub name: String,
    pub id: String,
    pub class: String,
    pub state: State,
    pub offers: Offers,
    pub enabled: bool,
    pub password: bool,
    /// Windows answers for it, not the app.
    pub classic: bool,
    /// It is part of a page.
    pub web: bool,
    /// Where it leads, once somebody has asked for that.
    pub leads: Option<Leads>,
    place: RECT,
}
impl Seen {
    pub fn short(&self) -> String {
        cut(&self.name)
    }
    /// A link of a page. One of a program says nowhere where it leads.
    pub fn is_link(&self) -> bool {
        self.web && self.kind == Kind::Link
    }
    /// `closely`: the control is asked for what a list has no time for. Until
    /// then what may be a vote is one.
    pub fn about(&self, work: &Work, closely: Option<&IUIAutomation>) -> words::About<'_> {
        words::About {
            kind: self.kind,
            name: &self.name,
            id: &self.id,
            class: &self.class,
            // What is chosen from a list is no work of the person's that is
            // gone when something else is chosen.
            full: self.state == State::Full && !self.offers.fixed,
            shows: self.shows(work, closely),
            filled: false,
            strays: self.leads.as_ref().is_some_and(|l| !l.stays),
        }
    }
    fn shows(&self, work: &Work, closely: Option<&IUIAutomation>) -> Shows {
        let mut looks = Looks {
            kind: self.kind,
            offers: self.offers,
            web: self.web,
            pressed: self.web,
            // Weighed with the name: `strays`.
            address: None,
            page: None,
            other: false,
            // What Windows calls a row in its folders, and in every dialog
            // that opens or saves a file.
            file: self.class == "UIItem",
        };
        let asked = closely.filter(|_| self.web && !matches!(work, Work::Write(_) | Work::Reveal));
        if let Some(uia) = asked {
            looks.pressed = self.kind == Kind::Switch && !switches(&self.el);
            looks.other = self.kind == Kind::Choice && another_is_chosen(uia, &self.el);
        }
        shows(&looks, work)
    }
    /// What tells one state of a page from the next. A slider that runs
    /// along with a song says nothing about what was pressed.
    pub fn trace(&self) -> (Kind, String, State) {
        let state = match &self.state {
            State::At(_) => State::None,
            state => state.clone(),
        };
        (self.kind, self.name.clone(), state)
    }
}
/// The last list and what belongs to it.
pub struct Held {
    pub id: u32,
    pub at: Instant,
    pub app: App,
    pub items: Vec<Seen>,
    /// All usable controls of the window, when it was read whole.
    pub page: Option<Vec<(Kind, String, State)>>,
    /// When that was.
    pub read: Instant,
    /// What was asked for, when a control was looked for by name.
    pub wish: Option<(ways::Place, u64)>,
}
static VIEWS: AtomicU32 = AtomicU32::new(0);

/// What is fetched with every control, in the same request.
pub fn request(uia: &IUIAutomation) -> Told<IUIAutomationCacheRequest> {
    unsafe {
        let ask = uia.CreateCacheRequest()?;
        for property in [
            UIA_NamePropertyId,
            UIA_HelpTextPropertyId,
            UIA_AutomationIdPropertyId,
            UIA_ClassNamePropertyId,
            UIA_FrameworkIdPropertyId,
            UIA_AriaPropertiesPropertyId,
            UIA_ControlTypePropertyId,
            UIA_BoundingRectanglePropertyId,
            UIA_IsEnabledPropertyId,
            UIA_IsPasswordPropertyId,
            UIA_IsInvokePatternAvailablePropertyId,
            UIA_IsTogglePatternAvailablePropertyId,
            UIA_IsSelectionItemPatternAvailablePropertyId,
            UIA_IsExpandCollapsePatternAvailablePropertyId,
            UIA_IsValuePatternAvailablePropertyId,
            UIA_IsRangeValuePatternAvailablePropertyId,
            UIA_IsScrollItemPatternAvailablePropertyId,
            UIA_IsTextPatternAvailablePropertyId,
            UIA_ToggleToggleStatePropertyId,
            UIA_SelectionItemIsSelectedPropertyId,
            UIA_ExpandCollapseExpandCollapseStatePropertyId,
            UIA_ValueIsReadOnlyPropertyId,
            UIA_RangeValueValuePropertyId,
            UIA_RangeValueMaximumPropertyId,
            UIA_RangeValueIsReadOnlyPropertyId,
            UIA_LegacyIAccessibleDefaultActionPropertyId,
        ] {
            ask.AddProperty(property)?;
        }
        Ok(ask)
    }
}
/// A name on one line, without marks that turn or hide text, and with no
/// quotes of its own.
pub fn tidy(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        let hidden =
            matches!(c as u32, 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2069 | 0xFEFF);
        if c.is_control() || c.is_whitespace() || matches!(c as u32, 0x2028 | 0x2029) {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
        } else if !hidden {
            out.push(if c == '"' { '\'' } else { c });
        }
    }
    out.truncate(out.trim_end().len());
    out
}
pub(super) fn cut(name: &str) -> String {
    if name.chars().count() <= NAME {
        return name.to_owned();
    }
    name.chars().take(NAME - 1).chain(['…']).collect()
}
/// The places of bars and sliders. The buttons in them turn a page or move a
/// thumb, and the ones in the title bar Windows draws have acts of their
/// own. A window lists what holds something before what it holds.
#[derive(Default)]
struct Bars(Vec<RECT>);
impl Bars {
    fn part(&mut self, el: &IUIAutomationElement) -> bool {
        unsafe {
            let (Ok(control), Ok(place)) = (el.CachedControlType(), el.CachedBoundingRectangle())
            else {
                return false;
            };
            let (x, y) = (
                (place.left + place.right) / 2,
                (place.top + place.bottom) / 2,
            );
            let inside = |r: &RECT| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
            let small = matches!(
                control,
                UIA_ButtonControlTypeId | UIA_ThumbControlTypeId | UIA_MenuItemControlTypeId
            );
            if small && self.0.iter().any(inside) {
                return true;
            }
            // What Windows draws itself says no framework.
            let windows = || el.CachedFrameworkId().is_ok_and(|f| f.is_empty());
            let holds = match control {
                UIA_ScrollBarControlTypeId
                | UIA_SliderControlTypeId
                | UIA_ComboBoxControlTypeId => true,
                UIA_TitleBarControlTypeId => windows(),
                UIA_MenuBarControlTypeId => el
                    .CachedAutomationId()
                    .is_ok_and(|id| id == "SystemMenuBar"),
                _ => false,
            };
            if holds && place.right > place.left {
                self.0.push(place);
            }
            false
        }
    }
}
fn kind(control: UIA_CONTROLTYPE_ID, offers: Offers) -> Option<Kind> {
    let any = offers.invoke || offers.toggle || offers.select || offers.expand;
    Some(match control {
        UIA_EditControlTypeId => Kind::Field,
        // A page and a text to read are documents too.
        UIA_DocumentControlTypeId if offers.text && !offers.read_only => Kind::Field,
        UIA_CheckBoxControlTypeId => Kind::Switch,
        UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId if offers.toggle => Kind::Switch,
        UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId => Kind::Button,
        UIA_RadioButtonControlTypeId => Kind::Choice,
        UIA_HyperlinkControlTypeId => Kind::Link,
        UIA_ComboBoxControlTypeId => Kind::Picker,
        UIA_SliderControlTypeId | UIA_SpinnerControlTypeId => Kind::Slider,
        UIA_TabItemControlTypeId => Kind::Tab,
        UIA_MenuItemControlTypeId => Kind::Entry,
        UIA_ListItemControlTypeId | UIA_DataItemControlTypeId | UIA_TreeItemControlTypeId => {
            Kind::Item
        }
        // A document inside a page that says no more of itself.
        UIA_GroupControlTypeId if offers.keys && !offers.read_only => Kind::Field,
        UIA_DocumentControlTypeId
        | UIA_ScrollBarControlTypeId
        | UIA_ThumbControlTypeId
        | UIA_TitleBarControlTypeId
        | UIA_WindowControlTypeId
        | UIA_ListControlTypeId
        | UIA_TextControlTypeId => return None,
        _ if any => Kind::Part,
        _ => return None,
    })
}
pub fn yes(el: &IUIAutomationElement, property: UIA_PROPERTY_ID) -> bool {
    unsafe { el.GetCachedPropertyValue(property) }
        .ok()
        .and_then(|v| bool::try_from(&v).ok())
        .unwrap_or(false)
}
fn number(el: &IUIAutomationElement, property: UIA_PROPERTY_ID) -> Option<f64> {
    let value = unsafe { el.GetCachedPropertyValue(property) }.ok()?;
    f64::try_from(&value).ok()
}
pub fn whole(el: &IUIAutomationElement, property: UIA_PROPERTY_ID) -> Option<i32> {
    let value = unsafe { el.GetCachedPropertyValue(property) }.ok()?;
    i32::try_from(&value).ok()
}
/// A control from what came with it. `None` for what nobody can use, and for
/// what died on the way.
pub fn seen(el: IUIAutomationElement) -> Option<Seen> {
    unsafe {
        let control = el.CachedControlType().ok()?;
        let id = el.CachedAutomationId().unwrap_or_default().to_string();
        let framework = el.CachedFrameworkId().unwrap_or_default().to_string();
        let aria = el.CachedAriaProperties().unwrap_or_default().to_string();
        let web = matches!(framework.as_str(), "Chrome" | "Gecko");
        let mut offers = Offers {
            invoke: yes(&el, UIA_IsInvokePatternAvailablePropertyId),
            toggle: yes(&el, UIA_IsTogglePatternAvailablePropertyId),
            select: yes(&el, UIA_IsSelectionItemPatternAvailablePropertyId),
            expand: yes(&el, UIA_IsExpandCollapsePatternAvailablePropertyId),
            value: yes(&el, UIA_IsValuePatternAvailablePropertyId),
            range: yes(&el, UIA_IsRangeValuePatternAvailablePropertyId),
            scroll: yes(&el, UIA_IsScrollItemPatternAvailablePropertyId),
            text: yes(&el, UIA_IsTextPatternAvailablePropertyId),
            legacy: el
                .GetCachedPropertyValue(UIA_LegacyIAccessibleDefaultActionPropertyId)
                .is_ok_and(|v| BSTR::try_from(&v).is_ok_and(|s| !s.is_empty())),
            read_only: false,
            keys: false,
            fixed: false,
        };
        // A page writes "readonly=true" on what is only read. Elsewhere the
        // pattern says it.
        offers.read_only = if web {
            aria.contains("readonly=true")
        } else {
            offers.value && yes(&el, UIA_ValueIsReadOnlyPropertyId)
        };
        // A page's box of several lines may be a small document. Setting its
        // text changes what is seen, and the app hears nothing of it.
        let lines = web && aria.contains("multiline=true");
        offers.keys = offers.text && (lines || !offers.value);
        let kind = kind(control, offers)?;
        // Only a page is known to say with this what can be typed into.
        // Elsewhere a picker counts as a field.
        offers.fixed = kind == Kind::Picker && web && !offers.text;
        let name = tidy(&el.CachedName().unwrap_or_default().to_string());
        let name = if words::named(&name) {
            name
        } else {
            // A picture with a tip under it has a name people know.
            let tip = tidy(&el.CachedHelpText().unwrap_or_default().to_string());
            if words::named(&tip) {
                tip
            } else {
                name
            }
        };
        let state = if offers.toggle {
            match whole(&el, UIA_ToggleToggleStatePropertyId).map(ToggleState) {
                Some(ToggleState_On) => State::On,
                Some(ToggleState_Off) => State::Off,
                _ => State::Mixed,
            }
        } else if offers.range {
            level(
                number(&el, UIA_RangeValueValuePropertyId),
                number(&el, UIA_RangeValueMaximumPropertyId),
            )
        } else if offers.select && yes(&el, UIA_SelectionItemIsSelectedPropertyId) {
            State::Chosen
        } else if offers.expand {
            expanded(whole(&el, UIA_ExpandCollapseExpandCollapseStatePropertyId))
        } else {
            State::None
        };
        Some(Seen {
            kind,
            name,
            id,
            class: el.CachedClassName().unwrap_or_default().to_string(),
            state,
            offers,
            enabled: el.CachedIsEnabled().is_ok_and(|b| b.as_bool()),
            // Unknown counts as one.
            password: !el.CachedIsPassword().is_ok_and(|b| !b.as_bool()),
            classic: super::classic::is(&framework),
            web,
            leads: None,
            place: el.CachedBoundingRectangle().unwrap_or_default(),
            el,
        })
    }
}
pub fn level(value: Option<f64>, most: Option<f64>) -> State {
    match (value, most) {
        (Some(v), Some(m)) => State::At(format!("{} of {}", plain(v), plain(m))),
        _ => State::None,
    }
}
/// Without a tail of zeros.
fn plain(n: f64) -> f64 {
    (n * 100.).round() / 100.
}
pub fn expanded(state: Option<i32>) -> State {
    match state.map(ExpandCollapseState) {
        Some(ExpandCollapseState_Expanded | ExpandCollapseState_PartiallyExpanded) => State::Open,
        Some(ExpandCollapseState_Collapsed) => State::Closed,
        _ => State::None,
    }
}
/// Windows' own number for a control. Nothing where it has none.
pub fn identity(el: &IUIAutomationElement) -> Vec<i32> {
    use windows::Win32::System::Ole::{
        SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound,
    };
    let mut out = vec![];
    // The array is ours, and holds whole numbers of 32 bits.
    unsafe {
        let Ok(array) = el.GetRuntimeId() else {
            return out;
        };
        if let (Ok(first), Ok(last)) = (SafeArrayGetLBound(array, 1), SafeArrayGetUBound(array, 1))
        {
            for i in first..=last {
                let mut n = 0i32;
                if SafeArrayGetElement(array, &i, (&raw mut n).cast()).is_ok() {
                    out.push(n)
                }
            }
        }
        let _ = SafeArrayDestroy(array);
    }
    out
}
/// What is in a field. Only ever compared, and handed back for the way back.
pub fn text(el: &IUIAutomationElement) -> Option<String> {
    unsafe {
        if let Ok(v) = el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
            return v.CurrentValue().ok().map(|s| s.to_string());
        }
        let text = el
            .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            .and_then(|t| t.DocumentRange()?.GetText(8000))
            .ok()?
            .to_string();
        // An empty document of a page gives its own name as its text.
        let name = el.CurrentName().unwrap_or_default().to_string();
        Some(if typing::harmless(&text) == typing::harmless(&name) {
            String::new()
        } else {
            text
        })
    }
}
/// Where a link of a page leads, or where a page is. Chromium gives it as its
/// value, and Firefox to the older interface. One without an end, as a picture
/// that is its own address, is only its beginning.
pub(super) fn address(el: &IUIAutomationElement) -> String {
    const LONG: usize = 2000;
    [
        UIA_ValueValuePropertyId,
        UIA_LegacyIAccessibleValuePropertyId,
    ]
    .into_iter()
    .filter_map(|p| unsafe { el.GetCurrentPropertyValue(p) }.ok())
    .filter_map(|v| BSTR::try_from(&v).ok())
    .map(|text| text.to_string().chars().take(LONG).collect::<String>())
    .find(|text| !text.is_empty())
    .unwrap_or_default()
}
/// Whether this is the page that Vivaldi draws its own window with. All its
/// tabs and buttons are in it, and the page that is shown.
pub(super) fn draws_a_browser(address: &str) -> bool {
    address.starts_with("chrome-extension://mpognobbkildjkofajifpdfhcoklimli/")
}
/// Whether one of the pages that a browser shows is one that nobody reads, by
/// its address: "Settings" is what Firefox calls the one with the passwords.
/// `None` where it shows no page yet, or none that says where it is.
pub fn sealed_inside(uia: &IUIAutomation, root: &IUIAutomationElement) -> Told<Option<bool>> {
    let mut all = addresses(uia, root, false)?;
    all.retain(|a| !a.trim().is_empty());
    Ok((!all.is_empty()).then(|| all.iter().any(|a| sealed::page(a))))
}
/// See [`Hands::addresses`].
fn addresses(uia: &IUIAutomation, root: &IUIAutomationElement, hidden: bool) -> Told<Vec<String>> {
    const PAGES: usize = 16;
    let is = |property, value: VARIANT| unsafe { uia.CreatePropertyCondition(property, &value) };
    let mut all = vec![];
    unsafe {
        let mut page = is(
            UIA_ControlTypePropertyId,
            UIA_DocumentControlTypeId.0.into(),
        )?;
        // The other tabs of a window are out of sight. In a window nobody
        // sees all of them are.
        if !hidden {
            let here = is(UIA_IsOffscreenPropertyId, false.into())?;
            page = uia.CreateAndCondition(&page, &here)?;
        }
        let walker = uia.CreateTreeWalker(&page)?;
        let mut at = walker.GetFirstChildElement(root);
        // Those of Vivaldi that are still to be looked into.
        let (mut around, mut vivaldi) = (vec![], false);
        for _ in 0..PAGES {
            let el = match at {
                Ok(el) => el,
                // No more of them is no error.
                Err(e) if e.code().is_ok() => match around.pop() {
                    Some(around) => {
                        at = walker.GetFirstChildElement(&around);
                        continue;
                    }
                    None => break,
                },
                Err(e) => return Err(e),
            };
            at = walker.GetNextSiblingElement(&el);
            let address = el
                .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                .and_then(|v| v.CurrentValue());
            let address = address.map(|a| a.to_string()).ok();
            let draws = address.as_deref().is_some_and(draws_a_browser);
            vivaldi |= draws;
            match address {
                _ if draws => around.push(el),
                Some(address) if !vivaldi || !address.is_empty() => all.push(address),
                _ if vivaldi => around.push(el),
                _ => {}
            }
        }
    }
    Ok(all)
}
/// Whether a control of a page that is on or off is a switch, by what the page
/// calls it. The other kind is a button that stays pressed.
fn switches(el: &IUIAutomationElement) -> bool {
    if unsafe { el.CachedControlType() } == Ok(UIA_CheckBoxControlTypeId) {
        return true;
    }
    let role = unsafe { el.CurrentAriaRole() }.unwrap_or_default();
    matches!(
        role.to_string().as_str(),
        "checkbox" | "switch" | "menuitemcheckbox"
    )
}
/// Whether one is chosen in the group a choice belongs to: the nearest part of
/// the page that has more than one choice. The pattern for it is of no use,
/// Chromium names no chosen one there.
fn another_is_chosen(uia: &IUIAutomation, el: &IUIAutomationElement) -> bool {
    const UP: usize = 5;
    let chosen = || -> Told<bool> {
        unsafe {
            let choice = uia.CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &UIA_RadioButtonControlTypeId.0.into(),
            )?;
            let on =
                uia.CreatePropertyCondition(UIA_SelectionItemIsSelectedPropertyId, &true.into())?;
            let on = uia.CreateAndCondition(&choice, &on)?;
            let walker = uia.ControlViewWalker()?;
            let mut at = el.clone();
            for _ in 0..UP {
                at = walker.GetParentElement(&at)?;
                if at.FindAll(TreeScope_Descendants, &choice)?.Length()? > 1 {
                    return Ok(at.FindFirst(TreeScope_Descendants, &on).is_ok());
                }
            }
            Ok(false)
        }
    };
    chosen().unwrap_or(false)
}
/// Whether nothing is in a field that anybody could see.
pub fn blank(text: &str) -> bool {
    typing::harmless(text).is_empty()
}
/// Every control once. While a list box of the older kind hangs open, its
/// window is listed over and over. And what is there as a row and as the
/// button in it is the inner one, which is what is pressed.
fn once(all: &mut Vec<Seen>) {
    let mut known = std::collections::HashSet::new();
    all.retain(|s| {
        let r = s.place;
        r.right <= r.left
            || known.insert((s.kind, s.name.clone(), [r.left, r.top, r.right, r.bottom]))
    });
    let within = |inner: &RECT, outer: &RECT| {
        inner.right > inner.left
            && inner.left >= outer.left
            && inner.top >= outer.top
            && inner.right <= outer.right
            && inner.bottom <= outer.bottom
    };
    let mut i = 0;
    while i + 1 < all.len() {
        let (a, b) = (&all[i], &all[i + 1]);
        let outer = matches!(a.kind, Kind::Item | Kind::Part);
        if outer && a.name == b.name && within(&b.place, &a.place) {
            all.remove(i);
        } else {
            i += 1;
        }
    }
}

impl Hands {
    /// Reads, and once more with more time when it ran out in a window that
    /// is alive: a big window of WPF makes each control when it is asked for
    /// it, and is slow without hanging. Such a window gets the time at once
    /// from then on. Only for what changes nothing: nothing is worked twice.
    pub(super) fn patient<T>(&self, ward: &Ward, read: impl Fn() -> Told<T>) -> Done<T> {
        let wait = |ms| unsafe { self.limits.SetTransactionTimeout(ms) }.map_err(fault);
        let late = |told: &Told<T>| {
            told.as_ref()
                .is_err_and(|e| e.code().0 as u32 == UIA_E_TIMEOUT)
        };
        let known = self.slow.get() == Some(ward.app);
        if known {
            wait(SLOW)?;
        }
        let mut told = read();
        if !known && late(&told) && answers(ward.window()) {
            self.slow.set(Some(ward.app));
            wait(SLOW)?;
            told = read();
        }
        wait(REPLY)?;
        told.map_err(fault)
    }
    pub(super) fn root(&self, ward: &Ward, terms: &Terms) -> Done<IUIAutomationElement> {
        let (root, name) = self.patient(ward, || unsafe {
            let root = self.uia.ElementFromHandle(ward.window())?;
            // Some versions of Chrome say that a window is private only here,
            // and not in its title.
            let name = root.CurrentName()?.to_string();
            Ok((root, name))
        })?;
        if sealed(&ward.exe, &name, false, &terms.excluded)
            || self.browses(ward, &root) && sealed::sealed_page(&name)
        {
            return Err(Why::Sealed);
        }
        self.open_to_us(ward, &root)?;
        Ok(root)
    }
    /// Whether a window is a browser's, also of one nobody here has heard of:
    /// it is made of Chromium and has a field for addresses. Looked for once
    /// in a window.
    fn browses(&self, ward: &Ward, root: &IUIAutomationElement) -> bool {
        const KNOWN: usize = 16;
        if sealed::browser(&ward.exe) {
            return true;
        }
        if ward.class != "Chrome_WidgetWin_1" {
            return false;
        }
        let known = self
            .browsers
            .borrow()
            .iter()
            .find(|b| b.0 == ward.app)
            .copied();
        if let Some((_, is)) = known {
            return is;
        }
        let bar = self
            .is(
                UIA_ClassNamePropertyId,
                BSTR::from("OmniboxViewViews").into(),
            )
            .and_then(|bar| unsafe { root.FindFirst(TreeScope_Descendants, &bar) });
        let mut all = self.browsers.borrow_mut();
        if all.len() >= KNOWN {
            all.remove(0);
        }
        all.push((ward.app, bar.is_ok()));
        bar.is_ok()
    }
    /// What no title says: that the window is private, or in every language
    /// that the page in it is the one with the passwords or the cards.
    fn open_to_us(&self, ward: &Ward, root: &IUIAutomationElement) -> Done<()> {
        if !self.browses(ward, root) {
            return Ok(());
        }
        match self.private(ward, root) {
            Ok(Some(true)) => return Err(Why::Sealed),
            // It has drawn itself and could have said it. One that is
            // minimized gives no place for anything, so it has to be seen
            // first: it may have been in full screen before.
            Ok(None) if self.woken.contains(&ward.app) => {
                return Err(match ward.hidden {
                    true => Why::Asleep,
                    false => Why::Unclear,
                })
            }
            Err(Why::Hangs) => return Err(Why::Hangs),
            _ => {}
        }
        match self.patient(ward, || self.addresses(root, ward.hidden)) {
            Ok(all) if all.iter().any(|a| sealed::page(a)) => Err(Why::Sealed),
            Err(Why::Hangs) => Err(Why::Hangs),
            _ => Ok(()),
        }
    }
    /// What a browser says of that inside of its window.
    pub(super) fn private(&self, ward: &Ward, root: &IUIAutomationElement) -> Done<Option<bool>> {
        self.patient(ward, || sealed::inside(&self.uia, root, &ward.exe))
    }
    /// The addresses of the pages a window shows. A page inside a page is not
    /// asked: it is what it is because of the one around it, and there can be
    /// hundreds. The tools for developers beside a page are a page too.
    ///
    /// Vivaldi draws itself with a page, and what it shows stands deep in that,
    /// in some without an address. These are none of them.
    pub(super) fn addresses(&self, root: &IUIAutomationElement, hidden: bool) -> Told<Vec<String>> {
        addresses(&self.uia, root, hidden)
    }
    /// Where a link leads from the page it stands on. That is the one around
    /// all others: what a page takes in from elsewhere is not its site. Where
    /// it cannot be told the page is none, and every link leaves it.
    pub(super) fn leads(&self, link: &IUIAutomationElement) -> Option<Leads> {
        const DEEP: usize = 12;
        let page = || -> Told<Option<String>> {
            let page = self.is(
                UIA_ControlTypePropertyId,
                UIA_DocumentControlTypeId.0.into(),
            )?;
            let walker = unsafe { self.uia.CreateTreeWalker(&page) }?;
            let mut pages: Vec<String> = vec![];
            let mut at = link.clone();
            for _ in 0..DEEP {
                match unsafe { walker.GetParentElement(&at) } {
                    Ok(around) => {
                        let there = address(&around);
                        if draws_a_browser(&there) {
                            // Between Vivaldi and what it shows stand some
                            // without an address.
                            return Ok(pages.into_iter().rfind(|p| !p.is_empty()));
                        }
                        pages.push(there);
                        at = around
                    }
                    // No more of them is no error.
                    Err(e) if e.code().is_ok() => return Ok(pages.pop()),
                    Err(e) => return Err(e),
                }
            }
            Ok(None)
        };
        let page = page().ok().flatten();
        leads(&address(link), &page.unwrap_or_default())
    }
    pub(super) fn is(
        &self,
        property: UIA_PROPERTY_ID,
        value: VARIANT,
    ) -> Told<IUIAutomationCondition> {
        unsafe { self.uia.CreatePropertyCondition(property, &value) }
    }
    /// What is left out inside the app already, so that it never crosses
    /// over: what is off, out of sight, or a password.
    fn usable(&self, hidden: bool) -> Told<IUIAutomationCondition> {
        unsafe {
            let on = self.is(UIA_IsEnabledPropertyId, true.into())?;
            let open = self.is(UIA_IsPasswordPropertyId, false.into())?;
            let mut all = self.uia.CreateAndCondition(&on, &open)?;
            // Nothing of a window nobody sees counts as seen.
            if !hidden {
                let here = self.is(UIA_IsOffscreenPropertyId, false.into())?;
                all = self.uia.CreateAndCondition(&all, &here)?;
            }
            self.uia
                .CreateAndCondition(&self.uia.ControlViewCondition()?, &all)
        }
    }
    /// A Chromium page builds its tree when it is first asked for it, and
    /// until then a window has only its frame. A page nobody has asked before
    /// it went out of sight builds none until it is shown again. One that was
    /// asked keeps it.
    pub(super) fn wake(
        &mut self,
        ward: &Ward,
        root: &IUIAutomationElement,
        terms: &Terms,
    ) -> Done<()> {
        if self.woken.contains(&ward.app) || !chromium(ward) {
            return Ok(());
        }
        let start = Instant::now();
        let filled = || -> Told<bool> {
            unsafe {
                let page = self.is(
                    UIA_ControlTypePropertyId,
                    UIA_DocumentControlTypeId.0.into(),
                )?;
                let first = root.FindFirst(TreeScope_Descendants, &page)?;
                if !draws_a_browser(&address(&first)) {
                    first.FindFirst(TreeScope_Children, &self.uia.CreateTrueCondition()?)?;
                    return Ok(true);
                }
                // What Vivaldi shows comes later than what it is drawn with,
                // and only once somebody has read that.
                let there = !self.addresses(root, ward.hidden)?.is_empty();
                if !there {
                    let _ = self.each(root, &self.usable(ward.hidden)?);
                }
                Ok(there)
            }
        };
        while !filled().unwrap_or(false) {
            if terms.stopped() {
                return Ok(());
            }
            if start.elapsed() >= WAKE {
                if ward.hidden {
                    return Err(Why::Asleep);
                }
                // It has nothing to show, and is not waited for again.
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        // Until now there was no page to ask what it is.
        self.woken.push(ward.app);
        self.open_to_us(ward, root)
    }
    /// What fits the condition in a page of Chromium, in its order. It comes
    /// as one tree, a third sooner than by [`Self::each`]: that finds first
    /// and fetches then, so that what changes in between comes back empty,
    /// and in a page that changes all the time Windows kept some 10 KB of
    /// every call for good.
    fn tree(
        &self,
        root: &IUIAutomationElement,
        condition: &IUIAutomationCondition,
    ) -> Told<Vec<IUIAutomationElement>> {
        unsafe {
            let ask = self.ask.Clone()?;
            ask.SetTreeScope(TreeScope_Subtree)?;
            ask.SetTreeFilter(condition)?;
            let inside = |el: &IUIAutomationElement| {
                // No children is no array at all.
                let all = el.GetCachedChildren().ok();
                let n = all.as_ref().and_then(|a| a.Length().ok()).unwrap_or(0);
                let one = move |i| all.as_ref().and_then(|a| a.GetElement(i).ok());
                (0..n).rev().filter_map(one)
            };
            let mut left: Vec<_> = inside(&root.BuildUpdatedCache(&ask)?).collect();
            let mut all = Vec::new();
            while let Some(el) = left.pop() {
                left.extend(inside(&el));
                all.push(el);
            }
            Ok(all)
        }
    }
    /// The same in any other window. While the list of a picker of the older
    /// kind hangs open, its window goes round in a circle: Windows cannot
    /// make a tree of it, and takes seconds to say so.
    fn each(
        &self,
        root: &IUIAutomationElement,
        condition: &IUIAutomationCondition,
    ) -> Told<Vec<IUIAutomationElement>> {
        unsafe {
            let found = match root.FindAllBuildCache(TreeScope_Descendants, condition, &self.ask) {
                Ok(found) => found,
                // Nothing found is no array at all.
                Err(e) if e.code().is_ok() => return Ok(Vec::new()),
                Err(e) => return Err(e),
            };
            Ok((0..found.Length()?)
                .filter_map(|i| found.GetElement(i).ok())
                .collect())
        }
    }
    fn all(
        &self,
        ward: &Ward,
        root: &IUIAutomationElement,
        condition: &IUIAutomationCondition,
    ) -> Done<Vec<Seen>> {
        let page = self.woken.contains(&ward.app);
        let found = self.patient(ward, || {
            if page {
                match self.tree(root, condition) {
                    // A program with a page may have such a picker too.
                    Err(e) if e.code() == E_FAIL => {}
                    found => return found,
                }
            }
            self.each(root, condition)
        })?;
        let mut bars = Bars::default();
        let mut all: Vec<Seen> = found
            .into_iter()
            .filter(|el| !bars.part(el))
            .filter_map(seen)
            .filter(|s| s.enabled && !s.password && words::named(&s.name))
            .collect();
        once(&mut all);
        Ok(all)
    }
    /// Every usable control of the window, in the order of the window.
    pub(super) fn read(&self, ward: &Ward, root: &IUIAutomationElement) -> Done<Vec<Seen>> {
        let all = self.all(ward, root, &self.usable(ward.hidden).map_err(fault)?)?;
        // In Vivaldi the page of a new tab may have come just now, and only
        // then can it be told which it is.
        if ward.exe == "vivaldi" {
            self.open_to_us(ward, root)?
        }
        Ok(all)
    }
    /// Takes the crosses of a browser out of what was read. That of a tab and
    /// that of the window are both "Close", and one of them takes all tabs
    /// along. What a browser has around its page under a name that hurts nobody
    /// is told to it another way.
    fn leave_crosses(&self, ward: &Ward, root: &IUIAutomationElement, all: &mut Vec<Seen>) {
        if !self.browses(ward, root) {
            return;
        }
        all.retain(|s| {
            let works = matches!(
                s.kind,
                Kind::Button | Kind::Switch | Kind::Entry | Kind::Item | Kind::Part
            );
            !works || !harmless::harmless(&s.name, false) || self.in_a_page(root, s)
        })
    }
    /// The controls of one kind, also those that are scrolled out of sight.
    pub(super) fn every(
        &self,
        ward: &Ward,
        root: &IUIAutomationElement,
        kind: UIA_CONTROLTYPE_ID,
    ) -> Done<Vec<Seen>> {
        let is = || unsafe {
            let kind = self.is(UIA_ControlTypePropertyId, kind.0.into())?;
            let usable = self.usable(true)?;
            self.uia.CreateAndCondition(&usable, &kind)
        };
        self.all(ward, root, &is().map_err(fault)?)
    }

    pub(super) fn look(&mut self, app: App, word: Option<&str>, terms: &Terms) -> Done<View> {
        let ward = ward(app, &terms.excluded)?;
        let root = self.root(&ward, terms)?;
        self.wake(&ward, &root, terms)?;
        let mut all = self.read(&ward, &root)?;
        // Before anything is left out: what comes after a press is held against
        // it, and there everything is in it.
        let page = all.iter().map(Seen::trace).collect();
        self.leave_crosses(&ward, &root, &mut all);
        let mut matched = true;
        let mut most = MOST;
        if let Some(word) = word.filter(|w| words::named(w)) {
            let wanted: Vec<String> = words::names(word, None)
                .iter()
                .map(|n| words::fold(n))
                .collect();
            let fits = |s: &Seen| {
                let name = words::fold(&s.name);
                wanted.iter().any(|w| name.contains(w.as_str()))
            };
            matched = all.iter().any(fits);
            if matched {
                all.retain(fits);
                most = MOST_FOUND;
            }
        }
        let left_out = all.len().saturating_sub(most);
        all.truncate(most);
        if all.iter().any(Seen::is_link) {
            // Mostly there is one page, and to ask for it once is quicker.
            let pages = self.addresses(&root, ward.hidden).unwrap_or_default();
            for s in all.iter_mut().filter(|s| s.is_link()) {
                s.leads = match pages.as_slice() {
                    [page] => leads(&address(&s.el), page),
                    _ => self.leads(&s.el),
                }
            }
        }
        let mut view = self.hold(&ward, all, Some(page), None, left_out, terms);
        view.matched = matched;
        Ok(view)
    }
    /// Keeps the controls, and gives out their numbers.
    pub(super) fn hold(
        &mut self,
        ward: &Ward,
        mut items: Vec<Seen>,
        page: Option<Vec<(Kind, String, State)>>,
        wish: Option<(ways::Place, u64)>,
        left_out: usize,
        terms: &Terms,
    ) -> View {
        let id = VIEWS.fetch_add(1, Ordering::Relaxed) + 1;
        for s in items.iter_mut().filter(|s| s.kind == Kind::Field) {
            let full = text(&s.el).is_some_and(|t| !blank(&t));
            s.state = if full { State::Full } else { State::Empty };
        }
        let view = View {
            id,
            title: tidy(&title(ward.window())),
            items: items
                .iter()
                .zip(1..)
                .map(|(s, n)| Item {
                    n,
                    kind: s.kind,
                    name: s.short(),
                    state: s.state.clone(),
                    care: {
                        let work = match s.kind {
                            Kind::Field | Kind::Slider => Work::Write(String::new()),
                            _ => Work::Press,
                        };
                        ward.asks(s.about(&work, None), &work, terms)
                    },
                    leads: s.leads.clone(),
                })
                .collect(),
            left_out,
            matched: true,
        };
        self.held = Some(Held {
            id,
            at: Instant::now(),
            app: ward.app,
            items,
            page,
            read: Instant::now(),
            wish,
        });
        view
    }
    /// What tells a control from the others of its name, in the words of the
    /// window: whose row it is in, or what is written beside it.
    pub(super) fn twin(&self, root: &IUIAutomationElement, all: &[Seen], s: &Seen) -> Option<Twin> {
        let name = words::fold(&s.name);
        let alike: Vec<&Seen> = all
            .iter()
            .filter(|t| words::fold(&t.name) == name)
            .collect();
        if alike.len() < 2 {
            return None;
        }
        let me = identity(&s.el);
        let mine = alike.iter().position(|t| identity(&t.el) == me)?;
        let beside = |i: usize| {
            let others: Vec<RECT> = alike
                .iter()
                .enumerate()
                .filter(|(n, _)| *n != i)
                .map(|(_, t)| t.place)
                .collect();
            self.beside(root, alike[i], &others)
        };
        // Two rows may be called the same, and then the name says nothing.
        let by = beside(mine).filter(|by| {
            (0..alike.len().min(TWINS))
                .filter(|i| *i != mine)
                .all(|i| beside(i).as_ref() != Some(by))
        });
        Some(match by {
            Some(by) => Twin::By(by),
            None => Twin::Nth(mine + 1, alike.len()),
        })
    }
    /// The name of the nearest thing around a control that none of the others
    /// is in, or else what is written in it, or on the same line.
    fn beside(&self, root: &IUIAutomationElement, s: &Seen, others: &[RECT]) -> Option<String> {
        const UP: usize = 8;
        let own = words::fold(&s.name);
        let says = |el: &IUIAutomationElement| {
            let name = tidy(&unsafe { el.CachedName() }.unwrap_or_default().to_string());
            (words::named(&name) && words::fold(&name) != own).then(|| cut(&name))
        };
        let middle = |r: &RECT| ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        let inside =
            |r: &RECT, (x, y): (i32, i32)| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        unsafe {
            let text = self
                .is(UIA_ControlTypePropertyId, UIA_TextControlTypeId.0.into())
                .ok()?;
            let walker = self.uia.ControlViewWalker().ok()?;
            let mut at = s.el.clone();
            for _ in 0..UP {
                let Ok(up) = walker.GetParentElementBuildCache(&at, &self.ask) else {
                    break;
                };
                at = up;
                let place = at.CachedBoundingRectangle().unwrap_or_default();
                let top = self
                    .uia
                    .CompareElements(&at, root)
                    .is_ok_and(|b| b.as_bool());
                if top || others.iter().any(|o| inside(&place, middle(o))) {
                    break;
                }
                let written = || {
                    let all = self.each(&at, &text).ok()?;
                    all.iter().find_map(&says)
                };
                if let Some(name) = says(&at).or_else(written) {
                    return Some(name);
                }
            }
            // Windows' own controls all hang from the window itself. What
            // belongs together stands on one line there.
            let (x, y) = middle(&s.place);
            let mut near: Option<(i32, String)> = None;
            for el in self.each(root, &text).ok()? {
                let place = el.CachedBoundingRectangle().unwrap_or_default();
                let (left, _) = middle(&place);
                if place.right <= place.left || y < place.top || y >= place.bottom {
                    continue;
                }
                // One of the others stands nearer to it.
                let far = (left - x).abs();
                let theirs = others.iter().any(|o| {
                    let (ox, oy) = middle(o);
                    oy >= place.top && oy < place.bottom && (left - ox).abs() < far
                });
                if theirs || near.as_ref().is_some_and(|(n, _)| *n <= far) {
                    continue;
                }
                if let Some(name) = says(&el) {
                    near = Some((far, name))
                }
            }
            near.map(|(_, name)| name)
        }
    }

    /// From the cheapest question to the dearest: the way that worked, the
    /// name, a part of the name, and one whole read that is compared here.
    pub(super) fn find(
        &mut self,
        app: App,
        what: &str,
        kinds: &[Kind],
        terms: &Terms,
    ) -> Done<Found> {
        let ward = ward(app, &terms.excluded)?;
        if !words::named(what) {
            return Ok(Found::Missing);
        }
        let root = self.root(&ward, terms)?;
        self.wake(&ward, &root, terms)?;
        let place = ways::Place::new(&ward.exe, &self.languages[0], &ward.class);
        let wish = ways::wish(what);
        let wanted = words::names(what, Some(&self.languages));
        let right = |s: &Seen| kinds.is_empty() || kinds.contains(&s.kind);
        let key = Some((place.clone(), wish));

        if let Some(way) = self.ways.get(&place, wish).cloned() {
            let id = self
                .is(
                    UIA_AutomationIdPropertyId,
                    BSTR::from(way.id.as_str()).into(),
                )
                .and_then(|id| unsafe {
                    self.uia.CreateAndCondition(&self.usable(ward.hidden)?, &id)
                })
                .map_err(fault)?;
            let mut there = self.all(&ward, &root, &id)?;
            there.retain(|s| {
                s.kind == way.kind
                    && right(s)
                    && (way.version == ward.version || words::score(&s.name, &wanted) >= 60)
            });
            self.leave_crosses(&ward, &root, &mut there);
            if there.len() == 1 {
                return Ok(Found::One(self.hold(&ward, there, None, key, 0, terms)));
            }
            self.ways.fail(&place, wish);
        }
        for whole in [true, false] {
            if terms.stopped() {
                return Ok(Found::Missing);
            }
            let condition = self.called(&wanted, whole, ward.hidden).map_err(fault)?;
            let Some(condition) = condition else { continue };
            let mut there = self.all(&ward, &root, &condition)?;
            there.retain(right);
            self.leave_crosses(&ward, &root, &mut there);
            match there.len() {
                0 => {}
                1 => return Ok(Found::One(self.hold(&ward, there, None, key, 0, terms))),
                // Two with the whole name are two. Two with a part of it may
                // still be told apart below.
                _ if whole => {
                    let more = there.len().saturating_sub(TWINS);
                    there.truncate(TWINS);
                    return Ok(Found::Many(
                        self.hold(&ward, there, None, None, more, terms),
                    ));
                }
                _ => {}
            }
        }
        if terms.stopped() {
            return Ok(Found::Missing);
        }
        let mut all = self.read(&ward, &root)?;
        let page = Some(all.iter().map(Seen::trace).collect());
        self.leave_crosses(&ward, &root, &mut all);
        let anywhere = words::names(what, None);
        let mut scored: Vec<(u32, Seen)> = all
            .into_iter()
            .filter(|s| right(s))
            .map(|s| (words::score(&s.name, &anywhere), s))
            .filter(|(score, _)| *score >= 55)
            .collect();
        scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        let best = match scored.first() {
            Some((best, _)) => *best,
            None => return Ok(Found::Missing),
        };
        // Clearly ahead, or the person says which.
        scored.retain(|(score, _)| score + 15 > best);
        let more = scored.len().saturating_sub(TWINS);
        let mut there: Vec<Seen> = scored.into_iter().map(|(_, s)| s).collect();
        there.truncate(TWINS);
        Ok(if there.len() == 1 {
            Found::One(self.hold(&ward, there, page, key, 0, terms))
        } else {
            Found::Many(self.hold(&ward, there, page, None, more, terms))
        })
    }
    /// Any of these names. A part of a name has to be long enough to mean
    /// something.
    fn called(
        &self,
        names: &[String],
        whole: bool,
        hidden: bool,
    ) -> Told<Option<IUIAutomationCondition>> {
        let mut any: Option<IUIAutomationCondition> = None;
        for name in names {
            if !whole && name.is_ascii() && name.len() < 4 {
                continue;
            }
            let how = if whole {
                PropertyConditionFlags_IgnoreCase
            } else {
                PropertyConditionFlags(
                    PropertyConditionFlags_IgnoreCase.0 | PropertyConditionFlags_MatchSubstring.0,
                )
            };
            unsafe {
                let one = self.uia.CreatePropertyConditionEx(
                    UIA_NamePropertyId,
                    &BSTR::from(name.as_str()).into(),
                    how,
                )?;
                any = Some(match any {
                    None => one,
                    Some(any) => self.uia.CreateOrCondition(&any, &one)?,
                });
            }
        }
        // The name is asked first: it rules out most, and spares the app the
        // other questions.
        any.map(|any| unsafe { self.uia.CreateAndCondition(&any, &self.usable(hidden)?) })
            .transpose()
    }
    pub(super) fn appears(&mut self, app: App, name: &str, terms: &Terms) -> Done<bool> {
        let ward = ward(app, &terms.excluded)?;
        let root = self.root(&ward, terms)?;
        let names = words::names(name, Some(&self.languages));
        let whole = self.called(&names, true, ward.hidden).map_err(fault)?;
        let part = self.called(&names, false, ward.hidden).map_err(fault)?;
        let end = Instant::now() + Duration::from_millis(1500);
        loop {
            for condition in [&whole, &part].into_iter().flatten() {
                match unsafe { root.FindFirst(TreeScope_Descendants, condition) } {
                    Ok(_) => return Ok(true),
                    Err(e) if fault(e.clone()) == Why::Hangs => return Err(Why::Hangs),
                    Err(_) => {}
                }
            }
            if Instant::now() >= end || terms.stopped() {
                return Ok(false);
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }
}
/// Whether a page of Chromium is in this window: a browser, an Electron app,
/// or WebView2 inside another program.
fn chromium(ward: &Ward) -> bool {
    unsafe extern "system" fn each(h: HWND, found: LPARAM) -> windows::core::BOOL {
        let page = class(h).starts_with("Chrome_");
        if page {
            *(found.0 as *mut bool) = true;
        }
        (!page).into()
    }
    let mut found = ward.class.starts_with("Chrome_");
    if !found {
        unsafe {
            let _ = EnumChildWindows(
                Some(ward.window()),
                Some(each),
                LPARAM(&raw mut found as isize),
            );
        }
    }
    found
}
