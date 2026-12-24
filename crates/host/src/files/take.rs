//! Who opens folders on this PC: the processes that may change it, and what
//! the running Sable asks of them.
//!
//! `--take-folders` makes it Sable, `--take-folders again` puts right what a
//! cut, a cleaner or a move has left, `--give-back` returns folders to whoever
//! had them, and `--give-back for-now` does so until this Sable starts again.
//! Each does its one thing and ends, and says with its exit code how it went.
//! No other process of Sable's can write there: see `folders::registry`.
use platform_win::{
    folders::{
        ask_windows,
        claim::{self, Claim, Class, Standing, Stay, World},
        is_built_in,
        registry::{Fault, Pen, Root},
    },
    pipe::elevated,
    Process,
};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{WAIT_ABANDONED, WAIT_OBJECT_0},
        System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject},
        UI::Shell::ASSOCSTR,
    },
};

/// What Sable takes. This PC and the Recycle Bin are ready in `claim`, and
/// join these on the day that Files can show them: until then a click on
/// either would only come back to File Explorer by a longer way.
pub const CLASSES: &[Class] = &[Class::Folder, Class::Drive, Class::WinE];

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
    let again = std::env::args().nth(2).as_deref() == Some("again");
    let end = with_pen(|work| if again { work.again() } else { work.take() });
    end as i32
}
pub fn give_back() -> i32 {
    let end = match std::env::args().nth(2).as_deref() {
        Some("for-now") => for_now(),
        _ => with_pen(|work| work.give_back()),
    };
    end as i32
}
/// Give folders back until this Sable starts again.
pub fn for_now() -> End {
    with_pen(|work| work.rest())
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

struct Work<'a> {
    pen: &'a Pen,
    exe: &'a Path,
    may: Result<Stay, &'static str>,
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
        exe.as_os_str().eq_ignore_ascii_case(self.exe)
    }
    fn write_way_back(&self, text: &str) -> Result<(), Fault> {
        let written = self.file.as_ref().map(|file| write_whole(file, text));
        match written {
            Some(Ok(())) => Ok(()),
            // Nothing is taken without it.
            _ => Err(Fault::Refused),
        }
    }
    fn claims(&self, how: impl FnOnce(&Claim) -> Result<bool, Fault>) -> Result<End, Fault> {
        let Ok(stay) = self.may else {
            return Ok(End::Refused);
        };
        let taken = how(&Claim {
            exe: self.name(),
            stay,
            classes: CLASSES,
        })?;
        if !taken {
            return Ok(End::Taken);
        }
        if claim::check(CLASSES, self.name(), self.ask).is_err() {
            self.give_back()?;
            return Ok(End::Unheard);
        }
        Ok(End::Done)
    }
    fn take(&self) -> Result<End, Fault> {
        self.claims(|claim| {
            claim::take(self.pen, claim, &World::real(), &mut |text| {
                self.write_way_back(text)
            })
            .map(|()| true)
        })
    }
    /// At a start. What another Sable holds, and is there to hold, is its own.
    fn again(&self) -> Result<End, Fault> {
        match Standing::read(self.pen) {
            Standing::Held { exe, lost, .. } if self.is_me(&exe) => {
                claim::mend(self.pen, &World::real())?;
                Ok(if lost.is_empty() {
                    End::Done
                } else {
                    End::Taken
                })
            }
            Standing::Held { exe, lost, .. } if !exe.is_file() => {
                // That Sable has moved, or is gone. This one goes on in its
                // place, or folders are asked of nobody.
                let end = if lost.is_empty() {
                    self.take()?
                } else {
                    End::Taken
                };
                if end != End::Done {
                    claim::give_back(self.pen, &World::real())?
                }
                Ok(end)
            }
            Standing::Resting { exe, .. } if self.is_me(&exe) || !exe.is_file() => {
                self.claims(|claim| {
                    claim::resume(self.pen, claim, &World::real(), &mut |text| {
                        self.write_way_back(text)
                    })
                })
            }
            Standing::Off => {
                // A copy that was cut before anything had changed.
                claim::mend(self.pen, &World::real())?;
                Ok(End::Done)
            }
            _ => Ok(End::Done),
        }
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
        // Where somebody has removed what Sable kept, its verbs are there
        // still.
        claim::strip(self.pen, self.name())?;
        if claim::still_starts(self.name(), self.ask).is_some() {
            return Ok(End::Failed);
        }
        if let Some(file) = &self.file {
            let _ = fs::remove_file(file);
        }
        Ok(End::Done)
    }
    fn rest(&self) -> Result<End, Fault> {
        if self.is_anothers() {
            return Ok(End::Done);
        }
        // Resting already, or nothing is held: there is nothing to do.
        if matches!(Standing::read(self.pen), Standing::Held { .. }) {
            claim::rest(self.pen, &World::real())?
        }
        Ok(match claim::still_starts(self.name(), self.ask) {
            Some(_) => End::Failed,
            None => End::Done,
        })
    }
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

/// Whether folders may ask for this program from now on, and for how long. A
/// program that is gone the next morning leaves a PC on which no folder opens.
pub fn may_hold(exe: &Path, tried: bool) -> Result<Stay, &'static str> {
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
            installed: crate::installed::is_installed(),
        },
    )
}
struct Home {
    elevated: bool,
    built_in: bool,
    temporary: bool,
    installed: bool,
}
fn judge(exe: &Path, home: &Home) -> Result<Stay, &'static str> {
    // Windows puts the folder where a `%` is.
    let plain = |exe: &str| !exe.contains('%') && !exe.starts_with(r"\\");
    let named = exe
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("sable.exe"));
    if home.elevated {
        Err("Start Sable without administrator rights first.")
    } else if !named || !exe.to_str().is_some_and(plain) {
        Err("Put sable.exe in a folder with a plain name first.")
    } else if home.temporary {
        Err("Move Sable out of the temporary folder first.")
    } else if !home.built_in {
        Err("Move Sable to a drive that stays in this PC first.")
    } else if home.installed {
        Ok(Stay::Installed)
    } else {
        Ok(Stay::WhileRunning)
    }
}

// ---- What the running Sable asks for ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    Take,
    Again,
    GiveBack,
    ForNow,
}
/// Let a process of its own do it. Blocks until that has ended.
pub fn carry_out(wish: Wish) -> End {
    let args: &[&str] = match wish {
        Wish::Take => &["--take-folders"],
        Wish::Again => &["--take-folders", "again"],
        Wish::GiveBack => &["--give-back"],
        Wish::ForNow => &["--give-back", "for-now"],
    };
    let exe = std::env::current_exe();
    let ran = exe.and_then(|exe| Command::new(exe).args(args).status());
    ran.map_or(End::Failed, |status| End::of(status.code()))
}
/// Whether any Sable has, or had, to do with folders here.
pub fn is_known() -> bool {
    let kept = [r"Sable\Before", r"Sable\Resting"];
    Root::of_this_run().is_some_and(|root| kept.iter().any(|at| root.has(at)))
}
/// Whether something is to be put right at this start. It waits for a process
/// that is just writing, so that what it reads is the end of that.
pub fn needs_again() -> bool {
    let Some(root) = Root::of_this_run() else {
        return false;
    };
    let _turn = Turn::wait(&root);
    let me = std::env::current_exe().unwrap_or_default();
    let is_me = |exe: &Path| exe.as_os_str().eq_ignore_ascii_case(&me);
    match Standing::read(&root) {
        Standing::Held { exe, broken, .. } => broken && is_me(&exe) || !exe.is_file(),
        Standing::Resting { exe, taken, .. } => !taken && (is_me(&exe) || !exe.is_file()),
        // One of the two is there, and not whole.
        Standing::Off => is_known(),
    }
}
/// How folders stand, for this Sable to say so.
pub fn standing() -> Standing {
    Root::of_this_run().map_or(Standing::Off, |root| Standing::read(&root))
}

#[cfg(test)]
mod tests {
    use super::*;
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
            installed: true,
        };
        let is = |exe: &str, home: Home| judge(Path::new(exe), &home);
        let exe = r"C:\Users\x\AppData\Local\Programs\Sable\sable.exe";
        assert_eq!(is(exe, home()), Ok(Stay::Installed));
        let portable = Home {
            installed: false,
            ..home()
        };
        assert_eq!(
            is(r"C:\Tools\日本 語\Sable.EXE", portable),
            Ok(Stay::WhileRunning)
        );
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
