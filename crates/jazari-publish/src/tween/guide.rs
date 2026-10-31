//! Motion guides: where a guided classic tween puts its transformation
//! point, as Flash 8 bakes it.
//!
//! The rules come from the `guides` fixture and the `guide-probes`
//! (`tests/fixtures/MANIFEST.md`, "How Flash 8 publishes motion guides");
//! `tools/oracle/guide-check.py` is the same model in Python, checked
//! against Flash 8's SWFs and against Animate's SWF of a private lesson.
//!
//! 1. **The path** is [`GuidePath`]: the stroked segments of the guide's
//!    keyframe at the tween's first frame, each shape's matrix applied, in
//!    twips.
//! 2. **The walk.** End points within half a twip are one vertex. The walk
//!    starts at the odd-degree vertex nearest the start keyframe's
//!    transformation point and, at each vertex, takes the unused segment
//!    that turns least from the way it arrived (a tie: the first in
//!    document order), so it goes straight through self-crossings; it stops
//!    where no unused segment leaves. Branches it does not reach are not
//!    part of the path. A path without odd vertices (a closed square or
//!    circle) is one loop, walked from the start of the segment nearest the
//!    start keyframe.
//! 3. **Whether the guide is used.** Both keyframes' transformation points
//!    must be closer than 80 twips to some segment (75 is used, 80 is not),
//!    and the segment nearest each must be on the walk. Otherwise Flash
//!    publishes a plain straight tween, and so do we
//!    ([`GuidePlan::plan_on`] gives `None`).
//! 4. **The position.** `s0` and `s1` are the arc lengths along the walk of
//!    the points nearest the keyframes (on a loop, the shorter way round);
//!    in-between frame k sits at `s0 + (s1 − s0)·q`, q being the tween's
//!    eased 16.16 progress. Curves are flattened into short chords and
//!    measured by arc length, which is not what Flash 8 does on curves
//!    (its speed along a curve is still unknown: up to ~1.5 % of the
//!    curve's length off); on lines this is exact.
//! 5. **Orient to path** uses the travel direction τ (a line's direction,
//!    a quadratic's derivative; exactly at a vertex the segment it leaves
//!    by), with τ0 leaving `s0` and τ1 arriving at `s1` (see
//!    [`super::matrix`]).
//!
//! The work is bounded: a guide has at most
//! [`MAX_GUIDE_SEGMENTS`](jazari_xfl::model::MAX_GUIDE_SEGMENTS) segments,
//! curves are flattened within a fixed budget of chords, and the tweens of
//! one guide keyframe share its walks ([`GuideWalks`]). A distance that is
//! not a number (absurd coordinates) never counts as near the path.

use std::collections::HashMap;
use std::rc::Rc;

use jazari_xfl::model::{GuidePath, GuideSegment, Pt};

/// A keyframe this close to the path (twips) or closer is not on it.
const ATTACH: f64 = 80.0;

/// Most chords all the curves of one guide are flattened into.
const CHORD_BUDGET: usize = 1 << 17;

/// Chords per curve when the budget allows (and the fewest otherwise).
const MAX_STEPS: usize = 256;
const MIN_STEPS: usize = 8;

/// Turns closer than this (radians) are a tie.
const TIE: f64 = 1e-9;

/// A guide keyframe's path, prepared once for all the tweens that follow
/// it: its segments, the chords per curve, its odd vertices and the walks
/// made on it so far, by start vertex. The tweens of one guide share its
/// walks: a walk can be quadratic (thousands of segments meeting at one
/// vertex) and its flattened chords take megabytes at the chord budget, so
/// they must not be paid once per tween (a few hundred tweens on one
/// hostile guide took gigabytes when they were).
#[derive(Debug)]
pub(crate) struct GuideWalks {
    path: GuidePath,
    steps: usize,
    odd: Vec<Pt>,
    /// By start vertex; `None`: the walk from there has no usable length.
    walks: HashMap<Key, Option<Rc<Walk>>>,
}

/// One walk on a guide.
#[derive(Debug, PartialEq)]
struct Walk {
    /// The walk, flattened.
    flat: Flat,
    /// Per segment of the path: whether the walk uses it.
    used: Vec<bool>,
}

impl GuideWalks {
    /// Prepares `path` for planning tweens on it.
    pub fn new(path: GuidePath) -> Self {
        let steps = steps_for(&path.segments);
        let odd = odd_vertices(&path.segments);
        GuideWalks {
            path,
            steps,
            odd,
            walks: HashMap::new(),
        }
    }

    /// The walk from vertex `start` (computed once).
    fn walk_from(&mut self, start: Pt) -> Option<Rc<Walk>> {
        let (segs, steps) = (&self.path.segments, self.steps);
        self.walks
            .entry(key(start))
            .or_insert_with(|| {
                let (chain, idx) = walk(segs, start);
                let flat = Flat::new(&chain, steps);
                if !(flat.length.is_finite() && flat.length > 0.0) {
                    return None;
                }
                let mut used = vec![false; segs.len()];
                for i in idx {
                    used[i] = true;
                }
                Some(Rc::new(Walk { flat, used }))
            })
            .clone()
    }
}

/// A guided tween's path and where its keyframes sit on it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GuidePlan {
    /// The walk (shared with the other tweens on the same guide keyframe
    /// that start from the same vertex).
    walk: Rc<Walk>,
    /// Arc length of the start keyframe's point.
    s0: f64,
    /// Signed arc length to travel (negative: backwards).
    span: f64,
    /// Travel direction leaving `s0`, degrees.
    pub tau0: f64,
    /// Travel direction arriving at `s1`, degrees.
    pub tau1: f64,
}

/// Where a guided instance is at some progress.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Pose {
    /// The transformation point, twips.
    pub point: Pt,
    /// The travel direction there, degrees (y down: positive is clockwise).
    pub tau: f64,
}

impl GuidePlan {
    /// [`GuidePlan::plan_on`] a path used by this one tween only.
    #[cfg(test)]
    pub fn plan(path: &GuidePath, p0: Pt, p1: Pt) -> Option<GuidePlan> {
        GuidePlan::plan_on(&mut GuideWalks::new(path.clone()), p0, p1)
    }

    /// The plan of a tween whose keyframes put their transformation points
    /// at `p0` and `p1` (twips, in the guide's timeline) on the guide
    /// `walks`, or `None` when Flash 8 ignores the guide (rule 3, or an
    /// unusable path).
    pub fn plan_on(walks: &mut GuideWalks, p0: Pt, p1: Pt) -> Option<GuidePlan> {
        let (segs, steps) = (&walks.path.segments, walks.steps);
        if segs.is_empty() || walks.path.too_many || !finite(p0) || !finite(p1) {
            return None;
        }
        let (d0, e0) = nearest_segment(segs, p0, steps)?;
        let (d1, e1) = nearest_segment(segs, p1, steps)?;
        // Written so that a distance that is not a number (absurd
        // coordinates) is not "near" either.
        if !(d0 < ATTACH && d1 < ATTACH) {
            return None;
        }
        let start = walks
            .odd
            .iter()
            .fold(None::<(f64, Pt)>, |best, &v| {
                let d = dist(v, p0);
                match best {
                    Some((bd, _)) if bd <= d => best,
                    _ => Some((d, v)),
                }
            })
            .map_or_else(|| segs[e0].start(), |(_, v)| v);
        let shared = walks.walk_from(start)?;
        if !shared.used[e0] || !shared.used[e1] {
            return None;
        }
        let walk = &shared.flat;
        let s0 = walk.project(p0);
        let s1 = walk.project(p1);
        let mut span = s1 - s0;
        if walk.closed {
            let fwd = span.rem_euclid(walk.length);
            span = if fwd <= walk.length - fwd {
                fwd
            } else {
                fwd - walk.length
            };
        }
        let forward = span >= 0.0;
        let tau0 = walk.tangent(s0, forward, true);
        let tau1 = walk.tangent(s0 + span, forward, false);
        Some(GuidePlan {
            walk: shared,
            s0,
            span,
            tau0,
            tau1,
        })
    }

    /// The pose at eased progress `q`.
    pub fn pose(&self, q: f64) -> Pose {
        let s = self.s0 + self.span * q;
        let forward = self.span >= 0.0;
        Pose {
            point: self.walk.flat.point(s),
            tau: self.walk.flat.tangent(s, forward, true),
        }
    }
}

fn finite(p: Pt) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

fn dist(a: Pt, b: Pt) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// Chords per curve: as many as the budget allows, within bounds.
fn steps_for(segs: &[GuideSegment]) -> usize {
    let curves = segs.iter().filter(|s| s.is_curve()).count().max(1);
    (CHORD_BUDGET / curves).clamp(MIN_STEPS, MAX_STEPS)
}

/// The points a segment is flattened into (`steps` chords for a curve).
fn flatten(seg: &GuideSegment, steps: usize) -> impl Iterator<Item = (Pt, f64)> + '_ {
    let n = if seg.is_curve() { steps } else { 1 };
    (0..=n).map(move |i| {
        let t = i as f64 / n as f64;
        (seg.point(t), t)
    })
}

/// The point of chord `a`-`b` nearest `p`: its distance and the fraction
/// along the chord.
fn nearest_on_chord(a: Pt, b: Pt, p: Pt) -> (f64, f64) {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l2 = dx * dx + dy * dy;
    let u = if l2 > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (dist(p, Pt::new(a.x + u * dx, a.y + u * dy)), u)
}

/// The segment nearest `p` (the first of equals) and its distance. Chords
/// whose distance is not a number (absurd coordinates) are skipped.
fn nearest_segment(segs: &[GuideSegment], p: Pt, steps: usize) -> Option<(f64, usize)> {
    let mut best: Option<(f64, usize)> = None;
    for (i, seg) in segs.iter().enumerate() {
        let pts: Vec<Pt> = flatten(seg, steps).map(|(q, _)| q).collect();
        for w in pts.windows(2) {
            let (d, _) = nearest_on_chord(w[0], w[1], p);
            if !d.is_nan() && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, i));
            }
        }
    }
    best
}

/// A vertex key: end points within half a twip share one.
type Key = (i64, i64);

fn key(p: Pt) -> Key {
    // `as` saturates for absurd coordinates, which only merges vertices.
    ((p.x * 2.0).round() as i64, (p.y * 2.0).round() as i64)
}

/// The odd-degree vertices, in the order they are first met.
fn odd_vertices(segs: &[GuideSegment]) -> Vec<Pt> {
    let mut order: Vec<Key> = Vec::new();
    let mut seen: HashMap<Key, (usize, Pt)> = HashMap::new();
    for seg in segs {
        for p in [seg.start(), seg.end()] {
            let k = key(p);
            let e = seen.entry(k).or_insert_with(|| {
                order.push(k);
                (0, p)
            });
            e.0 += 1;
            e.1 = p;
        }
    }
    order
        .into_iter()
        .filter_map(|k| seen.get(&k).filter(|(n, _)| n % 2 == 1).map(|(_, p)| *p))
        .collect()
}

/// The direction (radians) a segment leaves its start by.
fn angle_out(seg: &GuideSegment) -> f64 {
    let d = seg.direction(0.0);
    d.y.atan2(d.x)
}

/// The direction (radians) a segment arrives at its end by.
fn angle_in(seg: &GuideSegment) -> f64 {
    let d = seg.direction(1.0);
    d.y.atan2(d.x)
}

/// How far (radians, 0..=π) the direction turns from `a` to `b`.
fn turn(a: f64, b: f64) -> f64 {
    use std::f64::consts::PI;
    ((b - a + PI).rem_euclid(2.0 * PI) - PI).abs()
}

/// The walk from vertex `start` (rule 2): the segments in travel order,
/// oriented the way they are travelled, and the indices it used.
fn walk(segs: &[GuideSegment], start: Pt) -> (Vec<GuideSegment>, Vec<usize>) {
    // Per vertex, the segments that meet there in document order, each
    // oriented to leave the vertex, with the direction it leaves by. Built
    // once: where thousands of segments meet one vertex, the walk visits it
    // once per pair of them.
    let mut at: HashMap<Key, Vec<(usize, GuideSegment, f64)>> = HashMap::new();
    for (i, seg) in segs.iter().enumerate() {
        let (a, b) = (key(seg.start()), key(seg.end()));
        at.entry(a).or_default().push((i, *seg, angle_out(seg)));
        if b != a {
            let back = seg.reversed();
            at.entry(b).or_default().push((i, back, angle_out(&back)));
        }
    }
    let mut used = vec![false; segs.len()];
    let mut chain = Vec::new();
    let mut idx = Vec::new();
    let mut cur = start;
    let mut arriving: Option<f64> = None;
    // Each step uses one segment, so the walk ends.
    while chain.len() < segs.len() {
        let Some(options) = at.get_mut(&key(cur)) else {
            break;
        };
        // Segments used since the last visit leave the list.
        options.retain(|o| !used[o.0]);
        let pick = match arriving {
            None => options.first().map(|o| (o.0, o.1)),
            Some(a) => {
                let least = options
                    .iter()
                    .map(|o| turn(a, o.2))
                    .fold(f64::INFINITY, f64::min);
                options
                    .iter()
                    .find(|o| turn(a, o.2) <= least + TIE)
                    .map(|o| (o.0, o.1))
            }
        };
        let Some((i, seg)) = pick else { break };
        used[i] = true;
        chain.push(seg);
        idx.push(i);
        arriving = Some(angle_in(&seg));
        cur = seg.end();
    }
    (chain, idx)
}

/// A walk flattened into chords, with cumulative arc length.
#[derive(Debug, Clone, PartialEq)]
struct Flat {
    /// The points.
    pts: Vec<Pt>,
    /// Arc length at each point.
    cum: Vec<f64>,
    /// Per chord (from point i to i + 1): its segment in `chain` and the
    /// segment parameter at both ends.
    chords: Vec<(usize, f64, f64)>,
    /// The walked segments, oriented as travelled.
    chain: Vec<GuideSegment>,
    length: f64,
    closed: bool,
}

impl Flat {
    fn new(chain: &[GuideSegment], steps: usize) -> Flat {
        let mut pts: Vec<Pt> = Vec::new();
        let mut params: Vec<f64> = Vec::new();
        let mut chords = Vec::new();
        for (si, seg) in chain.iter().enumerate() {
            let mut prev_t = 0.0;
            for (j, (p, t)) in flatten(seg, steps).enumerate() {
                if j == 0 {
                    if pts.is_empty() {
                        pts.push(p);
                        params.push(t);
                    }
                    prev_t = t;
                    continue;
                }
                chords.push((si, prev_t, t));
                pts.push(p);
                params.push(t);
                prev_t = t;
            }
        }
        let mut cum = Vec::with_capacity(pts.len());
        let mut total = 0.0;
        cum.push(0.0);
        for w in pts.windows(2) {
            total += dist(w[0], w[1]);
            cum.push(total);
        }
        let closed = pts.len() > 2
            && pts
                .first()
                .zip(pts.last())
                .is_some_and(|(a, b)| dist(*a, *b) < 0.5);
        Flat {
            pts,
            cum,
            chords,
            chain: chain.to_vec(),
            length: total,
            closed,
        }
    }

    /// Arc length of the point nearest `p` (the first along the walk unless
    /// a later one is closer by more than 1e-9 twip).
    fn project(&self, p: Pt) -> f64 {
        let mut best = (f64::INFINITY, 0.0);
        for (i, w) in self.pts.windows(2).enumerate() {
            let (d, u) = nearest_on_chord(w[0], w[1], p);
            if d < best.0 - 1e-9 {
                best = (d, self.cum[i] + u * (self.cum[i + 1] - self.cum[i]));
            }
        }
        best.1
    }

    /// `s` brought onto the path: wrapped on a loop, clamped otherwise.
    fn wrap(&self, s: f64) -> f64 {
        let s = if self.closed && self.length > 0.0 {
            s.rem_euclid(self.length)
        } else {
            s
        };
        if s.is_finite() {
            s.clamp(0.0, self.length)
        } else {
            0.0
        }
    }

    /// The chord holding arc length `s` (already wrapped): with `after`, the
    /// one that starts there when `s` is on a chord end (the last chord at
    /// the very end of an open path); otherwise the one that ends there
    /// (the first at the very start, or on a loop the last).
    fn chord_at(&self, s: f64, after: bool) -> usize {
        let n = self.chords.len();
        if n == 0 {
            return 0;
        }
        if after {
            // The last point whose arc length is <= s.
            let i = self.cum.partition_point(|&c| c <= s).saturating_sub(1);
            if i >= n {
                if self.closed { 0 } else { n - 1 }
            } else {
                i
            }
        } else {
            // The first point whose arc length is >= s, minus one.
            let i = self.cum.partition_point(|&c| c < s);
            if i == 0 {
                if self.closed { n - 1 } else { 0 }
            } else {
                (i - 1).min(n - 1)
            }
        }
    }

    /// The point at arc length `s`.
    fn point(&self, s: f64) -> Pt {
        if self.chords.is_empty() {
            return self.pts.first().copied().unwrap_or(Pt::ORIGIN);
        }
        let s = self.wrap(s);
        let i = self.chord_at(s, true);
        let (a, b) = (self.pts[i], self.pts[i + 1]);
        let l = self.cum[i + 1] - self.cum[i];
        let u = if l > 0.0 {
            ((s - self.cum[i]) / l).clamp(0.0, 1.0)
        } else {
            0.0
        };
        Pt::new(a.x + (b.x - a.x) * u, a.y + (b.y - a.y) * u)
    }

    /// The travel direction (degrees) at arc length `s`, travelling forward
    /// along the walk or backwards; `leaving` picks, exactly at a vertex,
    /// the segment the instance leaves by rather than the one it arrives
    /// by.
    fn tangent(&self, s: f64, forward: bool, leaving: bool) -> f64 {
        if self.chords.is_empty() {
            return 0.0;
        }
        let s = self.wrap(s);
        // Leaving forward or arriving backward: the chord after s.
        let i = self.chord_at(s, forward == leaving);
        let (si, t0, t1) = self.chords[i];
        let l = self.cum[i + 1] - self.cum[i];
        let u = if l > 0.0 {
            ((s - self.cum[i]) / l).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d = self.chain[si].direction(t0 + (t1 - t0) * u);
        let a = d.y.atan2(d.x).to_degrees();
        if forward { a } else { a + 180.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Pt {
        Pt::new(x, y)
    }

    fn polyline(points: &[(f64, f64)]) -> GuidePath {
        GuidePath {
            segments: points
                .windows(2)
                .map(|w| GuideSegment::Line(p(w[0].0, w[0].1), p(w[1].0, w[1].1)))
                .collect(),
            ..GuidePath::default()
        }
    }

    /// A point as `(x, y)` twips.
    type Xy = (f64, f64);

    fn lines(segs: &[(Xy, Xy)]) -> GuidePath {
        GuidePath {
            segments: segs
                .iter()
                .map(|(a, b)| GuideSegment::Line(p(a.0, a.1), p(b.0, b.1)))
                .collect(),
            ..GuidePath::default()
        }
    }

    fn close(a: Pt, b: Pt) -> bool {
        dist(a, b) < 1e-6
    }

    #[test]
    fn a_line_is_travelled_by_arc_length_either_way() {
        let g = polyline(&[(0.0, 0.0), (1000.0, 0.0)]);
        let plan = GuidePlan::plan(&g, p(1000.0, 0.0), p(0.0, 0.0)).expect("guided");
        assert!(close(plan.pose(0.25).point, p(750.0, 0.0)));
        assert_eq!(plan.pose(0.25).tau, 180.0);
        assert_eq!((plan.tau0, plan.tau1), (180.0, 180.0));
    }

    #[test]
    fn a_crossing_polyline_is_walked_straight_through() {
        // A "4": down, right, then up-left across the first stroke. Flash
        // splits crossing strokes at the crossing, (0, 400), as stored here.
        let g = lines(&[
            ((0.0, 0.0), (0.0, 400.0)),
            ((0.0, 400.0), (0.0, 1000.0)),
            ((0.0, 1000.0), (600.0, 1000.0)),
            ((600.0, 1000.0), (0.0, 400.0)),
            ((0.0, 400.0), (-400.0, 0.0)),
        ]);
        let plan = GuidePlan::plan(&g, p(0.0, 0.0), p(-400.0, 0.0)).expect("guided");
        let total = 1600.0 + 1000.0 * 2f64.sqrt();
        assert!((plan.span - total).abs() < 1e-6, "{}", plan.span);
        // Along the first stroke, then on past the crossing going down.
        assert!(close(plan.pose(200.0 / total).point, p(0.0, 200.0)));
        assert!(close(plan.pose(600.0 / total).point, p(0.0, 600.0)));
        // The last stroke is reached through the crossing, straight on.
        assert!(close(plan.pose(1.0).point, p(-400.0, 0.0)));
    }

    #[test]
    fn a_closed_square_goes_the_shorter_way() {
        let g = polyline(&[
            (0.0, 0.0),
            (1000.0, 0.0),
            (1000.0, 1000.0),
            (0.0, 1000.0),
            (0.0, 0.0),
        ]);
        // From the middle of the top side to the middle of the left side:
        // 1000 twips anticlockwise (through the top-left corner) rather
        // than 3000 clockwise.
        let plan = GuidePlan::plan(&g, p(500.0, 0.0), p(0.0, 500.0)).expect("guided");
        assert!((plan.span + 1000.0).abs() < 1e-6, "{}", plan.span);
        assert!(close(plan.pose(0.5).point, p(0.0, 0.0)));
        assert!(close(plan.pose(0.75).point, p(0.0, 250.0)));
        assert_eq!(plan.tau0, 180.0);
        // Arriving at the left side going down.
        assert_eq!(plan.tau1, 90.0);
    }

    #[test]
    fn keyframes_must_be_under_80_twips_from_the_path() {
        let g = polyline(&[(0.0, 0.0), (2000.0, 0.0)]);
        assert!(GuidePlan::plan(&g, p(0.0, 75.0), p(2000.0, 0.0)).is_some());
        assert!(GuidePlan::plan(&g, p(0.0, 80.0), p(2000.0, 0.0)).is_none());
        assert!(GuidePlan::plan(&g, p(0.0, 0.0), p(2000.0, -80.0)).is_none());
        // A snapped keyframe sits on the path from the first in-between.
        let plan = GuidePlan::plan(&g, p(0.0, 75.0), p(2000.0, 0.0)).expect("guided");
        assert!(close(plan.pose(0.5).point, p(1000.0, 0.0)));
    }

    #[test]
    fn a_keyframe_on_a_branch_the_walk_misses_ignores_the_guide() {
        // A T: the bar (0,0)-(2000,0), the stem (1000,0)-(1000,1000).
        let g = lines(&[
            ((0.0, 0.0), (1000.0, 0.0)),
            ((1000.0, 0.0), (2000.0, 0.0)),
            ((1000.0, 0.0), (1000.0, 1000.0)),
        ]);
        // Walked from the left end, straight on along the bar.
        assert!(GuidePlan::plan(&g, p(0.0, 0.0), p(2000.0, 0.0)).is_some());
        assert!(GuidePlan::plan(&g, p(0.0, 0.0), p(1000.0, 1000.0)).is_none());
        // From the stem's foot: the turn at the T takes the first segment
        // of the two equal ones, in document order (back to the left end).
        let plan = GuidePlan::plan(&g, p(1000.0, 1000.0), p(0.0, 0.0)).expect("guided");
        assert!(close(plan.pose(1.0).point, p(0.0, 0.0)));
        assert!(GuidePlan::plan(&g, p(1000.0, 1000.0), p(2000.0, 0.0)).is_none());
    }

    #[test]
    fn orient_directions_take_the_leaving_segment_at_a_vertex() {
        let g = polyline(&[(0.0, 0.0), (1000.0, 0.0), (1000.0, 1000.0)]);
        let plan = GuidePlan::plan(&g, p(0.0, 0.0), p(1000.0, 1000.0)).expect("guided");
        assert_eq!((plan.tau0, plan.tau1), (0.0, 90.0));
        assert_eq!(plan.pose(0.5).tau, 90.0);
        assert_eq!(plan.pose(0.49).tau, 0.0);
        // From the other end: the walk starts there, so this is forward
        // along the walk, and the directions are the travel directions.
        let back = GuidePlan::plan(&g, p(1000.0, 1000.0), p(0.0, 0.0)).expect("guided");
        assert_eq!((back.tau0, back.tau1), (-90.0, 180.0));
        assert_eq!(back.pose(0.5).tau, 180.0);
    }

    #[test]
    fn curves_are_measured_by_arc_length() {
        // A quarter of a circle of radius 1000, approximated by one
        // quadratic: the walk follows it, and orient follows its derivative.
        let g = GuidePath {
            segments: vec![GuideSegment::Quad(
                p(0.0, 0.0),
                p(1000.0, 0.0),
                p(1000.0, 1000.0),
            )],
            ..GuidePath::default()
        };
        let plan = GuidePlan::plan(&g, p(0.0, 0.0), p(1000.0, 1000.0)).expect("guided");
        assert!((plan.tau0 - 0.0).abs() < 1e-9 && (plan.tau1 - 90.0).abs() < 1e-9);
        // By symmetry the middle of the arc length is the curve's t = 0.5.
        let mid = plan.pose(0.5);
        assert!(close(mid.point, p(750.0, 250.0)) || dist(mid.point, p(750.0, 250.0)) < 0.5);
        assert!((mid.tau - 45.0).abs() < 0.5, "{}", mid.tau);
    }

    #[test]
    fn distances_that_are_not_numbers_do_not_attach() {
        // Squaring these coordinates overflows, so every distance to the
        // line is NaN. The keyframes are on it, but no position on such a
        // path can be computed: the tween must stay straight rather than
        // be thrown to the path's far end (it was, at -1e300 twips).
        let huge = polyline(&[(-1e300, 0.0), (1e300, 0.0)]);
        assert!(GuidePlan::plan(&huge, p(0.0, 0.0), p(12000.0, 0.0)).is_none());
        // A usable chord after an unusable one is still found.
        let mixed = lines(&[((-1e300, 0.0), (1e300, 0.0)), ((0.0, 0.0), (1000.0, 0.0))]);
        let segs = &mixed.segments;
        assert_eq!(nearest_segment(segs, p(500.0, 10.0), 8), Some((10.0, 1)));
    }

    #[test]
    fn tweens_on_one_guide_share_its_walk() {
        let g = polyline(&[(0.0, 0.0), (1000.0, 0.0), (1000.0, 1000.0)]);
        let mut walks = GuideWalks::new(g.clone());
        let a = GuidePlan::plan_on(&mut walks, p(0.0, 0.0), p(1000.0, 0.0)).expect("guided");
        let b = GuidePlan::plan_on(&mut walks, p(10.0, 5.0), p(1000.0, 900.0)).expect("guided");
        assert!(Rc::ptr_eq(&a.walk, &b.walk));
        assert_eq!(walks.walks.len(), 1);
        // The same plans as on a path of their own.
        assert_eq!(
            Some(&a),
            GuidePlan::plan(&g, p(0.0, 0.0), p(1000.0, 0.0)).as_ref()
        );
        assert_eq!(
            Some(&b),
            GuidePlan::plan(&g, p(10.0, 5.0), p(1000.0, 900.0)).as_ref()
        );
        // Starting from the other end is another walk.
        let c = GuidePlan::plan_on(&mut walks, p(1000.0, 1000.0), p(0.0, 0.0)).expect("guided");
        assert!(!Rc::ptr_eq(&a.walk, &c.walk));
        assert_eq!(walks.walks.len(), 2);
    }

    #[test]
    fn degenerate_and_hostile_paths_do_not_panic() {
        let none = GuidePath::default();
        assert!(GuidePlan::plan(&none, p(0.0, 0.0), p(1.0, 1.0)).is_none());
        let nan = polyline(&[(0.0, 0.0), (10.0, 0.0)]);
        assert!(GuidePlan::plan(&nan, p(f64::NAN, 0.0), p(1.0, 0.0)).is_none());
        // A tiny closed loop shorter than half a twip collapses.
        let tiny = polyline(&[(0.0, 0.0), (0.1, 0.0), (0.1, 0.1), (0.0, 0.0)]);
        let _ = GuidePlan::plan(&tiny, p(0.0, 0.0), p(0.1, 0.1));
        // Absurd coordinates.
        let huge = polyline(&[(-1e300, 0.0), (1e300, 0.0)]);
        if let Some(plan) = GuidePlan::plan(&huge, p(0.0, 0.0), p(1.0, 0.0)) {
            let _ = plan.pose(0.5);
        }
        // A star of many segments meeting at one vertex.
        let star = GuidePath {
            segments: (0..4000)
                .map(|i| {
                    let a = f64::from(i) * 0.001;
                    GuideSegment::Line(p(0.0, 0.0), p(1000.0 * a.cos(), 1000.0 * a.sin()))
                })
                .collect(),
            ..GuidePath::default()
        };
        let _ = GuidePlan::plan(&star, p(1000.0, 0.0), p(0.0, 0.0));
        // Many curves: flattened within the budget.
        let curves = GuidePath {
            segments: (0..4000)
                .map(|i| {
                    let x = f64::from(i) * 10.0;
                    GuideSegment::Quad(p(x, 0.0), p(x + 5.0, 5.0), p(x + 10.0, 0.0))
                })
                .collect(),
            ..GuidePath::default()
        };
        let plan = GuidePlan::plan(&curves, p(0.0, 0.0), p(40000.0, 0.0)).expect("guided");
        assert!(plan.pose(0.5).point.x.is_finite());
    }
}
