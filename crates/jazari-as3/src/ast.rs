//! The syntax tree of an ActionScript 3 frame script.
//!
//! Every node has a byte span ([`Spanned`]) from the start of its first
//! token to the end of its last one, trivia excluded, so
//! [`Parse::text_of`](crate::Parse::text_of) gives its source text and a
//! rewrite can replace exactly its tokens
//! ([`Parse::tokens_in`](crate::Parse::tokens_in)). Parentheses are kept as
//! [`ExprKind::Paren`] nodes, so the tree mirrors the text.
//!
//! Where a statement or an expression could not be parsed, or is a
//! construct the translator rejects outright (see
//! [`Construct`](crate::Construct)), the tree holds [`StmtKind::Error`] or
//! [`ExprKind::Error`] and the parse has a diagnostic for it.
//!
//! [`Visit`] walks the tree in source order.

use crate::Span;
use crate::lex::Token;

/// Anything with a byte span in the source.
pub trait Spanned {
    /// The node's span.
    fn span(&self) -> Span;
}

macro_rules! spanned {
    ($($ty:ty),* $(,)?) => {
        $(impl Spanned for $ty {
            fn span(&self) -> Span {
                self.span
            }
        })*
    };
}

spanned!(
    Script, Ident, StrLit, Stmt, Block, VarDecl, Declarator, Function, Param, TypeExpr, Import,
    SwitchCase, Catch, Expr, Args, Property,
);

impl Spanned for Token {
    fn span(&self) -> Span {
        self.span
    }
}

/// A whole frame script: its statements in order.
#[derive(Debug, Clone, PartialEq)]
pub struct Script {
    /// Top-level statements.
    pub body: Vec<Stmt>,
    /// The whole source, trivia included.
    pub span: Span,
}

/// An identifier as written. Unicode escapes in names (`\u0041`) are not
/// read: they lex as an unexpected `\`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ident {
    /// The name, exactly as in the source; it may be non-ASCII.
    pub name: String,
    /// Where it is.
    pub span: Span,
}

/// A string literal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StrLit {
    /// The value with escapes decoded. A `\u` escape of a lone surrogate
    /// becomes U+FFFD.
    pub value: String,
    /// The literal with its quotes.
    pub span: Span,
}

/// A statement.
#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    /// What it is.
    pub kind: StmtKind,
    /// From its first token to its last, the `;` included when written.
    pub span: Span,
}

/// The kinds of [`Stmt`].
#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    /// `;` on its own.
    Empty,
    /// An expression statement, such as a call or an assignment.
    Expr(Expr),
    /// `var` or `const` declarations.
    Var(VarDecl),
    /// A named function declaration.
    Function(Box<Function>),
    /// `{ … }`.
    Block(Block),
    /// `if (test) then else otherwise`.
    If {
        /// The condition.
        test: Expr,
        /// The statement run when it holds.
        then: Box<Stmt>,
        /// The `else` branch.
        otherwise: Option<Box<Stmt>>,
    },
    /// `while (test) body`.
    While {
        /// The condition.
        test: Expr,
        /// The loop body.
        body: Box<Stmt>,
    },
    /// `do body while (test)`.
    DoWhile {
        /// The loop body.
        body: Box<Stmt>,
        /// The condition.
        test: Expr,
    },
    /// `for (init; test; update) body`.
    For {
        /// The initialiser.
        init: Option<ForInit>,
        /// The condition.
        test: Option<Expr>,
        /// The update expression.
        update: Option<Expr>,
        /// The loop body.
        body: Box<Stmt>,
    },
    /// `for (left in right) body` and `for each (left in right) body`.
    ForIn {
        /// `for each` (values) rather than `for` (keys).
        each: bool,
        /// The loop variable: a declaration of one variable or an
        /// assignable expression.
        left: ForInit,
        /// The object iterated over.
        right: Expr,
        /// The loop body.
        body: Box<Stmt>,
    },
    /// `switch (discriminant) { cases }`.
    Switch {
        /// The value switched on.
        discriminant: Expr,
        /// `case` and `default` clauses in order.
        cases: Vec<SwitchCase>,
    },
    /// `break label;`.
    Break {
        /// The label, when given.
        label: Option<Ident>,
    },
    /// `continue label;`.
    Continue {
        /// The label, when given.
        label: Option<Ident>,
    },
    /// `return value;`.
    Return {
        /// The value, when given on the same line.
        value: Option<Expr>,
    },
    /// `throw value;`.
    Throw {
        /// The value thrown.
        value: Expr,
    },
    /// `try { } catch (e:T) { } finally { }`.
    Try {
        /// The guarded block.
        block: Block,
        /// The `catch` clauses in order.
        catches: Vec<Catch>,
        /// The `finally` block.
        finally: Option<Block>,
    },
    /// `label: body`.
    Labeled {
        /// The label.
        label: Ident,
        /// The labelled statement.
        body: Box<Stmt>,
    },
    /// `with (object) body`.
    With {
        /// The scope object.
        object: Expr,
        /// The body.
        body: Box<Stmt>,
    },
    /// `import a.b.C;` or `import a.b.*;`.
    Import(Import),
    /// `include "file.as";`.
    Include {
        /// The file name.
        path: StrLit,
    },
    /// A statement that did not parse, or a rejected construct (`package`,
    /// `class`, a namespace declaration ...). The parse has a diagnostic.
    Error,
}

/// `{ … }`.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// The statements inside.
    pub body: Vec<Stmt>,
    /// From `{` to `}`.
    pub span: Span,
}

/// `var` or `const` with one or more declarators.
#[derive(Debug, Clone, PartialEq)]
pub struct VarDecl {
    /// `const` rather than `var`.
    pub constant: bool,
    /// The declared variables, in order.
    pub decls: Vec<Declarator>,
    /// From the keyword to the last declarator (the `;` is the statement's).
    pub span: Span,
}

/// One variable of a [`VarDecl`]: `name:Type = init`.
#[derive(Debug, Clone, PartialEq)]
pub struct Declarator {
    /// The variable.
    pub name: Ident,
    /// The type annotation.
    pub ty: Option<TypeExpr>,
    /// The initialiser.
    pub init: Option<Expr>,
    /// From the name to the end of the initialiser.
    pub span: Span,
}

/// A function declaration or expression.
#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    /// The name; always present on a declaration.
    pub name: Option<Ident>,
    /// The parameters in order.
    pub params: Vec<Param>,
    /// The return type annotation (`:void` included).
    pub return_type: Option<TypeExpr>,
    /// The body.
    pub body: Block,
    /// From `function` to the closing `}`.
    pub span: Span,
}

/// A function parameter: `name:Type = default` or `...name:Type`.
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    /// The parameter.
    pub name: Ident,
    /// The type annotation.
    pub ty: Option<TypeExpr>,
    /// The default value.
    pub default: Option<Expr>,
    /// A rest parameter (`...args`); it is always the last one.
    pub rest: bool,
    /// From `...` or the name to the end of the default.
    pub span: Span,
}

/// A type annotation.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeExpr {
    /// What it is.
    pub kind: TypeKind,
    /// Where it is (the `:` before it is not included).
    pub span: Span,
}

impl TypeExpr {
    /// The last segment of a named type (`MouseEvent` for
    /// `flash.events.MouseEvent`), or `None` for `*` and `void`.
    pub fn name(&self) -> Option<&str> {
        match &self.kind {
            TypeKind::Named { path, .. } => path.last().map(|i| i.name.as_str()),
            TypeKind::Any | TypeKind::Void => None,
        }
    }
}

/// The kinds of [`TypeExpr`].
#[derive(Debug, Clone, PartialEq)]
pub enum TypeKind {
    /// `*`, the untyped annotation.
    Any,
    /// `void` (return types).
    Void,
    /// A class name, possibly qualified by its package, with type
    /// arguments for `Vector.<T>`.
    Named {
        /// The dotted path: `flash`, `events`, `MouseEvent`.
        path: Vec<Ident>,
        /// The type arguments of `.<…>`, empty when there are none.
        args: Vec<TypeExpr>,
    },
}

/// `import a.b.C;` or `import a.b.*;`.
#[derive(Debug, Clone, PartialEq)]
pub struct Import {
    /// The dotted path, without the `*`.
    pub path: Vec<Ident>,
    /// Whether it ends in `.*`.
    pub wildcard: bool,
    /// From the first segment to the last (or the `*`).
    pub span: Span,
}

/// A `for` loop initialiser, also the left side of `for … in`.
#[derive(Debug, Clone, PartialEq)]
pub enum ForInit {
    /// `var` or `const` declarations.
    Var(VarDecl),
    /// An expression.
    Expr(Expr),
}

impl Spanned for ForInit {
    fn span(&self) -> Span {
        match self {
            ForInit::Var(v) => v.span,
            ForInit::Expr(e) => e.span,
        }
    }
}

/// A `case value:` or `default:` clause.
#[derive(Debug, Clone, PartialEq)]
pub struct SwitchCase {
    /// The value; `None` for `default`.
    pub test: Option<Expr>,
    /// The statements up to the next clause.
    pub body: Vec<Stmt>,
    /// From `case` or `default` to the last statement.
    pub span: Span,
}

/// `catch (param:Type) { body }`.
#[derive(Debug, Clone, PartialEq)]
pub struct Catch {
    /// The caught value's name.
    pub param: Ident,
    /// Its type annotation.
    pub ty: Option<TypeExpr>,
    /// The handler.
    pub body: Block,
    /// From `catch` to the closing `}`.
    pub span: Span,
}

/// An expression.
#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    /// What it is.
    pub kind: ExprKind,
    /// From its first token to its last.
    pub span: Span,
}

/// The kinds of [`Expr`].
#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    /// A name: a variable, a function, an instance, a class.
    Name(Ident),
    /// `this`.
    This,
    /// `super`.
    Super,
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A numeric literal's value (the text is the span's).
    Number(f64),
    /// A string literal's value with escapes decoded (the text, quotes
    /// included, is the span's).
    String(String),
    /// A regular expression literal.
    Regex {
        /// The text between the slashes.
        pattern: String,
        /// The flags after the closing slash.
        flags: String,
    },
    /// `[a, , b]`; `None` is an elision.
    Array(Vec<Option<Expr>>),
    /// `{key: value, …}`.
    Object(Vec<Property>),
    /// A function expression.
    Function(Box<Function>),
    /// `new <T>[a, b]`.
    VectorLiteral {
        /// The element type.
        ty: Box<TypeExpr>,
        /// The elements.
        items: Vec<Expr>,
    },
    /// `(expr)`.
    Paren(Box<Expr>),
    /// `object.name`.
    Member {
        /// The object.
        object: Box<Expr>,
        /// The property name (reserved words are allowed here).
        name: Ident,
    },
    /// `object[index]`.
    Index {
        /// The object.
        object: Box<Expr>,
        /// The index.
        index: Box<Expr>,
    },
    /// `base.<T>`, as in `new Vector.<int>()`.
    TypeArgs {
        /// The generic class.
        base: Box<Expr>,
        /// The type arguments.
        args: Vec<TypeExpr>,
    },
    /// `callee(args)`.
    Call {
        /// The function called.
        callee: Box<Expr>,
        /// The arguments.
        args: Args,
    },
    /// `new callee(args)`, or `new callee` without an argument list.
    New {
        /// The class or constructor.
        callee: Box<Expr>,
        /// The arguments; `None` when no parentheses were written.
        args: Option<Args>,
    },
    /// A prefix operator other than `++`/`--`.
    Unary {
        /// The operator.
        op: UnaryOp,
        /// The operand.
        operand: Box<Expr>,
    },
    /// `++x`, `--x`, `x++`, `x--`.
    Update {
        /// `++` or `--`.
        op: UpdateOp,
        /// Written before the operand.
        prefix: bool,
        /// The operand.
        operand: Box<Expr>,
    },
    /// A binary operator, including `is`, `as`, `instanceof`, `in`, `&&`
    /// and `||`.
    Binary {
        /// The operator.
        op: BinaryOp,
        /// The left operand.
        left: Box<Expr>,
        /// The right operand.
        right: Box<Expr>,
    },
    /// `target = value` and the compound assignments.
    Assign {
        /// The operator.
        op: AssignOp,
        /// The assigned name, member or index.
        target: Box<Expr>,
        /// The value.
        value: Box<Expr>,
    },
    /// `test ? then : otherwise`.
    Conditional {
        /// The condition.
        test: Box<Expr>,
        /// The value when it holds.
        then: Box<Expr>,
        /// The value otherwise.
        otherwise: Box<Expr>,
    },
    /// `a, b, c`.
    Sequence(Vec<Expr>),
    /// An expression that did not parse, or a rejected construct (E4X, a
    /// namespace-qualified name). The parse has a diagnostic.
    Error,
}

/// The argument list of a call or `new`.
#[derive(Debug, Clone, PartialEq)]
pub struct Args {
    /// The arguments in order.
    pub list: Vec<Expr>,
    /// From `(` to `)`.
    pub span: Span,
}

/// One `key: value` of an object literal.
#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    /// The key.
    pub key: PropKey,
    /// The value.
    pub value: Expr,
    /// From the key to the end of the value.
    pub span: Span,
}

/// The key of a [`Property`].
#[derive(Debug, Clone, PartialEq)]
pub enum PropKey {
    /// A name (reserved words included).
    Ident(Ident),
    /// A string.
    String(StrLit),
    /// A number, with its span.
    Number(f64, Span),
}

impl Spanned for PropKey {
    fn span(&self) -> Span {
        match self {
            PropKey::Ident(i) => i.span,
            PropKey::String(s) => s.span,
            PropKey::Number(_, span) => *span,
        }
    }
}

macro_rules! op_enum {
    (
        $(#[$meta:meta])*
        pub enum $name:ident { $($variant:ident => $text:literal,)* }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name {
            $(
                #[doc = concat!("`", $text, "`")]
                $variant,
            )*
        }

        impl $name {
            /// The operator as written.
            pub fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $text,)*
                }
            }
        }
    };
}

op_enum! {
    /// A prefix operator of [`ExprKind::Unary`].
    pub enum UnaryOp {
        Not => "!",
        BitNot => "~",
        Neg => "-",
        Plus => "+",
        Typeof => "typeof",
        Void => "void",
        Delete => "delete",
    }
}

op_enum! {
    /// The operator of [`ExprKind::Update`].
    pub enum UpdateOp {
        Inc => "++",
        Dec => "--",
    }
}

op_enum! {
    /// The operator of [`ExprKind::Binary`].
    pub enum BinaryOp {
        Mul => "*",
        Div => "/",
        Mod => "%",
        Add => "+",
        Sub => "-",
        Shl => "<<",
        Shr => ">>",
        UShr => ">>>",
        Lt => "<",
        Gt => ">",
        LtEq => "<=",
        GtEq => ">=",
        Instanceof => "instanceof",
        Is => "is",
        As => "as",
        In => "in",
        Eq => "==",
        NotEq => "!=",
        StrictEq => "===",
        StrictNotEq => "!==",
        BitAnd => "&",
        BitXor => "^",
        BitOr => "|",
        And => "&&",
        Or => "||",
    }
}

impl BinaryOp {
    /// Binding strength: higher binds tighter. All binary operators of AS3
    /// associate to the left.
    pub fn precedence(self) -> u8 {
        use BinaryOp::*;
        match self {
            Or => 1,
            And => 2,
            BitOr => 3,
            BitXor => 4,
            BitAnd => 5,
            Eq | NotEq | StrictEq | StrictNotEq => 6,
            Lt | Gt | LtEq | GtEq | Instanceof | Is | As | In => 7,
            Shl | Shr | UShr => 8,
            Add | Sub => 9,
            Mul | Div | Mod => 10,
        }
    }
}

op_enum! {
    /// The operator of [`ExprKind::Assign`].
    pub enum AssignOp {
        Assign => "=",
        Mul => "*=",
        Div => "/=",
        Mod => "%=",
        Add => "+=",
        Sub => "-=",
        Shl => "<<=",
        Shr => ">>=",
        UShr => ">>>=",
        BitAnd => "&=",
        BitXor => "^=",
        BitOr => "|=",
        And => "&&=",
        Or => "||=",
    }
}

/// A read-only walk over the tree in source order.
///
/// Every method has a default that visits the node's children through the
/// matching `walk_*` function; override the ones you need and call the
/// `walk_*` function to keep descending.
///
/// ```
/// use jazari_as3::ast::{walk_expr, Expr, ExprKind, Visit};
///
/// struct Calls(usize);
/// impl Visit for Calls {
///     fn visit_expr(&mut self, expr: &Expr) {
///         if matches!(expr.kind, ExprKind::Call { .. }) {
///             self.0 += 1;
///         }
///         walk_expr(self, expr);
///     }
/// }
///
/// let parse = jazari_as3::parse("stop();\nbtn.addEventListener(\"click\", function (e) { play(); });");
/// let mut calls = Calls(0);
/// calls.visit_script(parse.script());
/// assert_eq!(calls.0, 3);
/// ```
pub trait Visit {
    /// A whole script.
    fn visit_script(&mut self, script: &Script) {
        walk_script(self, script);
    }

    /// A statement.
    fn visit_stmt(&mut self, stmt: &Stmt) {
        walk_stmt(self, stmt);
    }

    /// An expression.
    fn visit_expr(&mut self, expr: &Expr) {
        walk_expr(self, expr);
    }

    /// A function declaration or expression.
    fn visit_function(&mut self, function: &Function) {
        walk_function(self, function);
    }

    /// A variable declaration.
    fn visit_var_decl(&mut self, decl: &VarDecl) {
        walk_var_decl(self, decl);
    }

    /// A type annotation (also each type argument of it).
    fn visit_type(&mut self, ty: &TypeExpr) {
        walk_type(self, ty);
    }
}

/// Visits the statements of `script`.
pub fn walk_script<V: Visit + ?Sized>(v: &mut V, script: &Script) {
    for stmt in &script.body {
        v.visit_stmt(stmt);
    }
}

/// Visits the children of `stmt`.
pub fn walk_stmt<V: Visit + ?Sized>(v: &mut V, stmt: &Stmt) {
    match &stmt.kind {
        StmtKind::Empty
        | StmtKind::Break { .. }
        | StmtKind::Continue { .. }
        | StmtKind::Import(_)
        | StmtKind::Include { .. }
        | StmtKind::Error => {}
        StmtKind::Expr(e) | StmtKind::Throw { value: e } => v.visit_expr(e),
        StmtKind::Var(decl) => v.visit_var_decl(decl),
        StmtKind::Function(f) => v.visit_function(f),
        StmtKind::Block(b) => walk_block(v, b),
        StmtKind::If {
            test,
            then,
            otherwise,
        } => {
            v.visit_expr(test);
            v.visit_stmt(then);
            if let Some(s) = otherwise {
                v.visit_stmt(s);
            }
        }
        StmtKind::While { test, body } | StmtKind::With { object: test, body } => {
            v.visit_expr(test);
            v.visit_stmt(body);
        }
        StmtKind::DoWhile { body, test } => {
            v.visit_stmt(body);
            v.visit_expr(test);
        }
        StmtKind::For {
            init,
            test,
            update,
            body,
        } => {
            if let Some(init) = init {
                walk_for_init(v, init);
            }
            for e in [test, update].into_iter().flatten() {
                v.visit_expr(e);
            }
            v.visit_stmt(body);
        }
        StmtKind::ForIn {
            left, right, body, ..
        } => {
            walk_for_init(v, left);
            v.visit_expr(right);
            v.visit_stmt(body);
        }
        StmtKind::Switch {
            discriminant,
            cases,
        } => {
            v.visit_expr(discriminant);
            for case in cases {
                if let Some(test) = &case.test {
                    v.visit_expr(test);
                }
                for s in &case.body {
                    v.visit_stmt(s);
                }
            }
        }
        StmtKind::Return { value } => {
            if let Some(e) = value {
                v.visit_expr(e);
            }
        }
        StmtKind::Try {
            block,
            catches,
            finally,
        } => {
            walk_block(v, block);
            for catch in catches {
                if let Some(ty) = &catch.ty {
                    v.visit_type(ty);
                }
                walk_block(v, &catch.body);
            }
            if let Some(b) = finally {
                walk_block(v, b);
            }
        }
        StmtKind::Labeled { body, .. } => v.visit_stmt(body),
    }
}

fn walk_block<V: Visit + ?Sized>(v: &mut V, block: &Block) {
    for stmt in &block.body {
        v.visit_stmt(stmt);
    }
}

fn walk_for_init<V: Visit + ?Sized>(v: &mut V, init: &ForInit) {
    match init {
        ForInit::Var(decl) => v.visit_var_decl(decl),
        ForInit::Expr(e) => v.visit_expr(e),
    }
}

/// Visits the types and initialisers of `decl`.
pub fn walk_var_decl<V: Visit + ?Sized>(v: &mut V, decl: &VarDecl) {
    for d in &decl.decls {
        if let Some(ty) = &d.ty {
            v.visit_type(ty);
        }
        if let Some(init) = &d.init {
            v.visit_expr(init);
        }
    }
}

/// Visits the parameter types and defaults, the return type and the body
/// of `function`.
pub fn walk_function<V: Visit + ?Sized>(v: &mut V, function: &Function) {
    for p in &function.params {
        if let Some(ty) = &p.ty {
            v.visit_type(ty);
        }
        if let Some(d) = &p.default {
            v.visit_expr(d);
        }
    }
    if let Some(ty) = &function.return_type {
        v.visit_type(ty);
    }
    walk_block(v, &function.body);
}

/// Visits the type arguments of `ty`.
pub fn walk_type<V: Visit + ?Sized>(v: &mut V, ty: &TypeExpr) {
    if let TypeKind::Named { args, .. } = &ty.kind {
        for arg in args {
            v.visit_type(arg);
        }
    }
}

/// Visits the children of `expr`.
pub fn walk_expr<V: Visit + ?Sized>(v: &mut V, expr: &Expr) {
    match &expr.kind {
        ExprKind::Name(_)
        | ExprKind::This
        | ExprKind::Super
        | ExprKind::Null
        | ExprKind::Bool(_)
        | ExprKind::Number(_)
        | ExprKind::String(_)
        | ExprKind::Regex { .. }
        | ExprKind::Error => {}
        ExprKind::Array(items) => {
            for e in items.iter().flatten() {
                v.visit_expr(e);
            }
        }
        ExprKind::Object(props) => {
            for p in props {
                v.visit_expr(&p.value);
            }
        }
        ExprKind::Function(f) => v.visit_function(f),
        ExprKind::VectorLiteral { ty, items } => {
            v.visit_type(ty);
            for e in items {
                v.visit_expr(e);
            }
        }
        ExprKind::Paren(e)
        | ExprKind::Member { object: e, .. }
        | ExprKind::Unary { operand: e, .. }
        | ExprKind::Update { operand: e, .. } => v.visit_expr(e),
        ExprKind::Index { object, index } => {
            v.visit_expr(object);
            v.visit_expr(index);
        }
        ExprKind::TypeArgs { base, args } => {
            v.visit_expr(base);
            for ty in args {
                v.visit_type(ty);
            }
        }
        ExprKind::Call { callee, args } => {
            v.visit_expr(callee);
            for e in &args.list {
                v.visit_expr(e);
            }
        }
        ExprKind::New { callee, args } => {
            v.visit_expr(callee);
            for e in args.iter().flat_map(|a| &a.list) {
                v.visit_expr(e);
            }
        }
        ExprKind::Binary { left, right, .. } => {
            v.visit_expr(left);
            v.visit_expr(right);
        }
        ExprKind::Assign { target, value, .. } => {
            v.visit_expr(target);
            v.visit_expr(value);
        }
        ExprKind::Conditional {
            test,
            then,
            otherwise,
        } => {
            v.visit_expr(test);
            v.visit_expr(then);
            v.visit_expr(otherwise);
        }
        ExprKind::Sequence(list) => {
            for e in list {
                v.visit_expr(e);
            }
        }
    }
}
