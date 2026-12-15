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
const SOLAR: Paint = Radial(0.32,0.19,0.87,&[(0.,0xfffee4,1.),(0.29,0xffe390,1.),(0.65,0xffae3e,1.),(1.,0xc65722,1.)]);
#[rustfmt::skip]
const VAPOR: Paint = Linear(0.12,1.,&[(0.,0xfbfdff,1.),(0.31,0xcde9ff,1.),(0.62,0x8c9dcc,1.),(0.89,0x535584,1.),(1.,0x978ad2,1.)]);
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
    // Cut amber sun and eight individual rays.
    Plate(Figure(50.,2.,&[Line(55.,13.),Line(50.,20.),Line(45.,13.)],true), SOLAR, Solid(0xffe8ad), 1.2, 1.),
    Plate(Ellipse(50.,50.,24.,24.), SOLAR, Solid(0xffefbe), 3., 1.),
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
];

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
