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
fn paths(h: HDROP) -> Vec<PathBuf> {
    unsafe {
        (0..DragQueryFileW(h, u32::MAX, None))
            .filter_map(|i| {
                let n = DragQueryFileW(h, i, None);
                if !(1..=32767).contains(&n) {
                    return None;
                }
                let mut buf = vec![0; n as usize + 1];
                let read = DragQueryFileW(h, i, Some(&mut buf));
                (read == n)
                    .then(|| PathBuf::from(std::ffi::OsString::from_wide(&buf[..n as usize])))
            })
            .collect()
    }
}
pub fn legacy(w: WPARAM) -> Files {
    unsafe {
        let h = HDROP(w.0 as _);
        let mut p = POINT::default();
        let _ = DragQueryPoint(h, &mut p);
        let files = paths(h);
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
#[implement(IDropTarget)]
struct Target {
    win: HWND,
    valid: Cell<bool>,
    /// Every dragged path may be offered to the Recycle Bin: none is on
    /// the excluded drive, and none is a drive itself.
    binnable: Cell<bool>,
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
    /// The dragged paths. The source keeps its storage: this is a copy.
    fn files(data: &IDataObject) -> Vec<PathBuf> {
        unsafe {
            let Ok(mut medium) = data.GetData(&format()) else {
                return vec![];
            };
            let files = if medium.tymed == TYMED_HGLOBAL.0 as u32 {
                paths(HDROP(medium.u.hGlobal.0))
            } else {
                vec![]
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
        self.valid.set(
            data.as_ref()
                .is_some_and(|d| unsafe { d.QueryGetData(&format()).is_ok() }),
        );
        // Decided once as the drag arrives, from the names alone. No disk
        // is read while the pointer moves.
        self.binnable.set(
            self.valid.get()
                && data
                    .as_ref()
                    .is_some_and(|d| recycle::offered(&Self::files(d))),
        );
        self.over(pt, effect)
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.over(pt, effect)
    }
    fn DragLeave(&self) -> Result<()> {
        self.valid.set(false);
        self.binnable.set(false);
        unsafe { PostMessageW(Some(self.win), native::PIN_OVER, WPARAM(0), LPARAM(0)) }
    }
    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        self.over(pt, effect)?;
        let bin = over_bin(self.win, pt.x, pt.y);
        self.DragLeave()?;
        unsafe {
            if *effect == DROPEFFECT_NONE {
                return Ok(());
            }
            let files = Self::files(data.ok()?);
            if bin {
                // The shell moves the files to the bin itself, on a worker
                // that checks each path again. The source is told nothing
                // was moved, so it deletes nothing of its own accord.
                *effect = DROPEFFECT_NONE;
                BIN_DROPS.with_borrow_mut(|q| q.push_back(files));
                return PostMessageW(Some(self.win), native::PIN_DROP, WPARAM(BIN), LPARAM(0));
            }
            let mut p = POINT { x: pt.x, y: pt.y };
            let _ = windows::Win32::Graphics::Gdi::ScreenToClient(self.win, &mut p);
            DROPS.with_borrow_mut(|q| q.push_back((p.x, files)));
            PostMessageW(Some(self.win), native::PIN_DROP, WPARAM(0), LPARAM(0))
        }
    }
}
/// Takes files dragged onto a Notch, for the Shelf.
#[implement(IDropTarget)]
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
        let valid = !OUTBOUND.get()
            && data
                .as_ref()
                .is_some_and(|d| !shelf_paths(Target_Impl::files(d)).is_empty());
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
            self.valid.set(false);
            // The Shelf leaves out what it may not point at, and says so.
            let files = Target_Impl::files(data.ok()?);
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
        let target: IDropTarget = Target {
            win,
            valid: Cell::new(false),
            binnable: Cell::new(false),
        }
        .into();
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
