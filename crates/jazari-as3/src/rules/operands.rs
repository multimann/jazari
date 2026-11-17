//! Operators whose operands AS2 reads differently from AS3 (section 2.1;
//! the facts are the table of section 2.8, measured by the runtime fixture
//! `rt-operands`). AS3 reads `""` and null as 0, a string with white
//! space around its digits as that number, `"012"` as 12 and an object as
//! its `toString()`; AS2 reads all of them as `Number()` does (NaN, and 10
//! for `"012"`). So AS2's `+` adds null as NaN, its `<` and `>` give
//! undefined instead of false, its `==` compares `""` and `0` as different
//! and NaN and NaN as equal, and Flash Player 8 sorts `""` after every
//! other string.
//!
//! Where the types the translator knows (declarations, literals, typed
//! parameters, results of known operators and calls) prove that AS2 may
//! read an operator's operands otherwise, the operator is written with
//! AS3's reading:
//!
//! - an operand of `-`, `*`, `/`, `%`, a bitwise operator, unary `-` or
//!   `~` that is a string goes through `Runtime.num`, a constant string
//!   and `null` are converted here (`n - ""` is `n - 0`);
//! - `+` with a `String` variable or `null` on one side and no string that
//!   is never null on the other is `Runtime.plus` (`null` among numbers
//!   and booleans only is written 0);
//! - a comparison of a string with a number converts the string, of two
//!   strings (one of them maybe `""` or null) calls `Runtime.less` and its
//!   siblings;
//! - `==` and `!=` of a string with a number or a boolean convert a
//!   constant string here, a string that is never null with
//!   `Runtime.num`, and call `Runtime.equals` for a `String` variable
//!   (null equals no number);
//! - compound stores read their operands the same way, and `s++` or `b--`
//!   on a `String` or `Boolean` variable stores AS3's converted result.
//!
//! Numbers are never converted. Operands whose type is unknown (untyped,
//! `*`, objects, calls the translator does not know) are left as they are
//! (section 9.4). `<` and `>` whose value is used rather than tested are
//! written `!!(a < b)` when a side may be NaN, so that they give false as
//! in AS3, not undefined.

use crate::Span;
use crate::api::{self, Global, RUNTIME};
use crate::ast::*;
use crate::timeline::DeclKind;

use super::expr::Ctx;
use super::stores::{Coerce, number_literal};
use super::{Lowerer, Res, as2_ident, constant_string, unparen};

/// What the translator knows of an operand's AS3 value, as far as AS2's
/// operators read it differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Operand {
    /// A number, NaN included.
    Number,
    /// `true` or `false`.
    Boolean,
    /// A string that is never null: a literal, a concatenation with one.
    Text,
    /// A `String` variable or parameter: a string or null.
    TextOrNull,
    /// The literal `null`.
    Null,
    /// The global `undefined`.
    Undefined,
    /// Anything else: untyped, `*`, an object, an unknown call.
    Unknown,
}

impl Operand {
    /// The operand a variable of type `ty` holds.
    pub(super) fn of_type(ty: Option<&str>) -> Operand {
        match ty {
            Some("Number" | "int" | "uint") => Operand::Number,
            Some("Boolean") => Operand::Boolean,
            Some("String") => Operand::TextOrNull,
            _ => Operand::Unknown,
        }
    }

    /// A string, maybe null.
    pub(super) fn is_text(self) -> bool {
        matches!(self, Operand::Text | Operand::TextOrNull)
    }

    /// A value AS3 reads as a number that AS2 may read otherwise: a string
    /// or null.
    fn reads_apart(self) -> bool {
        matches!(self, Operand::Text | Operand::TextOrNull | Operand::Null)
    }

    /// A number, a boolean or null: `+` adds these as numbers in both.
    fn adds_as_number(self) -> bool {
        matches!(self, Operand::Number | Operand::Boolean | Operand::Null)
    }
}

/// Whether AS2's `l + r` may differ from AS3's: a side that may be null (a
/// `String` variable, `null`), and on the other anything but a string that
/// is never null (both then join strings) or undefined (NaN in both).
pub(super) fn plus_differs(l: Operand, r: Operand) -> bool {
    let maybe_null = |o| matches!(o, Operand::TextOrNull | Operand::Null);
    let other = |o| !matches!(o, Operand::Text | Operand::Undefined);
    (maybe_null(l) && other(r)) || (maybe_null(r) && other(l))
}

/// The operands of a comparison and what is known of them.
struct Sides<'e> {
    left: &'e Expr,
    right: &'e Expr,
    l: Operand,
    r: Operand,
}

impl Sides<'_> {
    /// Whether the comparison reads its operands as numbers the way AS3
    /// does: a string or `null` against a number, a boolean, `null` or
    /// undefined (two strings compare as strings, an unknown side may be
    /// either).
    fn converts(&self) -> bool {
        let (l, r) = (self.l, self.r);
        l != Operand::Unknown
            && r != Operand::Unknown
            && !(l.is_text() && r.is_text())
            && (l.reads_apart() || r.reads_apart())
    }

    /// Whether the comparison goes through the runtime: both strings, and
    /// not two non-empty constants (Flash Player 8 sorts `""` after every
    /// other string; AS3 reads null as 0).
    fn strings_compared(&self) -> bool {
        let solid = |e: &Expr| constant_string(e).is_some_and(|s| !s.is_empty());
        self.l.is_text() && self.r.is_text() && !(solid(self.left) && solid(self.right))
    }
}

/// The methods of `String`, in AS2 and AS3, that give a string.
const STRING_METHODS: &[&str] = &[
    "charAt",
    "concat",
    "slice",
    "substr",
    "substring",
    "toLowerCase",
    "toUpperCase",
];

/// How a compound store `x op= v` writes `x op v`.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct CompoundPlan {
    /// `Runtime.plus(x, v)` instead of `x + v`.
    pub plus: bool,
    /// `Runtime.num(x)` instead of `x`: a `String` variable read by an
    /// arithmetic or bitwise operator.
    pub num_target: bool,
}

impl Lowerer<'_> {
    /// What is known of `e`'s value in AS3.
    pub(super) fn operand(&self, e: &Expr) -> Operand {
        let inner = unparen(e);
        match &inner.kind {
            ExprKind::Null => return Operand::Null,
            ExprKind::Name(id)
                if id.name == "undefined"
                    && matches!(self.resolve("undefined"), Res::Global(Global::Same)) =>
            {
                return Operand::Undefined;
            }
            _ => {}
        }
        if self.is_number(inner) {
            Operand::Number
        } else if self.is_text(inner) {
            Operand::Text
        } else if self.is_truth(inner) {
            Operand::Boolean
        } else if let ExprKind::Name(id) = &inner.kind
            && self.declared(&id.name) == Some(Coerce::String)
        {
            Operand::TextOrNull
        } else {
            Operand::Unknown
        }
    }

    /// Whether `e` is a string that is never null: a literal, a
    /// concatenation with one, a choice between two, the result of a
    /// `String` method that gives a string, called on a string (on null
    /// AS3 throws).
    fn is_text(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::String(_) => true,
            ExprKind::Paren(inner) => self.is_text(inner),
            ExprKind::Binary {
                op: BinaryOp::Add,
                left,
                right,
            } => self.is_text(left) || self.is_text(right),
            ExprKind::Conditional {
                then, otherwise, ..
            } => self.is_text(then) && self.is_text(otherwise),
            ExprKind::Call { callee, .. } => matches!(
                &callee.kind,
                ExprKind::Member { object, name }
                    if STRING_METHODS.contains(&name.name.as_str())
                        && self.operand(object).is_text()
            ),
            _ => false,
        }
    }

    /// Whether `e` is a boolean once lowered: a comparison whose value is
    /// used is made one (`!!(a < b)`).
    fn is_truth(&self, e: &Expr) -> bool {
        matches!(
            &e.kind,
            ExprKind::Binary {
                op: BinaryOp::Lt | BinaryOp::Gt,
                ..
            }
        ) || self.is_boolean(e)
    }

    // ---- Operands read as numbers ----

    /// Lowers `e`, an operand AS3 reads as a number: a constant string
    /// becomes its AS3 number, `null` 0 (unless `null_alike`: for the
    /// bitwise operators AS2's NaN and AS3's 0 both give 0), any other
    /// string goes through `Runtime.num`. Numbers, booleans, undefined
    /// and unknown values are lowered as they are.
    pub(super) fn numeric_operand(&mut self, e: &Expr, null_alike: bool) {
        match self.operand(e) {
            Operand::Text => match self.constant_number(e) {
                Some(text) => self.edits.replace(e.span, text),
                None => self.num_wrapped(e),
            },
            Operand::TextOrNull => self.num_wrapped(e),
            Operand::Null if !null_alike => self.edits.replace(e.span, "0"),
            _ => self.expr(e),
        }
    }

    /// `Runtime.num(e)`, `e` lowered inside (the parentheses of `(e)`
    /// become the call's).
    fn num_wrapped(&mut self, e: &Expr) {
        let depth = self.depth + 1;
        if matches!(&e.kind, ExprKind::Paren(inner) if !matches!(inner.kind, ExprKind::Sequence(_)))
        {
            self.edits
                .open(e.span.start, format!("{RUNTIME}.num"), depth);
            self.expr(e);
            return;
        }
        self.edits
            .open(e.span.start, format!("{RUNTIME}.num("), depth);
        self.expr(e);
        self.edits.close(e.span.end, ")", depth);
    }

    /// The AS3 number of a constant string, as AS2 text (a negative one in
    /// parentheses), when every player's `Runtime.num` reads it alike.
    fn constant_number(&self, e: &Expr) -> Option<String> {
        let n = api::string_to_number_folded(&constant_string(e)?)?;
        let text = number_literal(n);
        Some(if text.starts_with('-') {
            format!("({text})")
        } else {
            text
        })
    }

    // ---- Operators ----

    /// `a + b`: AS3 joins strings when a side is one and adds numbers
    /// otherwise, reading null as 0; AS2 adds null as NaN. A sum that may
    /// differ goes through `Runtime.plus`, except that `null` among
    /// numbers and booleans is written 0.
    pub(super) fn plus(&mut self, e: &Expr, left: &Expr, right: &Expr) {
        let (l, r) = (self.operand(left), self.operand(right));
        if !plus_differs(l, r) {
            self.expr(left);
            self.expr(right);
        } else if l.adds_as_number() && r.adds_as_number() {
            self.numeric_operand(left, false);
            self.numeric_operand(right, false);
        } else {
            self.runtime_call(e, "plus", false, left, right);
        }
    }

    /// `a < b`, `a > b`, `a <= b` and `a >= b`. Two strings, one of which
    /// may be `""` or null, are compared by `Runtime.less` and its
    /// siblings (Flash Player 8 sorts `""` last, AS3 reads null as 0). A
    /// string or `null` against a number, a boolean or undefined is read
    /// as AS3 reads numbers. Then, with a side that may be NaN, `<=` and
    /// `>=` are written NaN-safe and `<` and `>` whose value is used give
    /// a boolean (AS2 gives undefined).
    pub(super) fn relational(
        &mut self,
        e: &Expr,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        ctx: Ctx,
    ) {
        let sides = self.sides(left, right);
        if sides.strings_compared() {
            let name = match op {
                BinaryOp::Lt => "less",
                BinaryOp::Gt => "greater",
                BinaryOp::LtEq => "lessEq",
                _ => "greaterEq",
            };
            self.runtime_call(e, name, false, left, right);
            return;
        }
        let convert = sides.converts();
        if !self.never_unordered(&sides) {
            match op {
                BinaryOp::LtEq | BinaryOp::GtEq => self.ordered_compare(e, op, left, right),
                _ if ctx == Ctx::Value => self.edits.wrap(e.span, "!!(", ")", self.depth),
                _ => {}
            }
        }
        if convert {
            self.numeric_operand(left, false);
            self.numeric_operand(right, false);
        } else {
            self.expr(left);
            self.expr(right);
        }
    }

    /// The two sides of a comparison, each classified once. Classifying
    /// a side may classify the comparisons nested in it, so a chain like
    /// `((a < s) && t) < s` costs time exponential in its depth when a
    /// side is classified more than once per comparison.
    fn sides<'e>(&self, left: &'e Expr, right: &'e Expr) -> Sides<'e> {
        Sides {
            left,
            right,
            l: self.operand(left),
            r: self.operand(right),
        }
    }

    /// Whether `left < right` is never unordered (undefined in AS2): two
    /// numbers that are never NaN (a converted `null` or constant string
    /// counting as its number), or two strings that are never null and
    /// compared as they are.
    fn never_unordered(&self, sides: &Sides) -> bool {
        let convert = sides.converts();
        let never_nan = |e: &Expr, o: Operand| {
            self.never_nan(e)
                || (convert
                    && match o {
                        Operand::Null => true,
                        Operand::Text => constant_string(e)
                            .and_then(|s| api::string_to_number_folded(&s))
                            .is_some_and(|n| !n.is_nan()),
                        _ => false,
                    })
        };
        (never_nan(sides.left, sides.l) && never_nan(sides.right, sides.r))
            || (sides.l == Operand::Text && sides.r == Operand::Text && !sides.strings_compared())
    }

    /// Whether the lowered `left < right` (or `>`) is a boolean in AS2.
    pub(super) fn compare_is_boolean(&self, left: &Expr, right: &Expr) -> bool {
        let sides = self.sides(left, right);
        self.never_unordered(&sides) || sides.strings_compared()
    }

    /// `a == b` and `a != b` (NaN literals are `nan_compare`'s; `===` and
    /// `!==` convert nothing). A string next to a number or a boolean is
    /// read as AS3 reads numbers: a constant one is converted here, one
    /// that is never null goes through `Runtime.num`, and a `String`
    /// variable makes it `Runtime.equals` (null equals no number, and
    /// `Runtime.num(null)` is 0). NaN equal to NaN in AS2 is left as it is
    /// (section 9.4): numbers are never converted.
    pub(super) fn equality(&mut self, e: &Expr, op: BinaryOp, left: &Expr, right: &Expr) {
        let (l, r) = (self.operand(left), self.operand(right));
        let numeric = |o| matches!(o, Operand::Number | Operand::Boolean);
        if !((l.is_text() && numeric(r)) || (numeric(l) && r.is_text())) {
            self.expr(left);
            self.expr(right);
        } else if l == Operand::TextOrNull || r == Operand::TextOrNull {
            self.runtime_call(e, "equals", op == BinaryOp::NotEq, left, right);
        } else {
            self.numeric_operand(left, false);
            self.numeric_operand(right, false);
        }
    }

    /// `left op right` written `Runtime.name(left, right)` (`!` before it
    /// with `negate`), each operand evaluated once, in order.
    fn runtime_call(&mut self, e: &Expr, name: &str, negate: bool, left: &Expr, right: &Expr) {
        let not = if negate { "!" } else { "" };
        self.edits
            .open(e.span.start, format!("{not}{RUNTIME}.{name}("), self.depth);
        self.edits
            .replace(Span::new(left.span.end, right.span.start), ", ");
        self.edits.close(e.span.end, ")", self.depth);
        self.expr(left);
        self.expr(right);
    }

    // ---- Stores ----

    /// How the compound store `op` of `value` to a variable holding
    /// `target` writes its operator.
    pub(super) fn compound_plan(
        &self,
        op: AssignOp,
        target: Operand,
        value: &Expr,
    ) -> CompoundPlan {
        let v = self.operand(value);
        match op {
            AssignOp::Add => CompoundPlan {
                plus: plus_differs(target, v) && !(target.adds_as_number() && v.adds_as_number()),
                num_target: false,
            },
            AssignOp::Sub
            | AssignOp::Mul
            | AssignOp::Div
            | AssignOp::Mod
            | AssignOp::Shl
            | AssignOp::Shr
            | AssignOp::BitAnd
            | AssignOp::BitOr
            | AssignOp::BitXor => CompoundPlan {
                plus: false,
                num_target: target == Operand::TextOrNull,
            },
            _ => CompoundPlan::default(),
        }
    }

    /// Lowers the value of a store `op` to a target holding `target`: the
    /// right operand of a compound arithmetic or bitwise store is read as
    /// AS3 reads numbers, and `null` added to a number or a boolean is 0
    /// (unless the sum goes through `Runtime.plus`, `plus`).
    pub(super) fn assigned_value(
        &mut self,
        op: AssignOp,
        value: &Expr,
        target: Operand,
        plus: bool,
    ) {
        match op {
            AssignOp::Sub | AssignOp::Mul | AssignOp::Div | AssignOp::Mod => {
                self.numeric_operand(value, false);
            }
            AssignOp::Shl
            | AssignOp::Shr
            | AssignOp::BitAnd
            | AssignOp::BitOr
            | AssignOp::BitXor => self.numeric_operand(value, true),
            AssignOp::Add
                if !plus && target.adds_as_number() && self.operand(value) == Operand::Null =>
            {
                self.numeric_operand(value, false);
            }
            _ => self.expr(value),
        }
    }

    /// The compound store `name += value` (the target ending at
    /// `target_end`, `value` lowered already) written
    /// `name = open Runtime.plus(name, value) close`.
    pub(super) fn compound_plus(
        &mut self,
        name: &str,
        target_end: usize,
        value: &Expr,
        open: &str,
        close: &str,
    ) {
        let Some(op_span) = self
            .token_after(target_end)
            .map(|i| self.tokens[i].span)
            .filter(|s| s.end <= value.span.start)
        else {
            return;
        };
        self.edits.replace(
            Span::new(op_span.start, value.span.start),
            format!("= {open}{RUNTIME}.plus({name}, "),
        );
        self.edits
            .close(value.span.end, format!("){close}"), self.depth);
    }

    /// `s++`, `b--` … as a statement, on a `String` or `Boolean` variable:
    /// AS3 adds 1 to the number the value reads as and stores the sum
    /// converted to the type (`"9"` becomes `"10"`, `true` stays `true`),
    /// AS2 stores the number. Returns whether it was rewritten.
    pub(super) fn typed_update(&mut self, e: &Expr, op: UpdateOp, operand: &Expr) -> bool {
        let ExprKind::Name(id) = &operand.kind else {
            return false;
        };
        let local = match self.resolve(&id.name) {
            Res::Local(local) if !local.function => true,
            Res::Timeline(d) if matches!(d.kind, DeclKind::Var(_)) => false,
            _ => return false,
        };
        let Some(kind @ (Coerce::String | Coerce::Boolean)) = self.declared(&id.name) else {
            return false;
        };
        if !self.check_ident(id) {
            return false;
        }
        if let Res::Timeline(d) = self.resolve(&id.name) {
            self.cross_frame(id, d);
        }
        let name = as2_ident(&id.name, local).unwrap_or_else(|| id.name.clone());
        let sign = match op {
            UpdateOp::Inc => "+",
            UpdateOp::Dec => "-",
        };
        let text = match kind {
            Coerce::String => format!("{name} = {RUNTIME}.str({RUNTIME}.num({name}) {sign} 1)"),
            _ => format!("{name} = !!({name} {sign} 1)"),
        };
        self.edits.replace(e.span, text);
        true
    }
}
