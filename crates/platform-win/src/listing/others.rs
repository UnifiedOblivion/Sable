//! Libraries of other makers that Windows brings into a process which only
//! asks it for an icon, or to open a file. They run in the guest of Files and
//! in no other process of Sable's, so they are kept out here.
use std::{
    collections::{HashMap, HashSet},
    ffi::c_void,
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Com::*, Registry::*, SystemInformation::GetWindowsDirectoryW},
        UI::Shell::*,
    },
};

/// Stands in for a class that is not to be loaded, and makes nothing.
#[implement(IClassFactory)]
struct Nobody;
impl IClassFactory_Impl for Nobody_Impl {
    fn CreateInstance(&self, _: Ref<IUnknown>, _: *const GUID, _: *mut *mut c_void) -> Result<()> {
        Err(CLASS_E_CLASSNOTAVAILABLE.into())
    }
    fn LockServer(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}
/// Classes that no code on this thread gets, for as long as this lives.
#[derive(Default)]
pub struct KeptOut {
    classes: HashSet<u128>,
    tickets: Vec<u32>,
}
impl KeptOut {
    pub fn add(&mut self, classes: impl IntoIterator<Item = u128>) {
        for class in classes {
            if !self.classes.insert(class) {
                continue;
            }
            let nobody: IUnknown = Nobody.into();
            let id = GUID::from_u128(class);
            // Only this thread sees it: others go on to load what they need.
            let made = unsafe {
                CoRegisterClassObject(&id, &nobody, CLSCTX_INPROC_SERVER, REGCLS_MULTIPLEUSE)
            };
            self.tickets.extend(made)
        }
    }
    /// Whoever would draw the icon for a type of file. Windows then takes the
    /// one the registry names for it.
    pub fn of_icons(ending: &str) -> Self {
        let mut out = Self::default();
        out.add(draws(ending));
        out
    }
    /// The same for one file. An app of the Store is none.
    pub fn of_icon(path: &Path) -> Self {
        if !path.is_absolute() {
            return Self::default();
        }
        Self::of_icons(&looks_like(path))
    }
}
impl Drop for KeptOut {
    fn drop(&mut self) {
        for ticket in &self.tickets {
            unsafe {
                let _ = CoRevokeClassObject(*ticket);
            }
        }
    }
}
/// Who draws the icons of a type. A folder of programs asks it for each of
/// them, so it is known for a while. Somebody may be installed at any time.
fn draws(ending: &str) -> Option<u128> {
    const LASTS: Duration = Duration::from_secs(30);
    type Known = HashMap<String, (Instant, Option<u128>)>;
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    let known = || KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let last = known().as_ref().and_then(|k| k.get(ending).copied());
    if let Some((_, class)) = last.filter(|(at, _)| at.elapsed() < LASTS) {
        return class;
    }
    let found = class(ending, ASSOCSTR_SHELLEXTENSION, w!("IconHandler"));
    let mut known = known();
    let all = known.get_or_insert_default();
    if all.len() >= 512 {
        all.clear()
    }
    all.insert(ending.into(), (Instant::now(), found));
    found
}
/// Whether opening this file runs a library of another maker in the process
/// that asks for it. Most name a program instead.
pub fn opens_inside(path: &Path) -> bool {
    let _apartment = crate::Apartment::enter();
    let ending = looks_like(path);
    [ASSOCSTR_DELEGATEEXECUTE, ASSOCSTR_DROPTARGET]
        .into_iter()
        .any(|what| class(&ending, what, PCWSTR::null()).is_some())
}
/// What to start in place of such a file, with its words: Explorer, which
/// opens it as a double click does, in a process of its own.
pub fn opens_outside(path: &Path) -> Option<(String, String)> {
    let text = path.to_string_lossy();
    let is_program = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    if is_program || !path.is_absolute() || text.contains('"') || !opens_inside(path) {
        return None;
    }
    let explorer = crate::folders::windows_folder().join("explorer.exe");
    Some((explorer.display().to_string(), format!("\"{text}\"")))
}
/// The ending of a file, or of what a shortcut leads to.
fn looks_like(path: &Path) -> String {
    let ending = |path: &Path| path.extension().map(|e| e.to_string_lossy().to_lowercase());
    let own = ending(path).unwrap_or_default();
    let to = (own == "lnk").then(|| super::open::target(path)).flatten();
    to.map_or(own, |to| ending(&to).unwrap_or_default())
}
/// The class Windows has for something about a type of file, where that is a
/// library and none of Windows' own.
fn class(ending: &str, what: ASSOCSTR, place: PCWSTR) -> Option<u128> {
    if ending.is_empty() {
        return None;
    }
    let mut to = [0u16; 64];
    let mut n = to.len() as u32;
    let ending = HSTRING::from(format!(".{ending}"));
    let how = ASSOCF_INIT_DEFAULTTOSTAR | ASSOCF_NOTRUNCATE;
    let out = Some(PWSTR(to.as_mut_ptr()));
    let asked = unsafe { AssocQueryStringW(how, what, &ending, place, out, &mut n) };
    if asked != S_OK {
        return None;
    }
    let id = unsafe { CLSIDFromString(PCWSTR(to.as_ptr())) }.ok()?;
    is_of_others(&id).then(|| id.to_u128())
}
fn is_of_others(id: &GUID) -> bool {
    let mut to = [0u16; 1024];
    let mut size = size_of_val(&to) as u32;
    let mut windows = [0u16; 260];
    let found = unsafe {
        RegGetValueW(
            HKEY_CLASSES_ROOT,
            &HSTRING::from(format!(r"CLSID\{{{id:?}}}\InprocServer32")),
            PCWSTR::null(),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            None,
            Some(to.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if found != ERROR_SUCCESS {
        return false;
    }
    let end = to.iter().position(|u| *u == 0).unwrap_or(0);
    let library = String::from_utf16_lossy(&to[..end]).to_lowercase();
    let library = library.trim_matches('"');
    let n = unsafe { GetWindowsDirectoryW(Some(&mut windows)) } as usize;
    let windows = String::from_utf16_lossy(&windows[..n]).to_lowercase();
    let there = Path::new(library);
    if there.is_absolute() && !there.starts_with(&windows) {
        return true;
    }
    // Some put theirs among those of Windows.
    let there = Path::new(&windows).join("system32").join(there);
    let maker = crate::discovery::version_text(&there, "CompanyName");
    maker.is_some_and(|m| !m.starts_with("Microsoft"))
}

#[test]
#[ignore = "Measures. Run by name"]
fn lab_of_keeping_others_out() {
    use windows::Win32::System::{ProcessStatus::*, Threading::GetCurrentProcess};
    let _apartment = crate::Apartment::enter();
    let holds = || unsafe {
        let mut all = PROCESS_MEMORY_COUNTERS_EX::default();
        let size = size_of_val(&all) as u32;
        GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut all).cast(), size).unwrap();
        all.PrivateUsage as f64 / 1024.
    };
    // Windows' icons are asked for first, as in every Sable that runs.
    crate::icons::extract(r"C:\Windows\explorer.exe").unwrap();
    let before = holds();
    for ending in ["exe", "lnk", "ico"] {
        drop(KeptOut::of_icons(ending))
    }
    println!("it holds {:.0} KiB more after three", holds() - before);
    let all = ["txt", "png", "pdf", "docx", "zip", "mp3", "html", "lnk"];
    let time = |work: &mut dyn FnMut()| {
        let from = std::time::Instant::now();
        (0..100).for_each(|_| work());
        from.elapsed().as_secs_f64() * 1e6 / 100.
    };
    for ending in all {
        let handler = w!("IconHandler");
        let first = time(&mut || {
            let _ = class(ending, ASSOCSTR_SHELLEXTENSION, handler);
        });
        let again = time(&mut || drop(KeptOut::of_icons(ending)));
        let path = format!(r"C:\a.{ending}");
        let open = time(&mut || {
            let _ = opens_inside(Path::new(&path));
        });
        println!("{ending}: icon {first:.0} µs, again {again:.1} µs, open {open:.0} µs")
    }
}
#[test]
fn windows_own_are_let_in() {
    // Shortcuts have an icon handler of Windows'.
    assert_eq!(
        class("lnk", ASSOCSTR_SHELLEXTENSION, w!("IconHandler")),
        None
    );
    assert!(!opens_inside(Path::new(r"C:\a.txt")) && !opens_inside(Path::new(r"C:\none")));
    // The class of a shortcut, and one that nobody has.
    assert!(!is_of_others(&GUID::from_u128(
        0x00021401_0000_0000_c000_000000000046
    )));
    assert!(!is_of_others(&GUID::from_u128(
        0x5ab1e000_0dd0_4e55_a0a0_0000000000ff
    )))
}
