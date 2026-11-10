//! AS2 class modules when a class does not compile. Flash 8 reports the
//! class, leaves it out together with the classes that need it (a subclass,
//! a class that calls it) and publishes the others; the frame scripts still
//! run, the missing class reading as undefined. Checked in the Flash 8
//! oracle on 2026-11-10 (`docs/research/as3-to-as2.md`, section 9.2): a
//! syntax error and an unknown type, a broken class next to a good one,
//! next to classes that need it and next to `jazari.as3.Runtime`.

mod common;

use std::path::{Path, PathBuf};

use jazari_as2::{Compiler, CompilerOptions};
use jazari_publish::{BuildMode, PublishOptions, PublishOutput, Severity, publish};
use jazari_xfl::Document;
use jazari_xfl::model::{Frame, Layer, Timeline};

use common::with_parsed;

const GOOD: &str =
    "class probe.Good {\n\tstatic function hello():String {\n\t\treturn \"good\";\n\t}\n}\n";
const OTHER: &str =
    "class probe.Other {\n\tstatic function hi():String {\n\t\treturn \"other\";\n\t}\n}\n";
const BROKEN: &str =
    "class probe.Broken {\n\tstatic function oops():String {\n\t\treturn \"x\" + ;\n\t}\n}\n";
const SUB: &str =
    "class probe.Sub extends probe.Broken {\n\tfunction Sub() {\n\t\tsuper();\n\t}\n}\n";
const USER: &str = "class probe.User {\n\tstatic function use():String {\n\t\treturn \"user \" + probe.Broken.oops();\n\t}\n}\n";
/// A class served from memory, as the translator's runtime class is.
const HELPER: &str = "class jazari.test.Helper {\n\tstatic function hello():String {\n\t\treturn \"helper\";\n\t}\n}\n";

/// A fresh folder `name` under the test target's temporary directory,
/// holding `files` (path relative to it, text).
fn class_path(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("classes")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let file = dir.join(path);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("create folder");
        std::fs::write(&file, text).expect("write class");
    }
    dir
}

/// A one-frame AS2 document running `script`.
fn scripted(script: &str) -> Document {
    let mut doc = Document::default();
    doc.publish.actionscript_version = 2;
    let mut scene = Timeline::new("Scene 1");
    scene.layers.push(Layer {
        name: "actions".to_owned(),
        frames: vec![Frame {
            index: 0,
            script: Some(script.to_owned()),
            ..Frame::default()
        }],
        ..Layer::default()
    });
    doc.scenes.push(scene);
    doc
}

fn publish_with(doc: &Document, options: CompilerOptions) -> PublishOutput {
    let fonts = jazari_text::FontLibrary::embedded_only();
    publish(
        doc,
        &PublishOptions {
            mode: BuildMode::Release,
            compress: false,
        },
        &fonts,
        &Compiler::new(options),
    )
}

/// The class modules of a SWF (`__Packages.<name>` exports, in tag order)
/// and whether its root has a frame script.
fn modules(swf: &[u8]) -> (Vec<String>, bool) {
    with_parsed(swf, |parsed| {
        let mut names = Vec::new();
        let mut script = false;
        for tag in &parsed.tags {
            match tag {
                swf::Tag::ExportAssets(assets) => names.extend(assets.iter().filter_map(|a| {
                    let name = a.name.to_str_lossy(swf::UTF_8);
                    name.strip_prefix("__Packages.").map(str::to_owned)
                })),
                swf::Tag::DoAction(_) => script = true,
                _ => {}
            }
        }
        (names, script)
    })
}

fn errors(out: &PublishOutput) -> Vec<String> {
    out.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(ToString::to_string)
        .collect()
}

#[test]
fn a_broken_class_is_left_out_and_the_others_are_published() {
    let dir = class_path(
        "broken-and-good",
        &[
            ("probe/Good.as", GOOD),
            ("probe/Other.as", OTHER),
            ("probe/Broken.as", BROKEN),
        ],
    );
    let doc = scripted(
        "trace(probe.Good.hello());\ntrace(probe.Other.hi());\ntrace(probe.Broken.oops());\n",
    );
    let out = publish_with(
        &doc,
        CompilerOptions {
            class_paths: vec![dir],
            ..CompilerOptions::default()
        },
    );
    let (names, script) = modules(out.swf.as_deref().expect("published"));
    assert_eq!(names, ["probe.Good", "probe.Other"]);
    assert!(script, "the frame script is published");
    let errors = errors(&out);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("probe/Broken.as, line 3"), "{errors:?}");
}

#[test]
fn the_classes_that_need_a_broken_class_are_left_out_with_it() {
    let dir = class_path(
        "needing-broken",
        &[
            ("probe/Other.as", OTHER),
            ("probe/Broken.as", BROKEN),
            ("probe/Sub.as", SUB),
            ("probe/User.as", USER),
        ],
    );
    let doc =
        scripted("trace(typeof probe.Sub);\ntrace(probe.Other.hi());\ntrace(probe.User.use());\n");
    let out = publish_with(
        &doc,
        CompilerOptions {
            class_paths: vec![dir],
            ..CompilerOptions::default()
        },
    );
    let (names, _) = modules(out.swf.as_deref().expect("published"));
    assert_eq!(names, ["probe.Other"]);
    let errors = errors(&out);
    assert!(
        !errors.is_empty() && errors.iter().all(|e| e.contains("probe/Broken.as")),
        "{errors:?}"
    );
}

#[test]
fn a_virtual_class_survives_a_broken_class_file() {
    let dir = class_path("virtual-and-broken", &[("probe/Broken.as", BROKEN)]);
    let doc = scripted("trace(jazari.test.Helper.hello());\ntrace(probe.Broken.oops());\n");
    let out = publish_with(
        &doc,
        CompilerOptions {
            class_paths: vec![dir],
            virtual_classes: [("jazari.test.Helper".to_owned(), HELPER.to_owned())].into(),
            ..CompilerOptions::default()
        },
    );
    let (names, _) = modules(out.swf.as_deref().expect("published"));
    assert_eq!(names, ["jazari.test.Helper"]);
    assert_eq!(errors(&out).len(), 1, "{:?}", errors(&out));
}

#[test]
fn two_classes_with_a_static_main_are_both_published() {
    // Rascal rejects them together (MTASC's entry point); Flash 8 publishes
    // both and calls neither main.
    let main = |name: &str, f: &str| {
        format!(
            "class probe.{name} {{\n\tstatic function main() {{ trace(\"{name} main\"); }}\n\
             \tstatic function {f}() {{ return \"{f}\"; }}\n}}\n"
        )
    };
    let (a, b) = (main("A", "a"), main("B", "b"));
    let dir = class_path("two-mains", &[("probe/A.as", &a), ("probe/B.as", &b)]);
    let compiler_options = CompilerOptions {
        class_paths: vec![dir],
        ..CompilerOptions::default()
    };
    let names = ["probe.A".to_owned(), "probe.B".to_owned()];
    assert!(
        Compiler::new(compiler_options.clone())
            .compile_classes(&names)
            .is_err(),
        "Rascal still rejects the pair"
    );
    let out = publish_with(
        &scripted("trace(probe.A.a() + probe.B.b());\n"),
        compiler_options,
    );
    assert!(errors(&out).is_empty(), "{:?}", errors(&out));
    let (names, _) = modules(out.swf.as_deref().expect("published"));
    assert_eq!(names, ["probe.A", "probe.B"]);
}

#[test]
fn classes_that_all_compile_are_published_together() {
    let dir = class_path(
        "all-good",
        &[("probe/Good.as", GOOD), ("probe/Other.as", OTHER)],
    );
    let doc = scripted("trace(probe.Good.hello());\ntrace(probe.Other.hi());\n");
    let options = CompilerOptions {
        class_paths: vec![dir],
        ..CompilerOptions::default()
    };
    let out = publish_with(&doc, options.clone());
    assert!(errors(&out).is_empty(), "{:?}", errors(&out));
    let (names, _) = modules(out.swf.as_deref().expect("published"));
    assert_eq!(names, ["probe.Good", "probe.Other"]);
    // The modules are those of one compile of every class.
    let compiler = Compiler::new(options);
    let joint = compiler
        .compile_classes(&["probe.Good".to_owned(), "probe.Other".to_owned()])
        .expect("both compile");
    let swf = out.swf.expect("published");
    with_parsed(&swf, |parsed| {
        let init: Vec<&[u8]> = parsed
            .tags
            .iter()
            .filter_map(|t| match t {
                swf::Tag::DoInitAction { action_data, .. } => Some(*action_data),
                _ => None,
            })
            .collect();
        let want: Vec<&[u8]> = joint.iter().map(|m| m.actions.as_slice()).collect();
        assert_eq!(init, want);
    });
}
