//! Morph styles: which keyframe style lies under each contour, and how a
//! start style and an end style become one morph style.
//!
//! # The styles of a contour (our rule)
//!
//! The style indices of a `MorphSegment` index a table the XFL does not
//! hold, so styles are found from the geometry. Up to [`SAMPLES`] edges of
//! each side are taken at their middle and matched with the keyframe edges
//! within [`TOLERANCE`] twips:
//!
//! - every contour takes the stroke of the edges under it, when most of
//!   its length is stroked (Flash's fill contours select the line style
//!   too: their outline is stroked again);
//! - a fill contour takes the fill on its inside (the side its orientation
//!   puts inside), or the fill outside it when the inside has none (a
//!   hole).
//!
//! Votes are weighted by edge length. A contour Flash split from a keyframe
//! edge lies on it, so this finds the styles of every fixture morph.
//!
//! # Pairing (Flash 8, `shapetween-probes/styles`)
//!
//! - Solid colours interpolate RGBA.
//! - A missing style (a stroke at one end only) is width 0, transparent
//!   black.
//! - Caps, joins, miter limit and scaling come from the start stroke (from
//!   the end stroke when the start has none).
//! - Gradient records pair by index; the shorter list is padded with copies
//!   of its last record. Each end keeps its own matrix.
//! - Solid → gradient becomes a gradient whose start repeats the colour at
//!   the gradient's ratios, with the gradient's matrix.
//! - Linear → radial: the start type wins.
//!
//! Ours, not observed: gradient → solid mirrors solid → gradient; spread
//! and interpolation come from the start (the format stores them once); a
//! focal gradient keeps each end's focal point (0 for a plain radial end);
//! a bitmap fill pairs only with the same bitmap, anything else keeps one
//! style at both ends (reported by the caller).

use jazari_as2::Origin;
use jazari_xfl::model::{Edge, Pt, Shape};
use swf::{CharacterId, Color, FillStyle as SwfFill, Fixed8, Gradient, LineStyle, Twips};

use super::{Quad, edge_quads, quad_at};
use crate::context::Ctx;
use crate::shape;

/// Edges sampled per side of a contour.
const SAMPLES: usize = 16;

/// How far (twips) a sample may lie from a keyframe edge and still be on it.
const TOLERANCE: f64 = 4.0;

/// Pieces a keyframe quad is cut into for the search, at most.
const STEPS_PER_QUAD: usize = 8;

/// Most pieces a keyframe is cut into; larger keyframes are cut coarser.
const MAX_PIECES: usize = 1 << 18;

/// Grid cells per axis, at most.
const MAX_CELLS: usize = 128;

/// A piece whose box spans more cells than this is checked for every
/// sample instead of being entered in each cell.
const MAX_SPAN: usize = 64;

/// A style of a keyframe shape: the shape's position and the 1-based fill
/// or stroke index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct StyleRef {
    shape: usize,
    index: u32,
}

/// The styles found under one side of a contour.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Found {
    /// The fill (fill contours only).
    pub fill: Option<StyleRef>,
    /// The stroke.
    pub stroke: Option<StyleRef>,
}

/// The fill, fill and stroke selectors of an edge (1-based, 0 = none),
/// checked as the shape writer checks them, or `None` when it draws nothing.
pub(super) fn selectors(edge: &Edge, s: &Shape) -> Option<(u32, u32, u32)> {
    let ok = |v: u32, n: usize| {
        if usize::try_from(v).is_ok_and(|v| v <= n) {
            v
        } else {
            0
        }
    };
    let (mut f0, mut f1) = (ok(edge.fill0, s.fills.len()), ok(edge.fill1, s.fills.len()));
    let st = ok(edge.stroke, s.strokes.len());
    if f0 == f1 {
        (f0, f1) = (0, 0);
    }
    (f0 != 0 || f1 != 0 || st != 0).then_some((f0, f1, st))
}

/// A straight piece of a keyframe edge, with the edge's selectors.
#[derive(Debug, Clone, Copy)]
struct Piece {
    shape: usize,
    fill0: u32,
    fill1: u32,
    stroke: u32,
    from: Pt,
    to: Pt,
}

/// The keyframe shapes of one end of a morph: their converted styles and
/// their edges, indexed for the search.
pub(super) struct Keyframe {
    pieces: Vec<Piece>,
    grid: Grid,
    fills: Vec<Vec<SwfFill>>,
    lines: Vec<Vec<LineStyle>>,
    /// Characters the converted styles use (bitmaps).
    pub deps: Vec<CharacterId>,
}

impl Keyframe {
    /// Converts the styles of `shapes` (as the shape writer does) and
    /// indexes their drawn edges.
    pub(super) fn new(ctx: &mut Ctx<'_>, shapes: &[Shape], origin: &Origin) -> Self {
        let mut fills = Vec::with_capacity(shapes.len());
        let mut lines = Vec::with_capacity(shapes.len());
        let mut deps = Vec::new();
        for s in shapes {
            match shape::build_shape(ctx, &[s], origin) {
                Some(built) => {
                    fills.push(built.shape.styles.fill_styles);
                    lines.push(built.shape.styles.line_styles);
                    deps.extend(built.deps);
                }
                None => {
                    fills.push(Vec::new());
                    lines.push(Vec::new());
                }
            }
        }
        let quads: Vec<(usize, (u32, u32, u32), Quad)> = shapes
            .iter()
            .enumerate()
            .flat_map(|(i, s)| {
                s.edges
                    .iter()
                    .filter_map(move |e| Some((i, selectors(e, s)?, e)))
            })
            .flat_map(|(i, sel, e)| edge_quads(e).into_iter().map(move |q| (i, sel, q)))
            .collect();
        let steps = (MAX_PIECES / quads.len().max(1)).clamp(1, STEPS_PER_QUAD);
        let mut pieces = Vec::with_capacity(quads.len() * steps);
        for (shape, (fill0, fill1, stroke), q) in quads {
            let mut from = q[0];
            for k in 1..=steps {
                // Lines are cut too: harmless, and it keeps one code path.
                let to = quad_at(&q, k as f64 / steps as f64);
                pieces.push(Piece {
                    shape,
                    fill0,
                    fill1,
                    stroke,
                    from,
                    to,
                });
                from = to;
            }
        }
        let grid = Grid::new(&pieces);
        Self {
            pieces,
            grid,
            fills,
            lines,
            deps,
        }
    }

    /// A converted fill style.
    pub(super) fn fill(&self, r: StyleRef) -> Option<&SwfFill> {
        self.fills
            .get(r.shape)?
            .get(usize::try_from(r.index).ok()?.checked_sub(1)?)
    }

    /// A converted line style.
    pub(super) fn line(&self, r: StyleRef) -> Option<&LineStyle> {
        self.lines
            .get(r.shape)?
            .get(usize::try_from(r.index).ok()?.checked_sub(1)?)
    }

    /// The styles under one side of a contour (see the module docs).
    pub(super) fn styles_under(&self, quads: &[Quad], fill: bool) -> Found {
        let area = signed_area(quads);
        let mut fills: Vec<(StyleRef, f64)> = Vec::new();
        let mut strokes: Vec<(StyleRef, f64)> = Vec::new();
        let (mut stroked, mut unstroked) = (0.0, 0.0);
        for q in sample(quads) {
            let chord = Pt::new(q[2].x - q[0].x, q[2].y - q[0].y);
            let len = chord.x.hypot(chord.y);
            if len.is_nan() || len < 0.5 {
                continue;
            }
            let m = quad_at(q, 0.5);
            let mut best_stroke: Option<(f64, StyleRef)> = None;
            // (outside, distance, style): inside fills win, then nearer ones.
            let mut best_fill: Option<(bool, f64, StyleRef)> = None;
            for &i in self.grid.near(m) {
                let Some(p) = self.pieces.get(i as usize) else {
                    continue;
                };
                let d = distance_to_segment(m, p.from, p.to);
                if d.is_nan() || d > TOLERANCE {
                    continue;
                }
                if p.stroke != 0 && best_stroke.is_none_or(|(bd, _)| d < bd) {
                    best_stroke = Some((d, at(p.shape, p.stroke)));
                }
                if !fill {
                    continue;
                }
                let same = chord.x * (p.to.x - p.from.x) + chord.y * (p.to.y - p.from.y) >= 0.0;
                let (right, left) = if same {
                    (p.fill1, p.fill0)
                } else {
                    (p.fill0, p.fill1)
                };
                // Positive area in y-down space is clockwise on screen: the
                // inside is on the right of the direction of travel.
                let (inside, outside) = if area < 0.0 {
                    (left, right)
                } else {
                    (right, left)
                };
                let candidate = if inside != 0 {
                    Some((false, d, at(p.shape, inside)))
                } else if outside != 0 {
                    Some((true, d, at(p.shape, outside)))
                } else {
                    None
                };
                if let Some(c) = candidate
                    && best_fill.is_none_or(|b| (c.0, c.1) < (b.0, b.1))
                {
                    best_fill = Some(c);
                }
            }
            match best_stroke {
                Some((_, r)) => {
                    vote(&mut strokes, r, len);
                    stroked += len;
                }
                None => unstroked += len,
            }
            if let Some((_, _, r)) = best_fill {
                vote(&mut fills, r, len);
            }
        }
        Found {
            fill: winner(&fills),
            stroke: winner(&strokes).filter(|_| stroked >= unstroked),
        }
    }
}

fn at(shape: usize, index: u32) -> StyleRef {
    StyleRef { shape, index }
}

fn vote(votes: &mut Vec<(StyleRef, f64)>, r: StyleRef, weight: f64) {
    match votes.iter_mut().find(|(s, _)| *s == r) {
        Some((_, w)) => *w += weight,
        None => votes.push((r, weight)),
    }
}

/// The style with the most weight (the first on a tie).
fn winner(votes: &[(StyleRef, f64)]) -> Option<StyleRef> {
    let mut best: Option<(StyleRef, f64)> = None;
    for &(r, w) in votes {
        if best.is_none_or(|(_, bw)| w > bw) {
            best = Some((r, w));
        }
    }
    best.map(|(r, _)| r)
}

/// Up to [`SAMPLES`] quads spread over the list.
fn sample(quads: &[Quad]) -> impl Iterator<Item = &Quad> {
    let n = quads.len();
    let take = n.min(SAMPLES);
    (0..take).filter_map(move |i| quads.get(i * n / take.max(1)))
}

/// The signed area of a contour (twips², y down: positive is clockwise on
/// screen), through each quad's ends and middle.
pub(super) fn signed_area(quads: &[Quad]) -> f64 {
    let mut pts = Vec::with_capacity(quads.len() * 2);
    for q in quads {
        pts.push(q[0]);
        pts.push(quad_at(q, 0.5));
    }
    let n = pts.len();
    let mut sum = 0.0;
    for i in 0..n {
        let (p, q) = (pts[i], pts[(i + 1) % n]);
        sum += p.x * q.y - q.x * p.y;
    }
    sum / 2.0
}

/// The distance from `p` to the segment `a`-`b`.
fn distance_to_segment(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.x - (a.x + t * dx)).hypot(p.y - (a.y + t * dy))
}

/// A uniform grid over the pieces of a keyframe.
struct Grid {
    x0: f64,
    y0: f64,
    cell: f64,
    cols: usize,
    rows: usize,
    cells: Vec<Vec<u32>>,
    /// Pieces too large to enter in each cell: checked for every sample.
    big: Vec<u32>,
    /// An empty cell, for samples outside the grid.
    empty: Vec<u32>,
}

impl Grid {
    fn new(pieces: &[Piece]) -> Self {
        let mut lo = Pt::new(f64::INFINITY, f64::INFINITY);
        let mut hi = Pt::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in pieces {
            for q in [p.from, p.to] {
                lo = Pt::new(lo.x.min(q.x), lo.y.min(q.y));
                hi = Pt::new(hi.x.max(q.x), hi.y.max(q.y));
            }
        }
        if !(lo.x <= hi.x && lo.y <= hi.y) {
            return Self {
                x0: 0.0,
                y0: 0.0,
                cell: 1.0,
                cols: 0,
                rows: 0,
                cells: Vec::new(),
                big: Vec::new(),
                empty: Vec::new(),
            };
        }
        let n = ((pieces.len() as f64).sqrt() as usize).clamp(1, MAX_CELLS);
        let (x0, y0) = (lo.x - TOLERANCE, lo.y - TOLERANCE);
        let span = (hi.x - lo.x).max(hi.y - lo.y) + 2.0 * TOLERANCE;
        let cell = (span / n as f64).max(1.0);
        let count = |extent: f64| ((extent / cell).floor() as usize + 1).min(MAX_CELLS + 1);
        let cols = count(hi.x - lo.x + 2.0 * TOLERANCE);
        let rows = count(hi.y - lo.y + 2.0 * TOLERANCE);
        let mut grid = Self {
            x0,
            y0,
            cell,
            cols,
            rows,
            cells: vec![Vec::new(); cols * rows],
            big: Vec::new(),
            empty: Vec::new(),
        };
        for (i, p) in pieces.iter().enumerate() {
            let Ok(i) = u32::try_from(i) else { break };
            let (c0, r0) = grid.cell_of(Pt::new(
                p.from.x.min(p.to.x) - TOLERANCE,
                p.from.y.min(p.to.y) - TOLERANCE,
            ));
            let (c1, r1) = grid.cell_of(Pt::new(
                p.from.x.max(p.to.x) + TOLERANCE,
                p.from.y.max(p.to.y) + TOLERANCE,
            ));
            if (c1 - c0 + 1) * (r1 - r0 + 1) > MAX_SPAN {
                grid.big.push(i);
                continue;
            }
            for r in r0..=r1 {
                for c in c0..=c1 {
                    grid.cells[r * cols + c].push(i);
                }
            }
        }
        grid
    }

    /// The cell holding `p`, clamped to the grid.
    fn cell_of(&self, p: Pt) -> (usize, usize) {
        let clamp = |v: f64, n: usize| {
            if v > 0.0 {
                (v as usize).min(n.saturating_sub(1))
            } else {
                0
            }
        };
        (
            clamp((p.x - self.x0) / self.cell, self.cols),
            clamp((p.y - self.y0) / self.cell, self.rows),
        )
    }

    /// Pieces that may lie within [`TOLERANCE`] of `p`.
    fn near(&self, p: Pt) -> impl Iterator<Item = &u32> {
        let inside = p.x >= self.x0
            && p.y >= self.y0
            && p.x < self.x0 + self.cell * self.cols as f64
            && p.y < self.y0 + self.cell * self.rows as f64;
        let cell = if inside && self.cols > 0 && self.rows > 0 {
            let (c, r) = self.cell_of(p);
            self.cells.get(r * self.cols + c).unwrap_or(&self.empty)
        } else {
            &self.empty
        };
        cell.iter().chain(&self.big)
    }
}

/// Transparent black: the colour of a missing style.
const NONE: Color = Color {
    r: 0,
    g: 0,
    b: 0,
    a: 0,
};

/// The kind of a gradient fill.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Linear,
    Radial,
    Focal(Fixed8),
}

fn gradient_of(f: &SwfFill) -> Option<(Kind, &Gradient)> {
    match f {
        SwfFill::LinearGradient(g) => Some((Kind::Linear, g)),
        SwfFill::RadialGradient(g) => Some((Kind::Radial, g)),
        SwfFill::FocalGradient {
            gradient,
            focal_point,
        } => Some((Kind::Focal(*focal_point), gradient)),
        _ => None,
    }
}

/// A gradient of one colour, with the ratios and matrix of `like`.
fn solid_as(color: Color, like: &Gradient) -> Gradient {
    let mut g = like.clone();
    for r in &mut g.records {
        r.color = color;
    }
    g
}

/// Pairs a start fill with an end fill (`None` = missing) as Flash 8 does
/// (see the module docs). The flag is set when the pair could not be
/// expressed and one style was kept at both ends.
pub(super) fn fill_pair(a: Option<&SwfFill>, b: Option<&SwfFill>) -> (SwfFill, SwfFill, bool) {
    let none = SwfFill::Color(NONE);
    let a = a.unwrap_or(&none);
    let b = b.unwrap_or(&none);
    match (a, b) {
        (SwfFill::Color(_), SwfFill::Color(_)) => (a.clone(), b.clone(), false),
        (
            SwfFill::Bitmap {
                id,
                is_smoothed,
                is_repeating,
                ..
            },
            SwfFill::Bitmap {
                id: id2,
                is_smoothed: s2,
                is_repeating: r2,
                ..
            },
        ) if id == id2 && is_smoothed == s2 && is_repeating == r2 => (a.clone(), b.clone(), false),
        (SwfFill::Bitmap { .. }, _) | (_, SwfFill::Bitmap { .. }) => (a.clone(), a.clone(), true),
        _ => {
            let (ga, gb) = (gradient_of(a), gradient_of(b));
            let kind = match (ga, gb) {
                (Some((k, _)), _) | (None, Some((k, _))) => k,
                (None, None) => return (a.clone(), b.clone(), false),
            };
            let color = |f: &SwfFill| match f {
                SwfFill::Color(c) => *c,
                _ => NONE,
            };
            let (mut sa, mut sb) = match (ga, gb) {
                (Some((_, x)), Some((_, y))) => (x.clone(), y.clone()),
                (Some((_, x)), None) => (x.clone(), solid_as(color(b), x)),
                (None, Some((_, y))) => (solid_as(color(a), y), y.clone()),
                (None, None) => return (a.clone(), b.clone(), false),
            };
            let n = sa.records.len().max(sb.records.len());
            for g in [&mut sa, &mut sb] {
                if let Some(&last) = g.records.last() {
                    g.records.resize(n, last);
                }
            }
            // The format stores spread and interpolation once.
            sb.spread = sa.spread;
            sb.interpolation = sa.interpolation;
            let focal = |g: Option<(Kind, &Gradient)>| match g {
                Some((Kind::Focal(f), _)) => f,
                _ => Fixed8::ZERO,
            };
            let (fa, fb) = match kind {
                Kind::Focal(own) => (
                    if ga.is_some() { focal(ga) } else { own },
                    if gb.is_some() { focal(gb) } else { own },
                ),
                _ => (Fixed8::ZERO, Fixed8::ZERO),
            };
            let make = |g: Gradient, f: Fixed8| match kind {
                Kind::Linear => SwfFill::LinearGradient(g),
                Kind::Radial => SwfFill::RadialGradient(g),
                Kind::Focal(_) => SwfFill::FocalGradient {
                    gradient: g,
                    focal_point: f,
                },
            };
            (make(sa, fa), make(sb, fb), false)
        }
    }
}

/// Pairs a start stroke with an end stroke (`None` = missing). In version
/// 1 both ends are plain solid lines; in version 2 they share the start
/// stroke's caps, join and flags (see the module docs). The flag is that of
/// [`fill_pair`] for gradient or bitmap strokes.
pub(super) fn line_pair(
    a: Option<&LineStyle>,
    b: Option<&LineStyle>,
    v2: bool,
) -> (LineStyle, LineStyle, bool) {
    let width = |l: Option<&LineStyle>| l.map_or(Twips::ZERO, LineStyle::width);
    if !v2 {
        let color = |l: Option<&LineStyle>| match l.map(LineStyle::fill_style) {
            Some(SwfFill::Color(c)) => *c,
            _ => NONE,
        };
        return (
            LineStyle::new().with_width(width(a)).with_color(color(a)),
            LineStyle::new().with_width(width(b)).with_color(color(b)),
            false,
        );
    }
    let Some(t) = a.or(b) else {
        let placeholder = LineStyle::new().with_width(Twips::ZERO).with_color(NONE);
        return (placeholder.clone(), placeholder, false);
    };
    let base = LineStyle::new()
        .with_start_cap(t.start_cap())
        .with_end_cap(t.end_cap())
        .with_join_style(t.join_style())
        .with_allow_scale_x(t.allow_scale_x())
        .with_allow_scale_y(t.allow_scale_y())
        .with_is_pixel_hinted(t.is_pixel_hinted())
        .with_allow_close(t.allow_close());
    let (fa, fb, approx) = fill_pair(a.map(LineStyle::fill_style), b.map(LineStyle::fill_style));
    (
        base.clone().with_width(width(a)).with_fill_style(fa),
        base.with_width(width(b)).with_fill_style(fb),
        approx,
    )
}
