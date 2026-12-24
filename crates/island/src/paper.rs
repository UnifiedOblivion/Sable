//! What words are read on. A glass promises that its main ink reads over any
//! desktop. The Notch also sets small grey words and coloured ones, so while
//! it holds something to read its sheet is as thick as those need, and no
//! thicker. A look that is already thick enough is left alone.
use super::*;
use render::accent::{contrast, over, toned};

/// The colour this sheet has over the desktop that is hardest on its ink.
pub fn ground(skin: Palette) -> u32 {
    if !skin.glass {
        return skin.raised;
    }
    let desktop = if skin.light { 0 } else { 0xffffff };
    over(skin.raised, toned(desktop, skin.tone), skin.alpha as f64)
}
/// The same sheet, thick enough for `ink`. The ink is named as it is on
/// obsidian. The canvas turns it on a pale sheet, and so does this.
pub fn reading(mut skin: Palette, ink: u32) -> Palette {
    let ink = if skin.light { flip(ink) } else { ink };
    // A little over 4.5:1, for the faint wells that words stand in.
    let reads = |skin| contrast(ink, ground(skin)) >= 5.;
    if !skin.glass || reads(skin) {
        return skin;
    }
    let (mut thin, mut thick) = (skin.alpha, 0.96);
    for _ in 0..7 {
        skin.alpha = (thin + thick) / 2.;
        if reads(skin) {
            thick = skin.alpha
        } else {
            thin = skin.alpha
        }
    }
    skin.alpha = thick;
    skin
}
/// The ink an open sheet has to be thick enough for. Its small words are set
/// in the palette's second ink, which lets a clear dark glass stay clear. On
/// a pale one the coloured words need more than that to keep their colour.
fn small(skin: Palette) -> u32 {
    if skin.light {
        DIM
    } else {
        skin.secondary_ink()
    }
}
/// `colour` as a word on `ground`: itself where it reads, else carried
/// toward the ink until it does.
pub fn word(colour: u32, ground: u32, pale: bool) -> u32 {
    if pale && flip(colour) != colour {
        // A near-grey turns with the sheet.
        return if contrast(flip(colour), ground) >= 4.5 {
            colour
        } else {
            WHITE
        };
    }
    let step = |t: f32| match pale {
        // Darkened by its own channels, it keeps its hue.
        true => mix(colour, 0, t),
        false => mix(colour, WHITE, t),
    };
    // Carried so far that it has no hue left, it is the ink itself.
    (0..=8)
        .map(|n| step(n as f32 * 0.09))
        .find(|&c| contrast(c, ground) >= 4.5)
        .unwrap_or(WHITE)
}
impl Island {
    /// The sheet for what the Notch holds at this height: thin glass around
    /// the resting line, and a reading sheet under a strip or the Hub.
    pub(super) fn sheet(&self, skin: Palette, h: f32) -> Palette {
        let mut sheet = reading(skin, LIGHT);
        if skin.glass {
            let rest = self.rest_size().1;
            let open = ((h - rest) / 26.).clamp(0., 1.);
            sheet.alpha = mix_f(sheet.alpha, reading(skin, small(skin)).alpha, open)
        }
        self.ground.set(ground(sheet));
        sheet
    }
    /// `colour` as a word on the sheet being drawn.
    pub(super) fn word(&self, c: &Canvas, colour: u32) -> u32 {
        word(colour, self.ground.get(), c.is_pale())
    }
}
fn mix_f(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_word_reads_on_every_material_over_the_hardest_desktop() {
        for &material in Material::ALL {
            for behind in [true, false] {
                let look = Look {
                    material,
                    ..Default::default()
                };
                let skin = Palette::of(look, behind);
                let quiet = skin.secondary_ink();
                let sheet = reading(skin, small(skin));
                assert!(sheet.alpha >= skin.alpha, "{material:?}");
                let (under, pale) = (ground(sheet), sheet.light);
                let seen = |ink| if pale { flip(ink) } else { ink };
                for ink in [WHITE, LIGHT, quiet] {
                    let ratio = contrast(seen(ink), under);
                    assert!(ratio >= 4.5, "{material:?} {ink:06x} {ratio:.2}");
                }
                let tones = if pale {
                    [0x87500b, 0x076449, 0x9c1b3a, 0x994307, 0x5b3fc4]
                } else {
                    [0xffc56b, 0x64e2bb, 0xff839b, 0xffb448, VIOLET]
                };
                for tone in tones.into_iter().chain(Hue::ALL.iter().map(|h| h.rgb())) {
                    let ink = seen(word(tone, under, pale));
                    let ratio = contrast(ink, under);
                    assert!(ratio >= 4.5, "{material:?} {tone:06x} {ratio:.2}");
                }
            }
        }
    }
}
