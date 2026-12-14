//! Everything 1.4 Unicode IPC. A message-only reply window lives on the search
//! worker. No hooks or changes to the user's Everything configuration.
use std::{
    cell::RefCell,
    path::PathBuf,
    time::{Duration, Instant},
};
use windows::{
    core::w,
    Win32::{Foundation::*, System::DataExchange::COPYDATASTRUCT, UI::WindowsAndMessaging::*},
};
fn server() -> Option<HWND> {
    unsafe { FindWindowW(w!("EVERYTHING_TASKBAR_NOTIFICATION"), None).ok() }
}
pub fn running() -> bool {
    server().is_some()
}
thread_local! {static RESPONSE: RefCell<Option<Vec<PathBuf>>>=const{RefCell::new(None)};}
fn decode(data: &[u8]) -> Option<Vec<PathBuf>> {
    let word = |i: usize| Some(u32::from_le_bytes(data.get(i..i + 4)?.try_into().ok()?) as usize);
    let string = |offset: usize| {
        let mut out = vec![];
        for pair in data.get(offset..)?.as_chunks::<2>().0 {
            let u = u16::from_le_bytes([pair[0], pair[1]]);
            if u == 0 {
                return String::from_utf16(&out).ok();
            }
            out.push(u)
        }
        None
    };
    let count = word(20)?;
    if count > 1024 {
        return None;
    }
    let mut paths = vec![];
    for i in 0..count {
        let row = 28 + i * 12;
        if word(row)? & 3 != 0 {
            continue;
        }
        let name = string(word(row + 4)?)?;
        let dir = string(word(row + 8)?)?;
        paths.push(PathBuf::from(dir).join(name));
    }
    Some(paths)
}
unsafe extern "system" fn receive(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_COPYDATA && l.0 != 0 {
        let d = &*(l.0 as *const COPYDATASTRUCT);
        if d.dwData == 0x5343 && !d.lpData.is_null() && d.cbData <= 4_194_304 {
            RESPONSE.set(decode(std::slice::from_raw_parts(
                d.lpData.cast(),
                d.cbData as usize,
            )));
            return LRESULT(1);
        }
    }
    DefWindowProcW(h, m, w, l)
}
pub fn query(roots: &[PathBuf], term: &str) -> Option<Vec<PathBuf>> {
    let server = server()?;
    if term.contains(['"', '|', '<', '>', '*', '?', '\\', '/', ':']) {
        return None;
    }
    let scope = roots
        .iter()
        .map(|r| format!("\"{}\\\"", r.display().to_string().trim_end_matches('\\')))
        .collect::<Vec<_>>()
        .join("|");
    let text = format!("file: <{scope}> \"{term}\"\0");
    unsafe {
        let class = w!("Sable.Search.Reply");
        let instance = HINSTANCE(
            windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                .ok()?
                .0,
        );
        RegisterClassW(&WNDCLASSW {
            hInstance: instance,
            lpfnWndProc: Some(receive),
            lpszClassName: class,
            ..Default::default()
        });
        let win = crate::Window(
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                None,
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(instance),
                None,
            )
            .ok()?,
        );
        RESPONSE.set(None);
        let mut bytes: Vec<_> = [win.0 .0 as u32, 0x5343, 0, 0, 1024]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        let data = COPYDATASTRUCT {
            dwData: 2,
            cbData: bytes.len() as u32,
            lpData: bytes.as_mut_ptr().cast(),
        };
        let mut ok = 0;
        SendMessageTimeoutW(
            server,
            WM_COPYDATA,
            WPARAM(win.0 .0 as usize),
            LPARAM((&raw const data) as isize),
            SMTO_ABORTIFHUNG,
            350,
            Some(&mut ok),
        );
        if ok == 0 {
            return None;
        }
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(650) {
            let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_REMOVE);
            if let Some(reply) = RESPONSE.take() {
                return Some(reply);
            }
            MsgWaitForMultipleObjectsEx(None, 30, QS_SENDMESSAGE, MWMO_INPUTAVAILABLE);
        }
        None
    }
}
#[test]
fn invalid_reply() {
    assert!(decode(&[255; 28]).is_none());
    assert!(decode(&[0; 21]).is_none())
}

#[test]
fn unicode_reply() {
    let mut data: Vec<_> = [0u32, 1, 1, 0, 1, 1, 0, 0, 40, 52]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    data.extend(
        "é.txt\0C:\\Projects\0"
            .encode_utf16()
            .flat_map(u16::to_le_bytes),
    );
    assert_eq!(
        decode(&data).unwrap(),
        [PathBuf::from(r"C:\Projects\é.txt")]
    );
    data.pop();
    assert!(decode(&data).is_none());
}
#[test]
fn unavailable_server_falls_back() {
    if !running() {
        assert!(query(
            &[PathBuf::from(env!("CARGO_MANIFEST_DIR"))],
            "everything.rs"
        )
        .is_none())
    }
}
