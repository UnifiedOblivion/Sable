//! One explicit destination, independent of the filename index. The row
//! exists immediately. Looking up its kind and application can take longer.
use super::*;
use crate::{live::Worker, native};
use std::path::{Component, Path, Prefix};
use windows::{
    core::{HSTRING, PCWSTR, PWSTR},
    Win32::UI::Shell::*,
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum KindOf {
    Web,
    Checking,
    Unchecked,
    Missing,
    Folder,
    File,
}

#[derive(Clone, Debug)]
pub(super) struct Target {
    path: String,
    kind: KindOf,
    app: Option<String>,
}

fn starts(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
}

fn unescape(value: &str) -> Option<String> {
    let mut bytes = value.bytes();
    let mut out = Vec::new();
    while let Some(b) = bytes.next() {
        out.push(if b == b'%' {
            let high = char::from(bytes.next()?).to_digit(16)?;
            let low = char::from(bytes.next()?).to_digit(16)?;
            (high * 16 + low) as u8
        } else {
            b
        });
    }
    String::from_utf8(out).ok()
}

fn extension(path: &str) -> String {
    Path::new(path)
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
fn page(ext: &str) -> bool {
    matches!(
        ext,
        "htm" | "html" | "xhtml" | "xht" | "mhtml" | "mht" | "shtml" | "shtm"
    )
}
fn association(class: &str, what: ASSOCSTR) -> Option<String> {
    let mut buffer = [0u16; 2048];
    let mut len = buffer.len() as u32;
    let flags = if class == "https" {
        ASSOCF_IS_PROTOCOL
    } else {
        ASSOCF_NONE
    };
    let result = unsafe {
        AssocQueryStringW(
            flags,
            what,
            &HSTRING::from(class),
            PCWSTR::null(),
            Some(PWSTR(buffer.as_mut_ptr())),
            &mut len,
        )
    };
    if result.is_err() {
        return None;
    }
    if len < 2 || len as usize > buffer.len() {
        return None;
    }
    String::from_utf16(&buffer[..len as usize - 1]).ok()
}

impl Target {
    pub(super) fn parse(query: &str) -> Option<Self> {
        let q = query.trim();
        let q = q
            .strip_prefix('"')
            .map_or(q, |s| s.strip_suffix('"').unwrap_or(s));
        if q.is_empty() || q.contains(['"', '\0', '\r', '\n']) {
            return None;
        }
        let mut kind = KindOf::Checking;
        let mut path = if starts(q, "https://") || starts(q, "http://") || starts(q, "www.") {
            let url = if starts(q, "www.") {
                format!("https://{q}")
            } else {
                q.to_owned()
            };
            let (_, address) = url.split_once("://")?;
            let host = address.split(['/', '?', '#']).next()?;
            if host.is_empty()
                || host.eq_ignore_ascii_case("www.")
                || url.contains(['<', '>', '\\'])
                || url.contains(char::is_whitespace)
            {
                return None;
            }
            return Some(Self {
                path: url,
                kind: KindOf::Web,
                app: None,
            });
        } else if starts(q, "file://") {
            let decoded = unescape(&q[7..])?;
            if let Some(local) = decoded.strip_prefix('/') {
                local.to_owned()
            } else if starts(&decoded, "localhost/") {
                decoded[10..].to_owned()
            } else {
                format!("//{decoded}")
            }
        } else if let Some(var) = q.strip_prefix('%') {
            let (name, tail) = var.split_once('%')?;
            if !name.eq_ignore_ascii_case("USERPROFILE") {
                return None;
            }
            format!("{}{tail}", std::env::var("USERPROFILE").ok()?)
        } else {
            q.to_owned()
        };
        path = path.replace('/', "\\");
        let p = Path::new(&path);
        let Some(Component::Prefix(prefix)) = p.components().next() else {
            return None;
        };
        if !p.is_absolute()
            || !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::UNC(..))
            || path.contains(['"', '\0', '\r', '\n', '<', '>', '|', '*', '?'])
            || path[prefix.as_os_str().len()..].contains(':')
        {
            return None;
        }
        if !path.starts_with(r"\\") && !platform_win::files::allowed(p) {
            kind = KindOf::Unchecked;
        }
        Some(Self {
            path,
            kind,
            app: None,
        })
    }

    pub(super) fn web(&self) -> bool {
        self.kind == KindOf::Web
    }
    pub(super) fn missing(&self) -> bool {
        self.kind == KindOf::Missing
    }
    pub(super) fn folder(&self) -> bool {
        self.kind == KindOf::Folder
    }
    fn network(&self) -> bool {
        self.path.starts_with(r"\\")
    }

    /// A junction can lead off the permitted drive. Leave the check to the
    /// explicit Open in that case, as for a drive Sable does not scan.
    fn probe(&self) -> KindOf {
        if self.kind != KindOf::Checking {
            return self.kind;
        }
        use std::os::windows::fs::MetadataExt;
        let path = Path::new(&self.path);
        let mut result = KindOf::Unchecked;
        let prefixes: Vec<_> = path.ancestors().collect();
        for p in prefixes.into_iter().rev() {
            if self.network() && p != path {
                continue;
            }
            match std::fs::symlink_metadata(p) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return KindOf::Missing,
                Err(_) => return KindOf::Unchecked,
                Ok(m) if m.file_attributes() & 0x400 != 0 => return KindOf::Unchecked,
                Ok(m) if m.is_dir() => result = KindOf::Folder,
                Ok(_) => result = KindOf::File,
            }
        }
        result
    }
    fn inspect(mut self) -> Self {
        self.kind = self.probe();
        let ext = extension(&self.path);
        self.app = match self.kind {
            KindOf::Web => association("https", ASSOCSTR_FRIENDLYAPPNAME),
            KindOf::Folder => association("Directory", ASSOCSTR_FRIENDLYAPPNAME),
            KindOf::File if page(&ext) && browser().is_some() => {
                association("https", ASSOCSTR_FRIENDLYAPPNAME)
            }
            KindOf::File if !ext.is_empty() => {
                association(&format!(".{ext}"), ASSOCSTR_FRIENDLYAPPNAME)
            }
            _ => None,
        };
        self
    }
    pub(super) fn detail(&self) -> String {
        let app = self.app.as_deref();
        let ext = extension(&self.path);
        let item = match self.kind {
            KindOf::Missing => return "No file or folder at this path".into(),
            KindOf::Web => {
                return format!(
                    "Web page  ·  Opens in {}",
                    app.unwrap_or("your default browser")
                )
            }
            KindOf::Folder => "Folder",
            _ => match ext.as_str() {
                "exe" | "com" | "scr" | "msi" | "msp" | "cpl" | "appx" | "msix" => "Program",
                "cmd" | "bat" | "ps1" | "vbs" | "vbe" | "js" | "jse" | "wsf" | "wsh" | "hta"
                | "py" | "sh" | "ahk" => "Script",
                "lnk" | "url" => "Shortcut",
                _ if self.kind == KindOf::Checking => return "Checking this path…".into(),
                _ if self.kind == KindOf::Unchecked => "Path",
                _ => "File",
            },
        };
        let where_ = if self.network() {
            "on the network"
        } else {
            "on this PC"
        };
        let how = if item == "Program" {
            "Runs this program".to_owned()
        } else if self.kind == KindOf::Unchecked {
            "Path not checked".into()
        } else if self.folder() {
            format!("Opens in {}", app.unwrap_or("File Explorer"))
        } else {
            format!("Opens in {}", app.unwrap_or("your default app"))
        };
        format!("{item} {where_}  ·  {how}")
    }
}

fn browser() -> Option<String> {
    association("https", ASSOCSTR_EXECUTABLE)
        .filter(|exe| Path::new(exe).is_absolute() && extension(exe) == "exe")
}

/// The HTML association may be an editor. Pass a single quoted argument
/// to the browser registered for HTTPS, falling back to the system verb.
fn open_with(
    path: &str,
    browser: impl FnOnce() -> Option<String>,
    mut open: impl FnMut(&str, &str) -> bool,
) -> bool {
    if page(&extension(path)) && !path.contains('"') {
        if let Some(exe) = browser() {
            if open(&exe, &format!(r#""{path}""#)) {
                return true;
            }
        }
    }
    open(path, "")
}

/// At most one check per lane. While one is blocked only the latest query
/// survives. A server cannot hold up a local lookup or the search index.
#[derive(Default)]
pub(super) struct Checks {
    jobs: [Option<Worker<(u64, Target)>>; 2],
    started: Option<u64>,
}
impl Launcher {
    pub(super) fn direct(&self, e: &Entry) -> Option<&Target> {
        self.destination
            .as_ref()
            .filter(|d| d.path == e.target.as_ref())
    }
    pub(crate) fn file_actions(&self, e: &Entry) -> bool {
        e.file_info.is_some() || self.direct(e).is_some_and(|d| !d.web())
    }
    pub(crate) fn missing(&self, e: &Entry) -> bool {
        self.direct(e).is_some_and(Target::missing)
    }
    pub(crate) fn open_file(&self, e: &Entry) -> bool {
        let path = e.target.to_string();
        let direct = self.direct(e).cloned();
        native::hand_off(move || {
            let open =
                |what: &str, args: &str| platform_win::shell::open(what, args, "", false).is_ok();
            // Enter can beat the lookup. A folder named e.g. "archive.html"
            // still belongs to the file manager.
            match direct.as_ref().map(Target::probe) {
                Some(KindOf::Folder) => open(&path, ""),
                Some(KindOf::Missing) => false,
                _ => open_with(&path, browser, open),
            }
        })
    }
    pub(super) fn put_destination(&mut self) {
        let Some(target) = &self.destination else {
            return;
        };
        let path = Path::new(&target.path);
        let title = if target.web() {
            &target.path
        } else {
            path.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&target.path)
        };
        let parent = path.parent().and_then(|s| s.to_str()).unwrap_or("");
        self.search.query("");
        self.search.hits.clear();
        self.search
            .add_file(self.search.generation, title, &target.path, parent);
        if let Some(hit) = self.search.hits.first() {
            self.search.pin_first(hit.id);
        }
        self.check_destination();
    }
    pub(crate) fn check_destination(&mut self) -> bool {
        let generation = self.search.generation;
        let mut changed = false;
        for job in &mut self.checks.jobs {
            if job.as_ref().is_some_and(Worker::is_finished) {
                if let Some((id, target)) = job.take().and_then(Worker::join) {
                    if id == generation {
                        self.destination = Some(target);
                        changed = true;
                    }
                }
            }
        }
        if self.checks.started != Some(generation) && self.files.is_some() {
            if let Some(target) = &self.destination {
                let slot = &mut self.checks.jobs[usize::from(target.network())];
                if slot.is_none() && matches!(target.kind, KindOf::Checking | KindOf::Web) {
                    let target = target.clone();
                    self.checks.started = Some(generation);
                    *slot = Some(crate::live::worker(
                        native::FILES_READY,
                        windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
                        move || (generation, target.inspect()),
                    ));
                }
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "writes pictures to SABLE_STILLS"]
    fn review_direct_search() {
        use platform_win::preferences::InterfaceStyle;
        let dir = std::path::PathBuf::from(std::env::var_os("SABLE_STILLS").unwrap());
        assert!(platform_win::files::allowed(&dir));
        std::fs::create_dir_all(&dir).unwrap();
        for style in [
            InterfaceStyle::Dither,
            InterfaceStyle::Sable,
            InterfaceStyle::Focus,
        ] {
            for (name, material) in [
                ("dark", Material::PitchObsidian),
                ("light", Material::LightLiquidGlass),
            ] {
                let mut bar = Launcher::new(true);
                let p = review::styled(&mut bar, ("", style, material));
                bar.preview = true;
                bar.set(r#""C:\Studio\Field notes\Spring survey.html""#);
                let d = bar.destination.as_mut().unwrap();
                d.kind = KindOf::File;
                d.app = Some("Vivaldi".into());
                bar.update(1., true);
                let image = review::shoot(&bar, p, 1.);
                let path = dir.join(format!("search-{style:?}-{name}.png"));
                std::fs::write(path, encode_png(&image).unwrap()).unwrap();
            }
        }
    }

    #[test]
    fn direct_paths_urls_and_warnings() {
        for (input, path) in [
            (
                "file:///C:/Work/%E6%9D%B1%E4%BA%AC%20notes.htm",
                r"C:\Work\東京 notes.htm",
            ),
            (r#" "C:/Work/A B.txt" "#, r"C:\Work\A B.txt"),
            (r"\\server\share\notes.htm", r"\\server\share\notes.htm"),
            ("file://server/share/a%20b", r"\\server\share\a b"),
            ("www.example.org", "https://www.example.org"),
            ("http://example.org/x", "http://example.org/x"),
        ] {
            assert_eq!(Target::parse(input).unwrap().path, path);
        }
        let profile = Target::parse(r"%USERPROFILE%\Work").unwrap();
        assert!(profile.path.ends_with(r"\Work"));
        for s in [
            "notes.html",
            "C:relative",
            "https://",
            "www.x y",
            "file:///C:/x%00.exe",
            r"\\.\pipe\example",
        ] {
            assert!(Target::parse(s).is_none(), "{s}");
        }
        // Parsing alone: no disk or server access.
        let skipped = Target::parse(r"d:\sample.cmd").unwrap();
        assert_eq!(skipped.kind, KindOf::Unchecked);
        assert!(skipped.detail().starts_with("Script"));
        assert!(Target::parse(r"C:\sample.EXE")
            .unwrap()
            .detail()
            .starts_with("Program"));
    }
    #[test]
    fn direct_opener_uses_the_browser_only_for_pages_and_falls_back() {
        let root = std::env::temp_dir().join(format!("sable-direct-{}", std::process::id()));
        assert!(platform_win::files::allowed(&root));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("page 東京.MHTML");
        let file = Target::parse(path.to_str().unwrap()).unwrap();
        assert_eq!(file.probe(), KindOf::Missing);
        std::fs::write(&path, "sample").unwrap();
        assert_eq!(file.probe(), KindOf::File);
        assert_eq!(
            Target::parse(root.to_str().unwrap()).unwrap().probe(),
            KindOf::Folder
        );
        let fake = || Some("Browser.exe".into());
        let mut calls = Vec::new();
        assert!(open_with(&file.path, fake, |app, args| {
            calls.push((app.to_owned(), args.to_owned()));
            true
        }));
        assert_eq!(
            calls,
            [("Browser.exe".into(), format!(r#""{}""#, file.path))]
        );
        assert!(open_with(&file.path, fake, |app, args| app == file.path
            && args.is_empty()));
        assert!(open_with(
            &file.path,
            || None,
            |app, args| app == file.path && args.is_empty()
        ));
        assert!(!open_with("note.pdf", || panic!(), |_, _| false));
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
    #[test]
    fn direct_stale_probe_cannot_replace_a_new_query() {
        let mut b = Launcher::new(true);
        b.set("C:/notes.txt");
        let generation = b.search.generation;
        let old = b.destination.clone().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        b.checks.jobs[0] = Some(
            Worker::start(native::FILES_READY, move || {
                rx.recv().unwrap();
                (generation, old)
            })
            .unwrap(),
        );
        b.set("C:/next.txt");
        assert!(b.file_actions(b.selected().unwrap()));
        tx.send(()).unwrap();
        while !b.checks.jobs[0].as_ref().unwrap().is_finished() {
            std::thread::yield_now();
        }
        assert!(!b.check_destination());
        assert_eq!(b.destination.unwrap().path, r"C:\next.txt");
    }
}
