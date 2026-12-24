//! What Ask knows and Sable has no hands for yet. Whoever brings them puts
//! them in here: the windows' places, the controls inside an app, and the
//! music in a player. Until then each says so and changes nothing.
use super::{
    not,
    work::{Here, Not, Worked},
};
use voice::{
    acts::{Act, Music, Offer, Outcome, Place, Then},
    apps::Among,
};

pub fn yet(what: &str) -> Worked {
    not(&format!("Sable can’t {what} yet")).into()
}
/// To a half, to the other display, on top of the others. `places::place` of
/// the hands does this, with the spot it had as the way back.
pub fn place(_here: &Here, _app: Option<&str>, to: Place) -> Result<Worked, Not> {
    Ok(yet(match to {
        Place::OnTop | Place::NotOnTop => "keep a window on top",
        _ => "move windows",
    }))
}
/// Reading a window and working its controls. A control that cannot be taken
/// back is answered with a `Confirm`.
pub fn hands(_here: &Here, act: &Act) -> Worked {
    yet(match act {
        Act::Look { .. } => "read what is in a window",
        _ => "work inside a window",
    })
}
/// Something by its name, in a player. Its own search is as near as it gets.
pub fn music(here: &Here, act: &Act) -> Result<Worked, Not> {
    let Act::Music { player, what, then } = act else {
        return Ok(yet("do that"));
    };
    let mut no = yet(match (then, what) {
        (Then::AddTo(_), _) => "add songs to a playlist",
        (Then::Show, _) => "look something up in a player",
        (Then::Play, Music::This) => "play that",
        (Then::Play, _) => "play something by its name",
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
