//! The menu as a screen reader has it: a menu and its rows, each with its
//! name, its keys, whether it is on, and what it opens.
use super::*;
use crate::access::{self, Element, Part, Tree, Verb, What};
use model::{words, Menu, Stand, Trail};

const TYPED: i32 = 1;
/// A row keeps its number while the menu is open, whatever page or text
/// brings it up again. Two of one name are told apart by their order.
fn numbers(menu: &Menu) -> Vec<i32> {
    let mut all: Vec<i32> = vec![];
    for row in &menu.rows {
        let mut n = 0xcbf2_9ce4u32;
        for b in row.name.bytes() {
            n = (n ^ b as u32).wrapping_mul(0x0100_0193)
        }
        let mut n = (n >> 2) as i32 | 2;
        while all.contains(&n) {
            n += 1
        }
        all.push(n)
    }
    all
}
fn blank(id: i32, part: Part, name: &str) -> Element {
    Element {
        id,
        enabled: true,
        parent: 0,
        part,
        name: name.into(),
        help: String::new(),
        keys: String::new(),
        value: None,
        bounds: RECT::default(),
        point: POINT::default(),
        what: Some(What::Files),
        on: None,
        chosen: None,
        open: None,
        level: None,
        place: None,
    }
}
/// The menu with its card's corner at a place on the screen.
pub fn tree(menu: &Menu, corner: (i32, i32), scale: f32) -> Tree {
    let bounds = |r: ::files::Rect| {
        let px = |v: f32| (v * scale) as i32;
        RECT {
            left: corner.0 + px(r.x),
            top: corner.1 + px(r.y),
            right: corner.0 + px(r.right()),
            bottom: corner.1 + px(r.foot()),
        }
    };
    let put = |mut e: Element, r: ::files::Rect| {
        e.bounds = bounds(r);
        e.point = POINT {
            x: (e.bounds.left + e.bounds.right) / 2,
            y: (e.bounds.top + e.bounds.bottom) / 2,
        };
        e
    };
    let card = ::files::Rect::new(0., 0., model::WIDTH, menu.height());
    let mut whole = blank(0, Part::Menu, words::MENU);
    whole.what = None;
    let mut items = vec![put(whole, card)];
    if !menu.typed.is_empty() {
        let mut typed = blank(TYPED, Part::Edit, words::FIND);
        typed.value = Some(menu.typed.clone());
        let at = ::files::Rect::new(0., 8., model::WIDTH, model::PITCH);
        items.push(put(typed, at))
    }
    let ids = numbers(menu);
    let said: Vec<_> = (0..menu.rows.len()).map(|i| menu.row_words(i)).collect();
    let all = said.iter().flatten().count() as i32;
    let mut place = 0;
    for (i, words) in said.into_iter().enumerate() {
        let Some((name, keys, help)) = words else {
            continue;
        };
        place += 1;
        let row = &menu.rows[i];
        let mut e = blank(ids[i], Part::MenuItem, name);
        e.keys = keys.into();
        e.help = help;
        match row.trail {
            Trail::More => e.open = Some(false),
            Trail::Check(on) | Trail::Radio(on) => e.on = Some(on),
            Trail::None => {}
        }
        if matches!(row.stand, Stand::Kept | Stand::Off) {
            // It is read, and there is nothing to press.
            e.enabled = false;
            e.what = None
        }
        e.place = Some((place, all));
        // One that is scrolled away is read, and stands nowhere.
        let at = menu.row_at(i);
        let there = at.mid() > menu.head() && at.mid() < menu.height();
        items.push(put(e, if there { at } else { Default::default() }))
    }
    Tree {
        items,
        focus: menu.at.and_then(|i| ids.get(i).copied()),
        long: vec![],
    }
}
impl Manager {
    /// A client asked for the menu, or for something in it.
    pub fn answer_menu(&mut self) {
        let Some(sheet) = &self.menus.sheet else {
            return;
        };
        let hwnd = sheet.hwnd;
        for (id, verb) in access::jobs(hwnd) {
            let Some(open) = &mut self.menus.open else {
                return;
            };
            open.menu.now = now();
            let Some(i) = numbers(&open.menu).iter().position(|n| *n == id) else {
                continue;
            };
            open.menu.reach(i);
            open.dirty = true;
            if !matches!(verb, Verb::Focus | Verb::Reveal) {
                let said = open.menu.take(i);
                self.menu_said(said)
            }
        }
        self.tell_menu()
    }
    /// Hand over the menu as it stands. Clients that listen hear what changed
    /// in it, first of all which row is chosen.
    pub fn tell_menu(&self) {
        let (Some(sheet), Some(open)) = (&self.menus.sheet, &self.menus.open) else {
            return;
        };
        access::hand(sheet.hwnd, tree(&open.menu, open.corner, open.scale))
    }
}
