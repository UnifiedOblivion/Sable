//! Windows' contrast themes: whether one is on, and what it draws with.
//!
//! A person who turns one on has chosen a few colours they can tell apart.
//! Everything Sable draws is then drawn in those and in no others.
use windows::Win32::{
    Graphics::Gdi::*,
    UI::{Accessibility::*, WindowsAndMessaging::*},
};

/// The colours of a contrast theme, as `0xRRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContrastTheme {
    /// Behind everything.
    pub window: u32,
    pub text: u32,
    /// What is chosen, and what can be acted on.
    pub highlight: u32,
    /// Words over the highlight.
    pub chosen: u32,
}
impl ContrastTheme {
    /// The theme in use, or None while Windows has none on.
    pub fn current() -> Option<Self> {
        let mut state = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        unsafe {
            SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                state.cbSize,
                Some((&raw mut state).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
            .ok()?;
        }
        if !state.dwFlags.contains(HCF_HIGHCONTRASTON) {
            return None;
        }
        // Windows keeps red in the low byte.
        let colour = |which| {
            let n = unsafe { GetSysColor(which) };
            (n & 0xff) << 16 | n & 0xff00 | n >> 16 & 0xff
        };
        Some(Self {
            window: colour(COLOR_WINDOW),
            text: colour(COLOR_WINDOWTEXT),
            highlight: colour(COLOR_HIGHLIGHT),
            chosen: colour(COLOR_HIGHLIGHTTEXT),
        })
    }
    /// Dark words on a pale window.
    pub fn light(self) -> bool {
        grey(self.window) > grey(self.text)
    }
    /// The colour of the theme that stands for one of Sable's own. A colour
    /// with a hue marks something, so it becomes the highlight. The rest is
    /// either ink or what ink is on. What lies between is ink: a quiet label
    /// has to be read as well.
    pub fn stand_in(self, n: u32) -> u32 {
        if [self.window, self.text, self.highlight, self.chosen].contains(&n) {
            return n;
        }
        if hued(n) {
            return self.highlight;
        }
        let (dark, pale) = if self.light() {
            (self.text, self.window)
        } else {
            (self.window, self.text)
        };
        let edge = if self.light() { 0xb0 } else { 0x50 };
        if grey(n) > edge {
            pale
        } else {
            dark
        }
    }
    /// The same for a surface that is written for a dark sheet whatever the
    /// theme: its pale ink becomes the ink of the theme.
    pub fn on_dark(self, n: u32) -> u32 {
        if hued(n) {
            self.highlight
        } else if grey(n) > 0x50 {
            self.text
        } else {
            self.window
        }
    }
    /// The same for words. They are read before they are recognised by their
    /// colour, so they keep the colour Windows gives to words.
    pub fn words(self, n: u32) -> u32 {
        let own = [self.highlight, self.chosen].contains(&n);
        if hued(n) && !own {
            self.text
        } else {
            self.stand_in(n)
        }
    }
}
fn ends(n: u32) -> (u32, u32) {
    let ch = [n >> 16 & 255, n >> 8 & 255, n & 255];
    (ch[0].max(ch[1]).max(ch[2]), ch[0].min(ch[1]).min(ch[2]))
}
fn grey(n: u32) -> u32 {
    let (hi, lo) = ends(n);
    (hi + lo) / 2
}
/// It has a hue of its own, and is not just a tinted black.
fn hued(n: u32) -> bool {
    let (hi, lo) = ends(n);
    hi - lo > 40 && hi > 0x60
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accent::contrast;

    /// Two of the themes Windows comes with, one dark and one pale.
    const NIGHT: ContrastTheme = ContrastTheme {
        window: 0x000000,
        text: 0xffffff,
        highlight: 0xd6b4fd,
        chosen: 0x2b2b2b,
    };
    const DESERT: ContrastTheme = ContrastTheme {
        window: 0xfffaef,
        text: 0x3d3d3d,
        highlight: 0x903909,
        chosen: 0xfff5e3,
    };

    #[test]
    fn every_colour_becomes_one_of_the_themes_own() {
        for theme in [NIGHT, DESERT] {
            let own = [theme.window, theme.text, theme.highlight, theme.chosen];
            for n in (0..0x1000000).step_by(4099) {
                assert!(own.contains(&theme.stand_in(n)), "{n:06x}");
                // Words are told apart from the window, and from a highlight
                // a button is filled with.
                let ink = theme.words(n);
                assert!(ink == theme.text || ink == theme.window || own.contains(&n));
            }
        }
        assert!(!NIGHT.light() && DESERT.light());
    }
    #[test]
    fn quiet_words_stay_readable_and_wells_stay_dark() {
        // The dimmest label and the palest well of a dark sheet.
        assert_eq!(NIGHT.words(0x6e6e78), NIGHT.text);
        assert_eq!(NIGHT.stand_in(0x25252a), NIGHT.window);
        // The same two on a pale one.
        assert_eq!(DESERT.words(0x8d8d96), DESERT.text);
        assert_eq!(DESERT.stand_in(0xdadade), DESERT.window);
        for theme in [NIGHT, DESERT] {
            // What is always written on a dark sheet turns with the theme.
            assert_eq!(theme.on_dark(0xa6a6ae), theme.text);
            assert_eq!(theme.on_dark(0x25252a), theme.window);
            assert_eq!(theme.on_dark(0x8b7af0), theme.highlight);
            // Ink is picked to stand out from the accent it is on: the end
            // that is further from it still does.
            let ink = if contrast(0xffffff, theme.highlight) >= contrast(0x101014, theme.highlight)
            {
                0xffffff
            } else {
                0x101014
            };
            assert!(contrast(theme.words(ink), theme.highlight) >= 4.5);
            assert!(contrast(theme.text, theme.window) >= 7.)
        }
    }
}
