use super::*;

/// A tab that has been showing this many agents at work for a while.
pub(super) fn working(count: usize) -> Side {
    let mut side = Side {
        items: (0..count)
            .map(|i| Item {
                key: i as u64 + 1,
                title: format!("Session {i}"),
                brand: Some(Brand::Claude),
                target: Target::Agent(i),
                ..Default::default()
            })
            .collect(),
        away: false,
        reveal: Spring::new(1.),
        signal: SignalStyle::from_prefs(&Preferences::default(), VIOLET),
        ..Default::default()
    };
    side.update(0., true);
    side
}
/// Let everything come to rest, as it would on screen.
pub(super) fn settle(side: &mut Side) {
    let mut steps = 0;
    while side.update(1. / 120., false) {
        steps += 1;
        assert!(steps < 1200, "it never comes to rest")
    }
}
fn open(side: &mut Side, view: SideView) {
    side.turn_to(view);
    side.links = views::preview(view);
    side.lay();
    settle(side)
}
/// A session as the monitor lists it.
fn session(id: &str, state: Status, title: &str) -> AgentSession {
    AgentSession {
        id: id.into(),
        state,
        title: title.into(),
        ..Default::default()
    }
}
/// All of it as it stands, at 100%.
fn picture(r: &Renderer, n: &Side, skin: Palette) -> Image {
    r.snapshot(n.width(), n.high, 1., |c| n.draw(c, skin, VIOLET))
        .unwrap()
}
/// The middle of a target in the window.
fn middle(n: &Side, hit: Hit) -> (f32, f32) {
    let (x, y, ..) = n.shape();
    let (l, t, w, h) = n.target_box(hit).expect("it is there");
    (x + l + w / 2., y + t + h / 2.)
}

#[test]
fn side_sizes_fit_both_edges_at_display_dpi() {
    use NotchScale::*;
    let screen = RECT {
        left: -1440,
        top: -50,
        right: 0,
        bottom: 1150,
    };
    let mut m = Monitor {
        screen,
        work: RECT { top: -10, ..screen },
        scale: 1.5,
    };
    for size in [Small, Compact, Balanced, Expansive, Large, Wide] {
        for right in [false, true] {
            for place in [0., 0.5, 1.] {
                let p = placement(m, size, right, place, W);
                let (r, k) = (p.bounds, p.scale);
                assert_eq!(k, m.scale * size.factor());
                assert_eq!(r.right - r.left, (W * k).round() as i32);
                assert_eq!(r.bottom - r.top, (p.high * k).round() as i32);
                assert!(p.high >= H - 0.5 && p.high <= TALLEST + 0.5);
                assert!(r.top >= m.work.top && r.bottom <= m.work.bottom);
                assert!(if right {
                    r.right == screen.right
                } else {
                    r.left == screen.left
                });
                // The room above and below the panel moves no tab: its middle
                // is where a window of the least height would have it.
                let least = (H * k).round() as i32;
                let travel = (m.work.bottom - m.work.top - least) as f32;
                assert_eq!(p.span, travel);
                let tab = m.work.top + (travel * place).round() as i32 + least / 2;
                assert_eq!(r.top + (p.mid * k).round() as i32, tab);
            }
        }
    }
    // A small display takes a smaller panel, whole.
    let small = RECT {
        left: 0,
        top: 0,
        right: 900,
        bottom: 420,
    };
    (m.screen, m.work) = (small, small);
    for right in [false, true] {
        let r = placement(m, NotchScale::Max, right, 1., W).bounds;
        assert!(r.top >= 0 && r.bottom <= 420 && r.left >= 0 && r.right <= 900);
    }
}
#[test]
fn it_stands_beside_a_taskbar_on_its_own_edge() {
    let screen = RECT {
        left: 0,
        top: 0,
        right: 2560,
        bottom: 1440,
    };
    for (left, right) in [(62, 2560), (0, 2498)] {
        let work = RECT {
            left,
            right,
            ..screen
        };
        let m = Monitor {
            screen,
            work,
            scale: 1.,
        };
        let at = |edge| placement(m, NotchScale::default(), edge, 0.5, W).bounds;
        assert_eq!(at(false).left, left);
        assert_eq!(at(true).right, right);
    }
}
#[test]
fn all_views_and_pages_are_reachable_on_both_edges() {
    for right in [true, false] {
        for panel in [236., 280., 396.] {
            let mut n = working(7);
            n.right = right;
            (n.asked, n.room) = (panel, panel);
            n.limit = 2;
            open(&mut n, SideView::Tools);
            assert!(!n.pulsing());
            let (x, y, w, h, _) = n.shape();
            assert_eq!(w, panel);
            let (tx, ty, tw, th) = n.tabs_box();
            for (i, view) in SideView::ALL.iter().enumerate() {
                let at = (x + tx + (i as f32 + 0.5) * tw / 4., y + ty + th / 2.);
                assert_eq!(n.hit(at.0, at.1), Some(Hit::View(*view)));
            }
            // Two rows of tools, one at a time.
            for hit in [Hit::Next, Hit::Previous, Hit::Pin, Hit::Foot] {
                let at = middle(&n, hit);
                assert_eq!(n.hit(at.0, at.1), Some(hit));
            }
            let at = middle(&n, Hit::Row(1));
            assert_eq!(n.hit(at.0, at.1), Some(Hit::Row(1)));
            assert!(n.page.turn(true));
            assert!(!n.page.turn(true));
            settle(&mut n);
            assert_eq!(n.hit(at.0, at.1), Some(Hit::Row(4)));
            assert!(n.page.turn(false) && n.page.to == 0.);
            // Everything that can be pressed is large enough to aim at.
            for hit in [Hit::Next, Hit::Pin, Hit::Foot, Hit::Row(0), Hit::Start(5)] {
                let (_, _, w, h) = n.target_box(hit).unwrap();
                assert!(w >= 24. && h >= 24., "{hit:?} {w}x{h}");
            }
            assert!(h <= n.high - 30.);
        }
    }
}
#[test]
fn only_the_pin_pins() {
    for right in [false, true] {
        let mut n = working(3);
        n.right = right;
        open(&mut n, SideView::Live);
        let (x, y, w, _, _) = n.shape();
        let (l, t, pw, ph) = n.pin_box();
        for i in 0..(w as usize) {
            for j in 0..(HEAD as usize + 6) {
                let (dx, dy) = (i as f32 + 0.5, j as f32 + 0.5);
                let on = (l..l + pw).contains(&dx) && (t..t + ph).contains(&dy);
                assert_eq!(n.hit(x + dx, y + dy) == Some(Hit::Pin), on, "{dx} {dy}");
            }
        }
    }
}
#[test]
fn rows_answer_where_they_are_drawn_in_every_view() {
    // On a display with room, and on one with only just enough.
    for (limit, high) in (2..=ROWS).flat_map(|l| [(l, TALLEST), (l, H)]) {
        for view in [SideView::Ask, SideView::Notes, SideView::Live] {
            let mut n = working(9);
            (n.limit, n.high, n.mid) = (limit, high, high / 2.);
            open(&mut n, view);
            assert!(n.panel_height() <= high - 30.);
            let (from, to) = n.page.range();
            assert!(from == 0 && to < n.count());
            for i in from..=to {
                let (l, t, w, h) = n.target_box(Hit::Row(i)).unwrap();
                let (x, y, ..) = n.shape();
                for (dx, dy) in [(1., 1.), (w - 1., h - 1.)] {
                    assert_eq!(n.hit(x + l + dx, y + t + dy), Some(Hit::Row(i)));
                }
            }
        }
    }
    // Fewer answers leave more room for each.
    let mut n = working(0);
    open(&mut n, SideView::Ask);
    assert!(n.page.slots[0].more > 1);
}
#[test]
fn the_wheel_and_the_pager_reach_every_row_and_stop_at_whole_ones() {
    let mut n = working(11);
    open(&mut n, SideView::Live);
    let mut seen = [false; 11];
    loop {
        let (from, to) = n.page.range();
        seen[from..=to].fill(true);
        settle(&mut n);
        let top = n.page.scroll.x;
        assert!(n.page.slots.iter().any(|s| s.y == top) || top == n.page.rest());
        if !n.page.turn(true) {
            break;
        }
    }
    assert!(seen.iter().all(|s| *s));
    while n.page.nudge(false) {}
    assert_eq!(n.page.to, 0.);
    assert!(n.page.nudge(true) && n.page.to == n.page.slots[1].y);
}
#[test]
fn the_tab_and_the_panel_both_grow_out_of_the_edge() {
    let mut n = working(2);
    let (x, y, w, h, _) = n.shape();
    let tall = MARK + PITCH + 24.;
    assert!(x == 0. && w == RAIL && h == tall && y == n.mid - tall / 2.);
    assert_eq!(n.hit(6., n.mid), Some(Hit::Tab));
    assert_eq!(n.hit(RAIL + 2., n.mid), None);
    // With nothing at work it is a slim grip.
    let idle = working(0);
    let (x, _, w, h, _) = idle.shape();
    assert!(x + w == TAB && h == 48.);
    n.right = true;
    let (x, _, w, _, _) = n.shape();
    assert!(x == W - RAIL && x + w == W);
    assert_eq!(n.hit(W - 6., n.mid), Some(Hit::Tab));
    open(&mut n, SideView::Live);
    let (x, y, w, h, _) = n.shape();
    assert_eq!((x, w), (W - PANEL, PANEL));
    assert!((h - (HEAD + 2. * ROW + FOOT)).abs() < 0.01);
    assert_eq!(n.hit(x + 60., y + HEAD + 10.), Some(Hit::Row(0)));
    assert_eq!(n.hit(x + 60., y + HEAD + ROW + 10.), Some(Hit::Row(1)));
    assert_eq!(n.hit(x + 24., y + 24.), Some(Hit::Pin));
    assert_eq!(n.hit(x + 60., y + h - 20.), Some(Hit::Foot));
    n.right = false;
    let (x, y, _, _, _) = n.shape();
    assert_eq!(x, 0.);
    assert_eq!(n.hit(x + PANEL - 24., y + 24.), Some(Hit::Pin));
    // At the end of its edge the panel stays inside the window.
    n.mid = n.high - 60.;
    let (_, y, _, h, _) = n.shape();
    assert_eq!(y + h, n.high - 15.);
}
#[test]
fn the_shoulders_follow_the_setting_and_stay_in_the_window() {
    for right in [false, true] {
        for shoulder in [
            NotchShoulder::Tight,
            NotchShoulder::Natural,
            NotchShoulder::Broad,
        ] {
            let mut n = working(9);
            (n.right, n.shoulder) = (right, shoulder);
            let shut = n.outline().bounds();
            open(&mut n, SideView::Live);
            let wide = n.outline().bounds();
            for (x, y, w, h) in [shut, wide] {
                let foot = y + h;
                assert!(y >= -0.01 && foot <= n.high + 0.01, "{shoulder:?} {y} {h}");
                assert!(x >= -0.01 && x + w <= W + 0.01);
            }
        }
    }
    let tall = |shoulder| {
        let n = Side {
            shoulder,
            ..working(3)
        };
        n.outline().bounds().3
    };
    assert!(tall(NotchShoulder::Tight) < tall(NotchShoulder::Natural));
    assert!(tall(NotchShoulder::Natural) < tall(NotchShoulder::Broad));
}
/// The page draws the body of its preview itself, with these numbers.
#[test]
fn settings_draws_the_same_body() {
    let page = include_str!("../../../../ui/src/SidePreview.svelte");
    for curve in [
        NotchShoulder::Tight,
        NotchShoulder::Natural,
        NotchShoulder::Broad,
    ] {
        let (shut, open) = figure::shoulders(curve);
        let pair = format!("{curve:?}: [{shut}, {open}]");
        assert!(page.contains(&pair), "{pair}")
    }
    assert!(page.contains(&format!("HEAD = {HEAD}\n")))
}
#[test]
fn it_is_pulled_out_of_its_tab_with_something_always_in_it() {
    let (r, _) = headless(16, 16).unwrap();
    for style in [
        InterfaceStyle::Sable,
        InterfaceStyle::Dither,
        InterfaceStyle::Focus,
    ] {
        let (skin, prefs) = sheets::skin(Material::DarkLiquidGlass, style);
        for right in [false, true] {
            let mut n = working(3);
            sheets::dress(&mut n, &skin, &prefs);
            n.right = right;
            for open in [true, false] {
                n.open = open;
                let mut led = false;
                loop {
                    let on = n.update(1. / 60., false);
                    // The width leads out, and the height leads back in.
                    led |= if open {
                        n.grow.x > n.rise.x + 0.05
                    } else {
                        n.rise.x < n.grow.x - 0.05
                    };
                    let image = picture(&r, &n, skin);
                    let lit = image.pixels.as_chunks::<4>().0;
                    // Signs or words are far brighter than the body.
                    assert!(
                        lit.iter().any(|p| p[..3].iter().any(|&v| v > 120)),
                        "blank at {} right={right} open={open}",
                        n.grow.x
                    );
                    if !on {
                        break;
                    }
                }
                assert!(led, "right={right} open={open}");
            }
            // Reduced motion seats it at once.
            n.open = true;
            assert!(!n.update(1. / 60., true));
            assert!(n.settled() && n.grow.x == 1. && n.rise.x == 1. && n.clarity() == 1.);
        }
    }
}
#[test]
fn a_view_gives_way_to_the_next_and_then_nothing_moves() {
    let (r, _) = headless(16, 16).unwrap();
    let (skin, prefs) = sheets::skin(Material::PitchObsidian, InterfaceStyle::Dither);
    let mut n = working(2);
    sheets::dress(&mut n, &skin, &prefs);
    open(&mut n, SideView::Live);
    let top = n.panel_top();
    n.turn_to(SideView::Notes);
    n.links = views::preview(SideView::Notes);
    n.lay();
    assert!(n.old.is_some() && n.swap == 0.);
    let mut steps = 0;
    while n.update(1. / 60., false) {
        steps += 1;
        picture(&r, &n, skin);
        assert!(steps < 120);
        // The head stays where it was.
        assert!((n.panel_top() - top).abs() < 40.);
    }
    assert!(n.old.is_none() && n.swap == 1.);
    // Reduced motion shows the next at once.
    n.turn_to(SideView::Tools);
    n.links = views::preview(SideView::Tools);
    n.lay();
    assert!(!n.update(1. / 60., true) && n.old.is_none());
}
#[test]
fn every_state_reads_on_every_material() {
    use render::accent::contrast;
    for &material in Material::ALL {
        let look = Look {
            material,
            ..Default::default()
        };
        for behind in [true, false] {
            let skin = reading(Palette::of(look, behind));
            let under = island::paper::ground(skin);
            for tone in [
                Tone::Working,
                Tone::Idle,
                Tone::Waiting,
                Tone::Failed,
                Tone::Done,
                Tone::Timer,
            ] {
                let ink = tone.ink(skin.light, skin.secondary_ink());
                let ink = if skin.light { render::flip(ink) } else { ink };
                let ratio = contrast(ink, under);
                assert!(ratio >= 4.5, "{material:?} {tone:?} {ratio:.2}");
            }
        }
    }
}
#[test]
fn a_research_has_a_row_with_its_own_steps() {
    use voice::research::Step;
    let row = |step| research_item("  Which paper\nfolds best? ", step);
    assert_eq!(row(None).title, "Which paper folds best?");
    assert_eq!(row(None).doing, "Searching the web");
    assert_eq!(row(Some(Step::Found(1))).doing, "1 page found");
    assert_eq!(row(Some(Step::Found(6))).doing, "6 pages found");
    assert_eq!(row(Some(Step::Writing)).doing, "Writing the report");
    // Its row is the same one from step to step.
    assert_eq!(row(None).key, row(Some(Step::Writing)).key);
}
#[test]
fn it_shows_while_something_runs_and_lists_what_needs_the_owner_first() {
    let mut n = Side {
        always: false,
        away: false,
        ..Default::default()
    };
    assert!(!n.wanted() && n.gone());
    n.pinned = true;
    assert!(n.wanted());
    n.pinned = false;
    n.away = true;
    n.items = working(1).items;
    assert!(!n.wanted());
    n.away = false;
    assert!(n.wanted() && !n.pulsing());
    settle(&mut n);
    assert!(n.pulsing() && !n.gone());
    // More than the panel lists: the rest are a scroll away.
    let mut many = working(9);
    open(&mut many, SideView::Live);
    assert_eq!(many.page.range(), (0, ROWS - 1));
    assert!(many.panel_height() <= many.high - 30.);
    let timer = notebook::Entry {
        id: 7,
        due: 90_000,
        timer_ms: 60_000,
        ..Default::default()
    };
    let rows = items(
        &[
            session("a", Status::Working, "Build"),
            session("b", Status::Completed, "Docs"),
            session("c", Status::Waiting, "Review"),
            session("d", Status::Error, "Deploy"),
        ],
        std::slice::from_ref(&timer),
        30_000,
        false,
    );
    let order: Vec<_> = rows.iter().map(|r| r.title.as_str()).collect();
    assert_eq!(order, ["Review", "Deploy", "Build", "Docs", "Timer"]);
    assert_eq!(rows[0].target, Target::Agent(2));
    assert_eq!(rows[4].target, Target::Timer(7, 90_000, 60_000));
    assert!(rows[0].brand.is_some() && rows[4].brand.is_none());
    // A countdown that has run out has no row.
    assert_eq!(items(&[], &[timer], 90_000, false).len(), 0);
    assert_eq!(
        (remaining(59_001), remaining(3_600_000)),
        ("1:00".into(), "1:00:00".into())
    );
}
#[test]
fn a_new_step_does_not_move_a_row() {
    let row = |id: &str, started, updated| AgentSession {
        started_at: started,
        updated_at: updated,
        ..session(id, Status::Working, id)
    };
    let order = |rows: &[AgentSession]| -> Vec<String> {
        let list = items(rows, &[], 1_000_000, false);
        list.into_iter().map(|i| i.title).collect()
    };
    // The monitor lists the latest first. The rows stay as they began.
    let before = order(&[row("b", 20, 90), row("a", 10, 40)]);
    let after = order(&[row("a", 10, 95), row("b", 20, 90)]);
    assert_eq!((before, after.as_slice()), (after.clone(), &after[..]));
    assert_eq!(after, ["a", "b"]);
}
#[test]
fn rows_move_when_the_list_changes_and_keep_what_they_were() {
    let mut n = working(3);
    open(&mut n, SideView::Live);
    let mut next = n.items.clone();
    // The last one comes to need the owner, and goes to the top.
    next[2].tone = Tone::Waiting;
    next[2].wants = "May I run the migration?".into();
    next.rotate_right(1);
    assert!(n.set_items(next));
    assert_eq!(n.seats[0].from, Some(Tone::Working));
    assert_eq!(n.seats[0].row.x, 2. * ROW);
    assert!(n.update(1. / 60., false));
    let y = n.seats[0].row.x;
    assert!(y < 2. * ROW && y > 0., "it moves there: {y}");
    settle(&mut n);
    assert_eq!(n.seats[0].row.x, 0.);
    assert!(n.seats[0].from.is_none() && n.page.slots[0].h > ROW);
    // A step alone changes no place and no sign.
    let mut next = n.items.clone();
    next[1].doing = "Reading files".into();
    assert!(!n.set_items(next));
    assert!(!n.update(1. / 60., false));
    // One that ends fades from where it was, and one that finishes rings.
    let mut next = n.items.clone();
    next[1].tone = Tone::Done;
    next.pop();
    assert!(n.set_items(next));
    assert!(n.ripple.is_some() && n.leaving.len() == 1);
    settle(&mut n);
    assert!(n.ripple.is_none() && n.leaving.is_empty());
}
#[test]
fn a_press_survives_a_change_of_the_list() {
    let mut n = working(3);
    open(&mut n, SideView::Live);
    (n.over, n.pressed) = (Some(Hit::Row(2)), Some(Hit::Row(2)));
    let mut next = n.items.clone();
    next.remove(0);
    n.set_items(next);
    assert_eq!((n.over, n.pressed), (Some(Hit::Row(1)), Some(Hit::Row(1))));
    // What is gone cannot be pressed.
    n.set_items(vec![]);
    assert_eq!((n.over, n.pressed), (None, None));
}
#[test]
fn a_row_that_waits_says_what_it_wants_and_can_be_answered() {
    let ask = AgentSession {
        approval_id: Some("req-1".into()),
        pending_prompt: Some("Run  cargo test\nin the workspace?".into()),
        updated_at: 900,
        ..session("a", Status::Waiting, "Review")
    };
    let quiet = items(std::slice::from_ref(&ask), &[], 1_000_000, false);
    assert!(!quiet[0].asks);
    let list = items(&[ask], &[], 1_000_000, true);
    assert!(list[0].asks);
    assert_eq!(list[0].wants, "Run cargo test in the workspace?");
    for (list, both) in [(quiet, false), (list, true)] {
        let mut n = working(0);
        n.set_items(list);
        open(&mut n, SideView::Live);
        let own = [Hit::Decide(0, false), Hit::Decide(0, true)];
        for hit in own {
            assert_eq!(n.target_box(hit).is_some(), both);
            if both {
                let at = middle(&n, hit);
                assert_eq!(n.hit(at.0, at.1), Some(hit));
                let (_, _, w, h) = n.target_box(hit).unwrap();
                assert!(w >= 44. && h >= 28.);
            }
        }
        // The rest of the row opens the session.
        let (x, y, ..) = n.shape();
        assert_eq!(n.hit(x + 100., y + HEAD + 14.), Some(Hit::Row(0)));
    }
}
/// What Ask can have to say, and the buttons it has for each.
pub(super) fn deeds() -> Vec<(&'static str, island::steps::Steps)> {
    use island::steps::{Answer, Ask, At, End, Key, Step, Steps};
    use std::time::Instant;
    let end = |says: &str, mark, key| {
        let mut s = Steps::default();
        let end = End {
            says: says.into(),
            next: String::new(),
            face: None,
            mark,
            key,
        };
        s.end(end, Instant::now(), 10.);
        s
    };
    let mut runs = Steps::default();
    runs.step(Step {
        says: "Opening the draft".into(),
        ..Default::default()
    });
    let mut may = Steps::default();
    let ask = Ask::May {
        no: "Keep them".into(),
        yes: "Empty".into(),
    };
    let asks = "Empty the recycle bin? 214 files, 1.2 GB.".into();
    may.ask(asks, None, ask, Instant::now(), 30.);
    let mut long = Steps::default();
    let ask = Ask::May {
        no: "Do not send".into(),
        yes: "Send it to Anna".into(),
    };
    let asks = "Send “I will be ten minutes late, start without me” to Anna in Messages?".into();
    long.ask(asks, None, ask, Instant::now(), 30.);
    let mut which = Steps::default();
    let answers = ["Night Drive", "Night Drive (Live)", "Night Driver"].map(|name| Answer {
        name: name.into(),
        face: None,
    });
    let ask = Ask::Which(answers.into());
    which.ask("Which one?".into(), None, ask, Instant::now(), 30.);
    let undo = end("Volume at 40%", At::Seen, Some(Key::Undo));
    let offer = Some(Key::Offer("Open the page".into()));
    let not = end("Wi-Fi was not switched off", At::Failed, offer);
    vec![
        ("runs", runs),
        ("may", may),
        ("long", long),
        ("which", which),
        ("undo", undo),
        ("not", not),
        ("unseen", end("Song added", At::Unseen, None)),
    ]
}
#[test]
fn asks_row_shows_all_of_a_question_and_every_button_is_where_it_is_drawn() {
    let (r, _) = headless(16, 16).unwrap();
    for (name, steps) in deeds() {
        let mut n = working(2);
        let mut items = n.items.clone();
        items.insert(0, ask_item(&steps));
        n.set_items(items);
        for width in [236., 280., 396.] {
            (n.asked, n.room, n.panel) = (width, width, width);
            open(&mut n, SideView::Live);
            n.learn(&r);
            n.lay();
            settle(&mut n);
            let (item, slot) = (&n.items[0], n.page.slots[0]);
            // Nothing of the question is cut.
            let room = n.title_room();
            let lines = n.letters.lines(&item.title, (13., 1), (room, room));
            assert_eq!(slot.lines.max(1), lines.max(1), "{name} at {width}");
            let words = &item.choices.words;
            let mut below = 0.;
            for (k, word) in words.iter().enumerate() {
                let hit = Hit::Choose(0, k as u8);
                let (x, y) = middle(&n, hit);
                assert_eq!(n.hit(x, y), Some(hit), "{name} at {width}");
                let (_, y, w, h) = n.target_box(hit).unwrap();
                assert!(w >= 44. && h >= 28. && y >= below, "{name} at {width}");
                // Its word fits in it.
                let all = n.letters.lines(word, (12.5, 1), (w - 12., w - 12.));
                assert!(all <= 1, "{name}: {word} at {width}");
                below = below.max(y);
            }
            let ends = HEAD + slot.y + slot.h;
            assert!(words.is_empty() || below + 28. < ends, "{name} at {width}");
        }
    }
    // A press is for what stood there when it began.
    let mut deeds = deeds();
    let mut n = working(0);
    n.set_items(vec![ask_item(&deeds[1].1)]);
    open(&mut n, SideView::Live);
    n.pressed = Some(Hit::Choose(0, 1));
    n.set_items(vec![ask_item(&deeds[1].1)]);
    assert_eq!(n.pressed, Some(Hit::Choose(0, 1)));
    n.set_items(vec![ask_item(&deeds.remove(2).1)]);
    assert_eq!(n.pressed, None);
}
#[test]
fn side_notch_customizations_subagents_and_overflow() {
    // A session whose own turn is over goes on through its sub-agents.
    let child = |title: &str| AgentChild {
        state: Status::Working,
        title: title.into(),
        ..Default::default()
    };
    let sub_only = AgentSession {
        id: "t3:review".into(),
        title: "Review Sable".into(),
        host: AgentHost::T3Code,
        provider: "antigravity_3".into(),
        project: r"C:\Work\obsidian-shell".into(),
        state: Status::Working,
        main_state: Some(Status::Completed),
        started_at: 1,
        children: vec![child("Check the lexer"), child("")],
        ..Default::default()
    };
    let main_ag = AgentSession {
        id: "t3:main".into(),
        title: "Main session".into(),
        host: AgentHost::T3Code,
        provider: "antigravity_3".into(),
        project: r"C:\Work\obsidian-shell".into(),
        state: Status::Working,
        main_state: Some(Status::Working),
        started_at: 2,
        ..Default::default()
    };
    let list = items(&[sub_only, main_ag], &[], 1_000, false);
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].tone, Tone::Idle);
    assert_eq!(list[0].rail_tone(), Tone::Working);
    assert_eq!(list[0].tone.word(), "Waiting");
    assert!(list[0].doing.is_empty() && list[0].since == 0);
    assert!(!Side::asks(&list[0]));
    assert_eq!(list[0].detail, "2 sub-agents · obsidian-shell");
    let kids: Vec<_> = list[0].kids.iter().map(|k| k.title.as_str()).collect();
    assert_eq!(kids, ["Check the lexer", "Sub-agent"]);
    assert_eq!(list[1].detail, "Antigravity · obsidian-shell");
    assert_eq!(list[1].brand, Some(Brand::T3Code));
    let orca = AgentSession {
        host: AgentHost::Orca,
        ..Default::default()
    };
    assert_eq!(session_item(0, &orca, 0, false).brand, Some(Brand::Orca));
    assert_eq!(list[1].tone, Tone::Working);
    let mut side = working(1);
    side.items[0].key = list[0].key;
    side.set_items(vec![list[0].clone()]);
    assert_eq!(side.seats[0].from, None);
    assert!(side.pulsing());
    open(&mut side, SideView::Live);
    assert!(side.mark_time(side.items[0].tone).is_none());
    assert!(side.mark_time(side.items[0].kids[0].tone).is_some());
    assert!(side.pulsing());
    side.items[0].kids.clear();
    assert!(!side.pulsing());

    // What cannot be seen, past the signs or the rows, keeps nothing awake.
    let mut side = working(LIGHTS + 2);
    for item in &mut side.items[..LIGHTS] {
        item.tone = Tone::Done
    }
    side.items[LIGHTS + 1].tone = Tone::Timer;
    side.items[LIGHTS + 1].target = Target::Timer(1, 90_000, 60_000);
    assert!(!side.pulsing() && !side.counting());
    open(&mut side, SideView::Live);
    assert!(!side.pulsing() && !side.counting());
    while side.page.turn(true) {}
    settle(&mut side);
    assert!(side.pulsing() && side.counting());

    // Still lights, the quiet style and still icons hold the signs still.
    for (mode, quiet, micro, tone, moves) in [
        (SignalMode::Matrix, false, true, Tone::Working, true),
        (SignalMode::Matrix, false, true, Tone::Waiting, true),
        (SignalMode::Matrix, true, true, Tone::Waiting, false),
        (SignalMode::Matrix, true, true, Tone::Working, true),
        (SignalMode::Still, false, true, Tone::Working, false),
        (SignalMode::Still, false, true, Tone::Waiting, false),
        (SignalMode::Classic, false, true, Tone::Working, true),
        (SignalMode::Matrix, false, false, Tone::Working, false),
        (SignalMode::Matrix, false, true, Tone::Done, false),
        (SignalMode::Matrix, false, true, Tone::Failed, false),
    ] {
        let prefs = Preferences {
            signal_mode: mode,
            ..Default::default()
        };
        let mut s = working(1);
        s.signal = SignalStyle::from_prefs(&prefs, VIOLET);
        (s.quiet, s.micro) = (quiet, micro);
        s.items[0].tone = tone;
        assert_eq!(s.pulsing(), moves, "{mode:?} {quiet} {micro} {tone:?}");
    }
}
#[test]
fn every_view_and_every_lack_draws_in_every_style() {
    use InterfaceStyle::*;
    let (r, _) = headless(16, 16).unwrap();
    for style in [Sable, Dither, Focus] {
        for material in [Material::PitchObsidian, Material::LightLiquidGlass] {
            let (skin, prefs) = sheets::skin(material, style);
            for lack in [
                None,
                Some(Lack::Hidden),
                Some(Lack::First),
                Some(Lack::Cut),
                Some(Lack::Key),
                Some(Lack::Model),
            ] {
                for &view in SideView::ALL {
                    let mut n = working(0);
                    sheets::dress(&mut n, &skin, &prefs);
                    n.turn_to(view);
                    n.lack = lack;
                    if view == SideView::Tools {
                        n.links = views::preview(view)
                    }
                    n.lay();
                    settle(&mut n);
                    picture(&r, &n, skin);
                    let Some(blank) = n.blank() else { continue };
                    // There is always one thing to do: a button, or the field.
                    let todo = if blank.act.is_some() {
                        Hit::Act
                    } else {
                        Hit::Write
                    };
                    let at = middle(&n, todo);
                    assert_eq!(n.hit(at.0, at.1), Some(todo), "{view:?} {lack:?}");
                }
            }
        }
    }
}
#[test]
fn what_moves_is_drawn_over_the_rest_to_the_same_pixels() {
    for scale in [0.82_f32, 1.0, 1.25, 1.36, 1.5, 2.0] {
        let (w, h) = ((W * scale).round(), (TALLEST * scale).round());
        let (r, bounds) = headless(w as i32, h as i32).unwrap();
        for (material, style) in [
            (Material::PitchObsidian, InterfaceStyle::Sable),
            (Material::DarkLiquidGlass, InterfaceStyle::Dither),
            (Material::LightLiquidGlass, InterfaceStyle::Focus),
        ] {
            let (skin, prefs) = sheets::skin(material, style);
            for (right, count, wide) in [
                (false, 1usize, false),
                (true, 3, false),
                (false, 9, false),
                (false, 5, true),
                (true, 5, true),
            ] {
                let mut side = working(count);
                sheets::dress(&mut side, &skin, &prefs);
                side.right = right;
                if count >= 3 {
                    side.items[1].tone = Tone::Waiting;
                    side.items[1].wants = "May I run the migration?".into();
                    side.items[2].tone = Tone::Done;
                    side.items[0].doing = "Reading the renderer".into();
                }
                if wide {
                    open(&mut side, SideView::Live)
                }
                assert!(side.overlay_ready());
                let words = format!("{scale} {style:?} right={right} {count} open={wide}");
                let (mut full, mut patch) = (None, None);
                let base = |c: &Canvas| side.draw_base(c, skin, VIOLET);
                let over = |c: &Canvas| side.draw_overlay(c, skin, VIOLET);
                r.frame(&mut full, bounds, scale, |c| side.draw(c, skin, VIOLET))
                    .unwrap();
                r.frame_with_overlay(&mut patch, bounds, scale, side.overlay_box(), base, over)
                    .unwrap();
                let same = |a: &Option<Cache>, b: &Option<Cache>| {
                    a.as_ref().unwrap().pixels() == b.as_ref().unwrap().pixels()
                };
                assert!(same(&patch, &full), "first {words}");
                for _ in 0..6 {
                    side.breathe(1. / 30., false);
                    r.frame(&mut full, bounds, scale, |c| side.draw(c, skin, VIOLET))
                        .unwrap();
                    let key = (!wide).then(|| side.marks());
                    let dirty = r
                        .patch_cycle(&mut patch, bounds, scale, key, |c| {
                            side.draw_overlay(c, skin, VIOLET)
                        })
                        .unwrap();
                    assert!(dirty.is_some());
                    assert!(same(&patch, &full), "patch {words}");
                }
            }
        }
    }
}
#[test]
fn widget_artwork_is_visible_across_materials_and_styles() {
    use platform_win::preferences::WidgetIcons;
    let (r, _) = headless(16, 16).unwrap();
    for &material in Material::ALL {
        for &interface_style in InterfaceStyle::ALL {
            for &widget_icons in WidgetIcons::ALL {
                for increase_contrast in [false, true] {
                    let prefs = Preferences {
                        interface_style,
                        widget_icons,
                        increase_contrast,
                        ..Default::default()
                    };
                    let look = Look {
                        material,
                        ..Default::default()
                    };
                    let skin =
                        Palette::for_preferences(look, true, &prefs, 0x19b692).reading_surface();
                    assert_eq!(skin.widget_icons, prefs.widget_finish());
                    assert_eq!(skin.widget_accent, 0x19b692);
                    let icons = [
                        Glyph::Reply,
                        Glyph::Agents,
                        Glyph::TextScan,
                        Glyph::Alarm,
                        Glyph::Shelf,
                        Glyph::Memory,
                    ];
                    let image = r
                        .snapshot(240., 40., 1., |c| {
                            c.inked(skin.light, || {
                                for (i, icon) in icons.iter().enumerate() {
                                    let x = 6. + i as f32 * 40.;
                                    c.widget_icon(*icon, x, 6., 28., skin, false);
                                }
                            })
                        })
                        .unwrap();
                    // Check the symbol area, excluding the shared rim. A missing
                    // path can leave a perfectly shaped, empty tile.
                    let mut previous = Vec::new();
                    for (i, icon) in icons.iter().enumerate() {
                        let centre: Vec<_> = (11..29)
                            .flat_map(|y| {
                                let start = 4 * (240 * y + i * 40 + 11);
                                image.pixels[start..start + 18 * 4].iter().copied()
                            })
                            .collect();
                        assert!(
                            centre.as_chunks::<4>().0.iter().any(|p| p[3] > 200),
                            "{material:?} {interface_style:?} {widget_icons:?} {icon:?}"
                        );
                        assert!(!previous.contains(&centre), "repeated glyph {icon:?}");
                        previous.push(centre);
                    }
                }
            }
        }
    }
}
#[test]
fn a_width_from_settings_glides_and_the_window_holds_it() {
    let mut n = working(2);
    open(&mut n, SideView::Live);
    // Wider: the window is as wide at once, and the panel grows into it.
    (n.asked, n.room) = (320., 320.);
    assert!(n.update(1. / 60., false));
    assert!(n.panel > PANEL && n.panel < 320.);
    settle(&mut n);
    assert_eq!((n.panel, n.width()), (320., W + 320. - PANEL));
    assert!(n.page.slots.iter().all(|s| s.w == 320. - 2. * PLATE));
    // On the right edge it stays against the edge all the way.
    n.right = true;
    n.asked = PANEL;
    while n.update(1. / 60., false) {
        let (x, _, w, ..) = n.shape();
        assert!((x + w - n.width()).abs() < 0.01);
    }
    assert_eq!(n.panel, PANEL);
}
