//! What is asked of the window by someone who uses neither its keys nor the
//! pointer: a screen reader, or a voice.
use crate::{batch::Press, Files, Mods, Part, Spot};

/// What to do with a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// Choose it alone.
    Only,
    /// Choose it beside the others, or no longer.
    Add(bool),
    /// Bring the keyboard there and choose nothing.
    Go,
    /// Scroll it into sight.
    See,
    Open,
}
impl Files {
    pub fn reach_row(&mut self, pane: usize, row: usize, how: Reach) {
        if pane >= self.panes().len() {
            return;
        }
        let room = self.room(pane);
        if how == Reach::See {
            return self.panes_mut()[pane].reveal(row, room);
        }
        let tab = self.tab;
        self.leave_wells();
        self.tabs[tab].pane = pane;
        self.part = Part::List;
        self.by_keys = true;
        let p = self.pane_mut();
        p.slide = None;
        let Some(f) = &mut p.folder else { return };
        let Some(entry) = f.entry(row) else { return };
        match how {
            Reach::Add(on) => {
                if f.chosen.has(entry) != on {
                    let ctrl = Mods {
                        ctrl: true,
                        ..Default::default()
                    };
                    f.press(row, ctrl)
                }
            }
            Reach::Go => f.go_on(entry),
            _ => f.only(entry),
        }
        p.reveal(row, room);
        if how == Reach::Open {
            self.open_chosen(false)
        }
    }
    /// Choose the files of a group beside the others, or no longer.
    pub fn reach_group(&mut self, pane: usize, of: usize, on: bool) {
        let f = self.panes().get(pane).and_then(|p| p.folder.as_ref());
        if f.is_some_and(|f| f.is_whole(of) != on) {
            self.reach(Spot::Group(pane, of));
            let m = Mods {
                shift: on,
                ctrl: !on,
                ..Default::default()
            };
            self.press_group(pane, of, m)
        }
    }
    /// Press a control.
    pub fn reach_press(&mut self, spot: Spot) {
        self.press(spot, Mods::default())
    }
    /// Open the list a control has, with the keyboard on its first line, or
    /// close it.
    pub fn reach_list(&mut self, spot: Spot, open: bool) {
        if let Spot::Group(pane, of) = spot {
            return self.fold(pane, of, !open);
        }
        self.leave_list();
        self.reach(spot);
        if open {
            self.list_by_key(spot)
        }
    }
    /// Bring the keyboard to a control.
    pub fn reach(&mut self, spot: Spot) {
        self.by_keys = true;
        match spot {
            Spot::LookAt(over, press)
                if over == self.peeks() && self.view_mut(over).is_some_and(|v| v.reach(press)) =>
            {
                self.leave_name();
                self.close_batch();
                self.part = Part::Look;
                return;
            }
            Spot::Path(pane) | Spot::Filter(pane) => {
                let tab = self.tab;
                self.tabs[tab].pane = pane;
                self.press(spot, Mods::default());
                return;
            }
            Spot::Choice(i) => {
                if let Some(a) = &mut self.address {
                    a.at = Some(i)
                }
                return;
            }
            Spot::Cell(pane, k) => return self.reach_cell(pane, k),
            Spot::Group(pane, of) | Spot::FoldGroup(pane, of) => {
                self.leave_wells();
                let tab = self.tab;
                self.tabs[tab].pane = pane;
                self.part = Part::List;
                return self.reach_head(of);
            }
            // Whoever writes a name is there already.
            Spot::Naming => return,
            Spot::Batch(what) => return self.reach_batch(what),
            Spot::Ledger(what) => return self.reach_ledger(what),
            _ => {}
        }
        self.leave_name();
        self.close_batch();
        let parts = [
            Part::Tabs,
            Part::Bar,
            Part::Side,
            Part::Header,
            Part::Look,
            Part::Foot,
        ];
        for part in parts {
            let was = std::mem::replace(&mut self.part, part);
            if let Some(at) = self.stops().iter().position(|s| *s == spot) {
                self.place = at;
                return;
            }
            self.part = was
        }
    }
    /// Put a text in a field, in the place of what is written there.
    pub fn reach_write(&mut self, spot: Spot, text: &str) {
        self.reach(spot);
        let written = matches!(
            spot,
            Spot::Path(_) | Spot::Filter(_) | Spot::Naming | Spot::Batch(Press::Field(_))
        );
        if written {
            self.mark_all();
            self.write(text)
        }
    }
}

#[test]
fn a_voice_does_what_the_keys_do() {
    use crate::tests::Stage;
    let mut s = Stage::new();
    let files = ["one", "two", "three", "four"].map(|n| (n, 1u64, 1i64, 0u32));
    s.show(r"C:\a", &files);
    s.f.reach_row(0, 1, Reach::Only);
    s.f.reach_row(0, 3, Reach::Add(true));
    assert_eq!(s.chosen(), ["one", "two"]);
    s.f.reach_row(0, 1, Reach::Add(false));
    s.f.reach_row(0, 1, Reach::Add(false));
    s.f.reach_row(0, 0, Reach::Go);
    assert_eq!(s.chosen(), ["two"]);
    s.f.reach(Spot::Pin(1));
    assert_eq!((s.f.part, s.f.stop_at()), (Part::Side, Some(Spot::Pin(1))));
    s.f.reach_write(Spot::Filter(0), "t");
    s.f.reach_write(Spot::Filter(0), "th");
    assert_eq!(s.names(), ["three"]);
    s.f.reach_write(Spot::Path(0), r"C:\b");
    assert_eq!(s.f.address.as_ref().unwrap().field.text, r"C:\b")
}
