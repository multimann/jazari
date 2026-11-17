//! Ruffle's `Avm1::pop: Stack underflow` warning on the SWFs we publish.
//!
//! Ruffle logs it (at WARN, `core/src/avm1/runtime.rs`) when an action pops
//! an empty stack, and carries on with `undefined`. A plain ActionScript 2
//! movie never does it: the smoke and as2 fixtures, published here from
//! their XFL, and Flash 8's own `flash8.swf` of both, play 30 frames
//! without it.
//!
//! A class module does. Both compilers open it with one step per package
//! segment, `If` jumping to a `Pop` that runs on an empty stack on both
//! paths (`tools/oracle/fixtures/as3-runtime/RESULTS.md`, answer 1; Flash 8
//! writes the same, and Flash Player 8 runs it silently). Ruffle pushes one
//! `undefined` before every `DoInitAction`, which the first step's `Pop`
//! takes, so the runtime class `jazari.as3.Runtime` (two segments) logs
//! exactly one line, on tick 1, from the second step's `Pop`: replacing
//! that `Pop` (or the first) with a `Play`, which leaves the stack alone,
//! removes the line and changes no trace. A class in `k` packages, run on
//! an empty stack, logs `k - 1` lines (none for `k` = 0 or 1). Ruffle
//! clears its stack only between frames, so what one init action leaves
//! there is taken by the package steps of the next in the same frame: a
//! class with no package leaves its `undefined`, and the count depends on
//! the other modules of the frame and their order. `docs/ARCHITECTURE.md`,
//! section 7, has the note. The counts are pinned so that a change in
//! Rascal's prologue or in Ruffle shows up here.

use std::path::{Path, PathBuf};

use jazari_as2::{Compiler, CompilerOptions};
use jazari_cli::publishing;
use jazari_preview::{LogKind, LogLine, RunInput, StepKind, run_headless_with};
use jazari_publish::{BuildMode, PublishOptions};
use jazari_xfl::Document;
use jazari_xfl::model::{Frame, Layer, Timeline};
use swf::avm1::read::Reader;
use swf::avm1::types::Action;

/// The text of Ruffle's warning as the capture reports it.
const UNDERFLOW: &str = "WARN: Avm1::pop: Stack underflow";

/// Frames each movie plays.
const FRAMES: u32 = 30;

/// The opcode of `Play`: one byte, no stack effect (the init action's clip
/// is already playing).
const PLAY: u8 = 0x06;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repository root")
}

/// Publishes the document at `tests/fixtures/<dir>/xfl` as the CLI does,
/// uncompressed so that its actions can be patched in place.
fn publish(dir: &str) -> Vec<u8> {
    let path = repo_root().join("tests/fixtures").join(dir).join("xfl");
    let (doc, _) = publishing::open(&path).expect("the fixture opens");
    let mut fonts = jazari_text::FontLibrary::embedded_only();
    let out = publishing::publish_doc(&doc, &mut fonts, BuildMode::Release, false);
    out.swf.expect("the fixture publishes")
}

/// The short name of a class (`K` for `p1.p2.K`) in lower case: what its
/// `hello()` returns.
fn hello(class: &str) -> String {
    class.rsplit('.').next().unwrap_or(class).to_lowercase()
}

/// Publishes a one-frame AS2 document whose script makes one of each of
/// `classes` (full names: `p1.p2.K` is the class `K` in `p1.p2`, `K` has no
/// package) and traces its static `hello()` ([`hello`]), with the classes
/// on its class path. The `new` pulls a class in at every depth: a bare
/// `K.hello()` alone does not (Rascal reads `K` as a variable there), and
/// Rascal rejects a qualified type annotation.
fn publish_class_users(classes: &[&str]) -> Vec<u8> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("stack-underflow")
        .join(classes.join("+"));
    let _ = std::fs::remove_dir_all(&dir);
    let mut script = String::new();
    for (i, name) in classes.iter().enumerate() {
        let file = name
            .split('.')
            .fold(dir.clone(), |d, p| d.join(p))
            .with_extension("as");
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("create folder");
        let class = format!(
            "class {name} {{\n\tstatic function hello():String {{\n\t\treturn \"{}\";\n\t}}\n}}\n",
            hello(name)
        );
        std::fs::write(&file, class).expect("write class");
        script += &format!("var unused{i} = new {name}();\ntrace({name}.hello());\n");
    }

    let mut doc = Document::default();
    doc.publish.actionscript_version = 2;
    let mut scene = Timeline::new("Scene 1");
    scene.layers.push(Layer {
        name: "actions".to_owned(),
        frames: vec![Frame {
            index: 0,
            script: Some(script),
            ..Frame::default()
        }],
        ..Layer::default()
    });
    doc.scenes.push(scene);
    let compiler = Compiler::new(CompilerOptions {
        class_paths: vec![dir],
        ..Default::default()
    });
    let fonts = jazari_text::FontLibrary::embedded_only();
    let options = PublishOptions {
        mode: BuildMode::Release,
        compress: false,
    };
    let out = jazari_publish::publish(&doc, &options, &fonts, &compiler);
    out.swf.expect("the document publishes")
}

/// What a run says: the ticks of its underflow lines, and its `trace()`
/// lines.
struct Played {
    underflow_ticks: Vec<u32>,
    traces: Vec<String>,
}

fn play(swf: &[u8]) -> Played {
    let run = run_headless_with(swf, FRAMES, &RunInput::default()).expect("plays");
    assert!(!run.halted, "the AVM halts");
    let mut underflow_ticks = Vec::new();
    let mut start = 0;
    for step in run.steps.iter().filter(|s| s.kind == StepKind::Frame) {
        let end = step.log_end.min(run.log.len());
        let lines = &run.log[start.min(end)..end];
        underflow_ticks.extend(lines.iter().filter(|l| is_underflow(l)).map(|_| step.tick));
        start = end;
    }
    let after = run.log[start.min(run.log.len())..]
        .iter()
        .filter(|l| is_underflow(l))
        .count();
    assert_eq!(after, 0, "underflow lines after the last frame");
    let traces = run
        .log
        .iter()
        .filter(|l| l.kind == LogKind::Trace)
        .map(|l| l.text.clone())
        .collect();
    Played {
        underflow_ticks,
        traces,
    }
}

fn is_underflow(line: &LogLine) -> bool {
    line.kind == LogKind::Ruffle && line.text == UNDERFLOW
}

/// The names `swf` exports, in tag order: its class modules run in this
/// order.
fn exports(swf: &[u8]) -> Vec<String> {
    let buf = swf::decompress_swf(swf).expect("the SWF reads");
    let parsed = swf::parse_swf(&buf).expect("the SWF parses");
    parsed
        .tags
        .iter()
        .filter_map(|t| match t {
            swf::Tag::ExportAssets(assets) => Some(assets),
            _ => None,
        })
        .flatten()
        .map(|a| a.name.to_str_lossy(swf::UTF_8).into_owned())
        .collect()
}

/// The lines Ruffle logs for class modules run in this order in one frame:
/// each starts with Ruffle's `undefined` on top of what the earlier ones
/// left (the stack is cleared only between frames), its package steps pop
/// one value each, and its class step is balanced.
fn predicted_lines(classes: &[&str]) -> usize {
    let (mut left, mut lines) = (0, 0);
    for class in classes {
        let steps = class.matches('.').count();
        let have = left + 1;
        lines += steps.saturating_sub(have);
        left = have.saturating_sub(steps);
    }
    lines
}

/// The offsets in `swf` (uncompressed) of the top-level `Pop` actions of
/// its one `DoInitAction`; function bodies are skipped, as the reader reads
/// them with their `DefineFunction`. Also checks that the module opens with
/// the two package steps of `jazari.as3.Runtime`, each `If` landing on its
/// step's `Pop`.
fn init_action_pops(swf: &[u8]) -> Vec<usize> {
    assert_eq!(&swf[..3], b"FWS", "an uncompressed SWF");
    let buf = swf::decompress_swf(swf).expect("the SWF reads");
    let parsed = swf::parse_swf(&buf).expect("the SWF parses");
    let actions: Vec<&[u8]> = parsed
        .tags
        .iter()
        .filter_map(|t| match t {
            swf::Tag::DoInitAction { action_data, .. } => Some(*action_data),
            _ => None,
        })
        .collect();
    assert_eq!(actions.len(), 1, "one class module");
    assert_eq!(
        exports(swf),
        ["__Packages.jazari.as3.Runtime"],
        "the runtime class"
    );
    let data = actions[0];
    // The tag bodies borrow from the decompressed buffer, which is the file
    // without its header; find the action bytes in the file itself.
    let base = swf
        .windows(data.len())
        .position(|w| w == data)
        .expect("the actions are in the file");

    let mut reader = Reader::new(data, buf.header.version());
    let mut listing: Vec<(usize, Action<'_>)> = Vec::new();
    loop {
        let at = data.len() - reader.get_ref().len();
        match reader.read_action() {
            Ok(Action::End) | Err(_) => break,
            Ok(action) => listing.push((at, action)),
        }
    }
    let pops: Vec<usize> = listing
        .iter()
        .filter(|(_, a)| matches!(a, Action::Pop))
        .map(|(at, _)| *at)
        .collect();

    // The package steps: `If` to the step's `Pop`, the first two of them.
    let ifs: Vec<(usize, i16)> = listing
        .iter()
        .filter_map(|(at, a)| match a {
            Action::If(i) => Some((*at, i.offset)),
            _ => None,
        })
        .take(2)
        .collect();
    assert_eq!(ifs.len(), 2, "two package steps");
    for (step, (at, offset)) in ifs.iter().enumerate() {
        // An `If` is 5 bytes; its offset counts from the next action.
        let target = at + 5 + usize::try_from(*offset).expect("a forward jump");
        assert_eq!(
            target,
            pops[step],
            "package step {} jumps to its Pop",
            step + 1
        );
    }
    pops.into_iter().map(|p| base + p).collect()
}

/// `swf` with the byte at `at` (a `Pop`) replaced by a `Play`.
fn without_pop(swf: &[u8], at: usize) -> Vec<u8> {
    assert_eq!(swf[at], 0x17, "a Pop");
    let mut out = swf.to_vec();
    out[at] = PLAY;
    out
}

#[test]
fn plain_as2_movies_never_underflow() {
    for dir in ["smoke", "as2"] {
        let ours = play(&publish(dir));
        assert_eq!(ours.underflow_ticks, Vec::<u32>::new(), "{dir}: ours");
        assert!(!ours.traces.is_empty(), "{dir}: ours traces");
        let flash8 = std::fs::read(
            repo_root()
                .join("tests/fixtures")
                .join(dir)
                .join("flash8.swf"),
        )
        .expect("flash8.swf");
        let theirs = play(&flash8);
        assert_eq!(theirs.underflow_ticks, Vec::<u32>::new(), "{dir}: Flash 8");
    }
}

#[test]
fn the_runtime_class_prologue_underflows_once_at_its_second_pop() {
    let swf = publish("as3/typed-stores");
    let played = play(&swf);
    assert_eq!(played.underflow_ticks, vec![1], "one line, on tick 1");
    assert!(!played.traces.is_empty(), "the fixture traces");

    let pops = init_action_pops(&swf);
    assert!(pops.len() >= 3, "two package steps and the class step");
    // The second package step's `Pop` is the one that underflows; the first
    // takes the `undefined` Ruffle pushed, so either one gone ends it.
    for (step, at) in pops.iter().take(2).enumerate() {
        let patched = play(&without_pop(&swf, *at));
        assert_eq!(
            patched.underflow_ticks,
            Vec::<u32>::new(),
            "package step {} without its Pop",
            step + 1
        );
        assert_eq!(patched.traces, played.traces, "the same traces");
    }
    // The class step's `Pop` (the last) takes `ASSetPropFlags`'s result: it
    // is balanced, and without it the line stays.
    let last = *pops.last().expect("a Pop");
    let patched = play(&without_pop(&swf, last));
    assert_eq!(
        patched.underflow_ticks,
        vec![1],
        "class step without its Pop"
    );
}

#[test]
fn a_class_module_alone_underflows_once_per_package_segment_after_the_first() {
    for (depth, class) in ["K", "p1.K", "p1.p2.K", "p1.p2.p3.K"]
        .into_iter()
        .enumerate()
    {
        let played = play(&publish_class_users(&[class]));
        assert_eq!(
            played.underflow_ticks,
            vec![1; depth.saturating_sub(1)],
            "a class in {depth} package(s)"
        );
        assert_eq!(played.traces, vec!["k".to_owned()], "depth {depth}");
    }
}

/// Ruffle clears its stack only between frames (`context.avm1.clear()` at
/// the end of a frame), so the `undefined` a class with no package leaves
/// is taken by the package steps of a later module of the same frame: the
/// count depends on the other modules and on their order (here by name, as
/// Rascal writes them), not on each module's `k` alone.
#[test]
fn class_modules_of_one_frame_share_ruffle_s_stack() {
    // The classes in the order their modules run, and the lines logged.
    let cases: [(&[&str], usize); 6] = [
        (&["A", "p1.p2.B"], 0),
        (&["p1.p2.B", "zz"], 1),
        (&["p1.p2.B", "p1.p2.C"], 2),
        (&["A", "Z", "p1.p2.p3.B"], 0),
        (&["A", "p1.p2.p3.p4.B"], 2),
        (&["p1.B", "p2.C"], 0),
    ];
    for (classes, lines) in cases {
        let swf = publish_class_users(classes);
        let modules: Vec<String> = classes.iter().map(|c| format!("__Packages.{c}")).collect();
        assert_eq!(exports(&swf), modules, "{classes:?}: the modules, in order");
        let played = play(&swf);
        assert_eq!(played.underflow_ticks, vec![1; lines], "{classes:?}");
        assert_eq!(lines, predicted_lines(classes), "{classes:?}: the model");
        let traces: Vec<String> = classes.iter().map(|c| hello(c)).collect();
        assert_eq!(played.traces, traces, "{classes:?}: the traces");
    }
}
