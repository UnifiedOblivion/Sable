//! What to do with an item that was cut, from what is found on the disk.
//!
//! These are the tables of section 9 of the rules, and nothing else: no call
//! is made here. What a table does not name is left as it is and told.

/// The file under the temporary name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Temp {
    None,
    /// Recorded as safe, and ID, size and time are those of the record.
    Whole,
    /// No record, or another file than the record says.
    Half,
}
/// The source at its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Same,
    /// The same file by ID, written to since.
    Newer,
    /// Not there, or another file under its name.
    Gone,
}
/// What stands at the final name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Final {
    Free,
    /// The file this job put or is putting there.
    Ours,
    /// The one that is to give way.
    Old,
    Other,
}
/// What was on record before the cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Known {
    /// A move: the source goes when the copy is proven.
    pub carry: bool,
    /// "The old file goes to the bin", or "is set aside". From there the only
    /// way is forward.
    pub forward: bool,
    pub cancelled: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Remove what is there of the temporary file, and copy again.
    Copy,
    /// The temporary file gets the final name.
    Name,
    /// The old file goes first, then the new one gets the name.
    OldThenName,
    /// The final file is proven again, then the source is removed.
    ProveThenRemove,
    /// It is where it belongs. The source has changed since, so it stays.
    Keep,
    Done,
    /// Somebody else has the name: ask.
    Ask,
    /// The temporary file goes, and nothing else. The source is there.
    TakeBack,
    /// Half a file, and no source to copy again. It keeps its name.
    LeaveHalf,
    /// Found nowhere. Nothing is touched.
    Lost,
    /// Found twice where there are no IDs. Nothing is touched.
    Unclear,
}

/// A copy, or a move to another drive.
pub fn new_file(known: Known, temp: Temp, source: Source, at: Final) -> Step {
    let back = known.cancelled && !known.forward;
    match (at, temp, source) {
        (Final::Ours, _, Source::Same) if known.carry => Step::ProveThenRemove,
        (Final::Ours, _, Source::Newer) if known.carry => Step::Keep,
        (Final::Ours, _, _) => Step::Done,
        // Taken back only while the source is there. Without it, this is the
        // one copy there is.
        (_, Temp::Whole, Source::Same | Source::Newer) if back => Step::TakeBack,
        (Final::Free, Temp::Whole, _) => Step::Name,
        (Final::Old, Temp::Whole, _) => Step::OldThenName,
        (Final::Other, Temp::Whole, _) => Step::Ask,
        (_, Temp::Half, Source::Gone) => Step::LeaveHalf,
        (_, Temp::None, Source::Gone) => Step::Lost,
        (_, Temp::Half | Temp::None, _) if back => Step::TakeBack,
        (_, Temp::Half | Temp::None, _) => Step::Copy,
    }
}

/// Where a file is that gets another name on the same drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    /// At the old name.
    From,
    /// Under the parked name.
    Parked,
    To,
    Nowhere,
    /// Without IDs: size, time and hash fit more than one name.
    Twice,
}
/// A rename, or a move on the same drive. `at` is only asked about while the
/// file is not there itself.
pub fn rename(known: Known, is: Where, at: Final) -> Step {
    match (is, at) {
        (Where::To, _) => Step::Done,
        (Where::Nowhere, _) => Step::Lost,
        (Where::Twice, _) => Step::Unclear,
        // A parked file goes on, whatever was said: that is no name to keep.
        (Where::From, _) if known.cancelled && !known.forward => Step::TakeBack,
        (_, Final::Free | Final::Ours) => Step::Name,
        (_, Final::Old) => Step::OldThenName,
        (_, Final::Other) => Step::Ask,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const TEMPS: [Temp; 3] = [Temp::None, Temp::Whole, Temp::Half];
    const SOURCES: [Source; 3] = [Source::Same, Source::Newer, Source::Gone];
    const FINALS: [Final; 4] = [Final::Free, Final::Ours, Final::Old, Final::Other];
    fn all_known() -> impl Iterator<Item = Known> {
        (0..8).map(|n| Known {
            carry: n & 1 != 0,
            forward: n & 2 != 0,
            cancelled: n & 4 != 0,
        })
    }
    /// Every line of the table in the rules, as it stands there.
    #[test]
    fn the_table_for_new_files() {
        let copy = Known {
            carry: false,
            forward: false,
            cancelled: false,
        };
        let carry = Known {
            carry: true,
            ..copy
        };
        for k in [copy, carry] {
            for s in [Source::Same, Source::Newer] {
                assert_eq!(new_file(k, Temp::Half, s, Final::Free), Step::Copy);
            }
            assert_eq!(
                new_file(k, Temp::Half, Source::Gone, Final::Free),
                Step::LeaveHalf
            );
            for s in SOURCES {
                assert_eq!(new_file(k, Temp::Whole, s, Final::Free), Step::Name);
                assert_eq!(new_file(k, Temp::Whole, s, Final::Other), Step::Ask);
                assert_eq!(new_file(k, Temp::Whole, s, Final::Old), Step::OldThenName);
            }
        }
        for s in SOURCES {
            assert_eq!(new_file(copy, Temp::None, s, Final::Ours), Step::Done);
        }
        assert_eq!(
            new_file(carry, Temp::None, Source::Same, Final::Ours),
            Step::ProveThenRemove
        );
        assert_eq!(
            new_file(carry, Temp::None, Source::Gone, Final::Ours),
            Step::Done
        );
    }
    /// Whatever is found, no step removes the last copy there is.
    #[test]
    fn no_step_removes_the_only_copy() {
        let mut seen = 0;
        for known in all_known() {
            for temp in TEMPS {
                for source in SOURCES {
                    for at in FINALS {
                        let step = new_file(known, temp, source, at);
                        let case = format!("{known:?} {temp:?} {source:?} {at:?}: {step:?}");
                        seen += 1;
                        // The temporary file goes only while its source is there.
                        if matches!(step, Step::Copy | Step::TakeBack) {
                            assert_ne!(source, Source::Gone, "{case}");
                        }
                        // The source goes only while ours is at the final
                        // name, and only unchanged.
                        if step == Step::ProveThenRemove {
                            assert!(
                                known.carry && at == Final::Ours && source == Source::Same,
                                "{case}"
                            );
                        }
                        // Nothing is put over anything.
                        if step == Step::Name {
                            assert_eq!((at, temp), (Final::Free, Temp::Whole), "{case}");
                        }
                        if step == Step::OldThenName {
                            assert_eq!((at, temp), (Final::Old, Temp::Whole), "{case}");
                        }
                        // Once the old file is on its way out, nothing goes back.
                        if known.forward {
                            assert_ne!(step, Step::TakeBack, "{case}");
                        }
                        // Half a file is never called one.
                        if temp == Temp::Half && at != Final::Ours {
                            assert!(
                                !matches!(step, Step::Name | Step::OldThenName | Step::Done),
                                "{case}"
                            );
                        }
                    }
                }
            }
        }
        assert_eq!(seen, 8 * 3 * 3 * 4);
    }
    #[test]
    fn the_table_for_renames() {
        for known in all_known() {
            for at in FINALS {
                assert_eq!(rename(known, Where::To, at), Step::Done);
                assert_eq!(rename(known, Where::Nowhere, at), Step::Lost);
                assert_eq!(rename(known, Where::Twice, at), Step::Unclear);
                // A parked file always goes on.
                let parked = rename(known, Where::Parked, at);
                assert!(matches!(parked, Step::Name | Step::OldThenName | Step::Ask));
                let step = rename(known, Where::From, at);
                assert_eq!(step == Step::TakeBack, known.cancelled && !known.forward);
                if step == Step::Name {
                    assert_ne!(at, Final::Other);
                    assert_ne!(at, Final::Old);
                }
            }
        }
    }
}
