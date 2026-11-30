//! Drawings made with the editor's shape builders publish without
//! diagnostics, render where they were drawn on the software renderer, and
//! publish to the same bytes after a round trip through the `.fla` writer.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use jazari_preview::OffscreenRenderer;
use jazari_publish::{BuildMode, PublishOptions, PublishOutput, publish};
use jazari_xfl::Document;
use jazari_xfl::model::{
    DrawStyle, Element, Pt, Rect, Rgba, line_shape, oval_shape, polyline_shape, rect_shape,
    simplify,
};

/// One software device for every test in this file.
fn renderer() -> &'static OffscreenRenderer {
    static RENDERER: OnceLock<OffscreenRenderer> = OnceLock::new();
    RENDERER
        .get_or_init(|| OffscreenRenderer::new().expect("a software adapter (WARP) is required"))
}

fn publish_doc(doc: &Document, mode: BuildMode) -> PublishOutput {
    let fonts = jazari_text::FontLibrary::embedded_only();
    let as2 = jazari_as2::Compiler::new(Default::default());
    publish(
        doc,
        &PublishOptions {
            mode,
            compress: true,
        },
        &fonts,
        &as2,
    )
}

/// Publishes a release build, insisting on no diagnostics.
fn swf(doc: &Document) -> Vec<u8> {
    let out = publish_doc(doc, BuildMode::Release);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    out.swf.expect("published")
}

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("jazari-cli-drawing");
    std::fs::create_dir_all(&dir).expect("scratch folder");
    dir.join(name)
}

/// Asserts that a pixel is within `tolerance` of `rgb` on every channel.
fn assert_pixel(image: &image::RgbaImage, x: u32, y: u32, rgb: [u8; 3], tolerance: u8) {
    let p = image.get_pixel(x, y).0;
    let close = (0..3).all(|i| p[i].abs_diff(rgb[i]) <= tolerance);
    assert!(close, "pixel ({x}, {y}) is {p:?}, expected about {rgb:?}");
}

fn draw(doc: &mut Document, shape: Option<jazari_xfl::model::Shape>) {
    let shape = shape.expect("something visible");
    doc.scenes[0].layers[0].frames[0]
        .elements
        .push(Element::Shape(shape));
}

/// A red rectangle stroked in blue, a green oval, a black line and a pencil
/// stroke, as the manual check draws them.
fn drawing() -> Document {
    let mut doc = Document::blank();
    let red_blue = DrawStyle {
        stroke: Some(Rgba::opaque(0, 0, 255)),
        weight: 4.0,
        fill: Some(Rgba::opaque(255, 0, 0)),
    };
    let green = DrawStyle {
        stroke: None,
        weight: 1.0,
        fill: Some(Rgba::opaque(0, 170, 0)),
    };
    let black = DrawStyle {
        stroke: Some(Rgba::BLACK),
        weight: 2.0,
        fill: None,
    };
    draw(
        &mut doc,
        rect_shape(Rect::new(40.0, 40.0, 240.0, 160.0), &red_blue),
    );
    draw(
        &mut doc,
        oval_shape(Rect::new(300.0, 60.0, 440.0, 150.0), &green),
    );
    draw(
        &mut doc,
        line_shape(Pt::new(40.0, 300.0), Pt::new(500.0, 330.0), &black),
    );
    let pencil = [
        Pt::new(60.0, 200.0),
        Pt::new(75.0, 220.2),
        Pt::new(90.0, 240.0),
        Pt::new(130.0, 215.0),
        Pt::new(170.0, 260.0),
    ];
    draw(&mut doc, polyline_shape(&simplify(&pencil, 1.0), &black));
    doc
}

#[test]
fn a_drawing_renders_where_it_was_drawn() {
    let doc = drawing();
    let out = renderer().render(&swf(&doc), &[1], 1.0).expect("render");
    let image = &out.images[0];
    assert_eq!(image.dimensions(), (550, 400));
    assert_pixel(image, 540, 390, [255, 255, 255], 0); // the stage
    assert_pixel(image, 140, 100, [255, 0, 0], 2); // inside the rectangle
    assert_pixel(image, 40, 100, [0, 0, 255], 2); // on its stroke
    assert_pixel(image, 370, 105, [0, 170, 0], 2); // the oval's centre
    assert_pixel(image, 302, 62, [255, 255, 255], 0); // its box's corner
    // The line passes (270, 315); 2 px wide, it covers that pixel.
    let p = image.get_pixel(270, 315).0;
    assert!(p[..3].iter().all(|&c| c < 100), "the line is {p:?}");
    // The pencil stroke passes (90, 240).
    let p = image.get_pixel(90, 240).0;
    assert!(
        p[..3].iter().all(|&c| c < 160),
        "the pencil stroke is {p:?}"
    );
}

#[test]
fn overlapping_drawing_objects_of_one_colour_stay_filled() {
    let mut doc = Document::blank();
    let red = DrawStyle {
        stroke: None,
        weight: 1.0,
        fill: Some(Rgba::opaque(255, 0, 0)),
    };
    draw(
        &mut doc,
        rect_shape(Rect::new(50.0, 50.0, 150.0, 150.0), &red),
    );
    draw(
        &mut doc,
        rect_shape(Rect::new(100.0, 100.0, 200.0, 200.0), &red),
    );
    let out = renderer().render(&swf(&doc), &[1], 1.0).expect("render");
    let image = &out.images[0];
    assert_pixel(image, 75, 75, [255, 0, 0], 2);
    assert_pixel(image, 125, 125, [255, 0, 0], 2); // the overlap
    assert_pixel(image, 175, 175, [255, 0, 0], 2);
    assert_pixel(image, 175, 75, [255, 255, 255], 0);
}

#[test]
fn a_saved_drawing_publishes_to_the_same_bytes() {
    let mut doc = drawing();
    // Something moved, on a second keyframe of a second layer.
    let mut moved = doc.clone();
    moved.scenes[0].layers[0].frames[0].elements[1].translate(12.5, -3.25);
    doc.scenes[0].layers.push(jazari_xfl::model::Layer {
        name: "Layer 2".to_owned(),
        frames: moved.scenes[0].layers[0].frames.clone(),
        ..Default::default()
    });
    let path = scratch("round-trip.fla");
    jazari_xfl::write_fla(&doc, &path).expect("saved");
    let (back, report) = jazari_xfl::open(&path).expect("opened");
    assert!(report.is_empty(), "{:#?}", report.warnings);
    for mode in [BuildMode::Release, BuildMode::Stage] {
        let before = publish_doc(&doc, mode);
        let after = publish_doc(&back, mode);
        assert!(
            before.diagnostics.is_empty(),
            "{mode:?}: {:#?}",
            before.diagnostics
        );
        assert!(before.swf.is_some(), "{mode:?}");
        assert_eq!(before, after, "{mode:?}");
    }
}

#[test]
fn a_blank_document_publishes_a_white_stage() {
    let doc = Document::blank();
    for mode in [BuildMode::Release, BuildMode::Stage] {
        let out = publish_doc(&doc, mode);
        assert!(
            out.diagnostics.is_empty(),
            "{mode:?}: {:#?}",
            out.diagnostics
        );
        assert_eq!(out.frame_map, [(0, 0)], "{mode:?}");
        let swf = out.swf.expect("published");
        let image = &renderer().render(&swf, &[1], 1.0).expect("render").images[0];
        assert_eq!(image.dimensions(), (550, 400));
        assert_pixel(image, 275, 200, [255, 255, 255], 0);
    }
}
