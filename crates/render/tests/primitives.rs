//! What every drawing primitive costs once it is warm: no heap, and how long.
//!
//! `cargo test -p render --test primitives -- --ignored --nocapture`
use render::*;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::{Cell, RefCell},
    time::Instant,
};
thread_local! { static CALLS:Cell<usize>=const{Cell::new(0)}; }
struct Counter;
// SAFETY: allocation and deallocation are paired by the same system allocator.
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        CALLS.set(CALLS.get() + 1);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        unsafe { System.dealloc(p, layout) }
    }
}
#[global_allocator]
static HEAP: Counter = Counter;

const STYLES: [InterfaceStyle; 3] = [
    InterfaceStyle::Sable,
    InterfaceStyle::Dither,
    InterfaceStyle::Focus,
];
fn skin(style: InterfaceStyle, material: Material, pattern: DitherPattern) -> Palette {
    let prefs = Preferences {
        interface_style: style,
        print_pattern: pattern,
        ..Default::default()
    };
    let look = Look {
        material,
        ..Default::default()
    };
    Palette::for_preferences(look, true, &prefs, VIOLET)
}
type Scene<'a> = (&'a str, &'a dyn Fn(&Canvas, Palette, f32));

/// Each primitive at the size a widget or a strip would use. `t` runs from
/// nought to one.
fn each(run: impl FnOnce(&[Scene])) {
    let field = RefCell::new(LightField::default());
    let week = [0.4, 0.75, 0.2, 0.9, 0.55, 0.3, 0.1];
    let load: [f32; 48] = std::array::from_fn(|i| 0.5 + 0.4 * (i as f32 * 0.4).sin());
    let (old, new) = ([0.5, 0.25, 0.15, 0.1], [0.2, 0.3, 0.35, 0.15]);
    let area = (10., 10., 300., 120.);
    run(&[
        ("ring gauge 96 px", &|c, p, t| {
            let ring = RingGauge {
                x: 70.,
                y: 70.,
                r: 48.,
                width: 6.,
                value: 0.2 + 0.6 * t,
                done: 0.,
            };
            c.ring_gauge(ring, Some(t * 3.), VIOLET, p)
        }),
        ("ring gauge closing", &|c, p, t| {
            let ring = RingGauge {
                x: 70.,
                y: 70.,
                r: 48.,
                width: 6.,
                value: 1.,
                done: t,
            };
            c.ring_gauge(ring, Some(t), VIOLET, p)
        }),
        ("tick gauge 300 px", &|c, p, t| {
            c.tick_gauge((10., 10., 300., 14.), t, Some(t), VIOLET, p)
        }),
        ("bar gauge, 7 bars", &|c, p, t| {
            let lit = Some((t * 6.) as usize);
            c.bar_gauge((10., 10., 140., 48.), &week, lit, VIOLET, p)
        }),
        ("trace, 48 values", &|c, p, t| {
            c.trace((10., 10., 200., 48.), &load, Some(t), VIOLET, p)
        }),
        ("grain ring 120 px", &|c, p, t| {
            let ring = GrainRing {
                x: 70.,
                y: 70.,
                outer: 60.,
                inner: 32.,
                shares: &new,
                from: Some((&old, t)),
                lit: None,
            };
            c.grain_ring(ring, VIOLET, p)
        }),
        ("dial 120 px", &|c, p, t| {
            let dial = Dial {
                x: 70.,
                y: 70.,
                r: 60.,
                time: 36_000. + t * 60.,
                seconds: true,
            };
            c.dial(dial, VIOLET, p)
        }),
        ("flip digits, 4 turning", &|c, p, t| {
            c.flip("20:00", Some(("19:59", t)), (10., 10.), 56., VIOLET, p)
        }),
        ("sphere 22 px", &|c, p, t| {
            let s = Sphere {
                state: SphereState::Listening,
                from: None,
                level: t,
            };
            c.sphere((10., 10.), 22., s, Some(t * 4.), VIOLET, p)
        }),
        ("sphere 160 px", &|c, p, t| {
            let s = Sphere {
                state: SphereState::Speaking,
                from: Some((SphereState::Thinking, t)),
                level: t,
            };
            c.sphere((10., 10.), 160., s, Some(t * 4.), VIOLET, p)
        }),
        ("light field 300 x 120", &|c, p, t| {
            let at = Some((20. + 260. * t, 60.));
            let mut field = field.borrow_mut();
            field.step((300., 120.), at, 1. / 60., Motion::Full);
            c.light_field(&field, (10., 10.), VIOLET, p)
        }),
        ("success ripple 300 x 120", &|c, p, t| {
            c.success_ripple((40., 70.), area, 14., t, VIOLET, p)
        }),
        ("view change 300 x 120", &|c, p, t| {
            let old = |c: &Canvas| c.text("Now playing", 30., 40., 200., 15., 1, WHITE);
            let new = |c: &Canvas| c.text("Clear until nine", 30., 80., 200., 15., 1, WHITE);
            c.view_change(ViewChange::Theme, area, t, old, new, VIOLET, p)
        }),
        ("passing text", &|c, p, t| {
            let look = (14., 1);
            c.passing_text("Transcribing", (10., 20.), 200., look, Some(t), VIOLET, p)
        }),
        ("lozenge 90 px", &|c, p, t| {
            let l = Lozenge {
                x: 20. + 100. * t,
                y: 20.,
                w: 90.,
                h: 28.,
                r: 10.,
                press: 0.5,
                pull: (400., 0.),
            };
            c.lozenge(l, VIOLET, p)
        }),
        ("sheet 300 x 120", &|c, p, _| {
            c.sheet(20., 20., 300., 120., 18., p, 18.)
        }),
        ("lit figures", &|c, _, t| {
            let change = Scatter {
                from: "19:59",
                t,
                spark: VIOLET,
            };
            c.matrix_text("20:00", 10., 10., 42., WHITE, Some(change))
        }),
    ])
}

/// Every primitive in every style, print and kind of sheet, moving, with no
/// call to the heap after the first pass.
#[test]
fn warm_primitives_allocate_nothing() {
    let (r, bounds) = headless(400, 200).unwrap();
    each(|scenes| {
        for (name, draw) in scenes {
            for style in STYLES {
                for material in [Material::PitchObsidian, Material::LightLiquidGlass] {
                    for &pattern in DitherPattern::ALL {
                        // Only Dither prints, so the rest need one pass.
                        let first = pattern == DitherPattern::ALL[0];
                        if style != InterfaceStyle::Dither && !first {
                            continue;
                        }
                        let p = skin(style, material, pattern);
                        let mut cache = None;
                        let mut film = || {
                            for i in 0..=8 {
                                r.frame(&mut cache, bounds, 1., |c| {
                                    let _print = c.pattern_scope(p.pattern);
                                    c.inked(p.light, || draw(c, p, i as f32 / 8.))
                                })
                                .unwrap()
                            }
                        };
                        film();
                        film();
                        CALLS.set(0);
                        film();
                        let calls = CALLS.get();
                        assert_eq!(calls, 0, "{name} {style:?} {material:?} {pattern:?}")
                    }
                }
            }
        }
    })
}
/// The middle and the slowest twentieth of a frame of each, less what an
/// empty frame costs, on the CPU surface.
#[test]
#[ignore = "Measures"]
fn cost_of_each_primitive() {
    const FRAMES: usize = 120;
    let (r, bounds) = headless(400, 200).unwrap();
    let time = |draw: &dyn Fn(&Canvas, Palette, f32), p: Palette| {
        let mut cache = None;
        let mut times = Vec::with_capacity(FRAMES);
        for n in 0..FRAMES + 20 {
            let start = Instant::now();
            r.frame(&mut cache, bounds, 1., |c| {
                let _print = c.pattern_scope(p.pattern);
                draw(c, p, (n % 60) as f32 / 60.)
            })
            .unwrap();
            if n >= 20 {
                times.push(start.elapsed().as_secs_f64() * 1e3)
            }
        }
        times.sort_by(f64::total_cmp);
        (times[FRAMES / 2], times[FRAMES * 95 / 100])
    };
    println!(
        "{:<26}{:>16}{:>16}{:>16}",
        "ms, middle / p95", "Sable", "Dither", "Focus"
    );
    each(|scenes| {
        for (name, draw) in scenes {
            print!("{name:<26}");
            for style in STYLES {
                let p = skin(style, Material::PureObsidian, DitherPattern::Dots);
                let empty = time(&|_, _, _| {}, p).0;
                let (middle, late) = time(draw, p);
                let own = |v: f64| (v - empty).max(0.);
                print!("{:>16}", format!("{:.2} / {:.2}", own(middle), own(late)))
            }
            println!()
        }
    })
}
