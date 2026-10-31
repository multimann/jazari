//! Motion guides under `gotoAndStop`, the call the stage view makes through
//! its `jz_goto` callback: a guided tween is baked into one PlaceObject2
//! move per frame, so a goto forwards or backwards must show the same
//! in-between poses as playing to that frame, orient to path included.
//!
//! Uses the Flash 8 `guides` fixture (straight, polyline, curved and closed
//! guides, ease, orient to path, a guide that changes mid-tween) without
//! its scripts and its nested clip (whose own timeline does not follow root
//! gotos). Layers are emptied rather than removed, because guided layers
//! name their guide by layer index. Frames are rendered on the software
//! adapter and compared pixel for pixel: gotos written as frame scripts in
//! the release build, and the stage build moved by `jz_goto` through every
//! frame in mixed order.

use std::path::{Path, PathBuf};

use jazari_cli::commands::software_renderer;
use jazari_cli::imagediff;
use jazari_cli::publishing;
use jazari_preview::PreviewPlayer;
use jazari_publish::BuildMode;
use jazari_xfl::Document;
use jazari_xfl::model::Frame;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/guides")
        .join("xfl")
}

/// The fixture without scripts and without the nested clip's layer.
fn base() -> Document {
    let (mut doc, _) = publishing::open(&fixture()).expect("open the fixture");
    let scene = doc.scenes.first_mut().expect("a scene");
    let mut emptied = 0;
    for layer in &mut scene.layers {
        if layer.name == "actions" || layer.name == "nested" {
            for f in &mut layer.frames {
                f.script = None;
                f.elements.clear();
            }
            emptied += 1;
        }
    }
    assert_eq!(emptied, 2, "the fixture's actions and nested layers");
    let guided = (0..scene.layers.len())
        .filter(|&i| scene.guide_of(i).is_some())
        .count();
    assert!(guided >= 15, "{guided} guided layers");
    doc
}

/// `doc` whose (emptied) actions layer runs `script` at 0-based `frame`.
fn with_script(mut doc: Document, frame: u32, script: &str) -> Document {
    let scene = &mut doc.scenes[0];
    let layer = scene
        .layers
        .iter_mut()
        .find(|l| l.name == "actions")
        .expect("the actions layer");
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
    layer.frames = frames;
    doc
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
/// its `jz_goto` hook in any order, must show every frame as playing the
/// release build to it.
#[test]
fn the_stage_build_shows_every_guided_pose_whatever_the_goto_order() {
    let renderer = software_renderer().expect("a software renderer");
    let doc = base();
    let count = doc.scenes[0].frame_count();
    assert_eq!(count, 41, "the fixture's frame count");
    let all: Vec<u32> = (1..=count).collect();
    let played = renderer
        .render(&publish_as(&doc, BuildMode::Release), &all, 1.0)
        .expect("render")
        .images;
    let (moved, _) = imagediff::compare(&played[10], &played[11], 0);
    assert!(moved.differing > 0, "frames 11 and 12 should differ");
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
    // Backwards from the end, forwards by threes, then jumps across the
    // guide that changes at frame 21 (0-based 20).
    let order = all
        .iter()
        .rev()
        .chain(all.iter().step_by(3))
        .chain(&[30, 12, 21, 20, 22, 2, 40, 9, 33]);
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
fn gotos_show_the_same_guided_poses_as_playing() {
    let renderer = software_renderer().expect("a software renderer");
    let plain = publish_as(&base(), BuildMode::Release);
    let targets = [8u32, 17, 29];
    let played = renderer
        .render(&plain, &targets, 1.0)
        .expect("render")
        .images;
    let cases = [
        // Forward from frame 1 into the middle of the tweens.
        (with_script(base(), 0, "gotoAndStop(17);"), 1, 1usize),
        // Backward from a later frame.
        (with_script(base(), 35, "gotoAndStop(8);"), 36, 0),
        // Backward across the guide's change, into the second tween.
        (with_script(base(), 39, "gotoAndStop(29);"), 40, 2),
    ];
    for (doc, frame, expected) in cases {
        let swf = publish_as(&doc, BuildMode::Release);
        let shown = renderer.render(&swf, &[frame], 1.0).expect("render").images;
        let (diff, _) = imagediff::compare(&shown[0], &played[expected], 0);
        assert_eq!(
            diff.differing, 0,
            "frame {frame} after the goto differs from playing to frame {}",
            targets[expected]
        );
    }
}
