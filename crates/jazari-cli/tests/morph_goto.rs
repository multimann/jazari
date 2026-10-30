//! Shape tweens under `gotoAndStop`, the call the stage view makes through
//! its `jz_goto` callback: Ruffle merges the morph's placements up to the
//! target frame, forwards and backwards, and must show the same in-between
//! poses as playing to that frame.
//!
//! Uses the Flash 8 `shapetweens` fixture without its movie clip (whose own
//! timeline does not follow root gotos) and without its scripts, renders
//! it on the software adapter, and compares frames pixel for pixel: gotos
//! written as frame scripts in the release build, and the stage build in a
//! preview player moved by `jz_goto` through every frame in mixed order.

use std::path::{Path, PathBuf};

use jazari_cli::commands::software_renderer;
use jazari_cli::imagediff;
use jazari_cli::publishing;
use jazari_preview::PreviewPlayer;
use jazari_publish::BuildMode;
use jazari_xfl::Document;
use jazari_xfl::model::{Frame, Layer};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/shapetweens")
        .join("xfl")
}

/// The fixture without its actions and movie clip layers.
fn base() -> Document {
    let (mut doc, _) = publishing::open(&fixture()).expect("open the fixture");
    let scene = doc.scenes.first_mut().expect("a scene");
    scene
        .layers
        .retain(|l| l.name != "actions" && l.name != "in_clip");
    doc
}

/// `doc` with a top layer whose keyframe at 0-based `frame` runs `script`.
fn with_script(mut doc: Document, frame: u32, script: &str) -> Document {
    let mut frames = Vec::new();
    if frame > 0 {
        frames.push(Frame {
            index: 0,
            duration: frame,
            ..Frame::default()
        });
    }
    frames.push(Frame {
        index: frame,
        duration: 1,
        script: Some(script.to_owned()),
        ..Frame::default()
    });
    let layer = Layer {
        name: "goto".into(),
        frames,
        ..Layer::default()
    };
    doc.scenes[0].layers.insert(0, layer);
    doc
}

fn publish(doc: &Document) -> Vec<u8> {
    publish_as(doc, BuildMode::Release)
}

fn publish_as(doc: &Document, mode: BuildMode) -> Vec<u8> {
    let mut fonts = publishing::system_fonts();
    let out = publishing::publish_doc(doc, &mut fonts, mode, true);
    assert!(
        out.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        out.diagnostics
    );
    out.swf.expect("a SWF")
}

/// The editor's stage view: the stage build in a preview player, moved by
/// its `jz_goto` hook in any order (backwards gotos rewind the root
/// timeline), must show every frame as playing the release build to it.
#[test]
fn the_stage_build_shows_every_frame_whatever_the_goto_order() {
    let renderer = software_renderer().expect("a software renderer");
    let doc = base();
    let count = doc.scenes[0].frame_count();
    assert!(count >= 20, "the fixture has {count} frames");
    let all: Vec<u32> = (1..=count).collect();
    let played = renderer
        .render(&publish(&doc), &all, 1.0)
        .expect("render")
        .images;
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
    // Backwards from the end, forwards by twos, then jumps across the
    // chained tweens.
    let order = all
        .iter()
        .rev()
        .chain(all.iter().step_by(2))
        .chain(&[13, 4, 20, 7, 1, 12, 8, 19, 2]);
    for &frame in order {
        player.goto_and_stop(frame);
        player.render();
        let shown = player.capture_image().expect("a capture");
        let (diff, _) = imagediff::compare(&shown, &played[frame as usize - 1], 0);
        assert_eq!(
            (diff.size_mismatch, diff.differing),
            (false, 0),
            "stage frame {frame} differs from playing to it"
        );
    }
}

#[test]
fn gotos_show_the_same_in_between_poses_as_playing() {
    let renderer = software_renderer().expect("a software renderer");
    let plain = publish(&base());
    let played = renderer
        .render(&plain, &[4, 7, 13], 1.0)
        .expect("render")
        .images;
    let (moved, _) = imagediff::compare(&played[0], &played[1], 0);
    assert!(moved.differing > 0, "frames 4 and 7 should differ");
    let cases = [
        // Forward from frame 1 into the middle of the tweens.
        (with_script(base(), 0, "gotoAndStop(7);"), 1, 1usize),
        // Backward from a later frame (the end keyframes are showing).
        (with_script(base(), 15, "gotoAndStop(4);"), 16, 0),
        // Backward into the middle of the chained second tween.
        (with_script(base(), 20, "gotoAndStop(13);"), 21, 2),
    ];
    for (doc, frame, expected) in cases {
        let swf = publish(&doc);
        let shown = renderer.render(&swf, &[frame], 1.0).expect("render").images;
        let (diff, _) = imagediff::compare(&shown[0], &played[expected], 0);
        assert_eq!(
            diff.differing,
            0,
            "frame {frame} after the goto differs from playing to frame {}",
            [4, 7, 13][expected]
        );
    }
}
