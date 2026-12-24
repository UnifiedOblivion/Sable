//! Rows out of a menu that somebody else has filled, and out of the icons
//! they name.
use super::{
    known,
    talk::{clean, Entry, DEEP, MOST},
};
use platform_win::{icons, Bitmap};
use render::Image;
use std::{mem::ManuallyDrop, sync::Arc};
use windows::{
    core::PWSTR,
    Win32::{Graphics::Gdi::HBITMAP, UI::WindowsAndMessaging::*},
};

/// The numbers a handler may give its entries.
pub const FIRST: u32 = 1;
pub const LAST: u32 = 0x7fff;

/// Called before a menu behind an entry is read, with its place: many are
/// only filled when they open.
pub type Opens<'a> = &'a dyn Fn(HMENU, u32);

/// All rows of a menu, those behind others as well.
pub fn read(menu: HMENU, px: u32, opens: Opens) -> Vec<Entry> {
    page(menu, px, opens, &mut { MOST }, DEEP)
}
fn page(menu: HMENU, px: u32, opens: Opens, left: &mut usize, deep: usize) -> Vec<Entry> {
    let mut out: Vec<Entry> = vec![];
    let mut group = false;
    let count = unsafe { GetMenuItemCount(Some(menu)) }.clamp(0, 512) as u32;
    for i in 0..count {
        if *left == 0 {
            break;
        }
        let mut words = [0u16; 512];
        let mut info = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_SUBMENU | MIIM_STRING | MIIM_BITMAP,
            dwTypeData: PWSTR(words.as_mut_ptr()),
            cch: words.len() as u32,
            ..Default::default()
        };
        if unsafe { GetMenuItemInfoW(menu, i, true, &mut info) }.is_err() {
            continue;
        }
        if info.fType.contains(MFT_SEPARATOR) {
            group = !out.is_empty();
            continue;
        }
        // One that draws itself has no words. It is in Windows' own menu.
        if info.fType.contains(MFT_OWNERDRAW) || info.fType.contains(MFT_BITMAP) {
            continue;
        }
        let len = (info.cch as usize).min(words.len());
        let name = label(&String::from_utf16_lossy(&words[..len]));
        let opened = !info.hSubMenu.is_invalid();
        let known = opened || (FIRST..=LAST).contains(&info.wID);
        if name.is_empty() || !known {
            continue;
        }
        *left -= 1;
        let more = if opened && deep > 1 {
            opens(info.hSubMenu, i);
            page(info.hSubMenu, px, opens, left, deep - 1)
        } else {
            vec![]
        };
        if opened && more.is_empty() {
            // It leads nowhere.
            continue;
        }
        out.push(Entry {
            id: if opened { 0 } else { info.wID - FIRST },
            name,
            icon: picture(info.hbmpItem, px),
            on: info.fState.contains(MFS_CHECKED).then_some(true),
            // Grey and dead are two marks, and each is enough.
            off: info.fState.0 & MFS_DISABLED.0 != 0,
            group: std::mem::take(&mut group),
            more,
        })
    }
    out
}
/// The words of an entry without the letter that is underlined in it, and
/// without the keys that stand behind it.
pub fn label(text: &str) -> String {
    let text = text.split('\t').next().unwrap_or("");
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        let (before, after) = (&rest[..at], &rest[at + 1..]);
        let mut next = after.chars();
        match next.next() {
            Some('&') => {
                out.push_str(before);
                out.push('&');
                rest = next.as_str()
            }
            // Where letters have no underline it stands alone behind them.
            Some(_) if before.ends_with('(') && next.as_str().starts_with(')') => {
                out.push_str(&before[..before.len() - 1]);
                rest = &next.as_str()[1..]
            }
            _ => {
                out.push_str(before);
                rest = after
            }
        }
    }
    out.push_str(rest);
    clean(&out)
}
fn picture(bitmap: HBITMAP, px: u32) -> Option<Arc<Image>> {
    // Small numbers are signs of Windows' own, or say that it is drawn later.
    if (-1..=16).contains(&(bitmap.0 as isize)) {
        return None;
    }
    // It belongs to whoever put it there.
    let bitmap = ManuallyDrop::new(Bitmap(bitmap));
    fit(icons::image_of(&bitmap)?, px)
}
/// An icon in the size of a row's.
pub fn fit(image: Image, px: u32) -> Option<Arc<Image>> {
    let image = if image.width > px || image.height > px {
        icons::smaller(image, px)
    } else {
        image
    };
    Some(Arc::new(image))
}
/// An icon by the place Windows' registry names: a file, and which of its
/// icons.
pub fn located(place: &str, px: u32) -> Option<Arc<Image>> {
    let place = place.trim().trim_matches('"');
    let (file, index) = match place.rsplit_once(',') {
        Some((file, n)) => (file, n.trim().parse().ok()?),
        None => (place, 0),
    };
    let file = known::file(file);
    fit(icons::located(&file.to_string_lossy(), index)?, px)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::HSTRING;

    #[test]
    fn the_words_of_an_entry_are_plain() {
        for (from, to) in [
            ("&Open", "Open"),
            ("S&ave && close\tCtrl+S", "Save & close"),
            ("開く(&O)", "開く"),
            ("Pack (&fast)", "Pack (fast)"),
            ("Trailing &", "Trailing"),
            ("&&&Both", "&Both"),
            ("", ""),
        ] {
            assert_eq!(label(from), to, "{from}")
        }
    }
    #[test]
    fn a_menu_is_read_as_far_as_it_makes_sense() {
        unsafe {
            let menu = CreatePopupMenu().unwrap();
            let add = |menu, how, id: usize, text: &str| {
                let done = AppendMenuW(menu, how, id, &HSTRING::from(text));
                assert!(done.is_ok(), "{text} {id} {how:?}: {done:?}")
            };
            let inner = CreatePopupMenu().unwrap();
            let empty = CreatePopupMenu().unwrap();
            add(menu, MF_SEPARATOR, 0, "");
            add(menu, MF_STRING, 1, "&First");
            add(menu, MF_STRING | MF_CHECKED, 2, "On");
            add(menu, MF_SEPARATOR, 0, "");
            add(menu, MF_SEPARATOR, 0, "");
            add(menu, MF_STRING | MF_GRAYED, 3, "Off");
            add(menu, MF_OWNERDRAW, 4, "drawn");
            add(menu, MF_STRING, 5, "  ");
            add(menu, MF_STRING, 0x9000, "Not its number");
            add(menu, MF_POPUP, inner.0 as usize, "More");
            add(menu, MF_POPUP, empty.0 as usize, "Nothing behind it");
            let filled = std::cell::Cell::new(0);
            let opens = |menu: HMENU, _| {
                if menu == inner && filled.replace(filled.get() + 1) == 0 {
                    add(menu, MF_STRING, 9, "Within")
                }
            };
            let rows = read(menu, 16, &opens);
            let names: Vec<_> = rows.iter().map(|r| (&*r.name, r.id, r.group)).collect();
            assert_eq!(
                names,
                [
                    ("First", 0, false),
                    ("On", 1, false),
                    ("Off", 2, true),
                    ("More", 0, false)
                ]
            );
            assert_eq!((rows[1].on, rows[2].off), (Some(true), true));
            assert_eq!((rows[3].more.len(), rows[3].more[0].id), (1, 8));
            // One that has a thousand. Windows takes few more.
            let many = CreatePopupMenu().unwrap();
            for i in 1..1000 {
                add(many, MF_STRING, i, "One")
            }
            assert_eq!(read(many, 16, &|_, _| ()).len(), MOST);
            for menu in [menu, many] {
                DestroyMenu(menu).unwrap()
            }
        }
    }
}
