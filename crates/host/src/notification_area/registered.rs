//! Explorer may have no overflow HWND until the first click on the arrow.
//! The registry gives us identifiers to ask about. Only the shell can say
//! whether an identifier still belongs to an icon on the current desktop.
use super::*;
use std::collections::HashMap;
use windows::{
    core::{GUID, PWSTR},
    Win32::UI::Shell::{
        SHGetKnownFolderPath, Shell_NotifyIconGetRect, KF_FLAG_DONT_VERIFY, NOTIFYICONIDENTIFIER,
    },
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Registration {
    Guid(GUID),
    Window { hwnd: usize, pid: u32, uid: u32 },
}

impl Registration {
    pub fn rect(self) -> Option<RECT> {
        let mut id = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            ..Default::default()
        };
        match self {
            Self::Guid(guid) => id.guidItem = guid,
            Self::Window { hwnd, pid, uid } => {
                id.hWnd = HWND(hwnd as _);
                if providers::process(id.hWnd) != pid {
                    return None;
                }
                id.uID = uid;
            }
        }
        unsafe { Shell_NotifyIconGetRect(&id) }.ok().filter(valid)
    }
}

fn valid(r: &RECT) -> bool {
    r.left < r.right && r.top < r.bottom
}

// Use the shell's own icon rectangle to choose a UIA button, never a
// position in the list or a guessed association with a running program.
fn contains(cell: &RECT, icon: &RECT) -> bool {
    let inside = |lo: i32, hi: i32, a: i32, b: i32| {
        (2 * i64::from(lo)..2 * i64::from(hi)).contains(&(i64::from(a) + i64::from(b)))
    };
    inside(cell.left, cell.right, icon.left, icon.right)
        && inside(cell.top, cell.bottom, icon.top, icon.bottom)
}

fn cell(icon: &Icon) -> Option<RECT> {
    unsafe { icon.element.CurrentBoundingRectangle() }
        .ok()
        .filter(valid)
}

pub(super) fn target<'a>(icons: &'a [Icon], key: &Key) -> Result<&'a IUIAutomationElement> {
    let reg = key.registration.ok_or(E_FAIL)?;
    let rect = reg.rect().ok_or(E_FAIL)?;
    let mut matches = icons.iter().filter(|icon| {
        icon.key.explorer == key.explorer
            && icon.key.overflow
            && !icon.key.chevron
            && cell(icon).is_some_and(|r| contains(&r, &rect))
    });
    let icon = matches.next().ok_or(E_FAIL)?;
    if matches.next().is_some() {
        return Err(E_FAIL.into());
    }
    let el = providers::target(icons, Some(&icon.key))?;
    if !cell(icon).is_some_and(|r| reg.rect().is_some_and(|live| contains(&r, &live))) {
        return Err(E_FAIL.into());
    }
    Ok(el)
}

fn guid(text: &str) -> Option<GUID> {
    let digits = text
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(text);
    if digits.len() != 36
        || !digits.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
    {
        return None;
    }
    let id = u128::from_str_radix(&digits.replace('-', ""), 16).ok()?;
    (id != 0).then(|| GUID::from_u128(id))
}

// Explorer often substitutes a known-folder GUID for Program Files or
// AppData. Resolve the folder name without checking the filesystem.
fn executable(path: &str) -> Option<String> {
    if !path.starts_with('{') {
        return std::path::Path::new(path)
            .is_absolute()
            .then(|| path.to_lowercase());
    }
    let (folder, rest) = path.split_once('\\')?;
    let folder = guid(folder)?;
    unsafe {
        let path = SHGetKnownFolderPath(&folder, KF_FLAG_DONT_VERIFY, None).ok()?;
        let value = path.to_string();
        CoTaskMemFree(Some(path.0.cast()));
        Some(format!("{}\\{}", value.ok()?.trim_end_matches('\\'), rest).to_lowercase())
    }
}

fn image_path(pid: u32) -> Option<String> {
    unsafe {
        let process = Process(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let mut buf = [0u16; 2048];
        let mut n = buf.len() as u32;
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut n,
        )
        .ok()?;
        Some(String::from_utf16_lossy(&buf[..n as usize]).to_lowercase())
    }
}

// Some elevated owners deny even a limited path query. A filename narrows
// the windows to ask the shell about. It can never supply a row or its name.
fn filenames() -> HashMap<u32, String> {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    let mut names = HashMap::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map(Process) else {
            return names;
        };
        let mut p = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snapshot.0, &mut p);
        while more.is_ok() {
            let n = p
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(p.szExeFile.len());
            names.insert(
                p.th32ProcessID,
                String::from_utf16_lossy(&p.szExeFile[..n]).to_lowercase(),
            );
            more = Process32NextW(snapshot.0, &mut p);
        }
    }
    names
}

type Owners = HashMap<String, Vec<(usize, u32)>>;

// The callback can belong to a hidden top-level or message-only window.
// Read each owner's executable once. A path match permits a probe only.
fn owners() -> Owners {
    unsafe extern "system" fn each(hwnd: HWND, param: LPARAM) -> windows::core::BOOL {
        let all = &mut *(param.0 as *mut Vec<HWND>);
        all.push(hwnd);
        (all.len() < 4096).into()
    }
    let mut all = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&raw mut all as isize));
        let mut after = None;
        for _ in 0..4096 {
            let Ok(hwnd) = FindWindowExW(Some(HWND_MESSAGE), after, PCWSTR::null(), PCWSTR::null())
            else {
                break;
            };
            all.push(hwnd);
            after = Some(hwnd);
        }
    }
    let mut paths = HashMap::new();
    let mut names = None;
    let mut by_path = Owners::new();
    for hwnd in all {
        let pid = providers::process(hwnd);
        if pid == 0 {
            continue;
        }
        if let Some(path) = paths.entry(pid).or_insert_with(|| {
            image_path(pid).or_else(|| names.get_or_insert_with(filenames).get(&pid).cloned())
        }) {
            by_path
                .entry(path.clone())
                .or_default()
                .push((hwnd.0 as usize, pid));
        }
    }
    by_path
}

pub(super) struct Candidate<'a> {
    pub subkey: &'a str,
    pub name: &'a str,
    pub path: &'a str,
    pub guid: &'a str,
    pub uid: Option<u32>,
    pub promoted: bool,
}

pub(super) struct Hidden {
    explorer: u32,
    arrow: Option<RECT>,
    pinned: Vec<RECT>,
    owners: Option<Owners>,
}

impl Hidden {
    pub fn before_opening(icons: &[Icon]) -> Option<Self> {
        if icons.iter().any(|i| i.key.overflow) {
            return None;
        }
        let mut arrows = icons.iter().filter(|i| i.key.chevron);
        let arrow = arrows.next()?;
        if arrows.next().is_some() {
            return None;
        }
        Some(Self {
            explorer: arrow.key.explorer,
            arrow: cell(arrow),
            pinned: icons
                .iter()
                .filter(|i| !i.key.chevron)
                .filter_map(cell)
                .collect(),
            owners: None,
        })
    }

    pub fn add(&mut self, rows: &mut IconList, candidate: Candidate<'_>) {
        self.add_with(rows, candidate, Registration::rect)
    }

    fn add_with(
        &mut self,
        rows: &mut IconList,
        candidate: Candidate<'_>,
        mut probe: impl FnMut(Registration) -> Option<RECT>,
    ) {
        if label(candidate.name).is_empty() {
            return;
        }
        if !candidate.guid.is_empty() {
            if let Some(id) = guid(candidate.guid) {
                let registration = Registration::Guid(id);
                self.include(rows, &candidate, registration, probe(registration));
            }
            return;
        }
        let (Some(uid), Some(path)) = (candidate.uid, executable(candidate.path)) else {
            return;
        };
        let owners = self.owners.get_or_insert_with(owners);
        // A known full path that differs never falls back to its filename.
        let leaf = path.rsplit('\\').next().unwrap_or_default();
        let windows = owners
            .get(&path)
            .into_iter()
            .chain(owners.get(leaf))
            .flatten();
        // Several instances can use the same UID on their own windows.
        let found: Vec<_> = windows
            .filter_map(|&(hwnd, pid)| {
                let registration = Registration::Window { hwnd, pid, uid };
                probe(registration).map(|rect| (registration, rect))
            })
            .collect();
        for (registration, rect) in found {
            self.include(rows, &candidate, registration, Some(rect));
        }
    }

    fn include(
        &self,
        rows: &mut IconList,
        candidate: &Candidate<'_>,
        registration: Registration,
        rect: Option<RECT>,
    ) {
        let Some(rect) = rect.filter(valid) else {
            return;
        };
        // A closed overflow normally gives every hidden icon the arrow's
        // rectangle. A taskbar hidden by Sable can lack UIA bounds entirely.
        if self.pinned.iter().any(|p| contains(p, &rect))
            || self
                .arrow
                .map_or(candidate.promoted, |a| !contains(&a, &rect))
            || rows.iter().any(|(k, _)| {
                k.registration == Some(registration)
                    || (k.registration.is_none()
                        && label(&k.name).eq_ignore_ascii_case(label(candidate.name)))
            })
        {
            return;
        }
        rows.push((
            Key {
                // The remaining lines are status text from an earlier run.
                name: label(candidate.name).to_owned(),
                id: candidate.subkey.to_owned(),
                explorer: self.explorer,
                registration: Some(registration),
                runtime: None,
                chevron: false,
                overflow: true,
            },
            None,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell_at(x: i32) -> RECT {
        RECT {
            left: x,
            top: 0,
            right: x + 32,
            bottom: 32,
        }
    }
    fn hidden() -> Hidden {
        Hidden {
            explorer: 42,
            arrow: Some(cell_at(-64)),
            pinned: vec![cell_at(-32)],
            owners: Some(Owners::from([(
                r"c:\test\audio.exe".to_owned(),
                vec![(100, 1), (200, 2)],
            )])),
        }
    }
    fn sonar() -> Candidate<'static> {
        Candidate {
            subkey: "9",
            name: "SteelSeries Sonar",
            path: r"C:\Test\Audio.exe",
            guid: "",
            uid: Some(0),
            promoted: false,
        }
    }

    #[test]
    fn cold_overflow_needs_a_live_icon_not_a_process_or_a_snapshot() {
        let mut hidden = hidden();
        let mut rows = vec![];
        // Same filename, wrong directory. The UID is local to its owner.
        hidden.add_with(
            &mut rows,
            Candidate {
                path: r"C:\Other\Audio.exe",
                ..sonar()
            },
            |_| panic!(),
        );
        hidden.add_with(
            &mut rows,
            Candidate {
                name: " ",
                ..sonar()
            },
            |_| panic!(),
        );
        hidden.add_with(&mut rows, sonar(), |_| None);
        hidden.add_with(&mut rows, sonar(), |_| Some(RECT::default()));
        hidden.add_with(&mut rows, sonar(), |_| Some(cell_at(-32)));
        assert!(rows.is_empty());
        let live = Registration::Window {
            hwnd: 200,
            pid: 2,
            uid: 0,
        };
        for subkey in ["8", "9"] {
            hidden.add_with(&mut rows, Candidate { subkey, ..sonar() }, |id| {
                (id == live).then(|| cell_at(-64))
            });
        }
        assert_eq!(rows.len(), 1);
        assert!(rows[0].0.registration == Some(live));
        assert!(rows[0].0.overflow);
        assert_eq!(rows[0].0.name, "SteelSeries Sonar");
    }

    #[test]
    fn only_the_live_callback_for_the_registered_uid_gets_a_row() {
        let mut hidden = hidden();
        hidden.owners = Some(Owners::from([
            ("steelseriesggez.exe".into(), vec![(10, 5), (11, 5)]),
            ("steelseriesgg.exe".into(), vec![(20, 6)]),
        ]));
        let live = Registration::Window {
            hwnd: 11,
            pid: 5,
            uid: 1,
        };
        let mut rows = vec![];
        for (path, name) in [
            (r"C:\Test\SteelSeriesGG.exe", "SteelSeries GG"),
            (
                r"C:\Test\SteelSeriesGGEZ.exe",
                "SteelSeries Sonar\nStarting",
            ),
        ] {
            hidden.add_with(
                &mut rows,
                Candidate {
                    path,
                    name,
                    uid: Some(1),
                    ..sonar()
                },
                |id| (id == live).then(|| cell_at(-64)),
            );
        }
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0.name, "SteelSeries Sonar");
        assert!(rows[0].0.registration == Some(live));
    }

    #[test]
    fn guid_registration_cannot_fall_through_to_an_unrelated_uid() {
        let mut hidden = hidden();
        let mut rows = vec![];
        let guid = "{0a2b3c4d-1234-5678-9999-001122334455}";
        hidden.add_with(
            &mut rows,
            Candidate {
                guid: "broken",
                ..sonar()
            },
            |_| panic!(),
        );
        hidden.add_with(&mut rows, Candidate { guid, ..sonar() }, |id| {
            assert!(
                id == Registration::Guid(GUID::from_u128(0x0a2b3c4d_1234_5678_9999_001122334455))
            );
            None
        });
        assert!(rows.is_empty());
        hidden.arrow = None;
        hidden.add_with(
            &mut rows,
            Candidate {
                guid,
                promoted: true,
                ..sonar()
            },
            |_| Some(cell_at(-64)),
        );
        assert!(rows.is_empty());
        hidden.add_with(&mut rows, Candidate { guid, ..sonar() }, |_| {
            Some(cell_at(-64))
        });
        assert_eq!(rows.len(), 1);
    }

    #[test]
    fn a_live_rectangle_must_pick_the_right_cell_on_a_negative_monitor() {
        let icon = RECT {
            left: -40,
            top: 4,
            right: -24,
            bottom: 20,
        };
        assert!(!contains(&cell_at(-64), &icon));
        assert!(contains(&cell_at(-32), &icon));
    }
}
