//! Deterministic media export. No hotkeys, audio device, WebView or desktop session.
use super::*;
use avatar::Mood;
use std::{fs, path::Path};

const FRAMES: usize = 96;
const DT: f32 = 1. / 30.;

pub fn run(dir: &Path) -> AnyResult<()> {
    if !files::allowed(dir) {
        return Err("Avatar export requires a safe local directory".into());
    }
    fs::create_dir_all(dir)?;
    let r = Renderer::new()?;
    for (name, mood, t) in [
        ("idle", Mood::Idle, 0.),
        ("listening", Mood::Listening, 0.7),
        ("thinking", Mood::Thinking, 1.18),
        ("searching", Mood::Searching, 0.92),
        ("speaking", Mood::Speaking, 0.95),
    ] {
        let image = r.snapshot(512., 512., 1., |c| {
            let turn = if mood == Mood::Searching { 1. } else { 0. };
            c.avatar(0., 0., 512., mood, t, 0.82, turn, VIOLET);
        })?;
        save(&dir.join(format!("avatar_{name}.png")), &image)?;
    }
    let mut notch = Island {
        state: State::Active,
        style: NotchStyle::HardwareNotch,
        mood: Mood::Idle,
        ..Default::default()
    };
    notch.update(0., true);
    let pitch = Palette::of(
        Look {
            material: Material::PitchObsidian,
            ..Default::default()
        },
        false,
    );
    // Prime the meter's release and the active layers for a full cycle first.
    for i in 0..FRAMES {
        advance(&mut notch, i);
    }
    for i in 0..FRAMES {
        advance(&mut notch, i);
        let frame = r.snapshot(500., 88., 3., |c| notch.draw(c, pitch))?;
        save(&dir.join(format!("avatar_frame_{i:03}.png")), &frame)?;
    }
    Ok(())
}

fn save(path: &Path, image: &Image) -> AnyResult<()> {
    fs::write(
        path,
        encode_png(image).ok_or("Could not encode avatar PNG")?,
    )?;
    Ok(())
}

fn advance(notch: &mut Island, i: usize) {
    notch.mood = match i {
        9..=27 => Mood::Listening,
        28..=42 => Mood::Thinking,
        43..=63 => Mood::Searching,
        64..=84 => Mood::Speaking,
        _ => Mood::Idle,
    };
    notch.voice = if notch.mood == Mood::Speaking {
        VoiceVisual::StudioBars
    } else {
        VoiceVisual::Aurora
    };
    // Finish the idle beat just before t=0 so the ribbon and tail advance
    // by one sample across the seam, without duplicating the first PNG.
    let t = if i >= 85 {
        i as f32 - FRAMES as f32
    } else {
        i as f32
    } * DT;
    notch.phase = (t - DT) * 6.;
    let beat = (t * 11. + (t * 6.).sin()).sin().abs();
    let intensity = match notch.mood {
        Mood::Listening => (i - 8).min(28 - i).min(4) as f32 / 4.,
        Mood::Speaking => (i - 63).min(85 - i).min(5) as f32 / 5.,
        _ => 0.,
    };
    notch.energy = Some(intensity * (0.29 + 0.71 * beat));
    notch.update(DT, false);
}
