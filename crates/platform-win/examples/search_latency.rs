//! Pass local roots, or --saved-scope to use only the configured scope.
//! Append --workload to --saved-scope to measure both first hits and full
//! misses with independent, empty Sable indexes. The OS file cache is unchanged.
//! Use --saved-scope --depths to compare folder limits without changing settings.
//! Reports aggregate timings. Never contacts an external index or prints paths.
use platform_win::{
    files::Index,
    preferences::{Preferences, SearchScopePreset},
};
use std::time::Instant;

fn main() {
    let saved = std::env::args_os()
        .nth(1)
        .is_some_and(|s| s == "--saved-scope");
    let mut p = if saved {
        let dir = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
        let bytes = std::fs::read(dir.join("Sable/state.json")).expect("read Sable scope");
        Preferences::restore(&bytes)
    } else {
        let search_roots: Vec<_> = std::env::args_os().skip(1).map(Into::into).collect();
        assert!(!search_roots.is_empty());
        Preferences {
            search_scope: SearchScopePreset::Deep,
            search_roots,
            max_depth: 0,
            ..Default::default()
        }
    };
    p.everything = false;
    if saved && std::env::args_os().nth(2).is_some_and(|s| s == "--depths") {
        // Rotate the order so that each depth goes first once.
        for depths in [[4, 6, 8], [6, 8, 4], [8, 4, 6]] {
            for depth in depths {
                p.max_depth = depth;
                println!("depth {depth}");
                measure(&mut Index::default(), &p, "specific", "cargo.toml");
                measure(&mut Index::default(), &p, "miss", "__sable_no_match_01__");
            }
        }
        return;
    }
    println!(
        "{} roots, depth {}, {} exclusions",
        platform_win::files::roots(&p).len(),
        p.max_depth,
        p.excluded_dirs.len()
    );
    if saved
        && std::env::args_os()
            .nth(2)
            .is_some_and(|s| s == "--workload")
    {
        // Common, narrower and absent. A fresh Index per case prevents
        // the first measurement from priming either of the next two.
        for (case, term) in [
            ("common", "readme"),
            ("specific", "cargo.toml"),
            ("miss", "__sable_no_match_01__"),
        ] {
            let mut index = Index::default();
            measure(&mut index, &p, case, term);
            if case == "miss" {
                measure(&mut index, &p, "repeat", "__sable_no_match_02__");
            }
        }
        return;
    }
    let mut index = Index::default();
    let probes: &[_] = if saved {
        &[
            "__sable_no_match_01__",
            "__sable_no_match_02__",
            "__sable_no_match_03__",
        ]
    } else {
        &[
            "__sable_no_match_01__",
            "__sable_no_match_02__",
            "Cargo.toml",
            "__sable_no_match_03__",
            "winuser.h",
            "__sable_no_match_04__",
        ]
    };
    for query in probes {
        measure(&mut index, &p, query, query)
    }
}

fn measure(index: &mut Index, p: &Preferences, case: &str, query: &str) {
    let start = Instant::now();
    let mut count = 0;
    let mut first = None;
    let mut page = None;
    index.search(
        p,
        query,
        || false,
        |rows| {
            if !rows.is_empty() {
                first.get_or_insert(start.elapsed());
            }
            count += rows.len();
            if count >= 10 {
                page.get_or_insert(start.elapsed());
            }
        },
    );
    let elapsed = start.elapsed();
    let ms = |d: Option<std::time::Duration>| {
        d.map_or_else(
            || "-".to_owned(),
            |t| format!("{:.3}", t.as_secs_f64() * 1000.),
        )
    };
    println!(
        "{case}: {count} hits, first {} ms, page {} ms, total {} ms",
        ms(first),
        ms(page),
        ms(Some(elapsed))
    );
}
