//! The XFL writer: documents made with the editor's builders are saved as a
//! `.fla` archive and as an XFL folder, and read back equal and without
//! warnings; what the writer cannot save yet is refused by name.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use jazari_xfl::model::{
    ContainerKind, Document, DrawStyle, Element, FillStyle, Frame, Gradient, Layer, Matrix, Pt,
    Rect, Rgba, Symbol, SymbolInstance, line_shape, oval_shape, polyline_shape, rect_shape,
};
use jazari_xfl::{CREATOR_PREFIX, WriteError, check_writable, open, write_fla, write_folder};

/// A fresh, empty scratch folder for one test.
fn scratch(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("jazari-xfl-writer")
        .join(test);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("scratch folder");
    dir
}

fn style(stroke: Option<Rgba>, weight: f64, fill: Option<Rgba>) -> DrawStyle {
    DrawStyle {
        stroke,
        weight,
        fill,
    }
}

/// A document with everything the writer saves: the four builders, a
/// hidden locked layer, a two-frame keyframe after a blank one, a half
/// transparent fill, a moved shape and non-default publish settings.
fn sample() -> Document {
    let mut doc = Document::blank();
    doc.frame_rate = 30.0;
    doc.publish.compress = false;
    doc.publish.jpeg_quality = 65;
    let red = Rgba::opaque(255, 0, 0);
    let blue = Rgba::opaque(0, 0, 255);
    let rect = rect_shape(
        Rect::new(40.0, 40.0, 240.0, 160.0),
        &style(Some(blue), 4.0, Some(red)),
    )
    .unwrap();
    let oval = oval_shape(
        Rect::new(300.0, 60.0, 440.0, 150.0),
        &style(None, 1.0, Some(Rgba::opaque(0, 170, 0))),
    )
    .unwrap();
    let line = line_shape(
        Pt::new(40.0, 300.0),
        Pt::new(500.0, 330.0),
        &style(Some(Rgba::BLACK), 2.5, None),
    )
    .unwrap();
    let pencil = polyline_shape(
        &[
            Pt::new(60.0, 200.0),
            Pt::new(90.0, 240.0),
            Pt::new(130.0, 215.0),
            Pt::new(170.0, 260.0),
        ],
        &style(Some(Rgba::opaque(10, 20, 30)), 0.5, None),
    )
    .unwrap();
    let mut moved = rect_shape(
        Rect::new(0.0, 0.0, 30.0, 30.0),
        &style(None, 1.0, Some(Rgba::new(0, 0, 255, 128))),
    )
    .unwrap();
    moved.matrix = Matrix::translate(12.35, -7.5);

    let scene = &mut doc.scenes[0];
    scene.layers[0].frames[0].elements = vec![
        Element::Shape(rect),
        Element::Shape(oval),
        Element::Shape(line),
        Element::Shape(pencil),
    ];
    scene.layers.push(Layer {
        name: "hidden <&> \"layer\"".to_owned(),
        visible: false,
        locked: true,
        outline: true,
        color: Rgba::opaque(0xFF, 0x4F, 0x4F),
        frames: vec![
            Frame::default(),
            Frame {
                index: 1,
                duration: 2,
                ..Frame::default()
            },
            Frame {
                index: 3,
                duration: 2,
                elements: vec![Element::Shape(moved)],
                ..Frame::default()
            },
        ],
        ..Layer::default()
    });
    doc
}

/// Reads `path` back, checks it had no warnings and equals `doc` apart from
/// where it came from, and returns what was read.
fn assert_reads_back(path: &Path, doc: &Document, container: ContainerKind) -> Document {
    let (mut back, report) = open(path).expect("the saved document opens");
    assert!(report.is_empty(), "warnings: {:#?}", report.warnings);
    assert_eq!(back.source.container, container);
    let creator = back.source.creator.clone().expect("a creator");
    assert!(creator.starts_with(CREATOR_PREFIX), "{creator}");
    back.source = doc.source.clone();
    assert_eq!(&back, doc);
    back
}

#[test]
fn a_fla_reads_back_equal_and_without_warnings() {
    let doc = sample();
    check_writable(&doc).expect("writable");
    let path = scratch("fla").join("drawing.fla");
    write_fla(&doc, &path).expect("saved");
    assert!(!path.with_extension("fla.tmp").exists());
    assert_reads_back(&path, &doc, ContainerKind::Zip);

    // Saving again replaces the file.
    let mut changed = doc.clone();
    changed.frame_rate = 8.0;
    write_fla(&changed, &path).expect("saved again");
    assert_reads_back(&path, &changed, ContainerKind::Zip);
}

#[test]
fn a_blank_document_reads_back_equal() {
    let doc = Document::blank();
    let dir = scratch("blank");
    write_fla(&doc, &dir.join("blank.fla")).expect("saved");
    assert_reads_back(&dir.join("blank.fla"), &doc, ContainerKind::Zip);
    let stub = write_folder(&doc, &dir.join("folder")).expect("saved");
    assert_reads_back(&stub, &doc, ContainerKind::Folder);
}

#[test]
fn the_mimetype_comes_first_and_stored() {
    let path = scratch("mimetype").join("m.fla");
    write_fla(&sample(), &path).expect("saved");
    let mut archive = zip::ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
    assert_eq!(archive.len(), 3);
    let mut first = archive.by_index(0).unwrap();
    assert_eq!(first.name().unwrap(), "mimetype");
    assert_eq!(first.compression(), zip::CompressionMethod::Stored);
    let mut text = String::new();
    first.read_to_string(&mut text).unwrap();
    assert_eq!(text, "application/vnd.adobe.xfl");
    drop(first);
    for name in ["DOMDocument.xml", "PublishSettings.xml"] {
        let entry = archive.by_name(name).unwrap();
        assert_eq!(
            entry.compression(),
            zip::CompressionMethod::Deflated,
            "{name}"
        );
    }
}

#[test]
fn a_folder_reads_back_equal_through_its_stub_and_itself() {
    let doc = sample();
    let dir = scratch("folder").join("My Drawing");
    let stub = write_folder(&doc, &dir).expect("saved");
    assert_eq!(stub, dir.join("My Drawing.xfl"));
    assert_eq!(fs::read(&stub).unwrap(), b"PROXY-CS5");
    assert!(dir.join("DOMDocument.xml").is_file());
    assert!(dir.join("PublishSettings.xml").is_file());
    assert_reads_back(&stub, &doc, ContainerKind::Folder);
    assert_reads_back(&dir, &doc, ContainerKind::Folder);

    // A folder holding another document's library is refused.
    fs::create_dir_all(dir.join("LIBRARY")).unwrap();
    assert!(matches!(
        write_folder(&doc, &dir),
        Err(WriteError::Unsupported(_))
    ));
}

#[test]
fn the_document_xml_spells_what_flash_reads() {
    let dir = scratch("spelling").join("doc");
    write_folder(&sample(), &dir).expect("saved");
    let xml = fs::read_to_string(dir.join("DOMDocument.xml")).unwrap();
    for expected in [
        r#"xmlns="http://ns.adobe.com/xfl/2008/""#,
        r#"frameRate="30""#,
        r##"backgroundColor="#FFFFFF""##,
        r#"xflVersion="2.0""#,
        r#"current="true" isSelected="true""#,
        r#"visible="false" locked="true" outline="true""#,
        r#"<DOMFrame index="3" duration="2" keyMode="9728">"#,
        r#"<DOMShape isDrawingObject="true">"#,
        r#"<Matrix tx="12.35" ty="-7.5"/>"#,
        r##"<SolidColor color="#0000FF" alpha="0.5019607843137255"/>"##,
        r#"<SolidStroke weight="4" scaleMode="normal">"#,
        r#"<Edge fillStyle1="1" strokeStyle="1" edges="!800 800|4800 800|4800 3200|800 3200|800 800"/>"#,
        "name=\"hidden &lt;&amp;&gt; &quot;layer&quot;\"",
    ] {
        assert!(xml.contains(expected), "missing {expected} in\n{xml}");
    }
    assert!(!xml.contains("cubics") && !xml.contains("fillStyle0"));
    let settings = fs::read_to_string(dir.join("PublishSettings.xml")).unwrap();
    for expected in [
        r#"<flash_profile version="1.0" name="Default" current="true">"#,
        "<flash>1</flash>",
        "<Version>8</Version>",
        "<ActionScriptVersion>2</ActionScriptVersion>",
        "<CompressMovie>0</CompressMovie>",
        "<Quality>65</Quality>",
    ] {
        assert!(
            settings.contains(expected),
            "missing {expected} in\n{settings}"
        );
    }
}

/// The refusal for `doc`, which must name `what`.
fn assert_refused(doc: &Document, what: &str) {
    let dir = scratch("refused");
    let err = check_writable(doc).expect_err("refused");
    let WriteError::Unsupported(message) = &err else {
        panic!("{err:?}");
    };
    assert!(message.contains(what), "{message}");
    // Neither writer leaves anything behind.
    let path = dir.join("refused.fla");
    assert!(write_fla(doc, &path).is_err());
    assert!(!path.exists());
    assert!(write_folder(doc, &dir.join("folder")).is_err());
    assert!(!dir.join("folder").exists());
}

#[test]
fn what_cannot_be_saved_yet_is_refused_by_name() {
    let mut with_symbol = sample();
    std::sync::Arc::make_mut(&mut with_symbol.library)
        .symbols
        .insert(
            "button".to_owned(),
            Symbol {
                name: "button".to_owned(),
                ..Symbol::default()
            },
        );
    assert_refused(&with_symbol, "\"button\"");

    let mut with_instance = sample();
    with_instance.scenes[0].layers[0].frames[0]
        .elements
        .push(Element::Instance(SymbolInstance::default()));
    assert_refused(&with_instance, "symbol instances");
    assert_refused(&with_instance, "element 5");

    let mut with_script = sample();
    with_script.scenes[0].layers[1].frames[2].script = Some("stop();".to_owned());
    assert_refused(&with_script, "frame 4: frame scripts");

    let mut with_gradient = sample();
    let Element::Shape(shape) = &mut with_gradient.scenes[0].layers[0].frames[0].elements[0] else {
        unreachable!()
    };
    shape.fills[0] = FillStyle::Linear(Gradient::default());
    assert_refused(&with_gradient, "gradient");

    let mut as3 = sample();
    as3.publish.actionscript_version = 3;
    assert_refused(&as3, "ActionScript 3");

    // Flash's layers have no holes: a keyframe after empty frames, or a
    // layer starting after frame 1, is refused.
    let mut with_gap = sample();
    with_gap.scenes[0].layers[1].frames.remove(1);
    assert_refused(&with_gap, "frame 4: frames 2 to 3 hold no keyframe");
    let mut late = sample();
    late.scenes[0].layers[0].frames[0].index = 2;
    assert_refused(&late, "frames 1 to 2 hold no keyframe");
}

#[test]
fn a_folder_holding_another_document_is_never_overwritten() {
    // A Flash document without library items: no LIBRARY folder.
    let base = scratch("foreign");
    let dir = base.join("lesson");
    fs::create_dir_all(&dir).unwrap();
    let flash = r#"<DOMDocument xmlns="http://ns.adobe.com/xfl/2008/" creatorInfo="Adobe Flash Professional CS5" xflVersion="2.0"><timelines/></DOMDocument>"#;
    fs::write(dir.join("DOMDocument.xml"), flash).unwrap();
    fs::write(dir.join("lesson.xfl"), "PROXY-CS5").unwrap();
    let err = write_folder(&sample(), &dir).expect_err("refused");
    assert!(err.to_string().contains("another document"), "{err}");
    assert_eq!(
        fs::read_to_string(dir.join("DOMDocument.xml")).unwrap(),
        flash
    );
    assert!(!dir.join("PublishSettings.xml").exists());
    // So is a DOMDocument.xml that is not XML at all.
    fs::write(dir.join("DOMDocument.xml"), b"PK").unwrap();
    assert!(write_folder(&sample(), &dir).is_err());

    // A folder Al-Jazari saved is saved again in place, and a copy of it
    // under another name keeps its stub.
    let ours = base.join("drawing");
    let stub = write_folder(&sample(), &ours).expect("saved");
    let copy = base.join("drawing - Copy");
    fs::create_dir_all(&copy).unwrap();
    for name in ["DOMDocument.xml", "PublishSettings.xml", "drawing.xfl"] {
        fs::copy(ours.join(name), copy.join(name)).unwrap();
    }
    assert_eq!(write_folder(&sample(), &ours).expect("again"), stub);
    let copied = write_folder(&Document::blank(), &copy).expect("in place");
    assert_eq!(copied, copy.join("drawing.xfl"));
    assert!(!copy.join("drawing - Copy.xfl").exists(), "one stub");
    assert_reads_back(&copied, &Document::blank(), ContainerKind::Folder);
}

#[test]
fn shapes_without_edges_are_skipped() {
    let mut doc = Document::blank();
    doc.scenes[0].layers[0].frames[0]
        .elements
        .push(Element::Shape(Default::default()));
    let path = scratch("empty-shape").join("e.fla");
    write_fla(&doc, &path).expect("saved");
    let (back, report) = open(&path).unwrap();
    assert!(report.is_empty());
    assert!(back.scenes[0].layers[0].frames[0].elements.is_empty());
}
