//! Pictures of files under headings: in rows and as icons, folded, chosen,
//! under the pointer and with the keyboard on one.
use super::*;

pub fn groups(l: &Look, scale: f32) {
    let mut s = stage(scale);
    s.f.size = (1000., 700.);
    s.f.motion = false;
    s.f.today = Moment::now();
    s.show(r"C:\Users\one\Projects\Sable", &hard());
    s.group(Some(By::Modified));
    s.press(s.mark("Yesterday"));
    // The keyboard is on a folded one, and the pointer on another's mark.
    s.f.reach(s.mark("Yesterday"));
    s.f.lay();
    let today = s.middle(s.mark("Today"));
    s.f.moved(today, NONE);
    picture(&mut s, l, "groups-dates");
    s.group(Some(By::Size));
    s.click(s.words_of("1 to 10 MB"), NONE);
    s.f.moved((700., 20.), NONE);
    picture(&mut s, l, "groups-sizes");
    s.f.act(Deed::Look(Shape::Icons(96)));
    s.f.lay();
    s.key(Key::Home, NONE);
    s.press(s.mark("Folders"));
    s.key(Key::Down, NONE);
    s.key(Key::Down, NONE);
    s.key(Key::Down, NONE);
    s.key(Key::Down, NONE);
    picture(&mut s, l, "groups-icons");
    s.f.act(Deed::Look(Shape::Icons(48)));
    s.group(Some(By::Kind));
    s.press(Spot::View);
    picture(&mut s, l, "groups-list");
    if scale != 1. {
        return;
    }
    // Beside another folder, in a window that has no room for either.
    s.key(Key::Escape, NONE);
    s.f.act(Deed::Look(Shape::Details));
    s.key(Key::Letter('\\'), CTRL);
    s.answer(&[]);
    s.f.size = (560., 420.);
    s.f.lay();
    picture(&mut s, l, "groups-narrow")
}
