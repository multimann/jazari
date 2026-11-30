//! A blank document and the shapes the editor's drawing tools make.
//!
//! Every builder makes one drawing object (`isDrawingObject`): a [`Shape`]
//! with the identity matrix and one [`Edge`] whose path is in **whole
//! twips**. Closed outlines (rectangles and ovals) run clockwise on the
//! y-down stage and end exactly where they start, so their inside lies on
//! the right of the direction of travel: the fill is `fill1 = 1` and the
//! stroke, if any, `stroke = 1`. Nothing is merged with other shapes.
//!
//! Builders take stage pixels, clamp them to ±[`MAX_COORD`] and round them
//! to twips. They return `None` when nothing would be visible: no stroke and
//! no fill, a side shorter than one twip, or fewer than two distinct points.

use super::{
    Document, Edge, FillStyle, Frame, Layer, PathCmd, Pt, Rect, Rgba, Shape, StrokeStyle, Timeline,
};

/// The largest coordinate, in pixels, the builders accept; larger values
/// are clamped. In twips it stays below 2²³, the range the XFL writer can
/// store.
pub const MAX_COORD: f64 = 400_000.0;

/// The widest stroke, in pixels, the builders make (Flash 8's limit).
pub const MAX_STROKE_WEIGHT: f64 = 200.0;

/// The colour of the first layer of a new document (Flash's first layer
/// outline colour).
const FIRST_LAYER_COLOR: Rgba = Rgba::opaque(0x4F, 0x80, 0xFF);

/// `cos(22.5°)`: an oval's control points lie this much farther out than
/// the ellipse, so each eighth of it touches the true ellipse at its ends.
const COS_22_5: f64 = 0.923_879_532_511_286_7;

impl Document {
    /// A new, empty document as Flash 8 creates it: a white 550 × 400 px
    /// stage at 12 fps, with "Scene 1" holding "Layer 1" and one blank
    /// keyframe. It was not read from anywhere
    /// ([`super::ContainerKind::InMemory`]).
    pub fn blank() -> Document {
        let mut scene = Timeline::new("Scene 1");
        scene.layers.push(Layer {
            name: "Layer 1".to_owned(),
            color: FIRST_LAYER_COLOR,
            frames: vec![Frame::default()],
            ..Layer::default()
        });
        Document {
            frame_rate: 12.0,
            background: Rgba::WHITE,
            xfl_version: "2.0".to_owned(),
            scenes: vec![scene],
            ..Document::default()
        }
    }
}

/// The stroke and fill the drawing tools use.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawStyle {
    /// Stroke colour, or `None` for no stroke.
    pub stroke: Option<Rgba>,
    /// Stroke weight in pixels (clamped to 0..=[`MAX_STROKE_WEIGHT`]; a
    /// weight that is not positive draws no stroke).
    pub weight: f64,
    /// Fill colour, or `None` for no fill. Lines and pencil strokes ignore
    /// it.
    pub fill: Option<Rgba>,
}

impl Default for DrawStyle {
    /// Flash's default: a 1 px black stroke and a white fill.
    fn default() -> Self {
        Self {
            stroke: Some(Rgba::BLACK),
            weight: 1.0,
            fill: Some(Rgba::WHITE),
        }
    }
}

impl DrawStyle {
    /// The stroke style, or `None` when no stroke is drawn.
    fn stroke_style(&self) -> Option<StrokeStyle> {
        let color = self.stroke?;
        if !(self.weight.is_finite() && self.weight > 0.0) {
            return None;
        }
        Some(StrokeStyle {
            weight: self.weight.min(MAX_STROKE_WEIGHT),
            fill: FillStyle::Solid(color),
            ..StrokeStyle::default()
        })
    }
}

/// Pixels to whole twips, clamped; `None` for a value that is not finite.
fn twips(px: f64) -> Option<f64> {
    px.is_finite()
        .then(|| (px.clamp(-MAX_COORD, MAX_COORD) * 20.0).round())
}

/// A point in pixels to a point in whole twips.
fn twip_point(p: Pt) -> Option<Pt> {
    Some(Pt::new(twips(p.x)?, twips(p.y)?))
}

/// One drawing object with one edge.
fn drawing_object(path: Vec<PathCmd>, fill: Option<Rgba>, stroke: Option<StrokeStyle>) -> Shape {
    let edge = Edge {
        fill0: 0,
        fill1: u32::from(fill.is_some()),
        stroke: u32::from(stroke.is_some()),
        path,
    };
    Shape {
        fills: fill.map(FillStyle::Solid).into_iter().collect(),
        strokes: stroke.into_iter().collect(),
        edges: vec![edge],
        is_drawing_object: true,
        ..Shape::default()
    }
}

/// The edges of `r` in whole twips, normalised (left ≤ right, top ≤ bottom),
/// or `None` when a side is shorter than one twip.
fn twip_rect(r: Rect) -> Option<(f64, f64, f64, f64)> {
    let (x0, x1) = (twips(r.left)?, twips(r.right)?);
    let (y0, y1) = (twips(r.top)?, twips(r.bottom)?);
    let (l, rt) = (x0.min(x1), x0.max(x1));
    let (t, b) = (y0.min(y1), y0.max(y1));
    (rt - l >= 1.0 && b - t >= 1.0).then_some((l, t, rt, b))
}

/// A straight line from `a` to `b` (stroke only).
pub fn line_shape(a: Pt, b: Pt, s: &DrawStyle) -> Option<Shape> {
    polyline_shape(&[a, b], s)
}

/// A rectangle with corners at `r`'s edges, in either order (a drag up and
/// to the left gives the same rectangle as one down and to the right).
pub fn rect_shape(r: Rect, s: &DrawStyle) -> Option<Shape> {
    let stroke = s.stroke_style();
    if stroke.is_none() && s.fill.is_none() {
        return None;
    }
    let (l, t, rt, b) = twip_rect(r)?;
    // Top left, top right, bottom right, bottom left: clockwise on screen.
    let path = vec![
        PathCmd::MoveTo(Pt::new(l, t)),
        PathCmd::LineTo(Pt::new(rt, t)),
        PathCmd::LineTo(Pt::new(rt, b)),
        PathCmd::LineTo(Pt::new(l, b)),
        PathCmd::LineTo(Pt::new(l, t)),
    ];
    Some(drawing_object(path, s.fill, stroke))
}

/// The ellipse inscribed in `r` (corners in either order), as eight
/// quadratic curves starting at its east point and running clockwise.
pub fn oval_shape(r: Rect, s: &DrawStyle) -> Option<Shape> {
    let stroke = s.stroke_style();
    if stroke.is_none() && s.fill.is_none() {
        return None;
    }
    let (l, t, rt, b) = twip_rect(r)?;
    let (cx, cy) = ((l + rt) / 2.0, (t + b) / 2.0);
    let (rx, ry) = ((rt - l) / 2.0, (b - t) / 2.0);
    let at = |degrees: f64, reach: f64| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Pt::new(
            (cx + rx * cos * reach).round(),
            (cy + ry * sin * reach).round(),
        )
    };
    let start = at(0.0, 1.0);
    let mut path = vec![PathCmd::MoveTo(start)];
    for k in 1..=8u32 {
        let end_angle = f64::from(k) * 45.0;
        let control = at(end_angle - 22.5, 1.0 / COS_22_5);
        // The last curve ends exactly where the outline started.
        let end = if k == 8 { start } else { at(end_angle, 1.0) };
        path.push(PathCmd::QuadTo(control, end));
    }
    Some(drawing_object(path, s.fill, stroke))
}

/// A freehand stroke through `points` (stroke only), as the pencil draws
/// it: smooth curves, as Flash 8's Pencil in Smooth mode draws, not a
/// chain of segments. It runs from the first point to the last; each point
/// between is the control point of a quadratic curve joining the midpoints
/// on either side of it (whole twips). Two points make a straight line.
/// Consecutive points that round to the same twip are merged.
pub fn smooth_shape(points: &[Pt], s: &DrawStyle) -> Option<Shape> {
    let stroke = s.stroke_style()?;
    let mut twip_points: Vec<Pt> = Vec::with_capacity(points.len());
    for &p in points {
        let p = twip_point(p)?;
        if twip_points.last() != Some(&p) {
            twip_points.push(p);
        }
    }
    let (&first, rest) = twip_points.split_first()?;
    let (&last, inner) = rest.split_last()?;
    let mut path = Vec::with_capacity(twip_points.len());
    path.push(PathCmd::MoveTo(first));
    for (i, &control) in inner.iter().enumerate() {
        let next = rest[i + 1];
        let end = if i + 1 == inner.len() {
            last
        } else {
            Pt::new(
                ((control.x + next.x) / 2.0).round(),
                ((control.y + next.y) / 2.0).round(),
            )
        };
        path.push(PathCmd::QuadTo(control, end));
    }
    if inner.is_empty() {
        path.push(PathCmd::LineTo(last));
    }
    Some(drawing_object(path, None, Some(stroke)))
}

/// An open polyline through `points` (stroke only).
/// Consecutive points that round to the same twip are merged.
pub fn polyline_shape(points: &[Pt], s: &DrawStyle) -> Option<Shape> {
    let stroke = s.stroke_style()?;
    let mut twip_points: Vec<Pt> = Vec::with_capacity(points.len());
    for &p in points {
        let p = twip_point(p)?;
        if twip_points.last() != Some(&p) {
            twip_points.push(p);
        }
    }
    let (&first, rest) = twip_points.split_first()?;
    if rest.is_empty() {
        return None;
    }
    let mut path = Vec::with_capacity(twip_points.len());
    path.push(PathCmd::MoveTo(first));
    path.extend(rest.iter().map(|&p| PathCmd::LineTo(p)));
    Some(drawing_object(path, None, Some(stroke)))
}

/// Simplifies a polyline with the Ramer-Douglas-Peucker algorithm: points
/// closer than `tolerance` to the simplified line are dropped. The first
/// and last points are always kept.
pub fn simplify(points: &[Pt], tolerance: f64) -> Vec<Pt> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let tolerance = if tolerance.is_finite() {
        tolerance.max(0.0)
    } else {
        0.0
    };
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    // An explicit stack of index ranges, so long strokes cannot overflow the
    // call stack.
    let mut ranges = vec![(0, points.len() - 1)];
    while let Some((first, last)) = ranges.pop() {
        if last <= first + 1 {
            continue;
        }
        let (mut far, mut far_distance) = (first, -1.0);
        for (i, &p) in points.iter().enumerate().take(last).skip(first + 1) {
            let d = segment_distance(p, points[first], points[last]);
            if d > far_distance {
                far = i;
                far_distance = d;
            }
        }
        if far_distance > tolerance {
            keep[far] = true;
            ranges.push((first, far));
            ranges.push((far, last));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter_map(|(&p, k)| k.then_some(p))
        .collect()
}

/// The distance from `p` to the segment `a`-`b`.
fn segment_distance(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length2 = dx * dx + dy * dy;
    let t = if length2 > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.x - (a.x + t * dx)).hypot(p.y - (a.y + t * dy))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ContainerKind, LayerKind, Matrix};

    fn style(stroke: Option<Rgba>, fill: Option<Rgba>) -> DrawStyle {
        DrawStyle {
            stroke,
            weight: 2.0,
            fill,
        }
    }

    /// The end points of a path (curve control points left out).
    fn points(path: &[PathCmd]) -> Vec<Pt> {
        path.iter()
            .map(|c| match *c {
                PathCmd::MoveTo(p) | PathCmd::LineTo(p) | PathCmd::QuadTo(_, p) => p,
            })
            .collect()
    }

    /// Twice the signed area of a closed polygon (positive when clockwise on
    /// a y-down screen).
    fn shoelace(points: &[Pt]) -> f64 {
        points
            .windows(2)
            .map(|w| w[0].x * w[1].y - w[1].x * w[0].y)
            .sum()
    }

    /// The common shape of every builder's output.
    fn assert_drawing_object(shape: &Shape, closed: bool) {
        assert!(shape.is_drawing_object);
        assert_eq!(shape.matrix, Matrix::IDENTITY);
        assert_eq!(shape.edges.len(), 1);
        let path = &shape.edges[0].path;
        assert!(matches!(path[0], PathCmd::MoveTo(_)));
        for cmd in path {
            let coords: Vec<f64> = match *cmd {
                PathCmd::MoveTo(p) | PathCmd::LineTo(p) => vec![p.x, p.y],
                PathCmd::QuadTo(c, p) => vec![c.x, c.y, p.x, p.y],
            };
            assert!(coords.iter().all(|v| v.fract() == 0.0), "{cmd:?}");
        }
        if closed {
            let pts = points(path);
            assert_eq!(pts.first(), pts.last(), "the contour is closed exactly");
        }
    }

    #[test]
    fn a_blank_document_is_flash_8s_new_document() {
        let doc = Document::blank();
        assert_eq!(
            (doc.width, doc.height, doc.frame_rate),
            (550.0, 400.0, 12.0)
        );
        assert_eq!(doc.background, Rgba::WHITE);
        assert_eq!(doc.xfl_version, "2.0");
        assert_eq!(doc.source.container, ContainerKind::InMemory);
        assert_eq!(doc.scenes.len(), 1);
        let scene = &doc.scenes[0];
        assert_eq!(scene.name, "Scene 1");
        assert_eq!(scene.layers.len(), 1);
        let layer = &scene.layers[0];
        assert_eq!(layer.name, "Layer 1");
        assert_eq!(layer.kind, LayerKind::Normal);
        assert_eq!(layer.color, Rgba::opaque(0x4F, 0x80, 0xFF));
        assert_eq!(layer.frames, vec![Frame::default()]);
        assert_eq!(scene.frame_count(), 1);
    }

    #[test]
    fn a_rectangle_is_one_clockwise_edge_in_whole_twips() {
        let red = Rgba::opaque(255, 0, 0);
        let shape = rect_shape(
            Rect::new(10.0, 20.0, 110.03, 70.0),
            &style(Some(Rgba::BLACK), Some(red)),
        )
        .expect("a rectangle");
        assert_drawing_object(&shape, true);
        assert_eq!(shape.fills, vec![FillStyle::Solid(red)]);
        assert_eq!(shape.strokes.len(), 1);
        assert_eq!(shape.strokes[0].weight, 2.0);
        assert_eq!(shape.strokes[0].fill, FillStyle::Solid(Rgba::BLACK));
        let edge = &shape.edges[0];
        assert_eq!((edge.fill0, edge.fill1, edge.stroke), (0, 1, 1));
        let pts = points(&edge.path);
        assert_eq!(
            pts,
            vec![
                Pt::new(200.0, 400.0),
                Pt::new(2201.0, 400.0),
                Pt::new(2201.0, 1400.0),
                Pt::new(200.0, 1400.0),
                Pt::new(200.0, 400.0),
            ]
        );
        assert!(shoelace(&pts) > 0.0);
    }

    #[test]
    fn a_drag_up_and_to_the_left_gives_the_same_rectangle() {
        let s = DrawStyle::default();
        let down_right = rect_shape(Rect::new(10.0, 20.0, 50.0, 60.0), &s);
        let up_left = rect_shape(Rect::new(50.0, 60.0, 10.0, 20.0), &s);
        assert!(down_right.is_some());
        assert_eq!(up_left, down_right);
        assert_eq!(
            oval_shape(Rect::new(50.0, 60.0, 10.0, 20.0), &s),
            oval_shape(Rect::new(10.0, 20.0, 50.0, 60.0), &s)
        );
    }

    #[test]
    fn an_oval_is_eight_clockwise_curves_from_the_east() {
        let green = Rgba::opaque(0, 170, 0);
        let shape = oval_shape(
            Rect::new(300.0, 60.0, 440.0, 150.0),
            &style(None, Some(green)),
        )
        .expect("an oval");
        assert_drawing_object(&shape, true);
        assert!(shape.strokes.is_empty());
        let edge = &shape.edges[0];
        assert_eq!((edge.fill0, edge.fill1, edge.stroke), (0, 1, 0));
        assert_eq!(edge.path.len(), 9);
        assert!(
            edge.path[1..]
                .iter()
                .all(|c| matches!(c, PathCmd::QuadTo(..)))
        );
        let pts = points(&edge.path);
        // East, south, west and north points of the ellipse, in that order.
        assert_eq!(pts[0], Pt::new(8800.0, 2100.0));
        assert_eq!(pts[2], Pt::new(7400.0, 3000.0));
        assert_eq!(pts[4], Pt::new(6000.0, 2100.0));
        assert_eq!(pts[6], Pt::new(7400.0, 1200.0));
        assert!(shoelace(&pts) > 0.0);
        // The first control point lies straight below the east point.
        let PathCmd::QuadTo(c, _) = edge.path[1] else {
            unreachable!()
        };
        assert_eq!(c.x, 8800.0);
        assert!(c.y > 2100.0);
    }

    #[test]
    fn lines_and_pencil_strokes_are_strokes_only() {
        let s = DrawStyle {
            stroke: Some(Rgba::BLACK),
            weight: 3.0,
            fill: Some(Rgba::WHITE),
        };
        let line = line_shape(Pt::new(40.0, 300.0), Pt::new(500.0, 330.0), &s).expect("a line");
        assert_drawing_object(&line, false);
        assert!(line.fills.is_empty());
        let edge = &line.edges[0];
        assert_eq!((edge.fill0, edge.fill1, edge.stroke), (0, 0, 1));
        assert_eq!(
            edge.path,
            vec![
                PathCmd::MoveTo(Pt::new(800.0, 6000.0)),
                PathCmd::LineTo(Pt::new(10000.0, 6600.0)),
            ]
        );

        let pencil = polyline_shape(
            &[
                Pt::new(60.0, 200.0),
                Pt::new(60.01, 200.01), // the same twip: merged
                Pt::new(90.0, 240.0),
                Pt::new(130.0, 215.0),
            ],
            &s,
        )
        .expect("a pencil stroke");
        assert_drawing_object(&pencil, false);
        assert!(pencil.fills.is_empty());
        assert_eq!(points(&pencil.edges[0].path).len(), 3);
    }

    #[test]
    fn nothing_visible_gives_none() {
        let both = DrawStyle::default();
        let neither = style(None, None);
        let fill_only = style(None, Some(Rgba::WHITE));
        let r = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert_eq!(rect_shape(r, &neither), None);
        assert_eq!(oval_shape(r, &neither), None);
        // Thinner than a twip.
        assert_eq!(rect_shape(Rect::new(0.0, 0.0, 10.0, 0.02), &both), None);
        assert_eq!(oval_shape(Rect::new(5.0, 0.0, 5.0, 10.0), &both), None);
        // Lines need a stroke and two distinct points.
        let (a, b) = (Pt::new(1.0, 1.0), Pt::new(5.0, 5.0));
        assert_eq!(line_shape(a, b, &fill_only), None);
        assert_eq!(line_shape(a, Pt::new(1.01, 1.0), &both), None);
        assert_eq!(polyline_shape(&[a], &both), None);
        assert_eq!(polyline_shape(&[], &both), None);
        let zero_weight = DrawStyle {
            weight: 0.0,
            ..both
        };
        assert_eq!(line_shape(a, b, &zero_weight), None);
        // A missing stroke still leaves the fill.
        assert!(rect_shape(r, &fill_only).is_some());
        // Coordinates that are not numbers draw nothing.
        assert_eq!(line_shape(a, Pt::new(f64::NAN, 2.0), &both), None);
    }

    #[test]
    fn huge_coordinates_and_weights_are_clamped() {
        let s = DrawStyle {
            weight: 1000.0,
            ..DrawStyle::default()
        };
        let shape = line_shape(Pt::new(-1e12, 0.0), Pt::new(1e12, 0.0), &s).expect("a line");
        assert_eq!(shape.strokes[0].weight, MAX_STROKE_WEIGHT);
        assert_eq!(
            points(&shape.edges[0].path),
            vec![Pt::new(-8_000_000.0, 0.0), Pt::new(8_000_000.0, 0.0)]
        );
    }

    #[test]
    fn simplify_keeps_the_ends_and_the_corners() {
        let line: Vec<Pt> = (0..=10).map(|i| Pt::new(f64::from(i), 0.0)).collect();
        assert_eq!(simplify(&line, 0.5), vec![line[0], line[10]]);

        let mut corner: Vec<Pt> = (0..=5).map(|i| Pt::new(f64::from(i) * 10.0, 0.0)).collect();
        corner.extend((1..=5).map(|i| Pt::new(50.0, f64::from(i) * 10.0)));
        corner.push(Pt::new(50.2, 60.0));
        let simple = simplify(&corner, 1.0);
        assert_eq!(
            simple,
            vec![Pt::new(0.0, 0.0), Pt::new(50.0, 0.0), Pt::new(50.2, 60.0)]
        );

        let jitter = [Pt::new(0.0, 0.0), Pt::new(5.0, 3.0), Pt::new(10.0, 0.0)];
        assert_eq!(simplify(&jitter, 1.0), jitter.to_vec());
        assert_eq!(simplify(&jitter, 5.0), vec![jitter[0], jitter[2]]);
        assert_eq!(simplify(&jitter[..2], 100.0), jitter[..2].to_vec());
        assert!(simplify(&[], 1.0).is_empty());
    }
}
