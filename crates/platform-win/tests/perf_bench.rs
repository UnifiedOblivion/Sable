use platform_win::{
    discovery::{self, Application},
    screens,
};
use std::{hint::black_box, time::Instant};
use windows::Win32::UI::WindowsAndMessaging::GetDesktopWindow;

#[test]
#[ignore]
fn perf_bench_platform() {
    let rects = screens::displays()
        .into_iter()
        .map(|d| d.screen)
        .collect::<Vec<_>>();
    for _ in 0..5 {
        black_box(screens::window_coverage(&rects));
    }
    let t = Instant::now();
    for _ in 0..100 {
        black_box(screens::window_coverage(&rects));
    }
    let ms = t.elapsed().as_secs_f64() * 1e3 / 100.0;
    println!("platform_screens_window_coverage: {ms:.3} ms/call");

    let desk = unsafe { GetDesktopWindow() };
    let t = Instant::now();
    for _ in 0..1000 {
        black_box(screens::fills_its_display(desk));
    }
    let us = t.elapsed().as_secs_f64() * 1e6 / 1000.0;
    println!("platform_screens_fills_its_display: {us:.2} us/call");

    let mut apps: Vec<Application> = (0..250)
        .map(|i| Application {
            id: format!("app:{i}"),
            name: format!("Application Number {i}"),
            executable: format!("c:\\program files\\vendor{i}\\app{i}.exe"),
            aumid: if i % 3 == 0 {
                format!("vendor{i}.app{i}_1234567890!app")
            } else {
                String::new()
            },
            ..Default::default()
        })
        .collect();
    for _ in 0..3 {
        black_box(discovery::running(&mut apps));
    }
    let t = Instant::now();
    for _ in 0..50 {
        black_box(discovery::running(&mut apps));
    }
    let ms = t.elapsed().as_secs_f64() * 1e3 / 50.0;
    println!("platform_discovery_running_250_apps: {ms:.3} ms/call");
}
