//! Pictures of files in a real window: from images that are read here, and
//! from a maker of our own that hangs or falls on demand.
use super::*;
use crate::files::guest::tests::{
    start_pictures, Odd, CRASHES_WHEN_ASKED, GOOD, HANGS_WHEN_ASKED, TYPE,
};
use ::files::{Deed, Shape};
use platform_win::pictures::{sample, Form};

/// A file with an image in it.
fn image(dir: &Scratch, name: &str, form: Form, size: (u32, u32)) -> PathBuf {
    let path = dir.0.join(name);
    std::fs::write(&path, sample::image(form, size, 3).unwrap()).unwrap();
    path
}
fn look(m: &mut Manager, shape: Shape) {
    let w = &mut m.windows[0];
    let hwnd = w.hwnd;
    w.files.now = now();
    w.files.act(Deed::Look(shape));
    w.dirty = true;
    m.serve(hwnd)
}
/// What is known of the picture of a file: nothing, that there is none, or
/// how large it is.
fn known(m: &Manager, name: &str) -> Option<Option<(u32, u32)>> {
    let f = m.windows[0].files.pane().folder.as_ref()?;
    let all = 0..f.list.len() as u32;
    let entry = all
        .into_iter()
        .find(|i| f.list.shown(*i as usize) == name)?;
    let picture = f.pictures.get(&entry)?;
    Some(picture.image.as_ref().map(|i| (i.width, i.height)))
}
/// It is drawn once more after the last of them came.
fn calm(m: &mut Manager) -> bool {
    !m.windows[0].dirty && !m.windows[0].moving
}
fn held(m: &Manager) -> usize {
    let f = m.windows[0].files.pane().folder.as_ref();
    f.map_or(0, |f| f.pictures.len())
}

#[test]
fn files_have_their_pictures_and_broken_ones_their_icon() {
    let dir = Scratch::new("pictures");
    on_stage(|| {
        image(&dir, "photo.jpg", Form::Jpeg, (1200, 900));
        image(&dir, "high.png", Form::Png, (300, 600));
        image(&dir, "old.gif", Form::Gif, (200, 100));
        image(&dir, "plain.bmp", Form::Bmp, (640, 640));
        image(&dir, "tiny.png", Form::Png, (20, 10));
        let whole = sample::image(Form::Jpeg, (800, 600), 1).unwrap();
        std::fs::write(dir.0.join("cut.jpg"), &whole[..200]).unwrap();
        for name in ["words.png", "empty.webp", "notes.txt"] {
            dir.file(name);
        }
        std::fs::create_dir(dir.0.join("Folder.jpg")).unwrap();
        let hwnd = open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        // In the list there are none, and nobody is asked.
        settle(100);
        assert_eq!(manager(|m| held(m)), Some(0));
        manager(|m| look(m, Shape::Icons(96)));
        let scale = manager(|m| m.windows[0].files.scale).unwrap();
        let of = |w: f32, h: f32| Some(Some(((w * scale) as u32, (h * scale) as u32)));
        let all = [
            ("photo.jpg", of(96., 72.)),
            ("high.png", of(48., 96.)),
            ("old.gif", of(96., 48.)),
            ("plain.bmp", of(96., 96.)),
            ("tiny.png", Some(Some((20, 10)))),
            ("cut.jpg", Some(None)),
            ("words.png", Some(None)),
            ("empty.webp", Some(None)),
        ];
        for (name, is) in all {
            assert!(until(5000, |m| known(m, name) == is), "{name}");
        }
        // Nobody makes pictures of these, or is asked to.
        assert_eq!(manager(|m| known(m, "Folder.jpg")), Some(None));
        assert!(until(2000, |m| m.shared.borrow().bare.contains("txt")));
        assert!(until(2000, calm));
        keep("window-pictures.png", &photograph(hwnd));

        // A file that is written anew gets a new one, and until then the old
        // one stands there.
        image(&dir, "photo.jpg", Form::Jpeg, (900, 1200));
        let new = of(72., 96.);
        assert!(until(5000, |m| {
            let is = known(m, "photo.jpg");
            assert!(is == of(96., 72.) || is == new, "{is:?}");
            is == new
        }));
        // From the memory it is there with the first look.
        manager(|m| look(m, Shape::Details));
        settle(50);
        manager(|m| {
            m.windows[0].files.drop_pictures(false);
            look(m, Shape::Icons(96));
            m.draw(0).unwrap();
            assert_eq!(known(m, "photo.jpg"), new);
            // All there, and not on its way in.
            assert!(!m.windows[0].moving)
        });

        // Nobody sees it, so nothing is held, and nobody asks again.
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWMINNOACTIVE);
        }
        assert!(until(2000, |m| held(m) == 0));
        settle(200);
        assert_eq!(manager(|m| held(m)), Some(0));
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        assert!(until(5000, |m| known(m, "photo.jpg") == new));
        leave()
    })
}

/// The makers of others are asked in a process of their own. One that hangs
/// and one that falls lose their picture, and nobody else does.
#[test]
fn whoever_hangs_or_falls_costs_its_own_picture() {
    let dir = Scratch::new("odd");
    on_stage(|| {
        let odd = |n: usize| format!("{n}{TYPE}");
        dir.file(&odd(1));
        dir.file(&odd(2));
        for i in 0..6 {
            image(&dir, &format!("a {i}.png"), Form::Png, (300, 200));
        }
        let _odd = Odd::new(&[HANGS_WHEN_ASKED]).draws(HANGS_WHEN_ASKED);
        open(&dir.0, Preferences::default());
        manager(|m| m.work.pictures.join(start_pictures(&stage::name())));
        assert!(until(5000, is_there));
        let from = Instant::now();
        manager(|m| look(m, Shape::Icons(96)));
        let pngs =
            |m: &mut Manager| (0..6).all(|i| known(m, &format!("a {i}.png")).flatten().is_some());
        assert!(until(5000, pngs));
        println!("the others after {:.0?}", from.elapsed());
        // While they hang there is an icon, and the window goes on.
        assert_eq!(manager(|m| known(m, &odd(1))), Some(None));
        // Rereading the folder replaces the listing. The same two files
        // must keep their outstanding requests and receive their answers.
        assert!(until(5000, |m| m.work.pictures.guests_busy() == 2));
        let before = manager(|m| {
            let w = &mut m.windows[0];
            let list = w.files.pane().list().unwrap().clone();
            let hwnd = w.hwnd;
            w.files.refresh();
            m.serve(hwnd);
            list
        })
        .unwrap();
        assert!(until(5000, |m| m.windows[0]
            .files
            .pane()
            .list()
            .is_some_and(|list| !Arc::ptr_eq(list, &before))));
        let none = |m: &mut Manager| [1, 2].iter().all(|n| known(m, &odd(*n)) == Some(None));
        assert!(until(20_000, none), "they were not given up");
        assert_eq!(manager(|m| m.work.pictures.fallen()), Some(2));
        println!("those that hang after {:.0?}", from.elapsed());

        // The same with one that ends the process, for files written anew.
        drop(_odd);
        let _odd = Odd::new(&[CRASHES_WHEN_ASKED]).draws(CRASHES_WHEN_ASKED);
        manager(|m| m.work.pictures.new_types());
        std::fs::write(dir.0.join(odd(1)), "another").unwrap();
        image(&dir, "after.png", Form::Png, (300, 200));
        assert!(until(9000, |m| known(m, "after.png").flatten().is_some()));
        assert!(until(9000, |m| m.work.pictures.fallen() == 1));
        assert!(until(9000, |m| known(m, &odd(1)) == Some(None) && calm(m)));

        // And one that does what it should.
        drop(_odd);
        let _odd = Odd::new(&[GOOD]).draws(GOOD);
        manager(|m| m.work.pictures.new_types());
        std::fs::write(dir.0.join(odd(2)), "one more").unwrap();
        assert!(until(9000, |m| known(m, &odd(2)).flatten().is_some()));
        manager(|m| {
            let (w, h) = known(m, &odd(2)).flatten().unwrap();
            assert_eq!(h, w / 2)
        });
        leave()
    })
}
