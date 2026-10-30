// Fixture builder: shapetweens  (run with tools/oracle/build-all.ps1)
// Shape tweens (Flash 8 "shape" tweenType), one case per layer, in a 4x4 grid
// of 135x98 px cells:
//   row 0: square -> circle with a colour change; ease -100 (IDE: in), +100
//          (IDE: out) and +40 on a square moving right;
//   row 1: a stroked rect -> stroked oval (2 px black -> 8 px magenta), a
//          stroke-only line (2 px -> 10 px, caps none), a 2-stop horizontal
//          linear gradient -> 3-stop vertical one, an alpha fill (100 % -> 20 %);
//   row 2: two separate squares -> two circles on one layer, square -> "house"
//          pentagon with blend distributive and with blend angular, a movie
//          clip and a graphic symbol (loop) whose timelines hold a shape tween;
//   row 3: a tween followed by a static keyframe and a blank keyframe, two
//          chained tweens (6 and 7 frames), a stroke appearing (none -> 6 px),
//          and a bar turned 90 degrees (the classic shape-hint case, here
//          without hints: Flash 8 JSFL has no shape-hint API, MANIFEST J24).
// Polygons are edited rectangles (MANIFEST J25). More cases (blend on six
// shape pairs, style pairing) are in tools/oracle/fixtures/shapetween-probes.
var NAME = "shapetweens";
var OUT = JZ_OUT;   // tests/fixtures/NAME/ (from the prelude build-all.ps1 prepends)
var SRC = JZ_SRC + "grad-src.swf";
var LOG = JZ_LOG;   // target/oracle/logs/NAME.log
var FRAMES = 24;
var FAILS = [];
FLfile.write(LOG, "");
function log(m) { FLfile.write(LOG, m + "\n", "append"); }
function step(label, fn) {
  try { var r = fn(); log("OK   " + label + (r === undefined ? "" : " -> " + r)); return true; }
  catch (e) { FAILS.push(label + ": " + e); log("FAIL " + label + ": " + e); return false; }
}
function dump(o) {
  if (o === null || o === undefined) return String(o);
  var s = "{";
  for (var k in o) {
    var v = o[k];
    if (v && typeof v == "object" && v.length !== undefined) v = "[" + v.join(",") + "]";
    else if (v && typeof v == "object") v = dump(v);
    s += k + ":" + (typeof v == "number" ? Math.round(v * 1000) / 1000 : v) + " ";
  }
  return s + "}";
}
function solidFill(color) { var f = doc.getCustomFill(); f.style = "solid"; f.color = color; doc.setCustomFill(f); }
function noStroke() { var s = doc.getCustomStroke(); s.style = "noStroke"; doc.setCustomStroke(s); }
// ---- Stroke template (MANIFEST J7): a Stroke read back from a selected line
// is complete; the getCustomStroke() stub is not.
var STROKE = null;
function initStroke() {
  var t = doc.getTimeline();
  doc.selectNone(); t.setSelectedLayers(0, true); t.currentLayer = 0;
  t.addNewLayer("_stroke_tmp");
  var s0 = doc.getCustomStroke(); s0.style = "solid"; s0.color = "#000000"; s0.thickness = 1; s0.capType = "round"; s0.joinType = "round";
  doc.setCustomStroke(s0);
  doc.addNewLine({x: 10, y: 10}, {x: 60, y: 10});
  doc.selectNone();
  doc.mouseClick({x: 35, y: 10}, false, true);
  STROKE = doc.getCustomStroke("selection");
  doc.selectNone();
  for (var i = 0; i < t.layers.length; i++) if (t.layers[i].name == "_stroke_tmp") break;
  t.setSelectedLayers(i, true); t.currentLayer = i;
  t.deleteLayer(i);
  doc.selectNone(); t.setSelectedLayers(0, true); t.currentLayer = 0;
  if (!STROKE || STROKE.thickness != 1) throw new Error("no valid Stroke template");
  return "template " + STROKE.style + " " + STROKE.thickness + "px; layers now " + t.layers.length;
}
function solidStroke(color, w, cap, join, miter) {
  var S = STROKE;
  S.style = "solid"; S.thickness = w; S.capType = cap || "round"; S.joinType = join || "round";
  S.miterLimit = miter || 3; S.scaleType = "normal"; S.strokeHinting = false;
  S.color = color;
  var sf = S.shapeFill; sf.style = "solid"; sf.color = color; S.shapeFill = sf;
  doc.setCustomStroke(S);
}
// ---- Gradients (MANIFEST J3/J4): a valid gradient Fill is read from the
// shapes of the imported tests/fixtures/_src/grad-src.swf and then modified.
var SRCPT = {linear: {x: 70, y: 50}, radial: {x: 190, y: 50}};
function srcFill(kind) {
  var t = doc.getTimeline(), cur = t.currentLayer;
  doc.selectNone();
  doc.mouseClick(SRCPT[kind], false, true);
  var f = doc.getCustomFill("selection");
  doc.selectNone();
  t.currentLayer = cur;
  if (!f || f.style.indexOf("Gradient") < 0) throw new Error("no valid " + kind + " source fill: " + dump(f));
  return f;
}
function box(l, t, r, b, rot) {
  var w = (r - l) / 1638.4, h = (b - t) / 1638.4;
  var c = Math.cos(rot || 0), s = Math.sin(rot || 0);
  return {a: w * c, b: w * s, c: -h * s, d: h * c, tx: (l + r) / 2, ty: (t + b) / 2};
}
function gradient(colors, pos, rect, rot) {
  var f = srcFill("linear");
  f.style = "linearGradient"; f.colorArray = colors; f.posArray = pos;
  f.matrix = box(rect.left, rect.top, rect.right, rect.bottom, rot);
  f.overflow = "Extend"; f.linearRGB = false; f.focalPoint = 0;
  return f;
}
// ---- layer helpers (MANIFEST J11/J12)
function layerIndex(t, name) {
  for (var i = 0; i < t.layers.length; i++) if (t.layers[i].name == name) return i;
  throw new Error("no layer " + name);
}
function useLayer(name) {
  var t = doc.getTimeline(), i = layerIndex(t, name);
  doc.selectNone(); t.setSelectedLayers(i, true); t.currentLayer = i;
  return i;
}
function newLayer(name) {
  var t = doc.getTimeline();
  doc.selectNone(); t.setSelectedLayers(0, true); t.currentLayer = 0;
  t.addNewLayer(name);
  return useLayer(name);
}
function findItem(name) {
  var it = doc.library.items;
  for (var i = 0; i < it.length; i++) if (it[i].name == name) return it[i];
  throw new Error("no library item " + name);
}
function place(layer, item, x, y, name) {
  var t = doc.getTimeline(), L = useLayer(layer), F = t.currentFrame;
  var before = t.layers[L].frames[F].elements.length, els, tries = 0;
  do {
    tries++; useLayer(layer);
    if (tries < 4) doc.addItem({x: x, y: y}, findItem(item)); else doc.library.addItemToDocument({x: x, y: y}, item);
    els = t.layers[L].frames[F].elements;
  } while (els.length == before && tries < 4);
  if (tries > 1) log("     (" + item + " needed " + tries + " placement attempt(s))");
  if (els.length == before) throw new Error("could not place " + item + " on " + layer);
  var el = els[els.length - 1];
  if (name) el.name = name;
  return el;
}
// Go to (layer, frame) for drawing; with blank, insert a blank keyframe first.
function at(layer, frame, blank) {
  var t = doc.getTimeline(), L = useLayer(layer);
  if (blank) t.insertBlankKeyframe(frame);
  useLayer(layer);
  t.currentFrame = frame;
  return L;
}
function shapeInfo(t, L, F) {
  var els = t.layers[L].frames[F].elements, s = els.length + " el";
  for (var k = 0; k < els.length; k++) {
    var e = els[k];
    s += " [" + e.elementType + (e.elementType == "shape" ? " edges=" + e.edges.length + " contours=" + e.contours.length : "") +
         " bounds=(" + Math.round(e.left * 100) / 100 + "," + Math.round(e.top * 100) / 100 + ") " +
         Math.round(e.width * 100) / 100 + "x" + Math.round(e.height * 100) / 100 + "]";
  }
  return s;
}
// Make the keyframe at (layer, frame) a shape tween; props are frame properties.
function shapeTween(layer, frame, props) {
  var t = doc.getTimeline(), L = useLayer(layer), f = t.layers[L].frames[frame];
  f.tweenType = "shape";
  for (var k in props) f[k] = props[k];
  f = t.layers[L].frames[frame];
  return "frame " + frame + ": tweenType=" + f.tweenType + " tweenEasing=" + f.tweenEasing + " shapeTweenBlend=" +
         f.shapeTweenBlend + " startFrame=" + f.startFrame + " duration=" + f.duration;
}
function extend(layer) {
  var t = doc.getTimeline(), L = useLayer(layer), n = t.layers[L].frameCount;
  if (n < FRAMES) t.insertFrames(FRAMES - n, false, n);
  return layer + " " + n + " -> " + t.layers[L].frameCount;
}
// Cell (col, row) of the 4x4 grid: left/top of a 135x98 px cell.
function cell(col, row) { return {x: 10 + col * 135, y: 5 + row * 98}; }
function R(c, l, t, r, b) { return {left: c.x + l, top: c.y + t, right: c.x + r, bottom: c.y + b}; }
// Square -> house: the end keyframe is a rect whose top edge is split
// (Edge.splitEdge), the new vertex raised by 30 px (Vertex.setLocation) and
// the two roof edges straightened (Edge.setControl). Edges are found by their
// control points: HalfEdge.getVertex/getNext do not follow the edge order.
// Each edit is its own beginEdit/endEdit, and the shape is fetched again after
// each (the old object's vertex list is stale).
function near(p, x, y) { return Math.abs(p.x - x) < 0.01 && Math.abs(p.y - y) < 0.01; }
function house(layer, frame, rect, color) {
  var t = doc.getTimeline(), L = at(layer, frame, false);
  solidFill(color);
  doc.addNewRectangle(rect, 0, false, true);
  var mid = (rect.left + rect.right) / 2, apex = rect.top - 30, split = false, moved = false, straight = 0, i, e, c0, c2;
  var sh = t.layers[L].frames[frame].elements[0];
  sh.beginEdit();
  for (i = 0; i < sh.edges.length; i++) {
    e = sh.edges[i]; c0 = e.getControl(0); c2 = e.getControl(2);
    if (Math.abs(c0.y - rect.top) < 0.01 && Math.abs(c2.y - rect.top) < 0.01) { e.splitEdge(0.5); split = true; break; }
  }
  sh.endEdit();
  if (!split) throw new Error("no top edge");
  sh = t.layers[L].frames[frame].elements[0];
  sh.beginEdit();
  for (i = 0; i < sh.vertices.length; i++) if (near(sh.vertices[i], mid, rect.top)) { sh.vertices[i].setLocation(mid, apex); moved = true; break; }
  sh.endEdit();
  if (!moved) throw new Error("split vertex not found");
  sh = t.layers[L].frames[frame].elements[0];
  sh.beginEdit();
  for (i = 0; i < sh.edges.length; i++) {
    e = sh.edges[i]; c0 = e.getControl(0); c2 = e.getControl(2);
    if (near(c0, mid, apex) || near(c2, mid, apex)) { e.setControl(1, (c0.x + c2.x) / 2, (c0.y + c2.y) / 2); straight++; }
  }
  sh.endEdit();
  if (straight != 2) throw new Error("roof edges straightened: " + straight);
  sh = t.layers[L].frames[frame].elements[0];
  var s = [];
  for (i = 0; i < sh.edges.length; i++) {
    e = sh.edges[i]; c0 = e.getControl(0); var c1 = e.getControl(1); c2 = e.getControl(2);
    s.push("(" + c0.x + "," + c0.y + ")-(" + c1.x + "," + c1.y + ")-(" + c2.x + "," + c2.y + ")" + (e.isLine ? "L" : "Q"));
  }
  return shapeInfo(t, L, frame) + " edges " + s.join(" ");
}

var doc = null, tl = null, srcLayers = [];
try {
  FLfile.createFolder(OUT);
  doc = fl.createDocument();
  var lib = doc.library;
  tl = doc.getTimeline();
  step("stage 550x400 @ 12fps, white, merge drawing", function () {
    doc.width = 550; doc.height = 400; doc.frameRate = 12; doc.backgroundColor = "#FFFFFF";
    fl.objectDrawingMode = false;
    return doc.width + "x" + doc.height + " @" + doc.frameRate + " objectDrawingMode=" + fl.objectDrawingMode;
  });
  step("stroke template", initStroke);

  // ---------------------------------------------------------------- library: Morpher (movie clip)
  step("symbol Morpher (movie clip): square -> circle shape tween over 10 frames, traces, stop()", function () {
    lib.addNewItem("movie clip", "Morpher");
    lib.editItem("Morpher");
    var t = doc.getTimeline();
    t.layers[0].name = "morph";
    noStroke();
    solidFill("#336699");
    doc.addNewRectangle({left: -25, top: -25, right: 25, bottom: 25}, 0, false, true);
    t.insertBlankKeyframe(10);
    t.currentFrame = 10;
    solidFill("#FF9900");
    doc.addNewOval({left: -20, top: -20, right: 20, bottom: 20}, false, true);
    var s = shapeTween("morph", 0, {}) + " | start " + shapeInfo(t, 0, 0) + " | end " + shapeInfo(t, 0, 10);
    newLayer("actions");
    var A = useLayer("actions");
    t.layers[A].frames[0].actionScript = 'trace("morph_mc: frame " + _currentframe);';
    t.insertBlankKeyframe(10);
    t.layers[A].frames[10].actionScript = 'trace("morph_mc: frame " + _currentframe);\nstop();';
    s += " | clip frames=" + t.frameCount;
    doc.exitEditMode();
    return s;
  });
  step("symbol MorphG (graphic): circle -> square shape tween over frames 0-6, 8 frames", function () {
    lib.addNewItem("graphic", "MorphG");
    lib.editItem("MorphG");
    var t = doc.getTimeline();
    t.layers[0].name = "morph";
    noStroke();
    solidFill("#CC0066");
    doc.addNewOval({left: -20, top: -20, right: 20, bottom: 20}, false, true);
    t.insertBlankKeyframe(6);
    t.currentFrame = 6;
    solidFill("#0066CC");
    doc.addNewRectangle({left: -15, top: -25, right: 15, bottom: 25}, 0, false, true);
    var s = shapeTween("morph", 0, {});
    t.insertFrames(1, false, 7);
    s += " | start " + shapeInfo(t, 0, 0) + " | end " + shapeInfo(t, 0, 6) + " | graphic frames=" + t.frameCount;
    doc.exitEditMode();
    return s;
  });
  tl = doc.getTimeline();

  // ---------------------------------------------------------------- gradient source (deleted below)
  step("import gradient source SWF and read two linear fills", function () {
    tl.layers[0].name = "src";
    doc.importFile(SRC, false);
    doc.selectAll();
    doc.breakApart();
    doc.selectNone();
    var s = "layers=" + tl.layers.length;
    for (var i = 0; i < tl.layers.length; i++) { srcLayers.push(tl.layers[i].name); s += " " + tl.layers[i].name + ":" + tl.layers[i].frames[0].elements.length; }
    return s;
  });
  var GA = null, GB = null, c12 = cell(2, 1);
  step("gradient fills: A = red -> yellow horizontal (2 stops), B = blue/white/green vertical (3 stops)", function () {
    GA = gradient(["#FF0000", "#FFFF00"], [0, 255], R(c12, 20, 20, 80, 80), 0);
    GB = gradient(["#0000FF", "#FFFFFF", "#00FF00"], [0, 128, 255], R(c12, 30, 10, 110, 90), Math.PI / 2);
    return "A=" + dump(GA) + " | B=" + dump(GB);
  });

  // ---------------------------------------------------------------- layers, bottom to top
  // row 3 first: new layers go on top, so the layer list then reads like the grid
  var c33 = cell(3, 3);
  step("layer rotate: bar 60x16 -> bar 16x60 (turned 90), same centre, frames 0-12", function () {
    newLayer("rotate");
    var t = tl, L = at("rotate", 0);
    noStroke(); solidFill("#8844CC");
    doc.addNewRectangle(R(c33, 37, 41, 97, 57), 0, false, true);
    at("rotate", 12, true);
    solidFill("#8844CC");
    doc.addNewRectangle(R(c33, 59, 19, 75, 79), 0, false, true);
    return shapeTween("rotate", 0, {}) + " | start " + shapeInfo(t, L, 0) + " | end " + shapeInfo(t, L, 12);
  });
  var c23 = cell(2, 3);
  step("layer stroke_add: rect without stroke -> rect with a 6 px stroke, frames 0-12", function () {
    newLayer("stroke_add");
    var t = tl, L = at("stroke_add", 0);
    noStroke(); solidFill("#99CC00");
    doc.addNewRectangle(R(c23, 30, 20, 90, 80), 0, false, true);
    at("stroke_add", 12, true);
    solidFill("#99CC00"); solidStroke("#006600", 6, "round", "round");
    doc.addNewRectangle(R(c23, 30, 20, 90, 80), 0, false, false);
    noStroke();
    return shapeTween("stroke_add", 0, {}) + " | start " + shapeInfo(t, L, 0) + " | end " + shapeInfo(t, L, 12);
  });
  var c13 = cell(1, 3);
  step("layer chain: square -> circle (0-6) -> wide rect (6-13), two chained tweens", function () {
    newLayer("chain");
    var t = tl, L = at("chain", 0);
    noStroke(); solidFill("#CC3333");
    doc.addNewRectangle(R(c13, 20, 25, 70, 75), 0, false, true);
    at("chain", 6, true);
    solidFill("#3333CC");
    doc.addNewOval(R(c13, 50, 20, 110, 80), false, true);
    at("chain", 13, true);
    solidFill("#33CC33");
    doc.addNewRectangle(R(c13, 10, 35, 120, 65), 0, false, true);
    return shapeTween("chain", 0, {}) + " | " + shapeTween("chain", 6, {}) + " | k0 " + shapeInfo(t, L, 0) +
           " | k6 " + shapeInfo(t, L, 6) + " | k13 " + shapeInfo(t, L, 13);
  });
  var c03 = cell(0, 3);
  step("layer static_blank: tween 0-7 (square -> oval), static keyframe 12 (other rect), blank keyframe 18", function () {
    newLayer("static_blank");
    var t = tl, L = at("static_blank", 0);
    noStroke(); solidFill("#996633");
    doc.addNewRectangle(R(c03, 15, 20, 65, 70), 0, false, true);
    at("static_blank", 7, true);
    solidFill("#669933");
    doc.addNewOval(R(c03, 60, 15, 120, 75), false, true);
    at("static_blank", 12, true);
    solidFill("#333399");
    doc.addNewRectangle(R(c03, 30, 30, 100, 60), 0, false, true);
    at("static_blank", 18, true);
    return shapeTween("static_blank", 0, {}) + " | k0 " + shapeInfo(t, L, 0) + " | k7 " + shapeInfo(t, L, 7) +
           " | k12 " + shapeInfo(t, L, 12) + " | k18 " + shapeInfo(t, L, 18);
  });

  // row 2
  var c32 = cell(3, 2);
  step("layer in_clip: Morpher instance morph_mc", function () {
    newLayer("in_clip");
    at("in_clip", 0);
    var el = place("in_clip", "Morpher", c32.x + 35, c32.y + 49, "morph_mc");
    return el.name + " " + dump(el.matrix);
  });
  step("layer in_graphic: MorphG instance, loop from frame 0", function () {
    newLayer("in_graphic");
    at("in_graphic", 0);
    var el = place("in_graphic", "MorphG", c32.x + 100, c32.y + 49);
    el.loop = "loop"; el.firstFrame = 0;
    return el.symbolType + " loop=" + el.loop + " firstFrame=" + el.firstFrame + " " + dump(el.matrix);
  });
  var c22 = cell(2, 2), c12b = cell(1, 2);
  step("layer blend_ang: square -> house, shapeTweenBlend angular", function () {
    newLayer("blend_ang");
    var t = tl, L = at("blend_ang", 0);
    noStroke(); solidFill("#CC6699");
    doc.addNewRectangle(R(c22, 20, 30, 70, 80), 0, false, true);
    at("blend_ang", 12, true);
    var e = house("blend_ang", 12, R(c22, 50, 45, 110, 90), "#6699CC");
    return shapeTween("blend_ang", 0, {shapeTweenBlend: "angular"}) + " | start " + shapeInfo(t, L, 0) + " | end " + e;
  });
  step("layer blend_dist: square -> house, shapeTweenBlend distributive", function () {
    newLayer("blend_dist");
    var t = tl, L = at("blend_dist", 0);
    noStroke(); solidFill("#CC6699");
    doc.addNewRectangle(R(c12b, 20, 30, 70, 80), 0, false, true);
    at("blend_dist", 12, true);
    var e = house("blend_dist", 12, R(c12b, 50, 45, 110, 90), "#6699CC");
    return shapeTween("blend_dist", 0, {shapeTweenBlend: "distributive"}) + " | start " + shapeInfo(t, L, 0) + " | end " + e;
  });
  var c02 = cell(0, 2);
  step("layer two_shapes: two squares (red, blue) -> two circles (green, yellow)", function () {
    newLayer("two_shapes");
    var t = tl, L = at("two_shapes", 0);
    noStroke(); solidFill("#FF0000");
    doc.addNewRectangle(R(c02, 10, 10, 50, 50), 0, false, true);
    solidFill("#0000FF");
    doc.addNewRectangle(R(c02, 75, 10, 115, 50), 0, false, true);
    at("two_shapes", 12, true);
    solidFill("#00CC00");
    doc.addNewOval(R(c02, 10, 45, 50, 85), false, true);
    solidFill("#FFCC00");
    doc.addNewOval(R(c02, 75, 45, 115, 85), false, true);
    return shapeTween("two_shapes", 0, {}) + " | start " + shapeInfo(t, L, 0) + " | end " + shapeInfo(t, L, 12);
  });

  // row 1
  var c31 = cell(3, 1);
  step("layer alpha: circle #00AA00 alpha 100% -> bigger circle alpha 20%", function () {
    newLayer("alpha");
    var t = tl, L = at("alpha", 0);
    noStroke(); solidFill("#00AA00");
    doc.addNewOval(R(c31, 40, 30, 80, 70), false, true);
    at("alpha", 12, true);
    solidFill("#00AA0033");
    doc.addNewOval(R(c31, 15, 5, 105, 95), false, true);
    return shapeTween("alpha", 0, {}) + " | start " + shapeInfo(t, L, 0) + " | end " + shapeInfo(t, L, 12) +
           " | end fill " + dump(doc.getCustomFill());
  });
  step("layer gradient: rect with gradient A -> oval with gradient B", function () {
    newLayer("gradient");
    var t = tl, L = at("gradient", 0);
    noStroke();
    doc.setCustomFill(GA);
    doc.addNewRectangle(R(c12, 20, 20, 80, 80), 0, false, true);
    at("gradient", 12, true);
    doc.setCustomFill(GB);
    doc.addNewOval(R(c12, 30, 10, 110, 90), false, true);
    return shapeTween("gradient", 0, {}) + " | start " + shapeInfo(t, L, 0) + " | end " + shapeInfo(t, L, 12);
  });
  step("delete gradient source layer", function () {
    var removed = 0;
    for (var i = tl.layers.length - 1; i >= 0; i--) {
      for (var j = 0; j < srcLayers.length; j++) if (tl.layers[i].name == srcLayers[j]) { tl.deleteLayer(i); removed++; break; }
    }
    return "removed " + removed + "; layers=" + tl.layers.length + " library items=" + lib.items.length;
  });
  var c11 = cell(1, 1);
  step("layer stroke_only: line 2 px #0000FF (caps none) -> diagonal line 10 px #FF6600 (caps none)", function () {
    newLayer("stroke_only");
    var t = tl, L = at("stroke_only", 0);
    solidStroke("#0000FF", 2, "none", "round");
    doc.addNewLine({x: c11.x + 15, y: c11.y + 30}, {x: c11.x + 115, y: c11.y + 30});
    at("stroke_only", 12, true);
    solidStroke("#FF6600", 10, "none", "round");
    doc.addNewLine({x: c11.x + 25, y: c11.y + 85}, {x: c11.x + 105, y: c11.y + 45});
    noStroke();
    return shapeTween("stroke_only", 0, {}) + " | start " + shapeInfo(t, L, 0) + " | end " + shapeInfo(t, L, 12);
  });
  var c01 = cell(0, 1);
  step("layer stroke: rect #FFCC00 + 2 px #000000 stroke -> oval #00CCCC + 8 px #CC00CC stroke", function () {
    newLayer("stroke");
    var t = tl, L = at("stroke", 0);
    solidFill("#FFCC00"); solidStroke("#000000", 2, "round", "round");
    doc.addNewRectangle(R(c01, 20, 20, 80, 80), 0, false, false);
    at("stroke", 12, true);
    solidFill("#00CCCC"); solidStroke("#CC00CC", 8, "round", "round");
    doc.addNewOval(R(c01, 40, 15, 120, 85), false, false);
    noStroke();
    return shapeTween("stroke", 0, {}) + " | start " + shapeInfo(t, L, 0) + " | end " + shapeInfo(t, L, 12);
  });

  // row 0: square -> circle, and three eased tweens of a square moving 70 px right
  function eased(col, name, color, ease) {
    return step("layer " + name + ": square moves 70 px right, tweenEasing " + ease, function () {
      var c = cell(col, 0);
      newLayer(name);
      var t = tl, L = at(name, 0);
      noStroke(); solidFill(color);
      doc.addNewRectangle(R(c, 10, 30, 50, 70), 0, false, true);
      at(name, 12, true);
      solidFill(color);
      doc.addNewRectangle(R(c, 80, 30, 120, 70), 0, false, true);
      return shapeTween(name, 0, {tweenEasing: ease}) + " | start " + shapeInfo(t, L, 0) + " | end " + shapeInfo(t, L, 12);
    });
  }
  eased(3, "ease_mid", "#009999", 40);
  eased(2, "ease_out", "#999900", 100);
  eased(1, "ease_in", "#990099", -100);
  var c00 = cell(0, 0);
  step("layer sq_circle: square #FF0000 -> circle #0000FF, frames 0-12", function () {
    newLayer("sq_circle");
    var t = tl, L = at("sq_circle", 0);
    noStroke(); solidFill("#FF0000");
    doc.addNewRectangle(R(c00, 20, 20, 80, 80), 0, false, true);
    at("sq_circle", 12, true);
    solidFill("#0000FF");
    doc.addNewOval(R(c00, 40, 10, 120, 90), false, true);
    return shapeTween("sq_circle", 0, {}) + " | start " + shapeInfo(t, L, 0) + " | end " + shapeInfo(t, L, 12);
  });

  // ---------------------------------------------------------------- actions
  step("layer actions: traces on frames 1, 8, 13, 19 and 24 (+ stop)", function () {
    newLayer("actions");
    var A = useLayer("actions");
    var probe = 'trace("shapetweens: frame " + _currentframe + ", morph_mc._currentframe = " + morph_mc._currentframe);';
    tl.layers[A].frames[0].actionScript = probe;
    var keys = [7, 12, 18, FRAMES - 1];
    for (var i = 0; i < keys.length; i++) {
      useLayer("actions");
      tl.insertBlankKeyframe(keys[i]);
      tl.layers[A].frames[keys[i]].actionScript = probe + (keys[i] == FRAMES - 1 ? "\nstop();" : "");
    }
    return "actions frameCount=" + tl.layers[A].frameCount;
  });
  step("extend every layer to " + FRAMES + " frames", function () {
    var s = [];
    for (var i = 0; i < tl.layers.length; i++) s.push(extend(tl.layers[i].name));
    return s.join(", ") + "; timeline frameCount=" + tl.frameCount;
  });
  step("summary", function () {
    var s = "layers=" + tl.layers.length + " frames=" + tl.frameCount + " library=" + lib.items.length;
    for (var i = 0; i < tl.layers.length; i++) {
      var fr = tl.layers[i].frames, keys = [];
      for (var k = 0; k < fr.length; k++) {
        if (fr[k].startFrame != k) continue;
        var tag = fr[k].tweenType == "shape" ? "s(" + fr[k].tweenEasing + "," + fr[k].shapeTweenBlend + ")" : (fr[k].tweenType == "motion" ? "m" : "");
        keys.push(k + tag + ":" + fr[k].elements.length);
      }
      s += "\n     " + tl.layers[i].name + ": frames=" + fr.length + " keys=" + keys.join(",");
    }
    return s;
  });
  step("save FLA", function () { return fl.saveDocument(doc, OUT + NAME + ".fla"); });
  // Publish from the saved file (MANIFEST J15).
  step("reopen saved FLA, export SWF from it", function () {
    fl.closeDocument(doc, false);
    doc = fl.openDocument(OUT + NAME + ".fla");
    doc.exportSWF(OUT + "flash8.swf", true);
    return doc.name + " -> " + FLfile.exists(OUT + "flash8.swf");
  });
} catch (e) { FAILS.push("top: " + e); log("ERROR: " + e); }
log("FAILED STEPS: " + FAILS.length);
for (var i = 0; i < FAILS.length; i++) log("  - " + FAILS[i]);
try { if (doc) fl.closeDocument(doc, false); } catch (e) { log("close: " + e); }
log("DONE");
fl.quit(false);
