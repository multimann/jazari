//! The edits of the open document, undo and redo, saving, and `--draw`.
//!
//! An edit records the scene it changes in the document's
//! [`History`](super::history::History), changes the document (copying it
//! only if a background build still holds it), counts a new revision and
//! asks for a stage build ([`Workspace::edited`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use jazari_xfl::model::{
    ContainerKind, Element, Layer, LayerKind, Pt, Shape, Timeline, hit_test, line_shape,
    oval_shape, rect_shape, simplify, smooth_shape,
};
use jazari_xfl::{CREATOR_PREFIX, check_writable, write_fla, write_folder};

use super::script::DrawOp;
use super::tool::snap;
use super::{Command, Selected};
use crate::doc::TimelineRef;
use crate::output::{Level, Source};
use crate::workspace::Workspace;

/// Why an edit cannot be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// No document is open.
    NoDocument,
    /// The Timeline shows a symbol; only scenes are edited so far.
    SymbolView,
    /// An ActionScript 3 document: its builds publish the copy made when
    /// it was opened.
    As3,
    /// The layer is a folder, guide or mask layer.
    LayerKind,
    /// The layer is locked.
    LayerLocked,
    /// The layer is hidden.
    LayerHidden,
    /// There is no keyframe at the playhead on the layer.
    NoKeyframe,
}

impl Refusal {
    /// The message for the Output panel.
    pub fn message(self) -> &'static str {
        match self {
            Refusal::NoDocument => tr!("edit.no_document"),
            Refusal::SymbolView => tr!("edit.symbol_view"),
            Refusal::As3 => tr!("edit.as3"),
            Refusal::LayerKind => tr!("edit.layer_kind"),
            Refusal::LayerLocked => tr!("edit.layer_locked"),
            Refusal::LayerHidden => tr!("edit.layer_hidden"),
            Refusal::NoKeyframe => tr!("edit.no_keyframe"),
        }
    }
}

/// Where a document is saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveTarget {
    /// A `.fla` archive at this path.
    Fla(PathBuf),
    /// The XFL folder at this path.
    Folder(PathBuf),
}

/// What a path from Save As (or `--draw save:`) saves to. An existing
/// folder, a `DOMDocument.xml` and the `.xfl` stub of an XFL folder name
/// the folder they are or are in; another `.xfl` path names the folder
/// [`folder_for`] gives; anything else is a `.fla` archive, with `.fla`
/// added to a name without an extension.
pub fn save_target(path: &Path) -> SaveTarget {
    let parent = || path.parent().unwrap_or(Path::new("")).to_path_buf();
    let is_document = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("DOMDocument.xml"));
    let xfl = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("xfl"));
    if path.is_dir() {
        SaveTarget::Folder(path.to_path_buf())
    } else if is_document
        || (xfl && path.is_file() && path.with_file_name("DOMDocument.xml").is_file())
    {
        SaveTarget::Folder(parent())
    } else if xfl {
        SaveTarget::Folder(folder_for(path))
    } else if path.extension().is_none() {
        SaveTarget::Fla(path.with_extension("fla"))
    } else {
        SaveTarget::Fla(path.to_path_buf())
    }
}

/// The XFL folder a new `.xfl` path names: the stub's own folder when the
/// path is a stub inside the folder of the same name, otherwise the folder
/// `<parent>/<stem>/` (Save As `drawing.xfl` makes `drawing/drawing.xfl`).
pub fn folder_for(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or(Path::new(""));
    let stem = path.file_stem().unwrap_or_default();
    if parent.file_name() == Some(stem) {
        parent.to_path_buf()
    } else {
        parent.join(stem)
    }
}

/// Why a layer's content cannot be drawn on, selected or changed.
fn layer_refusal(layer: &Layer) -> Option<Refusal> {
    if layer.kind != LayerKind::Normal {
        Some(Refusal::LayerKind)
    } else if layer.locked {
        Some(Refusal::LayerLocked)
    } else if !layer.visible {
        Some(Refusal::LayerHidden)
    } else {
        None
    }
}

impl Workspace {
    /// The scene edits go to, or why the document cannot be edited.
    fn editable_scene(&self) -> Result<usize, Refusal> {
        let open = self.doc.as_ref().ok_or(Refusal::NoDocument)?;
        let TimelineRef::Scene(scene) = self.view else {
            return Err(Refusal::SymbolView);
        };
        if open.as3.is_some() {
            return Err(Refusal::As3);
        }
        Ok(scene)
    }

    /// Where a drawn shape goes: `(scene, layer, keyframe)`. The layer is
    /// the selected one, or else the first normal layer from the top; the
    /// keyframe is the one at the playhead.
    pub fn draw_target(&self) -> Result<(usize, usize, usize), Refusal> {
        let scene = self.editable_scene()?;
        let timeline = self
            .doc
            .as_ref()
            .and_then(|d| d.doc.scenes.get(scene))
            .ok_or(Refusal::NoKeyframe)?;
        let layer = self
            .selected_layer
            .filter(|&l| l < timeline.layers.len())
            .or_else(|| {
                timeline
                    .layers
                    .iter()
                    .position(|l| l.kind == LayerKind::Normal)
            })
            .ok_or(Refusal::LayerKind)?;
        if let Some(refusal) = layer_refusal(&timeline.layers[layer]) {
            return Err(refusal);
        }
        let keyframe = timeline.layers[layer]
            .keyframe_index_at(self.frame)
            .ok_or(Refusal::NoKeyframe)?;
        Ok((scene, layer, keyframe))
    }

    /// Tells the user why an edit was not made.
    pub fn refuse(&mut self, refusal: Refusal) {
        self.log(Level::Warning, Source::App, refusal.message());
    }

    /// The top-most selectable object at `p` (stage pixels) within
    /// `tolerance` pixels, on the shown scene at the playhead. Hidden,
    /// locked, guide, mask and folder layers are skipped.
    pub fn hit(&self, p: Pt, tolerance: f64) -> Option<Selected> {
        let TimelineRef::Scene(scene) = self.view else {
            return None;
        };
        let timeline = self.doc.as_ref()?.doc.scenes.get(scene)?;
        timeline
            .layers
            .iter()
            .enumerate()
            .filter(|(_, l)| layer_refusal(l).is_none())
            .find_map(|(index, layer)| {
                let keyframe = layer.keyframe_index_at(self.frame)?;
                let element = hit_test(&layer.frames[keyframe].elements, p, tolerance)?;
                Some(Selected {
                    scene,
                    layer: index,
                    keyframe,
                    element,
                })
            })
    }

    /// The object `s` points at, if it exists.
    pub fn element(&self, s: &Selected) -> Option<&Element> {
        self.doc
            .as_ref()?
            .doc
            .scenes
            .get(s.scene)?
            .layers
            .get(s.layer)?
            .frames
            .get(s.keyframe)?
            .elements
            .get(s.element)
    }

    /// The selection, when it is on the shown scene at the playhead.
    pub fn visible_selection(&self) -> Option<Selected> {
        let s = self.editor.selection?;
        let shown = self.view == TimelineRef::Scene(s.scene)
            && self.element(&s).is_some()
            && self
                .doc
                .as_ref()
                .and_then(|d| d.doc.scenes.get(s.scene)?.layers.get(s.layer))
                .and_then(|l| l.keyframe_index_at(self.frame))
                == Some(s.keyframe);
        shown.then_some(s)
    }

    /// Applies an edit or a selection change; every edit, from a tool, a
    /// menu or `--draw`, comes here. A refused edit is reported in Output.
    /// Returns whether anything changed.
    pub fn apply(&mut self, command: Command) -> bool {
        match command {
            Command::Select(s) => {
                let s = s.filter(|s| self.element(s).is_some());
                let changed = self.editor.selection != s;
                self.editor.selection = s;
                // As in Flash, the selected object's layer becomes the
                // current one, where the next drawing goes.
                if let Some(s) = s {
                    self.selected_layer = Some(s.layer);
                }
                changed
            }
            Command::Draw(shape) => {
                let (scene, layer, keyframe) = match self.draw_target() {
                    Ok(target) => target,
                    Err(refusal) => {
                        self.refuse(refusal);
                        return false;
                    }
                };
                let element = Element::Shape(shape.clone());
                let rev = self.change(scene, |t| {
                    t.layers[layer].frames[keyframe].elements.push(element);
                });
                if let Some(rev) = rev {
                    self.editor.overlay.push((rev, shape));
                }
                rev.is_some()
            }
            Command::Move { target, dx, dy } => {
                if (dx == 0.0 && dy == 0.0) || !self.can_change(&target) {
                    return false;
                }
                let changed = self
                    .change(target.scene, |t| {
                        t.layers[target.layer].frames[target.keyframe].elements[target.element]
                            .translate(dx, dy);
                    })
                    .is_some();
                // The shapes drawn since the shown build may include this
                // one at its old place.
                self.clear_overlay();
                self.editor.selection = Some(target);
                changed
            }
            Command::Delete(target) => {
                if !self.can_change(&target) {
                    return false;
                }
                let changed = self
                    .change(target.scene, |t| {
                        t.layers[target.layer].frames[target.keyframe]
                            .elements
                            .remove(target.element);
                    })
                    .is_some();
                // A drag holds element indices, which the removal shifts.
                self.editor.gesture = None;
                self.clear_overlay();
                self.editor.selection = None;
                changed
            }
        }
    }

    /// Moves the selection by (`dx`, `dy`) pixels (the arrow keys). Does
    /// nothing without a selection on the shown frame.
    pub fn nudge(&mut self, dx: f64, dy: f64) -> bool {
        match self.visible_selection() {
            Some(target) => self.apply(Command::Move { target, dx, dy }),
            None => false,
        }
    }

    /// Whether the object `target` exists and may be changed; reports why
    /// not.
    fn can_change(&mut self, target: &Selected) -> bool {
        match self.editable_scene() {
            Err(refusal) => {
                self.refuse(refusal);
                return false;
            }
            // Only the shown scene is changed.
            Ok(scene) if scene != target.scene => return false,
            Ok(_) => {}
        }
        if self.element(target).is_none() {
            return false;
        }
        let layer = self
            .doc
            .as_ref()
            .and_then(|d| d.doc.scenes[target.scene].layers.get(target.layer))
            .and_then(layer_refusal);
        if let Some(refusal) = layer {
            self.refuse(refusal);
            return false;
        }
        true
    }

    /// Forgets the shapes painted over the stage after an edit the overlay
    /// cannot show (a move, a deletion, undo or redo), and notes the
    /// revision: a stage build made after it shows them again.
    fn clear_overlay(&mut self) {
        self.editor.overlay.clear();
        self.editor.cleared = self.doc.as_ref().map_or(0, |d| d.rev);
    }

    /// Records `scene` for undo, changes it with `edit`, counts a revision
    /// and asks for a stage build. Returns the new revision.
    fn change(&mut self, scene: usize, edit: impl FnOnce(&mut Timeline)) -> Option<u64> {
        let selection = self.editor.selection;
        let open = self.doc.as_mut()?;
        let before = open.doc.scenes.get(scene)?.clone();
        open.history.record(scene, before, selection);
        edit(&mut Arc::make_mut(&mut open.doc).scenes[scene]);
        open.rev += 1;
        let rev = open.rev;
        self.edited();
        Some(rev)
    }

    /// Edit › Undo. Returns whether there was an edit to undo.
    pub fn undo(&mut self) -> bool {
        self.step_history(true)
    }

    /// Edit › Redo. Returns whether there was an edit to redo.
    pub fn redo(&mut self) -> bool {
        self.step_history(false)
    }

    fn step_history(&mut self, back: bool) -> bool {
        let Some(open) = self.doc.as_mut() else {
            return false;
        };
        let possible = if back {
            open.history.can_undo()
        } else {
            open.history.can_redo()
        };
        if !possible {
            return false;
        }
        let doc = Arc::make_mut(&mut open.doc);
        let done = if back {
            open.history.undo(doc, &mut self.editor.selection)
        } else {
            open.history.redo(doc, &mut self.editor.selection)
        };
        if done {
            open.rev += 1;
            self.editor.gesture = None;
            self.clear_overlay();
            if self
                .editor
                .selection
                .is_some_and(|s| self.element(&s).is_none())
            {
                self.editor.selection = None;
            }
            self.edited();
        }
        done
    }

    /// Whether Edit › Undo can do anything.
    pub fn can_undo(&self) -> bool {
        self.doc.as_ref().is_some_and(|d| d.history.can_undo())
    }

    /// Whether Edit › Redo can do anything.
    pub fn can_redo(&self) -> bool {
        self.doc.as_ref().is_some_and(|d| d.history.can_redo())
    }

    // ----- Saving --------------------------------------------------------

    /// Why the open document cannot be saved, if so: a document read from
    /// a file Al-Jazari did not write (saving it would drop what the
    /// editor does not model yet), or one holding something the writer
    /// cannot save.
    pub fn save_refusal(&self) -> Option<String> {
        let open = self.doc.as_ref()?;
        let source = &open.doc.source;
        let ours = source
            .creator
            .as_deref()
            .is_some_and(|c| c.starts_with(CREATOR_PREFIX));
        if source.container != ContainerKind::InMemory && !ours {
            return Some(tr!("save.opened_refused").to_owned());
        }
        check_writable(&open.doc)
            .err()
            .map(|e| tr!("save.unsupported", reason = e))
    }

    /// File › Save: saves in place a document Al-Jazari saved before;
    /// otherwise asks where (Save As).
    pub fn save(&mut self, frame: &eframe::Frame) {
        if self.doc.is_none() {
            return;
        }
        if let Some(reason) = self.save_refusal() {
            self.show_save_refusal(&reason, frame);
            return;
        }
        match self.in_place_target() {
            Some(target) => {
                self.write_to(target);
            }
            None => self.save_as(frame),
        }
    }

    /// Where File › Save saves the open document without asking: the
    /// folder an XFL document was read from (whichever of the folder, its
    /// stub or its `DOMDocument.xml` was opened) or the `.fla` file it was
    /// read from; `None` for a new document.
    pub fn in_place_target(&self) -> Option<SaveTarget> {
        let source = &self.doc.as_ref()?.doc.source;
        match source.container {
            ContainerKind::InMemory => None,
            ContainerKind::Folder => Some(SaveTarget::Folder(source.base_dir.clone())),
            ContainerKind::Zip => Some(SaveTarget::Fla(source.path.clone())),
        }
    }

    /// File › Save As…: asks for a `.fla` file or an `.xfl` folder.
    pub fn save_as(&mut self, frame: &eframe::Frame) {
        if self.doc.is_none() {
            return;
        }
        if let Some(reason) = self.save_refusal() {
            self.show_save_refusal(&reason, frame);
            return;
        }
        let dir = self.dialog_dir();
        let name = self.save_name();
        self.dialogs.save_document(frame, dir.as_deref(), &name);
    }

    /// The file name Save As suggests: the document's name as File ›
    /// Publish… guesses it, as a `.fla`.
    fn save_name(&self) -> String {
        let publish = self.publish_name();
        let stem = publish.strip_suffix(".swf").unwrap_or(&publish);
        format!("{stem}.fla")
    }

    /// Reports a refused save in Output and in a message box.
    fn show_save_refusal(&mut self, reason: &str, frame: &eframe::Frame) {
        self.log(Level::Warning, Source::App, reason);
        let _ = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title(tr!("dialog.save_title"))
            .set_description(reason)
            .set_parent(frame)
            .show();
    }

    /// Saves the document to a path from Save As (see [`save_target`]).
    /// Returns whether it was saved.
    pub fn save_to(&mut self, path: &Path) -> bool {
        self.write_to(save_target(path))
    }

    /// The folder Save As to `target` would replace, if any: an XFL folder
    /// that already holds a document other than the open one. The system
    /// dialog cannot warn about it, because it only sees the `.xfl` name
    /// (`drawing.xfl`), and the folder (`drawing/`) has another name.
    pub fn replaced_folder(&self, target: &SaveTarget) -> Option<PathBuf> {
        let SaveTarget::Folder(dir) = target else {
            return None;
        };
        let absolute = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
        let dir = absolute(dir);
        if !dir.join("DOMDocument.xml").is_file() {
            return None;
        }
        let own =
            matches!(self.in_place_target(), Some(SaveTarget::Folder(d)) if absolute(&d) == dir);
        (!own).then_some(dir)
    }

    /// Save As to a path the user chose: asks before replacing another
    /// document's XFL folder ([`replaced_folder`](Self::replaced_folder)).
    /// Returns whether it was saved.
    pub fn save_as_to(&mut self, path: &Path) -> bool {
        let target = save_target(path);
        if let Some(dir) = self.replaced_folder(&target) {
            let answer = rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Warning)
                .set_title(tr!("dialog.save_title"))
                .set_description(tr!("dialog.replace_folder", path = dir.display()))
                .set_buttons(rfd::MessageButtons::YesNo)
                .show();
            if answer != rfd::MessageDialogResult::Yes {
                return false;
            }
        }
        self.write_to(target)
    }

    /// Saves the document to `target`. On success the document is the
    /// saved file from then on, as if it had been opened from there.
    /// Returns whether it was saved; a failure is reported in Output.
    pub fn write_to(&mut self, target: SaveTarget) -> bool {
        if let Some(reason) = self.save_refusal() {
            self.log(Level::Warning, Source::App, reason);
            return false;
        }
        let Some(open) = self.doc.as_ref() else {
            return false;
        };
        let absolute = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
        let (path, saved) = match target {
            SaveTarget::Folder(dir) => {
                let dir = absolute(&dir);
                let saved = write_folder(&open.doc, &dir)
                    .map(|stub| (stub, ContainerKind::Folder, dir.clone()));
                (dir, saved)
            }
            SaveTarget::Fla(path) => {
                let path = absolute(&path);
                let parent = path.parent().unwrap_or(Path::new("")).to_path_buf();
                let saved = write_fla(&open.doc, &path)
                    .map(|()| (path.clone(), ContainerKind::Zip, parent));
                (path, saved)
            }
        };
        match saved {
            Ok((file, container, base_dir)) => {
                if let Some(open) = self.doc.as_mut() {
                    let source = &mut Arc::make_mut(&mut open.doc).source;
                    source.path = file.clone();
                    source.container = container;
                    source.base_dir = base_dir;
                    source.creator =
                        Some(format!("{CREATOR_PREFIX} {}", env!("CARGO_PKG_VERSION")));
                    open.path = Some(file.clone());
                    open.untitled = 0;
                    open.history.mark_saved();
                }
                self.add_recent(&file);
                self.log(
                    Level::Info,
                    Source::App,
                    tr!("output.saved", path = file.display()),
                );
                true
            }
            Err(e) => {
                self.log(
                    Level::Error,
                    Source::App,
                    tr!("output.save_failed", path = path.display(), error = e),
                );
                false
            }
        }
    }

    /// Before New, Open, Close or quitting: when the document has unsaved
    /// edits, asks, as Flash does, whether to save them first (Save, Don't
    /// Save or Cancel). Save saves in place, or asks where for a new
    /// document, and goes on only once the document is saved. Returns
    /// whether to go on.
    pub fn confirm_discard(&mut self, frame: &eframe::Frame) -> bool {
        let Some(open) = self.doc.as_ref().filter(|d| d.dirty()) else {
            return true;
        };
        let (save, dont_save) = (tr!("dialog.save_button"), tr!("dialog.dont_save_button"));
        let answer = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title(tr!("app.name"))
            .set_description(tr!("dialog.unsaved", name = open.display_name()))
            .set_buttons(rfd::MessageButtons::YesNoCancelCustom(
                save.to_owned(),
                dont_save.to_owned(),
                tr!("dialog.cancel_button").to_owned(),
            ))
            .set_parent(frame)
            .show();
        match answer {
            rfd::MessageDialogResult::Custom(a) if a == dont_save => true,
            rfd::MessageDialogResult::Custom(a) if a == save => self.save_before_closing(frame),
            // Cancel, or the dialog closed without an answer.
            _ => false,
        }
    }

    /// The Save button of [`confirm_discard`](Self::confirm_discard).
    fn save_before_closing(&mut self, frame: &eframe::Frame) -> bool {
        if let Some(reason) = self.save_refusal() {
            self.show_save_refusal(&reason, frame);
            return false;
        }
        if let Some(target) = self.in_place_target() {
            return self.write_to(target);
        }
        let dir = self.dialog_dir();
        crate::dialogs::Dialogs::save_document_now(frame, dir.as_deref(), &self.save_name())
            .is_some_and(|path| self.save_as_to(&path))
    }

    // ----- --draw ----------------------------------------------------------

    /// Runs `--draw` operations, through [`apply`](Self::apply) as the
    /// tools do.
    pub fn run_draw_ops(&mut self, ops: Vec<DrawOp>) {
        for op in ops {
            let style = self.editor.style;
            match op {
                DrawOp::Rect(r) => self.draw(rect_shape(r, &style)),
                DrawOp::Oval(r) => self.draw(oval_shape(r, &style)),
                DrawOp::Line(a, b) => self.draw(line_shape(a, b, &style)),
                DrawOp::Pencil(points) => self.draw(smooth_shape(&simplify(&points, 1.0), &style)),
                DrawOp::Stroke(color, weight) => {
                    self.editor.style.stroke = color;
                    if let Some(w) = weight {
                        self.editor.style.weight = w;
                    }
                }
                DrawOp::Fill(color) => self.editor.style.fill = color,
                DrawOp::Select(p) => {
                    let hit = self.hit(p, 1.0);
                    self.apply(Command::Select(hit));
                }
                DrawOp::Move(dx, dy) => {
                    if let Some(target) = self.editor.selection {
                        self.apply(Command::Move {
                            target,
                            dx: snap(dx),
                            dy: snap(dy),
                        });
                    }
                }
                DrawOp::Delete => {
                    if let Some(target) = self.editor.selection {
                        self.apply(Command::Delete(target));
                    }
                }
                DrawOp::Deselect => {
                    self.apply(Command::Select(None));
                }
                DrawOp::Undo => {
                    self.undo();
                }
                DrawOp::Redo => {
                    self.redo();
                }
                DrawOp::Save(path) => {
                    self.save_to(&path);
                }
            }
        }
    }

    fn draw(&mut self, shape: Option<Shape>) {
        if let Some(shape) = shape {
            self.apply(Command::Draw(shape));
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    //! The editor on a workspace without a window (see the workspace's
    //! own tests): no player is ever made, so stage builds end in
    //! "players unavailable", which leaves the editing state to check.

    use std::path::PathBuf;
    use std::time::Duration;

    use eframe::egui;
    use jazari_preview::RenderMode;
    use jazari_publish::PublishOutput;
    use jazari_text::FontLibrary;
    use jazari_xfl::ImportReport;
    use jazari_xfl::model::{Document, DrawStyle, Rect};

    use super::*;
    use crate::jobs::{OpenedDoc, PublishOutcome, Purpose, prepare};
    use crate::paths::{DataDir, DataDirKind, tests::scratch};
    use crate::settings::Settings;
    use crate::workspace::{DevOptions, RenderInfo};

    pub(crate) fn workspace(name: &str) -> Workspace {
        let data = DataDir {
            dir: scratch(name),
            kind: DataDirKind::Env,
        };
        let render = RenderInfo {
            active: RenderMode::Cpu,
            forced: true,
            adapter: "test".into(),
            notes: Vec::new(),
            descriptors: None,
        };
        Workspace::new(
            egui::Context::default(),
            data,
            Settings::default(),
            render,
            DevOptions::default(),
        )
    }

    fn blank() -> OpenedDoc {
        prepare(
            Document::blank(),
            ImportReport::new(),
            FontLibrary::embedded_only(),
        )
    }

    /// A workspace with a new document installed.
    pub(crate) fn with_new(name: &str) -> Workspace {
        let mut ws = workspace(name);
        ws.install(None, blank(), Duration::ZERO);
        ws
    }

    pub(crate) fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
        rect_shape(Rect::new(x, y, x + w, y + h), &DrawStyle::default()).expect("visible")
    }

    pub(crate) fn elements(ws: &Workspace) -> &[Element] {
        &ws.doc.as_ref().expect("doc").doc.scenes[0].layers[0].frames[0].elements
    }

    fn warned(ws: &Workspace, text: &str) -> bool {
        ws.output
            .iter()
            .any(|e| e.level == Level::Warning && e.text == text)
    }

    fn finished() -> PublishOutcome {
        PublishOutcome::Finished(PublishOutput::default())
    }

    #[test]
    fn new_gives_a_blank_untitled_document() {
        let mut ws = with_new("edit-new");
        let open = ws.doc.as_ref().expect("installed");
        assert_eq!(open.display_name(), "Untitled-1");
        assert!(open.path.is_none() && !open.dirty());
        assert_eq!(ws.selected_layer, Some(0));
        assert!(ws.settings.recent.is_empty(), "nothing to reopen");
        assert_eq!(ws.publish_name(), "Untitled-1.swf");
        ws.install(None, blank(), Duration::ZERO);
        assert_eq!(
            ws.doc.as_ref().map(|d| d.display_name()).as_deref(),
            Some("Untitled-2")
        );
        let _ = std::fs::remove_dir_all(&ws.data.dir);
    }

    #[test]
    fn a_drawn_rectangle_lands_on_the_top_layers_keyframe_and_builds_fold() {
        let mut ws = with_new("edit-draw");
        assert!(ws.apply(Command::Draw(rect(10.0, 10.0, 50.0, 40.0))));
        assert_eq!(elements(&ws).len(), 1);
        assert_eq!(ws.stage.in_flight, Some(1));
        assert_eq!(ws.editor.overlay.len(), 1);
        assert!(ws.doc.as_ref().is_some_and(|d| d.dirty()));
        // A second edit during the build starts no build of its own.
        assert!(ws.apply(Command::Draw(rect(80.0, 10.0, 50.0, 40.0))));
        assert_eq!(ws.stage.in_flight, Some(1));
        assert_eq!(ws.doc.as_ref().map(|d| d.rev), Some(2));
        // The first build ends (without a player, in tests): the next one,
        // with both edits, starts.
        ws.published(Purpose::Stage, finished(), None, Duration::ZERO);
        assert_eq!(ws.stage.in_flight, Some(2));
        ws.published(Purpose::Stage, finished(), None, Duration::ZERO);
        assert_eq!(ws.stage.in_flight, None);
        let _ = std::fs::remove_dir_all(&ws.data.dir);
    }

    #[test]
    fn a_put_off_build_starts_when_due_and_not_before() {
        let mut ws = with_new("edit-build-due");
        assert!(ws.apply(Command::Draw(rect(10.0, 10.0, 50.0, 40.0))));
        assert_eq!(ws.stage.in_flight, Some(1));
        // Edits keep coming (as `edited` notes while a player is shown).
        let now = std::time::Instant::now();
        ws.stage.build_due = Some(now + Duration::from_millis(300));
        assert!(ws.apply(Command::Draw(rect(80.0, 10.0, 50.0, 40.0))));
        assert!(ws.busy(), "a screenshot waits for the build");
        // The running build ends: the next one waits for the pause.
        ws.published(Purpose::Stage, finished(), None, Duration::ZERO);
        assert_eq!(ws.stage.in_flight, None);
        ws.start_due_build(now);
        assert_eq!(ws.stage.in_flight, None, "not yet");
        ws.start_due_build(now + Duration::from_millis(300));
        assert_eq!(ws.stage.in_flight, Some(2));
        assert_eq!(ws.stage.build_due, None);
        let _ = std::fs::remove_dir_all(&ws.data.dir);
    }

    #[test]
    fn undo_redo_select_move_and_delete() {
        let mut ws = with_new("edit-undo");
        ws.apply(Command::Draw(rect(10.0, 10.0, 50.0, 40.0)));
        ws.apply(Command::Draw(rect(30.0, 30.0, 50.0, 40.0)));
        // The top-most object under the point is the second one.
        let hit = ws.hit(Pt::new(40.0, 40.0), 1.0).expect("hit");
        assert_eq!(hit.element, 1);
        assert_eq!(ws.hit(Pt::new(300.0, 300.0), 1.0), None);
        assert!(ws.apply(Command::Select(Some(hit))));
        assert_eq!(ws.visible_selection(), Some(hit));
        assert!(ws.apply(Command::Move {
            target: hit,
            dx: 5.0,
            dy: -2.5
        }));
        let moved = elements(&ws)[1].bounds().expect("bounds");
        assert!((moved.left - 34.5).abs() < 1e-9, "{moved:?}");
        // The arrow keys nudge it.
        assert!(ws.nudge(-1.0, 10.0));
        let nudged = elements(&ws)[1].bounds().expect("bounds");
        assert!((nudged.left - 33.5).abs() < 1e-9, "{nudged:?}");
        assert!(ws.undo());
        assert!(ws.apply(Command::Delete(hit)));
        assert!(!ws.nudge(1.0, 0.0), "nothing selected");
        assert_eq!(elements(&ws).len(), 1);
        assert_eq!(ws.editor.selection, None);

        assert!(ws.undo());
        assert_eq!(elements(&ws).len(), 2);
        assert_eq!(ws.editor.selection, Some(hit), "the selection comes back");
        assert!(ws.undo());
        let back = elements(&ws)[1].bounds().expect("bounds");
        assert!((back.left - 29.5).abs() < 1e-9, "{back:?}");
        assert!(ws.redo() && ws.redo());
        assert_eq!(elements(&ws).len(), 1);
        assert!(!ws.redo());
        while ws.undo() {}
        assert!(elements(&ws).is_empty());
        assert!(!ws.doc.as_ref().is_some_and(|d| d.dirty()));
        let _ = std::fs::remove_dir_all(&ws.data.dir);
    }

    #[test]
    fn locked_layers_symbol_views_and_as3_documents_refuse_edits() {
        let mut ws = with_new("edit-refuse");
        if let Some(open) = ws.doc.as_mut() {
            Arc::make_mut(&mut open.doc).scenes[0].layers[0].locked = true;
        }
        assert!(!ws.apply(Command::Draw(rect(0.0, 0.0, 10.0, 10.0))));
        assert!(warned(&ws, tr!("edit.layer_locked")));
        assert!(elements(&ws).is_empty());
        assert_eq!(ws.draw_target(), Err(Refusal::LayerLocked));

        ws.view = TimelineRef::Symbol("x".into());
        assert_eq!(ws.draw_target(), Err(Refusal::SymbolView));
        ws.view = TimelineRef::Scene(0);
        ws.frame = 5;
        if let Some(open) = ws.doc.as_mut() {
            Arc::make_mut(&mut open.doc).scenes[0].layers[0].locked = false;
        }
        assert_eq!(ws.draw_target(), Err(Refusal::NoKeyframe));

        let mut doc = Document::blank();
        doc.publish.actionscript_version = 3;
        let opened = prepare(doc, ImportReport::new(), FontLibrary::embedded_only());
        let mut as3 = workspace("edit-refuse-as3");
        as3.install(None, opened, Duration::ZERO);
        assert!(!as3.apply(Command::Draw(rect(0.0, 0.0, 10.0, 10.0))));
        assert!(warned(&as3, tr!("edit.as3")));
        let _ = std::fs::remove_dir_all(&ws.data.dir);
        let _ = std::fs::remove_dir_all(&as3.data.dir);
    }

    #[test]
    fn saved_documents_reopen_with_the_same_scenes() {
        let mut ws = with_new("edit-save");
        ws.run_draw_ops(
            crate::editing::script::parse_list(
                "fill:ff0000;stroke:0000ff,4;rect:40,40,200,120;oval:300,60,140,90;\
                 line:40,300,500,330;pencil:60,200,90,240,130,215,170,260",
            )
            .expect("valid"),
        );
        assert_eq!(elements(&ws).len(), 4);
        let dir = ws.data.dir.join("saved");
        std::fs::create_dir_all(&dir).expect("dir");
        for name in ["drawing.fla", "drawing.xfl"] {
            let target = dir.join(name);
            assert!(ws.save_to(&target), "{name}: {:?}", ws.output.iter().last());
            let open = ws.doc.as_ref().expect("doc");
            assert!(!open.dirty());
            let saved = open.path.clone().expect("a path now");
            let expected = if name.ends_with("xfl") {
                "drawing"
            } else {
                "drawing.fla"
            };
            assert_eq!(open.display_name(), expected);
            let (back, report) = jazari_xfl::open(&saved).expect("reopens");
            assert!(report.is_empty(), "{report:?}");
            assert_eq!(back.scenes, open.doc.scenes, "{name}");
            assert!(ws.save_refusal().is_none(), "our own file saves again");
        }
        assert!(dir.join("drawing").join("drawing.xfl").is_file());
        // Saving the folder again saves it in place, not in a folder in it.
        let stub = ws.doc.as_ref().and_then(|d| d.path.clone()).expect("path");
        ws.apply(Command::Draw(rect(5.0, 5.0, 10.0, 10.0)));
        assert!(ws.save_to(&stub));
        assert!(!dir.join("drawing").join("drawing").exists());
        let (back, _) = jazari_xfl::open(&stub).expect("reopens");
        assert_eq!(back.scenes[0].layers[0].frames[0].elements.len(), 5);
        assert!(
            ws.settings
                .recent
                .first()
                .is_some_and(|p| p.ends_with("drawing.xfl"))
        );
        let _ = std::fs::remove_dir_all(&ws.data.dir);
    }

    #[test]
    fn xfl_paths_name_their_folder() {
        let p = |s: &str| PathBuf::from(s);
        assert_eq!(folder_for(&p("/d/x/drawing.xfl")), p("/d/x/drawing"));
        assert_eq!(folder_for(&p("/d/drawing/drawing.xfl")), p("/d/drawing"));
        assert_eq!(
            save_target(&p("/nowhere/d/x/drawing.xfl")),
            SaveTarget::Folder(p("/nowhere/d/x/drawing"))
        );
        assert_eq!(
            save_target(&p("/nowhere/d/DOMDocument.xml")),
            SaveTarget::Folder(p("/nowhere/d"))
        );
        assert_eq!(
            save_target(&p("/nowhere/d/drawing")),
            SaveTarget::Fla(p("/nowhere/d/drawing.fla")),
            "a name without an extension is a .fla"
        );
        assert_eq!(
            save_target(&p("/nowhere/d/drawing.fla")),
            SaveTarget::Fla(p("/nowhere/d/drawing.fla"))
        );
    }

    /// Opens `path` from disk into a fresh workspace.
    fn opened(name: &str, path: &Path) -> Workspace {
        let (doc, report) = jazari_xfl::open(path).expect("opens");
        let mut ws = workspace(name);
        let opened = prepare(doc, report, FontLibrary::embedded_only());
        ws.install(Some(path.to_path_buf()), opened, Duration::ZERO);
        ws
    }

    fn shapes_in(path: &Path) -> usize {
        let (doc, _) = jazari_xfl::open(path).expect("reopens");
        doc.scenes[0].layers[0].frames[0].elements.len()
    }

    #[test]
    fn a_folder_saves_in_place_however_it_was_opened() {
        let mut ws = with_new("edit-save-in-place");
        ws.apply(Command::Draw(rect(10.0, 10.0, 50.0, 40.0)));
        let base = ws.data.dir.join("docs");
        std::fs::create_dir_all(&base).expect("dir");
        assert!(ws.save_to(&base.join("fold.xfl")));
        let fold = base.join("fold");
        // A new name typed in the folder is a new folder in it, not this
        // document; the folder's own stub is this document.
        assert_eq!(
            save_target(&fold.join("other.xfl")),
            SaveTarget::Folder(fold.join("other"))
        );
        assert_eq!(
            save_target(&fold.join("fold.xfl")),
            SaveTarget::Folder(fold.clone())
        );
        // A copy made in Explorer keeps the old stub name.
        let copy = base.join("fold - Copy");
        std::fs::create_dir_all(&copy).expect("dir");
        for name in ["DOMDocument.xml", "PublishSettings.xml", "fold.xfl"] {
            std::fs::copy(fold.join(name), copy.join(name)).expect("copy");
        }
        let cases = [
            ("dom", fold.join("DOMDocument.xml")),
            ("dir", fold.clone()),
            ("stub", fold.join("fold.xfl")),
            ("copy", copy.join("fold.xfl")),
        ];
        for (n, (case, path)) in cases.iter().enumerate() {
            let dir = path.parent().filter(|_| path.is_file()).unwrap_or(path);
            let mut doc = opened(&format!("edit-save-in-place-{case}"), path);
            assert_eq!(
                doc.selected_layer,
                Some(0),
                "{case}: drawing goes to layer 1"
            );
            let target = doc.in_place_target().expect("saves in place");
            assert_eq!(
                target,
                SaveTarget::Folder(std::path::absolute(dir).expect("absolute")),
                "{case}"
            );
            doc.apply(Command::Draw(rect(5.0, 5.0, 10.0, 10.0)));
            assert!(
                doc.write_to(target),
                "{case}: {:?}",
                doc.output.iter().last()
            );
            // `--draw save:` with the opened path saves the same folder.
            assert!(doc.save_to(path), "{case}");
            let stub = doc.doc.as_ref().and_then(|d| d.path.clone()).expect("path");
            assert_eq!(
                stub.parent(),
                Some(std::path::absolute(dir).unwrap().as_path())
            );
            assert_eq!(
                stub.file_name(),
                Some("fold.xfl".as_ref()),
                "{case}: one stub"
            );
            // The folder stays a folder that the stub and Flash read.
            let expected = if *case == "copy" { 2 } else { n + 2 };
            assert_eq!(shapes_in(&stub), expected, "{case}");
            assert_eq!(shapes_in(dir), expected, "{case}");
            assert!(
                !dir.join("fold").exists(),
                "{case}: no folder in the folder"
            );
            let _ = std::fs::remove_dir_all(&doc.data.dir);
        }
        assert!(!copy.join("fold - Copy.xfl").exists());
        let _ = std::fs::remove_dir_all(&ws.data.dir);
    }

    #[test]
    fn save_as_asks_before_replacing_a_drawing_folder() {
        let mut first = with_new("edit-save-replace");
        first.apply(Command::Draw(rect(10.0, 10.0, 50.0, 40.0)));
        let stub = first.data.dir.join("b.xfl");
        let target = save_target(&stub);
        assert_eq!(first.replaced_folder(&target), None, "nothing there yet");
        assert!(first.save_to(&stub));
        // The document's own folder is saved in place without a question.
        assert_eq!(first.replaced_folder(&target), None);
        assert_eq!(
            first.replaced_folder(&save_target(&first.data.dir.join("b"))),
            None
        );
        // Another document saved as "b.xfl" would replace it: the system
        // dialog only sees "b.xfl", which does not exist.
        let mut second = with_new("edit-save-replace-2");
        second.apply(Command::Draw(rect(5.0, 5.0, 20.0, 20.0)));
        let dir = std::path::absolute(first.data.dir.join("b")).expect("absolute");
        assert_eq!(second.replaced_folder(&target), Some(dir));
        assert_eq!(
            second.replaced_folder(&save_target(&second.data.dir.join("c.fla"))),
            None
        );
        let _ = std::fs::remove_dir_all(&first.data.dir);
        let _ = std::fs::remove_dir_all(&second.data.dir);
    }

    #[test]
    fn save_as_never_replaces_another_documents_folder() {
        let mut ws = with_new("edit-save-foreign");
        ws.apply(Command::Draw(rect(10.0, 10.0, 50.0, 40.0)));
        // A Flash document without library items: no LIBRARY folder.
        let lesson = ws.data.dir.join("lesson");
        std::fs::create_dir_all(&lesson).expect("dir");
        let flash = r#"<DOMDocument xmlns="http://ns.adobe.com/xfl/2008/" creatorInfo="Adobe Flash Professional CS5"/>"#;
        std::fs::write(lesson.join("DOMDocument.xml"), flash).expect("write");
        assert!(!ws.save_to(&ws.data.dir.join("lesson.xfl")));
        assert_eq!(
            std::fs::read_to_string(lesson.join("DOMDocument.xml")).expect("read"),
            flash
        );
        assert!(ws.doc.as_ref().is_some_and(|d| d.dirty()), "still unsaved");
        let _ = std::fs::remove_dir_all(&ws.data.dir);
    }

    #[test]
    fn an_edit_during_a_build_shares_the_library() {
        let mut doc = Document::blank();
        Arc::make_mut(&mut doc.library)
            .bitmaps
            .insert("photo".to_owned(), jazari_xfl::model::BitmapItem::default());
        let mut ws = workspace("edit-shared-library");
        let opened = prepare(doc, ImportReport::new(), FontLibrary::embedded_only());
        ws.install(None, opened, Duration::ZERO);
        // A build holds the document while the edit is made.
        let held = ws.doc.as_ref().map(|d| Arc::clone(&d.doc)).expect("doc");
        assert!(ws.apply(Command::Draw(rect(0.0, 0.0, 10.0, 10.0))));
        let now = &ws.doc.as_ref().expect("doc").doc;
        assert!(!Arc::ptr_eq(&held, now), "the held document is not changed");
        assert!(held.scenes[0].layers[0].frames[0].elements.is_empty());
        assert!(
            Arc::ptr_eq(&held.library, &now.library),
            "the library is not copied"
        );
        let _ = std::fs::remove_dir_all(&ws.data.dir);
    }

    #[test]
    fn deleting_cancels_a_drag_and_needs_the_shown_scene() {
        let mut ws = with_new("edit-delete-drag");
        for x in [10.0, 100.0, 200.0] {
            ws.apply(Command::Draw(rect(x, 10.0, 50.0, 40.0)));
        }
        let b = ws.hit(Pt::new(120.0, 20.0), 1.0).expect("B");
        let tool = crate::editing::Tool::Selection;
        let (gesture, _) = crate::editing::tool::press(tool, Pt::new(120.0, 20.0), Some(b), None);
        ws.editor.gesture = gesture;
        assert!(ws.apply(Command::Delete(b)));
        assert!(ws.editor.gesture.is_none(), "the drag ends with its object");
        // An object of a scene the stage does not show is not changed.
        let a = ws.hit(Pt::new(20.0, 20.0), 1.0).expect("A");
        ws.view = TimelineRef::Symbol("x".into());
        assert!(!ws.apply(Command::Delete(a)));
        ws.view = TimelineRef::Scene(0);
        // Nor one the playhead has left: the Delete key acts on what the
        // stage shows.
        ws.apply(Command::Select(Some(a)));
        ws.frame = 3;
        assert_eq!(ws.visible_selection(), None);
        assert_eq!(elements(&ws).len(), 2);
        let _ = std::fs::remove_dir_all(&ws.data.dir);
    }

    #[test]
    fn an_opened_flash_document_refuses_save() {
        let mut ws = workspace("edit-save-refused");
        let mut doc = Document::blank();
        doc.source.container = ContainerKind::Zip;
        doc.source.path = PathBuf::from("/docs/lesson.fla");
        let opened = prepare(doc, ImportReport::new(), FontLibrary::embedded_only());
        ws.install(
            Some(PathBuf::from("/docs/lesson.fla")),
            opened,
            Duration::ZERO,
        );
        assert_eq!(
            ws.save_refusal().as_deref(),
            Some(tr!("save.opened_refused"))
        );
        assert!(!ws.save_to(&ws.data.dir.join("x.fla")));
        assert!(!ws.data.dir.join("x.fla").exists());
        // Edits are still allowed; only saving is not.
        assert!(ws.apply(Command::Draw(rect(0.0, 0.0, 10.0, 10.0))));
        let _ = std::fs::remove_dir_all(&ws.data.dir);
    }

    #[test]
    fn draw_operations_are_applied_once_the_document_is_installed() {
        let mut ws = workspace("edit-draw-ops");
        ws.dev.draw_ops = crate::editing::script::parse_list(
            "rect:40,40,200,120;rect:100,100,50,50;select:120,120;move:30,30;undo;redo;\
             select:45,45;delete;deselect",
        )
        .expect("valid");
        ws.install(None, blank(), Duration::ZERO);
        assert!(ws.dev.draw_ops.is_empty(), "taken once");
        let left = elements(&ws);
        assert_eq!(left.len(), 1);
        let b = left[0].bounds().expect("bounds");
        assert!(
            (b.left - 129.5).abs() < 1e-9,
            "the moved square stays: {b:?}"
        );
        assert_eq!(ws.editor.selection, None);
        let _ = std::fs::remove_dir_all(&ws.data.dir);
    }
}
