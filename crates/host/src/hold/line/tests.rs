use super::*;
use platform_win::accent::Accent;

const DISPLAY: Rect = Rect {
    l: 0,
    t: 0,
    r: 1920,
    b: 1080,
};
const WINDOW: Rect = Rect {
    l: 400,
    t: 140,
    r: 1403,
    b: 811,
};
const NOTCH: i32 = 960;
fn looks() -> [Look; 4] {
    let ramp = Ramp::default();
    [
        Look::of(World::Gel, ramp),
        Look::of(World::Cells, ramp),
        Look::of(World::Line, ramp),
        Look::plain(0x1aebff, 0),
    ]
}
fn plan(look: &Look, s: f32) -> Plan {
    Plan::window(WINDOW, DISPLAY, NOTCH, s, look).unwrap()
}
/// How many pixels of the line are there, and whether the window is clear.
fn ink(plan: &Plan, look: &Look, pose: Pose) -> usize {
    let px = plan.paint(look, pose, plan.at);
    let w = plan.at.w();
    let mut on = 0;
    for (n, p) in px.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (n as i32 % w + plan.at.l, n as i32 / w + plan.at.t);
        let deep = WINDOW.grown(-6);
        if (deep.l..deep.r).contains(&x) && (deep.t..deep.b).contains(&y) {
            assert_eq!(p[3], 0, "it lies on the window at {x} {y}")
        }
        on += usize::from(p[3] > 127)
    }
    on
}

#[test]
fn it_stands_outside_the_window_and_covers_none_of_it() {
    for s in [1., 1.25, 1.5, 1.75, 2.] {
        for look in looks() {
            let p = plan(&look, s);
            assert_eq!(p.at, WINDOW.grown(p.wide()));
            assert!(ink(&p, &look, CLOSED) > ink(&p, &look, OPEN));
            // Its four windows cover all of it, each pixel once, and hold
            // no more than the line needs.
            let strips = p.strips();
            let area = |r: &Rect| (r.w() * r.h()) as usize;
            let all: usize = strips.iter().map(area).sum();
            assert!(all * 4 < 420_000, "{} bytes at {s}", all * 4);
            for (i, a) in strips.iter().enumerate() {
                assert_eq!(a.within(&p.at), *a);
                for b in &strips[i + 1..] {
                    let both = a.within(b);
                    assert!(both.w() <= 0 || both.h() <= 0)
                }
            }
            let whole = p.paint(&look, CLOSED, p.at);
            let lit = |px: &[u8]| px.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).count();
            let apart = |r: &Rect| lit(&p.paint(&look, CLOSED, *r));
            assert_eq!(strips.iter().map(apart).sum::<usize>(), lit(&whole));
        }
    }
    let core = |s| plan(&looks()[0], s).core;
    assert_eq!([1., 1.25, 1.5, 1.75, 2.].map(core), [3, 4, 5, 5, 6]);
}
#[test]
fn a_window_at_the_edge_of_its_display_has_the_line_inside() {
    let look = looks()[0];
    let p = Plan::window(DISPLAY, DISPLAY, NOTCH, 1., &look).unwrap();
    assert_eq!((p.at, p.bend, p.start), (DISPLAY, 0., NOTCH));
    let half = Rect { r: 960, ..DISPLAY };
    let p = Plan::window(half, DISPLAY, NOTCH, 1., &look).unwrap();
    assert_eq!((p.at.l, p.at.r), (0, 965));
    assert!(p.start < 965, "it starts at the corner next to the Notch");
    let none = Rect {
        r: WINDOW.l + 8,
        ..WINDOW
    };
    assert_eq!(Plan::window(none, DISPLAY, NOTCH, 1., &look), None);
}
#[test]
fn it_runs_both_ways_round_and_closes_at_one_moment() {
    let look = looks()[0];
    let p = plan(&look, 1.);
    let sides = |d: f32| {
        let seen = p.seen(Pose::Run(d));
        let long = |i: usize| seen[i].1 - seen[i].0;
        let (left, right) = ([0, 1, 5, 4], [2, 3, 7, 6]);
        [left, right].map(|s| s.map(long).iter().sum::<f32>())
    };
    let mut last = -1;
    for i in 0..=100 {
        let d = i as f32 / 100.;
        let [left, right] = sides(d);
        assert!((left - right).abs() < 0.01, "{left} {right}");
        assert!((left - d * p.way()).abs() < 0.1);
        let ink = ink(&p, &look, Pose::Run(d)) as i32;
        assert!(ink > last, "it goes back at {d}");
        last = ink
    }
    assert_eq!(p.seen(CLOSED), p.seen(Pose::Open(0.)));
    // The stroke is where the line sets off.
    assert_eq!(p.seen(Pose::Stroke(1.)), p.seen(Pose::Run(p.stroke())));
    assert_eq!(p.seen(GONE), p.seen(Pose::Stroke(0.)));
}
/// The law of the sign: closed and let go are told apart by form alone.
#[test]
fn closed_has_no_gap_and_open_has_four_wide_ones() {
    for look in looks() {
        let p = plan(&look, 1.);
        // Around the middle of the band, by its edge of ink.
        let gaps = |pose| {
            let px = p.paint(&look, pose, p.at);
            let (w, h) = (p.at.w(), p.at.h());
            let on = |x: i32, y: i32| px[((y * w + x) * 4 + 3) as usize] > 127;
            let m = p.wide() / 2;
            let top = (0..w).filter(|x| *x > 20 && *x < w - 20 && !on(*x, m));
            let low = (0..w).filter(|x| *x > 20 && *x < w - 20 && !on(*x, h - 1 - m));
            let left = (20..h - 20).filter(|y| !on(m, *y));
            let right = (20..h - 20).filter(|y| !on(w - 1 - m, *y));
            [top.count(), low.count(), left.count(), right.count()]
        };
        assert_eq!(gaps(CLOSED), [0; 4]);
        for (gap, long) in gaps(OPEN).into_iter().zip([1003, 1003, 671, 671]) {
            assert!(gap > long - 2 * 30 && gap < long, "{gap} of {long}")
        }
    }
}
/// Over any colour one of its two tones stands out by three to one, in every
/// style and with every accent.
#[test]
fn it_is_seen_on_every_background() {
    let hues = (0..36).map(|h| Accent {
        hue: h as f32 * 10.,
        ..Default::default()
    });
    let pale = Accent {
        chroma: 0.,
        lightness: 0.95,
        ..Default::default()
    };
    for accent in hues.chain([Default::default(), pale]) {
        for world in [World::Gel, World::Cells, World::Line] {
            let look = Look::of(world, accent.ramp());
            for look in [look, look.asking()] {
                let p = plan(&look, 1.);
                let strip = p.strips()[0];
                let px = p.paint(&look, CLOSED, strip);
                let at = |x: i32, y: i32| {
                    let i = ((y * strip.w() + x) * 4) as usize;
                    u32::from_le_bytes([px[i], px[i + 1], px[i + 2], 0])
                };
                // Down through the line, wherever there is core.
                for x in (30..strip.w() - 30).step_by(7) {
                    let down: Vec<u32> = (0..p.wide()).map(|y| at(x, y)).collect();
                    if down.iter().all(|n| *n == look.edge) {
                        assert!(world == World::Cells);
                        continue;
                    }
                    // Halfway between the brightest and the darkest of them
                    // is the background both stand out from the least.
                    let light = |n: &u32| contrast(*n, 0);
                    let bright = down.iter().map(light).fold(0., f64::max);
                    let dark = down.iter().map(light).fold(f64::MAX, f64::min);
                    let worst = (bright / dark).sqrt();
                    assert!(worst >= 3., "{worst:.2} {accent:?} {world:?}")
                }
            }
        }
    }
}
#[test]
fn a_print_keeps_its_beat() {
    for s in [1., 1.5, 2.] {
        let look = looks()[1];
        for w in 0..9 {
            let window = Rect {
                r: WINDOW.r + w,
                b: WINDOW.b + w,
                ..WINDOW
            };
            let p = Plan::window(window, DISPLAY, NOTCH, s, &look).unwrap();
            let strip = Rect {
                t: p.at.t + p.edge + p.core / 2,
                b: p.at.t + p.edge + p.core / 2 + 1,
                ..p.at
            };
            let px = p.paint(&look, CLOSED, strip);
            let lit = |x: usize| px[x * 4] > 60;
            let (mut runs, mut run, mut gap) = (vec![], 0, 0);
            let first = p.bend as usize + 4;
            for x in first..strip.w() as usize - first {
                if lit(x) {
                    if gap > 0 {
                        assert!(gap <= p.pitch() as usize, "a gap of {gap} at {x}");
                        runs.push(run);
                        (gap, run) = (0, 0)
                    }
                    run += 1
                } else {
                    gap += 1
                }
            }
            // All are alike but the one where both ways meet.
            let odd = runs[1..].iter().filter(|r| **r != p.core as usize);
            let odd: Vec<_> = odd.collect();
            assert!(odd.len() <= 1, "{odd:?} at {s}");
            assert!(odd.iter().all(|r| **r < 2 * p.pitch() as usize));
        }
    }
}

/// What a person sees: every form in every style, on what it may lie on.
#[test]
#[ignore = "Draws pictures into SABLE_REVIEW"]
fn review_line() {
    let folder = std::env::var("SABLE_REVIEW").expect("SABLE_REVIEW names a folder");
    let names = ["sable", "dither", "focus", "contrast"];
    for (look, name) in looks().iter().zip(names) {
        for s in [1., 1.5, 2.] {
            let unit = |v: i32| (v as f32 * s) as i32;
            let (cw, ch) = (unit(300), unit(200));
            let (w, h) = (cw * 5, ch * 4);
            let mut out = vec![0u8; (w * h * 4) as usize];
            for row in 0..4 {
                for col in 0..5 {
                    let cell = Rect {
                        l: col * cw,
                        t: row * ch,
                        r: (col + 1) * cw,
                        b: (row + 1) * ch,
                    };
                    let window = Rect {
                        l: cell.l + unit(30),
                        t: cell.t + unit(26),
                        r: cell.r - unit(30),
                        b: cell.b - unit(26),
                    };
                    let button = Rect {
                        l: window.l + unit(24),
                        t: window.b - unit(50),
                        r: window.l + unit(108),
                        b: window.b - unit(22),
                    };
                    for y in cell.t..cell.b {
                        for x in cell.l..cell.r {
                            let inside =
                                |r: &Rect| (r.l..r.r).contains(&x) && (r.t..r.b).contains(&y);
                            let photo = |x: i32, y: i32| {
                                let (x, y) = (x as f32 / s, y as f32 / s);
                                let v = |a: f32| ((a.sin() * 0.5 + 0.5) * 255.) as u32;
                                v(x / 17. + y / 31.) << 16
                                    | v(y / 13. - x / 41.) << 8
                                    | v((x + y) / 23.)
                            };
                            let (paper, desk) = match row {
                                0 => (0xfbfbfc, 0xd9dde6),
                                1 => (0x808080, 0x707070),
                                2 => (0x17171a, 0x000000),
                                _ => (photo(x, y), photo(y, x)),
                            };
                            let n = if inside(&button) && col > 2 {
                                mix(paper, if row == 2 { 0xffffff } else { 0 }, 0.12)
                            } else if inside(&window) {
                                paper
                            } else {
                                desk
                            };
                            let i = ((y * w + x) * 4) as usize;
                            out[i..i + 4].copy_from_slice(&(n | 0xff << 24).to_le_bytes())
                        }
                    }
                    let mut lay = |p: &Plan, look: &Look, pose| lay(&mut out, w, p, look, pose);
                    let p = Plan::window(window, cell, (cell.l + cell.r) / 2, s, look).unwrap();
                    let pose =
                        [Pose::Stroke(1.), Pose::Run(0.46), CLOSED, OPEN, OPEN][col as usize];
                    lay(&p, look, pose);
                    if col == 2 || col == 4 {
                        let look = if col == 4 { look.asking() } else { *look };
                        let ring = Plan::control(button, cell, s, &look).unwrap();
                        lay(&ring, &look, if col == 4 { OPEN } else { CLOSED })
                    }
                }
            }
            save(&folder, &format!("line-{name}-{s}.png"), (w, h), out)
        }
    }
}
/// Lay the line over a picture that is `wide`.
fn lay(out: &mut [u8], wide: i32, p: &Plan, look: &Look, pose: Pose) {
    let px = p.paint(look, pose, p.at);
    for (n, c) in px.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (n as i32 % p.at.w() + p.at.l, n as i32 / p.at.w() + p.at.t);
        let i = ((y * wide + x) * 4) as usize;
        for k in 0..3 {
            let under = out[i + k] as u32 * (255 - c[3] as u32) / 255;
            out[i + k] = (under + c[k] as u32).min(255) as u8
        }
    }
}
fn save(folder: &str, name: &str, (w, h): (i32, i32), pixels: Vec<u8>) {
    let (width, height) = (w as u32, h as u32);
    let image = render::Image {
        width,
        height,
        pixels,
    };
    let path = std::path::Path::new(folder).join(name);
    std::fs::write(path, crate::encode_png(&image).unwrap()).unwrap()
}
/// The movements, as the compositor is told of them: the line closes, opens
/// at a touch, closes again and runs home. Seven moments of each.
#[test]
#[ignore = "Draws pictures into SABLE_REVIEW"]
fn review_line_moves() {
    use super::super::sheet::Curve;
    let folder = std::env::var("SABLE_REVIEW").expect("SABLE_REVIEW names a folder");
    const TIMES: [f32; 7] = [0., 25., 60., 110., 180., 280., 420.];
    for (look, name) in looks().iter().zip(["sable", "dither", "focus", "contrast"]) {
        let (cw, ch) = (300, 200);
        let (w, h) = (cw * TIMES.len() as i32, ch * 4);
        let desk = |n: i32| {
            if n / ch % 2 == 0 {
                0xd9dde6u32
            } else {
                0x2a2d3a
            }
        };
        let mut out: Vec<u8> = (0..w * h)
            .flat_map(|n| (desk(n / w) | 0xff << 24).to_le_bytes())
            .collect();
        for row in 0..4 {
            for (col, t) in TIMES.iter().enumerate() {
                let (l, t0) = (col as i32 * cw, row * ch);
                let cell = Rect {
                    l,
                    t: t0,
                    r: l + cw,
                    b: t0 + ch,
                };
                let window = cell.grown(-28);
                for y in window.t..window.b {
                    for x in window.l..window.r {
                        let i = ((y * w + x) * 4) as usize;
                        out[i..i + 3].fill(if row % 2 == 0 { 0xfa } else { 0x18 })
                    }
                }
                let p = Plan::window(window, cell, l + cw / 2, 1., look).unwrap();
                let pose = match row {
                    0 => Pose::Run(Curve::Out.at(t / 420.)),
                    1 => Pose::Open(Curve::Out.at(t / 240.)),
                    2 => Pose::Open(1. - Curve::Out.at(t / 240.)),
                    _ => Pose::Run(1. - Curve::Soft.at(t / 320.)),
                };
                lay(&mut out, w, &p, look, pose)
            }
        }
        save(&folder, &format!("moves-{name}.png"), (w, h), out)
    }
}
