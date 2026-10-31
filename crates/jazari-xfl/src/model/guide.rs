//! Motion guide paths: what a guide layer's keyframe offers as a path.
//!
//! A classic tween on a guided layer ([`super::Timeline::guide_of`]) follows
//! the guide's keyframe at the tween's first frame. Its path is every
//! **stroked** edge of that keyframe's shapes, group members included, with
//! each shape's `<matrix>` applied (`tests/fixtures/MANIFEST.md`, "How
//! Flash 8 publishes motion guides"): 22 of the 84 guides of a private
//! Animate CC lesson are `isFloating` shapes whose matrix only matches
//! Animate's own SWF when applied. Fills, symbol instances, texts and
//! bitmaps are not part of it, and neither are Animate's style-less
//! `cubics` edges (their quadratic twins carry the stroke).
//!
//! How the publisher walks and times the path is `jazari-publish`'s
//! business; this module only says which segments the path is made of.

use super::{Element, Matrix, PathCmd, Pt};

/// Most segments a motion guide path may have. A guide with more is not
/// followed (its tween moves in a straight line) and the reader reports
/// it: it bounds the publisher's work on hostile files. Hand-drawn guides
/// have a few dozen.
pub const MAX_GUIDE_SEGMENTS: usize = 4096;

/// Deepest group nesting followed inside a guide keyframe.
const MAX_GROUP_DEPTH: usize = 64;

/// One segment of a motion guide path, in **twips**, in the coordinates of
/// the guide's timeline (the shape matrix already applied).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GuideSegment {
    /// A straight line from the first point to the second.
    Line(Pt, Pt),
    /// A quadratic Bézier: start, control point, end.
    Quad(Pt, Pt, Pt),
}

impl GuideSegment {
    /// The first point.
    pub fn start(&self) -> Pt {
        match *self {
            GuideSegment::Line(a, _) | GuideSegment::Quad(a, _, _) => a,
        }
    }

    /// The last point.
    pub fn end(&self) -> Pt {
        match *self {
            GuideSegment::Line(_, b) | GuideSegment::Quad(_, _, b) => b,
        }
    }

    /// The same segment drawn the other way.
    pub fn reversed(&self) -> Self {
        match *self {
            GuideSegment::Line(a, b) => GuideSegment::Line(b, a),
            GuideSegment::Quad(a, c, b) => GuideSegment::Quad(b, c, a),
        }
    }

    /// The point at parameter `t` (0..=1).
    pub fn point(&self, t: f64) -> Pt {
        match *self {
            GuideSegment::Line(a, b) => Pt::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t),
            GuideSegment::Quad(a, c, b) => {
                let u = 1.0 - t;
                Pt::new(
                    u * u * a.x + 2.0 * u * t * c.x + t * t * b.x,
                    u * u * a.y + 2.0 * u * t * c.y + t * t * b.y,
                )
            }
        }
    }

    /// The direction of travel at parameter `t`, not normalised. Never the
    /// zero vector for a segment whose points are not all equal.
    pub fn direction(&self, t: f64) -> Pt {
        match *self {
            GuideSegment::Line(a, b) => Pt::new(b.x - a.x, b.y - a.y),
            GuideSegment::Quad(a, c, b) => {
                let u = 1.0 - t;
                let d = Pt::new(
                    2.0 * (u * (c.x - a.x) + t * (b.x - c.x)),
                    2.0 * (u * (c.y - a.y) + t * (b.y - c.y)),
                );
                // At a cusp (the control point on an end point, or the apex
                // of a closed quadratic) the derivative vanishes.
                let chord = Pt::new(b.x - a.x, b.y - a.y);
                let ctrl = Pt::new(c.x - a.x, c.y - a.y);
                [d, chord, ctrl]
                    .into_iter()
                    .find(|v| v.x.hypot(v.y) > 1e-9)
                    .unwrap_or(d)
            }
        }
    }

    /// Whether this is a curve.
    pub fn is_curve(&self) -> bool {
        matches!(self, GuideSegment::Quad(..))
    }
}

/// The path a guide keyframe offers (see the module documentation).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GuidePath {
    /// The stroked segments, in document order (shape by shape, edge by
    /// edge). Empty when there are none, or more than
    /// [`MAX_GUIDE_SEGMENTS`].
    pub segments: Vec<GuideSegment>,
    /// Whether the keyframe had more than [`MAX_GUIDE_SEGMENTS`] stroked
    /// segments (they are dropped).
    pub too_many: bool,
    /// Elements that are not shapes or groups (instances, texts, bitmaps):
    /// they are not part of the path.
    pub other_elements: usize,
}

impl GuidePath {
    /// The path of a guide keyframe's elements. Zero-length segments and
    /// segments with a non-finite coordinate are left out.
    pub fn of_elements(elements: &[Element]) -> Self {
        let mut path = GuidePath::default();
        collect(elements, 0, &mut path);
        if path.too_many {
            path.segments = Vec::new();
        }
        path
    }

    /// Whether some segment is a curve.
    pub fn is_curved(&self) -> bool {
        self.segments.iter().any(GuideSegment::is_curve)
    }
}

fn collect(elements: &[Element], depth: usize, path: &mut GuidePath) {
    for el in elements {
        if path.too_many {
            return;
        }
        match el {
            Element::Shape(s) => {
                for edge in s.edges.iter().filter(|e| e.stroke != 0) {
                    shape_edge(&s.matrix, &edge.path, path);
                }
            }
            Element::Group(g) if depth < MAX_GROUP_DEPTH => collect(&g.members, depth + 1, path),
            Element::Group(_) => {}
            Element::Instance(_)
            | Element::Bitmap(_)
            | Element::Text(_)
            | Element::Unsupported { .. } => path.other_elements += 1,
        }
    }
}

/// Adds the segments of one edge's commands, mapped through the shape's
/// matrix (its translation in pixels, the edges in twips).
fn shape_edge(m: &Matrix, cmds: &[PathCmd], path: &mut GuidePath) {
    let xf = |p: Pt| {
        Pt::new(
            m.a * p.x + m.c * p.y + m.tx * 20.0,
            m.b * p.x + m.d * p.y + m.ty * 20.0,
        )
    };
    let finite = |p: Pt| p.x.is_finite() && p.y.is_finite();
    let apart = |a: Pt, b: Pt| (a.x - b.x).hypot(a.y - b.y) > 1e-9;
    let mut pen: Option<Pt> = None;
    for cmd in cmds {
        let seg = match *cmd {
            PathCmd::MoveTo(p) => {
                pen = Some(xf(p));
                None
            }
            PathCmd::LineTo(p) => {
                let p = xf(p);
                let seg = pen
                    .filter(|&a| apart(a, p))
                    .map(|a| GuideSegment::Line(a, p));
                pen = Some(p);
                seg
            }
            PathCmd::QuadTo(c, p) => {
                let (c, p) = (xf(c), xf(p));
                let seg = pen
                    .filter(|&a| apart(a, p) || apart(a, c))
                    .map(|a| GuideSegment::Quad(a, c, p));
                pen = Some(p);
                seg
            }
        };
        let Some(seg) = seg else { continue };
        let pts = match seg {
            GuideSegment::Line(a, b) => [a, b, b],
            GuideSegment::Quad(a, c, b) => [a, c, b],
        };
        if !pts.into_iter().all(finite) {
            continue;
        }
        if path.segments.len() >= MAX_GUIDE_SEGMENTS {
            path.too_many = true;
            return;
        }
        path.segments.push(seg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Edge, Group, Shape, SymbolInstance};

    fn shape(matrix: Matrix, edges: Vec<(u32, Vec<PathCmd>)>) -> Element {
        Element::Shape(Shape {
            matrix,
            edges: edges
                .into_iter()
                .map(|(stroke, path)| Edge {
                    stroke,
                    path,
                    ..Edge::default()
                })
                .collect(),
            ..Shape::default()
        })
    }

    fn p(x: f64, y: f64) -> Pt {
        Pt::new(x, y)
    }

    #[test]
    fn only_stroked_edges_count_and_the_shape_matrix_applies() {
        use PathCmd::{LineTo, MoveTo, QuadTo};
        let m = Matrix::new(1.0, 0.0, 0.0, 0.5, 10.0, 20.0);
        let els = vec![
            shape(
                m,
                vec![
                    (1, vec![MoveTo(p(0.0, 0.0)), LineTo(p(100.0, 0.0))]),
                    // A fill edge and a style-less cubic twin: not a path.
                    (0, vec![MoveTo(p(0.0, 0.0)), LineTo(p(0.0, 100.0))]),
                    (
                        1,
                        vec![
                            MoveTo(p(100.0, 0.0)),
                            QuadTo(p(150.0, 100.0), p(200.0, 0.0)),
                            // Zero length: dropped.
                            LineTo(p(200.0, 0.0)),
                        ],
                    ),
                ],
            ),
            Element::Instance(SymbolInstance::default()),
            Element::Group(Group {
                matrix: None,
                members: vec![shape(
                    Matrix::IDENTITY,
                    vec![(2, vec![MoveTo(p(0.0, 0.0)), LineTo(p(f64::NAN, 1.0))])],
                )],
            }),
        ];
        let path = GuidePath::of_elements(&els);
        assert_eq!(
            path.segments,
            [
                GuideSegment::Line(p(200.0, 400.0), p(300.0, 400.0)),
                GuideSegment::Quad(p(300.0, 400.0), p(350.0, 450.0), p(400.0, 400.0)),
            ]
        );
        assert!(path.is_curved());
        assert_eq!(path.other_elements, 1);
        assert!(!path.too_many);
    }

    #[test]
    fn huge_guides_are_dropped_whole() {
        let mut cmds = vec![PathCmd::MoveTo(p(0.0, 0.0))];
        cmds.extend((1..=MAX_GUIDE_SEGMENTS + 1).map(|i| PathCmd::LineTo(p(i as f64, 0.0))));
        let path = GuidePath::of_elements(&[shape(Matrix::IDENTITY, vec![(1, cmds)])]);
        assert!(path.too_many);
        assert!(path.segments.is_empty());
    }

    #[test]
    fn directions_never_vanish() {
        let cusp = GuideSegment::Quad(p(0.0, 0.0), p(0.0, 0.0), p(10.0, 0.0));
        assert_eq!(cusp.direction(0.0), p(10.0, 0.0));
        let hairpin = GuideSegment::Quad(p(0.0, 0.0), p(10.0, 0.0), p(0.0, 0.0));
        assert_eq!(hairpin.direction(0.5), p(10.0, 0.0));
        assert_eq!(hairpin.reversed().start(), p(0.0, 0.0));
        assert_eq!(
            GuideSegment::Line(p(1.0, 2.0), p(3.0, 4.0)).point(0.5),
            p(2.0, 3.0)
        );
    }
}
