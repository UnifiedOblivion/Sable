//! Pictures of a search below the open folder: what it finds while it still
//! looks, what it says where there is nothing, and one name many times.
use super::*;
use crate::tests::below::Far;
use platform_win::listing::Reached;

const AT: &str = r"C:\Users\one\Projects\Sable";
const DAY: i64 = 24 * HOUR;

/// What people have below a folder: near and far, long and short, and in
/// every direction letters are written in.
fn far() -> Vec<Far<'static>> {
    let ago = |days: i64| now_ticks() - days * DAY;
    vec![
        ("", "Report.docx", 48_120, ago(2), 0),
        ("Photos", "Report photos", 0, ago(12), DIR),
        (r"Photos\2024", "Report cover.jpg", 6_912_004, ago(500), 0),
        (
            r"Customers\Zeichnungen für Köln (überarbeitet)\2025\Second round\With comments",
            "Annual report 2025, final version with comments from everyone.docx",
            2_483_112,
            ago(9),
            0,
        ),
        ("Archive", "report.pdf", 1_204_331, ago(20), 0x40_0000),
        ("تقارير", "report.pdf", 91_002, ago(3), 0),
        (
            r"تقارير\٢٠٢٦\المشروع",
            "report نهائي.docx",
            4_120,
            ago(3),
            0,
        ),
        (r"写真\二〇二六年", "report 写真.xlsx", 318_422, ago(49), 0),
        ("Downloads", "report\u{202e}fdp.exe", 24_117_248, ago(1), 0),
        (r"a\b\c\d\e\f\g", "report.txt", 12, ago(1), 0),
    ]
}
/// One name in many folders.
fn same() -> Vec<Far<'static>> {
    let ago = |days: i64| now_ticks() - days * DAY;
    vec![
        ("", "Desert at dawn.jpg", 6_912_004, ago(1), 0),
        ("Backup", "Desert at dawn.jpg", 6_912_004, ago(30), 0),
        (r"Photos\2024", "Desert at dawn.jpg", 5_104_221, ago(500), 0),
        (r"Photos\2025", "Desert at dawn.jpg", 6_912_004, ago(200), 0),
        (
            r"Customers\Summer film, first cut\Stills",
            "Desert at dawn.jpg",
            812_004,
            ago(12),
            0,
        ),
    ]
}
/// The window with a filter that goes on below, before anything was found.
fn begins(scale: f32, size: (f32, f32), word: &str) -> (Stage, u64) {
    let mut s = stage(scale);
    s.f.motion = false;
    s.f.size = size;
    s.show(AT, &project());
    s.f.wants();
    s.f.now += 1.;
    let ticket = s.look_below(word);
    (s, ticket)
}
fn icons(s: &mut Stage, size: char) {
    let both = Mods {
        shift: true,
        ..CTRL
    };
    s.key(Key::Letter(size), both)
}
/// The largest text of Windows, on a small display.
fn large(l: &Look) {
    let (mut s, ticket) = begins(2.25, (546., 307.), "desert");
    s.found(ticket, &same(), false);
    s.f.reach_row(0, 1, crate::Reach::Only);
    picture(&mut s, l, "below-large");
    icons(&mut s, '3');
    picture(&mut s, l, "below-large-icons");
    let mut s = stage(2.25);
    s.f.motion = false;
    s.f.size = (640., 400.);
    s.show(AT, &project());
    s.key(Key::Letter('F'), CTRL);
    s.text("plan");
    picture(&mut s, l, "below-large-offer")
}
pub fn below(l: &Look, scale: f32) {
    // It has found some, and still looks.
    let (mut s, ticket) = begins(scale, (1180., 560.), "report");
    s.found(ticket, &far(), false);
    s.f.reach_row(0, 3, crate::Reach::Only);
    picture(&mut s, l, "below-arriving");
    // The same as pictures.
    icons(&mut s, '2');
    s.f.size.1 = 760.;
    picture(&mut s, l, "below-icons");
    // Over, with one name many times, and some it could not look into.
    let (mut s, ticket) = begins(scale, (940., 420.), "desert");
    let reached = Reached {
        shut: 3,
        away: 1,
        ..Default::default()
    };
    s.found_with(ticket, &same(), reached, true);
    s.f.reach_row(0, 2, crate::Reach::Only);
    let at = s.middle(Spot::Below(0));
    s.f.moved(at, NONE);
    picture(&mut s, l, "below-same");
    // Nothing here matches, and the step below is offered.
    let mut s = stage(scale);
    s.f.motion = false;
    s.f.size = (940., 420.);
    s.show(AT, &project());
    s.key(Key::Letter('F'), CTRL);
    s.text("plan");
    picture(&mut s, l, "below-offer");
    if scale == 2. {
        large(l)
    }
    if scale != 1. {
        return;
    }
    s.key(Key::Enter, NONE);
    let ticket = s.f.pane().below_ticket().unwrap();
    s.f.now += 1.;
    picture(&mut s, l, "below-looking");
    s.found_with(ticket, &[], reached, true);
    picture(&mut s, l, "below-none");
    // Where there is no room for a word, and in two panes.
    let (mut s, ticket) = begins(1., (560., 380.), "report");
    s.found(ticket, &far(), false);
    picture(&mut s, l, "below-small");
    s.key(Key::Escape, NONE);
    picture(&mut s, l, "below-small-here");
    let (mut s, ticket) = begins(1., (1180., 480.), "report");
    s.found(ticket, &far(), true);
    s.key(Key::Letter('\\'), CTRL);
    s.answer(&project());
    picture(&mut s, l, "below-panes")
}
