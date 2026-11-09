//! `jazari-cli dump <doc> --scripts --as2`: the ActionScript 2 translation
//! of an ActionScript 3 document's frame scripts, side by side with the
//! AS3 (`docs/research/as3-to-as2.md`, section 3.4, item 6).
//!
//! The header gives the translation summary and the document-level notes.
//! Each frame script then shows its diagnostics with their stable codes
//! and positions in the AS3 text, followed by one row per line: the line
//! number, its status, the AS3 line and the AS2 line. The translation keeps
//! every line break, so the rows line up without any alignment. A row ends
//! with the codes of the diagnostics that start on that line.
//!
//! An ActionScript 2 document has nothing to translate; its header lists
//! the `as3-idiom` notes instead (AS3 idioms that compile as AS2 and do
//! nothing).

use std::fmt::Write as _;

use jazari_as2::LineIndex;
use jazari_as3::{LineStatus, Lowered, Translation};
use jazari_xfl::model::Document;

use crate::publishing;

/// Columns a tab advances to (the next multiple), for the side-by-side
/// alignment.
const TAB_STOP: usize = 4;

/// The translation lines of the document header.
pub fn header(out: &mut String, doc: &Document, lowered: Option<&Lowered>) {
    let Some(lowered) = lowered else {
        let notes = publishing::as3_idiom_notes(doc);
        let _ = writeln!(
            out,
            "translation: ActionScript {} document, nothing to translate; {} ActionScript 3 \
             idiom{} noted",
            doc.publish.actionscript_version,
            notes.len(),
            if notes.len() == 1 { "" } else { "s" }
        );
        for note in &notes {
            let _ = writeln!(out, "  {note}");
        }
        return;
    };
    // The summary and the notes about whole items have no line; the
    // scripts' own diagnostics are shown with their scripts.
    let mut document_level = lowered.diagnostics.iter().filter(|d| d.line == 0);
    if let Some(summary) = document_level.next() {
        let _ = writeln!(out, "translation: {}", summary.message);
    }
    for d in document_level {
        let _ = writeln!(out, "  {d}");
    }
}

/// A frame script's block: its translation side by side, or the AS3 alone
/// when the script was not translated (a button or graphic symbol's
/// script, or a layer that is not published).
pub fn script(out: &mut String, translation: Option<&Translation>, as3: &str) {
    let Some(t) = translation else {
        let _ = writeln!(
            out,
            "      frame script (not translated: ActionScript 3 does not run it):"
        );
        for line in split_lines(as3) {
            let _ = writeln!(out, "      | {line}");
        }
        return;
    };
    let _ = writeln!(
        out,
        "      frame script, ActionScript 3 | ActionScript 2 ({}):",
        if t.published {
            "published"
        } else {
            "not published"
        }
    );
    for line in diagnostic_lines(t) {
        let _ = writeln!(out, "      {line}");
    }
    for line in side_by_side(t) {
        let _ = writeln!(out, "      {line}");
    }
}

/// One line per diagnostic of `t`: severity, code, AS3 line and column,
/// message.
pub fn diagnostic_lines(t: &Translation) -> Vec<String> {
    let index = LineIndex::new(&t.as3);
    t.diagnostics
        .iter()
        .map(|d| {
            let (line, column) = index.position(d.span.start);
            format!(
                "{} {}, line {line}, column {column}: {}",
                d.severity,
                d.code,
                d.full_message()
            )
        })
        .collect()
}

/// The widest the AS3 column of [`side_by_side`] gets: longer lines are cut
/// with an ellipsis, so the padding of every row stays small.
pub const MAX_AS3_WIDTH: usize = 120;

/// The rows of `t`: `<line> <status> | <AS3> | <AS2>`, the AS3 column
/// padded to its widest line (tabs expanded; at most [`MAX_AS3_WIDTH`]
/// characters, a longer line cut with `…`), and the codes of the
/// diagnostics starting on the line in brackets at the end. The empty line
/// after a final line break is left out when nothing is on it.
pub fn side_by_side(t: &Translation) -> Vec<String> {
    let as3: Vec<String> = split_lines(&t.as3)
        .into_iter()
        .map(|l| cut(expand_tabs(l)))
        .collect();
    let as2: Vec<String> = split_lines(&t.as2).into_iter().map(expand_tabs).collect();
    let mut rows = as3.len().max(as2.len()).max(t.lines.len());
    let width = as3.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let number_width = rows.to_string().len();
    let index = LineIndex::new(&t.as3);
    let mut codes: Vec<Vec<&str>> = vec![Vec::new(); rows];
    for d in &t.diagnostics {
        let (line, _) = index.position(d.span.start);
        if let Some(slot) = codes.get_mut((line as usize).saturating_sub(1)) {
            let code = d.code.as_str();
            if !slot.contains(&code) {
                slot.push(code);
            }
        }
    }
    let blank = |i: usize| {
        as3.get(i).is_none_or(String::is_empty)
            && as2.get(i).is_none_or(String::is_empty)
            && codes[i].is_empty()
    };
    if rows > 1 && blank(rows - 1) {
        rows -= 1;
    }
    (0..rows)
        .map(|i| {
            let left = as3.get(i).map_or("", String::as_str);
            let right = as2.get(i).map_or("", String::as_str);
            let pad = width - left.chars().count();
            let mut row = format!(
                "{:>number_width$} {:<12} | {left}{:pad$} | {right}",
                i + 1,
                status_word(t.lines.get(i).copied()),
                ""
            );
            if !codes[i].is_empty() {
                let _ = write!(row, "  [{}]", codes[i].join(", "));
            }
            row.trim_end().to_owned()
        })
        .collect()
}

/// The status of a line as printed.
pub fn status_word(status: Option<LineStatus>) -> &'static str {
    match status {
        Some(LineStatus::Verbatim) => "verbatim",
        Some(LineStatus::Rewritten) => "rewritten",
        Some(LineStatus::Approximated) => "approximated",
        Some(LineStatus::Untranslated) => "untranslated",
        None => "",
    }
}

/// The lines of `text`, broken at `\n`, `\r\n` and a lone `\r` as
/// `jazari-as2`'s `LineIndex` counts them (so a text ending in a line break
/// has an empty last line).
pub fn split_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => {
                lines.push(&text[start..i]);
                start = i + 1;
            }
            b'\r' => {
                lines.push(&text[start..i]);
                if bytes.get(i + 1) == Some(&b'\n') {
                    i += 1;
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    lines.push(&text[start..]);
    lines
}

/// `line` cut to [`MAX_AS3_WIDTH`] characters, the last one `…`.
fn cut(line: String) -> String {
    match line.char_indices().nth(MAX_AS3_WIDTH) {
        Some(_) => {
            let mut out: String = line.chars().take(MAX_AS3_WIDTH - 1).collect();
            out.push('…');
            out
        }
        None => line,
    }
}

/// `line` with tabs expanded to the next multiple of [`TAB_STOP`] columns.
fn expand_tabs(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut column = 0;
    for c in line.chars() {
        if c == '\t' {
            let n = TAB_STOP - column % TAB_STOP;
            out.extend(std::iter::repeat_n(' ', n));
            column += n;
        } else {
            out.push(c);
            column += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use jazari_xfl::model::{Frame, Layer, Timeline};

    /// The translation of one frame script on the root of an AS3 document.
    fn translate(script: &str) -> Translation {
        let mut doc = Document::default();
        doc.publish.actionscript_version = 3;
        let mut scene = Timeline::new("Scene 1");
        scene.layers.push(Layer {
            name: "actions".to_owned(),
            frames: vec![Frame {
                duration: 2,
                script: Some(script.to_owned()),
                ..Frame::default()
            }],
            ..Layer::default()
        });
        doc.scenes.push(scene);
        jazari_as3::lower_document(&doc)
            .translations
            .pop()
            .expect("one translation")
    }

    #[test]
    fn rows_show_status_both_languages_and_codes() {
        let t = translate(
            "import flash.events.MouseEvent;\nstop();\ntrace(currentFrame);\n\
             gotoAndStop(1, \"Nowhere\");\n",
        );
        assert!(!t.published);
        assert_eq!(
            side_by_side(&t),
            [
                "1 rewritten    | import flash.events.MouseEvent; |",
                "2 verbatim     | stop();                         | stop();",
                "3 rewritten    | trace(currentFrame);            | trace(_currentframe);",
                "4 untranslated | gotoAndStop(1, \"Nowhere\");      | gotoAndStop(1, \"Nowhere\");  \
                 [as3-unknown-scene]",
            ]
        );
        assert_eq!(
            diagnostic_lines(&t),
            ["error as3-unknown-scene, line 4, column 16: there is no scene named 'Nowhere'"]
        );
    }

    #[test]
    fn long_as3_lines_are_cut() {
        let long = format!("var s = \"{}\";", "a".repeat(5000));
        let t = translate(&format!("{long}\n{}", "stop();\n".repeat(50)));
        let rows = side_by_side(&t);
        assert_eq!(rows.len(), 51);
        let left = |row: &str| row.split(" | ").nth(1).map(|s| s.chars().count());
        assert_eq!(left(&rows[0]), Some(MAX_AS3_WIDTH));
        assert!(rows[0].contains("aaa… | var s"), "{}", &rows[0][..200]);
        assert!(
            rows[1..]
                .iter()
                .all(|r| r.chars().count() < MAX_AS3_WIDTH + 40)
        );
    }

    #[test]
    fn lines_break_like_the_line_index() {
        for text in ["", "a", "a\n", "a\r\nb", "a\rb\r", "a\n\nb", "\r\n\r"] {
            assert_eq!(
                split_lines(text).len(),
                LineIndex::new(text).line_count(),
                "{text:?}"
            );
        }
        assert_eq!(split_lines("a\r\nb\rc\nd"), ["a", "b", "c", "d"]);
    }

    #[test]
    fn tabs_expand_to_stops() {
        assert_eq!(expand_tabs("\tx"), "    x");
        assert_eq!(expand_tabs("ab\tc"), "ab  c");
        assert_eq!(expand_tabs("abcd\te"), "abcd    e");
    }
}
