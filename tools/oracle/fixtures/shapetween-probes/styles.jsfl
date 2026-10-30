// Shape-tween probe: styles (run with tools/oracle/fixtures/shapetween-probes/build.ps1)
// How Flash 8 pairs the start and end styles of a shape tween when they do
// not line up, one case per layer, each tween from frame 0 to frame 10, in a
// 4x2 grid of 135x195 px cells:
//   row 0: linear 3 stops -> linear 2 stops; linear -> radial; two fills (two
//          squares) -> one fill (one circle); one fill -> two fills;
//   row 1: stroke caps none / joins miter 4 px -> caps round / joins round 4 px;
//          stroke -> no stroke; solid fill -> linear gradient; a 50 % alpha
//          stroke around a fill (shows whether the stroke is drawn twice).
// Gradients come from tests/fixtures/_src/grad-src.swf (MANIFEST J3/J4) and
// strokes from a stroke template (J7). No scripts.
var NAME = "styles";
var OUT = JZ_OUT;
var SRC = JZ_SRC + "grad-src.swf";
var LOG = JZ_LOG;
var FRAMES = 12;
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
  return "template " + STROKE.style + " " + STROKE.thickness + "px";
}
function solidStroke(color, w, cap, join, miter) {
  var S = STROKE;
  S.style = "solid"; S.thickness = w; S.capType = cap || "round"; S.joinType = join || "round";
  S.miterLimit = miter || 3; S.scaleType = "normal"; S.strokeHinting = false;
  S.color = color;
  var sf = S.shapeFill; sf.style = "solid"; sf.color = color; S.shapeFill = sf;
  doc.setCustomStroke(S);
}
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
function gradient(kind, colors, pos, rect, rot) {
  var f = srcFill(kind);
  f.style = kind == "linear" ? "linearGradient" : "radialGradient"; f.colorArray = colors; f.posArray = pos;
  f.matrix = box(rect.left, rect.top, rect.right, rect.bottom, rot);
  f.overflow = "Extend"; f.linearRGB = false; f.focalPoint = 0;
  return f;
}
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
function at(layer, frame, blank) {
  var t = doc.getTimeline(), L = useLayer(layer);
  if (blank) t.insertBlankKeyframe(frame);
  useLayer(layer);
  t.currentFrame = frame;
  return L;
}
function shapeInfo(L, F) {
  var els = doc.getTimeline().layers[L].frames[F].elements, s = els.length + " el";
  for (var k = 0; k < els.length; k++) s += " [" + els[k].elementType + (els[k].elementType == "shape" ? " edges=" + els[k].edges.length : "") + "]";
  return s;
}
function shapeTween(layer) {
  var t = doc.getTimeline(), L = useLayer(layer), f = t.layers[L].frames[0];
  f.tweenType = "shape";
  f = t.layers[L].frames[0];
  return "tweenType=" + f.tweenType + " duration=" + f.duration + " | start " + shapeInfo(L, 0) + " | end " + shapeInfo(L, 10);
}
function cell(col, row) { return {x: 10 + col * 135, y: 5 + row * 195}; }
function R(c, l, t, r, b) { return {left: c.x + l, top: c.y + t, right: c.x + r, bottom: c.y + b}; }

var doc = null, tl = null, srcLayers = [], G = {};
try {
  FLfile.createFolder(OUT);
  doc = fl.createDocument();
  tl = doc.getTimeline();
  step("stage 550x400 @ 12fps, white, merge drawing", function () {
    doc.width = 550; doc.height = 400; doc.frameRate = 12; doc.backgroundColor = "#FFFFFF";
    fl.objectDrawingMode = false;
    return doc.width + "x" + doc.height;
  });
  step("stroke template", initStroke);
  step("import gradient source SWF, read the gradient fills", function () {
    tl.layers[0].name = "src";
    doc.importFile(SRC, false);
    doc.selectAll(); doc.breakApart(); doc.selectNone();
    for (var i = 0; i < tl.layers.length; i++) srcLayers.push(tl.layers[i].name);
    var c0 = cell(0, 0), c1 = cell(1, 0), c2 = cell(2, 1);
    G.g3 = gradient("linear", ["#FF0000", "#00FF00", "#0000FF"], [0, 128, 255], R(c0, 30, 40, 110, 120), 0);
    G.g2 = gradient("linear", ["#FFFF00", "#000000"], [0, 255], R(c0, 30, 40, 110, 120), Math.PI / 2);
    G.lin = gradient("linear", ["#FF00FF", "#00FFFF"], [0, 255], R(c1, 30, 40, 110, 120), 0);
    G.rad = gradient("radial", ["#FFFFFF", "#FF6600"], [0, 255], R(c1, 30, 40, 110, 120), 0);
    G.end = gradient("linear", ["#003366", "#FFCC00"], [0, 255], R(c2, 30, 40, 110, 120), Math.PI / 4);
    return "layers=" + srcLayers.join(",") + " g3=" + dump(G.g3) + " rad=" + dump(G.rad);
  });
  // row 1 (bottom) first
  var c31 = cell(3, 1), c21 = cell(2, 1), c11 = cell(1, 1), c01 = cell(0, 1);
  step("layer alpha_stroke: fill + 6 px stroke at 50% alpha -> same, moved down", function () {
    newLayer("alpha_stroke");
    var L = at("alpha_stroke", 0);
    solidFill("#FFCC00"); solidStroke("#00000080", 6, "round", "round");
    doc.addNewRectangle(R(c31, 30, 30, 100, 100), 0, false, false);
    at("alpha_stroke", 10, true);
    solidFill("#FFCC00"); solidStroke("#00000080", 6, "round", "round");
    doc.addNewRectangle(R(c31, 30, 90, 100, 160), 0, false, false);
    noStroke();
    return shapeTween("alpha_stroke");
  });
  step("layer solid_grad: solid #CC3333 rect -> linear gradient rect", function () {
    newLayer("solid_grad");
    var L = at("solid_grad", 0);
    noStroke(); solidFill("#CC3333");
    doc.addNewRectangle(R(c21, 30, 40, 110, 120), 0, false, true);
    at("solid_grad", 10, true);
    doc.setCustomFill(G.end);
    doc.addNewRectangle(R(c21, 30, 40, 110, 120), 0, false, true);
    return shapeTween("solid_grad");
  });
  step("layer stroke_gone: rect with 4 px #0000FF stroke -> rect without stroke", function () {
    newLayer("stroke_gone");
    var L = at("stroke_gone", 0);
    solidFill("#99CCFF"); solidStroke("#0000FF", 4, "round", "round");
    doc.addNewRectangle(R(c11, 30, 40, 110, 120), 0, false, false);
    at("stroke_gone", 10, true);
    noStroke(); solidFill("#99CCFF");
    doc.addNewRectangle(R(c11, 30, 40, 110, 120), 0, false, true);
    return shapeTween("stroke_gone");
  });
  step("layer caps: open polyline 4 px caps none / joins miter -> caps round / joins round", function () {
    newLayer("caps");
    var L = at("caps", 0);
    solidStroke("#006600", 4, "none", "miter", 3);
    doc.addNewLine({x: c01.x + 20, y: c01.y + 120}, {x: c01.x + 60, y: c01.y + 40});
    doc.addNewLine({x: c01.x + 60, y: c01.y + 40}, {x: c01.x + 100, y: c01.y + 120});
    at("caps", 10, true);
    solidStroke("#006600", 4, "round", "round");
    doc.addNewLine({x: c01.x + 20, y: c01.y + 60}, {x: c01.x + 60, y: c01.y + 140});
    doc.addNewLine({x: c01.x + 60, y: c01.y + 140}, {x: c01.x + 100, y: c01.y + 60});
    noStroke();
    return shapeTween("caps");
  });
  // row 0
  var c30 = cell(3, 0), c20 = cell(2, 0), c10 = cell(1, 0), c00 = cell(0, 0);
  step("layer one_two: one square (red) -> two circles (green, yellow)", function () {
    newLayer("one_two");
    var L = at("one_two", 0);
    noStroke(); solidFill("#FF0000");
    doc.addNewRectangle(R(c30, 35, 50, 95, 110), 0, false, true);
    at("one_two", 10, true);
    solidFill("#00CC00"); doc.addNewOval(R(c30, 10, 50, 60, 100), false, true);
    solidFill("#FFCC00"); doc.addNewOval(R(c30, 70, 110, 120, 160), false, true);
    return shapeTween("one_two");
  });
  step("layer two_one: two squares (red, blue) -> one circle (green)", function () {
    newLayer("two_one");
    var L = at("two_one", 0);
    noStroke(); solidFill("#FF0000"); doc.addNewRectangle(R(c20, 10, 50, 60, 100), 0, false, true);
    solidFill("#0000FF"); doc.addNewRectangle(R(c20, 70, 110, 120, 160), 0, false, true);
    at("two_one", 10, true);
    solidFill("#00CC00"); doc.addNewOval(R(c20, 35, 50, 95, 110), false, true);
    return shapeTween("two_one");
  });
  step("layer lin_rad: linear magenta/cyan rect -> radial white/orange oval", function () {
    newLayer("lin_rad");
    var L = at("lin_rad", 0);
    noStroke(); doc.setCustomFill(G.lin);
    doc.addNewRectangle(R(c10, 30, 40, 110, 120), 0, false, true);
    at("lin_rad", 10, true);
    doc.setCustomFill(G.rad);
    doc.addNewOval(R(c10, 30, 40, 110, 120), false, true);
    return shapeTween("lin_rad");
  });
  step("layer grad3_2: linear 3 stops (R, G, B) -> linear 2 stops (yellow, black) turned 90", function () {
    newLayer("grad3_2");
    var L = at("grad3_2", 0);
    noStroke(); doc.setCustomFill(G.g3);
    doc.addNewRectangle(R(c00, 30, 40, 110, 120), 0, false, true);
    at("grad3_2", 10, true);
    doc.setCustomFill(G.g2);
    doc.addNewRectangle(R(c00, 30, 40, 110, 120), 0, false, true);
    return shapeTween("grad3_2");
  });
  step("delete gradient source layer", function () {
    var removed = 0;
    for (var i = tl.layers.length - 1; i >= 0; i--) {
      for (var j = 0; j < srcLayers.length; j++) if (tl.layers[i].name == srcLayers[j]) { tl.deleteLayer(i); removed++; break; }
    }
    return "removed " + removed + "; layers=" + tl.layers.length;
  });
  step("extend every layer to " + FRAMES + " frames", function () {
    var s = [];
    for (var i = 0; i < tl.layers.length; i++) {
      var L = useLayer(tl.layers[i].name), n = tl.layers[L].frameCount;
      if (n < FRAMES) tl.insertFrames(FRAMES - n, false, n);
      s.push(tl.layers[L].name + ":" + tl.layers[L].frameCount);
    }
    return s.join(" ");
  });
  step("save FLA", function () { return fl.saveDocument(doc, OUT + NAME + ".fla"); });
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
