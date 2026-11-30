//! Hostile and extreme documents, built in code: the publisher must finish
//! quickly, never panic, never overflow the stack, and keep what it can.
//! Each test documents the defect it guards against.

use std::sync::mpsc;
use std::time::Duration;

use jazari_publish::{BuildMode, PublishOptions, PublishOutput, Severity, publish};
use jazari_xfl::Document;
use jazari_xfl::model::{
    ColorEffect, Edge, Element, FillStyle, Frame, GraphicPlayback, Layer, LayerKind, Matrix,
    PathCmd, Pt, Rgba, Shape, Symbol, SymbolInstance, SymbolKind, Timeline,
};
use swf::{PlaceObjectAction, Tag};

fn square(size: f64) -> Element {
    Element::Shape(Shape {
        fills: vec![FillStyle::Solid(Rgba::opaque(200, 0, 0))],
        edges: vec![Edge {
            fill0: 0,
            fill1: 1,
            stroke: 0,
            path: vec![
                PathCmd::MoveTo(Pt::new(0.0, 0.0)),
                PathCmd::LineTo(Pt::new(size, 0.0)),
                PathCmd::LineTo(Pt::new(size, size)),
                PathCmd::LineTo(Pt::new(0.0, size)),
                PathCmd::LineTo(Pt::new(0.0, 0.0)),
            ],
        }],
        ..Shape::default()
    })
}

fn inst(item: &str, kind: SymbolKind) -> SymbolInstance {
    SymbolInstance {
        library_item: item.to_owned(),
        kind,
        graphic: (kind == SymbolKind::Graphic).then(GraphicPlayback::default),
        ..SymbolInstance::default()
    }
}

fn kf(index: u32, duration: u32, elements: Vec<Element>) -> Frame {
    Frame {
        index,
        duration,
        elements,
        ..Frame::default()
    }
}

fn layer(name: &str, frames: Vec<Frame>) -> Layer {
    Layer {
        name: name.to_owned(),
        frames,
        ..Layer::default()
    }
}

fn doc(layers: Vec<Layer>) -> Document {
    Document {
        scenes: vec![Timeline {
            name: "Scene 1".into(),
            layers,
        }],
        ..Document::default()
    }
}

fn add_symbol(doc: &mut Document, name: &str, kind: SymbolKind, layers: Vec<Layer>) {
    std::sync::Arc::make_mut(&mut doc.library).symbols.insert(
        name.to_owned(),
        Symbol {
            name: name.to_owned(),
            kind,
            timeline: Timeline {
                name: name.to_owned(),
                layers,
            },
            ..Symbol::default()
        },
    );
}

/// Publishes on a thread with `stack` bytes of stack (1 MiB is the
/// Windows main-thread size the CLI runs with) and fails the test when it
/// takes longer than `limit`.
fn publish_bounded(doc: Document, stack: usize, limit: Duration) -> PublishOutput {
    publish_bounded_with(doc, stack, limit, Default::default())
}

/// [`publish_bounded`] with these AS2 compiler options.
fn publish_bounded_with(
    doc: Document,
    stack: usize,
    limit: Duration,
    options: jazari_as2::CompilerOptions,
) -> PublishOutput {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || {
            let fonts = jazari_text::FontLibrary::embedded_only();
            let as2 = jazari_as2::Compiler::new(options);
            let out = publish(
                &doc,
                &PublishOptions {
                    mode: BuildMode::Release,
                    compress: false,
                },
                &fonts,
                &as2,
            );
            let _ = tx.send(out);
        })
        .expect("spawn");
    rx.recv_timeout(limit)
        .unwrap_or_else(|_| panic!("publish did not finish within {limit:?} (or crashed)"))
}

fn errors(out: &PublishOutput) -> Vec<String> {
    out.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(ToString::to_string)
        .collect()
}

fn parsed_tags(out: &PublishOutput, f: impl FnOnce(&[Tag<'_>])) {
    let bytes = out.swf.as_ref().expect("swf");
    let buf = swf::decompress_swf(&bytes[..]).expect("decompress");
    let parsed = swf::parse_swf(&buf).expect("parse");
    f(&parsed.tags);
}

/// `levels` graphic symbols, each holding `fan` instances of the next; the
/// last holds `leaf`. Flattening visits fan^levels instances per frame
/// unless the planner prunes what cannot be placed.
fn fan_out(fan: usize, levels: usize, leaf: Vec<Element>) -> Document {
    let mut d = doc(vec![layer(
        "l",
        vec![kf(
            0,
            2,
            vec![Element::Instance(inst("G0", SymbolKind::Graphic))],
        )],
    )]);
    for lv in 0..levels {
        let elements = if lv + 1 == levels {
            leaf.clone()
        } else {
            (0..fan)
                .map(|_| Element::Instance(inst(&format!("G{}", lv + 1), SymbolKind::Graphic)))
                .collect()
        };
        add_symbol(
            &mut d,
            &format!("G{lv}"),
            SymbolKind::Graphic,
            vec![layer("l", vec![kf(0, 1, elements)])],
        );
    }
    d
}

/// Exponential flattening with content: 12^7 shapes would need far more
/// than 16383 depths. Everything past the last depth is left out, so the
/// planner must stop there instead of visiting every instance.
#[test]
fn exponential_graphic_nesting_with_content_finishes() {
    let d = fan_out(12, 8, vec![square(10.0)]);
    let out = publish_bounded(d, 8 << 20, Duration::from_secs(60));
    assert!(out.swf.is_some());
    assert!(
        errors(&out).iter().any(|e| e.contains("depths")),
        "{:?}",
        errors(&out)
    );
}

/// Exponential flattening of empty graphics: nothing takes a depth, so a
/// depth limit alone does not stop the walk.
#[test]
fn exponential_graphic_nesting_without_content_finishes() {
    let d = fan_out(12, 9, Vec::new());
    let out = publish_bounded(d, 8 << 20, Duration::from_secs(60));
    assert!(out.swf.is_some());
}

/// A chain of movie clips as deep as the nesting limit allows, published
/// on a 1 MiB stack (the Windows main thread, where the CLI publishes).
#[test]
fn deep_movie_clip_nesting_fits_a_small_stack() {
    let levels = 80;
    let mut d = doc(vec![layer(
        "l",
        vec![kf(
            0,
            1,
            vec![Element::Instance(inst("M0", SymbolKind::MovieClip))],
        )],
    )]);
    for lv in 0..levels {
        let elements = if lv + 1 == levels {
            vec![square(10.0)]
        } else {
            vec![
                square(5.0),
                Element::Instance(inst(&format!("M{}", lv + 1), SymbolKind::MovieClip)),
            ]
        };
        add_symbol(
            &mut d,
            &format!("M{lv}"),
            SymbolKind::MovieClip,
            vec![layer("l", vec![kf(0, 1, elements)])],
        );
    }
    let out = publish_bounded(d, 1 << 20, Duration::from_secs(60));
    assert!(out.swf.is_some());
}

/// Movie clips and graphics alternating: each kind has its own nesting
/// guard, so together they nest twice as deep.
#[test]
fn deep_mixed_nesting_fits_a_small_stack() {
    let levels = 140;
    let mut d = doc(vec![layer(
        "l",
        vec![kf(
            0,
            1,
            vec![Element::Instance(inst("S0", SymbolKind::MovieClip))],
        )],
    )]);
    for lv in 0..levels {
        let kind = if lv % 2 == 0 {
            SymbolKind::MovieClip
        } else {
            SymbolKind::Graphic
        };
        let next_kind = if lv % 2 == 0 {
            SymbolKind::Graphic
        } else {
            SymbolKind::MovieClip
        };
        let elements = if lv + 1 == levels {
            vec![square(10.0)]
        } else {
            vec![Element::Instance(inst(&format!("S{}", lv + 1), next_kind))]
        };
        add_symbol(
            &mut d,
            &format!("S{lv}"),
            kind,
            vec![layer("l", vec![kf(0, 1, elements)])],
        );
    }
    let out = publish_bounded(d, 1 << 20, Duration::from_secs(60));
    assert!(out.swf.is_some());
}

/// Extreme but finite instance properties must be clamped to what the SWF
/// fields hold, not make the whole placement fail its round trip: matrix
/// scale fields have at most 31 bits, colour transform fields 15.
#[test]
fn extreme_instance_values_are_clamped_not_dropped() {
    let mut big = inst("mc", SymbolKind::MovieClip);
    big.name = Some("big_mc".into());
    big.matrix = Matrix {
        a: 1e7,
        b: -1e7,
        c: f64::INFINITY,
        d: f64::NAN,
        tx: 1e12,
        ty: -1e12,
    };
    let mut bright = inst("mc", SymbolKind::MovieClip);
    bright.name = Some("bright_mc".into());
    bright.color = ColorEffect {
        mult: [100.0, -100.0, 1.0, 1e9],
        add: [1e6, -1e6, 0.0, 0.0],
    };
    let mut d = doc(vec![
        layer("a", vec![kf(0, 1, vec![Element::Instance(big)])]),
        layer("b", vec![kf(0, 1, vec![Element::Instance(bright)])]),
    ]);
    add_symbol(
        &mut d,
        "mc",
        SymbolKind::MovieClip,
        vec![layer("l", vec![kf(0, 1, vec![square(10.0)])])],
    );
    let out = publish_bounded(d, 8 << 20, Duration::from_secs(60));
    assert!(errors(&out).is_empty(), "{:?}", errors(&out));
    parsed_tags(&out, |tags| {
        let names: Vec<String> = tags
            .iter()
            .filter_map(|t| match t {
                Tag::PlaceObject(p) => p.name.map(|n| n.to_str_lossy(swf::UTF_8).into_owned()),
                _ => None,
            })
            .collect();
        assert_eq!(names, ["bright_mc", "big_mc"]);
    });
}

/// A movie clip placed again after a blank keyframe is a new instance.
/// Flash 8 marks such placements with `ratio` = the frame number (the
/// `scenes` fixture: the dot clip re-placed at root frame 4 has ratio 4),
/// and players compare ratios to decide whether an instance survives a
/// backwards goto. Without it a rewinding goto keeps the later instance.
#[test]
fn movie_clips_placed_after_frame_one_carry_their_frame_as_ratio() {
    let mut d = doc(vec![layer(
        "l",
        vec![
            kf(
                0,
                2,
                vec![Element::Instance(inst("mc", SymbolKind::MovieClip))],
            ),
            kf(2, 1, Vec::new()),
            kf(
                3,
                2,
                vec![
                    Element::Instance(inst("mc", SymbolKind::MovieClip)),
                    square(4.0),
                ],
            ),
        ],
    )]);
    add_symbol(
        &mut d,
        "mc",
        SymbolKind::MovieClip,
        vec![layer("l", vec![kf(0, 1, vec![square(10.0)])])],
    );
    let out = publish_bounded(d, 8 << 20, Duration::from_secs(60));
    assert!(errors(&out).is_empty(), "{:?}", errors(&out));
    parsed_tags(&out, |tags| {
        let mut frame = 0u32;
        let mut seen = Vec::new();
        for t in tags {
            match t {
                Tag::ShowFrame => frame += 1,
                Tag::PlaceObject(p) => {
                    if let PlaceObjectAction::Place(_) = p.action {
                        seen.push((frame, p.depth, p.ratio));
                    }
                }
                _ => {}
            }
        }
        // The clip at frame 0 (no ratio) and frame 3 (ratio 3, above the
        // raw square, which Flash draws underneath); shapes never carry one.
        assert_eq!(seen, [(0, 1, None), (3, 1, None), (3, 2, Some(3))]);
    });
}

/// A mask layer inside a button: DefineButton2 records cannot clip, so the
/// mask must not be drawn as ordinary content over the button.
#[test]
fn masks_inside_buttons_are_not_drawn_as_content() {
    let mut d = doc(vec![layer(
        "l",
        vec![kf(
            0,
            1,
            vec![Element::Instance(inst("btn", SymbolKind::Button))],
        )],
    )]);
    let mask = Layer {
        name: "mask".into(),
        kind: LayerKind::Mask,
        frames: vec![kf(0, 1, vec![square(100.0)])],
        ..Layer::default()
    };
    let masked = Layer {
        name: "masked".into(),
        parent: Some(0),
        frames: vec![kf(0, 1, vec![square(30.0)])],
        ..Layer::default()
    };
    add_symbol(&mut d, "btn", SymbolKind::Button, vec![mask, masked]);
    let out = publish_bounded(d, 8 << 20, Duration::from_secs(60));
    parsed_tags(&out, |tags| {
        let records = tags
            .iter()
            .find_map(|t| match t {
                Tag::DefineButton2(b) => Some(b.records.len()),
                _ => None,
            })
            .expect("button");
        assert_eq!(records, 1, "only the masked square is drawn");
    });
    assert!(
        out.diagnostics
            .iter()
            .any(|d| d.message.contains("mask") && d.message.contains("button")),
        "{:?}",
        out.diagnostics
    );
}

/// More filters than the u8 count of PlaceObject3 holds: the placement is
/// kept with the first 255 instead of failing its round trip.
#[test]
fn too_many_filters_are_capped() {
    use jazari_xfl::model::{BlurFilter, Filter, FilterKind};
    let mut many = inst("mc", SymbolKind::MovieClip);
    many.name = Some("many_mc".into());
    many.filters = (0..300)
        .map(|_| Filter {
            enabled: true,
            kind: FilterKind::Blur(BlurFilter {
                blur_x: 4.0,
                blur_y: 4.0,
                quality: 1,
            }),
        })
        .collect();
    let mut d = doc(vec![layer(
        "a",
        vec![kf(0, 1, vec![Element::Instance(many)])],
    )]);
    add_symbol(
        &mut d,
        "mc",
        SymbolKind::MovieClip,
        vec![layer("l", vec![kf(0, 1, vec![square(10.0)])])],
    );
    let out = publish_bounded(d, 8 << 20, Duration::from_secs(60));
    assert!(errors(&out).is_empty(), "{:?}", errors(&out));
    parsed_tags(&out, |tags| {
        let n = tags.iter().find_map(|t| match t {
            Tag::PlaceObject(p) if p.name.is_some() => p.filters.as_ref().map(Vec::len),
            _ => None,
        });
        assert_eq!(n, Some(255));
    });
}

/// Text with absurd attributes and a very long line: every value is
/// clamped or reported, nothing panics, and the movie still reads back.
#[test]
fn absurd_text_is_reported_not_fatal() {
    use jazari_xfl::model::{TextAttrs, TextElement, TextKind, TextRun};
    let long: String = "abc ".repeat(20_000);
    let attrs = |size: f64, spacing: f64| TextAttrs {
        face: "Arial".into(),
        size,
        letter_spacing: spacing,
        line_spacing: f64::NAN,
        indent: f64::INFINITY,
        left_margin: -1e12,
        right_margin: f64::NAN,
        ..TextAttrs::default()
    };
    let text = |kind: TextKind, size: f64, spacing: f64, s: &str| {
        Element::Text(TextElement {
            kind,
            matrix: Matrix {
                a: f64::NAN,
                tx: 1e15,
                ..Matrix::IDENTITY
            },
            width: f64::INFINITY,
            height: -5.0,
            runs: vec![TextRun {
                text: s.to_owned(),
                attrs: attrs(size, spacing),
            }],
            name: Some("t".into()),
            max_chars: Some(u32::MAX),
            ..TextElement::default()
        })
    };
    let d = doc(vec![layer(
        "l",
        vec![kf(
            0,
            1,
            vec![
                text(TextKind::Static, 12.0, 0.0, &long),
                text(TextKind::Static, 1e9, 1e9, "big"),
                text(TextKind::Static, f64::NAN, f64::NAN, "nan\r\r\r"),
                text(TextKind::Dynamic, 1e9, -1e9, &long),
                text(TextKind::Input, f64::NAN, 0.0, "x"),
            ],
        )],
    )]);
    let out = publish_bounded(d, 8 << 20, Duration::from_secs(120));
    for d in &out.diagnostics {
        println!("{d}");
    }
    assert!(out.swf.is_some(), "{:?}", out.diagnostics);
}

/// 9-slice scaling is not published; that must be said, not silent.
#[test]
fn nine_slice_scaling_is_reported() {
    let mut d = doc(vec![layer(
        "l",
        vec![kf(
            0,
            1,
            vec![Element::Instance(inst("mc", SymbolKind::MovieClip))],
        )],
    )]);
    add_symbol(
        &mut d,
        "mc",
        SymbolKind::MovieClip,
        vec![layer("l", vec![kf(0, 1, vec![square(10.0)])])],
    );
    if let Some(sym) = std::sync::Arc::make_mut(&mut d.library)
        .symbols
        .get_mut("mc")
    {
        sym.scale9 = Some(jazari_xfl::model::Rect::default());
    }
    let out = publish_bounded(d, 8 << 20, Duration::from_secs(60));
    assert!(
        out.diagnostics
            .iter()
            .any(|d| d.severity == Severity::Warning && d.message.contains("9-slice")),
        "{:?}",
        out.diagnostics
    );
}

/// A stroked guide shape whose single edge runs through `points` (twips),
/// with curves when `curved`.
fn guide_shape(points: &[(f64, f64)], curved: bool) -> Element {
    let mut path = Vec::with_capacity(points.len());
    for (i, &(x, y)) in points.iter().enumerate() {
        let p = Pt::new(x, y);
        path.push(match (i, curved) {
            (0, _) => PathCmd::MoveTo(p),
            (_, false) => PathCmd::LineTo(p),
            (_, true) => PathCmd::QuadTo(Pt::new(x - 5.0, y + 7.0), p),
        });
    }
    Element::Shape(Shape {
        edges: vec![Edge {
            stroke: 1,
            path,
            ..Edge::default()
        }],
        ..Shape::default()
    })
}

/// Motion guides from hostile files: an empty path, a single point, NaN and
/// absurd coordinates, more segments than the bound, thousands of curves,
/// and a long tween on each. Publishing must finish quickly without a
/// panic; a guide it cannot use leaves a straight tween.
#[test]
fn degenerate_and_huge_motion_guides_are_bounded() {
    let n = jazari_xfl::model::MAX_GUIDE_SEGMENTS;
    let zigzag = |count: usize| -> Vec<(f64, f64)> {
        (0..=count)
            .map(|i| (i as f64 * 3.0, if i % 2 == 0 { 0.0 } else { 3.0 }))
            .collect()
    };
    let guides = vec![
        Vec::new(),
        vec![guide_shape(&[(0.0, 0.0)], false)],
        vec![guide_shape(&[(0.0, 0.0), (0.0, 0.0), (0.0, 0.0)], true)],
        vec![guide_shape(
            &[(0.0, 0.0), (f64::NAN, 5.0), (40.0, f64::INFINITY)],
            false,
        )],
        vec![guide_shape(
            &[(-1e300, 0.0), (1e300, 0.0), (0.0, 1e308)],
            false,
        )],
        vec![guide_shape(&zigzag(n + 10), false)],
        vec![guide_shape(&zigzag(n - 1), true)],
        // A star: every segment meets at the origin.
        (0..n / 2)
            .map(|i| {
                let a = i as f64 * 0.01;
                guide_shape(&[(0.0, 0.0), (900.0 * a.cos(), 900.0 * a.sin())], false)
            })
            .collect(),
    ];
    let mut layers = Vec::new();
    for (i, path) in guides.into_iter().enumerate() {
        let guide = layers.len();
        layers.push(Layer {
            kind: LayerKind::Guide,
            ..layer(&format!("guide {i}"), vec![kf(0, 400, path)])
        });
        let mut start = inst("mc", SymbolKind::MovieClip);
        start.matrix = Matrix::translate(0.0, 0.0);
        let mut end = start.clone();
        end.matrix = Matrix::translate(600.0, 0.0);
        let mut first = kf(0, 400, vec![Element::Instance(start)]);
        first.tween = jazari_xfl::model::Tween::Motion(Default::default());
        layers.push(Layer {
            parent: Some(guide),
            ..layer(
                &format!("guided {i}"),
                vec![first, kf(400, 1, vec![Element::Instance(end)])],
            )
        });
    }
    let mut d = doc(layers);
    add_symbol(
        &mut d,
        "mc",
        SymbolKind::MovieClip,
        vec![layer("l", vec![kf(0, 1, vec![square(10.0)])])],
    );
    let out = publish_bounded(d, 1 << 20, Duration::from_secs(120));
    assert!(errors(&out).is_empty(), "{:?}", errors(&out));
    // Every guided layer's clip moves on each of its 399 in-between frames
    // and onto its end keyframe. On the guide of absurd coordinates every
    // distance is NaN, so the tween is straight (it used to pass the
    // 80-twip test and be thrown to the path's far end, where it stood
    // still).
    parsed_tags(&out, |tags| {
        let moves = tags
            .iter()
            .filter(|t| {
                matches!(t, Tag::PlaceObject(p) if p.action == PlaceObjectAction::Modify
                    && p.matrix.is_some())
            })
            .count();
        assert_eq!(moves, 8 * 400, "{moves} moves");
    });
}

/// Many tweens on one guide at the segment bound, every segment joining the
/// same two vertices. The walk on such a guide is quadratic and its
/// flattened chords take megabytes; each tween used to pay both (150 tweens
/// took 94 s and 940 MB in a debug build), now the tweens of a guide
/// keyframe share its walk.
#[test]
fn tweens_on_one_huge_guide_share_its_walk() {
    let n = jazari_xfl::model::MAX_GUIDE_SEGMENTS;
    let mut path = Vec::with_capacity(2 * n);
    for i in 0..n {
        let (a, b) = if i % 2 == 0 {
            (Pt::new(0.0, 0.0), Pt::new(2000.0, 0.0))
        } else {
            (Pt::new(2000.0, 0.0), Pt::new(0.0, 0.0))
        };
        path.push(PathCmd::MoveTo(a));
        path.push(PathCmd::QuadTo(Pt::new(1000.0, 300.0 + i as f64 * 0.01), b));
    }
    let guide = Element::Shape(Shape {
        edges: vec![Edge {
            stroke: 1,
            path,
            ..Edge::default()
        }],
        ..Shape::default()
    });
    let tweens = 150;
    let mut frames = Vec::new();
    for k in 0..=tweens {
        let mut i = inst("mc", SymbolKind::MovieClip);
        // Alternately at either end of the guide, both on it.
        i.matrix = Matrix::translate(if k % 2 == 0 { 0.0 } else { 100.0 }, 0.0);
        let mut f = kf(
            2 * k,
            if k < tweens { 2 } else { 1 },
            vec![Element::Instance(i)],
        );
        if k < tweens {
            f.tween = jazari_xfl::model::Tween::Motion(Default::default());
        }
        frames.push(f);
    }
    let mut d = doc(vec![
        Layer {
            kind: LayerKind::Guide,
            ..layer("guide", vec![kf(0, 2 * tweens + 1, vec![guide])])
        },
        Layer {
            parent: Some(0),
            ..layer("guided", frames)
        },
    ]);
    add_symbol(
        &mut d,
        "mc",
        SymbolKind::MovieClip,
        vec![layer("l", vec![kf(0, 1, vec![square(10.0)])])],
    );
    let out = publish_bounded(d, 1 << 20, Duration::from_secs(60));
    assert!(errors(&out).is_empty(), "{:?}", errors(&out));
    // Each in-between frame is on the guide: on a curve, off the chord.
    parsed_tags(&out, |tags| {
        let off_chord = tags
            .iter()
            .filter(|t| {
                matches!(t, Tag::PlaceObject(p) if p.action == PlaceObjectAction::Modify
                    && p.matrix.is_some_and(|m| m.ty.get() != 0))
            })
            .count();
        assert_eq!(off_chord, tweens as usize, "{off_chord} guided frames");
    });
}

/// A long tween on a guide of curves at the segment bound, with a custom
/// ease that swings back and forth every frame. Each frame starts where the
/// previous one left the instance, and a frame whose progress went back
/// starts again from the start keyframe (`tween/guide.rs`): such a restart
/// must find its segment by a search, not by walking thousands of segments
/// cell by cell on every frame. The unit test
/// `a_step_measures_a_few_segments_however_far_it_goes` checks the search
/// (a walk cell by cell would still finish this tween within the bound, in
/// about 8 s); this test bounds the whole publish.
#[test]
fn a_swinging_ease_on_a_huge_curved_guide_is_bounded() {
    let n = jazari_xfl::model::MAX_GUIDE_SEGMENTS;
    let points: Vec<(f64, f64)> = (0..n).map(|i| (i as f64 * 3.0, 0.0)).collect();
    let end = points[n - 1].0;
    let frames = 4000;
    // A sawtooth of 1000 cubic pieces between 0.05 and 0.95.
    let swings = 1000;
    let mut curve = vec![[0.0, 0.05]];
    for i in 1..=swings {
        let (x0, y0) = (curve[curve.len() - 1][0], curve[curve.len() - 1][1]);
        let (x1, y1) = (
            i as f64 / swings as f64,
            if i % 2 == 0 { 0.05 } else { 0.95 },
        );
        curve.push([x0 + (x1 - x0) / 3.0, y0 + (y1 - y0) / 3.0]);
        curve.push([x0 + (x1 - x0) * 2.0 / 3.0, y0 + (y1 - y0) * 2.0 / 3.0]);
        curve.push([x1, y1]);
    }
    let mut start = inst("mc", SymbolKind::MovieClip);
    start.matrix = Matrix::translate(0.0, 0.0);
    let mut stop = start.clone();
    stop.matrix = Matrix::translate(end / 20.0, 0.0);
    let mut first = kf(0, frames, vec![Element::Instance(start)]);
    first.tween = jazari_xfl::model::Tween::Motion(jazari_xfl::model::MotionTween {
        custom_ease: Some(curve),
        ..Default::default()
    });
    let mut d = doc(vec![
        Layer {
            kind: LayerKind::Guide,
            ..layer(
                "guide",
                vec![kf(0, frames + 1, vec![guide_shape(&points, true)])],
            )
        },
        Layer {
            parent: Some(0),
            ..layer(
                "guided",
                vec![first, kf(frames, 1, vec![Element::Instance(stop)])],
            )
        },
    ]);
    add_symbol(
        &mut d,
        "mc",
        SymbolKind::MovieClip,
        vec![layer("l", vec![kf(0, 1, vec![square(10.0)])])],
    );
    let out = publish_bounded(d, 1 << 20, Duration::from_secs(60));
    assert!(errors(&out).is_empty(), "{:?}", errors(&out));
    // The clip swings along the whole guide and stays on it (the curves
    // bulge 3.5 twips).
    parsed_tags(&out, |tags| {
        let moves: Vec<(i32, i32)> = tags
            .iter()
            .filter_map(|t| match t {
                Tag::PlaceObject(p) if p.action == PlaceObjectAction::Modify => {
                    p.matrix.map(|m| (m.tx.get(), m.ty.get()))
                }
                _ => None,
            })
            .collect();
        assert!(moves.len() > frames as usize / 2, "{} moves", moves.len());
        assert!(
            moves.iter().all(|&(_, y)| (0..=4).contains(&y)),
            "off the guide"
        );
        let (lo, hi) = moves
            .iter()
            .fold((i32::MAX, i32::MIN), |(lo, hi), &(x, _)| {
                (lo.min(x), hi.max(x))
            });
        assert!(f64::from(hi - lo) > end * 0.8, "{lo}..{hi}");
    });
}

/// Large consecutive keyframes whose instances never continue one another
/// (other symbols): Flash 8's matching walk scanned the whole next keyframe
/// for every instance, quadratic in the keyframe size (a minute for these
/// six keyframes in a debug build); it is now a lookup.
#[test]
fn large_keyframes_that_do_not_match_are_matched_in_linear_time() {
    let n = 16_000;
    let frames = (0..6u32)
        .map(|k| {
            let item = if k % 2 == 0 { "a" } else { "b" };
            let els = (0..n)
                .map(|i| {
                    let mut e = inst(item, SymbolKind::MovieClip);
                    e.matrix = Matrix::translate(0.0, f64::from(i) * 0.05);
                    Element::Instance(e)
                })
                .collect();
            kf(k, 1, els)
        })
        .collect();
    let mut d = doc(vec![layer("l", frames)]);
    for name in ["a", "b"] {
        add_symbol(
            &mut d,
            name,
            SymbolKind::MovieClip,
            vec![layer("l", vec![kf(0, 1, vec![square(10.0)])])],
        );
    }
    let out = publish_bounded(d, 1 << 20, Duration::from_secs(30));
    assert!(errors(&out).is_empty(), "{:?}", errors(&out));
    // Nothing continues: every keyframe places all its instances anew,
    // on the depths the previous one left (gap inheritance).
    parsed_tags(&out, |tags| {
        let places = tags
            .iter()
            .filter(|t| matches!(t, Tag::PlaceObject(p) if matches!(p.action, PlaceObjectAction::Place(_))))
            .count();
        let max_depth = tags
            .iter()
            .filter_map(|t| match t {
                Tag::PlaceObject(p) => Some(p.depth),
                _ => None,
            })
            .max();
        assert_eq!(places, 6 * n as usize);
        assert_eq!(max_depth, Some(n as u16));
    });
}

/// Layers at the bottom of a deep chain of folders under a motion guide.
/// Finding a layer's guide walks the chain; it was walked again for every
/// layer on every frame (24 s of the 26 s that 3,000 folders over 3,000
/// layers took for 100 frames in a debug build), and is now found once per
/// timeline.
#[test]
fn deep_folder_chains_are_walked_once() {
    let depth = 2000usize;
    let mut layers = vec![Layer {
        kind: LayerKind::Guide,
        ..layer("guide", vec![kf(0, 200, Vec::new())])
    }];
    for i in 0..depth {
        layers.push(Layer {
            kind: LayerKind::Folder,
            parent: Some(i),
            ..layer(&format!("folder {i}"), Vec::new())
        });
    }
    for i in 0..depth {
        let mut e = inst("mc", SymbolKind::MovieClip);
        e.matrix = Matrix::translate(0.0, i as f64 * 0.05);
        layers.push(Layer {
            parent: Some(depth),
            ..layer(
                &format!("l{i}"),
                vec![kf(0, 200, vec![Element::Instance(e)])],
            )
        });
    }
    let mut d = doc(layers);
    add_symbol(
        &mut d,
        "mc",
        SymbolKind::MovieClip,
        vec![layer("l", vec![kf(0, 1, vec![square(10.0)])])],
    );
    assert!(d.scenes[0].guide_of(2 * depth).is_some());
    // About 2 s now, 23 s before.
    let out = publish_bounded(d, 1 << 20, Duration::from_secs(15));
    assert!(errors(&out).is_empty(), "{:?}", errors(&out));
    parsed_tags(&out, |tags| {
        let places = tags
            .iter()
            .filter(|t| matches!(t, Tag::PlaceObject(_)))
            .count();
        assert_eq!(places, depth);
    });
}

/// A frame script naming a chain of AS2 classes, each calling the next,
/// with the last one broken. The joint compile fails, and each class is
/// then left out or kept on its own (`compile_each` in `script.rs`): that
/// compiled every named class with all the classes it needs, quadratic in
/// the chain (51 s for these 1000 in a debug build); each class is now
/// checked once.
#[test]
fn a_long_chain_of_classes_with_a_broken_end_is_bounded() {
    let n = 1000;
    let mut classes = std::collections::BTreeMap::new();
    for i in 0..n {
        let body = if i == n - 1 {
            "return \"x\" + ;".to_owned()
        } else {
            format!("return \"{i}\" + c.C{}.f();", i + 1)
        };
        classes.insert(
            format!("c.C{i}"),
            format!("class c.C{i} {{\n\tstatic function f():String {{\n\t\t{body}\n\t}}\n}}\n"),
        );
    }
    classes.insert(
        "c.Free".to_owned(),
        "class c.Free {\n\tstatic function f():String {\n\t\treturn \"free\";\n\t}\n}\n".to_owned(),
    );
    let mut script: String = (0..n).map(|i| format!("trace(c.C{i}.f());\n")).collect();
    script.push_str("trace(c.Free.f());\nstop();\n");
    let mut d = doc(vec![Layer {
        frames: vec![Frame {
            index: 0,
            script: Some(script),
            ..Frame::default()
        }],
        ..layer("actions", Vec::new())
    }]);
    d.publish.actionscript_version = 2;
    let options = jazari_as2::CompilerOptions {
        virtual_classes: classes,
        ..Default::default()
    };
    // About 2 s now.
    let out = publish_bounded_with(d, 8 << 20, Duration::from_secs(20), options);
    let errors = errors(&out);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].contains(&format!("c/C{}.as", n - 1)),
        "{errors:?}"
    );
    // Every class of the chain needs the broken one; only Free is left.
    parsed_tags(&out, |tags| {
        let exported: Vec<String> = tags
            .iter()
            .filter_map(|t| match t {
                Tag::ExportAssets(assets) => Some(assets),
                _ => None,
            })
            .flatten()
            .map(|a| a.name.to_str_lossy(swf::UTF_8).into_owned())
            .collect();
        assert_eq!(exported, ["__Packages.c.Free"]);
    });
}
