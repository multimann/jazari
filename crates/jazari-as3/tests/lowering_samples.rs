//! Opt-in: lowers every ActionScript 3 document in the folder named by
//! `JAZARI_SAMPLES` (the `.fla` archives directly inside it and the XFL
//! folders one level down), read by `jazari-xfl` as the publisher reads
//! them, and checks the invariants of section 6.3 on every script. Skips
//! when the variable is unset.
//!
//! The samples may be private: the output is counts and diagnostic codes
//! only, never file names, code, names or strings. Set
//! `JAZARI_LOWERING_OUT` to a folder (git-ignored, under `target/`) to
//! write each script's AS3, AS2 and diagnostics there for review.

mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use support::{check_invariants, compiler};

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

#[test]
fn every_frame_script_of_the_as3_samples_lowers() {
    let Some(root) = std::env::var_os("JAZARI_SAMPLES").map(PathBuf::from) else {
        println!("JAZARI_SAMPLES is not set; skipped");
        return;
    };
    let out_dir = std::env::var_os("JAZARI_LOWERING_OUT").map(PathBuf::from);
    let compiler = compiler();
    let mut documents_seen = 0;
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
        documents_seen += 1;
        let lowered = jazari_as3::lower_document(&doc);
        let s = lowered.summary;
        println!(
            "document {doc_no}: {} frame scripts; {} published, {} not published; {} errors, {} \
             warnings",
            s.scripts, s.published, s.not_published, s.errors, s.warnings
        );
        for t in &lowered.translations {
            for d in &t.diagnostics {
                *codes
                    .entry(format!("{} {}", d.severity, d.code))
                    .or_default() += 1;
            }
        }
        let mut statuses: BTreeMap<String, usize> = BTreeMap::new();
        for t in &lowered.translations {
            for l in &t.lines {
                *statuses.entry(format!("{l:?}")).or_default() += 1;
            }
        }
        println!("    line statuses: {statuses:?}");
        if s.errors > 0 {
            failures.push(format!("document {doc_no}: {} errors", s.errors));
        }
        for f in check_invariants(&doc, &lowered, &compiler) {
            // The failure text may quote the script: keep it out of the
            // log, count it only.
            failures.push(format!(
                "document {doc_no}: invariant failed ({} bytes of detail)",
                f.len()
            ));
            if let Some(dir) = &out_dir {
                let file = dir.join(format!("doc{doc_no}-invariants.txt"));
                let mut old = std::fs::read_to_string(&file).unwrap_or_default();
                old.push_str(&f);
                old.push_str("\n\n");
                std::fs::write(file, old).ok();
            }
        }
        // Publish the lowered copy as the CLI will: the runtime class is a
        // virtual class, and compile errors are remapped to the AS3
        // scripts (an error there is a translator bug).
        let published = publish(&doc, &lowered);
        let mut severities: BTreeMap<String, usize> = BTreeMap::new();
        for d in &published.diagnostics {
            *severities.entry(d.severity.to_string()).or_default() += 1;
            if d.message.starts_with("internal translation error") {
                failures.push(format!(
                    "document {doc_no}: an internal error when publishing"
                ));
            }
        }
        println!(
            "    published: {} bytes; publish diagnostics by severity: {severities:?}",
            published.swf.as_ref().map_or(0, Vec::len)
        );
        if published.swf.is_none() {
            failures.push(format!("document {doc_no}: no SWF"));
        }
        if let Some(dir) = &out_dir {
            write_details(dir, doc_no, &lowered);
            if let Some(swf) = &published.swf {
                std::fs::write(dir.join(format!("doc{doc_no}.swf")), swf).ok();
            }
            let text: String = published
                .diagnostics
                .iter()
                .map(|d| format!("{d}\n"))
                .collect();
            std::fs::write(dir.join(format!("doc{doc_no}-publish.txt")), text).ok();
        }
    }
    println!("AS3 documents: {documents_seen}");
    for (code, n) in &codes {
        println!("    {code}: {n}");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The release build of the lowered document, with remapped diagnostics.
fn publish(
    doc: &jazari_xfl::Document,
    lowered: &jazari_as3::Lowered,
) -> jazari_publish::PublishOutput {
    let mut options = jazari_as2::CompilerOptions {
        class_paths: vec![doc.source.base_dir.clone()],
        include_base: Some(doc.source.base_dir.clone()),
        ..jazari_as2::CompilerOptions::default()
    };
    jazari_as3::add_runtime(&mut options);
    let compiler = jazari_as2::Compiler::new(options);
    let fonts = jazari_text::FontLibrary::new();
    let mut out = jazari_publish::publish(
        &lowered.doc,
        &jazari_publish::PublishOptions {
            mode: jazari_publish::BuildMode::Release,
            compress: true,
        },
        &fonts,
        &compiler,
    );
    out.diagnostics = lowered.remap(std::mem::take(&mut out.diagnostics));
    out
}

/// Each script's AS3, AS2, line statuses and diagnostics, for review.
fn write_details(dir: &Path, doc_no: usize, lowered: &jazari_as3::Lowered) {
    let dir = dir.join(format!("doc{doc_no}"));
    std::fs::create_dir_all(&dir).ok();
    for (i, t) in lowered.translations.iter().enumerate() {
        let mut text = format!("{}\npublished: {}\n", t.origin, t.published);
        for d in &t.diagnostics {
            let index = jazari_as2::LineIndex::new(&t.as3);
            let (line, col) = index.position(d.span.start);
            text.push_str(&format!(
                "{line}:{col} {} {}: {}\n",
                d.severity,
                d.code,
                d.full_message()
            ));
        }
        text.push_str("--- as3\n");
        text.push_str(&t.as3);
        text.push_str("\n--- as2\n");
        text.push_str(&t.as2);
        text.push_str("\n--- lines\n");
        for (n, l) in t.lines.iter().enumerate() {
            text.push_str(&format!("{} {l:?}\n", n + 1));
        }
        std::fs::write(dir.join(format!("{i:03}.txt")), text).ok();
    }
    let mut all = String::new();
    for d in &lowered.diagnostics {
        all.push_str(&d.to_string());
        all.push('\n');
    }
    std::fs::write(dir.join("diagnostics.txt"), all).ok();
}
