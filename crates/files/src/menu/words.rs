//! Every word the menu shows or a screen reader says of it, and its keys.
use super::Act;
use crate::{Key, Mods, Verb};

/// What a screen reader calls the menu, and the text that is typed in it.
pub const MENU: &str = "Menu";
pub const FIND: &str = "Find in the menu";
pub const OPEN: &str = "Open";
pub const OPEN_TAB: &str = "Open in new tab";
pub const OPEN_TABS: &str = "Open in new tabs";
pub const OPEN_WINDOW: &str = "Open in new window";
pub const OPEN_WITH: &str = "Open with";
pub const CHOOSE: &str = "Choose another app";
pub const ADMIN: &str = "Run as administrator";
pub const COPY_PATH: &str = "Copy as path";
pub const COPY_PATHS: &str = "Copy as paths";
pub const SHARE: &str = "Share";
pub const TERMINAL: &str = "Open in terminal";
pub const PROPERTIES: &str = "Properties";
pub const MORE: &str = "More options";
/// For what was found in a folder below: go to the folder it lies in.
pub const REVEAL: &str = "Show in its folder";
/// Beside what cannot be done among the files of several folders.
pub const NOT_FOUND: &str = "not in a search";
pub const SORT: &str = "Sort by";
pub const HIDDEN: &str = "Show hidden files";
pub const REFRESH: &str = "Refresh";
pub const NEW_TAB: &str = "New tab";
pub const REOPEN: &str = "Reopen closed tab";
pub const TAB_WINDOW: &str = "Move to new window";
pub const CLOSE_TAB: &str = "Close tab";
pub const CLOSE_OTHERS: &str = "Close other tabs";
pub const CLOSE_RIGHT: &str = "Close tabs to the right";
pub const BACK: &str = "Back";
/// What a row that cannot be undone reads once it has been pressed.
pub const ARMED: &str = "Press again to delete";
/// The room kept for other programs, once they take long.
pub const ASKING: &str = "Asking other apps";
pub const NO_MATCH: &str = "No match";
/// What the usual one of several programs is called.
pub const USUAL: &str = "Default";
/// The page behind the row that holds what had no room.
pub const REST: &str = "Other apps";
/// What a screen reader adds to a row its program has not confirmed yet, and
/// to one that cannot be used now.
pub const SOON: &str = "not ready yet";
pub const OFF: &str = "not available";

pub fn act(act: Act) -> &'static str {
    match act {
        Act::Cut => "Cut",
        Act::Copy => "Copy",
        Act::Paste => "Paste",
        Act::Rename => "Rename",
        Act::Recycle => "Delete",
        Act::Delete => "Delete for good",
        Act::NewFolder => "New folder",
        Act::Restore => "Restore",
        Act::EmptyBin => "Empty the Recycle Bin",
    }
}
/// What can be done with files the right button has let go over a folder.
pub fn drop_here(verb: Verb) -> &'static str {
    match verb {
        Verb::Move | Verb::Bin => "Move here",
        Verb::Copy => "Copy here",
        Verb::Link => "Create shortcuts here",
    }
}
pub const CANCEL: &str = "Cancel";
/// While nobody knows yet what the last change was.
pub const UNDO: &str = "Undo";
/// What had no room among the rows of other programs.
pub fn rest(n: usize) -> String {
    format!("{n} more")
}
/// A program that did not answer, or ended, and is not asked any more. The
/// row asks it again.
pub fn left_out(name: &str) -> String {
    format!("{name} did not answer. Try again")
}
/// At the foot of the window: what was chosen ended with a fault of the
/// program it belongs to.
pub fn fell(name: &str) -> String {
    format!("{name} stopped working")
}
/// What a found row says of the page it is on.
pub fn on(page: &str) -> String {
    format!("in {page}")
}
/// The keys of what is done with files.
pub fn act_keys(act: Act) -> &'static str {
    match act {
        Act::Cut => "Ctrl+X",
        Act::Copy => "Ctrl+C",
        Act::Paste => "Ctrl+V",
        Act::Rename => "F2",
        Act::Recycle => "Del",
        Act::Delete => "Shift+Del",
        Act::NewFolder => "Ctrl+Shift+N",
        Act::Restore | Act::EmptyBin => "",
    }
}
pub const PROPERTIES_KEYS: &str = "Alt+Enter";
pub const OPEN_KEYS: &str = "Enter";
pub const OPEN_TAB_KEYS: &str = "Ctrl+Enter";
/// Keys held together, as a row names them. A key that by itself moves or
/// writes in the menu is none.
pub fn keys_of(key: Key, m: Mods) -> Option<&'static str> {
    const NAMED: [(Key, Mods, &str); 16] = [
        (Key::Letter('Z'), CTRL, "Ctrl+Z"),
        (Key::Letter('Y'), CTRL, "Ctrl+Y"),
        (Key::Letter('X'), CTRL, "Ctrl+X"),
        (Key::Letter('C'), CTRL, "Ctrl+C"),
        (Key::Letter('V'), CTRL, "Ctrl+V"),
        (Key::Letter('H'), CTRL, "Ctrl+H"),
        (Key::Letter('T'), CTRL, "Ctrl+T"),
        (Key::Letter('W'), CTRL, "Ctrl+W"),
        (Key::Letter('T'), CTRL_SHIFT, "Ctrl+Shift+T"),
        (Key::Letter('C'), CTRL_SHIFT, "Ctrl+Shift+C"),
        (Key::Letter('N'), CTRL_SHIFT, "Ctrl+Shift+N"),
        (Key::Enter, CTRL, OPEN_TAB_KEYS),
        (Key::Enter, ALT, PROPERTIES_KEYS),
        (Key::Delete, NONE, "Del"),
        (Key::Delete, SHIFT, "Shift+Del"),
        (Key::F(2), NONE, "F2"),
    ];
    if key == Key::F(5) {
        return Some("F5");
    }
    let named = NAMED.iter().find(|n| n.0 == key && n.1 == m);
    named.map(|n| n.2)
}
const NONE: Mods = Mods {
    ctrl: false,
    shift: false,
    alt: false,
};
const CTRL: Mods = Mods { ctrl: true, ..NONE };
const SHIFT: Mods = Mods {
    shift: true,
    ..NONE
};
const ALT: Mods = Mods { alt: true, ..NONE };
const CTRL_SHIFT: Mods = Mods {
    shift: true,
    ..CTRL
};
