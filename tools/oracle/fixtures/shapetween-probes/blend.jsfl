// Shape-tween probe: blend (run with tools/oracle/fixtures/shapetween-probes/build.ps1)
// The same six shape pairs twice, each tween from frame 0 to frame 10: the left
// column (x < 275) with shapeTweenBlend "distributive", the right column with
// "angular". Pairs, one row each (rows 64 px apart): square -> 4-point star,
// circle -> star, star -> square, square -> square with a sawtooth bottom,
// house -> square, circle -> square. Polygons are rectangles whose edges are
// split (Edge.splitEdge), whose new vertices are moved (Vertex.setLocation)
// and whose edges are then straightened (Edge.setControl to the midpoint).
// Start and end shapes share the cell; nothing else is on the stage. No scripts.
var NAME = "blend";
var OUT = JZ_OUT;
var LOG = JZ_LOG;
var FRAMES = 12;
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
function at(layer, frame, blank) {
  var t = doc.getTimeline(), L = useLayer(layer);
  if (blank) t.insertBlankKeyframe(frame);
  useLayer(layer);
  t.currentFrame = frame;
  return L;
}
function near(p, x, y) { return Math.abs(p.x - x) < 0.01 && Math.abs(p.y - y) < 0.01; }
function shapeAt(L, F) { return doc.getTimeline().layers[L].frames[F].elements[0]; }
// Split the straight edge running from (x0,y0) to (x1,y1) (either direction) in two.
function split(L, F, x0, y0, x1, y1) {
  var sh = shapeAt(L, F), done = false;
  sh.beginEdit();
  for (var i = 0; i < sh.edges.length && !done; i++) {
    var e = sh.edges[i], c0 = e.getControl(0), c2 = e.getControl(2);
    if ((near(c0, x0, y0) && near(c2, x1, y1)) || (near(c0, x1, y1) && near(c2, x0, y0))) { e.splitEdge(0.5); done = true; }
  }
  sh.endEdit();
  if (!done) throw new Error("no edge (" + x0 + "," + y0 + ")-(" + x1 + "," + y1 + ")");
}
function move(L, F, x, y, nx, ny) {
  var sh = shapeAt(L, F), done = false;
  sh.beginEdit();
  for (var i = 0; i < sh.vertices.length && !done; i++) if (near(sh.vertices[i], x, y)) { sh.vertices[i].setLocation(nx, ny); done = true; }
  sh.endEdit();
  if (!done) throw new Error("no vertex (" + x + "," + y + ")");
}
function straighten(L, F) {
  var sh = shapeAt(L, F), s = [];
  sh.beginEdit();
  for (var i = 0; i < sh.edges.length; i++) {
    var e = sh.edges[i], c0 = e.getControl(0), c2 = e.getControl(2);
    e.setControl(1, (c0.x + c2.x) / 2, (c0.y + c2.y) / 2);
  }
  sh.endEdit();
  sh = shapeAt(L, F);
  for (i = 0; i < sh.edges.length; i++) {
    var c = sh.edges[i].getControl(0);
    s.push("(" + c.x + "," + c.y + ")");
  }
  return sh.edges.length + " edges from " + s.join(" ");
}
// ---- shapes in a 50x50 box with top-left (x, y)
function square(L, F, x, y, color) { solidFill(color); doc.addNewRectangle({left: x, top: y, right: x + 50, bottom: y + 50}, 0, false, true); return "square"; }
function circle(L, F, x, y, color) { solidFill(color); doc.addNewOval({left: x, top: y, right: x + 50, bottom: y + 50}, false, true); return "circle"; }
function star(L, F, x, y, color) {
  square(L, F, x, y, color);
  var r = x + 50, b = y + 50, cx = x + 25, cy = y + 25;
  split(L, F, x, y, r, y); split(L, F, r, y, r, b); split(L, F, r, b, x, b); split(L, F, x, b, x, y);
  move(L, F, cx, y, cx, y + 15); move(L, F, r, cy, r - 15, cy); move(L, F, cx, b, cx, b - 15); move(L, F, x, cy, x + 15, cy);
  return "star " + straighten(L, F);
}
function saw(L, F, x, y, color) {
  square(L, F, x, y, color);
  var r = x + 50, b = y + 50;
  split(L, F, r, b, x, b);
  split(L, F, r, b, x + 25, b); split(L, F, x + 25, b, x, b);
  move(L, F, x + 37.5, b, x + 37.5, b - 15); move(L, F, x + 12.5, b, x + 12.5, b - 15);
  return "saw " + straighten(L, F);
}
function house(L, F, x, y, color) {
  solidFill(color); doc.addNewRectangle({left: x, top: y + 15, right: x + 50, bottom: y + 50}, 0, false, true);
  split(L, F, x, y + 15, x + 50, y + 15);
  move(L, F, x + 25, y + 15, x + 25, y);
  return "house " + straighten(L, F);
}
var PAIRS = [["sq_star", square, star], ["circle_star", circle, star], ["star_sq", star, square],
             ["sq_saw", square, saw], ["house_sq", house, square], ["circle_sq", circle, square]];

var doc = null, tl = null;
try {
  FLfile.createFolder(OUT);
  doc = fl.createDocument();
  tl = doc.getTimeline();
  step("stage 550x400 @ 12fps, white, merge drawing", function () {
    doc.width = 550; doc.height = 400; doc.frameRate = 12; doc.backgroundColor = "#FFFFFF";
    fl.objectDrawingMode = false; noStroke();
    return doc.width + "x" + doc.height;
  });
  // bottom row first, so that the layer list reads top to bottom like the stage
  for (var p = PAIRS.length - 1; p >= 0; p--) {
    var blends = ["angular", "distributive"];
    for (var b = 0; b < 2; b++) {
      (function (pair, row, blend) {
        var name = pair[0] + "_" + (blend == "angular" ? "ang" : "dist");
        step("layer " + name, function () {
          var x = (blend == "angular" ? 300 : 30) + 80, y = 8 + row * 64;
          if (tl.layers.length == 1 && tl.layers[0].name == "Layer 1") tl.layers[0].name = name; else newLayer(name);
          var L = at(name, 0, false);
          var s = pair[1](L, 0, x, y, "#CC6699");
          at(name, 10, true);
          s += " -> " + pair[2](L, 10, x, y, "#6699CC");
          var f = tl.layers[useLayer(name)].frames[0];
          f.tweenType = "shape"; f.shapeTweenBlend = blend;
          f = tl.layers[useLayer(name)].frames[0];
          return s + " | tweenType=" + f.tweenType + " blend=" + f.shapeTweenBlend + " duration=" + f.duration;
        });
      })(PAIRS[p], p, blends[b]);
    }
  }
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
