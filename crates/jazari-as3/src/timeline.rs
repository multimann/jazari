//! The timeline context of the translation (section 3.4, item 5).
//!
//! AS3 compiles all scenes of the root into one class and every symbol
//! timeline into a class of its own, so the unit of translation is a whole
//! timeline. Its [`TimelineInfo`] holds what the rules need to know about
//! it: its kind, the scene table and each script's scene, the named
//! instances with the frames and layers they occupy (guide layers left
//! out, as they are not published), the frame labels, and the frame
//! functions, frame variables and listener registrations of every script,
//! collected by a first pass before any script is lowered.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use jazari_xfl::Document;
use jazari_xfl::model::{Element, LabelKind, LayerKind, SymbolKind, Timeline};

use crate::Span;
use crate::ast::{BinaryOp, Expr, ExprKind, ForInit, Script, Stmt, StmtKind, Visit, walk_expr};

/// Which timeline of a document.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TimelineRef {
    /// The root: every scene, concatenated.
    Root,
    /// The timeline of the library symbol with this name.
    Symbol(String),
}

/// The kind of a timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TimelineKind {
    /// The root, made of the document's scenes.
    Scenes,
    /// A movie clip symbol.
    MovieClip,
    /// A button symbol (its frames are states; scripts never run).
    Button,
    /// A graphic symbol (flattened into its parent; scripts never run).
    Graphic,
}

/// The kind of a named instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InstanceKind {
    /// A movie clip.
    MovieClip,
    /// A button.
    Button,
    /// A dynamic or input text field.
    Text,
}

/// Where a named instance is: one keyframe span of one layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstancePlace {
    /// Movie clip, button or text.
    pub kind: InstanceKind,
    /// The library symbol it shows (`None` for text).
    pub symbol: Option<String>,
    /// Index of the layer in its timeline.
    pub layer: usize,
    /// The layer's name.
    pub layer_name: String,
    /// The frames it occupies, 0-based and absolute on the timeline (root
    /// frames for the root), end excluded.
    pub frames: Range<u32>,
}

/// A published frame label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelInfo {
    /// The label as written.
    pub name: String,
    /// Its 0-based absolute frame.
    pub frame: u32,
    /// The scene it is in (root only).
    pub scene: Option<usize>,
}

/// A frame script of a timeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptRef {
    /// Index of the layer in the timeline.
    pub layer: usize,
    /// The layer's name.
    pub layer_name: String,
    /// Index of the keyframe in the layer's frames.
    pub keyframe: usize,
    /// The 0-based absolute frame (a root frame for the root).
    pub frame: u32,
    /// The scene (root only).
    pub scene: Option<usize>,
    /// The 0-based frame within the scene (or the symbol).
    pub local_frame: u32,
}

/// What a frame declares at its top level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclKind {
    /// A named function.
    Function,
    /// A variable or constant, with its type annotation's last segment
    /// (`None` when untyped or `*`).
    Var(Option<String>),
}

/// A frame function or frame variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    /// The name.
    pub name: String,
    /// What it is.
    pub kind: DeclKind,
    /// Index into [`TimelineInfo::scripts`].
    pub script: usize,
    /// The declaring script's 0-based absolute frame.
    pub frame: u32,
    /// The name's span in that script.
    pub span: Span,
}

/// The receiver of an `addEventListener` call, read from the syntax (casts,
/// parentheses and `this.` dropped): a timeline and the instance names
/// that lead from it to the object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Receiver {
    /// The script's own timeline (bare or `this`), then a chain of
    /// instance names (`card`, `card.spot`).
    Own(Vec<String>),
    /// The root (`root`, `this.root`), then a chain of instance names.
    Root(Vec<String>),
    /// The parent (`parent`, `this.parent`), then a chain of instance
    /// names.
    Parent(Vec<String>),
}

impl Receiver {
    /// The instance names after the timeline.
    pub fn path(&self) -> &[String] {
        match self {
            Receiver::Own(p) | Receiver::Root(p) | Receiver::Parent(p) => p,
        }
    }
}

/// An `addEventListener` call found by the first pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    /// The receiver.
    pub receiver: Receiver,
    /// The event string, when written as a literal or a known constant.
    pub event: Option<String>,
    /// The listener's name, when it is a plain name.
    pub listener: Option<String>,
    /// Index into [`TimelineInfo::scripts`].
    pub script: usize,
    /// The call's span.
    pub span: Span,
}

/// Everything the rules know about one timeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineInfo {
    /// Which timeline.
    pub timeline: TimelineRef,
    /// Its kind.
    pub kind: TimelineKind,
    /// The name shown in diagnostics: the symbol's library name (empty for
    /// the root, whose scripts are located by their scene's name).
    pub name: String,
    /// The scene table: each scene's display name and first root frame
    /// (root only).
    pub scenes: Vec<(String, u32)>,
    /// Number of frames.
    pub frame_count: u32,
    /// Named instances, by name.
    pub instances: BTreeMap<String, Vec<InstancePlace>>,
    /// Names that occur only on guide layers (not published).
    pub guide_instances: BTreeSet<String>,
    /// Published frame labels in frame order.
    pub labels: Vec<LabelInfo>,
    /// Every frame script, in layer order then frame order.
    pub scripts: Vec<ScriptRef>,
    /// Frame functions and frame variables of every script.
    pub declarations: Vec<Declaration>,
    /// Listener registrations of every script.
    pub registrations: Vec<Registration>,
}

impl TimelineInfo {
    /// The context of `timeline` in `doc`, without declarations (see
    /// [`collect`](Self::collect)). `None` when the symbol does not exist.
    pub fn new(doc: &Document, timeline: &TimelineRef) -> Option<Self> {
        let mut info = TimelineInfo {
            timeline: timeline.clone(),
            kind: TimelineKind::Scenes,
            name: String::new(),
            scenes: Vec::new(),
            frame_count: 0,
            instances: BTreeMap::new(),
            guide_instances: BTreeSet::new(),
            labels: Vec::new(),
            scripts: Vec::new(),
            declarations: Vec::new(),
            registrations: Vec::new(),
        };
        let hidden = doc.publish.publish_hidden_layers;
        match timeline {
            TimelineRef::Root => {
                info.scenes = doc.scene_table();
                for (i, scene) in doc.scenes.iter().enumerate() {
                    let start = info.scenes[i].1;
                    info.add_timeline(doc, scene, start, Some(i), hidden);
                }
                info.frame_count = doc
                    .scenes
                    .iter()
                    .map(Timeline::frame_count)
                    .fold(0u32, u32::saturating_add);
            }
            TimelineRef::Symbol(name) => {
                let symbol = doc.library.symbols.get(name)?;
                info.kind = match symbol.kind {
                    SymbolKind::MovieClip => TimelineKind::MovieClip,
                    SymbolKind::Button => TimelineKind::Button,
                    SymbolKind::Graphic => TimelineKind::Graphic,
                };
                info.name = name.clone();
                info.add_timeline(doc, &symbol.timeline, 0, None, hidden);
                info.frame_count = symbol.timeline.frame_count();
            }
        }
        info.labels.sort_by_key(|l| l.frame);
        for name in info.instances.keys() {
            info.guide_instances.remove(name);
        }
        Some(info)
    }

    fn add_timeline(
        &mut self,
        doc: &Document,
        tl: &Timeline,
        start: u32,
        scene: Option<usize>,
        publish_hidden: bool,
    ) {
        for (li, layer) in tl.layers.iter().enumerate() {
            let guide = matches!(layer.kind, LayerKind::Guide);
            let published = matches!(layer.kind, LayerKind::Normal | LayerKind::Mask)
                && !guide
                && (layer.visible || publish_hidden);
            for (ki, kf) in layer.frames.iter().enumerate() {
                let frames = start.saturating_add(kf.index)..start.saturating_add(kf.end());
                let mut names = Vec::new();
                collect_instances(doc, &kf.elements, &mut names, 0);
                for (name, kind, symbol) in names {
                    if published {
                        self.instances.entry(name).or_default().push(InstancePlace {
                            kind,
                            symbol,
                            layer: li,
                            layer_name: layer.name.clone(),
                            frames: frames.clone(),
                        });
                    } else if guide {
                        self.guide_instances.insert(name);
                    }
                }
                if !published {
                    continue;
                }
                if let Some(label) = &kf.label
                    && !label.name.is_empty()
                    && matches!(label.kind, LabelKind::Name | LabelKind::Anchor)
                {
                    self.labels.push(LabelInfo {
                        name: label.name.clone(),
                        frame: frames.start,
                        scene,
                    });
                }
                if kf.script.as_deref().is_some_and(|s| !s.trim().is_empty()) {
                    self.scripts.push(ScriptRef {
                        layer: li,
                        layer_name: layer.name.clone(),
                        keyframe: ki,
                        frame: frames.start,
                        scene,
                        local_frame: kf.index,
                    });
                }
            }
        }
    }

    /// The name of the timeline a script is on, as the publisher puts it
    /// in diagnostic origins: its scene's display name on the root, the
    /// symbol's library name otherwise.
    pub fn display_name(&self, script: &ScriptRef) -> String {
        match script.scene {
            Some(i) => self.scenes.get(i).map(|s| s.0.clone()).unwrap_or_default(),
            None => self.name.clone(),
        }
    }

    /// The first root frame (0-based) of scene `i`.
    pub fn scene_start(&self, i: usize) -> u32 {
        self.scenes.get(i).map_or(0, |s| s.1)
    }

    /// The scene named `name` (exactly), with its index.
    pub fn scene_named(&self, name: &str) -> Option<usize> {
        self.scenes.iter().position(|(n, _)| n == name)
    }

    /// Whether a named instance occupies `frame`.
    pub fn instance_at(&self, name: &str, frame: u32) -> bool {
        self.instances
            .get(name)
            .is_some_and(|places| places.iter().any(|p| p.frames.contains(&frame)))
    }

    /// The places of a named instance.
    pub fn instance(&self, name: &str) -> Option<&[InstancePlace]> {
        self.instances.get(name).map(Vec::as_slice)
    }

    /// The frame functions named `name`.
    pub fn functions<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Declaration> + 'a {
        self.declarations
            .iter()
            .filter(move |d| d.name == name && d.kind == DeclKind::Function)
    }

    /// The first declaration of a frame variable named `name`.
    pub fn variable(&self, name: &str) -> Option<&Declaration> {
        self.declarations
            .iter()
            .find(|d| d.name == name && matches!(d.kind, DeclKind::Var(_)))
    }

    /// Any declaration named `name`.
    pub fn declared(&self, name: &str) -> bool {
        self.declarations.iter().any(|d| d.name == name)
    }

    /// Whether the timeline has instances of movie clips (nested clips that
    /// AS3 would make the target of a mouse event).
    pub fn has_nested_clips(&self) -> bool {
        self.instances
            .values()
            .flatten()
            .any(|p| p.kind == InstanceKind::MovieClip)
    }

    /// The first pass over every script of the timeline: frame functions,
    /// frame variables and listener registrations. `scripts[i]` is the
    /// syntax tree of [`TimelineInfo::scripts`]`[i]`, `None` when it could
    /// not be parsed.
    pub fn collect(&mut self, scripts: &[Option<&Script>], sources: &[&str]) {
        for (i, script) in scripts.iter().enumerate() {
            let (Some(script), Some(source), Some(at)) =
                (script, sources.get(i), self.scripts.get(i))
            else {
                continue;
            };
            let frame = at.frame;
            let _ = source;
            let mut first = FirstPass {
                script: i,
                frame,
                decls: Vec::new(),
                regs: Vec::new(),
            };
            for stmt in &script.body {
                first.top(stmt);
            }
            self.declarations.extend(first.decls);
            self.registrations.extend(first.regs);
        }
    }
}

/// The named instances among `elements`: in groups, and inside graphic
/// symbols, whose content Flash places on the parent timeline.
fn collect_instances(
    doc: &Document,
    elements: &[Element],
    out: &mut Vec<(String, InstanceKind, Option<String>)>,
    depth: usize,
) {
    if depth > 16 {
        return;
    }
    for el in elements {
        match el {
            Element::Instance(inst) => {
                let kind = match inst.kind {
                    SymbolKind::MovieClip => Some(InstanceKind::MovieClip),
                    SymbolKind::Button => Some(InstanceKind::Button),
                    SymbolKind::Graphic => None,
                };
                match kind {
                    Some(kind) => {
                        if let Some(name) = inst.name.as_deref().filter(|n| !n.is_empty()) {
                            out.push((name.to_owned(), kind, Some(inst.library_item.clone())));
                        }
                    }
                    None => {
                        if let Some(sym) = doc.library.symbols.get(&inst.library_item) {
                            for layer in &sym.timeline.layers {
                                if matches!(layer.kind, LayerKind::Normal | LayerKind::Mask) {
                                    for kf in &layer.frames {
                                        collect_instances(doc, &kf.elements, out, depth + 1);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Element::Group(g) => collect_instances(doc, &g.members, out, depth + 1),
            Element::Text(t) => {
                if let Some(name) = t.name.as_deref().filter(|n| !n.is_empty()) {
                    out.push((name.to_owned(), InstanceKind::Text, None));
                }
            }
            Element::Shape(_) | Element::Bitmap(_) | Element::Unsupported { .. } => {}
        }
    }
}

/// The symbols placed on each timeline (instances, also inside groups and
/// graphics), for the scene a symbol can appear in.
pub(crate) fn placed_symbols(tl: &Timeline) -> BTreeSet<String> {
    fn walk(elements: &[Element], out: &mut BTreeSet<String>) {
        for el in elements {
            match el {
                Element::Instance(i) => {
                    out.insert(i.library_item.clone());
                }
                Element::Group(g) => walk(&g.members, out),
                _ => {}
            }
        }
    }
    let mut out = BTreeSet::new();
    for layer in &tl.layers {
        if matches!(layer.kind, LayerKind::Guide | LayerKind::Folder) {
            continue;
        }
        for kf in &layer.frames {
            walk(&kf.elements, &mut out);
        }
    }
    out
}

/// For every symbol, the scenes it can appear in (directly or nested in
/// other symbols).
pub(crate) fn symbol_scenes(doc: &Document) -> BTreeMap<String, BTreeSet<usize>> {
    let children: BTreeMap<&str, BTreeSet<String>> = doc
        .library
        .symbols
        .iter()
        .map(|(name, sym)| (name.as_str(), placed_symbols(&sym.timeline)))
        .collect();
    let mut out: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    for (i, scene) in doc.scenes.iter().enumerate() {
        let mut stack: Vec<String> = placed_symbols(scene).into_iter().collect();
        let mut seen = BTreeSet::new();
        while let Some(name) = stack.pop() {
            if !seen.insert(name.clone()) {
                continue;
            }
            out.entry(name.clone()).or_default().insert(i);
            if let Some(kids) = children.get(name.as_str()) {
                stack.extend(kids.iter().cloned());
            }
        }
    }
    out
}

/// The timelines a symbol is placed on directly.
pub(crate) fn symbol_parents(doc: &Document) -> BTreeMap<String, BTreeSet<TimelineRef>> {
    let mut out: BTreeMap<String, BTreeSet<TimelineRef>> = BTreeMap::new();
    for scene in &doc.scenes {
        for name in placed_symbols(scene) {
            out.entry(name).or_default().insert(TimelineRef::Root);
        }
    }
    for (parent, sym) in &doc.library.symbols {
        for name in placed_symbols(&sym.timeline) {
            out.entry(name)
                .or_default()
                .insert(TimelineRef::Symbol(parent.clone()));
        }
    }
    out
}

/// The first pass over one script.
struct FirstPass {
    script: usize,
    frame: u32,
    decls: Vec<Declaration>,
    regs: Vec<Registration>,
}

impl FirstPass {
    /// A statement at frame level (outside functions): its declarations
    /// belong to the timeline.
    fn top(&mut self, stmt: &Stmt) {
        self.frame_stmt(stmt, true);
    }

    /// A statement at frame level, at the script's top level (`top`) or
    /// inside a block there. Only a top-level function declaration is a
    /// method of the timeline class in AS3; one inside a block is a
    /// variable holding a new closure on every run (the translation writes
    /// `var g = function …`).
    fn frame_stmt(&mut self, stmt: &Stmt, top: bool) {
        match &stmt.kind {
            StmtKind::Function(f) => {
                if let Some(name) = &f.name {
                    self.decls.push(Declaration {
                        name: name.name.clone(),
                        kind: if top {
                            DeclKind::Function
                        } else {
                            DeclKind::Var(Some("Function".to_owned()))
                        },
                        script: self.script,
                        frame: self.frame,
                        span: name.span,
                    });
                }
                self.visit_function(f);
            }
            StmtKind::Var(decl) => {
                for d in &decl.decls {
                    self.decls.push(Declaration {
                        name: d.name.name.clone(),
                        kind: DeclKind::Var(
                            d.ty.as_ref().and_then(|t| t.name()).map(str::to_owned),
                        ),
                        script: self.script,
                        frame: self.frame,
                        span: d.name.span,
                    });
                }
                self.visit_stmt(stmt);
            }
            StmtKind::Block(b) => {
                for s in &b.body {
                    self.frame_stmt(s, false);
                }
            }
            StmtKind::If {
                test,
                then,
                otherwise,
            } => {
                self.visit_expr(test);
                self.frame_stmt(then, false);
                if let Some(s) = otherwise {
                    self.frame_stmt(s, false);
                }
            }
            StmtKind::For {
                init: Some(ForInit::Var(decl)),
                ..
            }
            | StmtKind::ForIn {
                left: ForInit::Var(decl),
                ..
            } => {
                for d in &decl.decls {
                    self.decls.push(Declaration {
                        name: d.name.name.clone(),
                        kind: DeclKind::Var(
                            d.ty.as_ref().and_then(|t| t.name()).map(str::to_owned),
                        ),
                        script: self.script,
                        frame: self.frame,
                        span: d.name.span,
                    });
                }
                self.visit_stmt(stmt);
            }
            _ => self.visit_stmt(stmt),
        }
    }
}

/// The receiver an expression names, read from the syntax: casts to
/// display classes or `Object`, `as`, parentheses and `this.` are looked
/// through.
fn receiver(e: &Expr) -> Option<Receiver> {
    match &e.kind {
        ExprKind::This => Some(Receiver::Own(Vec::new())),
        ExprKind::Paren(inner) => receiver(inner),
        ExprKind::Binary {
            op: BinaryOp::As,
            left,
            ..
        } => receiver(left),
        ExprKind::Call { callee, args } if args.list.len() == 1 => match &callee.kind {
            ExprKind::Name(c) if crate::api::is_display_type(&c.name) || c.name == "Object" => {
                receiver(&args.list[0])
            }
            _ => None,
        },
        ExprKind::Name(n) => Some(match n.name.as_str() {
            "root" => Receiver::Root(Vec::new()),
            "parent" => Receiver::Parent(Vec::new()),
            name => Receiver::Own(vec![name.to_owned()]),
        }),
        ExprKind::Member { object, name } => {
            let base = receiver(object)?;
            match (base, name.name.as_str()) {
                (Receiver::Own(p) | Receiver::Root(p), "root") if p.is_empty() => {
                    Some(Receiver::Root(Vec::new()))
                }
                (Receiver::Own(p), "parent") if p.is_empty() => Some(Receiver::Parent(Vec::new())),
                (_, "root" | "parent") => None,
                (mut base, name) => {
                    match &mut base {
                        Receiver::Own(p) | Receiver::Root(p) | Receiver::Parent(p) => {
                            p.push(name.to_owned());
                        }
                    }
                    Some(base)
                }
            }
        }
        _ => None,
    }
}

impl Visit for FirstPass {
    fn visit_expr(&mut self, expr: &Expr) {
        if let ExprKind::Call { callee, args } = &expr.kind {
            let found = match &callee.kind {
                ExprKind::Name(n) if n.name == "addEventListener" => {
                    Some(Receiver::Own(Vec::new()))
                }
                ExprKind::Member { object, name } if name.name == "addEventListener" => {
                    receiver(object)
                }
                _ => None,
            };
            if let Some(receiver) = found {
                let event = args.list.first().and_then(|a| match &a.kind {
                    ExprKind::String(s) => Some(s.clone()),
                    ExprKind::Member { object, name } => match &object.kind {
                        ExprKind::Name(class) => {
                            crate::api::event_constant(&class.name, &name.name)
                                .map(|e| e.name.to_owned())
                        }
                        _ => None,
                    },
                    _ => None,
                });
                let listener = args.list.get(1).and_then(|a| match &a.kind {
                    ExprKind::Name(n) => Some(n.name.clone()),
                    _ => None,
                });
                self.regs.push(Registration {
                    receiver,
                    event,
                    listener,
                    script: self.script,
                    span: expr.span,
                });
            }
        }
        walk_expr(self, expr);
    }
}
