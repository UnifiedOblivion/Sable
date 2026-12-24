//! The icons Windows has for folders, drives and places, for those who want
//! them in the place of ours. One that is not there yet leaves its place
//! empty and is asked for after the picture. Where Windows has none, ours is
//! drawn.
use super::marks;
use crate::{Files, Folder};
use platform_win::listing::{ANY_FOLDER, OWN_LOOK};
use render::Canvas;
use std::path::Path;

impl Files {
    /// The icon of a folder, a drive or a place by its path. False where ours
    /// is to be drawn.
    pub(super) fn draw_own(
        &self,
        c: &Canvas,
        path: &Path,
        at: (f32, f32),
        size: f32,
        alpha: f32,
    ) -> bool {
        self.choices().windows_icons
            && self.draw_by_key(c, &path.to_string_lossy(), at, size, alpha)
    }
    /// The same for a folder in a list. Most look alike, and are asked for
    /// only once.
    pub(super) fn draw_own_folder(
        &self,
        c: &Canvas,
        (f, entry): (&Folder, u32),
        at: (f32, f32),
        size: f32,
        alpha: f32,
    ) -> bool {
        if f.list.is(entry as usize, OWN_LOOK) {
            return self.draw_own(c, &f.lies_at(entry), at, size, alpha);
        }
        self.draw_any_folder(c, at, size, alpha)
    }
    /// A folder of which nothing is said but that it is one.
    pub(super) fn draw_any_folder(
        &self,
        c: &Canvas,
        at: (f32, f32),
        size: f32,
        alpha: f32,
    ) -> bool {
        self.choices().windows_icons && self.draw_by_key(c, ANY_FOLDER, at, size, alpha)
    }
    fn draw_by_key(&self, c: &Canvas, key: &str, at: (f32, f32), size: f32, alpha: f32) -> bool {
        let shared = self.shared.borrow();
        let px = (size * self.scale).round() as u32;
        let Some(kind) = shared.kinds.of(key, px) else {
            let mut wished = self.wished.borrow_mut();
            if !wished.iter().any(|w| (&*w.0, w.1) == (key, px)) {
                wished.push((key.into(), px))
            }
            return true;
        };
        let Some(icon) = &kind.icon else {
            return false;
        };
        marks::icon(c, icon, at, size, alpha);
        true
    }
}
