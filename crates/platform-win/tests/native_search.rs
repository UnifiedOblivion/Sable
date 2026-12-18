//! Exercise the cold walker and the cached path with the same real Windows files.
use platform_win::{
    files::{self, Index, Match, HIT_LIMIT},
    preferences::{Preferences, SearchScopePreset},
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

fn lookup(index: &mut Index, p: &Preferences, query: &str) -> Vec<Match> {
    let mut rows = vec![];
    index.search(p, query, || false, |batch| rows.extend(batch));
    rows.sort_by(|a, b| a.path.cmp(&b.path));
    rows
}

#[test]
fn folder_depth_counts_the_selected_folder_and_invalidates_cached_results() {
    let mut dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("target/search-depth-test");
    assert!(files::allowed(&dir));
    let mut p = Preferences {
        search_scope: SearchScopePreset::Deep,
        search_roots: vec![dir.clone()],
        ..Default::default()
    };
    for depth in 1..=9 {
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(format!("depth-probe-{depth}.txt")), b"").unwrap();
        dir.push("level");
    }
    let mut index = Index::default();
    // The fixture lives under target. Check that the default exclusion wins,
    // then allow that directory only in this test's private preferences.
    assert!(lookup(&mut index, &p, "depth-probe-").is_empty());
    p.excluded_dirs.retain(|name| name != "target");
    for (depth, expected) in [(6, 6), (8, 8), (0, 9), (1, 1), (6, 6)] {
        p.max_depth = depth;
        for _ in 0..2 {
            let rows = lookup(&mut index, &p, "depth-probe-");
            assert_eq!(rows.len(), expected);
            assert!(rows.iter().all(|row| row
                .path
                .strip_prefix(&p.search_roots[0])
                .unwrap()
                .components()
                .count()
                <= expected));
        }
    }
}

#[test]
fn first_search_and_resume_agree_across_directory_buffers() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("target/native-search-large");
    assert!(files::allowed(&root));
    fs::create_dir_all(&root).unwrap();
    assert!(files::local(&root));

    // Enough directory records to span multiple Windows enumeration buffers.
    // Most names never match. Matches sit on both sides of the hit cap.
    let mut expected = vec![];
    for n in 0..192 {
        let tag = if n % 16 == 15 { "RésUmé" } else { "ordinary" };
        let path = root.join(format!("draft-{n:03}-{tag}-{}.txt", "a".repeat(112)));
        fs::write(&path, [0; 13]).unwrap();
        if tag != "ordinary" {
            expected.push(path)
        }
    }
    let branch = root.join("nested").join("deep-directory".repeat(14));
    fs::create_dir_all(&branch).unwrap();
    let last = branch.join("Résumé-final-📝.txt");
    fs::write(&last, [0; 13]).unwrap();
    expected.push(last);
    let blocked = root.join("Skip-Me");
    fs::create_dir_all(&blocked).unwrap();
    fs::write(blocked.join("Résumé-blocked.txt"), b"excluded").unwrap();
    expected.sort();
    let mut prefs = Preferences {
        search_scope: SearchScopePreset::Deep,
        search_roots: vec![root.clone(), root],
        excluded_dirs: vec!["skip-me".into()],
        max_depth: 0,
        everything: false,
        ..Default::default()
    };

    let mut index = Index::default();
    let stop = AtomicBool::new(false);
    index.search(
        &prefs,
        "draft",
        || stop.load(Ordering::Relaxed),
        |_| stop.store(true, Ordering::Relaxed),
    );
    assert!(stop.load(Ordering::Relaxed));
    assert_eq!(lookup(&mut index, &prefs, "draft").len(), HIT_LIMIT);

    for source in [&mut index, &mut Index::default()] {
        for term in ["RÉSUMÉ", "résumé"] {
            let rows = lookup(source, &prefs, term);
            assert!(rows
                .iter()
                .all(|r| r.bytes == 13 && r.modified_ms.is_some()));
            let paths: Vec<_> = rows.into_iter().map(|row| row.path).collect();
            assert_eq!(paths, expected);
        }
    }
    prefs.max_depth = 2;
    assert_eq!(lookup(&mut index, &prefs, "résumé").len(), 12);
    assert!(lookup(&mut index, &prefs, "final").is_empty());
}
