//! The `Edge@cubics` path grammar: the cubic Bézier curves Animate keeps for
//! its drawing tools, each followed by the quadratic approximation Animate
//! computed for it.
//!
//! Everything below about the sample was measured with throwaway scripts
//! kept outside the repository; `tests::samples_cubics_decode` repeats the
//! syntax and distance checks when `JAZARI_SAMPLES` is set.
//!
//! Grammar, confirmed on every `cubics` attribute of a private Animate CC
//! sample (8,206 distinct strings across the entries of its archive), and
//! consistent with the pattern in `xfl.xsd`:
//!
//! ```text
//! cubics  := (moveto | group)*
//! moveto  := '!' num num
//! group   := '(' [point] ';' cubic+ approx ')' [point] [';']
//! cubic   := point point point      control 1, control 2, end point
//! approx  := (marker? num num)*     Animate's quadratic approximation
//! marker  := 'q' | 'Q' | 'p' | 'P'
//! point   := num ',' num
//! num     := as in `edges`: decimal or '#' 24.8 fixed point, absolute twips
//! ```
//!
//! Whitespace and commas both separate numbers, as in `edges`. In the sample:
//!
//! - every attribute holds one `!` and one group with one cubic. Several
//!   groups, and several cubics in a group, are read too (each continues
//!   from the pen; a group before any `!` starts at the origin);
//! - the optional point after `(` always equals the pen, and the one after
//!   `)` the cubic's end point. They are editor data, read and ignored;
//! - the approximation list starts with `q` at the pen and ends on the end
//!   point of the group's last cubic. Lowercase `q` is a point on the curve,
//!   uppercase `Q` the control point of a quadratic curve between two points
//!   on the curve, and a point without a marker takes the role of the point
//!   before it: after a point on the curve it is a straight line to the next
//!   one (a straight cubic is written `q x0 y0 x1 y1`). The first point
//!   always has a marker; without one it would start another cubic. `p`
//!   and `P`, which the schema allows, never occur (their meaning is
//!   unknown);
//! - the approximation has one to four pieces and stays within 6.2 twips of
//!   the cubic (median 0.22 twip, measured by sampling both curves);
//! - every number is an integer (`xfl.xsd` allows nothing else), but the
//!   `#` form of `edges` is accepted too;
//! - no `Edge` has both attributes, and no `Edge` with `cubics` has a fill
//!   or stroke: each one is an editor copy of a curve that styled `Edge`s
//!   of the same shape draw with `edges`. 97 % of the approximation pieces
//!   (16,008 of 16,504) are found exactly among those `edges` quadratics;
//!   141 more are within a twip of one (the `edges` copy has 1/256 twip
//!   fractions, the list whole twips); the other 355 were not matched (not
//!   investigated). So these edges draw nothing, and publishing them leaves
//!   the SWF unchanged.
//!
//! Decoding prefers Animate's own approximation, since it is the publish
//! data of `edges` rounded to twips; an `Edge` with styles and `cubics`
//! only (allowed by the schema, never seen) is then drawn as Animate would.
//! A group whose list is missing or inconsistent (an unknown marker, a first
//! point that is not `q`, two control points in a row, a dangling control
//! point, or a first or last point more than [`SNAP`] twips from the pen or
//! from the group's end point) is approximated by us instead: each cubic is
//! split into equal parameter steps, each step becoming one quadratic curve
//! within [`TOLERANCE`] of it, and a cubic whose control points lie on its
//! chord becomes a line. Only hostile data (absurd coordinates, or more
//! cubics than [`PIECE_BUDGET`] pays for) is approximated more coarsely;
//! such groups are counted in [`CubicPath::coarse`]. Coordinates are kept
//! as `f64` twips, as for `edges`: the publisher rounds them.

use super::{Lexer, is_number_start};
use crate::model::{PathCmd, Pt};

/// Largest distance, in twips, between a cubic curve and the quadratic
/// curves we approximate it with (before the publisher rounds to twips).
pub(crate) const TOLERANCE: f64 = 0.5;

/// How far, in twips on each axis, the first and last points of Animate's
/// approximation may be from the pen and the group's end point. They are
/// snapped to them, so the path stays joined to its neighbours.
const SNAP: f64 = 1.0;

/// Most quadratic pieces for one cubic.
const MAX_PIECES: u32 = 64;

/// Most quadratic pieces we generate for one attribute. Once it is spent,
/// each further cubic gets a single piece, so hostile input cannot multiply
/// the work.
const PIECE_BUDGET: u32 = 1 << 16;

/// The path read from a `cubics` attribute.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct CubicPath {
    /// Absolute path commands in twips: lines and quadratic curves.
    pub path: Vec<PathCmd>,
    /// Number of groups approximated by us because Animate's quadratic
    /// approximation was missing or unusable.
    pub approximated: usize,
    /// How many of those could not be kept within [`TOLERANCE`]: absurd
    /// coordinates, or more cubics than [`PIECE_BUDGET`] allows for (hostile
    /// data only).
    pub coarse: usize,
}

/// A syntax error in a `cubics` string. What was read before the group
/// holding the error is kept in `partial`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CubicsError {
    /// Byte offset of the error in the string.
    pub offset: usize,
    /// What was expected.
    pub message: String,
    /// The path read before the error.
    pub partial: CubicPath,
}

/// The role of a point in Animate's approximation list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// `q`: a point on the curve.
    OnCurve,
    /// `Q`: the control point of a quadratic curve.
    Control,
    /// `p` or `P`: never seen, meaning unknown.
    Unknown,
}

/// One `( … )` group: its cubics and Animate's approximation of them.
#[derive(Debug, Clone, PartialEq)]
struct Group {
    /// Control 1, control 2 and end point of each cubic, in order.
    cubics: Vec<[Pt; 3]>,
    /// The approximation list; `None` is a point without a marker.
    approx: Vec<(Option<Role>, Pt)>,
}

/// Parses a `cubics` attribute into absolute path commands in twips.
pub(crate) fn parse_cubics(s: &str) -> Result<CubicPath, CubicsError> {
    decode(s, true)
}

/// Parses a `cubics` attribute; `use_animate` false ignores Animate's
/// approximation and always approximates the cubics ourselves.
fn decode(s: &str, use_animate: bool) -> Result<CubicPath, CubicsError> {
    let mut lexer = Lexer { s, pos: 0 };
    let mut out = CubicPath::default();
    let mut pen: Option<Pt> = None;
    let mut budget = PIECE_BUDGET;
    loop {
        lexer.skip_separators();
        let Some(&c) = s.as_bytes().get(lexer.pos) else {
            break;
        };
        let at = lexer.pos;
        lexer.pos += 1;
        let step = match c {
            b'!' => lexer.point().map(|p| {
                out.path.push(PathCmd::MoveTo(p));
                pen = Some(p);
            }),
            b'(' => read_group(&mut lexer).map(|group| {
                let from = match pen {
                    Some(p) => p,
                    None => {
                        out.path.push(PathCmd::MoveTo(Pt::ORIGIN));
                        Pt::ORIGIN
                    }
                };
                pen = Some(emit(&group, from, use_animate, &mut out, &mut budget));
            }),
            _ => {
                let shown = s.get(at..).and_then(|r| r.chars().next()).unwrap_or('?');
                Err((at, format!("unexpected '{shown}'")))
            }
        };
        if let Err((offset, message)) = step {
            return Err(CubicsError {
                offset,
                message,
                partial: out,
            });
        }
    }
    Ok(out)
}

/// Reads a group after its `(`, up to its `)`, the optional point after it
/// and the optional `;`.
fn read_group(lexer: &mut Lexer) -> Result<Group, (usize, String)> {
    // The optional point before ';' (editor data).
    if lexer.at_number() {
        lexer.point()?;
    }
    lexer.skip_separators();
    if lexer.bytes().get(lexer.pos) != Some(&b';') {
        return Err((lexer.pos, "expected ';' after '('".to_owned()));
    }
    lexer.pos += 1;

    let mut cubics = Vec::new();
    while lexer.at_number() {
        let c1 = lexer.point()?;
        let c2 = lexer.point()?;
        let to = lexer.point()?;
        cubics.push([c1, c2, to]);
    }
    if cubics.is_empty() {
        return Err((
            lexer.pos,
            "expected a cubic curve (three points)".to_owned(),
        ));
    }

    let mut approx = Vec::new();
    loop {
        lexer.skip_separators();
        let at = lexer.pos;
        let role = match lexer.bytes().get(at) {
            Some(b')') => {
                lexer.pos += 1;
                break;
            }
            Some(b'q') => Some(Role::OnCurve),
            Some(b'Q') => Some(Role::Control),
            Some(b'p' | b'P') => Some(Role::Unknown),
            Some(&b) if is_number_start(b) => None,
            Some(_) => {
                let shown = lexer
                    .s
                    .get(at..)
                    .and_then(|r| r.chars().next())
                    .unwrap_or('?');
                return Err((at, format!("unexpected '{shown}' in a cubic group")));
            }
            None => return Err((at, "expected ')'".to_owned())),
        };
        if role.is_some() {
            lexer.pos += 1;
        }
        approx.push((role, lexer.point()?));
    }

    // The optional point after ')' (editor data), then ';'.
    if lexer.at_number() {
        lexer.point()?;
    }
    lexer.skip_separators();
    if lexer.bytes().get(lexer.pos) == Some(&b';') {
        lexer.pos += 1;
    }
    Ok(Group { cubics, approx })
}

/// Appends the path of `group`, which starts at `from`, and returns the new
/// pen: the end point of its last cubic.
fn emit(group: &Group, from: Pt, use_animate: bool, out: &mut CubicPath, budget: &mut u32) -> Pt {
    let end = group.cubics.last().map_or(from, |c| c[2]);
    let animate = if use_animate {
        animate_quadratics(&group.approx, from, end)
    } else {
        None
    };
    match animate {
        Some(cmds) => out.path.extend(cmds),
        None => {
            let mut pen = from;
            let mut within = true;
            for &[c1, c2, to] in &group.cubics {
                within &= approximate(&mut out.path, [pen, c1, c2, to], budget);
                pen = to;
            }
            out.approximated += 1;
            out.coarse += usize::from(!within);
        }
    }
    end
}

/// Whether `a` and `b` are at most [`SNAP`] twips apart on each axis.
fn near(a: Pt, b: Pt) -> bool {
    (a.x - b.x).abs() <= SNAP && (a.y - b.y).abs() <= SNAP
}

/// Animate's approximation list as path commands from `from` to `end`, or
/// `None` when it is missing or inconsistent. Its first point is the pen and
/// its last one is snapped to `end`.
fn animate_quadratics(list: &[(Option<Role>, Pt)], from: Pt, end: Pt) -> Option<Vec<PathCmd>> {
    let (&(first_role, first), rest) = list.split_first()?;
    if first_role != Some(Role::OnCurve) || !near(first, from) {
        return None;
    }
    let mut cmds = Vec::with_capacity(rest.len());
    let mut role = Role::OnCurve;
    let mut control: Option<Pt> = None;
    let mut last = from;
    for &(marker, p) in rest {
        role = marker.unwrap_or(role);
        match role {
            Role::OnCurve => {
                cmds.push(match control.take() {
                    Some(c) => PathCmd::QuadTo(c, p),
                    None => PathCmd::LineTo(p),
                });
                last = p;
            }
            Role::Control => {
                if control.replace(p).is_some() {
                    return None;
                }
            }
            Role::Unknown => return None,
        }
    }
    if control.is_some() || !near(last, end) {
        return None;
    }
    match cmds.last_mut() {
        Some(PathCmd::LineTo(p) | PathCmd::QuadTo(_, p)) => *p = end,
        _ if from != end => cmds.push(PathCmd::LineTo(end)),
        _ => {}
    }
    Some(cmds)
}

/// The point of the cubic `p` given by its blossom (polar form) at `a`, `b`
/// and `c`: `blossom(t, t, t)` is the point at `t`, and the control points
/// of the piece from `t0` to `t1` are `blossom(t0, t0, t1)` and
/// `blossom(t0, t1, t1)`.
fn blossom(p: [Pt; 4], a: f64, b: f64, c: f64) -> Pt {
    let lerp = |u: Pt, v: Pt, t: f64| Pt::new(u.x + (v.x - u.x) * t, u.y + (v.y - u.y) * t);
    let q = [
        lerp(p[0], p[1], a),
        lerp(p[1], p[2], a),
        lerp(p[2], p[3], a),
    ];
    let r = [lerp(q[0], q[1], b), lerp(q[1], q[2], b)];
    lerp(r[0], r[1], c)
}

/// Distance from `p` to the segment from `a` to `b`.
fn segment_distance(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.x - a.x - t * dx).hypot(p.y - a.y - t * dy)
}

/// Appends quadratic curves within [`TOLERANCE`] of the cubic `p` (start,
/// control 1, control 2, end), or a line when both control points lie
/// within [`TOLERANCE`] of the chord. The curve stays in the convex hull of
/// its points, so the line is then within the tolerance too. `budget` is
/// what is left of [`PIECE_BUDGET`]. Returns whether the pieces stay within
/// the tolerance (false when the piece count was capped or coordinates
/// overflowed).
fn approximate(path: &mut Vec<PathCmd>, p: [Pt; 4], budget: &mut u32) -> bool {
    let [p0, c1, c2, p3] = p;
    if segment_distance(c1, p0, p3) <= TOLERANCE && segment_distance(c2, p0, p3) <= TOLERANCE {
        path.push(PathCmd::LineTo(p3));
        return true;
    }
    // The quadratic with control (3(c1 + c2) - (p0 + p3)) / 4 differs from
    // the cubic by d·t(t - ½)(t - 1), with d = p3 - 3·c2 + 3·c1 - p0, so by
    // at most √3/36·|d|. A piece spanning 1/n of the parameter has d/n³.
    let d = Pt::new(
        p3.x - 3.0 * c2.x + 3.0 * c1.x - p0.x,
        p3.y - 3.0 * c2.y + 3.0 * c1.y - p0.y,
    );
    let error = 3f64.sqrt() / 36.0 * d.x.hypot(d.y);
    let wanted = (error / TOLERANCE).cbrt().ceil();
    let cap = MAX_PIECES.min((*budget).max(1));
    // NaN (from overflowing coordinates) takes the cap.
    let n = if wanted < 1.0 {
        1
    } else if wanted <= f64::from(cap) {
        // A whole number in 1..=cap, so the cast is exact.
        wanted as u32
    } else {
        cap
    };
    // False for NaN too.
    let within = wanted <= f64::from(n);
    *budget = budget.saturating_sub(n);
    let finite = |q: Pt| q.x.is_finite() && q.y.is_finite();
    for i in 1..=n {
        let t0 = f64::from(i - 1) / f64::from(n);
        let t1 = f64::from(i) / f64::from(n);
        let a = blossom(p, t0, t0, t0);
        let b = blossom(p, t0, t0, t1);
        let c = blossom(p, t0, t1, t1);
        let e = blossom(p, t1, t1, t1);
        let control = Pt::new(
            (3.0 * (b.x + c.x) - (a.x + e.x)) / 4.0,
            (3.0 * (b.y + c.y) - (a.y + e.y)) / 4.0,
        );
        if !finite(control) || !finite(e) {
            // Only absurd coordinates overflow: finish with a line.
            path.push(PathCmd::LineTo(p3));
            return false;
        }
        path.push(PathCmd::QuadTo(control, if i == n { p3 } else { e }));
    }
    within
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mv(x: f64, y: f64) -> PathCmd {
        PathCmd::MoveTo(Pt::new(x, y))
    }
    fn ln(x: f64, y: f64) -> PathCmd {
        PathCmd::LineTo(Pt::new(x, y))
    }
    fn qd(cx: f64, cy: f64, x: f64, y: f64) -> PathCmd {
        PathCmd::QuadTo(Pt::new(cx, cy), Pt::new(x, y))
    }

    /// One piece of a curve, for measuring distances between curves.
    #[derive(Clone, Copy)]
    enum Piece {
        Line(Pt, Pt),
        Quad(Pt, Pt, Pt),
        Cubic([Pt; 4]),
    }

    impl Piece {
        fn at(self, t: f64) -> Pt {
            match self {
                Piece::Line(a, b) => Pt::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t),
                Piece::Quad(a, c, b) => {
                    let u = 1.0 - t;
                    Pt::new(
                        u * u * a.x + 2.0 * u * t * c.x + t * t * b.x,
                        u * u * a.y + 2.0 * u * t * c.y + t * t * b.y,
                    )
                }
                Piece::Cubic(p) => blossom(p, t, t, t),
            }
        }

        /// Distance from `p` to this piece: 32 samples, each local minimum
        /// among them refined by a golden-section search (a loop has two).
        fn distance(self, p: Pt) -> f64 {
            const N: u32 = 32;
            let d = |t: f64| {
                let q = self.at(t);
                (q.x - p.x).hypot(q.y - p.y)
            };
            let samples: Vec<f64> = (0..=N).map(|i| d(f64::from(i) / f64::from(N))).collect();
            let mut best = samples.iter().copied().fold(f64::MAX, f64::min);
            let g = (5f64.sqrt() - 1.0) / 2.0;
            for i in 0..samples.len() {
                let left = i.checked_sub(1).map_or(f64::MAX, |j| samples[j]);
                let right = samples.get(i + 1).copied().unwrap_or(f64::MAX);
                if samples[i] > left || samples[i] > right {
                    continue;
                }
                let t = i as f64 / f64::from(N);
                let (mut lo, mut hi) = (
                    (t - 1.0 / f64::from(N)).max(0.0),
                    (t + 1.0 / f64::from(N)).min(1.0),
                );
                for _ in 0..40 {
                    let (m1, m2) = (hi - g * (hi - lo), lo + g * (hi - lo));
                    if d(m1) < d(m2) {
                        hi = m2;
                    } else {
                        lo = m1;
                    }
                }
                best = best.min(d((lo + hi) / 2.0));
            }
            best
        }
    }

    /// The pieces of a decoded path.
    fn pieces(path: &[PathCmd]) -> Vec<Piece> {
        let mut out = Vec::new();
        let mut pen = Pt::ORIGIN;
        for cmd in path {
            match *cmd {
                PathCmd::MoveTo(p) => pen = p,
                PathCmd::LineTo(p) => {
                    out.push(Piece::Line(pen, p));
                    pen = p;
                }
                PathCmd::QuadTo(c, p) => {
                    out.push(Piece::Quad(pen, c, p));
                    pen = p;
                }
            }
        }
        out
    }

    /// The largest distance from a point of either curve to the other one
    /// (both sampled 32 times per piece).
    fn deviation(a: &[Piece], b: &[Piece]) -> f64 {
        let one_way = |from: &[Piece], to: &[Piece]| {
            from.iter()
                .flat_map(|piece| (0..=32).map(move |i| piece.at(f64::from(i) / 32.0)))
                .map(|p| to.iter().map(|q| q.distance(p)).fold(f64::MAX, f64::min))
                .fold(0.0, f64::max)
        };
        one_way(a, b).max(one_way(b, a))
    }

    /// The cubics of a well-formed `cubics` string, as pieces.
    fn cubic_pieces(s: &str) -> Vec<Piece> {
        let mut lexer = Lexer { s, pos: 0 };
        let mut pen = Pt::ORIGIN;
        let mut out = Vec::new();
        loop {
            lexer.skip_separators();
            let Some(&c) = s.as_bytes().get(lexer.pos) else {
                break;
            };
            lexer.pos += 1;
            if c == b'!' {
                pen = lexer.point().expect("point");
            } else {
                for [c1, c2, to] in read_group(&mut lexer).expect("group").cubics {
                    out.push(Piece::Cubic([pen, c1, c2, to]));
                    pen = to;
                }
            }
        }
        out
    }

    #[test]
    fn a_quarter_circle_uses_animates_quadratics() {
        // A 1000-twip quarter circle (kappa 0.5523) and its two-piece
        // approximation (controls at tan 22.5° = 0.414).
        let s = "!1000 0(;1000,552 552,1000 0,1000q1000 0Q1000 414q707 707Q414 1000q0 1000);";
        let read = parse_cubics(s).unwrap();
        assert_eq!(
            read.path,
            vec![
                mv(1000.0, 0.0),
                qd(1000.0, 414.0, 707.0, 707.0),
                qd(414.0, 1000.0, 0.0, 1000.0),
            ]
        );
        assert_eq!(read.approximated, 0);
        // Two quadratics are about 3 twips off this quarter circle: that is
        // Animate's choice to make (its own stay within 6.2 twips).
        let dev = deviation(&cubic_pieces(s), &pieces(&read.path));
        assert!(dev < 4.0, "{dev}");
    }

    #[test]
    fn unmarked_points_after_a_point_on_the_curve_are_lines() {
        // How a straight cubic is written.
        assert_eq!(
            parse_cubics("!0 100(;0,100 -150,400 -150,400q0 100 -150 400);")
                .unwrap()
                .path,
            vec![mv(0.0, 100.0), ln(-150.0, 400.0)]
        );
        // A nearly straight cubic as two lines.
        assert_eq!(
            parse_cubics(
                "!1000 1000(;1030,1030 1060,1070 1080,1100q1000 1000 1040 1045 1080 1100);"
            )
            .unwrap()
            .path,
            vec![mv(1000.0, 1000.0), ln(1040.0, 1045.0), ln(1080.0, 1100.0)]
        );
        // A line, then a curve.
        assert_eq!(
            parse_cubics("!2000 3000(;2080,2870 2100,2790 2100,2620q2000 3000 2050 2910Q2100 2800q2100 2620);")
                .unwrap()
                .path,
            vec![
                mv(2000.0, 3000.0),
                ln(2050.0, 2910.0),
                qd(2100.0, 2800.0, 2100.0, 2620.0)
            ]
        );
    }

    #[test]
    fn the_points_around_a_group_are_ignored() {
        assert_eq!(
            parse_cubics(
                "!-100 200(-100,200;-95,225 -85,250 -70,270q-100 200Q-92 238q-70 270)-70,270;"
            )
            .unwrap()
            .path,
            vec![mv(-100.0, 200.0), qd(-92.0, 238.0, -70.0, 270.0)]
        );
        // Spaces, a missing final ';' and the point after ')' alone.
        assert_eq!(
            parse_cubics(" ! 0 0 ( ; 0,0 100,0 100,0 q 0 0 100 0 ) 100 , 0 ")
                .unwrap()
                .path,
            vec![mv(0.0, 0.0), ln(100.0, 0.0)]
        );
    }

    #[test]
    fn several_groups_and_several_cubics_in_a_group() {
        let read = parse_cubics(
            "!0 0(;0,50 50,100 100,100q0 0Q0 100q100 100);(;150,100 200,50 200,0q100 100Q200 100q200 0);\
             !500 500(;500,600 600,600 600,500 600,400 700,400 700,500q500 500Q550 600q600 500Q650 400q700 500);",
        )
        .unwrap();
        assert_eq!(
            read.path,
            vec![
                mv(0.0, 0.0),
                qd(0.0, 100.0, 100.0, 100.0),
                qd(200.0, 100.0, 200.0, 0.0),
                mv(500.0, 500.0),
                qd(550.0, 600.0, 600.0, 500.0),
                qd(650.0, 400.0, 700.0, 500.0),
            ]
        );
        assert_eq!(read.approximated, 0);
        // A group before any moveto starts at the origin.
        assert_eq!(
            parse_cubics("(;0,0 10,0 10,0q0 0 10 0);").unwrap().path,
            vec![mv(0.0, 0.0), ln(10.0, 0.0)]
        );
    }

    #[test]
    fn hex_and_fractional_coordinates() {
        let read =
            parse_cubics("!#3E8.80 0(;#3E8.80,#228 #228,#3E8 0,#3E8q#3E8 0Q#3E8.80 #19E.40q#2C3 #2C3Q414.25 1000q0 1000);")
                .unwrap();
        assert_eq!(
            read.path,
            vec![
                mv(1000.5, 0.0),
                qd(1000.5, 414.25, 707.0, 707.0),
                qd(414.25, 1000.0, 0.0, 1000.0),
            ]
        );
        assert_eq!(
            read.approximated, 0,
            "a first point 0.5 twip off is the pen"
        );
    }

    #[test]
    fn endpoints_within_a_twip_are_snapped() {
        // The list ends at (1, 1000) for a cubic ending at (0, 1000.5).
        let read = parse_cubics(
            "!1000 0(;1000,552 552,1000 0,1000.5q1000 0Q1000 414q707 707Q414 1000q1 1000);",
        )
        .unwrap();
        assert_eq!(read.approximated, 0);
        assert_eq!(read.path.last(), Some(&qd(414.0, 1000.0, 0.0, 1000.5)));
        // A one-point list for a group that ends 0.5 twip away: a line keeps
        // the path joined.
        let read = parse_cubics("!0 0(;5,5 -5,5 0.5,0q0 0);").unwrap();
        assert_eq!(read.path, vec![mv(0.0, 0.0), ln(0.5, 0.0)]);
    }

    #[test]
    fn a_missing_list_is_approximated_within_the_tolerance() {
        for s in [
            "!1000 0(;1000,552 552,1000 0,1000);",
            "!0 0(;0,20000 30000,-20000 30000,0);",
            "!0 0(;400,300 -100,300 300,0);", // a loop
            "!100 4000(;160,4000 30,4060 340,4030);",
            "!0 0(;1,1 2,2 3,3);",
        ] {
            let read = parse_cubics(s).unwrap();
            assert_eq!((read.approximated, read.coarse), (1, 0), "{s}");
            let Some(&PathCmd::MoveTo(start)) = read.path.first() else {
                panic!("{s}: no moveto");
            };
            let Some(&(PathCmd::QuadTo(_, end) | PathCmd::LineTo(end))) = read.path.last() else {
                panic!("{s}: nothing drawn");
            };
            let cubic = cubic_pieces(s);
            let Piece::Cubic(p) = cubic[0] else {
                unreachable!()
            };
            assert_eq!((start, end), (p[0], p[3]), "{s}: exact end points");
            let dev = deviation(&cubic, &pieces(&read.path));
            assert!(dev <= TOLERANCE, "{s}: {dev} twips");
        }
        // Straight cubics become lines.
        assert_eq!(
            parse_cubics("!0 0(;0,0 100,0 100,0);").unwrap().path,
            vec![mv(0.0, 0.0), ln(100.0, 0.0)]
        );
        assert_eq!(
            parse_cubics("!0 0(;30,0.2 60,-0.3 100,0);").unwrap().path,
            vec![mv(0.0, 0.0), ln(100.0, 0.0)]
        );
    }

    #[test]
    fn inconsistent_lists_are_approximated_instead() {
        let cubic = "!1000 0(;1000,552 552,1000 0,1000";
        for list in [
            "q900 0Q1000 414q707 707Q414 1000q0 1000", // does not start at the pen
            "q1000 0Q1000 414q707 707Q414 1000q0 990", // does not end at the end point
            "q1000 0Q1000 414Q707 707Q414 1000q0 1000", // two control points in a row
            "q1000 0Q1000 414q707 707Q414 1000",       // a dangling control point
            "q1000 0Q1000 414 707 707q0 1000",         // an unmarked point after Q
            "q1000 0P1000 414q707 707Q414 1000q0 1000", // an unknown marker
            "Q1000 0Q1000 414q0 1000",                 // starts on a control point
        ] {
            let s = format!("{cubic}{list});");
            let read = parse_cubics(&s).unwrap();
            assert_eq!(read.approximated, 1, "{s}");
            let dev = deviation(&cubic_pieces(&s), &pieces(&read.path));
            assert!(dev <= TOLERANCE, "{s}: {dev} twips");
        }
        // Only the inconsistent group is approximated.
        let read = parse_cubics(
            "!0 0(;0,0 10,0 10,0q0 0 10 0);(;10,0 20,0 20,0q5 5 20 0);(;20,0 30,0 30,0q20 0 30 0);",
        )
        .unwrap();
        assert_eq!(read.approximated, 1);
        assert_eq!(
            read.path,
            vec![mv(0.0, 0.0), ln(10.0, 0.0), ln(20.0, 0.0), ln(30.0, 0.0)]
        );
    }

    #[test]
    fn malformed_strings_are_errors_that_keep_what_was_read() {
        assert_eq!(parse_cubics("").unwrap(), CubicPath::default());
        assert_eq!(parse_cubics("  ").unwrap(), CubicPath::default());
        let good = "!0 0(;0,0 10,0 10,0q0 0 10 0);";
        for (bad, offset, needle) in [
            ("(;1,1 2,2);", 9, "expected a number"),
            ("(;1,1 2,2 3,3", 13, "expected ')'"),
            ("(1,1 2,2 3,3);", 5, "expected ';'"),
            ("(;);", 2, "expected a cubic"),
            ("(;1,1 2,2 3,3q1);", 15, "expected a number"),
            ("(;1,1 2,2 3,3x1 1);", 13, "unexpected 'x'"),
            ("(;1,1 2,2 3,3q4 5|6 7);", 17, "unexpected '|'"),
            // A list must start with a marker: these numbers start a cubic.
            ("(;1,1 2,2 3,3 4 5);", 17, "expected a number"),
            ("(;1,1 2,2 3,nan);", 12, "expected a number"),
            ("(;1,1 2,2 3,1e999);", 12, "not a valid number"),
            ("(;1,1 2,2 3,#12345.123);", 12, "not a valid number"),
            ("!1", 2, "expected a number"),
            ("(;1,1 2,2 3,3q4 5ب);", 17, "unexpected 'ب'"),
        ] {
            let s = format!("{good}{bad}");
            let err = parse_cubics(&s).unwrap_err();
            assert_eq!(err.offset, good.len() + offset, "{s}: {}", err.message);
            assert!(err.message.contains(needle), "{s}: {}", err.message);
            assert_eq!(
                err.partial.path,
                vec![mv(0.0, 0.0), ln(10.0, 0.0)],
                "{s}: the groups before the error are kept"
            );
        }
        let err = parse_cubics("!0 0 ?").unwrap_err();
        assert_eq!((err.offset, err.partial.path.len()), (5, 1));
    }

    #[test]
    fn hostile_input_is_bounded() {
        // Coordinates near the f64 limit overflow while approximating: the
        // cubic ends with a line, and everything stays finite.
        let read = parse_cubics("!0 0(;1e308,1e308 -1e308,1e308 1e308,-1e308);").unwrap();
        assert_eq!(read.path.last(), Some(&ln(1e308, -1e308)));
        assert_eq!(
            (read.approximated, read.coarse),
            (1, 1),
            "not within the tolerance"
        );
        for cmd in &read.path {
            let (PathCmd::MoveTo(p) | PathCmd::LineTo(p) | PathCmd::QuadTo(_, p)) = *cmd;
            assert!(p.x.is_finite() && p.y.is_finite());
        }
        // Large but finite: capped at MAX_PIECES pieces.
        let read = parse_cubics("!0 0(;0,1e12 1e12,-1e12 1e12,0);").unwrap();
        assert_eq!(read.path.len(), 1 + MAX_PIECES as usize);
        assert_eq!(read.coarse, 1);
        // Large coordinates that 64 pieces still fit, next to that one.
        let read =
            parse_cubics("!0 0(;0,1e5 1e5,-1e5 1e5,0);(;0,1e12 1e12,-1e12 1e12,0);").unwrap();
        assert_eq!((read.approximated, read.coarse), (2, 1));
        // Many curved cubics: the piece budget keeps the output linear.
        let one = "0,1e9 1e9,-1e9 1e9,0 -1e9,1e9 0,-1e9 0,0 ";
        let s = format!("!0 0(;{});", one.repeat(5000));
        let read = parse_cubics(&s).unwrap();
        assert_eq!((read.approximated, read.coarse), (1, 1));
        assert!(read.path.len() <= 1 + PIECE_BUDGET as usize + 10_000);
        // About 20 pieces per cubic: 3,000 fit the budget, 4,000 do not.
        let one = "0,1e4 1e4,-1e4 1e4,0 ";
        let read = parse_cubics(&format!("!0 0(;{});", one.repeat(3000))).unwrap();
        assert_eq!((read.approximated, read.coarse), (1, 0));
        let read = parse_cubics(&format!("!0 0(;{});", one.repeat(4000))).unwrap();
        assert_eq!((read.approximated, read.coarse), (1, 1));
        // A long approximation list is read as is.
        let list: String = (1..=20_000).map(|i| format!(" {i} 0")).collect();
        let s = format!("!0 0(;0,0 20000,0 20000,0q0 0{list});");
        assert_eq!(parse_cubics(&s).unwrap().path.len(), 20_001);
    }

    /// Every `cubics` attribute in the `.fla` archives directly inside the
    /// folder named by `JAZARI_SAMPLES` (skipped when it is unset): none may
    /// be a syntax error, Animate's approximation must stay close to the
    /// cubic (which checks how its markers are read), and our own
    /// approximation within the tolerance.
    #[test]
    fn samples_cubics_decode() {
        let Some(root) = std::env::var_os("JAZARI_SAMPLES") else {
            return;
        };
        let mut archives: Vec<_> = std::fs::read_dir(root)
            .map(|entries| entries.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        archives.retain(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("fla")));
        archives.sort();
        for (n, archive) in archives.iter().enumerate() {
            let Ok(mut store) = crate::reader::store::Store::zip(archive) else {
                continue; // not a ZIP (a binary FLA): nothing to decode
            };
            let mut attrs = Vec::new();
            for path in store.paths().to_vec() {
                if !path.to_ascii_lowercase().ends_with(".xml") {
                    continue;
                }
                let Ok(bytes) = store.read(&path) else {
                    continue;
                };
                let Ok(root) = crate::reader::xml::parse(&bytes) else {
                    continue;
                };
                let mut stack = vec![&root];
                while let Some(node) = stack.pop() {
                    if let Some(c) = node.attr("cubics") {
                        attrs.push(c.to_owned());
                    }
                    stack.extend(node.children.iter());
                }
            }
            attrs.sort();
            attrs.dedup();
            let (mut count, mut ours, mut animate_devs, mut our_max) = (0, 0, Vec::new(), 0.0f64);
            for s in &attrs {
                let read = parse_cubics(s).unwrap_or_else(|e| panic!("archive {n}: {}", e.message));
                let cubic = cubic_pieces(s);
                count += cubic.len();
                ours += read.approximated;
                animate_devs.push(deviation(&cubic, &pieces(&read.path)));
                let fallback = decode(s, false).expect("same syntax");
                our_max = our_max.max(deviation(&cubic, &pieces(&fallback.path)));
            }
            animate_devs.sort_by(f64::total_cmp);
            let max = animate_devs.last().copied().unwrap_or(0.0);
            let median = animate_devs
                .get(animate_devs.len() / 2)
                .copied()
                .unwrap_or(0.0);
            println!(
                "archive {n}: {} distinct cubics attributes, {count} cubics, {ours} groups \
                 approximated by us; Animate's quadratics within {max:.2} twips of the cubics \
                 (median {median:.2}); ours within {our_max:.3}",
                attrs.len()
            );
            assert!(
                max <= 20.0,
                "archive {n}: Animate's quadratics {max} twips off"
            );
            assert!(
                our_max <= TOLERANCE,
                "archive {n}: ours {our_max} twips off"
            );
        }
    }
}
