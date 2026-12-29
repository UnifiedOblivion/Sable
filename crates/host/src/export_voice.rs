//! Synthetic review cases use the same Direct2D and embedded Atelier code paths.
use super::*;
use serde_json::json;
use std::{fs, path::Path};
use voice::{
    context::{ScreenContext, ScreenContextState},
    live_stream::Stabilizer,
};

fn demo(c: &render::Canvas, p: Palette, light: bool, col: usize) {
    let ask = light && col == 1;
    let mut screen = ScreenContext {
        state: ScreenContextState::Active,
        app: "VS Code".into(),
        terms: vec!["OpenRouter".into(), "useEffect".into()],
        ..Default::default()
    };
    let (early, late) = if col == 0 {
        (
            "um connect open router to the use effect hook comma then check the latest",
            "um connect open router to the use effect hook comma then check the updated response",
        )
    } else if ask {
        screen.app = "Chrome".into();
        screen.snippet = "The release changes the defaults for response caching.".into();
        (
            "summarize the release notes on this page and find a",
            "summarize the release notes on this page and find related coverage",
        )
    } else {
        screen = ScreenContext {
            state: ScreenContextState::Protected,
            ..Default::default()
        };
        (
            "send the revised timeline to the design team comma and include",
            "send the revised timeline to the design team comma with the new dates",
        )
    };
    let mut flow = Stabilizer::default();
    flow.update(early, CleanupStyle::Clean, &screen);
    let frame = flow.update(late, CleanupStyle::Clean, &screen);
    let mut island = Island {
        state: State::Active,
        mood: avatar::Mood::Listening,
        asking: ask,
        hands_free: !light && col == 0,
        engine_label: if col == 0 { "Whisper" } else { "Cloud" },
        live_preview: Some(island::LivePreview {
            label: if ask { "Web Ask" } else { "Live dictation" }.into(),
            style: "Clean".into(),
            text: frame.committed,
            interim: frame.tentative,
            streaming: true,
        }),
        context_badge: screen.badge(),
        preview_edits: frame.edits,
        preview_fresh: frame.fresh,
        energy: Some(0.16),
        spectrum: Some(std::array::from_fn(|i| {
            (0.45 + 0.34 * (i as f32 * 0.63).sin()) * (1. - i as f32 / 62.)
        })),
        elapsed: 13.,
        ..Default::default()
    };
    island.update(1., true);
    for _ in 0..15 {
        island.update(0.016, false);
    }
    island.edit_age = 0.114;
    c.local(20. + 540. * col as f32, 57., 1., || island.draw(c, p));
}

const ROW_HEIGHT: f32 = 283.;

fn row(c: &render::Canvas, light: bool) {
    let material = if light {
        Material::LightLiquidGlass
    } else {
        Material::PitchObsidian
    };
    let p = Palette::of(
        Look {
            material,
            ..Default::default()
        },
        false,
    );
    let (a, b) = if light {
        (0xb0bfd8, 0xede6fe)
    } else {
        (0x191d32, 0x0d0b17)
    };
    c.linear(
        0.,
        0.,
        1080.,
        ROW_HEIGHT,
        0.,
        false,
        &[(0., a, 1.), (1., b, 1.)],
    );
    c.glow(890., 138., 430., 210., 0x8969f5, 0.13);
    let (title, caption) = if light {
        (
            "Light Liquid Glass",
            "Local dictation and Web Ask with full context",
        )
    } else {
        ("Pitch Obsidian", "Local and protected cloud dictation")
    };
    c.text(title, 34., 26., 310., 15., 1, p.ink());
    c.text_right(caption, 535., 26., 510., 12., 1, p.ink());
    for col in 0..2 {
        demo(c, p, light, col);
    }
}

#[test]
#[ignore = "Uses Windows OCR on a synthetic Direct2D image, without screen capture"]
fn selected_text_is_local_spelling_context() {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe {
                CoUninitialize();
            }
        }
    }
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
    }
    let _apartment = Apartment;
    let renderer = render::Renderer::new().unwrap();
    let sample = renderer
        .snapshot(510., 96., 1., |c| {
            c.fill(0., 0., 510., 96., 0., 0xffffff, 1.);
            c.text("ElevenLabs", 28., 48., 460., 42., 1, 0x141414);
        })
        .unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    capture::ocr::start(sample, move |r| tx.send(r).unwrap())
        .unwrap()
        .join()
        .unwrap();
    let text = rx.recv().unwrap().unwrap();
    let ctx = ScreenContext::from_local_ocr(&text);
    assert!(ctx.prompt().is_empty() && ctx.crop.is_none());
    assert_eq!(
        voice::cleanup::correct_terms("11 labs", &ctx.terms),
        "ElevenLabs",
        "Windows read {text:?}"
    );
}

/// Check the final pixels, including the highlight, selection and all glass
/// layers. A palette check alone misses glare composited underneath the type.
#[test]
fn glass_search_contrast() {
    for interface_style in [InterfaceStyle::Sable, InterfaceStyle::Dither] {
        check_search_ink(Preferences {
            interface_style,
            ..Default::default()
        });
    }
}

#[test]
fn focus_search_contrast() {
    for &focus_tone in FocusTone::ALL {
        check_search_ink(Preferences {
            interface_style: InterfaceStyle::Focus,
            focus_tone,
            focus_edges: FocusEdges::Crisp,
            ..Default::default()
        });
    }
}

#[cfg(test)]
fn check_search_ink(prefs: Preferences) {
    let (renderer, _) = render::headless(1480, 480).unwrap();
    let mut failures = vec![];
    let mut search = Launcher::new(false);
    search.prefs = prefs;
    search.preview = false;
    search.set("display");
    search.show_menu(None);
    search.update(1., true);
    for material in [
        Material::LiquidGlass,
        Material::LightLiquidGlass,
        Material::DarkLiquidGlass,
    ] {
        // In increased contrast, exercise the most difficult desktop for each ink.
        let worst = if material.spec().light {
            0x000000
        } else {
            0xffffff
        };
        for (intensity, frost, backdrop, firm) in [
            (0.62, 0.3, 0x87799f, false),
            (0.9, 0.1, 0x87799f, false),
            (0.3, 0.82, 0x87799f, false),
            (0.62, 0.3, worst, false),
            (1., 0., worst, true),
        ] {
            search.prefs.increase_contrast = firm;
            let palette = Palette::for_preferences(
                Look {
                    material,
                    glass_intensity: intensity,
                    frost,
                    ..Default::default()
                },
                true,
                &search.prefs,
                search.prefs.accent.ramp().live,
            );
            let previous = menu::SKIN.replace(palette.lifted());
            let panel = renderer.snapshot(740., 240., 2., |c| search.draw(c, palette));
            menu::SKIN.set(previous);
            let panel = panel.unwrap();
            // The desktop as the compositor leaves it under this glass.
            let backdrop = palette.seen(backdrop);
            let still = renderer
                .snapshot(740., 240., 2., |c| {
                    c.fill(0., 0., 740., 240., 0., backdrop, 1.);
                    c.image(&panel, 0., 0., 740., 240.)
                })
                .unwrap();
            // Sample inside each run, avoiding the caret and the rounded edges.
            // Ignore outliers at both ends to exclude isolated subpixel fringes.
            for (label, x, y, w, h) in [
                ("query", 80, 41, 63, 20),
                ("best match", 108, 108, 58, 20),
                ("description", 106, 133, 96, 14),
                ("heading", 46, 174, 96, 14),
                ("name", 106, 206, 64, 14),
                ("match", 176, 206, 44, 14),
                ("menu title", 421, 105, 38, 14),
                ("actions", 450, 137, 114, 16),
            ] {
                let mut values = Vec::new();
                for row in 2 * y..2 * (y + h) {
                    for col in 2 * x..2 * (x + w) {
                        let start = (row * still.width as usize + col) * 4;
                        let bgra = &still.pixels[start..start + 4];
                        values.push(platform_win::accent::luminance(u32::from_le_bytes([
                            bgra[0], bgra[1], bgra[2], 0,
                        ])));
                    }
                }
                values.sort_unstable_by(f64::total_cmp);
                let cut = values.len() / 100;
                let ratio = (values[values.len() - 1 - cut] + 0.05) / (values[cut] + 0.05);
                if ratio < 4.5 {
                    failures.push(format!(
                        "{:?} {:?} {material:?} transparency {intensity} {label} contrast {ratio:.2}",
                        search.prefs.interface_style, search.prefs.focus_tone
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join(", "));
}

/// The actual native menu, launcher and dock on a fixed, synthetic desktop.
/// Keep the rendering comparison independent of personal pins and search history.
fn desktop_surfaces(app: &App, dir: &Path) -> AnyResult<()> {
    use render::Material::*;
    // Render the hairlines at actual display scales, before compositing.
    for (theme, name, scale, firm) in [
        (PureObsidian, "dark", 2., false),
        (LiquidGlass, "glass", 2., false),
        (DarkLiquidGlass, "dark-glass", 2., false),
        (LightLiquidGlass, "light", 2., false),
        (LightLiquidGlass, "light-100", 1., false),
        (DarkLiquidGlass, "dark-glass-125", 1.25, false),
        (LiquidGlass, "glass-contrast-125", 1.25, true),
        (LightLiquidGlass, "light-contrast-100", 1., true),
        (Graphite, "focus-slate", 1.25, false),
        (DarkLiquidGlass, "focus-glass", 1.25, false),
        (LightLiquidGlass, "focus-sand", 1., false),
        (DarkLiquidGlass, "focus-contrast", 1., true),
        (DarkLiquidGlass, "focus-settings", 1.25, false),
        (LightLiquidGlass, "focus-files", 1., false),
        (PureObsidian, "focus-clock", 1.5, false),
        (DarkLiquidGlass, "focus-calculator", 1.25, false),
        (PureObsidian, "focus-types", 1.5, false),
        (PureObsidian, "focus-shelf", 1.25, false),
        (PureObsidian, "classic", 1.25, false),
    ] {
        let mut search = Launcher::new(false);
        search.preview = false;
        search.set("display");
        match name {
            "focus-clock" => search.set("12pm New York in London"),
            "focus-calculator" => search.set("18% of 249"),
            "focus-types" | "focus-shelf" => {
                use search::ShelfType;
                // Exercise the same artifact/child lookup and image geometry as a saved capture.
                let mut store = artifacts::Store::open(&dir.join("sample-shelf"), |_, _| Ok(()))?;
                let now = artifacts::now_ms();
                for item in [
                    json!({"id":9,"at":now,"kind":"Shot","title":"Studio poster","w":842,"h":420}),
                    json!({"id":10,"at":now,"kind":"Text","title":"Poster copy","parent":9,"text":"After the last light"}),
                    json!({"id":8,"at":now,"kind":"Transcript","title":"Ideas for the first release"}),
                    json!({"id":6,"at":now,"kind":"Note","title":"Time zones for the team"}),
                ] {
                    store.insert(serde_json::from_value(item)?);
                }
                search.shelf.store = Some(store);
                search.index_artifacts();
                search.set("");
                search.choose_category(SearchCategory::Shelf);
                if name == "focus-types" {
                    search.show_filters()
                } else {
                    search.choose_filter(SearchCategory::Shelf, Some(ShelfType::Image));
                    search.set("after the last light");
                    search.preview = true;
                    let shot = app.renderer.snapshot(842., 420., 1., |c| {
                        c.linear(
                            0.,
                            0.,
                            842.,
                            420.,
                            22.,
                            false,
                            &[(0., 0x101024, 1.), (0.74, 0x523351, 1.), (1., 0xe08b6f, 1.)],
                        );
                        c.glow(690., 390., 540., 150., 0xff885e, 0.64);
                        c.dot(677., 304., 40., 0xffecd7, 1.);
                        c.text("After the", 57., 142., 605., 67., 2, 0xfff7ed);
                        c.text("last light", 57., 216., 605., 67., 2, 0xfff7ed);
                    })?;
                    search.shelf.preview = Some((9, std::sync::Arc::new(shot)));
                }
            }
            "focus-settings" => search.choose_category(SearchCategory::Settings),
            "focus-files" => search.choose_category(SearchCategory::Files),
            _ => search.show_menu(None),
        }
        search.update(1., true);
        let mut desk = Dock::default();
        desk.prefs.dock_suite = render::DockSuiteIcons::all(true);
        desk.prefs.dock_shape = if theme == PureObsidian {
            render::DockShape::Nook
        } else {
            render::DockShape::Pill
        };
        desk.prefs.dock_details = true;
        desk.prefs.dock_widget_style = match name {
            "focus-settings" => DockWidgetStyle::Separate,
            "focus-files" => DockWidgetStyle::Compact,
            _ => DockWidgetStyle::Integrated,
        };
        desk.short_date = "Thu 17".into();
        desk.weather = Some((render::WeatherSky::PartlyCloudy, "72°F".into()));
        desk.update(1., true);
        desk.pointer(desk.center(1), dock::FLOOR - 26.);
        desk.update(1., true);
        let prefs = Preferences {
            interface_style: if name.starts_with("focus-") {
                InterfaceStyle::Focus
            } else {
                InterfaceStyle::Sable
            },
            focus_tone: if theme == LightLiquidGlass {
                FocusTone::Sand
            } else {
                FocusTone::Slate
            },
            increase_contrast: firm,
            ..Default::default()
        };
        let palette = Palette::for_preferences(
            render::Look {
                material: theme,
                ..Default::default()
            },
            true,
            &prefs,
            prefs.accent.ramp().live,
        );
        search.prefs = prefs;
        if name == "classic" {
            search.prefs.search_layout = SearchLayout::Classic;
        }
        let previous = menu::SKIN.replace(palette.lifted());
        let w = if search.preview { 1080. } else { 864. };
        // Native glass clears the shadow under its own window. Draw the
        // desktop separately, just as Windows composites the two layers.
        let surfaces = app.renderer.snapshot(w, 712., scale, |c| {
            c.local((w - search.width()) * 0.5 - 20., 22., 1., || {
                search.draw(c, palette)
            });
            c.local(
                (w - dock::WIDTH) * 0.5,
                712. - dock::FLOOR - if theme == PureObsidian { 0. } else { 12. },
                1.,
                || desk.draw(c, palette, "9:41 AM"),
            )
        })?;
        menu::SKIN.set(previous);
        let still = app.renderer.snapshot(w, 712., scale, |c| {
            c.linear(
                0.,
                0.,
                w,
                712.,
                0.,
                false,
                &[
                    (0., 0x34326f, 1.),
                    (0.58, 0xb792b8, 1.),
                    (0.85, 0x675b98, 1.),
                    (1., 0x303562, 1.),
                ],
            );
            c.glow(750., 438., 360., 200., 0xffb27d, 0.6);
            c.image(&surfaces, 0., 0., w, 712.)
        })?;
        fs::write(
            dir.join(format!("native-{name}.png")),
            encode_png(&still).ok_or("Native preview failed")?,
        )?;
    }
    Ok(())
}
/// Real hit regions and artwork in both views of the same synthetic session.
fn hub_views(app: &App, dir: &Path) -> AnyResult<()> {
    let prefs = Preferences {
        interface_style: InterfaceStyle::Focus,
        ..Default::default()
    };
    let still = app.renderer.snapshot(1000., 532., 1.5, |c| {
        c.linear(
            0.,
            0.,
            1000.,
            532.,
            0.,
            false,
            &[(0., 0x333947, 1.), (1., 0x464360, 1.)],
        );
        for (i, material) in [
            Material::PureObsidian,
            Material::LightLiquidGlass,
            Material::DarkLiquidGlass,
            Material::Graphite,
        ]
        .into_iter()
        .enumerate()
        {
            let mut hub = Island {
                state: State::Expanded,
                engine_label: "Local",
                style_label: "Default",
                controls: vec![
                    (9, "Volume".into(), "42%".into()),
                    (3, "Brightness".into(), "61%".into()),
                    (2, "Dark mode".into(), "On".into()),
                ],
                prefer_shortcuts: i == 1,
                ..Default::default()
            };
            if i < 2 {
                hub.set_player(island::Player {
                    title: "Evening Walk".into(),
                    artist: "Sable Sound Sessions".into(),
                    rate: 1.,
                    duration: 232.,
                    position: 91.,
                    buttons: [true; 3],
                    seek: true,
                    ..Default::default()
                });
            } else if i == 3 {
                hub.hub = [
                    HubAction::Circle,
                    HubAction::ReadText,
                    HubAction::Tray,
                    HubAction::Agents,
                ]
                .map(island::HubTile::tool)
                .into();
            }
            let palette = Palette::for_preferences(
                Look {
                    material,
                    ..Default::default()
                },
                true,
                &prefs,
                prefs.accent.ramp().live,
            );
            hub.update(1., true);
            c.local(500. * (i % 2) as f32, 266. * (i / 2) as f32, 1., || {
                hub.draw(c, palette)
            });
        }
    })?;
    fs::write(
        dir.join("hub-views.png"),
        encode_png(&still).ok_or("Hub preview failed")?,
    )?;
    Ok(())
}
fn customization_menus(app: &App, dir: &Path) -> AnyResult<()> {
    let prefs = Preferences {
        interface_style: InterfaceStyle::Focus,
        show_weather: true,
        show_clock: true,
        dock_widget_style: DockWidgetStyle::Separate,
        ..Default::default()
    };
    let still = app.renderer.snapshot(700., 430., 1.5, |c| {
        c.linear(
            0.,
            0.,
            700.,
            430.,
            0.,
            false,
            &[(0., 0x333947, 1.), (1., 0x464360, 1.)],
        );
        for (x, material, items, row) in [
            (
                30.,
                Material::DarkLiquidGlass,
                menu::hub_shortcut_items(&prefs.hub_items, 1),
                4,
            ),
            (
                366.,
                Material::LightLiquidGlass,
                menu::utility_items(&prefs),
                6,
            ),
        ] {
            let hue = prefs.accent.ramp().live;
            let palette = Palette::for_preferences(
                Look {
                    material,
                    ..Default::default()
                },
                true,
                &prefs,
                hue,
            );
            let old = menu::SKIN.replace(palette.lifted());
            let mut m = menu::Menu::new(items, Some(menu::CHROME), 0);
            m.x = x;
            m.y = (430. - m.height()) / 2.;
            m.navigate(row);
            m.update(1., true);
            m.draw_accent(c, hue);
            menu::SKIN.set(old);
        }
    })?;
    fs::write(
        dir.join("customize.png"),
        encode_png(&still).ok_or("Menu preview failed")?,
    )?;
    Ok(())
}
/// Synthetic local data only. Exercise the same geometry as the live clock,
/// hover cards and countdown without setting an alarm or querying weather.
fn instruments_review(app: &App, dir: &Path) -> AnyResult<()> {
    let prefs = Preferences {
        show_weather: true,
        show_clock: true,
        dock_details: true,
        notch_clock: true,
        notch_date: true,
        notch_weather: NotchWeather::Temperature,
        notch_sky: true,
        notch_temp: true,
        dock_suite: DockSuiteIcons::all(true),
        interface_style: InterfaceStyle::Focus,
        ..Default::default()
    };
    let hue = prefs.accent.ramp().live;
    let date = windows::Win32::Foundation::SYSTEMTIME {
        wYear: 2026,
        wMonth: 12,
        wDay: 17,
        wDayOfWeek: 4,
        wHour: 9,
        wMinute: 41,
        ..Default::default()
    };
    for (mode, material) in [
        ("dark", Material::DarkLiquidGlass),
        ("light", Material::LightLiquidGlass),
        ("black", Material::PureObsidian),
    ] {
        let skin = Palette::for_preferences(
            Look {
                material,
                ..Default::default()
            },
            true,
            &prefs,
            hue,
        );
        let old = menu::SKIN.replace(skin.lifted());
        let still = app.renderer.snapshot(860., 684., 1.5, |c| {
            let sample = weather::WeatherReading::sample();
            let blank = widgets::Blank::default();
            let sources = widgets::Sources {
                weather: Some(&sample),
                ..blank.sources(&prefs, date)
            };
            let mut clock = menu::Card::of(WidgetKind::Calendar, &sources, (0, 0));
            let mut forecast = menu::Card::of(WidgetKind::Weather, &sources, (0, 0));
            for (x, card) in [(100., &mut clock), (456., &mut forecast)] {
                card.x = x;
                card.y = 24.;
                card.reveal = Spring::new(1.);
                card.draw(c, hue);
            }
            for (i, style) in DockWidgetStyle::ALL.iter().enumerate() {
                let mut desk = Dock::default();
                desk.prefs = prefs.clone();
                desk.prefs.dock_widget_style = *style;
                desk.short_date = "Thu 17".into();
                desk.weather = Some((WeatherSky::PartlyCloudy, "72°F".into()));
                desk.update(1., true);
                if i == 1 || i == 3 {
                    let target = if i == 1 {
                        WidgetKind::Weather
                    } else {
                        WidgetKind::Clock
                    };
                    desk.pointer(desk.utility_anchor(target), dock::FLOOR - 26.);
                    desk.update(1., true);
                }
                c.local(
                    278. - dock::WIDTH / 2.,
                    356. + i as f32 * 98. - dock::FLOOR,
                    1.,
                    || desk.draw(c, skin, "9:41 AM"),
                );
                let mut hub = Island {
                    rest_width: 132.,
                    style: NotchStyle::FloatingPill,
                    readout: island::Readout {
                        time: "9:41 AM".into(),
                        date: if i == 1 {
                            "Thu 17".into()
                        } else {
                            String::new()
                        },
                        sky: (i != 0).then_some(WeatherSky::PartlyCloudy),
                        temp: if i != 0 {
                            "72°F".into()
                        } else {
                            String::new()
                        },
                        order: NotchPart::DEFAULTS,
                        countdown: if i >= 2 {
                            Some(island::Countdown {
                                id: 1,
                                seconds: if i == 2 { 833 } else { 3723 },
                                total: if i == 2 { 1500 } else { 7200 },
                            })
                        } else {
                            None
                        },
                        matrix: false,
                    },
                    ..Default::default()
                };
                if i == 3 {
                    hub.playing = true;
                    hub.side_ears = true;
                    hub.hover.target = Some(island::Control::StopTimer(1))
                }
                hub.update(1., true);
                c.local(444., 300. + i as f32 * 98., 1., || hub.draw(c, skin));
            }
        })?;
        menu::SKIN.set(old);
        let sheet = app.renderer.snapshot(860., 684., 1.5, |c| {
            c.linear(
                0.,
                0.,
                860.,
                684.,
                0.,
                false,
                &[(0., 0x403e54, 1.), (0.55, 0x82778c, 1.), (1., 0x283648, 1.)],
            );
            c.image(&still, 0., 0., 860., 684.);
        })?;
        fs::write(
            dir.join(format!("instruments-{mode}.png")),
            encode_png(&sheet).ok_or("Instrument preview failed")?,
        )?;
    }
    for (tab, section, name) in [
        (2, "notch_order", "notch"),
        (1, "dock_widget_hover", "dock"),
        (1, "dock_widget_delay_ms", "weather"),
        (10, "timer", "timer"),
    ] {
        let mut state = app.settings_state();
        let config = &mut state["state"]["preferences"];
        for field in [
            "notch_clock",
            "notch_date",
            "show_weather",
            "show_clock",
            "notch_timer",
        ] {
            config[field] = true.into();
        }
        config["notch_weather"] = "Temperature".into();
        config["notch_sky"] = true.into();
        config["notch_temp"] = true.into();
        config["interface_style"] = "Focus".into();
        config["settings_theme"] = "Dark".into();
        config["preview_layout"] = "Expanded".into();
        config["dock_widget_style"] = "Dial".into();
        config["dock_suite"] = json!(prefs.dock_suite);
        state["state"]["weather"] = json!({"city":"New York","sky":"PartlyCloudy","c":22.,"metrics":weather::WeatherReading::sample().details(&prefs).into_iter().skip(1).collect::<Vec<_>>()});
        if tab == 10 {
            state["state"]["notebook"] = json!([{"id":1,"timer_ms":1500000,"body":"Reading","due":artifacts::now_ms()+832000,"alarm":true,"done":false}]);
        }
        export_taskbar::capture_settings(
            dir,
            state,
            json!({"assets":{"icons":{}}}),
            "--studio-review",
            json!({"tab":tab,"capture":true,"section":section}),
        )?;
        fs::copy(
            dir.join(format!(
                "phase15_settings_{}.png",
                webview_settings::PAGES[tab]
            )),
            dir.join(format!("settings-{name}.png")),
        )?;
    }
    Ok(())
}
fn activity_review(app: &App, dir: &Path) -> AnyResult<()> {
    // Fixed, synthetic weeks spanning a year boundary. No local counts or recordings.
    for (name, theme, units, expanded) in [
        ("empty", "Dark", "Us", false),
        ("overview", "Dark", "Us", false),
        ("week", "Dark", "Us", true),
        ("light", "Light", "Metric", true),
    ] {
        let mut state = app.settings_state();
        let prefs = &mut state["state"]["preferences"];
        prefs["interface_style"] = "Focus".into();
        prefs["settings_theme"] = theme.into();
        prefs["measurement_system"] = units.into();
        let days = if name == "empty" {
            json!({})
        } else {
            json!({
                "2026-12-21":4218, "2026-12-25":112, "2026-12-27":625, "2026-12-28":830,
                "2026-12-29":1440, "2026-12-31":350, "2027-01-01":987
            })
        };
        state["state"]["activity"] =
            json!({"today":"2027-01-01","days":days,"sessionOnly":false,"unsaved":false});
        export_taskbar::capture_settings(
            dir,
            state,
            json!({"assets":{"icons":{}}}),
            "--studio-review",
            json!({"tab":dictations::PAGE,"capture":true,"overview":true,"section":if expanded {"activity_week"} else {"dictation_activity"}}),
        )?;
        fs::copy(
            dir.join(format!(
                "phase15_settings_{}.png",
                webview_settings::PAGES[dictations::PAGE]
            )),
            dir.join(format!("activity-{name}.png")),
        )?;
    }
    Ok(())
}

fn reader_review(app: &App, dir: &Path) -> AnyResult<()> {
    use platform_win::preferences::{PreviewLight, PreviewRows};
    let mut state = app.settings_state();
    let now = artifacts::now_ms();
    let rows=[
        (6,6,"How can I photograph the blue hour by the water?", "Start about **20 minutes after sunset**. Look for a stretch of still water where the sky is a little brighter than the shore.\n\n**Frame the reflection**\nKeep the horizon near the upper third and leave room for the last light on the water. A pier or a line of reeds gives the eye a place to land.\n\n**Try a long exposure**\nWith a tripod, start at `ISO 100`, `f/8` and `2 seconds`. Check the highlights, then double the exposure if the shadows need more detail.",true,None),
        (5,29,"Could I use the same lens?","Yes. A 35 mm lens gives you enough room for the skyline and its reflection.",false,Some(4)),
        (4,53,"What should I pack for the coast?","Take a compact tripod, a lens cloth and a spare battery. Leave the second body at home.",false,None),
        (3,1460,"A walk through the old town","Start at the sundial, follow the canal and turn onto Willow Street.",true,None),
        (2,1590,"Ideas for a photo series","Try five images of the same place from early morning to twilight.",false,None),
        (1,2987,"When does the gallery open?","The gallery opens at ten on Saturdays.",false,None)
    ];
    state["proof_turns"]=json!(rows.iter().map(|(id,age,q,a,s,parent)|json!({
        "id":id,"at":now-(*age as u64)*60_000,"question":q,"answer":a,"starred":s,"parent":parent,"partial":false})).collect::<Vec<_>>());
    let icon = app
        .renderer
        .snapshot(128., 128., 1., |c| c.suite(2, 5., 4., 118.))?;
    state["state"]["dock_pins"] = json!([{"id":"sample","name":"Sable Search","windows":1}]);
    for (tab, section, name, theme) in [
        (12, "memory", "memory", "Dark"),
        (12, "memory_edit", "editor", "Light"),
        (1, "preview_switch", "switch", "Dark"),
        (11, "answers", "history", "Dark"),
        (11, "answers", "paper", "Light"),
        (3, "preview_light", "preview", "Dark"),
        (3, "search_file_details", "files", "Dark"),
        (3, "max_depth", "search-depth", "Dark"),
        (1, "dock_motion", "dock-motion", "Dark"),
    ] {
        let prefs = &mut state["state"]["preferences"];
        prefs["interface_style"] = "Focus".into();
        prefs["settings_theme"] = theme.into();
        prefs["preview_layout"] = "Expanded".into();
        prefs["preview_pane"] = true.into();
        prefs["preview_light"] = "Accent".into();
        prefs["preview_intensity"] = 60.into();
        if section == "dock_motion" {
            prefs["dock_suite"] = json!(render::DockSuiteIcons::all(true));
        }
        export_taskbar::capture_settings(
            dir,
            state.clone(),
            json!({"assets":{"icons":{"sample":render::data_url(&icon)}}}),
            "--studio-review",
            json!({"tab":tab,"capture":true,"section":section}),
        )?;
        fs::copy(
            dir.join(format!(
                "phase15_settings_{}.png",
                webview_settings::PAGES[tab]
            )),
            dir.join(format!("review-{name}.png")),
        )?;
    }
    {
        use window_preview::{Card, Spot, Tile};
        let mut tiles = vec![
            Tile::sample("Secret window", (420, 220), false),
            Tile::sample("Other window", (350, 200), false),
        ];
        for (index, t) in tiles.iter_mut().enumerate() {
            t.mask(index)
        }
        let art = app
            .renderer
            .snapshot(72., 72., 1., |c| c.suite(2, 2., 2., 68.))?;
        let mut card = Card::new(
            "Sable".into(),
            Some(std::sync::Arc::new(art)),
            tiles,
            (240., 184., 148.),
            560.,
        );
        card.hover = Some(Spot::Tile(1));
        let preview = app.renderer.snapshot(570., 470., 1., |c| {
            c.fill(0., 0., 570., 470., 0., 0x45454c, 1.);
            for (i, material) in [Material::DarkLiquidGlass, Material::LightLiquidGlass]
                .into_iter()
                .enumerate()
            {
                let p = Palette::of(
                    render::Look {
                        material,
                        ..Default::default()
                    },
                    false,
                );
                let y = i as f32 * 227. + 14.;
                let x = (570. - card.layout.w) / 2.;
                let pose = window_preview::Pose::rest(&card, x, y, card.layout.w / 2.);
                card.draw_base(c, p, pose);
                card.draw_over(c, p, pose, None);
            }
        })?;
        fs::write(
            dir.join("private-dock.png"),
            encode_png(&preview).ok_or("Private preview failed")?,
        )?;
    }
    let mut bar = Launcher::new(true);
    bar.install(discovery::Inventory {
        apps: vec![discovery::Application {
            id: "sample".into(),
            name: "Sable Search".into(),
            target: "C:/Apps/Sable/Search.exe".into(),
            source: "Start menu",
            ..Default::default()
        }],
        ..Default::default()
    });
    let mut cache = platform_win::icons::Cache::new(0, 0, false, None);
    cache
        .images
        .insert("sample".into(), std::sync::Arc::new(icon));
    bar.icons = Some(cache);
    bar.set("sable");
    bar.update(1., true);
    for (name, width, light, rows, material) in [
        (
            "quiet",
            360,
            PreviewLight::Off,
            PreviewRows::Plain,
            Material::PureObsidian,
        ),
        (
            "accent",
            490,
            PreviewLight::Accent,
            PreviewRows::Rules,
            Material::LightLiquidGlass,
        ),
        (
            "default",
            390,
            PreviewLight::Icon,
            PreviewRows::Tinted,
            Material::DarkLiquidGlass,
        ),
    ] {
        bar.prefs.preview_width = width;
        bar.prefs.preview_light = light;
        bar.prefs.preview_rows = rows;
        bar.prefs.preview_icon_size = if width == 490 { 88 } else { 72 };
        let p = Palette::for_preferences(
            render::Look {
                material,
                ..Default::default()
            },
            true,
            &bar.prefs,
            bar.prefs.accent.ramp().live,
        );
        let shot = app.renderer.snapshot(1000., 524., 1., |c| {
            c.fill(0., 0., 1000., 524., 0., 0x473f5a, 1.);
            bar.draw(c, p)
        })?;
        fs::write(
            dir.join(format!("preview-{name}.png")),
            encode_png(&shot).ok_or("Preview snapshot failed")?,
        )?;
    }
    use platform_win::preferences::{LauncherDensity, SearchCategory, SearchLayout};
    bar.choose_category(SearchCategory::Files);
    bar.set("coast");
    for (i, (name, bytes)) in [
        ("Coast guide.pdf", 2516582),
        ("Coastline.png", 849920),
        ("Coast notes.txt", 3276),
        (
            "Coast field recordings and early sketches from the pier.flac",
            49299238,
        ),
        ("Coast", 0),
    ]
    .into_iter()
    .enumerate()
    {
        bar.search.add_file_with_info(
            bar.search.generation,
            name,
            &format!("C:/Studio/Coast/{name}"),
            "Studio  ›  Coast",
            Some(search::FileInfo {
                bytes,
                modified_ms: Some(now - 720_000 * (i + 1) as u64),
            }),
        );
    }
    for (name, layout, width, details, busy, material) in [
        (
            "live",
            SearchLayout::Streamlined,
            390,
            true,
            true,
            Material::DarkLiquidGlass,
        ),
        (
            "light",
            SearchLayout::Streamlined,
            490,
            true,
            false,
            Material::LightLiquidGlass,
        ),
        (
            "classic",
            SearchLayout::Classic,
            360,
            false,
            false,
            Material::PureObsidian,
        ),
        (
            "compact",
            SearchLayout::Classic,
            0,
            true,
            true,
            Material::DarkLiquidGlass,
        ),
    ] {
        bar.preview = width != 0;
        bar.prefs.preview_width = width.max(360);
        bar.prefs.search_layout = layout;
        bar.prefs.launcher_density = if name == "live" {
            LauncherDensity::Compact
        } else {
            LauncherDensity::Comfortable
        };
        bar.prefs.search_file_details = details;
        bar.update(1., true);
        if busy {
            bar.file_elapsed = 0.31
        }
        let p = Palette::for_preferences(
            render::Look {
                material,
                ..Default::default()
            },
            true,
            &bar.prefs,
            bar.prefs.accent.ramp().live,
        );
        let width = bar.width() + 40.;
        let shot = app.renderer.snapshot(width, 524., 1., |c| {
            c.fill(0., 0., width, 524., 0., 0x473f5a, 1.);
            bar.draw(c, p)
        })?;
        fs::write(
            dir.join(format!("files-{name}.png")),
            encode_png(&shot).ok_or("File preview snapshot failed")?,
        )?;
    }
    Ok(())
}
/// Compare the native menu and its Settings switch at two display scales.
fn dictation_review(app: &App, dir: &Path) -> AnyResult<()> {
    let prefs = Preferences {
        interface_style: InterfaceStyle::Sable,
        ..Default::default()
    };
    let palette = Palette::for_preferences(
        Look {
            material: Material::PitchObsidian,
            ..Default::default()
        },
        true,
        &prefs,
        prefs.accent.ramp().live,
    );
    let mut state = app.settings_state();
    state["state"]["writable"] = true.into();
    state["state"]["voice"]["writable"] = true.into();
    state["state"]["voice"]["writing_apps"] = json!({"code":"Visual Studio Code","slack":"Slack"});
    state["state"]["voice"]["suggestions"] = json!({"code":"Code","slack":"Concise"});
    state["state"]["preferences"]["automatic_styles"] = true.into();
    state["state"]["preferences"]["concise_coding"] = true.into();
    state["state"]["preferences"]["voice_cleanup_style"] = "ConciseCode".into();
    for (percent, scale, review) in [(100, 1., "--dictation-100"), (150, 1.5, "--dictation-150")] {
        let frame = app.renderer.snapshot(500., 260., scale, |c| {
            c.linear(
                0.,
                0.,
                500.,
                260.,
                0.,
                false,
                &[(0., 0x2a3244, 1.), (1., 0x171a21, 1.)],
            );
            let mut panel = Island {
                state: State::Active,
                engine_label: "Cloud",
                style_label: CleanupStyle::ConciseCode.label(),
                mood: avatar::Mood::Listening,
                style_open: true,
                hands_free: true,
                voice: VoiceVisual::StudioBars,
                energy: Some(0.4),
                spectrum: Some(std::array::from_fn(|n| {
                    0.42 + 0.37 * (n as f32 * 0.71).sin()
                })),
                live_preview: Some(island::LivePreview {
                    label: "Live dictation".into(),
                    style: CleanupStyle::ConciseCode.label().into(),
                    text: "Check parseRow in src/table.ts before merging.".into(),
                    streaming: true,
                    ..Default::default()
                }),
                ..Default::default()
            };
            panel.update(1., true);
            panel.measure_preview(c);
            panel.draw(c, palette);
        })?;
        fs::write(
            dir.join(format!("styles-{percent}.png")),
            encode_png(&frame).ok_or("Menu capture failed")?,
        )?;
        export_taskbar::capture_settings(
            dir,
            state.clone(),
            json!({"assets":{"icons":{}}}),
            review,
            json!({"tab":4,"capture":true,"section":"concise_coding"}),
        )?;
        fs::copy(
            dir.join(format!(
                "phase15_settings_{}.png",
                webview_settings::PAGES[4]
            )),
            dir.join(format!("coding-{percent}.png")),
        )?;
    }
    Ok(())
}

/// Isolated WebView snapshots. Never read the user's notebook, app list or commands.
fn writing_review(app: &App, dir: &Path) -> AnyResult<()> {
    let mut state = app.settings_state();
    state["state"]["preferences"]["voice_cleanup_style"] = json!("ConciseCode");
    state["state"]["preferences"]["concise_coding"] = json!(true);
    state["state"]["preferences"]["corner_style"] = "Subtle".into();
    state["state"]["preferences"]["dock_suite"] = json!(render::DockSuiteIcons::all(true));
    state["state"]["preferences"]["settings_theme"] = "Dark".into();
    state["state"]["preferences"]["interface_style"] = "Focus".into();
    state["state"]["writable"] = true.into();
    state["state"]["voice"]["writable"] = true.into();
    state["state"]["voice"]["writing_apps"] = json!({"code":"Visual Studio Code","cursor":"Cursor","slack":"Slack","outlook":"Outlook","t3code":"T3 Code","obsidian":"Obsidian","discord":"Discord","writer":"Writer","claude":"Claude","chatgpt":"ChatGPT","codex":"Codex"});
    state["state"]["voice"]["suggestions"] = json!({"code":"Code","cursor":"Code","t3code":"Code","claude":"Code","chatgpt":"Code","codex":"Code","slack":"Concise","outlook":"Email","obsidian":"Notes","discord":"Casual"});
    state["state"]["notebook"] = json!([
        {"id":artifacts::now_ms()-60_000,"body":"Send the release notes to the design team","due":artifacts::now_ms()+3_600_000,"alarm":false,"done":false},
        {"id":artifacts::now_ms()-1_800_000,"body":"Try a slower spring on the Notch when reduced motion is off.","due":0,"alarm":false,"done":false}
    ]);
    for (tab, section, name) in [
        (4, "voice_cleanup_style", "writing"),
        (4, "app_styles", "apps"),
        (4, "phrases", "vocabulary"),
        (10, "notebook", "notes"),
        (webview_settings::ASK_PAGE, "ask_acts", "actions"),
        (3, "hotkey", "shortcuts"),
        (1, "hover_lift", "dock"),
    ] {
        export_taskbar::capture_settings(
            dir,
            state.clone(),
            json!({"assets":{"icons":{}}}),
            "--studio-review",
            json!({"tab":tab,"capture":true,"section":section}),
        )?;
        fs::copy(
            dir.join(format!(
                "phase15_settings_{}.png",
                webview_settings::PAGES[tab]
            )),
            dir.join(format!("review-{name}.png")),
        )?;
    }
    Ok(())
}
/// Synthetic signal and review fixtures. Exercise the native painter and the
/// isolated Settings host without recording audio or touching saved rules.
fn signal_review(app: &App, dir: &Path) -> AnyResult<()> {
    use avatar::Mood;
    let prefs = Preferences {
        interface_style: InterfaceStyle::Dither,
        material: Material::DarkLiquidGlass,
        ..Default::default()
    };
    let hue = prefs.accent.ramp().live;
    let sheet = app.renderer.snapshot(1000., 540., 1.25, |c| {
        c.linear(
            0.,
            0.,
            1000.,
            540.,
            0.,
            false,
            &[(0., 0x343142, 1.), (1., 0x726e80, 1.)],
        );
        for (n, mood) in [Mood::Listening, Mood::Idle, Mood::Searching, Mood::Thinking]
            .into_iter()
            .enumerate()
        {
            let mut panel = Island {
                state: State::Active,
                mood,
                hands_free: n == 0,
                asking: n == 2,
                editing: n == 1 || n == 3,
                reviewing: n == 1,
                copy_only: n == 1,
                numbers_changed: n == 1,
                energy: Some(0.26),
                elapsed: 16.,
                reply_question: "Make it concise".into(),
                ..Default::default()
            };
            App::style_island(&mut panel, &prefs, hue);
            let (label, text) = match n {
                0 => (
                    "Live dictation",
                    "I added a new spelling for ElevenLabs and another for OpenRouter.",
                ),
                1 => ("Revision", "Send the notes by May 17 after the review."),
                2 => ("Web Ask", "What changed in the latest release?"),
                _ => (
                    "Edit instruction",
                    "Shorten this paragraph and keep the date.",
                ),
            };
            panel.review_marks = island::ReviewMarks::compare(
                "Please send the notes by May 12 after our review.",
                text,
            );
            panel.live_preview = Some(island::LivePreview {
                label: label.into(),
                text: text.into(),
                streaming: n == 0,
                ..Default::default()
            });
            let p = Palette::for_preferences(
                Look {
                    material: if n % 2 == 1 {
                        Material::LightLiquidGlass
                    } else {
                        prefs.material
                    },
                    ..Default::default()
                },
                true,
                &prefs,
                hue,
            );
            panel.update(1., true);
            panel.measure_preview(c);
            c.local(
                500. * (n % 2) as f32,
                12. + 264. * (n / 2) as f32,
                1.,
                || panel.draw(c, p),
            );
        }
    })?;
    fs::write(
        dir.join("signals-voice.png"),
        encode_png(&sheet).ok_or("Voice preview failed")?,
    )?;
    for (tab, section, style, theme, mode, name) in [
        (0, "signal_color", "Dither", "Dark", "Matrix", "matrix"),
        (0, "signal_color", "Focus", "Light", "Still", "still"),
        (0, "interface_style", "Sable", "Dark", "Classic", "classic"),
        (0, "glass_lens", "Dither", "Dark", "Matrix", "lens"),
        (4, "phrases", "Dither", "Dark", "Matrix", "dictionary"),
        (
            7,
            "agent_attention_style",
            "Dither",
            "Dark",
            "Matrix",
            "agents",
        ),
        (
            3,
            "search_file_details",
            "Dither",
            "Light",
            "Still",
            "files",
        ),
    ] {
        let mut state = app.settings_state();
        let settings = &mut state["state"]["preferences"];
        settings["interface_style"] = style.into();
        settings["signal_mode"] = mode.into();
        settings["settings_theme"] = theme.into();
        settings["material"] = "DarkLiquidGlass".into();
        settings["reduced_motion"] = (mode == "Still").into();
        export_taskbar::capture_settings(
            dir,
            state,
            json!({"assets":{"icons":{}}}),
            "--studio-review",
            json!({"tab":tab,"capture":true,"section":section}),
        )?;
        fs::copy(
            dir.join(format!(
                "phase15_settings_{}.png",
                webview_settings::PAGES[tab]
            )),
            dir.join(format!("signals-{name}.png")),
        )?;
    }
    Ok(())
}
/// The Active notch in each voice state, and the Agents tab, across the
/// interface styles and status lights. Drawn off screen: no window opens.
fn notch_review(app: &App, dir: &Path) -> AnyResult<()> {
    use avatar::Mood;
    for (style, mode, name) in [
        (InterfaceStyle::Sable, SignalMode::Matrix, "sable-matrix"),
        (InterfaceStyle::Dither, SignalMode::Matrix, "dither-matrix"),
        (InterfaceStyle::Focus, SignalMode::Still, "focus-still"),
        (InterfaceStyle::Sable, SignalMode::Classic, "sable-classic"),
    ] {
        let prefs = Preferences {
            interface_style: style,
            signal_mode: mode,
            material: Material::DarkLiquidGlass,
            circle_while_dictating: true,
            ..Default::default()
        };
        let hue = prefs.accent.ramp().live;
        let sheet = app.renderer.snapshot(1500., 640., 1.25, |c| {
            c.linear(
                0.,
                0.,
                1500.,
                640.,
                0.,
                false,
                &[(0., 0x343142, 1.), (1., 0x726e80, 1.)],
            );
            for n in 0..6 {
                let mut panel = Island {
                    state: if n == 5 {
                        State::Expanded
                    } else {
                        State::Active
                    },
                    tab: 3,
                    mood: match n {
                        2 => Mood::Searching,
                        3 => Mood::Thinking,
                        4 => Mood::Idle,
                        _ => Mood::Listening,
                    },
                    asking: matches!(n, 1 | 2 | 4),
                    energy: Some(0.3),
                    elapsed: 16.,
                    reply_question: "What changed in the latest release?".into(),
                    ..Default::default()
                };
                App::style_island(&mut panel, &prefs, hue);
                panel.agents.rows = export_agents::scene();
                panel.agents.now = 100;
                panel.agents.time = 1.3;
                let (label, text) = match n {
                    0 => (
                        "Live dictation",
                        "I added a new spelling for ElevenLabs and another for OpenRouter.",
                    ),
                    1 => ("Voice Ask", "What changed in the latest release?"),
                    2 => ("Web Ask", "What changed in the latest release?"),
                    3 => ("Live dictation", "I added a new spelling for ElevenLabs."),
                    _ => (
                        "Assistant reply",
                        "Version 0.3 added the Dither style and status lights.",
                    ),
                };
                if n < 5 {
                    panel.live_preview = Some(island::LivePreview {
                        label: label.into(),
                        text: text.into(),
                        streaming: n < 3,
                        ..Default::default()
                    });
                }
                let p = Palette::for_preferences(
                    Look {
                        material: prefs.material,
                        ..Default::default()
                    },
                    true,
                    &prefs,
                    hue,
                );
                panel.update(1., true);
                panel.update(0.4, false);
                panel.measure_preview(c);
                c.local(
                    500. * (n % 3) as f32,
                    14. + 320. * (n / 3) as f32,
                    1.,
                    || panel.draw(c, p),
                );
            }
        })?;
        fs::write(
            dir.join(format!("notch-{name}.png")),
            encode_png(&sheet).ok_or("Notch review failed")?,
        )?;
    }
    // The Tray tab: its apps, the power choices, and one choice waiting for
    // its second click.
    let prefs = Preferences::default();
    let hue = prefs.accent.ramp().live;
    let tray = app.renderer.snapshot(1500., 300., 1.25, |c| {
        c.linear(
            0.,
            0.,
            1500.,
            300.,
            0.,
            false,
            &[(0., 0x343142, 1.), (1., 0x726e80, 1.)],
        );
        for n in 0..3 {
            let mut panel = Island {
                state: State::Expanded,
                tab: 4,
                ..Default::default()
            };
            App::style_island(&mut panel, &prefs, hue);
            panel.tray.rows = ["AMD Software: Adrenalin", "Windows Security", "Steam"]
                .into_iter()
                .map(|name| island::TrayApp {
                    name: name.into(),
                    status: "System tray".into(),
                    icon: None,
                })
                .collect();
            panel.tray.power = n > 0;
            panel.tray.armed = (n == 2).then_some(4);
            let p = Palette::for_preferences(
                Look {
                    material: prefs.material,
                    ..Default::default()
                },
                true,
                &prefs,
                hue,
            );
            panel.update(1., true);
            c.local(500. * n as f32, 14., 1., || panel.draw(c, p));
        }
    })?;
    fs::write(
        dir.join("notch-tray.png"),
        encode_png(&tray).ok_or("Tray review failed")?,
    )?;
    // The Agents tab with one line to a session, lights on and classic.
    let compact = app.renderer.snapshot(1000., 570., 1.5, |c| {
        c.linear(
            0.,
            0.,
            1000.,
            570.,
            0.,
            false,
            &[(0., 0x343142, 1.), (1., 0x726e80, 1.)],
        );
        for (n, mode) in [SignalMode::Matrix, SignalMode::Classic]
            .into_iter()
            .enumerate()
        {
            let prefs = Preferences {
                signal_mode: mode,
                agent_rows: AgentRows::Compact,
                ..Default::default()
            };
            let mut panel = Island {
                state: State::Expanded,
                tab: 3,
                ..Default::default()
            };
            App::style_island(&mut panel, &prefs, hue);
            let mut rows = export_agents::scene().to_vec();
            rows.push(AgentSession {
                id: "t3:ask".into(),
                harness: AgentHarness::Claude,
                host: AgentHost::T3Code,
                project: r"C:\Projects\sable".into(),
                title: "Sable assistant web search".into(),
                model: "claude-fable-5-2".into(),
                activity: "Searching the web".into(),
                started_at: 40,
                ..Default::default()
            });
            panel.agents.rows = rows.into();
            panel.agents.now = 100;
            panel.agents.time = 1.3;
            let p = Palette::for_preferences(
                Look {
                    material: prefs.material,
                    ..Default::default()
                },
                true,
                &prefs,
                hue,
            );
            panel.update(1., true);
            c.local(500. * n as f32, 14., 1., || panel.draw(c, p));
            // Under each: a session arriving, a few frames in, and the page
            // a few frames after it turned.
            let mut rows = panel.agents.rows.to_vec();
            if n == 0 {
                rows.truncate(2);
                panel.agents.rows = rows.clone().into();
                panel.update(1., true);
                rows.push(AgentSession {
                    id: "new".into(),
                    harness: AgentHarness::Codex,
                    project: r"C:\Projects\notes".into(),
                    started_at: 96,
                    ..Default::default()
                });
                panel.agents.rows = rows.into();
            } else {
                panel.agents.page = 1;
            }
            for _ in 0..4 {
                panel.update(1. / 60., false);
            }
            c.local(500. * n as f32, 284., 1., || panel.draw(c, p));
        }
    })?;
    fs::write(
        dir.join("notch-agents-compact.png"),
        encode_png(&compact).ok_or("Compact review failed")?,
    )?;
    // The Dock in the Dither style with an icon under the pointer: the soft
    // pool with the dithered fade, the earlier line with the row of dots, no
    // light or marks at all, and the fade under the clock.
    let dither = Preferences {
        show_weather: true,
        show_clock: true,
        dock_details: true,
        dock_suite: DockSuiteIcons::all(true),
        interface_style: InterfaceStyle::Dither,
        ..Default::default()
    };
    let skin = Palette::for_preferences(
        Look {
            material: dither.material,
            ..Default::default()
        },
        true,
        &dither,
        hue,
    );
    // Each row is one Dock at three times its size, cut to the icons and
    // the instruments, without the tooltip that would cover the shelf.
    let docks = app.renderer.snapshot(1500., 1000., 1., |c| {
        c.linear(
            0.,
            0.,
            1500.,
            1000.,
            0.,
            false,
            &[(0., 0x403e54, 1.), (0.55, 0x82778c, 1.), (1., 0x283648, 1.)],
        );
        for (i, (light, accent)) in [
            (DockHoverLight::Glow, DitherAccent::Fade),
            (DockHoverLight::Line, DitherAccent::Dots),
            (DockHoverLight::Off, DitherAccent::Off),
            (DockHoverLight::Glow, DitherAccent::Fade),
        ]
        .into_iter()
        .enumerate()
        {
            let mut desk = Dock::default();
            desk.prefs = dither.clone();
            desk.prefs.dock_hover_light = light;
            desk.prefs.dither_accent = accent;
            desk.short_date = "Fri 18".into();
            desk.weather = Some((WeatherSky::PartlyCloudy, "44°F".into()));
            desk.update(1., true);
            let x = if i == 3 {
                desk.utility_anchor(WidgetKind::Clock)
            } else {
                dock::WIDTH / 2. - 60.
            };
            desk.pointer(x, dock::FLOOR - 26.);
            desk.update(1., true);
            desk.tip_alpha = Spring::new(0.);
            let top = 10. + i as f32 * 248.;
            c.clip(0., top, 1500., 240., || {
                c.local(
                    750. - 3. * (dock::WIDTH / 2. + 40.),
                    top + 228. - 3. * dock::FLOOR,
                    3.,
                    || desk.draw(c, skin, "8:45 PM"),
                )
            });
        }
    })?;
    fs::write(
        dir.join("dock-dither.png"),
        encode_png(&docks).ok_or("Dock review failed")?,
    )?;
    // One period of the working tile and of the Circle tile, frame by frame,
    // at the size they are drawn and enlarged.
    let lights = render::SignalStyle::from_prefs(&prefs, hue);
    let frames = app.renderer.snapshot(1000., 250., 1.5, |c| {
        c.fill(0., 0., 1000., 250., 0., 0x0c0c10, 1.);
        for i in 0..16 {
            let x = 16. + 61. * i as f32;
            let t = i as f32 * 0.1;
            c.signal(x, 14., 48., render::Signal::Coding, Some(t), 0., lights);
            c.signal(
                x + 15.,
                72.,
                18.,
                render::Signal::Coding,
                Some(t),
                0.,
                lights,
            );
            c.loop_tile(x, 112., 48., Some(t * 1.5), hue, lights);
            c.loop_tile(x + 16., 170., 16., Some(t * 1.5), hue, lights);
        }
        c.signal(16., 204., 32., render::Signal::Coding, None, 0., lights);
        c.loop_tile(77., 204., 32., None, hue, lights);
    })?;
    fs::write(
        dir.join("notch-tiles.png"),
        encode_png(&frames).ok_or("Tile review failed")?,
    )?;
    // The Circle hint as the overlay opens, as the pointer sets off, and
    // with the pointer low on the screen.
    let rect = capture::Rect {
        l: 0,
        t: 0,
        r: 1280,
        b: 720,
    };
    let desk = app.renderer.snapshot(1280., 720., 1., |c| {
        c.linear(
            0.,
            0.,
            1280.,
            720.,
            0.,
            false,
            &[(0., 0x2a3350, 1.), (1., 0x12131c, 1.)],
        );
        c.fill(90., 70., 1100., 560., 14., 0xf1f1f5, 1.);
        for i in 0..9 {
            c.fill(130., 120. + 54. * i as f32, 1020., 1., 0., 0x16161c, 0.12);
        }
    })?;
    let frame = capture::Frame::new(rect, desk.pixels).ok_or("Missing synthetic frame")?;
    for (name, x, y, moves) in [
        ("opened", 640, 300, 0),
        ("setting-off", 640, 300, 12),
        ("pointer-low", 640, 660, 0),
    ] {
        let mut scene = capture::overlay::Scene::new(
            vec![capture::Monitor {
                rect,
                work: rect,
                scale: 1.,
                hmon: 0,
            }],
            vec![],
            capture::Intent::Circle { cloud: true },
            x,
            y,
        );
        for i in 0..=moves {
            scene.moved(
                x + i * 12,
                y - i * 3,
                capture::overlay::Mods {
                    shift: false,
                    alt: false,
                },
            );
        }
        let shot = capture::overlay::still(&scene, &frame).ok_or("Overlay renderer failed")?;
        fs::write(
            dir.join(format!("circle-hint-{name}.png")),
            encode_png(&shot).ok_or("Hint review failed")?,
        )?;
    }
    Ok(())
}
pub fn run(dir: &Path) -> AnyResult<()> {
    if !files::allowed(dir) {
        return Err("Unsafe review path".into());
    }
    fs::create_dir_all(dir)?;
    let mut app = App::new(false)?;
    if std::env::args().nth(3).as_deref() == Some("--notch") {
        return notch_review(&app, dir);
    }
    if std::env::args().nth(3).as_deref() == Some("--signals") {
        return signal_review(&app, dir);
    }
    if std::env::args().nth(3).as_deref() == Some("--activity") {
        return activity_review(&app, dir);
    }
    if std::env::args().nth(3).as_deref() == Some("--instruments") {
        return instruments_review(&app, dir);
    }
    if std::env::args().nth(3).as_deref() == Some("--reader") {
        return reader_review(&app, dir);
    }
    if std::env::args().nth(3).as_deref() == Some("--dictation") {
        return dictation_review(&app, dir);
    }
    if std::env::args().nth(3).as_deref() == Some("--writing") {
        return writing_review(&app, dir);
    }
    desktop_surfaces(&app, dir)?;
    hub_views(&app, dir)?;
    customization_menus(&app, dir)?;
    let table = app.renderer.snapshot(1040., 570., 1., |c| {
        c.linear(
            0.,
            0.,
            1040.,
            570.,
            0.,
            false,
            &[(0., 0x1e2846, 1.), (1., 0x11121c, 1.)],
        );
        c.fill(125., 91., 790., 368., 16., 0x232431, 1.);
        c.text("Build history", 162., 136., 400., 24., 2, 0xf8f8fb);
        for (i, (name, id, health, color)) in [
            ("Service", "Build ID", "Status", 0xbbbcc7),
            ("API", "Q7Z-48", "Ready", 0x97e5c1),
            ("Worker", "B9X-13", "Paused", 0xf7b99c),
            ("Storage", "H2M-12", "Ready", 0x97e5c1),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 202. + i as f32 * 65.;
            c.fill(152., y + 30., 732., 1., 0., 0xffffff, 0.08);
            c.text(name, 162., y, 210., 16., 1, 0xe4e4ee);
            c.text(id, 440., y, 200., 16., 1, 0xe4e4ee);
            c.text(health, 678., y, 200., 16., 1, color);
        }
    })?;
    let rect = capture::Rect {
        l: 0,
        t: 0,
        r: 1040,
        b: 570,
    };
    let frame = capture::Frame::new(rect, table.pixels).ok_or("Missing synthetic frame")?;
    let mut scene = capture::overlay::Scene::new(
        vec![capture::Monitor {
            rect,
            work: rect,
            scale: 1.,
            hmon: 0,
        }],
        vec![],
        capture::Intent::Circle { cloud: true },
        400,
        200,
    );
    for i in 0..=150 {
        let a = i as f32 * std::f32::consts::TAU / 150.;
        scene.moved(
            488 + (364. * a.cos()) as i32,
            332 + ((48. + 4. * (3. * a).cos()) * a.sin()) as i32,
            capture::overlay::Mods {
                shift: false,
                alt: false,
            },
        );
        if i == 94 || i == 150 {
            let shot =
                capture::overlay::still(&scene, &frame).ok_or("Reference renderer failed")?;
            fs::write(
                dir.join(if i == 94 {
                    "circle-drawing.png"
                } else {
                    "circle-selected.png"
                }),
                encode_png(&shot).ok_or("Reference preview failed")?,
            )?;
        }
    }
    if scene.selection().is_none() {
        return Err("Loop was not recognized".into());
    }
    let image = app.renderer.snapshot(1080., ROW_HEIGHT * 2., 2., |c| {
        row(c, false);
        c.local(0., ROW_HEIGHT, 1., || row(c, true));
    })?;
    fs::write(
        dir.join("live-dictation-choreography-2x.png"),
        encode_png(&image).ok_or("PNG encoding failed")?,
    )?;
    // Keep live media out of proof exports. These states also cover the
    // fifth tab, text clipping, and the disappearance of the hold controls.
    let notch_states = |palette: Palette| {
        app.renderer.snapshot(1000., 798., 1.5, |c| {
        c.linear(
            0.,
            0.,
            1000.,
            798.,
            0.,
            false,
            &[(0., 0x2a3244, 1.), (1., 0x171a21, 1.)],
        );
        for i in 0..6 {
            let mut panel = Island {
                state: if i < 2 {
                    State::Expanded
                } else {
                    State::Active
                },
                tab: if i == 1 { 4 } else { 0 },
                engine_label: "Cloud",
                style_label: "Clean",
                ..Default::default()
            };
            if i == 1 {
                panel.tray.rows = [
                    "Sync",
                    "Audio tools",
                    "Messenger",
                    "A long utility name that should truncate",
                ]
                .into_iter()
                .map(|name| island::TrayApp {
                    name: name.to_string(),
                    status: "System tray".into(),
                    icon: None,
                })
                .collect();
            }
            if i >= 2 {
                panel.editing = true;
                panel.mood = if i == 2 {
                    avatar::Mood::Listening
                } else {
                    avatar::Mood::Thinking
                };
                panel.live_preview = Some(island::LivePreview {
                    label: if i == 2 {
                        "Edit selection"
                    } else {
                        "Edited text"
                    }
                    .into(),
                    text: if i == 2 {
                        "Shorten this paragraph and keep the date."
                    } else {
                        "The update ships on Friday."
                    }
                    .into(),
                    streaming: i == 2,
                    ..Default::default()
                });
            }
            if i==3 {
                panel.reviewing=true;
                panel.mood=avatar::Mood::Idle;
                panel.reply_question="Make it more concise".into();
                panel.live_preview=Some(island::LivePreview{label:"Revision".into(),text:"We might ship ElevenLabs on May 12, but only if Jo approves the $45 limit. Please don’t announce it yet.".into(),..Default::default()});
            }
            if i>=4 {
                panel.editing=false;
                panel.asking=i==5;
                panel.mood=if i==4{avatar::Mood::Listening}else{avatar::Mood::Idle};
                panel.hands_free=i==4;
                panel.style_open=i==4 && !palette.focus;
                panel.voice=VoiceVisual::StudioBars;
                panel.spectrum=Some(std::array::from_fn(|n|0.42+0.37*(n as f32*0.71).sin()));
                panel.energy=Some(0.6);
                panel.answer_status="4 web sources".into();
                panel.reply_question="Where can I change my voice shortcuts?".into();
                panel.live_preview=Some(island::LivePreview{
                    label:if i==4{"Live dictation"}else{"Assistant reply"}.into(),
                    style:if i==4{"Email"}else{""}.into(),
                    text:"The new shortcuts are in Voice & Assistant. You can change when Sable starts listening, how long your answer stays visible, and which microphone sounds play when you release a key. ".repeat(3),
                    streaming:i==4,..Default::default()});
            }
            panel.update(1., true);
            panel.measure_preview(c);
            if i==4{panel.scroll_preview(2.);}
            c.local(500. * (i % 2) as f32, 266. * (i / 2) as f32, 1., || {
                panel.draw(c, palette)
            });
        }
    })
    };
    for (name, interface_style, material) in [
        (
            "notch-states.png",
            InterfaceStyle::Sable,
            Material::PitchObsidian,
        ),
        (
            "notch-focus.png",
            InterfaceStyle::Focus,
            Material::DarkLiquidGlass,
        ),
    ] {
        let prefs = Preferences {
            interface_style,
            ..Default::default()
        };
        let panels = notch_states(Palette::for_preferences(
            Look {
                material,
                ..Default::default()
            },
            true,
            &prefs,
            prefs.accent.ramp().live,
        ))?;
        fs::write(
            dir.join(name),
            encode_png(&panels).ok_or("PNG encoding failed")?,
        )?;
    }
    for local in [true, false] {
        app.bar.prefs.voice_mode = if local {
            VoiceMode::Local
        } else {
            VoiceMode::Cloud
        };
        app.bar.prefs.local_llm_mode = LocalLlmMode::LocalServer;
        app.bar.prefs.screen_context_excluded_apps = vec!["finance".into(), "journal".into()];
        let mut state = app.settings_state();
        let mut library = voice::local::library();
        for entry in &mut library {
            entry.installed = matches!(
                entry.asset,
                voice::local::Asset::Runtime
                    | voice::local::Asset::Model(
                        LocalWhisperModel::BaseEn | LocalWhisperModel::TinyEn
                    )
            );
        }
        let voice = &mut state["state"]["voice"];
        voice["library"] = json!(library);
        voice["has_key"] = true.into();
        voice["has_deepgram_key"] = true.into();
        voice["vellum_key_available"] = false.into();
        voice["vellum_deepgram_key_available"] = false.into();
        voice["writable"] = true.into();
        if !local {
            // Use an offline fixture, so even the update screen needs no network access.
            let mut preview_icons = serde_json::Map::new();
            for i in 0..4 {
                let icon = app
                    .renderer
                    .snapshot(128., 128., 1., |c| c.suite(i, 14., 12., 100.))?;
                preview_icons.insert(format!("suite:{i}"), json!(render::data_url(&icon)));
            }
            for (tab, name, appearance) in [
                (0, "focus", "Dark"),
                (0, "focus-options", "Dark"),
                (0, "focus-soft", "Light"),
                (4, "focus-transcript", "Dark"),
                (1, "focus-sand", "Light"),
                (9, "focus-general", "Dark"),
                (0, "focus-menu", "Light"),
                (6, "focus-contrast", "Dark"),
                (3, "focus-search", "Dark"),
                (2, "focus-hub", "Dark"),
                (2, "focus-shortcuts", "Light"),
                (3, "focus-browse", "Dark"),
                (1, "focus-widgets", "Dark"),
                (1, "focus-integrated", "Dark"),
                (1, "focus-compact", "Light"),
                (0, "appearance", "Dark"),
                (0, "menu-amber", "Dark"),
                (0, "finish", "Dark"),
                (0, "corners", "Dark"),
                (1, "dock", "Light"),
                (1, "dock-contrast", "Light"),
                (1, "dock-dark-glass", "Dark"),
                (2, "notch", "Dark"),
                (3, "search", "Dark"),
                (4, "voice", "Light"),
                (4, "transcript", "Dark"),
                (4, "audio", "Light"),
                (4, "dictionary", "Dark"),
                (6, "controls", "Dark"),
                (6, "controls-tinted", "Dark"),
                (6, "controls-mono", "Light"),
                (9, "general", "Dark"),
                (9, "customization", "Dark"),
                (9, "release", "Light"),
                (9, "release-pearl", "Light"),
                (9, "confirm", "Dark"),
                (9, "confirm-amber", "Dark"),
            ] {
                let mut demo = state.clone();
                demo["state"]["preferences"]["settings_theme"] = appearance.into();
                demo["state"]["preferences"]["increase_contrast"] =
                    matches!(name, "dock-contrast" | "focus-contrast").into();
                if name.starts_with("focus") {
                    let prefs = Preferences {
                        interface_style: InterfaceStyle::Focus,
                        focus_tone: match name {
                            "focus-sand" => FocusTone::Sand,
                            "focus" | "focus-contrast" => FocusTone::Neutral,
                            _ => FocusTone::Slate,
                        },
                        focus_edges: match name {
                            "focus-soft" => FocusEdges::Soft,
                            "focus-sand" => FocusEdges::Crisp,
                            _ => FocusEdges::Balanced,
                        },
                        ..Default::default()
                    };
                    let config = &mut demo["state"]["preferences"];
                    config["interface_style"] = json!(prefs.interface_style);
                    config["focus_tone"] = json!(prefs.focus_tone);
                    config["focus_edges"] = json!(prefs.focus_edges);
                    if matches!(
                        name,
                        "focus-integrated" | "focus-widgets" | "focus-compact" | "focus-shortcuts"
                    ) {
                        config["dock_widget_style"] = match name {
                            "focus-widgets" => "Separate",
                            "focus-compact" => "Compact",
                            _ => "Integrated",
                        }
                        .into();
                        config["preview_layout"] = "Expanded".into();
                    }
                    if name == "focus-soft" {
                        config["material"] = "LightLiquidGlass".into();
                        config["focus_icons"] = "Accent".into();
                        config["inset_sidebar"] = true.into();
                    } else {
                        config["material"] = "DarkLiquidGlass".into();
                    }
                    config["surface_overrides"] = false.into();
                    demo["state"]["materials"] = json!(webview_settings::material_samples(&prefs));
                }
                if name == "release-pearl" {
                    demo["state"]["preferences"]["accent"] =
                        json!({"hue":287,"chroma":0.006,"lightness":0.86});
                } else if name.ends_with("-amber") {
                    demo["state"]["preferences"]["accent"] =
                        json!({"hue":78,"chroma":0.15,"lightness":0.82});
                }
                demo["state"]["writable"] = true.into();
                demo["state"]["preferences"]["dock_suite"] =
                    json!(render::DockSuiteIcons::all(true));
                if name == "finish" || name == "corners" {
                    demo["state"]["preferences"]["material"] = "DarkLiquidGlass".into();
                    demo["state"]["preferences"]["surface_overrides"] = false.into();
                    demo["state"]["preferences"]["preview_layout"] = "Hidden".into();
                }
                if tab == 1 {
                    demo["state"]["preferences"]["dock_shape"] = "Pill".into();
                    demo["state"]["preferences"]["material"] = if appearance == "Light" {
                        "LightLiquidGlass".into()
                    } else {
                        "DarkLiquidGlass".into()
                    };
                    demo["state"]["preferences"]["surface_overrides"] = false.into();
                }
                if tab == 6 {
                    // Exercise every hardware glyph including devices absent on the build PC.
                    demo["state"]["preferences"]["settings_icons"] =
                        (name != "controls-mono").into();
                    demo["state"]["preferences"]["tint_settings_icons"] =
                        (name == "controls-tinted").into();
                    demo["state"]["preferences"]["preview_layout"] = "Hidden".into();
                    for device in demo["state"]["controls"].as_array_mut().unwrap() {
                        device["status"] = match device["id"].as_str().unwrap_or_default() {
                            "OutputDevice" => "Studio speakers",
                            "Volume" => "42%",
                            "Brightness" => "70%",
                            "Ethernet" => "1 Gbps",
                            "Media" | "Lock" | "DisplayOff" => "",
                            "MicMute" => "Off",
                            _ => "On",
                        }
                        .into();
                    }
                }
                if name.starts_with("release") || name.starts_with("confirm") {
                    demo["state"]["update"]["ready"] = name.starts_with("confirm").into();
                    demo["state"]["update"]["available"] = json!({"tag":"v0.2.0","size":4800000,"notes":"## Example release\n- Improved **keyboard navigation** in Settings\n- Adjusted previews on compact displays"});
                }
                export_taskbar::capture_settings(
                    dir,
                    demo,
                    json!({"assets":{"icons":preview_icons}}),
                    "--studio-review",
                    json!({"tab":tab,"capture":true,"overview":!matches!(name, "finish"|"corners"|"customization"|"focus-widgets"|"focus-shortcuts"|"focus-integrated"|"focus-compact"),"section":match name {
                        "focus-hub"|"focus-shortcuts"=>"hub_shortcuts","focus-browse"=>"search_category",
                        "focus-widgets"|"focus-integrated"|"focus-compact"=>"dock_widget_style",
                        "finish"=>"glass","corners"=>"corner_style","customization"=>"settings_icons",
                        "menu-amber"|"focus-menu"=>"settings_search",
                        "focus"=>"interface_style","focus-options"|"focus-soft"=>"focus_tone",
                        "transcript"|"focus-transcript"=>"voice_live_preview","audio"=>"speech","dictionary"=>"phrases",_=>""
                    }}),
                )?;
                fs::copy(
                    dir.join(format!(
                        "phase15_settings_{}.png",
                        crate::webview_settings::PAGES[tab]
                    )),
                    dir.join(format!("studio-{name}.png")),
                )?;
            }
            for (section, name) in [
                ("phrases", "dictionary"),
                ("voice_cleanup_style", "writing"),
                ("review_edits", "editing"),
                ("circle", "circle"),
                ("voice_models", "models"),
            ] {
                export_taskbar::capture_settings(
                    dir,
                    state.clone(),
                    json!({"assets":{"icons":{}}}),
                    "--voice-cloud-review",
                    json!({"tab":4,"capture":true,"section":section}),
                )?;
                fs::copy(
                    dir.join("phase15_settings_voice.png"),
                    dir.join(format!("settings-{name}-2x.png")),
                )?;
            }
        }
        export_taskbar::capture_settings(
            dir,
            state,
            json!({"assets":{"icons":{}}}),
            if local {
                "--voice-local-review"
            } else {
                "--voice-cloud-review"
            },
            json!({"tab":4,"capture":true}),
        )?;
        fs::copy(
            dir.join("phase15_settings_voice.png"),
            dir.join(if local {
                "settings-voice-local-2x.png"
            } else {
                "settings-voice-cloud-2x.png"
            }),
        )?;
    }
    Ok(())
}
