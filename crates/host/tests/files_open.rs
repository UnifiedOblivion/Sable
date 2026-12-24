//! `sable.exe --open` as Windows starts it, beside a Sable that runs, one that
//! hangs, and none. The programs are the real ones, in a folder of the test's
//! own, and nothing is opened: a debug build writes down what it would open.
//! Any other build would open it, so there these tests are not there.
#![cfg(debug_assertions)]
#[allow(dead_code)]
#[path = "../src/files/ask.rs"]
mod ask;
#[allow(dead_code)]
#[path = "../src/files/serve.rs"]
mod serve;
use ask::Ask;
use std::{
    fs,
    io::{BufRead, BufReader, Read},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Arc,
    time::{Duration, Instant},
};

const HOW: &str = "SABLE_TEST_SERVES";
/// The Sable that runs, in a process of its own. It ends when the test does.
#[test]
#[ignore = "Started by the other tests here"]
fn the_sable_that_runs() {
    let Ok(how) = std::env::var(HOW) else { return };
    let name = serve::name().unwrap();
    let _serving = if how == "hangs" {
        let end = platform_win::pipe::End::new().unwrap();
        Err(platform_win::pipe::Server::new(&name, end).unwrap())
    } else {
        let show: serve::Show = Arc::new(|ask, _| {
            println!("shown {ask:?}");
            Some(7)
        });
        Ok(serve::Serving::start(name.clone(), show).unwrap())
    };
    println!("ready");
    let _ = std::io::stdin().read(&mut [0]);
}

/// A folder with the program that Windows starts and the one that runs. They
/// believe each other for lying side by side.
struct Folder(PathBuf);
impl Folder {
    fn new() -> Self {
        let id = platform_win::agents::unique().unwrap();
        let dir = std::env::temp_dir().join(format!("sable-open-{id}"));
        fs::create_dir(&dir).unwrap();
        let me = std::env::current_exe().unwrap();
        for (from, to) in [
            (Path::new(env!("CARGO_BIN_EXE_sable")), "sable.exe"),
            (&me, "sable.previous-test.exe"),
        ] {
            let to = dir.join(to);
            if fs::hard_link(from, &to).is_err() {
                fs::copy(from, &to).unwrap();
            }
        }
        Self(dir)
    }
    fn runs(&self, how: &str) -> Running {
        let mut child = Command::new(self.0.join("sable.previous-test.exe"))
            .args(["the_sable_that_runs", "--exact", "--ignored", "--nocapture"])
            .env(HOW, how)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut says = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        while !line.contains("ready") {
            line.clear();
            assert_ne!(says.read_line(&mut line).unwrap(), 0, "it did not start");
        }
        Running(child, says)
    }
    /// Start it with this on its command line, as Windows would. Returns what
    /// it wrote down itself, and how long it took.
    fn open(&self, what: &str, shows: bool) -> (Vec<String>, Duration) {
        let id = platform_win::agents::unique().unwrap();
        let seen = self.0.join(format!("{id}.txt"));
        let mut open = Command::new(self.0.join("sable.exe"));
        open.raw_arg(format!("--open \"{what}\""))
            .env("SABLE_FILES_SEEN", &seen);
        if shows {
            open.env("SABLE_FILES_SHOWS", "1");
        }
        let from = Instant::now();
        assert!(open.status().unwrap().success());
        let took = from.elapsed();
        let lines = fs::read_to_string(&seen).unwrap_or_default();
        (lines.lines().map(String::from).collect(), took)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        // A program that has just ended can be held for a moment longer.
        for _ in 0..50 {
            if fs::remove_dir_all(&self.0).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100))
        }
    }
}
struct Running(Child, BufReader<std::process::ChildStdout>);
impl Running {
    /// What it has shown, once it has ended.
    fn end(mut self) -> Vec<String> {
        drop(self.0.stdin.take());
        let mut all = String::new();
        self.1.read_to_string(&mut all).unwrap();
        assert!(self.0.wait().unwrap().success());
        let shown = all.lines().filter_map(|l| l.strip_prefix("shown "));
        shown.map(String::from).collect()
    }
}

#[test]
fn the_sable_that_runs_gets_every_folder() {
    let folder = Folder::new();
    let runs = folder.runs("shows");
    let work = folder.0.join("Pläne 日本語 & 100%");
    fs::create_dir(&work).unwrap();
    let mut took = vec![];
    for what in [work.to_str().unwrap(), r"C:\", r#"C:""#, ""] {
        let (lines, time) = folder.open(what, false);
        assert_eq!(lines, [""; 0], "{what}");
        took.push(time)
    }
    // Twenty at once.
    std::thread::scope(|threads| {
        for i in 0..20 {
            let (folder, what) = (&folder, format!(r"\\nas\films\{i}"));
            threads.spawn(move || folder.open(&what, false));
        }
    });
    // One after the other, to say how long one takes.
    took.extend((0..12).map(|_| folder.open(r"C:\", false).1));
    took.sort();
    let shown = runs.end();
    let first = [
        Ask::Folder(work),
        Ask::Folder(r"C:\".into()),
        Ask::Folder(r"C:\".into()),
        Ask::Home,
    ];
    assert_eq!(shown[..4], first.map(|ask| format!("{ask:?}")));
    for i in 0..20 {
        let ask = Ask::Folder(format!(r"\\nas\films\{i}").into());
        let count = shown.iter().filter(|s| **s == format!("{ask:?}")).count();
        assert_eq!(count, 1, "{i}");
    }
    println!(
        "from the start of the program to its end: median {:?}, {:?} to {:?}",
        took[took.len() / 2],
        took[0],
        took[took.len() - 1]
    );
}
#[test]
fn a_folder_opens_without_a_sable_and_with_one_that_hangs() {
    let folder = Folder::new();
    let ask = r#"Folder("C:\\")"#;
    let (alone, explorer) = (format!("alone {ask}"), format!("explorer {ask}"));
    assert_eq!(folder.open(r"C:\", true).0, [&*alone]);
    assert_eq!(folder.open(r"C:\", false).0, [&*alone, &*explorer]);
    // Only Explorer has this, so nobody else is asked.
    let fonts = folder.open("shell:Fonts", true).0;
    assert_eq!(fonts, [r#"explorer Text("shell:Fonts")"#]);
    let runs = folder.runs("hangs");
    let (lines, took) = folder.open(r"C:\", true);
    assert_eq!(lines, [explorer]);
    // A second for the answer, and the start of a program on a busy PC.
    assert!(took < Duration::from_secs(3), "{took:?}");
    println!("with a Sable that hangs: {took:?}");
    assert_eq!(runs.end(), [""; 0]);
}

#[path = "proof_c/open.rs"]
mod proof_c;
