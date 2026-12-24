//! What Windows has for each type of file: its words and its icon. Both are
//! asked by the ending alone, so no file is opened for them and one that lies
//! in a cloud stays there. Only programs, shortcuts and the like carry an
//! icon of their own, and those are asked for by name, later.
use super::*;
use crate::icons::{self, Image};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex},
};
use windows::{
    core::{Interface, HSTRING},
    Win32::{
        Storage::FileSystem::*,
        UI::{Controls::*, Shell::*},
    },
};

/// Endings whose files each have an icon of their own.
pub fn has_own_icon(ending: &str) -> bool {
    matches!(
        ending,
        "exe" | "lnk" | "ico" | "cur" | "ani" | "url" | "appref-ms" | "scr" | "msc" | "cpl"
    )
}
/// What is known of one type.
#[derive(Clone, Debug)]
pub struct Kind {
    /// Windows' own words for it, as Explorer shows them.
    pub words: Arc<str>,
    pub icon: Option<Arc<Image>>,
}
type Known = HashMap<(Box<str>, u32), Kind>;
static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

/// The words and the icon for an ending, `px` pixels wide. Asked once and
/// kept: the next folder has them at no cost.
pub fn kind(ending: &str, px: u32) -> Kind {
    let known = || KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let key = (Box::from(ending), px);
    if let Some(kind) = known().as_ref().and_then(|k| k.get(&key)) {
        return kind.clone();
    }
    // Nobody waits for this with the list held.
    let kind = ask(ending, px);
    let mut known = known();
    let all = known.get_or_insert_default();
    if all.len() >= 2048 {
        all.clear()
    }
    all.insert(key, kind.clone());
    kind
}
/// Forget everything: the user gave a type to another program, or the size
/// of the icons changed.
pub fn forget_kinds() {
    *KNOWN.lock().unwrap_or_else(|e| e.into_inner()) = None
}
fn ask(ending: &str, px: u32) -> Kind {
    waits::may();
    let name = if ending.is_empty() {
        "file".into()
    } else {
        format!("file.{ending}")
    };
    let mut info = SHFILEINFOW::default();
    let found = unsafe {
        SHGetFileInfoW(
            &HSTRING::from(name),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_USEFILEATTRIBUTES | SHGFI_SYSICONINDEX | SHGFI_TYPENAME,
        )
    } != 0;
    let words = info.szTypeName.split(|u| *u == 0).next().unwrap_or(&[]);
    let words = String::from_utf16_lossy(words);
    Kind {
        words: if words.is_empty() {
            "File".into()
        } else {
            words.into()
        },
        icon: found
            .then(|| from_sheet(info.iIcon, px))
            .flatten()
            .map(Arc::new),
    }
}
/// A picture from the sheet of icons Windows keeps for all programs. The
/// small one is drawn for its size. Between the sizes there are, the next
/// larger is made smaller.
fn from_sheet(index: i32, px: u32) -> Option<Image> {
    let exact = |which: u32| unsafe {
        let list: IImageList = SHGetImageList(which as i32).ok()?;
        let icon = Icon(list.GetIcon(index, ILD_TRANSPARENT.0).ok()?);
        icons::drawn(&icon)
    };
    let small = exact(SHIL_SMALL);
    if let Some(small) = small.filter(|i| i.width == px) {
        return Some(small);
    }
    let image = [SHIL_LARGE, SHIL_EXTRALARGE, SHIL_JUMBO]
        .into_iter()
        .filter_map(exact)
        .find(|i| i.width == px || i.width >= px * 2)?;
    Some(icons::smaller(image, px))
}
/// The icon a file or folder has for itself, `px` wide.
pub fn own_icon(path: &Path, px: u32) -> Option<Image> {
    waits::may();
    if kept_out(path) {
        return None;
    }
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let maker: IShellItemImageFactory = item.cast().ok()?;
        let size = SIZE {
            cx: px as i32,
            cy: px as i32,
        };
        let bitmap = Bitmap(maker.GetImage(size, SIIGBF_ICONONLY).ok()?);
        icons::image_of(&bitmap)
    }
}

#[test]
fn a_type_has_words_and_an_icon_at_every_size() {
    let _apartment = Apartment::enter();
    for px in [16, 20, 24, 32, 40] {
        for ending in ["txt", "zip", "", "no such type"] {
            let kind = kind(ending, px);
            let icon = kind.icon.expect("an icon");
            assert_eq!((icon.width, icon.height), (px, px), "{ending} {px}");
            assert!(!kind.words.is_empty())
        }
    }
    assert!(has_own_icon("exe") && !has_own_icon("txt"));
    forget_kinds()
}
