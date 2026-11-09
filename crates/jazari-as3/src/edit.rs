//! The rule engine's edits: replacements of token runs in the AS3 text.
//!
//! The lowering rules never print a tree. Each rule replaces, deletes or
//! inserts around the tokens it changes and leaves everything else (the
//! original argument text, comments, Arabic strings, layout) as it is.
//! Applying the edits keeps every line break: the line breaks and comments
//! of a replaced run are written again after its replacement, so the AS2
//! has exactly the AS3's lines and the line map is the identity
//! (section 3.6). A debug assertion checks it on every application.
//!
//! Insertions at one position are ordered by nesting: an opening insertion
//! of an outer construct comes before an inner one, a closing insertion of
//! an inner construct before an outer one, and closings before openings.
//! Replacements must not overlap; a rule set that makes them overlap is a
//! translator bug, reported as `as3-internal`.

use crate::Span;
use crate::lex::{Token, TriviaKind};

/// Where an edit sorts among edits that start at the same byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    /// A closing insertion; the key is the negated nesting depth, so the
    /// innermost closes first.
    Close(i32),
    /// An opening insertion; the outermost opens first.
    Open(i32),
    /// A replacement of a non-empty run.
    Replace,
}

#[derive(Debug, Clone)]
struct Edit {
    start: usize,
    end: usize,
    text: String,
    rank: Rank,
    seq: usize,
}

/// Two edits that change the same text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Conflict {
    /// The span of the later edit.
    pub span: Span,
}

/// The edits of one script.
#[derive(Debug, Clone, Default)]
pub(crate) struct Edits {
    list: Vec<Edit>,
}

impl Edits {
    fn push(&mut self, start: usize, end: usize, text: String, rank: Rank) {
        let seq = self.list.len();
        self.list.push(Edit {
            start,
            end,
            text,
            rank,
            seq,
        });
    }

    /// Replaces the text of `span` (a run of whole tokens) by `text`.
    pub fn replace(&mut self, span: Span, text: impl Into<String>) {
        if span.is_empty() {
            self.push(span.start, span.end, text.into(), Rank::Open(0));
        } else {
            self.push(span.start, span.end, text.into(), Rank::Replace);
        }
    }

    /// Deletes the text of `span` (its line breaks and comments stay).
    pub fn delete(&mut self, span: Span) {
        if !span.is_empty() {
            self.replace(span, "");
        }
    }

    /// Inserts `text` at `at` as the opening of a construct nested `depth`
    /// deep.
    pub fn open(&mut self, at: usize, text: impl Into<String>, depth: i32) {
        self.push(at, at, text.into(), Rank::Open(depth));
    }

    /// Inserts `text` at `at` as the closing of a construct nested `depth`
    /// deep.
    pub fn close(&mut self, at: usize, text: impl Into<String>, depth: i32) {
        self.push(at, at, text.into(), Rank::Close(-depth));
    }

    /// Wraps `span` in `open` and `close`.
    pub fn wrap(&mut self, span: Span, open: &str, close: &str, depth: i32) {
        if !open.is_empty() {
            self.open(span.start, open, depth);
        }
        if !close.is_empty() {
            self.close(span.end, close, depth);
        }
    }

    /// The original spans the edits change (empty spans for insertions).
    pub fn spans(&self) -> impl Iterator<Item = Span> + '_ {
        self.list.iter().map(|e| Span::new(e.start, e.end))
    }

    /// Applies the edits to `src`, whose tokens are `tokens` (used to find
    /// the comments of replaced runs).
    pub fn apply(&self, src: &str, tokens: &[Token]) -> Result<String, Conflict> {
        let mut order: Vec<&Edit> = self.list.iter().collect();
        order.sort_by_key(|e| (e.start, e.rank, e.seq));
        let mut out = String::with_capacity(src.len() + src.len() / 4);
        let mut pos = 0;
        for e in order {
            if e.start < pos || e.end > src.len() || e.end < e.start {
                return Err(Conflict {
                    span: Span::new(e.start, e.end),
                });
            }
            push_apart(&mut out, &src[pos..e.start]);
            push_apart(&mut out, &e.text);
            if e.end > e.start {
                push_apart(&mut out, &kept(src, tokens, Span::new(e.start, e.end)));
            }
            pos = e.end;
        }
        push_apart(&mut out, &src[pos..]);
        debug_assert_eq!(
            line_breaks(&out),
            line_breaks(src),
            "edits must keep every line break"
        );
        Ok(out)
    }
}

/// Appends `piece`, keeping a lone `\r` at the end of `out` and a `\n` at
/// the start of `piece` two line breaks: written next to each other they
/// would read as one `\r\n`. Pieces meet at token boundaries, never inside
/// a `\r\n` of the source.
fn push_apart(out: &mut String, piece: &str) {
    if out.ends_with('\r') && piece.starts_with('\n') {
        out.push(' ');
    }
    out.push_str(piece);
}

/// AS2 text for an AS2 compiler: AS3 ends a line at U+2028 and U+2029, AS2
/// does not (Rascal rejects them between tokens, and a `//` comment runs
/// on past them, so `// note<U+2028>stop();` would lose the `stop();`).
/// Outside strings each becomes a space; a `//` comment that one ends
/// becomes a `/* */` comment (or spaces, when its text holds `*/`). Lines
/// as `LineIndex` counts them stay the same.
pub fn without_line_separators(text: &str) -> String {
    if !text.contains(['\u{2028}', '\u{2029}']) {
        return text.to_owned();
    }
    enum State {
        Code,
        Quoted(char),
        LineComment(usize),
        BlockComment,
    }
    let mut out = String::with_capacity(text.len() + 8);
    let mut state = State::Code;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        state = match state {
            State::Code => match c {
                '\u{2028}' | '\u{2029}' => {
                    out.push(' ');
                    State::Code
                }
                '"' | '\'' => {
                    out.push(c);
                    State::Quoted(c)
                }
                '/' if chars.peek() == Some(&'/') => {
                    let start = out.len();
                    out.push(c);
                    State::LineComment(start)
                }
                '/' if chars.peek() == Some(&'*') => {
                    out.push(c);
                    out.push(chars.next().unwrap_or('*'));
                    State::BlockComment
                }
                _ => {
                    out.push(c);
                    State::Code
                }
            },
            State::Quoted(q) => {
                out.push(c);
                match c {
                    '\\' => {
                        if let Some(n) = chars.next() {
                            out.push(n);
                        }
                        State::Quoted(q)
                    }
                    '\n' | '\r' => State::Code,
                    c if c == q => State::Code,
                    _ => State::Quoted(q),
                }
            }
            State::LineComment(start) => match c {
                '\u{2028}' | '\u{2029}' => {
                    let body = out[start + 2..].to_owned();
                    out.truncate(start);
                    if body.contains("*/") {
                        out.extend(std::iter::repeat_n(' ', body.chars().count() + 2));
                    } else {
                        out.push_str("/*");
                        out.push_str(&body);
                        out.push_str("*/");
                    }
                    out.push(' ');
                    State::Code
                }
                '\n' | '\r' => {
                    out.push(c);
                    State::Code
                }
                _ => {
                    out.push(c);
                    State::LineComment(start)
                }
            },
            State::BlockComment => {
                out.push(c);
                if c == '*' && chars.peek() == Some(&'/') {
                    out.push(chars.next().unwrap_or('/'));
                    State::Code
                } else {
                    State::BlockComment
                }
            }
        };
    }
    out
}

/// What a replaced run keeps: its comments and line breaks, in order. A
/// run starts and ends at token boundaries, so each trivia item is wholly
/// inside or outside it; the trivia in front of the token that starts
/// right at the run's end belongs to the run too. A line comment is
/// followed by its own line break, which is inside the run as well.
fn kept(src: &str, tokens: &[Token], run: Span) -> String {
    let mut out = String::new();
    if tokens.is_empty() {
        push_breaks(&mut out, run.text(src));
        return out;
    }
    let first = tokens.partition_point(|t| t.span.end <= run.start);
    for t in &tokens[first..] {
        if t.leading.start >= run.end {
            break;
        }
        for item in t.trivia(src) {
            if item.span.start < run.start || item.span.end > run.end {
                continue;
            }
            let text = item.span.text(src);
            match item.kind {
                TriviaKind::LineBreak => push_apart(&mut out, text),
                TriviaKind::LineComment | TriviaKind::BlockComment => {
                    if !out.ends_with(['\n', '\r']) {
                        out.push(' ');
                    }
                    out.push_str(text);
                }
                TriviaKind::Whitespace => {}
            }
        }
        if t.span.start >= run.start && t.span.end <= run.end {
            // Line breaks inside a token (a string continued with `\`).
            push_breaks(&mut out, t.span.text(src));
        }
    }
    out
}

/// Appends the line breaks of `text`, in order.
fn push_breaks(out: &mut String, text: &str) {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' if bytes.get(i + 1) == Some(&b'\n') => {
                push_apart(out, "\r\n");
                i += 2;
                continue;
            }
            b'\r' => out.push('\r'),
            b'\n' => push_apart(out, "\n"),
            _ => {}
        }
        i += 1;
    }
}

/// Number of line breaks as `jazari-as2`'s `LineIndex` counts them: `\n`,
/// `\r\n` and a lone `\r`.
pub fn line_breaks(text: &str) -> usize {
    let bytes = text.as_bytes();
    bytes
        .iter()
        .enumerate()
        .filter(|&(i, &b)| b == b'\n' || (b == b'\r' && bytes.get(i + 1) != Some(&b'\n')))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(src: &str, f: impl FnOnce(&mut Edits)) -> String {
        let parse = crate::parse(src);
        let mut edits = Edits::default();
        f(&mut edits);
        edits.apply(src, parse.tokens()).expect("no conflict")
    }

    #[test]
    fn replacements_keep_line_breaks_and_comments() {
        let src = "a(1,\n  // note\n  2);";
        // Replace `a(1,` … `2)` as one run.
        let out = run(src, |e| e.replace(Span::new(0, src.len() - 1), "b()"));
        assert_eq!(out, "b()\n// note\n;");
        assert_eq!(line_breaks(&out), line_breaks(src));
    }

    #[test]
    fn insertions_nest_by_depth() {
        let src = "x = y;";
        let y = Span::new(4, 5);
        let out = run(src, |e| {
            e.wrap(y, "(", ") | 0", 1);
            e.wrap(y, "(", " / 100)", 2);
        });
        assert_eq!(out, "x = ((y / 100)) | 0;");
    }

    #[test]
    fn overlapping_replacements_conflict() {
        let src = "abc def";
        let parse = crate::parse(src);
        let mut edits = Edits::default();
        edits.replace(Span::new(0, 5), "x");
        edits.replace(Span::new(4, 7), "y");
        assert!(edits.apply(src, parse.tokens()).is_err());
    }

    #[test]
    fn line_separators_become_spaces_or_end_comments() {
        let ls = '\u{2028}';
        let ps = '\u{2029}';
        assert_eq!(without_line_separators("stop();"), "stop();");
        assert_eq!(
            without_line_separators(&format!("// stop here{ls}stop();")),
            "/* stop here*/ stop();"
        );
        assert_eq!(
            without_line_separators(&format!("trace(1);{ps}trace(2);\n// a */ b{ls}c")),
            format!("trace(1); trace(2);\n{}c", " ".repeat(10))
        );
        assert_eq!(
            without_line_separators(&format!("s = \"a{ls}\\\"\";/* {ls} */{ls}x")),
            format!("s = \"a{ls}\\\"\";/* {ls} */ x")
        );
        assert_eq!(
            line_breaks(&without_line_separators(&format!("a{ls}\nb"))),
            1
        );
    }

    #[test]
    fn breaks_count_like_line_index() {
        assert_eq!(line_breaks("a\nb\r\nc\rd"), 3);
        assert_eq!(line_breaks("\u{2028}"), 0);
    }
}
