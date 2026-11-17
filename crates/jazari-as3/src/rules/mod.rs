//! The tier-1 lowering rules (section 2 of `docs/research/as3-to-as2.md`).
//!
//! A [`Lowerer`] walks one script's syntax tree with the context of its
//! timeline and turns every construct into [edits](crate::edit) of the AS3
//! text, or into a diagnostic when the construct is outside the translated
//! set. The walk is one recursive pass: a rule that rewrites a whole node
//! does not descend into it, a rule that changes only some tokens lowers
//! the children it keeps, so edits never overlap.
//!
//! - this module: statements, declarations, functions, scopes and names
//!   (section 2.1);
//! - [`expr`]: member access, assignments and operators (sections 2.1 and
//!   2.3);
//! - [`calls`]: `trace`, `int`, `Boolean`, links, `Math`, sounds (sections
//!   2.1 and 2.5);
//! - [`nav`]: timeline navigation (section 2.2);
//! - [`events`]: listeners (section 2.4);
//! - [`stores`]: stores to `Number`, `String` and `Boolean` variables
//!   (section 2.1);
//! - [`operands`]: operators whose operands AS2 reads differently from
//!   AS3 (sections 2.1, 2.7 and 2.8).

mod calls;
mod events;
mod expr;
mod nav;
mod operands;
mod stores;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use jazari_as2::Severity;

use crate::api::{self, Global, Member, RESERVED_PREFIX};
use crate::ast::*;
use crate::diag::{As3Diagnostic, Code, Tier, quote};
use crate::edit::Edits;
use crate::lex::{Keyword, Punct, Token};
use crate::timeline::{
    DeclKind, Declaration, InstanceKind, Receiver, TimelineInfo, TimelineKind, TimelineRef,
};
use crate::{Parse, Span};

/// The document-level context shared by every script.
#[derive(Debug, Clone)]
pub(crate) struct DocCx {
    /// Every timeline of the document.
    pub timelines: BTreeMap<TimelineRef, TimelineInfo>,
    /// For each symbol, the scenes it can appear in.
    pub symbol_scenes: BTreeMap<String, BTreeSet<usize>>,
    /// For each symbol, the timelines it is placed on directly.
    pub symbol_parents: BTreeMap<String, BTreeSet<TimelineRef>>,
    /// `AS3Strict` is on: unknown names are errors.
    pub strict: bool,
    /// Per timeline, its declarations and registrations by name.
    pub names: BTreeMap<TimelineRef, Names>,
}

/// A timeline's declarations by name and its registrations by listener
/// name (indices into its lists), so that looking a name up does not scan
/// every declaration of the timeline.
#[derive(Debug, Clone, Default)]
pub(crate) struct Names {
    declarations: HashMap<String, Vec<usize>>,
    listeners: HashMap<String, Vec<usize>>,
}

impl Names {
    /// The index of a timeline.
    pub fn new(tl: &TimelineInfo) -> Self {
        let mut names = Names::default();
        for (i, d) in tl.declarations.iter().enumerate() {
            names
                .declarations
                .entry(d.name.clone())
                .or_default()
                .push(i);
        }
        for (i, r) in tl.registrations.iter().enumerate() {
            if let Some(l) = &r.listener {
                names.listeners.entry(l.clone()).or_default().push(i);
            }
        }
        names
    }
}

impl DocCx {
    /// The declarations of `tl` named `name`, in order.
    fn declarations<'t>(
        &self,
        tl: &'t TimelineInfo,
        name: &str,
    ) -> impl Iterator<Item = &'t Declaration> {
        self.names
            .get(&tl.timeline)
            .and_then(|n| n.declarations.get(name))
            .into_iter()
            .flatten()
            .filter_map(|&i| tl.declarations.get(i))
    }

    /// The registrations of `tl` whose listener is the name `name`.
    fn registrations<'t>(
        &self,
        tl: &'t TimelineInfo,
        name: &str,
    ) -> impl Iterator<Item = &'t crate::timeline::Registration> {
        self.names
            .get(&tl.timeline)
            .and_then(|n| n.listeners.get(name))
            .into_iter()
            .flatten()
            .filter_map(|&i| tl.registrations.get(i))
    }

    /// The root timeline.
    pub fn root(&self) -> Option<&TimelineInfo> {
        self.timelines.get(&TimelineRef::Root)
    }

    /// The number of scenes.
    pub fn scene_count(&self) -> usize {
        self.root().map_or(0, |r| r.scenes.len())
    }
}

/// The context of one script.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ScriptCx<'a> {
    pub doc: &'a DocCx,
    pub tl: &'a TimelineInfo,
    /// Index into the timeline's scripts.
    pub script: usize,
}

impl ScriptCx<'_> {
    /// Whether the script is on the root timeline.
    fn on_root(&self) -> bool {
        self.tl.kind == TimelineKind::Scenes
    }

    /// The script's 0-based absolute frame.
    fn frame(&self) -> u32 {
        self.tl.scripts.get(self.script).map_or(0, |s| s.frame)
    }

    /// The first root frame of scene `i` of the root.
    fn tl_root_scene_start(&self, i: usize) -> u32 {
        self.doc.root().map_or(0, |r| r.scene_start(i))
    }

    /// The script's scene (root only).
    fn scene(&self) -> Option<usize> {
        self.tl.scripts.get(self.script).and_then(|s| s.scene)
    }

    /// The first root frame of the script's scene (0 off the root).
    fn scene_start(&self) -> u32 {
        self.scene().map_or(0, |i| self.tl.scene_start(i))
    }

    /// A frame as the user reads it: 1-based, within its scene on the
    /// root, with the scene's name when it is not the script's scene.
    fn frame_label(&self, frame: u32) -> String {
        if self.on_root() {
            let scene = self
                .tl
                .scenes
                .iter()
                .rposition(|(_, start)| *start <= frame)
                .unwrap_or(0);
            let local = frame - self.tl.scene_start(scene) + 1;
            if Some(scene) == self.scene() {
                format!("frame {local}")
            } else {
                format!("frame {local} of scene '{}'", self.tl.scenes[scene].0)
            }
        } else {
            format!("frame {}", frame + 1)
        }
    }
}

/// The result of lowering one script.
#[derive(Debug, Clone)]
pub(crate) struct Lowering {
    /// The AS2 text (the AS3 text where an error left a construct as it
    /// was).
    pub text: String,
    /// The diagnostics, in source order.
    pub diagnostics: Vec<As3Diagnostic>,
    /// The AS3 spans the edits changed.
    pub changed: Vec<Span>,
}

/// A name declared in a function (or catch) scope.
#[derive(Debug, Clone)]
struct Local {
    /// The type annotation's last segment.
    ty: Option<String>,
    /// Declared by a function declaration.
    function: bool,
}

/// One function being lowered.
#[derive(Debug, Clone, Default)]
struct FnInfo {
    /// A function expression passed as a listener: `this` differs from AS3.
    anon_listener: bool,
    /// Its return type is `int`.
    returns_int: bool,
    /// The name of its event parameter, when it is a listener.
    event_param: Option<String>,
    /// The targets it listens on, when known: instance names, `None` for
    /// the timeline itself.
    targets: Vec<Option<String>>,
    /// A function expression's own name, bound inside its body.
    own_name: Option<String>,
}

/// What a bare name refers to.
#[derive(Debug, Clone)]
enum Res<'a> {
    /// A parameter, variable or function of an enclosing function.
    Local(Local),
    /// A frame function or frame variable of the timeline.
    Timeline(&'a Declaration),
    /// A named instance of the timeline.
    Instance,
    /// A member of the timeline itself (`x`, `stop`, `root` …).
    Member(Member),
    /// A global function, value or class.
    Global(Global),
    /// Nothing known.
    Unknown,
}

/// What an expression used as a receiver is.
#[derive(Debug, Clone, PartialEq)]
enum Recv {
    /// The timeline itself: bare or `this` (`this` true when written).
    Own { this: bool },
    /// The root: `root`, `this.root` and their casts.
    Root,
    /// The parent: `parent`, `this.parent` and their casts.
    Parent,
    /// A named instance of a known timeline.
    Instance {
        /// The timeline holding it.
        on: TimelineRef,
        /// Its name.
        name: String,
        /// Its kind (of the first place).
        kind: InstanceKind,
        /// The symbol it shows.
        symbol: Option<String>,
    },
    /// A display object whose timeline is not known.
    Display,
    /// The event parameter of a listener.
    EventParam,
    /// A typed value that is no display object (the type's last segment).
    Typed(String),
    /// A global class or object (`Math`, `MouseEvent` …).
    Global(String),
    /// A value the translator cannot type.
    Untyped,
}

impl Recv {
    /// Whether it is a display object.
    fn is_display(&self) -> bool {
        matches!(
            self,
            Recv::Own { .. } | Recv::Root | Recv::Parent | Recv::Instance { .. } | Recv::Display
        )
    }
}

/// Where a statement sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// The script's top level.
    Top,
    /// The top level of a function body.
    FnBody,
    /// Inside a block, a case or the body of a control statement.
    Block,
}

/// The lowering of one script.
pub(crate) struct Lowerer<'a> {
    src: &'a str,
    tokens: &'a [Token],
    cx: ScriptCx<'a>,
    edits: Edits,
    diags: Vec<As3Diagnostic>,
    /// Function and catch scopes, innermost last.
    scopes: Vec<HashMap<String, Local>>,
    /// Functions being lowered, innermost last.
    fns: Vec<FnInfo>,
    /// Expression nesting, for the order of insertions at one position.
    depth: i32,
    /// Inside a `for` head (where a comma sequence is allowed).
    for_head: bool,
    /// Playhead moves on the current path of the frame-level code.
    path_gotos: usize,
    /// Names already reported as cross-frame uses.
    cross_reported: BTreeSet<String>,
    /// A top-level statement of this frame script throws in AS3 (#1009),
    /// so the frame-level statements after it never run.
    skip_rest: bool,
    /// Instance uses already reported as absent (span starts).
    absent_reported: BTreeSet<usize>,
    /// The start of the innermost expression statement being lowered.
    statement_start: Option<usize>,
    /// Lowering a top-level statement that AS3 never runs (inside the
    /// `if (false)` of the #1009 skip).
    in_skipped: bool,
}

impl<'a> Lowerer<'a> {
    /// Lowers a parsed script; parse errors are already in `diags`.
    /// `stopped_by` names the layer whose script, above this one on the
    /// same frame, certainly throws #1009 in AS3: Animate compiles the
    /// scripts of one frame into one method, top layer first, so AS3 runs
    /// none of this script's statements (its functions still exist).
    pub fn run(parse: &'a Parse, cx: ScriptCx<'a>, stopped_by: Option<&str>) -> Lowering {
        let mut l = Lowerer::new(parse, cx);
        if let Some(layer) = stopped_by
            && let Some(first) = parse.script().body.iter().find(|s| runs(s))
        {
            l.warn(
                Code::InstanceAbsent,
                first.span,
                format!(
                    "the script of layer '{layer}' on this frame stops at an instance that is not \
                     on this frame (error #1009), and AS3 runs one frame's scripts as one, top \
                     layer first: the translation skips this script as AS3 does"
                ),
            );
            l.skip_rest = true;
        }
        for stmt in &parse.script().body {
            l.top_stmt(stmt);
        }
        l.finish()
    }

    /// Whether AS3 certainly stops this script at a top-level statement
    /// (#1009), so that the scripts of the layers below it on the same
    /// frame never run.
    pub fn throws(parse: &'a Parse, cx: ScriptCx<'a>) -> bool {
        let l = Lowerer::new(parse, cx);
        parse
            .script()
            .body
            .iter()
            .any(|s| runs(s) && l.certain_throw(s).is_some())
    }

    fn new(parse: &'a Parse, cx: ScriptCx<'a>) -> Self {
        Lowerer {
            src: parse.source(),
            tokens: parse.tokens(),
            cx,
            edits: Edits::default(),
            diags: Vec::new(),
            scopes: Vec::new(),
            fns: Vec::new(),
            depth: 0,
            for_head: false,
            path_gotos: 0,
            cross_reported: BTreeSet::new(),
            skip_rest: false,
            absent_reported: BTreeSet::new(),
            statement_start: None,
            in_skipped: false,
        }
    }

    fn finish(mut self) -> Lowering {
        let l = &mut self;
        let changed: Vec<Span> = l.edits.spans().collect();
        let text = match l.edits.apply(l.src, l.tokens) {
            Ok(text) => crate::edit::without_line_separators(&text),
            Err(conflict) => {
                l.diags.push(As3Diagnostic::error(
                    Code::Internal,
                    conflict.span,
                    "internal translation error: two rules rewrite the same text; please report \
                     this script",
                ));
                l.src.to_owned()
            }
        };
        l.diags.sort_by_key(|d| (d.span.start, d.span.end));
        Lowering {
            text,
            diagnostics: std::mem::take(&mut l.diags),
            changed,
        }
    }

    // ---- Diagnostics ----

    fn error(&mut self, code: Code, span: Span, message: impl Into<String>) {
        self.diags.push(As3Diagnostic::error(code, span, message));
    }

    fn warn(&mut self, code: Code, span: Span, message: impl Into<String>) {
        self.diags.push(As3Diagnostic::warning(code, span, message));
    }

    /// An `as3-unsupported` error: `what` and its tier.
    fn unsupported(&mut self, span: Span, what: impl AsRef<str>, tier: Tier) {
        let message = format!("{} {}", what.as_ref(), tier.phrase());
        self.error(Code::Unsupported, span, message);
    }

    /// An error or a warning, as `AS3Strict` says.
    fn strict(&mut self, code: Code, span: Span, message: impl Into<String>) {
        let severity = if self.cx.doc.strict {
            Severity::Error
        } else {
            Severity::Warning
        };
        self.diags.push(As3Diagnostic {
            severity,
            ..As3Diagnostic::error(code, span, message)
        });
    }

    fn text(&self, span: Span) -> &'a str {
        span.text(self.src)
    }

    fn quote(&self, span: Span) -> String {
        quote(self.src, span)
    }

    // ---- Tokens ----

    /// The index of the last token ending at or before `pos` (never the
    /// empty end-of-script token).
    fn token_before(&self, pos: usize) -> Option<usize> {
        let n = self.tokens.partition_point(|t| t.span.end <= pos);
        (0..n).rev().find(|&i| !self.tokens[i].span.is_empty())
    }

    /// The index of the first token starting at or after `pos`.
    fn token_after(&self, pos: usize) -> Option<usize> {
        let n = self.tokens.partition_point(|t| t.span.start < pos);
        (n < self.tokens.len()).then_some(n)
    }

    /// The span of the punctuator `p` right before `pos`, if that is the
    /// token there.
    fn punct_before(&self, pos: usize, p: Punct) -> Option<Span> {
        let t = self.tokens.get(self.token_before(pos)?)?;
        t.is(p).then_some(t.span)
    }

    /// The span of the punctuator `p` right after `pos`.
    fn punct_after(&self, pos: usize, p: Punct) -> Option<Span> {
        let t = self.tokens.get(self.token_after(pos)?)?;
        t.is(p).then_some(t.span)
    }

    /// Deletes a type annotation with its `:`.
    fn strip_type(&mut self, ty: &TypeExpr) {
        match self.punct_before(ty.span.start, Punct::Colon) {
            Some(colon) => self.edits.delete(colon.to(ty.span)),
            None => self.edits.delete(ty.span),
        }
    }

    // ---- Statements ----

    /// A statement of the script's top level. When an earlier one throws
    /// in AS3 because it uses an instance that is not on this frame, AS3
    /// runs none of the later ones (frame functions still exist: they are
    /// methods; frame variables too, with their type's default value); the
    /// translation wraps each in `if (false) { … }`, keeping function
    /// declarations at the top level and putting the default-value guards
    /// of the variables in front.
    fn top_stmt(&mut self, stmt: &Stmt) {
        let runs = runs(stmt);
        if runs
            && !self.skip_rest
            && let Some(id) = self.certain_throw(stmt)
        {
            self.absent_reported.insert(id.span.start);
            self.warn(
                Code::InstanceAbsent,
                id.span,
                format!(
                    "'{}' is not on this frame: AS3 stops this frame script here with error \
                     #1009, and the translation skips the rest of the script as AS3 does",
                    id.name
                ),
            );
            self.skip_rest = true;
        }
        if self.skip_rest && runs {
            let guards = skipped_defaults(stmt);
            if !guards.is_empty() {
                self.edits.open(stmt.span.start, guards, -4);
            }
            self.edits.open(stmt.span.start, "if (false) { ", -3);
            self.in_skipped = true;
            self.stmt(stmt, Place::Top);
            self.in_skipped = false;
            self.edits.close(stmt.span.end, " }", -3);
        } else {
            self.stmt(stmt, Place::Top);
        }
    }

    /// The instance whose absence from this frame makes a top-level
    /// statement throw for sure in AS3: a call, store or update whose
    /// receiver chain starts at a named instance of the timeline that is
    /// not on the script's frame (AS3 sets the instance's property to null
    /// when it leaves the timeline, and never sets it before it arrives).
    fn certain_throw<'s>(&self, stmt: &'s Stmt) -> Option<&'s Ident> {
        let StmtKind::Expr(e) = &stmt.kind else {
            return None;
        };
        let chain = match &e.kind {
            ExprKind::Call { callee, .. } => callee,
            ExprKind::Assign { target, .. } => target,
            ExprKind::Update { operand, .. } => operand,
            _ => return None,
        };
        let id = first_receiver(chain)?;
        let absent = matches!(self.resolve(&id.name), Res::Instance)
            && !self.cx.tl.instance_at(&id.name, self.cx.frame());
        absent.then_some(id)
    }

    fn stmt(&mut self, stmt: &Stmt, place: Place) {
        match &stmt.kind {
            StmtKind::Empty | StmtKind::Error => {}
            StmtKind::Expr(e) => {
                self.statement_start = Some(e.span.start);
                self.expr_stmt(e);
                self.asi(stmt);
            }
            StmtKind::Var(decl) => {
                let guards = self.var_decl(decl, VarPlace::Statement);
                self.asi(stmt);
                if !guards.is_empty() && !self.in_skipped {
                    self.edits.close(stmt.span.end, guards, -2);
                }
            }
            StmtKind::Function(f) => self.function_decl(f, stmt, place),
            StmtKind::Block(b) => self.block(b),
            StmtKind::If {
                test,
                then,
                otherwise,
            } => {
                self.expr_test(test);
                let before = self.path_gotos;
                self.stmt(then, Place::Block);
                let after_then = self.path_gotos;
                self.path_gotos = before;
                if let Some(s) = otherwise {
                    self.stmt(s, Place::Block);
                }
                self.path_gotos = self.path_gotos.max(after_then);
            }
            StmtKind::While { test, body } => {
                self.expr_test(test);
                self.stmt(body, Place::Block);
            }
            StmtKind::DoWhile { body, test } => {
                self.stmt(body, Place::Block);
                self.expr_test(test);
                self.asi(stmt);
            }
            StmtKind::For {
                init,
                test,
                update,
                body,
            } => {
                self.for_head = true;
                match init {
                    Some(ForInit::Var(decl)) => {
                        self.var_decl(decl, VarPlace::ForInit);
                    }
                    Some(ForInit::Expr(e)) => {
                        if matches!(e.kind, ExprKind::Sequence(_)) {
                            self.unsupported(
                                e.span,
                                "the comma operator in a 'for' initialiser",
                                Tier::Two,
                            );
                        }
                        self.expr(e);
                    }
                    None => {}
                }
                if let Some(e) = test {
                    self.expr_test(e);
                }
                if let Some(e) = update {
                    self.expr_stmt(e);
                }
                self.for_head = false;
                self.stmt(body, Place::Block);
            }
            StmtKind::ForIn {
                each,
                left,
                right,
                body,
            } => {
                if *each {
                    let head = Span::new(stmt.span.start, right.span.end);
                    self.unsupported(head, "'for each … in'", Tier::Two);
                }
                match left {
                    ForInit::Var(decl) => {
                        self.var_decl(decl, VarPlace::ForIn);
                    }
                    ForInit::Expr(e) => self.store_target(e),
                }
                self.expr(right);
                self.stmt(body, Place::Block);
            }
            StmtKind::Switch {
                discriminant,
                cases,
            } => {
                self.expr(discriminant);
                let before = self.path_gotos;
                let mut most = before;
                for case in cases {
                    if let Some(t) = &case.test {
                        self.expr(t);
                    }
                    for s in &case.body {
                        self.stmt(s, Place::Block);
                    }
                    most = most.max(self.path_gotos);
                    self.path_gotos = before;
                }
                self.path_gotos = most;
            }
            StmtKind::Break { label } | StmtKind::Continue { label } => {
                if let Some(label) = label {
                    self.unsupported(label.span, "a statement label", Tier::Three);
                }
                self.asi(stmt);
            }
            StmtKind::Return { value } => {
                if let Some(v) = value {
                    self.expr(v);
                    if self.fns.last().is_some_and(|f| f.returns_int) {
                        self.int_store_in(v, true);
                    }
                }
                self.asi(stmt);
            }
            StmtKind::Throw { value } => {
                self.expr(value);
                self.asi(stmt);
            }
            StmtKind::Try {
                block,
                catches,
                finally,
            } => {
                self.block(block);
                if catches.len() > 1 {
                    let span = catches[1].span;
                    self.unsupported(span, "a second 'catch' clause", Tier::Three);
                }
                for c in catches {
                    let mut scope = HashMap::new();
                    self.local_name(&c.param);
                    if let Some(ty) = &c.ty {
                        self.strip_type(ty);
                    }
                    scope.insert(
                        c.param.name.clone(),
                        Local {
                            ty: c.ty.as_ref().and_then(|t| t.name()).map(str::to_owned),
                            function: false,
                        },
                    );
                    self.scopes.push(scope);
                    self.block(&c.body);
                    self.scopes.pop();
                }
                if let Some(b) = finally {
                    self.block(b);
                }
            }
            StmtKind::Labeled { label, body } => {
                self.unsupported(label.span, "a statement label", Tier::Three);
                self.stmt(body, place);
            }
            StmtKind::With { object, body } => {
                self.expr(object);
                self.stmt(body, Place::Block);
            }
            StmtKind::Import(_) => self.edits.delete(stmt.span),
            StmtKind::Include { .. } => {
                self.unsupported(stmt.span, "'include'", Tier::Three);
            }
        }
    }

    fn block(&mut self, block: &Block) {
        for s in &block.body {
            self.stmt(s, Place::Block);
        }
    }

    /// Writes the `;` that ASI supplied in AS3 (Rascal reads `a`, a line
    /// break, `++b` as `a++; b`).
    fn asi(&mut self, stmt: &Stmt) {
        if !self.text(stmt.span).ends_with(';') {
            self.edits.close(stmt.span.end, ";", -1);
        }
    }

    // ---- Declarations ----

    /// A declared name: reserved words of AS2 get the prefix.
    fn ident_decl(&mut self, id: &Ident) {
        self.name_ref(id, false);
    }

    /// A local name (see [`api::as2_local_name`]).
    fn local_name(&mut self, id: &Ident) {
        self.name_ref(id, true);
    }

    /// A name, declared or used: `local` for parameters and names declared
    /// inside functions, which also avoid AS2's dedicated actions.
    fn name_ref(&mut self, id: &Ident, local: bool) {
        self.check_ident(id);
        if let Some(name) = as2_ident(&id.name, local) {
            self.edits.replace(id.span, name);
        }
    }

    /// Names AS2 cannot hold: the reserved prefix and non-ASCII letters.
    fn check_ident(&mut self, id: &Ident) -> bool {
        if id.name.starts_with(RESERVED_PREFIX) {
            self.error(
                Code::Unsupported,
                id.span,
                format!(
                    "'{}' starts with '{RESERVED_PREFIX}', a prefix the translation reserves for \
                     its own names",
                    id.name
                ),
            );
            return false;
        }
        if !id.name.is_ascii() {
            self.unsupported(
                id.span,
                format!("the non-ASCII name '{}'", id.name),
                Tier::Two,
            );
            return false;
        }
        true
    }

    /// A `var` or `const` declaration. Returns the default-value guards to
    /// append after the statement.
    fn var_decl(&mut self, decl: &VarDecl, place: VarPlace) -> String {
        if decl.constant
            && let Some(i) = self.token_after(decl.span.start)
            && self.tokens[i].is_keyword(Keyword::Const)
        {
            self.edits.replace(self.tokens[i].span, "var");
        }
        let mut guards = String::new();
        let local = !self.frame_level();
        for d in &decl.decls {
            self.name_ref(&d.name, local);
            let ty = d.ty.as_ref().and_then(|t| t.name()).map(str::to_owned);
            if let Some(t) = &d.ty {
                if t.name() == Some("uint") {
                    self.unsupported(t.span, "the type 'uint'", Tier::Two);
                }
                self.strip_type(t);
            }
            let name = as2_ident(&d.name.name, local).unwrap_or_else(|| d.name.name.clone());
            match &d.init {
                Some(init) => match stores::Coerce::of(ty.as_deref()) {
                    Some(kind) => self.coerced_store(kind, init),
                    None => {
                        self.expr(init);
                        if ty.as_deref() == Some("int") {
                            self.int_store(init);
                        }
                    }
                },
                None => {
                    let Some(default) = api::default_value(ty.as_deref()) else {
                        continue;
                    };
                    match place {
                        VarPlace::Statement => {
                            guards.push_str(&format!(
                                " if ({name} === undefined) {name} = {default};"
                            ));
                        }
                        VarPlace::ForInit => {
                            let at = d.ty.as_ref().map_or(d.name.span.end, |t| t.span.end);
                            self.edits.close(
                                at,
                                format!(" = ({name} === undefined) ? {default} : {name}"),
                                0,
                            );
                        }
                        VarPlace::ForIn => {}
                    }
                }
            }
        }
        guards
    }

    /// A named function declaration.
    fn function_decl(&mut self, f: &Function, stmt: &Stmt, place: Place) {
        let Some(name) = &f.name else {
            return;
        };
        if place == Place::Block {
            // Flash 8 drops a function declared inside a block silently.
            if self.check_ident(name) {
                let as2 =
                    as2_ident(&name.name, !self.frame_level()).unwrap_or_else(|| name.name.clone());
                self.edits.replace(
                    Span::new(f.span.start, name.span.end),
                    format!("var {as2} = function"),
                );
            }
            self.edits.close(stmt.span.end, ";", -1);
        } else {
            let local = !self.frame_level();
            self.name_ref(name, local);
        }
        let info = self.listener_info(&name.name, f);
        self.function(f, info);
    }

    /// What is known about a declared function as a listener.
    fn listener_info(&self, name: &str, f: &Function) -> FnInfo {
        let mut info = FnInfo::default();
        let registered: Vec<&crate::timeline::Registration> = if self.fns.is_empty() {
            self.cx.doc.registrations(self.cx.tl, name).collect()
        } else {
            Vec::new()
        };
        let typed_event = f
            .params
            .first()
            .and_then(|p| p.ty.as_ref())
            .and_then(|t| t.name())
            .is_some_and(api::is_event_class);
        if !registered.is_empty() || typed_event {
            info.event_param = f.params.first().map(|p| p.name.name.clone());
        }
        info.targets = registered
            .iter()
            .filter_map(|r| match &r.receiver {
                Receiver::Own(path) => match path.as_slice() {
                    [] => Some(None),
                    [name] => Some(Some(name.clone())),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        info
    }

    /// The parameters and body of a function declaration or expression.
    fn function(&mut self, f: &Function, mut info: FnInfo) {
        let mut scope = HashMap::new();
        let mut coercions = String::new();
        for p in &f.params {
            self.local_name(&p.name);
            let ty = p.ty.as_ref().and_then(|t| t.name()).map(str::to_owned);
            if let Some(t) = &p.ty {
                if t.name() == Some("uint") {
                    self.unsupported(t.span, "the type 'uint'", Tier::Two);
                }
                self.strip_type(t);
            }
            if p.rest {
                self.unsupported(p.span, "a rest parameter ('...')", Tier::Two);
            }
            if let Some(d) = &p.default {
                let span = Span::new(p.name.span.start, d.span.end);
                self.unsupported(span, "a default parameter value", Tier::Two);
            }
            let n = as2_ident(&p.name.name, true).unwrap_or_else(|| p.name.name.clone());
            if ty.as_deref() == Some("int") {
                coercions.push_str(&format!(" {n} = {n} | 0;"));
            } else if let Some(kind) = stores::Coerce::of(ty.as_deref()) {
                coercions.push_str(&kind.parameter(&n));
            }
            scope.insert(
                p.name.name.clone(),
                Local {
                    ty,
                    function: false,
                },
            );
        }
        if let Some(t) = &f.return_type {
            info.returns_int = t.name() == Some("int");
            if t.name() == Some("uint") {
                self.unsupported(t.span, "the type 'uint'", Tier::Two);
            }
            self.strip_type(t);
        }
        if let Some(name) = info.own_name.take() {
            scope.insert(
                name,
                Local {
                    ty: Some("Function".to_owned()),
                    function: true,
                },
            );
        }
        hoist(&f.body.body, &mut scope);
        if !coercions.is_empty() {
            self.edits.close(f.body.span.start + 1, coercions, 0);
        }
        self.scopes.push(scope);
        self.fns.push(info);
        let saved_gotos = self.path_gotos;
        for s in &f.body.body {
            self.stmt(s, Place::FnBody);
        }
        self.path_gotos = saved_gotos;
        self.fns.pop();
        self.scopes.pop();
    }

    // ---- Names ----

    /// What the bare name `name` refers to here.
    fn resolve(&self, name: &str) -> Res<'a> {
        for scope in self.scopes.iter().rev() {
            if let Some(local) = scope.get(name) {
                return Res::Local(local.clone());
            }
        }
        let tl = self.cx.tl;
        let mut named = self.cx.doc.declarations(tl, name).peekable();
        let first = named.peek().copied();
        if let Some(d) = named.find(|d| d.script == self.cx.script).or(first) {
            return Res::Timeline(d);
        }
        if tl.instances.contains_key(name) {
            return Res::Instance;
        }
        if let Some(m) = api::display_member(name) {
            return Res::Member(m);
        }
        if let Some(g) = api::global(name) {
            return Res::Global(g);
        }
        Res::Unknown
    }

    /// Whether we are in frame-level code (outside every function).
    fn frame_level(&self) -> bool {
        self.fns.is_empty()
    }

    /// Reports the use of a frame declaration that may not exist yet in
    /// AS2 (section 2.6).
    fn cross_frame(&mut self, id: &Ident, d: &Declaration) {
        let here = self.cx.frame();
        if d.script == self.cx.script || self.cross_reported.contains(&id.name) {
            return;
        }
        let declared_here = self
            .cx
            .doc
            .declarations(self.cx.tl, &id.name)
            .any(|x| x.script == self.cx.script);
        if declared_here {
            return;
        }
        let report = match d.kind {
            DeclKind::Function => d.frame != here,
            DeclKind::Var(_) => d.frame > here,
        };
        if !report {
            return;
        }
        self.cross_reported.insert(id.name.clone());
        let what = match d.kind {
            DeclKind::Function => "function",
            DeclKind::Var(_) => "variable",
        };
        let message = format!(
            "the {what} '{}' is declared on {} and used here on {}; in the translation it exists \
             only after {} has run",
            id.name,
            self.cx.frame_label(d.frame),
            self.cx.frame_label(here),
            self.cx.frame_label(d.frame),
        );
        self.warn(Code::CrossFrame, id.span, message);
    }

    /// A bare name used as a value.
    fn name_expr(&mut self, e: &Expr, id: &Ident) {
        match self.resolve(&id.name) {
            Res::Local(_) => self.local_name(id),
            Res::Timeline(d) => {
                self.cross_frame(id, d);
                self.ident_decl(id);
            }
            Res::Instance => self.instance_name(id),
            Res::Member(m) => self.own_member_read(e, id, m),
            Res::Global(Global::Unsupported(tier)) => {
                self.unsupported(id.span, format!("'{}'", id.name), tier);
            }
            Res::Global(_) => {}
            Res::Unknown => {
                if self.check_ident(id) && id.name.starts_with(|c: char| c.is_ascii_uppercase()) {
                    self.strict(
                        Code::UnknownName,
                        id.span,
                        format!(
                            "'{}' is neither declared here nor an ActionScript 3 name the \
                             translation knows",
                            id.name
                        ),
                    );
                }
                if let Some(name) = api::as2_name(&id.name) {
                    self.edits.replace(id.span, name);
                }
            }
        }
    }

    /// An instance name of the timeline used bare.
    fn instance_name(&mut self, id: &Ident) {
        if !self.check_ident(id) {
            return;
        }
        if api::is_as2_reserved(&id.name) {
            self.unsupported(
                id.span,
                format!(
                    "the instance name '{}', an ActionScript 2 reserved word,",
                    id.name
                ),
                Tier::Two,
            );
        }
    }

    /// A bare member of the timeline itself read as a value (`x`,
    /// `currentFrame`, `root` …).
    fn own_member_read(&mut self, e: &Expr, id: &Ident, m: Member) {
        match m {
            Member::Root => self.edits.replace(id.span, "_root"),
            Member::Parent => self.edits.replace(id.span, "_parent"),
            Member::Rename(n) | Member::ReadOnly(n) => self.edits.replace(id.span, n),
            Member::Scaled(n) => self.edits.replace(id.span, format!("({n} / 100)")),
            Member::CurrentFrame => {
                let own = self.own_target();
                self.after_goto(e, &own, "'currentFrame' here is still this frame in AS3");
                let text = self.current_frame_text("", self.cx.on_root());
                self.edits.replace(id.span, text);
            }
            Member::Same => {}
            Member::Enabled => {
                self.edits
                    .replace(id.span, format!("{}.isEnabled(this)", api::RUNTIME));
            }
            Member::Unsupported(tier) => {
                self.unsupported(id.span, format!("'{}'", id.name), tier);
            }
            Member::Nav(_) | Member::Listen | Member::Unlisten => {
                self.unsupported(
                    e.span,
                    format!("'{}' used as a value (a method closure)", id.name),
                    Tier::Two,
                );
            }
            Member::ButtonMode | Member::MouseChildren => {
                self.unsupported(id.span, format!("reading '{}'", id.name), Tier::Two);
            }
        }
    }

    /// `currentFrame` of a timeline as AS2 text, `prefix` being the
    /// receiver with its dot (empty when bare); `scene_relative` when the
    /// timeline is the root seen from its own scene script.
    fn current_frame_text(&self, prefix: &str, scene_relative: bool) -> String {
        let start = if scene_relative {
            self.cx.scene_start()
        } else {
            0
        };
        if start == 0 {
            format!("{prefix}_currentframe")
        } else {
            format!("({prefix}_currentframe - {start})")
        }
    }

    // ---- Receivers ----

    /// What an expression used as a receiver is.
    fn recv(&self, e: &Expr) -> Recv {
        match &e.kind {
            ExprKind::This => Recv::Own { this: true },
            ExprKind::Paren(inner) => self.recv(inner),
            ExprKind::Name(id) => match self.resolve(&id.name) {
                Res::Local(local) => self.typed(local.ty.as_deref(), &id.name, local.function),
                Res::Timeline(d) => match &d.kind {
                    DeclKind::Function => Recv::Typed("Function".to_owned()),
                    DeclKind::Var(ty) => self.typed(ty.as_deref(), &id.name, false),
                },
                Res::Instance => self.instance_recv(&self.cx.tl.timeline, &id.name),
                Res::Member(Member::Root) => Recv::Root,
                Res::Member(Member::Parent) => Recv::Parent,
                Res::Member(_) => Recv::Untyped,
                Res::Global(_) => Recv::Global(id.name.clone()),
                // An undeclared name used as a receiver is taken for a
                // stage instance (and reported as unknown); a capitalised
                // one for an unknown class.
                Res::Unknown if id.name.starts_with(|c: char| c.is_ascii_uppercase()) => {
                    Recv::Untyped
                }
                Res::Unknown => Recv::Display,
            },
            ExprKind::Member { object, name } => {
                let base = self.recv(object);
                match (&base, name.name.as_str()) {
                    (Recv::Own { .. }, "root") | (Recv::Root, "root") => Recv::Root,
                    (Recv::Own { .. }, "parent") => Recv::Parent,
                    (b, "root") if b.is_display() => Recv::Root,
                    (b, "parent") if b.is_display() => Recv::Display,
                    (Recv::EventParam, "target" | "currentTarget") => Recv::Display,
                    (b, member) if b.is_display() => match self.recv_timeline(b) {
                        Some(tl) => {
                            if self
                                .cx
                                .doc
                                .timelines
                                .get(&tl)
                                .is_some_and(|t| t.instances.contains_key(member))
                            {
                                self.instance_recv(&tl, member)
                            } else {
                                Recv::Untyped
                            }
                        }
                        None => Recv::Display,
                    },
                    _ => Recv::Untyped,
                }
            }
            ExprKind::Call { callee, args } if args.list.len() == 1 => match cast_class(callee) {
                Some(class) => self.cast_recv(&args.list[0], class),
                None => Recv::Untyped,
            },
            ExprKind::Binary {
                op: BinaryOp::As,
                left,
                right,
            } => match &right.kind {
                ExprKind::Name(class) => self.cast_recv(left, &class.name),
                _ => Recv::Untyped,
            },
            ExprKind::Index { object, .. } => {
                if self.recv(object).is_display() {
                    Recv::Display
                } else {
                    Recv::Untyped
                }
            }
            ExprKind::New { callee, .. } => match &callee.kind {
                ExprKind::Name(c) => Recv::Typed(c.name.clone()),
                _ => Recv::Untyped,
            },
            ExprKind::String(_) => Recv::Typed("String".to_owned()),
            ExprKind::Array(_) => Recv::Typed("Array".to_owned()),
            ExprKind::Object(_) => Recv::Typed("Object".to_owned()),
            ExprKind::Number(_) => Recv::Typed("Number".to_owned()),
            _ => Recv::Untyped,
        }
    }

    /// A receiver cast to `class`.
    fn cast_recv(&self, inner: &Expr, class: &str) -> Recv {
        let base = self.recv(inner);
        if class == "Object" || base.is_display() {
            return base;
        }
        if api::is_display_type(class) {
            Recv::Display
        } else {
            base
        }
    }

    /// A variable of type `ty`.
    fn typed(&self, ty: Option<&str>, name: &str, function: bool) -> Recv {
        if function {
            return Recv::Typed("Function".to_owned());
        }
        if self
            .fns
            .iter()
            .rev()
            .any(|f| f.event_param.as_deref() == Some(name))
        {
            return Recv::EventParam;
        }
        match ty {
            Some(t) if api::is_display_type(t) => Recv::Display,
            Some(t) if api::is_event_class(t) => Recv::EventParam,
            Some(t) => Recv::Typed(t.to_owned()),
            None => Recv::Untyped,
        }
    }

    /// A named instance of timeline `on`.
    fn instance_recv(&self, on: &TimelineRef, name: &str) -> Recv {
        let place = self
            .cx
            .doc
            .timelines
            .get(on)
            .and_then(|t| t.instance(name))
            .and_then(|p| p.first());
        match place {
            Some(p) => Recv::Instance {
                on: on.clone(),
                name: name.to_owned(),
                kind: p.kind,
                symbol: p.symbol.clone(),
            },
            None => Recv::Display,
        }
    }

    /// The timeline a display receiver shows, when known.
    fn recv_timeline(&self, r: &Recv) -> Option<TimelineRef> {
        match r {
            Recv::Own { .. } => Some(self.cx.tl.timeline.clone()),
            Recv::Root => Some(TimelineRef::Root),
            Recv::Instance { symbol, .. } => symbol.clone().map(TimelineRef::Symbol),
            Recv::Parent => {
                let TimelineRef::Symbol(me) = &self.cx.tl.timeline else {
                    return None;
                };
                let parents = self.cx.doc.symbol_parents.get(me)?;
                (parents.len() == 1).then(|| parents.iter().next().cloned())?
            }
            _ => None,
        }
    }

    /// Checks a bare name used as a display receiver: an unknown name, and
    /// an instance that is not on the script's frame.
    fn check_receiver_name(&mut self, e: &Expr) {
        let ExprKind::Name(id) = &e.kind else {
            if let ExprKind::Paren(inner) = &e.kind {
                self.check_receiver_name(inner);
            }
            return;
        };
        match self.resolve(&id.name) {
            Res::Instance => {
                if self.frame_level()
                    && !self.absent_reported.contains(&id.span.start)
                    && !self.cx.tl.instance_at(&id.name, self.cx.frame())
                {
                    self.warn(
                        Code::InstanceAbsent,
                        id.span,
                        format!(
                            "'{}' is not on this frame; AS3 stops this script here with error \
                             #1009, the translation carries on",
                            id.name
                        ),
                    );
                }
            }
            Res::Unknown => {
                if self.cx.tl.guide_instances.contains(&id.name) {
                    self.warn(
                        Code::InstanceAbsent,
                        id.span,
                        format!(
                            "'{}' is only on a guide layer, which is not published",
                            id.name
                        ),
                    );
                } else {
                    self.strict(
                        Code::UnknownInstance,
                        id.span,
                        format!("'{}' is not an instance name on this timeline", id.name),
                    );
                }
            }
            _ => {}
        }
    }
}

/// Whether a top-level statement runs (as opposed to declaring a frame
/// function, importing, or nothing).
fn runs(stmt: &Stmt) -> bool {
    !matches!(
        stmt.kind,
        StmtKind::Function(_) | StmtKind::Import(_) | StmtKind::Empty | StmtKind::Error
    )
}

/// The default-value guards (`if (n === undefined) n = 0;`, each followed
/// by a space) of the typed frame variables a top-level statement
/// declares, for a statement AS3 never runs: the variable still exists in
/// AS3, with its type's default value.
fn skipped_defaults(stmt: &Stmt) -> String {
    fn decls(stmt: &Stmt, out: &mut String) {
        let mut add = |decl: &VarDecl| {
            for d in &decl.decls {
                let ty = d.ty.as_ref().and_then(|t| t.name());
                if let Some(default) = api::default_value(ty) {
                    let name = api::as2_name(&d.name.name).unwrap_or_else(|| d.name.name.clone());
                    out.push_str(&format!("if ({name} === undefined) {name} = {default}; "));
                }
            }
        };
        match &stmt.kind {
            StmtKind::Var(decl)
            | StmtKind::For {
                init: Some(ForInit::Var(decl)),
                ..
            }
            | StmtKind::ForIn {
                left: ForInit::Var(decl),
                ..
            } => add(decl),
            StmtKind::Block(b) => {
                for s in &b.body {
                    decls(s, out);
                }
            }
            StmtKind::If {
                then, otherwise, ..
            } => {
                decls(then, out);
                if let Some(s) = otherwise {
                    decls(s, out);
                }
            }
            _ => {}
        }
    }
    let mut out = String::new();
    decls(stmt, &mut out);
    out
}

/// The AS2 spelling of an identifier that needs one.
fn as2_ident(name: &str, local: bool) -> Option<String> {
    if local {
        api::as2_local_name(name)
    } else {
        api::as2_name(name)
    }
}

/// The name a member chain is read from first: `x` in `x.a.b` and in
/// `this.x.a` (`None` when the chain starts elsewhere).
fn first_receiver(e: &Expr) -> Option<&Ident> {
    let (ExprKind::Member { object, .. } | ExprKind::Index { object, .. }) = &e.kind else {
        return None;
    };
    match &object.kind {
        ExprKind::Name(id) => Some(id),
        ExprKind::Member {
            object: inner,
            name,
        } if matches!(inner.kind, ExprKind::This) => Some(name),
        ExprKind::Member { .. } | ExprKind::Index { .. } => first_receiver(object),
        _ => None,
    }
}

/// Where a variable declaration sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VarPlace {
    /// A `var` statement.
    Statement,
    /// The initialiser of a `for` loop.
    ForInit,
    /// The left side of `for … in`.
    ForIn,
}

/// The class of a cast written as a call (`MovieClip(x)`, `Object(x)`).
fn cast_class(callee: &Expr) -> Option<&str> {
    match &callee.kind {
        ExprKind::Name(id)
            if api::is_display_type(&id.name)
                || id.name == "Object"
                || id.name == "SimpleButton" =>
        {
            Some(id.name.as_str())
        }
        _ => None,
    }
}

/// The names a function body declares, hoisted as AS3 does: variables
/// anywhere outside nested functions, and nested function declarations.
fn hoist(body: &[Stmt], scope: &mut HashMap<String, Local>) {
    struct Hoist<'s>(&'s mut HashMap<String, Local>);
    impl Visit for Hoist<'_> {
        fn visit_stmt(&mut self, stmt: &Stmt) {
            if let StmtKind::Function(f) = &stmt.kind {
                if let Some(name) = &f.name {
                    self.0.insert(
                        name.name.clone(),
                        Local {
                            ty: Some("Function".to_owned()),
                            function: true,
                        },
                    );
                }
                return;
            }
            walk_stmt(self, stmt);
        }
        fn visit_var_decl(&mut self, decl: &VarDecl) {
            for d in &decl.decls {
                self.0.entry(d.name.name.clone()).or_insert(Local {
                    ty: d.ty.as_ref().and_then(|t| t.name()).map(str::to_owned),
                    function: false,
                });
            }
        }
        fn visit_expr(&mut self, _expr: &Expr) {}
    }
    let mut h = Hoist(scope);
    for s in body {
        h.visit_stmt(s);
    }
}

/// Whether `e` can stand before `.member` or `(args)` without parentheses.
fn is_postfix_safe(e: &Expr) -> bool {
    matches!(
        e.kind,
        ExprKind::Name(_)
            | ExprKind::This
            | ExprKind::Member { .. }
            | ExprKind::Index { .. }
            | ExprKind::Call { .. }
            | ExprKind::Paren(_)
            | ExprKind::String(_)
            | ExprKind::Array(_)
            | ExprKind::Null
            | ExprKind::Bool(_)
    )
}

/// Whether `e` binds at least as tightly as an operator of precedence
/// `prec` on its left (so `e op x` needs no parentheses around `e`).
fn binds_at_least(e: &Expr, prec: u8) -> bool {
    match &e.kind {
        ExprKind::Binary { op, .. } => op.precedence() >= prec,
        ExprKind::Conditional { .. }
        | ExprKind::Assign { .. }
        | ExprKind::Sequence(_)
        | ExprKind::Function(_) => false,
        ExprKind::Unary { op, .. } => {
            !matches!(op, UnaryOp::Typeof | UnaryOp::Void | UnaryOp::Delete)
        }
        _ => true,
    }
}

/// Whether `e` needs no parentheses as the operand of any binary operator
/// (no binary, conditional, assignment or sequence at its top).
fn is_atomic(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Binary { .. }
        | ExprKind::Conditional { .. }
        | ExprKind::Assign { .. }
        | ExprKind::Sequence(_)
        | ExprKind::Function(_) => false,
        ExprKind::Unary { op, .. } => {
            !matches!(op, UnaryOp::Typeof | UnaryOp::Void | UnaryOp::Delete)
        }
        _ => true,
    }
}

/// Whether evaluating `e` can have no side effect (names, members of
/// names, literals).
fn is_pure(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Name(_)
        | ExprKind::This
        | ExprKind::Null
        | ExprKind::Bool(_)
        | ExprKind::Number(_)
        | ExprKind::String(_) => true,
        ExprKind::Member { object, .. } | ExprKind::Paren(object) => is_pure(object),
        _ => false,
    }
}

/// An AS2 string literal of `s`.
fn as2_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A number as AS2 source text.
fn number_text(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

/// The value of a numeric literal, also negated (`-3.5`).
fn literal_number(e: &Expr) -> Option<f64> {
    match &e.kind {
        ExprKind::Number(n) => Some(*n),
        ExprKind::Unary {
            op: UnaryOp::Neg,
            operand,
        } => literal_number(operand).map(|n| -n),
        ExprKind::Unary {
            op: UnaryOp::Plus,
            operand,
        } => literal_number(operand),
        ExprKind::Paren(inner) => literal_number(inner),
        _ => None,
    }
}

/// The value of a string literal, also in parentheses.
fn literal_string(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::String(s) => Some(s),
        ExprKind::Paren(inner) => literal_string(inner),
        _ => None,
    }
}

/// The AS3 value of a constant string expression: a string literal, or a
/// `+` of one with another constant string, a number literal, `true`,
/// `false` or `null`. Flash 8 and Rascal fold such an expression too, but
/// fold `!` of it with SWF 6 rules, so the translator decides those itself.
fn constant_string(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::String(s) => Some(s.clone()),
        ExprKind::Paren(inner) => constant_string(inner),
        ExprKind::Binary {
            op: BinaryOp::Add,
            left,
            right,
        } => {
            let (l, r) = (constant_string(left), constant_string(right));
            if l.is_none() && r.is_none() {
                return None;
            }
            let text = |side: Option<String>, e: &Expr| {
                side.or_else(|| match &unparen(e).kind {
                    ExprKind::Bool(b) => Some(b.to_string()),
                    ExprKind::Null => Some("null".to_owned()),
                    _ => literal_number(e).map(api::number_to_string),
                })
            };
            Some(text(l, left)? + &text(r, right)?)
        }
        _ => None,
    }
}

/// `e` without the parentheses around it.
fn unparen(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Paren(inner) => unparen(inner),
        _ => e,
    }
}
