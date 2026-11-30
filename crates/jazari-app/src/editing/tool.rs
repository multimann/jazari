//! The drawing tools as pure functions of pointer events: a press starts a
//! [`Gesture`], drags update it and the release turns it into a
//! [`Command`] for [`Workspace::apply`](crate::workspace::Workspace::apply).
//! Points are stage pixels; nothing here knows about egui's screen space.

use eframe::egui::Key;
use jazari_xfl::model::{
    DrawStyle, Pt, Rect, Shape, line_shape, oval_shape, rect_shape, simplify, smooth_shape,
};

use super::Selected;
use crate::icons::Icon;

/// A tool of the Tools panel (Flash 8's names and keys).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    /// Selects and moves drawn objects (V).
    #[default]
    Selection,
    /// Straight lines (N).
    Line,
    /// Rectangles (R).
    Rectangle,
    /// Ovals (O).
    Oval,
    /// Freehand strokes (Y).
    Pencil,
    /// Scrolls the stage (H).
    Hand,
    /// Zooms in, or out with Alt (Z).
    Zoom,
}

impl Tool {
    /// Every tool, in the Tools panel's order.
    pub const ALL: [Tool; 7] = [
        Tool::Selection,
        Tool::Line,
        Tool::Rectangle,
        Tool::Oval,
        Tool::Pencil,
        Tool::Hand,
        Tool::Zoom,
    ];

    /// The key that picks the tool.
    pub fn key(self) -> Key {
        match self {
            Tool::Selection => Key::V,
            Tool::Line => Key::N,
            Tool::Rectangle => Key::R,
            Tool::Oval => Key::O,
            Tool::Pencil => Key::Y,
            Tool::Hand => Key::H,
            Tool::Zoom => Key::Z,
        }
    }

    /// The tool's name with its key, for hover text.
    pub fn label(self) -> &'static str {
        match self {
            Tool::Selection => tr!("tool.selection"),
            Tool::Line => tr!("tool.line"),
            Tool::Rectangle => tr!("tool.rectangle"),
            Tool::Oval => tr!("tool.oval"),
            Tool::Pencil => tr!("tool.pencil"),
            Tool::Hand => tr!("tool.hand"),
            Tool::Zoom => tr!("tool.zoom"),
        }
    }

    /// The tool's icon.
    pub fn icon(self) -> Icon {
        match self {
            Tool::Selection => Icon::ToolArrow,
            Tool::Line => Icon::ToolLine,
            Tool::Rectangle => Icon::ToolRect,
            Tool::Oval => Icon::ToolOval,
            Tool::Pencil => Icon::ToolPencil,
            Tool::Hand => Icon::ToolHand,
            Tool::Zoom => Icon::ToolZoom,
        }
    }

    /// A tool by its name on the command line (`--tool`), ignoring case.
    pub fn parse(name: &str) -> Option<Tool> {
        Some(match name.trim().to_ascii_lowercase().as_str() {
            "selection" | "select" | "arrow" | "v" => Tool::Selection,
            "line" | "n" => Tool::Line,
            "rectangle" | "rect" | "r" => Tool::Rectangle,
            "oval" | "ellipse" | "o" => Tool::Oval,
            "pencil" | "y" => Tool::Pencil,
            "hand" | "h" => Tool::Hand,
            "zoom" | "z" => Tool::Zoom,
            _ => return None,
        })
    }

    /// Whether the tool draws shapes.
    pub fn draws(self) -> bool {
        matches!(
            self,
            Tool::Line | Tool::Rectangle | Tool::Oval | Tool::Pencil
        )
    }
}

/// Modifier keys that change a gesture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods {
    /// Shift: squares, circles and lines at multiples of 45°.
    pub shift: bool,
}

/// A drag in progress.
#[derive(Debug, Clone, PartialEq)]
pub enum Gesture {
    /// Drawing with `tool` from `start` to `end`; `points` is the pencil's
    /// trail (the press point first).
    Draw {
        /// The drawing tool.
        tool: Tool,
        /// Where the press was.
        start: Pt,
        /// Where the pointer is, after Shift's constraint.
        end: Pt,
        /// The pencil's points.
        points: Vec<Pt>,
    },
    /// Moving a selected object.
    Move {
        /// The object.
        target: Selected,
        /// Where the press was.
        start: Pt,
        /// Where the pointer is, after Shift's constraint.
        end: Pt,
    },
}

/// An edit or a selection change, applied by
/// [`Workspace::apply`](crate::workspace::Workspace::apply).
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Adds a drawn object on top of the target keyframe.
    Draw(Shape),
    /// Selects an object, or nothing.
    Select(Option<Selected>),
    /// Moves an object by whole twips.
    Move {
        /// The object.
        target: Selected,
        /// Pixels to the right.
        dx: f64,
        /// Pixels down.
        dy: f64,
    },
    /// Removes an object.
    Delete(Selected),
}

/// A press at `p` with `tool`. `hit` is the object under the pointer (only
/// looked up for the Selection tool) and `selected` the current selection.
/// Returns the gesture the press starts and a command to apply now.
pub fn press(
    tool: Tool,
    p: Pt,
    hit: Option<Selected>,
    selected: Option<&Selected>,
) -> (Option<Gesture>, Option<Command>) {
    match tool {
        Tool::Selection => match hit {
            Some(target) => {
                let select = (selected != Some(&target)).then_some(Command::Select(Some(target)));
                let gesture = Gesture::Move {
                    target,
                    start: p,
                    end: p,
                };
                (Some(gesture), select)
            }
            None => (None, selected.map(|_| Command::Select(None))),
        },
        Tool::Line | Tool::Rectangle | Tool::Oval | Tool::Pencil => {
            let gesture = Gesture::Draw {
                tool,
                start: p,
                end: p,
                points: vec![p],
            };
            (Some(gesture), None)
        }
        Tool::Hand | Tool::Zoom => (None, None),
    }
}

/// The pointer moved to `p` during gesture `g`.
pub fn drag(g: &mut Gesture, p: Pt, mods: Mods) {
    match g {
        Gesture::Draw {
            tool,
            start,
            end,
            points,
        } => {
            *end = constrain(*tool, *start, p, mods);
            if *tool == Tool::Pencil {
                points.push(*end);
            }
        }
        Gesture::Move { start, end, .. } => *end = constrain(Tool::Line, *start, p, mods),
    }
}

/// The shape a drawing gesture would make now, for the live preview and
/// the release. `None` while it would draw nothing visible.
pub fn preview(g: &Gesture, style: &DrawStyle, simplify_tolerance: f64) -> Option<Shape> {
    let Gesture::Draw {
        tool,
        start,
        end,
        points,
    } = g
    else {
        return None;
    };
    match tool {
        Tool::Line => line_shape(*start, *end, style),
        Tool::Rectangle => rect_shape(rect(*start, *end), style),
        Tool::Oval => oval_shape(rect(*start, *end), style),
        Tool::Pencil => smooth_shape(&simplify(points, simplify_tolerance), style),
        Tool::Selection | Tool::Hand | Tool::Zoom => None,
    }
}

/// The end of gesture `g`. A drag shorter than `tolerance` pixels draws or
/// moves nothing.
pub fn release(g: Gesture, _mods: Mods, style: &DrawStyle, tolerance: f64) -> Option<Command> {
    match &g {
        Gesture::Draw {
            tool,
            start,
            end,
            points,
        } => {
            let long_enough = if *tool == Tool::Pencil {
                points.windows(2).map(|w| dist(w[0], w[1])).sum::<f64>() >= tolerance
            } else {
                dist(*start, *end) >= tolerance
            };
            if !long_enough {
                return None;
            }
            preview(&g, style, tolerance / 4.0).map(Command::Draw)
        }
        Gesture::Move { target, start, end } => {
            if dist(*start, *end) < tolerance {
                return None;
            }
            Some(Command::Move {
                target: *target,
                dx: snap(end.x - start.x),
                dy: snap(end.y - start.y),
            })
        }
    }
}

/// `p` constrained by Shift for `tool` dragged from `start`: a square for
/// rectangles and ovals, a multiple of 45° for lines and moves.
pub fn constrain(tool: Tool, start: Pt, p: Pt, mods: Mods) -> Pt {
    if !mods.shift {
        return p;
    }
    let (dx, dy) = (p.x - start.x, p.y - start.y);
    match tool {
        Tool::Rectangle | Tool::Oval => {
            let d = dx.abs().max(dy.abs());
            let sign = |v: f64| if v < 0.0 { -1.0 } else { 1.0 };
            Pt::new(start.x + sign(dx) * d, start.y + sign(dy) * d)
        }
        // Shift keeps the pencil level or upright, along the way it has
        // gone furthest.
        Tool::Pencil => {
            if dx.abs() >= dy.abs() {
                Pt::new(p.x, start.y)
            } else {
                Pt::new(start.x, p.y)
            }
        }
        Tool::Hand | Tool::Zoom => p,
        Tool::Line | Tool::Selection => {
            if dx == 0.0 && dy == 0.0 {
                return p;
            }
            let step = std::f64::consts::FRAC_PI_4;
            let angle = (dy.atan2(dx) / step).round() * step;
            let (ux, uy) = (angle.cos(), angle.sin());
            let along = dx * ux + dy * uy;
            Pt::new(start.x + ux * along, start.y + uy * along)
        }
    }
}

/// A move snapped to whole twips.
pub fn snap(v: f64) -> f64 {
    (v * 20.0).round() / 20.0
}

fn rect(a: Pt, b: Pt) -> Rect {
    Rect::new(a.x, a.y, b.x, b.y)
}

fn dist(a: Pt, b: Pt) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jazari_xfl::model::PathCmd;

    const NO: Mods = Mods { shift: false };
    const SHIFT: Mods = Mods { shift: true };

    fn sel(element: usize) -> Selected {
        Selected {
            scene: 0,
            layer: 0,
            keyframe: 0,
            element,
        }
    }

    fn draw(tool: Tool, from: Pt, to: Pt, mods: Mods) -> Option<Command> {
        let (g, c) = press(tool, from, None, None);
        assert_eq!(c, None);
        let mut g = g.expect("a drawing tool starts a gesture");
        drag(&mut g, Pt::new((from.x + to.x) / 2.0, from.y), mods);
        drag(&mut g, to, mods);
        release(g, mods, &DrawStyle::default(), 4.0)
    }

    fn shape(c: Option<Command>) -> Shape {
        match c {
            Some(Command::Draw(s)) => s,
            other => panic!("expected a drawing: {other:?}"),
        }
    }

    #[test]
    fn every_tool_has_a_name_a_key_and_an_icon() {
        let mut keys = std::collections::HashSet::new();
        for tool in Tool::ALL {
            assert!(keys.insert(tool.key()), "{tool:?}");
            assert!(tool.label().contains(&format!("({:?})", tool.key())));
            let _ = tool.icon();
            let name = format!("{tool:?}");
            assert_eq!(Tool::parse(&name), Some(tool), "{name}");
        }
        assert_eq!(Tool::parse("RECT"), Some(Tool::Rectangle));
        assert_eq!(Tool::parse("brush"), None);
        assert!(Tool::Pencil.draws() && !Tool::Hand.draws());
    }

    #[test]
    fn each_drawing_tool_makes_its_shape() {
        let (a, b) = (Pt::new(10.0, 10.0), Pt::new(110.0, 60.0));
        let rect = shape(draw(Tool::Rectangle, a, b, NO));
        assert_eq!(rect.bounds().map(|r| r.width().round()), Some(101.0));
        let oval = shape(draw(Tool::Oval, a, b, NO));
        assert!(
            oval.edges[0]
                .path
                .iter()
                .any(|c| matches!(c, PathCmd::QuadTo(..)))
        );
        let line = shape(draw(Tool::Line, a, b, NO));
        assert_eq!((line.fills.len(), line.strokes.len()), (0, 1));
        let pencil = shape(draw(Tool::Pencil, a, b, NO));
        assert_eq!(pencil.fills.len(), 0);
        assert!(pencil.edges[0].path.len() >= 2);
        assert_eq!(press(Tool::Hand, a, None, None), (None, None));
    }

    #[test]
    fn the_pencil_draws_curves_and_shift_keeps_it_level() {
        // A bent stroke is curved where it bends, not cut into segments.
        let pencil = shape(draw(
            Tool::Pencil,
            Pt::new(0.0, 0.0),
            Pt::new(100.0, 80.0),
            NO,
        ));
        let path = &pencil.edges[0].path;
        assert_eq!(path.len(), 2, "{path:?}");
        assert_eq!(
            path[1],
            PathCmd::QuadTo(Pt::new(1000.0, 0.0), Pt::new(2000.0, 1600.0))
        );
        // With Shift every point stays on the press's row.
        let level = shape(draw(
            Tool::Pencil,
            Pt::new(0.0, 10.0),
            Pt::new(100.0, 30.0),
            SHIFT,
        ));
        let path = &level.edges[0].path;
        assert_eq!(path.first(), Some(&PathCmd::MoveTo(Pt::new(0.0, 200.0))));
        assert_eq!(path.last(), Some(&PathCmd::LineTo(Pt::new(2000.0, 200.0))));
        assert_eq!(
            constrain(Tool::Pencil, Pt::ORIGIN, Pt::new(3.0, -40.0), SHIFT),
            Pt::new(0.0, -40.0)
        );
    }

    #[test]
    fn shift_makes_squares_circles_and_45_degree_lines() {
        let o = Pt::new(0.0, 0.0);
        assert_eq!(
            constrain(Tool::Rectangle, o, Pt::new(30.0, -10.0), SHIFT),
            Pt::new(30.0, -30.0)
        );
        assert_eq!(
            constrain(Tool::Oval, o, Pt::new(-5.0, 20.0), SHIFT),
            Pt::new(-20.0, 20.0)
        );
        let flat = constrain(Tool::Line, o, Pt::new(40.0, 3.0), SHIFT);
        assert!((flat.y).abs() < 1e-9 && (flat.x - 40.0).abs() < 1e-9);
        let diagonal = constrain(Tool::Line, o, Pt::new(30.0, 34.0), SHIFT);
        assert!((diagonal.x - diagonal.y).abs() < 1e-9);
        assert_eq!(
            constrain(Tool::Line, o, Pt::new(3.0, 4.0), NO),
            Pt::new(3.0, 4.0)
        );
        let square = shape(draw(Tool::Rectangle, o, Pt::new(50.0, 20.0), SHIFT));
        let b = square.bounds().expect("bounds");
        assert!((b.width() - b.height()).abs() < 1e-9);
    }

    #[test]
    fn a_tiny_drag_draws_nothing() {
        let a = Pt::new(10.0, 10.0);
        for tool in [Tool::Line, Tool::Rectangle, Tool::Oval, Tool::Pencil] {
            assert_eq!(draw(tool, a, Pt::new(11.0, 11.0), NO), None, "{tool:?}");
        }
        // A click: the press point is the release point.
        let (g, _) = press(Tool::Rectangle, a, None, None);
        assert_eq!(
            release(g.expect("gesture"), NO, &DrawStyle::default(), 4.0),
            None
        );
    }

    #[test]
    fn the_selection_tool_selects_moves_and_deselects() {
        let p = Pt::new(5.0, 5.0);
        // A click on an object selects it and starts a move.
        let (g, c) = press(Tool::Selection, p, Some(sel(2)), None);
        assert_eq!(c, Some(Command::Select(Some(sel(2)))));
        let mut g = g.expect("move gesture");
        // A click that does not move moves nothing.
        assert_eq!(release(g.clone(), NO, &DrawStyle::default(), 4.0), None);
        drag(&mut g, Pt::new(25.33, 15.0), NO);
        assert_eq!(
            release(g, NO, &DrawStyle::default(), 4.0),
            Some(Command::Move {
                target: sel(2),
                dx: 20.35,
                dy: 10.0
            })
        );
        // Pressing the selected object again does not select it again.
        let (g, c) = press(Tool::Selection, p, Some(sel(2)), Some(&sel(2)));
        assert!(g.is_some() && c.is_none());
        // An empty spot deselects.
        assert_eq!(
            press(Tool::Selection, p, None, Some(&sel(2))),
            (None, Some(Command::Select(None)))
        );
        assert_eq!(press(Tool::Selection, p, None, None), (None, None));
        // Shift constrains a move to 45°.
        let (g, _) = press(Tool::Selection, p, Some(sel(0)), None);
        let mut g = g.expect("gesture");
        drag(&mut g, Pt::new(45.0, 7.0), SHIFT);
        assert!(matches!(
            release(g, SHIFT, &DrawStyle::default(), 4.0),
            Some(Command::Move { dy, .. }) if dy == 0.0
        ));
    }

    #[test]
    fn moves_snap_to_twips() {
        assert_eq!(snap(1.0), 1.0);
        assert_eq!(snap(0.026), 0.05);
        assert_eq!(snap(-0.074), -0.05);
        assert_eq!(snap(3.333), 3.35);
    }
}
