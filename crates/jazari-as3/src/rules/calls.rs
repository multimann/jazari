//! Calls: dispatch to the navigation and listener rules, casts, and the
//! functions with a rule of their own (`trace`, `int`, `Boolean`,
//! `navigateToURL`, `Math.min`/`max`, `SoundMixer.stopAll`).

use crate::Span;
use crate::api::{self, Global, Member};
use crate::ast::*;
use crate::diag::{Code, Tier};
use crate::lex::Punct;

use super::{
    Lowerer, Recv, Res, binds_at_least, cast_class, constant_string, is_postfix_safe,
    literal_number, number_text,
};

impl Lowerer<'_> {
    pub(super) fn call(&mut self, e: &Expr, callee: &Expr, args: &Args, stmt: bool) {
        match &callee.kind {
            ExprKind::Name(id) => self.call_name(e, callee, id, args, stmt),
            ExprKind::Member { object, name } => {
                self.call_member(e, callee, object, name, args, stmt);
            }
            _ => {
                self.wrap_new_object(callee);
                self.expr(callee);
                self.args(args);
            }
        }
    }

    pub(super) fn args(&mut self, args: &Args) {
        for a in &args.list {
            self.expr(a);
        }
    }

    fn call_name(&mut self, e: &Expr, callee: &Expr, id: &Ident, args: &Args, stmt: bool) {
        match self.resolve(&id.name) {
            Res::Local(_) => {
                self.local_name(id);
                self.args(args);
            }
            Res::Timeline(d) => {
                self.cross_frame(id, d);
                self.ident_decl(id);
                if api::is_as2_special(&id.name) {
                    // A bare call would compile to AS2's dedicated action.
                    self.edits.open(id.span.start, "this.", self.depth);
                }
                self.args(args);
            }
            Res::Instance => {
                self.instance_name(id);
                self.args(args);
            }
            Res::Member(m) => match m {
                Member::Nav(nav) => self.nav(e, None, callee, nav, args, stmt),
                Member::Listen => self.listen(e, None, callee, args, true),
                Member::Unlisten => self.listen(e, None, callee, args, false),
                Member::Unsupported(tier) => {
                    self.unsupported(callee.span, format!("'{}()'", id.name), tier);
                    self.args(args);
                }
                _ => {
                    self.own_member_read(callee, id, m);
                    self.args(args);
                }
            },
            Res::Global(g) => self.call_global(e, callee, id, g, args),
            Res::Unknown => {
                if self.check_ident(id) {
                    self.strict(
                        Code::UnknownName,
                        id.span,
                        format!(
                            "'{}()' calls a function that is neither declared on this timeline \
                             nor an ActionScript 3 function the translation knows",
                            id.name
                        ),
                    );
                }
                if let Some(name) = api::as2_local_name(&id.name) {
                    self.edits.replace(id.span, name);
                }
                self.args(args);
            }
        }
    }

    fn call_global(&mut self, e: &Expr, callee: &Expr, id: &Ident, g: Global, args: &Args) {
        if args.list.len() == 1 && cast_class(callee).is_some() {
            self.cast_call(e, &args.list[0]);
            return;
        }
        match (g, id.name.as_str()) {
            (Global::Rule, "trace") => self.trace(args),
            (Global::Rule, "int") => self.int_call(e, args),
            (Global::Rule, "Boolean") => self.boolean_call(e, args),
            (Global::Rule, "navigateToURL") => self.navigate(e, callee, args),
            (Global::Unsupported(tier), name) => {
                self.unsupported(callee.span, format!("'{name}()'"), tier);
                self.args(args);
            }
            (Global::EventClass | Global::Rule | Global::DisplayClass, name) => {
                self.unsupported(
                    e.span,
                    format!("'{name}()' called as a function"),
                    Tier::Two,
                );
                self.args(args);
            }
            (Global::Same | Global::SameClass, _) => self.args(args),
        }
    }

    /// `MovieClip(x)`, `SimpleButton(x)`, `Object(x)`: a cast, so `x`.
    fn cast_call(&mut self, e: &Expr, inner: &Expr) {
        if is_postfix_safe(inner) {
            self.edits.delete(Span::new(e.span.start, inner.span.start));
            self.edits.delete(Span::new(inner.span.end, e.span.end));
        } else {
            self.edits
                .replace(Span::new(e.span.start, inner.span.start), "(");
        }
        self.expr(inner);
    }

    fn call_member(
        &mut self,
        e: &Expr,
        callee: &Expr,
        object: &Expr,
        name: &Ident,
        args: &Args,
        stmt: bool,
    ) {
        if let ExprKind::Name(class) = &object.kind
            && let Res::Global(g) = self.resolve(&class.name)
        {
            self.static_call(e, callee, class, name, g, args);
            return;
        }
        self.wrap_new_object(object);
        let recv = self.recv(object);
        let callable = recv.is_display() || matches!(recv, Recv::Untyped);
        if callable && !self.is_child(&recv, &name.name) {
            match api::display_member(&name.name) {
                Some(Member::Nav(nav)) => {
                    self.nav(e, Some((object, recv)), callee, nav, args, stmt);
                    return;
                }
                Some(Member::Listen) => {
                    self.listen(e, Some((object, recv)), callee, args, true);
                    return;
                }
                Some(Member::Unlisten) => {
                    self.listen(e, Some((object, recv)), callee, args, false);
                    return;
                }
                Some(Member::Unsupported(tier)) if recv.is_display() => {
                    self.unsupported(name.span, format!("'{}()'", name.name), tier);
                }
                _ => {}
            }
        }
        if matches!(recv, Recv::Typed(_) | Recv::Untyped | Recv::EventParam) {
            if recv == Recv::EventParam
                && let Some(Some(tier)) = api::event_member(&name.name)
            {
                self.unsupported(
                    name.span,
                    format!("the event method '{}()'", name.name),
                    tier,
                );
            } else if api::is_unknown_everywhere_method(&name.name) {
                self.unsupported(
                    name.span,
                    format!("the method '{}()'", name.name),
                    Tier::Two,
                );
            } else if api::is_regex_string_method(&name.name) {
                self.unsupported(name.span, format!("'String.{}()'", name.name), Tier::Two);
            } else if api::is_array_only_method(&name.name)
                && recv == Recv::Typed("Array".to_owned())
            {
                self.unsupported(name.span, format!("'Array.{}()'", name.name), Tier::Two);
            }
        }
        if recv.is_display() {
            self.receiver(object);
        } else {
            self.expr(object);
        }
        self.member_name(name);
        self.args(args);
    }

    /// `Class.method(…)` on a global (`Math.min`, `SoundMixer.stopAll` …).
    fn static_call(
        &mut self,
        e: &Expr,
        callee: &Expr,
        class: &Ident,
        name: &Ident,
        g: Global,
        args: &Args,
    ) {
        match (class.name.as_str(), name.name.as_str()) {
            ("Math", "min" | "max") => return self.math_min_max(e, callee, &name.name, args),
            ("SoundMixer", "stopAll") if args.list.is_empty() => {
                self.edits.replace(callee.span, "stopAllSounds");
                return;
            }
            _ => {}
        }
        match g {
            Global::Unsupported(tier) => {
                self.unsupported(
                    callee.span,
                    format!("'{}.{}()'", class.name, name.name),
                    tier,
                );
            }
            Global::Rule | Global::EventClass | Global::DisplayClass => {
                let tier = if class.name == "SoundMixer" {
                    Tier::Three
                } else {
                    Tier::Two
                };
                self.unsupported(
                    callee.span,
                    format!("'{}.{}()'", class.name, name.name),
                    tier,
                );
            }
            Global::Same | Global::SameClass => self.member_name(name),
        }
        self.args(args);
    }

    /// `Math.min`/`Math.max` with three or more arguments: Flash Player 8
    /// uses only two, so the calls are nested.
    fn math_min_max(&mut self, e: &Expr, callee: &Expr, which: &str, args: &Args) {
        let n = args.list.len();
        match n {
            0 => {
                let value = if which == "min" {
                    "Infinity"
                } else {
                    "(-Infinity)"
                };
                self.edits.replace(e.span, value);
                return;
            }
            1 => {
                self.unsupported(
                    e.span,
                    format!("'Math.{which}()' with one argument"),
                    Tier::Two,
                );
            }
            2 => {}
            _ => {
                let _ = callee;
                let head = format!("Math.{which}(");
                for a in &args.list[1..n - 1] {
                    self.edits.open(a.span.start, head.clone(), self.depth);
                }
                let closes = ")".repeat(n - 2);
                self.edits
                    .close(args.list[n - 1].span.end, closes, self.depth);
            }
        }
        self.args(args);
    }

    /// `trace(a, b, c)`: AS3 joins the arguments with spaces; AS2 traces
    /// one value.
    fn trace(&mut self, args: &Args) {
        match args.list.len() {
            0 => self.edits.replace(args.span, "(\"\")"),
            1 => self.args(args),
            _ => {
                for (i, a) in args.list.iter().enumerate() {
                    let prec = if i == 0 {
                        BinaryOp::Add.precedence()
                    } else {
                        BinaryOp::Mul.precedence()
                    };
                    if !binds_at_least(a, prec) {
                        self.edits.wrap(a.span, "(", ")", self.depth);
                    }
                    if i > 0
                        && let Some(comma) =
                            self.punct_after(args.list[i - 1].span.end, Punct::Comma)
                    {
                        self.edits.replace(comma, " + \" \" +");
                    }
                    self.expr(a);
                }
            }
        }
    }

    /// `int(x)`: `((x) | 0)`; a literal is folded (Rascal saturates
    /// `int(3000000000)`, AS3 wraps it).
    fn int_call(&mut self, e: &Expr, args: &Args) {
        match args.list.as_slice() {
            [] => self.edits.replace(e.span, "0"),
            [x] => {
                if let Some(n) = literal_number(x) {
                    let v = api::to_int32(n);
                    let text = number_text(f64::from(v));
                    self.edits
                        .replace(e.span, if v < 0 { format!("({text})") } else { text });
                    return;
                }
                self.edits
                    .replace(Span::new(e.span.start, x.span.start), "((");
                self.edits
                    .replace(Span::new(x.span.end, e.span.end), ") | 0)");
                // `| 0` reads a string as `Number()` does.
                self.numeric_operand(x, true);
            }
            _ => {
                self.unsupported(e.span, "'int()' with several arguments", Tier::Out);
                self.args(args);
            }
        }
    }

    /// `Boolean(x)`: `!!(x)` (Rascal compiles `Boolean(x)` to a cast that
    /// yields null).
    fn boolean_call(&mut self, e: &Expr, args: &Args) {
        match args.list.as_slice() {
            [] => self.edits.replace(e.span, "false"),
            [x] => {
                // A constant string is decided here: Flash 8 and Rascal
                // fold `!` of one with SWF 6 rules (a number test), where
                // AS3 is true for any non-empty string.
                if let Some(s) = constant_string(x) {
                    let value = if s.is_empty() { "false" } else { "true" };
                    self.edits.replace(e.span, value);
                    return;
                }
                self.edits
                    .replace(Span::new(e.span.start, x.span.start), "!!(");
                self.expr_test(x);
            }
            _ => {
                self.unsupported(e.span, "'Boolean()' with several arguments", Tier::Out);
                self.args(args);
            }
        }
    }

    /// `navigateToURL(request, window)`: `getURL(url, window)`, with
    /// `"_blank"` when no window is given (AS3's default opens a new one).
    fn navigate(&mut self, e: &Expr, callee: &Expr, args: &Args) {
        let (request, window) = match args.list.as_slice() {
            [r] => (r, None),
            [r, w] => (r, Some(w)),
            _ => {
                self.error(
                    Code::Unsupported,
                    e.span,
                    "'navigateToURL' takes a URLRequest and an optional window name",
                );
                self.args(args);
                return;
            }
        };
        self.edits.replace(callee.span, "getURL");
        match &request.kind {
            ExprKind::New {
                callee: class,
                args: Some(inner),
            } if matches!(&class.kind, ExprKind::Name(c) if c.name == "URLRequest")
                && inner.list.len() == 1 =>
            {
                let u = &inner.list[0];
                self.edits
                    .delete(Span::new(request.span.start, u.span.start));
                self.edits.delete(Span::new(u.span.end, request.span.end));
                self.depth += 1;
                self.expr(u);
                self.depth -= 1;
            }
            _ => {
                if is_postfix_safe(request) {
                    self.edits.close(request.span.end, ".url", self.depth);
                } else {
                    self.edits.wrap(request.span, "(", ").url", self.depth);
                }
                self.expr(request);
            }
        }
        match window {
            Some(w) => self.expr(w),
            None => self
                .edits
                .close(request.span.end, ", \"_blank\"", self.depth - 1),
        }
    }
}
