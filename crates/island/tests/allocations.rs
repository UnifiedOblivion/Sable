use island::{Control, Island, LivePreview, State};
use render::*;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

thread_local! {static COUNT:Cell<usize>=const{Cell::new(0)};}
struct Counter;
// SAFETY: forward all allocations and deallocations to the same system allocator.
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        COUNT.set(COUNT.get() + 1);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        unsafe { System.dealloc(p, layout) }
    }
}
#[global_allocator]
static ALLOCATOR: Counter = Counter;

#[test]
fn warm_live_voice_frames_do_not_allocate() {
    let (renderer, bounds) = headless(1000, 460).unwrap();
    let mut cache = None;
    for material in [Material::PitchObsidian, Material::LightLiquidGlass] {
        let p = Palette::of(
            Look {
                material,
                ..Default::default()
            },
            false,
        );
        let mut strip = Island {
            state: State::Active,
            mood: avatar::Mood::Listening,
            engine_label: "Local · Whisper",
            context_badge: "Context · VS Code".into(),
            energy: Some(0.14),
            spectrum: Some([0.6; 28]),
            preview_edits: vec![(1, 2), (3, 4)],
            preview_fresh: 3,
            live_preview: Some(LivePreview {
                label: "Live dictation".into(),
                style: "Clean".into(),
                text: "Connect OpenRouter to useEffect and verify".into(),
                interim: "the latest results".into(),
                streaming: true,
            }),
            ..Default::default()
        };
        strip.update(1., true);
        assert_eq!(strip.control(350., 88.), Some(Control::VoiceEngine));
        assert_eq!(strip.control(430., 88.), Some(Control::VoiceStyle));
        for voice in VoiceVisual::ALL {
            strip.voice = *voice;
            let mut draw = || {
                strip.edit_age = 0.09;
                strip.update(1. / 60., false);
                renderer
                    .frame(&mut cache, bounds, 2., |c| strip.draw(c, p))
                    .unwrap();
            };
            draw();
            draw();
            COUNT.set(0);
            for _ in 0..30 {
                draw()
            }
            assert_eq!(COUNT.get(), 0, "{material:?} {voice:?}");
        }
    }
}
