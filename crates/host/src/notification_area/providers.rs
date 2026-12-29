//! Explorer can expose the same notification area through the taskbar,
//! through a XAML island, or both. Keep COM objects on the reading thread.
use super::*;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Key {
    pub name: String,
    pub overflow: bool,
    pub chevron: bool,
    pub explorer: u32,
    pub runtime: Option<Vec<i32>>,
    pub id: String,
    pub registration: Option<registered::Registration>,
}

pub(super) struct Icon {
    pub key: Key,
    pub element: IUIAutomationElement,
    pub hwnd: HWND,
}

impl Key {
    fn same_element(&self, other: &Self) -> bool {
        self.explorer == other.explorer && self.runtime.is_some() && self.runtime == other.runtime
    }

    // The same pinned collection on a second monitor has its own UIA IDs.
    // Compare across taskbars only. Two apps on one bar can share a name.
    fn mirrored_on_another_bar(&self, other: &Self) -> bool {
        !self.overflow
            && !other.overflow
            && self.chevron == other.chevron
            && self.name == other.name
            && self.id == other.id
    }

    fn matches(&self, other: &Self) -> bool {
        // The first line is the name shown in the Notch. The remaining
        // lines can change every second. Never follow a reused ID to a
        // different name, or a familiar name to a different runtime ID.
        if self.runtime.is_some() {
            self.same_element(other)
                && self.chevron == other.chevron
                && label(&self.name) == label(&other.name)
        } else {
            self == other
        }
    }
}

fn selected<'a>(keys: impl Iterator<Item = &'a Key>, wanted: Option<&Key>) -> Option<usize> {
    let mut found = keys.enumerate().filter(|(_, key)| match wanted {
        Some(wanted) => wanted.matches(key),
        None => key.chevron,
    });
    let (at, _) = found.next()?;
    found.next().is_none().then_some(at)
}

pub(super) fn settled<'a>(
    last: impl Iterator<Item = &'a Key>,
    next: impl Iterator<Item = &'a Key>,
) -> bool {
    let mut previous = last.filter(|key| key.overflow);
    let mut any = false;
    for key in next.filter(|key| key.overflow) {
        if !previous.next().is_some_and(|old| old.matches(key)) {
            return false;
        }
        any = true;
    }
    any && previous.next().is_none()
}

pub(super) fn target<'a>(
    icons: &'a [Icon],
    wanted: Option<&Key>,
) -> Result<&'a IUIAutomationElement> {
    let at = selected(icons.iter().map(|i| &i.key), wanted).ok_or(E_FAIL)?;
    let icon = &icons[at];
    if process(icon.hwnd) != icon.key.explorer
        || !unsafe { icon.element.CurrentIsEnabled()? }.as_bool()
    {
        return Err(E_FAIL.into());
    }
    Ok(&icon.element)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Zone {
    Bar,
    Legacy,
    Toolbar,
    Pinned,
    Overflow,
}

impl Zone {
    fn inside(self, class: &str, id: &str) -> Self {
        match (class, id) {
            ("SystemTray.NotificationAreaOverflow", _) | (_, "NotificationAreaOverflow") => {
                Self::Overflow
            }
            ("SystemTray.NotificationAreaIcons", _) | (_, "NotificationAreaIcons")
                if self != Self::Overflow =>
            {
                Self::Pinned
            }
            ("TrayNotifyWnd", _) => Self::Legacy,
            ("ToolbarWindow32", _) if self == Self::Legacy => Self::Toolbar,
            _ => self,
        }
    }

    // The system buttons (clock, network, etc.) also use SystemTrayIcon.
    // Accept ordinary buttons only inside a dedicated app-icon collection.
    fn role(self, class: &str, id: &str, button: bool) -> Option<Role> {
        if class == "SystemTray.ChevronIconView"
            || (id == "ChevronButton" && (button || class == "SystemTray.NormalButton"))
        {
            return (self == Self::Bar).then_some(Role::Chevron);
        }
        if (self == Self::Bar && class == "SystemTray.NormalButton" && id == "SystemTrayIcon")
            || (self == Self::Legacy && id == "1502")
        {
            return Some(Role::Chevron);
        }
        let app = class == "SystemTray.NotifyIconView"
            || (id == "NotifyItemIcon" && (button || class == "SystemTray.NormalButton"))
            || (matches!(self, Self::Pinned | Self::Overflow)
                && (class == "SystemTray.NormalButton"
                    || (button
                        && matches!(
                            class,
                            "" | "Button" | "SystemTray.IconView" | "ToolbarWindow32"
                        ))))
            || (self == Self::Toolbar && button);
        app.then_some(Role::App)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Role {
    App,
    Chevron,
}

pub(super) fn process(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

// A taskbar can have several bridges, including nested ones. Its own
// provider can also have icons that none of those bridges expose.
fn roots(hwnd: HWND, zone: Zone) -> Vec<(HWND, Zone)> {
    unsafe extern "system" fn child(h: HWND, param: LPARAM) -> windows::core::BOOL {
        let all = &mut *(param.0 as *mut Vec<(HWND, Zone)>);
        let mut class = [0u16; 80];
        let n = GetClassNameW(h, &mut class) as usize;
        let zone = all[0].1;
        match String::from_utf16_lossy(&class[..n]).as_str() {
            "Windows.UI.Composition.DesktopWindowContentBridge"
            | "Microsoft.UI.Content.DesktopChildSiteBridge" => all.push((h, zone)),
            "TrayNotifyWnd" => all.push((h, Zone::Legacy)),
            "ToolbarWindow32" if zone == Zone::Overflow => all.push((h, zone)),
            "ToolbarWindow32"
                if all.iter().any(|&(parent, area)| {
                    area == Zone::Legacy && IsChild(parent, h).as_bool()
                }) =>
            {
                all.push((h, Zone::Toolbar))
            }
            _ => {}
        }
        (all.len() < 32).into()
    }
    let mut all = vec![(hwnd, zone)];
    unsafe {
        let _ = EnumChildWindows(Some(hwnd), Some(child), LPARAM(&raw mut all as isize));
    }
    all
}

fn runtime_id(el: &IUIAutomationElement) -> Option<Vec<i32>> {
    use windows::Win32::System::Ole::*;
    unsafe {
        let id = el.GetRuntimeId().ok()?;
        if id.is_null() {
            return None;
        }
        let read = || {
            if SafeArrayGetDim(id) != 1 || SafeArrayGetElemsize(id) != 4 {
                return None;
            }
            let first = SafeArrayGetLBound(id, 1).ok()?;
            let last = SafeArrayGetUBound(id, 1).ok()?;
            if !(0..128).contains(&last.checked_sub(first)?) {
                return None;
            }
            (first..=last)
                .map(|i| {
                    let mut value = 0i32;
                    SafeArrayGetElement(id, &i, (&raw mut value).cast()).ok()?;
                    Some(value)
                })
                .collect()
        };
        let values = read();
        let _ = SafeArrayDestroy(id);
        values
    }
}

fn name(el: &IUIAutomationElement) -> String {
    unsafe {
        let name = el.CachedName().unwrap_or_default().to_string();
        if !name.trim().is_empty() {
            return name;
        }
        let tip = el.CachedHelpText().unwrap_or_default().to_string();
        if !tip.trim().is_empty() {
            return tip;
        }
        el.GetCachedPropertyValue(UIA_LegacyIAccessibleNamePropertyId)
            .ok()
            .and_then(|value| windows::core::BSTR::try_from(&value).ok())
            .unwrap_or_default()
            .to_string()
    }
}

// Read one raw tree at a time. A cached subtree includes controls that
// Explorer leaves out of the control view while the taskbar is hidden.
fn collect(
    a: &IUIAutomation,
    root: IUIAutomationElement,
    zone: Zone,
    hwnd: HWND,
    explorer: u32,
    icons: &mut Vec<Icon>,
) {
    let mut left = vec![(root, zone)];
    unsafe {
        let mut remaining = 4096;
        while let Some((element, zone)) = left.pop() {
            let class = element.CachedClassName().unwrap_or_default().to_string();
            let id = element.CachedAutomationId().unwrap_or_default().to_string();
            let zone = zone.inside(&class, &id);
            let button = element.CachedControlType().ok() == Some(UIA_ButtonControlTypeId);
            if let Some(role) = zone.role(&class, &id, button) {
                if element.CachedProcessId().ok() != Some(explorer as i32)
                    || !element.CachedIsEnabled().is_ok_and(|v| v.as_bool())
                {
                    continue;
                }
                let name = name(&element);
                let chevron = role == Role::Chevron;
                if chevron || !name.trim().is_empty() {
                    let key = Key {
                        name,
                        id,
                        chevron,
                        overflow: zone == Zone::Overflow,
                        explorer,
                        runtime: runtime_id(&element),
                        registration: None,
                    };
                    let seen = icons.iter().any(|i| {
                        i.key.same_element(&key)
                            || (i.hwnd != hwnd && i.key.mirrored_on_another_bar(&key))
                            || ((i.key.runtime.is_none() || key.runtime.is_none())
                                && i.hwnd == hwnd
                                && i.key.name == key.name
                                && a.CompareElements(&i.element, &element)
                                    .is_ok_and(|v| v.as_bool()))
                    });
                    if !seen {
                        icons.push(Icon { key, element, hwnd });
                    }
                    continue;
                }
            }
            if let Ok(children) = element.GetCachedChildren() {
                let count = children.Length().unwrap_or(0).min(remaining);
                remaining -= count;
                for i in (0..count).rev() {
                    if let Ok(child) = children.GetElement(i) {
                        left.push((child, zone));
                    }
                }
            }
        }
    }
}

pub(super) fn scan(a: &IUIAutomation) -> Result<Vec<Icon>> {
    unsafe {
        let explorer = process(GetShellWindow());
        if explorer == 0 {
            return Err(E_FAIL.into());
        }
        let ask = a.CreateCacheRequest()?;
        ask.SetTreeScope(TreeScope_Subtree)?;
        ask.SetTreeFilter(&a.RawViewCondition()?)?;
        for property in [
            UIA_ProcessIdPropertyId,
            UIA_ClassNamePropertyId,
            UIA_AutomationIdPropertyId,
            UIA_ControlTypePropertyId,
            UIA_IsEnabledPropertyId,
            UIA_NamePropertyId,
            UIA_HelpTextPropertyId,
            UIA_LegacyIAccessibleNamePropertyId,
        ] {
            ask.AddProperty(property)?;
        }
        let mut icons = Vec::new();
        let mut read = false;
        for (class, zone) in [
            (w!("Shell_TrayWnd"), Zone::Bar),
            (w!("Shell_SecondaryTrayWnd"), Zone::Bar),
            (w!("TopLevelWindowForOverflowXamlIsland"), Zone::Overflow),
            (w!("NotifyIconOverflowWindow"), Zone::Overflow),
        ] {
            let mut after = None;
            for _ in 0..32 {
                let Ok(hwnd) = FindWindowExW(None, after, class, PCWSTR::null()) else {
                    break;
                };
                after = Some(hwnd);
                if process(hwnd) != explorer {
                    continue;
                }
                for (h, zone) in roots(hwnd, zone) {
                    if process(h) != explorer {
                        continue;
                    }
                    if let Ok(root) = a.ElementFromHandleBuildCache(h, &ask) {
                        read = true;
                        collect(a, root, zone, hwnd, explorer, &mut icons);
                    }
                }
            }
        }
        if !read {
            return Err(E_FAIL.into());
        }
        Ok(icons)
    }
}

#[cfg(test)]
mod tests;
