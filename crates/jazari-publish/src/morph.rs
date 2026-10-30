//! Shape tweens: one DefineMorphShape or DefineMorphShape2 per tween span,
//! as Flash 8 publishes them.
//!
//! The timeline code calls [`define_morph`] for a keyframe whose tween is
//! [`Tween::Shape`](jazari_xfl::model::Tween) when the next keyframe starts
//! where it ends, and places the result on every frame of the span with
//! the ratio of [`Morph::ratio`].
//!
//! # What Flash 8 does (and this module reproduces)
//!
//! Every rule below was read off the SWFs of the `shapetweens` fixture and
//! the `shapetween-probes` (`tests/fixtures/MANIFEST.md`, "How Flash 8
//! publishes shape tweens"):
//!
//! - **One morph per span.** The start shape is the tween keyframe's, the
//!   end shape the next keyframe's, both in the timeline's coordinates
//!   (drawing objects baked). The morph is placed with the identity matrix
//!   (or a flattened graphic's matrix).
//! - **Geometry from the XFL `<MorphShape>`**, edge pair for edge pair.
//!   Flash 8 recomputes its correspondence from the keyframes, and the
//!   authoring tool stores that same correspondence: all 38 morphs of the
//!   fixtures equal it. Each `MorphSegment` starts with a StyleChange (both
//!   sides move on the first; later a side moves only when its pen is
//!   elsewhere; the end records hold moveTo only), and each `MorphCurves`
//!   is one edge pair. A side is a straight edge when its control point
//!   lies within 2 twips of the chord's midpoint on both axes (534 straight
//!   sides were within 2 twips, 180 curved ones 3 or more away), otherwise
//!   a curve; `isLine` is not used.
//! - **Selectors.** Only `fill0` (a morph fill) and `line` are written, and
//!   only when they change, so a fill contour that follows a stroke contour
//!   keeps the stroke and the outline is drawn twice, as in Flash 8.
//! - **Styles** come from the keyframe edges under each contour
//!   ([`styles`]), never from the segment's own style indices (JPEXS and
//!   Animate number those differently). The morph fills and lines are the
//!   distinct (start, end) pairs in segment order.
//! - **Tag version.** DefineMorphShape when no keyframe edge under the
//!   morph is stroked: then one placeholder line style (width 0,
//!   transparent black at both ends) is selected by every contour, and the
//!   bounds are the edge bounds. DefineMorphShape2 otherwise, with the edge
//!   bounds, the bounds grown by half the stroke width at each end, and the
//!   scaling-strokes flag.
//! - **Ratio**: the motion tween's progress ([`crate::tween::shape_ratio`]).
//!
//! # Without usable stored data
//!
//! When a keyframe has no `<MorphShape>`, or one that does not cover the
//! keyframe shapes (it was stored for other keyframes), [`matching`]
//! computes our own correspondence and a diagnostic says the in-between
//! shapes will differ from Flash's. A tween whose keyframes hold anything
//! but shapes, or an empty keyframe, is published as its keyframes only,
//! with a warning, as is a morph that cannot be encoded.

mod matching;
mod styles;

#[cfg(test)]
mod tests;

use jazari_as2::Origin;
use jazari_xfl::model::{
    Element, FillStyle, Matrix, MorphSegment, MorphShape, MotionTween, PathCmd, Pt, Shape,
    ShapeTween,
};
use swf::{
    CharacterId, DefineMorphShape, DefineMorphShapeFlag, FillStyle as SwfFill, LineStyle,
    MorphShape as SwfMorph, Point, PointDelta, Rectangle, ShapeRecord, StyleChangeData, Tag, Twips,
};

use crate::context::{CharKind, Ctx};
use crate::shape::MAX_EDGE_DELTA;
use crate::{group, tags, tween, units};

use styles::Keyframe;

/// Most edge records one side of a morph may hold; more (hostile data, or
/// edges split to fit the record format) is refused.
const MAX_EDGES: usize = 65_536;

/// A side is straight when its control point lies this close (twips, on
/// both axes) to the chord's midpoint.
const STRAIGHT_TOLERANCE: f64 = 2.0;

/// The stored correspondence must have the keyframes' extents within this
/// (twips) on every side, or it is taken as stale.
const STALE_TOLERANCE: f64 = 2.0;

/// A quadratic edge: start, control and end point (twips). A straight edge
/// has its control point on the chord.
pub(crate) type Quad = [Pt; 3];

/// A published shape tween: its morph character and the ease of its ratio.
#[derive(Debug, Clone, PartialEq)]
pub struct Morph {
    /// The DefineMorphShape(2) character.
    pub char: CharacterId,
    /// The tween's `ease` and `custom_ease`, as a motion tween's (see
    /// [`tween::shape_ratio`]).
    pub timing: MotionTween,
}

impl Morph {
    /// The ratio `step` frames after the tween's keyframe, the next keyframe
    /// being `steps` frames after it.
    pub fn ratio(&self, step: u32, steps: u32) -> u16 {
        tween::shape_ratio(&self.timing, step, steps)
    }
}

/// Defines the morph of a shape tween from the keyframe elements `start`
/// to the next keyframe's `end`. Returns `None` after a warning at `origin`
/// when the tween cannot become a morph; the caller then shows the
/// keyframes only.
pub fn define_morph(
    ctx: &mut Ctx<'_>,
    tween: &ShapeTween,
    start: &[Element],
    end: &[Element],
    origin: &Origin,
) -> Option<Morph> {
    let keyframes_only = |ctx: &mut Ctx<'_>, why: String| {
        ctx.warn(
            origin.clone(),
            format!("this shape tween is published as its keyframes only: {why}"),
        );
        None
    };
    let a = match keyframe_shapes(ctx, start, origin) {
        Ok(s) => s,
        Err(why) => return keyframes_only(ctx, format!("the start keyframe {why}")),
    };
    let b = match keyframe_shapes(ctx, end, origin) {
        Ok(s) => s,
        Err(why) => return keyframes_only(ctx, format!("the end keyframe {why}")),
    };
    let segments = match correspondence(ctx, tween.morph.as_ref(), &a, &b, origin) {
        Ok(s) => s,
        Err(why) => return keyframes_only(ctx, why),
    };
    let (tag, deps) = match build(ctx, &segments, &a, &b, origin) {
        Ok(built) => built,
        Err(why) => return keyframes_only(ctx, why),
    };
    let mut raw = match tags::encode(&Tag::DefineMorphShape(Box::new(tag))) {
        Ok(raw) => raw,
        Err(e) => return keyframes_only(ctx, format!("the morph cannot be written ({e})")),
    };
    let id = ctx.reserve_id(origin)?;
    raw.set_leading_id(id);
    ctx.set_definition(id, CharKind::Other, vec![raw], deps);
    Some(Morph {
        char: id,
        timing: MotionTween {
            ease: tween.ease,
            custom_ease: tween.custom_ease.clone(),
            ..MotionTween::default()
        },
    })
}

/// The shapes of a keyframe in the timeline's twips, transforms baked, or
/// why the keyframe cannot be tweened.
fn keyframe_shapes(
    ctx: &mut Ctx<'_>,
    elements: &[Element],
    origin: &Origin,
) -> Result<Vec<Shape>, String> {
    if let Some(other) = elements.iter().find(|e| !matches!(e, Element::Shape(_))) {
        return Err(format!(
            "holds {}, and a shape tween needs shapes only",
            describe(other)
        ));
    }
    let mut shapes = Vec::with_capacity(elements.len());
    for el in group::flatten(ctx, elements, origin) {
        let Element::Shape(mut s) = el else { continue };
        if !s.matrix.is_finite() {
            return Err("holds a shape whose matrix cannot be used".to_owned());
        }
        if s.matrix != Matrix::IDENTITY && !group::bake_shape(&mut s) {
            // Strokes that cannot keep an uneven scale keep their width.
            bake_geometry(&mut s);
        }
        shapes.push(s);
    }
    if keyframe_extent(&shapes).is_none() {
        return Err("has nothing to draw".to_owned());
    }
    Ok(shapes)
}

/// Moves a shape's matrix into its edges and fill matrices (not its stroke
/// widths) and sets it to the identity.
fn bake_geometry(s: &mut Shape) {
    let m = s.matrix;
    let tw = Matrix {
        tx: m.tx * 20.0,
        ty: m.ty * 20.0,
        ..m
    };
    for edge in &mut s.edges {
        for cmd in &mut edge.path {
            match cmd {
                PathCmd::MoveTo(p) | PathCmd::LineTo(p) => *p = tw.transform_point(*p),
                PathCmd::QuadTo(c, p) => {
                    *c = tw.transform_point(*c);
                    *p = tw.transform_point(*p);
                }
            }
        }
    }
    let fills = s
        .fills
        .iter_mut()
        .chain(s.strokes.iter_mut().map(|st| &mut st.fill));
    for fill in fills {
        match fill {
            FillStyle::Linear(g) | FillStyle::Radial(g) => g.matrix = m.multiply(&g.matrix),
            FillStyle::Bitmap(b) => b.matrix = m.multiply(&b.matrix),
            FillStyle::Solid(_) => {}
        }
    }
    s.matrix = Matrix::IDENTITY;
}

/// What an element that stops a shape tween is, for messages.
fn describe(el: &Element) -> &'static str {
    match el {
        Element::Shape(_) => "a shape",
        Element::Group(_) => "a group",
        Element::Instance(_) => "a symbol instance",
        Element::Bitmap(_) => "a bitmap",
        Element::Text(_) => "a text",
        Element::Unsupported { .. } => "an unsupported element",
    }
}

/// The contours of the morph: the stored ones when they fit the keyframes,
/// otherwise our own (with a diagnostic). `Err` when ours would be too
/// large.
fn correspondence(
    ctx: &mut Ctx<'_>,
    stored: Option<&MorphShape>,
    a: &[Shape],
    b: &[Shape],
    origin: &Origin,
) -> Result<Vec<MorphSegment>, String> {
    match stored {
        Some(m) if fits(m, a, b) => Ok(m.segments.clone()),
        Some(m) => {
            ctx.warn(
                origin.clone(),
                "the stored shape tween data does not match the keyframes; the in-between shapes are computed by Al-Jazari and will not equal Flash's",
            );
            matching::correspond(a, b, &m.hints)
        }
        None => {
            ctx.warn(
                origin.clone(),
                "this shape tween has no stored correspondence (<MorphShape>); the in-between shapes are computed by Al-Jazari and will not equal Flash's",
            );
            matching::correspond(a, b, &[])
        }
    }
}

/// An axis-aligned box `[x_min, y_min, x_max, y_max]` in twips.
type Extent = [f64; 4];

fn grow(e: &mut Option<Extent>, lo: Pt, hi: Pt) {
    let r = e.get_or_insert([lo.x, lo.y, hi.x, hi.y]);
    r[0] = r[0].min(lo.x);
    r[1] = r[1].min(lo.y);
    r[2] = r[2].max(hi.x);
    r[3] = r[3].max(hi.y);
}

/// Whether the stored correspondence covers the keyframes: the extents of
/// its start and end sides (curve extrema included) equal those of the
/// keyframes' drawn edges within [`STALE_TOLERANCE`]. True for every morph
/// of the fixtures and of a private Animate CC sample.
fn fits(m: &MorphShape, a: &[Shape], b: &[Shape]) -> bool {
    let close = |k: Option<Extent>, s: Option<Extent>| match (k, s) {
        (Some(k), Some(s)) => k
            .iter()
            .zip(&s)
            .all(|(x, y)| (x - y).abs() <= STALE_TOLERANCE),
        _ => false,
    };
    let (sa, sb) = morph_extents(m);
    close(keyframe_extent(a), sa) && close(keyframe_extent(b), sb)
}

/// The extents of the start and end sides of a stored correspondence.
fn morph_extents(m: &MorphShape) -> (Option<Extent>, Option<Extent>) {
    let (mut ea, mut eb) = (None, None);
    for seg in &m.segments {
        let (mut pa, mut pb) = (seg.start_a, seg.start_b);
        for c in &seg.curves {
            let (lo, hi) = quad_extent([pa, c.control_a, c.anchor_a]);
            grow(&mut ea, lo, hi);
            let (lo, hi) = quad_extent([pb, c.control_b, c.anchor_b]);
            grow(&mut eb, lo, hi);
            (pa, pb) = (c.anchor_a, c.anchor_b);
        }
    }
    (ea, eb)
}

/// The extent of the drawn edges of some shapes (curve extrema included),
/// or `None` when nothing is drawn.
fn keyframe_extent(shapes: &[Shape]) -> Option<Extent> {
    let mut e = None;
    for s in shapes {
        for edge in &s.edges {
            if styles::selectors(edge, s).is_none() {
                continue;
            }
            for q in edge_quads(edge) {
                let (lo, hi) = quad_extent(q);
                grow(&mut e, lo, hi);
            }
        }
    }
    e
}

/// The drawn segments of an edge as quads (a line has its control point at
/// its midpoint). Non-finite points are skipped.
pub(crate) fn edge_quads(edge: &jazari_xfl::model::Edge) -> Vec<Quad> {
    let ok = |p: &Pt| p.x.is_finite() && p.y.is_finite();
    let mut out = Vec::new();
    let mut pen = Pt::ORIGIN;
    for cmd in &edge.path {
        match *cmd {
            PathCmd::MoveTo(p) => pen = p,
            PathCmd::LineTo(p) => {
                if ok(&pen) && ok(&p) {
                    out.push([pen, mid(pen, p), p]);
                }
                pen = p;
            }
            PathCmd::QuadTo(c, p) => {
                if ok(&pen) && ok(&c) && ok(&p) {
                    out.push([pen, c, p]);
                }
                pen = p;
            }
        }
    }
    out
}

/// The midpoint of two points.
pub(crate) fn mid(a: Pt, b: Pt) -> Pt {
    Pt::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
}

/// The point of a quad at parameter `t`.
pub(crate) fn quad_at(q: &Quad, t: f64) -> Pt {
    let u = 1.0 - t;
    Pt::new(
        u * u * q[0].x + 2.0 * u * t * q[1].x + t * t * q[2].x,
        u * u * q[0].y + 2.0 * u * t * q[1].y + t * t * q[2].y,
    )
}

/// The bounding box of a quadratic Bézier, extrema included.
pub(crate) fn quad_extent(q: Quad) -> (Pt, Pt) {
    let axis = |a: f64, b: f64, c: f64| -> (f64, f64) {
        let (mut lo, mut hi) = (a.min(c), a.max(c));
        let den = a - 2.0 * b + c;
        if den != 0.0 {
            let t = (a - b) / den;
            if t > 0.0 && t < 1.0 {
                let v = (1.0 - t) * (1.0 - t) * a + 2.0 * (1.0 - t) * t * b + t * t * c;
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
        (lo, hi)
    };
    let (x0, x1) = axis(q[0].x, q[1].x, q[2].x);
    let (y0, y1) = axis(q[0].y, q[1].y, q[2].y);
    (Pt::new(x0, y0), Pt::new(x1, y1))
}

/// The selectors of one contour: a 1-based morph fill (0 for a stroke
/// contour) and a 1-based morph line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Sel {
    fill0: u32,
    line: u32,
}

/// Builds the DefineMorphShape(2) (with id 0) and the characters its fills
/// use, or says why it cannot be built.
fn build(
    ctx: &mut Ctx<'_>,
    segments: &[MorphSegment],
    a: &[Shape],
    b: &[Shape],
    origin: &Origin,
) -> Result<(DefineMorphShape, Vec<CharacterId>), String> {
    let segs: Vec<&MorphSegment> = segments.iter().filter(|s| !s.curves.is_empty()).collect();
    if segs.is_empty() {
        return Err("its shape tween data has no edges".to_owned());
    }
    let in_range = |p: &Pt| p.x.abs() <= units::MAX_TWIPS && p.y.abs() <= units::MAX_TWIPS;
    let mut all_points = segs.iter().flat_map(|s| {
        [s.start_a, s.start_b].into_iter().chain(
            s.curves
                .iter()
                .flat_map(|c| [c.control_a, c.anchor_a, c.control_b, c.anchor_b]),
        )
    });
    if !all_points.all(|p| in_range(&p)) {
        return Err("its shape tween data lies outside the SWF coordinate range".to_owned());
    }

    let ka = Keyframe::new(ctx, a, origin);
    let kb = Keyframe::new(ctx, b, origin);
    // The styles under each contour, at both ends.
    let found: Vec<_> = segs
        .iter()
        .map(|s| {
            let (qa, qb) = sides(s);
            (
                ka.styles_under(&qa, s.is_fill()),
                kb.styles_under(&qb, s.is_fill()),
            )
        })
        .collect();
    let v2 = found
        .iter()
        .any(|(sa, sb)| sa.stroke.is_some() || sb.stroke.is_some());

    let mut fills: Vec<(SwfFill, SwfFill)> = Vec::new();
    let mut lines: Vec<(LineStyle, LineStyle)> = Vec::new();
    let mut approximated = false;
    let mut sels = Vec::with_capacity(segs.len());
    for (seg, (sa, sb)) in segs.iter().zip(&found) {
        let fill0 = if seg.is_fill() {
            let (fs, fe, approx) = styles::fill_pair(
                sa.fill.and_then(|r| ka.fill(r)),
                sb.fill.and_then(|r| kb.fill(r)),
            );
            approximated |= approx;
            index_of(&mut fills, (fs, fe))
        } else {
            0
        };
        let (ls, le, approx) = styles::line_pair(
            sa.stroke.and_then(|r| ka.line(r)),
            sb.stroke.and_then(|r| kb.line(r)),
            v2,
        );
        approximated |= approx;
        let line = index_of(&mut lines, (ls, le));
        sels.push(Sel { fill0, line });
    }
    if approximated {
        ctx.warn(
            origin.clone(),
            "a shape tween between a bitmap fill and another fill keeps one of them at both ends",
        );
    }

    let half_a: Vec<f64> = lines
        .iter()
        .map(|l| f64::from(l.0.width().get()) / 2.0)
        .collect();
    let half_b: Vec<f64> = lines
        .iter()
        .map(|l| f64::from(l.1.width().get()) / 2.0)
        .collect();
    let mut start = SideWriter::new(&half_a);
    let mut end = SideWriter::new(&half_b);
    let mut state = Sel::default();
    for (i, (seg, sel)) in segs.iter().zip(&sels).enumerate() {
        let (a0, b0) = (round_pt(seg.start_a), round_pt(seg.start_b));
        let fill0 = (sel.fill0 != state.fill0).then_some(sel.fill0);
        let line = (sel.line != state.line).then_some(sel.line);
        let move_b = i == 0 || end.pen != b0;
        // An end moveTo needs a StyleChange on the start side to pair with
        // (players pair StyleChanges of both sides).
        let move_a = i == 0 || start.pen != a0 || (move_b && fill0.is_none() && line.is_none());
        if move_a || fill0.is_some() || line.is_some() {
            start.style_change(move_a.then_some(a0), fill0, line);
        }
        if move_b {
            end.style_change(Some(b0), None, None);
        }
        state = *sel;
        for c in &seg.curves {
            let qa = [start.pen_pt(), round_f(c.control_a), round_f(c.anchor_a)];
            let qb = [end.pen_pt(), round_f(c.control_b), round_f(c.anchor_b)];
            let (sa, sb) = (is_straight(&qa), is_straight(&qb));
            emit_pair(&mut start, &mut end, qa, sa, qb, sb, sel.line, 0)?;
        }
    }

    let flags = if v2 {
        let mut f = DefineMorphShapeFlag::empty();
        for (l, _) in &lines {
            if l.allow_scale_x() && l.allow_scale_y() {
                f |= DefineMorphShapeFlag::HAS_SCALING_STROKES;
            } else {
                f |= DefineMorphShapeFlag::HAS_NON_SCALING_STROKES;
            }
        }
        f
    } else {
        // What the reader synthesizes for version 1.
        DefineMorphShapeFlag::HAS_NON_SCALING_STROKES
    };
    let (fills_a, fills_b): (Vec<SwfFill>, Vec<SwfFill>) = fills.into_iter().unzip();
    let (lines_a, lines_b): (Vec<LineStyle>, Vec<LineStyle>) = lines.into_iter().unzip();
    let mut deps = ka.deps;
    deps.extend(kb.deps);
    deps.sort_unstable();
    deps.dedup();
    let tag = DefineMorphShape {
        version: if v2 { 2 } else { 1 },
        id: 0,
        flags,
        start: start.finish(fills_a, lines_a, v2),
        end: end.finish(fills_b, lines_b, v2),
    };
    Ok((tag, deps))
}

/// The start and end sides of a contour as quads.
pub(crate) fn sides(seg: &MorphSegment) -> (Vec<Quad>, Vec<Quad>) {
    let (mut pa, mut pb) = (seg.start_a, seg.start_b);
    let mut qa = Vec::with_capacity(seg.curves.len());
    let mut qb = Vec::with_capacity(seg.curves.len());
    for c in &seg.curves {
        qa.push([pa, c.control_a, c.anchor_a]);
        qb.push([pb, c.control_b, c.anchor_b]);
        (pa, pb) = (c.anchor_a, c.anchor_b);
    }
    (qa, qb)
}

/// The 1-based position of `item` in `list`, appended when new.
fn index_of<T: PartialEq>(list: &mut Vec<T>, item: T) -> u32 {
    let i = match list.iter().position(|x| *x == item) {
        Some(i) => i,
        None => {
            list.push(item);
            list.len() - 1
        }
    };
    u32::try_from(i + 1).unwrap_or(u32::MAX)
}

/// Whether a side is written as a straight edge (see the module docs).
fn is_straight(q: &Quad) -> bool {
    let m = mid(q[0], q[2]);
    (q[1].x - m.x).abs() <= STRAIGHT_TOLERANCE && (q[1].y - m.y).abs() <= STRAIGHT_TOLERANCE
}

fn round_pt(p: Pt) -> (i32, i32) {
    (
        units::round_clamped(p.x, units::MAX_TWIPS),
        units::round_clamped(p.y, units::MAX_TWIPS),
    )
}

fn round_f(p: Pt) -> Pt {
    let (x, y) = round_pt(p);
    Pt::new(f64::from(x), f64::from(y))
}

/// Writes one edge pair, splitting both sides in half (recursively) while a
/// delta does not fit the edge record format.
#[allow(clippy::too_many_arguments)]
fn emit_pair(
    start: &mut SideWriter<'_>,
    end: &mut SideWriter<'_>,
    qa: Quad,
    straight_a: bool,
    qb: Quad,
    straight_b: bool,
    line: u32,
    depth: u32,
) -> Result<(), String> {
    if (!start.fits(&qa, straight_a) || !end.fits(&qb, straight_b)) && depth < 32 {
        let (a1, a2) = split(&qa);
        let (b1, b2) = split(&qb);
        emit_pair(start, end, a1, straight_a, b1, straight_b, line, depth + 1)?;
        return emit_pair(start, end, a2, straight_a, b2, straight_b, line, depth + 1);
    }
    start.edge(&qa, straight_a, line);
    end.edge(&qb, straight_b, line);
    if start.records.len() > MAX_EDGES || end.records.len() > MAX_EDGES {
        return Err(format!("the morph needs more than {MAX_EDGES} edges"));
    }
    Ok(())
}

/// Splits a quad at t = 0.5 (de Casteljau).
pub(crate) fn split(q: &Quad) -> (Quad, Quad) {
    let m1 = mid(q[0], q[1]);
    let m2 = mid(q[1], q[2]);
    let m = mid(m1, m2);
    ([q[0], m1, m], [m, m2, q[2]])
}

/// The records and bounds of one side of a morph.
struct SideWriter<'h> {
    records: Vec<ShapeRecord>,
    /// The pen, in whole twips.
    pen: (i32, i32),
    edge_bounds: Option<Extent>,
    shape_bounds: Option<Extent>,
    /// Half stroke widths (twips) at this end, by 1-based morph line.
    half_widths: &'h [f64],
}

impl<'h> SideWriter<'h> {
    fn new(half_widths: &'h [f64]) -> Self {
        Self {
            records: Vec::new(),
            pen: (0, 0),
            edge_bounds: None,
            shape_bounds: None,
            half_widths,
        }
    }

    fn pen_pt(&self) -> Pt {
        Pt::new(f64::from(self.pen.0), f64::from(self.pen.1))
    }

    fn style_change(&mut self, move_to: Option<(i32, i32)>, fill0: Option<u32>, line: Option<u32>) {
        if let Some(m) = move_to {
            self.pen = m;
        }
        self.records
            .push(ShapeRecord::StyleChange(Box::new(StyleChangeData {
                move_to: move_to.map(|(x, y)| Point::new(Twips::new(x), Twips::new(y))),
                fill_style_0: fill0,
                fill_style_1: None,
                line_style: line,
                new_styles: None,
            })));
    }

    /// The deltas an edge from the pen would need, in twips.
    fn deltas(&self, q: &Quad, straight: bool) -> [i64; 4] {
        let (x0, y0) = (i64::from(self.pen.0), i64::from(self.pen.1));
        let (cx, cy) = round_pt(q[1]);
        let (px, py) = round_pt(q[2]);
        let (cx, cy, px, py) = (i64::from(cx), i64::from(cy), i64::from(px), i64::from(py));
        if straight {
            [px - x0, py - y0, 0, 0]
        } else {
            [cx - x0, cy - y0, px - cx, py - cy]
        }
    }

    fn fits(&self, q: &Quad, straight: bool) -> bool {
        let limit = i64::from(MAX_EDGE_DELTA);
        self.deltas(q, straight).iter().all(|d| d.abs() <= limit)
    }

    /// Writes an edge from the pen (zero-length edges too: both sides must
    /// keep the same number of records).
    fn edge(&mut self, q: &Quad, straight: bool, line: u32) {
        let clamp = |v: i64| i32::try_from(v).unwrap_or(if v < 0 { i32::MIN } else { i32::MAX });
        let tw = |v: i64| Twips::new(clamp(v));
        let d = self.deltas(q, straight);
        let p0 = self.pen_pt();
        let end = round_pt(q[2]);
        let box_ = if straight {
            self.records.push(ShapeRecord::StraightEdge {
                delta: PointDelta::new(tw(d[0]), tw(d[1])),
            });
            let p1 = Pt::new(f64::from(end.0), f64::from(end.1));
            (
                Pt::new(p0.x.min(p1.x), p0.y.min(p1.y)),
                Pt::new(p0.x.max(p1.x), p0.y.max(p1.y)),
            )
        } else {
            self.records.push(ShapeRecord::CurvedEdge {
                control_delta: PointDelta::new(tw(d[0]), tw(d[1])),
                anchor_delta: PointDelta::new(tw(d[2]), tw(d[3])),
            });
            quad_extent([p0, round_f(q[1]), round_f(q[2])])
        };
        self.pen = end;
        grow(&mut self.edge_bounds, box_.0, box_.1);
        let half = usize::try_from(line)
            .ok()
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| self.half_widths.get(i))
            .copied()
            .unwrap_or(0.0);
        grow(
            &mut self.shape_bounds,
            Pt::new(box_.0.x - half, box_.0.y - half),
            Pt::new(box_.1.x + half, box_.1.y + half),
        );
    }

    fn finish(self, fill_styles: Vec<SwfFill>, line_styles: Vec<LineStyle>, v2: bool) -> SwfMorph {
        let rect = |e: Option<Extent>| {
            let e = e.unwrap_or([0.0; 4]);
            Rectangle {
                x_min: units::twips(e[0].floor()),
                y_min: units::twips(e[1].floor()),
                x_max: units::twips(e[2].ceil()),
                y_max: units::twips(e[3].ceil()),
            }
        };
        let edge_bounds = rect(self.edge_bounds);
        SwfMorph {
            // Version 1 has no separate edge bounds: the bounds are the edge
            // bounds, and the reader repeats them.
            shape_bounds: if v2 {
                rect(self.shape_bounds)
            } else {
                edge_bounds
            },
            edge_bounds,
            fill_styles,
            line_styles,
            shape: self.records,
        }
    }
}
