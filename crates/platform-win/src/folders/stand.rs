//! "Show in folder" from another program, with the file selected.
//!
//! The program asks Windows to open a folder and select a file in it. Windows
//! starts the file manager with the folder alone, then waits up to twenty
//! seconds for a folder window that will take the selection. Only Explorer
//! ever puts one in that list, so the file is lost and the program is told
//! that it failed.
//!
//! When a window of the file manager has just opened, an entry for its folder
//! is put in the list for a moment. If a program is waiting, Windows hands
//! the file over within some ten milliseconds, and the file manager is
//! started again with the file. If nobody is, nothing happens.
use super::*;
use std::{
    cell::RefCell,
    ffi::c_void,
    rc::Rc,
    sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
};
use windows::{
    core::{implement, IUnknown, Interface, Ref, Result, BOOL, BSTR, GUID, HRESULT},
    Win32::{
        System::{Ole::*, Variant::*},
        UI::Controls::LPFNSVADDPROPSHEETPAGE,
    },
};

/// How long the entry is in the list. A waiting program finds it within some
/// 40 ms; the rest is room for a busy PC.
const LISTED: Duration = Duration::from_millis(1200);

/// The files handed over, in order.
type Heard = Rc<RefCell<Vec<PathBuf>>>;
/// What Windows takes for a folder window: a browser, its document and its
/// view in one. Only the calls it makes to select a file are answered.
#[implement(IWebBrowserApp, IServiceProvider, IShellView)]
struct Entry {
    window: HWND,
    folder: List,
    heard: Heard,
}
/// A shell id list, freed with its owner.
struct List(*mut ITEMIDLIST);
impl List {
    fn of(path: &Path) -> Option<Self> {
        let mut list = std::ptr::null_mut();
        let name = HSTRING::from(path);
        unsafe { SHParseDisplayName(&name, None, &mut list, 0, None).ok()? };
        (!list.is_null()).then_some(Self(list))
    }
    /// The same folder as Chromium asks for it, and with it Chrome, Edge and
    /// every Electron app: read by the desktop, with a `\` at the end. The
    /// two lists differ, and Windows does not take one for the other.
    fn by_desktop(path: &Path) -> Option<Self> {
        let mut list = std::ptr::null_mut();
        let name = path.to_string_lossy();
        let name = HSTRING::from(format!("{}\\", name.trim_end_matches('\\')));
        unsafe {
            SHGetDesktopFolder()
                .ok()?
                .ParseDisplayName(
                    HWND::default(),
                    None,
                    &name,
                    None,
                    &mut list,
                    std::ptr::null_mut(),
                )
                .ok()?
        };
        (!list.is_null()).then_some(Self(list))
    }
    fn variant(&self) -> Result<VARIANT> {
        unsafe { InitVariantFromBuffer(self.0.cast(), ILGetSize(Some(self.0))) }
    }
}
impl Drop for List {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.cast())) }
    }
}
fn no<T>() -> Result<T> {
    Err(E_NOTIMPL.into())
}
impl Entry_Impl {
    fn me(&self) -> Result<IDispatch> {
        use windows::core::IUnknownImpl;
        self.to_interface::<IWebBrowserApp>().cast()
    }
}
#[rustfmt::skip]
impl IDispatch_Impl for Entry_Impl {
    fn GetTypeInfoCount(&self) -> Result<u32> { Ok(0) }
    fn GetTypeInfo(&self, _: u32, _: u32) -> Result<ITypeInfo> { no() }
    fn GetIDsOfNames(&self, _: *const GUID, _: *const PCWSTR, _: u32, _: u32, _: *mut i32) -> Result<()> { no() }
    fn Invoke(&self, _: i32, _: *const GUID, _: u32, _: DISPATCH_FLAGS, _: *const DISPPARAMS, _: *mut VARIANT, _: *mut EXCEPINFO, _: *mut u32) -> Result<()> { no() }
}
#[rustfmt::skip]
impl IWebBrowser_Impl for Entry_Impl {
    fn GoBack(&self) -> Result<()> { no() }
    fn GoForward(&self) -> Result<()> { no() }
    fn GoHome(&self) -> Result<()> { no() }
    fn GoSearch(&self) -> Result<()> { no() }
    fn Navigate(&self, _: &BSTR, _: *const VARIANT, _: *const VARIANT, _: *const VARIANT, _: *const VARIANT) -> Result<()> { no() }
    fn Refresh(&self) -> Result<()> { no() }
    fn Refresh2(&self, _: *const VARIANT) -> Result<()> { no() }
    fn Stop(&self) -> Result<()> { no() }
    fn Application(&self) -> Result<IDispatch> { no() }
    fn Parent(&self) -> Result<IDispatch> { no() }
    fn Container(&self) -> Result<IDispatch> { no() }
    fn Document(&self) -> Result<IDispatch> { self.me() }
    fn TopLevelContainer(&self) -> Result<VARIANT_BOOL> { no() }
    fn Type(&self) -> Result<BSTR> { no() }
    fn Left(&self) -> Result<i32> { no() }
    fn SetLeft(&self, _: i32) -> Result<()> { no() }
    fn Top(&self) -> Result<i32> { no() }
    fn SetTop(&self, _: i32) -> Result<()> { no() }
    fn Width(&self) -> Result<i32> { no() }
    fn SetWidth(&self, _: i32) -> Result<()> { no() }
    fn Height(&self) -> Result<i32> { no() }
    fn SetHeight(&self, _: i32) -> Result<()> { no() }
    fn LocationName(&self) -> Result<BSTR> { no() }
    fn LocationURL(&self) -> Result<BSTR> { no() }
    fn Busy(&self) -> Result<VARIANT_BOOL> { Ok(VARIANT_FALSE) }
}
#[rustfmt::skip]
impl IWebBrowserApp_Impl for Entry_Impl {
    fn Quit(&self) -> Result<()> { no() }
    fn ClientToWindow(&self, _: *mut i32, _: *mut i32) -> Result<()> { no() }
    fn PutProperty(&self, _: &BSTR, _: &VARIANT) -> Result<()> { no() }
    fn GetProperty(&self, _: &BSTR) -> Result<VARIANT> { no() }
    fn Name(&self) -> Result<BSTR> { no() }
    fn HWND(&self) -> Result<SHANDLE_PTR> { Ok(SHANDLE_PTR(self.window.0 as isize)) }
    fn FullName(&self) -> Result<BSTR> { no() }
    fn Path(&self) -> Result<BSTR> { no() }
    fn Visible(&self) -> Result<VARIANT_BOOL> { Ok(VARIANT_TRUE) }
    fn SetVisible(&self, _: VARIANT_BOOL) -> Result<()> { no() }
    fn StatusBar(&self) -> Result<VARIANT_BOOL> { no() }
    fn SetStatusBar(&self, _: VARIANT_BOOL) -> Result<()> { no() }
    fn StatusText(&self) -> Result<BSTR> { no() }
    fn SetStatusText(&self, _: &BSTR) -> Result<()> { no() }
    fn ToolBar(&self) -> Result<i32> { no() }
    fn SetToolBar(&self, _: i32) -> Result<()> { no() }
    fn MenuBar(&self) -> Result<VARIANT_BOOL> { no() }
    fn SetMenuBar(&self, _: VARIANT_BOOL) -> Result<()> { no() }
    fn FullScreen(&self) -> Result<VARIANT_BOOL> { no() }
    fn SetFullScreen(&self, _: VARIANT_BOOL) -> Result<()> { no() }
}
impl IServiceProvider_Impl for Entry_Impl {
    fn QueryService(&self, _: *const GUID, riid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        use windows::core::IUnknownImpl;
        let me: IUnknown = self.to_interface::<IShellView>().cast()?;
        unsafe { me.query(riid, out).ok() }
    }
}
impl IOleWindow_Impl for Entry_Impl {
    fn GetWindow(&self) -> Result<HWND> {
        Ok(self.window)
    }
    fn ContextSensitiveHelp(&self, _: BOOL) -> Result<()> {
        no()
    }
}
#[rustfmt::skip]
impl IShellView_Impl for Entry_Impl {
    fn TranslateAccelerator(&self, _: *const MSG) -> HRESULT { S_FALSE }
    fn EnableModeless(&self, _: BOOL) -> Result<()> { Ok(()) }
    fn UIActivate(&self, _: u32) -> Result<()> { Ok(()) }
    fn Refresh(&self) -> Result<()> { Ok(()) }
    fn CreateViewWindow(&self, _: Ref<IShellView>, _: *const FOLDERSETTINGS, _: Ref<IShellBrowser>, _: *const RECT) -> Result<HWND> { no() }
    fn DestroyViewWindow(&self) -> Result<()> { no() }
    fn GetCurrentInfo(&self) -> Result<FOLDERSETTINGS> { no() }
    fn AddPropertySheetPages(&self, _: u32, _: LPFNSVADDPROPSHEETPAGE, _: LPARAM) -> Result<()> { no() }
    fn SaveViewState(&self) -> Result<()> { Ok(()) }
    fn SelectItem(&self, child: *const ITEMIDLIST, flags: u32) -> Result<()> {
        if !child.is_null() && flags & SVSI_SELECT.0 as u32 != 0 {
            self.heard.borrow_mut().extend(child_of(&self.folder, child))
        }
        Ok(())
    }
    fn GetItemObject(&self, _: &_SVGIO, _: *const GUID, _: *mut *mut c_void) -> Result<()> { no() }
}
fn child_of(folder: &List, child: *const ITEMIDLIST) -> Option<PathBuf> {
    unsafe {
        let whole = List(ILCombine(Some(folder.0), Some(child)));
        let name = SHGetNameFromIDList(whole.0, SIGDN_FILESYSPATH).ok()?;
        Some(PathBuf::from(discovery::take(name)))
    }
}

/// The entry while it is in Windows' list.
struct Listed {
    windows: IShellWindows,
    cookies: [i32; 2],
}
impl Listed {
    /// The place has to be known from the first moment: a waiting program
    /// looks once, when an entry arrives, and not again when it moves.
    ///
    /// Entries are not written down for the next start, to be taken out if
    /// Sable is ended from outside in between: that gap is a few microseconds
    /// wide, and the entry goes with Explorer.
    fn new(folder: List, window: HWND, heard: &Heard) -> Result<Self> {
        unsafe {
            let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
            let place = folder.variant()?;
            let thread = GetWindowThreadProcessId(window, None) as i32;
            let pending =
                windows.RegisterPending(thread, &place, &VARIANT::default(), SWC_BROWSER)?;
            let mut listed = Self {
                windows,
                cookies: [pending; 2],
            };
            let entry: IWebBrowserApp = Entry {
                window,
                folder,
                heard: heard.clone(),
            }
            .into();
            let entry: IDispatch = entry.cast()?;
            listed.cookies[1] = listed
                .windows
                .Register(&entry, window.0 as i32, SWC_BROWSER)?;
            Ok(listed)
        }
    }
}
impl Drop for Listed {
    fn drop(&mut self) {
        let [pending, entry] = self.cookies;
        unsafe {
            let _ = self.windows.Revoke(entry);
            // One that was never joined to its entry would make every later
            // "Show in folder" for this folder wait for nothing.
            if pending != entry {
                let _ = self.windows.Revoke(pending);
            }
        }
    }
}
/// The file a waiting program wants selected in this folder, if there is one.
pub fn asked_for(folder: &Path, window: HWND, stopped: &AtomicBool) -> Option<PathBuf> {
    let all = all_asked_for(folder, window, stopped, Duration::ZERO);
    all.into_iter().next()
}
/// Every file it wants selected: they come one by one, and the last is known
/// by nothing coming for as long as `more`. `window` is the file manager's:
/// Windows brings it to the front. The entry is out of the list again before
/// this returns, and soon after `stopped`.
fn all_asked_for(
    folder: &Path,
    window: HWND,
    stopped: &AtomicBool,
    more: Duration,
) -> Vec<PathBuf> {
    let heard = Heard::default();
    let _listed: Vec<Listed> = [List::of(folder), List::by_desktop(folder)]
        .into_iter()
        .flatten()
        .filter_map(|list| Listed::new(list, window, &heard).ok())
        .collect();
    let end = Instant::now() + LISTED;
    let (mut known, mut last) = (0, Instant::now());
    while !stopped.load(SeqCst) && Instant::now() < end {
        let count = heard.borrow().len();
        if count > known {
            (known, last) = (count, Instant::now())
        }
        if known > 0 && last.elapsed() >= more {
            break;
        }
        wait(if known > 0 { 10 } else { 50 });
        pump()
    }
    heard.take()
}

/// Programs that asked for a file in a folder which Sable has just opened.
#[derive(Default)]
pub struct Waiting(Arc<Looks>);
#[derive(Default)]
struct Looks {
    stopped: AtomicBool,
    now: AtomicU32,
}
/// How long after one file the next may come.
const MORE: Duration = Duration::from_millis(60);
impl Waiting {
    /// Returns at once. `then` gets the names a program waits to have
    /// selected in the folder that `window` shows, if there is one.
    pub fn look(
        &self,
        folder: &Path,
        window: isize,
        then: impl FnOnce(Vec<OsString>) + Send + 'static,
    ) {
        /// Counted until the thread is done, however it ends.
        struct Look(Arc<Looks>);
        impl Drop for Look {
            fn drop(&mut self) {
                self.0.now.fetch_sub(1, SeqCst);
            }
        }
        self.0.now.fetch_add(1, SeqCst);
        let (look, folder) = (Look(self.0.clone()), folder.to_path_buf());
        apart(move || {
            let files = all_asked_for(&folder, handle(window), &look.0.stopped, MORE);
            let names = files.iter().filter_map(|f| f.file_name());
            let names: Vec<_> = names.map(OsString::from).collect();
            if !names.is_empty() {
                then(names)
            }
        });
    }
    /// Take every entry out of Windows' list, and put none in any more. One
    /// that is left behind would hold up every later "Show in folder" for
    /// that folder. An Explorer that hangs is not waited for.
    pub fn end(&self) {
        self.0.stopped.store(true, SeqCst);
        let end = Instant::now() + Duration::from_millis(500);
        while self.0.now.load(SeqCst) > 0 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5))
        }
    }
}
fn pump() {
    let mut msg = MSG::default();
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    /// Ask for a file as a program does, once the folder is in the list. If
    /// it never gets there this gives up, so nothing is ever started.
    fn ask(folder: List, file: &Path) -> Option<bool> {
        ask_for(folder, &[file.to_path_buf()])
    }
    fn ask_for(folder: List, files: &[PathBuf]) -> Option<bool> {
        let files: Vec<_> = files.iter().filter_map(|f| List::of(f)).collect();
        let end = Instant::now() + Duration::from_secs(2);
        unsafe {
            let list: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
            let (place, root, mut window) = (folder.variant().ok()?, VARIANT::default(), 0);
            while window == 0 && Instant::now() < end {
                let how = SWFO_NEEDDISPATCH;
                let _ = list.FindWindowSW(&place, &root, SWC_BROWSER, &mut window, how);
                std::thread::sleep(Duration::from_millis(5));
            }
            let files: Vec<_> = files.iter().map(|f| f.0.cast_const()).collect();
            (window != 0).then(|| SHOpenFolderAndSelectItems(folder.0, Some(&files), 0).is_ok())
        }
    }
    #[test]
    #[ignore = "Asks this PC's Explorer. Nothing is shown"]
    fn a_waiting_program_hands_over_its_file() {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap() };
        let dir = std::env::temp_dir().join(format!("sable-stand-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("näme with space.txt");
        std::fs::write(&file, "").unwrap();
        let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let window = Window(unsafe {
            let class = windows::core::w!("STATIC");
            CreateWindowExW(
                style, class, None, WS_POPUP, 0, 0, 0, 0, None, None, None, None,
            )
            .unwrap()
        });
        for way in [List::of, List::by_desktop] {
            let (tell, told) = mpsc::channel();
            let (folder, wanted) = (dir.clone(), file.clone());
            apart(move || {
                tell.send(way(&folder).and_then(|l| ask(l, &wanted)))
                    .unwrap()
            });
            let start = Instant::now();
            let go = AtomicBool::new(false);
            assert_eq!(asked_for(&dir, window.0, &go), Some(file.clone()));
            println!("handed over in {:?}", start.elapsed());
            assert_eq!(told.recv().unwrap(), Some(true));
        }
        // Several at once, as for Sable itself.
        let others = ["b.txt", "c.txt"].map(|name| dir.join(name));
        others.iter().for_each(|f| std::fs::write(f, "").unwrap());
        let waiting = Waiting::default();
        let (tell, told) = mpsc::channel();
        waiting.look(&dir, window.0 .0 as isize, move |names| {
            tell.send(names).unwrap()
        });
        let (folder, all) = (
            dir.clone(),
            [file.clone(), others[0].clone(), others[1].clone()],
        );
        assert!(apart(move || {
            let folder = List::of(&folder).unwrap();
            assert_eq!(ask_for(folder, &all), Some(true));
        }));
        let start = Instant::now();
        let names = loop {
            // The entry's calls come to its own thread, and Explorer asks
            // the window on this one.
            pump();
            match told.try_recv() {
                Ok(names) => break names,
                Err(_) => assert!(start.elapsed() < Duration::from_secs(3)),
            }
            wait(5)
        };
        assert_eq!(names, ["näme with space.txt", "b.txt", "c.txt"]);
        waiting.end();
        // Told to stop, it does not wait its time out.
        let start = Instant::now();
        assert_eq!(asked_for(&dir, window.0, &AtomicBool::new(true)), None);
        assert!(start.elapsed() < LISTED / 2);
        // The list is as it was: nobody finds the folder any more.
        let (_, start) = (window, Instant::now());
        assert_eq!(ask(List::of(&dir).unwrap(), &file), None);
        assert!(start.elapsed() >= Duration::from_secs(2));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
