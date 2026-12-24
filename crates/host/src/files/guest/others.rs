//! The two kinds of code other makers add to a menu, each asked the way
//! Windows asks it.
use super::{
    cell::{Adds, Answer, Owner, Question},
    known::{Extension, Kind},
    rows::{self, FIRST, LAST},
    talk::{Entry, DEEP, MOST},
};
use std::sync::Arc;
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Com::*, Registry::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

pub fn made(of: &Extension) -> Box<dyn Adds> {
    let class = GUID::from_u128(of.who.class);
    match of.kind {
        Kind::Handler => Box::new(Handler {
            class,
            maker: None,
            open: None,
        }),
        Kind::Command => Box::new(Command {
            class,
            it: None,
            all: vec![],
            question: None,
        }),
    }
}

/// A menu that was filled, and whoever filled it.
pub struct Filled {
    pub menu: HMENU,
    pub by: IContextMenu,
    question: Arc<Question>,
}
impl Drop for Filled {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyMenu(self.menu);
        }
    }
}
impl Filled {
    pub fn new(by: IContextMenu, question: &Arc<Question>, how: u32) -> Result<Self> {
        let filled = Self {
            menu: unsafe { CreatePopupMenu()? },
            by,
            question: question.clone(),
        };
        let done = unsafe { filled.by.QueryContextMenu(filled.menu, 0, FIRST, LAST, how) };
        // One that failed may have written something all the same.
        done.ok()?;
        Ok(filled)
    }
    pub fn rows(&self) -> Vec<Entry> {
        let opens = |menu: HMENU, at: u32| opening(&self.by, menu, at);
        rows::read(self.menu, self.question.px, &opens)
    }
    /// The name Windows knows an entry by. Many have none.
    pub fn verb(&self, id: u32) -> Option<String> {
        let mut to = [0u16; 128];
        let text = PSTR(to.as_mut_ptr().cast());
        unsafe {
            let n = to.len() as u32 - 1;
            self.by
                .GetCommandString(id as usize, GCS_VERBW, None, text, n)
                .ok()?
        }
        let end = to.iter().position(|u| *u == 0)?;
        (end > 0).then(|| String::from_utf16_lossy(&to[..end]))
    }
    pub fn act(&self, id: u16, at: (i32, i32)) -> Result<()> {
        let owner = Owner::at(at)?;
        self.act_for(owner.0, id, at)
    }
    /// What it opens belongs to this window.
    pub fn act_for(&self, owner: HWND, id: u16, at: (i32, i32)) -> Result<()> {
        let folder = HSTRING::from(self.question.on.folder());
        // For the few that read only the older half.
        let narrow = narrow(&folder);
        let place = |wide| {
            if folder.is_empty() {
                PCWSTR::null()
            } else {
                wide
            }
        };
        let info = CMINVOKECOMMANDINFOEX {
            cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
            fMask: SEE_MASK_UNICODE | CMIC_MASK_PTINVOKE,
            hwnd: owner,
            lpVerb: PCSTR(usize::from(id) as _),
            lpVerbW: PCWSTR(usize::from(id) as _),
            lpDirectory: if folder.is_empty() {
                PCSTR::null()
            } else {
                PCSTR(narrow.as_ptr())
            },
            lpDirectoryW: place(PCWSTR(folder.as_ptr())),
            nShow: SW_SHOWNORMAL.0,
            ptInvoke: POINT { x: at.0, y: at.1 },
            ..Default::default()
        };
        unsafe { self.by.InvokeCommand((&raw const info).cast()) }
    }
}
fn narrow(text: &HSTRING) -> Vec<u8> {
    use windows::Win32::Globalization::{WideCharToMultiByte, CP_ACP};
    // It ends with a nought, for there is more room than any text takes.
    let mut out = vec![0u8; text.len() * 4 + 1];
    unsafe { WideCharToMultiByte(CP_ACP, 0, text, Some(&mut out), None, None) };
    out
}
/// Many fill what is behind an entry only when it opens.
pub fn opening(by: &IContextMenu, menu: HMENU, at: u32) {
    let (w, l) = (WPARAM(menu.0 as usize), LPARAM(at as isize));
    unsafe {
        if let Ok(by) = by.cast::<IContextMenu3>() {
            let mut out = LRESULT(0);
            let _ = by.HandleMenuMsg2(WM_INITMENUPOPUP, w, l, Some(&mut out));
        } else if let Ok(by) = by.cast::<IContextMenu2>() {
            let _ = by.HandleMenuMsg(WM_INITMENUPOPUP, w, l);
        }
    }
}

/// The old kind.
struct Handler {
    class: GUID,
    maker: Option<IClassFactory>,
    open: Option<Filled>,
}
impl Adds for Handler {
    fn load(&mut self) -> Result<()> {
        self.maker = Some(unsafe { CoGetClassObject(&self.class, CLSCTX_INPROC_SERVER, None)? });
        Ok(())
    }
    fn answer(&mut self, q: &Arc<Question>) -> Result<Answer> {
        self.open = None;
        let maker = self.maker.as_ref().ok_or(E_UNEXPECTED)?;
        let by: IContextMenu = unsafe {
            let it: IShellExtInit = maker.CreateInstance(None)?;
            let mut key = HKEY::default();
            let first = HSTRING::from(&*q.sorts.first);
            let _ = RegOpenKeyExW(HKEY_CLASSES_ROOT, &first, None, KEY_READ, &mut key);
            // The empty space has a folder and no files, and files have no
            // folder.
            let set = match q.lists.space() {
                Some(space) => it.Initialize(Some(space), None, Some(key)),
                None => it.Initialize(None, &q.lists.data()?, Some(key)),
            };
            let _ = RegCloseKey(key);
            set?;
            it.cast()?
        };
        let how = if q.lists.space().is_some() {
            CMF_NORMAL
        } else {
            CMF_ITEMMENU
        };
        let open = Filled::new(by, q, how)?;
        let rows = open.rows();
        self.open = Some(open);
        Ok(Answer::Rows(rows))
    }
    fn forget(&mut self) {
        self.open = None
    }
    fn act(&mut self, id: u16, at: (i32, i32)) -> Result<()> {
        self.open.as_ref().ok_or(E_UNEXPECTED)?.act(id, at)
    }
}

/// It takes longer, and has to be asked to.
const LATER: HRESULT = HRESULT(0x8000_000a_u32 as i32);
/// The new kind. Those of packages run in a process of their own.
struct Command {
    class: GUID,
    it: Option<IExplorerCommand>,
    /// All that stood in the last answer, by its number.
    all: Vec<IExplorerCommand>,
    question: Option<IShellItemArray>,
}
fn said(text: Result<PWSTR>) -> Option<String> {
    let text = text.ok().filter(|t| !t.is_null())?;
    unsafe {
        let out = String::from_utf16_lossy(text.as_wide());
        CoTaskMemFree(Some(text.0.cast()));
        Some(out)
    }
}
impl Command {
    fn rows(
        &mut self,
        them: Vec<IExplorerCommand>,
        on: &IShellItemArray,
        px: u32,
        deep: usize,
    ) -> Vec<Entry> {
        let mut out: Vec<Entry> = vec![];
        let mut group = false;
        for it in them {
            if self.all.len() >= MOST || deep == 0 {
                break;
            }
            unsafe {
                let how = it.GetFlags().unwrap_or(0) as i32;
                if how & ECF_ISSEPARATOR.0 != 0 {
                    group = !out.is_empty();
                    continue;
                }
                let mut state = it.GetState(on, false);
                if state.as_ref().is_err_and(|e| e.code() == LATER) {
                    state = it.GetState(on, true)
                }
                let state = state.unwrap_or(ECS_ENABLED.0 as u32) as i32;
                let name = said(it.GetTitle(on)).map(|t| rows::label(&t));
                let Some(name) = name.filter(|n| !n.is_empty()) else {
                    continue;
                };
                if state & ECS_HIDDEN.0 != 0 {
                    continue;
                }
                let icon = said(it.GetIcon(on)).and_then(|p| rows::located(&p, px));
                let id = self.all.len() as u32;
                self.all.push(it.clone());
                let more = if how & ECF_HASSUBCOMMANDS.0 != 0 {
                    let within = it.EnumSubCommands().map(each).unwrap_or_default();
                    let more = self.rows(within, on, px, deep - 1);
                    if more.is_empty() {
                        continue;
                    }
                    more
                } else {
                    vec![]
                };
                out.push(Entry {
                    id,
                    name,
                    icon,
                    on: (state & (ECS_CHECKBOX.0 | ECS_CHECKED.0) != 0)
                        .then_some(state & ECS_CHECKED.0 != 0),
                    off: state & ECS_DISABLED.0 != 0,
                    group: std::mem::take(&mut group),
                    more,
                })
            }
        }
        out
    }
}
fn each(all: IEnumExplorerCommand) -> Vec<IExplorerCommand> {
    let mut out = vec![];
    while out.len() < MOST {
        let mut one = [None];
        if unsafe { all.Next(&mut one, None) } != S_OK {
            break;
        }
        out.extend(one.into_iter().flatten())
    }
    out
}
impl Adds for Command {
    fn load(&mut self) -> Result<()> {
        let how = CLSCTX_INPROC_SERVER | CLSCTX_LOCAL_SERVER;
        self.it = Some(unsafe { CoCreateInstance(&self.class, None, how)? });
        Ok(())
    }
    fn answer(&mut self, q: &Arc<Question>) -> Result<Answer> {
        self.all.clear();
        let on = q.lists.array()?;
        let it = self.it.clone().ok_or(E_UNEXPECTED)?;
        let rows = self.rows(vec![it], &on, q.px, DEEP);
        self.question = Some(on);
        Ok(Answer::Rows(rows))
    }
    fn forget(&mut self) {
        self.all.clear();
        self.question = None
    }
    fn act(&mut self, id: u16, _: (i32, i32)) -> Result<()> {
        let it = self.all.get(usize::from(id)).ok_or(E_UNEXPECTED)?;
        unsafe { it.Invoke(self.question.as_ref(), None) }
    }
}
