//! Opens every fixture under `tests/fixtures/` (including any added after the
//! hand-written checks in `fixtures.rs`), plus the samples in an external
//! folder named by `JAZARI_SAMPLES`: its `fixtures/*/xfl` and `f8/smoke-xfl`,
//! and the `.fla` archives directly inside it.
//!
//! Opening must never fail; warnings are printed (`cargo test -- --nocapture`
//! shows them) but do not fail the test, because a new fixture may hold
//! content milestone 1 reports as unsupported. The archives must also read
//! every `Edge@cubics` attribute (shapes Animate saved with cubic curves).

use std::path::{Path, PathBuf};

/// Every `<root>/<name>/xfl` folder holding a DOMDocument.xml, sorted.
fn xfl_folders_in(root: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = std::fs::read_dir(root) {
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let xfl = e.path().join("xfl");
            if xfl.join("DOMDocument.xml").is_file() {
                out.push(xfl);
            }
        }
    }
}

fn fixture_folders() -> Vec<PathBuf> {
    let mut out = Vec::new();
    xfl_folders_in(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures"),
        &mut out,
    );
    if let Some(root) = std::env::var_os("JAZARI_SAMPLES").map(PathBuf::from) {
        xfl_folders_in(&root.join("fixtures"), &mut out);
        let smoke = root.join("f8").join("smoke-xfl");
        if smoke.join("DOMDocument.xml").is_file() {
            out.push(smoke);
        }
    }
    out
}

#[test]
fn every_sample_fixture_opens() {
    let folders = fixture_folders();
    assert!(!folders.is_empty(), "tests/fixtures holds no XFL fixture");
    let mut failures = Vec::new();
    for folder in &folders {
        match jazari_xfl::open(folder) {
            Ok((doc, report)) => {
                println!(
                    "{}: {} × {} px, {} fps, {} scene(s), {} frame(s), {} symbol(s), {} bitmap(s), {} warning(s)",
                    folder.display(),
                    doc.width,
                    doc.height,
                    doc.frame_rate,
                    doc.scenes.len(),
                    doc.scenes.first().map_or(0, |s| s.frame_count()),
                    doc.library.symbols.len(),
                    doc.library.bitmaps.len(),
                    report.len()
                );
                for w in &report {
                    println!("    {w}");
                }
                if doc.scenes.is_empty() {
                    failures.push(format!("{}: no scene", folder.display()));
                }
            }
            Err(e) => failures.push(format!("{}: {e}", folder.display())),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Every `.fla` archive directly inside the `JAZARI_SAMPLES` folder (none
/// when it is unset). They are named only by their position, because the
/// samples may be private.
fn sample_archives() -> Vec<PathBuf> {
    let Some(root) = std::env::var_os("JAZARI_SAMPLES").map(PathBuf::from) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = std::fs::read_dir(root)
        .map(|entries| entries.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    out.retain(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("fla")));
    out.sort();
    out
}

#[test]
fn sample_archives_open_and_read_their_cubic_curves() {
    let mut failures = Vec::new();
    for (n, archive) in sample_archives().iter().enumerate() {
        let opened = std::panic::catch_unwind(|| jazari_xfl::open(archive));
        let (doc, report) = match opened {
            Ok(Ok(read)) => read,
            // A binary FLA is refused, as it should be.
            Ok(Err(jazari_xfl::Error::LegacyFla { .. })) => continue,
            Ok(Err(e)) => {
                failures.push(format!("archive {n}: {e}"));
                continue;
            }
            Err(_) => {
                failures.push(format!("archive {n}: the reader panicked"));
                continue;
            }
        };
        let cubic: Vec<String> = report
            .iter()
            .filter(|w| {
                w.message.contains("only cubic curves") || w.message.starts_with("<Edge> cubics:")
            })
            .map(ToString::to_string)
            .collect();
        let ours = report
            .iter()
            .filter(|w| w.message.contains("cubic curve group(s)"))
            .count();
        println!(
            "archive {n}: {} scene(s), {} symbol(s), {} warning(s), {} unreadable cubic \
             edge(s), {ours} shape(s) with cubics approximated by us",
            doc.scenes.len(),
            doc.library.symbols.len(),
            report.len(),
            cubic.len()
        );
        if !cubic.is_empty() {
            failures.push(format!("archive {n}:\n    {}", cubic.join("\n    ")));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
