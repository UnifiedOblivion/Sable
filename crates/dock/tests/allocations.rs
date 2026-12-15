use dock::{Dock, Tile};
use render::*;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    sync::Arc,
};

thread_local! { static CALLS:Cell<usize>=const{Cell::new(0)}; }
struct Counter;
// SAFETY: all calls are forwarded unchanged to the system allocator.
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
fn warmed_dock_and_weather_allocate_nothing() {
    let (renderer, bounds) = headless(1180, 202).unwrap();
    let mut cache = None;
    let mut d = Dock::default();
    let icon = Arc::new(
        renderer
            .snapshot(48., 48., 1., |c| c.suite(2, 0., 0., 48.))
            .unwrap(),
    );
    d.set_apps(vec![Tile {
        id: "running".into(),
        name: "An application with a very long name".into(),
        icon: Some(icon),
        windows: 2,
        ..Default::default()
    }]);
    d.prefs.dock_suite = DockSuiteIcons::all(true);
    d.weather = Some((WeatherSky::PartlyCloudy, "72°F".into()));
    for shape in DockShape::ALL {
        d.prefs.dock_shape = *shape;
        for position in ClockPosition::ALL {
            d.prefs.clock_position = *position;
            d.update(1., true);
            let palette = Palette::of(
                Look {
                    material: if *position == ClockPosition::Left {
                        Material::LightLiquidGlass
                    } else {
                        Material::PitchObsidian
                    },
                    ..Default::default()
                },
                false,
            );
            for x in [d.center(d.suite_count()), d.utility_center() - 42.] {
                d.hover = Some(x);
                d.update(1., true);
                let mut draw = || {
                    d.update(1. / 60., false);
                    renderer
                        .frame(&mut cache, bounds, 1., |c| d.draw(c, palette, "12:45 PM"))
                        .unwrap()
                };
                draw();
                draw();
                CALLS.set(0);
                for _ in 0..30 {
                    draw()
                }
                assert_eq!(CALLS.get(), 0, "{shape:?} {position:?}");
            }
        }
    }
}
