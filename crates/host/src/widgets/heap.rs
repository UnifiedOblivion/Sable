//! Drawing a widget again takes nothing from the heap, at rest or in motion.
use super::tests::{all, dress, Set, STYLES};
use super::*;
use std::{
    alloc::{GlobalAlloc, Layout, System as Heap},
    cell::Cell,
};

thread_local! {
    static CALLS: Cell<usize> = const { Cell::new(0) };
}
struct Counter;
// SAFETY: all calls are forwarded unchanged to the system allocator.
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        CALLS.set(CALLS.get() + 1);
        unsafe { Heap.alloc(layout) }
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        unsafe { Heap.dealloc(p, layout) }
    }
}
#[global_allocator]
static HEAP: Counter = Counter;

/// Draw every widget with `move_on` before each frame, and name the ones
/// that take memory once they are warm.
fn taken(material: Material, mut move_on: impl FnMut(&mut Widget, Palette)) -> Vec<String> {
    let mut out = vec![];
    let mut first = 0;
    for style in STYLES {
        // A renderer keeps what it has laid out, and gives up the oldest.
        let (r, bounds) = headless(LONG as i32 + 28, LONG as i32 + 28).unwrap();
        let set = Set::new(style);
        let (skin, hue) = dress(&set.prefs, material);
        let mut cache = None;
        for (kind, size, face) in all() {
            let mut w = Widget::new(kind, size, Some(face), &set.sources());
            let mut frame = |w: &mut Widget| {
                move_on(w, skin);
                r.frame(&mut cache, bounds, 1., |c| {
                    c.local(14., 14., 1., || {
                        crate::cards::sheet(c, w.at.w, w.at.h, w.at.r, skin, 9.);
                        w.draw(c, skin, hue)
                    })
                })
                .unwrap()
            };
            CALLS.set(0);
            for _ in 0..3 {
                frame(&mut w)
            }
            first += CALLS.replace(0);
            for _ in 0..4 {
                frame(&mut w)
            }
            let calls = CALLS.get();
            if calls > 0 {
                out.push(format!("{style:?} {kind:?} {size:?} {face}: {calls}"))
            }
        }
    }
    // The first frames lay out the words, so the count is alive.
    assert!(first > 100, "{first}");
    out
}
fn check(taken: Vec<String>) {
    assert!(taken.is_empty(), "{}:\n{}", taken.len(), taken.join("\n"))
}
#[test]
fn a_widget_at_rest_is_drawn_without_the_heap() {
    check(taken(Material::PureObsidian, |_, _| {}));
}
#[test]
fn a_widget_under_the_pointer_moves_without_the_heap() {
    check(taken(Material::LiquidGlass, |w, p| {
        w.point(Some((82., 82.)));
        w.update(1. / 60., Motion::Full, p);
        w.light(1. / 60.)
    }));
}
