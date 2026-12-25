//! What the line counts and names is what the job has done.
use super::{truth::*, *};
use std::{fs::File, os::windows::fs::OpenOptionsExt};

/// Another program has this file open and lets nobody rename or remove it.
fn hold(room: &Room, file: &str) -> File {
    let mut how = std::fs::OpenOptions::new();
    how.read(true).share_mode(1).open(room.at(file)).unwrap()
}
fn is_line(text: &'static str) -> impl Fn(&mut Manager) -> bool {
    move |m| line_of(m).as_deref() == Some(text)
}

/// Many files get new names, and one of them is in use. The line says which
/// one and why until somebody closes it, and tries just that one again.
#[test]
fn one_of_many_names_is_told_by_the_file_and_why() {
    on_stage(|| {
        let room = Room::new("many");
        for i in 0..40 {
            room.file(&format!("here/IMG_{i:02}.jpg"), "x");
        }
        open_in(&room, "here");
        let held = hold(&room, "here/IMG_07.jpg");
        key(Key::Letter('A'), CTRL);
        key(Key::F(2), PLAIN);
        act(|f| f.write("Sea ??"));
        key(Key::Enter, PLAIN);
        let left = "“IMG_07.jpg” is left. Another program is using it. \
                    Close it there and try again";
        assert!(
            until(12000, is_line(left)),
            "{}",
            manager(how_it_is).unwrap()
        );
        shot("a2-one-of-many");
        let far = |m: &mut Manager| m.windows[0].files.doing().map(|d| d.far.clone());
        assert_eq!(manager(far).unwrap().unwrap(), "39 items renamed, 1 not");
        assert!(!manager(|m| m.windows[0].files.is_naming()).unwrap());
        assert_eq!(manager(note).unwrap(), None, "it is said once");
        // Another key does not take it away, nor does the time.
        key(Key::Down, PLAIN);
        later();
        settle(200);
        assert!(manager(is_line(left)).unwrap());
        assert!(until(3000, |m| {
            let (all, _) = shown(m);
            all.len() == 40 && all.contains(&"IMG_07.jpg".into())
        }));
        drop(held);
        press_named("Try again");
        assert!(until(8000, |m| no_jobs(m) && !room.at("here/IMG_07.jpg").exists()));
        assert_eq!(room.names("here").len(), 40);
        assert!(until(3000, |m| line_of(m).is_none_or(|l| !l.contains("left"))));
        leave();
        room.end()
    })
}
