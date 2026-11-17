// Tween probe: undo (run with tests/fixtures/tween-probes/builders/build.ps1)
// How Flash 8 undoes a turned or scaled start keyframe. One Arrow movie
// clip per layer, one motion tween per layer from frame 0 to frame 60 (61
// frames) from the start keyframe under test back to the identity, set with
// element.matrix at (x + 20, y + 10) (the transformation point stays where
// the start keyframe had it, MANIFEST J21). Start keyframes: rotations by
// 6, 10, 17, 23, 30, 37, 42, 45, 48, 55, 63, 72, 84, 96, 110, 135, 150,
// 170, 190, 215, 240, 265, 290, 315, 340 and 355 degrees set with
// element.matrix (ut*, truncated to 16.16 by the IDE) and made with
// rotateSelection (ur*); rotations rounded to 16.16, set raw (un*);
// axis-aligned scales (us*); scaled, rotated and skewed matrices (uc*).
var NAME = "undo";
var OUT = JZ_OUT;
var LOG = JZ_LOG;
var FRAMES = 61;
var LAST = FRAMES - 1;
var FAILS = [];
FLfile.write(LOG, "");
function log(m) { FLfile.write(LOG, m + "\n", "append"); }
function step(label, fn) {
  try { var r = fn(); log("OK   " + label + (r === undefined ? "" : " -> " + r)); return true; }
  catch (e) { FAILS.push(label + ": " + e); log("FAIL " + label + ": " + e); return false; }
}
function solidFill(color) { var f = doc.getCustomFill(); f.style = "solid"; f.color = color; doc.setCustomFill(f); }
function noStroke() { var s = doc.getCustomStroke(); s.style = "noStroke"; doc.setCustomStroke(s); }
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
function place(layer, item, x, y) {
  var t = doc.getTimeline(), L = useLayer(layer), F = t.currentFrame;
  var before = t.layers[L].frames[F].elements.length, els, tries = 0;
  do {
    tries++; useLayer(layer);
    if (tries % 2) doc.addItem({x: x, y: y}, findItem(item)); else doc.library.addItemToDocument({x: x, y: y}, item);
    els = t.layers[L].frames[F].elements;
  } while (els.length == before && tries < 6);
  if (els.length == before) throw new Error("could not place " + item + " on " + layer);
  return els[els.length - 1];
}
function key(layer, frame) { useLayer(layer); tl.insertKeyframe(frame); }
function elAt(layer, frame) {
  var L = useLayer(layer);
  tl.currentFrame = frame;
  return tl.layers[L].frames[frame].elements[0];
}
function desc(el) {
  var m = el.matrix;
  return "(" + m.a * 65536 + "," + m.b * 65536 + "," + m.c * 65536 + "," + m.d * 65536 + "," + m.tx + "," + m.ty + ")";
}
// What else Flash 8's JSFL tells about an instance's transform (CS3 added
// rotation, scaleX and the like; Flash 8 may not have them).
function extra(el) {
  var s = [], k = ["rotation", "scaleX", "scaleY", "skewX", "skewY"];
  for (var i = 0; i < k.length; i++) {
    try { s.push(k[i] + "=" + el[k[i]]); } catch (e) { s.push(k[i] + ":" + e); }
  }
  return s.join(" ");
}
var RAD = Math.PI / 180;
// Scales, skews (degrees) and translation, Flash's convention (as in
// matrices.jsfl): a = sx cos(skY), b = sx sin(skY), c = -sy sin(skX),
// d = sy cos(skX).
function setM(el, sx, sy, skx, sky, tx, ty) {
  var m = el.matrix;
  m.a = sx * Math.cos(sky * RAD); m.b = sx * Math.sin(sky * RAD);
  m.c = -sy * Math.sin(skx * RAD); m.d = sy * Math.cos(skx * RAD);
  m.tx = tx; m.ty = ty;
  el.matrix = m;
  return desc(el);
}
// Raw 16.16 units: x axis (a, b), y axis (d, -c).
function setUnits(el, ax, ay, dx, dy, tx, ty) {
  var m = el.matrix;
  m.a = ax / 65536; m.b = ay / 65536; m.c = -dy / 65536; m.d = dx / 65536; m.tx = tx; m.ty = ty;
  el.matrix = m;
  return desc(el);
}
// A layer with an Arrow at (x, y) shaped by start(el), tweened back to the
// identity at (x + 20, y + 10).
function probe(name, x, y, start) {
  return step("layer " + name, function () {
    newLayer(name);
    var el = place(name, "Arrow", x, y);
    doc.selectNone(); doc.selection = [el];
    start(el, x, y);
    var s = desc(elAt(name, 0)) + " [" + extra(elAt(name, 0)) + "]";
    key(name, LAST);
    el = elAt(name, LAST);
    s += " -> " + setUnits(el, 65536, 0, 65536, 0, x + 20, y + 10);
    var L = useLayer(name);
    tl.createMotionTween(0, LAST - 1);
    var f = tl.layers[L].frames[0];
    f.motionTweenRotate = "auto"; f.motionTweenRotateTimes = 0; f.tweenEasing = 0; f.motionTweenScale = true;
    // Lock the finished layer: addItem on a stage full of unlocked layers
    // can hang Flash 8 (as in the guide probes).
    doc.selectNone(); tl.layers[L].locked = true;
    return s + " tween=" + f.tweenType + " rotate=" + f.motionTweenRotate + " scale=" + f.motionTweenScale;
  });
}
var ANGLES = [6, 10, 17, 23, 30, 37, 42, 45, 48, 55, 63, 72, 84, 96, 110, 135, 150, 170, 190, 215, 240, 265, 290,
              315, 340, 355];
function rounded(v) { return Math.floor(v * 65536 + 0.5); }
var CASES = [];
for (var i = 0; i < ANGLES.length; i++) {
  (function (a) {
    CASES.push(["ut" + a, function (el, x, y) { setM(el, 1, 1, a, a, x, y); }]);
  })(ANGLES[i]);
}
for (var i = 0; i < ANGLES.length; i++) {
  (function (a) {
    CASES.push(["ur" + a, function (el, x, y) { doc.rotateSelection(a); }]);
  })(ANGLES[i]);
}
var NEAREST = [6, 10, 42, 48, 135, 170];
for (var i = 0; i < NEAREST.length; i++) {
  (function (a) {
    CASES.push(["un" + a, function (el, x, y) {
      var c = rounded(Math.cos(a * RAD)), s = rounded(Math.sin(a * RAD));
      setUnits(el, c, s, c, s, x, y);
    }]);
  })(NEAREST[i]);
}
var SCALES = [["us15", 1.5, 1.5], ["us3", 3, 3], ["us075", 0.75, 0.75], ["us12_07", 1.2, 0.7], ["us2_05", 2, 0.5],
              ["us06_17", 0.6, 1.7]];
for (var i = 0; i < SCALES.length; i++) {
  (function (c) {
    CASES.push([c[0], function (el, x, y) { setM(el, c[1], c[2], 0, 0, x, y); }]);
  })(SCALES[i]);
}
CASES.push(["uc15_30", function (el, x, y) { setM(el, 1.5, 1.5, 30, 30, x, y); }]);
CASES.push(["uc08_50", function (el, x, y) { setM(el, 0.8, 0.8, 50, 50, x, y); }]);
CASES.push(["uc2_05_20", function (el, x, y) { setM(el, 2, 0.5, 20, 20, x, y); }]);
CASES.push(["uc13_135", function (el, x, y) { setM(el, 1.3, 1.3, 135, 135, x, y); }]);
CASES.push(["uc_skx20", function (el, x, y) { setM(el, 1, 1, 20, 0, x, y); }]);
CASES.push(["uc_skew", function (el, x, y) { setM(el, 1.5, 0.75, 20, -10, x, y); }]);
CASES.push(["uc_sk30_10", function (el, x, y) { setM(el, 1, 1, 30, 10, x, y); }]);
CASES.push(["uc_sel15_30", function (el, x, y) { doc.scaleSelection(1.5, 1.5); doc.rotateSelection(30); }]);
CASES.push(["uc_sel08_200", function (el, x, y) { doc.scaleSelection(0.8, 0.8); doc.rotateSelection(200); }]);

var doc = null, tl = null;
try {
  FLfile.createFolder(OUT);
  doc = fl.createDocument();
  var lib = doc.library;
  step("stage 800x650 @ 24fps", function () {
    doc.width = 800; doc.height = 650; doc.frameRate = 24; doc.backgroundColor = "#FFFFFF";
    fl.objectDrawingMode = false;
    return doc.width + "x" + doc.height;
  });
  step("symbol Arrow (movie clip)", function () {
    lib.addNewItem("movie clip", "Arrow");
    lib.editItem("Arrow");
    noStroke();
    solidFill("#3366CC"); doc.addNewRectangle({left: -30, top: -10, right: 20, bottom: 10}, 0, false, true);
    solidFill("#FF0000"); doc.addNewRectangle({left: 20, top: -5, right: 30, bottom: 5}, 0, false, true);
    doc.exitEditMode();
  });
  tl = doc.getTimeline();
  tl.layers[0].name = "base";
  for (var i = 0; i < CASES.length; i++) {
    var c = CASES[i];
    probe(c[0], 50 + (i % 9) * 88, 45 + Math.floor(i / 9) * 70, c[1]);
  }
  step("unlock every layer", function () { doc.selectNone(); for (var i = 0; i < tl.layers.length; i++) tl.layers[i].locked = false; });
  step("extend every layer to " + FRAMES + " frames", function () {
    var s = [];
    for (var i = 0; i < tl.layers.length; i++) {
      var n = tl.layers[i].frameCount;
      if (n < FRAMES) { useLayer(tl.layers[i].name); tl.insertFrames(FRAMES - n, false, n); }
      s.push(tl.layers[i].name + "=" + tl.layers[i].frameCount);
    }
    return s.join(" ");
  });
  step("save FLA", function () { return fl.saveDocument(doc, OUT + NAME + ".fla"); });
  step("reopen saved FLA, read the start keyframes back, export SWF from it", function () {
    fl.closeDocument(doc, false);
    doc = fl.openDocument(OUT + NAME + ".fla");
    tl = doc.getTimeline();
    var s = [];
    for (var i = 0; i < tl.layers.length; i++) {
      var fr = tl.layers[i].frames[0];
      if (fr && fr.elements.length) s.push(tl.layers[i].name + " " + desc(fr.elements[0]));
    }
    doc.exportSWF(OUT + "flash8.swf", true);
    return "\n     " + s.join("\n     ") + "\n     swf=" + FLfile.exists(OUT + "flash8.swf");
  });
} catch (e) { FAILS.push("top: " + e); log("ERROR: " + e); }
log("FAILED STEPS: " + FAILS.length);
for (var i = 0; i < FAILS.length; i++) log("  - " + FAILS[i]);
try { if (doc) fl.closeDocument(doc, false); } catch (e) { log("close: " + e); }
log("DONE");
fl.quit(false);
