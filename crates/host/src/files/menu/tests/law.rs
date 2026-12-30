//! The law of the processes: code of other makers runs in the guest and in
//! no other process of Sable's. After a full tour of Files the list of what
//! is loaded into its process is read. The tour has a process of its own, for
//! the other tests here load what they please.
use super::*;
use crate::files::guest::tests::{
    errands::{close, titled},
    start_on, start_pictures,
    whole::{gone, Popup},
    Odd, GOOD, TYPE,
};
use model::words;
use platform_win::pictures::{sample, Form};
use std::process::Command;
use windows::{
    core::{Interface, HSTRING},
    Win32::System::Diagnostics::ToolHelp::*,
};

/// A library in a process that is neither Sable's nor Microsoft's, and whose
/// it says it is.
fn others_in(process: u32) -> Vec<(PathBuf, String)> {
    let mut out = vec![];
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, process).unwrap();
        let mut one = MODULEENTRY32W {
            dwSize: size_of::<MODULEENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Module32FirstW(all, &mut one);
        // The first is the program itself.
        while more.is_ok() {
            more = Module32NextW(all, &mut one);
            if more.is_err() {
                break;
            }
            let len = one.szExePath.iter().position(|u| *u == 0).unwrap_or(0);
            let path = PathBuf::from(String::from_utf16_lossy(&one.szExePath[..len]));
            let maker = platform_win::discovery::version_text(&path, "CompanyName");
            let maker = maker.unwrap_or_default();
            if !maker.starts_with("Microsoft") {
                out.push((path, maker))
            }
        }
        let _ = CloseHandle(all);
    }
    out
}
/// Those in this process that have no business in Files.
pub fn strangers() -> Vec<(PathBuf, String)> {
    let all = others_in(std::process::id());
    let is_one = |one: &&(PathBuf, String)| !is_driver(one, &all) && !is_windows(&one.0);
    all.iter().filter(is_one).cloned().collect()
}
/// The driver of the graphics card is in every program that draws with it,
/// and nobody can draw without. It is no extension, and the one exception.
/// Most of it is in the store of drivers, and some beside Windows' own.
fn is_driver(one: &(PathBuf, String), all: &[(PathBuf, String)]) -> bool {
    let low = |path: &Path| path.to_string_lossy().to_lowercase();
    let stored = |path: &Path| low(path).contains(r"\driverstore\filerepository\");
    let maker = || all.iter().any(|a| stored(&a.0) && a.1 == one.1);
    stored(&one.0) || (low(&one.0).starts_with(r"c:\windows\system32\") && maker())
}
/// Some of Windows' own have another maker's name in them, or none. Only
/// Windows can put a file there that belongs to its installer.
fn is_windows(path: &Path) -> bool {
    use windows::{
        core::PWSTR,
        Win32::Security::{Authorization::*, *},
    };
    const INSTALLER: &str = "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464";
    unsafe {
        let (mut owner, mut all) = (PSID::default(), PSECURITY_DESCRIPTOR::default());
        let (file, what) = (HSTRING::from(path), OWNER_SECURITY_INFORMATION);
        let to = Some(&raw mut owner);
        let asked =
            GetNamedSecurityInfoW(&file, SE_FILE_OBJECT, what, to, None, None, None, &mut all);
        if asked != ERROR_SUCCESS {
            return false;
        }
        let mut text = PWSTR::null();
        let is = ConvertSidToStringSidW(owner, &mut text).is_ok()
            && text.to_string().is_ok_and(|t| t == INSTALLER);
        let _ = LocalFree(Some(HLOCAL(text.0.cast())));
        let _ = LocalFree(Some(HLOCAL(all.0)));
        is
    }
}
thread_local! {
    static SEEN: RefCell<Vec<PathBuf>> = const { RefCell::new(vec![]) };
}
/// Write down whoever has come since the last step.
fn after(step: &str) {
    for (path, maker) in others_in(std::process::id()) {
        if SEEN.with_borrow(|s| !s.contains(&path)) {
            println!("HERE {}|{maker}|{step}", path.display());
            SEEN.with_borrow_mut(|s| s.push(path))
        }
    }
}
fn shortcut(at: &Path, to: &Path) {
    use windows::Win32::{System::Com::IPersistFile, UI::Shell::*};
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
        link.SetPath(&HSTRING::from(to)).unwrap();
        let file: IPersistFile = link.cast().unwrap();
        file.Save(&HSTRING::from(at), true).unwrap()
    }
}
fn show(path: &Path) {
    manager(|m| {
        let hwnd = m.windows[0].hwnd;
        m.windows[0].files.now = now();
        m.windows[0].files.show(path, vec![]);
        m.serve(hwnd)
    });
    assert!(until(9000, |m| {
        let pane = m.windows[0].files.pane();
        pane.folder.as_ref().is_some_and(|f| f.path == path) && pane.going.is_none()
    }));
    settle(700)
}
fn look(shape: ::files::Shape) {
    manager(|m| {
        let hwnd = m.windows[0].hwnd;
        m.windows[0].files.act(::files::Deed::Look(shape));
        m.windows[0].dirty = true;
        m.serve(hwnd)
    });
    settle(300)
}

/// Everything there is in Files, one after the other.
#[test]
#[ignore = "Started by the other test here"]
fn a_tour_in_a_process_of_its_own() {
    if std::env::var_os("SABLE_TOUR").is_none() {
        return;
    }
    on_stage(|| {
        let dir = few("tour");
        std::env::set_var("SABLE_ODD_MENU", dir.0.join("notes"));
        let windows = std::env::var("SystemRoot").unwrap();
        for ending in [
            "pdf", "docx", "zip", "mp4", "mp3", "html", "svg", "psd", "rs", "url", "ico", "cur",
            "msc", "cpl", "nosuch",
        ] {
            dir.file(&format!("d.{ending}"));
        }
        // Properties may hide the registered extension. Give the file a
        // distinctive stem that identifies its dialog in either setting.
        let stem = "z-tour-properties";
        let own = dir.file(&format!("{stem}{TYPE}"));
        let program = Path::new(&windows).join(r"System32\whoami.exe");
        std::fs::copy(program, dir.0.join("program.exe")).unwrap();
        shortcut(&dir.0.join("to z.lnk"), &own);
        shortcut(&dir.0.join("to program.lnk"), &dir.0.join("program.exe"));
        after("before Files");
        // What the Dock, Search and the Shelf ask Windows for a file, in the
        // Sable that runs.
        for path in [&own, &dir.0.join("to z.lnk"), &dir.0.join("program.exe")] {
            let icon = platform_win::icons::extract(&path.to_string_lossy());
            assert!(icon.is_some(), "{path:?} has no icon")
        }
        after("the icons of sable.exe");
        let hwnd = open(&dir.0, Preferences::default());
        manager(|m| m.join_guest(start_on(&stage::name()), None));
        assert!(until(5000, is_there));
        // With the graphics card, as after every long movement, and with the
        // icons that are found before the first window.
        manager(|m| m.hand_over(Card::new(false).unwrap()).unwrap());
        manager(|m| m.work.icons.learn(&COMMON, 16));
        settle(1500);
        after("the first folder");
        // The places, with what Windows itself says is pinned and was used.
        for place in [Place::Home, Place::Pc] {
            manager(|m| {
                let hwnd = m.windows[0].hwnd;
                m.windows[0].files.now = now();
                m.windows[0].files.show(&place.path(), vec![]);
                m.serve(hwnd)
            });
            assert!(until(9000, |m| {
                let shared = m.shared.borrow();
                let known = !shared.pins.is_empty() && !shared.drives.is_empty();
                known && m.windows[0].files.pane().page.is_some()
            }));
            settle(700)
        }
        std::thread::spawn(listing::quick).join().unwrap();
        show(&Place::Bin.path());
        after("the places");
        // A folder of Windows', the temporary one, and back.
        show(Path::new(&windows));
        show(&std::env::temp_dir());
        show(&dir.0);
        after("other folders");
        // As icons, with the pictures of everything that is there: from
        // Windows' store, read here, and made by others.
        manager(|m| m.work.pictures.join(start_pictures(&stage::name())));
        for (name, form) in [
            ("e.jpg", Form::Jpeg),
            ("e.png", Form::Png),
            ("e.gif", Form::Gif),
            ("e.bmp", Form::Bmp),
            ("e.webp", Form::Webp),
        ] {
            let image = sample::image(form, (1900, 1300), 1).unwrap();
            std::fs::write(dir.0.join("Folder").join(name), image).unwrap()
        }
        look(::files::Shape::Icons(96));
        // The one of our own type is made in another process, after others
        // that take their time.
        let images = |m: &Manager| {
            let f = m.windows[0].files.pane().folder.as_ref().unwrap();
            f.pictures.values().filter(|p| p.image.is_some()).count()
        };
        assert!(until(20_000, |m| images(m) >= 1));
        show(&dir.0.join("Folder"));
        assert!(until(9000, |m| images(m) == 5));
        show(&dir.0);
        after("the pictures");
        look(::files::Shape::Details);
        // What is in each of them, one after the other.
        manager(|m| {
            m.work.looks.join(start_pictures(&stage::name()));
            m.windows[0].files.act(::files::Deed::Beside)
        });
        key(hwnd, VK_HOME);
        let paper = platform_win::insides::pages::sample(&[(300, 400)]);
        std::fs::write(dir.0.join("d.pdf"), paper).unwrap();
        let mut seen = 0;
        let count = |m: &mut Manager| {
            let folder = m.windows[0].files.pane().folder.as_ref();
            folder.unwrap().rows.len()
        };
        for _ in 0..manager(count).unwrap() {
            assert!(until(20_000, |m| {
                let v = m.windows[0].files.view(false);
                v.is_some_and(|v| v.is_whole() && v.body().is_some())
            }));
            seen += 1;
            key(hwnd, VK_DOWN);
            settle(30)
        }
        println!("{seen} files were looked into");
        manager(|m| m.windows[0].files.act(::files::Deed::Beside));
        after("the previews");
        // In every order, and with the filter.
        for (vk, c) in [
            (VK_END, 0),
            (VK_HOME, 0),
            (VK_DOWN, 0),
            (VK_ESCAPE, 'z' as u32),
        ] {
            key(hwnd, vk);
            if c > 0 {
                post(hwnd, WM_CHAR, c as usize, (0, 0))
            }
            settle(80)
        }
        after("the keyboard");
        let of = |i: usize| {
            assert!(until(2000, |m| m.windows[0].files.layout.panes[0]
                .rows
                .contains(&i)));
            manager(|m| row(m, i)).unwrap()
        };
        // Our menu for the type that has them all, with what others add.
        let z = manager(|m| {
            let f = m.windows[0].files.pane().folder.as_ref().unwrap();
            let named = |r: &u32| f.list.part(*r as usize) == own.file_name().unwrap();
            f.rows.iter().position(named).unwrap()
        });
        let z = of(z.unwrap());
        right_click(hwnd, z);
        assert!(until(2000, is_open));
        settle(2500);
        press(words::OPEN_WITH);
        settle(500);
        press(words::BACK);
        settle(600);
        after("the menu");
        press(words::MORE);
        assert!(until(2000, is_shut));
        let menu = Popup::wait();
        assert!(menu.names().iter().any(|n| n == "Odd: second"));
        menu.press(VK_ESCAPE);
        gone();
        settle(300);
        after("Windows' whole menu");
        right_click(hwnd, z);
        assert!(until(2000, is_open));
        press(words::PROPERTIES);
        assert!(until(2000, is_shut));
        let it = titled(stem);
        close(it);
        after("the properties");
        // It is opened with what it belongs to: a library, which writes that
        // down. The same by way of a shortcut.
        let notes = dir.0.join("notes");
        let opened = |times: usize| {
            until(9000, |_| {
                let text = std::fs::read_to_string(&notes).unwrap_or_default();
                text.lines().filter(|l| *l == "opened").count() == times
            })
        };
        key(hwnd, VK_RETURN);
        assert!(opened(1));
        manager(|m| m.work.open(hwnd, vec![dir.0.join("to z.lnk")]));
        assert!(opened(2));
        after("opening a file");
        // The folder may have scrolled out of sight on the way to z.
        key(hwnd, VK_HOME);
        right_click(hwnd, of(0));
        settle(1500);
        key(sheet(), VK_ESCAPE);
        settle(300);
        after("the menu of a folder");
        for guest in guests() {
            for (path, maker) in others_in(guest) {
                println!("GUEST {}|{maker}", path.display())
            }
        }
        println!("TOUR DONE");
        leave()
    })
}
/// The processes this one has started and that still run.
fn guests() -> Vec<u32> {
    let mut out = vec![];
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).unwrap();
        let mut one = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(all, &mut one);
        while more.is_ok() {
            let name = String::from_utf16_lossy(&one.szExeFile);
            if one.th32ParentProcessID == std::process::id() && name.starts_with("sable") {
                out.push(one.th32ProcessID)
            }
            more = Process32NextW(all, &mut one)
        }
        let _ = CloseHandle(all);
    }
    out
}
#[test]
fn after_a_full_tour_no_code_of_others_is_in_files() {
    let _odd = Odd::new(&[GOOD]).everywhere();
    let tour = "files_window::menu::tests::law::a_tour_in_a_process_of_its_own";
    let done = Command::new(std::env::current_exe().unwrap())
        .args([tour, "--exact", "--ignored", "--nocapture"])
        .env("SABLE_TOUR", "1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&done.stdout);
    let wrong = String::from_utf8_lossy(&done.stderr);
    assert!(said.contains("TOUR DONE"), "{said}\n{wrong}");
    let list = |of: &str| {
        let lines = said.lines().filter_map(|l| l.strip_prefix(of));
        let all = lines.filter_map(|l| l.split_once('|'));
        all.map(|(path, maker)| (PathBuf::from(path), maker.to_owned()))
            .collect::<Vec<_>>()
    };
    let (here, guest) = (list("HERE "), list("GUEST "));
    for (path, maker) in &guest {
        println!("in the guest: {maker}: {}", path.display())
    }
    // The tour would prove nothing if nobody had been loaded anywhere.
    let ours = |all: &[(PathBuf, String)]| all.iter().any(|m| m.0.ends_with("odd_menu.dll"));
    assert!(ours(&guest), "{guest:?}");
    let bare: Vec<_> = here
        .iter()
        .map(|(path, maker)| {
            let maker = maker.split('|').next().unwrap_or_default();
            (path.clone(), maker.to_owned())
        })
        .collect();
    let (drivers, others): (Vec<_>, Vec<_>) = here
        .iter()
        .zip(&bare)
        .partition(|(_, m)| is_driver(m, &bare));
    println!(
        "the driver of the graphics card: {} libraries",
        drivers.len()
    );
    let (windows, others): (Vec<_>, Vec<_>) = others
        .into_iter()
        .map(|o| o.0)
        .partition(|o| is_windows(&o.0));
    println!("Windows' own under other names: {windows:?}");
    assert!(others.is_empty(), "in Files itself: {others:#?}")
}
/// Search, the Dock and the Shelf have no guest: Explorer opens it for them.
#[test]
fn what_opens_with_the_code_of_others_is_opened_outside() {
    use platform_win::listing::opens_outside;
    let _odd = Odd::new(&[GOOD]).everywhere();
    let odd = format!(r"C:\a b\c{TYPE}");
    let (program, words) = opens_outside(odd.as_ref()).unwrap();
    assert!(program.to_lowercase().ends_with(r"\explorer.exe"));
    assert_eq!(words, format!("\"{odd}\""));
    let relative = format!("c{TYPE}");
    for own in [r"C:\a.txt", r"C:\a.exe", "ms-settings:sound", &relative] {
        assert_eq!(opens_outside(own.as_ref()), None, "{own}")
    }
}
/// What is loaded into every Sable that runs on this PC now. For a look
/// after a tour by hand. It changes nothing.
#[test]
#[ignore = "Prints. Run by name, with --nocapture"]
fn list_what_is_in_the_sable_that_runs() {
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).unwrap();
        let mut one = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(all, &mut one);
        while more.is_ok() {
            let name = String::from_utf16_lossy(&one.szExeFile);
            if name.trim_end_matches('\0') == "sable.exe" {
                println!("{}", one.th32ProcessID);
                for (path, maker) in others_in(one.th32ProcessID) {
                    println!("  {maker}: {}", path.display())
                }
            }
            more = Process32NextW(all, &mut one)
        }
        let _ = CloseHandle(all);
    }
}
