//! The players Ask knows, each as one row of facts: how Windows lists it, the
//! links it has, and what its programmers call the parts of its window. A new
//! player is a new row, and nothing here is code for one of them.
//!
//! Every entry can be wrong in some version. A part that is gone costs the way
//! that goes by it, and the general ways of the hands are tried then. No row
//! leads to a web service of a player: some makers forbid an assistant there,
//! and the others ask for a key.
use crate::{discovery::Application, hands};
use std::{
    path::Path,
    time::{Duration, Instant},
};
use windows::{
    core::{HSTRING, PCWSTR, PWSTR},
    Foundation::Uri,
    System::{Launcher, LauncherOptions},
    Win32::UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
};

/// What goes on where a list or a song is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    Off,
    One,
    All,
}
/// What the programmers of a player call the parts of its window. These names
/// are the same in every language. One that is empty is not known.
#[derive(Debug)]
pub struct Parts {
    /// The bar with the song that plays. It is small, and what stands in it is
    /// looked for there and not in the whole window.
    pub bar: &'static str,
    /// Its button to play and to pause.
    pub play: &'static str,
    /// Where the song is, in seconds.
    pub place: &'static [&'static str],
    pub shuffle: &'static str,
    pub repeat: &'static str,
    /// What the picture on that button says. Its name is in the language of
    /// the app, the picture is not.
    pub marks: &'static [(char, Repeat)],
    /// Opens the menu of the song that plays.
    pub menu: &'static str,
    /// The switch in there for a favorite. Without it the switch goes by its
    /// name.
    pub favourite: &'static str,
    pub search: &'static str,
    /// Starts the search.
    pub go: &'static str,
    /// Stands in the id of every playlist in the list at the side.
    pub playlist: &'static str,
    /// Begins the id of the list of what comes next. Its rows are no results.
    pub queue: &'static str,
    /// Stands in a row that is a song where the row tells no length.
    pub song: &'static str,
    /// The big button of a page that plays all of it.
    pub page: &'static [&'static str],
    /// The last button of a row opens a menu with all that can be done with
    /// that song. In an unknown player it could do anything.
    pub menus: bool,
    /// Its menus open only while the window is not minimized.
    pub awake: bool,
    /// Lies behind an open menu and closes it.
    pub away: &'static str,
    /// Takes a song out of a playlist, in the menu of its row there. Without
    /// it nobody can tell that entry from the one that deletes the song from
    /// the library, so there is no way back from adding one.
    pub remove: &'static str,
}
const UNKNOWN: Parts = Parts {
    bar: "",
    play: "",
    place: &[],
    shuffle: "",
    repeat: "",
    marks: &[],
    menu: "",
    favourite: "",
    search: "",
    go: "",
    playlist: "",
    queue: "",
    song: "",
    page: &[],
    menus: false,
    awake: false,
    away: "",
    remove: "",
};
#[derive(Debug)]
pub struct Player {
    pub name: &'static str,
    /// What people call it, in small letters without gaps.
    pub said: &'static [&'static str],
    /// How the name of its package begins.
    pub package: &'static str,
    /// Its programs, without their ending.
    pub programs: &'static [&'static str],
    /// It has more songs than those on this PC. One without finds nothing that
    /// was never bought or copied, so it is not asked for a song by itself.
    pub catalogue: bool,
    /// A link of its own that shows what it finds, with the words in place of
    /// `{}`. The person sees the results, and nothing starts to play.
    pub link: &'static str,
    /// The same on its site, where the app is not installed.
    pub site: &'static str,
    /// The songs in it are those that Apple's public search knows.
    pub apple: bool,
    pub parts: Parts,
}
const PLAIN: Player = Player {
    name: "",
    said: &[],
    package: "",
    programs: &[],
    catalogue: true,
    link: "",
    site: "",
    apple: false,
    parts: UNKNOWN,
};

/// Any other app the person has named for music. Nothing is known of it, and
/// the general ways of the hands are all there is.
pub static OTHER: Player = PLAIN;

pub static PLAYERS: &[Player] = &[
    // The ids are from three projects that work this window: see
    // `docs/players.md`. What only the app itself can show is marked there.
    Player {
        name: "Apple Music",
        said: &["applemusic"],
        package: "appleinc.applemusicwin_",
        programs: &["applemusic"],
        site: "https://music.apple.com/search?term={}",
        apple: true,
        parts: Parts {
            bar: "TransportBar",
            play: "TransportControl_PlayPauseStop",
            place: &["LCDScrubber", "Scrubber"],
            shuffle: "ShuffleButton",
            repeat: "RepeatButton",
            // The pictures of Windows' own font for symbols.
            marks: &[
                ('\u{F5E7}', Repeat::Off),
                ('\u{E8EE}', Repeat::All),
                ('\u{E8ED}', Repeat::One),
            ],
            menu: "ActionButton",
            favourite: "",
            search: "TextBox",
            go: "QueryButton",
            playlist: "IKIND:ePlaylist",
            queue: "PlayQueueListView",
            song: "TrackLockupShelfContent",
            page: &["PlayButtonElement", "PlayButton"],
            menus: true,
            awake: true,
            away: "Light Dismiss",
            remove: "",
        },
        ..PLAIN
    },
    // `spotify:search:` is in the public register of such links, and Spotify
    // writes about them. Its web service is closed to assistants.
    Player {
        name: "Spotify",
        said: &["spotify"],
        package: "spotifyab.spotifymusic_",
        programs: &["spotify"],
        link: "spotify:search:{}",
        site: "https://open.spotify.com/search/{}",
        ..PLAIN
    },
    Player {
        name: "YouTube Music",
        said: &["youtubemusic", "ytmusic", "ytm"],
        site: "https://music.youtube.com/search?q={}",
        ..PLAIN
    },
    Player {
        name: "TIDAL",
        said: &["tidal"],
        package: "wimpmusic",
        programs: &["tidal"],
        site: "https://listen.tidal.com/search?q={}",
        ..PLAIN
    },
    Player {
        name: "Deezer",
        said: &["deezer"],
        package: "deezer.",
        programs: &["deezer"],
        site: "https://www.deezer.com/search/{}",
        ..PLAIN
    },
    Player {
        name: "Amazon Music",
        said: &["amazonmusic"],
        package: "amazonmobilellc.amazonmusic",
        programs: &["amazon music"],
        site: "https://music.amazon.com/search/{}",
        ..PLAIN
    },
    Player {
        name: "SoundCloud",
        said: &["soundcloud"],
        site: "https://soundcloud.com/search?q={}",
        ..PLAIN
    },
    Player {
        name: "Media Player",
        said: &["mediaplayer", "windowsmediaplayer", "groovemusic"],
        package: "microsoft.zunemusic_",
        programs: &["microsoft.media.player", "wmplayer"],
        catalogue: false,
        ..PLAIN
    },
    Player {
        name: "foobar2000",
        said: &["foobar2000", "foobar"],
        programs: &["foobar2000"],
        catalogue: false,
        ..PLAIN
    },
    Player {
        name: "VLC",
        said: &["vlc", "vlcmediaplayer"],
        programs: &["vlc"],
        catalogue: false,
        ..PLAIN
    },
    Player {
        name: "MusicBee",
        said: &["musicbee"],
        programs: &["musicbee"],
        catalogue: false,
        ..PLAIN
    },
    Player {
        name: "Winamp",
        said: &["winamp"],
        programs: &["winamp"],
        catalogue: false,
        ..PLAIN
    },
    Player {
        name: "iTunes",
        said: &["itunes"],
        package: "appleinc.itunes_",
        programs: &["itunes"],
        catalogue: false,
        ..PLAIN
    },
];

fn key(name: &str) -> String {
    let small = name.to_lowercase();
    small.chars().filter(|c| c.is_alphanumeric()).collect()
}
/// The player of this name, installed or not.
pub fn called(said: &str) -> Option<&'static Player> {
    let said = key(said);
    PLAYERS.iter().find(|p| p.said.contains(&said.as_str()))
}
/// The player an app of this PC is: by its package, by its program, and by its
/// name where the program is a browser, as for a site that was installed.
pub fn of(app: &Application) -> Option<&'static Player> {
    let package = app.aumid.to_lowercase();
    let stem = |path: &str| {
        let file = Path::new(path).file_stem().unwrap_or_default();
        file.to_string_lossy().to_lowercase()
    };
    let programs = [stem(&app.executable), stem(&app.target)];
    let by = |p: &&Player| {
        !p.package.is_empty() && package.starts_with(p.package)
            || programs.iter().any(|x| p.programs.contains(&x.as_str()))
    };
    PLAYERS.iter().find(by).or_else(|| called(&app.name))
}

/// A link with these words in it. They stay words: each sign that means
/// something in an address is written out.
pub fn filled(link: &str, words: &str) -> String {
    let mut out = String::with_capacity(words.len() * 3);
    for b in words.trim().bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char)
        } else {
            out.push_str(&format!("%{b:02X}"))
        }
    }
    link.replacen("{}", &out, 1)
}
/// The program that Windows would open such a link with.
pub fn opener(scheme: &str) -> Option<String> {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    let found = unsafe {
        AssocQueryStringW(
            ASSOCF_IS_PROTOCOL,
            ASSOCSTR_EXECUTABLE,
            &HSTRING::from(scheme),
            PCWSTR::null(),
            Some(PWSTR(path.as_mut_ptr())),
            &mut len,
        )
    };
    found.is_ok().then_some(())?;
    let end = path.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&path[..end]).to_lowercase())
}
/// How long Windows may take to hand a link over. It answers late while it
/// starts the app, and not at all where it asks the person something first.
const HANDS_OVER: Duration = Duration::from_secs(8);
/// Waits until `ready` has an answer, the time is over or a stop comes.
fn waited<T>(
    limit: Duration,
    stopped: &dyn Fn() -> bool,
    ready: impl Fn() -> Option<T>,
) -> Option<T> {
    let end = Instant::now() + limit;
    loop {
        if let Some(answer) = ready() {
            return Some(answer);
        }
        if stopped() || Instant::now() >= end {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20))
    }
}
/// Opens a link in this app and in no other: any program can say that such
/// links are its own. Whether it was handed over.
pub fn open(app: &Application, link: &str, stopped: &dyn Fn() -> bool) -> bool {
    if !hands::may() || stopped() {
        return false;
    }
    if let Some((package, _)) = app.aumid.split_once('!') {
        let handed = || -> windows::core::Result<bool> {
            let how = LauncherOptions::new()?;
            how.SetTargetApplicationPackageFamilyName(&HSTRING::from(package))?;
            let link = Uri::CreateUri(&HSTRING::from(link))?;
            let handing = Launcher::LaunchUriWithOptionsAsync(&link, &how)?;
            // An operation that has begun says `Started`, which is nought.
            let ready = || match handing.Status() {
                Ok(status) if status.0 == 0 => None,
                _ => Some(handing.GetResults()),
            };
            waited(HANDS_OVER, stopped, ready).unwrap_or_else(|| {
                handing.Cancel()?;
                Ok(false)
            })
        };
        return handed().unwrap_or(false);
    }
    let own = app.executable.to_lowercase();
    let theirs = link.split_once(':').and_then(|(scheme, _)| opener(scheme));
    if own.is_empty() || theirs != Some(own) {
        return false;
    }
    let done = unsafe {
        ShellExecuteW(
            None,
            windows::core::w!("open"),
            &HSTRING::from(link),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    done.0 as isize > 32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, executable: &str, aumid: &str) -> Application {
        Application {
            name: name.into(),
            executable: executable.into(),
            aumid: aumid.into(),
            ..Default::default()
        }
    }
    #[test]
    fn a_player_is_known_by_what_windows_says_of_it() {
        let is = |name, executable, aumid| of(&app(name, executable, aumid)).map(|p| p.name);
        let apple = "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App";
        // Whatever the app is called in that language.
        assert_eq!(is("Musik von Apple", "", apple), Some("Apple Music"));
        assert_eq!(is("x", r"c:\apps\spotify.exe", ""), Some("Spotify"));
        let store = "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify";
        assert_eq!(is("Spotify", "", store), Some("Spotify"));
        // A site that was installed runs in its browser.
        let proxy = r"c:\program files\google\chrome\application\chrome_proxy.exe";
        assert_eq!(is("YouTube Music", proxy, ""), Some("YouTube Music"));
        assert_eq!(
            is(
                "Media Player",
                "",
                "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"
            )
            .unwrap(),
            "Media Player"
        );
        for (name, exe) in [
            ("Google Chrome", r"c:\apps\chrome.exe"),
            ("Discord", r"c:\apps\discord.exe"),
            ("", ""),
        ] {
            assert_eq!(is(name, exe, ""), None, "{name}");
        }
    }
    /// A row with a mistake in it would lead nowhere, or to somebody else.
    #[test]
    fn every_row_can_be_used() {
        let mut names = std::collections::HashSet::new();
        for p in PLAYERS {
            assert!(!p.name.is_empty() && !p.said.is_empty(), "{p:?}");
            for said in p.said {
                assert!(names.insert(*said), "{said} is there twice");
                assert_eq!(key(said), *said);
                assert_eq!(called(said).map(|c| c.name), Some(p.name));
            }
            assert!(p.said.contains(&key(p.name).as_str()), "{}", p.name);
            let small = |s: &str| s.to_lowercase() == s;
            assert!(small(p.package) && p.programs.iter().all(|x| small(x)));
            assert!(p.link.is_empty() || p.link.matches("{}").count() == 1);
            assert!(p.site.is_empty() || p.site.starts_with("https://") && p.site.ends_with("{}"));
            assert!(!p.package.is_empty() || !p.programs.is_empty() || !p.site.is_empty());
        }
    }
    /// The words of a song can be anything, and stay where words belong.
    #[test]
    fn words_in_a_link_stay_words() {
        for (words, link) in [
            ("queen", "spotify:search:queen"),
            (" a & b ", "spotify:search:a%20%26%20b"),
            ("x:play?y=1#z", "spotify:search:x%3Aplay%3Fy%3D1%23z"),
            ("{} é", "spotify:search:%7B%7D%20%C3%A9"),
            ("\"/../\r\n", "spotify:search:%22%2F..%2F"),
        ] {
            assert_eq!(filled("spotify:search:{}", words), link, "{words}");
        }
    }
    #[test]
    fn nothing_is_opened_in_a_test() {
        let spotify = app("Spotify", r"c:\apps\spotify.exe", "");
        assert!(!open(&spotify, "spotify:search:queen", &|| false));
        let apple = app("Apple Music", "", "AppleInc.AppleMusicWin_x!App");
        assert!(!open(&apple, "musics://music.apple.com/", &|| false));
    }
    /// Windows can keep a link for as long as a question of its own is open.
    #[test]
    fn a_link_that_is_never_handed_over_is_given_up() {
        let never = || None::<bool>;
        let ms = Duration::from_millis;
        let start = Instant::now();
        assert_eq!(waited(ms(150), &|| false, never), None);
        assert!((ms(150)..ms(3000)).contains(&start.elapsed()));
        // A stop ends it at once.
        let start = Instant::now();
        let stopped = || start.elapsed() > ms(60);
        assert_eq!(waited(Duration::from_secs(60), &stopped, never), None);
        assert!(start.elapsed() < Duration::from_secs(5));
        assert_eq!(waited(ms(0), &|| true, || Some(true)), Some(true));
    }
}
