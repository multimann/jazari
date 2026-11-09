//! A deterministic fuzz smoke test: truncations and mutations of the
//! acceptance corpus, token soups from fixed seeds, deep nesting of every
//! recursive form and long chains of every looping form, all called from a
//! 1 MiB thread stack. The parser must never panic or overflow, every parse
//! keeps the invariants of `common::check_invariants` (a recursive walk of
//! the tree on that stack, which then drops the tree), and the same input
//! gives the same parse.

#[path = "parser/common.rs"]
mod common;

use std::path::Path;
use std::thread;

use common::check_invariants;
use jazari_as3::{MAX_EXPR_DEPTH, MAX_NESTING, parse};

/// xorshift64*: small, deterministic, no dependency.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn corpus() -> Vec<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/parser/accept");
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "as"))
        .collect();
    files.sort();
    files
        .iter()
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect()
}

/// Runs `f` on a thread with a 1 MiB stack, the main-thread size on
/// Windows, and propagates its panic.
fn on_small_stack(f: impl FnOnce() + Send + 'static) {
    thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(f)
        .unwrap()
        .join()
        .expect("the parser panicked or overflowed");
}

fn parse_checked(src: &str) {
    let parse = parse(src);
    check_invariants(&parse);
    let starts: Vec<usize> = parse.diagnostics().iter().map(|d| d.span.start).collect();
    assert!(starts.is_sorted(), "diagnostics in source order");
}

/// The next character boundary after the middle of `start..end`.
fn middle(src: &str, start: usize, end: usize) -> usize {
    let mut at = start + (end - start) / 2;
    while !src.is_char_boundary(at) {
        at += 1;
    }
    at
}

#[test]
fn truncations_of_the_corpus() {
    on_small_stack(|| {
        for src in corpus() {
            // Cut before every token, inside every token of two or more
            // characters, and inside every run of trivia: every state the
            // lexer and parser can be in when the text stops.
            let mut cuts = Vec::new();
            for t in parse(&src).tokens() {
                cuts.push(t.leading.start);
                cuts.push(middle(&src, t.leading.start, t.leading.end));
                cuts.push(t.span.start);
                cuts.push(middle(&src, t.span.start, t.span.end));
            }
            cuts.sort_unstable();
            cuts.dedup();
            for cut in cuts {
                parse_checked(&src[..cut]);
            }
        }
    });
}

#[test]
fn parsing_is_deterministic() {
    let mut inputs = corpus();
    inputs.push("a = 1 b = ; c(/x/, <a/>, ns::y) package {".to_owned());
    for src in inputs {
        let first = parse(&src);
        let second = parse(&src);
        assert_eq!(
            format!("{:?}", first.script()),
            format!("{:?}", second.script())
        );
        assert_eq!(first.tokens(), second.tokens());
        assert_eq!(first.diagnostics(), second.diagnostics());
    }
}

#[test]
fn mutations_of_the_corpus() {
    const INSERTS: &[&str] = &[
        "(",
        ")",
        "{",
        "}",
        "[",
        "]",
        ";",
        "\n",
        "/",
        "/*",
        "*/",
        "\"",
        "'",
        "<",
        ">",
        ">>",
        ".<",
        "::",
        "@",
        "..",
        ".",
        ",",
        "=",
        "?",
        ":",
        "#",
        "\\",
        "function",
        "var",
        "if",
        "else",
        "new",
        "class",
        "package",
        "CONFIG::X",
        "<a>",
        "</a>",
        "\u{2028}",
        "ع",
        "\r",
    ];
    on_small_stack(|| {
        let mut rng = Rng(0x5eed_0001);
        for src in corpus() {
            let chars: Vec<(usize, char)> = src.char_indices().collect();
            for _ in 0..60 {
                let mut text = src.clone();
                for _ in 0..1 + rng.below(3) {
                    let (at, c) = chars[rng.below(chars.len())];
                    if at > text.len() || !text.is_char_boundary(at) {
                        continue;
                    }
                    match rng.below(3) {
                        0 => {
                            let end = (at + c.len_utf8()).min(text.len());
                            if text.is_char_boundary(end) {
                                text.replace_range(at..end, "");
                            }
                        }
                        1 => text.insert_str(at, INSERTS[rng.below(INSERTS.len())]),
                        _ => {
                            let end = (at + c.len_utf8()).min(text.len());
                            if text.is_char_boundary(end) {
                                text.replace_range(at..end, INSERTS[rng.below(INSERTS.len())]);
                            }
                        }
                    }
                }
                parse_checked(&text);
            }
        }
    });
}

#[test]
fn token_soups() {
    const WORDS: &[&str] = &[
        "a",
        "btn",
        "x",
        "عنوان",
        "get",
        "set",
        "each",
        "namespace",
        "include",
        "static",
        "xml",
        "CONFIG",
        "Vector",
        "var",
        "const",
        "function",
        "if",
        "else",
        "for",
        "while",
        "do",
        "switch",
        "case",
        "default",
        "break",
        "continue",
        "return",
        "throw",
        "try",
        "catch",
        "finally",
        "with",
        "import",
        "package",
        "class",
        "interface",
        "public",
        "private",
        "new",
        "this",
        "super",
        "null",
        "true",
        "typeof",
        "delete",
        "void",
        "is",
        "as",
        "in",
        "instanceof",
        "use",
        "0",
        "12.5",
        "0x1F",
        "1e3",
        ".5",
        "\"s\"",
        "'t'",
        "\"open",
        "/re/g",
        "/",
        "/=",
        "<a/>",
        "<",
        "<>",
        "</a>",
        "@",
        "..",
        "...",
        ".<",
        "::",
        ".",
        ",",
        ";",
        ":",
        "?",
        "(",
        ")",
        "[",
        "]",
        "{",
        "}",
        "=",
        "+=",
        "&&=",
        "||=",
        "==",
        "===",
        "!",
        "~",
        "++",
        "--",
        "+",
        "-",
        "*",
        "%",
        "<<",
        ">>",
        ">>>",
        ">>>=",
        "&",
        "|",
        "^",
        "&&",
        "||",
        ">",
        ">=",
        "<=",
        "#",
        "\\",
        "/*",
        "*/",
        "//",
        "\u{feff}",
        "\u{2028}",
        "\u{7}",
        "\u{a0}",
    ];
    const GAPS: &[&str] = &["", " ", "\n", "\r\n", "\r", "\t", " /* c */ ", " // c\n"];
    on_small_stack(|| {
        for seed in 1..=2000u64 {
            let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
            let len = rng.below(120);
            let mut text = String::new();
            for _ in 0..len {
                text.push_str(WORDS[rng.below(WORDS.len())]);
                text.push_str(GAPS[rng.below(GAPS.len())]);
            }
            parse_checked(&text);
        }
    });
}

#[test]
fn deep_nesting_of_every_recursive_form() {
    let deep = MAX_NESTING * 8;
    let shapes: Vec<(&str, String)> = vec![
        (
            "parens",
            format!("x = {}1{};", "(".repeat(deep), ")".repeat(deep)),
        ),
        (
            "brackets",
            format!("x = {}1{};", "[".repeat(deep), "]".repeat(deep)),
        ),
        (
            "braces",
            format!("{}{}", "{".repeat(deep), "}".repeat(deep)),
        ),
        (
            "objects",
            format!("x = {}1{};", "{a:".repeat(deep), "}".repeat(deep)),
        ),
        (
            "calls",
            format!("x = {}1{};", "f(".repeat(deep), ")".repeat(deep)),
        ),
        ("unary", format!("x = {}1;", "!-~+".repeat(deep))),
        ("typeof", format!("x = {}1;", "typeof ".repeat(deep))),
        ("prefix", format!("{}x;", "++".repeat(deep))),
        ("new", format!("x = {}X;", "new ".repeat(deep))),
        ("assign", format!("{}1;", "a = ".repeat(deep))),
        ("ternary", format!("x = {}1;", "a ? b : ".repeat(deep))),
        (
            "ternary-then",
            format!("x = {}1{};", "a ? ".repeat(deep), " : b".repeat(deep)),
        ),
        ("if", format!("{}stop();", "if (a) ".repeat(deep))),
        (
            "else-if",
            format!("if (a) f(); {}g();", "else if (a) f(); ".repeat(deep)),
        ),
        (
            "do",
            format!("{}f();{}", "do ".repeat(deep), " while (a);".repeat(deep)),
        ),
        ("labels", format!("{}f();", "l: ".repeat(deep))),
        (
            "functions",
            format!("{}{}", "function f() {".repeat(deep), "}".repeat(deep)),
        ),
        (
            "function-expressions",
            format!(
                "x = {}1{};",
                "function () { return ".repeat(deep),
                "; }".repeat(deep)
            ),
        ),
        (
            "types",
            format!("var v:{}int{};", "Vector.<".repeat(deep), ">".repeat(deep)),
        ),
        (
            "type-args",
            format!("x = {}int{};", "Vector.<".repeat(deep), ">".repeat(deep)),
        ),
        ("attributes", format!("{}var x;", "static ".repeat(deep))),
        ("config", format!("{}var x;", "CONFIG::A ".repeat(deep))),
        (
            "e4x",
            format!("x = {}a{};", "<a>".repeat(deep), "</a>".repeat(deep)),
        ),
        ("filters", format!("x = a{};", ".(b".repeat(deep))),
        ("unclosed", format!("x = {}", "([{".repeat(deep))),
        ("closers", format!("x = 1{}", ")]}".repeat(deep))),
    ];
    for (name, src) in shapes {
        let name = name.to_owned();
        on_small_stack(move || {
            let first = parse(&src);
            check_invariants(&first);
            assert!(!first.diagnostics().is_empty(), "{name}");
            // The rest of the script is still read.
            let tail = parse(&format!("{src}\nstop();"));
            check_invariants(&tail);
        });
    }
}

#[test]
fn nesting_up_to_the_limit_is_accepted() {
    on_small_stack(|| {
        // Each level of these forms costs one unit of nesting or less.
        let n = MAX_NESTING - 4;
        for src in [
            format!("x = {}1{};", "(".repeat(n / 2), ")".repeat(n / 2)),
            format!("{}{}", "{".repeat(n - 1), "}".repeat(n - 1)),
            format!("{}stop();", "if (a) ".repeat(n - 1)),
            format!("x = {}1;", "!".repeat(n - 2)),
        ] {
            let parse = parse(&src);
            check_invariants(&parse);
            assert!(parse.is_ok(), "{:?}", parse.diagnostics());
        }
    });
}

/// The forms the parser builds in a loop, each making the tree one level
/// deeper per link, `n` links long.
fn chains(n: usize) -> Vec<(&'static str, String)> {
    vec![
        ("binary", format!("x = 1{};", " + 1".repeat(n))),
        ("strings", format!("x = \"a\"{};", " + \"a\"".repeat(n))),
        ("logical", format!("x = a{};", " && a".repeat(n))),
        ("precedence", format!("x = 1 + 2{};", " * 2".repeat(n))),
        ("members", format!("x = a{};", ".b".repeat(n))),
        ("member-store", format!("mc{}.x = 1;", ".b".repeat(n))),
        ("calls", format!("x = f{};", "()".repeat(n))),
        ("indexes", format!("x = a{};", "[0]".repeat(n))),
        ("new-member", format!("x = new X(){};", ".b".repeat(n))),
    ]
}

#[test]
fn long_chains_are_reported_not_overflowed() {
    for (name, src) in chains(100_000) {
        on_small_stack(move || {
            let first = parse(&src);
            check_invariants(&first);
            assert!(
                first
                    .diagnostics()
                    .iter()
                    .any(|d| d.construct == Some(jazari_as3::Construct::DeepExpression)),
                "{name}: {:?}",
                first.diagnostics()
            );
            // The rest of the script is still read.
            let tail = parse(&format!(
                "{src}
stop();"
            ));
            check_invariants(&tail);
            assert_eq!(tail.script().body.len(), 2, "{name}");
        });
    }
}

#[test]
fn chains_up_to_the_limit_are_accepted() {
    for (name, src) in chains(MAX_EXPR_DEPTH - 8) {
        on_small_stack(move || {
            let parse = parse(&src);
            check_invariants(&parse);
            assert!(parse.is_ok(), "{name}: {:?}", parse.diagnostics());
        });
    }
}
