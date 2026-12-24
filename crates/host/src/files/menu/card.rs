//! The window a menu stands in: a card with room for its shadow, over the
//! window it belongs to. What Windows says to it is written down as for every
//! window of Files, and taken up when nothing else is going on.
use super::super::{
    access,
    frame::{self, Button, Event},
};
use std::cell::Cell;
use windows::{
    core::{w, Result, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::ValidateRect,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::WM_MOUSELEAVE,
            Input::KeyboardAndMouse::{
                ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
                VIRTUAL_KEY, VK_MENU,
            },
            WindowsAndMessaging::*,
        },
    },
};

/// Setup knows a window of Sable by this beginning.
pub const CLASS: PCWSTR = w!("Sable.Files.Menu");

thread_local! {
    /// The card inside its window, in pixels. Around it there is only shadow.
    static CARD: Cell<RECT> = const { Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }) };
    /// The first half of a letter Windows sends in two.
    static HALF: Cell<Option<u16>> = const { Cell::new(None) };
    /// The window that was made active in place of this one.
    static NEXT: Cell<isize> = const { Cell::new(0) };
}
/// The window that has the keyboard after the menu. None of ours is nought.
pub fn next_active() -> HWND {
    HWND(NEXT.get() as _)
}
/// Say where the card is, for the pointer goes through everything beside it.
pub fn set_card(card: RECT) {
    CARD.set(card)
}
fn at(l: LPARAM) -> (i32, i32) {
    ((l.0 as i16) as i32, ((l.0 >> 16) as i16) as i32)
}
fn button(msg: u32) -> Button {
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK => Button::Left,
        WM_RBUTTONDOWN | WM_RBUTTONUP | WM_RBUTTONDBLCLK => Button::Right,
        _ => Button::Middle,
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let tell = |event| frame::tell(hwnd, event);
    match msg {
        WM_NCHITTEST => {
            let (x, y) = at(l);
            let mut window = RECT::default();
            let _ = GetWindowRect(hwnd, &mut window);
            let (x, y, card) = (x - window.left, y - window.top, CARD.get());
            let on = (card.left..card.right).contains(&x) && (card.top..card.bottom).contains(&y);
            let what = if on { HTCLIENT as i32 } else { HTTRANSPARENT };
            return LRESULT(what as isize);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let _ = ValidateRect(Some(hwnd), None);
            return tell(Event::Paint);
        }
        // It is as large as the window it belongs to says, on any display.
        WM_DPICHANGED => return LRESULT(0),
        WM_ACTIVATE => {
            NEXT.set(l.0);
            return tell(Event::Active(w.0 & 0xffff != 0));
        }
        WM_MOUSEMOVE => {
            let mut leave = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut leave);
            let (x, y) = at(l);
            return tell(Event::Move(x, y));
        }
        WM_MOUSELEAVE => return tell(Event::Leave),
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDBLCLK
        | WM_MBUTTONDBLCLK => {
            SetCapture(hwnd);
            let (x, y) = at(l);
            return tell(Event::Down(button(msg), x, y, 1));
        }
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
            let _ = ReleaseCapture();
            let (x, y) = at(l);
            return tell(Event::Up(button(msg), x, y));
        }
        WM_MOUSEWHEEL => {
            let turn = (w.0 >> 16) as i16 as f32 / WHEEL_DELTA as f32;
            return tell(Event::Wheel(0., -turn));
        }
        WM_KEYDOWN => return tell(Event::Key(VIRTUAL_KEY(w.0 as u16), l.0 & 1 << 30 != 0)),
        WM_SYSKEYDOWN if VIRTUAL_KEY(w.0 as u16) != VK_MENU => {
            let key = VIRTUAL_KEY(w.0 as u16);
            // Alt+F4 closes it, by way of Windows.
            if key.0 != 0x73 {
                return tell(Event::Key(key, l.0 & 1 << 30 != 0));
            }
        }
        // Alt was pressed alone, which closes every menu.
        WM_SYSCOMMAND if w.0 & 0xfff0 == SC_KEYMENU as usize => return tell(Event::Close),
        WM_SYSCHAR => return LRESULT(0),
        WM_CHAR => {
            let unit = w.0 as u16;
            let half = HALF.take();
            if (0xd800..0xdc00).contains(&unit) {
                HALF.set(Some(unit));
                return LRESULT(0);
            }
            for c in char::decode_utf16(half.into_iter().chain([unit])).flatten() {
                tell(Event::Char(c));
            }
            return LRESULT(0);
        }
        WM_CLOSE => return tell(Event::Close),
        access::ASK => return tell(Event::Asked),
        WM_GETOBJECT => {
            if let Some(answer) = access::object(hwnd, w, l) {
                return answer;
            }
        }
        WM_DESTROY => access::gone(hwnd),
        _ => {}
    }
    DefWindowProcW(hwnd, msg, w, l)
}
/// A window for menus of `owner`, not shown.
pub fn window(owner: HWND) -> Result<HWND> {
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    unsafe {
        let h = HINSTANCE(GetModuleHandleW(None)?.0);
        if !DONE.replace(true) {
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: CS_DBLCLKS,
                lpfnWndProc: Some(proc),
                hInstance: h,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: CLASS,
                ..Default::default()
            });
        }
        CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW,
            CLASS,
            w!("Menu"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            Some(owner),
            None,
            Some(h),
            None,
        )
    }
}
/// Give it to another window, over which it then stands.
pub fn give_to(hwnd: HWND, owner: HWND) {
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, owner.0 as isize);
    }
}
