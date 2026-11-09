//! The invariants of section 6.3 over the whole corpus: the parser's
//! acceptance corpus and every script of the rule cases, each also with
//! CRLF and lone-CR line breaks, and a deterministic property test over
//! mutated scripts (line breaks of every kind inserted, lone CRs and
//! U+2028/U+2029 among them).
//!
//! 1. The AS2 has exactly the AS3's line count; the line map is the
//!    identity.
//! 2. Every published script compiles with `jazari_as2::Compiler` plus the
//!    virtual runtime class (a Rascal error is a translator bug).
//! 3. Translating twice gives identical bytes.
//! 4. The Flash 8 linter finds no pitfall-1 form and no AS2 reserved word
//!    used as a name.
//!
//! No translation may report `as3-internal` (the edits keep every line
//! break, which a debug assertion checks on every application too).

mod support;

use std::path::Path;

use jazari_as2::LineIndex;
use jazari_as3::{Code, lower_document};
use support::{Spec, check_invariants, compiler};

/// The scripts of the corpus: the parser's acceptance files and the
/// `--- as3` sections of the rule cases.
fn corpus() -> Vec<(String, String)> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut out = Vec::new();
    let mut files: Vec<_> = std::fs::read_dir(base.join("parser/accept"))
        .expect("parser corpus")
        .flatten()
        .map(|e| e.path())
        .collect();
    files.sort();
    for f in files {
        let text = std::fs::read_to_string(&f).expect("corpus file");
        out.push((f.file_name().unwrap().to_string_lossy().into_owned(), text));
    }
    let mut stack = vec![base.join("rules")];
    let mut cases = Vec::new();
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).expect("rules").flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                cases.push(p);
            }
        }
    }
    cases.sort();
    for p in cases {
        let text = std::fs::read_to_string(&p).expect("case");
        let Some(start) = text.find("--- as3") else {
            continue;
        };
        let body = &text[start..];
        let body = &body[body.find('\n').map_or(body.len(), |i| i + 1)..];
        let end = body.find("\n--- ").unwrap_or(body.len());
        out.push((
            p.file_name().unwrap().to_string_lossy().into_owned(),
            body[..end].to_owned(),
        ));
    }
    out
}

/// A one-scene document holding `script` on frame 1, strict mode off (the
/// corpus names instances it does not place).
fn document(script: &str) -> jazari_xfl::Document {
    Spec::parse("strict off")
        .with_script("root", 1, script)
        .document()
}

#[test]
fn every_corpus_script_keeps_the_invariants() {
    let compiler = compiler();
    let mut failures = Vec::new();
    let mut scripts = 0;
    let mut published = 0;
    for (name, src) in corpus() {
        for (variant, text) in [
            ("LF", src.clone()),
            ("CRLF", src.replace('\n', "\r\n")),
            ("CR", src.replace('\n', "\r")),
        ] {
            let doc = document(&text);
            let lowered = lower_document(&doc);
            scripts += 1;
            published += usize::from(lowered.translations.iter().all(|t| t.published));
            for f in check_invariants(&doc, &lowered, &compiler) {
                failures.push(format!("{name} ({variant}): {f}"));
            }
        }
    }
    println!("{scripts} scripts, {published} published");
    assert!(scripts > 100, "the corpus is too small: {scripts}");
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// A small deterministic generator (xorshift).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// Mutates a script at token boundaries: drops a token, doubles one, or
/// puts a line break (of any style) or a comment before one. Edits go from
/// the end backwards, so the token spans stay valid.
fn mutate(src: &str, rng: &mut Rng) -> String {
    let parse = jazari_as3::parse(src);
    let tokens = parse.tokens();
    let mut picks: Vec<(usize, usize)> = (0..1 + rng.below(4))
        .map(|_| (rng.below(tokens.len()), rng.below(8)))
        .collect();
    picks.sort_by_key(|&(t, _)| std::cmp::Reverse(tokens[t].span.start));
    picks.dedup_by_key(|p| tokens[p.0].span.start);
    let mut out = src.to_owned();
    for (t, kind) in picks {
        let span = tokens[t].span;
        let token = src[span.start..span.end].to_owned();
        match kind {
            0 => out.replace_range(span.start..span.end, ""),
            1 => out.insert_str(span.start, &format!("{token} ")),
            2 => out.insert(span.start, '\n'),
            3 => out.insert_str(span.start, "\r\n"),
            // A lone CR beside the script's LFs, and the line breaks AS3
            // has and AS2 has not.
            4 => out.insert(span.start, '\r'),
            5 => out.insert(span.start, '\u{2028}'),
            6 => out.insert_str(span.start, "// c\u{2029}"),
            _ => out.insert_str(span.start, "/* x\n */"),
        }
    }
    out
}

#[test]
fn mutated_scripts_keep_their_lines_and_never_fail_inside() {
    let corpus = corpus();
    let compiler = compiler();
    // JAZARI_FUZZ=<seed>,<rounds> runs a longer search locally.
    let (seed, rounds) = std::env::var("JAZARI_FUZZ")
        .ok()
        .and_then(|v| {
            let (s, r) = v.split_once(',')?;
            Some((s.parse().ok()?, r.parse().ok()?))
        })
        .unwrap_or((0x9E37_79B9_7F4A_7C15_u64, 1500_usize));
    let mut rng = Rng(seed.max(1));
    let mut failures = Vec::new();
    for round in 0..rounds {
        let (name, src) = &corpus[rng.below(corpus.len())];
        let text = mutate(src, &mut rng);
        let lowered = lower_document(&document(&text));
        for t in &lowered.translations {
            let a3 = LineIndex::new(&t.as3).line_count();
            let a2 = LineIndex::new(&t.as2).line_count();
            if a3 != a2 {
                failures.push(format!("round {round} ({name}): {a3} lines became {a2}"));
            }
            if t.published
                && let Err(diags) = compiler.compile_frame_in(&t.as2, &t.origin, None)
            {
                failures.push(format!(
                    "round {round} ({name}): Rascal rejects the published AS2: {}
--- AS3 ---
{text}
--- AS2 ---
{}",
                    diags[0].message, t.as2
                ));
            }
            if t.diagnostics.iter().any(|d| d.code == Code::Internal) {
                failures.push(format!(
                    "round {round} ({name}): internal error\n--- AS3 ---\n{text}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
