// Tween probe: decompose (run with tests/fixtures/tween-probes/builders/build.ps1)
// How Flash 8 takes a keyframe's scales and angles from its stored matrix.
// One Arrow movie clip per layer, one motion tween per layer from frame 0
// to frame 60 (61 frames). The start keyframe is the identity (so there is
// no undo step and the in-betweens show the end keyframe's own scale and
// angle); the end keyframe's matrix is set raw in 16.16 units with
// element.matrix: its x axis (a, b) and its y axis (d, -c) are vectors of
// length near 1 (truncated and rounded cos/sin of 6, 10, 15, 23, 30, 40,
// 42, 45, 55, 63, 72, 84, 140 and 190 degrees, and 65536 +- 1 or 2 on an
// axis), a few longer and shorter ones, and some arbitrary ones.
var NAME = "decompose";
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
    if (tries < 4) doc.addItem({x: x, y: y}, findItem(item)); else doc.library.addItemToDocument({x: x, y: y}, item);
    els = t.layers[L].frames[F].elements;
  } while (els.length == before && tries < 4);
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
// Raw 16.16 units: x axis (a, b), y axis (d, -c).
function setUnits(el, ax, ay, dx, dy, tx, ty) {
  var m = el.matrix;
  m.a = ax / 65536; m.b = ay / 65536; m.c = -dy / 65536; m.d = dx / 65536; m.tx = tx; m.ty = ty;
  el.matrix = m;
  return desc(el);
}
// A layer with an identity Arrow at (x, y) tweened to the raw end matrix at
// (x + 20, y + 10).
function probe(name, x, y, xa, ya) {
  return step("layer " + name, function () {
    newLayer(name);
    var el = place(name, "Arrow", x, y);
    var s = desc(el);
    key(name, LAST);
    el = elAt(name, LAST);
    s += " -> " + setUnits(el, xa[0], xa[1], ya[0], ya[1], x + 20, y + 10);
    s += " [" + extra(elAt(name, LAST)) + "]";
    var L = useLayer(name);
    tl.createMotionTween(0, LAST - 1);
    var f = tl.layers[L].frames[0];
    f.motionTweenRotate = "auto"; f.motionTweenRotateTimes = 0; f.tweenEasing = 0; f.motionTweenScale = true;
    return s + " tween=" + f.tweenType + " rotate=" + f.motionTweenRotate + " scale=" + f.motionTweenScale;
  });
}
var CASES = [
  ["d6t", [65176, 6850], [65176, 6850]],
  ["d6r", [65177, 6850], [65177, 6850]],
  ["d6a", [65176, 6851], [65175, 6850]],
  ["d6b", [65178, 6850], [65176, 6849]],
  ["d10t", [64540, 11380], [64540, 11380]],
  ["d10r", [64541, 11380], [64541, 11381]],
  ["d15", [63302, 16961], [63303, 16962]],
  ["d23", [60325, 25606], [60325, 25607]],
  ["d30", [56755, 32768], [56756, 32768]],
  ["d40t", [50203, 42125], [50203, 42125]],
  ["d40r", [50204, 42126], [50204, 42125]],
  ["d42t", [48702, 43852], [48702, 43852]],
  ["d42r", [48703, 43853], [48703, 43852]],
  ["d45t", [46340, 46340], [46340, 46341]],
  ["d45r", [46341, 46341], [46341, 46340]],
  ["d55", [37589, 53683], [37590, 53684]],
  ["d63", [29752, 58391], [29753, 58392]],
  ["d72", [20251, 62328], [20252, 62328]],
  ["d84", [6850, 65176], [6850, 65176]],
  ["d1p", [65537, 0], [65535, 0]],
  ["d1m", [65534, 0], [65538, 0]],
  ["d140", [-50203, 42125], [-50204, 42126]],
  ["d190", [-64540, -11380], [-64541, -11380]],
  ["d2x30", [113511, 65536], [113512, 65536]],
  ["dgen1", [60000, 26000], [58000, 30000]],
  ["dgen2", [40000, 52000], [42000, 50000]],
  ["dgen3", [20000, 62000], [24000, 61000]],
  ["dgen4", [12345, 65000], [15000, 64000]],
  ["dbig", [100000, 50000], [90000, 60000]],
  ["dsmall", [30000, 10000], [28000, 12000]]
];

var doc = null, tl = null;
try {
  FLfile.createFolder(OUT);
  doc = fl.createDocument();
  var lib = doc.library;
  step("stage 800x500 @ 24fps", function () {
    doc.width = 800; doc.height = 500; doc.frameRate = 24; doc.backgroundColor = "#FFFFFF";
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
    probe(c[0], 60 + (i % 7) * 110, 50 + Math.floor(i / 7) * 90, c[1], c[2]);
  }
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
  step("reopen saved FLA, read the end keyframes back, export SWF from it", function () {
    fl.closeDocument(doc, false);
    doc = fl.openDocument(OUT + NAME + ".fla");
    tl = doc.getTimeline();
    var s = [];
    for (var i = 0; i < tl.layers.length; i++) {
      var fr = tl.layers[i].frames[LAST];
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
