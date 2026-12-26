//! Every word the window shows or a screen reader says, in one place.
use crate::{menu::Refusal, names::Bad, Deed, Shape, Verb};
use platform_win::{
    insides::Summary,
    listing::{
        Age, By, Drive, DriveKind, Ejected, Head, Home, Listing, Moment, Place, Reached, Trouble,
        ALWAYS, AWAY, HERE,
    },
};
use std::{borrow::Cow, fmt::Write, path::Path};

pub const NEW_TAB: &str = "New tab";
pub const CLOSE_TAB: &str = "Close tab";
pub const BACK: &str = "Back";
pub const FORWARD: &str = "Forward";
pub const UP: &str = "Up";
pub const PATH: &str = "Path";
pub const PATH_HINT: &str = "A path, a name, or > for a command";
pub const FILTER: &str = "Filter";
pub const CLEAR_FILTER: &str = "Clear filter";
/// The button with the ways to show a folder, and its list.
pub const VIEW: &str = "View";
pub const SPLIT: &str = "Two panes";
pub const JOIN: &str = "One pane";
pub const SIDE: &str = "Sidebar";
pub const PINNED: &str = "Pinned";
pub const DRIVES: &str = "Drives";
pub const MINIMIZE: &str = "Minimize";
pub const MAXIMIZE: &str = "Maximize";
pub const RESTORE: &str = "Restore";
pub const CLOSE: &str = "Close";
pub const TABS: &str = "Tabs";
pub const FILES: &str = "Files";
pub const COLUMNS: &str = "Columns";
/// Beside a column that is chosen but too much for so small a window.
pub const NO_ROOM: &str = "not enough room";
/// What a screen reader calls the lists under the two arrows.
pub const VISITS: (&str, &str) = ("Folders to go back to", "Folders to go forward to");
/// The type of a folder, until Windows has said what it calls it.
pub const FOLDER: &str = "Folder";
pub const HIDDEN: &str = "hidden";
/// What a cloud's program says of a file.
pub const ONLINE_ONLY: &str = "online only";
pub const HERE_TOO: &str = "available on this PC";
pub const KEPT_HERE: &str = "always kept on this PC";
pub const LINK: &str = "link";
pub const CUT: &str = "cut";
/// Over the folders and files that were used last.
pub const USED: &str = "Recent";

pub const NO_ANSWER: &str = "No answer yet";
/// A drive for discs or cards, without one.
pub const NOTHING_IN: &str = "No disc or card";
pub const EJECTING: &str = "Ejecting";
pub const GO_BACK: &str = "Go back";
pub const GO_UP: &str = "Go up";
pub const GO_HOME: &str = "Go to Home";
/// A file in the bin was to be opened.
pub const RESTORE_FIRST: &str = "This is in the Recycle Bin. Restore it to open it";

/// The words over a column. In the bin the date is that of the day on which a
/// file went there.
pub fn column(by: By, bin: bool) -> &'static str {
    match by {
        By::Name => "Name",
        By::Modified if bin => "Deleted",
        By::Modified => "Modified",
        By::Kind => "Type",
        By::Size => "Size",
        By::From => "Original location",
    }
}
/// What a cloud's program has said of a file, for whoever cannot see its mark.
pub fn cloud(list: &Listing, i: usize) -> Option<&'static str> {
    let states = [(AWAY, ONLINE_ONLY), (ALWAYS, KEPT_HERE), (HERE, HERE_TOO)];
    let mut states = states.into_iter().filter(|s| list.is(i, s.0));
    states.next().map(|s| s.1)
}
/// How much room a drive has, or why nobody knows. `long` says of how much.
pub fn room(d: &Drive, ejecting: bool, long: bool) -> String {
    match d.room {
        _ if ejecting => EJECTING.into(),
        Some((free, all)) if long => free_of(free, all),
        Some((free, _)) => self::free(free),
        // It has not answered yet, and may never.
        None if matches!(d.kind, DriveKind::Fixed | DriveKind::Network) => NO_ANSWER.into(),
        None => NOTHING_IN.into(),
    }
}
/// A place that is no folder. The last two are called as Windows calls them,
/// and so until it has said how: see [`crate::Shared::place`].
pub(crate) fn place(place: Place) -> &'static str {
    match place {
        Place::Home => "Home",
        Place::Pc => "This PC",
        Place::Bin => "Recycle Bin",
    }
}
/// What a screen reader calls the parts that have no words on them. The
/// first also stands over the places at the side.
pub const PLACES: &str = "Places";
pub const SUGGESTIONS: &str = "Suggestions";
pub const STATUS: &str = "Status";
/// The line about a job that changes files.
pub const DOING: &str = "File operation";
/// On the sheet with what a job asks: before the answers for every row, over
/// the file that comes and over the one that is there, and what tells them
/// apart.
pub const FOR_ALL: &str = "For all:";
pub const COMES: &str = "New";
pub const THERE: &str = "Already here";
pub const NEWER: &str = "newer";
pub const LARGER: &str = "larger";
/// Puts off what is asked after everything else is done.
pub const LATER: &str = "Later";
pub fn skip_same(n: usize) -> String {
    match n {
        1 => "Skip same size and date (1)".into(),
        n => format!("Skip same size and date ({})", counted(n)),
    }
}
/// The button that sends the answers, or says how many there still have to be.
pub fn go_on(undecided: usize) -> String {
    match undecided {
        0 => "Continue".into(),
        n => format!("{} to decide", counted(n)),
    }
}
pub fn files_in(name: &str) -> String {
    format!("Files in {name}")
}
/// What it adds to the column the files are sorted by.
pub fn sorted(by: By, down: bool) -> &'static str {
    match (by, down) {
        (By::Name | By::Kind | By::From, false) => "sorted, A to Z",
        (By::Name | By::Kind | By::From, true) => "sorted, Z to A",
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
/// What it says of what a command has just changed.
pub fn by_order(column: &str, sorted: &str) -> String {
    format!("{column}, {sorted}")
}
pub fn hidden_files(shown: bool, status: &str) -> String {
    match shown {
        true => format!("Hidden files shown, {status}"),
        false => format!("Hidden files not shown, {status}"),
    }
}
pub fn side_bar(open: bool) -> &'static str {
    match open {
        true => "Sidebar expanded",
        false => "Sidebar collapsed",
    }
}
pub fn preview_pane(open: bool) -> &'static str {
    match open {
        true => "Preview pane open",
        false => "Preview pane closed",
    }
}
pub fn column_shown(column: &str, on: bool) -> String {
    match on {
        true => format!("{column} shown"),
        false => format!("{column} not shown"),
    }
}
/// How many folders the path box has found for what is typed.
pub fn suggestions(n: usize) -> String {
    match n {
        1 => "1 suggestion".into(),
        n => format!("{} suggestions", counted(n)),
    }
}
/// What it adds to a name with signs in it that nobody sees, and that may
/// turn its letters round. `ending` is the one the file really goes by.
pub fn hides_signs(ending: &str) -> String {
    match ending {
        "" => "hidden characters in the name".into(),
        ending => format!("hidden characters in the name, ends in {ending}"),
    }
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
/// What a screen reader calls the box a file gets its new name in.
pub const NEW_NAME: &str = "New name";
/// Below that box, about what was typed in it.
pub const FORBIDDEN: &str = "A name can’t have \\ / : * ? \" < > |";
/// Whoever presses Enter again means it.
pub const OTHER_ENDING: &str = "This changes the file type. Press Enter again to rename";
/// What is wrong with a name.
pub fn bad_name(bad: Bad, name: &str) -> String {
    match bad {
        Bad::Empty => "Type a name".into(),
        Bad::Long => "This name is too long".into(),
        Bad::Kept => "Windows reserves this name".into(),
        Bad::Sign => FORBIDDEN.into(),
        Bad::Taken => format!("“{name}” already exists here"),
        Bad::Twice => format!("Two files would be named “{name}”"),
    }
}
/// The same beside one of many names.
pub fn bad_line(bad: Bad) -> &'static str {
    match bad {
        Bad::Empty => "no name",
        Bad::Long => "too long",
        Bad::Kept => "reserved by Windows",
        Bad::Sign => "character not allowed",
        Bad::Taken => "already exists",
        Bad::Twice => "used twice",
    }
}
/// Why a file has not got the name it was to have.
pub fn refused(why: Refusal, name: &str) -> String {
    match why {
        Refusal::Taken => bad_name(Bad::Taken, name),
        Refusal::Busy => "Another app is using this file".into(),
        Refusal::Denied => "Windows doesn’t allow renaming this file".into(),
        Refusal::Missing => "This file is no longer here".into(),
        Refusal::Name => "This drive doesn’t allow that name".into(),
        Refusal::Other => "Windows couldn’t rename this file".into(),
    }
}
pub fn not_renamed(old: &str, why: &str) -> String {
    format!("Couldn’t rename “{old}”. {why}")
}
pub fn not_all_renamed(lost: usize, all: usize) -> String {
    format!("{} of {} couldn’t be renamed", counted(lost), items(all))
}
pub fn too_many_names(most: usize) -> String {
    format!("Up to {} can be renamed at once", items(most))
}
/// Over the fields for the names of several files, in their order.
pub const BATCH: [&str; 4] = ["Name", "Start at", "Find", "Replace with"];
/// The two buttons that put a sign into the pattern, and what it stands for.
pub const OLD_SIGN: &str = "*  old name";
pub const NUMBER_SIGN: &str = "?  number";
pub const CANCEL: &str = "Cancel";
/// The sheet with those fields.
pub fn rename_many(files: usize) -> String {
    format!("Rename {}", items(files))
}
pub fn rename_all(changed: usize) -> String {
    match changed {
        0 => "Rename".into(),
        n => format!("Rename {}", counted(n)),
    }
}
/// The folder was read again before Enter, and the new names are not those that
/// were seen.
pub const OTHER_NAMES: &str = "The folder changed. Check the new names";
/// How many new names cannot be given.
pub fn clashes(bad: usize) -> String {
    match bad {
        1 => "1 name can’t be used".into(),
        n => format!("{} names can’t be used", counted(n)),
    }
}
/// What a screen reader says of one line: the old name and the new one.
pub fn renamed(old: &str, new: &str) -> String {
    format!("{old} to {new}")
}
/// The button for the pane that shows what is in a file, and what a screen
/// reader calls that pane and the sheet over the list.
pub const PREVIEW: &str = "Preview";
pub const CLOSE_PREVIEW: &str = "Close preview";
/// In that pane while no file is chosen.
pub const NOTHING_CHOSEN: &str = "Select a file to preview it";
/// While a file is read that takes long.
pub const LOOKING: &str = "Opening";
/// A file that lies in a cloud, the button that brings it here, and what is
/// said while it comes and where it does not.
pub const ONLY_ONLINE: &str = "This file is online only";
pub const FETCH: &str = "Download to preview";
pub const FETCHING: &str = "Downloading";
pub const NOT_FETCHED: &str = "Couldn’t download this file";
/// The same for one on a network drive, for those who want none of them read
/// before they say so in Settings.
pub const ON_NETWORK: &str = "This is on a network drive";
pub const LOOK_IN: &str = "Show preview";
/// Over the files of a folder that were written last.
pub const NEWEST: &str = "Newest";
/// How large an image is.
pub fn across((w, h): (u32, u32)) -> String {
    format!("{w} × {h}")
}
/// How long a film or a sound is.
pub fn length(seconds: f64) -> String {
    let s = seconds.max(0.).round() as u64;
    let (hours, minutes, seconds) = (s / 3600, s / 60 % 60, s % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}
pub fn pages(n: usize) -> String {
    match n {
        1 => "1 page".into(),
        n => format!("{} pages", counted(n)),
    }
}
/// `more` says that only the first ones were read.
pub fn text_lines(n: usize, more: bool) -> String {
    match n {
        n if more => format!("first {} lines", counted(n)),
        1 => "1 line".into(),
        n => format!("{} lines", counted(n)),
    }
}
/// What lies in a folder, and how large it is with all that is below.
pub fn folder(s: &Summary) -> [String; 2] {
    let some = |n: usize, one: &str, many: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{} {many}", counted(n))),
    };
    let there = [
        some(s.folders, "folder", "folders"),
        some(s.files, "file", "files"),
        some(s.hidden, "hidden", "hidden"),
    ];
    let there: Vec<String> = there.into_iter().flatten().collect();
    let there = if there.is_empty() {
        "Empty".into()
    } else {
        there.join(", ")
    };
    let mut bytes = String::new();
    size(s.below.1, &mut bytes);
    let files = some(s.below.0 as usize, "file", "files").unwrap_or_else(|| "no files".into());
    let below = format!("{bytes} in {files}");
    let below = if s.whole {
        below
    } else {
        format!("{below} so far")
    };
    [there, below]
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
        Deed::EditPath => ("Edit path", "Ctrl+L"),
        Deed::Commands => ("Commands", "Ctrl+Shift+P"),
        Deed::Filter => ("Filter this folder", "Ctrl+F"),
        // Its key is that of the filter, pressed there once more.
        Deed::Below => ("Include or exclude subfolders in filter", ""),
        Deed::Reveal => ("Show in folder", ""),
        Deed::SelectAll => ("Select all", "Ctrl+A"),
        Deed::SelectNone => ("Clear selection", ""),
        Deed::Invert => ("Invert selection", ""),
        Deed::Hidden => ("Show or hide hidden files", "Ctrl+H"),
        Deed::CopyPath => ("Copy as path", "Ctrl+Shift+C"),
        Deed::Side => ("Expand or collapse sidebar", "Ctrl+B"),
        Deed::Split => ("Two panes or one", "Ctrl+\\"),
        Deed::Preview => ("Preview file", "Space"),
        Deed::Beside => ("Show or hide preview pane", "Alt+P"),
        Deed::OtherPane => ("Switch to other pane", "Ctrl+Alt+Right"),
        Deed::Look(Shape::Details) => ("Details", "Ctrl+Shift+6"),
        Deed::Look(Shape::Icons(0..=32)) => ("Small icons", "Ctrl+Shift+4"),
        Deed::Look(Shape::Icons(33..=64)) => ("Medium icons", "Ctrl+Shift+3"),
        Deed::Look(Shape::Icons(65..=128)) => ("Large icons", "Ctrl+Shift+2"),
        Deed::Look(Shape::Icons(_)) => ("Extra large icons", "Ctrl+Shift+1"),
        Deed::Denser => ("Smaller rows or icons", "Ctrl+-"),
        Deed::Looser => ("Larger rows or icons", "Ctrl+="),
        Deed::Fit => ("Fit columns", "Ctrl+Num +"),
        Deed::FullScreen => ("Full screen", "F11"),
        Deed::NextPart => ("Next part of the window", "F6"),
        Deed::PreviousPart => ("Previous part of the window", "Shift+F6"),
        Deed::Terminal => ("Open in terminal", ""),
        Deed::Go(Place::Home) => ("Go to Home", "Alt+Home"),
        Deed::Go(Place::Pc) => ("Go to This PC", ""),
        Deed::Go(Place::Bin) => ("Go to Recycle Bin", ""),
        Deed::Restore => ("Restore selected", ""),
        Deed::EmptyBin => ("Empty Recycle Bin", ""),
        Deed::Undo => ("Undo the last change", "Ctrl+Z"),
        Deed::Redo => ("Redo the last change", "Ctrl+Y"),
        Deed::Sort(By::From) => ("Sort by original location", ""),
        Deed::Sort(By::Name) => ("Sort by name", ""),
        Deed::Sort(By::Modified) => ("Sort by date", ""),
        Deed::Sort(By::Kind) => ("Sort by type", ""),
        Deed::Sort(By::Size) => ("Sort by size", ""),
        Deed::Group(Some(By::Kind)) => ("Group by type", ""),
        Deed::Group(Some(By::Size)) => ("Group by size", ""),
        Deed::Group(Some(_)) => ("Group by date", ""),
        Deed::Group(None) => ("No groups", ""),
        Deed::Show(By::Modified) => ("Show or hide dates", ""),
        Deed::Show(By::Kind) => ("Show or hide types", ""),
        Deed::Show(By::From) => ("Show or hide original locations", ""),
        Deed::Show(_) => ("Show or hide sizes", ""),
        Deed::Visits(false) => ("Go back to a folder", ""),
        Deed::Visits(true) => ("Go forward to a folder", ""),
    }
}
/// Over the files of a group.
pub fn group(head: &Head) -> Cow<'_, str> {
    let text = match head {
        Head::Kind(words) => return Cow::Borrowed(words),
        Head::Age(Age::Year(year)) => return Cow::Owned(year.to_string()),
        Head::Folders => "Folders",
        Head::Age(Age::Ahead) => "Later than today",
        Head::Age(Age::Today) => "Today",
        Head::Age(Age::Yesterday) => "Yesterday",
        Head::Age(Age::ThisWeek) => "Earlier this week",
        Head::Age(Age::LastWeek) => "Last week",
        Head::Age(Age::ThisMonth) => "Earlier this month",
        Head::Age(Age::LastMonth) => "Last month",
        Head::Age(Age::ThisYear) => "Earlier this year",
        Head::Age(Age::Never) => "No date",
        // The steps are those of the listing.
        Head::Size(0) => "Empty",
        Head::Size(1) => "Under 100 KB",
        Head::Size(2) => "100 KB to 1 MB",
        Head::Size(3) => "1 to 10 MB",
        Head::Size(4) => "10 to 100 MB",
        Head::Size(5) => "100 MB to 1 GB",
        Head::Size(_) => "1 GB and larger",
    };
    text.into()
}
/// What a screen reader says of a heading.
pub fn group_of(name: &str, files: usize) -> String {
    format!("{name}, {}", items(files))
}
/// The mark before a heading.
pub fn fold_group(name: &str, folded: bool) -> String {
    match folded {
        true => format!("Expand {name}"),
        false => format!("Collapse {name}"),
    }
}
/// The same for the folders Windows gives everyone.
pub(crate) fn home(home: Home) -> &'static str {
    match home {
        Home::Desktop => "Desktop",
        Home::Downloads => "Downloads",
        Home::Documents => "Documents",
        Home::Pictures => "Pictures",
        Home::Music => "Music",
        Home::Videos => "Videos",
        Home::Profile => "Your folder",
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
pub fn counted(n: usize) -> String {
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
/// How much of a drive is free, where there is room to say it.
pub fn free_of(free: u64, all: u64) -> String {
    let mut out = self::free(free);
    out.push_str(" of ");
    size(all, &mut out);
    out
}
/// The button that takes a drive out.
pub fn eject(drive: &str) -> String {
    format!("Eject {drive}")
}
/// What came of taking a drive out.
pub fn ejected(drive: &str, how: &Ejected) -> String {
    match how {
        Ejected::Done => format!("You can remove {drive} now"),
        Ejected::Held(who) => match &who[..] {
            [] => format!("Another app is still using {drive}"),
            [one] => format!("{one} is still using {drive}"),
            [some @ .., last] => {
                format!("{} and {last} are still using {drive}", some.join(", "))
            }
        },
        Ejected::Failed(code) => {
            format!("Couldn’t eject {drive}. Windows returned error {code}")
        }
    }
}
/// A drive went away by itself while its files were in sight.
pub fn drive_gone(drive: &str) -> String {
    format!("{drive} is no longer connected")
}
/// Beside the pointer, while files are dragged: what letting go would do.
/// `%1` is the folder, and Windows wants it written so.
pub fn dropped(verb: Verb) -> &'static str {
    match verb {
        Verb::Move | Verb::Bin => "Move to %1",
        Verb::Copy => "Copy to %1",
        Verb::Link => "Create shortcut in %1",
    }
}
pub const INTO_ITSELF: &str = "A folder can’t go into itself";
/// Whoever drags them does not let them go here.
pub const NOT_LET: &str = "Can’t drop here";
pub fn reading(n: usize) -> String {
    if n == 0 {
        "Reading".into()
    } else {
        format!("Reading, {} so far", items(n))
    }
}
/// Somebody stopped the reading of a folder.
pub fn partly(n: usize) -> String {
    format!("Stopped after {}. Press F5 to load all", items(n))
}
pub fn open_many(n: usize) -> String {
    format!("Open {}? Press Enter to open, or Esc to cancel", items(n))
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
    // The first year Windows can count is what stands where there is no date.
    if m.year <= 1601 {
        return;
    }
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
/// `hidden` are those a key shows, and `system` those only Settings does.
pub fn empty(hidden: usize, system: usize) -> State {
    State {
        title: "This folder is empty".into(),
        more: match (hidden, system) {
            (0, 0) => String::new(),
            (0, _) => "Only Windows system files are here.".into(),
            (1, _) => "1 hidden file. Press Ctrl+H to show it.".into(),
            (n, _) => format!("{} hidden files. Press Ctrl+H to show them.", counted(n)),
        },
        step: GO_UP,
    }
}
pub fn empty_bin() -> State {
    State {
        title: "The Recycle Bin is empty".into(),
        more: String::new(),
        step: GO_HOME,
    }
}
/// `below` where the folders below can be looked through as well.
pub fn no_match(filter: &str, below: bool) -> State {
    State {
        title: format!("Nothing here matches “{filter}”"),
        more: String::new(),
        step: match below {
            true => LOOK_BELOW,
            false => CLEAR_FILTER,
        },
    }
}
/// The step from the filter into the folders below, as the empty list offers
/// it.
pub const LOOK_BELOW: &str = "Search subfolders";
/// The control at the end of the filter: how far it reaches.
pub const THIS_FOLDER: &str = "This folder";
pub const AND_BELOW: &str = "And below";
/// What a screen reader calls that control, which is on or off.
pub const BELOW: &str = "Include subfolders";
/// A page or the bin was to be looked below.
pub const NOTHING_BELOW: &str = "No subfolders here to search";
/// Something was to be shown in its folder that is in it already.
pub const NOT_FOUND_BELOW: &str = "Only available for files found in subfolders";
pub const SEVERAL_FOLDERS: &str = "These items are in different folders";
/// Paste and a new folder have no place among what was found.
pub const NO_PLACE: &str = "These items are in different folders. Open one of those folders first";
/// The same for files that are dragged there.
pub const NO_DROP: &str = "Can’t drop into search results";
/// Behind the name of a file that was found in a folder below: the way there.
/// The folders stand in their order whichever way their letters go, and no
/// sign in one of their names turns the rest round.
pub fn found_in(way: &str) -> String {
    let (way, _) = crate::tile::told(way.into());
    format!("in {}", way.replace('\\', "\u{200e} › \u{200e}"))
}
#[test]
fn a_way_is_told_in_the_order_of_its_folders() {
    let plain = |way: &str| found_in(way).replace('\u{200e}', "");
    assert_eq!(plain(r"Photos\2024"), "in Photos › 2024");
    assert_eq!(plain("a\u{202e}b"), "in ab");
    assert_eq!(found_in("Old"), "in Old")
}
/// What a screen reader calls the list of what was found.
pub fn found_below(folder: &str) -> String {
    format!("Found in {folder} and below")
}
pub fn found(n: usize) -> String {
    format!("{} found", counted(n))
}
/// The line about a search: how much there is, whether it still looks, and
/// what it could not look into.
pub fn search(found: String, looks: bool, reached: Reached, stopped: bool) -> String {
    let mut all = found;
    if looks {
        all.push_str(", still searching")
    } else if stopped {
        all.push_str(", stopped. Press F5 to search again")
    }
    let folders = |n: u32| match n {
        1 => "1 folder".into(),
        n => format!("{} folders", counted(n as usize)),
    };
    let more = [
        reached
            .full
            .then(|| "There are more results. Type more to narrow it down".into()),
        (reached.shut > 0).then(|| format!("{} couldn’t be opened", folders(reached.shut))),
        (reached.away > 0).then(|| match reached.away {
            1 => "1 folder is online only".into(),
            n => format!("{} are online only", folders(n)),
        }),
    ];
    for part in more.into_iter().flatten() {
        let part: String = part;
        all.push_str(". ");
        all.push_str(&part)
    }
    all
}
/// Nothing was found yet, and it takes its time.
pub fn looking(filter: &str) -> State {
    State {
        title: format!("Searching for “{filter}”"),
        more: "In this folder and subfolders".into(),
        step: "Stop",
    }
}
/// Nothing was found, and it is over.
pub fn none_below(filter: &str, reached: Reached, stopped: bool) -> State {
    let more = search(String::new(), false, reached, stopped);
    State {
        title: format!("No matches for “{filter}” here or in subfolders"),
        more: match more.trim_start_matches([',', '.', ' ']) {
            "stopped. Press F5 to search again" => {
                "Search stopped. Press F5 to search again".into()
            }
            more => more.into(),
        },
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
/// What was typed leads nowhere. `near` is the nearest folder that is there.
pub fn not_found(name: &str, near: Option<&str>) -> State {
    State {
        title: format!("{name} wasn’t found"),
        more: near.map_or_else(String::new, nearest),
        step: "Open it",
    }
}
/// The name of a folder, or the drive where it has none.
pub(crate) fn last_of(path: &Path) -> Cow<'_, str> {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
}
fn nearest(near: &str) -> String {
    format!("The nearest existing folder is {near}.")
}
pub fn trouble(t: &Trouble, name: &str) -> State {
    let state = |title: String, more: &str, step| State {
        title,
        more: more.into(),
        step,
    };
    match t {
        Trouble::Gone(above) => State {
            title: format!("{name} is no longer there"),
            more: nearest(&last_of(above)),
            step: "Open it",
        },
        Trouble::Refused => state(
            format!("You don’t have permission to open {name}"),
            "Windows restricts this folder to other accounts.",
            GO_BACK,
        ),
        Trouble::Away => state(
            format!("{name} isn’t responding"),
            "Its drive or server is unreachable.",
            "Try again",
        ),
        Trouble::SignIn => state(
            format!("{name} requires sign-in"),
            "The server didn’t accept this account.",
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
            "Sable doesn’t access this drive.",
            GO_BACK,
        ),
        Trouble::Other(code) => State {
            title: format!("{name} can’t be read"),
            more: format!("Windows returned error {code}."),
            step: "Try again",
        },
    }
}
/// What went wrong with opening a file.
pub fn not_opened(name: &str, code: u32) -> String {
    match code {
        2 | 3 => format!("{name} is no longer there"),
        5 => format!("Windows doesn’t allow opening {name}"),
        1223 => format!("{name} wasn’t opened"),
        code => format!("Couldn’t open {name}. Windows returned error {code}"),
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
    assert_eq!(when(900, 13, 1601, false, true), "");
    // A file from tomorrow has its day too.
    assert_eq!(when(-1, 13, 2026, false, true), "Dec 23 13:20")
}
