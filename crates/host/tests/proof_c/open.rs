//! Prover C: what becomes of everything that Windows and other programs hand
//! to `--open`, and of a folder when Sable's own files cannot be read.
use super::*;

/// Every line and what it becomes. Nothing opens: it is written down.
#[test]
fn c10_everything_that_is_handed_over() {
    let folder = Folder::new();
    let dir = folder.0.join("w");
    fs::create_dir_all(dir.join("sub dir")).unwrap();
    fs::write(dir.join("a.txt"), "x").unwrap();
    fs::write(dir.join("old.zip"), "x").unwrap();
    let d = dir.display();
    let user = std::env::var("USERPROFILE").unwrap();
    let mut table = String::new();
    for what in [
        format!("{d}"),
        format!(r"{d}\sub dir"),
        format!(r"{d}\a.txt"),
        format!(r"{d}\old.zip"),
        format!(r"/select,{d}\a.txt"),
        format!("/e,{d}"),
        format!("/root,{d}"),
        format!("file:///{}/sub%20dir", d.to_string().replace('\\', "/")),
        r"C:\".into(),
        r#"C:""#.into(),
        "C:".into(),
        r"C:\Windows\System32\".into(),
        user.clone(),
        // On the list of drives left alone in every build for tests. It is
        // never asked anything.
        r"D:\".into(),
        r"D:\Work\Plans".into(),
        r"/select,D:\Work\a.txt".into(),
        // Not there.
        r"Q:\".into(),
        format!(r"{d}\gone"),
        "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}".into(),
        "::{645FF040-5081-101B-9F08-00AA002F954E}".into(),
        "shell:MyComputerFolder".into(),
        "shell:RecycleBinFolder".into(),
        "shell:Downloads".into(),
        r"shell:Downloads\x".into(),
        "shell:::{26EE0668-A00A-44D7-9371-BEB064C98683}".into(),
        r"::{20D04FE0-3AEA-1069-A2D8-08002B30309D}\C:\Windows".into(),
        r"\\nas".into(),
        r"\\nas\films".into(),
        r"\\wsl.localhost\Ubuntu\home".into(),
        "Documents".into(),
        "..".into(),
        "%USERPROFILE%".into(),
        "search-ms:query=x".into(),
        "https://example.com/".into(),
        "".into(),
    ] {
        let (lines, _) = folder.open(&what, true);
        table += &format!("{what:60} -> {}\n", lines.join(" | "));
    }
    println!("{table}");
}
/// Sable's own folder and files are damaged in every way that a disk, a
/// cleaner or a hand can do. A double click still ends in a folder.
#[test]
fn c11_a_folder_opens_whatever_has_become_of_the_settings() {
    type Harm = fn(&Path);
    let harms: [(&str, Harm); 10] = [
        ("as it is", |_| {}),
        ("portable, new", |d| {
            fs::write(d.join("sable.portable"), "").unwrap()
        }),
        ("Data is a file", |d| {
            fs::write(d.join("sable.portable"), "").unwrap();
            fs::write(d.join("Data"), "x").unwrap()
        }),
        ("the mark is a folder", |d| {
            fs::create_dir(d.join("sable.portable")).unwrap()
        }),
        ("every file is damaged", |d| {
            data(d, |name| fs::write(name, b"\0\0{{{").unwrap())
        }),
        ("every file is empty", |d| {
            data(d, |name| fs::write(name, "").unwrap())
        }),
        ("every file is a folder", |d| {
            data(d, |name| fs::create_dir(name).unwrap())
        }),
        ("the list is null", |d| {
            data(d, |name| fs::write(name, "null").unwrap())
        }),
        ("the list is a number", |d| {
            data(d, |name| fs::write(name, r#"{"drives":7}"#).unwrap())
        }),
        ("the drives are odd", |d| {
            data(d, |name| {
                fs::write(name, r#"{"drives":[{"letter":"CDE"},{"id":"x"},{}]}"#).unwrap()
            })
        }),
    ];
    let mut wrong = vec![];
    for (what, harm) in harms {
        let folder = Folder::new();
        harm(&folder.0);
        for shows in [true, false] {
            let (lines, took) = folder.open(r"C:\Windows", shows);
            println!("{what}, Files {shows}: {lines:?} in {took:?}");
            let end = lines.last().cloned().unwrap_or_default();
            if !end.contains(r#""C:\\Windows""#) {
                wrong.push(format!("{what}: {lines:?}"))
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
fn data(folder: &Path, each: impl Fn(&Path)) {
    fs::write(folder.join("sable.portable"), "").unwrap();
    let data = folder.join("Data");
    fs::create_dir(&data).unwrap();
    for name in [
        "left-alone.json",
        "left-alone.backup.json",
        "state.json",
        "state.backup.json",
        "files-settings.json",
        "files-settings.backup.json",
    ] {
        each(&data.join(name))
    }
}
/// Without the variables that Windows gives to every program, and with them
/// pointing nowhere.
#[test]
fn c12_a_folder_opens_whatever_the_environment_says() {
    let folder = Folder::new();
    let mut wrong = vec![];
    type Change = fn(&mut Command);
    let changes: [(&str, Change); 5] = [
        ("no LOCALAPPDATA", |c| {
            c.env_remove("LOCALAPPDATA");
        }),
        ("LOCALAPPDATA on a drive that is gone", |c| {
            c.env("LOCALAPPDATA", r"Q:\x");
        }),
        ("no USERPROFILE", |c| {
            c.env_remove("USERPROFILE");
        }),
        ("no TEMP", |c| {
            c.env_remove("TEMP").env_remove("TMP");
        }),
        ("a folder that is not there", |c| {
            c.env("APPDATA", r"Q:\y");
        }),
    ];
    for (what, change) in changes {
        let seen = folder.0.join(format!("{}.txt", what.replace(' ', "-")));
        let mut open = Command::new(folder.0.join("sable.exe"));
        open.raw_arg(r#"--open "C:\Windows""#)
            .env("SABLE_FILES_SEEN", &seen)
            .env("SABLE_FILES_SHOWS", "1");
        change(&mut open);
        let code = open.status().unwrap().code();
        let lines = fs::read_to_string(&seen).unwrap_or_default();
        println!("{what}: {code:?} {lines:?}");
        if code != Some(0) || !lines.contains("C:\\\\Windows") {
            wrong.push(what)
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
