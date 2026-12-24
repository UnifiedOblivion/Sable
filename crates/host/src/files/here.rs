//! What the running Sable does while it is the program folders open with.
//!
//! Every folder comes through here: the ones Windows starts `--open` for, the
//! ones that the watch takes from File Explorer, and "Show in folder" from
//! Sable's own menus. None of it touches the thread that draws the Dock.
use super::{
    ask::Ask,
    serve::{name, Serving, Show, LIMIT},
    show,
};
use platform_win::{
    folders::{claim::Standing, registry::Root, show_here, Waiting},
    pipe::elevated,
};
use std::{ffi::OsString, path::Path, sync::Arc, time::Instant};

/// Whether folders open with this very program, as far as Sable's own note in
/// the registry says.
pub fn held_here() -> bool {
    let standing = Root::of_this_run().map(|root| Standing::read(&root));
    let Some(Standing::Held { exe, .. }) = standing else {
        return false;
    };
    let me = std::env::current_exe().unwrap_or_default();
    exe.as_os_str().eq_ignore_ascii_case(me)
}
/// From when it is made until it is dropped, folders can be opened here.
pub struct Here {
    serving: Option<Serving>,
    waiting: Arc<Waiting>,
}
impl Here {
    pub fn new() -> Option<Self> {
        // Its windows would take no drop from any other program, and what is
        // started from them would run as an administrator.
        if elevated() {
            return None;
        }
        Self::over(name()?, Arc::new(show::show))
    }
    fn over(name: String, show: Show) -> Option<Self> {
        let waiting = Arc::<Waiting>::default();
        let serving = Serving::start(name, selecting(show.clone(), waiting.clone()))?;
        show_here(Some(Arc::new(move |folder, names| {
            show(&meant(folder, names), Instant::now() + LIMIT)
        })));
        Some(Self {
            serving: Some(serving),
            waiting,
        })
    }
}
impl Drop for Here {
    fn drop(&mut self) {
        show_here(None);
        self.serving = None;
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
    Arc::new(move |ask, by| {
        let window = show(ask, by)?;
        if let Ask::Folder(folder) = ask {
            let (show, place) = (show.clone(), folder.clone());
            waiting.look(folder, window, move |names| {
                let ask = Ask::Select {
                    folder: place,
                    names,
                };
                show(&ask, Instant::now() + LIMIT);
            })
        }
        Some(window)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::serve::{ask_running, Told};
    use std::{sync::Mutex, time::Duration};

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
        let soon = || Instant::now() + LIMIT;
        let ask = Ask::Folder(folder.clone());
        while ask_running(&name, &ask, soon()) == Told::Nobody {
            std::thread::sleep(Duration::from_millis(1))
        }
        // Sable's own "Show in folder", which starts nothing.
        let file = folder.join("a.txt");
        let own = meant(Some(&folder), &["a.txt".into()]);
        assert!(matches!(&own, Ask::Select { folder: f, names } if f.join(&names[0]) == file));
        assert_eq!(meant(None, &[]), Ask::Home);
        assert_eq!(meant(Some(&folder), &[]), ask);
        drop(here);
        assert_eq!(ask_running(&name, &ask, soon()), Told::Nobody);
        assert_eq!(*seen.lock().unwrap(), [ask]);
    }
}
