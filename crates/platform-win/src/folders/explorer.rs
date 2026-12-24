//! Reads where an Explorer window is and what is selected in it, from the
//! list of folder windows that Windows keeps.
use super::{
    rules::{Look, Place},
    *,
};
use windows::{
    core::{Interface, Result},
    Win32::System::{Ole::READYSTATE_COMPLETE, SystemServices::SFGAO_FLAGS, Variant::VARIANT},
};

/// Once Explorer says that it is done, its list has to stand still for this
/// long. A file it was asked to select is selected by then.
const STILL: Duration = Duration::from_millis(50);

/// One Explorer window, or one tab of it, as far as it has been found.
pub struct Reader {
    window: HWND,
    tab: Option<HWND>,
    list: Option<IShellWindows>,
    found: Option<(IWebBrowser2, IShellBrowser)>,
    /// How many files were listed at the last look, and since when.
    count: Option<(i32, Instant)>,
}
impl Reader {
    pub fn new(window: HWND, tab: Option<HWND>) -> Self {
        Self {
            window,
            tab,
            list: None,
            found: None,
            count: None,
        }
    }
    /// Anything that cannot be read yet is still being made: Explorer lists
    /// a window before it has a folder.
    pub fn look(&mut self) -> Look {
        self.read().unwrap_or(Look::Soon)
    }
    fn read(&mut self) -> Result<Look> {
        if self.found.is_none() {
            self.found = self.find()?;
        }
        let Some((browser, shell)) = &self.found else {
            return Ok(Look::Soon);
        };
        let view: IFolderView2 = unsafe { shell.QueryActiveShellView()? }.cast()?;
        let Some(place) = place_of(&view)? else {
            return Ok(Look::Other);
        };
        // Windows may make a window ahead of time and keep it hidden. It
        // waits at Home until someone needs it.
        if place == Place::Home && !unsafe { IsWindowVisible(self.window) }.as_bool() {
            return Ok(Look::Soon);
        }
        let count = unsafe { view.ItemCount(SVGIO_ALLVIEW)? };
        let since = match self.count {
            Some((last, since)) if last == count => since,
            _ => Instant::now(),
        };
        self.count = Some((count, since));
        let done = unsafe { browser.ReadyState() }.is_ok_and(|s| s == READYSTATE_COMPLETE);
        Ok(Look::At {
            place,
            chosen: chosen_in(&view),
            full: done && since.elapsed() >= STILL,
        })
    }
    fn find(&mut self) -> Result<Option<(IWebBrowser2, IShellBrowser)>> {
        if self.list.is_none() {
            self.list = Some(unsafe { CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)? });
        }
        let list = self.list.as_ref().unwrap();
        let mut others = vec![];
        for i in (0..unsafe { list.Count()? }).rev() {
            let Ok(entry) = (unsafe { list.Item(&VARIANT::from(i)) }) else {
                continue;
            };
            let Ok(browser) = entry.cast::<IWebBrowser2>() else {
                continue;
            };
            if !unsafe { browser.HWND() }.is_ok_and(|h| h.0 == self.window.0 as isize) {
                continue;
            }
            let shell: IShellBrowser = unsafe {
                browser
                    .cast::<IServiceProvider>()?
                    .QueryService(&SID_STopLevelBrowser)?
            };
            // Each tab is an entry of its own, with the same window.
            if self
                .tab
                .is_none_or(|t| unsafe { shell.GetWindow() }.is_ok_and(|h| h == t))
            {
                return Ok(Some((browser, shell)));
            }
            others.push((browser, shell))
        }
        // A window with one tab has one entry, whatever that says of itself.
        let one = others.len() == 1 && source::tabs(self.window, source::TAB).len() == 1;
        Ok(others.pop().filter(|_| one))
    }
}
/// Whether a tab of this window shows the Control Panel. Every tab counts, as
/// it is not said which of them is in front.
pub fn shows_settings(window: HWND) -> Result<bool> {
    let list: IShellWindows = unsafe { CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)? };
    let mut known = false;
    for i in 0..unsafe { list.Count()? } {
        let Ok(entry) = (unsafe { list.Item(&VARIANT::from(i)) }) else {
            continue;
        };
        let Ok(browser) = entry.cast::<IWebBrowser2>() else {
            continue;
        };
        if !unsafe { browser.HWND() }.is_ok_and(|h| h.0 == window.0 as isize) {
            continue;
        }
        known = true;
        let name = unsafe {
            let shell: IShellBrowser = browser
                .cast::<IServiceProvider>()?
                .QueryService(&SID_STopLevelBrowser)?;
            let view: IFolderView2 = shell.QueryActiveShellView()?.cast()?;
            let folder: IPersistFolder2 = view.GetFolder()?;
            let ids = folder.GetCurFolder()?;
            let item = SHCreateItemFromIDList::<IShellItem>(ids);
            CoTaskMemFree(Some(ids.cast()));
            discovery::take(item?.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING)?)
        };
        if rules::settings(&name) {
            return Ok(true);
        }
    }
    // A window that is on no list yet could be showing anything.
    Ok(!known)
}
fn place_of(view: &IFolderView2) -> Result<Option<Place>> {
    unsafe {
        let folder: IPersistFolder2 = view.GetFolder()?;
        let list = folder.GetCurFolder()?;
        let item = SHCreateItemFromIDList::<IShellItem>(list);
        CoTaskMemFree(Some(list.cast()));
        let item = item?;
        let ask = SFGAO_FLAGS(0x6040_0000);
        let attributes = item.GetAttributes(ask)?.0;
        let name = discovery::take(item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING)?);
        let path = path_of(&item);
        Ok(rules::place(&name, attributes, path.as_deref()))
    }
}
#[test]
#[ignore = "Asks this PC's Explorer. Nothing is shown"]
fn a_window_on_no_list_could_show_settings() {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.unwrap();
    for _ in 0..5 {
        let start = Instant::now();
        assert!(super::shows_settings(HWND(1 as _)));
        println!("asked every window in {:?}", start.elapsed());
    }
}
fn path_of(item: &IShellItem) -> Option<String> {
    unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }
        .ok()
        .map(discovery::take)
}
fn chosen_in(view: &IFolderView2) -> Option<PathBuf> {
    unsafe {
        let all = view.GetSelection(false).ok()?;
        let first = all.GetItemAt(0).ok()?;
        path_of(&first).map(PathBuf::from)
    }
}
