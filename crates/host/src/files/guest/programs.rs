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
    Win32::{Foundation::*, System::Com::CoTaskMemFree, UI::Shell::*},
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
fn icon(one: &IAssocHandler, name: &str, px: u32) -> Option<Arc<render::Image>> {
    if !Path::new(name).is_absolute() {
        // It comes out of a package, and has no file with an icon in it.
        return rows::fit(icons::extract(&format!(r"shell:AppsFolder\{name}"))?, px);
    }
    let mut place = PWSTR::null();
    let mut index = 0;
    unsafe { one.GetIconLocation(&mut place, &mut index) }.ok()?;
    let file = said(Ok(place))?;
    rows::fit(icons::located(&file, index)?, px)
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
        let mut out: Vec<Program> = vec![];
        unsafe {
            let all = SHAssocEnumHandlers(&HSTRING::from(&*ending), ASSOC_FILTER_RECOMMENDED)?;
            while self.all.len() < MOST {
                let mut one = [None];
                if all.Next(&mut one, None).is_err() {
                    break;
                }
                let [Some(one)] = one else { break };
                let Some(file) = said(one.GetName()) else {
                    continue;
                };
                let name = said(one.GetUIName()).map(|n| clean(&n)).unwrap_or_default();
                if name.is_empty() || out.iter().any(|p| p.name == name) {
                    continue;
                }
                out.push(Program {
                    id: self.all.len() as u32,
                    icon: icon(&one, &file, q.px),
                    usual: usual.contains(&file.to_lowercase()),
                    name,
                });
                self.all.push(one)
            }
        }
        // The usual one is what most look for.
        out.sort_by_key(|p| !p.usual);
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
