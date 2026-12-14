//! Dragging a file out of the shell and into another app.
//!
//! The data object is the Windows shell's own for the file, so it carries
//! everything Explorer's does: `CF_HDROP`, shell ids, the file's name. An
//! app that takes a file dragged from Explorer takes this one. The drag
//! runs in OLE's own loop on the calling thread, which must be the
//! single-threaded apartment the shell's windows live in.
use super::*;
use crate::icons::Image;
use std::path::Path;
use windows::{
    core::HSTRING,
    Win32::{
        System::{Com::*, DataExchange::RegisterClipboardFormatW, Memory::*, Ole::*},
        UI::Shell::{Common::ITEMIDLIST, *},
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Let go on something that took it, and what that did with it.
    Copied,
    Moved,
    Linked,
    Cancelled,
    Failed,
}
/// The shell's data object for one file. A file on a drive that may not be
/// read is not offered.
pub fn object(file: &Path) -> Result<IDataObject> {
    if !crate::files::allowed(file) {
        return Err(E_ACCESSDENIED.into());
    }
    unsafe {
        let mut whole: *mut ITEMIDLIST = std::ptr::null_mut();
        SHParseDisplayName(&HSTRING::from(file.as_os_str()), None, &mut whole, 0, None)?;
        let child = ILClone(ILFindLastID(whole));
        let parent = ILClone(whole);
        let _ = ILRemoveLastID(Some(parent));
        let object = SHCreateDataObject(Some(parent), Some(&[child as *const ITEMIDLIST]), None);
        for list in [whole, parent, child] {
            ILFree(Some(list))
        }
        object
    }
}
unsafe fn add(object: &IDataObject, format: u32, bytes: &[u8]) {
    let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, bytes.len()) else {
        return;
    };
    let dest = GlobalLock(h);
    if dest.is_null() {
        let _ = GlobalFree(Some(h));
        return;
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), dest.cast(), bytes.len());
    let _ = GlobalUnlock(h);
    let format = FORMATETC {
        cfFormat: format as u16,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    let medium = STGMEDIUM {
        tymed: TYMED_HGLOBAL.0 as u32,
        u: STGMEDIUM_0 { hGlobal: h },
        pUnkForRelease: std::mem::ManuallyDrop::new(None),
    };
    // The object owns the memory once it has taken it.
    if object.SetData(&format, &medium, true).is_err() {
        let _ = GlobalFree(Some(h));
    }
}
/// A top-down 32-bit bitmap of a picture, for the drag image.
unsafe fn bitmap(img: &Image) -> Option<HBITMAP> {
    if img.pixels.len() as u64 != u64::from(img.width) * u64::from(img.height) * 4
        || img.pixels.is_empty()
    {
        return None;
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: img.width as i32,
            biHeight: -(img.height as i32),
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
    std::ptr::copy_nonoverlapping(img.pixels.as_ptr(), bits.cast::<u8>(), img.pixels.len());
    Some(bitmap)
}
/// Drag `file` from `hwnd` until it is let go or the drag is given up.
/// `card` is the picture that follows the pointer, and where in it the
/// pointer holds. Nothing of the shell's own redraws until this returns.
pub fn drag(hwnd: HWND, file: &Path, card: Option<(&Image, (i32, i32))>) -> Outcome {
    let Ok(object) = object(file) else {
        return Outcome::Failed;
    };
    unsafe {
        // Explorer copies unless Shift is held. A move is allowed too, as
        // some targets take nothing else.
        let preferred = RegisterClipboardFormatW(windows::core::w!("Preferred DropEffect"));
        add(&object, preferred, &DROPEFFECT_COPY.0.to_le_bytes());
        if let Some((img, grip)) = card {
            let helper: Result<IDragSourceHelper> =
                CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER);
            if let (Ok(helper), Some(bitmap)) = (helper, bitmap(img)) {
                let image = SHDRAGIMAGE {
                    sizeDragImage: SIZE {
                        cx: img.width as i32,
                        cy: img.height as i32,
                    },
                    ptOffset: POINT {
                        x: grip.0,
                        y: grip.1,
                    },
                    hbmpDragImage: bitmap,
                    crColorKey: COLORREF(0xffff_ffff),
                };
                // The helper owns the bitmap once it has taken it.
                if helper.InitializeFromBitmap(&image, &object).is_err() {
                    let _ = DeleteObject(bitmap.into());
                }
            }
        }
        let allowed = DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK;
        match SHDoDragDrop(Some(hwnd), &object, None, allowed) {
            Ok(effect) if effect.0 & DROPEFFECT_MOVE.0 != 0 => Outcome::Moved,
            Ok(effect) if effect.0 & DROPEFFECT_LINK.0 != 0 => Outcome::Linked,
            Ok(effect) if effect != DROPEFFECT_NONE => Outcome::Copied,
            Ok(_) => Outcome::Cancelled,
            Err(e) if e.code() == DRAGDROP_S_CANCEL => Outcome::Cancelled,
            Err(_) => Outcome::Failed,
        }
    }
}
/// The data object names the file the way Explorer's would, and nothing on
/// the excluded drive gets one.
#[test]
fn shell_object_names_the_file() {
    use std::os::windows::ffi::OsStringExt;
    unsafe {
        OleInitialize(None).unwrap();
        {
            let file =
                std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap()).join("explorer.exe");
            let object = object(&file).unwrap();
            let format = FORMATETC {
                cfFormat: CF_HDROP.0,
                ptd: std::ptr::null_mut(),
                dwAspect: DVASPECT_CONTENT.0,
                lindex: -1,
                tymed: TYMED_HGLOBAL.0 as u32,
            };
            assert!(object.QueryGetData(&format).is_ok());
            let mut medium = object.GetData(&format).unwrap();
            let drop = HDROP(medium.u.hGlobal.0);
            assert_eq!(DragQueryFileW(drop, u32::MAX, None), 1);
            let mut name = [0u16; 512];
            let n = DragQueryFileW(drop, 0, Some(&mut name)) as usize;
            let named = std::path::PathBuf::from(std::ffi::OsString::from_wide(&name[..n]));
            assert!(named
                .to_string_lossy()
                .eq_ignore_ascii_case(&file.to_string_lossy()));
            ReleaseStgMedium(&mut medium);
            // What a drag adds to it is taken.
            let preferred = RegisterClipboardFormatW(windows::core::w!("Preferred DropEffect"));
            add(&object, preferred, &DROPEFFECT_COPY.0.to_le_bytes());
            let asked = FORMATETC {
                cfFormat: preferred as u16,
                ..format
            };
            assert!(object.QueryGetData(&asked).is_ok());
        }
        for path in [r"D:\Photos\cat.png", r"d:\x", r"\\?\D:\y", "relative.png"] {
            assert!(object(Path::new(path)).is_err(), "{path}");
            assert_eq!(
                drag(HWND::default(), Path::new(path), None),
                Outcome::Failed
            )
        }
        let card = Image {
            width: 2,
            height: 1,
            pixels: vec![255; 8],
        };
        let made = bitmap(&card).unwrap();
        assert!(DeleteObject(made.into()).as_bool());
        assert!(bitmap(&Image {
            width: 2,
            height: 2,
            pixels: vec![0; 4]
        })
        .is_none());
        OleUninitialize()
    }
}
