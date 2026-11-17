//! Stores to variables typed `Number`, `String` and `Boolean` (section 2.1):
//! AS3 converts the stored value to the variable's type, AS2 stores it as
//! it is. A value already of the type is left alone, a literal is
//! converted here, anything else goes through `jazari.as3.Runtime.num`,
//! `Runtime.str` or `!!`. The stores are initialisers, `=` and compound
//! assignments to a typed name, and typed parameters (converted when the
//! function starts, as `int` ones are). `int` stores are in [`expr`].
//!
//! [`expr`]: super::expr

use crate::Span;
use crate::api::{self, Global, RUNTIME};
use crate::ast::*;

use super::operands::{CompoundPlan, Operand};
use super::{
    Lowerer, Res, as2_string, binds_at_least, constant_string, literal_number, literal_string,
    unparen,
};

/// The AS3 types whose stores convert the value (`int` aside).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Coerce {
    Number,
    String,
    Boolean,
}

impl Coerce {
    /// The conversion of a store to a variable of type `ty`.
    pub(super) fn of(ty: Option<&str>) -> Option<Coerce> {
        match ty? {
            "Number" => Some(Coerce::Number),
            "String" => Some(Coerce::String),
            "Boolean" => Some(Coerce::Boolean),
            _ => None,
        }
    }

    /// The statement that converts parameter `name` (an AS2 name) when its
    /// function starts.
    pub(super) fn parameter(self, name: &str) -> String {
        match self {
            Coerce::Number => format!(" {name} = {RUNTIME}.num({name});"),
            Coerce::String => format!(" {name} = {RUNTIME}.str({name});"),
            Coerce::Boolean => format!(" {name} = !!{name};"),
        }
    }
}

impl Lowerer<'_> {
    /// Lowers `value`, stored into a variable of type `kind` (an
    /// initialiser or the right side of `=`), with AS3's conversion.
    pub(super) fn coerced_store(&mut self, kind: Coerce, value: &Expr) {
        if let Some(text) = self.folded(kind, value) {
            // A literal: its text is replaced whole, so it is not lowered.
            self.edits.replace(value.span, text);
            return;
        }
        if kind == Coerce::Boolean {
            // Only its truth is stored.
            self.expr_test(value);
        } else {
            self.expr(value);
        }
        self.convert(kind, value);
    }

    /// The compound store `op` of `value` (lowered already, with its
    /// operand conversions) to the variable `name` (its AS2 name, the
    /// target ending at `target_end`) of type `kind`, written as `plan`
    /// says ([`operands`](super::operands): `Runtime.plus` for a sum that
    /// may hold null, `Runtime.num` for a String variable read by another
    /// operator). Only a result that may not be of the type is converted:
    /// `n += v` for a Number when `v` may be no number (`null` became 0),
    /// any other operator but `+=` for a String (`s + v` is a string
    /// whenever `s` is one), any operator for a Boolean. `=` is
    /// [`coerced_store`](Self::coerced_store)'s; `&&=`, `||=` and `>>>=`
    /// are reported elsewhere.
    pub(super) fn coerced_compound(
        &mut self,
        kind: Coerce,
        op: AssignOp,
        name: &str,
        target_end: usize,
        value: &Expr,
        plan: CompoundPlan,
    ) {
        if plan.plus {
            let open = match kind {
                Coerce::Number => format!("{RUNTIME}.num("),
                Coerce::String => format!("{RUNTIME}.str("),
                Coerce::Boolean => "!!(".to_owned(),
            };
            self.compound_plus(name, target_end, value, &open, ")");
            return;
        }
        let binary = match op {
            AssignOp::Add => BinaryOp::Add,
            AssignOp::Sub => BinaryOp::Sub,
            AssignOp::Mul => BinaryOp::Mul,
            AssignOp::Div => BinaryOp::Div,
            AssignOp::Mod => BinaryOp::Mod,
            AssignOp::Shl => BinaryOp::Shl,
            AssignOp::Shr => BinaryOp::Shr,
            AssignOp::BitAnd => BinaryOp::BitAnd,
            AssignOp::BitXor => BinaryOp::BitXor,
            AssignOp::BitOr => BinaryOp::BitOr,
            AssignOp::Assign | AssignOp::UShr | AssignOp::And | AssignOp::Or => return,
        };
        let call = match kind {
            Coerce::Number
                if binary == BinaryOp::Add
                    && !self.is_number(value)
                    && self.operand(value) != Operand::Null =>
            {
                format!("{RUNTIME}.num(")
            }
            Coerce::String if binary != BinaryOp::Add => format!("{RUNTIME}.str("),
            Coerce::Boolean => "!!(".to_owned(),
            _ => return,
        };
        let Some(op_span) = self
            .token_after(target_end)
            .map(|i| self.tokens[i].span)
            .filter(|s| s.end <= value.span.start)
        else {
            return;
        };
        let inner = binds_at_least(value, binary.precedence() + 1);
        let (open, close) = if inner { ("", ")") } else { ("(", "))") };
        let target = if plan.num_target {
            format!("{RUNTIME}.num({name})")
        } else {
            name.to_owned()
        };
        self.edits.replace(
            Span::new(op_span.start, value.span.start),
            format!("= {call}{target} {} {open}", binary.as_str()),
        );
        self.edits.close(value.span.end, close, self.depth);
    }

    /// Wraps a lowered value in its conversion, unless it is of the type
    /// already.
    fn convert(&mut self, kind: Coerce, value: &Expr) {
        let (open, close) = match kind {
            Coerce::Number if self.is_number(value) => return,
            Coerce::String if self.is_string(value) => return,
            Coerce::Boolean if self.is_boolean(value) => return,
            Coerce::Number => (format!("{RUNTIME}.num("), ")"),
            Coerce::String => (format!("{RUNTIME}.str("), ")"),
            Coerce::Boolean => ("!!(".to_owned(), ")"),
        };
        self.edits.wrap(value.span, &open, close, self.depth);
    }

    /// The converted text of a literal stored into `kind`, as AS3 converts
    /// it: a string, a number, `true`, `false`, `null` or `undefined` that
    /// is not of the type. Deciding a string here also keeps Rascal from
    /// folding `!!"a"` with SWF 6 rules (false).
    pub(super) fn folded(&self, kind: Coerce, value: &Expr) -> Option<String> {
        let inner = unparen(value);
        let global = |name: &str| {
            matches!(&inner.kind, ExprKind::Name(id) if id.name == name)
                && matches!(self.resolve(name), Res::Global(Global::Same))
        };
        match kind {
            Coerce::Number => {
                if let Some(s) = literal_string(value) {
                    // A string whose value depends on the player's
                    // Math.pow is left to Runtime.num, so that the same
                    // string gives the same number at every store.
                    return api::string_to_number_folded(s).map(number_literal);
                }
                match &inner.kind {
                    ExprKind::Bool(b) => Some(if *b { "1" } else { "0" }.to_owned()),
                    ExprKind::Null => Some("0".to_owned()),
                    _ if global("undefined") => Some("NaN".to_owned()),
                    _ => None,
                }
            }
            Coerce::String => {
                if let Some(n) = literal_number(value) {
                    return Some(as2_string(&api::number_to_string(n)));
                }
                match &inner.kind {
                    ExprKind::Bool(b) => Some(as2_string(if *b { "true" } else { "false" })),
                    _ if global("undefined") => Some("null".to_owned()),
                    _ => None,
                }
            }
            Coerce::Boolean => {
                let truth = if let Some(s) = constant_string(value) {
                    !s.is_empty()
                } else if let Some(n) = literal_number(value) {
                    n != 0.0 && !n.is_nan()
                } else if matches!(inner.kind, ExprKind::Null)
                    || global("undefined")
                    || global("NaN")
                {
                    false
                } else if global("Infinity") {
                    true
                } else {
                    return None;
                };
                Some(truth.to_string())
            }
        }
    }

    /// Whether `e` is certainly a number in AS3.
    pub(super) fn is_number(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Paren(inner) => self.is_number(inner),
            ExprKind::Assign {
                op: AssignOp::Assign,
                value,
                ..
            } => self.is_number(value),
            ExprKind::Name(id)
                if matches!(id.name.as_str(), "NaN" | "Infinity")
                    && matches!(self.resolve(&id.name), Res::Global(Global::Same)) =>
            {
                true
            }
            _ => self.is_numeric(e),
        }
    }

    /// Whether `e` is certainly a string (or null, which AS3 stores into a
    /// String as it is). A name declared `String` counts. A sum counts
    /// when one side is a string that is never null: with a `String`
    /// variable or `null` and no such string, AS3's `+` may add numbers
    /// (`s + 1` is 1 when `s` is null, stored as `"1"`).
    fn is_string(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::String(_) | ExprKind::Null => true,
            ExprKind::Paren(inner)
            | ExprKind::Assign {
                op: AssignOp::Assign,
                value: inner,
                ..
            } => self.is_string(inner),
            ExprKind::Unary {
                op: UnaryOp::Typeof,
                ..
            } => true,
            ExprKind::Binary {
                op: BinaryOp::Add,
                left,
                right,
            } => self.operand(left) == Operand::Text || self.operand(right) == Operand::Text,
            ExprKind::Conditional {
                then, otherwise, ..
            } => self.is_string(then) && self.is_string(otherwise),
            ExprKind::Name(id) => self.declared(&id.name) == Some(Coerce::String),
            _ => false,
        }
    }

    /// Whether `e` is certainly a Boolean in AS3 (and in the lowered AS2).
    pub(super) fn is_boolean(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Bool(_) => true,
            ExprKind::Paren(inner)
            | ExprKind::Assign {
                op: AssignOp::Assign,
                value: inner,
                ..
            } => self.is_boolean(inner),
            ExprKind::Unary { op, .. } => matches!(op, UnaryOp::Not | UnaryOp::Delete),
            ExprKind::Binary { op, left, right } => match op {
                // `<` and `>` give undefined when a side is NaN (unless the
                // runtime compares them); `<=` and `>=` are lowered to give
                // false then.
                BinaryOp::Lt | BinaryOp::Gt => self.compare_is_boolean(left, right),
                BinaryOp::LtEq
                | BinaryOp::GtEq
                | BinaryOp::Instanceof
                | BinaryOp::Is
                | BinaryOp::In
                | BinaryOp::Eq
                | BinaryOp::NotEq
                | BinaryOp::StrictEq
                | BinaryOp::StrictNotEq => true,
                BinaryOp::And | BinaryOp::Or => self.is_boolean(left) && self.is_boolean(right),
                _ => false,
            },
            ExprKind::Conditional {
                then, otherwise, ..
            } => self.is_boolean(then) && self.is_boolean(otherwise),
            ExprKind::Name(id) => self.declared(&id.name) == Some(Coerce::Boolean),
            ExprKind::Call { callee, .. } => matches!(&callee.kind, ExprKind::Name(id)
                if matches!(id.name.as_str(), "isNaN" | "isFinite" | "Boolean")
                    && matches!(self.resolve(&id.name), Res::Global(_))),
            _ => false,
        }
    }

    /// The conversion type a name is declared with, as a variable or
    /// parameter.
    pub(super) fn declared(&self, name: &str) -> Option<Coerce> {
        match self.resolve(name) {
            Res::Local(local) if !local.function => Coerce::of(local.ty.as_deref()),
            Res::Timeline(d) => match &d.kind {
                crate::timeline::DeclKind::Var(ty) => Coerce::of(ty.as_deref()),
                crate::timeline::DeclKind::Function => None,
            },
            _ => None,
        }
    }
}

/// An AS2 literal for a number (`NaN`, `Infinity` and `-Infinity` are the
/// globals of those names).
pub(super) fn number_literal(n: f64) -> String {
    if n.is_nan() {
        "NaN".to_owned()
    } else if n.is_infinite() {
        if n > 0.0 { "Infinity" } else { "-Infinity" }.to_owned()
    } else if n == 0.0 {
        if n.is_sign_negative() { "-0" } else { "0" }.to_owned()
    } else if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else if (1e-6..1e21).contains(&n.abs()) {
        format!("{n}")
    } else {
        format!("{n:e}")
    }
}
