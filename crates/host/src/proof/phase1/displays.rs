//! Proof of the shell across displays, and of the Dock's shortcuts and
//! widgets. It runs on the displays that are really connected: it places
//! a Dock on each, moves the pointer's effect onto one at a time, takes a
//! display away and brings it back a hundred times, and measures the shell
//! at rest with every widget listening.
//!
//! Nothing here moves the pointer, focuses a window, opens a folder,
//! changes the volume or empties anything: the process is never armed.
use super::*;
use items::System;
use storage::DockItem;

fn visible(h: HWND) -> bool {
    unsafe { IsWindowVisible(h).as_bool() }
}
fn shown(surface: &Surface) -> bool {
    surface.shown && visible(surface.hwnd())
}
/// Whether every Dock and Notch on screen sits on the display it belongs
/// to, wherever the pointer is.
fn placed(app: &App) -> bool {
    let order = app.connected();
    let rects: Vec<RECT> = order.iter().map(|s| app.screens[*s].rect).collect();
    let own = |surface: &Surface, n: usize| {
        !shown(surface) || screens::display_of(surface.bounds, &rects) == Some(n)
    };
    order.iter().enumerate().all(|(n, s)| {
        let screen = &app.screens[*s];
        screen.dock.as_ref().is_none_or(|d| own(&d.0, n))
            && screen.notch.as_ref().is_none_or(|x| own(&x.0, n))
    })
}
/// The tallest icon of a display's Dock, in resting icons: 1 at rest.
fn raised(app: &App, s: usize) -> f32 {
    let dock = app.screens[s].dock();
    let tallest = dock
        .layout()
        .slots
        .iter()
        .map(|slot| slot.size)
        .fold(0., f32::max);
    tallest / dock.metrics().icon
}
fn frames(app: &mut App, count: usize) -> AnyResult<()> {
    for _ in 0..count {
        app.tick(1. / 60.)?;
        pump()
    }
    Ok(())
}
/// Send one message to every window of the shell, as Windows does for a
/// display change, and count the layout passes they ask for.
fn asked(app: &App, message: u32, rounds: usize) -> usize {
    let mut windows = vec![app.search.hwnd(), app.menu.hwnd()];
    for screen in &app.screens {
        windows.extend(screen.dock.as_ref().map(|d| d.0.hwnd()));
        windows.extend(screen.notch.as_ref().map(|n| n.0.hwnd()))
    }
    let mut count = 0;
    unsafe {
        for _ in 0..rounds {
            for h in &windows {
                SendMessageW(*h, message, Some(WPARAM(0)), Some(LPARAM(0)));
            }
        }
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, native::REFLOW, native::REFLOW, PM_REMOVE).as_bool() {
            count += 1
        }
    }
    native::reflowed();
    count
}
fn rows(items: &[menu::Item]) -> Value {
    items
        .iter()
        .map(|i| {
            let mut row = json!({"label":i.label()});
            if i.checked() {
                row["on"] = json!(true)
            }
            if i.destructive() {
                row["destructive"] = json!(true)
            }
            row
        })
        .collect()
}
pub(super) fn displays(app: &mut App) -> AnyResult<Value> {
    let real = screens::displays();
    let saved = app.bar.prefs.clone();
    app.layout()?;
    pump();
    let order = app.connected();
    let two = real.len() >= 2 && order.len() == real.len();
    let names: Vec<_> = order
        .iter()
        .map(|s| {
            let d = &app.screens[*s];
            json!({"name":d.name,"edid":d.key.edid,"primary":d.primary,"scale":d.scale,
                "rect":[d.rect.left,d.rect.top,d.rect.right,d.rect.bottom],
                "work":[d.work.left,d.work.top,d.work.right,d.work.bottom]})
        })
        .collect();

    // The defaults: a Dock on every display, the Notch on the main one.
    let docks = app.docks();
    let dock_windows: Vec<isize> = docks
        .iter()
        .map(|s| app.screens[*s].dock_surface().hwnd().0 as isize)
        .collect();
    let mut distinct = dock_windows.clone();
    distinct.sort_unstable();
    distinct.dedup();
    let live_docks = docks
        .iter()
        .filter(|s| shown(app.screens[**s].dock_surface()))
        .count();
    let notches: Vec<usize> = (0..app.screens.len())
        .filter(|s| app.screens[*s].notch.as_ref().is_some_and(|n| shown(&n.0)))
        .collect();
    let routed = docks
        .iter()
        .all(|s| app.role(app.screens[*s].dock_surface().hwnd()) == Some(Role::Dock(*s)))
        && notches
            .iter()
            .all(|s| app.role(app.screens[*s].notch_surface().hwnd()) == Some(Role::Notch(*s)));
    let same_pins = docks.iter().all(|s| {
        let (a, b) = (&app.screens[*s].dock().apps, &app.dock().apps);
        a.len() == b.len()
            && a.iter().zip(b).all(|(x, y)| {
                x.id == y.id
                    && x.windows == y.windows
                    && match (&x.icon, &y.icon) {
                        // One picture, shared: not a copy for each display.
                        (Some(p), Some(q)) => std::sync::Arc::ptr_eq(p, q),
                        (None, None) => true,
                        _ => false,
                    }
            })
    });
    let defaults = two
        && live_docks == order.len()
        && distinct.len() == order.len()
        && notches.len() == 1
        && app.screens[notches[0]].primary
        && routed
        && same_pins
        && placed(app)
        && app.drop_preview();

    // The pointer on one display's Dock raises that Dock alone.
    let mut hover = json!({});
    let mut independent = two;
    if two {
        for (here, there) in [(order[0], order[1]), (order[1], order[0])] {
            let at = app.screens[here]
                .dock()
                .center(app.screens[here].dock().suite_count() + 1);
            let dock = app.screens[here].dock_mut();
            dock.hover = Some(at);
            app.screens[here].dock_surface_mut().dirty = true;
            frames(app, 40)?;
            let (up, still) = (raised(app, here), raised(app, there));
            let other = app.screens[there].dock();
            let quiet = other.hover.is_none()
                && other.amounts.iter().all(|a| a.x == 0.)
                && !app.screens[there].dock_surface().motion;
            independent &= up > 1.2 && (still - 1.).abs() < 1e-4 && quiet;
            hover[app.screens[here].name.as_str()] =
                json!({"raised":up,"other_display":still,"other_untouched":quiet});
            app.screens[here].dock_mut().hover = None;
            app.screens[here].dock_surface_mut().dirty = true;
            frames(app, 90)?;
            independent &= (raised(app, here) - 1.).abs() < 1e-3
        }
    }

    // One change of the displays is told to every window, several times.
    // It asks for one layout pass. A change of the clock asks for none.
    let reflows = json!({
        "display_change_x3":asked(app, WM_DISPLAYCHANGE, 3),
        "setting_change_x3":asked(app, WM_SETTINGCHANGE, 3),
        "time_change_x3":asked(app, WM_TIMECHANGE, 3),
    });
    let debounced = reflows["display_change_x3"] == 1
        && reflows["setting_change_x3"] == 1
        && reflows["time_change_x3"] == 0;

    // Take the second display away and bring it back, with the Dock and
    // the Notch set every way they can be. Windows are pooled: none is
    // made after the first round, and none is left behind.
    let second = real.get(1).map(|d| d.key.clone());
    let modes = [
        Screens::All,
        Screens::Primary,
        second.map_or(Screens::Primary, |key| Screens::Monitor { key }),
        Screens::Active,
    ];
    let pool = app.screens.len();
    let cycle = |app: &mut App, n: usize| -> AnyResult<bool> {
        app.bar.prefs.dock_screens = modes[n % modes.len()].clone();
        app.bar.prefs.notch_screens = if n.is_multiple_of(2) {
            Screens::All
        } else {
            Screens::Primary
        };
        app.displays = Some(real[..1].to_vec());
        app.layout()?;
        pump();
        let gone = app.connected().len() == 1
            && app.screens.iter().filter(|s| !s.connected).all(|s| {
                // Hidden, and its picture given back.
                s.dock
                    .as_ref()
                    .is_none_or(|d| !shown(&d.0) && d.0.cache.is_none())
                    && s.notch
                        .as_ref()
                        .is_none_or(|x| !shown(&x.0) && x.0.cache.is_none())
            })
            && placed(app);
        app.displays = Some(real.clone());
        app.layout()?;
        pump();
        Ok(gone && app.connected().len() == real.len() && placed(app))
    };
    let mut reflowed = two;
    if two {
        for n in 0..modes.len() {
            reflowed &= cycle(app, n)?
        }
    }
    let (layouts, before) = (app.layouts, Stats::read()?);
    let mut samples = vec![];
    if two {
        for n in 0..100 {
            reflowed &= cycle(app, n)?;
            if n % 20 == 19 {
                let s = Stats::read()?;
                samples.push(json!([n + 1, s.gdi, s.user, s.handles]))
            }
        }
    }
    let after = Stats::read()?;
    let passes = app.layouts - layouts;
    let pooled = app.screens.len() == pool;
    app.bar.prefs = saved.clone();
    app.displays = None;
    app.layout()?;
    pump();
    let leaks = [
        after.gdi as i64 - before.gdi as i64,
        after.user as i64 - before.user as i64,
        after.handles as i64 - before.handles as i64,
    ];
    let leak_free = leaks.iter().all(|v| *v <= 0);

    // A full-screen app on one display steps that display's Dock aside,
    // and its Notch while the Notch rests. The other display keeps both.
    let mut covers = json!({});
    let mut stepped = two;
    if two {
        let (p, q) = (order[0], order[1]);
        let dock = |app: &App, s: usize| shown(app.screens[s].dock_surface());
        let notch = |app: &App, s: usize| shown(app.screens[s].notch_surface());
        app.covers = Some(vec![false, true]);
        app.check_covers()?;
        let second_only = dock(app, p) && notch(app, p) && !dock(app, q);
        app.covers = Some(vec![true, false]);
        app.check_covers()?;
        let first_only = !dock(app, p) && !notch(app, p) && dock(app, q);
        // A Notch that is listening comes out, and steps back at rest.
        app.notch_at = p;
        app.voice(avatar::Mood::Listening);
        let working = notch(app, p) && !dock(app, p);
        app.island_state(State::Rest);
        let resting = !notch(app, p);
        // With the setting off nothing steps aside.
        app.bar.prefs.hide_on_fullscreen = false;
        app.check_covers()?;
        let off = dock(app, p) && notch(app, p) && dock(app, q);
        app.bar.prefs.hide_on_fullscreen = true;
        app.check_covers()?;
        let on_again = !dock(app, p);
        app.covers = Some(vec![false; order.len()]);
        app.check_covers()?;
        let back = dock(app, p) && notch(app, p) && dock(app, q) && placed(app);
        stepped = second_only && first_only && working && resting && off && on_again && back;
        covers = json!({"second_display_only":second_only,"first_display_only":first_only,
            "listening_notch_stays":working,"resting_notch_hides":resting,
            "setting_off_shows_all":off,"restored":back});
        app.reset_islands();
        app.layout()?
    }
    // What the desktop really shows now, read once and changed by nothing.
    let rects: Vec<RECT> = order.iter().map(|s| app.screens[*s].rect).collect();
    covers["desktop_now"] = json!(screens::fullscreen(&rects));
    // The rest of the proof draws every surface, whatever the user has open.
    app.covers = Some(vec![false; order.len()]);

    // Every shortcut and widget on the Dock, with the real listeners in
    // place: the shell's own report of the bin, and Windows' own report of
    // the volume. Then the shell at rest, measured for twenty seconds.
    let pins = app.bar.pins.0.clone();
    for id in [
        shortcuts::RECYCLE_BIN,
        shortcuts::THIS_PC,
        dock::VOLUME,
        dock::MEDIA,
        dock::SYSTEM,
    ] {
        if let Some(item) = DockItem::built_in(id) {
            app.bar.pins.insert(usize::MAX, item);
        }
    }
    let spacer = app.bar.pins.new_spacer(SpacerStyle::Divider);
    app.bar.pins.insert(2, spacer);
    app.items.live = true;
    app.sync_items();
    app.bar.queue_icons();
    app.sync_icons(true);
    let end = now() + 1.;
    while now() < end {
        native::wait(None, Some(0.05), HANDLE::default())?;
        pump();
        app.poll_items()
    }
    let (bin_watch, volume_listener) = app.items.listening();
    let widget_tiles = app.dock().apps.len();
    // The pointer arriving on the Storage widget reads the drives and the
    // network once, on a worker, and the card shows what was read.
    let s = app.dock_at;
    app.hover_item(s, Some(dock::SYSTEM.into()))?;
    let end = now() + 3.;
    while now() < end && app.items.system.is_none() {
        native::wait(None, Some(0.02), HANDLE::default())?;
        pump();
        app.poll_items()
    }
    let system = app.items.system.clone().unwrap_or_default();
    let card_lines: Vec<_> = app
        .card
        .as_ref()
        .map(|c| c.lines.clone())
        .unwrap_or_default()
        .iter()
        .map(|l| json!({"label":l.label,"value":l.value}))
        .collect();
    let card_shown = app.card.is_some() && shown(&app.menu);
    app.hover_item(s, None)?;
    frames(app, 30)?;
    let card_gone = app.card.is_none() && app.exiting_card.is_none() && !shown(&app.menu);
    let drives: Vec<String> = system.drives.iter().map(|d| d.label()).collect();
    let safe = !drives.is_empty()
        && drives.iter().all(|d| !d.eq_ignore_ascii_case("D:"))
        && recycle::roots()
            .iter()
            .all(|r| files::drive_root(r) && !r.to_string_lossy().starts_with('D'));
    let rest = idle(app, None, None)?;
    let timers = [app.reflow_at, app.items.bin_at]
        .into_iter()
        .chain(app.cover_at)
        .flatten()
        .count();
    app.items.live = false;
    app.bar.pins.0 = pins;
    app.sync_items();
    app.bar.queue_icons();
    app.sync_icons(true);
    let listeners_released = app.items.listening() == (false, false);
    let widgets = bin_watch
        && volume_listener
        && card_shown
        && card_gone
        && safe
        && timers == 0
        && listeners_released
        && !hardware::armed()
        && rest["ws_gate"] == "pass"
        && rest["cpu_gate"] == "pass"
        && rest["process_gate"] == "pass";

    let gate = defaults && independent && debounced && reflowed && pooled && leak_free && stepped;
    Ok(json!({
        "displays":names,"display_count":order.len(),
        "defaults":{"dock":saved.dock_screens,"notch":saved.notch_screens,
            "search":saved.search_screen,"hide_on_fullscreen":saved.hide_on_fullscreen},
        "live_docks":live_docks,"dock_windows":distinct.len(),"live_notches":notches.len(),
        "messages_routed_by_window":routed,"pins_and_icons_shared":same_pins,
        "each_surface_on_its_own_display":defaults,
        "independent_hover":hover,"independent_hover_gate":status(independent),
        "reflow_requests":reflows,"reflow_debounce_gate":status(debounced),
        "reflow":{"cycles":100,"layout_passes":passes,"window_pool":pool,"pool_grew":!pooled,
            "before":before,"after":after,"samples_gdi_user_handles":samples,
            "leaks":{"gdi":leaks[0],"user":leaks[1],"handles":leaks[2]},
            "gate":status(reflowed && pooled && leak_free)},
        "fullscreen":covers,"fullscreen_gate":status(stepped),
        "widgets":{"tiles":widget_tiles,"bin_change_listener":bin_watch,
            "volume_listener":volume_listener,"pending_timers_at_rest":timers,
            "bin":{"items":app.items.bin.items,"roots":recycle::roots()},
            "volume":{"present":app.items.level.present},
            "storage_card":card_lines,"storage_card_shown_on_hover":card_shown,
            "storage_card_hidden_on_leave":card_gone,"drives_read":drives,
            "network":{"name":system.link().0,"speed":system.link().1},
            "excluded_drive_untouched":safe,"listeners_released":listeners_released,
            "idle":rest,"gate":status(widgets)},
        "menus":{"dock":rows(&menu::surface_items(saved.show_clock)),
            "add_shortcut":rows(&menu::shortcut_items(|_| false)),
            "add_widget":rows(&menu::widget_items(|_| false)),
            "recycle_bin":rows(&menu::shortcut_menu("Recycle Bin", Some(true), true)),
            "empty_confirm":rows(&menu::confirm_empty_items("24 items")),
            "volume":rows(&menu::volume_menu(false)),"media":rows(&menu::media_menu(true))},
        "gate":status(gate),"widgets_gate":status(widgets)
    }))
}
/// The Dock with every kind of item on it, the menus that add and manage
/// them, and Search picking an app for the Dock, as stills.
pub(super) fn items_showcase(app: &mut App, out: &Path, bg: &Image) -> AnyResult<()> {
    let (k, n) = (app.dock_at, app.notch_at);
    let saved = (
        app.bar.pins.0.clone(),
        app.items.bin,
        app.items.level,
        app.items.system.clone(),
        app.screens[n].island().playing,
    );
    // Four apps, then the shortcuts this PC can show, then the widgets.
    let mut pins = storage::Pins(
        saved
            .0
            .iter()
            .filter(|p| p.kind.launches())
            .take(4)
            .cloned()
            .collect(),
    );
    let divider = pins.new_spacer(SpacerStyle::Divider);
    pins.insert(usize::MAX, divider);
    for id in [
        shortcuts::THIS_PC,
        "shortcut:downloads",
        "shortcut:control-panel",
        "shortcut:settings",
        shortcuts::SHOW_DESKTOP,
        shortcuts::RECYCLE_BIN,
    ] {
        // A folder kept on the excluded drive has no picture to show.
        if shortcuts::find(id).is_some_and(|s| s.icon(false).is_some()) {
            pins.insert(usize::MAX, DockItem::built_in(id).unwrap());
        }
    }
    let gap = pins.new_spacer(SpacerStyle::Gap);
    pins.insert(usize::MAX, gap);
    for id in storage::WIDGETS {
        pins.insert(usize::MAX, DockItem::built_in(id).unwrap());
    }
    app.bar.pins = pins;
    // Stand-ins for what changes from minute to minute. The drives and the
    // network on the card are this PC's, read once.
    app.items.bin = recycle::Bin {
        items: 24,
        bytes: 3 << 30,
    };
    app.items.level = volume::Level {
        level: 0.62,
        muted: false,
        present: true,
    };
    app.items.system = Some(System::read());
    app.screens[n].island_mut().playing = true;
    app.bar.queue_icons();
    app.sync_icons(true);
    let bin = app.screens[k].dock().suite_count()
        + app.bar.pins.position(shortcuts::RECYCLE_BIN).unwrap();
    let dock = app.screens[k].dock_mut();
    dock.hover = None;
    dock.update(1., true);
    // The bin lit as a file is dragged onto it.
    dock.drop_on = Some(bin);
    dock.update(1., true);
    // The same Dock on Light Liquid Glass, with a widget under the pointer:
    // drawn on a layer of its own, over a blurred stand-in for the desktop.
    let (w, h) = (1700., 1190.);
    let (dx, dy) = ((w - dock::WIDTH) / 2., 1010. - dock::FLOOR - 14.);
    let pale_y = dy + 180.;
    let pale = {
        let saved = app.bar.prefs.clone();
        app.bar.prefs.material = Material::LightLiquidGlass;
        app.bar.prefs.surface_overrides = false;
        app.apply_preferences();
        let widget =
            app.screens[k].dock().suite_count() + app.bar.pins.position(dock::VOLUME).unwrap_or(0);
        let dock = app.screens[k].dock_mut();
        // The ring and the lift, without a tip that would cover the label.
        dock.previewing = true;
        dock.hover = Some(dock.center(widget));
        dock.update(1., true);
        let (dock, palette) = (app.screens[k].dock(), app.palettes[DOCK]);
        let picture = app.renderer.snapshot(dock::WIDTH, dock::HEIGHT, 2., |c| {
            dock.draw(c, palette, &app.clock)
        })?;
        let outline = dock.outline();
        app.bar.prefs = saved;
        app.apply_preferences();
        let dock = app.screens[k].dock_mut();
        dock.previewing = false;
        dock.hover = None;
        dock.update(1., true);
        (picture, outline, blurred(bg, 44))
    };
    let pinned = |id: &str| app.bar.pins.position(id).is_some();
    let menus = vec![
        (
            "Right-click the Dock",
            menu::surface_items(true),
            None,
            (60., 96.),
        ),
        (
            "Add Shortcut  ·  ticked when on the Dock",
            menu::shortcut_items(pinned),
            Some(8),
            (384., 96.),
        ),
        (
            "Add Widget",
            menu::widget_items(pinned),
            Some(3),
            (708., 96.),
        ),
        (
            "Recycle Bin  ·  24 items",
            menu::shortcut_menu("Recycle Bin", Some(true), true),
            Some(1),
            (60., 500.),
        ),
        (
            "Empty  ·  asks first, allowed drives only",
            menu::confirm_empty_items(&app.items.bin.count()),
            Some(1),
            (384., 500.),
        ),
        (
            "Volume widget",
            menu::volume_menu(false),
            None,
            (708., 500.),
        ),
        (
            "Mini Media widget",
            menu::media_menu(true),
            None,
            (1032., 500.),
        ),
    ]
    .into_iter()
    .map(|(label, rows, selected, (x, y))| {
        let mut m = menu::Menu::new(rows, Some(menu::CHROME), 0);
        (m.x, m.y) = (x, y);
        if let Some(i) = selected {
            m.selected = i;
            m.hover = Some(i)
        }
        m.update(1., true);
        (label, m)
    })
    .collect::<Vec<_>>();
    let system = app.items.system.clone().unwrap_or_default();
    let mut card = menu::Card::new("Storage & Network", system.lines(true), (k, 0));
    (card.x, card.y) = (1032., 96.);
    card.reveal = Spring::new(1.);
    let mut this_pc = menu::Card::new("This PC", system.lines(false), (k, 0));
    (this_pc.x, this_pc.y) = (1356., 96.);
    this_pc.reveal = Spring::new(1.);
    let hue = app.bar.hue;
    let shown = app.screens[k].dock();
    app.renderer.png(
        &out.join("phase1_dock_widgets_and_menus.png"),
        w as u32,
        h as u32,
        |c| {
            c.image(bg, 0., 0., w, h * 1.05);
            c.fill(0., 0., w, h, 0., 0x050506, 0.5);
            c.text(
                "Dock items  ·  apps, divider, Windows shortcuts, spacer, Volume, Mini Media, Storage & Network, clock",
                60.,
                40.,
                1400.,
                15.,
                1,
                WHITE,
            );
            for (label, m) in &menus {
                c.text(label, m.x + 4., m.y - 16., 320., 12., 0, LIGHT);
                m.draw(c)
            }
            for (label, card) in [
                ("Storage & Network  ·  read once on hover", &card),
                ("This PC  ·  allowed drives on hover", &this_pc),
            ] {
                c.text(label, card.x + 4., card.y - 16., 320., 12., 0, LIGHT);
                card.draw(c, hue)
            }
            c.text(
                "A file dragged onto the Recycle Bin lights it and moves there, undoably",
                dx + 300.,
                dy + 44.,
                700.,
                12.,
                0,
                LIGHT,
            );
            c.local(dx, dy, 1., || {
                shown.draw(c, app.palettes[DOCK], &app.clock)
            });
            c.text(
                "Light Liquid Glass  ·  the same items in dark ink, the Volume widget under the pointer",
                dx + 300.,
                pale_y + 44.,
                700.,
                12.,
                0,
                LIGHT,
            );
            let (picture, outline, soft) = &pale;
            c.local(dx, pale_y, 1., || {
                if let Some(s) = c.shape_of(outline, true) {
                    c.image_in(&s, soft, -dx, -pale_y, w, h * 1.05);
                    c.solid(&s, 0x050506, 0.5, 0.)
                }
            });
            c.image(picture, dx, pale_y, dock::WIDTH, dock::HEIGHT)
        },
    )?;
    let dock = app.screens[k].dock_mut();
    dock.drop_on = None;
    dock.update(1., true);

    // Search picking for the Dock: the chip, apps and folders alone, and
    // what is already on the Dock marked.
    app.bar.enter_pin_mode(usize::MAX);
    // Type the start of an app that is on the Dock, so the list holds one
    // marked Pinned beside others that can be added. Where that leaves
    // nothing to add, the whole list is shown.
    let mixed = |app: &App| {
        let s = &app.bar.search;
        let any = |pinned: bool| {
            s.hits
                .iter()
                .filter_map(|h| s.entry(h.id))
                .any(|e| app.bar.pinned(e) == pinned)
        };
        any(true) && any(false)
    };
    let typed = app
        .bar
        .pins
        .0
        .iter()
        .find(|p| p.kind.launches())
        .and_then(|p| app.bar.inventory.apps.iter().find(|a| a.id == p.id))
        .map(|a| a.name.chars().take(2).collect::<String>().to_lowercase());
    if let Some(q) = typed {
        app.bar.set(&q);
        if !mixed(app) {
            app.bar.set("")
        }
    }
    let at = app
        .bar
        .search
        .hits
        .iter()
        .position(|h| {
            app.bar
                .search
                .entry(h.id)
                .is_some_and(|e| !app.bar.pinned(e))
        })
        .unwrap_or(0);
    app.bar.select(at);
    app.bar.update(1., true);
    app.bar.reveal = Spring::new(1.);
    app.bar.queue_icons();
    app.sync_icons(true);
    app.bar.update(1., true);
    let pinnable = app.bar.search.hits.iter().all(|h| {
        app.bar
            .search
            .entry(h.id)
            .is_some_and(|e| matches!(e.kind, search::Kind::App | search::Kind::File))
    });
    if !pinnable || app.bar.search.hits.is_empty() || app.bar.primary() != "Add" {
        return Err("Pin mode listed something that cannot be pinned".into());
    }
    let (w, h) = (1120., 780.);
    let (dx, dy) = ((w - dock::WIDTH) / 2., h - dock::FLOOR - 14.);
    let shown = app.screens[k].dock();
    app.renderer
        .png(&out.join("phase1_pin_mode.png"), w as u32, h as u32, |c| {
            c.image(bg, 0., 0., w, h * 1.05);
            c.fill(0., 0., w, h, 0., 0x050506, 0.46);
            c.local((w - 740.) / 2., 24., 1., || {
                app.bar.draw(c, app.palettes[SEARCH])
            });
            c.local(dx, dy, 1., || shown.draw(c, app.palettes[DOCK], &app.clock))
        })?;
    app.bar.leave_pin_mode();
    app.bar.set("");
    // Put back what the stills stood in for.
    (app.bar.pins.0, app.items.bin, app.items.level) = (saved.0, saved.1, saved.2);
    app.items.system = saved.3;
    app.screens[n].island_mut().playing = saved.4;
    app.bar.queue_icons();
    app.sync_icons(true);
    app.screens[k].dock_mut().update(1., true);
    Ok(())
}
