//! The built-in shortcuts a Dock can hold: what each is called, what it
//! opens and where its Windows icon comes from.
use super::{discovery::Application, *};
use std::path::PathBuf;
use windows::{
    core::GUID,
    Win32::{System::Com::*, UI::Shell::*},
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Bin,
    /// A place in the shell's own namespace, by the name Explorer parses.
    Place(&'static str),
    /// A folder of the user's, wherever Windows keeps it.
    Folder(GUID),
    /// The Settings app.
    Settings,
    ShowDesktop,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shortcut {
    pub id: &'static str,
    pub name: &'static str,
    kind: Kind,
}
pub const RECYCLE_BIN: &str = "shortcut:recycle-bin";
pub const THIS_PC: &str = "shortcut:this-pc";
pub const SHOW_DESKTOP: &str = "shortcut:show-desktop";
/// Every shortcut, in the order the pickers list them. One for each id in
/// `storage::SHORTCUTS`.
pub const ALL: [Shortcut; 8] = [
    Shortcut {
        id: RECYCLE_BIN,
        name: "Recycle Bin",
        kind: Kind::Bin,
    },
    Shortcut {
        id: THIS_PC,
        name: "This PC",
        kind: Kind::Place("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"),
    },
    Shortcut {
        id: "shortcut:downloads",
        name: "Downloads",
        kind: Kind::Folder(FOLDERID_Downloads),
    },
    Shortcut {
        id: "shortcut:documents",
        name: "Documents",
        kind: Kind::Folder(FOLDERID_Documents),
    },
    Shortcut {
        id: "shortcut:desktop",
        name: "Desktop",
        kind: Kind::Folder(FOLDERID_Desktop),
    },
    Shortcut {
        id: "shortcut:control-panel",
        name: "Control Panel",
        kind: Kind::Place("::{26EE0668-A00A-44D7-9371-BEB064C98683}"),
    },
    Shortcut {
        id: "shortcut:settings",
        name: "Windows Settings",
        kind: Kind::Settings,
    },
    Shortcut {
        id: SHOW_DESKTOP,
        name: "Show Desktop",
        kind: Kind::ShowDesktop,
    },
];
pub fn find(id: &str) -> Option<&'static Shortcut> {
    ALL.iter().find(|s| s.id == id)
}
const SETTINGS_APP: &str = r"shell:AppsFolder\windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel";
/// The id the icon of a full Recycle Bin is kept under.
pub const BIN_FULL: &str = "shortcut:recycle-bin#full";
fn folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None)
            .ok()
            .map(discovery::take)
            .map(PathBuf::from)
            // One that was moved to a drive that is left alone is not opened
            // or read, and Windows does not look for it either.
            .filter(|p| files::allowed(p) && p.is_dir())
    }
}
fn system32(file: &str) -> Option<String> {
    Some(
        folder(&FOLDERID_System)?
            .join(file)
            .to_string_lossy()
            .into_owned(),
    )
}
impl Shortcut {
    /// What to hand the shell to open this shortcut, where it opens
    /// anything. Show Desktop opens nothing: see `toggle_desktop`.
    pub fn target(&self) -> Option<String> {
        match self.kind {
            Kind::Bin => Some("shell:RecycleBinFolder".into()),
            Kind::Place(name) => Some(format!("shell:{name}")),
            Kind::Folder(id) => folder(&id).map(|p| p.to_string_lossy().into_owned()),
            Kind::Settings => Some("ms-settings:".into()),
            Kind::ShowDesktop => None,
        }
    }
    /// The request that fetches this shortcut's Windows icon through the
    /// icon cache. `full` asks for the Recycle Bin holding something.
    pub fn icon(&self, full: bool) -> Option<Application> {
        let stock = |id: &str, (path, index): (String, i32)| Application {
            id: id.into(),
            name: self.name.into(),
            icon: path.clone(),
            icon_location: Some((path, index)),
            source: icons::STOCK,
            ..Default::default()
        };
        let item = |icon: String| Application {
            id: self.id.into(),
            name: self.name.into(),
            icon,
            source: "Shortcut",
            ..Default::default()
        };
        match self.kind {
            Kind::Bin if full => icons::stock(SIID_RECYCLERFULL).map(|at| stock(BIN_FULL, at)),
            Kind::Bin => icons::stock(SIID_RECYCLER).map(|at| stock(self.id, at)),
            Kind::Place(name) => Some(item(name.into())),
            Kind::Folder(id) => folder(&id).map(|p| item(p.to_string_lossy().into_owned())),
            Kind::Settings => Some(item(SETTINGS_APP.into())),
            // The desktop, as shell32 has drawn it since Windows 95.
            Kind::ShowDesktop => system32("shell32.dll").map(|path| stock(self.id, (path, 34))),
        }
    }
}
/// Show the desktop, or bring the windows back: what Win+D does. Runs only
/// in an armed process.
pub fn toggle_desktop() -> bool {
    if !hardware::armed() {
        return false;
    }
    unsafe {
        CoCreateInstance::<_, IShellDispatch4>(&Shell, None, CLSCTX_INPROC_SERVER)
            .and_then(|shell| shell.ToggleDesktop())
            .is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_stored_shortcut_is_known() {
        assert_eq!(ALL.len(), storage::SHORTCUTS.len());
        for (shortcut, id) in ALL.iter().zip(storage::SHORTCUTS) {
            assert_eq!(shortcut.id, id);
            assert_eq!(find(id), Some(shortcut));
            assert!(!shortcut.name.is_empty());
            assert!(storage::DockItem::built_in(id).is_some());
        }
        assert!(find("shortcut:format-disk").is_none());
        assert_eq!(
            find(RECYCLE_BIN).unwrap().target().as_deref(),
            Some("shell:RecycleBinFolder")
        );
        assert_eq!(
            find(THIS_PC).unwrap().target().as_deref(),
            Some("shell:::{20D04FE0-3AEA-1069-A2D8-08002B30309D}")
        );
        assert_eq!(
            find("shortcut:settings").unwrap().target().as_deref(),
            Some("ms-settings:")
        );
        assert_eq!(find(SHOW_DESKTOP).unwrap().target(), None);
        // A test process is never armed: the desktop stays as it is.
        assert!(!hardware::armed() && !toggle_desktop());
    }
    /// Every shortcut has a Windows icon, none of them from the excluded
    /// drive, and the two states of the bin are told apart.
    #[test]
    fn shortcut_icons() {
        let _one = icons::SHELL.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        }
        for shortcut in &ALL {
            let Some(app) = shortcut.icon(false) else {
                // Only a folder kept on the excluded drive has no icon.
                assert!(
                    matches!(shortcut.kind, Kind::Folder(_)),
                    "{}",
                    shortcut.name
                );
                continue;
            };
            assert_eq!(app.id, shortcut.id);
            assert!(!app.icon.is_empty());
            assert!(
                !app.icon.to_ascii_lowercase().starts_with("d:"),
                "{}",
                app.icon
            );
            let image = match &app.icon_location {
                Some((path, index)) if app.source == icons::STOCK => icons::located(path, *index),
                _ => icons::extract(&app.icon),
            };
            let image = image.unwrap_or_else(|| panic!("no icon for {}", shortcut.name));
            assert!(image.width >= 32 && image.height >= 32, "{}", shortcut.name);
            assert!(image.pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 0));
        }
        let bin = find(RECYCLE_BIN).unwrap();
        let (empty, full) = (bin.icon(false).unwrap(), bin.icon(true).unwrap());
        assert_eq!(full.id, BIN_FULL);
        assert_ne!(empty.icon_location, full.icon_location);
        assert!(icons::located(r"D:\Windows\System32\shell32.dll", 34).is_none());
        unsafe { CoUninitialize() }
    }
}
