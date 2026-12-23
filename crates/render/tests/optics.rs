use render::*;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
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

#[test]
fn warmed_plates_allocate_nothing_per_frame() {
    let (r, bounds) = headless(600, 100).unwrap();
    let mut cache = None;
    for accent in [Accent::default(), Accent::from_rgb(0xed85b5)] {
        r.set_icon_accent(accent);
        let mut draw = |t: f32| {
            r.frame(&mut cache, bounds, 1., |c| {
                for (i, mark) in [
                    Mark::Dictation([t; 5]),
                    Mark::Ask(t),
                    Mark::Web(320. * t),
                    Mark::Reply(t),
                    Mark::Recording {
                        elapsed: 10. * t,
                        live: true,
                    },
                    Mark::Clip(t),
                    Mark::Ears(Some(t)),
                ]
                .into_iter()
                .enumerate()
                {
                    c.mark(mark, i as f32 * 55., 0., 48.);
                }
                for (i, sky) in WeatherSky::ALL.iter().enumerate() {
                    c.weather(
                        *sky,
                        450. + (i % 4) as f32 * 32.,
                        48. + (i / 4) as f32 * 24.,
                        24.,
                        t,
                        t,
                    );
                }
                c.taskbar_sync(600., 4., 20.);
                c.timepiece(600., 30., 20., None);
                c.timepiece(600., 55., 20., Some(t < 0.5));
                c.clip_mark(480., 20., "0:02", 1., t);
                for i in 0..8 {
                    c.suite_pose(i, i as f32 * 55., 50., 46., t, t, t)
                }
            })
            .unwrap()
        };
        draw(0.5);
        CALLS.set(0);
        for i in 0..60 {
            draw(i as f32 / 60.)
        }
        assert_eq!(CALLS.get(), 0);
    }
}
/// A tool under the pointer and a mark in motion take no memory in any
/// style, and neither does a mark on the first frame it is shown.
#[test]
fn tools_and_moving_marks_allocate_nothing_per_frame() {
    let (r, bounds) = headless(600, 200).unwrap();
    let mut cache = None;
    for (interface_style, world) in [
        (InterfaceStyle::Sable, World::Gel),
        (InterfaceStyle::Dither, World::Cells),
        (InterfaceStyle::Focus, World::Line),
    ] {
        r.set_tools(&Preferences {
            interface_style,
            focus_desktop: true,
            widget_icons: WidgetIcons::Color,
            ..Default::default()
        });
        let how = Manner {
            world,
            ..Default::default()
        };
        let mut draw = |t: f32| {
            r.frame(&mut cache, bounds, 1., |c| {
                for i in 0..11 {
                    c.suite_pose(i, i as f32 * 52., 2., 48., t, t, t)
                }
                for (i, &mark) in Moving::ALL.iter().enumerate() {
                    c.moving(mark, t, (i as f32 * 34., 60.), 20., WHITE, how);
                    c.moving(mark, t, (i as f32 * 34., 90.), 32., WHITE, how)
                }
                for (i, sky) in WeatherSky::ALL.iter().enumerate() {
                    c.weather(*sky, i as f32 * 30., 130., 20., t, t)
                }
                for (i, state) in [
                    AgentStatus::Working,
                    AgentStatus::Waiting,
                    AgentStatus::Completed,
                    AgentStatus::Error,
                ]
                .into_iter()
                .enumerate()
                {
                    c.emblem(state, i as f32 * 30., 160., 16., Some(t), false)
                }
            })
            .unwrap()
        };
        // Once out and back, so every step of a printed tile has been seen.
        for i in 0..=60 {
            draw(i as f32 / 60.)
        }
        CALLS.set(0);
        for i in 0..=60 {
            draw(1. - i as f32 / 60.)
        }
        assert_eq!(CALLS.get(), 0, "{interface_style:?}");
    }
}
#[test]
fn film_frame_prism_and_aperture_hold_their_rest_poses() {
    let (r, _) = headless(128, 128).unwrap();
    for pale in [false, true] {
        let paint = |mark| {
            r.snapshot(64., 64., 2., |c| {
                c.inked(pale, || c.mark(mark, 4., 4., 56.))
            })
            .unwrap()
            .pixels
        };
        let aperture = |elapsed, live| paint(Mark::Recording { elapsed, live });
        assert_eq!(aperture(0., false), aperture(33., false));
        assert_ne!(aperture(0., true), aperture(0.36, true));
        assert_ne!(aperture(1., true), aperture(16., true));
        let film = paint(Mark::Clip(0.));
        assert_eq!(film, paint(Mark::Clip(0.)));
        assert_ne!(film, paint(Mark::Clip(1.)));
        assert_ne!(film, aperture(0., false));
        let badge = |t| {
            r.snapshot(56., 18., 2., |c| {
                c.inked(pale, || c.clip_mark(50., 2., "0:02", 1., t))
            })
            .unwrap()
            .pixels
        };
        assert_eq!(badge(0.), badge(1.));
        assert_ne!(badge(0.), badge(0.5));
    }
}
