# Al-Jazari architecture (milestone 1)

This document is the contract the code is built against. The research behind it
lives in `docs/research/*.md`: each file is a researcher's report checked line
by line by a second agent. Where a correction is given, it overrides the claim.
Read the file for your area before writing code.

## 1. Milestone 1 scope

A vertical slice through every layer of the tool:

1. **Open** an XFL document: an uncompressed folder (`DOMDocument.xml`, or the
   `*.xfl` stub inside it) or a CS5+ `.fla` ZIP. Pre-CS5 binary FLA (OLE2 magic
   `D0 CF 11 E0`) is refused with a message suggesting JPEXS FLA Convert.
2. **Show** it: the stage at any frame, a timeline with layers, frames,
   keyframes and tweens, the library, document and frame properties, frame
   scripts (read-only), and an Output panel.
3. **Compile** ActionScript 2 frame scripts, button `on()` handlers and
   `onClipEvent()` handlers with Rascal behind our own front-end.
4. **Publish** a SWF version 8 file (zlib `CWS`).
5. **Test Movie**: run the published SWF in an embedded Ruffle player with
   `trace()` output in the Output panel.
6. **GPU/CPU switch** in settings: the same wgpu renderer on a hardware
   adapter or on a software one (WARP on Windows, lavapipe/llvmpipe on Linux).
   It takes effect after a restart.
7. **Static text, including Arabic**, is shaped and laid out by us and
   published as glyph runs (DefineFont3 + DefineText), so it renders correctly
   in Flash Player 8 and in Ruffle.

Out of scope for M1 (warn, never crash): editing tools, saving XFL, motion
guides (added after M1, below), sounds, video, camera/layer depth, IK,
Arabic in dynamic/input text, AS2
classes from external `.as` files (best effort), and ActionScript 3 as a
language. Scene gotos are resolved at compile time as Flash 8 does (section
6, Scenes); computed frames (`gotoAndPlay(expr)`) carry the scene bias, and
Flash 8 compiles the same bytes (`tools/oracle/fixtures/as3-runtime/RESULTS.md`,
answer 4).

Added after M1: shape tweens, published as Flash 8 publishes them (section 6,
Shape tweens), the reading of real Flash CC and Animate files (section 5,
Real Flash CC and Animate files), classic tweens along motion guides
(section 6, Motion guides), and the translation of ActionScript 3 frame
scripts (section 14). AS3 is still not a supported language: an Animate
document whose `ActionScriptVersion` is 3 has its snippet-style frame
scripts translated to AS2 when it is published (the CLI) or opened (the
app), and is published as SWF 8 with no ActionScript 3 in it; class code
and anything else the translator does not know is reported, and AS3 is
never edited.
`jazari-publish` on its own does not translate: given an AS3 document, it
compiles the frame scripts that parse as AS2 and skips the others under one
summary diagnostic.

## 2. Hard constraints

- **Windows 11 and Linux** (Ubuntu 24.04, Mint 22). CI later on
  `windows-latest` and `ubuntu-24.04`.
- **Portable**: a single executable; no installer; no runtime dependency
  beyond the standard desktop system libraries (no Java, no WebView, no VC++
  redistributable: Windows builds use `+crt-static`). Fonts and other assets
  are embedded with `include_bytes!`. Settings and layout live in `JazariData/`
  next to the executable when that is writable. Otherwise they go in the
  platform config dir (`dirs::config_dir()/Al-Jazari`). The `JAZARI_HOME`
  environment variable overrides both.
- **Never put GPU load on the development machine** (its UPS cuts power).
  Every test, tool and agent run uses the software adapter. The app honours
  `JAZARI_FORCE_CPU=1`: CPU mode is forced, the GPU option is disabled in the
  UI, and the flag is never overwritten in saved settings. The machine-local
  `C:\dev\rust\cargo\config.toml` sets it in `[env]`.
- **ASCII paths only** for the checkout, `CARGO_HOME` and target dirs: Ruffle's
  build script passes paths to `java`.
- **Licensing**: our code is public domain (Unlicense). Vendored third-party
  code keeps its licence and notices (`vendor/*/LICENSE*`). Release bundles
  must ship `THIRD-PARTY-LICENSES` (generated later with cargo-about) and the
  OFL text for embedded fonts.

## 3. Build environment

| Item | Value |
|---|---|
| Rust | stable 1.99.1, `CARGO_HOME=C:\dev\rust\cargo`, `RUSTUP_HOME=C:\dev\rust\rustup` |
| Java (build only) | `C:\Program Files\Eclipse Adoptium\jdk-21.0.12.101-hotspot\bin` on `PATH` (Ruffle ignores `JAVA_HOME`) |
| C++ | VS 2022 Build Tools |
| Env scripts | `tools/env.sh` (Git Bash) and `tools/env.ps1` set all of the above |

Agent shells do not inherit an up-to-date `PATH`, so source the env script
first. The dev profile optimises dependencies (`[profile.dev.package."*"]
opt-level = 2`), so Ruffle is usable in debug builds. Our crates stay at
opt-level 0. `panic = "unwind"` everywhere, because the AS2 compiler and
Ruffle are wrapped in `catch_unwind`.

## 4. Workspace layout

```
Cargo.toml                 workspace, [workspace.dependencies], [patch.crates-io]
crates/
  jazari-xfl/              XFL reader + document model (no swf, no GUI)
  jazari-as2/              AS2 front-end over Rascal: handlers, diagnostics, panics
  jazari-text/             fonts, shaping (harfrust), bidi, line breaking, outlines
  jazari-publish/          Document -> SWF8 bytes (release build and stage build)
  jazari-preview/          Ruffle embedding: shared-device player, offscreen renderer
  jazari-app/              eframe GUI, binary name `jazari`
  jazari-cli/              binary `jazari-cli`: dump, publish, render, compare
vendor/rascal/             Rascal 0.3.6 (MIT OR Apache-2.0), patched by us
vendor/egui-wgpu/          egui-wgpu 0.36.2 (MIT OR Apache-2.0), patched by us
assets/fonts/              embedded OFL fonts + OFL.txt
tests/fixtures/<name>/     Flash 8 oracle fixtures: <name>.fla, flash8.swf, xfl/
tools/                     env scripts, oracle (JSFL) helpers
docs/                      this file, research notes
```

Dependency direction: `xfl` ← `publish` → `as2`, `text`; `preview` depends on
Ruffle only; `app` and `cli` depend on everything. `publish` must never depend
on Ruffle: it stays fast to build and test.

### Pinned dependencies

- Ruffle git `https://github.com/ruffle-rs/ruffle`, rev
  `07d3e430631333f80f754df01a968bdcd80d98c5`:
  - `ruffle_core` with features `default_font`, `audio`, `mp3`, `nellymoser`;
  - `ruffle_render_wgpu`;
  - `ruffle_render`.
  - Do not use `ruffle_frontend_utils` (reqwest/OpenSSL) or `ruffle_desktop`.
- `swf` from the same git rev, plus `[patch.crates-io] swf = { git, rev }`, so
  Rascal, `jazari-publish` and `ruffle_core` share one copy of the crate.
- `rascal = "=0.3.6"`, patched to `vendor/rascal` through `[patch.crates-io]`.
- `egui-wgpu` 0.36.2 (eframe's), patched to `vendor/egui-wgpu` through
  `[patch.crates-io]`: CPU mode draws the UI with a sampler-free shader
  (`vendor/egui-wgpu/PATCHES.md`).
- `eframe = "0.36.2"` (wgpu 30, matching Ruffle's lock), `egui_dock = "0.21.1"`,
  `rfd = { version = "0.17.2", default-features = false, features = ["xdg-portal", "wayland"] }`,
  `dirs = "6"`, `serde`, `toml`.
- `quick-xml = "0.37"`, `zip = { version = "9", default-features = false, features = ["deflate"] }`,
  `flate2 = "1"`.
- Text: `harfrust = "=0.12.0"`, `skrifa = "0.44"`, `fontdb = "0.24"`,
  `unicode-bidi = "0.3.18"`, `unicode-linebreak = "0.1.5"`,
  `unicode-script = "0.5"`, `kurbo = "0.13"`.
- Errors and logging: `thiserror`, `anyhow` (binaries only), `log`, `tracing`.

Seed `Cargo.lock` from Ruffle's lock where versions overlap. Never let two
`wgpu` versions into the tree: check with `cargo tree -i wgpu`.

## 5. Document model (`jazari-xfl::model`)

The model is the in-memory authoring document. Coordinates are **pixels as
`f64`**, except shape edges, which keep **twips as `f64`**, because XFL edge
numbers are twips and may be fractional. Layer order follows XFL: index 0 is the
top layer.

```rust
pub struct Document {
    pub width: f64, pub height: f64,          // px
    pub frame_rate: f64,
    pub background: Rgba,
    pub xfl_version: String,
    pub scenes: Vec<Timeline>,                // one per DOMTimeline, in order
    pub library: Arc<Library>,                // shared by copies: an edit or build never copies it
    pub publish: PublishSettings,             // from PublishSettings.xml, with defaults
    pub source: SourceInfo,                   // path, container kind, base dir for #include
}
pub struct Library {
    pub symbols: IndexMap<String, Symbol>,    // key = DOMSymbolItem@name (full path "folder/Name")
    pub bitmaps: IndexMap<String, BitmapItem>,
    pub fonts: IndexMap<String, FontItem>,
    pub folders: Vec<String>,
}
pub struct Symbol { pub name: String, pub kind: SymbolKind, pub timeline: Timeline,
                    pub linkage: Option<Linkage>, pub scale9: Option<Rect> }
pub enum SymbolKind { MovieClip, Graphic, Button }
pub struct Linkage { pub identifier: String, pub export_for_as: bool,
                     pub export_in_first_frame: bool, pub class_name: Option<String> }
pub struct Timeline { pub name: String, pub layers: Vec<Layer> }
pub struct Layer {
    pub name: String, pub kind: LayerKind, pub parent: Option<usize>,  // parentLayerIndex
    pub visible: bool, pub locked: bool, pub outline: bool, pub color: Rgba,
    pub frames: Vec<Frame>,                  // keyframe spans, sorted by index
}
pub enum LayerKind { Normal, Guide, Mask, Folder, Other(String) }      // camera etc. -> Other + warning
pub struct Frame {
    pub index: u32, pub duration: u32,
    pub label: Option<FrameLabel>,           // name + LabelKind {Name, Comment, Anchor}
    pub script: Option<String>,
    pub tween: Tween,
    pub elements: Vec<Element>,              // index 0 = bottom of the layer's stack (XFL order)
}
pub enum Tween { None, Motion(MotionTween), Shape(ShapeTween), Other(String) }
pub struct MotionTween { pub ease: f64 /* -100..100 */, pub custom_ease: Option<Vec<[f64; 2]>>,
                         pub rotate: RotateMode, pub rotate_times: u32, pub scale: bool,
                         pub orient_to_path: bool, pub sync: bool, pub snap: bool }
pub enum RotateMode { Auto, None, Clockwise, CounterClockwise }
pub struct ShapeTween { pub ease: f64 /* raw XFL, as MotionTween::ease */,
                        pub custom_ease: Option<Vec<[f64; 2]>>, pub blend: String,
                        pub morph: Option<MorphShape> }   // <MorphShape>: the stored correspondence
pub struct MorphShape { pub segments: Vec<MorphSegment>, pub hints: Vec<MorphHint> }
pub struct MorphSegment { pub start_a: Pt, pub start_b: Pt,          // twips (XFL value x 256)
                          pub fill_index: [i32; 2], pub stroke_index: [i32; 2],  // as written, -1 = none
                          pub curves: Vec<MorphCurve> }
pub struct MorphCurve { pub control_a: Pt, pub anchor_a: Pt, pub control_b: Pt, pub anchor_b: Pt,
                        pub is_line: bool }
pub struct MorphHint { pub start: Pt, pub end: Pt }                 // read as plain twips (unverified)
pub enum Element {
    Shape(Shape), Group(Group), Instance(SymbolInstance), Bitmap(BitmapInstance),
    Text(TextElement), Unsupported { tag: String },
}
pub struct Shape { pub matrix: Matrix, pub fills: Vec<FillStyle>, pub strokes: Vec<StrokeStyle>,
                   pub edges: Vec<Edge>, pub is_drawing_object: bool }
pub struct Edge { pub fill0: u32, pub fill1: u32, pub stroke: u32,   // 1-based, 0 = none
                  pub path: Vec<PathCmd> }                            // twips
pub enum PathCmd { MoveTo(Pt), LineTo(Pt), QuadTo(Pt, Pt) }
pub enum FillStyle { Solid(Rgba), Linear(Gradient), Radial(Gradient), Bitmap(BitmapFill) }
pub struct Gradient { pub matrix: Matrix, pub stops: Vec<GradientStop>, pub spread: Spread,
                      pub interpolation: Interp, pub focal_point: f64 }
pub struct StrokeStyle { pub weight: f64, pub fill: FillStyle, pub caps: Caps, pub joints: Joints,
                         pub miter_limit: f64, pub scale_mode: ScaleMode, pub pixel_hinting: bool,
                         pub hairline: bool, pub kind: String /* "SolidStroke", others -> warn */ }
pub struct Group { pub matrix: Option<Matrix>, pub members: Vec<Element> }
pub struct SymbolInstance {
    pub library_item: String, pub kind: SymbolKind, pub name: Option<String>,
    pub matrix: Matrix, pub transformation_point: Pt,
    pub color: ColorEffect,                   // normalised: mult[4] (0..1+), add[4] (-255..255)
    pub filters: Vec<Filter>, pub blend_mode: BlendMode, pub cache_as_bitmap: bool,
    pub graphic: Option<GraphicPlayback>,     // loop / play once / single frame + first_frame
    pub track_as_menu: bool,
    pub script: Option<String>,               // on()/onClipEvent() source, split by jazari-as2
}
pub struct BitmapInstance { pub library_item: String, pub matrix: Matrix }
pub struct BitmapItem { pub name: String, pub width: u32, pub height: u32,
                        pub data: BitmapData, pub smoothing: bool, pub linkage: Option<Linkage> }
pub enum BitmapData { Rgba { premultiplied: bool, pixels: Vec<u8> }, Jpeg { bytes: Vec<u8>, alpha: Option<Vec<u8>> } }
pub struct TextElement {
    pub kind: TextKind,                       // Static, Dynamic, Input
    pub matrix: Matrix, pub left: f64, pub width: f64, pub height: f64,
    pub runs: Vec<TextRun>, pub auto_expand: bool, pub line_type: LineType,
    pub selectable: bool, pub name: Option<String>, pub variable: Option<String>,
    pub max_chars: Option<u32>, pub border: bool, pub orientation: String,
}
pub struct TextRun { pub text: String, pub attrs: TextAttrs }
pub struct TextAttrs { pub face: String, pub size: f64 /* pt */, pub fill: Rgba,
                       pub align: Align, pub indent: f64, pub left_margin: f64, pub right_margin: f64,
                       pub line_spacing: f64, pub letter_spacing: f64, pub auto_kern: bool,
                       pub url: Option<String>, pub target: Option<String> }
pub struct Matrix { pub a: f64, pub b: f64, pub c: f64, pub d: f64, pub tx: f64, pub ty: f64 }  // tx/ty px
pub struct Rgba { pub r: u8, pub g: u8, pub b: u8, pub a: u8 }
```

The reader returns `(Document, ImportReport)`. `ImportReport` lists warnings
with a location (file, scene/symbol, layer, frame and element path) and a
kind; `WarningKind::Info` marks entries where nothing the document shows was
lost, and the app and the CLI show those at Info level. It never aborts on
unknown content: unknown elements become `Element::Unsupported`, unknown
layer types `LayerKind::Other`, unknown tweens `Tween::Other`. `keyMode` is
opaque: derive tween semantics from `tweenType` and explicit attributes
only, with one exception: an absent `motionTweenRotate` is *auto* when
`keyMode` has bit `0x0400` and *none* otherwise (Flash CC leaves out its
default, auto; JPEXS always writes the attribute). Bitmaps from `bin/*.dat`
are decoded per JPEXS's format, including the versioned lossless header (see
`docs/research/xfl-format.md`, corrections F24 and the missed point about
`.dat` versions).

- **Edges.** The `edges` attribute holds the quadratic path that Flash
  publishes. An `<Edge>` with only a `cubics` attribute (Animate's editor
  copy of a cubic curve; the grammar is in `reader/edges/cubics.rs`) is
  decoded too. Animate's own quadratic list after the cubic (`q` = a point
  on the curve, `Q` = a control point) is used, with its ends snapped to the
  cubic's within 1 twip; when it is missing or inconsistent, our own
  subdivision stays within 0.5 twip of the cubic (reported as Info, for
  drawn edges only; hostile data it cannot keep within that, absurd
  coordinates or more curves than its piece budget, is reported as a
  warning). When an Edge has both attributes, `edges` wins. In
  Flash CC files these cubic Edges carry no style, so they are kept in the
  model but never drawn.
- **Shape tweens.** `<MorphShape>` is read into `ShapeTween::morph`. Its
  points use the edge number syntax, but the value is twips / 256
  (`#FFFFFE.0C` is −500 twips), so research note F34 ("in twips") is off by
  a factor of 256. A point that cannot be read drops the whole
  correspondence, with one warning. `DOMFrame@acceleration` carries the ease
  with the same sign as for motion tweens; `MorphShape@acceleration` is
  ignored.
- **The ease sign** is decided in one place, `jazari_xfl::model::ide_ease()`.
  Everything that shows or interpolates an ease goes through it.
- **Names.** Flash CC writes `<` and `>` in symbol, timeline and file names
  as the literal text `&#060` and `&#062` (no semicolon).
  `model::display_name()` decodes them for display; the stored name stays
  the key, because instances refer to it verbatim.
- **Archives.** A `.fla` is opened from its central directory, and its local
  headers are walked as well. Entries that the directory holds but does not
  count are added back; an archive with no readable directory opens from its
  local headers (the later copy of a name wins); an entry that the directory
  points to wrongly is read from its local header. Local entries that the
  directory does not list are incremental-save leftovers and are ignored.
  Each repair is reported. A `DOMDocument.xml` that cannot be read is fatal
  (`Error::Entry`, which names the entry inside the archive).
- **Library files that `DOMDocument.xml` does not list.** When `<symbols>`
  exists and every Include was found, such a file is loaded only if an
  instance names its symbol and nothing else defines it; the others are
  stale entries left by incremental saves and are reported as Info. Without
  `<symbols>`, or when an Include is missing (the renamed-file case, F03),
  every unlisted file is loaded as before.
- **Motion guides.** `Timeline::guide_of(layer)` finds a layer's guide
  (through folders); `GuidePath::of_elements` (`model/guide.rs`) is the
  path a guide keyframe offers: its stroked edges, group members included,
  each shape's matrix applied, in twips, at most `MAX_GUIDE_SEGMENTS`
  (4096). `reader/guides.rs` reports, once per guided tween, only what the
  publisher cannot do as Flash does: a guide over that bound (warning, not
  followed) and a guide keyframe with no stroked line (warning: fills,
  symbols or text only, untested in Flash). Curved guides are followed with
  Flash 8's own timing and are not reported (they were, as Info, until
  2026-11-10).
- **3D.** The "3D transforms are ignored" warning needs a non-zero
  `rotationX/Y/Z`, `z` or `centerPoint3DZ`, or a `matrix3D`.
  `centerPoint3DX/Y`, which Flash CC writes on ordinary 2D instances, do not
  count.
- **ActionScript 3 components** (`DOMComponentItem` with
  `requiredMinimumASVersion` 3 or more) have their linkage class dropped,
  with a warning: an AS3 class cannot be compiled.

### Real Flash CC and Animate files

The fixtures are Flash 8 documents converted by JPEXS. A private Animate CC
sample (a real lesson, never committed; its `creatorInfo` names Flash
Professional CC 13.0, `xflVersion` 2.3) is the evidence for what the Adobe
tools themselves write. Opt-in tests read the folder named by
`JAZARI_SAMPLES` and skip when it is unset; they never name a file, and
their renders and notes go under `target/`. What it showed:

- **Incremental saves leave garbage in the ZIP**: library files that
  `<symbols>` does not list (older ones, one a case variant of a listed file
  name), an old `.xfl` marker next to the current one, a duplicated
  `mimetype` local entry, and an end-of-central-directory record whose
  directory size is one record too large (Python's and Java's ZIP readers
  refuse the file). No entry uses a data descriptor.
- **Cubic edges** are separate, style-less `<Edge cubics>` elements next to
  the styled `edges` Edges that draw the same curves (97% of their quadratic
  pieces equal those exactly). None has both attributes.
- **Classic tweens** are written `tweenType="motion" motionTweenSnap="true"
  keyMode="22017"`, with `acceleration` only when it is not zero and
  `motionTweenRotate` only when it is not auto. The ease sign is JPEXS's:
  in the sample's own Animate-published SWF, `acceleration="-100"`
  decelerates and `"100"` accelerates, as `ide_ease()` maps them, and its
  eased in-betweens use Flash 8's progress and sine table. 27 of its
  classic tweens end on another symbol (the IDE's per-keyframe `Tween N`
  graphics, clips swapped at each keyframe, one graphic that becomes a
  movie clip); Animate interpolates them all (section 6, Motion tweens).
  Shape tweens have `keyMode="17922"` and a `<MorphShape>` in decimal twips / 256, which
  equals the morphs of the sample's own Animate-published SWF.
- **Groups**: scene-timeline groups have no matrix; symbol-file groups often
  have one, but a single member's matrix always equals it (section 6,
  Groups). A merge-mode raw shape is listed first among its siblings (JPEXS
  lists it last).
- **No real 3D**: `centerPoint3DX/Y` appear on ordinary instances and equal
  the matrix translation when there is no transformation point.
- **Motion guides**: a guide layer holds one stroked path, and the guided
  layers point to it through `parentLayerIndex`. 62 of the sample's 84
  guide shapes are raw shapes; 22 are `isFloating="true"` shapes with a
  `<matrix>` that applies to their edges. With it, the 84 guided tweens
  (self-crossing polylines) move in Animate's own SWF as the rules in
  `tests/fixtures/MANIFEST.md` ("How Flash 8 publishes motion guides")
  predict, to 1.1 twips.
- **Colour effects and filters** write only non-default attributes
  (brightness alone, an alpha multiplier alone; a drop shadow without angle
  or strength; `quality="3"` explicitly).
- **Bitmaps**: JPEGs are stored as baseline JPEG plus the 16-byte bounds
  trailer; both lossless `.dat` formats (32-bit premultiplied, 8-bit
  palette) occur and decode correctly.
- **ActionScript 3**: frame scripts are plain AS3, and only the two unused
  AS3 components carry linkage. Flash 8 reports such scripts with one error
  per line and writes an empty DoAction for each script that fails.

The sample also gives a Flash 8 oracle for static frames: converted to a
Flash 8 FLA by JPEXS and published by Flash 8, five of its root frames
(filters, blend modes, colour effects, both lossless formats, broken-apart
Arabic text) render pixel-identical to ours. That conversion does not
interpolate the translation of many of its tweens, so it is not used to
calibrate motion.

Helper functions live with the model: `Timeline::frame_count()`,
`Layer::frame_at(i) -> Option<&Frame>` (the keyframe span containing `i`),
`Matrix` maths in `f64` (multiply, invert, decompose and recompose for tweens).

## 6. Publisher (`jazari-publish`)

```rust
pub fn publish(doc: &Document, opts: &PublishOptions, fonts: &jazari_text::FontLibrary,
               as2: &jazari_as2::Compiler) -> PublishOutput;
pub struct PublishOptions { pub mode: BuildMode, pub compress: bool }
pub enum BuildMode { Release, Stage }
pub struct PublishOutput { pub swf: Option<Vec<u8>>, pub diagnostics: Vec<Diagnostic>,
                           pub frame_map: Vec<(usize /*scene*/, u32 /*frame*/)> }
```

Rules (details and citations in `docs/research/swf-writer.md`):

- **Header and tag order.** Use version 8 and `Compression::Zlib`. The first tag
  is FileAttributes (never AS3; UseNetwork from PublishSettings), then
  SetBackgroundColor. Definitions go just before first use, at root level.
  Write per frame, as Flash 8 does: RemoveObject2, DoAction (the scripts of
  several layers top layer first), FrameLabel, then each definition just
  before its first placement, PlaceObject2/3, ShowFrame. Never write
  `Tag::End` yourself.
- **Scenes** are concatenated into the root timeline, and `frame_map` records
  where each one lands. Nothing in the SWF names a scene. Scene gotos are
  resolved when compiling (`tests/fixtures/scenes`): frame scripts of a scene
  and button handlers on a scene timeline are compiled with a
  `jazari_as2::SceneContext` (every scene's name and first root frame, from
  `Document::scene_table()`, which also names the scene scopes), so
  `nextScene()`/`prevScene()` become a bare `GotoFrame` to the first frame of
  the next/previous scene (which stops the playhead, as in Flash), a bare
  `gotoAndPlay(n)` counts from the current scene's first frame,
  `gotoAndPlay("Scene", n)` from that scene's, and a scene-qualified label
  drops the scene. Symbol timelines and clip handlers get no scene context.
- **Instance identity across keyframes** follows Flash 8
  (`tests/fixtures/continuity`, `src/timeline/plan.rs`). For consecutive
  keyframes K -> K' of a layer, walk K's slots bottom to top: each instance
  continues the first slot of K', after the previous match, with the same
  library item, behaviour, instance name, instance script and (buttons)
  track-as-menu; a text continues the same text character. Matching by
  position, a common subsequence or a walk over K' all disagree with Flash 8
  (`[A, B] -> [B]`, `[A, B] -> [B, A]`, `[A, B, C] -> [B, C, A]`); a private
  Animate CC lesson agrees with the walk on all 263 of its clip and button
  transitions. A matched chain is one object: PlaceObject2 *Modify* for what
  changed, nothing when nothing did; everything else is Remove plus Place.
  Filters, blend modes and colour effects never break continuity. Shapes
  and morphs never continue, but a plain shape that lands where a plain
  shape was (or a morph where a morph was) in the same scene is swapped in
  with *Replace*, as Flash 8 does. Nothing survives a scene change. A new
  placement of a movie clip or a button after a timeline's first frame
  carries `ratio` = its 0-based frame (absolute on the root), as Flash 8 and
  Animate CC write it; players use it on a backwards goto to replace a later
  instance with a fresh one (`display::mark_ratios`).
- **Depths** are planned per object over its whole life, as Flash 8 does:
  objects are taken in stacking order (layers bottom first, then slot
  order) and each gets the lowest depth above every object directly below
  it at any frame of its life, so a kept instance keeps its depth while a
  new one goes under it. A new slot that takes the place of an unmatched
  old one between the same matched neighbours keeps at least the old depth.
  A slot takes one depth, a flattened graphic its symbol's need (a
  sub-band). A mask group gets an empty cap object above its masked layers
  while each mask object lives; the mask clips up to the depth below it.
  Everything stays below 16384 (the AVM depth bias).
- **Shapes** become DefineShape3, or DefineShape4 when LineStyle2 or focal
  gradients are needed. `fill0/fill1/stroke` map 1:1. Re-specify all three
  selectors with every `new_styles`, and never emit an empty StyleChange.
  Split edges longer than 65535 twips. Cap gradients at 15 records. Bounds are
  the edge bounds grown by half the stroke width. Deduplicate identical shapes.
- **Groups** are flattened into their parent. In the XFL that JPEXS writes, a
  `DOMGroup` has no matrix and every member's matrix already includes all
  enclosing group transforms (`tests/fixtures/groups`), so member matrices
  are used as they are and never composed with a group matrix. A private
  Animate CC sample agrees: its scene-timeline groups have no matrix, and
  its symbol-file groups often have one, but every single member's matrix
  equals its group's, so the group matrix is redundant and composing would
  apply it twice. A merge-mode raw shape, listed last by JPEXS and first in
  that sample, is drawn underneath its siblings, as Flash draws it. Grouped
  shapes have their transform baked into the edges and are placed with the
  identity matrix, as Flash 8 does.
- **Motion tweens.** Place on the keyframe, then one Modify per in-between
  frame. A classic tween moves the keyframe's bottom element (in drawing
  order) toward the next keyframe's bottom element when both are symbol
  instances, whatever their symbols, behaviours or names: Flash 8 does
  (`tween-probes/swap`, `continuity` c20-c23) and so does Animate CC (the
  per-keyframe `Tween N` graphics of a private lesson). The in-between
  frames show only that element, with its own symbol and playback; the
  keyframe's other elements are hidden for the span. When either bottom
  element is not an instance, or the next keyframe is blank, nothing moves.
  The end keyframe is then placed from its own elements under the identity
  rules above. Decompose into scale, skew and rotation with the rotate mode
  and times, and build each in-between in Flash's own units (Fixed16 and
  twips). Colour effects and matching filter lists interpolate too. Calibrate
  the ease curve and the decomposition against the matrices in the Flash 8
  reference SWFs of the `tweens` fixture: they must agree to within 1 twip.
  As calibrated (`src/tween/`, `tests/fixtures/tween-probes`): progress is
  the 16.16 value `round(k*65536/n)` and drives matrix, colour and filters;
  keyframe angles are the arctangent of a 16.16-rounded component ratio
  (inverted above 1) in 1/65536 degree, keyframe lengths come from a 65-entry
  table of `√(1 + r²)` (an approximation, scored on the random keyframes
  of the held-out probes `heldout*`), each axis turns its own way between
  its keyframe angles by the rotate mode (`tween-probes/halfturns`), and
  turns are scaled in 1/65536 degree;
  rotation uses Flash 8's quarter-degree sine table; the transformation point
  moves on a straight line; the in-between matrix is the start keyframe's
  matrix concatenated, with Flash's rounded fixed-point products, with a
  delta about the start keyframe's transformation point (undo its linear
  part: rounded reciprocals when it is axis-aligned, the truncated exact
  inverse otherwise; scale, turn, move), which is what puts an off-centre or turned
  tween where Flash 8 does to the twip (`tween/matrix.rs`); rotate *none*
  does not rotate; colour keyframes are rounded to SWF units before
  interpolating; filter lists are aligned like a diff by kind. The XFL-to-ease sign mapping lives in one place,
  `jazari_xfl::model::ide_ease()`, which `tween::ide_ease()` calls (JPEXS
  writes the sign flipped).
- **Motion guides** (`src/tween/guide.rs`, `tests/fixtures/guides` and
  `guide-probes`, MANIFEST "How Flash 8 publishes motion guides"; Animate's
  own SWF of a private lesson follows the same rules). A classic tween on a
  guided layer follows the guide keyframe that holds the tween's *first*
  frame; guide layers are never published, the result is one PlaceObject2
  move per frame like any tween. The path is the guide's stroked edges
  with each shape's matrix applied. The walk starts at the odd-degree
  vertex nearest the start keyframe's transformation point (end points
  within half a twip are one vertex) and at each vertex takes the unused
  edge that turns least (a tie: the first in document order), so it goes
  straight through crossings and leaves unreached branches out; a path
  without odd vertices is one loop, travelled the shorter way. The guide
  is used only when both keyframes' transformation points are under 80
  twips from the path and the edge nearest each is on the walk; otherwise
  the tween is published straight, exactly as without a guide. The way
  runs along the walk from the start keyframe's nearest point to the end
  keyframe's (on a loop the shorter way), its edges turned to face the
  travel and the last one cut at the end keyframe's point. The timing is
  Flash 8's own, not arc length: what is left of the way is measured by a
  line's length and a quadratic's left Riemann sum of its speed over 16
  cells; in-between frame k (eased 16.16 progress q) aims at
  `total·(1 − q)` left, and a walker that keeps its place from frame to
  frame walks the difference off cell by cell, starting again from the
  start keyframe when the progress went back. On lines that is arc length;
  on curves the instance runs ahead or lags by up to ~5 % of the curve.
  Since a frame depends on the one before, a plan walks its frames in order
  once and remembers them (`GuidePlan::pose`), so `gotoAndStop` order and
  graphic playback do not matter. The translation is made from the point
  as in `tween/matrix.rs`. Orient to path interpolates the keyframes'
  rotations relative to the travel direction (τ0 leaving the start point,
  τ1 arriving at the end point) with the rotate mode and adds the
  direction where the walker stands. Scale, skew, colour and filters
  interpolate as without a guide. The tweens that follow one guide keyframe
  share its path and its walks (one per start vertex): a walk at the
  segment bound is quadratic and its chords take megabytes, so they are
  never computed per tween. Polylines and curves match Flash 8 within 1
  twip; `tools/oracle/guide-check.py` is the same model in Python.
- **Shape tweens** (`src/morph/`, `tests/fixtures/shapetweens` and
  `shapetween-probes`, MANIFEST "How Flash 8 publishes shape tweens"):
  - One DefineMorphShape per tween span, or DefineMorphShape2 when a
    keyframe edge under it is stroked. Start = the tween keyframe's shapes,
    end = the next keyframe's, in the timeline's coordinates; placed with
    the identity matrix (or a flattened graphic's instance matrix). Every
    span gets its own character (never deduplicated).
  - **Geometry comes from the XFL `<MorphShape>`**, the correspondence the
    authoring tool computed (Flash 8 recomputes the same one; all 38 fixture
    morphs and the 4 of a private Animate CC sample equal it). One
    StyleChange per segment and one edge pair per `MorphCurves`; a side is
    straight when its control point lies within 2 twips of the chord
    midpoint; `isLine` decides nothing. End records hold moveTo only.
  - **Styles come from the keyframe edges under each contour**, never from
    the segment's style indices (JPEXS and Animate number those
    differently); the morph styles are the distinct (start, end) pairs.
    Only `fill0` and `line` are written, and only when they change, so a
    fill contour after a stroke contour is stroked twice, as in Flash 8. A
    morph without strokes gets one placeholder line style (width 0,
    transparent black). Pairing: RGBA lerp; a missing stroke is width 0
    transparent black; caps and joins come from the start stroke; gradient
    records pair by index, the shorter list padded with its last record;
    solid → gradient becomes a gradient; the start gradient type wins.
  - **Ratio** = the classic-tween progress (`tween::shape_ratio`, through
    `ease::progress`, so the ease sign comes from `ide_ease()`). The first
    placement has no ratio (ratio 0, even after frame 1); every in-between
    frame is a move carrying only the ratio; a chained tween is a move
    with the new character and ratio 0; a static end keyframe gets Remove
    plus Place; 65535 is never written.
  - **Without usable stored data** (no `<MorphShape>`, or one whose extents
    do not match the keyframe edges within 2 twips: stale) our own matching
    (`morph/matching.rs`) runs, with a warning: its in-between shapes are
    not Flash's. Keyframes holding anything but shapes, an empty keyframe or
    a morph that cannot be encoded fall back to keyframes only, with a
    located diagnostic.
- **Graphic symbols** are flattened into the parent timeline frame by frame,
  honouring loop, play-once, single-frame and `first_frame`.
- **Movie clips** become DefineSprite (`num_frames` = number of ShowFrame tags).
  A clip that has neither scripts nor more than one frame may still be a
  sprite: keep it simple and correct.
- **Buttons** become DefineButton2 records built from frames 0 to 3 (up, over,
  down, hit) across all layers. An instance with `on()` handlers gets its own
  DefineButton2 copy carrying the condition actions.
- **Instance scripts.** `on()`/`onClipEvent()` on a movie clip become
  PlaceObject2 ClipActions: `all_event_flags` is the OR of the records, and
  `key_code` is set only for KEY_PRESS. Arabic characters cannot be keyPress
  codes: emit a diagnostic.
- **Masks.** As Flash 8 does (`tests/fixtures/masks`), only the backmost
  element of a mask layer keyframe is published (the others are reported as
  warnings). It is placed directly like ordinary content (its own DefineShape
  or sprite, with its instance name and motion tween) with `clip_depth` one
  below its group's cap object (Depths, above): at least the top depth of
  everything it masks while that mask object lives, and below every layer
  above the group. Only an element that would take more
  than one depth (a graphic symbol, a group holding instances) is wrapped in
  a generated one-frame sprite. A mask that masks nothing while it shows is
  left out. Guide layers are not published.
- **Bitmaps** become DefineBitsLossless2 (zlib, premultiplied ARGB), or
  DefineBitsLossless version 1 when opaque (as Flash 8 writes them), or
  DefineBitsJPEG2/3. `allowSmoothing` picks the smoothed or non-smoothed
  bitmap fill types. A bitmap instance becomes a bitmap-filled rectangle
  baked into the surrounding shape and placed with the identity matrix, as
  Flash does. The item's compression setting is not re-applied: the stored
  data is published as is.
- **Static text** is laid out with `jazari-text` and becomes one DefineFont3
  per face, holding the glyphs used by all texts: 20480 units per em,
  `HAS_WIDE_CODES | HAS_LAYOUT`, never `IS_ANSI`, and split before 60 KB. Each
  text becomes one DefineText, or DefineText2 when alpha is used. The first
  record sets font, height and colour. A record holds at most 255 glyphs.
  Marks with a y offset get their own record. As Flash 8 writes it: each
  text is followed by CSMTextSettings, the font name is NUL-terminated, a
  face's glyphs are split into DefineFont3 chunks of at most 60,000 bytes,
  and identical texts share one character. Fallback faces, `.notdef`
  glyphs, links, vertical text and range overflows are reported per element.
- **Dynamic and input text** becomes DefineEditText with device font, the
  initial text, the variable name and the layout. Arabic content gets a
  diagnostic: Ruffle and FP8 do not shape it. The text is always written as
  HTML, generated exactly as Flash 8 writes it, with a glyph-less DefineFont3
  per device face.
- **Filters and blend modes** become PlaceObject3, but only when used.
  Filter strengths and angles are truncated to fixed point, as Flash writes
  them. Adjust Color becomes a ColorMatrix filter computed with Flash's own
  algorithm (brightness, contrast table, saturation, hue, in that order;
  `filter::adjust_color_matrix`), equal to Flash 8's to f32 precision.
- **Frame scripts and handlers** are compiled through `jazari-as2`.
  Diagnostics carry the location (scene/symbol, layer, frame or instance).
  A failed script is skipped and the publish continues. AS2 classes go
  into `__Packages` modules; a class that fails to compile is left out with
  the classes that need it and the others are published, as Flash 8 does
  (`script::class_tags`: when the joint compile fails, each class is checked
  once on its own, the others served as stubs, with
  `jazari_as2::Compiler::check_class`, so the fallback stays linear in the
  number of classes). An error in a
  linkage class's file is located at the symbol that links it. For an
  ActionScript 3 document one summary diagnostic comes before the script
  errors: an error with the count of failed scripts in a release build
  when some failed, a warning otherwise.
- **Output.** `PublishOutput.frame_map` has one entry per root SWF frame.
  Diagnostics are `jazari_as2::Diagnostic`, located by `Origin` (timeline =
  scene or symbol path, layer, 0-based keyframe start, instance or element
  description, or a file for document-level messages).
- **Stage build** (`BuildMode::Stage`), used by the editor's stage view:
  - every user script is omitted;
  - every DefineSprite gets `stop();` on frame 1;
  - root frame 1 gets `stop();` plus a callback registered with
    `ExternalInterface.addCallback("jz_goto", null, function (f) { _root.gotoAndStop(f); })`.
    The host calls it through `Player::call_internal_interface`. If Rascal
    cannot compile the fully qualified name, emit the bytecode with the `swf`
    crate's AVM1 writer.
- **Validation.** After writing, read the bytes back with
  `swf::decompress_swf` + `swf::parse_swf` and check what the writer
  truncates silently. Every emitted tag type has a round-trip unit test.
- **Calibration.** Before guessing how Flash orders tags, scripts or depths,
  parse the Flash 8 reference SWF of a fixture with the `swf` crate and copy
  what it does.

## 7. AS2 front-end (`jazari-as2`)

```rust
pub struct Compiler { /* swf_version: 8, class paths, include base dir, cache */ }
impl Compiler {
    pub fn new(opts: CompilerOptions) -> Self;
    pub fn compile_frame(&self, src: &str, origin: &Origin) -> Result<Vec<u8>, Vec<Diagnostic>>;
    pub fn compile_button_handlers(&self, src: &str, origin: &Origin) -> Result<Vec<ButtonHandler>, Vec<Diagnostic>>;
    pub fn compile_clip_handlers(&self, src: &str, origin: &Origin) -> Result<Vec<ClipHandler>, Vec<Diagnostic>>;
}
pub struct ButtonHandler { pub conditions: swf::ButtonActionCondition, pub key_code: Option<u8>, pub actions: Vec<u8> }
pub struct ClipHandler { pub events: swf::ClipEventFlag, pub key_code: Option<u8>, pub actions: Vec<u8> }
// Added at integration, for scripts of a scene timeline (scene gotos resolve
// at compile time, see section 6, Scenes):
pub struct SceneContext { pub scenes: Vec<(String, u32 /* first root frame */)>, pub current: usize }
impl Compiler {
    pub fn compile_frame_in(&self, src: &str, origin: &Origin, scenes: Option<&SceneContext>) -> ...;
    pub fn compile_button_handlers_in(&self, src: &str, origin: &Origin, scenes: Option<&SceneContext>) -> ...;
}
pub struct Diagnostic { pub severity: Severity, pub message: String, pub origin: Origin, pub line: u32, pub column: u32 }
```

- **Compiling.** Compile each snippet with Rascal at SWF version 8 from an
  in-memory source provider, then take the DoAction payload out of the
  resulting SWF (see `docs/research/rascal.md`).
- **Splitting handlers.** Our own tokenizer, which respects strings and
  comments, splits `on(...)` and `onClipEvent(...)` blocks. Each body is
  compiled with everything outside it blanked to spaces, so line and column
  numbers stay true. Snippets that still contain `on(`/`onClipEvent(` at top
  level are rejected.
- **Pre-checks.** Strip the BOM. Reject `@` outside strings and comments with
  a diagnostic, because it panics Rascal's lexer.
- **Isolation.** Wrap every compile in `catch_unwind`, so a panic becomes a
  Diagnostic.
- **Patches to `vendor/rascal`**, the high-value gaps, each with tests:
  1. postfix and prefix `++`/`--` on member and index expressions (`this._x++`);
  2. `do { } while ( )`;
  3. `\uXXXX`, `\xNN`, `\b`, `\f` and octal escapes in string literals;
  4. panics turned into errors where feasible.

  5. structured diagnostics (`Error::diagnostics`);
  6. scenes: `CompileOptions::with_scenes(Scenes)` resolves scene gotos in
     scripts through a new HIR variant, so builds without scenes are
     unchanged and Ruffle's `playerglobal_avm1.swf` stays byte-identical;
  7. qualified type annotations (`var b:p1.p2.B`, parameter and return
     types), which name the class as a plain annotation does.

  Keep each patch small and upstreamable, and record it in
  `vendor/rascal/PATCHES.md`.
- **Caching.** Cache compiled output by a hash of the source and its includes.
- **Which classes are published.** Flash 8 publishes every class the code
  names and only those (`tests/fixtures/class-refs`, MANIFEST): by a bare
  name too (`A.hello()`, `A.v`, `f = A`, `instanceof A`), in `new`, a cast,
  a type annotation (qualified or not), a dotted path, an imported name the
  code uses, or from a class it publishes. A local variable of the same
  name, a member name (`o.A`), an unused `import` and an unused class on the
  class path publish nothing. Rascal loads a class only for `new`, types,
  casts, imports and dotted paths, so `refs.rs` reads the bare names off the
  tokens of the script and its `#include` files (a name declared with
  `var`, `function`, a parameter or `catch` hides the class in its function
  and the functions inside it, or in the whole text when declared outside
  every function, as Flash 8 does where probed; the file must have the
  name's exact case) and adds the classes they name, after the cache, so a
  class file added later counts. A dotted path is kept whole, once, so a
  long chain costs linear time and memory. A script's unused imports are
  left out; a class file's are still compiled (not probed).
  `compile_classes` compiles again with the classes that compiled classes
  name by a bare name until none is missing, and `check_class` lists them
  among a class's needs. Where Rascal still differs from Flash 8 here
  (MANIFEST `class-refs`, "Review probe"): `import a.b.*` is a syntax error
  (Flash 8 accepts it and publishes the classes of the package the code
  names), a static variable initialised from another class is an error
  (Flash 8 accepts it and publishes both classes), and assigning a number
  to a class's name at frame level compiles (Flash 8 reports a type
  mismatch and leaves the frame's code out).
- **Class prologue and Ruffle's `Avm1::pop: Stack underflow`.** Not a bug
  of ours, and not patched. A class module opens, in Rascal's output as in
  Flash 8's compiler's, with one step per package segment
  (`create_if_not_exists` in `vendor/rascal/src/internal/as2_codegen.rs`):

  ```
  Push '_global'; GetVariable; Push 'p'; GetMember; Not; Not; If L1
  Push '_global'; GetVariable; Push 'p' 0 'Object'; NewObject; SetMember
  L1: Pop
  ```

  The step's `Pop` runs on an empty stack on both paths; the class step's
  `Pop` takes the result of `ASSetPropFlags` (balanced when the class is
  defined). Flash Player 8 runs it silently
  (`tools/oracle/fixtures/as3-runtime/RESULTS.md`, answer 1). Ruffle logs
  the warning and goes on with `undefined`; it pushes one `undefined`
  before every `DoInitAction`, which the first step's `Pop` takes, so a
  class in k packages logs k − 1 lines when its module runs on an empty
  stack. Ruffle clears the stack only between frames
  (`context.avm1.clear()` at the end of `run_frame`), so what one init
  action leaves there is taken by the package steps of the next one in
  the same frame: a class with no package leaves its `undefined`. The
  count therefore depends on the frame's other modules and their order
  (here by name, as Rascal wrote them): `A` then `p1.p2.B` log none,
  `p1.p2.B` then `zz` one, `p1.p2.B` then `p1.p2.C` two. The runtime
  class `jazari.as3.Runtime` logs one, on tick 1, from its second
  `Pop`, for Flash 8's build of it as for ours; that is the one line the
  AS3 fixtures that use the runtime show (it is their only class module).
  Plain AS2 movies log none (every fixture with a `flash8.swf`, ours and
  Flash 8's, over 30 frames). `jazari-cli/tests/stack_underflow.rs` pins
  these counts, and shows the line gone when that `Pop` is replaced, so a
  change in Rascal's prologue or in Ruffle shows up there.

## 8. Text (`jazari-text`)

```rust
pub struct FontLibrary { /* fontdb system scan + fonts/ next to exe and document + embedded */ }
impl FontLibrary {
    pub fn new() -> Self;
    pub fn resolve(&self, face: &str) -> FontId;
    pub fn glyph_outline(&self, font: FontId, glyph: u16) -> Vec<PathCmd>;    // em units, y down, quads only
    pub fn metrics(&self, font: FontId) -> FontMetrics;
}
pub fn layout(lib: &FontLibrary, block: &TextBlock) -> TextLayout;
// TextBlock: runs (text + attrs), width, auto_expand, line_type
// TextLayout: lines -> PositionedGlyph { font, glyph, x, y (twips f64), advance, code: u16 }
```

- **Shaping and bidi.**
  - Shape with harfrust per bidi run and script.
  - Use unicode-bidi for visual order and unicode-linebreak for greedy
    wrapping on logical advances, then reshape each line with its context.
  - Apply alignment, indents, margins, line spacing and letter spacing.
- **Outlines.** Read them with skrifa. TrueType quadratics pass through;
  CFF cubics are approximated with kurbo.
- **Font resolution.** Match the XFL face as a PostScript name first, then as
  a family name. Fall back to the embedded fonts:
  - Noto Sans Arabic and Noto Naskh Arabic for Arabic;
  - Noto Sans for Latin and common punctuation, which the Arabic Noto fonts
    lack.
- **Glyph codes** for the DefineFont3 code table: the cmap code, otherwise the
  Arabic Presentation Form, otherwise a Private Use code.
- **Advances** are whole twips, rounded as Flash 8 does: the nominal (`hmtx`)
  advance and the shaper's adjustment (kerning) are rounded separately and
  then added. The text fixture's Latin records equal Flash 8's exactly.
- **Tests.** Shape and position golden tests (CPU only) cover lam-alef, harakat
  and mixed digits.

## 9. Preview (`jazari-preview`)

```rust
pub fn wgpu_setup(mode: RenderMode) -> eframe::egui_wgpu::WgpuSetup;       // CPU: DeviceType::Cpu adapter
pub fn descriptors_from(rs: &eframe::egui_wgpu::RenderState) -> Arc<Descriptors>;
pub struct PreviewPlayer { .. }
impl PreviewPlayer {
    pub fn new(desc: Arc<Descriptors>, swf: Vec<u8>, size_px: (u32, u32), ppp: f32,
               log: std::sync::mpsc::Sender<LogLine>) -> anyhow::Result<Self>;
    pub fn tick(&mut self, dt: Duration);   pub fn render(&mut self);
    pub fn texture_view(&self) -> &wgpu::TextureView;  pub fn resize(&mut self, w: u32, h: u32, ppp: f32);
    pub fn goto_and_stop(&mut self, frame: u32);        // stage build: jz_goto
    pub fn set_playing(&mut self, on: bool);  pub fn handle_event(&mut self, ev: &egui::Event, rect: egui::Rect);
    pub fn is_halted(&self) -> bool;                    // AVM halted after a timeout -> offer restart
}
pub fn render_offscreen(swf: &[u8], frames: &[u32], scale: f32) -> anyhow::Result<Vec<image::RgbaImage>>;  // own WARP device
```

- **Device and target.** Share eframe's device: `WgpuSetupCreateNew` with
  Ruffle's device limits and features and the instance flags without
  `VALIDATION_INDIRECT_CALL`. Render through our own `RenderTarget`
  (Rgba8Unorm, RENDER_ATTACHMENT | TEXTURE_BINDING). Register the texture with
  egui once, and again on resize.
- **Input.** Forward pointer events in physical pixels, send `MouseLeave` when
  the pointer exits, and send key and TextControl events while the preview is
  focused (use the focus-lock filter for arrows and Tab).
- **Output panel.** It shows the LogBackend output plus a tracing layer for
  Ruffle's WARN-level messages, which never reach the LogBackend.
- **Repaints.** Request a repaint only while the player is playing or needs a
  render.
- **One frame in flight.** `PreviewPlayer::render()` puts a render off while
  the previous one is still being drawn (counted with
  `queue.on_submitted_work_done`), so at most one frame waits on the
  device. On a slow software adapter playback keeps its pace and skips
  frames instead of piling up queued frames and their memory.
- **Fonts.** Register Noto Sans Arabic as a device font.
- **Rebuilds.** `catch_unwind` around Ruffle calls. On a panic or a halt,
  rebuild the player instead of poisoning a mutex.
- **Offscreen renderer** for the CLI and golden tests: it always uses the
  software adapter.

## 10. Application (`jazari-app`, binary `jazari`)

- **Startup.**
  - Read the settings: TOML in the portable data dir.
  - Resolve the RenderMode; `JAZARI_FORCE_CPU` wins.
  - Run eframe with `wgpu_setup`. In CPU mode, also set
    `predictable_texture_filtering` (our egui-wgpu patch): on WARP every pixel
    of a shader that samples a texture costs about 120 ns, so egui's normal
    shader repainted a full-HD window in about 300 ms; the sampler-free one
    takes about 30 ms.
  - If GPU mode fails, fall back once to CPU and show a notice.
- **Panels** (egui_dock):
  - **Stage**: a PreviewPlayer of the stage build, letterboxed, with zoom.
  - **Timeline**: custom painted. Layer rows with type icons and hidden/locked
    state; frame cells, keyframe dots, tween arrows, labels and the playhead.
    Clicking sets the current frame, which calls `goto_and_stop`. Enter plays
    the stage timeline by stepping frames at the document frame rate. There is
    a scene selector.
  - **Library**: a tree of items with their kinds.
  - **Properties**: document size, fps, background and version; the selected
    layer, frame or tween (read-only).
  - **Actions**: the script of the selected frame (read-only in M1).
  - **Output**: traces, import report, compiler diagnostics and publish
    diagnostics, each clickable to its location where possible.
  - **Test Movie**: a PreviewPlayer of the release build.
  - **Tools**: Flash 8's Selection, Line, Rectangle, Oval and Pencil tools,
    Hand and Zoom, the stroke and fill colours and the stroke height; a
    narrow column along the start, its tab bar hidden.
- **Menus.**
  - File: New, Open… (a folder or a `.fla`), Recent, Save, Save As…,
    Publish… (save SWF), Exit.
  - Edit: Undo (Ctrl+Z), Redo (Ctrl+Y or Ctrl+Shift+Z), Clear (Delete),
    Deselect All (Ctrl+Shift+A, or Escape). Clear acts only on a selection
    the stage shows. Tool keys V, N, R, O, Y, H and Z.
  - Control: Test Movie (Ctrl+Enter), Play (Enter), Rewind.
  - Settings: Rendering GPU/CPU (needs a restart), shown with the active
    adapter name.
- **File dialogs** are asynchronous (rfd `AsyncFileDialog`, polled), so
  previews keep running while a dialog is open.
- **Editing** (`src/editing/`, the first slice):
  - The app starts with a new document (`Document::blank()`) unless one is
    opened. Drawn objects are drawing objects, one shape each, never merged.
  - Every edit (tools, Edit menu, `--draw`) goes through `Workspace::apply`:
    it records the changed scene's timeline for undo (100 steps), changes
    the document, counts a revision and asks for a stage build.
  - One stage build runs at a time; edits made during it are folded into
    the next. The old player stays until the new one exists, and shapes
    drawn since the shown build, the drag preview and the selection box are
    painted over the stage with egui's painter, so the stage never flickers.
    While a player is shown, a build starts once edits pause for 300 ms
    (at most 1 s after the first edit it holds), so quick strokes or
    nudges make one player, not one each.
    A finished build waits while the user draws or drags on the stage
    (making its player on the UI thread would drop pointer motion), and a
    stale build is skipped only when the overlay shows every edit since the
    shown one (only drawings).
  - The stage senses drags only (Selection and drawing tools), so a drag
    starts at the press; every pointer move of the press and release frames
    counts, and a gesture ends where the button went up. A shape is hit on
    its fills and strokes, not anywhere in its box. The Pencil draws
    quadratic curves through the simplified points (Smooth mode); Shift
    keeps it level or upright. The Zoom tool and Ctrl+wheel zoom around the
    pointer. With the software renderer the stage texture is at most
    2048 px a side (4096 on a GPU).
  - Edits go to the selected layer (or the first normal one) at the
    playhead's keyframe; symbols, ActionScript 3 documents and locked,
    hidden, guide, mask or folder layers refuse with a note in Output.
  - Save writes a `.fla` or an XFL folder through `jazari_xfl::write_fla` and
    `write_folder`. Only documents Al-Jazari made (`creatorInfo`) are saved;
    an opened Flash document would lose what the editor does not model.
    Save in place writes the folder the document was read from (whether its
    folder, stub or `DOMDocument.xml` was opened) or its `.fla`. Save As
    maps an existing folder, stub or `DOMDocument.xml` to that folder, a new
    `name.xfl` to `name/`, and adds `.fla` to a name without an extension.
    `write_folder` keeps a stub already in the folder and refuses a folder
    holding a `LIBRARY` folder or a `DOMDocument.xml` it did not write, so
    another program's document is never overwritten. A folder holding an
    earlier Al-Jazari drawing is replaced only after Save As asks
    (`save_as_to`): the system dialog only sees `name.xfl`, which does not
    exist, so it cannot warn. Layers with empty frames before
    a keyframe are refused (Flash writes blank keyframes there).
    Before New, Open, Close and quitting, unsaved edits are offered Save,
    Don't Save or Cancel; Save goes on only once the document is saved.
  - `--draw "rect:x,y,w,h;oval:…;line:…;pencil:…;select:x,y;move:dx,dy;…"`
    runs edits after the first stage build, for automatic checks.
- **UI language** is English; every user-facing string goes through one
  `tr!()`/lookup function so it can be translated later. Layouts use
  start/end, not left/right, where egui allows it.

## 11. CLI (`jazari-cli`) and tests

```
jazari-cli dump <doc>                      # model summary + import report
jazari-cli publish <doc> <out.swf> [--stage]
jazari-cli render <file.swf> <outdir> [--frames 1,5,10|all] [--scale 1]   # PNG via software adapter
jazari-cli compare <doc> <reference.swf> <outdir>   # publish, render both, per-frame diff + trace diff
```

- **Golden tests** (`tests/golden.rs` in `jazari-cli`). For each
  `tests/fixtures/<name>`:
  1. Open `xfl/` and publish it.
  2. Render the selected frames of our SWF and of `flash8.swf` with the same
     Ruffle offscreen renderer.
  3. Compare the frames pixel by pixel with a tolerance.
  4. Compare the `trace()` sequences.

  Report the differences. Never "fix" a fixture to make a test pass.

  The table at the top of `golden.rs` holds, per fixture, the frames, the
  channel threshold, the tolerated share of differing pixels and whether the
  pixel and trace checks must pass. Every fixture whose output is right is
  `Pass`; a tolerance above zero is the measured difference rounded up, with
  its cause in the row's note. A row may list stage regions left out of the
  count where our output is right and Flash 8's is not (the text fixture's
  Arabic line); they are drawn blue in the diff panel and reviewed by eye.
  Groups of fixtures one level down (`tests/fixtures/tween-probes/<name>`,
  `tests/fixtures/shapetween-probes/<name>`,
  `tests/fixtures/guide-probes/<name>`) are discovered too.
- **Opt-in sample tests** read the folder named by `JAZARI_SAMPLES` and skip
  when it is unset (`jazari-xfl` `tests/samples.rs` and the cubics survey,
  `jazari-cli` `tests/sample_morphs.rs`, `jazari-publish`
  `tests/sample_parity.rs`, which compares our SWF with the one Animate
  published from the same file: root clip and button census per frame,
  root clip positions and clip matrices inside sprites to 1 twip). The
  samples may be private: the tests never name a file, print counts only,
  and their output goes under `target/`.
- **Unit tests** in each crate run without Ruffle.

## 12. Acceptance for M1

- [x] `cargo build` and `cargo test` pass on Windows. Linux is checked later in CI.
- [x] `jazari-cli publish` succeeds on every fixture, and every output parses
      back with the `swf` crate.
- [x] Golden comparisons against Flash 8 output are within tolerance for
      shapes, gradients, symbols, tweens and bitmaps. `as2` traces match.
      `text` is visually correct, including Arabic: our output is correct
      where Flash 8's is wrong, so that case is reviewed by eye.
- [x] The app opens a fixture, shows stage, timeline and library, scrubs
      frames, runs Test Movie with traces, and publishes a SWF. All of this
      is verified in CPU mode.
- [x] `JAZARI_FORCE_CPU=1` keeps the GPU untouched by rendering work.

Checked at the end of the M1 integration (Windows only; GPU mode, Linux and
real mouse/keyboard input were not exercised).

## 13. Deviations accepted at integration

The crate builders' notes list every addition to the APIs above (extra model
fields such as `TextElement::top`, `FontLibrary` helpers, the preview's
`OffscreenRenderer`/`run_headless`, the app's developer flags). Those that
change behaviour, and are accepted:

- **jazari-xfl.** Lossless `.dat` bitmaps keep Flash's premultiplied plane as
  is (`BitmapData::Rgba { premultiplied: true }`); `MotionTween::ease` is the
  raw XFL acceleration (the sign is decided in `model::ide_ease()`); an
  absent `motionTweenRotate` is *auto* when `keyMode` has bit `0x0400` and
  *none* otherwise. Flash CC leaves the attribute out for its default, auto
  (all 269 such tweens of a private Animate CC sample have keyMode 22017,
  and Flash 8 rotates them); JPEXS always writes it, so the
  fixtures are unchanged. A group member without a matrix cannot be told
  from one with the identity (no corpus has one), so `group.rs` keeps its
  identity-member fallback, which would be wrong for Flash CC files if it
  ever fired (members there are absolute; the sample never triggers it).
- **jazari-xfl, after M1.** `WarningKind::Info` and `Error::Entry` are new
  (`WarningKind` is not `#[non_exhaustive]`). Style-less `cubics` Edges are
  kept in the model as edges with no styles (82% of the private sample's
  edges; the publisher drops them, and the raw `cubics` string is not kept
  for a future writer). Unlisted library files are read after the scenes,
  so their warnings come last. Motion-guide tweens the publisher cannot
  follow as Flash does are reported in the import report, not as publish
  diagnostics; a tween Flash itself publishes straight (a keyframe off the
  path) is not reported at all. `MorphHint` points are read as
  plain twips, which no Flash output confirms (Flash 8 JSFL cannot add
  hints, and hints injected through JPEXS are dropped by Flash 8).
- **jazari-as2.** Every compile runs on its own thread inside
  `catch_unwind`. There is no warnings channel on success, so constructs
  Flash compiles silently (an unknown scene name, for example) are silent
  here too. Diagnostics read `origin, line L, column C: message`.
- **jazari-text.** Only multi-line static text wraps; vertical metrics come
  from OS/2 (typo when `USE_TYPO_METRICS`, else win); alignment is absolute
  (left is the left edge even for right-to-left paragraphs); letter spacing
  is not applied to Arabic. The Arabic layout has no oracle: Flash 8 draws
  it unjoined, left to right.
- **jazari-preview.** `is_halted()` covers both halts and crashes; halts are
  not rebuilt automatically. Offscreen frame N means N `run_frame` calls, so
  timers do not fire offscreen. `render()` may put a frame off while one is
  in flight (section 9); `repaint_after()` then asks again after 100 ms.
  New API: `frames_in_flight()`, `renders_deferred()`, `root_playing()`.
- **jazari-publish.** Shapes equal up to scale are not shared as Flash 8
  shares them (a few anti-aliasing pixels, masks fixture); selectable,
  linked and device-font static text stay glyph runs where Flash 8 turns
  them into DefineEditText (reported as Info); `omit_trace` is not
  supported (Info). Shape tweens (after M1): Flash 8 merges the
  static raw shapes of several layers whose tweens end on the same frame
  into one DefineShape, we keep one character per layer (same pixels); a
  mitred stroke grows a DefineMorphShape2's start bounds by half its width,
  where Flash 8 grows them by the full width (bounds only); edge records use
  minimal bit widths, so `endEdgesOffset` can be a byte smaller than Flash's
  (equal records); a button state frame inside a shape tween shows the
  morph's start pose (DefineButton2 records carry no ratio). Depth
  planning (after M1): a movie clip or button reserves one depth where
  Flash 8 reserves at least two, and a graphic with several keyframes is one
  object while it continues where Flash 8 plans it frame by frame, so depth
  numbers (`getDepth()`) are smaller than Flash 8's; stacking order and
  identity are Flash's (`continuity`). After a classic tween's span Flash 8
  sometimes moves shapes to other depths (`tween-probes/swap` frame 11); we
  keep theirs (same pixels). Motion guides (after M1): curves follow Flash
  8's timing since 2026-11-10 (they moved at uniform arc length before, up
  to 101 twips off), within 1 twip; about 2 % of the frames on curves round
  to the other twip next to a half twip, where Flash 8's rounding is not
  pinned down, and straight tweens whose guide Flash ignores are a twip off
  on a few frames next to a half twip (`guides` `snap_*`), so the `guides`
  trace stays reported. A guide with more than 4096 segments is not
  followed (a bound against hostile files; Flash would follow it).
  Extrapolated, not probed: a guided tween toward another symbol follows
  the guide like any other; loops with equal ways round go forwards (and
  choose by arc length, not by Flash 8's measure); a keyframe off a curve
  in the middle of the way sits at its nearest point; distances are
  measured in the guided timeline's own coordinates, whatever the parent
  clip's scale.
- **jazari-app.** `--frame N` is a root frame of the movie and opens the
  scene that holds it. Hidden developer flags (`--test-movie`, `--test-swf`,
  `--stage-swf`, `--select-layer`, `--open-menu`, `--show-about`,
  `--dump-output`, `--screenshot-delay`, `--publish-to`) drive the app for
  automatic CPU-only checks. A Window menu toggles panels. The Output panel
  groups entries with the same level, source and message into one row with
  a count (a Group checkbox turns it off). The Test Movie panel ticks before
  drawing its toolbar and says "Stopped" when the root timeline is stopped.
  The `--screenshot` wait repaints only when the screenshot is due.

## 14. ActionScript 3 translation (`jazari-as3`)

Added after M1, on the `as3-translator` branch. Al-Jazari stays an
ActionScript 2 tool: AS3 is never supported as a language. An Animate
document whose `ActionScriptVersion` is 3 or more has its snippet-style
frame scripts translated to AS2 text, which the existing pipeline compiles
and publishes as SWF 8. The design, the mapping rules, the user's decisions
and what is implemented are in `docs/research/as3-to-as2.md`; tier 1 of it
(work-plan steps 1 to 12) is built. The milestone is read-only: AS3 scripts
are shown and translated, never edited.

```
crates/
  jazari-as3/              AS3 frame scripts -> AS2 text: lexer, parser, lowering rules,
                           diagnostics, the runtime class jazari.as3.Runtime (runtime/Runtime.as)
tests/fixtures/as3/<name>/ hand-written AS3 document fixtures: xfl/, expected-trace.txt, NOTES.md, input.txt
tools/as3-oracle/          the AS3 twin: an AS3 behaviour oracle in Ruffle's AVM2 (Python, asc.jar)
tools/oracle/fixtures/as3-runtime/   Flash 8 oracle runs of the runtime class (RESULTS.md)
```

Dependency direction: `as3` → `xfl`, `as2`; `cli` and `app` depend on
`as3`. `as3` never depends on `publish` or on Ruffle (its opt-in tests do,
as dev-dependencies). No registry dependency.

### Translation path

```
XFL ── jazari_xfl::open ──► Document (publish.actionscript_version >= 3)
        jazari_as3::lower_document(&Document) -> Lowered
          per timeline: parse every script, collect declarations (TimelineInfo),
          then lower each script with the rules (edits on token runs)
        Lowered { doc: AS2 copy, translations, diagnostics (summary first), summary }
        CompilerOptions + jazari_as3::add_runtime (virtual class jazari.as3.Runtime)
        jazari_publish::publish(&lowered.doc, …)   (unchanged)
        Lowered::remap(publish diagnostics) ──► CLI report / Output panel
```

- **Parser** (`lex`, `parse`, `ast`). Hand-written recursive descent over
  the whole AS3 frame-script grammar, with ES-style ASI, byte spans on every
  node, trivia kept on tokens, and recovery per statement. Class code,
  namespaces, conditional compilation and E4X are parsed only to be
  reported (`as3-unsupported`). `parse()` runs on a 16 MiB thread.
  `MAX_NESTING` bounds the recursion and `MAX_EXPR_DEPTH` the chains the
  parser builds in a loop (`a + b + …`, `a.b.c…`), so the tree is at most
  a few hundred levels deep; a longer chain is reported. The crate's own
  walks (lowering, `lint_flash8`, `as3_idioms`) run on such a thread too.
- **Rules** (`rules/`, `edit.rs`). Each rule replaces token runs and keeps
  the original argument text; line breaks inside replaced runs are written
  again, so the AS2 has exactly the AS3's lines (an identity line map; a
  debug assertion checks it). Calls to the runtime use the full class name.
- **Lowered copy.** Only frame scripts change (AS2 text, or nothing for a
  script with an error, which is then left out of the SWF while the
  publish continues); instance scripts and AS3 linkage class names are
  cleared with warnings; `actionscript_version` becomes 2, so the
  publisher's own AS3 summary never fires. Layer and frame structure stay
  identical, so origins and `frame_map` line up.
- **Diagnostics.** `As3Diagnostic { code, severity, span, message, help }`
  with stable kebab-case codes (`as3-syntax`, `as3-unsupported`,
  `as3-instance-absent`, …, `as3-internal`). At the boundary they become
  `jazari_as2::Diagnostic`s positioned by the shared `LineIndex` at the AS3
  line and character column. One summary diagnostic comes first; identical
  warnings are grouped once with a count. Each script is parsed and
  lowered inside `catch_unwind` (a panic is one `as3-internal` error for
  that script); a panic in the checks across scripts leaves every script
  out with one document-level `as3-internal` error.
- **Runtime class.** `jazari.as3.Runtime` (AS2, Flash 8-clean) holds AS3
  listener lists per target and event type and dispatches them from the AS2
  slots (`onRelease`, `onPress`, `onRollOver`, …) with `fn.call(owner,
  evt)`; it also keeps AS3's `enabled` apart from AS2's and gives computed
  goto frames for `_root`'s method form (`rootFrame`), converts values
  stored into `Number` and `String` variables as AS3 does (`num`, `str`),
  and gives AS3's `+`, `==` and comparisons where the translator knows the
  operands' types and AS2 reads them differently (`plus`, `equals`,
  `less`, `greater`, `lessEq`, `greaterEq`; `rules/operands.rs`).
  It is published as a `__Packages` class module only when a script
  uses it, and stays when a user class fails to compile. Its behaviour was
  checked against Flash 8's compiler and Flash
  Player 8 (`tools/oracle/fixtures/as3-runtime/RESULTS.md`).
- **Linter** (`lint`). `lint_flash8` finds, in generated text, AS2 that
  Rascal accepts and Flash 8 rejects or compiles differently; `as3_idioms`
  gives the `as3-idiom` infos for AS3 idioms in ActionScript 2 documents
  (they compile and do nothing).

### Additions to the other crates

Mostly additive, each tested in its crate. A few existing functions were
refactored in place to take the new options (jazari-preview `offscreen.rs`,
jazari-as2 `backend.rs`, jazari-cli `docdump.rs`, `commands.rs` and
`publishing.rs`, jazari-app `jobs.rs`).

- **jazari-xfl.** `PublishSettings` gains `document_class`,
  `as3_package_paths`, `as3_auto_declare`, `as3_strict` (raw integers),
  `as3_config_const` and `library_path`; `Linkage` gains `base_class`.
  `Document::scene_table()` gives each scene's display name (a blank name
  reads `Scene N`) and its 0-based first root frame, the shape of
  `SceneContext::scenes`. `jazari-publish` takes its scene names and
  starts from it (`Ctx::scenes`, for scene scopes and scene gotos);
  `jazari-publish/tests/scene_table_agreement.rs` checks the table against
  the published root layout and Flash's naming rule.
- **jazari-as2.** `CompilerOptions::virtual_classes` (fully qualified name
  → AS2 source) is consulted before the disk class paths and takes part in
  the cache key; `shadowed_classes()` lists the class files a virtual class
  hides. `LineIndex` is public (lines end at `\n`, `\r\n` or a lone `\r`;
  columns count characters), with `line_count()` and `line_start()`.
- **jazari-preview.** Headless runs take input: `Click { frame, x, y }`
  (stage pixels; a mouse move, press and release after tick `frame`, with
  no frame between them), `RunInput`, `run_headless_with()` and
  `OffscreenRenderer::render_input()`; each `RunStep` records the root
  frame after the step and its log lines. Headless runs use a viewport of
  the stage size at 100%. A click after the last frame is
  `PreviewError::BadClick`.
- **jazari-cli.** `publish` (and `compare`, and `publishing::publish_doc`,
  which `golden.rs` uses) lowers AS3 documents by itself
  (`publishing::lower`, `publish_with_lowering`); `--strict` keeps its
  meaning (exit 1 on any error), so it fails when a script was left out.
  ActionScript 2 documents get the `as3-idiom` notes.
  `dump <doc> --scripts --as2` prints, per frame script, its diagnostics
  and one row per line (status, AS3 | AS2, codes). `render` takes
  `--click <frame>:<x>,<y>` (repeatable) and `--frames-log` (the root
  frame after every tick, with its log lines).
- **jazari-app.** An AS3 document is lowered once at open
  (`OpenDoc::as3`); every build (stage, Test Movie, File > Publish)
  publishes the lowered copy with the runtime class and remaps its
  diagnostics. Output gets the translator's rows once, under the source
  "AS3"; after each build its summary row counts a script the compiler
  rejected as not published, as the CLI's summary does, and changes in
  place. The Actions panel shows [AS3] [AS2 (generated)] [Side by side]
  with one gutter of line marks, underlined diagnostics and a banner over
  unpublished scripts; Properties shows "n of m" scripts translated and the
  document class; the Timeline marks keyframes whose translation has an
  error. The class path now starts with the document folder, as the CLI's
  does. Hidden developer flags: `--actions-view`, `--select-line`,
  `--window-size`, `--close-tabs`.

### Tests

- `jazari-as3`: parser acceptance, rejection, recovery and fuzz tests;
  golden rule cases (`tests/rules/**`, each with `--- as3`, `--- as2` and
  `--- diagnostics`); the invariants of the design note's section 6.3 over
  the whole corpus (the same line count, an identity map, no internal
  error, a second translation byte-identical, the Flash 8 linter clean, and
  every published script compiling with Rascal and the runtime class), plus
  a deterministic mutation test; document-level tests.
- `jazari-cli/tests/as3_golden.rs`: each `tests/fixtures/as3/<name>` is
  published with lowering and run headless with its clicks injected as real
  mouse events; the trace must equal `expected-trace.txt` apart from the
  row's pinned known gaps. It also checks diagnostics (`unsupported`), the
  `getURL` targets (`links`), the AS2 behaviour of the same lines
  (`as2-silent`) and the `jazari-cli` binary end to end, and publishes
  `listeners` with a broken AS2 class on its class path (the runtime class
  stays, the listeners run). These fixtures have
  no `flash8.swf`, so `golden.rs` (unchanged) does not pick them up.
- `jazari-publish/tests/classes.rs`: a class that fails to compile leaves
  out only itself and the classes that need it, a virtual class stays, and
  two classes with a static `main` are both published, as Flash 8 does
  (the oracle run of `docs/research/as3-to-as2.md`, section 9.3);
  `hostile.rs` bounds the time of a chain of 1000 classes with a broken
  end.
- Opt-in, with `JAZARI_SAMPLES`: `jazari-as3` `tests/parser_samples.rs`,
  `tests/lowering_samples.rs` and `tests/samples.rs` (the last publishes the
  lowered sample and compares its root frame, frame by frame, with the
  sample's own SWF beside it, over every click path it discovers), and
  `jazari-cli` `tests/sample_clicks.rs`. They print counts and codes only.
- The AS3 twin (`tools/as3-oracle/twin.py --compare`) checks fixtures
  against AS3 as Ruffle's AVM2 runs it; it needs Java and is run by hand.
