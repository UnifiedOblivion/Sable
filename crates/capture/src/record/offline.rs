//! Exercise the installed H.264/AAC encoders and read their timestamps
//! back from memory. No capture session, audio device, player or files.

use super::*;
use windows::Storage::Streams::InMemoryRandomAccessStream;
use windows::Win32::Media::MediaFoundation::{
    MFCreateMFByteStreamOnStreamEx, MFCreateSourceReaderFromByteStream,
    MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READER_FIRST_AUDIO_STREAM,
    MF_SOURCE_READER_FIRST_VIDEO_STREAM,
};

unsafe fn samples(stream: &InMemoryRandomAccessStream, track: u32) -> Vec<(i64, i64)> {
    let bytes = MFCreateMFByteStreamOnStreamEx(&stream.CloneStream().unwrap()).unwrap();
    let reader = MFCreateSourceReaderFromByteStream(&bytes, None).unwrap();
    let mut times = Vec::new();
    loop {
        let mut sample = None;
        let mut flags = 0;
        reader
            .ReadSample(track, 0, None, Some(&mut flags), None, Some(&mut sample))
            .unwrap();
        if let Some(sample) = sample {
            times.push((
                sample.GetSampleTime().unwrap(),
                sample.GetSampleDuration().unwrap(),
            ));
        }
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            break;
        }
    }
    times.sort_unstable();
    times
}

#[test]
#[ignore = "uses the installed Media Foundation H.264 and AAC codecs"]
fn synthetic_motion_still_and_audio_round_trip() {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).unwrap();
        round_trip();
        RoUninitialize();
    }
}

unsafe fn round_trip() {
    let _mf = MediaFoundation::start().unwrap();
    let stream = InMemoryRandomAccessStream::new().unwrap();
    let bytes = MFCreateMFByteStreamOnStreamEx(&stream.CloneStream().unwrap()).unwrap();
    let mut track = AudioTrack {
        rate: 48_000,
        channels: 2,
        written: 0,
    };
    let (w, h, fps) = (640, 360, 30);
    let mut mp4 = Mp4::new(
        Path::new("motion.mp4"),
        Some(&bytes),
        w,
        h,
        fps,
        Some((track.rate, track.channels)),
    )
    .unwrap();
    assert!(mp4.audio.is_some());
    let mut pixels = vec![255; (w * h * 4) as usize];
    let mut clock = Cadence::new(fps);
    let mut expected = Vec::new();
    let end = 3 * SECOND;
    for i in 0..225 {
        let t = ticks(i, 75) + [0, 5_000, -4_000][i as usize % 3];
        // No endpoint packets during the first and last half-second.
        if (38..188).contains(&i) {
            track.packet(&mp4, &[0; 1280], Some(t), i64::MAX).unwrap();
            if i == 38 {
                let through = frames(t, track.rate) + 640;
                assert_eq!(track.written, through);
                // A replayed packet must not move subsequent audio later.
                track.packet(&mp4, &[0; 1280], Some(t), i64::MAX).unwrap();
                assert_eq!(track.written, through);
            }
        }
        mp4.hold(t).unwrap();
        let Some(pts) = clock.select(t) else { continue };
        if (SECOND..2 * SECOND).contains(&pts) || pts >= 5 * SECOND / 2 {
            continue;
        }
        for row in pixels.chunks_exact_mut(w as usize * 4) {
            let x = (i as usize * 7 % (w as usize - 32)) * 4;
            row.fill(255);
            row[x..x + 128].fill(0);
        }
        mp4.write(&pixels, w as usize, h as usize, pts).unwrap();
        expected.push(pts);
    }
    assert_eq!(expected.len(), 45);
    track.pad(&mp4, frames(end, track.rate)).unwrap();
    assert_eq!(track.written, 144_000);
    mp4.finish(end).unwrap();
    drop((mp4, bytes));

    let video = samples(&stream, MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32);
    let audio = samples(&stream, MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32);
    for (name, times) in [("video", &video), ("audio", &audio)] {
        let &(t, duration) = times.last().unwrap();
        eprintln!(
            "{name}: {} samples, start {}, end {}",
            times.len(),
            times[0].0,
            t + duration
        );
        assert!(times.windows(2).all(|p| p[0].0 < p[1].0));
        assert!(times[0].0.abs() < SECOND / 30);
        assert!((end - (t + duration)).abs() < SECOND / 30);
    }
    for pts in expected {
        assert!(
            video.iter().any(|(t, _)| (t - pts).abs() < SECOND / 1000),
            "missing {pts}"
        );
    }
}
