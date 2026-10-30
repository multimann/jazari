//! Damaged and incrementally saved `.fla` archives, built by hand: a central
//! directory that lists too few entries or is missing, wrong directory
//! offsets, duplicated entries, and stale library files that DOMDocument no
//! longer lists.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use jazari_xfl::model::Document;
use jazari_xfl::{Error, ImportReport, WarningKind};

/// A fresh, empty scratch folder for one test.
fn scratch(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("jazari-xfl-damaged")
        .join(test);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("scratch folder");
    dir
}

/// A ZIP archive of `(name, text)` entries, deflated, as bytes.
fn zip_bytes(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, text) in entries {
        zip.start_file(*name, options).expect("start entry");
        zip.write_all(text.as_bytes()).expect("write entry");
    }
    zip.finish().expect("finish archive").into_inner()
}

/// Offset of the end-of-central-directory record (archives without a
/// comment).
fn eocd(bytes: &[u8]) -> usize {
    let at = bytes.len() - 22;
    assert_eq!(&bytes[at..at + 4], b"PK\x05\x06");
    at
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"))
}

fn open(dir: &Path, name: &str, bytes: &[u8]) -> jazari_xfl::Result<(Document, ImportReport)> {
    let path = dir.join(name);
    fs::write(&path, bytes).expect("write archive");
    jazari_xfl::open(&path)
}

fn symbol(name: &str, places: &[&str]) -> String {
    let elements: String = places
        .iter()
        .map(|p| format!(r#"<DOMSymbolInstance libraryItemName="{p}"/>"#))
        .collect();
    format!(
        r#"<DOMSymbolItem xmlns="http://ns.adobe.com/xfl/2008/" name="{name}"><timeline><DOMTimeline name="{name}"><layers><DOMLayer name="L"><frames><DOMFrame index="0"><elements>{elements}</elements></DOMFrame></frames></DOMLayer></layers></DOMTimeline></timeline></DOMSymbolItem>"#
    )
}

fn document(includes: &[&str], places: &[&str]) -> String {
    let includes: String = includes
        .iter()
        .map(|i| format!(r#"<Include href="{i}"/>"#))
        .collect();
    let elements: String = places
        .iter()
        .map(|p| format!(r#"<DOMSymbolInstance libraryItemName="{p}"/>"#))
        .collect();
    format!(
        r#"<DOMDocument xmlns="http://ns.adobe.com/xfl/2008/" width="100" height="100" xflVersion="2.2"><symbols>{includes}</symbols><timelines><DOMTimeline name="Scene 1"><layers><DOMLayer name="L"><frames><DOMFrame index="0"><elements>{elements}</elements></DOMFrame></frames></DOMLayer></layers></DOMTimeline></timelines></DOMDocument>"#
    )
}

/// A three-symbol document: the scene places A, A places B, B places C.
fn chain() -> Vec<u8> {
    let doc = document(&["A.xml", "B.xml", "C.xml"], &["A"]);
    let (a, b, c) = (symbol("A", &["B"]), symbol("B", &["C"]), symbol("C", &[]));
    zip_bytes(&[
        ("DOMDocument.xml", &doc),
        ("LIBRARY/A.xml", &a),
        ("LIBRARY/B.xml", &b),
        ("LIBRARY/C.xml", &c),
    ])
}

fn names(doc: &Document) -> Vec<&str> {
    doc.library.symbols.keys().map(String::as_str).collect()
}

fn damage_notes(report: &ImportReport) -> Vec<&str> {
    report
        .iter()
        .filter(|w| w.message.starts_with("the archive is damaged"))
        .map(|w| w.message.as_str())
        .collect()
}

#[test]
fn an_intact_archive_reports_no_damage() {
    let dir = scratch("intact");
    let (doc, report) = open(&dir, "a.fla", &chain()).expect("open");
    assert_eq!(names(&doc), ["A", "B", "C"]);
    assert!(report.is_empty(), "{report:?}");
}

#[test]
fn entries_the_directory_count_leaves_out_are_recovered() {
    let dir = scratch("short-count");
    let mut bytes = chain();
    let at = eocd(&bytes);
    // Two entries instead of four, on this disk and in total.
    bytes[at + 8..at + 10].copy_from_slice(&2u16.to_le_bytes());
    bytes[at + 10..at + 12].copy_from_slice(&2u16.to_le_bytes());
    let (doc, report) = open(&dir, "a.fla", &bytes).expect("open");
    assert_eq!(names(&doc), ["A", "B", "C"]);
    assert_eq!(
        damage_notes(&report),
        [
            "the archive is damaged: its central directory counts 2 entries; 2 more recovered \
             from their local headers"
        ]
    );
    assert!(
        report
            .iter()
            .all(|w| w.message.starts_with("the archive is damaged")),
        "{report:?}"
    );
}

#[test]
fn an_archive_without_its_directory_opens_from_local_headers() {
    let dir = scratch("no-directory");
    let bytes = chain();
    let cd_offset = u32_at(&bytes, eocd(&bytes) + 16) as usize;
    let (doc, report) = open(&dir, "a.fla", &bytes[..cd_offset]).expect("open");
    assert_eq!(names(&doc), ["A", "B", "C"]);
    let notes = damage_notes(&report);
    assert_eq!(notes.len(), 1, "{report:?}");
    assert!(notes[0].ends_with("4 entries recovered from their local headers"));
}

#[test]
fn orphans_of_an_incremental_save_are_not_entries() {
    let dir = scratch("orphan");
    // A deleted symbol's file left before the directory, which no longer
    // lists it (the directory offset moves past it).
    let bytes = chain();
    let cd_offset = u32_at(&bytes, eocd(&bytes) + 16) as usize;
    let orphan_zip = zip_bytes(&[("LIBRARY/Deleted.xml", &symbol("Deleted", &[]))]);
    let orphan = &orphan_zip[..u32_at(&orphan_zip, eocd(&orphan_zip) + 16) as usize];
    let mut saved = bytes[..cd_offset].to_vec();
    saved.extend_from_slice(orphan);
    saved.extend_from_slice(&bytes[cd_offset..]);
    let at = eocd(&saved);
    let moved = (cd_offset + orphan.len()) as u32;
    saved[at + 16..at + 20].copy_from_slice(&moved.to_le_bytes());
    let (doc, report) = open(&dir, "a.fla", &saved).expect("open");
    assert_eq!(names(&doc), ["A", "B", "C"]);
    assert!(report.is_empty(), "{report:?}");
}

#[test]
fn a_wrong_directory_offset_falls_back_to_local_headers() {
    let dir = scratch("bad-offset");
    let offset = u32_at(&chain(), eocd(&chain()) + 16);
    for wrong in [offset / 2, 0, offset - 1, offset + 7] {
        let mut bytes = chain();
        let at = eocd(&bytes);
        bytes[at + 16..at + 20].copy_from_slice(&wrong.to_le_bytes());
        let (doc, report) = open(&dir, "a.fla", &bytes).expect("open");
        assert_eq!(names(&doc), ["A", "B", "C"], "offset {wrong}");
        assert_eq!(damage_notes(&report).len(), 1, "offset {wrong}: {report:?}");
    }
}

#[test]
fn a_truncated_archive_keeps_its_whole_entries() {
    let dir = scratch("truncated");
    let bytes = chain();
    let cd_offset = u32_at(&bytes, eocd(&bytes) + 16) as usize;
    // Cut inside the last entry (C.xml): A and B survive, C is missing.
    let (doc, report) = open(&dir, "a.fla", &bytes[..cd_offset - 10]).expect("open");
    assert_eq!(names(&doc), ["A", "B"]);
    assert!(
        report
            .iter()
            .any(|w| w.kind == WarningKind::MissingItem && w.message.contains("C.xml")),
        "{report:?}"
    );
}

#[test]
fn the_later_copy_of_an_appended_entry_wins() {
    let dir = scratch("appended");
    let doc = document(&["A.xml"], &["A"]);
    let old = symbol("A", &["Gone"]);
    let new = symbol("A", &[]);
    let bytes = zip_bytes(&[("DOMDocument.xml", &doc), ("LIBRARY/A.xml", &old)]);
    // Append a second copy of LIBRARY/A.xml holding the newer symbol, and
    // leave the directory out (the walk must take the later copy).
    let cd_offset = u32_at(&bytes, eocd(&bytes) + 16) as usize;
    let mut damaged = bytes[..cd_offset].to_vec();
    let newer = zip_bytes(&[("LIBRARY/A.xml", &new)]);
    let newer_cd = u32_at(&newer, eocd(&newer) + 16) as usize;
    damaged.extend_from_slice(&newer[..newer_cd]);
    let (doc, report) = open(&dir, "a.fla", &damaged).expect("open");
    assert_eq!(names(&doc), ["A"]);
    // The newer copy places nothing, so nothing is missing.
    assert!(
        !report.iter().any(|w| w.kind == WarningKind::MissingItem),
        "{report:?}"
    );
}

#[test]
fn an_unreadable_document_names_the_entry_inside_the_archive() {
    let dir = scratch("bad-document");
    let doc = document(&[], &[]);
    let mut bytes = zip_bytes(&[("DOMDocument.xml", &doc)]);
    // Damage the deflated data (after the 30-byte header and the name).
    for b in &mut bytes[30 + "DOMDocument.xml".len()..][..12] {
        *b ^= 0x5A;
    }
    let err = open(&dir, "a.fla", &bytes).expect_err("damaged document");
    assert!(matches!(err, Error::Entry { ref entry, .. } if entry == "DOMDocument.xml"));
    let text = err.to_string();
    assert!(
        text.starts_with("cannot read DOMDocument.xml in the archive "),
        "{text}"
    );
    assert!(!text.contains("a.fla\\DOMDocument") && !text.contains("a.fla/DOMDocument"));
}

#[test]
fn garbage_is_still_not_an_archive() {
    let dir = scratch("garbage");
    assert!(matches!(
        open(&dir, "a.fla", b"PK\x03\x04 not really an archive"),
        Err(Error::Zip { .. })
    ));
}

#[test]
fn stale_library_files_are_left_out_unless_an_instance_needs_them() {
    let dir = scratch("stale");
    // The scene places Listed (listed) and Needed (not listed); Needed
    // places Deep (not listed either). Old and the case variant LISTED are
    // stale copies nothing uses.
    let doc = document(&["Listed.xml"], &["Listed", "Needed"]);
    let bytes = zip_bytes(&[
        ("DOMDocument.xml", &doc),
        ("LIBRARY/Deep.xml", &symbol("Deep", &[])),
        ("LIBRARY/LISTED.xml", &symbol("LISTED", &["Gone"])),
        ("LIBRARY/Listed.xml", &symbol("Listed", &[])),
        ("LIBRARY/Needed.xml", &symbol("Needed", &["Deep"])),
        ("LIBRARY/Old.xml", &symbol("Old", &["Gone"])),
    ]);
    let (doc, report) = open(&dir, "a.fla", &bytes).expect("open");
    assert_eq!(names(&doc), ["Listed", "Needed", "Deep"]);
    let found: Vec<(WarningKind, &str)> = report
        .iter()
        .map(|w| (w.kind, w.location.file.as_deref().unwrap_or("")))
        .collect();
    assert_eq!(
        found,
        [
            (WarningKind::Other, "LIBRARY/Needed.xml"),
            (WarningKind::Other, "LIBRARY/Deep.xml"),
            (WarningKind::Info, "LIBRARY/LISTED.xml"),
            (WarningKind::Info, "LIBRARY/Old.xml"),
        ],
        "{report:?}"
    );
    assert!(report.warnings[2].message.contains("stale entry"));
    assert!(report.warnings[2].message.contains("'LISTED'"));
}

#[test]
fn without_a_symbol_list_every_library_file_is_loaded() {
    let dir = scratch("no-list");
    let doc = r#"<DOMDocument xmlns="http://ns.adobe.com/xfl/2008/" xflVersion="2.2"><timelines><DOMTimeline name="Scene 1"/></timelines></DOMDocument>"#;
    let bytes = zip_bytes(&[
        ("DOMDocument.xml", doc),
        ("LIBRARY/One.xml", &symbol("One", &[])),
        ("LIBRARY/Two.xml", &symbol("Two", &[])),
    ]);
    let (doc, report) = open(&dir, "a.fla", &bytes).expect("open");
    assert_eq!(names(&doc), ["One", "Two"]);
    assert!(
        report
            .iter()
            .all(|w| w.kind == WarningKind::Other && w.message.contains("loaded anyway")),
        "{report:?}"
    );
}
