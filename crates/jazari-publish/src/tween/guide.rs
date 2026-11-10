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
//! 4. **The way** ([`Way`]). Each keyframe sits at the point of the walk
//!    nearest it (the first along the walk of equals); on a loop the
//!    instance goes the shorter way round, by arc length. The segments from
//!    the start keyframe's to the end keyframe's are turned to face the way
//!    of travel, and the last one is cut at the end keyframe's point (de
//!    Casteljau): where the way ends changes the timing.
//! 5. **The timing** is not arc length. Flash 8 measures what is left of the
//!    way: a line by its length, a quadratic by a left Riemann sum of its
//!    speed |B′(t)| over 16 equal cells of its parameter. In-between frame k
//!    aims at `total·(1 − q)` left, q being the tween's eased 16.16
//!    progress, and a walker that keeps its place from frame to frame walks
//!    the difference off, cell by cell, cutting what is left of its segment
//!    into 16 cells afresh, and linearly within the cell where it runs out.
//!    When the walker already has less left than the frame asks for (the
//!    progress went back, or a plateau where the parameter slows down), it
//!    starts again from the start keyframe. On lines this is exactly arc
//!    length; on a curve the instance runs ahead where the parameter speeds
//!    up and lags where it slows down, by up to about 5 % of the curve's
//!    length. A progress of 0 or less puts the instance on the start
//!    keyframe's point, 1 or more on the end keyframe's, without moving the
//!    walker.
//! 6. **Orient to path** uses the travel direction τ (a line's direction,
//!    a quadratic's derivative where the walker stands; exactly at a vertex
//!    the segment it leaves by), with τ0 leaving the start keyframe's point
//!    and τ1 arriving at the end keyframe's (see [`super::matrix`]).
//!
//! The work is bounded: a guide has at most
//! [`MAX_GUIDE_SEGMENTS`](jazari_xfl::model::MAX_GUIDE_SEGMENTS) segments,
//! curves are flattened within a fixed budget of chords to find the
//! keyframes' points, the tweens of one guide keyframe share its walks
//! ([`GuideWalks`]), and a frame costs one search through the segments left
//! and a few dozen cells. Since each frame starts where the previous one
//! stopped, a plan walks its frames in order once and remembers them
//! ([`GuidePlan::pose`]). A distance that is not a number (absurd
//! coordinates) never counts as near the path.

use std::cell::RefCell;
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

/// Cells of the Riemann sum that measures a quadratic.
const CELLS: usize = 16;

/// A walker with less than this (twips) more left than a frame asks for is
/// not sent back to the start: it is at rest on a plateau of the progress.
const RESTART: f64 = 1e-6;

/// Rounds of the search by thirds for a keyframe's point on a curve.
const REFINE: usize = 60;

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

/// A guided tween's way along its guide and the frames walked on it so far.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GuidePlan {
    way: Way,
    /// Travel direction leaving the start keyframe's point, degrees.
    pub tau0: f64,
    /// Travel direction arriving at the end keyframe's point, degrees.
    pub tau1: f64,
    /// The in-between frames walked so far (rule 5).
    walked: RefCell<Walked>,
}

/// Where a guided instance is at some frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Pose {
    /// The transformation point, twips.
    pub point: Pt,
    /// The travel direction there, degrees (y down: positive is clockwise).
    pub tau: f64,
}

/// The poses of in-between frames 1, 2, … so far, and where the walker
/// stands after the last of them.
#[derive(Debug, Clone, PartialEq)]
struct Walked {
    poses: Vec<Pose>,
    at: At,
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
        let way = Way::new(walk, walk.spot(p0), walk.spot(p1))?;
        let start = (0, way.t0);
        let tau0 = way.pose(start).tau;
        let tau1 = way.segs.last().map_or(tau0, |s| degrees(s.direction(1.0)));
        Some(GuidePlan {
            way,
            tau0,
            tau1,
            walked: RefCell::new(Walked {
                poses: Vec::new(),
                at: start,
            }),
        })
    }

    /// The pose of in-between frame `step` (from 1), `progress(k)` being
    /// the eased progress of frame k. Each frame starts where the previous
    /// one left the walker (rule 5), so the frames are walked in order up
    /// to `step` and remembered: they may be asked for in any order, but
    /// `progress` must be the same on every call to one plan (a plan
    /// belongs to one tween). Frame 0 is the start keyframe's point.
    pub fn pose(&self, step: u32, progress: impl Fn(u32) -> f64) -> Pose {
        let mut walked = self.walked.borrow_mut();
        let first = u32::try_from(walked.poses.len()).map_or(u32::MAX, |n| n.saturating_add(1));
        for k in first..=step {
            let q = progress(k);
            let pose = if q <= 0.0 {
                self.way.pose((0, self.way.t0))
            } else if q >= 1.0 {
                self.way.pose((self.way.segs.len() - 1, 1.0))
            } else {
                walked.at = self.way.step(walked.at, q);
                self.way.pose(walked.at)
            };
            walked.poses.push(pose);
        }
        match step.checked_sub(1) {
            Some(i) => walked.poses[i as usize],
            None => self.way.pose((0, self.way.t0)),
        }
    }
}

/// A place on a [`Way`]: a segment and the parameter on it.
type At = (usize, f64);

/// The way a tween travels along its walk (rule 4), measured (rule 5).
#[derive(Debug, Clone, PartialEq)]
struct Way {
    /// The segments from the start keyframe's point to the end keyframe's,
    /// each facing the way of travel; the last one ends at the end
    /// keyframe's point. Never empty.
    segs: Vec<GuideSegment>,
    /// The measure from the start of each segment to the end of the way,
    /// and 0 after the last: `rest[m] = R_m(0) + rest[m + 1]`.
    rest: Vec<f64>,
    /// The start keyframe's parameter on the first segment.
    t0: f64,
    /// The measure of the whole way, from `(0, t0)`.
    total: f64,
}

impl Way {
    /// The way from `from` to `to` along `walk`, or `None` when it cannot
    /// be measured (absurd coordinates).
    fn new(walk: &Flat, from: Spot, to: Spot) -> Option<Way> {
        let chain = &walk.chain;
        let n = chain.len();
        // The walk's segments in the order travelled, and whether that is
        // against the walk.
        let (order, back): (Vec<usize>, bool) = if walk.closed {
            let fwd = (to.s - from.s).rem_euclid(walk.length);
            if fwd <= walk.length - fwd {
                let mut m = (to.seg + n - from.seg) % n;
                if m == 0 && to.t < from.t {
                    m = n;
                }
                ((0..=m).map(|k| (from.seg + k) % n).collect(), false)
            } else {
                let mut m = (from.seg + n - to.seg) % n;
                if m == 0 && to.t > from.t {
                    m = n;
                }
                ((0..=m).map(|k| (from.seg + n - k) % n).collect(), true)
            }
        } else if (to.seg, to.t) < (from.seg, from.t) {
            ((to.seg..=from.seg).rev().collect(), true)
        } else {
            ((from.seg..=to.seg).collect(), false)
        };
        let mut segs: Vec<GuideSegment> = order
            .iter()
            .filter_map(|&i| chain.get(i))
            .map(|s| if back { s.reversed() } else { *s })
            .collect();
        let (mut t0, t1) = if back {
            (1.0 - from.t, 1.0 - to.t)
        } else {
            (from.t, to.t)
        };
        let last = segs.len().checked_sub(1)?;
        segs[last] = cut(&segs[last], t1);
        if last == 0 {
            t0 = if t1 > 0.0 { t0 / t1 } else { 0.0 };
        }
        // Exactly on a vertex, the start keyframe is on the segment it
        // leaves by and the end keyframe on the one it arrives by.
        if segs.len() > 1 && t0 >= 1.0 {
            segs.remove(0);
            t0 = 0.0;
        }
        if segs.len() > 1 && t1 <= 0.0 {
            segs.pop();
        }
        let mut rest = vec![0.0; segs.len() + 1];
        for m in (0..segs.len()).rev() {
            rest[m] = measure(&segs[m], 0.0) + rest[m + 1];
        }
        let mut way = Way {
            segs,
            rest,
            t0,
            total: 0.0,
        };
        way.total = way.left((0, t0));
        way.total.is_finite().then_some(way)
    }

    /// The measure from `at` to the end of the way.
    fn left(&self, (j, t): At) -> f64 {
        measure(&self.segs[j], t) + self.rest[j + 1]
    }

    /// Where a walker standing at `at` stops for a frame whose eased
    /// progress is `q` (strictly between 0 and 1).
    fn step(&self, at: At, q: f64) -> At {
        let target = self.total * (1.0 - q);
        let at = if self.left(at) < target - RESTART {
            (0, self.t0)
        } else {
            at
        };
        // The segment where what is left comes down to the target: the
        // first one from the walker's whose end leaves no more than that.
        let (j, t) = at;
        let m = (j + self.rest[j + 1..].partition_point(|&r| r > target)).min(self.segs.len() - 1);
        let (from, need) = if m == j {
            (t, self.left(at) - target)
        } else {
            (0.0, self.rest[m] - target)
        };
        (m, advance(&self.segs[m], from, need))
    }

    /// The pose of a walker at `at`.
    fn pose(&self, (j, t): At) -> Pose {
        let seg = &self.segs[j];
        let dir = match self.segs.get(j + 1) {
            // Exactly at a vertex: the segment it leaves by.
            Some(next) if t >= 1.0 => next.direction(0.0),
            _ => seg.direction(t),
        };
        Pose {
            point: seg.point(t),
            tau: degrees(dir),
        }
    }
}

/// One cell of a segment's measure: where it starts (a parameter), its
/// width and its measure.
type Cell = (f64, f64, f64);

/// The cells segment `seg` is measured by from parameter `t` to its end, in
/// order (rule 5): a line is one cell worth its remaining length; a
/// quadratic is cut into [`CELLS`] equal cells, each worth its speed at its
/// start times its width.
fn cells(seg: GuideSegment, t: f64) -> impl Iterator<Item = Cell> {
    let n = if seg.is_curve() { CELLS } else { 1 };
    let h = (1.0 - t) / n as f64;
    (0..n).map(move |i| {
        #[cfg(test)]
        tests::CELLS_MEASURED.with(|c| c.set(c.get() + 1));
        let start = t + i as f64 * h;
        let speed = match seg {
            GuideSegment::Line(a, b) => dist(a, b),
            GuideSegment::Quad(a, c, b) => {
                let u = 1.0 - start;
                let dx = 2.0 * (u * (c.x - a.x) + start * (b.x - c.x));
                let dy = 2.0 * (u * (c.y - a.y) + start * (b.y - c.y));
                dx.hypot(dy)
            }
        };
        (start, h, speed * h)
    })
}

/// The measure of segment `seg` from parameter `t` to its end.
fn measure(seg: &GuideSegment, t: f64) -> f64 {
    cells(*seg, t).fold(0.0, |sum, (_, _, mu)| sum + mu)
}

/// The parameter where `need` (measured from parameter `t`) runs out on
/// `seg`: linearly within the cell where it does, the end if it does not.
fn advance(seg: &GuideSegment, t: f64, need: f64) -> f64 {
    let mut need = need;
    for (start, width, mu) in cells(*seg, t) {
        if need <= mu {
            let u = if mu > 0.0 { need / mu } else { 0.0 };
            return (start + u * width).clamp(0.0, 1.0);
        }
        need -= mu;
    }
    1.0
}

/// The part of `seg` from its start to parameter `t`, as a segment of its
/// own (de Casteljau).
fn cut(seg: &GuideSegment, t: f64) -> GuideSegment {
    if t >= 1.0 {
        return *seg;
    }
    match *seg {
        GuideSegment::Line(a, _) => GuideSegment::Line(a, seg.point(t)),
        GuideSegment::Quad(a, c, _) => GuideSegment::Quad(
            a,
            Pt::new(a.x + (c.x - a.x) * t, a.y + (c.y - a.y) * t),
            seg.point(t),
        ),
    }
}

/// A direction vector's angle, degrees.
fn degrees(d: Pt) -> f64 {
    d.y.atan2(d.x).to_degrees()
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

/// The parameter of the point of curve `seg` nearest `p`, searched by
/// thirds within `width` of `t`; an end of the curve that is as near wins
/// (a keyframe on a vertex: the search only comes within a hair of it).
fn refine(seg: &GuideSegment, p: Pt, t: f64, width: f64) -> f64 {
    let (mut lo, mut hi) = ((t - width).max(0.0), (t + width).min(1.0));
    for _ in 0..REFINE {
        let (m1, m2) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
        if dist(seg.point(m1), p) < dist(seg.point(m2), p) {
            hi = m2;
        } else {
            lo = m1;
        }
    }
    let t = (lo + hi) / 2.0;
    [0.0, 1.0]
        .into_iter()
        .filter(|e| (e - t).abs() <= width)
        .fold(t, |best, e| {
            if dist(seg.point(e), p) <= dist(seg.point(best), p) {
                e
            } else {
                best
            }
        })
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

/// A point of a walk: its arc length, its segment in the walk and the
/// parameter on that segment.
#[derive(Debug, Clone, Copy)]
struct Spot {
    s: f64,
    seg: usize,
    t: f64,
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
        let mut chords = Vec::new();
        for (si, seg) in chain.iter().enumerate() {
            let mut prev_t = 0.0;
            for (j, (p, t)) in flatten(seg, steps).enumerate() {
                if j == 0 {
                    if pts.is_empty() {
                        pts.push(p);
                    }
                    prev_t = t;
                    continue;
                }
                chords.push((si, prev_t, t));
                pts.push(p);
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

    /// The point of the walk nearest `p` (the first along the walk unless a
    /// later one is closer by more than 1e-9 twip), on the curve itself.
    fn spot(&self, p: Pt) -> Spot {
        let mut best = (f64::INFINITY, 0, 0.0);
        for (i, w) in self.pts.windows(2).enumerate() {
            let (d, u) = nearest_on_chord(w[0], w[1], p);
            if d < best.0 - 1e-9 {
                best = (d, i, u);
            }
        }
        let (_, i, u) = best;
        let Some(&(seg, ta, tb)) = self.chords.get(i) else {
            return Spot {
                s: 0.0,
                seg: 0,
                t: 0.0,
            };
        };
        let t = ta + (tb - ta) * u;
        Spot {
            s: self.cum[i] + u * (self.cum[i + 1] - self.cum[i]),
            seg,
            t: match self.chain.get(seg) {
                Some(curve) if curve.is_curve() => refine(curve, p, t, tb - ta),
                _ => t,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// Cells measured on this thread ([`cells`]).
        pub(super) static CELLS_MEASURED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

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

    fn quads(segs: &[(Xy, Xy, Xy)]) -> GuidePath {
        GuidePath {
            segments: segs
                .iter()
                .map(|(a, c, b)| GuideSegment::Quad(p(a.0, a.1), p(c.0, c.1), p(b.0, b.1)))
                .collect(),
            ..GuidePath::default()
        }
    }

    fn close(a: Pt, b: Pt) -> bool {
        dist(a, b) < 1e-6
    }

    /// The poses of a tween's in-between frames, their progresses `qs`.
    fn frames(plan: &GuidePlan, qs: &[f64]) -> Vec<Pose> {
        (1..=qs.len() as u32)
            .map(|k| plan.pose(k, |i| qs[i as usize - 1]))
            .collect()
    }

    /// The pose at progress `q` of a walk from the start keyframe (the
    /// first frame of a copy of `plan` that has walked nothing yet).
    fn at(plan: &GuidePlan, q: f64) -> Pose {
        fresh(plan).pose(1, |_| q)
    }

    /// A copy of `plan` that has walked nothing yet.
    fn fresh(plan: &GuidePlan) -> GuidePlan {
        let copy = plan.clone();
        *copy.walked.borrow_mut() = Walked {
            poses: Vec::new(),
            at: (0, plan.way.t0),
        };
        copy
    }

    /// Flash 8's linear 16.16 progress of frame `k` of `n`.
    fn linear(k: u32, n: u32) -> f64 {
        (f64::from(k) * 65536.0 / f64::from(n) + 0.5).floor() / 65536.0
    }

    /// Twips rounded halves up, as the translation is.
    fn twips(p: Pt) -> (f64, f64) {
        ((p.x + 0.5).floor(), (p.y + 0.5).floor())
    }

    #[test]
    fn a_line_is_travelled_by_arc_length_either_way() {
        let g = polyline(&[(0.0, 0.0), (1000.0, 0.0)]);
        let plan = GuidePlan::plan(&g, p(1000.0, 0.0), p(0.0, 0.0)).expect("guided");
        assert!(close(at(&plan, 0.25).point, p(750.0, 0.0)));
        assert_eq!(at(&plan, 0.25).tau, 180.0);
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
        assert!((plan.way.total - total).abs() < 1e-6, "{}", plan.way.total);
        // Along the first stroke, then on past the crossing going down; the
        // last stroke is reached through the crossing, straight on.
        let got = frames(&plan, &[200.0 / total, 600.0 / total, 1.0]);
        assert!(close(got[0].point, p(0.0, 200.0)));
        assert!(close(got[1].point, p(0.0, 600.0)));
        assert!(close(got[2].point, p(-400.0, 0.0)));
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
        assert!((plan.way.total - 1000.0).abs() < 1e-6, "{}", plan.way.total);
        let got = frames(&plan, &[0.5, 0.75]);
        assert!(close(got[0].point, p(0.0, 0.0)));
        assert!(close(got[1].point, p(0.0, 250.0)));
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
        assert!(close(at(&plan, 0.5).point, p(1000.0, 0.0)));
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
        assert!(close(at(&plan, 1.0).point, p(0.0, 0.0)));
        assert!(GuidePlan::plan(&g, p(1000.0, 1000.0), p(2000.0, 0.0)).is_none());
    }

    #[test]
    fn orient_directions_take_the_leaving_segment_at_a_vertex() {
        let g = polyline(&[(0.0, 0.0), (1000.0, 0.0), (1000.0, 1000.0)]);
        let plan = GuidePlan::plan(&g, p(0.0, 0.0), p(1000.0, 1000.0)).expect("guided");
        assert_eq!((plan.tau0, plan.tau1), (0.0, 90.0));
        assert_eq!(
            frames(&plan, &[0.49, 0.5])
                .iter()
                .map(|f| f.tau)
                .collect::<Vec<_>>(),
            [0.0, 90.0]
        );
        // From the other end: the walk starts there, so this is forward
        // along the walk, and the directions are the travel directions.
        let back = GuidePlan::plan(&g, p(1000.0, 1000.0), p(0.0, 0.0)).expect("guided");
        assert_eq!((back.tau0, back.tau1), (-90.0, 180.0));
        assert_eq!(at(&back, 0.5).tau, 180.0);
        // A keyframe on the vertex itself: leaving it, the second segment;
        // arriving there, the first.
        let mid = GuidePlan::plan(&g, p(1000.0, 0.0), p(1000.0, 1000.0)).expect("guided");
        assert_eq!(mid.tau0, 90.0);
        let mid = GuidePlan::plan(&g, p(1000.0, 1000.0), p(1000.0, 0.0)).expect("guided");
        assert_eq!(mid.tau1, -90.0);
    }

    #[test]
    fn a_quadratic_is_timed_by_its_riemann_measure_not_its_arc_length() {
        // `guide-probes/curves`, travelled end to end over 40 frames; Flash
        // 8's transformation point (the dot's centre) in twips. q_flat is
        // almost straight with its control point near the start: Flash 8
        // runs up to 37 twips ahead of uniform arc length. q_hairpin turns
        // back on itself: up to 101 twips behind.
        let qs: Vec<f64> = (1..40).map(|k| linear(k, 40)).collect();
        let flat = quads(&[((400.0, 4500.0), (1200.0, 4400.0), (3600.0, 4500.0))]);
        let plan = GuidePlan::plan(&flat, p(400.0, 4500.0), p(3600.0, 4500.0)).expect("guided");
        let got = frames(&plan, &qs);
        for (k, want) in [
            (1, (481.0, 4491.0)),
            (10, (1233.0, 4453.0)),
            (15, (1636.0, 4450.0)),
            (30, (2821.0, 4472.0)),
        ] {
            assert_eq!(twips(got[k - 1].point), want, "q_flat frame {k}");
        }
        let hairpin = quads(&[((4400.0, 5800.0), (6000.0, 3000.0), (4900.0, 5800.0))]);
        let plan = GuidePlan::plan(&hairpin, p(4400.0, 5800.0), p(4900.0, 5800.0)).expect("guided");
        let got = frames(&plan, &qs);
        for (k, want) in [
            (5, (4589.0, 5472.0)),
            (20, (5189.0, 4526.0)),
            (25, (5314.0, 4634.0)),
            (39, (4929.0, 5725.0)),
        ] {
            assert_eq!(twips(got[k - 1].point), want, "q_hairpin frame {k}");
        }
    }

    #[test]
    fn the_walker_keeps_its_place_and_starts_again_when_the_progress_goes_back() {
        let g = quads(&[((0.0, 0.0), (300.0, 2000.0), (2000.0, 0.0))]);
        let plan = GuidePlan::plan(&g, p(0.0, 0.0), p(2000.0, 0.0)).expect("guided");
        // Frame 2 walks on from where frame 1 stopped, which is not where a
        // walk from the start to the same progress would stop.
        let two = frames(&fresh(&plan), &[0.25, 0.5]);
        assert!(dist(two[1].point, at(&plan, 0.5).point) > 1.0);
        // The progress goes back: frame 2 is walked from the start again.
        let back = frames(&fresh(&plan), &[0.5, 0.25]);
        assert_eq!(back[1], at(&plan, 0.25));
        // The frames of one tween can be asked for in any order.
        let late = fresh(&plan);
        let qs = [0.25, 0.5];
        assert_eq!(late.pose(2, |k| qs[k as usize - 1]), two[1]);
        assert_eq!(late.pose(1, |k| qs[k as usize - 1]), two[0]);
        // Frame 0 and a progress out of range: the keyframes' points.
        assert!(close(plan.pose(0, |_| 0.5).point, p(0.0, 0.0)));
        assert!(close(at(&plan, 1.0).point, p(2000.0, 0.0)));
        assert!(close(at(&plan, 0.0).point, p(0.0, 0.0)));
    }

    /// A step finds the segment where it stops by a search over the
    /// measures left (`Way::step`), going forward or starting again from
    /// the start keyframe: it measures the cells of the walker's segment
    /// and of that one, not of the thousands in between. (`hostile.rs`
    /// times a whole tween of this kind, but a walk cell by cell finishes
    /// within its bound too.)
    #[test]
    fn a_step_measures_a_few_segments_however_far_it_goes() {
        let n = 4000;
        let segs: Vec<(Xy, Xy, Xy)> = (0..n)
            .map(|i| {
                let x = i as f64 * 30.0;
                ((x, 0.0), (x + 10.0, 20.0), (x + 30.0, 0.0))
            })
            .collect();
        let end = n as f64 * 30.0;
        let plan = GuidePlan::plan(&quads(&segs), p(0.0, 0.0), p(end, 0.0)).expect("guided");
        let way = &plan.way;
        let step = |at: At, q: f64| {
            CELLS_MEASURED.with(|c| c.set(0));
            let to = way.step(at, q);
            (to, CELLS_MEASURED.with(std::cell::Cell::get))
        };
        let (far, forward) = step((0, way.t0), 0.99);
        assert!(far.0 > n * 9 / 10, "{far:?}");
        let (on, further) = step(far, 0.995);
        assert!(on.0 >= far.0, "{on:?}");
        let (back, restart) = step(on, 0.01);
        assert!(back.0 < n / 10, "{back:?}");
        for cells in [forward, further, restart] {
            assert!(
                cells <= 3 * CELLS,
                "{forward}, {further} and {restart} cells"
            );
        }
    }

    #[test]
    fn a_plateau_of_the_progress_moves_the_walker_as_in_flash_8() {
        // A Flash 8 probe built for this rule (`g6g`, from
        // `tools/oracle/fixtures/guide-probes/g6`): a custom ease that stays at
        // 0.5 over frames 12-24 of 40, on a hairpin and on a straight
        // quadratic whose control point is at 3/4 of the chord (Flash 8's
        // translations, twips). Where the parameter speeds up after the
        // walker (the hairpin), each frame on the plateau walks on a little
        // from a place with too much left, the next one finds too little
        // and starts again: Flash 8 swings between two points 29 twips
        // apart. Where it slows down, the first frame starts again and
        // lands 21 twips further on, where the walker then stays.
        let rise = [
            2772, 5522, 8253, 10971, 13679, 16384, 19088, 21796, 24514, 27245, 29995,
        ];
        let fall = [
            35534, 38240, 40861, 43376, 45775, 48056, 50219, 52269, 54215, 56063, 57823, 59501,
            61105, 62641, 64116,
        ];
        let qs: Vec<f64> = rise
            .iter()
            .chain(&[32768; 13])
            .chain(&fall)
            .map(|&q| f64::from(q) / 65536.0)
            .collect();
        let hairpin = quads(&[((16400.0, 2800.0), (18000.0, 0.0), (16900.0, 2800.0))]);
        let plan =
            GuidePlan::plan(&hairpin, p(16399.0, 2800.0), p(16899.0, 2800.0)).expect("guided");
        let got: Vec<_> = frames(&plan, &qs).iter().map(|f| twips(f.point)).collect();
        assert_eq!(
            got[10..15],
            [
                (17113.0, 1629.0),
                (17188.0, 1528.0),
                (17190.0, 1525.0),
                (17173.0, 1547.0),
                (17191.0, 1524.0),
            ]
        );
        for k in 15..24 {
            assert_eq!(got[k], got[k - 2], "frame {}", k + 1);
        }
        assert_eq!(got[24..26], [(17267.0, 1437.0), (17348.0, 1455.0)]);
        let line = quads(&[((4400.0, 1500.0), (6800.0, 1500.0), (7600.0, 1500.0))]);
        let plan = GuidePlan::plan(&line, p(4400.0, 1500.0), p(7600.0, 1500.0)).expect("guided");
        let got: Vec<_> = frames(&plan, &qs)
            .iter()
            .map(|f| twips(f.point).0)
            .collect();
        assert_eq!(
            got[10..26],
            [
                5856.0, 5991.0, 6012.0, 6012.0, 6012.0, 6012.0, 6012.0, 6012.0, 6012.0, 6012.0,
                6012.0, 6012.0, 6012.0, 6012.0, 6125.0, 6257.0,
            ]
        );
    }

    #[test]
    fn the_way_is_cut_where_the_end_keyframe_sits() {
        // A Flash 8 probe built for this rule (`g6d`, from
        // `tools/oracle/fixtures/guide-probes/g6`): a quadratic travelled from
        // its start to a point in its middle over 40 frames. The way ends
        // there, and its last segment is measured from what remains of the
        // curve cut there: Flash 8's translations, twips.
        let g = quads(&[((8400.0, 5600.0), (8500.0, 3400.0), (11600.0, 5600.0))]);
        let end = p(10010.0, 4677.0);
        let plan = GuidePlan::plan(&g, p(8400.0, 5600.0), end).expect("guided");
        let qs: Vec<f64> = (1..40).map(|k| linear(k, 40)).collect();
        let got = frames(&plan, &qs);
        for (k, want) in [
            (1, (8403.0, 5542.0)),
            (10, (8497.0, 5042.0)),
            (20, (8851.0, 4591.0)),
            (30, (9441.0, 4514.0)),
            (39, (9956.0, 4655.0)),
        ] {
            assert_eq!(twips(got[k - 1].point), want, "frame {k}");
        }
        // Measured afresh, the cut curve is 62 twips longer than the whole
        // curve's measure between the same two points.
        let seg = g.segments[0];
        let t1 = Flat::new(&g.segments, MAX_STEPS).spot(end).t;
        assert_eq!(plan.way.segs, [cut(&seg, t1)]);
        let uncut = measure(&seg, 0.0) - measure(&seg, t1);
        assert!(
            (plan.way.total - uncut - 62.55).abs() < 0.01,
            "{}",
            plan.way.total - uncut
        );
        // Backwards along the curve: the segment is turned round.
        let back = GuidePlan::plan(&g, p(11600.0, 5600.0), p(8400.0, 5600.0)).expect("guided");
        assert_eq!(back.way.segs[0], g.segments[0].reversed());
        let turned = back.tau0 - degrees(g.segments[0].direction(1.0)) - 180.0;
        assert!(
            turned
                .rem_euclid(360.0)
                .min(360.0 - turned.rem_euclid(360.0))
                < 1e-9
        );
    }

    #[test]
    fn curves_orient_with_their_derivative() {
        // A quarter of a circle of radius 1000, approximated by one
        // quadratic. It is symmetric, so arc length would put the middle
        // frame at t = 0.5, (750, 250); the left Riemann sum is not, and the
        // instance lags there. Orient follows the derivative where it is.
        let g = quads(&[((0.0, 0.0), (1000.0, 0.0), (1000.0, 1000.0))]);
        let plan = GuidePlan::plan(&g, p(0.0, 0.0), p(1000.0, 1000.0)).expect("guided");
        assert!((plan.tau0 - 0.0).abs() < 1e-9 && (plan.tau1 - 90.0).abs() < 1e-9);
        let walker = fresh(&plan);
        let mid = walker.pose(1, |_| 0.5);
        let (_, t) = walker.walked.borrow().at;
        assert!(t < 0.49, "{t}");
        assert!(close(mid.point, g.segments[0].point(t)));
        assert!((mid.tau - degrees(g.segments[0].direction(t))).abs() < 1e-9);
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
        GuidePlan::plan_on(&mut walks, p(1000.0, 1000.0), p(0.0, 0.0)).expect("guided");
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
            let _ = at(&plan, 0.5);
        }
        // A curve whose control point is on its start: its speed is zero
        // at the first cell.
        let cusp = quads(&[((0.0, 0.0), (0.0, 0.0), (1000.0, 0.0))]);
        let plan = GuidePlan::plan(&cusp, p(0.0, 0.0), p(1000.0, 0.0)).expect("guided");
        let qs: Vec<f64> = (1..10).map(|k| linear(k, 10)).collect();
        assert!(
            frames(&plan, &qs)
                .iter()
                .all(|f| finite(f.point) && f.tau.is_finite())
        );
        // Start and end on one point.
        let g = quads(&[((0.0, 0.0), (500.0, 900.0), (1000.0, 0.0))]);
        let still = GuidePlan::plan(&g, p(1000.0, 0.0), p(1000.0, 0.0)).expect("guided");
        assert!(close(at(&still, 0.5).point, p(1000.0, 0.0)));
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
        // Many curves: flattened within the budget, a frame found by a
        // search through them.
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
        let qs: Vec<f64> = (1..400).map(|k| linear(k, 400)).collect();
        let got = frames(&plan, &qs);
        assert!(got.iter().all(|f| finite(f.point)));
        assert!(
            (got[199].point.x - 20000.0).abs() < 10.0,
            "{:?}",
            got[199].point
        );
    }
}
