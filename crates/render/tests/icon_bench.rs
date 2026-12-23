//! What the icons cost to draw on the CPU surface. Run with
//! `cargo test -p render --test icon_bench -- --ignored --nocapture`.
use render::*;
use std::time::Instant;

/// The time of a frame less that of an empty one, in microseconds. A fifth of
/// the frames are quicker than the number given: on a PC that is doing other
/// work too, the slower ones time that work.
fn cost(name: &str, mut draw: impl FnMut(&Canvas, f32)) {
    let (r, bounds) = headless(600, 60).unwrap();
    let mut cache = None;
    let mut quick = |draw: &mut dyn FnMut(&Canvas, f32)| {
        let mut times: Vec<f64> = (0..660)
            .map(|i| {
                let t = (i % 60) as f32 / 60.;
                let start = Instant::now();
                r.frame(&mut cache, bounds, 1., |c| draw(c, t)).unwrap();
                start.elapsed().as_secs_f64() * 1e6
            })
            .skip(60)
            .collect();
        times.sort_by(f64::total_cmp);
        times[times.len() / 5]
    };
    let empty = quick(&mut |_, _| ());
    println!("{name}: {:.0} us", quick(&mut draw) - empty);
}

/// The marten while it listens and while it passes from one mood to the next.
#[test]
#[ignore]
fn marten_cost() {
    use avatar::{Expression, Mood};
    cost("the marten listening, 52 px", |c, t| {
        c.avatar(4., 4., 52., Mood::Listening, t, 0.5, 0., VIOLET)
    });
    cost("the marten between moods, 52 px", |c, t| {
        let mut face = Expression::default();
        face.add(Mood::Listening, 1. - t);
        face.add(Mood::Thinking, t);
        c.avatar(4., 4., 52., face, t, 0.5, 0., VIOLET)
    });
}
#[test]
#[ignore]
fn moving_cost() {
    for world in [World::Gel, World::Cells, World::Line] {
        let manner = Manner {
            world,
            ..Default::default()
        };
        cost(&format!("4 moving glyphs, 20 px, {world:?}"), |c, t| {
            let set = [
                Moving::PlayPause,
                Moving::Gear,
                Moving::Bell,
                Moving::Search,
            ];
            for (i, mark) in set.into_iter().enumerate() {
                c.moving(mark, t, (i as f32 * 30., 10.), 20., WHITE, manner)
            }
        })
    }
}
#[test]
#[ignore]
fn icons_cost() {
    cost("4 tools at rest, 48 px", |c, _| {
        for i in 0..4 {
            c.suite(i, i as f32 * 56., 4., 48.)
        }
    });
    cost("4 tools held, 48 px", |c, t| {
        for i in 0..4 {
            c.suite_pose(i, i as f32 * 56., 4., 48., 1., t, 1.)
        }
    });
    cost("4 tools while the Dock grows them", |c, t| {
        for i in 0..4 {
            c.suite(i, i as f32 * 70., 2., 40. + 14.3 * t)
        }
    });
    cost("12 glyphs, 20 px", |c, _| {
        let set = [Glyph::Gear, Glyph::Wifi, Glyph::Folder, Glyph::Search];
        for i in 0..12 {
            c.glyph(set[i % 4], i as f32 * 30., 10., 20., WHITE)
        }
    });
    cost("4 skies, 20 px", |c, _| {
        for i in 0..4 {
            c.weather(WeatherSky::ALL[i * 2], i as f32 * 30., 10., 20., 0., 0.)
        }
    });
    cost("4 status signs turning, 16 px", |c, t| {
        for i in 0..4 {
            c.emblem(
                AgentStatus::Working,
                i as f32 * 30.,
                10.,
                16.,
                Some(t),
                false,
            )
        }
    });
    cost("4 provider tiles, 32 px", |c, _| {
        for (i, brand) in [Brand::Claude, Brand::Codex, Brand::GitHub, Brand::Slack]
            .into_iter()
            .enumerate()
        {
            c.brand(brand, i as f32 * 40., 10., 32.)
        }
    });
}
