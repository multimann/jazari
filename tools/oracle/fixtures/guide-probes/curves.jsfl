// Guide probe: curves (run with tools/oracle/fixtures/guide-probes/build.ps1 -Names curves)
// How the tween moves along curved guides: single quadratics of several
// shapes (symmetric, shallow, control near either end, almost straight, a
// hairpin), a cubic (Flash splits it into quadratics), an S of two
// quadratics, a quadratic drawn the other way, the same tweened backwards,
// a line followed by a quadratic, and keyframes off the curve. One Dot per
// 200x150 cell, frames 0-40 (helpers: _helpers.jsfl).
var NAME = "curves";
// Helpers shared by the guide probe builders (make-builders.py copies this
// file into each NAME.jsfl after its header).
var OUT = JZ_OUT;
var LOG = JZ_LOG;
var FRAMES = 41;
var LAST = FRAMES - 1;
var FAILS = [];
var T0 = (new Date()).getTime();
FLfile.write(LOG, "");
function log(m) { FLfile.write(LOG, m + "\n", "append"); }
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
    trail("placement attempt " + tries);
    if (tries < 4) doc.addItem({x: x, y: y}, findItem(item)); else doc.library.addItemToDocument({x: x, y: y}, item);
    els = t.layers[L].frames[F].elements;
  } while (els.length == before && tries < 4);
  if (els.length == before) throw new Error("could not place " + item + " on " + layer);
  var el = els[els.length - 1];
  if (tries > 1) trail(item + " needed " + tries + " placement attempts");
  if (Math.abs(el.matrix.tx - x) > 1000 || Math.abs(el.matrix.ty - y) > 1000) {
    // Seen once: the first placement of a session landed millions of pixels away.
    trail("placed far away (" + el.matrix.tx + ", " + el.matrix.ty + "): moved back");
    doc.selectNone(); doc.selection = [el];
    doc.moveSelectionBy({x: x - el.matrix.tx, y: y - el.matrix.ty});
    el = t.layers[L].frames[F].elements[t.layers[L].frames[F].elements.length - 1];
  }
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
// Draws on the current layer and frame. segs: ["M",x,y] starts a stroke,
// ["L",x,y] a line, ["Q",cx,cy,x,y] a quadratic, ["C",c1x,c1y,c2x,c2y,x,y] a
// cubic (Flash splits it into quadratics), ["O",l,t,r,b] an oval.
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
    } else if (s[0] == "C") {
      p.addCubicCurve(cx, cy, s[1], s[2], s[3], s[4], s[5], s[6]); cx = s[5]; cy = s[6];
    } else if (s[0] == "O") {
      if (p) { p.makeShape(true, false); p = null; }
      doc.addNewOval({left: s[1], top: s[2], right: s[3], bottom: s[4]}, true, false);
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
  return "tween " + start + "-" + endKey + " snap=" + f.motionTweenSnap + " orient=" + f.motionTweenOrientToPath +
         " easing=" + f.tweenEasing + " rotate=" + f.motionTweenRotate + "x" + f.motionTweenRotateTimes + " scale=" + f.motionTweenScale;
}
function addGuide(layer) {
  var t = doc.getTimeline();
  useLayer(layer);
  t.addMotionGuide();
  var L = layerIndex(t, layer), p = t.layers[L].parentLayer;
  if (!p || p.layerType != "guide") throw new Error("addMotionGuide gave no guide for " + layer);
  return p.name;
}
// Moves the selected instance so that the centre of its bounds is at (x, y).
function centreAt(el, x, y) {
  doc.moveSelectionBy({x: x - (el.left + el.width / 2), y: y - (el.top + el.height / 2)});
}
// One guided case. o: {item, p0:[x,y], p1:[x,y], segs, props, start(el), end(el)}.
// p0 and p1 are where the centre of the instance's bounds goes (the
// transformation point of an unrotated instance).
function gcase(name, o) {
  return step("case " + name, function () {
    trail("layer"); newLayer(name);
    trail("place"); var el = place(name, o.item || "Dot", o.p0[0], o.p0[1], name);
    centreAt(el, o.p0[0], o.p0[1]);
    el = sel(name, 0);
    if (o.start) { o.start(el); el = sel(name, 0); }
    trail("guide"); var g = addGuide(name);
    trail("path"); var e = drawOn(g, 0, o.segs);
    var s = desc(sel(name, 0));
    trail("end keyframe"); key(name, LAST);
    el = sel(name, LAST);
    if (o.end) { o.end(el); el = sel(name, LAST); }
    centreAt(el, o.p1[0], o.p1[1]);
    s += " -> " + desc(sel(name, LAST));
    trail("tween"); var tw = tween(name, 0, LAST, o.props || {});
    // Lock both layers: placing on a stage full of unlocked guides hung
    // Flash 8 inside addItem (MANIFEST).
    var t = doc.getTimeline();
    doc.selectNone();
    t.layers[layerIndex(t, name)].locked = true;
    t.layers[layerIndex(t, g)].locked = true;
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
var doc = null, tl = null;
function setup(w, h) {
  FLfile.createFolder(OUT);
  doc = fl.createDocument();
  step("stage " + w + "x" + h + " @ 24fps", function () {
    doc.width = w; doc.height = h; doc.frameRate = 24; doc.backgroundColor = "#FFFFFF";
    fl.objectDrawingMode = false;
    return doc.width + "x" + doc.height;
  });
  step("symbol Dot (movie clip): circle r=6 with a nose inside, centred", function () {
    doc.library.addNewItem("movie clip", "Dot");
    doc.library.editItem("Dot");
    noStroke();
    solidFill("#CC3333"); doc.addNewOval({left: -6, top: -6, right: 6, bottom: 6}, false, true);
    solidFill("#000000"); doc.addNewRectangle({left: 0, top: -1.5, right: 5, bottom: 1.5}, 0, false, true);
    doc.exitEditMode();
  });
  step("symbol Corner (movie clip): registration point at the top-left corner", function () {
    doc.library.addNewItem("movie clip", "Corner");
    doc.library.editItem("Corner");
    noStroke();
    solidFill("#33AA66"); doc.addNewRectangle({left: 0, top: 0, right: 24, bottom: 10}, 0, false, true);
    solidFill("#FF0000"); doc.addNewRectangle({left: 19, top: 2, right: 24, bottom: 8}, 0, false, true);
    doc.exitEditMode();
  });
  tl = doc.getTimeline();
  tl.layers[0].name = "base";
  // The first placement of a session is the one that misbehaves (J10, and
  // once millions of pixels away): make it on a scratch layer and delete it.
  step("warm-up placement on a scratch layer", function () {
    newLayer("_warmup");
    var el = place("_warmup", "Dot", 10, 10);
    var r = desc(el);
    var L = layerIndex(tl, "_warmup");
    doc.selectNone(); tl.setSelectedLayers(L, true); tl.currentLayer = L;
    tl.deleteLayer(L);
    return r + "; layers now " + tl.layers.length;
  });
}
function finish() {
  step("unlock every layer", function () { doc.selectNone(); for (var i = 0; i < tl.layers.length; i++) tl.layers[i].locked = false; });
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
}
function done() {
  log("FAILED STEPS: " + FAILS.length);
  for (var i = 0; i < FAILS.length; i++) log("  - " + FAILS[i]);
  try { if (doc) fl.closeDocument(doc, false); } catch (e) { log("close: " + e); }
  log("DONE");
  fl.quit(false);
}
try {
  setup(800, 450);
  gcase("q_sym", {p0: [20, 130], p1: [180, 130], segs: [["M", 20, 130], ["Q", 100, 10, 180, 130]], props: {}});
  gcase("q_shallow", {p0: [220, 100], p1: [380, 100], segs: [["M", 220, 100], ["Q", 300, 60, 380, 100]], props: {}});
  gcase("q_left", {p0: [420, 130], p1: [580, 130], segs: [["M", 420, 130], ["Q", 425, 20, 580, 130]], props: {}});
  gcase("q_right", {p0: [620, 130], p1: [780, 130], segs: [["M", 620, 130], ["Q", 775, 20, 780, 130]], props: {}});
  gcase("q_flat", {p0: [20, 225], p1: [180, 225], segs: [["M", 20, 225], ["Q", 60, 220, 180, 225]], props: {}});
  gcase("q_hairpin", {p0: [220, 290], p1: [245, 290], segs: [["M", 220, 290], ["Q", 300, 150, 245, 290]], props: {}});
  gcase("cubic", {p0: [420, 280], p1: [580, 280], segs: [["M", 420, 280], ["C", 460, 170, 540, 170, 580, 280]], props: {}});
  gcase("s_curve", {p0: [620, 270], p1: [785, 180], segs: [["M", 620, 270], ["Q", 650, 170, 690, 220], ["Q", 750, 290, 785, 180]], props: {}});
  gcase("q_left_drawn_rev", {p0: [20, 430], p1: [180, 430], segs: [["M", 180, 430], ["Q", 25, 320, 20, 430]], props: {}});
  gcase("q_left_back", {p0: [380, 430], p1: [220, 430], segs: [["M", 220, 430], ["Q", 225, 320, 380, 430]], props: {}});
  gcase("line_then_q", {p0: [420, 430], p1: [580, 430], segs: [["M", 420, 430], ["L", 460, 430], ["Q", 520, 320, 580, 430]], props: {}});
  gcase("q_left_off", {p0: [620, 436], p1: [780, 424], segs: [["M", 620, 430], ["Q", 625, 320, 780, 430]], props: {}});
  finish();
} catch (e) { FAILS.push("top: " + e); log("ERROR: " + e); }
done();
