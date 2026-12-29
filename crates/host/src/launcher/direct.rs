//! One explicit destination, independent of the filename index. The row
//! exists immediately. Looking up its kind and application can take longer.
use super::*;
use crate::{live::Worker, native};
use std::path::{Component, Path, Prefix};
use windows::{
    core::{HSTRING, PCWSTR, PWSTR},
    Win32::{
        Storage::FileSystem::{
            FindClose, FindFirstFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
            WIN32_FIND_DATAW,
        },
        UI::Shell::*,
    },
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
    // Only a file URL can carry a query and fragment outside its filename.
    address: Option<String>,
    kind: KindOf,
    app: Option<String>,
    dangerous: bool,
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
    // The Win32 shell drops trailing dots and spaces before choosing a verb.
    Path::new(path.trim_end_matches(['.', ' ']))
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
        ASSOCF_INIT_IGNOREUNKNOWN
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

/// Strip at most a line and a column. A drive colon must never turn a
/// drive-relative name into a path.
fn without_location(mut text: &str) -> &str {
    for _ in 0..2 {
        let Some((file, n)) = text.rsplit_once(':') else {
            break;
        };
        if file.len() < 3 || n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
            break;
        }
        text = file;
    }
    text
}

/// Inspect directory entries without opening a placeholder's contents.
/// FindFirstFile cannot inspect the root of a volume or share.
fn attributes(path: &Path) -> std::io::Result<(u32, u32)> {
    if path.parent().is_none() {
        use std::os::windows::fs::MetadataExt;
        return Ok((std::fs::symlink_metadata(path)?.file_attributes(), 0));
    }
    let name = path.to_string_lossy();
    let name = name.trim_end_matches('\\');
    let wide = if name.len() < 248 {
        HSTRING::from(name)
    } else if let Some(share) = name.strip_prefix(r"\\") {
        HSTRING::from(format!(r"\\?\UNC\{share}"))
    } else {
        HSTRING::from(format!(r"\\?\{name}"))
    };
    let mut data = WIN32_FIND_DATAW::default();
    unsafe {
        let find = FindFirstFileW(&wide, &mut data).map_err(|e| {
            // io::Error needs a Win32 error code, not the enclosing HRESULT.
            windows::Win32::Foundation::WIN32_ERROR::from_error(&e).map_or_else(
                || e.into(),
                |code| std::io::Error::from_raw_os_error(code.0 as i32),
            )
        })?;
        let _ = FindClose(find);
    }
    Ok((data.dwFileAttributes, data.dwReserved0))
}

impl Target {
    pub(super) fn parse(query: &str) -> Option<Self> {
        let q = query.trim();
        let q = q
            .strip_prefix('"')
            .map_or(q, |s| without_location(s).strip_suffix('"').unwrap_or(s));
        if q.is_empty() || q.contains(['"', '\0', '\r', '\n']) {
            return None;
        }
        if starts(q, "https://") || starts(q, "http://") || starts(q, "www.") {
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
                address: None,
                kind: KindOf::Web,
                app: None,
                dangerous: false,
            });
        }
        let file_url = starts(q, "file://");
        let q = if file_url { q } else { without_location(q) };
        let mut kind = KindOf::Checking;
        let mut path = if file_url {
            // Split before decoding, so %23 remains a literal filename '#'.
            let decoded = unescape(q[7..].split(['?', '#']).next()?)?;
            if let Some(local) = decoded.strip_prefix('/') {
                local.to_owned()
            } else if starts(&decoded, "localhost/") && Path::new(&decoded[10..]).is_absolute() {
                decoded[10..].to_owned()
            } else {
                // A share, even on localhost, is a network destination.
                format!("//{decoded}")
            }
        } else if let Some(var) = q.strip_prefix('%') {
            let (name, tail) = var.split_once('%')?;
            if name.is_empty() || name.contains('=') {
                return None;
            }
            let value = std::env::var(name).ok()?;
            if !Path::new(&value).is_absolute() {
                return None;
            }
            format!("{value}{tail}")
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
        // A UNC lookup may authenticate to a server. Wait for an explicit open.
        if !platform_win::files::allowed(p) {
            kind = KindOf::Unchecked;
        }
        Some(Self {
            path,
            address: file_url.then(|| q.to_owned()),
            kind,
            app: None,
            dangerous: false,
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
        self.probe_with(attributes)
    }
    fn probe_with(
        &self,
        mut attributes: impl FnMut(&Path) -> std::io::Result<(u32, u32)>,
    ) -> KindOf {
        if self.kind != KindOf::Checking {
            return self.kind;
        }
        let path = Path::new(&self.path);
        let mut result = KindOf::Unchecked;
        let prefixes: Vec<_> = path.ancestors().collect();
        for p in prefixes.into_iter().rev() {
            match attributes(p) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return KindOf::Missing,
                Err(_) => return KindOf::Unchecked,
                // IsReparseTagNameSurrogate. Cloud placeholders have a
                // reparse tag too, but do not redirect the path.
                Ok((bits, tag))
                    if bits & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
                        && (tag == 0 || tag & 0x2000_0000 != 0) =>
                {
                    return KindOf::Unchecked
                }
                Ok((bits, _)) if bits & FILE_ATTRIBUTE_DIRECTORY.0 != 0 => result = KindOf::Folder,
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
            KindOf::File if ext == "url" || (page(&ext) && browser().is_some()) => {
                association("https", ASSOCSTR_FRIENDLYAPPNAME)
            }
            KindOf::File if !ext.is_empty() => {
                let class = format!(".{ext}");
                self.dangerous = unsafe { AssocIsDangerous(&HSTRING::from(&class)) }.as_bool();
                association(&class, ASSOCSTR_FRIENDLYAPPNAME)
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
                "exe" | "com" | "scr" | "msi" | "msp" | "cpl" | "appx" | "msix" | "pif"
                | "application" | "appref-ms" | "msixbundle" | "appxbundle" | "jar" | "msc" => {
                    "Program"
                }
                "cmd" | "bat" | "ps1" | "vbs" | "vbe" | "js" | "jse" | "wsf" | "wsh" | "hta"
                | "py" | "pyw" | "sh" | "ahk" | "reg" | "scf" | "settingcontent-ms" => "Script",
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
        let how = if self.kind == KindOf::Unchecked {
            if ext.is_empty() || ext == "lnk" {
                "Not checked  ·  May start a program".into()
            } else {
                "Not checked".into()
            }
        } else if item == "Program" {
            "Runs this program".to_owned()
        } else if self.folder() {
            format!("Opens in {}", app.unwrap_or("File Explorer"))
        } else if ext == "url" {
            format!("Opens in {}", app.unwrap_or("your default browser"))
        } else if ext == "lnk"
            || self.dangerous && item == "File"
            || item == "Script" && app.is_none()
        {
            "May start a program".into()
        } else if let Some(app) = app {
            format!("Opens in {app}")
        } else {
            "Windows will ask which app to use".into()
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
    address: Option<&str>,
    browser: impl FnOnce() -> Option<String>,
    mut open: impl FnMut(&str, &str) -> bool,
) -> bool {
    let argument = address.unwrap_or(path);
    if page(&extension(path)) && !argument.contains('"') {
        if let Some(exe) = browser() {
            if open(&exe, &format!(r#""{argument}""#)) {
                return true;
            }
        }
    }
    open(path, "")
}

/// One local check at a time. Only the latest query survives.
#[derive(Default)]
pub(super) struct Checks {
    job: Option<Worker<(u64, Target)>>,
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
        native::hand_off(native::OpenFailure::Open, move || {
            let open = |what: &str, args: &str| {
                platform_win::shell::handled(if args.is_empty() {
                    platform_win::shell::open_item(what)
                } else {
                    platform_win::shell::open(what, args, "", false)
                })
            };
            // Enter can beat the lookup. A folder named e.g. "archive.html"
            // still belongs to the file manager.
            match direct.as_ref().map(Target::probe) {
                Some(KindOf::Folder) => open(&path, ""),
                Some(KindOf::Missing) => false,
                _ => open_with(
                    &path,
                    direct.as_ref().and_then(|d| d.address.as_deref()),
                    browser,
                    open,
                ),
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
        if self.checks.job.as_ref().is_some_and(Worker::is_finished) {
            if let Some((id, target)) = self.checks.job.take().and_then(Worker::join) {
                if id == generation {
                    self.destination = Some(target);
                    changed = true;
                }
            }
        }
        if self.checks.started != Some(generation) && self.files.is_some() {
            if let Some(target) = &self.destination {
                if self.checks.job.is_none()
                    && matches!(target.kind, KindOf::Checking | KindOf::Web)
                {
                    let target = target.clone();
                    self.checks.started = Some(generation);
                    self.checks.job = Some(crate::live::worker(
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
            ("file://localhost/C:/Work/a%20b", r"C:\Work\a b"),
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
    fn second_network_never_schedules_a_probe() {
        let mut b = Launcher::new(true);
        b.files = Some(crate::live::FileWorker::new(Preferences {
            search_scope: platform_win::preferences::SearchScopePreset::Deep,
            search_roots: vec![],
            ..Default::default()
        }));
        for name in [
            r"\\server\share\sample.txt",
            "file://host@80/share/x",
            r"\\localhost\X$\app.exe",
            "file://localhost/X$/app.exe",
        ] {
            let t = Target::parse(name).unwrap();
            assert_eq!(
                t.probe_with(|_| panic!("network contact")),
                KindOf::Unchecked
            );
            assert!(t.detail().contains("on the network") && t.detail().contains("Not checked"));
            b.set(name);
            assert!(b.checks.job.is_none());
            assert_eq!(b.destination.as_ref().unwrap().kind, KindOf::Unchecked);
        }
    }
    #[test]
    fn second_unchecked_bare_name_warns_about_programs() {
        let mut t = Target::parse(r"C:\other\app").unwrap();
        t.kind = KindOf::Unchecked;
        assert!(t.detail().contains("May start a program"));
    }
    #[test]
    fn second_windows_program_names_are_not_plain_documents() {
        for ext in [
            "exe.",
            "exe...",
            "exe ",
            "pif",
            "application",
            "appref-ms",
            "msixbundle",
            "appxbundle",
            "jar",
            "pyw",
            "reg",
            "msc",
            "scf",
            "settingcontent-ms",
        ] {
            let mut t = Target::parse(&format!(r#""C:\work\tool.{ext}""#)).unwrap();
            t.kind = KindOf::File;
            let detail = t.detail();
            assert!(
                detail.starts_with("Program")
                    || detail.starts_with("Script")
                    || detail.contains("May start a program"),
                "{ext:?}: {detail}"
            );
        }
    }
    #[test]
    fn third_shortcuts_never_promise_an_app_picker() {
        let mut link = Target::parse(r"C:\Studio\tool.lnk").unwrap();
        link.kind = KindOf::File;
        link.dangerous = true;
        assert_eq!(link.detail(), "Shortcut on this PC  ·  May start a program");
        let mut url = Target::parse(r"C:\Studio\site.URL").unwrap();
        url.kind = KindOf::File;
        url.dangerous = true;
        assert_eq!(
            url.detail(),
            "Shortcut on this PC  ·  Opens in your default browser"
        );
        let checked = url.clone().inspect();
        assert_eq!(checked.app, association("https", ASSOCSTR_FRIENDLYAPPNAME));
        url.app = Some("Browser".to_owned());
        assert_eq!(url.detail(), "Shortcut on this PC  ·  Opens in Browser");
    }
    #[test]
    fn second_unknown_file_does_not_open_in_pick_an_app() {
        let mut t = Target::parse(r"C:\work\draft.sable-tests-no-association").unwrap();
        t.kind = KindOf::File;
        let checked = t.inspect();
        assert!(checked.app.is_none());
        assert!(checked.detail().contains("Windows will ask"));
        let mut flagged = checked;
        flagged.dangerous = true;
        flagged.app = Some("Registered app".into());
        assert!(flagged.detail().contains("May start a program"));
    }
    #[test]
    fn direct_cloud_placeholders_are_not_junctions() {
        use windows::Win32::{
            Storage::FileSystem::FILE_ATTRIBUTE_OFFLINE,
            System::SystemServices::{
                IO_REPARSE_TAG_CLOUD, IO_REPARSE_TAG_CLOUD_1, IO_REPARSE_TAG_MOUNT_POINT,
                IO_REPARSE_TAG_SYMLINK,
            },
        };
        let dir = FILE_ATTRIBUTE_DIRECTORY.0;
        let reparse = FILE_ATTRIBUTE_REPARSE_POINT.0;
        let target = Target::parse(r"C:\Cloud\report.html").unwrap();
        let probe = |parent_tag| {
            target.probe_with(|path| {
                if path.file_name().is_none() {
                    Ok((dir, 0))
                } else if path.ends_with("Cloud") {
                    Ok((dir | reparse, parent_tag))
                } else {
                    assert_eq!(
                        parent_tag, IO_REPARSE_TAG_CLOUD,
                        "followed a name surrogate"
                    );
                    Ok((reparse | FILE_ATTRIBUTE_OFFLINE.0, IO_REPARSE_TAG_CLOUD_1))
                }
            })
        };
        assert_eq!(probe(IO_REPARSE_TAG_MOUNT_POINT), KindOf::Unchecked);
        assert_eq!(probe(IO_REPARSE_TAG_SYMLINK), KindOf::Unchecked);
        assert_eq!(probe(0), KindOf::Unchecked);
        assert_eq!(probe(IO_REPARSE_TAG_CLOUD), KindOf::File);
        let folder = Target::parse(r"C:\Cloud").unwrap();
        assert_eq!(
            folder.probe_with(|_| Ok((dir | reparse, IO_REPARSE_TAG_CLOUD))),
            KindOf::Folder
        );
    }
    #[test]
    fn direct_file_url_checks_the_name_and_keeps_the_fragment() {
        for suffix in ["#results", "?tab=2", "?tab=2#results"] {
            let url = format!("file:///C:/work/A%20%23B.html{suffix}");
            let t = Target::parse(&url).unwrap();
            assert_eq!(t.path, r"C:\work\A #B.html");
            assert!(open_with(
                &t.path,
                t.address.as_deref(),
                || Some("Browser.exe".into()),
                |exe, args| exe == "Browser.exe" && args == format!(r#""{url}""#)
            ));
        }
        assert_eq!(
            Target::parse(r"C:\work\A #B.html").unwrap().path,
            r"C:\work\A #B.html"
        );
    }
    #[test]
    fn direct_absolute_variable_expansion() {
        let t = Target::parse(r"%TEMP%\chapter.txt:42:7").unwrap();
        assert!(Path::new(&t.path).is_absolute() && t.path.ends_with(r"\chapter.txt"));
        assert_eq!(
            Target::parse("%TEMP%").unwrap().path,
            std::env::var("TEMP").unwrap().replace('/', "\\")
        );
        assert!(Target::parse(r"%SABLE_TEST_UNDEFINED_PATH%\chapter.txt").is_none());
    }
    #[test]
    fn direct_source_locations() {
        for location in [
            r"C:\work\main.rs:42",
            "C:/work/main.rs:42:7",
            r#""C:\work\main.rs:42""#,
            r#""C:\work\main.rs":42:7"#,
        ] {
            assert_eq!(Target::parse(location).unwrap().path, r"C:\work\main.rs");
        }
        for invalid in [r"C:\work\main.rs:more", r"C:\work\main.rs:1:2:3", "C:42"] {
            assert!(Target::parse(invalid).is_none());
        }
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
        assert!(open_with(&file.path, None, fake, |app, args| {
            calls.push((app.to_owned(), args.to_owned()));
            true
        }));
        assert_eq!(
            calls,
            [("Browser.exe".into(), format!(r#""{}""#, file.path))]
        );
        assert!(open_with(&file.path, None, fake, |app, args| app
            == file.path
            && args.is_empty()));
        assert!(open_with(
            &file.path,
            None,
            || None,
            |app, args| app == file.path && args.is_empty()
        ));
        assert!(!open_with("note.pdf", None, || panic!(), |_, _| false));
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
        b.checks.job = Some(
            Worker::start(native::FILES_READY, move || {
                rx.recv().unwrap();
                (generation, old)
            })
            .unwrap(),
        );
        b.set("C:/next.txt");
        assert!(b.file_actions(b.selected().unwrap()));
        tx.send(()).unwrap();
        while !b.checks.job.as_ref().unwrap().is_finished() {
            std::thread::yield_now();
        }
        assert!(!b.check_destination());
        assert_eq!(b.destination.unwrap().path, r"C:\next.txt");
    }
}
