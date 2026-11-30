//! Timeline behaviour on small synthetic documents, published end to end
//! and read back.

use crate::{BuildMode, PublishOptions, PublishOutput, Severity, publish};
use jazari_xfl::Document;
use jazari_xfl::model::{
    Edge, Element, FillStyle, Frame, FrameLabel, GraphicPlayback, LabelKind, Layer, LayerKind,
    Linkage, LoopMode, Matrix, MotionTween, PathCmd, Pt, Rgba, Shape, Symbol, SymbolInstance,
    SymbolKind, Timeline, Tween,
};
use swf::{PlaceObjectAction, Tag};

fn square(size_twips: f64, r: u8) -> Element {
    let s = size_twips;
    Element::Shape(Shape {
        fills: vec![FillStyle::Solid(Rgba::opaque(r, 0, 0))],
        edges: vec![Edge {
            fill0: 0,
            fill1: 1,
            stroke: 0,
            path: vec![
                PathCmd::MoveTo(Pt::new(0.0, 0.0)),
                PathCmd::LineTo(Pt::new(s, 0.0)),
                PathCmd::LineTo(Pt::new(s, s)),
                PathCmd::LineTo(Pt::new(0.0, s)),
                PathCmd::LineTo(Pt::new(0.0, 0.0)),
            ],
        }],
        ..Shape::default()
    })
}

fn moved(el: Element, tx: f64) -> Element {
    match el {
        Element::Shape(mut s) => {
            s.matrix = Matrix::translate(tx, 0.0);
            Element::Shape(s)
        }
        other => other,
    }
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

/// Layers are given top first, as in XFL.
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

fn run(doc: &Document, mode: BuildMode) -> PublishOutput {
    let fonts = jazari_text::FontLibrary::embedded_only();
    let as2 = jazari_as2::Compiler::new(Default::default());
    publish(
        doc,
        &PublishOptions {
            mode,
            compress: false,
        },
        &fonts,
        &as2,
    )
}

fn errors(out: &PublishOutput) -> Vec<String> {
    out.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(ToString::to_string)
        .collect()
}

/// Root tags per frame, as short strings.
fn frames(out: &PublishOutput) -> Vec<Vec<String>> {
    let bytes = out.swf.as_ref().expect("swf");
    let buf = swf::decompress_swf(&bytes[..]).expect("decompress");
    let parsed = swf::parse_swf(&buf).expect("parse");
    let mut all = vec![Vec::new()];
    for t in &parsed.tags {
        let s = match t {
            Tag::ShowFrame => {
                all.push(Vec::new());
                continue;
            }
            Tag::PlaceObject(p) => match p.action {
                PlaceObjectAction::Place(id) => format!("place {} #{id}", p.depth),
                PlaceObjectAction::Replace(id) => format!("replace {} #{id}", p.depth),
                PlaceObjectAction::Modify => format!("modify {}", p.depth),
            },
            Tag::RemoveObject(r) => format!("remove {}", r.depth),
            Tag::DefineShape(s) => format!("shape #{}", s.id),
            Tag::DefineSprite(s) => format!("sprite #{}", s.id),
            Tag::DefineButton2(b) => format!("button #{} {}", b.id, b.actions.len()),
            Tag::DoAction(_) => "action".into(),
            Tag::FrameLabel(l) => format!("label {}", l.label.to_str_lossy(swf::UTF_8)),
            Tag::ExportAssets(e) => format!("export {}", e.len()),
            _ => continue,
        };
        if let Some(last) = all.last_mut() {
            last.push(s);
        }
    }
    all.pop();
    all
}

fn places(frame: &[String]) -> Vec<&str> {
    frame
        .iter()
        .filter(|s| {
            s.starts_with("place")
                || s.starts_with("modify")
                || s.starts_with("replace")
                || s.starts_with("remove")
        })
        .map(String::as_str)
        .collect()
}

#[test]
fn depth_bands_put_the_bottom_layer_lowest() {
    let mut d = doc(vec![
        layer(
            "top",
            vec![kf(
                0,
                1,
                vec![Element::Instance(inst("mc", SymbolKind::MovieClip))],
            )],
        ),
        layer(
            "mid",
            vec![kf(
                0,
                1,
                vec![square(100.0, 1), moved(square(100.0, 2), 50.0)],
            )],
        ),
        layer("bottom", vec![kf(0, 1, vec![square(200.0, 3)])]),
    ]);
    add_symbol(
        &mut d,
        "mc",
        SymbolKind::MovieClip,
        vec![layer("a", vec![kf(0, 1, vec![square(10.0, 4)])])],
    );
    let out = run(&d, BuildMode::Release);
    assert!(errors(&out).is_empty(), "{:?}", errors(&out));
    let f = frames(&out);
    let p = places(&f[0]);
    // bottom = 1, mid = two runs (different matrices) at 2 and 3, top = 4.
    assert_eq!(p.len(), 4, "{p:?}");
    assert!(p[0].starts_with("place 1 "));
    assert!(p[1].starts_with("place 2 ") && p[2].starts_with("place 3 "));
    assert!(p[3].starts_with("place 4 "));
}

#[test]
fn a_band_is_as_wide_as_the_widest_keyframe() {
    let d = doc(vec![
        layer("top", vec![kf(0, 2, vec![square(10.0, 9)])]),
        layer(
            "bottom",
            vec![
                kf(0, 1, vec![square(10.0, 1)]),
                kf(
                    1,
                    1,
                    vec![
                        square(10.0, 1),
                        moved(square(10.0, 2), 5.0),
                        moved(square(10.0, 3), 9.0),
                    ],
                ),
            ],
        ),
    ]);
    let out = run(&d, BuildMode::Release);
    let f = frames(&out);
    // The top layer sits above the three depths of the bottom band.
    assert!(
        places(&f[0]).contains(&"place 4 #2")
            || places(&f[0]).iter().any(|p| p.starts_with("place 4 "))
    );
    assert!(
        !places(&f[1]).iter().any(|p| p.contains(" 4")),
        "top unchanged: {:?}",
        f[1]
    );
}

#[test]
fn a_flattened_graphic_takes_a_sub_band() {
    let mut d = doc(vec![
        layer("top", vec![kf(0, 1, vec![square(10.0, 9)])]),
        layer(
            "g",
            vec![kf(
                0,
                1,
                vec![Element::Instance(inst("G", SymbolKind::Graphic))],
            )],
        ),
    ]);
    add_symbol(
        &mut d,
        "G",
        SymbolKind::Graphic,
        vec![
            layer("g-top", vec![kf(0, 1, vec![square(30.0, 2)])]),
            layer("g-bottom", vec![kf(0, 1, vec![square(40.0, 3)])]),
        ],
    );
    let out = run(&d, BuildMode::Release);
    assert!(errors(&out).is_empty(), "{:?}", errors(&out));
    let f = frames(&out);
    let p = places(&f[0]);
    assert_eq!(p.len(), 3, "{p:?}");
    assert!(
        p[0].starts_with("place 1 ")
            && p[1].starts_with("place 2 ")
            && p[2].starts_with("place 3 ")
    );
    assert!(
        !f[0].iter().any(|s| s.starts_with("sprite")),
        "graphics are not sprites"
    );
}

#[test]
fn graphic_frames_follow_loop_mode() {
    // A 3-frame graphic: frame n shows a square of size 10(n+1).
    let mut d = doc(Vec::new());
    add_symbol(
        &mut d,
        "G",
        SymbolKind::Graphic,
        vec![layer(
            "a",
            vec![
                kf(0, 1, vec![square(10.0, 1)]),
                kf(1, 1, vec![square(20.0, 1)]),
                kf(2, 1, vec![square(30.0, 1)]),
            ],
        )],
    );
    let mut i = inst("G", SymbolKind::Graphic);
    i.graphic = Some(GraphicPlayback {
        mode: LoopMode::Loop,
        first_frame: 1,
    });
    d.scenes[0]
        .layers
        .push(layer("g", vec![kf(0, 5, vec![Element::Instance(i)])]));
    let out = run(&d, BuildMode::Release);
    let bytes = out.swf.expect("swf");
    let buf = swf::decompress_swf(&bytes[..]).expect("decompress");
    let parsed = swf::parse_swf(&buf).expect("parse");
    let mut size_of = std::collections::HashMap::new();
    let mut shown = Vec::new();
    let mut cur = 0;
    for t in &parsed.tags {
        match t {
            Tag::DefineShape(s) => {
                size_of.insert(s.id, s.shape_bounds.x_max.get());
            }
            Tag::PlaceObject(p) => {
                if let PlaceObjectAction::Place(id) | PlaceObjectAction::Replace(id) = p.action {
                    cur = id;
                }
            }
            Tag::ShowFrame => shown.push(size_of[&cur]),
            _ => {}
        }
    }
    assert_eq!(shown, vec![20, 30, 10, 20, 30]);
}

#[test]
fn the_same_clip_persists_across_keyframes_and_another_replaces_it() {
    let mut d = doc(vec![layer(
        "a",
        vec![
            kf(
                0,
                1,
                vec![Element::Instance(inst("A", SymbolKind::MovieClip))],
            ),
            kf(1, 1, {
                let mut i = inst("A", SymbolKind::MovieClip);
                i.matrix = Matrix::translate(10.0, 0.0);
                vec![Element::Instance(i)]
            }),
            kf(
                2,
                1,
                vec![Element::Instance(inst("B", SymbolKind::MovieClip))],
            ),
        ],
    )]);
    add_symbol(
        &mut d,
        "A",
        SymbolKind::MovieClip,
        vec![layer("x", vec![kf(0, 1, vec![square(10.0, 1)])])],
    );
    add_symbol(
        &mut d,
        "B",
        SymbolKind::MovieClip,
        vec![layer("x", vec![kf(0, 1, vec![square(20.0, 1)])])],
    );
    let out = run(&d, BuildMode::Release);
    let f = frames(&out);
    assert_eq!(places(&f[1]), vec!["modify 1"]);
    let p = places(&f[2]);
    assert_eq!(p[0], "remove 1");
    assert!(p[1].starts_with("place 1 "));
}

#[test]
fn motion_tweens_modify_every_in_between_frame() {
    let mut d = doc(vec![layer(
        "a",
        vec![
            Frame {
                tween: Tween::Motion(MotionTween::default()),
                ..kf(
                    0,
                    4,
                    vec![Element::Instance(inst("A", SymbolKind::MovieClip))],
                )
            },
            kf(4, 1, {
                let mut i = inst("A", SymbolKind::MovieClip);
                i.matrix = Matrix::translate(40.0, 0.0);
                vec![Element::Instance(i)]
            }),
        ],
    )]);
    add_symbol(
        &mut d,
        "A",
        SymbolKind::MovieClip,
        vec![layer("x", vec![kf(0, 1, vec![square(10.0, 1)])])],
    );
    let out = run(&d, BuildMode::Release);
    let f = frames(&out);
    for frame in &f[1..] {
        assert_eq!(places(frame), vec!["modify 1"], "{frame:?}");
    }
}

/// Root placements per frame: (op, depth, tx in twips when written, ratio).
type Ops = Vec<Vec<(&'static str, u16, Option<i32>, Option<u16>)>>;

/// The root placements of a published movie, per frame.
fn root_ops(out: &PublishOutput) -> Ops {
    let bytes = out.swf.as_ref().expect("swf");
    let buf = swf::decompress_swf(&bytes[..]).expect("decompress");
    let parsed = swf::parse_swf(&buf).expect("parse");
    let mut all = vec![Vec::new()];
    for t in &parsed.tags {
        let op = match t {
            Tag::ShowFrame => {
                all.push(Vec::new());
                continue;
            }
            Tag::RemoveObject(r) => ("remove", r.depth, None, None),
            Tag::PlaceObject(p) => {
                let what = match p.action {
                    PlaceObjectAction::Place(_) => "place",
                    PlaceObjectAction::Replace(_) => "replace",
                    PlaceObjectAction::Modify => "modify",
                };
                (what, p.depth, p.matrix.map(|m| m.tx.get()), p.ratio)
            }
            _ => continue,
        };
        if let Some(last) = all.last_mut() {
            last.push(op);
        }
    }
    all.pop();
    all
}

fn at_x(mut i: SymbolInstance, x: f64) -> Element {
    i.matrix = Matrix::translate(x, 0.0);
    Element::Instance(i)
}

fn tweened(index: u32, duration: u32, elements: Vec<Element>) -> Frame {
    Frame {
        tween: Tween::Motion(MotionTween::default()),
        ..kf(index, duration, elements)
    }
}

/// Symbols GA, GB (graphics) and MA, MB (movie clips), each one square.
fn swap_doc(layers: Vec<Layer>) -> Document {
    let mut d = doc(layers);
    for (name, kind, size) in [
        ("GA", SymbolKind::Graphic, 10.0),
        ("GB", SymbolKind::Graphic, 20.0),
        ("MA", SymbolKind::MovieClip, 30.0),
        ("MB", SymbolKind::MovieClip, 40.0),
    ] {
        add_symbol(
            &mut d,
            name,
            kind,
            vec![layer("x", vec![kf(0, 1, vec![square(size, 1)])])],
        );
    }
    d
}

#[test]
fn a_classic_tween_moves_toward_another_symbol() {
    // Graphic GA -> graphic GB (the `Tween N` graphics Flash makes per
    // keyframe), and movie clip MA -> graphic GB: both move, 10 px a frame
    // (tween-probes/swap s01-s03, continuity c20-c21).
    for start in [
        inst("GA", SymbolKind::Graphic),
        inst("MA", SymbolKind::MovieClip),
    ] {
        let d = swap_doc(vec![layer(
            "a",
            vec![
                tweened(0, 4, vec![at_x(start.clone(), 0.0)]),
                kf(4, 1, vec![at_x(inst("GB", SymbolKind::Graphic), 40.0)]),
            ],
        )]);
        let out = run(&d, BuildMode::Release);
        assert!(errors(&out).is_empty(), "{:?}", errors(&out));
        let f = root_ops(&out);
        for (k, frame) in f.iter().enumerate().take(4).skip(1) {
            assert_eq!(
                *frame,
                vec![("modify", 1, Some(200 * k as i32), None)],
                "frame {k} of {}",
                start.library_item
            );
        }
        // The end keyframe is another symbol: a new placement, except that
        // a shape where a shape was is swapped in (s02: `move char=`).
        if start.kind == SymbolKind::Graphic {
            assert_eq!(f[4], vec![("replace", 1, Some(800), None)]);
        } else {
            assert_eq!(f[4][0], ("remove", 1, None, None));
            assert_eq!(f[4][1].0, "place");
        }
    }
}

#[test]
fn only_the_bottom_element_is_tweened_the_others_are_hidden() {
    // [MA, MB] -> [MB]: MA moves toward MB's end matrix, the start MB is
    // removed for the in-between frames, and the end MB is a new placement
    // at the start MB's depth (tween-probes/swap s06); [MA, MA] -> [MA, MA]:
    // the first moves and is kept, the second comes back as a new instance
    // at the end (s04).
    let d = swap_doc(vec![
        layer(
            "two-one",
            vec![
                tweened(
                    0,
                    4,
                    vec![
                        at_x(inst("MA", SymbolKind::MovieClip), 0.0),
                        at_x(inst("MB", SymbolKind::MovieClip), 100.0),
                    ],
                ),
                kf(4, 1, vec![at_x(inst("MB", SymbolKind::MovieClip), 40.0)]),
            ],
        ),
        layer(
            "two-two",
            vec![
                tweened(
                    0,
                    4,
                    vec![
                        at_x(inst("MA", SymbolKind::MovieClip), 0.0),
                        at_x(inst("MA", SymbolKind::MovieClip), 100.0),
                    ],
                ),
                kf(
                    4,
                    1,
                    vec![
                        at_x(inst("MA", SymbolKind::MovieClip), 40.0),
                        at_x(inst("MA", SymbolKind::MovieClip), 140.0),
                    ],
                ),
            ],
        ),
    ]);
    let out = run(&d, BuildMode::Release);
    assert!(errors(&out).is_empty(), "{:?}", errors(&out));
    let f = root_ops(&out);
    // Depths: "two-two" (the bottom layer) 1-2, "two-one" 3-4.
    assert_eq!(
        f[1],
        vec![
            ("remove", 2, None, None),
            ("remove", 4, None, None),
            ("modify", 1, Some(200), None),
            ("modify", 3, Some(200), None),
        ]
    );
    assert_eq!(
        f[3],
        vec![
            ("modify", 1, Some(600), None),
            ("modify", 3, Some(600), None)
        ]
    );
    assert_eq!(
        f[4],
        vec![
            ("remove", 3, None, None),
            ("modify", 1, Some(800), None),
            ("place", 2, Some(2800), Some(4)),
            ("place", 4, Some(800), Some(4)),
        ]
    );
}

#[test]
fn a_tween_to_a_shape_or_a_blank_keyframe_does_not_move() {
    // tween-probes/swap s07 and s09.
    let d = swap_doc(vec![
        layer(
            "to-shape",
            vec![
                tweened(0, 4, vec![at_x(inst("MA", SymbolKind::MovieClip), 0.0)]),
                kf(4, 1, vec![moved(square(10.0, 2), 40.0)]),
            ],
        ),
        layer(
            "to-blank",
            vec![
                tweened(0, 4, vec![at_x(inst("MB", SymbolKind::MovieClip), 0.0)]),
                kf(4, 1, Vec::new()),
            ],
        ),
    ]);
    let out = run(&d, BuildMode::Release);
    assert!(errors(&out).is_empty(), "{:?}", errors(&out));
    let f = root_ops(&out);
    for frame in &f[1..4] {
        assert!(frame.is_empty(), "{frame:?}");
    }
}

fn named(item: &str, name: &str, x: f64) -> Element {
    let mut i = inst(item, SymbolKind::MovieClip);
    i.name = Some(name.to_owned());
    at_x(i, x)
}

/// Root ops of a one-layer movie with consecutive one-frame keyframes.
fn keyframes(kfs: Vec<Vec<Element>>) -> Ops {
    let frames = kfs
        .into_iter()
        .enumerate()
        .map(|(i, els)| kf(i as u32, 1, els))
        .collect();
    let d = swap_doc(vec![layer("a", frames)]);
    let out = run(&d, BuildMode::Release);
    assert!(errors(&out).is_empty(), "{:?}", errors(&out));
    root_ops(&out)
}

#[test]
fn kept_instances_follow_flash_8_matching() {
    // continuity c03: ['a', 'b'] -> ['b', 'a']: 'a' is kept (moved), the old
    // 'b' is removed and a new 'b' is placed below 'a'.
    let f = keyframes(vec![
        vec![named("MA", "a", 0.0), named("MB", "b", 10.0)],
        vec![named("MB", "b", 20.0), named("MA", "a", 30.0)],
    ]);
    assert_eq!(
        f[0].iter().map(|o| o.1).collect::<Vec<_>>(),
        vec![2, 3],
        "'a' sits above the depth the new 'b' needs from the start"
    );
    assert_eq!(
        f[1],
        vec![
            ("remove", 3, None, None),
            ("place", 1, Some(400), Some(1)),
            ("modify", 2, Some(600), None),
        ]
    );
    // c06: ['a'] -> [new 'b', 'a'].
    let f = keyframes(vec![
        vec![named("MA", "a", 0.0)],
        vec![named("MB", "b", 10.0), named("MA", "a", 20.0)],
    ]);
    assert_eq!(f[0], vec![("place", 2, Some(0), None)]);
    assert_eq!(
        f[1],
        vec![
            ("place", 1, Some(200), Some(1)),
            ("modify", 2, Some(400), None)
        ]
    );
    // c26: ['a', 'b', 'c'] -> ['b', 'c', 'a']: only 'a' is kept.
    let f = keyframes(vec![
        vec![
            named("MA", "a", 0.0),
            named("MA", "b", 10.0),
            named("MA", "c", 20.0),
        ],
        vec![
            named("MA", "b", 0.0),
            named("MA", "c", 10.0),
            named("MA", "a", 20.0),
        ],
    ]);
    assert_eq!(
        f[1],
        vec![
            ("remove", 4, None, None),
            ("remove", 5, None, None),
            ("place", 1, Some(0), Some(1)),
            ("place", 2, Some(200), Some(1)),
            ("modify", 3, Some(400), None),
        ]
    );
    // c16: two unnamed MA -> one MA at the second one's place: the first is
    // kept and moved there.
    let f = keyframes(vec![
        vec![
            at_x(inst("MA", SymbolKind::MovieClip), 0.0),
            at_x(inst("MA", SymbolKind::MovieClip), 10.0),
        ],
        vec![at_x(inst("MA", SymbolKind::MovieClip), 10.0)],
    ]);
    assert_eq!(
        f[1],
        vec![("remove", 2, None, None), ("modify", 1, Some(200), None)]
    );
    // c01: ['a', 'b'] -> ['b'] -> [new 'a', 'b']: 'b' is kept throughout;
    // the new 'a' goes back under it, at the old 'a''s depth.
    let f = keyframes(vec![
        vec![named("MA", "a", 0.0), named("MB", "b", 10.0)],
        vec![named("MB", "b", 10.0)],
        vec![named("MA", "a", 0.0), named("MB", "b", 10.0)],
    ]);
    assert_eq!(f[1], vec![("remove", 1, None, None)]);
    assert_eq!(f[2], vec![("place", 1, Some(0), Some(2))]);
}

#[test]
fn buttons_placed_after_frame_one_carry_their_frame_as_ratio() {
    // continuity: the button placed at frame 6 has ratio 5 in Flash 8's
    // SWF; Animate CC writes the same on all 72 such buttons of a lesson.
    let mut d = swap_doc(vec![layer(
        "b",
        vec![
            kf(0, 2, Vec::new()),
            kf(
                2,
                1,
                vec![Element::Instance(inst("Btn", SymbolKind::Button))],
            ),
        ],
    )]);
    add_symbol(
        &mut d,
        "Btn",
        SymbolKind::Button,
        vec![layer("x", vec![kf(0, 1, vec![square(10.0, 1)])])],
    );
    let out = run(&d, BuildMode::Release);
    assert!(errors(&out).is_empty(), "{:?}", errors(&out));
    assert_eq!(root_ops(&out)[2], vec![("place", 1, Some(0), Some(2))]);
}

#[test]
fn another_instance_script_is_a_new_instance_at_the_same_depth() {
    // continuity c28/c29.
    let scripted = |src: &str| {
        let mut i = inst("MA", SymbolKind::MovieClip);
        i.name = Some("k".into());
        i.script = Some(src.into());
        Element::Instance(i)
    };
    let f = keyframes(vec![
        vec![scripted("onClipEvent (load) { trace(1); }")],
        vec![scripted("onClipEvent (load) { trace(2); }")],
        vec![scripted("onClipEvent (load) { trace(2); }")],
    ]);
    assert_eq!(
        f[1],
        vec![("remove", 1, None, None), ("place", 1, Some(0), Some(1))]
    );
    assert!(f[2].is_empty(), "{:?}", f[2]);
}

#[test]
fn a_mask_never_clips_the_layer_above_its_group() {
    // The masked layer empties after frame 0, and only then does the layer
    // above start, while the mask goes on: the layer above must still lie
    // above the mask's clip depth.
    let mut d = doc(vec![
        layer(
            "above",
            vec![kf(0, 1, Vec::new()), kf(1, 2, vec![square(30.0, 3)])],
        ),
        Layer {
            kind: LayerKind::Mask,
            ..layer("mask", vec![kf(0, 3, vec![square(50.0, 2)])])
        },
        Layer {
            parent: Some(1),
            ..layer(
                "masked",
                vec![kf(0, 1, vec![square(40.0, 1)]), kf(1, 2, Vec::new())],
            )
        },
    ]);
    d.scenes[0].layers[2].frames[1].elements.clear();
    let out = run(&d, BuildMode::Release);
    assert!(errors(&out).is_empty(), "{:?}", errors(&out));
    let bytes = out.swf.expect("swf");
    let buf = swf::decompress_swf(&bytes[..]).expect("decompress");
    let parsed = swf::parse_swf(&buf).expect("parse");
    let mut clip = None;
    let mut depths = Vec::new();
    for t in &parsed.tags {
        if let Tag::PlaceObject(p) = t
            && let PlaceObjectAction::Place(_) = p.action
        {
            match p.clip_depth {
                Some(c) => clip = Some((p.depth, c)),
                None => depths.push(p.depth),
            }
        }
    }
    let (mask_depth, clip) = clip.expect("the mask is placed");
    // masked shape, then the layer above.
    assert_eq!(depths.len(), 2, "{depths:?}");
    assert!(
        mask_depth < depths[0] && depths[0] <= clip,
        "{depths:?} {clip}"
    );
    assert!(
        depths[1] > clip,
        "the layer above is clipped: {depths:?} {clip}"
    );
}

#[test]
fn recursive_symbols_are_reported_not_followed() {
    let mut d = doc(vec![layer(
        "a",
        vec![kf(
            0,
            1,
            vec![
                Element::Instance(inst("A", SymbolKind::MovieClip)),
                Element::Instance(inst("G", SymbolKind::Graphic)),
            ],
        )],
    )]);
    add_symbol(
        &mut d,
        "A",
        SymbolKind::MovieClip,
        vec![layer(
            "x",
            vec![kf(
                0,
                1,
                vec![Element::Instance(inst("A", SymbolKind::MovieClip))],
            )],
        )],
    );
    add_symbol(
        &mut d,
        "G",
        SymbolKind::Graphic,
        vec![layer(
            "x",
            vec![kf(
                0,
                1,
                vec![
                    square(5.0, 1),
                    Element::Instance(inst("G", SymbolKind::Graphic)),
                ],
            )],
        )],
    );
    let out = run(&d, BuildMode::Release);
    assert!(out.swf.is_some());
    let e = errors(&out);
    assert!(e.iter().any(|m| m.contains("'A' contains itself")), "{e:?}");
    assert!(e.iter().any(|m| m.contains("'G' contains itself")), "{e:?}");
}

#[test]
fn depth_overflow_is_reported_and_bounded() {
    let mut d = doc(vec![layer(
        "a",
        vec![kf(
            0,
            1,
            (0..16_500)
                .map(|_| Element::Instance(inst("A", SymbolKind::MovieClip)))
                .collect(),
        )],
    )]);
    add_symbol(
        &mut d,
        "A",
        SymbolKind::MovieClip,
        vec![layer("x", vec![kf(0, 1, vec![square(10.0, 1)])])],
    );
    let out = run(&d, BuildMode::Release);
    let e = errors(&out);
    assert_eq!(e.len(), 1, "{e:?}");
    assert!(e[0].contains("16383"));
    let f = frames(&out);
    assert_eq!(places(&f[0]).len(), 16_383);
}

#[test]
fn guide_and_hidden_layers() {
    let mut d = doc(vec![
        Layer {
            kind: LayerKind::Guide,
            ..layer("guide", vec![kf(0, 1, vec![square(10.0, 1)])])
        },
        Layer {
            visible: false,
            ..layer("hidden", vec![kf(0, 1, vec![square(20.0, 1)])])
        },
    ]);
    let out = run(&d, BuildMode::Release);
    assert_eq!(
        places(&frames(&out)[0]).len(),
        1,
        "hidden layers publish by default"
    );
    d.publish.publish_hidden_layers = false;
    let out = run(&d, BuildMode::Release);
    assert!(places(&frames(&out)[0]).is_empty());
}

#[test]
fn scenes_are_concatenated_and_mapped() {
    let mut d = doc(vec![layer("a", vec![kf(0, 2, vec![square(10.0, 1)])])]);
    d.scenes.push(Timeline {
        name: "Two".into(),
        layers: vec![layer(
            "b",
            vec![Frame {
                label: Some(FrameLabel {
                    name: "start".into(),
                    kind: LabelKind::Name,
                }),
                ..kf(0, 3, vec![square(10.0, 1)])
            }],
        )],
    });
    let out = run(&d, BuildMode::Release);
    assert_eq!(out.frame_map, vec![(0, 0), (0, 1), (1, 0), (1, 1), (1, 2)]);
    let f = frames(&out);
    assert_eq!(f.len(), 5);
    // Nothing survives a scene change, even an identical shape.
    let p = places(&f[2]);
    assert_eq!(p[0], "remove 1");
    assert!(f[2].contains(&"label start".to_owned()));
}

#[test]
fn absurd_durations_stop_at_the_frame_limit() {
    let d = doc(vec![layer(
        "a",
        vec![kf(0, u32::MAX, vec![square(10.0, 1)])],
    )]);
    let out = run(&d, BuildMode::Release);
    assert_eq!(out.frame_map.len(), 65535);
    assert_eq!(errors(&out).len(), 1, "{:?}", errors(&out));
}

#[test]
fn missing_symbols_and_empty_documents() {
    let d = doc(vec![layer(
        "a",
        vec![kf(
            0,
            1,
            vec![Element::Instance(inst("nope", SymbolKind::MovieClip))],
        )],
    )]);
    let out = run(&d, BuildMode::Release);
    assert!(out.swf.is_some());
    assert_eq!(errors(&out).len(), 1);
    let out = run(&Document::default(), BuildMode::Release);
    assert!(out.swf.is_some());
    assert!(out.frame_map.is_empty());
    assert_eq!(frames(&out).len(), 1);
}

#[test]
fn buttons_share_definitions_unless_handlers_differ() {
    let mut d = doc(Vec::new());
    // Only an up frame: as in Flash 8, it serves every state.
    add_symbol(
        &mut d,
        "Btn",
        SymbolKind::Button,
        vec![layer("x", vec![kf(0, 1, vec![square(10.0, 1)])])],
    );
    let plain = inst("Btn", SymbolKind::Button);
    let mut scripted = inst("Btn", SymbolKind::Button);
    scripted.script = Some("on (release) { trace(1); }".into());
    let scripted2 = scripted.clone();
    d.scenes[0].layers.push(layer(
        "b",
        vec![kf(
            0,
            1,
            vec![
                Element::Instance(plain.clone()),
                Element::Instance(plain),
                Element::Instance(scripted),
                Element::Instance(scripted2),
            ],
        )],
    ));
    let out = run(&d, BuildMode::Release);
    assert!(errors(&out).is_empty(), "{:?}", errors(&out));
    let f = frames(&out);
    let buttons: Vec<_> = f[0].iter().filter(|s| s.starts_with("button")).collect();
    assert_eq!(buttons.len(), 2, "{buttons:?}");
    assert!(buttons[0].ends_with(" 0") && buttons[1].ends_with(" 1"));
    let bytes = out.swf.expect("swf");
    let buf = swf::decompress_swf(&bytes[..]).expect("decompress");
    let parsed = swf::parse_swf(&buf).expect("parse");
    for t in &parsed.tags {
        if let Tag::DefineButton2(b) = t {
            assert_eq!(b.records.len(), 1);
            assert_eq!(
                b.records[0].states.bits(),
                0b1111,
                "the only frame serves every state (Flash 8)"
            );
        }
    }
}

#[test]
fn linked_symbols_are_exported_without_instances() {
    let mut d = doc(vec![layer("a", vec![kf(0, 1, vec![square(10.0, 1)])])]);
    add_symbol(
        &mut d,
        "Lib",
        SymbolKind::MovieClip,
        vec![layer("x", vec![kf(0, 1, vec![square(10.0, 1)])])],
    );
    if let Some(s) = std::sync::Arc::make_mut(&mut d.library)
        .symbols
        .get_mut("Lib")
    {
        s.linkage = Some(Linkage {
            identifier: "lib_id".into(),
            export_for_as: true,
            ..Linkage::default()
        });
    }
    let out = run(&d, BuildMode::Release);
    assert!(errors(&out).is_empty(), "{:?}", errors(&out));
    let f = frames(&out);
    assert!(f[0].contains(&"export 1".to_owned()), "{:?}", f[0]);
}

#[test]
fn the_stage_build_strips_scripts() {
    let mut d = doc(vec![layer(
        "a",
        vec![Frame {
            script: Some("trace('x');".into()),
            ..kf(0, 1, {
                let mut i = inst("A", SymbolKind::MovieClip);
                i.script = Some("onClipEvent (load) { trace(1); }".into());
                vec![Element::Instance(i)]
            })
        }],
    )]);
    add_symbol(
        &mut d,
        "A",
        SymbolKind::MovieClip,
        vec![layer(
            "x",
            vec![Frame {
                script: Some("trace('inner');".into()),
                ..kf(0, 2, vec![square(10.0, 1)])
            }],
        )],
    );
    let release = run(&d, BuildMode::Release);
    let stage = run(&d, BuildMode::Stage);
    assert!(errors(&release).is_empty() && errors(&stage).is_empty());
    let hook = jazari_as2::stage_goto_hook().expect("hook");
    let bytes = stage.swf.expect("swf");
    let buf = swf::decompress_swf(&bytes[..]).expect("decompress");
    let parsed = swf::parse_swf(&buf).expect("parse");
    let mut root_actions = Vec::new();
    for t in &parsed.tags {
        match t {
            Tag::DoAction(a) => root_actions.push(a.to_vec()),
            Tag::PlaceObject(p) => assert!(p.clip_actions.is_none()),
            Tag::DefineSprite(s) => {
                let acts: Vec<_> = s
                    .tags
                    .iter()
                    .filter(|t| matches!(t, Tag::DoAction(_)))
                    .collect();
                assert_eq!(acts, vec![&Tag::DoAction(&[0x07, 0x00])]);
            }
            _ => {}
        }
    }
    assert_eq!(root_actions, vec![hook]);
}
