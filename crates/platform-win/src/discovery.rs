use super::*;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};
use windows::{
    core::{w, Interface, BOOL, GUID, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY},
        Storage::{
            EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_DateModified},
            FileSystem::*,
            Packaging::Appx::GetApplicationUserModelId,
        },
        System::{
            Com::{StructuredStorage::*, *},
            Registry::*,
        },
        UI::Shell::{PropertiesSystem::*, *},
    },
};

#[derive(Default, Clone, Debug)]
pub struct Application {
    pub id: String,
    pub name: String,
    pub target: String,
    pub args: String,
    pub cwd: String,
    pub icon: String,
    pub package_modified: u64,
    pub icon_location: Option<(String, i32)>,
    pub source: &'static str,
    pub executable: String,
    pub aumid: String,
    pub windows: Vec<(usize, u32)>,
}
fn norm(path: &str) -> String {
    path.trim()
        .trim_matches('"')
        .trim_start_matches(r"\\?\")
        .replace('/', r"\")
        .to_lowercase()
}
impl Application {
    fn desktop(name: String, target: String, args: String, source: &'static str) -> Self {
        Self {
            id: format!("exe:{}\0{}", norm(&target), args.trim()),
            name,
            executable: norm(&target),
            icon: target.clone(),
            target,
            args,
            source,
            ..Default::default()
        }
    }
    pub fn kind(&self) -> &'static str {
        match self.source {
            "MSIX" => "MSIX",
            "Steam" | "Epic" => "Game",
            "Control Panel" => "System",
            "Folder" => "Folder",
            _ => "Win32",
        }
    }
    pub fn invoke(&self, new: bool, extra: &str) -> bool {
        self.execute(new, extra, false)
    }
    pub fn can_elevate(&self) -> bool {
        self.source != "MSIX" && ext(Path::new(&self.target), "exe")
    }
    pub fn elevate(&self, extra: &str) -> bool {
        self.can_elevate() && self.execute(true, extra, true)
    }
    pub fn reveal(&self) -> bool {
        let path = Path::new(&self.target);
        if self.source == "MSIX" || !path.is_absolute() || !path.exists() {
            return false;
        }
        unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                w!("explorer.exe"),
                &HSTRING::from(format!(r#"/select,"{}""#, self.target)),
                None,
                SW_SHOWNORMAL,
            )
            .0 as isize
                > 32
        }
    }
    pub fn close_windows(&self) -> usize {
        self.windows
            .iter()
            .filter(|&&(raw, pid)| {
                let h = HWND(raw as _);
                valid_window(h, pid)
                    && unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() }
            })
            .count()
    }
    fn execute(&self, new: bool, extra: &str, elevate: bool) -> bool {
        unsafe {
            if !new && extra.is_empty() {
                for &(value, pid) in &self.windows {
                    let h = HWND(value as _);
                    if valid_window(h, pid) {
                        if IsIconic(h).as_bool() {
                            let _ = ShowWindowAsync(h, SW_RESTORE);
                        }
                        return SetForegroundWindow(h).as_bool();
                    }
                }
            }
            let args = format!("{} {}", self.args, extra);
            if self.source == "MSIX" {
                return CoCreateInstance::<_, IApplicationActivationManager>(
                    &ApplicationActivationManager,
                    None,
                    CLSCTX_LOCAL_SERVER,
                )
                .and_then(|m| {
                    m.ActivateApplication(
                        &HSTRING::from(&self.target),
                        &HSTRING::from(args.trim()),
                        AO_NONE,
                    )
                })
                .is_ok();
            }
            let cwd = HSTRING::from(&self.cwd);
            let dir = if self.cwd.is_empty() {
                PCWSTR::null()
            } else {
                PCWSTR(cwd.as_ptr())
            };
            ShellExecuteW(
                None,
                if elevate { w!("runas") } else { w!("open") },
                &HSTRING::from(&self.target),
                &HSTRING::from(args.trim()),
                dir,
                SW_SHOWNORMAL,
            )
            .0 as isize
                > 32
        }
    }
}
/// What a window preview shows of one window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowFacts {
    pub title: String,
    pub minimized: bool,
    /// Hidden by the system: on another virtual desktop, or suspended.
    pub cloaked: bool,
}
/// A window the shell found for an app, checked again at the moment of
/// use. A handle that is stale, was reused by another process, is hidden,
/// is a child, or belongs to the shell itself is refused.
pub fn window_ok(raw: usize, pid: u32) -> bool {
    valid_window(HWND(raw as _), pid)
}
pub fn window_facts(raw: usize, pid: u32) -> Option<WindowFacts> {
    if !window_ok(raw, pid) {
        return None;
    }
    let h = HWND(raw as _);
    unsafe {
        let mut text = [0u16; 256];
        let n = GetWindowTextW(h, &mut text).max(0) as usize;
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        Some(WindowFacts {
            title: String::from_utf16_lossy(&text[..n]),
            minimized: IsIconic(h).as_bool(),
            cloaked: cloaked != 0,
        })
    }
}
/// Bring one window forward, restoring it first if it is minimized.
pub fn focus_window(raw: usize, pid: u32) -> bool {
    if !window_ok(raw, pid) {
        return false;
    }
    let h = HWND(raw as _);
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_RESTORE);
        }
        SetForegroundWindow(h).as_bool()
    }
}
/// Ask one window to close, as its own close button would. The app may
/// still prompt to save.
pub fn close_window(raw: usize, pid: u32) -> bool {
    window_ok(raw, pid)
        && unsafe { PostMessageW(Some(HWND(raw as _)), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() }
}
fn valid_window(h: HWND, expected: u32) -> bool {
    unsafe {
        let mut pid = 0;
        expected != 0
            && expected != GetCurrentProcessId()
            && !h.is_invalid()
            && IsWindow(Some(h)).as_bool()
            && IsWindowVisible(h).as_bool()
            && GetAncestor(h, GA_ROOT) == h
            && GetWindowThreadProcessId(h, Some(&mut pid)) != 0
            && pid == expected
    }
}
#[derive(Default, serde::Serialize, Debug)]
pub struct Inventory {
    pub sources: std::collections::BTreeMap<&'static str, usize>,
    #[serde(skip)]
    pub apps: Vec<Application>,
    pub unique_apps: usize,
    pub correlated_windows: usize,
}
pub(crate) fn take(s: PWSTR) -> String {
    unsafe {
        let text = s.to_string().unwrap_or_default();
        CoTaskMemFree(Some(s.0.cast()));
        text
    }
}
/// Respect Windows' redirected libraries, including the local drive policy.
pub fn media_folder(pictures: bool) -> Option<PathBuf> {
    folder(if pictures {
        &FOLDERID_Pictures
    } else {
        &FOLDERID_Music
    })
}
/// Read only descriptive metadata from local media, on the caller's COM worker.
/// Shell handlers are never asked to open offline files or fetch remote content.
pub fn media_tags(path: &Path, pictures: bool) -> String {
    use windows::Win32::Storage::EnhancedStorage::{
        PKEY_Keywords, PKEY_Music_AlbumTitle, PKEY_Music_Artist, PKEY_Music_Genre, PKEY_Subject,
        PKEY_Title,
    };
    if !crate::files::allowed(path) {
        return String::new();
    }
    let fields = if pictures {
        &[PKEY_Title, PKEY_Keywords, PKEY_Subject][..]
    } else {
        &[
            PKEY_Title,
            PKEY_Music_AlbumTitle,
            PKEY_Music_Artist,
            PKEY_Music_Genre,
        ][..]
    };
    unsafe {
        let Ok(store): windows::core::Result<IPropertyStore> = SHGetPropertyStoreFromParsingName(
            &HSTRING::from(path.as_os_str()),
            None,
            GPS_BESTEFFORT,
        ) else {
            return String::new();
        };
        let mut out = String::new();
        for field in fields {
            if let Ok(mut v) = store.GetValue(field) {
                if let Ok(p) = PSFormatForDisplayAlloc(field, &v, PROPDESC_FORMAT_FLAGS(0)) {
                    out.push(' ');
                    out.extend(take(p).chars().take(512));
                }
                let _ = PropVariantClear(&mut v);
            }
        }
        out
    }
}

fn folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)
            .ok()
            .map(take)
            .map(PathBuf::from)
            .filter(|p| crate::files::allowed(p))
    }
}
fn wide(s: &[u16]) -> String {
    String::from_utf16_lossy(s.split(|v| *v == 0).next().unwrap_or_default())
}
fn stem(p: &Path) -> String {
    p.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
fn display(p: &Path) -> String {
    unsafe {
        SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(p.as_os_str()), None)
            .and_then(|i| i.GetDisplayName(SIGDN_NORMALDISPLAY))
            .map(take)
            .unwrap_or_else(|_| stem(p))
    }
}
fn wanted(s: &str) -> bool {
    let name = s.to_lowercase();
    !name.is_empty()
        && ![
            "uninstall",
            "unins0",
            "readme",
            "read me",
            "documentation",
            " help",
            "remove ",
            "user manual",
            "website",
        ]
        .iter()
        .any(|k| name.contains(k))
        && !name.starts_with("help")
}
fn entries(root: &Path) -> impl Iterator<Item = PathBuf> {
    Some(root)
        .filter(|r| crate::files::local(r))
        .and_then(|r| fs::read_dir(r).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
}
fn ext(p: &Path, e: &str) -> bool {
    p.extension().is_some_and(|v| v.eq_ignore_ascii_case(e))
}
fn shortcut(path: &Path, dropped: bool) -> Option<Application> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file = link.cast::<IPersistFile>().ok()?;
        let mut buf = vec![0u16; 32768];
        load_link(&link, &file, &mut buf, path, dropped)
    }
}
fn load_link(
    link: &IShellLinkW,
    file: &IPersistFile,
    buf: &mut [u16],
    path: &Path,
    dropped: bool,
) -> Option<Application> {
    unsafe {
        file.Load(&HSTRING::from(path.as_os_str()), STGM_READ)
            .ok()?;
        parse_link(link, buf, path, dropped)
    }
}
fn parse_link(
    link: &IShellLinkW,
    buf: &mut [u16],
    path: &Path,
    dropped: bool,
) -> Option<Application> {
    unsafe {
        buf[0] = 0;
        link.GetPath(buf, std::ptr::null_mut(), 0).ok()?;
        let target = wide(buf);
        let file = Path::new(&target);
        if !crate::files::allowed(file) {
            return None;
        }
        if !(dropped && file.is_absolute() && file.exists()
            || !dropped && ext(file, "exe") && file.is_file() && wanted(&stem(file)))
        {
            return None;
        }
        let name = display(path);
        if !dropped && !wanted(&name) {
            return None;
        }
        buf[0] = 0;
        let args = link
            .GetArguments(buf)
            .map(|_| wide(buf))
            .unwrap_or_default();
        let source = if file.is_dir() {
            "Folder"
        } else if dropped {
            "Dock"
        } else {
            "Start Menu"
        };
        let mut app = Application::desktop(name, target, args, source);
        buf[0] = 0;
        app.cwd = link
            .GetWorkingDirectory(buf)
            .map(|_| wide(buf))
            .unwrap_or_default();
        let mut idx = 0;
        buf[0] = 0;
        if link.GetIconLocation(buf, &mut idx).is_ok() && buf[0] != 0 {
            app.icon_location = Some((wide(buf), idx))
        }
        app.icon = path.to_string_lossy().into_owned();
        Some(app)
    }
}
pub fn dropped(path: &Path) -> Option<Application> {
    if !crate::files::allowed(path) {
        return None;
    }
    if path.is_dir() || (ext(path, "exe") && path.is_file()) {
        return Some(Application::desktop(
            display(path),
            path.to_str()?.into(),
            String::new(),
            if path.is_dir() { "Folder" } else { "Dock" },
        ));
    }
    if !ext(path, "lnk") || !path.is_file() {
        return None;
    }
    shortcut(path, true)
}
fn start_dir(
    root: &Path,
    link: &IShellLinkW,
    file: &IPersistFile,
    buf: &mut [u16],
    out: &mut Vec<Application>,
) {
    if !crate::files::local(root) {
        return;
    }
    let Ok(rd) = fs::read_dir(root) else {
        return;
    };
    for entry in rd.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let p = entry.path();
        if ft.is_dir() {
            start_dir(&p, link, file, buf, out)
        } else if ext(&p, "lnk") {
            out.extend(load_link(link, file, buf, &p, false))
        }
    }
}
fn start(root: &Path, out: &mut Vec<Application>) {
    let Ok(link): Result<IShellLinkW> =
        (unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) })
    else {
        return;
    };
    let Ok(file) = link.cast::<IPersistFile>() else {
        return;
    };
    let mut buf = vec![0u16; 32768];
    start_dir(root, &link, &file, &mut buf, out);
}
fn packages(out: &mut Vec<Application>) -> Result<()> {
    unsafe {
        let root: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let iter: IEnumShellItems = root.BindToHandler(None, &BHID_EnumItems)?;
        let mut batch: [Option<IShellItem>; 32] = std::array::from_fn(|_| None);
        loop {
            let mut fetched = 0u32;
            iter.Next(&mut batch, Some(&mut fetched))?;
            if fetched == 0 {
                break;
            }
            for slot in &mut batch[..fetched as usize] {
                let Some(shell) = slot.take() else { continue };
                let Ok(info) = shell.cast::<IShellItem2>() else {
                    continue;
                };
                let Ok(id) = info.GetString(&PKEY_AppUserModel_ID).map(take) else {
                    continue;
                };
                if !id.contains('!') {
                    continue;
                }
                let Ok(name) = info.GetDisplayName(SIGDN_NORMALDISPLAY).map(take) else {
                    continue;
                };
                if !wanted(&name) {
                    continue;
                }
                out.push(Application {
                    name,
                    id: format!("msix:{}", id.to_lowercase()),
                    icon: format!(r"shell:AppsFolder\{id}"),
                    aumid: id.to_lowercase(),
                    target: id,
                    package_modified: info
                        .GetFileTime(&PKEY_DateModified)
                        .map(ticks)
                        .unwrap_or_default(),
                    source: "MSIX",
                    ..Default::default()
                })
            }
        }
    }
    Ok(())
}
pub(crate) fn reg(root: HKEY, key: &str, value: &str) -> Option<String> {
    let mut b = [0u16; 2048];
    unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(key),
            &HSTRING::from(value),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            None,
            Some(b.as_mut_ptr().cast()),
            Some(&mut 4096),
        )
        .ok()
        .ok()?;
    }
    Some(wide(&b).trim_matches('"').to_owned())
}
fn registry(out: &mut Vec<Application>) {
    let path = r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths";
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            unsafe {
                let mut key = HKEY::default();
                if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ | view, &mut key)
                    .is_err()
                {
                    continue;
                }
                let mut names = HashSet::new();
                for i in 0.. {
                    let mut b = [0u16; 256];
                    if RegEnumKeyExW(
                        key,
                        i,
                        Some(PWSTR(b.as_mut_ptr())),
                        &mut 256,
                        None,
                        None,
                        None,
                        None,
                    )
                    .is_err()
                    {
                        break;
                    }
                    names.insert(wide(&b));
                }
                for name in names {
                    if let Some(target) = reg(key, &name, "") {
                        let p = Path::new(&target);
                        if crate::files::allowed(p)
                            && ext(p, "exe")
                            && p.is_file()
                            && wanted(&stem(p))
                        {
                            out.push(Application::desktop(
                                stem(p),
                                target,
                                String::new(),
                                "App Paths",
                            ));
                        }
                    }
                }
                let _ = RegCloseKey(key);
            }
        }
    }
}
fn vdf(text: &str, key: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let mut tokens = line.split('"');
            if tokens.nth(1)?.eq_ignore_ascii_case(key) {
                Some(tokens.nth(1)?.replace(r"\\", r"\"))
            } else {
                None
            }
        })
        .collect()
}
fn steam(text: &str) -> Option<Application> {
    let field = |s| vdf(text, s).into_iter().next();
    let id = field("appid")?.parse::<u32>().ok()?;
    if field("StateFlags")?.parse::<u32>().ok()? & 4 == 0 {
        return None;
    }
    Some(Application {
        id: format!("steam:{id}"),
        name: field("name")?,
        target: format!("steam://rungameid/{id}"),
        source: "Steam",
        ..Default::default()
    })
}
fn epic(text: &str) -> Option<Application> {
    let item: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let id = item["AppName"].as_str()?;
    if item["bIsIncompleteInstall"] == true
        || id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    {
        return None;
    }
    let exe = Path::new(item["InstallLocation"].as_str()?).join(item["LaunchExecutable"].as_str()?);
    Some(Application {
        id: format!("epic:{id}"),
        name: item["DisplayName"].as_str()?.into(),
        target: format!("com.epicgames.launcher://apps/{id}?action=launch&silent=true"),
        source: "Epic",
        icon: exe.to_string_lossy().into_owned(),
        executable: norm(&exe.to_string_lossy()),
        ..Default::default()
    })
}
fn games(out: &mut Vec<Application>) {
    if let Some(root) = reg(HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath")
        .map(PathBuf::from)
        .filter(|p| crate::files::local(p))
    {
        let libs =
            fs::read_to_string(root.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
        for lib in vdf(&libs, "path")
            .into_iter()
            .map(PathBuf::from)
            .chain([root.clone()])
        {
            for p in entries(&lib.join("steamapps"))
                .filter(|p| ext(p, "acf") && stem(p).starts_with("appmanifest_"))
            {
                let Ok(text) = fs::read_to_string(p) else {
                    continue;
                };
                if let Some(mut a) = steam(&text) {
                    let Some(dir) = vdf(&text, "installdir").pop() else {
                        continue;
                    };
                    let dir = lib.join("steamapps/common").join(dir);
                    if !crate::files::allowed(&dir) || !dir.is_dir() {
                        continue;
                    }
                    let id = a.id.trim_start_matches("steam:");
                    let icon = root.join(format!("appcache/librarycache/{id}_icon.jpg"));
                    let exe = entries(&dir).find(|p| ext(p, "exe") && wanted(&stem(p)));
                    if let Some(path) = exe {
                        a.executable = norm(&path.to_string_lossy());
                        a.icon = path.to_string_lossy().into_owned()
                    } else if icon.exists() {
                        a.icon = icon.to_string_lossy().into_owned()
                    }
                    out.push(a)
                }
            }
        }
    }
    if let Some(root) = folder(&FOLDERID_ProgramData) {
        for file in
            entries(&root.join(r"Epic\EpicGamesLauncher\Data\Manifests")).filter(|p| ext(p, "item"))
        {
            if let Ok(text) = fs::read_to_string(file) {
                out.extend(epic(&text).filter(|a| {
                    crate::files::allowed(Path::new(&a.icon)) && Path::new(&a.icon).exists()
                }))
            }
        }
    }
}
fn dedup(mut apps: Vec<Application>) -> Inventory {
    let mut sources = std::collections::BTreeMap::new();
    let mut seen = HashSet::new();
    for source in [
        "Start Menu",
        "MSIX",
        "App Paths",
        "Alias",
        "Control Panel",
        "Steam",
        "Epic",
        "Folder",
    ] {
        sources.insert(source, 0);
    }
    for a in &apps {
        if seen.insert((a.source, &a.id)) {
            *sources.entry(a.source).or_default() += 1;
        }
    }
    drop(seen);
    let mut ids = HashSet::new();
    apps.retain(|a| ids.insert(a.id.clone()));
    apps.sort_by_cached_key(|a| a.name.to_lowercase());
    Inventory {
        sources,
        unique_apps: apps.iter().filter(|a| a.source != "Folder").count(),
        apps,
        correlated_windows: 0,
    }
}
pub fn discover() -> Inventory {
    let mut apps = vec![];
    for id in [FOLDERID_Programs, FOLDERID_CommonPrograms] {
        if let Some(dir) = folder(&id) {
            start(&dir, &mut apps)
        }
    }
    if let Err(e) = packages(&mut apps) {
        eprintln!("AppsFolder: {e}")
    }
    registry(&mut apps);
    games(&mut apps);
    if let Some(root) = folder(&FOLDERID_LocalAppData) {
        for p in entries(&root.join(r"Microsoft\WindowsApps")).filter(|p| ext(p, "exe")) {
            apps.push(Application::desktop(
                stem(&p),
                p.to_string_lossy().into_owned(),
                String::new(),
                "Alias",
            ))
        }
    }
    if let Some(root) = folder(&FOLDERID_System) {
        let exe = root.join("control.exe").to_string_lossy().into_owned();
        for (title, key) in [
            ("Control Panel", ""),
            ("Programs and Features", "ProgramsAndFeatures"),
            ("Devices and Printers", "DevicesAndPrinters"),
            ("Network and Sharing Center", "NetworkAndSharingCenter"),
            ("Power Options", "PowerOptions"),
            ("Credential Manager", "CredentialManager"),
            ("Windows Defender Firewall", "WindowsFirewall"),
            ("File History", "FileHistory"),
            ("Internet Options", "InternetOptions"),
            ("Mouse Properties", "Mouse"),
            ("Sound Control Panel", "Sound"),
        ] {
            let args = if key.is_empty() {
                String::new()
            } else {
                format!("/name Microsoft.{key}")
            };
            apps.push(Application::desktop(
                title.into(),
                exe.clone(),
                args,
                "Control Panel",
            ))
        }
    }
    if let Some(dir) = folder(&FOLDERID_Windows) {
        apps.push(Application::desktop(
            "File Explorer".into(),
            dir.join("explorer.exe").to_string_lossy().into_owned(),
            String::new(),
            "Windows",
        ))
    }
    for id in [
        FOLDERID_Documents,
        FOLDERID_Downloads,
        FOLDERID_Pictures,
        FOLDERID_Desktop,
        FOLDERID_Music,
        FOLDERID_Videos,
    ] {
        if let Some(dir) = folder(&id).filter(|p| p.is_dir()) {
            apps.push(Application::desktop(
                display(&dir),
                dir.to_string_lossy().into_owned(),
                String::new(),
                "Folder",
            ))
        }
    }
    let mut data = dedup(apps);
    data.correlated_windows = running(&mut data.apps);
    data
}
/// The source of a program found only by its open window: a portable app,
/// a build, a tool run from a folder. No shortcut, package or registry
/// entry lists it, so it is in the list for as long as the list lives.
pub const RUNNING: &str = "Running";
/// Windows hosts whose windows belong to another app, or to none.
const HOSTS: [&str; 6] = [
    "applicationframehost",
    "textinputhost",
    "shellexperiencehost",
    "searchhost",
    "startmenuexperiencehost",
    "lockapp",
];
/// The name a program gives itself in its version details.
fn described(path: &Path) -> Option<String> {
    let file = HSTRING::from(path.as_os_str());
    unsafe {
        let size = GetFileVersionInfoSizeW(&file, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&file, None, size, data.as_mut_ptr().cast()).ok()?;
        let (mut at, mut len) = (std::ptr::null_mut(), 0u32);
        let block = data.as_ptr().cast();
        if !VerQueryValueW(
            block,
            windows::core::w!(r"\VarFileInfo\Translation"),
            &mut at,
            &mut len,
        )
        .as_bool()
            || len < 4
        {
            return None;
        }
        let [language, page] = *at.cast::<[u16; 2]>();
        let key = HSTRING::from(format!(
            r"\StringFileInfo\{language:04x}{page:04x}\FileDescription"
        ));
        if !VerQueryValueW(block, &key, &mut at, &mut len).as_bool() || len == 0 {
            return None;
        }
        let text = std::slice::from_raw_parts(at.cast::<u16>(), len as usize);
        let name = wide(text).trim().to_owned();
        (!name.is_empty() && name.chars().count() <= 60).then_some(name)
    }
}
/// Give a window no entry took to the program it belongs to, adding the
/// program to the list the first time. False where it may not be listed.
fn adopt(
    apps: &mut Vec<Application>,
    path: String,
    window: (usize, u32),
    name: impl FnOnce(&Path) -> String,
) -> bool {
    let key = norm(&path);
    if let Some(app) = apps
        .iter_mut()
        .find(|a| a.source == RUNNING && a.executable == key)
    {
        app.windows.push(window);
        return true;
    }
    let file = Path::new(&path);
    if !crate::files::allowed(file)
        || !ext(file, "exe")
        || HOSTS.contains(&stem(file).to_lowercase().as_str())
    {
        return false;
    }
    let mut app = Application::desktop(name(file), path.clone(), String::new(), RUNNING);
    app.windows.push(window);
    apps.push(app);
    true
}
pub fn running(apps: &mut Vec<Application>) -> usize {
    struct EnumState {
        own_pid: u32,
        windows: Vec<(HWND, u32, bool)>,
    }
    unsafe extern "system" fn enumerate(h: HWND, l: LPARAM) -> BOOL {
        if !IsWindowVisible(h).as_bool() {
            return BOOL(1);
        }
        let state = &mut *(l.0 as *mut EnumState);
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == state.own_pid || GetWindowTextLengthW(h) <= 0 {
            return BOOL(1);
        }
        let style = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        if style & WS_EX_TOOLWINDOW.0 != 0 {
            return BOOL(1);
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4).is_ok()
            && cloaked == 0
        {
            // The Windows taskbar's own rule for a button: a window that
            // asks for one, or one with no owner that can take the focus.
            let button = style & WS_EX_APPWINDOW.0 != 0
                || (style & WS_EX_NOACTIVATE.0 == 0 && GetWindow(h, GW_OWNER).is_err());
            state.windows.push((h, pid, button))
        }
        BOOL(1)
    }
    for a in apps.iter_mut() {
        a.windows.clear();
    }
    let mut state = EnumState {
        own_pid: unsafe { GetCurrentProcessId() },
        windows: Vec::with_capacity(64),
    };
    unsafe {
        let _ = EnumWindows(Some(enumerate), LPARAM((&raw mut state) as isize));
    }
    if state.windows.is_empty() {
        return 0;
    }
    let mut by_exe: HashMap<&str, usize> = HashMap::with_capacity(apps.len());
    let mut by_id: HashMap<&str, usize> = HashMap::new();
    for (i, a) in apps.iter().enumerate() {
        if !a.aumid.is_empty() {
            by_id.insert(a.aumid.as_str(), i);
        }
        if !a.executable.is_empty() && a.args.is_empty() {
            by_exe.insert(a.executable.as_str(), i);
        }
    }
    enum PidInfo {
        Denied,
        Matched(usize),
        Unmatched(Option<String>),
    }
    let mut pid_cache: HashMap<u32, PidInfo> = HashMap::new();
    let mut matched: Vec<(usize, (usize, u32))> = Vec::with_capacity(state.windows.len());
    let mut unlisted: Vec<(String, (usize, u32))> = Vec::new();
    let mut buf = [0u16; 2048];
    unsafe {
        for (h, pid, button) in state.windows {
            let entry = pid_cache.entry(pid).or_insert_with(|| {
                let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map(Process)
                else {
                    return PidInfo::Denied;
                };
                let mut n = buf.len() as u32;
                if GetApplicationUserModelId(p.0, &mut n, Some(PWSTR(buf.as_mut_ptr()))).is_ok() {
                    if let Some(&i) = by_id.get(wide(&buf).to_lowercase().as_str()) {
                        return PidInfo::Matched(i);
                    }
                }
                n = buf.len() as u32;
                if QueryFullProcessImageNameW(
                    p.0,
                    PROCESS_NAME_WIN32,
                    PWSTR(buf.as_mut_ptr()),
                    &mut n,
                )
                .is_ok()
                {
                    let path = wide(&buf[..n as usize]);
                    if let Some(&i) = by_exe.get(norm(&path).as_str()) {
                        return PidInfo::Matched(i);
                    }
                    return PidInfo::Unmatched(Some(path));
                }
                PidInfo::Unmatched(None)
            });
            let (mut index, image) = match entry {
                PidInfo::Denied => continue,
                PidInfo::Matched(i) => (Some(*i), None),
                PidInfo::Unmatched(path) => (None, path.as_deref()),
            };
            if index.is_none() {
                if let Ok(store) = SHGetPropertyStoreForWindow::<IPropertyStore>(h) {
                    if let Ok(mut v) = store.GetValue(&PKEY_AppUserModel_ID) {
                        if let Ok(s) = PropVariantToStringAlloc(&v) {
                            index = by_id.get(take(s).to_lowercase().as_str()).copied()
                        }
                        let _ = PropVariantClear(&mut v);
                    }
                }
            }
            if let Some(i) = index {
                matched.push((i, (h.0 as usize, pid)));
            } else if let Some(path) = image.filter(|_| button) {
                unlisted.push((path.to_owned(), (h.0 as usize, pid)))
            }
        }
    }
    drop(by_exe);
    drop(by_id);
    let mut count = matched.len();
    for (i, win) in matched {
        apps[i].windows.push(win);
    }
    // A window on the taskbar whose program nothing lists still gets its
    // place on the Dock: the program joins the list under its own name.
    for (path, window) in unlisted {
        if adopt(apps, path, window, |file| {
            described(file).unwrap_or_else(|| display(file))
        }) {
            count += 1
        }
    }
    count
}
/// One user-session process inspected on demand (including tray/background apps
/// that have no visible top-level window).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunningProcess {
    pub pid: u32,
    pub birth: u64,
    pub executable: String,
    pub aumid: String,
    pub name: String,
    pub elevated: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QuitReport {
    pub matched: usize,
    pub exited: usize,
    pub denied: usize,
    pub still_running: usize,
}

/// Extract the launched executable filename from a standard Squirrel shortcut
/// (`Update.exe --processStart Discord.exe`). Rejects paths, traversal and
/// unexpected arguments so launchers are never misidentified.
pub fn squirrel_target(target: &str, args: &str) -> Option<String> {
    let file = Path::new(target).file_name()?.to_str()?;
    if !file.eq_ignore_ascii_case("update.exe") {
        return None;
    }
    let mut parts = args.split_whitespace();
    let flag = parts.next()?;
    if !flag.eq_ignore_ascii_case("--processStart")
        && !flag.eq_ignore_ascii_case("--processStartAndWait")
    {
        return None;
    }
    let exe = parts.next()?.trim_matches('"');
    if parts.next().is_some()
        || !exe.to_ascii_lowercase().ends_with(".exe")
        || exe.contains(['\\', '/', ':', '"', ';', '&', '|', '>', '<', '`'])
        || exe.contains("..")
        || exe.len() > 120
    {
        return None;
    }
    Some(exe.to_owned())
}

/// Executables that Sable must never terminate, even when requested by voice.
pub fn is_protected_process(executable: &str) -> bool {
    let trimmed = executable.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lower = norm(trimmed);
    let stem = Path::new(&lower)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if stem.is_empty() {
        return true;
    }
    const PROTECTED: &[&str] = &[
        "sable",
        "explorer",
        "csrss",
        "lsass",
        "lsaiso",
        "winlogon",
        "wininit",
        "services",
        "svchost",
        "dwm",
        "smss",
        "system",
        "registry",
        "ntoskrnl",
        "fontdrvhost",
        "conhost",
        "openconsole",
        "sihost",
        "taskhostw",
        "ctfmon",
        "runtimebroker",
        "shellexperiencehost",
        "startmenuexperiencehost",
        "searchhost",
        "searchapp",
        "textinputhost",
        "lockapp",
        "logonui",
        "msmpeng",
        "nissrv",
        "securityhealthservice",
        "securityhealthsystray",
        "audiodg",
        "spoolsv",
        "dllhost",
        "applicationframehost",
        "wwahost",
        "backgroundtaskhost",
        "wudfhost",
        "dashost",
        "werfault",
        "update",
    ];
    if PROTECTED.contains(&stem) {
        return true;
    }
    lower.contains(r"\windows\systemapps\") || lower.contains(r"\windows\immersivecontrolpanel\")
}

fn process_session_id(pid: u32) -> Option<u32> {
    #[link(name = "kernel32")]
    extern "system" {
        fn ProcessIdToSessionId(dw_process_id: u32, p_session_id: *mut u32) -> i32;
    }
    let mut session = 0u32;
    (unsafe { ProcessIdToSessionId(pid, &mut session) } != 0).then_some(session)
}

/// Fast, zero-disk-I/O snapshot of executable stems for non-system processes
/// running in the current Windows user session (excludes Sable and Session 0).
/// Used when building `known_apps` during voice capture so microphone stop is
/// never delayed by `OpenProcess` or PE version-info file reads.
pub fn user_process_stems() -> Vec<String> {
    let mut out = Vec::new();
    let own_pid = unsafe { GetCurrentProcessId() };
    let Some(own_session) = process_session_id(own_pid).filter(|&s| s != 0) else {
        return out;
    };
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }).map(Process) else {
        return out;
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut ok = unsafe { Process32FirstW(snap.0, &mut entry) }.is_ok();
    while ok {
        let pid = entry.th32ProcessID;
        if pid != 0 && pid != own_pid && process_session_id(pid) == Some(own_session) {
            let exe = wide(&entry.szExeFile);
            let s = stem(Path::new(&exe));
            if !s.is_empty() {
                out.push(s);
            }
        }
        ok = unsafe { Process32NextW(snap.0, &mut entry) }.is_ok();
    }
    out
}

/// Snapshot non-system processes running in the current Windows user session.
/// Excludes Sable itself and Session 0 processes.
pub fn user_processes() -> Vec<RunningProcess> {
    let mut out = Vec::new();
    let own_pid = unsafe { GetCurrentProcessId() };
    let Some(own_session) = process_session_id(own_pid).filter(|&s| s != 0) else {
        return out;
    };
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }).map(Process) else {
        return out;
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut buf = [0u16; 2048];
    let mut names: HashMap<String, String> = HashMap::new();
    let mut ok = unsafe { Process32FirstW(snap.0, &mut entry) }.is_ok();
    while ok {
        let pid = entry.th32ProcessID;
        if pid != 0 && pid != own_pid && process_session_id(pid) == Some(own_session) {
            let fallback_exe = wide(&entry.szExeFile);
            match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
                Ok(h) => {
                    let proc_h = Process(h);
                    let birth = crate::times(proc_h.0).map(|t| t.0).unwrap_or(0);
                    let mut n = buf.len() as u32;
                    let executable = if unsafe {
                        QueryFullProcessImageNameW(
                            proc_h.0,
                            PROCESS_NAME_WIN32,
                            PWSTR(buf.as_mut_ptr()),
                            &mut n,
                        )
                    }
                    .is_ok()
                    {
                        wide(&buf[..n as usize])
                    } else {
                        String::new()
                    };
                    if !executable.is_empty() && crate::files::allowed(Path::new(&executable)) {
                        let mut aumid_len = buf.len() as u32;
                        let aumid = if unsafe {
                            GetApplicationUserModelId(
                                proc_h.0,
                                &mut aumid_len,
                                Some(PWSTR(buf.as_mut_ptr())),
                            )
                        }
                        .is_ok()
                        {
                            wide(&buf[..aumid_len.min(buf.len() as u32) as usize]).to_lowercase()
                        } else {
                            String::new()
                        };
                        let elevated = unsafe {
                            let mut token = HANDLE::default();
                            match OpenProcessToken(proc_h.0, TOKEN_QUERY, &mut token) {
                                Ok(()) => {
                                    let mut e = TOKEN_ELEVATION::default();
                                    let mut len = 0u32;
                                    let res = GetTokenInformation(
                                        token,
                                        TokenElevation,
                                        Some((&raw mut e).cast()),
                                        size_of::<TOKEN_ELEVATION>() as u32,
                                        &mut len,
                                    )
                                    .is_ok()
                                        && e.TokenIsElevated != 0;
                                    let _ = CloseHandle(token);
                                    res
                                }
                                Err(e) if e.code() == E_ACCESSDENIED => true,
                                Err(_) => false,
                            }
                        };
                        let key = norm(&executable);
                        let name = names
                            .entry(key)
                            .or_insert_with(|| {
                                described(Path::new(&executable))
                                    .unwrap_or_else(|| stem(Path::new(&executable)))
                            })
                            .clone();
                        out.push(RunningProcess {
                            pid,
                            birth,
                            executable,
                            aumid,
                            name,
                            elevated,
                        });
                    }
                }
                Err(e) if e.code() == E_ACCESSDENIED && !fallback_exe.is_empty() => {
                    let name = stem(Path::new(&fallback_exe));
                    out.push(RunningProcess {
                        pid,
                        birth: 0,
                        executable: fallback_exe,
                        aumid: String::new(),
                        name,
                        elevated: true,
                    });
                }
                Err(_) => {}
            }
        }
        ok = unsafe { Process32NextW(snap.0, &mut entry) }.is_ok();
    }
    out
}

/// Gracefully close all top-level windows of the verified `(pid, birth, exe)`
/// targets, wait briefly for clean exit, then terminate any remaining verified
/// instances in the current user session. Never terminates Sable or protected
/// Windows processes, and rechecks creation time + executable to prevent PID reuse.
pub fn terminate_verified_processes(targets: &[(u32, u64, String)]) -> QuitReport {
    let mut report = QuitReport::default();
    if targets.is_empty() {
        return report;
    }
    let own_pid = unsafe { GetCurrentProcessId() };
    let Some(own_session) = process_session_id(own_pid).filter(|&s| s != 0) else {
        return report;
    };
    enum VerifyState {
        Live(Process),
        Exited,
        Denied,
        Mismatch,
    }
    let verify = |pid: u32, birth: u64, exe: &str| -> VerifyState {
        if pid == 0 || pid == own_pid || birth == 0 || is_protected_process(exe) {
            return VerifyState::Denied;
        }
        let Some(session) = process_session_id(pid) else {
            return VerifyState::Exited;
        };
        if session != own_session {
            return VerifyState::Mismatch;
        }
        let h = match unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                false,
                pid,
            )
        } {
            Ok(h) => Process(h),
            Err(e) if e.code() == E_ACCESSDENIED => return VerifyState::Denied,
            Err(e) if e.code() == ERROR_INVALID_PARAMETER.to_hresult() => {
                return VerifyState::Exited
            }
            Err(_) => return VerifyState::Denied,
        };
        if unsafe { WaitForSingleObject(h.0, 0) } == WAIT_OBJECT_0 {
            return VerifyState::Exited;
        }
        match crate::times(h.0) {
            Ok((actual_birth, ..)) if actual_birth == birth => {}
            Ok(_) => return VerifyState::Mismatch,
            Err(e) if e.code() == E_ACCESSDENIED => return VerifyState::Denied,
            Err(_) => {
                return if unsafe { WaitForSingleObject(h.0, 0) } == WAIT_OBJECT_0 {
                    VerifyState::Exited
                } else {
                    VerifyState::Denied
                };
            }
        }
        let mut buf = [0u16; 2048];
        let mut n = buf.len() as u32;
        match unsafe {
            QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n)
        } {
            Ok(()) => {
                if norm(&wide(&buf[..n as usize])) == norm(exe) {
                    VerifyState::Live(h)
                } else {
                    VerifyState::Mismatch
                }
            }
            Err(e) if e.code() == E_ACCESSDENIED => VerifyState::Denied,
            Err(_) => {
                if unsafe { WaitForSingleObject(h.0, 0) } == WAIT_OBJECT_0 {
                    VerifyState::Exited
                } else {
                    VerifyState::Denied
                }
            }
        }
    };

    let mut live: Vec<(u32, u64, String, Process)> = Vec::new();
    for (pid, birth, exe) in targets {
        if *pid == 0 || *pid == own_pid || is_protected_process(exe) {
            continue;
        }
        report.matched += 1;
        if *birth == 0 {
            report.denied += 1;
            continue;
        }
        match verify(*pid, *birth, exe) {
            VerifyState::Live(h) => live.push((*pid, *birth, exe.clone(), h)),
            VerifyState::Exited | VerifyState::Mismatch => report.exited += 1,
            VerifyState::Denied => report.denied += 1,
        }
    }
    if live.is_empty() {
        return report;
    }

    // Step 1: Post WM_CLOSE to all top-level windows owned by the verified PIDs.
    let pids: HashSet<u32> = live.iter().map(|(p, ..)| *p).collect();
    struct CloseState {
        pids: HashSet<u32>,
    }
    unsafe extern "system" fn close_enum(h: HWND, l: LPARAM) -> BOOL {
        let state = &*(l.0 as *const CloseState);
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if state.pids.contains(&pid)
            && IsWindow(Some(h)).as_bool()
            && GetWindow(h, GW_OWNER).unwrap_or_default().is_invalid()
        {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        BOOL(1)
    }
    let state = CloseState { pids };
    unsafe {
        let _ = EnumWindows(Some(close_enum), LPARAM((&raw const state) as isize));
    }

    // Step 2: Wait up to 1500 ms for graceful shutdown.
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1500);
    loop {
        live.retain(|(_, _, _, h)| {
            let done = unsafe { WaitForSingleObject(h.0, 0) } == WAIT_OBJECT_0;
            if done {
                report.exited += 1;
            }
            !done
        });
        if live.is_empty() || std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(75));
    }

    // Step 3: Terminate remaining verified instances (e.g. tray-resident apps).
    for (pid, birth, exe, query_h) in live {
        if unsafe { WaitForSingleObject(query_h.0, 0) } == WAIT_OBJECT_0 {
            report.exited += 1;
            continue;
        }
        // Re-verify creation time and image right before opening with PROCESS_TERMINATE.
        match verify(pid, birth, &exe) {
            VerifyState::Live(_) => {}
            VerifyState::Exited | VerifyState::Mismatch => {
                report.exited += 1;
                continue;
            }
            VerifyState::Denied => {
                report.denied += 1;
                continue;
            }
        }
        match unsafe { OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) } {
            Ok(term_h) => {
                let term = Process(term_h);
                if unsafe { TerminateProcess(term.0, 0) }.is_ok() {
                    if unsafe { WaitForSingleObject(term.0, 1000) } == WAIT_OBJECT_0 {
                        report.exited += 1;
                    } else {
                        report.still_running += 1;
                    }
                } else if unsafe { WaitForSingleObject(query_h.0, 0) } == WAIT_OBJECT_0 {
                    report.exited += 1;
                } else {
                    report.denied += 1;
                }
            }
            Err(e) if e.code() == E_ACCESSDENIED => report.denied += 1,
            Err(_) => {
                if unsafe { WaitForSingleObject(query_h.0, 0) } == WAIT_OBJECT_0 {
                    report.exited += 1;
                } else {
                    report.still_running += 1;
                }
            }
        }
    }
    report
}

pub fn watch(thread: u32, msg: u32) {
    for id in [FOLDERID_Programs, FOLDERID_CommonPrograms] {
        let Some(dir) = folder(&id) else { continue };
        std::thread::spawn(move || unsafe {
            let Ok(h) = CreateFileW(
                &HSTRING::from(dir.as_os_str()),
                FILE_LIST_DIRECTORY.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                None,
            )
            .map(Process) else {
                return;
            };
            let mut buf = [0u32; 4096];
            loop {
                let r = ReadDirectoryChangesW(
                    h.0,
                    buf.as_mut_ptr().cast(),
                    size_of_val(&buf) as u32,
                    true,
                    FILE_NOTIFY_CHANGE_FILE_NAME
                        | FILE_NOTIFY_CHANGE_DIR_NAME
                        | FILE_NOTIFY_CHANGE_LAST_WRITE,
                    Some(&mut 0),
                    None,
                    None,
                );
                // A zero-length notification or ERROR_NOTIFY_ENUM_DIR means rescan everything.
                if r.is_err_and(|e| e.code() != ERROR_NOTIFY_ENUM_DIR.to_hresult()) {
                    break;
                }
                if PostThreadMessageW(thread, msg, WPARAM(0), LPARAM(0)).is_err() {
                    break;
                }
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_window_no_entry_lists_adds_its_program_once() {
        let mut apps = vec![Application::desktop(
            "Listed".into(),
            r"C:\Apps\listed.exe".into(),
            String::new(),
            "Start Menu",
        )];
        let named = |p: &Path| stem(p);
        assert!(adopt(
            &mut apps,
            r"C:\Tools\Portable.exe".into(),
            (1, 7),
            named
        ));
        // A second window of the same program joins it, whatever the case.
        assert!(adopt(
            &mut apps,
            r"c:\tools\portable.EXE".into(),
            (2, 7),
            named
        ));
        assert_eq!(apps.len(), 2);
        let app = &apps[1];
        assert_eq!((app.source, app.name.as_str()), (RUNNING, "Portable"));
        assert_eq!(app.windows, [(1, 7), (2, 7)]);
        assert_eq!(app.id, "exe:c:\\tools\\portable.exe\0");
        // The same id a file dropped on the Dock has, so a pin finds it.
        assert_eq!(app.executable, r"c:\tools\portable.exe");
        // Hosts of other apps' windows, the failing drive and what is not a
        // program stay out.
        for path in [
            r"C:\Windows\System32\ApplicationFrameHost.exe",
            r"D:\Tools\tool.exe",
            r"C:\Tools\..\tool.exe",
            r"C:\Tools\script.cmd",
            r"relative.exe",
        ] {
            assert!(!adopt(&mut apps, path.into(), (3, 9), named), "{path}");
        }
        assert_eq!(apps.len(), 2);
        // This test's own program has version details or none: never a panic.
        let _ = described(&std::env::current_exe().unwrap());
    }
    #[test]
    fn start_menu_link() {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            let path = std::env::current_exe().unwrap();
            let target = HSTRING::from(path.as_os_str());
            let direct = dropped(&path).unwrap();
            assert!(direct.can_elevate());
            assert_eq!(dropped(path.parent().unwrap()).unwrap().source, "Folder");
            assert!(dropped(Path::new("Cargo.toml")).is_none());
            let mut buf = vec![0u16; 32768];
            link.SetPath(&target).unwrap();
            assert_eq!(
                parse_link(&link, &mut buf, Path::new("Test.lnk"), true)
                    .unwrap()
                    .id,
                direct.id
            );
            link.SetArguments(w!("--profile Work")).unwrap();
            link.SetIconLocation(&target, 7).unwrap();
            let app = parse_link(&link, &mut buf, Path::new("Demo.lnk"), false).unwrap();
            assert_eq!(app.args, "--profile Work");
            assert_eq!(app.icon_location.unwrap().1, 7);
            link.SetPath(w!("C:\\Missing\\Unavailable.exe")).unwrap();
            assert!(parse_link(&link, &mut buf, Path::new("Broken.lnk"), false).is_none());
            drop(link);
            CoUninitialize()
        }
    }
    #[test]
    fn close_rejects_untrusted_handles() {
        let pid = unsafe { GetCurrentProcessId() };
        let self_window = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("test"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )
        }
        .map(Window)
        .unwrap();
        let a = Application {
            windows: vec![
                (0, 0),
                (1, pid.wrapping_add(1)),
                (self_window.0 .0 as usize, pid),
                (self_window.0 .0 as usize, pid.wrapping_add(1)),
            ],
            ..Default::default()
        };
        assert_eq!(a.close_windows(), 0);
        assert!(!valid_window(self_window.0, pid));
        // A window preview gets the same answer for every one of them: no
        // title to show, nothing focused and nothing closed.
        for &(raw, owner) in &a.windows {
            assert!(!window_ok(raw, owner));
            assert!(window_facts(raw, owner).is_none());
            assert!(!focus_window(raw, owner) && !close_window(raw, owner))
        }
        // The shell's own window is still there afterwards.
        assert!(unsafe { IsWindow(Some(self_window.0)) }.as_bool());
    }
    #[test]
    fn identities() {
        let app = |p: &str, args: &str| {
            Application::desktop("Same".into(), p.into(), args.into(), "Start Menu")
        };
        assert_eq!(
            dedup(vec![
                app("C:/A.exe", ""),
                app(r"c:\a.exe", " "),
                app("C:/A.exe", "--profile B"),
                app("C:/b.exe", "")
            ])
            .apps
            .len(),
            3
        );
        assert!(!wanted("Uninstall Tool"));
        assert!(!wanted("Product Help"));
        assert!(wanted("Terminal"));
    }
    #[test]
    fn squirrel_and_protected_process_guards() {
        assert_eq!(
            squirrel_target(
                r"C:\Users\me\AppData\Local\Discord\Update.exe",
                "--processStart Discord.exe"
            )
            .as_deref(),
            Some("Discord.exe")
        );
        assert_eq!(
            squirrel_target(
                r"C:\Users\me\AppData\Local\Slack\Update.exe",
                "--processStartAndWait \"slack.exe\""
            )
            .as_deref(),
            Some("slack.exe")
        );
        assert!(squirrel_target(r"C:\Apps\app.exe", "--processStart Discord.exe").is_none());
        assert!(squirrel_target(r"C:\Apps\Update.exe", "--processStart ../evil.exe").is_none());
        assert!(squirrel_target(r"C:\Apps\Update.exe", "--processStart a;b.exe").is_none());
        assert!(is_protected_process(r"C:\Windows\explorer.exe"));
        assert!(is_protected_process(r"C:\Windows\System32\dwm.exe"));
        assert!(is_protected_process(
            r"C:\Windows\System32\ApplicationFrameHost.exe"
        ));
        assert!(is_protected_process(r"C:\Program Files\Sable\sable.exe"));
        assert!(is_protected_process(
            r"C:\Users\me\AppData\Local\Discord\Update.exe"
        ));
        assert!(is_protected_process(""));
        assert!(!is_protected_process(
            r"C:\Users\me\AppData\Local\Discord\app-1.0\Discord.exe"
        ));
        assert!(!is_protected_process(
            r"C:\Program Files\Google\Chrome\Application\chrome.exe"
        ));
    }
    #[test]
    fn manifests() {
        let s = "\"appid\" \"123\"\n\"name\" \"Moon\"\n\"StateFlags\" \"4\"";
        assert_eq!(steam(s).unwrap().id, "steam:123");
        assert!(steam("").is_none());
        assert_eq!(epic(r#"{"AppName":"game","DisplayName":"Moon","InstallLocation":"C:/Game","LaunchExecutable":"app.exe"}"#).unwrap().id,"epic:game");
        assert!(epic("{}").is_none())
    }
}
