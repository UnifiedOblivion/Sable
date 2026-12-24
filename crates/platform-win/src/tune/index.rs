//! "Open the settings for ...": the right page for any words.
//!
//! Sable's own phrases and page names come first. Behind them stands the
//! list Windows keeps for the search field of its own Settings, with the
//! words of its language. It is Microsoft's, so it is read on this PC and
//! never shipped. Turning its names into words takes seconds: it is done
//! once for each build and language, in the background, and kept as a file.
//! No part of it stays in memory.
use super::*;
use crate::storage;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::{
    core::HSTRING,
    Win32::{Globalization::GetUserDefaultUILanguage, UI::Shell::SHLoadIndirectString},
};

/// A page of Windows' settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub name: String,
    pub uri: String,
}
/// Name and address, the same list that the search has.
const PAGES: &str = include_str!("../../../search/src/settings.tsv");
/// Address and Windows' own names for the page.
const IDS: &str = include_str!("pages.tsv");
const FILE: &str = "windows-pages.tsv";
const PLACE: &str = r"ImmersiveControlPanel\Settings";

fn listed() -> impl Iterator<Item = (&'static str, &'static str)> {
    PAGES.lines().filter_map(|line| line.split_once('\t'))
}
fn page_of(uri: &str) -> Page {
    let name = listed().find(|(_, u)| *u == uri).map(|(n, _)| n);
    Page {
        name: name.unwrap_or("Settings").into(),
        uri: uri.into(),
    }
}
/// The pages these words are about, the best first and at most three. The
/// first may be opened when it stands alone. Nothing when nothing fits.
pub fn pages(words: &str) -> Vec<Page> {
    if let Some(page) = by_name(words) {
        return vec![page];
    }
    let own = words::find(words);
    if !own.is_empty() {
        let mut all: Vec<Page> = vec![];
        for wish in own {
            let page = page_of(&wish.setting.page());
            if !all.contains(&page) {
                all.push(page)
            }
        }
        return all;
    }
    let near = near(words);
    if !near.is_empty() {
        return near;
    }
    let Some(cache) = storage::data_dir().map(|d| d.join(FILE)) else {
        return vec![];
    };
    match std::fs::read_to_string(&cache) {
        Ok(text) if text.starts_with(&stamp()) => ranked(&text, words),
        _ => {
            learn(cache);
            vec![]
        }
    }
}
/// The very name of a page.
fn by_name(words: &str) -> Option<Page> {
    let said = keys(words);
    if said.is_empty() {
        return None;
    }
    let (_, uri) = listed().find(|(name, _)| keys(name) == said)?;
    Some(page_of(uri))
}
fn keys(text: &str) -> Vec<u32> {
    let mut all: Vec<_> = words::heads(text).into_iter().map(|(k, _)| k).collect();
    all.sort();
    all.dedup();
    all
}
/// Pages whose name holds every word that was said.
fn near(words: &str) -> Vec<Page> {
    let said = keys(words);
    if said.is_empty() {
        return vec![];
    }
    let mut all: Vec<_> = listed()
        .filter_map(|(name, uri)| {
            let name = keys(name);
            let all = said.iter().all(|k| name.contains(k));
            all.then_some((name.len(), uri))
        })
        .collect();
    all.sort_by_key(|(n, _)| *n);
    all.dedup_by_key(|(_, uri)| *uri);
    // The shortest name says it best. Several of that length are all meant.
    let best = all.first().map_or(0, |a| a.0);
    all.retain(|(n, _)| *n == best);
    all.into_iter()
        .take(3)
        .map(|(_, uri)| page_of(uri))
        .collect()
}
/// One line for each entry of Windows' list: the address, the title and the
/// words for it.
fn ranked(text: &str, words: &str) -> Vec<Page> {
    let said = words::heads(words);
    let all: f32 = said.iter().map(|(_, w)| w).sum();
    if said.is_empty() {
        return vec![];
    }
    let mut found: Vec<(f32, &str, &str)> = vec![];
    for line in text.lines().skip(1) {
        let mut parts = line.split('\t');
        let (Some(uri), Some(title), Some(more)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let mut score = 0f32;
        for (n, way) in std::iter::once(title).chain(more.split(';')).enumerate() {
            let way = keys(way);
            if way.is_empty() {
                continue;
            }
            let have: f32 = said
                .iter()
                .filter(|(k, _)| way.contains(k))
                .map(|(_, w)| w)
                .sum();
            let more = way
                .iter()
                .filter(|k| !said.iter().any(|(s, _)| s == *k))
                .count();
            // A title counts a little more than a word that leads to it.
            let one = have / all - 0.06 * more as f32 + if n == 0 { 0.05 } else { 0. };
            score = score.max(one)
        }
        if score < 0.7 {
            continue;
        }
        match found.iter_mut().find(|(_, u, _)| *u == uri) {
            Some(old) if old.0 < score => *old = (score, uri, title),
            Some(_) => {}
            None => found.push((score, uri, title)),
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let best = found.first().map_or(0., |f| f.0);
    found.retain(|f| best - f.0 < 0.04);
    found
        .into_iter()
        .take(3)
        .map(|(_, uri, _)| page_of(uri))
        .collect()
}

/// What the file was made from. Another build or language makes it again.
fn stamp() -> String {
    format!("1 {} {}\n", build(), unsafe { GetUserDefaultUILanguage() })
}
/// Read Windows' list once, in the background.
fn learn(cache: PathBuf) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    std::thread::spawn(move || {
        // Behind everything the person does.
        use windows::Win32::System::Threading::*;
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
        let _own = com();
        if let Some(text) = lists()
            .first()
            .and_then(|p| std::fs::read_to_string(p).ok())
        {
            let _ = storage::save(&cache, made(&text, &shown).as_bytes());
        }
        BUSY.store(false, Ordering::Release)
    });
}
fn lists() -> Vec<PathBuf> {
    let system = doors::system32("");
    let Some(dir) = system.parent().map(|windows| windows.join(PLACE)) else {
        return vec![];
    };
    let mut all: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            name.starts_with("AllSystemSettings_") && name.ends_with(".xml")
        })
        .collect();
    // There are several, for kinds of PCs. This one is for people's own.
    all.sort_by_key(|p| !p.to_string_lossy().contains("FDB289F3"));
    all
}
/// A name of Windows' resources in the person's language.
fn shown(name: &str) -> String {
    if !name.starts_with('@') {
        return name.into();
    }
    let mut out = [0u16; 2048];
    match unsafe { SHLoadIndirectString(&HSTRING::from(name), &mut out, None) } {
        Ok(()) => {
            let end = out.iter().position(|c| *c == 0).unwrap_or(0);
            String::from_utf16_lossy(&out[..end])
        }
        Err(_) => String::new(),
    }
}
fn part<'a>(entry: &'a str, tag: &str) -> &'a str {
    let inside = |from: &'a str| {
        let (_, rest) = from.split_once(&format!("<{tag}>"))?;
        Some(rest.split_once(&format!("</{tag}>"))?.0.trim())
    };
    inside(entry).unwrap_or("")
}
/// The whole file from Windows' list. Pages that Sable has no address for
/// are left out: they would open nothing.
fn made(list: &str, shown: &dyn Fn(&str) -> String) -> String {
    let mut out = stamp();
    let mut seen = std::collections::HashSet::new();
    for entry in list.split("<SearchableContent").skip(1) {
        let id = part(entry, "PageID").trim_start_matches("SettingsPage");
        let page = IDS
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .find(|(_, ids)| !id.is_empty() && ids.split(' ').any(|i| i == id));
        let Some((page, _)) = page else { continue };
        let uri = format!("ms-settings:{page}");
        // Many stand there twice, for two states of one of its switches.
        let name = part(entry, "Filename").trim_end_matches("-2");
        if !seen.insert((name, id)) {
            continue;
        }
        let title = shown(part(entry, "Description"));
        if title.is_empty() {
            continue;
        }
        let words = shown(part(entry, "HighKeywords"));
        let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        out.push_str(&format!("{uri}\t{}\t{}\n", clean(&title), clean(&words)))
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn uris(words: &str) -> Vec<String> {
        pages(words).into_iter().map(|p| p.uri).collect()
    }
    #[test]
    fn a_page_is_found_by_its_name_or_by_a_setting_on_it() {
        assert_eq!(uris("bluetooth settings"), ["ms-settings:bluetooth"]);
        assert_eq!(uris("open the display settings"), ["ms-settings:display"]);
        assert_eq!(
            uris("settings for the night light"),
            ["ms-settings:nightlight"]
        );
        assert_eq!(uris("installed apps"), ["ms-settings:appsfeatures"]);
        assert!(uris("the kitchen lights").is_empty() && uris("").is_empty());
    }
    #[test]
    fn every_page_of_the_table_is_one_that_exists() {
        for s in rows() {
            let page = s.page();
            assert!(listed().any(|(_, uri)| uri == page), "{}: {page}", s.id);
        }
        for (name, uri) in listed() {
            assert!(
                !name.is_empty() && uri.starts_with("ms-settings:"),
                "{name}"
            );
        }
        for line in IDS.lines() {
            let (page, ids) = line.split_once('\t').unwrap();
            let uri = format!("ms-settings:{page}");
            assert!(listed().any(|(_, u)| u == uri) && !ids.is_empty(), "{page}");
        }
    }
    /// A small list in the shape of Windows' own, without a word of it.
    #[test]
    fn a_list_becomes_lines_with_addresses() {
        let entry = |file: &str, page: &str, title: &str, words: &str| {
            format!(
                "<SearchableContent X=\"1\"><Filename>{file}</Filename><PageID>{page}</PageID>\
                 <Description>{title}</Description><HighKeywords>{words}</HighKeywords></SearchableContent>"
            )
        };
        let page = "SettingsPagePCSystemBluetooth";
        let list = [
            entry("A", page, "@first", "@words"),
            entry("A-2", page, "@first", "@words"),
            entry("B", "{0123}", "Old panel", "old"),
            entry("C", page, "@missing", ""),
        ]
        .concat();
        let name = |s: &str| match s {
            "@first" => "Gadget\tpairing".into(),
            "@words" => "couple gadgets;join a thing".into(),
            _ => String::new(),
        };
        let text = made(&list, &name);
        let lines: Vec<_> = text.lines().skip(1).collect();
        assert_eq!(
            lines,
            ["ms-settings:bluetooth\tGadget pairing\tcouple gadgets;join a thing"]
        );
        assert_eq!(
            ranked(&text, "pairing a gadget")[0].uri,
            "ms-settings:bluetooth"
        );
        assert_eq!(ranked(&text, "join things")[0].uri, "ms-settings:bluetooth");
        assert!(ranked(&text, "weather").is_empty() && ranked(&text, "").is_empty());
    }
    /// The real list of this PC: read, and only counted.
    #[test]
    fn windows_own_list_can_be_read_where_it_is() {
        // A Windows without its own Settings has no list. Looked for another
        // way than the program does, or a wrong path would pass here.
        let root = std::env::var_os("SystemRoot").unwrap();
        if !PathBuf::from(root).join(PLACE).is_dir() {
            return;
        }
        let list = std::fs::read_to_string(&lists()[0]).unwrap();
        let text = made(&list, &|name| name.trim_start_matches('@').to_owned());
        let lines = text.lines().count();
        assert!(
            lines > 500,
            "{lines} of {}",
            list.matches("<SearchableContent").count()
        );
    }
}
