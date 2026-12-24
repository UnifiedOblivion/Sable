//! What Ask knows and Sable has no hands for yet: the music in a player.
//! Whoever brings them puts them in here. Until then it says so and changes
//! nothing.
use super::{
    asks, not,
    work::{Here, Not, Worked},
};
use voice::{
    acts::{Act, Music, Offer, Outcome, Then},
    apps::Among,
};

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
/// Something by its name, in a player. Its own search is as near as it gets.
pub fn music(here: &Here, act: &Act) -> Result<Worked, Not> {
    let Act::Music { player, what, then } = act else {
        return Ok(yet("do that"));
    };
    let mut no = yet(match (then, what) {
        (Then::AddTo(_), _) => "add songs to a playlist",
        (Then::Show, _) => "search inside a media player",
        (Then::Play, Music::This) => "play that",
        (Then::Play, _) => "play a song by name",
    });
    let Some(said) = player else { return Ok(no) };
    let (name, app) = here.app(said, Among::Installed)?;
    let there = !app.windows.is_empty();
    if let Outcome::Not { offer, .. } = &mut no.outcome {
        *offer = Some(Offer {
            label: format!("{} {name}", if there { "Show" } else { "Open" }),
            act: Box::new(Act::Open { app: name.clone() }),
        })
    }
    no.app = Some(name);
    Ok(no)
}
