//! The page Settings and the editor show. It is one of the largest things
//! Sable carries, so `build.rs` packs it, and it is unpacked when one of them
//! opens. What unpacks it comes with Windows, and is loaded only then.
use std::{ffi::c_void, mem::transmute, ptr};
use windows::{
    core::{s, w, Error, Result, BOOL, PCSTR},
    Win32::{
        Foundation::ERROR_INVALID_DATA,
        System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
    },
};

static PACKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/page.bin"));
/// The way `build.rs` packed it.
const MSZIP: u32 = 2;

type Open = unsafe extern "system" fn(u32, *const c_void, *mut *mut c_void) -> BOOL;
type Unpack =
    unsafe extern "system" fn(*mut c_void, *const u8, usize, *mut u8, usize, *mut usize) -> BOOL;
type Close = unsafe extern "system" fn(*mut c_void) -> BOOL;

pub fn html() -> Result<String> {
    unsafe {
        let library = LoadLibraryExW(w!("cabinet.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        let find = |name: PCSTR| GetProcAddress(library, name).ok_or_else(Error::from_thread);
        let open: Open = transmute(find(s!("CreateDecompressor"))?);
        let unpack: Unpack = transmute(find(s!("Decompress"))?);
        let close: Close = transmute(find(s!("CloseDecompressor"))?);
        let mut state = ptr::null_mut();
        open(MSZIP, ptr::null(), &mut state).ok()?;
        let (from, packed, mut size) = (PACKED.as_ptr(), PACKED.len(), 0);
        // With no room to unpack into it answers how much it needs.
        let _ = unpack(state, from, packed, ptr::null_mut(), 0, &mut size);
        let mut page = vec![0; size];
        let done = unpack(state, from, packed, page.as_mut_ptr(), size, &mut size).ok();
        let _ = close(state);
        done?;
        String::from_utf8(page).map_err(|_| ERROR_INVALID_DATA.to_hresult().into())
    }
}

#[test]
fn the_page_comes_back_whole() {
    let page = include_str!("../../../ui/dist/index.html");
    assert!(html().unwrap() == page);
    assert!(PACKED.len() < page.len() / 2)
}
