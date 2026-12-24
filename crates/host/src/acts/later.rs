//! What Ask knows and Sable has no hands for yet. Whoever brings them puts
//! them in here. Until then it says so and changes nothing.
use super::{asks, not, work::Worked};

pub fn yet(what: &str) -> Worked {
    not(&format!("Sable can’t {what} yet")).into()
}
/// What there is no act for, in the person's own words.
pub fn cannot(wish: &str) -> Worked {
    match asks::cut(wish, 60) {
        wish if wish.is_empty() => yet("do that"),
        wish => yet(&format!("do “{wish}”")),
    }
}
