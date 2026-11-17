# Al-Jazari Flash 8 fixtures: MANIFEST

> **Where the files are now.** Each fixture lives in this repository as `tests/fixtures/NAME/`:
> `NAME.fla`, `flash8.swf` (the published `NAME.swf`), `flash8-trace.txt` (the Test Movie output
> captured as `tracecap\NAME\trace.txt`) and `xfl/`. Paths below that start with `C:\dev\samples` or
> `C:\dev\oracle` name the places where the fixtures were built. `smoke/` is the first hand-made
> fixture: a red box on a 20-frame motion tween with `trace("hello from Flash 8");`, built by
> `make-smoke.jsfl`. No Test Movie trace was captured for it.

These fixtures test milestone 1 (open XFL, publish SWF8, preview in Ruffle). Each fixture was built
by the real Macromedia Flash 8 IDE (WIN 8,0,0,478), which also saved and published it. JPEXS
FLA Convert 3.0.0 (`--format CS5 --container xfl --charset WINDOWS-1256`) then turned each FLA
into XFL. Built on 2026-10-28.

```
C:\dev\samples\fixtures\NAME\NAME.fla          saved by Flash 8
C:\dev\samples\fixtures\NAME\NAME.swf          published by Flash 8 (default profile: Player 8, AS2, compressed)
C:\dev\samples\fixtures\NAME\xfl\              JPEXS output: DOMDocument.xml, LIBRARY\, PublishSettings.xml, conversion-report.txt
C:\dev\samples\fixtures\_src\                  generated inputs: alpha-disc.png, bars.jpg (Pillow), grad-src.swf (see gradients)
```

Builders and tools are in `C:\dev\oracle`:

| file | purpose |
|---|---|
| `fixtures\NAME.jsfl` | builder for one fixture. Each step is wrapped in try/catch and logged to `fixtures\NAME.log`, which ends with `FAILED STEPS: n` and `DONE`. |
| `run-jsfl.ps1` | launcher. Parameters: `-Script -Log [-TimeoutSec 120] [-StallSec 20] [-QuitGraceSec 20] [-KeepFlashOpen]`. Starts Flash with its working directory set to its own folder, waits for `DONE`, and prints the log. Kills Flash on timeout (exit 2), on a blocking dialog (exit 3; prints the dialog title and texts), or when Flash exits without `DONE` (exit 4). |
| `build-all.ps1` | `[-Names a,b] [-SkipTrace]`. Runs build, then JPEXS conversion, then trace capture for every fixture, strictly one Flash instance at a time. |
| `capture-trace.ps1` | `-Name X [-PlaySec n]`. Copies the FLA to `tracecap\X\`, runs Flash 8 **Test Movie**, and saves the Output panel to `tracecap\X\trace.txt`. |
| `swfdump.py` | SWF 8 dumper. Covers the header, shapes (styles, LINESTYLE2, focal gradients, per-style edge usage), PlaceObject2/3 (filters, blend modes, cacheAsBitmap, clip actions), buttons, text, fonts (code tables), bitmaps and AVM1 disassembly. |
| `xfl-summary.py` | readable summary of an XFL folder: layers, frames, elements, styles, filters and colour transforms. |
| `verify-fixtures.py` | the header and presence checks below, plus tag census, JPEXS notes and captured traces. |
| `make-images.py`, `make-gradient-swf.py` | regenerate `_src`. |
| `probe\` | the probe scripts and outputs behind the Flash 8 findings below (for reference; they log to `C:\dev\oracle`). |

**How the expected traces were obtained:** each SWF was played in Flash 8's own Test Movie player,
without mouse input, and the Output panel was saved. For every fixture the Test Movie SWF is
byte-identical (after zlib decompression) to the published `NAME.swf`. The traces below are
therefore what Flash Player 8 printed for exactly these files.

---

## Verification (all fixtures)

The first bytes were read with Python. Stage, fps and frame count come from the decompressed SWF header.

| fixture | FLA bytes | SWF bytes | first 8 bytes | sig | ver | stage | fps | frames | xfl/DOMDocument.xml | result |
|---|---|---|---|---|---|---|---|---|---|---|
| shapes-basic | 24064 | 860 | `43 57 53 08 be 03 00 00` | CWS | 8 | 550x400 | 12 | 1 | yes (69056 B) | OK |
| gradients | 23040 | 702 | `43 57 53 08 0f 03 00 00` | CWS | 8 | 550x400 | 12 | 1 | yes (55955 B) | OK |
| symbols | 34304 | 1144 | `43 57 53 08 c3 06 00 00` | CWS | 8 | 640x480 | 12 | 1 | yes (54079 B) | OK |
| tweens | 34304 | 2814 | `43 57 53 08 88 17 00 00` | CWS | 8 | 550x400 | 24 | 60 | yes (53259 B) | OK |
| as2 | 28160 | 3682 | `43 57 53 08 4e 1b 00 00` | CWS | 8 | 400x300 | 12 | 12 | yes (40467 B) | OK |
| text | 23040 | 11764 | `43 57 53 08 d5 3b 00 00` | CWS | 8 | 550x400 | 12 | 1 | yes (42393 B) | OK |
| bitmaps | 33280 | 8362 | `43 57 53 08 4b 22 00 00` | CWS | 8 | 550x400 | 12 | 1 | yes (41312 B) | OK |
| groups | 29696 | 1252 | `43 57 53 08 34 06 00 00` | CWS | 8 | 550x400 | 12 | 1 | yes (69374 B) | OK |
| masks | 35840 | 1833 | `43 57 53 08 ea 0a 00 00` | CWS | 8 | 550x400 | 12 | 20 | yes (81317 B) | OK |
| scenes | 32256 | 734 | `43 57 53 08 a0 05 00 00` | CWS | 8 | 550x400 | 12 | 13 | yes (52442 B) | OK |
| shapetweens | 43520 | 3361 | `43 57 53 08 20 16 00 00` | CWS | 8 | 550x400 | 12 | 24 | yes (135639 B) | OK |

Every JSFL log ends with `FAILED STEPS: 0` (after the workarounds below). Every `xfl\` folder contains
`conversion-report.txt`.

---

## Flash 8 JSFL problems found (all fixtures)

| # | API / situation | what happens in Flash 8 | workaround used |
|---|---|---|---|
| J1 | Launching `Flash.exe script.jsfl` with a non-ASCII current directory | Flash blocks on a modal "Flash 8 Language" dialog. | `run-jsfl.ps1` starts Flash in its install folder. |
| J2 | `doc.getCustomFill()` / `getCustomStroke()` (toolbar) | Returns a stub (`{style:"noFill"}` / `{style:"noStroke"}`). The toolbar cannot be read back; only `style`, `color`, `thickness`, `capType` and `joinType` set on the stub are honoured. | Solid fills: stub + `style` + `color` works (`"#RRGGBBAA"` gives alpha). |
| J3 | `setCustomFill()` with `linearGradient`/`radialGradient` built on the stub | **Broken.** Flash stores uninitialised memory as the gradient (random stops, matrix, spread; the SWF shows it too). Number and string colours, object literals and explicit matrices all fail. | Import `_src\grad-src.swf` with `importFile`, read a *valid* Fill via `mouseClick` + `getCustomFill("selection")`, then modify `colorArray`, `posArray`, `matrix`, `focalPoint`, `overflow`, `linearRGB` and `style`. All of these work on a valid object. |
| J4 | Gradient matrix | The Fill's `matrix` is applied verbatim in stage coordinates. It is not fitted to the drawn shape. | Each gradient gets an explicit box: `a = width/1638.4`, `d = height/1638.4`, `tx,ty` = centre (rotation via `b,c`). |
| J5 | `doc.importSWF(uri)` | Never returned; the script hung. | `doc.importFile(uri, false)`. |
| J6 | `importFile` of a SWF | DefineShape4 shapes are silently dropped. Shapes arrive as groups and need one `breakApart()`. A variant with two breakApart passes hung Flash once; the cause was not isolated. | The source SWF uses DefineShape3 only (linear and radial), and focal gradients come from `focalPoint`. One breakApart. |
| J7 | Setting `miterLimit`, `scaleType` or `strokeHinting` on the stub Stroke | `exportSWF` crashes Flash (exit 0xC000041D) or hangs. Left unset, strokes are stored with **miter limit 0 and scale "none"**, which is not the UI default. | A *valid* Stroke is read from a throwaway line on a temporary layer, which is then deleted. That object is reused as a template; colour must also go into `stroke.shapeFill`. All fixture strokes now have miter limit 3 and scale "normal" (1.5 where stated). |
| J8 | `stroke.shapeFill` (gradient strokes) | Ignored on the stub. | Draw a solid stroke, select it (`mouseDblClk` or `doc.selection=[shape]`), take `getCustomStroke("selection")`, set `shapeFill` to a valid gradient Fill, then `setCustomStroke`. |
| J9 | Fill object and bitmaps | There is no bitmap style. `getCustomFill("selection")` on a bitmap-filled shape reports `solid #ff0000` with matrix a=20, so a bitmap fill cannot be assigned to a new shape. | Break apart a bitmap instance (this yields a bitmap fill). For a non-rectangular bitmap fill, cut it with an oval stroke in merge mode and delete the outside region. |
| J10 | `doc.addItem()` / `library.addItemToDocument()` | Often returns `true` but places nothing, especially as the first placement after drawing. | Retry up to 3x (`addItem`, then `addItemToDocument`). Success is checked on the layer's element list, not on `doc.selection`. |
| J11 | Current layer | `doc.selection=[el]`, `mouseClick`, `setInstance*` silently move Flash's current layer. `addItem` and drawing then go to the wrong layer. In the first gradients build, every gradient shape landed on the import layer and was deleted with it. | `useLayer(name)` (`setSelectedLayers` + `currentLayer`) before every placement or drawing; the current layer is restored after `mouseClick`. |
| J12 | `tl.addNewLayer` | Adds above the current layer. New layers already span the timeline's full length. | `newLayer()` always adds on top. `insertFrames(n, false, len)` extends the shorter layers. |
| J13 | `doc.addNewText(rect)` | The rect width is ignored; fields are auto-expanding. | Accepted; real bounds are logged. |
| J14 | `getCustomFill("selection")` / `getCustomStroke("selection")` | They work. Before J3 was understood they returned the garbage that was stored, which is how J3 was found. | Used for read-back in the logs. |
| J15 | Edited document published directly | Flash keeps unused fill and line styles of edited shapes in memory (the deleted donut centre, a replaced stroke) and writes them into the SWF. They are not saved in the FLA. | Every builder saves, closes, **reopens the FLA and publishes from it**. The SWF therefore matches what JPEXS and Al-Jazari read. |
| J16 | Not in Flash 8 (no workaround needed) | `addNewPrimitiveOval`, `addNewPolystar`, `setPlayerVersion`, `setActionScriptVersion` are undefined. | Defaults are used. `fixtures\shapes-basic.profile.xml` (exported profile) confirms `<Version>8</Version> <ActionScriptVersion>2</ActionScriptVersion> <CompressMovie>1</CompressMovie>`. |
| J17 | Automation hiccups | The "Macromedia Product Registration" nag appears at random, usually at `fl.quit`. One run of the bitmaps builder hung (no dialog) in the place + `breakApart` step and passed on retry. | The launcher recognises the nag (kills Flash immediately after `DONE`; counts it as a blocking dialog before `DONE`). Timeouts kill Flash; rerun the fixture. |

APIs that worked as documented include `fl.objectDrawingMode`, `addNewRectangle/Oval/Line`,
`mouseClick/mouseDblClk`, `deleteSelection`, `breakApart`, `library.addNewItem/editItem`, `exitEditMode`,
`setInstanceAlpha/Tint/Brightness`, `colorMode` and the advanced colour fields, `addFilter`/`setFilterProperty`/`getFilters`,
`setBlendMode`, `cacheAsBitmap`, `createMotionTween` and its frame properties (`motionTweenRotate`, `...Times`, `tweenEasing`),
`symbolInstance.loop/firstFrame`, `actionScript` on frames and instances, frame `name` labels, the Text `setTextAttr`/`textType`/
`variableName`/`lineType` properties, `importFile` for PNG and JPEG, `saveDocument`, `exportSWF`, `testMovie` and `outputPanel.save`.

## How Flash 8 published these SWFs (matters when comparing our output)

- **Raw shapes on adjacent layers become one shape.** All raw shapes on a timeline (across layers, with no
  symbol between them) go into one DefineShape character with one "new styles" block per layer, at one
  depth. Example: shapes-basic has 7 layers and produces 1 DefineShape4 with 6 new-style blocks, placed at depth 7.
- **Shape tag version.** Flash 8 chooses the version itself. Solid fill-only shapes use DefineShape (v1).
  Most stroked shapes and focal gradients use DefineShape4. The bitmaps scene (bitmap fills plus one
  round/round stroke) uses DefineShape2.
- **Bitmap instances.** They are published as bitmap-filled rectangles (clipped, non-smoothed fills)
  inside the merged scene shape; there is no separate bitmap placement. Each instance's style block also
  carries an unused placeholder fill whose bitmap id is 65535.
- **Graphic symbols.** They are flattened into the parent timeline: each inner keyframe becomes its own
  DefineShape, swapped per frame with `PlaceObject2 move char=N`. No DefineSprite is written for them.
- **PlaceObject version.** PlaceObject3 is used only when there are filters, a blend mode or cacheAsBitmap;
  otherwise PlaceObject2. Filters always have the CompositeSource flag set, and passes = quality
  (low 1, medium 2, high 3). BevelFilter colours are written highlight first, then shadow (the SWF spec
  says the reverse).
- **FIXED8 rounding.** Drop-shadow strength 80% becomes 0.796875. Alpha 40% becomes multiplier 102/256
  (0.3984). Tint 60% becomes mult 0.398 + add 153. Focal point 180 becomes 180/256.
- **Dynamic text.** The HTML flag is set and the initial text is wrapped in `<p><font ...>` even though
  "render as HTML" is off. A device font (`_sans`) is still written as a DefineFont3 with 0 glyphs
  (5.4 KB of layout data).
- **Bitmap data.** JPEG data is embedded unchanged (DefineBitsJPEG2). PNG becomes DefineBitsLossless2
  format 5 (premultiplied). Flash's PNG import is **not bit-exact**: several channel values are shifted
  by 1, for example (230,40,40) becomes (230,39,39), (40,90,230) becomes (39,89,230), and alpha 1 becomes 2,
  111 becomes 112, 128 becomes 129.

## JPEXS conversion (all fixtures)

- `conversion-report.txt` is the same for every fixture apart from one extra line in as2:
  - 10 `PUBLISH_PROPERTY ... Unmapped publish property retained in the source model` lines
    (`PublishRNWKProperties::mediaCopyright/mediaDescription/mediaKeywords/mediaTitle/mediaAuthor/showBitrateDlog`,
    `PublishFormatProperties::generatorDefaultName/generatorFileName/generator`, `Vector::Template`);
  - `EXPORT_SCOPE ... Experimental authoring export`;
  - as2 also has `FONT_FACE [Page 1:1557]: Archived family has no installed matching face: _sans`.
- `PublishSettings.xml` agrees with Flash's exported profile: Version 8, ActionScriptVersion 2, CompressMovie 1.
  Empty values are omitted, and `TemplateFileName` is reduced to `Default.html`.
- Library symbols are written as `LIBRARY/symbol-N.xml` (with `<Include href="symbol-N.xml"/>`), not
  `LIBRARY/<name>.xml` as Flash CS5 does. The item name is only in the `name` attribute, so readers must
  follow `href`.
- Problems found are listed per fixture. The most important is that **tween easing comes out with the
  sign inverted** (see tweens).

---

## shapes-basic

- **Covers:** raw shapes on the main timeline (no symbols); solid fills (including alpha fills `#00CC00`
  a=0x99 and `#33AA33` a=0x80); ovals (curves); a rounded rectangle; two shapes with holes; strokes of
  1/4/10/20 px with caps none, round and square; joins miter/round/bevel plus miter with limit 1.5;
  overlapping shapes on three layers.
- **Stage / frames:** 550x400, white, 12 fps, **1 frame**. Merge drawing mode.
- **Layers (top to bottom):**

  | layer | content |
  |---|---|
  | `actions` | frame script |
  | `lines` | 12 horizontal lines, 45 px long. Rows y=30/70/110 are caps none/round/square; columns x=20/90/160/230 are widths 1/4/10/20; join round. |
  | `joins` | 4 columns at x=20/85/150/215. Each has a 50x50 rect outline (12 px `#336699`, y 150-200) and a V polyline (two lines, 10 px `#993366`, tip at y=240, feet at y=300). Columns: miter (limit 3), round, bevel, miter limit 1.5 (the V tip, miter ratio about 2.6, is cut to a bevel). |
  | `solid` | Rect `#3366CC` (300,20)-(380,80) without stroke; rect `#FFCC00` (400,20)-(480,80) with a 2 px miter-join stroke; oval `#CC3366` (300,100)-(400,160) with a 3 px stroke; circle `#33AA33` a=50% (410,100)-(470,160). |
  | `holes` | Donut `#008080`: outer oval (300,180)-(400,280), hole (325,205)-(375,255), no stroke. Square frame `#996633` (420,180)-(520,280) with a 50x50 hole and 2 px strokes on both contours. Each hole was made by drawing an inner shape in another colour, `mouseClick`-ing it and deleting it. |
  | `front` | Rounded rect (radius 15) `#0000FF` (380,310)-(520,380), 4 px black stroke. |
  | `mid` | Oval `#00CC00` a=60% (320,290)-(440,390). |
  | `back` | Rect `#FF0000` (260,300)-(400,390). |

- **Expected trace:**
  ```
  shapes-basic: frame 1
  ```
- **JSFL problems / workarounds:** J2, J7 (stroke template, so miter limits are 3 or 1.5 and scale is
  normal), J11, J15. No step failed.
- **JPEXS:** no warnings beyond the routine ones. The XFL matches the build: each layer's edge bounding
  box equals the drawn geometry (lines (20,30)-(275,110), joins (20,150)-(265,300), holes
  (300,180)-(520,280) and so on); hole contours carry the fill on the opposite side (`fillStyle0`);
  caps, joins, miter limits 3/1.5, `scaleMode="normal"` and weights are all preserved; alpha comes out
  as 0.50196 and 0.6. Every stroke has `sharpCorners="true"`, which matches Flash's `breakAtCorners=true`
  and only affects authoring.
- **SWF:** a single DefineShape4 (874 bytes) for all layers, PlaceObject2 at depth 7.

## gradients

- **Covers:**
  - linear 3-stop;
  - linear with alpha stops (0 / 255 / 128) rotated 90 degrees;
  - linear with linearRGB interpolation and reflect spread (34 px box);
  - radial;
  - radial with alpha stops;
  - focal radial with focalPoint +180;
  - focal radial with focalPoint -120 and repeat spread (40 px box) on a rectangle;
  - a 15-stop linear gradient (the Flash 8 maximum);
  - a linear gradient stroke (14 px) and a radial gradient stroke (10 px);
  - black backdrop bars, to show the alpha.
- **Stage / frames:** 550x400, bg `#E0E0E0`, 12 fps, **1 frame**.
- **Layers (top to bottom):**

  | layer | content |
  |---|---|
  | `actions` | frame script |
  | `stroke-radial` | Oval outline (260,320)-(400,395), radial `#FFFF00` to `#FF00FF`. |
  | `strokes` | Rect outline (25,330)-(215,385), linear R/G/B. |
  | `fills` | Row 1 (y 90-170): R1, R2, R3 at x 20/190/360. Row 2 (y 180-310): O1-O3 ovals at x 20/170/320 and a 75x130 rect at x 465. 15-stop rect at (440,320)-(540,395). |
  | `backdrop` | Bars y 120-140 and x 225-245. |

  The source-import layer was deleted before saving.

- **Expected trace:**
  ```
  gradients: frame 1
  ```
- **JSFL problems / workarounds:** J3 (the main one; the first build stored garbage gradients), J4, J5,
  J6, J7, J8, J11 (one build drew every gradient onto the import layer), J14, J15. No step failed in the
  final build.
- **JPEXS:** no warnings beyond the routine ones. All gradients are correct in the XFL: spread, `interpolationMethod`,
  alpha stops, all 15 entries and both gradient strokes (`SolidStroke` with a gradient `<fill>`).
  - **Focal ratio:** the XFL writes `focalPointRatio = focalPoint/255` (0.70588, -0.47059), while Flash 8's
    SWF stores FIXED8 `focalPoint/256` (0.7031 = 180/256, -0.4688 = -120/256). A publisher computing
    `round(0.70588*256)` gets 181, not Flash's 180. The difference is 1/256.
- **SWF:** one DefineShape4 with fill types 0x10, 0x12 and 0x13 (focal), and LINESTYLE2 with a gradient fill.

## symbols

- **Covers:** nested movie clips with instance names; colour effects alpha, tint, brightness and
  advanced; drop shadow, blur, glow, bevel and a two-filter stack; blend modes multiply, screen and add;
  cacheAsBitmap.
- **Stage / frames:** 640x480, white, 12 fps, **1 frame**.
- **Library:**
  - `Inner` (MC): orange disc r=20 with a black marker.
  - `Outer` (MC): layer `shape` holds a rounded rect 120x70 (`#3366CC`, 2 px stroke); layer `inner` holds
    `innerA_mc` at (-25,0) and `innerB_mc` at (30,0) scaled 0.5.
  - `Box` (MC): 60x60 with red, green, blue and white quadrants and a 2 px black border.
- **Main timeline (top to bottom):**

  | layer | content |
  |---|---|
  | `actions` | frame script |
  | `blend` | y=339.95 (Flash's placement rounding): `normal_mc` x90, `multiply_mc` x190, `screen_mc` x290, `add_mc` x390, `cache_mc` x560 (cacheAsBitmap). |
  | `filters` | y=200: `drop_mc` x80 (distance 8, angle 45, blur 6, strength 80%, high, `#333333`); `blur_mc` x200 (10x4, medium); `glow_mc` x320 (red, blur 12, strength 200%, low); `bevel_mc` x440 (inner, distance 5, angle 45, blur 5, strength 100%, highlight white / shadow black); `multi_mc` x560 (inner yellow glow blur 8, then drop shadow distance 6). |
  | `color` | y=70: `plain_mc` x220; `alpha_mc` x310 (40%); `tint_mc` x400 (`#0000FF` 60%); `bright_mc` x490 (-50%); `advanced_mc` x580 (R 50%+100, G 100%-60, B 20%+0, A 80%). |
  | `nested` | `outer_mc` at (90,70). |
  | `backdrop` | 8 vertical colour stripes (40-440, y 290-390) under the blend row. |

- **Expected trace:**
  ```
  symbols: frame 1
  nested: innerA_mc, innerB_mc
  innerB_mc._xscale = 50
  alpha_mc._alpha = 40
  drop_mc.filters.length = 1
  multi_mc.filters.length = 2
  multiply_mc.blendMode = multiply
  add_mc.blendMode = add
  cache_mc.cacheAsBitmap = true
  ```
- **JSFL problems / workarounds:** J7, J10 (several placements needed 2 to 4 attempts), J11, J15. No step failed.
- **JPEXS:** no warnings beyond the routine ones. Names, matrices, nesting, `blendMode`,
  `cacheAsBitmap`, filter order and parameters (quality 1/2/3, bevel `type=inner`) and colour
  transforms (`tintColor/tintMultiplier`, `brightness=-0.5`, advanced multipliers and offsets) are
  preserved. Two notes:
  - multipliers keep Flash's x/256 values: `alphaMultiplier=0.3984375`, not 0.4, and 0.80078125 for 80%;
  - the drop-shadow `strength` is 0.8 in the XFL but 0.796875 in the SWF.
- **SWF:**
  - PlaceObject2 for the colour-effect instances (cxform only); PlaceObject3 for filters, blend modes and cache;
  - `Inner` and the stripes are DefineShape (v1); `Outer`'s rect and `Box` are DefineShape4.

## tweens

- **Covers:** classic motion tweens with clockwise x1, counter-clockwise x2 and auto rotation; scale
  with ease-in -100 and ease-out +100; alpha 100 to 0 to 100; consecutive tweens on one layer (easing
  0, +50, -50); a 10-frame graphic symbol placed as loop (firstFrame 0), loop (firstFrame 7),
  play once (firstFrame 3) and single frame (firstFrame 6).
- **Stage / frames:** 550x400, white, 24 fps, **60 frames**. Frame 60 calls `stop()`.
- **Library:**
  - `Arrow` (MC): blue body (-30,-10)-(20,10) with a red tip (20,-5)-(30,5).
  - `Counter` (graphic): 10 keyframes. Frame n shows a bar from x=-40, `8*(n+1)` px wide and 16 px tall,
    in its own colour (`#E6194B`, `#3CB44B`, `#FFE119`, `#4363D8`, `#F58231`, `#911EB4`, `#46F0F0`,
    `#F032E6`, `#BCF60C`, `#000000`).
- **Layers (keyframes are 0-based):**

  | layer | content |
  |---|---|
  | `rotate_cw` | 0 (60,50), CW x1 to 23 (260,50), CCW x2 to 47 (60,50), hold to 59. |
  | `rotate_auto` | 0 (330,50), auto to 23 (500,50) rotated 90, hold. |
  | `scale_ease` | 0 (100,150) x1, ease -100 to 23 at x2, ease +100 to 47 at x0.5, hold. |
  | `alpha` | 0 at alpha 100, tween to 29 at alpha 0, tween to 59 at alpha 100 (330,150). |
  | `consecutive` | 0 (60,250) to 15 (200,250) [ease 0], to 30 (200,320) rot 90 [+50], to 45 (60,320) rot 180 [-50], hold. |
  | `graphics` | Counter instances at tx 106, 236, 366, 496, y 374.95 (addItem centres frame 0's bounds). |
  | `actions` | scripts on frames 0 and 59. |

- **Expected trace:**
  ```
  tweens: frame 1
  tweens: frame 60
  ```
- **JSFL problems / workarounds:** J10, J11, J12. No step failed.
- **JPEXS:** no warnings beyond the routine ones.
  - **Problem: easing sign inverted.** Flash 8 reports `tweenEasing = -100` (ease in). The SWF confirms a
    slow start: scale 1.0019, 1.0076, 1.0170, 1.0302 ... JPEXS writes `acceleration="100"`. Likewise +100
    becomes -100, +50 becomes -50 and -50 becomes +50. XFL convention, as also documented in
    `C:\dev\ref\fla-viewer\AGENTS.md`, is negative = ease in. Until this is fixed, an XFL-driven
    publisher will ease these tweens the wrong way.
  - Everything else is correct: rotate direction and count, `motionTweenScale`, keyframe spans, alpha
    colour, `loop`/`firstFrame`.
- **SWF:** tweens are baked into per-frame PlaceObject2 moves (402 PlaceObject2, 65 RemoveObject2,
  61 ShowFrame). `Counter` is flattened into 10 DefineShape characters swapped per frame, and `Arrow` is DefineSprite id 6.

## as2

- **Covers:** frame scripts (variables, functions, trace); frame labels with `gotoAndPlay("loop")`;
  `stop()` at the end; a 4-state button with `on(release)`; a clip with `onClipEvent(load)` and
  `onClipEvent(enterFrame)` that traces only three times; a dynamic text field bound to the variable `scoreText`.
- **Stage / frames:** 400x300, white, 12 fps, **12 frames**. Labels: `loop` = frame 5, `end` = frame 12.
- **Library:**
  - `Btn` (button): Up is green, Over yellow and Down red. Each is a 100x40 rect with radius 8 and a
    2 px stroke. Hit is a black 110x50 rect.
  - `Ticker` (MC): purple disc r=25.
- **Main timeline:**

  | layer | content |
  |---|---|
  | `actions` | scripts on frames 1, 5, 8 and 12 |
  | `labels` | `loop`, `end` |
  | `text` | dynamic field at (20,20), `_sans` 20 px, single line, var `scoreText`, initial text `score: ?` |
  | `clip` | `ticker_mc` at (300,220) |
  | `button` | `my_btn` at (110,220) |

- **Scripts:**
  - **Frame 1:**
    ```
    var passes = 0; function greet(who) {...} function add(a, b) {...}
    trace greet / add / typeof my_btn + ticker_mc._name
    scoreText = "score: 0"
    ```
  - **Frame 5:** `passes++`, a trace, `scoreText = "score: " + passes*10`.
  - **Frame 8:** `if (passes < 2) { trace; gotoAndPlay("loop") } else trace`.
  - **Frame 12:** trace `_currentframe` and `scoreText`, then `stop()`.
  - **`ticker_mc`:** `onClipEvent(load)` sets `this.n = 0` and traces; `onClipEvent(enterFrame)` traces
    while `n < 3`.
  - **`my_btn`:** `on (release) { trace("my_btn: release"); }`.

  The full source is in `fixtures\as2.jsfl` and the XFL.
- **Expected trace (no input):**
  ```
  frame 1: Hello, Flash 8!
  frame 1: add(2, 3) = 5
  frame 1: typeof my_btn = object, ticker_mc._name = ticker_mc
  ticker_mc: load
  ticker_mc: enterFrame 1
  ticker_mc: enterFrame 2
  ticker_mc: enterFrame 3
  frame 5 [loop]: pass 1
  frame 8: gotoAndPlay("loop")
  frame 5 [loop]: pass 2
  frame 8: continue
  frame 12 [end]: _currentframe = 12, scoreText = score: 20
  ```
  The frame-1 script runs before `onClipEvent(load)`. A click on the button would add `my_btn: release`.
- **JSFL problems / workarounds:** J7, J10, J11, J15. No step failed.
- **JPEXS:**
  - Warning `FONT_FACE: Archived family has no installed matching face: _sans`; the family name is kept.
  - All scripts, both labels, the 4 button frames, the clip actions, `variableName`, `lineType` and
    `autoExpand` are preserved.
- **SWF:**
  - functions compile to DefineFunction2;
  - clip actions are in PlaceObject2 (events `load` and `enterFrame`);
  - DefineButton2 uses condition `overDownToOverUp` (= release);
  - DefineEditText has the HTML flag set with initial text
    `<p align="left"><font face="_sans" size="20" ...>score: ?</font></p>`.

## text

- **Covers:**
  - static English text in Arial and Times New Roman, with multi-line content, left/center/right
    alignment, sizes 12/18/24/30, colours, and bold italic;
  - static Arabic text in Tahoma;
  - a dynamic text field with English text.
- **Stage / frames:** 550x400, white, 12 fps, **1 frame**.
- **Content** (bounds as Flash reported them; all fields are auto-expanding):

  | layer | content |
  |---|---|
  | `static` | `Left aligned, Arial 18\rsecond line of static text`: Arial 18, black, left, bounds (20,20) 196x46. |
  | | `Centered, Times 24\rline two`: TNR 24, `#CC0000`, center, (290,20) 191x59. |
  | | `Right aligned, Arial 12\ra third line follows\rand a fourth`: Arial 12, `#0033CC`, right, (20,110) 121x48. |
  | | `Bold Italic 30`: TNR 30, bold italic, `#008800`, (290,110) 173x37. |
  | `arabic` | U+0645 U+0631 U+062D U+0628 U+0627 U+0020 U+0628 U+0627 U+0644 U+0639 U+0627 U+0644 U+0645 ("marhaban bil-alam"): Tahoma 28, black, (20,200) 192x38. |
  | `dynamic` | `dyn_txt`: dynamic, single line, Arial 16, `#333333`, (20,290) 131x33, text `Dynamic text field`. |

- **Expected trace:**
  ```
  text: frame 1
  dyn_txt.text = Dynamic text field
  ```
- **Arabic, as expected:** Flash 8 stores the 13 base letters in logical order, exactly as typed
  (no presentation forms). It embeds Tahoma glyphs for U+0020 U+0627 U+0628 U+062D U+0631 U+0639 U+0644
  U+0645 and lays them out **left to right as isolated, unjoined letters**. The DefineText glyph
  sequence follows logical order (م ر ح ب ا space ب ا ل ع ا ل م).
- **JSFL problems / workarounds:** J13. No step failed.
- **JPEXS:** no warnings beyond the routine ones. Text, `\r` breaks, alignment, sizes, colours and the
  Arabic code points are preserved. Two notes:
  - Faces come out as PostScript names, with bold and italic folded into the name (the CS5 convention):
    `ArialMT`, `TimesNewRomanPSMT`, `TimesNewRomanPS-BoldItalicMT`, `Tahoma`. A reader needs a
    PostScript-to-family mapping.
  - XFL `width` excludes Flash's 2 px gutters, and the matrix tx/ty = left/top + 2.
- **SWF:**
  - 4 DefineFont3 tags containing only the glyphs used: Arial 25, TNR 17, TNR Bold Italic 12, Tahoma 8;
  - 5 DefineText tags plus the edit text, each followed by CSMTextSettings (6 in all; FlashType advanced anti-aliasing);
  - the dynamic field references the embedded Arial (font id 1) without `useOutlines`, so it renders as device text.

## bitmaps

- **Covers:**
  - an imported PNG with transparency and an imported JPEG;
  - plain placements;
  - a scaled and rotated placement of each;
  - a bitmap fill (a broken-apart JPEG);
  - a rotated, bitmap-filled oval with a stroke.
- **Stage / frames:** 550x400, bg `#CCE0FF` (shows the PNG alpha), 12 fps, **1 frame**.
- **Library:**
  - `alpha-disc.png`: 128x128 RGBA, lossless, smoothing off. Opaque quadrants, a 50% white ring and
    an alpha falloff.
  - `bars.jpg`: 160x120, "photo", imported JPEG data, smoothing off.
- **Placements:**

  | layer | content |
  |---|---|
  | `bitmaps` | PNG at matrix (1,0,0,1,26,26). PNG scaled 1.25 and rotated 30 (1.0825,0.625,-0.625,1.0825,100.7,180.7). JPEG at (1,0,0,1,220,20). JPEG scaled 0.75 and rotated -15 (0.7244,-0.1941,0.1941,0.7244,230.35,222.05). |
  | `bitmapfill` | JPEG broken apart at (385,20): a shape with a bitmap fill, matrix a=d=20. |
  | `bitmapfill-oval` | JPEG broken apart, cut by an oval stroke (400,235)-(540,335), outside deleted, rotated 20 degrees. Bitmap-fill matrix (18.79,6.84,-6.84,18.79,415.4,201.3), 2 px black stroke. |

- **Expected trace:**
  ```
  bitmaps: frame 1
  ```
- **JSFL problems / workarounds:** J7, J9 (no bitmap Fill object; break-apart workaround), J10, J17
  (one hang, passed on retry). No step failed in the final build.
- **JPEXS:** no warnings beyond the routine ones.
  - Media is written as `LIBRARY/bitmap-1.png` and `LIBRARY/bitmap-2.jpg`, plus `bin/bitmap1.dat` and
    `bin/bitmap2.dat`. `DOMBitmapItem` keeps `compressionType`, `allowSmoothing=false`,
    `useImportedJPEGData=true` and `sourceExternalFilepath="..\_src\..."`.
  - The JPEG is byte-identical to the source.
  - The PNG equals the pixels Flash 8 stored, not the source file, because of Flash's import shift
    (see the publishing notes). Compare against the SWF's DefineBitsLossless2, not `_src\alpha-disc.png`.
  - `DOMBitmapInstance` matrices are correct.
  - Both bitmap-filled shapes come out as `BitmapFill` with `bitmapIsClipped="false"` (the SWF uses
    repeating fills), with the right matrices.
- **SWF:**
  - DefineBitsJPEG2 (3744 bytes = the source JPEG);
  - DefineBitsLossless2 128x128 format 5;
  - one DefineShape2 holding everything. The four instances use clipped fills, each with the extra
    placeholder fill whose bitmap id is 65535. The two break-apart shapes use repeating fills.

## groups

- **Covers:** raw shapes grouped, one group per layer: untransformed, moved, scaled, rotated and skewed
  after grouping; three levels of nested groups, each transformed after grouping, the innermost holding a
  named movie clip; a group holding a movie clip that was scaled and rotated before grouping; two groups, a
  Flash 8 drawing object (rotated) and a raw shape on one layer; a group with a named instance inside a
  movie clip. Every group has its own colours, so SWF fill styles can be matched to XFL shapes. Purpose:
  settle how the XFL that JPEXS writes stores group member matrices.
- **Stage / frames:** 550x400, white, 12 fps, **1 frame**. Merge drawing mode, except the one drawing object.
- **Library:**
  - `Marker` (MC): blue body (-20,-10)-(12,10) `#3366CC` and red tip (12,-5)-(20,5) `#FF0000`.
  - `GroupClip` (MC): one group of a rect `#9966CC` (-40,-20)-(20,20), an oval `#FFCC00` (25,-15)-(45,5)
    and `Marker` `inclip_mc` at (0,30), rotated 30 after grouping.
- **Main timeline (top to bottom).** The right-hand column is the group's own matrix as Flash 8 reports it
  (JSFL `element.matrix` after the transform; Flash transforms about the group's centre, hence the
  translations).

  | layer | content: as drawn, then the transform applied after grouping | Flash's group matrix |
  |---|---|---|
  | `actions` | frame script | |
  | `clip` | `GroupClip` `clip_mc` at (340,330), scaled 0.8 and rotated 10: (0.7878,0.1389,-0.1389,0.7878,337.05,326.35) | (an instance) |
  | `stack` | group Ga: rect `#FF00FF` (40,290)-(140,370). Group Gb: oval `#00FFFF` (100,300)-(200,380), moved (10,0). Drawing object: oval `#FFAA00` (150,280)-(250,330), rotated 20. Raw rect `#DDDDDD` (20,270)-(260,390), drawn last. | Ga identity; Gb (1,0,0,1,10,0); drawing object (0.9397,0.342,-0.342,0.9397,116.35,-50) |
  | `symbol` | `Marker` `ingroup_mc` placed at (470,180), scaled 1.5 and rotated 90: (0,1.5,-1.5,0,470,180); raw rect `#999999` (400,150)-(420,210). Grouped, rotated 30, moved (0,10). | (0.866,0.5,-0.5,0.866,149.3,-187.15) |
  | `nested` | N1 = rect `#FF3333` (170,150)-(210,170) + `Marker` `nested_mc` at (230,160), rotated 45. N2 = N1 + oval `#3333FF` (250,140)-(290,180), scaled (1.25,0.8). N3 = N2 + rect `#33CC33` (160,200)-(300,215), moved (5,5), rotated -15. | N1 (0.7071,0.7071,-0.7071,0.7071,174.65,-101.65); N2 (1.25,0,0,0.8,-58.05,32); N3 (0.9659,-0.2588,0.2588,0.9659,-31.9,71.05) |
  | `skewed` | rect `#6633CC` (20,160)-(70,200) + oval `#CCCC00` (75,165)-(115,205), skewed (20,-10) | (1,0.1763,-0.364,1,66.4,-11.9) |
  | `rotated` | rect `#009999` (430,40)-(480,80) + oval `#996600` (485,45)-(525,85), rotated 30 | (0.866,0.5,-0.5,0.866,95.2,-230.4) |
  | `scaled` | rect `#CC0066` (290,40)-(330,80) + oval `#66CC00` (335,45)-(375,85), scaled (1.5,0.75) | (1.5,0,0,0.75,-166.25,15.65) |
  | `moved` | rect `#0066FF` (150,30)-(200,70) + oval `#FF9900` (205,35)-(245,75), moved (10,20) | (1,0,0,1,10,20) |
  | `plain` | rect `#FF0000` (20,40)-(70,80) + oval `#00AA00` (75,45)-(115,85) | identity |

- **Expected trace** (the script rounds to 2 decimals):
  ```
  groups: frame 1
  ingroup_mc: x=466.35 y=203.75 xscale=150 yscale=150 rotation=120
  nested_mc: x=227 y=179 xscale=104.94 yscale=104.94 rotation=17.62
  clip_mc: x=337.05 y=326.35 xscale=80 yscale=80 rotation=10
  inclip_mc: x=-9.65 y=26.1 xscale=100 yscale=100 rotation=30
  ```
- **The group member matrix rule (JPEXS XFL), with evidence:**
  - A `DOMGroup` never has a `<matrix>` or a `<transformationPoint>`. Flash's own group matrix (right-hand
    column above) is not written anywhere.
  - Every member has an explicit `<matrix>`, the identity included. That matrix is already the product of
    all enclosing group transforms and the member's own transform. It maps the member's local coordinates
    (its edges stay exactly as drawn) straight into the space of the timeline that holds the outermost group.
    Examples: in `nested`, `#33CC33` carries N3 = (0.965927,-0.25882,0.25882,0.965927,-31.9,71.05);
    `#3333FF` carries N3·N2 = (1.20741,-0.323517,0.207047,0.772736,-79.7,117); `#FF3333` carries N3·N2·N1 =
    (1.00017,0.317642,-0.707352,0.775162,110.1,-18.05) and `nested_mc` N3·N2·N1·translate(230,160) =
    (1.00017,0.317642,-0.707352,0.775162,227,179). In `symbol`, `ingroup_mc` carries G·own =
    (-0.75,1.29904,-1.29904,-0.75,466.35,203.75). Raw shapes inside groups therefore have non-identity matrices.
  - **Rule: use a member's matrix as it is and never multiply it by the enclosing groups** (there is nothing
    to multiply by). The absent `DOMGroup` matrix means identity. A member without a matrix never occurs in
    JPEXS output; reading it as identity agrees with everything here, while the fla-viewer rule "a member
    without a matrix inherits the group matrix" could not be tested. Real CS5/CS6 saves are not verified.
  - Member matrix applied to the XFL edges, against the edge bounds of the published shapes
    (`swfdump.py --shapes-full`; Flash bakes the transforms into the edges). All agree within 1 twip:

    | member | XFL edges (as drawn) | XFL member matrix applied | SWF |
    |---|---|---|---|
    | plain `#FF0000` | (20,40)-(70,80) | (20,40)-(70,80) | same |
    | moved `#0066FF` | (150,30)-(200,70) | (160,50)-(210,90) | same |
    | scaled `#CC0066` | (290,40)-(330,80) | (268.75,45.65)-(328.75,75.65) | same |
    | rotated `#009999` | (430,40)-(480,80) | (427.6,19.25)-(490.9,78.9) | same |
    | skewed `#6633CC` | (20,160)-(70,200) | (13.6,151.65)-(78.15,200.45) | same |
    | nested `#33CC33` | (160,200)-(300,215) | (174.4,186.6)-(313.5,237.3) | (174.4,186.6)-(313.55,237.3) |
    | nested `#3333FF` | (250,140)-(290,180) | (253.55,135.15)-(305.3,171.45) | same |
    | nested `#FF3333` | (170,150)-(210,170) | (159.9,152.2)-(214.05,180.45) | same |
    | symbol `#999999` | (400,150)-(420,210) | (390.7,142.75)-(438.05,204.7) | same |
    | stack drawing object `#FFAA00` | (150,280)-(250,330) | (149.45,274.45)-(250.5,335.6) | (149.45,274.45)-(250.45,335.6) |
    | `GroupClip` `#9966CC` | (-40,-20)-(20,20) | (-39.3,-37.2)-(32.65,27.4) | same |

    The PlaceObject2 matrices of the instances equal their XFL member matrices: `nested_mc`
    (1.0002,0.3176,-0.7074,0.7752,227,179), `ingroup_mc` (-0.75,1.299,-1.299,-0.75,466.35,203.75),
    `inclip_mc` (0.866,0.5,-0.5,0.866,-9.65,26.1). Composing with the group matrix again would be wrong: for
    `rotated`, Flash's group matrix times the member matrix gives (438.6,10.1)-(498.2,73.4).
  - **Drawing order.** JPEXS lists the merge-mode raw shape of a frame or group (a `DOMShape` without
    `isDrawingObject`) **after** the groups, drawing objects and instances beside it, but Flash draws it
    **underneath** them. In `stack` the XFL order is Ga, Gb, drawing object, `#DDDDDD`; the SWF draws
    `#DDDDDD`, `#FF00FF`, `#00FFFF`, `#FFAA00` from back to front (and JSFL lists the raw shape first). Inside
    groups it is the same: `symbol` lists (`ingroup_mc`, `#999999`) and publishes `#999999` at depth 11 under
    `ingroup_mc` at 12; `nested` lists (N2, `#33CC33`) and draws `#33CC33` first; `GroupClip` lists
    (`inclip_mc`, raw) and publishes the raw shape at depth 1, `inclip_mc` at 2. Everything else follows
    document order, the first element being the backmost. A reader or renderer must draw the raw shape first.
    Whether real CS5 XFL orders it the same way is not known.
- **JSFL problems / workarounds:** J10 (`Marker` and `GroupClip` placements needed 2 or 3 attempts), J11,
  J19 (members cannot be read back). Each group was made by locking every other layer, `selectAll()` and
  `group()`; Gb was selected with `mouseClick`. `moveSelectionBy`, `scaleSelection`, `rotateSelection`,
  `skewSelection` and `fl.objectDrawingMode` work. No step failed.
- **JPEXS:** no warnings beyond the routine ones. Problems: the group's own matrix and transformation point
  are dropped (members are right, so publishing is unaffected, but an editor cannot recover Flash's group
  box); the raw shape is listed last (see drawing order). The drawing object is `DOMShape
  isDrawingObject="true"` with its own matrix and its edges as drawn.
- **SWF:**
  - Group transforms are baked into the edges and the shapes are placed with the identity matrix; no sprite
    and no separate shape per group.
  - Raw content (raw shapes, group contents, drawing objects) is merged across layers into one shape until
    the next instance, with one new-styles block per group, drawing object or raw shape: id 1, DefineShape2
    with 8 blocks (plain, moved, scaled, rotated, skewed, `#33CC33`, `#3333FF`, `#FF3333`) at depth 8; then
    `nested_mc` at 9; `#999999` alone (DefineShape) at 11; `ingroup_mc` at 12; the `stack` layer (DefineShape2,
    4 blocks) at 17; `clip_mc` at 18. DefineShape2 when there are several blocks (DefineShape has no new
    styles), DefineShape for one.
  - Depths: each piece of raw content takes one depth and the merged shape sits at the depth of its topmost
    piece (pieces 1-8 at 8, 14-17 at 17); each `Marker` instance takes two depths (9-10, 12-13). Inside
    `GroupClip`: raw shape at 1, `inclip_mc` at 2.
  - Instance names inside groups are kept, and AS2 reaches them (see the trace).

## masks

- **Covers:** a raw-shape mask over one masked layer (A); a mask over two masked layers, raw stripes and a
  movie clip (B); a movie clip instance as the mask (C); a mask layer holding a raw shape and an instance
  (D); a motion-tweened mask, a movie clip (E); a masked layer holding a motion tween (F); a movie clip with
  its own mask over two masked layers (G); a mask layer holding two movie clip instances (H).
- **Stage / frames:** 550x400, white, 12 fps, **20 frames**; frame 20 calls `stop()`. The cases sit in 4
  columns x 2 rows of 125x170 cells (A-D on top, E-H below).
- **Library:**
  - `Box` (MC): 40x40, quadrants red `#FF0000`, green `#00CC00`, blue `#0000FF`, black, centred.
  - `Disc` (MC): grey `#666666` disc, r=45.
  - `MaskedClip` (MC), layers top to bottom: `mask` (mask: raw oval (-50,-70)-(50,70)); `box` (masked:
    `Box` `inner_box_mc` at (25,30), scaled 1.5); `bars` (masked: 8 horizontal bars `#911EB4`/`#46F0F0` in
    (-60,-80)-(60,80)).
- **Main timeline (top to bottom).** Stripe and grid colours: `#E6194B`, `#3CB44B`, `#FFE119`, `#4363D8`, `#F58231`.

  | layer | type | content |
  |---|---|---|
  | `actions` | normal | scripts on frames 1 and 20 |
  | `h_mask` | mask | H: `Disc` `h_disc1_mc` at (450,265) and then `Disc` `h_disc2_mc` at (505,330), both scaled 0.5 |
  | `h_art` | masked by `h_mask` | 5 horizontal stripes in (415,210)-(540,380) |
  | `g_clip` | normal | G: `MaskedClip` `maskedclip_mc` at (342,295) |
  | `f_mask` | mask | F: raw rect (160,250)-(255,350) |
  | `f_art` | masked by `f_mask` | `Box` `tweenbox_mc`, motion tween from (165,230) at x1 (frame 1) to (250,360) at x2 (frame 20) |
  | `e_mask` | mask | E: `Disc` `tweenmask_mc` scaled 0.5, motion tween from (40,295) (frame 1) to (105,295) (frame 20) |
  | `e_art` | masked by `e_mask` | 3x4 grid in (10,210)-(135,380) |
  | `d_mask` | mask | D: raw rect (425,35)-(475,95) and `Disc` `maskdisc_mc` at (495,140), scaled 0.6 |
  | `d_art` | masked by `d_mask` | 5 vertical stripes in (415,20)-(540,190) |
  | `c_mask` | mask | C: `Disc` `maskclip_mc` at (342,105) |
  | `c_art` | masked by `c_mask` | 3x4 grid in (280,20)-(405,190) |
  | `b_mask` | mask | B: raw rounded rect (160,50)-(255,160), radius 20 |
  | `b_art2` | masked by `b_mask` | `Box` `b_box_mc` at (245,160), scaled 1.5 (partly outside the mask) |
  | `b_art1` | masked by `b_mask` | 6 horizontal stripes in (145,20)-(270,190) |
  | `a_mask` | mask | A: raw oval (20,40)-(125,170) |
  | `a_art` | masked by `a_mask` | 5 vertical stripes in (10,20)-(135,190) |

- **Expected trace:**
  ```
  masks: frame 1
  maskclip_mc: movieclip, _x = 342
  maskdisc_mc._xscale = undefined
  tweenmask_mc._x = 40, tweenbox_mc._x = 165
  maskedclip_mc.inner_box_mc: inner_box_mc
  h_disc1_mc: movieclip, h_disc2_mc: undefined
  masks: frame 20, tweenmask_mc._x = 105, tweenbox_mc._x = 250
  ```
  `maskdisc_mc` and `h_disc2_mc` do not exist at run time, because Flash 8 did not publish them (see SWF).
- **JSFL problems / workarounds:** J10 (placements needed 2 or 3 attempts), J11, J12 (layers extended with
  `insertFrames`). The content was drawn first; then `layer.layerType = "mask"` on the mask layer and
  `"masked"` on the layers directly below it. Flash 8 has `layer.parentLayer`, and it already pointed at the
  mask. No step failed.
- **JPEXS:** no warnings beyond the routine ones. Mask layers are `layerType="mask"`. Masked layers have no
  `layerType` (normal) and `parentLayerIndex` = the index of their mask layer in the same `<layers>` list
  (in `MaskedClip`, `box` and `bars` have 0). Both elements of `d_mask` and of `h_mask` are kept (on `d_mask`
  the instance comes first and the raw shape last, the order described under groups). The tweens are classic
  motion tweens (`keyMode="7681"`, acceleration 0).
- **SWF (how Flash 8 publishes masks):**
  - The mask content is placed **directly** with a PlaceObject2 `clipDepth`; there is no wrapper sprite. A
    raw mask is a DefineShape; a movie clip mask is the clip's own DefineSprite, placed with its instance
    name (`maskclip_mc`, `tweenmask_mc`, `h_disc1_mc`).
  - **Only one element of a mask layer is published: the backmost.** On `d_mask` the raw rect (raw shapes
    are always underneath) is the mask and `maskdisc_mc` is dropped. On `h_mask` `h_disc1_mc` (placed first)
    is the mask and `h_disc2_mc` is dropped. Nothing warns; the trace shows `undefined` for both.
    ARCHITECTURE section 6 says to wrap the union of the mask layer's elements in a generated sprite; Flash 8
    does not do that. What the Flash 8 stage shows for such a layer was not checked.
  - Depths and clip depths:

    | case | mask: depth, clipDepth | masked content: depth |
    |---|---|---|
    | A | raw oval: 1, 3 | stripes 2 |
    | B | raw rounded rect: 4, 8 | stripes 5, `b_box_mc` 6 |
    | C | `maskclip_mc`: 9, 12 | grid 11 |
    | D | raw rect: 14, 16 | stripes 15 |
    | E | `tweenmask_mc`: 17, 20 | grid 19 |
    | F | raw rect: 22, 25 | `tweenbox_mc` 23 |
    | G | inside `MaskedClip` (placed at depth 26): raw oval 1, 5 | bars 2, `inner_box_mc` 3 |
    | H | `h_disc1_mc`: 32, 35 | stripes 34 |

    The clip depth is always one above the highest depth that the masked layers use, counting the second
    depth that each instance takes. `maskedclip_mc` takes depths 26-31, which matches 1 + the 5 depths its
    sprite uses. The gaps at 13 and 21 follow the two cases whose mask is an instance and are not explained.
    A publisher needs the order and the ranges, not Flash's exact numbers.
  - A tweened mask is one PlaceObject2 Modify per frame at the mask's depth (`clipDepth` only on the first
    placement); a tweened masked clip is like any other tween.
  - Masks inside a movie clip follow the same pattern inside its DefineSprite.
  - Flash 8 reuses one DefineShape for shapes that are equal up to scale and translation, through the
    placement matrix: the `a_mask` oval is `MaskedClip`'s mask oval (char 1) placed with
    (1.05,0,0,0.9286,72.5,105); the `a_art` stripes are the `d_art` stripes (char 2) with tx=-405; the
    `d_mask` rect is the `f_mask` rect (char 10) with (0.5263,0,0,0.6,340.8,-115). An XFL-driven publisher
    will write more DefineShape tags.
  - Every shape is DefineShape (v1: fills only, one style block). Frame 1's DoAction comes first, before
    any definition.

## scenes

- **Covers:** three scenes with frame labels and frame scripts that trace the scene, the frame and
  `_currentframe`; `nextScene()` and `prevScene()` (each followed by `play()`); an unqualified
  `gotoAndPlay(4)` in the second scene; `gotoAndPlay("Intro", 3)`; `gotoAndPlay("finale")`, a label in
  another scene; `gotoAndPlay("Outro", "outro")`; `stop()` at the end. A global counter `hops` makes the
  path deterministic and finite.
- **Stage / frames:** 550x400, white, 12 fps. Scenes `Intro` (4 frames), `Main` (5) and `Outro` (4): **13
  frames** in the SWF.
- **Library:** `Dot` (MC): black disc, r=12.
- **Each scene, layers top to bottom:** `actions`; `labels`; `dot` (a `Dot` motion-tweened from (75,y) to
  (475,y) over the scene, y = 120 / 200 / 280); `art` (raw rect (25,25)-(525,375) in `#FFD8D8` / `#D8FFD8` /
  `#D8D8FF`).
- **Labels and scripts** (frame numbers within the scene, root frames in brackets):

  | scene | labels | scripts |
  |---|---|---|
  | `Intro` [1-4] | `intro` = 1 | 1: `hops = 0` if undefined, trace. 3: trace. 4: trace, `nextScene(); play();` |
  | `Main` [5-9] | `main` = 1, `mainLoop` = 4 | 1: trace. 2: if `hops == 0`, set 1 and `gotoAndPlay(4)`, else trace. 4: trace. 5: `hops` 1 -> 2 and `gotoAndPlay("Intro", 3)`; 2 -> 3 and `gotoAndPlay("finale")`; otherwise `gotoAndPlay("Outro", "outro")`. |
  | `Outro` [10-13] | `outro` = 1, `finale` = 3 | 1: trace. 3: trace. 4: `hops` 3 -> 4 and `prevScene(); play();`, otherwise trace and `stop()`. |

  The full source is in `tools\oracle\fixtures\scenes.jsfl` and the XFL.
- **Expected trace:**
  ```
  Intro 1 [intro]: root 1
  Intro 3: root 3, hops=0
  Intro 4: nextScene(); play()
  Main 1 [main]: root 5
  Main 2: gotoAndPlay(4)
  Main 4 [mainLoop]: root 8, hops=1
  Main 5: gotoAndPlay("Intro", 3)
  Intro 3: root 3, hops=2
  Intro 4: nextScene(); play()
  Main 1 [main]: root 5
  Main 2: root 6, hops=2
  Main 4 [mainLoop]: root 8, hops=2
  Main 5: gotoAndPlay("finale")
  Outro 3 [finale]: root 12, hops=3
  Outro 4: prevScene(); play()
  Main 1 [main]: root 5
  Main 2: root 6, hops=4
  Main 4 [mainLoop]: root 8, hops=4
  Main 5: gotoAndPlay("Outro", "outro")
  Outro 1 [outro]: root 10
  Outro 3 [finale]: root 12, hops=4
  Outro 4: stop(), root 13
  ```
- **JSFL problems / workarounds:** `doc.renameScene(name)`, `doc.addNewScene(name)` (adds after the current
  scene and makes it current), `doc.editScene(i)` and `doc.timelines` work. J10 (2 placement attempts per
  scene), J12, J18 (the start-up language dialog blocked the first build and one trace capture; reruns
  passed). No step failed.
- **JPEXS:** no warnings beyond the routine ones. One `DOMTimeline` per scene, in order, named `Intro`,
  `Main` and `Outro`; labels are `name` + `labelType="name"`; scripts are preserved. `DOMDocument` has
  `currentTimeline="1"` and `nextSceneIdentifier="4"`.
- **SWF (how Flash 8 lays out scenes and compiles the gotos):**
  - The scenes are concatenated into the root timeline in order: `Intro` = root frames 1-4, `Main` = 5-9,
    `Outro` = 10-13. Nothing in the SWF names a scene: no FrameLabel for scene names and no
    DefineSceneAndFrameLabelData.
  - Frame labels are ordinary FrameLabel tags at the absolute frame: `intro` 1, `main` 5, `mainLoop` 8,
    `outro` 10, `finale` 12. `_currentframe` is the absolute root frame.
  - The gotos are resolved at compile time (GotoFrame takes a 0-based frame):

    | source, in scene | AVM1 |
    |---|---|
    | `nextScene()` in `Intro` | `GotoFrame 4` (the first frame of `Main`) |
    | `prevScene()` in `Outro` | `GotoFrame 4` (the first frame of `Main`) |
    | `gotoAndPlay(4)` in `Main` | `GotoFrame 7`, `Play`: a bare number is relative to the current scene |
    | `gotoAndPlay("Intro", 3)` in `Main` | `GotoFrame 2`, `Play` |
    | `gotoAndPlay("finale")` in `Main` | `GoToLabel 'finale'`, `Play` |
    | `gotoAndPlay("Outro", "outro")` in `Main` | `GoToLabel 'outro'`, `Play`: the scene name is dropped |
    | `stop()` | `Stop` |

  - `nextScene()` and `prevScene()` compile to a bare GotoFrame, which **stops** the playhead. The first
    build of this fixture called `nextScene()` without `play()`, and its Test Movie trace ended after
    `Main 1 [main]: root 5`. That is why the scripts add `play()`.
  - Because a scene-qualified goto with a label compiles to a plain GoToLabel, labels act as names on the
    whole root timeline; a label used in two scenes would resolve to one of them (not tested).
  - At a scene change the new scene's content takes the same depths: root frame 5 holds RemoveObject2 depth
    2 (the `Intro` dot), DoAction, FrameLabel `main`, DefineShape (the `Main` background), a PlaceObject2
    Modify with a new character at depth 1 (a replace) and a PlaceObject2 of the `Main` dot at depth 2 with
    `ratio=4`. Every scene uses depth 1 (art) and depth 2 (dot).
  - Order within frame 1: DoAction, FrameLabel, then the definitions and placements.

## Flash 8 JSFL problems found (groups, masks, scenes)

| # | API / situation | what happens in Flash 8 | workaround used |
|---|---|---|---|
| J18 | Starting Flash soon after another instance exited | Twice in this run Flash stopped at start-up on the modal "Flash 8 Language" dialog, although it was started in its own folder (J1). The script never started. | Rerun. `run-jsfl.ps1` (repository copy) now recognises the dialog before the script's log exists, kills Flash and relaunches after 10 s, up to 3 attempts, and every launcher waits 3 s after Flash exits before it releases the lock. The retry was added after both failures and has not been exercised yet. |
| J19 | Group members | `shape.members` is undefined in Flash 8, so group members and their matrices cannot be read back. `element.isGroup` was true for every shape on the groups fixture's `stack` layer, the raw shape and the drawing object included. `layer.frames[0].elements` lists the raw shape first. | Groups are made by locking every other layer, `selectAll()` and `group()`; the new group is found on the layer. The XFL and the SWF are the evidence for member matrices. |

## Repository tooling (tools/oracle)

The builders and tools listed at the top now also live in `tools/oracle/` of this repository (see its
`README.md`); `C:\dev\oracle` is unchanged. Differences:

- Builders get their paths from a prelude that `build-all.ps1` writes (`JZ_OUT`, `JZ_SRC`, `JZ_LOG`,
  `JZ_WORK`) and save straight into `tests/fixtures/NAME/` as `NAME.fla` and `flash8.swf`;
  `capture-trace.ps1` installs `flash8-trace.txt`. Logs, generated scripts and Test Movie copies go to
  `target/oracle/`.
- Every Flash launch takes the lock directory `target/flash8.lock` (one Flash at a time across agents).
- `build-all.ps1` needs `-Names` or `-All`, and `-OutRoot` builds into another folder.
- `swfdump.py --shapes-full` prints per-style edge bounds; GotoFrame2 shows its scene bias.
  `xfl-summary.py` prints group matrices, `parentLayerIndex` and per-style edge bounds.
  `verify-fixtures.py` reads the repository layout and checks that the Test Movie SWF equals `flash8.swf`.
- Check of the copy: gradients, bitmaps and smoke rebuilt with it into a scratch folder gave SWFs identical
  (after decompression) to the committed ones. groups, masks and scenes were built with it, and for each
  the Test Movie SWF equals `flash8.swf` after decompression.

---

## tween-probes

Small Flash 8 probes that pin down how the IDE bakes classic motion tweens, where the `tweens` and
`smoke` fixtures do not. They live in `tests/fixtures/tween-probes/NAME/` (`NAME.fla`, `flash8.swf`,
`xfl/`; no trace, the probes have no scripts) and are **not** picked up by the all-fixtures tests
(`tween-probes/` itself has no `xfl/`). `crates/jazari-publish/tests/tween_oracle.rs` compares our
output with each `flash8.swf` frame by frame. Built on 2026-10-28 (`decompose`, `undo` and `halves` on 2026-11-10,
the three `heldout` probes, `halfturns` and `halves2` on 2026-11-17) with the same Flash 8 IDE and JPEXS FLA Convert
3.0.0 as the other fixtures.

- **Builders:** `tests/fixtures/tween-probes/builders/NAME.jsfl`, run by
  `powershell -NoProfile -ExecutionPolicy Bypass -File tests\fixtures\tween-probes\builders\build.ps1 -Names NAME`
  (prelude + `tools/oracle/run-jsfl.ps1`, which takes the Flash lock; then JPEXS). Like the other builders
  they save, reopen and publish from the reopened FLA.
- **Held-out probes:** `heldout`, `heldout2` and `heldout3` hold random keyframe matrices (a fixed-seed generator in
  the builder), so that the rules below are scored on keyframes they were not fitted on. `heldout` and `heldout2`
  were built for a review of 2026-11-10 from the builders committed here (only their header comments differ); the
  rebuilds of 2026-11-17 give a `flash8.swf` byte-identical to the review's after decompression. `heldout2` hung twice
  in `addItem` (J29) before a rerun built it. `heldout3` was built afterwards, to choose the length table's near-entry
  window (below). `tween_oracle.rs` holds each layer's measured worst and pins the frames off per probe (a..d and
  tx/ty: `heldout` 649 and 242, `heldout2` 183 and 59, `heldout3` 417 and 149), so that a change of the rules shows
  there, better or worse. They (and `halfturns`) have no golden row of their own, only the default frame 1:
  `tween_oracle.rs` already compares every frame.

| probe | stage / fps / frames | covers |
|---|---|---|
| `matrices` | 800x600, 24, 121 | One `Arrow` clip per layer, one tween 0 → 120 between matrices set with `element.matrix`: rotation 0→6°, 42→48°, 84→90°, 0→90°, 0→−90°, CW x1 360°, 10→100°, 170→−170° (auto), scale x2 with 90°, skew x 40°, skew y 40°, mixed scales and skews, mirrored (−1,0,0,1) → 90°, "scale" off, anisotropic scale with 60°, CCW the long way, CW x2, rotate none, ease −40 on a 90° turn. |
| `tpoint` | 550x400, 24, 31 | Transformation point: `Arrow` (centred) and `Corner` (registration point at its top-left corner, so the transformation point is the centre (35, 10)) rotated 90°, scaled (2, 0.5), eased −100, CW x1 with 45° and x1.5, rotated about a corner; all with `rotateSelection` / `scaleSelection` / `moveSelectionBy`. |
| `ease` | 550x600, 24, 21 | Classic ease −100, −70, −30, 30, 70, 100 on a 400 px move; −50, 50, −100, 100 on a x3 scale (precise 16.16 data); ease 60 on a clip that turns 90°, doubles and fades to 20 %; custom ease curves: one segment overshooting (Flash clamps y to 1), two segments with a dip, a steep start, and a curve with a classic ease also set. |
| `color` | 600x400, 24, 21 | Colour effects: none → tint, tint → tint, brightness −50 → 70, alpha → tint, advanced → advanced, tint → none, alpha 100 → 7. Filters: drop shadow (all fields), glow, blur with quality low → high, bevel, drop shadow → drop shadow + blur, none → glow, glow → none, [blur, glow] → [glow, blur], Adjust Color 0 → (50, 30, −40, 60), drop shadow flags off → on. |
| `graphics` | 550x400, 12, 41 | The 10-frame `Counter` graphic (as in `tweens`) tweened 0 → 15: loop, loop with first frame 3, play once, single frame (6 → 2 at the end keyframe), loop → play once, sync on and off; two static layers with a second keyframe. |
| `decompose` | 800x500, 24, 61 | How a keyframe's lengths and angles come from its matrix: an identity start keyframe (no undo step) tweened to an end matrix set raw in 16.16 units, its x axis `(a, b)` and y axis `(d, −c)` truncated and rounded cos/sin of 6, 10, 15, 23, 30, 40, 42, 45, 55, 63, 72, 84, 140 and 190°, 65536 ± 1-2 on an axis, a doubled 30° one, longer, shorter and arbitrary ones (30 layers). |
| `undo` | 800x650, 24, 61 | How a start keyframe is undone: turns by 6, 10, 17, 23, 30, 37, 42, 45, 48, 55, 63, 72, 84, 96, 110, 135, 150, 170, 190, 215, 240, 265, 290, 315, 340 and 355° set with `element.matrix` (`ut*`, truncated) and made with `rotateSelection` (`ur*`), turns rounded to 16.16 set raw (`un*`), axis-aligned scales (`us*`), scaled, skewed and mirrored matrices and `scaleSelection` + `rotateSelection` (`uc*`), each tweened back to the identity (73 layers). |
| `halves` | 860x895, 24, 41 | Translations next to a half twip: a `Dot` moved by whole twips over 40, 2, 3, 6, 10 or 12 frames (500 up, down, left, right; the moves of `guides`' `snap_off` and `guide-probes/offpath`'s `s_on_15` and `e_on_5`; 0.5 and 1.5 twips a frame; eased), each plain (`p_*`), on a guided layer whose guide Flash ignores (`g_*`) and along a straight guide (`f_*`, 8 of them). |
| `halves2` | 1000x960, 24, 81 | More plain moves onto exact half twips, a `Dot` per layer, no guide, no ease: axis moves of −100, −300, −500, −700, −900, −1100, −1500, −2500, +700 and +2500 twips over 40 frames (`a_*`); dy = −500 with dx = 100, 400, 800, 1600, 3200 and −1600, (1600, +500) and the axes swapped, (−500, 1600) (`b_*`); (0, −250) and (800, −250) over 20 frames, (0, −1000) and (3200, −1000) over 80 (`c_*`) (22 layers). |
| `heldout` | 900x620, 24, 61 | Held out, random matrices set raw in 16.16 units: pure turns with uniform scales at both keyframes, some CW/CCW and some with "scale" off (`ra*`); anisotropic and skewed keyframes (`kb*`); the identity to a random turn (`ia*`); a random start to the identity (`ui*`); the identity to end axes `(65536, 1024·i − k)`, `k` from 20 to 300 (`ne*`) (56 layers). |
| `heldout2` | 900x620, 24, 61 | Held out: axis-aligned scaled start keyframes, every fourth mirrored, tweened to a random turn or to the identity (`ax*`); the identity to end axes `(65536, 1024·i − k)`, `k` from 1 to 60 (`nf*`); skewed keyframes turning 180° ± 8° (`sk*`) (32 layers). |
| `heldout3` | 900x620, 24, 61 | Held out, built after the near-entry window was fitted: the identity to a turn with two random scales (`la*`); to end axes `(M, n)`, `M` random and `n/M` 1 to 60 under a table entry, steeper than 45° on odd layers (`nm*`); random starts to the identity (`ui*`); random pure turns (`ra*`) (56 layers). |
| `halfturns` | 900x620, 24, 61 | How each axis turns: exact half turns (0 → 180° auto, CW and CCW; 180 → 0°, 10 → −170°, −170 → 10° and 90 → −90° auto, `p*`); mirrored start keyframes (x or y flipped, one scaled) to the identity or a turn, auto, CW and CCW (`ms*`); the identity to a mirrored end keyframe (`me*`); mirrored at both keyframes (`mb_a`); skewed keyframes turning 180° + d (d = −8, −2, 0, 2, 8) with a skew change of ±12°, auto (`sa*`), and d = ±4, CW and CCW (`sc*`); a 20° turn with a skew change of ±170° (`kz*`); CW and CCW tweens whose y axis turns 3° or 5° against the x axis, once with one whole turn (`cs*`) (43 layers). |

**What Flash 8 does (all reproduced by `crates/jazari-publish/src/tween/`):**

- **Progress.** Step k of n is `round(k·65536/n)` in 16.16. The classic ease is
  `t + s·t − s·t²` (`s` = IDE ease / 100, −100 = ease in) in 16.16 integers: `s` and `t²` rounded to 16.16,
  `s·t` rounded, the sum rounded. A custom ease curve is evaluated at the exact `k/n` and truncated to
  16.16. One progress drives the matrix, the colour and the filters.
- **Rotation uses a quarter-degree sine table** with a quirk: between entries the value moves by
  `(T[i+1] − T[i]) · (x − i/4)` with the distance in degrees, so within each 0.25° cell the sine climbs at a
  quarter of the right rate and jumps at the next entry (0.05° → 14/65536, 0.25° → 286). `cos x = sin(90° − x)`.
  Each sine/cosine is rounded to 16.16.
- **Decomposition** (`decompose`, `undo`), in Flash's units: a keyframe's **angles** (the rotation, of `(a,b)`; the
  skew angle, of `(d,−c)`) are the arctangent of `|y/x|` **rounded to 16.16** first, or, when that ratio is above 1,
  90° less the arctangent of its rounded reciprocal, then rounded to 1/65536 degree (a truncated 6° matrix,
  65176/6850, is 5.99990°, not `atan2`'s 5.99976°: `r0_6` frame 21 lands on the 1° table entry only this way; a 55°
  vector is 38/65536° away from the smaller-over-larger ratio). A **length** is, approximately (see the residuals),
  the larger component times `√(1 + r²)`, `r` the smaller over the larger component rounded to 16.16, the root from a
  65-entry table (`r` in steps of 1/64, entries truncated to 16.16) interpolated from the entry below and rounded, or
  within 8 units of `r` under the next entry from that entry down, truncated; the product rounded. Like Flash 8's own
  lengths it is up to 2.5/65536 off `|v|`: a truncated 6° matrix (`|v|` = 0.9999844) has length exactly 1, a
  truncated 10° one 65537/65536. Scales are always positive (a mirrored keyframe is 180° apart). **Each axis turns
  its own way** between its keyframe angles, by the rotate mode (auto = short way; CW/CCW = that direction plus whole
  turns): the rotation from `ry0` to `ry1`, the y axis from `rx0` to `rx1` (`halfturns`: in a CW tween a y axis
  turning 3° back turns 357° forward, as the probe predicted; the rotation plus the short-way skew change, the rule
  before, left 20 of its 43 layers off on every in-between). In auto mode an **exact half turn keeps its sign** (180°
  → 0° is −180°, 0° → 180° is +180°), so a mirrored keyframe tweened to the identity turns its x axis by −180°. Each
  turn is scaled by the 16.16 progress **in 1/65536 degree and rounded** (`r0_6` frame 36 lands on the 1.75° entry only
  this way). **Rotate "none" does not rotate at all**: the angle stays at the start keyframe's until the end keyframe,
  and the y axis only follows the skew change. Scales move in 16.16 (the difference scaled by the 16.16 progress);
  "scale" off keeps the start scales.
- **The transformation point moves on a straight line** between its two keyframe positions (Flash 8 stores it as
  a stage point in whole twips; with `Corner` a plain lerp of `tx, ty` was up to 82 px off).
- **The in-between matrix is built in Flash's own units**, by fixed-point concatenation (each product of a 16.16
  factor rounded to a whole unit, halves up) of the start keyframe's matrix with a delta about the start keyframe's
  transformation point `P0`: `M0 · (L0⁻¹ about P0) · S · K · T(P)`, where `L0⁻¹` undoes the start keyframe's linear
  part (`undo`: an axis-aligned one by the reciprocals of `a` and `d` **rounded** to 16.16, 1/1.5 → 43691; any other by
  the exact inverse, each entry **truncated** to 16.16; each of the 73 layers fits one matrix only, and it is this
  one), carrying `−P0` as Flash's inverse does (the products for `P0` rounded, then negated, so a product ending in
  exactly half a twip rounds away from zero: `us2_05` is 2 twips off on every frame otherwise; left out for the
  identity), `S` is the scale step, `K` the axes from the sine table and `P` the frame's transformation point rounded
  to twips. The roundings are what Flash 8 publishes: `tp_corner_scale`'s ty runs on even twips only (5044 where the
  exact value is 5043.34, because `d·5200` and `d·5000` are rounded separately), `ease_all` leaves its constant ty of
  4200 on 3 frames (scale and turn are two steps), the still `scale_ease` clip of `tweens` moves by 1 twip on frame 36,
  and `r42_48` (a turned start keyframe) comes out 2-3/65536 smaller than the table values. With the identity start
  keyframe and the point at the registration point it reduces to a lerp of `tx, ty`.
- **Colour:** both keyframes are first rounded to SWF units (multipliers ×256, offsets); each of the eight numbers
  then moves linearly with halves rounded up. Tint, brightness, alpha and advanced all behave the same; a change of
  mode (alpha → tint) is just the same interpolation.
- **Filters:** lists are aligned by kind like a diff; filters only at one end fade from/to a neutral copy (blur,
  strength and distance 0, colour and flags kept). Strength moves in whole percent, truncated; colour channels
  (alpha included) move by a truncated delta; quality (passes) by a truncated delta (low → high: 1 until halfway,
  then 2); blur, distance and angle (degrees, then truncated to radians 16.16) are linear; flags keep the start
  values. Adjust Color interpolates its parameters (the matrix itself is not calibrated).
- **Graphic symbols:** in a tween the graphic keeps playing from the start keyframe's first frame; at the end
  keyframe the end instance's own loop mode and first frame apply. Inserting a keyframe after a graphic makes the
  IDE store the continued first frame (0 + 15 → 5), so "sync" changes nothing at publish time.

**Known residuals** (bounds asserted per layer in `tween_oracle.rs`):

- Exact: `tweens`, `smoke`, `ease` (but `custom_and_classic`, 1 twip on two frames), `tpoint`, `color`, `graphics`,
  and 14 of the 19 `matrices` layers, every plainly turned one included (`r0_6`, `r84_90`, `r10_100`, `r170_m170`,
  `ccw_long` were 1-7/65536 and up to 2 twips off before the lengths, angles and undo above; the frames with a..d off
  on the probe went from 624 to 46, those with tx/ty off from 126 to 16). `decompose` is exact on 23 of 30 layers and
  `undo` on 60 of 73.
- **Flash 8's arctangent is a few 1/65536 degree off** the arctangent of the rounded ratio (40°: −9, 30°: +2, 42°:
  +2; no table, CORDIC or 16.16-radian model tried reproduces it). It only shows where an in-between lands next to a
  sine table entry, which then lands on the entry's other side: about 200/65536 at scale 1 (`skew_x`, `skew_y`,
  `decompose` `d30`/`d40*`, `undo` `ut30`/`ur30`/`ut37`/`ur240`: a 30° turn over 60 frames lands next to an entry on
  every frame), more at larger scales (`aniso` 314, `no_scale` 321, `skew_xy` 272, `decompose` `d2x30` 369, `undo`
  `uc15_30` 277), translations within 1 twip (2 on `undo` `ur30` and `uc08_50`). `no_scale` is pinned as a regression:
  4 such frames instead of 2 (worst 316 → 321/65536) and one more at 2/65536 and 1 twip, 5 frames off where it had 2;
  `skew_xy` went from 78 frames off to 15 and `aniso` from 58 to 6.
  Fitting each end keyframe's angle (our lengths kept) on the identity-start layers of `decompose`, the three
  `heldout` probes, `halfturns` and `matrices` gives 190 intervals, none in conflict, all a function of the 16.16
  ratio `r`: Flash 8's angle less `atan(r)` is about 0 to +2 (1/65536 degree) for `r` under 0.7, −4 at 0.73-0.77,
  −8 to −9 from 0.78 to 0.84, −4 at 0.886, +2 at 0.900, +8 to +16 at 0.937-0.960 and 0 at 1. Tried on 2026-11-17
  without a match: `atan` tables uniform in `r` (steps 1/32 to 1/4096, entries and interpolation rounded or
  truncated); the angle in radians quantised to 2^−14..2^−30 with eight degree factors (16.16, float32, 3.14159, …);
  CORDIC (14-29 steps, angle tables in 16.16 degrees, 2^−20..2^−30 radians or binary angles, shifts floored, rounded
  or truncated); `asin`/`acos` of a component over the table length or `|v|`; a truncated ratio; Taylor steps from
  table nodes (1/2 to 1/64, orders 1-3). An odd polynomial needs degree 13 to fit them all (11/65536 from `atan` at
  worst) and is no known approximation.
- **Lengths are approximate.** The table gives Flash 8's length for 84 of the 85 vectors fitted on `decompose` and
  `undo`, for `(69512, 69511)` (`tpoint`, `guides`) and for 27 of the 36 fitted on `heldout` and `heldout2`; the others
  are 1-2 units off (`(65536, 18282)`: 68039 in Flash 8, 68038 here; `(93461, 6335)`: 93678 and 93676). Further under
  an entry than the window, Flash 8 takes the root from that entry down for some vectors and not for others at the
  same distance: of four vectors 50 under, `decompose` `d30`'s `(56755, 32768)` and `(65536, 26574)` take it (65536 and
  70719), `(65536, 54222)` and `(65536, 14286)` do not. No 65-entry table in 16.16 (entries within 3 of
  `√(1 + (i/64)²)`) with linear interpolation gives all 121 fitted lengths, however `r`, the interpolation and the
  product are rounded (the best misses 4), and a search of 1,320 variants (table steps of 1/16 to 1/256, entries of 16
  to 52 bits, each rounding) found none above plain interpolation's 110 of 121. The window is fitted, not shown to be
  Flash 8's rule: the data bound it to 8..11 (`heldout2` `nf3`, 8 under, takes the entry; `nf4`, 12 under, does
  not). It replaced a window of 128 fitted on `decompose` and `undo` alone, which gave 20 of the 36 held-out lengths
  and left 834, 240 and 512 frames with a..d off on the three held-out probes where 8 leaves 649, 183 and 417
  (with the y axis rule above; `heldout3` was built afterwards to choose; plain interpolation gives the same there,
  29 more frames on `heldout2` and 21 on `tpoint`).
  Pinned regressions of that choice, both on `(56755, 32768)`: `decompose` `d30` has a..d off on 32 frames instead of 7
  (worst 196 both) and 1 twip on one frame; `undo` `ut240` on 29 instead of 1 (24/65536 against 23), 1 twip on 4.
- `halfturns` is exact but the arctangent residual above (`msx_s_a`, `mb_a`, `sa1p`, `sa4p`, `kzp`: about 200/65536
  on 1-30 frames) and 1-3/65536 on five skewed layers (`sa3p`, `sc1*`). Before each axis turned its own way
  (2026-11-17), turns of about 180° with a skew and mirrored keyframes were off on every in-between, up to
  223700/65536, at 0c91446 as well: `heldout` `kb6`, `heldout2` `ax3`, `ax7`, `ax11` and `sk*`, and 20 `halfturns`
  layers. A review had found them and tried the auto-mode half of the rule; `halfturns` was built for it, with CW,
  CCW and mirrored end keyframes.
- **Translations next to a half twip** (`halves`): Flash 8 rounds 101 of 930 tx/ty values of the plain tweens the other
  way than `P0 + (P1 − P0)·q` rounded half up, exactly the same frames with a guide it ignores, so it is not a guide
  matter; which frames depends on both coordinates of the move (`p_diag` and `p_y500m` move by the same `dy`), and no
  formula tried (exact `k/n`, float32 or double lerps in twips or pixels, travel by length) reproduces it. Along a
  straight guide the guide model is exact on 5 of 8 moves. `halves2` (22 more plain moves, every one landing on
  half twips) narrows it. Here a step `k` counts from the tween's first keyframe (`k` = 0, of `n`), so step `k` is
  the root's frame `k + 1`, the number `tween_oracle.rs` and the golden rows print. With the exact `k/n`, rounded
  half up, Flash 8 differs only on exact half twips, each time by rounding the half twip down (to the smaller stage
  coordinate, whatever the direction of the move; an error the other way would round up as half up does, so it
  cannot show). That leaves 20 frames of `halves`' plain tweens (`p_y500m` and `p_x500m` steps 9 and 19, 16 of
  `p_diag`'s 20 half-twip steps), but 177 frames of `halves2` where the 16.16 progress leaves 155 (both pinned in
  `tween_oracle.rs`), so exact `k/n` is no better. The steps depend on the move alone, not on where it starts
  (`b_1600` from 509.95 px and `p_diag` from 125 px; `b_m1600`, dx = −1600, too; `b_swap` the same steps in x), and
  on both of its coordinates: over 40 frames −500 twips gives steps 9 and 19 (root frames 10 and 20), −700 steps 7,
  19, 29 and 39, −2500 seven steps, +700 nine (step 5 among them, where `k/n` = 1/8 is exact), −100 and −300 none;
  with dy = −500, dx = 100 gives step 9 only, 400 seven steps, 800 thirteen, 1600 sixteen and 3200 fifteen,
  (1600, +500) none; (0, −250) and (800, −250) over 20 frames none, (0, −1000) over 80 thirteen and (3200, −1000)
  thirty-five. Also tried on 2026-11-17 without a match: `k/n`, `k·(1/n)` or `(k/24)/(n/24)` and the product `d·q`
  rounded to 10 to 64 mantissa bits (float32, double, x87 extended) in twips or pixels; `(q·L)·(d/L)`, `d·(q·L)/L`
  and the guide walker's `d − (d/L)·L·(1 − q)` in float32, double and extended; the length table and the sine table
  (polar).
- **A private Animate lesson** (against Animate's own SWF, counts only; the root and the one sprite timeline these rules
  change): small matrix differences went from 32 at 0c91446 (19 root, worst 4/65536; 13 in the sprite) to 26 with the
  near-entry window of 128 (21 root, worst 5/65536; 5) and 21 with the window of 8 (16 root, worst 5/65536; 5),
  translations within 1 twip throughout; 8 large differences in that sprite are pairing artefacts, the same in every
  build. `sample_parity.rs` pins the root count and worst. Animate takes a keyframe's length as `|v|`, not Flash 8's
  table: with `|v|` the window-128 build differed on 18 root matrices.
- **A held-out Flash 8 probe** (17 layers of turned or scaled start keyframes over 61 frames, built for a review and
  kept outside the repository) confirmed the fixed-point products when they came; it was not rerun for these rules.
- Per-property custom ease curves (`useSingleEaseCurve = false`) are not probed: Flash 8 hung on
  `setCustomEase("position", …)` with a single curve off. JPEXS writes the five per-property curves (linear) plus
  `all` for single-curve tweens; the reader uses `all`.

**JSFL problems found:**

| # | API / situation | what happens in Flash 8 | workaround used |
|---|---|---|---|
| J20 | `element.getTransformationPoint` / `setTransformationPoint` | Not defined in Flash 8 (CS3+). | A symbol whose registration point is a corner (`Corner`): `addItem` puts the transformation point at the bounds centre. |
| J21 | Setting `element.matrix` | The transformation point stays where it was **on the stage** (its local position changes), so a tween between such keyframes does not move. The matrix is stored truncated to 16.16 (cos 6° → 65176/65536). | `matrices` accepts it (rotation data only); `tpoint` and `ease` move with `moveSelectionBy`, `rotateSelection`, `scaleSelection`. |
| J21b | Setting `element.matrix` to a pure turn (`a = d`, `b = −c`) rounded to 16.16, and `rotateSelection` | Flash 8 stores some turns one unit off what was asked: `(64541, 11380)` (10° rounded) is stored as `(64540, 11380)`, as `rotateSelection(10)` stores it; 42° and 48° likewise; 6° and 135° are kept. Matrices that are not pure turns are stored as given (`decompose`). | `undo` reads every start keyframe back (`un*` match `ur*` there); the XFL holds what Flash stored. |
| J22 | `doc.getFilters()` on an instance without filters | Flash hung (killed after the timeout). | Only call it on instances known to have filters. |
| J23 | `frame.setCustomEase("position", …)` with `useSingleEaseCurve = false` | Flash hung. | Per-property curves left out. |

**JPEXS:** routine conversion reports only. The classic ease sign is inverted for every strength (IDE −70 is written
`acceleration="70"`), as in `tweens`; custom curves, rotate modes, scale, sync, colour effects, filters,
transformation points and graphic loop settings are exported correctly.

---

## shapetweens

- **Covers:** classic shape tweens (`tweenType="shape"`), one case per layer: square → circle with a colour
  change; ease −100 (IDE: in), +100 (IDE: out) and +40; a stroked rect → stroked oval (2 px black → 8 px magenta);
  a stroke-only line (2 px → 10 px, caps none); a 2-stop horizontal linear gradient → a 3-stop vertical one; an
  alpha fill (100 % → 20 %); two separate squares → two circles on one layer; square → "house" pentagon with blend
  distributive and with blend angular; a shape tween inside a movie clip and inside a looping graphic symbol; a tween
  followed by a static keyframe and a blank keyframe; two chained tweens (6 and 7 frames); a stroke appearing
  (none → 6 px); a 60x16 bar → 16x60 bar (the classic shape-hint case, here without hints).
- **Stage / frames:** 550x400, white, 12 fps, **24 frames**; frame 24 calls `stop()`. Merge drawing mode. A 4x4
  grid of 135x98 px cells, cell (c, r) at (10 + 135c, 5 + 98r).
- **Library:**
  - `Morpher` (MC, 11 frames): layer `morph`, square `#336699` (−25,−25)-(25,25) shape-tweened over frames 0-10 to
    a circle `#FF9900` r=20; layer `actions` traces on frames 1 and 11, `stop()` on 11.
  - `MorphG` (graphic, 8 frames): circle `#CC0066` r=20 shape-tweened over frames 0-6 to a 30x50 rect `#0066CC`,
    held to frame 7.
- **Main timeline (top to bottom; keyframes 0-based; depth = Flash 8's depth for the layer):**

  | layer | cell | content | depth | SWF |
  |---|---|---|---|---|
  | `actions` | | scripts on frames 0, 7, 12, 18, 23 (+`stop()`) | | |
  | `sq_circle` | 0,0 | square `#FF0000` → circle `#0000FF`, 0-12 | 18 | DefineMorphShape id 19, 11 edge pairs |
  | `ease_in` | 1,0 | 40 px square moves 70 px right, `tweenEasing` −100, 0-12 | 17 | id 18, 4 pairs |
  | `ease_out` | 2,0 | the same, +100 | 16 | id 17 |
  | `ease_mid` | 3,0 | the same, +40 | 15 | id 16 |
  | `stroke` | 0,1 | rect `#FFCC00` + 2 px `#000000` → oval `#00CCCC` + 8 px `#CC00CC` (round/round) | 14 | DefineMorphShape2 id 15, 17 pairs in 2 segments |
  | `stroke_only` | 1,1 | line 2 px `#0000FF` → diagonal 10 px `#FF6600`, caps none | 13 | DefineMorphShape2 id 14, 1 pair |
  | `gradient` | 2,1 | rect, linear red/yellow (0, 255) horizontal → oval, linear blue/white/green (0, 128, 255) vertical | 12 | id 13, 11 pairs |
  | `alpha` | 3,1 | circle `#00AA00` a=100 % → larger circle a=20 % | 11 | id 12, 8 curve/curve pairs |
  | `two_shapes` | 0,2 | squares `#FF0000` and `#0000FF` → circles `#00CC00` and `#FFCC00` | 10 | id 11, 21 pairs in 2 segments |
  | `blend_dist` | 1,2 | square `#CC6699` → house `#6699CC`, `shapeTweenBlend` distributive | 9 | id 10, 8 pairs |
  | `blend_ang` | 2,2 | the same, angular | 8 | id 9, the same records |
  | `in_graphic` | 3,2 | `MorphG` instance at (515,250), loop from frame 0 | 7 | morph id 8 placed with the instance matrix |
  | `in_clip` | 3,2 | `Morpher` `morph_mc` at (450,250) | 5 (and 6) | DefineSprite id 7 (morph id 5, end shape id 6) |
  | `static_blank` | 0,3 | square → oval 0-7, static rect keyframe 12, blank keyframe 18 | 4 | id 4, 12 pairs |
  | `chain` | 1,3 | square → circle 0-6 → wide rect 6-13 | 3 | ids 3 and 20, 12 pairs each |
  | `stroke_add` | 2,3 | rect `#99CC00` without stroke → the same rect with a 6 px `#006600` stroke | 2 | DefineMorphShape2 id 2, 8 pairs in 2 segments |
  | `rotate` | 3,3 | bar 60x16 → bar 16x60 (same centre), 0-12 | 1 | id 1, 4 line/line pairs |

- **Expected trace:**
  ```
  shapetweens: frame 1, morph_mc._currentframe = 1
  morph_mc: frame 1
  shapetweens: frame 8, morph_mc._currentframe = 8
  morph_mc: frame 11
  shapetweens: frame 13, morph_mc._currentframe = 11
  shapetweens: frame 19, morph_mc._currentframe = 11
  shapetweens: frame 24, morph_mc._currentframe = 11
  ```
  The root frame-1 script runs before the clip's.
- **Builder:** `tools/oracle/fixtures/shapetweens.jsfl` (`build-all.ps1 -Names shapetweens -PlaySec 4`). The house is a
  rectangle whose top edge is split, the new vertex raised 30 px and the roof edges straightened (J25). No step failed.
- **Verification:**

  | fixture | FLA bytes | SWF bytes | first 8 bytes | sig | ver | stage | fps | frames | xfl/DOMDocument.xml | result |
  |---|---|---|---|---|---|---|---|---|---|---|
  | shapetweens | 43520 | 3361 | `43 57 53 08 20 16 00 00` | CWS | 8 | 550x400 | 12 | 24 | yes (135639 B) | OK |

  Tags: DefineMorphShape x15, DefineMorphShape2 x3, DefineShape x5, DefineShape4 x2, DefineSprite x1, DoAction x7,
  PlaceObject2 x214, RemoveObject2 x22, ShowFrame x35. The Test Movie SWF is identical to `flash8.swf`.

## shapetween-probes

Two more Flash 8 documents for questions the fixture leaves open. They live in
`tests/fixtures/shapetween-probes/NAME/` (`NAME.fla`, `flash8.swf`, `xfl/`; no scripts, no trace) and are built by
`powershell -NoProfile -ExecutionPolicy Bypass -File tools\oracle\fixtures\shapetween-probes\build.ps1 -Names blend,styles`
(prelude + `run-jsfl.ps1`, which takes the Flash lock, then JPEXS). The builders sit in that subfolder so that
`build-all.ps1 -All` does not build them as top-level fixtures. Both are 550x400, 12 fps, 12 frames, every tween
from frame 0 to frame 10, held to 11.

| probe | covers | SWF |
|---|---|---|
| `blend` | six shape pairs, each once with blend distributive (x < 275) and once angular (270 px to the right): square → 4-point star, circle → star, star → square, square → square with a sawtooth bottom, house → square, circle → square | 12 DefineMorphShape; each angular morph equals its distributive twin record for record after the shift |
| `styles` | linear 3 stops → 2 stops; linear → radial; two fills → one; one fill → two; stroke caps none / joins miter → round / round; stroke → no stroke; solid → linear gradient; a 50 % alpha stroke around a fill | 5 DefineMorphShape, 3 DefineMorphShape2 |

| fixture | FLA bytes | SWF bytes | first 8 bytes | sig | ver | stage | fps | frames | xfl/DOMDocument.xml | result |
|---|---|---|---|---|---|---|---|---|---|---|
| shapetween-probes/blend | 31744 | 1395 | `43 57 53 08 ef 0a 00 00` | CWS | 8 | 550x400 | 12 | 12 | yes (104885 B) | OK |
| shapetween-probes/styles | 28672 | 1538 | `43 57 53 08 fe 08 00 00` | CWS | 8 | 550x400 | 12 | 12 | yes (86587 B) | OK |

## How Flash 8 publishes shape tweens (shapetweens and shapetween-probes)

Checked with `swfdump.py` (it now decodes DefineMorphShape and DefineMorphShape2; `--shapes-full` lists every
start/end edge pair) and `tools/oracle/fixtures/morph-xfl-vs-swf.py XFL_DIR FILE.swf`, which turns each XFL
`<MorphShape>` into edge lists and matches it with the SWF's morph shapes.

- **One character per tween span.** Each shape-tween keyframe gets its own morph character, defined just before
  its first placement; start = that keyframe's shape, end = the next keyframe's. Root raw shapes keep stage
  coordinates and are placed with the identity matrix; a morph inside a symbol keeps symbol coordinates.
- **Tag version.** DefineMorphShape (46) when neither keyframe has a stroke; DefineMorphShape2 (84) as soon as one
  has (`stroke`, `stroke_only`, `stroke_add`, and in `styles` the caps, stroke → none and alpha-stroke cases). v2
  bounds: `startEdgeBounds`/`endEdgeBounds` are the edge bounds; `startBounds`/`endBounds` grow them by half of that
  end's stroke width (`stroke`: start (29,122)-(91,184) around edges (30,123)-(90,183); the end grows by 4 px for
  8 px); the flags byte has UsesScalingStrokes = 1. v1 bounds are the edge bounds.
- **Edges come from the XFL `<MorphShape>`, one to one.** Every morph of the three documents (18 + 12 + 8) equals
  the `<MorphShape>` that JPEXS wrote: one StyleChange per `MorphSegment` (start records: moveTo `startPointA`; end
  records: moveTo `startPointB`), then one edge pair per `MorphCurves` (start edge to `anchorPointA` through
  `controlPointA`, end edge to `anchorPointB` through `controlPointB`). **Units:** a MorphShape point uses the XFL
  number syntax, but the value is twips / 256: twips = value × 256 (`#FFFFFE.0C, #FFFFFE.0C` is (−500, −500) twips,
  the `Morpher` square's corner). Read as twips or as pixels, none of the 18 fixture morphs matches. A private
  Animate CC sample measures the same way (MorphShape extents × 256 = keyframe edge extents, median over its four
  tweens). JPEXS reads and writes `MorphHint` points as plain XFL numbers (a decimal 9040 came back as `#2350.00`).
- **Equal edge counts.** Flash splits edges so that both sides have the same number of records, and starts each end
  contour where it matches best (square corner ↔ circle's leftmost point), inserting tiny or zero-length edges:
  `Morpher` pairs the square's 12 records (sides split 0.2-0.3 px off their middles, three 0.1-0.2 px edges at
  corners and one zero-length edge) with the circle's 8 curves and four 0.1 px lines. All four pairings occur
  (line/line, line/curve, curve/line, curve/curve).
- **Straight or curved, per side.** A side is written as a straight edge when its XFL control point lies within
  2 twips (each axis) of the chord midpoint, and as a curve otherwise: 534 straight sides were within 2 twips, 180
  curved sides 3 twips or more away. `isLine="true"` (JPEXS) always meant line/line (98 pairs), but 89 line/line
  pairs have `isLine="false"`, so it cannot decide.
- **Style changes.** Only `fill0` and `line` are used, as morph style indices (1-based); `fill1` is always 0. Later
  segments set only what changes, so a fill segment that follows a stroke segment keeps `line` = 1 and the outline
  is stroked twice (`stroke`, `stroke_add`, `styles/alpha_stroke`: the 50 % alpha stroke looks darker during the
  tween than on the end keyframe). The stroke segment comes first. A moveTo is left out on the side whose pen is
  already there (`stroke` segment 2 has an end moveTo only). End records hold moveTo-only StyleChanges after a zero
  NumFillBits/NumLineBits byte.
- **Morph styles.**
  - A tween without strokes still has one MorphLineStyle: width 0 → 0, `#000000` alpha 0 at both ends, selected by
    every segment.
  - Solid colours interpolate RGBA (`alpha`: a255 → a51).
  - A stroke at one end only: the other end is width 0, `#000000` alpha 0 (`stroke_add`: 0 px → 6 px `#006600`;
    `stroke_gone`: 4 px `#0000FF` → 0 px).
  - Caps, join, miter limit and scale come from the **start** stroke (`caps`: none/miter 3 → round/round is
    published none/none/miter 3).
  - Gradient records pair by index; the shorter list is padded with copies of its last record (2 → 3: start
    `0:#FF0000 255:#FFFF00 255:#FFFF00`; 3 → 2: end `0:#FFFF00 255:#000000 255:#000000`); each end keeps its matrix.
  - Solid → gradient: a gradient whose start records repeat the solid colour at the end's ratios and whose start
    matrix is the end matrix (`solid_grad`).
  - Linear → radial: the **start** type wins (the morph is linear with the radial's colours; the static end keyframe
    then shows the true radial).
  - Unequal fill counts: a contour is reused. Two squares → one circle gives two segments that both end on the
    circle (fills `#FF0000 → #00CC00` and `#0000FF → #00CC00`); one square → two circles duplicates the square
    (`#FF0000 → #00CC00`, `#FF0000 → #FFCC00`). The XFL segments already say so.
- **Ratio.** On the k-th frame after the start keyframe (1 ≤ k < n, n = the span's duration) the morph gets a
  PlaceObject2 *move* whose `ratio` is the classic-ease progress of motion tweens, `classic(round(k·65536/n), IDE
  ease)` in 16.16 (`crates/jazari-publish/src/tween/ease.rs`), IDE −100 = ease in. All 365 ratios of the three
  documents agree. n = 12: linear 5461, 10923, 16384, ..., 60075; ease −100: 455, 1821, 4096, 7282, ..., 55069;
  +100: 10467, 20025, 28672, ..., 65081; +40: 7463, 14564, 21300, ..., 62078; n = 7: 9362, 18725, ...; n = 10:
  6554, 13107, .... The first placement has no ratio field (ratio 0), also when it happens after frame 1 (the
  graphic's loop restart), unlike movie clips. 65535 is never written.
- **End keyframe.** A morph followed by a static keyframe: RemoveObject2, DefineShape, then a new PlaceObject2 at the
  same depth (root frame 8 for `static_blank`; frame 11 inside `Morpher`; every loop of `MorphG`). A morph followed
  by another tween: DefineMorphShape, then PlaceObject2 *move* with the new character and an explicit `ratio=0`
  (`chain`, frame 7). Static → morph (graphic loop restart): Remove + Place. Static → static: *move* with a new
  character (`static_blank`, frame 13). Blank keyframe: RemoveObject2 (frame 19).
- **Depths and merging.** A morph sits at its layer's depth (one per layer; a movie clip instance takes two) and is
  never merged with other layers. When the tweens end, static raw shapes of adjacent layers that change on the same
  frame become one shape at the topmost layer's depth, with one style block per layer: on root frame 13 `rotate` +
  `stroke_add` become one DefineShape4 at depth 2, and the eleven layers `blend_ang` ... `sq_circle` one DefineShape4
  (11 blocks) at depth 18; each probe ends with one DefineShape2 / DefineShape4 for all its layers. `chain`, whose
  end keyframe comes a frame later, stays alone at depth 3 although depths 2 and 4 are static then.
- **Tag order within a frame:** RemoveObject2 (ascending depth), DoAction, then by ascending depth each definition
  directly before its PlaceObject2, and the ratio moves.
- **Blend has no effect on the SWF here.** In `blend` and in the fixture's house case, angular and distributive give
  identical records (JPEXS writes `shapeTweenBlend` on the DOMFrame and `mappingType="angular vertex"` on the
  MorphShape).
- **Flash 8 recomputes morphs; shape hints were not tested.** Flash 8 JSFL has no shape-hint API (J24), and the GUI
  was not automated (the machine's desktop is in use). A JPEXS round trip was tried outside the repository: this
  fixture's XFL with one `anchorPointB` moved by 20 px and three `MorphHint`s added to `rotate`, converted with
  `--format F8`, opened in Flash 8 and published as it was, after toggling the blend and after toggling the tween
  type: all three SWFs held the original morphs, and the re-saved FLA held the recomputed segments and an empty hint
  list (J27). So Flash 8's SWF is its own deterministic correspondence, which is what it stores in the FLA and what
  the XFL `<MorphShape>` holds. How hints change the records is unknown.

**JSFL problems found:**

| # | API / situation | what happens in Flash 8 | workaround used |
|---|---|---|---|
| J24 | Shape hints | No JSFL API: no document, timeline, frame or shape member mentions hints, and `Flash.exe` holds no such JSFL name. Frames have `tweenType = "shape"`, `shapeTweenBlend` ("distributive" / "angular") and `tweenEasing`. | Hints left out. |
| J25 | Editing shape geometry | `HalfEdge.getVertex()` / `getNext()` do not follow an edge's control order. After `Edge.splitEdge(t)` the shape object's vertex list is stale, and the halves are quadratic (`isLine` 0) with their controls on the old line. | Find edges by `getControl(0)` / `getControl(2)`; one `beginEdit`/`endEdit` per change, then fetch the shape again; straighten with `setControl(1, midpoint)`. Flash publishes such collinear curves as straight edges. |
| J26 | `element.left/top/width/height` of a shape-tweened keyframe | Reports the union of the start and end shapes. | Accepted; edge counts are logged. |
| J27 | Morph data in a FLA written by JPEXS (`--format F8`) | Ignored: Flash 8 recomputes the morph from the keyframes, drops injected `MorphHint`s and saves the recomputed segments. | None (finding). |

The first probe run found a Flash 8 instance running while `target\flash8.lock` did not exist; `run-jsfl.ps1` handed
the script to it, and the script's `fl.quit` closed it.

**JPEXS:** routine conversion reports only. Notes:
- `<MorphShape>` with `morphSegments` and `morphHintsList` is written on the tween's start DOMFrame and matches the
  SWF (above). `MorphShape@acceleration` is always 0; the ease is on `DOMFrame@acceleration` with the **sign
  inverted**, as for motion tweens (IDE −100 → `acceleration="100"`, +40 → `-40`).
- Shape-tween frames get `keyMode="1538"` (Animate writes 17922) and `motionTweenRotate="auto"`; the end keyframe has
  `keyMode="1536"`.
- `MorphSegment` style indices point into the FLA's own morph style table, which the XFL lacks: they number start
  and end styles in order of first use (`two_shapes` (0,1) and (2,3); two → one fill (0,1), (2,1); one → two fills
  (0,1), (0,2); strokes (0,1); no stroke (0,0)). The private Animate CC sample writes (0,0,0,0) for a one-fill tween
  with equal styles at both ends, but (−1,−1,0,1) for a stroke tween with equal styles, so the convention is not
  settled. Resolve a segment's styles from the keyframe shapes instead.
- JPEXS's XFL writer declares `MobileSettings.xml` as UTF-16 but writes UTF-8, and its own XFL reader then refuses
  that file (XFL → F8 conversion); the declaration had to be fixed by hand for J27.

---

## continuity

When does an element of a keyframe **continue** the instance of the previous keyframe (same depth, a PlaceObject2
move, its AS2 state and handlers kept) and when is it a **new** instance (RemoveObject2 + PlaceObject2), and which
depth does each element get? Built on 2026-10-31 by `tools/oracle/fixtures/continuity.jsfl` (same Flash 8 IDE, same
JPEXS); `tools/oracle/continuity-model.py` is the rule written out and checked against `flash8.swf`.

- **Stage / frames:** 600x580, white, 12 fps, **15 frames**. Every case layer has keyframes at frames 1 and 6;
  `c01` and `c02` also at frame 11. Elements kept by a keyframe copy move 250 px right at frame 6.
- **Library:**
  - `Red`, `Blue`, `Green` (MC): discs r=7 whose frame 1 runs
    `_root.n++; this.tag = _root.n; trace("born " + this._name + " tag=" + this.tag + " sym=...")`, so every new
    instance shows in the trace with a fresh tag.
  - `Ticker` (MC): 20 frames, an orange bar, the same birth trace.
  - `Btn`, `Btn2` (buttons): 14 px squares, four states.
  - `GA`, `GB` (graphics): 12 px squares. `Counter` (graphic): 10 keyframes, a bar 3 px further right each frame.
- **Scripts (layer `actions`):** frame 1 defines `dump(label)`, which traces the root's clips and buttons sorted by
  `getDepth()` (name, tag, foo, `_alpha`, `typeof onRelease`, `_currentframe`, `_x`), and gives every named
  instance `foo = <name>`, `_alpha = 50` and an `onRelease` function. `dump` runs on frames 1, 5, 6, 7, 11, 12 and
  15; frame 15 ends with `stop()`. Absolute depths are not traced (they are in `flash8.swf`), so the trace checks
  identity and stacking order whatever depth numbers a publisher picks.
- **Cases** (one layer each, `c01` at the bottom; A = `Red`, B = `Blue`, C = `Green` unless stated; names in
  quotes; depths from `flash8.swf`; "kept" = same tag, foo and handler after frame 6):

  | layer | frame 1 -> frame 6 (-> 11) | Flash 8 |
  |---|---|---|
  | `c01_AB_B` | ['a01' A, 'b01' B] -> [B] -> [A again, B] | B kept at depth 3; A removed. At 11 a new A at depth 1 (A's old depth), B kept |
  | `c02_AB_B_un` | the same, unnamed | B kept at 7; the new A at 11 at 5 |
  | `c03_AB_BA` | ['a03' A, 'b03' B] -> [B, A] | A kept at 11; B new at 9 (below A; its old depth was 13) |
  | `c04_AB_A` | [A, B] -> [A] | A kept at 15 |
  | `c05_A_AB` | [A] -> [A, new B] | A kept at 19; B new at 21 |
  | `c06_A_BA` | [A] -> [new B, A] | A kept at 25; B new at 23, below it |
  | `c07_rename` | 'x07' A -> 'y07' A | new, same depth 27 |
  | `c08_swap_named` | 's08' A -> 's08' B (Swap Symbol) | new, same depth 29 |
  | `c09_swap_un` | A -> B, unnamed | new, same depth 31 |
  | `c10_same_un` | A -> copied A, unchanged | kept, no tag at frame 6 |
  | `c11_ticker`, `c12_ticker_un` | Ticker -> Ticker moved | kept; `_currentframe` 6 at frame 6, 11 at frame 11 |
  | `c13_btn_AB_B` | ['p13' Btn, 'q13' Btn2] -> [q13] | q13 kept at 41 |
  | `c14_btn_same` | 'p14' Btn -> moved | kept |
  | `c15_g_AB_B` | [GA, GB] -> [GB] | GB's shape kept at 46 (move); GA's removed |
  | `c16_dup_un` | [A1, A2] -> [one A at A2's place] | **A1** kept at 47 and moved to A2's position; A2 removed |
  | `c17_fresh_un` | A -> blank keyframe + a new A at the same place | kept (no tag): no hidden identity in the FLA |
  | `c18_shape_A` | [raw shape, 'r18' A] -> [A] | A kept at 54; the shape (53) removed |
  | `c19_ABC_AC` | [A, B, C] -> [A, C] | A kept at 56, C at 60; B removed |
  | `c20_type_tween` | A as graphic -> A as movie clip, classic tween | the graphic is tweened; new clip at 62 |
  | `c21_swap_tween` | A -> B, classic tween | A **is tweened** toward B's matrix (x 30 -> 230); new B at 64 (A was at 63) |
  | `c22_rename_tween` | 'm22a' -> 'm22b', classic tween | tweened; new at 66 (old 65) |
  | `c23_btn_rename_tween` | 'n23a' Btn -> 'n23b', classic tween | tweened; new at 68 (old 67) |
  | `c24_gloop`, `c25_gloop_tween` | looping Counter -> copied keyframe (25: tweened) | the loop goes on: Flash wrote `firstFrame="5"` on the frame-6 instance |
  | `c26_ABC_BCA` | ['a26', 'b26', 'c26'] -> [B, C, A] | **A** kept at 76; B and C new at 72, 74 |
  | `c27_ABC_CAB` | ['a27', 'b27', 'c27'] -> [C, A, B] | A, B kept at 82, 84; C new at 78 |
  | `c28_script_changed` | 'k28' with `onClipEvent(load)` -> the same with another script | new, same depth 88 |
  | `c29_script_same` | 'k29' with the same `onClipEvent(load)` on both keyframes | kept |
  | `c30_filter_added`, `c31_blend_changed`, `c32_alpha_changed` | a blur filter / multiply / alpha 40% at frame 6 | kept (PlaceObject3 or PlaceObject2 move) |

- **Expected trace:** 331 lines in `flash8-trace.txt`. Frame 1: `dump("f1")` first, then the birth lines (the root's
  frame script runs before the children's frame-1 scripts; `onClipEvent(load)` runs before the clip's own frame 1).
  At frame 6 the dump sees the new instances with `tag=undefined`, and their birth lines follow. Kept named
  instances still have `foo`, `alpha=50` and `h=function`. The last lines are Ticker birth lines: the 20-frame
  clips loop while the capture runs on.
- **JSFL:** J10 (two placements needed a second attempt), J11, J12. `doc.arrange("back"/"front")`,
  `instance.libraryItem = item` (Swap Symbol), `instance.symbolType = ...` and `instance.actionScript` work. No step
  failed. Inserting a keyframe on a looping graphic makes the IDE write `firstFrame` (the loop position) on the new
  instance, so loop continuity is in the data.
- **JPEXS:** routine conversion reports only. Instance scripts are kept (`<Actionscript><script>`); copied graphic
  keyframes carry `firstFrame="5"`; the raw shape of `c18` is listed after the instance (Flash draws it under).
- **How Flash 8 decides** (reproduced exactly, depths and new placements on all 15 frames, by
  `tools/oracle/continuity-model.py`, which also reproduces `symbols`, `as2` and `smoke`):
  1. **Matching** between consecutive keyframes of a layer: walk the old keyframe's elements bottom to top; each
     instance continues the first element of the new keyframe, after the previous match, with the same library
     item, symbol type (behaviour) and instance name (`c03`, `c16`, `c26`, `c27` rule out matching by position,
     LCS and a walk over the new keyframe). Different instance scripts also give a new instance (`c28`; its
     RemoveObject2 is written just before its PlaceObject2, not with the frame's other removals). Filters, blend
     mode and colour effects do not matter. Raw shapes never continue; their depth gets a move when the same
     shape character lands there again (`c24`/`c25`). Nothing in the FLA beyond this data identifies an instance
     (`c17`).
  2. **Depths** are planned per object (a chain of continuing elements) over its whole life: objects are taken in
     stacking order and each gets the lowest depth above every object directly below it at any frame of its life
     (`c06`: A sits at 25 from frame 1 so that B fits under it at frame 6). A new element that takes the place of
     an unmatched old one between the same matched neighbours gets at least that old depth (`c07`-`c09`, `c28`
     keep the depth; `c21`-`c23` move up because the layer below grew). Depths reserved: shape 1, flattened
     graphic its symbol's need, movie clip or button `max(2, its symbol's need)` (or `1 +` the top depth inside
     the symbol: no fixture tells the two apart).
  3. **Tags:** removals first (ascending), then the frame's DoAction, then placements and moves ascending.
     A new movie clip or **button** after frame 1 carries `ratio` = its 0-based frame (`b03` ratio 5, `n23b`
     ratio 5, `a01` ratio 10).
- **Flash Player:** once a script sets a property of a timeline instance (`_alpha` here), later timeline moves of
  that instance are ignored: the kept named clips stay at x 30/60 while the timeline moves them. A publisher that
  re-creates them shows them moved and opaque. Ruffle playing `flash8.swf` prints the same trace as Flash 8.
- **Verification:**

  | fixture | FLA bytes | SWF bytes | first 8 bytes | sig | ver | stage | fps | frames | xfl/DOMDocument.xml | result |
  |---|---|---|---|---|---|---|---|---|---|---|
  | continuity | 79872 | 2371 | `43 57 53 08 10 13 00 00` | CWS | 8 | 600x580 | 12 | 15 | yes (122985 B) | OK |

  The Test Movie SWF equals `flash8.swf` after decompression.

---

## tween-probes/swap

Which keyframe pairs a classic motion tween interpolates, and what the in-between frames show, when the two
keyframes do not hold one instance of the same symbol. Built on 2026-10-31 with
`tests\fixtures\tween-probes\builders\build.ps1 -Names swap` (builder `builders/swap.jsfl`); no trace. Checked
by `tween_oracle.rs` and a golden row (see "Publisher coverage of `continuity` and `tween-probes/swap`" below).

- **Stage:** 550x400, 12 fps, 16 frames. One case per layer (`s01` at the bottom): keyframes at frames 1 and 11,
  everything moved 250 px right at frame 11, a classic tween on frame 1, static to frame 16. The tween is set with
  `frame.tweenType = "motion"` so that Flash does not wrap the elements into a symbol, except `s08` and `s10`,
  which use `createMotionTween` like the Insert menu (it wrapped them into graphics `Tween 1` to `Tween 4`, one per
  keyframe, the IDE's usual way and what real files hold).
- **Library:** `Tick` (movie clip, 10 frames), `GA`, `GB` (graphics, rectangles), `MA`, `MB` (movie clips,
  rectangles), `W1`, `W2` (graphics, each holding `Tick` at the same place), `Tween 1` to `Tween 4` (made by Flash).

| layer | frame 1 -> frame 11 | Flash 8, frames 2-10 | Flash 8, frame 11 |
|---|---|---|---|
| `s01_g_swap_inner` | graphic W1 -> graphic W2 | the Tick inside W1 is moved (x 58 -> 283) | Tick removed and placed again (new instance, ratio 10) |
| `s02_g_swap_alpha` | graphic GA -> graphic GB with alpha 30 % | GA's shape moved and faded (alpha 238/256 ... 95/256) | `move char=` GB's shape (same depth) |
| `s03_mc_swap_ease` | clip MA -> clip MB, ease -100 | MA moved with the ease-in (42.5, 50, ... 242.5) | MA removed, MB placed (ratio 10), same depth |
| `s04_two_two` | [MA, MA] -> [MA, MA] | only the **first** (bottom) MA is moved; the second is **removed** at frame 2 | first kept (move); second placed again (ratio 10) |
| `s05_one_two` | [MA] -> [MA, MB] | MA moved | MA kept; MB placed |
| `s06_two_one` | [MA, MB] -> [MB] | **MA** moved toward MB's end matrix (x 40 -> 310); the start MB is removed at frame 2 | MA removed; MB placed (ratio 10) |
| `s07_to_shape` | MA -> MA broken apart (a raw shape) | MA not moved | shape placed |
| `s08_auto_shape` | raw rectangle, `createMotionTween` -> `Tween 1` -> `Tween 2` | the shape moved | the same shape character placed again |
| `s09_to_blank` | MA -> blank keyframe | MA not moved | removed |
| `s10_group` | a group, `createMotionTween` -> `Tween 3` -> `Tween 4` | moved | the end shape (depths are renumbered at frame 11) |

- **Rule read off it:** the tween pairs the **first element** (bottom of the layer) of the start keyframe with the
  first element of the end keyframe and interpolates when both are symbol instances, whatever their symbols,
  behaviours or names (`continuity` `c20`-`c23` agree); the in-between frames show that element only (the start
  keyframe's other elements are removed for the span); the end keyframe is placed from its own elements, a new
  instance when the symbol, behaviour or name changed. When the end's first element is not an instance, or the end
  keyframe is blank, nothing moves. The private Animate CC sample does the same for its 27 such tweens (its
  `Tween N` graphics, clips swapped at each keyframe and one graphic -> movie clip change).
- **JSFL:** J10, J11, J12. `instance.libraryItem = item`, `frame.tweenType = "motion"`, `doc.breakApart()` (on an
  instance it left a group) and `timeline.createMotionTween` work. No step failed.
- **JPEXS:** routine conversion reports only. The `Tween N` symbols hold a drawing object (`isFloating="true"`) whose
  matrix is the inverse of the instance translation.
- **Verification:** `flash8.swf` 974 bytes, `CWS`, version 8, 550x400, 12 fps, 16 frames; `swap.fla` 43520 bytes;
  `xfl/DOMDocument.xml` present.

---

## guides

Classic motion tweens that follow motion guides. Built on 2026-10-31 by `tools/oracle/fixtures/guides.jsfl` (same
Flash 8 IDE, same JPEXS); `tools/oracle/guide-check.py` is the rule of "How Flash 8 publishes motion guides" below
written out and checked against `flash8.swf`.

- **Stage / frames:** 640x480, white, 24 fps, **41 frames**; every tween runs over frames 0-40 unless noted, frame 41
  calls `stop()`. One case per 160x120 cell; each case's guide layer is `Guide: <case>`, made with `addMotionGuide`.
- **Library:**
  - `Dot` (MC): red disc r=8 (`#CC3333`) with a black nose (0,-2)-(7,2), centred on its registration point.
  - `Corner` (MC): green bar (0,0)-(30,12) with a red tip (24,3)-(30,9); registration point at the top-left corner, so
    the transformation point is (15,6).
  - `Mover` (MC, 41 frames): guide `Guide: dot` holding the quadratic (0,40) [60,-40] (120,40), and a guided layer
    whose Dot `dot` is tweened from (0,40) to (120,40).
- **Layers** (positions of the transformation point in px, `[x,y]` a control point):

  | layer | guide path | tween |
  |---|---|---|
  | `line` | (20,60)-(140,60) | end to end |
  | `line_rtl` | drawn (300,60)-(180,60) | (180,60) -> (300,60) |
  | `quad` | (340,100) [350,10] (460,100) | end to end |
  | `poly` | (495,100)-(495,20)-(625,20)-(615,40)-(540,100) | end to end |
  | `circle` | `addNewOval` (30,130)-(130,230): 8 quadratics | top (80,130) -> right (130,180) |
  | `snap_off`, `snap_on` | (180,180)-(300,180); (340,180)-(460,180) | 15 px below the start -> 10 px above the end; snap off / on |
  | `orient` | (500,210) [530,130] (560,180) [590,230] (620,150) | end to end, orient to path |
  | `ease_in`, `ease_out` | (20,340)-(70,260)-(140,340); the same +160 px | end to end (1 twip above), IDE ease -100 / +100 |
  | `two_a` | (340,340) [390,240] (460,340) | left -> right |
  | `two_b` | (a second guided layer on `two_a`'s guide) | static at the right end, 10 -> 30 right -> left, then static |
  | `chg_a` | keyframe 0: (500,270)-(620,270); keyframe 20: (620,270) [560,360] (500,330) | 0 -> 20 along the line, 20 -> 40 along the curve |
  | `chg_b` | (a second guided layer on `chg_a`'s guide) | (500,270) -> (620,270) over 0-40, across the guide's change |
  | `combo` | (20,450) [70,370] (140,450) | end scaled x2, rotated 90, alpha 30 |
  | `combo_orient` | the same +160 px | end scaled x1.5, rotated 45; orient to path |
  | `nested` | - | `Mover` instance `nested_mc` at (400,379.95) |
  | `corner` | (500,420)-(620,420) | `Corner`, transformation point end to end |
  | `plain_guide` | a guide layer that guides nothing, (10,470)-(630,250) | - |
  | `actions` | - | `dump()` on every frame, `stop()` on frame 41 |

- **Expected trace:** 738 lines, one per instance and frame: `frame name _x _y rotation xscale` (rotation and x scale
  rounded to 2 decimals), from `1 line 20 60 0 100` and `2 quad 340.5 96.15 0 100` to `41 corner 605 413.95 0 100`.
- **JSFL problems / workarounds:** J10, J11, J12, J28 (no path is mirror-symmetric). No step failed.
- **JPEXS:** routine conversion reports only. Guide layers are `layerType="guide"`; guided layers carry only
  `parentLayerIndex` (no `layerType="guided"`); a guide's `DOMShape` has an identity `<matrix>` and the stroked edges.
  Tween frames write `motionTweenSnap` and `motionTweenOrientToPath` explicitly (keyMode bit `0x1000` follows snap,
  `0x100` orient to path); the ease sign is inverted as in `tweens`.
- **SWF:** guide layers are not published (2 DefineShape: `Dot` and `Corner`); every in-between frame of a guided
  tween is a PlaceObject2 move with a full matrix. The Test Movie SWF equals `flash8.swf`.
- **Verification:** `flash8.swf` 5618 bytes, `CWS`, version 8, 640x480, 24 fps, 41 frames; `guides.fla` 58880 bytes;
  `xfl/DOMDocument.xml` 123431 bytes.

## guide-probes

Probes that pin down the guide rules where `guides` does not, in `tests/fixtures/guide-probes/NAME/` (`NAME.fla`,
`flash8.swf`, `xfl/`; no trace, no scripts). Built on 2026-10-31 like `guides` (the timing probes `g6a` to `g6g` on
2026-11-10, below). The builders
`tools/oracle/fixtures/guide-probes/NAME.jsfl` are generated by `make-builders.py` (case lists) from `_helpers.jsfl`
(shared helpers); `build.ps1 -Names a,b [-OutRoot DIR]` builds and converts them. Every probe: 41 frames at 24 fps,
one centred `Dot` (r=6) per case tweened over frames 0-40, positions set with `moveSelectionBy` and read back from the
reopened FLA into the log.

| probe | stage | cases |
|---|---|---|
| `offpath` | 900x300, 100x50 cells, 80 px lines | start 0.5-15 px below the line (snap on), 1-10 px (snap off), end 1-10 px above, both 3 / 6 px, 2 / 6 px before the start and beyond the end, a start in the middle (on and 10 px off), backwards, a diagonal line, `Corner` |
| `snapdist` | 900x240, 100x80 cells | start 3.25 / 3.5 / 3.75 px off, two diagonal offsets, end 4-50 px off, start 20 / 40 px off, 20 px before / 20 and 40 px beyond, an eased tween with a 10 px offset, a 300 px line with the end 40 px off |
| `offset` | 800x300, 200x150 cells | an L-shaped polyline and a curve with one keyframe 5, 10 or 40 px off, both off, an offset start mid-path |
| `attach` | 800x450 | a T entered from its slanted branch (to the end the walk reaches / the other end), both keyframes 4 / 10 px off, touching strokes, a 2 px gap, a fork entered from a branch (stem / other branch), diagonal starts before the end point, an off start with the end on a branch |
| `graph` | 800x600 | self-crossing polylines (one, two crossings, drawn reversed), T to the far end and into the branch, two separate strokes, closed squares (short way each way, drawn reversed, from mid-side), circles (each way, past the half), a lasso, two crossing strokes, a fork |
| `orient` | 800x600 | orient to path on a 3-segment polyline: unrotated, 30 -> -20 degrees, rotate CW x1, none, reversed, a spiral turning 540 degrees, scaled end, ease -100, `Corner`, a line with 10 -> 110 degrees (with and without orient), a line drawn right to left, 170 -> -170 degrees, a curve |
| `curves` | 800x450 | single quadratics (symmetric, shallow, control near either end, almost straight, hairpin), a cubic (Flash splits it into 4 quadratics), an S of two quadratics, a quadratic drawn reversed, travelled backwards, a line then a quadratic, keyframes 6 px off |
| `g6a` | 1000x600, 161 frames | the same quadratics (symmetric, flat, hairpin, lopsided, straight with the control point at 1/4 or 1/8 of the chord) over 10, 20, 40, 80 and 160 frames (14 cases) |
| `g6b` | 1600x1200, 41 frames | a symmetric quadratic scaled 0.5, 2 and 3 times; a lopsided one turned by 0, 30, 45, 90, 135, 180, 225, 270 and 315 degrees; symmetric, flat and hairpin ones turned by 45 or 90 (16) |
| `g6c` | 1000x800, 161 frames | straight quadratics (the control point on the chord) at 1/16 to 15/16 of the chord, two of them travelled backwards, 320 and 640 px long, over 10, 20, 40 and 80 frames, one upright (17) |
| `g6d` | 1000x750, 161 frames | classic eases (-100, -50, 50 and 100 on the symmetric quadratic, -100 and 100 on the lopsided one, 100 on the hairpin); keyframes in the middle of a curve (start, end, both); backwards; a start keyframe 3.6 px off the path; a quadratic then a line; 3- and 5-frame tweens; an end keyframe scaled x2 and turned 90 on a line (40 frames) and on a quadratic (160); a cubic and an S over 160 frames (20) |
| `g6f` | 1000x450, 41 frames | custom eases: a small and a large dip (the progress goes back) on three curves, a steep start; backwards across an S of two quadratics; end keyframes in the middle of a cubic and of an S (8) |
| `g6g` | 1000x300, 41 frames | a custom ease flat at 0.5 from 0.3 to 0.6 of the tween on five curves (straight quadratics with the control point at 1/4 and 3/4 of the chord, the hairpin, lopsided either way); the large dip from a start keyframe in the middle of a curve, on two (7) |

**The timing probes** `g6a` to `g6g` (there is no `g6e`; 82 cases) were built for Flash 8's timing along curves (open
item G6, "How Flash 8 publishes motion guides" below). `tools/oracle/fixtures/guide-probes/g6/make.py` writes their
builders into `target/oracle/g6`, each a copy of `_helpers.jsfl` with the probe's frame count, an end keyframe `n` per
case (tweens over frames 0 to `n`, every layer as long as the probe) and custom eases (`setCustomEase("all", ...)`
with a single curve); `g6/build.ps1 -Names a,b` builds them through `run-jsfl.ps1` and JPEXS into
`target/oracle/g6/out/NAME`, from where `NAME.fla`, `flash8.swf` and `xfl/` are copied here. They were first built on
2026-11-10 outside the repository; the committed files are a rebuild from the committed generator the same day, and
each `flash8.swf` is byte-identical to the first build's after decompression (all 9482 named instance frames have the
same matrices). Two builds needed a rerun: `g6b` hung in `addItem` (J29; Flash was killed after its log stood still
for 78 s) and `g6g` placed no `Dot` on `right_plateau` in four tries (J10, `FAILED STEPS: 1`). Every committed probe's
log ends with `FAILED STEPS: 0`; JPEXS reported only the routine notes. Flash placed some keyframes 0.05 px off what
was asked (819.95 for 820, already in the log before saving, the same in both builds); the XFL holds those.

| probe | FLA bytes | SWF bytes | stage | fps | frames | PlaceObject2 | xfl/DOMDocument.xml |
|---|---|---|---|---|---|---|---|
| `g6a` | 44032 | 5964 | 1000x600 | 24 | 161 | 1265 | 89697 B |
| `g6b` | 46592 | 3778 | 1600x1200 | 24 | 41 | 657 | 97912 B |
| `g6c` | 48128 | 7523 | 1000x800 | 24 | 161 | 2248 | 101849 B |
| `g6d` | 53248 | 7947 | 1000x750 | 24 | 161 | 1109 | 115094 B |
| `g6f` | 38400 | 1914 | 1000x450 | 24 | 41 | 326 | 79159 B |
| `g6g` | 38912 | 1381 | 1000x300 | 24 | 41 | 243 | 80968 B |

**JSFL problems found (guides, guide-probes):**

| # | API / situation | what happens in Flash 8 | workaround used |
|---|---|---|---|
| J28 | `createMotionTween` on a guided layer whose guide is two mirrored segments (an upside-down V) with the keyframes on both ends | Flash hung (killed at the timeout; 5 of 5 tries at three positions). Asymmetric variants never hung. | No mirror-symmetric guide. |
| J29 | `addItem` / `addItemToDocument` on a stage that already holds many guided layers | Flash hung inside the call now and then (no dialog). Locking each finished case's two layers made the probes pass; one 51-case build still hung, so the probes stay at 34 cases or fewer and a hung build is simply rerun. | `_helpers.jsfl` locks finished layers (unlocked again before saving); `build.ps1` reruns. |
| J30 | Keyframe positions after save and reopen | In three `offpath` cases Flash moved a start keyframe 5-6 px off the path's end point exactly onto it (snap on or off); the reopened FLA, the XFL and the SWF agree with the moved keyframe. | Positions are logged from the reopened FLA; only the XFL counts. |

## How Flash 8 publishes motion guides (guides and guide-probes)

`tools/oracle/guide-check.py XFL FILE.swf` implements this and compares it with any SWF. Flash 8 bakes a guided tween
into per-frame matrices like any classic tween; only the transformation point's path (and, with orient to path, the
rotation) change.

- **Which tweens.** A classic motion tween on a layer whose `parentLayerIndex` leads (through folders, as
  `reader/guides.rs` walks it) to a `layerType="guide"` layer, with the usual tween partner. The guide is the guide
  layer's keyframe that holds the tween's **first** frame: a guide keyframe in the middle of a tween changes nothing
  (`chg_b`), the next tween uses the new one (`chg_a`). A guide layer that guides nothing is a plain guide; no guide
  layer is published.
- **The path.** All stroked edges (`strokeStyle` not 0) of the guide keyframe's shapes, in twips, **each `DOMShape`
  `<matrix>` applied**: of a private Animate sample's 84 guides, 62 are raw shapes and 22 are `isFloating="true"`
  shapes whose non-identity matrix only matches the published motion when applied. Animate's style-less
  `cubics` edges are not part of it. Crossing strokes are already split into edges meeting at a vertex. The drawing
  direction and edge order do not matter (`line_rtl`, `cross_rev`, `square_rev`, `q_left_drawn_rev`), except below.
- **The walk.** End points within 1/2 twip are one vertex. Start at the odd-degree vertex nearest the start
  keyframe's transformation point (`attach`: starting from the other end gets 5 tweens wrong). At each vertex take the
  unused edge whose leaving tangent turns least from the arriving tangent (a tie: the first in the XFL edge order,
  `fork`); stop at a vertex without unused edges. A self-crossing polyline is walked straight through its crossings
  and covered whole (`cross`, `cross2`, `lasso`; all 84 guided tweens of the sample are such polylines); a T or a fork
  is walked along its straightest branch only. A path with no odd vertex (closed square, circle) is one loop.
- **Whether the guide is used.** Let p0 and p1 be the keyframes' transformation points (the matrix applied to
  `transformationPoint`; the registration point plays no part: `corner`, `poly_corner`). The guide is used only when
  both are **closer than 80 twips** to the path (75 twips: used; 80 twips: not; `snapdist`, `offpath`) **and** the edge
  nearest each is one the walk reached. Otherwise the tween is published exactly as without a guide, as a straight
  tween (`offpath` and `snapdist` offsets of 4 px or more, `offset` (on bent guides too: no offset is carried along),
  `attach` `both_off_*`, `tee_in_other`, `fork_across`, `gap_2`, `start_off_end_branch`, `graph` `tee_branch`,
  `disjoint`, `x_two`, `fork`, `curves` `q_left_off`, `guides` `snap_on`/`snap_off`). `motionTweenSnap` changes
  nothing (`s_off_*` equal `s_on_*`).
- **The way.** Each keyframe sits on the walk at the point nearest its transformation point (the first along the walk
  of equals); on a loop the instance travels the shorter way round, by arc length (`square_*`, `circle_*`; equal ways
  not tested). The way is the walk's edges from the start keyframe's point to the end keyframe's, turned to face the
  way of travel (`backwards`, `q_left_back`; the drawing direction plays no part), the last one cut at the end
  keyframe's point (de Casteljau). The keyframes keep their own matrices, so a keyframe up to 79 twips off the path
  jumps onto it on the next frame.
- **The timing** (open item G6 until 2026-11-10). Flash 8 does not move the instance by arc length. It measures what
  is left of the way: a line by its length, a quadratic from parameter t by the left Riemann sum of its speed over 16
  equal cells, `R(t) = sum_{i=0..15} |B'(t + i*h)| * h` with `h = (1 - t) / 16`, plus the later edges' `R(0)`.
  In-between frame k aims at `total * (1 - q)` left, where q is the tween's eased 16.16 progress
  (`tween::ease::progress`, the q of the matrix and colour: `ease_in`, `ease_out`, `poly_ease`). A walker that keeps
  its place from frame to frame walks the difference off: what is left of its edge is cut into 16 cells afresh, then
  the later edges' cells from 0, and the walker stops linearly within the cell where the difference runs out. When
  it already has less left than the frame asks for (by more than 1e-6 twip: the progress went back, or a plateau
  where the parameter slows down), it starts again from the start keyframe. A progress of 0 or less puts the
  instance on the start keyframe's point, 1 or more on the end keyframe's. On lines this is exactly arc length; on a
  curve the instance runs ahead of arc length where the parameter speeds up and lags where it slows down, by 2-5 % of
  the curve's length (`q_flat` +37 twips, `q_hairpin` -101). The guide gives the frame's transformation point P;
  the matrix is then built as for any tween, by the fixed-point products of "The in-between matrix is built in
  Flash's own units" above (`tween/matrix.rs`), with P rounded to twips.

  The rule was found with six Flash 8 probes built for it on 2026-11-10 (82 cases, 5726 in-between frames). They
  are synthetic, our own geometry, and nothing in them is private; they are committed as `guide-probes/g6a` to `g6g`
  (see "guide-probes" above for how they are built), and `guide_oracle.rs` checks the walker's cases on them frame by
  frame (the progress going back, a plateau, an end keyframe in the middle of the guide; "Publisher coverage of the
  motion guide fixtures" below). They cover symmetric, flat, hairpin and lopsided quadratics over 10-160 frames;
  scaled 0.5-3 times and turned by 30 degrees and in steps of 45 (the effect scales with size and does not depend on
  direction); straight quadratics whose control point sits at 1/16 to 15/16 of the chord (the effect follows the
  parameterisation, not the shape); travelled backwards (it depends on the way of travel, not the drawing
  direction); keyframes in the middle of a curve (cutting the way at the end keyframe changes every frame); classic
  eases; custom eases whose progress dips back or stays flat (the walker starts again; on a plateau over a hairpin
  Flash 8 swings between two points 29 twips apart from frame to frame, and the model with it); a quadratic then a
  line; cubics and S curves. Frame k depends on frame k-1, so the frame count matters a little. A custom ease value
  a hair under a whole 1/65536 (0.49999999999999994 on a flat stretch at 0.5) is rounding noise and counts as that
  whole: Flash 8 holds the instance still there. Rejected on the way (worst error on ordinary curves): the Bezier
  parameter (419 twips), chord tables at uniform t (42-188), length estimates of any kind (Riemann, trapezoid,
  Simpson, Gauss, chord and control-polygon prefix sums: 19 at best, and every length estimate leaves `q_flat` 36
  twips off), forward Euler steps (15-20), L1 / Linf / octagonal metrics (34), plain arc length (101 on the hairpin).
- **Orient to path** (`motionTweenOrientToPath`). tau is the travel direction where the walker stands: the edge's
  direction for a line (the leaving edge exactly at a vertex), the curve's derivative there for a quadratic; tau0 =
  tau leaving the start keyframe's point, tau1 = tau arriving at the end keyframe's. The keyframes decompose as
  usual; the offsets `ry0 - tau0` and `ry1 - tau1` interpolate with the tween's rotate mode exactly as `ry` does
  without orient (auto: the short way, `poly_rev`, `poly_rot_big`; clockwise / anticlockwise with turns, `poly_cw`;
  none: the start offset stays, `poly_none`), and the in-between angle is `tau + offset(q)` (rx keeps its skew to
  ry). tau is used as it is, without unwrapping (`spiral`, 540
  degrees of turn). The angle goes through Flash's quarter-degree sine table like any tween rotation (`tween/trig.rs`),
  which is why unrotated keyframes give scales of 0.998 on the way. Polylines and curves agree to 0.2 degrees
  (`curve_orient`, `guides` `orient` and `combo_orient` with the timing above).
- **Everything else** interpolates as without a guide: scale, skew, colour, filters (`combo`: x scale 1 -> 2 linear,
  alpha multiplier 256 -> 77 with halves up, rotation 0 -> 90 through the sine table).
- **Model against Flash 8** (`guide-check.py`, transformation point on every in-between frame):

  | fixture | tweens | frames | exact after rounding to twips | worst (twips) |
  |---|---|---|---|---|
  | `offpath` | 34 | 1326 | 98.6 % | 0.67 |
  | `snapdist` | 17 | 663 | 99.8 % | 0.51 |
  | `offset` | 8 | 312 | 98.7 % | 0.51 |
  | `attach` | 12 | 468 | 95.9 % | 0.71 |
  | `graph` | 16 | 624 | 96.2 % | 0.71; 0.67 on the 3 circles |
  | `orient` | 14 | 546 | 70.7 % | 2.03 (polylines: turned instances, see below); 0.61 on `curve_orient` |
  | `guides` | 19 | 681 | 92.7 % | 0.66 on straight and polyline cases, 0.70 on the 7 curved cases of unturned instances, 1.64 / 1.85 on `combo` / `combo_orient` (turned and scaled) |
  | `curves` | 12 | 468 | 96.6 % | 0.69 |
  | the six timing probes (`g6a` to `g6g`) | 82 | 5726 | 96.6 % | 0.70; 2.05 on a turned and scaled case (1.43 on its straight twin) |

  "Exact" rounds the model's point halves up, as the publisher does (the table before 2026-11-10 rounded halves to
  even and timed curves by arc length: 10.5 % exact and 100.9 twips worst on `curves`, 55.8 % and 52.4 on `guides`,
  43.2 on `curve_orient`, 1.62 on the circles; `guide-check.py --arc` still prints that model). Over every in-between
  frame of unturned instances on curves in these files (6346), the model rounds to Flash 8's twip on 98.1 %; the
  others all lie within 0.053 twip of a half twip, where Flash 8 rounds up 88 times in 123 (its float precision or
  order of operations; not pinned down). Turned or scaled instances are 1.4-2.1 twips off this model of the point
  alone, on straight guides too, with no bias along the path: that is Flash 8's fixed-point matrix products
  (`tween/matrix.rs`), with which the publisher puts them within 1 twip.

  A private Animate CC sample and the SWF Animate published from it (SWF 20): 84 guided tweens in 14 clips, all
  self-crossing polylines with both keyframes within 38.5 twips of the path, 22 guides with a shape matrix; 3816
  in-between frames, worst 1.09 twips, 95.1 % exact after rounding. Animate's SWF follows the same rules.

---

## Publisher coverage of `continuity` and `tween-probes/swap`

Added on 2026-10-31 with the publisher's continuity, depth planning and tween-partner rules
(`crates/jazari-publish/src/timeline/plan.rs`, ARCHITECTURE section 6).

- `continuity`: golden row, pixels and traces **Pass** on frames 1, 5, 6, 7, 11 and 15 (0 differing pixels; the trace
  equals `flash8.swf`'s in Ruffle line for line). Every root clip and button has Flash 8's identity (the frame it was
  placed), stacking order and position on all 15 frames; only the depth numbers differ (a clip reserves one depth
  in ours, at least two in Flash 8).
- `tween-probes/swap`: golden row **Pass** on frames 1, 2, 4, 6, 10, 11 and 16, and
  `tween_oracle.rs::swap_probe_matches_flash_8`: on every frame the root shows the same objects as `flash8.swf`, in
  the same stacking order, at the same place to the twip (shapes compared by their bounds on the stage), with the same
  colour transforms. At frame 11 Flash 8 moves some shapes to other depths; ours keep theirs.

---

## Publisher coverage of the motion guide fixtures

Added on 2026-10-31 with the publisher's motion guides (`crates/jazari-publish/src/tween/guide.rs`,
`crates/jazari-xfl/src/model/guide.rs`, ARCHITECTURE section 6 "Motion guides"). Our SWF compared with `flash8.swf`
per named instance and frame (`crates/jazari-publish/tests/guide_oracle.rs`, root instances; a..d in 1/65536, tx/ty
in twips):

| fixture | golden row | worst against Flash 8 |
|---|---|---|
| `guide-probes/offpath` | **Pass**, exact pixels | 1 twip, a..d exact |
| `guide-probes/snapdist` | **Pass**, exact pixels | 1 twip, a..d exact |
| `guide-probes/offset` | **Pass**, exact pixels | 1 twip, a..d exact |
| `guide-probes/attach` | **Pass**, exact pixels | 1 twip, a..d exact |
| `guide-probes/graph` | **Pass**, exact pixels (0.002 % before 2026-11-10) | 1 twip, a..d exact; the 3 circles too (2 twips before the curve timing) |
| `guide-probes/orient` | **Pass**, exact pixels (0.003 % before the 16.16 keyframe angles of 2026-11-10, 0.015 % before the curve timing) | polylines 1 twip and 2/65536; `line_rot` and `line_rot_plain` exact (205/65536 on one frame before the 16.16 keyframe angles); `curve_orient` 1 twip and 1/65536 (37 twips and 3107/65536 before the curve timing) |
| `guides` | **Pass** for pixels, at most 0.016 % (0.29 % before); trace reported | every case 1 twip, curves included (19-51 twips before); `orient` 216/65536 on one frame (a sine table step: 89 against 89.19 degrees at frame 16), `combo_orient` 2/65536 |
| `guide-probes/curves` | **Pass**, at most 0.002 % of the pixels (0.25 % before) | 1 twip, a..d exact (8-101 twips before) |
| `guide-probes/g6a` | **Pass** on frame 81, 5 pixels (0.001 %: `left_n160` a twip off) | 1 twip, a..d exact; 23 of 2254 instance frames a twip off |
| `guide-probes/g6b` | **Pass** on frame 21, exact pixels | 1 twip, a..d exact; 19 of 656 |
| `guide-probes/g6c` | **Pass** on frame 81, exact pixels | 1 twip, a..d exact; 22 of 2737 |
| `guide-probes/g6d` | **Pass** on frames 21 and 81, exact pixels | 1 twip, a..d exact; 24 of 3220; `left_mid_end` and `left_mid_both` exact but on frame 30 |
| `guide-probes/g6f` | **Pass** on frames 21 and 31, exact pixels | 1 twip, a..d exact; 9 of 328; `left_dip` and `left_bigdip` exact; `cubic_to_mid` and `s_mid_mid` exact but on one frame |
| `guide-probes/g6g` | **Pass** on frames 16 and 17, exact pixels | 1 twip, a..d exact; 6 of 287; the four plateaus of `hair_plateau`, `c7500_plateau`, `c2500_plateau` and `left_plateau` exact |

The curve timing (2026-11-10: `tween/guide.rs`, rule 5; "How Flash 8 publishes motion guides" above) closed the
open question. The `guides` trace still differs on 31 of 738 lines: `snap_off` and `snap_on` on 10 frames each (20
lines), 4 one-twip x or y values on curves where the model lies next to a half twip, `combo_orient`'s displayed
rotation or scale on 7 lines, and the sine table step of `orient`. `snap_*` are straight tweens whose guide Flash
ignores (keyframes 15 and 10 px off it); Flash 8 puts them one twip off a plain interpolation on 10 frames, each
within 0.004 twip of a half twip, and the same shows on `offpath` `s_on_15` and `e_on_5` (8 frames each).
`tween-probes/halves` shows the same frames on plain tweens without a guide: it is the straight tween's rounding, not
explained yet (see "tween-probes", known residuals). The pixels of those twips are most of the 0.016 % of the `guides`
row.

Our SWFs of the six timing probes against Flash 8's (9482 instance frames, every frame of every case): every
instance within 1 twip and a..d exact (up to 170 twips with arc length; 103 instance frames a twip off, counted
after the 16.16 keyframe angles and lengths of `tween/matrix.rs`); custom eases included, once the custom ease
truncation counted its rounding noise as a whole step (`tween/ease.rs`; before that, a plateau of 32768 read as 32767
on some frames sent the walker back to the start, 69 twips off). `guide_oracle.rs` holds each probe to its count of
frames a twip off and checks the walker's cases frame by frame: where a custom ease's progress goes back (`g6f`
`left_dip` and `left_bigdip`; Flash 8's instance moves back along the guide on 4 and 13 frames, and the walker starts
again), on a plateau of the progress (`g6g`: over the hairpin Flash 8 swings between two points 29 twips apart on
frames 15-25, over the straight quadratic with its control point at 3/4 the instance jumps 21 twips on the plateau's
second frame and rests there), and with an end keyframe in the middle of a curve (`g6d` `left_mid_end` and
`left_mid_both`, `g6f` `cubic_to_mid` and `s_mid_mid`, the frames a twip off pinned one by one). A walker that never
starts again fails the first two and a custom ease truncation without the rounding noise fails the plateau, while
every earlier guide fixture still passes; a way not cut at the end keyframe fails the last (and `offpath` and
`graph`). The golden rows render one or two frames per probe (10.8 s together in a full run); the matrices of every
frame are checked here, in a fraction of a second. `guide-check.py` against our own SWFs agrees with the publisher to
the twip on every frame of unturned instances (fixtures and probes), and the private Animate sample
publishes byte for byte as before (it has no curved guide).

`crates/jazari-cli/tests/guide_goto.rs`: the `guides` fixture (scripts and the nested clip emptied) shows the same
pixels after `gotoAndStop` forwards and backwards, and through the stage build's `jz_goto` in mixed order, as when
played. `crates/jazari-publish/tests/hostile.rs` (`degenerate_and_huge_motion_guides_are_bounded`): empty,
single-point, NaN, absurd, over-the-bound, 4095-curve and 2048-spoke guides publish in well under a second;
`a_swinging_ease_on_a_huge_curved_guide_is_bounded`: a 4000-frame tween along 4095 curves whose custom ease swings
back and forth every four frames (the walker starts again each time) publishes in 2 s in a debug build.

---

## ActionScript 3 document fixtures (tests/fixtures/as3)

These fixtures test the translation of snippet-style ActionScript 3 frame scripts to ActionScript 2
(`docs/research/as3-to-as2.md`, section 6.5). Unlike the fixtures above, they were not built by Flash
8 (it has no ActionScript 3): each `xfl/` was written by hand, with `PublishSettings.xml` saying
`ActionScriptVersion` 3 and `AS3Strict` 2 (`operands`: 0, since strict mode rejects its typed operands),
and every script, name and string is our own. Each folder holds:

| file | content |
|---|---|
| `xfl/` | `DOMDocument.xml`, `PublishSettings.xml`, `LIBRARY/*.xml` (buttons are 80 x 40 rectangles) |
| `expected-trace.txt` | the `trace()` lines the AS3 gives, written by hand |
| `NOTES.md` | the document, the clicks, and the AS3 rule behind each expected line |
| `input.txt` | clicks, `<frame>:<x>,<y>` (after that frame, in stage pixels; `#` comments) |

There is no `flash8.swf`, so `golden.rs` does not pick them up. `crates/jazari-cli/tests/as3_golden.rs`
publishes each one with lowering, runs it headless with the clicks injected as real mouse events,
and compares the trace; its table holds the frame counts and the known gaps of the translation.

| fixture | covers | frames | clicks | known gap |
|---|---|---|---|---|
| `nav-basic` | `stop`, both event-name forms, `evt:*`, numeric gotos, next/previous frame, a child clip | 22 | 17 | - |
| `scenes` | scene gotos from root and symbol timelines, next/previous scene, the last scene, labels with and without a scene, a label in two scenes | 25 | 11 | - |
| `listeners` | accumulation on a persisting button, re-entry, one name on two timelines, removal and addition during a dispatch, a function expression, a goto followed by another listener | 14 | 12 | a goto in a listener |
| `links` | `navigateToURL` inline, through a typed local, with a window (targets read in the disassembly) | 5 | 3 | - |
| `props` | `x`, `y`, `alpha`, `scaleX`, `width`, `height`, `rotation`, `visible`, the event object | 3 | 1 | - |
| `scope` | `this`, `root`, `parent`, casts, in scripts and listeners on root and clip timelines | 4 | 2 | - |
| `defaults` | typed defaults, `int` stores and `int()`, `const`, `Boolean()`, `== NaN`, multi-argument `trace`, re-entry | 6 | 0 | - |
| `unsupported` | diagnostics: codes, lines and columns (`expected-diagnostics.txt`); the publish continues | 3 | 1 | - |
| `as2-silent` | the three AS3 lines that compile silently as AS2; the same document as AS2 (`expected-as2-trace.txt`) and its `as3-idiom` notes | 8 | 2 | - |
| `typed-stores` | stores to `Number`, `String` and `Boolean` variables (initialisers, `=`, compound stores, typed parameters, a store from a function), a unary plus, the value of `v++`, comparisons with NaN and undefined, constant strings in a `Boolean` | 2 | 0 | - |
| `operands` | operators whose operands AS2 reads differently: arithmetic, bitwise, `+`, comparisons and `==` with `String` variables, string literals and `null`; `""` against other strings; compound stores; `++` on a `String` and a `Boolean`; strings stored into an `int`; comparisons with NaN used as values; a sum stored into a `String` | 2 | 0 | `NaN == NaN` between numbers, untyped operands |

**How the expected traces were checked.** Each `expected-trace.txt` was written from the AS3 rules in
its `NOTES.md`, then run through the AS3 twin (`tools/as3-oracle/twin.py --expect --compare`, Ruffle's
AVM2 on an AVM2 copy of Al-Jazari's SWF) on 2026-10-31:

- `nav-basic`, `links`, `props`, `scope`, `as2-silent`: the twin prints exactly the expected lines,
  and its root frame after every frame and click equals the translation's.
- `listeners`: the twin prints the expected lines; the translation swaps the last two (a goto in a
  listener runs the target frame's script inside the call in AS3, after the whole dispatch in AS2,
  left unchanged by design). Kept as a known gap.
- `defaults`: the twin prints the expected lines; the translation first differed on one line
  (`Boolean("a")` was false: Rascal folds `!!("a")` with SWF 6 rules). The translator now writes
  `Boolean(<string literal>)` as `true` or `false` itself, and all 11 lines agree.
- `scenes`: the twin agrees on lines 1 to 32. On the last line it goes to the other scene's copy of a
  label used in two scenes, because Ruffle's AVM2 keeps one label map per clip (first frame wins);
  the expectation follows AS3's scene-scoped labels instead (see the fixture's `NOTES.md`). The
  translation first lacked line 12: on the last scene `nextScene()` restarts that scene in AS3 (the
  twin, and Ruffle's `movieclip_next_scene` test), where the translation did nothing. It now writes
  `gotoAndPlay("<current scene>", 1)` there (and for `prevScene()` on the first scene), and the
  twin and the translation differ only on the last line.
- `unsupported`: no twin (asc.jar refuses the syntax errors, as Animate would refuse to publish). Its
  trace is the translation's behaviour: the scripts with errors are left out and the rest runs.
- `typed-stores` (added 2026-11-10): the twin prints exactly the expected lines (27), and
  `twin.py --compare` finds the translation's run identical. Before the translator converted typed
  stores, the translation differed on almost every line.
- `operands` (added 2026-11-10, strict mode off, so the twin runs with `--no-strict`): the twin prints
  exactly the expected lines (13), and `twin.py --compare` finds the translation's run identical on
  every line but 11, which is pinned as a known gap: `NaN == NaN` between two `Number` variables (true
  in AS2; numbers are never converted) and an untyped `""` read by `-` and `==`. Before the
  translator knew AS2's operand conversions, the translation differed on all of the first 11 lines
  (its trace is in the fixture's `NOTES.md`). Its translated SWF, played in Flash Player 8, prints the
  same 13 lines as in Ruffle. Line 13 (added 2026-11-17) compares a null `String` with `"abc"`
  through `Runtime.less`, `greater`, `lessEq` and `greaterEq`: each of the four, changed to AS2's
  reading of an unordered pair, fails this row. The facts behind the rules are the runtime fixture
  `rt-operands` (`tools/oracle/fixtures/as3-runtime/RESULTS.md`).

## class-refs

**Covers:** which AS2 classes Flash 8's compiler publishes for a frame script, by the way the script
names them (built 2026-11-17 with `tools/oracle/fixtures/class-refs/build.ps1`, which copies
`frame1.as` and `classes/` into `target\oracle\class-refs\`, builds the document there with
`builder.jsfl` and plays it with `capture-trace.ps1`; Flash 8's default class path `"."` is the
folder of the FLA). A rebuild gave a SWF byte-identical to `flash8.swf` after decompression and the
same trace.

| file | content |
|---|---|
| `frame1.as` | the script of frame 1 (the document has one layer and one frame, 200 x 100, 12 fps) |
| `classes/` | the class path: `S*.as` in no package, `p1/p2/Q*.as` in `p1.p2` (empty classes, or a static `hello()`, `v` or instance `k`) |
| `flash8.swf` | `doc.exportSWF` of the reopened FLA (1060 bytes, CWS, SWF 8); no compiler message |
| `flash8-trace.txt` | Test Movie's Output panel (UTF-8 with BOM, CRLF), 20 lines from `start` to `end` |

No `cls.fla` or `xfl/` is kept: `crates/jazari-cli/tests/class_refs.rs` publishes a one-frame
document holding `frame1.as` with `classes/` as its class path, and compares its class modules (as a
set) and its headless trace with these.

**What Flash 8 publishes** (an `ExportAssets` `__Packages.<name>` and a `DoInitAction` each):

| the script names the class | example | published |
|---|---|---|
| static call by a bare name | `SStatic.hello()` | yes |
| static property read | `SProp.v` | yes |
| the class as a value | `var f = SValue` | yes |
| `instanceof` | `o instanceof SInst` | yes |
| `new` | `new SNew()` | yes |
| cast | `SCast(o)` | yes |
| type annotation | `var t:SType` | yes |
| qualified type annotation, parameter and return types | `var b:p1.p2.QType`, `function h(x:p1.p2.QParam):p1.p2.QRet` | yes (all three) |
| dotted call | `p1.p2.QCall.hello()` | yes |
| imported, then used by its bare name | `import p1.p2.QImpUsed; QImpUsed.v` | yes |
| only from another published class's method | `SFromClass.v` in `SStatic.hello()` | yes |
| at frame level, while a function has a local variable of that name | `function sm() { var SScope = 1; return SScope; }`, then `SScope.v` | yes |
| at frame level, while a function has a parameter of that name | `function sk(SScope2) { return SScope2; }`, then `SScope2.v` | yes |
| a local variable of the same name | `function g() { var SLocal = 3; trace(SLocal); }` | no |
| a parameter of the same name, inside its function only | `function sp(SParam) { return SParam; }` | no |
| a member name | `o.SMember` | no |
| imported, never used | `import p1.p2.QImp;` | no |
| not named at all | `SUnused` | no |

Flash 8 orders the modules its own way (`SStatic`, `SFromClass`, `p1.p2.QType`, `SCast`, ...); ours
follow Rascal's order. Flash 8 also type-checks: the first build returned a `p1.p2.QParam` from a
function typed `:p1.p2.QRet` and failed with "The expression returned must match the function's
return type." (the script now returns `null`). Not probed: a class named only in a class file's
unused `import`.

**Expected trace:** `start`, `static from`, `prop`, `function`, `false`, `new`, `type undefined`, `3`,
`undefined`, `null`, `q undefined`, `null`, `qcall`, `impused`, `1`, `scope`, `2`, `scope2`, `3`, `end`.

The `SScope`, `SScope2` and `SParam` lines were added on 2026-11-17 after the review probe below
(the 931-byte SWF and 15-line trace before them lacked these rows).

**Review probe** (2026-11-17): four one-frame documents built in Flash 8 with the oracle lock and
kept outside the repository; the traces are Flash 8's SWFs played by `jazari-cli render`. The
scoping rows are now part of this fixture too (`SScope`, `SScope2`, `SParam`) and are pinned by
`declarations_hide_classes_only_in_their_function` in `crates/jazari-as2`; the others are recorded
here as they stand.

| the script | Flash 8 | Al-Jazari |
|---|---|---|
| `function m() { var RScope = 1; return RScope; } trace(RScope.v);` | publishes `RScope`, traces `2` | same (was: nothing, `undefined`) |
| `function k2(RScope2) { return RScope2; } trace(RScope2.v);` | publishes `RScope2`, traces `3` | same (was: nothing, `undefined`) |
| `function k(RParam) { return RParam; }`, no other use | publishes nothing | same |
| a class named only in a string or a comment | publishes nothing | same |
| `var RVar = 5; trace(RVar);` at frame level | publishes nothing, no message | same |
| `import p1.p2.*; trace(WWild.hello());` | publishes `p1.p2.WWild`, traces `wild` | "Syntax error." at line 1, column 13 (Rascal's `import` takes no `*`) |
| `trace(RInit.v);` with `class RInit { static var v = RFromInit.w; }` | publishes `RInit` and `RFromInit`, traces `w` | "Variables may only be initialized with constants." in `RInit.as` (Rascal's resolver) |
| `RFrame = 7; trace(RFrame);`, `RFrame` a class | "Type mismatch in assignment statement: found Number where RFrame is required.", a 1-byte `DoAction`, still publishes `RFrame` | publishes `RFrame` too, keeps the frame's code, no message |
| `dvar = 3; trace(dvar);` with a `dvar.as` on the class path that holds a `trace`, no class | "ActionScript 2.0 class scripts may only define class or interface constructs." | same message, same frame actions |

With an `import p1.p2.QI;` used by `new QI()`, a parameter `QI` in another function no longer
drops the import (it did while declared names hid a class in the whole text).
