//! Motion guides: classic tweens on a layer that a guide layer guides.
//!
//! Milestone 1 tweens them in a straight line and leaves the path out
//! (`docs/ARCHITECTURE.md`, section 1), so each such tween is reported once,
//! at its keyframe. A guide layer that guides nothing is a plain guide (never
//! published) and is not reported.

use std::collections::HashMap;

use crate::model::{Document, Layer, LayerKind, Timeline, Tween};
use crate::{LayerRef, Location, TimelineRef, WarningKind};

use super::ctx::Ctx;

/// Records a [`WarningKind::Unsupported`] for every classic tween on a guided
/// layer whose guide holds something at the tween's first frame.
/// `symbol_files` maps symbol names to the file they were read from.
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

fn check_timeline(ctx: &mut Ctx, timeline: &Timeline) {
    for (index, layer) in timeline.layers.iter().enumerate() {
        let Some(guide) = guide_of(timeline, layer) else {
            continue;
        };
        for frame in &layer.frames {
            let Tween::Motion(tween) = &frame.tween else {
                continue;
            };
            let has_path = guide
                .frame_at(frame.index)
                .is_some_and(|f| !f.elements.is_empty());
            if frame.duration < 2 || !has_path {
                continue;
            }
            ctx.loc.layer = Some(LayerRef {
                index,
                name: layer.name.clone(),
            });
            ctx.loc.frame = Some(frame.index);
            ctx.warn(
                WarningKind::Unsupported,
                if tween.orient_to_path {
                    "the motion guide path is ignored (and so is orient to path); \
                     the tween moves in a straight line"
                } else {
                    "the motion guide path is ignored; the tween moves in a straight line"
                },
            );
        }
    }
    ctx.loc.layer = None;
    ctx.loc.frame = None;
}

/// The guide layer that guides `layer`: its parent, or the first guide up a
/// chain of folders. `None` for an unguided, masked or broken chain.
fn guide_of<'a>(timeline: &'a Timeline, layer: &Layer) -> Option<&'a Layer> {
    if layer.kind != LayerKind::Normal {
        return None;
    }
    let mut parent = layer.parent;
    // Each step moves to another layer, so a damaged (cyclic) chain ends.
    for _ in 0..timeline.layers.len() {
        let up = timeline.layers.get(parent?)?;
        match up.kind {
            LayerKind::Guide => return Some(up),
            LayerKind::Folder => parent = up.parent,
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Element, Frame, Group, MotionTween};

    fn keyframe(index: u32, duration: u32, tween: Tween, elements: Vec<Element>) -> Frame {
        Frame {
            index,
            duration,
            tween,
            elements,
            ..Frame::default()
        }
    }

    fn path() -> Vec<Element> {
        vec![Element::Group(Group {
            matrix: None,
            members: Vec::new(),
        })]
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

    #[test]
    fn guided_tweens_are_reported_once_per_span() {
        let mut scene = Timeline::new("Scene 1");
        scene.layers = vec![
            // 0: the guide holds a path in frames 0..20 only.
            layer(
                "guide",
                LayerKind::Guide,
                None,
                vec![keyframe(0, 20, Tween::None, path())],
            ),
            // 1: guided, two tween spans on the path and one past its end.
            layer(
                "ball",
                LayerKind::Normal,
                Some(0),
                vec![
                    keyframe(0, 10, motion(false), Vec::new()),
                    keyframe(10, 10, motion(true), Vec::new()),
                    keyframe(20, 10, motion(false), Vec::new()),
                    keyframe(30, 1, Tween::None, Vec::new()),
                ],
            ),
            // 2: a folder inside the guide, holding a guided layer whose
            // second span is one frame long (it does not move).
            layer("folder", LayerKind::Folder, Some(0), Vec::new()),
            layer(
                "nested",
                LayerKind::Normal,
                Some(2),
                vec![
                    keyframe(5, 5, motion(false), Vec::new()),
                    keyframe(10, 1, motion(false), Vec::new()),
                ],
            ),
            // 4: an unguided tween.
            layer(
                "free",
                LayerKind::Normal,
                None,
                vec![keyframe(0, 10, motion(false), Vec::new())],
            ),
            // 5: a layer whose parent index is out of range.
            layer(
                "broken",
                LayerKind::Normal,
                Some(99),
                vec![keyframe(0, 10, motion(false), Vec::new())],
            ),
        ];
        let doc = Document {
            scenes: vec![scene],
            ..Document::default()
        };
        let mut ctx = Ctx::default();
        check_motion_guides(&mut ctx, &doc, "DOMDocument.xml", &HashMap::new());
        let found: Vec<(&str, Option<u32>, bool)> = ctx
            .report
            .iter()
            .map(|w| {
                (
                    w.location.layer.as_ref().map_or("", |l| l.name.as_str()),
                    w.location.frame,
                    w.message.contains("orient to path"),
                )
            })
            .collect();
        assert_eq!(
            found,
            [
                ("ball", Some(0), false),
                ("ball", Some(10), true),
                ("nested", Some(5), false)
            ],
            "{:?}",
            ctx.report
        );
        assert!(
            ctx.report
                .iter()
                .all(|w| w.kind == WarningKind::Unsupported)
        );
        assert_eq!(ctx.loc, Location::default());
    }

    #[test]
    fn a_cycle_of_folders_ends() {
        let mut t = Timeline::new("t");
        t.layers = vec![
            layer("a", LayerKind::Folder, Some(1), Vec::new()),
            layer("b", LayerKind::Folder, Some(0), Vec::new()),
            layer("c", LayerKind::Normal, Some(0), Vec::new()),
        ];
        assert!(guide_of(&t, &t.layers[2]).is_none());
    }
}
