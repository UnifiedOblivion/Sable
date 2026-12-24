//! The controls of Windows itself, for which Windows answers and not the app.
//! Two things are wrong with its answers. For rows, tabs and menus "invoke"
//! and "default action" are a click of the real pointer. And choosing a row
//! or a tab changes the picture, and the app is not told.
use super::*;
use windows::Win32::UI::Controls::{
    GetComboBoxInfo, COMBOBOXINFO, TCM_GETCURSEL, TCM_SETCURFOCUS, TCM_SETCURSEL, TCS_BUTTONS,
};

/// Whether Windows answers for a control of this framework.
pub fn is(framework: &str) -> bool {
    matches!(framework, "" | "Win32")
}
/// Whether pressing it is a message to the control, and no click.
pub fn quiet(uia: &IUIAutomation, el: &IUIAutomationElement, kind: Kind) -> bool {
    match kind {
        Kind::Button | Kind::Switch | Kind::Choice | Kind::Picker => true,
        Kind::Entry => host(uia, el).is_some_and(|h| class(h).to_uppercase().contains("TOOLBAR")),
        _ => false,
    }
}
/// The window a part without one of its own is drawn in.
fn host(uia: &IUIAutomation, el: &IUIAutomationElement) -> Option<HWND> {
    unsafe {
        let walker = uia.RawViewWalker().ok()?;
        let mut at = el.clone();
        for _ in 0..4 {
            let h = at.CurrentNativeWindowHandle().ok()?;
            if !h.is_invalid() {
                return Some(h);
            }
            at = walker.GetParentElement(&at).ok()?;
        }
    }
    None
}
fn send(h: HWND, message: u32, w: usize, l: isize) -> Option<isize> {
    let mut answer = 0;
    let sent = unsafe {
        SendMessageTimeoutW(
            h,
            message,
            WPARAM(w),
            LPARAM(l),
            SMTO_ABORTIFHUNG,
            ANSWER.as_millis() as u32,
            Some(&mut answer),
        )
    };
    (sent.0 != 0).then_some(answer as isize)
}
/// Tells the app of what was chosen, as the control does when a person
/// chooses. Nobody waits for more than the message itself.
fn tell(h: HWND, code: usize) {
    unsafe {
        let id = GetDlgCtrlID(h) as usize & 0xffff;
        if let Ok(parent) = GetParent(h) {
            send(parent, WM_COMMAND, code << 16 | id, h.0 as isize);
        }
    }
}
/// Chooses a row or a tab, and lets the app know.
pub fn choose(
    uia: &IUIAutomation,
    el: &IUIAutomationElement,
    select: impl FnOnce() -> windows::core::Result<()>,
) -> windows::core::Result<()> {
    let Some(h) = host(uia, el) else {
        return select();
    };
    let class = class(h).to_uppercase();
    let style = unsafe { GetWindowLongW(h, GWL_STYLE) } as u32;
    if class.contains("TABCONTROL") {
        if style & TCS_BUTTONS != 0 {
            // Here nothing but a click tells the app.
            return Err(E_NOTIMPL.into());
        }
        let before = send(h, TCM_GETCURSEL, 0, 0);
        select()?;
        if let Some((before, now)) = before.zip(send(h, TCM_GETCURSEL, 0, 0)) {
            // Moving the keyboard's place among the tabs does what a click
            // does, and tells of it. It has to be a move.
            if before >= 0 && now >= 0 && before != now {
                send(h, TCM_SETCURSEL, before as usize, 0);
                send(h, TCM_SETCURFOCUS, now as usize, 0);
            }
        }
        return Ok(());
    }
    select()?;
    if class.contains("COMBO") {
        if let Some(picker) = picker(h) {
            tell(picker, CBN_SELCHANGE as usize);
        }
    } else if class.contains("LISTBOX") && style & LBS_NOTIFY as u32 != 0 {
        tell(h, LBN_SELCHANGE as usize);
    }
    Ok(())
}
/// The picker an open list belongs to. The list hangs from the desktop, so
/// its picker is the one that names it.
fn picker(list: HWND) -> Option<HWND> {
    struct Look(HWND, Option<HWND>);
    unsafe extern "system" fn child(h: HWND, l: LPARAM) -> windows::core::BOOL {
        let look = &mut *(l.0 as *mut Look);
        let mut about = COMBOBOXINFO {
            cbSize: size_of::<COMBOBOXINFO>() as u32,
            ..Default::default()
        };
        if class(h).to_uppercase().contains("COMBOBOX")
            && GetComboBoxInfo(h, &mut about).is_ok()
            && about.hwndList == look.0
        {
            look.1 = Some(h);
        }
        look.1.is_none().into()
    }
    unsafe extern "system" fn window(h: HWND, l: LPARAM) -> windows::core::BOOL {
        let _ = EnumChildWindows(Some(h), Some(child), l);
        (*(l.0 as *const Look)).1.is_none().into()
    }
    let mut look = Look(list, None);
    unsafe {
        let thread = GetWindowThreadProcessId(list, None);
        let _ = EnumThreadWindows(thread, Some(window), LPARAM(&raw mut look as isize));
    }
    look.1
}
