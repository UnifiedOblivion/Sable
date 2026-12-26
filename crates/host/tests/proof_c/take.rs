//! Prover C: the take-over, as real programs in a key of the test's own.
use super::*;
use std::os::windows::process::CommandExt;

const WIN_E: &str = r"CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}";
const THIS_PC: &str = r"CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
const BIN: &str = r"CLSID\{645FF040-5081-101B-9F08-00AA002F954E}";
const VERBS: [(&str, &str); 7] = [
    (THIS_PC, "open"),
    (BIN, "open"),
    ("Directory", "open"),
    ("Directory", "explore"),
    ("Drive", "open"),
    ("Drive", "explore"),
    (WIN_E, "opennewwindow"),
];
/// What is wrong with the classes as they are now: a verb that Windows finds
/// and that starts nothing, or a choice of a verb that is not there.
fn dead(pc: &Pc) -> Vec<String> {
    let mut wrong = vec![];
    for (class, verb) in VERBS {
        let shell = format!(r"Classes\{class}\shell");
        if let Some(node) = pc.read(&format!(r"{shell}\{verb}")) {
            let command = node.key("command");
            let text = |name: &str| command.and_then(|c| c.text(name)).unwrap_or_default();
            // Code of somebody's answers in place of a command.
            if text("").is_empty() && text("DelegateExecute").is_empty() {
                wrong.push(format!("{class} {verb}: there, and starts nothing"))
            }
        }
        let chosen = pc.read(&shell).and_then(|n| n.text("")).unwrap_or_default();
        // `open` that is not there is Windows' own, by its word: see
        // `proof_c_a_rival_leaves_while_sable_has_folders`.
        let own = chosen.is_empty() || chosen.eq_ignore_ascii_case("open");
        if !own && pc.read(&format!(r"{shell}\{chosen}")).is_none() {
            wrong.push(format!(
                "{class}: a double click means {chosen}, which is not there"
            ))
        }
    }
    wrong
}
fn wait_micros(n: u64) {
    let end = Instant::now() + Duration::from_micros(n);
    while Instant::now() < end {
        std::hint::spin_loop()
    }
}
/// The process is ended from outside at some moment of its work, and the next
/// start, or the switch, or the uninstaller comes after it.
#[test]
fn c1_ended_from_outside_at_any_moment() {
    let pc = Pc::new();
    pc.rival();
    let (before, sable) = (pc.classes(), pc.exe());
    let from = Instant::now();
    assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
    let whole = from.elapsed().as_micros() as u64;
    let held = pc.classes();
    assert_eq!(pc.run(&sable, &["--give-back"]), DONE);
    let (mut cut, mut wrong, mut seed) = ([0; 3], vec![], 0x9e37_79b9_7f4a_7c15u64);
    let mut dice = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let until = Instant::now() + Duration::from_secs(50);
    let mut round = 0;
    while Instant::now() < until {
        round += 1;
        let kind = round % 3;
        let args: &[&str] = match kind {
            0 => &["--take-folders"],
            1 => &["--give-back"],
            _ => &["--give-back", "for-now"],
        };
        if kind != 0 && pc.classes() != held {
            assert_eq!(pc.run(&sable, &["--take-folders"]), DONE, "round {round}");
        }
        let start = pc.classes();
        let mut one = pc.command(&sable, args).spawn().unwrap();
        // Every other time it is ended as soon as something has changed.
        if dice(4) == 0 {
            wait_micros(dice(whole * 12 / 10));
        } else {
            let end = Instant::now() + Duration::from_millis(500);
            while Instant::now() < end && pc.classes() == start {}
            wait_micros(dice(1500));
        }
        let _ = one.kill();
        one.wait().unwrap();
        let now = pc.classes();
        if now != start && now != held && now != before {
            cut[kind] += 1
        }
        for what in dead(&pc) {
            wrong.push(format!("{args:?}, round {round}: {what}"))
        }
        // Who comes after it.
        match dice(3) {
            0 => {
                let end = pc.run(&sable, &["--take-folders", "again"]);
                let good = [&held, &before].contains(&&pc.classes());
                if end != DONE || !good {
                    wrong.push(format!("{args:?}, round {round}: again ended with {end}"))
                }
                pc.run(&sable, &["--give-back"]);
            }
            1 => {
                pc.run(&sable, &["--take-folders"]);
                pc.run(&sable, &["--give-back"]);
            }
            _ => {
                pc.run(&sable, &["--give-back"]);
            }
        }
        if pc.classes() != before || pc.read("Sable").is_some() {
            wrong.push(format!("{args:?}, round {round}: not as before"));
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(pc.at("Classes"))) };
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(pc.at("Sable"))) };
            pc.rival();
        }
    }
    println!("{round} rounds, cut in the middle of take/back/rest: {cut:?}");
    assert!(wrong.is_empty(), "{wrong:#?}");
}
/// The update puts a program there that does not run. Folders must not stay
/// with it.
#[test]
fn c2_an_update_whose_program_does_not_run() {
    let pc = Pc::new();
    pc.rival();
    let (before, sable) = (pc.classes(), pc.exe());
    assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
    let held = pc.classes();
    let mut runs = pc.runs("waits");
    let args = ["--hold-folders", &runs.id().to_string()];
    let mut holds = pc.command(&sable, &args).spawn().unwrap();
    assert!(within(10, || window_of(holds.id()).is_some()));
    // As `updates::swap` does it.
    let backup = sable.with_file_name("sable.previous-0.9.0-1.exe");
    fs::hard_link(&sable, &backup).unwrap();
    let pending = sable.with_file_name("sable.1.pending");
    fs::write(&pending, "Not a program").unwrap();
    fs::rename(&pending, &sable).unwrap();
    assert_eq!(pc.classes(), held);
    runs.kill().unwrap();
    runs.wait().unwrap();
    let from = Instant::now();
    assert!(within(30, || holds.try_wait().unwrap().is_some()));
    println!(
        "given back {:?} after the old one had ended",
        from.elapsed()
    );
    assert_eq!(pc.classes(), before, "{:?}", dead(&pc));
    // Somebody puts the version of before there again.
    fs::remove_file(&sable).unwrap();
    fs::rename(&backup, &sable).unwrap();
    println!("again: {}", pc.run(&sable, &["--take-folders", "again"]));
    println!("held again: {}", pc.classes() == held);
    assert_eq!(pc.run(&sable, &["--give-back"]), DONE);
    assert_eq!(pc.classes(), before);
}
/// On a busy PC the next version answers later than the pause of the one that
/// watches. Folders go back and are taken again.
#[test]
fn c3_an_update_that_takes_longer_than_the_pause() {
    let pc = Pc::new();
    pc.rival();
    let sable = pc.exe();
    assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
    let held = pc.classes();
    let mut runs = pc.runs("waits");
    let args = ["--hold-folders", &runs.id().to_string()];
    let mut holds = pc.command(&sable, &args).spawn().unwrap();
    assert!(within(10, || window_of(holds.id()).is_some()));
    let backup = sable.with_file_name("sable.previous-0.9.0-1.exe");
    fs::hard_link(&sable, &backup).unwrap();
    let pending = sable.with_file_name("sable.1.pending");
    fs::copy(env!("CARGO_BIN_EXE_sable"), &pending).unwrap();
    fs::rename(&pending, &sable).unwrap();
    runs.kill().unwrap();
    runs.wait().unwrap();
    assert!(within(30, || holds.try_wait().unwrap().is_some()));
    assert_ne!(pc.classes(), held);
    let mut next = pc.runs("answers");
    assert_eq!(pc.run(&sable, &["--take-folders", "again"]), DONE);
    assert_eq!(pc.classes(), held);
    drop(next.stdin.take());
    next.wait().unwrap();
    assert_eq!(pc.run(&sable, &["--give-back"]), DONE);
}
fn short(path: &Path) -> PathBuf {
    use windows::Win32::Storage::FileSystem::GetShortPathNameW;
    let mut to = [0u16; 1024];
    let n = unsafe { GetShortPathNameW(&HSTRING::from(path), Some(&mut to)) } as usize;
    String::from_utf16_lossy(&to[..n]).into()
}
/// The same program by another way of writing its path: a short name, other
/// letters, a drive made with `subst` or a junction. It takes folders, and the
/// uninstaller comes by the plain way.
#[test]
fn c4_the_same_program_by_another_path() {
    let pc = Pc::new();
    pc.rival();
    let before = pc.classes();
    let sable = pc.exe();
    let mut wrong = vec![];
    let junction = pc.folder.join("Other way");
    let made = Command::new("cmd")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(&junction)
        .arg(sable.parent().unwrap())
        .stdout(Stdio::null())
        .status();
    assert!(made.unwrap().success());
    let ways = [
        (
            "other letters",
            PathBuf::from(sable.to_string_lossy().to_uppercase()),
        ),
        ("a short name", short(&sable)),
        ("a junction", junction.join("sable.exe")),
        ("with a dot", sable.parent().unwrap().join(r".\sable.exe")),
        ("exact", PathBuf::from(format!(r"\\?\{}", sable.display()))),
    ];
    for (what, way) in ways {
        if way == sable {
            println!("{what}: this disk has none");
            continue;
        }
        let taken = pc.run(&way, &["--take-folders"]);
        let line = pc.opens().unwrap_or_default();
        // What the uninstaller does, by the path it knows.
        let back = pc.run(&sable, &["--give-back"]);
        let left = pc.asks_a_sable();
        println!("{what}: take {taken}, {line}, back {back}, still asks for it: {left}");
        if left {
            wrong.push(format!(
                "{what}: the program is removed and folders ask for it"
            ));
            pc.run(&way, &["--give-back"]);
        }
        if pc.classes() != before {
            wrong.push(format!("{what}: not as before"))
        }
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(pc.at("Classes"))) };
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(pc.at("Sable"))) };
        pc.rival();
    }
    // A junction goes by itself, and nothing behind it.
    fs::remove_dir(&junction).unwrap();
    assert!(wrong.is_empty(), "{wrong:#?}");
}
/// Sable's own note is damaged in some way, or may not be read or written.
#[test]
fn c5_a_note_that_cannot_be_read() {
    let mut wrong = vec![];
    type Harm = fn(&Pc);
    // 05 and 06 are This PC and the bin, 09 and 10 what a double click on
    // each of them means.
    let harms: [(&str, Harm); 13] = [
        ("no slot of This PC", |pc| pc.loses(r"Sable\Before\05")),
        ("no slot of the bin", |pc| pc.loses(r"Sable\Before\06")),
        ("no ours of the bin", |pc| pc.loses(r"Sable\Before\06\ours")),
        ("no choice of the bin", |pc| pc.loses(r"Sable\Before\10")),
        ("no Exe", |pc| pc.value_goes(r"Sable\Before", "Exe")),
        ("Exe is another", |pc| {
            pc.set(r"Sable\Before", "Exe", r"C:\Nowhere\sable.exe")
        }),
        ("no Whole", |pc| pc.value_goes(r"Sable\Before", "Whole")),
        ("no Held", |pc| pc.value_goes(r"Sable\Before", "Held")),
        ("no first slot", |pc| pc.loses(r"Sable\Before\00")),
        ("At is damaged", |pc| pc.set(r"Sable\Before\00", "At", "x")),
        ("no was", |pc| pc.loses(r"Sable\Before\00\was")),
        ("no ours", |pc| pc.loses(r"Sable\Before\00\ours")),
        ("nobody may read it", |pc| {
            protect(&pc.at(r"Sable\Before"), w!("D:P(A;;WDRC;;;WD)"))
        }),
    ];
    for (what, harm) in harms {
        for after in [
            &["--take-folders", "again"][..],
            &["--give-back"],
            &["--give-back", "for-now"],
        ] {
            let pc = Pc::new();
            pc.rival();
            let (before, sable) = (pc.classes(), pc.exe());
            assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
            let held = pc.classes();
            harm(&pc);
            let end = pc.run(&sable, after);
            let now = pc.classes();
            let how = match () {
                _ if now == held => "Sable's",
                _ if now == before => "as before",
                _ if !pc.asks_a_sable() => "neither Sable nor all as before",
                _ => "partly Sable's",
            };
            let dead = dead(&pc);
            println!("{what}, then {after:?}: {end}, {how}, dead {dead:?}");
            if !dead.is_empty() || (after[0] == "--give-back" && end == DONE && pc.asks_a_sable()) {
                wrong.push(format!("{what}, {after:?}: {end}, {how}, {dead:?}"))
            }
            if what.starts_with("nobody") {
                let key = pc.at(r"Sable\Before");
                let _ = std::panic::catch_unwind(|| protect(&key, w!("D:P(A;;KA;;;WD)")));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
impl Pc {
    fn value_goes(&self, key: &str, name: &str) {
        let (key, name) = (HSTRING::from(self.at(key)), HSTRING::from(name));
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &name) }
            .ok()
            .unwrap()
    }
}
/// What rivals do while Sable has folders, as their setups do it.
#[test]
fn c6_rivals_come_and_go_while_sable_has_folders() {
    let line = |pc: &Pc, name: &str| {
        let exe = pc.folder.join(name);
        fs::write(&exe, "").unwrap();
        format!("\"{}\" \"%1\"", exe.display())
    };
    let shell = r"Classes\Directory\shell";
    let open = r"Classes\Directory\shell\open";
    let mut wrong = vec![];
    type Does<'a> = &'a dyn Fn(&Pc);
    let bin = format!(r"Classes\{BIN}\shell");
    let pc_open = format!(r"Classes\{THIS_PC}\shell\open");
    // A class of Windows' own, so that its code is there on this PC.
    const LIVE: &str = "{11dbb47c-a525-400b-9e80-a54615a090c0}";
    let does: [(&str, Does); 11] = [
        ("a cleaner removes the class of the bin", &|pc| {
            pc.loses(&format!(r"Classes\{BIN}"))
        }),
        ("a cleaner removes the verb of This PC", &|pc| {
            pc.loses(&pc_open)
        }),
        ("a new one has the bin", &|pc| {
            let text = line(pc, "new.exe");
            pc.set(&format!(r"{bin}\open\command"), "", &text)
        }),
        ("a new one has a verb of its own for This PC", &|pc| {
            let text = line(pc, "new.exe");
            let shell = format!(r"Classes\{THIS_PC}\shell");
            pc.set(&format!(r"{shell}\openinnew\command"), "", &text);
            pc.set(&shell, "", "openinnew")
        }),
        ("a new one by code that is there", &|pc| {
            pc.set(&format!(r"{open}\command"), "DelegateExecute", LIVE);
            pc.set(&format!(r"{bin}\open\command"), "DelegateExecute", LIVE)
        }),
        ("its uninstaller removes the verb it had", &|pc| {
            pc.loses(open);
            pc.loses(r"Classes\Drive\shell\open")
        }),
        ("its uninstaller removes only the command", &|pc| {
            pc.loses(&format!(r"{open}\command"))
        }),
        ("its uninstaller removes the whole class", &|pc| {
            pc.loses(r"Classes\Directory");
            pc.loses(r"Classes\Drive")
        }),
        ("a new one takes the command alone", &|pc| {
            let text = line(pc, "new.exe");
            pc.set(&format!(r"{open}\command"), "", &text)
        }),
        ("a new one has a verb of its own, chosen", &|pc| {
            let text = line(pc, "new.exe");
            pc.set(&format!(r"{shell}\openinnew\command"), "", &text);
            pc.set(shell, "", "openinnew")
        }),
        ("a new one by a class of code beside our command", &|pc| {
            pc.set(
                &format!(r"{open}\command"),
                "DelegateExecute",
                "{11111111-2222-3333-4444-555555555555}",
            )
        }),
    ];
    for (what, act) in does {
        for after in [
            &["--take-folders", "again"][..],
            &["--give-back"],
            &["--give-back", "for-now"],
        ] {
            let pc = Pc::new();
            pc.rival();
            let sable = pc.exe();
            assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
            act(&pc);
            let meanwhile = dead(&pc);
            let theirs = pc.opens();
            let end = pc.run(&sable, after);
            let dead = dead(&pc);
            let opens = pc.opens();
            let chosen = pc.read(shell).and_then(|n| n.text(""));
            println!("{what}, then {after:?}: {end}, opens {opens:?} ({chosen:?}), meanwhile {meanwhile:?}, dead {dead:?}");
            if !dead.is_empty() || after[0] == "--give-back" && pc.asks_a_sable() {
                wrong.push(format!("{what}, {after:?}: {end}, {opens:?}, {dead:?}"))
            }
            let text = |at: &str, name: &str| pc.read(at).and_then(|n| n.text(name));
            let of_bin = text(&format!(r"{bin}\open\command"), "");
            if what.ends_with("has the bin")
                && !of_bin.as_ref().is_some_and(|l| l.contains("new.exe"))
            {
                wrong.push(format!("{what}, {after:?}: it lost it, {of_bin:?}"))
            }
            if what.ends_with("for This PC") {
                let means = text(&format!(r"Classes\{THIS_PC}\shell"), "");
                if means.as_deref() != Some("openinnew") {
                    wrong.push(format!("{what}, {after:?}: it means {means:?}"))
                }
            }
            if what.ends_with("that is there") {
                for at in [format!(r"{open}\command"), format!(r"{bin}\open\command")] {
                    let code = text(&at, "DelegateExecute");
                    if code.as_deref() != Some(LIVE) {
                        wrong.push(format!("{what}, {after:?}: {at} has {code:?}"))
                    }
                }
            }
            if what.starts_with("a new one takes") && opens != theirs {
                wrong.push(format!("{what}, {after:?}: it lost it, {opens:?}"))
            }
            if what.contains("chosen") && chosen.as_deref() != Some("openinnew") {
                wrong.push(format!(
                    "{what}, {after:?}: a double click means {chosen:?}"
                ))
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
/// `Give folders back.reg` as a person starts it, with Windows' own editor of
/// the registry, on the key of this test.
#[test]
fn c7_the_file_for_the_worst_day() {
    let pc = Pc::new();
    pc.rival();
    let sable = pc.exe();
    assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
    let file = sable.with_file_name("Give folders back.reg");
    let bytes = fs::read(&file).unwrap();
    let wide: Vec<u16> = bytes[2..]
        .chunks(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect();
    let text = String::from_utf16(&wide).unwrap();
    let own = format!(r"[-HKEY_CURRENT_USER\Software\SableTest\{}", pc.name);
    let other = format!(r"[HKEY_CURRENT_USER\Software\SableTest\{}", pc.name);
    // Nothing but this test's key is written by it.
    for line in text.lines().filter(|l| l.starts_with('[')) {
        assert!(line.starts_with(&own) || line.starts_with(&other), "{line}");
    }
    fs::remove_file(&sable).unwrap();
    let done = Command::new(r"C:\Windows\System32\reg.exe")
        .arg("import")
        .arg(&file)
        .creation_flags(0x0800_0000)
        .output()
        .unwrap();
    assert!(done.status.success(), "{done:?}");
    assert!(
        !pc.asks_a_sable() && dead(&pc).is_empty(),
        "{:?}",
        pc.texts("Classes")
    );
    assert!(pc.read(r"Sable\Before").is_none());
    // The program comes back, and takes nothing by itself.
    pc.put_sable(&sable);
    assert_eq!(pc.run(&sable, &["--take-folders", "again"]), DONE);
    assert!(!pc.asks_a_sable());
}
/// The uninstaller where the program was started by its short path when it
/// took folders.
#[test]
#[ignore = "Needs Inno Setup 6. Installs nothing"]
fn c8_the_uninstaller_and_another_path() {
    let pc = Pc::new();
    pc.rival();
    let before = pc.classes();
    let sable = pc.exe();
    let setup = Setup::new(&pc, "setup", "0, 0, 1, 0");
    let mut wrong = vec![];
    let junction = pc.folder.join("Other way");
    let made = Command::new("cmd")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(&junction)
        .arg(sable.parent().unwrap())
        .stdout(Stdio::null())
        .status();
    assert!(made.unwrap().success());
    for (what, way) in [
        ("the plain one", sable.clone()),
        (
            "other letters",
            PathBuf::from(sable.to_string_lossy().to_uppercase()),
        ),
        ("a junction", junction.join("sable.exe")),
        ("a short name", short(&sable)),
    ] {
        if what == "a short name" && way == sable {
            println!("{what}: this disk has none");
            continue;
        }
        assert_eq!(pc.run(&way, &["--take-folders"]), DONE);
        let good = setup.does(&pc, "give");
        let left = pc.asks_a_sable();
        println!("{what}: {good}, still asks for the program: {left}");
        if good && left {
            wrong.push(what);
        }
        pc.run(&way, &["--give-back"]);
        assert_eq!(pc.classes(), before);
    }
    fs::remove_dir(&junction).unwrap();
    assert!(
        wrong.is_empty(),
        "the uninstaller goes on and folders are dead: {wrong:?}"
    );
}
