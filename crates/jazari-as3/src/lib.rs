//! ActionScript 3 frame scripts for Al-Jazari, read so they can be
//! translated to ActionScript 2.
//!
//! Al-Jazari stays an ActionScript 2 tool that publishes SWF 8. This crate
//! is an import aid for documents whose frame scripts are AS3 written in
//! the simple "Code Snippets" style: it reads them and lowers them to AS2
//! text that the existing pipeline compiles. AS3 is never supported as a
//! language of its own; every construct outside the translated set is
//! reported at its exact place.
//!
//! The front end:
//!
//! - [`lex`]: tokens with byte spans and their leading trivia (white space,
//!   comments), regular expressions versus division decided by the parser;
//! - [`parse()`]: a hand-written recursive-descent parser for the whole AS3
//!   frame-script grammar, with recovery per statement, so one script
//!   reports every broken statement at its position;
//! - [`ast`]: the syntax tree, spans on every node, and a [`Visit`](ast::Visit)
//!   walker.
//!
//! The lowering:
//!
//! - [`lower_document`]: the AS2 copy of an AS3 document, with a
//!   [`Translation`] per frame script (AS2 text, identity line map, a
//!   [`LineStatus`] per line, [`As3Diagnostic`]s with stable [`Code`]s);
//! - [`timeline`]: the per-timeline context the rules read;
//! - [`add_runtime`]: the runtime class `jazari.as3.Runtime` as a virtual
//!   class of the AS2 compiler;
//! - [`lint`]: a Flash 8 linter for generated AS2.
//!
//! See `docs/research/as3-to-as2.md`, sections 2 to 4 and 6.

#![warn(missing_docs)]

mod api;
pub mod ast;
mod diag;
mod document;
mod edit;
pub mod lex;
pub mod lint;
mod parse;
mod rules;
pub mod timeline;

use std::ops::Range;

use ast::{Script, Spanned};
use lex::Token;

pub use diag::{As3Diagnostic, Code, Tier};
pub use document::{
    LineStatus, Lowered, RUNTIME_CLASS, RUNTIME_SOURCE, Summary, Translation, add_runtime,
    lower_document,
};
pub use parse::{Construct, MAX_EXPR_DEPTH, MAX_NESTING, ParseCode, ParseDiagnostic};

/// A byte range of a script's source text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Span {
    /// First byte.
    pub start: usize,
    /// One past the last byte.
    pub end: usize,
}

impl Span {
    /// The span from `start` to `end`.
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    /// The smallest span covering `self` and `other`.
    pub fn to(self, other: Span) -> Span {
        Span::new(self.start.min(other.start), self.end.max(other.end))
    }

    /// Length in bytes.
    pub fn len(self) -> usize {
        self.end - self.start
    }

    /// Whether the span is empty.
    pub fn is_empty(self) -> bool {
        self.end == self.start
    }

    /// The span as a range.
    pub fn range(self) -> Range<usize> {
        self.start..self.end
    }

    /// The text of the span in `src` (empty when it does not fit).
    pub fn text(self, src: &str) -> &str {
        src.get(self.range()).unwrap_or("")
    }
}

/// A parsed script: the source, its syntax tree, every token and the
/// diagnostics.
#[derive(Debug, Clone)]
pub struct Parse {
    source: String,
    script: Script,
    tokens: Vec<Token>,
    diagnostics: Vec<ParseDiagnostic>,
}

impl Parse {
    /// The source text that was parsed.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The syntax tree. It is complete even when there are diagnostics:
    /// broken statements are [`StmtKind::Error`](ast::StmtKind::Error).
    pub fn script(&self) -> &Script {
        &self.script
    }

    /// Every token in source order, ending with the
    /// [`Eof`](lex::TokenKind::Eof) token that carries the trailing trivia.
    /// Leading trivia and token text tile the source with no gap.
    pub fn tokens(&self) -> &[Token] {
        &self.tokens
    }

    /// The parse diagnostics in source order; empty when the script is
    /// valid frame-script AS3.
    pub fn diagnostics(&self) -> &[ParseDiagnostic] {
        &self.diagnostics
    }

    /// Whether the script parsed without any diagnostic.
    pub fn is_ok(&self) -> bool {
        self.diagnostics.is_empty()
    }

    /// The source text of `span`.
    pub fn text(&self, span: Span) -> &str {
        span.text(&self.source)
    }

    /// The source text of a node.
    pub fn text_of(&self, node: &impl Spanned) -> &str {
        self.text(node.span())
    }

    /// The tokens lying inside `span`, such as the tokens of a node:
    /// `parse.tokens_in(expr.span)`. The end-of-script token is never
    /// included.
    pub fn tokens_in(&self, span: Span) -> &[Token] {
        let tokens = &self.tokens[..self.tokens.len().saturating_sub(1)];
        let first = tokens.partition_point(|t| t.span.start < span.start);
        let last = tokens.partition_point(|t| t.span.end <= span.end);
        tokens.get(first..last.max(first)).unwrap_or(&[])
    }
}

/// Stack size of the threads that parse, walk and lower syntax trees. The
/// parser recurses once per nesting level and the walks once per tree
/// level; at [`MAX_NESTING`] and [`MAX_EXPR_DEPTH`] a debug build needs a
/// few MiB, more than a main thread may have left. The stack is only
/// reserved, not committed.
const STACK_SIZE: usize = 16 << 20;

/// Runs `f` on a thread of its own with a [`STACK_SIZE`] stack (inline when
/// no thread can be started), and passes a panic on.
pub(crate) fn on_big_stack<T: Send>(f: impl Fn() -> T + Sync) -> T {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new()
            .name("jazari-as3".to_owned())
            .stack_size(STACK_SIZE)
            .spawn_scoped(scope, &f);
        match thread {
            Ok(handle) => handle
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
            Err(_) => f(),
        }
    })
}

/// Parses one frame script.
///
/// Never panics and always returns a tree: errors are diagnostics, each
/// with a stable [code](ParseCode). The source may contain any text,
/// including a byte order mark (white space here) and lone `\r` line
/// breaks. The parser runs on its own thread with a large stack. The tree
/// it returns is at most about [`MAX_NESTING`] plus [`MAX_EXPR_DEPTH`]
/// levels deep, so dropping it is safe on any thread; a recursive walk over
/// a tree that deep needs more stack than a 1 MiB main thread offers in a
/// debug build, which is why this crate's own walks run on a large stack
/// too.
pub fn parse(source: &str) -> Parse {
    on_big_stack(|| parse_here(source))
}

/// [`parse()`] on the current thread, for callers already on a large
/// stack.
pub(crate) fn parse_here(source: &str) -> Parse {
    let (script, tokens, mut diagnostics) = parse::Parser::new(source).parse_script();
    diagnostics.sort_by_key(|d| d.span.start);
    Parse {
        source: source.to_owned(),
        script,
        tokens,
        diagnostics,
    }
}
