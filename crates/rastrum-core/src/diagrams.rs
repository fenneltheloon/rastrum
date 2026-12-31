//! Woodwind fingering diagrams: `#fingering-diagram("T 123 G# | 12- Ef")`.
//!
//! The text names what the player holds down, in the order of the diagram from
//! the top of the instrument: the keys and holes of the left hand, a `|`, and
//! those of the right. It is the notation of the Woodwind Fingering Guide
//! (wfg.woodwind.org), whose arrangement of the keys the diagrams follow too.
//! Without a text, a note has its basic fingering ([`basic`]).
//!
//! The instrument decides which holes there are and which keys, as it does for
//! the rest of fingering (see [`crate::fingering`]).

use crate::instruments::{Family, Instrument};
use crate::pitch::STEP_SEMIS;

/// How a hole is covered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hole {
    Open,
    Closed,
    /// `¼`, `½` or `1/`, `¾`: how many quarters are covered.
    Part(u8),
    /// `0`, or `1o`: the ring is down and the hole in it is open.
    Ring,
    /// `0` for the first hole of an oboe or a low clarinet: the finger is on
    /// the plate beside it.
    Plate,
}

/// The outline of a key in a horizontal diagram: `x` along the instrument from
/// the left of its group, `y` across it, down from the line of holes. A hole
/// is 10 wide, and there is one every 12.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// A smooth closed curve through these points.
    Curve(&'static [(f64, f64)]),
    /// Straight lines between these.
    Lines(&'static [(f64, f64)]),
    /// Middle, and half its width and height.
    Oval(f64, f64, f64, f64),
    /// No shape of its own: its name is printed.
    Name,
}

/// A key of an instrument.
#[derive(Clone, Copy, Debug)]
struct Key {
    /// Its name, and others it is known by.
    names: &'static str,
    shape: Shape,
    /// Only some models have it, so it is drawn only when it is pressed.
    extra: bool,
    /// The next keys of its group that go down with it.
    with: usize,
}

const fn k(names: &'static str, shape: Shape) -> Key {
    Key { names, shape, extra: false, with: 0 }
}

const fn extra(names: &'static str, shape: Shape) -> Key {
    Key { names, shape, extra: true, with: 0 }
}

/// Keys that lie together. They are drawn when one of them is pressed.
#[derive(Clone, Copy, Debug)]
struct Group {
    /// How many of the hand's holes come before it.
    slot: usize,
    /// It lies beside the next hole, not between holes.
    beside: bool,
    keys: &'static [Key],
}

const fn at(slot: usize, keys: &'static [Key]) -> Group {
    Group { slot, beside: false, keys }
}

use Shape::{Curve, Lines, Name, Oval};

/// The thumb's key, where it is a round one.
const THUMB: Shape = Oval(5.0, 7.0, 5.0, 5.0);
/// Narrow keys between two holes, reached from above or from below.
const SLIVER_UP: Shape = Curve(&[(1.2, -10.0), (2.8, -10.0), (3.0, -6.5), (4.2, -4.0), (4.2, -1.5), (2.0, 1.0), (-0.2, -1.5), (-0.2, -4.0), (1.0, -6.5)]);
const SLIVER_DOWN: Shape = Curve(&[(1.2, 12.0), (2.8, 12.0), (3.0, 8.5), (4.2, 6.0), (4.2, 3.5), (2.0, 1.0), (-0.2, 3.5), (-0.2, 6.0), (1.0, 8.5)]);
/// An oval with its lever: a register key by the thumb, and one over the
/// first finger.
const REGISTER: Shape = Curve(&[(0.0, 7.0), (2.5, 5.6), (5.0, 5.0), (8.0, 5.2), (9.2, 7.0), (8.0, 8.8), (5.0, 9.0), (2.5, 8.4)]);
const OVER_FIRST: Shape = Curve(&[(0.0, -3.6), (3.0, -5.6), (7.0, -7.2), (10.0, -6.8), (10.6, -5.0), (9.0, -3.2), (5.0, -2.6), (1.5, -2.6)]);

const FLUTE_LEFT: &[Group] = &[
    at(0, &[
        k("Bb", Curve(&[(11.0, 5.2), (4.0, 5.2), (0.6, 8.5), (3.8, 12.2), (7.0, 9.8), (6.8, 6.8), (11.0, 6.2)])),
        k("T B", Curve(&[(17.5, 7.3), (10.5, 7.3), (8.0, 9.8), (10.5, 13.0), (14.0, 11.6), (14.8, 8.8), (17.5, 8.3)])),
    ]),
    at(3, &[k("G#", Curve(&[(0.0, -6.8), (3.0, -9.0), (6.4, -8.0), (8.2, -5.0), (8.3, -1.0), (6.4, -1.0), (5.4, -3.8), (2.2, -4.0)]))]),
];
const FLUTE_TRILLS: [Group; 3] = [
    at(0, &[
        k("Bb", Curve(&[(0.2, 7.2), (2.6, 5.4), (4.5, 3.2), (7.0, 4.2), (6.8, 6.6), (4.6, 8.0), (0.6, 8.2)])),
        extra("C#", Curve(&[(1.0, 10.8), (5.0, 9.6), (8.5, 9.4), (10.2, 11.3), (8.5, 13.2), (5.0, 13.0), (1.0, 11.9)])),
    ]),
    at(1, &[k("D tr1", SLIVER_DOWN)]),
    at(2, &[k("D# tr2", SLIVER_DOWN)]),
];
const FLUTE_EB: Group = at(3, &[k("Eb", Curve(&[(0.0, 7.5), (1.6, 5.0), (3.8, 3.0), (5.4, 4.4), (5.2, 8.0), (4.0, 10.8), (1.6, 11.0), (0.2, 9.8)]))]);
const PICCOLO_RIGHT: &[Group] = &[FLUTE_TRILLS[0], FLUTE_TRILLS[1], FLUTE_TRILLS[2], FLUTE_EB, BELL];
const FLUTE_RIGHT: &[Group] = &[
    FLUTE_TRILLS[0],
    FLUTE_TRILLS[1],
    FLUTE_TRILLS[2],
    FLUTE_EB,
    // The low B closes the holes of the C and the C♯, and the C that of the C♯.
    at(3, &[
        k("gizmo ß", Curve(&[(12.3, -6.0), (13.7, -6.0), (14.2, -2.5), (13.7, 1.0), (11.5, 1.8), (9.6, 0.0), (10.2, -2.0), (12.0, -3.0)])),
        Key { names: "B", shape: Curve(&[(0.0, -2.2), (2.0, -4.0), (5.5, -4.0), (7.8, -2.2), (5.5, -0.4), (2.0, -0.4)]), extra: false, with: 2 },
        Key { names: "C", shape: Curve(&[(0.0, 2.6), (2.0, 0.8), (5.5, 0.8), (7.8, 2.6), (5.5, 4.4), (2.0, 4.4)]), extra: false, with: 1 },
        k("C#", Curve(&[(0.2, 5.9), (4.0, 5.6), (7.8, 5.9), (7.8, 8.5), (6.0, 10.6), (2.5, 10.8), (0.2, 9.0)])),
    ]),
];

const OBOE_LEFT: &[Group] = &[
    at(0, &[
        extra("III", REGISTER),
        k("I", Oval(13.0, 7.0, 3.0, 1.9)),
    ]),
    at(0, &[k("II", OVER_FIRST)]),
    at(1, &[k("B", Oval(3.0, 3.0, 3.0, 2.0))]),
    at(1, &[k("D", SLIVER_UP)]),
    at(2, &[k("C#", SLIVER_UP)]),
    at(3, &[
        k("G#", Curve(&[(0.0, -3.5), (2.0, -6.9), (4.0, -3.5), (3.8, -0.8), (2.0, 0.2), (0.2, -0.8)])),
        k("Eb", Curve(&[(4.8, -4.2), (6.6, -4.8), (8.4, -4.0), (8.2, -1.0), (6.6, 0.8), (5.0, -1.0)])),
        k("B", Curve(&[(4.8, -7.8), (6.4, -10.4), (8.2, -8.8), (8.4, -6.0), (6.6, -5.6), (4.8, -6.0)])),
        k("Bb", Curve(&[(9.0, -10.4), (10.6, -10.2), (12.2, -7.4), (12.0, -6.4), (10.4, -6.0), (9.2, -6.8)])),
        k("F", Oval(12.0, -3.8, 2.9, 1.4)),
    ]),
];
const OBOE_RIGHT: &[Group] = &[
    at(0, &[
        k("A", Curve(&[(1.0, 4.6), (2.8, 3.0), (4.6, 4.6), (4.6, 7.4), (2.8, 8.4), (1.0, 7.2)])),
        k("G#", Curve(&[(2.2, 9.7), (5.5, 8.2), (9.4, 7.8), (11.2, 9.6), (9.4, 11.4), (5.5, 11.2)])),
    ]),
    at(1, &[k("D", SLIVER_UP)]),
    at(2, &[k("F", Curve(&[(0.0, -2.0), (2.8, -1.8), (4.2, 1.5), (2.8, 5.4), (2.0, 9.0), (0.4, 9.0), (0.6, 5.0), (1.2, 1.5)]))]),
    Group { slot: 2, beside: true, keys: &[k("c banana", Curve(&[(0.0, -9.0), (3.0, -10.4), (6.5, -11.0), (9.4, -10.4), (10.0, -9.0), (9.4, -7.6), (6.5, -7.0), (3.0, -7.6)]))] },
    at(3, &[
        k("C", Curve(&[(0.2, 9.0), (1.0, 6.6), (3.4, 6.2), (5.6, 6.8), (5.6, 9.0), (4.6, 11.0), (1.4, 11.0)])),
        k("C#", Curve(&[(5.4, 0.0), (6.6, 0.0), (7.4, 2.4), (9.2, 4.4), (8.6, 5.6), (6.0, 5.9), (3.4, 5.6), (2.8, 4.4), (4.6, 2.4)])),
        k("Eb", Curve(&[(11.8, 9.0), (11.0, 6.6), (8.6, 6.2), (6.4, 6.8), (6.4, 9.0), (7.4, 11.0), (10.6, 11.0)])),
    ]),
];

const CLARINET_PINKY: [Key; 5] = [
    k("E", Curve(&[(5.0, -4.6), (10.0, -5.2), (15.5, -5.0), (16.6, -4.0), (14.5, -3.0), (11.8, -2.6), (10.4, -1.6), (7.0, -1.6), (5.0, -3.0)])),
    k("F", Curve(&[(4.8, -7.5), (6.4, -10.2), (8.0, -8.4), (8.2, -6.6), (6.6, -5.8), (4.8, -6.0)])),
    k("F#", Curve(&[(9.0, -9.4), (11.5, -10.2), (14.0, -9.0), (16.8, -7.4), (16.0, -6.0), (12.5, -5.9), (9.2, -6.3)])),
    k("C#", Curve(&[(0.0, -3.0), (2.0, -6.6), (4.0, -3.5), (4.0, -0.5), (2.2, 1.0), (0.2, 0.2)])),
    extra("G#", Oval(20.0, -7.0, 2.6, 2.0)),
];
const CLARINET_LEFT: &[Group] = &[
    at(0, &[k("R", REGISTER)]),
    at(0, &[k("A", Curve(&[(0.0, 0.0), (1.5, -1.6), (4.0, -1.9), (7.0, -1.6), (8.2, 0.0), (7.0, 1.6), (4.0, 1.9), (1.5, 1.6)])), k("G#", OVER_FIRST)]),
    at(2, &[k("Eb", SLIVER_UP)]),
    at(3, &CLARINET_PINKY),
];
const LOW_CLARINET_LEFT: &[Group] = &[
    CLARINET_LEFT[0],
    CLARINET_LEFT[1],
    CLARINET_LEFT[2],
    at(3, &[
        CLARINET_PINKY[0],
        CLARINET_PINKY[1],
        CLARINET_PINKY[2],
        CLARINET_PINKY[3],
        CLARINET_PINKY[4],
        extra("D lowD", Oval(9.0, -12.6, 3.4, 1.7)),
    ]),
];
const CLARINET_SIDE: Group = at(0, &[
    k("side1", Oval(2.4, 7.5, 2.4, 2.6)),
    k("side2", Oval(6.9, 7.5, 1.6, 2.6)),
    k("side3", Oval(10.4, 5.4, 1.6, 2.6)),
    k("side4", Oval(14.9, 5.4, 2.4, 2.6)),
]);
const CLARINET_B: Group = at(2, &[k("B", SLIVER_DOWN)]);
const CL_E: Shape = Curve(&[(8.0, 6.6), (10.8, 6.6), (10.4, 8.6), (8.2, 11.4), (6.0, 11.8), (6.4, 9.0)]);
const CL_F: Shape = Curve(&[(10.2, 0.2), (13.4, 0.0), (13.8, 1.2), (12.4, 4.4), (10.8, 5.8), (8.4, 5.8), (8.8, 3.2)]);
const CL_FS: Shape = Curve(&[(2.6, 6.6), (6.8, 6.6), (6.0, 8.8), (4.4, 11.6), (1.0, 11.8), (0.2, 10.4), (1.2, 8.4)]);
const CL_GS: Shape = Curve(&[(5.4, 0.2), (9.0, 0.2), (8.4, 2.6), (7.4, 5.8), (3.0, 5.8), (2.6, 4.4), (3.6, 2.2)]);
const CLARINET_RIGHT: &[Group] = &[CLARINET_SIDE, CLARINET_B, at(3, &[k("E", CL_E), k("F", CL_F), k("F#", CL_FS), k("G#", CL_GS)])];
const LOW_CLARINET_RIGHT: &[Group] = &[
    // The right thumb's keys.
    at(0, &[
        extra("D tD", Oval(2.8, 9.5, 2.8, 2.4)),
        k("C# tC#", Oval(9.2, 9.5, 2.8, 2.4)),
        k("C tC", Oval(15.6, 9.5, 2.8, 2.4)),
    ]),
    CLARINET_SIDE,
    CLARINET_B,
    at(3, &[
        k("E", CL_E),
        k("F", CL_F),
        k("F#", CL_FS),
        k("G#", CL_GS),
        extra("Eb", Curve(&[(12.2, 6.6), (15.4, 5.8), (17.2, 7.0), (14.6, 10.4), (12.0, 12.0), (9.6, 11.8), (11.4, 9.0)])),
        extra("D lowD", Curve(&[(15.0, 0.2), (17.8, 0.6), (17.4, 3.4), (16.0, 5.0), (13.2, 5.8), (13.9, 3.2)])),
    ]),
];

const SAX_LEFT: &[Group] = &[
    at(0, &[k("T oct", THUMB)]),
    at(0, &[
        k("Eb", Curve(&[(0.0, -7.2), (2.2, -9.4), (5.2, -10.8), (8.8, -9.6), (8.8, -8.0), (4.4, -6.2), (1.0, -5.8)])),
        k("D", Curve(&[(9.8, -10.0), (12.8, -13.0), (16.0, -14.2), (19.2, -13.0), (18.4, -10.2), (14.0, -9.0), (10.4, -8.8)])),
        k("F", Curve(&[(12.8, -4.0), (15.0, -6.8), (18.2, -8.2), (21.6, -7.0), (21.4, -4.6), (17.6, -3.0), (13.8, -2.8)])),
    ]),
    at(0, &[k("f frontF", Oval(3.5, -1.0, 3.5, 3.5))]),
    at(1, &[k("Bb bis", Oval(3.5, -1.0, 3.5, 3.5))]),
    at(3, &[
        k("G#", Curve(&[(0.0, -8.6), (1.2, -10.6), (3.6, -10.8), (4.3, -9.8), (4.3, -3.2), (3.6, -2.2), (1.2, -2.4), (0.0, -4.4)])),
        k("C#", Curve(&[(5.2, -10.2), (7.0, -11.0), (8.8, -10.2), (9.0, -8.6), (8.8, -7.2), (7.0, -6.9), (5.2, -7.2), (5.0, -8.6)])),
        k("B", Curve(&[(5.2, -2.8), (7.0, -2.0), (8.8, -2.8), (9.0, -4.4), (8.8, -5.8), (7.0, -6.1), (5.2, -5.8), (5.0, -4.4)])),
        k("Bb", Curve(&[(14.0, -8.6), (12.8, -10.6), (10.4, -10.8), (9.7, -9.8), (9.7, -3.2), (10.4, -2.2), (12.8, -2.4), (14.0, -4.4)])),
    ]),
];
const BARITONE_LEFT: &[Group] = &[at(0, &[k("A lowA", Name)]), SAX_LEFT[0], SAX_LEFT[1], SAX_LEFT[2], SAX_LEFT[3], SAX_LEFT[4]];
const SAX_RIGHT: &[Group] = &[
    at(0, &[
        k("E sideE", Curve(&[(0.0, 8.5), (0.8, 6.4), (3.7, 6.0), (6.6, 6.4), (7.3, 8.5), (6.6, 10.6), (3.7, 11.0), (0.8, 10.6)])),
        k("C sideC", Curve(&[(8.1, 8.5), (8.6, 6.4), (10.3, 6.0), (12.0, 6.4), (12.6, 8.5), (12.0, 10.6), (10.3, 11.0), (8.6, 10.6)])),
        k("Bb sideBb", Curve(&[(13.4, 8.5), (13.9, 6.4), (15.7, 6.0), (17.5, 6.4), (18.1, 8.5), (17.5, 10.6), (15.7, 11.0), (13.9, 10.6)])),
    ]),
    at(1, &[k("f# highF#", Curve(&[(0.0, 4.0), (1.2, 2.2), (3.5, 2.0), (6.4, 3.2), (9.0, 5.8), (8.8, 7.6), (6.8, 7.8), (4.2, 6.2), (1.2, 5.6)]))]),
    at(2, &[k("F#", SLIVER_DOWN)]),
    at(3, &[
        k("Eb", Curve(&[(3.0, 0.8), (5.4, 0.0), (7.2, 0.4), (6.8, 2.0), (4.8, 4.2), (3.6, 6.8), (1.8, 7.8), (0.0, 7.2), (0.0, 5.0), (1.4, 2.8)])),
        k("C", Curve(&[(8.6, 0.6), (10.6, 0.8), (11.4, 2.4), (10.4, 4.2), (8.4, 5.8), (7.2, 8.0), (5.0, 9.0), (3.2, 8.2), (4.8, 6.8), (6.0, 4.6), (7.8, 2.6)])),
    ]),
];
const BASSOON_THUMB: &[Key] = &[
    k("d", Curve(&[(0.0, -1.2), (4.0, -1.6), (7.0, -0.6), (7.6, 2.0), (6.8, 4.4), (4.8, 5.2), (2.8, 4.2), (2.4, 1.6), (0.2, 0.2)])),
    k("b", Curve(&[(8.4, 2.0), (9.0, -0.4), (10.6, -1.4), (12.2, -0.4), (12.8, 2.0), (12.2, 4.2), (10.6, 5.2), (9.0, 4.2)])),
    k("a", Curve(&[(13.6, 1.8), (13.9, -0.8), (15.8, -2.8), (17.6, -0.8), (18.0, 2.0), (17.4, 4.2), (15.8, 5.2), (14.2, 4.0)])),
    k("C#", Curve(&[(18.8, 2.6), (19.2, 0.0), (21.0, -2.6), (25.8, -3.2), (26.2, -2.0), (24.0, -0.4), (23.8, 3.0), (22.4, 5.2), (20.0, 4.8)])),
    k("W", Oval(27.4, 2.8, 2.5, 2.6)),
    k("Bb", Curve(&[(0.2, 12.4), (2.0, 10.6), (2.4, 7.6), (4.2, 6.2), (6.0, 7.8), (6.0, 12.0), (3.6, 13.6), (0.8, 13.6)])),
    k("B", Curve(&[(6.8, 7.8), (8.6, 8.0), (9.9, 9.8), (10.2, 13.0), (8.8, 14.6), (6.8, 13.4)])),
    k("C", Curve(&[(10.8, 9.8), (13.0, 10.8), (14.0, 12.8), (14.0, 15.6), (12.0, 16.2), (10.8, 14.0)])),
    k("D", Curve(&[(14.8, 12.8), (17.4, 10.6), (22.5, 9.4), (27.6, 10.8), (28.2, 13.0), (23.5, 14.8), (17.4, 16.4), (14.8, 15.6)])),
];
const BASSOON_LEFT: &[Group] = &[
    at(0, BASSOON_THUMB),
    at(0, &[k("e highE", SLIVER_DOWN)]),
    at(1, &[k("eb highEb", SLIVER_DOWN)]),
    at(3, &[
        k("Eb", Curve(&[(0.0, -5.4), (1.6, -6.9), (3.6, -6.0), (4.8, -2.6), (4.8, -0.2), (3.0, 0.4), (1.2, -1.2)])),
        k("C#", Curve(&[(4.8, -6.0), (6.6, -5.2), (8.4, -2.0), (9.2, 0.8), (7.8, 1.8), (6.0, 0.6), (5.8, -2.4)])),
    ]),
];
const CONTRA_LEFT: &[Group] = &[at(0, BASSOON_THUMB), at(2, BASSOON_LEFT[2].keys), at(3, BASSOON_LEFT[3].keys), at(3, &[k("A lowA", Name)])];
const BASSOON_RIGHT: &[Group] = &[
    at(0, &[
        k("Bb", Curve(&[(0.0, 10.0), (0.4, 7.0), (1.9, 6.0), (3.4, 7.0), (3.8, 10.0), (3.4, 13.0), (1.9, 14.0), (0.4, 13.0)])),
        k("E", Oval(7.6, 10.0, 2.9, 3.4)),
        k("F#", Curve(&[(11.4, 8.4), (13.4, 6.0), (15.2, 7.8), (15.3, 11.0), (15.0, 13.4), (13.4, 14.4), (11.6, 12.4)])),
        k("G#", Curve(&[(16.2, 7.6), (18.0, 5.2), (20.4, 7.2), (22.0, 10.4), (23.2, 13.0), (21.6, 14.6), (18.0, 14.8), (16.2, 13.0)])),
    ]),
    at(2, &[k("Bb", SLIVER_UP)]),
    at(3, &[
        k("F", Curve(&[(2.4, 4.0), (5.6, 3.8), (6.0, 6.0), (4.6, 9.4), (2.4, 11.2), (0.4, 10.6), (0.0, 8.6), (1.0, 6.2)])),
        k("F#", Curve(&[(7.4, -3.4), (9.6, -4.0), (9.8, -2.0), (8.2, 0.6), (7.0, 2.6), (4.4, 3.2), (3.0, 2.4), (3.8, 0.6), (5.6, -1.6)])),
        k("G#", Curve(&[(7.2, 3.6), (9.4, 2.0), (11.6, 2.4), (11.8, 5.2), (10.2, 8.4), (7.8, 11.0), (5.2, 11.4), (5.2, 10.0), (6.6, 6.8)])),
    ]),
];

/// The window of a recorder's mouthpiece, covered for the highest notes.
const RECORDER_LEFT: &[Group] = &[at(0, &[k("^", Lines(&[(0.0, -6.0), (6.0, -6.0), (6.0, 6.0), (0.0, 6.0)]))])];
/// The end of the instrument, closed with the knee or the little finger.
const BELL: Group = at(3, &[k("X", CROSS)]);
const RECORDER_RIGHT: &[Group] = &[at(4, &[k("X", CROSS)])];
const CROSS: Shape = Lines(&[
    (0.0, -3.6), (1.4, -5.0), (5.0, -1.4), (8.6, -5.0), (10.0, -3.6), (6.4, 0.0),
    (10.0, 3.6), (8.6, 5.0), (5.0, 1.4), (1.4, 5.0), (0.0, 3.6), (3.6, 0.0),
]);

/// The holes and keys of an instrument.
#[derive(Clone, Copy)]
struct Fittings {
    /// The left thumb covers a hole, which is always drawn, after the first
    /// group of the left hand.
    thumb: bool,
    /// How the right hand's holes are numbered.
    right_holes: &'static str,
    left: &'static [Group],
    right: &'static [Group],
    /// What `0` does to the first hole.
    zero: Hole,
    /// The last two holes are double.
    double: bool,
    /// Its keys are known, so another name is probably a mistake.
    known: bool,
    /// Drawn along the staff, as is clearest for flutes (Gould, p. 258).
    horizontal: bool,
}

fn fittings(inst: &Instrument) -> Fittings {
    let base = Fittings { thumb: false, right_holes: "123", left: &[], right: &[], zero: Hole::Ring, double: false, known: true, horizontal: false };
    match inst.id {
        "piccolo" => Fittings { left: FLUTE_LEFT, right: PICCOLO_RIGHT, horizontal: true, ..base },
        "flute" | "alto-flute" | "bass-flute" => Fittings { left: FLUTE_LEFT, right: FLUTE_RIGHT, horizontal: true, ..base },
        "oboe" | "english-horn" | "oboe-d-amore" => Fittings { left: OBOE_LEFT, right: OBOE_RIGHT, zero: Hole::Plate, ..base },
        "bassoon" => Fittings { left: BASSOON_LEFT, right: BASSOON_RIGHT, ..base },
        "contrabassoon" => Fittings { left: CONTRA_LEFT, right: BASSOON_RIGHT, ..base },
        "recorder" | "alto-recorder" => Fittings { thumb: true, right_holes: "4567", left: RECORDER_LEFT, right: RECORDER_RIGHT, double: true, ..base },
        "alto-clarinet" | "bass-clarinet" | "contra-alto-clarinet" | "contrabass-clarinet" => {
            Fittings { thumb: true, left: LOW_CLARINET_LEFT, right: LOW_CLARINET_RIGHT, zero: Hole::Plate, ..base }
        }
        id if id.contains("clarinet") => Fittings { thumb: true, left: CLARINET_LEFT, right: CLARINET_RIGHT, ..base },
        "baritone-sax" => Fittings { left: BARITONE_LEFT, right: SAX_RIGHT, ..base },
        _ if inst.family == Family::Saxophone => Fittings { left: SAX_LEFT, right: SAX_RIGHT, ..base },
        _ => Fittings { known: false, ..base },
    }
}

/// A key drawn: its outline, and whether it is pressed.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyDrawn {
    pub shape: Shape,
    pub down: bool,
}

/// One thing in a diagram, from the top of the instrument.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Hole(Hole),
    /// One of a recorder's pairs of small holes.
    Pair(Hole),
    /// The left thumb's hole, on the other side of the instrument.
    Thumb(Hole),
    /// Keys that lie together, and whether they are beside the next hole.
    Keys(Vec<KeyDrawn>, bool),
    /// A key without a shape, by its name.
    Name(String),
    /// Between the hands.
    Hands,
}

/// A diagram read for its instrument.
#[derive(Clone, Debug, PartialEq)]
pub struct Diagram {
    pub items: Vec<Item>,
    pub horizontal: bool,
    /// The diagram in words, for programs that have only text: `T 123 G♯|12- E♭`.
    pub text: String,
}

impl std::hash::Hash for Diagram {
    /// What is drawn follows from the text, the instrument and the direction,
    /// and the number of items tells instruments apart well enough.
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        (self.items.len(), self.horizontal, &self.text).hash(h);
    }
}

/// A key's name without its spelling (`Ab` and `G#` are the same key): what
/// comes before the note, its letter as `A`, whether that was a small one, and
/// the label it prints as. The name itself when it is not a note's.
fn key(word: &str) -> (String, bool, String) {
    for prefix in ["low", "high", "side", "front", "t", ""] {
        let Some(note) = word.strip_prefix(prefix) else { continue };
        let mut cs = note.chars();
        let Some(letter @ ('a'..='g' | 'A'..='G')) = cs.next() else { continue };
        let sign = cs.as_str().to_lowercase();
        let Some(alter) = (if sign.is_empty() { Some(0) } else { crate::pitch::parse_alter(&sign) }) else { continue };
        let shown = match alter {
            0 => "",
            1 => "♯",
            -1 => "♭",
            _ => continue,
        };
        let step = (letter.to_ascii_lowercase() as usize - 'a' as usize + 5) % 7;
        let pc = (STEP_SEMIS[step] + alter as i32).rem_euclid(12);
        let space = if prefix.is_empty() { "" } else { " " };
        return (format!("{prefix}:{pc}"), letter.is_ascii_lowercase(), format!("{prefix}{space}{letter}{shown}"));
    }
    (word.to_lowercase(), false, word.to_string())
}

/// A label with the letter of its note as a capital.
fn capital(label: &str) -> String {
    let (before, note) = label.rsplit_once(' ').map_or(("", label), |(b, n)| (b, n));
    let mut cs = note.chars();
    let first = cs.next().map(|c| c.to_ascii_uppercase()).into_iter();
    let space = if before.is_empty() { "" } else { " " };
    format!("{before}{space}{}{}", first.collect::<String>(), cs.as_str())
}

/// The key called `word` in a hand: its group and its place there. Capitals
/// tell some keys apart (a bassoon's `B` and `b`), and where the hand has two
/// of one name, the place in the fingering does: `at` holes come before it.
fn find(groups: &[Group], word: &str, at: usize) -> Option<(usize, usize)> {
    let (name, small, _) = key(word);
    let mut best = None;
    for (g, group) in groups.iter().enumerate() {
        for (i, k) in group.keys.iter().enumerate() {
            for n in k.names.split(' ').map(key).filter(|n| n.0 == name) {
                let far = (n.1 != small, group.slot.abs_diff(at));
                if best.is_none_or(|(b, _)| far < b) {
                    best = Some((far, (g, i)));
                }
            }
        }
    }
    best.map(|b| b.1)
}

/// A key that the instrument does not have in that hand: printed as written,
/// with a warning.
pub(crate) struct Unknown {
    pub msg: String,
    pub help: String,
}

/// Read a diagram for an instrument. `direction` is `vertical`, `horizontal`
/// or `auto`. An error is a message and a hint.
pub(crate) fn read(text: &str, inst: &Instrument, direction: &str) -> Result<(Diagram, Vec<Unknown>), (String, String)> {
    let fit = fittings(inst);
    let horizontal = match direction {
        "horizontal" => true,
        "vertical" => false,
        _ => fit.horizontal,
    };
    let sides: Vec<&str> = text.split('|').collect();
    if sides.len() > 2 {
        return Err(("a fingering has two hands, so one `|`".into(), "write the left hand, `|`, then the right hand: `\"123 | 12\"`".into()));
    }
    let mut unknown = vec![];
    let mut words: Vec<String> = vec![];
    let mut items = vec![];
    for right in [false, true] {
        let (numbers, groups) = if right { (fit.right_holes, fit.right) } else { ("123", fit.left) };
        let which = if right { "right" } else { "left" };
        let mut holes = vec![None; numbers.len()];
        let mut thumb = None;
        let mut down: Vec<(usize, usize)> = vec![];
        let mut names: Vec<String> = vec![];
        let mut shown: Vec<String> = vec![];
        // How many holes have been passed.
        let mut at = 0;
        for word in sides.get(usize::from(right)).unwrap_or(&"").split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()) {
            let twice = || (format!("`{word}` gives something twice"), "name each hole and key once".to_string());
            if fit.thumb && !right {
                // `RT` is written as one for clarinets, and recorder players
                // number the thumb 0.
                let (w, how) = match word.strip_suffix('/') {
                    Some(w) => (w, Hole::Part(2)),
                    None if word == "t" => ("T", Hole::Part(2)),
                    None => (word, Hole::Closed),
                };
                let register = w == "RT" && find(groups, "R", 0).is_some();
                if w == "T" || register || (w == "0" && fit.double) {
                    if register {
                        let r = find(groups, "R", 0).expect("found above");
                        if down.contains(&r) {
                            return Err(twice());
                        }
                        down.push(r);
                    }
                    if thumb.replace(how).is_some() {
                        return Err(twice());
                    }
                    shown.push(word.to_string());
                    continue;
                }
            }
            if word.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '–' | '¼' | '½' | '¾')) {
                let mut cs = word.chars().peekable();
                while let Some(c) = cs.next() {
                    let (first, last) = (&numbers[..1], &numbers[numbers.len() - 1..]);
                    let (i, mut how) = match c {
                        '-' | '–' => (at, Hole::Open),
                        '0' => (at, if at == 0 && !right { fit.zero } else { Hole::Ring }),
                        '¼' => (at, Hole::Part(1)),
                        '½' => (at, Hole::Part(2)),
                        '¾' => (at, Hole::Part(3)),
                        _ => match numbers.find(c) {
                            Some(i) => (i, Hole::Closed),
                            None => {
                                let msg = if c.is_ascii_digit() { format!("the {which} hand has no hole {c}") } else { format!("`{word}` is not a run of holes") };
                                return Err((msg, format!("the {which} hand's holes are {first} to {last} on {}; `-` is an open hole, `/` after one half closes it, and `o` leaves the hole in its ring open", inst.name)));
                            }
                        },
                    };
                    if i >= numbers.len() {
                        return Err((format!("`{word}` goes past the {} holes of the {which} hand", numbers.len()), format!("they are {first} to {last} on {}", inst.name)));
                    }
                    if how == Hole::Closed {
                        how = match cs.peek() {
                            Some('/') => Hole::Part(2),
                            Some('o') => Hole::Ring,
                            _ => how,
                        };
                        if how != Hole::Closed {
                            cs.next();
                        }
                    }
                    if holes[i].replace(how).is_some() {
                        return Err(twice());
                    }
                    at = i + 1;
                }
                shown.push(word.to_string());
                continue;
            }
            let (_, small, label) = key(word);
            if let Some(found) = find(groups, word, at) {
                if down.contains(&found) {
                    return Err(twice());
                }
                let k = &groups[found.0].keys[found.1];
                // `gs` is the G♯ key, but a small `b` is not every `B`.
                let as_named = k.names.split(' ').map(key).any(|n| n.0 == key(word).0 && n.1 == small);
                shown.push(if as_named { label } else { capital(&label) });
                if k.shape == Name {
                    names.push(key(k.names.split(' ').next().unwrap_or(word)).2);
                }
                down.push(found);
                continue;
            }
            shown.push(label.clone());
            if names.contains(&label) {
                return Err(twice());
            }
            if fit.known {
                let help = if find(if right { fit.left } else { fit.right }, word, 0).is_some() {
                    format!("the {} hand presses it: write it {} the `|`", if right { "left" } else { "right" }, if right { "before" } else { "after" })
                } else {
                    let mut list: Vec<&str> = groups.iter().flat_map(|g| g.keys).filter_map(|k| k.names.split(' ').next()).collect();
                    list.dedup();
                    if list.is_empty() { format!("{} has no keys there; it is printed as written", inst.name) } else { format!("the {which} hand's keys are {}; it is printed as written", list.join(", ")) }
                };
                unknown.push(Unknown { msg: format!("the {which} hand has no key `{word}` on {}", inst.name), help });
            }
            names.push(label);
        }
        words.push(shown.join(" "));

        if right {
            items.push(Item::Hands);
        }
        // Everything in its place. The thumb's hole comes after the first
        // group: a clarinet's register key, a recorder's window.
        let mut thumb = (fit.thumb && !right).then(|| Item::Thumb(thumb.unwrap_or(Hole::Open)));
        for slot in 0..=numbers.len() {
            for (g, group) in groups.iter().enumerate().filter(|(_, g)| g.slot == slot) {
                let is_down = |i: usize| (0..=i).any(|j| down.contains(&(g, j)) && j + group.keys[j].with >= i);
                if down.iter().any(|d| d.0 == g) {
                    let keys: Vec<KeyDrawn> = group.keys.iter().enumerate().filter(|(i, k)| k.shape != Name && (!k.extra || is_down(*i))).map(|(i, k)| KeyDrawn { shape: k.shape, down: is_down(i) }).collect();
                    if !keys.is_empty() {
                        items.push(Item::Keys(keys, group.beside));
                    }
                }
                items.extend(thumb.take());
            }
            items.extend(thumb.take());
            if let Some(h) = holes.get(slot) {
                let h = h.unwrap_or(Hole::Open);
                items.push(if fit.double && right && slot >= 2 { Item::Pair(h) } else { Item::Hole(h) });
            }
        }
        items.extend(names.into_iter().map(Item::Name));
    }
    Ok((Diagram { items, horizontal, text: words.join("|") }, unknown))
}

/// The basic fingering of a note, as `read` takes it: `pitch` is the MIDI
/// number of the note that the player reads.
pub(crate) fn basic(inst: &Instrument, pitch: i32) -> Option<&'static str> {
    let find = |(low, list): (i32, &'static [&'static str])| usize::try_from(pitch - low).ok().and_then(|i| list.get(i)).copied();
    match inst.id {
        // Its lowest note is D.
        "piccolo" if pitch < 62 => None,
        "piccolo" | "flute" | "alto-flute" | "bass-flute" => find(FLUTE),
        "oboe" | "english-horn" | "oboe-d-amore" => find(OBOE),
        "bassoon" => find(BASSOON),
        "contrabassoon" => find(CONTRABASSOON),
        "recorder" => find((60, RECORDER)),
        "alto-recorder" => find((65, RECORDER)),
        "alto-clarinet" | "bass-clarinet" | "contra-alto-clarinet" | "contrabass-clarinet" => find(LOW_CLARINET).or_else(|| find(CLARINET)),
        id if id.contains("clarinet") => find(CLARINET),
        "baritone-sax" if pitch == 57 => Some("A 123|123 C"),
        _ if inst.family == Family::Saxophone => find(SAXOPHONE),
        _ => None,
    }
}

// The basic fingerings of the Woodwind Fingering Guide, a semitone apart from
// the note that each list starts on. Where it gives several, the first.
#[rustfmt::skip]
const FLUTE: (i32, &[&str]) = (59, &[
    "T 123|123 B", "T 123|123 C", "T 123|123 C#", "T 123|123", "T 123|123 Eb", "T 123|12- Eb", "T 123|1-- Eb", "T 123|--3 Eb",
    "T 123|--- Eb", "T 123 G#|--- Eb", "T 12-|--- Eb", "T 1--|1-- Eb", "T 1--|--- Eb", "1--|--- Eb", "---|--- Eb",
    "T -23|123", "T -23|123 Eb", "T 123|12- Eb", "T 123|1-- Eb", "T 123|--3 Eb",
    "T 123|--- Eb", "T 123 G#|--- Eb", "T 12-|--- Eb", "T 1--|1-- Eb", "T 1--|--- Eb", "1--|--- Eb", "---|--- Eb",
    "T -23|--- Eb", "T 123 G#|123 Eb", "T 12-|12- Eb", "T 1-3|1-- Eb", "T 1-3|--3 Eb",
    "123|--- Eb", "-23 G#|--- Eb", "T -2-|1-- Eb", "T ---|1 D --", "T 1-3|-- D# -", "123 G#|1--",
]);
#[rustfmt::skip]
const OBOE: (i32, &[&str]) = (58, &[
    "123 Bb|123 C", "123 B|123 C", "123|123 C", "123|123 C#", "123|123", "123|123 Eb", "123|12-", "123|12 F -", "123|1--",
    "123|---", "123 G#|---", "12-|---", "12-|1--", "1--|---", "1--|1--",
    "023|123 C#", "023|123", "023|123 Eb", "I 123|12-", "I 123|12 F -", "I 123|1--",
    "I 123|---", "I 123 G#|---", "II 12-|---", "II 12-|1--", "II 1--|---", "II 1--|1--",
    "-23|1-- C", "023|--- C", "023 B|-23", "I 023 G# Eb|-23", "I 02- G# Eb|-23",
]);
#[rustfmt::skip]
const CLARINET: (i32, &[&str]) = (52, &[
    "T 123 E|123", "T 123|123 F", "T 123 F#|123", "T 123|123", "T 123|123 G#", "T 123|12-", "T 123|1--", "T 123|-2-",
    "T 123|---", "T 123 C#|---", "T 12-|---", "T 12-|side4 ---", "T 1--|---", "T ---|---", "1--|---", "---|---", "G# ---|---", "A ---|---", "R A ---|---",
    "R T 123 E|123", "R T 123|123 F", "R T 123 F#|123", "R T 123|123", "R T 123|123 G#", "R T 123|12-", "R T 123|1--", "R T 123|-2-",
    "R T 123|---", "R T 123 C#|---", "R T 12-|---", "R T 12-|side4 ---", "R T 1--|---", "R T ---|---",
    "R T -23|12-", "R T -23|1-- G#", "R T -23|1- B - G#", "R T -23|--- G#", "R T -23 C#|--- G#", "R T -2-|--- G#", "R T -2-|12- G#",
]);
/// Where the low clarinets differ: below E, and above the clarion register.
#[rustfmt::skip]
const LOW_CLARINET: (i32, &[&str]) = (48, &[
    "T 123|C 123", "T 123|C# 123", "T 123|123 D", "T 123|123 Eb",
    "T 123 E|123", "T 123|123 F", "T 123 F#|123", "T 123|123", "T 123|123 G#", "T 123|12-", "T 123|1--", "T 123|-2-",
    "T 123|---", "T 123 C#|---", "T 12-|---", "T 12-|side4 ---", "T 1--|---", "T ---|---", "1--|---", "---|---", "G# ---|---", "A ---|---", "R A ---|---",
    "R T 123 E|123", "R T 123|123 F", "R T 123 F#|123", "R T 123|123", "R T 123|123 G#", "R T 123|12-", "R T 123|1--", "R T 123|-2-",
    "R T 123|---", "R T 123 C#|---", "R T 12-|---", "R T 12-|side4 ---", "R T 1--|---", "R T ---|---",
    "R T -23|12-", "R T 023|1-- G#", "R T 023|1- B - G#", "R T 023|--- G#", "R T 023 C#|--- G#", "R T 02-|-- B - G#", "R T 02-|12- G#",
]);
#[rustfmt::skip]
const SAXOPHONE: (i32, &[&str]) = (58, &[
    "123 Bb|123 C", "123 B|123 C", "123|123 C", "123 C#|123 C", "123|123", "123|123 Eb", "123|12-", "123|1--", "123|-2-",
    "123|---", "123 G#|---", "12-|---", "12-|Bb ---", "1--|---", "-2-|---", "---|---",
    "T 123|123", "T 123|123 Eb", "T 123|12-", "T 123|1--", "T 123|-2-",
    "T 123|---", "T 123 G#|---", "T 12-|---", "T 12-|Bb ---", "T 1--|---", "T -2-|---", "T ---|---",
    "T D ---|---", "T Eb D ---|---", "T Eb D ---|E ---", "T Eb D F ---|E ---", "T Eb D F ---|E - f# --",
]);
#[rustfmt::skip]
const BASSOON: (i32, &[&str]) = (34, &[
    "Bb B C D 123|E 123 F", "B C D 123|E 123 F", "C D 123|E 123 F", "C D 123 C#|E 123 F", "D 123|E 123 F", "D 123 Eb|E 123 F",
    "W 123|E 123 F", "W 123|123 F", "W 123|F# 123 F", "W 123|123", "W 123|123 G#", "W 123|12-", "W 123|Bb 12-", "W 123|1--",
    "W 123|---", "D C# W 123|---", "W 12-|---", "W 1-3|---", "W 1--|---", "W ---|---",
    "W ¼23|F# 123 F", "W ½23 Eb|123", "W ¾23|123 G#", "123|12-", "123|Bb 12-", "123|1--", "123|---", "D C# 123|---", "12-|---",
    "12-|123", "1-3 Eb|123", "1-3 Eb|12-", "-23 Eb|Bb 12-", "W ½23 Eb|1-- F", "W ¾23 Eb|--3", "a C# 123 Eb|--3", "a C# 123 Eb|12- F",
]);
#[rustfmt::skip]
const CONTRABASSOON: (i32, &[&str]) = (33, &[
    "Bb B C D 123 A|E 123 F",
    "Bb B C D 123|E 123 F", "B C D 123|E 123 F", "C D 123|E 123 F", "C D 123 C#|E 123 F", "D 123|E 123 F", "D 123 Eb|E 123 F",
    "123|E 123 F", "D 123|123 F", "D 123|F# 123 F", "D 123|123", "D 123|123 G#", "D 123|12-", "D 123|Bb 12-", "D 123|1--",
    "D 123|---", "D C# 123|---", "D 12-|---", "D 1-3 Eb|Bb -2-", "D 1--|---", "D ---|---",
    "D -23|F# 123 F", "-23|123", "-23|123 G#", "b 123|12-", "b 123|Bb 12-", "b 123|1--", "b 123|-2-", "D C# 123|---", "d 12-|---",
    "d 12- Eb|---", "d 1--|---", "d ---|---", "d -23|1--", "b -23|---", "b C# -23|-2-", "b C# 12 eb -|--3", "b C# 12 eb -|---",
    "b 1--|Bb -23", "b C# 1-3|Bb 12-", "b --3|Bb 1--", "1-3 C#|123",
]);
#[rustfmt::skip]
const RECORDER: &[&str] = &[
    "T 123|4567", "T 123|4567/", "T 123|456-", "T 123|456/-", "T 123|45--", "T 123|4-67", "T 123|-56-", "T 123|----",
    "T 12-|456/-", "T 12-|----", "T 1-3|4---", "T 1--|----", "T -2-|----", "12-|----", "-2-|----", "-23|456-",
    "T/ 123|45--", "T/ 123|4-6-", "T/ 123|-5--", "T/ 123|----", "T/ 12-|4---", "T/ 12-|----", "T/ 12-|456-", "T/ 12-|45--",
    "T/ 1--|45--", "T/ 1-3|4-6- X", "T/ 1-3|4-6-",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instruments::{lookup, INSTRUMENTS};

    fn diagram(inst: &str, text: &str) -> (Diagram, usize) {
        let (d, unknown) = read(text, lookup(inst).unwrap(), "auto").unwrap_or_else(|e| panic!("{inst} {text}: {e:?}"));
        (d, unknown.len())
    }

    fn holes(d: &Diagram) -> Vec<Hole> {
        d.items.iter().filter_map(|i| if let Item::Hole(h) | Item::Pair(h) | Item::Thumb(h) = i { Some(*h) } else { None }).collect()
    }

    /// The shapes of the keys that are down.
    fn down(d: &Diagram) -> Vec<Shape> {
        d.items.iter().flat_map(|i| if let Item::Keys(k, _) = i { k.clone() } else { vec![] }).filter(|k| k.down).map(|k| k.shape).collect()
    }

    #[test]
    fn holes_and_keys_of_each_hand() {
        use Hole::*;
        let (d, unknown) = diagram("flute", "T 123 G# | 12o3/ Ef");
        assert_eq!(unknown, 0);
        assert!(d.horizontal);
        assert_eq!(holes(&d), [Closed, Closed, Closed, Closed, Ring, Part(2)]);
        assert_eq!(down(&d).len(), 3);
        assert_eq!(d.text, "T 123 G♯|12o3/ E♭");
        // The thumb's two keys are drawn together, and first.
        assert!(matches!(&d.items[0], Item::Keys(k, _) if !k[0].down && k[1].down));
        // An open hole may be written or left out.
        assert_eq!(diagram("flute", "T 1-3|--3").0.items, diagram("flute", "T 13 | 3").0.items);
        // The parts of a hole that a bassoonist covers.
        assert_eq!(holes(&diagram("bassoon", "¼23|").0)[0], Part(1));
        assert_eq!((holes(&diagram("oboe", "023|").0)[0], holes(&diagram("flute", "023|").0)[0]), (Plate, Ring));
    }

    #[test]
    fn the_instrument_decides() {
        // A clarinet's thumb covers a hole, which shows open too.
        assert_eq!(diagram("clarinet", "").0.items[0], Item::Thumb(Hole::Open));
        let d = diagram("clarinet", "RT 1").0;
        assert!(matches!(d.items[..2], [Item::Keys(..), Item::Thumb(Hole::Closed)]));
        assert_eq!(d.items, diagram("clarinet", "T R 1").0.items);
        assert!(!d.horizontal);
        // A recorder's right hand has four holes, numbered on from the left's.
        let d = diagram("recorder", "0/ 123 | 456/").0;
        assert_eq!(holes(&d), [Hole::Part(2), Hole::Closed, Hole::Closed, Hole::Closed, Hole::Closed, Hole::Closed, Hole::Part(2), Hole::Open]);
        assert_eq!(diagram("recorder", "t 123|456/").0.items, d.items);
        // The low B of a flute closes the holes of the C and C♯ too.
        assert_eq!([down(&diagram("flute", "|C#").0).len(), down(&diagram("flute", "|123 C").0).len(), down(&diagram("flute", "|123 B").0).len()], [1, 2, 3]);
    }

    /// Two keys of one name are told apart by their place, and by capitals.
    #[test]
    fn keys_of_one_name() {
        let d = |inst: &str, t: &str| down(&diagram(inst, t).0);
        assert_ne!(d("oboe", "1 B 23|"), d("oboe", "123 B|"));
        assert_ne!(d("bassoon", "B 123|"), d("bassoon", "b 123|"));
        assert_ne!(d("bassoon", "C# 123|"), d("bassoon", "123 C#|"));
        assert_ne!(d("bassoon", "|Bb 12-"), d("bassoon", "|12 Bb -"));
        assert_ne!(d("alto-sax", "|12 F# 3"), d("alto-sax", "|1 f# 23"));
        assert_eq!(d("alto-sax", "1 bis|"), d("alto-sax", "1 Bb --|"));
        // Otherwise either will do.
        assert_eq!(d("clarinet", "r 1 |"), d("clarinet", "R 1 |"));
        for w in ["Ab", "af", "A♭", "G#", "gs"] {
            assert_eq!(d("clarinet", &format!("123 | 123 {w}")).len(), 1, "{w}");
        }
    }

    #[test]
    fn mistakes() {
        assert_eq!(diagram("oboe", "123 | 1 II").1, 1, "the other hand's key");
        assert!(diagram("oboe", "123 xyz | 1").0.items.contains(&Item::Name("xyz".into())));
        assert_eq!(diagram("ney", "123 xyz | 1").1, 0, "an instrument whose keys are not listed");
        for bad in ["1 | 2 | 3", "14", "11", "1x", "T T", "G# Ab", "123-", "----"] {
            assert!(read(bad, lookup("flute").unwrap(), "auto").is_err(), "{bad}");
        }
    }

    /// Every listed key is found by each of its names.
    #[test]
    fn listed_keys_are_read() {
        for inst in INSTRUMENTS.iter().filter(|i| matches!(i.family, Family::Woodwind | Family::Saxophone)) {
            let f = fittings(inst);
            assert!(f.known, "{} has no fittings", inst.id);
            for groups in [f.left, f.right] {
                for (g, group) in groups.iter().enumerate() {
                    for (i, k) in group.keys.iter().enumerate() {
                        for n in k.names.split(' ') {
                            assert_eq!(find(groups, n, group.slot), Some((g, i)), "{}: {n}", inst.id);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn basic_fingerings_are_read() {
        let mut counts = vec![];
        for inst in INSTRUMENTS.iter().filter(|i| matches!(i.family, Family::Woodwind | Family::Saxophone)) {
            let all: Vec<i32> = (0..128).filter(|&p| basic(inst, p).is_some()).collect();
            assert_eq!(all.len() as i32, all[all.len() - 1] - all[0] + 1, "{} has a gap", inst.id);
            for &p in &all {
                assert_eq!(diagram(inst.id, basic(inst, p).unwrap()).1, 0, "{} {p}", inst.id);
            }
            counts.push((inst.id, all[0], all[all.len() - 1]));
        }
        let range = |id: &str| counts.iter().find(|c| c.0 == id).map(|c| (c.1, c.2)).unwrap();
        // B3 to C7, A♯3 to F6, E3 to G6, B♭3 to F♯6, B♭1 to B♭4, C4 to D6.
        assert_eq!([range("flute"), range("oboe"), range("clarinet"), range("alto-sax"), range("bassoon"), range("recorder")], [(59, 96), (58, 89), (52, 91), (58, 90), (34, 70), (60, 86)]);
        assert_eq!([range("bass-clarinet"), range("contrabassoon"), range("baritone-sax")], [(48, 91), (33, 74), (57, 90)]);
        assert_eq!(basic(lookup("clarinet").unwrap(), 67), Some("---|---"), "open G");
    }
}
