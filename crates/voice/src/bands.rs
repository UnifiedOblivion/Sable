//! Pure-Rust 1024-point radix-2 FFT mapping live PCM audio into 28
//! log-spaced acoustic bands and RMS energy stored in lock-free atomics
//! for the Notch render thread.

use std::f32::consts::TAU;
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
    LazyLock,
};

struct Tables {
    bit_rev: Vec<(usize, usize)>,
    twiddles: [(f32, f32); FFT_SIZE - 1],
    hann: [f32; FFT_SIZE],
    bounds: [(f32, f32); BANDS],
}

static TABLES: LazyLock<Tables> = LazyLock::new(|| {
    let mut bit_rev = Vec::new();
    let mut j = 0usize;
    for i in 1..FFT_SIZE {
        let mut bit = FFT_SIZE >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            bit_rev.push((i, j));
        }
    }
    let mut twiddles = [(0.0f32, 0.0f32); FFT_SIZE - 1];
    let mut len = 2usize;
    while len <= FFT_SIZE {
        let half = len >> 1;
        let base = half - 1;
        let step = -TAU / len as f32;
        for k in 0..half {
            let angle = step * k as f32;
            twiddles[base + k] = (angle.cos(), angle.sin());
        }
        len <<= 1;
    }
    let denom = (FFT_SIZE - 1) as f32;
    let hann = std::array::from_fn(|idx| 0.5 * (1.0 - (TAU * idx as f32 / denom).cos()));
    let ratio = MAX_HZ / MIN_HZ;
    let bounds = std::array::from_fn(|band| {
        (
            MIN_HZ * ratio.powf(band as f32 / BANDS as f32),
            MIN_HZ * ratio.powf((band + 1) as f32 / BANDS as f32),
        )
    });
    Tables {
        bit_rev,
        twiddles,
        hann,
        bounds,
    }
});

pub const FFT_SIZE: usize = 1024;
pub const BANDS: usize = 28;
/// Lowest and highest frequencies mapped across the 28 acoustic bands.
/// Chosen so 16 kHz capture (Nyquist 8 kHz) fills every band cleanly.
pub const MIN_HZ: f32 = 80.0;
pub const MAX_HZ: f32 = 7600.0;

/// Lock-free acoustic spectrum shared between an active audio worker
/// (capture or speech playback) and the Notch render thread.
pub struct LiveSpectrum {
    bands: [AtomicU32; BANDS],
    rms: AtomicU32,
    active: AtomicBool,
}

impl Default for LiveSpectrum {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveSpectrum {
    pub fn new() -> Self {
        Self {
            bands: std::array::from_fn(|_| AtomicU32::new(0)),
            rms: AtomicU32::new(0),
            active: AtomicBool::new(false),
        }
    }

    pub fn publish(&self, bands: &[f32; BANDS], rms: f32) {
        for (slot, &val) in self.bands.iter().zip(bands.iter()) {
            let v = if val.is_finite() {
                val.clamp(0.0, 1.0)
            } else {
                0.0
            };
            slot.store(v.to_bits(), Ordering::Relaxed);
        }
        let level = if rms.is_finite() {
            rms.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.rms.store(level.to_bits(), Ordering::Relaxed);
        self.active.store(true, Ordering::Release);
    }

    pub fn clear(&self) {
        self.active.store(false, Ordering::Release);
        for slot in &self.bands {
            slot.store(0, Ordering::Relaxed);
        }
        self.rms.store(0, Ordering::Relaxed);
    }

    /// Returns `Some((bands, rms))` while an audio worker is actively
    /// publishing frames, or `None` at rest. Zero locks, zero allocations.
    pub fn snapshot(&self) -> Option<([f32; BANDS], f32)> {
        if !self.active.load(Ordering::Acquire) {
            return None;
        }
        let mut out = [0.0f32; BANDS];
        for (dst, slot) in out.iter_mut().zip(self.bands.iter()) {
            *dst = f32::from_bits(slot.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        }
        let rms = f32::from_bits(self.rms.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        Some((out, rms))
    }
}

/// Frequency boundaries `[lo, hi]` in Hz for band `i` in `0..28`.
pub fn band_bounds(band: usize) -> (f32, f32) {
    if band < BANDS {
        return TABLES.bounds[band];
    }
    let ratio = MAX_HZ / MIN_HZ;
    let lo = MIN_HZ * ratio.powf(band as f32 / BANDS as f32);
    let hi = MIN_HZ * ratio.powf((band + 1) as f32 / BANDS as f32);
    (lo, hi)
}

/// Which of the 28 log-spaced bands a frequency `hz` falls into.
pub fn band_for_freq(hz: f32) -> usize {
    if hz <= MIN_HZ {
        return 0;
    }
    if hz >= MAX_HZ {
        return BANDS - 1;
    }
    let pos = (hz / MIN_HZ).ln() / (MAX_HZ / MIN_HZ).ln() * BANDS as f32;
    (pos.floor() as usize).min(BANDS - 1)
}

/// In-place iterative radix-2 Cooley-Tukey FFT on 1024 complex samples.
fn fft_1024(re: &mut [f32; FFT_SIZE], im: &mut [f32; FFT_SIZE]) {
    let tables = &*TABLES;
    // Bit-reversal permutation.
    for &(i, j) in &tables.bit_rev {
        re.swap(i, j);
        im.swap(i, j);
    }
    // Butterfly stages.
    let mut len = 2usize;
    while len <= FFT_SIZE {
        let half = len >> 1;
        let twiddles = &tables.twiddles[half - 1..half - 1 + half];
        for start in (0..FFT_SIZE).step_by(len) {
            for (k, &(wr, wi)) in twiddles.iter().enumerate() {
                let u = start + k;
                let v = u + half;
                let tr = re[v] * wr - im[v] * wi;
                let ti = re[v] * wi + im[v] * wr;
                re[v] = re[u] - tr;
                im[v] = im[u] - ti;
                re[u] += tr;
                im[u] += ti;
            }
        }
        len <<= 1;
    }
}

/// Analyze a single mono window (padded or truncated to 1024 samples) at
/// `sample_rate` Hz into 28 log-spaced band levels `[0.0..=1.0]` and RMS `[0.0..=1.0]`.
pub fn analyze_frame(samples: &[f32], sample_rate: u32) -> ([f32; BANDS], f32) {
    if samples.is_empty() || sample_rate == 0 {
        return ([0.0; BANDS], 0.0);
    }
    let tables = &*TABLES;
    let mut re = [0.0f32; FFT_SIZE];
    let mut im = [0.0f32; FFT_SIZE];
    let count = samples.len().min(FFT_SIZE);
    let offset = FFT_SIZE - count;
    let mut sum_sq = 0.0f32;
    let tail = &samples[samples.len() - count..];
    for (i, &s) in tail.iter().enumerate() {
        let s = if s.is_finite() { s } else { 0.0 };
        sum_sq += s * s;
        let idx = offset + i;
        re[idx] = s * tables.hann[idx];
    }
    let raw_rms = (sum_sq / count as f32).sqrt();
    if raw_rms < 1e-6 {
        return ([0.0; BANDS], 0.0);
    }
    fft_1024(&mut re, &mut im);

    // Coherent gain of Hann window is 0.5; single-sided scale is 2 / (N * 0.5) = 4 / N.
    let norm = 4.0 / FFT_SIZE as f32;
    let bin_hz = sample_rate as f32 / FFT_SIZE as f32;
    let nyquist_bin = FFT_SIZE / 2;
    let mut bands = [0.0f32; BANDS];

    for (b, slot) in bands.iter_mut().enumerate() {
        let (lo_hz, hi_hz) = tables.bounds[b];
        let k_lo = ((lo_hz / bin_hz).floor() as usize).clamp(1, nyquist_bin - 1);
        let k_hi = ((hi_hz / bin_hz).ceil() as usize).clamp(k_lo + 1, nyquist_bin);
        let mut peak = 0.0f32;
        for k in k_lo..k_hi {
            let mag = re[k].hypot(im[k]) * norm;
            if mag > peak {
                peak = mag;
            }
        }
        // Noise gate keeps silence strictly at 0.0; perceptual compression keeps speech lively.
        *slot = if peak < 1e-4 {
            0.0
        } else {
            (peak * 1.45).min(1.0).powf(0.55)
        };
    }

    // Perceptual RMS level scaled for speech dynamics (0.25 RMS ~ 0.85 visual energy).
    let rms = (raw_rms * 3.2).clamp(0.0, 1.0).sqrt();
    (bands, rms)
}

/// Streaming sliding-window analyzer that runs a 1024-point FFT every hop
/// and publishes directly to a `LiveSpectrum` without allocating.
pub struct Analyzer {
    sample_rate: u32,
    hop: usize,
    ring: [f32; FFT_SIZE],
    ordered: [f32; FFT_SIZE],
    cursor: usize,
    since_hop: usize,
}

impl Analyzer {
    pub fn new(sample_rate: u32) -> Self {
        let rate = sample_rate.max(8_000);
        // ~16 ms hop for ~60 Hz acoustic updates regardless of sample rate.
        let hop = ((rate as usize) / 60).clamp(128, FFT_SIZE);
        Self {
            sample_rate: rate,
            hop,
            ring: [0.0; FFT_SIZE],
            ordered: [0.0; FFT_SIZE],
            cursor: 0,
            since_hop: 0,
        }
    }

    /// Push mono `f32` samples and publish whenever a hop completes.
    pub fn push(&mut self, samples: &[f32], target: &LiveSpectrum) {
        for &s in samples {
            self.ring[self.cursor] = if s.is_finite() { s } else { 0.0 };
            self.cursor = (self.cursor + 1) & (FFT_SIZE - 1);
            self.since_hop += 1;
            if self.since_hop >= self.hop {
                self.since_hop = 0;
                self.emit(target);
            }
        }
    }

    fn emit(&mut self, target: &LiveSpectrum) {
        let tail = FFT_SIZE - self.cursor;
        self.ordered[..tail].copy_from_slice(&self.ring[self.cursor..]);
        self.ordered[tail..].copy_from_slice(&self.ring[..self.cursor]);
        let (bands, rms) = analyze_frame(&self.ordered, self.sample_rate);
        target.publish(&bands, rms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_reads_zero_across_all_bands() {
        let zeros = [0.0f32; FFT_SIZE];
        let (bands, rms) = analyze_frame(&zeros, 16_000);
        assert_eq!(rms, 0.0);
        assert!(bands.iter().all(|&b| b == 0.0), "{bands:?}");

        let spec = LiveSpectrum::new();
        assert!(spec.snapshot().is_none());
        spec.publish(&bands, rms);
        assert_eq!(spec.snapshot(), Some(([0.0; BANDS], 0.0)));
        spec.clear();
        assert!(spec.snapshot().is_none());
    }

    #[test]
    fn one_khz_sine_lights_exact_expected_band() {
        let sr = 16_000u32;
        let freq = 1000.0f32;
        let samples: Vec<f32> = (0..FFT_SIZE)
            .map(|i| 0.7 * (TAU * freq * i as f32 / sr as f32).sin())
            .collect();
        let (bands, rms) = analyze_frame(&samples, sr);
        let expected = band_for_freq(freq);
        let (lo, hi) = band_bounds(expected);
        assert!(lo <= freq && freq < hi, "{freq} not in [{lo}, {hi})");

        let (peak_idx, &peak_val) = bands
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap();
        assert_eq!(
            peak_idx, expected,
            "1 kHz peaked at band {peak_idx} instead of {expected}: {bands:?}"
        );
        assert!(peak_val > 0.8, "expected strong peak, got {peak_val}");
        assert!(rms > 0.5, "expected active rms, got {rms}");
        // Non-adjacent bands stay quiet.
        for (i, &val) in bands.iter().enumerate() {
            if i.abs_diff(expected) > 1 {
                assert!(
                    val < 0.08,
                    "unexpected leakage in band {i}: {val} (expected band {expected})"
                );
            }
        }
    }

    #[test]
    fn streaming_analyzer_publishes_to_live_spectrum() {
        let spec = LiveSpectrum::new();
        let mut analyzer = Analyzer::new(16_000);
        let sine: Vec<f32> = (0..FFT_SIZE)
            .map(|i| 0.6 * (TAU * 1000.0 * i as f32 / 16_000.0).sin())
            .collect();
        analyzer.push(&sine, &spec);
        let (bands, rms) = spec.snapshot().expect("spectrum published");
        let peak = bands
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap()
            .0;
        assert_eq!(peak, band_for_freq(1000.0));
        assert!(rms > 0.5);
    }

    #[test]
    fn precomputed_tables_match_direct_formulas_bit_for_bit() {
        let denom = (FFT_SIZE - 1) as f32;
        for (idx, &w) in TABLES.hann.iter().enumerate() {
            let expected = 0.5 * (1.0 - (TAU * idx as f32 / denom).cos());
            assert_eq!(w.to_bits(), expected.to_bits());
        }
        let ratio = MAX_HZ / MIN_HZ;
        for band in 0..BANDS {
            let lo = MIN_HZ * ratio.powf(band as f32 / BANDS as f32);
            let hi = MIN_HZ * ratio.powf((band + 1) as f32 / BANDS as f32);
            assert_eq!(band_bounds(band).0.to_bits(), lo.to_bits());
            assert_eq!(band_bounds(band).1.to_bits(), hi.to_bits());
        }
        // Reference direct FFT on a multi-tone signal must match bit-for-bit.
        let samples: Vec<f32> = (0..FFT_SIZE)
            .map(|i| {
                let t = i as f32 / 16_000.0;
                0.4 * (TAU * 440.0 * t).sin() + 0.25 * (TAU * 2300.0 * t).cos()
            })
            .collect();
        let mut re_ref = [0.0f32; FFT_SIZE];
        let mut im_ref = [0.0f32; FFT_SIZE];
        for i in 0..FFT_SIZE {
            re_ref[i] = samples[i] * (0.5 * (1.0 - (TAU * i as f32 / denom).cos()));
        }
        let mut re_opt = re_ref;
        let mut im_opt = im_ref;
        let mut j = 0usize;
        for i in 1..FFT_SIZE {
            let mut bit = FFT_SIZE >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j ^= bit;
            if i < j {
                re_ref.swap(i, j);
                im_ref.swap(i, j);
            }
        }
        let mut len = 2usize;
        while len <= FFT_SIZE {
            let half = len >> 1;
            let step = -TAU / len as f32;
            for start in (0..FFT_SIZE).step_by(len) {
                for k in 0..half {
                    let angle = step * k as f32;
                    let (wr, wi) = (angle.cos(), angle.sin());
                    let u = start + k;
                    let v = u + half;
                    let tr = re_ref[v] * wr - im_ref[v] * wi;
                    let ti = re_ref[v] * wi + im_ref[v] * wr;
                    re_ref[v] = re_ref[u] - tr;
                    im_ref[v] = im_ref[u] - ti;
                    re_ref[u] += tr;
                    im_ref[u] += ti;
                }
            }
            len <<= 1;
        }
        fft_1024(&mut re_opt, &mut im_opt);
        for i in 0..FFT_SIZE {
            assert_eq!(re_opt[i].to_bits(), re_ref[i].to_bits());
            assert_eq!(im_opt[i].to_bits(), im_ref[i].to_bits());
        }
    }
}
