//! Pictures of what somebody meets who needs something else than most do: a
//! keyboard alone, letters more than twice as large, another language.
use super::*;
use crate::preview::Told;
use platform_win::listing::Called;

/// A PC on which Windows speaks German, with names from everywhere.
fn german(s: &mut Stage) {
    let mut shared = s.f.shared.borrow_mut();
    shared.called = Called::sample(
        &[
            (Home::Desktop, "Desktop"),
            (Home::Downloads, "Downloads"),
            (Home::Documents, "Dokumente"),
            (Home::Pictures, "Bilder"),
        ],
        "Dieser PC",
        "Papierkorb",
        "Dateiordner",
    );
    shared.drives[0].label = "Lokaler Datenträger".into();
    shared.drives[1].label = "写真とビデオ".into();
    shared.drives[2].label = "أرشيف".into();
    shared.pins[4].path = r"C:\Users\one\مشاريع".into();
    shared.pins[5].path = r"C:\Users\one\二〇二六年の計画".into();
    (shared.day_first, shared.whole_day) = (true, true)
}
fn answer(s: &mut Stage) {
    let text = include_str!("../field.rs").replace("\r\n", "\n");
    let text = platform_win::insides::Text {
        text,
        coding: platform_win::insides::Coding::Utf8,
        cut: false,
    };
    let script = Arc::new(crate::preview::Script::new(text, "rs"));
    for want in s.f.wants() {
        if let Want::Peek(ask) = want {
            let told = Told::Body(crate::preview::Body::Text(script.clone()));
            s.f.peeked(ask.ticket, told);
        }
    }
    s.f.lay()
}
pub fn everyone(l: &Look, scale: f32) {
    // The keyboard in each part, one after another.
    if scale == 1. {
        let mut s = stage(1.);
        s.f.motion = false;
        s.f.size = (1000., 560.);
        s.show(r"C:\Users\one\Projects\Sable", &hard());
        german(&mut s);
        s.f.act(Deed::Beside);
        s.click(s.row(10, false), NONE);
        answer(&mut s);
        s.f.now += 5.;
        for part in ["look", "side", "tabs", "bar", "filter", "header"] {
            s.key(Key::F(6), NONE);
            picture(&mut s, l, &format!("at-{part}"))
        }
        // Several are chosen, and the keyboard is on none of them.
        s.key(Key::Escape, NONE);
        s.click(s.row(2, false), NONE);
        s.click(s.row(4, false), SHIFT);
        s.key(Key::Down, CTRL);
        s.key(Key::Down, CTRL);
        picture(&mut s, l, "at-list")
    }
    // The largest text of Windows on a small display.
    if scale == 2. {
        let mut s = stage(2.25);
        s.f.motion = false;
        s.f.size = (640., 400.);
        german(&mut s);
        s.show(r"C:\Users\one\مشاريع", &hard());
        s.click(s.row(4, false), NONE);
        s.key(Key::F(6), NONE);
        (0..9).for_each(|_| s.key(Key::Down, NONE));
        picture(&mut s, l, "large");
        s.f.size = (853., 480.);
        s.f.lay();
        s.f.act(Deed::Beside);
        s.f.lay();
        answer(&mut s);
        picture(&mut s, l, "large-wide");
        s.f.act(Deed::Beside);
        s.press(Spot::View);
        picture(&mut s, l, "large-list");
        // The same on a display of 1366 by 768, as low as a window gets.
        s.key(Key::Escape, NONE);
        s.f.size = (546., 307.);
        s.f.can.rename = true;
        s.key(Key::Letter('A'), CTRL);
        s.key(Key::F(2), NONE);
        s.f.now += 1.;
        picture(&mut s, l, "large-names");
        s.key(Key::Escape, NONE);
        s.click(s.row(1, false), NONE);
        s.key(Key::Space, NONE);
        answer(&mut s);
        picture(&mut s, l, "large-peek");
        s.key(Key::Escape, NONE);
        s.f.act(Deed::Go(Place::Home));
        s.f.lay();
        s.key(Key::Home, NONE);
        picture(&mut s, l, "large-home")
    }
}
