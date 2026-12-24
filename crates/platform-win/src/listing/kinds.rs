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
    core::{implement, Interface, HSTRING},
    Win32::{
        Storage::FileSystem::*,
        System::Com::{CreateBindCtx, IBindCtx},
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
/// Stands for a folder where the ending of a file is asked for. No ending has
/// this sign, and neither has it the one of a path.
pub const ANY_FOLDER: &str = "\\";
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
/// kept: the next folder has them at no cost. [`ANY_FOLDER`] and the path of
/// a folder, a drive or a place are asked for in the same way.
pub fn kind(ending: &str, px: u32) -> Kind {
    if let Some(kind) = known_kind(ending, px) {
        return kind;
    }
    // Nobody waits for this with the list held.
    let kind = ask(ending, px);
    let mut known = known();
    let all = known.get_or_insert_default();
    if all.len() >= 2048 {
        all.clear()
    }
    all.insert((ending.into(), px), kind.clone());
    kind
}
fn known() -> std::sync::MutexGuard<'static, Option<Known>> {
    KNOWN.lock().unwrap_or_else(|e| e.into_inner())
}
/// The same, if it has been asked before. Nobody waits for this one.
pub fn known_kind(ending: &str, px: u32) -> Option<Kind> {
    known().as_ref()?.get(&(ending.into(), px)).cloned()
}
/// Forget everything: the user gave a type to another program, or the size
/// of the icons changed.
pub fn forget_kinds() {
    *known() = None
}
/// Tells a window with a message when a type is given to another program.
/// Until this is dropped. The shell reports it, so nothing is looked up.
pub struct TypesWatch(u32);
impl TypesWatch {
    pub fn new(window: HWND, message: u32) -> Option<Self> {
        let all = SHChangeNotifyEntry {
            pidl: std::ptr::null_mut(),
            fRecursive: true.into(),
        };
        // The old way of delivery: there is nothing in it to be taken.
        let id = unsafe {
            SHChangeNotifyRegister(
                window,
                SHCNRF_ShellLevel,
                SHCNE_ASSOCCHANGED.0 as i32,
                message,
                1,
                &all,
            )
        };
        (id != 0).then_some(Self(id))
    }
}
impl Drop for TypesWatch {
    fn drop(&mut self) {
        unsafe {
            let _ = SHChangeNotifyDeregister(self.0);
        }
    }
}
fn ask(ending: &str, px: u32) -> Kind {
    waits::may();
    // Without one the shell answers for some types and not for others.
    let _apartment = Apartment::enter();
    let folder = ending == ANY_FOLDER;
    if !folder && ending.contains(['\\', ':']) {
        return Kind {
            words: "".into(),
            icon: own_icon(Path::new(ending), px).map(Arc::new),
        };
    }
    let _others = KeptOut::of_icons(ending);
    let blank = blank();
    let name: String = if ending.is_empty() || folder {
        "file".into()
    } else {
        format!("file.{ending}")
    };
    let mut info = SHFILEINFOW::default();
    let found = unsafe {
        SHGetFileInfoW(
            &HSTRING::from(name.as_str()),
            if folder {
                FILE_ATTRIBUTE_DIRECTORY
            } else {
                FILE_ATTRIBUTE_NORMAL
            },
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
            .then(|| {
                // An app from the Store is not asked by the call above, and
                // its files come out as blank sheets. A name without an
                // ending belongs to no app, and its sheet is blank.
                let ask = !ending.is_empty() && !folder && info.iIcon == blank;
                let stored = ask.then(|| of_an_app(&name, px));
                stored.flatten().or_else(|| from_sheet(info.iIcon, px))
            })
            .flatten()
            .map(Arc::new),
    }
}
/// The place of the blank sheet among Windows' icons. Asked before anything
/// else, and by one thread while the others wait: the shell makes its sheets
/// of icons with the first question, and whoever asks meanwhile gets none.
fn blank() -> i32 {
    static BLANK: std::sync::OnceLock<i32> = std::sync::OnceLock::new();
    *BLANK.get_or_init(|| {
        let mut info = SHFILEINFOW::default();
        unsafe {
            SHGetFileInfoW(
                windows::core::w!("file.no-such-type"),
                FILE_ATTRIBUTE_NORMAL,
                Some(&mut info),
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_USEFILEATTRIBUTES | SHGFI_SYSICONINDEX,
            );
        }
        info.iIcon
    })
}
/// A file that is only spoken of, or a folder. The shell takes it as it would
/// a real one and looks for none.
#[implement(IFileSystemBindData)]
struct Spoken {
    folder: bool,
}
impl IFileSystemBindData_Impl for Spoken_Impl {
    fn SetFindData(&self, _: *const WIN32_FIND_DATAW) -> windows::core::Result<()> {
        Ok(())
    }
    fn GetFindData(&self, out: *mut WIN32_FIND_DATAW) -> windows::core::Result<()> {
        let is = if self.folder {
            FILE_ATTRIBUTE_DIRECTORY
        } else {
            FILE_ATTRIBUTE_NORMAL
        };
        unsafe {
            *out = WIN32_FIND_DATAW {
                dwFileAttributes: is.0,
                ..Default::default()
            }
        }
        Ok(())
    }
}
/// What a name is read with, so that nobody looks for the file on its drive.
pub(crate) fn unseen(folder: bool) -> windows::core::Result<IBindCtx> {
    unsafe {
        let with = CreateBindCtx(0)?;
        let file: IFileSystemBindData = Spoken { folder }.into();
        with.RegisterObjectParam(windows::core::w!("File System Bind Data"), &file)?;
        Ok(with)
    }
}
fn of_an_app(name: &str, px: u32) -> Option<Image> {
    unsafe {
        let with = unseen(false).ok()?;
        let path = HSTRING::from(format!(r"C:\{name}"));
        let item: IShellItem = SHCreateItemFromParsingName(&path, &with).ok()?;
        icon_of(&item, px)
    }
}
unsafe fn icon_of(item: &IShellItem, px: u32) -> Option<Image> {
    let maker: IShellItemImageFactory = item.cast().ok()?;
    let size = SIZE {
        cx: px as i32,
        cy: px as i32,
    };
    let bitmap = Bitmap(maker.GetImage(size, SIIGBF_ICONONLY).ok()?);
    icons::image_of(&bitmap)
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
    let middle = [SHIL_LARGE, SHIL_EXTRALARGE].into_iter().filter_map(exact);
    let enough = |i: &Image| i.width == px || i.width >= px * 2;
    if let Some(image) = middle.into_iter().find(enough) {
        return Some(icons::smaller(image, px));
    }
    let largest = exact(SHIL_JUMBO)?;
    if !is_in_corner(&largest) {
        return Some(icons::smaller(largest, px));
    }
    let image = exact(SHIL_EXTRALARGE)?;
    Some(if image.width > px {
        icons::smaller(image, px)
    } else {
        in_the_middle(&image, px)
    })
}
/// Not every icon was drawn large. Windows puts a smaller one into the corner
/// of its largest sheet then.
fn is_in_corner(largest: &Image) -> bool {
    // Half of the sheet is more than such a one ever has.
    let (wide, half) = (largest.width as usize, largest.width as usize / 2);
    let (pixels, _) = largest.pixels.as_chunks::<4>();
    let mut seen = pixels.iter().enumerate().filter(|(_, p)| p[3] > 0);
    seen.all(|(i, _)| i % wide < half && i / wide < half)
}
/// An icon in its own size, with nothing around it. Made larger it would
/// only be a blurred one.
fn in_the_middle(icon: &Image, px: u32) -> Image {
    let (from, side) = (((px - icon.width) / 2) as usize, px as usize);
    let mut pixels = vec![0; side * side * 4];
    let lines = icon.pixels.chunks(icon.width as usize * 4);
    for (y, line) in lines.enumerate().take(side - from) {
        let at = ((y + from) * side + from) * 4;
        pixels[at..at + line.len()].copy_from_slice(line)
    }
    Image {
        width: px,
        height: px,
        pixels,
    }
}
/// The icon a file or folder has for itself, `px` wide.
pub fn own_icon(path: &Path, px: u32) -> Option<Image> {
    waits::may();
    if is_icon_apart(path) {
        return None;
    }
    let _others = KeptOut::of_icon(path);
    blank();
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        icon_of(&item, px)
    }
}

/// Several threads ask for the first icons of a process at once.
#[test]
fn the_first_icons_are_there_for_all_who_ask() {
    let gate = std::sync::Barrier::new(8);
    let missing: Vec<String> = std::thread::scope(|s| {
        let ask = |hand: usize| {
            gate.wait();
            let all = ["", "txt", "nosuch", "zip", "mp3", "json"];
            let mut all = all.into_iter().cycle().skip(hand % 3).take(6);
            let none = all.find(|e| ask(e, 16).icon.is_none());
            none.map(|e| format!("{e:?} for {hand}"))
        };
        let hands: Vec<_> = (0..8).map(|hand| s.spawn(move || ask(hand))).collect();
        hands
            .into_iter()
            .filter_map(|h| h.join().unwrap())
            .collect()
    });
    assert!(missing.is_empty(), "no icon: {missing:?}")
}
/// Folders, drives and places are asked for as types are, and each has the
/// icon that Windows shows for it.
#[test]
fn a_folder_a_drive_and_a_place_have_icons_too() {
    let _apartment = Apartment::enter();
    let dir = super::tests::Scratch::new("own icons");
    let plain = kind(ANY_FOLDER, 32);
    assert!(!plain.words.is_empty());
    let plain = plain.icon.expect("the icon of a folder");
    let far = |other: &Image| {
        let both = plain.pixels.iter().zip(&other.pixels);
        both.filter(|(a, b)| a.abs_diff(**b) > 40).count() * 100 / plain.pixels.len()
    };
    assert!(far(&own_icon(&dir, 32).unwrap()) < 8);
    assert!(far(&kind("", 32).icon.unwrap()) > 8);
    let windows = crate::folders::windows_folder();
    let drive = windows.ancestors().last().unwrap().to_path_buf();
    for path in [drive, Place::Pc.path(), Place::Bin.path()] {
        let icon = kind(&path.to_string_lossy(), 32).icon;
        let icon = icon.unwrap_or_else(|| panic!("no icon: {}", path.display()));
        assert!(far(&icon) > 8, "{}", path.display())
    }
    assert!(kind(r"C:\there is no such folder\at all", 32)
        .icon
        .is_none());
    forget_kinds()
}
/// Every type looks as the same file does when Windows is asked about it.
#[test]
fn a_type_looks_like_a_file_of_it() {
    let _apartment = Apartment::enter();
    let dir = super::tests::Scratch::new("kinds");
    let mut seen = vec![];
    for ending in [
        "jpg", "png", "mp4", "mp3", "docx", "pdf", "txt", "zip", "nosuch",
    ] {
        let file = dir.file(&format!("file.{ending}"), 1);
        let (own, of_type) = (own_icon(&file, 32).unwrap(), kind(ending, 32).icon.unwrap());
        let same = own.pixels.iter().zip(&of_type.pixels);
        let far = same.filter(|(a, b)| a.abs_diff(**b) > 40).count();
        seen.push((ending, far * 100 / own.pixels.len()))
    }
    assert!(seen.iter().all(|s| s.1 < 8), "parts of a hundred: {seen:?}");
    forget_kinds()
}
/// What Windows has only small is not left in a corner.
#[test]
fn a_small_icon_stands_in_the_middle_of_a_large_place() {
    let small = Image {
        width: 48,
        height: 48,
        pixels: vec![255; 48 * 48 * 4],
    };
    let in_corner = |side: u32, small: u32| Image {
        width: side,
        height: side,
        pixels: (0..side * side)
            .flat_map(|i| [u8::from(i % side < small && i / side < small) * 255; 4])
            .collect(),
    };
    assert!(is_in_corner(&in_corner(256, 48)));
    assert!(!is_in_corner(&in_corner(256, 256)));
    let large = in_the_middle(&small, 73);
    let alpha = |x: usize, y: usize| large.pixels[(y * 73 + x) * 4 + 3];
    assert_eq!((alpha(11, 30), alpha(12, 30), alpha(59, 59)), (0, 255, 255));
    assert_eq!((alpha(60, 30), alpha(30, 60), large.width), (0, 0, 73))
}
#[test]
fn a_type_has_words_and_an_icon_at_every_size() {
    let _apartment = Apartment::enter();
    for px in [16, 20, 24, 32, 40, 72, 96, 108, 144, 192, 256] {
        for ending in ["txt", "zip", "", "no such type"] {
            let kind = kind(ending, px);
            let icon = kind.icon.expect("an icon");
            assert_eq!((icon.width, icon.height), (px, px), "{ending} {px}");
            // One that can be seen, for the shell hands out empty ones too.
            let seen = icon.pixels.chunks(4).filter(|p| p[3] > 200).count();
            assert!(seen as u32 > px * px / 8, "{ending:?} {px}: {seen}");
            assert!(!kind.words.is_empty())
        }
    }
    assert!(has_own_icon("exe") && !has_own_icon("txt"));
    forget_kinds()
}
