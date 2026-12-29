//! The UI Automation side: one COM object for every element, made when a
//! client reaches it. It holds its window's record and its own number, never
//! the shell, so one that outlives its window or its element says so.
// Windows' own names for its properties and patterns, matched on as they are.
#![allow(non_upper_case_globals)]
use super::*;
use windows::{
    core::{implement, IUnknown, IUnknownImpl, Interface, BOOL, BSTR, PCWSTR},
    Win32::System::{
        Com::SAFEARRAY,
        Ole::{SafeArrayCreateVector, SafeArrayDestroy, SafeArrayPutElement},
        Variant::*,
    },
};

/// The surface itself.
const ROOT: i32 = 0;

#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IRawElementProviderFragmentRoot,
    IInvokeProvider,
    IToggleProvider,
    ISelectionProvider,
    ISelectionItemProvider,
    IExpandCollapseProvider,
    IRangeValueProvider,
    IValueProvider
)]
struct Node {
    win: Arc<Win>,
    id: i32,
}
pub fn root(win: Arc<Win>) -> IRawElementProviderSimple {
    Node { win, id: ROOT }.into()
}
/// UI Automation reads S_OK with no object as "there is none".
fn none<T>() -> Result<T> {
    Err(windows::core::Error::empty())
}
fn unsupported<T>() -> Result<T> {
    Err(failed(UIA_E_NOTSUPPORTED))
}

/// An array UI Automation takes over, or nothing if it could not be made.
unsafe fn array<T>(kind: VARENUM, values: &[T]) -> Result<*mut SAFEARRAY> {
    let list = SafeArrayCreateVector(kind, 0, values.len() as u32);
    if list.is_null() {
        return Err(windows::Win32::Foundation::E_OUTOFMEMORY.into());
    }
    for (i, v) in values.iter().enumerate() {
        if let Err(e) = SafeArrayPutElement(list, &(i as i32), (v as *const T).cast()) {
            let _ = SafeArrayDestroy(list);
            return Err(e);
        }
    }
    Ok(list)
}

impl Part {
    fn control(self) -> UIA_CONTROLTYPE_ID {
        match self {
            Self::Pane => UIA_PaneControlTypeId,
            Self::Toolbar => UIA_ToolBarControlTypeId,
            Self::Group => UIA_GroupControlTypeId,
            Self::List => UIA_ListControlTypeId,
            Self::ListItem => UIA_ListItemControlTypeId,
            Self::Tabs => UIA_TabControlTypeId,
            Self::Tab => UIA_TabItemControlTypeId,
            Self::Button => UIA_ButtonControlTypeId,
            Self::Slider => UIA_SliderControlTypeId,
            Self::Edit => UIA_EditControlTypeId,
            Self::Text => UIA_TextControlTypeId,
            Self::Menu => UIA_MenuControlTypeId,
            Self::MenuItem => UIA_MenuItemControlTypeId,
            Self::Separator => UIA_SeparatorControlTypeId,
        }
    }
}
impl Element {
    /// The keyboard can be brought to it.
    pub fn reachable(&self) -> bool {
        self.enabled && self.what.is_some()
    }
    /// The patterns it answers. Each says one thing that can be done to it.
    pub fn answers(&self, pattern: UIA_PATTERN_ID) -> bool {
        match pattern {
            UIA_InvokePatternId => {
                self.what.is_some()
                    && self.on.is_none()
                    && self.level.is_none()
                    && !matches!(self.part, Part::Tab | Part::Edit)
            }
            UIA_TogglePatternId => self.on.is_some(),
            UIA_SelectionPatternId => matches!(self.part, Part::Tabs | Part::List),
            UIA_SelectionItemPatternId => self.chosen.is_some(),
            UIA_ExpandCollapsePatternId => self.open.is_some(),
            UIA_RangeValuePatternId => self.level.is_some(),
            UIA_ValuePatternId => self.value.is_some(),
            _ => false,
        }
    }
}

impl Node_Impl {
    fn sibling(&self, id: i32) -> IRawElementProviderFragment {
        Node {
            win: self.win.clone(),
            id,
        }
        .into()
    }
    /// The list and this element's place in it.
    fn here(&self) -> Result<(Arc<Tree>, usize)> {
        let tree = self.win.tree()?;
        let at = if self.id == ROOT {
            0
        } else {
            tree.find(self.id).ok_or_else(unavailable)?
        };
        if at >= tree.items.len() {
            return Err(unavailable());
        }
        Ok((tree, at))
    }
    fn read<T>(&self, get: impl FnOnce(&Element) -> Option<T>) -> Result<T> {
        let (tree, at) = self.here()?;
        get(&tree.items[at]).ok_or_else(|| failed(UIA_E_NOTSUPPORTED))
    }
    /// Have something done, if the element is still there.
    fn ask(&self, verb: Verb) -> Result<()> {
        if !self.read(|e| Some(e.enabled))? {
            return Err(failed(UIA_E_ELEMENTNOTENABLED));
        }
        self.win.leave(self.id, verb)
    }
}

impl IRawElementProviderSimple_Impl for Node_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        // Calls come straight in on UI Automation's threads. Asking for the
        // window's own thread would put them in the middle of the shell's work.
        Ok(ProviderOptions_ServerSideProvider)
    }
    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        let (tree, at) = self.here()?;
        if !tree.items[at].answers(pattern) {
            return none();
        }
        let me: IRawElementProviderSimple = self.to_interface();
        me.cast()
    }
    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let (tree, at) = self.here()?;
        let e = &tree.items[at];
        let words = |s: &str| {
            if s.is_empty() {
                VARIANT::default()
            } else {
                VARIANT::from(s)
            }
        };
        Ok(match property {
            UIA_ControlTypePropertyId => VARIANT::from(e.part.control().0),
            UIA_NamePropertyId => words(&e.name),
            UIA_HelpTextPropertyId => words(&e.help),
            UIA_AcceleratorKeyPropertyId => words(&e.keys),
            UIA_AutomationIdPropertyId if self.id != ROOT => {
                VARIANT::from(format!("sable-{}", e.id).as_str())
            }
            UIA_FrameworkIdPropertyId => VARIANT::from("Sable"),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(e.reachable()),
            UIA_HasKeyboardFocusPropertyId => {
                VARIANT::from(self.id != ROOT && tree.focus == Some(e.id))
            }
            UIA_IsEnabledPropertyId => VARIANT::from(e.enabled),
            UIA_IsControlElementPropertyId => VARIANT::from(true),
            UIA_IsContentElementPropertyId => VARIANT::from(!matches!(
                e.part,
                Part::Separator | Part::Pane | Part::Group | Part::Tabs
            )),
            UIA_IsOffscreenPropertyId => {
                VARIANT::from(e.bounds.right <= e.bounds.left || e.bounds.bottom <= e.bounds.top)
            }
            UIA_OrientationPropertyId if e.level.is_some() => {
                VARIANT::from(OrientationType_Horizontal.0)
            }
            UIA_PositionInSetPropertyId => e
                .place
                .map_or_else(Default::default, |p| VARIANT::from(p.0)),
            UIA_SizeOfSetPropertyId => e
                .place
                .map_or_else(Default::default, |p| VARIANT::from(p.1)),
            UIA_ClickablePointPropertyId if e.reachable() => unsafe {
                let list = array(VT_R8, &[e.point.x as f64, e.point.y as f64])?;
                let mut value = VARIANT::default();
                let inner = &mut value.Anonymous.Anonymous;
                inner.vt = VARENUM(VT_ARRAY.0 | VT_R8.0);
                inner.Anonymous.parray = list;
                value
            },
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        if self.id != ROOT {
            return none();
        }
        unsafe { UiaHostProviderFromHwnd(self.win.hwnd()) }
    }
}
impl IRawElementProviderFragment_Impl for Node_Impl {
    fn Navigate(&self, way: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let (tree, at) = self.here()?;
        let parent = tree.items[at].parent;
        let to = match way {
            // Above and beside the surface is Windows' own business.
            NavigateDirection_Parent if at > 0 => Some(parent),
            NavigateDirection_FirstChild => tree.children(at).next(),
            NavigateDirection_LastChild => tree.children(at).next_back(),
            NavigateDirection_NextSibling if at > 0 => tree.children(parent).find(|i| *i > at),
            NavigateDirection_PreviousSibling if at > 0 => {
                tree.children(parent).rev().find(|i| *i < at)
            }
            _ => None,
        };
        match to {
            Some(0) => Ok(self.sibling(ROOT)),
            Some(i) => Ok(self.sibling(tree.items[i].id)),
            None => none(),
        }
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        if self.id == ROOT {
            // Windows numbers the window itself.
            return Ok(std::ptr::null_mut());
        }
        unsafe { array(VT_I4, &[UiaAppendRuntimeId as i32, self.id]) }
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let (tree, at) = self.here()?;
        let b = tree.items[at].bounds;
        Ok(UiaRect {
            left: b.left as f64,
            top: b.top as f64,
            width: (b.right - b.left) as f64,
            height: (b.bottom - b.top) as f64,
        })
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        if self.id == ROOT {
            return Ok(());
        }
        self.ask(Verb::Focus)
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        self.sibling(ROOT).cast()
    }
}
impl IRawElementProviderFragmentRoot_Impl for Node_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let tree = self.win.tree()?;
        match tree.at(x.floor() as i32, y.floor() as i32) {
            Some(0) | None => Ok(self.sibling(ROOT)),
            Some(i) => Ok(self.sibling(tree.items[i].id)),
        }
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        match self.win.tree()?.focused() {
            Some(e) => Ok(self.sibling(e.id)),
            None => none(),
        }
    }
}
impl IInvokeProvider_Impl for Node_Impl {
    fn Invoke(&self) -> Result<()> {
        self.ask(Verb::Press)
    }
}
impl IToggleProvider_Impl for Node_Impl {
    fn Toggle(&self) -> Result<()> {
        self.ask(Verb::Flip)
    }
    fn ToggleState(&self) -> Result<ToggleState> {
        Ok(if self.read(|e| e.on)? {
            ToggleState_On
        } else {
            ToggleState_Off
        })
    }
}
impl ISelectionProvider_Impl for Node_Impl {
    fn GetSelection(&self) -> Result<*mut SAFEARRAY> {
        let (tree, at) = self.here()?;
        let chosen: Vec<IUnknown> = tree
            .children(at)
            .filter(|i| tree.items[*i].chosen == Some(true))
            .filter_map(|i| self.sibling(tree.items[i].id).cast().ok())
            .collect();
        // An array of objects is given each pointer itself, and takes its own
        // reference to it.
        unsafe {
            let list = SafeArrayCreateVector(VT_UNKNOWN, 0, chosen.len() as u32);
            if list.is_null() {
                return Err(windows::Win32::Foundation::E_OUTOFMEMORY.into());
            }
            for (i, e) in chosen.iter().enumerate() {
                if let Err(e) = SafeArrayPutElement(list, &(i as i32), e.as_raw()) {
                    let _ = SafeArrayDestroy(list);
                    return Err(e);
                }
            }
            Ok(list)
        }
    }
    fn CanSelectMultiple(&self) -> Result<BOOL> {
        Ok(false.into())
    }
    fn IsSelectionRequired(&self) -> Result<BOOL> {
        Ok(self.read(|e| Some(e.part == Part::Tabs))?.into())
    }
}
impl ISelectionItemProvider_Impl for Node_Impl {
    fn Select(&self) -> Result<()> {
        self.ask(Verb::Choose)
    }
    fn AddToSelection(&self) -> Result<()> {
        // One at a time: adding the chosen one changes nothing.
        if self.read(|e| e.chosen)? {
            Ok(())
        } else {
            Err(failed(UIA_E_INVALIDOPERATION))
        }
    }
    fn RemoveFromSelection(&self) -> Result<()> {
        Err(failed(UIA_E_INVALIDOPERATION))
    }
    fn IsSelected(&self) -> Result<BOOL> {
        Ok(self.read(|e| e.chosen)?.into())
    }
    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        let (tree, at) = self.here()?;
        match tree.items[at].parent {
            0 => self.sibling(ROOT).cast(),
            i if i < tree.items.len() => self.sibling(tree.items[i].id).cast(),
            _ => none(),
        }
    }
}
impl IExpandCollapseProvider_Impl for Node_Impl {
    fn Expand(&self) -> Result<()> {
        self.ask(Verb::Open(true))
    }
    fn Collapse(&self) -> Result<()> {
        self.ask(Verb::Open(false))
    }
    fn ExpandCollapseState(&self) -> Result<ExpandCollapseState> {
        Ok(if self.read(|e| e.open)? {
            ExpandCollapseState_Expanded
        } else {
            ExpandCollapseState_Collapsed
        })
    }
}
impl IRangeValueProvider_Impl for Node_Impl {
    fn SetValue(&self, value: f64) -> Result<()> {
        let level = self.read(|e| e.level)?;
        if !(0. ..=level.most).contains(&value) {
            return Err(windows::Win32::Foundation::E_INVALIDARG.into());
        }
        self.ask(Verb::Level(value))
    }
    fn Value(&self) -> Result<f64> {
        self.read(|e| e.level.map(|l| l.now))
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(self.read(|e| e.level.map(|_| e.what.is_none()))?.into())
    }
    fn Maximum(&self) -> Result<f64> {
        self.read(|e| e.level.map(|l| l.most))
    }
    fn Minimum(&self) -> Result<f64> {
        self.read(|e| e.level.map(|_| 0.))
    }
    fn LargeChange(&self) -> Result<f64> {
        self.read(|e| e.level.map(|l| l.step * 5.))
    }
    fn SmallChange(&self) -> Result<f64> {
        self.read(|e| e.level.map(|l| l.step))
    }
}
impl IValueProvider_Impl for Node_Impl {
    fn SetValue(&self, value: &PCWSTR) -> Result<()> {
        if self.read(|e| Some(e.part))? != Part::Edit {
            return unsupported();
        }
        if value.is_null() {
            return Err(windows::Win32::Foundation::E_POINTER.into());
        }
        let text = String::from_utf16_lossy(unsafe { value.as_wide() });
        self.ask(Verb::Write(text))
    }
    fn Value(&self) -> Result<BSTR> {
        self.read(|e| e.value.as_deref().map(BSTR::from))
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(self.read(|e| Some(e.part != Part::Edit))?.into())
    }
}

/// Tell clients how one list differs from the last. They hear of the focus,
/// of a choice, of a value on what they are at, and that things came or went.
/// Of a list there was none of before they only hear where the keyboard is.
pub fn raise(win: &Arc<Win>, old: Option<&Tree>, new: &Tree) {
    let node = |id: i32| -> IRawElementProviderSimple {
        Node {
            win: win.clone(),
            id,
        }
        .into()
    };
    let focused = |id: i32| unsafe {
        let _ = UiaRaiseAutomationEvent(&node(id), UIA_AutomationFocusChangedEventId);
    };
    let Some(old) = old else {
        if let Some(id) = new.focus {
            focused(id)
        }
        return;
    };
    let ids = |t: &Tree| t.items.iter().map(|e| e.id).collect::<Vec<_>>();
    unsafe {
        if ids(old) != ids(new) {
            let _ = UiaRaiseStructureChangedEvent(
                &node(ROOT),
                StructureChangeType_ChildrenInvalidated,
                std::ptr::null_mut(),
                0,
            );
        }
        for e in &new.items {
            let was = old.find(e.id).map(|i| &old.items[i]);
            if e.chosen == Some(true) && was.is_none_or(|w| w.chosen != Some(true)) {
                let _ =
                    UiaRaiseAutomationEvent(&node(e.id), UIA_SelectionItem_ElementSelectedEventId);
            }
            let Some(was) = was else { continue };
            let told = |property, from: VARIANT, to: VARIANT| {
                let _ = UiaRaiseAutomationPropertyChangedEvent(&node(e.id), property, &from, &to);
            };
            if was.enabled != e.enabled {
                told(
                    UIA_IsEnabledPropertyId,
                    was.enabled.into(),
                    e.enabled.into(),
                );
            }
            if let (Some(a), Some(b)) = (was.on, e.on) {
                if a != b {
                    told(
                        UIA_ToggleToggleStatePropertyId,
                        (a as i32).into(),
                        (b as i32).into(),
                    )
                }
            }
            if let (Some(a), Some(b)) = (was.open, e.open) {
                if a != b {
                    told(
                        UIA_ExpandCollapseExpandCollapseStatePropertyId,
                        (a as i32).into(),
                        (b as i32).into(),
                    )
                }
            }
            if let (Some(a), Some(b)) = (&was.value, &e.value) {
                if a != b {
                    told(
                        UIA_ValueValuePropertyId,
                        a.as_str().into(),
                        b.as_str().into(),
                    )
                }
            }
            // A song's place or a clock moves on by itself. Only the control
            // the keyboard is on says so.
            if new.focus != Some(e.id) {
                continue;
            }
            if let (Some(a), Some(b)) = (was.level, e.level) {
                if a.now != b.now {
                    told(UIA_RangeValueValuePropertyId, a.now.into(), b.now.into())
                }
            }
            if was.name != e.name {
                told(
                    UIA_NamePropertyId,
                    was.name.as_str().into(),
                    e.name.as_str().into(),
                )
            }
        }
    }
    if let Some(id) = new.focus.filter(|_| new.focus != old.focus) {
        focused(id)
    }
}
/// What a screen reader is told, for it to know what may be passed over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Say {
    News,
    Urgent,
    /// A step of a run. Only the newest is worth hearing, and it never talks
    /// over anything else.
    Step,
    /// How a run or an act came out, well or not. It takes the place of the
    /// steps that have not been read yet.
    End(bool),
    /// A question to the person. Nothing goes on without the answer.
    Ask,
}
/// The kind of a notice, how it stands to others, and whose it is. Those of
/// one id replace each other.
fn manner(say: Say) -> (NotificationKind, NotificationProcessing, &'static str) {
    let (kind, how) = match say {
        Say::News => (NotificationKind_Other, NotificationProcessing_All),
        Say::Urgent => (NotificationKind_Other, NotificationProcessing_ImportantAll),
        Say::Step => (NotificationKind_Other, NotificationProcessing_MostRecent),
        Say::End(good) => (
            if good {
                NotificationKind_ActionCompleted
            } else {
                NotificationKind_ActionAborted
            },
            NotificationProcessing_ImportantMostRecent,
        ),
        Say::Ask => (NotificationKind_Other, NotificationProcessing_ImportantAll),
    };
    let whose = match say {
        Say::News | Say::Urgent => "sable",
        Say::Step | Say::End(_) => "sable.steps",
        Say::Ask => "sable.question",
    };
    (kind, how, whose)
}
/// Have a screen reader say something.
pub fn notify(win: &Arc<Win>, text: &str, say: Say) {
    let (kind, how, whose) = manner(say);
    unsafe {
        let _ = UiaRaiseNotificationEvent(
            &root(win.clone()),
            kind,
            how,
            &BSTR::from(text),
            &BSTR::from(whose),
        );
    }
}
#[cfg(test)]
#[test]
fn only_the_newest_step_is_read_and_a_question_always() {
    let (step, end, ask) = (manner(Say::Step), manner(Say::End(true)), manner(Say::Ask));
    assert_eq!(step.1, NotificationProcessing_MostRecent);
    // An end takes the place of the steps, and nothing takes a question's.
    assert_eq!(step.2, end.2);
    assert_eq!(end.1, NotificationProcessing_ImportantMostRecent);
    assert_eq!(ask.1, NotificationProcessing_ImportantAll);
    assert!(ask.2 != step.2 && ask.2 != manner(Say::News).2);
    assert_ne!(end.0, manner(Say::End(false)).0);
}
