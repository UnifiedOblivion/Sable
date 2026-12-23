//! Offline pictures of the marten, for a person to look at. Run with
//! `SABLE_SHOTS=<folder> cargo test -p render -- --ignored sheet_marten`.
use super::*;
use crate::icons::sheets::{magnified, save};

const NIGHT: u32 = 0x0c0c0e;
const PAPER: u32 = 0xededf1;
const FRAMES: usize = 12;
/// Seconds one mood takes to give way to the next in the Notch, and the time
/// of the turn to the globe.
const BLEND: f32 = 0.235;
const TURN: f32 = 0.62;

/// Each mood at the sizes the marten is drawn, at 100% and then magnified.
#[test]
#[ignore]
fn sheet_marten_moods() {
    let moods = [
        (Mood::Idle, 0., 0.),
        (Mood::Listening, 0.7, 0.5),
        (Mood::Thinking, 1.2, 0.),
        (Mood::Speaking, 0.95, 0.8),
        (Mood::Searching, 0.9, 0.),
    ];
    let (r, _) = headless(1, 1).unwrap();
    for (name, paper) in [("night", NIGHT), ("paper", PAPER)] {
        let sizes = [24., 32., 48., 52., 64., 72.];
        let (w, h) = (82. * moods.len() as f32, sizes.iter().map(|s| s + 8.).sum());
        let image = r
            .snapshot(w, h, 1., |c| {
                c.fill(0., 0., w, h, 0., paper, 1.);
                c.inked(paper == PAPER, || {
                    let mut y = 4.;
                    for size in sizes {
                        for (i, (mood, t, level)) in moods.into_iter().enumerate() {
                            let turn = f32::from(u8::from(mood == Mood::Searching));
                            c.avatar(82. * i as f32 + 5., y, size, mood, t, level, turn, VIOLET)
                        }
                        y += size + 8.
                    }
                })
            })
            .unwrap();
        save(&format!("marten-{name}"), &magnified(&image, 3))
    }
}

/// Every change of mood, twelve frames from left to right, as the Notch
/// blends it.
#[test]
#[ignore]
fn sheet_marten_changes() {
    use Mood::*;
    let changes = [
        (Listening, Thinking),
        (Thinking, Speaking),
        (Speaking, Listening),
        (Listening, Searching),
        (Searching, Speaking),
        (Idle, Listening),
    ];
    let (r, _) = headless(1, 1).unwrap();
    let size = 52.;
    let (cell, row) = (60., 58.);
    let (w, h) = (cell * FRAMES as f32, row * changes.len() as f32);
    let image = r
        .snapshot(w, h, 1., |c| {
            c.fill(0., 0., w, h, 0., NIGHT, 1.);
            for (j, (from, to)) in changes.into_iter().enumerate() {
                let turning = [from, to].contains(&Searching);
                let time = if turning { TURN } else { BLEND };
                for i in 0..FRAMES {
                    let u = i as f32 / (FRAMES - 1) as f32;
                    let share = (u * time / BLEND).min(1.);
                    let mut face = Expression::default();
                    face.add(from, 1. - share);
                    face.add(to, share);
                    let turn = match (from, to) {
                        (_, Searching) => u,
                        (Searching, _) => 1. - u,
                        _ => 0.,
                    };
                    let (x, y) = (cell * i as f32 + 4., row * j as f32 + 3.);
                    c.avatar(x, y, size, face, 1.4 + u * time, 0.4, turn, VIOLET)
                }
            }
        })
        .unwrap();
    save("marten-changes", &magnified(&image, 2))
}
