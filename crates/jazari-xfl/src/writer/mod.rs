//! Saving documents as XFL: a CS5 `.fla` archive or an XFL folder.
//!
//! The writer covers what the editor makes so far: scenes of normal layers
//! whose keyframes hold shapes with solid fills and solid strokes, plus the
//! Flash publish settings of an ActionScript 2 document.
//! [`check_writable`] refuses anything else, naming the first thing that
//! cannot be saved, so nothing is ever dropped silently. A document the
//! writer saves reads back equal (apart from [`crate::model::SourceInfo`])
//! and without warnings.
//!
//! Files are written as Flash CS5 spells them (`xflVersion="2.0"`), with
//! `creatorInfo` set to [`CREATOR_PREFIX`] and the version, which is how a
//! later save recognises a file Al-Jazari wrote.

mod dom;
mod edges;

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::model::{Document, Element, FillStyle, LayerKind, Shape, Tween};

/// The start of `DOMDocument@creatorInfo` in files Al-Jazari writes
/// (followed by a space and the version).
pub const CREATOR_PREFIX: &str = "Al-Jazari";

/// The `mimetype` entry of a CS5+ `.fla` archive.
const MIMETYPE: &[u8] = b"application/vnd.adobe.xfl";

/// The text of an XFL folder's `.xfl` stub file.
const XFL_STUB: &[u8] = b"PROXY-CS5";

/// Why a document could not be saved.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum WriteError {
    /// The document holds something the writer cannot save yet; the
    /// message names the first such thing and where it is.
    #[error("{0}")]
    Unsupported(String),

    /// A file or folder could not be written.
    #[error("cannot write {}: {source}", .path.display())]
    Io {
        /// The file or folder being saved.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: io::Error,
    },

    /// The `.fla` archive could not be written.
    #[error("cannot write the archive {}: {source}", .path.display())]
    Zip {
        /// The archive being saved.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: zip::result::ZipError,
    },
}

/// Checks that [`write_fla`] and [`write_folder`] can save `doc` without
/// losing anything. The error names the first thing that cannot be saved
/// yet: library items; elements other than shapes; guide, mask, folder or
/// parented layers; frame labels, scripts and tweens; fills other than
/// solid colours; strokes that are not solid or are hairlines; and
/// ActionScript settings other than plain ActionScript 2 (an AS3 version, a
/// document class, class paths or library paths).
pub fn check_writable(doc: &Document) -> Result<(), WriteError> {
    check_document(doc).map_err(WriteError::Unsupported)
}

fn check_document(doc: &Document) -> Result<(), String> {
    let positive = |v: f64| v.is_finite() && v > 0.0;
    if !positive(doc.width) || !positive(doc.height) {
        return Err("the stage size is not a positive number".to_owned());
    }
    if !positive(doc.frame_rate) {
        return Err("the frame rate is not a positive number".to_owned());
    }
    if doc.scenes.is_empty() {
        return Err("the document has no scene".to_owned());
    }
    let library = &doc.library;
    let item = [
        ("symbol", library.symbols.keys().next()),
        ("bitmap", library.bitmaps.keys().next()),
        ("font", library.fonts.keys().next()),
        ("folder", library.folders.first()),
    ]
    .into_iter()
    .find_map(|(kind, name)| name.map(|n| (kind, n)));
    if let Some((kind, name)) = item {
        return Err(format!(
            "the library {kind} \"{name}\" cannot be saved yet (library items are not saved yet)"
        ));
    }
    let publish = &doc.publish;
    if publish.actionscript_version != 2 {
        return Err(format!(
            "ActionScript {} documents cannot be saved yet",
            publish.actionscript_version
        ));
    }
    if let Some(class) = &publish.document_class {
        return Err(format!(
            "the document class \"{class}\" cannot be saved yet"
        ));
    }
    if !publish.package_paths.is_empty() {
        return Err("class paths cannot be saved yet".to_owned());
    }
    if !publish.library_path.is_empty() {
        return Err("ActionScript library paths cannot be saved yet".to_owned());
    }

    for scene in &doc.scenes {
        for layer in &scene.layers {
            let at = format!("scene \"{}\", layer \"{}\"", scene.name, layer.name);
            if layer.kind != LayerKind::Normal {
                return Err(format!(
                    "{at}: guide, mask, folder and other special layers cannot be saved yet"
                ));
            }
            if layer.parent.is_some() {
                return Err(format!(
                    "{at}: layers inside a folder, mask or guide cannot be saved yet"
                ));
            }
            let mut previous_end = 0;
            for frame in &layer.frames {
                let at = format!("{at}, frame {}", u64::from(frame.index) + 1);
                if frame.duration == 0 || frame.index < previous_end {
                    return Err(format!("{at}: the keyframes overlap or are out of order"));
                }
                // Flash's layers run from frame 1 without holes (an empty
                // stretch is a blank keyframe); how it would read a hole is
                // unknown, so none is written.
                if frame.index > previous_end {
                    return Err(format!(
                        "{at}: frames {} to {} hold no keyframe; empty frames before a keyframe cannot be saved yet",
                        u64::from(previous_end) + 1,
                        frame.index
                    ));
                }
                previous_end = frame.end();
                if frame.label.is_some() {
                    return Err(format!("{at}: frame labels cannot be saved yet"));
                }
                if frame.script.is_some() {
                    return Err(format!("{at}: frame scripts cannot be saved yet"));
                }
                if frame.tween != Tween::None {
                    return Err(format!("{at}: tweens cannot be saved yet"));
                }
                for (i, element) in frame.elements.iter().enumerate() {
                    let what = match element {
                        Element::Shape(shape) => {
                            check_shape(shape)
                                .map_err(|m| format!("{at}, element {}: {m}", i + 1))?;
                            continue;
                        }
                        Element::Group(_) => "groups",
                        Element::Instance(_) => "symbol instances",
                        Element::Bitmap(_) => "bitmaps",
                        Element::Text(_) => "text fields",
                        Element::Unsupported { .. } => "unsupported elements",
                    };
                    return Err(format!(
                        "{at}, element {}: {what} cannot be saved yet",
                        i + 1
                    ));
                }
            }
        }
    }
    Ok(())
}

fn check_shape(shape: &Shape) -> Result<(), String> {
    if !shape.matrix.is_finite() {
        return Err("the shape's matrix is not a number".to_owned());
    }
    if shape
        .fills
        .iter()
        .any(|f| !matches!(f, FillStyle::Solid(_)))
    {
        return Err("gradient and bitmap fills cannot be saved yet".to_owned());
    }
    for stroke in &shape.strokes {
        if stroke.kind != "SolidStroke" {
            return Err(format!("{} lines cannot be saved yet", stroke.kind));
        }
        if stroke.hairline {
            return Err("hairline strokes cannot be saved yet".to_owned());
        }
        if !matches!(stroke.fill, FillStyle::Solid(_)) {
            return Err("strokes with gradient or bitmap fills cannot be saved yet".to_owned());
        }
        if !(stroke.weight.is_finite() && stroke.miter_limit.is_finite()) {
            return Err("a stroke weight is not a number".to_owned());
        }
    }
    let fills = shape.fills.len();
    let strokes = shape.strokes.len();
    for edge in &shape.edges {
        let in_range = |selector: u32, count: usize| selector as usize <= count;
        if !in_range(edge.fill0, fills) || !in_range(edge.fill1, fills) {
            return Err("an edge names a fill the shape does not have".to_owned());
        }
        if !in_range(edge.stroke, strokes) {
            return Err("an edge names a stroke the shape does not have".to_owned());
        }
        edges::edge_string(&edge.path)?;
    }
    Ok(())
}

/// The two XML files of a document.
fn xml_files(doc: &Document) -> Result<[(&'static str, Vec<u8>); 2], WriteError> {
    check_writable(doc)?;
    Ok([
        ("DOMDocument.xml", dom::document_xml(doc)?),
        ("PublishSettings.xml", dom::publish_settings_xml(doc)?),
    ])
}

/// `path` with `.tmp` appended to its file name.
fn temporary(path: &Path) -> PathBuf {
    let mut name = OsString::from(path.as_os_str());
    name.push(".tmp");
    PathBuf::from(name)
}

/// Runs `write` on `<path>.tmp`, then renames that file over `path`, so a
/// failed save never leaves a half-written file in place of a good one.
fn replace_file(
    path: &Path,
    write: impl FnOnce(&Path) -> Result<(), WriteError>,
) -> Result<(), WriteError> {
    let tmp = temporary(path);
    let result = write(&tmp).and_then(|()| {
        fs::rename(&tmp, path).map_err(|source| WriteError::Io {
            path: path.to_owned(),
            source,
        })
    });
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Saves `doc` as a CS5 `.fla` archive at `path` (replacing any file
/// there): `mimetype` first and stored, then `DOMDocument.xml` and
/// `PublishSettings.xml`, deflated. The archive is written next to `path`
/// first and renamed into place.
pub fn write_fla(doc: &Document, path: &Path) -> Result<(), WriteError> {
    let files = xml_files(doc)?;
    let io_error = |source: io::Error| WriteError::Io {
        path: path.to_owned(),
        source,
    };
    let zip_error = |source: zip::result::ZipError| WriteError::Zip {
        path: path.to_owned(),
        source,
    };
    replace_file(path, |tmp| {
        let file = File::create(tmp).map_err(io_error)?;
        let mut zip = ZipWriter::new(BufWriter::new(file));
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file("mimetype", stored).map_err(zip_error)?;
        zip.write_all(MIMETYPE).map_err(io_error)?;
        for (name, bytes) in &files {
            zip.start_file(*name, deflated).map_err(zip_error)?;
            zip.write_all(bytes).map_err(io_error)?;
        }
        let buffered = zip.finish().map_err(zip_error)?;
        let file = buffered
            .into_inner()
            .map_err(|e| io_error(e.into_error()))?;
        file.sync_all().map_err(io_error)
    })
}

/// Saves `doc` as an uncompressed XFL folder `dir` (created when missing):
/// `DOMDocument.xml`, `PublishSettings.xml` and a `.xfl` stub
/// (`PROXY-CS5`), whose path is returned; open that stub or the folder. A
/// stub already in the folder is kept (a copied folder keeps its old stub
/// name); otherwise the stub is `<dir name>.xfl`.
///
/// Refused, so that another document is never overwritten: a folder that
/// already holds a `LIBRARY` folder (its symbol files would be read back as
/// part of the saved document), and a folder whose `DOMDocument.xml` was
/// not written by Al-Jazari (a Flash document without library items has no
/// `LIBRARY` folder).
pub fn write_folder(doc: &Document, dir: &Path) -> Result<PathBuf, WriteError> {
    let files = xml_files(doc)?;
    if dir.join("LIBRARY").exists() {
        return Err(WriteError::Unsupported(format!(
            "{} already holds another document's library; choose an empty folder",
            dir.display()
        )));
    }
    let existing = dir.join("DOMDocument.xml");
    if existing.exists() && !written_by_us(&existing) {
        return Err(WriteError::Unsupported(format!(
            "{} already holds another document, which saving would replace; choose an empty folder",
            dir.display()
        )));
    }
    let io_error = |path: &Path, source: io::Error| WriteError::Io {
        path: path.to_owned(),
        source,
    };
    fs::create_dir_all(dir).map_err(|e| io_error(dir, e))?;
    for (name, bytes) in &files {
        let path = dir.join(name);
        replace_file(&path, |tmp| {
            fs::write(tmp, bytes).map_err(|e| io_error(&path, e))
        })?;
    }
    if let Some(stub) = existing_stub(dir) {
        return Ok(stub);
    }
    let absolute = std::path::absolute(dir).unwrap_or_else(|_| dir.to_owned());
    let mut stub_name = absolute
        .file_name()
        .map_or_else(|| OsString::from("document"), ToOwned::to_owned);
    stub_name.push(".xfl");
    let stub = dir.join(stub_name);
    replace_file(&stub, |tmp| {
        fs::write(tmp, XFL_STUB).map_err(|e| io_error(&stub, e))
    })?;
    Ok(stub)
}

/// Whether the `DOMDocument.xml` at `path` says Al-Jazari wrote it: its
/// root element's `creatorInfo` starts with [`CREATOR_PREFIX`]. A file that
/// cannot be read or parsed is not ours.
fn written_by_us(path: &Path) -> bool {
    use quick_xml::events::Event;
    let Ok(file) = File::open(path) else {
        return false;
    };
    let mut reader = quick_xml::Reader::from_reader(io::BufReader::new(file));
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e) | Event::Empty(e)) => {
                return e.local_name().as_ref() == b"DOMDocument"
                    && e.attributes().flatten().any(|a| {
                        a.key.local_name().as_ref() == b"creatorInfo"
                            && a.value.starts_with(CREATOR_PREFIX.as_bytes())
                    });
            }
            Ok(Event::Eof) | Err(_) => return false,
            Ok(_) => buf.clear(),
        }
    }
}

/// The `.xfl` stub file already in `dir`, if any (the first by name).
fn existing_stub(dir: &Path) -> Option<PathBuf> {
    let mut stubs: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension().is_some_and(|e| e.eq_ignore_ascii_case("xfl"))
                && fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() <= 64)
                && fs::read(p).is_ok_and(|b| b.trim_ascii() == XFL_STUB)
        })
        .collect();
    stubs.sort();
    stubs.into_iter().next()
}
