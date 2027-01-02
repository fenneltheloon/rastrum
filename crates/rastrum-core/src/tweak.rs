//! One-off adjustments of a notation object: the options that every object's
//! long form takes, `#prall(scale: 1.1, dy: -0.5)`, `#slur(color: red)[c4 d]`.
//!
//! A [`Tweak`] changes how one object is drawn, after the engraver has placed
//! it. It travels from the parser through the score model to the layout,
//! which draws the object inside [`Canvas::tweaked`](crate::render::Canvas::tweaked).
//! Options that only some objects have (`placement`, `style`) are kept by
//! name in [`Tweak::opts`].

use crate::ast::{Articulation, LineText};
use crate::commands::{Param, ParamKind};
use crate::pitch::Frac;

/// The options every notation object takes, for the command table.
pub const COMMON: &[Param] = &[
    named("dx", "number", "Move it right by this many staff spaces (left when negative)."),
    named("dy", "number", "Move it down by this many staff spaces (up when negative), as in Typst."),
    named("scale", "number | percent | (x: …, y: …)", "Size relative to the normal size: `1.2`, `120%`, or a dictionary for each direction, `(x: 1.5, y: 1)`. A negative factor mirrors."),
    named("color", "color", "A Typst colour: `red`, `rgb(\"#c00\")`."),
    named("hide", "bool", "Leave it out of the drawing but keep its place."),
    named("rotate", "angle", "Turn it clockwise: `15deg`, `-0.2rad`."),
    named("opacity", "number | percent", "From `0` (invisible) to `1` (the default): `0.4`, `40%`."),
    named("origin", "center | left | right | top | bottom", "The point that stays in place when it is scaled, turned or skewed, also combined: `top + left`. Default: the point it is placed by (a mark's edge nearest its note, a text's start), and its centre for `rotate` and `skew`."),
    named("skew", "angle | (x: …, y: …)", "Slant it: `10deg` leans it horizontally."),
];

const fn named(name: &'static str, values: &'static str, doc: &'static str) -> Param {
    Param { name, kind: ParamKind::Named, values, doc, own: false }
}

/// True if `name` is an option every object takes.
pub fn is_common(name: &str) -> bool {
    COMMON.iter().any(|p| p.name == name)
}

/// Texts written beside an object or along it: `#dynamic(after: "dolce")[f]`,
/// `#dynamic(along: (50%: "molto"))[<]`.
#[derive(Clone, Debug, Default, PartialEq, Hash)]
pub struct MarkTexts {
    /// In front of it, and behind it.
    pub before: Option<LineText>,
    pub after: Option<LineText>,
    /// Along it: where, in percent of its length as written, and the text.
    pub along: Vec<(String, LineText)>,
}

impl MarkTexts {
    pub fn is_empty(&self) -> bool {
        self.before.is_none() && self.after.is_none() && self.along.is_empty()
    }

    /// The texts along it, each with its place as a fraction of the length.
    pub fn places(&self) -> impl Iterator<Item = (f64, &LineText)> {
        self.along.iter().map(|(at, t)| (at.parse::<f64>().unwrap_or(50.0) / 100.0, t))
    }

    /// Every text, for measuring.
    pub fn all(&self) -> impl Iterator<Item = &LineText> {
        self.before.iter().chain(self.along.iter().map(|a| &a.1)).chain(&self.after)
    }
}

/// The adjustments of one object. Lengths are in staff spaces, y down;
/// angles in degrees, clockwise.
#[derive(Clone, Debug, PartialEq)]
pub struct Tweak {
    pub scale: (f64, f64),
    pub dx: f64,
    pub dy: f64,
    pub rotate: f64,
    pub skew: (f64, f64),
    /// The fixed point, as fractions of the object's box from its top left.
    pub origin: Option<(f64, f64)>,
    /// `#rrggbb`, as [`crate::color`] reads it.
    pub color: Option<String>,
    pub opacity: f64,
    pub hide: bool,
    /// The object's own options, checked, by name.
    pub opts: Vec<(&'static str, String)>,
    /// The texts beside it and along it.
    pub texts: MarkTexts,
}

/// An adjustment, if there is one.
pub type Tw = Option<Box<Tweak>>;

impl Default for Tweak {
    fn default() -> Self {
        Tweak { scale: (1.0, 1.0), dx: 0.0, dy: 0.0, rotate: 0.0, skew: (0.0, 0.0), origin: None, color: None, opacity: 1.0, hide: false, opts: vec![], texts: MarkTexts::default() }
    }
}

impl Eq for Tweak {}

impl std::hash::Hash for Tweak {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        let Tweak { scale, dx, dy, rotate, skew, origin, color, opacity, hide, opts, texts } = self;
        for v in [scale.0, scale.1, *dx, *dy, *rotate, skew.0, skew.1, *opacity] {
            v.to_bits().hash(state);
        }
        origin.map(|o| (o.0.to_bits(), o.1.to_bits())).hash(state);
        color.hash(state);
        hide.hash(state);
        opts.hash(state);
        texts.hash(state);
    }
}

impl Tweak {
    /// The object's own option `name`, if given.
    pub fn opt(&self, name: &str) -> Option<&str> {
        self.opts.iter().find(|o| o.0 == name).map(|o| o.1.as_str())
    }

    /// The object's own option `name`, a number.
    pub fn number(&self, name: &str) -> Option<f64> {
        self.opt(name)?.parse().ok()
    }

    /// The object's own option `name`, `true` or `false`.
    pub fn flag(&self, name: &str) -> Option<bool> {
        self.opt(name).map(|v| v == "true")
    }

    /// `placement: above` (`Some(true)`) or `below`; `None`: automatic.
    pub fn above(&self) -> Option<bool> {
        match self.opt("placement") {
            Some("above") => Some(true),
            Some("below") => Some(false),
            _ => None,
        }
    }

    /// Whether it changes how the object is drawn (its own options aside).
    pub fn is_plain(&self) -> bool {
        *self == Tweak { opts: self.opts.clone(), texts: self.texts.clone(), ..Tweak::default() }
    }

    /// Both adjustments on one object: this one, and `outer` round it
    /// (`#note(dy: 1)[ #note(color: red)[c4] ]`).
    pub fn within(mut self, outer: &Tweak) -> Tweak {
        self.scale = (self.scale.0 * outer.scale.0, self.scale.1 * outer.scale.1);
        self.dx += outer.dx;
        self.dy += outer.dy;
        self.rotate += outer.rotate;
        self.skew = (self.skew.0 + outer.skew.0, self.skew.1 + outer.skew.1);
        self.origin = self.origin.or(outer.origin);
        self.color = self.color.or_else(|| outer.color.clone());
        self.opacity *= outer.opacity;
        self.hide |= outer.hide;
        self.texts.before = self.texts.before.or_else(|| outer.texts.before.clone());
        self.texts.after = self.texts.after.or_else(|| outer.texts.after.clone());
        if self.texts.along.is_empty() {
            self.texts.along = outer.texts.along.clone();
        }
        for (k, v) in &outer.opts {
            if self.opt(k).is_none() {
                self.opts.push((k, v.clone()));
            }
        }
        self
    }

    /// Without its size, for an object whose engraver draws it at that size.
    pub fn unscaled(&self) -> Tweak {
        Tweak { scale: (1.0, 1.0), ..self.clone() }
    }

    /// The size to draw an object at where the engraver takes it into account,
    /// so that what stacks on the object follows: its scale, unless that
    /// differs by direction or mirrors it.
    pub fn size(&self) -> f64 {
        if self.scale.0 == self.scale.1 && self.scale.0 > 0.0 { self.scale.0 } else { 1.0 }
    }

    /// What is left to do to an object drawn at [`Tweak::size`].
    pub fn rest(&self) -> Tweak {
        if self.size() == 1.0 { self.clone() } else { self.unscaled() }
    }

    /// Read the common option `name` from its value as written. The error is
    /// what was expected.
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        let v = value.trim();
        match name {
            "scale" => {
                let s = pair(v, 1.0, factor).ok_or("a factor such as `1.2` or `120%`, or `(x: 1.5, y: 1)`")?;
                if s.0 == 0.0 || s.1 == 0.0 {
                    return Err("a factor other than 0; leave an object out with `hide: true`".into());
                }
                self.scale = s;
            }
            "dx" | "dy" => {
                let n = number(v).filter(|n| n.abs() <= 1000.0).ok_or_else(|| format!("a distance in staff spaces, e.g. `{name}: -0.5`"))?;
                *(if name == "dx" { &mut self.dx } else { &mut self.dy }) = n;
            }
            "rotate" => self.rotate = angle(v).ok_or("an angle, e.g. `15deg`")?,
            "skew" => {
                let s = pair(v, f64::NAN, angle).ok_or("an angle, e.g. `10deg`, or `(x: 10deg, y: 0deg)`")?;
                // One angle leans it horizontally only.
                let s = if v.starts_with('(') { (or(s.0, 0.0), or(s.1, 0.0)) } else { (s.0, 0.0) };
                if s.0.abs() >= 90.0 || s.1.abs() >= 90.0 {
                    return Err("an angle under 90deg".into());
                }
                self.skew = s;
            }
            "origin" => self.origin = Some(origin(v).ok_or("`center`, `left`, `right`, `top`, `bottom`, or two of them: `top + left`")?),
            "color" => self.color = Some(crate::color::parse(v).ok_or(crate::color::EXPECTED)?),
            "opacity" => self.opacity = factor(v).filter(|o| (0.0..=1.0).contains(o)).ok_or("a number from 0 to 1, or a percentage: `0.5`, `50%`")?,
            "hide" => {
                self.hide = match v {
                    "true" | "on" | "yes" => true,
                    "false" | "off" | "no" => false,
                    _ => return Err("`true` or `false`".into()),
                }
            }
            _ => return Err("an option every object takes".into()),
        }
        Ok(())
    }

    /// The matrix `[a, b, c, d, e, f]` (as in SVG) that draws an object
    /// adjusted. `rect` is its box; `anchor` the point it is placed by, which
    /// scaling keeps in place unless `origin` says otherwise.
    pub fn matrix(&self, rect: [f64; 4], anchor: Option<(f64, f64)>) -> [f64; 6] {
        let at = |(u, v): (f64, f64)| (rect[0] + (rect[2] - rect[0]) * u, rect[1] + (rect[3] - rect[1]) * v);
        let fixed = self.origin.map(at);
        let s = fixed.or(anchor).unwrap_or_else(|| at((0.5, 0.5)));
        let grown = about(s, [self.scale.0, 0.0, 0.0, self.scale.1, 0.0, 0.0]);
        // The centre of what is turned: the scaled object's.
        let r = fixed.unwrap_or_else(|| apply(&grown, at((0.5, 0.5))));
        let (sin, cos) = self.rotate.to_radians().sin_cos();
        let slant = [1.0, self.skew.1.to_radians().tan(), self.skew.0.to_radians().tan(), 1.0, 0.0, 0.0];
        let turned = about(r, multiply(&[cos, sin, -sin, cos, 0.0, 0.0], &slant));
        multiply(&[1.0, 0.0, 0.0, 1.0, self.dx, self.dy], &multiply(&turned, &grown))
    }
}

/// `m` with `p` as its origin.
fn about(p: (f64, f64), m: [f64; 6]) -> [f64; 6] {
    multiply(&[1.0, 0.0, 0.0, 1.0, p.0, p.1], &multiply(&m, &[1.0, 0.0, 0.0, 1.0, -p.0, -p.1]))
}

/// The matrix that applies `n`, then `m`.
pub fn multiply(m: &[f64; 6], n: &[f64; 6]) -> [f64; 6] {
    [
        m[0] * n[0] + m[2] * n[1],
        m[1] * n[0] + m[3] * n[1],
        m[0] * n[2] + m[2] * n[3],
        m[1] * n[2] + m[3] * n[3],
        m[0] * n[4] + m[2] * n[5] + m[4],
        m[1] * n[4] + m[3] * n[5] + m[5],
    ]
}

pub fn apply(m: &[f64; 6], (x, y): (f64, f64)) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// The box round the box `b` transformed by `m`.
pub fn transform_box(m: &[f64; 6], b: [f64; 4]) -> [f64; 4] {
    let p = [(b[0], b[1]), (b[2], b[1]), (b[0], b[3]), (b[2], b[3])].map(|p| apply(m, p));
    let fold = |f: fn(f64, f64) -> f64, v: [f64; 4]| v.into_iter().reduce(f).unwrap_or(0.0);
    let (xs, ys) = (p.map(|p| p.0), p.map(|p| p.1));
    [fold(f64::min, xs), fold(f64::min, ys), fold(f64::max, xs), fold(f64::max, ys)]
}

/// [`Tweak::size`] of an adjustment, if there is one.
pub fn size(t: &Tw) -> f64 {
    t.as_ref().map_or(1.0, |t| t.size())
}

/// [`Tweak::rest`] of an adjustment, if there is one.
pub fn rest(t: &Tw) -> Option<Tweak> {
    t.as_ref().map(|t| t.rest())
}

/// The texts beside and along an object, if it has any.
pub fn texts(t: Option<&Tweak>) -> Option<&MarkTexts> {
    t.map(|t| &t.texts).filter(|t| !t.is_empty())
}

/// An adjustment with the texts of `t` alone.
pub fn texts_only(t: Option<&Tweak>) -> Tw {
    texts(t).map(|x| Box::new(Tweak { texts: x.clone(), ..Tweak::default() }))
}

fn or(v: f64, default: f64) -> f64 {
    if v.is_nan() { default } else { v }
}

fn number(v: &str) -> Option<f64> {
    v.trim().parse::<f64>().ok().filter(|n| n.is_finite())
}

/// `1.2` or `120%`.
fn factor(v: &str) -> Option<f64> {
    match v.trim().strip_suffix('%') {
        Some(p) => number(p).map(|n| n / 100.0),
        None => number(v),
    }
}

/// `15deg` or `0.3rad`, in degrees.
fn angle(v: &str) -> Option<f64> {
    let v = v.trim();
    if let Some(n) = v.strip_suffix("deg") {
        number(n)
    } else if let Some(n) = v.strip_suffix("rad") {
        number(n).map(f64::to_degrees)
    } else {
        number(v).filter(|n| *n == 0.0)
    }
}

/// One value for both directions, or `(x: …, y: …)`, where a direction left
/// out is `default`.
fn pair(v: &str, default: f64, read: fn(&str) -> Option<f64>) -> Option<(f64, f64)> {
    let Some(inner) = v.strip_prefix('(').and_then(|v| v.strip_suffix(')')) else { return read(v).map(|n| (n, n)) };
    let mut out = (default, default);
    for field in inner.split(',').filter(|f| !f.trim().is_empty()) {
        let (key, value) = field.split_once(':')?;
        match key.trim() {
            "x" => out.0 = read(value)?,
            "y" => out.1 = read(value)?,
            _ => return None,
        }
    }
    Some(out)
}

/// A Typst alignment as fractions of a box.
fn origin(v: &str) -> Option<(f64, f64)> {
    let (mut x, mut y) = (None, None);
    for word in v.split('+') {
        let (slot, at) = match word.trim() {
            "center" => (&mut x, 0.5),
            "left" => (&mut x, 0.0),
            "right" => (&mut x, 1.0),
            "horizon" => (&mut y, 0.5),
            "top" => (&mut y, 0.0),
            "bottom" => (&mut y, 1.0),
            _ => return None,
        };
        if slot.replace(at).is_some() {
            return None;
        }
    }
    Some((x.unwrap_or(0.5), y.unwrap_or(0.5)))
}

/// Which object an adjustment is for, where the object has no record of its
/// own in the score model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Obj {
    // Of an event.
    /// The whole note, rest or slash, with all that is drawn with it.
    Event,
    Stem,
    Flag,
    Dots,
    /// The beam that starts at the event.
    Beam,
    /// The ties from it.
    Tie,
    /// The `n`th slur that starts at it, in the order they close.
    Slur(usize),
    Art(Articulation),
    Dynamic(&'static str),
    Technique(usize),
    Pedal,
    /// A symbol of a `#chords`, `#numerals` or `#figured-bass` line.
    Symbol(crate::ast::SymbolKind),
    /// The label of the cue that starts at it.
    CueLabel,
    /// The octave line that starts at it.
    Ottava,
    // At a time, on a staff.
    Clef,
    Key,
    Time,
    Tuning,
    Capo,
    // At a time, on every staff.
    Barline,
    BarNumber,
    Volta,
    Tempo,
    Rehearsal,
    Segno,
    Coda,
}

/// Adjustments of objects by time.
pub type Timed = Vec<(Frac, Obj, Tweak)>;

/// The adjustment of `obj` at time `t`.
pub fn at(list: &[(Frac, Obj, Tweak)], t: Frac, obj: Obj) -> Option<&Tweak> {
    list.iter().find(|x| x.0 == t && x.1 == obj).map(|x| &x.2)
}

/// Add an adjustment to an object's others.
pub fn add(list: &mut Vec<(Obj, Tweak)>, obj: Obj, outer: &Tweak) {
    match list.iter_mut().find(|x| x.0 == obj) {
        Some(x) => x.1 = std::mem::take(&mut x.1).within(outer),
        None => list.push((obj, outer.clone())),
    }
}

/// Take over the adjustments of the marks that a merged note takes from
/// `other` (chords of condensed or divided players).
pub fn merge_marks(list: &mut Vec<(Obj, Tweak)>, other: &[(Obj, Tweak)]) {
    for (o, t) in other {
        if matches!(o, Obj::Art(_) | Obj::Dynamic(_)) && !list.iter().any(|x| x.0 == *o) {
            list.push((*o, t.clone()));
        }
    }
}

/// The adjustment `inner`, inside `outer`.
pub fn nest(inner: Tw, outer: Option<&Tweak>) -> Tw {
    match outer {
        Some(o) => Some(Box::new(inner.map_or_else(Tweak::default, |t| *t).within(o))),
        None => inner,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tweak(options: &[(&str, &str)]) -> Tweak {
        let mut t = Tweak::default();
        for (k, v) in options {
            t.set(k, v).unwrap_or_else(|e| panic!("{k}: {v}: {e}"));
        }
        t
    }

    #[test]
    fn values() {
        assert_eq!(tweak(&[("scale", "110%")]).scale, (1.1, 1.1));
        assert_eq!(tweak(&[("scale", "(x: 2)")]).scale, (2.0, 1.0));
        assert_eq!(tweak(&[("skew", "10deg")]).skew, (10.0, 0.0));
        assert_eq!(tweak(&[("skew", "(y: 5deg)")]).skew, (0.0, 5.0));
        assert_eq!(tweak(&[("origin", "top + left")]).origin, Some((0.0, 0.0)));
        assert_eq!(tweak(&[("origin", "bottom")]).origin, Some((0.5, 1.0)));
        assert_eq!(tweak(&[("opacity", "40%")]).opacity, 0.4);
        for (k, v) in [("scale", "0"), ("scale", "big"), ("dx", "1mm"), ("rotate", "20"), ("opacity", "2"), ("origin", "left + right"), ("color", "blurple"), ("hide", "maybe"), ("skew", "90deg")] {
            assert!(Tweak::default().set(k, v).is_err(), "{k}: {v}");
        }
    }

    #[test]
    fn matrices() {
        let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9;
        let rect = [0.0, 0.0, 2.0, 4.0];
        // Scaling keeps the anchor in place; turning, the centre.
        let m = tweak(&[("scale", "2")]).matrix(rect, Some((1.0, 4.0)));
        assert!(near(apply(&m, (1.0, 4.0)), (1.0, 4.0)) && near(apply(&m, (0.0, 0.0)), (-1.0, -4.0)));
        let m = tweak(&[("rotate", "90deg")]).matrix(rect, Some((1.0, 4.0)));
        assert!(near(apply(&m, (1.0, 2.0)), (1.0, 2.0)) && near(apply(&m, (1.0, 0.0)), (3.0, 2.0)));
        // A given origin is the fixed point of both, and moving comes last.
        let m = tweak(&[("rotate", "90deg"), ("scale", "2"), ("origin", "top + left"), ("dx", "1")]).matrix(rect, None);
        assert!(near(apply(&m, (0.0, 0.0)), (1.0, 0.0)) && near(apply(&m, (1.0, 0.0)), (1.0, 2.0)));
    }

    #[test]
    fn nested() {
        let t = tweak(&[("color", "red"), ("dx", "1"), ("scale", "2")]).within(&tweak(&[("color", "blue"), ("dx", "1"), ("scale", "0.5"), ("opacity", "0.5")]));
        assert_eq!((t.color.as_deref(), t.dx, t.scale, t.opacity), (tweak(&[("color", "red")]).color.as_deref(), 2.0, (1.0, 1.0), 0.5));
    }
}
