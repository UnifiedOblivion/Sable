//! Input methods: letters that are put together out of several keys, as for
//! Japanese. In a field of ours they stand where they will be written.
//! Windows shows the list of choices beside them, and no line of its own.
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    UI::Input::Ime::*,
};

/// What the input method of a window has at this moment.
#[derive(Debug, Default, PartialEq)]
pub struct Made {
    /// It is done with these letters, and they are to be written.
    pub done: Vec<char>,
    /// It is still at these, and writes at a place in them, in bytes.
    pub text: String,
    pub caret: usize,
}
impl Made {
    /// From the two texts as Windows has them, and the place in the second in
    /// letters of 16 bits.
    fn of(done: &[u16], text: &[u16], caret: usize) -> Self {
        let before = String::from_utf16_lossy(&text[..caret.min(text.len())]);
        let text = String::from_utf16_lossy(text);
        let done = char::decode_utf16(done.iter().copied()).flatten();
        Self {
            done: done.collect(),
            caret: before.len().min(text.len()),
            text,
        }
    }
}
fn with<T>(hwnd: HWND, f: impl FnOnce(HIMC) -> T) -> Option<T> {
    unsafe {
        let method = ImmGetContext(hwnd);
        if method.is_invalid() {
            return None;
        }
        let answer = f(method);
        let _ = ImmReleaseContext(hwnd, method);
        Some(answer)
    }
}
/// One of its texts. What cannot be read is empty.
fn text(method: HIMC, which: IME_COMPOSITION_STRING) -> Vec<u16> {
    unsafe {
        let bytes = ImmGetCompositionStringW(method, which, None, 0).max(0) as u32;
        let mut text = vec![0u16; bytes as usize / 2];
        let to = text.as_mut_ptr().cast();
        let got = ImmGetCompositionStringW(method, which, Some(to), bytes).max(0);
        text.truncate(got as usize / 2);
        text
    }
}
/// What it has made, by what Windows says is new.
pub fn made(hwnd: HWND, new: u32) -> Made {
    let read = |method| {
        let of = |what: IME_COMPOSITION_STRING| match new & what.0 {
            0 => vec![],
            _ => text(method, what),
        };
        let caret = unsafe { ImmGetCompositionStringW(method, GCS_CURSORPOS, None, 0) };
        Made::of(&of(GCS_RESULTSTR), &of(GCS_COMPSTR), caret.max(0) as usize)
    };
    with(hwnd, read).unwrap_or_default()
}
/// Tell it where the line is that it writes in, so that its list stands
/// beside that and never over it.
pub fn place(hwnd: HWND, (x, y): (i32, i32), high: i32) {
    let at = POINT { x, y };
    let list = CANDIDATEFORM {
        dwStyle: CFS_EXCLUDE,
        ptCurrentPos: at,
        rcArea: RECT {
            left: x,
            top: y,
            right: x + 1,
            bottom: y + high,
        },
        ..Default::default()
    };
    // Some of them go by where their own line would be.
    let line = COMPOSITIONFORM {
        dwStyle: CFS_POINT,
        ptCurrentPos: at,
        ..Default::default()
    };
    with(hwnd, |method| unsafe {
        let _ = ImmSetCandidateWindow(method, &list);
        let _ = ImmSetCompositionWindow(method, &line);
    });
}
/// Something else is done than to write: what was put together so far is
/// written.
pub fn finish(hwnd: HWND) {
    with(hwnd, |method| unsafe {
        let _ = ImmNotifyIME(method, NI_COMPOSITIONSTR, CPS_COMPLETE, 0);
    });
}

#[test]
fn a_place_in_what_is_put_together_is_counted_in_bytes() {
    let units = |text: &str| text.encode_utf16().collect::<Vec<_>>();
    let made = Made::of(&units("日😀"), &units("にh😀"), 2);
    assert_eq!(made.done, ['日', '😀']);
    assert_eq!((&*made.text, made.caret), ("にh😀", 4));
    // Past the end, and in the middle of a letter of two halves.
    for (caret, at) in [(9, 8), (4, 8), (0, 0)] {
        assert_eq!(Made::of(&[], &units("にh😀"), caret).caret, at)
    }
    let made = Made::of(&[], &units("😀"), 1);
    assert!(made.caret <= made.text.len());
    assert_eq!(Made::of(&[], &[], 3), Made::default())
}
