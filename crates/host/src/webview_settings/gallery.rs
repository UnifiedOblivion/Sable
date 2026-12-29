//! A Settings page owns one worker, with only the paths for the rows shown.
//! Images never pass through the render loop. Only the native directory
//! picker can choose a path, and the web page addresses files by id.
use super::{json, App, Deserialize, Serialize, Value};
use crate::{capture_poster, capture_storage, editor_host, native};
use artifacts::{Artifact, Kind, Writer};
use platform_win::{apart, files, folders, listing, pictures, shell, Apartment};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::PostThreadMessageW,
};

const FAILED: &str = "Couldn’t load captures";
const MISSING: &str = "This file was moved, renamed, or deleted.";
const BAD_FOLDER: &str =
    "Sable couldn’t use this folder. Check that the drive is connected and writable.";
const PROTECTED: &str = "Sable leaves this drive alone. Choose a folder on another drive.";

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, Copy)]
pub(super) enum Filter {
    All,
    Shot,
    Clip,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub(super) enum Action {
    Thumb,
    Preview,
    Open,
    Reveal,
    Folder,
    Choose,
    Reset,
}

pub(super) enum Job {
    List {
        kind: Filter,
        since: u64,
        limit: usize,
        request: u64,
    },
    Item {
        action: Action,
        id: String,
    },
    Destination(Option<PathBuf>),
}

fn reply(action: Action, id: &str) -> Value {
    json!({"type":"capture", "action":action, "id":id})
}
fn list(request: u64, folder: &str) -> Value {
    json!({"type":"captures", "request":request, "folder":folder, "custom":!folder.is_empty(), "rows":[], "total":0})
}
impl Job {
    fn error(&self, folder: &str) -> Value {
        let mut value = match self {
            Self::List { request, .. } => list(*request, folder),
            Self::Item { action, id } => reply(*action, id),
            Self::Destination(path) => reply(destination_action(path.as_deref()), ""),
        };
        value["error"] = FAILED.into();
        value
    }
}

fn destination_action(path: Option<&Path>) -> Action {
    if path.is_some_and(|p| p.as_os_str().is_empty()) {
        Action::Reset
    } else {
        Action::Choose
    }
}

pub(super) struct Worker {
    send: mpsc::SyncSender<Job>,
    thumbnails: mpsc::SyncSender<String>,
    destination: mpsc::Receiver<(String, Value)>,
    active: Arc<AtomicBool>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
    }
}

fn deliver(outbox: &mpsc::Sender<Vec<u8>>, result: &Value) -> bool {
    let Ok(mut bytes) = serde_json::to_vec(result) else {
        return false;
    };
    bytes.push(b'\n');
    outbox.send(bytes).is_ok()
}

impl Worker {
    fn start(writer: Writer, mut custom: String, outbox: mpsc::Sender<Vec<u8>>) -> Option<Self> {
        let (send, jobs) = mpsc::sync_channel(16);
        let (set, destination) = mpsc::channel();
        let thread = unsafe { GetCurrentThreadId() };
        let active = Arc::new(AtomicBool::new(true));
        let page = Arc::new(Page {
            writer,
            visible: Mutex::default(),
        });
        // Film posters can take a while. They never queue ahead of an
        // explicit click, a folder change or a new set of filters.
        let (thumbnails, requests) = mpsc::sync_channel::<String>(16);
        let (thumbs, on, output) = (page.clone(), active.clone(), outbox.clone());
        std::thread::Builder::new()
            .name("capture thumbnails".into())
            .spawn(move || {
                let go = || on.load(Ordering::Acquire);
                while let Ok(id) = requests.recv() {
                    if !go() {
                        break;
                    }
                    let result = thumbs.item(Action::Thumb, &id, &go);
                    if !go() || !deliver(&output, &result) {
                        break;
                    }
                }
            })
            .ok()?;
        let alive = active.clone();
        let process = move || {
            let go = || alive.load(Ordering::Acquire);
            while let Ok(job) = jobs.recv() {
                if !go() {
                    break;
                }
                let result = match job {
                    Job::List {
                        kind,
                        since,
                        limit,
                        request,
                    } => {
                        let mut value = list(request, &custom);
                        folder_info(&mut value, &custom);
                        match page.writer.captures() {
                            Ok(rows) => page.fill(&mut value, rows, kind, since, limit),
                            Err(_) => {
                                page.visible.lock().unwrap().clear();
                                value["error"] = FAILED.into();
                            }
                        }
                        value
                    }
                    Job::Item {
                        action: Action::Folder,
                        ..
                    } => {
                        let mut value = reply(Action::Folder, "");
                        if !capture_storage::folder(&custom)
                            .is_some_and(|p| capture_storage::usable(&p) && folders::open(&p))
                        {
                            value["error"] =
                                "Couldn’t open the save folder. It may have been moved or removed."
                                    .into();
                        }
                        value
                    }
                    Job::Item { action, id } => page.item(action, &id, &go),
                    Job::Destination(path) => {
                        let mut value = reply(destination_action(path.as_deref()), "");
                        if let Some(path) = path {
                            let choice = path.to_str().filter(|s| {
                                capture_storage::folder(s)
                                    .is_some_and(|p| capture_storage::usable(&p))
                            });
                            if let Some(choice) = choice {
                                // Later jobs follow this choice immediately. The
                                // shell acknowledges it after saving preferences.
                                custom = choice.to_owned();
                                folder_info(&mut value, &custom);
                                if !go() || set.send((custom.clone(), value)).is_err() {
                                    break;
                                }
                                unsafe {
                                    let _ = PostThreadMessageW(
                                        thread,
                                        native::WEB_MESSAGE,
                                        WPARAM(0),
                                        LPARAM(0),
                                    );
                                }
                                continue;
                            }
                            value["error"] = if apart::holds(&path) {
                                PROTECTED
                            } else {
                                BAD_FOLDER
                            }
                            .into();
                        }
                        value
                    }
                };
                if !go() || !deliver(&outbox, &result) {
                    break;
                }
            }
        };
        std::thread::Builder::new()
            .name("capture gallery".into())
            .spawn(process)
            .ok()?;
        Some(Self {
            send,
            thumbnails,
            destination,
            active,
        })
    }

    fn submit(&self, job: Job) -> Result<(), mpsc::TrySendError<Job>> {
        if let Job::Item {
            action: Action::Thumb,
            id,
        } = job
        {
            let thumb = |id| Job::Item {
                action: Action::Thumb,
                id,
            };
            self.thumbnails.try_send(id).map_err(|error| match error {
                mpsc::TrySendError::Full(id) => mpsc::TrySendError::Full(thumb(id)),
                mpsc::TrySendError::Disconnected(id) => mpsc::TrySendError::Disconnected(thumb(id)),
            })
        } else {
            self.send.try_send(job)
        }
    }
}

fn folder_info(value: &mut Value, custom: &str) {
    value["custom"] = (!custom.is_empty()).into();
    value["folder"] = capture_storage::folder(custom)
        .and_then(|p| p.into_os_string().into_string().ok())
        .unwrap_or_else(|| custom.to_owned())
        .into();
}

struct Page {
    writer: Writer,
    visible: Mutex<HashMap<u64, (Kind, PathBuf)>>,
}
impl Page {
    fn fill(
        &self,
        value: &mut Value,
        mut rows: Vec<Artifact>,
        kind: Filter,
        since: u64,
        limit: usize,
    ) {
        rows.retain(|a| {
            a.at >= since
                && matches!(
                    (a.kind, kind),
                    (Kind::Shot, Filter::All | Filter::Shot)
                        | (Kind::Clip, Filter::All | Filter::Clip)
                )
                && a.file
                    .as_deref()
                    .is_some_and(|file| files::allowed(file) && format_matches(a.kind, file))
        });
        rows.sort_unstable_by_key(|a| std::cmp::Reverse((a.at, a.id)));
        value["total"] = rows.len().into();
        let mut visible = HashMap::new();
        value["rows"] = Value::Array(
            rows.into_iter()
                .take(limit.clamp(1, 5000))
                .filter_map(|a| {
                    visible.insert(a.id, (a.kind, a.file?));
                    Some(
                        json!({"id":a.id.to_string(),"kind":a.kind,"at":a.at,"title":a.title,
                "w":a.w,"h":a.h,"dur_ms":a.dur_ms}),
                    )
                })
                .collect(),
        );
        *self.visible.lock().unwrap() = visible;
    }

    fn item(&self, action: Action, id: &str, go: &dyn Fn() -> bool) -> Value {
        let mut result = reply(action, id);
        let key = id.parse::<u64>().ok();
        let found = key.and_then(|id| self.visible.lock().unwrap().get(&id).cloned());
        let Some((kind, path)) = found.as_ref().filter(|(_, path)| {
            capture_storage::allowed(path) && !listing::out_of_reach(path) && path.is_file()
        }) else {
            result["error"] = MISSING.into();
            return result;
        };
        match action {
            Action::Thumb | Action::Preview => {
                let edge = if action == Action::Thumb { 384 } else { 1440 };
                let decode = |p: &Path| {
                    let _com = Apartment::enter();
                    pictures::Maker::new()
                        .ok()
                        .and_then(|m| m.picture(p, (edge, edge), go).ok())
                };
                // The Shelf already made a small image of most shots. This
                // also lets an imported clip use its existing poster.
                let small = || key.and_then(|id| decode(&self.writer.dir(id).join("thumb.png")));
                let image = match (action, kind) {
                    (Action::Thumb, Kind::Shot) => small().or_else(|| decode(path)),
                    (_, Kind::Shot) => decode(path),
                    (Action::Thumb, Kind::Clip) => {
                        small().or_else(|| capture_poster::poster(path, edge))
                    }
                    (_, Kind::Clip) => capture_poster::poster(path, edge).or_else(small),
                    _ => None,
                };
                if let Some(bytes) = image.filter(|_| go()).as_ref().and_then(render::encode_png) {
                    result["image"] = format!(
                        "data:image/png;base64,{}",
                        editor_host::base64_encode(&bytes)
                    )
                    .into();
                }
            }
            Action::Open | Action::Reveal => {
                let _com = Apartment::enter();
                if action == Action::Open {
                    if !path
                        .to_str()
                        .is_some_and(|p| shell::handled(shell::open_item(p)))
                    {
                        result["error"] =
                            "Couldn’t open this capture. The file may have been moved or deleted."
                                .into();
                    }
                } else if !folders::reveal_on_worker(path) {
                    result["error"] = "Couldn’t show this capture in its folder. The file may have been moved or deleted.".into();
                }
            }
            _ => result["error"] = FAILED.into(),
        }
        result
    }
}
fn format_matches(kind: Kind, path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
        return false;
    };
    match kind {
        Kind::Clip => ext.eq_ignore_ascii_case("mp4"),
        Kind::Shot => pictures::is_ours(&ext.to_ascii_lowercase()),
        _ => false,
    }
}

impl App {
    pub(super) fn gallery_request(&mut self, job: Job) {
        let Some(session) = self.ui.session.as_ref() else {
            return;
        };
        let custom = &self.bar.prefs.capture_folder;
        if !self.bar.writable {
            self.ui.send(job.error(custom));
            return;
        }
        if self.ui.gallery.is_none() {
            self.ui.gallery =
                self.bar.shelf.writer().and_then(|writer| {
                    Worker::start(writer, custom.clone(), session.outbox.clone())
                });
        }
        let Some(worker) = self.ui.gallery.as_ref() else {
            self.ui.send(job.error(custom));
            return;
        };
        if let Err(err) = worker.submit(job) {
            let job = match err {
                mpsc::TrySendError::Full(v) => v,
                mpsc::TrySendError::Disconnected(v) => {
                    self.ui.gallery = None;
                    v
                }
            };
            self.ui.send(job.error(custom));
        }
    }
    pub(super) fn finish_capture_destination(&mut self) {
        while let Some((choice, reply)) = self
            .ui
            .gallery
            .as_ref()
            .and_then(|w| w.destination.try_recv().ok())
        {
            self.bar.prefs.capture_folder = choice;
            self.bar.persist();
            self.ui.dirty = true;
            self.ui.send(reply);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{patched, IncomingMeta, Message};
    use super::*;
    use crate::files_window::stage::Scratch;
    use artifacts::{Draft, Store};
    use platform_win::{preferences::Preferences, storage};
    use std::time::Duration;

    #[test]
    fn typed_gallery_requests_cannot_supply_paths() {
        let prefs = Preferences::default();
        assert!(!prefs.record_hover && prefs.capture_folder.is_empty());
        assert!(patched(&prefs, json!({"capture_folder":"C:\\from_page"})).is_none());
        assert!(
            patched(&prefs, json!({"record_hover":true}))
                .unwrap()
                .record_hover
        );
        for (request, ok) in [
            (
                json!({"cmd":"captures","kind":"Shot","since":0,"limit":60,"request":1}),
                true,
            ),
            (json!({"cmd":"capture","action":"choose"}), true),
            (json!({"cmd":"capture","action":"reveal","id":"123"}), true),
            (
                json!({"cmd":"capture_folder","path":"C:\\from_page"}),
                false,
            ),
            (
                json!({"cmd":"capture","action":"open","id":"1","path":"other"}),
                false,
            ),
            (json!({"cmd":"capture","action":"delete","id":"1"}), false),
        ] {
            assert_eq!(
                serde_json::from_value::<Message>(request).is_ok_and(|m| m.forwards()),
                ok
            );
        }
        for name in ["capture", "captures", "other"] {
            let meta: IncomingMeta = serde_json::from_value(json!({"type":name})).unwrap();
            assert_eq!(meta.to_page, name != "other");
        }
    }

    #[test]
    fn a_full_thumbnail_queue_does_not_take_a_click() {
        let (send, clicks) = mpsc::sync_channel(1);
        let (thumbnails, _pending) = mpsc::sync_channel(1);
        let worker = Worker {
            send,
            thumbnails,
            destination: mpsc::channel().1,
            active: Arc::new(AtomicBool::new(true)),
        };
        let request = |action| {
            worker.submit(Job::Item {
                action,
                id: "1".into(),
            })
        };
        assert!(request(Action::Thumb).is_ok());
        assert!(matches!(
            request(Action::Thumb),
            Err(mpsc::TrySendError::Full(_))
        ));
        assert!(request(Action::Open).is_ok());
        assert!(matches!(
            clicks.try_recv(),
            Ok(Job::Item {
                action: Action::Open,
                ..
            })
        ));
    }

    #[test]
    fn gallery_filters_in_capture_order_and_releases_its_worker() {
        let dir = Scratch::new("gallery");
        let store = Store::open(&dir.0.join("artifacts"), storage::save).unwrap();
        let writer = store.writer();
        let image = render::Image {
            width: 16,
            height: 10,
            pixels: vec![255; 640],
        };
        let shot = dir.file("pic.png");
        std::fs::write(&shot, render::encode_png(&image).unwrap()).unwrap();
        let make = |at, kind, path| {
            writer
                .add(Draft {
                    at: Some(at),
                    kind: Some(kind),
                    file: Some(path),
                    ..Default::default()
                })
                .unwrap()
                .id
                .to_string()
        };
        let first = make(90, Kind::Shot, shot.clone());
        let clip = make(80, Kind::Clip, dir.file("clip.mp4"));
        make(95, Kind::Shot, dir.file("wrong.txt"));
        make(99, Kind::File, shot.clone());
        let (tx, rx) = mpsc::channel();
        let worker = Worker::start(writer, dir.0.display().to_string(), tx).unwrap();
        let ask = |job| -> Value {
            assert!(worker.submit(job).is_ok());
            serde_json::from_slice(&rx.recv_timeout(Duration::from_secs(10)).unwrap()).unwrap()
        };
        let list = |kind, since, limit| {
            ask(Job::List {
                kind,
                since,
                limit,
                request: 7,
            })
        };
        let thumb = |id: &str| {
            ask(Job::Item {
                action: Action::Thumb,
                id: id.into(),
            })
        };
        let all = list(Filter::All, 0, 1);
        assert_eq!(all["total"], 2);
        assert_eq!(all["rows"].as_array().unwrap().len(), 1);
        assert_eq!(all["rows"][0]["id"], first);
        assert_eq!(all["request"], 7);
        assert!(all["rows"][0].get("file").is_none());
        assert_eq!(thumb(&clip)["error"], MISSING);
        let pic = thumb(&first);
        let bytes = editor_host::base64_decode(pic["image"].as_str().unwrap()).unwrap();
        assert_eq!(render::decode_png(&bytes).unwrap().width, 16);
        assert_eq!(list(Filter::Clip, 80, 60)["rows"][0]["id"], clip);
        assert_eq!(list(Filter::All, 81, 60)["total"], 1);
        assert_eq!(list(Filter::Shot, 0, 60)["total"], 1);
        std::fs::remove_file(shot).unwrap();
        assert_eq!(thumb(&first)["error"], MISSING);
        drop(worker);
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
    }
}
