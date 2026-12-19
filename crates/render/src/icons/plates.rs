//! Sable optics in the board’s 100-unit coordinate system. Each plate is built once.
use super::Geometry::*;
use super::Paint::*;
use super::{Paint, Plate};
use crate::Path::*;

#[rustfmt::skip]
const AURA: Paint = Radial(0.5, 0.5, 0.5, &[(0., 0x997bff, 0.75), (0.5, 0x997bff, 0.27), (1., 0x997bff, 0.)]);
#[rustfmt::skip]
const GRAPHITE: Paint = Linear(0.34, 1., &[(0., 0x777c90, 1.), (0.25, 0x292b3e, 1.), (0.5, 0x0d0d16, 1.), (0.75, 0x0a0911, 1.), (1., 0x302c44, 1.)]);
#[rustfmt::skip]
const RIM: Paint = Linear(0.42, 1., &[(0., 0xfdfbff, 1.), (0.14, 0xaaeeff, 1.), (0.32, 0xa19dbd, 1.), (0.49, 0x494959, 1.), (0.61, 0x242233, 1.), (0.82, 0x997bff, 1.), (1., 0xfff4e8, 1.)]);
#[rustfmt::skip]
const INSET: Paint = Linear(0.26, 1., &[(0., 0x040409, 1.), (0.5, 0x141423, 1.), (1., 0x35334a, 1.)]);
#[rustfmt::skip]
const LENS: Paint = Radial(0.28, 0.12, 0.88, &[(0., 0x8185a4, 1.), (0.3333, 0x3d3869, 1.), (0.6667, 0x1a1933, 1.), (1., 0x090914, 1.)]);
#[rustfmt::skip]
const WING: Paint = Linear(0.9, 0.72, &[(0., 0xd7cdff, 1.), (0.3333, 0x997bff, 1.), (0.6667, 0x5334b8, 1.), (1., 0x1a162a, 1.)]);
#[rustfmt::skip]
const SHADE: Paint = Linear(0.25, 1., &[(0., 0xffffff, 0.58), (0.5, 0xffffff, 0.1), (1., 0xffffff, 0.)]);
#[rustfmt::skip]
const ICE: Paint = Linear(0.3, 1., &[(0., 0xaaeeff, 1.), (0.25, 0xffffff, 1.), (0.5, 0xd7cdff, 1.), (0.75, 0x997bff, 1.), (1., 0x5334b8, 1.)]);
#[rustfmt::skip]
const PEARL: Paint = Linear(0.25, 1., &[(0., 0xfffff8, 1.), (0.3333, 0xfffaff, 1.), (0.6667, 0xd7cdff, 1.), (1., 0x997bff, 1.)]);
#[rustfmt::skip]
const SPOT: Paint = Radial(0.5, 0.5, 0.5, &[(0., 0xffffff, 1.), (0.5, 0xffffff, 0.48), (1., 0xffffff, 0.)]);
#[rustfmt::skip]
const BOUNCE: Paint = Linear(0.95, 0.65, &[(0., 0x5334b8, 1.), (0.3333, 0x997bff, 1.), (0.6667, 0xffc8db, 1.), (1., 0xfff2dd, 1.)]);
#[rustfmt::skip]
const SILK: Paint = Linear(0.15, 1., &[(0., 0xffffff, 1.), (0.25, 0xd7cdff, 1.), (0.5, 0x997bff, 1.), (0.75, 0x5334b8, 1.), (1., 0x1d153e, 1.)]);
#[rustfmt::skip]
const METAL: Paint = Linear(0.63, 1., &[(0., 0xfefdff, 1.), (0.25, 0xd0cced, 1.), (0.5, 0x797992, 1.), (0.75, 0x52526b, 1.), (1., 0xddd9f2, 1.)]);
#[rustfmt::skip]
const GLOBE: Paint = Radial(0.31, 0.21, 0.82, &[(0., 0xd7cdff, 1.), (0.25, 0x997bff, 1.), (0.5, 0x5334b8, 1.), (0.75, 0x171630, 1.), (1., 0x080915, 1.)]);
#[rustfmt::skip]
const FROST: Paint = Linear(0.82, 1., &[(0., 0xffffff, 1.), (0.3333, 0xaaeeff, 1.), (0.6667, 0xd7cdff, 1.), (1., 0x997bff, 1.)]);
#[rustfmt::skip]
const POINT: Paint = Radial(0.5, 0.5, 0.5, &[(0., 0xffffff, 1.), (0.5, 0xd7cdff, 0.64), (1., 0x997bff, 0.)]);
#[rustfmt::skip]
const SHINE: Paint = Linear(0.95, 0.21, &[(0., 0xffffff, 0.), (0.25, 0xffffff, 0.04), (0.5, 0xffffff, 0.68), (0.75, 0xffffff, 0.09), (1., 0xffffff, 0.)]);
#[rustfmt::skip]
const BEZEL: Paint = Linear(0.25, 1., &[(0., 0xd4d7eb, 1.), (0.2, 0x5d6176, 1.), (0.4, 0x2c2d3d, 1.), (0.6, 0x141420, 1.), (0.8, 0x08080c, 1.), (1., 0x515267, 1.)]);
#[rustfmt::skip]
const PULSE: Paint = Radial(0.5, 0.5, 0.5, &[(0., 0xf52258, 0.8), (0.5, 0xed1749, 0.28), (1., 0xee2142, 0.)]);
#[rustfmt::skip]
const RUBY: Paint = Linear(0.82, 1., &[(0., 0xffcfcc, 1.), (0.3333, 0xff5373, 1.), (0.6667, 0xe00c49, 1.), (1., 0x840d2d, 1.)]);
#[rustfmt::skip]
const ROSE: Paint = Linear(0.25, 1., &[(0., 0xfff2dd, 1.), (0.25, 0xff9eac, 1.), (0.5, 0xff4066, 1.), (0.75, 0xb50930, 1.), (1., 0x690d30, 1.)]);
#[rustfmt::skip]
const SWEEP: Paint = Linear(1., 0.5, &[(0., 0xff95ac, 0.04), (0.5, 0xff3f63, 1.), (1., 0xfff6eb, 1.)]);
#[rustfmt::skip]
const REDPOINT: Paint = Radial(0.5, 0.5, 0.5, &[(0., 0xffffff, 1.), (0.5, 0xff516d, 0.65), (1., 0xf80f3a, 0.)]);
#[rustfmt::skip]
const CHAMFER: Paint = Linear(1., 0.16, &[(0., 0x161522, 1.), (0.25, 0x6c6b82, 1.), (0.5, 0xf7f6ff, 1.), (0.75, 0xa4a0c3, 1.), (1., 0x303144, 1.)]);
#[rustfmt::skip]
const TILE: Paint = Radial(0.35, 0.04, 0.94, &[(0., 0x343441, 1.), (0.5, 0x1a1925, 1.), (1., 0x0c0c12, 1.)]);
#[rustfmt::skip]
const JADE: Paint = Linear(0., 1., &[(0., 0xe0fff7, 1.), (0.5, 0x69fbcc, 1.), (1., 0x159675, 1.)]);

#[rustfmt::skip]
const SOLAR: Paint = Radial(0.38,0.24,0.79,&[(0.,0xfffee0,1.),(0.32,0xffdf72,1.),(0.62,0xffa327,1.),(0.88,0xe75a12,1.),(1.,0xffb74e,1.)]);
const SUNLIT: Paint = Linear(
    0.35,
    1.,
    &[(0., 0xfff7b4, 1.), (0.53, 0xffc150, 1.), (1., 0xf88821, 1.)],
);
#[rustfmt::skip]
const VAPOR: Paint = Linear(0.14,1.,&[(0.,0xffffff,1.),(0.3,0xe2f7ff,1.),(0.58,0xb5d1f4,1.),(0.86,0x7686bb,1.),(1.,0xd7cdff,1.)]);
#[rustfmt::skip]
const WATER: Paint = Linear(0.42,1.,&[(0.,0xe4fbff,1.),(0.43,0x82e0ff,1.),(1.,0x4877df,1.)]);

#[rustfmt::skip]
pub(super) const PLATES: &[Plate] = &[
    Plate(Ellipse(50., 51., 61., 49.), AURA, Clear, 0., 0.5), // 0
    Plate(Rect(1., 15., 98., 71., 35.5), GRAPHITE, RIM, 2., 1.), // 1
    Plate(Rect(5., 19., 90., 63., 31.5), INSET, Solid(0x06050f), 1., 1.), // 2
    Plate(Rect(7., 21., 86., 59., 29.5), LENS, WING, 1.3, 1.), // 3
    Plate(Figure(8., 50., &[Curve(10.6667, 30.6667, 20.6667, 21.3333, 38., 22.), Line(64., 22.), Curve(75.3333, 22., 83.6667, 27., 89., 37.), Curve(70.3333, 29.6667, 53.6667, 28.3333, 39., 33.), Curve(25.6667, 37.6667, 15.3333, 43.3333, 8., 50.)], false), SHADE, Clear, 0., 0.72), // 4
    Plate(Ellipse(50., 51., 40., 27.), AURA, Clear, 1., 1.), // 5
    Plate(Figure(10., 51., &[Line(90., 51.)], false), Clear, Solid(0xd7cdff), 0.7, 0.29), // 6
    Plate(Rect(-4., -23., 8., 46., 4.), ICE, PEARL, 0.65, 1.), // 7
    Plate(Rect(-2.8, -20., 1.2, 37., 0.6), Solid(0xffffff), Clear, 0., 0.49), // 8
    Plate(Ellipse(-0.4, -20., 3.1, 2.7), Solid(0xffffff), Clear, 1., 1.), // 9
    Plate(Ellipse(0., -19., 11., 11.), SPOT, Clear, 0., 0.72), // 10
    Plate(Ellipse(0., 20., 2.1, 1.6), Solid(0xffc8db), Clear, 1., 1.), // 11
    Plate(Figure(16., 26., &[Curve(21.3333, 19.3333, 28.6667, 16., 38., 16.), Line(63., 16.)], false), Clear, PEARL, 1.5, 1.), // 12
    Plate(Figure(29., 79., &[Curve(45., 83., 59.6667, 82.6667, 73., 78.)], false), Clear, BOUNCE, 1.2, 1.), // 13
    Plate(Ellipse(50., 50., 47., 57.), AURA, Clear, 1., 1.), // 14
    Plate(Figure(26., 17., &[Curve(6.7333, 39., 6.7333, 61., 26., 83.), Curve(-2.3333, 61., -2.3333, 39., 26., 17.)], true), ICE, PEARL, 1.15, 1.), // 15
    Plate(Figure(31., 29., &[Curve(18.5333, 43., 18.5333, 57., 31., 71.), Curve(12.6667, 57., 12.6667, 43., 31., 29.)], true), ICE, PEARL, 1.15, 1.), // 16
    Plate(Figure(50., 3., &[Line(69., 24.), Line(74., 58.), Line(50., 97.), Line(26., 58.), Line(31., 24.)], true), GRAPHITE, RIM, 2.3, 1.), // 17
    Plate(Figure(50., 4., &[Line(32., 24.), Line(27., 58.), Line(41., 48.)], true), WING, Clear, 1., 1.), // 18
    Plate(Figure(32., 24., &[Line(50., 4.), Line(42., 36.)], true), PEARL, Clear, 1., 1.), // 19
    Plate(Figure(50., 4., &[Line(68., 24.), Line(58., 37.), Line(42., 36.)], true), SILK, Clear, 1., 1.), // 20
    Plate(Figure(68., 24., &[Line(73., 58.), Line(58., 37.)], true), BOUNCE, Clear, 1., 1.), // 21
    Plate(Figure(27., 58., &[Line(42., 36.), Line(39., 65.), Line(50., 96.)], true), SILK, Clear, 1., 1.), // 22
    Plate(Figure(58., 37., &[Line(73., 58.), Line(50., 96.), Line(60., 63.)], true), WING, Clear, 1., 1.), // 23
    Plate(Figure(42., 36., &[Line(50., 23.), Line(58., 37.), Line(60., 63.), Line(50., 84.), Line(39., 65.)], true), ICE, Clear, 1., 1.), // 24
    Plate(Figure(42., 36., &[Line(51., 23.), Line(49., 72.), Line(39., 65.)], true), PEARL, Clear, 1., 1.), // 25
    Plate(Figure(50., 23., &[Line(58., 37.), Line(49., 72.)], true), Solid(0xffffff), Clear, 0., 0.72), // 26
    Plate(Figure(39., 65., &[Line(49., 72.), Line(60., 63.), Line(50., 95.)], true), BOUNCE, Clear, 1., 1.), // 27
    Plate(Figure(32., 24., &[Line(42., 36.), Line(27., 58.)], false), Clear, Solid(0xffffff), 0.95, 0.83), // 28
    Plate(Figure(50., 4., &[Line(58., 37.), Line(73., 58.)], false), Clear, Solid(0xffffff), 0.95, 0.83), // 29
    Plate(Figure(39., 65., &[Line(50., 95.)], false), Clear, Solid(0xffffff), 0.95, 0.83), // 30
    Plate(Figure(50., 23., &[Line(49., 72.)], false), Clear, Solid(0xffffff), 0.95, 0.83), // 31
    Plate(Ellipse(45., 32., 19., 19.), SPOT, Clear, 1., 1.), // 32
    Plate(Ellipse(46., 42., 1.5, 12.), Solid(0xffffff), Clear, 1., 1.), // 33
    Plate(Ellipse(50., 50., 56., 56.), AURA, Clear, 1., 1.), // 34
    Plate(Ellipse(50., 50., 52., 18.), Clear, METAL, 2.3, 1.), // 35
    Plate(Ellipse(50., 50., 39.5, 39.5), GLOBE, RIM, 2.6, 1.), // 36
    Plate(Ellipse(50., 50., 36.3, 36.3), Clear, Solid(0xd7cdff), 1., 0.52), // 37
    Plate(Figure(14., 39., &[Curve(21., 12., 54., 4., 75., 22.), Curve(55., 18., 41., 23., 33., 37.), Curve(27.6667, 41.6667, 21.3333, 42.3333, 14., 39.)], false), SHADE, Clear, 1., 1.), // 38
    Plate(Ellipse(50., 50., 18., 39.), Clear, FROST, 2.1, 1.), // 39
    Plate(Ellipse(50., 50., 32., 39.), Clear, SILK, 1.2, 1.), // 40
    Plate(Figure(50., 11., &[Line(50., 89.)], false), Clear, PEARL, 1.45, 0.94), // 41
    Plate(Figure(11., 50., &[Line(89., 50.)], false), Clear, PEARL, 1.45, 0.94), // 42
    Plate(Figure(16., 32., &[Curve(37.3333, 23.3333, 60., 23.3333, 84., 32.)], false), Clear, PEARL, 1.45, 0.94), // 43
    Plate(Figure(16., 68., &[Curve(37.3333, 76.6667, 60., 76.6667, 84., 68.)], false), Clear, PEARL, 1.45, 0.94), // 44
    Plate(Figure(11., 50., &[Curve(37., 65.3333, 63., 65.3333, 89., 50.)], false), Clear, FROST, 2.3, 1.), // 45
    Plate(Figure(50., 50., &[Line(49., 13.), Curve(63.4641, 12.7514, 76.7465, 20.9553, 83., 34.)], true), SHADE, Clear, 0., 0.6), // 46
    Plate(Figure(52., 12., &[Curve(66.4886, 12.7389, 79.2922, 21.6626, 85., 35.)], false), Clear, PEARL, 3.8, 1.), // 47
    Plate(Figure(50., 50., &[Line(85., 35.)], false), Clear, Solid(0xaaeeff), 1.4, 1.), // 48
    Plate(Ellipse(85., 35., 13., 13.), POINT, Clear, 1., 1.), // 49
    Plate(Ellipse(85., 35., 3.1, 3.1), Solid(0xffffff), Clear, 1., 1.), // 50
    Plate(Figure(-2., 50., &[Curve(-2., 73., 102., 73., 102., 50.)], false), Clear, PEARL, 3.1, 1.), // 51
    Plate(Ellipse(9., 61., 4., 4.), Solid(0xffffff), Clear, 1., 1.), // 52
    Plate(Ellipse(9., 61., 10., 10.), SPOT, Clear, 1., 1.), // 53
    Plate(Figure(24., 31., &[Curve(30., 21.6667, 37.6667, 17., 47., 17.), Curve(36.3333, 21.6667, 28.6667, 26.3333, 24., 31.)], false), Solid(0xffffff), Clear, 1., 1.), // 54
    Plate(Ellipse(29., 25., 2.2, 2.2), Solid(0xffffff), Clear, 1., 1.), // 55
    Plate(Ellipse(50., 50., 58., 58.), AURA, Clear, 1., 1.), // 56
    Plate(Figure(50., 3., &[Line(80., 15.), Line(96., 42.), Line(88., 73.), Line(63., 92.), Line(37., 92.), Line(12., 73.), Line(4., 42.), Line(20., 15.)], true), SILK, RIM, 2.3, 1.), // 57
    Plate(Figure(50., 3., &[Line(80., 15.), Line(69., 28.)], true), PEARL, Clear, 1., 1.), // 58
    Plate(Figure(50., 3., &[Line(69., 28.), Line(50., 20.)], true), BOUNCE, FacetEdge, 0.7, 1.), // 59
    Plate(Figure(80., 15., &[Line(96., 42.), Line(78., 46.)], true), SILK, Clear, 1., 1.), // 60
    Plate(Figure(80., 15., &[Line(78., 46.), Line(69., 28.)], true), ICE, FacetEdge, 0.7, 1.), // 61
    Plate(Figure(96., 42., &[Line(88., 73.), Line(72., 64.)], true), BOUNCE, Clear, 1., 1.), // 62
    Plate(Figure(96., 42., &[Line(72., 64.), Line(78., 46.)], true), WING, FacetEdge, 0.7, 1.), // 63
    Plate(Figure(88., 73., &[Line(63., 92.), Line(58., 76.)], true), WING, Clear, 1., 1.), // 64
    Plate(Figure(88., 73., &[Line(58., 76.), Line(72., 64.)], true), SILK, FacetEdge, 0.7, 1.), // 65
    Plate(Figure(63., 92., &[Line(37., 92.), Line(42., 76.)], true), PEARL, Clear, 1., 1.), // 66
    Plate(Figure(63., 92., &[Line(42., 76.), Line(58., 76.)], true), BOUNCE, FacetEdge, 0.7, 1.), // 67
    Plate(Figure(37., 92., &[Line(12., 73.), Line(28., 64.)], true), SILK, Clear, 1., 1.), // 68
    Plate(Figure(37., 92., &[Line(28., 64.), Line(42., 76.)], true), WING, FacetEdge, 0.7, 1.), // 69
    Plate(Figure(12., 73., &[Line(4., 42.), Line(22., 46.)], true), ICE, Clear, 1., 1.), // 70
    Plate(Figure(12., 73., &[Line(22., 46.), Line(28., 64.)], true), PEARL, FacetEdge, 0.7, 1.), // 71
    Plate(Figure(4., 42., &[Line(20., 15.), Line(31., 28.)], true), PEARL, Clear, 1., 1.), // 72
    Plate(Figure(4., 42., &[Line(31., 28.), Line(22., 46.)], true), WING, FacetEdge, 0.7, 1.), // 73
    Plate(Figure(20., 15., &[Line(50., 3.), Line(50., 20.)], true), SILK, Clear, 1., 1.), // 74
    Plate(Figure(20., 15., &[Line(50., 20.), Line(31., 28.)], true), ICE, FacetEdge, 0.7, 1.), // 75
    Plate(Figure(50., 20., &[Line(69., 28.), Line(78., 46.), Line(72., 64.), Line(58., 76.), Line(42., 76.), Line(28., 64.), Line(22., 46.), Line(31., 28.)], true), PEARL, Solid(0xfffbfd), 1.7, 1.), // 76
    Plate(Figure(31., 28., &[Line(50., 20.), Line(69., 28.), Line(55., 48.), Line(22., 46.)], true), PEARL, Clear, 1., 1.), // 77
    Plate(Figure(22., 46., &[Line(55., 48.), Line(42., 76.), Line(28., 64.)], true), ICE, Clear, 1., 1.), // 78
    Plate(Figure(55., 48., &[Line(78., 46.), Line(58., 76.), Line(42., 76.)], true), BOUNCE, Clear, 1., 1.), // 79
    Plate(Figure(50., 20., &[Line(57., 42.), Line(76., 46.), Line(55., 51.), Line(42., 76.), Line(46., 52.), Line(22., 46.), Line(45., 43.)], true), Solid(0xffffff), Clear, 0., 0.65), // 80
    Plate(Figure(28., 64., &[Line(42., 76.), Line(58., 76.), Line(72., 64.), Line(55., 68.)], true), PEARL, Clear, 1., 1.), // 81
    Plate(Figure(38., 30., &[Line(52., 25.), Line(63., 61.), Line(50., 67.)], true), SHINE, Clear, 1., 1.), // 82
    Plate(Ellipse(46., 38., 17., 17.), SPOT, Clear, 1., 1.), // 83
    Plate(Figure(20., 15., &[Line(50., 3.), Line(80., 15.)], false), Clear, Solid(0xffffff), 1.6, 1.), // 84
    Plate(Figure(12., 73., &[Line(37., 92.), Line(63., 92.)], false), Clear, Solid(0xffffff), 1.6, 1.), // 85
    Plate(Ellipse(31., 28., 4., 4.), Solid(0xffffff), Clear, 1., 1.), // 86
    Plate(Ellipse(50., 50., 48.1, 48.1), GRAPHITE, METAL, 1.3, 1.), // 87
    Plate(Ellipse(50., 50., 45.6, 45.6), Solid(0x0b0a0e), Solid(0x040407), 1.4, 1.), // 88
    Plate(Ellipse(50., 50., 43.7, 43.7), Clear, Solid(0x333240), 1.3, 1.), // 89
    Plate(Figure(50., 8., &[Line(50., 10.4)], false), Clear, Solid(0xaaa9b7), 0.85, 1.), // 90
    Plate(Figure(50., 8., &[Line(50., 9.2)], false), Clear, Solid(0x565463), 0.42, 1.), // 91
    Plate(Ellipse(50., 50., 38.5, 38.5), INSET, METAL, 0.85, 1.), // 92
    Plate(Ellipse(50., 50., 36.7, 36.7), Solid(0x060609), Clear, 1., 1.), // 93
    Plate(Figure(50., 13.6, &[Curve(63.0033, 13.6012, 75.0184, 20.5388, 81.52, 31.8), Line(43.8, 39.26), Line(37.6, 50.)], true), BEZEL, Solid(0x090913), 0.95, 1.), // 94
    Plate(Figure(50., 15., &[Curve(59.3333, 15.6667, 67.6667, 19.6667, 75., 27.), Line(57., 32.), Line(45., 31.)], true), SHADE, Clear, 0., 0.37), // 95
    Plate(Figure(38., 49., &[Line(50.3, 14.7)], false), Clear, Solid(0xbbc2d5), 0.65, 0.75), // 96
    Plate(Ellipse(50., 50., 36.6, 36.6), Clear, Solid(0x0a0b13), 1.3, 1.), // 97
    Plate(Ellipse(50., 50., 37.2, 37.2), Clear, BEZEL, 0.8, 1.), // 98
    Plate(Ellipse(50., 50., 23., 23.), PULSE, Clear, 1., 1.), // 99
    Plate(Figure(50., 39.8, &[Line(58.8, 44.9), Line(58.8, 55.1), Line(50., 60.2), Line(41.2, 55.1), Line(41.2, 44.9)], true), RUBY, Solid(0xffadc1), 0.8, 1.), // 100
    Plate(Figure(41.2, 44.9, &[Line(50., 39.8), Line(58.8, 44.9), Line(51., 46.)], true), ROSE, Clear, 1., 1.), // 101
    Plate(Figure(41.2, 44.9, &[Line(51., 46.), Line(47., 55.), Line(41.2, 55.1)], true), RUBY, Clear, 1., 1.), // 102
    Plate(Figure(51., 46., &[Line(58.8, 44.9), Line(58.8, 55.1), Line(47., 55.)], true), Solid(0xe70842), Clear, 1., 1.), // 103
    Plate(Figure(47., 55., &[Line(58.8, 55.1), Line(50., 60.2), Line(41., 55.)], true), ROSE, Clear, 1., 1.), // 104
    Plate(Figure(43., 45., &[Line(49., 41.6)], false), Clear, Solid(0xfff3de), 1.25, 1.), // 105
    Plate(Ellipse(44., 44., 4., 4.), SPOT, Clear, 1., 1.), // 106
    Plate(Figure(13., 26.7, &[Curve(21.0081, 13.9935, 34.9805, 6.2898, 50., 6.3)], false), Clear, SWEEP, 1.9, 1.), // 107
    Plate(Ellipse(50., 6.3, 5.8, 5.8), REDPOINT, Clear, 1., 1.), // 108
    Plate(Ellipse(50., 6.3, 1.15, 1.15), Solid(0xffffff), Clear, 1., 1.), // 109
    Plate(Figure(15.7, 16., &[Curve(23.0906, 8.6435, 32.6718, 3.888, 43., 2.45)], false), Clear, Solid(0xffffff), 0.67, 1.), // 110
    Plate(Rect(4., 12., 92., 76., 13.), GRAPHITE, RIM, 2.2, 1.), // 111
    Plate(Rect(9., 18., 82., 64., 8.), Solid(0x090813), BEZEL, 1.4, 1.), // 112
    Plate(Rect(22., 21., 56., 58., 5.), LENS, WING, 1.7, 1.), // 113
    Plate(Rect(11., 24., 6., 8., 1.6), METAL, Clear, 1., 1.), // 114
    Plate(Rect(11., 39., 6., 8., 1.6), METAL, Clear, 1., 1.), // 115
    Plate(Rect(11., 54., 6., 8., 1.6), METAL, Clear, 1., 1.), // 116
    Plate(Rect(11., 69., 6., 8., 1.6), METAL, Clear, 1., 1.), // 117
    Plate(Rect(83., 24., 6., 8., 1.6), METAL, Clear, 1., 1.), // 118
    Plate(Rect(83., 39., 6., 8., 1.6), METAL, Clear, 1., 1.), // 119
    Plate(Rect(83., 54., 6., 8., 1.6), METAL, Clear, 1., 1.), // 120
    Plate(Rect(83., 69., 6., 8., 1.6), METAL, Clear, 1., 1.), // 121
    Plate(Figure(4., 37., &[Line(4., 23.), Curve(4., 16.3333, 7.3333, 13., 14., 13.), Line(28., 13.)], false), Clear, PEARL, 5., 1.), // 122
    Plate(Ellipse(50., 50., 34., 34.), AURA, Clear, 1., 1.), // 123
    Plate(Figure(28., 7., &[Curve(25.3333, 5., 23., 5.6667, 21., 9.), Line(21., 91.), Curve(21.6667, 94.3333, 24., 95., 28., 93.), Line(93., 54.), Curve(97., 51.3333, 97., 48.6667, 93., 46.)], true), PEARL, Solid(0xffffff), 1.8, 1.), // 124
    Plate(Figure(24., 11., &[Line(46., 50.), Line(24., 89.)], true), ICE, Clear, 1., 1.), // 125
    Plate(Figure(24., 11., &[Line(92., 49.), Line(46., 50.)], true), PEARL, Clear, 1., 1.), // 126
    Plate(Figure(24., 89., &[Line(46., 50.), Line(92., 49.)], true), SILK, Clear, 1., 1.), // 127
    Plate(Figure(25., 13., &[Line(45., 49.), Line(88., 49.)], false), Clear, Solid(0xffffff), 2.4, 1.), // 128
    Plate(Figure(24., 12., &[Line(49., 27.), Line(30., 23.), Line(24., 51.)], true), Solid(0xffffff), Clear, 0., 0.81), // 129
    Plate(Figure(34., 86., &[Line(64., 86.)], false), Clear, CHAMFER, 1.5, 1.), // 130
    Plate(Figure(3., 0.5, &[Line(41., 0.5), Line(43.5, 3.), Line(43.5, 11.), Line(41., 13.5), Line(3., 13.5), Line(0.5, 11.), Line(0.5, 3.)], true), GRAPHITE, METAL, 0.45, 1.), // 131
    Plate(Figure(3.4, 1.4, &[Line(40.6, 1.4), Line(42.5, 3.3), Line(42.5, 10.6), Line(40.6, 12.6), Line(3.4, 12.6), Line(1.5, 10.6), Line(1.5, 3.3)], true), Solid(0x0a090f), Solid(0x020207), 0.45, 1.), // 132
    Plate(Figure(5., 0.68, &[Line(30., 0.68)], false), Clear, CHAMFER, 0.32, 1.), // 133
    Plate(Figure(28., 7., &[Curve(25.3333, 5., 23., 5.6667, 21., 9.), Line(21., 91.), Curve(21.6667, 94.3333, 24., 95., 28., 93.), Line(93., 54.), Curve(97., 51.3333, 97., 48.6667, 93., 46.)], true), RUBY, Solid(0xffafbb), 1.8, 1.), // 134
    Plate(Figure(24., 11., &[Line(46., 50.), Line(24., 89.)], true), ROSE, Clear, 1., 1.), // 135
    Plate(Figure(24., 11., &[Line(92., 49.), Line(46., 50.)], true), ROSE, Clear, 1., 1.), // 136
    Plate(Figure(24., 89., &[Line(46., 50.), Line(92., 49.)], true), RUBY, Clear, 1., 1.), // 137
    Plate(Figure(25., 13., &[Line(45., 49.), Line(88., 49.)], false), Clear, Solid(0xffdcda), 2.4, 1.), // 138
    Plate(Figure(4., 1.1, &[Line(13., 1.1), Line(18., 12.9), Line(9., 12.9)], true), SHINE, Clear, 0., 0.42), // 139
    Plate(Rect(-5., -27., 10., 54., 5.), ICE, Clear, 1., 1.), // 140
    Plate(Rect(1.3, 1.3, 97.4, 97.4, 26.), GRAPHITE, METAL, 2.1, 1.), // 141
    Plate(Rect(4., 4., 92., 92., 23.5), TILE, Solid(0x08080c), 1.4, 1.), // 142
    Plate(Figure(18., 6., &[Curve(20.6667, 4., 25.3333, 3., 32., 3.), Line(68., 3.), Curve(74., 3., 79., 4.3333, 83., 7.)], false), Clear, CHAMFER, 1.4, 1.), // 143
    Plate(Ellipse(50., 67., 46., 30.), AURA, Clear, 0., 0.25), // 144
    Plate(Rect(-4., -24., 8., 48., 4.), ICE, PEARL, 1.1, 1.), // 145
    Plate(Ellipse(0., -21., 3., 2.), Solid(0xffffff), Clear, 1., 1.), // 146
    Plate(Figure(15., 36., &[Line(15., 22.), Curve(15., 17.3333, 17.3333, 15., 22., 15.), Line(36., 15.)], false), Clear, PEARL, 7., 1.), // 147
    Plate(Figure(13., 34., &[Line(13., 20.), Curve(13., 15.3333, 15.3333, 13., 20., 13.), Line(33., 13.)], false), Clear, Solid(0xffffff), 1.6, 1.), // 148
    Plate(Ellipse(50., 50., 20., 20.), LENS, FROST, 5., 1.), // 149
    Plate(Ellipse(50., 50., 11., 11.), SILK, ICE, 2., 1.), // 150
    Plate(Ellipse(44., 42., 14., 14.), SPOT, Clear, 1., 1.), // 151
    Plate(Ellipse(44., 42., 3.6, 3.6), Solid(0xffffff), Clear, 1., 1.), // 152
    Plate(Figure(64., 64., &[Line(87., 87.)], false), Clear, METAL, 12., 1.), // 153
    Plate(Figure(68., 65., &[Line(88., 85.)], false), Clear, PEARL, 3.5, 1.), // 154
    Plate(Ellipse(42., 42., 30., 30.), GLOBE, METAL, 8., 1.), // 155
    Plate(Ellipse(42., 42., 31., 31.), Clear, PEARL, 4., 1.), // 156
    Plate(Figure(20., 38., &[Curve(22., 26., 30., 20., 44., 20.)], false), Clear, FROST, 2.6, 1.), // 157
    Plate(Figure(24., 47., &[Curve(22., 40.3333, 23.6667, 34.3333, 29., 29.), Line(53., 56.), Curve(46.3333, 62., 41., 64.3333, 37., 63.)], true), SHADE, Clear, 1., 1.), // 158
    Plate(Figure(41., 20., &[Line(44., 6.), Line(56., 6.), Line(59., 20.)], true), METAL, PEARL, 1.9, 1.), // 159
    Plate(Ellipse(50., 50., 32., 32.), METAL, PEARL, 2.4, 1.), // 160
    Plate(Ellipse(50., 50., 23., 23.), GRAPHITE, ICE, 3., 1.), // 161
    Plate(Ellipse(50., 50., 13., 13.), SILK, PEARL, 4.5, 1.), // 162
    Plate(Ellipse(48., 48., 6.7, 6.7), GRAPHITE, Clear, 1., 1.), // 163
    Plate(Figure(25., 15., &[Line(75., 15.), Line(87., 46.), Line(87., 57.), Line(13., 57.), Line(13., 46.)], true), BEZEL, PEARL, 4.5, 1.), // 164
    Plate(Figure(30., 22., &[Line(70., 22.)], false), Clear, METAL, 3., 1.), // 165
    Plate(Rect(13., 41., 74., 23., 8.), GRAPHITE, PEARL, 4.2, 1.), // 166
    Plate(Ellipse(73., 52., 10., 10.), SPOT, Clear, 1., 1.), // 167
    Plate(Ellipse(73., 52., 4., 4.), Solid(0x95ffce), Clear, 1., 1.), // 168
    Plate(Rect(18., 80., 6.4, 8., 3.), JADE, Clear, 1., 1.), // 169
    Plate(Rect(30., 74., 6.4, 14., 3.), JADE, Clear, 1., 1.), // 170
    Plate(Rect(42., 68., 6.4, 20., 3.), JADE, Clear, 1., 1.), // 171
    Plate(Rect(58., 81., 25., 6.5, 3.), BEZEL, Clear, 1., 1.), // 172
    Plate(Figure(13., 40., &[Line(27., 40.), Line(48., 21.), Curve(50., 19.6667, 51., 20.6667, 51., 24.), Line(51., 76.), Curve(51., 79.3333, 50., 80.3333, 48., 79.), Line(27., 60.), Line(13., 60.)], true), PEARL, ICE, 2.8, 1.), // 173
    Plate(Figure(28., 41., &[Line(48., 24.), Line(47., 74.), Line(28., 59.)], true), SILK, Clear, 1., 1.), // 174
    Plate(Figure(28., 41., &[Line(28., 59.)], false), Clear, Solid(0xffffff), 2.2, 1.), // 175
    Plate(Figure(62., 34., &[Curve(72., 44.6667, 72., 55.3333, 62., 66.)], false), Clear, ICE, 6.4, 1.), // 176
    Plate(Figure(75., 21., &[Curve(91.6667, 40.3333, 91.6667, 59.6667, 75., 79.)], false), Clear, ICE, 6.4, 1.), // 177
    Plate(Rect(12., 12., 76., 76., 15.), GLOBE, RIM, 2., 1.), // 178
    Plate(Figure(14., 57., &[Curve(25.3333, 43., 37.3333, 38.6667, 50., 44.), Curve(62.6667, 49.3333, 74.3333, 41.6667, 85., 21.), Line(85., 70.), Curve(85., 80.6667, 80., 86., 70., 86.), Line(28., 86.), Curve(18.6667, 86., 14., 81., 14., 71.)], true), BOUNCE, Clear, 1., 1.), // 179
    Plate(Figure(14., 62., &[Curve(40., 46.6667, 64., 45., 86., 57.), Line(86., 70.), Curve(86., 80.6667, 80.6667, 86., 70., 86.), Line(28., 86.), Curve(18.6667, 86., 14., 81., 14., 71.)], true), GRAPHITE, Clear, 1., 1.), // 180
    Plate(Rect(-3.5, -19., 7., 38., 3.5), ICE, Clear, 1., 1.), // 181
    Plate(Rect(-3.5, -19., 7., 38., 3.5), PEARL, Clear, 1., 1.), // 182
    // Rounded gold rays, a bright rim and a recessed amber centre.
    Plate(Rect(46.6,2.5,6.8,16.5,3.4), SUNLIT, Solid(0xffdd7b), 0.85, 1.),
    Plate(Ellipse(50.,50.,25.5,25.5), SOLAR, SUNLIT, 2.8, 1.),
    Plate(Figure(30.,46.,&[Curve(33.,30.,51.,24.,64.,36.),Curve(47.,33.,44.,47.,30.,46.)],true), SHADE, Clear, 0., 1.),
    Plate(Ellipse(42.,36.,8.,4.), SPOT, Clear, 0., 0.82),
    // A silver crescent, its reflected edge and a cut star.
    Plate(Figure(52.,8.,&[Curve(16.,10.,0.,51.,25.,78.),Curve(45.,99.,82.,92.,93.,58.),Curve(53.,75.,31.,35.,52.,8.)],true), ICE, RIM, 3., 1.),
    Plate(Figure(40.,16.,&[Curve(22.,23.,13.,47.,25.,65.),Curve(21.,42.,35.,42.,40.,16.)],true), SHADE, Clear, 0., 0.95),
    Plate(Figure(0.,-14.,&[Line(4.,-4.),Line(12.,0.),Line(4.,4.),Line(0.,14.),Line(-4.,4.),Line(-12.,0.),Line(-4.,-4.)],true), PEARL, Solid(0xc2ecff), 1.6, 1.),
    // Cloud bevel, blue core, reflected light and the upper lip.
    Plate(Figure(24.,64.,&[Curve(0.,64.,-1.,32.,22.,29.),Curve(28.,-1.,68.,-1.,76.,28.),Curve(102.,29.,103.,63.,78.,64.)],true), VAPOR, RIM, 3.5, 1.),
    Plate(Figure(10.,48.,&[Curve(8.,39.,17.,32.,26.,33.),Curve(31.,7.,58.,5.,70.,26.),Curve(45.,15.,44.,46.,10.,48.)],true), SHADE, Clear, 0., 1.),
    Plate(Figure(27.,29.,&[Curve(32.,8.,55.,7.,65.,18.)],false), Clear, Solid(0xffffff), 3., 0.88),
    Plate(Figure(16.,57.,&[Curve(31.,65.,71.,63.,85.,57.)],false), Clear, PEARL, 2., 0.84),
    Plate(Figure(4.,-10.,&[Curve(6.,1.,6.,10.,-1.,10.),Curve(-12.,9.,-3.,-2.,4.,-10.)],true), WATER, Solid(0xb7eaff), 1.6, 1.),
    Plate(Figure(51.,43.,&[Line(70.,43.),Line(54.,64.),Line(68.,64.),Line(35.,96.),Line(45.,71.),Line(32.,71.)],true), SOLAR, Solid(0xffefc5), 2., 1.),
    Plate(Rect(-3.,-13.,6.,26.,3.), ICE, Solid(0xcfeeff), 1., 1.),
    Plate(Rect(0.,0.,72.,6.,3.), PEARL, RIM, 1.3, 1.),
    // A polished steel case with a recessed dial, blued hands and a gold pivot.
    Plate(Ellipse(50.,50.,45.,45.), ICE, RIM, 2., 1.),
    Plate(Ellipse(50.,50.,37.,37.), GRAPHITE, PEARL, 2., 1.),
    Plate(Figure(17.,45.,&[Curve(21.,18.,56.,6.,76.,30.),Curve(54.,24.,52.,47.,17.,45.)],true), SHADE, Clear, 0., 0.7),
    Plate(Figure(50.,24.,&[Line(50.,50.),Line(68.,61.)],false), Clear, PEARL, 8., 1.),
    Plate(Ellipse(50.,50.,5.5,5.5), SOLAR, Solid(0xffefbe), 1.5, 1.),
    // One half turn of the taskbar sync emblem, repeated around its axis.
    Plate(Figure(9.,45.,&[Curve(10.,12.,49.,-5.,76.,19.),Line(85.,10.),Line(87.,39.),Line(57.,40.),Line(67.,29.),Curve(50.,13.,26.,23.,21.,45.)],true), ICE, RIM, 2., 1.),
    Plate(Rect(29.,46.,42.,8.,4.), GRAPHITE, PEARL, 2., 1.),
    Plate(Rect(33.,46.,10.,8.,3.), SOLAR, Clear, 1., 1.),
    Plate(Figure(38.,50.,&[Line(62.,25.),Line(62.,75.)],true), ICE, RIM, 2., 1.),
    // focus eye
    Plate(Figure(2., 50., &[Curve(24., 8., 75., 8., 98., 50.), Curve(75., 92., 24., 92., 2., 50.)], true), GRAPHITE, RIM, 5., 1.),
    Plate(Figure(9., 50., &[Curve(30., 20., 69., 20., 91., 50.), Curve(70., 80., 30., 80., 9., 50.)], true), ICE, Solid(0x090815), 3., 1.),
    Plate(Ellipse(50., 50., 26., 26.), WING, Solid(0x17132b), 4., 1.),
    Plate(Ellipse(50., 50., 19., 19.), LENS, SILK, 3., 1.),
    Plate(Ellipse(50., 50., 12., 12.), Solid(0x090817), Clear, 0., 1.),
    Plate(Ellipse(43., 42., 7., 7.), Solid(0xffffff), Clear, 0., 1.),
    Plate(Ellipse(58., 57., 3.4, 3.4), Solid(0xaaeeff), Clear, 0., 1.),
    Plate(Figure(14., 37., &[Curve(30., 13., 65., 12., 81., 31.)], false), Clear, PEARL, 4., 0.92),
    // guard
    Plate(Figure(50., 3., &[Line(90., 17.), Line(89., 49.), Curve(87., 72., 69., 88., 50., 97.), Curve(29., 88., 12., 71., 11., 49.), Line(10., 17.)], true), GRAPHITE, RIM, 5., 1.),
    Plate(Figure(50., 12., &[Line(81., 23.), Line(80., 48.), Curve(78., 66., 66., 78., 50., 87.), Curve(34., 78., 22., 66., 20., 48.), Line(19., 23.)], true), LENS, SILK, 3., 1.),
    Plate(Figure(50., 14., &[Line(79., 24.), Line(78., 48.), Curve(76., 66., 65., 76., 50., 85.)], true), WING, Clear, 0., 0.72),
    Plate(Figure(39., 46., &[Line(39., 38.), Curve(39., 22., 61., 22., 61., 38.), Line(61., 46.)], false), Clear, PEARL, 7., 1.),
    Plate(Rect(32., 43., 36., 25., 5.), ICE, Clear, 0., 1.),
    Plate(Ellipse(50., 54., 4., 6.), Solid(0x211640), Clear, 0., 1.),
    // on device
    Plate(Rect(2., 25., 96., 8., 3.), METAL, Solid(0x312852), 2., 1.),
    Plate(Rect(25., 2., 8., 96., 3.), METAL, Solid(0x312852), 2., 1.),
    Plate(Rect(2., 46., 96., 8., 3.), METAL, Solid(0x312852), 2., 1.),
    Plate(Rect(46., 2., 8., 96., 3.), METAL, Solid(0x312852), 2., 1.),
    Plate(Rect(2., 67., 96., 8., 3.), METAL, Solid(0x312852), 2., 1.),
    Plate(Rect(67., 2., 8., 96., 3.), METAL, Solid(0x312852), 2., 1.),
    Plate(Rect(12., 12., 76., 76., 18.), GRAPHITE, RIM, 4., 1.),
    Plate(Rect(19., 19., 62., 62., 13.), LENS, SILK, 2.8, 1.),
    Plate(Figure(27., 50., &[Line(50., 26.), Line(73., 50.), Line(50., 74.)], true), SILK, PEARL, 3.5, 1.),
    Plate(Figure(27., 50., &[Line(50., 26.), Line(50., 51.)], true), ICE, Clear, 0., 1.),
    Plate(Figure(73., 50., &[Line(50., 74.), Line(50., 51.)], true), WING, Clear, 0., 1.),
    Plate(Figure(20., 44., &[Curve(21., 21., 28., 20., 54., 20.), Line(73., 21.), Curve(47., 24., 43., 37., 20., 44.)], true), SHADE, Clear, 0., 1.),
    Plate(Ellipse(48., 47., 10., 10.), SPOT, Clear, 0., 1.),
    // quill
    Plate(Figure(13., 86., &[Curve(18., 69., 11., 49., 36., 26.), Curve(52., 12., 79., 7., 94., 7.), Curve(93., 21., 90., 38., 82., 48.), Line(63., 53.), Line(77., 55.), Curve(65., 74., 43., 76., 25., 78.)], true), GRAPHITE, RIM, 5., 1.),
    Plate(Figure(23., 70., &[Curve(18., 46., 46., 15., 88., 13.), Curve(67., 25., 42., 43., 23., 70.)], true), ICE, Clear, 0., 1.),
    Plate(Figure(31., 70., &[Curve(48., 48., 69., 31., 87., 19.), Line(78., 43.), Line(50., 56.), Line(66., 58.), Curve(56., 67., 43., 68., 31., 70.)], true), SILK, Clear, 0., 1.),
    Plate(Figure(7., 94., &[Curve(26., 69., 48., 41., 84., 17.)], false), Clear, Solid(0x211539), 9., 1.),
    Plate(Figure(7., 94., &[Curve(26., 69., 48., 41., 84., 17.)], false), Clear, PEARL, 4.5, 1.),
    Plate(Figure(16., 9., &[Line(20., 21.), Line(33., 25.), Line(20., 29.), Line(16., 41.), Line(12., 29.), Line(0., 25.), Line(12., 21.)], true), ICE, WING, 1.8, 1.),
    // Agents. Board coordinates normalized to a 100-unit plate.
    Plate(Rect(1.4, 1.4, 97.2, 97.2, 25.5), GRAPHITE, RIM, 2.3, 1.),
    Plate(Rect(4., 4., 92., 92., 23.2), Solid(0x090910), BEZEL, 2.7, 1.),
    Plate(Rect(6., 6., 88., 88., 21.2), TILE, METAL, 1.3, 1.),
    Plate(Figure(8., 29., &[Curve(8.6667, 14.3333, 15.6667, 7., 29., 7.), Line(72., 7.), Curve(80.6667, 7., 86.6667, 11., 90., 19.), Curve(72., 12.3333, 54., 11.3333, 36., 16.), Curve(21.3333, 20., 12., 26.6667, 8., 36.)], true), SHINE, Clear, 0., 0.28),
    Plate(Figure(11., 13., &[Curve(14.3333, 6.3333, 21.3333, 3., 32., 3.), Line(69., 3.), Curve(81., 3., 89., 7.6667, 93., 17.)], false), Clear, SHINE, 2., 1.),
    Plate(Figure(13., 88., &[Curve(17., 93.3333, 24.3333, 96., 35., 96.), Line(69., 96.), Curve(79.6667, 96., 87., 92.6667, 91., 86.)], false), Clear, WING, 1.3, 0.65),
    Plate(Figure(30.5717, 60.548, &[Line(43.1515, 53.4891), Line(43.3621, 52.8739), Line(43.1515, 52.5339), Line(42.5363, 52.5339), Line(40.4315, 52.4043), Line(33.2432, 52.2099), Line(27.0099, 51.9509), Line(20.9709, 51.6272), Line(19.4491, 51.3032), Line(18.0243, 49.4253), Line(18.1699, 48.4861), Line(19.4491, 47.628), Line(21.2784, 47.7901), Line(25.3261, 48.0653), Line(31.3973, 48.4861), Line(35.8011, 48.7453), Line(42.3259, 49.4253), Line(43.3621, 49.4253), Line(43.5077, 49.0043), Line(43.1515, 48.7453), Line(42.8763, 48.4861), Line(36.5947, 44.2283), Line(29.7947, 39.7272), Line(26.2331, 37.1368), Line(24.3064, 35.8253), Line(23.3349, 34.5949), Line(22.9141, 31.9075), Line(24.6627, 29.9808), Line(27.0101, 30.1427), Line(27.6091, 30.3045), Line(29.9891, 32.1339), Line(35.0728, 36.0683), Line(41.7109, 40.9579), Line(42.6824, 41.7672), Line(43.0709, 41.492), Line(43.1195, 41.2979), Line(42.6821, 40.5691), Line(39.0717, 34.0445), Line(35.2184, 27.4064), Line(33.5024, 24.6544), Line(33.0491, 23.0027), Curve(32.8872, 22.3227, 32.7739, 21.7563, 32.7739, 21.06), Line(34.7653, 18.356), Line(35.8659, 18.), Line(38.5211, 18.3563), Line(39.6384, 19.3275), Line(41.2896, 23.1), Line(43.9611, 29.0419), Line(48.1059, 37.1208), Line(49.32, 39.5168), Line(49.9677, 41.7349), Line(50.2104, 42.4149), Line(50.6315, 42.4149), Line(50.6315, 42.0264), Line(50.9715, 37.4771), Line(51.6029, 31.8912), Line(52.2181, 24.7027), Line(52.4285, 22.6789), Line(53.4323, 20.2504), Line(55.4237, 18.9389), Line(56.9779, 19.6837), Line(58.2571, 21.5131), Line(58.0789, 22.6952), Line(57.3181, 27.6331), Line(55.8285, 35.372), Line(54.8571, 40.5531), Line(55.4237, 40.5531), Line(56.0715, 39.9053), Line(58.6941, 36.4245), Line(63.0979, 30.9197), Line(65.0408, 28.7341), Line(67.3075, 26.3219), Line(68.7645, 25.1723), Line(71.5168, 25.1723), Line(73.5408, 28.1837), Line(72.6341, 31.2923), Line(69.8008, 34.8864), Line(67.4531, 37.9301), Line(64.0856, 42.4635), Line(61.9808, 46.0901), Line(62.1752, 46.3816), Line(62.6771, 46.3328), Line(70.2864, 44.7141), Line(74.3987, 43.9691), Line(79.3043, 43.1272), Line(81.5224, 44.1635), Line(81.7651, 45.2157), Line(80.8909, 47.3691), Line(75.6456, 48.6643), Line(69.4931, 49.8947), Line(60.3293, 52.0643), Line(60.216, 52.1453), Line(60.3456, 52.3072), Line(64.4741, 52.6957), Line(66.2389, 52.7928), Line(70.5616, 52.7928), Line(78.6083, 53.392), Line(80.7128, 54.784), Line(81.9757, 56.4843), Line(81.7651, 57.7795), Line(78.5272, 59.4309), Line(74.1557, 58.3947), Line(63.9557, 55.9661), Line(60.4589, 55.0917), Line(59.9731, 55.0917), Line(59.9731, 55.3832), Line(62.8875, 58.2328), Line(68.2301, 63.0573), Line(74.9168, 69.2744), Line(75.2568, 70.8125), Line(74.3987, 72.0269), Line(73.492, 71.8973), Line(67.6149, 67.4773), Line(65.3483, 65.4859), Line(60.216, 61.1632), Line(59.876, 61.1632), Line(59.876, 61.6165), Line(61.0579, 63.3488), Line(67.3075, 72.7392), Line(67.6312, 75.6211), Line(67.1779, 76.56), Line(65.5589, 77.1267), Line(63.7779, 76.8029), Line(60.1189, 71.6707), Line(56.3467, 65.8907), Line(53.3029, 60.7099), Line(52.9304, 60.9205), Line(51.1331, 80.2677), Line(50.2915, 81.2552), Line(48.3485, 82.), Line(46.7296, 80.7696), Line(45.8715, 78.7781), Line(46.7296, 74.844), Line(47.7659, 69.7117), Line(48.6077, 65.6317), Line(49.3685, 60.564), Line(49.8219, 58.8803), Line(49.7896, 58.7669), Line(49.4171, 58.8155), Line(45.5963, 64.0613), Line(39.784, 71.9136), Line(35.1859, 76.8352), Line(34.0851, 77.2725), Line(32.1747, 76.2848), Line(32.3525, 74.52), Line(33.4213, 72.9496), Line(39.784, 64.8544), Line(43.6211, 59.8357), Line(46.0984, 56.9376), Line(46.0819, 56.5165), Line(45.9363, 56.5165), Line(29.0336, 67.4936), Line(26.0221, 67.8821), Line(24.7269, 66.6677), Line(24.8891, 64.6765), Line(25.5043, 64.0288), Line(30.588, 60.5317)], true), Solid(0xe88962), Clear, 0., 1.),
    Plate(Figure(42.5474, 41.3404, &[Line(42.5474, 35.3128), Curve(42.5474, 34.805, 42.7379, 34.4242, 43.1816, 34.1703), Line(55.3004, 27.1917), Curve(56.9501, 26.2396, 58.9172, 25.7958, 60.9472, 25.7958), Curve(68.5605, 25.7958, 73.3827, 31.6971, 73.3827, 37.978), Curve(73.3827, 38.4218, 73.3827, 38.9296, 73.3193, 39.4368), Line(60.7562, 32.0774), Curve(59.9951, 31.6331, 59.2335, 31.6331, 58.4723, 32.0774), Line(42.5474, 41.3399), Move(70.8444, 64.8157), Line(70.8444, 50.4131), Curve(70.8444, 49.5245, 70.4636, 48.8898, 69.7025, 48.446), Line(53.7776, 39.1835), Line(58.9801, 36.2014), Curve(59.4239, 35.9475, 59.8047, 35.9475, 60.249, 36.2014), Line(72.3677, 43.1806), Curve(75.8576, 45.2111, 78.2044, 49.525, 78.2044, 53.7125), Curve(78.2044, 58.5342, 75.3498, 62.9756, 70.8444, 64.8157), Line(70.8444, 64.8163), Move(38.8037, 52.1268), Line(33.6012, 49.0813), Curve(33.1569, 48.8274, 32.9665, 48.4465, 32.9665, 47.9388), Line(32.9665, 33.9804), Curve(32.9665, 27.1922, 38.1695, 22.0532, 45.2122, 22.0532), Curve(47.8774, 22.0532, 50.3512, 22.9412, 52.4458, 24.5275), Line(39.9467, 31.7605), Curve(39.1851, 32.2048, 38.8042, 32.839, 38.8042, 33.7276), Line(38.8042, 52.1273), Line(38.8042, 52.1263), Move(50.0026, 58.5977), Line(42.5474, 54.4107), Line(42.5474, 45.5285), Line(50.0026, 41.341), Line(57.4573, 45.5285), Line(57.4573, 54.4107), Line(50.0026, 58.5977), Move(54.7926, 77.886), Curve(52.1279, 77.886, 49.6536, 76.9974, 47.5595, 75.4117), Line(60.0586, 68.1781), Curve(60.8197, 67.7343, 61.2005, 67.1002, 61.2005, 66.2116), Line(61.2005, 47.8118), Line(66.4665, 50.8569), Curve(66.9108, 51.1107, 67.1012, 51.4916, 67.1012, 51.9993), Line(67.1012, 65.9572), Curve(67.1012, 72.7459, 61.8347, 77.8855, 54.7931, 77.8855), Line(54.7931, 77.886), Move(39.7552, 63.7373), Line(27.637, 56.7586), Curve(24.1466, 54.7275, 21.7998, 50.4136, 21.7998, 46.2261), Curve(21.7998, 41.341, 24.7184, 36.963, 29.2227, 35.1229), Line(29.2227, 49.589), Curve(29.2227, 50.4776, 29.6036, 51.1118, 30.3652, 51.5556), Line(46.2272, 60.7552), Line(41.0241, 63.7373), Curve(40.5798, 63.9911, 40.199, 63.9911, 39.7552, 63.7373), Move(39.0581, 74.1428), Curve(31.8885, 74.1428, 26.622, 68.7499, 26.622, 62.0875), Curve(26.622, 61.5803, 26.6855, 61.0725, 26.749, 60.5648), Line(39.2475, 67.7978), Curve(40.0091, 68.2421, 40.7708, 68.2421, 41.5324, 67.7978), Line(57.4573, 58.5987), Line(57.4573, 64.6259), Curve(57.4573, 65.1336, 57.2664, 65.5144, 56.8226, 65.7683), Line(44.7039, 72.747), Curve(43.0541, 73.699, 41.0876, 74.1428, 39.0576, 74.1428), Move(54.7926, 81.6927), Curve(62.47, 81.6927, 68.8779, 76.2363, 70.3377, 69.0032), Curve(77.4433, 67.1631, 82.0116, 60.5013, 82.0116, 53.712), Curve(82.0116, 49.2711, 80.1086, 44.9567, 76.6822, 41.8482), Curve(76.9995, 40.5153, 77.19, 39.1829, 77.19, 37.8511), Curve(77.19, 28.7784, 69.83, 21.9886, 61.328, 21.9886), Curve(59.6148, 21.9886, 57.9651, 22.2425, 56.3154, 22.8138), Curve(53.4602, 20.0221, 49.5266, 18.2454, 45.2122, 18.2454), Curve(37.5348, 18.2454, 31.1269, 23.7018, 29.667, 30.9349), Curve(22.5615, 32.7755, 17.9937, 39.4368, 17.9937, 46.2261), Curve(17.9937, 50.667, 19.8967, 54.9814, 23.3226, 58.0904), Curve(23.0052, 59.4228, 22.8148, 60.7552, 22.8148, 62.087), Curve(22.8148, 71.1602, 30.1748, 77.949, 38.6773, 77.949), Curve(40.39, 77.949, 42.0397, 77.6956, 43.6894, 77.1244), Curve(46.544, 79.916, 50.4781, 81.6927, 54.7926, 81.6927)], true), Solid(0xfcfcff), Clear, 0., 1.),
    Plate(Figure(35., 30., &[Line(65., 30.), Line(65., 70.), Line(35., 70.)], true), Solid(0x8b8995), Clear, 0., 1.),
    Plate(Figure(37.5, 32., &[Line(62.5, 32.), Line(62.5, 56.), Line(37.5, 56.)], true), Solid(0x101017), Clear, 0., 1.),
    Plate(Figure(75., 80., &[Line(25., 80.), Line(25., 20.), Line(75., 20.), Move(62.5, 32.), Line(37.5, 32.), Line(37.5, 68.), Line(62.5, 68.)], true), Solid(0xffffff), Clear, 0., 1.),
    Plate(Figure(32.8378, 67.9095, &[Curve(25.9846, 83.0858, 40.5814, 86.895, 51.3477, 78.013), Curve(54.5156, 87.9717, 66.3793, 80.5394, 70.6445, 72.8162), Curve(80.0239, 55.7973, 76.2348, 38.4464, 75.2617, 34.8645), Curve(68.5947, 10.4536, 35.2602, 10.4122, 29.525, 34.9888), Curve(28.1792, 39.2953, 28.1585, 44.1817, 27.4132, 49.2543), Curve(27.0405, 51.8217, 26.7506, 53.4573, 25.7775, 56.1487), Curve(25.1977, 57.702, 24.4317, 59.0682, 23.1894, 61.3871), Curve(21.2846, 64.9901, 22.092, 71.9261, 31.9475, 68.3236), Line(32.8792, 67.9095), Line(32.8378, 67.9095)], true), WING, Clear, 0., 1.),
    Plate(Figure(52.6352, 45.4461, &[Curve(49.9023, 45.4461, 49.4883, 42.1748, 49.4883, 40.2285), Curve(49.4883, 38.4686, 49.7988, 37.0814, 50.3994, 36.1911), Curve(50.917, 35.4043, 51.6831, 35.0109, 52.6352, 35.0109), Curve(53.5879, 35.0109, 54.416, 35.4043, 54.9956, 36.2118), Curve(55.6582, 37.1228, 56.0102, 38.51, 56.0102, 40.2285), Curve(56.0102, 43.4998, 54.7476, 45.4461, 52.6563, 45.4461), Line(52.6352, 45.4461)], true), Solid(0x150d29), Clear, 0., 1.),
    Plate(Figure(63.895, 45.4461, &[Curve(61.1621, 45.4461, 60.7481, 42.1748, 60.7481, 40.2285), Curve(60.7481, 38.4686, 61.0586, 37.0814, 61.6592, 36.1911), Curve(62.1767, 35.4043, 62.9428, 35.0109, 63.895, 35.0109), Curve(64.8477, 35.0109, 65.6757, 35.4043, 66.2553, 36.2118), Curve(66.918, 37.1228, 67.27, 38.51, 67.27, 40.2285), Curve(67.27, 43.4998, 66.0073, 45.4461, 63.916, 45.4461), Line(63.895, 45.4461)], true), Solid(0x150d29), Clear, 0., 1.),
    Plate(Figure(23.3333, 34., &[Line(50., 18.), Line(76.6667, 34.), Line(50., 50.)], true), Solid(0xffffff), Clear, 0., 1.),
    Plate(Figure(23.3333, 34., &[Line(50., 50.), Line(50., 79.3333), Line(23.3333, 63.3333)], true), Solid(0xa6a7b3), Clear, 0., 1.),
    Plate(Figure(76.6667, 34., &[Line(50., 50.), Line(50., 79.3333), Line(76.6667, 63.3333)], true), Solid(0xe7e8ee), Clear, 0., 1.),
    Plate(Figure(48.6747, 18.3493, &[Line(23.0427, 33.1413), Curve(22.3508, 33.5408, 21.9241, 34.2785, 21.9227, 35.0773), Line(21.9227, 64.912), Curve(21.9227, 65.712, 22.3547, 66.4453, 23.0427, 66.8427), Line(48.6667, 81.6427), Curve(49.4904, 82.117, 50.5043, 82.117, 51.328, 81.6427), Line(76.9547, 66.8427), Curve(77.6449, 66.4442, 78.0714, 65.709, 78.0747, 64.912), Line(78.0747, 35.0773), Curve(78.0733, 34.2785, 77.6465, 33.5408, 76.9547, 33.1413), Line(51.3253, 18.3493), Curve(50.5016, 17.8825, 49.4931, 17.8825, 48.6693, 18.3493), Move(25.0853, 34.9013), Line(74.552, 34.9013), Curve(75.2533, 34.9013, 75.6987, 35.6667, 75.344, 36.2747), Line(50.6133, 79.1147), Curve(50.448, 79.4, 50.0027, 79.2853, 50.0027, 78.9547), Line(50.0027, 50.8933), Curve(50.0018, 50.3321, 49.702, 49.8139, 49.216, 49.5333), Line(24.9227, 35.5147), Curve(24.632, 35.3467, 24.752, 34.9013, 25.0853, 34.9013)], false), Solid(0xf8f9ff), Clear, 0., 1.),
    Plate(Figure(25.0667, 34.9333, &[Line(75.2267, 34.9333), Line(50., 78.96), Line(50., 50.)], true), Solid(0x111117), Clear, 0., 1.),
    Plate(Figure(22.5333, 35.4667, &[Line(49.9467, 51.2), Line(49.9467, 81.44), Line(22.5333, 65.2533)], true), Solid(0xaaadba), Clear, 0., 1.),
    Plate(Figure(16., 30.1667, &[Line(51.1333, 30.1667), Line(51.1333, 37.8167), Line(38.3833, 37.8167), Line(38.3833, 69.8333), Line(28.8917, 69.8333), Line(28.8917, 37.8167), Line(16., 37.8167), Move(53.6833, 30.1667), Line(81.45, 30.1667), Line(81.45, 36.1167), Line(72.3833, 46.3167), Curve(79.75, 47.45, 83.4333, 51.7, 83.4333, 57.9333), Curve(83.4333, 67.5667, 74.3667, 71.25, 66.7167, 71.25), Curve(60.2, 71.25, 54.8167, 69.55, 51.7, 67.2833), Line(55.525, 60.0583), Curve(59.0667, 62.325, 61.9, 63.09, 66.15, 63.09), Curve(71.5333, 63.09, 73.9133, 60.9933, 73.9133, 57.5933), Curve(73.9133, 54.3917, 71.1933, 53.2017, 66.4333, 53.2017), Line(62.1833, 53.2017), Line(62.1833, 47.1667), Line(70.2583, 37.8167), Line(53.6833, 37.8167)], true), Solid(0xffffff), Clear, 0., 1.),
    Plate(Figure(52.8244, 68.2068, &[Curve(58.5065, 58.355, 62.4949, 52.2602, 64.6347, 50.1562), Curve(66.2615, 48.558, 67.0368, 48.0714, 69.4222, 47.1649), Curve(77.6711, 44.0233, 83.9853, 40.7743, 86.6856, 38.2815), Curve(88.9828, 36.1609, 88.9136, 36.1323, 81.0942, 35.9056), Curve(72.5734, 35.6576, 70.6626, 36.0058, 66.2615, 38.606), Curve(62.2731, 40.9628, 58.1033, 45.7885, 56.0638, 50.4067), Curve(55.4507, 51.7974, 52.5309, 60.9766, 49.3941, 71.3771), Curve(48.7119, 73.6385, 48.6737, 74.1728, 49.189, 74.1728), Curve(49.2939, 74.1728, 50.9303, 71.4892, 52.822, 68.2092), Move(37.2832, 66.2222), Curve(39.0341, 66.0599, 41.5389, 65.6258, 42.8508, 65.2561), Curve(44.1628, 64.8863, 45.773, 64.507, 46.429, 64.414), Curve(47.085, 64.321, 47.6217, 64.1874, 47.6217, 64.1158), Curve(47.6217, 64.0443, 48.1346, 62.3077, 48.762, 60.2538), Curve(50.7872, 53.6223, 51.6746, 50.6119, 53.8048, 43.1621), Curve(54.9546, 39.1379, 56.486, 33.8136, 57.2064, 31.3304), Curve(58.4301, 27.1177, 58.578, 25.8272, 57.8362, 25.8272), Curve(57.3949, 25.8272, 56.8653, 27.4755, 53.8477, 38.2315), Curve(48.6498, 56.7567, 48.8836, 56.0602, 47.4428, 57.2481), Curve(45.6323, 58.7414, 41.4697, 60.7858, 38.829, 61.4775), Curve(34.7523, 62.5486, 30.8593, 62.4007, 26.1576, 60.9957), Curve(21.7278, 59.6741, 20.6377, 59.6121, 18.133, 60.5424), Curve(16.7303, 61.0625, 15.7809, 61.7447, 14.1445, 63.4026), Curve(12.9637, 64.6001, 11.9976, 65.7952, 11.9976, 66.0576), Curve(11.9976, 66.475, 13.4122, 66.5347, 23.0493, 66.5251), Curve(29.1274, 66.5203, 35.5323, 66.382, 37.2832, 66.2198), Move(70.6889, 33.9305), Curve(73.5944, 33.098, 74.4507, 32.046, 72.9884, 31.1062), Curve(70.5577, 29.5437, 64.3532, 30.6839, 63.1628, 32.9095), Curve(62.8623, 33.4701, 62.9267, 33.6729, 63.5636, 34.1929), Curve(64.2053, 34.7153, 64.6609, 34.7845, 66.5549, 34.6414), Curve(67.7834, 34.5483, 69.6441, 34.2287, 70.6889, 33.9305)], true), PEARL, Clear, 0., 1.),
    Plate(Ellipse(50., 50., 48., 48.), GRAPHITE, Solid(0x070611), 4., 1.),
    Plate(Ellipse(50., 50., 45., 45.), LENS, RIM, 4., 1.),
    Plate(Ellipse(50., 50., 38., 38.), Solid(0x100d20), Solid(0x05040c), 4., 1.),
    Plate(Figure(13., 37., &[Curve(28., 1., 63., 5., 77., 19.), Curve(52., 10., 28., 18., 13., 37.)], true), SHINE, Clear, 0., 1.),
    Plate(Figure(12., 58., &[Curve(5., 23., 44., -5., 74., 20.), Line(64., 36.), Curve(47., 22., 20., 30., 12., 58.)], true), SILK, Clear, 0., 1.),
    Plate(Figure(12., 58., &[Curve(17., 25., 51., 11., 74., 20.), Line(64., 36.), Curve(47., 22., 20., 30., 12., 58.)], true), ICE, Clear, 0., 1.),
    Plate(Figure(64., 36., &[Line(74., 20.), Line(55., 23.)], true), Solid(0xf9f4ff), Clear, 0., 1.),
    Plate(Figure(17., 43., &[Curve(27., 19., 55., 13., 69., 20.), Curve(46., 16., 28., 26., 17., 43.)], true), Solid(0xffffff), Clear, 0., 0.87),
    Plate(Ellipse(72., 26., 24., 24.), POINT, Clear, 0., 1.),
    Plate(Figure(72., 7., &[Line(76., 21.), Line(90., 26.), Line(76., 30.), Line(72., 46.), Line(68., 31.), Line(54., 26.), Line(68., 22.)], true), Solid(0xffffff), Solid(0xe7daff), 1.5, 1.),
    Plate(Ellipse(50., 50., 77., 77.), HEAT_CUT, Clear, 0., 1.),
    Plate(Ellipse(50., 50., 82., 82.), BLOOM_CUT, Clear, 0., 1.),
    Plate(Figure(43., 3., &[Line(57., 3.), Line(97., 43.), Line(97., 57.), Line(57., 97.), Line(43., 97.), Line(3., 57.), Line(3., 43.)], true), GRAPHITE, Solid(0x080710), 5., 1.),
    Plate(Figure(43.42, 5.82, &[Line(56.58, 5.82), Line(94.18, 43.42), Line(94.18, 56.58), Line(56.58, 94.18), Line(43.42, 94.18), Line(5.82, 56.58), Line(5.82, 43.42)], true), GOLD_CUT, Solid(0xffdc86), 1.88, 1.),
    Plate(Figure(5.82, 43.42, &[Line(43.42, 5.82), Line(56.58, 5.82), Line(41.54, 24.62), Line(23.68, 42.48), Line(5.82, 56.58)], true), PEARL, Clear, 0., 0.68),
    Plate(Figure(56.58, 5.82, &[Line(94.18, 43.42), Line(94.18, 56.58), Line(75.38, 41.54), Move(5.82, 56.58), Line(43.42, 94.18), Line(56.58, 94.18), Line(42.48, 75.38)], true), Solid(0x8b3804), Clear, 0., 0.8),
    Plate(Figure(56.58, 94.18, &[Line(94.18, 56.58), Line(73.5, 66.92)], true), Solid(0xffdc86), Clear, 0., 1.),
    Plate(Figure(44.47, 12.87, &[Line(55.53, 12.87), Line(87.13, 44.47), Line(87.13, 55.53), Line(55.53, 87.13), Line(44.47, 87.13), Line(12.87, 55.53), Line(12.87, 44.47)], true), AMBER_CUT, Solid(0x0a0913), 3.95, 1.),
    Plate(Figure(44.96, 16.16, &[Line(55.04, 16.16), Line(83.84, 44.96), Line(83.84, 55.04), Line(55.04, 83.84), Line(44.96, 83.84), Line(16.16, 55.04), Line(16.16, 44.96)], true), Clear, Solid(0xffdc86), 1.008, 0.62),
    Plate(Figure(14., 46., &[Line(46., 14.), Line(54., 14.), Line(39., 30.)], true), Solid(0xffffff), Clear, 0., 0.26),
    Plate(Figure(17., 57., &[Line(47., 17.), Line(57., 17.), Line(31., 54.)], true), SHINE, Clear, 0., 0.16),
    Plate(Figure(24., 62., &[Line(46., 83.), Line(54., 83.), Line(76., 62.), Line(53., 86.), Line(47., 86.)], true), Solid(0xffdc86), Clear, 0., 0.7),
    Plate(Figure(42., 29., &[Line(50., 25.), Line(58., 29.), Line(55., 56.), Line(50., 59.), Line(45., 56.), Move(50., 63.), Line(58., 70.), Line(50., 77.), Line(42., 70.)], true), Clear, Solid(0x8b3804), 3., 1.),
    Plate(Figure(42., 29., &[Line(50., 25.), Line(58., 29.), Line(55., 56.), Line(50., 59.), Line(45., 56.), Move(50., 63.), Line(58., 70.), Line(50., 77.), Line(42., 70.)], true), PEARL, Clear, 0., 1.),
    Plate(Figure(42., 29., &[Line(50., 25.), Line(58., 29.), Line(55., 56.), Line(50., 59.), Line(45., 56.), Move(50., 63.), Line(58., 70.), Line(50., 77.), Line(42., 70.)], true), Solid(0xffdc86), Clear, 0., 0.22),
    Plate(Figure(42.08, 29.21, &[Line(50., 25.25), Line(57.92, 29.21), Line(54.95, 55.94), Line(50., 58.91), Line(45.05, 55.94), Move(50., 62.87), Line(57.92, 69.8), Line(50., 76.73), Line(42.08, 69.8)], true), SHINE, Clear, 0., 0.74),
    Plate(Figure(44.68, 14.28, &[Line(55.32, 14.28), Line(85.72, 44.68), Line(85.72, 55.32), Line(55.32, 85.72), Line(44.68, 85.72), Line(14.28, 55.32), Line(14.28, 44.68)], true), AMBER_CUT, Solid(0x0a0913), 3.8, 1.),
    Plate(Figure(44.96, 16.16, &[Line(55.04, 16.16), Line(83.84, 44.96), Line(83.84, 55.04), Line(55.04, 83.84), Line(44.96, 83.84), Line(16.16, 55.04), Line(16.16, 44.96)], true), Clear, Solid(0xffdc86), 1.008, 0.62),
    Plate(Figure(41., 27., &[Line(59., 27.), Line(56., 56.), Line(44., 56.), Move(50., 61.), Line(60., 70.), Line(50., 79.), Line(40., 70.)], true), Clear, Solid(0x8b3804), 3., 1.),
    Plate(Figure(41., 27., &[Line(59., 27.), Line(56., 56.), Line(44., 56.), Move(50., 61.), Line(60., 70.), Line(50., 79.), Line(40., 70.)], true), Solid(0xffffff), Clear, 0., 1.),
    Plate(Figure(41., 27., &[Line(59., 27.), Line(56., 56.), Line(44., 56.), Move(50., 61.), Line(60., 70.), Line(50., 79.), Line(40., 70.)], true), Solid(0xffdc86), Clear, 0., 0.22),
    Plate(Figure(44., 3., &[Line(56., 3.), Line(91., 21.), Line(96., 31.), Line(96., 69.), Line(91., 79.), Line(56., 97.), Line(44., 97.), Line(9., 79.), Line(4., 69.), Line(4., 31.), Line(9., 21.)], true), GRAPHITE, Solid(0x080710), 5., 1.),
    Plate(Figure(44.36, 5.82, &[Line(55.64, 5.82), Line(88.54, 22.74), Line(93.24, 32.14), Line(93.24, 67.86), Line(88.54, 77.26), Line(55.64, 94.18), Line(44.36, 94.18), Line(11.46, 77.26), Line(6.76, 67.86), Line(6.76, 32.14), Line(11.46, 22.74)], true), JADE_CUT, Solid(0x97ffdc), 1.88, 1.),
    Plate(Figure(6.76, 32.14, &[Line(11.46, 22.74), Line(44.36, 5.82), Line(55.64, 5.82), Line(37.78, 23.68), Line(18.04, 38.72), Line(6.76, 67.86)], true), PEARL, Clear, 0., 0.68),
    Plate(Figure(55.64, 5.82, &[Line(88.54, 22.74), Line(93.24, 32.14), Line(76.32, 35.9), Move(6.76, 67.86), Line(11.46, 77.26), Line(44.36, 94.18), Line(31.2, 76.32)], true), Solid(0x025a44), Clear, 0., 0.8),
    Plate(Figure(55.64, 94.18, &[Line(88.54, 77.26), Line(93.24, 67.86), Line(66.92, 75.38)], true), Solid(0x97ffdc), Clear, 0., 1.),
    Plate(Figure(45.26, 12.87, &[Line(54.74, 12.87), Line(82.39, 27.09), Line(86.34, 34.99), Line(86.34, 65.01), Line(82.39, 72.91), Line(54.74, 87.13), Line(45.26, 87.13), Line(17.61, 72.91), Line(13.66, 65.01), Line(13.66, 34.99), Line(17.61, 27.09)], true), PINE_CUT, Solid(0x0a0913), 3.95, 1.),
    Plate(Figure(45.68, 16.16, &[Line(54.32, 16.16), Line(79.52, 29.12), Line(83.12, 36.32), Line(83.12, 63.68), Line(79.52, 70.88), Line(54.32, 83.84), Line(45.68, 83.84), Line(20.48, 70.88), Line(16.88, 63.68), Line(16.88, 36.32), Line(20.48, 29.12)], true), Clear, Solid(0x97ffdc), 1.008, 0.62),
    Plate(Figure(14., 33., &[Line(46., 14.), Line(54., 14.), Line(31., 28.), Line(15., 52.)], true), Solid(0xffffff), Clear, 0., 0.26),
    Plate(Figure(17., 57., &[Line(47., 17.), Line(57., 17.), Line(31., 54.)], true), SHINE, Clear, 0., 0.16),
    Plate(Figure(17., 66., &[Line(47., 82.), Line(53., 82.), Line(82., 66.), Line(52., 85.), Line(48., 85.)], true), Solid(0x97ffdc), Clear, 0., 0.7),
    Plate(Figure(19., 51., &[Line(28., 42.), Line(43., 56.), Line(71., 28.), Line(81., 37.), Line(44., 75.)], true), Clear, Solid(0x025a44), 3., 1.),
    Plate(Figure(19., 51., &[Line(28., 42.), Line(43., 56.), Line(71., 28.), Line(81., 37.), Line(44., 75.)], true), PEARL, Clear, 0., 1.),
    Plate(Figure(19., 51., &[Line(28., 42.), Line(43., 56.), Line(71., 28.), Line(81., 37.), Line(44., 75.)], true), Solid(0x97ffdc), Clear, 0., 0.22),
    Plate(Figure(19.31, 50.99, &[Line(28.22, 42.08), Line(43.07, 55.94), Line(70.79, 28.22), Line(80.69, 37.13), Line(44.06, 74.75)], true), SHINE, Clear, 0., 0.74),
    Plate(Figure(45.44, 14.28, &[Line(54.56, 14.28), Line(81.16, 27.96), Line(84.96, 35.56), Line(84.96, 64.44), Line(81.16, 72.04), Line(54.56, 85.72), Line(45.44, 85.72), Line(18.84, 72.04), Line(15.04, 64.44), Line(15.04, 35.56), Line(18.84, 27.96)], true), PINE_CUT, Solid(0x0a0913), 3.8, 1.),
    Plate(Figure(45.68, 16.16, &[Line(54.32, 16.16), Line(79.52, 29.12), Line(83.12, 36.32), Line(83.12, 63.68), Line(79.52, 70.88), Line(54.32, 83.84), Line(45.68, 83.84), Line(20.48, 70.88), Line(16.88, 63.68), Line(16.88, 36.32), Line(20.48, 29.12)], true), Clear, Solid(0x97ffdc), 1.008, 0.62),
    Plate(Figure(16., 50., &[Line(28., 38.), Line(43., 53.), Line(71., 25.), Line(84., 37.), Line(43., 78.)], true), Clear, Solid(0x025a44), 3., 1.),
    Plate(Figure(16., 50., &[Line(28., 38.), Line(43., 53.), Line(71., 25.), Line(84., 37.), Line(43., 78.)], true), Solid(0xffffff), Clear, 0., 1.),
    Plate(Figure(16., 50., &[Line(28., 38.), Line(43., 53.), Line(71., 25.), Line(84., 37.), Line(43., 78.)], true), Solid(0x97ffdc), Clear, 0., 0.22),
    Plate(Figure(30., 4., &[Line(70., 4.), Line(96., 30.), Line(96., 70.), Line(70., 96.), Line(30., 96.), Line(4., 70.), Line(4., 30.)], true), GRAPHITE, Solid(0x080710), 5., 1.),
    Plate(Figure(31.2, 6.76, &[Line(68.8, 6.76), Line(93.24, 31.2), Line(93.24, 68.8), Line(68.8, 93.24), Line(31.2, 93.24), Line(6.76, 68.8), Line(6.76, 31.2)], true), RUBY, Solid(0xff98a9), 1.88, 1.),
    Plate(Figure(6.76, 31.2, &[Line(31.2, 6.76), Line(68.8, 6.76), Line(37.78, 19.92), Line(21.8, 36.84), Line(6.76, 68.8)], true), PEARL, Clear, 0., 0.68),
    Plate(Figure(68.8, 6.76, &[Line(93.24, 31.2), Line(93.24, 68.8), Line(76.32, 43.42), Move(6.76, 68.8), Line(31.2, 93.24), Line(68.8, 93.24), Line(40.6, 78.2)], true), Solid(0x790824), Clear, 0., 0.8),
    Plate(Figure(68.8, 93.24, &[Line(93.24, 68.8), Line(74.44, 66.92)], true), Solid(0xff98a9), Clear, 0., 1.),
    Plate(Figure(34.2, 13.66, &[Line(65.8, 13.66), Line(86.34, 34.2), Line(86.34, 65.8), Line(65.8, 86.34), Line(34.2, 86.34), Line(13.66, 65.8), Line(13.66, 34.2)], true), GARNET_CUT, Solid(0x0a0913), 3.95, 1.),
    Plate(Figure(35.6, 16.88, &[Line(64.4, 16.88), Line(83.12, 35.6), Line(83.12, 64.4), Line(64.4, 83.12), Line(35.6, 83.12), Line(16.88, 64.4), Line(16.88, 35.6)], true), Clear, Solid(0xff98a9), 1.008, 0.62),
    Plate(Figure(14., 34., &[Line(34., 14.), Line(66., 14.), Line(34., 23.), Line(14., 51.)], true), Solid(0xffffff), Clear, 0., 0.26),
    Plate(Figure(17., 57., &[Line(47., 17.), Line(57., 17.), Line(31., 54.)], true), SHINE, Clear, 0., 0.16),
    Plate(Figure(19., 66., &[Line(36., 82.), Line(64., 82.), Line(81., 66.), Line(65., 85.), Line(35., 85.)], true), Solid(0xff98a9), Clear, 0., 0.7),
    Plate(Figure(27., 42., &[Line(73., 42.), Line(78., 47.), Line(78., 53.), Line(73., 58.), Line(27., 58.), Line(22., 53.), Line(22., 47.)], true), Clear, Solid(0x790824), 3., 1.),
    Plate(Figure(27., 42., &[Line(73., 42.), Line(78., 47.), Line(78., 53.), Line(73., 58.), Line(27., 58.), Line(22., 53.), Line(22., 47.)], true), PEARL, Clear, 0., 1.),
    Plate(Figure(27., 42., &[Line(73., 42.), Line(78., 47.), Line(78., 53.), Line(73., 58.), Line(27., 58.), Line(22., 53.), Line(22., 47.)], true), Solid(0xff98a9), Clear, 0., 0.22),
    Plate(Figure(27.23, 42.08, &[Line(72.77, 42.08), Line(77.72, 47.03), Line(77.72, 52.97), Line(72.77, 57.92), Line(27.23, 57.92), Line(22.28, 52.97), Line(22.28, 47.03)], true), SHINE, Clear, 0., 0.74),
    Plate(Figure(34.8, 15.04, &[Line(65.2, 15.04), Line(84.96, 34.8), Line(84.96, 65.2), Line(65.2, 84.96), Line(34.8, 84.96), Line(15.04, 65.2), Line(15.04, 34.8)], true), GARNET_CUT, Solid(0x0a0913), 3.8, 1.),
    Plate(Figure(35.6, 16.88, &[Line(64.4, 16.88), Line(83.12, 35.6), Line(83.12, 64.4), Line(64.4, 83.12), Line(35.6, 83.12), Line(16.88, 64.4), Line(16.88, 35.6)], true), Clear, Solid(0xff98a9), 1.008, 0.62),
    Plate(Figure(25., 40., &[Line(75., 40.), Line(80., 45.), Line(80., 55.), Line(75., 60.), Line(25., 60.), Line(20., 55.), Line(20., 45.)], true), Clear, Solid(0x790824), 3., 1.),
    Plate(Figure(25., 40., &[Line(75., 40.), Line(80., 45.), Line(80., 55.), Line(75., 60.), Line(25., 60.), Line(20., 55.), Line(20., 45.)], true), Solid(0xffffff), Clear, 0., 1.),
    Plate(Figure(25., 40., &[Line(75., 40.), Line(80., 45.), Line(80., 55.), Line(75., 60.), Line(25., 60.), Line(20., 55.), Line(20., 45.)], true), Solid(0xff98a9), Clear, 0., 0.22),
    // Connector paths use the same inset, scale and transforms as Optic.
    Plate(Figure(50.0, 18.792, &[Curve(32.32, 18.792, 18.0, 33.12, 18.0, 50.792), Curve(18.0, 64.9333, 27.168, 76.9253, 39.88, 81.152), Curve(41.48, 81.4533, 42.0667, 80.464, 42.0667, 79.6133), Curve(42.0667, 78.8533, 42.04, 76.84, 42.0267, 74.1733), Curve(33.1253, 76.104, 31.248, 69.88, 31.248, 69.88), Curve(29.792, 66.1867, 27.688, 65.2, 27.688, 65.2), Curve(24.7893, 63.216, 27.912, 63.256, 27.912, 63.256), Curve(31.1253, 63.48, 32.8133, 66.552, 32.8133, 66.552), Curve(35.6667, 71.4453, 40.304, 70.032, 42.1333, 69.2133), Curve(42.4213, 67.144, 43.2453, 65.7333, 44.16, 64.9333), Curve(37.0533, 64.1333, 29.584, 61.3813, 29.584, 49.12), Curve(29.584, 45.6267, 30.824, 42.7733, 32.8773, 40.5333), Curve(32.5173, 39.7253, 31.4373, 36.472, 33.1573, 32.064), Curve(33.1573, 32.064, 35.8373, 31.2053, 41.9573, 35.344), Curve(44.5173, 34.632, 47.2373, 34.28, 49.9573, 34.264), Curve(52.6773, 34.28, 55.3973, 34.632, 57.9573, 35.344), Curve(64.0373, 31.2053, 66.7173, 32.064, 66.7173, 32.064), Curve(68.4373, 36.472, 67.3573, 39.7253, 67.0373, 40.5333), Curve(69.0773, 42.7733, 70.3173, 45.6267, 70.3173, 49.12), Curve(70.3173, 61.4133, 62.8373, 64.12, 55.7173, 64.9067), Curve(56.8373, 65.8667, 57.8773, 67.8293, 57.8773, 70.8267), Curve(57.8773, 75.1093, 57.8373, 78.5493, 57.8373, 79.5893), Curve(57.8373, 80.4293, 58.3973, 81.4293, 60.0373, 81.1093), Curve(72.84, 76.912, 82.0, 64.912, 82.0, 50.792), Curve(82.0, 33.12, 67.672, 18.792, 50.0, 18.792)], false), Solid(0xffffff), Clear, 0.0, 1.),
    Plate(Figure(15.5, 31.8875, &[Line(28.035, 41.375), Line(28.035, 75.875), Line(20.2438, 75.875), Curve(18.9883, 75.8827, 17.7816, 75.3893, 16.8911, 74.5042), Curve(16.0007, 73.6191, 15.5, 72.4155, 15.5, 71.16), Line(15.5, 31.8875)], true), Solid(0x4285f4), Clear, 0.0, 1.),
    Plate(Figure(71.965, 41.375, &[Line(84.5, 31.8875), Line(84.5, 71.16), Curve(84.5, 73.764, 82.389, 75.875, 79.785, 75.875), Line(71.965, 75.875), Line(71.965, 41.375)], true), Solid(0x34a853), Clear, 0.0, 1.),
    Plate(Figure(28.035, 28.8113, &[Line(50.0, 45.285), Line(71.965, 28.8112), Line(71.965, 44.5087), Line(50.0, 60.9825), Line(28.035, 44.5087), Line(28.035, 28.8113)], true), Solid(0xea4335), Clear, 0.0, 1.),
    Plate(Figure(71.965, 28.8113, &[Line(73.23, 27.0), Curve(75.3644, 25.3992, 78.22, 25.1417, 80.6063, 26.3349), Curve(82.9926, 27.528, 84.5, 29.967, 84.5, 32.635), Line(84.5, 35.1075), Line(71.965, 44.5087), Line(71.965, 28.8113)], true), Solid(0xfbbc04), Clear, 0.0, 1.),
    Plate(Figure(15.5, 35.1075, &[Line(15.5, 32.635), Curve(15.5, 29.967, 17.0074, 27.528, 19.3937, 26.3349), Curve(21.78, 25.1417, 24.6356, 25.3992, 26.77, 27.0), Line(28.035, 28.8113), Line(28.035, 44.5087), Line(15.5, 35.1075)], true), Solid(0xc5221f), Clear, 0.0, 1.),
    Plate(Figure(31.0417, 17.5, &[Line(68.9583, 17.5), Curve(76.4372, 17.5, 82.5, 23.5628, 82.5, 31.0417), Line(82.5, 68.9583), Curve(82.5, 76.4372, 76.4372, 82.5, 68.9583, 82.5), Line(31.0417, 82.5), Curve(23.5628, 82.5, 17.5, 76.4372, 17.5, 68.9583), Line(17.5, 31.0417), Curve(17.5, 23.5628, 23.5628, 17.5, 31.0417, 17.5)], true), Solid(0x008461), Clear, 0.0, 1.),
    Plate(Figure(28.3333, 25.625, &[Line(41.875, 25.625), Line(41.875, 30.7708), Line(34.0208, 30.7708), Curve(37.4514, 34.5625, 39.2569, 39.7083, 39.4375, 46.2083), Line(34.1562, 46.2083), Curve(34.066, 40.9722, 32.125, 35.9167, 28.3333, 31.0417), Line(28.3333, 25.625), Move(28.3333, 74.375), Line(41.875, 74.375), Line(41.875, 69.2292), Line(34.0208, 69.2292), Curve(37.4514, 65.4375, 39.2569, 60.2917, 39.4375, 53.7917), Line(34.1562, 53.7917), Curve(34.066, 59.0278, 32.125, 64.0833, 28.3333, 68.9583), Line(28.3333, 74.375), Move(71.6667, 25.625), Line(58.125, 25.625), Line(58.125, 30.7708), Line(65.9792, 30.7708), Curve(62.5486, 34.5625, 60.7431, 39.7083, 60.5625, 46.2083), Line(65.8438, 46.2083), Curve(65.934, 40.9722, 67.875, 35.9167, 71.6667, 31.0417), Line(71.6667, 25.625), Move(71.6667, 74.375), Line(58.125, 74.375), Line(58.125, 69.2292), Line(65.9792, 69.2292), Curve(62.5486, 65.4375, 60.7431, 60.2917, 60.5625, 53.7917), Line(65.8438, 53.7917), Curve(65.934, 59.0278, 67.875, 64.0833, 71.6667, 68.9583), Line(71.6667, 74.375)], true), Solid(0xffffff), Clear, 0.0, 1.),
    Plate(Figure(47.9333, 26.75, &[Curve(47.9333, 22.8265, 44.7527, 19.6458, 40.8292, 19.6458), Curve(36.9056, 19.6458, 33.725, 22.8265, 33.725, 26.75), Curve(33.725, 30.6735, 36.9056, 33.8542, 40.8292, 33.8542), Line(47.9333, 33.8542), Line(47.9333, 26.75)], true), Solid(0x36c5f0), Clear, 0.0, 1.),
    Plate(Figure(26.2333, 35.9467, &[Line(41.3458, 35.9467), Curve(44.984, 35.9467, 47.9333, 38.896, 47.9333, 42.5342), Curve(47.9333, 46.1723, 44.984, 49.1217, 41.3458, 49.1217), Line(26.2333, 49.1217), Curve(22.5952, 49.1217, 19.6458, 46.1723, 19.6458, 42.5342), Curve(19.6458, 38.896, 22.5952, 35.9467, 26.2333, 35.9467)], true), Solid(0x36c5f0), Clear, 0.0, 1.),
    Plate(Figure(73.25, 47.9333, &[Curve(77.1735, 47.9333, 80.3542, 44.7527, 80.3542, 40.8292), Curve(80.3542, 36.9056, 77.1735, 33.725, 73.25, 33.725), Curve(69.3265, 33.725, 66.1458, 36.9056, 66.1458, 40.8292), Line(66.1458, 47.9333), Line(73.25, 47.9333)], true), Solid(0x2eb67d), Clear, 0.0, 1.),
    Plate(Figure(64.0533, 26.2333, &[Line(64.0533, 41.3458), Curve(64.0533, 44.984, 61.104, 47.9333, 57.4658, 47.9333), Curve(53.8277, 47.9333, 50.8783, 44.984, 50.8783, 41.3458), Line(50.8783, 26.2333), Curve(50.8783, 22.5952, 53.8277, 19.6458, 57.4658, 19.6458), Curve(61.104, 19.6458, 64.0533, 22.5952, 64.0533, 26.2333)], true), Solid(0x2eb67d), Clear, 0.0, 1.),
    Plate(Figure(52.0667, 73.25, &[Curve(52.0667, 77.1735, 55.2473, 80.3542, 59.1708, 80.3542), Curve(63.0944, 80.3542, 66.275, 77.1735, 66.275, 73.25), Curve(66.275, 69.3265, 63.0944, 66.1458, 59.1708, 66.1458), Line(52.0667, 66.1458), Line(52.0667, 73.25)], true), Solid(0xecb22e), Clear, 0.0, 1.),
    Plate(Figure(73.7667, 64.0533, &[Line(58.6542, 64.0533), Curve(55.016, 64.0533, 52.0667, 61.104, 52.0667, 57.4658), Curve(52.0667, 53.8277, 55.016, 50.8783, 58.6542, 50.8783), Line(73.7667, 50.8783), Curve(77.4048, 50.8783, 80.3542, 53.8277, 80.3542, 57.4658), Curve(80.3542, 61.104, 77.4048, 64.0533, 73.7667, 64.0533)], true), Solid(0xecb22e), Clear, 0.0, 1.),
    Plate(Figure(26.75, 52.0667, &[Curve(22.8265, 52.0667, 19.6458, 55.2473, 19.6458, 59.1708), Curve(19.6458, 63.0944, 22.8265, 66.275, 26.75, 66.275), Curve(30.6735, 66.275, 33.8542, 63.0944, 33.8542, 59.1708), Line(33.8542, 52.0667), Line(26.75, 52.0667)], true), Solid(0xe01e5a), Clear, 0.0, 1.),
    Plate(Figure(35.9467, 73.7667, &[Line(35.9467, 58.6542), Curve(35.9467, 55.016, 38.896, 52.0667, 42.5342, 52.0667), Curve(46.1723, 52.0667, 49.1217, 55.016, 49.1217, 58.6542), Line(49.1217, 73.7667), Curve(49.1217, 77.4048, 46.1723, 80.3542, 42.5342, 80.3542), Curve(38.896, 80.3542, 35.9467, 77.4048, 35.9467, 73.7667)], true), Solid(0xe01e5a), Clear, 0.0, 1.),
    Plate(Figure(74.2579, 27.7452, &[Curve(69.7197, 25.6621, 64.9303, 24.1765, 60.0097, 23.3259), Curve(59.918, 23.3088, 59.8257, 23.3524, 59.7807, 23.4341), Curve(59.1653, 24.5287, 58.4837, 25.9565, 58.0065, 27.0785), Curve(52.6262, 26.2729, 47.2732, 26.2729, 42.0034, 27.0785), Curve(41.5262, 25.9314, 40.8198, 24.5287, 40.2017, 23.4341), Curve(40.1549, 23.3545, 40.064, 23.3117, 39.9728, 23.3262), Curve(35.0517, 24.1749, 30.262, 25.6602, 25.7243, 27.745), Curve(25.6855, 27.7615, 25.6528, 27.7898, 25.6307, 27.8257), Curve(16.5558, 41.3836, 14.0696, 54.608, 15.2893, 67.6686), Curve(15.2963, 67.7332, 15.3291, 67.7922, 15.3803, 67.8322), Curve(21.3677, 72.2294, 27.1675, 74.8987, 32.8596, 76.668), Curve(32.9503, 76.695, 33.0482, 76.6629, 33.1052, 76.5875), Curve(34.4515, 74.7488, 35.6517, 72.8098, 36.681, 70.771), Curve(36.7097, 70.7146, 36.7128, 70.6486, 36.6896, 70.5897), Curve(36.6664, 70.5308, 36.6191, 70.4846, 36.5597, 70.4627), Curve(34.6557, 69.7406, 32.843, 68.86, 31.0991, 67.8602), Curve(31.0345, 67.8223, 30.9931, 67.7547, 30.9887, 67.6799), Curve(30.9842, 67.6051, 31.0173, 67.5331, 31.077, 67.4878), Curve(31.4439, 67.2127, 31.8111, 66.9269, 32.1614, 66.6378), Curve(32.2249, 66.5855, 32.3126, 66.5736, 32.3877, 66.6072), Curve(43.8438, 71.8377, 56.246, 71.8377, 67.5668, 66.6072), Curve(67.642, 66.5714, 67.7312, 66.5822, 67.7957, 66.6349), Curve(68.1463, 66.9237, 68.5132, 67.2127, 68.8831, 67.4878), Curve(68.9429, 67.5326, 68.9764, 67.6043, 68.9725, 67.679), Curve(68.9687, 67.7536, 68.9279, 67.8214, 68.8638, 67.8599), Curve(67.1193, 68.8788, 65.2919, 69.7486, 63.4009, 70.4598), Curve(63.3415, 70.4825, 63.2946, 70.5295, 63.272, 70.5889), Curve(63.2493, 70.6483, 63.253, 70.7145, 63.2822, 70.771), Curve(64.3334, 72.8069, 65.5336, 74.7459, 66.8551, 76.5845), Curve(66.9105, 76.6623, 67.0094, 76.6959, 67.1007, 76.668), Curve(72.8203, 74.8984, 78.6201, 72.2291, 84.6074, 67.8322), Curve(84.6596, 67.7942, 84.6928, 67.7355, 84.6987, 67.6712), Curve(86.1582, 52.5716, 82.254, 39.4557, 74.3489, 27.8284), Curve(74.3295, 27.7906, 74.2972, 27.761, 74.2579, 27.745), Line(74.2579, 27.7452), Move(38.3917, 59.716), Curve(34.9427, 59.716, 32.1007, 56.5494, 32.1007, 52.6606), Curve(32.1007, 48.7721, 34.8876, 45.6055, 38.392, 45.6055), Curve(41.9235, 45.6055, 44.7377, 48.7998, 44.6826, 52.6609), Curve(44.6826, 56.5494, 41.8957, 59.716, 38.3917, 59.716), Move(61.6515, 59.716), Curve(58.2025, 59.716, 55.3605, 56.5494, 55.3605, 52.6606), Curve(55.3605, 48.7721, 58.1471, 45.6055, 61.6515, 45.6055), Curve(65.183, 45.6055, 67.9973, 48.7998, 67.9422, 52.6609), Curve(67.9422, 56.5494, 65.183, 59.716, 61.6515, 59.716)], true), Solid(0x8492ff), Clear, 0.0, 1.),
    Plate(Figure(26.8352, 30.1242, &[Curve(32.6268, 23.3737, 41.0801, 19.4924, 49.9746, 19.5), Curve(66.836, 19.5, 80.5, 33.164, 80.5, 50.0229), Curve(80.5, 59.2745, 76.3825, 67.568, 69.8758, 73.1647), Line(26.8378, 30.1242), Line(26.8352, 30.1242), Move(24.1182, 33.7994), Line(66.198, 75.8792), Curve(64.8662, 76.718, 63.4657, 77.4551, 62.0043, 78.0803), Line(21.9171, 37.9957), Curve(22.5449, 36.5343, 23.282, 35.1338, 24.1182, 33.802), Line(24.1182, 33.7994), Move(20.3184, 42.7893), Line(57.2107, 79.6816), Curve(55.4061, 80.1188, 53.5431, 80.3983, 51.6317, 80.5), Line(19.5, 48.3683), Curve(19.6, 46.4873, 19.8739, 44.6197, 20.3184, 42.7893), Move(19.8863, 55.1469), Line(44.8531, 80.1162), Curve(32.0757, 77.9331, 22.0669, 67.9243, 19.8838, 55.1469), Line(19.8863, 55.1469)], true), Solid(0xb1b6ff), Clear, 0.0, 1.),
    Plate(Figure(21.25, 25.0, &[Line(62.5, 22.5), Line(79.0, 33.5), Line(79.0, 73.5), Line(35.0, 78.5), Line(21.25, 65.0), Line(21.25, 25.0)], true), Solid(0xffffff), Clear, 0.0, 1.),
    Plate(Figure(31.1475, 30.52, &[Curve(33.0125, 32.035, 33.7125, 31.92, 37.2175, 31.685), Line(70.255, 29.7025), Curve(70.955, 29.7025, 70.3725, 29.0025, 70.14, 28.8875), Line(64.65, 24.92), Curve(63.6, 24.105, 62.1975, 23.17, 59.5125, 23.4025), Line(27.525, 25.7375), Curve(26.36, 25.8525, 26.125, 26.4375, 26.59, 26.9025), Line(31.1475, 30.52), Move(33.13, 38.22), Line(33.13, 72.98), Curve(33.13, 74.8475, 34.0625, 75.5475, 36.165, 75.43), Line(72.4725, 73.33), Curve(74.575, 73.215, 74.81, 71.93, 74.81, 70.4125), Line(74.81, 35.885), Curve(74.81, 34.37, 74.2275, 33.5525, 72.94, 33.6675), Line(34.9975, 35.885), Curve(33.5975, 36.0025, 33.13, 36.7025, 33.13, 38.2175), Line(33.13, 38.22), Move(68.9725, 40.0825), Curve(69.205, 41.1325, 68.9725, 42.1825, 67.9225, 42.3025), Line(66.1725, 42.6525), Line(66.1725, 68.3125), Curve(64.6525, 69.13, 63.2525, 69.5975, 62.085, 69.5975), Curve(60.215, 69.5975, 59.7475, 69.0125, 58.3475, 67.265), Line(46.905, 49.3), Line(46.905, 66.68), Line(50.525, 67.5), Curve(50.525, 67.5, 50.525, 69.6, 47.605, 69.6), Line(39.55, 70.065), Curve(39.3175, 69.6, 39.55, 68.4325, 40.3675, 68.2), Line(42.4675, 67.6175), Line(42.4675, 44.635), Line(39.555, 44.4), Curve(39.32, 43.35, 39.905, 41.835, 41.5375, 41.7175), Line(50.1775, 41.135), Line(62.0875, 59.3325), Line(62.0875, 43.2325), Line(59.05, 42.885), Curve(58.8175, 41.6, 59.75, 40.6675, 60.9175, 40.5525), Line(68.9725, 40.0825), Move(24.84, 22.5875), Line(58.115, 20.1375), Curve(62.2, 19.7875, 63.2525, 20.02, 65.82, 21.8875), Line(76.4425, 29.3525), Curve(78.1925, 30.635, 78.7775, 30.985, 78.7775, 32.385), Line(78.7775, 73.33), Curve(78.7775, 75.895, 77.845, 77.415, 74.5775, 77.645), Line(35.9325, 79.98), Curve(33.4825, 80.0975, 32.3125, 79.7475, 31.0275, 78.1125), Line(23.205, 67.9625), Curve(21.805, 66.095, 21.2225, 64.6975, 21.2225, 63.0625), Line(21.2225, 26.6675), Curve(21.2225, 24.57, 22.1575, 22.8175, 24.84, 22.5875)], true), Solid(0x141416), Clear, 0.0, 1.),
    Plate(Figure(25.0, 25.0, &[Line(72.5, 25.0), Line(72.5, 72.5), Line(25.0, 72.5), Line(25.0, 25.0)], true), Solid(0xffffff), Clear, 0.0, 1.),
    Plate(Figure(20.0, 32.5, &[Line(20.0, 24.5), Curve(20.0, 21.5, 21.6667, 20.0, 25.0, 20.0), Line(67.5, 20.0), Line(67.5, 32.5), Line(20.0, 32.5)], true), Solid(0x4285f4), Clear, 0.0, 1.),
    Plate(Figure(20.0, 32.5, &[Line(32.5, 32.5), Line(32.5, 67.5), Line(20.0, 67.5), Line(20.0, 32.5)], true), Solid(0x1967d2), Clear, 0.0, 1.),
    Plate(Figure(20.0, 67.5, &[Line(32.5, 67.5), Line(32.5, 80.0), Line(24.5, 80.0), Curve(21.5, 80.0, 20.0, 78.3333, 20.0, 75.0), Line(20.0, 67.5)], true), Solid(0x188038), Clear, 0.0, 1.),
    Plate(Figure(32.5, 67.5, &[Line(67.5, 67.5), Line(67.5, 80.0), Line(32.5, 80.0), Line(32.5, 67.5)], true), Solid(0x34a853), Clear, 0.0, 1.),
    Plate(Figure(67.5, 67.5, &[Line(80.0, 67.5), Line(67.5, 80.0), Line(67.5, 67.5)], true), Solid(0xea4335), Clear, 0.0, 1.),
    Plate(Figure(67.5, 20.0, &[Line(75.5, 20.0), Curve(78.5, 20.0, 80.0, 21.6667, 80.0, 25.0), Line(80.0, 32.5), Line(67.5, 32.5), Line(67.5, 20.0)], true), Solid(0xd93025), Clear, 0.0, 1.),
    Plate(Figure(67.5, 32.5, &[Line(80.0, 32.5), Line(80.0, 67.5), Line(67.5, 67.5), Line(67.5, 32.5)], true), Solid(0xfbbc04), Clear, 0.0, 1.),
    Plate(Figure(37.625, 42.45, &[Curve(38.5417, 40.0667, 40.4167, 38.875, 43.25, 38.875), Curve(49.5, 38.875, 51.375, 46.875, 45.6, 49.25), Curve(51.925, 50.875, 50.05, 60.8, 43.2, 60.8), Curve(40.0667, 60.8, 38.0833, 59.3667, 37.25, 56.5)], false), Clear, Solid(0x1a73e8), 3.5, 1.),
    Plate(Figure(42.25, 49.325, &[Line(45.125, 49.325), Move(53.0, 44.25), Line(59.125, 39.675), Line(59.125, 61.5)], false), Clear, Solid(0x1a73e8), 3.5, 1.),
    Plate(Figure(52.1738, 34.6035, &[Line(60.5647, 24.2415), Move(64.6081, 44.6726), Line(72.999, 34.3107), Move(43.2872, 58.2896), Line(34.8963, 68.6515)], false), Clear, FACE, 6.6667, 1.),
    Plate(Figure(43.8842, 27.8907, &[Line(72.8977, 51.3854), Line(69.5413, 55.5301), Line(67.4689, 53.852), Line(62.4343, 60.0691), Curve(56.8733, 66.9364, 46.7982, 67.9954, 39.9309, 62.4343), Curve(33.0636, 56.8733, 32.0046, 46.7982, 37.5657, 39.9309), Line(42.6002, 33.7137), Line(40.5278, 32.0355), Line(43.8842, 27.8907)], true), PLUME, Solid(0xe5daff), 2.9333, 1.),
    Plate(Figure(45.0668, 39.1425, &[Line(41.7104, 43.2872), Curve(38.3541, 47.432, 38.7483, 51.1826, 42.893, 54.539)], false), Clear, Solid(0xffffff), 3.2, 0.75),
];

#[rustfmt::skip]
const FACE: Paint = Linear(0.22,1.,&[(0.,0xe7feff,1.),(0.3333,0xffffff,1.),(0.6667,0xd6ceff,1.),(1.,0x9c86fc,1.)]);
#[rustfmt::skip]
const PLUME: Paint = Linear(0.26,1.,&[(0.,0xfffdf7,1.),(0.25,0xe0d0ff,1.),(0.5,0xa38aff,1.),(0.75,0x5640b8,1.),(1.,0x191832,1.)]);
pub(super) const LOGO_GITHUB: std::ops::Range<usize> = 331..332;
pub(super) const LOGO_GMAIL: std::ops::Range<usize> = 332..337;
pub(super) const LOGO_CONTEXT7: std::ops::Range<usize> = 337..339;
pub(super) const LOGO_SLACK: std::ops::Range<usize> = 339..347;
pub(super) const LOGO_DISCORD: std::ops::Range<usize> = 347..348;
pub(super) const LOGO_LINEAR: std::ops::Range<usize> = 348..349;
pub(super) const LOGO_NOTION: std::ops::Range<usize> = 349..351;
pub(super) const LOGO_CALENDAR: std::ops::Range<usize> = 351..361;
pub(super) const LOGO_CUSTOMMCP: std::ops::Range<usize> = 361..364;

#[rustfmt::skip]
const GOLD_CUT: Paint = Linear(0.4, 1., &[(0., 0xfffce2, 1.), (0.25, 0xffdb88, 1.), (0.5, 0xffad34, 1.), (0.75, 0xbe5711, 1.), (1., 0xffbb4a, 1.)]);
#[rustfmt::skip]
const AMBER_CUT: Paint = Radial(0.33, 0.05, 1., &[(0., 0xcd7213, 1.), (0.3333, 0x763600, 1.), (0.6667, 0x3f1b06, 1.), (1., 0x1b0d03, 1.)]);
#[rustfmt::skip]
const JADE_CUT: Paint = Linear(0.4, 1., &[(0., 0xe0fff7, 1.), (0.25, 0x69fbcc, 1.), (0.5, 0x16c491, 1.), (0.75, 0x076551, 1.), (1., 0x5bf1bb, 1.)]);
#[rustfmt::skip]
const PINE_CUT: Paint = Radial(0.32, 0.08, 1., &[(0., 0x148e76, 1.), (0.3333, 0x075544, 1.), (0.6667, 0x05392e, 1.), (1., 0x041914, 1.)]);
#[rustfmt::skip]
const GARNET_CUT: Paint = Radial(0.3, 0.12, 1., &[(0., 0xcc234c, 1.), (0.3333, 0x85092f, 1.), (0.6667, 0x580722, 1.), (1., 0x280819, 1.)]);
#[rustfmt::skip]
const HEAT_CUT: Paint = Radial(0.5, 0.5, 0.5, &[(0., 0xffd579, 1.), (0.5, 0xffb03d, 0.5882), (1., 0xff9300, 0.)]);
#[rustfmt::skip]
const BLOOM_CUT: Paint = Radial(0.5, 0.5, 0.5, &[(0., 0xedfff8, 1.), (0.5, 0x52ffbf, 0.6196), (1., 0x08e19c, 0.)]);
pub(super) const BRAND_FRAME: std::ops::Range<usize> = 240..246;
pub(super) const LOGO_CLAUDE: std::ops::Range<usize> = 246..247;
pub(super) const LOGO_CODEX: std::ops::Range<usize> = 247..248;
pub(super) const LOGO_OPENCODE: std::ops::Range<usize> = 248..251;
pub(super) const LOGO_KIRO: std::ops::Range<usize> = 251..254;
pub(super) const LOGO_CURSOR: std::ops::Range<usize> = 254..260;
pub(super) const LOGO_T3CODE: std::ops::Range<usize> = 260..261;
pub(super) const LOGO_ORCA: std::ops::Range<usize> = 261..262;
pub(super) const ORBIT_SOCKET: std::ops::Range<usize> = 262..266;
pub(super) const ORBIT_VANE: std::ops::Range<usize> = 266..270;
pub(super) const ORBIT_SPARK: std::ops::Range<usize> = 270..272;
pub(super) const WAIT_HEAT: std::ops::Range<usize> = 272..273;
pub(super) const DONE_FLASH: std::ops::Range<usize> = 273..274;
pub(super) const WAITING_RIM: std::ops::Range<usize> = 274..279;
pub(super) const WAITING_SIGN: std::ops::Range<usize> = 279..288;
pub(super) const WAITING_MICRO: std::ops::Range<usize> = 288..293;
pub(super) const COMPLETED_RIM: std::ops::Range<usize> = 293..298;
pub(super) const COMPLETED_SIGN: std::ops::Range<usize> = 298..307;
pub(super) const COMPLETED_MICRO: std::ops::Range<usize> = 307..312;
pub(super) const ERROR_RIM: std::ops::Range<usize> = 312..317;
pub(super) const ERROR_SIGN: std::ops::Range<usize> = 317..326;
pub(super) const ERROR_MICRO: std::ops::Range<usize> = 326..331;

pub(super) const FOCUS_EYE: std::ops::Range<usize> = 207..215;
pub(super) const GUARD: std::ops::Range<usize> = 215..221;
pub(super) const ON_DEVICE: std::ops::Range<usize> = 221..234;
pub(super) const QUILL: std::ops::Range<usize> = 234..240;
pub(super) const DIAL: std::ops::Range<usize> = 198..203;
pub(super) const SYNC_ARC: std::ops::Range<usize> = 203..204;
pub(super) const SYNC_ROW: std::ops::Range<usize> = 204..206;
pub(super) const SIDE: std::ops::Range<usize> = 206..207;
pub(super) const RAY: std::ops::Range<usize> = 183..184;
pub(super) const SUN: std::ops::Range<usize> = 184..187;
pub(super) const CRESCENT: std::ops::Range<usize> = 187..189;
pub(super) const STAR: std::ops::Range<usize> = 189..190;
pub(super) const CLOUD: std::ops::Range<usize> = 190..194;
pub(super) const DROP: std::ops::Range<usize> = 194..195;
pub(super) const BOLT: std::ops::Range<usize> = 195..196;
pub(super) const CRYSTAL: std::ops::Range<usize> = 196..197;
pub(super) const MIST: std::ops::Range<usize> = 197..198;

pub(super) const CAPSULE_PLATE: std::ops::Range<usize> = 0..7;
pub(super) const FILAMENT_PLATE: std::ops::Range<usize> = 7..12;
pub(super) const CAPSULE_LIP_PLATE: std::ops::Range<usize> = 12..14;
pub(super) const PRISM_GLOW_PLATE: std::ops::Range<usize> = 14..15;
pub(super) const PETALS_PLATE: std::ops::Range<usize> = 15..17;
pub(super) const PRISM_PLATE: std::ops::Range<usize> = 17..32;
pub(super) const GLEAM_PLATE: std::ops::Range<usize> = 32..34;
pub(super) const ORBIT_PLATE: std::ops::Range<usize> = 34..35;
pub(super) const ORBIT_BACK_PLATE: std::ops::Range<usize> = 35..36;
pub(super) const SPHERE_PLATE: std::ops::Range<usize> = 36..39;
pub(super) const MERIDIANS_PLATE: std::ops::Range<usize> = 39..46;
pub(super) const RADAR_PLATE: std::ops::Range<usize> = 46..51;
pub(super) const ORBIT_FRONT_PLATE: std::ops::Range<usize> = 51..54;
pub(super) const POLAR_GLINT_PLATE: std::ops::Range<usize> = 54..56;
pub(super) const HALO_PLATE: std::ops::Range<usize> = 56..57;
pub(super) const JEWEL_PLATE: std::ops::Range<usize> = 57..82;
pub(super) const CAUSTIC_PLATE: std::ops::Range<usize> = 82..84;
pub(super) const CROWN_PLATE: std::ops::Range<usize> = 84..87;
pub(super) const BARREL_PLATE: std::ops::Range<usize> = 87..90;
pub(super) const MINUTE_PLATE: std::ops::Range<usize> = 90..91;
pub(super) const SECOND_PLATE: std::ops::Range<usize> = 91..92;
pub(super) const SHUTTER_PLATE: std::ops::Range<usize> = 92..94;
pub(super) const BLADE_PLATE: std::ops::Range<usize> = 94..97;
pub(super) const BEVEL_PLATE: std::ops::Range<usize> = 97..99;
pub(super) const TALLY_PLATE: std::ops::Range<usize> = 99..107;
pub(super) const SWEEP_PLATE: std::ops::Range<usize> = 107..110;
pub(super) const ARC_PLATE: std::ops::Range<usize> = 110..111;
pub(super) const FRAME_PLATE: std::ops::Range<usize> = 111..122;
pub(super) const BRACKET_PLATE: std::ops::Range<usize> = 122..123;
pub(super) const BLOOM_PLATE: std::ops::Range<usize> = 123..124;
pub(super) const PLAY_PLATE: std::ops::Range<usize> = 124..130;
pub(super) const FILM_LIP_PLATE: std::ops::Range<usize> = 130..131;
pub(super) const BADGE_PLATE: std::ops::Range<usize> = 131..134;
pub(super) const RUBY_PLATE: std::ops::Range<usize> = 134..139;
pub(super) const SHEEN_PLATE: std::ops::Range<usize> = 139..140;
pub(super) const BAND_PLATE: std::ops::Range<usize> = 140..141;
pub(super) const HOUSING_PLATE: std::ops::Range<usize> = 141..145;
pub(super) const RIBBON_PLATE: std::ops::Range<usize> = 145..147;
pub(super) const ARM_PLATE: std::ops::Range<usize> = 147..149;
pub(super) const FOCUS_PLATE: std::ops::Range<usize> = 149..151;
pub(super) const GLINT_PLATE: std::ops::Range<usize> = 151..153;
pub(super) const LENS_PLATE: std::ops::Range<usize> = 153..158;
pub(super) const REFLECTION_PLATE: std::ops::Range<usize> = 158..159;
pub(super) const TOOTH_PLATE: std::ops::Range<usize> = 159..160;
pub(super) const GEAR_PLATE: std::ops::Range<usize> = 160..164;
pub(super) const DRIVE_PLATE: std::ops::Range<usize> = 164..167;
pub(super) const LED_PLATE: std::ops::Range<usize> = 167..169;
pub(super) const SIGNAL_PLATE: std::ops::Range<usize> = 169..172;
pub(super) const SLOT_PLATE: std::ops::Range<usize> = 172..173;
pub(super) const SPEAKER_PLATE: std::ops::Range<usize> = 173..176;
pub(super) const SOUND_PLATE: std::ops::Range<usize> = 176..178;
pub(super) const ALBUM_PLATE: std::ops::Range<usize> = 178..181;
pub(super) const EQUALIZER_PLATE: std::ops::Range<usize> = 181..183;
