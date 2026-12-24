//! A host on this PC that sends sound badly, played onto a tape that runs at
//! the speed of a real output. Nothing here opens one.
use super::*;
use std::f32::consts::TAU;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;

const HZ: u32 = 24_000;

/// Takes samples as fast as an output with 50 ms of buffer would.
struct Tape {
    rate: u32,
    began: Option<Instant>,
    heard: Vec<f32>,
    /// When the first sample that is not silence was handed over.
    first: Option<Instant>,
    /// Times the output had nothing left to play.
    starved: usize,
}
impl Tape {
    fn new(rate: u32) -> Self {
        Self {
            rate,
            began: None,
            heard: Vec::new(),
            first: None,
            starved: 0,
        }
    }
}
impl Speaker for Tape {
    fn rate(&self) -> u32 {
        self.rate
    }
    fn room(&mut self) -> Result<usize, String> {
        let buffer = self.rate as usize / 20;
        let Some(began) = self.began else {
            return Ok(buffer);
        };
        std::thread::sleep(Duration::from_millis(10));
        let played = (began.elapsed().as_secs_f64() * f64::from(self.rate)) as usize;
        self.starved += usize::from(played > self.heard.len());
        Ok((played + buffer)
            .saturating_sub(self.heard.len())
            .min(buffer))
    }
    fn write(&mut self, samples: &[f32]) -> Result<(), String> {
        self.began.get_or_insert_with(Instant::now);
        if self.first.is_none() && samples.iter().any(|s| *s != 0.) {
            self.first = Some(Instant::now());
        }
        self.heard.extend_from_slice(samples);
        Ok(())
    }
    fn drain(&mut self, _: &AtomicBool) {}
}

/// A tone at a level of 0.5, as a host would send it.
fn tone(seconds: f32) -> Vec<u8> {
    (0..(HZ as f32 * seconds) as usize)
        .flat_map(|i| {
            let s = (TAU * 220. * i as f32 / HZ as f32).sin() * 16384.;
            (s as i16).to_le_bytes()
        })
        .collect()
}

/// One piece of the sound, and how long the host waits before it.
type Pieces = Vec<(u64, Vec<u8>)>;

fn cut(sound: &[u8], bytes: usize, wait: u64) -> Pieces {
    sound.chunks(bytes).map(|c| (wait, c.to_vec())).collect()
}

/// Sends the pieces in chunks of HTTP, and hangs up without the last one
/// where `whole` is false. Tells when the last piece was sent.
fn host(pieces: Pieces, whole: bool) -> (u16, Arc<Mutex<Vec<Instant>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let sent = Arc::new(Mutex::new(Vec::new()));
    let log = sent.clone();
    std::thread::spawn(move || {
        let Ok((mut s, _)) = listener.accept() else {
            return;
        };
        let _ = s.set_nodelay(true);
        read_request(&mut s);
        let head = "HTTP/1.1 200 OK\r\nContent-Type: audio/pcm;rate=24000;channels=1\r\nTransfer-Encoding: chunked\r\n\r\n";
        let _ = s.write_all(head.as_bytes());
        for (wait, piece) in pieces {
            std::thread::sleep(Duration::from_millis(wait));
            let mut chunk = format!("{:x}\r\n", piece.len()).into_bytes();
            chunk.extend_from_slice(&piece);
            chunk.extend_from_slice(b"\r\n");
            log.lock().unwrap().push(Instant::now());
            if s.write_all(&chunk).is_err() {
                return;
            }
        }
        if whole {
            let _ = s.write_all(b"0\r\n\r\n");
        }
    });
    (port, sent)
}

fn read_request(s: &mut TcpStream) {
    let mut seen = Vec::new();
    let mut piece = [0u8; 4096];
    while !seen.ends_with(b"}") {
        match s.read(&mut piece) {
            Ok(n) if n > 0 => seen.extend_from_slice(&piece[..n]),
            _ => return,
        }
    }
}

struct Played {
    tape: Tape,
    result: Result<(), Broken>,
    asked: Instant,
    sent: Vec<Instant>,
}
impl Played {
    /// From the first piece the host sent to the first sound.
    fn first_sound(&self) -> f64 {
        let first = self.sent[0];
        self.tape.first.unwrap().duration_since(first).as_secs_f64()
    }
}

fn play(pieces: Pieces, whole: bool, about: f64, percent: u16) -> Played {
    let (port, sent) = host(pieces, whole);
    let line = Arc::new(Line::default());
    let into = line.clone();
    let asked = Instant::now();
    let request = crate::http::SpeechRequest::fixture(port, serde_json::json!({}));
    std::thread::spawn(move || {
        let end = super::super::receive(request, &into, &AtomicBool::new(false));
        into.end(end);
    });
    let mut tape = Tape::new(48_000);
    let result = Play {
        spectrum: None,
        cancel: &AtomicBool::new(false),
        percent,
        gain: 1.,
        about,
        soft: true,
    }
    .run(&line, &mut tape);
    let sent = sent.lock().unwrap().clone();
    Played {
        tape,
        result,
        asked,
        sent,
    }
}

/// The steepest step in the tone itself, at 48 kHz.
const STEEP: f32 = 0.5 * TAU * 220. / 48_000.;

fn no_click(heard: &[f32]) {
    assert!(heard[0].abs() < 0.01, "starts at {}", heard[0]);
    assert!(heard[heard.len() - 1].abs() < 0.01);
    for (i, w) in heard.windows(2).enumerate() {
        let step = (w[1] - w[0]).abs();
        // The fall and the rise add a little: a level of 0.5 in 6 ms.
        assert!(step < STEEP * 1.2 + 0.002, "{step} at {i}");
    }
}

/// Silences longer than 5 ms, without the ones before and after everything.
fn gaps(heard: &[f32]) -> usize {
    let first = heard.iter().position(|s| *s != 0.).unwrap();
    let last = heard.iter().rposition(|s| *s != 0.).unwrap();
    let (mut run, mut gaps) = (0, 0);
    for s in &heard[first..=last] {
        run = if *s == 0. { run + 1 } else { 0 };
        gaps += usize::from(run == 240);
    }
    gaps
}

fn level(heard: &[f32]) -> f32 {
    (heard.iter().map(|s| s * s).sum::<f32>() / heard.len() as f32).sqrt()
}

#[test]
fn a_reply_in_pieces_is_heard_at_once_whole_and_without_a_click() {
    // 60 ms of sound every 20 ms, cut in the middle of a sample each time.
    let sound = tone(3.);
    let p = play(cut(&sound, 2881, 20), true, 3., 100);
    p.result.as_ref().unwrap();
    let heard = &p.tape.heard;
    no_click(heard);
    assert_eq!((gaps(heard), p.tape.starved), (0, 0));
    // All of it, at the level it had, from the first piece to the last.
    assert!(
        (heard.len() as f64 / 48_000. - 3.).abs() < 0.06,
        "{}",
        heard.len()
    );
    for part in heard[960..3 * 48_000 - 960].as_chunks::<4800>().0 {
        assert!((level(part) / level(&heard[..48_000]) - 1.).abs() < 0.03);
    }
    // It began long before the last piece was there.
    let first = p.first_sound();
    println!("first sound {:.0} ms after the first piece", first * 1000.);
    assert!(first < 0.2, "{first}");
    assert!(p.tape.first.unwrap() < *p.sent.last().unwrap());
    assert!(p.asked.elapsed() > Duration::from_millis(2900));
}

/// From the moment a reply is handed over to its first sound, by a host that
/// needs `wait` ms before it sends the first of its pieces. Without opening
/// the output, which takes about 20 ms more.
#[test]
#[ignore]
fn how_soon_a_reply_is_heard() {
    for (name, bytes, every, wait) in [
        ("60 ms of sound every 20 ms", 2880, 20, 200),
        ("170 ms of sound every 40 ms", 8192, 40, 200),
        ("as it is spoken, 100 ms each", 4800, 100, 200),
    ] {
        let (mut asked, mut piece) = (Vec::new(), Vec::new());
        for _ in 0..7 {
            let mut pieces = cut(&tone(1.6), bytes, every);
            pieces[0].0 = wait;
            let p = play(pieces, true, 1.6, 100);
            let first = p.tape.first.unwrap();
            asked.push(first.duration_since(p.asked).as_secs_f64() * 1000.);
            piece.push(p.first_sound() * 1000.);
        }
        asked.sort_by(f64::total_cmp);
        piece.sort_by(f64::total_cmp);
        println!(
            "{name}: first sound {:.0} ms after the first piece, {:.0} ms after the reply (host {wait} ms)",
            piece[3], asked[3]
        );
    }
}

#[test]
fn a_slow_host_is_waited_for_as_long_as_it_takes_not_to_break_off() {
    // Sound that takes a quarter longer to come than to be heard.
    let sound = tone(2.);
    let p = play(cut(&sound, 4800, 125), true, 2., 100);
    p.result.as_ref().unwrap();
    no_click(&p.tape.heard);
    assert_eq!(gaps(&p.tape.heard), 0);
    let first = p.first_sound();
    println!("first sound of a slow host after {:.0} ms", first * 1000.);
    assert!((0.4..2.).contains(&first), "{first}");
}

#[test]
fn a_break_in_the_middle_falls_and_rises_softly_and_loses_nothing() {
    // Quick at first, then nothing for most of a second, then in one burst.
    let sound = tone(2.);
    let mut pieces = cut(&sound[..28_801], 4801, 10);
    pieces.push((900, sound[28_801..60_000].to_vec()));
    pieces.push((0, sound[60_000..].to_vec()));
    let p = play(pieces, true, 2., 100);
    p.result.as_ref().unwrap();
    let heard = &p.tape.heard;
    no_click(heard);
    assert_eq!((gaps(heard), p.tape.starved), (1, 0));
    let sounding = heard.iter().filter(|s| **s != 0.).count();
    assert!((sounding as f64 / 48_000. - 2.).abs() < 0.03, "{sounding}");
}

#[test]
fn a_host_that_hangs_up_half_way_says_how_much_was_heard() {
    let sound = tone(1.);
    let p = play(cut(&sound[..24_001], 2400, 10), false, 2., 100);
    let broken = p.result.unwrap_err();
    assert!((broken.heard - 0.5).abs() < 0.02, "{broken:?}");
    // What did come is heard to its end, which is a soft one.
    no_click(&p.tape.heard);
    let long = p.tape.heard.len() as f64 / 48_000.;
    assert!((long - 0.5).abs() < 0.06, "{long}");
}

#[test]
fn a_reply_that_comes_as_a_whole_is_heard_too_and_so_is_a_wav() {
    let sound = tone(0.6);
    let p = play(vec![(50, sound.clone())], true, 0.6, 100);
    p.result.as_ref().unwrap();
    assert!((p.tape.heard.len() as f64 / 48_000. - 0.6).abs() < 0.06);
    let samples: Vec<i16> = sound
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b))
        .collect();
    let wav = crate::mic::encode_wav(&samples, HZ);
    let p = play(cut(&wav, 5001, 5), true, 0.6, 100);
    p.result.as_ref().unwrap();
    assert!((p.tape.heard.len() as f64 / 48_000. - 0.6).abs() < 0.06);
}

#[test]
fn a_voice_without_a_speed_is_made_quicker_here() {
    let sound = tone(1.5);
    let p = play(cut(&sound, 4800, 20), true, 1.5, 120);
    p.result.as_ref().unwrap();
    no_click(&p.tape.heard);
    let long = p.tape.heard.len() as f64 / 48_000.;
    assert!((long - 1.25).abs() < 0.08, "{long}");
}

#[test]
fn a_stop_ends_it_at_once_and_the_request_with_it() {
    let sound = tone(6.);
    let (port, sent) = host(cut(&sound, 4800, 60), true);
    let line = Arc::new(Line::default());
    let cancel = Arc::new(AtomicBool::new(false));
    let (into, stop) = (line.clone(), cancel.clone());
    let request = crate::http::SpeechRequest::fixture(port, serde_json::json!({}));
    let taking = std::thread::spawn(move || super::super::receive(request, &into, &stop));
    let stop = cancel.clone();
    let stopped = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(700));
        stop.store(true, Ordering::Release);
        Instant::now()
    });
    let spectrum = LiveSpectrum::new();
    let mut tape = Tape::new(48_000);
    Play {
        spectrum: Some(&spectrum),
        cancel: &cancel,
        percent: 100,
        gain: 1.,
        about: 6.,
        soft: true,
    }
    .run(&line, &mut tape)
    .unwrap();
    let late = stopped.join().unwrap().elapsed();
    println!("a stop took {:.0} ms", late.as_secs_f64() * 1000.);
    assert!(late < Duration::from_millis(40), "{late:?}");
    assert!(tape.heard.len() < 48_000 && !tape.heard.is_empty());
    // The lights were fed by the same samples.
    let (bands, loud) = spectrum.snapshot().expect("the lights moved");
    assert!(loud > 0.2 && bands.iter().any(|b| *b > 0.1), "{loud}");
    // The host is hung up on with the next piece, not after the last one.
    assert!(taking.join().unwrap().is_err());
    assert!(sent.lock().unwrap().len() < 20);
}

#[test]
fn nothing_is_waited_for_without_end() {
    let line = Line::default();
    let cancel = AtomicBool::new(false);
    let play = Play {
        spectrum: None,
        cancel: &cancel,
        percent: 100,
        gain: 1.,
        about: 1.,
        soft: true,
    };
    let long_ago = Instant::now().checked_sub(FIRST + NEXT).unwrap();
    assert!(matches!(play.wait(&line, long_ago, 0), Wait::Over(Err(_))));
    line.add(HZ, &[0.1; 10]);
    assert!(matches!(play.wait(&line, long_ago, 0), Wait::More));
    line.lock().last_at = Some(long_ago);
    assert!(matches!(play.wait(&line, long_ago, 0), Wait::Over(Err(_))));
    // A sound that is there as a whole needs no wait, however short it is.
    assert!(matches!(
        play.wait(&Line::whole(HZ, vec![0.1; 3]), Instant::now(), 0),
        Wait::Go
    ));
}

#[test]
fn a_sound_made_for_sable_is_played_as_it_was_made() {
    let made: Vec<f32> = (0..2000).map(|i| (i % 7) as f32 / 10.).collect();
    let mut tape = Tape::new(HZ);
    Play {
        spectrum: None,
        cancel: &AtomicBool::new(false),
        percent: 100,
        gain: 1.,
        about: 0.,
        soft: false,
    }
    .run(&Line::whole(HZ, made.clone()), &mut tape)
    .unwrap();
    assert_eq!(tape.heard, made);
}

#[test]
fn it_begins_when_what_is_there_lasts() {
    let known = Enough {
        here: 0.2,
        since: 0.6,
        took: 0.2,
        left: 10.,
        broke: 0,
    };
    assert!(known.yes());
    assert!(!Enough { here: 0.1, ..known }.yes());
    // The first piece alone says nothing about the next.
    assert!(!Enough { took: 0., ..known }.yes());
    assert!(Enough {
        took: 0.,
        here: 0.4,
        ..known
    }
    .yes());
    // As quick as it is heard is too slow for ten more seconds.
    let slow = Enough {
        since: 0.2,
        ..known
    };
    assert!(!slow.yes() && !Enough { here: 1.7, ..slow }.yes());
    assert!(Enough { here: 1.8, ..slow }.yes());
    assert!(Enough {
        here: 0.2,
        left: 0.5,
        ..slow
    }
    .yes());
    // It broke off once: twice as much, and never more than six seconds.
    assert!(!Enough { broke: 1, ..known }.yes());
    let stuck = Enough {
        since: 0.,
        took: 9.,
        here: 6.,
        ..known
    };
    assert!(stuck.yes() && !Enough { here: 5.9, ..stuck }.yes());
}

#[test]
fn bytes_make_the_same_sound_however_they_are_cut() {
    let mut bytes = tone(0.05);
    bytes.truncate(bytes.len() / 4 * 4);
    for channels in [1, 2] {
        let mime = format!("audio/pcm;rate=22050;channels={channels}");
        let decode = |size: usize| {
            let (mut d, mut out) = (Decoder::new(), Vec::new());
            for piece in bytes.chunks(size) {
                d.push(&mime, piece, &mut out).unwrap();
            }
            assert!(!d.cut());
            assert_eq!(d.finish(&mime, &mut out).unwrap(), 22050);
            out
        };
        let whole = decode(bytes.len());
        assert_eq!(whole.len(), bytes.len() / 2 / channels);
        for size in [1, 2, 3, 5, 7, 1000] {
            assert_eq!(decode(size), whole);
        }
    }
    let mut out = Vec::new();
    assert!(Decoder::new()
        .push("application/json", b"{\"error\":1}", &mut out)
        .is_err());
    assert!(Decoder::new().finish("audio/pcm", &mut out).is_err());
}
