//! Which files of a folder are chosen: a bit for each. It speaks of files by
//! their place in the listing and never by their row, so a sort, a filter or
//! a refresh changes nothing about it.
use platform_win::listing::Listing;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chosen {
    bits: Vec<u64>,
    count: usize,
    bytes: u64,
}
impl Chosen {
    pub fn has(&self, i: u32) -> bool {
        self.bits
            .get(i as usize / 64)
            .is_some_and(|b| b >> (i % 64) & 1 != 0)
    }
    pub fn count(&self) -> usize {
        self.count
    }
    /// The size of all chosen files. Folders count for nothing: what is in
    /// them has not been looked at.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
    pub fn clear(&mut self) {
        self.bits.fill(0);
        (self.count, self.bytes) = (0, 0)
    }
    pub fn set(&mut self, list: &Listing, i: u32, on: bool) {
        if self.has(i) == on {
            return;
        }
        let word = i as usize / 64;
        if self.bits.len() <= word {
            self.bits.resize(word + 1, 0)
        }
        self.bits[word] ^= 1 << (i % 64);
        let size = list.size(i as usize);
        if on {
            self.count += 1;
            self.bytes += size
        } else {
            self.count -= 1;
            self.bytes -= size
        }
    }
    pub fn toggle(&mut self, list: &Listing, i: u32) {
        self.set(list, i, !self.has(i))
    }
    /// Every chosen file, by its place in the listing.
    pub fn each(&self) -> impl Iterator<Item = u32> + '_ {
        self.bits.iter().enumerate().flat_map(|(w, bits)| {
            let mut left = *bits;
            std::iter::from_fn(move || {
                (left != 0).then(|| {
                    let bit = left.trailing_zeros();
                    left &= left - 1;
                    w as u32 * 64 + bit
                })
            })
        })
    }
}

#[test]
fn a_choice_counts_what_is_in_it() {
    let names: Vec<String> = (0..200).map(|i| format!("{i}")).collect();
    let list = Listing::sample(names.iter().map(|n| (n.as_str(), 10, 0, 0)));
    let mut c = Chosen::default();
    for i in [3, 64, 199, 3] {
        c.set(&list, i, true)
    }
    assert_eq!((c.count(), c.bytes()), (3, 30));
    assert_eq!(c.each().collect::<Vec<_>>(), [3, 64, 199]);
    c.toggle(&list, 64);
    c.toggle(&list, 65);
    assert!(!c.has(64) && c.has(65) && !c.has(5000));
    c.clear();
    assert_eq!((c.count(), c.each().count()), (0, 0))
}
