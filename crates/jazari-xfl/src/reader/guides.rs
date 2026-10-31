//! Motion guides: classic tweens on a layer that a guide layer guides.
//!
//! The publisher follows guide paths as Flash 8 does (`jazari-publish`,
//! `tween/guide.rs`; `tests/fixtures/MANIFEST.md`, "How Flash 8 publishes
//! motion guides"), so an ordinary guided tween is not reported. What is
//! reported, once per tween span at its keyframe, is what the publisher
//! cannot do as Flash does:
//!
//! - a guide with more than [`MAX_GUIDE_SEGMENTS`] segments is not followed
//!   (a bound on hostile files): warning;
//! - a guide keyframe without any stroked line, only fills, symbols, texts
//!   or bitmaps: the tween moves in a straight line, and what Flash does
//!   with such a guide is untested: warning;
//! - a guide with curved segments is followed, but Flash 8's speed along a
//!   curve is not its arc length (an open question; up to about 1.5 % of
//!   the curve's length): info.
//!
//! Tweens that Flash itself publishes straight (a keyframe 80 twips or more
//! off the path, or on a branch the path does not reach) are published the
//! same way and not reported. A guide layer that guides nothing is a plain
//! guide (never published) and is not reported either.

use std::collections::HashMap;

use crate::model::{Document, GuidePath, MAX_GUIDE_SEGMENTS, Timeline, Tween};
use crate::{LayerRef, Location, TimelineRef, WarningKind};

use super::ctx::Ctx;

/// Reports the guided classic tweens that the publisher cannot follow as
/// Flash does (see the module documentation). `symbol_files` maps symbol
/// names to the file they were read from.
pub(crate) fn check_motion_guides(
    ctx: &mut Ctx,
    doc: &Document,
    doc_file: &str,
    symbol_files: &HashMap<String, String>,
) {
    for (index, scene) in doc.scenes.iter().enumerate() {
        ctx.loc = Location {
            file: Some(doc_file.to_owned()),
            timeline: Some(TimelineRef::Scene {
                index,
                name: scene.name.clone(),
            }),
            ..Location::default()
        };
        check_timeline(ctx, scene);
    }
    for (name, symbol) in &doc.library.symbols {
        ctx.loc = Location {
            file: symbol_files.get(name).cloned(),
            timeline: Some(TimelineRef::Symbol(name.clone())),
            ..Location::default()
        };
        check_timeline(ctx, &symbol.timeline);
    }
    ctx.loc = Location::default();
}

/// What matters of a guide keyframe's path for the report.
#[derive(Clone, Copy)]
struct PathSummary {
    too_many: bool,
    empty: bool,
    curved: bool,
}

fn check_timeline(ctx: &mut Ctx, timeline: &Timeline) {
    // By the address of the guide keyframe: a keyframe that guides many
    // tweens is read once (it may hold a great many elements).
    let mut summaries: HashMap<usize, PathSummary> = HashMap::new();
    for (index, layer) in timeline.layers.iter().enumerate() {
        let Some(guide) = timeline.guide_of(index).map(|g| &timeline.layers[g]) else {
            continue;
        };
        for (k, frame) in layer.frames.iter().enumerate() {
            let Tween::Motion(tween) = &frame.tween else {
                continue;
            };
            // Only a tween that moves: a span of two frames or more that
            // ends on a keyframe holding something.
            let moves = frame.duration >= 2
                && layer
                    .frames
                    .get(k + 1)
                    .is_some_and(|n| n.index == frame.end() && !n.elements.is_empty());
            let Some(path_frame) = guide.frame_at(frame.index).filter(|_| moves) else {
                continue;
            };
            if path_frame.elements.is_empty() {
                continue;
            }
            let path = *summaries
                .entry(std::ptr::from_ref(path_frame) as usize)
                .or_insert_with(|| {
                    let path = GuidePath::of_elements(&path_frame.elements);
                    PathSummary {
                        too_many: path.too_many,
                        empty: path.segments.is_empty(),
                        curved: path.is_curved(),
                    }
                });
            let (kind, message) = if path.too_many {
                (
                    WarningKind::Unsupported,
                    format!(
                        "the motion guide has more than {MAX_GUIDE_SEGMENTS} segments; it is \
                         not followed and the tween moves in a straight line"
                    ),
                )
            } else if path.empty {
                (
                    WarningKind::Unsupported,
                    "the motion guide holds no stroked line at the tween's first frame (only \
                     fills, symbols, text or bitmaps); the tween moves in a straight line, and \
                     whether Flash does the same is untested"
                        .to_owned(),
                )
            } else if path.curved {
                (
                    WarningKind::Info,
                    format!(
                        "the motion guide has curved segments: the tween follows them{}, but its \
                         speed along a curve can differ from Flash 8's by up to about 1.5% of \
                         the curve's length",
                        if tween.orient_to_path {
                            " (and orients to them)"
                        } else {
                            ""
                        }
                    ),
                )
            } else {
                continue;
            };
            ctx.loc.layer = Some(LayerRef {
                index,
                name: layer.name.clone(),
            });
            ctx.loc.frame = Some(frame.index);
            ctx.warn(kind, message);
        }
    }
    ctx.loc.layer = None;
    ctx.loc.frame = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        Edge, Element, Frame, Group, Layer, LayerKind, Matrix, MotionTween, PathCmd, Pt, Shape,
        SymbolInstance,
    };

    fn keyframe(index: u32, duration: u32, tween: Tween, elements: Vec<Element>) -> Frame {
        Frame {
            index,
            duration,
            tween,
            elements,
            ..Frame::default()
        }
    }

    /// A shape with one stroked edge: a line, or a curve.
    fn stroke(curved: bool, segments: usize) -> Vec<Element> {
        let mut path = vec![PathCmd::MoveTo(Pt::new(0.0, 0.0))];
        for i in 1..=segments {
            let p = Pt::new(i as f64 * 20.0, 0.0);
            path.push(if curved {
                PathCmd::QuadTo(Pt::new(i as f64 * 20.0 - 10.0, 15.0), p)
            } else {
                PathCmd::LineTo(p)
            });
        }
        vec![Element::Shape(Shape {
            matrix: Matrix::IDENTITY,
            edges: vec![Edge {
                stroke: 1,
                path,
                ..Edge::default()
            }],
            ..Shape::default()
        })]
    }

    fn fill_only() -> Vec<Element> {
        vec![Element::Group(Group {
            matrix: None,
            members: vec![Element::Instance(SymbolInstance::default())],
        })]
    }

    fn ball() -> Vec<Element> {
        vec![Element::Instance(SymbolInstance::default())]
    }

    fn motion(orient_to_path: bool) -> Tween {
        Tween::Motion(MotionTween {
            orient_to_path,
            ..MotionTween::default()
        })
    }

    fn layer(name: &str, kind: LayerKind, parent: Option<usize>, frames: Vec<Frame>) -> Layer {
        Layer {
            name: name.to_owned(),
            kind,
            parent,
            frames,
            ..Layer::default()
        }
    }

    fn report(scene: Timeline) -> Vec<(String, Option<u32>, WarningKind, String)> {
        let doc = Document {
            scenes: vec![scene],
            ..Document::default()
        };
        let mut ctx = Ctx::default();
        check_motion_guides(&mut ctx, &doc, "DOMDocument.xml", &HashMap::new());
        assert_eq!(ctx.loc, Location::default());
        ctx.report
            .iter()
            .map(|w| {
                (
                    w.location
                        .layer
                        .as_ref()
                        .map_or(String::new(), |l| l.name.clone()),
                    w.location.frame,
                    w.kind,
                    w.message.clone(),
                )
            })
            .collect()
    }

    #[test]
    fn only_guides_we_cannot_follow_as_flash_are_reported() {
        let mut scene = Timeline::new("Scene 1");
        scene.layers = vec![
            // 0: a straight guide in frames 0..10, a curved one in 10..20,
            // a fill-only one in 20..30, a huge one in 30..40.
            layer(
                "guide",
                LayerKind::Guide,
                None,
                vec![
                    keyframe(0, 10, Tween::None, stroke(false, 3)),
                    keyframe(10, 10, Tween::None, stroke(true, 2)),
                    keyframe(20, 10, Tween::None, fill_only()),
                    keyframe(30, 10, Tween::None, stroke(false, MAX_GUIDE_SEGMENTS + 1)),
                ],
            ),
            // 1: one tween on each guide keyframe, then a last keyframe.
            layer(
                "ball",
                LayerKind::Normal,
                Some(0),
                vec![
                    keyframe(0, 10, motion(false), ball()),
                    keyframe(10, 10, motion(true), ball()),
                    keyframe(20, 10, motion(false), ball()),
                    keyframe(30, 10, motion(false), ball()),
                    keyframe(40, 1, Tween::None, ball()),
                ],
            ),
            // 2: a folder inside the guide, holding a guided layer: its
            // first tween is on the curve, its second span is one frame long
            // and its third ends on a blank keyframe (neither moves).
            layer("folder", LayerKind::Folder, Some(0), Vec::new()),
            layer(
                "nested",
                LayerKind::Normal,
                Some(2),
                vec![
                    keyframe(12, 3, motion(false), ball()),
                    keyframe(15, 1, motion(false), ball()),
                    keyframe(16, 2, motion(false), ball()),
                    keyframe(18, 1, Tween::None, Vec::new()),
                ],
            ),
            // 4: an unguided tween.
            layer(
                "free",
                LayerKind::Normal,
                None,
                vec![
                    keyframe(10, 10, motion(false), ball()),
                    keyframe(20, 1, Tween::None, ball()),
                ],
            ),
        ];
        let found = report(scene);
        let summary: Vec<(&str, Option<u32>, WarningKind)> = found
            .iter()
            .map(|(l, f, k, _)| (l.as_str(), *f, *k))
            .collect();
        assert_eq!(
            summary,
            [
                ("ball", Some(10), WarningKind::Info),
                ("ball", Some(20), WarningKind::Unsupported),
                ("ball", Some(30), WarningKind::Unsupported),
                ("nested", Some(12), WarningKind::Info),
            ],
            "{found:?}"
        );
        assert!(found[0].3.contains("orients to them"), "{found:?}");
        assert!(!found[3].3.contains("orients"), "{found:?}");
        assert!(found[1].3.contains("no stroked line"), "{found:?}");
        assert!(found[2].3.contains("4096"), "{found:?}");
    }

    #[test]
    fn a_guide_keyframe_of_many_tweens_is_reported_for_each() {
        // One guide keyframe of many fill-only elements guiding many
        // tweens: each tween is reported, and the keyframe is read once
        // (reading it per tween made this quadratic: 3.6 s for 50,000
        // elements and 2,000 tweens in a debug build).
        let elements: Vec<Element> = (0..50_000).flat_map(|_| fill_only()).collect();
        let tweens = 2000;
        let mut frames: Vec<Frame> = (0..tweens)
            .map(|k| keyframe(2 * k, 2, motion(false), ball()))
            .collect();
        frames.push(keyframe(2 * tweens, 1, Tween::None, ball()));
        let mut scene = Timeline::new("t");
        scene.layers = vec![
            layer(
                "guide",
                LayerKind::Guide,
                None,
                vec![keyframe(0, 2 * tweens + 1, Tween::None, elements)],
            ),
            layer("ball", LayerKind::Normal, Some(0), frames),
        ];
        let start = std::time::Instant::now();
        let found = report(scene);
        let took = start.elapsed();
        assert_eq!(found.len(), tweens as usize);
        assert!(
            found
                .iter()
                .all(|(_, _, k, m)| *k == WarningKind::Unsupported && m.contains("no stroked line"))
        );
        assert!(took.as_secs() < 20, "{took:?}");
    }

    #[test]
    fn a_broken_chain_is_not_guided() {
        let mut scene = Timeline::new("t");
        scene.layers = vec![
            layer("a", LayerKind::Folder, Some(1), Vec::new()),
            layer("b", LayerKind::Folder, Some(0), Vec::new()),
            layer(
                "c",
                LayerKind::Normal,
                Some(0),
                vec![
                    keyframe(0, 10, motion(false), ball()),
                    keyframe(10, 1, Tween::None, ball()),
                ],
            ),
        ];
        assert!(report(scene).is_empty());
    }
}
