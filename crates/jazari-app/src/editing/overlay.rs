//! The stage's editing layer: pointer input for the tools, and what is
//! painted over the stage build with egui's painter (shapes drawn since
//! the shown build, the live preview of a drag, the selection box).

use eframe::egui::{
    self, Color32, CursorIcon, Painter, Pos2, Response, Sense, Shape as EguiShape, Stroke, Ui, pos2,
};
use jazari_xfl::model::{FillStyle, PathCmd, Pt, Rgba, Shape};

use super::tool::{self, Gesture, Mods, Tool};
use crate::workspace::{Workspace, Zoom};

/// Screen pixels of pointer slack for clicks, tiny drags and hit tests.
const SLOP: f64 = 4.0;
/// The pencil adds a point once the pointer has moved this many screen
/// pixels.
const PENCIL_STEP: f32 = 0.5;
/// Segments per quadratic curve when flattening for the painter.
const CURVE_STEPS: usize = 8;
/// Flash 8's selection colour.
const SELECTION: Color32 = Color32::from_rgb(0, 102, 255);

/// Maps stage pixels to screen points and back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageXf {
    /// The stage's top-left corner on screen.
    pub origin: Pos2,
    /// Screen points per stage pixel.
    pub scale: f32,
}

impl StageXf {
    /// A screen position in stage pixels.
    pub fn to_doc(self, p: Pos2) -> Pt {
        let s = f64::from(self.scale.max(1e-6));
        Pt::new(
            f64::from(p.x - self.origin.x) / s,
            f64::from(p.y - self.origin.y) / s,
        )
    }

    /// Stage pixels on screen.
    pub fn to_screen(self, p: Pt) -> Pos2 {
        pos2(
            self.origin.x + (p.x * f64::from(self.scale)) as f32,
            self.origin.y + (p.y * f64::from(self.scale)) as f32,
        )
    }
}

fn color(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

/// Paints `shape` (a drawn object: each edge one convex outline or one
/// open stroke) through its matrix.
pub fn paint_shape(painter: &Painter, xf: StageXf, shape: &Shape) {
    for edge in &shape.edges {
        for points in flatten(shape, &edge.path, xf) {
            let closed = points.len() > 2 && points.first() == points.last();
            let fill = [edge.fill0, edge.fill1]
                .into_iter()
                .find(|&f| f != 0)
                .and_then(|f| shape.fills.get(f as usize - 1));
            if let (true, Some(FillStyle::Solid(c))) = (closed, fill) {
                let mut ring = points.clone();
                ring.pop();
                painter.add(EguiShape::convex_polygon(ring, color(*c), Stroke::NONE));
            }
            let stroke = edge
                .stroke
                .checked_sub(1)
                .and_then(|i| shape.strokes.get(i as usize));
            if let Some(s) = stroke {
                let c = match &s.fill {
                    FillStyle::Solid(c) => color(*c),
                    _ => Color32::BLACK,
                };
                let width = (s.weight as f32 * xf.scale).max(1.0);
                let stroke = Stroke::new(width, c);
                if closed {
                    let mut ring = points;
                    ring.pop();
                    painter.add(EguiShape::closed_line(ring, stroke));
                } else {
                    painter.add(EguiShape::line(points, stroke));
                }
            }
        }
    }
}

/// The subpaths of `path` (twips, in the shape's space) as screen points.
fn flatten(shape: &Shape, path: &[PathCmd], xf: StageXf) -> Vec<Vec<Pos2>> {
    let screen = |p: Pt| {
        let px = shape
            .matrix
            .transform_point(Pt::new(p.x / 20.0, p.y / 20.0));
        xf.to_screen(px)
    };
    let mut out: Vec<Vec<Pos2>> = Vec::new();
    let mut pen = Pt::ORIGIN;
    let mut current: Vec<Pos2> = vec![screen(pen)];
    for cmd in path {
        match *cmd {
            PathCmd::MoveTo(p) => {
                if current.len() > 1 {
                    out.push(std::mem::take(&mut current));
                }
                current = vec![screen(p)];
                pen = p;
            }
            PathCmd::LineTo(p) => {
                current.push(screen(p));
                pen = p;
            }
            PathCmd::QuadTo(c, p) => {
                for i in 1..=CURVE_STEPS {
                    let t = i as f64 / CURVE_STEPS as f64;
                    let u = 1.0 - t;
                    let q = Pt::new(
                        u * u * pen.x + 2.0 * u * t * c.x + t * t * p.x,
                        u * u * pen.y + 2.0 * u * t * c.y + t * t * p.y,
                    );
                    current.push(screen(q));
                }
                pen = p;
            }
        }
    }
    if current.len() > 1 {
        out.push(current);
    }
    out
}

/// What the stage area senses with `tool`. The Selection tool and the
/// drawing tools sense drags only, so that egui starts the drag at the
/// press (with click-and-drag it waits until the pointer has moved 6
/// points, and a short mark would be a click); a tiny drag is a click
/// ([`tool::release`]). The Zoom tool clicks; the Hand tool's drags scroll.
pub fn sense(tool: Tool) -> Sense {
    match tool {
        Tool::Hand => Sense::hover(),
        Tool::Zoom => Sense::click(),
        _ => Sense::drag(),
    }
}

/// Handles the stage's pointer input for the active tool and paints the
/// editing layer. `response` is the stage area's (sensing clicks and
/// drags) and `painter` paints over the stage build.
pub fn interact(ui: &Ui, ws: &mut Workspace, response: &Response, painter: &Painter, xf: StageXf) {
    let tool = ws.editor.tool;
    let tolerance = SLOP / f64::from(xf.scale.max(1e-6));
    let mods = Mods {
        shift: ui.input(|i| i.modifiers.shift),
    };
    match tool {
        Tool::Hand => {
            // The stage's scroll area scrolls by dragging with this tool.
            if response.hovered() {
                let icon = if ui.input(|i| i.pointer.primary_down()) {
                    CursorIcon::Grabbing
                } else {
                    CursorIcon::Grab
                };
                ui.ctx().set_cursor_icon(icon);
            }
        }
        Tool::Zoom => {
            if response.hovered() {
                let out = ui.input(|i| i.modifiers.alt);
                ui.ctx().set_cursor_icon(if out {
                    CursorIcon::ZoomOut
                } else {
                    CursorIcon::ZoomIn
                });
            }
            if response.clicked()
                && let Some(pos) = response.interact_pointer_pos()
            {
                let out = ui.input(|i| i.modifiers.alt);
                let factor = if out { 0.5 } else { 2.0 };
                ws.stage.zoom = Zoom::Scale((xf.scale * factor).clamp(0.05, 16.0));
                // The clicked point stays under the pointer.
                ws.stage.zoom_anchor = Some((xf.to_doc(pos), pos));
            }
        }
        _ => pointer(ui, ws, response, xf, tolerance, mods),
    }
    paint(ws, painter, xf, tolerance);
    if tool.draws() && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
    }
}

/// Presses, drags and releases of the Selection tool and the drawing tools.
fn pointer(
    ui: &Ui,
    ws: &mut Workspace,
    response: &Response,
    xf: StageXf,
    tolerance: f64,
    mods: Mods,
) {
    if response.drag_started()
        && let Some(origin) = ui.input(|i| i.pointer.press_origin())
    {
        press(ws, xf.to_doc(origin), tolerance);
    }
    // The press frame, the frames between and the release frame: each
    // moves the gesture, the release frame up to where the button went up.
    if (response.drag_started() || response.dragged() || response.drag_stopped())
        && let Some(g) = ws.editor.gesture.as_mut()
    {
        // Every pointer position of the frame, not only the last: at a
        // software renderer's frame rate the pencil would cut corners.
        let mut trail = frame_trail(ui);
        if trail.is_empty() {
            trail.extend(response.interact_pointer_pos());
        }
        for pos in trail {
            let last = match g {
                Gesture::Draw { points, .. } => points.last().copied(),
                Gesture::Move { end, .. } => Some(*end),
            };
            let moved = last.is_none_or(|l| xf.to_screen(l).distance(pos) >= PENCIL_STEP);
            if moved || mods.shift {
                tool::drag(g, xf.to_doc(pos), mods);
            }
        }
    }
    if response.drag_stopped()
        && let Some(g) = ws.editor.gesture.take()
    {
        finish(ws, g, mods, tolerance);
    }
    if response.clicked()
        && let Some(pos) = response.interact_pointer_pos()
    {
        press(ws, xf.to_doc(pos), tolerance);
        if let Some(g) = ws.editor.gesture.take() {
            finish(ws, g, mods, tolerance);
        }
    }
}

/// The pointer positions of this frame that belong to a drag: its moves,
/// but none before a press of the primary button in this frame (they
/// precede the drag) and none after its release, whose position ends the
/// list.
fn frame_trail(ui: &Ui) -> Vec<Pos2> {
    ui.input(|i| {
        let mut trail = Vec::new();
        for event in &i.events {
            match event {
                egui::Event::PointerMoved(p) => trail.push(*p),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    ..
                } => {
                    if *pressed {
                        trail.clear();
                    } else {
                        trail.push(*pos);
                        break;
                    }
                }
                _ => {}
            }
        }
        trail
    })
}

/// A press at `p`: hit-tests for the Selection tool; a drawing tool on a
/// layer that cannot be drawn on says why instead of starting.
fn press(ws: &mut Workspace, p: Pt, tolerance: f64) {
    let tool = ws.editor.tool;
    if tool.draws()
        && let Err(refusal) = ws.draw_target()
    {
        ws.refuse(refusal);
        return;
    }
    let hit = if tool == Tool::Selection {
        ws.hit(p, tolerance)
    } else {
        None
    };
    let (gesture, command) = tool::press(tool, p, hit, ws.editor.selection.as_ref());
    if let Some(c) = command {
        ws.apply(c);
    }
    ws.editor.gesture = gesture;
}

fn finish(ws: &mut Workspace, g: Gesture, mods: Mods, tolerance: f64) {
    let style = ws.editor.style;
    if let Some(c) = tool::release(g, mods, &style, tolerance) {
        ws.apply(c);
    }
}

/// Paints the shapes drawn since the shown build, the live gesture and the
/// selection box.
fn paint(ws: &Workspace, painter: &Painter, xf: StageXf, tolerance: f64) {
    // Drawn shapes are clipped to the stage, as the build will show them;
    // the drag preview and the selection are not.
    let (w, h) = ws.stage_size();
    let stage = egui::Rect::from_min_size(xf.origin, egui::vec2(w, h) * xf.scale);
    let on_stage = painter.with_clip_rect(painter.clip_rect().intersect(stage));
    for (_, shape) in &ws.editor.overlay {
        paint_shape(&on_stage, xf, shape);
    }
    let pad = 2.0 / f64::from(xf.scale.max(1e-6));
    let selection_box = |b: jazari_xfl::model::Rect, dx: f64, dy: f64| {
        let b = b.expand(pad);
        egui::Rect::from_min_max(
            xf.to_screen(Pt::new(b.left + dx, b.top + dy)),
            xf.to_screen(Pt::new(b.right + dx, b.bottom + dy)),
        )
    };
    if let Some(s) = ws.visible_selection()
        && let Some(b) = ws.element(&s).and_then(|e| e.bounds())
    {
        painter.rect_stroke(
            selection_box(b, 0.0, 0.0),
            0.0,
            Stroke::new(1.0, SELECTION),
            egui::StrokeKind::Middle,
        );
    }
    match &ws.editor.gesture {
        Some(g @ Gesture::Draw { .. }) => {
            if let Some(shape) = tool::preview(g, &ws.editor.style, tolerance / 4.0) {
                paint_shape(painter, xf, &shape);
            }
        }
        Some(Gesture::Move { target, start, end }) => {
            if let Some(b) = ws.element(target).and_then(|e| e.bounds()) {
                let r = selection_box(b, end.x - start.x, end.y - start.y);
                let corners = [
                    r.left_top(),
                    r.right_top(),
                    r.right_bottom(),
                    r.left_bottom(),
                ];
                let dashes = (0..4).flat_map(|i| {
                    EguiShape::dashed_line(
                        &[corners[i], corners[(i + 1) % 4]],
                        Stroke::new(1.0, SELECTION),
                        4.0,
                        3.0,
                    )
                });
                painter.extend(dashes);
            }
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jazari_xfl::model::{DrawStyle, Rect, oval_shape};

    #[test]
    fn stage_and_screen_coordinates_round_trip() {
        let xf = StageXf {
            origin: pos2(100.0, 50.0),
            scale: 2.0,
        };
        let p = xf.to_doc(pos2(120.0, 90.0));
        assert_eq!(p, Pt::new(10.0, 20.0));
        assert_eq!(xf.to_screen(p), pos2(120.0, 90.0));
    }

    #[test]
    fn curves_are_flattened_into_closed_outlines() {
        let shape =
            oval_shape(Rect::new(0.0, 0.0, 100.0, 50.0), &DrawStyle::default()).expect("oval");
        let xf = StageXf {
            origin: Pos2::ZERO,
            scale: 1.0,
        };
        let paths = flatten(&shape, &shape.edges[0].path, xf);
        assert_eq!(paths.len(), 1);
        let ring = &paths[0];
        assert_eq!(ring.first(), ring.last(), "closed");
        assert_eq!(ring.len(), 8 * CURVE_STEPS + 1);
        assert!(ring.iter().all(|p| (-0.01..=100.01).contains(&p.x)));
        // Painting needs a context only; it must not panic.
        let ctx = egui::Context::default();
        let painter = Painter::new(ctx, egui::LayerId::background(), egui::Rect::EVERYTHING);
        paint_shape(&painter, xf, &shape);
    }

    /// The pointer's part of a frame: a move to `at`, or a press or
    /// release there.
    enum Step {
        Move(f32, f32),
        /// Several moves within one frame.
        Path(&'static [(f32, f32)]),
        Down(f32, f32),
        Up(f32, f32),
        /// A press, then moves, within one frame.
        DownPath(f32, f32, &'static [(f32, f32)]),
        /// Moves, then the release at the last of them, within one frame.
        PathUp(&'static [(f32, f32)]),
    }

    /// Runs one egui frame per step over a stage area at (10, 10), drawn
    /// at `scale`, with the tools' `interact`. A first, idle frame lays the
    /// area out: egui finds what the pointer is over among the last frame's
    /// widgets.
    fn run(ws: &mut Workspace, scale: f32, steps: &[Step]) {
        let ctx = egui::Context::default();
        let xf = StageXf {
            origin: pos2(10.0, 10.0),
            scale,
        };
        let idle = Step::Move(0.0, 0.0);
        for (i, step) in std::iter::once(&idle).chain(steps).enumerate() {
            let button = |x: f32, y: f32, pressed: bool| egui::Event::PointerButton {
                pos: pos2(x, y),
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let events = match *step {
                Step::Move(x, y) => vec![egui::Event::PointerMoved(pos2(x, y))],
                Step::Path(points) => points
                    .iter()
                    .map(|&(x, y)| egui::Event::PointerMoved(pos2(x, y)))
                    .collect(),
                Step::Down(x, y) => vec![egui::Event::PointerMoved(pos2(x, y)), button(x, y, true)],
                Step::Up(x, y) => vec![button(x, y, false)],
                Step::DownPath(x, y, points) => {
                    let mut events =
                        vec![egui::Event::PointerMoved(pos2(x, y)), button(x, y, true)];
                    events.extend(
                        points
                            .iter()
                            .map(|&(x, y)| egui::Event::PointerMoved(pos2(x, y))),
                    );
                    events
                }
                Step::PathUp(points) => {
                    let mut events: Vec<egui::Event> = points
                        .iter()
                        .map(|&(x, y)| egui::Event::PointerMoved(pos2(x, y)))
                        .collect();
                    let &(x, y) = points.last().expect("a point");
                    events.push(button(x, y, false));
                    events
                }
            };
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                time: Some(i as f64 * 0.05),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let (_, response) =
                    ui.allocate_exact_size(egui::vec2(700.0, 500.0), sense(ws.editor.tool));
                interact(ui, ws, &response, ui.painter(), xf);
            });
            out.textures_delta.clear();
        }
    }

    #[test]
    fn dragging_with_a_drawing_tool_draws_through_apply() {
        use crate::editing::commands::tests::{elements, with_new};
        let mut ws = with_new("overlay-draw");
        ws.editor.tool = Tool::Rectangle;
        // At 200 %: screen (30, 30)–(130, 90) is stage (10, 10)–(60, 40).
        run(
            &mut ws,
            2.0,
            &[
                Step::Move(30.0, 30.0),
                Step::Down(30.0, 30.0),
                Step::Move(60.0, 50.0),
                Step::Move(130.0, 90.0),
                Step::Up(130.0, 90.0),
                Step::Move(130.0, 90.0),
            ],
        );
        assert!(ws.editor.gesture.is_none());
        let drawn = elements(&ws);
        assert_eq!(drawn.len(), 1, "one rectangle");
        let b = drawn[0].bounds().expect("bounds");
        assert_eq!(
            (b.left, b.top, b.right, b.bottom),
            (9.5, 9.5, 60.5, 40.5),
            "stage pixels, with half the 1 px stroke"
        );
        assert_eq!(ws.editor.overlay.len(), 1, "shown until the build");

        // A click (no drag) draws nothing.
        run(
            &mut ws,
            2.0,
            &[
                Step::Down(300.0, 300.0),
                Step::Up(300.0, 300.0),
                Step::Move(300.0, 300.0),
            ],
        );
        assert_eq!(elements(&ws).len(), 1);

        // The pencil follows the pointer, through every move of a frame.
        ws.editor.tool = Tool::Pencil;
        run(
            &mut ws,
            1.0,
            &[
                Step::Down(200.0, 200.0),
                Step::Move(220.0, 240.0),
                Step::Path(&[(240.0, 200.0), (260.0, 240.0), (280.0, 200.0)]),
                Step::Move(300.0, 260.0),
                Step::Up(300.0, 260.0),
                Step::Move(300.0, 260.0),
            ],
        );
        assert_eq!(elements(&ws).len(), 2);
        let jazari_xfl::model::Element::Shape(pencil) = &elements(&ws)[1] else {
            panic!("a shape");
        };
        assert_eq!(
            pencil.edges[0].path.len(),
            5,
            "from the press, a curve round each of the four bends to the end: {:?}",
            pencil.edges[0].path
        );
        let _ = std::fs::remove_dir_all(&ws.data.dir);
    }

    #[test]
    fn the_press_and_release_frames_moves_are_drawn() {
        use crate::editing::commands::tests::{elements, with_new};
        let mut ws = with_new("overlay-frames");
        ws.editor.tool = Tool::Rectangle;
        // The last moves and the release come in one frame: the rectangle
        // ends where the button went up, not at the frame before.
        run(
            &mut ws,
            1.0,
            &[
                Step::Move(30.0, 30.0),
                Step::Down(30.0, 30.0),
                Step::Move(60.0, 50.0),
                Step::PathUp(&[(90.0, 70.0), (130.0, 90.0)]),
                Step::Move(130.0, 90.0),
            ],
        );
        let b = elements(&ws)[0].bounds().expect("bounds");
        assert_eq!((b.right, b.bottom), (120.5, 80.5), "{b:?}");

        // A short pencil mark, pressed and moved within one frame and
        // shorter than egui's 6 point click distance, is drawn with every
        // point (the dot of a letter).
        ws.editor.tool = Tool::Pencil;
        run(
            &mut ws,
            1.0,
            &[
                Step::DownPath(200.0, 200.0, &[(202.0, 203.0)]),
                Step::PathUp(&[(205.0, 201.0)]),
                Step::Move(205.0, 201.0),
            ],
        );
        assert_eq!(elements(&ws).len(), 2, "the dot is drawn");
        let jazari_xfl::model::Element::Shape(dot) = &elements(&ws)[1] else {
            panic!("a shape");
        };
        assert_eq!(dot.edges[0].path.len(), 2, "{:?}", dot.edges[0].path);
        let _ = std::fs::remove_dir_all(&ws.data.dir);
    }

    #[test]
    fn the_selection_tool_clicks_drags_and_deselects() {
        use crate::editing::commands::tests::{elements, rect, with_new};
        let mut ws = with_new("overlay-select");
        ws.apply(crate::editing::Command::Draw(rect(10.0, 10.0, 50.0, 30.0)));
        ws.editor.tool = Tool::Selection;
        // A click on the rectangle (stage (30, 20), screen (40, 30)).
        run(
            &mut ws,
            1.0,
            &[
                Step::Down(40.0, 30.0),
                Step::Up(40.0, 30.0),
                Step::Move(40.0, 30.0),
            ],
        );
        assert!(ws.editor.selection.is_some(), "selected");
        // A drag moves it by (25, 10).
        run(
            &mut ws,
            1.0,
            &[
                Step::Down(40.0, 30.0),
                Step::Move(50.0, 34.0),
                Step::Move(65.0, 40.0),
                Step::Up(65.0, 40.0),
                Step::Move(65.0, 40.0),
            ],
        );
        let b = elements(&ws)[0].bounds().expect("bounds");
        assert_eq!((b.left, b.top), (34.5, 19.5));
        assert!(ws.editor.selection.is_some());
        // A click on the empty stage deselects.
        run(
            &mut ws,
            1.0,
            &[
                Step::Down(400.0, 400.0),
                Step::Up(400.0, 400.0),
                Step::Move(400.0, 400.0),
            ],
        );
        assert_eq!(ws.editor.selection, None);
        assert!(ws.undo());
        let back = elements(&ws)[0].bounds().expect("bounds");
        assert_eq!((back.left, back.top), (9.5, 9.5));
        let _ = std::fs::remove_dir_all(&ws.data.dir);
    }
}
