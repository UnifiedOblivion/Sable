//! One foreground snapshot per utterance. Never persist pixels, window titles or UIA text.
pub(crate) use platform_win::hands::sealed as blocked;
use platform_win::{
    hands,
    preferences::{Preferences, ScreenContextMode},
    Bitmap, MemoryDc,
};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use windows::{
    core::Result,
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::WinRT::*,
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
};

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub enum ScreenContextState {
    #[default]
    Off,
    Protected,
    LocalOcr,
    Active,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppStyle {
    #[default]
    Neutral,
    Technical,
    Email,
    Chat,
}
impl AppStyle {
    pub fn instruction(self) -> &'static str {
        match self {
            Self::Neutral => "",
            Self::Technical => "Preserve identifiers, paths and technical punctuation.",
            Self::Email => "Write crisp email prose.",
            Self::Chat => "Keep conversational phrasing direct and natural.",
        }
    }
}

/// One explicitly chosen crop. Keep image data out of logs and serialized prompts.
#[derive(Clone)]
pub struct Crop(std::sync::Arc<str>);
impl std::fmt::Debug for Crop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Selected image")
    }
}
impl Crop {
    pub fn png(encoded: String) -> Self {
        Self(encoded.into())
    }
    pub(crate) fn encoded(&self) -> &str {
        &self.0
    }
}

#[derive(Default, Clone, Debug)]
pub struct ScreenContext {
    pub crop: Option<Crop>,
    pub state: ScreenContextState,
    pub app: String,
    /// Local insertion constraint. Never sent as screen data.
    pub single_line: bool,
    pub field_lines: platform_win::insert::FieldLines,
    pub selection: String,
    /// Ephemeral UI Automation identity. Never included in the model prompt.
    pub edit_field: Vec<i32>,
    pub edit_offset: Option<usize>,
    pub terms: Vec<String>,
    pub before_caret: String,
    pub snippet: String,
    pub style: AppStyle,
}

impl ScreenContext {
    pub fn permits_lines(&self) -> bool {
        !self.single_line
            && !self
                .field_lines
                .restricts(&self.app, self.selection.contains(['\r', '\n']))
            && !(self.app.is_empty() && self.style == AppStyle::Technical)
    }
    pub fn from_crop(crop: Crop) -> Self {
        Self {
            crop: Some(crop),
            ..Default::default()
        }
    }
    /// LocalOcr provides spelling hints without enabling automatic screen
    /// prompts or sharing a list of recognized words with a cloud service.
    pub fn from_local_ocr(text: &str) -> Self {
        Self {
            state: ScreenContextState::LocalOcr,
            terms: terms(text),
            ..Default::default()
        }
    }
    pub fn badge(&self) -> String {
        match self.state {
            ScreenContextState::Off => String::new(),
            ScreenContextState::Protected => "Protected".into(),
            ScreenContextState::LocalOcr if self.terms.is_empty() => "No spelling hints".into(),
            ScreenContextState::LocalOcr => "Local OCR".into(),
            ScreenContextState::Active => self.app.clone(),
        }
    }
    pub fn prompt(&self) -> String {
        if self.state != ScreenContextState::Active || self.crop.is_some() {
            return String::new();
        }
        let mut v = serde_json::json!({"Active app":self.app,"Before cursor":self.before_caret,"On-screen terms":self.terms});
        if !self.snippet.is_empty() {
            v["Visible snippet"] = self.snippet.clone().into()
        }
        v.to_string()
    }
    /// Whether the text before the caret stops in the middle of a sentence
    /// that a take carries on.
    pub fn continues(&self) -> bool {
        !self.before_caret.trim().is_empty()
            && !self.before_caret.ends_with('\n')
            && !self.before_caret.trim_end().ends_with(['.', '?', '!'])
    }
    pub fn vocabulary(&self) -> String {
        self.terms
            .iter()
            .take(24)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
            .chars()
            .take(600)
            .collect()
    }
}

fn friendly(exe: &str) -> (&str, AppStyle) {
    let app = match exe {
        "t3 code" | "t3code" => "T3 Code",
        "windsurf" => "Windsurf",
        "thunderbird" => "Thunderbird",
        "zed" => "Zed",
        "code" => "VS Code",
        "cursor" => "Cursor",
        "slack" => "Slack",
        "discord" => "Discord",
        "outlook" | "olk" => "Outlook",
        "chrome" => "Chrome",
        "msedge" => "Edge",
        "vivaldi" => "Vivaldi",
        "windowsterminal" | "wt" => "Windows Terminal",
        "powershell" | "pwsh" => "PowerShell",
        "winword" => "Word",
        "teams" | "ms-teams" => "Teams",
        "notion" => "Notion",
        "firefox" => "Firefox",
        _ => exe,
    };
    let style = match app {
        "T3 Code" | "Windsurf" | "Zed" | "VS Code" | "Cursor" | "Windows Terminal"
        | "PowerShell" => AppStyle::Technical,
        "Outlook" | "Thunderbird" => AppStyle::Email,
        "Slack" | "Discord" | "Teams" => AppStyle::Chat,
        _ => AppStyle::Neutral,
    };
    (app, style)
}

fn last_sentence(text: &str) -> String {
    let end = text.trim_end();
    let start = end
        .match_indices(['.', '!', '?', '\n'])
        .rev()
        .find_map(|(i, _)| {
            let tail = &end[i + 1..];
            (!tail.is_empty()
                && (tail.starts_with(char::is_whitespace) || end.as_bytes()[i] == b'\n'))
                .then_some(i + 1)
        })
        .unwrap_or(0);
    let tail = text[start..].trim_start();
    tail[tail.char_indices().rev().nth(199).map_or(0, |x| x.0)..].to_string()
}

fn terms(text: &str) -> Vec<String> {
    let mut terms = Vec::new();
    for word in text.split_whitespace() {
        let w = word.trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '/' | '\\'));
        if !(3..=64).contains(&w.len())
            || !w.contains(char::is_alphabetic)
            || !w.contains(|c: char| c.is_uppercase() || "_.\\/-".contains(c))
            || w.contains(['@', '?', '=', '&'])
            || w.contains("://")
            || !w
                .chars()
                .all(|c| c.is_alphanumeric() || "_.:/\\-".contains(c))
        {
            continue;
        }
        let key = w.to_lowercase();
        if matches!(
            key.as_str(),
            "the"
                | "and"
                | "for"
                | "your"
                | "you"
                | "this"
                | "that"
                | "from"
                | "with"
                | "what"
                | "when"
                | "how"
                | "are"
                | "file"
                | "edit"
                | "view"
                | "help"
                | "search"
                | "window"
                | "open"
                | "close"
                | "settings"
                | "button"
                | "menu"
                | "tab"
                | "new"
                | "save"
                | "home"
                | "tools"
                | "copy"
                | "paste"
                | "select"
                | "all"
                | "back"
                | "next"
                | "cancel"
                | "minimize"
                | "maximize"
                | "more"
                | "sign"
                | "page"
                | "title"
                | "bar"
                | "address"
                | "document"
                | "click"
                | "press"
                | "control"
        ) || terms.iter().any(|s: &String| s.eq_ignore_ascii_case(w))
        {
            continue;
        }
        terms.push(w.to_owned());
        if terms.len() == 256 {
            break;
        }
    }
    // Preserve reading order on small surfaces. Keep distinctive names from
    // falling behind the first toolbar's worth of title-cased words.
    if terms.len() > 50 {
        terms.sort_by_key(|w| {
            !w.chars()
                .skip(1)
                .any(|c| c.is_uppercase() || c.is_ascii_digit() || c == '_')
        });
        terms.truncate(50);
    }
    terms
}

fn snapshot(p: &Preferences, exe: &str, title: &str, before: &str, visible: &str) -> ScreenContext {
    let (app, style) = friendly(exe);
    let before = last_sentence(before);
    let mut names = terms(&format!("{before}\n{title}\n{visible}"));
    if app != exe && !names.iter().any(|n| n.eq_ignore_ascii_case(app)) {
        names.insert(0, app.to_owned());
        names.truncate(50);
    }
    ScreenContext {
        crop: None,
        state: ScreenContextState::Active,
        app: app.chars().take(18).collect(),
        single_line: platform_win::insert::line_sensitive(exe),
        field_lines: Default::default(),
        selection: String::new(),
        edit_field: Vec::new(),
        edit_offset: None,
        terms: names,
        before_caret: before,
        style: if p.screen_context_auto_style {
            style
        } else {
            AppStyle::Neutral
        },
        snippet: if p.screen_context_mode == ScreenContextMode::FullSnippet {
            visible
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(1200)
                .collect()
        } else {
            String::new()
        },
    }
}

/// Verify a deliberate dictation destination change without reading the field's content.
/// UI Automation runs off the capture and UI threads. A late check never redirects a paste.
pub fn redirect_target(
    target: &platform_win::insert::WindowIdentity,
    p: &Preferences,
) -> std::sync::mpsc::Receiver<()> {
    let (hwnd, process) = (target.hwnd, target.process.clone());
    let (tx, rx) = std::sync::mpsc::channel();
    let excluded = p.screen_context_excluded_apps.clone();
    let _ = std::thread::Builder::new()
        .name("sable-dictation-focus".into())
        .spawn(move || unsafe {
            use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
            if RoInitialize(RO_INIT_MULTITHREADED).is_err() {
                return;
            }
            let check = || -> Option<bool> {
                let exe = Path::new(&process).file_stem()?.to_str()?.to_lowercase();
                let mut buf = [0u16; 1024];
                let len = GetWindowTextW(HWND(hwnd as _), &mut buf);
                if len <= 0
                    || blocked(
                        &exe,
                        &String::from_utf16_lossy(&buf[..len as usize]),
                        false,
                        &excluded,
                    )
                {
                    return None;
                }
                let a: IUIAutomation =
                    CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
                if let Ok(a2) = windows::core::Interface::cast::<IUIAutomation2>(&a) {
                    let _ = a2.SetConnectionTimeout(200);
                    let _ = a2.SetTransactionTimeout(200);
                }
                let el = a.GetFocusedElement().ok()?;
                if el.CurrentIsPassword().ok()?.as_bool()
                    || !el.CurrentIsEnabled().ok()?.as_bool()
                    || !el.CurrentHasKeyboardFocus().ok()?.as_bool()
                {
                    return None;
                }
                let can_write = el
                    .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    .map_or_else(
                        |_| {
                            el.CurrentControlType().is_ok_and(|id| {
                                id == UIA_EditControlTypeId || id == UIA_DocumentControlTypeId
                            }) && el
                                .GetCurrentPatternAs::<IUIAutomationTextPattern2>(
                                    UIA_TextPattern2Id,
                                )
                                .is_ok()
                        },
                        |v| v.CurrentIsReadOnly().is_ok_and(|b| !b.as_bool()),
                    );
                Some(
                    can_write
                        && GetForegroundWindow() == HWND(hwnd as _)
                        && a.CompareElements(&el, &a.GetFocusedElement().ok()?)
                            .ok()?
                            .as_bool(),
                )
            };
            if check() == Some(true) {
                let _ = tx.send(());
            }
            RoUninitialize();
        });
    rx
}

static BUSY: AtomicBool = AtomicBool::new(false);

pub fn capture(p: &Preferences, target: Option<&(isize, u32, String)>) -> ScreenContext {
    capture_for(p, target, false)
}

pub(crate) fn capture_for(
    p: &Preferences,
    target: Option<&(isize, u32, String)>,
    edit: bool,
) -> ScreenContext {
    if crate::simulated() || BUSY.swap(true, Ordering::AcqRel) {
        return ScreenContext::default();
    }
    struct Guard(bool);
    impl Drop for Guard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { RoUninitialize() }
            }
            BUSY.store(false, Ordering::Release);
        }
    }
    let guard = Guard(unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok());
    if p.screen_context_mode == ScreenContextMode::Off {
        let mut screen = ScreenContext::default();
        if guard.0 && target.is_some() {
            screen.field_lines = platform_win::insert::focused_lines();
        }
        return screen;
    }
    target
        .and_then(|t| {
            if guard.0 {
                unsafe { read_window(p, t, edit) }
            } else {
                None
            }
        })
        .unwrap_or_else(|| ScreenContext {
            state: ScreenContextState::Protected,
            ..Default::default()
        })
}

// A window can host multiple editors with identical selections. Recheck the
// UIA runtime ID as well as the selected text before releasing a replacement.
unsafe fn field_id(focus: &IUIAutomationElement) -> Option<Vec<i32>> {
    use windows::Win32::System::Ole::*;
    let id = focus.GetRuntimeId().ok()?;
    if id.is_null() {
        return None;
    }
    let read = || {
        if SafeArrayGetDim(id) != 1 || SafeArrayGetElemsize(id) != 4 {
            return None;
        }
        let first = SafeArrayGetLBound(id, 1).ok()?;
        let last = SafeArrayGetUBound(id, 1).ok()?;
        if !(0..128).contains(&last.checked_sub(first)?) {
            return None;
        }
        (first..=last)
            .map(|i| {
                let mut value = 0i32;
                SafeArrayGetElement(id, &i, (&raw mut value).cast()).ok()?;
                Some(value)
            })
            .collect()
    };
    let values = read();
    let _ = SafeArrayDestroy(id);
    values
}

// Some standard Win32 EDIT controls have no UIA TextPattern. Read only
// through the selection end into a temporary buffer. No simulated Copy,
// cross-process pointers in private messages, or clipboard access.
unsafe fn standard_edit(hwnd: HWND) -> Option<(String, Option<usize>)> {
    use windows::Win32::UI::Controls::{EM_GETPASSWORDCHAR, EM_GETSEL};
    let mut class = [0u16; 16];
    let n = GetClassNameW(hwnd, &mut class) as usize;
    let name = String::from_utf16_lossy(&class[..n]).to_ascii_lowercase();
    if !(name == "edit" || name.starts_with("richedit"))
        || GetWindowLongW(hwnd, GWL_STYLE) & (ES_PASSWORD | ES_READONLY) != 0
    {
        return None;
    }
    let query = |msg, w, l| {
        let mut out = 0;
        let ok = SendMessageTimeoutW(
            hwnd,
            msg,
            WPARAM(w),
            LPARAM(l),
            SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
            150,
            Some(&mut out),
        );
        (ok.0 != 0).then_some(out)
    };
    if query(EM_GETPASSWORDCHAR, 0, 0)? != 0 {
        return None;
    }
    let range = query(EM_GETSEL, 0, 0)?;
    let (from, to) = (range & 0xffff, (range >> 16) & 0xffff);
    if to <= from || to - from > 8000 || to == 0xffff {
        return None;
    }
    let mut buffer = vec![0u16; to + 1];
    if query(WM_GETTEXT, buffer.len(), buffer.as_mut_ptr() as isize)? != to
        || query(EM_GETSEL, 0, 0)? != range
    {
        return None;
    }
    let text = String::from_utf16(&buffer[from..to]).ok()?;
    (!text.trim().is_empty()).then_some((text, Some(from)))
}

unsafe fn selected_text(focus: &IUIAutomationElement) -> Option<(String, Option<usize>)> {
    if focus.CurrentIsPassword().ok()?.as_bool() {
        return None;
    }
    let via_pattern = || {
        let pattern = focus
            .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            .ok()?;
        let selected = pattern.GetSelection().ok()?;
        if selected.Length().ok()? != 1 {
            return None;
        }
        let text = selected.GetElement(0).ok()?.GetText(8001).ok()?.to_string();
        (!text.trim().is_empty() && text.encode_utf16().count() <= 8000).then_some((text, None))
    };
    via_pattern().or_else(|| standard_edit(focus.CurrentNativeWindowHandle().ok()?))
}

unsafe fn read_window(
    p: &Preferences,
    target: &(isize, u32, String),
    edit: bool,
) -> Option<ScreenContext> {
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    let hwnd = HWND(target.0 as _);
    let image = Path::new(&target.2).file_name()?.to_str()?.to_lowercase();
    let exe = image.strip_suffix(".exe").unwrap_or(&image);
    if blocked(exe, "", false, &p.screen_context_excluded_apps) {
        return None;
    }
    let check = || {
        if GetForegroundWindow() != hwnd {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != target.1 {
            return None;
        }
        let mut buf = [0u16; 2048];
        let len = GetWindowTextW(hwnd, &mut buf) as usize;
        if len == 0 || len >= buf.len() - 1 {
            return None;
        }
        let title = String::from_utf16_lossy(&buf[..len]);
        (!blocked(exe, &title, false, &p.screen_context_excluded_apps)).then_some(title)
    };
    let title = check()?;
    let a: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
    if let Ok(a2) = windows::core::Interface::cast::<IUIAutomation2>(&a) {
        let _ = a2.SetConnectionTimeout(250);
        let _ = a2.SetTransactionTimeout(250);
    }
    // Some versions of Chrome say that a window is private only here, and not
    // in its title.
    let root = a.ElementFromHandle(hwnd).ok()?;
    let name = root.CurrentName().ok()?.to_string();
    if blocked(exe, &name, false, &p.screen_context_excluded_apps) {
        return None;
    }
    // Others say it further inside. That it shows passwords or cards stands in
    // the address of the page: Firefox calls that page "Settings". Where one
    // of the two cannot be told, nothing is read: the words do without it.
    // Browsers make what can be read only when they are asked for the first
    // time: Chrome in a tenth of a second, Vivaldi in up to half of one.
    if hands::is_browser(exe) {
        let end = Instant::now() + Duration::from_millis(600);
        let open = loop {
            let private = hands::private_inside(&a, &root, exe).ok()?;
            let sealed = hands::sealed_inside(&a, &root).ok()?;
            if private == Some(true) || sealed == Some(true) {
                return None;
            }
            let told = private.is_some() && sealed.is_some();
            if told || Instant::now() >= end {
                break told;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        if !open {
            return None;
        }
    }
    let focus = a.GetFocusedElement().ok()?;
    let safe = || {
        check().as_ref() == Some(&title)
            && a.GetFocusedElement().is_ok_and(|el| {
                el.CurrentIsPassword().is_ok_and(|b| !b.as_bool())
                    && a.CompareElements(&focus, &el).is_ok_and(|b| b.as_bool())
            })
    };
    if !safe() {
        return None;
    }
    let field = |mut context: ScreenContext| {
        let aria = focus
            .CurrentAriaProperties()
            .unwrap_or_default()
            .to_string()
            .to_ascii_lowercase();
        let class = focus
            .CurrentClassName()
            .unwrap_or_default()
            .to_string()
            .to_ascii_lowercase();
        context.field_lines = platform_win::insert::FieldLines::classify(
            &class,
            &aria,
            focus.CurrentControlType().ok() == Some(UIA_EditControlTypeId),
        );
        context
    };
    if edit {
        // WebView and Chromium often focus a child while the text provider
        // belongs to the surrounding document. Keep both identities for Apply.
        let mut node = focus.clone();
        let mut identity = field_id(&focus)?;
        let mut found = selected_text(&node);
        if found.is_none() {
            let walker = a.ControlViewWalker().ok()?;
            for _ in 0..4 {
                node = walker.GetParentElement(&node).ok()?;
                if node.CurrentIsPassword().ok()?.as_bool()
                    || node.CurrentProcessId().ok()? != focus.CurrentProcessId().ok()?
                {
                    return None;
                }
                let role = node.CurrentControlType().ok()?;
                if role == UIA_WindowControlTypeId {
                    break;
                }
                if role == UIA_EditControlTypeId || role == UIA_DocumentControlTypeId {
                    found = selected_text(&node);
                    if found.is_some() {
                        identity.push(-1);
                        identity.extend(field_id(&node)?);
                        break;
                    }
                }
            }
        }
        let (selection, edit_offset) = found?;
        if !safe() {
            return None;
        }
        return Some(field(ScreenContext {
            selection,
            edit_offset,
            edit_field: identity,
            ..snapshot(p, exe, "", "", "")
        }));
    }
    let before = caret(&focus).unwrap_or_default();
    let mut visible = String::new();
    let mut can_ocr = true;
    if let (Ok(root), Ok(walker)) = (a.ElementFromHandle(hwnd), a.ControlViewWalker()) {
        let deadline = Instant::now() + Duration::from_millis(450);
        let mut stack = vec![(root, 0)];
        for _ in 0..128 {
            let Some((el, depth)) = stack.pop() else {
                break;
            };
            if Instant::now() > deadline || visible.len() > 16000 || GetForegroundWindow() != hwnd {
                break;
            }
            if depth > 0 {
                if let Ok(next) = walker.GetNextSiblingElement(&el) {
                    stack.push((next, depth))
                }
            }
            if !el.CurrentIsPassword().is_ok_and(|b| !b.as_bool()) {
                can_ocr = false;
                continue;
            }
            if !el.CurrentIsOffscreen().is_ok_and(|b| !b.as_bool())
                || [
                    UIA_ScrollBarControlTypeId,
                    UIA_ToolTipControlTypeId,
                    UIA_MenuControlTypeId,
                    UIA_MenuItemControlTypeId,
                    UIA_MenuBarControlTypeId,
                    UIA_ToolBarControlTypeId,
                ]
                .contains(&el.CurrentControlType().ok()?)
            {
                continue;
            }
            if let Ok(name) = el.CurrentName() {
                visible.extend(name.to_string().chars().take(600));
                visible.push('\n');
            }
            if let Ok(tp) = el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) {
                if let Ok(ranges) = tp.GetVisibleRanges() {
                    for i in 0..ranges.Length().unwrap_or(0).min(4) {
                        if let Ok(text) = ranges.GetElement(i).and_then(|r| r.GetText(1600)) {
                            visible.push_str(&text.to_string());
                            visible.push('\n');
                        }
                    }
                }
            }
            if depth < 14 {
                if let Ok(child) = walker.GetFirstChildElement(&el) {
                    stack.push((child, depth + 1))
                }
            }
        }
    }
    if p.screen_context_ocr_fallback
        && can_ocr
        && visible
            .chars()
            .filter(|c| c.is_alphabetic())
            .take(300)
            .count()
            < 300
        && safe()
    {
        if let Ok(text) = ocr(hwnd) {
            visible.push_str(&text)
        }
    }
    safe().then(|| field(snapshot(p, exe, &title, &before, &visible)))
}

unsafe fn caret(el: &IUIAutomationElement) -> Result<String> {
    let pattern = el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)?;
    let caret = pattern.GetSelection()?.GetElement(0)?;
    let span = caret.Clone()?;
    span.MoveEndpointByRange(
        TextPatternRangeEndpoint_End,
        &caret,
        TextPatternRangeEndpoint_Start,
    )?;
    span.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -200)?;
    Ok(span.GetText(200)?.to_string())
}

unsafe fn ocr(hwnd: HWND) -> Result<String> {
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
    let mut rect = RECT::default();
    GetWindowRect(hwnd, &mut rect)?;
    let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
    if width < 1 || height < 1 {
        return Ok(String::new());
    }
    let scale =
        (OcrEngine::MaxImageDimension()?.min(1920) as f32 / width.max(height) as f32).min(1.);
    let (w, h) = (
        (width as f32 * scale) as i32,
        (height as f32 * scale) as i32,
    );
    let writer = DataWriter::new()?;
    {
        struct WindowDc(HWND, HDC);
        impl Drop for WindowDc {
            fn drop(&mut self) {
                unsafe {
                    ReleaseDC(Some(self.0), self.1);
                }
            }
        }
        let src = WindowDc(hwnd, GetWindowDC(Some(hwnd)));
        if src.1.is_invalid() {
            return Ok(String::new());
        }
        let dc = MemoryDc(CreateCompatibleDC(Some(src.1)));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as _,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bmp = Bitmap(CreateDIBSection(
            Some(dc.0),
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            None,
            0,
        )?);
        let old = SelectObject(dc.0, bmp.0.into());
        if old.is_invalid() || bits.is_null() {
            return Ok(String::new());
        }
        SetStretchBltMode(dc.0, HALFTONE);
        let ok = StretchBlt(dc.0, 0, 0, w, h, Some(src.1), 0, 0, width, height, SRCCOPY);
        SelectObject(dc.0, old);
        ok.ok()?;
        GdiFlush().ok()?;
        writer.WriteBytes(std::slice::from_raw_parts(
            bits.cast(),
            (w * h * 4) as usize,
        ))?;
    }
    let bmp = SoftwareBitmap::CreateCopyFromBuffer(
        &writer.DetachBuffer()?,
        BitmapPixelFormat::Bgra8,
        w,
        h,
    )?;
    Ok(engine.RecognizeAsync(&bmp)?.join()?.Text()?.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Windows UI Automation on two synthetic hidden edit controls"]
    fn hidden_edit_fields_have_distinct_ids_and_bounded_selections() {
        use windows::{
            core::w,
            Win32::System::{
                Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
                Threading::GetCurrentThreadId,
            },
            Win32::UI::Controls::EM_SETSEL,
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let owner = std::thread::spawn(move || unsafe {
            let create = || {
                CreateWindowExW(
                    WS_EX_NOACTIVATE,
                    w!("EDIT"),
                    w!("Keep ElevenLabs and Jo"),
                    WS_POPUP | WINDOW_STYLE(ES_MULTILINE as u32),
                    0,
                    0,
                    400,
                    80,
                    None,
                    None,
                    None,
                    None,
                )
                .unwrap()
            };
            let a = create();
            let b = create();
            SendMessageW(a, EM_SETSEL, Some(WPARAM(5)), Some(LPARAM(15)));
            tx.send((GetCurrentThreadId(), a.0 as isize, b.0 as isize))
                .unwrap();
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                DispatchMessageW(&message);
            }
            let _ = DestroyWindow(a);
            let _ = DestroyWindow(b);
        });
        let (tid, a, b) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let inspected = unsafe {
            RoInitialize(RO_INIT_MULTITHREADED).unwrap();
            let read = || -> Result<_> {
                let uia: IUIAutomation =
                    CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
                let first = uia.ElementFromHandle(HWND(a as _))?;
                let other = uia.ElementFromHandle(HWND(b as _))?;
                let before = field_id(&first);
                let text = selected_text(&first);
                let again = field_id(&uia.ElementFromHandle(HWND(a as _))?);
                let empty = selected_text(&other);
                let hwnd = HWND(b as _);
                SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(4)));
                SendMessageW(
                    hwnd,
                    windows::Win32::UI::Controls::EM_SETPASSWORDCHAR,
                    Some(WPARAM(42)),
                    None,
                );
                assert!(standard_edit(hwnd).is_none());
                Ok((before, again, field_id(&other), text, empty))
            };
            let got = read();
            RoUninitialize();
            PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0)).unwrap();
            got
        };
        owner.join().unwrap();
        let (first, same, other, text, blank) = inspected.unwrap();
        assert!(first.is_some() && other.is_some());
        assert_eq!(first, same);
        assert_ne!(first, other);
        assert_eq!(text.as_ref().map(|v| v.0.as_str()), Some("ElevenLabs"));
        assert_eq!(blank, None);
    }
    #[test]
    fn privacy_precedes_text() {
        for name in [
            "1password.exe",
            "Bitwarden.exe",
            "sable.exe",
            "KeePassXC.exe",
            "keepass.exe",
            "dashlane.exe",
            "lastpass.exe",
            "enpass.exe",
            "nordpass.exe",
            "roboform.exe",
            "Proton Pass.exe",
            "excluded.exe",
        ] {
            assert!(blocked(name, "", false, &["excluded".into()]));
        }
        for title in ["InPrivate", "incognito", "Private Browsing"] {
            assert!(blocked("chrome", title, false, &[]))
        }
        assert!(blocked("code", "", true, &[]));
        assert!(!blocked("code", "", false, &[]));
    }
    #[test]
    fn limits_and_scope() {
        let mut p = Preferences::default();
        let s = snapshot(
            &p,
            "code",
            "File Edit Help",
            "First. Last thought ",
            "OpenRouter useEffect foo_bar sable.exe Settings the",
        );
        assert_eq!(s.before_caret, "Last thought ");
        assert_eq!(
            s.terms,
            [
                "VS Code",
                "Last",
                "OpenRouter",
                "useEffect",
                "foo_bar",
                "sable.exe"
            ]
        );
        assert_eq!(s.app, "VS Code");
        let crowded = (0..100)
            .map(|n| {
                format!(
                    "Label{}{}",
                    (b'a' + (n / 10) as u8) as char,
                    (b'a' + (n % 10) as u8) as char
                )
            })
            .collect::<Vec<_>>()
            .join(" ");
        let visible = format!("{crowded} ElevenLabs");
        assert!(snapshot(&p, "chrome", "", "", &visible)
            .terms
            .iter()
            .any(|t| t == "ElevenLabs"));
        assert_eq!(s.badge(), "VS Code");
        let mut guarded = s.clone();
        guarded.state = ScreenContextState::Protected;
        assert_eq!(guarded.badge(), "Protected");
        guarded.state = ScreenContextState::Off;
        assert!(guarded.badge().is_empty());
        assert!(!s.prompt().contains("Visible snippet"));
        p.screen_context_mode = ScreenContextMode::FullSnippet;
        let s = snapshot(
            &p,
            "slack",
            "",
            &"語".repeat(400),
            &"Hi   there ".repeat(400),
        );
        assert_eq!(s.before_caret.chars().count(), 200);
        assert_eq!(s.snippet.chars().count(), 1200);
        assert!(s.prompt().contains("Hi there"));
        assert!(ScreenContext::default().prompt().is_empty());
    }
}
