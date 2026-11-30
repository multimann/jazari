//! The Tools panel, after Flash 8's: the tools, the view tools, the stroke
//! and fill colours, and the stroke height.

use eframe::egui::{self, Color32, RichText, Sense, Ui, vec2};
use jazari_xfl::model::{MAX_STROKE_WEIGHT, Rgba};

use crate::editing::Tool;
use crate::icons::{self, Icon};
use crate::workspace::Workspace;

/// Side of a tool button, in points.
const BUTTON: f32 = 24.0;

/// Which colour the No Color button clears: the one chosen last, as in
/// Flash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Active {
    Stroke,
    #[default]
    Fill,
}

/// Draws the panel.
pub fn show(ui: &mut Ui, ws: &mut Workspace) {
    egui::ScrollArea::vertical()
        .id_salt("tools-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
            heading(ui, tr!("tools.tools"));
            ui.horizontal_wrapped(|ui| {
                for tool in Tool::ALL
                    .into_iter()
                    .filter(|t| t.draws() || *t == Tool::Selection)
                {
                    tool_button(ui, ws, tool);
                }
            });
            heading(ui, tr!("tools.view"));
            ui.horizontal_wrapped(|ui| {
                tool_button(ui, ws, Tool::Hand);
                tool_button(ui, ws, Tool::Zoom);
            });
            heading(ui, tr!("tools.colors"));
            colors(ui, ws);
            heading(ui, tr!("tools.options"));
            let weight = &mut ws.editor.style.weight;
            ui.label(RichText::new(tr!("tools.stroke_height")).small());
            ui.add(
                egui::DragValue::new(weight)
                    .range(0.1..=MAX_STROKE_WEIGHT)
                    .speed(0.1)
                    .max_decimals(2),
            )
            .on_hover_text(tr!("tools.stroke_height"));
        });
}

fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).small().weak());
}

/// A square button with an icon, drawn selected when `on`.
fn icon_button(ui: &mut Ui, icon: Icon, on: bool) -> egui::Response {
    let response = ui.add(
        egui::Button::new("")
            .min_size(vec2(BUTTON, BUTTON))
            .selected(on),
    );
    let fg = if on {
        ui.visuals().selection.stroke.color
    } else {
        ui.visuals().text_color()
    };
    icons::paint(ui.painter(), response.rect.shrink(3.0), icon, fg);
    response
}

fn tool_button(ui: &mut Ui, ws: &mut Workspace, tool: Tool) {
    let on = ws.editor.tool == tool;
    if icon_button(ui, tool.icon(), on)
        .on_hover_text(tool.label())
        .clicked()
    {
        ws.editor.tool = tool;
        ws.editor.gesture = None;
    }
}

/// The stroke and fill swatches, then Black and White, No Color and Swap.
fn colors(ui: &mut Ui, ws: &mut Workspace) {
    let id = ui.make_persistent_id("tools-active-color");
    let mut active: Active = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let style = &mut ws.editor.style;
    let rows = [
        (Active::Stroke, Icon::ToolPencil, tr!("tools.stroke")),
        (Active::Fill, Icon::Bucket, tr!("tools.fill")),
    ];
    for (which, icon, name) in rows {
        let color = match which {
            Active::Stroke => &mut style.stroke,
            Active::Fill => &mut style.fill,
        };
        if swatch(ui, icon, name, color, active == which) {
            active = which;
        }
    }
    ui.horizontal_wrapped(|ui| {
        if bw_button(ui)
            .on_hover_text(tr!("tools.black_white"))
            .clicked()
        {
            style.stroke = Some(Rgba::BLACK);
            style.fill = Some(Rgba::WHITE);
        }
        let target = match active {
            Active::Stroke => &mut style.stroke,
            Active::Fill => &mut style.fill,
        };
        if icon_button(ui, Icon::NoColor, target.is_none())
            .on_hover_text(tr!("tools.no_color"))
            .clicked()
        {
            *target = None;
        }
        if icon_button(ui, Icon::Swap, false)
            .on_hover_text(tr!("tools.swap"))
            .clicked()
        {
            std::mem::swap(&mut style.stroke, &mut style.fill);
        }
    });
    ui.data_mut(|d| d.insert_temp(id, active));
}

/// The Black and White button: a small black square over a white one.
fn bw_button(ui: &mut Ui) -> egui::Response {
    let response = ui.add(egui::Button::new("").min_size(vec2(BUTTON, BUTTON)));
    let r = response.rect.shrink(5.0);
    let painter = ui.painter();
    let stroke = egui::Stroke::new(1.0, ui.visuals().text_color());
    let back = egui::Rect::from_min_size(r.center(), r.size() * 0.5);
    let front = egui::Rect::from_min_size(r.min, r.size() * 0.55);
    painter.rect_filled(back, 0.0, Color32::WHITE);
    painter.rect_stroke(back, 0.0, stroke, egui::StrokeKind::Inside);
    painter.rect_filled(front, 0.0, Color32::BLACK);
    response
}

/// One colour: its icon (highlighted when No Color would clear it) and a
/// swatch that opens a colour picker, struck through when there is no
/// colour. Returns whether the swatch was clicked.
fn swatch(ui: &mut Ui, icon: Icon, name: &str, color: &mut Option<Rgba>, active: bool) -> bool {
    ui.horizontal(|ui| {
        let (rect, response) = ui.allocate_exact_size(vec2(16.0, BUTTON), Sense::click());
        let fg = if active {
            ui.visuals().selection.stroke.color
        } else {
            ui.visuals().text_color()
        };
        icons::paint(ui.painter(), rect, icon, fg);
        let icon_clicked = response.on_hover_text(name).clicked();
        let mut c32 = color.map_or(Color32::WHITE, |c| {
            Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
        });
        let picked = egui::color_picker::color_edit_button_srgba(
            ui,
            &mut c32,
            egui::color_picker::Alpha::OnlyBlend,
        )
        .on_hover_text(name);
        if color.is_none() {
            icons::paint(ui.painter(), picked.rect, Icon::NoColor, Color32::GRAY);
        }
        if picked.changed() {
            let [r, g, b, a] = c32.to_srgba_unmultiplied();
            *color = Some(Rgba::new(r, g, b, a));
        }
        icon_clicked || picked.clicked() || picked.changed()
    })
    .inner
}
