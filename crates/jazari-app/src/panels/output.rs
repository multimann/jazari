//! The Output panel: movie traces, player messages, the import report and
//! compiler and publish diagnostics. An entry with a location selects it
//! when clicked (timeline, layer, frame and, for scripts, the line).
//! Messages that differ only in where they occur are shown as one group row
//! with a count; clicking it lists the places. Another panel can point at
//! an entry ([`Workspace::output_focus`]): its row is highlighted and
//! scrolled into view once.

use eframe::egui::{self, Color32, CornerRadius, RichText, ScrollArea, Sense, Ui, Vec2, pos2};

use crate::doc::DocLocation;
use crate::output::{Entry, Level, Row, Source, focused_row, rows};
use crate::shaped::{BASELINE_BELOW_CENTER, needs_shaping};
use crate::workspace::Workspace;

/// egui memory key of the focused entry last scrolled into view.
const SCROLLED_TO: &str = "jazari-output-scrolled-to";

/// Draws the panel.
pub fn show(ui: &mut Ui, ws: &mut Workspace) {
    toolbar(ui, ws);
    ui.separator();
    let filter = ws.output_filter;
    let visible: Vec<usize> = ws
        .output
        .iter()
        .enumerate()
        .filter(|(_, e)| filter.accepts(e))
        .map(|(i, _)| i)
        .collect();
    if visible.is_empty() {
        ui.label(RichText::new(tr!("output.empty")).weak());
        return;
    }
    let font_size = egui::TextStyle::Monospace.resolve(ui.style()).size;
    let row_height = ui
        .text_style_height(&egui::TextStyle::Body)
        .max(font_size * 1.4)
        + 2.0;
    let ctx = ui.ctx().clone();
    let rows = rows(&ws.output, &visible, filter.grouped, |e| {
        is_expanded(&ctx, group_id(e))
    });
    let mut clicked: Option<(DocLocation, String)> = None;
    let mut toggled: Option<egui::Id> = None;
    let focus = ws.output_focus.clone();
    let focus_row = focus
        .as_deref()
        .and_then(|f| focused_row(&ws.output, &rows, f));
    let mut area = ScrollArea::vertical();
    // Scroll a newly focused entry into view, once.
    let scroll_id = egui::Id::new(SCROLLED_TO);
    if let (Some(text), Some(index)) = (&focus, focus_row)
        && ctx.data(|d| d.get_temp::<String>(scroll_id)).as_ref() != Some(text)
    {
        let spacing = ui.spacing().item_spacing.y;
        let target = index as f32 * (row_height + spacing);
        area = area.vertical_scroll_offset((target - ui.available_height() / 2.0).max(0.0));
        ctx.data_mut(|d| d.insert_temp(scroll_id, text.clone()));
    }
    let focus_color = ui.visuals().selection.bg_fill.gamma_multiply(0.5);
    let Workspace { output, shaped, .. } = ws;
    area.id_salt("output-list")
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show_rows(ui, row_height, rows.len(), |ui, range| {
            let first = range.start;
            for (n, row) in rows[range].iter().enumerate() {
                let (i, group, indent) = match row {
                    Row::Entry(i) => (*i, None, 0.0),
                    Row::Group(members) => (members[0], Some(members.len()), 0.0),
                    Row::Member(i) => (*i, None, 18.0),
                };
                let Some(entry) = output.get(i) else {
                    continue;
                };
                let width = ui.available_width();
                let clickable = group.is_some() || entry.location.is_some();
                let sense = if clickable {
                    Sense::click()
                } else {
                    Sense::hover()
                };
                let (rect, response) = ui.allocate_exact_size(Vec2::new(width, row_height), sense);
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                let visuals = ui.visuals();
                if focus_row == Some(first + n) {
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(2), focus_color);
                }
                if response.hovered() && clickable {
                    ui.painter().rect_filled(
                        rect,
                        CornerRadius::same(2),
                        visuals.widgets.hovered.weak_bg_fill,
                    );
                }
                let painter = ui.painter_at(rect);
                let (badge, color) = badge(entry, visuals);
                let mono = egui::FontId::monospace(font_size * 0.9);
                let left = rect.left() + 2.0 + indent;
                let badge_rect = painter.text(
                    pos2(left, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    badge,
                    mono,
                    color,
                );
                let mut x = left + badge_rect.width().max(74.0) + 6.0;
                let text_color = match entry.level {
                    Level::Error => Color32::from_rgb(235, 100, 90),
                    Level::Warning => visuals.warn_fg_color,
                    Level::Trace => visuals.strong_text_color(),
                    Level::Info => visuals.text_color(),
                };
                if group.is_some() {
                    let open = is_expanded(&ctx, group_id(entry));
                    let center = pos2(x + 5.0, rect.center().y);
                    disclosure(
                        &painter,
                        center,
                        font_size * 0.35,
                        open,
                        visuals.text_color(),
                    );
                    x += 14.0;
                }
                // A group shows the message once; its members the whole
                // entry, location included.
                let text = match (group, &entry.summary) {
                    (Some(_), Some(summary)) => summary.as_str(),
                    _ => entry.text.as_str(),
                };
                let first_line = text.lines().next().unwrap_or("");
                let baseline = rect.center().y + font_size * BASELINE_BELOW_CENTER;
                if needs_shaping(first_line) {
                    x += shaped.paint(
                        &ctx, &painter, x, baseline, first_line, font_size, text_color,
                    );
                } else {
                    let r = painter.text(
                        pos2(x, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        first_line,
                        egui::FontId::monospace(font_size),
                        text_color,
                    );
                    x = r.right();
                }
                let note = match group {
                    Some(count) => Some(tr!("output.group_count", count = count)),
                    None if entry.repeats > 1 => Some(tr!("output.repeats", count = entry.repeats)),
                    None => None,
                };
                if let Some(note) = note {
                    painter.text(
                        pos2(x + 8.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        note,
                        egui::FontId::proportional(font_size * 0.9),
                        visuals.weak_text_color(),
                    );
                }
                let response = if clickable {
                    response.on_hover_cursor(egui::CursorIcon::PointingHand)
                } else {
                    response
                };
                let response = if text.contains('\n') || x > rect.right() {
                    response.on_hover_text(text)
                } else {
                    response
                };
                if response.clicked() {
                    if group.is_some() {
                        toggled = Some(group_id(entry));
                    } else if let Some(loc) = &entry.location {
                        clicked = Some((loc.clone(), entry.text.clone()));
                    }
                }
            }
        });
    if let Some(id) = toggled {
        let open = is_expanded(&ctx, id);
        ctx.data_mut(|d| d.insert_temp(id, !open));
    }
    if let Some((loc, text)) = clicked {
        ws.select_location(&loc);
        // The clicked row stays marked, as the selected one.
        ws.output_focus = Some(text.clone());
        ctx.data_mut(|d| d.insert_temp(scroll_id, text));
    }
}

/// The id under which a group's expanded state is kept: its level, source
/// and summary.
fn group_id(entry: &Entry) -> egui::Id {
    egui::Id::new((
        "output-group",
        entry.level,
        entry.source,
        entry.summary.as_deref().unwrap_or(""),
    ))
}

/// A disclosure triangle centred on `c`: pointing down when `open`, to the
/// side otherwise.
fn disclosure(painter: &egui::Painter, c: egui::Pos2, r: f32, open: bool, color: Color32) {
    let points = if open {
        vec![
            pos2(c.x - r, c.y - r * 0.6),
            pos2(c.x + r, c.y - r * 0.6),
            pos2(c.x, c.y + r * 0.8),
        ]
    } else {
        vec![
            pos2(c.x - r * 0.6, c.y - r),
            pos2(c.x + r * 0.8, c.y),
            pos2(c.x - r * 0.6, c.y + r),
        ]
    };
    painter.add(egui::Shape::convex_polygon(
        points,
        color,
        egui::Stroke::NONE,
    ));
}

fn is_expanded(ctx: &egui::Context, id: egui::Id) -> bool {
    ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false)
}

fn toolbar(ui: &mut Ui, ws: &mut Workspace) {
    // Wrapped, so that a narrow panel moves Clear to a second row instead
    // of drawing it over the filters.
    ui.horizontal_wrapped(|ui| {
        let f = &mut ws.output_filter;
        let o = &ws.output;
        ui.checkbox(
            &mut f.traces,
            tr!("output.filter_traces", count = o.count(Level::Trace)),
        );
        ui.checkbox(
            &mut f.info,
            tr!("output.filter_info", count = o.count(Level::Info)),
        );
        ui.checkbox(
            &mut f.warnings,
            tr!("output.filter_warnings", count = o.count(Level::Warning)),
        );
        ui.checkbox(
            &mut f.errors,
            tr!("output.filter_errors", count = o.count(Level::Error)),
        );
        ui.separator();
        ui.checkbox(&mut f.grouped, tr!("output.group"))
            .on_hover_text(tr!("output.group_hover"));
        let clear = |ui: &mut Ui| ui.button(tr!("output.clear")).clicked();
        // At the end of the row when it fits there (a guess at the
        // button's width), else after the filters.
        let cleared = if ui.available_width() > 72.0 {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), clear)
                .inner
        } else {
            clear(ui)
        };
        if cleared {
            ws.output.clear();
        }
    });
}

/// The tag in front of an entry and its colour.
fn badge(entry: &Entry, visuals: &egui::Visuals) -> (String, Color32) {
    let source = match entry.source {
        Source::App => tr!("output.src_app"),
        Source::Import => tr!("output.src_import"),
        Source::Publish => tr!("output.src_publish"),
        Source::As3 => tr!("output.src_as3"),
        Source::Stage => tr!("output.src_stage"),
        Source::TestMovie => tr!("output.src_movie"),
    };
    let color = match entry.level {
        Level::Trace => Color32::from_rgb(90, 170, 230),
        Level::Info => visuals.weak_text_color(),
        Level::Warning => visuals.warn_fg_color,
        Level::Error => Color32::from_rgb(235, 100, 90),
    };
    (source.to_owned(), color)
}
