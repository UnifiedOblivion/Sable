//! The Shell message supplies completed drops. OLE also gives us drag-over
//! feedback. Copy the paths before releasing the source's storage medium.
use super::*;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
};
use windows::{
    core::{implement, Ref},
    Win32::{
        System::{Ole::*, SystemServices::MODIFIERKEYS_FLAGS},
        UI::Shell::*,
    },
};
type Files = (i32, Vec<PathBuf>);
/// `wparam` of `PIN_OVER` and `PIN_DROP` when the files are over, or were
/// let go on, the Recycle Bin's tile.
pub const BIN: usize = 2;
/// `wparam` of `PIN_OVER` when the Dock takes nothing of what is held over
/// it: it is no file, the bin will not have it, or no pin is free.
pub const NOT_FILES: usize = 3;
pub const NOT_BIN: usize = 4;
pub const NO_ROOM: usize = 5;
thread_local! {
    /// Every place on the Dock is taken.
    static FULL: Cell<bool> = const { Cell::new(false) };
    static DROPS:RefCell<VecDeque<Files>>=const{RefCell::new(VecDeque::new())};
    /// Files let go on the Recycle Bin's tile, one drop at a time.
    static BIN_DROPS: RefCell<VecDeque<Vec<PathBuf>>> = const { RefCell::new(VecDeque::new()) };
    /// Where each Dock shows the Recycle Bin, on the screen, by window.
    static BINS: RefCell<Vec<(isize, RECT)>> = const { RefCell::new(Vec::new()) };
    /// Files let go on a Notch for the Shelf, one drop at a time.
    static SHELF_DROPS: RefCell<VecDeque<Vec<PathBuf>>> = const { RefCell::new(VecDeque::new()) };
    /// The shell is dragging something off its own Shelf. A Notch takes
    /// nothing back while that lasts.
    static OUTBOUND: Cell<bool> = const { Cell::new(false) };
}
pub fn take_shelf() -> Option<Vec<PathBuf>> {
    SHELF_DROPS.with_borrow_mut(|q| q.pop_front())
}
/// Say that a drag out of the Shelf has begun, or ended.
pub fn set_outbound(on: bool) {
    OUTBOUND.set(on)
}
/// The dragged paths the Shelf may point at: none on the excluded drive.
pub fn shelf_paths(dragged: Vec<PathBuf>) -> Vec<PathBuf> {
    dragged.into_iter().filter(|p| files::allowed(p)).collect()
}
/// What a drag may do on a Notch. The Shelf points at a file where it is,
/// so the source keeps it: a copy to the source, or a link where the source
/// allows nothing else.
fn shelf_effect(valid: bool, allowed: u32) -> DROPEFFECT {
    if !valid {
        DROPEFFECT_NONE
    } else if allowed & DROPEFFECT_COPY.0 != 0 {
        DROPEFFECT_COPY
    } else {
        DROPEFFECT(allowed & DROPEFFECT_LINK.0)
    }
}
pub fn take() -> Option<Files> {
    DROPS.with_borrow_mut(|q| q.pop_front())
}
pub fn take_bin() -> Option<Vec<PathBuf>> {
    BIN_DROPS.with_borrow_mut(|q| q.pop_front())
}
/// Say whether the Dock has room for another pin.
pub fn set_full(full: bool) {
    FULL.set(full)
}
/// Say where a Dock shows the Recycle Bin, or that it shows none.
pub fn set_bin(win: HWND, rect: Option<RECT>) {
    BINS.with_borrow_mut(|bins| {
        bins.retain(|b| b.0 != win.0 as isize);
        if let Some(rect) = rect {
            bins.push((win.0 as isize, rect))
        }
    })
}
fn over_bin(win: HWND, x: i32, y: i32) -> bool {
    BINS.with_borrow(|bins| {
        bins.iter().any(|(w, r)| {
            *w == win.0 as isize && (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)
        })
    })
}
/// None where one of them cannot be read or is no full path: whoever hears
/// that its files were taken may remove every one it has named.
fn paths(h: HDROP) -> Option<Vec<PathBuf>> {
    unsafe {
        (0..DragQueryFileW(h, u32::MAX, None))
            .map(|i| {
                let n = DragQueryFileW(h, i, None);
                if !(1..=32767).contains(&n) {
                    return None;
                }
                let mut buf = vec![0; n as usize + 1];
                let read = DragQueryFileW(h, i, Some(&mut buf));
                let path = PathBuf::from(std::ffi::OsString::from_wide(&buf[..n as usize]));
                Some(path).filter(|p| read == n && p.is_absolute())
            })
            .collect()
    }
}
pub fn legacy(w: WPARAM) -> Files {
    unsafe {
        let h = HDROP(w.0 as _);
        let mut p = POINT::default();
        let _ = DragQueryPoint(h, &mut p);
        let files = paths(h).unwrap_or_default();
        DragFinish(h);
        (p.x, files)
    }
}
fn format() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP.0,
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
        ..Default::default()
    }
}
/// Its queues are those of the thread of the window. Windows calls it there
/// for another program only if it says that it is not agile.
#[implement(IDropTarget, Agile = false)]
struct Target {
    win: HWND,
    valid: Cell<bool>,
    /// Every dragged path may be offered to the Recycle Bin: none is on
    /// the excluded drive, and none is a drive itself.
    binnable: Cell<bool>,
    /// Where it was when the person was last told what a drop would do, and
    /// whether that was the bin. None where that is nothing.
    shown: Cell<Option<(bool, POINTL)>>,
}
impl Target {
    fn of(win: HWND) -> IDropTarget {
        Self {
            win,
            valid: Cell::new(false),
            binnable: Cell::new(false),
            shown: Cell::new(None),
        }
        .into()
    }
}
/// What a drag may do at a point of the Dock. Over the bin's tile it is a
/// move to the bin or nothing at all: files that may not go there are
/// refused, never pinned instead. Elsewhere it is a pin.
fn effect_at(valid: bool, bin: bool, binnable: bool, allowed: u32) -> DROPEFFECT {
    if !valid {
        DROPEFFECT_NONE
    } else if bin {
        DROPEFFECT(if binnable {
            allowed & DROPEFFECT_MOVE.0
        } else {
            0
        })
    } else if allowed & DROPEFFECT_LINK.0 != 0 {
        DROPEFFECT_LINK
    } else {
        DROPEFFECT(allowed & DROPEFFECT_COPY.0)
    }
}
impl Target_Impl {
    fn over(&self, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            let bin = over_bin(self.win, pt.x, pt.y);
            let full = FULL.get() && !bin && self.valid.get();
            *effect = if full {
                DROPEFFECT_NONE
            } else {
                effect_at(self.valid.get(), bin, self.binnable.get(), (*effect).0)
            };
            let shown = (*effect != DROPEFFECT_NONE).then_some((bin, *pt));
            self.shown.set(shown);
            let what = match (*effect == DROPEFFECT_NONE, bin) {
                (false, true) => BIN,
                (false, false) => 1,
                _ if full => NO_ROOM,
                (true, true) if self.valid.get() => NOT_BIN,
                _ => NOT_FILES,
            };
            PostMessageW(
                Some(self.win),
                native::PIN_OVER,
                WPARAM(what),
                LPARAM(pt.x as isize),
            )
        }
    }
    /// The dragged paths. The source keeps its storage: this is a copy. None
    /// where one of them cannot be used, and an empty list where the source
    /// names none, which it may still do at the drop.
    fn files(data: &IDataObject) -> Option<Vec<PathBuf>> {
        unsafe {
            let Ok(mut medium) = data.GetData(&format()) else {
                return Some(vec![]);
            };
            let files = if medium.tymed == TYMED_HGLOBAL.0 as u32 {
                paths(HDROP(medium.u.hGlobal.0))
            } else {
                Some(vec![])
            };
            ReleaseStgMedium(&mut medium);
            files
        }
    }
}
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        // Decided once as the drag arrives, from the names alone. No disk
        // is read while the pointer moves.
        let has_files = |d: &&IDataObject| unsafe { d.QueryGetData(&format()).is_ok() };
        let files = data.as_ref().filter(has_files).and_then(Self::files);
        self.valid.set(files.is_some());
        self.binnable
            .set(files.is_some_and(|f| recycle::offered(&f)));
        self.over(pt, effect)
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.over(pt, effect)
    }
    fn DragLeave(&self) -> Result<()> {
        self.valid.set(false);
        self.binnable.set(false);
        self.shown.set(None);
        unsafe { PostMessageW(Some(self.win), native::PIN_OVER, WPARAM(0), LPARAM(0)) }
    }
    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        // What was shown last is what happens. The pointer may have gone on
        // since, from a pin to the bin, and nobody has seen that.
        let (shown, valid, binnable) = (self.shown.get(), self.valid.get(), self.binnable.get());
        self.DragLeave()?;
        unsafe {
            let allowed = std::mem::replace(&mut *effect, DROPEFFECT_NONE).0;
            let Some((bin, pt)) = shown else {
                return Ok(());
            };
            let does = effect_at(valid, bin, binnable, allowed);
            let files = Self::files(data.ok()?).unwrap_or_default();
            if does == DROPEFFECT_NONE || files.is_empty() {
                return Ok(());
            }
            if bin {
                // The shell moves the files to the bin itself, on a worker
                // that checks each path again. The source is told nothing
                // was moved, so it deletes nothing of its own accord.
                BIN_DROPS.with_borrow_mut(|q| q.push_back(files));
                return PostMessageW(Some(self.win), native::PIN_DROP, WPARAM(BIN), LPARAM(0));
            }
            *effect = does;
            let mut p = POINT { x: pt.x, y: pt.y };
            let _ = windows::Win32::Graphics::Gdi::ScreenToClient(self.win, &mut p);
            DROPS.with_borrow_mut(|q| q.push_back((p.x, files)));
            PostMessageW(Some(self.win), native::PIN_DROP, WPARAM(0), LPARAM(0))
        }
    }
}
/// Takes files dragged onto a Notch, for the Shelf.
#[implement(IDropTarget, Agile = false)]
struct ShelfTarget {
    win: HWND,
    valid: Cell<bool>,
}
impl ShelfTarget_Impl {
    fn leave(&self) -> Result<()> {
        if self.valid.replace(false) {
            unsafe { PostMessageW(Some(self.win), native::SHELF_OVER, WPARAM(0), LPARAM(0))? }
        }
        Ok(())
    }
}
impl IDropTarget_Impl for ShelfTarget_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        // Decided once as the drag arrives, from the names alone. Nothing
        // is taken that the Shelf could not point at.
        let files = data.as_ref().and_then(Target_Impl::files);
        let valid = !OUTBOUND.get() && files.is_some_and(|f| !shelf_paths(f).is_empty());
        unsafe {
            *effect = shelf_effect(valid, (*effect).0);
            let accepted = *effect != DROPEFFECT_NONE;
            self.valid.set(accepted);
            if accepted {
                PostMessageW(Some(self.win), native::SHELF_OVER, WPARAM(1), LPARAM(0))?
            }
        }
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe { *effect = shelf_effect(self.valid.get(), (*effect).0) }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        self.leave()
    }
    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        unsafe {
            *effect = shelf_effect(self.valid.get(), (*effect).0);
            if *effect == DROPEFFECT_NONE {
                return self.leave();
            }
            // The Shelf leaves out what it may not point at, and says so.
            let files = Target_Impl::files(data.ok()?).unwrap_or_default();
            if files.is_empty() {
                *effect = DROPEFFECT_NONE;
                return self.leave();
            }
            self.valid.set(false);
            SHELF_DROPS.with_borrow_mut(|q| q.push_back(files));
            PostMessageW(Some(self.win), native::SHELF_DROP, WPARAM(0), LPARAM(0))
        }
    }
}
pub struct Registration(HWND, bool);
impl Registration {
    pub fn preview_enabled(&self) -> bool {
        self.1
    }
}
impl Drop for Registration {
    fn drop(&mut self) {
        unsafe {
            if self.1 {
                let _ = RevokeDragDrop(self.0);
            }
            DragAcceptFiles(self.0, false)
        }
        set_bin(self.0, None)
    }
}
pub fn register(win: HWND) -> Registration {
    unsafe {
        DragAcceptFiles(win, true);
        // Standard-integrity Explorer needs no UIPI exceptions. Keep lower
        // integrity senders blocked, especially for arbitrary WM_COPYDATA.
        let target = Target::of(win);
        let result = RegisterDragDrop(win, &target);
        if let Err(e) = &result {
            eprintln!("Drag preview unavailable, using WM_DROPFILES: {e}")
        }
        Registration(win, result.is_ok())
    }
}
/// Take files dragged onto a Notch. There is no older message to fall back
/// on here: without OLE the Notch takes no files.
pub fn register_shelf(win: HWND) -> Registration {
    let target: IDropTarget = ShelfTarget {
        win,
        valid: Cell::new(false),
    }
    .into();
    let result = unsafe { RegisterDragDrop(win, &target) };
    if let Err(e) = &result {
        eprintln!("The Shelf takes no dropped files: {e}")
    }
    Registration(win, result.is_ok())
}
/// Another program is never on the thread of the window. What it lets go has
/// to be found there all the same, by the Dock, its bin and the Shelf.
#[test]
fn what_another_program_lets_go_arrives() {
    use windows::{
        core::{w, AgileReference, BOOL, HRESULT},
        Win32::{
            Foundation::{HGLOBAL, S_OK},
            System::{Com::*, Memory::*},
        },
    };
    /// A program that drags one file, as far as a window can tell.
    #[implement(IDataObject, Agile = false)]
    struct Drags(PathBuf);
    #[allow(non_snake_case)]
    impl IDataObject_Impl for Drags_Impl {
        fn GetData(&self, _: *const FORMATETC) -> Result<STGMEDIUM> {
            use std::os::windows::ffi::OsStrExt;
            let head = size_of::<DROPFILES>();
            let name: Vec<u16> = self.0.as_os_str().encode_wide().chain([0, 0]).collect();
            unsafe {
                let h: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, head + name.len() * 2)?;
                let to = GlobalLock(h).cast::<u8>();
                to.cast::<DROPFILES>().write_unaligned(DROPFILES {
                    pFiles: head as u32,
                    fWide: true.into(),
                    ..Default::default()
                });
                std::ptr::copy_nonoverlapping(name.as_ptr(), to.add(head).cast(), name.len());
                let _ = GlobalUnlock(h);
                Ok(STGMEDIUM {
                    tymed: TYMED_HGLOBAL.0 as u32,
                    u: STGMEDIUM_0 { hGlobal: h },
                    ..Default::default()
                })
            }
        }
        fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> {
            Err(E_NOTIMPL.into())
        }
        fn QueryGetData(&self, _: *const FORMATETC) -> HRESULT {
            S_OK
        }
        fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, _: *mut FORMATETC) -> HRESULT {
            E_NOTIMPL
        }
        fn SetData(&self, _: *const FORMATETC, _: *const STGMEDIUM, _: BOOL) -> Result<()> {
            Err(E_NOTIMPL.into())
        }
        fn EnumFormatEtc(&self, _: u32) -> Result<IEnumFORMATETC> {
            Err(E_NOTIMPL.into())
        }
        fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<IAdviseSink>) -> Result<u32> {
            Err(E_NOTIMPL.into())
        }
        fn DUnadvise(&self, _: u32) -> Result<()> {
            Err(E_NOTIMPL.into())
        }
        fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> {
            Err(E_NOTIMPL.into())
        }
    }
    let file = std::env::temp_dir().join("sable dragged.txt");
    let _com = events::Apartment::enter();
    let class = w!("STATIC");
    let win = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            class,
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )
    }
    .unwrap();
    set_bin(
        win,
        Some(RECT {
            left: 500,
            top: 0,
            right: 600,
            bottom: 100,
        }),
    );
    let dock = Target::of(win);
    let valid = Cell::new(false);
    let shelf: IDropTarget = ShelfTarget { win, valid }.into();
    for (target, x) in [(&dock, 10), (&dock, 550), (&shelf, 10)] {
        // As Windows hands it to the program that drags.
        let (way, dragged) = (AgileReference::new(target).unwrap(), file.clone());
        let other = std::thread::spawn(move || unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            let target = way.resolve().unwrap();
            let object: IDataObject = Drags(dragged).into();
            let (at, keys) = (POINTL { x, y: 10 }, MODIFIERKEYS_FLAGS(0));
            let all = (DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK).0;
            let mut effect = DROPEFFECT(all);
            target.DragEnter(&object, keys, at, &mut effect).unwrap();
            let over = effect;
            effect = DROPEFFECT(all);
            target.Drop(&object, keys, at, &mut effect).unwrap();
            drop((object, target, way));
            CoUninitialize();
            over
        });
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !other.is_finished() && std::time::Instant::now() < end {
            let mut m = MSG::default();
            unsafe {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(1))
        }
        let over = other.join().unwrap();
        let bin = x == 550;
        let came = (take().map(|d| d.1), take_bin(), take_shelf());
        let one = Some(vec![file.clone()]);
        let (wants, what) = match (target == &shelf, bin) {
            (true, _) => (DROPEFFECT_COPY, (None, None, one)),
            (_, true) => (DROPEFFECT_MOVE, (None, one, None)),
            _ => (DROPEFFECT_LINK, (one, None, None)),
        };
        assert_eq!((over, came), (wants, what))
    }
    set_bin(win, None);
    unsafe { DestroyWindow(win) }.unwrap()
}
/// Drags these over one place and lets them go over another, without a word in
/// between. What each of both said, and what has come of it: a pin with its
/// place, the bin, the Shelf.
#[cfg(test)]
type Came = (Option<Files>, Option<Vec<PathBuf>>, Option<Vec<PathBuf>>);
#[cfg(test)]
fn dragged(names: &[&str], shelf: bool, over: i32, drop: i32) -> (DROPEFFECT, DROPEFFECT, Came) {
    use windows::core::w;
    let _com = events::Apartment::enter();
    let (how, look) = (WINDOW_EX_STYLE(0), WINDOW_STYLE(0));
    let parent = Some(HWND_MESSAGE);
    let class = w!("STATIC");
    let win = unsafe {
        CreateWindowExW(
            how, class, class, look, 0, 0, 0, 0, parent, None, None, None,
        )
        .unwrap()
    };
    let bin = RECT {
        left: 500,
        top: 0,
        right: 600,
        bottom: 100,
    };
    set_bin(win, Some(bin));
    let valid = Cell::new(false);
    let target: IDropTarget = match shelf {
        true => ShelfTarget { win, valid }.into(),
        false => Target::of(win),
    };
    let names: Vec<PathBuf> = names.iter().map(PathBuf::from).collect();
    let list = platform_win::exchange::list_of(&names);
    let object = platform_win::exchange::give(list, None, |_| {});
    let all = DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK;
    let (mut said, mut done) = (all, all);
    let keys = MODIFIERKEYS_FLAGS(0);
    let at = |x| POINTL { x, y: 10 };
    unsafe {
        target
            .DragEnter(&object, keys, at(over), &mut said)
            .unwrap();
        target.Drop(&object, keys, at(drop), &mut done).unwrap();
        set_bin(win, None);
        DestroyWindow(win).unwrap()
    }
    (said, done, (take(), take_bin(), take_shelf()))
}
/// One name that cannot be used spoils the list, as in a window of Files.
/// Whoever drags them must not hear that all of them were taken.
#[test]
fn a_list_with_one_bad_name_is_refused_whole() {
    let bad = [r"C:\Work\plan.txt", "two.txt"];
    for (shelf, x) in [(false, 10), (false, 550), (true, 10)] {
        let nothing = (DROPEFFECT_NONE, DROPEFFECT_NONE, (None, None, None));
        assert_eq!(dragged(&bad, shelf, x, x), nothing, "{shelf} {x}")
    }
}
/// The pointer may go on between the last word and the drop. A pin that was
/// shown does not send files to the bin, and the other way round neither.
#[test]
fn what_the_dock_showed_last_is_what_happens() {
    let file = r"C:\Work\plan.txt";
    let one = Some(vec![PathBuf::from(file)]);
    let still = dragged(&[file], false, 10, 10);
    assert_eq!(still.2 .0.as_ref().map(|d| &d.1), one.as_ref());
    // Also at the place among the others that was shown.
    assert_eq!(dragged(&[file], false, 10, 550), still);
    assert_eq!((still.0, still.1), (DROPEFFECT_LINK, DROPEFFECT_LINK));
    let (said, done, came) = dragged(&[file], false, 550, 10);
    assert_eq!((said, done), (DROPEFFECT_MOVE, DROPEFFECT_NONE));
    assert_eq!(came, (None, one, None))
}
/// The Shelf takes a file it may point at and nothing else: a path on the
/// excluded drive is dropped from the list, and a drag of only such paths,
/// or one the shell began itself, is refused.
#[test]
fn shelf_takes_only_allowed_files() {
    let all = (DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK).0;
    assert_eq!(shelf_effect(true, all), DROPEFFECT_COPY);
    assert_eq!(shelf_effect(true, DROPEFFECT_LINK.0), DROPEFFECT_LINK);
    assert_eq!(shelf_effect(true, DROPEFFECT_MOVE.0), DROPEFFECT_NONE);
    assert_eq!(shelf_effect(false, all), DROPEFFECT_NONE);
    let kept = shelf_paths(
        [
            r"C:\Work\plan.txt",
            r"D:\Old\file.txt",
            r"d:\x.png",
            r"\\?\D:\y",
            r"C:\Work\..\secret.txt",
            r"relative.txt",
            r"E:\Shots\a.png",
        ]
        .map(PathBuf::from)
        .to_vec(),
    );
    assert_eq!(
        kept,
        [
            PathBuf::from(r"C:\Work\plan.txt"),
            PathBuf::from(r"E:\Shots\a.png")
        ]
    );
    assert!(shelf_paths(vec![PathBuf::from(r"D:\only.txt")]).is_empty());
    assert!(take_shelf().is_none());
    set_outbound(true);
    assert!(OUTBOUND.get());
    set_outbound(false);
    assert!(!OUTBOUND.get())
}
/// Over the bin's tile a drag is a move to the bin or it is refused: a
/// file on the excluded drive is never taken, and never pinned instead.
/// Each Dock knows only its own bin.
#[test]
fn bin_tile_takes_only_what_it_may() {
    let all = (DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK).0;
    assert_eq!(effect_at(true, true, true, all), DROPEFFECT_MOVE);
    assert_eq!(effect_at(true, true, false, all), DROPEFFECT_NONE);
    // A source that will not allow a move is refused too.
    assert_eq!(
        effect_at(true, true, true, DROPEFFECT_COPY.0),
        DROPEFFECT_NONE
    );
    assert_eq!(effect_at(false, true, true, all), DROPEFFECT_NONE);
    assert_eq!(effect_at(true, false, false, all), DROPEFFECT_LINK);
    assert_eq!(
        effect_at(true, false, true, DROPEFFECT_COPY.0),
        DROPEFFECT_COPY
    );
    let (a, b) = (HWND(1 as _), HWND(2 as _));
    let rect = RECT {
        left: 100,
        top: 900,
        right: 160,
        bottom: 980,
    };
    set_bin(a, Some(rect));
    assert!(over_bin(a, 100, 900) && over_bin(a, 159, 979));
    assert!(!over_bin(a, 160, 900) && !over_bin(a, 99, 950) && !over_bin(a, 120, 980));
    assert!(!over_bin(b, 120, 950));
    set_bin(a, None);
    assert!(!over_bin(a, 120, 950));
    assert!(take_bin().is_none());
    for path in [r"D:\Old\file.txt", r"d:\x", r"\\?\D:\y", r"C:\"] {
        assert!(!recycle::offered(&[PathBuf::from(path)]), "{path}")
    }
}
#[test]
fn shell_file_list_and_position() {
    use windows::Win32::System::Memory::*;
    let data: Vec<u16> = "C:\\Apps\\Studio.exe\0C:\\Work\\音楽.lnk\0C:\\Tools\0\0"
        .encode_utf16()
        .collect();
    unsafe {
        let offset = size_of::<DROPFILES>();
        let h = GlobalAlloc(GMEM_MOVEABLE, offset + data.len() * 2).unwrap();
        let ptr = GlobalLock(h).cast::<u8>();
        assert!(!ptr.is_null());
        ptr.cast::<DROPFILES>().write_unaligned(DROPFILES {
            pFiles: offset as u32,
            pt: POINT { x: 303, y: 57 },
            fNC: false.into(),
            fWide: true.into(),
        });
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr.add(offset).cast(), data.len());
        let _ = GlobalUnlock(h);
        let (x, files) = legacy(WPARAM(h.0 as usize));
        assert_eq!(x, 303);
        assert_eq!(
            files,
            [
                PathBuf::from(r"C:\Apps\Studio.exe"),
                PathBuf::from(r"C:\Work\音楽.lnk"),
                PathBuf::from(r"C:\Tools")
            ]
        )
    }
}
