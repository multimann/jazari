//! Editing: the drawing tools, the selection, undo, saving and `--draw`.
//!
//! Every edit, from a tool, the Edit menu or `--draw`, goes through
//! [`Workspace::apply`](crate::workspace::Workspace::apply). An edit changes
//! the document at once and starts a stage build; until that build is
//! shown, the shapes drawn since are painted over the stage
//! ([`Editor::overlay`]), and the old build stays on screen, so the stage
//! never flickers.
//!
//! Drawn objects are Flash's drawing objects (`isDrawingObject`): one shape
//! per object, never merged with others (`jazari_xfl::model::rect_shape`
//! and the other builders).

pub mod commands;
pub mod history;
pub mod overlay;
pub mod script;
pub mod tool;

use jazari_xfl::model::{DrawStyle, Shape};

pub use tool::{Command, Gesture, Tool};

/// A selected object: an element of a keyframe of a scene layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Selected {
    /// Index into the document's scenes.
    pub scene: usize,
    /// Layer index (0 = top).
    pub layer: usize,
    /// Index into the layer's keyframes (`Layer::frames`).
    pub keyframe: usize,
    /// Index into the keyframe's elements (0 = bottom).
    pub element: usize,
}

/// The editor's state: the tool, the drawing style, the gesture in
/// progress and the selection.
#[derive(Debug, Clone, Default)]
pub struct Editor {
    /// The active tool.
    pub tool: Tool,
    /// Stroke and fill for new shapes (Flash's default: a black 1 px
    /// stroke and a white fill).
    pub style: DrawStyle,
    /// A drag in progress on the stage.
    pub gesture: Option<Gesture>,
    /// The selected object.
    pub selection: Option<Selected>,
    /// Shapes drawn since the shown stage build, with the document revision
    /// that added them; painted over the stage until a build holds them.
    pub overlay: Vec<(u64, Shape)>,
    /// The document revision of the last edit the overlay cannot show (a
    /// move, a deletion, undo or redo), which cleared it: until a build of
    /// that revision is shown, the stage lags behind the document.
    pub cleared: u64,
}
