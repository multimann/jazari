//! The publisher takes scene names and first root frames from
//! `Document::scene_table()` (in `jazari-xfl`), for scene scopes and for the
//! scene gotos it compiles. This test checks the table, on every fixture and
//! on documents built here, against what does not come from it: the root
//! timeline the publisher lays out and Flash's naming rule (a blank scene
//! name reads `Scene N`, 1-based).
//!
//! Two checks per document, through the public API only:
//!
//! 1. the table equals the expected scenes: each name as the document gives
//!    it (or `Scene N`), and as first frame the number of root frames the
//!    published `frame_map` gives the scenes before it;
//! 2. a probe script on the first frame of every scene that has frames,
//!    `gotoAndStop("<name>", 1);` for each expected scene name, compiles to
//!    `GotoFrame <expected first frame>` for every name. A name the table
//!    spells differently would resolve against the probe's own scene
//!    instead, so a wrong name shows up as a wrong frame from some scene,
//!    and a wrong start as a wrong frame from every scene.

use std::path::{Path, PathBuf};

use jazari_as2::disasm::{Operand, disassemble};
use jazari_publish::{BuildMode, PublishOptions, PublishOutput, publish};
use jazari_xfl::Document;
use jazari_xfl::model::{
    Edge, Element, FillStyle, Frame, Layer, PathCmd, Pt, Rgba, Shape, Timeline,
};

/// `tests/fixtures` at the repository root.
fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

/// Every fixture `xfl/` folder, one or two levels down (groups such as
/// `tween-probes/<name>`), sorted.
fn fixture_documents() -> Vec<PathBuf> {
    fn subdirs(dir: &Path) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
            .map(|rd| {
                rd.filter_map(Result::ok)
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect()
            })
            .unwrap_or_default();
        out.sort();
        out
    }
    let mut docs = Vec::new();
    for dir in subdirs(&fixtures_dir()) {
        if dir.join("xfl").is_dir() {
            docs.push(dir.join("xfl"));
        } else {
            docs.extend(
                subdirs(&dir)
                    .into_iter()
                    .map(|d| d.join("xfl"))
                    .filter(|x| x.is_dir()),
            );
        }
    }
    docs
}

fn publish_doc(doc: &Document) -> PublishOutput {
    let fonts = jazari_text::FontLibrary::embedded_only();
    let as2 = jazari_as2::Compiler::new(Default::default());
    publish(
        doc,
        &PublishOptions {
            mode: BuildMode::Release,
            compress: false,
        },
        &fonts,
        &as2,
    )
}

/// An AS2 string literal for `text`.
fn literal(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Removes every script, so the probes are the only root actions.
fn strip_scripts(timeline: &mut Timeline) {
    for layer in &mut timeline.layers {
        for frame in &mut layer.frames {
            frame.script = None;
            for element in &mut frame.elements {
                if let Element::Instance(instance) = element {
                    instance.script = None;
                }
            }
        }
    }
}

/// The `GotoFrame` targets of the DoAction tags on each root frame.
fn root_gotos(swf: &[u8]) -> Vec<Vec<i32>> {
    let buf = swf::decompress_swf(swf).expect("decompress");
    let parsed = swf::parse_swf(&buf).expect("parse");
    let mut frames = vec![Vec::new()];
    for tag in &parsed.tags {
        match tag {
            swf::Tag::DoAction(actions) => {
                let code = disassemble(actions, parsed.header.version()).expect("bytecode");
                let current = frames.last_mut().expect("a frame");
                current.extend(code.iter().filter(|i| i.name == "GotoFrame").map(|i| {
                    match i.operands.first() {
                        Some(Operand::Int(frame)) => *frame,
                        other => panic!("GotoFrame operand {other:?}"),
                    }
                }));
            }
            swf::Tag::ShowFrame => frames.push(Vec::new()),
            _ => {}
        }
    }
    frames
}

/// The scenes as the published root timeline lays them out, without the
/// table: each scene's name (`Scene N` when blank) and the number of root
/// frames before it in `frame_map`.
fn expected_scenes(doc: &Document, frame_map: &[(usize, u32)]) -> Vec<(String, u32)> {
    doc.scenes
        .iter()
        .enumerate()
        .map(|(index, scene)| {
            let name = if scene.name.trim().is_empty() {
                format!("Scene {}", index + 1)
            } else {
                scene.name.clone()
            };
            let before = frame_map.iter().filter(|(s, _)| *s < index).count();
            (name, u32::try_from(before).expect("frame count"))
        })
        .collect()
}

/// Runs both checks on `doc`; `what` names it in messages.
fn check_agreement(doc: &Document, what: &str) {
    // 1. The table against the publisher's root layout.
    let out = publish_doc(doc);
    let total: u32 = doc.scenes.iter().map(Timeline::frame_count).sum();
    assert_eq!(out.frame_map.len() as u64, u64::from(total), "{what}");
    let expected = expected_scenes(doc, &out.frame_map);
    assert_eq!(doc.scene_table(), expected, "{what}");

    // 2. Scene gotos, compiled with the scene context the publisher makes.
    let mut probe = doc.clone();
    probe.publish.actionscript_version = 2;
    for scene in &mut probe.scenes {
        strip_scripts(scene);
    }
    for symbol in std::sync::Arc::make_mut(&mut probe.library)
        .symbols
        .values_mut()
    {
        strip_scripts(&mut symbol.timeline);
    }
    // Only the first scene of a name can be reached by name.
    let mut probed: Vec<(&str, u32)> = Vec::new();
    for (name, first) in &expected {
        if !probed.iter().any(|(n, _)| n == name) {
            probed.push((name, *first));
        }
    }
    let script: String = probed
        .iter()
        .map(|(name, _)| format!("gotoAndStop({}, 1);\n", literal(name)))
        .collect();
    for scene in &mut probe.scenes {
        if scene.frame_count() == 0 {
            continue;
        }
        scene.layers.insert(
            0,
            Layer {
                name: "scene-table-probe".into(),
                frames: vec![Frame {
                    index: 0,
                    duration: 1,
                    script: Some(script.clone()),
                    ..Frame::default()
                }],
                ..Layer::default()
            },
        );
    }
    let out = publish_doc(&probe);
    let errors: Vec<String> = out
        .diagnostics
        .iter()
        .filter(|d| d.severity == jazari_publish::Severity::Error)
        .map(ToString::to_string)
        .collect();
    assert!(errors.is_empty(), "{what}: {errors:?}");
    let gotos = root_gotos(&out.swf.expect("published"));
    let targets: Vec<i32> = probed.iter().map(|(_, first)| *first as i32).collect();
    for (index, ((name, first), scene)) in expected.iter().zip(&doc.scenes).enumerate() {
        if scene.frame_count() == 0 {
            continue;
        }
        assert_eq!(
            gotos.get(*first as usize),
            Some(&targets),
            "{what}: the probe on scene {index} ({name:?}, root frame {first})"
        );
    }
}

#[test]
fn scene_table_agrees_with_the_publisher_on_every_fixture() {
    let docs = fixture_documents();
    assert!(docs.len() >= 8, "fixtures not found: {docs:?}");
    let mut several = 0;
    for path in &docs {
        let (doc, _) = jazari_xfl::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        if doc.scenes.len() > 1 {
            several += 1;
        }
        check_agreement(&doc, &path.display().to_string());
    }
    assert!(several >= 1, "no fixture has several scenes");
}

fn square() -> Element {
    Element::Shape(Shape {
        fills: vec![FillStyle::Solid(Rgba::opaque(0, 0, 200))],
        edges: vec![Edge {
            fill0: 0,
            fill1: 1,
            stroke: 0,
            path: vec![
                PathCmd::MoveTo(Pt::new(0.0, 0.0)),
                PathCmd::LineTo(Pt::new(400.0, 0.0)),
                PathCmd::LineTo(Pt::new(400.0, 400.0)),
                PathCmd::LineTo(Pt::new(0.0, 0.0)),
            ],
        }],
        ..Shape::default()
    })
}

/// A scene named `name` with `frames` frames (none for an empty scene).
fn scene(name: &str, frames: u32) -> Timeline {
    let mut timeline = Timeline::new(name);
    if frames > 0 {
        timeline.layers.push(Layer {
            name: "art".into(),
            frames: vec![Frame {
                index: 0,
                duration: frames,
                elements: vec![square()],
                ..Frame::default()
            }],
            ..Layer::default()
        });
    }
    timeline
}

#[test]
fn scene_table_agrees_on_blank_empty_and_quoted_scenes() {
    let doc = Document {
        scenes: vec![
            scene("Intro", 3),
            scene("", 2),    // shown as "Scene 2"
            scene("Gap", 0), // takes no frames
            scene("Quiz \"final\" \\ 2", 4),
            scene("  ", 1), // blank: "Scene 5"
        ],
        ..Document::default()
    };
    check_agreement(&doc, "built document");
    assert_eq!(
        doc.scene_table(),
        [
            ("Intro".to_owned(), 0),
            ("Scene 2".to_owned(), 3),
            ("Gap".to_owned(), 5),
            ("Quiz \"final\" \\ 2".to_owned(), 5),
            ("Scene 5".to_owned(), 9),
        ]
    );
    assert!(Document::default().scene_table().is_empty());
}
