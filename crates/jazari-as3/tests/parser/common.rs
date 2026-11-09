//! Helpers shared by the parser tests: positions, invariants and a compact
//! printer of the syntax tree.

#![allow(dead_code)]

use jazari_as3::ast::*;
use jazari_as3::lex::{TokenKind, TriviaKind};
use jazari_as3::{Parse, Span};

/// 1-based line and character column of `offset`, counting `\n`, `\r\n`
/// and a lone `\r` as line breaks (as `jazari-as2`'s `LineIndex` does).
pub fn line_col(src: &str, offset: usize) -> (usize, usize) {
    let mut line = 1;
    let mut column = 1;
    let mut chars = src[..offset].chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                line += 1;
                column = 1;
            }
            _ => column += 1,
        }
    }
    (line, column)
}

/// Each diagnostic as `line:column code message`.
pub fn diagnostics(parse: &Parse) -> Vec<String> {
    parse
        .diagnostics()
        .iter()
        .map(|d| {
            let (line, column) = line_col(parse.source(), d.span.start);
            format!("{line}:{column} {} {}", d.code.as_str(), d.message)
        })
        .collect()
}

/// Checks what must hold for every parse, valid or not: the tokens tile
/// the source, the trivia tiles each gap, and every node and diagnostic
/// span lies inside the source on character boundaries, children inside
/// their parents. Panics with a description otherwise.
pub fn check_invariants(parse: &Parse) {
    let src = parse.source();
    let tokens = parse.tokens();
    let last = tokens.last().expect("at least the end token");
    assert_eq!(last.kind, TokenKind::Eof, "the last token is the end");
    assert_eq!(last.span, Span::new(src.len(), src.len()), "end token span");
    let mut pos = 0;
    for (i, t) in tokens.iter().enumerate() {
        assert_eq!(
            t.leading.start, pos,
            "token {i} trivia starts at the previous end"
        );
        assert_eq!(
            t.leading.end, t.span.start,
            "token {i} trivia ends at the token"
        );
        assert!(t.span.end >= t.span.start, "token {i} span");
        assert!(
            t.kind == TokenKind::Eof || !t.span.is_empty(),
            "token {i} is not empty"
        );
        assert!(src.is_char_boundary(t.span.start) && src.is_char_boundary(t.span.end));
        let mut trivia_pos = t.leading.start;
        let mut newline = false;
        for item in t.trivia(src) {
            assert_eq!(
                item.span.start, trivia_pos,
                "trivia of token {i} is contiguous"
            );
            assert!(!item.span.is_empty());
            let text = item.span.text(src);
            match item.kind {
                TriviaKind::LineBreak => newline = true,
                TriviaKind::BlockComment => {
                    newline |= text.contains(['\n', '\r', '\u{2028}', '\u{2029}']);
                }
                TriviaKind::Whitespace => assert!(!text.contains(['\n', '\r'])),
                TriviaKind::LineComment => assert!(!text.contains(['\n', '\r'])),
            }
            trivia_pos = item.span.end;
        }
        assert_eq!(
            trivia_pos, t.leading.end,
            "trivia of token {i} fills the gap"
        );
        assert_eq!(newline, t.newline_before, "token {i} newline flag");
        pos = t.span.end;
    }
    for d in parse.diagnostics() {
        assert!(
            d.span.end <= src.len() && d.span.start <= d.span.end,
            "{d:?}"
        );
        assert!(src.is_char_boundary(d.span.start) && src.is_char_boundary(d.span.end));
        assert!(!d.message.is_empty());
    }
    let mut spans = SpanCheck {
        src,
        stack: vec![parse.script().span],
    };
    spans.visit_script(parse.script());
}

struct SpanCheck<'a> {
    src: &'a str,
    stack: Vec<Span>,
}

impl SpanCheck<'_> {
    fn check(&self, span: Span, what: &str) {
        let parent = *self.stack.last().unwrap();
        assert!(
            span.start >= parent.start && span.end <= parent.end && span.start <= span.end,
            "{what} {span:?} lies outside its parent {parent:?}"
        );
        assert!(self.src.is_char_boundary(span.start) && self.src.is_char_boundary(span.end));
    }
}

impl Visit for SpanCheck<'_> {
    fn visit_stmt(&mut self, stmt: &Stmt) {
        self.check(stmt.span, "statement");
        self.stack.push(stmt.span);
        walk_stmt(self, stmt);
        self.stack.pop();
    }

    fn visit_expr(&mut self, expr: &Expr) {
        self.check(expr.span, "expression");
        self.stack.push(expr.span);
        walk_expr(self, expr);
        self.stack.pop();
    }

    fn visit_function(&mut self, function: &Function) {
        self.check(function.span, "function");
        self.stack.push(function.span);
        walk_function(self, function);
        self.stack.pop();
    }

    fn visit_type(&mut self, ty: &TypeExpr) {
        self.check(ty.span, "type");
        self.stack.push(ty.span);
        walk_type(self, ty);
        self.stack.pop();
    }
}

/// Counts statements at every depth.
#[derive(Default)]
pub struct StmtCount(pub usize);

impl Visit for StmtCount {
    fn visit_stmt(&mut self, stmt: &Stmt) {
        self.0 += 1;
        walk_stmt(self, stmt);
    }
}

/// The tree as compact S-expressions, one per top-level statement, joined
/// by spaces.
pub fn sexpr(parse: &Parse) -> String {
    let p = Printer { parse };
    parse
        .script()
        .body
        .iter()
        .map(|s| p.stmt(s))
        .collect::<Vec<_>>()
        .join(" ")
}

struct Printer<'a> {
    parse: &'a Parse,
}

impl Printer<'_> {
    fn stmts(&self, list: &[Stmt]) -> String {
        list.iter()
            .map(|s| self.stmt(s))
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn opt_stmt(&self, s: &Option<Box<Stmt>>) -> String {
        s.as_deref().map_or("-".into(), |s| self.stmt(s))
    }

    fn opt_expr(&self, e: &Option<Expr>) -> String {
        e.as_ref().map_or("-".into(), |e| self.expr(e))
    }

    fn block(&self, b: &Block) -> String {
        format!("{{{}}}", self.stmts(&b.body))
    }

    fn stmt(&self, s: &Stmt) -> String {
        match &s.kind {
            StmtKind::Empty => "(;)".into(),
            StmtKind::Expr(e) => self.expr(e),
            StmtKind::Var(d) => self.var(d),
            StmtKind::Function(f) => self.function(f),
            StmtKind::Block(b) => self.block(b),
            StmtKind::If {
                test,
                then,
                otherwise,
            } => format!(
                "(if {} {} {})",
                self.expr(test),
                self.stmt(then),
                self.opt_stmt(otherwise)
            ),
            StmtKind::While { test, body } => {
                format!("(while {} {})", self.expr(test), self.stmt(body))
            }
            StmtKind::DoWhile { body, test } => {
                format!("(do {} {})", self.stmt(body), self.expr(test))
            }
            StmtKind::For {
                init,
                test,
                update,
                body,
            } => format!(
                "(for {} {} {} {})",
                init.as_ref().map_or("-".into(), |i| self.for_init(i)),
                self.opt_expr(test),
                self.opt_expr(update),
                self.stmt(body)
            ),
            StmtKind::ForIn {
                each,
                left,
                right,
                body,
            } => format!(
                "({} {} {} {})",
                if *each { "for-each" } else { "for-in" },
                self.for_init(left),
                self.expr(right),
                self.stmt(body)
            ),
            StmtKind::Switch {
                discriminant,
                cases,
            } => {
                let cases: Vec<String> = cases
                    .iter()
                    .map(|c| match &c.test {
                        Some(t) => format!("(case {} {})", self.expr(t), self.stmts(&c.body)),
                        None => format!("(default {})", self.stmts(&c.body)),
                    })
                    .collect();
                format!("(switch {} {})", self.expr(discriminant), cases.join(" "))
            }
            StmtKind::Break { label } => match label {
                Some(l) => format!("(break {})", l.name),
                None => "(break)".into(),
            },
            StmtKind::Continue { label } => match label {
                Some(l) => format!("(continue {})", l.name),
                None => "(continue)".into(),
            },
            StmtKind::Return { value } => match value {
                Some(v) => format!("(return {})", self.expr(v)),
                None => "(return)".into(),
            },
            StmtKind::Throw { value } => format!("(throw {})", self.expr(value)),
            StmtKind::Try {
                block,
                catches,
                finally,
            } => {
                let mut out = format!("(try {}", self.block(block));
                for c in catches {
                    out.push_str(&format!(
                        " (catch {}{} {})",
                        c.param.name,
                        c.ty.as_ref()
                            .map_or(String::new(), |t| format!(":{}", self.ty(t))),
                        self.block(&c.body)
                    ));
                }
                if let Some(f) = finally {
                    out.push_str(&format!(" (finally {})", self.block(f)));
                }
                out.push(')');
                out
            }
            StmtKind::Labeled { label, body } => {
                format!("(label {} {})", label.name, self.stmt(body))
            }
            StmtKind::With { object, body } => {
                format!("(with {} {})", self.expr(object), self.stmt(body))
            }
            StmtKind::Import(i) => {
                let path: Vec<&str> = i.path.iter().map(|p| p.name.as_str()).collect();
                format!(
                    "(import {}{})",
                    path.join("."),
                    if i.wildcard { ".*" } else { "" }
                )
            }
            StmtKind::Include { path } => format!("(include {:?})", path.value),
            StmtKind::Error => "(error)".into(),
        }
    }

    fn for_init(&self, i: &ForInit) -> String {
        match i {
            ForInit::Var(d) => self.var(d),
            ForInit::Expr(e) => self.expr(e),
        }
    }

    fn var(&self, d: &VarDecl) -> String {
        let decls: Vec<String> = d
            .decls
            .iter()
            .map(|d| {
                let mut out = d.name.name.clone();
                if let Some(t) = &d.ty {
                    out.push(':');
                    out.push_str(&self.ty(t));
                }
                if let Some(e) = &d.init {
                    out.push_str(&format!("={}", self.expr(e)));
                }
                out
            })
            .collect();
        format!(
            "({} {})",
            if d.constant { "const" } else { "var" },
            decls.join(" ")
        )
    }

    fn function(&self, f: &Function) -> String {
        let params: Vec<String> = f
            .params
            .iter()
            .map(|p| {
                let mut out = String::new();
                if p.rest {
                    out.push_str("...");
                }
                out.push_str(&p.name.name);
                if let Some(t) = &p.ty {
                    out.push(':');
                    out.push_str(&self.ty(t));
                }
                if let Some(e) = &p.default {
                    out.push_str(&format!("={}", self.expr(e)));
                }
                out
            })
            .collect();
        format!(
            "(function{} ({}){} {})",
            f.name
                .as_ref()
                .map_or(String::new(), |n| format!(" {}", n.name)),
            params.join(" "),
            f.return_type
                .as_ref()
                .map_or(String::new(), |t| format!(":{}", self.ty(t))),
            self.block(&f.body)
        )
    }

    fn ty(&self, t: &TypeExpr) -> String {
        match &t.kind {
            TypeKind::Any => "*".into(),
            TypeKind::Void => "void".into(),
            TypeKind::Named { path, args } => {
                let path: Vec<&str> = path.iter().map(|p| p.name.as_str()).collect();
                let mut out = path.join(".");
                if !args.is_empty() {
                    let args: Vec<String> = args.iter().map(|a| self.ty(a)).collect();
                    out.push_str(&format!(".<{}>", args.join(",")));
                }
                out
            }
        }
    }

    fn args(&self, list: &[Expr]) -> String {
        list.iter()
            .map(|e| format!(" {}", self.expr(e)))
            .collect::<String>()
    }

    fn expr(&self, e: &Expr) -> String {
        match &e.kind {
            ExprKind::Name(i) => i.name.clone(),
            ExprKind::This => "this".into(),
            ExprKind::Super => "super".into(),
            ExprKind::Null => "null".into(),
            ExprKind::Bool(b) => b.to_string(),
            ExprKind::Number(n) => format!("{n}"),
            ExprKind::String(s) => format!("{s:?}"),
            ExprKind::Regex { pattern, flags } => format!("/{pattern}/{flags}"),
            ExprKind::Array(items) => {
                let items: Vec<String> = items
                    .iter()
                    .map(|i| i.as_ref().map_or("_".into(), |e| self.expr(e)))
                    .collect();
                format!("[{}]", items.join(" "))
            }
            ExprKind::Object(props) => {
                let props: Vec<String> = props
                    .iter()
                    .map(|p| {
                        let key = match &p.key {
                            PropKey::Ident(i) => i.name.clone(),
                            PropKey::String(s) => format!("{:?}", s.value),
                            PropKey::Number(n, _) => format!("{n}"),
                        };
                        format!("{key}:{}", self.expr(&p.value))
                    })
                    .collect();
                format!("{{{}}}", props.join(" "))
            }
            ExprKind::Function(f) => self.function(f),
            ExprKind::VectorLiteral { ty, items } => {
                format!("(vector {}{})", self.ty(ty), self.args(items))
            }
            ExprKind::Paren(inner) => format!("(paren {})", self.expr(inner)),
            ExprKind::Member { object, name } => format!("(. {} {})", self.expr(object), name.name),
            ExprKind::Index { object, index } => {
                format!("([] {} {})", self.expr(object), self.expr(index))
            }
            ExprKind::TypeArgs { base, args } => {
                let args: Vec<String> = args.iter().map(|a| self.ty(a)).collect();
                format!("(.< {} {})", self.expr(base), args.join(" "))
            }
            ExprKind::Call { callee, args } => {
                format!("(call {}{})", self.expr(callee), self.args(&args.list))
            }
            ExprKind::New { callee, args } => match args {
                Some(a) => format!("(new {}{})", self.expr(callee), self.args(&a.list)),
                None => format!("(new-noargs {})", self.expr(callee)),
            },
            ExprKind::Unary { op, operand } => format!("({} {})", op.as_str(), self.expr(operand)),
            ExprKind::Update {
                op,
                prefix,
                operand,
            } => format!(
                "({}{} {})",
                if *prefix { "pre" } else { "post" },
                op.as_str(),
                self.expr(operand)
            ),
            ExprKind::Binary { op, left, right } => {
                format!("({} {} {})", op.as_str(), self.expr(left), self.expr(right))
            }
            ExprKind::Assign { op, target, value } => {
                format!(
                    "({} {} {})",
                    op.as_str(),
                    self.expr(target),
                    self.expr(value)
                )
            }
            ExprKind::Conditional {
                test,
                then,
                otherwise,
            } => format!(
                "(? {} {} {})",
                self.expr(test),
                self.expr(then),
                self.expr(otherwise)
            ),
            ExprKind::Sequence(list) => format!("(,{})", self.args(list)),
            ExprKind::Error => format!("(error {:?})", self.parse.text(e.span)),
        }
    }
}
