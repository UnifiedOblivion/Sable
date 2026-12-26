//! Open with, and Windows' own window of properties, on the hidden desktop.
//! What would come up in front of whoever uses the PC is not started here:
//! Windows' choice of programs, its share window, and its question for an
//! administrator.
use super::{
    super::{cell::Lists, errands::parcel, talk::Task},
    whole::there,
    *,
};
use files::menu::With;
use windows::{
    core::{Interface, BOOL},
    ApplicationModel::DataTransfer::StandardDataFormats,
    Storage::StorageFile,
    Win32::{
        System::Com::CoTaskMemFree,
        UI::{
            Shell::{IShellItemArray, SHCreateShellItemArrayFromDataObject, SIGDN_FILESYSPATH},
            WindowsAndMessaging::*,
        },
    },
};

/// The windows with a title that can be seen on the hidden desktop.
fn titles() -> Vec<(isize, String)> {
    unsafe extern "system" fn one(hwnd: HWND, all: LPARAM) -> BOOL {
        let mut title = [0u16; 128];
        let n = InternalGetWindowText(hwnd, &mut title).max(0) as usize;
        if n > 0 && IsWindowVisible(hwnd).as_bool() {
            let all = &mut *(all.0 as *mut Vec<(isize, String)>);
            all.push((hwnd.0 as isize, String::from_utf16_lossy(&title[..n])))
        }
        true.into()
    }
    let mut all = vec![];
    unsafe {
        let _ = EnumWindows(Some(one), LPARAM(&raw mut all as isize));
    }
    all
}
pub fn titled(part: &str) -> HWND {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some((hwnd, _)) = titles().iter().find(|t| t.1.contains(part)) {
            return HWND(*hwnd as _);
        }
        assert!(
            Instant::now() < until,
            "no window of {part}: {:?}",
            titles()
        );
        std::thread::sleep(Duration::from_millis(20))
    }
}
pub fn close(hwnd: HWND) {
    unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
    let until = Instant::now() + Duration::from_secs(5);
    while unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        assert!(Instant::now() < until, "it does not close");
        std::thread::sleep(Duration::from_millis(10))
    }
}
impl Stage {
    fn with(&self, number: u128) -> Vec<With> {
        loop {
            match self.next() {
                Told::With(n, all) if n == number => return all,
                _ => {}
            }
        }
    }
}

/// The programs come from Windows, the usual one first and marked, and the
/// one that is chosen gets the file.
#[test]
fn open_with_lists_what_windows_recommends() {
    let s = Stage::new(&[GOOD]);
    let to = s.dir.join("opened.txt");
    let line = format!("cmd /c echo %1>\"{}\"", to.display());
    set(&format!(r"{PROGID}\shell\open\command"), "", &line);
    let file = s.dir.join(format!("3{TYPE}"));
    let number = s.guest.ask(s.files(1), 16);
    s.guest.with(number, file.clone(), 16);
    let all = s.with(number);
    let names: Vec<_> = all.iter().map(|w| &*w.name).collect();
    println!("{names:?}");
    assert!(all[0].usual && all[0].icon.is_some(), "{names:?}");
    assert_eq!(all.iter().filter(|w| w.usual).count(), 1);
    s.guest.act(number, all[0].id, (0, 0));
    let until = Instant::now() + Duration::from_secs(10);
    let opened = loop {
        match std::fs::read_to_string(&to) {
            Ok(text) if !text.is_empty() => break text,
            _ => assert!(Instant::now() < until, "nothing was opened"),
        }
        std::thread::sleep(Duration::from_millis(10))
    };
    assert_eq!(opened.trim(), file.to_string_lossy())
}
/// What Windows recommends on this PC. Nothing is started.
#[test]
#[ignore = "Prints. Run by name, with --nocapture"]
fn list_what_opens_with() {
    let s = Stage::new(&[]);
    for name in [
        "a.txt", "a.png", "a.html", "a.pdf", "a.zip", "a.mp4", "a.rs",
    ] {
        let file = s.dir.join(name);
        std::fs::write(&file, "x").unwrap();
        let number = s.guest.ask(Target::one(&file, false), 16);
        s.guest.with(number, file, 16);
        for w in s.with(number) {
            println!("{name}: {} {} {}", w.name, w.usual, w.icon.is_some())
        }
    }
}
/// A window for one file, for several and for a folder, all at once. It stays
/// when Files goes, and the guest goes when the last of them is closed.
#[test]
fn properties_are_windows_own_and_outlive_files() {
    let others = running();
    let s = Stage::new(&[]);
    let folder = s.dir.join("One folder");
    std::fs::create_dir(&folder).unwrap();
    let one = s.dir.join(format!("7{TYPE}"));
    s.guest
        .errand(Task::Properties, Target::one(&one, false), (300, 300));
    s.guest.errand(Task::Properties, s.files(3), (300, 300));
    s.guest
        .errand(Task::Properties, Target::one(&folder, true), (300, 300));
    there(&s, || {
        let all = [titled("7"), titled(", ..."), titled("One folder")];
        println!("{:?}", titles());
        s.guest.leave();
        std::thread::sleep(Duration::from_millis(1500));
        for hwnd in all {
            assert!(
                unsafe { IsWindow(Some(hwnd)) }.as_bool(),
                "it went with Files"
            );
            close(hwnd)
        }
    });
    let until = Instant::now() + Duration::from_secs(8);
    while running().iter().any(|p| !others.contains(p)) {
        assert!(Instant::now() < until, "the guest is still there");
        std::thread::sleep(Duration::from_millis(20))
    }
}
/// What the share window is given: files by their name, and a title.
#[test]
fn what_is_shared_is_a_parcel_of_files() {
    let s = Stage::new(&[]);
    let _apartment = platform_win::Apartment::enter();
    let data = parcel(&s.files(2)).unwrap().GetView().unwrap();
    let kind = StandardDataFormats::StorageItems().unwrap();
    assert!(data.Contains(&kind).unwrap());
    let title = data.Properties().unwrap().Title().unwrap();
    assert_eq!(title.to_string(), format!("0{TYPE}"));
    let items = data.GetStorageItemsAsync().unwrap().join().unwrap();
    let paths = items.into_iter().map(|i| {
        let file: StorageFile = i.cast().unwrap();
        PathBuf::from(file.Path().unwrap().to_os_string())
    });
    assert_eq!(paths.collect::<Vec<_>>(), s.files(2).paths());
    // One that is gone is told, and nothing is shown.
    assert!(parcel(&Target::one(&s.dir.join("gone.txt"), false)).is_err())
}
/// Files a search has found in several folders, of which some have one name.
/// Windows is told of each of them, and not of its namesake.
#[test]
fn files_of_several_folders_are_given_to_windows_as_themselves() {
    let s = Stage::new(&[]);
    let _apartment = platform_win::Apartment::enter();
    let far = s.dir.join("Photos").join("2024");
    std::fs::create_dir_all(&far).unwrap();
    let files = [
        s.dir.join("same.txt"),
        s.dir.join("Photos").join("same.txt"),
        far.join("same.txt"),
        far.join("other.txt"),
    ];
    for file in &files {
        std::fs::write(file, "x").unwrap()
    }
    let paths = |all: IShellItemArray| -> Vec<PathBuf> {
        let one = |i: u32| unsafe {
            let name = all.GetItemAt(i).unwrap().GetDisplayName(SIGDN_FILESYSPATH);
            let name = name.unwrap();
            let path = PathBuf::from(name.to_string().unwrap());
            CoTaskMemFree(Some(name.0 as _));
            path
        };
        (0..unsafe { all.GetCount() }.unwrap()).map(one).collect()
    };
    // Without the one in the folder that is above the others, too.
    for these in [&files[..], &files[1..], &files[2..]] {
        let on = Target::these(these).unwrap();
        let lists = Lists::of(&on).unwrap();
        assert_eq!(paths(lists.array().unwrap()), these);
        // Its own window of properties takes them in this shape.
        let data = lists.data().unwrap();
        let data = unsafe { SHCreateShellItemArrayFromDataObject(&data) };
        assert_eq!(paths(data.unwrap()), these);
        let shared = parcel(&on).unwrap().GetView().unwrap();
        let shared = shared.GetStorageItemsAsync().unwrap().join().unwrap();
        let shared = shared.into_iter().map(|i| {
            let file: StorageFile = i.cast().unwrap();
            PathBuf::from(file.Path().unwrap().to_os_string())
        });
        assert_eq!(shared.collect::<Vec<_>>(), these)
    }
}
