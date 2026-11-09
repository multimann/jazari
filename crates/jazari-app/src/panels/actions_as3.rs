//! The Actions panel's views of an ActionScript 3 document's frame script
//! (`docs/research/as3-to-as2.md`, section 5.1): the AS3 as written, the
//! AS2 it is translated to, or both side by side.
//!
//! The translation keeps every line, so all views share one gutter: the line
//! number and a mark for the line's status (nothing when verbatim, a faint
//! dot when rewritten, an amber triangle when approximated, a red cross when
//! not translated). A diagnostic underlines its exact AS3 span, shows its
//! message and code on hover and, when clicked, points the Output panel at
//! its row. In the generated view, the tokens the translation wrote are
//! tinted, a line that could not be translated shows a placeholder comment,
//! and calls of the runtime class explain themselves on hover. Lines with
//! right-to-left text are shaped as in the plain view; their marks then
//! cover the whole line.

use std::ops::Range;

use eframe::egui::text::{CCursor, LayoutJob, TextFormat};
use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontId, Painter, Rect, RichText, ScrollArea, Sense,
    Shape, Stroke, Ui, Vec2, pos2, vec2,
};
use jazari_as2::{LineIndex, Origin, Severity};
use jazari_as3::{As3Diagnostic, Code, LineStatus, RUNTIME_CLASS, Translation};
use jazari_xfl::model::Frame;

use crate::shaped::{BASELINE_BELOW_CENTER, ShapedText, needs_shaping};
use crate::workspace::CodeView;

/// egui memory key of the line last scrolled into view.
const SCROLLED_TO: &str = "jazari-actions-as3-scrolled-to";
/// Columns a tab takes, as in the plain view.
const TAB: usize = 4;
/// Largest token grid compared when tinting a generated line; longer lines
/// are tinted whole.
const MAX_DIFF_CELLS: usize = 250_000;

/// A diagnostic to point the Output panel at, found by a click.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusOutput {
    /// Where the diagnostic is located.
    pub origin: Origin,
    /// 1-based AS3 line.
    pub line: u32,
    /// 1-based AS3 column.
    pub column: u32,
    /// The message, help included.
    pub message: String,
}

impl FocusOutput {
    fn of(t: &Translation, d: &As3Diagnostic) -> Self {
        let (line, column) = LineIndex::new(&t.as3).position(d.span.start);
        Self {
            origin: t.origin.clone(),
            line,
            column,
            message: d.full_message(),
        }
    }
}

/// The header's controls: the "ActionScript 3.0" badge, the view toggle
/// and, when generated text is shown, a button that copies it.
pub fn header(ui: &mut Ui, view: &mut CodeView, translation: Option<&Translation>) {
    let accent = Color32::from_rgb(70, 130, 200);
    egui::Frame::new()
        .stroke(Stroke::new(1.0, accent))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(egui::Margin::symmetric(5, 0))
        .show(ui, |ui| {
            ui.label(
                RichText::new(tr!("actions.as3_badge"))
                    .small()
                    .color(accent),
            );
        })
        .response
        .on_hover_text(tr!("actions.as3_badge_hover"));
    ui.separator();
    for (value, label) in [
        (CodeView::As3, tr!("actions.view_as3")),
        (CodeView::As2, tr!("actions.view_as2")),
        (CodeView::SideBySide, tr!("actions.view_side")),
    ] {
        ui.selectable_value(view, value, label)
            .on_hover_text(tr!("actions.view_hover"));
    }
    if let Some(t) = translation.filter(|_| *view != CodeView::As3) {
        ui.separator();
        if ui
            .button(tr!("actions.copy_as2"))
            .on_hover_text(tr!("actions.copy_as2_hover"))
            .clicked()
        {
            ui.ctx().copy_text(t.as2.clone());
        }
    }
}

/// What the code view shows.
pub struct Content<'a> {
    /// Identifies the script (timeline, layer, keyframe): each script keeps
    /// its own scroll position.
    pub key: egui::Id,
    /// The keyframe span holding the script.
    pub span: &'a Frame,
    /// The selected frame (0-based).
    pub frame: u32,
    /// The frame script, when it has one.
    pub script: Option<&'a str>,
    /// Its translation; `None` for a script that is never published.
    pub translation: Option<&'a Translation>,
    /// `(instance name, script)` of the instances on the keyframe.
    pub instances: &'a [(String, String)],
    /// The chosen view.
    pub view: CodeView,
    /// The line to highlight (chosen in the Output panel).
    pub highlight: Option<u32>,
}

/// Draws the banner and the code; returns the diagnostic a click asked to
/// show in the Output panel.
pub fn show(ui: &mut Ui, shaped: &mut ShapedText, code: &Content<'_>) -> Option<FocusOutput> {
    let mut focus = banner(ui, code);
    let as3_lines = code.script.map(split_lines).unwrap_or_default();
    let as2_lines = code.translation.map(|t| split_lines(&t.as2));
    let marks = code
        .translation
        .map(|t| line_marks(t, &as3_lines))
        .unwrap_or_default();
    let rows = rows(code, &as3_lines);
    let view = if code.translation.is_some() {
        code.view
    } else {
        // A script that is never translated has nothing to generate.
        CodeView::As3
    };
    let digits = rows
        .iter()
        .filter_map(|r| match r {
            Row::Script(i) => Some(i + 1),
            Row::Plain { number, .. } => Some(*number as usize),
            Row::Heading { .. } => None,
        })
        .max()
        .unwrap_or(1)
        .to_string()
        .len();
    let mono = egui::TextStyle::Monospace.resolve(ui.style());
    let row_height = ui
        .text_style_height(&egui::TextStyle::Monospace)
        .max(mono.size * 1.35);
    let char_width = ui
        .painter()
        .layout_no_wrap("0".to_owned(), mono.clone(), Color32::WHITE)
        .size()
        .x;
    let gutter = digits as f32 * char_width + 6.0 + row_height + 6.0;
    let longest = as3_lines
        .iter()
        .map(|(_, l)| display_len(l))
        .chain(as2_lines.iter().flatten().map(|(_, l)| display_len(l)))
        .chain(code.instances.iter().flat_map(|(_, s)| {
            split_lines(s)
                .into_iter()
                .map(|(_, l)| display_len(l))
                .collect::<Vec<_>>()
        }))
        .max()
        .unwrap_or(0);
    let side = view == CodeView::SideBySide;
    if side {
        column_headers(ui, gutter);
    }
    let width = if side {
        ui.available_width()
    } else {
        ui.available_width()
            .max(gutter + longest as f32 * char_width + 12.0)
    };

    let spacing = ui.spacing().item_spacing.y;
    let mut area = ScrollArea::both()
        .id_salt(("actions-as3-code", code.key))
        .auto_shrink([false, false]);
    let scroll_id = egui::Id::new(SCROLLED_TO);
    match code.highlight {
        None => ui.ctx().data_mut(|d| d.remove::<u32>(scroll_id)),
        Some(line) => {
            let done = ui.ctx().data(|d| d.get_temp::<u32>(scroll_id)) == Some(line);
            let index = rows
                .iter()
                .position(|r| matches!(r, Row::Script(i) if *i + 1 == line as usize));
            if let (false, Some(index)) = (done, index) {
                let target = index as f32 * (row_height + spacing);
                area = area.vertical_scroll_offset((target - ui.available_height() / 2.0).max(0.0));
                ui.ctx().data_mut(|d| d.insert_temp(scroll_id, line));
            }
        }
    }
    let style = Style::new(ui.visuals(), mono, char_width);
    area.show_rows(ui, row_height, rows.len(), |ui, range| {
        for row in &rows[range] {
            let (rect, _) = ui.allocate_exact_size(vec2(width, row_height), Sense::hover());
            if !ui.is_rect_visible(rect) {
                continue;
            }
            match row {
                Row::Heading { text, note } => {
                    let painter = ui.painter_at(rect);
                    let r = painter.text(
                        pos2(rect.left() + 2.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        text,
                        FontId::proportional(style.mono.size),
                        style.strong,
                    );
                    if let Some(note) = note {
                        painter.text(
                            pos2(r.right() + 8.0, rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            *note,
                            FontId::proportional(style.mono.size * 0.95),
                            style.warn,
                        );
                    }
                }
                Row::Plain { number, text } => {
                    paint_number(ui, &style, rect, *number, digits);
                    let column = column_rect(rect, gutter, side, false);
                    let line = Line {
                        text,
                        marks: &[],
                        tints: &[],
                        placeholder: None,
                    };
                    paint_line(ui, shaped, &style, column, &line, None);
                }
                Row::Script(i) => {
                    let (Some(t), number) = (code.translation, *i as u32 + 1) else {
                        continue;
                    };
                    if code.highlight == Some(number) {
                        ui.painter().rect_filled(
                            rect.expand2(vec2(2.0, 0.0)),
                            CornerRadius::same(2),
                            style.highlight,
                        );
                    }
                    paint_number(ui, &style, rect, number, digits);
                    let status = t.lines.get(*i).copied().unwrap_or(LineStatus::Verbatim);
                    let line_marks = marks.get(*i).map_or(&[][..], Vec::as_slice);
                    if let Some(f) = paint_status(ui, &style, rect, digits, status, t, line_marks) {
                        focus = Some(f);
                    }
                    let as3_text = as3_lines.get(*i).map_or("", |(_, l)| *l);
                    let as2_text = as2_lines
                        .as_ref()
                        .and_then(|l| l.get(*i))
                        .map_or("", |(_, l)| *l);
                    if view != CodeView::As2 {
                        let column = column_rect(rect, gutter, side, false);
                        let line = Line {
                            text: as3_text,
                            marks: line_marks,
                            tints: &[],
                            placeholder: None,
                        };
                        if let Some(f) = paint_line(ui, shaped, &style, column, &line, Some(t)) {
                            focus = Some(f);
                        }
                    }
                    if view != CodeView::As3 {
                        let column = column_rect(rect, gutter, side, side);
                        let placeholder = (status == LineStatus::Untranslated)
                            .then(|| placeholder(t, line_marks, as2_text));
                        let tints = if status == LineStatus::Rewritten
                            || status == LineStatus::Approximated
                        {
                            rewritten_ranges(as3_text, as2_text)
                        } else {
                            Vec::new()
                        };
                        let line = Line {
                            text: as2_text,
                            marks: &[],
                            tints: &tints,
                            placeholder: placeholder.as_deref(),
                        };
                        paint_line(ui, shaped, &style, column, &line, None);
                    }
                    if side {
                        let x = column_rect(rect, gutter, true, true).left() - 4.0;
                        ui.painter().line_segment(
                            [pos2(x, rect.top()), pos2(x, rect.bottom())],
                            Stroke::new(1.0, style.separator),
                        );
                    }
                }
            }
        }
    });
    focus
}

/// The banner above a script that is not published, with a link to its
/// first error in the Output panel.
fn banner(ui: &mut Ui, code: &Content<'_>) -> Option<FocusOutput> {
    code.script?;
    let error = Color32::from_rgb(230, 90, 80);
    let (text, first) = match code.translation {
        None => (tr!("actions.not_translated").to_owned(), None),
        Some(t) if t.published => return None,
        Some(t) => {
            let lines = t
                .lines
                .iter()
                .filter(|s| **s == LineStatus::Untranslated)
                .count();
            let text = match lines {
                0 => tr!("actions.banner_script").to_owned(),
                1 => tr!("actions.banner_one").to_owned(),
                n => tr!("actions.banner_many", count = n),
            };
            let first = t
                .diagnostics
                .iter()
                .find(|d| d.severity == Severity::Error)
                .map(|d| FocusOutput::of(t, d));
            (text, first)
        }
    };
    let color = if code.translation.is_some() {
        error
    } else {
        ui.visuals().warn_fg_color
    };
    let mut clicked = false;
    egui::Frame::group(ui.style())
        .stroke(Stroke::new(1.0, color))
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(text).color(color));
                if first.is_some() && ui.link(tr!("actions.banner_link")).clicked() {
                    clicked = true;
                }
            });
        });
    ui.add_space(2.0);
    first.filter(|_| clicked)
}

/// "ActionScript 3" and "ActionScript 2.0 (generated)" over the two columns.
fn column_headers(ui: &mut Ui, gutter: f32) {
    let height = ui.text_style_height(&egui::TextStyle::Small) + 4.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    let color = ui.visuals().weak_text_color();
    let font = egui::TextStyle::Small.resolve(ui.style());
    for (right, text) in [
        (false, tr!("actions.column_as3")),
        (true, tr!("actions.column_as2")),
    ] {
        let column = column_rect(rect, gutter, true, right);
        painter.text(
            pos2(column.left(), rect.center().y),
            egui::Align2::LEFT_CENTER,
            text,
            font.clone(),
            color,
        );
    }
}

/// The colours and font of the code view.
struct Style {
    mono: FontId,
    char_width: f32,
    text: Color32,
    strong: Color32,
    weak: Color32,
    warn: Color32,
    error: Color32,
    info: Color32,
    tint: Color32,
    highlight: Color32,
    separator: Color32,
}

impl Style {
    fn new(v: &egui::Visuals, mono: FontId, char_width: f32) -> Self {
        let tint = if v.dark_mode {
            Color32::from_rgba_unmultiplied(80, 150, 230, 60)
        } else {
            Color32::from_rgba_unmultiplied(60, 130, 220, 45)
        };
        Self {
            mono,
            char_width,
            text: v.text_color(),
            strong: v.strong_text_color(),
            weak: v.weak_text_color(),
            warn: Color32::from_rgb(230, 160, 30),
            error: Color32::from_rgb(235, 80, 70),
            info: Color32::from_rgb(90, 160, 230),
            tint,
            highlight: v.selection.bg_fill.gamma_multiply(0.5),
            separator: v.widgets.noninteractive.bg_stroke.color,
        }
    }

    fn severity(&self, s: Severity) -> Color32 {
        match s {
            Severity::Error => self.error,
            Severity::Warning => self.warn,
            Severity::Info => self.info,
        }
    }
}

/// One row of the code view.
#[derive(Debug, Clone, PartialEq)]
enum Row<'a> {
    /// Where the following lines come from, with an optional note.
    Heading {
        text: String,
        note: Option<&'static str>,
    },
    /// Line `i` (0-based) of the frame script and of its translation.
    Script(usize),
    /// A line shown as written (an instance script, or a frame script that
    /// is never translated).
    Plain { number: u32, text: &'a str },
}

/// The rows: the frame script, then each instance script under a heading
/// that says it is ignored.
fn rows<'a>(code: &Content<'a>, as3_lines: &[(usize, &'a str)]) -> Vec<Row<'a>> {
    let mut rows = Vec::new();
    if code.script.is_some() {
        if code.span.index != code.frame {
            rows.push(Row::Heading {
                text: tr!(
                    "actions.keyframe_at",
                    frame = u64::from(code.span.index) + 1
                ),
                note: None,
            });
        }
        for (i, (_, text)) in as3_lines.iter().enumerate() {
            rows.push(if code.translation.is_some() {
                Row::Script(i)
            } else {
                Row::Plain {
                    number: u32::try_from(i + 1).unwrap_or(u32::MAX),
                    text,
                }
            });
        }
    }
    for (name, source) in code.instances {
        rows.push(Row::Heading {
            text: tr!("actions.instance", name = name),
            note: Some(tr!("actions.instance_ignored")),
        });
        for (i, (_, text)) in split_lines(source).into_iter().enumerate() {
            rows.push(Row::Plain {
                number: u32::try_from(i + 1).unwrap_or(u32::MAX),
                text,
            });
        }
    }
    rows
}

/// The lines of `text` as the translator and the compiler count them
/// (`\n`, `\r\n` or a lone `\r` ends a line): each line's first byte and
/// its text without the line break.
fn split_lines(text: &str) -> Vec<(usize, &str)> {
    let index = LineIndex::new(text);
    let count = u32::try_from(index.line_count()).unwrap_or(u32::MAX);
    (1..=count)
        .map(|line| {
            let start = index.line_start(line).unwrap_or(text.len());
            let end = index.line_start(line + 1).unwrap_or(text.len());
            let body = text[start..end]
                .strip_suffix('\n')
                .unwrap_or(&text[start..end]);
            let body = body.strip_suffix('\r').unwrap_or(body);
            (start, body)
        })
        .collect()
}

/// A diagnostic's part on one line.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Mark {
    /// Bytes of the line; empty at a position with nothing to underline.
    range: Range<usize>,
    /// Index into the translation's diagnostics.
    diagnostic: usize,
    severity: Severity,
}

/// For each line, the parts of the diagnostics on it, most severe last (so
/// they are drawn on top). A note about the whole script has no part.
fn line_marks(t: &Translation, lines: &[(usize, &str)]) -> Vec<Vec<Mark>> {
    let mut out = vec![Vec::new(); lines.len()];
    for (k, d) in t.diagnostics.iter().enumerate() {
        let span = d.span;
        if span.is_empty() && span.start == 0 && d.code == Code::Internal {
            continue;
        }
        for (i, (start, text)) in lines.iter().enumerate() {
            let end = start + text.len();
            let range = if span.is_empty() {
                if span.start < *start || span.start > end {
                    continue;
                }
                // One character at the position, when there is one.
                let at = span.start - start;
                let next = text[at..].chars().next().map_or(0, char::len_utf8);
                at..at + next
            } else {
                let from = span.start.max(*start);
                let to = span.end.min(end);
                if from >= to {
                    continue;
                }
                from - start..to - start
            };
            out[i].push(Mark {
                range,
                diagnostic: k,
                severity: d.severity,
            });
        }
    }
    for marks in &mut out {
        marks.sort_by_key(|m| severity_rank(m.severity));
    }
    out
}

fn severity_rank(s: Severity) -> u8 {
    match s {
        Severity::Info => 0,
        Severity::Warning => 1,
        Severity::Error => 2,
    }
}

/// The generated view's text for a line that could not be translated: the
/// line's indentation and a comment naming the errors' codes.
fn placeholder(t: &Translation, marks: &[Mark], as2: &str) -> String {
    let mut codes: Vec<&str> = marks
        .iter()
        .filter(|m| m.severity == Severity::Error)
        .filter_map(|m| t.diagnostics.get(m.diagnostic))
        .map(|d| d.code.as_str())
        .collect();
    codes.dedup();
    let indent: String = as2.chars().take_while(|c| c.is_whitespace()).collect();
    if codes.is_empty() {
        format!("{indent}{}", tr!("actions.placeholder"))
    } else {
        format!(
            "{indent}{}",
            tr!("actions.placeholder_codes", codes = codes.join(", "))
        )
    }
}

/// The byte ranges of `as2` that the translation wrote: its tokens that are
/// not in a heaviest common subsequence with the tokens of `as3`, each
/// token weighing its length (so a kept name counts for more than the
/// punctuation around it). White space between two such tokens joins them.
fn rewritten_ranges(as3: &str, as2: &str) -> Vec<Range<usize>> {
    let a: Vec<Range<usize>> = tokens(as3);
    let b: Vec<Range<usize>> = tokens(as2);
    if b.is_empty() {
        return Vec::new();
    }
    let matched = if a.len().saturating_mul(b.len()) > MAX_DIFF_CELLS {
        vec![false; b.len()]
    } else {
        common(&a, as3, &b, as2)
    };
    let mut out: Vec<Range<usize>> = Vec::new();
    for (token, &kept) in b.iter().zip(&matched) {
        if kept {
            continue;
        }
        match out.last_mut() {
            Some(last) if as2[last.end..token.start].trim().is_empty() => last.end = token.end,
            _ => out.push(token.clone()),
        }
    }
    out
}

/// Which tokens of `b` are in a heaviest common subsequence with `a`.
fn common(a: &[Range<usize>], a_text: &str, b: &[Range<usize>], b_text: &str) -> Vec<bool> {
    let (n, m) = (a.len(), b.len());
    // The weight of a[i] when it equals b[j], else nothing.
    let pair = |i: usize, j: usize| {
        let (x, y) = (&a_text[a[i].clone()], &b_text[b[j].clone()]);
        (x == y).then(|| u32::try_from(x.chars().count()).unwrap_or(u32::MAX))
    };
    // best[i][j]: the heaviest common subsequence of a[i..] and b[j..].
    let mut best = vec![0u32; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let skip = best[at(i + 1, j)].max(best[at(i, j + 1)]);
            best[at(i, j)] = pair(i, j).map_or(skip, |w| skip.max(best[at(i + 1, j + 1)] + w));
        }
    }
    let mut matched = vec![false; m];
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if pair(i, j).is_some_and(|w| best[at(i, j)] == best[at(i + 1, j + 1)] + w) {
            matched[j] = true;
            i += 1;
            j += 1;
        } else if best[at(i + 1, j)] >= best[at(i, j + 1)] {
            i += 1;
        } else {
            j += 1;
        }
    }
    matched
}

/// The tokens of a line for the comparison, white space left out: words
/// (letters, digits, `_`, `$`), string literals, and any other character on
/// its own.
fn tokens(line: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut chars = line.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        let mut end = start + c.len_utf8();
        if c.is_alphanumeric() || c == '_' || c == '$' {
            while let Some(&(i, d)) = chars.peek() {
                if !(d.is_alphanumeric() || d == '_' || d == '$') {
                    break;
                }
                end = i + d.len_utf8();
                chars.next();
            }
        } else if c == '"' || c == '\'' {
            let mut escaped = false;
            for (i, d) in chars.by_ref() {
                end = i + d.len_utf8();
                if escaped {
                    escaped = false;
                } else if d == '\\' {
                    escaped = true;
                } else if d == c {
                    break;
                }
            }
        }
        out.push(start..end);
    }
    out
}

/// The byte ranges of `line` that call the runtime class
/// (`jazari.as3.Runtime.listen` …), with the method's name.
fn runtime_calls(line: &str) -> Vec<(Range<usize>, &str)> {
    let prefix = format!("{RUNTIME_CLASS}.");
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(found) = line[from..].find(&prefix) {
        let start = from + found;
        let name_start = start + prefix.len();
        let name_len = line[name_start..]
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(line.len() - name_start);
        let end = name_start + name_len;
        out.push((start..end, &line[name_start..end]));
        from = end.max(start + 1);
    }
    out
}

/// The text of a line as drawn (tabs expanded) and, for each byte of the
/// line, the byte of the drawn text it starts at.
fn display(line: &str) -> (String, Vec<usize>) {
    let mut text = String::with_capacity(line.len());
    let mut map = Vec::with_capacity(line.len() + 1);
    for c in line.chars() {
        for _ in 0..c.len_utf8() {
            map.push(text.len());
        }
        if c == '\t' {
            text.push_str(&" ".repeat(TAB));
        } else {
            text.push(c);
        }
    }
    map.push(text.len());
    (text, map)
}

/// Characters a line takes when drawn.
fn display_len(line: &str) -> usize {
    line.chars().map(|c| if c == '\t' { TAB } else { 1 }).sum()
}

/// The rectangle of a text column: the whole width after the gutter, or
/// the left or right half of it side by side.
fn column_rect(row: Rect, gutter: f32, side: bool, right: bool) -> Rect {
    let left = row.left() + gutter;
    if !side {
        return Rect::from_min_max(pos2(left, row.top()), row.max);
    }
    let half = ((row.right() - left) / 2.0).max(0.0);
    let start = if right { left + half + 8.0 } else { left };
    Rect::from_min_max(
        pos2(start, row.top()),
        pos2((start + half - 8.0).max(start), row.bottom()),
    )
}

fn paint_number(ui: &Ui, style: &Style, rect: Rect, number: u32, digits: usize) {
    ui.painter().text(
        pos2(
            rect.left() + digits as f32 * style.char_width,
            rect.center().y,
        ),
        egui::Align2::RIGHT_CENTER,
        number.to_string(),
        style.mono.clone(),
        style.weak,
    );
}

/// The status mark after the line number, with its meaning on hover; a
/// click on a mark of a line with diagnostics points at the first one.
fn paint_status(
    ui: &mut Ui,
    style: &Style,
    rect: Rect,
    digits: usize,
    status: LineStatus,
    t: &Translation,
    marks: &[Mark],
) -> Option<FocusOutput> {
    let size = rect.height();
    let cell = Rect::from_min_size(
        pos2(
            rect.left() + digits as f32 * style.char_width + 6.0,
            rect.top(),
        ),
        Vec2::splat(size),
    );
    let c = cell.center();
    let r = size * 0.22;
    let painter = ui.painter();
    let hover = match status {
        LineStatus::Verbatim => return None,
        LineStatus::Rewritten => {
            painter.circle_filled(c, (size * 0.08).max(1.5), style.weak);
            tr!("actions.mark_rewritten")
        }
        LineStatus::Approximated => {
            painter.add(Shape::convex_polygon(
                vec![
                    pos2(c.x, c.y - r),
                    pos2(c.x + r, c.y + r * 0.8),
                    pos2(c.x - r, c.y + r * 0.8),
                ],
                style.warn,
                Stroke::NONE,
            ));
            tr!("actions.mark_approximated")
        }
        LineStatus::Untranslated => {
            let stroke = Stroke::new(2.0, style.error);
            painter.line_segment([c + vec2(-r, -r), c + vec2(r, r)], stroke);
            painter.line_segment([c + vec2(-r, r), c + vec2(r, -r)], stroke);
            tr!("actions.mark_untranslated")
        }
    };
    let id = ui.id().with(("as3-status", rect.top().to_bits()));
    let target = marks
        .iter()
        .rev()
        .find_map(|m| t.diagnostics.get(m.diagnostic));
    let sense = if target.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let mut response = ui.interact(cell, id, sense).on_hover_text(hover);
    if target.is_some() {
        response = response.on_hover_cursor(CursorIcon::PointingHand);
    }
    if response.clicked() {
        return target.map(|d| FocusOutput::of(t, d));
    }
    None
}

/// A line to draw in a column.
struct Line<'a> {
    text: &'a str,
    /// Diagnostics to underline (AS3 text only).
    marks: &'a [Mark],
    /// Byte ranges to tint (generated text only).
    tints: &'a [Range<usize>],
    /// Drawn instead of the text (an untranslated line, generated view).
    placeholder: Option<&'a str>,
}

/// Draws a line in `column`; with `t`, underlines its diagnostics (hover
/// shows them, a click returns one), and in generated text explains
/// runtime calls on hover.
fn paint_line(
    ui: &mut Ui,
    shaped: &mut ShapedText,
    style: &Style,
    column: Rect,
    line: &Line<'_>,
    t: Option<&Translation>,
) -> Option<FocusOutput> {
    let painter = ui.painter_at(column);
    if let Some(placeholder) = line.placeholder {
        painter.text(
            pos2(column.left(), column.center().y),
            egui::Align2::LEFT_CENTER,
            placeholder,
            style.mono.clone(),
            style.error.gamma_multiply(0.8),
        );
        return None;
    }
    // Where each byte range of the line is drawn, horizontally.
    let mut spans: Vec<(Range<usize>, f32, f32)> = Vec::new();
    let ranges = line
        .marks
        .iter()
        .map(|m| m.range.clone())
        .chain(runtime_calls(line.text).into_iter().map(|(r, _)| r));
    if needs_shaping(line.text) {
        // Code reads left to right: a leading LRM keeps the line's base
        // direction LTR, whatever its first letter. Marks cover the line.
        let text = format!("\u{200E}{}", line.text.replace('\t', &" ".repeat(TAB)));
        let ctx = ui.ctx().clone();
        let baseline = column.center().y + style.mono.size * BASELINE_BELOW_CENTER;
        let width = shaped.paint(
            &ctx,
            &painter,
            column.left(),
            baseline,
            &text,
            style.mono.size,
            style.text,
        );
        for r in ranges {
            spans.push((
                r,
                column.left(),
                column.left() + width.max(style.char_width),
            ));
        }
    } else {
        let (text, map) = display(line.text);
        let galley = painter.layout_job(layout(&text, &map, line.tints, style));
        let origin = pos2(column.left(), column.center().y - galley.size().y / 2.0);
        let x_of = |byte: usize| {
            let shown = map.get(byte).copied().unwrap_or(text.len());
            let chars = text[..shown].chars().count();
            origin.x + galley.pos_from_cursor(CCursor::new(chars)).min.x
        };
        for r in ranges {
            let (from, to) = (x_of(r.start), x_of(r.end));
            // An empty range (an error at the end of a line) still gets a
            // character's width.
            spans.push((r, from, to.max(from + style.char_width)));
        }
        painter.galley(origin, galley, style.text);
    }

    let mut focus = None;
    let mut spans = spans.into_iter();
    // Underlines with their hover text and click.
    if let Some(t) = t {
        for (k, mark) in line.marks.iter().enumerate() {
            let Some((_, from, to)) = spans.next() else {
                break;
            };
            let Some(d) = t.diagnostics.get(mark.diagnostic) else {
                continue;
            };
            let color = style.severity(mark.severity);
            squiggle(&painter, from, to, column.bottom() - 2.5, color);
            let rect = Rect::from_min_max(pos2(from, column.top()), pos2(to, column.bottom()));
            let id = ui.id().with(("as3-mark", column.top().to_bits(), k));
            let response = ui
                .interact(rect.intersect(column), id, Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_ui(|ui| {
                    ui.label(RichText::new(d.full_message()).color(color));
                    ui.label(RichText::new(d.code.as_str()).monospace().weak());
                });
            if response.clicked() {
                focus = Some(FocusOutput::of(t, d));
            }
        }
    } else {
        for _ in line.marks {
            spans.next();
        }
    }
    // Runtime calls.
    for ((_, from, to), (_, method)) in spans.zip(runtime_calls(line.text)) {
        let rect = Rect::from_min_max(pos2(from, column.top()), pos2(to, column.bottom()));
        let id = ui
            .id()
            .with(("as3-runtime", column.top().to_bits(), from.to_bits()));
        let hover = match method {
            "listen" | "unlisten" => tr!("actions.runtime_listen_hover"),
            _ => tr!("actions.runtime_hover"),
        };
        ui.interact(rect.intersect(column), id, Sense::hover())
            .on_hover_text(hover);
    }
    focus
}

/// The layout of a drawn line with its tinted ranges (bytes of the line).
fn layout(text: &str, map: &[usize], tints: &[Range<usize>], style: &Style) -> LayoutJob {
    let plain = TextFormat::simple(style.mono.clone(), style.text);
    let tinted = TextFormat {
        background: style.tint,
        ..plain.clone()
    };
    let mut job = LayoutJob::default();
    let mut at = 0;
    for r in tints {
        let start = map.get(r.start).copied().unwrap_or(text.len()).max(at);
        let end = map.get(r.end).copied().unwrap_or(text.len()).max(start);
        if start > at {
            job.append(&text[at..start], 0.0, plain.clone());
        }
        if end > start {
            job.append(&text[start..end], 0.0, tinted.clone());
        }
        at = end;
    }
    if at < text.len() || job.sections.is_empty() {
        job.append(&text[at..], 0.0, plain);
    }
    job
}

/// A wavy underline from `x0` to `x1` at `y`.
fn squiggle(painter: &Painter, x0: f32, x1: f32, y: f32, color: Color32) {
    let step = 2.0;
    let mut points = Vec::new();
    let mut x = x0;
    let mut up = true;
    while x < x1 {
        points.push(pos2(x, if up { y - 1.2 } else { y + 1.2 }));
        x += step;
        up = !up;
    }
    points.push(pos2(x1, if up { y - 1.2 } else { y + 1.2 }));
    painter.add(Shape::line(points, Stroke::new(1.2, color)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use jazari_as3::Span;

    #[test]
    fn lines_split_as_the_compiler_counts_them() {
        assert_eq!(
            split_lines("a\r\nb\rc\n"),
            [(0, "a"), (3, "b"), (5, "c"), (7, "")]
        );
        assert_eq!(split_lines(""), [(0, "")]);
    }

    fn translation(as3: &str, as2: &str, diagnostics: Vec<As3Diagnostic>) -> Translation {
        let lines = split_lines(as3).len();
        Translation {
            timeline: jazari_as3::timeline::TimelineRef::Root,
            scene: Some(0),
            layer: 0,
            keyframe: 0,
            origin: Origin {
                timeline: Some("Scene 1".into()),
                layer: Some("actions".into()),
                frame: Some(0),
                ..Origin::default()
            },
            as3: as3.into(),
            as2: as2.into(),
            line_map: (1..=lines as u32).collect(),
            lines: vec![LineStatus::Verbatim; lines],
            published: !diagnostics.iter().any(|d| d.severity == Severity::Error),
            diagnostics,
        }
    }

    #[test]
    fn marks_cut_spans_at_line_ends_and_skip_whole_script_notes() {
        let as3 = "a = b;\nfoo(\n  1);\n";
        let t = translation(
            as3,
            as3,
            vec![
                As3Diagnostic::warning(Code::ApproxEvent, Span::new(0, 1), "w"),
                // `foo(\n  1)`: two lines.
                As3Diagnostic::error(Code::Unsupported, Span::new(7, 16), "e"),
                // An empty span marks one character.
                As3Diagnostic::error(Code::Syntax, Span::new(4, 4), "s"),
                As3Diagnostic::error(Code::Internal, Span::new(0, 0), "whole"),
            ],
        );
        let lines = split_lines(as3);
        let marks = line_marks(&t, &lines);
        let shape: Vec<Vec<(Range<usize>, usize)>> = marks
            .iter()
            .map(|l| l.iter().map(|m| (m.range.clone(), m.diagnostic)).collect())
            .collect();
        assert_eq!(
            shape,
            vec![
                vec![(0..1, 0), (4..5, 2)],
                vec![(0..4, 1)],
                vec![(0..4, 1)],
                vec![]
            ]
        );
    }

    #[test]
    fn rewritten_tokens_are_the_ones_the_translation_wrote() {
        let as3 = "btn.addEventListener(MouseEvent.CLICK, go);";
        let as2 = "jazari.as3.Runtime.listen(this, btn, \"click\", go, \"go\");";
        let ranges: Vec<&str> = rewritten_ranges(as3, as2)
            .into_iter()
            .map(|r| &as2[r])
            .collect();
        // Kept: `btn`, `go` and the punctuation around them.
        assert!(ranges.iter().all(|r| !r.contains("btn")), "{ranges:?}");
        assert!(ranges.iter().all(|r| !r.contains("go,")), "{ranges:?}");
        assert!(ranges.iter().any(|r| r.contains("\"go\"")), "{ranges:?}");
        assert!(
            ranges.iter().any(|r| r.starts_with("jazari.as3.Runtime")),
            "{ranges:?}"
        );
        // A removed type changes nothing that is drawn.
        assert!(rewritten_ranges("var n:int = 1;", "var n = 1;").is_empty());
        // Strings are one token, and white space joins neighbours.
        assert_eq!(
            rewritten_ranges("trace(a, b);", "trace(a + \" \" + b);")
                .into_iter()
                .map(|r| &"trace(a + \" \" + b);"[r])
                .collect::<Vec<_>>(),
            ["+ \" \" +"]
        );
        assert!(rewritten_ranges("x", "").is_empty());
    }

    #[test]
    fn runtime_calls_are_found_with_their_method() {
        let line = "jazari.as3.Runtime.listen(this, a, \"click\", f, \"f\"); \
                    jazari.as3.Runtime.buttonMode(a, true);";
        let calls: Vec<(&str, &str)> = runtime_calls(line)
            .into_iter()
            .map(|(r, m)| (&line[r], m))
            .collect();
        assert_eq!(
            calls,
            [
                ("jazari.as3.Runtime.listen", "listen"),
                ("jazari.as3.Runtime.buttonMode", "buttonMode")
            ]
        );
        assert!(runtime_calls("stop();").is_empty());
    }

    #[test]
    fn tabs_are_expanded_and_bytes_map_to_drawn_text() {
        let (text, map) = display("\tاب;");
        assert_eq!(text, "    اب;");
        // The tab's byte, then two bytes per Arabic letter, then `;` and
        // the end.
        assert_eq!(map, [0, 4, 4, 6, 6, 8, 9]);
        assert_eq!(display_len("\ta"), 5);
    }

    #[test]
    fn placeholders_keep_the_indentation_and_name_the_codes() {
        let as3 = "  var t = getTimer();";
        let t = translation(
            as3,
            as3,
            vec![As3Diagnostic::error(
                Code::Unsupported,
                Span::new(10, 18),
                "e",
            )],
        );
        let marks = line_marks(&t, &split_lines(as3));
        let text = placeholder(&t, &marks[0], as3);
        assert!(text.starts_with("  //"), "{text}");
        assert!(text.contains("as3-unsupported"), "{text}");
    }

    #[test]
    fn instance_scripts_follow_the_frame_script_with_a_note() {
        let span = Frame {
            index: 2,
            duration: 3,
            ..Frame::default()
        };
        let as3 = "stop();";
        let t = translation(as3, as3, Vec::new());
        let instances = vec![("btn".to_owned(), "on (release) {\r}".to_owned())];
        let code = Content {
            key: egui::Id::new("test"),
            span: &span,
            frame: 3,
            script: Some(as3),
            translation: Some(&t),
            instances: &instances,
            view: CodeView::SideBySide,
            highlight: None,
        };
        let r = rows(&code, &split_lines(as3));
        assert!(
            matches!(&r[0], Row::Heading { note: None, .. }),
            "keyframe heading"
        );
        assert_eq!(r[1], Row::Script(0));
        assert!(matches!(&r[2], Row::Heading { note: Some(_), .. }));
        assert_eq!(
            &r[3..],
            [
                Row::Plain {
                    number: 1,
                    text: "on (release) {"
                },
                Row::Plain {
                    number: 2,
                    text: "}"
                }
            ]
        );
        // Without a translation the frame script is shown as written.
        let code = Content {
            translation: None,
            instances: &[],
            ..code
        };
        assert_eq!(
            rows(&code, &split_lines(as3))[1],
            Row::Plain {
                number: 1,
                text: "stop();"
            }
        );
    }
}
