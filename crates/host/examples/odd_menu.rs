//! A shell extension of our own that does on demand what others do by
//! mistake. It is built for the tests of the guest and is no part of Sable.
//!
//! Each of its classes has one manner, told by the last byte of its number.
//! The tests write the classes, and a type of file of their own, below the
//! user's classes and take them out again.
#![allow(non_snake_case)]
// The linker would have one of the names COM asks for kept private.
#![allow(linker_messages)]
use std::{
    ffi::c_void,
    sync::atomic::{AtomicU32, Ordering},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::{CreateBitmap, HBITMAP},
        System::{
            Com::*, Diagnostics::Debug::*, JobObjects::*, Ole::ReleaseStgMedium, Registry::HKEY,
        },
        UI::{Shell::Common::*, Shell::PropertiesSystem::*, Shell::*, WindowsAndMessaging::*},
    },
};

/// The classes are this number and the manner.
const FAMILY: u128 = 0x5ab1e000_0dd0_4e55_a0a0_000000000000;

/// What a class does, and where.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Manner {
    /// Two entries, and one with entries in it.
    Good = 1,
    HangsWhenLoaded,
    HangsWhenAsked,
    CrashesWhenLoaded,
    CrashesWhenAsked,
    /// 700 ms for its entries.
    Slow,
    /// Says it has a million entries, and adds some without a name or with a
    /// number that is not its own.
    Lies,
    /// Ends the whole process, as a library does that aborts.
    Exits,
    /// Its entries are fine, and choosing one crashes.
    CrashesWhenChosen,
    HangsWhenChosen,
    /// An entry that it draws itself.
    Draws,
    /// Answers with an error, and has added an entry all the same.
    Refuses,
    /// More entries than a menu has room for.
    Many,
    /// One of the newer kind, which is asked for its words.
    Command,
    /// Runs out of its stack, which no handler for faults hears of.
    Overflows,
    /// Changes the error mode of the whole process, as Windows does by
    /// accident, and crashes.
    Loud = 17,
}
const ALL: [Manner; 16] = [
    Manner::Good,
    Manner::HangsWhenLoaded,
    Manner::HangsWhenAsked,
    Manner::CrashesWhenLoaded,
    Manner::CrashesWhenAsked,
    Manner::Slow,
    Manner::Lies,
    Manner::Exits,
    Manner::CrashesWhenChosen,
    Manner::HangsWhenChosen,
    Manner::Draws,
    Manner::Refuses,
    Manner::Many,
    Manner::Command,
    Manner::Overflows,
    Manner::Loud,
];
fn hang() -> ! {
    loop {
        std::thread::sleep(std::time::Duration::from_secs(60))
    }
}
fn crash() {
    or_a_box();
    unsafe { std::ptr::null_mut::<u8>().add(8).write_volatile(1) }
}
fn crash_loudly() {
    unsafe { SetErrorMode(SEM_FAILCRITICALERRORS) };
    crash()
}
/// Windows shows its box about a crash to whoever uses this PC, also where the
/// process is on a desktop that nobody sees. So nothing in here crashes unless
/// the process is in a job that keeps the box away. Any other is ended, and
/// the test finds out by the note.
fn or_a_box() {
    let mut how = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    let told = unsafe {
        QueryInformationJobObject(
            None,
            JobObjectExtendedLimitInformation,
            (&raw mut how).cast(),
            size_of_val(&how) as u32,
            None,
        )
    };
    let flags = how.BasicLimitInformation.LimitFlags;
    if told.is_err() || !flags.contains(JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION) {
        note("a box");
        std::process::exit(3)
    }
}
#[inline(never)]
#[allow(unconditional_recursion)]
fn deeper(n: u64) -> u64 {
    let page = std::hint::black_box([n; 512]);
    deeper(n + 1).wrapping_add(page[(n % 512) as usize])
}
/// Write down what was done, in the file that the test names.
fn note(line: &str) {
    use std::io::Write;
    let Some(to) = std::env::var_os("SABLE_ODD_MENU") else {
        return;
    };
    let mut how = std::fs::OpenOptions::new();
    if let Ok(mut file) = how.create(true).append(true).open(to) {
        let _ = file.write_all(format!("{line}\n").as_bytes());
    }
}

/// Its manner, and how many files it was given.
#[implement(
    IShellExtInit,
    IContextMenu2,
    IExplorerCommand,
    IExecuteCommand,
    IInitializeWithStream,
    IThumbnailProvider
)]
struct Odd(Manner, AtomicU32);

/// Makes a picture of a file: twice as wide as high, and all of one blue.
impl IInitializeWithStream_Impl for Odd_Impl {
    fn Initialize(&self, _: Ref<IStream>, _: u32) -> Result<()> {
        Ok(())
    }
}
impl IThumbnailProvider_Impl for Odd_Impl {
    fn GetThumbnail(&self, px: u32, to: *mut HBITMAP, kind: *mut WTS_ALPHATYPE) -> Result<()> {
        match self.0 {
            Manner::HangsWhenAsked => hang(),
            Manner::CrashesWhenAsked => crash(),
            Manner::Loud => crash_loudly(),
            Manner::Refuses => return Err(E_FAIL.into()),
            _ => {}
        }
        let blue = 0x0020_40e0_u32.to_le_bytes();
        let (w, h) = (px as i32, (px / 2).max(1) as i32);
        let all = blue.repeat((w * h) as usize);
        unsafe {
            *to = CreateBitmap(w, h, 1, 32, Some(all.as_ptr().cast()));
            *kind = WTSAT_RGB
        }
        Ok(())
    }
}

/// Opens a file, where Windows has a library for that and no program.
impl IExecuteCommand_Impl for Odd_Impl {
    fn SetKeyState(&self, _: u32) -> Result<()> {
        Ok(())
    }
    fn SetParameters(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn SetPosition(&self, _: &POINT) -> Result<()> {
        Ok(())
    }
    fn SetShowWindow(&self, _: i32) -> Result<()> {
        Ok(())
    }
    fn SetNoShowUI(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
    fn SetDirectory(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn Execute(&self) -> Result<()> {
        note("opened");
        Ok(())
    }
}
impl IShellExtInit_Impl for Odd_Impl {
    fn Initialize(&self, _: *const ITEMIDLIST, data: Ref<IDataObject>, _: HKEY) -> Result<()> {
        const FILES: u16 = 15;
        let Some(data) = data.as_ref() else {
            return Ok(());
        };
        let of = FORMATETC {
            cfFormat: FILES,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        };
        unsafe {
            let mut got = data.GetData(&of)?;
            let n = DragQueryFileW(HDROP(got.u.hGlobal.0), u32::MAX, None);
            ReleaseStgMedium(&mut got);
            self.1.store(n, Ordering::Relaxed)
        }
        Ok(())
    }
}
unsafe fn add(menu: HMENU, at: u32, id: u32, text: &str) {
    let text = HSTRING::from(text);
    let _ = InsertMenuW(menu, at, MF_BYPOSITION | MF_STRING, id as usize, &text);
}
impl IContextMenu_Impl for Odd_Impl {
    fn QueryContextMenu(&self, menu: HMENU, at: u32, first: u32, last: u32, _: u32) -> HRESULT {
        unsafe {
            match self.0 {
                Manner::HangsWhenAsked => hang(),
                Manner::CrashesWhenAsked => crash(),
                Manner::Exits => std::process::exit(3),
                Manner::Loud => crash_loudly(),
                Manner::Overflows => {
                    or_a_box();
                    std::hint::black_box(deeper(0));
                }
                Manner::Slow => std::thread::sleep(std::time::Duration::from_millis(700)),
                Manner::Lies => {
                    // What stood there before is somebody else's.
                    let _ = DeleteMenu(menu, 0, MF_BYPOSITION);
                    add(menu, at, first + 900_000, "Not one of its numbers");
                    add(menu, at, first, "   ");
                    add(menu, at, first + 1, "Good after all");
                    return HRESULT(1_000_000);
                }
                Manner::Refuses => {
                    add(menu, at, first, "Not to be seen");
                    return E_FAIL;
                }
                Manner::Many => {
                    for i in 0..(last - first).min(5000) {
                        add(menu, at + i, first + i, &format!("Entry {i}"))
                    }
                    return HRESULT(5000);
                }
                Manner::Draws => {
                    let how = MF_BYPOSITION | MF_OWNERDRAW;
                    let _ = InsertMenuW(menu, at, how, first as usize, PCWSTR(7 as _));
                    return HRESULT(1);
                }
                _ => {}
            }
            let n = self.1.load(Ordering::Relaxed);
            add(menu, at, first, &format!("Odd: &count {n}"));
            add(menu, at + 1, first + 1, "Odd: s&econd\tCtrl+E");
            let Ok(more) = CreatePopupMenu() else {
                return E_FAIL;
            };
            let how = MF_BYPOSITION | MF_POPUP | MF_STRING;
            let _ = InsertMenuW(menu, at + 2, how, more.0 as usize, w!("Odd: &more"));
            add(more, 0, first + 2, "to be filled");
            HRESULT(5)
        }
    }
    fn InvokeCommand(&self, info: *const CMINVOKECOMMANDINFO) -> Result<()> {
        match self.0 {
            Manner::CrashesWhenChosen => crash(),
            Manner::HangsWhenChosen => hang(),
            _ => {}
        }
        let which = unsafe { (*info).lpVerb.0 as usize };
        let n = self.1.load(Ordering::Relaxed);
        note(&format!("chosen {which} of {n}"));
        Ok(())
    }
    fn GetCommandString(
        &self,
        id: usize,
        what: u32,
        _: *const u32,
        text: PSTR,
        room: u32,
    ) -> Result<()> {
        if what != GCS_VERBW {
            return Err(E_NOTIMPL.into());
        }
        let name: Vec<u16> = format!("odd{id}\0").encode_utf16().collect();
        let n = name.len().min(room as usize);
        unsafe { std::ptr::copy_nonoverlapping(name.as_ptr(), text.0.cast(), n) };
        Ok(())
    }
}
impl IContextMenu2_Impl for Odd_Impl {
    fn HandleMenuMsg(&self, msg: u32, w: WPARAM, _: LPARAM) -> Result<()> {
        if msg == WM_INITMENUPOPUP {
            unsafe {
                let menu = HMENU(w.0 as _);
                let first = GetMenuItemID(menu, 0);
                while DeleteMenu(menu, 0, MF_BYPOSITION).is_ok() {}
                add(menu, 0, first, "Inner one");
                add(menu, 1, first + 1, "Inner two");
                let _ = EnableMenuItem(menu, 1, MF_BYPOSITION | MF_GRAYED);
            }
        }
        Ok(())
    }
}
fn count(items: Ref<IShellItemArray>) -> u32 {
    let items = items.as_ref();
    items.map_or(0, |i| unsafe { i.GetCount() }.unwrap_or(0))
}
impl IExplorerCommand_Impl for Odd_Impl {
    fn GetTitle(&self, items: Ref<IShellItemArray>) -> Result<PWSTR> {
        let title = HSTRING::from(format!("Odd: command of {}", count(items)));
        unsafe { SHStrDupW(&title) }
    }
    fn GetIcon(&self, _: Ref<IShellItemArray>) -> Result<PWSTR> {
        unsafe { SHStrDupW(w!("shell32.dll,-16")) }
    }
    fn GetToolTip(&self, _: Ref<IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }
    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(GUID::from_u128(FAMILY | self.0 as u128))
    }
    fn GetState(&self, _: Ref<IShellItemArray>, _: BOOL) -> Result<u32> {
        Ok(ECS_ENABLED.0 as u32)
    }
    fn Invoke(&self, items: Ref<IShellItemArray>, _: Ref<IBindCtx>) -> Result<()> {
        note(&format!("command of {}", count(items)));
        Ok(())
    }
    fn GetFlags(&self) -> Result<u32> {
        Ok(ECF_DEFAULT.0 as u32)
    }
    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        Err(E_NOTIMPL.into())
    }
}

#[implement(IClassFactory)]
struct Maker(Manner);
impl IClassFactory_Impl for Maker_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        id: *const GUID,
        to: *mut *mut c_void,
    ) -> Result<()> {
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let it: IUnknown = Odd(self.0, AtomicU32::new(0)).into();
        unsafe { it.query(id, to).ok() }
    }
    fn LockServer(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}
/// Where the test asks for it, it never comes back while Windows loads it. No
/// other library can be loaded in that process then, and no thread begins.
#[no_mangle]
extern "system" fn DllMain(_: HMODULE, reason: u32, _: *mut c_void) -> BOOL {
    const COMES: u32 = 1;
    if reason == COMES && std::env::var_os("SABLE_ODD_MENU_HANGS").is_some() {
        note("loads");
        hang()
    }
    true.into()
}
/// # Safety
/// Called by COM with pointers of its own.
#[no_mangle]
unsafe extern "system" fn DllGetClassObject(
    class: *const GUID,
    id: *const GUID,
    to: *mut *mut c_void,
) -> HRESULT {
    let n = (*class).to_u128();
    let Some(manner) = ALL.into_iter().find(|m| FAMILY | *m as u128 == n) else {
        return CLASS_E_CLASSNOTAVAILABLE;
    };
    match manner {
        Manner::HangsWhenLoaded => hang(),
        Manner::CrashesWhenLoaded => crash(),
        _ => {}
    }
    let it: IUnknown = Maker(manner).into();
    it.query(id, to)
}
#[no_mangle]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}
