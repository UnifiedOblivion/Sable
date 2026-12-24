//! Dragging files out of the shell and into another app.
//!
//! The data object is the Windows shell's own for the files, so it carries
//! everything Explorer's does: `CF_HDROP`, shell ids, the file's name. An
//! app that takes a file dragged from Explorer takes this one. The drag
//! runs in OLE's own loop on the calling thread, which must be the
//! single-threaded apartment the shell's windows live in.
use super::*;
use crate::{
    icons::Image,
    listing::{kept_out, unseen},
};
use std::path::{Component, PathBuf};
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
/// What is carried: where it lies, and whether it is a folder.
pub type Carried = (PathBuf, bool);
/// What is done with files where no key says otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wants {
    Copy,
    /// What files dragged out of their folder do: they are moved on the same
    /// drive, and copied to another.
    Usual,
    Move,
}
/// What the shell calls a file or a folder, from the desktop on.
struct Named(*mut ITEMIDLIST);
impl Named {
    fn new((path, folder): &Carried) -> Result<Self> {
        let mut whole = std::ptr::null_mut();
        let name = HSTRING::from(path.as_os_str());
        unsafe { SHParseDisplayName(&name, &unseen(*folder)?, &mut whole, 0, None)? };
        Ok(Self(whole))
    }
}
impl Drop for Named {
    fn drop(&mut self) {
        unsafe { ILFree(Some(self.0)) }
    }
}
/// The shell's data object for files and folders, wherever each of them lies.
/// It is made of their names alone: a drive that does not answer holds
/// nobody up. With one on a drive that may not be read there is none.
pub fn object(files: &[Carried]) -> Result<IDataObject> {
    let may = |path: &PathBuf| {
        path.is_absolute()
            && !kept_out(path)
            && !path.components().any(|p| p == Component::ParentDir)
    };
    if files.is_empty() || !files.iter().all(|(path, _)| may(path)) {
        return Err(E_ACCESSDENIED.into());
    }
    let named = files.iter().map(Named::new).collect::<Result<Vec<_>>>()?;
    let folder = files[0].0.parent();
    unsafe {
        if files.iter().any(|(path, _)| path.parent() != folder) {
            let all: Vec<_> = named.iter().map(|n| n.0.cast_const()).collect();
            let object = SHCreateDataObject(None, Some(&all), None)?;
            // The shell offers the list of paths here as well, and has none
            // when it is asked for.
            let paths: Vec<_> = files.iter().map(|(path, _)| path.clone()).collect();
            add(
                &object,
                CF_HDROP.0.into(),
                &crate::clipboard::drop_list(&paths),
            );
            return Ok(object);
        }
        let last = |n: &Named| ILFindLastID(n.0).cast_const();
        let all: Vec<_> = named.iter().map(last).collect();
        let parent = Named(ILClone(named[0].0));
        let _ = ILRemoveLastID(Some(parent.0));
        SHCreateDataObject(Some(parent.0), Some(&all), None)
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
/// Drag `files` from `hwnd` until they are let go or the drag is given up.
/// `card` is the picture that follows the pointer, and where in it the
/// pointer holds. Nothing of the shell's own redraws until this returns.
pub fn drag(
    hwnd: HWND,
    files: &[Carried],
    card: Option<(&Image, (i32, i32))>,
    wants: Wants,
) -> Outcome {
    let Ok(object) = object(files) else {
        return Outcome::Failed;
    };
    unsafe {
        // All else is allowed too, as some targets take nothing else.
        let wanted = match wants {
            Wants::Copy => Some(DROPEFFECT_COPY),
            Wants::Move => Some(DROPEFFECT_MOVE),
            Wants::Usual => None,
        };
        if let Some(wanted) = wanted {
            let preferred = RegisterClipboardFormatW(windows::core::w!("Preferred DropEffect"));
            add(&object, preferred, &wanted.0.to_le_bytes())
        }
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
/// The data object names the files the way Explorer's would, whether they are
/// there or not, and nothing on the excluded drive gets one.
#[test]
fn shell_object_names_the_files() {
    use std::os::windows::ffi::OsStringExt;
    unsafe {
        OleInitialize(None).unwrap();
        {
            let format = FORMATETC {
                cfFormat: CF_HDROP.0,
                ptd: std::ptr::null_mut(),
                dwAspect: DVASPECT_CONTENT.0,
                lindex: -1,
                tymed: TYMED_HGLOBAL.0 as u32,
            };
            let names = |object: &IDataObject| -> Vec<PathBuf> {
                let mut medium = object.GetData(&format).unwrap();
                let drop = HDROP(medium.u.hGlobal.0);
                let name = |i| {
                    let mut name = [0u16; 512];
                    let n = DragQueryFileW(drop, i, Some(&mut name)) as usize;
                    std::ffi::OsString::from_wide(&name[..n]).into()
                };
                let all = (0..DragQueryFileW(drop, u32::MAX, None)).map(name);
                let all = all.collect();
                ReleaseStgMedium(&mut medium);
                all
            };
            let windows = PathBuf::from(std::env::var_os("WINDIR").unwrap());
            let of = |all: &[(&str, bool)]| -> Vec<Carried> {
                all.iter().map(|(n, f)| (windows.join(n), *f)).collect()
            };
            // Of one folder, of several, a folder among them, and names that
            // belong to nothing. A drive that is not there keeps no one.
            let mut far = of(&[("explorer.exe", false)]);
            far.push((r"Q:\on a drive\that is\not there.txt".into(), false));
            far.push((r"\\no-such-server\share\report.pdf".into(), false));
            for files in [
                of(&[("explorer.exe", false)]),
                of(&[
                    ("explorer.exe", false),
                    ("System32", true),
                    ("none.txt", false),
                ]),
                of(&[
                    ("explorer.exe", false),
                    (r"System32\notepad.exe", false),
                    ("no such 日本.txt", false),
                ]),
                far,
            ] {
                let object = object(&files).unwrap();
                assert!(object.QueryGetData(&format).is_ok());
                let all: Vec<PathBuf> = files.into_iter().map(|f| f.0).collect();
                assert_eq!(names(&object), all)
            }
            let object = object(&of(&[("explorer.exe", false)])).unwrap();
            // What a drag adds to it is taken.
            let preferred = RegisterClipboardFormatW(windows::core::w!("Preferred DropEffect"));
            add(&object, preferred, &DROPEFFECT_COPY.0.to_le_bytes());
            let asked = FORMATETC {
                cfFormat: preferred as u16,
                ..format
            };
            assert!(object.QueryGetData(&asked).is_ok());
        }
        assert!(object(&[]).is_err());
        for path in [
            r"D:\Photos\cat.png",
            r"d:\x",
            r"\\?\D:\y",
            r"C:\a\..\b",
            "relative.png",
        ] {
            // Not even beside one that may be.
            let files = [
                (r"C:\Windows\explorer.exe".into(), false),
                (path.into(), false),
            ];
            assert!(object(&files[1..]).is_err(), "{path}");
            for wants in [Wants::Copy, Wants::Usual, Wants::Move] {
                assert_eq!(drag(HWND::default(), &files, None, wants), Outcome::Failed)
            }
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
