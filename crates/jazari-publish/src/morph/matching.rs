//! Our own start/end correspondence, for a shape tween whose keyframe holds
//! no usable `<MorphShape>`.
//!
//! Flash's own matching is not reproduced (it splits edges at points these
//! rules do not find), so the in-between shapes differ from what Flash 8
//! would publish; the caller says so in a diagnostic. The rules are ours:
//!
//! 1. **Contours.** Each fill of each shape is stitched into closed loops,
//!    the fill on their right, larger loops first; each stroke into chains.
//! 2. **Pairs.** Contours pair in order, strokes first (as Flash lists
//!    them), then fills. When one keyframe has more contours of a kind, the
//!    extra ones pair with the other keyframe's last one (Flash also reuses
//!    a contour); a kind missing at one end shrinks to, or grows from, the
//!    centre of its contour.
//! 3. **Start points.** Closed contours are turned the same way, and the
//!    end contour starts at its vertex nearest, relative to its bounding
//!    box, to the start contour's first vertex. An open end chain is
//!    reversed when that brings its ends closer to the start chain's.
//! 4. **Shape hints** (the first [`MAX_HINTS`]). The first hint whose
//!    points lie on a pair of contours (within [`HINT_TOLERANCE`]) sets
//!    where both start; further hints on that pair, in the same order along
//!    both, become points that correspond.
//! 5. **Equal edge counts.** Both contours are cut at the union of their
//!    vertices' relative arc lengths (mapped through the hints), so every
//!    vertex keeps its corner and a line may pair with a curve, as in Flash.

use std::collections::{BTreeMap, HashMap};

use jazari_xfl::model::{MorphCurve, MorphHint, MorphSegment, Pt, Shape};

use super::styles::{selectors, signed_area};
use super::{MAX_EDGES, Quad, edge_quads, quad_at};

/// How far (twips) a hint point may lie from a contour and still be on it.
const HINT_TOLERANCE: f64 = 20.0;

/// Most shape hints used: Flash names them `a` to `z`. The others are
/// ignored, which also bounds the work a hostile hint list can cause (each
/// hint is searched for on every pair of contours).
const MAX_HINTS: usize = 26;

/// Relative arc lengths closer than this are the same point.
const SAME: f64 = 1e-9;

/// A contour: quads joined end to start.
#[derive(Debug, Clone, PartialEq)]
struct Contour {
    closed: bool,
    quads: Vec<Quad>,
}

/// Computes the contours of a morph from its keyframe shapes (start `a`,
/// end `b`), honouring `hints`. Fill contours are marked with fill index 0,
/// stroke contours with −1. `Err` when the result would be too large.
pub(super) fn correspond(
    a: &[Shape],
    b: &[Shape],
    hints: &[MorphHint],
) -> Result<Vec<MorphSegment>, String> {
    let hints = &hints[..hints.len().min(MAX_HINTS)];
    let (strokes_a, fills_a) = contours(a);
    let (strokes_b, fills_b) = contours(b);
    let mut out = Vec::new();
    let mut edges = 0usize;
    for (list_a, list_b, fill) in [(&strokes_a, &strokes_b, false), (&fills_a, &fills_b, true)] {
        for i in 0..list_a.len().max(list_b.len()) {
            let x = list_a.get(i).or(list_a.last());
            let y = list_b.get(i).or(list_b.last());
            // Counted before anything is copied: a pair has at most the
            // edges of both contours (a collapsed one has its partner's).
            let size = |c: Option<&Contour>| c.map_or(0, |c| c.quads.len());
            let (sx, sy) = (size(x), size(y));
            let bound = if sx == 0 || sy == 0 {
                2 * sx.max(sy)
            } else {
                sx + sy
            };
            edges = edges.saturating_add(bound);
            if edges > MAX_EDGES {
                return Err(format!(
                    "the keyframes need more than {MAX_EDGES} edges for a computed shape tween"
                ));
            }
            let (ca, cb) = match (x, y) {
                (Some(x), Some(y)) => (x.clone(), y.clone()),
                (Some(x), None) => (x.clone(), collapsed(x)),
                (None, Some(y)) => (collapsed(y), y.clone()),
                (None, None) => continue,
            };
            out.push(match_pair(ca, cb, hints, fill));
        }
    }
    Ok(out)
}

/// The stroke chains and fill loops of some shapes (see the module docs).
fn contours(shapes: &[Shape]) -> (Vec<Contour>, Vec<Contour>) {
    let mut strokes = Vec::new();
    let mut fills = Vec::new();
    for s in shapes {
        // Quads by style, in style order; a fill's edges run with the fill
        // on their right.
        let mut by_stroke: BTreeMap<u32, Vec<Quad>> = BTreeMap::new();
        let mut by_fill: BTreeMap<u32, Vec<Quad>> = BTreeMap::new();
        for e in &s.edges {
            let Some((f0, f1, st)) = selectors(e, s) else {
                continue;
            };
            let quads = edge_quads(e);
            if st != 0 {
                by_stroke.entry(st).or_default().extend(&quads);
            }
            if f1 != 0 {
                by_fill.entry(f1).or_default().extend(&quads);
            }
            if f0 != 0 {
                by_fill
                    .entry(f0)
                    .or_default()
                    .extend(quads.iter().rev().map(reversed));
            }
        }
        for quads in by_stroke.into_values() {
            strokes.extend(stitch(quads));
        }
        for quads in by_fill.into_values() {
            let mut loops = stitch(quads);
            loops.sort_by(|x, y| {
                signed_area(&y.quads)
                    .abs()
                    .total_cmp(&signed_area(&x.quads).abs())
            });
            fills.extend(loops);
        }
    }
    (strokes, fills)
}

fn reversed(q: &Quad) -> Quad {
    [q[2], q[1], q[0]]
}

/// Joins quads end to start into chains (closed when they come back),
/// keeping their order where they already follow each other.
fn stitch(quads: Vec<Quad>) -> Vec<Contour> {
    // Ends meet when they agree to half a twip.
    let key = |p: Pt| ((p.x * 2.0).round() as i64, (p.y * 2.0).round() as i64);
    let mut by_start: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, q) in quads.iter().enumerate() {
        by_start.entry(key(q[0])).or_default().push(i);
    }
    let mut used = vec![false; quads.len()];
    let mut out = Vec::new();
    for first in 0..quads.len() {
        if used[first] {
            continue;
        }
        let start = key(quads[first][0]);
        let mut chain = Vec::new();
        let mut cur = first;
        let mut closed = false;
        loop {
            used[cur] = true;
            chain.push(quads[cur]);
            let end = key(quads[cur][2]);
            if end == start {
                closed = true;
                break;
            }
            // The next quad in order when it follows, else any that does.
            let next = Some(cur + 1)
                .filter(|&n| n < quads.len() && !used[n] && key(quads[n][0]) == end)
                .or_else(|| {
                    by_start
                        .get(&end)
                        .and_then(|c| c.iter().copied().find(|&n| !used[n]))
                });
            match next {
                Some(n) => cur = n,
                None => break,
            }
        }
        out.push(Contour {
            closed,
            quads: chain,
        });
    }
    out
}

/// A contour with every point at the centre of `c`'s bounding box.
fn collapsed(c: &Contour) -> Contour {
    let (lo, hi) = bounds(&c.quads);
    let m = Pt::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
    Contour {
        closed: c.closed,
        quads: vec![[m, m, m]; c.quads.len()],
    }
}

/// The box around the points of some quads.
fn bounds(quads: &[Quad]) -> (Pt, Pt) {
    let mut lo = Pt::new(f64::INFINITY, f64::INFINITY);
    let mut hi = Pt::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in quads.iter().flatten() {
        lo = Pt::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = Pt::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    (lo, hi)
}

/// `p` relative to the box `(lo, hi)` of a contour (0..1 on each axis).
fn relative((lo, hi): (Pt, Pt), p: Pt) -> Pt {
    let size = |a: f64, b: f64| (b - a).max(1.0);
    Pt::new(
        (p.x - lo.x) / size(lo.x, hi.x),
        (p.y - lo.y) / size(lo.y, hi.y),
    )
}

fn dist(a: Pt, b: Pt) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// Matches one pair of contours (see the module docs).
fn match_pair(a: Contour, b: Contour, hints: &[MorphHint], fill: bool) -> MorphSegment {
    let mut a = a;
    let mut b = b;
    if a.closed && b.closed && signed_area(&a.quads) * signed_area(&b.quads) < 0.0 {
        b = reverse(&b);
    }
    let on_pair: Vec<&MorphHint> = hints
        .iter()
        .filter(|h| {
            nearest(&a.quads, h.start).2 <= HINT_TOLERANCE
                && nearest(&b.quads, h.end).2 <= HINT_TOLERANCE
        })
        .collect();
    if let Some(first) = on_pair.first().filter(|_| a.closed && b.closed) {
        a = rotate_to(&a, first.start);
        b = rotate_to(&b, first.end);
    } else if a.closed && b.closed {
        // Each box once: a contour may have tens of thousands of vertices.
        let (box_a, box_b) = (bounds(&a.quads), bounds(&b.quads));
        let target = a
            .quads
            .first()
            .map_or(Pt::ORIGIN, |q| relative(box_a, q[0]));
        let k = (0..b.quads.len())
            .map(|i| (i, dist(relative(box_b, b.quads[i][0]), target)))
            .min_by(|x, y| x.1.total_cmp(&y.1))
            .map_or(0, |(i, _)| i);
        b.quads.rotate_left(k);
    } else if let (Some(fa), Some(la), Some(fb), Some(lb)) = (
        a.quads.first(),
        a.quads.last(),
        b.quads.first(),
        b.quads.last(),
    ) {
        let (box_a, box_b) = (bounds(&a.quads), bounds(&b.quads));
        let (a0, a1) = (relative(box_a, fa[0]), relative(box_a, la[2]));
        let (b0, b1) = (relative(box_b, fb[0]), relative(box_b, lb[2]));
        if dist(a0, b1) + dist(a1, b0) < dist(a0, b0) + dist(a1, b1) {
            b = reverse(&b);
        }
    }

    // Hint points after the first, kept while they advance along both.
    let (fa, fb) = (fractions(&a.quads), fractions(&b.quads));
    let mut knots = vec![(0.0, 0.0)];
    for h in on_pair.iter().skip(1) {
        let ua = fraction_at(&a.quads, &fa, h.start);
        let ub = fraction_at(&b.quads, &fb, h.end);
        if let Some(&(pa, pb)) = knots.last()
            && ua > pa + SAME
            && ub > pb + SAME
            && ua < 1.0 - SAME
            && ub < 1.0 - SAME
        {
            knots.push((ua, ub));
        }
    }
    knots.push((1.0, 1.0));

    let mut cuts: Vec<f64> = fa.clone();
    cuts.extend(fb.iter().map(|&u| map(&knots, u, true)));
    cuts.extend(knots.iter().map(|k| k.0));
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|x, y| (*x - *y).abs() < SAME);
    let qa: Vec<Quad> = cuts
        .windows(2)
        .map(|w| sub_quad(&a.quads, &fa, w[0], w[1]))
        .collect();
    let qb: Vec<Quad> = cuts
        .windows(2)
        .map(|w| {
            let (u0, u1) = (map(&knots, w[0], false), map(&knots, w[1], false));
            sub_quad(&b.quads, &fb, u0, u1)
        })
        .collect();
    MorphSegment {
        start_a: qa.first().map_or(Pt::ORIGIN, |q| q[0]),
        start_b: qb.first().map_or(Pt::ORIGIN, |q| q[0]),
        fill_index: if fill { [0, 0] } else { [-1, -1] },
        stroke_index: [0, 0],
        curves: qa
            .iter()
            .zip(&qb)
            .map(|(x, y)| MorphCurve {
                control_a: x[1],
                anchor_a: x[2],
                control_b: y[1],
                anchor_b: y[2],
                is_line: false,
            })
            .collect(),
    }
}

/// The contour run backwards.
fn reverse(c: &Contour) -> Contour {
    Contour {
        closed: c.closed,
        quads: c.quads.iter().rev().map(reversed).collect(),
    }
}

/// Maps a relative arc length between the two contours through the hint
/// knots (start to end when `to_a` is false, end to start otherwise).
fn map(knots: &[(f64, f64)], u: f64, to_a: bool) -> f64 {
    let pick = |k: &(f64, f64)| if to_a { (k.1, k.0) } else { (k.0, k.1) };
    for w in knots.windows(2) {
        let ((x0, y0), (x1, y1)) = (pick(&w[0]), pick(&w[1]));
        if u <= x1 {
            let t = if x1 > x0 { (u - x0) / (x1 - x0) } else { 0.0 };
            return y0 + t.clamp(0.0, 1.0) * (y1 - y0);
        }
    }
    u.clamp(0.0, 1.0)
}

/// Samples per quad when measuring lengths and finding nearest points.
const STEPS: usize = 16;

/// The length of a quad, measured on [`STEPS`] chords, and the length at
/// each step.
fn lengths(q: &Quad) -> [f64; STEPS + 1] {
    let mut out = [0.0; STEPS + 1];
    let mut prev = q[0];
    for (k, slot) in out.iter_mut().enumerate().skip(1) {
        let p = quad_at(q, k as f64 / STEPS as f64);
        *slot = dist(prev, p);
        prev = p;
    }
    for k in 1..=STEPS {
        out[k] += out[k - 1];
    }
    out
}

/// The relative arc length at each vertex: `n + 1` values from 0 to 1 (by
/// index when the contour has no length).
fn fractions(quads: &[Quad]) -> Vec<f64> {
    let lens: Vec<f64> = quads.iter().map(|q| lengths(q)[STEPS]).collect();
    let total: f64 = lens.iter().sum();
    let n = quads.len().max(1) as f64;
    let mut out = Vec::with_capacity(quads.len() + 1);
    let mut acc = 0.0;
    out.push(0.0);
    for (i, l) in lens.iter().enumerate() {
        acc += l;
        out.push(if total > 0.0 && total.is_finite() {
            acc / total
        } else {
            (i + 1) as f64 / n
        });
    }
    if let Some(last) = out.last_mut() {
        *last = 1.0;
    }
    out
}

/// The part of a contour between relative arc lengths `u0` and `u1`, taken
/// from the quad holding their middle (so a vertex is never cut off).
fn sub_quad(quads: &[Quad], fr: &[f64], u0: f64, u1: f64) -> Quad {
    let Some(last) = quads.len().checked_sub(1) else {
        return [Pt::ORIGIN; 3];
    };
    let m = (u0 + u1) / 2.0;
    let i = fr.partition_point(|&f| f <= m).saturating_sub(1).min(last);
    let q = &quads[i];
    let (s, e) = (fr[i], fr.get(i + 1).copied().unwrap_or(1.0));
    let local = |u: f64| {
        if e > s {
            ((u - s) / (e - s)).clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    sub_piece(q, param_at(q, local(u0)), param_at(q, local(u1)))
}

/// The curve parameter at relative arc length `f` (0..1) of a quad.
fn param_at(q: &Quad, f: f64) -> f64 {
    let lens = lengths(q);
    let total = lens[STEPS];
    if total.is_nan() || total <= 0.0 || f <= 0.0 {
        return f.clamp(0.0, 1.0);
    }
    let target = f * total;
    for k in 1..=STEPS {
        if lens[k] >= target {
            let span = lens[k] - lens[k - 1];
            let t = if span > 0.0 {
                (target - lens[k - 1]) / span
            } else {
                0.0
            };
            return ((k - 1) as f64 + t) / STEPS as f64;
        }
    }
    1.0
}

/// The point of a contour nearest to `p`: quad index, curve parameter and
/// distance (sampled).
fn nearest(quads: &[Quad], p: Pt) -> (usize, f64, f64) {
    let mut best = (0, 0.0, f64::INFINITY);
    for (i, q) in quads.iter().enumerate() {
        for k in 0..=STEPS {
            let t = k as f64 / STEPS as f64;
            let d = dist(quad_at(q, t), p);
            if d < best.2 {
                best = (i, t, d);
            }
        }
    }
    best
}

/// The relative arc length of the point of a contour nearest to `p`.
fn fraction_at(quads: &[Quad], fr: &[f64], p: Pt) -> f64 {
    let (i, t, _) = nearest(quads, p);
    let (Some(q), Some(&s), Some(&e)) = (quads.get(i), fr.get(i), fr.get(i + 1)) else {
        return 0.0;
    };
    let lens = lengths(q);
    let k = (t * STEPS as f64).round() as usize;
    let part = if lens[STEPS] > 0.0 {
        lens[k.min(STEPS)] / lens[STEPS]
    } else {
        t
    };
    s + part * (e - s)
}

/// A closed contour started at its point nearest to `p` (the quad there is
/// split in two).
fn rotate_to(c: &Contour, p: Pt) -> Contour {
    let (i, t, _) = nearest(&c.quads, p);
    let mut quads = c.quads.clone();
    if t <= 1e-6 {
        quads.rotate_left(i);
    } else if t >= 1.0 - 1e-6 {
        let n = quads.len().max(1);
        quads.rotate_left((i + 1) % n);
    } else {
        let q = quads[i];
        let (first, second) = (sub_piece(&q, 0.0, t), sub_piece(&q, t, 1.0));
        let mut out = vec![second];
        out.extend_from_slice(&quads[i + 1..]);
        out.extend_from_slice(&quads[..i]);
        out.push(first);
        quads = out;
    }
    Contour {
        closed: c.closed,
        quads,
    }
}

/// The part of a quad between parameters `t0` and `t1`; its control point
/// is the blossom of (`t0`, `t1`).
fn sub_piece(q: &Quad, t0: f64, t1: f64) -> Quad {
    let w0 = (1.0 - t0) * (1.0 - t1);
    let w1 = (1.0 - t0) * t1 + t0 * (1.0 - t1);
    let w2 = t0 * t1;
    let c = Pt::new(
        w0 * q[0].x + w1 * q[1].x + w2 * q[2].x,
        w0 * q[0].y + w1 * q[1].y + w2 * q[2].y,
    );
    [quad_at(q, t0), c, quad_at(q, t1)]
}
