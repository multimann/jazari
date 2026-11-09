//! Linters over AS2 text.
//!
//! [`lint_flash8`] checks generated AS2 (section 6.3, invariant 4). Rascal
//! accepts some AS2 that Flash 8 rejects or compiles differently (pitfall
//! 1 of section 2.7): `const`, type annotations such as `:void`, functions
//! declared inside a block, `Boolean(x)`, `new X().m()` and `int(…)`. A
//! member or variable named with an AS2 reserved word breaks a whole script
//! in Flash 8 (pitfall 7). The translator emits none of these; this linter
//! checks its output for them.
//!
//! [`as3_idioms`] is the optional note for ActionScript 2 documents
//! (section 4): AS3 idioms that compile as AS2 and do nothing.
//!
//! AS2 text is read with the AS3 parser, whose grammar covers everything
//! the translator writes and the idioms looked for.

use jazari_as2::Severity;

use crate::api::{event_constant, is_as2_reserved, is_as2_timeline_name};
use crate::ast::*;
use crate::diag::{As3Diagnostic, Code};
use crate::{Span, parse_here};

/// One form Flash 8 would reject or compile differently.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Where it is in the AS2 text.
    pub span: Span,
    /// What it is.
    pub message: String,
}

/// The pitfall-1 forms and reserved names in an AS2 text.
pub fn lint_flash8(as2: &str) -> Vec<Finding> {
    // The tree is walked and dropped on the parser's large stack.
    crate::on_big_stack(|| lint_tree(&parse_here(as2)))
}

fn lint_tree(parse: &crate::Parse) -> Vec<Finding> {
    let mut lint = Lint {
        parse,
        findings: parse
            .diagnostics()
            .iter()
            .map(|d| Finding {
                span: d.span,
                message: format!("does not parse: {}", d.message),
            })
            .collect(),
        in_block: 0,
        functions: 0,
    };
    lint.visit_script(parse.script());
    lint.findings.sort_by_key(|f| f.span.start);
    lint.findings
}

/// AS3 idioms in a script of an ActionScript 2 document, which compile as
/// AS2 and do nothing (`addEventListener` with a mouse event,
/// `MovieClip(this.root)`, `navigateToURL`): one `as3-idiom` info each.
pub fn as3_idioms(as2: &str) -> Vec<As3Diagnostic> {
    struct Idioms(Vec<As3Diagnostic>);
    impl Visit for Idioms {
        fn visit_expr(&mut self, expr: &Expr) {
            if let ExprKind::Call { callee, args } = &expr.kind {
                let note = match &callee.kind {
                    ExprKind::Member { name, .. } if name.name == "addEventListener" => {
                        // AS2 components have an addEventListener with
                        // string names: only AS3's constants are noted.
                        let mouse = args.list.first().is_some_and(|a| match &a.kind {
                            ExprKind::Member { object, name } => matches!(
                                &object.kind,
                                ExprKind::Name(c) if c.name == "MouseEvent"
                                    && event_constant(&c.name, &name.name).is_some()
                            ),
                            _ => false,
                        });
                        mouse.then_some(
                            "'addEventListener' is ActionScript 3 and does nothing in \
                             ActionScript 2; set a handler such as onRelease instead",
                        )
                    }
                    ExprKind::Name(id) if id.name == "navigateToURL" => Some(
                        "'navigateToURL' is ActionScript 3 and does nothing in ActionScript 2; \
                         use getURL instead",
                    ),
                    ExprKind::Name(id)
                        if id.name == "MovieClip"
                            && args.list.first().is_some_and(is_root_or_parent) =>
                    {
                        Some(
                            "'MovieClip(this.root)' is ActionScript 3: in ActionScript 2 the \
                             root is _root, and a goto through the cast loses its scene",
                        )
                    }
                    _ => None,
                };
                if let Some(message) = note {
                    self.0.push(As3Diagnostic {
                        severity: Severity::Info,
                        ..As3Diagnostic::error(Code::As3Idiom, expr.span, message)
                    });
                }
            }
            walk_expr(self, expr);
        }
    }
    fn is_root_or_parent(e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Name(id) => id.name == "root" || id.name == "parent",
            ExprKind::Member { object, name } => {
                matches!(object.kind, ExprKind::This)
                    && (name.name == "root" || name.name == "parent")
            }
            _ => false,
        }
    }
    // The tree is walked and dropped on the parser's large stack: AS2
    // documents reach this from any thread.
    crate::on_big_stack(|| {
        let parse = parse_here(as2);
        let mut idioms = Idioms(Vec::new());
        idioms.visit_script(parse.script());
        idioms.0
    })
}

struct Lint<'p> {
    parse: &'p crate::Parse,
    findings: Vec<Finding>,
    /// Nesting of blocks inside the current function (or the script).
    in_block: usize,
    /// Nesting of functions.
    functions: usize,
}

impl Lint<'_> {
    fn find(&mut self, span: Span, message: impl Into<String>) {
        self.findings.push(Finding {
            span,
            message: message.into(),
        });
    }

    fn name(&mut self, id: &Ident) {
        if is_as2_reserved(&id.name) {
            self.find(
                id.span,
                format!("the AS2 reserved word '{}' is used as a name", id.name),
            );
        }
    }

    /// A name declared at the script's top level, which becomes a property
    /// of the timeline.
    fn timeline_name(&mut self, id: &Ident) {
        if self.functions == 0 && is_as2_timeline_name(&id.name) {
            self.find(
                id.span,
                format!(
                    "the frame function or variable '{}' has a name an AS2 timeline acts on by \
                     itself",
                    id.name
                ),
            );
        }
    }
}

impl Visit for Lint<'_> {
    fn visit_stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Function(f) => {
                if self.in_block > 0 {
                    self.find(stmt.span, "a function declared inside a block");
                }
                if let Some(name) = &f.name {
                    self.timeline_name(name);
                }
                self.visit_function(f);
            }
            StmtKind::Try { catches, .. } => {
                for c in catches {
                    self.name(&c.param);
                }
                self.in_block += 1;
                walk_stmt(self, stmt);
                self.in_block -= 1;
            }
            StmtKind::Labeled { .. } => {
                // AS2 has no labels; an object literal at the start of a
                // statement reads as a block with one.
                self.find(stmt.span, "a statement label");
                self.in_block += 1;
                walk_stmt(self, stmt);
                self.in_block -= 1;
            }
            StmtKind::Block(_)
            | StmtKind::If { .. }
            | StmtKind::While { .. }
            | StmtKind::DoWhile { .. }
            | StmtKind::For { .. }
            | StmtKind::ForIn { .. }
            | StmtKind::Switch { .. }
            | StmtKind::With { .. } => {
                self.in_block += 1;
                walk_stmt(self, stmt);
                self.in_block -= 1;
            }
            _ => walk_stmt(self, stmt),
        }
    }

    fn visit_function(&mut self, function: &Function) {
        if let Some(name) = &function.name {
            self.name(name);
        }
        for p in &function.params {
            self.name(&p.name);
        }
        let saved = std::mem::take(&mut self.in_block);
        self.functions += 1;
        walk_function(self, function);
        self.functions -= 1;
        self.in_block = saved;
    }

    fn visit_var_decl(&mut self, decl: &VarDecl) {
        if decl.constant {
            self.find(decl.span, "'const'");
        }
        for d in &decl.decls {
            self.name(&d.name);
            self.timeline_name(&d.name);
        }
        walk_var_decl(self, decl);
    }

    fn visit_type(&mut self, ty: &TypeExpr) {
        self.find(ty.span, "a type annotation");
    }

    fn visit_expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Name(id) => self.name(id),
            ExprKind::Member { object, name } => {
                self.name(name);
                if matches!(object.kind, ExprKind::New { args: Some(_), .. }) {
                    self.find(expr.span, "'new X(…).member' without parentheses");
                }
            }
            ExprKind::Index { object, .. } => {
                if matches!(object.kind, ExprKind::New { args: Some(_), .. }) {
                    self.find(expr.span, "'new X(…)[i]' without parentheses");
                }
            }
            ExprKind::Call { callee, .. } => match &callee.kind {
                ExprKind::Name(id) if id.name == "Boolean" => self.find(expr.span, "'Boolean(x)'"),
                ExprKind::Name(id) if id.name == "int" => self.find(expr.span, "'int(x)'"),
                ExprKind::New { args: Some(_), .. } => {
                    self.find(expr.span, "'new X(…)(…)' without parentheses");
                }
                _ => {}
            },
            ExprKind::Object(props) => {
                for p in props {
                    match &p.key {
                        PropKey::Ident(id) => self.name(id),
                        PropKey::String(_) | PropKey::Number(..) => {
                            self.find(p.key.span(), "a quoted or numeric key in an object literal");
                        }
                    }
                }
            }
            ExprKind::Array(items) => {
                if items.iter().any(Option::is_none) {
                    self.find(expr.span, "a hole in an array literal");
                }
                let tokens = self.parse.tokens_in(expr.span);
                if tokens.len() >= 3 && tokens[tokens.len() - 2].is(crate::lex::Punct::Comma) {
                    self.find(expr.span, "a comma before the end of an array literal");
                }
            }
            ExprKind::Function(f) => {
                if f.name.is_some() {
                    self.find(expr.span, "a named function expression");
                }
            }
            ExprKind::Number(_) => {
                let text = self.parse.text(expr.span).as_bytes();
                if text.len() > 1 && text[0] == b'0' && text[1].is_ascii_digit() {
                    self.find(expr.span, "a number with a leading zero (octal in Flash 8)");
                }
            }
            _ => {}
        }
        walk_expr(self, expr);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn messages(src: &str) -> Vec<String> {
        lint_flash8(src).into_iter().map(|f| f.message).collect()
    }

    #[test]
    fn finds_every_pitfall_form() {
        let src = "const K = 1;\nfunction f():Void {}\nif (a) { function g() {} }\n\
                   var b = Boolean(x);\nvar i = int(3);\nnew X(1).m();\nvar on = 1;\no.and = 2;";
        let found = messages(src);
        assert!(found.iter().any(|m| m == "'const'"), "{found:?}");
        assert!(found.iter().any(|m| m == "a type annotation"));
        assert!(
            found
                .iter()
                .any(|m| m == "a function declared inside a block")
        );
        assert!(found.iter().any(|m| m == "'Boolean(x)'"));
        assert!(found.iter().any(|m| m == "'int(x)'"));
        assert!(found.iter().any(|m| m.starts_with("'new X(…).member'")));
        assert!(found.iter().any(|m| m.contains("'on'")));
        assert!(found.iter().any(|m| m.contains("'and'")));
    }

    #[test]
    fn literal_forms_flash8_rejects_are_found() {
        let src = "var o = {\"q\": 1, 2: 3};\nvar a = [1, , 3];\nvar b = [1, 2, ];\n\
                   var f = function g() {};\nvar n = 010;\n{url: u};";
        let found = messages(src);
        for expected in [
            "a quoted or numeric key in an object literal",
            "a hole in an array literal",
            "a comma before the end of an array literal",
            "a named function expression",
            "a number with a leading zero (octal in Flash 8)",
            "a statement label",
        ] {
            assert!(found.iter().any(|m| m == expected), "{expected}: {found:?}");
        }
        assert_eq!(
            messages("var a = [1, 2];\nvar n = 0.5 + 0;"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn timeline_names_at_the_top_level_are_found() {
        let src = "function onMouseDown(e) {}\nvar _x = 5;\nfunction f() { var onPress = 1; }";
        let found = messages(src);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].contains("'onMouseDown'") && found[1].contains("'_x'"));
    }

    #[test]
    fn as3_idioms_in_as2_documents_are_noted() {
        // AS2 components have an addEventListener of their own, with
        // string event names: only AS3's MouseEvent constants are noted.
        let src = "btn.addEventListener(MouseEvent.CLICK, go);\n\
                   MovieClip(this.root).gotoAndPlay(1, \"Quiz\");\n\
                   navigateToURL(new URLRequest(\"a.html\"));\n\
                   btn.onRelease = function () { getURL(\"a.html\"); };\n\
                   okButton.addEventListener(\"click\", listener);\n\
                   var m = MovieClip(holder);";
        let found = as3_idioms(src);
        let lines: Vec<usize> = found
            .iter()
            .map(|d| src[..d.span.start].matches('\n').count() + 1)
            .collect();
        assert_eq!(lines, vec![1, 2, 3], "{found:#?}");
        assert!(
            found
                .iter()
                .all(|d| d.severity == Severity::Info && d.code == Code::As3Idiom)
        );
    }

    #[test]
    fn clean_as2_passes() {
        let src = "stop();\nvar n; if (n === undefined) n = 0;\nfunction f(a) { var g = function () {}; }\n\
                   (new X(1)).m();\ngetURL(u, \"_blank\");";
        assert_eq!(messages(src), Vec::<String>::new());
    }
}
