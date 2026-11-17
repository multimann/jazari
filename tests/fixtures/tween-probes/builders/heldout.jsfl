// Tween probe: heldout (run with tests/fixtures/tween-probes/builders/build.ps1)
// Held out: no rule was fitted on it. Random start and end keyframe
// matrices (a deterministic LCG), set raw in 16.16 units with
// element.matrix, so that the decomposition, length table, undo and angle
// rules are scored on values they were not fitted on. One Arrow movie clip
// per layer, one motion tween per layer from frame 0 to frame 60 (61
// frames).
//   ra*: pure turns with uniform scales, both keyframes random (some with
//        scale off, some CW/CCW);
//   kb*: anisotropic and skewed keyframes, both random;
//   ia*: identity start, random pure end;
//   ui*: random start (skew included), identity end;
//   ne*: identity start, end axis (65536, 1024*i - k): the root table's
//        near-entry threshold (k on both sides of 128).
var NAME = "heldout";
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
// Raw 16.16 units: x axis (a, b), y axis (d, -c).
function setUnits(el, u, tx, ty) {
  var m = el.matrix;
  m.a = u[0] / 65536; m.b = u[1] / 65536; m.c = -u[3] / 65536; m.d = u[2] / 65536; m.tx = tx; m.ty = ty;
  el.matrix = m;
  return desc(el);
}
// Deterministic random numbers (LCG).
var SEED = 20261110;
function rnd() { SEED = (SEED * 1103515245 + 12345) % 2147483648; return SEED / 2147483648; }
function between(lo, hi) { return lo + (hi - lo) * rnd(); }
// Units of an x axis at angle `ax` (degrees) of length `sx`, and a y axis at
// angle `ax + skew` of length `sy`.
function units(ax, sx, sy, skew) {
  var r = Math.PI / 180, ay = ax + skew;
  return [Math.round(Math.cos(ax * r) * sx * 65536), Math.round(Math.sin(ax * r) * sx * 65536),
          Math.round(Math.cos(ay * r) * sy * 65536), Math.round(Math.sin(ay * r) * sy * 65536)];
}
function probe(name, x, y, u0, u1, dx, dy, rotate, times, scale) {
  return step("layer " + name, function () {
    newLayer(name);
    var el = place(name, "Arrow", x, y);
    var s = "";
    if (u0) s += setUnits(el, u0, x, y); else s += desc(el);
    key(name, LAST);
    el = elAt(name, LAST);
    if (u1) s += " -> " + setUnits(el, u1, x + dx, y + dy);
    else s += " -> " + setUnits(el, [65536, 0, 65536, 0], x + dx, y + dy);
    var L = useLayer(name);
    tl.createMotionTween(0, LAST - 1);
    var f = tl.layers[L].frames[0];
    f.motionTweenRotate = rotate; f.motionTweenRotateTimes = times; f.tweenEasing = 0; f.motionTweenScale = scale;
    return s + " tween=" + f.tweenType + " rotate=" + f.motionTweenRotate + " scale=" + f.motionTweenScale;
  });
}
var CASES = [];
(function () {
  var i, rot, times;
  for (i = 0; i < 14; i++) {
    rot = i % 5 == 3 ? "clockwise" : (i % 5 == 4 ? "counter-clockwise" : "auto");
    times = rot == "auto" ? 0 : 1;
    var s0 = between(0.6, 1.8), s1 = between(0.6, 1.8);
    CASES.push(["ra" + i, units(between(0, 360), s0, s0, 0), units(between(0, 360), s1, s1, 0),
                Math.round(between(-40, 40)), Math.round(between(-30, 30)), rot, times, i % 4 != 2]);
  }
  for (i = 0; i < 14; i++) {
    CASES.push(["kb" + i,
                units(between(0, 360), between(0.6, 1.8), between(0.6, 1.8), between(-25, 25)),
                units(between(0, 360), between(0.6, 1.8), between(0.6, 1.8), between(-25, 25)),
                Math.round(between(-40, 40)), Math.round(between(-30, 30)), "auto", 0, true]);
  }
  for (i = 0; i < 7; i++) {
    var s = between(0.6, 1.8);
    CASES.push(["ia" + i, null, units(between(0, 360), s, s, 0),
                Math.round(between(-40, 40)), Math.round(between(-30, 30)), "auto", 0, true]);
  }
  for (i = 0; i < 7; i++) {
    CASES.push(["ui" + i,
                units(between(0, 360), between(0.6, 1.8), between(0.6, 1.8), i % 2 ? between(-25, 25) : 0),
                null, Math.round(between(-40, 40)), Math.round(between(-30, 30)), "auto", 0, true]);
  }
  var ks = [20, 50, 70, 90, 110, 125, 135, 150, 170, 190, 205, 230, 260, 300];
  for (i = 0; i < ks.length; i++) {
    var r = 1024 * Math.floor(between(2, 60)) - ks[i];
    CASES.push(["ne" + i, null, [65536, r, 65536, r], 20, 10, "auto", 0, true]);
  }
})();

var doc = null, tl = null;
try {
  FLfile.createFolder(OUT);
  doc = fl.createDocument();
  var lib = doc.library;
  step("stage 900x620 @ 24fps", function () {
    doc.width = 900; doc.height = 620; doc.frameRate = 24; doc.backgroundColor = "#FFFFFF";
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
    probe(c[0], 60 + (i % 8) * 110, 50 + Math.floor(i / 8) * 85, c[1], c[2], c[3], c[4], c[5], c[6], c[7]);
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
  step("reopen saved FLA, export SWF from it", function () {
    fl.closeDocument(doc, false);
    doc = fl.openDocument(OUT + NAME + ".fla");
    tl = doc.getTimeline();
    doc.exportSWF(OUT + "flash8.swf", true);
    return "swf=" + FLfile.exists(OUT + "flash8.swf");
  });
} catch (e) { FAILS.push("top: " + e); log("ERROR: " + e); }
log("FAILED STEPS: " + FAILS.length);
for (var i = 0; i < FAILS.length; i++) log("  - " + FAILS[i]);
try { if (doc) fl.closeDocument(doc, false); } catch (e) { log("close: " + e); }
log("DONE");
fl.quit(false);
