//! Timeline navigation (section 2.2): stop, play, the gotos with frame
//! numbers, labels and scenes, next and previous frame and scene, on the
//! timeline itself, the root, the parent and named child clips.
//!
//! On a root scene script the bare AS2 forms are used, which Rascal's
//! patch 6 resolves against the script's scene (`gotoAndPlay("S", n)` with
//! the scene first). Absolute root frames appear only where AS2 has no
//! scene-aware form: a symbol timeline moving the root. `_root.gotoAndPlay
//! ("S", n)` is never emitted (AS2 reads the scene as a frame label).

use crate::Span;
use crate::api::{self, Member, Nav, RUNTIME};
use crate::ast::*;
use crate::diag::{Code, Tier};
use crate::timeline::{DeclKind, TimelineInfo, TimelineRef};

use super::{Lowerer, Recv, Res, as2_string};

/// Whether a display member is a number (`x`, `currentFrame` …; not
/// `name`).
fn numeric_member(m: Member) -> bool {
    match m {
        Member::Rename(n) => n != "_name",
        Member::Scaled(_) | Member::ReadOnly(_) | Member::CurrentFrame => true,
        _ => false,
    }
}

/// Which timeline a navigation call moves.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Target {
    /// The root, from one of its own scene scripts.
    RootScene,
    /// A symbol timeline, from its own script.
    OwnClip,
    /// The root, from a symbol timeline.
    RootFromClip,
    /// The parent.
    Parent,
    /// A named child of a known symbol (or of an unknown one).
    Child(Option<TimelineRef>),
    /// A display object the translator cannot place.
    Unknown,
}

/// A label lookup.
#[derive(Debug, Clone, PartialEq)]
enum LabelHit {
    /// One label of this exact name, and no other spelling of it.
    Unique(u32),
    /// One label of this exact name, and another that differs only in
    /// case (AVM1 cannot tell them apart).
    Ambiguous(u32),
    /// The exact name on several frames (scenes of the root).
    Several(Vec<u32>),
    /// Only a spelling that differs in case.
    Case(String),
    /// Nothing.
    Missing,
}

/// Looks `label` up on `tl`, in `scene` only when given.
fn find_label(tl: &TimelineInfo, label: &str, scene: Option<usize>) -> LabelHit {
    let in_scope = |l: &&crate::timeline::LabelInfo| scene.is_none() || l.scene == scene;
    let exact: Vec<u32> = tl
        .labels
        .iter()
        .filter(in_scope)
        .filter(|l| l.name == label)
        .map(|l| l.frame)
        .collect();
    match exact.as_slice() {
        [] => tl
            .labels
            .iter()
            .filter(in_scope)
            .find(|l| l.name.to_lowercase() == label.to_lowercase())
            .map_or(LabelHit::Missing, |l| LabelHit::Case(l.name.clone())),
        [frame] => {
            let other = tl.labels.iter().any(|l| {
                l.frame != *frame
                    && l.name != label
                    && l.name.to_lowercase() == label.to_lowercase()
            });
            if other {
                LabelHit::Ambiguous(*frame)
            } else {
                LabelHit::Unique(*frame)
            }
        }
        _ => LabelHit::Several(exact),
    }
}

impl Lowerer<'_> {
    /// A navigation method call; `recv` is the receiver when written.
    pub(super) fn nav(
        &mut self,
        e: &Expr,
        recv: Option<(&Expr, Recv)>,
        callee: &Expr,
        nav: Nav,
        args: &Args,
        stmt: bool,
    ) {
        let target = match &recv {
            None | Some((_, Recv::Own { .. })) => {
                if self.cx.on_root() {
                    Target::RootScene
                } else {
                    Target::OwnClip
                }
            }
            Some((_, Recv::Root)) => {
                if self.cx.on_root() {
                    Target::RootScene
                } else {
                    Target::RootFromClip
                }
            }
            Some((_, Recv::Parent)) => Target::Parent,
            Some((_, Recv::Instance { symbol, .. })) => {
                Target::Child(symbol.clone().map(TimelineRef::Symbol))
            }
            Some(_) => Target::Unknown,
        };
        let object = recv.as_ref().map(|(o, _)| *o);
        if nav.is_goto() && !matches!(nav, Nav::NextScene | Nav::PrevScene) {
            self.count_goto(e, &target);
        }
        match nav {
            Nav::NextScene | Nav::PrevScene => {
                let step: isize = if nav == Nav::NextScene { 1 } else { -1 };
                self.scene_step(e, object, &target, step, stmt);
                self.args(args);
                return;
            }
            Nav::Stop | Nav::Play | Nav::NextFrame | Nav::PrevFrame => {
                if matches!(nav, Nav::Stop | Nav::Play) {
                    self.after_goto(e, &target, "this call runs before it in AS3");
                }
                self.nav_receiver(callee, object, &target);
                self.args(args);
                return;
            }
            Nav::GotoAndStop | Nav::GotoAndPlay => {}
        }
        let (frame, scene) = match args.list.as_slice() {
            [f] => (f, None),
            [f, s] => (f, Some(s)),
            _ => {
                self.error(
                    Code::Unsupported,
                    e.span,
                    "a goto takes a frame and an optional scene",
                );
                self.args(args);
                return;
            }
        };
        let scene_name = match scene.map(|s| &s.kind) {
            None => None,
            Some(ExprKind::String(name)) => Some(name.clone()),
            Some(_) => {
                let s = scene.expect("scene argument");
                self.unsupported(s.span, "a scene given by an expression", Tier::Two);
                self.args(args);
                return;
            }
        };
        let label = match &frame.kind {
            ExprKind::String(l) => Some(l.clone()),
            _ => None,
        };
        let scene_arg = scene.map(|s| (s, scene_name.unwrap_or_default()));
        match target.clone() {
            Target::RootScene => {
                self.goto_root_scene(callee, object, frame, label, scene_arg);
            }
            Target::OwnClip => {
                self.nav_receiver(callee, object, &target);
                let tl = self.cx.tl;
                self.goto_clip(tl, frame, label, scene_arg);
            }
            Target::Child(Some(child)) => {
                self.nav_receiver(callee, object, &target);
                match self.cx.doc.timelines.get(&child) {
                    Some(tl) => self.goto_clip(tl, frame, label, scene_arg),
                    None => self.expr(frame),
                }
            }
            Target::RootFromClip => {
                self.nav_receiver(callee, object, &target);
                self.goto_root_from_clip(e, frame, label, scene_arg);
            }
            Target::Parent => {
                self.nav_receiver(callee, object, &target);
                match self.parents_are_root() {
                    Some(true) => self.goto_root_from_clip(e, frame, label, scene_arg),
                    Some(false) => {
                        let parent = self.single_parent();
                        match parent.and_then(|p| self.cx.doc.timelines.get(&p)) {
                            Some(tl) => self.goto_clip(tl, frame, label, scene_arg),
                            None => self.goto_unknown(e, frame, scene_arg, false),
                        }
                    }
                    None => self.goto_unknown(e, frame, scene_arg, true),
                }
            }
            Target::Child(None) | Target::Unknown => {
                self.nav_receiver(callee, object, &target);
                self.goto_unknown(e, frame, scene_arg, false);
            }
        }
    }

    /// Counts a move of the playhead in frame-level code, warning about a
    /// second one on the same path (AS3 defers gotos and keeps the last).
    fn count_goto(&mut self, e: &Expr, target: &Target) {
        if !self.frame_level() || !matches!(target, Target::RootScene | Target::OwnClip) {
            return;
        }
        if self.path_gotos >= 1 {
            self.warn(
                Code::GotoTwice,
                e.span,
                "this frame script already moved the playhead on this path; in AS3 only the \
                 last move counts, in the translation each one runs at once",
            );
        }
        self.path_gotos += 1;
    }

    /// Warns about frame-level code that a goto earlier on the same path
    /// runs ahead of in the translation: AS3 moves the playhead only when
    /// the frame script ends, AS2 at once (section 2.6). `what` says what
    /// differs.
    pub(super) fn after_goto(&mut self, e: &Expr, target: &Target, what: &str) {
        if self.frame_level()
            && self.path_gotos >= 1
            && matches!(target, Target::RootScene | Target::OwnClip)
        {
            self.warn(
                Code::GotoDeferred,
                e.span,
                format!(
                    "this frame script moved the playhead above; AS3 moves it only when the \
                     script ends, so {what}, while the translation moves it at once"
                ),
            );
        }
    }

    /// The target of a navigation or `currentFrame` on the script's own
    /// timeline.
    pub(super) fn own_target(&self) -> Target {
        if self.cx.on_root() {
            Target::RootScene
        } else {
            Target::OwnClip
        }
    }

    /// The parent timeline when this symbol is placed on exactly one.
    fn single_parent(&self) -> Option<TimelineRef> {
        let TimelineRef::Symbol(me) = &self.cx.tl.timeline else {
            return None;
        };
        let parents = self.cx.doc.symbol_parents.get(me)?;
        (parents.len() == 1).then(|| parents.iter().next().cloned())?
    }

    /// The receiver of a navigation call: dropped on a root scene script
    /// (the bare form resolves scenes), lowered otherwise.
    fn nav_receiver(&mut self, callee: &Expr, object: Option<&Expr>, target: &Target) {
        let Some(object) = object else {
            return;
        };
        let ExprKind::Member { name, .. } = &callee.kind else {
            return;
        };
        if *target == Target::RootScene {
            self.edits
                .delete(Span::new(object.span.start, name.span.start));
        } else {
            self.receiver(object);
        }
    }

    /// `nextScene()`/`prevScene()`: AS3 goes to the first frame of the
    /// adjacent scene and plays; past the last (or before the first) scene
    /// it goes back to the first frame of the current scene and plays
    /// (Ruffle's `movieclip_next_scene` and `movieclip_prev_scene` tests).
    /// On a symbol's own timeline it does nothing.
    fn scene_step(
        &mut self,
        e: &Expr,
        object: Option<&Expr>,
        target: &Target,
        step: isize,
        stmt: bool,
    ) {
        let root_scene = match target {
            Target::RootScene => self.cx.scene(),
            Target::RootFromClip => match self.current_root_scene() {
                Some(s) => Some(s),
                None => {
                    self.unsupported(
                        e.span,
                        "'nextScene()' or 'prevScene()' on the root from a symbol that appears \
                         in several scenes",
                        Tier::Two,
                    );
                    return;
                }
            },
            Target::Parent => match self.parents_are_root() {
                Some(true) => self.current_root_scene(),
                Some(false) => None,
                None => {
                    self.unsupported(
                        e.span,
                        "'nextScene()' or 'prevScene()' on a parent the translation cannot tell",
                        Tier::Two,
                    );
                    return;
                }
            },
            Target::OwnClip | Target::Child(Some(_)) => None,
            Target::Child(None) | Target::Unknown => {
                self.unsupported(
                    e.span,
                    "'nextScene()' or 'prevScene()' on a clip the translation cannot tell",
                    Tier::Two,
                );
                return;
            }
        };
        let root = self.cx.doc.root();
        let next = root_scene.and_then(|i| {
            let scenes = &root?.scenes;
            i.checked_add_signed(step)
                .and_then(|j| scenes.get(j))
                .or_else(|| scenes.get(i))
                .cloned()
        });
        let replacement = match (next, target) {
            (Some((name, _)), Target::RootScene) => {
                format!("gotoAndPlay({}, 1)", as2_string(&name))
            }
            (Some((_, start)), Target::Parent) => format!("_parent.gotoAndPlay({})", start + 1),
            (Some((_, start)), _) => format!("_root.gotoAndPlay({})", start + 1),
            (None, _) => String::new(),
        };
        if replacement.is_empty() && !stmt {
            self.unsupported(
                e.span,
                "'nextScene()' or 'prevScene()' used as a value",
                Tier::Two,
            );
            return;
        }
        let _ = object;
        if replacement.is_empty() {
            self.edits.delete(e.span);
        } else {
            self.count_goto(e, target);
            self.edits.replace(e.span, replacement);
        }
    }

    /// A goto on the root from one of its scene scripts. A computed frame
    /// that may be a string cannot keep the bare form outside the first
    /// scene: Rascal (like Flash 8) compiles it to `GotoFrame2` with the
    /// scene's first root frame as bias, which both players add to a
    /// label's frame too.
    fn goto_root_scene(
        &mut self,
        callee: &Expr,
        object: Option<&Expr>,
        frame: &Expr,
        label: Option<String>,
        scene: Option<(&Expr, String)>,
    ) {
        let Some(root) = self.cx.doc.root() else {
            self.nav_receiver(callee, object, &Target::RootScene);
            self.expr(frame);
            return;
        };
        // A computed frame that may be a string, going into a scene that is
        // not the first, takes `_root`'s method form (`root_receiver`);
        // anything else the bare form, which drops the receiver.
        let target_start = match &scene {
            Some((_, name)) => root.scene_named(name).map(|j| root.scene_start(j)),
            None => Some(self.cx.scene_start()),
        };
        let method_form =
            label.is_none() && target_start.is_some_and(|s| s != 0) && !self.is_numeric(frame);
        if !method_form {
            self.nav_receiver(callee, object, &Target::RootScene);
        }
        match scene {
            Some((scene_expr, name)) => {
                let Some(j) = root.scene_named(&name) else {
                    self.unknown_scene(scene_expr, &name);
                    self.expr(frame);
                    return;
                };
                let scene_text = as2_string(&root.scenes[j].0);
                let tail = Span::new(frame.span.end, scene_expr.span.end);
                match label {
                    Some(l) => {
                        let Some(f) = self.label_frame(root, frame, &l, Some(j)) else {
                            return;
                        };
                        let k = f - root.scene_start(j) + 1;
                        self.edits.replace(frame.span, format!("{scene_text}, {k}"));
                        self.edits.delete(tail);
                    }
                    None if !method_form => {
                        self.edits
                            .open(frame.span.start, format!("{scene_text}, "), self.depth);
                        self.expr(frame);
                        self.edits.delete(tail);
                    }
                    None => {
                        self.root_receiver(callee, object);
                        self.runtime_frame(frame, root.scene_start(j));
                        self.edits.delete(tail);
                    }
                }
            }
            None => {
                let Some(l) = label else {
                    if method_form {
                        self.root_receiver(callee, object);
                        self.runtime_frame(frame, self.cx.scene_start());
                    } else {
                        self.expr(frame);
                    }
                    return;
                };
                let current = self.cx.scene();
                match find_label(root, &l, None) {
                    LabelHit::Unique(_) => {}
                    LabelHit::Ambiguous(f) => {
                        let (scene_text, k) = self.scene_and_frame(root, f);
                        self.edits.replace(frame.span, format!("{scene_text}, {k}"));
                    }
                    LabelHit::Several(frames) => {
                        let mine = frames.iter().copied().find(|f| {
                            let scene = root.scenes.iter().rposition(|(_, s)| s <= f);
                            scene == current
                        });
                        match mine {
                            Some(f) => {
                                let (scene_text, k) = self.scene_and_frame(root, f);
                                self.edits.replace(frame.span, format!("{scene_text}, {k}"));
                            }
                            None => self.several_scenes(frame, &l),
                        }
                    }
                    LabelHit::Case(other) => self.label_case(frame, &l, &other),
                    LabelHit::Missing => self.unknown_label(frame, &l, None),
                }
            }
        }
    }

    /// The scene literal and 1-based frame within it of root frame `f`.
    fn scene_and_frame(&self, root: &TimelineInfo, f: u32) -> (String, u32) {
        let i = root.scenes.iter().rposition(|(_, s)| *s <= f).unwrap_or(0);
        (as2_string(&root.scenes[i].0), f - root.scene_start(i) + 1)
    }

    /// A goto on a symbol timeline (the script's own, a child's, or a
    /// parent's): no scenes; labels are checked, and turned into frame
    /// numbers where AVM1 could confuse two spellings.
    fn goto_clip(
        &mut self,
        tl: &TimelineInfo,
        frame: &Expr,
        label: Option<String>,
        scene: Option<(&Expr, String)>,
    ) {
        if let Some((scene_expr, name)) = scene {
            self.error(
                Code::UnknownScene,
                scene_expr.span,
                format!("a movie clip has no scene named '{name}'; scenes belong to the root"),
            );
            self.expr(frame);
            return;
        }
        let Some(l) = label else {
            self.expr(frame);
            return;
        };
        match find_label(tl, &l, None) {
            LabelHit::Unique(_) => {}
            LabelHit::Ambiguous(f) => self.edits.replace(frame.span, (f + 1).to_string()),
            LabelHit::Several(_) => {}
            LabelHit::Case(other) => self.label_case(frame, &l, &other),
            LabelHit::Missing => self.unknown_label(frame, &l, None),
        }
    }

    /// A goto on the root from a symbol timeline (or on a parent that is
    /// the root): absolute root frames, since AS2's method form has no
    /// scenes.
    fn goto_root_from_clip(
        &mut self,
        e: &Expr,
        frame: &Expr,
        label: Option<String>,
        scene: Option<(&Expr, String)>,
    ) {
        let Some(root) = self.cx.doc.root() else {
            self.expr(frame);
            return;
        };
        match scene {
            Some((scene_expr, name)) => {
                let Some(j) = root.scene_named(&name) else {
                    self.unknown_scene(scene_expr, &name);
                    self.expr(frame);
                    return;
                };
                let start = root.scene_start(j);
                let tail = Span::new(frame.span.end, scene_expr.span.end);
                match label {
                    Some(l) => {
                        let Some(f) = self.label_frame(root, frame, &l, Some(j)) else {
                            return;
                        };
                        self.edits.replace(frame.span, (f + 1).to_string());
                    }
                    None => self.offset_frame(frame, start),
                }
                self.edits.delete(tail);
            }
            None => match label {
                None => {
                    if self.cx.doc.scene_count() <= 1 {
                        self.expr(frame);
                        return;
                    }
                    match self.current_root_scene() {
                        Some(i) => self.offset_frame(frame, root.scene_start(i)),
                        None => {
                            self.unsupported(
                                e.span,
                                "a goto on the root without a scene, from a symbol that appears \
                                 in several scenes",
                                Tier::Two,
                            );
                            self.expr(frame);
                        }
                    }
                }
                Some(l) => match find_label(root, &l, None) {
                    LabelHit::Unique(_) => {}
                    LabelHit::Ambiguous(f) => self.edits.replace(frame.span, (f + 1).to_string()),
                    LabelHit::Several(frames) => {
                        let current = self.current_root_scene();
                        let mine = frames
                            .iter()
                            .copied()
                            .find(|f| root.scenes.iter().rposition(|(_, s)| s <= f) == current);
                        match mine {
                            Some(f) if current.is_some() => {
                                self.edits.replace(frame.span, (f + 1).to_string());
                            }
                            _ => self.several_scenes(frame, &l),
                        }
                    }
                    LabelHit::Case(other) => self.label_case(frame, &l, &other),
                    LabelHit::Missing => self.unknown_label(frame, &l, None),
                },
            },
        }
    }

    /// A goto whose timeline the translator cannot tell: left as written;
    /// a scene argument cannot be translated, and a numeric frame is
    /// wrong when the timeline may be the root of several scenes.
    fn goto_unknown(
        &mut self,
        e: &Expr,
        frame: &Expr,
        scene: Option<(&Expr, String)>,
        maybe_root: bool,
    ) {
        if scene.is_some() {
            self.unsupported(
                e.span,
                "a goto with a scene on a timeline the translation cannot tell",
                Tier::Two,
            );
        } else if maybe_root && self.cx.doc.scene_count() > 1 {
            self.unsupported(
                e.span,
                "a goto on a parent that may be the root of several scenes",
                Tier::Two,
            );
        }
        self.expr(frame);
    }

    /// `frame` plus the root frame offset `start`: folded for a literal;
    /// through the runtime when the frame may be a string (a label is not
    /// offset, a string of digits is).
    fn offset_frame(&mut self, frame: &Expr, start: u32) {
        if start == 0 {
            self.expr(frame);
            return;
        }
        if let ExprKind::Number(n) = frame.kind {
            let value = n + f64::from(start);
            self.edits.replace(frame.span, super::number_text(value));
            return;
        }
        if !self.is_numeric(frame) {
            self.runtime_frame(frame, start);
            return;
        }
        self.edits
            .wrap(frame.span, &format!("{start} + ("), ")", self.depth);
        self.expr(frame);
    }

    /// A computed frame for the method form `_root.gotoAnd…(f)`, which
    /// has no scene bias: `Runtime.rootFrame(f, start)` gives a number (or
    /// a string of digits) as `start + f` and a label as it is, as AS3
    /// reads the frame of a goto into the scene whose first root frame is
    /// `start` (0-based).
    fn runtime_frame(&mut self, frame: &Expr, start: u32) {
        self.edits.wrap(
            frame.span,
            &format!("{RUNTIME}.rootFrame("),
            &format!(", {start})"),
            self.depth,
        );
        self.expr(frame);
    }

    /// Makes a root scene script's goto the method form on `_root`: the
    /// receiver as written, or none, becomes `_root.`.
    fn root_receiver(&mut self, callee: &Expr, object: Option<&Expr>) {
        match (object, &callee.kind) {
            (Some(object), ExprKind::Member { name, .. }) => {
                self.edits
                    .replace(Span::new(object.span.start, name.span.start), "_root.");
            }
            _ => self.edits.open(callee.span.start, "_root.", self.depth),
        }
    }

    /// Whether a frame argument is certainly a number in AS3, so that a
    /// scene offset may be added to it as it is.
    pub(super) fn is_numeric(&self, e: &Expr) -> bool {
        let numeric_type = |ty: Option<&str>| matches!(ty, Some("int" | "uint" | "Number"));
        match &e.kind {
            ExprKind::Number(_) | ExprKind::Update { .. } => true,
            ExprKind::Paren(inner) => self.is_numeric(inner),
            ExprKind::Unary { op, .. } => {
                matches!(op, UnaryOp::Neg | UnaryOp::Plus | UnaryOp::BitNot)
            }
            ExprKind::Binary { op, left, right } => match op {
                BinaryOp::Add => self.is_numeric(left) && self.is_numeric(right),
                BinaryOp::Sub
                | BinaryOp::Mul
                | BinaryOp::Div
                | BinaryOp::Mod
                | BinaryOp::Shl
                | BinaryOp::Shr
                | BinaryOp::UShr
                | BinaryOp::BitAnd
                | BinaryOp::BitOr
                | BinaryOp::BitXor => true,
                _ => false,
            },
            ExprKind::Conditional {
                then, otherwise, ..
            } => self.is_numeric(then) && self.is_numeric(otherwise),
            ExprKind::Name(id) => match self.resolve(&id.name) {
                Res::Local(local) => numeric_type(local.ty.as_deref()),
                Res::Timeline(d) => match &d.kind {
                    DeclKind::Var(ty) => numeric_type(ty.as_deref()),
                    DeclKind::Function => false,
                },
                Res::Member(m) => numeric_member(m),
                _ => false,
            },
            ExprKind::Member { object, name } => {
                self.recv(object).is_display()
                    && api::display_member(&name.name).is_some_and(numeric_member)
            }
            ExprKind::Call { callee, .. } => match &callee.kind {
                ExprKind::Name(id) => {
                    id.name == "int" && matches!(self.resolve("int"), Res::Global(_))
                }
                ExprKind::Member { object, .. } => {
                    matches!(&object.kind, ExprKind::Name(m) if m.name == "Math")
                        && matches!(self.resolve("Math"), Res::Global(_))
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// The frame of `label` in scene `scene` of the root, reporting a
    /// missing one.
    fn label_frame(
        &mut self,
        root: &TimelineInfo,
        frame: &Expr,
        label: &str,
        scene: Option<usize>,
    ) -> Option<u32> {
        match find_label(root, label, scene) {
            LabelHit::Unique(f) | LabelHit::Ambiguous(f) => Some(f),
            LabelHit::Several(frames) => frames.first().copied(),
            LabelHit::Case(other) => {
                self.label_case(frame, label, &other);
                None
            }
            LabelHit::Missing => {
                self.unknown_label(frame, label, scene);
                None
            }
        }
    }

    fn unknown_scene(&mut self, scene: &Expr, name: &str) {
        self.error(
            Code::UnknownScene,
            scene.span,
            format!("there is no scene named '{name}'"),
        );
    }

    fn unknown_label(&mut self, frame: &Expr, label: &str, scene: Option<usize>) {
        let place = match scene.and_then(|i| self.cx.doc.root().and_then(|r| r.scenes.get(i))) {
            Some((name, _)) => format!("in scene '{name}'"),
            None => "on that timeline".to_owned(),
        };
        self.error(
            Code::UnknownLabel,
            frame.span,
            format!("there is no frame label '{label}' {place}"),
        );
    }

    fn label_case(&mut self, frame: &Expr, label: &str, other: &str) {
        self.error(
            Code::LabelCase,
            frame.span,
            format!(
                "'{label}' matches the frame label '{other}' only when case is ignored; \
                 ActionScript 3 does not find it"
            ),
        );
    }

    fn several_scenes(&mut self, frame: &Expr, label: &str) {
        self.error(
            Code::UnknownLabel,
            frame.span,
            format!(
                "the frame label '{label}' is in several scenes and not in this one; which one \
                 ActionScript 3 goes to is not known, so give the scene"
            ),
        );
    }
}
