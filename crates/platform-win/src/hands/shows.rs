//! What a control is by its make and not by its words: whether its state
//! shows and can be put back, so that working it by mistake costs nothing.
//!
//! In a page every way to work a control is a click, `Expand` as well: in
//! Chromium it was a click on all of buttons, links, pickers and entries of a
//! menu that were asked for it (`apps::chromium_clicks_for_every_pattern`).
//! And a button of a page that says it has a menu may do something else when
//! it is clicked: the split buttons of Fluent UI, one of which sends the mail
//! in Outlook, say it of the whole and send. So a button of a page is only
//! ever pressed, whatever pattern it offers. In a program of Windows' own kind
//! `Expand` only opens.
use super::{list::Offers, Kind, Work};

/// A control without its words.
#[derive(Clone, Copy)]
pub struct Looks<'a> {
    pub kind: Kind,
    pub offers: Offers,
    /// It is part of a page, in a browser or in an app made of one.
    pub web: bool,
    /// A button of a page that stays pressed. Mute is one, and so are Like,
    /// Follow and every vote.
    pub pressed: bool,
    /// Where a link of a page leads, and the address of that page.
    pub address: Option<&'a str>,
    pub page: Option<&'a str>,
    /// Another one of its group is chosen now, and can be chosen again. In a
    /// poll none is.
    pub other: bool,
    /// A row of a folder, which opens a file or starts a program.
    pub file: bool,
}
/// What there is to see of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shows {
    /// Nothing but that it can be pressed.
    Nothing,
    /// Its state, which can be put back, or another part of the app.
    State,
    /// This work only shows something. Nothing is pressed for it.
    Only,
}

pub fn shows(l: &Looks, work: &Work) -> Shows {
    let o = l.offers;
    // A press takes the first of these that there is, and what opens is the
    // last of them.
    let only_opens = o.expand && !o.invoke && !o.toggle && !o.select;
    let state = match (work, l.kind) {
        (Work::Reveal, _) => return Shows::Only,
        (Work::Open, kind) if !l.web && (o.expand || kind == Kind::Picker) => return Shows::Only,
        (Work::Write(_), _) => false,
        (_, Kind::Picker | Kind::Tab) => true,
        (_, Kind::Switch) => !l.pressed && (o.toggle || o.legacy),
        (_, Kind::Choice) => !l.web || l.other,
        // Where it leads says no more than that it is not known to do harm
        // (`leads`), and nobody can take back what an address did.
        (_, Kind::Link) => false,
        (_, Kind::Entry) if l.web => o.toggle || o.select || o.expand,
        (_, Kind::Entry) => o.toggle || only_opens,
        (_, Kind::Item) if l.web => o.select || o.expand,
        // It is chosen by a pattern of its own, and opened by a press.
        (Work::Choose, Kind::Item) => o.select,
        (Work::Open, Kind::Item) => !l.file,
        (_, Kind::Item) => !o.invoke && (o.select || o.expand),
        (_, Kind::Button | Kind::Part) => !l.web && only_opens,
        (_, Kind::Field | Kind::Slider) => false,
    };
    if state {
        Shows::State
    } else {
        Shows::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(kind: Kind, web: bool, offers: Offers) -> Looks<'static> {
        Looks {
            kind,
            offers,
            web,
            pressed: false,
            address: None,
            page: None,
            other: false,
            file: false,
        }
    }
    const NONE: Offers = Offers {
        invoke: false,
        toggle: false,
        select: false,
        expand: false,
        value: false,
        range: false,
        scroll: false,
        text: false,
        legacy: false,
        read_only: false,
        keys: false,
        fixed: false,
    };
    const PRESS: Offers = Offers {
        invoke: true,
        legacy: true,
        ..NONE
    };

    #[test]
    fn a_button_shows_nothing_whatever_it_offers() {
        let opens = Offers {
            expand: true,
            ..PRESS
        };
        let toggles = Offers {
            toggle: true,
            ..PRESS
        };
        for work in [Work::Press, Work::Open, Work::Choose] {
            for kind in [Kind::Button, Kind::Part, Kind::Link] {
                for offers in [PRESS, opens] {
                    let l = of(kind, true, offers);
                    assert_eq!(shows(&l, &work), Shows::Nothing, "{kind:?} {work:?}");
                }
            }
            // A like of a page, and a switch of it.
            let mut l = of(Kind::Switch, true, toggles);
            assert_eq!(shows(&l, &work), Shows::State);
            l.pressed = true;
            assert_eq!(shows(&l, &work), Shows::Nothing);
        }
        // A program's own split button is opened without being pressed.
        let split = of(Kind::Button, false, opens);
        assert_eq!(shows(&split, &Work::Open), Shows::Only);
        assert_eq!(shows(&split, &Work::Press), Shows::Nothing);
        let only = Offers {
            expand: true,
            legacy: true,
            ..NONE
        };
        let menu = of(Kind::Button, false, only);
        assert_eq!(shows(&menu, &Work::Press), Shows::State);
        let plain = of(Kind::Button, false, PRESS);
        assert_eq!(shows(&plain, &Work::Open), Shows::Nothing);
        assert_eq!(shows(&plain, &Work::Reveal), Shows::Only);
    }
    #[test]
    fn what_can_be_put_back_shows_its_state() {
        let chosen = Offers {
            select: true,
            ..PRESS
        };
        for web in [true, false] {
            assert_eq!(
                shows(&of(Kind::Tab, web, chosen), &Work::Press),
                Shows::State
            );
            assert_eq!(
                shows(&of(Kind::Item, web, chosen), &Work::Choose),
                Shows::State
            );
            assert_eq!(
                shows(&of(Kind::Entry, web, PRESS), &Work::Press),
                Shows::Nothing
            );
        }
        // A row is opened, in a program. In a page a row that says nothing of
        // itself is an entry of a menu as often.
        assert_eq!(
            shows(&of(Kind::Item, false, PRESS), &Work::Open),
            Shows::State
        );
        assert_eq!(
            shows(&of(Kind::Item, true, PRESS), &Work::Open),
            Shows::Nothing
        );
        // In a folder it may be a program.
        let mut file = of(Kind::Item, false, chosen);
        file.file = true;
        assert_eq!(shows(&file, &Work::Open), Shows::Nothing);
        assert_eq!(shows(&file, &Work::Press), Shows::Nothing);
        assert_eq!(shows(&file, &Work::Choose), Shows::State);
        // A poll has nothing chosen yet, and no way back.
        let mut poll = of(Kind::Choice, true, chosen);
        assert_eq!(shows(&poll, &Work::Choose), Shows::Nothing);
        poll.other = true;
        assert_eq!(shows(&poll, &Work::Choose), Shows::State);
    }
    #[test]
    fn a_link_never_shows_what_it_did() {
        let mut link = of(Kind::Link, true, PRESS);
        link.address = Some("https://example.org/news");
        link.page = link.address;
        for work in [Work::Press, Work::Open, Work::Choose] {
            assert_eq!(shows(&link, &work), Shows::Nothing);
        }
        assert_eq!(shows(&link, &Work::Reveal), Shows::Only);
    }
}
