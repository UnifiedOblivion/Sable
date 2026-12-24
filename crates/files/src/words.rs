//! Every word the window shows or a screen reader says, in one place.
use crate::Deed;
use platform_win::listing::{By, Home, Moment, Trouble};
use std::fmt::Write;

pub const NEW_TAB: &str = "New tab";
pub const CLOSE_TAB: &str = "Close tab";
pub const BACK: &str = "Back";
pub const FORWARD: &str = "Forward";
pub const UP: &str = "Up";
pub const PATH: &str = "Path";
pub const PATH_HINT: &str = "A path, a name, or > for a command";
pub const FILTER: &str = "Filter";
pub const CLEAR_FILTER: &str = "Clear the filter";
pub const SPLIT: &str = "Two panes";
pub const JOIN: &str = "One pane";
pub const SIDE: &str = "Side bar";
pub const PINNED: &str = "Pinned";
pub const DRIVES: &str = "Drives";
pub const MINIMIZE: &str = "Minimize";
pub const MAXIMIZE: &str = "Maximize";
pub const RESTORE: &str = "Restore";
pub const CLOSE: &str = "Close";
pub const TABS: &str = "Tabs";
pub const FILES: &str = "Files";
pub const COLUMNS: &str = "Columns";
pub const THIS_PC: &str = "This PC";
pub const FOLDER: &str = "Folder";
pub const HIDDEN: &str = "hidden";
pub const NOT_HERE: &str = "online only";
pub const LINK: &str = "link";
pub const CUT: &str = "cut";

pub const NO_ANSWER: &str = "No answer yet";
pub const GO_BACK: &str = "Go back";
pub const GO_UP: &str = "Go up";

pub fn column(by: By) -> &'static str {
    match by {
        By::Name => "Name",
        By::Modified => "Modified",
        By::Kind => "Type",
        By::Size => "Size",
    }
}
/// What a screen reader calls the parts that have no words on them.
pub const PLACES: &str = "Places";
pub const SUGGESTIONS: &str = "Suggestions";
pub const STATUS: &str = "Status";
pub fn files_in(name: &str) -> String {
    format!("Files in {name}")
}
/// What it adds to the column the files are sorted by.
pub fn sorted(by: By, down: bool) -> &'static str {
    match (by, down) {
        (By::Name | By::Kind, false) => "sorted, A to Z",
        (By::Name | By::Kind, true) => "sorted, Z to A",
        (By::Modified, false) => "sorted, oldest first",
        (By::Modified, true) => "sorted, newest first",
        (By::Size, false) => "sorted, smallest first",
        (By::Size, true) => "sorted, largest first",
    }
}
/// What it says when a folder has come up.
pub fn arrived(name: &str, status: &str) -> String {
    format!("{name}, {status}")
}
/// The arrow behind a part of the path.
pub fn inside(name: &str) -> String {
    format!("Folders in {name}")
}
pub fn copied(paths: usize) -> String {
    match paths {
        0 | 1 => "Path copied".into(),
        n => format!("{} paths copied", counted(n)),
    }
}
/// What a command is called in the list behind `>`, and its keys.
pub fn deed(deed: Deed) -> (&'static str, &'static str) {
    match deed {
        Deed::Back => (BACK, "Alt+Left"),
        Deed::Forward => (FORWARD, "Alt+Right"),
        Deed::Up => (UP, "Alt+Up"),
        Deed::Refresh => ("Refresh", "F5"),
        Deed::NewTab => (NEW_TAB, "Ctrl+T"),
        Deed::CloseTab => (CLOSE_TAB, "Ctrl+W"),
        Deed::ReopenTab => ("Reopen closed tab", "Ctrl+Shift+T"),
        Deed::NextTab => ("Next tab", "Ctrl+Tab"),
        Deed::PreviousTab => ("Previous tab", "Ctrl+Shift+Tab"),
        Deed::Tab(_) => ("Go to tab", "Ctrl+1 to 9"),
        Deed::NewWindow => ("New window", "Ctrl+N"),
        Deed::EditPath => ("Edit the path", "Ctrl+L"),
        Deed::Commands => ("Commands", "Ctrl+Shift+P"),
        Deed::Filter => ("Filter this folder", "Ctrl+F"),
        Deed::SelectAll => ("Select all", "Ctrl+A"),
        Deed::SelectNone => ("Select nothing", ""),
        Deed::Invert => ("Invert the selection", ""),
        Deed::Hidden => ("Show or hide hidden files", "Ctrl+H"),
        Deed::CopyPath => ("Copy as path", "Ctrl+Shift+C"),
        Deed::Side => ("Show or fold the side bar", "Ctrl+B"),
        Deed::Split => ("Two panes or one", "Ctrl+\\"),
        Deed::OtherPane => ("Go to the other pane", "Ctrl+Alt+Right"),
        Deed::Denser => ("Smaller rows", "Ctrl+-"),
        Deed::Looser => ("Larger rows", "Ctrl+="),
        Deed::Fit => ("Fit the columns", "Ctrl+Num +"),
        Deed::FullScreen => ("Full screen", "F11"),
        Deed::NextPart => ("Next part of the window", "F6"),
        Deed::PreviousPart => ("Previous part of the window", "Shift+F6"),
        Deed::Terminal => ("Open a terminal here", ""),
        Deed::Sort(By::Name) => ("Sort by name", ""),
        Deed::Sort(By::Modified) => ("Sort by date", ""),
        Deed::Sort(By::Kind) => ("Sort by type", ""),
        Deed::Sort(By::Size) => ("Sort by size", ""),
        Deed::Show(By::Modified) => ("Show or hide the dates", ""),
        Deed::Show(By::Kind) => ("Show or hide the types", ""),
        Deed::Show(_) => ("Show or hide the sizes", ""),
    }
}
pub fn home(home: Home) -> &'static str {
    match home {
        Home::Desktop => "Desktop",
        Home::Downloads => "Downloads",
        Home::Documents => "Documents",
        Home::Pictures => "Pictures",
        Home::Music => "Music",
        Home::Videos => "Videos",
        Home::Profile => "Home",
    }
}
pub fn drive(label: &str, letter: char) -> String {
    if label.is_empty() {
        format!("Drive {letter}:")
    } else {
        format!("{label} ({letter}:)")
    }
}
/// A count with its thousands apart.
pub fn count(n: usize, out: &mut String) {
    let digits = n.to_string();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',')
        }
        out.push(c)
    }
}
fn counted(n: usize) -> String {
    let mut out = String::new();
    count(n, &mut out);
    out
}
pub fn items(n: usize) -> String {
    match n {
        1 => "1 item".into(),
        n => format!("{} items", counted(n)),
    }
}
pub fn selected(chosen: usize, all: usize, bytes: u64) -> String {
    let mut out = format!("{} of {} selected", counted(chosen), counted(all));
    if bytes > 0 {
        out.push_str(", ");
        size(bytes, &mut out)
    }
    out
}
pub fn shown(some: usize, all: usize) -> String {
    format!("{} of {} shown", counted(some), counted(all))
}
pub fn free(bytes: u64) -> String {
    let mut out = String::new();
    size(bytes, &mut out);
    out.push_str(" free");
    out
}
pub fn reading(n: usize) -> String {
    if n == 0 {
        "Reading".into()
    } else {
        format!("Reading, {} so far", items(n))
    }
}
/// Somebody stopped the reading of a folder.
pub fn partly(n: usize) -> String {
    format!("Stopped after {}. F5 reads them all", items(n))
}
pub fn open_many(n: usize) -> String {
    format!("Open {}? Enter opens them, Esc doesn’t", items(n))
}
/// A size to three figures, as Windows writes it.
pub fn size(bytes: u64, out: &mut String) {
    const UNITS: [&str; 6] = ["KB", "MB", "GB", "TB", "PB", "EB"];
    if bytes < 1024 {
        let _ = write!(out, "{bytes} B");
        return;
    }
    let mut value = bytes as f64 / 1024.;
    let mut unit = 0;
    // What would round up to a thousand is written in the next unit.
    while value >= 999.5 && unit < UNITS.len() - 1 {
        value /= 1024.;
        unit += 1
    }
    let _ = match value {
        v if v < 9.995 => write!(out, "{v:.2} {}", UNITS[unit]),
        v if v < 99.95 => write!(out, "{v:.1} {}", UNITS[unit]),
        v => write!(out, "{v:.0} {}", UNITS[unit]),
    };
}
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
/// When a file was written: the hour today, the day this year, and the year
/// before that. One form for each, so a column can be scanned.
pub fn moment(m: Moment, now: Moment, day_first: bool, whole_day: bool, out: &mut String) {
    let clock = |out: &mut String| {
        let _ = if whole_day {
            write!(out, "{}:{:02}", m.hour, m.minute)
        } else {
            let half = if m.hour < 12 { "AM" } else { "PM" };
            write!(out, "{}:{:02} {half}", (m.hour + 11) % 12 + 1, m.minute)
        };
    };
    let _ = match now.days - m.days {
        0 => {
            out.push_str("Today ");
            return clock(out);
        }
        1 => {
            out.push_str("Yesterday ");
            return clock(out);
        }
        _ => {
            let month = MONTHS[m.month.clamp(1, 12) as usize - 1];
            if day_first {
                write!(out, "{} {month}", m.day)
            } else {
                write!(out, "{month} {}", m.day)
            }
        }
    };
    if m.year == now.year {
        out.push(' ');
        clock(out)
    } else {
        let _ = write!(out, "{} {}", if day_first { "" } else { "," }, m.year);
    }
}
/// What is so, one line more about it, and the one thing to do next.
pub struct State {
    pub title: String,
    pub more: String,
    pub step: &'static str,
}
pub fn empty(hidden: usize) -> State {
    State {
        title: "This folder is empty".into(),
        more: match hidden {
            0 => String::new(),
            1 => "It holds 1 hidden file. Ctrl+H shows it.".into(),
            n => format!("It holds {} hidden files. Ctrl+H shows them.", counted(n)),
        },
        step: GO_UP,
    }
}
pub fn no_match(filter: &str) -> State {
    State {
        title: format!("Nothing here matches “{filter}”"),
        more: String::new(),
        step: CLEAR_FILTER,
    }
}
pub fn slow(name: &str, n: usize) -> State {
    State {
        title: format!("Waiting for {name}"),
        more: if n == 0 { String::new() } else { reading(n) },
        step: "Stop",
    }
}
pub fn trouble(t: &Trouble, name: &str) -> State {
    let state = |title: String, more: &str, step| State {
        title,
        more: more.into(),
        step,
    };
    match t {
        Trouble::Gone(above) => {
            let near = above
                .file_name()
                .map_or_else(|| above.to_string_lossy(), |n| n.to_string_lossy());
            State {
                title: format!("{name} is not here any more"),
                more: format!("The nearest folder that is there is {near}."),
                step: "Open it",
            }
        }
        Trouble::Refused => state(
            format!("You can’t look into {name}"),
            "Windows keeps this folder to other accounts.",
            GO_BACK,
        ),
        Trouble::Away => state(
            format!("{name} doesn’t answer"),
            "Its drive or its server is away.",
            "Try again",
        ),
        Trouble::SignIn => state(
            format!("{name} wants you to sign in"),
            "The server didn’t take this account.",
            "Try again",
        ),
        Trouble::Locked => state(
            format!("{name} is locked"),
            "Unlock the drive in Windows first.",
            "Try again",
        ),
        Trouble::NotFolder => state(format!("{name} is a file"), "", GO_BACK),
        Trouble::KeptOut => state(
            format!("Sable leaves {name} alone"),
            "This drive is kept out of everything Sable does.",
            GO_BACK,
        ),
        Trouble::Other(code) => State {
            title: format!("{name} can’t be read"),
            more: format!("Windows gives error {code}."),
            step: "Try again",
        },
    }
}
/// What went wrong with opening a file.
pub fn not_opened(name: &str, code: u32) -> String {
    match code {
        2 | 3 => format!("{name} is not here any more"),
        5 => format!("Windows doesn’t let you open {name}"),
        1223 => format!("{name} was not opened"),
        code => format!("{name} can’t be opened. Windows gives error {code}"),
    }
}

#[test]
fn sizes_and_days_are_written_one_way() {
    let of = |n| {
        let mut s = String::new();
        size(n, &mut s);
        s
    };
    assert_eq!(of(0), "0 B");
    assert_eq!(of(1023), "1023 B");
    assert_eq!(of(1024), "1.00 KB");
    assert_eq!(of(1024 * 1023), "1.00 MB");
    assert_eq!(of(12_345_678), "11.8 MB");
    assert_eq!(of(3 << 30), "3.00 GB");
    assert_eq!(items(1), "1 item");
    assert_eq!(items(1_234_567), "1,234,567 items");
    let now = Moment {
        year: 2026,
        month: 12,
        day: 23,
        hour: 11,
        minute: 20,
        days: 1000,
    };
    let when = |days: i64, hour, year, day_first, whole| {
        let mut s = String::new();
        let m = Moment {
            days: now.days - days,
            hour,
            year,
            ..now
        };
        moment(m, now, day_first, whole, &mut s);
        s
    };
    assert_eq!(when(0, 0, 2026, false, false), "Today 12:20 AM");
    assert_eq!(when(1, 13, 2026, false, false), "Yesterday 1:20 PM");
    assert_eq!(when(9, 13, 2026, false, true), "Dec 23 13:20");
    assert_eq!(when(9, 13, 2025, true, true), "23 Dec 2025");
    assert_eq!(when(900, 13, 2024, false, true), "Dec 23, 2024");
    // A file from tomorrow has its day too.
    assert_eq!(when(-1, 13, 2026, false, true), "Dec 23 13:20")
}
