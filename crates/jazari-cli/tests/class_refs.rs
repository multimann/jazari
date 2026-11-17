//! The classes a frame script pulls into the SWF, against Flash 8.
//!
//! `tests/fixtures/class-refs` is a Flash 8 probe (MANIFEST, class-refs;
//! builder in `tools/oracle/fixtures/class-refs`): one frame script that
//! names classes of its class path in every way, and Flash 8's own
//! `flash8.swf` and Test Movie trace. Flash 8 publishes a class the code
//! names: a bare `A.hello()`, `A.v`, `f = A`, `instanceof A`, `new A()`, a
//! cast, a type annotation, a qualified type annotation (`var b:p1.p2.B`, a
//! parameter or return type), a dotted call, an imported name the code
//! uses, and a class named only by another published class. It leaves out a
//! name a local variable hides, a member name (`o.A`), an import the code
//! never uses and an unused class. The document is published here from the
//! same script with the same class path; its class modules must be Flash
//! 8's (as a set: the order is each compiler's own) and its trace, played
//! headless in Ruffle, Flash 8's.

use std::path::{Path, PathBuf};

use jazari_as2::{Compiler, CompilerOptions};
use jazari_preview::{LogKind, RunInput, run_headless_with};
use jazari_publish::{BuildMode, PublishOptions};
use jazari_xfl::Document;
use jazari_xfl::model::{Frame, Layer, Timeline};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/class-refs")
        .canonicalize()
        .expect("the class-refs fixture")
}

/// The `__Packages.` names `swf` exports, sorted.
fn exported_classes(swf: &[u8]) -> Vec<String> {
    let buf = swf::decompress_swf(swf).expect("the SWF reads");
    let parsed = swf::parse_swf(&buf).expect("the SWF parses");
    let mut names: Vec<String> = parsed
        .tags
        .iter()
        .filter_map(|t| match t {
            swf::Tag::ExportAssets(assets) => Some(assets),
            _ => None,
        })
        .flatten()
        .map(|a| a.name.to_str_lossy(swf::UTF_8).into_owned())
        .collect();
    names.sort();
    names
}

/// Publishes a one-frame document holding `frame1.as`, with the fixture's
/// `classes` folder as its class path, as the CLI would.
fn publish() -> Vec<u8> {
    let dir = fixture();
    let script = std::fs::read_to_string(dir.join("frame1.as")).expect("frame1.as");
    let mut doc = Document::default();
    doc.publish.actionscript_version = 2;
    let mut scene = Timeline::new("Scene 1");
    scene.layers.push(Layer {
        name: "Layer 1".to_owned(),
        frames: vec![Frame {
            index: 0,
            script: Some(script),
            ..Frame::default()
        }],
        ..Layer::default()
    });
    doc.scenes.push(scene);
    let compiler = Compiler::new(CompilerOptions {
        class_paths: vec![dir.join("classes")],
        ..Default::default()
    });
    let fonts = jazari_text::FontLibrary::embedded_only();
    let options = PublishOptions {
        mode: BuildMode::Release,
        compress: false,
    };
    let out = jazari_publish::publish(&doc, &options, &fonts, &compiler);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    out.swf.expect("the document publishes")
}

#[test]
fn classes_published_are_flash_8s() {
    let flash8 = std::fs::read(fixture().join("flash8.swf")).expect("flash8.swf");
    let expected = exported_classes(&flash8);
    assert_eq!(
        expected,
        [
            "__Packages.SCast",
            "__Packages.SFromClass",
            "__Packages.SInst",
            "__Packages.SNew",
            "__Packages.SProp",
            "__Packages.SScope",
            "__Packages.SScope2",
            "__Packages.SStatic",
            "__Packages.SType",
            "__Packages.SValue",
            "__Packages.p1.p2.QCall",
            "__Packages.p1.p2.QImpUsed",
            "__Packages.p1.p2.QParam",
            "__Packages.p1.p2.QRet",
            "__Packages.p1.p2.QType",
        ],
        "Flash 8's classes"
    );
    assert_eq!(exported_classes(&publish()), expected);
}

#[test]
fn trace_is_flash_8s() {
    let text = std::fs::read_to_string(fixture().join("flash8-trace.txt")).expect("trace");
    let expected: Vec<&str> = text.trim_start_matches('\u{feff}').lines().collect();
    assert_eq!(expected.first(), Some(&"start"));
    assert_eq!(expected.last(), Some(&"end"));
    let run = run_headless_with(&publish(), 3, &RunInput::default()).expect("plays");
    assert!(!run.halted, "the AVM halts");
    let traces: Vec<&str> = run
        .log
        .iter()
        .filter(|l| l.kind == LogKind::Trace)
        .map(|l| l.text.as_str())
        .collect();
    assert_eq!(traces, expected);
}
