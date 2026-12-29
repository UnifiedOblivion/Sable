//! Keys, buttons and the wheel as Windows counts them, and as the files
//! crate does.
use files::{Button, Key, Mods};
use windows::{
    core::PCWSTR,
    Win32::{
        Globalization::{GetLocaleInfoEx, LOCALE_IDATE, LOCALE_ITIME},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

/// The keys held down with the message that is being taken up.
pub fn mods() -> Mods {
    let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
    Mods {
        ctrl: down(VK_CONTROL),
        shift: down(VK_SHIFT),
        alt: down(VK_MENU),
    }
}
/// Windows collects Alt+numpad digits into a character. Do not also
/// treat those digits as the top-row shortcuts for saved filters.
pub fn shortcut(k: VIRTUAL_KEY, m: Mods) -> Option<Key> {
    if m.alt && !m.ctrl && (VK_NUMPAD0.0..=VK_NUMPAD9.0).contains(&k.0) {
        return None;
    }
    key(k)
}
/// What a key is. Letters and signs go by the layout the person types in.
pub fn key(k: VIRTUAL_KEY) -> Option<Key> {
    Some(match k {
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_HOME => Key::Home,
        VK_END => Key::End,
        VK_PRIOR => Key::PageUp,
        VK_NEXT => Key::PageDown,
        VK_RETURN => Key::Enter,
        VK_ESCAPE => Key::Escape,
        VK_TAB => Key::Tab,
        VK_SPACE => Key::Space,
        VK_BACK => Key::Backspace,
        VK_DELETE => Key::Delete,
        VK_ADD => Key::Plus,
        VK_APPS => Key::Menu,
        VK_SUBTRACT | VK_OEM_MINUS => Key::Letter('-'),
        VK_OEM_PLUS => Key::Letter('='),
        VIRTUAL_KEY(n) if (VK_F1.0..=VK_F24.0).contains(&n) => Key::F((n - VK_F1.0) as u8 + 1),
        VIRTUAL_KEY(n @ (0x30..=0x39 | 0x41..=0x5a)) => Key::Letter(n as u8 as char),
        VIRTUAL_KEY(n) => {
            // The high bit marks an accent that waits for its letter.
            let sign = unsafe { MapVirtualKeyW(n as u32, MAPVK_VK_TO_CHAR) } & 0x7fff_ffff;
            let sign = char::from_u32(sign).filter(|c| !c.is_control())?;
            Key::Letter(sign.to_ascii_uppercase())
        }
    })
}
pub fn button(b: super::frame::Button) -> Button {
    use super::frame::Button as B;
    match b {
        B::Left => Button::Left,
        B::Right => Button::Right,
        B::Middle => Button::Middle,
        B::Back => Button::Back,
        B::Forward => Button::Forward,
    }
}
/// How many rows one notch of the wheel is. `page` is what fits, for those
/// who have set it to a page at a time.
pub fn lines(page: f32) -> f32 {
    let mut n = 3u32;
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES,
            0,
            Some((&raw mut n).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    if n == u32::MAX {
        page
    } else {
        (n as f32).clamp(1., page.max(1.))
    }
}

/// Whether the user writes the day before the month, and hours up to 24.
pub fn order_of_dates() -> (bool, bool) {
    let ask = |which: u32| {
        let mut text = [0u16; 8];
        let n = unsafe { GetLocaleInfoEx(PCWSTR::null(), which, Some(&mut text)) };
        String::from_utf16_lossy(&text[..(n.max(1) - 1) as usize])
    };
    // 0 is month, day, year. The others begin with the day or end with it.
    (ask(LOCALE_IDATE) == "1", ask(LOCALE_ITIME) == "1")
}

#[test]
fn alt_codes_do_not_load_filters() {
    let alt = Mods {
        alt: true,
        ctrl: false,
        shift: false,
    };
    assert_eq!(shortcut(VK_NUMPAD1, alt), None);
    assert_eq!(shortcut(VIRTUAL_KEY(0x31), alt), Some(Key::Letter('1')));
    let ctrl = Mods {
        alt: false,
        ctrl: true,
        shift: false,
    };
    assert_eq!(shortcut(VK_NUMPAD1, ctrl), key(VK_NUMPAD1));
}

#[test]
fn every_key_with_a_meaning_is_known() {
    for (vk, is) in [
        (VK_RETURN, Key::Enter),
        (VK_F5, Key::F(5)),
        (VK_F11, Key::F(11)),
        (VIRTUAL_KEY(b'L' as u16), Key::Letter('L')),
        (VIRTUAL_KEY(b'9' as u16), Key::Letter('9')),
        (VK_ADD, Key::Plus),
        (VK_OEM_PLUS, Key::Letter('=')),
    ] {
        assert_eq!(key(vk), Some(is))
    }
    assert_eq!(key(VK_CONTROL), None);
    assert_eq!(key(VK_LWIN), None)
}
