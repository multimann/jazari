//! Matrix interpolation as Flash 8 bakes it.
//!
//! Calibrated on the `tweens` fixture and the `tween-probes/matrices`,
//! `tween-probes/tpoint` and `tween-probes/ease` probes:
//!
//! 1. Each keyframe matrix (16.16, as Flash stores it) is decomposed into
//!    `sx = |(a, b)|`, `sy = |(c, d)|`, the rotation `ry`, the angle of
//!    `(a, b)`, and the skew angle `rx`, the angle of `(d, −c)`, in degrees.
//!    Flash 8 takes an angle as the arctangent of the smaller component over
//!    the larger one *rounded to 16.16* ([`angle`]), not as an exact
//!    `atan2`: a truncated 6° matrix decomposes to 5.99990°, not 5.99976°,
//!    which decides on which side of a sine table entry an in-between lands.
//!    Scales stay positive: a mirrored keyframe has `ry` and `rx` 180° apart.
//! 2. The rotation turns by [`rotation_delta`]; `rx` turns by the same amount
//!    plus the short-way change of `rx − ry` (the skew).
//! 3. Scales interpolate in 16.16: both keyframe scales are rounded to
//!    16.16 and the difference is scaled by the 16.16 progress (halves up).
//!    They stay at the start values when the tween's "scale" option is off.
//! 4. The in-between is not built directly but by Flash's fixed-point matrix
//!    concatenation ([`Fixed::then`], every product rounded to whole units)
//!    of the start keyframe's matrix with a *delta* taken about the start
//!    keyframe's transformation point `P0` (stage twips):
//!
//!    `M0 · T(−P0) · L0⁻¹ · S · K · T(P)`
//!
//!    where `L0⁻¹` undoes the start keyframe's linear part (each entry of
//!    the exact inverse truncated to 16.16; left out when that part is the
//!    identity), `S` is the scale step, `K` the axes built with Flash's
//!    table trigonometry ([`super::trig`], each sine and cosine rounded to
//!    16.16) and `P` the frame's transformation point, rounded to twips.
//!    The rounding of the products is what moves an off-centre tween by 1
//!    to 3 twips from the exact position (`tween-probes/tpoint` and the
//!    scale layers of `tween-probes/ease` are exact only this way), and the
//!    undo step is what scales a rotated start keyframe's in-betweens by a
//!    few units of 1/65536 (`tween-probes/matrices`).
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
//! - The undo step is not exact for every start keyframe: Flash 8 rounds
//!   some inverse entries up where truncation is right for others. A
//!   turned start keyframe can still be 1-2/65536 and up to 2 twips off
//!   (`r10_100`: 2 twips, where the rule before the fixed-point products
//!   was within 1).
//! - Flash 8 takes some keyframe scales near 1 as 1 (a truncated 6°
//!   rotation, `|v|` = 0.9999844), which this rule does not reproduce:
//!   1/65536 on most frames, 7/65536 where that moves an angle across a
//!   table entry, and 1 twip on two frames of `r0_6` (exact before).
//! - A frame next to a sine table entry can land on its other side for any
//!   turned keyframe, not only a skewed or anisotropic one: about 200/65536
//!   at scale 1 (`skew_x`, `skew_y`, `ccw_long`; up to 214 on plainly
//!   turned keyframes of a held-out Flash 8 probe), growing with the
//!   keyframe's scale (`aniso` 340, `no_scale` 316; 404 at an even scale
//!   of 2 in the held-out probe), with translations within 2 twips.

use jazari_xfl::model::{Matrix, MotionTween, Pt, RotateMode};

use super::ease::round_half_up;
use super::trig::{cos_deg, sin_deg};

/// A keyframe matrix split the way Flash 8 tweens it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Parts {
    /// Length of the x axis.
    pub sx: f64,
    /// Length of the y axis.
    pub sy: f64,
    /// Angle of the y axis from vertical, degrees.
    pub rx: f64,
    /// Angle of the x axis from horizontal (the rotation), degrees.
    pub ry: f64,
}

/// Rounds to the nearest 1/65536 (Flash stores matrices in 16.16).
fn q16(v: f64) -> f64 {
    (v * 65536.0).round() / 65536.0
}

/// Decomposes a matrix (its linear part) into [`Parts`].
pub(super) fn decompose(m: &Matrix) -> Parts {
    let (a, b, c, d) = (q16(m.a), q16(m.b), q16(m.c), q16(m.d));
    Parts {
        sx: a.hypot(b),
        sy: c.hypot(d),
        rx: angle(d, -c),
        ry: angle(a, b),
    }
}

/// The angle of the vector `(x, y)` in degrees, in (−180, 180], as Flash 8
/// takes it: the arctangent of the smaller component over the larger one,
/// that ratio rounded to 16.16 (halves up) first. It differs from `atan2`
/// by up to ~2e-4° (`tween-probes/matrices`: the frames of `r0_6`,
/// `r10_100` and `r170_m170` that land next to a sine table entry).
fn angle(x: f64, y: f64) -> f64 {
    if x == 0.0 && y == 0.0 {
        return 0.0;
    }
    let ratio = |n: f64, d: f64| round_half_up(n / d * 65536.0) / 65536.0;
    if x.abs() >= y.abs() {
        let a = ratio(y, x).atan().to_degrees();
        match (x < 0.0, y < 0.0) {
            (false, _) => a,
            (true, false) => a + 180.0,
            (true, true) => a - 180.0,
        }
    } else {
        let a = 90.0 - ratio(x, y).atan().to_degrees();
        if y < 0.0 { a - 180.0 } else { a }
    }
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
    let skew = normalize((p1.rx - p1.ry) - (p0.rx - p0.ry));
    let (ry, rx) = match guided.and_then(|g| g.orient) {
        Some(o) => {
            // Rotations relative to the path, turned as without a guide.
            let (off0, off1) = (p0.ry - o.tau0, p1.ry - o.tau1);
            let ry = o.tau + off0 + rotation_delta(tween, off0, off1) * q;
            (ry, ry + (p0.rx - p0.ry) + skew * q)
        }
        None => {
            let turn = rotation_delta(tween, p0.ry, p1.ry);
            (p0.ry + turn * q, p0.rx + (turn + skew) * q)
        }
    };
    // Scales in 16.16, stepped by the 16.16 progress.
    let fixed = |v: f64| round_half_up(v * 65536.0);
    let step = round_half_up(q * 65536.0);
    let scale = |v0: f64, v1: f64| {
        let (s0, s1) = (fixed(v0), fixed(v1));
        if tween.scale {
            s0 + round_half_up((s1 - s0) * step / 65536.0)
        } else {
            s0
        }
    };
    let s = Fixed::linear(scale(p0.sx, p1.sx), 0.0, 0.0, scale(p0.sy, p1.sy));
    // The axes: each sine and cosine rounded to 16.16.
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
            delta = delta.then(u);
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

    /// The step that undoes this matrix's linear part: each entry of the
    /// exact inverse, truncated toward zero to 16.16.
    fn undo(&self) -> Undo {
        if (self.a, self.b, self.c, self.d) == (65536.0, 0.0, 0.0, 65536.0) {
            return Undo::Identity;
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
