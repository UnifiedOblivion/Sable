//! Explorer's list for Quick access has one lock for the whole PC: ten places
//! for readers, and whoever renames a file through Windows waits until all of
//! them are free. Windows gives back no place of a reader that was ended by
//! force, for as long as anybody has the lock open. Then every rename in every
//! program of this PC waits half a minute.
//!
//! So nobody who may be ended by force may read that list.
use super::{
    super::{end, keeper::begin, talk::Say},
    *,
};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use windows::{
    core::w,
    Win32::{Security::SECURITY_ATTRIBUTES, System::Threading::*},
};

/// How many places there are.
const ALL: u32 = 10;
#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySemaphore(of: HANDLE, what: i32, to: *mut [u32; 2], size: u32, n: *mut u32) -> i32;
}
/// The lock, open for as long as this lives. It takes no place. A place that
/// is lost stays so until this goes, so nobody keeps it for long.
struct Lock(HANDLE);
impl Lock {
    fn open() -> Self {
        // As Windows makes it, for it is there only while somebody has it.
        let name = w!("Local\\f01b4d95cf55d32a.automaticDestinations-ms");
        let all = ALL as i32;
        let none = None::<*const SECURITY_ATTRIBUTES>;
        Self(unsafe { CreateSemaphoreW(none, all, all, name) }.unwrap())
    }
    /// The lock with nobody in it. One that has lost a place already says
    /// nothing about a guest, and no guest is started beside it. It is let go
    /// between two looks, for it is made anew only once nobody has it.
    fn whole() -> Self {
        let from = Instant::now();
        loop {
            let lock = Self::open();
            let free = lock.free();
            if free == ALL {
                return lock;
            }
            drop(lock);
            assert!(
                from.elapsed() < Duration::from_secs(60),
                "only {free} places were free before any guest was there"
            );
            std::thread::sleep(Duration::from_millis(20))
        }
    }
    fn free(&self) -> u32 {
        let mut to = [0; 2];
        let told = unsafe { NtQuerySemaphore(self.0, 0, &mut to, 8, std::ptr::null_mut()) };
        assert_eq!((told, to[1]), (0, ALL), "another lock than this knows");
        to[0]
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
/// What `work` gives, and for how long a reader had a place meanwhile. A
/// writer has all ten, for less than a hundredth of a second.
fn read_during<T>(work: impl FnOnce() -> T) -> (T, Duration) {
    let (over, micros) = (AtomicBool::new(false), AtomicU32::new(0));
    let out = std::thread::scope(|s| {
        s.spawn(|| {
            let lock = Lock::open();
            let mut last = Instant::now();
            while !over.load(Relaxed) {
                let took = last.elapsed();
                last = Instant::now();
                if (1..ALL).contains(&lock.free()) {
                    micros.fetch_add(took.as_micros() as u32, Relaxed);
                }
                std::thread::sleep(Duration::from_micros(200))
            }
        });
        let out = work();
        over.store(true, Relaxed);
        out
    });
    (out, Duration::from_micros(micros.into_inner().into()))
}

/// A hundred of them, each with its first moment in which Windows sets itself
/// up. Half are asked to go, and half do not hear that and are ended.
#[test]
fn a_hundred_guests_leave_every_place_free() {
    let _desk = Desk::new();
    let round = |n: u32| {
        let before = running();
        let born = Instant::now();
        let begin = |i| begin(&start(), &format!("place-{n}-{i}")).unwrap();
        let all: Vec<_> = (0..5).map(begin).collect();
        // With this it makes itself ready for a menu.
        let rules = Say::Rules {
            left: vec![],
            alone: false,
        };
        let rules = rules.frame(0).unwrap();
        for (_, pipe) in &all {
            pipe.write(&rules, Instant::now() + Duration::from_secs(5))
                .unwrap()
        }
        std::thread::sleep(Duration::from_millis(50 * u64::from(n)));
        for (process, pipe) in all {
            if n.is_multiple_of(2) {
                // It has nobody who tells it, for this end stays open.
                end::see_to(&process, born);
                std::mem::forget(pipe)
            }
        }
        let until = Instant::now() + Duration::from_secs(8);
        while running().iter().any(|p| !before.contains(p)) {
            assert!(Instant::now() < until, "they are still there");
            std::thread::sleep(Duration::from_millis(10))
        }
        assert!(born.elapsed() > Duration::from_millis(900), "too early")
    };
    for n in 0..20 {
        // Not longer than for one round, or what is lost holds up everybody.
        let lock = Lock::whole();
        round(n);
        // Somebody else may be reading just now.
        let until = Instant::now() + Duration::from_secs(2);
        while lock.free() < ALL && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(1))
        }
        let free = lock.free();
        drop(lock);
        assert_eq!(free, ALL, "a place was lost in round {n}")
    }
}
/// Prints for how long each errand of a guest has a place.
#[test]
#[ignore = "Prints. Run by name, with --nocapture"]
fn who_reads_the_list() {
    let s = Stage::new(&[GOOD]);
    let folder = s.dir.join("Folder");
    std::fs::create_dir(&folder).unwrap();
    let quiet = read_during(|| std::thread::sleep(Duration::from_secs(1))).1;
    println!("nobody: {quiet:?}");
    let ready = read_during(|| {
        s.guest.wanted();
        std::thread::sleep(Duration::from_millis(2500))
    });
    println!("ready for a menu: {:?}", ready.1);
    for (what, on) in [
        ("a folder", Target::one(&folder, true)),
        ("empty space", Target::Space(folder.clone())),
        ("a drive", Target::one(Path::new(r"C:\"), true)),
        ("a file", s.files(1)),
    ] {
        println!("{what}: {:?}", read_during(|| s.ask(on.clone())).1);
        let whole = read_during(|| {
            s.guest.whole(None, on, whole::LOOK);
            whole::there(&s, || {
                let menu = whole::Popup::wait();
                std::thread::sleep(Duration::from_millis(200));
                menu.press(windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE);
                whole::gone()
            })
        });
        println!("{what}, Windows' whole menu: {:?}", whole.1);
    }
    let read = read_during(platform_win::listing::quick).1;
    println!("Files reads the list: {read:?}")
}
