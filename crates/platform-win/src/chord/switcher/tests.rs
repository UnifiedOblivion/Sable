use super::*;
use crate::chord::{
    physical_key, ChordEvent, HotkeyAction, Shortcut, KBDLLHOOKSTRUCT, LLKHF_INJECTED, VK_DUMMY,
    WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};
use SwitchEvent::*;

const ALT: u32 = 0xA4;
const ALT_GR: u32 = 0xA5;
const SHIFT: u32 = 0xA0;
const CTRL: u32 = 0xA2;
const WIN: u32 = 0x5B;
const NAVIGATION: [(u32, SwitchEvent); 8] = [
    (LEFT, Left),
    (UP, Up),
    (RIGHT, Right),
    (DOWN, Down),
    (HOME, Home),
    (END, End),
    (PAGE_UP, PageUp),
    (PAGE_DOWN, PageDown),
];

fn enabled() -> ChordEngine {
    let mut eng = ChordEngine::new();
    eng.switcher.set_enabled(true, |_| unreachable!());
    eng
}

// Simulate the physical modifiers held immediately before this event. No
// keyboard queries, hook installation, injection or real thread messages.
#[track_caller]
fn step(eng: &mut ChordEngine, vk: u32, down: bool, expected: Option<SwitchEvent>) -> KeyOutcome {
    let held = eng.held_mods();
    let mut seen = None;
    let out = eng.dispatch_key(
        vk,
        down,
        |k| mod_bit_of(u32::from(k)) & held != 0,
        |(w, l)| {
            if let Some(event) = SwitchEvent::decode(w, l) {
                assert!(seen.replace(event).is_none());
            } else {
                assert!(ChordEvent::decode(w, l).is_some());
            }
            true
        },
    );
    assert_eq!(seen, expected);
    out
}

fn switching() -> ChordEngine {
    let mut eng = enabled();
    step(&mut eng, ALT, true, None);
    assert!(step(&mut eng, TAB, true, Some(Next)).swallow);
    assert!(step(&mut eng, TAB, false, None).swallow);
    eng
}

fn finding() -> ChordEngine {
    let mut eng = switching();
    let space = step(&mut eng, SPACE, true, Some(Find));
    assert!(space.swallow && !space.inject_mask);
    assert!(step(&mut eng, SPACE, true, None).swallow);
    assert!(step(&mut eng, SPACE, false, None).swallow);
    eng
}

#[test]
fn marker_is_disjoint_from_shortcuts_and_recording() {
    for event in [Next, Previous, Accept, Cancel, Find, Backspace]
        .into_iter()
        .chain([Character('A'), Character('0'), Character(' ')])
        .chain(NAVIGATION.map(|(_, event)| event))
    {
        let (w, l) = event.encode();
        assert_eq!(SwitchEvent::decode(w, l), Some(event));
        assert_eq!(ChordEvent::decode(w, l), None);
    }
    for kind in 0..=6 {
        assert_eq!(SwitchEvent::decode(kind << 8, 0), None);
    }
    assert_eq!(SwitchEvent::decode(SwitchEvent::KIND, usize::MAX), None);
    assert_eq!(SwitchEvent::decode(SwitchEvent::KIND | 1, 0), None);
    for code in [0x1F, 0x21, 0x2F, 0x3A, 0x40, 0x5B, 0x141] {
        assert_eq!(SwitchEvent::decode(SwitchEvent::KIND, code), None);
    }
}

#[test]
fn injected_and_mask_keys_never_reach_either_engine() {
    let mut info = KBDLLHOOKSTRUCT {
        vkCode: TAB,
        ..Default::default()
    };
    for msg in [WM_KEYDOWN, WM_SYSKEYDOWN, WM_KEYUP, WM_SYSKEYUP] {
        assert_eq!(
            physical_key(&info, msg),
            Some(matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN))
        );
        info.flags = LLKHF_INJECTED;
        assert_eq!(physical_key(&info, msg), None);
        info.flags = Default::default();
    }
    info.vkCode = VK_DUMMY.into();
    assert_eq!(physical_key(&info, WM_SYSKEYDOWN), None);
}

#[test]
fn off_by_default_and_other_shortcuts_stay_native() {
    let mut eng = ChordEngine::new();
    assert_eq!(step(&mut eng, ALT, true, None), KeyOutcome::pass());
    for vk in [TAB, SPACE, 0x41, 0x30, BACKSPACE] {
        assert_eq!(step(&mut eng, vk, true, None), KeyOutcome::pass());
        assert_eq!(step(&mut eng, vk, false, None), KeyOutcome::pass());
    }
    assert_eq!(step(&mut eng, ALT, false, None), KeyOutcome::pass());
    for modifiers in [
        &[CTRL, ALT][..],
        &[ALT, WIN],
        &[ALT_GR],
        &[ALT, ALT_GR],
        &[],
    ] {
        let mut eng = enabled();
        for &vk in modifiers {
            step(&mut eng, vk, true, None);
        }
        assert_eq!(step(&mut eng, TAB, true, None), KeyOutcome::pass());
        assert_eq!(step(&mut eng, TAB, false, None), KeyOutcome::pass());
    }
    let mut eng = enabled();
    step(&mut eng, ALT, true, None);
    for vk in [ESC, ENTER, SPACE, 0x41, 0x30, BACKSPACE, 0xC0]
        .into_iter()
        .chain(NAVIGATION.map(|(vk, _)| vk))
    {
        assert_eq!(step(&mut eng, vk, true, None), KeyOutcome::pass());
        assert_eq!(step(&mut eng, vk, false, None), KeyOutcome::pass());
    }
    for extra in [0x11, 0x5B, 0x5C, ALT_GR, TAB] {
        let out = eng.dispatch_key(
            TAB,
            true,
            |k| [ALT, extra].contains(&k.into()),
            |_| unreachable!(),
        );
        assert_eq!(out, KeyOutcome::pass());
        assert!(!step(&mut eng, TAB, false, None).swallow);
    }
}

#[test]
fn find_only_takes_letters_digits_space_and_backspace_after_its_opening_space() {
    let mut eng = finding();
    for vk in (0x41..=0x5A).chain(0x30..=0x39).chain([SPACE, BACKSPACE]) {
        let event = if vk == BACKSPACE {
            Backspace
        } else {
            Character(vk as u8 as char)
        };
        let out = step(&mut eng, vk, true, Some(event));
        assert!(out.swallow && !out.inject_mask);
        assert!(step(&mut eng, vk, false, None).swallow);
    }
    for vk in [0x30, 0x60] {
        assert!(step(&mut eng, vk, true, Some(Character('0'))).swallow);
    }
    for vk in [0x60, 0x30] {
        assert!(step(&mut eng, vk, false, None).swallow);
    }
    assert!(step(&mut eng, TAB, true, Some(Next)).swallow);
    assert!(step(&mut eng, TAB, false, None).swallow);
    step(&mut eng, SHIFT, true, None);
    assert!(step(&mut eng, TAB, true, Some(Previous)).swallow);
    assert!(step(&mut eng, TAB, false, None).swallow);
    step(&mut eng, SHIFT, false, None);
    assert!(!step(&mut eng, ALT, false, Some(Accept)).swallow);
    assert!(!eng.has_active_or_swallowed());
}

#[test]
fn finishing_find_never_replays_a_held_letter_into_the_next_gesture() {
    for (key, event) in [(ESC, Cancel), (ENTER, Accept), (ALT, Accept)] {
        let mut eng = finding();
        assert!(step(&mut eng, 0x41, true, Some(Character('A'))).swallow);
        assert_eq!(
            step(&mut eng, key, key != ALT, Some(event)).swallow,
            key != ALT
        );
        if key != ALT {
            assert!(step(&mut eng, key, false, None).swallow);
            assert!(!step(&mut eng, ALT, false, None).swallow);
        }
        step(&mut eng, ALT, true, None);
        step(&mut eng, TAB, true, Some(Next));
        step(&mut eng, TAB, false, None);
        assert!(step(&mut eng, 0x41, true, None).swallow);
        assert!(step(&mut eng, 0x41, false, None).swallow);
        assert!(!step(&mut eng, 0x41, true, Some(Cancel)).swallow);
        assert!(!step(&mut eng, 0x41, false, None).swallow);
        assert!(!step(&mut eng, ALT, false, None).swallow);
        assert!(!eng.has_active_or_swallowed());
    }
}

#[test]
fn disable_host_cancel_and_shortcut_capture_end_find_and_pair_outstanding_keys() {
    for stop in 0..3 {
        let mut eng = finding();
        assert!(step(&mut eng, 0x5A, true, Some(Character('Z'))).swallow);
        assert!(step(&mut eng, BACKSPACE, true, Some(Backspace)).swallow);
        match stop {
            0 => eng.switcher.set_enabled(false, |(w, l)| {
                assert_eq!(SwitchEvent::decode(w, l), Some(Cancel));
                true
            }),
            1 => eng.switcher.cancel(),
            _ => eng.begin_capture(),
        }
        for vk in [0x5A, BACKSPACE] {
            assert!(step(&mut eng, vk, true, None).swallow);
            assert!(step(&mut eng, vk, false, None).swallow);
        }
        step(&mut eng, ALT, false, None);
        assert!(!eng.switcher.pending());
        assert_eq!(eng.is_capturing(), stop == 2);
    }
}

#[test]
fn foreign_shortcuts_and_existing_presses_cancel_find_without_posting_text() {
    for vk in [CTRL, ALT_GR, WIN, 0xBA] {
        let mut eng = finding();
        assert!(!step(&mut eng, vk, true, Some(Cancel)).swallow);
        assert!(!step(&mut eng, 0x41, true, None).swallow);
        assert!(!step(&mut eng, 0x41, false, None).swallow);
    }
    for extra in [0x11, ALT_GR, WIN, 0x41] {
        let mut eng = finding();
        let mut posted = Vec::new();
        let out = eng.dispatch_key(
            0x41,
            true,
            |k| [ALT, extra].contains(&k.into()),
            |packet| {
                posted.push(packet);
                true
            },
        );
        assert!(!out.swallow);
        assert_eq!(posted, [Cancel.encode()]);
        assert!(!step(&mut eng, 0x41, false, None).swallow);
    }
}

#[test]
fn a_failed_find_post_releases_the_gesture_and_leaves_the_new_key_to_windows() {
    for (vk, event) in [(SPACE, Find), (0x41, Character('A'))] {
        let mut eng = if vk == SPACE { switching() } else { finding() };
        let mut attempts = Vec::new();
        let out = eng.dispatch_key(
            vk,
            true,
            |k| u32::from(k) == ALT,
            |packet| {
                attempts.push(packet);
                false
            },
        );
        assert_eq!(attempts, [event.encode(), Cancel.encode()]);
        assert_eq!(out, KeyOutcome::pass());
        assert!(!step(&mut eng, vk, false, None).swallow);
        assert!(!step(&mut eng, 0x42, true, None).swallow);
        assert!(!step(&mut eng, 0x42, false, None).swallow);
        assert!(!step(&mut eng, ALT, false, None).swallow);
        assert!(!eng.has_active_or_swallowed());
    }
}

#[test]
fn repeat_and_shift_changes_advance_until_alt_up_even_with_tab_still_held() {
    let mut eng = enabled();
    step(&mut eng, ALT, true, None);
    let first = step(&mut eng, TAB, true, Some(Next));
    assert!(first.swallow && first.inject_mask);
    let repeat = step(&mut eng, TAB, true, Some(Next));
    assert!(repeat.swallow && !repeat.inject_mask);
    assert!(!step(&mut eng, SHIFT, true, None).swallow);
    assert!(step(&mut eng, TAB, true, Some(Previous)).swallow);
    assert!(step(&mut eng, TAB, false, None).swallow);
    assert!(!step(&mut eng, SHIFT, false, None).swallow);
    assert!(step(&mut eng, TAB, true, Some(Next)).swallow);
    assert!(!step(&mut eng, ALT, false, Some(Accept)).swallow);
    assert!(eng.has_active_or_swallowed());
    assert!(step(&mut eng, TAB, true, None).swallow);
    assert!(step(&mut eng, TAB, false, None).swallow);
    assert!(!eng.has_active_or_swallowed());
    assert!(!step(&mut eng, TAB, true, None).swallow);
}

#[test]
fn navigation_and_explicit_finish_consume_their_releases_without_a_second_commit() {
    for (finish, event) in [(ENTER, Accept), (ESC, Cancel)] {
        let mut eng = enabled();
        step(&mut eng, ALT, true, None);
        step(&mut eng, TAB, true, Some(Next));
        for (vk, event) in NAVIGATION {
            assert!(step(&mut eng, vk, true, Some(event)).swallow);
        }
        assert!(step(&mut eng, finish, true, Some(event)).swallow);
        assert!(step(&mut eng, finish, true, None).swallow);
        assert!(!step(&mut eng, ALT, false, None).swallow);
        for vk in [TAB, finish]
            .into_iter()
            .chain(NAVIGATION.map(|(vk, _)| vk))
        {
            assert!(step(&mut eng, vk, false, None).swallow);
        }
        assert!(!eng.has_active_or_swallowed());
    }
}

#[test]
fn page_repeats_stop_on_alt_release_and_the_next_press_stays_native() {
    let mut eng = enabled();
    step(&mut eng, ALT, true, None);
    step(&mut eng, TAB, true, Some(Next));
    step(&mut eng, TAB, false, None);
    for _ in 0..2 {
        let out = step(&mut eng, PAGE_DOWN, true, Some(PageDown));
        assert!(out.swallow && !out.inject_mask);
    }
    assert!(!step(&mut eng, ALT, false, Some(Accept)).swallow);
    assert!(step(&mut eng, PAGE_DOWN, true, None).swallow);
    assert!(step(&mut eng, PAGE_DOWN, false, None).swallow);
    assert!(!eng.has_active_or_swallowed());
    assert_eq!(step(&mut eng, PAGE_DOWN, true, None), KeyOutcome::pass());
    assert_eq!(step(&mut eng, PAGE_DOWN, false, None), KeyOutcome::pass());
}

#[test]
fn mouse_dismissal_and_disabling_drain_repeats_and_key_ups() {
    for disable in [false, true] {
        let mut eng = enabled();
        step(&mut eng, ALT, true, None);
        step(&mut eng, TAB, true, Some(Next));
        if disable {
            let mut posted = None;
            eng.switcher.set_enabled(false, |(w, l)| {
                posted = SwitchEvent::decode(w, l);
                true
            });
            assert_eq!(posted, Some(Cancel));
        } else {
            eng.switcher.cancel();
        }
        assert!(step(&mut eng, TAB, true, None).swallow);
        assert!(step(&mut eng, TAB, false, None).swallow);
        assert!(!step(&mut eng, ALT, false, None).swallow);
        assert!(!eng.has_active_or_swallowed());
        step(&mut eng, ALT, true, None);
        let out = step(&mut eng, TAB, true, (!disable).then_some(Next));
        assert_eq!(out.swallow, !disable);
    }
}

#[test]
fn foreign_shortcuts_and_missing_alt_cancel_without_taking_the_new_key() {
    for vk in [CTRL, WIN, ALT_GR, BACKSPACE, 0x30, 0x41, 0x73] {
        let mut eng = enabled();
        step(&mut eng, ALT, true, None);
        step(&mut eng, TAB, true, Some(Next));
        assert!(!step(&mut eng, vk, true, Some(Cancel)).swallow);
        assert!(step(&mut eng, TAB, false, None).swallow);
        assert!(!step(&mut eng, ALT, false, None).swallow);
    }
    let mut eng = enabled();
    step(&mut eng, ALT, true, None);
    step(&mut eng, TAB, true, Some(Next));
    step(&mut eng, TAB, false, None);
    let mut seen = None;
    let out = eng.dispatch_key(
        LEFT,
        true,
        |_| false,
        |(w, l)| {
            seen = SwitchEvent::decode(w, l);
            true
        },
    );
    assert_eq!(seen, Some(Cancel));
    assert!(!out.swallow);
    step(&mut eng, LEFT, false, None);
    assert_eq!(eng.held_mods(), 0);
    assert!(!eng.has_active_or_swallowed());
}

#[test]
fn failed_posts_leave_the_press_and_release_to_windows() {
    for active in [false, true] {
        let mut eng = enabled();
        step(&mut eng, ALT, true, None);
        if active {
            step(&mut eng, TAB, true, Some(Next));
        }
        let mut attempted = false;
        let out = eng.dispatch_key(
            TAB,
            true,
            |k| k as u32 == ALT,
            |(w, l)| {
                attempted |= SwitchEvent::decode(w, l) == Some(Next);
                false
            },
        );
        assert!(attempted);
        assert_eq!(out, KeyOutcome::pass());
        assert!(!step(&mut eng, TAB, false, None).swallow);
        assert!(!step(&mut eng, ALT, false, None).swallow);
        assert!(!eng.has_active_or_swallowed());
    }
}

#[test]
fn a_failed_commit_resets_the_session_and_still_passes_alt_up() {
    let mut eng = enabled();
    step(&mut eng, ALT, true, None);
    step(&mut eng, TAB, true, Some(Next));
    let mut attempts = Vec::new();
    let release = eng.dispatch_key(
        ALT,
        false,
        |_| unreachable!(),
        |(w, l)| {
            attempts.push(SwitchEvent::decode(w, l).unwrap());
            false
        },
    );
    assert!(!release.swallow);
    assert_eq!(attempts, [Accept, Cancel]);
    assert!(step(&mut eng, TAB, false, None).swallow);
    assert!(!eng.has_active_or_swallowed());
}

#[test]
fn ordinary_modifier_chords_keep_their_events_and_release_mask() {
    let mut eng = enabled();
    let action = HotkeyAction::Dictate;
    eng.set_bindings(&[(action, Shortcut::parse("Ctrl+Win").unwrap())]);
    step(&mut eng, CTRL, true, None);
    assert_eq!(
        step(&mut eng, WIN, true, None).events[0],
        Some(ChordEvent::Down(action))
    );
    assert_eq!(
        step(&mut eng, CTRL, false, None).events[0],
        Some(ChordEvent::Up(action))
    );
    let end = step(&mut eng, WIN, false, None);
    assert!(end.inject_mask && !end.swallow);
    assert!(!eng.has_active_or_swallowed());
}

#[test]
fn settings_records_alt_tab_and_an_alt_shift_binding_aborts_before_switching() {
    let mut eng = enabled();
    eng.begin_capture();
    step(&mut eng, ALT, true, None);
    assert!(step(&mut eng, TAB, true, None).swallow);
    assert!(step(&mut eng, TAB, false, None).swallow);
    let done = step(&mut eng, ALT, false, None);
    assert_eq!(
        done.events[0],
        Some(ChordEvent::CaptureDone(Shortcut::parse("Alt+Tab").unwrap()))
    );

    let action = HotkeyAction::Ask;
    eng.set_bindings(&[(action, Shortcut::parse("Alt+Shift").unwrap())]);
    step(&mut eng, SHIFT, true, None);
    assert_eq!(
        step(&mut eng, ALT, true, None).events[0],
        Some(ChordEvent::Down(action))
    );
    let mut posted = Vec::new();
    let out = eng.dispatch_key(
        TAB,
        true,
        |k| matches!(k as u32, ALT | SHIFT),
        |packet| {
            posted.push(packet);
            true
        },
    );
    assert!(out.swallow && out.inject_mask);
    assert_eq!(out.events, [None, None]);
    assert_eq!(
        posted,
        [ChordEvent::Abort(action).encode(), Previous.encode()]
    );
    eng.begin_capture();
    assert!(step(&mut eng, TAB, true, None).swallow);
    assert!(step(&mut eng, TAB, false, None).swallow);
    step(&mut eng, ALT, false, None);
    step(&mut eng, SHIFT, false, None);
    assert!(eng.is_capturing());
    assert_eq!(eng.held_mods(), 0);
}
