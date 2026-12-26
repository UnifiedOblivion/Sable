//! Who opens folders on this PC: the processes that may change it, and what
//! the running Sable asks of them.
//!
//! `--take-folders` makes it Sable, `--take-folders again` puts right what a
//! cut, a cleaner or a move has left, `--take-folders mend` does so for a verb
//! of a running Sable's that starts nothing, `--give-back` returns folders to whoever
//! had them, and `--give-back for-now` does so until this Sable starts again.
//! Each does its one thing and ends, and says with its exit code how it went.
//! No other process of Sable's can write there: see `folders::registry`.
use platform_win::{
    folders::{
        ask_windows,
        claim::{self, Claim, Class, Standing, World},
        is_built_in,
        keys::{listen, Over, Pace},
        registry::{Fault, Pen, Root},
    },
    pipe::{self, elevated},
    Process,
};
use std::{
    fs,
    io::{self, Write},
    os::windows::io::AsRawHandle,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, OnceLock},
};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0},
        Storage::FileSystem::{FileIdInfo, GetFileInformationByHandleEx, FILE_ID_INFO},
        System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject},
        UI::Shell::ASSOCSTR,
    },
};

/// What Sable takes: everything that Files can show.
pub const CLASSES: &[Class] = &Class::ALL;

/// How it went, as the exit code of the process that did it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Done = 0,
    /// This copy of Sable may not: see `may_hold`.
    Refused = 2,
    /// Windows refused a write. All that was written is taken back.
    Failed = 3,
    /// Everything was written, and Windows asks somebody else all the same.
    /// It is taken back.
    Unheard = 4,
    /// Somebody else has taken folders meanwhile, and keeps them.
    Taken = 5,
}
impl End {
    fn of(code: Option<i32>) -> Self {
        let all = [Self::Done, Self::Refused, Self::Unheard, Self::Taken];
        let known = all.into_iter().find(|end| Some(*end as i32) == code);
        known.unwrap_or(Self::Failed)
    }
}

// ---- The processes ----

pub fn take() -> i32 {
    let how = std::env::args().nth(2);
    let end = with_pen(|work| match how.as_deref() {
        Some("again") => work.again(),
        Some("mend") => work.mend(),
        // A person asks for all of it, whoever has it by now.
        _ => work.take_but(&[]),
    });
    end as i32
}
pub fn give_back() -> i32 {
    let end = match std::env::args().nth(2).as_deref() {
        Some("for-now") => for_now(|| false),
        _ => with_pen(|work| work.give_back()),
    };
    end as i32
}
/// Give folders back until this Sable starts again, unless one has. That is
/// asked while nobody else writes: a Sable that starts answers before it
/// looks how folders stand.
pub fn for_now(started: impl Fn() -> bool) -> End {
    with_pen(|work| {
        if started() {
            return Ok(End::Done);
        }
        work.rest()
    })
}
fn with_pen(work: impl FnOnce(&Work) -> Result<End, Fault>) -> End {
    let Some(root) = Root::of_this_run() else {
        return End::Refused;
    };
    let _turn = Turn::wait(&root);
    let exe = std::env::current_exe().unwrap_or_default();
    let done = root.pen().and_then(|pen| {
        let ask = |class: &str, verb: &str, what: ASSOCSTR| {
            if root.is_real() {
                ask_windows(class, verb, what)
            } else {
                claim::written(&root, class, verb, what)
            }
        };
        let before = Standing::read(&root);
        let done = work(&Work {
            pen: &pen,
            exe: &exe,
            copy: copy_of(&exe),
            may: may_hold(&exe, !root.is_real()),
            file: way_back_file(&root),
            ask: &ask,
        });
        // Every icon on the desktop is drawn again for this.
        let same = [&before, &Standing::read(&root)].map(|s| *s == Standing::Off);
        if root.is_real() && same != [true; 2] {
            claim::tell_windows()
        }
        done
    });
    done.unwrap_or_else(|fault| match fault {
        Fault::Refused => End::Refused,
        _ => End::Failed,
    })
}
/// One of these at a time. Two that wrote at once would each take the other's
/// values for what was there before.
struct Turn(Option<Process>);
impl Turn {
    fn wait(root: &Root) -> Self {
        let name = format!(r"Local\Sable-{}", root.path("folders").replace('\\', "-"));
        let mutex = unsafe { CreateMutexW(None, false, &HSTRING::from(name)) };
        Self(mutex.ok().map(Process).filter(|mutex| {
            // Each takes a tenth of a second. One that hangs is not waited
            // for: a give-back has to happen all the same.
            let got = unsafe { WaitForSingleObject(mutex.0, 10_000) };
            [WAIT_OBJECT_0, WAIT_ABANDONED].contains(&got)
        }))
    }
}
impl Drop for Turn {
    fn drop(&mut self) {
        if let Some(mutex) = &self.0 {
            unsafe {
                let _ = ReleaseMutex(mutex.0);
            }
        }
    }
}

/// What tells this file from every other one on the PC. It stays the same when
/// the file is moved or its folder gets another name, and a copy of it has
/// one of its own. Empty where the disk has nothing of the kind.
fn copy_of(exe: &Path) -> String {
    let read = || {
        let file = fs::File::open(exe).ok()?;
        let mut id = FILE_ID_INFO::default();
        let (to, size) = ((&raw mut id).cast(), size_of::<FILE_ID_INFO>() as u32);
        let handle = HANDLE(file.as_raw_handle());
        unsafe { GetFileInformationByHandleEx(handle, FileIdInfo, to, size) }.ok()?;
        let number = u128::from_le_bytes(id.FileId.Identifier);
        Some(format!("{:x}-{number:x}", id.VolumeSerialNumber))
    };
    read().unwrap_or_default()
}
/// Whether a path leads to the program that runs, however it is written: in
/// other letters, or through a junction or a letter made with `subst`.
pub fn is_me(exe: &Path) -> bool {
    let me = std::env::current_exe().unwrap_or_default();
    is_same(exe, &me, || copy_of(&me))
}
fn is_same(exe: &Path, me: &Path, copy: impl Fn() -> String) -> bool {
    exe.as_os_str().eq_ignore_ascii_case(me) || {
        let there = copy_of(exe);
        !there.is_empty() && there == copy()
    }
}

struct Work<'a> {
    pen: &'a Pen,
    exe: &'a Path,
    /// See `Claim::copy`.
    copy: String,
    may: Result<(), &'static str>,
    /// `Give folders back.reg`.
    file: Option<PathBuf>,
    ask: claim::Asked<'a>,
}
impl Work<'_> {
    /// `may_hold` lets no other path through.
    fn name(&self) -> &str {
        self.exe.to_str().unwrap_or_default()
    }
    fn is_me(&self, exe: &Path) -> bool {
        is_same(exe, self.exe, || self.copy.clone())
    }
    fn write_way_back(&self, text: &str) -> Result<(), Fault> {
        let written = self.file.as_ref().map(|file| write_whole(file, text));
        match written {
            Some(Ok(())) => Ok(()),
            // Nothing is taken without it.
            _ => Err(Fault::Refused),
        }
    }
    /// This very file, which was somewhere else then.
    fn is_copy(&self, copy: &str) -> bool {
        !copy.is_empty() && copy == self.copy
    }
    /// How a claim is made says what came of it: the classes that it has now.
    fn claims(&self, how: impl FnOnce(&Claim) -> Result<Vec<Class>, Fault>) -> Result<End, Fault> {
        if self.may.is_err() {
            return Ok(End::Refused);
        }
        let has = how(&Claim {
            exe: self.name(),
            copy: &self.copy,
            classes: CLASSES,
        })?;
        if has.is_empty() {
            return Ok(End::Taken);
        }
        if claim::check(&has, self.name(), self.ask).is_err() {
            self.give_back()?;
            return Ok(End::Unheard);
        }
        Ok(End::Done)
    }
    /// All of it, but for what somebody has taken from Sable before.
    fn take_but(&self, lost: &[Class]) -> Result<End, Fault> {
        let mut ready = |text: &str| self.write_way_back(text);
        self.claims(|claim| claim::take(self.pen, claim, lost, &World::real(), &mut ready))
    }
    /// At a start. What another Sable holds, and is there to hold, is its own.
    fn again(&self) -> Result<End, Fault> {
        let world = World::real();
        if matches!(Standing::read(self.pen), Standing::Held { exe, .. } if self.is_me(&exe)) {
            // What was cut goes on where it was going. That may be back.
            claim::mend(self.pen, &world)?
        }
        match Standing::read(self.pen) {
            Standing::Held { exe, has, lost, .. } if self.is_me(&exe) => {
                if lacks(&has, &lost) {
                    self.take_but(&lost)
                } else if lost.is_empty() {
                    Ok(End::Done)
                } else {
                    Ok(End::Taken)
                }
            }
            // That program is not there any more, and no folder opens. Where
            // this is the same one it goes on from here. Nobody has asked any
            // other one to, and it only puts that right.
            Standing::Held {
                exe, copy, lost, ..
            } if !exe.is_file() => {
                let end = match self.is_copy(&copy) {
                    true => self.take_but(&lost)?,
                    false => return self.give_back(),
                };
                if end != End::Done {
                    self.give_back()?;
                }
                Ok(end)
            }
            Standing::Resting { exe, copy, .. } if self.is_me(&exe) || !exe.is_file() => {
                if !self.is_me(&exe) && !self.is_copy(&copy) {
                    return self.give_back();
                }
                let mut ready = |text: &str| self.write_way_back(text);
                self.claims(|claim| claim::resume(self.pen, claim, &world, &mut ready))
            }
            // Something is there all the same: a copy that was cut before
            // anything had changed, or verbs without a note of them.
            Standing::Off => self.give_back(),
            _ => Ok(End::Done),
        }
    }
    /// While this Sable runs. It is looked at once more here, where nobody
    /// else of Sable's writes: folders may have been given back meanwhile.
    fn mend(&self) -> Result<End, Fault> {
        let world = World::real();
        let mine =
            matches!(Standing::read(self.pen), Standing::Held { exe, .. } if self.is_me(&exe));
        if mine && claim::starts_nothing(self.pen, &world) {
            claim::mend(self.pen, &world)?
        }
        Ok(End::Done)
    }
    /// The Sable that has folders is another one, and it is there.
    fn is_anothers(&self) -> bool {
        match Standing::read(self.pen) {
            Standing::Held { exe, .. } | Standing::Resting { exe, .. } => {
                !self.is_me(&exe) && exe.is_file()
            }
            Standing::Off => false,
        }
    }
    fn give_back(&self) -> Result<End, Fault> {
        if self.is_anothers() {
            return Ok(End::Done);
        }
        claim::give_back(self.pen, &World::real())?;
        self.leaves_nothing()
    }
    fn rest(&self) -> Result<End, Fault> {
        match Standing::read(self.pen) {
            Standing::Held { exe, .. } if self.is_me(&exe) => {
                claim::rest(self.pen, &World::real(), &self.copy)?
            }
            _ if self.is_anothers() => return Ok(End::Done),
            Standing::Held { .. } => return self.give_back(),
            // It rests already, or has nothing.
            Standing::Resting { .. } | Standing::Off => {}
        }
        self.leaves_nothing()
    }
    /// The end of the way back. Somebody may have removed what Sable had
    /// written down of it: then its verbs are there still.
    fn leaves_nothing(&self) -> Result<End, Fault> {
        let left = |exe: &Path| self.is_me(exe) || !exe.is_file();
        claim::strip(self.pen, &World::real(), &left)?;
        if claim::still_starts(self.name(), self.ask).is_some() {
            return Ok(End::Failed);
        }
        // By now it would take folders from whoever has them.
        if let Some(file) = &self.file {
            let _ = fs::remove_file(file);
        }
        Ok(End::Done)
    }
}
/// Whether there is something that this Sable takes and that was never asked
/// for: the one that took folders knew less of them.
fn lacks(has: &[Class], lost: &[Class]) -> bool {
    CLASSES
        .iter()
        .any(|c| !has.contains(c) && !lost.contains(c))
}
/// Beside the settings and outside the program's own folder, for the day on
/// which that is gone.
fn way_back_file(root: &Root) -> Option<PathBuf> {
    const NAME: &str = "Give folders back.reg";
    let folder = if root.is_real() {
        let data = std::env::var_os("LOCALAPPDATA")?;
        platform_win::storage::data_dir_in(Path::new(&data))?
    } else {
        std::env::current_exe().ok()?.parent()?.into()
    };
    Some(folder.join(NAME))
}
/// All of it is on the disk, or the file from before is there still.
fn write_whole(file: &Path, text: &str) -> io::Result<()> {
    let folder = file.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(folder)?;
    let new = file.with_extension("new");
    let mut to = fs::File::create(&new)?;
    to.write_all(&claim::reg_file(text))?;
    to.sync_all()?;
    drop(to);
    fs::rename(new, file)
}

// ---- Which copy of Sable may ----

/// Whether folders may ask for this program from now on. A program that is
/// gone the next morning leaves a PC on which no folder opens.
pub fn may_hold(exe: &Path, tried: bool) -> Result<(), &'static str> {
    let temporary = |exe: &Path| {
        let under = |top: &Path| {
            let lower = |p: &Path| PathBuf::from(p.as_os_str().to_ascii_lowercase());
            lower(exe).starts_with(lower(top))
        };
        let found = fs::canonicalize(std::env::temp_dir()).unwrap_or_default();
        !tried
            && (under(&std::env::temp_dir())
                || exe.canonicalize().is_ok_and(|e| e.starts_with(found)))
    };
    judge(
        exe,
        &Home {
            elevated: elevated(),
            built_in: is_built_in(exe),
            temporary: temporary(exe),
        },
    )
}
struct Home {
    elevated: bool,
    built_in: bool,
    temporary: bool,
}
fn judge(exe: &Path, home: &Home) -> Result<(), &'static str> {
    // Windows puts the folder where a `%` is.
    let plain = |exe: &str| !exe.contains('%') && !exe.starts_with(r"\\");
    let named = exe
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("sable.exe"));
    if home.elevated {
        Err("Start Sable without administrator rights first.")
    } else if !named || !exe.to_str().is_some_and(plain) {
        Err("Move sable.exe to a folder with a plain name first.")
    } else if home.temporary {
        Err("Move Sable out of the temporary folder first.")
    } else if !home.built_in {
        Err("Move Sable to a drive that stays in this PC first.")
    } else {
        Ok(())
    }
}

// ---- What the running Sable asks for ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    Take,
    Again,
    /// Only where a verb of this Sable's starts nothing.
    Mend,
    GiveBack,
    ForNow,
}
/// Let a process of its own do it. Blocks until that has ended.
pub fn carry_out(wish: Wish) -> End {
    let args: &[&str] = match wish {
        Wish::Take => &["--take-folders"],
        Wish::Again => &["--take-folders", "again"],
        Wish::Mend => &["--take-folders", "mend"],
        Wish::GiveBack => &["--give-back"],
        Wish::ForNow => &["--give-back", "for-now"],
    };
    let exe = std::env::current_exe();
    let ran = exe.and_then(|exe| Command::new(exe).args(args).status());
    ran.map_or(End::Failed, |status| End::of(status.code()))
}
/// Whether any Sable has, or had, to do with folders here: by its note, or by
/// verbs that are there without one and start this Sable, or one that is gone.
pub fn is_known() -> bool {
    let kept = [r"Sable\Before", r"Sable\Resting"];
    let left = |exe: &Path| is_me(exe) || !exe.is_file();
    Root::of_this_run()
        .is_some_and(|root| kept.iter().any(|at| root.has(at)) || claim::starts_any(&root, &left))
}
/// Whether something is to be put right at this start. It waits for a process
/// that is just writing, so that what it reads is the end of that.
pub fn needs_again() -> bool {
    let Some(root) = Root::of_this_run() else {
        return false;
    };
    let _turn = Turn::wait(&root);
    match Standing::read(&root) {
        Standing::Held {
            exe,
            broken,
            has,
            lost,
            ..
        } => is_me(&exe) && (broken || lacks(&has, &lost)) || !exe.is_file(),
        Standing::Resting { exe, taken, .. } => is_me(&exe) && !taken || !exe.is_file(),
        // One of the two is there, and not whole.
        Standing::Off => is_known(),
    }
}
/// From when it is made until it is dropped, a verb of this Sable's that starts
/// nothing any more is put right: see `folders::keys`. There is one only while
/// this Sable has folders.
pub struct Listening {
    end: pipe::End,
    over: Arc<OnceLock<Over>>,
}
impl Listening {
    /// `tell` is called where it is given up.
    pub fn new(tell: impl FnOnce() + Send + 'static) -> Option<Self> {
        let mend = || carry_out(Wish::Mend);
        Self::over(Root::of_this_run()?, Pace::REAL, mend, tell)
    }
    fn over(
        root: Root,
        pace: Pace,
        mend: impl Fn() -> End + Send + 'static,
        tell: impl FnOnce() + Send + 'static,
    ) -> Option<Self> {
        let (end, over) = (pipe::End::new().ok()?, Arc::<OnceLock<_>>::default());
        let (ends, is_over) = (end.clone(), over.clone());
        std::thread::Builder::new()
            .name("folders heard".into())
            .stack_size(128 << 10)
            .spawn(move || {
                let dead = || {
                    let _turn = Turn::wait(&root);
                    claim::dead_verbs(&root, &World::real())
                };
                let why = listen(&root, &ends, &pace, dead, || mend() == End::Done);
                if why != Over::Told {
                    let _ = is_over.set(why);
                    tell()
                }
            })
            .ok()?;
        Some(Self { end, over })
    }
    /// Why it was given up, once it was.
    pub fn gave_up(&self) -> Option<Over> {
        self.over.get().copied()
    }
}
impl Drop for Listening {
    fn drop(&mut self) {
        // It may be waiting for a process, and nobody waits for it.
        self.end.end()
    }
}
/// How folders stand, for this Sable to say so.
pub fn standing() -> Standing {
    Root::of_this_run().map_or(Standing::Off, |root| Standing::read(&root))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use platform_win::folders::registry::TEST_ROOT;
    use std::{
        sync::atomic::{AtomicUsize, Ordering::SeqCst},
        time::Duration,
    };
    use windows::{
        core::w,
        Win32::System::Registry::{RegDeleteKeyW, RegDeleteTreeW, HKEY_CURRENT_USER},
    };

    /// Folders that this very test has, in a key of its own.
    pub struct Held {
        name: String,
        /// How often a process has put it right, and has ended.
        mended: Arc<AtomicUsize>,
    }
    impl Default for Held {
        fn default() -> Self {
            let id = windows::core::GUID::new().unwrap().to_u128();
            let held = Self {
                name: format!("{id:032x}"),
                mended: Default::default(),
            };
            let me = std::env::current_exe().unwrap();
            let claim = Claim {
                exe: me.to_str().unwrap(),
                copy: &copy_of(&me),
                classes: CLASSES,
            };
            let pen = held.root().pen().unwrap();
            claim::take(&pen, &claim, &[], &World::real(), &mut |_| Ok(())).unwrap();
            held
        }
    }
    impl Held {
        pub const COMMAND: &str = r"Classes\Directory\shell\open\command";
        fn root(&self) -> Root {
            Root::test(&self.name).unwrap()
        }
        pub fn mended(&self) -> usize {
            self.mended.load(SeqCst)
        }
        pub fn has(&self, at: &str) -> bool {
            self.root().has(at)
        }
        /// As an uninstaller does.
        pub fn loses(&self, at: &str) {
            let at = HSTRING::from(self.root().path(at));
            let gone = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &at) };
            gone.ok().unwrap()
        }
        /// What a running Sable has, but that a process of this test stands in
        /// for `sable.exe`. Where it is not `let_in` Windows refuses it.
        pub fn heard(&self, let_in: bool, tell: impl FnOnce() + Send + 'static) -> Listening {
            let (name, mended) = (self.name.clone(), self.mended.clone());
            let mend = move || {
                let ran = Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", "--ignored", "files::take::tests::mends"])
                    .env(TEST_ROOT, if let_in { &name } else { "no name" })
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
                match ran.unwrap().success() {
                    true => {
                        mended.fetch_add(1, SeqCst);
                        End::Done
                    }
                    false => End::Failed,
                }
            };
            let pace = Pace {
                quiet: Duration::from_millis(100),
                refused: Duration::from_millis(100),
                ..Pace::REAL
            };
            Listening::over(self.root(), pace, mend, tell).unwrap()
        }
    }
    impl Drop for Held {
        fn drop(&mut self) {
            self.loses("");
            unsafe {
                let _ = RegDeleteKeyW(HKEY_CURRENT_USER, w!(r"Software\SableTest"));
            }
        }
    }
    /// The process that `Held::heard` starts.
    #[test]
    #[ignore = "Started by another test"]
    fn mends() {
        assert!(std::env::var_os(TEST_ROOT).is_some());
        assert_eq!(with_pen(|work| work.mend()), End::Done);
    }
    #[test]
    fn a_code_says_how_it_went() {
        let all = [
            End::Done,
            End::Refused,
            End::Failed,
            End::Unheard,
            End::Taken,
        ];
        for end in all {
            assert_eq!(End::of(Some(end as i32)), end);
        }
        // It was ended, or has crashed.
        assert_eq!(End::of(None), End::Failed);
        assert_eq!(End::of(Some(-1073740791)), End::Failed);
    }
    #[test]
    fn only_a_sable_that_stays_may_hold_folders() {
        let home = || Home {
            elevated: false,
            built_in: true,
            temporary: false,
        };
        let is = |exe: &str, home: Home| judge(Path::new(exe), &home);
        let exe = r"C:\Users\x\AppData\Local\Programs\Sable\sable.exe";
        assert_eq!(is(exe, home()), Ok(()));
        assert_eq!(is(r"C:\Tools\日本 語\Sable.EXE", home()), Ok(()));
        for (exe, home) in [
            (r"C:\100%\sable.exe", home()),
            (r"C:\Tools\sable2.exe", home()),
            (r"\\nas\tools\sable.exe", home()),
            (
                exe,
                Home {
                    elevated: true,
                    ..home()
                },
            ),
            // A stick, and a download that was opened where it lies.
            (
                exe,
                Home {
                    built_in: false,
                    ..home()
                },
            ),
            (
                exe,
                Home {
                    temporary: true,
                    ..home()
                },
            ),
        ] {
            assert!(is(exe, home).is_err(), "{exe}");
        }
    }
    /// This test itself is no such program.
    #[test]
    fn a_test_may_not() {
        let me = std::env::current_exe().unwrap();
        assert!(may_hold(&me, false).is_err());
        assert_eq!(with_pen(|_| panic!("it was let in")), End::Refused);
    }
}
