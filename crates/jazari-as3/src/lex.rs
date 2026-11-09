//! The ActionScript 3 lexer.
//!
//! Every [`Token`] carries its byte span and the span of the trivia (white
//! space, line breaks and comments) in front of it, so the token list of a
//! parse tiles the source exactly: a rewrite that replaces token runs keeps
//! comments, layout and Arabic text byte for byte.
//!
//! The lexer never decides on its own whether `/` starts a regular
//! expression or `<` an E4X literal. It always returns the operator, and the
//! parser asks for a rescan where the grammar expects an operand; likewise
//! it splits `>>` when a type argument list such as `Vector.<Vector.<int>>`
//! closes. So the tokens of a [`Parse`](crate::Parse) carry the parser's
//! decisions. Lexical errors become [`TokenKind::Error`] tokens, and the
//! parser reports those it consumes, so a token that is only looked at and
//! then rescanned reports nothing.

use crate::Span;

macro_rules! word_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident { $($variant:ident => $text:literal,)* }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        $vis enum $name {
            $(
                #[doc = concat!("`", $text, "`")]
                $variant,
            )*
        }

        impl $name {
            /// Every variant with its source text.
            const ALL: &'static [(&'static str, $name)] = &[$(($text, $name::$variant),)*];

            /// The source text.
            pub fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $text,)*
                }
            }
        }
    };
}

word_enum! {
    /// A reserved word of ActionScript 3.
    ///
    /// The contextual words (`each`, `get`, `set`, `namespace`, `include`,
    /// `dynamic`, `final`, `native`, `override`, `static`, and `to`, which
    /// Adobe lists as reserved but the compilers accept as a name) lex as
    /// [`TokenKind::Ident`]; the parser looks at their text where they matter.
    pub enum Keyword {
        As => "as",
        Break => "break",
        Case => "case",
        Catch => "catch",
        Class => "class",
        Const => "const",
        Continue => "continue",
        Default => "default",
        Delete => "delete",
        Do => "do",
        Else => "else",
        Extends => "extends",
        False => "false",
        Finally => "finally",
        For => "for",
        Function => "function",
        If => "if",
        Implements => "implements",
        Import => "import",
        In => "in",
        Instanceof => "instanceof",
        Interface => "interface",
        Internal => "internal",
        Is => "is",
        New => "new",
        Null => "null",
        Package => "package",
        Private => "private",
        Protected => "protected",
        Public => "public",
        Return => "return",
        Super => "super",
        Switch => "switch",
        This => "this",
        Throw => "throw",
        True => "true",
        Try => "try",
        Typeof => "typeof",
        Use => "use",
        Var => "var",
        Void => "void",
        While => "while",
        With => "with",
    }
}

impl Keyword {
    /// The keyword spelled `text`, if it is one.
    pub fn from_text(text: &str) -> Option<Keyword> {
        Keyword::ALL
            .iter()
            .find(|(t, _)| *t == text)
            .map(|&(_, k)| k)
    }
}

word_enum! {
    /// A punctuator or operator.
    pub enum Punct {
        // Longest first within each prefix: the lexer takes the first match.
        UShrEq => ">>>=",
        UShr => ">>>",
        ShrEq => ">>=",
        Shr => ">>",
        GtEq => ">=",
        Gt => ">",
        ShlEq => "<<=",
        Shl => "<<",
        LtEq => "<=",
        Lt => "<",
        EqEqEq => "===",
        EqEq => "==",
        Eq => "=",
        NotEqEq => "!==",
        NotEq => "!=",
        Bang => "!",
        AmpAmpEq => "&&=",
        AmpAmp => "&&",
        AmpEq => "&=",
        Amp => "&",
        PipePipeEq => "||=",
        PipePipe => "||",
        PipeEq => "|=",
        Pipe => "|",
        PlusPlus => "++",
        PlusEq => "+=",
        Plus => "+",
        MinusMinus => "--",
        MinusEq => "-=",
        Minus => "-",
        StarEq => "*=",
        Star => "*",
        SlashEq => "/=",
        Slash => "/",
        PercentEq => "%=",
        Percent => "%",
        CaretEq => "^=",
        Caret => "^",
        Ellipsis => "...",
        DotDot => "..",
        DotLt => ".<",
        Dot => ".",
        ColonColon => "::",
        Colon => ":",
        LBrace => "{",
        RBrace => "}",
        LParen => "(",
        RParen => ")",
        LBracket => "[",
        RBracket => "]",
        Semi => ";",
        Comma => ",",
        Question => "?",
        Tilde => "~",
        At => "@",
    }
}

/// What went wrong in a [`TokenKind::Error`] token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LexError {
    /// A string literal without its closing quote on the same line.
    UnterminatedString,
    /// A `/*` comment without `*/`; the token runs to the end of the script.
    UnterminatedComment,
    /// A regular expression literal without its closing `/` on the line.
    UnterminatedRegex,
    /// An E4X literal whose tags do not close; it runs to the end.
    UnterminatedXml,
    /// A character that starts no token (`#`, `\`, a control character).
    UnexpectedChar,
}

impl LexError {
    /// The diagnostic message for an error token whose text is `text`.
    pub fn message(self, text: &str) -> String {
        match self {
            LexError::UnterminatedString => {
                "unterminated string literal; close it with the same quote on the same line".into()
            }
            LexError::UnterminatedComment => "unterminated comment; close it with '*/'".into(),
            LexError::UnterminatedRegex => {
                "unterminated regular expression literal; close it with '/' on the same line".into()
            }
            LexError::UnterminatedXml => "unterminated E4X literal".into(),
            LexError::UnexpectedChar => {
                let c = text.chars().next().unwrap_or(' ');
                if c.is_control() || c.is_whitespace() {
                    format!("unexpected character U+{:04X}", u32::from(c))
                } else {
                    format!("unexpected character '{c}'")
                }
            }
        }
    }
}

/// The kind of a [`Token`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenKind {
    /// An identifier, including the contextual words (see [`Keyword`]).
    Ident,
    /// A reserved word.
    Keyword(Keyword),
    /// A numeric literal: decimal with fraction and exponent, or hex.
    Number,
    /// A string literal, quotes included.
    String,
    /// A regular expression literal with its flags (only after a rescan).
    Regex,
    /// A whole E4X XML or XMLList literal (only after a rescan).
    Xml,
    /// A punctuator or operator.
    Punct(Punct),
    /// A lexical error; the span covers the offending text.
    Error(LexError),
    /// The end of the script; its leading trivia is the script's tail.
    Eof,
}

/// A token: its kind, its span and the trivia in front of it.
///
/// The trivia of a token starts where the previous token ends, so
/// `leading.start..span.end` of consecutive tokens tile the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    /// What the token is.
    pub kind: TokenKind,
    /// The token's own text.
    pub span: Span,
    /// White space, line breaks and comments before the token.
    pub leading: Span,
    /// Whether the leading trivia holds a line break (a block comment that
    /// spans lines counts), which matters for semicolon insertion and the
    /// restricted productions (`return`, `break`, `continue`, `throw`,
    /// postfix `++`/`--`).
    pub newline_before: bool,
}

impl Token {
    /// The token's text in `src`.
    pub fn text<'a>(&self, src: &'a str) -> &'a str {
        self.span.text(src)
    }

    /// The trivia before the token, item by item.
    pub fn trivia<'a>(&self, src: &'a str) -> TriviaIter<'a> {
        TriviaIter {
            src,
            pos: self.leading.start,
            end: self.leading.end,
        }
    }

    /// Whether this is the punctuator `p`.
    pub fn is(&self, p: Punct) -> bool {
        self.kind == TokenKind::Punct(p)
    }

    /// Whether this is the reserved word `k`.
    pub fn is_keyword(&self, k: Keyword) -> bool {
        self.kind == TokenKind::Keyword(k)
    }
}

/// The kind of a [`Trivia`] item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TriviaKind {
    /// A run of spaces, tabs and other white space on one line.
    Whitespace,
    /// One line break: `\n`, `\r\n`, a lone `\r`, U+2028 or U+2029.
    LineBreak,
    /// A `//` comment, without the line break that ends it.
    LineComment,
    /// A `/* */` comment.
    BlockComment,
}

/// One piece of trivia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trivia {
    /// What it is.
    pub kind: TriviaKind,
    /// Where it is.
    pub span: Span,
}

/// Iterates over the trivia of a token (see [`Token::trivia`]).
#[derive(Debug, Clone)]
pub struct TriviaIter<'a> {
    src: &'a str,
    pos: usize,
    end: usize,
}

impl Iterator for TriviaIter<'_> {
    type Item = Trivia;

    fn next(&mut self) -> Option<Trivia> {
        if self.pos >= self.end {
            return None;
        }
        let bytes = self.src.as_bytes();
        let start = self.pos;
        let (kind, end) = if bytes[start] == b'/' && bytes.get(start + 1) == Some(&b'/') {
            (
                TriviaKind::LineComment,
                line_end(self.src, start).min(self.end),
            )
        } else if bytes[start] == b'/' {
            let close = find(bytes, start + 2, b"*/").map_or(self.end, |p| p + 2);
            (TriviaKind::BlockComment, close.min(self.end))
        } else if let Some(len) = line_break_len(self.src, start) {
            (TriviaKind::LineBreak, start + len)
        } else {
            let mut i = start;
            while i < self.end {
                let c = char_at(self.src, i);
                if !is_space(c) {
                    break;
                }
                i += c.len_utf8();
            }
            // Never return an empty item, even on text that is not trivia.
            (TriviaKind::Whitespace, i.max(start + 1))
        };
        self.pos = end;
        Some(Trivia {
            kind,
            span: Span::new(start, end),
        })
    }
}

/// The character at byte offset `i` (which must be a char boundary).
fn char_at(src: &str, i: usize) -> char {
    src[i..].chars().next().unwrap_or('\0')
}

/// White space that is not a line break.
fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\u{b}' | '\u{c}' | '\u{feff}')
        || (!c.is_ascii() && c.is_whitespace() && !matches!(c, '\u{2028}' | '\u{2029}'))
}

/// Length of the line break at `i`, if there is one.
fn line_break_len(src: &str, i: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    match bytes.get(i)? {
        b'\n' => Some(1),
        b'\r' if bytes.get(i + 1) == Some(&b'\n') => Some(2),
        b'\r' => Some(1),
        _ if src[i..].starts_with('\u{2028}') || src[i..].starts_with('\u{2029}') => Some(3),
        _ => None,
    }
}

/// Offset of the first line break at or after `from`, or the end.
fn line_end(src: &str, from: usize) -> usize {
    let mut i = from;
    while i < src.len() {
        if line_break_len(src, i).is_some() {
            return i;
        }
        i += char_at(src, i).len_utf8();
    }
    src.len()
}

fn find(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    bytes
        .get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| from + p)
}

/// Whether `c` may start an identifier.
fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || c == '$' || (!c.is_ascii() && c.is_alphabetic())
}

/// Whether `c` may continue an identifier. Outside ASCII this takes letters,
/// digits and the combining marks Unicode counts as alphabetic (the Arabic
/// harakat among them), plus the zero-width joiners.
fn is_ident_continue(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || c == '_'
        || c == '$'
        || (!c.is_ascii() && (c.is_alphanumeric() || matches!(c, '\u{200c}' | '\u{200d}')))
}

/// An on-demand lexer: the parser pulls tokens one at a time and may move
/// it back to rescan a token in another mode.
#[derive(Debug, Clone)]
pub(crate) struct Lexer<'s> {
    src: &'s str,
    pos: usize,
}

impl<'s> Lexer<'s> {
    pub(crate) fn new(src: &'s str) -> Self {
        Self { src, pos: 0 }
    }

    /// Lexes the next token, with `/` as division and `<` as less-than.
    pub(crate) fn next_token(&mut self) -> Token {
        let leading_start = self.pos;
        let mut newline_before = false;
        let bytes = self.src.as_bytes();
        // Trivia.
        while self.pos < bytes.len() {
            let i = self.pos;
            if let Some(len) = line_break_len(self.src, i) {
                newline_before = true;
                self.pos += len;
            } else if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'/') {
                self.pos = line_end(self.src, i + 2);
            } else if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
                match find(bytes, i + 2, b"*/") {
                    Some(close) => {
                        let body = &self.src[i + 2..close];
                        if body.contains(['\n', '\r', '\u{2028}', '\u{2029}']) {
                            newline_before = true;
                        }
                        self.pos = close + 2;
                    }
                    None => {
                        self.pos = bytes.len();
                        return Token {
                            kind: TokenKind::Error(LexError::UnterminatedComment),
                            span: Span::new(i, bytes.len()),
                            leading: Span::new(leading_start, i),
                            newline_before,
                        };
                    }
                }
            } else {
                let c = char_at(self.src, i);
                if !is_space(c) {
                    break;
                }
                self.pos += c.len_utf8();
            }
        }
        let start = self.pos;
        let kind = self.scan_token();
        Token {
            kind,
            span: Span::new(start, self.pos),
            leading: Span::new(leading_start, start),
            newline_before,
        }
    }

    /// Scans the token at `self.pos` (after trivia) and moves past it.
    fn scan_token(&mut self) -> TokenKind {
        let src = self.src;
        let bytes = src.as_bytes();
        let start = self.pos;
        let Some(&b) = bytes.get(start) else {
            return TokenKind::Eof;
        };
        let c = char_at(src, start);
        if is_ident_start(c) {
            let mut i = start;
            while i < bytes.len() {
                let c = char_at(src, i);
                if !is_ident_continue(c) {
                    break;
                }
                i += c.len_utf8();
            }
            self.pos = i;
            return match Keyword::from_text(&src[start..i]) {
                Some(k) => TokenKind::Keyword(k),
                None => TokenKind::Ident,
            };
        }
        if b.is_ascii_digit() || (b == b'.' && bytes.get(start + 1).is_some_and(u8::is_ascii_digit))
        {
            self.pos = number_end(bytes, start);
            return TokenKind::Number;
        }
        if b == b'"' || b == b'\'' {
            let (end, closed) = string_end(src, start);
            self.pos = end;
            return if closed {
                TokenKind::String
            } else {
                TokenKind::Error(LexError::UnterminatedString)
            };
        }
        let rest = &src[start..];
        if let Some(&(text, p)) = Punct::ALL.iter().find(|(text, _)| rest.starts_with(text)) {
            self.pos = start + text.len();
            return TokenKind::Punct(p);
        }
        self.pos = start + c.len_utf8();
        TokenKind::Error(LexError::UnexpectedChar)
    }

    /// Rescans `tok`, which starts with `/`, as a regular expression literal
    /// and moves the lexer past it.
    pub(crate) fn rescan_regex(&mut self, tok: Token) -> Token {
        let src = self.src;
        let start = tok.span.start;
        let mut i = start + 1;
        let mut in_class = false;
        let kind = loop {
            if i >= src.len() || line_break_len(src, i).is_some() {
                break TokenKind::Error(LexError::UnterminatedRegex);
            }
            let c = char_at(src, i);
            i += c.len_utf8();
            match c {
                '\\' => {
                    if i < src.len() && line_break_len(src, i).is_none() {
                        i += char_at(src, i).len_utf8();
                    }
                }
                '[' => in_class = true,
                ']' => in_class = false,
                '/' if !in_class => {
                    while i < src.len() && is_ident_continue(char_at(src, i)) {
                        i += char_at(src, i).len_utf8();
                    }
                    break TokenKind::Regex;
                }
                _ => {}
            }
        };
        self.pos = i;
        Token {
            kind,
            span: Span::new(start, i),
            ..tok
        }
    }

    /// Rescans `tok`, which starts with `<`, as an E4X literal and moves the
    /// lexer past it. `None` when the text after `<` cannot start one; the
    /// lexer is then left where it was.
    pub(crate) fn rescan_xml(&mut self, tok: Token) -> Option<Token> {
        let start = tok.span.start;
        let next = self.src[start + 1..].chars().next()?;
        if !(is_ident_start(next) || matches!(next, '>' | '{' | '!' | '?')) {
            return None;
        }
        let (end, closed) = xml_end(self.src, start);
        self.pos = end;
        Some(Token {
            kind: if closed {
                TokenKind::Xml
            } else {
                TokenKind::Error(LexError::UnterminatedXml)
            },
            span: Span::new(start, end),
            ..tok
        })
    }

    /// Splits the first `>` off `tok` (`>>`, `>=`, `>>>=` ...) and returns it;
    /// the lexer continues right after it, so the rest lexes as the next
    /// token, with no trivia.
    pub(crate) fn split_gt(&mut self, tok: Token) -> Token {
        let start = tok.span.start;
        self.pos = start + 1;
        Token {
            kind: TokenKind::Punct(Punct::Gt),
            span: Span::new(start, start + 1),
            ..tok
        }
    }
}

/// End of the numeric literal starting at `start`.
fn number_end(bytes: &[u8], start: usize) -> usize {
    let digits = |mut i: usize, hex: bool| {
        while i < bytes.len()
            && (bytes[i].is_ascii_digit() || (hex && bytes[i].is_ascii_hexdigit()))
        {
            i += 1;
        }
        i
    };
    if bytes[start] == b'0'
        && matches!(bytes.get(start + 1), Some(b'x' | b'X'))
        && bytes.get(start + 2).is_some_and(u8::is_ascii_hexdigit)
    {
        return digits(start + 2, true);
    }
    let mut i = digits(start, false);
    if bytes.get(i) == Some(&b'.') && bytes.get(i + 1) != Some(&b'.') {
        i = digits(i + 1, false);
    }
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(bytes.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        if bytes.get(j).is_some_and(u8::is_ascii_digit) {
            i = digits(j, false);
        }
    }
    i
}

/// End of the string literal starting at `start`, and whether it closed.
/// An unterminated literal stops before the line break.
fn string_end(src: &str, start: usize) -> (usize, bool) {
    let quote = src.as_bytes()[start];
    let mut i = start + 1;
    while i < src.len() {
        if line_break_len(src, i).is_some() {
            return (i, false);
        }
        let c = char_at(src, i);
        i += c.len_utf8();
        if c == '\\' {
            // An escaped line break continues the literal on the next line.
            if let Some(len) = line_break_len(src, i) {
                i += len;
            } else if i < src.len() {
                i += char_at(src, i).len_utf8();
            }
        } else if c.is_ascii() && c as u8 == quote {
            return (i, true);
        }
    }
    (src.len(), false)
}

/// End of the E4X literal starting at `start`, and whether its tags closed.
/// It only needs to find the end: tags nest, `{…}` holds an expression,
/// attribute values are quoted, and comments, CDATA sections and processing
/// instructions are skipped whole.
fn xml_end(src: &str, start: usize) -> (usize, bool) {
    let bytes = src.as_bytes();
    let mut depth = 0usize;
    let mut i = start;
    loop {
        // At a '<'.
        let rest = &src[i..];
        let skip_to = |open: usize, close: &str| {
            find(bytes, i + open, close.as_bytes()).map(|p| p + close.len())
        };
        let next = if rest.starts_with("<!--") {
            skip_to(4, "-->")
        } else if rest.starts_with("<![CDATA[") {
            skip_to(9, "]]>")
        } else if rest.starts_with("<?") {
            skip_to(2, "?>")
        } else if rest.starts_with("</") {
            let end = tag_end(src, i + 2);
            depth = depth.saturating_sub(1);
            end
        } else {
            match tag_end(src, i + 1) {
                Some(end) if bytes[end - 2] == b'/' => Some(end),
                Some(end) => {
                    depth += 1;
                    Some(end)
                }
                None => None,
            }
        };
        let Some(next) = next else {
            return (src.len(), false);
        };
        if depth == 0 {
            return (next, true);
        }
        // Content up to the next '<', skipping `{…}` expressions.
        i = next;
        loop {
            match bytes.get(i) {
                None => return (src.len(), false),
                Some(b'<') => break,
                Some(b'{') => match braces_end(src, i) {
                    Some(end) => i = end,
                    None => return (src.len(), false),
                },
                Some(_) => i += 1,
            }
        }
    }
}

/// End (after `>`) of a tag whose name starts at `from`, skipping quoted
/// attribute values and `{…}` expressions.
fn tag_end(src: &str, from: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    let mut i = from;
    while i < bytes.len() {
        match bytes[i] {
            b'>' => return Some(i + 1),
            b'"' | b'\'' => {
                let quote = bytes[i];
                let close = bytes[i + 1..].iter().position(|&b| b == quote)?;
                i += close + 2;
            }
            b'{' => i = braces_end(src, i)?,
            b'<' => return None,
            _ => i += 1,
        }
    }
    None
}

/// End (after `}`) of the braced expression starting at `from`, skipping
/// string literals.
fn braces_end(src: &str, from: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    let mut depth = 0usize;
    let mut i = from;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            b'"' | b'\'' => {
                let (end, closed) = string_end(src, i);
                if !closed {
                    return None;
                }
                i = end;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lex_all(src: &str) -> Vec<(TokenKind, &str)> {
        let mut lexer = Lexer::new(src);
        let mut out = Vec::new();
        loop {
            let tok = lexer.next_token();
            if tok.kind == TokenKind::Eof {
                return out;
            }
            out.push((tok.kind, tok.text(src)));
        }
    }

    #[test]
    fn longest_punctuators_win() {
        let kinds: Vec<_> = lex_all(">>>= >>> >>= ... .. .< :: &&= ||= !==")
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        let p = TokenKind::Punct;
        assert_eq!(
            kinds,
            vec![
                p(Punct::UShrEq),
                p(Punct::UShr),
                p(Punct::ShrEq),
                p(Punct::Ellipsis),
                p(Punct::DotDot),
                p(Punct::DotLt),
                p(Punct::ColonColon),
                p(Punct::AmpAmpEq),
                p(Punct::PipePipeEq),
                p(Punct::NotEqEq),
            ]
        );
    }

    #[test]
    fn numbers() {
        for text in [
            "0", "12", "0x1F", "0XaB", "1.5", ".5", "5.", "1e3", "1.5E-3", "2e+10",
        ] {
            assert_eq!(lex_all(text), vec![(TokenKind::Number, text)], "{text}");
        }
        // An exponent needs digits; `1..x` is `1.` then `.x`.
        assert_eq!(lex_all("1e")[0], (TokenKind::Number, "1"));
        assert_eq!(lex_all("1..x")[0], (TokenKind::Number, "1"));
    }

    #[test]
    fn strings_and_escapes() {
        let src = r#"'it\'s' "a\"b\\" "x"#;
        assert_eq!(
            lex_all(src),
            vec![
                (TokenKind::String, r"'it\'s'"),
                (TokenKind::String, r#""a\"b\\""#),
                (TokenKind::Error(LexError::UnterminatedString), "\"x"),
            ]
        );
        assert_eq!(
            lex_all("\"ab\ncd\"")[0],
            (TokenKind::Error(LexError::UnterminatedString), "\"ab")
        );
    }

    #[test]
    fn regex_rescan_handles_classes_and_escapes() {
        let src = r"/a[/]\/b/gi;";
        let mut lexer = Lexer::new(src);
        let slash = lexer.next_token();
        assert!(slash.is(Punct::Slash));
        let re = lexer.rescan_regex(slash);
        assert_eq!((re.kind, re.text(src)), (TokenKind::Regex, r"/a[/]\/b/gi"));
        assert!(lexer.next_token().is(Punct::Semi));
    }

    #[test]
    fn xml_rescan_finds_the_end() {
        let src = r#"<a x="1>"><b/>{v > 1 ? "<" : "}"}<!-- </a> --></a>;"#;
        let mut lexer = Lexer::new(src);
        let lt = lexer.next_token();
        let xml = lexer.rescan_xml(lt).unwrap();
        assert_eq!(xml.kind, TokenKind::Xml);
        assert_eq!(xml.text(src), &src[..src.len() - 1]);
        assert!(lexer.next_token().is(Punct::Semi));
        let mut lexer = Lexer::new("< 3");
        let lt = lexer.next_token();
        assert_eq!(lexer.rescan_xml(lt), None);
    }

    #[test]
    fn trivia_items() {
        let src = "a /* x\ny */ // c\r\n\t b";
        let mut lexer = Lexer::new(src);
        lexer.next_token();
        let b = lexer.next_token();
        assert!(b.newline_before);
        let items: Vec<_> = b.trivia(src).map(|t| (t.kind, t.span.text(src))).collect();
        assert_eq!(
            items,
            vec![
                (TriviaKind::Whitespace, " "),
                (TriviaKind::BlockComment, "/* x\ny */"),
                (TriviaKind::Whitespace, " "),
                (TriviaKind::LineComment, "// c"),
                (TriviaKind::LineBreak, "\r\n"),
                (TriviaKind::Whitespace, "\t "),
            ]
        );
    }
}
