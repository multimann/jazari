// Tween probe: halfturns (run with tests/fixtures/tween-probes/builders/build.ps1)
// How Flash 8 turns the y axis when the turn and the skew change add up
// past 180 degrees, and which way an exact 180 degree turn goes. Built like
// heldout.jsfl (matrices set raw in 16.16 units), no random numbers:
//   p*:  pure turns of exactly 180 degrees (0 -> 180 auto, CW and CCW;
//        180 -> 0, 10 -> -170, -170 -> 10 and 90 -> -90 auto);
//   ms*: a mirrored start keyframe (x or y axis flipped, some scaled)
//        tweened to the identity or to a turn, auto, CW and CCW;
//   me*: the identity tweened to a mirrored end keyframe;
//   mb:  mirrored at both keyframes, turned by 30 degrees;
//   sa*: skewed keyframes turning 180 + d degrees (d = -8, -2, 0, 2, 8)
//        with a skew change of +12 or -12 degrees, auto;
//   sc*: the same with d = -4 or 4, CW and CCW;
//   kz*: a 20 degree turn with a skew change of +170 or -170 degrees;
//   cs*: CW and CCW tweens whose x axis turns by 0 or 10 degrees while the
//        y axis turns 3 or 5 degrees the other way (once with one turn).
var NAME = "halfturns";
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
  var I = units(0, 1, 1, 0);
  var MX = units(180, 1, 1, -180);
  var MY = units(0, 1, 1, 180);
  CASES.push(["p0_180a", I, units(180, 1, 1, 0), 0, 0, "auto", 0, true]);
  CASES.push(["p0_180cw", I, units(180, 1, 1, 0), 0, 0, "clockwise", 0, true]);
  CASES.push(["p0_180ccw", I, units(180, 1, 1, 0), 0, 0, "counter-clockwise", 0, true]);
  CASES.push(["p180_0a", units(180, 1, 1, 0), I, 0, 0, "auto", 0, true]);
  CASES.push(["p10_m170a", units(10, 1, 1, 0), units(-170, 1, 1, 0), 0, 0, "auto", 0, true]);
  CASES.push(["pm170_10a", units(-170, 1, 1, 0), units(10, 1, 1, 0), 0, 0, "auto", 0, true]);
  CASES.push(["p90_m90a", units(90, 1, 1, 0), units(-90, 1, 1, 0), 0, 0, "auto", 0, true]);
  CASES.push(["msx_a", MX, I, 20, 10, "auto", 0, true]);
  CASES.push(["msx_cw", MX, I, 20, 10, "clockwise", 0, true]);
  CASES.push(["msx_ccw", MX, I, 20, 10, "counter-clockwise", 0, true]);
  CASES.push(["msx_s_a", units(180, 1.3, 0.8, -180), units(40, 1, 1, 0), 20, 10, "auto", 0, true]);
  CASES.push(["msy_a", MY, I, 20, 10, "auto", 0, true]);
  CASES.push(["mex_a", I, MX, 20, 10, "auto", 0, true]);
  CASES.push(["mex_cw", I, MX, 20, 10, "clockwise", 0, true]);
  CASES.push(["mex_ccw", I, MX, 20, 10, "counter-clockwise", 0, true]);
  CASES.push(["mey_a", I, MY, 20, 10, "auto", 0, true]);
  CASES.push(["mb_a", MX, units(210, 1, 1, -180), 20, 10, "auto", 0, true]);
  var ds = [-8, -2, 0, 2, 8], i, j;
  for (i = 0; i < ds.length; i++) {
    for (j = 0; j < 2; j++) {
      var k0 = j ? 6 : -6, k1 = j ? -6 : 6;
      CASES.push(["sa" + i + (j ? "n" : "p"), units(25, 1.1, 0.9, k0), units(205 + ds[i], 0.9, 1.1, k1),
                  10, 5, "auto", 0, true]);
    }
  }
  var dc = [-4, 4], m, rot = ["clockwise", "counter-clockwise"];
  for (i = 0; i < dc.length; i++) {
    for (j = 0; j < 2; j++) {
      for (m = 0; m < 2; m++) {
        var a0 = j ? 6 : -6, a1 = j ? -6 : 6;
        CASES.push(["sc" + i + (j ? "n" : "p") + (m ? "ccw" : "cw"), units(25, 1.1, 0.9, a0),
                    units(205 + dc[i], 0.9, 1.1, a1), 10, 5, rot[m], 0, true]);
      }
    }
  }
  CASES.push(["kzp", units(10, 1, 1, 0), units(30, 1, 1, 170), 10, 5, "auto", 0, true]);
  CASES.push(["kzn", units(10, 1, 1, 0), units(-10, 1, 1, -170), 10, 5, "auto", 0, true]);
  CASES.push(["cs_cw_n", I, units(0, 1, 1, -3), 10, 5, "clockwise", 0, true]);
  CASES.push(["cs_cw_p", I, units(0, 1, 1, 3), 10, 5, "clockwise", 0, true]);
  CASES.push(["cs_ccw_p", I, units(0, 1, 1, 3), 10, 5, "counter-clockwise", 0, true]);
  CASES.push(["cs_ccw_n", I, units(0, 1, 1, -3), 10, 5, "counter-clockwise", 0, true]);
  CASES.push(["cs_cw_x10", I, units(10, 1, 1, -15), 10, 5, "clockwise", 0, true]);
  CASES.push(["cs_cw1_n", I, units(0, 1, 1, -3), 10, 5, "clockwise", 1, true]);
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
