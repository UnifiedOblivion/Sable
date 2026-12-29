//! The Shelf and the captures behind it: what the shell has taken off the
//! screen, read from a picture or been handed, kept in the artifact store.
//!
//! Nothing here stands by. A capture, a read or a picture off the disk each
//! gets a thread that ends when it has answered; the Notch's pictures are
//! loaded while its Shelf is open and dropped when the shell is next idle.
use super::*;
use artifacts::{Artifact, Kind as Made, Store, Writer};
use capture::{Act, Event, Intent};
use island::ShelfItem;
use menu::Action;
use native::*;
use popup::Owner;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc, Arc,
    },
};
mod carry;

/// The largest a Shelf cell is drawn, in pixels: its size at twice scale.
const CELL: (u32, u32) = (197, 96);
/// A card's picture in Search: the widest the kept one can fill at the
/// card's two-to-one shape.
const CARD: (u32, u32) = (384, 192);
/// The small picture kept beside each capture, for the Shelf and Search.
pub const THUMB: (u32, u32) = (384, 240);

static WORKERS: AtomicUsize = AtomicUsize::new(0);
/// Shelf threads alive now. Zero at rest.
pub fn workers() -> usize {
    WORKERS.load(Ordering::SeqCst)
}

/// What a picture read back from the store is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    Copy,
    Pin,
    Read,
    Annotate,
}
/// What a worker hands back.
pub enum Ready {
    Answers(u64, Vec<answers::Turn>),
    /// Dictation history's list, for the page that asked with `token`.
    Takes {
        token: u64,
        rows: Vec<dictations::Take>,
        page: serde_json::Value,
    },
    /// The history changed on disk. The text is for the open page.
    TakesChanged(String),
    TakesRemoved(dictations::Removed, dictations::What),
    /// A failed take was transcribed again: what was heard, and the text.
    Retried {
        id: u64,
        result: std::result::Result<(String, String), String>,
    },
    /// A recording finished playing, or could not be played.
    Played {
        /// The switch that stops it, which tells one playback from the next.
        stop: Arc<std::sync::atomic::AtomicBool>,
        failed: Option<String>,
    },
    /// A capture is in the store. `copy` is its picture and PNG where it
    /// goes to the clipboard too, and the part of the screen it is of. `pin`
    /// is the pinned capture it came from.
    Saved {
        saved: capture_storage::Saved,
        copy: Option<(Image, Vec<u8>, capture::Rect)>,
        pin: Option<isize>,
    },
    Edited(Arc<()>, Option<capture_storage::Saved>),
    Recorded(Option<capture_storage::Saved>),
    /// The PNG of the picture last put on the clipboard.
    Png(Vec<u8>),
    /// A Shelf cell's picture, cut to the cell.
    Cell {
        id: u64,
        image: Option<Image>,
    },
    /// The picture of a card in Search, cut to the card.
    Card {
        id: u64,
        image: Image,
    },
    FilePicture(String, Option<FilePreview>),
    /// The picture for Search's preview pane.
    Preview {
        id: u64,
        image: Option<Image>,
    },
    /// The full text for Search's preview pane (Transcript, Note, or OCR text).
    PreviewText {
        id: u64,
        text: String,
    },
    /// A capture's picture, read back from the store.
    Loaded {
        id: u64,
        image: Image,
        png: Vec<u8>,
        then: Then,
    },
    /// The text read from a picture, and its record where it was kept.
    Read {
        text: std::result::Result<String, String>,
        artifact: Option<Artifact>,
    },
    /// Files are on the Shelf as one.
    Carried(Artifact),
    /// The files on the clipboard, and whether they were cut.
    Pasted(Vec<PathBuf>, bool),
    /// Of the files of a record that were let go somewhere, these are no
    /// longer where they were.
    Left(u64, HashSet<PathBuf>),
    Failed(&'static str),
}
/// What last went to the clipboard, as the proofs read it. A proof copies
/// nothing: the clipboard belongs to whoever is using the PC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Copied {
    Text(String),
    Image(u32, u32),
    Files(Vec<PathBuf>),
    /// Files that are to be moved.
    Cut(Vec<PathBuf>),
}
struct PromptNotice {
    owner: isize,
    screen: usize,
    text: &'static str,
    until: f64,
    step: Option<island::steps::Step>,
}
pub struct Shelf {
    pub store: Option<Store>,
    /// The pictures of the cells a Notch shows, by artifact.
    pub cells: HashMap<u64, Arc<Image>>,
    /// The pictures of the cards Search shows, larger than a Notch's cells,
    /// and those a worker was asked for.
    pub cards: HashMap<u64, Arc<Image>>,
    cards_asked: Vec<u64>,
    /// Cells a worker was asked for. One that could not be read stays here,
    /// so it is not asked for again until the pictures are next dropped.
    asked: Vec<u64>,
    /// The picture in Search's preview pane, and the one asked for.
    pub preview: Option<(u64, Arc<Image>)>,
    /// Full body text loaded asynchronously for Transcript/Note/OCR preview.
    pub preview_text: Option<(u64, String)>,
    preview_asked: Option<u64>,
    pub file_picture: Option<(String, FilePreview)>,
    picture_request: Option<String>,
    decoding_picture: bool,
    tx: mpsc::Sender<Ready>,
    rx: mpsc::Receiver<Ready>,
    /// Each worker of this Shelf holds one too, until it ends.
    working: Arc<()>,
    thread: u32,
    /// When the notice on a Notch comes down.
    pub notice_until: Option<f64>,
    /// The display whose Notch shows the notice, and how it stood before.
    pub notice_on: Option<(usize, State)>,
    pending_launch: Option<(usize, &'static str, f64)>,
    prompts: Vec<PromptNotice>,
    showing_prompt: Option<isize>,
    /// A Shelf cell is held down: the display, the cell and where.
    pub held: Option<(usize, usize, f32, f32)>,
    /// A Notch opened for files held over it: how it stood before.
    drop_from: Option<(usize, State, usize)>,
    /// Files that were let go somewhere and may leave yet.
    handed: Vec<carry::Handed>,
    pub copied: Option<Copied>,
    /// How the last capture overlay came up: what took the frame, and how
    /// long each part was.
    pub opened: Option<capture::overlay::Opened>,
}
impl Default for Shelf {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            store: None,
            cells: HashMap::new(),
            asked: vec![],
            cards: HashMap::new(),
            cards_asked: vec![],
            preview: None,
            preview_text: None,
            preview_asked: None,
            file_picture: None,
            picture_request: None,
            decoding_picture: false,
            tx,
            rx,
            working: Arc::new(()),
            thread: unsafe { GetCurrentThreadId() },
            notice_until: None,
            notice_on: None,
            pending_launch: None,
            prompts: Vec::new(),
            showing_prompt: None,
            held: None,
            drop_from: None,
            handed: vec![],
            copied: None,
            opened: None,
        }
    }
}
/// Files on the Shelf that are to be moved.
const CUT: &str = "Cut";
impl Shelf {
    pub(super) fn notice_deadline(&self) -> Option<f64> {
        self.notice_until
            .into_iter()
            .chain(self.pending_launch.map(|(_, _, until)| until))
            .chain(self.prompts.iter().map(|p| p.until))
            .reduce(f64::min)
    }
}
/// What an artifact is, in a word, as its Shelf cell says it.
pub fn tag(kind: Made) -> &'static str {
    match kind {
        Made::Shot => "Shot",
        Made::Text => "OCR",
        Made::Clip => "Clip",
        Made::Transcript => "Voice",
        Made::Note => "Note",
        Made::File => "File",
    }
}
pub fn glyph(kind: Made) -> Glyph {
    match kind {
        Made::Shot => Glyph::Image,
        Made::Clip => Glyph::Film,
        Made::Transcript => Glyph::Wave,
        Made::Text => Glyph::TextScan,
        Made::Note => Glyph::Reply,
        Made::File => Glyph::File,
    }
}
/// The kind of Search row an artifact makes. A file on the Shelf makes
/// none: Search finds files where they are.
pub fn row_kind(kind: Made) -> Option<search::Kind> {
    match kind {
        Made::Shot | Made::Text | Made::Clip => Some(search::Kind::Capture),
        Made::Transcript => Some(search::Kind::Transcript),
        Made::Note => Some(search::Kind::Note),
        Made::File => None,
    }
}
/// How long ago a time in milliseconds since 1970 was.
pub fn age(at: u64) -> String {
    match artifacts::now_ms().saturating_sub(at) / 1000 {
        0..60 => "Just now".into(),
        s @ 60..3600 => format!("{} min ago", s / 60),
        s @ 3600..86400 => format!("{} h ago", s / 3600),
        s => format!("{} d ago", s / 86400),
    }
}
/// Search lays these out separately. Clips already have a duration badge.
pub fn caption(a: &Artifact) -> (&'static str, String, String) {
    let what = match a.kind {
        Made::Shot => "Screenshot",
        Made::Text => "Text read from the screen",
        Made::Clip => "Recording",
        Made::Transcript => "Transcript",
        Made::Note => "Note",
        Made::File => "File",
    };
    let size = if matches!(a.kind, Made::Shot | Made::Clip) {
        format!("{} × {}", a.w, a.h)
    } else {
        String::new()
    };
    (what, size, age(a.at))
}
/// The date and time now, as a capture's title carries it.
fn stamp() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}.{:02}.{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}
/// The middle of a picture at the shape of `w` by `h`, no larger than that.
pub fn cover(img: &Image, w: u32, h: u32) -> Image {
    let (iw, ih) = (img.width, img.height);
    if iw == 0 || ih == 0 || img.pixels.len() < iw as usize * ih as usize * 4 {
        return Image {
            width: 1,
            height: 1,
            pixels: vec![0; 4],
        };
    }
    let wide = u64::from(iw) * u64::from(h) > u64::from(ih) * u64::from(w);
    let (cw, ch) = if wide {
        ((u64::from(ih) * u64::from(w) / u64::from(h)) as u32, ih)
    } else {
        (iw, (u64::from(iw) * u64::from(h) / u64::from(w)) as u32)
    };
    let (cw, ch) = (cw.clamp(1, iw), ch.clamp(1, ih));
    let (x0, y0) = ((iw - cw) / 2, (ih - ch) / 2);
    let mut pixels = Vec::with_capacity(cw as usize * ch as usize * 4);
    for y in y0..y0 + ch {
        let at = (y as usize * iw as usize + x0 as usize) * 4;
        pixels.extend_from_slice(&img.pixels[at..at + cw as usize * 4])
    }
    capture::frame::downscale(
        &Image {
            width: cw,
            height: ch,
            pixels,
        },
        w,
        h,
    )
}
/// Proofs write only to their own store.
pub fn save_shot(writer: &Writer, image: &Image) -> Option<(Artifact, Vec<u8>)> {
    let (saved, png) = save_shot_with_meta(writer, image, None, None, None)?;
    Some((saved.artifact, png))
}
/// Run on a worker. A title may come from an import, so it is never a path.
pub fn save_shot_with_meta(
    writer: &Writer,
    image: &Image,
    parent: Option<u64>,
    title: Option<&str>,
    custom: Option<&str>,
) -> Option<(capture_storage::Saved, Vec<u8>)> {
    use std::io::Write;
    if !capture_storage::allowed(writer.root()) {
        return None;
    }
    let name = format!("Screenshot {}", stamp());
    let png = render::encode_png(image)?;
    let (id, dir) = writer.reserve().ok()?;
    let file = dir.join("shot.png");
    let small = capture::frame::downscale(image, THUMB.0, THUMB.1);
    if let Some(bytes) = render::encode_png(&small) {
        let _ = std::fs::File::create_new(dir.join("thumb.png"))
            .and_then(|mut file| file.write_all(&bytes));
    }
    let heading = title
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .unwrap_or(&name);
    let artifact = Artifact {
        id,
        kind: Made::Shot,
        at: artifacts::now_ms(),
        title: heading.into(),
        text: "".into(),
        file: Some(file),
        w: image.width,
        h: image.height,
        dur_ms: 0,
        parent,
        pinned: false,
        source_key: None,
        carry: None,
    };
    let saved =
        capture_storage::screenshot(writer, artifact, &png, &format!("{name}.png"), custom)?;
    Some((saved, png))
}
fn is_picture(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| {
            [
                "jpg", "jpeg", "png", "gif", "webp", "bmp", "tif", "tiff", "avif", "heic",
            ]
            .iter()
            .any(|s| ext.eq_ignore_ascii_case(s))
        })
}
pub struct FilePreview {
    pub image: Arc<Image>,
    pub original: (u32, u32),
    pub size: String,
}
fn local_picture(path: &Path) -> Option<FilePreview> {
    use std::os::windows::fs::MetadataExt;
    if !is_picture(path)
        || !files::allowed(path)
        || !files::drives().iter().any(|d| path.starts_with(d))
        || !files::local(path)
    {
        return None;
    }
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 32 * 1024 * 1024 || meta.file_attributes() & 0x401000 != 0 {
        return None;
    }
    let bytes = meta.len();
    let size = if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1_048_576 {
        format!("{} KB", bytes.div_ceil(1024))
    } else {
        format!("{:.1} MB", bytes as f64 / 1_048_576.)
    };
    let thumb = render::file_thumbnail(path)?;
    Some(FilePreview {
        image: Arc::new(thumb.image),
        original: thumb.original,
        size,
    })
}
/// The whole of a kept text: its file where that can be read, else the
/// start of it the index holds.
fn full_text(a: &Artifact) -> String {
    a.file
        .as_deref()
        .filter(|f| files::allowed(f))
        .and_then(|f| std::fs::read_to_string(f).ok())
        .unwrap_or_else(|| a.text.to_string())
}
impl Shelf {
    pub fn writer(&self) -> Option<Writer> {
        self.store.as_ref().map(Store::writer)
    }
    pub fn get(&self, id: u64) -> Option<&Artifact> {
        self.store.as_ref()?.get(id)
    }
    /// The newest things on the Shelf, as a Notch shows them.
    pub fn items(&self) -> Vec<ShelfItem> {
        let Some(store) = &self.store else {
            return vec![];
        };
        store
            .rows()
            .take(island::SHELF)
            .map(|a| ShelfItem {
                id: a.id,
                tag: match a.carry {
                    Some(artifacts::Carry { cut: true, .. }) => CUT,
                    _ => tag(a.kind),
                },
                // A name comes from whoever made the file.
                title: ::files::told((*a.title).into()).0.into_owned(),
                thumb: self.cells.get(&a.id).cloned(),
                glyph: glyph(a.kind),
                pile: a.carry.is_some_and(|c| c.files > 1),
                // A clip says how long it runs.
                detail: if a.kind == Made::Clip && a.dur_ms > 0 {
                    crate::record_host::format_duration(a.dur_ms)
                } else {
                    String::new()
                },
            })
            .collect()
    }
    /// Run `work` on a thread of its own. What it sends is taken on the
    /// thread that owns the Shelf, which is woken when the work ends.
    pub fn spawn(&self, work: impl FnOnce(&mpsc::Sender<Ready>) + Send + 'static) {
        if !self.try_spawn(work) {
            let _ = self.tx.send(Ready::Failed("The Shelf is busy"));
        }
    }
    /// Saves have their own reply to make if the thread could not start.
    pub fn try_spawn(&self, work: impl FnOnce(&mpsc::Sender<Ready>) + Send + 'static) -> bool {
        struct Alive;
        impl Drop for Alive {
            fn drop(&mut self) {
                WORKERS.fetch_sub(1, Ordering::SeqCst);
            }
        }
        WORKERS.fetch_add(1, Ordering::SeqCst);
        let alive = (Alive, self.working.clone());
        let (tx, thread) = (self.tx.clone(), self.thread);
        // The handle is let go at once. The thread ends itself.
        let made = std::thread::Builder::new()
            .name("sable-shelf".into())
            .spawn(move || {
                let _alive = alive;
                work(&tx);
                unsafe {
                    let _ = PostThreadMessageW(thread, ARTIFACT_READY, WPARAM(0), LPARAM(0));
                }
            });
        made.is_ok()
    }
    /// Drop the pictures of the cells. True if there were any.
    pub fn drop_cells(&mut self) -> bool {
        self.asked.clear();
        let had = !self.cells.is_empty();
        self.cells = HashMap::new();
        had
    }
    /// Drop the pictures of Search's cards.
    pub fn drop_cards(&mut self) {
        self.cards = HashMap::new();
        self.cards_asked.clear()
    }
    pub fn drop_preview(&mut self) {
        self.preview = None;
        self.preview_text = None;
        self.file_picture = None;
        self.picture_request = None;
        self.preview_asked = None
    }
}
impl App {
    /// Open the store in `root` and listen for what captures decide. The
    /// shell keeps the store beside its settings; a proof names its own.
    pub fn shelf_open(&mut self, root: &Path) {
        match Store::open_with(root, storage::save, storage::read_once) {
            Ok(store) => self.bar.shelf.store = Some(store),
            Err(e) => eprintln!("Shelf: {e}"),
        }
        capture::listen(CAPTURE_EVENT);
        self.shelf_changed()
    }
    /// Whether a Notch on screen has its Shelf open.
    pub fn shelf_showing(&self) -> bool {
        (0..self.screens.len()).any(|s| self.shelf_shows(s))
    }
    /// The same for the Notch of one display.
    pub fn shelf_shows(&self, s: usize) -> bool {
        let notch = self.screens.get(s).and_then(|s| s.notch.as_ref());
        notch.is_some_and(|(surface, island)| {
            surface.shown && island.state == State::Expanded && island.tab == 1
        })
    }
    /// Give every Notch the Shelf as it stands.
    pub fn shelf_sync(&mut self) {
        let items = self.bar.shelf.items();
        for screen in &mut self.screens {
            if let Some((surface, island)) = &mut screen.notch {
                island.shelf = items.clone();
                surface.dirty = true
            }
        }
    }
    /// The store changed: the Notches and Search follow it.
    pub fn shelf_changed(&mut self) {
        self.ui.invalidate_imports();
        self.ui.captures_changed();
        if self.side_notch.open && self.side_notch.view == SideView::Ask {
            self.refresh_side_page();
        }
        if self.ui.tab == answers::PAGE {
            self.request_answers()
        }
        self.shelf_sync();
        self.bar.index_artifacts();
        if self.visible {
            self.bar.refresh();
            self.search.dirty = true
        }
        self.shelf_thumbs()
    }
    /// Ask for the pictures of the cells on show, while a Shelf is open.
    pub fn shelf_thumbs(&mut self) {
        if !self.shelf_showing() {
            return;
        }
        self.look_again();
        let shelf = &mut self.bar.shelf;
        let Some(store) = &shelf.store else {
            return;
        };
        // A capture has a small picture of its own beside it. A file that is a
        // picture is read where it lies.
        let wanted: Vec<(u64, PathBuf, bool)> = store
            .rows()
            .take(island::SHELF)
            .filter(|a| !shelf.cells.contains_key(&a.id) && !shelf.asked.contains(&a.id))
            .filter_map(|a| match a.kind {
                Made::Shot | Made::Clip => {
                    let own = store.root().join(a.id.to_string()).join("thumb.png");
                    Some((a.id, own, true))
                }
                Made::File => {
                    let file = a.file.clone().filter(|f| is_picture(f))?;
                    Some((a.id, file, false))
                }
                _ => None,
            })
            .collect();
        if wanted.is_empty() {
            return;
        }
        shelf.asked.extend(wanted.iter().map(|w| w.0));
        shelf.spawn(move |tx| {
            for (id, path, own) in wanted {
                let image = if own {
                    let bytes = std::fs::read(&path).ok();
                    bytes
                        .and_then(|bytes| render::decode_png(&bytes))
                        .map(|image| cover(&image, CELL.0, CELL.1))
                } else {
                    local_picture(&path).map(|p| cover(&p.image, CELL.0, CELL.1))
                };
                let _ = tx.send(Ready::Cell { id, image });
            }
        })
    }
    /// Ask for the pictures of the cards Search shows, each once.
    fn shelf_cards(&mut self) {
        let mut wanted = self.bar.card_wants();
        let shelf = &mut self.bar.shelf;
        wanted.retain(|id| !shelf.cards_asked.contains(id));
        let Some(store) = shelf.store.as_ref().filter(|_| !wanted.is_empty()) else {
            return;
        };
        let jobs: Vec<(u64, PathBuf)> = wanted
            .iter()
            .map(|id| (*id, store.root().join(id.to_string()).join("thumb.png")))
            .collect();
        shelf.cards_asked.extend(wanted);
        shelf.spawn(move |tx| {
            for (id, path) in jobs {
                let image = std::fs::read(&path)
                    .ok()
                    .and_then(|bytes| render::decode_png(&bytes))
                    .map(|image| cover(&image, CARD.0, CARD.1));
                if let Some(image) = image {
                    let _ = tx.send(Ready::Card { id, image });
                }
            }
        })
    }
    /// Ask for the picture of the capture selected in Search, while its
    /// preview pane is open.
    pub fn shelf_preview(&mut self) {
        if self.visible {
            self.shelf_cards()
        }
        if !self.visible || !self.bar.preview {
            self.bar.shelf.drop_preview();
            return;
        }
        // Decode at most one local image at a time. Moving the selection
        // skips intermediate files, even if an earlier request is in flight.
        if self.bar.prefs.preview_pictures && self.bar.answer.is_none() {
            if let Some(e) = self
                .bar
                .selected()
                .filter(|e| e.kind == search::Kind::File && is_picture(Path::new(&*e.target)))
            {
                if !self.bar.shelf.decoding_picture
                    && self.bar.shelf.picture_request.as_deref() != Some(e.target.as_ref())
                {
                    let path = e.target.to_string();
                    let shelf = &mut self.bar.shelf;
                    shelf.picture_request = Some(path.clone());
                    shelf.file_picture = None;
                    shelf.decoding_picture = true;
                    shelf.spawn(move |tx| {
                        let img = local_picture(Path::new(&path));
                        let _ = tx.send(Ready::FilePicture(path, img));
                    });
                }
                return;
            }
        }
        self.bar.shelf.picture_request = None;
        self.bar.shelf.file_picture = None;
        let id = self
            .bar
            .selected()
            .filter(|e| e.kind.artifact())
            .and_then(|e| e.target.parse::<u64>().ok());
        let shelf = &mut self.bar.shelf;
        let Some(id) = id.filter(|id| shelf.preview_asked != Some(*id)) else {
            return;
        };
        let Some(job) = shelf.store.as_ref().and_then(|store| {
            let a = store.get(id)?;
            match a.kind {
                Made::Shot | Made::Clip => Some((
                    true,
                    store.root().join(id.to_string()).join("thumb.png"),
                    None,
                )),
                Made::Text | Made::Transcript | Made::Note => {
                    Some((false, PathBuf::new(), Some(a.clone())))
                }
                _ => None,
            }
        }) else {
            return;
        };
        shelf.preview_asked = Some(id);
        shelf.spawn(move |tx| {
            if job.0 {
                let image = std::fs::read(&job.1)
                    .ok()
                    .and_then(|bytes| render::decode_png(&bytes));
                let _ = tx.send(Ready::Preview { id, image });
            } else if let Some(a) = job.2 {
                let text = full_text(&a);
                let _ = tx.send(Ready::PreviewText { id, text });
            }
        })
    }
    /// Take what the workers have sent.
    pub fn drain_shelf(&mut self) -> Result<()> {
        while let Ok(ready) = self.bar.shelf.rx.try_recv() {
            match ready {
                Ready::Saved { saved, copy, pin } => {
                    let id = saved.artifact.id;
                    if let Some(store) = &mut self.bar.shelf.store {
                        store.insert(saved.artifact)
                    }
                    if let Some((image, png, from)) = copy {
                        self.clip_image(&image, Some(&png));
                        if let Some(to) = self.keeper().filter(|_| self.bar.writable) {
                            let speed = self.bar.prefs.animation_speed;
                            capture::flight::send(&self.renderer, &image, from, to, speed)
                        }
                    }
                    if let Some(pin) = pin {
                        capture::pin::set_source(pin, id)
                    }
                    self.shelf_changed();
                    self.notice(if saved.fallback {
                        capture_storage::FALLBACK
                    } else {
                        "Saved to Shelf"
                    })
                }
                Ready::Edited(ticket, saved) => self.editor_saved(ticket, saved),
                Ready::Recorded(saved) => self.recording_saved(saved),
                Ready::Png(png) => {
                    if self.bar.writable {
                        clipboard::add_png(self.search.hwnd(), &png);
                    }
                }
                Ready::Answers(token, turns) => {
                    if self.ui.visible()
                        && self.ui.tab == answers::PAGE
                        && token == self.ui.reader_generation
                    {
                        self.ui.turns = turns;
                        self.ui
                            .send(serde_json::json!({"reader":{"rows":self.ui.turns}}));
                    }
                }
                Ready::Takes { token, rows, page } => self.show_dictations(token, rows, page),
                Ready::TakesChanged(message) => self.dictations_changed(&message),
                Ready::TakesRemoved(removed, what) => self.dictations_removed(removed, what),
                Ready::Retried { id, result } => self.dictation_retried(id, result),
                Ready::Played { stop, failed } => self.dictation_played(stop, failed),
                Ready::Cell { id, image } => {
                    if let Some(image) = image {
                        let shelf = &mut self.bar.shelf;
                        shelf.asked.retain(|x| *x != id);
                        shelf.cells.insert(id, Arc::new(image));
                        self.shelf_sync()
                    }
                    if !self.shelf_showing() {
                        // The Shelf closed while its pictures were read.
                        self.trim_at = Some(now() + 3.)
                    }
                }
                Ready::Card { id, image } => {
                    // Search may have closed while its pictures were read.
                    if self.visible {
                        self.bar.shelf.cards.insert(id, Arc::new(image));
                        self.search.dirty = true
                    } else {
                        // Nothing holds it, so the next opening asks again.
                        self.bar.shelf.cards_asked.retain(|x| *x != id);
                        self.trim_at = Some(now() + 3.)
                    }
                }
                Ready::FilePicture(path, image) => {
                    let shelf = &mut self.bar.shelf;
                    shelf.decoding_picture = false;
                    if shelf.picture_request.as_ref() == Some(&path)
                        && self.visible
                        && self.bar.preview
                        && self.bar.prefs.preview_pictures
                    {
                        shelf.file_picture = image.map(|img| (path, img));
                    }
                    self.search.dirty = true;
                }
                Ready::Preview { id, image } => {
                    let shelf = &mut self.bar.shelf;
                    if let Some(image) = image.filter(|_| shelf.preview_asked == Some(id)) {
                        shelf.preview = Some((id, Arc::new(image)));
                        self.search.dirty = true
                    }
                }
                Ready::PreviewText { id, text } => {
                    let shelf = &mut self.bar.shelf;
                    if shelf.preview_asked == Some(id) {
                        shelf.preview_text = Some((id, text));
                        self.search.dirty = true
                    }
                }
                Ready::Loaded {
                    id,
                    image,
                    png,
                    then,
                } => match then {
                    Then::Copy => {
                        if self.clip_image(&image, Some(&png)) {
                            self.notice("Copied")
                        }
                    }
                    Then::Pin => {
                        let made = capture::pin::open(image, None, Some(id), self.bar.writable);
                        self.notice(if made.is_some() {
                            "Pinned"
                        } else {
                            "Couldn’t pin the capture. Try again."
                        })
                    }
                    Then::Read => self.read_text(image, Some(id)),
                    Then::Annotate => {
                        let title = self
                            .bar
                            .shelf
                            .get(id)
                            .map(|a| a.title.to_string())
                            .unwrap_or_else(|| "Screenshot".into());
                        if let Err(e) = self.open_editor_png(
                            &png,
                            image.width,
                            image.height,
                            Some(id),
                            title,
                            None,
                        ) {
                            eprintln!("Editor: {e}");
                            self.notice("Couldn’t open the editor. Try again.");
                        }
                    }
                },
                Ready::Read { text, artifact } => match text {
                    Ok(text) if !text.trim().is_empty() => {
                        if let (Some(a), Some(store)) = (artifact, &mut self.bar.shelf.store) {
                            store.insert(a);
                            self.shelf_changed()
                        }
                        self.clip_text(&text)
                    }
                    Ok(_) => self.notice("No text found. Capture a closer view and try again."),
                    Err(e) => {
                        eprintln!("Text: {e}");
                        self.notice("Couldn’t read the text. Capture it again.")
                    }
                },
                Ready::Carried(artifact) => {
                    if let Some(store) = &mut self.bar.shelf.store {
                        store.insert(artifact)
                    }
                    self.shelf_changed()
                }
                Ready::Pasted(files, cut) => self.shelf_keep(files, cut),
                Ready::Left(id, left) => self.have_left(id, left, false),
                Ready::Failed(why) => self.notice(why),
            }
        }
        Ok(())
    }
    /// Take what the capture overlay and the pinned captures have decided.
    pub fn capture_events(&mut self) -> Result<()> {
        while let Some(event) = capture::take() {
            // A capture's device and pixels have just been let go.
            self.trim_at = Some(now() + 3.);
            match event {
                Event::Shot { image, rect, act } => match act {
                    Act::Copy => self.copy_image(image),
                    Act::Shelf => self.keep_shot(image, None),
                    Act::Ocr => self.read_text(image, None),
                    Act::Pin => {
                        let made = capture::pin::open(image, Some(rect), None, self.bar.writable);
                        self.notice(if made.is_some() {
                            "Pinned"
                        } else {
                            "Couldn’t pin the capture. Try again."
                        })
                    }
                    Act::Annotate => {
                        if let Err(e) = self.open_editor_image(&image, None, "Capture", None) {
                            eprintln!("Editor: {e}");
                            self.notice("Couldn’t open the editor. Try again.");
                        }
                    }
                    Act::Record => {
                        if let Err(e) = self.start_recording(rect, true) {
                            eprintln!("Record: {e}");
                            self.notice("Couldn’t start recording. Try again.");
                        }
                    }
                    Act::AskImage { cloud } => {
                        if cloud != (self.bar.prefs.voice_mode == VoiceMode::Cloud) {
                            self.notice("Voice mode changed. Select the area again.")
                        } else {
                            self.start_reference(image, true);
                        }
                    }
                    Act::Dictate => self.start_reference(image, false),
                    Act::Redraw | Act::Cancel => {}
                },
                Event::Cancelled | Event::PinClosed { .. } => {}
                Event::PinMenu { pin, x, y } => {
                    self.show_menu_at(menu::pin_items(), Owner::Pin(pin), x, y)?
                }
            }
        }
        Ok(())
    }
    /// The work that follows the workers and the overlay, once a pass of
    /// the loop: a message lost to a drag or a menu is caught up here.
    pub fn shelf_tick(&mut self, t: f64) -> Result<()> {
        self.drain_shelf()?;
        self.capture_events()?;
        if self.bar.shelf.notice_until.is_some_and(|at| at <= t) {
            self.end_notice()
        }
        self.launch_notices(t);
        Ok(())
    }

    // ---- The clipboard ----

    pub(crate) fn clip_image(&mut self, image: &Image, png: Option<&[u8]>) -> bool {
        self.bar.shelf.copied = Some(Copied::Image(image.width, image.height));
        if !self.bar.writable {
            return true;
        }
        let owner = self.search.hwnd();
        let done = clipboard::image(owner, image.width, image.height, &image.pixels, png).is_ok();
        if !done {
            self.notice("Clipboard busy. Try again.")
        }
        done
    }
    /// Put files on the clipboard. They do not come to the Shelf from there.
    pub fn copy_files(&mut self, files: Vec<PathBuf>) {
        self.clip_files(files, false)
    }
    /// The same, and with `cut` whoever pastes them is to move them.
    fn clip_files(&mut self, files: Vec<PathBuf>, cut: bool) {
        let busy = !self.put_files_on_clipboard(files, cut);
        self.notice(match (busy, cut) {
            (true, _) => "Clipboard busy. Try again.",
            (_, true) => CUT,
            _ => "Copied",
        })
    }
    pub(crate) fn put_files_on_clipboard(&mut self, files: Vec<PathBuf>, cut: bool) -> bool {
        let owner = self.search.hwnd();
        let busy = self.bar.writable && clipboard::files_for(owner, &files, cut).is_err();
        self.bar.shelf.copied = Some(match cut {
            true => Copied::Cut(files),
            false => Copied::Files(files),
        });
        !busy
    }
    fn clip_text(&mut self, text: &str) {
        self.bar.shelf.copied = Some(Copied::Text(text.to_owned()));
        if self.bar.writable && clipboard::text(self.search.hwnd(), text).is_err() {
            return self.notice("Clipboard busy. Try again.");
        }
        let n = text.chars().count();
        self.notice(format!(
            "Copied {n} character{}",
            if n == 1 { "" } else { "s" }
        ))
    }
    /// Put a picture on the clipboard now, and its PNG when that is made.
    fn copy_image(&mut self, image: Image) {
        if !self.clip_image(&image, None) {
            return;
        }
        self.notice("Copied");
        self.bar.shelf.spawn(move |tx| {
            if let Some(png) = render::encode_png(&image) {
                let _ = tx.send(Ready::Png(png));
            }
        })
    }

    // ---- Capturing ----

    /// Take everything of the shell's off the screen that a capture should
    /// not show: Search and any menu, at once and not faded, and the picture
    /// before it if that is still on its way.
    pub(crate) fn clear_stage(&mut self) {
        capture::flight::end();
        self.dismiss_popup();
        self.exiting_popup = None;
        self.card = None;
        self.exiting_card = None;
        if self.menu.shown {
            self.menu.hide();
            self.menu.motion = false;
            self.menu.dirty = false;
            self.sync_glass(MENU)
        }
        if self.visible || self.closing {
            self.target = None;
            self.visible = false;
            self.finish_close()
        }
        // Two passes of the compositor: the one in hand, and one without
        // the windows just hidden.
        unsafe {
            let _ = windows::Win32::Graphics::Dwm::DwmFlush();
            let _ = windows::Win32::Graphics::Dwm::DwmFlush();
        }
    }
    /// What the capture tools wear: the look of the menus, and the accent for
    /// what is live. They blur a frozen picture of the desktop themselves, so
    /// no compositor has toned what is behind their glass.
    pub(crate) fn capture_dress(&self, look: render::Look) -> capture::Dress {
        let prefs = &self.bar.prefs;
        let live = prefs.accent.ramp().live;
        let skin = Palette::untoned(look, prefs, live);
        let (skin, hue) = match self.theme {
            Some(theme) => (skin.themed(theme), theme.highlight),
            None if prefs.desktop_focus() || prefs.increase_contrast => (skin.lifted(), 0xffffff),
            None => (skin.lifted(), live),
        };
        let skin = render::reading(skin);
        capture::Dress {
            skin,
            how: Manner::new(&skin, prefs, self.reduce),
            hue,
        }
    }
    /// Where a picture goes to be kept, on screen: the Notch that will say
    /// it has been, as large as it is when it says so.
    fn keeper(&self) -> Option<capture::Rect> {
        let s = self.screens.get(self.notice_screen())?;
        let (surface, _) = s.notch.as_ref().filter(|_| s.connected && s.notch_wanted)?;
        let (w, h) = State::Glance.size();
        let (w, h) = (w * surface.scale, (h * surface.scale) as i32);
        let middle = (surface.bounds.left + surface.bounds.right) / 2;
        Some(capture::Rect {
            l: middle - w as i32 / 2,
            t: surface.bounds.top,
            r: middle + w as i32 / 2,
            b: surface.bounds.top + h,
        })
    }
    /// Take a capture: 0 a region, 1 the screen under the pointer, 2 text,
    /// 3 select region to record, 4 circle a reference.
    pub fn capture(&mut self, mode: usize) -> Result<()> {
        if capture::overlay::is_open() {
            return Ok(());
        }
        if mode == 4 && !self.open_voice_circle() {
            return Ok(());
        }
        self.clear_stage();
        if mode == 1 {
            self.capture_screen();
            return Ok(());
        }
        let opened = capture::overlay::open(capture::overlay::Opts {
            renderer: self.renderer.clone(),
            speed: self.bar.prefs.animation_speed,
            fades: self.bar.prefs.fades,
            keep: self.keeper(),
            intent: match mode {
                2 => Intent::Text,
                3 => Intent::Record,
                4 => Intent::Circle {
                    cloud: self.bar.prefs.voice_mode == VoiceMode::Cloud,
                },
                _ => Intent::Capture,
            },
            activate: self.bar.writable,
        });
        match opened {
            Ok(opened) => self.bar.shelf.opened = Some(opened),
            Err(e) => {
                eprintln!("Capture: {e}");
                self.notice("Couldn’t capture the screen. Try again.")
            }
        }
        Ok(())
    }
    /// The display under the pointer, whole: kept on the Shelf and copied.
    fn capture_screen(&mut self) {
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
        }
        let screens = capture::frame::monitors();
        match capture::frame::monitor_at(&screens, p.x, p.y)
            .or(screens.first())
            .map(|m| m.rect)
        {
            Some(area) => self.capture_area(area),
            None => self.notice("No display found. Connect one and try again."),
        }
    }
    /// Take a rectangle of the desktop at once, with no overlay: kept on
    /// the Shelf and copied.
    pub fn capture_area(&mut self, area: capture::Rect) {
        let Some(writer) = self.bar.shelf.writer() else {
            return self.notice("Couldn’t open the Shelf. Restart Sable and try again.");
        };
        let custom = self.capture_save_preference();
        self.bar.shelf.spawn(move |tx| unsafe {
            let initialized = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let ready = capture::shot(area)
                .and_then(|(image, _)| {
                    let (saved, png) =
                        save_shot_with_meta(&writer, &image, None, None, custom.as_deref())?;
                    Some(Ready::Saved {
                        saved,
                        copy: Some((image, png, area)),
                        pin: None,
                    })
                })
                .unwrap_or(Ready::Failed("Couldn’t capture the screen. Try again."));
            if initialized {
                CoUninitialize()
            }
            let _ = tx.send(ready);
        })
    }
    /// Snapshot the choice when Save is pressed. A proof must not even
    /// resolve the user's Pictures folder.
    pub fn capture_save_preference(&self) -> Option<String> {
        self.bar
            .writable
            .then(|| self.bar.prefs.capture_folder.clone())
    }
    /// Keep a picture on the Shelf. `pin` is the pinned capture it is.
    pub fn keep_shot(&mut self, image: Image, pin: Option<isize>) {
        let Some(writer) = self.bar.shelf.writer() else {
            return self.notice("Couldn’t open the Shelf. Restart Sable and try again.");
        };
        let custom = self.capture_save_preference();
        self.bar.shelf.spawn(move |tx| {
            let ready = match save_shot_with_meta(&writer, &image, None, None, custom.as_deref()) {
                Some((saved, _)) => Ready::Saved {
                    saved,
                    copy: None,
                    pin,
                },
                None => Ready::Failed("Couldn’t save to the Shelf. Check your free disk space."),
            };
            let _ = tx.send(ready);
        })
    }
    /// Read the text in a picture, keep it and copy it. `parent` is the
    /// capture the picture is, where it is one.
    pub fn read_text(&mut self, image: Image, parent: Option<u64>) {
        let writer = self.bar.shelf.writer();
        let (tx, thread) = (self.bar.shelf.tx.clone(), self.bar.shelf.thread);
        let started = capture::ocr::start(image, move |text| {
            let artifact = match (&text, writer) {
                (Ok(t), Some(w)) if !t.trim().is_empty() => w.text(t, parent).ok(),
                _ => None,
            };
            let _ = tx.send(Ready::Read { text, artifact });
            unsafe {
                let _ = PostThreadMessageW(thread, ARTIFACT_READY, WPARAM(0), LPARAM(0));
            }
        });
        if started.is_err() {
            self.notice("Couldn’t read the text. Capture it again.")
        }
    }
    /// Read a capture's picture back from the store, for `then`.
    fn load_shot(&mut self, id: u64, then: Then) {
        let path = self
            .bar
            .shelf
            .get(id)
            .and_then(|a| a.file.clone())
            .filter(|f| files::allowed(f));
        let Some(path) = path else {
            return self.notice("Couldn’t open the picture. It may have been moved or deleted.");
        };
        self.bar.shelf.spawn(move |tx| {
            let ready = std::fs::read(&path)
                .ok()
                .and_then(|png| {
                    let image = render::decode_png(&png)?;
                    Some(Ready::Loaded {
                        id,
                        image,
                        png,
                        then,
                    })
                })
                .unwrap_or(Ready::Failed(
                    "Couldn’t open the picture. It may have been moved or deleted.",
                ));
            let _ = tx.send(ready);
        })
    }

    // ---- What a Shelf item and a pin offer ----

    pub fn shelf_action(&mut self, id: u64, action: Action) -> Result<()> {
        if action == Action::PasteFiles {
            self.shelf_paste();
            return Ok(());
        }
        let Some(a) = self.bar.shelf.get(id).cloned() else {
            return Ok(());
        };
        if self.carries(&a) && self.carry_action(&a, action) {
            return Ok(());
        }
        let file = a.file.clone().filter(|f| files::allowed(f));
        match action {
            Action::Primary => match &file {
                // A proof opens nothing.
                Some(f) if self.bar.writable => {
                    if !launch(&f.to_string_lossy(), "") {
                        self.notice(
                            "Couldn’t open the file. Choose an app for it in File Explorer.",
                        )
                    }
                }
                Some(_) => {}
                None => self.notice("Couldn’t find the file. It may have been moved or deleted."),
            },
            Action::Location => {
                if let Some(f) = file.filter(|_| self.bar.writable) {
                    if !self.show_in_folder(&f) {
                        self.launch_notice(OpenFailure::message(OpenFailure::Location as usize));
                    }
                }
            }
            Action::CopyItem => match a.kind {
                Made::Shot => self.load_shot(id, Then::Copy),
                Made::Text | Made::Transcript | Made::Note => self.clip_text(&full_text(&a)),
                _ => {
                    if let Some(f) = file {
                        self.copy_files(vec![f])
                    }
                }
            },
            Action::CopyText => {
                // What was read from it before is not read again.
                let known = self
                    .bar
                    .shelf
                    .store
                    .as_ref()
                    .and_then(|s| s.child(id, Made::Text))
                    .map(full_text);
                match known {
                    Some(text) => self.clip_text(&text),
                    None => self.load_shot(id, Then::Read),
                }
            }
            Action::Annotate => {
                if a.kind == Made::Shot {
                    self.load_shot(id, Then::Annotate)
                }
            }
            Action::PinScreen => self.load_shot(id, Then::Pin),
            Action::SpeakItem => {
                if matches!(a.kind, Made::Text | Made::Transcript | Made::Note) {
                    self.speak_text(full_text(&a));
                }
            }
            Action::Delete => {
                let mut said = if a.kind == Made::File {
                    "Removed from Shelf"
                } else {
                    "Deleted"
                };
                if let Err(e) = self.bar.shelf.let_go(id) {
                    eprintln!("Shelf: {e}");
                    said = "Couldn’t delete it. Try again."
                }
                self.shelf_changed();
                self.notice(said)
            }
            _ => {}
        }
        Ok(())
    }
    pub fn pin_action(&mut self, pin: isize, action: Action) -> Result<()> {
        match action {
            Action::CopyItem => {
                if let Some(image) = capture::pin::image(pin) {
                    self.copy_image(image)
                }
            }
            Action::Annotate => {
                if let Some(image) = capture::pin::image(pin) {
                    let parent = capture::pin::source(pin);
                    if let Err(e) = self.open_editor_image(&image, parent, "Pinned Capture", None) {
                        eprintln!("Editor: {e}");
                        self.notice("Couldn’t open the editor. Try again.");
                    }
                }
            }
            Action::CopyText => {
                if let Some(image) = capture::pin::image(pin) {
                    self.read_text(image, capture::pin::source(pin))
                }
            }
            Action::ToShelf => {
                let kept =
                    capture::pin::source(pin).is_some_and(|id| self.bar.shelf.get(id).is_some());
                if kept {
                    self.notice("Already on the Shelf")
                } else if let Some(image) = capture::pin::image(pin) {
                    self.keep_shot(image, Some(pin))
                }
            }
            Action::ClosePin => {
                capture::pin::close(pin);
                self.trim_at = Some(now() + 1.)
            }
            _ => {}
        }
        Ok(())
    }
    /// The artifact in cell `i` of display `s`'s Shelf.
    fn cell_id(&self, s: usize, i: usize) -> Option<u64> {
        let (_, island) = self.screens.get(s)?.notch.as_ref()?;
        island.shelf.get(i).map(|item| item.id)
    }
    /// Open the menu of cell `i` of display `s`'s Shelf, at the pointer.
    pub fn shelf_menu(&mut self, s: usize, i: usize) -> Result<()> {
        let id = self.cell_id(s, i);
        let Some(a) = id.and_then(|id| self.bar.shelf.get(id)) else {
            return Ok(());
        };
        let mut rows = match a.carry {
            Some(carry) => menu::carried_items(carry.files > 1, carry.cut),
            None => menu::shelf_items(a.kind),
        };
        if self.may_paste() {
            // What takes it off the Shelf stays last.
            rows.insert(rows.len() - 1, menu::paste_item().group())
        }
        let (owner, p) = (Owner::Shelf(a.id), self.menu_point().unwrap_or_default());
        self.show_menu_at(rows, owner, p.x, p.y)
    }
    /// The menu of a Shelf beside its cells: files that were cut or copied
    /// can be put on it. Without any there is no menu.
    pub fn shelf_space_menu(&mut self) -> Result<()> {
        if !self.may_paste() {
            return Ok(());
        }
        let p = self.menu_point().unwrap_or_default();
        // No record has this number, and the menu is about none.
        self.show_menu_at(vec![menu::paste_item()], Owner::Shelf(0), p.x, p.y)
    }
    /// Open the Notch on its Shelf, on the display a Dock asked from.
    pub fn open_shelf(&mut self) {
        let s = self.dock_at;
        if self.screens[s].notch.is_some()
            && self.screens[s].connected
            && self.screens[s].notch_wanted
        {
            self.notch_at = s
        }
        if self.screens[self.notch_at].notch.is_none() {
            return;
        }
        self.island_mut().tab = 1;
        self.island_state(State::Expanded)
    }
    /// Instant one-hand toggle (`Alt+\``) that opens the Expanded Notch straight
    /// to the File Shelf, or closes it back to Rest when already expanded.
    pub fn toggle_shelf(&mut self) {
        if let Some(s) = self.screens.iter().position(|sc| {
            sc.notch
                .as_ref()
                .is_some_and(|n| n.1.state == State::Expanded)
        }) {
            self.notch_at = s;
            self.island_state(State::Rest);
        } else {
            self.open_shelf();
        }
    }
    /// Drag cell `i` of display `s`'s Shelf out to wherever it is let go.
    /// The file itself is what is dragged: a capture's picture, a text's
    /// file, or the file a cell points at.
    pub fn drag_out(&mut self, s: usize, i: usize) -> Result<()> {
        let a = self.cell_id(s, i).and_then(|id| self.bar.shelf.get(id));
        let Some(a) = a.cloned() else {
            return Ok(());
        };
        let (id, carries) = (a.id, self.carries(&a));
        let file = a.file.clone().filter(|f| files::allowed(f));
        if file.is_none() && !carries {
            return Ok(());
        }
        let Some((surface, island)) = self.screens[s].notch.as_mut() else {
            return Ok(());
        };
        island.pressed = None;
        island.hover.target = None;
        surface.dirty = true;
        let hwnd = surface.hwnd();
        let card = self.bar.shelf.cells.get(&id).cloned();
        let card = card.map(|c| {
            let middle = (c.width as i32 / 2, c.height as i32 / 2);
            (c, middle)
        });
        match file {
            _ if carries => self.carry_out(hwnd, &a, card),
            Some(file) => self.carry(hwnd, id, file, card),
            None => Ok(()),
        }
    }
    /// Drag card `i` out of Search, the same way as a cell of a Notch.
    pub fn drag_card(&mut self, i: usize) -> Result<()> {
        self.bar.pressed = None;
        self.bar.hover.target = None;
        self.search.dirty = true;
        let hit = self.bar.search.hits.get(i).map(|h| h.id);
        let Some((id, file)) = hit
            .and_then(|id| self.bar.artifact(self.bar.search.entry(id)?))
            .and_then(|a| Some((a.id, a.file.clone()?)))
            .filter(|(_, f)| files::allowed(f))
        else {
            return Ok(());
        };
        let (scale, look) = (self.search.scale, self.palettes[SEARCH]);
        let card = self.bar.card_in_hand(&self.renderer, i, scale, look);
        // Nothing is drawn while the drag lasts, so its place is left empty
        // before it goes.
        self.bar.carry_card(Some(id));
        self.rest(SEARCH)?;
        let done = self.carry(self.search.hwnd(), id, file, card);
        self.bar.carry_card(None);
        self.search.dirty = true;
        done
    }
    /// Hand `file` to the drag, with `card` under the pointer: its picture,
    /// and where in that the pointer holds it.
    fn carry(
        &mut self,
        hwnd: HWND,
        id: u64,
        file: PathBuf,
        card: Option<(Arc<Image>, (i32, i32))>,
    ) -> Result<()> {
        let carried = [(file, false)];
        let outcome = self.hand_over(hwnd, &carried, card, dragout::Wants::Copy);
        // A file moved away is no longer the Shelf's to show.
        if outcome == dragout::Outcome::Moved && !carried[0].0.exists() {
            self.shelf_action(id, Action::Delete)?
        }
        // The drag ran a loop of its own. Catch up with what it missed.
        self.mark_docks();
        self.mark_notches();
        self.refresh_windows();
        self.shelf_tick(now())
    }

    /// Drag files, and wait until they are let go. No Notch takes them back.
    fn hand_over(
        &mut self,
        hwnd: HWND,
        files: &[dragout::Carried],
        card: Option<(Arc<Image>, (i32, i32))>,
        wants: dragout::Wants,
    ) -> dragout::Outcome {
        unsafe {
            let _ = ReleaseCapture();
        }
        drop_target::set_outbound(true);
        let card = card.as_ref().map(|(image, grip)| (&**image, *grip));
        #[cfg(not(test))]
        let outcome = dragout::drag(hwnd, files, card, wants);
        // A test has no pointer to drag with. What it does in place of one is
        // done here.
        #[cfg(test)]
        let outcome = {
            let _ = (hwnd, card);
            carry::tests::let_go(files, wants)
        };
        drop_target::set_outbound(false);
        outcome
    }

    // ---- Files held over a Notch ----

    /// Files came over display `s`'s Notch, or left it. The Notch opens on
    /// its Shelf to take them, and goes back as it stood if they leave.
    pub fn shelf_over(&mut self, s: usize, on: bool) {
        let Some((surface, island)) = self.screens[s].notch.as_mut() else {
            return;
        };
        surface.dirty = true;
        self.hover_open = None;
        island.dropping = on;
        self.notch_at = s;
        if on {
            let shelf = &mut self.bar.shelf;
            if shelf.drop_from.is_none() {
                shelf.drop_from = Some((s, island.state, island.tab))
            }
            island.tab = 1;
            self.island_state(State::Expanded)
        } else if let Some((_, state, tab)) = self.bar.shelf.drop_from.take().filter(|d| d.0 == s) {
            island.tab = tab;
            self.island_state(state)
        }
    }
    /// Files were let go on display `s`'s Notch.
    pub fn shelf_drop(&mut self, s: usize, dropped: Vec<PathBuf>) {
        if let Some((surface, island)) = self.screens[s].notch.as_mut() {
            island.dropping = false;
            surface.dirty = true
        }
        // The Notch stays open, on what was just added.
        self.bar.shelf.drop_from = None;
        match self.uses_files() {
            true => self.shelf_keep(dropped, false),
            false => self.shelf_point_at(dropped),
        }
    }
    /// Each file the Shelf may point at goes on it by itself, once.
    fn shelf_point_at(&mut self, files: Vec<PathBuf>) {
        let Some(store) = &mut self.bar.shelf.store else {
            return;
        };
        let mut added = false;
        for path in files {
            let held = store.rows().any(|a| {
                let is_it = a.file.as_deref() == Some(path.as_path());
                a.kind == Made::File && a.carry.is_none() && is_it
            });
            if !held && files::allowed(&path) {
                match store.add_file(&path) {
                    Ok(_) => added = true,
                    Err(e) => eprintln!("Shelf: {e}"),
                }
            }
        }
        if added {
            self.shelf_changed()
        }
    }

    // ---- Notices ----

    /// The display whose Notch says what just happened: the one the
    /// pointer is on where that has a Notch.
    pub fn notice_screen(&self) -> usize {
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
        }
        self.screens
            .iter()
            .position(|s| {
                s.connected
                    && s.notch_wanted
                    && s.notch.is_some()
                    && (s.rect.left..s.rect.right).contains(&p.x)
                    && (s.rect.top..s.rect.bottom).contains(&p.y)
            })
            .unwrap_or(self.notch_at)
    }
    fn notice_blocked(&self, s: usize) -> bool {
        self.screens
            .get(s)
            .and_then(|screen| screen.notch.as_ref())
            .is_some_and(|(_, i)| matches!(i.state, State::Active | State::Expanded | State::Steps))
    }
    /// The owner can go away before a busy Notch even has room to
    /// display the question. Its completion belongs to that owner alone.
    pub(super) fn windows_prompt(&mut self, owner: isize, kind: usize) {
        use platform_win::shell::Prompt;
        let at = now();
        let found = self.bar.shelf.prompts.iter().position(|p| p.owner == owner);
        if kind == Prompt::Ended as usize {
            if let Some(i) = found {
                self.finish_prompt(i);
                self.launch_notices(at);
            }
            return;
        }
        if found.is_some() {
            return;
        }
        let text = if kind == Prompt::Security as usize {
            "A Windows prompt is waiting for you."
        } else {
            "A Windows prompt is asking for administrator permission."
        };
        let steps = self.deed_steps();
        let step = if kind == Prompt::Setting as usize && steps.running() && !steps.asks() {
            steps
                .run
                .last()
                .filter(|s| s.mark == island::steps::At::Doing)
                .cloned()
        } else {
            None
        };
        if step.is_some() {
            self.deed_now(voice::acts::Line {
                says: text.into(),
                app: None,
                at: voice::acts::At::Doing,
            });
        } else {
            self.announce(&island::notice::spoken(text), false);
        }
        let screen = self.notice_screen();
        self.bar.shelf.prompts.push(PromptNotice {
            owner,
            screen,
            text,
            until: at + 60.,
            step,
        });
        self.launch_notices(at);
    }
    fn finish_prompt(&mut self, index: usize) {
        let prompt = self.bar.shelf.prompts.remove(index);
        if let Some(step) = prompt.step {
            self.restore_prompt_step(prompt.text, step);
        }
        if self.bar.shelf.showing_prompt == Some(prompt.owner) {
            self.end_notice();
        }
    }
    fn launch_notices(&mut self, t: f64) {
        while let Some(i) = self.bar.shelf.prompts.iter().position(|p| p.until <= t) {
            self.finish_prompt(i);
        }
        self.bar
            .shelf
            .pending_launch
            .take_if(|(_, _, until)| *until <= t);
        // The most recent unanswered question takes precedence. If two
        // overlap, closing the second brings back the first.
        if let Some(p) = self
            .bar
            .shelf
            .prompts
            .iter()
            .rev()
            .find(|p| p.step.is_none() && !self.notice_blocked(p.screen))
        {
            if self.bar.shelf.showing_prompt != Some(p.owner) {
                let (owner, screen, text, until) = (p.owner, p.screen, p.text, p.until);
                self.show_notice(screen, text.into());
                self.bar.shelf.showing_prompt = Some(owner);
                self.bar.shelf.notice_until = Some(until);
            }
        } else if let Some((s, text, _)) = self.bar.shelf.pending_launch {
            if !self.notice_blocked(s) {
                self.bar.shelf.pending_launch = None;
                self.show_notice(s, text.into());
            }
        }
    }
    /// Speak at once. A queued launch failure is useful only briefly.
    pub fn launch_notice(&mut self, text: &'static str) {
        let s = self.notice_screen();
        self.announce(&island::notice::spoken(text), false);
        let at = now();
        self.bar.shelf.pending_launch = Some((s, text, at + 10.));
        self.launch_notices(at);
    }
    /// Say something on a resting Notch for a moment: `Saved to Shelf`,
    /// `Copied text`, `Pinned`. A Notch that is open or listening keeps
    /// what it shows.
    pub fn notice(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.announce(&island::notice::spoken(&text), false);
        self.show_notice(self.notice_screen(), text)
    }
    fn show_notice(&mut self, s: usize, text: String) {
        if self.bar.shelf.notice_on.is_some_and(|on| on.0 != s) {
            self.end_notice()
        }
        let Some((surface, island)) = self.screens.get_mut(s).and_then(|x| x.notch.as_mut()) else {
            return;
        };
        if matches!(island.state, State::Active | State::Expanded | State::Steps) {
            return;
        }
        let shelf = &mut self.bar.shelf;
        shelf.showing_prompt = None;
        if shelf.notice_on.is_none() {
            shelf.notice_on = Some((s, island.state))
        }
        shelf.notice_until = Some(now() + island::notice::seconds(&text));
        island.notice = Some(text);
        island.notice_age = 0.;
        island.state = State::Glance;
        island.hover.target = None;
        surface.dirty = true;
        // Behind a full-screen app the Notch comes out to say it.
        let _ = self.reveal(s);
    }
    /// Take the notice down, and put the Notch back as it stood.
    pub fn end_notice(&mut self) {
        self.bar.shelf.showing_prompt = None;
        self.bar.shelf.notice_until = None;
        let Some((s, before)) = self.bar.shelf.notice_on.take() else {
            return;
        };
        if let Some((surface, island)) = self.screens.get_mut(s).and_then(|x| x.notch.as_mut()) {
            if island.notice.take().is_some() && island.state == State::Glance {
                island.state = before
            }
            surface.dirty = true
        }
        let _ = self.reveal(s);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn picture(w: u32, h: u32) -> Image {
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                pixels.extend([(x % 256) as u8, (y % 256) as u8, 7, 255])
            }
        }
        Image {
            width: w,
            height: h,
            pixels,
        }
    }
    #[test]
    fn preview_decodes_a_local_image_and_refuses_broken_or_remote_paths() {
        let dir = std::env::temp_dir().join(format!(
            "sable-image-{}-{}",
            std::process::id(),
            artifacts::now_ms()
        ));
        assert!(files::allowed(&dir));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("thumbnail.PNG");
        std::fs::write(&path, render::encode_png(&picture(1024, 512)).unwrap()).unwrap();
        let info = local_picture(&path).unwrap();
        assert_eq!(info.original, (1024, 512));
        let image = info.image;
        assert_eq!((image.width, image.height), (768, 384));
        std::fs::write(&path, b"broken").unwrap();
        assert!(local_picture(&path).is_none());
        assert!(local_picture(Path::new(r"\\server\share\photo.png")).is_none());
        assert!(!is_picture(Path::new("photo.png.exe")));
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    /// A cell's picture is the middle of the capture at the cell's shape,
    /// whichever way the capture is longer, and never larger than the cell.
    #[test]
    fn cell_pictures_cover_the_cell() {
        for (w, h) in [(5120, 1440), (300, 900), (197, 96), (40, 30)] {
            let cell = cover(&picture(w, h), CELL.0, CELL.1);
            assert!(cell.width <= CELL.0 && cell.height <= CELL.1, "{w}x{h}");
            assert_eq!(
                cell.pixels.len(),
                cell.width as usize * cell.height as usize * 4
            );
            let shape = cell.width as f32 / cell.height as f32;
            assert!(
                (shape - CELL.0 as f32 / CELL.1 as f32).abs() < 0.08,
                "{w}x{h}"
            );
        }
        // Nothing to cut from is not a crash.
        let none = cover(
            &Image {
                width: 0,
                height: 0,
                pixels: vec![],
            },
            CELL.0,
            CELL.1,
        );
        assert_eq!((none.width, none.height), (1, 1))
    }
    /// A capture saved by a worker has its picture, its small picture and
    /// its line; the Shelf shows it under its tag, and Search gets a row
    /// for a picture and a text but none for a file.
    #[test]
    fn captures_reach_the_shelf_and_search() {
        let root = std::env::temp_dir().join(format!("sable-shelf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        if !files::allowed(&root) {
            return;
        }
        let mut shelf = Shelf {
            store: Some(Store::open(&root, storage::save).unwrap()),
            ..Default::default()
        };
        let writer = shelf.writer().unwrap();
        let (shot, png) = save_shot(&writer, &picture(640, 400)).unwrap();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
        assert_eq!((shot.kind, shot.w, shot.h), (Made::Shot, 640, 400));
        assert!(shot.title.starts_with("Screenshot 20"));
        let dir = writer.dir(shot.id);
        let small = render::decode_png(&std::fs::read(dir.join("thumb.png")).unwrap()).unwrap();
        assert!(small.width <= THUMB.0 && small.height <= THUMB.1);
        let back = render::decode_png(&std::fs::read(dir.join("shot.png")).unwrap()).unwrap();
        assert_eq!((back.width, back.height), (640, 400));
        let text = writer
            .text("Invoice 2041\nTotal due 96.40", Some(shot.id))
            .unwrap();
        let store = shelf.store.as_mut().unwrap();
        store.insert(shot.clone());
        store.insert(text.clone());
        let file = store.add_file(&root.join("plan.txt")).unwrap();
        assert!(store.add_file(Path::new(r"D:\Old\plan.txt")).is_err());
        let items = shelf.items();
        assert_eq!(
            items.iter().map(|i| (i.id, i.tag)).collect::<Vec<_>>(),
            [(file.id, "File"), (text.id, "OCR"), (shot.id, "Shot")]
        );
        assert!(items.iter().all(|i| i.thumb.is_none()));
        assert_eq!(full_text(&text), "Invoice 2041\nTotal due 96.40");
        assert_eq!(
            shelf.store.as_ref().unwrap().child(shot.id, Made::Text),
            Some(&text)
        );
        let rows: Vec<_> = [&file, &text, &shot]
            .into_iter()
            .map(|a| row_kind(a.kind))
            .collect();
        assert_eq!(
            rows,
            [
                None,
                Some(search::Kind::Capture),
                Some(search::Kind::Capture)
            ]
        );
        assert_eq!(
            caption(&shot),
            ("Screenshot", "640 × 400".into(), age(shot.at))
        );
        assert_eq!(age(artifacts::now_ms()), "Just now");
        assert_eq!(age(artifacts::now_ms() - 125_000), "2 min ago");
        assert_eq!(age(artifacts::now_ms() - 3 * 3_600_000), "3 h ago");
        // Workers answer and end.
        shelf.spawn(|tx| {
            let _ = tx.send(Ready::Failed("done"));
        });
        let got = shelf.rx.recv_timeout(Duration::from_secs(5));
        assert!(matches!(got, Ok(Ready::Failed("done"))));
        let end = now() + 5.;
        // Those of other tests are none of this Shelf's.
        while Arc::strong_count(&shelf.working) > 1 && now() < end {
            std::thread::sleep(Duration::from_millis(5))
        }
        assert_eq!(Arc::strong_count(&shelf.working), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn shelf_hotkey_toggles_expanded_notch() {
        assert_eq!(HotkeyAction::Shelf.default_shortcut(), "Alt+`");
        let parsed = Shortcut::parse("Alt+Grave").unwrap();
        assert_eq!(parsed.to_string(), "Alt+`");
        assert_eq!(parsed.vk, 0xC0);

        struct ComGuard;
        impl Drop for ComGuard {
            fn drop(&mut self) {
                unsafe { CoUninitialize() }
            }
        }
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        }
        let _com = ComGuard;

        let mut app = App::new(false).expect("app creates surfaces");
        app.island_state(State::Rest);
        assert_eq!(app.island().state, State::Rest);

        app.trigger_hotkey_action(HotkeyAction::Shelf).unwrap();
        assert_eq!(app.island().state, State::Expanded);
        assert_eq!(app.island().tab, 1);

        app.trigger_hotkey_action(HotkeyAction::Shelf).unwrap();
        assert_eq!(app.island().state, State::Rest);
    }
}
