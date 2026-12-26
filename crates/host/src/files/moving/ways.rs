//! Where a person can go on when a step back was refused. It brings back all
//! or nothing, and the files are still somewhere: those that were thrown away
//! in the bin, where each is asked about by itself, and a copy that somebody
//! has changed since in its folder.
use super::*;

pub struct Way {
    pub folder: PathBuf,
    /// What is chosen there. In the bin a file is known by where it was.
    pub files: Vec<OsString>,
}
impl Way {
    pub fn name(&self) -> &'static str {
        match self.is_bin() {
            true => said_as::IN_BIN,
            false => said_as::WHERE,
        }
    }
    fn is_bin(&self) -> bool {
        Place::of(&self.folder) == Some(Place::Bin)
    }
}
/// The way on from a step that was refused, where there is one.
pub fn on(moving: &Moving, job: &Job) -> Option<Way> {
    let State::Over(Over::Refused(why)) = &job.state else {
        return None;
    };
    let of = job.about.of?;
    let did = moving.did.iter().find(|d| d.0 == of).map(|d| &d.1);
    let undo = job.kind == Some(Kind::Undo);
    let named = |w: &&(PathBuf, Trouble)| !w.0.as_os_str().is_empty();
    let mut named = why.iter().filter(named);
    if undo && moving.jobs.board.did(of) == Some(Kind::Recycle) {
        let gone = |path: &Path| {
            let key = jobs::key(path);
            let mut why = why.iter().filter(|w| w.1 == Trouble::NotInBin);
            why.any(|w| jobs::key(&w.0) == key)
        };
        // A job of an earlier window is only known by its first file.
        let mut all: Vec<PathBuf> = did.map_or_else(
            || {
                let first = std::iter::once(&job.about.first);
                first.chain(named.map(|w| &w.0)).cloned().collect()
            },
            |d| d.was.clone(),
        );
        all.retain(|path| !path.as_os_str().is_empty() && !gone(path));
        let mut seen = HashSet::new();
        all.retain(|path| seen.insert(jobs::key(path)));
        return (!all.is_empty()).then(|| Way {
            folder: Place::Bin.path(),
            files: all.into_iter().map(PathBuf::into_os_string).collect(),
        });
    }
    // A file is named by where it is now. What has its old name by now is
    // where it was.
    let stands = |(path, why): &(PathBuf, Trouble)| match (why, did) {
        (Trouble::Taken, Some(d)) if undo && !d.stays => {
            let key = jobs::key(path);
            let at = d.came.iter().position(|c| jobs::key(c) == key);
            at.and_then(|i| d.was.get(i)).unwrap_or(path).clone()
        }
        _ => path.clone(),
    };
    let there = |w: &&(PathBuf, Trouble)| {
        matches!(
            w.1,
            Trouble::Changed | Trouble::Taken | Trouble::Busy(_) | Trouble::Denied
        )
    };
    let all: Vec<PathBuf> = named.by_ref().filter(there).map(stands).collect();
    let folder = all.first()?.parent()?;
    let same = all.iter().filter(|p| p.parent() == Some(folder));
    Some(Way {
        folder: folder.into(),
        files: same.filter_map(|p| p.file_name()).map(Into::into).collect(),
    })
}
impl Manager {
    /// Go there. What was to be read about it was read.
    pub(super) fn go_on(&mut self, hwnd: HWND, number: u128) {
        let Some(moving) = &self.moving else { return };
        let way = moving.jobs.board.job(number).and_then(|j| on(moving, j));
        let (Some(way), Some(i)) = (way, self.at(hwnd)) else {
            return;
        };
        self.put_away(number);
        let w = &mut self.windows[i];
        w.files.now = now();
        w.files.show(&way.folder, way.files);
        w.dirty = true;
        self.serve(hwnd)
    }
}
