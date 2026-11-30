//! The Stage panel: the stage build in a player, letterboxed on a
//! pasteboard, with zoom. The player never plays by itself: the timeline
//! moves it with `goto_and_stop`.

use eframe::egui::{self, Color32, CornerRadius, Rect, RichText, ScrollArea, Ui, Vec2, pos2, vec2};
use eframe::egui_wgpu;

use crate::doc::TimelineRef;
use crate::editing::Tool;
use crate::editing::overlay::{self, StageXf};
use crate::panels::{busy, centered_message, notice};
use crate::workspace::{StageStatus, Workspace, Zoom};

/// Largest texture side the stage renders at; larger zooms are scaled up.
const MAX_TEXTURE: f32 = 4096.0;
/// The same with the software renderer, where every stage build renders
/// the whole texture on the CPU: 2048 px keeps an edit at 1600 % to about a
/// quarter of the time 4096 px takes, scaled up 2× at most beyond that.
const MAX_TEXTURE_CPU: f32 = 2048.0;
/// Zoom presets of the toolbar.
const PRESETS: [f32; 7] = [0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0];

/// Draws the panel.
pub fn show(ui: &mut Ui, ws: &mut Workspace, rs: Option<&egui_wgpu::RenderState>) {
    toolbar(ui, ws);
    ui.separator();
    match ws.stage.status.clone() {
        StageStatus::Empty => centered_message(
            ui,
            tr!("stage.no_document"),
            Some(tr!("stage.no_document_hint")),
        ),
        StageStatus::Building => busy(ui, tr!("stage.building")),
        StageStatus::Failed(reason) => {
            ui.add_space(8.0);
            notice(ui, tr!("stage.unavailable"), &reason, true);
            ui.add_space(6.0);
            ui.label(RichText::new(tr!("stage.unavailable_hint")).weak());
        }
        StageStatus::Ready => player_view(ui, ws, rs),
    }
}

fn toolbar(ui: &mut Ui, ws: &mut Workspace) {
    ui.horizontal(|ui| {
        ui.label(tr!("stage.zoom"));
        let current = match ws.stage.zoom {
            Zoom::Fit => tr!("stage.zoom_fit").to_owned(),
            Zoom::Scale(s) => format!("{:.0}%", s * 100.0),
        };
        egui::ComboBox::from_id_salt("stage-zoom")
            .selected_text(current)
            .width(80.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut ws.stage.zoom, Zoom::Fit, tr!("stage.zoom_fit"));
                for p in PRESETS {
                    ui.selectable_value(
                        &mut ws.stage.zoom,
                        Zoom::Scale(p),
                        format!("{:.0}%", p * 100.0),
                    );
                }
            });
        if ws.doc.is_some() {
            ui.separator();
            let (w, h) = ws.stage_size();
            ui.label(RichText::new(tr!("stage.size", width = w, height = h)).weak());
            if let TimelineRef::Symbol(_) = ws.view {
                ui.separator();
                ui.label(RichText::new(tr!("stage.symbol_note")).weak())
                    .on_hover_text(tr!("stage.symbol_note_hover"));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button(tr!("stage.rebuild"))
                    .on_hover_text(tr!("stage.rebuild_hover"))
                    .clicked()
                {
                    ws.rebuild_stage();
                }
                if let Some(player) = ws.stage.player.as_mut()
                    && player.is_halted()
                    && ui.button(tr!("player.restart")).clicked()
                    && player.restart().is_ok()
                {
                    ws.sync_stage();
                }
            });
        }
    });
}

fn player_view(ui: &mut Ui, ws: &mut Workspace, rs: Option<&egui_wgpu::RenderState>) {
    let Some(rs) = rs else {
        centered_message(ui, tr!("render.no_wgpu"), None);
        return;
    };
    let (sw, sh) = ws.stage_size();
    let avail = ui.available_size();
    let fit = ((avail.x - 24.0) / sw).min((avail.y - 24.0) / sh).max(0.01);
    let scale = match ws.stage.zoom {
        Zoom::Fit => fit,
        Zoom::Scale(s) => s,
    };
    let size = vec2(sw * scale, sh * scale);
    let ppp = ui.ctx().pixels_per_point();
    let mut px = size * ppp;
    let max = if ws.render.active == jazari_preview::RenderMode::Cpu {
        MAX_TEXTURE_CPU
    } else {
        MAX_TEXTURE
    };
    let over = (px.x / max).max(px.y / max);
    if over > 1.0 {
        px /= over;
    }
    let Some(player) = ws.stage.player.as_mut() else {
        return;
    };
    player.resize(
        px.x.round().max(1.0) as u32,
        px.y.round().max(1.0) as u32,
        ppp,
    );
    player.render();
    let texture = player.egui_texture(rs);
    if let Some(after) = player.repaint_after() {
        ui.ctx().request_repaint_after(after);
    }

    // Dragging the stage draws; only the Hand tool scrolls by dragging.
    let drag = if ws.editor.tool == Tool::Hand {
        egui::scroll_area::DragScroll::Always
    } else {
        egui::scroll_area::DragScroll::Never
    };
    let total = vec2(size.x.max(avail.x), size.y.max(avail.y));
    let mut area = ScrollArea::both()
        .id_salt("stage-scroll")
        .auto_shrink([false, false])
        .scroll_source(egui::scroll_area::ScrollSource {
            drag,
            ..egui::scroll_area::ScrollSource::ALL
        });
    // After a zoom by click or wheel, scroll so that the stage point is
    // back under the pointer. The stage is centred in content of size
    // `total`; the scroll view starts where the area is laid out.
    if let Some((p, at)) = ws.stage.zoom_anchor.take() {
        let view = ui.available_rect_before_wrap();
        let stage_min = (total - size) / 2.0;
        let point = stage_min + vec2(p.x as f32, p.y as f32) * scale;
        let room = (total - view.size()).max(Vec2::ZERO);
        let offset = (point - (at - view.min)).clamp(Vec2::ZERO, room);
        area = area.scroll_offset(offset);
    }
    let output = area.show(ui, |ui| {
        let sense = overlay::sense(ws.editor.tool);
        let (rect, response) = ui.allocate_exact_size(total, sense);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, CornerRadius::ZERO, pasteboard(ui));
        let stage = Rect::from_center_size(rect.center(), size);
        painter.rect_filled(
            stage.translate(vec2(3.0, 3.0)),
            CornerRadius::ZERO,
            Color32::from_black_alpha(90),
        );
        painter.image(
            texture,
            stage,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        // The next stage player is made at this size (see `view_px`).
        ws.stage.view_px = Some((px.x.round().max(1.0) as u32, px.y.round().max(1.0) as u32));
        let xf = StageXf {
            origin: stage.min,
            scale,
        };
        overlay::interact(ui, ws, &response, &painter, xf);
        (response, xf)
    });

    // Ctrl + wheel (or a pinch) zooms around the pointer.
    let (response, xf) = output.inner;
    if response.hovered() {
        let zoom = ui.input(|i| i.zoom_delta());
        if (zoom - 1.0).abs() > f32::EPSILON {
            ws.stage.zoom = Zoom::Scale((scale * zoom).clamp(0.05, 16.0));
            if let Some(at) = response.hover_pos() {
                ws.stage.zoom_anchor = Some((xf.to_doc(at), at));
            }
        }
    }
}

/// The pasteboard around the stage.
fn pasteboard(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_gray(48)
    } else {
        Color32::from_gray(200)
    }
}
