//! Undo and redo. Each step keeps a copy of the one scene timeline an edit
//! changed, so an opened document's library (and its bitmaps) is never
//! copied for an edit. States are numbered, so whether the document differs
//! from what was last saved is a comparison, whatever was undone since.

use jazari_xfl::model::{Document, Timeline};

use super::Selected;

/// Most steps kept; older ones are forgotten.
pub const MAX_STEPS: usize = 100;

/// A scene as it was before (on the undo stack) or after (on the redo
/// stack) an edit.
#[derive(Debug, Clone)]
pub struct Step {
    /// Index into [`Document::scenes`].
    pub scene: usize,
    /// The scene's timeline.
    pub timeline: Timeline,
    /// The selection to restore with it.
    pub selection: Option<Selected>,
    /// The number of the state this step restores.
    state: u64,
}

/// The undo and redo stacks of one document.
#[derive(Debug, Clone)]
pub struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// The number of the document's current state.
    state: u64,
    /// The number the next edit gets.
    next: u64,
    /// The state last saved (or opened); `None` when it can no longer be
    /// reached.
    saved: Option<u64>,
}

impl Default for History {
    /// An empty history of a document that is as it was saved.
    fn default() -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            state: 0,
            next: 1,
            saved: Some(0),
        }
    }
}

impl History {
    /// Records an edit about to change `scene`, whose timeline before the
    /// edit is `timeline`, with the selection before it. Clears the redo
    /// stack.
    pub fn record(&mut self, scene: usize, timeline: Timeline, selection: Option<Selected>) {
        self.undo.push(Step {
            scene,
            timeline,
            selection,
            state: self.state,
        });
        if self.undo.len() > MAX_STEPS {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.state = self.next;
        self.next += 1;
    }

    /// Undoes the last edit of `doc`, restoring its selection. Returns
    /// whether there was one.
    pub fn undo(&mut self, doc: &mut Document, selection: &mut Option<Selected>) -> bool {
        let Some(step) = self.undo.pop() else {
            return false;
        };
        let Some(back) = swap(doc, step, selection, &mut self.state) else {
            return false;
        };
        self.redo.push(back);
        true
    }

    /// Redoes the last undone edit. Returns whether there was one.
    pub fn redo(&mut self, doc: &mut Document, selection: &mut Option<Selected>) -> bool {
        let Some(step) = self.redo.pop() else {
            return false;
        };
        let Some(back) = swap(doc, step, selection, &mut self.state) else {
            return false;
        };
        self.undo.push(back);
        true
    }

    /// Whether there is an edit to undo.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether there is an edit to redo.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The document was just saved as it is now.
    pub fn mark_saved(&mut self) {
        self.saved = Some(self.state);
    }

    /// Whether the document differs from what was last saved.
    pub fn dirty(&self) -> bool {
        self.saved != Some(self.state)
    }
}

/// Puts `step`'s timeline and selection in place; returns the step that
/// undoes that (holding what was there), or `None` when the scene no longer
/// exists.
fn swap(
    doc: &mut Document,
    step: Step,
    selection: &mut Option<Selected>,
    state: &mut u64,
) -> Option<Step> {
    let slot = doc.scenes.get_mut(step.scene)?;
    let timeline = std::mem::replace(slot, step.timeline);
    let back = Step {
        scene: step.scene,
        timeline,
        selection: *selection,
        state: *state,
    };
    *selection = step.selection;
    *state = step.state;
    Some(back)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jazari_xfl::model::{Element, Shape};

    fn sel(element: usize) -> Option<Selected> {
        Some(Selected {
            scene: 0,
            layer: 0,
            keyframe: 0,
            element,
        })
    }

    /// Adds a shape to the blank document's only keyframe, recording it.
    fn add(h: &mut History, doc: &mut Document, selection: Option<Selected>) {
        h.record(0, doc.scenes[0].clone(), selection);
        doc.scenes[0].layers[0].frames[0]
            .elements
            .push(Element::Shape(Shape::default()));
    }

    fn count(doc: &Document) -> usize {
        doc.scenes[0].layers[0].frames[0].elements.len()
    }

    #[test]
    fn undo_and_redo_restore_the_scene_and_the_selection() {
        let mut doc = Document::blank();
        let mut h = History::default();
        let mut selection = None;
        assert!(!h.dirty() && !h.can_undo());
        add(&mut h, &mut doc, None);
        selection = sel(0).or(selection);
        add(&mut h, &mut doc, selection);
        assert_eq!(count(&doc), 2);
        assert!(h.dirty());

        assert!(h.undo(&mut doc, &mut selection));
        assert_eq!((count(&doc), selection), (1, sel(0)));
        assert!(h.undo(&mut doc, &mut selection));
        assert_eq!((count(&doc), selection), (0, None));
        assert!(!h.dirty(), "back to the saved state");
        assert!(!h.undo(&mut doc, &mut selection));

        assert!(h.redo(&mut doc, &mut selection));
        assert_eq!((count(&doc), selection), (1, sel(0)));
        assert!(h.redo(&mut doc, &mut selection));
        assert_eq!(count(&doc), 2);
        assert!(!h.redo(&mut doc, &mut selection));
        assert!(h.dirty());
    }

    #[test]
    fn a_new_edit_clears_redo() {
        let mut doc = Document::blank();
        let mut h = History::default();
        let mut selection = None;
        add(&mut h, &mut doc, None);
        add(&mut h, &mut doc, None);
        h.undo(&mut doc, &mut selection);
        assert!(h.can_redo());
        add(&mut h, &mut doc, None);
        assert!(!h.can_redo());
        assert_eq!(count(&doc), 2);
    }

    #[test]
    fn only_the_last_steps_are_kept() {
        let mut doc = Document::blank();
        let mut h = History::default();
        let mut selection = None;
        for _ in 0..MAX_STEPS + 5 {
            add(&mut h, &mut doc, None);
        }
        let mut undone = 0;
        while h.undo(&mut doc, &mut selection) {
            undone += 1;
        }
        assert_eq!(undone, MAX_STEPS);
        assert_eq!(count(&doc), 5);
        assert!(h.dirty(), "the saved state was forgotten");
    }

    #[test]
    fn saving_moves_the_clean_state() {
        let mut doc = Document::blank();
        let mut h = History::default();
        let mut selection = None;
        add(&mut h, &mut doc, None);
        h.mark_saved();
        assert!(!h.dirty());
        h.undo(&mut doc, &mut selection);
        assert!(h.dirty());
        h.redo(&mut doc, &mut selection);
        assert!(!h.dirty());
        // An edit after undoing past the save never comes back to it.
        h.undo(&mut doc, &mut selection);
        add(&mut h, &mut doc, None);
        assert!(h.dirty());
    }
}
