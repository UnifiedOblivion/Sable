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

/// Explorer can select the files one at a time as the list fills up.
const STILL: Duration = Duration::from_millis(50);
/// Reading each path takes two calls to the shell. Leave the whole selection
/// with Explorer if there are too many, or the calls are taking too long.
const MOST: i32 = 256;
const READ_SELECTION: Duration = Duration::from_millis(200);

/// One Explorer window, or one tab of it, as far as it has been found.
pub struct Reader {
    window: HWND,
    tab: Option<HWND>,
    list: Option<IShellWindows>,
    found: Option<(IWebBrowser2, IShellBrowser)>,
    /// How many files were listed and selected at the last look, and since when.
    count: Option<(i32, i32, Instant)>,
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
        let selected = unsafe { view.ItemCount(SVGIO_SELECTION)? };
        let since = match self.count {
            Some((last, marked, since)) if last == count && marked == selected => since,
            _ => Instant::now(),
        };
        self.count = Some((count, selected, since));
        let still = since.elapsed() >= STILL;
        if selected > 0 && !still {
            return Ok(Look::Soon);
        }
        let Some(chosen) = chosen_in(&view, selected) else {
            return Ok(Look::Other);
        };
        let done = unsafe { browser.ReadyState() }.is_ok_and(|s| s == READYSTATE_COMPLETE);
        Ok(Look::At {
            place,
            chosen,
            full: done && still,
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
fn chosen_in(view: &IFolderView2, selected: i32) -> Option<Vec<PathBuf>> {
    let by = Instant::now() + READ_SELECTION;
    selection(selected, by, || unsafe {
        let all = view.GetSelection(false).ok()?;
        if Instant::now() >= by {
            return None;
        }
        let count = all.GetCount().ok()?;
        Some((count, move |i| {
            let item = all.GetItemAt(i).ok()?;
            if Instant::now() >= by {
                return None;
            }
            path_of(&item).map(PathBuf::from)
        }))
    })
}

/// Only a known empty selection means "open the folder". If the list has
/// changed since it was counted, or any one item is missing, give it back.
fn selection<F: FnMut(u32) -> Option<PathBuf>>(
    selected: i32,
    by: Instant,
    items: impl FnOnce() -> Option<(u32, F)>,
) -> Option<Vec<PathBuf>> {
    if selected == 0 {
        return Some(vec![]);
    }
    if !(1..=MOST).contains(&selected) {
        return None;
    }
    let (count, mut item) = items()?;
    if count != selected as u32 {
        return None;
    }
    let mut chosen = Vec::with_capacity(count as usize);
    for i in 0..count {
        if Instant::now() >= by {
            return None;
        }
        let path = item(i)?;
        // A stream cannot be named as a file in Sable's selection.
        if !path.is_absolute() || path.file_name()?.to_str()?.contains(':') {
            return None;
        }
        chosen.push(path);
    }
    (Instant::now() < by).then_some(chosen)
}

#[test]
fn only_a_complete_selection_is_read() {
    let by = Instant::now() + Duration::from_secs(5);
    let files = [r"C:\a\one", r"C:\a\two", r"C:\a\three"].map(PathBuf::from);
    let item = |i: u32| files.get(i as usize).cloned();
    assert_eq!(selection(3, by, || Some((3, item))).unwrap(), files);
    // A missing middle item, a changing count and a failed call are not
    // the same as an empty selection.
    let missing = |i| if i == 1 { None } else { item(i) };
    assert_eq!(selection(3, by, || Some((3, missing))), None);
    assert_eq!(selection(3, by, || Some((2, item))), None);
    assert_eq!(
        selection::<fn(u32) -> Option<PathBuf>>(3, by, || None),
        None
    );
    assert_eq!(selection(1, by, || Some((1, |_| Some("".into())))), None);
}

#[test]
fn large_or_slow_selections_stay_in_explorer() {
    let by = Instant::now() + Duration::from_secs(5);
    type Item = fn(u32) -> Option<PathBuf>;
    let never = || -> Option<(u32, Item)> { panic!("should not ask Explorer for the items") };
    assert_eq!(selection(0, by, never), Some(vec![]));
    assert_eq!(selection(-1, by, never), None);
    assert_eq!(selection(MOST + 1, by, never), None);
    let slow = || -> Option<(u32, Item)> {
        Some((1, |_| panic!("asked for another item after the deadline")))
    };
    assert_eq!(selection(1, Instant::now(), slow), None);
}
