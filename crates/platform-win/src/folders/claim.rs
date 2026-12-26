//! Sable as the program Windows opens folders with, and the way back.
//!
//! Windows asks the user's classes which program opens a folder. Sable writes
//! its command there for each way of asking, and keeps a copy of what was
//! there before. The order is what makes it safe:
//!
//! - The copy is on the disk before the first class is touched, and a mark
//!   says that it is whole.
//! - A verb is there with its command in one step, or changes hands in one.
//!   Between any two writes Windows finds one program that opens folders.
//! - The values that say which verb a double click means come last, and go
//!   first on the way back.
//! - On the way back only what is still Sable's is changed. Who took folders
//!   after Sable keeps them, and a program that is gone does not get them
//!   back: Windows itself answers then.
//!
//! It is a command line and never a class of code. Windows starts it for every
//! program, also for one that runs as administrator, and a class that cannot
//! be reached means that no folder opens at all.
use super::{registry::*, *};
use windows::Win32::{
    Storage::FileSystem::SearchPathW, System::Environment::ExpandEnvironmentStringsW,
    System::Registry::*,
};

/// Something that Windows asks a program for by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Class {
    Folder,
    Drive,
    /// Win+E, the taskbar's button, and `explorer.exe` alone.
    WinE,
    ThisPc,
    Bin,
}
impl Class {
    pub const ALL: [Self; 5] = [
        Self::Folder,
        Self::Drive,
        Self::WinE,
        Self::ThisPc,
        Self::Bin,
    ];
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Folder => "Directory",
            Self::Drive => "Drive",
            Self::WinE => registry::WIN_E,
            Self::ThisPc => registry::THIS_PC,
            Self::Bin => registry::BIN,
        }
    }
    /// What Windows' own functions call it.
    fn name(self) -> &'static str {
        self.key().trim_start_matches(r"CLSID\")
    }
    fn verbs(self) -> &'static [&'static str] {
        match self {
            Self::Folder | Self::Drive => &["open", "explore"],
            Self::WinE => &["opennewwindow"],
            Self::ThisPc | Self::Bin => &["open"],
        }
    }
    /// Whether it has to be said which verb a double click means. For the PC
    /// as a whole that is `none`, which sends every folder to File Explorer.
    fn chooses(self) -> bool {
        self != Self::WinE
    }
    fn command(self, exe: &str) -> String {
        let what = match self {
            Self::Folder | Self::Drive => " \"%1\"",
            // Windows would name its own class here, which says nothing.
            Self::WinE => "",
            Self::ThisPc => " \"shell:MyComputerFolder\"",
            Self::Bin => " \"shell:RecycleBinFolder\"",
        };
        format!("\"{exe}\" --open{what}")
    }
}
/// Windows shows no verb in a menu that has this.
const UNSEEN: &str = "ProgrammaticAccessOnly";
/// Names the code that answers in place of the command. An empty one hides
/// the one Windows' own entry has, for the command would not be used.
const CODE: &str = "DelegateExecute";

/// One thing that is written: a verb, or which of them a double click means.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Spot {
    /// Below the classes, `Directory\shell` and the like.
    shell: String,
    verb: Option<String>,
}
impl Spot {
    fn at(&self) -> String {
        match &self.verb {
            Some(verb) => format!(r"Classes\{}\{verb}", self.shell),
            None => format!(r"Classes\{}", self.shell),
        }
    }
    /// As it is kept beside the copy. A choice ends in a `\`.
    fn text(&self) -> String {
        format!(r"{}\{}", self.shell, self.verb.as_deref().unwrap_or(""))
    }
    fn parse(text: &str) -> Option<Self> {
        let (shell, verb) = text.rsplit_once('\\')?;
        Some(Self {
            shell: shell.into(),
            verb: (!verb.is_empty()).then(|| verb.into()),
        })
    }
    fn class(&self) -> Option<Class> {
        let shell = |class: &Class| format!(r"{}\shell", class.key());
        Class::ALL
            .into_iter()
            .find(|class| shell(class).eq_ignore_ascii_case(&self.shell))
    }
    /// The Sable that this verb starts, wherever that is or was.
    fn sable(&self, root: &Root) -> Option<PathBuf> {
        let line = root.read(&format!(r"{}\command", self.at()))?.text("")?;
        let (exe, rest) = split(&line)?;
        let is = self.verb.is_some() && named(&exe, "sable.exe") && rest.starts_with("--open");
        is.then_some(exe)
    }
    fn look(&self, root: &Root) -> Option<Node> {
        let node = root.read(&self.at())?;
        match self.verb {
            Some(_) => Some(node),
            None => Some(Node::default().with(node.value("")?.clone())),
        }
    }
}
/// Everything that is written for these, in the order it is written.
fn spots(classes: &[Class]) -> Vec<(Class, Spot)> {
    let shell = |class: Class| format!(r"{}\shell", class.key());
    let verbs = classes.iter().flat_map(|&class| {
        class.verbs().iter().map(move |verb| {
            let verb = Some(verb.to_string());
            let shell = shell(class);
            (class, Spot { shell, verb })
        })
    });
    let choices = classes.iter().filter(|class| class.chooses());
    let choices = choices.map(|&class| {
        let shell = shell(class);
        (class, Spot { shell, verb: None })
    });
    verbs.chain(choices).collect()
}
/// The keys above those, the innermost first.
fn above(classes: &[Class]) -> Vec<String> {
    let each = |class: &Class| {
        let class = format!(r"Classes\{}", class.key());
        [format!(r"{class}\shell"), class]
    };
    let mut all: Vec<_> = classes.iter().flat_map(each).collect();
    all.push(r"Classes\CLSID".into());
    all
}
fn ours(class: Class, spot: &Spot, exe: &str) -> Node {
    let Some(verb) = &spot.verb else {
        return Node::default().with(string("", "open"));
    };
    let command = Node::default()
        .with(string("", &class.command(exe)))
        .with(string(CODE, ""));
    let node = Node::default().holding("command", command);
    // Windows' own is for programs too. In a menu it would stand beside
    // "Open" and do the same.
    match &**verb {
        "explore" => node.with(string(UNSEEN, "")),
        _ => node,
    }
}

/// What is there of each spot, and what was.
struct Slot {
    spot: Spot,
    was: Option<Node>,
    ours: Node,
}
/// What Sable keeps for the way back.
struct Kept {
    exe: String,
    /// See `Claim::copy`.
    copy: String,
    /// Not taken, because somebody had taken these from Sable before.
    lost: Vec<Class>,
    /// Without this nothing had been changed yet.
    whole: bool,
    /// Everything was written once. From then on what differs is someone
    /// else's doing, and not a take-over that was cut.
    held: bool,
    /// Folders are on their way back. Whoever finds this goes on with it, and
    /// takes nothing again.
    leaving: bool,
    made: Vec<String>,
    slots: Vec<Slot>,
}
const BEFORE: &str = r"Sable\Before";
const RESTING: &str = r"Sable\Resting";
impl Kept {
    fn read(root: &Root) -> Option<Self> {
        let node = root.read(BEFORE)?;
        let flag = |name: &str| node.number(name) == Some(1);
        let slot = |(_, key): &(String, Node)| {
            Some(Slot {
                spot: Spot::parse(&key.text("At")?)?,
                was: key.key("was").cloned(),
                ours: key.key("ours")?.clone(),
            })
        };
        Some(Self {
            exe: node.text("Exe").unwrap_or_default(),
            copy: node.text("Copy").unwrap_or_default(),
            lost: lost_in(&node),
            whole: flag("Whole"),
            held: flag("Held"),
            leaving: flag("Leaving"),
            made: node.value("Made").map(listed).unwrap_or_default(),
            slots: node.keys.iter().filter_map(slot).collect(),
        })
    }
    fn node(&self) -> Node {
        let mut node = Node::default()
            .with(string("Exe", &self.exe))
            .with(string("Copy", &self.copy))
            .with(names_of("Lost", &self.lost))
            .with(list("Made", &self.made));
        for (i, slot) in self.slots.iter().enumerate() {
            let mut key = Node::default()
                .with(string("At", &slot.spot.text()))
                .holding("ours", slot.ours.clone());
            if let Some(was) = &slot.was {
                key = key.holding("was", was.clone())
            }
            node = node.holding(&format!("{i:02}"), key)
        }
        node
    }
    /// The verb a double click on this class goes to, where that is not
    /// Sable's any more and not what was there before either.
    fn newcomer(&self, root: &Root, shell: &str) -> bool {
        let open = |slot: &&Slot| {
            slot.spot.shell.eq_ignore_ascii_case(shell) && slot.spot.verb.as_deref() == Some("open")
        };
        let slot = self.slots.iter().find(open);
        slot.is_some_and(|slot| self.whose(root, slot) == Whose::Theirs)
    }
    fn whose(&self, root: &Root, slot: &Slot) -> Whose {
        let Some(now) = slot.spot.look(root) else {
            return Whose::Nobody;
        };
        let was = slot.was.as_ref();
        if slot.spot.verb.is_none() && self.newcomer(root, &slot.spot.shell) {
            // Everyone writes the same here, `open`. It belongs to whoever
            // has that verb.
            return Whose::Theirs;
        }
        if now.same(&slot.ours) {
            return Whose::Ours;
        }
        if self.held && slot.spot.verb.is_some() && !names_one(&now) {
            // An uninstaller has taken out what the verb starts, and left the
            // rest. No program has folders by that.
            return Whose::Between;
        }
        if was.is_some_and(|was| now.same(was)) {
            // The same program has claimed it again, or never lost it.
            return if self.held {
                Whose::Theirs
            } else {
                Whose::Untouched
            };
        }
        // It may write no more than the value that decides, and leave what
        // Sable put beside that.
        let decides = |node: &Node| {
            let command = node.key("command")?;
            let code = command.text(CODE).filter(|id| !id.trim().is_empty());
            code.or_else(|| command.text(""))
        };
        let before = was.and_then(decides);
        if self.held && !self.leaving && before.is_some() && decides(&now) == before {
            return Whose::Theirs;
        }
        // A verb that comes or goes is unseen for that moment.
        let unseen = Node::default().with(string(UNSEEN, ""));
        let known: Vec<_> = was.into_iter().chain([&slot.ours, &unseen]).collect();
        if now.within(&known) {
            Whose::Between
        } else {
            Whose::Theirs
        }
    }
    /// What Sable has taken, whoever has it by now.
    fn has(&self) -> Vec<Class> {
        let spots = self.slots.iter().filter_map(|slot| slot.spot.class());
        each_once(spots)
    }
    /// What somebody else has taken from it.
    fn lost(&self, root: &Root) -> Vec<Class> {
        let theirs = |slot: &&Slot| self.whose(root, slot) == Whose::Theirs;
        let now = self.slots.iter().filter(theirs);
        let now = now.filter_map(|slot| slot.spot.class());
        each_once(self.lost.iter().copied().chain(now))
    }
    /// What becomes of a spot on the way back. Nothing where it stays as it
    /// is.
    fn back<'a>(&'a self, root: &Root, slot: &'a Slot, world: &World) -> Option<Option<&'a Node>> {
        if !matches!(
            self.whose(root, slot),
            Whose::Ours | Whose::Between | Whose::Nobody
        ) {
            return None;
        }
        let was = slot.was.as_ref();
        Some(was.filter(|was| match slot.spot.verb {
            Some(_) => world.answers(&slot.spot.text(), was),
            None => self.chosen_is_there(root, &slot.spot.shell, was, world),
        }))
    }
    /// Whether the verb that a double click meant before will be there again.
    fn chosen_is_there(&self, root: &Root, shell: &str, was: &Node, world: &World) -> bool {
        let verb = was.text("").unwrap_or_default();
        if verb.is_empty() || verb.eq_ignore_ascii_case("none") {
            return true;
        }
        let at = format!(r"{shell}\{verb}");
        let answers = |node: &Node| world.answers(&at, node);
        let same = |slot: &&Slot| slot.spot.text().eq_ignore_ascii_case(&at);
        let there = match self.slots.iter().find(same) {
            Some(slot) if self.whose(root, slot) == Whose::Theirs => true,
            Some(slot) => slot.was.as_ref().is_some_and(answers),
            // One of the other program's own, which Sable never touches.
            None => root
                .read(&format!(r"Classes\{at}"))
                .is_some_and(|node| answers(&node)),
        };
        there || (world.machine)(&at)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Whose {
    Ours,
    /// Part of it is Sable's: a write was cut there.
    Between,
    Nobody,
    /// As before, in a take-over that has not got there yet.
    Untouched,
    Theirs,
}
/// Whether a verb says at all what it starts: by a command, or by code.
fn names_one(verb: &Node) -> bool {
    let says = |node: Option<&Node>, name: &str| {
        let text = node.and_then(|node| node.text(name));
        text.is_some_and(|text| !text.trim().is_empty())
    };
    let command = verb.key("command");
    says(command, "")
        || says(command, CODE)
        || says(Some(verb), "ExplorerCommandHandler")
        || says(verb.key("DropTarget"), "Clsid")
}
fn each_once(all: impl Iterator<Item = Class>) -> Vec<Class> {
    let mut once = vec![];
    for class in all {
        if !once.contains(&class) {
            once.push(class)
        }
    }
    once
}
fn names_of(name: &str, classes: &[Class]) -> Value {
    let keys: Vec<_> = classes.iter().map(|class| class.key().into()).collect();
    list(name, &keys)
}
fn lost_in(node: &Node) -> Vec<Class> {
    let names = node.value("Lost").map(listed).unwrap_or_default();
    let named = |name: &String| Class::ALL.into_iter().find(|c| c.key() == name);
    names.iter().filter_map(named).collect()
}

/// What has to be known of the PC to say whether a program still opens
/// folders. A test has one of its own.
pub struct World<'a> {
    pub program: &'a dyn Fn(&Path) -> bool,
    pub class: &'a dyn Fn(&str) -> bool,
    pub machine: &'a dyn Fn(&str) -> bool,
}
impl World<'static> {
    pub fn real() -> Self {
        Self {
            program: &is_program,
            class: &is_class,
            machine: &machine_has,
        }
    }
}
impl World<'_> {
    /// Whether a verb still starts something. A program that is half gone
    /// does not: with its class missing, Windows opens nothing, whatever
    /// command stands beside it.
    fn answers(&self, at: &str, verb: &Node) -> bool {
        let command = verb.key("command");
        let code = |id: Option<String>| {
            let id = id.filter(|id| !id.trim().is_empty())?;
            Some((self.class)(id.trim()))
        };
        let line = |command: &Node| {
            let (text, value) = (command.text("")?, command.value("")?);
            let text = if value.1 == REG_EXPAND_SZ.0 {
                expanded(&text)
            } else {
                text
            };
            let there = |text: &str| split(text).is_some_and(|(exe, _)| (self.program)(&exe));
            (!text.trim().is_empty()).then(|| there(&text))
        };
        let other = || {
            code(verb.text("ExplorerCommandHandler"))
                .or_else(|| code(verb.key("DropTarget")?.text("Clsid")))
        };
        command
            .and_then(|c| code(c.text(CODE)).or_else(|| line(c)))
            .or_else(other)
            // It only added to what the PC has.
            .unwrap_or_else(|| (self.machine)(at))
    }
}
fn expanded(text: &str) -> String {
    let mut to = vec![0u16; 4096];
    let len = unsafe { ExpandEnvironmentStringsW(&HSTRING::from(text), Some(&mut to)) } as usize;
    match len {
        0 => text.into(),
        len if len > to.len() => text.into(),
        len => String::from_utf16_lossy(&to[..len - 1]),
    }
}
/// A program by its path, or by a name that Windows finds.
fn is_program(exe: &Path) -> bool {
    if exe.is_absolute() {
        return exe.is_file();
    }
    let name = HSTRING::from(exe);
    unsafe { SearchPathW(None, &name, windows::core::w!(".exe"), None, None) > 0 }
}
/// A class of code that can still be loaded or started.
fn is_class(id: &str) -> bool {
    let at = format!(r"Software\Classes\CLSID\{id}");
    let found = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .iter()
        .find_map(|root| read(*root, &at));
    let Some(class) = found else {
        // Apps from the Store have theirs in a place of their own.
        let packaged = format!(r"Software\Classes\PackagedCom\ClassIndex\{id}");
        return [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
            .iter()
            .any(|root| read(*root, &packaged).is_some());
    };
    let file = |key: &str| Some(expanded(&class.key(key)?.text("")?));
    match (file("InprocServer32"), file("LocalServer32")) {
        (Some(library), _) => is_program(Path::new(library.trim_matches('"'))),
        (None, Some(line)) => split(&line).is_some_and(|(exe, _)| is_program(&exe)),
        // A service answers for it.
        (None, None) => class.text("AppID").is_some(),
    }
}

/// Who takes folders, and which.
pub struct Claim<'a> {
    pub exe: &'a str,
    /// What tells this copy of Sable from any other. It stays the same where
    /// the copy is moved.
    pub copy: &'a str,
    pub classes: &'a [Class],
}
/// Give a verb what it is to hold, so that Windows never meets half of it.
fn write_verb(pen: &Pen, spot: &Spot, to: Option<&Node>) -> Step {
    let at = spot.at();
    let aside = format!(r"Classes\{}\{ASIDE}", spot.shell);
    let verb = spot.verb.as_deref().unwrap_or_default();
    match (pen.read(&at), to) {
        (None, None) => Ok(()),
        (None, Some(to)) => {
            pen.clear(&aside)?;
            pen.create(&aside)?;
            // Stopped here, it is in nobody's menu.
            pen.set(&aside, &string(UNSEEN, ""))?;
            pen.put(&aside, to)?;
            pen.rename(&aside, verb)?;
            match to.value(UNSEEN) {
                Some(_) => Ok(()),
                None => pen.unset(&at, UNSEEN),
            }
        }
        (Some(_), None) => {
            pen.clear(&aside)?;
            pen.set(&at, &string(UNSEEN, ""))?;
            pen.rename(&at, ASIDE)?;
            pen.clear(&aside)
        }
        (Some(now), Some(to)) => change_verb(pen, &at, &now, to),
    }
}
/// From one program to another in the same key. One of the two answers after
/// every write: either the command or the class of code decides, and the one
/// that decides for the new program is the last of the two to be written,
/// unless it is what silences the other.
fn change_verb(pen: &Pen, at: &str, now: &Node, to: &Node) -> Step {
    let command = format!(r"{at}\command");
    let nothing = Node::default();
    let (from, into) = (now.key("command").unwrap_or(&nothing), to.key("command"));
    if let Some(into) = into {
        pen.create(&command)?;
        let by_code = into.text(CODE).is_some_and(|id| !id.trim().is_empty());
        for name in if by_code { [CODE, ""] } else { ["", CODE] } {
            pen.turn(&command, name, into.value(name))?
        }
    }
    rest_of(pen, at, now, to)?;
    match into {
        Some(into) => rest_of(pen, &command, from, into),
        None => pen.clear(&command),
    }
}
/// Everything in a key but its command, which has had its turn.
fn rest_of(pen: &Pen, at: &str, now: &Node, to: &Node) -> Step {
    for value in &to.values {
        pen.set(at, value)?
    }
    for value in now.values.iter().filter(|v| to.value(&v.0).is_none()) {
        pen.unset(at, &value.0)?
    }
    let other = |key: &&(String, Node)| !key.0.eq_ignore_ascii_case("command");
    for (name, key) in to.keys.iter().filter(other) {
        let at = format!(r"{at}\{name}");
        if pen.read(&at).is_some_and(|now| !now.same(key)) {
            pen.clear(&at)?
        }
        pen.put(&at, key)?
    }
    for (name, _) in now.keys.iter().filter(other) {
        if to.key(name).is_none() {
            pen.clear(&format!(r"{at}\{name}"))?
        }
    }
    Ok(())
}
fn write_spot(pen: &Pen, spot: &Spot, to: Option<&Node>) -> Step {
    if spot.verb.is_some() {
        return write_verb(pen, spot, to);
    }
    if to.is_none() && !pen.has(&spot.at()) {
        return Ok(());
    }
    pen.create(&spot.at())?;
    pen.turn(&spot.at(), "", to.and_then(|node| node.value("")))
}
/// What a cut has left of a verb that was being made or taken apart.
fn sweep(pen: &Pen) -> Step {
    for class in Class::ALL {
        pen.clear(&format!(r"Classes\{}\shell\{ASIDE}", class.key()))?
    }
    Ok(())
}
/// Forget what was before. Without its mark first, so that a cut here never
/// leaves half a copy that still looks whole.
fn forget(pen: &Pen, at: &str) -> Step {
    pen.unset(at, "Whole")?;
    pen.clear(at)?;
    pen.prune("Sable")
}

/// Take folders. `ready` is called with the text of `Give folders back.reg`
/// once the way back is on the disk and before anything has changed. What is
/// `lost` was taken from Sable by somebody, and stays theirs until a person
/// asks for it. The answer is what was taken.
pub fn take(
    pen: &Pen,
    claim: &Claim,
    lost: &[Class],
    world: &World,
    ready: &mut dyn FnMut(&str) -> Step,
) -> Step<Vec<Class>> {
    let classes = claim.classes.iter().filter(|class| !lost.contains(class));
    let classes: Vec<_> = classes.copied().collect();
    if classes.is_empty() {
        return Ok(classes);
    }
    // Whatever a Sable holds now goes back first, so that what is copied is
    // never Sable's own. That is also how a copy that has moved goes on.
    // Without a note there is nothing to give back, and the verbs only go.
    give_back_only(pen, world)?;
    strip(pen, world, &|_| true)?;
    let slot = |(class, spot): (Class, Spot)| Slot {
        was: spot.look(pen),
        ours: ours(class, &spot, claim.exe),
        spot,
    };
    let above = above(&classes);
    let kept = Kept {
        exe: claim.exe.into(),
        copy: claim.copy.into(),
        lost: lost.into(),
        whole: false,
        held: false,
        leaving: false,
        made: above.into_iter().filter(|at| !pen.has(at)).collect(),
        slots: spots(&classes).into_iter().map(slot).collect(),
    };
    pen.clear(BEFORE)?;
    pen.put(BEFORE, &kept.node())?;
    pen.flush("Sable")?;
    pen.set(BEFORE, &number("Whole", 1))?;
    pen.flush("Sable")?;
    if let Err(fault) = ready(&way_back(pen, &kept)) {
        forget(pen, BEFORE)?;
        return Err(fault);
    }
    let written = kept
        .slots
        .iter()
        .try_for_each(|slot| write_spot(pen, &slot.spot, Some(&slot.ours)))
        .and_then(|_| pen.set(BEFORE, &number("Held", 1)))
        .and_then(|_| forget(pen, RESTING))
        .and_then(|_| pen.flush("Classes"))
        .and_then(|_| pen.flush("Sable"));
    if written.is_err() {
        // All of it or nothing. Where this fails too, the next start does it.
        give_back_only(pen, world)?
    }
    written.map(|()| classes)
}
/// Finish what was cut, in the direction it was going, and write again what
/// has gone missing. What somebody else has claimed since is theirs.
pub fn mend(pen: &Pen, world: &World) -> Step {
    let kept = Kept::read(pen).filter(|kept| kept.whole && !kept.leaving);
    let Some(kept) = kept else {
        return give_back_only(pen, world);
    };
    sweep(pen)?;
    for slot in &kept.slots {
        let whose = kept.whose(pen, slot);
        if !matches!(whose, Whose::Ours | Whose::Theirs) {
            write_spot(pen, &slot.spot, Some(&slot.ours))?
        }
    }
    pen.set(BEFORE, &number("Held", 1))?;
    forget(pen, RESTING)?;
    pen.flush("Classes")?;
    pen.flush("Sable")
}
/// The verbs that Sable has taken and that are there and start nothing, so that
/// Windows finds nobody for a double click. Never where the verb is somebody
/// else's by now, and never while folders are being taken or given back.
/// Where the whole verb is gone, Windows itself answers.
pub fn dead_verbs(root: &Root, world: &World) -> Vec<String> {
    let kept = Kept::read(root).filter(|kept| kept.whole && kept.held && !kept.leaving);
    let dead = |kept: &Kept, slot: &Slot| {
        let there = slot.spot.verb.as_ref().and_then(|_| slot.spot.look(root));
        there.is_some_and(|verb| !world.answers(&slot.spot.text(), &verb))
            && kept.whose(root, slot) == Whose::Between
    };
    kept.map_or(vec![], |kept| {
        let all = kept.slots.iter().filter(|slot| dead(&kept, slot));
        all.map(|slot| slot.spot.text()).collect()
    })
}
/// Whether there is any of those.
pub fn starts_nothing(root: &Root, world: &World) -> bool {
    !dead_verbs(root, world).is_empty()
}
/// Give folders back to whoever had them.
pub fn give_back(pen: &Pen, world: &World) -> Step {
    give_back_only(pen, world)?;
    forget(pen, RESTING)
}
fn give_back_only(pen: &Pen, world: &World) -> Step {
    sweep(pen)?;
    let Some(kept) = Kept::read(pen) else {
        return Ok(());
    };
    if kept.whole {
        pen.set(BEFORE, &number("Leaving", 1))?;
        pen.flush("Sable")?;
        for slot in kept.slots.iter().rev() {
            if let Some(to) = kept.back(pen, slot, world) {
                write_spot(pen, &slot.spot, to)?
            }
        }
        for at in &kept.made {
            pen.prune(at)?
        }
        pen.flush("Classes")?
    }
    forget(pen, BEFORE)
}
/// Whether any verb starts one of these copies of Sable.
pub fn starts_any(root: &Root, of: &dyn Fn(&Path) -> bool) -> bool {
    let all = spots(&Class::ALL);
    all.iter()
        .any(|(_, s)| s.sable(root).is_some_and(|e| of(&e)))
}
/// Take away every verb that starts one of these copies of Sable and is still
/// there after folders were given back. That is so where somebody has removed
/// the copy of what was before. Nobody is put back then, so Windows itself
/// answers.
///
/// Somebody may have named code of its own beside Sable's command. Windows
/// asks that code, so the verb is theirs, and only the command goes.
pub fn strip(pen: &Pen, world: &World, of: &dyn Fn(&Path) -> bool) -> Step {
    let all: Vec<_> = spots(&Class::ALL).into_iter().map(|s| s.1).collect();
    let command = |spot: &Spot| format!(r"{}\command", spot.at());
    let by_code = |spot: &&Spot| {
        let code = pen.read(&command(spot)).and_then(|node| node.text(CODE));
        code.is_some_and(|id| !id.trim().is_empty() && (world.class)(id.trim()))
    };
    let (theirs, ours): (Vec<_>, Vec<_>) = all
        .iter()
        .filter(|s| s.sable(pen).is_some_and(|exe| of(&exe)))
        .partition(by_code);
    for spot in &theirs {
        pen.unset(&command(spot), "")?
    }
    if ours.is_empty() {
        return match theirs.is_empty() {
            true => Ok(()),
            false => pen.flush("Classes"),
        };
    }
    // First what a double click means, where that is the verb that goes.
    let chosen = |spot: &&Spot| {
        let open = |s: &&Spot| s.shell == spot.shell && s.verb.as_deref() == Some("open");
        let means = spot.look(pen).and_then(|n| n.text(""));
        spot.verb.is_none()
            && means.is_some_and(|verb| verb.eq_ignore_ascii_case("open"))
            && ours.iter().copied().any(|s| open(&s))
    };
    for spot in all.iter().filter(chosen).chain(ours.iter().copied()) {
        write_spot(pen, spot, None)?
    }
    for at in above(&Class::ALL) {
        pen.prune(&at)?
    }
    pen.flush("Classes")
}
/// Give folders back for as long as Sable does not run, or is being replaced.
/// How they look afterwards is written down first: at the next start that
/// tells whether anybody else has taken them meanwhile. `copy` is what this
/// copy of Sable is known by now, for an update may have replaced it.
pub fn rest(pen: &Pen, world: &World, copy: &str) -> Step {
    // One that was turned off, and cut before the end of that, stays off.
    let Some(kept) = Kept::read(pen).filter(|kept| kept.whole && !kept.leaving) else {
        return give_back_only(pen, world);
    };
    let lost = kept.lost(pen);
    let mut node = Node::default()
        .with(string("Exe", &kept.exe))
        .with(string("Copy", copy))
        .with(names_of("Lost", &lost));
    let rests = |slot: &&Slot| slot.spot.class().is_some_and(|c| !lost.contains(&c));
    for (i, slot) in kept.slots.iter().filter(rests).enumerate() {
        let left = match kept.back(pen, slot, world) {
            Some(to) => to.cloned(),
            None => slot.spot.look(pen),
        };
        let mut key = Node::default().with(string("At", &slot.spot.text()));
        if let Some(left) = left {
            key = key.holding("left", left)
        }
        node = node.holding(&format!("{i:02}"), key)
    }
    forget(pen, RESTING)?;
    pen.put(RESTING, &node)?;
    pen.set(RESTING, &number("Whole", 1))?;
    pen.flush("Sable")?;
    give_back_only(pen, world)
}
/// Take folders again after a rest, but for what somebody else has taken
/// before it or meanwhile. The answer is what was taken. Where that is
/// nothing, nothing is changed.
pub fn resume(
    pen: &Pen,
    claim: &Claim,
    world: &World,
    ready: &mut dyn FnMut(&str) -> Step,
) -> Step<Vec<Class>> {
    // The rest itself may have been cut.
    give_back_only(pen, world)?;
    let Some(node) = pen.read(RESTING) else {
        return Ok(vec![]);
    };
    take(pen, claim, &taken_since(pen, &node, world), world, ready)
}
/// What is somebody else's after a rest. One that has only gone, and left its
/// keys or none, has taken nothing.
fn taken_since(root: &Root, node: &Node, world: &World) -> Vec<Class> {
    let taken = |key: &Node| {
        let spot = key.text("At").and_then(|at| Spot::parse(&at))?;
        let now = spot.look(root)?;
        let as_left = key.key("left").is_some_and(|left| now.same(left));
        (!as_left && spot.is_somebodys(root, &now, world)).then(|| spot.class())?
    };
    let now = node.keys.iter().filter_map(|(_, key)| taken(key));
    let mut all = each_once(lost_in(node).into_iter().chain(now));
    // Who has all of these is the file manager of this PC. Sable does not come
    // back for This PC and the bin alone.
    let manages = [Class::Folder, Class::Drive, Class::WinE];
    if manages.iter().all(|class| all.contains(class)) {
        all = Class::ALL.into()
    }
    all
}
impl Spot {
    /// Whether there is a program behind this. For a choice that is the one
    /// behind the verb it names.
    fn is_somebodys(&self, root: &Root, now: &Node, world: &World) -> bool {
        if self.verb.is_some() {
            return world.answers(&self.text(), now);
        }
        let verb = now.text("").unwrap_or_default();
        let at = format!(r"{}\{verb}", self.shell);
        let named = !verb.is_empty() && !verb.eq_ignore_ascii_case("none");
        named
            && root
                .read(&format!(r"Classes\{at}"))
                .is_some_and(|node| world.answers(&at, &node))
    }
}

/// How things stand, as far as the registry tells. Reading it changes nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Sable has nothing to do with folders here.
    Off,
    Held {
        exe: PathBuf,
        /// See `Claim::copy`.
        copy: String,
        /// All that it has taken.
        has: Vec<Class>,
        /// Taken from it by somebody else, now or before it last started.
        lost: Vec<Class>,
        /// Something is missing, or was never finished.
        broken: bool,
    },
    /// Given back until that Sable starts again.
    Resting {
        exe: PathBuf,
        copy: String,
        /// Somebody else has all of it by now.
        taken: bool,
    },
}
impl Standing {
    pub fn read(root: &Root) -> Self {
        Self::read_in(root, &World::real())
    }
    fn read_in(root: &Root, world: &World) -> Self {
        if let Some(kept) = Kept::read(root).filter(|kept| kept.whole) {
            let whose = |slot| kept.whose(root, slot);
            let sound = |slot| matches!(whose(slot), Whose::Ours | Whose::Theirs);
            let aside =
                |class: &Class| root.has(&format!(r"Classes\{}\shell\{ASIDE}", class.key()));
            return Self::Held {
                has: kept.has(),
                lost: kept.lost(root),
                broken: !kept.held
                    || kept.leaving
                    || !kept.slots.iter().all(sound)
                    || Class::ALL.iter().any(aside),
                exe: kept.exe.into(),
                copy: kept.copy,
            };
        }
        match root.read(RESTING) {
            Some(node) if node.number("Whole") == Some(1) => {
                let spots = node.keys.iter().filter_map(|(_, key)| key.text("At"));
                let mut had = spots.filter_map(|at| Spot::parse(&at)?.class());
                let taken = taken_since(root, &node, world);
                Self::Resting {
                    exe: node.text("Exe").unwrap_or_default().into(),
                    copy: node.text("Copy").unwrap_or_default(),
                    taken: had.all(|class| taken.contains(&class)),
                }
            }
            _ => Self::Off,
        }
    }
}

/// Windows' own answer for one class and verb, in the way `folders` asks.
pub type Asked<'a> = &'a dyn Fn(&str, &str, ASSOCSTR) -> Option<String>;
/// Whether Windows would start this Sable for all of these, by its own word.
/// If not, the first that would go elsewhere. A verb without a name is what a
/// double click means.
pub fn check(classes: &[Class], exe: &str, ask: Asked) -> std::result::Result<(), Class> {
    for &class in classes {
        let chosen = class.chooses().then_some("");
        for verb in class.verbs().iter().copied().chain(chosen) {
            let line = ask(class.name(), verb, ASSOCSTR_COMMAND);
            let code = ask(class.name(), verb, ASSOCSTR_DELEGATEEXECUTE);
            if line.as_deref() != Some(&class.command(exe)) || code.is_some() {
                return Err(class);
            }
        }
    }
    Ok(())
}
/// The same for the way back: whether anything still starts this Sable.
pub fn still_starts(exe: &str, ask: Asked) -> Option<Class> {
    let starts = |class: Class, verb: &str| {
        ask(class.name(), verb, ASSOCSTR_COMMAND)
            .is_some_and(|line| line.to_lowercase().contains(&exe.to_lowercase()))
    };
    Class::ALL.into_iter().find(|&class| {
        let chosen = class.chooses().then_some("");
        let mut verbs = class.verbs().iter().copied().chain(chosen);
        verbs.any(|verb| starts(class, verb))
    })
}
/// The answers for a root that Windows does not ask: what is written there,
/// and nothing of what the PC has for everyone.
pub fn written(root: &Root, class: &str, verb: &str, what: ASSOCSTR) -> Option<String> {
    let class = Class::ALL.into_iter().find(|c| c.name() == class)?;
    let shell = format!(r"Classes\{}\shell", class.key());
    let chosen = || root.read(&shell)?.text("");
    let verb = Some(verb.to_string()).filter(|v| !v.is_empty());
    let verb = verb.or_else(chosen)?;
    let command = root.read(&format!(r"{shell}\{verb}\command"))?;
    let name = if what == ASSOCSTR_DELEGATEEXECUTE {
        CODE
    } else {
        ""
    };
    command.text(name).filter(|text| !text.is_empty())
}
/// Who opens each of these now, by name: nothing where that is Windows.
pub fn who(class: Class) -> Option<String> {
    let verb = class.verbs()[0];
    let line = ask_windows(class.name(), verb, ASSOCSTR_COMMAND)?;
    let (exe, _) = split(&line)?;
    if named(&exe, "explorer.exe") {
        return None;
    }
    ask_windows(class.name(), verb, ASSOCSTR_FRIENDLYAPPNAME)
        .or_else(|| Some(exe.file_stem()?.to_string_lossy().into_owned()))
}

/// `Give folders back.reg`, for the day on which Sable cannot do it. It takes
/// away what is Sable's and puts back nobody, so that Windows itself answers:
/// whoever was there before may be gone by then.
fn way_back(root: &Root, kept: &Kept) -> String {
    let mut text = String::from("Windows Registry Editor Version 5.00\r\n");
    let mut line = |s: String| {
        text += &s;
        text += "\r\n"
    };
    for slot in kept.slots.iter().rev() {
        let key = format!(r"HKEY_CURRENT_USER\{}", root.path(&slot.spot.at()));
        line(String::new());
        match slot.spot.verb {
            Some(_) => line(format!("[-{key}]")),
            None => {
                line(format!("[{key}]"));
                line("@=-".into())
            }
        }
    }
    for own in [BEFORE, RESTING] {
        line(String::new());
        line(format!(r"[-HKEY_CURRENT_USER\{}]", root.path(own)))
    }
    text
}
/// As Windows' own editor writes such a file.
pub fn reg_file(text: &str) -> Vec<u8> {
    let wide = std::iter::once(0xfeff).chain(text.encode_utf16());
    wide.flat_map(u16::to_le_bytes).collect()
}
/// Tell every program that shows icons and menus to ask again.
pub fn tell_windows() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
}

#[cfg(test)]
mod tests;
