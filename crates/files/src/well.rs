//! The wells there are to write in: the path, the filter, a file's new name
//! and the fields for many new names. Letters, keys, the pointer and an input
//! method do the same in each of them.
use crate::{
    batch, field::Did, layout::INSET, layout::TEXT, names, rename::PAD, words, Field, Files, Key,
    Layout, Mods, Part, Rect, Spot, Want,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Well {
    Path,
    Filter,
    Name,
    /// One of the fields for the names of several files.
    Batch(usize),
}
/// From the edge of the filter to its text.
pub(crate) const FILTER_TEXT: f32 = 28.;

impl Files {
    /// The one the keyboard writes in.
    pub(crate) fn well(&self) -> Option<Well> {
        if let Some(a) = &self.address {
            // Nothing is written in a list.
            return a.under.is_none().then_some(Well::Path);
        }
        if let Some(b) = self.batch() {
            return b.field_on().map(Well::Batch);
        }
        if self.is_naming() {
            return Some(Well::Name);
        }
        (self.part == Part::Filter).then_some(Well::Filter)
    }
    /// Something else is done than to write. A path that was begun and names
    /// for many files are dropped; a single name is kept.
    pub(crate) fn leave_wells(&mut self) {
        self.leave_address();
        self.leave_name();
        self.close_batch()
    }
    fn field(&self, well: Well) -> Option<&Field> {
        match well {
            Well::Path => self.address.as_ref().map(|a| &a.field),
            Well::Filter => Some(&self.pane().filter),
            Well::Name => self.naming().map(|n| &n.field),
            Well::Batch(i) => self.batch().map(|b| &b.fields[i]),
        }
    }
    fn field_mut(&mut self, well: Well) -> Option<&mut Field> {
        match well {
            Well::Path => self.address.as_mut().map(|a| &mut a.field),
            Well::Filter => Some(&mut self.pane_mut().filter),
            Well::Name => self.naming_mut().map(|n| &mut n.field),
            Well::Batch(i) => self.batch_mut().map(|b| &mut b.fields[i]),
        }
    }
    /// Where its text begins, and the well itself.
    fn text_of(&self, well: Well, l: &Layout) -> Option<(f32, Rect)> {
        let pane = || l.panes.get(self.at_pane());
        Some(match well {
            Well::Path => {
                let at = l.panes.get(self.address.as_ref()?.pane)?.path;
                (at.x + INSET, at)
            }
            Well::Filter => {
                let at = pane()?.filter;
                (at.x + FILTER_TEXT, at)
            }
            Well::Name => {
                let at = l.naming?;
                (at.x + PAD, at)
            }
            Well::Batch(i) => {
                let at = l.batch.as_ref()?.fields[i];
                (at.x + batch::PAD, at)
            }
        })
    }
    /// What is written in it is something else now.
    fn rewritten(&mut self, well: Well) {
        match well {
            Well::Path => self.suggest(),
            Well::Filter => self.refilter(),
            Well::Name => self.name_changed(),
            Well::Batch(_) => self.batch_changed(),
        }
    }
    /// Mark all that is written in it, so that the next text takes its place.
    pub(crate) fn mark_all(&mut self) {
        let field = self.well().and_then(|w| self.field_mut(w));
        if let Some(field) = field {
            field.all()
        }
    }
    /// Text for the field that is written in, typed or pasted.
    pub fn write(&mut self, text: &str) {
        let Some(well) = self.well() else { return };
        let text = text.trim_end_matches(['\r', '\n']);
        let may = |c: &char| match well {
            Well::Name => !names::is_forbidden(*c),
            Well::Batch(i) => batch::may(i, *c),
            _ => true,
        };
        let kept: String = text.chars().filter(may).collect();
        let whole = kept.len() == text.len();
        if whole || !kept.is_empty() {
            if let Some(field) = self.field_mut(well) {
                field.write(&kept)
            }
            self.rewritten(well)
        }
        if !whole {
            self.say_forbidden(well)
        }
    }
    /// Something was left out that no name can have.
    fn say_forbidden(&mut self, well: Well) {
        if let (Well::Name, Some(n)) = (well, self.naming_mut()) {
            n.note = Some(words::FORBIDDEN.into())
        }
    }
    /// A key for the field that is written in. False where it is none of a
    /// field's.
    pub(crate) fn well_key(&mut self, key: Key, m: Mods) -> bool {
        let Some(well) = self.well() else {
            return false;
        };
        let Some(field) = self.field_mut(well) else {
            return false;
        };
        let did = field.key(key, m);
        let chosen = field.chosen().to_owned();
        match did {
            Did::Nothing => return false,
            Did::Moved => {}
            Did::Changed => self.rewritten(well),
            Did::Copy | Did::Cut if !chosen.is_empty() => {
                self.want(Want::Copy(chosen));
                if did == Did::Cut {
                    self.write("")
                }
            }
            Did::Copy | Did::Cut => {}
            Did::Paste => self.want(Want::Paste),
        }
        true
    }
    /// What an input method is putting together, with its caret in it, in
    /// bytes. Nothing once it is written or dropped.
    pub fn compose(&mut self, text: &str, caret: usize) {
        let Some(well) = self.well() else { return };
        let Some(field) = self.field_mut(well) else {
            return;
        };
        let was = field.text.len();
        field.compose(text, caret);
        if field.text.len() != was {
            // What was marked has made room for it.
            self.rewritten(well)
        }
    }
    /// Where the caret stands, for the window of an input method.
    pub fn caret_at(&self) -> Option<(f32, f32)> {
        let well = self.well()?;
        let (from, at) = self.text_of(well, &self.layout)?;
        let field = self.field(well)?;
        let seen = field.seen();
        let to = self.renderer.edge(&seen.text, seen.caret, TEXT, 0);
        Some((from + to - field.shift, at.mid() - 8.))
    }
    /// Put the caret at a place, or mark from where it was to there.
    pub(crate) fn mark_text(&mut self, well: Well, x: f32, keep: bool, clicks: u8) {
        let r = self.renderer.clone();
        let Some((from, _)) = self.text_of(well, &self.layout) else {
            return;
        };
        let Some(field) = self.field_mut(well) else {
            return;
        };
        let to = r.nearest(&field.text, x - from + field.shift, TEXT, 0);
        if clicks > 1 {
            return field.word(to);
        }
        field.caret = to;
        if !keep {
            field.mark = to
        }
    }
    /// Push a long text to the side, so far that its caret is in sight.
    pub(crate) fn show_carets(&mut self) {
        let r = self.renderer.clone();
        let wells = [Well::Path, Well::Filter, Well::Name];
        let wells = wells.into_iter().chain(batch::WELLS.map(Well::Batch));
        for well in wells {
            let Some((from, at)) = self.text_of(well, &self.layout) else {
                continue;
            };
            // In the filter stand the button that clears it, and the one that
            // says how far it reaches.
            let below = self.control(Spot::Below(self.at_pane())).map(|c| c.at.w);
            let aside = match well {
                Well::Filter => 28. + below.map_or(0., |w| w + 2.),
                _ => 0.,
            };
            let room = at.right() - from - aside - 8.;
            let Some(field) = self.field_mut(well) else {
                continue;
            };
            let seen = field.seen();
            let to = r.edge(&seen.text, seen.caret, TEXT, 0);
            let end = r.line_width(&seen.text, TEXT, 0);
            field.shift = field.shift.min(to).max(to - room).min((end - room).max(0.))
        }
    }
}
