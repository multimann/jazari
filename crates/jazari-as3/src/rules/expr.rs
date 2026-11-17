//! Expressions: member access on display objects, assignments, updates,
//! operators and `new` (sections 2.1 and 2.3).

use crate::Span;
use crate::api::{self, Global, Member, RUNTIME};
use crate::ast::*;
use crate::diag::{Code, Tier};
use crate::lex::Punct;
use crate::timeline::{InstanceKind, Receiver, TimelineRef};

use super::operands::{CompoundPlan, Operand};
use super::stores::Coerce;
use super::{
    FnInfo, Lowerer, Recv, Res, as2_string, binds_at_least, constant_string, is_atomic, is_pure,
    literal_number, number_text,
};

/// What an expression's value is used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ctx {
    /// The value is used.
    Value,
    /// Only whether it is true is used: a test, the operand of `!`, a
    /// `Boolean` store.
    Test,
    /// The value is dropped: an expression statement, so a few rules may
    /// rewrite it into a statement form.
    Stmt,
}

impl Lowerer<'_> {
    /// An expression whose value is used.
    pub(super) fn expr(&mut self, e: &Expr) {
        self.expr_in(e, Ctx::Value);
    }

    /// An expression statement (its value is dropped, so a few rules may
    /// rewrite it into a statement form).
    pub(super) fn expr_stmt(&mut self, e: &Expr) {
        self.expr_in(e, Ctx::Stmt);
    }

    /// An expression whose truth alone is used (section 2.7, pitfall 18:
    /// `<` and `>` need no conversion of an undefined result there).
    pub(super) fn expr_test(&mut self, e: &Expr) {
        self.expr_in(e, Ctx::Test);
    }

    fn expr_in(&mut self, e: &Expr, ctx: Ctx) {
        let stmt = ctx == Ctx::Stmt;
        self.depth += 1;
        match &e.kind {
            ExprKind::Name(id) => self.name_expr(e, id),
            ExprKind::This => {
                if self.fns.last().is_some_and(|f| f.anon_listener) {
                    self.warn(
                        Code::AnonThis,
                        e.span,
                        "'this' in a function-expression listener is the global object in AS3; \
                         the translation passes the timeline that registered the listener",
                    );
                }
            }
            ExprKind::Super => self.unsupported(e.span, "'super'", Tier::Out),
            ExprKind::Null | ExprKind::Bool(_) | ExprKind::String(_) => {}
            ExprKind::Number(n) => self.number_literal(e, *n),
            ExprKind::Regex { .. } => {
                self.unsupported(e.span, "a regular expression literal", Tier::Out);
            }
            ExprKind::Array(items) => self.array_literal(e, items),
            ExprKind::Object(props) => {
                self.trailing_comma(e.span);
                for p in props {
                    match &p.key {
                        PropKey::Ident(id) => self.member_name(id),
                        PropKey::String(key) => self.string_key(key),
                        PropKey::Number(_, span) => self.unsupported(
                            *span,
                            "a number as a key of an object literal",
                            Tier::Two,
                        ),
                    }
                    self.expr(&p.value);
                }
            }
            ExprKind::Function(f) => {
                self.function_expression_name(f);
                let info = FnInfo {
                    event_param: f
                        .params
                        .first()
                        .filter(|p| {
                            p.ty.as_ref()
                                .and_then(|t| t.name())
                                .is_some_and(api::is_event_class)
                        })
                        .map(|p| p.name.name.clone()),
                    own_name: f.name.as_ref().map(|n| n.name.clone()),
                    ..FnInfo::default()
                };
                self.function(f, info);
            }
            ExprKind::VectorLiteral { .. } | ExprKind::TypeArgs { .. } => {
                self.unsupported(e.span, "'Vector'", Tier::Three);
            }
            ExprKind::Paren(inner) => {
                let ctx = if ctx == Ctx::Test {
                    Ctx::Test
                } else {
                    Ctx::Value
                };
                self.expr_in(inner, ctx);
            }
            ExprKind::Member { object, name } => self.member(e, object, name),
            ExprKind::Index { object, index } => {
                self.wrap_new_object(object);
                self.expr(object);
                self.expr(index);
            }
            ExprKind::Call { callee, args } => {
                self.trailing_comma(args.span);
                self.call(e, callee, args, stmt);
            }
            ExprKind::New { callee, args } => {
                if let Some(a) = args {
                    self.trailing_comma(a.span);
                }
                self.new_expr(e, callee, args.as_ref());
            }
            ExprKind::Unary { op, operand } => match op {
                UnaryOp::Typeof => {
                    self.unsupported(e.span, "'typeof'", Tier::Two);
                    self.expr(operand);
                }
                UnaryOp::Plus => self.unary_plus(e, operand),
                UnaryOp::Not => self.logical_not(e, operand),
                UnaryOp::Neg => self.numeric_operand(operand, false),
                UnaryOp::BitNot => self.numeric_operand(operand, true),
                _ => self.expr(operand),
            },
            ExprKind::Update {
                op,
                prefix,
                operand,
            } => self.update(e, *op, *prefix, operand, stmt),
            ExprKind::Binary { op, left, right } => self.binary(e, *op, left, right, ctx),
            ExprKind::Assign { op, target, value } => self.assign(e, *op, target, value, stmt),
            ExprKind::Conditional {
                test,
                then,
                otherwise,
            } => {
                self.expr_test(test);
                let ctx = if ctx == Ctx::Test {
                    Ctx::Test
                } else {
                    Ctx::Value
                };
                self.expr_in(then, ctx);
                self.expr_in(otherwise, ctx);
            }
            ExprKind::Sequence(list) => {
                if !self.for_head {
                    self.unsupported(e.span, "the comma operator", Tier::Two);
                }
                for item in list {
                    if self.for_head {
                        self.expr_stmt(item);
                    } else {
                        self.expr(item);
                    }
                }
            }
            ExprKind::Error => {}
        }
        self.depth -= 1;
    }

    /// A comma right before the closing bracket of an argument list or an
    /// object literal (`span` ends with the bracket): the parser accepts
    /// it, but AS3's compiler does not, and neither does Rascal.
    fn trailing_comma(&mut self, span: Span) {
        if span.len() < 2 {
            return;
        }
        if let Some(comma) = self.punct_before(span.end - 1, crate::lex::Punct::Comma)
            && comma.start > span.start
        {
            self.error(
                Code::Syntax,
                comma,
                "a comma before the closing bracket is not ActionScript 3",
            );
        }
    }

    /// A number literal with leading zeros (`010`): AS3 reads it as a
    /// decimal number, Flash 8's compiler as an octal one, so it is
    /// written without them.
    fn number_literal(&mut self, e: &Expr, value: f64) {
        let text = self.text(e.span);
        let mut digits = text.bytes();
        if digits.next() == Some(b'0') && digits.next().is_some_and(|b| b.is_ascii_digit()) {
            let trimmed = text.trim_start_matches('0');
            let trimmed =
                if trimmed.is_empty() || !trimmed.starts_with(|c: char| c.is_ascii_digit()) {
                    format!("0{trimmed}")
                } else {
                    trimmed.to_owned()
                };
            let _ = value;
            self.edits.replace(e.span, trimmed);
        }
    }

    /// An array literal. AS2 has no holes (`[1, , 3]`) and no comma before
    /// the closing bracket (`[1, 2, ]`), which Flash 8's compiler rejects:
    /// a hole is written as `undefined`, which reads the same, and the
    /// last comma goes (AS3 ignores it).
    fn array_literal(&mut self, e: &Expr, items: &[Option<Expr>]) {
        // The commas between the brackets, outside nested brackets: the
        // item before comma k is item k.
        let mut commas = Vec::new();
        let mut depth = 0usize;
        let first = self.tokens.partition_point(|t| t.span.start < e.span.start);
        let last = self.tokens.partition_point(|t| t.span.end <= e.span.end);
        for t in self.tokens.get(first..last.max(first)).unwrap_or(&[]) {
            let crate::lex::TokenKind::Punct(p) = t.kind else {
                continue;
            };
            match p {
                Punct::LParen | Punct::LBracket | Punct::LBrace => depth += 1,
                Punct::RParen | Punct::RBracket | Punct::RBrace => {
                    depth = depth.saturating_sub(1);
                }
                Punct::Comma if depth == 1 => commas.push(t.span),
                _ => {}
            }
        }
        for (i, item) in items.iter().enumerate() {
            match item {
                Some(x) => self.expr(x),
                None => {
                    if let Some(comma) = commas.get(i) {
                        self.edits.open(comma.start, "undefined", self.depth);
                    }
                }
            }
        }
        if !items.is_empty()
            && commas.len() == items.len()
            && let Some(last) = commas.last()
        {
            self.edits.delete(*last);
        }
    }

    /// A quoted key of an object literal, which Flash 8's compiler rejects:
    /// written as a name when it is one AS2 can hold as it is, reported
    /// otherwise.
    fn string_key(&mut self, key: &StrLit) {
        let v = key.value.as_str();
        let name_like = v.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_' || c == '$')
            && v.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
        if name_like && api::as2_name(v).is_none() && !v.starts_with(api::RESERVED_PREFIX) {
            self.edits.replace(key.span, v);
        } else {
            self.unsupported(
                key.span,
                format!("the key {} of an object literal", self.quote(key.span)),
                Tier::Two,
            );
        }
    }

    /// The name of a function expression (`function g() {…}` as a value),
    /// which Flash 8's compiler rejects: dropped, or reported when the
    /// body calls the function by it.
    pub(super) fn function_expression_name(&mut self, f: &Function) {
        let Some(name) = &f.name else {
            return;
        };
        struct Uses<'n>(&'n str, bool);
        impl Visit for Uses<'_> {
            fn visit_expr(&mut self, e: &Expr) {
                if matches!(&e.kind, ExprKind::Name(id) if id.name == self.0) {
                    self.1 = true;
                }
                walk_expr(self, e);
            }
        }
        let mut uses = Uses(&name.name, false);
        for s in &f.body.body {
            uses.visit_stmt(s);
        }
        if uses.1 {
            self.unsupported(
                name.span,
                format!(
                    "a function expression that refers to itself by its name '{}'",
                    name.name
                ),
                Tier::Two,
            );
        } else {
            self.edits.delete(name.span);
        }
    }

    /// A member name after `.` or an object key: AS2 reserved words get
    /// the prefix.
    pub(super) fn member_name(&mut self, id: &Ident) {
        self.ident_decl(id);
    }

    /// `new X(a).m()`: Rascal reads `new (X(a).m)()`, so the `new` gets
    /// parentheses.
    pub(super) fn wrap_new_object(&mut self, object: &Expr) {
        if let ExprKind::New { args: Some(_), .. } = &object.kind {
            self.edits.wrap(object.span, "(", ")", self.depth);
        }
    }

    /// A receiver: checked when it is a bare name, then lowered.
    pub(super) fn receiver(&mut self, object: &Expr) {
        self.check_receiver_name(object);
        self.expr(object);
    }

    /// Whether `member` is a named instance of the timeline `recv` shows.
    pub(super) fn is_child(&self, recv: &Recv, member: &str) -> bool {
        self.recv_timeline(recv).is_some_and(|tl| {
            self.cx
                .doc
                .timelines
                .get(&tl)
                .is_some_and(|t| t.instances.contains_key(member))
        })
    }

    /// The scene the root is showing when a symbol timeline's script runs:
    /// known when the document has one scene, or when the symbol appears
    /// in one scene only. On the root, the script's own scene.
    pub(super) fn current_root_scene(&self) -> Option<usize> {
        if self.cx.on_root() {
            return self.cx.scene();
        }
        if self.cx.doc.scene_count() <= 1 {
            return Some(0);
        }
        let TimelineRef::Symbol(me) = &self.cx.tl.timeline else {
            return None;
        };
        let scenes = self.cx.doc.symbol_scenes.get(me)?;
        (scenes.len() == 1).then(|| scenes.iter().next().copied())?
    }

    // ---- Member access ----

    /// `object.name` read as a value.
    fn member(&mut self, e: &Expr, object: &Expr, name: &Ident) {
        if let ExprKind::Name(class) = &object.kind
            && let Res::Global(g) = self.resolve(&class.name)
        {
            self.static_member(e, class, name, g);
            return;
        }
        self.wrap_new_object(object);
        let recv = self.recv(object);
        if recv.is_display() {
            self.display_read(e, object, name, &recv);
            return;
        }
        match &recv {
            Recv::EventParam => match api::event_member(&name.name) {
                Some(Some(tier)) => {
                    self.unsupported(
                        name.span,
                        format!("the event property '{}'", name.name),
                        tier,
                    );
                }
                Some(None) if name.name == "target" => self.event_target(name),
                _ => {}
            },
            Recv::Typed(t) if t == "URLRequest" => {
                if matches!(
                    name.name.as_str(),
                    "method" | "data" | "contentType" | "requestHeaders"
                ) {
                    self.unsupported(
                        name.span,
                        format!("'URLRequest.{}'", name.name),
                        Tier::Three,
                    );
                }
            }
            Recv::Typed(t) if t == "Date" && api::is_date_accessor(&name.name) => {
                self.unsupported(name.span, format!("'Date.{}'", name.name), Tier::Two);
            }
            Recv::Untyped => self.untyped_display_member(object, name),
            _ => {}
        }
        self.expr(object);
        self.member_name(name);
    }

    /// `Class.member` on a global (`MouseEvent.CLICK`, `Math.PI` …).
    fn static_member(&mut self, e: &Expr, class: &Ident, name: &Ident, g: Global) {
        match g {
            Global::EventClass => {
                if let Some(ev) = api::event_constant(&class.name, &name.name) {
                    self.edits.replace(e.span, as2_string(ev.name));
                }
            }
            Global::Unsupported(tier) => {
                self.unsupported(e.span, format!("'{}.{}'", class.name, name.name), tier);
            }
            Global::Rule if class.name == "int" => {
                self.unsupported(e.span, format!("'int.{}'", name.name), Tier::Two);
            }
            Global::Rule if class.name == "SoundMixer" => {
                self.unsupported(e.span, format!("'SoundMixer.{}'", name.name), Tier::Three);
            }
            _ => self.member_name(name),
        }
    }

    /// A warning for a display property on a receiver of unknown type.
    fn untyped_display_member(&mut self, object: &Expr, name: &Ident) {
        let renamed = matches!(
            api::display_member(&name.name),
            Some(
                Member::Rename(_)
                    | Member::Scaled(_)
                    | Member::ReadOnly(_)
                    | Member::CurrentFrame
                    | Member::ButtonMode
                    | Member::MouseChildren
                    | Member::Enabled
            )
        );
        if renamed {
            self.warn(
                Code::ReceiverUnknown,
                name.span,
                format!(
                    "'{}' is left as written: the translation cannot tell whether '{}' is a \
                     display object (in ActionScript 2 its property is named differently)",
                    name.name,
                    self.quote(object.span)
                ),
            );
        }
    }

    /// `e.target` read in a listener whose target has nested clips: AS3
    /// gives the innermost child, the translation the listening object.
    fn event_target(&mut self, name: &Ident) {
        let Some(info) = self.fns.last() else {
            return;
        };
        let nested = info.targets.iter().any(|t| {
            let symbol = match t {
                None => match &self.cx.tl.timeline {
                    TimelineRef::Symbol(s) => Some(s.clone()),
                    TimelineRef::Root => None,
                },
                Some(n) => self
                    .cx
                    .tl
                    .instance(n)
                    .and_then(|p| p.first())
                    .and_then(|p| p.symbol.clone()),
            };
            symbol.is_some_and(|s| {
                self.cx
                    .doc
                    .timelines
                    .get(&TimelineRef::Symbol(s))
                    .is_some_and(|t| t.has_nested_clips())
            })
        });
        if nested {
            self.warn(
                Code::EventTarget,
                name.span,
                "'target' is the innermost clip under the mouse in AS3; the translation gives \
                 the object that listens (use 'currentTarget' to mean that object)",
            );
        }
    }

    /// `object.name` on a display object.
    fn display_read(&mut self, e: &Expr, object: &Expr, name: &Ident, recv: &Recv) {
        if self.is_child(recv, &name.name) {
            self.receiver(object);
            self.member_name(name);
            return;
        }
        match api::display_member(&name.name) {
            Some(Member::Rename(n) | Member::ReadOnly(n)) => {
                self.receiver(object);
                self.edits.replace(name.span, n);
            }
            Some(Member::Scaled(n)) => {
                self.receiver(object);
                self.edits.replace(name.span, n);
                self.edits.wrap(e.span, "(", " / 100)", self.depth);
            }
            Some(Member::CurrentFrame) => self.current_frame_member(e, object, name, recv),
            Some(Member::Root) => {
                if matches!(object.kind, ExprKind::This) {
                    self.edits.replace(e.span, "_root");
                } else {
                    self.receiver(object);
                    self.edits.replace(name.span, "_root");
                }
            }
            Some(Member::Parent) => {
                if matches!(object.kind, ExprKind::This) {
                    self.edits.replace(e.span, "_parent");
                } else {
                    self.receiver(object);
                    self.edits.replace(name.span, "_parent");
                }
            }
            Some(Member::Same) | None => {
                self.receiver(object);
                self.member_name(name);
            }
            Some(Member::Enabled) => {
                self.edits.open(
                    e.span.start,
                    format!("{}.isEnabled(", api::RUNTIME),
                    self.depth,
                );
                self.receiver(object);
                self.edits
                    .replace(Span::new(object.span.end, name.span.end), ")");
            }
            Some(Member::Unsupported(tier)) => {
                self.unsupported(name.span, format!("'{}'", name.name), tier);
                self.receiver(object);
            }
            Some(Member::Nav(_) | Member::Listen | Member::Unlisten) => {
                self.unsupported(
                    e.span,
                    format!("'{}' used as a value (a method closure)", name.name),
                    Tier::Two,
                );
                self.receiver(object);
            }
            Some(Member::ButtonMode | Member::MouseChildren) => {
                self.unsupported(name.span, format!("reading '{}'", name.name), Tier::Two);
                self.receiver(object);
            }
        }
    }

    /// `receiver.currentFrame`: within the scene on the root.
    fn current_frame_member(&mut self, e: &Expr, object: &Expr, name: &Ident, recv: &Recv) {
        if matches!(recv, Recv::Own { .. }) || (*recv == Recv::Root && self.cx.on_root()) {
            let own = self.own_target();
            self.after_goto(e, &own, "'currentFrame' here is still this frame in AS3");
        }
        let root_like = match recv {
            Recv::Own { .. } => self.cx.on_root(),
            Recv::Root => true,
            Recv::Parent => self.parents_are_root() == Some(true),
            _ => false,
        };
        self.receiver(object);
        self.edits.replace(name.span, "_currentframe");
        if !root_like {
            if matches!(recv, Recv::Parent)
                && self.parents_are_root().is_none()
                && self.cx.doc.scene_count() > 1
            {
                self.unsupported(
                    e.span,
                    "'parent.currentFrame' where the parent may be the root of several scenes",
                    Tier::Two,
                );
            }
            return;
        }
        match self.current_root_scene() {
            Some(scene) => {
                let start = self.cx.tl_root_scene_start(scene);
                if start > 0 {
                    self.edits
                        .wrap(e.span, "(", &format!(" - {start})"), self.depth);
                }
            }
            None => self.unsupported(
                e.span,
                "the root's 'currentFrame' from a symbol that appears in several scenes",
                Tier::Two,
            ),
        }
    }

    /// Whether the parent of this symbol timeline is the root: `Some(true)`
    /// when it is placed on scenes only, `Some(false)` when only on symbol
    /// timelines, `None` when mixed, unknown or on the root.
    pub(super) fn parents_are_root(&self) -> Option<bool> {
        let TimelineRef::Symbol(me) = &self.cx.tl.timeline else {
            return None;
        };
        let parents = self.cx.doc.symbol_parents.get(me)?;
        if parents.is_empty() {
            return None;
        }
        if parents.iter().all(|p| *p == TimelineRef::Root) {
            Some(true)
        } else if parents.iter().all(|p| *p != TimelineRef::Root) {
            Some(false)
        } else {
            None
        }
    }

    // ---- Stores ----

    /// The target of a store that has no value of its own here (`for (x
    /// in o)`).
    pub(super) fn store_target(&mut self, target: &Expr) {
        match &target.kind {
            ExprKind::Name(id) => match self.resolve(&id.name) {
                Res::Timeline(d) => {
                    self.cross_frame(id, d);
                    self.ident_decl(id);
                }
                Res::Member(Member::Rename(n)) => self.edits.replace(id.span, n),
                Res::Instance => self.instance_name(id),
                Res::Local(_) => self.local_name(id),
                _ => self.ident_decl(id),
            },
            ExprKind::Member { object, name } => {
                self.wrap_new_object(object);
                let recv = self.recv(object);
                if recv.is_display() && !self.is_child(&recv, &name.name) {
                    self.receiver(object);
                    match api::display_member(&name.name) {
                        Some(Member::Rename(n)) => self.edits.replace(name.span, n),
                        _ => self.member_name(name),
                    }
                } else {
                    self.expr(object);
                    self.member_name(name);
                }
            }
            _ => self.expr(target),
        }
    }

    fn assign(&mut self, e: &Expr, op: AssignOp, target: &Expr, value: &Expr, stmt: bool) {
        match op {
            AssignOp::And | AssignOp::Or => {
                self.unsupported(e.span, format!("'{}'", op.as_str()), Tier::Two);
            }
            AssignOp::UShr => self.unsupported(e.span, "'>>>='", Tier::Two),
            _ => {}
        }
        if let ExprKind::Member { object, name } = &target.kind
            && let ExprKind::Name(class) = &object.kind
            && let Res::Global(g) = self.resolve(&class.name)
        {
            if g != Global::EventClass {
                self.static_member(target, class, name, g);
            }
            self.expr(value);
            return;
        }
        match &target.kind {
            ExprKind::Name(id) => self.assign_name(e, op, id, value, stmt),
            ExprKind::Member { object, name } => {
                self.assign_member(e, op, target, object, name, value, stmt);
            }
            _ => {
                self.store_target(target);
                self.expr(value);
            }
        }
    }

    fn assign_name(&mut self, e: &Expr, op: AssignOp, id: &Ident, value: &Expr, stmt: bool) {
        let mut local_name = false;
        let ty = match self.resolve(&id.name) {
            Res::Local(local) => {
                self.local_name(id);
                local_name = true;
                local.ty
            }
            Res::Timeline(d) => {
                self.cross_frame(id, d);
                self.ident_decl(id);
                match &d.kind {
                    crate::timeline::DeclKind::Var(ty) => ty.clone(),
                    crate::timeline::DeclKind::Function => None,
                }
            }
            Res::Member(m) => {
                self.own_member_write(e, op, id, value, stmt, m);
                return;
            }
            Res::Instance => {
                self.instance_name(id);
                None
            }
            Res::Global(_) => None,
            Res::Unknown => {
                self.ident_decl(id);
                None
            }
        };
        let name = if local_name {
            api::as2_local_name(&id.name)
        } else {
            api::as2_name(&id.name)
        }
        .unwrap_or_else(|| id.name.clone());
        let coerce = Coerce::of(ty.as_deref());
        if let Some(kind) = coerce
            && op == AssignOp::Assign
        {
            self.coerced_store(kind, value);
            return;
        }
        let target = Operand::of_type(ty.as_deref());
        let plan = self.compound_plan(op, target, value);
        self.assigned_value(op, value, target, plan.plus);
        match ty.as_deref() {
            Some("int") => self.int_assign(e, op, &name, id.span.end, value, plan),
            Some("uint") => self.unsupported(e.span, "a store to a 'uint' variable", Tier::Two),
            _ => match coerce {
                Some(kind) => self.coerced_compound(kind, op, &name, id.span.end, value, plan),
                None if plan.plus => self.compound_plus(&name, id.span.end, value, "", ""),
                None => {}
            },
        }
    }

    /// A store to a bare member of the timeline (`x = 5`, `alpha = 0.5`).
    fn own_member_write(
        &mut self,
        e: &Expr,
        op: AssignOp,
        id: &Ident,
        value: &Expr,
        stmt: bool,
        m: Member,
    ) {
        match m {
            Member::Rename(n) => {
                self.edits.replace(id.span, n);
                self.expr(value);
            }
            Member::Scaled(n) => {
                self.edits.replace(id.span, n);
                self.expr(value);
                self.scaled_value(e, op, value);
            }
            Member::ButtonMode if stmt && op == AssignOp::Assign => {
                self.edits.replace(
                    Span::new(id.span.start, value.span.start),
                    format!("{}.buttonMode(this, ", api::RUNTIME),
                );
                self.expr(value);
                self.edits.close(value.span.end, ")", self.depth);
            }
            Member::MouseChildren if stmt && op == AssignOp::Assign => self.edits.delete(e.span),
            Member::Enabled if stmt && op == AssignOp::Assign => {
                self.edits.replace(
                    Span::new(id.span.start, value.span.start),
                    format!("{}.enabled(this, ", api::RUNTIME),
                );
                self.expr(value);
                self.edits.close(value.span.end, ")", self.depth);
            }
            Member::Same => self.expr(value),
            Member::Unsupported(tier) => {
                self.unsupported(id.span, format!("'{}'", id.name), tier);
                self.expr(value);
            }
            Member::ReadOnly(_) | Member::CurrentFrame => {
                self.read_only(id);
                self.expr(value);
            }
            Member::ButtonMode | Member::MouseChildren | Member::Enabled => {
                self.unsupported(
                    e.span,
                    format!("'{}' assigned inside an expression", id.name),
                    Tier::Two,
                );
                self.expr(value);
            }
            Member::Root | Member::Parent | Member::Nav(_) | Member::Listen | Member::Unlisten => {
                self.read_only(id);
                self.expr(value);
            }
        }
    }

    fn read_only(&mut self, id: &Ident) {
        self.error(
            Code::Unsupported,
            id.span,
            format!("'{}' is read-only in ActionScript 3", id.name),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn assign_member(
        &mut self,
        e: &Expr,
        op: AssignOp,
        target: &Expr,
        object: &Expr,
        name: &Ident,
        value: &Expr,
        stmt: bool,
    ) {
        self.wrap_new_object(object);
        let recv = self.recv(object);
        if !recv.is_display() || self.is_child(&recv, &name.name) {
            match &recv {
                Recv::Untyped => self.untyped_display_member(object, name),
                Recv::Typed(t)
                    if t == "URLRequest"
                        && matches!(
                            name.name.as_str(),
                            "method" | "data" | "contentType" | "requestHeaders"
                        ) =>
                {
                    self.unsupported(
                        name.span,
                        format!("'URLRequest.{}'", name.name),
                        Tier::Three,
                    );
                }
                _ => {}
            }
            if recv.is_display() {
                self.receiver(object);
            } else {
                self.expr(object);
            }
            self.member_name(name);
            self.assigned_value(op, value, Operand::Unknown, false);
            return;
        }
        match api::display_member(&name.name) {
            Some(Member::Rename(n)) => {
                self.receiver(object);
                self.edits.replace(name.span, n);
                self.assigned_value(op, value, Operand::Unknown, false);
            }
            Some(Member::Scaled(n)) => {
                self.receiver(object);
                self.edits.replace(name.span, n);
                self.assigned_value(op, value, Operand::Unknown, false);
                self.scaled_value(e, op, value);
            }
            Some(Member::ButtonMode) if stmt && op == AssignOp::Assign => {
                self.edits.open(
                    target.span.start,
                    format!("{}.buttonMode(", api::RUNTIME),
                    self.depth,
                );
                self.receiver(object);
                self.edits
                    .replace(Span::new(object.span.end, value.span.start), ", ");
                self.assigned_value(op, value, Operand::Unknown, false);
                self.edits.close(value.span.end, ")", self.depth);
            }
            Some(Member::MouseChildren) if stmt && op == AssignOp::Assign => {
                self.edits.delete(e.span);
            }
            Some(Member::Enabled) if stmt && op == AssignOp::Assign => {
                self.disabled_button(recv.clone(), name);
                self.edits.open(
                    target.span.start,
                    format!("{}.enabled(", api::RUNTIME),
                    self.depth,
                );
                self.receiver(object);
                self.edits
                    .replace(Span::new(object.span.end, value.span.start), ", ");
                self.assigned_value(op, value, Operand::Unknown, false);
                self.edits.close(value.span.end, ")", self.depth);
            }
            Some(Member::ButtonMode | Member::MouseChildren | Member::Enabled) => {
                self.unsupported(
                    e.span,
                    format!("'{}' assigned inside an expression", name.name),
                    Tier::Two,
                );
                self.receiver(object);
                self.assigned_value(op, value, Operand::Unknown, false);
            }
            Some(Member::Same) | None => {
                self.receiver(object);
                self.member_name(name);
                self.assigned_value(op, value, Operand::Unknown, false);
            }
            Some(Member::Unsupported(tier)) => {
                self.unsupported(name.span, format!("'{}'", name.name), tier);
                self.receiver(object);
                self.assigned_value(op, value, Operand::Unknown, false);
            }
            Some(_) => {
                self.read_only(name);
                self.receiver(object);
                self.assigned_value(op, value, Operand::Unknown, false);
            }
        }
    }

    /// `button.enabled = …` on a button that has listeners: AS3 keeps
    /// calling them, and so does the translation, which leaves AS2's
    /// `enabled` on; but then the AS2 button shows its over and down
    /// states, which a disabled AS3 button does not.
    fn disabled_button(&mut self, recv: Recv, name: &Ident) {
        let Recv::Instance {
            kind: InstanceKind::Button,
            name: button,
            on,
            ..
        } = recv
        else {
            return;
        };
        let listened = self.cx.doc.timelines.get(&on).is_some_and(|tl| {
            tl.registrations
                .iter()
                .any(|r| r.receiver == Receiver::Own(vec![button.clone()]))
        });
        if listened {
            self.warn(
                Code::ApproxEvent,
                name.span,
                format!(
                    "AS3 keeps calling the listeners of a disabled button, and so does the \
                     translation, but '{button}' then still shows its over and down states"
                ),
            );
        }
    }

    /// The value of a store to a scaled property (`alpha`, `scaleX`,
    /// `scaleY`): AS2 counts in percent.
    fn scaled_value(&mut self, e: &Expr, op: AssignOp, value: &Expr) {
        match op {
            AssignOp::Assign | AssignOp::Add | AssignOp::Sub | AssignOp::Mod => {
                if is_atomic(value) {
                    self.edits.close(value.span.end, " * 100", self.depth);
                } else {
                    self.edits.wrap(value.span, "(", ") * 100", self.depth);
                }
            }
            AssignOp::Mul | AssignOp::Div => {}
            _ => self.unsupported(
                e.span,
                format!("'{}' on a property counted from 0 to 1", op.as_str()),
                Tier::Two,
            ),
        }
    }

    /// A store `op` of `value` to the `int` variable `name` (whose target
    /// ends at `target_end`): AS3 truncates to a 32-bit integer. A sum
    /// that may be a string is read with `Runtime.num` first: `| 0` reads
    /// a string as `Number()` does.
    fn int_assign(
        &mut self,
        e: &Expr,
        op: AssignOp,
        name: &str,
        target_end: usize,
        value: &Expr,
        plan: CompoundPlan,
    ) {
        if plan.plus {
            self.compound_plus(name, target_end, value, &format!("{RUNTIME}.num("), ") | 0");
            return;
        }
        let binary = match op {
            AssignOp::Assign => {
                self.int_store(value);
                return;
            }
            AssignOp::Add => BinaryOp::Add,
            AssignOp::Sub => BinaryOp::Sub,
            AssignOp::Mul => BinaryOp::Mul,
            AssignOp::Div => BinaryOp::Div,
            AssignOp::Mod => BinaryOp::Mod,
            // Bitwise results are 32-bit integers already.
            _ => return,
        };
        let Some(op_span) = self
            .token_after(target_end)
            .map(|i| self.tokens[i].span)
            .filter(|s| s.end <= value.span.start)
        else {
            return;
        };
        let _ = e;
        let inner = binds_at_least(value, binary.precedence() + 1);
        let open = if inner { "" } else { "(" };
        let close = if inner { ") | 0" } else { ")) | 0" };
        let sum = if binary == BinaryOp::Add && self.operand(value).is_text() {
            format!("{RUNTIME}.num(")
        } else {
            "(".to_owned()
        };
        self.edits.replace(
            Span::new(op_span.start, value.span.start),
            format!("= {sum}{name} {} {open}", binary.as_str()),
        );
        self.edits.close(value.span.end, close, self.depth);
    }

    /// The value stored into an `int` (`= v`, an initialiser): `(v) | 0`, a
    /// literal folded.
    pub(super) fn int_store(&mut self, value: &Expr) {
        self.int_store_in(value, false);
    }

    /// [`int_store`](Self::int_store); a returned value (`whole`) is put in
    /// parentheses as a whole, since Rascal rejects `return (v) | 0;`.
    pub(super) fn int_store_in(&mut self, value: &Expr, whole: bool) {
        if let Some(n) = literal_number(value) {
            let v = api::to_int32(n);
            if f64::from(v) != n || (n == 0.0 && n.is_sign_negative()) {
                let text = number_text(f64::from(v));
                self.edits.replace(value.span, text);
            }
            return;
        }
        if let ExprKind::Call { callee, .. } = &value.kind
            && let ExprKind::Name(id) = &callee.kind
            && id.name == "int"
            && matches!(self.resolve("int"), Res::Global(_))
        {
            return;
        }
        // A string: `| 0` reads it as `Number()` does (`" 12 "` is 0, AS3
        // stores 12), so it is read with `Runtime.num` first; a constant
        // one is converted here.
        let text = self.operand(value).is_text();
        if text
            && let Some(n) = constant_string(value).and_then(|s| api::string_to_number_folded(&s))
        {
            let v = number_text(f64::from(api::to_int32(n)));
            let v = if v.starts_with('-') {
                format!("({v})")
            } else {
                v
            };
            self.edits.replace(value.span, v);
            return;
        }
        let (open, close) = match (is_atomic(value) || text, whole) {
            (true, false) => ("", " | 0"),
            (false, false) => ("(", ") | 0"),
            (true, true) => ("(", " | 0)"),
            (false, true) => ("((", ") | 0)"),
        };
        let open = if text {
            format!("{open}{RUNTIME}.num(")
        } else {
            open.to_owned()
        };
        let close = if text {
            format!("){close}")
        } else {
            close.to_owned()
        };
        self.edits.wrap(value.span, &open, &close, self.depth);
    }

    fn update(&mut self, e: &Expr, op: UpdateOp, prefix: bool, operand: &Expr, stmt: bool) {
        if stmt && self.typed_update(e, op, operand) {
            return;
        }
        // The value of `v++` is the old value as a number in AS3, the old
        // value as it was in AS2 (Flash 8 and Rascal alike: `"5"` stays a
        // string).
        if !stmt && !prefix && !self.is_number(operand) {
            self.edits
                .wrap(e.span, &format!("{RUNTIME}.num("), ")", self.depth);
        }
        let step = match op {
            UpdateOp::Inc => "+= 100",
            UpdateOp::Dec => "-= 100",
        };
        match &operand.kind {
            ExprKind::Name(id) => match self.resolve(&id.name) {
                Res::Member(Member::Scaled(n)) => {
                    if stmt {
                        self.edits.replace(e.span, format!("{n} {step}"));
                    } else {
                        self.scaled_update_value(e, &id.name);
                    }
                }
                Res::Member(Member::Rename(n)) => self.edits.replace(id.span, n),
                Res::Member(Member::Same) => {}
                Res::Member(Member::Unsupported(tier)) => {
                    self.unsupported(id.span, format!("'{}'", id.name), tier);
                }
                Res::Member(_) => self.read_only(id),
                Res::Local(local) => {
                    if local.ty.as_deref() == Some("uint") {
                        self.unsupported(e.span, "a store to a 'uint' variable", Tier::Two);
                    }
                    self.local_name(id);
                }
                Res::Timeline(d) => {
                    if d.kind == crate::timeline::DeclKind::Var(Some("uint".to_owned())) {
                        self.unsupported(e.span, "a store to a 'uint' variable", Tier::Two);
                    }
                    self.cross_frame(id, d);
                    self.ident_decl(id);
                }
                Res::Instance => self.instance_name(id),
                Res::Global(_) | Res::Unknown => self.ident_decl(id),
            },
            ExprKind::Member { object, name } => {
                self.wrap_new_object(object);
                let recv = self.recv(object);
                if !recv.is_display() || self.is_child(&recv, &name.name) {
                    if recv == Recv::Untyped {
                        self.untyped_display_member(object, name);
                    }
                    self.expr(object);
                    self.member_name(name);
                    return;
                }
                match api::display_member(&name.name) {
                    Some(Member::Scaled(n)) => {
                        if !stmt {
                            self.scaled_update_value(e, &name.name);
                            self.receiver(object);
                            return;
                        }
                        self.receiver(object);
                        self.edits.replace(name.span, n);
                        let op_token = if prefix {
                            self.token_after(e.span.start)
                        } else {
                            self.token_before(e.span.end)
                        };
                        if let Some(i) = op_token {
                            self.edits.delete(self.tokens[i].span);
                        }
                        self.edits
                            .close(operand.span.end, format!(" {step}"), self.depth);
                    }
                    Some(Member::Rename(n)) => {
                        self.receiver(object);
                        self.edits.replace(name.span, n);
                    }
                    Some(Member::Same) | None => {
                        self.receiver(object);
                        self.member_name(name);
                    }
                    Some(Member::Unsupported(tier)) => {
                        self.unsupported(name.span, format!("'{}'", name.name), tier);
                        self.receiver(object);
                    }
                    Some(_) => {
                        self.read_only(name);
                        self.receiver(object);
                    }
                }
            }
            _ => self.store_target(operand),
        }
    }

    fn scaled_update_value(&mut self, e: &Expr, name: &str) {
        self.unsupported(
            e.span,
            format!("'++' or '--' on '{name}' inside an expression"),
            Tier::Two,
        );
    }

    // ---- Operators ----

    /// `+v`, AS3's conversion to a number. Flash 8 and Rascal compile a
    /// unary plus to nothing (`+"5" + 1` is "51" in AS2), so a literal is
    /// converted here and a value that may be no number goes through
    /// `Runtime.num`.
    fn unary_plus(&mut self, e: &Expr, operand: &Expr) {
        if let Some(text) = self.folded(Coerce::Number, operand) {
            let text = if text.starts_with('-') {
                format!("({text})")
            } else {
                text
            };
            self.edits.replace(e.span, text);
            return;
        }
        if !self.is_number(operand) {
            self.edits.replace(
                Span::new(e.span.start, operand.span.start),
                format!("{RUNTIME}.num("),
            );
            self.edits.close(operand.span.end, ")", self.depth);
        }
        self.expr(operand);
    }

    /// `!v`. Flash 8 and Rascal fold `!` of a constant string with SWF 6
    /// rules (`!"x"` is true there, as `"x"` reads as NaN), where AS3 is
    /// false for any non-empty string: such a constant is decided here.
    fn logical_not(&mut self, e: &Expr, operand: &Expr) {
        if let Some(s) = constant_string(operand) {
            self.edits.replace(e.span, s.is_empty().to_string());
            return;
        }
        self.expr_test(operand);
    }

    fn binary(&mut self, e: &Expr, op: BinaryOp, left: &Expr, right: &Expr, ctx: Ctx) {
        match op {
            BinaryOp::Eq | BinaryOp::NotEq | BinaryOp::StrictEq | BinaryOp::StrictNotEq
                if self.is_nan(left) || self.is_nan(right) =>
            {
                self.nan_compare(e, op, left, right);
            }
            BinaryOp::Eq | BinaryOp::NotEq => self.equality(e, op, left, right),
            BinaryOp::Lt | BinaryOp::Gt | BinaryOp::LtEq | BinaryOp::GtEq => {
                self.relational(e, op, left, right, ctx);
            }
            BinaryOp::Add => self.plus(e, left, right),
            BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod => {
                self.numeric_operand(left, false);
                self.numeric_operand(right, false);
            }
            BinaryOp::Shl
            | BinaryOp::Shr
            | BinaryOp::BitAnd
            | BinaryOp::BitOr
            | BinaryOp::BitXor => {
                self.numeric_operand(left, true);
                self.numeric_operand(right, true);
            }
            // `a && b` gives one of its operands: in a test or a statement
            // only their truth is used.
            BinaryOp::And | BinaryOp::Or => {
                let ctx = if ctx == Ctx::Value {
                    Ctx::Value
                } else {
                    Ctx::Test
                };
                self.expr_in(left, ctx);
                self.expr_in(right, ctx);
            }
            BinaryOp::Is => {
                self.unsupported(e.span, "'is'", Tier::Two);
                self.expr(left);
            }
            BinaryOp::As => {
                self.expr(left);
                self.edits.delete(Span::new(left.span.end, e.span.end));
            }
            BinaryOp::Instanceof => {
                if let ExprKind::Name(class) = &right.kind
                    && matches!(self.resolve(&class.name), Res::Global(_))
                    && !matches!(
                        class.name.as_str(),
                        "MovieClip"
                            | "TextField"
                            | "Object"
                            | "Array"
                            | "Date"
                            | "Error"
                            | "Function"
                    )
                {
                    self.unsupported(e.span, format!("'instanceof {}'", class.name), Tier::Two);
                }
                self.expr(left);
                self.expr(right);
            }
            BinaryOp::UShr => {
                self.unsupported(e.span, "'>>>'", Tier::Two);
                self.expr(left);
                self.expr(right);
            }
            BinaryOp::In => {
                self.unsupported(e.span, "the 'in' operator", Tier::Two);
                self.expr(left);
                self.expr(right);
            }
            _ => {
                self.expr(left);
                self.expr(right);
            }
        }
    }

    /// `a <= b` and `a >= b` with a side that may be NaN or no number. A
    /// comparison with NaN (or undefined, or a string that is no number)
    /// is false in AS3; AVM1's `<` and `>` give undefined, and Flash 8 and
    /// Rascal compile `a <= b` as `!(a > b)`, which is then true (Flash 8
    /// oracle: `NaN <= 1` traces true). `(a > b === false)` and
    /// `(a < b === false)` keep AS3's answer, with each side evaluated
    /// once, in order. The caller lowers the operands.
    pub(super) fn ordered_compare(&mut self, e: &Expr, op: BinaryOp, left: &Expr, right: &Expr) {
        let flipped = if op == BinaryOp::LtEq { ">" } else { "<" };
        if let Some(op_span) = self
            .token_after(left.span.end)
            .map(|i| self.tokens[i].span)
            .filter(|s| s.end <= right.span.start)
        {
            self.edits.open(e.span.start, "(", self.depth);
            self.edits.replace(op_span, flipped);
            self.edits.close(e.span.end, " === false)", self.depth);
        }
    }

    /// Whether `e` is a number that is never NaN, in AS3 or in AS2: a
    /// number literal, an `int` or `uint` variable, `int(…)`, a bitwise
    /// result, a display object's numeric property, and sums, differences
    /// and products of those.
    pub(super) fn never_nan(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Number(n) => !n.is_nan(),
            ExprKind::Paren(inner) => self.never_nan(inner),
            ExprKind::Unary { op, operand } => match op {
                UnaryOp::Neg | UnaryOp::Plus => self.never_nan(operand),
                UnaryOp::BitNot => true,
                _ => false,
            },
            ExprKind::Binary { op, left, right } => match op {
                BinaryOp::Shl
                | BinaryOp::Shr
                | BinaryOp::UShr
                | BinaryOp::BitAnd
                | BinaryOp::BitOr
                | BinaryOp::BitXor => true,
                BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul => {
                    self.never_nan(left) && self.never_nan(right)
                }
                _ => false,
            },
            ExprKind::Name(id) => match self.resolve(&id.name) {
                Res::Local(local) => matches!(local.ty.as_deref(), Some("int" | "uint")),
                Res::Timeline(d) => matches!(
                    &d.kind,
                    crate::timeline::DeclKind::Var(Some(ty)) if ty == "int" || ty == "uint"
                ),
                Res::Member(_) => self.is_numeric(e),
                _ => false,
            },
            ExprKind::Member { .. } => self.is_numeric(e),
            ExprKind::Call { callee, .. } => matches!(&callee.kind, ExprKind::Name(id)
                if id.name == "int" && matches!(self.resolve("int"), Res::Global(_))),
            _ => false,
        }
    }

    fn is_nan(&self, e: &Expr) -> bool {
        matches!(&e.kind, ExprKind::Name(id) if id.name == "NaN" && matches!(self.resolve("NaN"), Res::Global(_)))
    }

    /// `x == NaN` is always false in AS3 (and `x != NaN` always true);
    /// AVM1 finds NaN equal to NaN. The translation keeps AS3's answer.
    fn nan_compare(&mut self, e: &Expr, op: BinaryOp, left: &Expr, right: &Expr) {
        let equal = matches!(op, BinaryOp::Eq | BinaryOp::StrictEq);
        let answer = if equal { "false" } else { "true" };
        let other = if self.is_nan(left) { right } else { left };
        if is_pure(other) {
            self.edits.replace(e.span, answer);
            return;
        }
        let tail = if equal {
            " == undefined && false)"
        } else {
            " == undefined || true)"
        };
        self.expr(other);
        if self.is_nan(right) {
            self.edits
                .replace(Span::new(left.span.end, right.span.end), tail);
            self.edits.open(e.span.start, "(", self.depth);
        } else {
            self.edits
                .replace(Span::new(left.span.start, right.span.start), "(");
            self.edits.close(right.span.end, tail, self.depth);
        }
    }

    // ---- new ----

    fn new_expr(&mut self, e: &Expr, callee: &Expr, args: Option<&Args>) {
        let class = match &callee.kind {
            ExprKind::Name(id) => Some(id),
            ExprKind::Member { name, object } if is_path(object) => Some(name),
            _ => None,
        };
        let Some(class) = class else {
            self.expr(callee);
            self.args_of(args);
            return;
        };
        let shadowed = matches!(callee.kind, ExprKind::Name(_))
            && matches!(self.resolve(&class.name), Res::Local(_) | Res::Timeline(_));
        if shadowed {
            self.expr(callee);
            self.args_of(args);
            return;
        }
        let new_what = format!("'new {}'", class.name);
        match api::global(&class.name) {
            Some(Global::Rule) if class.name == "URLRequest" => self.url_request(e, args),
            Some(Global::SameClass) => {
                if args.is_none() {
                    self.edits.close(callee.span.end, "()", self.depth);
                }
                self.args_of(args);
            }
            Some(Global::DisplayClass) => {
                self.unsupported(
                    e.span,
                    format!("{new_what} (display-list programming)"),
                    Tier::Out,
                );
            }
            Some(Global::EventClass) => self.unsupported(e.span, new_what, Tier::Two),
            Some(Global::Unsupported(tier)) => self.unsupported(e.span, new_what, tier),
            Some(_) => self.unsupported(e.span, new_what, Tier::Two),
            None => {
                let symbol_class = self.cx.doc.timelines.keys().any(|t| match t {
                    TimelineRef::Symbol(s) => s.rsplit('/').next() == Some(class.name.as_str()),
                    TimelineRef::Root => false,
                });
                let what = if symbol_class {
                    format!("{new_what} (a library symbol created in code)")
                } else {
                    format!("{new_what} (a class outside the translated set)")
                };
                self.unsupported(e.span, what, Tier::Out);
            }
        }
    }

    pub(super) fn args_of(&mut self, args: Option<&Args>) {
        for a in args.iter().flat_map(|a| &a.list) {
            self.expr(a);
        }
    }

    /// `new URLRequest(u)` becomes `{url: u}`: AS2 has no such class, and
    /// `getURL` takes the address itself. At the start of a statement the
    /// object is put in parentheses, where a `{` would open a block.
    fn url_request(&mut self, e: &Expr, args: Option<&Args>) {
        let (open, close) = if self.statement_start == Some(e.span.start) {
            ("({url: ", "})")
        } else {
            ("{url: ", "}")
        };
        match args.map(|a| a.list.as_slice()) {
            Some([u]) => {
                self.edits
                    .replace(Span::new(e.span.start, u.span.start), open);
                self.expr(u);
                self.edits.replace(Span::new(u.span.end, e.span.end), close);
            }
            Some([]) | None => self.edits.replace(e.span, format!("{open}null{close}")),
            Some(_) => {
                self.unsupported(e.span, "'new URLRequest' with several arguments", Tier::Out)
            }
        }
    }
}

/// Whether `e` is a dotted path of names (`flash.net`).
fn is_path(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Name(_) => true,
        ExprKind::Member { object, .. } => is_path(object),
        _ => false,
    }
}
