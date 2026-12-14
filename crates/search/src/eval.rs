use arrayvec::ArrayString;
use std::fmt::Write;

#[derive(Debug)]
pub struct Answer {
    pub text: ArrayString<128>,
    pub rgb: Option<u32>,
}
struct Parser<'a>(&'a str);
impl Parser<'_> {
    fn eat(&mut self, t: &str) -> bool {
        self.0 = self.0.trim_start();
        if let Some(s) = self.0.strip_prefix(t) {
            self.0 = s;
            true
        } else {
            false
        }
    }
    fn expr(&mut self, min: u8, depth: u8) -> Option<f64> {
        if depth > 16 {
            return None;
        }
        let mut x = if self.eat("(") {
            let n = self.expr(0, depth + 1)?;
            self.eat(")").then_some(n)?
        } else if self.eat("-") {
            -self.expr(3, depth + 1)?
        } else {
            let n = self
                .0
                .bytes()
                .take_while(|b| b.is_ascii_digit() || *b == b'.')
                .count();
            let (s, r) = self.0.split_at(n);
            self.0 = r;
            s.parse().ok()?
        };
        if self.eat("%") {
            x /= 100.
        }
        loop {
            let (op, p) = if min <= 1 && self.eat("+") {
                ('+', 1)
            } else if min <= 1 && self.eat("-") {
                ('-', 1)
            } else if min <= 2 && (self.eat("*") || self.eat("of")) {
                ('*', 2)
            } else if min <= 2 && self.eat("/") {
                ('/', 2)
            } else {
                break;
            };
            let y = self.expr(p + 1, depth + 1)?;
            x = match op {
                '+' => x + y,
                '-' => x - y,
                '*' => x * y,
                _ => x / y,
            };
            if !x.is_finite() {
                return None;
            }
        }
        Some(x)
    }
}
fn color(s: &str) -> Option<u32> {
    if let Some(hex) = s.strip_prefix('#') {
        return (hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| u32::from_str_radix(hex, 16).ok())
            .flatten();
    }
    let (mode, args) = s.strip_suffix(')')?.split_once('(')?;
    let mut it = args
        .split(',')
        .map(|v| v.trim().trim_end_matches('%').parse::<f64>().ok());
    let (a, b, c) = (it.next()??, it.next()??, it.next()??);
    if it.next().is_some() {
        return None;
    }
    let (r, g, b) = match mode {
        "rgb"
            if [a, b, c]
                .iter()
                .all(|x| (0.0..=255.).contains(x) && x.fract() == 0.) =>
        {
            (a, b, c)
        }
        "hsl"
            if (0.0..=360.).contains(&a)
                && (0.0..=100.).contains(&b)
                && (0.0..=100.).contains(&c) =>
        {
            let l = c / 100.;
            let channel = |n: f64| {
                let k = (n + a / 30.) % 12.;
                255. * (l - b / 100. * l.min(1. - l) * (k - 3.).min(9. - k).clamp(-1., 1.))
            };
            (channel(0.), channel(8.), channel(4.))
        }
        _ => return None,
    };
    Some((r.round() as u32) << 16 | (g.round() as u32) << 8 | b.round() as u32)
}
pub fn evaluate(input: &str) -> Option<Answer> {
    if input.len() > 128 {
        return None;
    }
    let mut buf = ArrayString::<128>::from(input).ok()?;
    buf.make_ascii_lowercase();
    let s = buf.trim();
    let mut text = ArrayString::new();
    let rgb = color(s);
    if let Some(n) = rgb {
        if s.starts_with('#') {
            write!(text, "rgb({}, {}, {})", n >> 16, n >> 8 & 255, n & 255).ok()?
        } else {
            write!(text, "#{n:06X}").ok()?
        }
    } else {
        let mut p = Parser(s);
        let n = p.expr(0, 0)?;
        let (v, unit) = match p.0.trim() {
            "" if s.contains(['+', '-', '*', '/', '%']) => (n, ""),
            "f to c" => ((n - 32.) / 1.8, " °C"),
            "c to f" => (n * 1.8 + 32., " °F"),
            "km to mi" => (n / 1.609344, " mi"),
            "mi to km" => (n * 1.609344, " km"),
            "kg to lb" => (n * 2.20462262, " lb"),
            "lb to kg" => (n / 2.20462262, " kg"),
            "cm to in" => (n / 2.54, " in"),
            "in to cm" => (n * 2.54, " cm"),
            _ => return None,
        };
        if !v.is_finite() {
            return None;
        }
        write!(text, "{v:.6}").ok()?;
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
        text.try_push_str(unit).ok()?;
    }
    Some(Answer { text, rgb })
}
pub fn invoke_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}
pub fn uuid_answer() -> Option<Answer> {
    Some(Answer {
        text: ArrayString::from(&invoke_uuid()).ok()?,
        rgb: None,
    })
}
#[test]
fn instant() {
    for (s, result) in [
        ("18% of 249", "44.82"),
        ("(1280 * 720) / 1024", "900"),
        ("72 f to c", "22.222222 °C"),
        ("12 km to mi", "7.456454 mi"),
        ("#8B5CF6", "rgb(139, 92, 246)"),
        ("hsl(120,100%,50%)", "#00FF00"),
        ("rgb(255, 0, 1)", "#FF0001"),
    ] {
        assert_eq!(evaluate(s).unwrap().text.as_str(), result)
    }
    for s in [
        "1/0",
        "2+2?",
        "uuid",
        "(2+3",
        "hsl(1,101,2)",
        "-----------------------1",
    ] {
        assert!(evaluate(s).is_none())
    }
    assert_ne!(invoke_uuid(), invoke_uuid());
}
