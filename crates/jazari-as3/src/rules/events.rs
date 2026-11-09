//! Listeners (section 2.4): `addEventListener` and `removeEventListener`
//! become calls of the runtime, which keeps AS3's ordered listener lists
//! in front of AS2's single handler slots.
//!
//! ```text
//! btn.addEventListener(MouseEvent.CLICK, next);
//! jazari.as3.Runtime.listen(this, btn, "click", next, "next");
//! ```
//!
//! The first argument is the owner the listener runs with (`this` of the
//! registering timeline, or `mc` for a listener `mc.f`), the last the
//! deduplication key: the name of a frame function (a method of the
//! timeline class in AS3, re-created on every visit in AS2), or `null` for
//! anything compared by identity (function expressions, local functions,
//! variables).

use crate::Span;
use crate::api::{self, Member, RUNTIME};
use crate::ast::*;
use crate::diag::{Code, Tier};
use crate::timeline::{DeclKind, InstanceKind, TimelineRef};

use super::{FnInfo, Lowerer, Recv, Res, as2_string, cast_class};

/// An expression without the casts, `as` and parentheses around it.
fn uncast(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Paren(inner) => uncast(inner),
        ExprKind::Binary {
            op: BinaryOp::As,
            left,
            ..
        } => uncast(left),
        ExprKind::Call { callee, args } if args.list.len() == 1 && cast_class(callee).is_some() => {
            uncast(&args.list[0])
        }
        _ => e,
    }
}

impl Lowerer<'_> {
    /// `[receiver.]addEventListener(type, listener, …)` (`add`) or
    /// `removeEventListener`.
    pub(super) fn listen(
        &mut self,
        e: &Expr,
        recv: Option<(&Expr, Recv)>,
        callee: &Expr,
        args: &Args,
        add: bool,
    ) {
        let method = if add {
            "addEventListener"
        } else {
            "removeEventListener"
        };
        let errors_before = self.error_count();
        let max = if add { 5 } else { 3 };
        if args.list.len() < 2 || args.list.len() > max {
            self.error(
                Code::Unsupported,
                e.span,
                format!("'{method}' takes an event type and a listener"),
            );
            self.generic_call(recv.as_ref().map(|r| r.0), args);
            return;
        }
        // The receiver.
        let mut receiver_reported = false;
        if let Some((object, _)) = &recv {
            if let ExprKind::Name(id) = &object.kind
                && let Res::Member(Member::Unsupported(tier)) = self.resolve(&id.name)
            {
                self.unsupported(object.span, format!("listeners on '{}'", id.name), tier);
                receiver_reported = true;
            } else {
                self.check_receiver_name(object);
            }
        }
        // Capture, priority and weak references.
        let extra_ok = args.list[2..]
            .iter()
            .enumerate()
            .all(|(i, a)| match (i, &a.kind) {
                (0, ExprKind::Bool(false)) => true,
                (1, ExprKind::Number(n)) => *n == 0.0,
                (2, ExprKind::Bool(_)) => true,
                _ => false,
            });
        if !extra_ok {
            let span = Span::new(
                args.list[2].span.start,
                args.list.last().map_or(0, |a| a.span.end),
            );
            self.unsupported(
                span,
                format!("the capture phase or a priority in '{method}'"),
                Tier::Three,
            );
        }
        // The event type.
        let type_arg = &args.list[0];
        let event = match &type_arg.kind {
            ExprKind::String(s) => match api::event_name(s) {
                Some(ev) => Some(ev),
                None => {
                    self.error(
                        Code::Unsupported,
                        type_arg.span,
                        format!("\"{s}\" is not an event type the translation knows"),
                    );
                    None
                }
            },
            ExprKind::Member { object, name } if matches!(&object.kind, ExprKind::Name(c) if api::is_event_class(&c.name)) =>
            {
                let ExprKind::Name(class) = &object.kind else {
                    unreachable!("matched above");
                };
                match api::event_constant(&class.name, &name.name) {
                    Some(ev) => Some(ev),
                    None => {
                        self.error(
                            Code::Unsupported,
                            type_arg.span,
                            format!(
                                "'{}.{}' is not an event type the translation knows",
                                class.name, name.name
                            ),
                        );
                        None
                    }
                }
            }
            _ => {
                self.unsupported(
                    type_arg.span,
                    "an event type given by an expression",
                    Tier::Two,
                );
                None
            }
        };
        if let Some(ev) = event
            && let Some(tier) = ev.tier
        {
            self.unsupported(type_arg.span, format!("the event '{}'", ev.name), tier);
        }
        if let Some((
            object,
            Recv::Instance {
                kind: InstanceKind::Text,
                name,
                ..
            },
        )) = &recv
            && event.is_some_and(|ev| ev.tier.is_none())
        {
            // AS2 text fields have no onRelease or other mouse handlers.
            self.unsupported(
                object.span,
                format!("mouse listeners on the text field '{name}'"),
                Tier::Two,
            );
            receiver_reported = true;
        }
        // The listener.
        let listener = &args.list[1];
        let target_name = match &recv {
            Some((_, Recv::Instance { name, .. })) => Some(name.clone()),
            _ => None,
        };
        let (owner, key) = self.owner_and_key(listener, add, target_name.clone(), recv.is_none());
        if add && let Some(ev) = event.filter(|ev| ev.tier.is_none()) {
            self.approximations(type_arg, ev.name, recv.as_ref().map(|r| &r.1));
        }
        if let Some((
            object,
            Recv::Instance {
                kind, symbol, name, ..
            },
        )) = &recv
            && add
            && *kind == InstanceKind::MovieClip
        {
            self.button_labels(object.span, name, symbol.as_deref());
        }
        if self.error_count() > errors_before || event.is_none() {
            if let Some((object, _)) = &recv
                && !receiver_reported
            {
                self.expr(object);
            }
            return;
        }
        let event = event.expect("checked above");
        // The rewrite: owner and receiver first, then type, listener, key.
        let call = if add { "listen" } else { "unlisten" };
        match &recv {
            Some((object, _)) => {
                self.edits.open(
                    e.span.start,
                    format!("{RUNTIME}.{call}({owner}, "),
                    self.depth,
                );
                self.expr(object);
                self.edits
                    .replace(Span::new(object.span.end, type_arg.span.start), ", ");
            }
            None => {
                self.edits.replace(
                    Span::new(callee.span.start, type_arg.span.start),
                    format!("{RUNTIME}.{call}({owner}, this, "),
                );
            }
        }
        self.edits.replace(type_arg.span, as2_string(event.name));
        let key_text = key.map_or_else(|| "null".to_owned(), |k| as2_string(&k));
        self.edits.replace(
            Span::new(listener.span.end, args.span.end),
            format!(", {key_text})"),
        );
    }

    fn error_count(&self) -> usize {
        self.diags
            .iter()
            .filter(|d| d.severity == jazari_as2::Severity::Error)
            .count()
    }

    /// Lowers a call the listener rule cannot rewrite, for its other
    /// diagnostics.
    fn generic_call(&mut self, object: Option<&Expr>, args: &Args) {
        if let Some(o) = object {
            self.expr(o);
        }
        self.args(args);
    }

    /// The owner text and deduplication key of a listener, which is
    /// lowered here.
    fn owner_and_key(
        &mut self,
        listener: &Expr,
        add: bool,
        target: Option<String>,
        self_target: bool,
    ) -> (String, Option<String>) {
        let this = "this".to_owned();
        match &listener.kind {
            ExprKind::Name(id) => {
                let key = match self.resolve(&id.name) {
                    Res::Timeline(d) if d.kind == DeclKind::Function => Some(id.name.clone()),
                    Res::Member(Member::Nav(_) | Member::Listen | Member::Unlisten) => {
                        self.unsupported(
                            listener.span,
                            format!("'{}' used as a listener (a method closure)", id.name),
                            Tier::Two,
                        );
                        None
                    }
                    _ => None,
                };
                self.expr(listener);
                let key = key.map(|k| api::as2_name(&k).unwrap_or(k));
                (this, key)
            }
            ExprKind::Member { object, name } => {
                let owner = self.owner_text(object);
                self.expr(listener);
                match owner {
                    Some(owner) => (
                        owner,
                        Some(api::as2_name(&name.name).unwrap_or_else(|| name.name.clone())),
                    ),
                    None => (this, None),
                }
            }
            ExprKind::Function(f) => {
                if !add {
                    self.error(
                        Code::AnonRemove,
                        listener.span,
                        "removeEventListener with a function expression removes nothing (in AS3 \
                         too); declare the function by name and pass that name",
                    );
                }
                self.function_expression_name(f);
                let info = FnInfo {
                    anon_listener: true,
                    own_name: f.name.as_ref().map(|n| n.name.clone()),
                    event_param: f.params.first().map(|p| p.name.name.clone()),
                    targets: if self_target {
                        vec![None]
                    } else {
                        vec![target]
                    },
                    ..FnInfo::default()
                };
                self.depth += 1;
                self.function(f, info);
                self.depth -= 1;
                (this, None)
            }
            _ => {
                self.expr(listener);
                (this, None)
            }
        }
    }

    /// The AS2 text of a timeline that owns a method (`mc` in `mc.f`, also
    /// written `MovieClip(mc).f`, `(mc as MovieClip).f` or `this.mc.f`).
    fn owner_text(&self, object: &Expr) -> Option<String> {
        let object = uncast(object);
        match self.recv(object) {
            Recv::Own { .. } => Some("this".to_owned()),
            Recv::Root => Some("_root".to_owned()),
            // Only the script's own parent is `Recv::Parent`.
            Recv::Parent => Some("_parent".to_owned()),
            Recv::Instance { name, on, .. } if on == self.cx.tl.timeline => match &object.kind {
                ExprKind::Name(_) => Some(name),
                ExprKind::Member { object: o, .. } if matches!(uncast(o).kind, ExprKind::This) => {
                    Some(name)
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Warnings for mouse events whose AS2 slot differs a little.
    fn approximations(&mut self, type_arg: &Expr, event: &str, recv: Option<&Recv>) {
        match event {
            "mouseUp" => self.warn(
                Code::ApproxEvent,
                type_arg.span,
                "MouseEvent.MOUSE_UP becomes onRelease, which runs only when the press started \
                 on the same object",
            ),
            "mouseOver" | "mouseOut" => {
                let clip = match recv {
                    None | Some(Recv::Own { .. }) => !self.cx.on_root(),
                    Some(Recv::Instance { kind, .. }) => *kind == InstanceKind::MovieClip,
                    Some(Recv::Root) => false,
                    Some(_) => true,
                };
                if clip {
                    let (constant, slot) = if event == "mouseOver" {
                        ("MOUSE_OVER", "onRollOver")
                    } else {
                        ("MOUSE_OUT", "onRollOut")
                    };
                    self.warn(
                        Code::ApproxEvent,
                        type_arg.span,
                        format!(
                            "MouseEvent.{constant} becomes {slot}, which does not run again when \
                             the mouse moves between the clip's children"
                        ),
                    );
                }
            }
            _ => {}
        }
    }

    /// A movie clip listener target whose symbol has the labels AS2
    /// clip-buttons jump to by themselves.
    fn button_labels(&mut self, span: Span, name: &str, symbol: Option<&str>) {
        let Some(symbol) = symbol else {
            return;
        };
        let Some(tl) = self
            .cx
            .doc
            .timelines
            .get(&TimelineRef::Symbol(symbol.to_owned()))
        else {
            return;
        };
        let found: Vec<&str> = tl
            .labels
            .iter()
            .map(|l| l.name.as_str())
            .filter(|n| matches!(*n, "_up" | "_over" | "_down"))
            .collect();
        if !found.is_empty() {
            self.warn(
                Code::ButtonLabels,
                span,
                format!(
                    "'{name}' shows a symbol with the frame labels {}, to which an ActionScript 2 \
                     clip with mouse handlers jumps by itself",
                    found.join(", ")
                ),
            );
        }
    }
}
