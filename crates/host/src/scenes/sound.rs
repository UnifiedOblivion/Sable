//! The film's sound, made of nothing but the shell's own cues. Under them
//! lies a quiet bed, which is one cue drawn out until it stands still.
use std::f32::consts::TAU;

/// Samples a second in the cues, and so in the film.
const RATE: usize = 32_000;
#[derive(Default)]
pub struct Sound {
    /// Left and right by turns.
    all: Vec<[f32; 2]>,
}
fn cue(set: &str, name: &str) -> Vec<f32> {
    let cues = concat!(env!("CARGO_MANIFEST_DIR"), "/../voice/assets/cues");
    let bytes = std::fs::read(format!("{cues}/{set}/{name}.pcm")).unwrap();
    let pairs = bytes.as_chunks::<2>().0.iter();
    pairs
        .map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.)
        .collect()
}
/// The end of a cue after its last note was struck, and that note's pitch.
pub struct Ring {
    cue: Vec<f32>,
    hertz: f32,
}
impl Ring {
    pub fn of(set: &str, hertz: f32) -> Self {
        // This one is a single note, struck at once, in every set.
        let cue = cue(set, "answer_ready").split_off(RATE / 12);
        Self { cue, hertz }
    }
    /// A second of it from a place near its start, at another pitch, as loud
    /// everywhere as if it did not die away, and soft at both ends.
    fn piece(&self, place: f32, hertz: f32) -> Vec<f32> {
        let slow = hertz / self.hertz;
        let start = place * 0.12 * RATE as f32;
        let near = |j: usize| {
            let part = &self.cue[j.saturating_sub(400)..(j + 400).min(self.cue.len())];
            let sum: f32 = part.iter().map(|v| v * v).sum();
            (sum / part.len() as f32).sqrt().max(0.002)
        };
        // The loudness changes slowly. Now and then is often enough.
        const STEP: usize = 200;
        let loud: Vec<f32> = (0..=self.cue.len() / STEP)
            .map(|n| near(n * STEP))
            .collect();
        let sample = |i: usize| {
            let at = start + i as f32 * slow;
            let j = (at as usize).min(self.cue.len() - 2);
            let v = self.cue[j] + (self.cue[j + 1] - self.cue[j]) * at.fract();
            let (n, t) = (j / STEP, (j % STEP) as f32 / STEP as f32);
            let next = loud[(n + 1).min(loud.len() - 1)];
            let window = 0.5 - 0.5 * (i as f32 / RATE as f32 * TAU).cos();
            v / (loud[n] + (next - loud[n]) * t) * window
        };
        (0..RATE).map(sample).collect()
    }
}
impl Sound {
    fn mix(&mut self, at: usize, [left, right]: [f32; 2]) {
        if self.all.len() <= at {
            self.all.resize(at + 1, [0.; 2])
        }
        self.all[at][0] += left;
        self.all[at][1] += right
    }
    /// A cue at a moment, from minus one on the left to one on the right.
    pub fn play(&mut self, at: f32, (set, name): (&str, &str), loud: f32, side: f32) {
        let from = (at * RATE as f32) as usize;
        let (left, right) = ((1. - side).min(1.), (1. + side).min(1.));
        for (i, v) in cue(set, name).into_iter().enumerate() {
            self.mix(from + i, [v * loud * left, v * loud * right])
        }
    }
    /// The bed from one moment to another, as deep as `hertz`: the end of a
    /// cue as it rings out, slowed down, in short pieces laid over each other.
    pub fn lie(&mut self, (from, to): (f32, f32), ring: &Ring, hertz: f32, loud: f32) {
        const EVERY: f32 = 0.13;
        const EDGE: f32 = 1.4;
        let pieces = ((to - from) / EVERY) as usize;
        for n in 0..pieces {
            let at = from + n as f32 * EVERY;
            // Two numbers that never fall into step pick the place and side.
            let (a, b) = ((n as f32 * 0.618).fract(), (n as f32 * 0.414).fract());
            let edge = ((at - from) / EDGE).min((to - at) / EDGE).clamp(0., 1.);
            let side = [0.6 + 0.4 * b, 1. - 0.4 * b];
            // A fifth lies above it, further away.
            for (step, share) in [(1., 1.), (1.5, 0.3)] {
                let piece = ring.piece(a, step * hertz);
                for (i, v) in piece.into_iter().enumerate() {
                    let v = v * loud * edge * share;
                    self.mix((at * RATE as f32) as usize + i, side.map(|s| s * v))
                }
            }
        }
    }
    /// Write it as long as the film is, as loud as it can be without harm.
    pub fn save(mut self, path: &std::path::Path, seconds: f32) {
        self.all.resize((seconds * RATE as f32) as usize, [0.; 2]);
        let peak = self.all.iter().flatten().fold(0f32, |m, v| m.max(v.abs()));
        // The loudest moments give way a little, so that the rest is heard.
        // Between two samples a wave can reach higher than both: leave room.
        let full = |v: &f32| (1.8 * v / peak.max(0.01)).tanh() / 1.8f32.tanh() * 0.68;
        let data: Vec<u8> = self
            .all
            .iter()
            .flatten()
            .flat_map(|v| ((full(v) * 32767.) as i16).to_le_bytes())
            .collect();
        let mut file = Vec::with_capacity(data.len() + 44);
        let word = |file: &mut Vec<u8>, v: usize| file.extend((v as u32).to_le_bytes());
        file.extend(b"RIFF");
        word(&mut file, data.len() + 36);
        file.extend(b"WAVEfmt ");
        word(&mut file, 16);
        file.extend([1, 0, 2, 0]);
        word(&mut file, RATE);
        word(&mut file, RATE * 4);
        file.extend([4, 0, 16, 0]);
        file.extend(b"data");
        word(&mut file, data.len());
        file.extend(data);
        std::fs::write(path, file).unwrap()
    }
}
