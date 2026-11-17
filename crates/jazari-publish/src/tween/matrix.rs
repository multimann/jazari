//! Matrix interpolation as Flash 8 bakes it.
//!
//! Calibrated on the `tweens` fixture and the `tween-probes/matrices`,
//! `tpoint`, `ease`, `decompose`, `undo` and `halfturns` probes, and scored
//! on the held-out probes `heldout`, `heldout2` and `heldout3` (random
//! keyframes; of the rules, only [`NEAR_ENTRY`] was fitted on the first
//! two). Flash 8 works in its own units throughout: matrix entries and
//! scales in 1/65536, angles in 1/65536 degree, translations in twips.
//!
//! 1. Each keyframe matrix (16.16, as Flash stores it) is decomposed into
//!    the lengths of its axes, `sx` of `(a, b)` and `sy` of `(c, d)`
//!    ([`length`]), the rotation `ry`, the angle of `(a, b)`, and the skew
//!    angle `rx`, the angle of `(d, −c)` ([`angle`]). Neither is exact:
//!    - an angle is the arctangent of `|y / x|` rounded to 16.16, or, when
//!      that ratio is above 1, 90° less the arctangent of its 16.16
//!      reciprocal; the result is rounded to 1/65536 degree. A truncated 6°
//!      matrix decomposes to 5.99990°, not `atan2`'s 5.99976°, which
//!      decides on which side of a sine table entry an in-between lands;
//!    - a length is the larger component times `√(1 + r²)`, `r` the
//!      smaller component over the larger one rounded to 16.16, the root
//!      taken from a 65-entry table (`r` in steps of 1/64, entries
//!      truncated to 16.16) by linear interpolation, or, a few units under
//!      the next entry, from that entry down ([`length`]). It is up to
//!      2.5/65536 off `|v|`, as Flash 8's own lengths are: a truncated 6°
//!      matrix, `|v|` = 0.9999844, has length 1, a truncated 10° one
//!      65537/65536. This approximates Flash 8's rule (see the residuals).
//!
//!    Scales stay positive: a mirrored keyframe has `ry` and `rx` 180° apart.
//! 2. Each axis turns by [`rotation_delta`] between its own keyframe
//!    angles: the rotation `ry` from `ry0` to `ry1` and the y axis `rx` from
//!    `rx0` to `rx1`, each the way the rotate mode says (in auto mode each
//!    its own short way; clockwise, a y axis turning 3° back turns 357°
//!    forward). An exact half turn in auto mode keeps its sign (180° to 0°
//!    is −180°). With rotate "none", `rx` keeps its skew to `ry`. Each turn
//!    is scaled by the 16.16 progress in 1/65536 degree, rounded (halves
//!    up). With `rx` turned by the rotation's turn plus the skew change, 20
//!    of the 43 layers of `tween-probes/halfturns` (mirrored keyframes,
//!    skewed keyframes turning about 180°, small skew changes in CW and CCW
//!    tweens) were off on every in-between.
//! 3. Scales interpolate in 16.16: the difference is scaled by the 16.16
//!    progress (halves up). They stay at the start values when the tween's
//!    "scale" option is off.
//! 4. The in-between is not built directly but by Flash's fixed-point matrix
//!    concatenation ([`Fixed::then`], every product rounded to whole units)
//!    of the start keyframe's matrix with a *delta* taken about the start
//!    keyframe's transformation point `P0` (stage twips):
//!
//!    `M0 · (L0⁻¹ about P0) · S · K · T(P)`
//!
//!    where `L0⁻¹` undoes the start keyframe's linear part ([`Fixed::undo`]:
//!    an axis-aligned one by the reciprocals of `a` and `d`, rounded; any
//!    other by the exact inverse, each entry truncated to 16.16; left out
//!    when that part is the identity) and carries `−P0` as Flash's inverse
//!    does (the products for `P0`, negated afterwards: [`Fixed::about`]),
//!    `S` is the scale step, `K` the axes built with Flash's table
//!    trigonometry ([`super::trig`], each sine and cosine rounded to 16.16)
//!    and `P` the frame's transformation point, rounded to twips. The
//!    rounding of the products is what moves an off-centre tween by 1 to 3
//!    twips from the exact position (`tween-probes/tpoint` and the scale
//!    layers of `tween-probes/ease` are exact only this way), and the undo
//!    step is what scales a rotated start keyframe's in-betweens by a few
//!    units of 1/65536 (`tween-probes/matrices`, `undo`).
//! 5. The *transformation point* moves on a straight line between its two
//!    keyframe positions (`P0`, `P1`). On a motion guide ([`Guided`]) it is
//!    where the guide puts it instead (`guides`, `guide-probes`).
//! 6. **Orient to path** on a guide: the keyframes' rotations are taken
//!    relative to the path's travel direction there (`ry0 − τ0`,
//!    `ry1 − τ1`); those offsets turn with the rotate mode exactly as `ry`
//!    does without a guide, and the in-between rotation is the direction at
//!    the frame's point plus the offset, `rx` keeping its skew to it
//!    (`guide-probes/orient`: within 0.2°, the sine table's quirk).
//!
//! Known residuals (measured bounds per layer in `tests/tween_oracle.rs`):
//!
//! - Flash 8's arctangent is not exact: up to about 10/65536 degree off the
//!   arctangent of the 16.16 ratio (40°: −9, 30°: +2; no table, CORDIC or
//!   16.16-radian model found reproduces it). That only matters where an
//!   in-between lands next to a sine table entry, where it then lands on
//!   the entry's other side: about 200/65536 at scale 1 (`skew_x`,
//!   `skew_y`, `decompose` `d30`, `undo` `ut30`), more at larger scales
//!   (`aniso` 314, `no_scale` 321, `decompose` `d2x30` 369), with
//!   translations within 1 twip (2 on `undo` `ur30` and `uc08_50`).
//! - Lengths are approximate: [`length`] gives Flash 8's length for 84 of
//!   the 85 vectors fitted on `decompose` and `undo`, (69512, 69511) of
//!   `tpoint` and the `guides` fixture, and 27 of the 36 vectors fitted on
//!   the held-out probes `heldout` and `heldout2`; the others are 1 or 2
//!   units off ((65536, 18282) is 68039 in Flash 8 and 68038 here,
//!   (93461, 6335) 93678 and 93676). Further under a table entry than
//!   [`NEAR_ENTRY`], Flash 8 sometimes takes the root from that entry down
//!   and sometimes not, even at the same distance: `decompose` `d30`'s
//!   (56755, 32768) and (65536, 26574), both 50 under, are 65536 and 70719
//!   in Flash 8 and one unit less here, while (65536, 54222) and
//!   (65536, 14286), also 50 under, are as here. No 65-entry table in
//!   16.16 (each entry within 3 of `√(1 + (i/64)²)`) with linear
//!   interpolation gives all 121 fitted lengths, whichever way `r`, the
//!   interpolation and the product are rounded (the best misses 4).
//! - A translation that lands within 0.004 twip of a half twip rounds the
//!   other way on some frames (`tween-probes/halves`: 101 of 930 values,
//!   the same with or without a guide that Flash ignores; not explained).

use jazari_xfl::model::{Matrix, MotionTween, Pt, RotateMode};

use super::ease::round_half_up;
use super::trig::{cos_deg, sin_deg};

/// A keyframe matrix split the way Flash 8 tweens it, in Flash's units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Parts {
    /// Length of the x axis, 1/65536.
    pub sx: f64,
    /// Length of the y axis, 1/65536.
    pub sy: f64,
    /// Angle of the y axis from vertical, 1/65536 degree.
    pub rx: f64,
    /// Angle of the x axis from horizontal (the rotation), 1/65536 degree.
    pub ry: f64,
}

/// One degree in Flash's angle unit (1/65536 degree).
const DEGREE: f64 = 65536.0;

/// Decomposes a matrix (its linear part, rounded to 16.16 as the SWF
/// stores it) into [`Parts`].
pub(super) fn decompose(m: &Matrix) -> Parts {
    let f = Fixed::of(m);
    Parts {
        sx: length(f.a, f.b),
        sy: length(f.c, f.d),
        rx: angle(f.d, -f.c),
        ry: angle(f.a, f.b),
    }
}

/// The angle of the vector `(x, y)` (16.16 units) in 1/65536 degree, in
/// (−180°, 180°], as Flash 8 takes it: the arctangent of `|y / x|` rounded
/// to 16.16 (halves up), or, when that ratio is above 1, 90° less the
/// arctangent of its reciprocal rounded to 16.16; then rounded to 1/65536
/// degree. It differs from `atan2` by up to ~2e-4° (`tween-probes/matrices`:
/// the frames of `r0_6`, `r10_100` and `r170_m170` that land next to a
/// sine table entry; `decompose`: a 55° vector takes the reciprocal, 38
/// units of 1/65536 degree away from the smaller-over-larger ratio).
fn angle(x: f64, y: f64) -> f64 {
    if !x.is_finite() || !y.is_finite() || (x == 0.0 && y == 0.0) {
        return 0.0;
    }
    let a = if x == 0.0 {
        90.0
    } else {
        let r = round_half_up(y.abs() / x.abs() * 65536.0);
        if r <= 65536.0 {
            (r / 65536.0).atan().to_degrees()
        } else {
            90.0 - (round_half_up(65536.0 * 65536.0 / r) / 65536.0)
                .atan()
                .to_degrees()
        }
    };
    let a = if x < 0.0 { 180.0 - a } else { a };
    round_half_up(if y < 0.0 { -a } else { a } * DEGREE)
}

/// How close (in 1/65536 of `r`) under the next table entry [`length`]
/// takes the root from that entry down: a fitted value, not a rule of
/// Flash 8's that the data show. The fitted lengths bound it to 8..11:
/// `tween-probes/heldout2` `nf3` (`r` 8 under an entry) needs it and `nf4`
/// (12 under) does not. It chose between three rules on `heldout3`, built
/// afterwards: plain interpolation and this one leave 417 of its frames'
/// a..d off, a window of 128 (fitted on `decompose` and `undo` alone,
/// where it got all 85 lengths) 512.
const NEAR_ENTRY: f64 = 8.0;

/// The length of the vector `(x, y)` (16.16 units) as Flash 8 takes it, as
/// far as the probes tell: the larger component times `√(1 + r²)`, `r` the
/// smaller component over the larger one rounded to 16.16, and the product
/// rounded. The root comes from a table of 65 entries (`r` in steps of
/// 1/64, each entry truncated to 16.16): interpolated linearly from the
/// entry below and rounded, or, within [`NEAR_ENTRY`] of the next entry,
/// from that entry down with the difference truncated (a 45° vector one
/// unit off the diagonal is as long as the diagonal). A vector on an axis
/// is its component. 1 or 2 units off Flash 8 for some vectors (the
/// module's residuals).
fn length(x: f64, y: f64) -> f64 {
    let (x, y) = (x.abs(), y.abs());
    let (major, minor) = if x >= y { (x, y) } else { (y, x) };
    if minor == 0.0 || !major.is_finite() {
        return major;
    }
    let entry = |i: f64| ((1.0 + (i / 64.0) * (i / 64.0)).sqrt() * 65536.0).trunc();
    // 0 < r <= 65536, so the entry index is at most 64.
    let r = round_half_up(minor / major * 65536.0);
    let (i, f) = ((r / 1024.0).floor(), r % 1024.0);
    let (lo, hi) = (entry(i), entry(i + 1.0));
    let root = if f >= 1024.0 - NEAR_ENTRY {
        hi - ((hi - lo) * (1024.0 - f) / 1024.0).floor()
    } else {
        lo + round_half_up((hi - lo) * f / 1024.0)
    };
    round_half_up(major * root / 65536.0)
}

/// An angle in degrees, normalised to (−180, 180].
pub(super) fn normalize(a: f64) -> f64 {
    if !a.is_finite() {
        return 0.0;
    }
    let mut a = a % 360.0;
    if a <= -180.0 {
        a += 360.0;
    } else if a > 180.0 {
        a -= 360.0;
    }
    a
}

/// [`rotation_delta`] in 1/65536 degree. The angles are whole units, so
/// the degrees in between are exact binary fractions and so is the result.
/// In auto mode an exact half turn keeps its sign: Flash 8 turns from 180°
/// to 0° by −180°, from 0° to 180° by 180° (`tween-probes/halfturns`,
/// `p180_0a` and `p0_180a`; a mirrored keyframe tweened to the identity,
/// `msx_a`, turns its x axis by −180°).
fn rotation_delta16(tween: &MotionTween, from: f64, to: f64) -> f64 {
    if tween.rotate == RotateMode::Auto && to - from == -180.0 * DEGREE {
        return -180.0 * DEGREE;
    }
    rotation_delta(tween, from / DEGREE, to / DEGREE) * DEGREE
}

/// The angle (degrees) the rotation turns by from `from` to `to`:
///
/// - auto: the short way;
/// - none: no turn at all (the angle stays at the start keyframe's, as in
///   the `tween-probes/matrices` probe);
/// - clockwise / counter-clockwise: the short way if it goes in that
///   direction, else the long way, plus `rotate_times` whole turns (equal
///   angles with one turn make exactly one revolution).
///
/// Positive is clockwise on screen.
pub(super) fn rotation_delta(tween: &MotionTween, from: f64, to: f64) -> f64 {
    let d = normalize(to - from);
    let turns = f64::from(tween.rotate_times.min(1000)) * 360.0;
    match tween.rotate {
        RotateMode::Auto => d,
        RotateMode::None => 0.0,
        RotateMode::Clockwise => {
            let cw = if d < 0.0 { d + 360.0 } else { d };
            cw + turns
        }
        RotateMode::CounterClockwise => {
            let ccw = if d > 0.0 { d - 360.0 } else { d };
            ccw - turns
        }
    }
}

/// Where a matrix puts a local point (pixels).
fn apply(m: &Matrix, p: Pt) -> (f64, f64) {
    (m.a * p.x + m.c * p.y + m.tx, m.b * p.x + m.d * p.y + m.ty)
}

/// Where a motion guide puts an in-between frame (see [`super::guide`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Guided {
    /// The transformation point, pixels.
    pub point: Pt,
    /// With orient to path: the travel directions (degrees) at this frame,
    /// leaving the start keyframe and arriving at the end keyframe.
    pub orient: Option<Orient>,
}

/// Path directions for orient to path, degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Orient {
    /// At this frame's point.
    pub tau: f64,
    /// Leaving the start keyframe's point.
    pub tau0: f64,
    /// Arriving at the end keyframe's point.
    pub tau1: f64,
}

/// [`interpolate_guided`] without a motion guide.
#[cfg(test)]
pub(super) fn interpolate(
    tween: &MotionTween,
    from: &Matrix,
    to: &Matrix,
    tp_from: Pt,
    tp_to: Pt,
    q: f64,
) -> Matrix {
    interpolate_guided(tween, from, to, tp_from, tp_to, q, None)
}

/// Interpolates between two keyframe placements at eased progress `q`,
/// with the transformation point (and, with orient to path, the rotation)
/// given by a motion guide when `guided` is set. `tp_from` and `tp_to` are
/// the keyframes' transformation points (local). The result is exact in
/// Fixed16 and twips: `a..d` are multiples of 1/65536 and `tx, ty`
/// multiples of 1/20 px.
pub(super) fn interpolate_guided(
    tween: &MotionTween,
    from: &Matrix,
    to: &Matrix,
    tp_from: Pt,
    tp_to: Pt,
    q: f64,
    guided: Option<&Guided>,
) -> Matrix {
    let finite = |p: Pt| p.x.is_finite() && p.y.is_finite();
    let guided = guided.filter(|g| {
        finite(g.point)
            && g.orient
                .is_none_or(|o| o.tau.is_finite() && o.tau0.is_finite() && o.tau1.is_finite())
    });
    if !from.is_finite() || !to.is_finite() || !q.is_finite() || !finite(tp_from) || !finite(tp_to)
    {
        return *from;
    }
    let p0 = decompose(from);
    let p1 = decompose(to);
    // Angles in 1/65536 degree, turned by the 16.16 progress.
    let step = round_half_up(q * 65536.0);
    let part = |v: f64| round_half_up(v * step / 65536.0);
    let skew = normalize(((p1.rx - p1.ry) - (p0.rx - p0.ry)) / DEGREE) * DEGREE;
    let (ry, rx) = match guided.and_then(|g| g.orient) {
        Some(o) => {
            // Rotations relative to the path, turned as without a guide.
            let tau = |t: f64| round_half_up(t * DEGREE);
            let (off0, off1) = (p0.ry - tau(o.tau0), p1.ry - tau(o.tau1));
            let ry = tau(o.tau) + off0 + part(rotation_delta16(tween, off0, off1));
            (ry, ry + (p0.rx - p0.ry) + part(skew))
        }
        None => {
            // Each axis turns its own way between its keyframe angles.
            let turn = rotation_delta16(tween, p0.ry, p1.ry);
            let y_turn = match tween.rotate {
                RotateMode::None => skew,
                _ => rotation_delta16(tween, p0.rx, p1.rx),
            };
            (p0.ry + part(turn), p0.rx + part(y_turn))
        }
    };
    // Scales in 16.16, stepped by the 16.16 progress.
    let scale = |s0: f64, s1: f64| if tween.scale { s0 + part(s1 - s0) } else { s0 };
    let s = Fixed::linear(scale(p0.sx, p1.sx), 0.0, 0.0, scale(p0.sy, p1.sy));
    // The axes: each sine and cosine rounded to 16.16.
    let fixed = |v: f64| round_half_up(v * 65536.0);
    let (ry, rx) = (ry / DEGREE, rx / DEGREE);
    let k = Fixed::linear(
        fixed(cos_deg(ry)),
        fixed(sin_deg(ry)),
        -fixed(sin_deg(rx)),
        fixed(cos_deg(rx)),
    );
    // The transformation point (twips) travels in a straight line, or
    // along the guide.
    let twips = |m: &Matrix, p: Pt| {
        let (x, y) = apply(m, p);
        (round_half_up(x * 20.0), round_half_up(y * 20.0))
    };
    let (x0, y0) = twips(from, tp_from);
    let (px, py) = match guided {
        Some(g) => (g.point.x * 20.0, g.point.y * 20.0),
        None => {
            let (x1, y1) = twips(to, tp_to);
            (x0 + (x1 - x0) * q, y0 + (y1 - y0) * q)
        }
    };
    // The delta about the start keyframe's transformation point: undo the
    // start keyframe's own linear part, scale, turn, move to this frame's
    // point.
    let start = Fixed::of(from);
    let mut delta = Fixed::translation(-x0, -y0);
    let base = match start.undo() {
        Undo::Identity => start,
        Undo::Inverse(u) => {
            delta = u.about(x0, y0);
            start
        }
        // A singular start keyframe (a zero scale) cannot be undone: the
        // delta then starts from its registration point alone.
        Undo::Singular => Fixed::translation(start.tx, start.ty),
    };
    let mut delta = delta.then(s).then(k);
    delta.tx += round_half_up(px);
    delta.ty += round_half_up(py);
    let m = base.then(delta).to_matrix();
    if m.is_finite() { m } else { *from }
}

/// A matrix in the units Flash stores: `a..d` in 1/65536, `tx, ty` in
/// twips, every field a whole number (held in `f64` so that hostile input
/// cannot overflow).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fixed {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    tx: f64,
    ty: f64,
}

/// What undoing a start keyframe's linear part takes.
enum Undo {
    /// Nothing: the linear part is the identity.
    Identity,
    /// This matrix (no translation).
    Inverse(Fixed),
    /// It has no inverse.
    Singular,
}

impl Fixed {
    /// A linear map (no translation).
    fn linear(a: f64, b: f64, c: f64, d: f64) -> Fixed {
        Fixed {
            a,
            b,
            c,
            d,
            tx: 0.0,
            ty: 0.0,
        }
    }

    /// A translation by whole twips.
    fn translation(tx: f64, ty: f64) -> Fixed {
        Fixed {
            tx,
            ty,
            ..Fixed::linear(65536.0, 0.0, 0.0, 65536.0)
        }
    }

    /// A placement matrix (pixels) rounded to what the SWF stores.
    fn of(m: &Matrix) -> Fixed {
        let f = |v: f64| round_half_up(v * 65536.0);
        let t = |v: f64| round_half_up(v * 20.0);
        Fixed {
            a: f(m.a),
            b: f(m.b),
            c: f(m.c),
            d: f(m.d),
            tx: t(m.tx),
            ty: t(m.ty),
        }
    }

    /// Back to pixels.
    fn to_matrix(self) -> Matrix {
        Matrix {
            a: self.a / 65536.0,
            b: self.b / 65536.0,
            c: self.c / 65536.0,
            d: self.d / 65536.0,
            tx: self.tx / 20.0,
            ty: self.ty / 20.0,
        }
    }

    /// `self` followed by `next`, the way Flash concatenates matrices:
    /// every product of a 16.16 factor is rounded to a whole unit (halves
    /// up) before the sums.
    fn then(self, next: Fixed) -> Fixed {
        let mul = |x: f64, f: f64| round_half_up(x * f / 65536.0);
        Fixed {
            a: mul(self.a, next.a) + mul(self.b, next.c),
            b: mul(self.a, next.b) + mul(self.b, next.d),
            c: mul(self.c, next.a) + mul(self.d, next.c),
            d: mul(self.c, next.b) + mul(self.d, next.d),
            tx: mul(self.tx, next.a) + mul(self.ty, next.c) + next.tx,
            ty: mul(self.tx, next.b) + mul(self.ty, next.d) + next.ty,
        }
    }

    /// `T(−p) · self` for the point `p` (whole twips), the way Flash's
    /// inverse carries the point it undoes: the products for `p` rounded
    /// (halves up), then negated. A product that ends in exactly half a
    /// twip therefore rounds away from zero, where [`Fixed::then`] of
    /// `T(−p)` would round it up (`tween-probes/undo`, layer `us2_05`:
    /// 2 twips on every frame).
    fn about(self, x: f64, y: f64) -> Fixed {
        let mul = |v: f64, f: f64| round_half_up(v * f / 65536.0);
        Fixed {
            tx: -(mul(x, self.a) + mul(y, self.c)),
            ty: -(mul(x, self.b) + mul(y, self.d)),
            ..self
        }
    }

    /// The step that undoes this matrix's linear part. An axis-aligned one
    /// (`b = c = 0`) is undone by the reciprocals of `a` and `d` rounded to
    /// 16.16 (halves up: 1/1.5 is 43691); any other by the exact inverse,
    /// each entry truncated toward zero to 16.16 (`tween-probes/undo`: 26
    /// turns set both ways, scaled, skewed and mirrored keyframes, each
    /// the only matrix that fits every frame).
    fn undo(&self) -> Undo {
        if (self.a, self.b, self.c, self.d) == (65536.0, 0.0, 0.0, 65536.0) {
            return Undo::Identity;
        }
        if self.b == 0.0 && self.c == 0.0 {
            if self.a == 0.0 || self.d == 0.0 {
                return Undo::Singular;
            }
            let f = |v: f64| round_half_up(65536.0 * 65536.0 / v);
            return Undo::Inverse(Fixed::linear(f(self.a), 0.0, 0.0, f(self.d)));
        }
        let (a, b, c, d) = (
            self.a / 65536.0,
            self.b / 65536.0,
            self.c / 65536.0,
            self.d / 65536.0,
        );
        let det = a * d - b * c;
        if det == 0.0 || !det.is_finite() {
            return Undo::Singular;
        }
        let f = |v: f64| (v / det * 65536.0).trunc();
        Undo::Inverse(Fixed::linear(f(d), f(-b), f(-c), f(a)))
    }
}
