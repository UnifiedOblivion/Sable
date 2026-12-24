//! Proof of Phase 2A: the artifact store, the Shelf, captures, reading
//! text from a picture, and pinned captures.
//!
//! Everything that reaches the disk is the proof's own: the store lives in
//! the proof's folder, and every region captured lies inside a window the
//! proof draws, so no pixel of the real desktop is written anywhere. The
//! clipboard is never written, no app is opened and no window is focused.
use super::*;
use artifacts::{Draft, Kind as Made, Store};
use capture::{frame::Monitor as Display, overlay, pin, wgc, Act, Rect as Area};
use menu::Action;
use popup::Owner;
use shelf::Copied;
use windows::Win32::{
    Graphics::Dwm::DwmFlush,
    System::{LibraryLoader::GetModuleHandleW, ProcessStatus::*},
};

/// The two lines the proof draws on screen and reads back.
const LINES: [&str; 2] = ["Sable reads this line", "Invoice 4821 is due on Friday"];
/// The proof's window: a picture on the left, a white card with `LINES` on
/// the right. Where two displays meet, their seam runs down its middle.
const STAGE: (i32, i32) = (1400, 360);
/// Parts of the stage, as left, top, right, bottom inside it: a mock
/// window, a piece of the picture, and the card with the text.
const WINDOW: [i32; 4] = [50, 40, 490, 320];
const PICTURE: [i32; 4] = [500, 60, 690, 300];
const CARD: [i32; 4] = [740, 50, 1350, 310];

fn held(before: &Stats, after: &Stats) -> bool {
    after.gdi <= before.gdi && after.user <= before.user && after.handles <= before.handles
}
fn peak_ws_mib() -> f64 {
    unsafe {
        let mut mem = PROCESS_MEMORY_COUNTERS::default();
        let _ = GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut mem,
            size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        );
        mem.PeakWorkingSetSize as f64 / 1048576.
    }
}
/// Run the loop's own work for the Shelf until every worker has answered
/// and ended. Notices stay up: time does not pass for them here.
fn quiet(app: &mut App) -> AnyResult<()> {
    let end = now() + 40.;
    loop {
        pump();
        app.shelf_tick(0.)?;
        if shelf::workers() == 0 && capture::ocr::workers() == 0 {
            // What the last worker sent may have started another.
            pump();
            app.shelf_tick(0.)?;
            if shelf::workers() == 0 && capture::ocr::workers() == 0 {
                return Ok(());
            }
        }
        if now() > end {
            return Err("A Shelf worker did not finish".into());
        }
        native::wait(None, Some(0.01), HANDLE::default())?
    }
}
fn rest(app: &mut App, seconds: f64) -> AnyResult<()> {
    let end = now() + seconds;
    while now() < end {
        native::wait(None, Some((end - now()).min(0.05)), HANDLE::default())?;
        pump();
        app.shelf_tick(0.)?
    }
    Ok(())
}
/// Wait for counts to come back to `before`, for as long as `seconds`.
fn settled(app: &mut App, before: &Stats, seconds: f64) -> AnyResult<Stats> {
    let end = now() + seconds;
    loop {
        rest(app, 0.25)?;
        let after = Stats::read()?;
        if held(before, &after) || now() > end {
            return Ok(after);
        }
    }
}
/// What a Notch says now.
fn notice_of(app: &App) -> Option<String> {
    app.screens
        .iter()
        .find_map(|s| s.notch.as_ref()?.1.notice.clone())
}
fn part(stage: Area, p: [i32; 4]) -> Area {
    Area {
        l: stage.l + p[0],
        t: stage.t + p[1],
        r: stage.l + p[2],
        b: stage.t + p[3],
    }
}
fn inside(outer: Area, inner: Area) -> bool {
    inner.l >= outer.l && inner.t >= outer.t && inner.r <= outer.r && inner.b <= outer.b
}

// ---- Pictures the proof draws ----

/// Draw with the shell's renderer and take the result as a picture.
fn drawn(app: &App, out: &Path, w: u32, h: u32, draw: impl FnOnce(&Canvas)) -> AnyResult<Image> {
    let file = out.join("phase2-drawing.tmp.png");
    app.renderer.png(&file, w, h, draw)?;
    let image = render::decode_png(&std::fs::read(&file)?).ok_or("The drawing did not decode")?;
    std::fs::remove_file(file)?;
    Ok(image)
}
/// A window of some app, for a picture: a title bar and lines of content.
fn mock_window(c: &Canvas, x: f32, y: f32, w: f32, h: f32, seed: usize) {
    c.shadow(x, y, w, h, 10., 12.);
    c.fill(x, y, w, h, 10., 0x15161b, 1.);
    c.fill(x, y, w, 28., 10., 0x23242c, 1.);
    for (i, tint) in [0xe87c86, 0xf5c56b, 0x7bd88f].into_iter().enumerate() {
        c.dot(x + 16. + i as f32 * 16., y + 14., 4.5, tint, 1.)
    }
    let tints = [0x8b5cf6, 0x5eead4, 0xf59e0b, 0xffffff];
    let rows = ((h - 52.) / 22.).floor() as usize;
    for row in 0..rows {
        let wide = 0.3 + ((seed * 53 + row * 71) % 55) as f32 / 100.;
        c.fill(
            x + 18. + (row % 3) as f32 * 14.,
            y + 44. + row as f32 * 22.,
            (w - 60.) * wide,
            8.,
            4.,
            tints[(seed + row) % 4],
            if (seed + row) % 4 == 3 { 0.24 } else { 0.7 },
        )
    }
}
/// The white card with the lines the proof reads back.
fn card(c: &Canvas, x: f32, y: f32, w: f32, h: f32) {
    c.fill(x, y, w, h, 0., 0xffffff, 1.);
    for (i, line) in LINES.iter().enumerate() {
        c.text(
            line,
            x + 40.,
            y + h / 2. - 30. + i as f32 * 60.,
            w - 60.,
            30.,
            0,
            0x000000,
        )
    }
}
fn stage_draw(c: &Canvas, bg: &Image) {
    let (w, h) = (STAGE.0 as f32, STAGE.1 as f32);
    c.image(bg, 0., 0., w, h);
    let [l, t, r, b] = WINDOW.map(|v| v as f32);
    mock_window(c, l + 14., t + 14., r - l - 28., b - t - 28., 3);
    let [l, t, r, b] = CARD.map(|v| v as f32);
    card(c, l, t, r - l, b - t)
}
/// A picture that stands for a screenshot, one of four kinds by `i`.
fn mock_shot(c: &Canvas, i: usize, bg: &Image) {
    let (w, h) = (480., 300.);
    match i % 4 {
        0 => {
            c.image(bg, -((i * 67 % 500) as f32), -30., 1400., 360.);
            mock_window(c, 70., 46., 340., 208., i)
        }
        1 => {
            c.fill(0., 0., w, h, 0., 0xe9e7e1, 1.);
            c.fill(70., 24., 340., 252., 4., 0xffffff, 1.);
            c.text("Invoice 4821", 96., 58., 280., 19., 1, 0x101014);
            for row in 0..6 {
                c.fill(
                    96.,
                    92. + row as f32 * 22.,
                    150. + ((i * 31 + row * 47) % 130) as f32,
                    7.,
                    3.5,
                    0x101014,
                    0.16,
                )
            }
            c.text("Total due 96.40", 96., 246., 280., 14., 1, 0x101014)
        }
        2 => {
            c.fill(0., 0., w, h, 0., 0x101116, 1.);
            mock_window(c, 24., 20., 432., 260., i)
        }
        _ => {
            c.fill(0., 0., w, h, 0., 0x0c0c0f, 1.);
            c.text("Captures this week", 36., 40., 300., 16., 1, WHITE);
            for bar in 0..7 {
                let tall = 40. + ((i * 29 + bar * 61) % 150) as f32;
                c.linear(
                    44. + bar as f32 * 58.,
                    262. - tall,
                    36.,
                    tall,
                    6.,
                    false,
                    &[(0., 0x8b5cf6, 1.), (1., 0x5eead4, 0.75)],
                )
            }
        }
    }
}

// ---- 2A.0: the store ----

fn store(app: &mut App, out: &Path, bg: &Image) -> AnyResult<Value> {
    let root = out.join("store");
    if !files::allowed(&root) {
        return Err("The proof's store must be on a safe local drive".into());
    }
    // The proof's own store, made new each run.
    let _ = std::fs::remove_dir_all(&root);
    let started = counter();
    app.shelf_open(&root);
    let writer = app.bar.shelf.writer().ok_or("The store did not open")?;
    let mut made = vec![];
    for i in 0..13 {
        let image = drawn(app, out, 480, 300, |c| mock_shot(c, i, bg))?;
        let (a, _) = shelf::save_shot(&writer, &image).ok_or("A capture was not saved")?;
        made.push(a)
    }
    for text in [
        "Standup notes\nShip the Shelf, then the capture overlay",
        "Invoice 4821 is due on Friday\nTotal due 96.40 by bank transfer",
        "ssh build@forge -p 2222\ncargo build --release",
        "Meeting moved to 14:30 in the glass room",
    ] {
        made.push(writer.text(text, None)?)
    }
    let folder = out.join("Shelf files");
    std::fs::create_dir_all(&folder)?;
    let shelf_store = app.bar.shelf.store.as_mut().ok_or("No store")?;
    for a in made {
        shelf_store.insert(a)
    }
    for name in [
        "Quarterly plan.txt",
        "Brand palette.json",
        "Release notes.md",
    ] {
        let path = folder.join(name);
        std::fs::write(&path, b"{}")?;
        shelf_store.add_file(&path)?;
    }
    let add_ms = elapsed_ms(started);
    let count = shelf_store.len();
    // Read the index again, as the next start of the shell would.
    let reopen = counter();
    let again = Store::open(&root, storage::save)?;
    let reload_ms = elapsed_ms(reopen);
    let same = again.len() == count
        && again.total() == count
        && again.rows().zip(shelf_store.rows()).all(|(a, b)| a == b);
    let pictures = again.rows().filter(|a| a.kind == Made::Shot).all(|a| {
        let dir = root.join(a.id.to_string());
        dir.join("shot.png").is_file() && dir.join("thumb.png").is_file()
    });
    let kinds = |kind: Made| again.rows().filter(|a| a.kind == kind).count();
    // The excluded drive is refused by name. Nothing here reads or writes it.
    let old = Path::new(r"D:\Captures\old.png");
    let refused = json!({
        "store_root": Store::open(Path::new(r"D:\Sable\artifacts"), storage::save).is_err(),
        "shelf_file": shelf_store.add_file(old).is_err(),
        "record_file": writer.add(Draft {
            kind: Some(Made::File),
            title: "old.png".into(),
            file: Some(old.into()),
            ..Default::default()
        }).is_err(),
        "dropped_file": drop_target::shelf_paths(vec![old.into(), r"d:\x.txt".into()]).is_empty(),
        "drag_out": dragout::object(&[(old.into(), false)]).is_err(),
    });
    let all_refused = refused.as_object().unwrap().values().all(|v| v == true);
    let unchanged = shelf_store.len() == count;
    app.shelf_changed();
    Ok(json!({
        "root": root,
        "artifacts": count,
        "shots": kinds(Made::Shot), "texts": kinds(Made::Text), "files": kinds(Made::File),
        "add_ms": add_ms, "reload_ms": reload_ms,
        "reload_gate": status(count == 20 && same && pictures),
        "d_refused": refused,
        "d_gate": status(all_refused && unchanged),
    }))
}
/// Tier 0 with 256 artifact rows after the catalog's own.
fn tier(s: &mut search::Search) -> Value {
    let titles: Vec<String> = (0..256)
        .map(|i| match i % 4 {
            0 => format!(
                "Screenshot 2026-12-{:02} {:02}.{:02}.{:02}",
                1 + i % 28,
                8 + i % 12,
                i % 60,
                i * 7 % 60
            ),
            1 => format!("Invoice {} total due", 4000 + i),
            2 => format!("Roadmap notes {i} for the release"),
            _ => format!("Standup {i} transcript"),
        })
        .collect();
    s.set_artifacts(titles.iter().enumerate().map(|(i, t)| {
        let kind = match i % 4 {
            0 | 1 => search::Kind::Capture,
            2 => search::Kind::Note,
            _ => search::Kind::Transcript,
        };
        (kind, t.as_str(), 9_000_000 + i as u64)
    }));
    let data = s.catalog.load_full();
    let rows = data.rows.iter().filter(|e| e.kind.artifact()).count();
    let terms = [
        "code",
        "display",
        "wifi",
        "terminal",
        "sound",
        "screenshot",
        "invoice",
        "roadmap",
        "standup",
        "transcript",
        "shot",
        "inv",
        "notes",
        "release",
        "dark",
        "screen",
        "w",
        "settings",
    ];
    let mut times = Vec::with_capacity(500);
    let mut found = 0;
    for i in 0..500 {
        let title = &data.rows[(i * 37) % data.rows.len()].title;
        let q: &str = match i % 5 {
            0 | 1 => terms[i % terms.len()],
            2 => title,
            3 => &titles[(i * 11) % titles.len()],
            _ => &title[..title.floor_char_boundary(7.min(title.len()))],
        };
        let start = counter();
        s.personalized(q, 0);
        std::hint::black_box(s.enter());
        times.push(elapsed_ms(start));
        if s.hits
            .iter()
            .any(|h| s.entry(h.id).is_some_and(|e| e.kind.artifact()))
        {
            found += 1
        }
    }
    let mut report = distribution(times);
    let pass = report["p95_ms"].as_f64().unwrap() < 1. && rows == 256 && found >= 100;
    report["catalog_rows"] = json!(data.rows.len());
    report["artifact_rows"] = json!(rows);
    report["queries_with_artifact_hits"] = json!(found);
    report["gate"] = json!(status(pass));
    report
}

// ---- The stage, and the overlay driven as the mouse would ----

/// The proof's window, where regions are captured from.
struct Stage {
    _win: Window,
    _cache: Cache,
    rect: Area,
    seam: Option<i32>,
}
fn stage(app: &App, bg: &Image) -> AnyResult<Stage> {
    let displays = capture::frame::monitors();
    let first = displays.first().ok_or("No display")?;
    // Two displays side by side share an edge: the stage sits across it.
    let seam = displays.iter().find_map(|a| {
        let b = displays.iter().find(|b| {
            b.rect.l == a.rect.r && b.rect.t.max(a.rect.t) + 900 <= b.rect.b.min(a.rect.b)
        })?;
        Some((a.rect.r, a.rect.t.max(b.rect.t)))
    });
    let (left, top) = match seam {
        Some((x, top)) => (x - STAGE.0 / 2, top + 430),
        None => (
            first.rect.l + (first.rect.w() - STAGE.0).max(0) / 2,
            first.rect.t + 430,
        ),
    };
    let rect = Area {
        l: left,
        t: top,
        r: left + STAGE.0,
        b: top + STAGE.1,
    };
    let bounds = RECT {
        left: rect.l,
        top: rect.t,
        right: rect.r,
        bottom: rect.b,
    };
    unsafe {
        let win = Window(CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            windows::core::w!("STATIC"),
            windows::core::w!("Sable proof stage"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(HINSTANCE(GetModuleHandleW(None)?.0)),
            None,
        )?);
        let mut cache = None;
        app.renderer
            .frame(&mut cache, bounds, 1., |c| stage_draw(c, bg))?;
        let cache = cache.ok_or("The stage was not drawn")?;
        cache.submit(win.0, bounds, 255)?;
        let _ = ShowWindow(win.0, SW_SHOWNOACTIVATE);
        // On screen before anything looks at it.
        for _ in 0..3 {
            let _ = DwmFlush();
        }
        Ok(Stage {
            _win: win,
            _cache: cache,
            rect,
            seam: seam.map(|s| s.0),
        })
    }
}
/// Open the overlay through the shell: 0 for a region, 2 for text.
fn open(app: &mut App, mode: usize) -> AnyResult<overlay::Opened> {
    app.bar.shelf.opened = None;
    app.capture(mode)?;
    let opened = app
        .bar
        .shelf
        .opened
        .ok_or("The capture overlay did not open")?;
    if !overlay::is_open() {
        return Err("The capture overlay is not up".into());
    }
    Ok(opened)
}
fn post(msg: u32, w: usize, at: Option<(i32, i32)>, origin: &Area) -> AnyResult<()> {
    let hwnd = overlay::hwnd().ok_or("The capture overlay is not open")?;
    let l = at.map_or(0, |(x, y)| {
        ((((y - origin.t) as i16 as u16) as isize) << 16) | ((x - origin.l) as i16 as u16) as isize
    });
    unsafe { PostMessageW(Some(hwnd), msg, WPARAM(w), LPARAM(l))? }
    Ok(())
}
/// Drag a selection on the open overlay.
fn drag(sel: Area, origin: &Area) -> AnyResult<()> {
    post(WM_MOUSEMOVE, 0, Some((sel.l, sel.t)), origin)?;
    post(WM_LBUTTONDOWN, 1, Some((sel.l, sel.t)), origin)?;
    post(WM_MOUSEMOVE, 1, Some((sel.l + 30, sel.t + 30)), origin)?;
    post(WM_MOUSEMOVE, 1, Some((sel.r, sel.b)), origin)?;
    post(WM_LBUTTONUP, 0, Some((sel.r, sel.b)), origin)?;
    pump();
    Ok(())
}
/// The region the overlay holds chosen.
fn chosen() -> AnyResult<Area> {
    match overlay::mode() {
        Some(overlay::Mode::Chosen(r)) => Ok(r),
        other => Err(format!("No region was chosen: {other:?}").into()),
    }
}
fn press(key: char, origin: &Area) -> AnyResult<()> {
    post(WM_KEYDOWN, key as usize, None, origin)?;
    pump();
    Ok(())
}
/// Click a button of the action bar.
fn click(act: Act, origin: &Area) -> AnyResult<()> {
    let bar = overlay::bar().ok_or("The action bar is not up")?;
    let (_, r) = bar
        .buttons
        .iter()
        .find(|(a, _)| *a == act)
        .ok_or("The action bar lacks the button")?;
    let at = Some(r.center());
    post(WM_MOUSEMOVE, 0, at, origin)?;
    post(WM_LBUTTONDOWN, 1, at, origin)?;
    post(WM_LBUTTONUP, 0, at, origin)?;
    pump();
    Ok(())
}
fn closed() -> AnyResult<()> {
    if overlay::is_open() {
        overlay::cancel();
        return Err("The capture overlay stayed open".into());
    }
    Ok(())
}

// ---- 2A.1: the frame ----

/// One frame of every display through the capture API, and the stage in
/// it against the same rectangle taken with BitBlt.
/// How two pictures of one size differ: pixels with any difference, with
/// more than a little, and the mean of each colour channel's difference.
fn difference(a: &Image, b: &Image) -> Value {
    let (mut any, mut over) = (0usize, [0usize; 3]);
    let (mut worst, mut sum) = (0u8, [0i64; 3]);
    let pairs = a
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.pixels.as_chunks::<4>().0);
    let mut count = 0i64;
    for (p, q) in pairs {
        let d = (0..3).map(|k| p[k].abs_diff(q[k])).max().unwrap_or(0);
        worst = worst.max(d);
        any += usize::from(d > 0);
        for (slot, limit) in over.iter_mut().zip([2, 8, 32]) {
            *slot += usize::from(d > limit)
        }
        for k in 0..3 {
            sum[k] += i64::from(p[k]) - i64::from(q[k])
        }
        count += 1
    }
    let mean = sum.map(|s| s as f64 / count.max(1) as f64);
    json!({"pixels": count, "differing": any, "over_2": over[0], "over_8": over[1], "over_32": over[2],
        "largest": worst, "mean_blue_green_red": mean, "correlation_blue_green_red": correlation(a, b)})
}
/// How closely each colour channel of one picture follows the other's:
/// 1 for the same picture under any change of brightness or tint, near 0
/// for two different pictures.
fn correlation(a: &Image, b: &Image) -> [f64; 3] {
    let mut out = [0.; 3];
    for (k, slot) in out.iter_mut().enumerate() {
        let (mut n, mut sx, mut sy, mut sxx, mut syy, mut sxy) = (0., 0., 0., 0., 0., 0.);
        for (p, q) in a
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(b.pixels.as_chunks::<4>().0)
        {
            let (x, y) = (f64::from(p[k]), f64::from(q[k]));
            n += 1.;
            sx += x;
            sy += y;
            sxx += x * x;
            syy += y * y;
            sxy += x * y
        }
        let (vx, vy) = (n * sxx - sx * sx, n * syy - sy * sy);
        *slot = if vx > 0. && vy > 0. {
            (n * sxy - sx * sy) / (vx * vy).sqrt()
        } else {
            0.
        }
    }
    out
}
/// Whether `b` is `a` under one change of each colour channel, such as
/// Night light makes: for columns `from..to`, learn what each value of a
/// channel in `a` becomes in `b`, then count the pixels that do not follow
/// it. A picture moved by a pixel, or another picture, follows nothing.
fn tinted(a: &Image, b: &Image, from: usize, to: usize) -> Value {
    let w = a.width as usize;
    let at = |x: usize, y: usize| (y * w + x) * 4;
    let mut table = [[0u8; 256]; 3];
    for (k, map) in table.iter_mut().enumerate() {
        let mut seen = vec![[0u32; 256]; 256];
        for y in 0..a.height as usize {
            for x in from..to {
                let i = at(x, y) + k;
                seen[a.pixels[i] as usize][b.pixels[i] as usize] += 1
            }
        }
        for (value, counts) in seen.iter().enumerate() {
            // The value it most often becomes.
            map[value] = (0..256).max_by_key(|v| counts[*v]).unwrap_or(0) as u8
        }
    }
    let (mut over_1, mut over_2, mut worst, mut pixels) = (0usize, 0usize, 0u8, 0usize);
    for y in 0..a.height as usize {
        for x in from..to {
            let i = at(x, y);
            let d = (0..3)
                .map(|k| table[k][a.pixels[i + k] as usize].abs_diff(b.pixels[i + k]))
                .max()
                .unwrap_or(0);
            worst = worst.max(d);
            over_1 += usize::from(d > 1);
            over_2 += usize::from(d > 2);
            pixels += 1
        }
    }
    json!({"pixels": pixels, "over_1": over_1, "over_2": over_2, "largest": worst})
}
/// The mean colour of a small square of a picture, as blue, green, red.
fn patch(img: &Image, x: usize, y: usize) -> [f64; 3] {
    let mut sum = [0u64; 3];
    for row in y..y + 16 {
        for col in x..x + 16 {
            let i = (row * img.width as usize + col) * 4;
            for (k, slot) in sum.iter_mut().enumerate() {
                *slot += u64::from(img.pixels[i + k])
            }
        }
    }
    sum.map(|s| s as f64 / 256.)
}
fn frame(app: &App, out: &Path, bg: &Image, stage: &Stage) -> AnyResult<Value> {
    let displays: Vec<Display> = capture::frame::monitors();
    let area = capture::frame::bounds(&displays);
    let start = counter();
    let gpu = wgc::Gpu::new(None)?;
    let device_ms = elapsed_ms(start);
    let grabbed = counter();
    let grab = gpu.grab(&displays);
    let grab_ms = elapsed_ms(grabbed);
    let read = counter();
    let taken = grab.as_ref().ok().map(|g| {
        (
            g.rect,
            gpu.read(g, stage.rect),
            gpu.read(g, area)
                .map(|i| (i.width, i.height, i.pixels.len())),
        )
    });
    let read_ms = elapsed_ms(read);
    drop(grab);
    let left = gpu.release();
    let Some((rect, part, whole)) = taken else {
        return Ok(json!({"via": "unavailable", "gate": "fail", "released": left}));
    };
    let (part, whole) = (part?, whole?);
    let reference = capture::frame::bitblt(stage.rect)
        .and_then(|f| f.crop(stage.rect))
        .ok_or("BitBlt gave no reference")?;
    if (part.width, part.height) != (reference.width, reference.height) {
        return Err("The two captures differ in size".into());
    }
    // Every pixel, every colour channel.
    let (mut differing, mut worst) = (0usize, 0u8);
    for (a, b) in part
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(reference.pixels.as_chunks::<4>().0)
    {
        let d = (0..3).map(|k| a[k].abs_diff(b[k])).max().unwrap_or(0);
        worst = worst.max(d);
        differing += usize::from(d > 0)
    }
    // A blank frame cannot pass: the stage is a picture, on both sides of
    // its middle.
    let colours = |img: &Image, from: usize, to: usize| {
        let mut seen = std::collections::HashSet::new();
        let w = img.width as usize;
        for y in (0..img.height as usize).step_by(4) {
            for x in (from..to).step_by(3) {
                let i = (y * w + x) * 4;
                seen.insert([img.pixels[i], img.pixels[i + 1], img.pixels[i + 2]]);
            }
        }
        seen.len()
    };
    let (half, end) = (part.width as usize / 2, part.width as usize);
    let (west, east) = (colours(&part, 0, half), colours(&part, half, end));
    let pictured = west > 200
        && east > 20
        && colours(&reference, 0, half) > 200
        && colours(&reference, half, end) > 20;
    let pixels = part.width as usize * part.height as usize;
    let full = rect == area
        && (whole.0, whole.1) == (area.w() as u32, area.h() as u32)
        && whole.2 == area.w() as usize * area.h() as usize * 4;
    // BitBlt reads what the display shows, after Night light or a colour
    // profile. The capture API reads what was drawn. With neither in the
    // way the two are the same bytes. With one, BitBlt must be the capture
    // under one change of each colour channel, on each side of the seam,
    // with no pixel off by more than a step: a frame moved by a pixel, or
    // one display's half in the other's place, follows no such change.
    let against = difference(&part, &reference);
    let (tint_left, tint_right) = (
        tinted(&part, &reference, 0, half),
        tinted(&part, &reference, half, end),
    );
    let follows = [&tint_left, &tint_right].iter().all(|t| t["over_1"] == 0)
        && against["correlation_blue_green_red"]
            .as_array()
            .is_some_and(|c| c.iter().all(|v| v.as_f64().is_some_and(|v| v > 0.999)));
    let matches = pictured && (differing == 0 || follows);
    // The stage as it was drawn, one pixel to a pixel, to say which of
    // the two a difference lies with.
    let as_drawn = drawn(app, out, STAGE.0 as u32 / 2, STAGE.1 as u32 / 2, |c| {
        c.local(0., 0., 0.5, || stage_draw(c, bg))
    })?;
    Ok(json!({
        "via": "Windows.Graphics.Capture",
        "match": if differing == 0 { "the same bytes" } else if follows {
            "the same picture under the display's colour change" } else { "none" },
        "capture_against_bitblt": against,
        "capture_against_drawn": difference(&part, &as_drawn),
        "bitblt_against_drawn": difference(&reference, &as_drawn),
        "bitblt_as_tinted_capture_left": tint_left,
        "bitblt_as_tinted_capture_right": tint_right,
        "night_light": app.bar.states[4],
        // A corner of the white card, clear of its text.
        "white_as_captured": patch(&part, CARD[0] as usize + 8, CARD[1] as usize + 8),
        "white_as_bitblt": patch(&reference, CARD[0] as usize + 8, CARD[1] as usize + 8),
        "white_as_drawn": patch(&as_drawn, CARD[0] as usize + 8, CARD[1] as usize + 8),
        "displays": displays.iter().map(|d| json!({"left": d.rect.l, "top": d.rect.t,
            "width": d.rect.w(), "height": d.rect.h(), "scale": d.scale})).collect::<Vec<_>>(),
        "desktop": {"width": area.w(), "height": area.h()},
        "whole_frame_read": {"width": whole.0, "height": whole.1, "bytes": whole.2},
        "device_ms": device_ms, "grab_ms": grab_ms, "read_ms": read_ms,
        "seam_x": stage.seam,
        "stage": {"left": stage.rect.l, "top": stage.rect.t, "width": stage.rect.w(), "height": stage.rect.h()},
        "compared_pixels": pixels, "differing_pixels": differing, "largest_channel_difference": worst,
        "colours_left_of_middle": west, "colours_right_of_middle": east,
        "device_references_after_release": left,
        "full_gate": status(full),
        "seam_gate": status(matches),
        "release_gate": status(left == 0 && wgc::live() == 0),
    }))
}

// ---- 2A.1 and 2A.2: the overlay, text, pins ----

struct Captures {
    report: Value,
    /// The capture whose text was read from the Shelf's menu.
    read_shot: u64,
}
fn captures(app: &mut App, stage: &Stage) -> AnyResult<Captures> {
    let mut notices = vec![];
    let note = |app: &App, notices: &mut Vec<String>| {
        notices.extend(notice_of(app));
    };
    let count = |app: &App| app.bar.shelf.store.as_ref().map_or(0, Store::len);
    // Once through every kind of work first: classes are registered,
    // libraries loaded, the recognition engine has run and the menu's
    // surface is drawn. What is counted after that is what a capture
    // leaves behind. What the first of each cost is reported beside it.
    let first_use = Stats::read()?;
    let opened = open(app, 0)?;
    drag(part(stage.rect, CARD), &opened.area)?;
    chosen()?;
    press('S', &opened.area)?;
    closed()?;
    quiet(app)?;
    let o = open(app, 2)?;
    drag(part(stage.rect, CARD), &o.area)?;
    closed()?;
    quiet(app)?;
    let warm = app
        .bar
        .shelf
        .store
        .as_ref()
        .and_then(|s| s.rows().find(|a| a.kind == Made::Shot).map(|a| a.id))
        .ok_or("The first capture was not kept")?;
    {
        // Read back from the store and pinned, through the Shelf's menu.
        let (x, y) = stage.rect.center();
        app.prepare_menu_at(menu::shelf_items(Made::Shot), Owner::Shelf(warm), x, y)?;
        if let Some(m) = &mut app.popup {
            m.selected = 4
        }
        app.popup_action()?;
        app.paint_popup(1.)?;
        quiet(app)?
    }
    pin::close_all();
    app.capture_area(part(stage.rect, PICTURE));
    quiet(app)?;
    app.end_notice();
    app.tick(1.)?;
    app.trim_idle();
    rest(app, 2.)?;
    let before = Stats::read()?;
    let types_before = phase1::handle_types();
    let mut latency = vec![];
    let mut parts = vec![];
    let mut wall = vec![];
    let mut via = opened.via;
    // The working set, read at each step of a capture: the most it was.
    let ws = std::cell::Cell::new(0f64);
    let sample = || ws.set(ws.get().max(Stats::read().map_or(0., |s| s.ws_mib)));
    let mut timed = |app: &mut App, mode: usize| -> AnyResult<overlay::Opened> {
        let start = counter();
        let o = open(app, mode)?;
        wall.push(elapsed_ms(start));
        latency.push(o.shown_ms);
        parts.push(json!({"device_ms": o.device_ms, "grab_ms": o.grab_ms, "shown_ms": o.shown_ms}));
        sample();
        via = o.via;
        Ok(o)
    };

    // A region kept on the Shelf, by its button on the action bar.
    let shots = count(app);
    let o = timed(app, 0)?;
    drag(part(stage.rect, WINDOW), &o.area)?;
    let kept = chosen()?;
    click(Act::Shelf, &o.area)?;
    closed()?;
    sample();
    quiet(app)?;
    sample();
    note(app, &mut notices);
    let newest = app
        .bar
        .shelf
        .store
        .as_ref()
        .and_then(|s| s.rows().next().cloned())
        .ok_or("Nothing was kept")?;
    let shelf_ok = count(app) == shots + 1
        && inside(stage.rect, kept)
        && newest.kind == Made::Shot
        && (newest.w, newest.h) == (kept.w() as u32, kept.h() as u32)
        && newest.file.as_deref().is_some_and(Path::is_file);

    // A region copied, by its key. The proof's clipboard is a record.
    let o = timed(app, 0)?;
    drag(part(stage.rect, PICTURE), &o.area)?;
    let copied = chosen()?;
    press('C', &o.area)?;
    closed()?;
    sample();
    quiet(app)?;
    sample();
    note(app, &mut notices);
    let copy_ok = inside(stage.rect, copied)
        && app.bar.shelf.copied == Some(Copied::Image(copied.w() as u32, copied.h() as u32))
        && count(app) == shots + 1;

    // A region pinned, then the pin's own menu: kept, read, closed.
    let pins_before = pin::count();
    let o = timed(app, 0)?;
    drag(part(stage.rect, CARD), &o.area)?;
    let pinned = chosen()?;
    press('P', &o.area)?;
    closed()?;
    quiet(app)?;
    note(app, &mut notices);
    let pin_made = pin::count() == pins_before + 1;
    let mut pin_menu = false;
    let mut pin_rows = vec![];
    if pin_made {
        // The newest pin is the one over the region just chosen.
        let hwnd = unsafe {
            FindWindowW(pin::CLASS, None).map_err(|_| "The pinned capture has no window")?
        };
        let p = hwnd.0 as isize;
        let (x, y) = pinned.center();
        let act = |app: &mut App, row: usize| -> AnyResult<()> {
            app.prepare_menu_at(menu::pin_items(), Owner::Pin(p), x, y)?;
            if let Some(m) = &mut app.popup {
                m.selected = row
            }
            app.popup_action()?;
            app.paint_popup(1.)?;
            quiet(app)
        };
        app.prepare_menu_at(menu::pin_items(), Owner::Pin(p), x, y)?;
        pin_rows = app
            .popup
            .as_ref()
            .map(|m| m.rows.iter().map(|r| r.label().to_owned()).collect())
            .unwrap_or_default();
        app.dismiss_popup();
        app.paint_popup(1.)?;
        let unkept = pin::source(p).is_none();
        act(app, 3)?;
        note(app, &mut notices);
        let source = pin::source(p);
        let kept_pin = source.is_some_and(|id| app.bar.shelf.get(id).is_some());
        act(app, 3)?;
        let again = notice_of(app);
        act(app, 2)?;
        note(app, &mut notices);
        let read = app.bar.shelf.copied.clone();
        let child = source.and_then(|id| {
            app.bar
                .shelf
                .store
                .as_ref()?
                .child(id, Made::Text)
                .map(|t| t.text.to_string())
        });
        act(app, 4)?;
        pin_menu = unkept
            && kept_pin
            && again.as_deref() == Some("Already on the Shelf")
            && read == Some(Copied::Text(LINES.join("\n")))
            && child.as_deref() == Some(&LINES.join("\n"))
            && pin::count() == pins_before
            && pin_rows == ["Copy", "Annotate…", "OCR Text", "Save to Shelf", "Close"];
    }

    // Text read straight from a region: the overlay ends when the region
    // is chosen.
    app.bar.shelf.copied = None;
    let texts = count(app);
    let o = timed(app, 2)?;
    drag(part(stage.rect, CARD), &o.area)?;
    closed()?;
    sample();
    quiet(app)?;
    sample();
    note(app, &mut notices);
    let text = match app.bar.shelf.copied.clone() {
        Some(Copied::Text(t)) => t,
        _ => String::new(),
    };
    let text_kept = app
        .bar
        .shelf
        .store
        .as_ref()
        .and_then(|s| s.rows().next().cloned())
        .is_some_and(|a| a.kind == Made::Text && a.parent.is_none() && count(app) == texts + 1);
    let ocr_exact = text == LINES.join("\n");

    // A rectangle taken at once, with no overlay: kept and copied.
    let instant = count(app);
    app.capture_area(part(stage.rect, CARD));
    quiet(app)?;
    sample();
    note(app, &mut notices);
    let area_ok = count(app) == instant + 1
        && matches!(app.bar.shelf.copied, Some(Copied::Image(w, h))
            if (w as i32, h as i32) == (CARD[2] - CARD[0], CARD[3] - CARD[1]));

    // Given up: Esc with a region chosen, and a right click with none.
    let events = count(app);
    let o = timed(app, 0)?;
    drag(part(stage.rect, PICTURE), &o.area)?;
    chosen()?;
    press('\u{1b}', &o.area)?;
    closed()?;
    let o = timed(app, 0)?;
    post(WM_RBUTTONDOWN, 2, Some(stage.rect.center()), &o.area)?;
    pump();
    closed()?;
    quiet(app)?;
    let cancel_ok = count(app) == events;
    // And opened only to be timed.
    for _ in 0..6 {
        let o = timed(app, 0)?;
        press('\u{1b}', &o.area)?;
        closed()?;
        quiet(app)?
    }
    let peak = peak_ws_mib();
    // The Shelf's own menu on the newest picture: copy, read, pin, delete.
    let shot = app
        .bar
        .shelf
        .store
        .as_ref()
        .and_then(|s| s.rows().find(|a| a.kind == Made::Shot).cloned())
        .ok_or("No capture on the Shelf")?;
    let (x, y) = stage.rect.center();
    let act = |app: &mut App, id: u64, kind: Made, row: usize| -> AnyResult<()> {
        app.prepare_menu_at(menu::shelf_items(kind), Owner::Shelf(id), x, y)?;
        if let Some(m) = &mut app.popup {
            m.selected = row
        }
        app.popup_action()?;
        app.paint_popup(1.)?;
        quiet(app)
    };
    app.bar.shelf.copied = None;
    act(app, shot.id, Made::Shot, 1)?;
    let menu_copy = app.bar.shelf.copied == Some(Copied::Image(shot.w, shot.h));
    act(app, shot.id, Made::Shot, 3)?;
    let read_text = app.bar.shelf.copied.clone();
    let menu_read = read_text == Some(Copied::Text(LINES.join("\n")))
        && app
            .bar
            .shelf
            .store
            .as_ref()
            .and_then(|s| s.child(shot.id, Made::Text))
            .is_some_and(|t| *t.text == LINES.join("\n"));
    // Asked again, what was read is copied without reading it again.
    let texts_before = count(app);
    app.bar.shelf.copied = None;
    act(app, shot.id, Made::Shot, 3)?;
    let menu_read = menu_read
        && count(app) == texts_before
        && app.bar.shelf.copied == Some(Copied::Text(LINES.join("\n")));
    act(app, shot.id, Made::Shot, 4)?;
    let menu_pin = pin::count() == pins_before + 1;
    pin::close_all();
    // A capture made only to be deleted: its folder goes with its line.
    app.capture_area(part(stage.rect, PICTURE));
    quiet(app)?;
    let doomed = app
        .bar
        .shelf
        .store
        .as_ref()
        .and_then(|s| s.rows().next().cloned())
        .ok_or("Nothing to delete")?;
    let folder = out_of(&doomed);
    let there = folder.as_deref().is_some_and(Path::is_dir);
    let total = count(app);
    act(app, doomed.id, Made::Shot, 6)?;
    let menu_delete = there
        && count(app) == total - 1
        && app.bar.shelf.get(doomed.id).is_none()
        && folder.as_deref().is_some_and(|f| !f.exists());

    // Every device and thread a capture made is gone again.
    app.end_notice();
    app.tick(1.)?;
    app.trim_idle();
    let after = settled(app, &before, 12.)?;
    let types_after = phase1::handle_types();
    let mut moved = serde_json::Map::new();
    for (name, n) in &types_after {
        let d = n - types_before.get(name).copied().unwrap_or(0);
        if d != 0 {
            moved.insert(name.clone(), json!(d));
        }
    }
    let released = wgc::live() == 0 && wgc::last_release() == Some(0);
    let workers = shelf::workers() + capture::ocr::workers();
    let report = json!({
        "via": format!("{via:?}"),
        "warp": opened.warp,
        "capture_to_overlay_ms": distribution(latency),
        "request_to_overlay_ms": distribution(wall),
        "opens": parts,
        "ws_peak_while_capturing_mib": ws.get(),
        "ws_before_capturing_mib": before.ws_mib,
        "process_peak_ws_mib": peak,
        "first_use": {"before": first_use, "gdi": before.gdi as i64 - first_use.gdi as i64,
            "user": before.user as i64 - first_use.user as i64,
            "handles": before.handles as i64 - first_use.handles as i64},
        "handle_types_moved": moved,
        "regions": {"kept": [kept.w(), kept.h()], "copied": [copied.w(), copied.h()], "pinned": [pinned.w(), pinned.h()]},
        "text_read": text,
        "text_from_shelf_menu": format!("{read_text:?}"),
        "pin_menu_rows": pin_rows,
        "notices": notices,
        "before": before, "after": after,
        "delta": {"gdi": after.gdi as i64 - before.gdi as i64, "user": after.user as i64 - before.user as i64,
            "handles": after.handles as i64 - before.handles as i64},
        "devices_alive": wgc::live(), "last_release_references": wgc::last_release(),
        "workers_alive": workers,
        "gates": {
            "overlay_shelf": status(shelf_ok), "overlay_copy": status(copy_ok),
            "overlay_pin": status(pin_made), "pin_menu": status(pin_menu),
            "ocr_exact": status(ocr_exact && text_kept),
            "ocr_worker_exits": status(workers == 0),
            "instant_capture": status(area_ok), "overlay_cancel": status(cancel_ok),
            "shelf_menu": status(menu_copy && menu_read && menu_pin && menu_delete),
            "device_released": status(released),
            "capture_handles": status(held(&before, &after)),
            "notices": status(["Saved to Shelf", "Copied", "Pinned"].iter().all(|n| notices.iter().any(|m| m == n))
                && notices.iter().any(|m| m == &format!("Copied {} characters", text.chars().count()))),
        }
    });
    Ok(Captures {
        report,
        read_shot: shot.id,
    })
}
/// The folder the store keeps for a record.
fn out_of(a: &artifacts::Artifact) -> Option<std::path::PathBuf> {
    a.file.as_deref()?.parent().map(Path::to_owned)
}
/// What one pinned capture costs, and that closing it gives all of it back.
fn pins(app: &mut App) -> AnyResult<Value> {
    let picture = || {
        let (w, h) = (800u32, 500u32);
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                pixels.extend([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8, 255])
            }
        }
        Image {
            width: w,
            height: h,
            pixels,
        }
    };
    rest(app, 0.5)?;
    let before = Stats::read()?;
    let pins: Vec<isize> = (0..4)
        .filter_map(|_| pin::open(picture(), None, None, false))
        .collect();
    pump();
    let open = Stats::read()?;
    let (count, bytes) = (pin::count(), pin::bytes());
    for p in &pins {
        pin::close(*p);
    }
    let after = settled(app, &before, 6.)?;
    let pass = pins.len() == 4
        && count == 4
        && bytes == 4 * 800 * 500 * 4
        && pin::count() == 0
        && pin::bytes() == 0
        && held(&before, &after);
    Ok(json!({
        "pins": pins.len(), "picture": [800, 500],
        "per_pin_pixels_mib": bytes as f64 / 4. / 1048576.,
        "per_pin_private_mib": (open.private_mib - before.private_mib) / 4.,
        "per_pin_user_objects": (open.user as f64 - before.user as f64) / 4.,
        "per_pin_gdi_objects": (open.gdi as f64 - before.gdi as f64) / 4.,
        "before": before, "open": open, "after": after,
        "private_after_close_mib": after.private_mib - before.private_mib,
        "gate": status(pass),
    }))
}

// ---- The Shelf on the Notch, the Dock and Search ----

fn shelf_activity(app: &mut App, out: &Path) -> AnyResult<Value> {
    let s = app.notch_at;
    if app.screens[s].notch.is_none() {
        return Err("The proof needs a Notch".into());
    }
    let shots_shown = app.bar.shelf.store.as_ref().map_or(0, |st| {
        st.rows()
            .take(island::SHELF)
            .filter(|a| a.kind == Made::Shot)
            .count()
    });
    // Pictures are loaded for an open Shelf and no sooner.
    app.island_state(State::Rest);
    app.trim_idle();
    let none_at_rest = app.bar.shelf.cells.is_empty();
    app.open_shelf();
    quiet(app)?;
    app.tick(1.)?;
    let loaded = app.bar.shelf.cells.len();
    let shown = app.screens[s]
        .island()
        .shelf
        .iter()
        .filter(|i| i.thumb.is_some())
        .count();
    let cells = app.screens[s].island().shelf.len();
    // Files held over the Notch, then let go: one it may point at, one on
    // the excluded drive, and the first one again.
    app.island_state(State::Rest);
    app.shelf_over(s, true);
    let opened = {
        let island = app.screens[s].island();
        island.dropping && island.state == State::Expanded && island.tab == 1
    };
    app.shelf_over(s, false);
    let restored = {
        let island = app.screens[s].island();
        !island.dropping && island.state == State::Rest
    };
    let file = out.join("Shelf files").join("Dropped brief.txt");
    std::fs::write(&file, b"{}")?;
    let total = app.bar.shelf.store.as_ref().map_or(0, Store::len);
    app.shelf_over(s, true);
    app.shelf_drop(
        s,
        vec![
            file.clone(),
            Path::new(r"D:\Captures\old.png").into(),
            file.clone(),
        ],
    );
    let newest = app
        .bar
        .shelf
        .store
        .as_ref()
        .and_then(|st| st.rows().next().cloned());
    let dropped = app.bar.shelf.store.as_ref().map_or(0, Store::len) == total + 1
        && newest
            .is_some_and(|a| a.kind == Made::File && a.file.as_deref() == Some(file.as_path()))
        && app.screens[s].island().state == State::Expanded
        && !app.screens[s].island().dropping;
    quiet(app)?;
    // Dragging out hands the shell's own data object for the file.
    let shot = app
        .bar
        .shelf
        .store
        .as_ref()
        .and_then(|st| st.rows().find(|a| a.kind == Made::Shot)?.file.clone())
        .ok_or("No capture to drag")?;
    let object = dragout::object(&[(shot, false)]).is_ok();
    // A notice comes down by itself and the Notch goes back as it stood.
    app.island_state(State::Rest);
    app.notice("Saved to Shelf");
    // The Notch that says it is the one on the display the pointer is on.
    let n = app
        .screens
        .iter()
        .position(|x| x.notch.as_ref().is_some_and(|n| n.1.notice.is_some()))
        .unwrap_or(s);
    let up = app.screens[n].island().state == State::Glance
        && app.screens[n].island().notice.as_deref() == Some("Saved to Shelf")
        && app.bar.shelf.notice_until.is_some();
    app.shelf_tick(now() + 60.)?;
    let down = app.screens[n].island().state == State::Rest
        && app.screens[n].island().notice.is_none()
        && app.bar.shelf.notice_until.is_none();
    app.tick(1.)?;
    // Closed and idle, the pictures are dropped again.
    app.trim_idle();
    let dropped_pictures = app.bar.shelf.cells.is_empty()
        && app.screens[s]
            .island()
            .shelf
            .iter()
            .all(|i| i.thumb.is_none());
    Ok(json!({
        "cells": cells, "pictures_wanted": shots_shown, "pictures_loaded": loaded, "pictures_shown": shown,
        "pictures_at_rest": !none_at_rest,
        "notch_takes_drops": app.shelf_drops(),
        "gates": {
            "thumbnails_lazy": status(none_at_rest && loaded == shots_shown && shown == shots_shown
                && shots_shown > 0 && dropped_pictures),
            "drop_opens_shelf": status(opened && restored),
            "drop_adds_allowed_only": status(dropped),
            "drop_registered": status(app.shelf_drops()),
            "drag_out_object": status(object),
            "notice_comes_down": status(up && down),
        }
    }))
}
fn dock_and_search(app: &mut App, read_shot: u64) -> AnyResult<Value> {
    // This fixture exercises Capture with Dictate hidden.
    let saved_suite = app.bar.prefs.dock_suite;
    app.bar.prefs.dock_suite = DockSuiteIcons {
        capture: true,
        ..Default::default()
    };
    app.apply_preferences();
    let capture = app.dock().suite_slot_at(0).ok_or("Missing Capture plate")?;
    app.prepare_popup(0)?;
    let rows: Vec<String> = app
        .popup
        .as_ref()
        .map(|m| m.rows.iter().map(|r| r.label().to_owned()).collect())
        .unwrap_or_default();
    let bound = [
        HotkeyAction::CaptureRegion,
        HotkeyAction::CaptureScreen,
        HotkeyAction::CaptureOcr,
        HotkeyAction::RecordRegion,
        HotkeyAction::RecordScreen,
    ]
    .map(|a| app.hotkeys.key(a).unwrap_or_default().to_owned());
    let expected: Vec<String> =
        menu::capture_items([&bound[0], &bound[1], &bound[2], &bound[3], &bound[4]])
            .iter()
            .map(|i| i.label().to_owned())
            .collect();
    app.popup_action()?;
    app.paint_popup(1.)?;
    let from_menu = overlay::is_open();
    overlay::cancel();
    // A click on the tile itself.
    app.suite(capture)?;
    let from_tile = overlay::is_open();
    overlay::cancel();
    quiet(app)?;
    // The menu's last row opens the Notch on its Shelf.
    app.island_state(State::Rest);
    app.prepare_popup(0)?;
    if let Some(m) = &mut app.popup {
        m.selected = 5
    }
    app.popup_action()?;
    app.paint_popup(1.)?;
    app.bar.prefs.dock_suite = saved_suite;
    app.apply_preferences();
    let opens_shelf = app.island().state == State::Expanded && app.island().tab == 1;
    quiet(app)?;
    app.island_state(State::Rest);
    // The Shelf hotkey (`Alt+\``) toggles the Expanded Notch Shelf open and closed cleanly.
    app.trigger_hotkey_action(HotkeyAction::Shelf)?;
    let shelf_toggle_open = app.island().state == State::Expanded && app.island().tab == 1;
    quiet(app)?;
    app.trigger_hotkey_action(HotkeyAction::Shelf)?;
    let shelf_toggle_close = app.island().state == State::Rest;
    let shelf_hotkey = app
        .hotkeys
        .key(HotkeyAction::Shelf)
        .unwrap_or_default()
        .to_owned();

    // Search: the commands capture & record, and a capture is a result.
    let mut commands = vec![];
    for (query, title) in [
        ("capture region", "Capture Region"),
        ("capture text", "Capture Text (OCR)"),
        ("record region", "Record Region"),
    ] {
        app.open(true)?;
        app.bar.set(query);
        let found = app.bar.selected().map(|e| e.title.to_string());
        app.key(VK_RETURN.0)?;
        let started = overlay::is_open() && !app.visible;
        overlay::cancel();
        quiet(app)?;
        commands.push(
            json!({"query": query, "selected": found, "starts_a_capture": started,
            "pass": found.as_deref() == Some(title) && started}),
        )
    }
    app.open(true)?;
    app.bar.set("capture screen");
    let screen = app.bar.selected().map(|e| e.title.to_string());
    app.bar.set("record screen");
    let record = app.bar.selected().map(|e| e.title.to_string());
    let commands_ok = commands.iter().all(|c| c["pass"] == true)
        && screen.as_deref() == Some("Capture Screen")
        && record.as_deref() == Some("Record Screen")
        && !overlay::is_open();
    // A capture found by its name, with its picture in the preview pane.
    app.bar.preview = true;
    app.bar.set("screenshot");
    let hits: Vec<(usize, u64)> = app
        .bar
        .search
        .hits
        .iter()
        .enumerate()
        .filter_map(|(i, h)| {
            let e = app.bar.search.entry(h.id)?;
            Some((i, app.bar.artifact(e)?.id))
        })
        .collect();
    let row = hits
        .iter()
        .find(|h| h.1 == read_shot)
        .or(hits.first())
        .copied()
        .ok_or("No capture is a result")?;
    app.bar.select(row.0);
    app.tick(0.016)?;
    quiet(app)?;
    let pictured = app.bar.shelf.preview.as_ref().is_some_and(|p| p.0 == row.1);
    let buttons = [
        (594., Hit::Button(Action::Primary)),
        (674., Hit::Button(Action::Annotate)),
        (778., Hit::Button(Action::CopyItem)),
        (862., Hit::Button(Action::PinScreen)),
    ]
    .iter()
    .all(|(x, hit)| app.bar.hit(*x + 30., 385.) == Some(*hit));
    // Enter opens it. In a proof nothing is launched: Search closes.
    app.key(VK_RETURN.0)?;
    let closes = !app.visible;
    app.tick(1.)?;
    pump();
    let text_rows = {
        app.bar.set("invoice");
        app.bar
            .search
            .hits
            .iter()
            .filter_map(|h| app.bar.search.entry(h.id))
            .filter(|e| e.kind == search::Kind::Capture)
            .count()
    };
    app.bar.set("");
    Ok(json!({
        "capture_menu": rows, "capture_keys": bound, "shelf_hotkey": shelf_hotkey,
        "shelf_toggle_ok": shelf_toggle_open && shelf_toggle_close,
        "conflicts": app.hotkeys.conflicts,
        "commands": commands, "record_screen_command": record,
        "capture_results": hits.len(), "text_results": text_rows,
        "gates": {
            "dock_capture_menu": status(rows == expected && rows.len() == 6 && rows[5] == "Open Shelf"
                && rows[0].starts_with("Capture Region") && rows[1].starts_with("Capture Screen")
                && rows[2].starts_with("Capture Text / OCR") && rows[3].starts_with("Record Region")
                && rows[4].starts_with("Record Screen")),
            "capture_hotkeys": status(bound.iter().all(|k| !k.is_empty()) && !shelf_hotkey.is_empty()),
            "dock_starts_capture": status(from_menu && from_tile && opens_shelf && shelf_toggle_open && shelf_toggle_close),
            "search_commands": status(commands_ok),
            "search_artifacts": status(!hits.is_empty() && text_rows > 0 && pictured && buttons && closes),
        }
    }))
}
use launcher::Hit;

// ---- The stills ----

fn stills(app: &mut App, out: &Path, read_shot: u64) -> AnyResult<()> {
    let p = Palette::of(Look::default(), false);
    let pitch = app.palettes[NOTCH];
    let bg = phase1::wallpaper(2480, 1720);
    let backdrop = |c: &Canvas, w, h| {
        c.image(&bg, 0., 0., w, h);
        c.fill(0., 0., w, h, 0., 0x050506, 0.46)
    };
    let heading = |c: &Canvas, text: &str, x: f32, y: f32, w: f32| {
        c.text(text, x, y, w, 15., 1, WHITE);
        c.fill(x, y + 17., w, c.px, 0., WHITE, 0.3)
    };

    // The Shelf as the Notch shows it, with the pictures it loaded.
    app.open_shelf();
    quiet(app)?;
    let items = app.bar.shelf.items();
    let controls = vec![
        (2, "Dark Mode".to_owned(), "On".to_owned()),
        (9, "Volume".to_owned(), "68%".to_owned()),
        (3, "Brightness".to_owned(), "42%".to_owned()),
    ];
    let notch =
        |state: State, shelf: Vec<island::ShelfItem>, dropping: bool, notice: Option<&str>| {
            let mut island = Island {
                state,
                tab: 1,
                shelf,
                dropping,
                notice: notice.map(str::to_owned),
                controls: controls.clone(),
                ..Default::default()
            };
            island.hover.target = (state == State::Expanded && !dropping && island.shelf.len() > 1)
                .then_some(island::Control::Item(1));
            island.update(1., true);
            island
        };
    let mut item_menu = menu::Menu::new(menu::shelf_items(Made::Shot), Some(menu::CHROME), 0);
    item_menu.selected = 2;
    item_menu.hover = Some(2);
    item_menu.update(1., true);
    (item_menu.x, item_menu.y) = (760., 150.);
    app.renderer
        .png(&out.join("phase2a_notch_shelf.png"), 1240, 860, |c| {
            backdrop(c, 1240., 860.);
            heading(
                c,
                "Shelf with captures, extracted text, dropped files and an open menu",
                60.,
                40.,
                1120.,
            );
            c.local(60., 72., 1.2, || {
                notch(State::Expanded, items.clone(), false, None).draw(c, pitch)
            });
            item_menu.draw(c);
            heading(c, "Empty", 60., 430., 520.);
            c.local(70., 462., 1., || {
                notch(State::Expanded, vec![], false, None).draw(c, pitch)
            });
            heading(c, "Files held over the Notch", 660., 430., 520.);
            c.local(670., 462., 1., || {
                notch(State::Expanded, items.clone(), true, None).draw(c, pitch)
            });
            heading(c, "Confirmations on the resting Notch", 60., 752., 1120.);
            for (i, text) in ["Saved to Shelf", "Copied 61 characters", "Pinned"]
                .into_iter()
                .enumerate()
            {
                c.local(20. + i as f32 * 380., 784., 1., || {
                    notch(State::Glance, vec![], false, Some(text)).draw(c, pitch)
                })
            }
        })?;
    app.island_state(State::Rest);

    // The overlay over a desktop the proof draws, and a pinned capture.
    let (dw, dh) = (1920, 1080);
    let desk = phase1::wallpaper(dw as u32, dh as u32);
    let windows = [
        (240, 150, 1000, 700, "Forge build log"),
        (1080, 260, 1740, 620, "Invoice 4821"),
    ];
    let desktop = {
        let file = out.join("phase2-drawing.tmp.png");
        // Drawn at one to one: half the canvas unit is one pixel.
        app.renderer.png(&file, dw as u32 / 2, dh as u32 / 2, |c| {
            c.local(0., 0., 0.5, || {
                c.image(&desk, 0., 0., dw as f32, dh as f32);
                let (l, t, r, b, _) = windows[0];
                mock_window(c, l as f32, t as f32, (r - l) as f32, (b - t) as f32, 5);
                let (l, t, r, b, _) = windows[1];
                c.shadow(l as f32, t as f32, (r - l) as f32, (b - t) as f32, 0., 12.);
                card(c, l as f32, t as f32, (r - l) as f32, (b - t) as f32)
            })
        })?;
        let image = render::decode_png(&std::fs::read(&file)?).ok_or("No desktop picture")?;
        std::fs::remove_file(file)?;
        image
    };
    let area = Area {
        l: 0,
        t: 0,
        r: dw,
        b: dh,
    };
    let mut scene = overlay::Scene::new(
        vec![Display {
            rect: area,
            work: Area { b: dh - 48, ..area },
            scale: 1.,
            hmon: 0,
        }],
        windows
            .iter()
            .rev()
            .map(|(l, t, r, b, title)| capture::Win {
                rect: Area {
                    l: *l,
                    t: *t,
                    r: *r,
                    b: *b,
                },
                title: (*title).into(),
            })
            .collect(),
        capture::Intent::Capture,
        900,
        400,
    );
    let free = overlay::Mods {
        shift: false,
        alt: true,
    };
    scene.moved(1040, 220, free);
    scene.down(1040, 220);
    scene.moved(1100, 280, free);
    scene.moved(1780, 660, free);
    scene.up(1780, 660);
    let chosen = scene.selection().ok_or("The still has no selection")?;
    if let Some(bar) = scene.bar() {
        let (x, y) = bar.buttons[1].1.center();
        scene.moved(x, y, free);
    }
    let frame = capture::Frame::new(area, desktop.pixels).ok_or("The desktop is not a frame")?;
    let over = overlay::still(&scene, &frame).ok_or("The overlay did not draw")?;
    let pinned = frame.crop(chosen).ok_or("Nothing to pin")?;
    let pinned = capture::frame::downscale(&pinned, 520, 330);
    let pin_card = pin::card(&pinned, 1.).ok_or("The pin did not draw")?;
    let pin_held = pin::card_lifted(&pinned, 1., 1.).ok_or("The pin did not draw")?;
    let mut pin_menu = menu::Menu::new(menu::pin_items(), Some(menu::CHROME), 0);
    pin_menu.selected = 2;
    pin_menu.hover = Some(2);
    pin_menu.update(1., true);
    (pin_menu.x, pin_menu.y) = (724., 830.);
    app.renderer.png(
        &out.join("phase2a_capture_overlay_and_pin.png"),
        1280,
        1040,
        |c| {
            backdrop(c, 1280., 1040.);
            heading(
                c,
                "Capture overlay with selected region, size and action bar",
                40.,
                36.,
                1200.,
            );
            c.shadow(40., 68., 1200., 675., 8., 14.);
            c.rounded_image(&over, 40., 68., 1200., 675., 8., false);
            heading(
                c,
                "Pinned capture at rest, under the pointer and with its menu open",
                40.,
                780.,
                1200.,
            );
            for (card, x) in [(&pin_card, 40.), (&pin_held, 372.)] {
                c.image(
                    card,
                    x,
                    812.,
                    card.width as f32 / 2. * 1.1,
                    card.height as f32 / 2. * 1.1,
                )
            }
            pin_menu.draw(c)
        },
    )?;

    // Search: a capture as a result, and a text read from one.
    let looks = app.palettes[SEARCH];
    let mut bars: Vec<Image> = vec![];
    for (query, kind, wanted) in [
        ("screenshot", Made::Shot, Some(read_shot)),
        ("invoice", Made::Text, None),
    ] {
        app.open(true)?;
        app.bar.preview = true;
        app.place_search(app.search_monitor());
        app.bar.set(query);
        let rows: Vec<(usize, u64)> = app
            .bar
            .search
            .hits
            .iter()
            .enumerate()
            .filter_map(|(i, h)| {
                let a = app.bar.artifact(app.bar.search.entry(h.id)?)?;
                (a.kind == kind).then_some((i, a.id))
            })
            .collect();
        let row = rows
            .iter()
            .find(|r| Some(r.1) == wanted)
            .or(rows.first())
            .ok_or("Search shows no capture for the still")?;
        app.bar.select(row.0);
        app.tick(0.016)?;
        quiet(app)?;
        app.bar.update(1., true);
        app.bar.reveal = Spring::new(1.);
        bars.push(drawn(app, out, 1000, 524, |c| app.bar.draw(c, looks))?);
        app.close(false, false)?;
        app.tick(1.)?;
        pump()
    }
    app.renderer
        .png(&out.join("phase2a_search_artifacts.png"), 1080, 1150, |c| {
            backdrop(c, 1080., 1150.);
            heading(
                c,
                "Capture preview in Search with size, time and extracted text",
                60.,
                30.,
                960.,
            );
            c.image(&bars[0], 40., 44., 1000., 524.);
            heading(c, "Screen text in Search", 60., 592., 960.);
            c.image(&bars[1], 40., 606., 1000., 524.)
        })?;
    app.bar.set("");
    let _ = p;
    Ok(())
}

pub fn phase2(app: &mut App, out: &Path) -> AnyResult<()> {
    if app.bar.writable {
        return Err("The Phase 2 proof never runs on the shell's own store".into());
    }
    let out = &std::env::current_dir()?.join(out);
    std::fs::create_dir_all(out)?;
    let _tray = native::Tray::new(app.win(SEARCH), &app.hotkeys.name)?;
    // The shell as it runs: its catalog, its icons, every drop target.
    app.take_drops();
    app.watch(Some(out));
    app.scan();
    app.read_settings();
    app.finish_scan();
    app.finish_settings();
    app.sync_icons(true);
    app.layout()?;
    let bg = phase1::wallpaper(STAGE.0 as u32, STAGE.1 as u32);

    let store = store(app, out, &bg)?;
    println!("Store {store}");
    let real = tier(&mut app.bar.search);
    let synthetic = tier(&mut search::Search::new(
        search::CatalogSnapshot::synthetic(),
    ));
    // Search goes back to the rows of the store itself.
    app.bar.index_artifacts();
    app.bar.set("");
    println!("Tier 0 with 256 artifact rows: real {real}, synthetic {synthetic}");

    let stage = stage(app, &bg)?;
    let frame = frame(app, out, &bg, &stage)?;
    println!("Frame {frame}");
    let captures = captures(app, &stage)?;
    println!("Captures {}", captures.report);
    let pins = pins(app)?;
    println!("Pins {pins}");
    let shelf = shelf_activity(app, out)?;
    println!("Shelf {shelf}");
    let surfaces = dock_and_search(app, captures.read_shot)?;
    println!("Dock and Search {surfaces}");
    // Phase 2C.1: Out-of-process Screen Recorder (`--record-host`) against our test stage window.
    let (recorder, clip_id) = phase2c::recorder_proof(app, stage.rect)?;
    println!("Recorder {recorder}");
    drop(stage);
    pin::close_all();
    quiet(app)?;

    // Phase 2B: real WASAPI mic & FFT, scripted Dictate + gated insert, Ask+Web + TTS, Settings > Voice.
    let voice_mic = phase2b::mic_and_fft(app)?;
    println!("Voice Mic & FFT {voice_mic}");
    let (voice_dictate, transcript_id) = phase2b::dictate_and_insert(app)?;
    println!("Voice Dictate & Insert {voice_dictate}");
    let (voice_ask, note_id) = phase2b::ask_web_and_tts(app)?;
    println!("Voice Ask & TTS {voice_ask}");
    let voice_settings = phase2b::settings_voice_capture(app, out)?;
    println!("Settings > Voice {voice_settings}");
    quiet(app)?;

    // Phase 2C.2 & 2C.3: On-demand Annotation Editor, Live Dictation Strip, Cleanup Styles & Importers.
    let editor_proof = phase2c::annotation_editor_proof(app, out, captures.read_shot)?;
    println!("Annotation Editor {editor_proof}");
    let dictation_importers = phase2c::dictation_cleanup_and_importers(app, out)?;
    println!("Dictation Cleanup & Importers {dictation_importers}");
    quiet(app)?;

    // At rest after all of it (Capture + OCR + Pin + Shelf + Recorder + Mic + Voice/TTS + Settings + Editor + Importers).
    app.end_notice();
    app.island_state(State::Rest);
    app.tick(1.)?;
    app.trim_idle();
    rest(app, 4.)?;
    let idle = idle(app, None, None)?;
    let waits = [
        app.reflow_at,
        app.trim_at,
        app.items.bin_at,
        app.bar.shelf.notice_until,
    ]
    .into_iter()
    .chain(app.cover_at)
    .flatten()
    .count();
    let audio_sessions_idle = voice::mic::active_self_audio_sessions();
    let voice_threads_idle = voice::mic::active_threads() + voice::pipeline::active_workers();
    let at_rest = waits == 0
        && !app.moving()
        && !overlay::is_open()
        && pin::count() == 0
        && wgc::live() == 0
        && shelf::workers() + capture::ocr::workers() == 0
        && voice_threads_idle == 0
        && audio_sessions_idle == 0
        && chord::active_threads() == 0
        && app.voice_hold.is_none()
        && !app.voice_engine.is_active()
        && !app.recorder.is_active()
        && record_host::active_readers() == 0
        && !app.editor.visible()
        && editor_host::active_readers() == 0
        && !app.ui.visible()
        && app.bar.shelf.cells.is_empty()
        && app.bar.shelf.preview.is_none()
        && app.bar.shelf.preview_text.is_none();
    println!("Idle {idle}");

    let lock = std::fs::read_to_string(std::env::current_dir()?.join("Cargo.lock")).ok();
    let cargo_lock_packages = lock.map(|l| l.matches("[[package]]").count());
    let mut gates = json!({
        "store_reload": store["reload_gate"], "d_drive_refused": store["d_gate"],
        "tier0_real_256": real["gate"], "tier0_10000_256": synthetic["gate"],
        "whole_desktop_frame": frame["full_gate"], "seam_matches_bitblt": frame["seam_gate"],
        "frame_device_released": frame["release_gate"],
        "pins_released": pins["gate"],
        "idle_ws": idle["ws_gate"], "idle_cpu": idle["cpu_gate"], "idle_process": idle["process_gate"],
        "idle_no_waits": status(at_rest),
        "idle_zero_audio_sessions": status(audio_sessions_idle == 0 && voice_threads_idle == 0),
        "cargo_lock_zero_new_deps": status(cargo_lock_packages == Some(70)),
    });
    for group in [
        &captures.report["gates"],
        &shelf["gates"],
        &surfaces["gates"],
        &voice_mic["gates"],
        &voice_dictate["gates"],
        &voice_ask["gates"],
        &voice_settings["gates"],
        &recorder["gates"],
        &editor_proof["gates"],
        &dictation_importers["gates"],
    ] {
        for (name, value) in group.as_object().unwrap() {
            gates[name] = value.clone()
        }
    }
    let report = json!({
        "store": store, "tier0_real": real, "tier0_10000": synthetic,
        "tier0_allocations": "0, asserted by crates/search/tests/allocations.rs (artifact_rows_reuse_storage)",
        "frame": frame, "captures": captures.report, "pins": pins, "shelf": shelf, "dock_and_search": surfaces,
        "voice_mic_fft": voice_mic, "voice_dictate_insert": voice_dictate, "voice_ask_tts": voice_ask,
        "voice_settings": voice_settings,
        "recorder": recorder, "annotation_editor": editor_proof, "dictation_cleanup_importers": dictation_importers,
        "idle": idle, "pending_waits": waits,
        "idle_audio_sessions": audio_sessions_idle, "idle_voice_threads": voice_threads_idle,
        "hotkeys": app.hotkeys.bound.iter().map(|(a, k)| json!({"action": format!("{a:?}"), "key": k})).collect::<Vec<_>>(),
        "conflicts": app.hotkeys.conflicts,
        "cargo_lock_packages": cargo_lock_packages,
        "gates": gates,
    });
    std::fs::write(
        out.join("phase2-report.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    stills(app, out, captures.read_shot)?;
    phase2b::stills_2b(app, out, transcript_id, note_id)?;
    phase2c::stills_2c(app, out, clip_id)?;
    app.trim_idle();
    let stats = &idle["stats"];
    println!(
        "Idle  WS {} MiB  Private {} MiB  CPU {}%  GDI {}  USER {}  Handles {}  Processes {}  Waits {waits}",
        stats["ws_mib"], stats["private_mib"], idle["cpu_percent"], stats["gdi"], stats["user"],
        stats["handles"], stats["processes"]
    );
    let all = gates.as_object().unwrap();
    let passed = all.values().filter(|v| *v == "pass").count();
    println!("Gates {passed}/{} {gates}", all.len());
    if passed != all.len() {
        return Err("Phase 2 gate failed".into());
    }
    Ok(())
}
