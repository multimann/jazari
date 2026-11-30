//! `DOMDocument.xml` and `PublishSettings.xml`, spelled the way the reader
//! (and Flash CS5) reads them.
//!
//! Only what [`super::check_writable`] accepts is written: scenes of normal
//! layers whose keyframes hold shapes with solid fills and solid strokes.

use std::io;

use quick_xml::Writer;
use quick_xml::events::BytesText;

use crate::model::{
    Caps, Document, Edge, FillStyle, Frame, Joints, Layer, Matrix, Rgba, ScaleMode, Shape,
    StrokeStyle, Timeline,
};

use super::edges::edge_string;
use super::{CREATOR_PREFIX, WriteError};

/// `xflVersion` of the files written: the CS5 format.
const XFL_VERSION: &str = "2.0";

/// `keyMode` of a plain keyframe (`KEY_MODE_NORMAL`).
const KEY_MODE_NORMAL: &str = "9728";

type XmlWriter = Writer<Vec<u8>>;

/// A number as XFL writes it: whole values as integers, others in Rust's
/// shortest round-trip form.
pub(crate) fn num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        // Whole and well inside the i64 range, so the cast is exact.
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

/// An opaque `#RRGGBB` colour.
fn hex(c: Rgba) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b)
}

/// Converts an edge-number problem found while writing into an error.
fn unsupported(message: String) -> io::Error {
    io::Error::other(message)
}

/// The bytes of `DOMDocument.xml`.
pub(crate) fn document_xml(doc: &Document) -> Result<Vec<u8>, WriteError> {
    let mut w = Writer::new_with_indent(Vec::new(), b' ', 2);
    let width = num(doc.width);
    let height = num(doc.height);
    let frame_rate = num(doc.frame_rate);
    let background = hex(doc.background);
    let creator = format!("{CREATOR_PREFIX} {}", env!("CARGO_PKG_VERSION"));
    w.create_element("DOMDocument")
        .with_attributes([
            ("xmlns", "http://ns.adobe.com/xfl/2008/"),
            ("width", width.as_str()),
            ("height", height.as_str()),
            ("frameRate", frame_rate.as_str()),
            ("backgroundColor", background.as_str()),
            ("currentTimeline", "1"),
            ("xflVersion", XFL_VERSION),
            ("creatorInfo", creator.as_str()),
        ])
        .write_inner_content(|w| {
            w.create_element("timelines").write_inner_content(|w| {
                for scene in &doc.scenes {
                    timeline(w, scene)?;
                }
                Ok(())
            })?;
            Ok(())
        })
        // Writing to memory fails only on what `unsupported` reports.
        .map_err(|e| WriteError::Unsupported(e.to_string()))?;
    Ok(w.into_inner())
}

fn timeline(w: &mut XmlWriter, scene: &Timeline) -> io::Result<()> {
    w.create_element("DOMTimeline")
        .with_attribute(("name", scene.name.as_str()))
        .write_inner_content(|w| {
            w.create_element("layers").write_inner_content(|w| {
                for (i, layer) in scene.layers.iter().enumerate() {
                    write_layer(w, layer, i == 0)?;
                }
                Ok(())
            })?;
            Ok(())
        })?;
    Ok(())
}

fn write_layer(w: &mut XmlWriter, layer: &Layer, first: bool) -> io::Result<()> {
    let color = hex(layer.color);
    let mut element = w
        .create_element("DOMLayer")
        .with_attribute(("name", layer.name.as_str()))
        .with_attribute(("color", color.as_str()));
    if !layer.visible {
        element = element.with_attribute(("visible", "false"));
    }
    if layer.locked {
        element = element.with_attribute(("locked", "true"));
    }
    if layer.outline {
        element = element.with_attribute(("outline", "true"));
    }
    if first {
        element = element
            .with_attribute(("current", "true"))
            .with_attribute(("isSelected", "true"));
    }
    element.write_inner_content(|w| {
        w.create_element("frames").write_inner_content(|w| {
            for frame in &layer.frames {
                write_frame(w, frame)?;
            }
            Ok(())
        })?;
        Ok(())
    })?;
    Ok(())
}

fn write_frame(w: &mut XmlWriter, frame: &Frame) -> io::Result<()> {
    let index = frame.index.to_string();
    let duration = frame.duration.to_string();
    let mut element = w
        .create_element("DOMFrame")
        .with_attribute(("index", index.as_str()));
    if frame.duration != 1 {
        element = element.with_attribute(("duration", duration.as_str()));
    }
    element
        .with_attribute(("keyMode", KEY_MODE_NORMAL))
        .write_inner_content(|w| {
            w.create_element("elements").write_inner_content(|w| {
                for element in &frame.elements {
                    // check_writable lets only shapes through.
                    if let crate::model::Element::Shape(shape) = element
                        && !shape.edges.is_empty()
                    {
                        write_shape(w, shape)?;
                    }
                }
                Ok(())
            })?;
            Ok(())
        })?;
    Ok(())
}

fn write_shape(w: &mut XmlWriter, shape: &Shape) -> io::Result<()> {
    let mut element = w.create_element("DOMShape");
    if shape.is_drawing_object {
        element = element.with_attribute(("isDrawingObject", "true"));
    }
    element.write_inner_content(|w| {
        if shape.matrix != Matrix::IDENTITY {
            write_matrix(w, &shape.matrix)?;
        }
        if !shape.fills.is_empty() {
            w.create_element("fills").write_inner_content(|w| {
                for (i, fill) in shape.fills.iter().enumerate() {
                    let index = (i + 1).to_string();
                    w.create_element("FillStyle")
                        .with_attribute(("index", index.as_str()))
                        .write_inner_content(|w| solid_color(w, fill))?;
                }
                Ok(())
            })?;
        }
        if !shape.strokes.is_empty() {
            w.create_element("strokes").write_inner_content(|w| {
                for (i, stroke) in shape.strokes.iter().enumerate() {
                    let index = (i + 1).to_string();
                    w.create_element("StrokeStyle")
                        .with_attribute(("index", index.as_str()))
                        .write_inner_content(|w| solid_stroke(w, stroke))?;
                }
                Ok(())
            })?;
        }
        w.create_element("edges").write_inner_content(|w| {
            for edge in &shape.edges {
                write_edge(w, edge)?;
            }
            Ok(())
        })?;
        Ok(())
    })?;
    Ok(())
}

/// `<matrix><Matrix …/></matrix>`, without the identity's values.
fn write_matrix(w: &mut XmlWriter, m: &Matrix) -> io::Result<()> {
    let values = [
        ("a", m.a, 1.0),
        ("b", m.b, 0.0),
        ("c", m.c, 0.0),
        ("d", m.d, 1.0),
        ("tx", m.tx, 0.0),
        ("ty", m.ty, 0.0),
    ];
    let attrs: Vec<(&str, String)> = values
        .iter()
        .filter(|(_, v, default)| v != default)
        .map(|&(name, v, _)| (name, num(v)))
        .collect();
    w.create_element("matrix").write_inner_content(|w| {
        w.create_element("Matrix")
            .with_attributes(attrs.iter().map(|(k, v)| (*k, v.as_str())))
            .write_empty()?;
        Ok(())
    })?;
    Ok(())
}

/// `<SolidColor color [alpha]/>` for a solid fill (check_writable refuses
/// the others).
fn solid_color(w: &mut XmlWriter, fill: &FillStyle) -> io::Result<()> {
    let FillStyle::Solid(c) = fill else {
        return Err(unsupported("only solid fills can be saved".to_owned()));
    };
    let color = hex(*c);
    let alpha = num(f64::from(c.a) / 255.0);
    let mut element = w
        .create_element("SolidColor")
        .with_attribute(("color", color.as_str()));
    if c.a != 255 {
        element = element.with_attribute(("alpha", alpha.as_str()));
    }
    element.write_empty()?;
    Ok(())
}

/// `<SolidStroke …><fill><SolidColor/></fill></SolidStroke>`.
fn solid_stroke(w: &mut XmlWriter, stroke: &StrokeStyle) -> io::Result<()> {
    let weight = num(stroke.weight);
    let miter = num(stroke.miter_limit);
    let mut element = w
        .create_element("SolidStroke")
        .with_attribute(("weight", weight.as_str()));
    match stroke.caps {
        Caps::Round => {}
        Caps::None => element = element.with_attribute(("caps", "none")),
        Caps::Square => element = element.with_attribute(("caps", "square")),
    }
    match stroke.joints {
        Joints::Round => {}
        Joints::Miter => element = element.with_attribute(("joints", "miter")),
        Joints::Bevel => element = element.with_attribute(("joints", "bevel")),
    }
    if stroke.miter_limit != 3.0 {
        element = element.with_attribute(("miterLimit", miter.as_str()));
    }
    let scale_mode = match stroke.scale_mode {
        ScaleMode::Normal => "normal",
        ScaleMode::Horizontal => "horizontal",
        ScaleMode::Vertical => "vertical",
        ScaleMode::None => "none",
    };
    element = element.with_attribute(("scaleMode", scale_mode));
    if stroke.pixel_hinting {
        element = element.with_attribute(("pixelHinting", "true"));
    }
    element.write_inner_content(|w| {
        w.create_element("fill")
            .write_inner_content(|w| solid_color(w, &stroke.fill))?;
        Ok(())
    })?;
    Ok(())
}

/// `<Edge fillStyle0 fillStyle1 strokeStyle edges/>`, without zero styles.
fn write_edge(w: &mut XmlWriter, edge: &Edge) -> io::Result<()> {
    let path = edge_string(&edge.path).map_err(unsupported)?;
    let styles = [
        ("fillStyle0", edge.fill0),
        ("fillStyle1", edge.fill1),
        ("strokeStyle", edge.stroke),
    ];
    let styles: Vec<(&str, String)> = styles
        .iter()
        .filter(|(_, v)| *v != 0)
        .map(|&(k, v)| (k, v.to_string()))
        .collect();
    w.create_element("Edge")
        .with_attributes(styles.iter().map(|(k, v)| (*k, v.as_str())))
        .with_attribute(("edges", path.as_str()))
        .write_empty()?;
    Ok(())
}

/// The bytes of `PublishSettings.xml`: one current "Default" profile that
/// publishes a SWF with the document's Flash settings.
pub(crate) fn publish_settings_xml(doc: &Document) -> Result<Vec<u8>, WriteError> {
    let p = &doc.publish;
    let flag = |b: bool| if b { "1" } else { "0" }.to_owned();
    let mut props: Vec<(&str, String)> = vec![
        ("Version", p.flash_version.to_string()),
        ("ActionScriptVersion", p.actionscript_version.to_string()),
        ("CompressMovie", flag(p.compress)),
        ("Quality", p.jpeg_quality.to_string()),
        ("InvisibleLayer", flag(p.publish_hidden_layers)),
        ("OmitTraceActions", flag(p.omit_trace)),
        ("Protect", flag(p.protect)),
        ("DebuggingPermitted", flag(p.debugging_permitted)),
        ("UseNetwork", flag(p.use_network)),
    ];
    if !p.as3_package_paths.is_empty() {
        props.push(("AS3PackagePaths", p.as3_package_paths.join(";")));
    }
    if let Some(v) = p.as3_auto_declare {
        props.push(("AS3AutoDeclare", v.to_string()));
    }
    if let Some(v) = p.as3_strict {
        props.push(("AS3Strict", v.to_string()));
    }
    if !p.as3_config_const.is_empty() {
        let constants: String = p
            .as3_config_const
            .iter()
            .map(|(name, value)| format!("{name}={value};"))
            .collect();
        props.push(("AS3ConfigConst", constants));
    }

    let mut w = Writer::new_with_indent(Vec::new(), b' ', 2);
    let text = |w: &mut XmlWriter, name: &str, value: &str| -> io::Result<()> {
        w.create_element(name)
            .write_text_content(BytesText::new(value))?;
        Ok(())
    };
    w.create_element("flash_profiles")
        .write_inner_content(|w| {
            w.create_element("flash_profile")
                .with_attributes([("version", "1.0"), ("name", "Default"), ("current", "true")])
                .write_inner_content(|w| {
                    w.create_element("PublishFormatProperties")
                        .with_attribute(("enabled", "true"))
                        .write_inner_content(|w| {
                            text(w, "defaultNames", "1")?;
                            text(w, "flash", "1")?;
                            text(w, "flashDefaultName", "1")?;
                            Ok(())
                        })?;
                    w.create_element("PublishFlashProperties")
                        .with_attribute(("enabled", "true"))
                        .write_inner_content(|w| {
                            for (name, value) in &props {
                                text(w, name, value)?;
                            }
                            Ok(())
                        })?;
                    Ok(())
                })?;
            Ok(())
        })
        .map_err(|e| WriteError::Unsupported(format!("cannot build PublishSettings.xml: {e}")))?;
    Ok(w.into_inner())
}
