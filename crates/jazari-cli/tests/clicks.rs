//! Injected mouse clicks in headless and rendered runs, on an AS2 movie
//! published here: a button whose `onRelease` (set by the frame script)
//! traces and goes to frame 3 of a movie stopped on frame 1. The clicks go
//! through Ruffle's player events, so they exercise real hit testing and the
//! real `onRelease` slot.

use std::path::PathBuf;
use std::process::{Command, Output};

use jazari_preview::{Click, LogKind, RunInput, RunStep, StepKind, run_headless_with};
use jazari_publish::{BuildMode, PublishOptions, publish};
use jazari_xfl::Document;
use jazari_xfl::model::{
    Edge, Element, FillStyle, Frame, Layer, Matrix, PathCmd, Pt, Rgba, Shape, Symbol,
    SymbolInstance, SymbolKind, Timeline,
};

/// The button: a 100 px square placed with its top left corner at (50, 50).
const BUTTON_AREA: (f64, f64, f64, f64) = (50.0, 50.0, 150.0, 150.0);

const FRAME_1: &str = "stop();
hit_btn.onRelease = function () {
\ttrace(\"released on \" + _currentframe);
\tgotoAndStop(3);
};";

/// A filled square of `size` pixels with its corner at the origin.
fn square(size: f64) -> Element {
    let t = size * 20.0; // twips
    Element::Shape(Shape {
        fills: vec![FillStyle::Solid(Rgba::opaque(0, 120, 0))],
        edges: vec![Edge {
            fill0: 0,
            fill1: 1,
            stroke: 0,
            path: vec![
                PathCmd::MoveTo(Pt::new(0.0, 0.0)),
                PathCmd::LineTo(Pt::new(t, 0.0)),
                PathCmd::LineTo(Pt::new(t, t)),
                PathCmd::LineTo(Pt::new(0.0, t)),
                PathCmd::LineTo(Pt::new(0.0, 0.0)),
            ],
        }],
        ..Shape::default()
    })
}

fn keyframe(index: u32, duration: u32, elements: Vec<Element>, script: Option<&str>) -> Frame {
    Frame {
        index,
        duration,
        elements,
        script: script.map(str::to_owned),
        ..Frame::default()
    }
}

fn layer(name: &str, frames: Vec<Frame>) -> Layer {
    Layer {
        name: name.into(),
        frames,
        ..Layer::default()
    }
}

/// A 6-frame movie: frame 1 stops and wires the button, frame 3 traces.
fn button_movie() -> Vec<u8> {
    let mut scene = Timeline::new("Scene 1");
    scene.layers = vec![
        layer(
            "actions",
            vec![
                keyframe(0, 1, Vec::new(), Some(FRAME_1)),
                keyframe(1, 1, Vec::new(), None),
                keyframe(2, 4, Vec::new(), Some("trace(\"frame 3\");")),
            ],
        ),
        layer(
            "button",
            vec![keyframe(
                0,
                6,
                vec![Element::Instance(SymbolInstance {
                    library_item: "square button".into(),
                    kind: SymbolKind::Button,
                    name: Some("hit_btn".into()),
                    matrix: Matrix {
                        tx: BUTTON_AREA.0,
                        ty: BUTTON_AREA.1,
                        ..Matrix::IDENTITY
                    },
                    ..SymbolInstance::default()
                })],
                None,
            )],
        ),
    ];
    let mut doc = Document {
        width: 400.0,
        height: 300.0,
        scenes: vec![scene],
        ..Document::default()
    };
    // Up, Over, Down and Hit all show the square.
    let mut timeline = Timeline::new("square button");
    timeline.layers = vec![layer(
        "art",
        vec![keyframe(0, 4, vec![square(100.0)], None)],
    )];
    std::sync::Arc::make_mut(&mut doc.library).symbols.insert(
        "square button".into(),
        Symbol {
            name: "square button".into(),
            kind: SymbolKind::Button,
            timeline,
            ..Symbol::default()
        },
    );
    let fonts = jazari_text::FontLibrary::embedded_only();
    let as2 = jazari_as2::Compiler::new(Default::default());
    let out = publish(
        &doc,
        &PublishOptions {
            mode: BuildMode::Release,
            compress: true,
        },
        &fonts,
        &as2,
    );
    out.swf.expect("published")
}

fn traces(log: &[jazari_preview::LogLine]) -> Vec<&str> {
    log.iter()
        .filter(|l| l.kind == LogKind::Trace)
        .map(|l| l.text.as_str())
        .collect()
}

/// The root frame after each frame step, tick by tick.
fn frames_by_tick(steps: &[RunStep]) -> Vec<Option<u32>> {
    steps
        .iter()
        .filter(|s| s.kind == StepKind::Frame)
        .map(|s| s.root_frame)
        .collect()
}

fn click(frame: u32, x: f64, y: f64) -> Click {
    Click { frame, x, y }
}

#[test]
fn a_click_on_the_button_runs_on_release_and_navigates() {
    let swf = button_movie();
    let (left, top, right, bottom) = BUTTON_AREA;
    let centre = click(2, (left + right) / 2.0, (top + bottom) / 2.0);
    let out = run_headless_with(
        &swf,
        5,
        &RunInput {
            clicks: vec![centre],
        },
    )
    .expect("runs");
    assert!(!out.halted);
    assert_eq!(traces(&out.log), ["released on 1", "frame 3"]);
    // Stopped on frame 1 until the click, then on frame 3.
    assert_eq!(
        frames_by_tick(&out.steps),
        [Some(1), Some(1), Some(3), Some(3), Some(3)]
    );
    let clicked: Vec<&RunStep> = out
        .steps
        .iter()
        .filter(|s| matches!(s.kind, StepKind::Click(_)))
        .collect();
    assert_eq!(clicked.len(), 1);
    assert_eq!((clicked[0].tick, clicked[0].root_frame), (2, Some(3)));
    // The click's step owns both traces: the goto runs frame 3's script
    // right after the handler, before the next frame.
    let before = out.steps[out
        .steps
        .iter()
        .position(|s| matches!(s.kind, StepKind::Click(_)))
        .expect("click")
        - 1]
    .log_end;
    assert_eq!(traces(&out.log[before..clicked[0].log_end]).len(), 2);
}

#[test]
fn clicks_beside_the_button_or_at_its_corners_are_hit_tested() {
    let swf = button_movie();
    let (left, top, right, bottom) = BUTTON_AREA;
    let run = |c: Click| run_headless_with(&swf, 3, &RunInput { clicks: vec![c] }).expect("runs");
    // Just outside the square: nothing happens.
    for miss in [
        click(1, left - 1.0, top + 10.0),
        click(1, right + 1.0, bottom - 10.0),
        click(1, 300.0, 250.0),
    ] {
        let out = run(miss);
        assert!(traces(&out.log).is_empty(), "{miss:?}: {:?}", out.log);
        assert_eq!(frames_by_tick(&out.steps), [Some(1); 3], "{miss:?}");
    }
    // Just inside it: the release fires.
    let out = run(click(1, left + 1.0, bottom - 1.0));
    assert_eq!(traces(&out.log), ["released on 1", "frame 3"]);
    assert_eq!(frames_by_tick(&out.steps), [Some(1), Some(3), Some(3)]);
}

#[test]
fn headless_runs_with_clicks_repeat_exactly() {
    let swf = button_movie();
    let input = RunInput {
        clicks: vec![
            click(1, 10.0, 10.0),
            click(2, 100.0, 100.0),
            click(2, 100.0, 100.0),
        ],
    };
    let first = run_headless_with(&swf, 4, &input).expect("runs");
    let second = run_headless_with(&swf, 4, &input).expect("runs");
    assert_eq!(first.steps, second.steps);
    assert_eq!(first.log, second.log);
    // Two clicks right after each other are two single clicks: the second
    // one finds the button's handler again (it is still set). Its
    // `gotoAndStop(3)` targets the current frame, which runs no script.
    assert_eq!(
        traces(&first.log),
        ["released on 1", "frame 3", "released on 3"]
    );
}

#[test]
fn clicks_outside_the_run_are_errors() {
    let swf = button_movie();
    for bad in [
        click(0, 1.0, 1.0),
        click(4, 1.0, 1.0),
        click(1, f64::NAN, 1.0),
    ] {
        let input = RunInput { clicks: vec![bad] };
        assert!(run_headless_with(&swf, 3, &input).is_err(), "{bad:?}");
    }
}

// ---------------------------------------------------------------- the CLI

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("jazari-cli-clicks-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir.join(name)
}

fn cli(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_jazari-cli"))
        .args(args)
        .env("JAZARI_FORCE_CPU", "1")
        .output()
        .expect("run jazari-cli")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn render_clicks_at_stage_pixels_and_logs_root_frames() {
    let swf_path = scratch("button.swf");
    std::fs::write(&swf_path, button_movie()).expect("write SWF");
    let out_dir = scratch("render");
    // At half scale the click still names stage pixels.
    let out = cli(&[
        "render".as_ref(),
        swf_path.as_os_str(),
        out_dir.as_os_str(),
        "--frames".as_ref(),
        "4".as_ref(),
        "--scale".as_ref(),
        "0.5".as_ref(),
        "--click".as_ref(),
        "1:300,250".as_ref(),
        "--click=2:100,100".as_ref(),
        "--frames-log".as_ref(),
    ]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{}{stdout}", text(&out.stderr));
    let log: Vec<&str> = stdout
        .lines()
        .filter(|l| l.starts_with("tick ") || l.starts_with("click ") || l.starts_with("log "))
        .collect();
    assert_eq!(
        log,
        [
            "tick 1: root frame 1",
            "click after tick 1 at (300, 250): root frame 1 -> 1",
            "tick 2: root frame 1",
            "click after tick 2 at (100, 100): root frame 1 -> 3",
            "log Trace: released on 1",
            "log Trace: frame 3",
            "tick 3: root frame 3",
            "tick 4: root frame 3",
        ],
        "{stdout}"
    );
    assert!(out_dir.join("button-f004.png").is_file());

    // Without --frames-log: the clicks, then the whole log.
    let out = cli(&[
        "render".as_ref(),
        swf_path.as_os_str(),
        out_dir.as_os_str(),
        "--frames".as_ref(),
        "3".as_ref(),
        "--click".as_ref(),
        "2:100,100".as_ref(),
    ]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{}{stdout}", text(&out.stderr));
    assert!(!stdout.contains("tick 1:"), "{stdout}");
    let click_line = stdout
        .find("click after tick 2 at (100, 100): root frame 1 -> 3")
        .expect(&stdout);
    let trace_line = stdout.find("log Trace: released on 1").expect(&stdout);
    assert!(click_line < trace_line, "{stdout}");
}

#[test]
fn render_refuses_bad_clicks() {
    let swf_path = scratch("button-bad.swf");
    std::fs::write(&swf_path, button_movie()).expect("write SWF");
    let out_dir = scratch("render-bad");
    for (args, message) in [
        (
            ["--frames", "2", "--click", "3:1,1"],
            "after the last frame rendered (2)",
        ),
        (["--frames", "2", "--click", "0:1,1"], "numbered from 1"),
        (
            ["--frames", "2", "--click", "1:1"],
            "expected <frame>:<x>,<y>",
        ),
    ] {
        let mut all: Vec<&std::ffi::OsStr> =
            vec!["render".as_ref(), swf_path.as_os_str(), out_dir.as_os_str()];
        all.extend(args.iter().map(std::ffi::OsStr::new));
        let out = cli(&all);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(
            text(&out.stderr).contains(message),
            "{args:?}: {}",
            text(&out.stderr)
        );
    }
}
