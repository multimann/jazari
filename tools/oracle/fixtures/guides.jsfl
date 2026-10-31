// Fixture builder: guides (run with tools/oracle/build-all.ps1 -Names guides)
// Classic motion tweens that follow motion guide paths. Each case is one
// guided layer in a 160x120 cell of a 640x480 stage; the guide paths are
// drawn with the Path API (exact lines and quadratic curves, addNewOval for
// the circle). Every tween runs over frames 0-40 unless noted. No path is
// mirror-symmetric: Flash 8 hangs in createMotionTween on a two-segment
// guide mirrored about its middle with the keyframes at both ends (MANIFEST).
// A script on every frame traces x, y, rotation and x scale of each guided
// instance, so the trace holds the positions Flash Player 8 shows.
var NAME = "guides";
var OUT = JZ_OUT;
var LOG = JZ_LOG;
var FRAMES = 41;
var LAST = FRAMES - 1;
var CELL_W = 160, CELL_H = 120;
var FAILS = [];
FLfile.write(LOG, "");
function log(m) { FLfile.write(LOG, m + "\n", "append"); }
var T0 = (new Date()).getTime();
function step(label, fn) {
  try { var r = fn(); log("OK   [" + Math.round(((new Date()).getTime() - T0) / 1000) + "s] " + label + (r === undefined ? "" : " -> " + r)); return true; }
  catch (e) { FAILS.push(label + ": " + e); log("FAIL " + label + ": " + e); return false; }
}
// Progress marks inside a step (they show where Flash stopped if it hangs).
function trail(m) { log("     .. " + m); }
function solidFill(color) { var f = doc.getCustomFill(); f.style = "solid"; f.color = color; doc.setCustomFill(f); }
function noFill() { var f = doc.getCustomFill(); f.style = "noFill"; doc.setCustomFill(f); }
function noStroke() { var s = doc.getCustomStroke(); s.style = "noStroke"; doc.setCustomStroke(s); }
// Guide strokes are never published, so the stroke stub (J2) is enough.
function guideStroke() { var s = doc.getCustomStroke(); s.style = "solid"; s.color = "#00AA00"; s.thickness = 1; doc.setCustomStroke(s); }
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
  t.currentFrame = 0;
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
  doc.selectNone(); doc.selection = [el];
  return el;
}
function layersDesc(t) {
  var s = [];
  for (var i = 0; i < t.layers.length; i++) {
    var ly = t.layers[i], p = "-";
    try { p = ly.parentLayer ? ly.parentLayer.name : "-"; } catch (e) { p = "ERR"; }
    s.push(i + ":" + ly.name + "/" + ly.layerType + "/parent=" + p + "/frames=" + ly.frameCount);
  }
  return s.join(" ");
}
function desc(el) {
  var m = el.matrix;
  return "m=(" + m.a + "," + m.b + "," + m.c + "," + m.d + "," + m.tx + "," + m.ty + ") bounds=(" +
         el.left + "," + el.top + "," + el.width + "x" + el.height + ")";
}
function edgesDesc(layerName, frame) {
  var t = doc.getTimeline(), L = layerIndex(t, layerName);
  var els = t.layers[L].frames[frame].elements, s = [];
  for (var i = 0; i < els.length; i++) {
    var e = els[i];
    if (e.elementType != "shape") { s.push(e.elementType); continue; }
    var ed = e.edges;
    for (var k = 0; k < ed.length; k++) {
      var c0 = ed[k].getControl(0), c1 = ed[k].getControl(1), c2 = ed[k].getControl(2);
      s.push((ed[k].isLine ? "L" : "Q") + "(" + c0.x + "," + c0.y + ")(" + c1.x + "," + c1.y + ")(" + c2.x + "," + c2.y + ")");
    }
  }
  return s.join(" ");
}
// Draws a path on the current layer and frame. segs: [["M",x,y], ["L",x,y],
// ["Q",cx,cy,x,y], ...]; each "M" starts a new stroke.
function drawPath(segs) {
  guideStroke(); noFill();
  var p = null, cx = 0, cy = 0;
  for (var i = 0; i < segs.length; i++) {
    var s = segs[i];
    if (s[0] == "M") {
      if (p) p.makeShape(true, false);
      p = fl.drawingLayer.newPath(); p.addPoint(s[1], s[2]); cx = s[1]; cy = s[2];
    } else if (s[0] == "L") {
      p.addPoint(s[1], s[2]); cx = s[1]; cy = s[2];
    } else if (s[0] == "Q") {
      p.addCurve(cx, cy, s[1], s[2], s[3], s[4]); cx = s[3]; cy = s[4];
    }
  }
  if (p) p.makeShape(true, false);
}
function drawOn(layerName, frame, segs) {
  var t = doc.getTimeline();
  useLayer(layerName); t.currentFrame = frame;
  drawPath(segs);
  useLayer(layerName);
  return edgesDesc(layerName, frame);
}
function sel(layer, frame) {
  var t = doc.getTimeline(), L = useLayer(layer);
  t.currentFrame = frame;
  var el = t.layers[L].frames[frame].elements[0];
  doc.selectNone(); doc.selection = [el];
  return el;
}
function key(layer, frame) { useLayer(layer); doc.getTimeline().insertKeyframe(frame); }
function tween(layer, start, endKey, props) {
  var t = doc.getTimeline(), L = useLayer(layer);
  t.createMotionTween(start, endKey - 1);
  var f = t.layers[L].frames[start];
  f.motionTweenRotate = "auto"; f.motionTweenRotateTimes = 0; f.motionTweenScale = true; f.tweenEasing = 0;
  f.motionTweenSnap = true; f.motionTweenOrientToPath = false; f.motionTweenSync = false;
  for (var k in props) f[k] = props[k];
  return "tween " + start + "-" + endKey + " type=" + f.tweenType + " snap=" + f.motionTweenSnap + " orient=" +
         f.motionTweenOrientToPath + " easing=" + f.tweenEasing + " rotate=" + f.motionTweenRotate + " scale=" + f.motionTweenScale;
}
// The guide layer that addMotionGuide put above `layer`.
function addGuide(layer) {
  var t = doc.getTimeline();
  useLayer(layer);
  t.addMotionGuide();
  var L = layerIndex(t, layer), p = t.layers[L].parentLayer;
  if (!p || p.layerType != "guide") throw new Error("addMotionGuide gave no guide for " + layer);
  return p.name;
}
// A second guided layer under the same guide, directly below `above`.
function addGuided(name, above, guide) {
  var t = doc.getTimeline();
  useLayer(above);
  t.addNewLayer(name, "guided", false);
  var L = layerIndex(t, name);
  if (!t.layers[L].parentLayer || t.layers[L].parentLayer.name != guide) {
    t.layers[L].layerType = "guided";
    t.layers[L].parentLayer = t.layers[layerIndex(t, guide)];
  }
  t.currentFrame = 0;
  return useLayer(name);
}
// One guided case: a Dot at (x0, y0) on frame 0, start(el) and end(el)
// shape the keyframes, the end keyframe is moved by (dx, dy).
function guided(name, item, x0, y0, segs, dx, dy, props, start, end) {
  return step("case " + name, function () {
    trail("layer"); newLayer(name);
    trail("place"); var el = place(name, item, x0, y0, name);
    if (start) { doc.selectNone(); doc.selection = [el]; start(el); }
    trail("guide"); var g = addGuide(name);
    trail("path"); var e = drawOn(g, 0, segs);
    var s = desc(sel(name, 0));
    trail("end keyframe"); key(name, LAST);
    sel(name, LAST);
    doc.moveSelectionBy({x: dx, y: dy});
    if (end) end(sel(name, LAST));
    s += " -> " + desc(sel(name, LAST));
    trail("tween"); var tw = tween(name, 0, LAST, props || {});
    return g + ": " + e + " | " + s + " | " + tw;
  });
}
function extendAll(t) {
  var s = [];
  for (var i = 0; i < t.layers.length; i++) {
    var n = t.layers[i].frameCount;
    if (n > 0 && n < FRAMES) { doc.selectNone(); t.setSelectedLayers(i, true); t.currentLayer = i; t.insertFrames(FRAMES - n, false, n); }
    s.push(t.layers[i].name + "=" + t.layers[i].frameCount);
  }
  return s.join(" ");
}
function cell(c, r) { return {x: c * CELL_W, y: r * CELL_H}; }

var TRACED = ["line", "line_rtl", "quad", "poly", "circle", "snap_off", "snap_on", "orient",
              "ease_in", "ease_out", "two_a", "two_b", "chg_a", "chg_b", "combo", "combo_orient",
              "nested_mc.dot", "corner"];
var DUMP_AS =
  'var guided = ["' + TRACED.join('", "') + '"];\n' +
  'function r2(v) { return Math.round(v * 100) / 100; }\n' +
  'function dump() {\n' +
  '  for (var i = 0; i < guided.length; i++) {\n' +
  '    var m = eval(guided[i]);\n' +
  '    trace(_currentframe + " " + guided[i] + " " + m._x + " " + m._y + " " + r2(m._rotation) + " " + r2(m._xscale));\n' +
  '  }\n' +
  '}\n' +
  'dump();';

var doc = null, tl = null;
try {
  FLfile.createFolder(OUT);
  doc = fl.createDocument();
  var lib = doc.library;
  step("stage 640x480 @ 24fps", function () {
    doc.width = 640; doc.height = 480; doc.frameRate = 24; doc.backgroundColor = "#FFFFFF";
    fl.objectDrawingMode = false;
    return doc.width + "x" + doc.height;
  });
  step("symbol Dot (movie clip): circle r=8 with a nose, centred", function () {
    lib.addNewItem("movie clip", "Dot");
    lib.editItem("Dot");
    noStroke();
    solidFill("#CC3333"); doc.addNewOval({left: -8, top: -8, right: 8, bottom: 8}, false, true);
    solidFill("#000000"); doc.addNewRectangle({left: 0, top: -2, right: 7, bottom: 2}, 0, false, true);
    doc.exitEditMode();
  });
  step("symbol Corner (movie clip): registration point at the top-left corner", function () {
    lib.addNewItem("movie clip", "Corner");
    lib.editItem("Corner");
    noStroke();
    solidFill("#33AA66"); doc.addNewRectangle({left: 0, top: 0, right: 30, bottom: 12}, 0, false, true);
    solidFill("#FF0000"); doc.addNewRectangle({left: 24, top: 3, right: 30, bottom: 9}, 0, false, true);
    doc.exitEditMode();
  });
  step("symbol Mover (movie clip): a guided Dot tween 0-40 inside", function () {
    lib.addNewItem("movie clip", "Mover");
    lib.editItem("Mover");
    var t = doc.getTimeline();
    t.layers[0].name = "dot";
    var el = place("dot", "Dot", 0, 40, "dot");
    var g = addGuide("dot");
    var e = drawOn(g, 0, [["M", 0, 40], ["Q", 60, -40, 120, 40]]);
    key("dot", LAST);
    sel("dot", LAST);
    doc.moveSelectionBy({x: 120, y: 0});
    var s = tween("dot", 0, LAST, {});
    s += " | " + extendAll(t) + " | " + layersDesc(t);
    doc.exitEditMode();
    return e + " | " + s;
  });
  tl = doc.getTimeline();
  tl.layers[0].name = "base";
  var c;
  // Row 0
  c = cell(0, 0);
  guided("line", "Dot", c.x + 20, c.y + 60, [["M", c.x + 20, c.y + 60], ["L", c.x + 140, c.y + 60]], 120, 0);
  c = cell(1, 0);
  guided("line_rtl", "Dot", c.x + 20, c.y + 60, [["M", c.x + 140, c.y + 60], ["L", c.x + 20, c.y + 60]], 120, 0);
  c = cell(2, 0);
  guided("quad", "Dot", c.x + 20, c.y + 100, [["M", c.x + 20, c.y + 100], ["Q", c.x + 30, c.y + 10, c.x + 140, c.y + 100]], 120, 0);
  c = cell(3, 0);
  guided("poly", "Dot", c.x + 15, c.y + 100,
         [["M", c.x + 15, c.y + 100], ["L", c.x + 15, c.y + 20], ["L", c.x + 145, c.y + 20], ["L", c.x + 135, c.y + 40], ["L", c.x + 60, c.y + 100]],
         45, 0);
  // Row 1
  c = cell(0, 1);
  step("case circle", function () {
    newLayer("circle");
    var el = place("circle", "Dot", c.x + 80, c.y + 10, "circle");
    var g = addGuide("circle");
    useLayer(g); tl.currentFrame = 0;
    guideStroke(); noFill();
    doc.addNewOval({left: c.x + 30, top: c.y + 10, right: c.x + 130, bottom: c.y + 110}, true, false);
    var e = edgesDesc(g, 0);
    var s = desc(sel("circle", 0));
    key("circle", LAST);
    sel("circle", LAST);
    doc.moveSelectionBy({x: 50, y: 50});
    s += " -> " + desc(sel("circle", LAST));
    return g + ": " + e + " | " + s + " | " + tween("circle", 0, LAST, {});
  });
  var cOff = cell(1, 1);
  guided("snap_off", "Dot", cOff.x + 40, cOff.y + 75, [["M", cOff.x + 20, cOff.y + 60], ["L", cOff.x + 140, cOff.y + 60]], 80, -25,
         {motionTweenSnap: false});
  c = cell(2, 1);
  guided("snap_on", "Dot", c.x + 40, c.y + 75, [["M", c.x + 20, c.y + 60], ["L", c.x + 140, c.y + 60]], 80, -25,
         {motionTweenSnap: true});
  c = cell(3, 1);
  guided("orient", "Dot", c.x + 20, c.y + 90,
         [["M", c.x + 20, c.y + 90], ["Q", c.x + 50, c.y + 10, c.x + 80, c.y + 60], ["Q", c.x + 110, c.y + 110, c.x + 140, c.y + 30]],
         120, -60, {motionTweenOrientToPath: true});
  // Row 2
  c = cell(0, 2);
  guided("ease_in", "Dot", c.x + 20, c.y + 100, [["M", c.x + 20, c.y + 100], ["L", c.x + 70, c.y + 20], ["L", c.x + 140, c.y + 100]],
         120, 0, {tweenEasing: -100});
  c = cell(1, 2);
  guided("ease_out", "Dot", c.x + 20, c.y + 100, [["M", c.x + 20, c.y + 100], ["L", c.x + 70, c.y + 20], ["L", c.x + 140, c.y + 100]],
         120, 0, {tweenEasing: 100});
  var cTwo = cell(2, 2);
  guided("two_a", "Dot", cTwo.x + 20, cTwo.y + 100, [["M", cTwo.x + 20, cTwo.y + 100], ["Q", cTwo.x + 70, cTwo.y + 0, cTwo.x + 140, cTwo.y + 100]],
         120, 0);
  step("case two_b: a second guided layer on two_a's guide, tween 10-30 right to left", function () {
    var g = tl.layers[layerIndex(tl, "two_a")].parentLayer.name;
    addGuided("two_b", "two_a", g);
    var el = place("two_b", "Dot", cTwo.x + 140, cTwo.y + 100, "two_b");
    key("two_b", 10);
    key("two_b", 30);
    sel("two_b", 30);
    doc.moveSelectionBy({x: -120, y: 0});
    var s = desc(sel("two_b", 10)) + " -> " + desc(sel("two_b", 30));
    return s + " | " + tween("two_b", 10, 30, {}) + " | " + layersDesc(tl);
  });
  var cChg = cell(3, 2);
  step("case chg_a: the guide changes at frame 20; tweens 0-20 and 20-40", function () {
    newLayer("chg_a");
    var el = place("chg_a", "Dot", cChg.x + 20, cChg.y + 30, "chg_a");
    var g = addGuide("chg_a");
    var e = drawOn(g, 0, [["M", cChg.x + 20, cChg.y + 30], ["L", cChg.x + 140, cChg.y + 30]]);
    useLayer(g); tl.insertBlankKeyframe(20);
    e += " || " + drawOn(g, 20, [["M", cChg.x + 140, cChg.y + 30], ["Q", cChg.x + 80, cChg.y + 120, cChg.x + 20, cChg.y + 90]]);
    key("chg_a", 20);
    sel("chg_a", 20); doc.moveSelectionBy({x: 120, y: 0});
    key("chg_a", LAST);
    sel("chg_a", LAST); doc.moveSelectionBy({x: -120, y: 60});
    var s = desc(sel("chg_a", 0)) + " -> " + desc(sel("chg_a", 20)) + " -> " + desc(sel("chg_a", LAST));
    return g + ": " + e + " | " + s + " | " + tween("chg_a", 0, 20, {}) + " | " + tween("chg_a", 20, LAST, {});
  });
  step("case chg_b: on chg_a's guide, one tween 0-40 across the guide's change", function () {
    var g = tl.layers[layerIndex(tl, "chg_a")].parentLayer.name;
    addGuided("chg_b", "chg_a", g);
    var el = place("chg_b", "Dot", cChg.x + 20, cChg.y + 30, "chg_b");
    key("chg_b", LAST);
    sel("chg_b", LAST); doc.moveSelectionBy({x: 120, y: 0});
    var s = desc(sel("chg_b", 0)) + " -> " + desc(sel("chg_b", LAST));
    return s + " | " + tween("chg_b", 0, LAST, {}) + " | " + layersDesc(tl);
  });
  // Row 3
  c = cell(0, 3);
  guided("combo", "Dot", c.x + 20, c.y + 90, [["M", c.x + 20, c.y + 90], ["Q", c.x + 70, c.y + 10, c.x + 140, c.y + 90]], 120, 0,
         {}, null, function (el) { doc.scaleSelection(2, 2); doc.rotateSelection(90); doc.setInstanceAlpha(30); });
  c = cell(1, 3);
  guided("combo_orient", "Dot", c.x + 20, c.y + 90, [["M", c.x + 20, c.y + 90], ["Q", c.x + 70, c.y + 10, c.x + 140, c.y + 90]], 120, 0,
         {motionTweenOrientToPath: true}, null, function (el) { doc.scaleSelection(1.5, 1.5); doc.rotateSelection(45); });
  c = cell(2, 3);
  step("case nested: a Mover instance (its own guided tween) named nested_mc", function () {
    newLayer("nested");
    var el = place("nested", "Mover", c.x + 80, c.y + 60, "nested_mc");
    return desc(el);
  });
  c = cell(3, 3);
  guided("corner", "Corner", c.x + 20, c.y + 60, [["M", c.x + 20, c.y + 60], ["L", c.x + 140, c.y + 60]], 120, 0);
  step("plain guide layer (guides nothing) with a diagonal path", function () {
    newLayer("plain_guide");
    var L = useLayer("plain_guide");
    tl.layers[L].layerType = "guide";
    var e = drawOn("plain_guide", 0, [["M", 10, 470], ["L", 630, 250]]);
    return tl.layers[L].layerType + " " + e;
  });
  step("actions layer: dump() on every frame, stop() on the last", function () {
    newLayer("actions");
    var L = useLayer("actions");
    for (var k = 1; k <= LAST; k++) if (tl.layers[L].frameCount <= k || tl.layers[L].frames[k].startFrame != k) tl.insertKeyframe(k);
    tl.layers[L].frames[0].actionScript = DUMP_AS;
    for (var f = 1; f < LAST; f++) tl.layers[L].frames[f].actionScript = "dump();";
    tl.layers[L].frames[LAST].actionScript = "dump();\nstop();";
    return tl.layers[L].frameCount + " frames";
  });
  step("extend every layer to " + FRAMES + " frames", function () { return extendAll(tl); });
  step("layers", function () { return layersDesc(tl); });
  step("save FLA", function () { return fl.saveDocument(doc, OUT + NAME + ".fla"); });
  step("reopen saved FLA, read the keyframes back, export SWF from it", function () {
    fl.closeDocument(doc, false);
    doc = fl.openDocument(OUT + NAME + ".fla");
    tl = doc.getTimeline();
    var s = [];
    for (var i = 0; i < tl.layers.length; i++) {
      var ly = tl.layers[i];
      for (var f = 0; f < ly.frameCount; f++) {
        var fr = ly.frames[f];
        if (fr.startFrame != f || fr.elements.length == 0) continue;
        var e = fr.elements[0];
        if (e.elementType == "instance") s.push(ly.name + "@" + f + " " + desc(e));
      }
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
