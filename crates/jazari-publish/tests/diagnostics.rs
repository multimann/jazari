//! Document-level diagnostics: the ActionScript 3 summary and errors in
//! linkage class files, located at the symbol that names the class.

mod common;

use jazari_publish::{BuildMode, Severity};
use jazari_xfl::Document;
use jazari_xfl::model::{Frame, Layer, Linkage, Symbol, SymbolKind, Timeline};

use common::publish_doc;

/// A one-scene document whose `actions` layer has one keyframe per script.
fn scripted(actionscript_version: u8, scripts: &[&str]) -> Document {
    let mut doc = Document::default();
    doc.publish.actionscript_version = actionscript_version;
    let mut scene = Timeline::new("Scene 1");
    scene.layers.push(Layer {
        name: "actions".to_owned(),
        frames: scripts
            .iter()
            .enumerate()
            .map(|(i, s)| Frame {
                index: i as u32,
                script: Some((*s).to_owned()),
                ..Frame::default()
            })
            .collect(),
        ..Layer::default()
    });
    doc.scenes.push(scene);
    doc
}

/// AS3 that cannot compile as AS2, and a script valid in both.
const AS3_ONLY: &str = "import flash.events.MouseEvent;\nvar speed:* = 4;\n";
const BOTH: &str = "stop();\n";

#[test]
fn an_actionscript_3_document_gets_one_summary_before_its_script_errors() {
    let doc = scripted(
        3,
        &[AS3_ONLY, BOTH, AS3_ONLY.replace("speed", "size").as_str()],
    );
    let out = publish_doc(&doc, BuildMode::Release);
    assert!(out.swf.is_some());
    let summaries: Vec<usize> = out
        .diagnostics
        .iter()
        .enumerate()
        .filter(|(_, d)| d.message.contains("ActionScript 3 document"))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(summaries.len(), 1, "{:#?}", out.diagnostics);
    let summary = &out.diagnostics[summaries[0]];
    assert_eq!(summary.severity, Severity::Error);
    assert!(
        summary.message.contains("2 scripts did not compile"),
        "{}",
        summary.message
    );
    let first_script_error = out
        .diagnostics
        .iter()
        .position(|d| d.line > 0)
        .expect("script errors stay listed");
    assert!(summaries[0] < first_script_error);
    assert!(
        !out.diagnostics
            .iter()
            .any(|d| d.message.contains("published as ActionScript 2")),
        "the summary replaces the old warning"
    );
}

#[test]
fn the_summary_counts_scripts_not_errors() {
    // Every import Rascal cannot load is an error of its own: one script
    // with three of them, and one with a syntax error.
    let imports = "import flash.events.Event;\nimport flash.display.MovieClip;\n\
                   import flash.text.TextField;\n";
    let doc = scripted(3, &[imports, BOTH, AS3_ONLY]);
    let out = publish_doc(&doc, BuildMode::Release);
    let located = out.diagnostics.iter().filter(|d| d.line > 0).count();
    assert!(located >= 4, "{:#?}", out.diagnostics);
    let summary = out
        .diagnostics
        .iter()
        .find(|d| d.message.contains("ActionScript 3 document"))
        .expect("a summary");
    assert!(
        summary.message.contains("2 scripts did not compile"),
        "{}",
        summary.message
    );
}

#[test]
fn the_stage_build_of_an_actionscript_3_document_warns_once() {
    let doc = scripted(3, &[AS3_ONLY]);
    let out = publish_doc(&doc, BuildMode::Stage);
    let notes: Vec<_> = out
        .diagnostics
        .iter()
        .filter(|d| d.message.contains("ActionScript 3 document"))
        .collect();
    assert_eq!(notes.len(), 1, "{:#?}", out.diagnostics);
    assert_eq!(notes[0].severity, Severity::Warning);
}

#[test]
fn an_actionscript_2_document_gets_no_summary() {
    let out = publish_doc(&scripted(2, &[BOTH]), BuildMode::Release);
    assert!(
        out.diagnostics
            .iter()
            .all(|d| !d.message.contains("ActionScript 3")),
        "{:#?}",
        out.diagnostics
    );
}

#[test]
fn a_missing_linkage_class_is_located_at_its_symbol() {
    let mut doc = scripted(2, &[BOTH]);
    let name = "ui/Ball";
    std::sync::Arc::make_mut(&mut doc.library).symbols.insert(
        name.to_owned(),
        Symbol {
            name: name.to_owned(),
            kind: SymbolKind::MovieClip,
            timeline: Timeline::new(name),
            linkage: Some(Linkage {
                identifier: "ball".to_owned(),
                export_for_as: true,
                export_in_first_frame: true,
                class_name: Some("com.example.MissingBall".to_owned()),
                base_class: None,
            }),
            scale9: None,
        },
    );
    let out = publish_doc(&doc, BuildMode::Release);
    let class_errors: Vec<_> = out
        .diagnostics
        .iter()
        .filter(|d| d.message.contains("com.example.MissingBall"))
        .collect();
    assert!(!class_errors.is_empty(), "{:#?}", out.diagnostics);
    for d in class_errors {
        assert_eq!(d.origin.timeline.as_deref(), Some(name), "{d}");
        assert!(
            d.message
                .starts_with("linkage class 'com.example.MissingBall': "),
            "{d}"
        );
    }
}
