//! Lowering a whole document (section 3.4, item 2, and section 3.5).
//!
//! [`lower_document`] makes a copy of an ActionScript 3 document that the
//! AS2 publisher takes as it is. The copy differs only in:
//!
//! - `Frame::script`: the AS2 translation, or `None` for a script with an
//!   error (it is left out of the SWF, as a script with an AS2 compile
//!   error is; the publish continues), for a button or graphic symbol's
//!   script (they never run) and for a script on a layer that is not
//!   published;
//! - `SymbolInstance::script`: cleared with a warning (AS3 has no `on()`);
//! - `Linkage::class_name`: AS3 classes cleared with a warning;
//! - `PublishSettings::actionscript_version`: 2, so the publisher's own AS3
//!   summary never fires and this translation's summary replaces it.
//!
//! Layers and frames stay as they are, so publish origins and the frame
//! map line up with the original. [`Lowered::remap`] turns compiler errors
//! on generated text (translator bugs) into `as3-internal` errors at the
//! AS3 line.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

use jazari_as2::{CompilerOptions, Diagnostic, LineIndex, Origin, Severity};
use jazari_xfl::Document;
use jazari_xfl::model::{Element, Timeline};

use crate::Parse;
use crate::ParseCode;
use crate::diag::{As3Diagnostic, Code};
use crate::rules::{DocCx, Lowerer, Lowering, Names, ScriptCx};
use crate::timeline::{
    DeclKind, Receiver, Registration, TimelineInfo, TimelineKind, TimelineRef, symbol_parents,
    symbol_scenes,
};

/// The fully qualified name of the runtime class.
pub const RUNTIME_CLASS: &str = crate::api::RUNTIME;

/// The AS2 source of the runtime class (`runtime/Runtime.as`).
pub const RUNTIME_SOURCE: &str = include_str!("../runtime/Runtime.as");

/// Adds the runtime class to `options` as a virtual class, so translated
/// scripts compile against it and the publisher emits it when a script
/// uses it. Returns a warning for each class file on the class path that
/// the virtual class shadows (its name is reserved).
pub fn add_runtime(options: &mut CompilerOptions) -> Vec<Diagnostic> {
    options
        .virtual_classes
        .insert(RUNTIME_CLASS.to_owned(), RUNTIME_SOURCE.to_owned());
    options
        .shadowed_classes()
        .into_iter()
        .map(|(name, file)| Diagnostic {
            severity: Severity::Warning,
            message: format!(
                "the class file '{}' is not used: '{name}' is the name of Al-Jazari's \
                 ActionScript 3 runtime class",
                file.display()
            ),
            origin: Origin::default(),
            line: 0,
            column: 0,
        })
        .collect()
}

/// How one line of a translated script came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LineStatus {
    /// Copied as it was.
    Verbatim,
    /// Rewritten with the same meaning.
    Rewritten,
    /// Translated with a documented approximation (a warning).
    Approximated,
    /// Not translated (an error): the script is not published.
    Untranslated,
}

/// The translation of one frame script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translation {
    /// The timeline it is on.
    pub timeline: TimelineRef,
    /// Index of the scene (root only).
    pub scene: Option<usize>,
    /// Index of the layer in its timeline (the scene's timeline on the
    /// root).
    pub layer: usize,
    /// Index of the keyframe in the layer's frames.
    pub keyframe: usize,
    /// Where diagnostics locate it: timeline (scene or symbol), layer and
    /// 0-based frame, as the publisher does.
    pub origin: Origin,
    /// The AS3 text.
    pub as3: String,
    /// The AS2 text, line for line. Where an error left a construct as it
    /// was, the AS3 text stays.
    pub as2: String,
    /// For each AS2 line, the 1-based AS3 line it comes from (the identity
    /// in tier 1).
    pub line_map: Vec<u32>,
    /// The status of each AS3 line.
    pub lines: Vec<LineStatus>,
    /// The diagnostics, in source order, positioned in the AS3 text.
    pub diagnostics: Vec<As3Diagnostic>,
    /// Whether the AS2 goes into the lowered document (no error).
    pub published: bool,
}

/// Counts of a document's translation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Summary {
    /// Frame scripts translated (button and graphic scripts excluded).
    pub scripts: usize,
    /// Scripts without errors, whose AS2 is published.
    pub published: usize,
    /// Scripts with errors, left out of the SWF.
    pub not_published: usize,
    /// Errors over every script.
    pub errors: usize,
    /// Warnings over every script.
    pub warnings: usize,
}

/// A lowered document.
#[derive(Debug, Clone)]
pub struct Lowered {
    /// The AS2 copy of the document, ready for the publisher.
    pub doc: Document,
    /// Every frame script's translation, root first, then symbols in
    /// library order; within a timeline in layer then frame order.
    pub translations: Vec<Translation>,
    /// The document's translation diagnostics, positioned and located:
    /// the summary first, then document-level notes, then each script's.
    /// Identical warnings are grouped once with a count.
    pub diagnostics: Vec<Diagnostic>,
    /// The counts.
    pub summary: Summary,
}

impl Lowered {
    /// Maps diagnostics of a publish of [`doc`](Self::doc) back to the AS3
    /// scripts: a compile error in a translated script, or in the runtime
    /// class, is a translator bug and becomes an `as3-internal` error at
    /// the same line (lines are identical; columns inside rewritten text
    /// are approximate). Other diagnostics pass unchanged.
    pub fn remap(&self, diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
        diagnostics
            .into_iter()
            .map(|mut d| {
                let runtime_file =
                    d.origin.file.as_deref().is_some_and(|f| {
                        f.contains(RUNTIME_CLASS) || f.contains("jazari/as3/Runtime")
                    });
                if runtime_file && d.severity == Severity::Error {
                    d.message = format!(
                        "internal translation error: the ActionScript 3 runtime class does not \
                         compile: {}; please report this document",
                        d.message
                    );
                    return d;
                }
                let generated = d.line > 0
                    && d.origin.instance.is_none()
                    && d.origin.file.is_none()
                    && d.severity == Severity::Error
                    && self
                        .translations
                        .iter()
                        .any(|t| t.published && t.origin == d.origin);
                if generated {
                    d.message = format!(
                        "internal translation error: the generated AS2 (line {}) does not \
                         compile: {}; please report this script",
                        d.line, d.message
                    );
                }
                d
            })
            .collect()
    }

    /// The summary diagnostic (`as3-summary`, the first of
    /// [`diagnostics`](Self::diagnostics)) once [`doc`](Self::doc) has been
    /// published, given the publish's diagnostics after
    /// [`remap`](Self::remap): a translated script that the compiler
    /// rejected (a translator bug) is left out of the SWF like any script
    /// with an error, so it counts as not published.
    pub fn summary_after_publish(&self, remapped: &[Diagnostic]) -> Diagnostic {
        let rejected = self
            .translations
            .iter()
            .filter(|t| {
                t.published
                    && remapped.iter().any(|d| {
                        d.severity == Severity::Error
                            && d.origin == t.origin
                            && d.origin.instance.is_none()
                            && d.origin.file.is_none()
                    })
            })
            .count();
        let mut summary = self.summary;
        summary.published -= rejected;
        summary.not_published += rejected;
        summary_diagnostic(&summary)
    }

    /// The translation of the script at `timeline`, `layer` (index in the
    /// scene's or symbol's timeline) and 0-based `frame` (within the scene
    /// on the root).
    pub fn translation(
        &self,
        timeline: &TimelineRef,
        scene: Option<usize>,
        layer: usize,
        frame: u32,
    ) -> Option<&Translation> {
        self.translations.iter().find(|t| {
            &t.timeline == timeline
                && t.scene == scene
                && t.layer == layer
                && t.origin.frame == Some(frame)
        })
    }
}

/// Lowers every frame script of an ActionScript 3 document to AS2.
///
/// The unit of translation is a whole timeline: every script of a timeline
/// is parsed and its declarations collected before any is lowered. Each
/// script is parsed and translated inside `catch_unwind`: a panic becomes
/// one `as3-internal` error for that script, which is not published. A
/// panic elsewhere (the checks across scripts) leaves every frame script
/// out, with one `as3-internal` error for the document. A document whose
/// `ActionScriptVersion` is below 3 comes back unchanged, with no
/// translation.
pub fn lower_document(doc: &Document) -> Lowered {
    if doc.publish.actionscript_version < 3 {
        return Lowered {
            doc: doc.clone(),
            translations: Vec::new(),
            diagnostics: Vec::new(),
            summary: Summary::default(),
        };
    }
    crate::on_big_stack(|| {
        catch_unwind(AssertUnwindSafe(|| lower(doc))).unwrap_or_else(|_| failed_document(doc))
    })
}

/// One timeline's parsed scripts.
struct Parsed {
    info: TimelineInfo,
    /// Per script: the parse, `None` when there is no text or the parser
    /// failed.
    parses: Vec<Option<Parse>>,
    /// Per script: the parser failed (a panic) on its text.
    failed: Vec<bool>,
}

fn lower(doc: &Document) -> Lowered {
    let mut refs = vec![TimelineRef::Root];
    refs.extend(doc.library.symbols.keys().cloned().map(TimelineRef::Symbol));
    let mut parsed: Vec<Parsed> = Vec::new();
    for r in &refs {
        let Some(info) = TimelineInfo::new(doc, r) else {
            continue;
        };
        let (parses, failed) = info
            .scripts
            .iter()
            .map(
                |s| match script_text(doc, r, s.scene, s.layer, s.keyframe) {
                    Some(src) => match catch_unwind(AssertUnwindSafe(|| crate::parse_here(src))) {
                        Ok(parse) => (Some(parse), false),
                        Err(_) => (None, true),
                    },
                    None => (None, false),
                },
            )
            .unzip();
        parsed.push(Parsed {
            info,
            parses,
            failed,
        });
    }
    for p in &mut parsed {
        let trees: Vec<Option<&crate::ast::Script>> = p
            .parses
            .iter()
            .map(|x| x.as_ref().map(Parse::script))
            .collect();
        let sources: Vec<&str> = p
            .parses
            .iter()
            .map(|x| x.as_ref().map_or("", Parse::source))
            .collect();
        p.info.collect(&trees, &sources);
    }
    let cx = DocCx {
        timelines: parsed
            .iter()
            .map(|p| (p.info.timeline.clone(), p.info.clone()))
            .collect(),
        symbol_scenes: symbol_scenes(doc),
        symbol_parents: symbol_parents(doc),
        strict: doc.publish.as3_strict.is_some_and(|v| v != 0),
        names: parsed
            .iter()
            .map(|p| (p.info.timeline.clone(), Names::new(&p.info)))
            .collect(),
    };
    let mut extra = document_checks(&cx);
    let stopped = stopped_scripts(&cx, &parsed);

    let mut lowered = doc.clone();
    lowered.publish.actionscript_version = 2;
    let mut translations = Vec::new();
    let mut notes: Vec<(As3Diagnostic, Origin)> = Vec::new();
    for p in &parsed {
        let info = cx
            .timelines
            .get(&p.info.timeline)
            .expect("every parsed timeline is in the context");
        for (i, script) in info.scripts.iter().enumerate() {
            let origin = Origin {
                timeline: Some(info.display_name(script)),
                layer: Some(script.layer_name.clone()),
                frame: Some(script.local_frame),
                ..Origin::default()
            };
            let frame = frame_mut(
                &mut lowered,
                &info.timeline,
                script.scene,
                script.layer,
                script.keyframe,
            );
            match info.kind {
                TimelineKind::Button => {
                    if let Some(f) = frame {
                        f.script = None;
                    }
                    notes.push((
                        As3Diagnostic::warning(
                            Code::ButtonScriptIgnored,
                            crate::Span::default(),
                            "the frame script of this button symbol is ignored: button \
                             timelines run no scripts",
                        ),
                        origin,
                    ));
                    continue;
                }
                TimelineKind::Graphic => {
                    if let Some(f) = frame {
                        f.script = None;
                    }
                    continue;
                }
                TimelineKind::Scenes | TimelineKind::MovieClip => {}
            }
            let script_cx = ScriptCx {
                doc: &cx,
                tl: info,
                script: i,
            };
            let Some(parse) = p.parses.get(i).and_then(Option::as_ref) else {
                if let Some(f) = frame {
                    f.script = None;
                }
                if p.failed.get(i) == Some(&true) {
                    let src = script_text(
                        doc,
                        &info.timeline,
                        script.scene,
                        script.layer,
                        script.keyframe,
                    );
                    translations.push(failed(script_cx, src.unwrap_or(""), origin));
                }
                continue;
            };
            let more = extra
                .remove(&(info.timeline.clone(), i))
                .unwrap_or_default();
            let above = stopped.get(&(info.timeline.clone(), i)).map(String::as_str);
            let t = catch_unwind(AssertUnwindSafe(|| {
                translate(parse, script_cx, more, origin.clone(), above)
            }))
            .unwrap_or_else(|_| failed(script_cx, parse.source(), origin));
            if let Some(f) = frame {
                f.script = t.published.then(|| t.as2.clone());
            }
            translations.push(t);
        }
    }
    clear_unpublished_scripts(&mut lowered, &translations, &cx);
    instance_scripts(&mut lowered, &mut notes);
    linkage_classes(&mut lowered, &mut notes);

    let summary = Summary {
        scripts: translations.len(),
        published: translations.iter().filter(|t| t.published).count(),
        not_published: translations.iter().filter(|t| !t.published).count(),
        errors: translations
            .iter()
            .flat_map(|t| &t.diagnostics)
            .filter(|d| d.severity == Severity::Error)
            .count(),
        warnings: translations
            .iter()
            .flat_map(|t| &t.diagnostics)
            .filter(|d| d.severity == Severity::Warning)
            .count(),
    };
    let mut diagnostics = vec![summary_diagnostic(&summary)];
    if let Some(class) = &doc.publish.document_class {
        diagnostics.push(Diagnostic {
            severity: Severity::Error,
            message: format!(
                "the document class '{class}' is ActionScript 3 class code and is not \
                 translated; frame scripts still run, but its members do not exist"
            ),
            origin: settings_origin(),
            line: 0,
            column: 0,
        });
    }
    let mut rows: Vec<(As3Diagnostic, Diagnostic)> = Vec::new();
    for (d, origin) in &notes {
        // Notes about whole items have no position.
        let mut row = d.to_diagnostic(&LineIndex::new(""), origin);
        row.line = 0;
        row.column = 0;
        rows.push((d.clone(), row));
    }
    for t in &translations {
        let index = LineIndex::new(&t.as3);
        for d in &t.diagnostics {
            rows.push((d.clone(), d.to_diagnostic(&index, &t.origin)));
        }
    }
    diagnostics.extend(group(rows));
    Lowered {
        doc: lowered,
        translations,
        diagnostics,
        summary,
    }
}

fn settings_origin() -> Origin {
    Origin {
        file: Some("PublishSettings.xml".to_owned()),
        ..Origin::default()
    }
}

/// The document summary (`as3-summary`).
fn summary_diagnostic(s: &Summary) -> Diagnostic {
    let mut message = format!(
        "ActionScript 3: {} of {} frame script{} translated to ActionScript 2",
        s.published,
        s.scripts,
        if s.scripts == 1 { "" } else { "s" }
    );
    if s.not_published > 0 {
        message.push_str(&format!(
            "; {} {} not published (see below)",
            s.not_published,
            if s.not_published == 1 { "is" } else { "are" }
        ));
    }
    Diagnostic {
        severity: if s.not_published > 0 {
            Severity::Error
        } else {
            Severity::Info
        },
        message,
        origin: settings_origin(),
        line: 0,
        column: 0,
    }
}

/// Groups identical warnings and notes once per document, with a count;
/// errors stay one per place.
fn group(rows: Vec<(As3Diagnostic, Diagnostic)>) -> Vec<Diagnostic> {
    let mut counts: BTreeMap<(Code, String), usize> = BTreeMap::new();
    for (a, d) in &rows {
        if d.severity != Severity::Error {
            *counts.entry((a.code, d.message.clone())).or_default() += 1;
        }
    }
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (a, mut d) in rows {
        if d.severity == Severity::Error {
            out.push(d);
            continue;
        }
        let key = (a.code, d.message.clone());
        if !seen.insert(key.clone()) {
            continue;
        }
        let n = counts.get(&key).copied().unwrap_or(1);
        if n > 1 {
            d.message = format!("{} ({} times in this document)", d.message, n);
        }
        out.push(d);
    }
    out
}

/// Translates one parsed script.
fn translate(
    parse: &Parse,
    cx: ScriptCx<'_>,
    extra: Vec<As3Diagnostic>,
    origin: Origin,
    stopped_by: Option<&str>,
) -> Translation {
    let src = parse.source();
    let mut diagnostics: Vec<As3Diagnostic> = parse
        .diagnostics()
        .iter()
        .map(|d| As3Diagnostic {
            code: match d.code {
                ParseCode::Syntax => Code::Syntax,
                ParseCode::Unsupported => Code::Unsupported,
            },
            severity: Severity::Error,
            span: d.span,
            message: d.message.clone(),
            help: None,
        })
        .collect();
    let lowering = catch_unwind(AssertUnwindSafe(|| Lowerer::run(parse, cx, stopped_by)))
        .unwrap_or_else(|_| Lowering {
            text: src.to_owned(),
            diagnostics: vec![As3Diagnostic::error(
                Code::Internal,
                crate::Span::default(),
                "internal translation error: the translator failed on this script; please report \
                 it",
            )],
            changed: Vec::new(),
        });
    diagnostics.extend(lowering.diagnostics);
    diagnostics.extend(extra);
    diagnostics.sort_by_key(|d| (d.span.start, d.span.end, d.code));
    diagnostics.dedup();
    let mut text = lowering.text;
    if crate::edit::line_breaks(&text) != crate::edit::line_breaks(src) {
        diagnostics.push(As3Diagnostic::error(
            Code::Internal,
            crate::Span::default(),
            "internal translation error: the translation changed the number of lines; please \
             report this script",
        ));
        text = src.to_owned();
    }
    let published = !diagnostics.iter().any(|d| d.severity == Severity::Error);
    let index = LineIndex::new(src);
    let line_count = index.line_count();
    let mut lines = vec![LineStatus::Verbatim; line_count];
    let mut mark = |span: crate::Span, status: LineStatus| {
        let (first, _) = index.position(span.start);
        let (last, _) = index.position(span.end.max(span.start + 1) - 1);
        let last = if span.is_empty() {
            first
        } else {
            last.max(first)
        };
        for line in first..=last {
            if let Some(slot) = lines.get_mut(line as usize - 1) {
                *slot = (*slot).max(status);
            }
        }
    };
    for span in &lowering.changed {
        mark(*span, LineStatus::Rewritten);
    }
    for d in &diagnostics {
        let status = match d.severity {
            Severity::Error => LineStatus::Untranslated,
            Severity::Warning => LineStatus::Approximated,
            Severity::Info => continue,
        };
        if d.span.is_empty() && d.span.start == 0 && d.code == Code::Internal {
            continue;
        }
        mark(d.span, status);
    }
    let line_map = (1..=u32::try_from(line_count).unwrap_or(u32::MAX)).collect();
    Translation {
        timeline: cx.tl.timeline.clone(),
        scene: cx.tl.scripts[cx.script].scene,
        layer: cx.tl.scripts[cx.script].layer,
        keyframe: cx.tl.scripts[cx.script].keyframe,
        origin,
        as3: src.to_owned(),
        as2: text,
        line_map,
        lines,
        diagnostics,
        published,
    }
}

/// The translation of a script the translator failed on (a panic): one
/// `as3-internal` error, every line untranslated, not published.
fn failed(cx: ScriptCx<'_>, src: &str, origin: Origin) -> Translation {
    let script = &cx.tl.scripts[cx.script];
    let line_count = LineIndex::new(src).line_count();
    Translation {
        timeline: cx.tl.timeline.clone(),
        scene: script.scene,
        layer: script.layer,
        keyframe: script.keyframe,
        origin,
        as3: src.to_owned(),
        as2: src.to_owned(),
        line_map: (1..=u32::try_from(line_count).unwrap_or(u32::MAX)).collect(),
        lines: vec![LineStatus::Untranslated; line_count],
        diagnostics: vec![As3Diagnostic::error(
            Code::Internal,
            crate::Span::default(),
            "internal translation error: the translator failed on this script; please report it",
        )],
        published: false,
    }
}

/// The lowering of a document the translator failed on as a whole (a
/// panic outside any one script): no frame script is published, and one
/// `as3-internal` error says so.
fn failed_document(doc: &Document) -> Lowered {
    let mut lowered = doc.clone();
    lowered.publish.actionscript_version = 2;
    let mut scripts = 0;
    let timelines = lowered.scenes.iter_mut().chain(
        std::sync::Arc::make_mut(&mut lowered.library)
            .symbols
            .values_mut()
            .map(|s| &mut s.timeline),
    );
    for tl in timelines {
        for layer in &mut tl.layers {
            for kf in &mut layer.frames {
                if kf.script.take().is_some_and(|s| !s.trim().is_empty()) {
                    scripts += 1;
                }
            }
        }
    }
    let summary = Summary {
        scripts,
        published: 0,
        not_published: scripts,
        errors: 1,
        warnings: 0,
    };
    let diagnostics = vec![
        summary_diagnostic(&summary),
        Diagnostic {
            severity: Severity::Error,
            message: "internal translation error: the translator failed on this document, so no \
                      frame script is published; please report it"
                .to_owned(),
            origin: settings_origin(),
            line: 0,
            column: 0,
        },
    ];
    Lowered {
        doc: lowered,
        translations: Vec::new(),
        diagnostics,
        summary,
    }
}

/// The AS3 text of a script.
fn script_text<'d>(
    doc: &'d Document,
    timeline: &TimelineRef,
    scene: Option<usize>,
    layer: usize,
    keyframe: usize,
) -> Option<&'d str> {
    let tl: &Timeline = match timeline {
        TimelineRef::Root => doc.scenes.get(scene?)?,
        TimelineRef::Symbol(name) => &doc.library.symbols.get(name)?.timeline,
    };
    tl.layers
        .get(layer)?
        .frames
        .get(keyframe)?
        .script
        .as_deref()
}

/// The keyframe holding a script, in the lowered copy.
fn frame_mut<'d>(
    doc: &'d mut Document,
    timeline: &TimelineRef,
    scene: Option<usize>,
    layer: usize,
    keyframe: usize,
) -> Option<&'d mut jazari_xfl::model::Frame> {
    let tl: &mut Timeline = match timeline {
        TimelineRef::Root => doc.scenes.get_mut(scene?)?,
        TimelineRef::Symbol(name) => {
            &mut std::sync::Arc::make_mut(&mut doc.library)
                .symbols
                .get_mut(name)?
                .timeline
        }
    };
    tl.layers.get_mut(layer)?.frames.get_mut(keyframe)
}

/// Clears the AS3 left on layers that are not published (guide and folder
/// layers, hidden layers when hidden layers are not published): neither
/// Animate nor the publisher runs them.
fn clear_unpublished_scripts(doc: &mut Document, translations: &[Translation], cx: &DocCx) {
    let kept: BTreeSet<(TimelineRef, Option<usize>, usize, usize)> = translations
        .iter()
        .map(|t| (t.timeline.clone(), t.scene, t.layer, t.keyframe))
        .collect();
    let clear = |tref: TimelineRef, scene: Option<usize>, tl: &mut Timeline| {
        let is_button_or_graphic = matches!(
            cx.timelines.get(&tref).map(|t| t.kind),
            Some(TimelineKind::Button | TimelineKind::Graphic)
        );
        for (li, layer) in tl.layers.iter_mut().enumerate() {
            for (ki, kf) in layer.frames.iter_mut().enumerate() {
                let key = (tref.clone(), scene, li, ki);
                if kf.script.is_some() && (is_button_or_graphic || !kept.contains(&key)) {
                    kf.script = None;
                }
            }
        }
    };
    for (i, scene) in doc.scenes.iter_mut().enumerate() {
        clear(TimelineRef::Root, Some(i), scene);
    }
    for (name, sym) in std::sync::Arc::make_mut(&mut doc.library)
        .symbols
        .iter_mut()
    {
        clear(TimelineRef::Symbol(name.clone()), None, &mut sym.timeline);
    }
}

/// Clears the `on()`/`onClipEvent()` scripts of instances, with a warning
/// each: AS3 documents have none.
fn instance_scripts(doc: &mut Document, notes: &mut Vec<(As3Diagnostic, Origin)>) {
    fn walk(elements: &mut [Element], origin: &Origin, notes: &mut Vec<(As3Diagnostic, Origin)>) {
        for el in elements {
            match el {
                Element::Instance(inst) => {
                    if inst.script.take().is_some_and(|s| !s.trim().is_empty()) {
                        let mut o = origin.clone();
                        o.instance = Some(
                            inst.name
                                .clone()
                                .filter(|n| !n.is_empty())
                                .unwrap_or_else(|| format!("instance of {}", inst.library_item)),
                        );
                        notes.push((
                            As3Diagnostic::warning(
                                Code::InstanceScriptIgnored,
                                crate::Span::default(),
                                "the on()/onClipEvent() script of this instance is ignored: \
                                 ActionScript 3 documents have no instance scripts",
                            ),
                            o,
                        ));
                    }
                }
                Element::Group(g) => walk(&mut g.members, origin, notes),
                _ => {}
            }
        }
    }
    let names: Vec<String> = doc.scene_table().into_iter().map(|(n, _)| n).collect();
    for (i, scene) in doc.scenes.iter_mut().enumerate() {
        for layer in &mut scene.layers {
            for kf in &mut layer.frames {
                let origin = Origin {
                    timeline: names.get(i).cloned(),
                    layer: Some(layer.name.clone()),
                    frame: Some(kf.index),
                    ..Origin::default()
                };
                walk(&mut kf.elements, &origin, notes);
            }
        }
    }
    for (name, sym) in std::sync::Arc::make_mut(&mut doc.library)
        .symbols
        .iter_mut()
    {
        for layer in &mut sym.timeline.layers {
            for kf in &mut layer.frames {
                let origin = Origin {
                    timeline: Some(name.clone()),
                    layer: Some(layer.name.clone()),
                    frame: Some(kf.index),
                    ..Origin::default()
                };
                walk(&mut kf.elements, &origin, notes);
            }
        }
    }
}

/// Clears AS3 linkage classes, with a warning each.
fn linkage_classes(doc: &mut Document, notes: &mut Vec<(As3Diagnostic, Origin)>) {
    let mut note = |class: String, item: &str| {
        notes.push((
            As3Diagnostic::warning(
                Code::LinkageClass,
                crate::Span::default(),
                format!(
                    "the linkage class '{class}' is ActionScript 3 class code and is not \
                     translated; the symbol is published without a class"
                ),
            ),
            Origin {
                timeline: Some(item.to_owned()),
                ..Origin::default()
            },
        ));
    };
    for (name, sym) in std::sync::Arc::make_mut(&mut doc.library)
        .symbols
        .iter_mut()
    {
        if let Some(class) = sym.linkage.as_mut().and_then(|l| l.class_name.take()) {
            note(class, name);
        }
    }
    for (name, item) in std::sync::Arc::make_mut(&mut doc.library)
        .bitmaps
        .iter_mut()
    {
        if let Some(class) = item.linkage.as_mut().and_then(|l| l.class_name.take()) {
            note(class, name);
        }
    }
    for (name, item) in std::sync::Arc::make_mut(&mut doc.library).fonts.iter_mut() {
        if let Some(class) = item.linkage.as_mut().and_then(|l| l.class_name.take()) {
            note(class, name);
        }
    }
}

/// The scripts AS3 never reaches, with the layer of the script that stops
/// them: Animate compiles the scripts of one frame into one method, top
/// layer first, so a script that certainly throws #1009 at its top level
/// stops the scripts of the layers below it on that frame.
fn stopped_scripts(cx: &DocCx, parsed: &[Parsed]) -> BTreeMap<(TimelineRef, usize), String> {
    let mut out = BTreeMap::new();
    for p in parsed {
        let Some(info) = cx.timelines.get(&p.info.timeline) else {
            continue;
        };
        if !matches!(info.kind, TimelineKind::Scenes | TimelineKind::MovieClip) {
            continue;
        }
        let mut frames: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for (i, s) in info.scripts.iter().enumerate() {
            frames.entry(s.frame).or_default().push(i);
        }
        for mut list in frames.into_values() {
            list.sort_by_key(|&i| info.scripts[i].layer);
            let mut thrower: Option<&str> = None;
            for i in list {
                if let Some(layer) = thrower {
                    out.insert((info.timeline.clone(), i), layer.to_owned());
                    continue;
                }
                let Some(parse) = p.parses.get(i).and_then(Option::as_ref) else {
                    continue;
                };
                let script_cx = ScriptCx {
                    doc: cx,
                    tl: info,
                    script: i,
                };
                let throws = catch_unwind(AssertUnwindSafe(|| Lowerer::throws(parse, script_cx)))
                    .unwrap_or(false);
                if throws {
                    thrower = Some(&info.scripts[i].layer_name);
                }
            }
        }
    }
    out
}

/// The mouse event types (the ones that install AS2 mouse slots).
fn is_mouse_event(event: Option<&str>) -> bool {
    matches!(
        event,
        Some("click" | "mouseDown" | "mouseUp" | "mouseOver" | "mouseOut" | "rollOver" | "rollOut")
    )
}

/// Checks across the scripts of a timeline and across timelines:
/// duplicate frame functions, and mouse listeners on a container and on
/// its children. The diagnostics belong to the scripts, keyed by timeline
/// and script index.
fn document_checks(cx: &DocCx) -> BTreeMap<(TimelineRef, usize), Vec<As3Diagnostic>> {
    let mut out: BTreeMap<(TimelineRef, usize), Vec<As3Diagnostic>> = BTreeMap::new();
    for (tref, tl) in &cx.timelines {
        // Two frames declaring one function (AS3 error 1021).
        let mut first: BTreeMap<&str, (usize, u32)> = BTreeMap::new();
        for d in tl
            .declarations
            .iter()
            .filter(|d| d.kind == DeclKind::Function)
        {
            match first.get(d.name.as_str()) {
                None => {
                    first.insert(&d.name, (d.script, d.frame));
                }
                Some(&(script, frame)) if script != d.script => {
                    let place = frame_place(tl, frame);
                    out.entry((tref.clone(), d.script))
                        .or_default()
                        .push(As3Diagnostic::error(
                            Code::DuplicateFunction,
                            d.span,
                            format!(
                                "the function '{}' is also declared on {place}; ActionScript 3 \
                                 does not compile two frame functions of one name (error 1021)",
                                d.name
                            ),
                        ));
                }
                Some(_) => {}
            }
        }
    }
    // Containers and children: every mouse listener's object, and what
    // lies inside each.
    let listened: Vec<(&TimelineRef, &Registration, Listened)> = cx
        .timelines
        .iter()
        .flat_map(|(tref, tl)| tl.registrations.iter().map(move |r| (tref, r)))
        .filter(|(_, r)| is_mouse_event(r.event.as_deref()))
        .filter_map(|(tref, r)| Some((tref, r, listened_object(cx, tref, &r.receiver)?)))
        .collect();
    // The timelines holding a listened instance, and the symbols listening
    // on themselves: a container holds a listened object when its content
    // is one of the first or places one of either.
    let mut holding: BTreeSet<&TimelineRef> = BTreeSet::new();
    let mut listening_symbols: BTreeSet<&str> = BTreeSet::new();
    for (_, _, o) in &listened {
        match o {
            Listened::Instance(on, _) => {
                holding.insert(on);
            }
            Listened::Timeline(TimelineRef::Symbol(s)) => {
                listening_symbols.insert(s);
            }
            Listened::Timeline(TimelineRef::Root) => {}
        }
    }
    let mut contains: BTreeMap<TimelineRef, bool> = BTreeMap::new();
    for (tref, r, outer) in &listened {
        let Some(content) = outer.content(cx) else {
            continue;
        };
        let holds = *contains.entry(content.clone()).or_insert_with(|| {
            holding.contains(&content)
                || placed_within(cx, &content).iter().any(|s| {
                    listening_symbols.contains(s.as_str())
                        || holding.contains(&TimelineRef::Symbol(s.clone()))
                })
        });
        if !holds {
            continue;
        }
        let what = match (&r.receiver, r.receiver.path()) {
            (Receiver::Own(_), []) => "this timeline".to_owned(),
            (Receiver::Root(_), []) => "the root".to_owned(),
            (Receiver::Parent(_), []) => "the parent".to_owned(),
            (_, path) => format!("'{}'", path.join(".")),
        };
        out.entry(((*tref).clone(), r.script))
            .or_default()
            .push(As3Diagnostic::error(
                Code::ContainerListener,
                r.span,
                format!(
                    "mouse listeners on {what} and on objects inside it: AS3 passes the \
                     children's events up to the container, ActionScript 2 gives them to the \
                     container only"
                ),
            ));
    }
    out
}

/// A display object a mouse listener is registered on.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Listened {
    /// A timeline itself: the root, or every instance of a symbol.
    Timeline(TimelineRef),
    /// A named instance of a timeline.
    Instance(TimelineRef, String),
}

impl Listened {
    /// The timeline whose content lies inside the object: the timeline
    /// itself, or the movie clip or button symbol the instance shows.
    fn content(&self, cx: &DocCx) -> Option<TimelineRef> {
        match self {
            Listened::Timeline(t) => Some(t.clone()),
            Listened::Instance(on, name) => cx
                .timelines
                .get(on)?
                .instance(name)?
                .first()?
                .symbol
                .clone()
                .map(TimelineRef::Symbol),
        }
    }
}

/// The object a registration's receiver names, from the timeline `on`
/// whose script registers it; `None` when the translator cannot place it
/// (a variable, a parent placed on several timelines).
fn listened_object(cx: &DocCx, on: &TimelineRef, receiver: &Receiver) -> Option<Listened> {
    let start = match receiver {
        Receiver::Own(_) => on.clone(),
        Receiver::Root(_) => TimelineRef::Root,
        Receiver::Parent(_) => {
            let TimelineRef::Symbol(me) = on else {
                return None;
            };
            let parents = cx.symbol_parents.get(me)?;
            (parents.len() == 1).then(|| parents.iter().next().cloned())??
        }
    };
    let Some((last, before)) = receiver.path().split_last() else {
        return Some(Listened::Timeline(start));
    };
    let mut tl = start;
    for name in before {
        let symbol = cx
            .timelines
            .get(&tl)?
            .instance(name)?
            .first()?
            .symbol
            .clone()?;
        tl = TimelineRef::Symbol(symbol);
    }
    cx.timelines
        .get(&tl)?
        .instance(last)
        .map(|_| Listened::Instance(tl, last.clone()))
}

/// The symbols placed inside a timeline (named or not), at any depth.
fn placed_within(cx: &DocCx, content: &TimelineRef) -> BTreeSet<String> {
    let children = |t: &TimelineRef| -> Vec<String> {
        cx.symbol_parents
            .iter()
            .filter(|(_, parents)| parents.contains(t))
            .map(|(s, _)| s.clone())
            .collect()
    };
    let mut seen = BTreeSet::new();
    let mut stack = children(content);
    while let Some(s) = stack.pop() {
        if seen.insert(s.clone()) {
            stack.extend(children(&TimelineRef::Symbol(s)));
        }
    }
    seen
}

/// A frame for a message: within its scene on the root.
fn frame_place(tl: &TimelineInfo, frame: u32) -> String {
    match tl.scenes.iter().rposition(|(_, s)| *s <= frame) {
        Some(i) if tl.kind == TimelineKind::Scenes => {
            format!(
                "frame {} of scene '{}'",
                frame - tl.scenes[i].1 + 1,
                tl.scenes[i].0
            )
        }
        _ => format!("frame {}", frame + 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jazari_xfl::model::{Frame, Layer};

    #[test]
    fn a_failed_document_publishes_no_frame_script() {
        let mut doc = Document::default();
        doc.publish.actionscript_version = 3;
        let mut scene = Timeline::new("Scene 1");
        scene.layers.push(Layer {
            name: "actions".to_owned(),
            frames: vec![Frame {
                script: Some("stop();".to_owned()),
                ..Frame::default()
            }],
            ..Layer::default()
        });
        doc.scenes.push(scene);
        let lowered = failed_document(&doc);
        assert_eq!(lowered.doc.publish.actionscript_version, 2);
        assert_eq!(lowered.doc.scenes[0].layers[0].frames[0].script, None);
        assert_eq!((lowered.summary.scripts, lowered.summary.published), (1, 0));
        assert_eq!(lowered.diagnostics.len(), 2);
        assert!(
            lowered
                .diagnostics
                .iter()
                .all(|d| d.severity == Severity::Error)
        );
        assert!(
            lowered.diagnostics[1]
                .message
                .starts_with("internal translation error")
        );
    }

    /// Pitfall 7 of the design note: a member or variable named with an
    /// AS2 reserved word breaks a whole script in Flash 8 (`add`, `lt`,
    /// `gt`, `le` and `ge` are Flash 4 operators). Every name the runtime
    /// declares is checked.
    #[test]
    fn the_runtime_declares_no_as2_keyword() {
        let mut names = Vec::new();
        for line in RUNTIME_SOURCE.lines() {
            let line = line.trim_start();
            if line.starts_with('*') || line.starts_with("/*") || line.starts_with("//") {
                continue;
            }
            for keyword in ["function ", "var "] {
                for (i, _) in line.match_indices(keyword) {
                    let name: String = line[i + keyword.len()..]
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                        .collect();
                    if !name.is_empty() {
                        names.push(name);
                    }
                }
            }
        }
        for name in [
            "plus",
            "equals",
            "less",
            "greater",
            "lessEq",
            "greaterEq",
            "num",
        ] {
            assert!(names.iter().any(|n| n == name), "{name} not found");
        }
        let reserved: Vec<&String> = names
            .iter()
            .filter(|n| crate::api::is_as2_reserved(n))
            .collect();
        assert!(reserved.is_empty(), "{reserved:?}");
    }
}
