//! Whether two files are the same, byte by byte.
use crate::{job::*, names::*, sys::*};
use windows::Win32::Security::Cryptography::*;

const PART: usize = 1 << 20;
/// Large enough that reading both at once is worth two threads.
const LARGE: u64 = 16 << 20;

/// Memory as reading past Windows' own wants it.
struct Aligned(Vec<u8>, usize);
impl Aligned {
    fn new(size: usize) -> Self {
        let all = vec![0u8; size + 4096];
        let from = all.as_ptr().align_offset(4096);
        Self(all, from)
    }
    fn part(&mut self) -> &mut [u8] {
        let (from, size) = (self.1, self.0.len() - 4096);
        &mut self.0[from..from + size]
    }
}
/// Fill as much as there is.
pub fn fill(sys: &dyn Sys, file: &File, at: u64, into: &mut [u8]) -> Res<usize> {
    let mut done = 0;
    while done < into.len() {
        match sys.read(file, at + done as u64, &mut into[done..])? {
            0 => break,
            n => done += n,
        }
        // From the disk itself only whole sectors can be asked for, so less
        // than that is the end.
        if done % 4096 != 0 {
            break;
        }
    }
    Ok(done)
}
/// Whether this is what a cut leaves of a copy: no longer than the whole, and
/// zeros wherever it is not the same. Then nothing is in it that the whole does
/// not have.
pub fn is_part(sys: &dyn Sys, part: &File, whole: &File) -> Res<bool> {
    let (mut one, mut two) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    let mut at = 0;
    loop {
        let n = fill(sys, part, at, &mut one)?;
        let m = fill(sys, whole, at, &mut two[..])?;
        let fits = |(a, b): (&u8, &u8)| a == b || *a == 0;
        if n > m || !one[..n].iter().zip(&two[..n]).all(fits) {
            return Ok(false);
        }
        if n < one.len() {
            return Ok(true);
        }
        at += n as u64
    }
}
/// Compare an open file with what was made from it, to the last byte. `told`
/// hears how many were compared and can stop it.
pub fn same(sys: &dyn Sys, a: &File, b: &File, told: Told) -> Res<bool> {
    let large = a.look.stamp.size > LARGE;
    let size = if large {
        4 * PART
    } else {
        (a.look.stamp.size as usize + 1)
            .next_multiple_of(4096)
            .min(PART)
    };
    let (mut one, mut two) = (Aligned::new(size), Aligned::new(size));
    let mut at = 0;
    loop {
        let (x, y) = (one.part(), two.part());
        let (n, m) = if large {
            std::thread::scope(|s| {
                let other = s.spawn(|| fill(sys, b, at, y));
                (
                    fill(sys, a, at, x),
                    other.join().expect("reading does not panic"),
                )
            })
        } else {
            (fill(sys, a, at, x), fill(sys, b, at, y))
        };
        let (n, m) = (n?, m.map_err(Fault::at_target)?);
        if n != m || x[..n] != y[..m] {
            return Ok(false);
        }
        at += n as u64;
        if n < size {
            return Ok(true);
        }
        if !told(at) {
            return Err(Fault::new(Call::Read, 1235));
        }
    }
}

struct Hash(BCRYPT_HASH_HANDLE);
impl Drop for Hash {
    fn drop(&mut self) {
        unsafe {
            let _ = BCryptDestroyHash(self.0);
        }
    }
}
impl Hash {
    fn said(s: windows::Win32::Foundation::NTSTATUS) -> Res<()> {
        if s.is_ok() {
            Ok(())
        } else {
            Err(Fault::new(Call::Read, s.0 as u32))
        }
    }
    fn new() -> Res<Self> {
        let mut hash = Self(BCRYPT_HASH_HANDLE::default());
        let new = unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut hash.0, None, None, 0) };
        Self::said(new).map(|()| hash)
    }
    fn add(&mut self, part: &[u8]) -> Res<()> {
        Self::said(unsafe { BCryptHashData(self.0, part, 0) })
    }
    fn end(self) -> Res<[u8; 32]> {
        let mut out = [0; 32];
        Self::said(unsafe { BCryptFinishHash(self.0, &mut out, 0) }).map(|()| out)
    }
}
/// For drives where a file has no lasting ID.
pub fn hash(sys: &dyn Sys, file: &File) -> Res<[u8; 32]> {
    hash_until(sys, file, &|_| true)
}
/// The stamp of what somebody is shown and asked about. Where a file has no
/// lasting ID, only its content tells it from another one later, and so it is
/// read. A folder has none, and a link is what it leads to.
pub fn shown(sys: &dyn Sys, at: &Folder, name: &Name, look: &Look) -> Res<Stamp> {
    if look.stamp.id != 0 || look.directory() || look.link() {
        return Ok(look.stamp);
    }
    let file = sys.open(at, name, How::Read)?;
    let hash = Some(hash(sys, &file)?);
    Ok(Stamp {
        hash,
        ..file.stamp()
    })
}
/// Whether an open file is still the one that was shown. One without a lasting
/// ID is read once more, if it was read then.
pub fn is_still(sys: &dyn Sys, file: &File, was: &Stamp) -> Res<bool> {
    if !file.stamp().unchanged(was) {
        return Ok(false);
    }
    match was.hash {
        Some(is) if was.id == 0 => Ok(hash(sys, file)? == is),
        _ => Ok(true),
    }
}
fn hash_until(sys: &dyn Sys, file: &File, told: Told) -> Res<[u8; 32]> {
    let mut hash = Hash::new()?;
    let (mut part, mut at) = (vec![0; PART], 0);
    loop {
        let n = sys.read(file, at, &mut part)?;
        if n == 0 {
            return hash.end();
        }
        hash.add(&part[..n])?;
        at += n as u64;
        if !told(at) {
            return Err(Fault::new(Call::Read, 1235));
        }
    }
}
/// The same over everything a file has: its content, what it leads to if it is
/// a link, and each stream with its name.
pub fn hash_of_all(
    sys: &dyn Sys,
    file: &File,
    streams: &[(Stream, File)],
    told: Told,
) -> Res<[u8; 32]> {
    let mut hash = Hash::new()?;
    if file.look.link() {
        hash.add(&sys.link_data(file)?)?
    } else {
        hash.add(&hash_until(sys, file, told)?)?
    }
    let mut streams: Vec<_> = streams.iter().collect();
    streams.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    for (stream, file) in streams {
        // The name has no zero in it, so it ends where it ends.
        let name = stream.name.iter().chain(&[0]);
        hash.add(&name.flat_map(|u| u.to_le_bytes()).collect::<Vec<_>>())?;
        hash.add(&hash_until(sys, file, told)?)?
    }
    hash.end()
}
/// Whether what has this name is still what a stamp says. Without an ID and
/// with a hash on record, the content is read.
pub fn is(sys: &dyn Sys, at: &Folder, name: &Name, stamp: &Stamp) -> Res<bool> {
    let file = sys.open(at, name, How::Look)?;
    if !file.stamp().unchanged(stamp) {
        return Ok(false);
    }
    match stamp.hash {
        Some(want) if stamp.id == 0 && !file.look.directory() => {
            Ok(hash(sys, &sys.open(at, name, How::Read)?)? == want)
        }
        _ => Ok(true),
    }
}
/// Two whole trees, for what Windows' engine wrote and nobody could flush.
/// Says what differs first.
pub fn same_tree(sys: &dyn Sys, a: (&Folder, &Name), b: (&Folder, &Name)) -> Result<bool, Trouble> {
    let (one, two) = (
        sys.open(a.0, a.1, How::Look)?,
        sys.open(b.0, b.1, How::Look)?,
    );
    if one.look.folder() != two.look.folder() || one.look.link() || two.look.link() {
        return Ok(false);
    }
    if !one.look.folder() {
        let (one, two) = (
            sys.open(a.0, a.1, How::Read)?,
            sys.open(b.0, b.1, How::Read)?,
        );
        return Ok(same(sys, &one, &two, &|_| true)?);
    }
    let below = |f: &Folder, n: &Name| sys.folder(&f.place.join(n.os()), crate::guard::Will::Read);
    let (x, y) = (below(a.0, a.1)?, below(b.0, b.1)?);
    let (all, other) = (sys.list(&x)?, sys.list(&y)?);
    if all.len() != other.len() {
        return Ok(false);
    }
    for e in all {
        if !same_tree(sys, (&x, &e.name), (&y, &e.name))? {
            return Ok(false);
        }
    }
    Ok(true)
}
