//! Bounding boxes, translation and hit testing, for the editor's selection.
//!
//! Boxes are in pixels. A shape's box covers its edges (curve extrema
//! included) grown by half the stroke weight of each stroked edge, as Flash
//! computes shape bounds. A shape is hit, as in Flash, only on its fills and
//! its strokes, not anywhere in its box.

use super::{Element, PathCmd, Pt, Rect, Shape};

impl Rect {
    /// The smallest rectangle holding both `self` and `o`.
    pub fn union(&self, o: &Rect) -> Rect {
        Rect::new(
            self.left.min(o.left),
            self.top.min(o.top),
            self.right.max(o.right),
            self.bottom.max(o.bottom),
        )
    }

    /// Whether `p` lies inside the rectangle or on its border.
    pub fn contains(&self, p: Pt) -> bool {
        p.x >= self.left && p.x <= self.right && p.y >= self.top && p.y <= self.bottom
    }

    /// The rectangle grown by `d` on every side (shrunk when `d` is
    /// negative).
    pub fn expand(&self, d: f64) -> Rect {
        Rect::new(self.left - d, self.top - d, self.right + d, self.bottom + d)
    }

    /// The bounding box of points, or `None` for none.
    fn around(points: impl IntoIterator<Item = Pt>) -> Option<Rect> {
        points.into_iter().fold(None, |acc: Option<Rect>, p| {
            let r = Rect::new(p.x, p.y, p.x, p.y);
            Some(acc.map_or(r, |a| a.union(&r)))
        })
    }
}

impl Shape {
    /// The box of the edges in the shape's own space (before
    /// [`Shape::matrix`]), in pixels. Edges with neither fill nor stroke are
    /// left out. `None` when nothing is drawn.
    pub fn local_bounds(&self) -> Option<Rect> {
        let mut bounds: Option<Rect> = None;
        for edge in &self.edges {
            if edge.fill0 == 0 && edge.fill1 == 0 && edge.stroke == 0 {
                continue;
            }
            let Some(edge_box) = path_bounds(&edge.path) else {
                continue;
            };
            let half_stroke = edge
                .stroke
                .checked_sub(1)
                .and_then(|i| self.strokes.get(i as usize))
                .filter(|s| !s.hairline && s.weight.is_finite())
                .map_or(0.0, |s| s.weight.max(0.0) / 2.0);
            let edge_box = Rect::new(
                edge_box.left / 20.0,
                edge_box.top / 20.0,
                edge_box.right / 20.0,
                edge_box.bottom / 20.0,
            )
            .expand(half_stroke);
            bounds = Some(bounds.map_or(edge_box, |b| b.union(&edge_box)));
        }
        bounds
    }

    /// Whether `p` (pixels, in the parent's space) is on the shape: inside
    /// one of its fills, or within half a stroke's weight plus `tolerance`
    /// pixels of a stroked edge. The empty inside of an outline, the
    /// corners outside an oval and the box around a diagonal line are not.
    pub fn hit(&self, p: Pt, tolerance: f64) -> bool {
        let tolerance = tolerance.max(0.0);
        if !self
            .bounds()
            .is_some_and(|b| b.expand(tolerance).contains(p))
        {
            return false;
        }
        // Each fill on its own, even-odd: a ray from `p` crosses the edges
        // that have the fill on one side only an odd number of times when
        // `p` is inside it.
        let mut inside = vec![false; self.fills.len() + 1];
        for edge in &self.edges {
            let half_stroke = edge
                .stroke
                .checked_sub(1)
                .and_then(|i| self.strokes.get(i as usize))
                .map(|s| {
                    if s.hairline || !s.weight.is_finite() {
                        0.5
                    } else {
                        s.weight.max(0.0) / 2.0
                    }
                });
            let borders_fill = edge.fill0 != edge.fill1;
            if half_stroke.is_none() && !borders_fill {
                continue;
            }
            for (a, b) in segments(self, &edge.path) {
                if half_stroke.is_some_and(|h| segment_distance(p, a, b) <= h + tolerance) {
                    return true;
                }
                if borders_fill && crosses(p, a, b) {
                    for f in [edge.fill0, edge.fill1] {
                        if let Some(side) = inside.get_mut(f as usize).filter(|_| f != 0) {
                            *side = !*side;
                        }
                    }
                }
            }
        }
        inside.contains(&true)
    }

    /// The box of the shape in its parent's space: the corners of
    /// [`Shape::local_bounds`] mapped through [`Shape::matrix`].
    pub fn bounds(&self) -> Option<Rect> {
        let local = self.local_bounds()?;
        Rect::around(
            [
                Pt::new(local.left, local.top),
                Pt::new(local.right, local.top),
                Pt::new(local.right, local.bottom),
                Pt::new(local.left, local.bottom),
            ]
            .map(|p| self.matrix.transform_point(p)),
        )
    }
}

impl Element {
    /// The element's box in its keyframe's space. Only shapes have one so
    /// far; other elements give `None`.
    pub fn bounds(&self) -> Option<Rect> {
        match self {
            Element::Shape(s) => s.bounds(),
            _ => None,
        }
    }

    /// Moves the element by (`dx`, `dy`) pixels by adding to its matrix's
    /// translation. The caller snaps the move (the editor uses 1/20 px).
    /// A group moves its members (whose matrices are absolute) and its own
    /// matrix, if it has one; an unsupported element does not move.
    pub fn translate(&mut self, dx: f64, dy: f64) {
        let shift = |m: &mut super::Matrix| {
            m.tx += dx;
            m.ty += dy;
        };
        match self {
            Element::Shape(s) => shift(&mut s.matrix),
            Element::Instance(i) => shift(&mut i.matrix),
            Element::Bitmap(b) => shift(&mut b.matrix),
            Element::Text(t) => shift(&mut t.matrix),
            Element::Group(g) => {
                if let Some(m) = g.matrix.as_mut() {
                    shift(m);
                }
                for member in &mut g.members {
                    member.translate(dx, dy);
                }
            }
            Element::Unsupported { .. } => {}
        }
    }
}

/// The index of the top-most element (the last one, since index 0 is the
/// bottom of a keyframe's stack) at `p`, within `tolerance` pixels: a shape
/// on its fills or strokes ([`Shape::hit`]), another element anywhere in its
/// box; `None` when no element is there.
pub fn hit_test(elements: &[Element], p: Pt, tolerance: f64) -> Option<usize> {
    elements.iter().rposition(|e| match e {
        Element::Shape(s) => s.hit(p, tolerance),
        _ => e
            .bounds()
            .is_some_and(|b| b.expand(tolerance.max(0.0)).contains(p)),
    })
}

/// Segments per quadratic curve when flattening for hit tests.
const CURVE_STEPS: usize = 8;

/// The straight segments of `path` (twips, in `shape`'s space) in pixels
/// in the parent's space, curves flattened. A path that draws before its
/// first move starts at the origin.
fn segments(shape: &Shape, path: &[PathCmd]) -> Vec<(Pt, Pt)> {
    let map = |p: Pt| {
        shape
            .matrix
            .transform_point(Pt::new(p.x / 20.0, p.y / 20.0))
    };
    let mut out = Vec::new();
    let mut pen = Pt::ORIGIN;
    for cmd in path {
        match *cmd {
            PathCmd::MoveTo(p) => pen = p,
            PathCmd::LineTo(p) => {
                out.push((map(pen), map(p)));
                pen = p;
            }
            PathCmd::QuadTo(c, p) => {
                let mut from = pen;
                for i in 1..=CURVE_STEPS {
                    let t = i as f64 / CURVE_STEPS as f64;
                    let u = 1.0 - t;
                    let to = Pt::new(
                        u * u * pen.x + 2.0 * u * t * c.x + t * t * p.x,
                        u * u * pen.y + 2.0 * u * t * c.y + t * t * p.y,
                    );
                    out.push((map(from), map(to)));
                    from = to;
                }
                pen = p;
            }
        }
    }
    out
}

/// The distance from `p` to the segment `a`–`b`.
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

/// Whether a ray from `p` towards +x crosses the segment `a`–`b` (the
/// even-odd rule; an end on the ray counts for the segment above it).
fn crosses(p: Pt, a: Pt, b: Pt) -> bool {
    (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y)
}

/// The box of a path in twips, curve extrema included. A path that draws
/// before its first move starts at the origin, as the reader and SWF do.
fn path_bounds(path: &[PathCmd]) -> Option<Rect> {
    let mut pen = Pt::ORIGIN;
    let mut bounds: Option<Rect> = None;
    let mut add = |r: Rect| bounds = Some(bounds.map_or(r, |b| b.union(&r)));
    for (i, cmd) in path.iter().enumerate() {
        match *cmd {
            PathCmd::MoveTo(p) => {
                pen = p;
                add(Rect::new(p.x, p.y, p.x, p.y));
            }
            PathCmd::LineTo(p) => {
                if i == 0 {
                    add(Rect::new(pen.x, pen.y, pen.x, pen.y));
                }
                add(Rect::new(p.x, p.y, p.x, p.y));
                pen = p;
            }
            PathCmd::QuadTo(c, p) => {
                add(quad_extent(pen, c, p));
                pen = p;
            }
        }
    }
    bounds
}

/// The box of a quadratic Bézier, extrema included (the same computation as
/// the publisher's shape bounds).
fn quad_extent(p0: Pt, p1: Pt, p2: Pt) -> Rect {
    let axis = |a: f64, b: f64, c: f64| -> (f64, f64) {
        let mut lo = a.min(c);
        let mut hi = a.max(c);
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
    let (x0, x1) = axis(p0.x, p1.x, p2.x);
    let (y0, y1) = axis(p0.y, p1.y, p2.y);
    Rect::new(x0, y0, x1, y1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{DrawStyle, Matrix, Rgba, line_shape, oval_shape, rect_shape};

    const EPS: f64 = 1e-9;

    fn assert_rect(r: Rect, l: f64, t: f64, rt: f64, b: f64, eps: f64) {
        let close = (r.left - l).abs() <= eps
            && (r.top - t).abs() <= eps
            && (r.right - rt).abs() <= eps
            && (r.bottom - b).abs() <= eps;
        assert!(close, "{r:?} != ({l}, {t}, {rt}, {b})");
    }

    fn style(weight: f64) -> DrawStyle {
        DrawStyle {
            stroke: Some(Rgba::BLACK),
            weight,
            fill: Some(Rgba::WHITE),
        }
    }

    #[test]
    fn rect_helpers() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        let b = Rect::new(5.0, -5.0, 20.0, 8.0);
        assert_eq!(a.union(&b), Rect::new(0.0, -5.0, 20.0, 10.0));
        assert!(a.contains(Pt::new(10.0, 0.0)), "the border is inside");
        assert!(!a.contains(Pt::new(10.1, 5.0)));
        assert_eq!(a.expand(2.0), Rect::new(-2.0, -2.0, 12.0, 12.0));
    }

    #[test]
    fn half_the_stroke_is_included() {
        let r = Rect::new(40.0, 40.0, 240.0, 160.0);
        let stroked = rect_shape(r, &style(4.0)).unwrap();
        assert_rect(stroked.bounds().unwrap(), 38.0, 38.0, 242.0, 162.0, EPS);
        let fill_only = rect_shape(
            r,
            &DrawStyle {
                stroke: None,
                ..style(4.0)
            },
        )
        .unwrap();
        assert_rect(fill_only.bounds().unwrap(), 40.0, 40.0, 240.0, 160.0, EPS);
    }

    #[test]
    fn oval_bounds_are_tight() {
        let oval = oval_shape(
            Rect::new(300.0, 60.0, 440.0, 150.0),
            &DrawStyle {
                stroke: None,
                ..style(1.0)
            },
        )
        .unwrap();
        // The control points lie outside the ellipse, the curves do not.
        assert_rect(oval.bounds().unwrap(), 300.0, 60.0, 440.0, 150.0, 0.05);
    }

    #[test]
    fn a_translated_matrix_moves_the_bounds() {
        let mut e =
            Element::Shape(rect_shape(Rect::new(0.0, 0.0, 10.0, 20.0), &style(2.0)).unwrap());
        e.translate(30.0, -5.5);
        let Element::Shape(s) = &e else {
            unreachable!()
        };
        assert_eq!(s.matrix, Matrix::translate(30.0, -5.5));
        assert_rect(e.bounds().unwrap(), 29.0, -6.5, 41.0, 15.5, EPS);
        // A scale grows the box with it.
        let mut scaled = rect_shape(Rect::new(0.0, 0.0, 10.0, 20.0), &style(2.0)).unwrap();
        scaled.matrix = Matrix::scale(2.0, 1.0);
        assert_rect(scaled.bounds().unwrap(), -2.0, -1.0, 22.0, 21.0, EPS);
    }

    #[test]
    fn hit_test_finds_the_top_most_shape() {
        let s = style(1.0);
        let elements = vec![
            Element::Shape(rect_shape(Rect::new(0.0, 0.0, 100.0, 100.0), &s).unwrap()),
            Element::Shape(rect_shape(Rect::new(50.0, 50.0, 150.0, 150.0), &s).unwrap()),
            Element::Unsupported { tag: "X".into() },
        ];
        assert_eq!(hit_test(&elements, Pt::new(75.0, 75.0), 0.0), Some(1));
        assert_eq!(hit_test(&elements, Pt::new(25.0, 25.0), 0.0), Some(0));
        assert_eq!(hit_test(&elements, Pt::new(140.0, 20.0), 0.0), None);
        assert_eq!(hit_test(&elements, Pt::new(200.0, 200.0), 4.0), None);
        assert_eq!(hit_test(&[], Pt::new(0.0, 0.0), 4.0), None);
    }

    #[test]
    fn the_tolerance_catches_a_thin_horizontal_line() {
        let line = line_shape(Pt::new(10.0, 50.0), Pt::new(200.0, 50.0), &style(1.0)).unwrap();
        let elements = [Element::Shape(line)];
        // The line's box is one pixel tall; 3 px away misses without a
        // tolerance and hits with one.
        let near = Pt::new(100.0, 53.0);
        assert_eq!(hit_test(&elements, near, 0.0), None);
        assert_eq!(hit_test(&elements, near, 4.0), Some(0));
    }

    #[test]
    fn shapes_are_hit_on_their_fills_and_strokes_only() {
        let outline = DrawStyle {
            fill: None,
            ..style(2.0)
        };
        let filled = rect_shape(Rect::new(100.0, 100.0, 200.0, 200.0), &style(1.0)).unwrap();
        let diagonal = line_shape(Pt::new(0.0, 0.0), Pt::new(550.0, 400.0), &outline).unwrap();
        let elements = vec![Element::Shape(filled), Element::Shape(diagonal)];
        // The line is on top and its box covers the rectangle; a click on
        // the rectangle away from the line still selects the rectangle.
        assert_eq!(hit_test(&elements, Pt::new(180.0, 110.0), 1.0), Some(0));
        assert_eq!(hit_test(&elements, Pt::new(150.0, 109.0), 1.0), Some(1));
        assert_eq!(hit_test(&elements, Pt::new(300.0, 100.0), 1.0), None);

        // An unfilled outline: its stroke is hit, its inside is not.
        let frame = rect_shape(Rect::new(0.0, 0.0, 100.0, 100.0), &outline).unwrap();
        assert!(frame.hit(Pt::new(0.5, 50.0), 0.0));
        assert!(frame.hit(Pt::new(-3.0, 50.0), 2.5), "the tolerance");
        assert!(!frame.hit(Pt::new(50.0, 50.0), 2.0));

        // The corners of an oval's box are outside it.
        let oval = oval_shape(Rect::new(0.0, 0.0, 100.0, 60.0), &style(1.0)).unwrap();
        assert!(oval.hit(Pt::new(50.0, 30.0), 0.0));
        assert!(!oval.hit(Pt::new(3.0, 3.0), 1.0));

        // A moved shape is hit where it is now.
        let mut moved = rect_shape(Rect::new(0.0, 0.0, 10.0, 10.0), &style(1.0)).unwrap();
        moved.matrix = Matrix::translate(50.0, 0.0);
        assert!(moved.hit(Pt::new(55.0, 5.0), 0.0));
        assert!(!moved.hit(Pt::new(5.0, 5.0), 0.0));
    }

    #[test]
    fn a_path_without_a_move_starts_at_the_origin() {
        let path = [PathCmd::LineTo(Pt::new(100.0, 40.0))];
        assert_eq!(path_bounds(&path), Some(Rect::new(0.0, 0.0, 100.0, 40.0)));
        assert_eq!(path_bounds(&[]), None);
        let curve = [
            PathCmd::MoveTo(Pt::new(0.0, 0.0)),
            PathCmd::QuadTo(Pt::new(50.0, 100.0), Pt::new(100.0, 0.0)),
        ];
        assert_rect(path_bounds(&curve).unwrap(), 0.0, 0.0, 100.0, 50.0, EPS);
    }
}
