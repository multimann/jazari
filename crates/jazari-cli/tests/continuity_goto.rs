//! Instance continuity under `gotoAndStop`, the call the stage view makes
//! through its `jz_goto` callback. Continued instances are moved, new ones
//! placed with their frame as `ratio`, shapes swapped with *Replace*, and a
//! new instance may take over the depth of an old one; a goto forwards or
//! backwards across such keyframes must show what playing to the frame
//! shows.
//!
//! Uses the Flash 8 `continuity` fixture (every case of instance identity,
//! tweens toward other symbols, looping graphics) and `tween-probes/swap`
//! without their scripts, with a `stop()` at the first frame of every movie
//! clip as the stage build has, so that both builds show the same thing.
//! Frames are rendered on the software adapter and compared pixel for
//! pixel: the release build played straight, and the stage build moved by
//! `jz_goto` through every frame in mixed order.

use std::path::{Path, PathBuf};

use jazari_cli::commands::software_renderer;
use jazari_cli::imagediff;
use jazari_cli::publishing;
use jazari_preview::PreviewPlayer;
use jazari_publish::BuildMode;
use jazari_xfl::Document;
use jazari_xfl::model::{Frame, Layer, SymbolKind};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
        .join("xfl")
}

/// The fixture without any script, every movie clip stopped on its first
/// frame (by a layer added at the bottom, so that layer indices stay).
fn base(name: &str) -> Document {
    let (mut doc, _) = publishing::open(&fixture(name)).expect("open the fixture");
    let strip = |layers: &mut Vec<Layer>| {
        for layer in layers.iter_mut() {
            for f in &mut layer.frames {
                f.script = None;
                for el in &mut f.elements {
                    if let jazari_xfl::model::Element::Instance(i) = el {
                        i.script = None;
                    }
                }
            }
        }
    };
    for scene in &mut doc.scenes {
        strip(&mut scene.layers);
    }
    for sym in std::sync::Arc::make_mut(&mut doc.library)
        .symbols
        .values_mut()
    {
        strip(&mut sym.timeline.layers);
        if sym.kind == SymbolKind::MovieClip {
            sym.timeline.layers.push(Layer {
                name: "stop".into(),
                frames: vec![Frame {
                    index: 0,
                    duration: 1,
                    script: Some("stop();".into()),
                    ..Frame::default()
                }],
                ..Layer::default()
            });
        }
    }
    doc
}

fn publish_as(doc: &Document, mode: BuildMode) -> Vec<u8> {
    let mut fonts = publishing::system_fonts();
    let out = publishing::publish_doc(doc, &mut fonts, mode, true);
    let errors: Vec<_> = out
        .diagnostics
        .iter()
        .filter(|d| d.severity == jazari_publish::Severity::Error)
        .collect();
    assert!(errors.is_empty(), "unexpected errors: {errors:?}");
    out.swf.expect("a SWF")
}

fn check(name: &str, jumps: &[u32]) {
    let renderer = software_renderer().expect("a software renderer");
    let doc = base(name);
    let count = doc.scenes[0].frame_count();
    let all: Vec<u32> = (1..=count).collect();
    let played = renderer
        .render(&publish_as(&doc, BuildMode::Release), &all, 1.0)
        .expect("render")
        .images;
    let changes = played
        .windows(2)
        .filter(|w| imagediff::compare(&w[0], &w[1], 0).0.differing > 0)
        .count();
    assert!(changes >= 2, "{name}: only {changes} frames change");
    let (tx, _log) = std::sync::mpsc::channel();
    let size = (played[0].width(), played[0].height());
    let mut player = PreviewPlayer::new(
        renderer.descriptors(),
        publish_as(&doc, BuildMode::Stage),
        size,
        1.0,
        tx,
    )
    .expect("a preview player");
    let order = all
        .iter()
        .rev()
        .chain(all.iter().step_by(2))
        .chain(jumps.iter().filter(|&&f| f <= count));
    for &frame in order {
        player.goto_and_stop(frame);
        player.render();
        let shown = player.capture_image().expect("a capture");
        let (diff, _) = imagediff::compare(&shown, &played[frame as usize - 1], 0);
        assert_eq!(
            (diff.size_mismatch, diff.differing),
            (false, 0),
            "{name}: stage frame {frame} differs from playing to it"
        );
    }
}

#[test]
fn the_stage_build_shows_continued_instances_whatever_the_goto_order() {
    // Across the keyframes at 6 and 11 both ways, and from the end to the
    // first frames.
    check("continuity", &[7, 5, 6, 12, 10, 11, 2, 15, 1, 8, 6]);
}

#[test]
fn the_stage_build_shows_swapped_tweens_whatever_the_goto_order() {
    check("tween-probes/swap", &[6, 2, 11, 5, 12, 1, 9, 3]);
}
