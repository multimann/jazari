//! `lower_document` as a whole: what the lowered copy changes, the
//! document-level diagnostics, the summary, line statuses, `remap` and the
//! runtime class helper (section 3.4, item 2, and section 4).

mod support;

use jazari_as2::{CompilerOptions, Diagnostic, Origin, Severity};
use jazari_as3::timeline::TimelineRef;
use jazari_as3::{Code, LineStatus, RUNTIME_CLASS, add_runtime, lower_document};
use jazari_xfl::model::{Element, Frame, Layer, Linkage, SymbolInstance, SymbolKind};
use support::{Spec, find};

fn spec(document: &str) -> Spec {
    Spec::parse(document)
}

#[test]
fn the_copy_holds_the_as2_and_says_actionscript_2() {
    let spec = spec("symbol Btn button 4\ninstance root 1-10 okBtn button Btn")
        .with_script("root", 1, "stop();\nokBtn.addEventListener(MouseEvent.CLICK, go);\nfunction go(e:MouseEvent):void { play(); }")
        .with_script("root", 3, "var bad = new Timer(5);");
    let doc = spec.document();
    let lowered = lower_document(&doc);
    assert_eq!(lowered.doc.publish.actionscript_version, 2);
    assert_eq!(
        doc.publish.actionscript_version, 3,
        "the original is untouched"
    );
    let actions = &lowered.doc.scenes[0].layers[0];
    assert_eq!(actions.name, "Actions");
    let first = actions.frames[0].script.as_deref().expect("published");
    assert!(
        first
            .starts_with("stop();\njazari.as3.Runtime.listen(this, okBtn, \"click\", go, \"go\");")
    );
    assert_eq!(
        actions.frames[1].script, None,
        "a script with an error is left out"
    );
    // Layer and frame structure stay identical.
    assert_eq!(
        lowered.doc.scenes[0].layers.len(),
        doc.scenes[0].layers.len()
    );
    assert_eq!(actions.frames.len(), doc.scenes[0].layers[0].frames.len());
    assert_eq!(lowered.summary.scripts, 2);
    assert_eq!(lowered.summary.published, 1);
    assert_eq!(lowered.summary.not_published, 1);
}

#[test]
fn the_summary_comes_first() {
    let spec =
        spec("")
            .with_script("root", 1, "stop();")
            .with_script("root", 2, "var t = new Timer(1);");
    let lowered = lower_document(&spec.document());
    let first = &lowered.diagnostics[0];
    assert_eq!(first.severity, Severity::Error);
    assert_eq!(first.origin.file.as_deref(), Some("PublishSettings.xml"));
    assert_eq!(
        first.message,
        "ActionScript 3: 1 of 2 frame scripts translated to ActionScript 2; 1 is not published (see below)"
    );
    let ok = lower_document(&Spec::parse("").with_script("root", 1, "stop();").document());
    assert_eq!(ok.diagnostics[0].severity, Severity::Info);
    assert_eq!(
        ok.diagnostics[0].message,
        "ActionScript 3: 1 of 1 frame script translated to ActionScript 2"
    );
}

#[test]
fn script_diagnostics_are_located_and_positioned() {
    let spec = spec("scene Scene 1 5\nscene Quiz 5").with_script(
        "root",
        7,
        "stop();\n  gotoAndPlay(1, \"Quizz\");",
    );
    let lowered = lower_document(&spec.document());
    let d = lowered
        .diagnostics
        .iter()
        .find(|d| d.message.contains("Quizz"))
        .expect("the unknown scene");
    assert_eq!(
        d.to_string(),
        "error: Quiz › layer 'Actions' › frame 2, line 2, column 18: there is no scene named 'Quizz'"
    );
}

#[test]
fn an_actionscript_2_document_comes_back_unchanged() {
    let mut doc = Spec::parse("").with_script("root", 1, "stop();").document();
    doc.publish.actionscript_version = 2;
    let lowered = lower_document(&doc);
    assert_eq!(lowered.doc, doc);
    assert!(lowered.translations.is_empty());
    assert!(lowered.diagnostics.is_empty());
}

#[test]
fn instance_scripts_linkage_classes_and_the_document_class_are_reported() {
    let mut doc = Spec::parse("symbol Box movieclip 1\ninstance root 1-10 box movieclip Box")
        .with_script("root", 1, "stop();")
        .document();
    // An on() script left on the instance, and an AS3 linkage class.
    let layer = doc.scenes[0]
        .layers
        .iter_mut()
        .find(|l| l.name == "Layer 1")
        .expect("instance layer");
    if let Element::Instance(SymbolInstance { script, .. }) = &mut layer.frames[0].elements[0] {
        *script = Some("on (release) { play(); }".to_owned());
    }
    std::sync::Arc::make_mut(&mut doc.library).symbols["Box"].linkage = Some(Linkage {
        identifier: "Box".to_owned(),
        export_for_as: true,
        class_name: Some("Box".to_owned()),
        base_class: Some("flash.display.MovieClip".to_owned()),
        ..Linkage::default()
    });
    doc.publish.document_class = Some("Main".to_owned());
    let lowered = lower_document(&doc);
    let messages: Vec<String> = lowered
        .diagnostics
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(messages.contains(&"error: PublishSettings.xml: the document class 'Main' is ActionScript 3 class code and is not translated; frame scripts still run, but its members do not exist".to_owned()), "{messages:#?}");
    assert!(messages.contains(&"warning: Scene 1 › layer 'Layer 1' › frame 1 › instance 'box': the on()/onClipEvent() script of this instance is ignored: ActionScript 3 documents have no instance scripts".to_owned()), "{messages:#?}");
    assert!(messages.contains(&"warning: Box: the linkage class 'Box' is ActionScript 3 class code and is not translated; the symbol is published without a class".to_owned()), "{messages:#?}");
    let box_linkage = lowered.doc.library.symbols["Box"]
        .linkage
        .as_ref()
        .expect("linkage kept");
    assert_eq!(box_linkage.class_name, None);
    assert_eq!(box_linkage.identifier, "Box");
    let layer = lowered.doc.scenes[0]
        .layers
        .iter()
        .find(|l| l.name == "Layer 1")
        .expect("instance layer");
    match &layer.frames[0].elements[0] {
        Element::Instance(i) => assert_eq!(i.script, None),
        _ => panic!("instance expected"),
    }
}

#[test]
fn button_and_graphic_symbol_scripts_are_dropped() {
    let spec = spec("symbol Btn button 4\nsymbol Art graphic 2")
        .with_script("Btn", 1, "stop();")
        .with_script("Art", 1, "stop();");
    let doc = spec.document();
    let lowered = lower_document(&doc);
    assert!(lowered.translations.is_empty(), "neither runs scripts");
    assert_eq!(
        lowered.doc.library.symbols["Btn"].timeline.layers[0].frames[0].script,
        None
    );
    assert_eq!(
        lowered.doc.library.symbols["Art"].timeline.layers[0].frames[0].script,
        None
    );
    let ignored: Vec<&Diagnostic> = lowered
        .diagnostics
        .iter()
        .filter(|d| d.message.contains("button symbol"))
        .collect();
    assert_eq!(ignored.len(), 1, "a warning for the button only");
    assert_eq!(ignored[0].severity, Severity::Warning);
}

#[test]
fn identical_warnings_are_grouped_once() {
    let spec = spec("symbol Card movieclip 1\ninstance root 1-10 a movieclip Card\ninstance root 1-10 b movieclip Card")
        .with_script("root", 1, "a.addEventListener(MouseEvent.MOUSE_UP, f);\nb.addEventListener(MouseEvent.MOUSE_UP, f);\nfunction f(e):void {}");
    let lowered = lower_document(&spec.document());
    let up: Vec<&Diagnostic> = lowered
        .diagnostics
        .iter()
        .filter(|d| d.message.contains("MOUSE_UP"))
        .collect();
    assert_eq!(up.len(), 1);
    assert!(
        up[0].message.ends_with("(2 times in this document)"),
        "{}",
        up[0].message
    );
    // Each translation still has both.
    let t = &lowered.translations[0];
    assert_eq!(
        t.diagnostics
            .iter()
            .filter(|d| d.code == Code::ApproxEvent)
            .count(),
        2
    );
}

#[test]
fn line_statuses_follow_edits_and_diagnostics() {
    let spec = spec("symbol Card movieclip 1\ninstance root 1-10 card movieclip Card").with_script(
        "root",
        1,
        "// note\ncard.x = 5;\ncard.addEventListener(MouseEvent.MOUSE_UP, f);\nvar t = new Timer(1);\nfunction f(e):void {}",
    );
    let lowered = lower_document(&spec.document());
    let t = find(&lowered, &spec, "root", 1);
    assert_eq!(
        t.lines,
        vec![
            LineStatus::Verbatim,
            LineStatus::Rewritten,
            LineStatus::Approximated,
            LineStatus::Untranslated,
            LineStatus::Rewritten,
        ]
    );
    assert_eq!(t.line_map, vec![1, 2, 3, 4, 5]);
    assert!(!t.published);
}

#[test]
fn remap_turns_errors_on_generated_text_into_internal_errors() {
    let spec = spec("").with_script("root", 1, "stop();");
    let lowered = lower_document(&spec.document());
    let origin = lowered.translations[0].origin.clone();
    let rascal = Diagnostic {
        severity: Severity::Error,
        message: "Syntax error.".to_owned(),
        origin: origin.clone(),
        line: 1,
        column: 3,
    };
    let other = Diagnostic {
        severity: Severity::Warning,
        message: "something about a shape".to_owned(),
        origin: Origin {
            instance: Some("shape 1".to_owned()),
            ..origin.clone()
        },
        line: 0,
        column: 0,
    };
    let runtime = Diagnostic {
        severity: Severity::Error,
        message: "Unexpected token".to_owned(),
        origin: Origin {
            file: Some(format!("class {RUNTIME_CLASS}")),
            ..Origin::default()
        },
        line: 4,
        column: 1,
    };
    let mapped = lowered.remap(vec![rascal, other.clone(), runtime]);
    assert_eq!(
        mapped[0].message,
        "internal translation error: the generated AS2 (line 1) does not compile: Syntax error.; please report this script"
    );
    assert_eq!(
        (mapped[0].line, mapped[0].column),
        (1, 3),
        "lines are the AS3 lines"
    );
    assert_eq!(mapped[1], other);
    assert!(
        mapped[2]
            .message
            .starts_with("internal translation error: the ActionScript 3 runtime class")
    );
}

/// A layer of the first scene with one script on frame 1.
fn script_layer(name: &str, script: &str) -> Layer {
    Layer {
        name: name.to_owned(),
        frames: vec![Frame {
            index: 0,
            script: Some(script.to_owned()),
            ..Frame::default()
        }],
        ..Layer::default()
    }
}

#[test]
fn a_script_that_throws_stops_the_scripts_below_it_on_its_frame() {
    // Animate compiles one frame's scripts into one method, top layer
    // first: after #1009 in the 'Actions' layer, AS3 runs nothing of the
    // layers below it on that frame, and the layers above run as usual.
    let spec = spec("symbol Btn button 4\ninstance root 3-10 ghost movieclip Btn")
        .with_script("root", 1, "trace(\"top\");\nghost.x = 5;")
        .with_script("root", 2, "trace(\"next\");");
    let mut doc = spec.document();
    let layers = &mut doc.scenes[0].layers;
    layers.insert(0, script_layer("Above", "trace(\"above\");"));
    layers.push(script_layer(
        "Below",
        "trace(\"below\");\nvar n:int;\nfunction f():void {}",
    ));
    let lowered = lower_document(&doc);
    let on = |layer: &str, frame: u32| {
        lowered
            .translations
            .iter()
            .find(|t| t.origin.layer.as_deref() == Some(layer) && t.origin.frame == Some(frame))
            .expect("translated")
    };
    assert_eq!(on("Above", 0).as2, "trace(\"above\");");
    assert_eq!(
        on("Actions", 0).as2,
        "trace(\"top\");\nif (false) { ghost._x = 5; }"
    );
    assert_eq!(on("Actions", 1).as2, "trace(\"next\");");
    let below = on("Below", 0);
    assert_eq!(
        below.as2,
        "if (false) { trace(\"below\"); }\nif (n === undefined) n = 0; if (false) { var n; }\n\
         function f() {}"
    );
    assert!(below.published);
    let found: Vec<(Code, Severity, usize)> = below
        .diagnostics
        .iter()
        .map(|d| (d.code, d.severity, d.span.start))
        .collect();
    assert_eq!(found, vec![(Code::InstanceAbsent, Severity::Warning, 0)]);
    assert!(below.diagnostics[0].message.contains("layer 'Actions'"));
}

#[test]
fn line_breaks_of_every_kind_survive_the_translation() {
    // A lone CR beside LFs, and a line comment that U+2028 ends in AS3:
    // the stop() after it must stay code in the AS2.
    for (src, has) in [
        ("t\ras\ne", ""),
        (
            "var a = 1;\r\n// stop here\u{2028}stop();\rtrace(a)",
            "/* stop here*/ stop();",
        ),
        ("stop()\u{2028}play()", "stop(); play();"),
    ] {
        let lowered = lower_document(&spec("").with_script("root", 1, src).document());
        let t = &lowered.translations[0];
        assert!(
            !t.diagnostics.iter().any(|d| d.code == Code::Internal),
            "{src:?}: {:?}",
            t.diagnostics
        );
        assert_eq!(
            jazari_as2::LineIndex::new(&t.as2).line_count(),
            jazari_as2::LineIndex::new(src).line_count(),
            "{src:?}"
        );
        assert!(t.as2.contains(has), "{src:?}: {:?}", t.as2);
        assert!(!t.as2.contains(['\u{2028}', '\u{2029}']), "{:?}", t.as2);
    }
}

#[test]
fn the_summary_after_a_publish_counts_rejected_scripts() {
    let spec = spec("")
        .with_script("root", 1, "stop();")
        .with_script("root", 2, "play();");
    let lowered = lower_document(&spec.document());
    assert_eq!(
        lowered.diagnostics[0].message,
        "ActionScript 3: 2 of 2 frame scripts translated to ActionScript 2"
    );
    let rejected = Diagnostic {
        severity: Severity::Error,
        message: "Syntax error.".to_owned(),
        origin: lowered.translations[1].origin.clone(),
        line: 1,
        column: 1,
    };
    let remapped = lowered.remap(vec![rejected]);
    let summary = lowered.summary_after_publish(&remapped);
    assert_eq!(
        summary.message,
        "ActionScript 3: 1 of 2 frame scripts translated to ActionScript 2; 1 is not published (see below)"
    );
    assert_eq!(summary.severity, Severity::Error);
    assert_eq!(lowered.summary_after_publish(&[]), lowered.diagnostics[0]);
}

#[test]
fn the_runtime_is_a_virtual_class_that_shadows_class_files() {
    let dir = std::env::temp_dir().join(format!("jazari-as3-shadow-{}", std::process::id()));
    let file = dir.join("jazari/as3/Runtime.as");
    std::fs::create_dir_all(file.parent().expect("parent")).expect("dirs");
    std::fs::write(&file, "class jazari.as3.Runtime {}").expect("class file");
    let mut options = CompilerOptions {
        class_paths: vec![dir.clone()],
        cache: false,
        ..CompilerOptions::default()
    };
    let notes = add_runtime(&mut options);
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].severity, Severity::Warning);
    assert!(notes[0].message.contains("Runtime.as"));
    assert_eq!(
        options
            .virtual_classes
            .get(RUNTIME_CLASS)
            .map(String::as_str),
        Some(jazari_as3::RUNTIME_SOURCE)
    );
    // The class compiles as the publisher compiles it.
    let compiler = jazari_as2::Compiler::new(options);
    compiler
        .compile_frame(
            "jazari.as3.Runtime.buttonMode(this, true);",
            &Origin::default(),
        )
        .expect("a script using the runtime compiles");
    assert_eq!(
        compiler.referenced_classes(),
        vec![RUNTIME_CLASS.to_owned()]
    );
    let modules = compiler
        .compile_classes(&compiler.referenced_classes())
        .expect("the runtime class compiles");
    assert_eq!(modules.len(), 1);
}

#[test]
fn timeline_info_describes_the_root_and_symbols() {
    let spec = spec(
        "scene Scene 1 4\nscene Quiz 6\nsymbol Door movieclip 3\ninstance root 2-4 door movieclip Door layer Things\nlabel root 6 ask\nlabel Door 2 open",
    )
    .with_script("root", 6, "var score:int = 0;\nfunction ask():void {}\ndoor.addEventListener(MouseEvent.CLICK, ask);")
    .with_script("Door", 1, "stop();");
    let doc = spec.document();
    let lowered = lower_document(&doc);
    assert_eq!(lowered.translations.len(), 2);
    let mut root = jazari_as3::timeline::TimelineInfo::new(&doc, &TimelineRef::Root).expect("root");
    assert_eq!(root.kind, jazari_as3::timeline::TimelineKind::Scenes);
    assert_eq!(
        root.scenes,
        vec![("Scene 1".to_owned(), 0), ("Quiz".to_owned(), 4)]
    );
    assert_eq!(root.frame_count, 10);
    let door = &root.instances["door"];
    assert_eq!(door.len(), 1);
    assert_eq!(door[0].frames, 1..4);
    assert_eq!(door[0].layer_name, "Things");
    assert_eq!(door[0].symbol.as_deref(), Some("Door"));
    assert_eq!(root.labels[0].name, "ask");
    assert_eq!(root.labels[0].frame, 5);
    assert_eq!(root.labels[0].scene, Some(1));
    assert_eq!(root.scripts.len(), 1);
    assert_eq!(root.scripts[0].scene, Some(1));
    assert_eq!(root.scripts[0].local_frame, 1);
    let parse = jazari_as3::parse(
        doc.scenes[1].layers[0].frames[0]
            .script
            .as_deref()
            .expect("script"),
    );
    root.collect(&[Some(parse.script())], &[parse.source()]);
    let names: Vec<(&str, &jazari_as3::timeline::DeclKind)> = root
        .declarations
        .iter()
        .map(|d| (d.name.as_str(), &d.kind))
        .collect();
    assert_eq!(names.len(), 2);
    assert_eq!(names[0].0, "score");
    assert_eq!(names[1].0, "ask");
    assert_eq!(root.registrations.len(), 1);
    assert_eq!(
        root.registrations[0].receiver,
        jazari_as3::timeline::Receiver::Own(vec!["door".to_owned()])
    );
    assert_eq!(root.registrations[0].event.as_deref(), Some("click"));
    let sym =
        jazari_as3::timeline::TimelineInfo::new(&doc, &TimelineRef::Symbol("Door".to_owned()))
            .expect("symbol");
    assert_eq!(sym.kind, jazari_as3::timeline::TimelineKind::MovieClip);
    assert!(sym.scenes.is_empty());
    assert_eq!(sym.labels[0].frame, 1);
    let _ = SymbolKind::MovieClip;
}

#[test]
fn nested_comparisons_lower_in_polynomial_time() {
    // Classifying a comparison's side classifies the comparisons nested in
    // it. When each comparison classified a side several times, every
    // level of this chain cost about 2.8 times the one inside it: 14
    // levels took minutes, the 31 the parser allows would never finish.
    const LEVELS: usize = 31;
    let mut chain = "s < s".to_owned();
    for _ in 0..LEVELS {
        chain = format!("(({chain}) && t) < s");
    }
    let script =
        format!("var s:String = \"a\";\nvar t:Boolean = true;\nvar b:Boolean = {chain};\nstop();");
    let (done, lowered) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let doc = spec("").with_script("root", 1, &script).document();
        let lowered = lower_document(&doc);
        let _ = done.send(lowered.doc.scenes[0].layers[0].frames[0].script.clone());
    });
    let script = lowered
        .recv_timeout(std::time::Duration::from_secs(120))
        .expect("lowered within two minutes")
        .expect("published");
    let line = script.lines().nth(2).expect("third line");
    // The innermost comparison is of two strings, the next converts `s`,
    // and every comparison's value is made a boolean.
    assert_eq!(line.matches("jazari.as3.Runtime.less(s, s)").count(), 1);
    assert_eq!(line.matches("jazari.as3.Runtime.num(s)").count(), 1);
    assert_eq!(line.matches("!!(").count(), LEVELS);
}
