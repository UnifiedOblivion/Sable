//! What the voice lane remembers between frames: where the voice sits, the
//! rings its syllables sent out, and the peaks that hang over the meter.
use render::avatar::RING_LIFE;

/// Rings on their way out at once. A seventh takes the oldest one's place.
const RINGS: usize = 6;
/// Seconds a peak hangs before it falls, and how fast it falls then.
const HOLD: f32 = 0.32;
const FALL: f32 = 0.85;
/// The least time between two syllables.
const BEAT: f32 = 0.17;

#[derive(Clone)]
pub struct Lane {
    /// Where along the lane the voice is centred, from 0 to 1.
    pub crest: f32,
    /// Age in seconds and strength.
    pub rings: [(f32, f32); RINGS],
    next: usize,
    /// The loudness of the last half second, which a syllable stands above.
    ground: f32,
    since: f32,
    armed: bool,
    holds: [f32; 28],
}
impl Default for Lane {
    fn default() -> Self {
        Self {
            crest: 0.5,
            rings: [(RING_LIFE, 0.); RINGS],
            next: 0,
            ground: 0.,
            since: BEAT,
            armed: true,
            holds: [0.; 28],
        }
    }
}
impl Lane {
    /// Follow the voice for one frame. `bands` are as drawn.
    pub(super) fn update(
        &mut self,
        dt: f32,
        level: f32,
        bands: &[f32; 28],
        peaks: &mut [f32; 28],
        reduced: bool,
    ) {
        if reduced {
            // Nothing travels: two rings stand where the voice puts them.
            *self = Self {
                crest: centre(bands),
                ..Default::default()
            };
            self.rings[0] = (RING_LIFE * 0.2, level);
            self.rings[1] = (RING_LIFE * 0.5, level * 0.8);
            *peaks = *bands;
            return;
        }
        self.crest += (centre(bands) - self.crest) * (1. - (-dt * 7.).exp());
        for ((peak, hold), band) in peaks.iter_mut().zip(&mut self.holds).zip(bands) {
            if *band >= *peak {
                (*peak, *hold) = (*band, HOLD);
            } else if *hold > 0. {
                *hold -= dt;
            } else {
                *peak = (*peak - dt * FALL).max(*band);
            }
        }
        for ring in &mut self.rings {
            ring.0 = (ring.0 + dt).min(RING_LIFE);
        }
        self.since += dt;
        let rise = level - self.ground;
        self.ground += rise * (1. - (-dt * 6.).exp());
        if self.armed && rise > 0.09 && self.since > BEAT {
            self.rings[self.next] = (0., (0.5 + rise * 1.3).min(1.));
            self.next = (self.next + 1) % RINGS;
            (self.since, self.armed) = (0., false);
        } else if rise < 0.03 {
            self.armed = true;
        }
    }
}
/// The middle of the sound, spread a little so an ordinary voice moves it.
fn centre(bands: &[f32; 28]) -> f32 {
    let (mut sum, mut at) = (0.02, 0.01);
    for (i, band) in bands.iter().enumerate() {
        let weight = band * band;
        sum += weight;
        at += weight * (i as f32 + 0.5) / 28.;
    }
    (0.5 + (at / sum - 0.5) * 1.5).clamp(0.15, 0.85)
}

#[test]
fn a_syllable_sends_one_ring_and_a_peak_hangs_before_it_falls() {
    let mut lane = Lane::default();
    let mut peaks = [0.; 28];
    let sent = |l: &Lane| l.rings.iter().filter(|r| r.0 < RING_LIFE).count();
    let mut run = |lane: &mut Lane, level: f32, frames: usize| {
        for _ in 0..frames {
            lane.update(0.01, level, &[level; 28], &mut peaks, false)
        }
        peaks[0]
    };
    run(&mut lane, 0., 20);
    assert_eq!(sent(&lane), 0);
    // A held note is one syllable, however long it lasts.
    run(&mut lane, 0.6, 60);
    assert_eq!(sent(&lane), 1);
    assert_eq!(run(&mut lane, 0., 20), 0.6);
    assert!(run(&mut lane, 0., 30) < 0.6);
    run(&mut lane, 0.6, 4);
    assert_eq!(sent(&lane), 2);
    run(&mut lane, 0., 200);
    assert_eq!(sent(&lane), 0);
}
