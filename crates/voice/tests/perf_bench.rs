use platform_win::preferences::{CleanupStyle, Preferences};
use std::{f32::consts::TAU, hint::black_box, time::Instant};
use voice::{bands, cleanup, context::ScreenContext};

#[test]
#[ignore]
fn perf_bench_voice() {
    let samples: Vec<f32> = (0..bands::FFT_SIZE)
        .map(|i| {
            let t = i as f32 / 16_000.0;
            0.4 * (TAU * 440.0 * t).sin()
                + 0.25 * (TAU * 1200.0 * t).sin()
                + 0.15 * (TAU * 3400.0 * t).sin()
        })
        .collect();
    for _ in 0..100 {
        black_box(bands::analyze_frame(&samples, 16_000));
    }
    let t = Instant::now();
    for _ in 0..5000 {
        black_box(bands::analyze_frame(&samples, 16_000));
    }
    let us = t.elapsed().as_secs_f64() * 1e6 / 5000.0;
    println!("voice_bands_analyze_frame: {us:.2} us/frame");

    let prefs = Preferences::default();
    let sc = ScreenContext::default();
    let draft = "um we should connect open router to eleven labs and use git hub with vs code \
                 and type script before we ship the api update to post gres and redis";
    for _ in 0..50 {
        black_box(cleanup::dictation(draft, CleanupStyle::Clean, &sc, &prefs));
    }
    let t = Instant::now();
    for _ in 0..1000 {
        black_box(cleanup::dictation(draft, CleanupStyle::Clean, &sc, &prefs));
    }
    let us = t.elapsed().as_secs_f64() * 1e6 / 1000.0;
    println!("voice_cleanup_dictation: {us:.2} us/call");

    // The check of a cleanup, for a short take, two minutes and half an hour.
    let said = "um so the dentist moved my appointment to three thirty on Monday, no, on Tuesday, \
                so I leave the office early and the report goes to Thomas before lunch. ";
    let answer =
        "The dentist moved my appointment to 3:30 on Tuesday, so I leave the office early \
                  and the report goes to Thomas before lunch. ";
    for (times, turns) in [(1, 200), (10, 20), (160, 1)] {
        let (said, answer) = (said.repeat(times), answer.repeat(times));
        let (said, answer) = (said.trim(), answer.trim());
        let t = Instant::now();
        for _ in 0..turns {
            let used = cleanup::accepted(said, answer, prefs.cleanup_strength);
            assert_eq!(used.as_deref(), Some(answer));
        }
        let ms = t.elapsed().as_secs_f64() * 1e3 / turns as f64;
        println!(
            "voice_cleanup_check of {} words: {ms:.3} ms",
            said.split(' ').count()
        );
    }
}
