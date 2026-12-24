//! Screen capture for the shell: a freeze-frame of every monitor at once,
//! the overlay that selects from it, text recognition, and pinned captures.
//!
//! Nothing here is resident. The GPU device and the recognition engine are
//! made for one capture and released when it ends, or when the picture it
//! took has landed; a pin keeps only its pixels. No timer runs at rest (a
//! pin borrows one while it eases and gives it back) and there is no
//! standing thread. The overlay and the pins are ordinary windows on the
//! thread that opens them, so that thread's message loop drives them, and
//! what they decide comes back as `Event`s.

mod circle;
pub mod flight;
pub mod frame;
pub mod gfx;
pub mod ocr;
pub mod overlay;
pub mod pin;
pub mod record;
#[cfg(test)]
mod review;
pub mod rim;
pub mod wgc;

pub use frame::{Frame, Monitor, Rect, Win};
pub use gfx::{wear, Dress};
pub use overlay::{Act, Intent};
pub use platform_win::icons::Image;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW;

/// What took a frame: the capture API, or the BitBlt fallback.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Via {
    Capture,
    BitBlt,
}

/// What the overlay and the pins hand back to the shell.
pub enum Event {
    /// A region was chosen with an action for it. `rect` is where it was on
    /// screen.
    Shot { image: Image, rect: Rect, act: Act },
    /// The overlay closed with nothing taken.
    Cancelled,
    /// A pin was right-clicked at this screen point: it wants its menu.
    PinMenu { pin: isize, x: i32, y: i32 },
    /// A pin closed itself.
    PinClosed { pin: isize },
}

thread_local! {
    static EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    static NOTIFY: Cell<u32> = const { Cell::new(0) };
}

static CALM: AtomicBool = AtomicBool::new(false);

/// The shell's Reduced motion setting. With it on nothing here eases: the
/// highlight, the action bar and a pin all take their places at once.
pub fn set_reduced(on: bool) {
    CALM.store(on, Ordering::Relaxed)
}
pub(crate) fn reduced() -> bool {
    CALM.load(Ordering::Relaxed)
}

/// Names the thread message posted to this thread whenever an event is
/// waiting. Without it events simply queue until taken.
pub fn listen(message: u32) {
    NOTIFY.with(|n| n.set(message))
}
/// The next event, oldest first.
pub fn take() -> Option<Event> {
    EVENTS.with(|e| e.borrow_mut().pop_front())
}
fn emit(e: Event) {
    EVENTS.with(|q| q.borrow_mut().push_back(e));
    let message = NOTIFY.with(|n| n.get());
    if message != 0 {
        unsafe {
            let _ = PostThreadMessageW(GetCurrentThreadId(), message, WPARAM(0), LPARAM(0));
        }
    }
}

/// Takes a rectangle of the desktop at once, with no overlay: the capture
/// API when it is there, BitBlt when it is not. The device is released
/// before this returns.
pub fn shot(r: Rect) -> Option<(Image, Via)> {
    let mons: Vec<Monitor> = frame::monitors()
        .into_iter()
        .filter(|m| m.rect.intersect(&r).is_some())
        .collect();
    let r = r.intersect(&frame::bounds(&mons))?;
    if let Ok(gpu) = wgc::Gpu::new(None) {
        let image = gpu.grab(&mons).and_then(|g| gpu.read(&g, r));
        gpu.release();
        if let Ok(image) = image {
            return Some((image, Via::Capture));
        }
    }
    frame::bitblt(r)
        .and_then(|f| f.crop(r))
        .map(|i| (i, Via::BitBlt))
}

/// Tests that make windows, device contexts or devices take this, so one
/// that counts the process's GDI and USER objects counts only its own.
#[cfg(test)]
pub(crate) static GUI: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    /// Events queue in order and wait until they are taken.
    #[test]
    fn events_queue_in_order() {
        assert!(take().is_none());
        emit(Event::PinClosed { pin: 1 });
        emit(Event::Cancelled);
        emit(Event::PinMenu {
            pin: 2,
            x: 30,
            y: 40,
        });
        assert!(matches!(take(), Some(Event::PinClosed { pin: 1 })));
        assert!(matches!(take(), Some(Event::Cancelled)));
        assert!(matches!(
            take(),
            Some(Event::PinMenu {
                pin: 2,
                x: 30,
                y: 40
            })
        ));
        assert!(take().is_none());
    }

    /// An instant shot answers in desktop pixels, clipped to the desktop,
    /// and leaves no device behind.
    #[test]
    fn instant_shot_is_clipped_to_the_desktop() {
        let _gui = GUI.lock().unwrap_or_else(|e| e.into_inner());
        let all = frame::bounds(&frame::monitors());
        let r = Rect {
            l: all.r - 24,
            t: all.b - 16,
            r: all.r + 500,
            b: all.b + 500,
        };
        let (img, _) = shot(r).expect("the screen can be read");
        assert_eq!((img.width, img.height), (24, 16));
        assert!(img.pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        assert!(shot(Rect {
            l: all.r + 10,
            t: 0,
            r: all.r + 20,
            b: 10
        })
        .is_none());
    }
}
