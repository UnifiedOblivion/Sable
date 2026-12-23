//! What a symbolic link or a junction holds.

fn u16_at(data: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?).into())
}
fn units(data: &[u8], base: usize, at: usize, len: usize) -> Option<Vec<u16>> {
    let text = data.get(base + at..base + at + len)?;
    Some(text.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect())
}
const SYMBOLIC: [u8; 4] = 0xa000_000cu32.to_le_bytes();
const JUNCTION: [u8; 4] = 0xa000_0003u32.to_le_bytes();

/// Where it leads and whether that is relative, for the two kinds this crate
/// knows from the inside.
fn known(data: &[u8]) -> Option<(Vec<u16>, Vec<u16>, bool)> {
    let symbolic = data.starts_with(&SYMBOLIC);
    if !symbolic && !data.starts_with(&JUNCTION) {
        return None;
    }
    let base = if symbolic { 20 } else { 16 };
    let real = units(data, base, u16_at(data, 8)?, u16_at(data, 10)?)?;
    let shown = units(data, base, u16_at(data, 12)?, u16_at(data, 14)?)?;
    Some((real, shown, symbolic && data.get(16)? & 1 == 1))
}
/// The target to make a symbolic link again with.
pub fn target(data: &[u8]) -> Option<Vec<u16>> {
    let (real, _, relative) = known(data)?;
    let nt: Vec<u16> = r"\??\".encode_utf16().collect();
    if relative || !real.starts_with(&nt) {
        return Some(real);
    }
    // `\??\C:\x` is `\\?\C:\x` outside of the kernel, and leads to the same.
    Some([&r"\\?\".encode_utf16().collect::<Vec<_>>()[..], &real[4..]].concat())
}
/// Two links that lead to the same place, whatever they show as their name.
pub fn same(a: &[u8], b: &[u8]) -> bool {
    match (known(a), known(b)) {
        (Some(x), Some(y)) => a[..4] == b[..4] && x.0 == y.0 && x.2 == y.2,
        (None, None) => a == b,
        _ => false,
    }
}
