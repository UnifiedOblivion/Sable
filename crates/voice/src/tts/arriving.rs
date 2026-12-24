//! A spoken reply that is played while it arrives.
//!
//! One thread takes the pieces from the host and puts them in the `Line`.
//! The other hands them to the output as it asks for more. It begins as soon
//! as what is there, and what comes behind it, lasts to the end. Where that
//! turns out wrong, the sound falls away, waits for more than before and
//! rises again. A sound that is there as a whole goes the same way.

use super::pace::Pace;
use crate::bands::{Analyzer, LiveSpectrum};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// Longest wait for the first piece. A host that makes the whole clip before
/// it sends one needs a while for a long reply.
const FIRST: Duration = Duration::from_secs(45);
/// Longest wait for the next piece.
const NEXT: Duration = Duration::from_secs(10);
/// How long a sound takes to rise from nothing and to fall back to it.
const FADE_MS: usize = 6;

/// Turns the bytes of a host into sound, however they were cut on the way.
pub(super) enum Decoder {
    /// Too few bytes yet to tell one kind from the other.
    New(Vec<u8>),
    Pcm {
        rate: u32,
        channels: usize,
        /// The first bytes of a sample whose others are still to come.
        rest: Vec<u8>,
    },
    /// A WAV says at its head how long it is, so it is read when it is whole.
    Wav(Vec<u8>),
}

impl Decoder {
    pub fn new() -> Self {
        Self::New(Vec::new())
    }

    pub fn push(&mut self, mime: &str, bytes: &[u8], out: &mut Vec<f32>) -> Result<(), String> {
        match self {
            Self::New(held) => {
                held.extend_from_slice(bytes);
                if held.len() < 4 {
                    return Ok(());
                }
                let held = std::mem::take(held);
                self.settle(mime, held, out)
            }
            Self::Wav(held) => {
                held.extend_from_slice(bytes);
                Ok(())
            }
            Self::Pcm { channels, rest, .. } => {
                let frame = 2 * *channels;
                let mut bytes = bytes;
                if !rest.is_empty() {
                    let (head, tail) = bytes.split_at(bytes.len().min(frame - rest.len()));
                    rest.extend_from_slice(head);
                    bytes = tail;
                    if rest.len() < frame {
                        return Ok(());
                    }
                    out.push(mono(rest));
                    rest.clear();
                }
                let whole = bytes.chunks_exact(frame);
                rest.extend_from_slice(whole.remainder());
                out.extend(whole.map(mono));
                Ok(())
            }
        }
    }

    fn settle(&mut self, mime: &str, held: Vec<u8>, out: &mut Vec<f32>) -> Result<(), String> {
        if held.starts_with(b"RIFF") {
            *self = Self::Wav(held);
            return Ok(());
        }
        let mime = mime.to_ascii_lowercase();
        if ![
            "audio/pcm",
            "audio/l16",
            "application/octet-stream",
            "audio/x-pcm",
        ]
        .iter()
        .any(|kind| mime.starts_with(kind))
        {
            return Err("Voice needs 16-bit PCM audio".into());
        }
        let field = |name: &str| {
            mime.split(';')
                .find_map(|p| p.trim().strip_prefix(name)?.parse::<u32>().ok())
        };
        let rate = field("rate=").unwrap_or(24000);
        let channels = field("channels=").unwrap_or(1) as usize;
        if !(8000..=96000).contains(&rate) || !(1..=2).contains(&channels) {
            return Err("Unexpected speech format".into());
        }
        *self = Self::Pcm {
            rate,
            channels,
            rest: Vec::new(),
        };
        self.push("", &held, out)
    }

    /// The rate of the sound, once it is known.
    pub fn rate(&self) -> Option<u32> {
        match self {
            Self::Pcm { rate, .. } => Some(*rate),
            _ => None,
        }
    }

    /// Whether the bytes stop in the middle of a sample.
    pub fn cut(&self) -> bool {
        matches!(self, Self::Pcm { rest, .. } if !rest.is_empty())
    }

    /// The end of the bytes. The rate, and a WAV as a whole.
    pub fn finish(self, mime: &str, out: &mut Vec<f32>) -> Result<u32, String> {
        match self {
            Self::Pcm { rate, .. } => Ok(rate),
            Self::Wav(held) => {
                let (rate, samples) = super::parse_wav_mono_f32(&held)?;
                out.extend(samples);
                Ok(rate)
            }
            Self::New(held) if held.len() < 2 => Err("Voice needs 16-bit PCM audio".into()),
            Self::New(held) => {
                let mut last = Self::New(Vec::new());
                last.settle(mime, held, out)?;
                last.rate().ok_or("Unexpected speech format".into())
            }
        }
    }
}

fn mono(frame: &[u8]) -> f32 {
    let parts = frame.as_chunks::<2>().0;
    let sum: f32 = parts
        .iter()
        .map(|v| i16::from_le_bytes(*v) as f32 / 32768.)
        .sum();
    sum / parts.len().max(1) as f32
}

/// What has arrived and is not played yet.
#[derive(Default)]
struct Waiting {
    sound: VecDeque<f32>,
    /// Samples a second, once known.
    rate: u32,
    /// Everything that ever came, and how much of it came first.
    got: usize,
    first: usize,
    first_at: Option<Instant>,
    last_at: Option<Instant>,
    end: Option<Result<(), String>>,
}

#[derive(Default)]
pub(super) struct Line {
    waiting: Mutex<Waiting>,
    news: Condvar,
    /// Nobody listens any more.
    left: AtomicBool,
}

impl Line {
    /// A sound that is there as a whole.
    pub fn whole(rate: u32, samples: Vec<f32>) -> Self {
        Self {
            waiting: Mutex::new(Waiting {
                got: samples.len(),
                first: samples.len(),
                sound: samples.into(),
                rate,
                end: Some(Ok(())),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Waiting> {
        // A thread that ended in a panic left sound behind, not a lie.
        self.waiting.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn add(&self, rate: u32, samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
        let now = Instant::now();
        let mut w = self.lock();
        w.rate = rate;
        if w.first_at.is_none() {
            w.first_at = Some(now);
            w.first = samples.len();
        }
        w.last_at = Some(now);
        w.got += samples.len();
        w.sound.extend(samples);
        self.news.notify_all();
    }

    pub fn end(&self, how: Result<(), String>) {
        self.lock().end = Some(how);
        self.news.notify_all();
    }

    pub fn left(&self) -> bool {
        self.left.load(Ordering::Acquire)
    }
}

/// Where the sound goes: the PC's output, or a tape in a test.
pub(super) trait Speaker {
    fn rate(&self) -> u32;
    /// Waits a moment for room, and says how many samples there is room for.
    fn room(&mut self) -> Result<usize, String>;
    /// Takes that many. The first ones start it.
    fn write(&mut self, samples: &[f32]) -> Result<(), String>;
    /// Waits until what was written is heard.
    fn drain(&mut self, cancel: &AtomicBool);
}

/// Whether what is there lasts to the end, so that a sound begun now does
/// not break off. All times in seconds of the sound as it is played.
#[derive(Debug, Clone, Copy)]
pub(super) struct Enough {
    /// Here and not played.
    pub here: f64,
    /// Came after the first piece, and how long that took.
    pub since: f64,
    pub took: f64,
    /// Probably still to come.
    pub left: f64,
    /// How often it broke off already.
    pub broke: u32,
}

impl Enough {
    /// The least to begin with, where the rest is known to come quickly.
    const LEAST: f64 = 0.16;
    /// Where nothing is known yet.
    const BLIND: f64 = 0.4;
    /// Nobody waits longer than for this much.
    const MOST: f64 = 6.;

    pub fn yes(self) -> bool {
        let again = f64::from(1u32 << self.broke.min(4));
        // One more piece within a blink says nothing about the ones after.
        if self.took < 0.04 {
            return self.here >= Self::BLIND * again;
        }
        // A host is never as steady as it was.
        let speed = (self.since / self.took * 0.85).max(0.01);
        let late = self.left * (1. / speed - 1.).max(0.);
        self.here >= late.clamp(Self::LEAST * again, Self::MOST)
    }
}

/// From the sound of a host to the sound of the output: at the speed that
/// was asked for, at the output's rate, at the volume.
struct Mill {
    pace: Pace,
    /// Steps of the output in samples of the host.
    step: f64,
    at: f64,
    before: Option<f32>,
    gain: f32,
    paced: Vec<f32>,
}

impl Mill {
    fn new(from: u32, to: u32, percent: u16, gain: f32) -> Self {
        Self {
            pace: Pace::new(from, percent),
            step: from as f64 / to as f64,
            at: 0.,
            before: None,
            gain,
            paced: Vec::new(),
        }
    }

    fn push(&mut self, samples: &[f32], out: &mut VecDeque<f32>) {
        self.pace.push(samples, &mut self.paced);
        self.resample(out);
    }

    fn finish(&mut self, out: &mut VecDeque<f32>) {
        self.pace.finish(&mut self.paced);
        self.resample(out);
        out.extend(self.before.take().map(|s| s * self.gain));
    }

    fn resample(&mut self, out: &mut VecDeque<f32>) {
        for s in self.paced.drain(..) {
            let Some(before) = self.before.replace(s) else {
                continue;
            };
            while self.at < 1. {
                out.push_back((before + (s - before) * self.at as f32) * self.gain);
                self.at += self.step;
            }
            self.at -= 1.;
        }
    }
}

/// What went wrong, and how many seconds of the host's sound were heard
/// before it did.
#[derive(Debug)]
pub(super) struct Broken {
    pub why: String,
    pub heard: f64,
}

pub(super) struct Play<'a> {
    pub spectrum: Option<&'a LiveSpectrum>,
    pub cancel: &'a AtomicBool,
    pub percent: u16,
    pub gain: f32,
    /// About how long the whole sound is at its own speed, in seconds.
    pub about: f64,
    /// A sound that was made to start hard keeps its start.
    pub soft: bool,
}

#[derive(PartialEq)]
enum State {
    Waiting,
    Playing,
    /// The last of it, already falling.
    Ending,
}

impl Play<'_> {
    /// Plays what is in the line and what still comes, until its end, a stop
    /// or a host that says nothing more.
    pub fn run(&self, line: &Line, out: &mut dyn Speaker) -> Result<(), Broken> {
        let result = self.play(line, out);
        line.left.store(true, Ordering::Release);
        result
    }

    fn play(&self, line: &Line, out: &mut dyn Speaker) -> Result<(), Broken> {
        let rate = out.rate();
        let fade = (rate as usize * FADE_MS / 1000).max(1);
        let broken = |heard: f64| move |why: String| Broken { why, heard };
        let mut analyzer = self.spectrum.map(|_| Analyzer::new(rate));
        let mut mill: Option<Mill> = None;
        // Ready for the output, and how much of it is still rising.
        let mut ready: VecDeque<f32> = VecDeque::new();
        let mut rising = 0;
        let mut state = State::Waiting;
        let (mut heard, mut broke, mut over) = (0f64, 0, false);
        let began = Instant::now();
        let mut room = vec![0f32; 0];
        let mut fresh = Vec::new();
        loop {
            if self.cancel.load(Ordering::Acquire) {
                return Ok(());
            }
            if state == State::Waiting {
                match self.wait(line, began, broke) {
                    Wait::More if heard == 0. => {}
                    // The lights fall with the sound, and the output goes on.
                    Wait::More => {
                        let n = out.room().map_err(broken(heard))?;
                        room.clear();
                        room.resize(n, 0.);
                        self.hand(&room, out, &mut analyzer)
                            .map_err(broken(heard))?;
                    }
                    Wait::Go => {
                        state = State::Playing;
                        rising = if self.soft { fade } else { 0 };
                    }
                    Wait::Over(how) => {
                        if heard > 0. {
                            out.drain(self.cancel);
                        }
                        return how.map_err(broken(heard));
                    }
                }
                continue;
            }
            let n = out.room().map_err(broken(heard))?;
            if n == 0 {
                continue;
            }
            // Enough for this turn, and for a fall if nothing comes after it.
            while state == State::Playing && ready.len() < n + fade {
                {
                    let mut w = line.lock();
                    let some = w.sound.len().min(2048);
                    fresh.clear();
                    fresh.extend(w.sound.drain(..some));
                    if some > 0 && mill.is_none() {
                        mill = Some(Mill::new(w.rate, rate, self.percent, self.gain));
                    }
                    heard += some as f64 / f64::from(w.rate.max(1));
                    over = some == 0 && w.end.is_some();
                }
                if !fresh.is_empty() {
                    if let Some(mill) = &mut mill {
                        mill.push(&fresh, &mut ready);
                    }
                    continue;
                }
                if over {
                    if let Some(mill) = &mut mill {
                        mill.finish(&mut ready);
                    }
                }
                if self.soft {
                    let from = ready.len().saturating_sub(fade);
                    let last = ready.len() - from;
                    for (i, s) in ready.range_mut(from..).enumerate() {
                        *s *= (last - i) as f32 / (last + 1) as f32;
                    }
                }
                state = State::Ending;
            }
            let some = n.min(ready.len());
            room.clear();
            room.extend(ready.drain(..some));
            for s in room.iter_mut().take(rising) {
                *s *= 1. - rising as f32 / (fade + 1) as f32;
                rising -= 1;
            }
            self.hand(&room, out, &mut analyzer)
                .map_err(broken(heard))?;
            if state == State::Ending && ready.is_empty() {
                if over {
                    out.drain(self.cancel);
                    let how = line.lock().end.take().unwrap_or(Ok(()));
                    return how.map_err(broken(heard));
                }
                state = State::Waiting;
                broke += 1;
            }
        }
    }

    fn hand(
        &self,
        samples: &[f32],
        out: &mut dyn Speaker,
        analyzer: &mut Option<Analyzer>,
    ) -> Result<(), String> {
        if let (Some(analyzer), Some(spectrum)) = (analyzer, self.spectrum) {
            analyzer.push(samples, spectrum);
        }
        out.write(samples)
    }

    /// Waits a moment for enough to begin with.
    fn wait(&self, line: &Line, began: Instant, broke: u32) -> Wait {
        let speed = f64::from(self.percent.max(1)) / 100.;
        let mut w = line.lock();
        for turn in 0..2 {
            // What is here is all there will be.
            match &w.end {
                Some(end) if w.sound.is_empty() => return Wait::Over(end.clone()),
                Some(_) => return Wait::Go,
                None => {}
            }
            let rate = f64::from(w.rate.max(1)) * speed;
            let took = w.first_at.map_or(0., |t| t.elapsed().as_secs_f64());
            let enough = Enough {
                here: w.sound.len() as f64 / rate,
                since: (w.got - w.first) as f64 / rate,
                took,
                left: (self.about / speed - w.got as f64 / rate).max(0.),
                broke,
            };
            if enough.yes() {
                return Wait::Go;
            }
            let late = match w.last_at {
                Some(at) => at.elapsed() > NEXT,
                None => began.elapsed() > FIRST,
            };
            if late {
                return Wait::Over(Err("The voice stopped sending".into()));
            }
            // Once it plays, the output sets the beat and this only looks.
            if turn == 0 && broke == 0 {
                w = match self.news(line, w) {
                    Some(w) => w,
                    None => return Wait::More,
                };
            }
        }
        Wait::More
    }

    fn news<'w>(
        &self,
        line: &'w Line,
        w: std::sync::MutexGuard<'w, Waiting>,
    ) -> Option<std::sync::MutexGuard<'w, Waiting>> {
        let (w, _) = line
            .news
            .wait_timeout(w, Duration::from_millis(20))
            .unwrap_or_else(|e| e.into_inner());
        (!self.cancel.load(Ordering::Acquire)).then_some(w)
    }
}

enum Wait {
    More,
    Go,
    Over(Result<(), String>),
}

#[cfg(test)]
#[path = "arriving_tests.rs"]
mod tests;
