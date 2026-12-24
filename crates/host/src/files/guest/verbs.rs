//! Entries that are only words and a command line in the registry. When and
//! how they are shown has many rules, and Windows knows them all, so it is
//! Windows that is asked. Every library it would load for its answer is kept
//! out meanwhile: those are asked by themselves.
use super::{
    cell::{Adds, Answer, Question},
    known::{self, Plain},
    others::Filled,
    rows,
    talk::Entry,
};
use platform_win::listing::KeptOut;
use std::sync::Arc;
use windows::{
    core::*,
    Win32::{Foundation::*, UI::Shell::*},
};

/// Windows' own menu for a question.
pub fn windows_menu(q: &Question) -> Result<IContextMenu> {
    unsafe {
        match q.lists.space() {
            Some(space) => {
                let folder: IShellFolder = SHBindToObject(None, space, None)?;
                folder.CreateViewObject(HWND::default())
            }
            None => q.lists.array()?.BindToHandler(None, &BHID_SFUIObject),
        }
    }
}

#[derive(Default)]
pub struct Verbs {
    out: KeptOut,
    open: Option<Filled>,
}
impl Adds for Verbs {
    fn load(&mut self) -> Result<()> {
        Ok(())
    }
    fn answer(&mut self, q: &Arc<Question>) -> Result<Answer> {
        self.open = None;
        let plain = known::plain(&q.sorts);
        if plain.is_empty() {
            return Ok(Answer::Rows(vec![]));
        }
        self.out.add(known::loaded_for(&q.sorts));
        let open = Filled::new(windows_menu(q)?, q, CMF_NORMAL)?;
        let rows = open.rows();
        let kept = rows.into_iter().filter(|e| is_one(e, &plain, &open));
        let rows = kept.collect();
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
/// Whether a row is one of the entries that others wrote.
fn is_one(row: &Entry, plain: &[Plain], open: &Filled) -> bool {
    if !row.more.is_empty() {
        return plain.iter().any(|p| rows::label(&p.name) == row.name);
    }
    let verb = open.verb(row.id).unwrap_or_default();
    plain.iter().any(|p| p.verb.eq_ignore_ascii_case(&verb))
}
