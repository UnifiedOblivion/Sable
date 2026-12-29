//! A filter is read once for a listing. Its words and conditions are shared
//! by the hands that go through it, including names changed since it was read.
use super::{hides_plain, small, Word};
use platform_win::listing::{Listing, Moment, FOLDER};
use std::ops::{Bound, RangeBounds};

pub(super) struct Query {
    words: Vec<Word>,
    conditions: Vec<Condition>,
    pub(super) plain: bool,
}

impl Query {
    pub(super) fn new(filter: &str) -> Self {
        let mut words = vec![];
        let mut conditions = vec![];
        for term in filter.split_whitespace() {
            match Condition::parse(term) {
                Some(condition) => conditions.push(condition),
                None => words.push(Word::new(term)),
            }
        }
        let plain = words.iter().all(|w| w.text.is_ascii() && !w.pattern);
        Self {
            words,
            conditions,
            plain,
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.words.is_empty() && self.conditions.is_empty()
    }

    pub(super) fn accepts(
        &self,
        list: &Listing,
        i: usize,
        given: Option<&str>,
        letters: &mut Vec<char>,
    ) -> bool {
        if !self.conditions.iter().all(|c| c.accepts(list, i, given)) {
            return false;
        }
        if self.words.is_empty() {
            return true;
        }
        let name = given.map_or_else(|| list.name(i), str::as_bytes);
        if self.plain && !hides_plain(name) || name.is_ascii() {
            // Most names are compared where they lie.
            self.words.iter().all(|w| w.is_in_plain(name))
        } else {
            letters.clear();
            letters.extend(small(&String::from_utf8_lossy(name)));
            self.words.iter().all(|w| w.is_in(letters))
        }
    }
}

type Limits<T> = (Bound<T>, Bound<T>);

enum Condition {
    Folder(bool),
    Extensions(Vec<String>),
    Size(Limits<u64>),
    Modified(Limits<i64>),
}

impl Condition {
    fn parse(term: &str) -> Option<Self> {
        let (key, value) = term.split_once(':')?;
        if key.eq_ignore_ascii_case("kind") {
            return match value {
                v if v.eq_ignore_ascii_case("file") => Some(Self::Folder(false)),
                v if v.eq_ignore_ascii_case("folder") => Some(Self::Folder(true)),
                _ => None,
            };
        }
        if key.eq_ignore_ascii_case("ext") {
            let mut extensions = vec![];
            for ext in value.split(',') {
                if ext.is_empty()
                    || ext.contains(['.', ':', '/', '\\', '*', '?', '<', '>', '|', '"'])
                {
                    return None;
                }
                extensions.push(small(ext).collect());
            }
            return Some(Self::Extensions(extensions));
        }
        if key.eq_ignore_ascii_case("size") {
            return limits(value, |text| {
                let n = bytes(text)?;
                Some((n, n))
            })
            .map(Self::Size);
        }
        if key.eq_ignore_ascii_case("modified") {
            return limits(value, day).map(Self::Modified);
        }
        None
    }

    fn accepts(&self, list: &Listing, i: usize, given: Option<&str>) -> bool {
        match self {
            Self::Folder(folder) => list.is(i, FOLDER) == *folder,
            Self::Size(range) => !list.is(i, FOLDER) && range.contains(&list.size(i)),
            Self::Modified(range) => {
                let time = list.time(i);
                // Windows leaves the time at zero when it isn't known.
                time > 0 && range.contains(&time)
            }
            Self::Extensions(extensions) => {
                if list.is(i, FOLDER) {
                    return false;
                }
                let ext = match (given, list.kind(i)) {
                    (None, kind) if kind != 0 => list.extension(kind),
                    // A new name has no kind yet. The listing also limits
                    // how many different extensions it keeps.
                    _ => {
                        let name = given.map_or_else(|| list.name(i), str::as_bytes);
                        let Some(dot) = name.iter().rposition(|b| *b == b'.') else {
                            return false;
                        };
                        std::str::from_utf8(&name[dot + 1..]).unwrap_or_default()
                    }
                };
                if ext.is_ascii() {
                    extensions.iter().any(|e| ext.eq_ignore_ascii_case(e))
                } else {
                    extensions.iter().any(|e| small(ext).eq(e.chars()))
                }
            }
        }
    }
}

/// Compare with a whole value. For a date that runs from the first tick
/// of local midnight to the last tick before the next one.
fn limits<T>(value: &str, span: impl FnOnce(&str) -> Option<(T, T)>) -> Option<Limits<T>> {
    use Bound::{Excluded, Included, Unbounded};
    let (op, number) = value.split_at(value.find(|c: char| c.is_ascii_digit())?);
    let (first, last) = span(number)?;
    Some(match op {
        "<" => (Unbounded, Excluded(first)),
        "<=" => (Unbounded, Included(last)),
        "=" => (Included(first), Included(last)),
        ">=" => (Included(first), Unbounded),
        ">" => (Excluded(last), Unbounded),
        _ => return None,
    })
}

fn bytes(text: &str) -> Option<u64> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let (number, unit) = text.split_at(digits);
    let scale = match unit.to_ascii_lowercase().as_str() {
        "" | "b" => 1,
        "kb" => 1_000,
        "mb" => 1_000_000,
        "gb" => 1_000_000_000,
        "tb" => 1_000_000_000_000,
        "kib" => 1 << 10,
        "mib" => 1 << 20,
        "gib" => 1 << 30,
        "tib" => 1 << 40,
        _ => return None,
    };
    number.parse::<u64>().ok()?.checked_mul(scale)
}

fn day(text: &str) -> Option<(i64, i64)> {
    let (year, rest) = text.split_once('-')?;
    let (month, day) = rest.split_once('-')?;
    if (year.len(), month.len(), day.len()) != (4, 2, 2)
        || ![year, month, day]
            .iter()
            .all(|s| s.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let year: i32 = year.parse().ok()?;
    let month: u8 = month.parse().ok()?;
    let day: u8 = day.parse().ok()?;
    if year < 1601 || !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    let days = Moment::day_of(year, month, day);
    let next_month = Moment::day_of(year + i32::from(month == 12), month % 12 + 1, 1);
    if days >= next_month {
        return None;
    }
    Some((Moment::began(days), Moment::began(days + 1) - 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::{can_narrow, matches, tests::loaded, Called, Choices, Folder, Sort};

    #[test]
    fn search_combines_names_patterns_and_file_properties() {
        let list = Listing::sample_below([
            ("", "Übung 1.JPG", 10_000_000, 0, 0),
            ("Photos", "Übung 2.png", 10_000_001, 0, 0),
            ("Photos", "Übung 3.JPG", 1 << 30, 0, 0),
            ("Photos", "Übung 4.JPG", (1 << 30) + 1, 0, 0),
            ("Photos", "Übung 5.png", 0, 0, 0x10),
            ("Photos", "Übung 6.ΟΣ", 0, 0, 0),
        ]);
        assert_eq!(
            matches(
                &list,
                "ÜB *?.* EXT:jpg,PnG kind:file size:>10MB size:<=1GiB"
            ),
            [false, true, true, false, false, false]
        );
        assert_eq!(
            matches(&list, "kind:Folder"),
            [false, false, false, false, true, false]
        );
        assert_eq!(
            matches(&list, "size:<1B ext:ος"),
            [false, false, false, false, false, true]
        );
        assert_eq!(
            matches(&list, "size:>=10MiB"),
            [false, false, true, true, false, false]
        );
        assert_eq!(
            matches(&list, "ext:png"),
            [false, true, false, false, false, false]
        );
    }

    #[test]
    fn modified_uses_whole_local_days_and_skips_unknown_dates() {
        let first = Moment::began(Moment::day_of(2024, 2, 29));
        let next = Moment::began(Moment::day_of(2024, 3, 1));
        let list = Listing::sample([
            ("before", 0, first - 1, 0),
            ("midnight", 0, first, 0x10),
            ("last tick", 0, next - 1, 0),
            ("after", 0, next, 0),
            ("unknown", 0, 0, 0),
        ]);
        for query in [
            "modified:>=2024-02-29 modified:<2024-03-01",
            "modified:>2024-02-28 modified:<=2024-02-29",
            "modified:=2024-02-29",
        ] {
            assert_eq!(matches(&list, query), [false, true, true, false, false]);
        }
        assert_eq!(
            matches(&list, "modified:<2024-02-29"),
            [true, false, false, false, false]
        );
    }

    #[test]
    fn extensions_still_match_after_the_listings_type_table_fills() {
        let names: Vec<_> = (0..4100).map(|i| format!("part.{i}")).collect();
        let list = Listing::sample(names.iter().map(|name| (name.as_str(), 0, 0, 0)));
        let kept = matches(&list, "ext:4099");
        assert!(kept[4099]);
        assert_eq!(kept.iter().filter(|b| **b).count(), 1);
    }

    #[test]
    fn incomplete_invalid_and_overflowing_terms_remain_literal() {
        for term in [
            "kind:photo",
            "ext:",
            "ext:jpg,",
            "ext:*.txt",
            "size:>",
            "size:>1MBx",
            "size:>18446744073709551615GiB",
            "modified:>=2023-02-29",
            "modified:<2024-04-31",
            "modified:>=2024-00-02",
            "modified:>=2024-1-02",
            "modified:>=2024-01-0日",
        ] {
            let literal = format!("a {term} b");
            let list = Listing::sample([(literal.as_str(), 0, 0, 0), ("photo.jpg", 0, 0, 0)]);
            assert_eq!(matches(&list, term), [true, false], "{term}");
        }
    }

    #[test]
    fn typing_and_backspacing_agree_with_a_fresh_search() {
        let files = [
            ("pic.jpg", 5, 0, 0),
            ("pic.png", 50, Moment::began(Moment::day_of(2025, 1, 1)), 0),
            ("pics", 0, 0, 0x10),
        ];
        let mut f = Folder::new(loaded(&files, Sort::default()), Choices::default());
        for text in [
            "ext:jpg,png pi",
            "pic kind:folder",
            "size:<100",
            "modified:>=2024-01-01",
        ] {
            for end in (0..=text.len()).chain((0..text.len()).rev()) {
                let filter = &text[..end];
                f.set_filter(filter);
                let kept = matches(&f.list, filter);
                let expected: Vec<_> = f
                    .order
                    .iter()
                    .copied()
                    .filter(|i| kept[*i as usize])
                    .collect();
                assert_eq!(*f.rows, expected, "{filter}");
            }
        }
        assert!(can_narrow("ext:jpg p", "ext:jpg pic"));
        assert!(!can_narrow("ext", "ext:jpg"));
        assert!(!can_narrow("ext:j", "ext:jpg"));
        f.choose_all();
        f.set_filter("ext:jpg");
        f.set_filter("ext:jpg,png");
        assert_eq!(f.rows.len(), 2);
        assert_eq!(f.picked(), [0]);
    }

    #[test]
    fn a_pending_rename_changes_the_extension_but_keeps_the_size() {
        let files = [("old.txt", 17, 0, 0)];
        let mut f = Folder::new(loaded(&files, Sort::default()), Choices::default());
        f.called.insert(
            0,
            Called {
                name: "Été.JPG".into(),
                from: "old.txt".into(),
                number: 1,
                done: false,
                before: false,
            },
        );
        f.set_filter("ext:txt");
        assert!(f.rows.is_empty());
        f.set_filter("ext:jpg size:=17");
        assert_eq!(*f.rows, [0]);
        f.set_filter("ext:jpg size:=17 été");
        assert_eq!(*f.rows, [0]);
        f.set_filter("ext:jpg size:>17");
        assert!(f.rows.is_empty());
    }
}
