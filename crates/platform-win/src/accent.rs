//! The accent: one pick in OKLCH and the five tokens built from it. The
//! Settings page runs the same arithmetic in `ui/src/accent.ts`, so the
//! colours it shows while dragging are the ones the shell draws with.
use serde::{Deserialize, Serialize};

/// Lightness window of the tone pad. Every colour inside it sits well on
/// obsidian: nothing muddy at the foot, nothing chalky at the top.
pub const L_MIN: f64 = 0.58;
pub const L_MAX: f64 = 0.86;
/// Richest chroma the pad offers, whatever the screen could show.
pub const C_CAP: f64 = 0.19;

/// Surfaces the accent is checked against as text or a thin line.
pub const SURFACES: [(&str, u32); 4] = [
    ("Pitch Obsidian", 0x000000),
    ("Pure Obsidian", 0x0a0a0a),
    ("Graphite", 0x101010),
    ("Light Liquid Glass", 0xeeeef3),
];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Accent {
    /// Degrees round the full wheel, 0 to 360.
    pub hue: f32,
    pub chroma: f32,
    pub lightness: f32,
}
impl Default for Accent {
    fn default() -> Self {
        // The suite's violet, #8B7AF0.
        Self {
            hue: 287.,
            chroma: 0.171,
            lightness: 0.65,
        }
    }
}

fn linear(l: f64, c: f64, h: f64) -> [f64; 3] {
    let (sin, cos) = h.to_radians().sin_cos();
    let (a, b) = (c * cos, c * sin);
    let l_ = (l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m_ = (l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s_ = (l - 0.0894841775 * a - 1.291485548 * b).powi(3);
    [
        4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_,
        -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_,
        -0.0041960863 * l_ - 0.7034186147 * m_ + 1.707614701 * s_,
    ]
}
fn displayable(v: [f64; 3]) -> bool {
    v.iter().all(|c| (-0.0005..=1.0005).contains(c))
}
fn encode(c: f64) -> u32 {
    let c = c.clamp(0., 1.);
    let v = if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * c.powf(1. / 2.4) - 0.055
    };
    (v * 255.).round() as u32
}
/// Richest chroma a screen can show at this lightness and hue, up to the cap.
pub fn cmax(l: f64, h: f64) -> f64 {
    let (mut lo, mut hi) = (0., 0.34);
    for _ in 0..14 {
        let mid = (lo + hi) / 2.;
        if displayable(linear(l, mid, h)) {
            lo = mid
        } else {
            hi = mid
        }
    }
    lo.min(C_CAP)
}
/// OKLCH to 0xRRGGBB, giving up chroma until the colour is displayable.
pub fn rgb(l: f64, c: f64, h: f64) -> u32 {
    let mut c = c;
    for _ in 0..40 {
        if displayable(linear(l, c, h)) {
            break;
        }
        c *= 0.94
    }
    let [r, g, b] = linear(l, c, h).map(encode);
    r << 16 | g << 8 | b
}
/// WCAG relative luminance of 0xRRGGBB.
pub fn luminance(n: u32) -> f64 {
    let ch = |s: u32| {
        let v = (n >> s & 255) as f64 / 255.;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
}
/// WCAG contrast ratio of two colours, from 1 to 21.
pub fn contrast(a: u32, b: u32) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}
/// `top` painted over `under` at `alpha`.
pub fn over(top: u32, under: u32, alpha: f64) -> u32 {
    let ch = |s: u32| {
        let (t, u) = ((top >> s & 255) as f64, (under >> s & 255) as f64);
        ((u + (t - u) * alpha.clamp(0., 1.)).round() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}
/// `colour` as a glass's compositor leaves it: each channel becomes
/// `amplitude * v ^ exponent + offset`.
pub fn toned(colour: u32, [amplitude, exponent, offset]: [f32; 3]) -> u32 {
    [16, 8, 0].into_iter().fold(0, |toned, shift| {
        let v = (colour >> shift & 255) as f32 / 255.;
        let v = (amplitude * v.powf(exponent) + offset).clamp(0., 1.);
        toned | ((v * 255.).round() as u32) << shift
    })
}

/// `colour` as a glass's compositor dims it: only where it is bright, by its
/// luminance `y`, to `cap * y ^ -fall` of itself and never above it. All three
/// channels give way together, so a colour keeps its hue. See
/// `Material::dim`.
pub fn dimmed(colour: u32, [cap, fall]: [f32; 2]) -> u32 {
    // The compositor weighs light with a plain power, not the sRGB curve.
    let ch = |s: u32| ((colour >> s & 255) as f32 / 255.).powf(2.2);
    let y = 0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0);
    let gain = if y > 0. {
        (cap * y.powf(-fall)).clamp(0., 1.)
    } else {
        1.
    };
    over(colour, 0, gain as f64)
}

/// The text colour that reads on a fill: white on a dark one, the suite's
/// near-black on a bright one, and plain black in the narrow band between
/// where near-black falls just short of 4.5:1.
pub fn ink(fill: u32) -> u32 {
    if luminance(fill) <= 0.18 {
        0xffffff
    } else if contrast(0x09090b, fill) >= 4.5 {
        0x09090b
    } else {
        0
    }
}
/// The five tokens. `ink` is the text colour that sits on `live`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Ramp {
    pub deep: u32,
    pub live: u32,
    pub live2: u32,
    pub pale: u32,
    pub ink: u32,
}
impl Default for Ramp {
    fn default() -> Self {
        Accent::default().ramp()
    }
}

impl Accent {
    /// The same pick, inside the pad's window and the screen's gamut.
    pub fn normalized(self) -> Self {
        let pick = |v: f32, or: f32| if v.is_finite() { v } else { or };
        let d = Self::default();
        let hue = pick(self.hue, d.hue).rem_euclid(360.);
        let lightness = pick(self.lightness, d.lightness).clamp(L_MIN as f32, L_MAX as f32);
        let most = cmax(lightness as f64, hue as f64) as f32;
        Self {
            hue,
            lightness,
            chroma: pick(self.chroma, d.chroma).clamp(0., most),
        }
    }
    /// The nearest pick to a plain sRGB colour, for presets saved by name.
    pub fn from_rgb(n: u32) -> Self {
        let lin = |s: u32| {
            let v = (n >> s & 255) as f64 / 255.;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        let (r, g, b) = (lin(16), lin(8), lin(0));
        let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
        let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
        let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
        let lightness = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
        let a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
        let bb = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
        let chroma = a.hypot(bb);
        Self {
            // A grey has no hue of its own. Keep the violet's, so adding
            // richness later lands on the house colour.
            hue: if chroma < 0.004 {
                Self::default().hue
            } else {
                bb.atan2(a).to_degrees().rem_euclid(360.) as f32
            },
            chroma: chroma as f32,
            lightness: lightness as f32,
        }
        .normalized()
    }
    pub fn ramp(self) -> Ramp {
        let p = self.normalized();
        let (l, c, h) = (p.lightness as f64, p.chroma as f64, p.hue as f64);
        let live = rgb(l, c, h);
        Ramp {
            deep: rgb((l - 0.144).max(0.38), c * 1.07, h),
            live,
            live2: rgb((l + 0.123).min(0.93), c * 0.725, h),
            pale: rgb((l + 0.06).max(0.895), c * 0.33, h),
            ink: ink(live),
        }
    }
    /// The step to use as text or a thin line on `surface`: the first that
    /// clears 4.5:1. Dark surfaces climb from Live to Pale. A light surface
    /// takes Deep and darkens it until it reads.
    pub fn on(self, surface: u32) -> (&'static str, u32) {
        let p = self.normalized();
        let ramp = p.ramp();
        if luminance(surface) < 0.2 {
            return [("Live", ramp.live), ("Live 2", ramp.live2)]
                .into_iter()
                .find(|(_, c)| contrast(*c, surface) >= 4.5)
                .unwrap_or(("Pale", ramp.pale));
        }
        let (c, h) = (p.chroma as f64 * 1.07, p.hue as f64);
        let mut l = (p.lightness as f64 - 0.144).max(0.38);
        let mut pick = rgb(l, c, h);
        while contrast(pick, surface) < 4.5 && l > 0.2 {
            l -= 0.01;
            pick = rgb(l, c, h)
        }
        ("Deep", pick)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: u32, b: u32) -> bool {
        [16, 8, 0]
            .iter()
            .all(|s| ((a >> s & 255) as i32 - (b >> s & 255) as i32).abs() <= 1)
    }
    #[test]
    fn violet_is_the_house_colour() {
        let r = Accent::default().ramp();
        assert!(near(r.live, 0x8b7af0), "{:06x}", r.live);
        assert!(near(r.live2, 0xb0a9fc), "{:06x}", r.live2);
        assert!(near(r.deep, 0x634ac6), "{:06x}", r.deep);
        assert!(near(r.pale, 0xd9d8ff), "{:06x}", r.pale);
        assert!(luminance(r.pale) > luminance(r.live2));
        assert_eq!(r.ink, 0x09090b);
        // The legacy swatches land on themselves, or their nearest in-window tone.
        assert!(near(Accent::from_rgb(0x8b7af0).ramp().live, 0x8b7af0));
        let amber = Accent::from_rgb(0xf0b44c);
        assert!((60. ..100.).contains(&amber.hue), "{}", amber.hue);
        assert!(Accent::from_rgb(0xf0f0f3).chroma < 0.01);
    }
    /// Every hue round the wheel, greens, teals and cyans included, at every
    /// tone the pad offers, yields displayable tokens that read on all four
    /// surfaces.
    #[test]
    fn full_wheel_clears_aa_everywhere() {
        let mut hues = std::collections::BTreeSet::new();
        for hue in 0..360 {
            for y in 0..=6 {
                for x in 0..=4 {
                    let l = L_MAX - (L_MAX - L_MIN) * y as f64 / 6.;
                    let a = Accent {
                        hue: hue as f32,
                        lightness: l as f32,
                        chroma: (cmax(l, hue as f64) * x as f64 / 4.) as f32,
                    };
                    assert_eq!(a.normalized(), a.normalized().normalized());
                    let ramp = a.ramp();
                    for (name, surface) in SURFACES {
                        let (step, colour) = a.on(surface);
                        let ratio = contrast(colour, surface);
                        assert!(ratio >= 4.5, "{name} {hue} {y} {x} {step} {ratio}");
                        assert_eq!(step == "Deep", name == "Light Liquid Glass");
                    }
                    // The ink reads on the colour it sits on.
                    assert!(contrast(ramp.ink, ramp.live) >= 4.5);
                    assert!(luminance(ramp.deep) <= luminance(ramp.live) + 1e-9);
                    assert!(luminance(ramp.live) <= luminance(ramp.live2) + 1e-9);
                    if x == 4 && y == 3 {
                        hues.insert(ramp.live);
                    }
                }
            }
        }
        // The wheel is continuous: a degree is a new colour nearly everywhere.
        assert!(hues.len() > 300, "{}", hues.len());
        for (hue, check) in [
            (
                145.,
                (|r, g, b| g > r && g > b) as fn(u32, u32, u32) -> bool,
            ),
            (190., |r, g, b| g > r && b > r),
            (215., |r, g, b| b > r && g > r),
            (30., |r, g, b| r > g && r > b),
        ] {
            let live = Accent {
                hue,
                chroma: 0.19,
                lightness: 0.72,
            }
            .ramp()
            .live;
            assert!(check(live >> 16, live >> 8 & 255, live & 255), "{live:06x}")
        }
    }
    #[test]
    fn picks_are_clamped_into_the_window() {
        let wild = Accent {
            hue: -73.,
            chroma: 9.,
            lightness: 0.1,
        }
        .normalized();
        assert_eq!(wild.hue, 287.);
        assert_eq!(wild.lightness, L_MIN as f32);
        assert!(wild.chroma <= C_CAP as f32 && wild.chroma > 0.05);
        let broken = Accent {
            hue: f32::NAN,
            chroma: f32::INFINITY,
            lightness: f32::NAN,
        }
        .normalized();
        assert_eq!((broken.hue, broken.lightness), (287., 0.65));
        assert!(broken.chroma.is_finite());
        assert_eq!(contrast(0xffffff, 0), 21.);
        assert_eq!(over(0xffffff, 0, 0.5), 0x808080);
    }
}
