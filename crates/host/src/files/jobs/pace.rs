//! How far a job is, how fast it goes and how long it still takes.
use super::Far;

/// To make a file, name it and flush it costs about as much as to write this
/// many bytes. So ten thousand small files do not stand at one percent, and a
/// large one among them is not all there is.
const ITEM: f64 = 64. * 1024.;
/// Nobody guesses before this many seconds have gone by.
const FIRST: f64 = 2.;
/// A speed is that of about this many seconds.
const SPAN: f64 = 3.;
/// Two looks that are closer say more about the clock than about the disk.
const STEP: f64 = 0.2;
/// After so long without a word it has become slower, whatever it was.
const STILL: f64 = 1.;

#[derive(Default)]
pub struct Pace {
    /// When the first word came.
    since: Option<f64>,
    /// When it was last looked at, and how much was done by then: work, and
    /// bytes alone.
    last: (f64, f64, f64),
    /// Each a second.
    work: f64,
    bytes: f64,
    all: f64,
    share: f32,
}
impl Pace {
    pub fn take(&mut self, far: &Far, now: f64) {
        let done = far.bytes as f64 + f64::from(far.items) * ITEM;
        self.all = far.all_bytes as f64 + f64::from(far.all_items) * ITEM;
        if self.all > 0. {
            // A file that is begun again takes its bytes back. That is no
            // news to anybody who looks at a line.
            self.share = self.share.max((done / self.all).clamp(0., 1.) as f32)
        }
        let Some(since) = self.since else {
            self.since = Some(now);
            self.last = (now, done, far.bytes as f64);
            return;
        };
        let (at, work, bytes) = self.last;
        let dt = now - at;
        if dt < STEP {
            return;
        }
        // The first seconds count alike, and later the last ones most.
        let k = (dt / (now - since).min(SPAN)).min(1.);
        let blend = |old: f64, new: f64| old + ((new / dt).max(0.) - old) * k;
        self.work = blend(self.work, done - work);
        self.bytes = blend(self.bytes, far.bytes as f64 - bytes);
        self.last = (now, done, far.bytes as f64)
    }
    /// Nothing while nobody knows how much there is.
    pub fn share(&self) -> Option<f32> {
        (self.all > 0.).then_some(self.share)
    }
    /// What is left of a speed when nothing was heard for a while.
    fn fades(&self, now: f64) -> f64 {
        let still = (now - self.last.0 - STILL).max(0.);
        (-still / SPAN).exp()
    }
    fn is_known(&self, now: f64) -> bool {
        self.since.is_some_and(|s| now - s >= FIRST)
    }
    pub fn speed(&self, now: f64) -> Option<f64> {
        let speed = self.bytes * self.fades(now);
        (self.is_known(now) && speed >= 1.).then_some(speed)
    }
    pub fn left(&self, now: f64) -> Option<f64> {
        let speed = self.work * self.fades(now);
        let left = self.all - self.last.1;
        // Whatever takes longer than two days is stuck and not slow.
        let time = (speed > 0.).then(|| left.max(0.) / speed);
        time.filter(|t| self.is_known(now) && *t < 172_800.)
    }
}

#[test]
fn a_speed_is_that_of_the_last_seconds() {
    const MB: u64 = 1 << 20;
    let mut p = Pace::default();
    let far = |mb: u64| Far {
        items: 0,
        all_items: 1,
        bytes: mb * MB,
        all_bytes: 1000 * MB,
        checking: false,
    };
    p.take(&far(0), 10.);
    p.take(&far(10), 10.1);
    assert_eq!((p.speed(10.1), p.left(10.1)), (None, None), "too soon");
    // A hundred megabytes a second for five seconds.
    for i in 1..=50 {
        p.take(&far(i * 10), 10. + i as f64 / 10.)
    }
    let speed = p.speed(15.).unwrap() / MB as f64;
    assert!((speed - 100.).abs() < 2., "{speed}");
    let left = p.left(15.).unwrap();
    assert!((left - 5.).abs() < 0.3, "{left}");
    assert!((p.share().unwrap() - 0.5).abs() < 0.01);
    // Then ten, for as long.
    for i in 1..=100 {
        p.take(&far(500 + i), 15. + i as f64 / 10.)
    }
    let speed = p.speed(25.).unwrap() / MB as f64;
    assert!((9. ..14.).contains(&speed), "{speed}");
    // It stands still: slower with every second, and in the end none.
    let after = p.speed(30.).unwrap() / MB as f64;
    assert!(after < speed / 2., "{after}");
    assert_eq!(p.speed(200.), None);
    assert_eq!(p.left(400.), None);
    // A file that was begun again takes nothing back of the line.
    let before = p.share();
    p.take(&far(20), 26.);
    assert_eq!(p.share(), before);
    assert!(p.speed(26.).unwrap() >= 0.)
}
#[test]
fn many_small_files_are_counted_by_their_number() {
    let mut p = Pace::default();
    assert_eq!(p.share(), None);
    let far = |items: u32| Far {
        items,
        all_items: 1000,
        bytes: u64::from(items) * 100,
        all_bytes: 100_000,
        checking: false,
    };
    p.take(&far(0), 0.);
    p.take(&far(500), 5.);
    assert!((p.share().unwrap() - 0.5).abs() < 0.01);
    assert!((p.left(5.).unwrap() - 5.).abs() < 0.1);
    // Nothing to write at all, as when files go to the bin.
    let mut p = Pace::default();
    let far = |items: u32| Far {
        items,
        all_items: 10,
        ..Default::default()
    };
    p.take(&far(0), 0.);
    p.take(&far(5), 4.);
    assert_eq!(p.speed(4.), None);
    assert!((p.left(4.).unwrap() - 4.).abs() < 0.1)
}
