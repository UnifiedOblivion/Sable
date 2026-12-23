//! The keys a row or a foot names, drawn as caps. A cap goes down while its
//! key is held. There is one keyboard, so there is one record of it, and
//! every cap on every surface reads that.
use render::*;
use std::cell::Cell;

/// Seconds a cap stays down after the shortest tap, so it can be seen.
const SEEN: f32 = 0.07;
#[derive(Clone, Copy)]
struct Held {
    key: u16,
    down: bool,
    since: f32,
    depth: Spring,
}
/// More fingers than this on named keys is no shortcut.
const MOST: usize = 4;
const NONE: Held = Held {
    key: 0,
    down: false,
    since: 0.,
    depth: Spring { x: 0., v: 0. },
};
thread_local! {
    static KEYS: Cell<[Held; MOST]> = const { Cell::new([NONE; MOST]) };
}
/// A key went down or came up. True when a cap has to move for it. A letter
/// counts only with Ctrl held: typing is not pressing a shortcut.
pub fn note(key: u16, down: bool) -> bool {
    let mut keys = KEYS.get();
    let known = keys.iter_mut().find(|k| k.key == key);
    let moved = match known {
        Some(k) if k.down == down => false,
        Some(k) => {
            k.down = down;
            if down {
                k.since = 0.
            }
            true
        }
        None if down => {
            let ctrl = keys.iter().any(|k| k.key == code("Ctrl") && k.down);
            let named = ["Tab", "Enter", "Shift", "Ctrl", "Alt"]
                .iter()
                .any(|name| code(name) == key);
            let letter = ctrl && matches!(key, 0x30..=0x39 | 0x41..=0x5a);
            let free = keys.iter_mut().find(|k| k.key == 0);
            match free.filter(|_| named || letter) {
                Some(k) => {
                    *k = Held {
                        key,
                        down: true,
                        ..NONE
                    };
                    true
                }
                None => false,
            }
        }
        None => false,
    };
    KEYS.set(keys);
    moved
}
/// Let every cap up at once: the surface that hears the keys has gone.
pub fn release() {
    KEYS.set([NONE; MOST])
}
/// Move the caps on by `dt` seconds. True while one still moves.
pub fn step(dt: f32, instant: bool) -> bool {
    let mut keys = KEYS.get();
    let mut moving = false;
    for k in keys.iter_mut().filter(|k| k.key != 0) {
        k.since += dt;
        let hold = k.down || (k.since < SEEN && !instant);
        moving |= k.depth.fade(hold, 0.05, 0.13, dt, instant) || hold != k.down;
        if !hold && k.depth.x == 0. {
            *k = NONE
        }
    }
    KEYS.set(keys);
    moving
}
/// The code of a key by the name on its cap.
fn code(name: &str) -> u16 {
    match name {
        "Tab" => 0x09,
        "Enter" => 0x0d,
        "Shift" => 0x10,
        "Ctrl" => 0x11,
        "Alt" => 0x12,
        _ => match name.as_bytes() {
            [k] if k.is_ascii_alphanumeric() => k.to_ascii_uppercase().into(),
            _ => 0,
        },
    }
}
fn depth(name: &str) -> f32 {
    let key = code(name);
    KEYS.get()
        .iter()
        .find(|k| k.key == key && key != 0)
        .map_or(0., |k| k.depth.x)
}
/// One key's cap, 20 tall, `down` from nought at rest to one when pressed.
fn cap(c: &Canvas, x: f32, y: f32, w: f32, down: f32) {
    let face = [(0., WHITE, 0.11), (1., WHITE, 0.05)];
    c.linear(x, y, w, 20., 5.5, false, &face);
    // It is lit while it is held.
    if down > 0. {
        c.fill(x, y, w, 20., 5.5, WHITE, 0.14 * down)
    }
    let edge = [(0., WHITE, 0.2), (1., WHITE, 0.08)];
    c.ring_linear(x, y, w, 20., 5.5, &edge, 1. + 0.9 * down, c.px);
    // The lower lip. Black keeps its colour on a pale sheet, where half
    // strength would underline the key instead of seating it. A key that is
    // down has none: it stands level with the sheet.
    let lip = if c.is_pale() { 0.16 } else { 0.5 };
    if down < 1. {
        c.fill(x + 5.5, y + 20., w - 11., c.px, 0., 0, lip * (1. - down))
    }
}
/// A shortcut as one cap for each key, ending at `right`. Keys are parted by
/// a space or a plus. Enter is its mark. Returns where the first cap starts.
pub fn keycaps(c: &Canvas, right: f32, y: f32, keys: &str) -> f32 {
    const INK: u32 = 0xdbdae6;
    let mut x = right;
    for name in keys.rsplit([' ', '+']).filter(|k| !k.is_empty()) {
        if x < right {
            x -= 3.
        }
        let down = depth(name);
        let (y, ink) = (y + down, mix(INK, WHITE, down));
        if name == "Enter" {
            x -= 22.;
            cap(c, x, y, 22., down);
            c.glyph(Glyph::Return, x + 4.5, y + 3.5, 13., ink)
        } else {
            let w = (c.measure(name, 11., 1) + 11.).round().max(20.);
            x -= w;
            cap(c, x, y, w, down);
            c.text_center(name, x, y + 9.5, w, 11., 1, ink)
        }
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_cap_goes_down_with_its_key_and_is_seen_after_a_tap() {
        release();
        // A letter alone is typing.
        assert!(!note(b'K'.into(), true));
        assert!(note(code("Ctrl"), true) && note(b'K'.into(), true));
        // Windows repeats a held key. That is no new press.
        assert!(!note(b'K'.into(), true));
        while step(1. / 60., false) {}
        assert_eq!((depth("Ctrl"), depth("K"), depth("C")), (1., 1., 0.));
        assert!(note(b'K'.into(), false) && note(code("Ctrl"), false));
        while step(1. / 60., false) {}
        assert_eq!((depth("Ctrl"), depth("K")), (0., 0.));
        // Down and up between two frames still shows.
        assert!(note(code("Enter"), true) && note(code("Enter"), false));
        assert!(step(1. / 60., false) && depth("Enter") > 0.);
        while step(1. / 60., false) {}
        assert_eq!(depth("Enter"), 0.);
        // Where nothing moves, a cap is up or down.
        assert!(note(code("Tab"), true) && !step(1. / 60., true));
        assert_eq!(depth("Tab"), 1.);
        release();
        assert_eq!(depth("Tab"), 0.);
    }
}
