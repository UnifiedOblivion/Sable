//! What Windows has a window of its own for: its properties, its choice of
//! programs, sharing, and starting a program as an administrator. Others have
//! pages in the first and may load into any of them, so all of it is done
//! here.
use super::{
    cell::{has_windows, rest, stay_for_windows, Hall, Lists, Owner},
    talk::{Step, Target, Task, Who},
};
use platform_win::{listing, Apartment};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use windows::{
    core::*,
    ApplicationModel::DataTransfer::*,
    Foundation::TypedEventHandler,
    Storage::*,
    Win32::{
        Foundation::*,
        System::{Com::*, DataExchange::RegisterClipboardFormatW, Memory::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

/// How long a window of Windows' may take to come.
const COMES: Duration = Duration::from_secs(15);
/// How long somebody may look for whom to share with.
const SHARES: Duration = Duration::from_secs(600);

/// On a thread of its own, for its window may be open for hours.
pub fn run(hall: Arc<Hall>, at: (u128, u16), task: Task, on: Target, place: (i32, i32)) {
    std::thread::spawn(move || {
        let _apartment = Apartment::enter();
        hall.step(at, Step::Does, &Who::default(), || {
            // Some of these windows are another process'.
            let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
            let done = Owner::at(place).and_then(|owner| match task {
                Task::Properties => properties(&on, place),
                Task::Choose => choose(&on, owner.0),
                Task::Admin => admin(&on, owner.0),
                Task::Share => share(&on, owner.0),
                Task::Open => open(&on),
            });
            match done {
                Err(e) if e.code() != ERROR_CANCELLED.to_hresult() => {
                    eprintln!("Files: {task:?}: {e}")
                }
                _ => stay_for_windows(),
            }
        });
        hall.busy.fetch_sub(1, Ordering::Relaxed);
    });
}
fn first(on: &Target) -> Result<HSTRING> {
    let path = on.paths().into_iter().next();
    Ok(HSTRING::from(path.ok_or(E_INVALIDARG)?.as_path()))
}
fn open(on: &Target) -> Result<()> {
    let path = on.paths().into_iter().next().ok_or(E_INVALIDARG)?;
    match listing::open_file(&path) {
        listing::Opened::Failed(code) => Err(WIN32_ERROR(code).into()),
        _ => Ok(()),
    }
}
/// Say where things are on the display, as a folder does for what is dragged
/// out of it.
fn stand(data: &IDataObject, (x, y): (i32, i32)) -> Result<()> {
    unsafe {
        let kind = RegisterClipboardFormatW(CFSTR_SHELLIDLISTOFFSET);
        let of = FORMATETC {
            cfFormat: kind as u16,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        };
        // The place of all of them, and of the first from there.
        let block = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, size_of::<[POINT; 2]>())?;
        let to = GlobalLock(block).cast::<POINT>();
        if to.is_null() {
            let _ = GlobalFree(Some(block));
            return Err(E_OUTOFMEMORY.into());
        }
        to.write(POINT { x, y });
        let _ = GlobalUnlock(block);
        let it = STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 { hGlobal: block },
            ..Default::default()
        };
        let done = data.SetData(&of, &it, true);
        if done.is_err() {
            let _ = GlobalFree(Some(block));
        }
        done
    }
}
/// Windows makes a thread for the window. It is there until that is closed.
fn properties(on: &Target, place: (i32, i32)) -> Result<()> {
    let data = Lists::of(on)?.data()?;
    // Without a place it comes up in a corner, however far that is.
    let _ = stand(&data, place);
    unsafe { SHMultiFileProperties(&data, 0)? }
    let begun = Instant::now();
    while !has_windows(false) && begun.elapsed() < COMES {
        rest(50)
    }
    while has_windows(false) {
        rest(200)
    }
    Ok(())
}
fn choose(on: &Target, owner: HWND) -> Result<()> {
    let file = first(on)?;
    let what = OPENASINFO {
        pcszFile: PCWSTR(file.as_ptr()),
        pcszClass: PCWSTR::null(),
        oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_REGISTER_EXT | OAIF_EXEC,
    };
    unsafe { SHOpenWithDialog(Some(owner), &what) }
}
/// Windows asks for it in its own way. This process never has those rights.
fn admin(on: &Target, owner: HWND) -> Result<()> {
    let (program, folder) = (first(on)?, HSTRING::from(on.folder()));
    let mut how = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC,
        hwnd: owner,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(program.as_ptr()),
        lpDirectory: PCWSTR(folder.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut how) }
}
/// Files in a form every program that takes something shared can read.
pub fn parcel(on: &Target) -> Result<DataPackage> {
    let one = |path: PathBuf| {
        let at = HSTRING::from(path.as_path());
        let file = StorageFile::GetFileFromPathAsync(&at)?.join()?;
        file.cast().map(Some)
    };
    let items = on.paths().into_iter().map(one);
    let items: Vec<Option<IStorageItem>> = items.collect::<Result<_>>()?;
    let data = DataPackage::new()?;
    // The window wants a title, and shows it.
    let first = items.iter().flatten().next().ok_or(E_INVALIDARG)?;
    data.Properties()?.SetTitle(&first.Name()?)?;
    let items: windows_collections::IIterable<IStorageItem> = items.into();
    data.SetStorageItems(&items, true)?;
    Ok(data)
}
fn share(on: &Target, owner: HWND) -> Result<()> {
    let data = parcel(on)?;
    let over = Arc::new(AtomicBool::new(false));
    let (one, other) = (over.clone(), over.clone());
    data.ShareCompleted(&TypedEventHandler::new(move |_, _| {
        one.store(true, Ordering::Relaxed);
        Ok(())
    }))?;
    data.ShareCanceled(&TypedEventHandler::new(move |_, _| {
        other.store(true, Ordering::Relaxed);
        Ok(())
    }))?;
    unsafe {
        // It is shown over a window that is in front, so there is one, which
        // nobody can see.
        let how = GetWindowLongPtrW(owner, GWL_EXSTYLE) | WS_EX_LAYERED.0 as isize;
        SetWindowLongPtrW(owner, GWL_EXSTYLE, how);
        SetLayeredWindowAttributes(owner, COLORREF(0), 0, LWA_ALPHA)?;
        SetWindowPos(owner, None, 0, 0, 1, 1, SWP_NOMOVE | SWP_NOZORDER)?;
        let _ = ShowWindow(owner, SW_SHOW);
        let _ = SetForegroundWindow(owner);
        let interop: IDataTransferManagerInterop =
            windows::core::factory::<DataTransferManager, _>()?;
        let shares: DataTransferManager = interop.GetForWindow(owner)?;
        let asked = TypedEventHandler::new(move |_, about: Ref<DataRequestedEventArgs>| {
            about.ok()?.Request()?.SetData(&data)
        });
        let token = shares.DataRequested(&asked)?;
        interop.ShowShareUIForWindow(owner)?;
        let begun = Instant::now();
        while !over.load(Ordering::Relaxed) && begun.elapsed() < SHARES {
            rest(100)
        }
        shares.RemoveDataRequested(token)
    }
}
