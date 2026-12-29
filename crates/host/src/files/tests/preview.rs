//! What is in a file, in a real window: over the list with Space, and in the
//! pane at the right.
use super::*;
use crate::files::guest::tests::{start_pictures, Odd, HANGS_WHEN_ASKED, TYPE};
use ::files::preview::Body;
use platform_win::{
    insides::pages,
    pictures::{sample, Form},
};

/// Folders come first, and the rest by name.
fn folder(name: &str) -> Scratch {
    let dir = Scratch::new(name);
    let write = |name: &str, bytes: &[u8]| std::fs::write(dir.0.join(name), bytes).unwrap();
    std::fs::create_dir(dir.0.join("Folder")).unwrap();
    write(
        "a.jpg",
        &sample::image(Form::Jpeg, (2400, 1800), 3).unwrap(),
    );
    write(
        "b.rs",
        "fn main() {\n    let one = 1;\n}\n".repeat(60).as_bytes(),
    );
    write("c.pdf", &pages::sample(&[(300, 400); 30]));
    write(&format!("d{TYPE}"), &[0, 1, 2]);
    write("e.png", &sample::image(Form::Png, (200, 100), 3).unwrap());
    dir
}
/// The name of the file a view shows, and what is in it as far as is known.
fn shown(m: &Manager, over: bool) -> Option<(String, &'static str)> {
    let v = m.windows[0].files.view(over)?;
    let what = match v.body() {
        None => "",
        Some(Body::Picture { .. }) => "picture",
        Some(Body::Text(_)) => "text",
        Some(Body::Folder(_)) => "folder",
        Some(Body::Archive(_)) => "archive",
        Some(Body::Pages(_)) => "pages",
        Some(Body::Icon(..)) => "icon",
    };
    Some((v.facts()?.name.clone(), what))
}
fn is(over: bool, name: &str, what: &'static str) -> impl FnMut(&mut Manager) -> bool {
    let name = name.to_string();
    move |m| shown(m, over) == Some((name.clone(), what))
}
/// The words of the elements a screen reader has.
fn spoken(m: &Manager) -> Vec<(String, String)> {
    let tree = super::super::spoken::tree(&m.windows[0].files, (0, 0));
    let read = tree.items.into_iter().map(|e| (e.name, e.help));
    read.collect()
}

#[test]
fn space_shows_a_file_and_the_arrows_go_on() {
    on_stage(|| {
        let dir = folder("space");
        let hwnd = open(&dir.0, Preferences::default());
        manager(|m| m.work.looks.join(start_pictures(&name())));
        assert!(until(5000, is_there));
        press(hwnd, VK_DOWN);
        press(hwnd, VK_SPACE);
        assert!(until(5000, is(true, "Folder", "folder")));
        press(hwnd, VK_DOWN);
        assert!(until(5000, is(true, "a.jpg", "picture")));
        manager(|m| {
            let Some(Body::Picture { image, of, .. }) =
                m.windows[0].files.view(true).unwrap().body()
            else {
                panic!()
            };
            assert_eq!(*of, Some((2400, 1800)));
            assert!(image.width > 300 && image.width < 2400)
        });
        press(hwnd, VK_DOWN);
        assert!(until(5000, is(true, "b.rs", "text")));
        let read = |m: &Manager| {
            let all = spoken(m);
            let of = all
                .iter()
                .find(|e| e.0 == words::PREVIEW && e.1.contains("b.rs"));
            of.is_some() && all.iter().any(|e| e.0.starts_with("fn main()"))
        };
        assert!(until(2000, |m| read(m)));
        press(hwnd, VK_DOWN);
        assert!(until(5000, is(true, "c.pdf", "pages")));
        // The pages come while it is gone through, and it can be left at any
        // of them.
        for _ in 0..12 {
            press(hwnd, VK_NEXT)
        }
        let whole = |m: &mut Manager| m.windows[0].files.view(true).unwrap().is_whole();
        assert!(until(20_000, |m| !m.windows[0].moving && whole(m)));
        keep("window-preview.png", &photograph(hwnd));
        press(hwnd, VK_SPACE);
        assert!(until(2000, |m| shown(m, true).is_none()));
        // The keys are the list's again, and the file that was looked at last
        // is chosen.
        press(hwnd, VK_END);
        press(hwnd, VK_SPACE);
        assert!(until(5000, is(true, "e.png", "picture")));
        // A file that is written while somebody looks is read again.
        let new = sample::image(Form::Png, (100, 200), 5).unwrap();
        std::fs::write(dir.0.join("e.png"), new).unwrap();
        assert!(until(5000, |m| {
            let body = m.windows[0].files.view(true).and_then(|v| v.body());
            matches!(
                body,
                Some(Body::Picture {
                    of: Some((100, 200)),
                    ..
                })
            )
        }));
        press(hwnd, VK_ESCAPE);
        assert!(until(2000, |m| shown(m, true).is_none()));
        leave()
    })
}

#[test]
fn the_pane_follows_the_choice_and_one_that_hangs_holds_up_nobody() {
    on_stage(|| {
        let dir = folder("pane");
        let _odd = Odd::new(&[HANGS_WHEN_ASKED]).draws(HANGS_WHEN_ASKED);
        let hwnd = open(&dir.0, Preferences::default());
        manager(|m| m.work.looks.join(start_pictures(&name())));
        assert!(until(5000, is_there));
        manager(|m| {
            m.windows[0].files.act(::files::Deed::Beside);
            m.windows[0].dirty = true;
            m.serve(hwnd);
            assert!(Kept::of(&m.windows[0].files, (900., 600.), false) != Kept::default())
        });
        press(hwnd, VK_END);
        assert!(until(5000, is(false, "e.png", "picture")));
        let odd = format!("d{TYPE}");
        press(hwnd, VK_UP);
        assert!(until(5000, |m| shown(m, false).unwrap().0 == odd));
        settle(300);
        // It hangs, and the next one does not wait for it.
        let from = Instant::now();
        press(hwnd, VK_HOME);
        press(hwnd, VK_DOWN);
        press(hwnd, VK_DOWN);
        assert!(until(5000, is(false, "b.rs", "text")));
        println!("after {:.0?}", from.elapsed());
        assert!(from.elapsed() < Duration::from_millis(700));
        // A window that opens now has the pane as well.
        let other = manager(|m| m.open(Ask::Folder(dir.0.clone())).unwrap()).unwrap();
        assert!(until(5000, |m| m.at(other).is_some_and(|i| {
            m.windows[i].waits.is_none() && m.windows[i].files.beside.on
        })));
        // What nobody sees is not held.
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWMINNOACTIVE);
        }
        assert!(until(3000, |m| {
            let v = m.windows[0].files.view(false);
            v.is_none_or(|v| v.body().is_none())
        }));
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        assert!(until(5000, is(false, "b.rs", "text")));
        leave()
    })
}
