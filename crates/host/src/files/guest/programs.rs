//! The programs a file can be opened with, as Windows recommends them.
use super::{
    cell::{Adds, Answer, Question},
    rows,
    talk::{clean, Program, Target, MOST},
};
use platform_win::icons;
use std::{path::Path, sync::Arc};
use windows::{
    core::*,
    Win32::{Foundation::*, Storage::Packaging::Appx::*, System::Com::CoTaskMemFree, UI::Shell::*},
};

#[derive(Default)]
pub struct Programs {
    all: Vec<IAssocHandler>,
    question: Option<Arc<Question>>,
}
fn said(text: Result<PWSTR>) -> Option<String> {
    let text = text.ok().filter(|t| !t.is_null())?;
    unsafe {
        let out = String::from_utf16_lossy(text.as_wide());
        CoTaskMemFree(Some(text.0.cast()));
        Some(out).filter(|o| !o.is_empty())
    }
}
/// What Windows opens files of this type with: the program or, for one out
/// of a package, its name there.
fn usual(ending: &str) -> Vec<String> {
    let ask = |what| {
        let mut to = [0u16; 1024];
        let mut n = to.len() as u32;
        let out = PWSTR(to.as_mut_ptr());
        let ending = HSTRING::from(ending);
        unsafe { AssocQueryStringW(ASSOCF_NONE, what, &ending, None, Some(out), &mut n) }
            .ok()
            .ok()?;
        Some(String::from_utf16_lossy(&to[..(n as usize).saturating_sub(1)]).to_lowercase())
    };
    [ASSOCSTR_APPID, ASSOCSTR_EXECUTABLE]
        .into_iter()
        .filter_map(ask)
        .collect()
}
/// The programs of a package, by the names Windows starts them by.
fn started_by(package: &str) -> Vec<String> {
    let mut out = vec![];
    unsafe {
        let mut of = std::ptr::null_mut();
        if OpenPackageInfoByFullName(&HSTRING::from(package), None, &mut of) != ERROR_SUCCESS {
            return out;
        }
        let (mut len, mut n) = (0, 0);
        let _ = GetPackageApplicationIds(of, &mut len, None, Some(&mut n));
        // The addresses of the names stand first, and the names after them.
        let mut room = vec![0u64; len as usize / 8 + 1];
        let to = room.as_mut_ptr();
        if GetPackageApplicationIds(of, &mut len, Some(to.cast()), Some(&mut n)) == ERROR_SUCCESS {
            let all = std::slice::from_raw_parts(to.cast::<PCWSTR>(), n as usize);
            out.extend(all.iter().filter_map(|a| a.to_string().ok()))
        }
        let _ = ClosePackageInfo(of);
    }
    out
}
/// A program that can open a file.
struct One {
    by: IAssocHandler,
    name: String,
    /// The file with its icon, and which of them.
    icon: (String, i32),
    /// Lower case: its own file, or what it is started by.
    known: Vec<String>,
}
impl One {
    fn new(by: IAssocHandler) -> Option<Self> {
        let name = clean(&said(unsafe { by.GetUIName() })?);
        if name.is_empty() {
            return None;
        }
        let mut place = PWSTR::null();
        let mut index = 0;
        let icon = unsafe { by.GetIconLocation(&mut place, &mut index) };
        let mut icon = said(icon.map(|_| place)).unwrap_or_default();
        let mut known: Vec<String> = said(unsafe { by.GetName() }).into_iter().collect();
        // One out of a package names a place among the pictures in there.
        let package = icon.strip_prefix("@{").and_then(|i| i.split_once('?'));
        if let Some((package, _)) = package {
            let apps = started_by(package);
            let first = apps.first().cloned().unwrap_or_default();
            icon = format!(r"shell:AppsFolder\{first}");
            known.extend(apps)
        }
        known.iter_mut().for_each(|k| *k = k.to_lowercase());
        Some(Self {
            by,
            name,
            icon: (icon, index),
            known,
        })
    }
    fn is_usual(&self, usual: &[String]) -> bool {
        self.known.iter().any(|k| usual.contains(k))
    }
    fn icon(&self, px: u32) -> Option<Arc<render::Image>> {
        let (place, index) = &self.icon;
        let image = if place.starts_with("shell:") {
            icons::extract(place)
        } else {
            icons::located(place, *index)
        };
        rows::fit(image?, px)
    }
}
fn all(ending: &str, which: ASSOC_FILTER) -> Vec<One> {
    let mut out = vec![];
    unsafe {
        let Ok(all) = SHAssocEnumHandlers(&HSTRING::from(ending), which) else {
            return out;
        };
        while out.len() < MOST {
            let mut one = [None];
            if all.Next(&mut one, None).is_err() {
                break;
            }
            let [Some(one)] = one else { break };
            out.extend(One::new(one))
        }
    }
    out
}
impl Adds for Programs {
    fn load(&mut self) -> Result<()> {
        Ok(())
    }
    fn answer(&mut self, q: &Arc<Question>) -> Result<Answer> {
        self.all.clear();
        self.question = Some(q.clone());
        let Target::Items { names, .. } = &q.on else {
            return Ok(Answer::With(vec![]));
        };
        let ending = names.first().and_then(|n| Path::new(n).extension());
        let Some(ending) = ending.map(|e| format!(".{}", e.to_string_lossy())) else {
            return Ok(Answer::With(vec![]));
        };
        let usual = usual(&ending);
        let mut ones = all(&ending, ASSOC_FILTER_RECOMMENDED);
        if !ones.iter().any(|o| o.is_usual(&usual)) {
            // Somebody chose it who was not among those it is meant for.
            let others = all(&ending, ASSOC_FILTER_NONE);
            ones.extend(others.into_iter().find(|o| o.is_usual(&usual)))
        }
        // The usual one is what most look for.
        ones.sort_by_key(|o| !o.is_usual(&usual));
        let mut out: Vec<Program> = vec![];
        for one in ones {
            if out.iter().any(|p| p.name == one.name) {
                continue;
            }
            out.push(Program {
                id: self.all.len() as u32,
                icon: one.icon(q.px),
                usual: out.is_empty() && one.is_usual(&usual),
                name: one.name,
            });
            self.all.push(one.by)
        }
        Ok(Answer::With(out))
    }
    fn forget(&mut self) {
        self.all.clear();
        self.question = None
    }
    fn act(&mut self, id: u16, _: (i32, i32)) -> Result<()> {
        let one = self.all.get(usize::from(id)).ok_or(E_UNEXPECTED)?;
        let q = self.question.as_ref().ok_or(E_UNEXPECTED)?;
        unsafe { one.Invoke(&q.lists.data()?) }
    }
}
