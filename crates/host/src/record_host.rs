//! Parent-side orchestration for the isolated `--record-host` child process.
//!
//! Zero threads, D3D11 devices, or Media Foundation handles exist in the parent
//! shell process while idle or even while recording: the child owns the entire
//! encoder pipeline and exits cleanly when recording stops.

use super::*;
use artifacts::{Artifact, Kind as Made, Writer};
use capture::record::{RecordCmd, RecordEvent};
use std::{
    io::{BufRead, Write},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
};

static READER_THREADS: AtomicUsize = AtomicUsize::new(0);

/// Number of recorder IPC reader threads alive now (strictly 0 at rest).
pub fn active_readers() -> usize {
    READER_THREADS.load(Ordering::SeqCst)
}

struct RecordSession {
    child: Child,
    inbox: mpsc::Receiver<RecordEvent>,
    artifact_id: u64,
    dir: PathBuf,
    writer: Writer,
    started_at: f64,
    started: bool,
    /// None while recording, then the user's decision to save or discard.
    stop: Option<bool>,
}

#[derive(Default)]
pub struct Recorder {
    session: Option<RecordSession>,
    /// Videos may still be crossing volumes after the encoder finishes.
    pub saving: usize,
    pub last_saved_id: Option<u64>,
    pub last_error: Option<String>,
}

impl Recorder {
    pub fn is_active(&self) -> bool {
        self.session.is_some()
    }

    pub fn is_started(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.started)
    }

    pub fn is_stopping(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.stop.is_some())
    }

    pub fn elapsed(&self) -> f32 {
        self.session
            .as_ref()
            .map_or(0.0, |s| (now() - s.started_at).max(0.0) as f32)
    }

    fn send_cmd(&mut self, cmd: &RecordCmd) -> bool {
        let Some(stdin) = self.session.as_mut().and_then(|s| s.child.stdin.as_mut()) else {
            return false;
        };
        serde_json::to_string(cmd)
            .ok()
            .and_then(|line| {
                writeln!(stdin, "{line}")
                    .ok()
                    .and_then(|_| stdin.flush().ok())
            })
            .is_some()
    }
}

pub fn format_duration(dur_ms: u32) -> String {
    let secs = dur_ms.div_ceil(1000).max(1);
    format!("{}:{:02}", secs / 60, secs % 60)
}

fn stamp() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}.{:02}.{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

impl App {
    /// Start recording `area` (screen pixels) in an isolated `--record-host` child process.
    pub fn start_recording(&mut self, area: capture::Rect, audio: bool) -> AnyResult<()> {
        if self.recorder.is_active() {
            return Ok(());
        }
        let Some(writer) = self.bar.shelf.writer() else {
            self.notice("Couldn’t open the Shelf. Restart Sable and try again.");
            return Ok(());
        };
        let (artifact_id, dir) = writer.reserve()?;
        let out_path = dir.join("clip.mp4");
        let thumb_path = dir.join("thumb.png");
        if !files::allowed(&out_path) || !files::allowed(&thumb_path) {
            let _ = std::fs::remove_dir_all(&dir);
            return Err("Refused recording output path".into());
        }

        let mut child = Command::new(std::env::current_exe()?)
            .arg("--record-host")
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;

        let tid = unsafe { GetCurrentThreadId() };
        let stream = child.stdout.take().ok_or("Missing recorder stdout")?;
        let (tx, inbox) = mpsc::channel();
        struct Guard;
        impl Drop for Guard {
            fn drop(&mut self) {
                READER_THREADS.fetch_sub(1, Ordering::SeqCst);
            }
        }
        READER_THREADS.fetch_add(1, Ordering::SeqCst);
        let spawned = std::thread::Builder::new()
            .name("sable-record-ipc".into())
            .spawn(move || {
                let _guard = Guard;
                let notify = || unsafe {
                    let _ = PostThreadMessageW(tid, native::RECORD_EVENT, WPARAM(0), LPARAM(0));
                };
                for line in std::io::BufReader::new(stream)
                    .lines()
                    .map_while(std::result::Result::ok)
                {
                    if let Ok(ev) = serde_json::from_str::<RecordEvent>(&line) {
                        if tx.send(ev).is_err() {
                            return;
                        }
                        notify();
                    }
                }
                drop(tx);
                notify();
            });
        if spawned.is_err() {
            READER_THREADS.fetch_sub(1, Ordering::SeqCst);
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_dir_all(&dir);
            return Err("Could not spawn recorder IPC thread".into());
        }

        let started_at = now();
        self.recorder.last_saved_id = None;
        self.recorder.last_error = None;
        self.recorder.session = Some(RecordSession {
            child,
            inbox,
            artifact_id,
            dir,
            writer,
            started_at,
            started: false,
            stop: None,
        });

        let cmd = RecordCmd::Start {
            rect: [area.l, area.t, area.r, area.b],
            out_path,
            thumb_path: Some(thumb_path),
            fps: 30,
            audio,
            cursor: true,
        };
        if !self.recorder.send_cmd(&cmd) {
            self.abort_recording();
            self.notice("Couldn’t start recording. Try again.");
            return Ok(());
        }
        // A line round what is recorded, open until the first frame is in.
        if self.bar.writable {
            capture::rim::show(&self.renderer, area)
        }

        if !self.voice_engine.is_active() && self.listener().is_none() {
            // A Hub left open before the shortcut must not occupy the
            // recording controls' place for the whole clip.
            if self.island().state == State::Expanded && self.island().agents.approval.is_none() {
                self.island_state(State::Rest);
            }
            self.aim_notch();
        }
        self.recording_panel(None, None);
        Ok(())
    }

    /// Record the full monitor under the cursor (or stop if already recording).
    pub fn record_screen(&mut self) -> Result<()> {
        if self.recorder.is_active() {
            self.stop_recording(true);
            return Ok(());
        }
        self.clear_stage();
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
        }
        let screens = capture::frame::monitors();
        let Some(area) = capture::frame::monitor_at(&screens, p.x, p.y)
            .or(screens.first())
            .map(|m| m.rect)
        else {
            self.notice("No display found. Connect one and try again.");
            return Ok(());
        };
        if let Err(e) = self.start_recording(area, true) {
            eprintln!("Record screen: {e}");
            self.notice("Couldn’t start recording. Try again.");
        }
        Ok(())
    }

    /// Ask `--record-host` to finalize (`save = true`) or discard (`save = false`).
    pub fn stop_recording(&mut self, save: bool) {
        let Some(sess) = self.recorder.session.as_mut() else {
            return;
        };
        if sess.stop.is_some() {
            return;
        }
        sess.stop = Some(save);
        capture::rim::hide();
        let _ = self.recorder.send_cmd(&RecordCmd::Stop { save });
        if let Some(s) = self
            .listener()
            .filter(|&s| self.screens[s].island().recording_controls())
        {
            self.screens[s].island_mut().recording_saving = save;
            self.screens[s].notch_surface_mut().dirty = true;
        }
    }

    fn abort_recording(&mut self) {
        if let Some(mut s) = self.recorder.session.take() {
            let _ = s.child.kill();
            let _ = s.child.wait();
            let _ = std::fs::remove_dir_all(&s.dir);
        }
        self.clear_recording_notch();
    }

    fn clear_recording_notch(&mut self) {
        capture::rim::hide();
        for screen in &mut self.screens {
            if let Some((surface, island)) = &mut screen.notch {
                if island.recording_controls() {
                    island.set_recording_controls(false, 0.);
                    surface.dirty = true;
                } else if island.recording {
                    island.recording = false;
                    island.recording_saving = false;
                    surface.dirty = true;
                }
            }
        }
        for s in self.all_notches() {
            let _ = self.reveal(s);
        }
    }

    /// Drain events from `--record-host` and finalize `Kind::Clip` artifacts cleanly.
    pub fn record_messages(&mut self) {
        enum Outcome {
            Saved(PathBuf, u32, u32, u32, u64),
            Cancelled,
            Disconnected,
            Error(String),
        }
        let mut finished: Option<Outcome> = None;
        if let Some(session) = self.recorder.session.as_mut() {
            loop {
                match session.inbox.try_recv() {
                    Ok(RecordEvent::Started { .. }) => {
                        session.started = true;
                        session.started_at = now();
                        capture::rim::live(&self.renderer)
                    }
                    Ok(RecordEvent::Saved {
                        path,
                        w,
                        h,
                        dur_ms,
                        bytes,
                    }) => {
                        finished = Some(match session.stop {
                            Some(true) => Outcome::Saved(path, w, h, dur_ms, bytes),
                            Some(false) => Outcome::Cancelled,
                            None => Outcome::Disconnected,
                        });
                        break;
                    }
                    Ok(RecordEvent::Cancelled) => {
                        finished = Some(Outcome::Cancelled);
                        break;
                    }
                    Ok(RecordEvent::Error { message }) => {
                        finished = Some(Outcome::Error(message));
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        finished = Some(if session.stop == Some(false) {
                            Outcome::Cancelled
                        } else {
                            Outcome::Disconnected
                        });
                        break;
                    }
                }
            }
        }

        let Some(outcome) = finished else {
            return;
        };

        let Some(mut sess) = self.recorder.session.take() else {
            return;
        };
        drop(sess.child.stdin.take());
        // The terminal event is emitted after the MP4 writer releases the
        // file. Dropping a Windows process handle does not create a zombie.
        // Only the isolated resource proof needs to measure after exit.
        if !self.bar.writable {
            let _ = sess.child.wait();
        }
        self.clear_recording_notch();

        match outcome {
            Outcome::Saved(path, w, h, dur_ms, bytes) => {
                self.recorder.saving += 1;
                let artifact = Artifact {
                    id: sess.artifact_id,
                    kind: Made::Clip,
                    at: artifacts::now_ms(),
                    title: format!("Recording {}", stamp()).into(),
                    text: "".into(),
                    file: Some(path),
                    w,
                    h,
                    dur_ms,
                    parent: None,
                    pinned: false,
                    source_key: None,
                    carry: None,
                };
                if let Some(custom) = self.capture_save_preference() {
                    let (writer, clip) = (sess.writer.clone(), artifact.clone());
                    if !self.bar.shelf.try_spawn(move |tx| {
                        let saved = capture_storage::recording(&writer, clip, bytes, Some(&custom));
                        let _ = tx.send(shelf::Ready::Recorded(saved));
                    }) {
                        // The child has already done all the encoding. Even if
                        // no worker can start, index its file where it stands.
                        let mut saved =
                            capture_storage::recording(&sess.writer, artifact, bytes, None);
                        if let Some(saved) = &mut saved {
                            saved.fallback = true;
                        }
                        self.recording_saved(saved);
                    }
                } else {
                    self.recording_saved(capture_storage::recording(
                        &sess.writer,
                        artifact,
                        bytes,
                        None,
                    ));
                }
            }
            Outcome::Disconnected => {
                // No acknowledgement. A completed file may still be in
                // staging, so never run the destructive discard path here.
                let msg = if sess.stop == Some(true) {
                    "Couldn’t finish saving the recording. The recorder closed unexpectedly."
                } else {
                    "Recording stopped unexpectedly and couldn’t be saved."
                };
                self.recorder.last_error = Some(msg.into());
                self.notice(msg);
            }
            Outcome::Cancelled => {
                let _ = std::fs::remove_dir_all(&sess.dir);
                self.notice("Recording discarded");
            }
            Outcome::Error(msg) => {
                let _ = std::fs::remove_dir_all(&sess.dir);
                self.recorder.last_error = Some(msg.clone());
                self.notice(msg);
            }
        }
        self.trim_at = Some(now() + 2.0);
    }

    pub fn recording_saved(&mut self, saved: Option<capture_storage::Saved>) {
        self.recorder.saving = self.recorder.saving.saturating_sub(1);
        if let Some(saved) = saved {
            let (id, dur_ms) = (saved.artifact.id, saved.artifact.dur_ms);
            if let Some(store) = &mut self.bar.shelf.store {
                store.insert(saved.artifact);
            }
            self.recorder.last_saved_id = Some(id);
            self.shelf_changed();
            if saved.fallback {
                self.notice(capture_storage::FALLBACK);
            } else {
                self.notice(format!("Saved recording {}", format_duration(dur_ms)));
            }
        } else {
            // Never discard completed footage because its index write failed.
            self.recorder.last_error = Some("Could not index recording".into());
            self.notice("Couldn’t save the recording. Check your free disk space.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loss_of_recorder_is_not_a_discard_request() {
        let _com = events::Apartment::enter();
        let mut app = App::new(false).unwrap();
        let scratch = crate::files_window::stage::Scratch::new("record-exit");
        let writer = artifacts::Store::open(&scratch.0, storage::save)
            .unwrap()
            .writer();
        for stop in [None, Some(true), Some(false)] {
            let (artifact_id, dir) = writer.reserve().unwrap();
            let file = dir.join("clip.mp4");
            std::fs::write(&file, b"staged").unwrap();
            let child = Command::new("cmd")
                .args(["/c", "exit"])
                .creation_flags(CREATE_NO_WINDOW.0)
                .spawn()
                .unwrap();
            let (send, inbox) = mpsc::channel();
            app.recorder.last_error = None;
            app.recorder.session = Some(RecordSession {
                child,
                inbox,
                artifact_id,
                dir,
                writer: writer.clone(),
                started_at: now(),
                started: true,
                stop,
            });
            drop(send);
            app.record_messages();
            assert!(!app.recorder.is_active());
            assert_eq!(file.is_file(), stop != Some(false));
            assert_eq!(app.recorder.last_error.is_some(), stop != Some(false));
        }
    }
    #[test]
    fn duration_formatting_and_idle_recorder_state() {
        assert_eq!(format_duration(0), "0:01");
        assert_eq!(format_duration(1400), "0:02");
        assert_eq!(format_duration(14_000), "0:14");
        assert_eq!(format_duration(65_000), "1:05");
        let rec = Recorder::default();
        assert!(!rec.is_active());
        assert!(!rec.is_started());
        assert_eq!(active_readers(), 0);
    }
}
