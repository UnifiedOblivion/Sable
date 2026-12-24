//! Apple's public search for music. It needs no key and no account, and it
//! gets the words somebody searched for and their country. Apple Music's own
//! search goes first: this is for a title that was misheard, or half
//! remembered. Names and links are all that is used of its answer, and they
//! are kept for a day, which Apple allows.
use platform_win::players;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use voice::{acts::Stop, task::asks::plain};
use windows::Win32::Globalization::GetUserDefaultGeoName;

const HOST: &str = "itunes.apple.com";
const DAY: Duration = Duration::from_secs(24 * 3600);
/// So many answers are kept.
const KEPT: usize = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    Song,
    Album,
    Artist,
}
/// What Apple calls it. All of it is material, as in the window of a player.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    pub title: String,
    pub by: String,
    /// Opens it in Apple Music, and never anything else.
    pub link: String,
}

type Kept = Vec<(Instant, String, Vec<Known>)>;
static KEEP: Mutex<Kept> = Mutex::new(vec![]);

/// The country of this PC, in two letters.
fn country() -> String {
    let mut name = [0u16; 16];
    let n = unsafe { GetUserDefaultGeoName(&mut name) }.max(0) as usize;
    let name = String::from_utf16_lossy(&name[..n.saturating_sub(1).min(name.len())]);
    match name.len() == 2 && name.bytes().all(|b| b.is_ascii_uppercase()) {
        true => name,
        false => "US".into(),
    }
}
fn path(words: &str, of: Of, country: &str) -> String {
    let of = match of {
        Of::Song => "song",
        Of::Album => "album",
        Of::Artist => "musicArtist",
    };
    let link = format!("/search?media=music&entity={of}&limit=15&country={country}&term={{}}");
    players::filled(&link, words)
}
fn read(answer: &serde_json::Value, of: Of) -> Vec<Known> {
    let (title, link) = match of {
        Of::Song => ("trackName", "trackViewUrl"),
        Of::Album => ("collectionName", "collectionViewUrl"),
        Of::Artist => ("artistName", "artistLinkUrl"),
    };
    let known = |one: &serde_json::Value| {
        let text = |key: &str| {
            let text = one[key].as_str().unwrap_or_default();
            let line = text.chars().filter(|c| !c.is_control());
            // Some names have signs in them that turn the letters after them.
            plain(&line.take(300).collect::<String>())
        };
        let by = match of {
            Of::Artist => String::new(),
            _ => text("artistName"),
        };
        let link = text(link);
        // Another address is of no use, whoever has written it there.
        let link = link.strip_prefix("https://music.apple.com/");
        let link = link.map(|rest| format!("musics://music.apple.com/{rest}"));
        Some(Known {
            title: Some(text(title)).filter(|t| !t.is_empty())?,
            by,
            link: link.unwrap_or_default(),
        })
    };
    let all = answer["results"].as_array();
    all.into_iter().flatten().filter_map(known).collect()
}
/// Nothing where Apple cannot be reached, and nothing in a test. With whether
/// the words went there: an answer of today is not asked for again.
pub fn ask(words: &str, of: Of, stop: &Stop) -> (Vec<Known>, bool) {
    let path = path(words, of, &country());
    let mut keep = KEEP.lock().unwrap_or_else(|e| e.into_inner());
    keep.retain(|(at, ..)| at.elapsed() < DAY);
    if let Some((.., known)) = keep.iter().find(|(_, asked, _)| *asked == path) {
        return (known.clone(), false);
    }
    drop(keep);
    if !platform_win::hardware::armed() || stop.stopped() {
        return (vec![], false);
    }
    let Some(answer) = crate::weather::get(HOST, &path, stop.flag()) else {
        // Without an answer nobody knows how far they came.
        return (vec![], true);
    };
    let known = read(&answer, of);
    let mut keep = KEEP.lock().unwrap_or_else(|e| e.into_inner());
    keep.push((Instant::now(), path, known.clone()));
    if keep.len() > KEPT {
        keep.remove(0);
    }
    (known, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_gets_the_words_and_the_country_and_nothing_else() {
        assert_eq!(
            path("a & b?country=XX", Of::Song, "DE"),
            "/search?media=music&entity=song&limit=15&country=DE&term=a%20%26%20b%3Fcountry%3DXX"
        );
        let here = country();
        assert!(here.len() == 2 && here.bytes().all(|b| b.is_ascii_uppercase()));
    }
    #[test]
    fn names_and_links_to_apple_are_all_that_is_read() {
        let answer = serde_json::json!({ "resultCount": 3, "results": [
            { "trackName": "Blue Harbour", "artistName": "The Lanterns",
              "previewUrl": "https://audio.example/x.m4a",
              "trackViewUrl": "https://music.apple.com/de/album/x/1?i=2" },
            { "trackName": "\u{202A}Else\nwhere\u{202C}", "artistName": 7,
              "trackViewUrl": "https://evil.example/music.apple.com/" },
            { "artistName": "Nobody" }
        ]});
        assert_eq!(
            read(&answer, Of::Song),
            [
                Known {
                    title: "Blue Harbour".into(),
                    by: "The Lanterns".into(),
                    link: "musics://music.apple.com/de/album/x/1?i=2".into(),
                },
                Known {
                    title: "Elsewhere".into(),
                    ..Default::default()
                }
            ]
        );
        assert_eq!(read(&serde_json::json!([1]), Of::Album), []);
    }
    #[test]
    fn nobody_is_asked_in_a_test() {
        assert_eq!(ask("queen", Of::Artist, &Stop::default()), (vec![], false));
        assert!(KEEP.lock().unwrap().is_empty());
    }
}
