//! What is in a file, over the list and in its pane: a photo, code, plain
//! words, a folder, a document, one that is only online, and a sound.
use super::*;
use crate::preview::{Ask, Body, Script, Told, What};
use platform_win::insides::{Coding, Summary, Text};

const CODE: &str = r#"//! One file, looked at. It is given a path and a place.
use std::{path::PathBuf, sync::Arc};

/// How long the sheet takes to come out of its file.
const OPENS: f64 = 0.18;

#[derive(Clone, Debug)]
pub struct View {
    path: PathBuf,
    /// None while nobody has read it yet.
    body: Option<Arc<Body>>,
}
impl View {
    pub fn title(&self) -> String {
        match self.path.file_name() {
            Some(name) => name.to_string_lossy().into_owned(),
            None => "A drive".into(),
        }
    }
    /* A turn of the wheel in notches. It glides there, so that the eye keeps its place, and it ends on a whole pixel. */
    pub fn turn(&mut self, by: f64) {
        for step in 0..12 {
            self.top += by * 0.5_f64.powi(step); // slower and slower
        }
    }
}
"#;
const WORDS: &str = "Trip to Morocco\n\nDay 1. We landed in Marrakesh after dark. The air smelled of dust and oranges, and the driver knew every short cut but the last one, so we saw the old town twice.\n\nDay 2. مرحبا says the sign over the door, and below it somebody has written ようこそ in chalk. Breakfast on the roof, 24 °C, no wind.\n\nTo bring next time:\n- a second battery\n- better shoes\n- less of everything else\n";

fn script(text: &str, ending: &str) -> Body {
    let text = Text {
        text: text.into(),
        coding: Coding::Utf8,
        cut: false,
    };
    Body::Text(Arc::new(Script::new(text, ending)))
}
/// A page with lines on it, as a printer would leave it.
fn page(w: u32, n: u32) -> Arc<Image> {
    let h = w * 842 / 595;
    let mut pixels = vec![255; (w * h * 4) as usize];
    let mut bar = |x: f32, y: f32, wide: f32, high: f32, grey: u8| {
        let px = |v: f32| (v * w as f32) as u32;
        for y in px(y)..px(y + high).min(h) {
            for x in px(x)..px(x + wide).min(w) {
                let at = ((y * w + x) * 4) as usize;
                pixels[at..at + 3].fill(grey)
            }
        }
    };
    bar(0.1, 0.1, 0.5, 0.03, 40);
    for i in 0..22 {
        let wide = 0.55 + ((i * 7 + n) % 5) as f32 * 0.06;
        bar(0.1, 0.2 + i as f32 * 0.045, wide, 0.012, 130)
    }
    Arc::new(Image {
        width: w,
        height: h,
        pixels,
    })
}
fn holiday() -> Summary {
    let one = |name: &str, hours: i64, folder| (name.into(), now_ticks() - hours * HOUR, folder);
    Summary {
        folders: 12,
        files: 1840,
        hidden: 2,
        newest: vec![
            one("Marrakesh, second day", 1, true),
            one("IMG_4180.jpg", 3, false),
            one("Zeichnung für Köln (überarbeitet), the longest name in here by far and further.pdf", 27, false),
            one("خطة السفر.docx", 30, false),
            one("tickets.pdf", 24 * 9, false),
        ],
        below: (3412, 18_446_212_300),
        whole: false,
    }
}
/// Answer what the window wants to know, as the loader would.
fn answer(s: &mut Stage) {
    for want in s.f.wants() {
        let Want::Peek(Ask {
            ticket,
            path,
            room,
            what,
            ..
        }) = want
        else {
            continue;
        };
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let (w, h) = (room.0.min(room.1 * 4 / 3), room.1.min(room.0 * 3 / 4));
        let told = match (&*name, what) {
            (_, What::Page(n)) => Told::Page(n, Some(page(room.0, n))),
            ("code.rs", _) => Told::Body(script(CODE, "rs")),
            ("words.txt", _) => Told::Body(script(WORDS, "txt")),
            ("paper.pdf", _) => Told::Body(Body::Pages(vec![(595., 842.); 14])),
            ("song.mp3", _) => Told::Body(Body::Icon(Some(mark(96, 130)), Some(222.))),
            ("Holiday", _) => Told::Body(Body::Folder(holiday())),
            ("film.mp4", _) => Told::Body(Body::Picture {
                image: scene(w, w * 9 / 16, 9),
                of: Some((3840, 2160)),
                long: Some(3725.),
            }),
            _ => Told::Body(Body::Picture {
                image: scene(w, h, 5),
                of: Some((4000, 3000)),
                long: None,
            }),
        };
        s.f.peeked(ticket, told);
    }
    s.f.lay()
}
pub fn previews(l: &Look, scale: f32) {
    let ago = |hours: i64| now_ticks() - hours * HOUR;
    let mut s = stage(scale);
    s.f.size = (1000., 700.);
    s.f.motion = false;
    s.show(
        r"C:\Users\one\Pictures",
        &[
            ("Holiday", 0, ago(1), DIR),
            ("code.rs", 1_204, ago(2), 0),
            ("far away.jpg", 4_204_000, ago(80), 0x40_0000),
            ("film.mp4", 1_842_330_112, ago(24 * 3), 0),
            ("paper.pdf", 204_331, ago(24 * 20), 0),
            (
                "photo with a long name that goes on, 夏の思い出 and on.jpg",
                6_912_004,
                ago(24 * 500),
                0,
            ),
            ("song.mp3", 8_412_990, ago(24 * 33), 0),
            ("words.txt", 700, ago(0), 0),
        ],
    );
    let see = |s: &mut Stage, row: usize, name: &str| {
        s.click(s.row(row, false), NONE);
        s.key(Key::Space, NONE);
        answer(s);
        answer(s);
        s.f.now += 1.;
        s.f.step(0.01);
        picture(s, l, &format!("preview-{name}"));
        s.key(Key::Space, NONE)
    };
    see(&mut s, 0, "folder");
    see(&mut s, 1, "code");
    see(&mut s, 2, "online");
    see(&mut s, 4, "pages");
    see(&mut s, 5, "photo");
    see(&mut s, 6, "sound");
    see(&mut s, 7, "words");
    // On its way out of its file, after the third picture at 144 Hz.
    s.f.motion = true;
    s.click(s.row(3, false), NONE);
    s.key(Key::Space, NONE);
    answer(&mut s);
    s.f.now += 0.021;
    s.f.step(0.007);
    picture(&mut s, l, "preview-opens");
    s.f.motion = false;
    s.key(Key::Escape, NONE);
    s.f.now += 1.;
    // The pane at the right.
    s.f.beside.on = true;
    s.f.lay();
    for (row, name) in [(5, "beside"), (1, "beside-code"), (0, "beside-folder")] {
        s.click(s.row(row, false), NONE);
        answer(&mut s);
        s.f.now += 1.;
        picture(&mut s, l, &format!("preview-{name}"))
    }
    s.f.pane_mut().folder.as_mut().unwrap().chosen.clear();
    s.f.lay();
    picture(&mut s, l, "preview-beside-none")
}
