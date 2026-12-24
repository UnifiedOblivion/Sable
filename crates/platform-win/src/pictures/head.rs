//! What the first bytes of an image say about it, read here and not by a
//! decoder: a file that lies about itself is turned away before anybody
//! believes it. Nothing in here can fail in another way than with nothing.
use std::ops::Range;

/// The images that are made in this process. Which one a file is, its bytes
/// say, and never its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Jpeg,
    Png,
    Gif,
    Bmp,
    Webp,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    pub form: Form,
    /// As it lies in the file, before it is turned.
    pub size: (u32, u32),
    /// The decoder holds all of it before it can give the first line.
    pub whole: bool,
    /// How a camera was held: 1 is upright, and 8 the most.
    pub turn: u8,
    /// Where a camera has put a small one of the same picture.
    pub small: Option<Range<usize>>,
}
impl Head {
    fn new(form: Form, size: (u32, u32), whole: bool) -> Option<Self> {
        (size.0 > 0 && size.1 > 0).then_some(Self {
            form,
            size,
            whole,
            turn: 1,
            small: None,
        })
    }
    /// `bytes` may be the beginning of a file only. Nothing when that does
    /// not say it, or when it is none of ours.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        match bytes {
            [0xff, 0xd8, 0xff, ..] => jpeg(bytes),
            [0x89, b'P', b'N', b'G', 13, 10, 26, 10, ..] => {
                let size = (big(bytes, 16)?, big(bytes, 20)?);
                (bytes.get(12..16)? == b"IHDR").then_some(())?;
                Self::new(Form::Png, size, *bytes.get(28)? != 0)
            }
            [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => {
                let size = (short(bytes, 6)?.into(), short(bytes, 8)?.into());
                Self::new(Form::Gif, size, true)
            }
            [b'B', b'M', ..] => {
                let size = match little(bytes, 14)? {
                    12 => (short(bytes, 18)?.into(), short(bytes, 20)?.into()),
                    // One whose lines go down has less than none of them.
                    _ => {
                        let high = little(bytes, 22)? as i32;
                        (little(bytes, 18)?, high.unsigned_abs())
                    }
                };
                Self::new(Form::Bmp, size, false)
            }
            [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => {
                Self::new(Form::Webp, webp(bytes)?, true)
            }
            _ => None,
        }
    }
}
fn at<const N: usize>(bytes: &[u8], i: usize) -> Option<[u8; N]> {
    bytes.get(i..i.checked_add(N)?)?.try_into().ok()
}
fn big(bytes: &[u8], i: usize) -> Option<u32> {
    at(bytes, i).map(u32::from_be_bytes)
}
fn little(bytes: &[u8], i: usize) -> Option<u32> {
    at(bytes, i).map(u32::from_le_bytes)
}
fn short(bytes: &[u8], i: usize) -> Option<u16> {
    at(bytes, i).map(u16::from_le_bytes)
}
fn webp(bytes: &[u8]) -> Option<(u32, u32)> {
    match bytes.get(12..16)? {
        b"VP8X" => {
            let side = |i: usize| Some((little(bytes, i)? & 0xff_ffff) + 1);
            Some((side(24)?, side(27)?))
        }
        b"VP8L" => {
            let bits = little(bytes, 21)?;
            Some(((bits & 0x3fff) + 1, (bits >> 14 & 0x3fff) + 1))
        }
        b"VP8 " => {
            let side = |i| Some(u32::from(short(bytes, i)? & 0x3fff));
            Some((side(26)?, side(28)?))
        }
        _ => None,
    }
}
fn jpeg(bytes: &[u8]) -> Option<Head> {
    let (mut turn, mut small) = (1, None);
    let mut i = 2;
    loop {
        // Any number of these may stand before a mark.
        while bytes.get(i..i + 2)? == [0xff, 0xff] {
            i += 1
        }
        let [0xff, mark] = at(bytes, i)? else {
            return None;
        };
        i += 2;
        if matches!(mark, 1 | 0xd0..=0xd7) {
            continue;
        }
        let len = usize::from(u16::from_be_bytes(at(bytes, i)?));
        let part = i + 2..i + len.max(2);
        match mark {
            0xe1 => {
                let exif = bytes.get(part.clone())?.strip_prefix(b"Exif\0\0");
                if let Some(exif) = exif {
                    (turn, small) = camera(exif);
                    let from = part.start + 6;
                    small = small.map(|s| from + s.start..from + s.end)
                }
            }
            0xc0..=0xcf if !matches!(mark, 0xc4 | 0xc8 | 0xcc) => {
                let side = |i| at(bytes, i).map(u16::from_be_bytes).map(u32::from);
                let size = (side(i + 5)?, side(i + 3)?);
                let whole = matches!(mark, 0xc2 | 0xc6 | 0xca | 0xce);
                let head = Head::new(Form::Jpeg, size, whole)?;
                return Some(Head {
                    turn,
                    small,
                    ..head
                });
            }
            // The picture begins, and nobody has said how large it is.
            0xda | 0xd9 => return None,
            _ => {}
        }
        i = part.end
    }
}
/// How often a picture is gone through until it is all there. A sound one has
/// some ten, and each costs as much as the whole of a simple one.
pub fn passes(jpeg: &[u8]) -> usize {
    let mut n = 0;
    let mut rest = jpeg;
    while let Some(i) = rest.iter().position(|b| *b == 0xff) {
        rest = &rest[i + 1..];
        n += usize::from(rest.first() == Some(&0xda))
    }
    n
}
/// What the camera wrote down: how it was held, and a small picture.
fn camera(exif: &[u8]) -> (u8, Option<Range<usize>>) {
    let big_first = match exif {
        [b'I', b'I', 42, 0, ..] => false,
        [b'M', b'M', 0, 42, ..] => true,
        _ => return (1, None),
    };
    let long = |i: usize| {
        if big_first {
            big(exif, i)
        } else {
            little(exif, i)
        }
    };
    let short = |i: usize| {
        let two = at(exif, i)?;
        Some(if big_first {
            u16::from_be_bytes(two)
        } else {
            u16::from_le_bytes(two)
        })
    };
    // A list of notes: what each is about, and where its value stands.
    let list = |from: Option<u32>| {
        let from = from.filter(|f| *f >= 8)? as usize;
        let n = usize::from(short(from)?).min(256);
        Some((from + 2, n))
    };
    let find = |(from, n): (usize, usize), about: u16| {
        let mut notes = (0..n).map(|k| from + k * 12);
        notes.find(|i| short(*i) == Some(about)).map(|i| i + 8)
    };
    let Some(first) = list(long(4)) else {
        return (1, None);
    };
    let turn = find(first, 0x112).and_then(short).unwrap_or(1);
    let small = || {
        let second = list(long(first.0 + first.1 * 12))?;
        let from = long(find(second, 0x201)?)? as usize;
        let to = from.checked_add(long(find(second, 0x202)?)? as usize)?;
        (from < to && to <= exif.len()).then_some(from..to)
    };
    let turn = if (1..=8).contains(&turn) { turn } else { 1 };
    (turn as u8, small())
}

#[cfg(test)]
mod tests {
    use super::{super::sample::exif, *};

    fn part(mark: u8, of: &[u8]) -> Vec<u8> {
        let len = (of.len() as u16 + 2).to_be_bytes();
        [&[0xff, mark], &len[..], of].concat()
    }
    #[test]
    fn a_photo_says_how_it_was_held() {
        let size = part(0xc2, &[8, 1, 0, 2, 0, 3]);
        let photo = [
            &[0xff, 0xd8][..],
            &part(0xe0, b"JFIF\0"),
            &part(0xe1, &exif(6, b"small")),
            // Fill, which means nothing.
            &[0xff, 0xff],
            &size,
        ]
        .concat();
        let head = Head::read(&photo).unwrap();
        assert_eq!((head.form, head.size), (Form::Jpeg, (512, 256)));
        assert!(head.whole && head.turn == 6);
        assert_eq!(&photo[head.small.unwrap()], b"small");
        // Cut off anywhere it says nothing, or the same.
        for n in 0..photo.len() {
            let cut = Head::read(&photo[..n]);
            assert!(cut.is_none_or(|h| h.size == (512, 256)), "{n}")
        }
        // Notes that lead out of the file are none.
        assert_eq!(camera(&exif(9, b"small")[6..]).0, 1);
        assert_eq!(camera(&exif(1, b"small")[6..64]).1, None)
    }
    #[test]
    fn whatever_the_bytes_are_there_is_an_answer() {
        let begins: [&[u8]; 6] = [
            b"\xff\xd8\xff\xe1\0\x40Exif\0\0II\x2a\0\x08\0\0\0",
            b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR",
            b"GIF89a",
            b"BM",
            b"RIFF\0\0\0\0WEBPVP8X",
            b"RIFF\0\0\0\0WEBPVP8L",
        ];
        let mut seed = 7u64;
        let mut any = || {
            seed = seed.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(1);
            (seed >> 40) as u8
        };
        for begin in begins {
            for n in 0..2000 {
                let more: Vec<u8> = (0..n % 90).map(|_| any()).collect();
                let bytes = [begin, &more].concat();
                if let Some(head) = Head::read(&bytes) {
                    assert!(head.size.0 > 0 && head.size.1 > 0);
                    assert!((1..=8).contains(&head.turn));
                    assert!(head.small.is_none_or(|s| s.end <= bytes.len()))
                }
                passes(&bytes);
            }
        }
        assert_eq!(passes(&[0xff, 0xda, 0xff, 0xff, 0xda, 0xff]), 2)
    }
}
