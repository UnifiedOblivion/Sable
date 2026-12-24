//! The card over a folder, in a shell whose windows stand on a desktop nobody
//! sees. Its folders are the tests' own, and nothing is opened from it.
use super::*;
use crate::{
    access::{Place, What},
    files_window::stage::{on_stage, Scratch},
    window_preview::{Phase, Spot as On},
};
use glance::Spot;
use platform_win::pictures::{sample, Form};
use std::{
    collections::HashSet,
    path::Path,
    sync::{Condvar, Mutex},
};
mod found;
mod review;

/// Folders whose drive does not answer until it is let go.
static SILENT: (Mutex<Option<HashSet<PathBuf>>>, Condvar) = (Mutex::new(None), Condvar::new());
fn silent() -> std::sync::MutexGuard<'static, Option<HashSet<PathBuf>>> {
    SILENT.0.lock().unwrap_or_else(|e| e.into_inner())
}
/// Whoever reads one of them waits here.
pub fn waits_for(path: &Path) {
    let is_silent = |all: &mut Option<HashSet<PathBuf>>| {
        let all = all.as_ref();
        all.is_some_and(|all| all.contains(path))
    };
    drop(SILENT.1.wait_while(silent(), is_silent))
}
fn silence(path: &Path, on: bool) {
    let mut all = silent();
    let all = all.get_or_insert_default();
    if on {
        all.insert(path.into());
    } else {
        all.remove(path);
    }
    SILENT.1.notify_all()
}

/// A shell with folders in its Dock, away from every display.
pub struct Room {
    pub app: App,
    pub dirs: Vec<Scratch>,
    last: f64,
}
impl Room {
    pub fn new(folders: &[&str]) -> Self {
        Self::at(folders, 1.)
    }
    /// The same on a display of another scale.
    pub fn at(folders: &[&str], scale: f32) -> Self {
        let mut app = App::create(false).unwrap();
        let far = -30000;
        let screen = RECT {
            left: far,
            top: far,
            right: far + (1920. * scale) as i32,
            bottom: far + (1080. * scale) as i32,
        };
        app.displays = Some(vec![screens::Display {
            key: Default::default(),
            name: "Nowhere".into(),
            screen,
            work: screen,
            scale,
            primary: true,
        }]);
        app.handover.pretends = true;
        app.reduce = true;
        app.layout().unwrap();
        let dirs: Vec<_> = folders.iter().map(|name| Scratch::new(name)).collect();
        for (name, dir) in folders.iter().zip(&dirs) {
            app.bar.inventory.apps.push(discovery::Application {
                id: (*name).into(),
                name: (*name).into(),
                target: dir.0.to_string_lossy().into(),
                source: "Folder",
                args: String::new(),
                cwd: String::new(),
                icon: String::new(),
                package_modified: 0,
                icon_location: None,
                executable: String::new(),
                aumid: String::new(),
                windows: vec![],
            })
        }
        let tile = |name: &&str| dock::Tile {
            id: (*name).into(),
            name: (*name).into(),
            kind: ItemKind::Folder,
            ..Default::default()
        };
        app.dock_mut().set_apps(folders.iter().map(tile).collect());
        app.dock_mut().update(1., true);
        Self {
            app,
            dirs,
            last: now(),
        }
    }
    /// The tile of a folder, as the previews count it.
    pub fn tile(&self, folder: usize) -> usize {
        let s = self.app.dock_at;
        cockpit::tile_key(s, folder + self.app.dock().suite_count())
    }
    /// One pass of the loop, as far as it is about this.
    fn pass(&mut self) {
        let t = now();
        let dt = (t - self.last) as f32;
        self.last = t;
        if self.app.access.keys.is_some() {
            return self.app.preview_tick(t, dt).unwrap();
        }
        // The pointer is on another desktop, so what it would do is said by
        // the test.
        self.app.look_pass(t).unwrap();
        if self.app.previews.open() {
            let app = &mut self.app;
            let paint = app
                .previews
                .paint(&app.renderer, app.palettes[MENU], t, dt, true);
            paint.unwrap();
            app.look_asks()
        }
    }
    pub fn until(&mut self, what: &str, mut is: impl FnMut(&mut Self) -> bool) {
        let from = Instant::now();
        loop {
            self.pass();
            if is(self) {
                return;
            }
            assert!(from.elapsed() < Duration::from_secs(20), "not {what}");
            std::thread::sleep(Duration::from_millis(3))
        }
    }
    fn some(&mut self, ms: u64) {
        let from = Instant::now();
        self.until("over", |_| from.elapsed() > Duration::from_millis(ms))
    }
    /// The pointer has rested on a folder for as long as it has to.
    pub fn rest(&mut self, folder: usize) {
        let tile = self.tile(folder);
        self.app.previews.phase = Phase::Open { tile };
        self.app.open_folder_card(tile, now())
    }
    pub fn leave(&mut self) {
        self.app.previews.phase = Phase::Idle;
        self.app.close_preview(true);
        self.pass()
    }
    pub fn card(&self) -> &Glance {
        self.app.previews.glance().expect("a card").0
    }
    fn names(&self) -> Vec<String> {
        let card = self.card();
        (0..card.len()).map(|i| card.spoken(i).unwrap().0).collect()
    }
    fn is_there(&self) -> bool {
        let card = self.app.previews.glance();
        card.is_some_and(|(card, ..)| !card.waits())
    }
    fn at_work(&mut self) -> (usize, bool) {
        self.app.looking.at_work()
    }
}
/// A file that is some days newer than all that is made now.
fn newer(dir: &Scratch, name: &str, days: u64, bytes: &[u8]) -> PathBuf {
    let path = dir.0.join(name);
    std::fs::write(&path, bytes).unwrap();
    let time = std::time::SystemTime::now() + Duration::from_secs(days * 86_400);
    let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    file.set_modified(time).unwrap();
    path
}

#[test]
fn a_folder_is_looked_into_from_the_dock() {
    on_stage(|| {
        let mut r = Room::new(&["Downloads"]);
        let dir = &r.dirs[0];
        for (days, name) in [(1, "one.txt"), (3, "three.rs"), (2, "two.zip")] {
            newer(dir, name, days, b"fn main() {}\n");
        }
        let photo = sample::image(Form::Jpeg, (900, 600), 3).unwrap();
        newer(dir, "four.jpg", 4, &photo);
        // The pointer passes over the folder, and nobody reads it.
        let (tile, since) = (r.tile(0), now());
        r.app.previews.phase = Phase::Arming { tile, since };
        r.app.look_pass(since + 0.05).unwrap();
        assert_eq!(r.at_work(), (0, false));
        // It rests. The folder is read before its card is to come.
        r.app.look_pass(since + 0.09).unwrap();
        assert!(r.at_work().1 && !r.app.previews.open());
        // Then it goes on, and all of that is over.
        r.app.previews.phase = Phase::Idle;
        r.until("let go of", |r| r.at_work() == (0, false));
        assert!(!r.app.previews.open());

        r.rest(0);
        r.until("read", |r| r.is_there());
        assert_eq!(r.names(), ["four.jpg", "three.rs", "two.zip", "one.txt"]);
        assert_eq!(r.card().count(), "4 files");
        r.until("shown as a picture", |r| {
            r.card().in_hand(0).is_some_and(|i| i.width > i.height)
        });
        r.until("done", |r| r.at_work().0 == 0);
        // One of them is looked at in its place.
        r.app.card_press(Spot::Eye(1)).unwrap();
        assert_eq!(r.card().looks_at(), Some(1));
        r.until("told", |r| {
            let look = r.card().look_spoken().unwrap();
            look.1.is_some_and(|text| text.contains("fn main"))
        });
        r.app.card_press(Spot::Back).unwrap();
        assert_eq!((r.card().looks_at(), r.card().len()), (None, 4));
        // Nothing is opened from a shell that is only shown.
        r.app.card_press(Spot::File(0)).unwrap();
        assert!(r.is_there());
        r.leave();
        assert_eq!(r.at_work(), (0, false));
        assert!(!r.app.previews.open())
    })
}
/// What comes into the folder comes onto the card, and never under the
/// pointer.
#[test]
fn the_card_follows_its_folder() {
    on_stage(|| {
        let mut r = Room::new(&["Follows"]);
        newer(&r.dirs[0], "first.txt", 1, b"1");
        r.rest(0);
        r.until("read", |r| r.is_there());
        r.until("done", |r| r.at_work().0 == 0);
        newer(&r.dirs[0], "second.txt", 2, b"2");
        r.until("two", |r| r.names() == ["second.txt", "first.txt"]);
        r.app.previews.choose(Some(On::Folder(Spot::File(1))));
        newer(&r.dirs[0], "third.txt", 3, b"3");
        r.some(900);
        assert_eq!(r.names(), ["second.txt", "first.txt"]);
        assert_eq!(r.card().over, Some(Spot::File(1)));
        r.app.previews.choose(None);
        r.until("three", |r| r.names().len() == 3);
        // It goes, and says so.
        r.until("done", |r| r.at_work().0 == 0);
        std::fs::remove_dir_all(&r.dirs[0].0).unwrap();
        r.until("gone", |r| r.card().is_empty() && r.card().says().is_some());
        r.leave()
    })
}
#[test]
fn a_drive_that_does_not_answer_holds_up_nobody() {
    on_stage(|| {
        let names = ["Silent", "Two", "Three", "Four", "Five", "Well"];
        let mut r = Room::new(&names);
        newer(&r.dirs[5], "here.txt", 1, b"1");
        newer(&r.dirs[0], "late.txt", 1, b"1");
        let silent: Vec<_> = r.dirs[..5].iter().map(|d| d.0.clone()).collect();
        silent.iter().for_each(|d| silence(d, true));
        let from = Instant::now();
        r.rest(0);
        r.until("shown without its files", |r| {
            r.app.previews.glance().is_some()
        });
        assert!(from.elapsed() >= Duration::from_millis(290));
        assert_eq!(r.card().says(), Some(glance::NO_ANSWER));
        // It is asked once, however often somebody comes back to it.
        for _ in 0..5 {
            r.leave();
            r.rest(0);
            r.some(30)
        }
        assert_eq!(r.at_work().0, 1);
        r.leave();
        // One after another keeps its thread, and there are not ever more.
        for folder in 1..5 {
            r.rest(folder);
            r.some(20);
            r.leave()
        }
        assert_eq!(r.at_work().0, STUCK);
        // With one of them back, another folder is read.
        r.rest(5);
        r.some(20);
        assert!(!r.is_there());
        silence(&silent[1], false);
        r.until("read", |r| r.is_there());
        assert_eq!(r.names(), ["here.txt"]);
        // The first one answers while its card is open again.
        r.rest(0);
        r.some(400);
        assert_eq!(r.card().says(), Some(glance::NO_ANSWER));
        silence(&silent[0], false);
        r.until("late", |r| r.is_there());
        assert_eq!(r.names(), ["late.txt"]);
        r.leave();
        silent.iter().for_each(|d| silence(d, false));
        r.until("over", |r| r.at_work() == (0, false))
    })
}
/// A folder whose list is in a cloud is not read, and a file that is only
/// online shows its type.
#[test]
fn nothing_is_fetched_by_looking() {
    use windows::{core::HSTRING, Win32::Storage::FileSystem::*};
    on_stage(|| {
        let mut r = Room::new(&["Cloud", "Mixed"]);
        let away = |path: &Path| unsafe {
            SetFileAttributesW(&HSTRING::from(path), FILE_ATTRIBUTE_OFFLINE).unwrap()
        };
        newer(&r.dirs[0], "far.txt", 1, b"1");
        away(&r.dirs[0].0);
        let photo = sample::image(Form::Png, (300, 200), 1).unwrap();
        away(&newer(&r.dirs[1], "far.png", 1, &photo));
        r.rest(0);
        r.until("said", |r| r.is_there());
        assert_eq!(r.card().says(), Some(glance::AWAY_FOLDER));
        r.leave();
        r.rest(1);
        r.until("read", |r| r.is_there());
        r.until("done", |r| r.at_work().0 == 0);
        r.pass();
        let icon = r.card().in_hand(0).expect("the icon of its type");
        assert_eq!(icon.width, icon.height);
        let said = r.card().spoken(0).unwrap().1;
        assert!(said.contains(words::ONLINE_ONLY), "{said}");
        r.leave()
    })
}
/// The card shows what a window of Files would: hidden files, endings and
/// pictures are chosen once for both.
#[test]
fn the_card_goes_by_what_was_chosen_for_files() {
    use windows::{core::HSTRING, Win32::Storage::FileSystem::*};
    on_stage(|| {
        let mut r = Room::new(&["Chosen"]);
        let photo = sample::image(Form::Png, (300, 200), 1).unwrap();
        newer(&r.dirs[0], "photo.png", 1, &photo);
        let hides = |name: &str, days, how| {
            let path = newer(&r.dirs[0], name, days, b"1");
            unsafe { SetFileAttributesW(&HSTRING::from(&*path), how).unwrap() }
        };
        hides("secret.txt", 2, FILE_ATTRIBUTE_HIDDEN);
        let of_windows = FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM;
        hides("windows.ini", 3, of_windows);
        let data = Scratch::new("choices");
        r.app.handover.data = Some(data.0.clone());
        let shown = |r: &mut Room, what: serde_json::Value| {
            choices::write(&data.0, what.as_object().unwrap().clone()).unwrap();
            r.rest(0);
            r.until("read", |r| r.is_there());
            r.until("done", |r| r.at_work().0 == 0);
            r.pass();
            let last = r.card().len() - 1;
            let image = r.card().in_hand(last).expect("a picture or an icon");
            let seen = (r.names(), image.width > image.height);
            r.leave();
            seen
        };
        let names = |all: &[&str]| all.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let json = |text| serde_json::from_str(text).unwrap();
        assert_eq!(shown(&mut r, json("{}")), (names(&["photo.png"]), true));
        assert_eq!(
            shown(&mut r, json(r#"{"hidden":true,"endings":false}"#)),
            (names(&["secret", "photo"]), true)
        );
        assert_eq!(
            shown(&mut r, json(r#"{"system":true,"pictures":false}"#)),
            (names(&["windows", "secret", "photo"]), false)
        )
    })
}
/// A folder on a drive that Sable leaves alone is not looked into from the
/// Dock either, and says why.
#[test]
fn a_drive_that_is_left_alone_is_not_asked_by_the_dock() {
    on_stage(|| {
        let mut r = Room::new(&["Alone"]);
        // Left alone on every PC, so nothing of it is read whether it is
        // there or not.
        let target = r"D:\some folder of nobody";
        assert!(listing::kept_out(Path::new(target)));
        let mut apps = r.app.bar.inventory.apps.iter_mut();
        apps.find(|a| a.id == "Alone").unwrap().target = target.into();
        r.rest(0);
        r.until("said", |r| r.is_there());
        assert!(r.card().is_empty());
        let says = words::trouble(&Trouble::KeptOut, "Alone").title;
        assert_eq!(r.card().says(), Some(&*says));
        r.leave();
        r.until("over", |r| r.at_work() == (0, false))
    })
}
/// Whoever has another file manager, or wants previews without names, has the
/// Dock they had.
#[test]
fn others_see_nothing_of_it() {
    on_stage(|| {
        let mut r = Room::new(&["Theirs"]);
        let tile = r.tile(0);
        assert!(r.app.has_preview(tile));
        r.app.bar.prefs.preview_private = true;
        assert!(!r.app.has_preview(tile));
        r.app.bar.prefs.preview_private = false;
        r.app.handover.pretends = false;
        assert!(!r.app.has_preview(tile) && r.app.folder_under(tile).is_none());
        r.rest(0);
        r.pass();
        assert_eq!(r.at_work(), (0, false));
        assert!(r.app.looking.line.is_none() && !r.app.previews.open())
    })
}
#[test]
fn the_keyboard_walks_the_card() {
    on_stage(|| {
        let mut r = Room::new(&["Keys", "Beside"]);
        for (days, name) in [(1, "c.txt"), (2, "b.txt"), (3, "a.txt")] {
            newer(&r.dirs[0], name, days, name.as_bytes());
        }
        let place = Place::Dock(r.app.dock_at);
        let tile = r.app.dock().suite_count();
        r.app.keys_on(place, What::Tile(tile)).unwrap();
        let on = |r: &Room| match r.app.keys_what() {
            Some(What::Preview(On::Folder(spot))) => Some(spot),
            _ => None,
        };
        let press = |r: &mut Room, key| {
            r.app.keys_key(key, false, false, false).unwrap();
            r.pass()
        };
        press(&mut r, VK_UP);
        r.until("on the newest", |r| on(r) == Some(Spot::File(0)));
        press(&mut r, VK_DOWN);
        assert_eq!(on(&r), Some(Spot::File(1)));
        press(&mut r, VK_RIGHT);
        assert_eq!(on(&r), Some(Spot::Eye(1)));
        press(&mut r, VK_LEFT);
        press(&mut r, VK_SPACE);
        assert_eq!((on(&r), r.card().looks_at()), (Some(Spot::Body), Some(1)));
        press(&mut r, VK_DOWN);
        assert_eq!(r.card().looks_at(), Some(2));
        r.until("told", |r| {
            let look = r.card().look_spoken().unwrap();
            look.0.contains("c.txt") && look.1.is_some_and(|t| t.contains("c.txt"))
        });
        press(&mut r, VK_TAB);
        assert_eq!(on(&r), Some(Spot::Back));
        press(&mut r, VK_TAB);
        assert_eq!(on(&r), Some(Spot::Open));
        press(&mut r, VK_ESCAPE);
        assert_eq!((on(&r), r.card().looks_at()), (Some(Spot::File(2)), None));
        // It can be taken along without a mouse.
        r.app.keys_key(VK_C, true, false, false).unwrap();
        let copied = shelf::Copied::Files(vec![r.dirs[0].0.join("c.txt")]);
        assert_eq!(r.app.bar.shelf.copied, Some(copied));
        press(&mut r, VK_DOWN);
        assert_eq!(on(&r), Some(Spot::Whole));
        press(&mut r, VK_DOWN);
        assert_eq!(on(&r), None);
        assert_eq!(r.app.keys_what(), Some(What::Tile(tile)));
        r.until("closed", |r| !r.app.previews.open());
        // Somebody who goes on before the card is there does not get it.
        silence(&r.dirs[1].0.clone(), true);
        press(&mut r, VK_RIGHT);
        press(&mut r, VK_UP);
        press(&mut r, VK_LEFT);
        silence(&r.dirs[1].0.clone(), false);
        r.some(500);
        assert!(!r.app.previews.open());
        assert_eq!(r.app.keys_what(), Some(What::Tile(tile)));
        r.app.keys_leave(false);
        r.until("over", |r| r.at_work() == (0, false))
    })
}
/// The pointer goes some way with the button down before a file is dragged,
/// and a press counts where it began.
#[test]
fn a_press_counts_where_it_began() {
    on_stage(|| {
        let mut r = Room::new(&["Pressed"]);
        newer(&r.dirs[0], "long.txt", 2, "a line\n".repeat(400).as_bytes());
        newer(&r.dirs[0], "other.txt", 1, b"1");
        r.rest(0);
        r.until("read", |r| r.is_there());
        r.some(100);
        let at = |r: &Room, spot: Spot| {
            let (card, place, scale) = r.app.previews.glance().unwrap();
            let box_ = card.place(spot).unwrap();
            POINT {
                x: place.left + ((box_.x + box_.w / 2.) * scale) as i32,
                y: place.top + (box_.mid() * scale) as i32,
            }
        };
        let eye = at(&r, Spot::Eye(0));
        r.app.card_down(Spot::Eye(0), eye);
        assert!(r.app.card_is_held());
        r.app.card_up(Some(Spot::Eye(1))).unwrap();
        assert!(!r.app.card_is_held() && r.card().looks_at().is_none());
        // Two pixels are no drag.
        let file = at(&r, Spot::File(0));
        r.app.card_down(Spot::File(0), file);
        let near = POINT {
            x: file.x + 2,
            ..file
        };
        r.app.card_pulled(near).unwrap();
        assert!(r.app.card_is_held() && r.app.previews.open());
        r.app.card_up(None).unwrap();
        r.app.card_down(Spot::Eye(0), eye);
        r.app.card_up(Some(Spot::Eye(0))).unwrap();
        assert_eq!(r.card().looks_at(), Some(0));
        // The thumb goes with the pointer, also past the card.
        r.until("long", |r| r.card().thumb().is_some());
        let top = r.card().thumb().unwrap();
        let thumb = at(&r, Spot::In(Press::Thumb));
        r.app.card_down(Spot::In(Press::Thumb), thumb);
        let far = POINT {
            x: thumb.x + 900,
            y: thumb.y + 90,
        };
        r.app.card_pulled(far).unwrap();
        assert!((r.card().thumb().unwrap() - top - 90.).abs() < 2.);
        r.app.card_up(None).unwrap();
        r.leave()
    })
}
/// How long it takes with a hundred thousand files, and what the thread that
/// draws has of it.
#[test]
#[ignore = "makes a hundred thousand files"]
fn a_folder_with_a_hundred_thousand_files() {
    on_stage(|| {
        let mut r = Room::new(&["Large"]);
        let dir = r.dirs[0].0.clone();
        std::thread::scope(|s| {
            for part in 0..8 {
                let dir = &dir;
                s.spawn(move || {
                    for i in 0..12_500 {
                        let name = format!("a file with a name {part} {i}.txt");
                        std::fs::File::create(dir.join(name)).unwrap();
                    }
                });
            }
        });
        newer(&r.dirs[0], "newest.txt", 1, b"1");
        for _ in 0..5 {
            let from = Instant::now();
            r.rest(0);
            let mut longest = Duration::ZERO;
            loop {
                let pass = Instant::now();
                r.pass();
                longest = longest.max(pass.elapsed());
                if r.is_there() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(1))
            }
            eprintln!(
                "100,001 files: read and shown in {:.1} ms, the longest pass {:.1} ms",
                from.elapsed().as_secs_f64() * 1e3,
                longest.as_secs_f64() * 1e3
            );
            assert_eq!(r.names()[0], "newest.txt");
            assert_eq!(r.card().count(), "100,001 files");
            r.leave()
        }
    })
}
