//! Night light. Windows keeps it in two records of its cloud store and has
//! no call for it. The format is described by the makers of
//! win-nightlight-cli, who tested it on builds 26100 and 26300.
//!
//! A record that does not look as described is never written over: the door
//! says so, and the page is opened.
use super::registry as reg;
use super::*;
use windows::Win32::System::Registry::REG_BINARY;

pub fn door(what: &str) -> Option<Box<dyn Door>> {
    Some(match what {
        "state" => Box::new(Switch),
        "warmth" => Box::new(Warmth),
        "schedule" => Box::new(Schedule),
        _ => return None,
    })
}
const STATE: &str = r"C\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate\Data";
const SETTINGS: &str = r"C\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.settings\windows.data.bluelightreduction.settings\Data";

/// The head of every part: Bond's compact binary, first version.
const HEAD: [u8; 4] = [0x43, 0x42, 1, 0];
/// What stands before the time of the last write, and between it and the
/// list of bytes that holds the record itself.
const FRONT: [u8; 6] = [0x0a, 2, 1, 0, 0x2a, 6];
const LIST: [u8; 3] = [0x2a, 0x2b, 0x0e];

/// The fields of a record, each with its number, its type and its bytes as
/// they stand. What this file does not know goes back as it came.
#[derive(Clone, Debug, Default, PartialEq)]
struct Record {
    /// When it was written last, in seconds.
    time: u64,
    fields: Vec<(u16, u8, Vec<u8>)>,
}
const BOOL: u8 = 2;
const UINT64: u8 = 6;
const STRUCT: u8 = 10;
const INT8: u8 = 14;
const INT16: u8 = 15;
const INT32: u8 = 16;

fn varint(b: &[u8], at: &mut usize) -> Option<u64> {
    let (mut n, mut shift) = (0u64, 0);
    loop {
        let c = *b.get(*at)?;
        *at += 1;
        n |= u64::from(c & 0x7f).checked_shl(shift)?;
        if c & 0x80 == 0 {
            return Some(n);
        }
        shift += 7;
    }
}
fn put_varint(mut n: u64, out: &mut Vec<u8>) {
    while n > 0x7f {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8)
}
/// The number and the type of the next field. Type zero is the end.
fn head(b: &[u8], at: &mut usize) -> Option<(u16, u8)> {
    let first = *b.get(*at)?;
    *at += 1;
    let id = match first >> 5 {
        6 => {
            *at += 1;
            u16::from(*b.get(*at - 1)?)
        }
        7 => {
            *at += 2;
            u16::from_le_bytes(b.get(*at - 2..*at)?.try_into().ok()?)
        }
        n => u16::from(n),
    };
    Some((id, first & 0x1f))
}
fn put_head(id: u16, kind: u8, out: &mut Vec<u8>) {
    match id {
        0..=5 => out.push((id as u8) << 5 | kind),
        6..=0xff => out.extend([0xc0 | kind, id as u8]),
        _ => {
            out.push(0xe0 | kind);
            out.extend(id.to_le_bytes())
        }
    }
}
/// Step over one value. A type that these records never had ends the
/// reading: guessing its length would ruin the rest.
fn skip(b: &[u8], at: &mut usize, kind: u8) -> Option<()> {
    match kind {
        BOOL | 3 | INT8 => *at += 1,
        4..=UINT64 | INT16..=17 => {
            varint(b, at)?;
        }
        STRUCT => loop {
            let (_, kind) = head(b, at)?;
            if kind == 0 {
                break;
            }
            skip(b, at, kind)?
        },
        _ => return None,
    }
    (*at <= b.len()).then_some(())
}
impl Record {
    fn parse(b: &[u8]) -> Option<Self> {
        let rest = b.strip_prefix(&HEAD)?;
        let (time, rest) = match rest.strip_prefix(&FRONT) {
            Some(rest) => {
                let mut at = 0;
                (varint(rest, &mut at)?, rest.get(at..)?)
            }
            // Night light was never on here: no time either.
            None => (0, rest.strip_prefix(&FRONT[..5])?),
        };
        // Never used yet: the frame is there and holds nothing.
        let Some(list) = rest.strip_prefix(&LIST) else {
            return (rest == [0x2a, 0, 0, 0]).then_some(Self {
                time,
                fields: vec![],
            });
        };
        let mut at = 0;
        let size = usize::try_from(varint(list, &mut at)?).ok()?;
        let inner = list.get(at..at.checked_add(size)?)?;
        if list[at + size..] != [0, 0, 0] {
            return None;
        }
        let inner = inner.strip_prefix(&HEAD)?;
        let (mut at, mut fields) = (0, vec![]);
        loop {
            let (id, kind) = head(inner, &mut at)?;
            if kind == 0 {
                return (at == inner.len()).then_some(Self { time, fields });
            }
            let from = at;
            skip(inner, &mut at, kind)?;
            fields.push((id, kind, inner[from..at].to_vec()))
        }
    }
    fn bytes(&self) -> Vec<u8> {
        let mut inner = HEAD.to_vec();
        for (id, kind, value) in &self.fields {
            put_head(*id, *kind, &mut inner);
            inner.extend(value)
        }
        inner.push(0);
        let mut out = [&HEAD[..], &FRONT].concat();
        put_varint(self.time, &mut out);
        out.extend(LIST);
        put_varint(inner.len() as u64, &mut out);
        out.extend(inner);
        out.extend([0, 0, 0]);
        out
    }
    fn get(&self, id: u16) -> Option<&[u8]> {
        self.fields
            .iter()
            .find(|f| f.0 == id)
            .map(|f| f.2.as_slice())
    }
    fn number(&self, id: u16) -> Option<u64> {
        varint(self.get(id)?, &mut 0)
    }
    fn set(&mut self, id: u16, kind: u8, value: Option<Vec<u8>>) {
        self.fields.retain(|f| f.0 != id);
        if let Some(value) = value {
            let at = self.fields.partition_point(|f| f.0 < id);
            self.fields.insert(at, (id, kind, value))
        }
    }
    fn read(path: &str) -> Res<Self> {
        match reg::raw(path)? {
            None => Ok(Self::default()),
            Some((_, bytes)) => Self::parse(&bytes).ok_or(Fault::Page),
        }
    }
    /// Windows takes only what is newer than what it has. Its own writes are
    /// two seconds on from the one before, and so are these.
    fn write(&mut self, path: &str) -> Res<()> {
        self.time = seconds().max(self.time + 2);
        reg::set_raw(path, Some((REG_BINARY.0, &self.bytes())))
    }
}
fn seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |t| t.as_secs())
}
/// A number in this format: small ones short, also below zero.
fn zigzag(n: i64) -> Vec<u8> {
    let mut out = vec![];
    put_varint((n << 1 ^ n >> 63) as u64, &mut out);
    out
}
fn unzigzag(n: u64) -> i64 {
    (n >> 1) as i64 ^ -((n & 1) as i64)
}

fn is_on() -> Res<bool> {
    Ok(Record::read(STATE)?.get(0).is_some())
}
fn turn(on: bool) -> Res<()> {
    let mut record = Record::read(STATE)?;
    record.set(0, INT32, on.then(|| vec![0]));
    // By hand, and just now.
    record.set(10, INT32, Some(zigzag(1)));
    const SINCE_1601: u64 = 11_644_473_600;
    let mut when = vec![];
    put_varint((seconds() + SINCE_1601) * 10_000_000, &mut when);
    record.set(20, UINT64, Some(when));
    record.write(STATE)
}

struct Switch;
impl Door for Switch {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        Ok(doors::bit(is_on()?))
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        turn(state == "1")
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        doors::flag(want)
    }
    fn means(&self, state: &str) -> Option<Value> {
        doors::on(state)
    }
}

/// How warm. The page shows a hundred steps between these two.
struct Warmth;
const COOL: i32 = 6500;
const WARM: i32 = 1200;
fn kelvin(percent: i32) -> i32 {
    COOL - (COOL - WARM) * percent / 100
}
impl Door for Warmth {
    /// The colour and whether it is on: warmth nobody sees is not what was
    /// asked for, so this turns it on as well and takes both back.
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let warmth = Record::read(SETTINGS)?.number(40).map(unzigzag);
        let warmth = warmth.map_or(reg::ABSENT.into(), |k| k.to_string());
        Ok(format!("{warmth} {}", doors::bit(is_on()?)))
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let (warmth, on) = state.split_once(' ').ok_or(Fault::Page)?;
        let mut record = Record::read(SETTINGS)?;
        record.set(40, INT16, warmth.parse().ok().map(zigzag));
        // Windows looks at a new colour while it shows a preview of it, as
        // its own slider does for a moment.
        record.set(70, BOOL, Some(vec![1]));
        record.write(SETTINGS)?;
        std::thread::sleep(Duration::from_millis(50));
        record.set(70, BOOL, None);
        record.write(SETTINGS)?;
        if is_on()? != (on == "1") {
            turn(on == "1")?
        }
        Ok(())
    }
    fn aim(&self, want: &Value, _: &str) -> Res<String> {
        match want {
            Value::To(n) => Ok(format!("{} 1", kelvin(*n))),
            _ => Err(Fault::Page),
        }
    }
    fn means(&self, state: &str) -> Option<Value> {
        let k: i32 = state.split(' ').next()?.parse().ok()?;
        let percent = f64::from(COOL - k) * 100. / f64::from(COOL - WARM);
        Some(Value::To(percent.round() as i32))
    }
    fn start(&self) -> Option<i32> {
        // Where the slider of a new Windows stands.
        Some(48)
    }
}

/// Sunset to sunrise, or off. The hours a person set stay in the record.
struct Schedule;
impl Door for Schedule {
    fn read(&self, _: Option<&Value>) -> Res<String> {
        let record = Record::read(SETTINGS)?;
        let part = |id| match record.get(id) {
            Some([n]) => n.to_string(),
            _ => reg::ABSENT.into(),
        };
        Ok(format!("{} {}", part(0), part(10)))
    }
    fn write(&self, state: &str) -> Res<()> {
        may()?;
        let mut record = Record::read(SETTINGS)?;
        for (id, part) in [0, 10].into_iter().zip(state.split(' ')) {
            record.set(id, BOOL, part.parse().ok().map(|n: u8| vec![n]))
        }
        record.write(SETTINGS)
    }
    fn aim(&self, want: &Value, now: &str) -> Res<String> {
        if self.means(now).as_ref() == Some(want) {
            return Ok(now.into());
        }
        match want {
            Value::Pick(0) => Ok(format!("- {}", now.split(' ').nth(1).unwrap_or("-"))),
            Value::Pick(_) => {
                // Without a place there is no sunset, and Windows would keep
                // it at midnight.
                const PLACE: &str = r"L\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location\Value";
                if reg::text(PLACE).as_deref() != Some("Allow") {
                    return Err(Fault::NotHere(
                        "location access, which sunset scheduling needs",
                    ));
                }
                Ok("1 -".into())
            }
            _ => Err(Fault::Page),
        }
    }
    fn means(&self, state: &str) -> Option<Value> {
        match state.split_once(' ')? {
            ("1", "-" | "1") => Some(Value::Pick(1)),
            // Its own hours: neither of the two.
            ("1", _) => None,
            _ => Some(Value::Pick(0)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The example of the description, byte for byte: own hours from 1:15 to
    /// midnight, 2790 K, the sun at 19:23 and 7:12.
    const EXAMPLE: [u8; 60] = [
        0x43, 0x42, 1, 0, 0x0a, 2, 1, 0, 0x2a, 6, 0xec, 0xa0, 0xf4, 0xbe, 6, 0x2a, 0x2b, 0x0e, 38,
        0x43, 0x42, 1, 0, 2, 1, 0xc2, 0x0a, 0, 0xca, 0x14, 0x0e, 1, 0x2e, 15, 0, 0xca, 0x1e, 0,
        0xcf, 0x28, 0xcc, 0x2b, 0xca, 0x32, 0x0e, 19, 0x2e, 23, 0, 0xca, 0x3c, 0x0e, 7, 0x2e, 12,
        0, 0, 0, 0, 0,
    ];
    #[test]
    fn a_record_is_read_and_written_byte_for_byte() {
        let record = Record::parse(&EXAMPLE).unwrap();
        assert_eq!(record.time, 1_742_540_908);
        assert_eq!(record.number(40).map(unzigzag), Some(2790));
        assert_eq!(record.fields.len(), 7);
        assert_eq!(record.bytes(), EXAMPLE);
        // Only the colour is another one: the hours stay.
        let mut warmer = record.clone();
        warmer.set(40, INT16, Some(zigzag(1200)));
        let again = Record::parse(&warmer.bytes()).unwrap();
        assert_eq!(again.number(40).map(unzigzag), Some(1200));
        for id in [0, 10, 20, 30, 50, 60] {
            assert_eq!(again.get(id), record.get(id), "field {id}");
        }
    }
    #[test]
    fn a_record_that_is_cut_or_unknown_is_not_understood() {
        for end in 0..EXAMPLE.len() {
            assert_eq!(Record::parse(&EXAMPLE[..end]), None, "{end}");
        }
        let mut odd = EXAMPLE;
        // A text, which these never hold.
        odd[23] = 9;
        assert_eq!(Record::parse(&odd), None);
    }
    /// As Windows makes it before night light was ever on: the frame, without
    /// a time and with nothing in it.
    #[test]
    fn a_record_that_was_never_used_is_off_and_takes_the_first_use() {
        let new = [0x43, 0x42, 1, 0, 0x0a, 2, 1, 0, 0x2a, 0x2a, 0, 0, 0];
        let mut record = Record::parse(&new).unwrap();
        assert_eq!(record, Record::default());
        record.set(0, INT32, Some(vec![0]));
        record.time = 7;
        assert_eq!(Record::parse(&record.bytes()), Some(record));
    }
    #[test]
    fn it_is_on_while_its_first_field_is_there() {
        let mut record = Record::default();
        record.set(20, UINT64, Some(vec![5]));
        record.set(0, INT32, Some(vec![0]));
        // In the order Windows writes them.
        assert_eq!(
            record.fields.iter().map(|f| f.0).collect::<Vec<_>>(),
            [0, 20]
        );
        let bytes = record.bytes();
        let list = bytes.windows(6).any(|w| w == [0x43, 0x42, 1, 0, 0x10, 0]);
        assert!(list, "{bytes:02x?}");
        assert!(Record::parse(&bytes).unwrap().get(0).is_some());
    }
    #[test]
    fn forty_percent_is_a_colour_and_turns_it_on() {
        assert_eq!(Warmth.aim(&Value::To(40), "- 0").unwrap(), "4380 1");
        assert_eq!(Warmth.means("4380 1"), Some(Value::To(40)));
        assert_eq!((kelvin(0), kelvin(100)), (COOL, WARM));
        for n in 0..=100 {
            let state = Warmth.aim(&Value::To(n), "- 0").unwrap();
            assert_eq!(Warmth.means(&state), Some(Value::To(n)));
        }
    }
    #[test]
    fn a_schedule_of_own_hours_keeps_them() {
        assert_eq!(Schedule.means("1 0"), None);
        assert_eq!(Schedule.aim(&Value::Pick(0), "1 0").unwrap(), "- 0");
        assert_eq!(Schedule.means("- 0"), Some(Value::Pick(0)));
        assert_eq!(Schedule.means("1 -"), Some(Value::Pick(1)));
        for n in [0, 1, -1, 2790, -40_000] {
            assert_eq!(unzigzag(varint(&zigzag(n), &mut 0).unwrap()), n);
        }
    }
}
