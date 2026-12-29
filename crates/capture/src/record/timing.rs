//! WGC, WASAPI and Media Foundation all use 100 ns ticks. Round absolute
//! positions, never a series of frame durations (neither 30 nor 60 divides
//! ten million).

pub(super) const SECOND: i64 = 10_000_000;

pub(super) fn ticks(frame: i64, rate: u32) -> i64 {
    frame * SECOND / rate as i64
}

pub(super) fn frames(t: i64, rate: u32) -> i64 {
    (t * rate as i64 + SECOND / 2).div_euclid(SECOND)
}

pub(super) struct Cadence {
    fps: u32,
    first: Option<i64>,
    last_slot: i64,
    last_capture: i64,
}

impl Cadence {
    pub(super) fn new(fps: u32) -> Self {
        Self {
            fps,
            first: None,
            last_slot: -1,
            last_capture: -1,
        }
    }

    /// Keep the first capture in each output slot. Lock the sampling phase
    /// to the first capture, allowing 4 ms of early arrival. This
    /// keeps 60 -> 30 on every second refresh even when the source jitters
    /// around a half-frame boundary. A missed slot never shifts later slots.
    pub(super) fn select(&mut self, t: i64) -> Option<i64> {
        let first = *self.first.get_or_insert(t);
        let slot = frames(first, self.fps)
            + ((t - first + SECOND / 250) * self.fps as i64).div_euclid(SECOND);
        if slot <= self.last_slot {
            return None;
        }
        self.last_slot = slot;
        self.last_capture = t;
        Some(ticks(slot, self.fps))
    }

    /// WGC can stop sending frames the instant a menu opens or typing
    /// stops. Keep the last change within a slot until a newer frame
    /// replaces it, or show it in the next slot after one quiet interval.
    pub(super) fn pick(&mut self, t: i64, quiet_at: Option<i64>) -> Pick {
        if t <= self.last_capture {
            return Pick::Stale;
        }
        if let Some(pts) = self.select(t) {
            return Pick::Show(pts);
        }
        if quiet_at.is_some_and(|now| now - t >= ticks(1, self.fps)) {
            self.last_slot += 1;
            self.last_capture = t;
            return Pick::Show(ticks(self.last_slot, self.fps));
        }
        Pick::Wait
    }
}

#[derive(Debug, PartialEq)]
pub(super) enum Pick {
    Show(i64),
    Wait,
    Stale,
}

/// The device position says whether two packets are consecutive. Their
/// wall-clock timestamps may wobble even when no samples were skipped.
#[derive(Default)]
pub(super) struct PacketClock {
    next: Option<u64>,
    offset: i64,
    pub idle: bool,
}

impl PacketClock {
    /// Filter only small deviations on an uninterrupted run. A missing
    /// timestamp after silence has to be estimated from when the packet was
    /// received, since the writer deliberately trails by up to 100 ms.
    pub fn observe(
        &mut self,
        rate: u32,
        written: i64,
        position: Option<u64>,
        count: u32,
        stamp: Option<i64>,
        now: i64,
    ) -> Option<i64> {
        let idle = std::mem::take(&mut self.idle);
        let contiguous = !idle && position.is_some() && position == self.next;
        self.next = position.and_then(|start| start.checked_add(u64::from(count)));
        let expected = ticks(written, rate);
        if let Some(t) = stamp {
            let delta = t - expected;
            if contiguous && written != 0 && delta.abs() <= SECOND / 125 {
                // A single late timestamp must not insert silence followed
                // immediately by an equal cut. Sustained drift still resyncs.
                self.offset += (delta - self.offset) / 8;
                if self.offset.abs() <= SECOND / 500 {
                    return None;
                }
            }
            self.offset = 0;
            Some(t)
        } else {
            self.offset = 0;
            idle.then(|| expected.max(now - ticks(i64::from(count), rate)))
        }
    }
}

/// Treat small differences between the device clock and QPC as jitter.
/// For a real gap, pad up to the packet's start. After a discontinuity or
/// overlap, discard only the prefix that has already been written.
pub(super) fn packet_start(written: i64, rate: u32, stamp: Option<i64>) -> i64 {
    if let Some(t) = stamp {
        let start = frames(t, rate);
        if written == 0 || (start - written).abs() > rate as i64 / 500 {
            return start;
        }
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uneven_refresh_and_arrival_jitter_keep_the_requested_rate() {
        for (source, target) in [
            (60, 30),
            (75, 30),
            (90, 30),
            (120, 60),
            (144, 60),
            (165, 30),
        ] {
            let mut clock = Cadence::new(target);
            let mut selected = 0;
            for i in 0..source as i64 * 10 {
                let jitter = [0, -7_000, 3_000, 6_000, -2_000][i as usize % 5];
                let t = 20_000 + ticks(i, source) + jitter;
                if let Some(pts) = clock.select(t) {
                    assert_eq!(pts, ticks(selected, target));
                    if source == 2 * target {
                        assert_eq!(i, selected * 2);
                    }
                    selected += 1;
                }
            }
            assert_eq!(selected, target as i64 * 10);
        }
    }

    #[test]
    fn a_final_change_between_slots_is_shown_once_when_the_screen_goes_still() {
        let mut clock = Cadence::new(30);
        assert_eq!(clock.pick(0, None), Pick::Show(0));
        let last = ticks(1, 60);
        assert_eq!(clock.pick(last, None), Pick::Wait);
        assert_eq!(clock.pick(last, Some(last + 100_000)), Pick::Wait);
        assert_eq!(clock.pick(last, Some(SECOND)), Pick::Show(ticks(1, 30)));
        assert_eq!(clock.pick(last, Some(SECOND * 2)), Pick::Stale);
        assert_eq!(clock.pick(1, Some(SECOND * 2)), Pick::Stale);
        assert_eq!(clock.pick(SECOND * 2, None), Pick::Show(SECOND * 2));
    }

    #[test]
    fn delayed_start_missed_slots_and_old_captures_do_not_move_the_clock() {
        let mut clock = Cadence::new(30);
        assert_eq!(clock.select(2 * SECOND), Some(2 * SECOND));
        assert_eq!(clock.select(2 * SECOND), None);
        assert_eq!(clock.select(SECOND), None);
        assert_eq!(clock.select(3 * SECOND + 10_000), Some(3 * SECOND));
        assert_eq!(clock.select(3 * SECOND + 329_000), Some(ticks(91, 30)));
        assert_eq!(clock.select(3600 * SECOND), Some(3600 * SECOND));
    }

    #[test]
    fn consecutive_device_frames_ignore_short_clock_spikes_but_not_real_gaps() {
        for rate in [44_100, 48_000] {
            let count = rate / 100;
            let mut clock = PacketClock::default();
            for i in 0..100 {
                let written = i * i64::from(count);
                let t = ticks(written, rate);
                let jitter = [0, 30_000, 0, -40_000][i as usize % 4];
                let stamp = clock.observe(
                    rate,
                    written,
                    Some(written as u64),
                    count,
                    Some(t + jitter),
                    t + SECOND / 100,
                );
                assert_eq!(packet_start(written, rate, stamp), written);
            }
            let t = SECOND + 30_000;
            for position in [None, Some(u64::from(rate) + 200)] {
                let stamp = clock.observe(
                    rate,
                    rate.into(),
                    position,
                    count,
                    Some(t),
                    t + SECOND / 100,
                );
                assert_eq!(packet_start(rate.into(), rate, stamp), frames(t, rate));
            }
        }
    }

    #[test]
    fn the_first_unstamped_packet_after_idle_ends_where_the_next_one_starts() {
        for rate in [44_100, 48_000] {
            let count = rate / 100;
            let written = frames(SECOND - SECOND / 10, rate);
            let mut clock = PacketClock {
                idle: true,
                ..Default::default()
            };
            let stamp = clock.observe(rate, written, None, count, None, SECOND);
            let end = packet_start(written, rate, stamp) + i64::from(count);
            assert_eq!(end, i64::from(rate));
            assert_eq!(clock.observe(rate, end, None, count, None, SECOND), None);
            assert_eq!(packet_start(end, rate, Some(SECOND)), end);
        }
    }

    #[test]
    fn packet_positions_cover_silence_overlap_and_unreliable_timestamps() {
        for rate in [44_100, 48_000] {
            let s = rate as i64;
            assert_eq!(packet_start(0, rate, Some(-SECOND / 100)), -s / 100);
            assert_eq!(packet_start(0, rate, Some(SECOND / 2)), s / 2);
            assert_eq!(packet_start(s, rate, Some(SECOND + 10_000)), s);
            assert_eq!(packet_start(s, rate, None), s);
            assert_eq!(packet_start(s, rate, Some(SECOND / 2)), s / 2);
            assert_eq!(packet_start(s, rate, Some(2 * SECOND)), 2 * s);

            let mut t = 0;
            for i in 0..10_000 {
                let start = ticks(i * 577, rate);
                let duration = ticks((i + 1) * 577, rate) - start;
                assert_eq!(start, t);
                t += duration;
            }
            assert_eq!(frames(t, rate), 5_770_000);
        }
    }
}
