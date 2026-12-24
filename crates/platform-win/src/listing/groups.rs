//! Files of a folder put together by their type, their date or their size. A
//! file's group follows from the file alone, so only what tells the groups
//! apart is kept, and nothing for each file.
use super::*;
use std::{collections::HashMap, sync::Arc};
use windows::{
    core::PCWSTR,
    Win32::Globalization::{GetLocaleInfoEx, LOCALE_IFIRSTDAYOFWEEK},
};

/// When the files of a group were written. A day belongs to the first of them
/// it fits: yesterday is not also in this month.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Age {
    /// The clock of a camera was wrong, or that of this PC is.
    Ahead,
    Today,
    Yesterday,
    ThisWeek,
    LastWeek,
    ThisMonth,
    LastMonth,
    ThisYear,
    Year(i32),
    /// No date is known.
    Never,
}
/// What the files of a group have in common.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Head {
    /// Type and size say nothing about a folder, so all of them stand first.
    Folders,
    /// Windows' words for a type.
    Kind(Arc<str>),
    Age(Age),
    /// So many of [`SIZES`] are not larger than these files.
    Size(usize),
}
/// The least size in each group, in bytes. What is below the first is empty.
pub const SIZES: [u64; 6] = [1, 100 << 10, 1 << 20, 10 << 20, 100 << 20, 1 << 30];

#[derive(Debug)]
pub struct Groups {
    by: By,
    /// The day they were made on, in days since 1601. Another day makes others.
    pub day: i64,
    /// Every group there may be, from the first to the last.
    pub heads: Vec<Head>,
    /// For dates and sizes: where each group but the last begins, from the
    /// most down.
    least: Vec<i64>,
    /// For types: the group of each ending.
    kinds: Vec<u32>,
    /// From the least to the most.
    turned: bool,
}
/// The day a week begins with here, in days after Monday.
fn first_day() -> i64 {
    let mut text = [0u16; 4];
    unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_IFIRSTDAYOFWEEK, Some(&mut text)) };
    let day = char::from_u32(text[0].into()).and_then(|c| c.to_digit(10));
    day.map_or(0, i64::from)
}
impl Groups {
    /// The groups a folder is to have. `words` is what each of its endings is
    /// called. None where the files are not to be put together, or by
    /// something that makes no groups.
    pub fn new(list: &Listing, sort: Sort, words: &[Arc<str>], today: Moment) -> Option<Self> {
        Self::with(list, sort, words, today, first_day())
    }
    fn with(
        list: &Listing,
        sort: Sort,
        words: &[Arc<str>],
        today: Moment,
        week: i64,
    ) -> Option<Self> {
        let by = sort.group?;
        let mut groups = Self {
            by,
            day: today.days,
            heads: vec![],
            least: vec![],
            kinds: vec![],
            turned: false,
        };
        // The groups go the way their files go. Those that are sorted by
        // something else begin with the newest, or the largest.
        let down = (sort.by == by).then_some(sort.down);
        match by {
            By::Kind => groups.by_kind(words, down == Some(true)),
            By::Modified => {
                groups.by_age(list, today, week);
                groups.turned = down == Some(false)
            }
            By::Size => {
                groups.least = SIZES.iter().rev().map(|s| *s as i64).collect();
                groups.heads = (0..=SIZES.len()).rev().map(Head::Size).collect();
                groups.turned = down == Some(false)
            }
            By::Name | By::From => return None,
        }
        if groups.turned {
            groups.heads.reverse()
        }
        if by != By::Modified {
            groups.heads.insert(0, Head::Folders)
        }
        Some(groups)
    }
    fn by_kind(&mut self, words: &[Arc<str>], down: bool) {
        let mut all: Vec<&Arc<str>> = words.iter().collect();
        all.sort_by(|a, b| compare(a, b).then_with(|| a.cmp(b)));
        // Two endings with the same words are one type to a person.
        all.dedup();
        if down {
            all.reverse()
        }
        // Behind the folders.
        let places: HashMap<&Arc<str>, u32> = all.iter().copied().zip(1..).collect();
        self.kinds = words.iter().map(|w| places[w]).collect();
        self.heads = all.into_iter().cloned().map(Head::Kind).collect()
    }
    fn by_age(&mut self, list: &Listing, today: Moment, week: i64) {
        let day = today.days;
        // The first day Windows counts from was a Monday.
        let week = day - (day - week).rem_euclid(7);
        let (year, month) = (today.year, today.month);
        let before = match month {
            1 => (year - 1, 12),
            _ => (year, month - 1),
        };
        let mut begins = vec![
            (Age::Ahead, day + 1),
            (Age::Today, day),
            (Age::Yesterday, day - 1),
            (Age::ThisWeek, week),
            (Age::LastWeek, week - 7),
            (Age::ThisMonth, Moment::day_of(year, month, 1)),
            (Age::LastMonth, Moment::day_of(before.0, before.1, 1)),
            (Age::ThisYear, Moment::day_of(year, 1, 1)),
        ];
        let known = (0..list.len()).map(|i| list.time(i)).filter(|t| *t > 0);
        let oldest = known.min().map_or(year, |t| Moment::of(t).year);
        let years = (oldest..year).rev();
        begins.extend(years.map(|y| (Age::Year(y), Moment::day_of(y, 1, 1))));
        // What an earlier one of them takes in whole is no group.
        let mut from = i64::MAX;
        begins.retain(|(_, begin)| {
            let own = *begin < from;
            from = from.min(*begin);
            own
        });
        self.heads = begins.iter().map(|b| Head::Age(b.0)).collect();
        self.heads.push(Head::Age(Age::Never));
        // The very first of them begins with the first moment there is.
        self.least = begins.iter().map(|b| Moment::began(b.1).max(1)).collect()
    }
    /// The place of a file's group in [`Self::heads`].
    pub fn of(&self, list: &Listing, i: usize) -> usize {
        let value = match self.by {
            By::Modified => list.time(i),
            _ if list.is(i, FOLDER) => return 0,
            By::Size => list.size(i) as i64,
            _ => {
                return self
                    .kinds
                    .get(list.kind(i) as usize)
                    .map_or(0, |k| *k as usize)
            }
        };
        let down = self.least.partition_point(|least| value < *least);
        let place = match self.turned {
            true => self.least.len() - down,
            false => down,
        };
        place + usize::from(self.by != By::Modified)
    }
    /// Files that are in order, put together. In each group they keep the
    /// order they had.
    pub fn arrange(&self, list: &Listing, order: &[u32]) -> Vec<u32> {
        let of = |i: &u32| self.of(list, *i as usize) as u32;
        let of: Vec<u32> = order.iter().map(of).collect();
        let mut from = vec![0; self.heads.len() + 1];
        of.iter().for_each(|g| from[*g as usize + 1] += 1);
        for g in 1..from.len() {
            from[g] += from[g - 1]
        }
        let mut all = vec![0; order.len()];
        for (i, g) in order.iter().zip(of) {
            let to: &mut usize = &mut from[g as usize];
            all[*to] = *i;
            *to += 1
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(by: By, sorted: By, down: bool) -> Sort {
        Sort {
            by: sorted,
            down,
            group: Some(by),
        }
    }
    /// The files by their groups, without those that have none.
    fn grouped(list: &Listing, groups: &Groups, order: &[u32]) -> Vec<(Head, Vec<String>)> {
        let mut all: Vec<(Head, Vec<String>)> = vec![];
        for i in groups.arrange(list, order) {
            let head = groups.heads[groups.of(list, i as usize)].clone();
            let name = list.shown(i as usize).into_owned();
            match all.last_mut().filter(|a| a.0 == head) {
                Some(last) => last.1.push(name),
                None => all.push((head, vec![name])),
            }
        }
        all
    }
    fn names(all: &[(Head, Vec<String>)]) -> Vec<&str> {
        all.iter().flat_map(|g| &g.1).map(String::as_str).collect()
    }
    /// Noon of a day, as Windows counts.
    fn noon(year: i32, month: u8, day: u8) -> i64 {
        Moment::began(Moment::day_of(year, month, day)) + 12 * 3600 * 10_000_000
    }

    #[test]
    fn a_day_belongs_to_the_nearest_age_it_fits() {
        // A Thursday.
        let today = Moment::of(noon(2026, 12, 24));
        let on = [
            ("ahead", (2026, 12, 25), Age::Ahead),
            ("today", (2026, 12, 24), Age::Today),
            ("yesterday", (2026, 12, 23), Age::Yesterday),
            ("tuesday", (2026, 12, 22), Age::ThisWeek),
            ("monday", (2026, 12, 21), Age::ThisWeek),
            ("sunday", (2026, 12, 20), Age::LastWeek),
            ("last monday", (2026, 12, 14), Age::LastWeek),
            ("the 13th", (2026, 12, 13), Age::ThisMonth),
            ("the 1st", (2026, 12, 1), Age::ThisMonth),
            ("november", (2026, 11, 30), Age::LastMonth),
            ("october", (2026, 10, 31), Age::ThisYear),
            ("new year", (2026, 1, 1), Age::ThisYear),
            ("last year", (2025, 12, 31), Age::Year(2025)),
            ("long ago", (1999, 5, 5), Age::Year(1999)),
        ];
        let mut files: Vec<(&str, u64, i64, u32)> = on
            .iter()
            .map(|(name, (y, m, d), _)| (*name, 1, noon(*y, *m, *d), 0))
            .collect();
        files.push(("no date", 1, 0, 0));
        let list = Listing::sample(files);
        let sort = group(By::Modified, By::Name, false);
        let groups = Groups::with(&list, sort, &[], today, 0).unwrap();
        for (i, (name, _, age)) in on.iter().enumerate() {
            let at = groups.of(&list, i);
            assert_eq!(groups.heads[at], Head::Age(*age), "{name}")
        }
        assert_eq!(groups.heads[groups.of(&list, 14)], Head::Age(Age::Never));
        // The newest first, and the other way round where dates go that way.
        let by = by_name(&list);
        let down = grouped(&list, &groups, &by);
        assert_eq!(names(&down)[..3], ["ahead", "today", "yesterday"]);
        let up = group(By::Modified, By::Modified, false);
        let groups = Groups::with(&list, up, &[], today, 0).unwrap();
        let up = grouped(&list, &groups, &arranged(&list, &by, up, &[]));
        assert_eq!(names(&up)[..3], ["no date", "long ago", "last year"]);
        let heads = |all: Vec<(Head, Vec<String>)>| all.into_iter().map(|g| g.0);
        assert!(heads(up).eq(heads(down).rev()));
        // Where the week begins with a Sunday, that one is in this week.
        let groups = Groups::with(&list, sort, &[], today, 6).unwrap();
        assert_eq!(groups.heads[groups.of(&list, 5)], Head::Age(Age::ThisWeek))
    }
    #[test]
    fn an_age_that_another_takes_in_whole_is_none() {
        // The third, a Sunday: last week began in the month before that.
        let today = Moment::of(noon(2027, 1, 3));
        let list = Listing::sample([
            ("a", 1, noon(2026, 12, 28), 0),
            ("b", 1, noon(2026, 12, 21), 0),
            ("c", 1, noon(2026, 12, 20), 0),
            ("d", 1, noon(2026, 11, 30), 0),
        ]);
        let sort = group(By::Modified, By::Name, false);
        let groups = Groups::with(&list, sort, &[], today, 0).unwrap();
        let of = |i| groups.heads[groups.of(&list, i)].clone();
        assert_eq!(of(0), Head::Age(Age::ThisWeek));
        assert_eq!(of(1), Head::Age(Age::LastWeek));
        assert_eq!(of(2), Head::Age(Age::LastMonth));
        assert_eq!(of(3), Head::Age(Age::Year(2026)));
        for gone in [Age::ThisMonth, Age::ThisYear] {
            assert!(!groups.heads.contains(&Head::Age(gone)))
        }
    }
    #[test]
    fn folders_stand_before_the_types_and_the_sizes() {
        let list = Listing::sample([
            ("b.txt", 5, 0, 0),
            ("a.log", 0, 0, 0),
            ("x", 0, 0, 0x10),
            ("c.PNG", 200 << 10, 0, 0),
            ("d.txt", 1 << 40, 0, 0),
            ("e.png", 100 << 10, 0, 0),
        ]);
        let word = |k: u16| match list.extension(k) {
            "png" => "PNG File".into(),
            _ => "Text".into(),
        };
        let words: Vec<Arc<str>> = (0..list.kinds() as u16).map(word).collect();
        let by = by_name(&list);
        let today = Moment::now();
        let of = |sort: Sort| {
            let groups = Groups::with(&list, sort, &words, today, 0).unwrap();
            let order = arranged(
                &list,
                &by,
                Sort {
                    by: By::Name,
                    ..sort
                },
                &[],
            );
            grouped(&list, &groups, &order)
        };
        let kinds = of(group(By::Kind, By::Size, true));
        assert_eq!(
            names(&kinds),
            ["x", "e.png", "c.PNG", "d.txt", "b.txt", "a.log"]
        );
        let heads: Vec<_> = kinds.iter().map(|g| g.0.clone()).collect();
        let kind = |w: &str| Head::Kind(w.into());
        assert_eq!(heads, [Head::Folders, kind("PNG File"), kind("Text")]);
        let turned = of(group(By::Kind, By::Kind, true));
        assert_eq!(turned[1].0, kind("Text"));
        // The largest first, unless the smallest files are to be.
        let sizes = of(group(By::Size, By::Name, false));
        assert_eq!(
            names(&sizes),
            ["x", "d.txt", "c.PNG", "e.png", "b.txt", "a.log"]
        );
        let heads: Vec<_> = sizes.iter().map(|g| g.0.clone()).collect();
        let size = Head::Size;
        assert_eq!(heads, [Head::Folders, size(6), size(2), size(1), size(0)]);
        let turned = of(group(By::Size, By::Size, false));
        assert_eq!(names(&turned)[..2], ["x", "a.log"]);
        // A name and a place make no groups.
        assert!(Groups::new(&list, group(By::Name, By::Name, false), &[], today).is_none());
        assert!(Groups::new(&list, Sort::default(), &[], today).is_none())
    }
}
