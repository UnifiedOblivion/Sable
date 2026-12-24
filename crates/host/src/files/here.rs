//! What the running Sable does while it is the program folders open with.
//!
//! Every folder comes through here: the ones Windows starts `--open` for, the
//! ones that the watch takes from File Explorer, and "Show in folder" from
//! Sable's own menus. None of it touches the thread that draws the Dock.
use super::{
    ask::Ask,
    choices,
    ready::Ready,
    serve::{name, Errand, Serving, Show, LIMIT},
    show, take,
};
use platform_win::{
    folders::{as_windows_does, claim::Standing, registry::Root, show_here, Waiting},
    pipe::elevated,
};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    time::Duration,
};

/// Whether folders open with this very program, as far as Sable's own note in
/// the registry says.
pub fn held_here() -> bool {
    let Standing::Held { exe, .. } = take::standing() else {
        return false;
    };
    let me = std::env::current_exe().unwrap_or_default();
    exe.as_os_str().eq_ignore_ascii_case(me)
}
/// From when it is made until it is dropped, folders can be opened here.
pub struct Here {
    serving: Option<Serving>,
    waiting: Arc<Waiting>,
    probe: Probe,
    /// The process of the windows waits, so that a folder is there at once.
    ready: Option<Ready>,
}
impl Here {
    pub fn new() -> Option<Self> {
        // Its windows would take no drop from any other program, and what is
        // started from them would run as an administrator.
        if elevated() {
            return None;
        }
        let mut here = Self::over(name()?, Arc::new(show::show))?;
        let data = platform_win::storage::data_dir();
        here.keep_ready(data.is_none_or(|data| choices::read(&data).0.ready));
        Some(here)
    }
    /// Whether the process of the windows waits for the next folder while
    /// none is open.
    pub fn keep_ready(&mut self, on: bool) {
        if !on {
            self.ready = None
        } else if self.ready.is_none() {
            self.ready = Ready::new()
        }
    }
    fn over(name: String, show: Show) -> Option<Self> {
        let (waiting, probe) = (Arc::<Waiting>::default(), Probe::default());
        let shows = selecting(show.clone(), waiting.clone());
        let expected = probe.clone();
        let serving = Serving::start(
            name,
            Arc::new(move |ask, errand| expected.came(ask).or_else(|| shows(ask, errand))),
        )?;
        show_here(Some(Arc::new(move |folder, names| {
            show(&meant(folder, names), Errand::within(LIMIT))
        })));
        Some(Self {
            serving: Some(serving),
            waiting,
            probe,
            ready: None,
        })
    }
    pub fn probe(&self) -> Probe {
        self.probe.clone()
    }
}
impl Drop for Here {
    fn drop(&mut self) {
        show_here(None);
        self.serving = None;
        self.ready = None;
        self.waiting.end()
    }
}
fn meant(folder: Option<&Path>, names: &[OsString]) -> Ask {
    match folder {
        None => Ask::Home,
        Some(folder) if names.is_empty() => Ask::Folder(folder.into()),
        Some(folder) => Ask::Select {
            folder: folder.into(),
            names: names.to_vec(),
        },
    }
}
/// "Show in folder" in another program: Windows starts `--open` with the
/// folder alone, and the program waits for a window that takes its selection.
fn selecting(show: Show, waiting: Arc<Waiting>) -> Show {
    Arc::new(move |ask, errand| {
        let window = show(ask, errand)?;
        if let Ask::Folder(folder) = ask {
            let (show, place) = (show.clone(), folder.clone());
            waiting.look(folder, window, move |names| {
                let ask = Ask::Select {
                    folder: place,
                    names,
                };
                show(&ask, Errand::within(LIMIT));
            })
        }
        Some(window)
    })
}

/// One folder that goes the whole way from Windows to here, to see that it
/// arrives. No window opens for it.
#[derive(Clone, Default)]
pub struct Probe(Arc<Mutex<Option<Expected>>>);
/// Which folder it is, and whom to tell.
type Expected = (PathBuf, mpsc::Sender<()>);
/// A program is started for it, and the disk may be busy.
const ARRIVES: Duration = Duration::from_secs(8);
impl Probe {
    /// Blocks until it is here, or has not come.
    pub fn arrives(&self) -> bool {
        // Windows asks the real classes, and nobody else's.
        let real = Root::of_this_run().is_some_and(|root| root.is_real());
        !real || self.arrives_by(&std::env::temp_dir(), as_windows_does)
    }
    fn arrives_by(&self, at: &Path, open: impl FnOnce(&Path) -> bool) -> bool {
        let Ok(id) = platform_win::agents::unique() else {
            return false;
        };
        let folder = at.join(format!("Sable {id}"));
        if std::fs::create_dir(&folder).is_err() {
            return false;
        }
        let (tell, told) = mpsc::channel();
        *self.expected() = Some((folder.clone(), tell));
        let came = open(&folder) && told.recv_timeout(ARRIVES).is_ok();
        *self.expected() = None;
        let _ = std::fs::remove_dir(folder);
        came
    }
    fn expected(&self) -> std::sync::MutexGuard<'_, Option<Expected>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn came(&self, ask: &Ask) -> Option<isize> {
        let Ask::Folder(folder) = ask else {
            return None;
        };
        // Windows may write the way there differently, in long names or in
        // other letters. The name of the folder itself is like no other.
        let name = |path: &Path| path.file_name().map(|n| n.to_ascii_uppercase());
        let (_, tell) = self
            .expected()
            .take_if(|known| name(&known.0) == name(folder))?;
        tell.send(()).ok()?;
        // Shown, as far as whoever asks has to know.
        Some(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::serve::{ask_running, Told};

    #[test]
    fn folders_are_shown_here_until_it_ends() {
        let id = platform_win::agents::unique().unwrap();
        // A folder that is not there, so that Windows has no entry for it and
        // no list of anybody's is touched.
        let folder = std::env::temp_dir().join(id);
        let name = platform_win::pipe::name("test", &folder);
        let seen = Arc::new(Mutex::new(vec![]));
        let to = seen.clone();
        let show: Show = Arc::new(move |ask, _| {
            to.lock().unwrap().push(ask.clone());
            Some(7)
        });
        let here = Here::over(name.clone(), show).unwrap();
        let asks = |ask: &Ask| {
            let errand = Errand::within(LIMIT);
            ask_running(&name, ask, errand, errand.by)
        };
        let ask = Ask::Folder(folder.clone());
        while asks(&ask) == Told::Nobody {
            std::thread::sleep(Duration::from_millis(1))
        }
        // The one that is only to be seen arriving is not shown.
        let probe = here.probe();
        let temp = std::env::temp_dir();
        let came = probe.arrives_by(&temp, |probed| {
            assert!(probed.is_dir());
            matches!(asks(&Ask::Folder(probed.into())), Told::Shown(_))
        });
        assert!(came);
        // Windows starts somebody else, or nobody.
        assert!(!probe.arrives_by(&temp, |_| false));
        // Sable's own "Show in folder", which starts nothing.
        let own = meant(Some(&folder), &["a.txt".into()]);
        let file = folder.join("a.txt");
        assert!(matches!(&own, Ask::Select { folder: f, names } if f.join(&names[0]) == file));
        assert_eq!(meant(None, &[]), Ask::Home);
        assert_eq!(meant(Some(&folder), &[]), ask);
        drop(here);
        assert_eq!(asks(&ask), Told::Nobody);
        assert_eq!(*seen.lock().unwrap(), [ask]);
    }
    /// `%TEMP%` can be written in a short way or in other letters. Windows
    /// gives its folders on as they are on the disk.
    #[test]
    fn the_folder_is_known_however_windows_writes_it() {
        let temp = std::env::temp_dir();
        let probe = Probe::default();
        // `C:\Users\RUNNER~1\AppData\Local\Temp`, which Windows writes out.
        let long = |probed: &Path| {
            let long = Path::new(r"C:\Users\runneradmin\AppData\Local\Temp");
            let arrives = long.join(probed.file_name().unwrap());
            probe.came(&Ask::Folder(arrives)).is_some()
        };
        assert!(probe.arrives_by(&temp, long));
        // In capitals, and what the shell of this PC makes of that.
        let capitals = PathBuf::from(temp.to_string_lossy().to_uppercase());
        let shells = |probed: &Path| {
            let arrives = std::fs::canonicalize(probed).unwrap();
            assert_ne!(arrives, probed);
            probe.came(&Ask::Folder(arrives)).is_some()
        };
        assert!(probe.arrives_by(&capitals, shells));
        // Any other folder is none of its business.
        let other = |probed: &Path| probe.came(&Ask::Folder(probed.join("x"))).is_some();
        assert!(!probe.arrives_by(&temp, other));
    }
}
