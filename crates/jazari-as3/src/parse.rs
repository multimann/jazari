//! The recursive-descent parser for ActionScript 3 frame scripts.
//!
//! It accepts the statement and expression grammar of AS3 as frame scripts
//! use it, with automatic semicolon insertion and its restricted
//! productions. What only class code, namespaces, conditional compilation
//! or E4X can contain is recognised and rejected with an
//! [`as3-unsupported`](ParseCode::Unsupported) diagnostic naming the
//! [`Construct`]; everything else the tree can express (regular expression
//! literals, `Vector.<T>`, `for each`, `is`/`as`, labels, `with`) is
//! parsed and left to the translation rules to accept or report.
//!
//! Recovery is per statement: a statement that fails reports one
//! diagnostic, becomes [`StmtKind::Error`], and the parser skips to its end
//! (a `;`, a line break before a token that can start a statement, or a
//! `}` that closes the enclosing block), keeping track of the brackets the
//! broken statement opened. So one script reports one diagnostic per broken
//! statement, each at the token where the statement stopped making sense.

use std::collections::VecDeque;

use crate::Span;
use crate::ast::*;
use crate::lex::{Keyword, Lexer, Punct, Token, TokenKind};

/// Deepest nesting a script may have, counted in statements, assignment
/// expressions and unary operands along one path (a parenthesis or bracket
/// costs two). Real frame scripts stay far below it; deeper input comes
/// from a broken or hostile file. The limit bounds the parser's recursion.
/// It does not bound chains, which the parser builds in a loop (`a + b +
/// …`, `a.b.c…`, `f()()…`); [`MAX_EXPR_DEPTH`] does.
pub const MAX_NESTING: usize = 128;

/// Deepest expression tree a chain may build: a binary operator chain or
/// a run of member, index and call accessors makes the tree one level
/// deeper per link, function-expression bodies included. With
/// [`MAX_NESTING`] it bounds the depth of the whole tree, so recursive
/// walks over it (and dropping it) stay within an ordinary thread's stack.
/// A longer chain is reported (`as3-unsupported`) and its statement left
/// out.
pub const MAX_EXPR_DEPTH: usize = 500;

/// The stable code of a [`ParseDiagnostic`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParseCode {
    /// `as3-syntax`: the text is not valid ActionScript 3.
    Syntax,
    /// `as3-unsupported`: valid ActionScript 3 that the translator never
    /// handles; [`ParseDiagnostic::construct`] names it.
    Unsupported,
}

impl ParseCode {
    /// The code as printed and asserted by tests.
    pub fn as_str(self) -> &'static str {
        match self {
            ParseCode::Syntax => "as3-syntax",
            ParseCode::Unsupported => "as3-unsupported",
        }
    }
}

/// A construct the parser recognises only to reject it.
///
/// Whole constructs (a package, a class, E4X, a qualified name) become an
/// error node in the tree. Wrappers (an attribute such as `private`, a
/// `CONFIG::X` condition, `get`/`set` on a function) are reported, and what
/// they wrap is parsed and kept as if they were absent, so its own errors
/// are found too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Construct {
    /// `package … { }`.
    Package,
    /// `class … { }`.
    Class,
    /// `interface … { }`.
    Interface,
    /// `namespace name = "uri";`.
    NamespaceDeclaration,
    /// `use namespace name;`.
    UseNamespace,
    /// `ns::name`.
    QualifiedName,
    /// `CONFIG::NAME { }` and `CONFIG::NAME` before a declaration.
    ConditionalCompilation,
    /// `public`, `private`, `protected`, `internal`, `static`, `final`,
    /// `override`, `dynamic` or `native` before a declaration.
    Attribute,
    /// `function get name()` and `function set name(v)`.
    Accessor,
    /// An E4X XML or XMLList literal.
    XmlLiteral,
    /// E4X attribute access, `x.@name` or `@name`.
    XmlAttribute,
    /// E4X descendant access, `x..name`.
    XmlDescendants,
    /// An E4X filter, `x.(condition)`.
    XmlFilter,
    /// `default xml namespace = …`.
    DefaultXmlNamespace,
    /// A chain of operators or accessors deeper than [`MAX_EXPR_DEPTH`].
    DeepExpression,
}

impl Construct {
    /// A short name of the construct, for summaries.
    pub fn name(self) -> &'static str {
        match self {
            Construct::Package => "package",
            Construct::Class => "class",
            Construct::Interface => "interface",
            Construct::NamespaceDeclaration => "namespace declaration",
            Construct::UseNamespace => "use namespace",
            Construct::QualifiedName => "namespace-qualified name",
            Construct::ConditionalCompilation => "conditional compilation",
            Construct::Attribute => "declaration attribute",
            Construct::Accessor => "getter or setter",
            Construct::XmlLiteral => "E4X literal",
            Construct::XmlAttribute => "E4X attribute access",
            Construct::XmlDescendants => "E4X descendant access",
            Construct::XmlFilter => "E4X filter",
            Construct::DefaultXmlNamespace => "default xml namespace",
            Construct::DeepExpression => "expression too deep",
        }
    }
}

/// A parse error. Every parse diagnostic is an error: a script with one is
/// not translated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseDiagnostic {
    /// The stable code.
    pub code: ParseCode,
    /// For [`ParseCode::Unsupported`], the construct.
    pub construct: Option<Construct>,
    /// The offending text (empty at the end of the script).
    pub span: Span,
    /// The message, in the form `<what is wrong>; <what to do>` where there
    /// is something to do.
    pub message: String,
}

/// The diagnostic is already recorded; unwind to the statement.
struct Fail;

type PResult<T> = Result<T, Fail>;

/// A statement rule, chosen by the first token.
type StmtRule<'s> = fn(&mut Parser<'s>) -> PResult<StmtKind>;

/// A primary-expression rule, chosen by the first token.
type ExprRule<'s> = fn(&mut Parser<'s>) -> PResult<ExprKind>;

/// An accessor rule: the parser, the expression accessed and its start.
type AccessRule<'s> = fn(&mut Parser<'s>, Expr, usize) -> PResult<ExprKind>;

/// A bracket consumed and not yet closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Open {
    /// `(`.
    Paren,
    /// The `(` of a `for` head, where `;` is part of the statement.
    ForHead,
    /// `[`.
    Bracket,
    /// `{`.
    Brace,
}

/// Where a statement list ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListEnd {
    /// The end of the script.
    Eof,
    /// A `}`.
    Brace,
    /// `case`, `default` or `}` (a clause of a switch).
    Clause,
}

/// The parser state for one script.
pub(crate) struct Parser<'s> {
    src: &'s str,
    lexer: Lexer<'s>,
    /// The current token, not yet consumed.
    cur: Token,
    /// Tokens lexed after `cur` for lookahead.
    ahead: VecDeque<Token>,
    /// Consumed tokens, in order.
    tokens: Vec<Token>,
    diagnostics: Vec<ParseDiagnostic>,
    /// Current nesting of statements and expressions.
    depth: usize,
    /// Brackets consumed and not yet closed.
    brackets: Vec<Open>,
    /// Number of `switch` bodies being parsed.
    switches: usize,
    /// The nesting depth of the statement that is the body of the
    /// innermost `do`, where `while` ends a statement as `else` does.
    do_body: Option<usize>,
}

impl<'s> Parser<'s> {
    pub(crate) fn new(src: &'s str) -> Self {
        let mut lexer = Lexer::new(src);
        let cur = lexer.next_token();
        Self {
            src,
            lexer,
            cur,
            ahead: VecDeque::new(),
            tokens: Vec::new(),
            diagnostics: Vec::new(),
            depth: 0,
            brackets: Vec::new(),
            switches: 0,
            do_body: None,
        }
    }

    /// Parses the whole script.
    pub(crate) fn parse_script(mut self) -> (Script, Vec<Token>, Vec<ParseDiagnostic>) {
        let body = self.parse_list(ListEnd::Eof);
        // The end-of-script token carries the trailing trivia.
        self.tokens.push(self.cur);
        let script = Script {
            body,
            span: Span::new(0, self.src.len()),
        };
        (script, self.tokens, self.diagnostics)
    }

    // ---- Tokens -------------------------------------------------------

    fn text(&self, tok: Token) -> &'s str {
        tok.text(self.src)
    }

    /// Consumes the current token and returns it.
    fn bump(&mut self) -> Token {
        let tok = self.cur;
        if tok.kind == TokenKind::Eof {
            return tok;
        }
        self.tokens.push(tok);
        match tok.kind {
            TokenKind::Punct(Punct::LParen) => self.brackets.push(Open::Paren),
            TokenKind::Punct(Punct::LBracket) => self.brackets.push(Open::Bracket),
            TokenKind::Punct(Punct::LBrace) => self.brackets.push(Open::Brace),
            TokenKind::Punct(close @ (Punct::RParen | Punct::RBracket | Punct::RBrace)) => {
                let matches = |open: &Open| match close {
                    Punct::RParen => matches!(open, Open::Paren | Open::ForHead),
                    Punct::RBracket => *open == Open::Bracket,
                    _ => *open == Open::Brace,
                };
                if let Some(i) = self.brackets.iter().rposition(matches) {
                    self.brackets.truncate(i);
                }
            }
            _ => {}
        }
        self.cur = match self.ahead.pop_front() {
            Some(t) => t,
            None => self.lexer.next_token(),
        };
        tok
    }

    /// The token `n` places after the current one (`n` ≥ 1).
    fn peek(&mut self, n: usize) -> Token {
        while self.ahead.len() < n {
            let t = self.lexer.next_token();
            self.ahead.push_back(t);
        }
        self.ahead[n - 1]
    }

    /// End of the last consumed token (0 before the first).
    fn prev_end(&self) -> usize {
        self.tokens.last().map_or(0, |t| t.span.end)
    }

    /// A span from `start` to the end of the last consumed token.
    fn span_from(&self, start: usize) -> Span {
        Span::new(start, self.prev_end().max(start))
    }

    fn at(&self, p: Punct) -> bool {
        self.cur.is(p)
    }

    fn at_keyword(&self, k: Keyword) -> bool {
        self.cur.is_keyword(k)
    }

    /// Whether the current token is the identifier `word` (a contextual
    /// keyword).
    fn at_word(&self, word: &str) -> bool {
        self.cur.kind == TokenKind::Ident && self.text(self.cur) == word
    }

    fn is_word(&self, tok: Token, word: &str) -> bool {
        tok.kind == TokenKind::Ident && self.text(tok) == word
    }

    fn eat(&mut self, p: Punct) -> bool {
        let found = self.at(p);
        if found {
            self.bump();
        }
        found
    }

    fn expect(&mut self, p: Punct) -> PResult<Token> {
        if self.at(p) {
            Ok(self.bump())
        } else {
            Err(self.unexpected(&format!("'{}'", p.as_str())))
        }
    }

    fn expect_keyword(&mut self, k: Keyword) -> PResult<Token> {
        if self.at_keyword(k) {
            Ok(self.bump())
        } else {
            Err(self.unexpected(&format!("'{}'", k.as_str())))
        }
    }

    // ---- Diagnostics --------------------------------------------------

    fn error(&mut self, span: Span, message: String) -> Fail {
        self.diagnostics.push(ParseDiagnostic {
            code: ParseCode::Syntax,
            construct: None,
            span,
            message,
        });
        Fail
    }

    fn unsupported(&mut self, span: Span, construct: Construct, message: String) -> Fail {
        self.diagnostics.push(ParseDiagnostic {
            code: ParseCode::Unsupported,
            construct: Some(construct),
            span,
            message,
        });
        Fail
    }

    /// Reports the current token where `expected` should be. A lexical
    /// error token reports its own message instead.
    fn unexpected(&mut self, expected: &str) -> Fail {
        let tok = self.cur;
        if let TokenKind::Error(e) = tok.kind {
            return self.error(tok.span, e.message(self.text(tok)));
        }
        let found = self.describe(tok);
        // At the end, point just after the last token, not after the
        // trailing comments and line breaks.
        let span = if tok.kind == TokenKind::Eof {
            Span::new(self.prev_end(), self.prev_end())
        } else {
            tok.span
        };
        self.error(span, format!("expected {expected} but found {found}"))
    }

    /// How a token is named in messages.
    fn describe(&self, tok: Token) -> String {
        match tok.kind {
            TokenKind::Eof => "the end of the script".into(),
            TokenKind::String => "a string".into(),
            TokenKind::Regex => "a regular expression".into(),
            TokenKind::Xml => "an E4X literal".into(),
            _ => {
                let text = self.text(tok);
                match text.char_indices().nth(24) {
                    Some((cut, _)) => format!("'{}…'", &text[..cut]),
                    None => format!("'{text}'"),
                }
            }
        }
    }

    fn enter(&mut self) -> PResult<()> {
        if self.depth >= MAX_NESTING {
            let span = self.cur.span;
            return Err(self.error(
                span,
                format!(
                    "the script nests more than {MAX_NESTING} levels deep; split it into smaller functions"
                ),
            ));
        }
        self.depth += 1;
        Ok(())
    }

    fn leave(&mut self) {
        self.depth -= 1;
    }

    // ---- Recovery -----------------------------------------------------

    /// Whether `tok` can start a statement (recovery stops before such a
    /// token when a line break precedes it).
    fn can_start_statement(&self, tok: Token) -> bool {
        match tok.kind {
            TokenKind::Ident
            | TokenKind::Number
            | TokenKind::String
            | TokenKind::Regex
            | TokenKind::Xml => true,
            TokenKind::Keyword(k) => !matches!(
                k,
                Keyword::As
                    | Keyword::Case
                    | Keyword::Catch
                    | Keyword::Default
                    | Keyword::Else
                    | Keyword::Extends
                    | Keyword::Finally
                    | Keyword::Implements
                    | Keyword::In
                    | Keyword::Instanceof
                    | Keyword::Is
            ),
            TokenKind::Punct(p) => matches!(
                p,
                Punct::LBrace
                    | Punct::LParen
                    | Punct::LBracket
                    | Punct::Semi
                    | Punct::Bang
                    | Punct::Tilde
                    | Punct::Plus
                    | Punct::Minus
                    | Punct::PlusPlus
                    | Punct::MinusMinus
                    | Punct::Slash
                    | Punct::SlashEq
                    | Punct::Lt
                    | Punct::At
            ),
            TokenKind::Error(_) | TokenKind::Eof => false,
        }
    }

    /// Whether `tok` starts a statement and cannot continue an expression,
    /// so a line break before it ends a statement even inside brackets the
    /// statement left open.
    fn starts_statement_only(tok: Token) -> bool {
        matches!(
            tok.kind,
            TokenKind::Keyword(
                Keyword::Var
                    | Keyword::Const
                    | Keyword::If
                    | Keyword::For
                    | Keyword::While
                    | Keyword::Do
                    | Keyword::Switch
                    | Keyword::Try
                    | Keyword::Return
                    | Keyword::Break
                    | Keyword::Continue
                    | Keyword::Throw
                    | Keyword::Import
                    | Keyword::Package
                    | Keyword::Class
                    | Keyword::Interface
                    | Keyword::With
            )
        )
    }

    /// Skips the rest of a broken statement that started with `depth`
    /// brackets open and `count` tokens consumed.
    fn recover(&mut self, depth: usize, count: usize) {
        // Always move: the statement may have failed on its first token.
        if self.tokens.len() == count && !self.at(Punct::RBrace) {
            self.bump();
        }
        loop {
            let tok = self.cur;
            if tok.kind == TokenKind::Eof {
                break;
            }
            if self.brackets.len() <= depth {
                if tok.is(Punct::Semi) {
                    self.bump();
                    break;
                }
                if tok.is(Punct::RBrace)
                    || (self.switches > 0
                        && (tok.is_keyword(Keyword::Case) || tok.is_keyword(Keyword::Default)))
                    || (tok.newline_before && self.can_start_statement(tok))
                {
                    break;
                }
            } else {
                // Inside brackets the statement opened: a `;` (which only a
                // `for` head may hold), a `}` that closes none of them, or a
                // statement keyword on a new line ends it; the open
                // brackets are forgotten.
                if tok.is(Punct::Semi)
                    && matches!(self.brackets.last(), Some(Open::Paren | Open::Bracket))
                {
                    self.bump();
                    self.brackets.truncate(depth);
                    break;
                }
                let opened_brace = self.brackets[depth..].contains(&Open::Brace);
                if (tok.is(Punct::RBrace) && !opened_brace)
                    || (tok.newline_before && Self::starts_statement_only(tok))
                {
                    self.brackets.truncate(depth);
                    break;
                }
            }
            self.bump();
        }
    }

    // ---- Statements ---------------------------------------------------

    /// Parses statements up to `end` (not consumed).
    fn parse_list(&mut self, end: ListEnd) -> Vec<Stmt> {
        let mut body = Vec::new();
        loop {
            let tok = self.cur;
            if tok.kind == TokenKind::Eof {
                break;
            }
            if tok.is(Punct::RBrace) {
                if end != ListEnd::Eof {
                    break;
                }
                let found = self.describe(tok);
                self.error(tok.span, format!("unexpected {found}: no block is open"));
                self.bump();
                continue;
            }
            if end == ListEnd::Clause
                && (tok.is_keyword(Keyword::Case) || tok.is_keyword(Keyword::Default))
            {
                break;
            }
            body.push(self.parse_statement_recovering());
        }
        body
    }

    fn parse_statement_recovering(&mut self) -> Stmt {
        let start = self.cur.span.start;
        let depth = self.brackets.len();
        let count = self.tokens.len();
        match self.parse_statement() {
            Ok(stmt) => stmt,
            Err(Fail) => {
                self.recover(depth, count);
                Stmt {
                    kind: StmtKind::Error,
                    span: self.span_from(start),
                }
            }
        }
    }

    fn parse_statement(&mut self) -> PResult<Stmt> {
        self.enter()?;
        let result = self.parse_statement_inner();
        self.leave();
        result
    }

    fn parse_statement_inner(&mut self) -> PResult<Stmt> {
        let start = self.cur.span.start;
        // Pick the rule, then call it once. Statements nest through this
        // frame, and in a debug build every arm's temporaries would share it.
        let rule: StmtRule<'s> = match self.cur.kind {
            TokenKind::Punct(Punct::LBrace) => |p| Ok(StmtKind::Block(p.parse_block()?)),
            TokenKind::Punct(Punct::Semi) => |p| {
                p.bump();
                Ok(StmtKind::Empty)
            },
            TokenKind::Keyword(Keyword::Var | Keyword::Const) => |p| {
                let decl = p.parse_var_decl(false)?;
                p.semi();
                Ok(StmtKind::Var(decl))
            },
            TokenKind::Keyword(Keyword::Function) => Self::parse_function_statement,
            TokenKind::Keyword(Keyword::If) => Self::parse_if,
            TokenKind::Keyword(Keyword::While) => Self::parse_while,
            TokenKind::Keyword(Keyword::Do) => Self::parse_do,
            TokenKind::Keyword(Keyword::For) => Self::parse_for,
            TokenKind::Keyword(Keyword::Switch) => Self::parse_switch,
            TokenKind::Keyword(Keyword::Break | Keyword::Continue) => Self::parse_jump,
            TokenKind::Keyword(Keyword::Return) => Self::parse_return,
            TokenKind::Keyword(Keyword::Throw) => Self::parse_throw,
            TokenKind::Keyword(Keyword::Try) => Self::parse_try,
            TokenKind::Keyword(Keyword::With) => Self::parse_with,
            TokenKind::Keyword(Keyword::Import) => Self::parse_import,
            TokenKind::Keyword(Keyword::Package | Keyword::Class | Keyword::Interface) => {
                Self::parse_definition
            }
            TokenKind::Keyword(
                Keyword::Public | Keyword::Private | Keyword::Protected | Keyword::Internal,
            ) => Self::parse_attributed,
            TokenKind::Keyword(Keyword::Use) => Self::parse_use,
            TokenKind::Keyword(Keyword::Default) => Self::parse_default_statement,
            TokenKind::Ident => Self::parse_ident_statement,
            _ => Self::parse_expression_statement,
        };
        let kind = rule(self)?;
        Ok(Stmt {
            kind,
            span: self.span_from(start),
        })
    }

    /// A function declaration, or a function expression statement.
    fn parse_function_statement(&mut self) -> PResult<StmtKind> {
        if self.peek(1).kind != TokenKind::Ident {
            return self.parse_expression_statement();
        }
        Ok(StmtKind::Function(Box::new(self.parse_function()?)))
    }

    fn parse_while(&mut self) -> PResult<StmtKind> {
        self.bump();
        let test = self.parse_paren_expr()?;
        let body = Box::new(self.parse_statement()?);
        Ok(StmtKind::While { test, body })
    }

    fn parse_do(&mut self) -> PResult<StmtKind> {
        self.bump();
        let outer = self.do_body.replace(self.depth + 1);
        let body = self.parse_statement();
        self.do_body = outer;
        let body = Box::new(body?);
        self.expect_keyword(Keyword::While)?;
        let test = self.parse_paren_expr()?;
        self.semi();
        Ok(StmtKind::DoWhile { body, test })
    }

    /// `break` or `continue`, with an optional label on the same line.
    fn parse_jump(&mut self) -> PResult<StmtKind> {
        let is_break = self.bump().is_keyword(Keyword::Break);
        let label = if self.cur.kind == TokenKind::Ident && !self.cur.newline_before {
            Some(self.parse_ident()?)
        } else {
            None
        };
        self.semi();
        Ok(if is_break {
            StmtKind::Break { label }
        } else {
            StmtKind::Continue { label }
        })
    }

    fn parse_return(&mut self) -> PResult<StmtKind> {
        self.bump();
        let value = if self.cur.newline_before
            || self.at(Punct::Semi)
            || self.at(Punct::RBrace)
            || self.at_keyword(Keyword::Else)
            || self.cur.kind == TokenKind::Eof
        {
            None
        } else {
            Some(self.parse_expression(false)?)
        };
        self.semi();
        Ok(StmtKind::Return { value })
    }

    fn parse_throw(&mut self) -> PResult<StmtKind> {
        let span = self.bump().span;
        if self.cur.newline_before {
            return Err(self.error(
                span,
                "expected an expression after 'throw' on the same line".into(),
            ));
        }
        let value = self.parse_expression(false)?;
        self.semi();
        Ok(StmtKind::Throw { value })
    }

    fn parse_with(&mut self) -> PResult<StmtKind> {
        self.bump();
        let object = self.parse_paren_expr()?;
        let body = Box::new(self.parse_statement()?);
        Ok(StmtKind::With { object, body })
    }

    /// `package`, `class` or `interface`: always rejected.
    fn parse_definition(&mut self) -> PResult<StmtKind> {
        let (construct, message) = match self.cur.kind {
            TokenKind::Keyword(Keyword::Package) => (
                Construct::Package,
                "a package block is ActionScript 3 class code, which is not translated; \
                 only frame-script code is",
            ),
            TokenKind::Keyword(Keyword::Class) => (
                Construct::Class,
                "a class definition is ActionScript 3 class code, which is not translated; \
                 only frame-script code is",
            ),
            _ => (
                Construct::Interface,
                "an interface definition is ActionScript 3 class code, which is not \
                 translated; only frame-script code is",
            ),
        };
        Err(self.reject_definition(construct, message))
    }

    /// `use namespace` (rejected), or an expression statement.
    fn parse_use(&mut self) -> PResult<StmtKind> {
        let next = self.peek(1);
        if !self.is_word(next, "namespace") {
            return self.parse_expression_statement();
        }
        let start = self.bump().span.start;
        self.bump();
        let span = self.span_from(start);
        Err(self.unsupported(
            span,
            Construct::UseNamespace,
            "'use namespace' is not supported: namespaces are out of scope".into(),
        ))
    }

    /// `default xml namespace` (rejected), or an expression statement.
    fn parse_default_statement(&mut self) -> PResult<StmtKind> {
        let (next, after) = (self.peek(1), self.peek(2));
        if !(self.is_word(next, "xml") && self.is_word(after, "namespace")) {
            return self.parse_expression_statement();
        }
        let start = self.cur.span.start;
        for _ in 0..3 {
            self.bump();
        }
        let span = self.span_from(start);
        Err(self.unsupported(
            span,
            Construct::DefaultXmlNamespace,
            "'default xml namespace' is not supported: E4X is out of scope".into(),
        ))
    }

    /// Statements that start with an identifier: labels, `include`,
    /// namespace declarations, contextual attributes, `CONFIG::X`, and
    /// otherwise an expression statement.
    fn parse_ident_statement(&mut self) -> PResult<StmtKind> {
        let start = self.cur.span.start;
        let next = self.peek(1);
        let same_line = !next.newline_before;
        let word = self.text(self.cur);
        if next.is(Punct::Colon) {
            let label = self.parse_ident()?;
            self.bump();
            let body = Box::new(self.parse_statement()?);
            return Ok(StmtKind::Labeled { label, body });
        }
        if word == "include" && next.kind == TokenKind::String {
            self.bump();
            let path = self.parse_string_lit()?;
            self.semi();
            return Ok(StmtKind::Include { path });
        }
        if word == "namespace" && same_line && next.kind == TokenKind::Ident {
            self.bump();
            self.bump();
            let span = self.span_from(start);
            return Err(self.unsupported(
                span,
                Construct::NamespaceDeclaration,
                "a namespace declaration is not supported: namespaces are out of scope".into(),
            ));
        }
        if matches!(word, "static" | "final" | "override" | "dynamic" | "native")
            && same_line
            && self.starts_definition(next)
        {
            return self.parse_attributed();
        }
        if next.is(Punct::ColonColon) && self.peek(2).kind == TokenKind::Ident {
            let after = self.peek(3);
            if after.is(Punct::LBrace) || self.starts_definition(after) {
                for _ in 0..3 {
                    self.bump();
                }
                let span = self.span_from(start);
                let text = span.text(self.src).to_owned();
                self.unsupported(
                    span,
                    Construct::ConditionalCompilation,
                    format!(
                        "'{text}' (conditional compilation) is not supported; remove the \
                         condition and keep or delete the code it guards"
                    ),
                );
                return self.parse_statement().map(|s| s.kind);
            }
        }
        self.parse_expression_statement()
    }

    /// Whether `tok` starts a definition an attribute can precede.
    fn starts_definition(&self, tok: Token) -> bool {
        match tok.kind {
            TokenKind::Keyword(
                Keyword::Var
                | Keyword::Const
                | Keyword::Function
                | Keyword::Class
                | Keyword::Interface
                | Keyword::Public
                | Keyword::Private
                | Keyword::Protected
                | Keyword::Internal,
            ) => true,
            TokenKind::Ident => matches!(
                self.text(tok),
                "static" | "final" | "override" | "dynamic" | "native" | "namespace"
            ),
            _ => false,
        }
    }

    /// An attribute (`private`, `static` …) and the definition after it.
    fn parse_attributed(&mut self) -> PResult<StmtKind> {
        let next = self.peek(1);
        if !self.starts_definition(next) {
            // A reserved attribute word on its own.
            return Err(self.unexpected("a statement"));
        }
        let tok = self.bump();
        let word = self.text(tok);
        self.unsupported(
            tok.span,
            Construct::Attribute,
            format!(
                "the attribute '{word}' belongs to class code and is not supported in a frame \
                 script; remove it"
            ),
        );
        self.parse_statement().map(|s| s.kind)
    }

    /// Reports `package`, `class` or `interface` and skips the definition:
    /// its header up to `{`, then the braced body.
    fn reject_definition(&mut self, construct: Construct, message: &str) -> Fail {
        let start = self.cur.span.start;
        self.bump();
        let mut header_end = self.prev_end();
        while !matches!(
            self.cur.kind,
            TokenKind::Eof | TokenKind::Punct(Punct::LBrace | Punct::Semi | Punct::RBrace)
        ) {
            header_end = self.bump().span.end;
        }
        let fail = self.unsupported(Span::new(start, header_end), construct, message.to_owned());
        if self.at(Punct::LBrace) {
            let depth = self.brackets.len();
            self.bump();
            while self.brackets.len() > depth && self.cur.kind != TokenKind::Eof {
                self.bump();
            }
            self.brackets.truncate(depth);
        }
        fail
    }

    fn parse_expression_statement(&mut self) -> PResult<StmtKind> {
        if !self.can_start_statement(self.cur) {
            return Err(self.unexpected("a statement"));
        }
        let expr = self.parse_expression(false)?;
        self.semi();
        Ok(StmtKind::Expr(expr))
    }

    /// Ends a statement: a `;`, or an inserted one before a line break, a
    /// `}`, `else`, the `while` of a `do` or the end (AS3 compilers accept
    /// `if (a) b() else c()` and `do i++ while (i < 3)` on one line).
    /// Otherwise reports the missing `;` and skips the rest of the line,
    /// keeping the statement parsed so far.
    fn semi(&mut self) {
        if self.eat(Punct::Semi) {
            return;
        }
        let tok = self.cur;
        if tok.newline_before
            || tok.is(Punct::RBrace)
            || tok.is_keyword(Keyword::Else)
            || (tok.is_keyword(Keyword::While) && self.do_body == Some(self.depth))
            || tok.kind == TokenKind::Eof
        {
            return;
        }
        self.unexpected("';' or a line break");
        let depth = self.brackets.len();
        let count = self.tokens.len();
        self.recover(depth, count);
    }

    fn parse_block(&mut self) -> PResult<Block> {
        let start = self.expect(Punct::LBrace)?.span.start;
        let body = self.parse_list(ListEnd::Brace);
        self.expect(Punct::RBrace)?;
        Ok(Block {
            body,
            span: self.span_from(start),
        })
    }

    fn parse_paren_expr(&mut self) -> PResult<Expr> {
        self.expect(Punct::LParen)?;
        let expr = self.parse_expression(false)?;
        self.expect(Punct::RParen)?;
        Ok(expr)
    }

    fn parse_if(&mut self) -> PResult<StmtKind> {
        self.bump();
        let test = self.parse_paren_expr()?;
        let then = Box::new(self.parse_statement()?);
        let otherwise = if self.at_keyword(Keyword::Else) {
            self.bump();
            Some(Box::new(self.parse_statement()?))
        } else {
            None
        };
        Ok(StmtKind::If {
            test,
            then,
            otherwise,
        })
    }

    fn parse_for(&mut self) -> PResult<StmtKind> {
        self.bump();
        let each = self.at_word("each");
        if each {
            self.bump();
        }
        self.expect(Punct::LParen)?;
        if let Some(open) = self.brackets.last_mut() {
            *open = Open::ForHead;
        }
        let init = if self.at(Punct::Semi) && !each {
            None
        } else if self.at_keyword(Keyword::Var) || self.at_keyword(Keyword::Const) {
            Some(ForInit::Var(self.parse_var_decl(true)?))
        } else {
            Some(ForInit::Expr(self.parse_expression(true)?))
        };
        if each || self.at_keyword(Keyword::In) {
            let left = match init {
                Some(ForInit::Var(decl)) if decl.decls.len() == 1 => ForInit::Var(decl),
                Some(ForInit::Var(decl)) => {
                    return Err(self.error(
                        decl.span,
                        "a for-in loop declares exactly one variable".into(),
                    ));
                }
                Some(ForInit::Expr(e)) => {
                    self.check_target(&e, "the loop variable of a for-in loop")?;
                    ForInit::Expr(e)
                }
                None => return Err(self.unexpected("a loop variable")),
            };
            self.expect_keyword(Keyword::In)?;
            let right = self.parse_expression(false)?;
            self.expect(Punct::RParen)?;
            let body = Box::new(self.parse_statement()?);
            return Ok(StmtKind::ForIn {
                each,
                left,
                right,
                body,
            });
        }
        self.expect(Punct::Semi)?;
        let test = if self.at(Punct::Semi) {
            None
        } else {
            Some(self.parse_expression(false)?)
        };
        self.expect(Punct::Semi)?;
        let update = if self.at(Punct::RParen) {
            None
        } else {
            Some(self.parse_expression(false)?)
        };
        self.expect(Punct::RParen)?;
        let body = Box::new(self.parse_statement()?);
        Ok(StmtKind::For {
            init,
            test,
            update,
            body,
        })
    }

    fn parse_switch(&mut self) -> PResult<StmtKind> {
        self.bump();
        let discriminant = self.parse_paren_expr()?;
        self.expect(Punct::LBrace)?;
        self.switches += 1;
        let cases = self.parse_cases();
        self.switches -= 1;
        self.expect(Punct::RBrace)?;
        Ok(StmtKind::Switch {
            discriminant,
            cases,
        })
    }

    fn parse_cases(&mut self) -> Vec<SwitchCase> {
        let mut cases = Vec::new();
        while !self.at(Punct::RBrace) && self.cur.kind != TokenKind::Eof {
            let start = self.cur.span.start;
            let test = if self.at_keyword(Keyword::Case) {
                self.bump();
                let depth = self.brackets.len();
                let count = self.tokens.len();
                let test = match self.parse_expression(false).and_then(|e| {
                    self.expect(Punct::Colon)?;
                    Ok(e)
                }) {
                    Ok(e) => e,
                    Err(Fail) => {
                        self.recover(depth, count);
                        self.eat(Punct::Colon);
                        Expr {
                            kind: ExprKind::Error,
                            span: self.span_from(start),
                        }
                    }
                };
                Some(test)
            } else if self.at_keyword(Keyword::Default) && self.peek(1).is(Punct::Colon) {
                self.bump();
                self.bump();
                None
            } else {
                // Statements before the first clause: report once and skip
                // to the next clause.
                self.unexpected("'case', 'default' or '}'");
                let depth = self.brackets.len();
                self.bump();
                while !(self.cur.kind == TokenKind::Eof
                    || (self.brackets.len() <= depth
                        && (self.at(Punct::RBrace)
                            || self.at_keyword(Keyword::Case)
                            || self.at_keyword(Keyword::Default))))
                {
                    self.bump();
                }
                continue;
            };
            let body = self.parse_list(ListEnd::Clause);
            cases.push(SwitchCase {
                test,
                body,
                span: self.span_from(start),
            });
        }
        cases
    }

    fn parse_try(&mut self) -> PResult<StmtKind> {
        self.bump();
        let block = self.parse_block()?;
        let mut catches = Vec::new();
        while self.at_keyword(Keyword::Catch) {
            let start = self.bump().span.start;
            self.expect(Punct::LParen)?;
            let param = self.parse_ident()?;
            let ty = self.parse_annotation()?;
            self.expect(Punct::RParen)?;
            let body = self.parse_block()?;
            catches.push(Catch {
                param,
                ty,
                body,
                span: self.span_from(start),
            });
        }
        let finally = if self.at_keyword(Keyword::Finally) {
            self.bump();
            Some(self.parse_block()?)
        } else {
            None
        };
        if catches.is_empty() && finally.is_none() {
            return Err(self.unexpected("'catch' or 'finally'"));
        }
        Ok(StmtKind::Try {
            block,
            catches,
            finally,
        })
    }

    fn parse_import(&mut self) -> PResult<StmtKind> {
        self.bump();
        let start = self.cur.span.start;
        let mut path = vec![self.parse_name()?];
        let mut wildcard = false;
        while self.eat(Punct::Dot) {
            if self.eat(Punct::Star) {
                wildcard = true;
                break;
            }
            path.push(self.parse_name()?);
        }
        let span = self.span_from(start);
        self.semi();
        Ok(StmtKind::Import(Import {
            path,
            wildcard,
            span,
        }))
    }

    fn parse_var_decl(&mut self, no_in: bool) -> PResult<VarDecl> {
        let start = self.cur.span.start;
        let constant = self.bump().is_keyword(Keyword::Const);
        let mut decls = Vec::new();
        loop {
            let name = self.parse_ident()?;
            let ty = self.parse_annotation()?;
            let init = if self.eat(Punct::Eq) {
                Some(self.parse_assign(no_in)?)
            } else {
                None
            };
            decls.push(Declarator {
                span: self.span_from(name.span.start),
                name,
                ty,
                init,
            });
            if !self.eat(Punct::Comma) {
                break;
            }
        }
        Ok(VarDecl {
            constant,
            decls,
            span: self.span_from(start),
        })
    }

    /// A function declaration or expression, at `function`.
    fn parse_function(&mut self) -> PResult<Function> {
        let start = self.bump().span.start;
        if (self.at_word("get") || self.at_word("set")) && self.peek(1).kind == TokenKind::Ident {
            let word = self.bump();
            let span = Span::new(word.span.start, self.cur.span.end);
            let text = span.text(self.src).to_owned();
            self.unsupported(
                span,
                Construct::Accessor,
                format!(
                    "the accessor 'function {text}' is class code and is not supported in a \
                     frame script; use a plain function"
                ),
            );
        }
        let name = if self.cur.kind == TokenKind::Ident {
            Some(self.parse_ident()?)
        } else {
            None
        };
        self.expect(Punct::LParen)?;
        let mut params = Vec::new();
        while !self.at(Punct::RParen) {
            let param_start = self.cur.span.start;
            let rest = self.eat(Punct::Ellipsis);
            let name = self.parse_ident()?;
            let ty = self.parse_annotation()?;
            let default = if !rest && self.eat(Punct::Eq) {
                Some(self.parse_assign(false)?)
            } else {
                None
            };
            params.push(Param {
                name,
                ty,
                default,
                rest,
                span: self.span_from(param_start),
            });
            if rest || !self.eat(Punct::Comma) {
                break;
            }
        }
        self.expect(Punct::RParen)?;
        let return_type = self.parse_annotation()?;
        let body = self.parse_block()?;
        Ok(Function {
            name,
            params,
            return_type,
            body,
            span: self.span_from(start),
        })
    }

    // ---- Names and types ----------------------------------------------

    fn parse_ident(&mut self) -> PResult<Ident> {
        if self.cur.kind == TokenKind::Ident {
            let tok = self.bump();
            Ok(Ident {
                name: self.text(tok).to_owned(),
                span: tok.span,
            })
        } else {
            Err(self.unexpected("a name"))
        }
    }

    /// A name after `.` or in a package path: reserved words are allowed.
    fn parse_name(&mut self) -> PResult<Ident> {
        if matches!(self.cur.kind, TokenKind::Ident | TokenKind::Keyword(_)) {
            let tok = self.bump();
            Ok(Ident {
                name: self.text(tok).to_owned(),
                span: tok.span,
            })
        } else {
            Err(self.unexpected("a name"))
        }
    }

    fn parse_string_lit(&mut self) -> PResult<StrLit> {
        if self.cur.kind != TokenKind::String {
            return Err(self.unexpected("a string"));
        }
        let tok = self.bump();
        Ok(StrLit {
            value: decode_string(self.text(tok)),
            span: tok.span,
        })
    }

    /// `: Type`, when present.
    fn parse_annotation(&mut self) -> PResult<Option<TypeExpr>> {
        if self.eat(Punct::Colon) {
            Ok(Some(self.parse_type()?))
        } else {
            Ok(None)
        }
    }

    fn parse_type(&mut self) -> PResult<TypeExpr> {
        self.enter()?;
        let result = self.parse_type_inner();
        self.leave();
        result
    }

    fn parse_type_inner(&mut self) -> PResult<TypeExpr> {
        let start = self.cur.span.start;
        if self.eat(Punct::Star) {
            return Ok(TypeExpr {
                kind: TypeKind::Any,
                span: self.span_from(start),
            });
        }
        if self.at_keyword(Keyword::Void) {
            self.bump();
            return Ok(TypeExpr {
                kind: TypeKind::Void,
                span: self.span_from(start),
            });
        }
        if self.cur.kind != TokenKind::Ident {
            return Err(self.unexpected("a type"));
        }
        let mut path = vec![self.parse_ident()?];
        while self.at(Punct::Dot) {
            self.bump();
            path.push(self.parse_name()?);
        }
        let args = if self.eat(Punct::DotLt) {
            self.parse_type_args()?
        } else {
            Vec::new()
        };
        Ok(TypeExpr {
            kind: TypeKind::Named { path, args },
            span: self.span_from(start),
        })
    }

    /// The types after `.<` up to and including the closing `>`.
    fn parse_type_args(&mut self) -> PResult<Vec<TypeExpr>> {
        let mut args = vec![self.parse_type()?];
        while self.eat(Punct::Comma) {
            args.push(self.parse_type()?);
        }
        self.expect_gt()?;
        Ok(args)
    }

    /// The `>` closing type arguments. In `Vector.<Vector.<int>>` the
    /// lexer saw `>>`: the first `>` is split off.
    fn expect_gt(&mut self) -> PResult<()> {
        match self.cur.kind {
            TokenKind::Punct(Punct::Gt) => {}
            TokenKind::Punct(
                Punct::Shr | Punct::UShr | Punct::GtEq | Punct::ShrEq | Punct::UShrEq,
            ) => {
                self.ahead.clear();
                self.cur = self.lexer.split_gt(self.cur);
            }
            _ => return Err(self.unexpected("'>'")),
        }
        self.bump();
        Ok(())
    }

    // ---- Expressions --------------------------------------------------

    /// An expression, commas included. `no_in` leaves `in` to a `for`
    /// head.
    fn parse_expression(&mut self, no_in: bool) -> PResult<Expr> {
        let first = self.parse_assign(no_in)?;
        if !self.at(Punct::Comma) {
            return Ok(first);
        }
        let start = first.span.start;
        let mut list = vec![first];
        while self.eat(Punct::Comma) {
            list.push(self.parse_assign(no_in)?);
        }
        Ok(Expr {
            kind: ExprKind::Sequence(list),
            span: self.span_from(start),
        })
    }

    fn parse_assign(&mut self, no_in: bool) -> PResult<Expr> {
        self.enter()?;
        let result = self.parse_assign_inner(no_in);
        self.leave();
        result
    }

    fn parse_assign_inner(&mut self, no_in: bool) -> PResult<Expr> {
        let target = self.parse_conditional(no_in)?;
        let Some(op) = self.assign_op() else {
            return Ok(target);
        };
        self.check_target(&target, &format!("the left side of '{}'", op.as_str()))?;
        self.bump();
        let value = self.parse_assign(no_in)?;
        Ok(Expr {
            span: target.span.to(value.span),
            kind: ExprKind::Assign {
                op,
                target: Box::new(target),
                value: Box::new(value),
            },
        })
    }

    fn assign_op(&self) -> Option<AssignOp> {
        let TokenKind::Punct(p) = self.cur.kind else {
            return None;
        };
        Some(match p {
            Punct::Eq => AssignOp::Assign,
            Punct::StarEq => AssignOp::Mul,
            Punct::SlashEq => AssignOp::Div,
            Punct::PercentEq => AssignOp::Mod,
            Punct::PlusEq => AssignOp::Add,
            Punct::MinusEq => AssignOp::Sub,
            Punct::ShlEq => AssignOp::Shl,
            Punct::ShrEq => AssignOp::Shr,
            Punct::UShrEq => AssignOp::UShr,
            Punct::AmpEq => AssignOp::BitAnd,
            Punct::CaretEq => AssignOp::BitXor,
            Punct::PipeEq => AssignOp::BitOr,
            Punct::AmpAmpEq => AssignOp::And,
            Punct::PipePipeEq => AssignOp::Or,
            _ => return None,
        })
    }

    /// Checks that `e` can be assigned to; `what` names the place.
    fn check_target(&mut self, e: &Expr, what: &str) -> PResult<()> {
        let mut inner = e;
        while let ExprKind::Paren(x) = &inner.kind {
            inner = x;
        }
        match inner.kind {
            ExprKind::Name(_)
            | ExprKind::Member { .. }
            | ExprKind::Index { .. }
            | ExprKind::Error => Ok(()),
            _ => Err(self.error(e.span, format!("{what} cannot be assigned to"))),
        }
    }

    fn parse_conditional(&mut self, no_in: bool) -> PResult<Expr> {
        let test = self.parse_binary(0, no_in)?;
        if !self.eat(Punct::Question) {
            return Ok(test);
        }
        let then = self.parse_assign(false)?;
        self.expect(Punct::Colon)?;
        let otherwise = self.parse_assign(no_in)?;
        Ok(Expr {
            span: test.span.to(otherwise.span),
            kind: ExprKind::Conditional {
                test: Box::new(test),
                then: Box::new(then),
                otherwise: Box::new(otherwise),
            },
        })
    }

    fn binary_op(&self, no_in: bool) -> Option<BinaryOp> {
        Some(match self.cur.kind {
            TokenKind::Punct(p) => match p {
                Punct::Star => BinaryOp::Mul,
                Punct::Slash => BinaryOp::Div,
                Punct::Percent => BinaryOp::Mod,
                Punct::Plus => BinaryOp::Add,
                Punct::Minus => BinaryOp::Sub,
                Punct::Shl => BinaryOp::Shl,
                Punct::Shr => BinaryOp::Shr,
                Punct::UShr => BinaryOp::UShr,
                Punct::Lt => BinaryOp::Lt,
                Punct::Gt => BinaryOp::Gt,
                Punct::LtEq => BinaryOp::LtEq,
                Punct::GtEq => BinaryOp::GtEq,
                Punct::EqEq => BinaryOp::Eq,
                Punct::NotEq => BinaryOp::NotEq,
                Punct::EqEqEq => BinaryOp::StrictEq,
                Punct::NotEqEq => BinaryOp::StrictNotEq,
                Punct::Amp => BinaryOp::BitAnd,
                Punct::Caret => BinaryOp::BitXor,
                Punct::Pipe => BinaryOp::BitOr,
                Punct::AmpAmp => BinaryOp::And,
                Punct::PipePipe => BinaryOp::Or,
                _ => return None,
            },
            TokenKind::Keyword(Keyword::Instanceof) => BinaryOp::Instanceof,
            TokenKind::Keyword(Keyword::Is) => BinaryOp::Is,
            TokenKind::Keyword(Keyword::As) => BinaryOp::As,
            TokenKind::Keyword(Keyword::In) if !no_in => BinaryOp::In,
            _ => return None,
        })
    }

    /// Binary operators binding at least as tightly as `min`, by precedence
    /// climbing.
    fn parse_binary(&mut self, min: u8, no_in: bool) -> PResult<Expr> {
        let mut left = self.parse_unary()?;
        // The depth of `left`, measured only once the chain grows.
        let mut spine = None;
        while let Some(op) = self.binary_op(no_in) {
            let prec = op.precedence();
            if prec < min {
                break;
            }
            self.bump();
            let right = self.parse_binary(prec + 1, no_in)?;
            let below = spine.unwrap_or_else(|| tree_depth(&left));
            let depth = 1 + below.max(tree_depth(&right));
            self.check_chain(depth, left.span.to(right.span))?;
            spine = Some(depth);
            left = Expr {
                span: left.span.to(right.span),
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> PResult<Expr> {
        self.enter()?;
        let result = self.parse_unary_inner();
        self.leave();
        result
    }

    fn parse_unary_inner(&mut self) -> PResult<Expr> {
        let start = self.cur.span.start;
        let op = match self.cur.kind {
            TokenKind::Punct(Punct::Bang) => UnaryOp::Not,
            TokenKind::Punct(Punct::Tilde) => UnaryOp::BitNot,
            TokenKind::Punct(Punct::Minus) => UnaryOp::Neg,
            TokenKind::Punct(Punct::Plus) => UnaryOp::Plus,
            TokenKind::Keyword(Keyword::Typeof) => UnaryOp::Typeof,
            TokenKind::Keyword(Keyword::Void) => UnaryOp::Void,
            TokenKind::Keyword(Keyword::Delete) => UnaryOp::Delete,
            TokenKind::Punct(p @ (Punct::PlusPlus | Punct::MinusMinus)) => {
                self.bump();
                let operand = self.parse_unary()?;
                let op = if p == Punct::PlusPlus {
                    UpdateOp::Inc
                } else {
                    UpdateOp::Dec
                };
                self.check_target(&operand, &format!("the operand of '{}'", op.as_str()))?;
                return Ok(Expr {
                    span: self.span_from(start),
                    kind: ExprKind::Update {
                        op,
                        prefix: true,
                        operand: Box::new(operand),
                    },
                });
            }
            _ => return self.parse_postfix(),
        };
        self.bump();
        let operand = self.parse_unary()?;
        Ok(Expr {
            span: self.span_from(start),
            kind: ExprKind::Unary {
                op,
                operand: Box::new(operand),
            },
        })
    }

    fn parse_postfix(&mut self) -> PResult<Expr> {
        let operand = self.parse_lhs()?;
        let op = match self.cur.kind {
            TokenKind::Punct(Punct::PlusPlus) if !self.cur.newline_before => UpdateOp::Inc,
            TokenKind::Punct(Punct::MinusMinus) if !self.cur.newline_before => UpdateOp::Dec,
            _ => return Ok(operand),
        };
        self.check_target(&operand, &format!("the operand of '{}'", op.as_str()))?;
        self.bump();
        Ok(Expr {
            span: self.span_from(operand.span.start),
            kind: ExprKind::Update {
                op,
                prefix: false,
                operand: Box::new(operand),
            },
        })
    }

    /// Calls, members and `new`.
    fn parse_lhs(&mut self) -> PResult<Expr> {
        let base = if self.at_keyword(Keyword::New) {
            self.parse_new()?
        } else {
            self.parse_primary()?
        };
        self.parse_accessors(base, true)
    }

    /// `new`: `new X`, `new X(args)`, `new a.b[c](args)`, `new <T>[…]`.
    fn parse_new(&mut self) -> PResult<Expr> {
        self.enter()?;
        let result = self.parse_new_inner();
        self.leave();
        result
    }

    fn parse_new_inner(&mut self) -> PResult<Expr> {
        let start = self.bump().span.start;
        if self.eat(Punct::Lt) {
            let ty = self.parse_type()?;
            self.expect_gt()?;
            self.expect(Punct::LBracket)?;
            let mut items = Vec::new();
            while !self.at(Punct::RBracket) {
                items.push(self.parse_assign(false)?);
                if !self.eat(Punct::Comma) {
                    break;
                }
            }
            self.expect(Punct::RBracket)?;
            return Ok(Expr {
                kind: ExprKind::VectorLiteral {
                    ty: Box::new(ty),
                    items,
                },
                span: self.span_from(start),
            });
        }
        let callee = if self.at_keyword(Keyword::New) {
            self.parse_new()?
        } else {
            self.parse_primary()?
        };
        let callee = self.parse_accessors(callee, false)?;
        let args = if self.at(Punct::LParen) {
            Some(self.parse_args()?)
        } else {
            None
        };
        Ok(Expr {
            kind: ExprKind::New {
                callee: Box::new(callee),
                args,
            },
            span: self.span_from(start),
        })
    }

    fn parse_args(&mut self) -> PResult<Args> {
        let start = self.expect(Punct::LParen)?.span.start;
        let mut list = Vec::new();
        while !self.at(Punct::RParen) {
            list.push(self.parse_assign(false)?);
            if !self.eat(Punct::Comma) {
                break;
            }
        }
        self.expect(Punct::RParen)?;
        Ok(Args {
            list,
            span: self.span_from(start),
        })
    }

    /// `.name`, `[index]`, `.<T>` and (when `calls`) `(args)` after `base`,
    /// and the E4X and namespace forms, which are rejected.
    fn parse_accessors(&mut self, mut base: Expr, calls: bool) -> PResult<Expr> {
        let start = base.span.start;
        // The depth of `base`, measured only once the chain grows.
        let mut spine = None;
        loop {
            // As in `parse_statement_inner`, one call site keeps the frame
            // small.
            let rule: AccessRule<'s> = match self.cur.kind {
                TokenKind::Punct(Punct::Dot) => Self::parse_dot,
                TokenKind::Punct(Punct::DotDot) => Self::parse_descendants,
                TokenKind::Punct(Punct::DotLt) => |p, base, _| {
                    p.bump();
                    let args = p.parse_type_args()?;
                    Ok(ExprKind::TypeArgs {
                        base: Box::new(base),
                        args,
                    })
                },
                TokenKind::Punct(Punct::LBracket) => |p, base, _| {
                    p.bump();
                    let index = p.parse_expression(false)?;
                    p.expect(Punct::RBracket)?;
                    Ok(ExprKind::Index {
                        object: Box::new(base),
                        index: Box::new(index),
                    })
                },
                TokenKind::Punct(Punct::LParen) if calls => |p, base, _| {
                    let args = p.parse_args()?;
                    Ok(ExprKind::Call {
                        callee: Box::new(base),
                        args,
                    })
                },
                TokenKind::Punct(Punct::ColonColon) if matches!(base.kind, ExprKind::Name(_)) => {
                    |p, _, start| p.reject_qualified(start)
                }
                _ => return Ok(base),
            };
            let below = spine.unwrap_or_else(|| tree_depth(&base));
            let kind = rule(self, base, start)?;
            base = Expr {
                kind,
                span: self.span_from(start),
            };
            // The new link: one level above the old base, and above its
            // index or arguments.
            let beside = match &base.kind {
                ExprKind::Index { index, .. } => tree_depth(index),
                ExprKind::Call { args, .. } => args.list.iter().map(tree_depth).max().unwrap_or(0),
                _ => 0,
            };
            let depth = 1 + below.max(beside);
            self.check_chain(depth, base.span)?;
            spine = Some(depth);
        }
    }

    /// Reports a chain whose tree would be deeper than [`MAX_EXPR_DEPTH`].
    fn check_chain(&mut self, depth: usize, span: Span) -> PResult<()> {
        if depth <= MAX_EXPR_DEPTH {
            return Ok(());
        }
        Err(self.unsupported(
            Span::new(span.start, span.start),
            Construct::DeepExpression,
            format!(
                "the expression is more than {MAX_EXPR_DEPTH} operators or accessors deep; split \
                 it into several statements"
            ),
        ))
    }

    /// `.name` after `base`, or the E4X forms `.@name` and `.(filter)`.
    fn parse_dot(&mut self, base: Expr, start: usize) -> PResult<ExprKind> {
        self.bump();
        match self.cur.kind {
            TokenKind::Ident | TokenKind::Keyword(_) => {
                let name = self.parse_name()?;
                if self.at(Punct::ColonColon) {
                    self.reject_qualified(start)
                } else {
                    Ok(ExprKind::Member {
                        object: Box::new(base),
                        name,
                    })
                }
            }
            TokenKind::Punct(Punct::At) => {
                self.parse_xml_attribute()?;
                Ok(self.reject_e4x(start, Construct::XmlAttribute, "the E4X attribute access"))
            }
            TokenKind::Punct(Punct::LParen) => {
                // The condition is E4X scoped; skip it whole.
                let depth = self.brackets.len();
                self.bump();
                while self.brackets.len() > depth && self.cur.kind != TokenKind::Eof {
                    self.bump();
                }
                self.brackets.truncate(depth);
                Ok(self.reject_e4x(start, Construct::XmlFilter, "the E4X filter"))
            }
            _ => Err(self.unexpected("a property name")),
        }
    }

    /// `..name`, `..@name` or `..*` (E4X, rejected).
    fn parse_descendants(&mut self, _base: Expr, start: usize) -> PResult<ExprKind> {
        self.bump();
        if self.at(Punct::At) {
            self.parse_xml_attribute()?;
        } else if !self.eat(Punct::Star) {
            self.parse_name()?;
        }
        Ok(self.reject_e4x(
            start,
            Construct::XmlDescendants,
            "the E4X descendant access",
        ))
    }

    /// At `::` after a name: consumes the qualified name and reports it.
    fn reject_qualified(&mut self, start: usize) -> PResult<ExprKind> {
        self.bump();
        if self.at(Punct::LBracket) {
            self.bump();
            self.parse_expression(false)?;
            self.expect(Punct::RBracket)?;
        } else if !self.eat(Punct::Star) {
            self.parse_name()?;
        }
        let span = self.span_from(start);
        let text = span.text(self.src).to_owned();
        self.unsupported(
            span,
            Construct::QualifiedName,
            format!(
                "the namespace-qualified name '{text}' is not supported: namespaces are out of \
                 scope"
            ),
        );
        Ok(ExprKind::Error)
    }

    /// Reports an E4X form spanning from `start` to here, unless it
    /// continues one already reported (`x..a.@b` is one diagnostic).
    fn reject_e4x(&mut self, start: usize, construct: Construct, what: &str) -> ExprKind {
        let span = self.span_from(start);
        if self.diagnostics.last().is_some_and(|d| {
            d.code == ParseCode::Unsupported && d.span.start == start && d.span.end <= span.end
        }) {
            return ExprKind::Error;
        }
        let text = span.text(self.src);
        let shown = match text.char_indices().nth(40) {
            Some((cut, _)) => format!("{}…", &text[..cut]),
            None => text.to_owned(),
        };
        self.unsupported(
            span,
            construct,
            format!("{what} '{shown}' is not supported: E4X is out of scope"),
        );
        ExprKind::Error
    }

    /// `@name`, `@*` or `@[expr]`, at `@`.
    fn parse_xml_attribute(&mut self) -> PResult<()> {
        self.bump();
        if self.at(Punct::LBracket) {
            self.bump();
            self.parse_expression(false)?;
            self.expect(Punct::RBracket)?;
        } else if !self.eat(Punct::Star) {
            self.parse_name()?;
        }
        Ok(())
    }

    fn parse_primary(&mut self) -> PResult<Expr> {
        let start = self.cur.span.start;
        // As in `parse_statement_inner`, one call site keeps the frame small.
        let rule: ExprRule<'s> = match self.cur.kind {
            TokenKind::Ident => |p| Ok(ExprKind::Name(p.parse_ident()?)),
            TokenKind::Keyword(Keyword::This) => |p| {
                p.bump();
                Ok(ExprKind::This)
            },
            TokenKind::Keyword(Keyword::Super) => |p| {
                p.bump();
                Ok(ExprKind::Super)
            },
            TokenKind::Keyword(Keyword::Null) => |p| {
                p.bump();
                Ok(ExprKind::Null)
            },
            TokenKind::Keyword(Keyword::True | Keyword::False) => {
                |p| Ok(ExprKind::Bool(p.bump().is_keyword(Keyword::True)))
            }
            TokenKind::Keyword(Keyword::Function) => {
                |p| Ok(ExprKind::Function(Box::new(p.parse_function()?)))
            }
            TokenKind::Number => |p| {
                let tok = p.bump();
                Ok(ExprKind::Number(number_value(p.text(tok))))
            },
            TokenKind::String => |p| Ok(ExprKind::String(p.parse_string_lit()?.value)),
            TokenKind::Punct(Punct::LParen) => |p| {
                p.bump();
                let inner = p.parse_expression(false)?;
                p.expect(Punct::RParen)?;
                Ok(ExprKind::Paren(Box::new(inner)))
            },
            TokenKind::Punct(Punct::LBracket) => Self::parse_array,
            TokenKind::Punct(Punct::LBrace) => Self::parse_object,
            TokenKind::Punct(Punct::Slash | Punct::SlashEq) => Self::parse_regex,
            TokenKind::Punct(Punct::Lt) => Self::parse_xml,
            TokenKind::Punct(Punct::At) => |p| {
                let start = p.cur.span.start;
                p.parse_xml_attribute()?;
                Ok(p.reject_e4x(start, Construct::XmlAttribute, "the E4X attribute access"))
            },
            _ => return Err(self.unexpected("an expression")),
        };
        let kind = rule(self)?;
        Ok(Expr {
            kind,
            span: self.span_from(start),
        })
    }

    /// At `/` or `/=` where an operand is expected: a regular expression.
    fn parse_regex(&mut self) -> PResult<ExprKind> {
        self.ahead.clear();
        self.cur = self.lexer.rescan_regex(self.cur);
        if self.cur.kind != TokenKind::Regex {
            return Err(self.unexpected("an expression"));
        }
        let tok = self.bump();
        let text = self.text(tok);
        let close = text.rfind('/').unwrap_or(0).max(1);
        Ok(ExprKind::Regex {
            pattern: text[1..close].to_owned(),
            flags: text[close + 1..].to_owned(),
        })
    }

    /// At `<` where an operand is expected: an E4X literal (rejected).
    fn parse_xml(&mut self) -> PResult<ExprKind> {
        let start = self.cur.span.start;
        // The lexer only moves when an E4X literal starts here.
        let Some(xml) = self.lexer.rescan_xml(self.cur) else {
            return Err(self.unexpected("an expression"));
        };
        self.ahead.clear();
        self.cur = xml;
        self.bump();
        let span = self.span_from(start);
        let what = if xml.kind == TokenKind::Xml {
            "an E4X literal is not supported: E4X is out of scope"
        } else {
            "an E4X literal (unterminated) is not supported: E4X is out of scope"
        };
        self.unsupported(span, Construct::XmlLiteral, what.into());
        Ok(ExprKind::Error)
    }

    fn parse_array(&mut self) -> PResult<ExprKind> {
        self.bump();
        let mut items = Vec::new();
        while !self.at(Punct::RBracket) {
            if self.eat(Punct::Comma) {
                items.push(None);
                continue;
            }
            items.push(Some(self.parse_assign(false)?));
            if !self.eat(Punct::Comma) {
                break;
            }
        }
        self.expect(Punct::RBracket)?;
        Ok(ExprKind::Array(items))
    }

    fn parse_object(&mut self) -> PResult<ExprKind> {
        self.bump();
        let mut props = Vec::new();
        while !self.at(Punct::RBrace) {
            let key = match self.cur.kind {
                TokenKind::Ident | TokenKind::Keyword(_) => PropKey::Ident(self.parse_name()?),
                TokenKind::String => PropKey::String(self.parse_string_lit()?),
                TokenKind::Number => {
                    let tok = self.bump();
                    PropKey::Number(number_value(self.text(tok)), tok.span)
                }
                _ => return Err(self.unexpected("a property name")),
            };
            self.expect(Punct::Colon)?;
            let value = self.parse_assign(false)?;
            props.push(Property {
                span: key.span().to(value.span),
                key,
                value,
            });
            if !self.eat(Punct::Comma) {
                break;
            }
        }
        self.expect(Punct::RBrace)?;
        Ok(ExprKind::Object(props))
    }
}

/// The value of a numeric literal: decimal (with fraction and exponent) or
/// hexadecimal.
fn number_value(text: &str) -> f64 {
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        return hex
            .chars()
            .filter_map(|c| c.to_digit(16))
            .fold(0.0, |acc, d| acc * 16.0 + f64::from(d));
    }
    text.parse().unwrap_or(f64::NAN)
}

/// The value of a string literal (quotes included): `\b \f \n \r \t \v \0`,
/// `\xHH`, `\uHHHH` and an escaped line break (which continues the line)
/// are decoded; any other escaped character stands for itself.
fn decode_string(raw: &str) -> String {
    let body = raw.get(1..raw.len().saturating_sub(1)).unwrap_or("");
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let Some(e) = chars.next() else {
            out.push('\\');
            break;
        };
        match e {
            'b' => out.push('\u{8}'),
            'f' => out.push('\u{c}'),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            'v' => out.push('\u{b}'),
            '0' => out.push('\0'),
            '\n' | '\u{2028}' | '\u{2029}' => {}
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
            }
            'x' | 'u' => {
                let len = if e == 'x' { 2 } else { 4 };
                let digits: String = chars.clone().take(len).collect();
                match u32::from_str_radix(&digits, 16) {
                    Ok(code)
                        if digits.len() == len && digits.chars().all(|d| d.is_ascii_hexdigit()) =>
                    {
                        for _ in 0..len {
                            chars.next();
                        }
                        out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                    }
                    _ => out.push(e),
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// The depth of an expression tree, function bodies included (the parser
/// thread's stack holds it: every chain inside was bounded when built).
fn tree_depth(e: &Expr) -> usize {
    struct Depth {
        now: usize,
        most: usize,
    }
    impl Visit for Depth {
        fn visit_stmt(&mut self, stmt: &Stmt) {
            self.now += 1;
            self.most = self.most.max(self.now);
            walk_stmt(self, stmt);
            self.now -= 1;
        }
        fn visit_expr(&mut self, expr: &Expr) {
            self.now += 1;
            self.most = self.most.max(self.now);
            walk_expr(self, expr);
            self.now -= 1;
        }
    }
    let mut d = Depth { now: 0, most: 0 };
    d.visit_expr(e);
    d.most
}
