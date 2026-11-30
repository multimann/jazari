//! Helpers shared by the lowering tests: a small text format that
//! describes a document (scenes, symbols, instances, labels, scripts), and
//! the invariants every translation must keep (section 6.3).

#![allow(dead_code)]

use std::collections::BTreeMap;

use indexmap::IndexMap;
use jazari_as2::{Compiler, CompilerOptions, LineIndex, Origin, SceneContext};
use jazari_as3::timeline::TimelineRef;
use jazari_as3::{Code, Lowered, Translation, lint};
use jazari_xfl::Document;
use jazari_xfl::model::{
    Element, Frame, FrameLabel, Layer, Symbol, SymbolInstance, SymbolKind, TextElement, Timeline,
};

/// A document described line by line:
///
/// ```text
/// scene Scene 1 10            a scene and its frame count (the name may have spaces)
/// symbol Door movieclip 4     a symbol: movieclip, button or graphic, and its frames
/// instance root 1-10 nextBtn button Btn [layer Name]
///                             a named instance on frames 1 to 10 (1-based, inclusive;
///                             root frames count across scenes); kinds: movieclip,
///                             button (both need a symbol), text
/// label root 3 intro          a frame label
/// script Door 2: stop();      another script (`\n` for a line break)
/// strict off                  AS3Strict 0 (the default is Animate's 2)
/// ```
///
/// Without a `scene` line the document has one scene, `Scene 1`, of 10
/// frames.
#[derive(Debug, Clone, Default)]
pub struct Spec {
    scenes: Vec<(String, u32)>,
    symbols: Vec<(String, SymbolKind, u32)>,
    instances: Vec<InstanceLine>,
    labels: Vec<(String, u32, String)>,
    scripts: Vec<(String, u32, String)>,
    strict: Option<i64>,
}

#[derive(Debug, Clone)]
struct InstanceLine {
    timeline: String,
    first: u32,
    last: u32,
    name: String,
    kind: String,
    symbol: Option<String>,
    layer: Option<String>,
}

impl Spec {
    /// Reads the description; panics with the bad line.
    pub fn parse(text: &str) -> Spec {
        let mut spec = Spec {
            strict: Some(2),
            ..Spec::default()
        };
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
            match word {
                "scene" => {
                    let (name, frames) = rest.rsplit_once(' ').expect("scene <name> <frames>");
                    spec.scenes
                        .push((name.to_owned(), frames.parse().expect("scene frames")));
                }
                "symbol" => {
                    let parts: Vec<&str> = rest.split_whitespace().collect();
                    let kind = match parts[1] {
                        "movieclip" => SymbolKind::MovieClip,
                        "button" => SymbolKind::Button,
                        "graphic" => SymbolKind::Graphic,
                        other => panic!("symbol kind {other}"),
                    };
                    spec.symbols.push((
                        parts[0].to_owned(),
                        kind,
                        parts[2].parse().expect("frames"),
                    ));
                }
                "instance" => {
                    let parts: Vec<&str> = rest.split_whitespace().collect();
                    let (a, b) = parts[1].split_once('-').unwrap_or((parts[1], parts[1]));
                    let mut symbol = None;
                    let mut layer = None;
                    let mut i = 4;
                    while i < parts.len() {
                        if parts[i] == "layer" {
                            layer = Some(parts[i + 1..].join(" "));
                            break;
                        }
                        symbol = Some(parts[i].to_owned());
                        i += 1;
                    }
                    spec.instances.push(InstanceLine {
                        timeline: parts[0].to_owned(),
                        first: a.parse().expect("first frame"),
                        last: b.parse().expect("last frame"),
                        name: parts[2].to_owned(),
                        kind: parts[3].to_owned(),
                        symbol,
                        layer,
                    });
                }
                "label" => {
                    let parts: Vec<&str> = rest.splitn(3, ' ').collect();
                    spec.labels.push((
                        parts[0].to_owned(),
                        parts[1].parse().expect("label frame"),
                        parts[2].to_owned(),
                    ));
                }
                "script" => {
                    let (head, code) = rest
                        .split_once(':')
                        .expect("script <timeline> <frame>: code");
                    let (tl, frame) = head.trim().rsplit_once(' ').expect("timeline and frame");
                    spec.scripts.push((
                        tl.to_owned(),
                        frame.parse().expect("script frame"),
                        code.trim_start().replace("\\n", "\n"),
                    ));
                }
                "strict" => spec.strict = if rest == "off" { Some(0) } else { Some(2) },
                other => panic!("unknown document line '{other}'"),
            }
        }
        if spec.scenes.is_empty() {
            spec.scenes.push(("Scene 1".to_owned(), 10));
        }
        spec
    }

    /// Adds the script under test.
    pub fn with_script(mut self, timeline: &str, frame: u32, code: &str) -> Spec {
        self.scripts
            .push((timeline.to_owned(), frame, code.to_owned()));
        self
    }

    /// The scene and 0-based local frame of root frame `frame` (1-based).
    pub fn root_place(&self, frame: u32) -> (usize, u32) {
        let mut start = 0;
        for (i, (_, n)) in self.scenes.iter().enumerate() {
            if frame - 1 < start + n {
                return (i, frame - 1 - start);
            }
            start += n;
        }
        panic!("root frame {frame} is past the last scene");
    }

    /// Builds the document.
    pub fn document(&self) -> Document {
        let mut doc = Document::default();
        doc.publish.actionscript_version = 3;
        doc.publish.as3_strict = self.strict;
        // Root scenes.
        let mut scenes: Vec<Timeline> = self
            .scenes
            .iter()
            .map(|(name, _)| Timeline::new(name.clone()))
            .collect();
        let mut symbols: IndexMap<String, Symbol> = IndexMap::new();
        for (name, kind, _) in &self.symbols {
            symbols.insert(
                name.clone(),
                Symbol {
                    name: name.clone(),
                    kind: *kind,
                    timeline: Timeline::new(name.clone()),
                    ..Symbol::default()
                },
            );
        }
        // Per timeline (scene index or symbol name): the layers to build.
        let mut layers: BTreeMap<TimelineKey, Vec<Layer>> = BTreeMap::new();
        let place = |tl: &str, frame: u32| -> (TimelineKey, u32) {
            if tl == "root" {
                let (scene, local) = self.root_place(frame);
                ((Some(scene), String::new()), local)
            } else {
                ((None, tl.to_owned()), frame - 1)
            }
        };
        let mut actions: BTreeMap<TimelineKey, Vec<(u32, String)>> = BTreeMap::new();
        for (tl, frame, code) in &self.scripts {
            let (key, local) = place(tl, *frame);
            actions.entry(key).or_default().push((local, code.clone()));
        }
        let mut labels: BTreeMap<TimelineKey, Vec<(u32, String)>> = BTreeMap::new();
        for (tl, frame, name) in &self.labels {
            let (key, local) = place(tl, *frame);
            labels.entry(key).or_default().push((local, name.clone()));
        }
        for (key, mut list) in actions {
            list.sort_by_key(|(f, _)| *f);
            let frames = list
                .into_iter()
                .map(|(index, code)| Frame {
                    index,
                    script: Some(code),
                    ..Frame::default()
                })
                .collect();
            layers.entry(key).or_default().push(Layer {
                name: "Actions".to_owned(),
                frames,
                ..Layer::default()
            });
        }
        for (key, mut list) in labels {
            list.sort_by_key(|(f, _)| *f);
            let frames = list
                .into_iter()
                .map(|(index, name)| Frame {
                    index,
                    label: Some(FrameLabel {
                        name,
                        ..FrameLabel::default()
                    }),
                    ..Frame::default()
                })
                .collect();
            layers.entry(key).or_default().push(Layer {
                name: "Labels".to_owned(),
                frames,
                ..Layer::default()
            });
        }
        for (n, inst) in self.instances.iter().enumerate() {
            let (key, first) = place(&inst.timeline, inst.first);
            let duration = inst.last - inst.first + 1;
            let element = match inst.kind.as_str() {
                "text" => Element::Text(TextElement {
                    name: Some(inst.name.clone()),
                    ..TextElement::default()
                }),
                kind => Element::Instance(SymbolInstance {
                    library_item: inst.symbol.clone().expect("instance symbol"),
                    kind: match kind {
                        "movieclip" => SymbolKind::MovieClip,
                        "button" => SymbolKind::Button,
                        "graphic" => SymbolKind::Graphic,
                        other => panic!("instance kind {other}"),
                    },
                    name: Some(inst.name.clone()),
                    ..SymbolInstance::default()
                }),
            };
            layers.entry(key).or_default().push(Layer {
                name: inst
                    .layer
                    .clone()
                    .unwrap_or_else(|| format!("Layer {}", n + 1)),
                frames: vec![Frame {
                    index: first,
                    duration,
                    elements: vec![element],
                    ..Frame::default()
                }],
                ..Layer::default()
            });
        }
        // A layer that gives every timeline its length.
        for (i, (_, frames)) in self.scenes.iter().enumerate() {
            layers
                .entry((Some(i), String::new()))
                .or_default()
                .push(length_layer(*frames));
        }
        for (name, _, frames) in &self.symbols {
            layers
                .entry((None, name.clone()))
                .or_default()
                .push(length_layer(*frames));
        }
        for ((scene, symbol), list) in layers {
            match scene {
                Some(i) => scenes[i].layers = list,
                None => symbols[&symbol].timeline.layers = list,
            }
        }
        doc.scenes = scenes;
        std::sync::Arc::make_mut(&mut doc.library).symbols = symbols;
        doc
    }
}

/// A timeline of the spec: a scene index, or a symbol name.
type TimelineKey = (Option<usize>, String);

fn length_layer(frames: u32) -> Layer {
    Layer {
        name: "Background".to_owned(),
        frames: vec![Frame {
            index: 0,
            duration: frames.max(1),
            ..Frame::default()
        }],
        ..Layer::default()
    }
}

/// The timeline reference for a spec timeline name.
pub fn timeline_ref(name: &str) -> TimelineRef {
    if name == "root" {
        TimelineRef::Root
    } else {
        TimelineRef::Symbol(name.to_owned())
    }
}

/// The translation of the script at a spec place.
pub fn find<'l>(lowered: &'l Lowered, spec: &Spec, timeline: &str, frame: u32) -> &'l Translation {
    let tref = timeline_ref(timeline);
    let (scene, local) = if timeline == "root" {
        let (s, f) = spec.root_place(frame);
        (Some(s), f)
    } else {
        (None, frame - 1)
    };
    lowered
        .translations
        .iter()
        .find(|t| t.timeline == tref && t.scene == scene && t.origin.frame == Some(local))
        .unwrap_or_else(|| panic!("no translation at {timeline} frame {frame}"))
}

/// Each diagnostic as `line:column severity code`.
pub fn diagnostic_lines(t: &Translation) -> Vec<String> {
    let index = LineIndex::new(&t.as3);
    t.diagnostics
        .iter()
        .map(|d| {
            let (line, column) = index.position(d.span.start);
            format!("{line}:{column} {} {}", d.severity, d.code)
        })
        .collect()
}

/// A compiler with the runtime class, as the publisher will use it.
pub fn compiler() -> Compiler {
    let mut options = CompilerOptions {
        cache: false,
        ..CompilerOptions::default()
    };
    jazari_as3::add_runtime(&mut options);
    Compiler::new(options)
}

/// Checks the invariants of section 6.3 on every translation of a lowered
/// document: the same line count and an identity line map, no internal
/// error, a published script compiles with Rascal and passes the Flash 8
/// linter, and translating again gives the same bytes. Returns the
/// failures.
pub fn check_invariants(doc: &Document, lowered: &Lowered, compiler: &Compiler) -> Vec<String> {
    let mut failures = Vec::new();
    let again = jazari_as3::lower_document(doc);
    let scenes = doc.scene_table();
    for (i, t) in lowered.translations.iter().enumerate() {
        let place = format!("{} line map", t.origin);
        let a3 = LineIndex::new(&t.as3).line_count();
        let a2 = LineIndex::new(&t.as2).line_count();
        if a3 != a2 {
            failures.push(format!("{place}: {a3} AS3 lines, {a2} AS2 lines"));
        }
        let identity: Vec<u32> = (1..=a3 as u32).collect();
        if t.line_map != identity {
            failures.push(format!("{place}: the line map is not the identity"));
        }
        if t.lines.len() != a3 {
            failures.push(format!(
                "{place}: {} line statuses for {a3} lines",
                t.lines.len()
            ));
        }
        if t.diagnostics.iter().any(|d| d.code == Code::Internal) {
            failures.push(format!("{}: an internal translation error", t.origin));
        }
        match again.translations.get(i) {
            Some(u) if u.as2 == t.as2 && u.diagnostics == t.diagnostics => {}
            _ => failures.push(format!("{}: a second translation differs", t.origin)),
        }
        if !t.published {
            continue;
        }
        for f in lint::lint_flash8(&t.as2) {
            failures.push(format!(
                "{}: Flash 8 linter at byte {}: {}",
                t.origin, f.span.start, f.message
            ));
        }
        let context = t.scene.map(|current| SceneContext {
            scenes: scenes.clone(),
            current,
        });
        if let Err(diags) = compiler.compile_frame_in(&t.as2, &Origin::default(), context.as_ref())
        {
            for d in diags {
                failures.push(format!(
                    "{}: Rascal, line {}, column {}: {}\n--- AS2 ---\n{}",
                    t.origin, d.line, d.column, d.message, t.as2
                ));
            }
        }
    }
    failures
}
