//! A folder has another name or another place, and whoever stands in it goes
//! along: in the folder itself or below it, in every pane and tab, and also
//! where one was before and can go back to.
use crate::{names, Files, Pane, Want};
use std::path::{Path, PathBuf};

/// The rest of a path below a folder, in whatever letters both are written.
/// Empty where it is the folder itself.
pub(crate) fn below<'a>(path: &'a Path, folder: &Path) -> Option<&'a Path> {
    let mut parts = path.components();
    for part in folder.components() {
        let own = parts.next()?.as_os_str().to_string_lossy();
        if !names::same(&own, &part.as_os_str().to_string_lossy()) {
            return None;
        }
    }
    Some(parts.as_path())
}
/// Where a path leads now. Of two folders that went it is the nearer one, and
/// only that: they may have changed names with each other.
pub fn led(path: &Path, ways: &[(PathBuf, PathBuf)]) -> Option<PathBuf> {
    let found = ways
        .iter()
        .filter_map(|(from, to)| Some((to, below(path, from)?)));
    let (to, rest) = found.min_by_key(|(_, rest)| rest.components().count())?;
    // To join nothing would leave a `\` at the end.
    Some(match rest.as_os_str().is_empty() {
        true => to.clone(),
        false => to.join(rest),
    })
}
impl Pane {
    /// Every folder it is in, on its way to, or can go back to.
    fn stands_in(&self) -> impl Iterator<Item = &Path> {
        let visits = self.back.iter().chain(&self.forward).chain(self.rested());
        let going = self.going.as_ref().map(|g| &*g.path);
        let here = std::iter::once(&*self.path).chain(going);
        here.chain(visits.map(|v| &*v.path))
    }
    /// `seen` says that it is in sight, and reads its folder by the new name at
    /// once. What it shows and what is chosen there stay.
    fn go_along(&mut self, ways: &[(PathBuf, PathBuf)], seen: bool, now: f64) -> Vec<Want> {
        let goes = |path: &mut PathBuf| {
            let to = led(path, ways);
            let goes = to.is_some();
            to.into_iter().for_each(|to| *path = to);
            goes
        };
        for visit in self.visits_mut() {
            goes(&mut visit.path);
        }
        let moved = goes(&mut self.path);
        if let Some(f) = self.folder.as_mut().filter(|_| moved) {
            f.path = self.path.clone();
            // It may be on another drive, and is another folder there. That
            // comes with its files.
            f.at = None
        }
        if moved && self.is_below() {
            return self.search_goes_along(now);
        }
        let on_the_way = self.going.as_ref().and_then(|g| led(&g.path, ways));
        if let Some(path) = on_the_way {
            return self.go_on_to(path, now);
        }
        let shows = self.folder.is_some() || self.trouble.is_some();
        match moved && seen && shows {
            true => self.again(now),
            false => vec![],
        }
    }
}
impl Files {
    /// Every folder that somebody stands in here, or can go back to.
    pub fn stands_in(&self) -> impl Iterator<Item = &Path> {
        let tabs = self.tabs.iter().chain(&self.shut);
        tabs.flat_map(|t| &t.panes).flat_map(Pane::stands_in)
    }
    /// These folders are somewhere else now: from where, and to where. True
    /// where that is to be seen.
    pub fn go_along(&mut self, ways: &[(PathBuf, PathBuf)]) -> bool {
        let (here, now) = (self.tab, self.now);
        let mut wants = vec![];
        let mut any = false;
        let tabs = self.tabs.iter_mut().enumerate();
        let tabs = tabs.map(|(i, t)| (i == here, t));
        for (seen, tab) in tabs.chain(self.shut.iter_mut().map(|t| (false, t))) {
            for pane in &mut tab.panes {
                let was = pane.path.clone();
                wants.extend(pane.go_along(ways, seen, now));
                any |= was != pane.path
            }
        }
        any |= !wants.is_empty();
        self.wants.extend(wants);
        any
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_leads_to_where_its_folder_went() {
        let ways = |all: &[(&str, &str)]| -> Vec<(PathBuf, PathBuf)> {
            all.iter().map(|w| (w.0.into(), w.1.into())).collect()
        };
        let to = |path: &str, all: &[(&str, &str)]| {
            let path = led(Path::new(path), &ways(all));
            path.map(|p| p.to_string_lossy().into_owned())
        };
        let one = [(r"C:\a\Trip", r"D:\b\Voyage")];
        assert_eq!(to(r"C:\a\trip", &one).as_deref(), Some(r"D:\b\Voyage"));
        assert_eq!(
            to(r"c:\A\Trip\sea\far", &one).as_deref(),
            Some(r"D:\b\Voyage\sea\far")
        );
        for other in [r"C:\a", r"C:\a\Trip 2", r"C:\a\Tri", "", "C:\\"] {
            assert_eq!(to(other, &one), None, "{other}")
        }
        // Two that have changed names, and one inside the other.
        let two = [(r"C:\a", r"C:\b"), (r"C:\b", r"C:\a")];
        assert_eq!(to(r"C:\a\x", &two).as_deref(), Some(r"C:\b\x"));
        assert_eq!(to(r"C:\b", &two).as_deref(), Some(r"C:\a"));
        let inner = [(r"C:\a", r"C:\n"), (r"C:\a\in", r"C:\out")];
        assert_eq!(to(r"C:\a\in\x", &inner).as_deref(), Some(r"C:\out\x"));
        // Another drive, and a folder of a server.
        let far = [(r"\\nas\films\new", r"\\nas\films\seen")];
        assert_eq!(
            to(r"\\NAS\films\new\one", &far).as_deref(),
            Some(r"\\nas\films\seen\one")
        )
    }
}
