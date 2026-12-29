//! Only ids on the current page can be used to act on a capture.
//! Images never pass through the render loop. Only the native directory
//! picker can choose a path, and the web page addresses files by id.
use super::{json, App, Deserialize, Serialize, Value};
use crate::{capture_poster, capture_storage, editor_host, live, native};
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
pub(super) const CANNOT_PLAY: &str = "Couldn’t play this recording here.";
const COPY_IMAGE: &str = "Couldn’t copy this image to the clipboard.";
const COPY_FILE: &str = "Couldn’t copy this file to the clipboard.";
const EDIT: &str = "Couldn’t open this screenshot in the editor.";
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
    Play,
    Detail,
    Stop,
    Copy,
    Edit,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Query {
    kind: Filter,
    since: u64,
    #[serde(default)]
    until: u64,
    #[serde(default)]
    query: String,
    #[serde(default)]
    offset: usize,
    limit: usize,
    request: u64,
}

pub(super) enum Job {
    List(Query),
    Item { action: Action, id: String },
}

fn reply(action: Action, id: &str) -> Value {
    json!({"type":"capture", "action":action, "id":id, "gone":false})
}
fn list(request: u64, folder: &str) -> Value {
    json!({"type":"captures", "request":request, "folder":folder, "custom":!folder.is_empty(), "rows":[], "total":0})
}
impl Job {
    fn error(&self, folder: &str) -> Value {
        let mut value = match self {
            Self::List(query) => list(query.request, folder),
            Self::Item { action, id } => reply(*action, id),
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
    folder: Arc<Mutex<String>>,
    send: mpsc::SyncSender<Job>,
    thumbnails: mpsc::SyncSender<Job>,
    previews: mpsc::SyncSender<Job>,
    done: mpsc::Receiver<(Completion, Value)>,
    changed: Arc<AtomicBool>,
    active: Arc<AtomicBool>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
    }
}

// Actions which belong to the shell window. A single queued result bounds
// the memory retained by repeated Copy presses on a full-size screenshot.
enum Completion {
    File(PathBuf),
    Image(render::Image, Vec<u8>),
    Edit {
        id: u64,
        title: String,
        png: Vec<u8>,
        w: u32,
        h: u32,
    },
}

impl super::Settings {
    pub(crate) fn captures_changed(&mut self) {
        if let Some(worker) = &self.gallery {
            // Coalesce a burst of imports until the page asks for the list.
            if !worker.changed.swap(true, Ordering::AcqRel) {
                self.send(json!({"type":"captures_changed"}));
            }
        }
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
    fn images(
        page: Arc<Page>,
        active: Arc<AtomicBool>,
        outbox: mpsc::Sender<Vec<u8>>,
        name: &str,
    ) -> Option<mpsc::SyncSender<Job>> {
        let (send, jobs) = mpsc::sync_channel(16);
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let go = || active.load(Ordering::Acquire);
                while let Ok(Job::Item { action, id }) = jobs.recv() {
                    if !go() {
                        break;
                    }
                    let result = page.item(action, &id, &go);
                    if !go() || !deliver(&outbox, &result) {
                        break;
                    }
                }
            })
            .ok()?;
        Some(send)
    }

    fn start(writer: Writer, custom: String, outbox: mpsc::Sender<Vec<u8>>) -> Option<Self> {
        let folder = Arc::new(Mutex::new(custom));
        let destination = folder.clone();
        let (send, jobs) = mpsc::sync_channel(16);
        let (set, done) = mpsc::sync_channel(1);
        let thread = unsafe { GetCurrentThreadId() };
        let active = Arc::new(AtomicBool::new(true));
        let changed = Arc::new(AtomicBool::new(false));
        let stale = changed.clone();
        let page = Arc::new(Page {
            writer,
            visible: Mutex::default(),
        });
        // Background poster extraction cannot delay playback, a click or a filter change.
        let images = |name| Self::images(page.clone(), active.clone(), outbox.clone(), name);
        let thumbnails = images("capture thumbnails")?;
        let previews = images("capture previews")?;
        let alive = active.clone();
        let process = move || {
            let go = || alive.load(Ordering::Acquire);
            let complete = |what, reply| {
                if !go() || set.send((what, reply)).is_err() {
                    return false;
                }
                unsafe {
                    PostThreadMessageW(thread, native::WEB_MESSAGE, WPARAM(0), LPARAM(0)).is_ok()
                }
            };
            let mut history = None;
            while let Ok(job) = jobs.recv() {
                if !go() {
                    break;
                }
                let result = match job {
                    Job::List(query) => {
                        if stale.swap(false, Ordering::AcqRel) {
                            history = None;
                        }
                        if history.is_none() {
                            history = page.writer.captures().ok().map(cards);
                        }
                        let custom = destination.lock().unwrap().clone();
                        let mut value = list(query.request, &custom);
                        folder_info(&mut value, &custom);
                        if let Some(rows) = &history {
                            page.fill(&mut value, rows, &query);
                        } else {
                            page.visible.lock().unwrap().clear();
                            value["error"] = FAILED.into();
                        }
                        value
                    }
                    Job::Item {
                        action: action @ (Action::Copy | Action::Edit),
                        id,
                    } => {
                        let mut value = reply(action, &id);
                        match page.prepare(action, &id, &go) {
                            Ok(what) => {
                                if !complete(what, value) {
                                    break;
                                }
                                continue;
                            }
                            Err(message) => {
                                value["error"] = message.into();
                                value["gone"] = (message == MISSING
                                    && page.visible.lock().unwrap().contains_key(&id))
                                .into();
                            }
                        }
                        value
                    }
                    Job::Item {
                        action: Action::Folder,
                        ..
                    } => {
                        let mut value = reply(Action::Folder, "");
                        let custom = destination.lock().unwrap().clone();
                        if !capture_storage::browse_folder(&custom)
                            .is_some_and(|p| folders::open(&p))
                        {
                            value["error"] =
                                "Couldn’t open the save folder. It may have been moved or removed."
                                    .into();
                        }
                        value
                    }
                    Job::Item { action, id } => page.item(action, &id, &go),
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
            folder,
            send,
            thumbnails,
            previews,
            done,
            changed,
            active,
        })
    }

    fn submit(&self, job: Job) -> Result<(), mpsc::TrySendError<Job>> {
        let queue = match &job {
            Job::Item {
                action: Action::Thumb,
                ..
            } => &self.thumbnails,
            Job::Item {
                action: Action::Preview,
                ..
            } => &self.previews,
            _ => &self.send,
        };
        queue.try_send(job)
    }
}

fn folder_info(value: &mut Value, custom: &str) {
    value["custom"] = (!custom.is_empty()).into();
    value["folder"] = capture_storage::folder(custom)
        .and_then(|p| p.into_os_string().into_string().ok())
        .unwrap_or_else(|| custom.to_owned())
        .into();
}

// Keep the metadata needed by the gallery for this visit only. Reading a
// second page or changing a date must not replay and sort the Shelf again.
#[derive(Serialize)]
struct Card {
    id: String,
    kind: Kind,
    at: u64,
    title: Box<str>,
    w: u32,
    h: u32,
    dur_ms: u32,
    #[serde(skip)]
    path: PathBuf,
    #[serde(skip)]
    words: std::sync::OnceLock<String>,
}

fn cards(mut rows: Vec<Artifact>) -> Vec<Arc<Card>> {
    rows.sort_unstable_by_key(|a| std::cmp::Reverse((a.at, a.id)));
    rows.into_iter()
        .filter_map(|a| {
            let path = a
                .file
                .filter(|p| files::allowed(p) && format_matches(a.kind, p))?;
            Some(Arc::new(Card {
                id: a.id.to_string(),
                at: a.at,
                kind: a.kind,
                title: a.title,
                w: a.w,
                h: a.h,
                dur_ms: a.dur_ms,
                path,
                words: Default::default(),
            }))
        })
        .collect()
}

impl Card {
    fn matches(&self, query: &Query, terms: &[&str]) -> bool {
        self.at >= query.since
            && (query.until == 0 || self.at < query.until)
            && matches!(
                (self.kind, query.kind),
                (Kind::Shot, Filter::All | Filter::Shot) | (Kind::Clip, Filter::All | Filter::Clip)
            )
            && files::allowed(&self.path)
            && (terms.is_empty() || {
                let words = self.words.get_or_init(|| {
                    let filename = self.path.file_name().unwrap_or_default().to_string_lossy();
                    format!("{} {filename}", self.title).to_lowercase()
                });
                terms.iter().all(|term| words.contains(term))
            })
    }
}

struct Page {
    writer: Writer,
    visible: Mutex<HashMap<String, Arc<Card>>>,
}
impl Page {
    fn fill(&self, value: &mut Value, rows: &[Arc<Card>], query: &Query) {
        let words = query.query.to_lowercase();
        let terms: Vec<_> = words.split_whitespace().collect();
        let mut visible = HashMap::new();
        let mut total = 0usize;
        let mut page = Vec::new();
        let limit = query.limit.clamp(1, 5000);
        for card in rows.iter().filter(|r| r.matches(query, &terms)) {
            if total >= query.offset && page.len() < limit {
                visible.insert(card.id.clone(), card.clone());
                page.push(json!(&**card));
            }
            total += 1;
        }
        value["total"] = total.into();
        value["offset"] = query.offset.into();
        value["rows"] = Value::Array(page);
        *self.visible.lock().unwrap() = visible;
    }

    fn find(&self, id: &str) -> Option<Arc<Card>> {
        let card = self.visible.lock().unwrap().get(id)?.clone();
        let path = &card.path;
        (capture_storage::allowed(path) && !listing::out_of_reach(path) && path.is_file())
            .then_some(card)
    }

    fn prepare(
        &self,
        action: Action,
        id: &str,
        go: &dyn Fn() -> bool,
    ) -> Result<Completion, &'static str> {
        let card = self.find(id).ok_or(MISSING)?;
        if card.kind == Kind::Clip && action == Action::Copy {
            return Ok(Completion::File(card.path.clone()));
        }
        let error = if action == Action::Edit {
            EDIT
        } else {
            COPY_IMAGE
        };
        if card.kind != Kind::Shot {
            return Err(error);
        }
        // Use the original, including an imported non-PNG. Never copy or
        // open an editor on a scaled thumbnail.
        let _com = Apartment::enter();
        let (w, h) = pictures::size(&card.path).ok_or(error)?;
        if u64::from(w) * u64::from(h) > 40_000_000 {
            return Err(error);
        }
        let image = pictures::Maker::new()
            .ok()
            .and_then(|maker| maker.picture(&card.path, (w, h), go).ok())
            .filter(|i| (i.width, i.height) == (w, h) && go())
            .ok_or(error)?;
        let png = render::encode_png(&image).ok_or(error)?;
        if action == Action::Edit {
            Ok(Completion::Edit {
                id: id.parse().map_err(|_| error)?,
                title: card.title.to_string(),
                png,
                w,
                h,
            })
        } else {
            Ok(Completion::Image(image, png))
        }
    }

    fn item(&self, action: Action, id: &str, go: &dyn Fn() -> bool) -> Value {
        let mut result = reply(action, id);
        let Some(card) = self.find(id) else {
            result["error"] = MISSING.into();
            // An image request from an earlier page can finish after filtering.
            // There is no evidence of a missing file once the row is gone.
            result["gone"] = self.visible.lock().unwrap().contains_key(id).into();
            return result;
        };
        let (kind, path) = (card.kind, &card.path);
        match action {
            Action::Detail if kind == Kind::Shot => {
                return json!({"clip_source":{"id":id,"file":path,"detail":true}});
            }
            Action::Play if kind == Kind::Clip => {
                // The Settings process consumes this line itself. The page
                // receives only a local media URL after a successful grant.
                return json!({"clip_source":{"id":id,"file":path}});
            }
            Action::Play => result["error"] = CANNOT_PLAY.into(),
            Action::Thumb | Action::Preview => {
                let key = id.parse::<u64>().ok();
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
    pub(super) fn choose_capture_folder(&mut self, path: Option<PathBuf>) {
        let action = destination_action(path.as_deref());
        let mut value = reply(action, "");
        let Some(path) = path else {
            self.ui.send(value);
            return;
        };
        if self.bar.writable && self.ui.capture_destination.is_none() {
            self.ui.capture_destination = live::Worker::start(native::WEB_MESSAGE, move || {
                let mut value = reply(action, "");
                let choice = path.to_str().filter(|s| {
                    capture_storage::folder(s).is_some_and(|p| capture_storage::usable(&p))
                });
                if let Some(choice) = choice {
                    folder_info(&mut value, choice);
                } else {
                    value["error"] = if apart::holds(&path) {
                        PROTECTED
                    } else {
                        BAD_FOLDER
                    }
                    .into();
                }
                (choice.map(str::to_owned), value)
            })
            .ok();
            if self.ui.capture_destination.is_some() {
                return;
            }
        }
        value["error"] = BAD_FOLDER.into();
        self.ui.send(value);
    }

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
    pub(super) fn finish_capture_actions(&mut self) {
        if self
            .ui
            .capture_destination
            .as_ref()
            .is_some_and(live::Worker::is_finished)
        {
            if let Some((choice, reply)) = self
                .ui
                .capture_destination
                .take()
                .and_then(live::Worker::join)
            {
                if let Some(choice) = choice {
                    if let Some(worker) = &self.ui.gallery {
                        *worker.folder.lock().unwrap() = choice.clone();
                    }
                    self.bar.prefs.capture_folder = choice;
                    self.bar.persist();
                    self.ui.dirty = true;
                }
                self.ui.send(reply);
            }
        }
        while let Some((what, mut reply)) = self
            .ui
            .gallery
            .as_ref()
            .and_then(|w| w.done.try_recv().ok())
        {
            match what {
                Completion::File(path) => {
                    if !files::allowed(&path) || !self.put_files_on_clipboard(vec![path], false) {
                        reply["error"] = COPY_FILE.into();
                    }
                }
                Completion::Image(image, png) => {
                    if !self.clip_image(&image, Some(&png)) {
                        reply["error"] = COPY_IMAGE.into();
                    }
                }
                Completion::Edit {
                    id,
                    title,
                    png,
                    w,
                    h,
                } => {
                    // Do not replace unsaved work in an existing editor.
                    if self.editor.visible()
                        || self
                            .open_editor_png(&png, w, h, Some(id), title, None)
                            .is_err()
                    {
                        reply["error"] = EDIT.into();
                    }
                }
            }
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
                json!({"cmd":"captures","kind":"All","since":10,"until":20,"query":"sable","offset":5000,"limit":60,"request":2}),
                true,
            ),
            (
                json!({"cmd":"captures","kind":"All","since":10,"path":"other","limit":60,"request":2}),
                false,
            ),
            (
                json!({"cmd":"capture","action":"play","id":"123","file":"other"}),
                false,
            ),
            (json!({"cmd":"capture","action":"play","id":"123"}), true),
            (json!({"cmd":"capture","action":"copy","id":"123"}), true),
            (json!({"cmd":"capture","action":"edit","id":"123"}), true),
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
        for name in ["capture", "captures", "captures_changed", "other"] {
            let meta: IncomingMeta = serde_json::from_value(json!({"type":name})).unwrap();
            assert_eq!(meta.to_page, name != "other");
        }
    }

    #[test]
    fn a_full_thumbnail_queue_does_not_take_a_click() {
        let (send, clicks) = mpsc::sync_channel(1);
        let (thumbnails, _pending) = mpsc::sync_channel(1);
        let (previews, _loading) = mpsc::sync_channel(1);
        let worker = Worker {
            folder: Default::default(),
            send,
            thumbnails,
            previews,
            done: mpsc::channel().1,
            changed: Arc::new(AtomicBool::new(false)),
            active: Arc::new(AtomicBool::new(true)),
        };
        let request = |action| {
            worker.submit(Job::Item {
                action,
                id: "1".into(),
            })
        };
        assert!(request(Action::Thumb).is_ok());
        assert!(request(Action::Preview).is_ok());
        assert!(matches!(
            request(Action::Preview),
            Err(mpsc::TrySendError::Full(_))
        ));
        assert!(matches!(
            request(Action::Thumb),
            Err(mpsc::TrySendError::Full(_))
        ));
        assert!(request(Action::Open).is_ok());
        assert_eq!(
            Job::Item {
                action: Action::Thumb,
                id: "1".into()
            }
            .error("")["gone"],
            false
        );
        assert!(matches!(
            clicks.try_recv(),
            Ok(Job::Item {
                action: Action::Open,
                ..
            })
        ));
    }

    #[test]
    fn older_pages_restrict_actions_to_the_current_matches() {
        let dir = Scratch::new("history-page");
        let store = Store::open(&dir.0.join("index"), storage::save).unwrap();
        let page = Page {
            writer: store.writer(),
            visible: Mutex::default(),
        };
        let path = dir.file("Kitchen.mp4");
        let mut original = page
            .writer
            .add(Draft {
                file: Some(path.clone()),
                kind: Some(Kind::Clip),
                title: "Baking".into(),
                at: Some(200),
                ..Default::default()
            })
            .unwrap();
        let history = cards(
            (1..=5002)
                .map(|id| {
                    original.id = id;
                    original.clone()
                })
                .collect(),
        );
        let mut query = Query {
            kind: Filter::Clip,
            since: 200,
            until: 201,
            limit: usize::MAX,
            offset: 0,
            request: 1,
            query: "kitCHEn bak".into(),
        };
        let mut value = list(1, "");
        page.fill(&mut value, &history, &query);
        assert_eq!(value["rows"].as_array().unwrap().len(), 5000);
        assert_eq!(value["total"], 5002);
        assert_eq!(value["rows"][0]["id"], "5002");
        assert!(value["rows"][0].get("path").is_none());
        assert_eq!(page.item(Action::Play, "1", &|| true)["error"], MISSING);
        query.offset = 5000;
        page.fill(&mut value, &history, &query);
        assert_eq!(value["rows"].as_array().unwrap().len(), 2);
        assert_eq!(value["offset"], 5000);
        assert_eq!(value["rows"][0]["id"], "2");
        assert_eq!(page.item(Action::Play, "5002", &|| true)["error"], MISSING);
        assert_eq!(
            page.item(Action::Play, "1", &|| true)["clip_source"]["id"],
            "1"
        );
        assert!(
            matches!(page.prepare(Action::Copy, "1", &|| true), Ok(Completion::File(p)) if p==path)
        );
        assert!(matches!(
            page.prepare(Action::Edit, "1", &|| true),
            Err(EDIT)
        ));
        query.offset = usize::MAX;
        page.fill(&mut value, &history, &query);
        assert_eq!(value["rows"], json!([]));
    }

    #[test]
    fn copy_and_edit_preserve_the_original_size_and_parent() {
        let dir = Scratch::new("edit-original");
        let store = Store::open(&dir.0.join("index"), storage::save).unwrap();
        let page = Page {
            writer: store.writer(),
            visible: Mutex::default(),
        };
        let path = dir.file("Original.png");
        let image = render::Image {
            width: 1830,
            height: 16,
            pixels: vec![255; 1830 * 16 * 4],
        };
        std::fs::write(&path, render::encode_png(&image).unwrap()).unwrap();
        let row = page
            .writer
            .add(Draft {
                file: Some(path.clone()),
                kind: Some(Kind::Shot),
                ..Default::default()
            })
            .unwrap();
        let key = row.id.to_string();
        let query = Query {
            kind: Filter::All,
            since: 0,
            until: 0,
            query: String::new(),
            offset: 0,
            limit: 1,
            request: 1,
        };
        page.fill(&mut list(1, ""), &cards(vec![row.clone()]), &query);
        let Ok(Completion::Image(copied, png)) = page.prepare(Action::Copy, &key, &|| true) else {
            panic!("missing image")
        };
        assert_eq!(copied.pixels, image.pixels);
        assert_eq!(render::decode_png(&png).unwrap().width, 1830);
        let Ok(Completion::Edit { id, w, h, .. }) = page.prepare(Action::Edit, &key, &|| true)
        else {
            panic!("missing edit")
        };
        assert_eq!((id, w, h), (row.id, 1830, 16));
        assert_eq!(
            page.item(Action::Play, &key, &|| true)["error"],
            CANNOT_PLAY
        );
        std::fs::remove_file(path).unwrap();
        assert!(matches!(
            page.prepare(Action::Edit, &key, &|| true),
            Err(MISSING)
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
        let worker = Worker::start(writer.clone(), dir.0.display().to_string(), tx).unwrap();
        let ask = |job| -> Value {
            assert!(worker.submit(job).is_ok());
            serde_json::from_slice(&rx.recv_timeout(Duration::from_secs(10)).unwrap()).unwrap()
        };
        let list = |kind, since, limit| {
            ask(Job::List(Query {
                kind,
                since,
                until: 0,
                query: String::new(),
                offset: 0,
                limit,
                request: 7,
            }))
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
        assert_eq!(thumb(&clip)["gone"], false);
        let pic = thumb(&first);
        let bytes = editor_host::base64_decode(pic["image"].as_str().unwrap()).unwrap();
        assert_eq!(render::decode_png(&bytes).unwrap().width, 16);
        assert_eq!(list(Filter::Clip, 80, 60)["rows"][0]["id"], clip);
        assert_eq!(list(Filter::All, 81, 60)["total"], 1);
        assert_eq!(list(Filter::Shot, 0, 60)["total"], 1);
        let second = make(100, Kind::Shot, dir.file("Late Arrival.png"));
        worker.changed.store(true, Ordering::Release);
        let search = |until| {
            ask(Job::List(Query {
                kind: Filter::All,
                query: "ARRIV  late".into(),
                since: 100,
                until,
                limit: 60,
                request: 8,
                offset: 0,
            }))
        };
        assert_eq!(search(101)["rows"][0]["id"], second);
        assert_eq!(search(100)["total"], 0);
        assert_eq!(list(Filter::Shot, 0, 60)["total"], 2);
        std::fs::remove_file(shot).unwrap();
        let missing = thumb(&first);
        assert_eq!(missing["error"], MISSING);
        assert_eq!(missing["gone"], true);
        drop(worker);
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
    }
}
