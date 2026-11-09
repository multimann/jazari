//! Golden rule tests: every `.txt` file under `tests/rules/` is one case.
//!
//! ```text
//! # What the case shows (free text before the first section).
//! --- document
//! scene Scene 1 10
//! instance root 1-10 nextBtn button Btn
//! --- as3 root 1
//! nextBtn.addEventListener(MouseEvent.CLICK, go);
//! --- as2
//! jazari.as3.Runtime.listen(this, nextBtn, "click", go, "go");
//! --- diagnostics
//! 1:44 warning as3-cross-frame
//! ```
//!
//! The document section uses the format of `support::Spec` (it may be left
//! out: one scene of 10 frames). `--- as3 <timeline> <frame>` places the
//! script under test (`root` or a symbol name, a 1-based frame, counted
//! across scenes on the root). The diagnostics are `line:column severity
//! code`, one per line, in source order. Each case also checks the
//! invariants of section 6.3 on every script of its document.
//!
//! `JAZARI_BLESS=1` rewrites the `as2` and `diagnostics` sections with the
//! actual output, for review.

mod support;

use std::path::{Path, PathBuf};

use support::{Spec, check_invariants, compiler, diagnostic_lines, find};

struct Case {
    path: PathBuf,
    head: String,
    document: String,
    timeline: String,
    frame: u32,
    as3: String,
    as2: String,
    diagnostics: Vec<String>,
}

/// Every case file, sorted.
fn cases(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).expect("rules directory").flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|e| e == "txt") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// Splits a case file into its sections. A section's text keeps its line
/// breaks; the one before the next `---` line belongs to the section.
fn read(path: &Path) -> Case {
    let text = std::fs::read_to_string(path).expect("case file");
    assert!(
        !text.contains('\r'),
        "{}: CR in a case file",
        path.display()
    );
    let mut head = String::new();
    let mut sections: Vec<(String, String)> = Vec::new();
    for line in text.split_inclusive('\n') {
        if let Some(name) = line.strip_prefix("--- ") {
            sections.push((name.trim().to_owned(), String::new()));
        } else if let Some((_, body)) = sections.last_mut() {
            body.push_str(line);
        } else {
            head.push_str(line);
        }
    }
    let mut case = Case {
        path: path.to_path_buf(),
        head,
        document: String::new(),
        timeline: "root".to_owned(),
        frame: 1,
        as3: String::new(),
        as2: String::new(),
        diagnostics: Vec::new(),
    };
    for (name, body) in sections {
        // The last line break belongs to the file layout, not the script.
        let body = body.strip_suffix('\n').unwrap_or(&body).to_owned();
        let mut words = name.split_whitespace();
        match words.next() {
            Some("document") => case.document = body,
            Some("as3") => {
                case.timeline = words.next().unwrap_or("root").to_owned();
                case.frame = words.next().map_or(1, |f| f.parse().expect("frame"));
                case.as3 = body;
            }
            Some("as2") => case.as2 = body,
            Some("diagnostics") => {
                case.diagnostics = body
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
            other => panic!("{}: unknown section {other:?}", path.display()),
        }
    }
    case
}

fn write(case: &Case, as2: &str, diagnostics: &[String]) {
    let mut out = case.head.clone();
    if !case.document.is_empty() {
        out.push_str("--- document\n");
        out.push_str(&case.document);
        out.push('\n');
    }
    out.push_str(&format!(
        "--- as3 {} {}\n{}\n",
        case.timeline, case.frame, case.as3
    ));
    out.push_str(&format!("--- as2\n{as2}\n"));
    out.push_str("--- diagnostics\n");
    for d in diagnostics {
        out.push_str(d);
        out.push('\n');
    }
    std::fs::write(&case.path, out).expect("bless");
}

#[test]
fn golden_rules() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/rules");
    let bless = std::env::var_os("JAZARI_BLESS").is_some();
    let compiler = compiler();
    let mut failures = Vec::new();
    let all = cases(&dir);
    assert!(!all.is_empty(), "no rule cases");
    for path in &all {
        let case = read(path);
        let spec = Spec::parse(&case.document).with_script(&case.timeline, case.frame, &case.as3);
        let doc = spec.document();
        let lowered = jazari_as3::lower_document(&doc);
        let t = find(&lowered, &spec, &case.timeline, case.frame);
        let diagnostics = diagnostic_lines(t);
        let name = path
            .strip_prefix(&dir)
            .unwrap_or(path)
            .display()
            .to_string();
        if bless {
            write(&case, &t.as2, &diagnostics);
        } else {
            if t.as2 != case.as2 {
                failures.push(format!(
                    "{name}: AS2 differs\n--- expected\n{}\n--- actual\n{}",
                    case.as2, t.as2
                ));
            }
            if diagnostics != case.diagnostics {
                let messages: Vec<String> = t
                    .diagnostics
                    .iter()
                    .map(|d| format!("  {}: {}", d.code, d.full_message()))
                    .collect();
                failures.push(format!(
                    "{name}: diagnostics differ\n--- expected\n{}\n--- actual\n{}\n{}",
                    case.diagnostics.join("\n"),
                    diagnostics.join("\n"),
                    messages.join("\n")
                ));
            }
        }
        for f in check_invariants(&doc, &lowered, &compiler) {
            failures.push(format!("{name}: invariant: {f}"));
        }
    }
    println!("{} rule cases", all.len());
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
