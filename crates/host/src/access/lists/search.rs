//! Search as a list: the field, the filters, the results and what can be
//! done with the one that is chosen.
use super::*;
use launcher::{look::On, Hit, Launcher};

/// The panel stands this far in from the corner of its window.
const INSET: f32 = 20.;

pub fn search_list(bar: &Launcher, frame: Frame, in_results: bool) -> Tree {
    let mut list = List::new(Part::Pane, "Search", frame);
    list.shift = (INSET, INSET);
    let area = (bar.width(), bar.height());
    if let Some(m) = &bar.menu {
        // An open menu takes every click, and every key.
        let hit = |x: f32, y: f32| match bar.hit(x, y) {
            Some(Hit::Menu(i)) => Some(i),
            _ => None,
        };
        add_rows(&mut list, m, area, |i| What::Search(Hit::Menu(i)), hit);
        return focused(list.finish(), Hit::Menu(m.selected));
    }
    let mut told = false;
    for s in spots(area, (11., 7.), |x, y| bar.hit(x, y)) {
        // What Search says of the results stands above them.
        if matches!(s.what, Hit::Row(_) | Hit::Toggle(_)) && !std::mem::replace(&mut told, true) {
            let count = match bar.found() {
                _ if bar.query.is_empty() => String::new(),
                0 => "No results".into(),
                1 => "1 result".into(),
                n => format!("{n} results"),
            };
            list.text(0, "count", &count, (0., 64., bar.left(), 1.))
        }
        add(&mut list, bar, &s)
    }
    let foot = (0., bar.height() - 40., bar.width(), 40.);
    list.text(0, "status", &bar.status, foot);
    if bar.is_looked_into() {
        return focused(list.finish(), Hit::Look(On::Body));
    }
    preview(&mut list, bar);
    let row = in_results && !bar.search.hits.is_empty();
    let at = if row {
        Hit::Row(bar.search.index())
    } else {
        Hit::Input
    };
    focused(list.finish(), at)
}
/// The list with the keyboard on one of its targets.
fn focused(mut tree: Tree, at: Hit) -> Tree {
    let at = What::Search(at);
    tree.focus = tree.items.iter().find(|e| e.what == Some(at)).map(|e| e.id);
    tree
}
fn add(list: &mut List, bar: &Launcher, s: &Spot<Hit>) {
    let what = What::Search(s.what);
    let (name, keys) = bar.target_words(s.what);
    let entry = |i: usize| bar.search.entry(bar.search.hits.get(i)?.id);
    match s.what {
        Hit::Input => {
            let typed = bar.argument.as_ref().unwrap_or(&bar.query).clone();
            let e = list.spot(0, Part::Edit, what, "Search".into(), s);
            e.help = name;
            e.value = Some(typed)
        }
        Hit::Filter(group) => {
            let filters = list.group(Part::Tabs, "Filters");
            let e = list.spot(filters, Part::Tab, what, name, s);
            e.keys = keys.into();
            e.chosen = Some(bar.category == group)
        }
        Hit::Row(i) => {
            let Some(row) = entry(i) else { return };
            let results = list.group(Part::List, "Results");
            let e = list.spot(results, Part::ListItem, what, bar.title(row), s);
            // The same result keeps its number while the list is sorted anew.
            e.id = number(&format!("row {}", row.id));
            e.help = joined([launcher::description(row).as_str(), bar.state(row).as_str()]);
            e.chosen = Some(i == bar.search.index());
            e.place = Some((i as i32 + 1, bar.search.hits.len() as i32))
        }
        Hit::Toggle(i) => {
            let Some(row) = entry(i) else { return };
            let results = list.group(Part::List, "Results");
            let e = list.spot(results, Part::Button, what, bar.title(row), s);
            e.id = number(&format!("switch {}", row.id));
            e.on = Some(bar.state(row) == "On")
        }
        Hit::PreviewToggle => {
            let Some(row) = bar.selected() else { return };
            let e = list.spot(0, Part::Button, what, bar.title(row), s);
            e.on = Some(bar.state(row) == "On")
        }
        // The file that is looked at stands where the results were, and is
        // one of them.
        Hit::Look(On::Body) => {
            let (name, reads) = bar.look_spoken().unwrap_or((name, None));
            let results = list.group(Part::List, "Results");
            let e = list.spot(results, Part::ListItem, what, name, s);
            e.value = reads;
            e.chosen = Some(true);
            e.place = Some((bar.search.index() as i32 + 1, bar.search.hits.len() as i32));
            // Something to press may be in the middle of it.
            e.point.y = e.bounds.top + 4
        }
        // The divider is for the pointer. The width is also a setting. So is
        // the bar beside a long text, which the keys turn.
        Hit::Divider | Hit::Menu(_) => {}
        Hit::Look(on) if !on.is_button() => {}
        Hit::Look(_) => {
            let e = list.spot(0, Part::Button, what, name, s);
            e.keys = keys.into()
        }
        Hit::Preview => {
            let e = list.spot(0, Part::Button, what, name, s);
            e.keys = keys.into();
            e.open = Some(bar.preview)
        }
        Hit::Actions | Hit::Categories => {
            let e = list.spot(0, Part::Button, what, name, s);
            e.keys = keys.into();
            e.open = Some(false)
        }
        Hit::ClearQuery | Hit::Esc | Hit::Button(_) | Hit::Tab | Hit::Enter | Hit::Answer => {
            let e = list.spot(0, Part::Button, what, name, s);
            e.keys = keys.into()
        }
    }
}
/// The pane beside the results: what is chosen, and the words it holds.
fn preview(list: &mut List, bar: &Launcher) {
    let Some(row) = bar
        .selected()
        .filter(|_| bar.preview && bar.answer.is_none())
    else {
        return;
    };
    let at = (bar.left(), 65., bar.width() - bar.left(), 374.);
    let text = bar.artifact(row).map_or("", |a| &*a.text);
    let where_to = launcher::description(row);
    let words = joined([bar.title(row).as_str(), where_to.as_str(), text]);
    list.text(0, "preview", &words, at)
}
