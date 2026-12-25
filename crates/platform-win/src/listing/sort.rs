//! Windows' own order, from a key made once for each name. The keys compare
//! byte by byte as `StrCmpLogicalW` compares names, which was tried on 400,000
//! pairs of awkward ones. Making them and sorting takes a fifth of the time.
use super::*;
use std::cmp::Ordering;
use windows::core::PCWSTR;

// The binding counts the room for a key in letters. Windows counts it in
// bytes, so it is named here as it is.
windows_core::link!("kernel32.dll" "system" fn LCMapStringEx(
    locale: PCWSTR, flags: u32, source: *const u16, source_len: i32,
    dest: *mut u8, dest_len: i32, version: *const std::ffi::c_void,
    reserved: *const std::ffi::c_void, handle: isize) -> i32);

/// LCMAP_SORTKEY, SORT_DIGITSASNUMBERS and NORM_IGNORECASE.
const FLAGS: u32 = 0x400 | 8 | 1;
/// Below this many, starting threads costs more than it saves.
const MANY: usize = 20_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum By {
    #[default]
    Name,
    Modified,
    Kind,
    Size,
    /// The folder a file in the bin was in.
    From,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sort {
    pub by: By,
    /// From the last to the first.
    pub down: bool,
    /// What the files are put together by, each group in that order.
    pub group: Option<By>,
}

/// Append the key of a name.
fn key(name: &[u16], out: &mut Vec<u8>) {
    let from = out.len();
    let room = name.len() * 8 + 64;
    out.resize(from + room, 0);
    let make = |len: i32, to: *mut u8, room: i32| unsafe {
        LCMapStringEx(
            PCWSTR::null(),
            FLAGS,
            name.as_ptr(),
            len,
            to,
            room,
            std::ptr::null(),
            std::ptr::null(),
            0,
        )
    };
    let len = name.len() as i32;
    let mut n = make(len, out[from..].as_mut_ptr(), room as i32);
    if n == 0 {
        // A letter may weigh more than the room it was given.
        let need = make(len, std::ptr::null_mut(), 0).max(1);
        out.resize(from + need as usize, 0);
        n = make(len, out[from..].as_mut_ptr(), need)
    }
    out.truncate(from + n.max(1) as usize - 1)
}
/// How two names stand to each other in Windows' order.
pub fn compare(a: &str, b: &str) -> Ordering {
    let of = |s: &str| {
        let mut out = vec![];
        key(&s.encode_utf16().collect::<Vec<_>>(), &mut out);
        out
    };
    of(a).cmp(&of(b))
}
fn threads(n: usize) -> usize {
    if n < MANY {
        return 1;
    }
    std::thread::available_parallelism().map_or(4, |n| n.get().min(12))
}
/// The key of every name, made in parts on several threads.
struct Keys {
    parts: Vec<(Vec<u8>, Vec<u32>)>,
    each: usize,
}
impl Keys {
    fn new(list: &Listing, threads: usize) -> Self {
        let each = list.len().div_ceil(threads).max(1);
        let part = |t: usize| {
            let range = t * each..((t + 1) * each).min(list.len());
            let mut bytes = Vec::with_capacity(range.len() * 48);
            let mut start = Vec::with_capacity(range.len() + 1);
            let mut wide = vec![];
            start.push(0);
            for i in range {
                // Folders come first, so a key begins with that.
                bytes.push(u8::from(!list.is(i, FOLDER)));
                widen(list.name(i), &mut wide);
                key(&wide, &mut bytes);
                start.push(bytes.len() as u32)
            }
            (bytes, start)
        };
        let parts = if threads == 1 {
            vec![part(0)]
        } else {
            std::thread::scope(|s| {
                let part = &part;
                let jobs: Vec<_> = (0..threads).map(|t| s.spawn(move || part(t))).collect();
                jobs.into_iter()
                    .map(|j| j.join().expect("a part of the keys"))
                    .collect()
            })
        };
        Self { parts, each }
    }
    fn get(&self, i: usize) -> &[u8] {
        let (bytes, start) = &self.parts[i / self.each];
        let i = i % self.each;
        &bytes[start[i] as usize..start[i + 1] as usize]
    }
}
/// Merge two sorted halves, from both ends at once on two threads.
fn merge<T: Copy + Send + Sync>(
    from: &[T],
    middle: usize,
    to: &mut [T],
    less: &(impl Fn(&T, &T) -> Ordering + Sync),
) {
    let (a, b) = from.split_at(middle);
    let half = to.len() / 2;
    let (low, high) = to.split_at_mut(half);
    std::thread::scope(|s| {
        s.spawn(move || {
            let (mut i, mut j) = (0, 0);
            for slot in low {
                let first =
                    j >= b.len() || (i < a.len() && less(&a[i], &b[j]) != Ordering::Greater);
                *slot = if first { a[i] } else { b[j] };
                if first {
                    i += 1
                } else {
                    j += 1
                }
            }
        });
        let (mut i, mut j) = (a.len(), b.len());
        for slot in high.iter_mut().rev() {
            let last = i == 0 || (j > 0 && less(&a[i - 1], &b[j - 1]) != Ordering::Greater);
            *slot = if last { b[j - 1] } else { a[i - 1] };
            if last {
                j -= 1
            } else {
                i -= 1
            }
        }
    })
}
fn arrange<T: Copy + Send + Sync>(
    items: &mut Vec<T>,
    threads: usize,
    less: impl Fn(&T, &T) -> Ordering + Sync,
) {
    let n = items.len();
    if threads < 2 || n < 4096 {
        return items.sort_unstable_by(&less);
    }
    let mut size = n.div_ceil(threads);
    std::thread::scope(|s| {
        for part in items.chunks_mut(size) {
            s.spawn(|| part.sort_unstable_by(&less));
        }
    });
    let mut spare = items.clone();
    while size < n {
        std::thread::scope(|s| {
            for (from, to) in items.chunks(size * 2).zip(spare.chunks_mut(size * 2)) {
                let less = &less;
                s.spawn(move || merge(from, size.min(from.len()), to, less));
            }
        });
        std::mem::swap(items, &mut spare);
        size *= 2
    }
}
/// Every entry in the order of its name, folders first.
pub fn by_name(list: &Listing) -> Vec<u32> {
    let threads = threads(list.len());
    let keys = Keys::new(list, threads);
    // The first sixteen bytes settle most pairs without a look at the key.
    let mut items: Vec<(u128, u32)> = (0..list.len())
        .map(|i| {
            let k = keys.get(i);
            let mut head = [0; 16];
            let n = k.len().min(16);
            head[..n].copy_from_slice(&k[..n]);
            (u128::from_be_bytes(head), i as u32)
        })
        .collect();
    arrange(&mut items, threads, |a, b| {
        a.0.cmp(&b.0)
            .then_with(|| keys.get(a.1 as usize).cmp(keys.get(b.1 as usize)))
            // Names that differ in capitals only need a settled order too.
            .then_with(|| list.name(a.1 as usize).cmp(list.name(b.1 as usize)))
            // And so do files of one name that a search found in two folders.
            .then_with(|| list.way(a.1 as usize).cmp(list.way(b.1 as usize)))
    });
    items.into_iter().map(|i| i.1).collect()
}
/// The place of the folder each file in the bin was in, among all of them.
fn origins(list: &Listing) -> Vec<u32> {
    let mut all: Vec<(Vec<u8>, usize)> = (0..list.len())
        .map(|i| {
            let mut of = vec![];
            let folder = list.was_in(i).map(|f| f.to_string_lossy().into_owned());
            let wide: Vec<u16> = folder.unwrap_or_default().encode_utf16().collect();
            key(&wide, &mut of);
            (of, i)
        })
        .collect();
    all.sort_unstable();
    let mut places = vec![0; all.len()];
    let mut place = 0;
    for (at, (of, i)) in all.iter().enumerate() {
        place += u32::from(at > 0 && all[at - 1].0 != *of);
        places[*i] = place
    }
    places
}
/// The entries as a column wants them. `names` is their order by name, which
/// settles what is equal. `kinds` is the place of each extension's words
/// among all of them. Folders stay first in both directions.
pub fn arranged(list: &Listing, names: &[u32], sort: Sort, kinds: &[u32]) -> Vec<u32> {
    let folders = names
        .iter()
        .position(|i| !list.is(*i as usize, FOLDER))
        .unwrap_or(names.len());
    if sort.by == By::Name {
        let mut order = names.to_vec();
        if sort.down {
            order[..folders].reverse();
            order[folders..].reverse()
        }
        return order;
    }
    let folders_of = if sort.by == By::From {
        origins(list)
    } else {
        vec![]
    };
    let value = |i: usize| match sort.by {
        By::Name => 0,
        By::From => folders_of.get(i).copied().unwrap_or(0) as u64,
        By::Modified => list.time(i) as u64,
        By::Kind => kinds.get(list.kind(i) as usize).copied().unwrap_or(0) as u64,
        By::Size => list.size(i),
    };
    let mut order = Vec::with_capacity(names.len());
    for part in [&names[..folders], &names[folders..]] {
        let mut items: Vec<(u64, u32)> = part
            .iter()
            .enumerate()
            .map(|(rank, &i)| {
                let v = value(i as usize);
                (if sort.down { !v } else { v }, rank as u32)
            })
            .collect();
        arrange(&mut items, threads(part.len()), |a, b| a.cmp(b));
        order.extend(items.into_iter().map(|(_, rank)| part[rank as usize]))
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Shell::StrCmpLogicalW;

    fn names(list: &Listing, order: &[u32]) -> Vec<String> {
        order
            .iter()
            .map(|i| list.shown(*i as usize).into())
            .collect()
    }
    #[test]
    fn names_stand_as_explorer_has_them() {
        let parts = [
            "a", "B", "b", "file", "File", "-", "_", " ", ".", "(", ")", "1", "01", "001", "2",
            "10", "100", "9", "é", "É", "e", "日本", "ß", "ss", "'", "#", "~", "!", "+", "&", "[",
            "]", "{", ",", ";", "@", "=", "^", "$", "%", "x", "Z", "ñ", "n", "0", "–",
        ];
        let mut seed = 77u64;
        let mut roll = |n: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        let made: Vec<String> = (0..24_000)
            .map(|_| (0..1 + roll(6)).map(|_| parts[roll(parts.len())]).collect())
            .collect();
        let list = Listing::sample(made.iter().map(|n| (n.as_str(), 0, 0, 0)));
        // Enough of them for several threads.
        let order = by_name(&list);
        assert_eq!(order.len(), made.len());
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        for pair in names(&list, &order).windows(2) {
            let (a, b) = (wide(&pair[0]), wide(&pair[1]));
            let by_shell = unsafe { StrCmpLogicalW(PCWSTR(a.as_ptr()), PCWSTR(b.as_ptr())) };
            assert!(by_shell <= 0, "{:?} before {:?}", pair[0], pair[1])
        }
        assert_eq!(compare("file 2", "File 10"), Ordering::Less)
    }
    #[test]
    fn folders_stay_first_and_equal_rows_keep_their_names_order() {
        let list = Listing::sample([
            ("b.txt", 5, 30, 0),
            ("Zoo", 0, 10, 0x10),
            ("a 10.txt", 5, 20, 0),
            ("a 2.png", 9, 20, 0),
            ("Attic", 0, 40, 0x10),
        ]);
        let by = by_name(&list);
        assert_eq!(
            names(&list, &by),
            ["Attic", "Zoo", "a 2.png", "a 10.txt", "b.txt"]
        );
        let kinds: Vec<u32> = (0..list.kinds() as u16)
            .map(|k| u32::from(list.extension(k) == "txt"))
            .collect();
        let sorted = |by_, down| {
            let sort = Sort {
                by: by_,
                down,
                group: None,
            };
            names(&list, &arranged(&list, &by, sort, &kinds))
        };
        assert_eq!(
            sorted(By::Name, true),
            ["Zoo", "Attic", "b.txt", "a 10.txt", "a 2.png"]
        );
        assert_eq!(
            sorted(By::Modified, false),
            ["Zoo", "Attic", "a 2.png", "a 10.txt", "b.txt"]
        );
        assert_eq!(
            sorted(By::Size, true),
            ["Attic", "Zoo", "a 2.png", "a 10.txt", "b.txt"]
        );
        assert_eq!(
            sorted(By::Kind, false),
            ["Attic", "Zoo", "a 2.png", "a 10.txt", "b.txt"]
        )
    }
}
