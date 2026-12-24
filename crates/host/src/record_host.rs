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
    stopping: bool,
}

#[derive(Default)]
pub struct Recorder {
    session: Option<RecordSession>,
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
        if self.voice_engine.is_active() {
            self.cancel_voice();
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
            stopping: false,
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

        self.aim_notch();
        self.voice_start = started_at;
        let island = self.island_mut();
        island.recording = true;
        island.recording_saving = false;
        island.live_preview = None;
        island.elapsed = 0.0;
        self.island_state(State::Active);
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
        if sess.stopping {
            return;
        }
        sess.stopping = true;
        capture::rim::hide();
        let _ = self.recorder.send_cmd(&RecordCmd::Stop { save });
        if let Some((surface, island)) = self.screens[self.notch_at].notch.as_mut() {
            if island.recording {
                island.recording_saving = save;
                surface.dirty = true;
            }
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
                if island.recording {
                    island.recording = false;
                    island.recording_saving = false;
                    if island.state == State::Active {
                        island.hover.target = None;
                        island.state = State::Rest;
                    }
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
            Saved(PathBuf, u32, u32, u32),
            Cancelled,
            Error(String),
        }
        let mut finished: Option<Outcome> = None;
        if let Some(session) = self.recorder.session.as_mut() {
            loop {
                match session.inbox.try_recv() {
                    Ok(RecordEvent::Started { .. }) => {
                        session.started = true;
                        session.started_at = now();
                        self.voice_start = session.started_at;
                        capture::rim::live(&self.renderer)
                    }
                    Ok(RecordEvent::Saved {
                        path, w, h, dur_ms, ..
                    }) => {
                        finished = Some(Outcome::Saved(path, w, h, dur_ms));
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
                        finished = Some(Outcome::Cancelled);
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
        let _ = sess.child.wait();
        self.clear_recording_notch();

        match outcome {
            Outcome::Saved(path, w, h, dur_ms) => {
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
                if sess.writer.commit(&artifact).is_ok() {
                    let id = artifact.id;
                    if let Some(store) = &mut self.bar.shelf.store {
                        store.insert(artifact);
                    }
                    self.recorder.last_saved_id = Some(id);
                    self.shelf_changed();
                    self.notice(format!("Saved recording {}", format_duration(dur_ms)));
                } else {
                    let _ = std::fs::remove_dir_all(&sess.dir);
                    self.recorder.last_error = Some("Could not index recording".into());
                    self.notice("Couldn’t save the recording. Check your free disk space.");
                }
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
