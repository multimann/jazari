//! Timelines, layers, keyframes and tweens.

use super::{Element, Pt, Rgba};

/// A timeline: a scene of the document or the timeline of a symbol.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Timeline {
    /// `DOMTimeline@name` (the scene name, or the symbol's timeline name).
    pub name: String,
    /// Layers in XFL order: index 0 is the **top** layer.
    pub layers: Vec<Layer>,
}

impl Timeline {
    /// Creates an empty timeline.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            layers: Vec::new(),
        }
    }

    /// Number of frames: the end of the longest layer, counting every layer
    /// kind (guide layers included, as the Flash timeline does). Zero for a
    /// timeline without frames.
    pub fn frame_count(&self) -> u32 {
        self.layers
            .iter()
            .map(Layer::frame_count)
            .max()
            .unwrap_or(0)
    }

    /// The index of the motion guide layer that guides layer `layer`: its
    /// parent when that is a [`LayerKind::Guide`] layer, or the first guide
    /// up a chain of folders. `None` for a layer that is not
    /// [`LayerKind::Normal`] (a mask, a guide, a folder), for an unguided or
    /// masked layer, and for a broken or cyclic chain.
    ///
    /// The classic tweens of a guided layer follow the stroked path of the
    /// guide's keyframe at each tween's first frame
    /// (`tests/fixtures/MANIFEST.md`, "How Flash 8 publishes motion guides").
    pub fn guide_of(&self, layer: usize) -> Option<usize> {
        if self.layers.get(layer)?.kind != LayerKind::Normal {
            return None;
        }
        let mut parent = self.layers[layer].parent;
        // Each step moves to another layer, so a damaged (cyclic) chain ends.
        for _ in 0..self.layers.len() {
            let p = parent?;
            let up = self.layers.get(p)?;
            match up.kind {
                LayerKind::Guide => return Some(p),
                LayerKind::Folder => parent = up.parent,
                _ => return None,
            }
        }
        None
    }
}

/// A layer of a timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    /// `DOMLayer@name`.
    pub name: String,
    /// Layer type.
    pub kind: LayerKind,
    /// `parentLayerIndex`: index, in the same timeline's `layers`, of the
    /// mask, guide or folder layer this layer belongs to. Walk the chain
    /// through folders to find the effective mask or guide.
    pub parent: Option<usize>,
    /// `visible` (default true).
    pub visible: bool,
    /// `locked` (editor state).
    pub locked: bool,
    /// `outline` (editor state: show as outlines).
    pub outline: bool,
    /// The layer's outline colour in the editor.
    pub color: Rgba,
    /// Keyframe spans, sorted by [`Frame::index`], without overlaps. Gaps are
    /// allowed and show nothing.
    pub frames: Vec<Frame>,
}

impl Default for Layer {
    /// A visible, unlocked normal layer without frames.
    fn default() -> Self {
        Self {
            name: String::new(),
            kind: LayerKind::Normal,
            parent: None,
            visible: true,
            locked: false,
            outline: false,
            color: Rgba::BLACK,
            frames: Vec::new(),
        }
    }
}

impl Layer {
    /// The keyframe span that contains frame `i` (0-based), or `None` when
    /// `i` falls in a gap or past the end of the layer.
    pub fn frame_at(&self, i: u32) -> Option<&Frame> {
        self.keyframe_index_at(i).map(|k| &self.frames[k])
    }

    /// Index into [`Layer::frames`] of the span that contains frame `i`.
    pub fn keyframe_index_at(&self, i: u32) -> Option<usize> {
        // Number of spans that start at or before `i`; the candidate is the
        // last of them.
        let starts_before = self.frames.partition_point(|f| f.index <= i);
        let k = starts_before.checked_sub(1)?;
        self.frames[k].contains(i).then_some(k)
    }

    /// Number of frames in this layer: the end of its last span.
    pub fn frame_count(&self) -> u32 {
        self.frames.iter().map(Frame::end).max().unwrap_or(0)
    }
}

/// The type of a layer.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum LayerKind {
    /// An ordinary layer (it may still be masked or guided via `parent`).
    #[default]
    Normal,
    /// A guide layer: never published.
    Guide,
    /// A mask layer: its content clips the layers whose `parent` points here.
    Mask,
    /// A layer folder: has no frames of its own.
    Folder,
    /// Any other `layerType` (for example Animate's `camera`), kept verbatim.
    /// The reader adds a warning.
    Other(String),
}

/// A keyframe and the span of frames it covers: `[index, index + duration)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// 0-based first frame of the span (`DOMFrame@index`).
    pub index: u32,
    /// Number of frames in the span (`DOMFrame@duration`, default 1).
    pub duration: u32,
    /// Frame label, if any.
    pub label: Option<FrameLabel>,
    /// Frame script (CR and CRLF normalised to LF), if any.
    pub script: Option<String>,
    /// Tween from this keyframe to the next one.
    pub tween: Tween,
    /// Elements in XFL order: index 0 is the **bottom** of the layer's stack.
    /// Empty for a blank keyframe.
    pub elements: Vec<Element>,
}

impl Default for Frame {
    /// A one-frame blank keyframe at index 0.
    fn default() -> Self {
        Self {
            index: 0,
            duration: 1,
            label: None,
            script: None,
            tween: Tween::None,
            elements: Vec::new(),
        }
    }
}

impl Frame {
    /// One past the last frame of the span (`index + duration`, saturating).
    pub fn end(&self) -> u32 {
        self.index.saturating_add(self.duration)
    }

    /// Whether frame `i` lies in this span.
    pub fn contains(&self, i: u32) -> bool {
        i >= self.index && i < self.end()
    }
}

/// A frame label.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct FrameLabel {
    /// The label text (`DOMFrame@name`).
    pub name: String,
    /// `labelType`.
    pub kind: LabelKind,
}

/// The type of a frame label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LabelKind {
    /// A frame label, published as FrameLabel.
    #[default]
    Name,
    /// A comment: never published.
    Comment,
    /// A named anchor (published as a FrameLabel with the anchor flag).
    Anchor,
}

/// The tween that starts on a keyframe.
///
/// Derive it from `tweenType` and the explicit attributes only; `keyMode` is
/// opaque and must not be used for tween semantics.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Tween {
    /// No tween.
    #[default]
    None,
    /// Classic motion tween.
    Motion(MotionTween),
    /// Shape tween.
    Shape(ShapeTween),
    /// Any other `tweenType` (`motion object`, `IK pose`), kept verbatim.
    /// The reader adds a warning.
    Other(String),
}

/// Parameters of a classic motion tween.
#[derive(Debug, Clone, PartialEq)]
pub struct MotionTween {
    /// `acceleration` exactly as written, −100..100.
    ///
    /// The sign convention is not settled: the schema says −100 is the IDE's
    /// ease out 100, fla-viewer says negative is ease in (see
    /// `docs/research/xfl-format.md`). One fact is known: in the `tweens`
    /// fixture (Flash 8, converted by JPEXS) the IDE's ease −100, which
    /// starts slowly in the SWF Flash 8 published, is written
    /// `acceleration="100"`. Calibrate the curve against that SWF.
    pub ease: f64,
    /// Custom ease curve (`hasCustomEase`): points in 0..1, a piecewise cubic
    /// Bézier of 3n+1 points. `None` when the simple ease applies.
    pub custom_ease: Option<Vec<[f64; 2]>>,
    /// `motionTweenRotate` (absent is read as [`RotateMode::None`], the
    /// schema default; `keyMode` is never consulted).
    pub rotate: RotateMode,
    /// `motionTweenRotateTimes`: extra whole turns.
    pub rotate_times: u32,
    /// `motionTweenScale`: interpolate scale.
    pub scale: bool,
    /// `motionTweenOrientToPath`.
    pub orient_to_path: bool,
    /// `motionTweenSync`: synchronise graphic symbol frames.
    pub sync: bool,
    /// `motionTweenSnap`: snap to a motion guide.
    pub snap: bool,
}

impl Default for MotionTween {
    /// A new classic tween as the Flash IDE creates it: no ease, no rotation,
    /// scale on.
    fn default() -> Self {
        Self {
            ease: 0.0,
            custom_ease: None,
            rotate: RotateMode::None,
            rotate_times: 0,
            scale: true,
            orient_to_path: false,
            sync: false,
            snap: false,
        }
    }
}

/// `motionTweenRotate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RotateMode {
    /// Turn the short way round.
    Auto,
    /// No rotation beyond what the matrices imply (the schema default).
    #[default]
    None,
    /// Turn clockwise, plus `rotate_times` whole turns.
    Clockwise,
    /// Turn counter-clockwise, plus `rotate_times` whole turns.
    CounterClockwise,
}

/// Parameters of a shape tween.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeTween {
    /// The keyframe's `acceleration` exactly as written, −100..100, with the
    /// same sign convention as [`MotionTween::ease`] (JPEXS writes the IDE's
    /// ease −100 as `100`). `MorphShape@acceleration` is not used: JPEXS
    /// always writes 0 there and Animate leaves it out.
    pub ease: f64,
    /// Custom ease curve (`hasCustomEase`), read as for motion tweens.
    pub custom_ease: Option<Vec<[f64; 2]>>,
    /// `shapeTweenBlend` (`distributive` or `angular`). It only steers how
    /// the authoring tool computes [`ShapeTween::morph`].
    pub blend: String,
    /// The start/end correspondence the authoring tool stored with the
    /// tween (`<MorphShape>`), or `None` when the keyframe has none (or it
    /// could not be read).
    pub morph: Option<MorphShape>,
}

impl Default for ShapeTween {
    fn default() -> Self {
        Self {
            ease: 0.0,
            custom_ease: None,
            blend: "distributive".to_owned(),
            morph: None,
        }
    }
}

/// The correspondence between the start and end shapes of a shape tween,
/// as Flash or Animate computed it (`<MorphShape>`).
///
/// **Units.** Points are twips here. In the XFL a `MorphShape` point is
/// written `"x, y"` in the edge number syntax (decimal or `#` 24.8 hex),
/// but the value is a twip count divided by 256: `#FFFFFE.0C` is −500
/// twips. JPEXS output and an Animate CC save both measure that way
/// (`tests/fixtures/MANIFEST.md`, shape tweens), so the research note that
/// calls them twips (F34) is off by a factor of 256. Hint points are read
/// as plain edge numbers (twips), which is unverified.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MorphShape {
    /// `morphSegments`, in order: one contour each.
    pub segments: Vec<MorphSegment>,
    /// `morphHintsList`: shape hints, in order.
    pub hints: Vec<MorphHint>,
}

/// One contour of a shape tween (`MorphSegment`): where the pen starts on
/// each shape, then pairs of edges drawn from there.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MorphSegment {
    /// `startPointA`: the start of the contour on the start shape (twips).
    pub start_a: Pt,
    /// `startPointB`: the start of the contour on the end shape (twips).
    pub start_b: Pt,
    /// `fillIndex1` and `fillIndex2` as written; −1 (the default) means no
    /// fill, so the contour is a stroke. The numbers index the authoring
    /// tool's own style table, which the XFL does not contain (JPEXS and
    /// Animate number it differently).
    pub fill_index: [i32; 2],
    /// `strokeIndex1` and `strokeIndex2` as written (−1 by default).
    pub stroke_index: [i32; 2],
    /// `MorphCurves`: edge pairs, each drawn from the end of the previous.
    pub curves: Vec<MorphCurve>,
}

impl MorphSegment {
    /// Whether the contour is a fill (rather than a stroke).
    pub fn is_fill(&self) -> bool {
        self.fill_index.iter().any(|&i| i >= 0)
    }
}

/// One edge pair of a shape tween (`MorphCurves`), in twips: a quadratic
/// curve on the start shape and one on the end shape. A straight edge has
/// its control point on the chord.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MorphCurve {
    /// `controlPointA`.
    pub control_a: Pt,
    /// `anchorPointA`: the end of the start-shape edge.
    pub anchor_a: Pt,
    /// `controlPointB`.
    pub control_b: Pt,
    /// `anchorPointB`: the end of the end-shape edge.
    pub anchor_b: Pt,
    /// `isLine` as written. `true` has only been seen when both edges are
    /// straight, while many straight pairs say `false`, so it decides
    /// nothing.
    pub is_line: bool,
}

/// A shape hint (`MorphHint`): a point of the start shape that must become
/// a point of the end shape (twips, unverified).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MorphHint {
    /// `startPoint`.
    pub start: Pt,
    /// `endPoint`.
    pub end: Pt,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(index: u32, duration: u32) -> Frame {
        Frame {
            index,
            duration,
            ..Frame::default()
        }
    }

    fn layer(frames: Vec<Frame>) -> Layer {
        Layer {
            frames,
            ..Layer::default()
        }
    }

    #[test]
    fn frame_at_finds_the_containing_span() {
        let l = layer(vec![span(0, 5), span(5, 1), span(10, 3)]);
        assert_eq!(l.frame_at(0).map(|f| f.index), Some(0));
        assert_eq!(l.frame_at(4).map(|f| f.index), Some(0));
        assert_eq!(l.frame_at(5).map(|f| f.index), Some(5));
        assert_eq!(l.frame_at(6), None, "gap between spans");
        assert_eq!(l.frame_at(12).map(|f| f.index), Some(10));
        assert_eq!(l.frame_at(13), None, "past the end");
        assert_eq!(l.keyframe_index_at(11), Some(2));
    }

    #[test]
    fn frame_at_on_empty_layer_or_before_first_span() {
        assert_eq!(layer(Vec::new()).frame_at(0), None);
        assert_eq!(layer(vec![span(3, 2)]).frame_at(1), None);
    }

    #[test]
    fn frame_count_is_the_longest_layer() {
        let mut t = Timeline::new("Scene 1");
        assert_eq!(t.frame_count(), 0);
        t.layers.push(layer(vec![span(0, 5)]));
        t.layers.push(layer(vec![span(0, 2), span(2, 18)]));
        t.layers.push(layer(Vec::new()));
        assert_eq!(t.frame_count(), 20);
    }

    #[test]
    fn guide_of_follows_folders_and_stops_on_broken_chains() {
        let mut t = Timeline::new("t");
        let kind = |kind: LayerKind, parent: Option<usize>| Layer {
            kind,
            parent,
            ..Layer::default()
        };
        t.layers = vec![
            kind(LayerKind::Guide, None),      // 0
            kind(LayerKind::Normal, Some(0)),  // 1: guided
            kind(LayerKind::Folder, Some(0)),  // 2: a folder in the guide
            kind(LayerKind::Normal, Some(2)),  // 3: guided through it
            kind(LayerKind::Mask, None),       // 4
            kind(LayerKind::Normal, Some(4)),  // 5: masked
            kind(LayerKind::Normal, Some(99)), // 6: out of range
            kind(LayerKind::Folder, Some(8)),  // 7: a cycle of folders
            kind(LayerKind::Folder, Some(7)),  // 8
            kind(LayerKind::Normal, Some(7)),  // 9: in the cycle
            kind(LayerKind::Mask, Some(0)),    // 10: a mask is never guided
            kind(LayerKind::Normal, None),     // 11: unguided
        ];
        let found: Vec<Option<usize>> = (0..13).map(|i| t.guide_of(i)).collect();
        assert_eq!(
            found,
            [
                None,
                Some(0),
                None,
                Some(0),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None
            ]
        );
    }

    #[test]
    fn frame_end_saturates() {
        let f = span(u32::MAX - 1, 10);
        assert_eq!(f.end(), u32::MAX);
        assert!(f.contains(u32::MAX - 1));
    }
}
