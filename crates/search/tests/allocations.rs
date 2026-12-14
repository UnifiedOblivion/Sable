use search::{CatalogSnapshot, Kind, Search};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};
thread_local! {static CALLS:Cell<usize>=const{Cell::new(0)};}
struct Counter;
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        CALLS.set(CALLS.get() + 1);
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        System.dealloc(p, l)
    }
}
#[global_allocator]
static HEAP: Counter = Counter;

#[test]
fn tier_zero_reuses_storage() {
    let mut s = Search::new(CatalogSnapshot::synthetic());
    s.query("terminal");
    s.remember("terminal", 12);
    CALLS.set(0);
    for q in [
        "t",
        "te",
        "ter",
        "terminal",
        "wi-fi",
        "蓝牙",
        "café",
        "vs",
        "dsply",
        "teamz",
        "18% of 249",
        "12 km to mi",
        "#8B5CF6",
    ] {
        s.personalized(q, 12);
        std::hint::black_box(search::evaluate(q));
    }
    assert_eq!(CALLS.get(), 0)
}

/// A full shelf of artifacts, 256 rows after the whole catalog, is ranked
/// with the same storage: finding one allocates nothing.
#[test]
fn artifact_rows_reuse_storage() {
    let mut s = Search::new(CatalogSnapshot::synthetic());
    let titles: Vec<String> = (0..256)
        .map(|i| match i % 4 {
            0 => format!("Screenshot 2026-12-14 10.{i:03}"),
            1 => format!("Invoice {i} is due on Friday"),
            2 => format!("Standup transcript {i}"),
            _ => format!("Note about capture {i}"),
        })
        .collect();
    s.set_artifacts(titles.iter().enumerate().map(|(i, t)| {
        let kind = [Kind::Capture, Kind::Capture, Kind::Transcript, Kind::Note][i % 4];
        (kind, t.as_str(), 1_700_000_000_000 + i as u64)
    }));
    assert_eq!(s.catalog.load().rows.len(), 10256);
    s.query("terminal");
    s.remember("terminal", 12);
    CALLS.set(0);
    let mut found = 0;
    for q in [
        "s",
        "scr",
        "screenshot 2026",
        "invoice 13",
        "standup",
        "transcript 254",
        "note about",
        "noet about capture 7",
        "terminal",
        "wi-fi",
        "café",
    ] {
        s.personalized(q, 12);
        found += s
            .hits
            .iter()
            .filter(|h| s.entry(h.id).is_some_and(|e| e.kind.artifact()))
            .count();
    }
    assert_eq!(CALLS.get(), 0);
    assert!(found >= 20, "{found}")
}
