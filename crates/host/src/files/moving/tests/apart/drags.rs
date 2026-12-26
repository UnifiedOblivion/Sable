//! Another program that drags something over a window of the test. Nobody's
//! pointer is moved: it calls the window from its own process, as Windows'
//! loop does there, and waits for its answers.
use super::*;
use std::rc::Rc;
use windows::Win32::{Foundation::POINTL, System::SystemServices::MODIFIERKEYS_FLAGS};

/// By this it finds the window.
fn name(who: u32) -> IMoniker {
    let item = HSTRING::from(format!("sable-files-door-{who}"));
    unsafe { CreateItemMoniker(windows::core::w!("!"), &item) }.unwrap()
}
/// Let others find a window by the number of this process, for as long as
/// this lives.
pub struct Shown(u32);
impl Shown {
    pub fn new(target: &IDropTarget) -> Self {
        let name = name(std::process::id());
        let table = unsafe { GetRunningObjectTable(0) }.unwrap();
        Self(unsafe { table.Register(ROT_FLAGS(1), target, &name) }.unwrap())
    }
}
impl Drop for Shown {
    fn drop(&mut self) {
        unsafe {
            let _ = GetRunningObjectTable(0).and_then(|t| t.Revoke(self.0));
        }
    }
}

/// What it drags, by the words in `what`:
/// - `promises`: files nobody has written yet, and with `slow` it takes
///   [`UNPACKS`] for each. `words`: a text. Else files.
/// - `copies`: they may only be copied.
/// - `later`: whoever takes them may read them after the drop.
/// - `once`: it removes its files as soon as it has an answer.
/// - `heeds`: it does so only where it is told that they were copied.
/// - `unpacks`: the first is a folder of its own, and that is all it names
///   until they are let go. Then it writes the others and names those. With
///   `silent` it names nothing before that, with `slow` it takes [`UNPACKS`],
///   and with `nothing` or `empty` it names none or the folder once more.
///
/// Then it does what the lines say: `over x y keys`, `drop x y keys` and
/// `leave`.
pub fn run(what: &str, mut files: Vec<PathBuf>) {
    let has = |word| what.split(' ').any(|w| w == word);
    let later = has("later").then(|| Cell::new(false));
    let dropped = Rc::new(Cell::new(false));
    let own = has("unpacks").then(|| files.remove(0));
    let texts = || files.iter().map(|f| f.display().to_string());
    let object: IDataObject = if let Some(own) = own {
        let files = files.clone();
        let own = vec![own];
        Unpacks {
            before: if has("silent") { vec![] } else { own.clone() },
            after: match has("nothing") || has("empty") {
                true if has("empty") => own,
                true => vec![],
                false => files,
            },
            dropped: dropped.clone(),
            takes: match has("slow") {
                true => UNPACKS,
                false => Duration::ZERO,
            },
        }
        .into()
    } else if has("promises") {
        let all = texts().collect();
        let takes = match has("slow") {
            true => UNPACKS,
            false => Duration::ZERO,
        };
        Promises { all, later, takes }.into()
    } else if has("words") {
        Text(texts().collect()).into()
    } else {
        let files = files.clone();
        let wants = 0;
        Files {
            files,
            wants,
            later,
        }
        .into()
    };
    let may = if has("copies") { 1 } else { 7 };
    say("ready");
    let who = told().parse().unwrap();
    let target: IDropTarget = unsafe {
        let found = GetRunningObjectTable(0).unwrap().GetObject(&name(who));
        windows::core::Interface::cast(&found.unwrap()).unwrap()
    };
    let mut over = false;
    loop {
        let line = told();
        let mut words = line.split(' ');
        let what = words.next().unwrap_or_default().to_owned();
        let mut number = || words.next().map_or(0, |n| n.parse::<i32>().unwrap());
        let at = POINTL {
            x: number(),
            y: number(),
        };
        let keys = MODIFIERKEYS_FLAGS(number() as u32);
        let mut effect = DROPEFFECT(may);
        unsafe {
            match &*what {
                "over" if !over => {
                    over = true;
                    target.DragEnter(&object, keys, at, &mut effect).unwrap()
                }
                "over" => target.DragOver(keys, at, &mut effect).unwrap(),
                "leave" => {
                    over = false;
                    target.DragLeave().unwrap()
                }
                "drop" => {
                    over = false;
                    dropped.set(true);
                    target.Drop(&object, keys, at, &mut effect).unwrap()
                }
                _ => return,
            }
        }
        let heeds = has("heeds") && effect == DROPEFFECT_COPY;
        if what == "drop" && (has("once") || heeds) {
            let gone = files.iter().all(|f| std::fs::remove_file(f).is_ok());
            say(&format!("removed {gone}"))
        }
        say(&format!("{what} {}", effect.0))
    }
}

/// So long an archive takes to unpack.
pub const UNPACKS: Duration = Duration::from_secs(3);
/// An archive. Its files are written when it is asked for them after they
/// were let go, and nobody in this program does anything meanwhile.
#[implement(IDataObject, Agile = false)]
struct Unpacks {
    /// What it names while it is dragged, and what then.
    before: Vec<PathBuf>,
    after: Vec<PathBuf>,
    dropped: Rc<Cell<bool>>,
    takes: Duration,
}
object!(
    Unpacks_Impl,
    |me: &Unpacks_Impl, f: &FORMATETC| {
        if f.cfFormat != CF_HDROP.0 {
            return Err(DV_E_FORMATETC.into());
        }
        let files = match me.dropped.get() {
            false => &me.before,
            true => {
                std::thread::sleep(me.takes);
                for file in me.after.iter().filter(|f| !f.exists()) {
                    let name = file.file_name().unwrap();
                    std::fs::write(file, name.to_str().unwrap()).unwrap()
                }
                &me.after
            }
        };
        match files.is_empty() {
            true => Err(E_FAIL.into()),
            false => Ok(memory(&platform_win::exchange::list_of(files))),
        }
    },
    hears,
    vec![of("files", -1, TYMED_HGLOBAL)]
);

/// A text without a file.
#[implement(IDataObject, Agile = false)]
struct Text(String);
fn text() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_UNICODETEXT.0,
        ..of("files", -1, TYMED_HGLOBAL)
    }
}
object!(
    Text_Impl,
    |me: &Text_Impl, f: &FORMATETC| match f.cfFormat == CF_UNICODETEXT.0 {
        true => {
            let units = me.0.encode_utf16().chain([0]);
            Ok(memory(
                &units.flat_map(u16::to_le_bytes).collect::<Vec<u8>>(),
            ))
        }
        false => Err(DV_E_FORMATETC.into()),
    },
    hears,
    vec![text()]
);

macro_rules! later {
    ($name:ident) => {
        #[allow(non_snake_case)]
        impl IDataObjectAsyncCapability_Impl for $name {
            fn SetAsyncMode(&self, _: BOOL) -> Result<()> {
                Ok(())
            }
            fn GetAsyncMode(&self) -> Result<BOOL> {
                Ok(self.later.is_some().into())
            }
            fn StartOperation(&self, _: windows::core::Ref<IBindCtx>) -> Result<()> {
                self.later.as_ref().ok_or(E_FAIL)?.set(true);
                Ok(())
            }
            fn InOperation(&self) -> Result<BOOL> {
                Ok(self.later.as_ref().is_some_and(|l| l.get()).into())
            }
            fn EndOperation(
                &self,
                how: HRESULT,
                _: windows::core::Ref<IBindCtx>,
                effect: u32,
            ) -> Result<()> {
                self.later.as_ref().ok_or(E_FAIL)?.set(false);
                say(&format!("read {} {effect}", how.is_ok()));
                Ok(())
            }
        }
    };
}
later!(Files_Impl);
later!(Promises_Impl);
