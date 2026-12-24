//! Pictures of new names being written: in the list, below a picture, and for
//! many files at once.
use super::*;
use crate::batch::{self, Press};

pub fn names(l: &Look, scale: f32) {
    let mut s = stage(scale);
    s.f.size = (1000., 620.);
    s.f.motion = false;
    s.f.can.rename = true;
    s.show(r"C:\Users\one\Projects\Sable", &hard());
    let write = |s: &mut Stage, row: usize, name: &str| {
        s.key(Key::Escape, NONE);
        s.f.reach_row(0, row, crate::Reach::Only);
        s.f.lay();
        s.key(Key::F(2), NONE);
        picture(s, l, &format!("names-{name}"))
    };
    let row = |s: &Stage, part: &str| {
        let f = s.f.pane().folder.as_ref().unwrap();
        let is = |i: &u32| f.shown(*i).contains(part);
        f.rows.iter().position(is).expect(part)
    };
    let long = row(&s, "Annual");
    write(&mut s, long, "long");
    // One that is taken, with what is said about it.
    write(&mut s, 5, "marked");
    s.key(Key::Letter('A'), CTRL);
    s.text("readme.MD");
    picture(&mut s, l, "names-taken");
    s.f.compose("にほんご", 12);
    picture(&mut s, l, "names-composed");
    s.f.compose("", 0);
    let right_to_left = row(&s, "تقرير");
    write(&mut s, right_to_left, "right-to-left");
    s.key(
        Key::Letter('2'),
        Mods {
            shift: true,
            ..CTRL
        },
    );
    let place = row(&s, "Quarterly");
    write(&mut s, place, "icon");
    s.key(Key::End, NONE);
    s.text(" and more of them ?");
    picture(&mut s, l, "names-icon-note");
    s.key(Key::Escape, NONE);
    s.key(
        Key::Letter('6'),
        Mods {
            shift: true,
            ..CTRL
        },
    );
    // Many.
    s.key(Key::Letter('A'), CTRL);
    s.key(Key::F(2), NONE);
    s.f.now += 1.;
    picture(&mut s, l, "names-many");
    s.text("Trip ?? *");
    let field = |s: &mut Stage, i: usize, text: &str| {
        let at = s.middle(Spot::Batch(Press::Field(i)));
        s.click(at, NONE);
        s.key(Key::Letter('A'), CTRL);
        s.text(text)
    };
    field(&mut s, batch::FIND, "e");
    field(&mut s, batch::REPLACE, "E");
    picture(&mut s, l, "names-many-given");
    field(&mut s, batch::NAME, "x");
    s.text("*");
    field(&mut s, batch::FIND, "Cargo.toml");
    field(&mut s, batch::NAME, "nul");
    s.text(".*");
    picture(&mut s, l, "names-many-clash");
    if scale != 1. {
        return;
    }
    // In the smallest window, and on its way out of its file.
    s.f.size = (480., 320.);
    s.f.lay();
    picture(&mut s, l, "names-many-small");
    s.key(Key::Escape, NONE);
    s.f.size = (1000., 620.);
    s.f.motion = true;
    s.f.lay();
    s.key(Key::F(2), NONE);
    s.f.now += 0.021;
    s.f.step(0.007);
    picture(&mut s, l, "names-many-opens")
}
