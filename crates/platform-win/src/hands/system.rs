//! The windows of Windows' own settings. The list of settings says for each of
//! them whether it is changed at once, asked about or left to the person, and
//! a control of these windows is no way round it: what shows or opens
//! something is free there, what changes something is asked, and what the list
//! leaves to the person is left to them here as well.
//!
//! Only what is known to lead somewhere counts as leading there. All else is
//! asked about, so a control of a coming Windows costs a question and no more.
use super::{
    shows::Shows,
    words::{self, About},
    *,
};
use crate::tune;
use std::sync::LazyLock;

/// Programs that are nothing but settings.
fn of_settings(exe: &str) -> bool {
    matches!(
        exe,
        "systemsettings"
            | "control"
            // Pages of the Control Panel that are a dialog of their own.
            | "rundll32"
            | "mmc"
            | "msconfig"
            | "regedit"
            | "optionalfeatures"
            | "colorcpl"
            | "dccw"
            | "cttune"
            | "dpiscaling"
            | "mblctr"
            | "tabcal"
            | "odbcad32"
            | "iscsicpl"
            | "perfmon"
            | "taskschd"
            | "wf"
    ) || exe.starts_with("systemproperties")
        || all_yours(exe)
}
/// Those that change accounts, encryption, the question for an administrator
/// or the whole PC, and do nothing else.
fn all_yours(exe: &str) -> bool {
    matches!(
        exe,
        "useraccountcontrolsettings"
            | "netplwiz"
            | "bitlockerwizard"
            | "bitlockerwizardelev"
            | "systemreset"
            | "credwiz"
    )
}
/// Whether this window is one of them. Explorer shows folders, and the Control
/// Panel as well. Its dialogs are asked about too: the properties of a network
/// are one, and nothing tells them from the others.
pub fn is(exe: &str, class: &str, window: HWND) -> bool {
    match (exe, class) {
        ("explorer", "CabinetWClass") => crate::folders::shows_settings(window),
        ("explorer", "#32770") => true,
        _ => of_settings(exe),
    }
}

/// What is left to the person, by what the list of settings calls it.
static NAMES: LazyLock<Vec<String>> = LazyLock::new(|| {
    /// The buttons of those pages that say it in other words.
    const BUTTONS: &[&str] = &[
        "set default",
        "reset now",
        "change account type",
        "change user account control settings",
        "manage user accounts",
        "create a password",
        "change the password",
        "remove the password",
        "tamper protection",
        "passkey",
        "security key",
        "facial recognition",
    ];
    let rows = tune::rows().iter().filter(|s| s.risk == tune::Risk::Never);
    let said = rows.flat_map(|s| s.say.split('|').chain([s.title]));
    said.filter(|say| !say.contains('{'))
        .chain(BUTTONS.iter().copied())
        .map(words::fold)
        .collect()
});
/// The same by the id of the control, which is the same in every language:
/// Windows gives its controls the id of the setting they are for.
const IDS: &[&str] = &[
    "SystemSettings_Users_",
    "SystemSettings_ResourceAccount_",
    "SystemSettings_DefaultApps_",
    "SystemSettings_Firewall_",
    "SystemSettings_Security_",
    "SystemSettings_PCSystem_DeviceEncryption",
    "SystemSettings_A9_WindowsHello",
    "SystemSettings_Misc_ResetYourPC",
    "SystemSettings_System_FactoryReset",
    "SystemSettings_Network_Status_PushButtonReset",
];
fn yours(exe: &str, about: About) -> bool {
    let id = about.id.to_ascii_lowercase();
    if all_yours(exe) || IDS.iter().any(|i| id.starts_with(&i.to_ascii_lowercase())) {
        return true;
    }
    // "Default apps" and "Reset this PC…" are found by "default app" as well.
    let name = format!(" {}", words::fold(about.name));
    NAMES.iter().any(|say| {
        name.match_indices(&format!(" {say}")).any(|(at, found)| {
            let rest = &name[at + found.len()..];
            matches!(
                rest.strip_prefix('s').unwrap_or(rest).chars().next(),
                None | Some(' ')
            )
        })
    })
}
/// What only shows another part of the window, or leaves it.
fn leads(about: About) -> bool {
    match about.kind {
        Kind::Tab => true,
        Kind::Button | Kind::Item | Kind::Link => {
            // The list of pages at the side, and the cards that open one. A
            // button that is called by its page may still do something there.
            about.class.contains("NavigationViewItem")
                || about.kind != Kind::Button && about.id.starts_with("SettingsPage")
                || matches!(
                    words::common(about.name),
                    Some("back" | "close" | "cancel" | "home")
                )
        }
        _ => false,
    }
}
/// What working a control of such a window asks of the person: what it would
/// ask anywhere, and at least this.
pub fn care(exe: &str, about: About, work: &Work, weigh: &dyn Fn(&str) -> Weight) -> Care {
    let free = about.shows == Shows::Only
        || match work {
            // Only to look for something. A box with a list to it may be a
            // setting, like the one for the program that searches.
            Work::Write(_) => about.kind == Kind::Field && words::search_box(about.name, about.id),
            Work::Press | Work::Choose | Work::Open => leads(about),
            Work::Switch(_) | Work::Reveal => false,
        };
    // The list of names that hurt nobody was made for apps and does not count
    // here.
    let said = match about.shows {
        Shows::Only => None,
        _ => words::weighs(about, work, weigh).filter(|care| *care != Care::Free),
    };
    match said {
        None if free => Care::Free,
        Some(care) if free => care,
        Some(Care::Never(why)) => Care::Never(why),
        _ if yours(exe, about) => Care::Never(Why::Yours),
        Some(care) => care,
        None => Care::Ask(Risk::Setting),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hands::tests::weigh;

    fn asks(kind: Kind, name: &str, id: &str, work: Work) -> Care {
        let mut about = About::plain(kind, name, id);
        // The strictest: only to scroll to it is known to do nothing.
        if work == Work::Reveal {
            about.shows = Shows::Only;
        }
        care("systemsettings", about, &work, &weigh)
    }
    #[test]
    fn what_changes_a_setting_is_asked_and_what_shows_one_is_not() {
        let ask = Care::Ask(Risk::Setting);
        let (on, press) = (Work::Switch(true), Work::Press);
        for (kind, name, work) in [
            (Kind::Switch, "Bluetooth", on.clone()),
            (Kind::Switch, "Night light", press.clone()),
            (Kind::Button, "Check for updates", press.clone()),
            (Kind::Button, "OK", press.clone()),
            (Kind::Link, "Restore plan defaults", press.clone()),
            (Kind::Choice, "Balanced", Work::Choose),
            (Kind::Item, "Dark", Work::Choose),
            (Kind::Slider, "Brightness", Work::Write("40".into())),
            (Kind::Field, "Proxy address", Work::Write("x".into())),
            // The word is in it, and it is no box to search with.
            (Kind::Switch, "Search highlights", on.clone()),
            (Kind::Picker, "Search", Work::Write("Bing".into())),
        ] {
            assert_eq!(asks(kind, name, "", work), ask, "{name}");
        }
        for (kind, name, work) in [
            (Kind::Field, "Find a setting", Work::Write("mouse".into())),
            (Kind::Field, "Einstellung suchen", Work::Write("m".into())),
            (Kind::Button, "Back", press.clone()),
            (Kind::Tab, "Hardware", Work::Choose),
            (Kind::Switch, "Bluetooth", Work::Reveal),
            // They are only shown.
            (Kind::Item, "Reset this PC", Work::Reveal),
        ] {
            assert_eq!(asks(kind, name, "", work), Care::Free, "{name}");
        }
        // A card that opens a page, a card that folds out, and one of which
        // nobody knows what it does.
        let card = |id, shows| {
            let mut about = About::plain(Kind::Item, "Advanced display", id);
            about.shows = shows;
            care("systemsettings", about, &Work::Open, &weigh)
        };
        assert_eq!(card("SettingsPageDisplay", Shows::Nothing), Care::Free);
        assert_eq!(card("", Shows::Only), Care::Free);
        assert_eq!(card("", Shows::State), ask);
        let page = "SettingsPageAppsDefaults";
        let shows = asks(Kind::Item, "Default apps", page, press.clone());
        let does = asks(Kind::Button, "Save", page, press);
        assert_eq!((shows, does), (Care::Free, ask));
        // What asks anywhere says here what it says there.
        let acts = asks(Kind::Button, "Delete", "", Work::Press);
        assert_eq!(acts, Care::Ask(Risk::Acts));
    }
    #[test]
    fn what_the_list_leaves_to_the_person_is_left_to_them_here_too() {
        let yours = Care::Never(Why::Yours);
        for name in [
            "Reset this PC",
            "Reset PC",
            "Reset now",
            "Set default",
            "Network reset",
            "Memory integrity",
            "Real-time protection",
            "Device encryption",
            "Turn Windows Defender Firewall on or off",
            "Change account type",
            "Add account",
            "PIN (Windows Hello)",
        ] {
            assert_eq!(asks(Kind::Button, name, "", Work::Press), yours, "{name}");
            let on = Work::Switch(false);
            assert_eq!(asks(Kind::Switch, name, "", on), yours, "{name}");
        }
        // In a language nobody here reads the id still says it.
        for id in [
            "SystemSettings_Users_AddOtherUser",
            "SystemSettings_Misc_ResetYourPC_Button",
            "systemsettings_defaultapps_SetAnyDefault",
            "SystemSettings_PCSystem_DeviceEncryptionTurnOnOff_ToggleSwitch",
        ] {
            assert_eq!(asks(Kind::Button, "何か", id, Work::Press), yours, "{id}");
        }
        // Whole programs of it, but for what leaves them.
        let there = |name| {
            let about = About::plain(Kind::Button, name, "");
            care("useraccountcontrolsettings", about, &Work::Press, &weigh)
        };
        assert_eq!((there("OK"), there("Cancel")), (yours, Care::Free));
        // The names stay narrow enough for the settings beside them.
        for name in [
            "Bluetooth",
            "Default save location",
            "Pinch to zoom",
            "Spin",
        ] {
            let ask = Care::Ask(Risk::Setting);
            assert_eq!(
                asks(Kind::Switch, name, "", Work::Switch(true)),
                ask,
                "{name}"
            );
        }
    }
    #[test]
    fn the_windows_of_settings_are_known_by_their_program() {
        for exe in [
            "systemsettings",
            "control",
            "rundll32",
            "systempropertiesadvanced",
        ] {
            assert!(is(exe, "", HWND::default()), "{exe}");
        }
        for exe in ["discord", "notepad", "spotify", "controller", "explorer"] {
            assert!(!is(exe, "", HWND::default()), "{exe}");
        }
        // A dialog of Explorer, such as the properties of a network.
        assert!(is("explorer", "#32770", HWND::default()));
    }
}
