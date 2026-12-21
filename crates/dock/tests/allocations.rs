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
fn warmed_badges_allocate_nothing() {
    let (renderer, bounds) = headless(2360, 404).unwrap();
    let mut cache = None;
    let mut d = Dock::default();
    let icon = Arc::new(
        renderer
            .snapshot(48., 48., 2., |c| c.brand(Brand::T3Code, 0., 0., 48.))
            .unwrap(),
    );
    let names = [
        "T3 Code with a very long application name",
        "Terminal",
        "Orca",
        "Cursor",
    ];
    let states = [
        AgentStatus::Working,
        AgentStatus::Waiting,
        AgentStatus::Completed,
        AgentStatus::Error,
    ];
    let hosts = [
        AgentHost::T3Code,
        AgentHost::WindowsTerminal,
        AgentHost::Orca,
        AgentHost::DesktopApp,
    ];
    d.agents = states
        .iter()
        .enumerate()
        .map(|(i, state)| AgentSession {
            state: *state,
            host: hosts[i],
            harness: AgentHarness::Cursor,
            ..Default::default()
        })
        .collect();
    d.set_apps(
        names
            .iter()
            .map(|name| Tile {
                id: (*name).into(),
                name: (*name).into(),
                icon: Some(icon.clone()),
                windows: 2,
                ..Default::default()
            })
            .collect(),
    );
    for (i, tile) in d.apps.iter().enumerate() {
        assert!(d.agents[i].matches(&tile.name));
    }
    for material in [Material::PitchObsidian, Material::LightLiquidGlass] {
        let palette = Palette::of(
            Look {
                material,
                ..Default::default()
            },
            false,
        );
        d.update(1., true);
        let mut frame = || {
            d.update(1. / 60., false);
            renderer
                .frame(&mut cache, bounds, 2., |c| d.draw(c, palette, "12:45 PM"))
                .unwrap()
        };
        frame();
        frame();
        CALLS.set(0);
        for _ in 0..30 {
            frame()
        }
        assert_eq!(CALLS.get(), 0);

        // Ambient dirty-rect badge overlay patching must also allocate nothing.
        assert!(d.ambient_badge_only);
        let patch = d.badge_patch().unwrap();
        let mut overlay_cache = None;
        renderer
            .frame_with_overlay(
                &mut overlay_cache,
                bounds,
                2.,
                patch,
                |c| d.draw_badge_base(c, palette, "12:45 PM"),
                |c| d.draw_badge_overlay(c, palette),
            )
            .unwrap();
        CALLS.set(0);
        for _ in 0..30 {
            d.update(1. / 144., false);
            let _ = d.badge_lights();
            assert!(renderer
                .patch_overlay(&mut overlay_cache, bounds, 2., |c| {
                    d.draw_badge_overlay(c, palette)
                })
                .unwrap()
                .is_some());
        }
        assert_eq!(CALLS.get(), 0)
    }
}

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
    d.prefs.dock_details = true;
    // The printed light on the shelf and the light on a glass rim both run.
    d.prefs.interface_style = InterfaceStyle::Dither;
    for style in DockWidgetStyle::ALL {
        d.prefs.dock_widget_style = *style;
        for shape in DockShape::ALL {
            d.prefs.dock_shape = *shape;
            for position in ClockPosition::ALL {
                d.prefs.clock_position = *position;
                d.prefs.material = if *position == ClockPosition::Left {
                    Material::LightLiquidGlass
                } else {
                    Material::PitchObsidian
                };
                d.update(1., true);
                let look = d.prefs.look(SurfaceId::Dock);
                let palette = Palette::for_preferences(look, false, &d.prefs, VIOLET);
                // An icon, then each instrument lit under the pointer: the
                // weather's moving sky, and the Dial's arc round its face.
                for x in [
                    d.center(d.suite_count()),
                    d.utility_anchor(dock::Utility::Weather),
                    d.utility_anchor(dock::Utility::Clock),
                ] {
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
                    assert_eq!(CALLS.get(), 0, "{style:?} {shape:?} {position:?}");
                }
            }
        }
    }
}
