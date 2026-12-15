//! One foreground snapshot per utterance. Never persist pixels, window titles or UIA text.
use platform_win::{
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

#[derive(Default, Clone, Debug)]
pub struct ScreenContext {
    pub state: ScreenContextState,
    pub app: String,
    pub terms: Vec<String>,
    pub before_caret: String,
    pub snippet: String,
    pub style: AppStyle,
}

impl ScreenContext {
    pub fn badge(&self) -> String {
        match self.state {
            ScreenContextState::Off => String::new(),
            ScreenContextState::Protected => "Protected".into(),
            ScreenContextState::Active => self.app.clone(),
        }
    }
    pub fn prompt(&self) -> String {
        if self.state != ScreenContextState::Active {
            return String::new();
        }
        let mut v = serde_json::json!({"Active app":self.app,"Before cursor":self.before_caret,"On-screen terms":self.terms});
        if !self.snippet.is_empty() {
            v["Visible snippet"] = self.snippet.clone().into()
        }
        v.to_string()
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

fn blocked(exe: &str, title: &str, password: bool, excluded: &[String]) -> bool {
    let stem = exe.to_lowercase();
    let stem = stem.strip_suffix(".exe").unwrap_or(&stem);
    let title = title.to_lowercase();
    password
        || stem.is_empty()
        || matches!(
            stem,
            "sable"
                | "1password"
                | "bitwarden"
                | "keepass"
                | "keepassxc"
                | "dashlane"
                | "lastpass"
                | "enpass"
                | "nordpass"
                | "roboform"
                | "proton pass"
                | "protonpass"
        )
        || excluded
            .iter()
            .any(|x| x.trim_end_matches(".exe").eq_ignore_ascii_case(stem))
        || [
            "inprivate",
            "incognito",
            "private browsing",
            "private window",
        ]
        .iter()
        .any(|s| title.contains(s))
}

fn friendly(exe: &str) -> (&str, AppStyle) {
    let app = match exe {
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
        "VS Code" | "Cursor" | "Windows Terminal" | "PowerShell" => AppStyle::Technical,
        "Outlook" => AppStyle::Email,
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
        if terms.len() == 50 {
            break;
        }
    }
    terms
}

fn snapshot(p: &Preferences, exe: &str, title: &str, before: &str, visible: &str) -> ScreenContext {
    let (app, style) = friendly(exe);
    let before = last_sentence(before);
    ScreenContext {
        state: ScreenContextState::Active,
        app: app.chars().take(18).collect(),
        terms: terms(&format!("{before}\n{title}\n{visible}")),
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

static BUSY: AtomicBool = AtomicBool::new(false);

pub fn capture(p: &Preferences, target: Option<&(isize, u32, String)>) -> ScreenContext {
    if crate::simulated()
        || p.screen_context_mode == ScreenContextMode::Off
        || BUSY.swap(true, Ordering::AcqRel)
    {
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
    target
        .and_then(|t| {
            if guard.0 {
                unsafe { read_window(p, t) }
            } else {
                None
            }
        })
        .unwrap_or_else(|| ScreenContext {
            state: ScreenContextState::Protected,
            ..Default::default()
        })
}

unsafe fn read_window(p: &Preferences, target: &(isize, u32, String)) -> Option<ScreenContext> {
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
    safe().then(|| snapshot(p, exe, &title, &before, &visible))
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
            ["Last", "OpenRouter", "useEffect", "foo_bar", "sable.exe"]
        );
        assert_eq!(s.app, "VS Code");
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
