//! Opt-in: parses every frame script of the ActionScript 3 documents in the
//! folder named by `JAZARI_SAMPLES` (the `.fla` archives directly inside it
//! and the XFL folders one level down), read by `jazari-xfl` as the
//! publisher reads them. Skips when the variable is unset.
//!
//! The samples may be private: the output is counts and diagnostic codes
//! only, never file names, code, names or strings. A diagnostic fails the
//! test; it is located by document number, timeline number, frame and
//! line.

#[path = "parser/common.rs"]
mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::{StmtCount, line_col};
use jazari_as3::ast::Visit;
use jazari_as3::parse;
use jazari_xfl::model::Timeline;

/// The `.fla` archives directly inside `root` and the folders one level
/// down holding a `DOMDocument.xml`, sorted.
fn documents(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|e| e.eq_ignore_ascii_case("fla"))
                || p.join("DOMDocument.xml").is_file()
        })
        .collect();
    out.sort();
    out
}

/// Every frame script of a timeline, with its 0-based frame index.
fn scripts(timeline: &Timeline) -> impl Iterator<Item = (u32, &str)> {
    timeline.layers.iter().flat_map(|layer| {
        layer
            .frames
            .iter()
            .filter_map(|f| f.script.as_deref().map(|s| (f.index, s)))
    })
}

#[test]
fn every_frame_script_of_the_as3_samples_parses() {
    let Some(root) = std::env::var_os("JAZARI_SAMPLES").map(PathBuf::from) else {
        println!("JAZARI_SAMPLES is not set; skipped");
        return;
    };
    let mut as3_documents = 0;
    let mut scripts_total = 0;
    let mut top_level = 0;
    let mut statements = 0;
    let mut tokens = 0;
    let mut codes: BTreeMap<String, usize> = BTreeMap::new();
    let mut failures = Vec::new();
    for (doc_no, path) in documents(&root).iter().enumerate() {
        let doc = match jazari_xfl::open(path) {
            Ok((doc, _report)) => doc,
            Err(_) => {
                println!("document {doc_no}: does not open; skipped");
                continue;
            }
        };
        if doc.publish.actionscript_version < 3 {
            continue;
        }
        as3_documents += 1;
        let timelines = doc
            .scenes
            .iter()
            .chain(doc.library.symbols.values().map(|s| &s.timeline));
        for (timeline_no, timeline) in timelines.enumerate() {
            for (frame, src) in scripts(timeline) {
                scripts_total += 1;
                let parse = parse(src);
                top_level += parse.script().body.len();
                let mut count = StmtCount::default();
                count.visit_script(parse.script());
                statements += count.0;
                tokens += parse.tokens().len() - 1;
                for d in parse.diagnostics() {
                    let construct = d
                        .construct
                        .map_or(String::new(), |c| format!(" ({})", c.name()));
                    *codes
                        .entry(format!("{}{construct}", d.code.as_str()))
                        .or_default() += 1;
                    let (line, column) = line_col(src, d.span.start);
                    failures.push(format!(
                        "document {doc_no}, timeline {timeline_no}, frame {}, line {line}, column {column}: {}{construct}",
                        frame + 1,
                        d.code.as_str()
                    ));
                }
            }
        }
    }
    println!(
        "AS3 documents: {as3_documents}; frame scripts: {scripts_total}; statements: \
         {top_level} top-level, {statements} in all; tokens: {tokens}; diagnostics: {}",
        failures.len()
    );
    for (code, n) in &codes {
        println!("    {code}: {n}");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
