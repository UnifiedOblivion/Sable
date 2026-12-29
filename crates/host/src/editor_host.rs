//! On-demand WebView2 Screenshot Annotation Editor (`sable.exe --editor-host`).
//!
//! Reuses the proven `--settings-host` STA child-process lifecycle,
//! `COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW`, and complete `N -> 0` WebView2
//! teardown on close so Sable carries zero browser processes at rest.

use super::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    io::{BufRead, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc, Arc,
    },
};
use webview2_com::{self as wv, Microsoft::Web::WebView2::Win32::*};
use windows::{
    core::{w, Interface, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Graphics::Gdi::CreateSolidBrush, System::LibraryLoader::GetModuleHandleW, UI::Shell::*,
    },
};

const HOST_WAKE: u32 = WM_APP + 21;
const TO_EDITOR: [&str; 4] = ["init", "saved", "exercise", "capture"];

static READER_THREADS: AtomicUsize = AtomicUsize::new(0);

/// Number of editor IPC reader threads alive now (strictly 0 at rest).
pub fn active_readers() -> usize {
    READER_THREADS.load(Ordering::SeqCst)
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
enum EditorMessage {
    Hydrate,
    Ready,
    SavePng { data: String },
    CopyPng { data: String },
    WindowClose,
    WindowDrag,
    WindowMinimize,
    Rendered,
    Browser { pid: u32 },
    Captured,
    Closed,
}

struct EditorSession {
    child: Child,
    outbox: mpsc::Sender<Vec<u8>>,
    inbox: mpsc::Receiver<EditorMessage>,
    parent_id: Option<u64>,
    title: String,
    init_payload: Option<Value>,
    saving: Option<Arc<()>>,
}

#[derive(Default)]
pub struct Editor {
    session: Option<EditorSession>,
    pub ready: bool,
    pub browser: u32,
    pub captured: bool,
    pub closed: bool,
    pub last_saved_id: Option<u64>,
    pub last_copied: Option<(u32, u32)>,
}

impl Editor {
    pub fn visible(&self) -> bool {
        self.session.is_some()
    }

    pub fn send(&mut self, msg: Value) {
        if let Some(outbox) = self.session.as_ref().map(|s| &s.outbox) {
            let mut buf = Vec::with_capacity(4096);
            if serde_json::to_writer(&mut buf, &msg).is_ok() {
                buf.push(b'\n');
                let _ = outbox.send(buf);
            }
        }
    }

    fn start(
        &mut self,
        parent_id: Option<u64>,
        title: String,
        init_payload: Value,
        proof: Option<&Path>,
    ) -> AnyResult<()> {
        let mut command = Command::new(std::env::current_exe()?);
        command
            .arg("--editor-host")
            .env("WEBVIEW2_DEFAULT_BACKGROUND_COLOR", "FF060607")
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        if let Some(out) = proof {
            command.arg(out);
        }
        let mut child = command.spawn()?;
        let id = unsafe { GetCurrentThreadId() };
        let stream = child.stdout.take().ok_or("Missing editor stdout")?;
        let (tx, inbox) = mpsc::channel();
        struct Guard;
        impl Drop for Guard {
            fn drop(&mut self) {
                READER_THREADS.fetch_sub(1, Ordering::SeqCst);
            }
        }
        READER_THREADS.fetch_add(1, Ordering::SeqCst);
        let spawned = std::thread::Builder::new()
            .name("sable-editor-ipc".into())
            .spawn(move || {
                let _guard = Guard;
                let notify = || unsafe {
                    let _ = PostThreadMessageW(id, native::EDITOR_EVENT, WPARAM(0), LPARAM(0));
                };
                for line in std::io::BufReader::new(stream)
                    .lines()
                    .map_while(std::result::Result::ok)
                {
                    if let Ok(msg) = serde_json::from_str::<EditorMessage>(&line) {
                        if tx.send(msg).is_err() {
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
            return Err("Could not spawn editor IPC thread".into());
        }
        let mut pipe_in = child.stdin.take().ok_or("Missing editor stdin")?;
        let (outbox, out_rx) = mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            for buf in out_rx {
                if let Err(e) = pipe_in.write_all(&buf) {
                    eprintln!("Editor pipe: {e}");
                    break;
                }
                let _ = pipe_in.flush();
            }
        });
        *self = Self {
            session: Some(EditorSession {
                child,
                outbox,
                inbox,
                parent_id,
                title,
                init_payload: None,
                saving: None,
            }),
            ..Default::default()
        };
        // Proactively send the screenshot payload so `--editor-host` can
        // UTF-16 encode it while WebView2 initializes and deliver it on Hydrate.
        self.send(init_payload);
        Ok(())
    }
}

/// Pure-Rust standard Base64 encoder (zero extra crates).
pub(crate) fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::with_capacity(input.len().div_ceil(3) * 4);
    let (chunks, rem) = input.as_chunks::<3>();
    for &[b0, b1, b2] in chunks {
        let triple = ((b0 as u32) << 16) | ((b1 as u32) << 8) | (b2 as u32);
        out.extend_from_slice(&[
            TABLE[((triple >> 18) & 0x3f) as usize],
            TABLE[((triple >> 12) & 0x3f) as usize],
            TABLE[((triple >> 6) & 0x3f) as usize],
            TABLE[(triple & 0x3f) as usize],
        ]);
    }
    match *rem {
        [b0] => {
            let triple = (b0 as u32) << 16;
            out.extend_from_slice(&[
                TABLE[((triple >> 18) & 0x3f) as usize],
                TABLE[((triple >> 12) & 0x3f) as usize],
                b'=',
                b'=',
            ]);
        }
        [b0, b1] => {
            let triple = ((b0 as u32) << 16) | ((b1 as u32) << 8);
            out.extend_from_slice(&[
                TABLE[((triple >> 18) & 0x3f) as usize],
                TABLE[((triple >> 12) & 0x3f) as usize],
                TABLE[((triple >> 6) & 0x3f) as usize],
                b'=',
            ]);
        }
        _ => {}
    }
    String::from_utf8(out).expect("base64 is ASCII")
}

/// Pure-Rust standard Base64 decoder accepting optional `data:image/png;base64,` prefix.
pub(crate) fn base64_decode(raw: &str) -> Option<Vec<u8>> {
    let s = raw
        .trim()
        .strip_prefix("data:image/png;base64,")
        .unwrap_or(raw.trim());
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for b in s.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            break;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32;
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}

impl App {
    /// Open the on-demand WebView2 Annotation Editor for a PNG buffer.
    pub fn open_editor_png(
        &mut self,
        png: &[u8],
        w: u32,
        h: u32,
        parent_id: Option<u64>,
        title: impl Into<String>,
        proof: Option<&Path>,
    ) -> AnyResult<()> {
        if self.visible {
            self.close(false, false)?;
        }
        self.dismiss_popup();
        let title = title.into();
        let data_url = format!("data:image/png;base64,{}", base64_encode(png));
        let payload = json!({
            "init": {
                "dataUrl": data_url,
                "width": w,
                "height": h,
                "title": title,
                "accent": self.bar.prefs.accent,
                "cornerStyle": self.bar.prefs.corner_style,
                "speed": self.bar.prefs.animation_speed,
                "balanced": self.bar.prefs.balanced_motion,
                "focus": self.bar.prefs.desktop_focus(),
                "dither": self.bar.prefs.dither(),
                "contrast": self.bar.prefs.increase_contrast,
                "animateIcons": self.bar.prefs.icon_micro_animations,
                "iconMotion": self.bar.prefs.icon_motion,
                // The editor's own eases follow the same two switches the
                // settings window does.
                "calm": self.reduce || !self.bar.prefs.fades,
            }
        });
        if self.editor.visible() {
            if let Some(sess) = self.editor.session.as_mut() {
                sess.parent_id = parent_id;
                sess.title = title;
                sess.init_payload = Some(payload.clone());
                sess.saving = None;
            }
            self.editor.send(json!({ "focus": true }));
            self.editor.send(payload);
        } else {
            self.editor.start(parent_id, title, payload, proof)?;
        }
        Ok(())
    }

    /// Open the on-demand WebView2 Annotation Editor for an in-memory `Image`.
    pub fn open_editor_image(
        &mut self,
        image: &Image,
        parent_id: Option<u64>,
        title: impl Into<String>,
        proof: Option<&Path>,
    ) -> AnyResult<()> {
        let Some(png) = render::encode_png(image) else {
            self.notice("Couldn’t open the editor. Try again.");
            return Ok(());
        };
        self.open_editor_png(&png, image.width, image.height, parent_id, title, proof)
    }

    /// Drain IPC messages from `--editor-host` (hydrate, copy, save, teardown).
    pub fn editor_messages(&mut self) -> Result<()> {
        use EditorMessage::*;
        while let Some(session) = self.editor.session.as_mut() {
            let msg = match session.inbox.try_recv() {
                Ok(msg) => msg,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    let mut s = self.editor.session.take().unwrap();
                    drop(s.outbox);
                    if let Ok(status) = s.child.wait() {
                        if !status.success() {
                            eprintln!("Editor WebView2 host exited with {status}");
                        }
                    }
                    self.trim_at = Some(now() + 0.8);
                    break;
                }
            };
            match msg {
                Browser { pid } => self.editor.browser = pid,
                Hydrate => {
                    let init = self
                        .editor
                        .session
                        .as_ref()
                        .and_then(|s| s.init_payload.clone());
                    if let Some(payload) = init {
                        self.editor.send(payload);
                    }
                }
                Ready => self.editor.ready = true,
                Captured => self.editor.captured = true,
                Closed => self.editor.closed = true,
                CopyPng { data } => {
                    let ok = base64_decode(&data)
                        .and_then(|png| render::decode_png(&png).map(|img| (img, png)))
                        .is_some_and(|(img, png)| {
                            let ok = self.clip_image(&img, Some(&png));
                            if ok {
                                self.editor.last_copied = Some((img.width, img.height));
                                self.notice("Copied annotated");
                            }
                            ok
                        });
                    self.editor
                        .send(json!({ "saved": { "action": "copy", "ok": ok } }));
                }
                SavePng { data } => {
                    if session.saving.is_some() {
                        continue;
                    }
                    let ticket = Arc::new(());
                    session.saving = Some(ticket.clone());
                    let (parent_id, base_title) = (session.parent_id, session.title.clone());
                    let title = if base_title.starts_with("Annotated ") {
                        base_title
                    } else if base_title.is_empty() {
                        "Annotated Screenshot".into()
                    } else {
                        format!("Annotated {base_title}")
                    };
                    let reply = ticket.clone();
                    let writer = self.bar.shelf.writer();
                    let custom = self.capture_save_preference();
                    if !self.bar.shelf.try_spawn(move |tx| {
                        let saved = writer.and_then(|writer| {
                            let png = base64_decode(&data)?;
                            let img = render::decode_png(&png)?;
                            let (saved, _) = shelf::save_shot_with_meta(
                                &writer,
                                &img,
                                parent_id,
                                Some(&title),
                                custom.as_deref(),
                            )?;
                            Some(saved)
                        });
                        let _ = tx.send(shelf::Ready::Edited(reply, saved));
                    }) {
                        self.editor_saved(ticket, None);
                    }
                }
                WindowClose | WindowDrag | WindowMinimize | Rendered => {}
            }
        }
        Ok(())
    }

    /// The user may have opened another image while the disk was busy.
    /// Finish the Shelf entry in either case, but only close its own editor.
    pub fn editor_saved(&mut self, ticket: Arc<()>, saved: Option<capture_storage::Saved>) {
        let current = self.editor.session.as_mut().is_some_and(|session| {
            session
                .saving
                .take_if(|t| Arc::ptr_eq(t, &ticket))
                .is_some()
        });
        if let Some(saved) = saved {
            let id = saved.artifact.id;
            if let Some(store) = &mut self.bar.shelf.store {
                store.insert(saved.artifact);
            }
            self.shelf_changed();
            self.notice(if saved.fallback {
                capture_storage::FALLBACK
            } else {
                "Saved annotated to Shelf"
            });
            if current {
                self.editor.last_saved_id = Some(id);
                self.editor
                    .send(json!({ "saved": { "action": "save", "ok": true, "id": id } }));
                self.editor.send(json!({ "close": true }));
            }
        } else {
            if current {
                self.editor
                    .send(json!({ "saved": { "action": "save", "ok": false } }));
            }
            self.notice("Couldn’t save your changes. Check your free disk space.");
        }
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_CLOSE {
        PostQuitMessage(0);
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, w, l)
}

fn emit(msg: EditorMessage) {
    let _ = writeln!(
        std::io::stdout(),
        "{}",
        serde_json::to_string(&msg).unwrap()
    );
    let _ = std::io::stdout().flush();
}

fn capture_preview(core: &ICoreWebView2, path: &Path) -> AnyResult<()> {
    let stream = unsafe {
        SHCreateStreamOnFileEx(
            &HSTRING::from(path.as_os_str()),
            (STGM_CREATE | STGM_WRITE | STGM_SHARE_EXCLUSIVE).0,
            0,
            true,
            None,
        )?
    };
    let view = core.clone();
    wv::CapturePreviewCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe {
            view.CapturePreview(
                COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
                &stream,
                &handler,
            )
            .map_err(Into::into)
        }),
        Box::new(|hr| hr),
    )?;
    Ok(())
}

struct Controller(ICoreWebView2Controller);
impl Drop for Controller {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Close();
        }
    }
}

/// Build the embedded single-file HTML booted directly into Sable Editor mode.
fn editor_html() -> windows::core::Result<String> {
    const BOOT: &str =
        r#"<title>Sable Editor</title><script>window.__SABLE_MODE__="editor";</script>"#;
    let base = page::html()?;
    Ok(if base.contains("<title>Sable Settings</title>") {
        base.replacen("<title>Sable Settings</title>", BOOT, 1)
    } else if base.contains("<title>Obsidian Settings</title>") {
        base.replacen("<title>Obsidian Settings</title>", BOOT, 1)
    } else {
        format!(r#"<script>window.__SABLE_MODE__="editor";</script>{base}"#)
    })
}

#[derive(Default)]
struct EditorIncomingMeta {
    close: bool,
    focus: bool,
    to_editor: bool,
}

impl<'de> Deserialize<'de> for EditorIncomingMeta {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = EditorIncomingMeta;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a JSON message")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<EditorIncomingMeta, A::Error> {
                let mut meta = EditorIncomingMeta::default();
                while let Some(key) = map.next_key::<std::borrow::Cow<'de, str>>()? {
                    match key.as_ref() {
                        "close" => {
                            meta.close = matches!(map.next_value::<Value>()?, Value::Bool(true))
                        }
                        "focus" => {
                            meta.focus = matches!(map.next_value::<Value>()?, Value::Bool(true))
                        }
                        other => {
                            if TO_EDITOR.contains(&other) {
                                meta.to_editor = true;
                            }
                            let _ = map.next_value::<serde::de::IgnoredAny>()?;
                        }
                    }
                }
                Ok(meta)
            }
            fn visit_bool<E>(self, _: bool) -> std::result::Result<EditorIncomingMeta, E> {
                Ok(EditorIncomingMeta::default())
            }
            fn visit_i64<E>(self, _: i64) -> std::result::Result<EditorIncomingMeta, E> {
                Ok(EditorIncomingMeta::default())
            }
            fn visit_u64<E>(self, _: u64) -> std::result::Result<EditorIncomingMeta, E> {
                Ok(EditorIncomingMeta::default())
            }
            fn visit_f64<E>(self, _: f64) -> std::result::Result<EditorIncomingMeta, E> {
                Ok(EditorIncomingMeta::default())
            }
            fn visit_str<E>(self, _: &str) -> std::result::Result<EditorIncomingMeta, E> {
                Ok(EditorIncomingMeta::default())
            }
            fn visit_unit<E>(self) -> std::result::Result<EditorIncomingMeta, E> {
                Ok(EditorIncomingMeta::default())
            }
            fn visit_none<E>(self) -> std::result::Result<EditorIncomingMeta, E> {
                Ok(EditorIncomingMeta::default())
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<EditorIncomingMeta, A::Error> {
                while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
                Ok(EditorIncomingMeta::default())
            }
        }
        d.deserialize_any(Visitor)
    }
}

enum EditorCommand {
    Shell {
        meta: EditorIncomingMeta,
        payload: Option<HSTRING>,
    },
    Eof,
}

pub fn host() -> AnyResult<()> {
    let proof: Option<PathBuf> = std::env::args_os()
        .nth(2)
        .map(|p| std::env::current_dir().map(|dir| dir.join(p)))
        .transpose()?;
    let profile = proof
        .clone()
        .or_else(storage::data_dir)
        .ok_or("Missing profile directory")?
        .join("EditorWebView");
    if !files::allowed(&profile) {
        return Err("Invalid Editor WebView profile path".into());
    }
    let profile_h = HSTRING::from(profile.as_os_str());
    let tid = unsafe { GetCurrentThreadId() };
    // Start draining stdin immediately so parent prepush (`init` PNG payload)
    // never blocks on the 4 KB pipe buffer while WebView2 starts up.
    let (commands, incoming) = mpsc::channel::<EditorCommand>();
    let proof_mode = proof.is_some();
    std::thread::spawn(move || {
        for line in std::io::stdin()
            .lock()
            .lines()
            .map_while(std::result::Result::ok)
        {
            if let Ok(meta) = serde_json::from_str::<EditorIncomingMeta>(&line) {
                let payload = (!meta.close && !meta.focus && (proof_mode || meta.to_editor))
                    .then(|| HSTRING::from(line.as_str()));
                if commands
                    .send(EditorCommand::Shell { meta, payload })
                    .is_err()
                {
                    return;
                }
                unsafe {
                    let _ = PostThreadMessageW(tid, HOST_WAKE, WPARAM(0), LPARAM(0));
                }
            }
        }
        let _ = commands.send(EditorCommand::Eof);
        unsafe {
            let _ = PostThreadMessageW(tid, HOST_WAKE, WPARAM(0), LPARAM(0));
        }
    });
    let prep = std::thread::spawn(|| editor_html().map(HSTRING::from));
    unsafe {
        let options: ICoreWebView2EnvironmentOptions =
            wv::CoreWebView2EnvironmentOptions::default().into();
        options.SetAdditionalBrowserArguments(w!("--disable-features=msWebOOUI,msPdfOOUI,Translate,OptimizationHints,MediaRouter,SpareRendererForSitePerProcess,BackForwardCache,HardwareMediaKeyHandling,GlobalMediaControls,AutofillServerCommunication,msEdgeCollections,msEdgeSidebarV2 --disable-background-networking --disable-component-update --disable-sync --disable-extensions --disable-gpu --disable-software-rasterizer --in-process-gpu --num-raster-threads=1 --renderer-process-limit=1 --disk-cache-size=1 --media-cache-size=1 --js-flags=--optimize-for-size"))?;
        let (env_tx, env_rx) = mpsc::channel();
        let env_handler =
            wv::CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |hr, env| {
                let _ = env_tx.send(hr.map(|()| env));
                let _ = PostThreadMessageW(tid, HOST_WAKE, WPARAM(0), LPARAM(0));
                Ok(())
            }));
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &profile_h,
            &options,
            &env_handler,
        )?;

        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let background = Brush(CreateSolidBrush(COLORREF(0x070606)));
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            hbrBackground: background.0,
            lpszClassName: w!("Sable.Editor"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(windows::core::Error::from_thread().into());
        }
        let mut monitor = Monitor::current(false)?;
        let (logical_w, logical_h) = (1120.0f32, 780.0f32);
        let fit = ((monitor.work.right - monitor.work.left) as f32 / logical_w)
            .min((monitor.work.bottom - monitor.work.top) as f32 / logical_h);
        monitor.scale = if proof.is_some() {
            1.5f32.min(fit).max(1.0)
        } else {
            monitor.scale.min(fit)
        };
        let rect = monitor.rect(logical_w, logical_h, 0.5);
        // Declare first so the window is destroyed before both HICONs.
        let icons = native::WindowIcons::new()?;
        let window = Window(CreateWindowExW(
            WS_EX_APPWINDOW,
            class.lpszClassName,
            w!("Sable Editor"),
            WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            None,
            None,
            Some(instance),
            None,
        )?);
        let hwnd = window.0;
        icons.install(hwnd);
        platform_win::rounded(hwnd);

        let env = loop {
            match env_rx.try_recv() {
                Ok(res) => break res?.ok_or("Editor WebView2 environment missing")?,
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Err("Editor WebView2 environment channel closed".into())
                }
                Err(mpsc::TryRecvError::Empty) => {
                    let mut msg = MSG::default();
                    if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                        return Err("Editor WebView2 environment wait interrupted".into());
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        };
        let create = env.clone();
        let (tx, rx) = mpsc::channel();
        wv::CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |cb| {
                create
                    .CreateCoreWebView2Controller(hwnd, &cb)
                    .map_err(Into::into)
            }),
            Box::new(move |hr, ctl| {
                hr?;
                let _ = tx.send(ctl);
                Ok(())
            }),
        )?;
        let ctl = Controller(rx.recv()?.ok_or("Editor WebView2 controller missing")?);
        let core = ctl.0.CoreWebView2()?;
        ctl.0
            .cast::<ICoreWebView2Controller2>()?
            .SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                A: 255,
                R: 6,
                G: 6,
                B: 7,
            })?;
        let dpi = ctl.0.cast::<ICoreWebView2Controller3>()?;
        dpi.SetShouldDetectMonitorScaleChanges(false)?;
        dpi.SetRasterizationScale(monitor.scale as f64)?;
        drop(dpi);
        let mut client = RECT::default();
        GetClientRect(hwnd, &mut client)?;
        ctl.0.SetBounds(client)?;
        ctl.0.SetIsVisible(true)?;
        core.cast::<ICoreWebView2_19>()?
            .SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW)?;
        let settings = core.Settings()?;
        settings.SetIsStatusBarEnabled(false)?;
        settings.SetIsZoomControlEnabled(false)?;
        settings.SetAreDefaultContextMenusEnabled(false)?;
        settings.SetAreDevToolsEnabled(false)?;
        settings.SetIsBuiltInErrorPageEnabled(false)?;
        settings
            .cast::<ICoreWebView2Settings3>()?
            .SetAreBrowserAcceleratorKeysEnabled(false)?;
        let s4 = settings.cast::<ICoreWebView2Settings4>()?;
        s4.SetIsGeneralAutofillEnabled(false)?;
        s4.SetIsPasswordAutosaveEnabled(false)?;
        drop(s4);
        settings
            .cast::<ICoreWebView2Settings5>()?
            .SetIsPinchZoomEnabled(false)?;
        settings
            .cast::<ICoreWebView2Settings6>()?
            .SetIsSwipeNavigationEnabled(false)?;
        drop(settings);

        let mut pid = 0;
        core.BrowserProcessId(&mut pid)?;
        emit(EditorMessage::Browser { pid });

        let (tx, events) = mpsc::channel();
        let mut token = 0;
        let mut nav_token = 0;
        let first = std::cell::Cell::new(true);
        core.add_NavigationStarting(
            &wv::NavigationStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    if !first.replace(false) {
                        args.SetCancel(true)?;
                    }
                }
                Ok(())
            })),
            &mut nav_token,
        )?;
        let html = prep
            .join()
            .map_err(|_| "Editor document preparation failed")??;
        let document = crate::embedded::Document::new(html);
        core.add_WebMessageReceived(
            &wv::WebMessageReceivedEventHandler::create(Box::new(move |from, args| {
                if let Some(args) = args {
                    let mut data = PWSTR::null();
                    args.WebMessageAsJson(&mut data)?;
                    let raw = wv::take_pwstr(data);
                    if document.deliver(&raw, from.as_ref()) {
                        return Ok(());
                    }
                    if raw.contains("startup_error") {
                        eprintln!("Editor startup: {raw}");
                    }
                    if let Ok(msg) = serde_json::from_str::<EditorMessage>(&raw) {
                        let _ = tx.send(msg);
                        PostThreadMessageW(tid, HOST_WAKE, WPARAM(0), LPARAM(0))?;
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;

        let mut hydrated = false;
        let mut pre_hydrate: Vec<HSTRING> = Vec::new();
        let mut quit = false;
        let drain_incoming = |hydrated: bool, pre_hydrate: &mut Vec<HSTRING>| -> AnyResult<bool> {
            for cmd in incoming.try_iter() {
                match cmd {
                    EditorCommand::Eof => return Ok(true),
                    EditorCommand::Shell { meta, payload } => {
                        if meta.close {
                            return Ok(true);
                        } else if meta.focus {
                            let _ = ShowWindow(hwnd, SW_RESTORE);
                            let _ = SetForegroundWindow(hwnd);
                        } else if let Some(payload) = payload {
                            if hydrated {
                                core.PostWebMessageAsJson(&payload)?;
                            } else {
                                pre_hydrate.push(payload);
                            }
                        }
                    }
                }
            }
            Ok(false)
        };
        if drain_incoming(hydrated, &mut pre_hydrate)? {
            quit = true;
        }

        if !quit {
            core.NavigateToString(crate::embedded::LOADER)?;
        }
        let mut msg = MSG::default();
        'host: while !quit && GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_KEYDOWN && msg.wParam.0 == VK_ESCAPE.0 as usize {
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
            if drain_incoming(hydrated, &mut pre_hydrate)? {
                break 'host;
            }
            for event in events.try_iter() {
                use EditorMessage::*;
                match event {
                    WindowClose => break 'host,
                    WindowDrag => {
                        let _ = ReleaseCapture();
                        PostMessageW(
                            Some(hwnd),
                            WM_NCLBUTTONDOWN,
                            WPARAM(HTCAPTION as usize),
                            LPARAM(GetMessagePos() as isize),
                        )?;
                    }
                    WindowMinimize => {
                        let _ = ShowWindow(hwnd, SW_MINIMIZE);
                    }
                    Ready => {
                        let _ = ShowWindow(
                            hwnd,
                            if proof.is_some() {
                                SW_SHOWNOACTIVATE
                            } else {
                                SW_SHOW
                            },
                        );
                        if proof.is_none() {
                            let _ = SetForegroundWindow(hwnd);
                            ctl.0
                                .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)?;
                        }
                        emit(Ready);
                    }
                    Rendered => {
                        if let Some(out) = proof.as_ref() {
                            capture_preview(&core, &out.join("phase2c_annotation_editor.png"))?;
                            emit(Captured);
                        }
                    }
                    Hydrate => {
                        if drain_incoming(false, &mut pre_hydrate)? {
                            break 'host;
                        }
                        hydrated = true;
                        for msg in pre_hydrate.drain(..) {
                            core.PostWebMessageAsJson(&msg)?;
                        }
                        emit(Hydrate);
                    }
                    SavePng { .. } | CopyPng { .. } => emit(event),
                    _ => {}
                }
            }
        }
        core.remove_WebMessageReceived(token)?;
        core.remove_NavigationStarting(nav_token)?;
        drop(core);
        drop(ctl);
        drop(env);
        drop(window);
        let _ = UnregisterClassW(class.lpszClassName, Some(instance));
        emit(EditorMessage::Closed);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_and_editor_ipc_roundtrip() {
        for bytes in [
            b"".as_slice(),
            b"f",
            b"fo",
            b"foo",
            b"Sable Editor PNG\x00\x01\xff\x89",
        ] {
            let enc = base64_encode(bytes);
            assert_eq!(base64_decode(&enc).as_deref(), Some(bytes));
            let with_prefix = format!("data:image/png;base64,{enc}");
            assert_eq!(base64_decode(&with_prefix).as_deref(), Some(bytes));
        }
        assert!(base64_decode("not valid @@@").is_none());

        let m = EditorMessage::SavePng {
            data: "iVBORw0KGgo=".into(),
        };
        let wire = serde_json::to_string(&m).unwrap();
        assert_eq!(serde_json::from_str::<EditorMessage>(&wire).unwrap(), m);
        assert!(serde_json::from_str::<EditorMessage>(r#"{"cmd":"save_png","extra":1}"#).is_err());
        assert!(editor_html().unwrap().contains("__SABLE_MODE__"));
    }
}
