//! Processor load, memory in use and the battery, for the System and Battery
//! widgets. Every reading is one cheap call. Nothing here runs on its own:
//! whoever shows a reading asks for it, and only while it is on screen.
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

/// Shares run from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    pub cpu: f32,
    pub memory: f32,
    pub memory_used: u64,
    pub memory_total: u64,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Power {
    /// Charge from 0 to 100.
    pub charge: u8,
    pub charging: bool,
    pub plugged: bool,
    /// Seconds left on the battery, where Windows has an estimate.
    pub left: Option<u32>,
}

/// Processor load is the work done between two readings, so the reader keeps
/// the last one. The first reading has nothing to compare and reads zero.
#[derive(Default)]
pub struct Vitals {
    last: Option<(u64, u64)>,
}
impl Vitals {
    pub fn read(&mut self) -> Reading {
        let mut out = Reading::default();
        if let Some(now) = times() {
            if let Some(last) = self.last {
                out.cpu = load(last, now)
            }
            self.last = Some(now)
        }
        let mut m = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() && m.ullTotalPhys > 0 {
            out.memory_total = m.ullTotalPhys;
            out.memory_used = m.ullTotalPhys.saturating_sub(m.ullAvailPhys);
            out.memory = (out.memory_used as f64 / m.ullTotalPhys as f64) as f32
        }
        out
    }
}
/// Idle time and all time since Windows started, over every processor.
fn times() -> Option<(u64, u64)> {
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    let (mut idle, mut kernel, mut user) = Default::default();
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    // Kernel time already counts the idle time.
    Some((ticks(idle), ticks(kernel) + ticks(user)))
}
fn load(last: (u64, u64), now: (u64, u64)) -> f32 {
    let (idle, all) = (now.0.saturating_sub(last.0), now.1.saturating_sub(last.1));
    if all == 0 {
        return 0.;
    }
    (1. - idle as f64 / all as f64).clamp(0., 1.) as f32
}

/// The battery, or none on a PC without one.
pub fn power() -> Option<Power> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    battery(&s)
}
fn battery(s: &SYSTEM_POWER_STATUS) -> Option<Power> {
    const NONE: u8 = 128;
    const UNKNOWN: u8 = 255;
    if s.BatteryFlag & NONE != 0 || s.BatteryLifePercent == UNKNOWN {
        return None;
    }
    Some(Power {
        charge: s.BatteryLifePercent.min(100),
        charging: s.BatteryFlag & 8 != 0,
        plugged: s.ACLineStatus == 1,
        left: (s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_is_the_busy_share_between_two_readings() {
        assert_eq!(load((0, 0), (25, 100)), 0.75);
        assert_eq!(load((10, 40), (10, 40)), 0.);
        // A clock that ran backwards after sleep reads nothing.
        assert_eq!(load((90, 400), (10, 40)), 0.);
    }

    #[test]
    fn a_pc_without_a_battery_has_none() {
        let mut s = SYSTEM_POWER_STATUS {
            ACLineStatus: 1,
            BatteryFlag: 128,
            BatteryLifePercent: 255,
            BatteryLifeTime: u32::MAX,
            ..Default::default()
        };
        assert_eq!(battery(&s), None);
        s.BatteryFlag = 8;
        s.BatteryLifePercent = 64;
        let p = battery(&s).unwrap();
        assert!(p.charging && p.plugged && p.left.is_none());
        assert_eq!(p.charge, 64);
    }

    #[test]
    fn readings_stay_in_range() {
        let mut v = Vitals::default();
        assert_eq!(v.read().cpu, 0.);
        let r = v.read();
        assert!((0. ..=1.).contains(&r.cpu) && (0. ..=1.).contains(&r.memory));
        assert!(r.memory_used <= r.memory_total);
    }
}
