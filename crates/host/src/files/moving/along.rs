//! A folder that goes elsewhere takes along whoever stands in it: every pane,
//! tab and window, in the folder itself or below it.
use super::*;

/// Where folders were, and where they are now.
pub type Ways = Vec<(PathBuf, PathBuf)>;

/// Those that are really gone from the one place and are at the other. One of
/// which something was left is in both, and whoever stands in it stays. Waits
/// for the drives.
fn gone(mut ways: Ways) -> Ways {
    let is = |path: &Path| std::fs::symlink_metadata(path).is_ok();
    ways.retain(|(from, to)| {
        // The same name in other letters is found by both.
        let same = jobs::key(from) == jobs::key(to);
        (same || !is(from)) && is(to)
    });
    ways
}
impl Manager {
    /// A job has brought these files from one place to another, or a step back
    /// has. See whether anybody stands in one of them.
    pub(super) fn take_along(&mut self, did: &Did, back: bool) {
        let (from, to) = match back {
            true => (&did.came, &did.was),
            false => (&did.was, &did.came),
        };
        // A copy leaves them where they are, and what was thrown away came
        // nowhere.
        if did.stays || from.len() != to.len() {
            return;
        }
        let mut stands: HashSet<Vec<u16>> = HashSet::new();
        for path in self.windows.iter().flat_map(|w| w.files.stands_in()) {
            for above in path.ancestors() {
                // All that is above this one is in there as well.
                if !stands.insert(jobs::key(above)) {
                    break;
                }
            }
        }
        let ways = from.iter().zip(to);
        let ways = ways.filter(|way| stands.contains(&jobs::key(way.0)));
        let ways: Ways = ways.map(|(from, to)| (from.clone(), to.clone())).collect();
        if ways.is_empty() {
            return;
        }
        // Each by itself: of a folder that stays in part another part went.
        let all = self.windows.iter().flat_map(|w| w.files.stands_in());
        let all: HashSet<&Path> = all.collect();
        let led = |at: &Path| Some((at.to_owned(), ::files::led(at, &ways)?));
        let ways: Ways = all.into_iter().filter_map(led).collect();
        let post = self.post.clone();
        work::away("along", move || post.send(News::Along(gone(ways))))
    }
    /// The Notch takes steps back too, and says only that one was taken.
    pub(super) fn turned_elsewhere(&mut self) {
        let Some(moving) = &mut self.moving else {
            return;
        };
        let board = &moving.jobs.board;
        let mut turned = vec![];
        for (id, did) in &mut moving.did {
            let undone = board.stands_undone(*id);
            if let Some(undone) = undone.filter(|u| *u != did.undone) {
                did.undone = undone;
                turned.push(did.clone())
            }
        }
        for did in turned {
            self.tell_found(&did, did.undone, None);
            self.take_along(&did, did.undone)
        }
    }
    /// These folders have another place.
    pub fn go_along(&mut self, ways: &Ways) {
        if ways.is_empty() {
            return;
        }
        for w in &mut self.windows {
            w.files.now = now();
            w.dirty |= w.files.go_along(ways)
        }
        self.serve_all()
    }
}
