//! Unit tests of the morph module: ratios Flash 8 published, records built
//! from hand-written correspondences, style pairing, our own matching, and
//! hostile data.

use jazari_as2::{Compiler, Origin};
use jazari_text::FontLibrary;
use jazari_xfl::Document;
use jazari_xfl::model::{
    Edge, Element, FillStyle, Frame, Gradient, GradientStop, GraphicPlayback, Group, Layer,
    MorphCurve, MorphHint, MorphSegment, MorphShape, MotionTween, PathCmd, Pt, Rgba, Shape,
    ShapeTween, StrokeStyle, Symbol, SymbolInstance, SymbolKind, Timeline, Tween,
};
use swf::{
    CharacterId, Color, FillStyle as SwfFill, LineCapStyle, LineJoinStyle, LineStyle,
    PlaceObjectAction, ShapeRecord, Tag, Twips,
};

use super::matching::correspond;
use super::styles::{fill_pair, line_pair};
use super::{Ctx, define_morph, sides};
use crate::tween::shape_ratio;
use crate::{BuildMode, PublishOptions, publish};

fn ease(acceleration: f64) -> MotionTween {
    MotionTween {
        ease: acceleration,
        ..MotionTween::default()
    }
}

#[test]
fn ratios_match_flash_8() {
    // shapetweens: 12-frame spans; JPEXS writes the IDE's -100 as 100.
    let linear: Vec<u16> = (1..12).map(|k| shape_ratio(&ease(0.0), k, 12)).collect();
    assert_eq!(linear[..3], [5461, 10923, 16384]);
    assert_eq!(linear[10], 60075);
    let ease_in: Vec<u16> = (1..12).map(|k| shape_ratio(&ease(100.0), k, 12)).collect();
    assert_eq!(ease_in[..4], [455, 1821, 4096, 7282]);
    assert_eq!(ease_in[10], 55069);
    let ease_out: Vec<u16> = (1..12).map(|k| shape_ratio(&ease(-100.0), k, 12)).collect();
    assert_eq!(ease_out[..3], [10467, 20025, 28672]);
    assert_eq!(ease_out[10], 65081);
    let mid: Vec<u16> = (1..12).map(|k| shape_ratio(&ease(-40.0), k, 12)).collect();
    assert_eq!(mid[..3], [7463, 14564, 21300]);
    assert_eq!(mid[10], 62078);
    // Spans of 7 (chain, MorphG) and 10 (Morpher).
    assert_eq!(shape_ratio(&ease(0.0), 1, 7), 9362);
    assert_eq!(shape_ratio(&ease(0.0), 2, 7), 18725);
    assert_eq!(shape_ratio(&ease(0.0), 1, 10), 6554);
    assert_eq!(shape_ratio(&ease(0.0), 2, 10), 13107);
    // The keyframe itself, and degenerate spans.
    assert_eq!(shape_ratio(&ease(0.0), 0, 12), 0);
    assert_eq!(shape_ratio(&ease(0.0), 3, 0), 0);
    assert_eq!(shape_ratio(&ease(f64::NAN), 6, 12), 32768);
}

/// A closed polygon (twips) with one solid fill on its right.
fn polygon(points: &[(f64, f64)], color: Rgba) -> Shape {
    let mut path = vec![PathCmd::MoveTo(Pt::new(points[0].0, points[0].1))];
    for &(x, y) in points[1..].iter().chain(&points[..1]) {
        path.push(PathCmd::LineTo(Pt::new(x, y)));
    }
    Shape {
        fills: vec![FillStyle::Solid(color)],
        edges: vec![Edge {
            fill0: 0,
            fill1: 1,
            stroke: 0,
            path,
        }],
        ..Shape::default()
    }
}

fn square(x: f64, y: f64, size: f64, color: Rgba) -> Shape {
    polygon(
        &[(x, y), (x + size, y), (x + size, y + size), (x, y + size)],
        color,
    )
}

fn stroked(mut s: Shape, weight: f64, color: Rgba) -> Shape {
    s.strokes = vec![StrokeStyle {
        weight,
        fill: FillStyle::Solid(color),
        ..StrokeStyle::default()
    }];
    for e in &mut s.edges {
        e.stroke = 1;
    }
    s
}

/// A segment along the corners of a polygon pair (straight edges).
fn segment(a: &[(f64, f64)], b: &[(f64, f64)], fill: bool) -> MorphSegment {
    let pt = |p: (f64, f64)| Pt::new(p.0, p.1);
    let n = a.len();
    MorphSegment {
        start_a: pt(a[0]),
        start_b: pt(b[0]),
        fill_index: if fill { [0, 1] } else { [-1, -1] },
        stroke_index: [0, 0],
        curves: (1..=n)
            .map(|i| {
                let (pa, qa) = (pt(a[i - 1]), pt(a[i % n]));
                let (pb, qb) = (pt(b[i - 1]), pt(b[i % n]));
                MorphCurve {
                    control_a: super::mid(pa, qa),
                    anchor_a: qa,
                    control_b: super::mid(pb, qb),
                    anchor_b: qb,
                    is_line: false,
                }
            })
            .collect(),
    }
}

fn corners(x: f64, y: f64, size: f64) -> Vec<(f64, f64)> {
    vec![(x, y), (x + size, y), (x + size, y + size), (x, y + size)]
}

struct Env {
    doc: Document,
    fonts: FontLibrary,
    as2: Compiler,
}

impl Env {
    fn new() -> Self {
        Self {
            doc: Document::default(),
            fonts: FontLibrary::embedded_only(),
            as2: Compiler::new(Default::default()),
        }
    }

    fn ctx(&self) -> Ctx<'_> {
        Ctx::new(&self.doc, BuildMode::Release, &self.fonts, &self.as2)
    }
}

/// Defines a morph and reads its tag back. `None` when no morph was made.
fn morph_tag(
    ctx: &mut Ctx<'_>,
    tween: &ShapeTween,
    a: Vec<Shape>,
    b: Vec<Shape>,
) -> Option<swf::DefineMorphShape> {
    let start: Vec<Element> = a.into_iter().map(Element::Shape).collect();
    let end: Vec<Element> = b.into_iter().map(Element::Shape).collect();
    let m = define_morph(ctx, tween, &start, &end, &Origin::default())?;
    read_morph(ctx, m.char)
}

fn read_morph(ctx: &mut Ctx<'_>, id: CharacterId) -> Option<swf::DefineMorphShape> {
    let mut out = Vec::new();
    ctx.emit_definition(id, &mut out);
    let raw = out.first()?;
    let mut framed = Vec::new();
    let len = u32::try_from(raw.body.len()).ok()?;
    framed.extend_from_slice(&((raw.code << 6) | 0x3f).to_le_bytes());
    framed.extend_from_slice(&len.to_le_bytes());
    framed.extend_from_slice(&raw.body);
    match swf::read::Reader::new(&framed, 8).read_tag().ok()? {
        Tag::DefineMorphShape(m) => Some(*m),
        _ => None,
    }
}

fn tween_with(segments: Vec<MorphSegment>) -> ShapeTween {
    ShapeTween {
        morph: Some(MorphShape {
            segments,
            hints: Vec::new(),
        }),
        ..ShapeTween::default()
    }
}

/// (moveTo, fill0, line) of a StyleChange.
type Change = (Option<(i32, i32)>, Option<u32>, Option<u32>);

/// Every StyleChange, and the edge count.
fn layout(records: &[ShapeRecord]) -> (Vec<Change>, usize) {
    let mut changes = Vec::new();
    let mut edges = 0;
    for r in records {
        match r {
            ShapeRecord::StyleChange(s) => {
                assert_eq!(s.fill_style_1, None, "fill1 is never written");
                changes.push((
                    s.move_to.map(|p| (p.x.get(), p.y.get())),
                    s.fill_style_0,
                    s.line_style,
                ));
            }
            _ => edges += 1,
        }
    }
    (changes, edges)
}

#[test]
fn a_stored_fill_morph_becomes_a_version_1_morph() {
    let env = Env::new();
    let mut ctx = env.ctx();
    let a = corners(600.0, 400.0, 1000.0);
    let b = corners(1000.0, 200.0, 1600.0);
    let tag = morph_tag(
        &mut ctx,
        &tween_with(vec![segment(&a, &b, true)]),
        vec![square(600.0, 400.0, 1000.0, Rgba::opaque(255, 0, 0))],
        vec![square(1000.0, 200.0, 1600.0, Rgba::new(0, 0, 255, 51))],
    )
    .expect("a morph");
    assert!(ctx.take_diagnostics().is_empty());
    assert_eq!(tag.version, 1);
    assert_eq!(
        tag.start.fill_styles,
        [SwfFill::Color(Color::from_rgb(0xFF0000, 255))]
    );
    assert_eq!(
        tag.end.fill_styles,
        [SwfFill::Color(Color::from_rgb(0x0000FF, 0x33))]
    );
    // The placeholder line style, selected by the contour.
    let placeholder = LineStyle::new()
        .with_width(Twips::ZERO)
        .with_color(Color::from_rgba(0));
    assert_eq!(tag.start.line_styles, std::slice::from_ref(&placeholder));
    assert_eq!(tag.end.line_styles, [placeholder]);
    let (changes, edges) = layout(&tag.start.shape);
    assert_eq!(changes, [(Some((600, 400)), Some(1), Some(1))]);
    assert_eq!(edges, 4);
    let (changes, edges) = layout(&tag.end.shape);
    assert_eq!(changes, [(Some((1000, 200)), None, None)]);
    assert_eq!(edges, 4);
    assert!(
        tag.start
            .shape
            .iter()
            .chain(&tag.end.shape)
            .all(|r| !matches!(r, ShapeRecord::CurvedEdge { .. })),
        "straight sides stay straight"
    );
    // Version 1: the bounds are the edge bounds.
    assert_eq!(tag.start.shape_bounds.x_min.get(), 600);
    assert_eq!(tag.start.shape_bounds.y_max.get(), 1400);
    assert_eq!(tag.end.shape_bounds.x_max.get(), 2600);
}

#[test]
fn a_stroke_contour_then_a_fill_contour_is_a_version_2_morph() {
    // As in the shapetweens fixture's `stroke` layer: the stroke contour
    // first, then the fill contour, which keeps line 1 (stroked twice).
    let env = Env::new();
    let mut ctx = env.ctx();
    let a = corners(600.0, 2460.0, 1200.0);
    let b = corners(1000.0, 2360.0, 1600.0);
    let mut fill = segment(&a, &b, true);
    fill.start_b = Pt::new(1000.0, 2360.0);
    let tag = morph_tag(
        &mut ctx,
        &tween_with(vec![segment(&a, &b, false), fill]),
        vec![stroked(
            square(600.0, 2460.0, 1200.0, Rgba::opaque(255, 204, 0)),
            2.0,
            Rgba::BLACK,
        )],
        vec![stroked(
            square(1000.0, 2360.0, 1600.0, Rgba::opaque(0, 204, 204)),
            8.0,
            Rgba::opaque(204, 0, 204),
        )],
    )
    .expect("a morph");
    assert_eq!(tag.version, 2);
    assert_eq!(tag.start.line_styles.len(), 1);
    assert_eq!(tag.start.line_styles[0].width().get(), 40);
    assert_eq!(tag.end.line_styles[0].width().get(), 160);
    let (changes, edges) = layout(&tag.start.shape);
    assert_eq!(
        changes,
        [(Some((600, 2460)), None, Some(1)), (None, Some(1), None)],
        "the second contour starts where the first ends and only sets its fill"
    );
    assert_eq!(edges, 8);
    let (changes, _) = layout(&tag.end.shape);
    assert_eq!(changes, [(Some((1000, 2360)), None, None)]);
    // Edge bounds, and bounds grown by half of each end's stroke.
    assert_eq!(
        (
            tag.start.edge_bounds.x_min.get(),
            tag.start.shape_bounds.x_min.get()
        ),
        (600, 580)
    );
    assert_eq!(
        (
            tag.end.edge_bounds.x_max.get(),
            tag.end.shape_bounds.x_max.get()
        ),
        (2600, 2680)
    );
    assert!(
        tag.flags
            .contains(swf::DefineMorphShapeFlag::HAS_SCALING_STROKES)
    );
}

#[test]
fn an_end_move_gets_a_start_style_change_to_pair_with() {
    // Two contours of the same fill: the second starts where the first
    // ended on the start shape but elsewhere on the end shape.
    let env = Env::new();
    let mut ctx = env.ctx();
    let a = corners(0.0, 0.0, 400.0);
    let b1 = corners(0.0, 0.0, 400.0);
    let b2 = corners(1000.0, 0.0, 400.0);
    let tag = morph_tag(
        &mut ctx,
        &tween_with(vec![segment(&a, &b1, true), segment(&a, &b2, true)]),
        vec![square(0.0, 0.0, 400.0, Rgba::BLACK)],
        vec![
            square(0.0, 0.0, 400.0, Rgba::BLACK),
            square(1000.0, 0.0, 400.0, Rgba::BLACK),
        ],
    )
    .expect("a morph");
    let (start, _) = layout(&tag.start.shape);
    let (end, _) = layout(&tag.end.shape);
    assert_eq!(start.len(), 2);
    assert_eq!(start[1], (Some((0, 0)), None, None));
    assert_eq!(end[1], (Some((1000, 0)), None, None));
}

#[test]
fn sides_are_straight_within_two_twips_of_the_chord_middle() {
    let env = Env::new();
    let mut ctx = env.ctx();
    let curve = |off: f64| MorphCurve {
        control_a: Pt::new(200.0, off),
        anchor_a: Pt::new(400.0, 0.0),
        control_b: Pt::new(200.0, 3.0 + off),
        anchor_b: Pt::new(400.0, 0.0),
        is_line: true,
    };
    let seg = MorphSegment {
        start_a: Pt::new(0.0, 0.0),
        start_b: Pt::new(0.0, 0.0),
        fill_index: [-1, -1],
        stroke_index: [0, 0],
        curves: vec![curve(2.0)],
    };
    // The keyframes hold the same curves, so the stored data fits them.
    let line = |w: f64, control: f64| {
        let mut s = Shape {
            strokes: vec![StrokeStyle {
                weight: w,
                ..StrokeStyle::default()
            }],
            ..Shape::default()
        };
        s.edges.push(Edge {
            stroke: 1,
            path: vec![
                PathCmd::MoveTo(Pt::new(0.0, 0.0)),
                PathCmd::QuadTo(Pt::new(200.0, control), Pt::new(400.0, 0.0)),
            ],
            ..Edge::default()
        });
        s
    };
    let tag = morph_tag(
        &mut ctx,
        &tween_with(vec![seg]),
        vec![line(1.0, 2.0)],
        vec![line(2.0, 5.0)],
    )
    .expect("a morph");
    assert!(ctx.take_diagnostics().is_empty());
    assert!(matches!(
        tag.start.shape.last(),
        Some(ShapeRecord::StraightEdge { .. })
    ));
    assert!(
        matches!(tag.end.shape.last(), Some(ShapeRecord::CurvedEdge { .. })),
        "5 twips off the middle is a curve"
    );
}

#[test]
fn gradients_pair_by_record_with_the_last_one_repeated() {
    let grad = |stops: &[(u8, u32)]| -> SwfFill {
        SwfFill::LinearGradient(swf::Gradient {
            matrix: swf::Matrix::IDENTITY,
            spread: swf::GradientSpread::Pad,
            interpolation: swf::GradientInterpolation::Rgb,
            records: stops
                .iter()
                .map(|&(ratio, rgb)| swf::GradientRecord {
                    ratio,
                    color: Color::from_rgb(rgb, 255),
                })
                .collect(),
        })
    };
    let records = |f: &SwfFill| match f {
        SwfFill::LinearGradient(g) | SwfFill::RadialGradient(g) => g
            .records
            .iter()
            .map(|r| (r.ratio, r.color.r, r.color.g, r.color.b))
            .collect::<Vec<_>>(),
        other => panic!("not a gradient: {other:?}"),
    };
    // styles/grad3_2 and the fixture's 2 -> 3 stops.
    let two = grad(&[(0, 0xFF0000), (255, 0xFFFF00)]);
    let three = grad(&[(0, 0x0000FF), (128, 0xFFFFFF), (255, 0x00FF00)]);
    let (s, e, approx) = fill_pair(Some(&two), Some(&three));
    assert!(!approx);
    assert_eq!(
        records(&s),
        [(0, 255, 0, 0), (255, 255, 255, 0), (255, 255, 255, 0)]
    );
    assert_eq!(records(&e).len(), 3);
    // Solid to gradient: the colour at the gradient's ratios.
    let (s, e, _) = fill_pair(
        Some(&SwfFill::Color(Color::from_rgb(0x123456, 255))),
        Some(&three),
    );
    assert_eq!(
        records(&s),
        [
            (0, 0x12, 0x34, 0x56),
            (128, 0x12, 0x34, 0x56),
            (255, 0x12, 0x34, 0x56)
        ]
    );
    assert_eq!(e, three);
    // Linear to radial: the start type wins.
    let radial = match grad(&[(0, 0), (255, 0xFFFFFF)]) {
        SwfFill::LinearGradient(g) => SwfFill::RadialGradient(g),
        other => other,
    };
    let (s, e, _) = fill_pair(Some(&two), Some(&radial));
    assert!(matches!(
        (&s, &e),
        (SwfFill::LinearGradient(_), SwfFill::LinearGradient(_))
    ));
    // A bitmap with something else keeps one style.
    let bitmap = SwfFill::Bitmap {
        id: 3,
        matrix: swf::Matrix::IDENTITY,
        is_smoothed: true,
        is_repeating: true,
    };
    let (s, e, approx) = fill_pair(Some(&bitmap), Some(&two));
    assert!(approx);
    assert_eq!((s, e), (bitmap.clone(), bitmap));
}

#[test]
fn a_missing_stroke_is_transparent_and_caps_come_from_the_start() {
    let start = LineStyle::new()
        .with_width(Twips::new(80))
        .with_start_cap(LineCapStyle::None)
        .with_end_cap(LineCapStyle::None)
        .with_join_style(LineJoinStyle::Miter(swf::Fixed8::from_f32(3.0)))
        .with_color(Color::from_rgb(0x0000FF, 255));
    let end = LineStyle::new()
        .with_width(Twips::new(120))
        .with_color(Color::from_rgb(0x00FF00, 255));
    let (s, e, _) = line_pair(Some(&start), Some(&end), true);
    assert_eq!(e.start_cap(), LineCapStyle::None);
    assert_eq!(e.join_style(), s.join_style());
    assert_eq!(e.width().get(), 120);
    let (s, e, _) = line_pair(Some(&start), None, true);
    assert_eq!(s, start);
    assert_eq!(e.width(), Twips::ZERO);
    assert_eq!(e.fill_style(), &SwfFill::Color(Color::from_rgba(0)));
    // Version 1 lines are plain.
    let (s, _, _) = line_pair(None, None, false);
    assert_eq!(s, LineStyle::new().with_color(Color::from_rgba(0)));
}

fn fill_stops(colors: &[u32]) -> FillStyle {
    FillStyle::Linear(Gradient {
        stops: colors
            .iter()
            .enumerate()
            .map(|(i, &c)| GradientStop {
                ratio: i as f64 / (colors.len() - 1) as f64,
                color: Rgba::opaque((c >> 16) as u8, (c >> 8) as u8, c as u8),
            })
            .collect(),
        ..Gradient::default()
    })
}

#[test]
fn styles_come_from_the_keyframe_edges_under_each_contour() {
    // Two squares (red, blue) to one circle-ish square (green): both
    // contours end on it, as in styles/two_one, whatever their indices say.
    let env = Env::new();
    let mut ctx = env.ctx();
    let red = square(0.0, 0.0, 400.0, Rgba::opaque(255, 0, 0));
    let mut blue = square(1000.0, 0.0, 400.0, Rgba::opaque(0, 0, 255));
    blue.fills = vec![fill_stops(&[0x0000FF, 0x000080])];
    let green = square(400.0, 0.0, 600.0, Rgba::opaque(0, 204, 0));
    let mut s1 = segment(&corners(0.0, 0.0, 400.0), &corners(400.0, 0.0, 600.0), true);
    let mut s2 = segment(
        &corners(1000.0, 0.0, 400.0),
        &corners(400.0, 0.0, 600.0),
        true,
    );
    // Indices that would say otherwise are ignored.
    s1.fill_index = [7, 7];
    s2.fill_index = [0, 0];
    let tag = morph_tag(
        &mut ctx,
        &tween_with(vec![s1, s2]),
        vec![red, blue],
        vec![green],
    )
    .expect("a morph");
    assert_eq!(tag.start.fill_styles.len(), 2);
    assert_eq!(
        tag.start.fill_styles[0],
        SwfFill::Color(Color::from_rgb(0xFF0000, 255))
    );
    assert!(matches!(
        tag.start.fill_styles[1],
        SwfFill::LinearGradient(_)
    ));
    // Solid green became a gradient to pair with the blue gradient.
    assert_eq!(
        tag.end.fill_styles[0],
        SwfFill::Color(Color::from_rgb(0x00CC00, 255))
    );
    assert!(matches!(tag.end.fill_styles[1], SwfFill::LinearGradient(_)));
    let (changes, _) = layout(&tag.start.shape);
    assert_eq!(changes[1].1, Some(2));
}

#[test]
fn a_hole_contour_takes_the_fill_around_it() {
    let outer = corners(0.0, 0.0, 1000.0);
    // The hole runs the other way (counter-clockwise on screen).
    let hole = vec![
        (300.0, 300.0),
        (300.0, 700.0),
        (700.0, 700.0),
        (700.0, 300.0),
    ];
    let mut donut = square(0.0, 0.0, 1000.0, Rgba::opaque(10, 20, 30));
    let mut path = vec![PathCmd::MoveTo(Pt::new(300.0, 300.0))];
    for &(x, y) in hole[1..].iter().chain(&hole[..1]) {
        path.push(PathCmd::LineTo(Pt::new(x, y)));
    }
    donut.edges.push(Edge {
        fill0: 0,
        fill1: 1,
        stroke: 0,
        path,
    });
    let env = Env::new();
    let mut ctx = env.ctx();
    let tag = morph_tag(
        &mut ctx,
        &tween_with(vec![
            segment(&outer, &outer, true),
            segment(&hole, &hole, true),
        ]),
        vec![donut.clone()],
        vec![donut],
    )
    .expect("a morph");
    assert_eq!(
        tag.start.fill_styles.len(),
        1,
        "both contours are the one fill"
    );
}

#[test]
fn stale_or_missing_data_is_replaced_by_our_matching() {
    let env = Env::new();
    let mut ctx = env.ctx();
    let a = square(0.0, 0.0, 400.0, Rgba::BLACK);
    let b = polygon(
        &[(1000.0, 0.0), (1600.0, 600.0), (400.0, 600.0)],
        Rgba::WHITE,
    );
    // Data stored for other keyframes.
    let stale = tween_with(vec![segment(
        &corners(0.0, 0.0, 999.0),
        &corners(0.0, 0.0, 999.0),
        true,
    )]);
    for tween in [stale, ShapeTween::default()] {
        let tag = morph_tag(&mut ctx, &tween, vec![a.clone()], vec![b.clone()]).expect("a morph");
        let diags = ctx.take_diagnostics();
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(diags[0].message.contains("will not equal Flash's"));
        let (_, na) = layout(&tag.start.shape);
        let (_, nb) = layout(&tag.end.shape);
        assert_eq!(na, nb);
        assert!(na >= 4);
        assert_eq!(tag.start.fill_styles.len(), 1);
        assert_eq!(
            tag.end.fill_styles,
            [SwfFill::Color(Color::from_rgb(0xFFFFFF, 255))]
        );
    }
}

/// The corners a side of a contour visits.
fn visits(quads: &[super::Quad]) -> Vec<(i64, i64)> {
    quads
        .iter()
        .map(|q| (q[0].x.round() as i64, q[0].y.round() as i64))
        .collect()
}

#[test]
fn our_matching_equalises_counts_and_keeps_corners() {
    let a = square(0.0, 0.0, 400.0, Rgba::BLACK);
    let b = polygon(&[(0.0, 0.0), (600.0, 0.0), (300.0, 600.0)], Rgba::BLACK);
    let segs = correspond(&[a], &[b], &[]).expect("small");
    assert_eq!(segs.len(), 1);
    assert!(segs[0].is_fill());
    let (qa, qb) = sides(&segs[0]);
    assert_eq!(qa.len(), qb.len());
    let va = visits(&qa);
    for c in [(0, 0), (400, 0), (400, 400), (0, 400)] {
        assert!(va.contains(&c), "corner {c:?} kept: {va:?}");
    }
    let vb = visits(&qb);
    for c in [(0, 0), (600, 0), (300, 600)] {
        assert!(vb.contains(&c), "corner {c:?} kept: {vb:?}");
    }
    // Both contours start at their top-left corners.
    assert_eq!((va[0], vb[0]), ((0, 0), (0, 0)));
}

#[test]
fn a_hint_sets_where_the_contours_start() {
    let a = square(0.0, 0.0, 400.0, Rgba::BLACK);
    let b = square(0.0, 0.0, 400.0, Rgba::BLACK);
    let hint = MorphHint {
        start: Pt::new(400.0, 200.0),
        end: Pt::new(0.0, 400.0),
    };
    let segs = correspond(&[a], &[b], &[hint]).expect("small");
    let (qa, qb) = sides(&segs[0]);
    assert_eq!(visits(&qa)[0], (400, 200));
    assert_eq!(visits(&qb)[0], (0, 400));
    assert_eq!(qa.len(), qb.len());
}

#[test]
fn only_the_first_26_hints_count() {
    let a = square(0.0, 0.0, 400.0, Rgba::BLACK);
    let b = square(0.0, 0.0, 400.0, Rgba::BLACK);
    let far = MorphHint {
        start: Pt::new(9000.0, 9000.0),
        end: Pt::new(9000.0, 9000.0),
    };
    let on = MorphHint {
        start: Pt::new(400.0, 200.0),
        end: Pt::new(0.0, 400.0),
    };
    let starts = |hints: &[MorphHint]| {
        let segs =
            correspond(std::slice::from_ref(&a), std::slice::from_ref(&b), hints).expect("small");
        let (qa, qb) = sides(&segs[0]);
        (visits(&qa)[0], visits(&qb)[0])
    };
    // Flash names hints a to z: a 27th is ignored, a 26th counts.
    let mut hints = vec![far; 26];
    hints.push(on);
    assert_eq!(starts(&hints), ((0, 0), (0, 0)));
    hints.remove(0);
    assert_eq!(starts(&hints), ((400, 200), (0, 400)));
    // A flood of hints on a large contour pair costs no more than 26 (all
    // 20,000 once took minutes).
    let ring: Vec<(f64, f64)> = (0..3000)
        .map(|i| {
            let t = f64::from(i) * std::f64::consts::TAU / 3000.0;
            (30_000.0 * t.cos(), 30_000.0 * t.sin())
        })
        .collect();
    let big = polygon(&ring, Rgba::BLACK);
    let flood: Vec<MorphHint> = ring
        .iter()
        .cycle()
        .take(20_000)
        .map(|&(x, y)| MorphHint {
            start: Pt::new(x, y),
            end: Pt::new(x, y),
        })
        .collect();
    let started = std::time::Instant::now();
    let segs = correspond(
        std::slice::from_ref(&big),
        std::slice::from_ref(&big),
        &flood,
    )
    .expect("within the size limit");
    let took = started.elapsed();
    assert!(took.as_secs() < 30, "matching took {took:?}");
    assert_eq!(segs.len(), 1);
}

#[test]
fn several_contours_pair_in_order_and_reuse_the_last() {
    let a = vec![
        square(0.0, 0.0, 100.0, Rgba::BLACK),
        square(500.0, 0.0, 100.0, Rgba::BLACK),
    ];
    let mut line = Shape {
        strokes: vec![StrokeStyle::default()],
        ..Shape::default()
    };
    line.edges.push(Edge {
        stroke: 1,
        path: vec![
            PathCmd::MoveTo(Pt::new(0.0, 0.0)),
            PathCmd::LineTo(Pt::new(100.0, 100.0)),
        ],
        ..Edge::default()
    });
    let b = vec![square(200.0, 0.0, 300.0, Rgba::WHITE), line];
    let segs = correspond(&a, &b, &[]).expect("small");
    // The stroke first (it shrinks to nothing on the start side), then two
    // fills that both end on the one square.
    assert_eq!(
        segs.iter().map(MorphSegment::is_fill).collect::<Vec<_>>(),
        [false, true, true]
    );
    let (qa, _) = sides(&segs[0]);
    assert!(qa.iter().flatten().all(|p| *p == Pt::new(50.0, 50.0)));
    assert_eq!(sides(&segs[1]).1, sides(&segs[2]).1);
}

#[test]
fn keyframes_that_cannot_morph_are_reported() {
    let env = Env::new();
    let mut ctx = env.ctx();
    let s = square(0.0, 0.0, 400.0, Rgba::BLACK);
    let o = Origin::default();
    let t = ShapeTween::default();
    let group = Element::Group(Group {
        matrix: None,
        members: vec![Element::Shape(s.clone())],
    });
    let cases: Vec<(Vec<Element>, Vec<Element>, &str)> = vec![
        (vec![group], vec![Element::Shape(s.clone())], "a group"),
        (
            vec![Element::Shape(s.clone())],
            Vec::new(),
            "nothing to draw",
        ),
        (
            vec![Element::Shape(s.clone())],
            vec![Element::Shape(Shape::default())],
            "nothing to draw",
        ),
    ];
    for (frame, (a, b, why)) in (0..).zip(cases) {
        let o = Origin {
            frame: Some(frame),
            ..o.clone()
        };
        assert!(define_morph(&mut ctx, &t, &a, &b, &o).is_none());
        let d = ctx.take_diagnostics();
        assert_eq!(d.len(), 1, "{d:?}");
        assert!(
            d[0].message.contains("keyframes only") && d[0].message.contains(why),
            "{}",
            d[0].message
        );
    }
}

#[test]
fn hostile_correspondences_never_panic() {
    let env = Env::new();
    let mut ctx = env.ctx();
    let a = vec![Element::Shape(square(0.0, 0.0, 400.0, Rgba::BLACK))];
    let bad = |p: Pt| MorphCurve {
        control_a: p,
        anchor_a: p,
        control_b: p,
        anchor_b: p,
        is_line: false,
    };
    let cases = [
        // No contours, contours without edges.
        Vec::new(),
        vec![MorphSegment::default()],
        // NaN, infinite and huge points.
        vec![MorphSegment {
            curves: vec![bad(Pt::new(f64::NAN, 0.0))],
            ..MorphSegment::default()
        }],
        vec![MorphSegment {
            curves: vec![bad(Pt::new(f64::INFINITY, 1e300))],
            ..MorphSegment::default()
        }],
        // Long edges, split to fit the record format.
        vec![MorphSegment {
            curves: vec![bad(Pt::new(3e6, -3e6)), bad(Pt::new(0.0, 0.0))],
            ..MorphSegment::default()
        }],
    ];
    for segments in cases {
        let t = tween_with(segments);
        let _ = define_morph(&mut ctx, &t, &a, &a, &Origin::default());
    }
    // A keyframe whose edges hold NaN.
    let mut nan = square(0.0, 0.0, 400.0, Rgba::BLACK);
    nan.edges[0].path.push(PathCmd::QuadTo(
        Pt::new(f64::NAN, 1.0),
        Pt::new(2.0, f64::INFINITY),
    ));
    let n = vec![Element::Shape(nan)];
    let _ = define_morph(&mut ctx, &ShapeTween::default(), &n, &a, &Origin::default());
    let _ = define_morph(&mut ctx, &ShapeTween::default(), &a, &n, &Origin::default());
}

#[test]
fn computed_correspondences_have_a_size_limit() {
    // Thousands of squares against one many-sided polygon: each square
    // would pair with the polygon.
    let many: Vec<Shape> = (0..3000)
        .map(|i| square(f64::from(i) * 10.0, 0.0, 5.0, Rgba::BLACK))
        .collect();
    let ring: Vec<(f64, f64)> = (0..100)
        .map(|i| {
            let a = f64::from(i) * std::f64::consts::TAU / 100.0;
            (1000.0 * a.cos(), 1000.0 * a.sin())
        })
        .collect();
    let big = polygon(&ring, Rgba::WHITE);
    let err = correspond(&many, std::slice::from_ref(&big), &[]).expect_err("too large");
    assert!(err.contains("edges"), "{err}");
}

#[test]
fn large_contours_are_matched_in_linear_time() {
    // Two closed contours of 30,000 vertices (a traced bitmap has such
    // shapes). Choosing where the end contour starts once measured the
    // contour's box for every comparison: minutes in a debug build.
    let ring = |r: f64| -> Vec<(f64, f64)> {
        (0..30_000)
            .map(|i| {
                let a = f64::from(i) * std::f64::consts::TAU / 30_000.0;
                (r * a.cos(), r * a.sin())
            })
            .collect()
    };
    let a = polygon(&ring(40_000.0), Rgba::BLACK);
    let b = polygon(&ring(30_000.0), Rgba::WHITE);
    let started = std::time::Instant::now();
    let segs = correspond(&[a], &[b], &[]).expect("within the size limit");
    let took = started.elapsed();
    assert!(took.as_secs() < 30, "matching took {took:?}");
    assert_eq!(segs.len(), 1);
    let (qa, qb) = sides(&segs[0]);
    assert_eq!(qa.len(), qb.len());
    assert!(qa.len() >= 30_000);
    // Both start at the vertex on the right (the first of each ring).
    assert_eq!((visits(&qa)[0], visits(&qb)[0]), ((40_000, 0), (30_000, 0)));
}

#[test]
fn long_edges_are_split_on_both_sides() {
    let env = Env::new();
    let mut ctx = env.ctx();
    let wide = |w: f64| square(0.0, 0.0, w, Rgba::BLACK);
    let seg = segment(
        &corners(0.0, 0.0, 200_000.0),
        &corners(0.0, 0.0, 100.0),
        true,
    );
    let tag = morph_tag(
        &mut ctx,
        &tween_with(vec![seg]),
        vec![wide(200_000.0)],
        vec![wide(100.0)],
    )
    .expect("a morph");
    let (_, na) = layout(&tag.start.shape);
    let (_, nb) = layout(&tag.end.shape);
    assert_eq!(na, nb);
    assert_eq!(na, 16, "each 200000-twip side in four pieces");
}

// Publishing end to end: what the display list writes for morphs.

fn kf(index: u32, duration: u32, shapes: Vec<Shape>, tween: Option<ShapeTween>) -> Frame {
    Frame {
        index,
        duration,
        elements: shapes.into_iter().map(Element::Shape).collect(),
        tween: tween.map_or(Tween::None, Tween::Shape),
        ..Frame::default()
    }
}

fn one_layer_doc(frames: Vec<Frame>) -> Document {
    Document {
        scenes: vec![Timeline {
            name: "Scene 1".into(),
            layers: vec![Layer {
                name: "art".into(),
                frames,
                ..Layer::default()
            }],
        }],
        ..Document::default()
    }
}

/// Root tags per frame as short strings, with ratios.
fn frames_of(doc: &Document) -> (Vec<Vec<String>>, Vec<String>) {
    let fonts = FontLibrary::embedded_only();
    let as2 = Compiler::new(Default::default());
    let out = publish(
        doc,
        &PublishOptions {
            mode: BuildMode::Release,
            compress: false,
        },
        &fonts,
        &as2,
    );
    let diags = out.diagnostics.iter().map(ToString::to_string).collect();
    let bytes = out.swf.expect("swf");
    let buf = swf::decompress_swf(&bytes[..]).expect("decompress");
    let parsed = swf::parse_swf(&buf).expect("parse");
    let mut all = vec![Vec::new()];
    let walk = |tags: &[Tag<'_>], all: &mut Vec<Vec<String>>| {
        for t in tags {
            let s = match t {
                Tag::ShowFrame => {
                    all.push(Vec::new());
                    continue;
                }
                Tag::PlaceObject(p) => {
                    let what = match p.action {
                        PlaceObjectAction::Place(id) => format!("place {} #{id}", p.depth),
                        PlaceObjectAction::Replace(id) => format!("replace {} #{id}", p.depth),
                        PlaceObjectAction::Modify => format!("modify {}", p.depth),
                    };
                    match p.ratio {
                        Some(r) => format!("{what} ratio={r}"),
                        None => what,
                    }
                }
                Tag::RemoveObject(r) => format!("remove {}", r.depth),
                Tag::DefineShape(s) => format!("shape #{}", s.id),
                Tag::DefineMorphShape(m) => format!("morph{} #{}", m.version, m.id),
                _ => continue,
            };
            if let Some(last) = all.last_mut() {
                last.push(s);
            }
        }
    };
    walk(&parsed.tags, &mut all);
    all.pop();
    (all, diags)
}

fn stored(a: &[(f64, f64)], b: &[(f64, f64)]) -> ShapeTween {
    tween_with(vec![segment(a, b, true)])
}

#[test]
fn a_morph_is_placed_then_moved_by_ratio_then_replaced_by_its_end() {
    let doc = one_layer_doc(vec![
        kf(
            0,
            4,
            vec![square(0.0, 0.0, 400.0, Rgba::BLACK)],
            Some(stored(
                &corners(0.0, 0.0, 400.0),
                &corners(100.0, 0.0, 800.0),
            )),
        ),
        kf(4, 2, vec![square(100.0, 0.0, 800.0, Rgba::WHITE)], None),
        kf(6, 1, Vec::new(), None),
    ]);
    let (frames, diags) = frames_of(&doc);
    assert!(diags.is_empty(), "{diags:?}");
    assert_eq!(frames[0], ["morph1 #1", "place 1 #1"]);
    assert_eq!(frames[1], ["modify 1 ratio=16384"]);
    assert_eq!(frames[2], ["modify 1 ratio=32768"]);
    assert_eq!(frames[3], ["modify 1 ratio=49152"]);
    assert_eq!(frames[4], ["remove 1", "shape #2", "place 1 #2"]);
    assert!(frames[5].is_empty());
    assert_eq!(frames[6], ["remove 1"]);
}

#[test]
fn chained_tweens_swap_morphs_with_ratio_zero() {
    let sq = |x: f64, s: f64| square(x, 0.0, s, Rgba::BLACK);
    let doc = one_layer_doc(vec![
        kf(
            0,
            2,
            vec![sq(0.0, 400.0)],
            Some(stored(&corners(0.0, 0.0, 400.0), &corners(0.0, 0.0, 800.0))),
        ),
        kf(
            2,
            2,
            vec![sq(0.0, 800.0)],
            Some(stored(
                &corners(0.0, 0.0, 800.0),
                &corners(400.0, 0.0, 200.0),
            )),
        ),
        kf(4, 1, vec![sq(400.0, 200.0)], None),
    ]);
    let (frames, diags) = frames_of(&doc);
    assert!(diags.is_empty(), "{diags:?}");
    assert_eq!(frames[1], ["modify 1 ratio=32768"]);
    assert_eq!(frames[2], ["morph1 #2", "replace 1 #2 ratio=0"]);
    assert_eq!(frames[3], ["modify 1 ratio=32768"]);
    assert_eq!(frames[4], ["remove 1", "shape #3", "place 1 #3"]);
}

#[test]
fn a_looping_graphic_places_its_morph_again_without_a_ratio() {
    let mut doc = one_layer_doc(vec![Frame {
        index: 0,
        duration: 6,
        elements: vec![Element::Instance(SymbolInstance {
            library_item: "g".into(),
            kind: SymbolKind::Graphic,
            graphic: Some(GraphicPlayback::default()),
            ..SymbolInstance::default()
        })],
        ..Frame::default()
    }]);
    std::sync::Arc::make_mut(&mut doc.library).symbols.insert(
        "g".into(),
        Symbol {
            name: "g".into(),
            kind: SymbolKind::Graphic,
            timeline: Timeline {
                name: "g".into(),
                layers: vec![Layer {
                    name: "m".into(),
                    frames: vec![
                        kf(
                            0,
                            2,
                            vec![square(0.0, 0.0, 400.0, Rgba::BLACK)],
                            Some(stored(&corners(0.0, 0.0, 400.0), &corners(0.0, 0.0, 200.0))),
                        ),
                        kf(2, 1, vec![square(0.0, 0.0, 200.0, Rgba::BLACK)], None),
                    ],
                    ..Layer::default()
                }],
            },
            ..Symbol::default()
        },
    );
    let (frames, diags) = frames_of(&doc);
    assert!(diags.is_empty(), "{diags:?}");
    assert_eq!(frames[0], ["morph1 #1", "place 1 #1"]);
    assert_eq!(frames[1], ["modify 1 ratio=32768"]);
    assert_eq!(frames[2], ["remove 1", "shape #2", "place 1 #2"]);
    assert_eq!(frames[3], ["remove 1", "place 1 #1"]);
}

#[test]
fn a_tween_without_a_next_keyframe_or_with_a_group_shows_keyframes() {
    let group = Element::Group(Group {
        matrix: None,
        members: vec![Element::Shape(square(0.0, 0.0, 400.0, Rgba::BLACK))],
    });
    let mut with_group = kf(2, 2, Vec::new(), Some(ShapeTween::default()));
    with_group.elements = vec![group];
    let doc = one_layer_doc(vec![
        kf(
            0,
            2,
            vec![square(0.0, 0.0, 400.0, Rgba::BLACK)],
            Some(ShapeTween::default()),
        ),
        with_group,
        kf(
            4,
            1,
            vec![square(0.0, 0.0, 300.0, Rgba::BLACK)],
            Some(ShapeTween::default()),
        ),
    ]);
    let (frames, diags) = frames_of(&doc);
    // Frame 0 has a group at its end, frame 2 holds one, and the last
    // tween has nothing after it.
    assert_eq!(diags.len(), 3, "{diags:?}");
    assert!(frames.iter().flatten().all(|t| !t.starts_with("morph")));
}

#[test]
fn a_shape_tween_on_a_mask_layer_masks_with_its_morph() {
    let mut doc = one_layer_doc(vec![
        kf(
            0,
            3,
            vec![square(0.0, 0.0, 400.0, Rgba::BLACK)],
            Some(stored(&corners(0.0, 0.0, 400.0), &corners(0.0, 0.0, 800.0))),
        ),
        kf(3, 1, vec![square(0.0, 0.0, 800.0, Rgba::BLACK)], None),
    ]);
    doc.scenes[0].layers[0].kind = jazari_xfl::model::LayerKind::Mask;
    doc.scenes[0].layers.push(Layer {
        name: "masked".into(),
        parent: Some(0),
        frames: vec![kf(0, 4, vec![square(0.0, 0.0, 2000.0, Rgba::WHITE)], None)],
        ..Layer::default()
    });
    let fonts = FontLibrary::embedded_only();
    let as2 = Compiler::new(Default::default());
    let out = publish(&doc, &PublishOptions::default(), &fonts, &as2);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let bytes = out.swf.expect("swf");
    let buf = swf::decompress_swf(&bytes[..]).expect("decompress");
    let parsed = swf::parse_swf(&buf).expect("parse");
    let morphs: Vec<CharacterId> = parsed
        .tags
        .iter()
        .filter_map(|t| match t {
            Tag::DefineMorphShape(m) => Some(m.id),
            _ => None,
        })
        .collect();
    assert_eq!(morphs.len(), 1);
    // The mask sits below the masked layer and clips up to its depth.
    let clip = parsed.tags.iter().find_map(|t| match t {
        Tag::PlaceObject(p) if p.action == PlaceObjectAction::Place(morphs[0]) => {
            Some((p.depth, p.clip_depth))
        }
        _ => None,
    });
    assert_eq!(clip, Some((1, Some(2))), "the morph clips the masked layer");
}
