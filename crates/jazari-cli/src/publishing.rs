//! Opening and publishing documents the way the app does: system fonts plus
//! the document's `fonts/` folder, and the document folder plus its
//! `PackagePaths` as AS2 class path.
//!
//! An ActionScript 3 document (`ActionScriptVersion` 3 or later) is lowered
//! to ActionScript 2 by `jazari-as3` before it is published, with the
//! runtime class `jazari.as3.Runtime` as a virtual class of the compiler
//! (`docs/research/as3-to-as2.md`, section 3.4). Any other document is
//! published as it is, with an `as3-idiom` note for each ActionScript 3
//! idiom its frame scripts use (they compile as AS2 and do nothing).

use std::path::Path;

use jazari_as2::LineIndex;
use jazari_as3::Lowered;
use jazari_publish::{
    BuildMode, Diagnostic, Origin, PublishOptions, PublishOutput, Severity, publish,
};
use jazari_text::FontLibrary;
use jazari_xfl::model::{LayerKind, Timeline};
use jazari_xfl::{Document, ImportReport};

use crate::error::{CliError, Result};

/// Opens a document (XFL folder, `.xfl` stub or CS5+ `.fla`).
pub fn open(path: &Path) -> Result<(Document, ImportReport)> {
    jazari_xfl::open(path).map_err(|source| CliError::Open {
        path: path.to_path_buf(),
        source,
    })
}

/// The font library for a document: the installed fonts, the embedded
/// fallbacks and the document's own `fonts/` folder. Scanning the system
/// fonts takes a fraction of a second, so share one library per process
/// and add each document's fonts to it.
pub fn system_fonts() -> FontLibrary {
    FontLibrary::new()
}

/// An AS2 compiler for `doc`: class paths are the document folder and its
/// `PackagePaths`; `#include` is relative to the document folder.
pub fn compiler_for(doc: &Document) -> jazari_as2::Compiler {
    jazari_as2::Compiler::new(compiler_options(doc))
}

/// The options of [`compiler_for`].
pub fn compiler_options(doc: &Document) -> jazari_as2::CompilerOptions {
    let base = doc.source.base_dir.clone();
    jazari_as2::CompilerOptions {
        class_paths: std::iter::once(base.clone())
            .chain(doc.publish.package_paths.iter().map(|p| base.join(p)))
            .collect(),
        include_base: Some(base),
        ..Default::default()
    }
}

/// Publishes `doc` with `fonts` (to which the document's `fonts/` folder
/// is added) and a fresh compiler. An ActionScript 3 document is lowered
/// to ActionScript 2 first; see [`publish_with_lowering`].
pub fn publish_doc(
    doc: &Document,
    fonts: &mut FontLibrary,
    mode: BuildMode,
    compress: bool,
) -> PublishOutput {
    publish_with_lowering(doc, fonts, mode, compress).0
}

/// The ActionScript 2 lowering of an ActionScript 3 document
/// (`ActionScriptVersion` 3 or later); `None` for any other document.
pub fn lower(doc: &Document) -> Option<Lowered> {
    (doc.publish.actionscript_version >= 3).then(|| jazari_as3::lower_document(doc))
}

/// Publishes `doc` as [`publish_doc`] does and also returns the lowering of
/// an ActionScript 3 document.
///
/// An ActionScript 3 document is lowered, and the lowered copy is published
/// with the runtime class added to the compiler. A script that could not be
/// translated is left out of the SWF and the publish continues. The
/// diagnostics are the translation's (its summary first), then a warning
/// for each class file the runtime class shadows, then the publisher's,
/// with compile errors on generated text remapped to `as3-internal` errors
/// at the AS3 line. Any other document is published as it is, followed by
/// the `as3-idiom` notes of its frame scripts.
pub fn publish_with_lowering(
    doc: &Document,
    fonts: &mut FontLibrary,
    mode: BuildMode,
    compress: bool,
) -> (PublishOutput, Option<Lowered>) {
    fonts.add_document_fonts(&doc.source.base_dir);
    let opts = PublishOptions { mode, compress };
    let Some(lowered) = lower(doc) else {
        let mut out = publish(doc, &opts, fonts, &compiler_for(doc));
        out.diagnostics.extend(as3_idiom_notes(doc));
        return (out, None);
    };
    let mut options = compiler_options(doc);
    let shadowed = jazari_as3::add_runtime(&mut options);
    let out = publish(
        &lowered.doc,
        &opts,
        fonts,
        &jazari_as2::Compiler::new(options),
    );
    let remapped = lowered.remap(out.diagnostics);
    let mut diagnostics = lowered.diagnostics.clone();
    // The summary counts the scripts the compiler rejected too.
    if let Some(summary) = diagnostics.first_mut() {
        *summary = lowered.summary_after_publish(&remapped);
    }
    diagnostics.extend(shadowed);
    diagnostics.extend(remapped);
    (PublishOutput { diagnostics, ..out }, Some(lowered))
}

/// The `as3-idiom` notes of an ActionScript 2 document: one info for each
/// ActionScript 3 idiom in a frame script (`addEventListener` with a
/// `MouseEvent` constant, `MovieClip(this.root)`, `navigateToURL`), which
/// compiles as AS2 and does nothing. Scripts on guide and folder layers are
/// not published and are skipped. Empty for an ActionScript 3 document.
pub fn as3_idiom_notes(doc: &Document) -> Vec<Diagnostic> {
    if doc.publish.actionscript_version >= 3 {
        return Vec::new();
    }
    let mut notes = Vec::new();
    let mut timeline = |name: &str, tl: &Timeline| {
        for layer in &tl.layers {
            if matches!(layer.kind, LayerKind::Guide | LayerKind::Folder) {
                continue;
            }
            for frame in &layer.frames {
                let Some(script) = &frame.script else {
                    continue;
                };
                let origin = Origin {
                    timeline: Some(name.to_owned()),
                    layer: Some(layer.name.clone()),
                    frame: Some(frame.index),
                    ..Origin::default()
                };
                let index = LineIndex::new(script);
                notes.extend(
                    jazari_as3::lint::as3_idioms(script)
                        .iter()
                        .map(|d| d.to_diagnostic(&index, &origin)),
                );
            }
        }
    };
    for ((name, _), scene) in doc.scene_table().iter().zip(&doc.scenes) {
        timeline(name, scene);
    }
    for symbol in doc.library.symbols.values() {
        timeline(&symbol.name, &symbol.timeline);
    }
    notes
}

/// Counts of diagnostics by severity: (errors, warnings, infos).
pub fn severity_counts(diagnostics: &[Diagnostic]) -> (usize, usize, usize) {
    diagnostics
        .iter()
        .fold((0, 0, 0), |(e, w, i), d| match d.severity {
            Severity::Error => (e + 1, w, i),
            Severity::Warning => (e, w + 1, i),
            Severity::Info => (e, w, i + 1),
        })
}
