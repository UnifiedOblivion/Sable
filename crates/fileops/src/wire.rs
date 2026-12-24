//! How the journal and the pipe write things down: small, exact, and without
//! trust in what is read back. Names keep their 16-bit units, which text
//! formats would not.
use crate::names::*;
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};

pub trait Wire: Sized {
    fn put(&self, to: &mut Vec<u8>);
    /// Nothing when the bytes do not hold one.
    fn get(from: &mut &[u8]) -> Option<Self>;
}
pub fn bytes(it: &impl Wire) -> Vec<u8> {
    let mut to = vec![];
    it.put(&mut to);
    to
}
/// The whole of `from`, with nothing left over.
pub fn whole<T: Wire>(mut from: &[u8]) -> Option<T> {
    let it = T::get(&mut from)?;
    from.is_empty().then_some(it)
}

macro_rules! numbers {
    ($($t:ty),*) => {$(
        impl Wire for $t {
            fn put(&self, to: &mut Vec<u8>) {
                to.extend_from_slice(&self.to_le_bytes())
            }
            fn get(from: &mut &[u8]) -> Option<Self> {
                let (head, rest) = from.split_first_chunk()?;
                *from = rest;
                Some(Self::from_le_bytes(*head))
            }
        }
    )*};
}
numbers!(u8, u16, u32, u64, u128);

impl Wire for bool {
    fn put(&self, to: &mut Vec<u8>) {
        to.push(u8::from(*self))
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        match u8::get(from)? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
}
impl Wire for [u8; 32] {
    fn put(&self, to: &mut Vec<u8>) {
        to.extend_from_slice(self)
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        let (head, rest) = from.split_first_chunk()?;
        *from = rest;
        Some(*head)
    }
}
impl<T: Wire> Wire for Option<T> {
    fn put(&self, to: &mut Vec<u8>) {
        self.is_some().put(to);
        if let Some(it) = self {
            it.put(to)
        }
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Some(if bool::get(from)? {
            Some(T::get(from)?)
        } else {
            None
        })
    }
}
impl<T: Wire> Wire for Box<T> {
    fn put(&self, to: &mut Vec<u8>) {
        (**self).put(to)
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        T::get(from).map(Box::new)
    }
}
impl<T: Wire> Wire for Vec<T> {
    fn put(&self, to: &mut Vec<u8>) {
        (self.len() as u32).put(to);
        self.iter().for_each(|it| it.put(to))
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        let n = u32::get(from)? as usize;
        // A made-up count must not reserve more than was sent.
        let mut out = Vec::with_capacity(n.min(from.len()));
        for _ in 0..n {
            out.push(T::get(from)?)
        }
        Some(out)
    }
}
impl<A: Wire, B: Wire> Wire for (A, B) {
    fn put(&self, to: &mut Vec<u8>) {
        self.0.put(to);
        self.1.put(to)
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Some((A::get(from)?, B::get(from)?))
    }
}
fn put_units(units: &[u16], to: &mut Vec<u8>) {
    (units.len() as u32).put(to);
    units.iter().for_each(|u| u.put(to))
}
impl Wire for String {
    fn put(&self, to: &mut Vec<u8>) {
        (self.len() as u32).put(to);
        to.extend_from_slice(self.as_bytes())
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        String::from_utf8(Vec::<u8>::get(from)?).ok()
    }
}
impl Wire for Name {
    fn put(&self, to: &mut Vec<u8>) {
        put_units(self.units(), to)
    }
    /// Checked again: a name from outside may not lead out of its folder.
    fn get(from: &mut &[u8]) -> Option<Self> {
        Name::known(&Vec::<u16>::get(from)?)
    }
}
impl Wire for PathBuf {
    fn put(&self, to: &mut Vec<u8>) {
        put_units(&wide(Path::as_os_str(self)), to)
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Some(OsString::from_wide(&Vec::<u16>::get(from)?).into())
    }
}

/// Writes a struct or an enum down in the order it is declared in. A number
/// once given to a case is never given to another.
macro_rules! wire {
    ($(#[$m:meta])* pub struct $n:ident { $($(#[$fm:meta])* pub $f:ident: $t:ty),* $(,)? }) => {
        $(#[$m])* pub struct $n { $($(#[$fm])* pub $f: $t),* }
        impl $crate::wire::Wire for $n {
            fn put(&self, to: &mut Vec<u8>) {
                $($crate::wire::Wire::put(&self.$f, to);)*
            }
            fn get(from: &mut &[u8]) -> Option<Self> {
                Some(Self { $($f: $crate::wire::Wire::get(from)?),* })
            }
        }
    };
    ($(#[$m:meta])* pub enum $n:ident { $($(#[$vm:meta])* $v:ident = $tag:literal $(($($a:ident: $t:ty),*))?),* $(,)? }) => {
        $(#[$m])* pub enum $n { $($(#[$vm])* $v $(($($t),*))?),* }
        impl $crate::wire::Wire for $n {
            fn put(&self, to: &mut Vec<u8>) {
                match self {
                    $(Self::$v $(($($a),*))? => {
                        to.push($tag);
                        $($($crate::wire::Wire::put($a, to);)*)?
                    })*
                }
            }
            fn get(from: &mut &[u8]) -> Option<Self> {
                match <u8 as $crate::wire::Wire>::get(from)? {
                    $($tag => {
                        $($(let $a = <$t as $crate::wire::Wire>::get(from)?;)*)?
                        Some(Self::$v $(($($a),*))?)
                    })*
                    _ => None,
                }
            }
        }
    };
}
pub(crate) use wire;

#[cfg(test)]
mod tests {
    use super::*;
    wire! {
        #[derive(Clone, Debug, PartialEq)]
        pub struct Pair { pub a: Option<u32>, pub b: Vec<(u16, Name)> }
    }
    wire! {
        #[derive(Clone, Debug, PartialEq)]
        pub enum Some3 { One = 1, Two = 2 (it: Pair), Three = 7 (a: String, b: PathBuf) }
    }
    #[test]
    fn everything_comes_back_and_nothing_cut_short_does() {
        // Half of a character is a name all the same.
        let odd = Name::known(&[0xd83d, 0x61]).unwrap();
        let pair = Pair {
            a: Some(7),
            b: vec![(1, odd), (2, Name::text("x").unwrap())],
        };
        for it in [
            Some3::One,
            Some3::Two(pair),
            Some3::Three("é".into(), r"C:\a".into()),
        ] {
            let all = bytes(&it);
            assert_eq!(whole::<Some3>(&all), Some(it.clone()));
            for n in 0..all.len() {
                assert_eq!(whole::<Some3>(&all[..n]), None, "{it:?} cut at {n}");
            }
            assert_eq!(whole::<Some3>(&[&all[..], &[0]].concat()), None);
        }
        assert_eq!(whole::<Some3>(&[3]), None);
    }
    #[test]
    fn a_made_up_length_or_name_is_refused() {
        assert_eq!(whole::<Vec<u64>>(&[0xff; 20]), None);
        let mut out = vec![];
        put_units(&r"..\x".encode_utf16().collect::<Vec<_>>(), &mut out);
        assert_eq!(whole::<Name>(&out), None);
    }
}
