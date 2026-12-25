//! Pictures of files on their way: the line of a job, the sheet with what it
//! asks or could not do, and files that are dragged over the window.
use super::*;
use crate::{
    ledger::{Act, Acts, Pick, Row, Sayings},
    Cargo, Doing, May, Step,
};
use std::path::PathBuf;

const AT: &str = r"C:\Users\one\Projects\Sable";

fn acts(all: &[(Act, &str)]) -> Acts {
    all.iter().map(|(a, n)| (*a, String::from(*n))).collect()
}
fn doing(what: &str, far: &str, share: Option<f32>, steps: &[(Step, &str)]) -> Doing {
    Doing {
        number: 7,
        what: what.into(),
        far: far.into(),
        share,
        steps: steps.iter().map(|(s, n)| (*s, String::from(*n))).collect(),
        ..Default::default()
    }
}
/// Names that are taken, with what tells the two files apart.
fn taken() -> Sayings {
    const DAY: i64 = 24 * HOUR;
    let now = now_ticks();
    let files = [
        (
            "Desert at dawn.jpg",
            (6_912_004, now - 9 * DAY),
            (5_104_221, now - 500 * DAY),
        ),
        (
            "Annual report 2025, final version with comments from everyone.docx",
            (2_483_112, now - DAY),
            (2_483_112, now - DAY),
        ),
        (
            "تقرير نهائي عن المشروع الكبير ٢٠٢٦.docx",
            (4_120, now - 3 * DAY),
            (91_002, now - HOUR),
        ),
        (
            "Interview, second take.mp4",
            (1_842_330_112, now - 3 * DAY),
            (12, now - 40 * DAY),
        ),
        ("Cargo.toml", (2_214, now - 5 * HOUR), (2_190, now - DAY)),
        ("notes.txt", (812, now - HOUR), (0, now - 700 * DAY)),
        (
            "Reise 👩‍👩‍👧‍👦 nach Köln.jpg",
            (3_120_000, now - 90 * DAY),
            (3_120_000, now - 91 * DAY),
        ),
        ("setup.exe", (24_117_248, now - 2 * DAY), (24_117_000, now)),
    ];
    let acts = acts(&[
        (Act::Pick(Pick::Both), "Keep both"),
        (Act::Pick(Pick::Replace), "Replace"),
        (Act::Pick(Pick::Skip), "Skip"),
    ]);
    let two = files
        .iter()
        .flat_map(|(n, a, b)| [(*n, a.0, a.1, 0), (*n, b.0, b.1, 0)]);
    let row = |i: usize| Row {
        id: i as u32,
        name: files[i].0.into(),
        more: "In Sable".into(),
        acts: acts.clone(),
        two: Some([i as u32 * 2, i as u32 * 2 + 1]),
    };
    Sayings {
        number: 7,
        title: "8 files are there already".into(),
        rows: (0..files.len()).map(row).collect(),
        list: Arc::new(Listing::sample(two)),
        paths: files
            .iter()
            .flat_map(|f| [PathBuf::from(f.0), f.0.into()])
            .collect(),
        asks: true,
        ..Default::default()
    }
}
/// What was not done, each with its reason and what can be done about it.
fn trouble() -> Sayings {
    let again = (Act::Pick(Pick::Again), "Try again");
    let who = (Act::Step(Step::Holder(0)), "Go to Word");
    let rows = [
        (
            "Annual report 2025, final version with comments from everyone.docx",
            "Word has it open",
            acts(&[who, again]),
        ),
        ("pagefile.sys", "Windows is using it", acts(&[again])),
        ("Letters", "You may not change it", acts(&[])),
        (
            "Desert at dawn.jpg",
            "It was changed while it was copied",
            acts(&[again]),
        ),
    ];
    let row = |(i, (name, more, acts)): (usize, (&str, &str, Acts))| Row {
        id: i as u32,
        name: name.into(),
        more: more.into(),
        acts,
        two: None,
    };
    Sayings {
        number: 7,
        title: "4 files were not moved".into(),
        rows: rows.into_iter().enumerate().map(row).collect(),
        steps: vec![(Step::Again, "Try all again".into())],
        ..Default::default()
    }
}
/// The sheet as it stands once it has come up, with its pictures.
fn sheet(s: &mut Stage, say: Sayings) {
    s.f.motion = false;
    s.f.say(say);
    s.f.now += 1.;
    s.f.lay();
    for of in s.f.pictureless(true) {
        for (entry, path) in of.files {
            let photo = path.extension().is_some_and(|e| e == "jpg");
            let (w, h) = (of.px, of.px * 2 / 3);
            let image = photo.then(|| scene(w, h, entry / 2));
            s.f.picture(&(of.list.clone(), entry, of.px), &image, true);
        }
    }
}

/// The line, in every state it has.
fn lines() -> [(&'static str, Doing); 4] {
    let report = "“Annual report 2025, final version with comments from everyone.docx”";
    [
        (
            "works",
            doing(
                "Copying 1,204 files to Archive",
                "41%, 212 MB/s, 3 minutes left",
                Some(0.41),
                &[(Step::Cancel, "Cancel")],
            ),
        ),
        (
            "waits",
            doing(
                "Moving “Letters” to Documents",
                "Waiting for Windows to finish: Moving “Annual repor…eryone.docx” to the Recycle Bin",
                None,
                &[(Step::Other, "Show that job"), (Step::Cancel, "Cancel")],
            ),
        ),
        (
            "done",
            doing(
                &format!("{report} moved to the Recycle Bin"),
                "",
                None,
                &[(Step::Turn, "Undo")],
            ),
        ),
        (
            "trouble",
            Doing {
                loud: true,
                brief: Some((Step::See, "Show".into())),
                ..doing(
                    &format!("{report} was not moved. Word has it open"),
                    "",
                    None,
                    &[
                        (Step::Holder(0), "Go to Word"),
                        (Step::Again, "Try again"),
                        (Step::Close, "Close"),
                    ],
                )
            },
        ),
    ]
}
/// One job goes on, and what was done beside it, went wrong or waits stands
/// before it.
fn beside(s: &mut Stage, l: &Look, name: &str) {
    let [(_, works), _, (_, done), (_, trouble)] = lines();
    let more = (Step::More, String::from("2 more"));
    let with = |mut line: Doing, what: &str| {
        line.what = what.into();
        line.steps.insert(0, more.clone());
        line
    };
    let done = with(done, "“notes.txt” moved to the Recycle Bin");
    let trouble = with(trouble, "“notes.txt” is left. Word is using it");
    s.f.set_doing(Some(works));
    for (what, line) in [("done", done.clone()), ("trouble", trouble)] {
        s.f.set_also(Some(line));
        picture(s, l, &format!("{name}-{what}-beside"))
    }
    s.f.set_also(None);
    s.f.set_doing(Some(done));
    picture(s, l, &format!("{name}-more"));
    s.f.set_doing(None);
}
/// The largest text of Windows on a display of 1366 by 768: no window has less
/// room for all of this.
fn large(l: &Look) {
    let mut s = stage(2.25);
    s.f.motion = false;
    s.f.size = (546., 307.);
    s.show(AT, &project());
    for (name, line) in lines() {
        s.f.set_doing(Some(line));
        picture(&mut s, l, &format!("moving-large-{name}"))
    }
    beside(&mut s, l, "moving-large");
    sheet(&mut s, taken());
    picture(&mut s, l, "moving-large-asks");
    s.f.key(Key::Escape, NONE, false);
    sheet(&mut s, trouble());
    picture(&mut s, l, "moving-large-more")
}

pub fn moving(l: &Look, scale: f32) {
    let mut s = stage(scale);
    s.f.motion = false;
    s.show(AT, &project());
    for (name, line) in lines() {
        s.f.set_doing(Some(line));
        picture(&mut s, l, &format!("moving-line-{name}"))
    }
    beside(&mut s, l, "moving-line");
    let [(_, works), (_, waits), ..] = lines();
    s.f.set_doing(Some(works.clone()));
    // Files that were cut, and some of them chosen.
    let cut = ["Cargo.toml", "Cargo.lock", "docs", "Desert at dawn.jpg"];
    let cut = (PathBuf::from(AT), cut.map(Into::into).into());
    s.f.shared.borrow_mut().cut = [cut].into();
    s.f.mark_cut();
    s.click(s.row(12, false), NONE);
    s.f.key(
        Key::Down,
        Mods {
            shift: true,
            ..NONE
        },
        false,
    );
    picture(&mut s, l, "moving-cut");
    // Over a folder, over all of them, over a place, and where it may not go.
    let far = |s: &mut Stage, from: &str, at: (f32, f32), m: Mods, name: &str| {
        let may = May {
            copy: true,
            moves: true,
            link: true,
        };
        let cargo = std::rc::Rc::new(Cargo::new(&[from.into()], may, false));
        s.f.drag_over(at, m, &cargo);
        s.f.drag_is_labelled(false);
        picture(s, l, name);
        s.f.drag_leaves()
    };
    let from = r"C:\Users\one\Downloads\setup.exe";
    let at = s.row(2, false);
    far(&mut s, from, at, NONE, "moving-drag-folder");
    let own = format!(r"{AT}\docs");
    far(&mut s, &own, at, NONE, "moving-drag-itself");
    let list = s.f.layout.panes[0].list;
    let at = (list.x + 300., list.foot() - 90.);
    far(&mut s, r"E:\setup.exe", at, NONE, "moving-drag-here");
    let at = s.middle(Spot::Pin(2));
    let alt = Mods { alt: true, ..NONE };
    far(&mut s, from, at, alt, "moving-drag-place");
    card(&mut s, l);
    // The sheet with questions, some of them answered.
    sheet(&mut s, taken());
    s.f.key(Key::Letter('1'), NONE, false);
    s.f.letter('1');
    s.f.key(Key::Letter('2'), NONE, false);
    s.f.letter('2');
    s.f.now += 1.;
    s.f.step(0.5);
    picture(&mut s, l, "moving-asks");
    s.f.key(Key::Escape, NONE, false);
    sheet(
        &mut s,
        Sayings {
            rows: taken().rows[..1].into(),
            title: "This file is there already".into(),
            ..taken()
        },
    );
    picture(&mut s, l, "moving-asks-one");
    s.f.key(Key::Escape, NONE, false);
    sheet(&mut s, trouble());
    picture(&mut s, l, "moving-trouble");
    s.f.key(Key::Escape, NONE, false);
    if scale == 2. {
        large(l)
    }
    if scale != 1. {
        return;
    }
    // In a small window.
    s.f.size = (520., 380.);
    s.f.set_doing(Some(works));
    picture(&mut s, l, "moving-line-small");
    s.f.set_doing(Some(waits));
    picture(&mut s, l, "moving-line-small-waits");
    beside(&mut s, l, "moving-line-small");
    sheet(&mut s, taken());
    picture(&mut s, l, "moving-asks-small")
}
/// What hangs from the pointer, on a bare ground.
fn card(s: &mut Stage, l: &Look) {
    let Some(dir) = std::env::var_os("SABLE_REVIEW") else {
        return;
    };
    let (skin, _) = skin(l);
    s.f.renderer.set_theme(l.theme);
    let (image, _) = s.f.in_hand(&skin).unwrap();
    let scale = (s.f.scale * 100.) as u32;
    let path = Path::new(&dir).join(format!("{}-moving-card-{scale}.png", l.name));
    std::fs::write(path, render::encode_png(&image).unwrap()).unwrap()
}
