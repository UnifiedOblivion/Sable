//! Whoever changes files makes way for a new version.
//!
//! The one process that does that stops at its next safe place. What it was
//! doing stays on record, and the new version goes on with it. Until the
//! program is replaced its lock is held here, so that no other such process
//! starts. A window of Files whose job has stopped leaves some seconds for
//! that, and any other one asks for such a process at once.
use fileops::{
    guard::Will,
    sys::Sys,
    work::{self, Lock},
};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering::SeqCst},
    time::Duration,
};

/// It is waited this long before the person hears what for.
const SOON: Duration = Duration::from_millis(500);
/// So often the lock is tried where nobody seems to have it.
const TRIES: u32 = 100;

/// Nobody changes files, and nobody will while this is held.
pub struct Free(#[allow(dead_code)] Lock);

/// Blocks until nobody changes files. `waits` is called once when that takes
/// longer than a moment. None when it was stopped before that, and where the
/// lock cannot be had although nobody seems to have it.
pub fn clear(sys: &dyn Sys, home: &Path, stop: &AtomicBool, waits: impl FnOnce()) -> Option<Free> {
    let (mut waits, mut tries) = (Some(waits), 0);
    // Whoever changes files for the first time makes this folder, and that may
    // be just now. The lock lies in it, so it has to be there before.
    let may = |above| sys.folder(above, Will::Change).is_ok();
    if !home.exists() && home.parent().is_some_and(may) {
        let _ = std::fs::create_dir(home);
    }
    while !stop.load(SeqCst) {
        if !work::make_way(home, SOON) {
            if let Some(waits) = waits.take() {
                waits()
            }
            continue;
        }
        if let Some(lock) = work::lock(sys, home) {
            return Some(Free(lock));
        }
        // Another one may have come up in between. Without the lock nothing
        // keeps the next one out, so the old version stays.
        tries += 1;
        if tries > TRIES {
            break;
        }
        std::thread::sleep(Duration::from_millis(20))
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::jobs::{room::Room, Ask, Job, Jobs, State};
    use fileops::{guard::Guard, Real};
    use std::{sync::Arc, time::Instant};

    fn sys(room: &Room) -> Real {
        Real::new(Guard::only(&room.at("")).unwrap())
    }

    /// There is no worker yet. A read-only lock file can be opened for the
    /// test that nobody is there, but not to keep the next worker out.
    #[test]
    fn an_update_that_got_the_turn_keeps_it() {
        let room = Room::new("way-lock");
        let path = room.file("home/worker.lock", "");
        let original = std::fs::metadata(&path).unwrap().permissions();
        let mut read_only = original.clone();
        read_only.set_readonly(true);
        std::fs::set_permissions(&path, read_only).unwrap();
        let free = clear(&sys(&room), &room.home(), &false.into(), || {});
        std::fs::set_permissions(&path, original).unwrap();
        let worker = work::lock(&sys(&room), &room.home());
        let both = free.is_some() && worker.is_some();
        drop((free, worker));
        room.end();
        assert!(!both, "a worker got the lock while the update had the turn");
    }
    /// Then the old version stays, and the person hears why.
    #[test]
    fn an_update_without_the_turn_says_why() {
        use windows::Win32::System::Com::*;
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() }
        let room = Room::new("way-says");
        let path = room.file("home/worker.lock", "");
        let original = std::fs::metadata(&path).unwrap().permissions();
        let mut read_only = original.clone();
        read_only.set_readonly(true);
        std::fs::set_permissions(&path, read_only).unwrap();
        let mut app = crate::App::new(false).unwrap();
        app.updates.make_way(sys(&room), room.home());
        let end = Instant::now() + Duration::from_secs(30);
        while app.updates.rx.is_some() && Instant::now() < end {
            app.update_ready();
            std::thread::sleep(Duration::from_millis(5))
        }
        let state = app.updates.state();
        drop(app);
        unsafe { CoUninitialize() }
        std::fs::set_permissions(&path, original).unwrap();
        room.end();
        assert!(state["busy"] == false && state["waits"] == false);
        assert_eq!(state["error"], crate::updates::NO_TURN);
    }
    /// Nobody has changed files here so far, so there is no folder for the
    /// lock. The first who does may come up at any moment all the same.
    #[test]
    fn a_folder_that_is_missing_does_not_lead_past_the_lock() {
        use windows::Win32::System::Com::*;
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() }
        let room = Room::new("way-none");
        let data = room.folder("data");
        let home = work::home(&data);
        let mut app = crate::App::new(false).unwrap();
        // There is no release to them, so nothing is ever put in place.
        app.updates.bytes = Some(vec![]);
        app.install_update(sys(&room), Some(data));
        let asks = app.updates.rx.is_some();
        let end = Instant::now() + Duration::from_secs(30);
        while app.updates.rx.is_some() && Instant::now() < end {
            app.update_ready();
            std::thread::sleep(Duration::from_millis(5))
        }
        let state = app.updates.state();
        drop(app);
        unsafe { CoUninitialize() }
        let _ = std::fs::remove_dir_all(&home);
        let free = clear(&sys(&room), &home, &false.into(), || {});
        std::fs::create_dir_all(&home).unwrap();
        let second = work::lock(&sys(&room), &home);
        let alone = free.is_some() && second.is_none();
        drop((free, second));
        room.end();
        assert!(asks, "it went on without asking for the turn");
        assert!(state["error"].is_null(), "{state}");
        assert!(alone)
    }

    /// More than are copied side by side.
    const MANY: usize = 40;
    /// Files that are each a step of their own, on their way.
    fn copying(room: &Arc<Room>, slow: u32) -> (Jobs, u128) {
        let text = "x".repeat((1 << 20) + 1);
        let file = |n| room.file(&format!("a/{n}.txt"), &text);
        let files = (0..MANY).map(file).collect();
        room.rules.slow.store(slow, SeqCst);
        let mut jobs = Jobs::new(&room.home(), room.start(), || {});
        let n = jobs.ask(Ask::Copy(files, room.folder("b"), false));
        until(&mut jobs, n, |j| matches!(j.state, State::Works(_)));
        (jobs, n)
    }
    fn until(jobs: &mut Jobs, n: u128, is: impl Fn(&Job) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !jobs.board.job(n).is_some_and(&is) {
            jobs.take_up(crate::now());
            assert!(
                Instant::now() < end,
                "{:?}",
                jobs.board.job(n).unwrap().state
            );
            std::thread::sleep(Duration::from_millis(5))
        }
    }
    /// A job stops in the middle. Nobody goes on with it while the program is
    /// replaced, and then it comes to its end by itself. That takes one more
    /// worker and no other.
    #[test]
    fn a_job_stops_and_goes_on_later() {
        let room = Room::new("way");
        let (mut jobs, n) = copying(&room, 120);
        let free = clear(&sys(&room), &room.home(), &false.into(), || {}).unwrap();
        assert!(fileops::journal::has_open_jobs(&room.home()));
        let there = room.names("b");
        assert!(there.len() < MANY, "{there:?}");
        room.rules.slow.store(0, SeqCst);
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(room.names("b"), there);
        assert_eq!(room.rules.started.load(SeqCst), 1);
        drop(free);
        jobs.join();
        until(&mut jobs, n, Job::is_over);
        assert_eq!(room.rules.started.load(SeqCst), 2);
        assert!(!jobs.board.job(n).unwrap().has_trouble());
        assert_eq!(room.names("b").len(), MANY);
        drop(jobs);
        room.end()
    }
    /// The next safe place is far. The person hears that, and can go on with
    /// the old version. The job goes on in any case.
    #[test]
    fn it_is_said_what_is_waited_for() {
        use windows::Win32::System::Com::*;
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() }
        let room = Room::new("waits");
        room.rules.firm.store(true, SeqCst);
        let (mut jobs, n) = copying(&room, 3000);
        let mut app = crate::App::new(false).unwrap();
        app.updates.make_way(sys(&room), room.home());
        let mut goes = |what: &str, is: fn(&crate::updates::Updates) -> bool| {
            let end = Instant::now() + Duration::from_secs(20);
            while !is(&app.updates) {
                assert!(Instant::now() < end, "{what}");
                app.update_ready();
                std::thread::sleep(Duration::from_millis(5))
            }
            app.update_action("stay")
        };
        goes("it waits", |u| u.state()["waits"] == true);
        goes("it was stopped", |u| u.rx.is_none());
        let state = app.updates.state();
        assert!(state["waits"] == false && state["busy"] == false && state["error"].is_null());
        drop(app);
        unsafe { CoUninitialize() }
        room.rules.slow.store(0, SeqCst);
        jobs.join();
        until(&mut jobs, n, Job::is_over);
        assert_eq!(room.names("b").len(), MANY);
        // With nobody at work there is nothing to wait for.
        drop(jobs);
        room.is_quiet();
        let begun = Instant::now();
        let never = || panic!("nobody is at work");
        assert!(clear(&sys(&room), &room.home(), &false.into(), never).is_some());
        assert!(begun.elapsed() < Duration::from_millis(200));
        room.end()
    }
}
