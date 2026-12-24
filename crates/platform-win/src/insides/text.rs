//! What is written in a file, and in which encoding.
//!
//! Most files do not say. So the bytes are held against what each encoding
//! allows: UTF-8 has rules that hardly any other text keeps by chance, UTF-16
//! has a nought in every second byte of plain letters, and the older ones are
//! told apart by which letters would come out next to each other. What holds
//! bytes that no text has is not shown as one.
use super::*;
use windows::Win32::Globalization::*;

/// So much of a file is read. More than ten thousand lines are not read by
/// anybody over a list.
const MOST: usize = 1 << 20;
/// Whether it is text at all is seen from this much.
const BEGIN: usize = 64 << 10;
/// A tab goes to the next of these.
const TAB: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coding {
    Utf8,
    Utf16,
    /// By the number Windows has for it.
    Old(u32),
}
impl Coding {
    pub fn name(self) -> String {
        match self {
            Self::Utf8 => "UTF-8".into(),
            Self::Utf16 => "UTF-16".into(),
            Self::Old(932) => "Shift JIS".into(),
            Self::Old(936) => "GBK".into(),
            Self::Old(949) => "Korean 949".into(),
            Self::Old(950) => "Big5".into(),
            Self::Old(page) => format!("Windows-{page}"),
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    /// Each line ends with `\n`, and there is no tab in it.
    pub text: String,
    pub coding: Coding,
    /// There is more in the file.
    pub cut: bool,
}
/// The text in a file, or [`Miss::None`] where it holds something else.
pub fn text(path: &Path, go_on: &dyn Fn() -> bool) -> Made<Text> {
    let (mut file, size) = open(path)?;
    let mut bytes = vec![];
    read(&mut file, &mut bytes, BEGIN, go_on)?;
    if !is_text(&bytes) {
        return Err(Miss::None);
    }
    read(&mut file, &mut bytes, MOST, go_on)?;
    let cut = size > bytes.len() as u64;
    if !go_on() {
        return Err(Miss::Over);
    }
    let (text, coding) = decoded(&bytes, cut).ok_or(Miss::None)?;
    Ok(Text {
        text: tidy(&text),
        coding,
        cut,
    })
}
/// The mark at the beginning, if there is one, and how long it is.
fn mark(bytes: &[u8]) -> Option<(Way, usize)> {
    let marks: [(&[u8], Way); 5] = [
        (&[0xef, 0xbb, 0xbf], Way::Utf8),
        (&[0xff, 0xfe, 0, 0], Way::Wide(4, false)),
        (&[0, 0, 0xfe, 0xff], Way::Wide(4, true)),
        (&[0xff, 0xfe], Way::Wide(2, false)),
        (&[0xfe, 0xff], Way::Wide(2, true)),
    ];
    let mark = marks.into_iter().find(|m| bytes.starts_with(m.0))?;
    Some((mark.1, mark.0.len()))
}
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Utf8,
    /// So many bytes for each unit, and whether the high one is first.
    Wide(usize, bool),
}
/// Bytes that are in no text: noughts, and the marks that once steered a
/// printer. A few of those are forgiven, for logs have them.
fn is_text(bytes: &[u8]) -> bool {
    if mark(bytes).is_some() || wide(bytes).is_some() {
        return true;
    }
    if bytes.contains(&0) {
        return false;
    }
    let odd = |b: &&u8| matches!(b, 1..=7 | 0x0e..=0x1a | 0x1c..=0x1f | 0x7f);
    bytes.iter().filter(odd).count() * 200 <= bytes.len()
}
/// UTF-16 that does not say so. Spaces, figures and line ends are in every
/// language, and each has its nought on the same side.
fn wide(bytes: &[u8]) -> Option<Way> {
    let pairs = bytes.as_chunks::<2>().0;
    if pairs.len() < 4 {
        return None;
    }
    let plain = |hi: u8, lo: u8| hi == 0 && matches!(lo, 9 | 10 | 13 | 0x20..=0x7e);
    let low = pairs.iter().filter(|p| plain(p[1], p[0])).count();
    let high = pairs.iter().filter(|p| plain(p[0], p[1])).count();
    let none = pairs.iter().filter(|p| **p == [0, 0]).count();
    let enough = |n: usize, other: usize| n * 5 > pairs.len() && other * 50 < n && none == 0;
    if enough(low, high) {
        Some(Way::Wide(2, false))
    } else {
        enough(high, low).then_some(Way::Wide(2, true))
    }
}
/// `cut` says that it may end in the middle of a letter.
fn decoded(bytes: &[u8], cut: bool) -> Option<(String, Coding)> {
    let (way, from) = mark(bytes)
        .or_else(|| wide(bytes).map(|w| (w, 0)))
        .unwrap_or((Way::Utf8, 0));
    let marked = from > 0;
    let bytes = &bytes[from..];
    match way {
        Way::Wide(4, high) => {
            let units = bytes.as_chunks::<4>().0.iter();
            let letter = |u: &[u8; 4]| {
                let n = if high {
                    u32::from_be_bytes(*u)
                } else {
                    u32::from_le_bytes(*u)
                };
                char::from_u32(n).unwrap_or(char::REPLACEMENT_CHARACTER)
            };
            Some((units.map(letter).collect(), Coding::Utf16))
        }
        Way::Wide(_, high) => {
            let units = bytes.as_chunks::<2>().0.iter();
            let units = units.map(|u| {
                if high {
                    u16::from_be_bytes(*u)
                } else {
                    u16::from_le_bytes(*u)
                }
            });
            let letters = char::decode_utf16(units);
            let text = letters.map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER));
            Some((text.collect(), Coding::Utf16))
        }
        Way::Utf8 => match std::str::from_utf8(bytes) {
            Ok(text) => Some((text.into(), Coding::Utf8)),
            Err(e) if cut && e.error_len().is_none() => {
                let whole = std::str::from_utf8(&bytes[..e.valid_up_to()]).ok()?;
                Some((whole.into(), Coding::Utf8))
            }
            Err(_) if marked => Some((String::from_utf8_lossy(bytes).into(), Coding::Utf8)),
            Err(_) => old(bytes),
        },
    }
}
/// A text from before UTF-8 was everywhere.
fn old(bytes: &[u8]) -> Option<(String, Coding)> {
    let page = likely(bytes, unsafe { GetACP() });
    // This one has a letter for every byte.
    let pages = [page, 1252, 28591];
    pages.into_iter().find_map(|page| {
        let text = by_page(bytes, page)?;
        Some((text, Coding::Old(if page == 28591 { 1252 } else { page })))
    })
}
fn by_page(bytes: &[u8], page: u32) -> Option<String> {
    let flags = if page == 28591 {
        MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0)
    } else {
        MB_ERR_INVALID_CHARS
    };
    unsafe {
        // It may end in the middle of a letter of two bytes.
        for bytes in [bytes, &bytes[..bytes.len().saturating_sub(1)]] {
            let n = MultiByteToWideChar(page, flags, bytes, None);
            if n > 0 {
                let mut wide = vec![0; n as usize];
                MultiByteToWideChar(page, flags, bytes, Some(&mut wide));
                return Some(String::from_utf16_lossy(&wide));
            }
        }
    }
    None
}
/// Which of the old encodings it is, `own` where nothing speaks for another.
/// In those of East Asia letters come in pairs of bytes, and the most used
/// letters of each lie in a place of their own.
fn likely(bytes: &[u8], own: u32) -> u32 {
    // What this PC writes itself, where it has one at all.
    let own = if own == 65001 { 1252 } else { own };
    let high = bytes.iter().filter(|b| **b >= 0x80).count().max(1);
    // Kana: two in three letters of a Japanese text.
    let kana = pairs(bytes, |a, b| {
        matches!((a, b), (0x82, 0x9f..=0xf1) | (0x83, 0x40..=0x96))
    });
    if kana * 2 * 3 > high && by_page(bytes, 932).is_some() {
        return 932;
    }
    let both = pairs(bytes, |a, b| a >= 0xa1 && b >= 0xa1) * 2;
    if both * 10 >= high * 9 && has_no_words(bytes) {
        let hangul = pairs(bytes, |a, b| (0xb0..=0xc8).contains(&a) && b >= 0xa1) * 2;
        if hangul * 10 >= high * 8 {
            return 949;
        }
        let common = pairs(bytes, |a, b| (0xb0..=0xd7).contains(&a) && b >= 0xa1) * 2;
        if common * 10 >= high * 6 {
            return 936;
        }
    }
    // Words of nothing but high letters: Russian and its neighbours. A
    // Western word has one or two of them.
    if own != 1251 && in_runs(bytes) * 10 >= high * 7 {
        let small = bytes.iter().filter(|b| **b >= 0xe0).count();
        if small * 10 >= high * 6 {
            return 1251;
        }
    }
    own
}
/// How many letters of two bytes keep to a rule.
fn pairs(bytes: &[u8], is: impl Fn(u8, u8) -> bool) -> usize {
    let (mut i, mut n) = (0, 0);
    while i + 1 < bytes.len() {
        if bytes[i] < 0x80 {
            i += 1;
            continue;
        }
        n += usize::from(is(bytes[i], bytes[i + 1]));
        i += 2
    }
    n
}
/// High letters stand in even numbers beside each other, and seldom next to
/// a plain one: no language that has words of single letters looks so.
fn has_no_words(bytes: &[u8]) -> bool {
    let runs = bytes.split(|b| *b < 0x80).filter(|r| !r.is_empty());
    let (mut all, mut odd) = (0, 0);
    for run in runs {
        all += 1;
        odd += run.len() % 2
    }
    odd * 10 <= all
}
/// High letters in runs of three or more.
fn in_runs(bytes: &[u8]) -> usize {
    let runs = bytes.split(|b| *b < 0x80);
    runs.map(<[u8]>::len).filter(|n| *n >= 3).sum()
}
/// Lines that end alike, tabs that are spaces, and nothing that steers a
/// terminal.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut column = 0;
    let mut letters = text.chars().peekable();
    while let Some(c) = letters.next() {
        match c {
            '\r' | '\n' => {
                if c == '\r' && letters.peek() == Some(&'\n') {
                    letters.next();
                }
                out.push('\n');
                column = 0
            }
            '\t' => {
                let n = TAB - column % TAB;
                out.extend(std::iter::repeat_n(' ', n));
                column += n
            }
            // The colours of a terminal, up to the letter that ends them.
            '\u{1b}' if letters.peek() == Some(&'[') => {
                letters.next();
                while let Some(c) = letters.next_if(|c| !matches!(c, '\r' | '\n')) {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
            c if c.is_control() => {}
            c => {
                out.push(c);
                column += 1
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_as(bytes: &[u8]) -> Option<(String, Coding)> {
        is_text(bytes).then(|| decoded(bytes, false)).flatten()
    }
    fn written(text: &str, page: u32) -> Vec<u8> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut out = vec![0; wide.len() * 4];
        let n = unsafe { WideCharToMultiByte(page, 0, &wide, Some(&mut out), None, None) };
        out.truncate(n as usize);
        out
    }
    const MANY: &str = "Grüße, Žluťoučký, Привет, 日本語, مرحبا 🦫 and plain words\r\n";

    #[test]
    fn the_encodings_of_today_are_read_as_they_are() {
        let plain = MANY.as_bytes().to_vec();
        assert_eq!(read_as(&plain), Some((MANY.into(), Coding::Utf8)));
        let marked = [&[0xef, 0xbb, 0xbf][..], &plain].concat();
        assert_eq!(read_as(&marked), Some((MANY.into(), Coding::Utf8)));
        let units: Vec<u16> = MANY.encode_utf16().collect();
        let low: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
        let high: Vec<u8> = units.iter().flat_map(|u| u.to_be_bytes()).collect();
        let both = [(&[0xff, 0xfe][..], &low), (&[0xfe, 0xff], &high)];
        for (mark, bytes) in both {
            let want = Some((MANY.to_owned(), Coding::Utf16));
            assert_eq!(read_as(&[mark, bytes].concat()), want);
            // And without a mark, by its spaces and line ends.
            assert_eq!(read_as(bytes), want)
        }
        let four: Vec<u8> = MANY
            .chars()
            .flat_map(|c| (c as u32).to_le_bytes())
            .collect();
        let four = [&[0xff, 0xfe, 0, 0][..], &four].concat();
        assert_eq!(read_as(&four).unwrap().0, MANY)
    }
    #[test]
    fn the_old_ones_are_told_apart() {
        let german = "Die Größe der Straße überraschte alle. Schöne Grüße aus Köln!\n".repeat(3);
        let french = "Où est passé l'été ? À la forêt, près du château, déjà.\n".repeat(3);
        let russian = "Привет! Это обычный текст, и в нём много слов.\n".repeat(3);
        let japanese = "これは日本語のテキストです。ファイルの中身を見せます。\n".repeat(3);
        let chinese = "这是一个中文的文本文件，我们不知道它的编码是什么。\n".repeat(3);
        let korean = "이것은 한국어로 쓴 글입니다. 파일의 내용을 보여 줍니다.\n".repeat(3);
        for (text, page) in [
            (&german, 1252),
            (&french, 1252),
            (&russian, 1251),
            (&japanese, 932),
            (&chinese, 936),
            (&korean, 949),
        ] {
            let bytes = written(text, page);
            // As on a PC of the West, whatever this one is.
            assert_eq!(likely(&bytes, 1252), page, "{text}");
            assert_eq!(by_page(&bytes, page).as_ref(), Some(text));
        }
        // Where somebody's own encoding is another one, theirs counts.
        assert_eq!(likely(&written(&german, 1252), 1250), 1250);
        assert_eq!(likely(&written(&russian, 1251), 1251), 1251)
    }
    #[test]
    fn what_is_no_text_is_not_shown_as_one() {
        for bytes in [
            &b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"[..],
            &[0; 400],
            b"MZ\x90\0\x03\0\0\0\x04\0\0\0\xff\xff\0\0",
            b"\x01\x02\x03\x04\x05\x06\x07plain",
            b"PK\x03\x04\x14\0\x06\0",
        ] {
            assert_eq!(read_as(bytes), None, "{bytes:?}")
        }
        assert_eq!(read_as(b"").unwrap().0, "");
        assert_eq!(read_as(b"a").unwrap().0, "a")
    }
    #[test]
    fn a_text_that_is_cut_ends_with_a_whole_letter() {
        let bytes = "日本語".as_bytes();
        for n in 0..=bytes.len() {
            let (text, coding) = decoded(&bytes[..n], true).unwrap();
            assert_eq!((text.chars().count(), coding), (n / 3, Coding::Utf8))
        }
    }
    #[test]
    fn lines_end_alike_and_tabs_are_spaces() {
        assert_eq!(tidy("a\tb\r\nc\rd\ne"), "a   b\nc\nd\ne");
        assert_eq!(tidy("abcd\te"), "abcd    e");
        assert_eq!(tidy("\u{1b}[31mred\u{1b}[0m\u{7} end"), "red end");
        assert_eq!(tidy("\u{1b}[31\nnext"), "\nnext")
    }
    #[test]
    fn bytes_by_chance_never_stop_it() {
        let mut seed = 7u32;
        let mut next = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 24) as u8
        };
        for n in 0..2000 {
            let bytes: Vec<u8> = (0..n % 97).map(|_| next()).collect();
            if let Some((text, _)) = decoded(&bytes, n % 2 == 0) {
                tidy(&text);
            }
            // As text of an old encoding, with every high byte there is.
            let high: Vec<u8> = bytes.iter().map(|b| b | 0x80).collect();
            assert!(high.is_empty() || old(&high).is_some())
        }
    }
}
