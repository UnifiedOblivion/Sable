//! The short message after something was done. Its icon acts out what happened
//! once and then keeps still, so the words can be read. One that could not be
//! done says what to do on a second line.
use super::*;

/// Seconds the longest icon takes. After them nothing moves.
const ACTS: f32 = 0.9;
/// Size of what happened, and of what to do about it.
const SAID: f32 = 13.;
const NEXT: f32 = 12.;
/// Room at each end of the pill, and from the icon to the words.
const END: f32 = 20.;
const ICON: f32 = 26.;

/// What a notice says happened, and what to do about it if there is something.
pub fn words(text: &str) -> (&str, &str) {
    // The reason text was copied and not pasted, in a word.
    if let Some((said, why)) = text.strip_suffix(')').and_then(|t| t.split_once(" (")) {
        let next = match why {
            "elevated app" => "This app runs as administrator. Paste with Ctrl V.",
            "focus changed" => "Another window took focus. Paste with Ctrl V.",
            "no target" => "No text field was in focus. Paste with Ctrl V.",
            "keys held" => "A key was still pressed. Paste with Ctrl V.",
            _ => why,
        };
        return (said, next);
    }
    text.split_once(". ").unwrap_or((text, ""))
}
/// The same as one line, for a screen reader.
pub fn spoken(text: &str) -> String {
    match words(text) {
        (said, "") => said.to_owned(),
        (said, next) => format!("{said}. {next}"),
    }
}
/// How long a notice stays: long enough to be read, and then it leaves.
pub fn seconds(text: &str) -> f64 {
    (1.6 + spoken(text).chars().count() as f64 * 0.05).clamp(2.4, 6.)
}
/// A recording's length is set apart from the words.
fn length_of(said: &str) -> Option<(&str, &str)> {
    said.strip_prefix("Saved recording ")
        .map(|time| ("Saved recording", time))
}
/// The width of `text`, a little over what it is drawn at. The Notch has to
/// know its size before there is anything to measure with.
fn about(text: &str, size: f32) -> f32 {
    let em = |ch: char| match ch {
        'i' | 'l' | 'j' | 'I' | '.' | ',' | '’' | ':' => 0.28,
        'f' | 't' | 'r' | ' ' | '(' | ')' | '-' => 0.38,
        'm' | 'w' | 'M' | 'W' => 0.9,
        c if c.is_uppercase() => 0.68,
        _ => 0.58,
    };
    text.chars().map(em).sum::<f32>() * size
}
/// The pill that holds a notice.
pub(crate) fn size(text: &str) -> (f32, f32) {
    let (said, next) = words(text);
    let (said, time) = length_of(said).unwrap_or((said, ""));
    let badge = if time.is_empty() {
        0.
    } else {
        about(time, 11.) + 24.
    };
    let wide = (about(said, SAID) + badge).max(about(next, NEXT));
    let tall = if next.is_empty() {
        State::Glance.size().1
    } else {
        54.
    };
    ((wide + ICON + 2. * END).clamp(150., 440.), tall)
}
/// What the icon acts out.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    /// A change of one mark, or a gesture of it, from this phase on.
    Moves(Moving, f32),
    /// The front sheet slides off the back one.
    Copies,
    /// A cross, which shakes once.
    Fails,
}
impl Act {
    fn of(text: &str, tone: Tone) -> Self {
        let starts = |words: &[&str]| words.iter().any(|w| text.starts_with(w));
        if tone == Tone::Trouble {
            Self::Fails
        } else if text.contains("opied") {
            Self::Copies
        } else if starts(&["Saved", "Already on"]) {
            Self::Moves(Moving::DownloadCheck, 0.)
        } else if starts(&["Pinned"]) {
            Self::Moves(Moving::Pin, 0.)
        } else if starts(&["Deleted", "Removed", "Recording discarded"]) {
            Self::Moves(Moving::Trash, 0.)
        } else {
            // Anything else that was done is a check being drawn.
            Self::Moves(Moving::DownloadCheck, 0.62)
        }
    }
}
impl Island {
    /// Seat a notice, and run its icon's clock until it has acted. True while
    /// either moves.
    pub(crate) fn step_notice(&mut self, dt: f32, instant: bool) -> bool {
        let noticed = self.state == State::Glance && self.notice.is_some();
        let seat = if noticed { 1. } else { 0. };
        let moving = if self.calm {
            self.notice_pop.step(seat, 24., dt, instant)
        } else {
            self.notice_pop.sway(seat, 19., 0.7, dt, instant)
        };
        if !noticed {
            self.notice_age = 0.;
            return moving;
        }
        if instant || !self.micro {
            self.notice_age = ACTS
        }
        if self.notice_age >= ACTS {
            return moving;
        }
        self.notice_age += dt;
        true
    }
    pub(crate) fn draw_notice(&self, c: &Canvas, text: &str, skin: Palette) {
        let tone = Tone::of(text);
        // On a clear glass the mark is carried toward ink until it reads.
        let pale = c.is_pale();
        let tint = paper::word(tone.tint(self.lamp(), pale), paper::ground(skin), pale);
        let (said, next) = words(text);
        let (said, time) = length_of(said).unwrap_or((said, ""));
        let (wide, tall) = size(text);
        let badge = if time.is_empty() {
            0.
        } else {
            c.measure(time, 11., 1) + 24.
        };
        // The icon and the words together stand in the middle of the pill.
        let room = wide - ICON - 2. * END + 8.;
        let first = c.measure(said, SAID, 1).min(room - badge);
        let words = (first + badge).max(c.measure(next, NEXT, 0).min(room));
        let left = c.snap(250. - (words + ICON) / 2.);
        let mid = tall / 2.;
        let pop = self.notice_pop.x;
        let seat = pop.clamp(0., 1.);
        if skin.style == InterfaceStyle::Sable && !skin.contrast {
            c.glow(
                left + 9.,
                mid,
                15.,
                13.,
                tint,
                0.2 * seat * self.tint.min(2.),
            )
        }
        let s = 0.72 + 0.28 * pop;
        c.stretch(left + 9., mid, s, s, || {
            self.act(c, Act::of(text, tone), (left, mid - 9.), tint, skin)
        });
        let x = left + ICON + 3. * (1. - seat);
        let line = if next.is_empty() { mid } else { mid - 9. };
        c.text(said, x, line - 0.5, first + 2., SAID, 1, WHITE);
        if !time.is_empty() {
            let x = left + ICON + first + 8.;
            c.fill(
                x,
                line - 10.,
                badge - 8.,
                20.,
                c.pill(20.).min(6.),
                WHITE,
                0.08,
            );
            c.text_center(time, x, line - 0.5, badge - 8., 11., 1, LIGHT)
        }
        if !next.is_empty() {
            // It follows what happened by a beat, as it is read after it.
            c.fade(((seat - 0.4) / 0.6).clamp(0., 1.), || {
                c.text(next, x, mid + 9., room, NEXT, 0, skin.secondary_ink())
            })
        }
    }
    fn act(&self, c: &Canvas, act: Act, (x, y): (f32, f32), ink: u32, skin: Palette) {
        let how = Manner {
            world: World::of(&skin),
            calm: self.calm,
            plays: (self.micro && !self.reduced).then_some(IconMotion::Subtle),
        };
        // It begins once the pill has opened enough to be seen.
        let age = (self.notice_age - 0.1).max(0.);
        match act {
            Act::Moves(mark, from) => {
                let t = from + (1. - from) * how.change(mark, age);
                // A gesture that has not begun and one that has ended are
                // the same mark. A change shows its first one for a moment.
                c.moving(mark, t.max(0.001), (x, y), 18., ink, how)
            }
            Act::Copies => {
                let t = if how.plays.is_some() { age / 0.3 } else { 1. };
                if t >= 1. {
                    return c.glyph(Glyph::Copy, x, y, 18., ink);
                }
                let mut slide = 5. * (1. - t) * (1. - t);
                if how.world == World::Cells {
                    slide = slide.ceil()
                }
                // The back sheet as it is in the mark, and the front one on
                // its way off it.
                let k = 18. / 24.;
                let back = [
                    Line(x + 3.2 * k, y + 3.2 * k),
                    Line(x + 14.8 * k, y + 3.2 * k),
                ];
                let (sx, sy) = (x + 8. * k - slide, y + 8. * k - slide);
                c.fade(t, || {
                    c.stroke(x + 3.2 * k, y + 14.8 * k, &back, ink, 1., 1.5)
                });
                c.fill(sx, sy, 12.8 * k, 12.8 * k, 3. * k, ink, 0.22);
                c.ring(sx, sy, 12.8 * k, 12.8 * k, 3. * k, ink, 1., 1.5)
            }
            Act::Fails => {
                let t = how.change(Moving::PlusClose, age);
                let beat = ((age - 0.12) / 0.34).clamp(0., 1.);
                let shake = if how.plays.is_none() || how.calm {
                    0.
                } else {
                    2.6 * (beat * TAU * 1.5).sin() * (1. - beat)
                };
                let at = (c.snap(x + shake), y);
                c.moving(Moving::PlusClose, t.max(0.001), at, 18., ink, how)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SOME: [&str; 26] = [
        "Copied",
        "Pinned",
        "Saved to Shelf",
        "Saved recording 0:14",
        "Copied 1,204 characters",
        "Copied (elevated app)",
        "Couldn’t open your browser. Choose a default one in Windows Settings.",
        "No text found. Capture a closer view and try again.",
        "Couldn’t save the recording. Check your free disk space.",
        "Copied (focus changed)",
        "Copied (keys held)",
        "Settings restored from backup",
        "Couldn’t read your settings. Using defaults. Your old file is kept.",
        "Couldn’t read your settings. Retrying. Changes made now won’t be kept.",
        "Couldn’t save your settings. Trying again in a moment.",
        "Couldn’t read your notes. Starting fresh. Your old file is kept.",
        "Couldn’t read some files. Trying again in a moment.",
        "Couldn’t open the file. Choose an app for it in File Explorer.",
        "Voice is already in use. Finish or cancel it first.",
        "Still dictating. Turn on Local Server in Settings to ask.",
        "Edit needs screen context. Turn it on in Voice & Assistant.",
        "No OpenRouter key yet. Add one in Voice & Assistant.",
        "Local Server is off. Turn it on in Voice & Assistant.",
        "Only 16 widgets fit. Remove one to add another.",
        "Add OpenRouter key in Voice & Assistant",
        "Enable Local Server in Voice & Assistant for Ask",
    ];
    #[test]
    fn a_failure_is_never_shown_with_a_check() {
        for text in [
            "Couldn’t open your browser. Try again.",
            "Clipboard busy. Try again.",
            "Nothing copied yet. Copy some text first.",
            "Recording could not start (Access is denied.)",
            "Voice provider changed. Start a new Ask.",
        ] {
            assert_eq!(Tone::of(text), Tone::Trouble, "{text}");
            assert!(!words(text).1.is_empty(), "{text}")
        }
        for text in [
            "Saved to Shelf",
            "Pinned",
            "Write cancelled. Nothing was sent.",
        ] {
            assert_eq!(Tone::of(text), Tone::Done, "{text}")
        }
        assert_eq!(Tone::of("Copied (no target)"), Tone::Fallback);
        assert_eq!(
            spoken("Copied (no target)"),
            "Copied. No text field was in focus. Paste with Ctrl V."
        );
    }
    /// The pill is sized before it is drawn. Every word has to fit in it, and
    /// none may stand in far too much room.
    #[test]
    fn the_pill_fits_its_words() {
        let (r, _) = headless(1, 1).unwrap();
        r.snapshot(1., 1., 1., |c| {
            for text in SOME {
                let (said, next) = words(text);
                for (line, size, weight) in [(said, SAID, 1), (next, NEXT, 0)] {
                    let (guess, true_width) = (about(line, size), c.measure(line, size, weight));
                    assert!(guess >= true_width, "{line}: {guess} {true_width}");
                    assert!(
                        guess <= true_width * 1.2 + 6.,
                        "{line}: {guess} {true_width}"
                    )
                }
                let (w, h) = size(text);
                assert!(w <= 440. && h <= 54.)
            }
        })
        .unwrap();
    }
    /// Notices at rest, and each kind acting, in every style. Pictures go to
    /// the folder named in `SABLE_REVIEW`.
    #[test]
    #[ignore = "writes pictures to SABLE_REVIEW"]
    fn review_notices() {
        let dir = std::path::PathBuf::from(std::env::var("SABLE_REVIEW").unwrap());
        let (r, _) = headless(1, 1).unwrap();
        for (name, style, material) in [
            ("sable-glass", InterfaceStyle::Sable, Material::LiquidGlass),
            (
                "sable-light",
                InterfaceStyle::Sable,
                Material::LightLiquidGlass,
            ),
            ("dither", InterfaceStyle::Dither, Material::PitchObsidian),
            ("focus", InterfaceStyle::Focus, Material::PitchObsidian),
        ] {
            let prefs = Preferences {
                interface_style: style,
                ..Default::default()
            };
            let look = Look {
                material,
                ..Default::default()
            };
            let p = Palette::for_preferences(look, true, &prefs, prefs.accent.ramp().live);
            let new = |text: &str| {
                let mut i = Island {
                    state: State::Glance,
                    ..Default::default()
                };
                i.update(1., true);
                i.notice = Some(text.into());
                i
            };
            let ground = |c: &Canvas, w: f32, h: f32| {
                let sky = [(0., 0x353064, 1.), (0.6, 0x8a6797, 1.), (1., 0x3c3a68, 1.)];
                c.linear(0., 0., w, h, 0., false, &sky)
            };
            let tall = SOME.len().div_ceil(3) as f32 * 70.;
            for (scale, percent) in [(1., 100), (1.5, 150)] {
                let sheet = r
                    .snapshot(1500., tall, scale, |c| {
                        ground(c, 1500., tall);
                        for (n, text) in SOME.iter().enumerate() {
                            let mut i = new(text);
                            i.update(1., true);
                            let at = ((n % 3) as f32 * 500., (n / 3) as f32 * 70.);
                            c.local(at.0, at.1, 1., || i.draw(c, p))
                        }
                    })
                    .unwrap();
                let file = dir.join(format!("notices-{name}-{percent}.png"));
                std::fs::write(file, render::encode_png(&sheet).unwrap()).unwrap()
            }
            let acts = [SOME[0], SOME[2], SOME[1], "Deleted", SOME[6]];
            r.png(
                &dir.join(format!("film-notice-{name}.png")),
                2400,
                350,
                |c| {
                    ground(c, 2400., 350.);
                    for (n, text) in acts.iter().enumerate() {
                        let mut i = new(text);
                        for frame in 0..8 {
                            i.update(1. / 60., false);
                            c.clip(frame as f32 * 300., n as f32 * 70., 296., 66., || {
                                c.local(frame as f32 * 300. - 100., n as f32 * 70., 1., || {
                                    i.draw(c, p)
                                })
                            });
                            for _ in 0..4 {
                                i.update(1. / 60., false);
                            }
                        }
                    }
                },
            )
            .unwrap()
        }
    }
    #[test]
    fn an_icon_acts_once_and_then_keeps_still() {
        for text in SOME {
            let mut i = Island {
                state: State::Glance,
                notice: Some(text.into()),
                ..Default::default()
            };
            let mut moved = 0;
            while i.update(1. / 60., false) {
                moved += 1;
                assert!(moved < 120, "{text} never settles")
            }
            assert!(moved > 20 && seconds(text) > moved as f64 / 60.);
            // It starts again for the next one.
            i.notice = None;
            i.update(1. / 60., false);
            assert_eq!(i.notice_age, 0.)
        }
    }
}
