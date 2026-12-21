//! What ranking costs, without a window or a live catalog. Run with
//! `cargo test --release --locked -p search --test rank_bench -- --ignored
//! --nocapture`.
use search::{CatalogSnapshot, Entry, Kind, Search};
use std::time::Instant;

#[test]
#[ignore]
fn rank_bench() {
    for apps in [400, 10_000] {
        let words = [
            "Studio", "Visual", "Code", "Display", "Note", "Player", "Terminal", "Cloud",
        ];
        let rows = (0..apps)
            .map(|i| {
                let name = format!("{} {} {i}", words[i % 8], words[i / 8 % 8]);
                Entry::new(i as u32, &name, Kind::App, "", &name, "")
            })
            .collect();
        let mut s = Search::new(CatalogSnapshot::live(rows));
        for q in ["d", "dis", "display", "code visual", "dsiplay", "zzqx"] {
            let mut times: Vec<f64> = (0..400)
                .map(|_| {
                    let start = Instant::now();
                    s.query(std::hint::black_box(q));
                    start.elapsed().as_secs_f64() * 1000.
                })
                .collect();
            times.sort_by(f64::total_cmp);
            println!(
                "{apps:>6} apps  {q:<12} median {:.4} ms  p95 {:.4} ms",
                times[200], times[380]
            )
        }
    }
}
