//! Speech made faster or slower on the PC, at the pitch it has.
//!
//! Short overlapping pieces are laid closer together or farther apart. Each
//! is taken from where it fits best onto the one before it, a few
//! milliseconds around where it should come from, so whole periods of the
//! voice are left out or said twice and nothing is stretched. At the 0.7 to
//! 1.2 of the slider that is hard to tell from a person who talks at that
//! speed. It takes no crate and no table, and works on sound that is still
//! arriving.

/// The step between two pieces. Each is twice as long, so the deepest voice
/// still has two of its periods in one.
const STEP_MS: usize = 14;
/// How far around its place a piece may be taken from: one period of a deep
/// voice in all.
const REACH_MS: usize = 7;

pub(super) struct Pace {
    speed: f64,
    step: usize,
    reach: usize,
    /// Rises over one step. Two of them, one turned round, add up to one.
    rise: Vec<f32>,
    /// What came in and is still needed. `gone` samples were before it.
    input: Vec<f32>,
    gone: usize,
    /// Where the next piece should come from.
    at: f64,
    /// Where the last piece came from.
    last: Option<usize>,
    /// The second half of the last piece, falling.
    tail: Vec<f32>,
}

impl Pace {
    pub fn new(rate: u32, percent: u16) -> Self {
        let ms = |n: usize| (rate as usize * n / 1000).max(1);
        let step = ms(STEP_MS);
        Self {
            speed: percent as f64 / 100.,
            step,
            reach: ms(REACH_MS),
            rise: (0..step)
                .map(|i| {
                    let x = (i as f32 + 0.5) / step as f32;
                    0.5 - 0.5 * (std::f32::consts::PI * x).cos()
                })
                .collect(),
            input: Vec::new(),
            gone: 0,
            at: 0.,
            last: None,
            tail: vec![0.; step],
        }
    }

    pub fn push(&mut self, samples: &[f32], out: &mut Vec<f32>) {
        if self.speed == 1. {
            return out.extend_from_slice(samples);
        }
        self.input.extend_from_slice(samples);
        while self.piece(out) {}
        // Keep what the next piece can still reach.
        let first = (self.at as usize).saturating_sub(self.reach);
        let first = self.last.map_or(0, |l| first.min(l + self.step));
        let drop = first.saturating_sub(self.gone).min(self.input.len());
        self.input.drain(..drop);
        self.gone += drop;
    }

    /// The end: what is left of the input, and the tail after it.
    pub fn finish(&mut self, out: &mut Vec<f32>) {
        if self.speed == 1. || self.input.is_empty() {
            return;
        }
        let end = self.gone + self.input.len();
        self.input
            .extend(std::iter::repeat_n(0., 2 * self.step + 2 * self.reach));
        while self.at < end as f64 && self.piece(out) {}
        out.extend_from_slice(&self.tail);
        self.input.clear();
    }

    /// Lays one piece, if the sound it needs is there.
    fn piece(&mut self, out: &mut Vec<f32>) -> bool {
        let want = self.at as usize;
        if self.gone + self.input.len() < want + self.reach + 2 * self.step {
            return false;
        }
        let from = match self.last {
            None => want,
            // What would have come next had nothing been cut.
            Some(last) => self.fits(last + self.step, want),
        };
        let piece = &self.input[from - self.gone..][..2 * self.step];
        for (i, rise) in self.rise.iter().enumerate() {
            // The first piece has nothing under it to rise from.
            let rise = if self.last.is_none() { 1. } else { *rise };
            out.push(self.tail[i] + piece[i] * rise);
        }
        for (i, tail) in self.tail.iter_mut().enumerate() {
            *tail = piece[self.step + i] * self.rise[self.step - 1 - i];
        }
        self.last = Some(from);
        self.at += self.step as f64 * self.speed;
        true
    }

    /// The place around `want` whose sound is most like what is at `next`.
    fn fits(&self, next: usize, want: usize) -> usize {
        let natural = &self.input[next - self.gone..][..self.step];
        let low = want.saturating_sub(self.reach).max(self.gone);
        let like = |from: usize, skip: usize| {
            let other = &self.input[from - self.gone..][..self.step];
            let (mut both, mut power) = (0f32, 1e-6f32);
            for (a, b) in natural.iter().zip(other).step_by(skip) {
                both += a * b;
                power += b * b;
            }
            both / power.sqrt()
        };
        let best = |places: &mut dyn Iterator<Item = usize>, skip: usize| {
            places
                .map(|from| (from, like(from, skip)))
                .fold((want, f32::MIN), |a, b| if b.1 > a.1 { b } else { a })
                .0
        };
        // Every third place first, then the ones beside the best of them.
        let near = best(&mut (low..=want + self.reach).step_by(3), 2);
        best(&mut (near.saturating_sub(2).max(low)..=near + 2), 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn paced(input: &[f32], percent: u16, cut: usize) -> Vec<f32> {
        let mut pace = Pace::new(24_000, percent);
        let mut out = Vec::new();
        for piece in input.chunks(cut) {
            pace.push(piece, &mut out);
        }
        pace.finish(&mut out);
        out
    }

    /// Something like a voice: a deep tone with the tones above it.
    fn voice(hz: f32, seconds: f32) -> Vec<f32> {
        (0..(24_000. * seconds) as usize)
            .map(|i| {
                let t = i as f32 / 24_000.;
                (1..=8)
                    .map(|n| (TAU * hz * n as f32 * t).sin() * 0.25 / n as f32)
                    .sum()
            })
            .collect()
    }

    /// Times a second the tone goes up through nothing, by its own deepest
    /// tone: everything above it is smoothed away.
    fn pitch(sound: &[f32]) -> f32 {
        let mut low = 0f32;
        let mut ups = 0;
        let smooth: Vec<f32> = sound
            .iter()
            .map(|s| {
                low += (s - low) * 0.02;
                low
            })
            .collect();
        for w in smooth.windows(2) {
            ups += usize::from(w[0] <= 0. && w[1] > 0.);
        }
        ups as f32 * 24_000. / sound.len() as f32
    }

    #[test]
    fn faster_and_slower_speech_keeps_its_pitch_its_level_and_no_click() {
        for hz in [85., 130., 220.] {
            let input = voice(hz, 2.);
            let steepest = |s: &[f32]| {
                s.windows(2)
                    .map(|w| (w[1] - w[0]).abs())
                    .fold(0f32, f32::max)
            };
            for percent in [70, 85, 110, 120] {
                let out = paced(&input, percent, 700);
                let want = input.len() as f32 * 100. / percent as f32;
                assert!((out.len() as f32 / want - 1.).abs() < 0.02, "{percent}");
                let got = pitch(&out[2400..out.len() - 2400]);
                assert!((got / hz - 1.).abs() < 0.03, "{hz} at {percent}: {got}");
                // The end falls away, so it is left out here.
                let body = &out[1200..out.len() - 2400];
                assert!(
                    steepest(body) < steepest(&input) * 1.15,
                    "{hz} at {percent}"
                );
                let loud =
                    |s: &[f32]| (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt();
                let level = loud(&input);
                for part in body.as_chunks::<2400>().0 {
                    assert!((loud(part) / level - 1.).abs() < 0.12, "{hz} at {percent}");
                }
            }
        }
    }

    #[test]
    fn how_the_sound_was_cut_on_its_way_changes_nothing() {
        let input = voice(140., 1.);
        let whole = paced(&input, 115, input.len());
        for cut in [1, 37, 512, 5000] {
            assert_eq!(paced(&input, 115, cut), whole, "{cut}");
        }
        assert_eq!(paced(&input, 100, 37), input);
        assert!(paced(&[], 120, 1).is_empty());
        assert!(paced(&[0.1; 5], 120, 1).len() < 1000);
    }
}
