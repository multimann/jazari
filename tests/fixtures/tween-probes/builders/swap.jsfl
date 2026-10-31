// Tween probe: swap (run with tests/fixtures/tween-probes/builders/build.ps1)
// Which keyframe pairs does a classic motion tween interpolate, and what does
// the end keyframe become?  One case per layer (s01 at the bottom): a
// keyframe at frame 1 and one at frame 11, everything moved 250 px right at
// frame 11, a classic tween on frame 1 (set through frame.tweenType, so that
// Flash does not wrap the elements into a "Tween N" symbol, except s08 and
// s10, which use createMotionTween like the Insert menu); 16 frames.
//
//   s01  graphic W1 -> graphic W2, both holding the 10-frame clip Tick at (0, 0)
//   s02  graphic GA -> graphic GB, alpha 100 -> 30
//   s03  movie clip MA -> movie clip MB, ease -100
//   s04  [MA, MA] -> [MA, MA]
//   s05  [MA] -> [MA, MB]
//   s06  [MA, MB] -> [MB]
//   s07  MA -> the same instance broken apart into a raw shape
//   s08  a raw rectangle, createMotionTween (the IDE's own "Tween N" symbols)
//   s09  MA -> a blank keyframe
//   s10  a group of two rectangles, createMotionTween
var NAME = "swap";
var OUT = JZ_OUT;
var LOG = JZ_LOG;
var FRAMES = 16;
var K2 = 10;
var DX = 250;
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
// Places `item` on `layer` at `frame` (J10: retried); returns the new instance.
function place(layer, frame, item, x, y) {
  var t = doc.getTimeline(), L = useLayer(layer);
  t.currentFrame = frame;
  var before = t.layers[L].frames[frame].elements.length, e, tries = 0;
  do {
    tries++; useLayer(layer); t.currentFrame = frame;
    if (tries < 4) doc.addItem({x: x, y: y}, findItem(item));
    else doc.library.addItemToDocument({x: x, y: y}, item);
    e = t.layers[L].frames[frame].elements;
  } while (e.length == before && tries < 4);
  if (tries > 1) log("     (" + item + " needed " + tries + " placement attempt(s))");
  if (e.length == before) throw new Error("could not place " + item + " on " + layer);
  doc.selectNone();
  return e[e.length - 1];
}
function els(layer, frame) { var t = doc.getTimeline(); return t.layers[layerIndex(t, layer)].frames[frame].elements; }
function select(layer, frame, list) {
  var t = doc.getTimeline();
  useLayer(layer); t.currentFrame = frame;
  doc.selectNone(); doc.selection = list;
}
function key(layer, frame) { var t = doc.getTimeline(); useLayer(layer); t.insertKeyframe(frame); }
function blankKey(layer, frame) { var t = doc.getTimeline(); useLayer(layer); t.insertBlankKeyframe(frame); }
// Lock every layer but `layer`, so that selectAll() takes only its content.
function only(layer) {
  var t = doc.getTimeline(), L = layerIndex(t, layer);
  for (var i = 0; i < t.layers.length; i++) t.layers[i].locked = (i != L);
}
function unlockAll() {
  var t = doc.getTimeline();
  for (var i = 0; i < t.layers.length; i++) t.layers[i].locked = false;
}
// Moves everything of the keyframe by dx (raw shapes too).
function moveAll(layer, frame, dx) {
  var t = doc.getTimeline();
  only(layer); useLayer(layer); t.currentFrame = frame;
  doc.selectNone(); doc.selectAll();
  if (doc.selection.length) doc.moveSelectionBy({x: dx, y: 0});
  doc.selectNone(); unlockAll();
}
function del(layer, frame, index) {
  var e = els(layer, frame)[index];
  select(layer, frame, [e]); doc.deleteSelection(); doc.selectNone();
}
// A classic tween on keyframe `start` without the IDE's conversion.
function setTween(layer, start, props) {
  var t = doc.getTimeline(), L = useLayer(layer), f = t.layers[L].frames[start];
  f.tweenType = "motion";
  f.motionTweenRotate = "auto"; f.motionTweenRotateTimes = 0; f.motionTweenScale = true;
  f.motionTweenSnap = true; f.tweenEasing = 0;
  for (var k in props) f[k] = props[k];
  return "tween@" + start + " " + f.tweenType + " ease=" + f.tweenEasing;
}
function menuTween(layer, start, end) {
  var t = doc.getTimeline(), L = useLayer(layer);
  t.createMotionTween(start, end);
  return "createMotionTween " + start + "-" + end + " " + t.layers[L].frames[start].tweenType;
}
function describe(layer) {
  var t = doc.getTimeline(), L = layerIndex(t, layer), fr = t.layers[L].frames, s = [];
  for (var k = 0; k < fr.length; k++) {
    if (fr[k].startFrame != k) continue;
    var e = fr[k].elements, parts = [];
    for (var i = 0; i < e.length; i++) {
      var x = e[i];
      if (x.elementType == "instance") parts.push(x.libraryItem.name + ":" + x.symbolType + "@" + Math.round(x.matrix.tx) + "," + Math.round(x.matrix.ty) + (x.colorAlphaPercent != 100 ? " a" + x.colorAlphaPercent : ""));
      else parts.push(x.elementType + (x.isGroup ? "(group)" : "") + "@" + Math.round(x.left) + "," + Math.round(x.top));
    }
    s.push("k" + k + (fr[k].tweenType != "none" ? "(" + fr[k].tweenType + " ease=" + fr[k].tweenEasing + ")" : "") + "[" + parts.join(", ") + "]");
  }
  return s.join(" ");
}
function rect(layer, frame, color, l, t2, r, b) {
  var t = doc.getTimeline();
  useLayer(layer); t.currentFrame = frame;
  noStroke(); solidFill(color);
  doc.addNewRectangle({left: l, top: t2, right: r, bottom: b}, 0, false, true);
  doc.selectNone();
}

var Y = 20, ROWH = 36;
var CASES = [
  ["s01_g_swap_inner", function (L, y) {
    place(L, 0, "W1", 40, y);
    key(L, K2); moveAll(L, K2, DX); els(L, K2)[0].libraryItem = findItem("W2");
    return setTween(L, 0, {});
  }],
  ["s02_g_swap_alpha", function (L, y) {
    place(L, 0, "GA", 40, y);
    key(L, K2); moveAll(L, K2, DX);
    var e = els(L, K2)[0]; e.libraryItem = findItem("GB");
    select(L, K2, [e]); doc.setInstanceAlpha(30); doc.selectNone();
    return setTween(L, 0, {});
  }],
  ["s03_mc_swap_ease", function (L, y) {
    place(L, 0, "MA", 40, y);
    key(L, K2); moveAll(L, K2, DX); els(L, K2)[0].libraryItem = findItem("MB");
    return setTween(L, 0, {tweenEasing: -100});
  }],
  ["s04_two_two", function (L, y) {
    place(L, 0, "MA", 40, y); place(L, 0, "MA", 90, y);
    key(L, K2); moveAll(L, K2, DX);
    return setTween(L, 0, {});
  }],
  ["s05_one_two", function (L, y) {
    place(L, 0, "MA", 40, y);
    key(L, K2); moveAll(L, K2, DX); place(L, K2, "MB", 400, y);
    return setTween(L, 0, {});
  }],
  ["s06_two_one", function (L, y) {
    place(L, 0, "MA", 40, y); place(L, 0, "MB", 90, y);
    key(L, K2); del(L, K2, 0); moveAll(L, K2, DX);
    return setTween(L, 0, {});
  }],
  ["s07_to_shape", function (L, y) {
    place(L, 0, "MA", 40, y);
    key(L, K2); moveAll(L, K2, DX);
    select(L, K2, [els(L, K2)[0]]); doc.breakApart(); doc.selectNone();
    return setTween(L, 0, {});
  }],
  ["s08_auto_shape", function (L, y) {
    rect(L, 0, "#2E8B57", 30, y - 8, 70, y + 8);
    key(L, K2); moveAll(L, K2, DX);
    return menuTween(L, 0, K2 - 1);
  }],
  ["s09_to_blank", function (L, y) {
    place(L, 0, "MA", 40, y);
    blankKey(L, K2);
    return setTween(L, 0, {});
  }],
  ["s10_group", function (L, y) {
    rect(L, 0, "#8B4513", 30, y - 8, 50, y + 8);
    rect(L, 0, "#DAA520", 52, y - 8, 72, y + 8);
    only(L); useLayer(L); doc.getTimeline().currentFrame = 0;
    doc.selectNone(); doc.selectAll(); doc.group(); doc.selectNone(); unlockAll();
    key(L, K2); moveAll(L, K2, DX);
    return menuTween(L, 0, K2 - 1);
  }]
];

var doc = null, tl = null;
try {
  FLfile.createFolder(OUT);
  doc = fl.createDocument();
  var lib = doc.library;
  step("stage 550x400 @ 12fps", function () {
    doc.width = 550; doc.height = 400; doc.frameRate = 12; doc.backgroundColor = "#FFFFFF";
    fl.objectDrawingMode = false;
    return doc.width + "x" + doc.height + " @" + doc.frameRate;
  });
  // ---------------------------------------------------------------- library
  step("symbol Tick (movie clip): 10 keyframes, bar width 4*(n+1) px", function () {
    lib.addNewItem("movie clip", "Tick");
    lib.editItem("Tick");
    var t = doc.getTimeline();
    noStroke();
    for (var i = 0; i < 10; i++) {
      if (i > 0) t.insertBlankKeyframe(i);
      t.currentFrame = i;
      solidFill(i % 2 ? "#4363D8" : "#E6194B");
      doc.addNewRectangle({left: -20, top: -6, right: -20 + 4 * (i + 1), bottom: 6}, 0, false, true);
    }
    var s = "frameCount=" + t.frameCount;
    doc.exitEditMode();
    return s;
  });
  var SHAPES = [["GA", "graphic", "#3CB44B", 24], ["GB", "graphic", "#F58231", 12],
                ["MA", "movie clip", "#911EB4", 20], ["MB", "movie clip", "#46A0A0", 10]];
  for (var si = 0; si < SHAPES.length; si++) (function (d) {
    step("symbol " + d[0] + " (" + d[1] + "): rect " + (2 * d[3]) + " x 16, centred", function () {
      lib.addNewItem(d[1], d[0]);
      lib.editItem(d[0]);
      noStroke(); solidFill(d[2]);
      doc.addNewRectangle({left: -d[3], top: -8, right: d[3], bottom: 8}, 0, false, true);
      doc.exitEditMode();
    });
  })(SHAPES[si]);
  var WRAPS = ["W1", "W2"];
  for (var wi = 0; wi < WRAPS.length; wi++) (function (w) {
    step("symbol " + w + " (graphic): Tick at (0, 0)", function () {
      lib.addNewItem("graphic", w);
      lib.editItem(w);
      var t = doc.getTimeline(), tries = 0;
      do { tries++; doc.addItem({x: 0, y: 0}, findItem("Tick")); } while (t.layers[0].frames[0].elements.length == 0 && tries < 4);
      var e = t.layers[0].frames[0].elements;
      var s = "elements=" + e.length + (e.length ? " at " + e[0].matrix.tx + "," + e[0].matrix.ty : "");
      doc.exitEditMode();
      return s;
    });
  })(WRAPS[wi]);
  tl = doc.getTimeline();
  tl.layers[0].name = "base";
  // ---------------------------------------------------------------- cases
  for (var ci = 0; ci < CASES.length; ci++) (function (c, y) {
    step("layer " + c[0], function () {
      newLayer(c[0]);
      var r = c[1](c[0], y);
      return r + " | " + describe(c[0]);
    });
  })(CASES[ci], Y + ROWH * ci);
  step("extend every layer to " + FRAMES + " frames", function () {
    var s = [];
    for (var i = 0; i < tl.layers.length; i++) {
      var n = tl.layers[i].frameCount;
      if (n < FRAMES) { useLayer(tl.layers[i].name); tl.insertFrames(FRAMES - n, false, n); }
      s.push(tl.layers[i].name + "=" + tl.layers[i].frameCount);
    }
    return s.join(" ");
  });
  step("library", function () {
    var s = [];
    for (var i = 0; i < lib.items.length; i++) s.push(lib.items[i].name + ":" + lib.items[i].itemType);
    return s.join(", ");
  });
  step("save FLA", function () { return fl.saveDocument(doc, OUT + NAME + ".fla"); });
  step("reopen saved FLA, export SWF from it", function () {
    fl.closeDocument(doc, false);
    doc = fl.openDocument(OUT + NAME + ".fla");
    tl = doc.getTimeline();
    var s = "";
    for (var i = 0; i < CASES.length; i++) s += "\n     " + describe(CASES[i][0]);
    doc.exportSWF(OUT + "flash8.swf", true);
    return doc.name + " -> " + FLfile.exists(OUT + "flash8.swf") + s;
  });
} catch (e) { FAILS.push("top: " + e); log("ERROR: " + e); }
log("FAILED STEPS: " + FAILS.length);
for (var i = 0; i < FAILS.length; i++) log("  - " + FAILS[i]);
try { if (doc) fl.closeDocument(doc, false); } catch (e) { log("close: " + e); }
log("DONE");
fl.quit(false);
