// Fixture builder: continuity  (run with tools/oracle/build-all.ps1)
// When does an element of a keyframe continue the instance of the previous
// keyframe (same depth, a PlaceObject2 move, AS2 state kept) and when is it a
// new instance (RemoveObject2 + PlaceObject2)?  Which depth does each element
// get?  One case per layer (c01 at the bottom), keyframes at frames 1, 6 and
// (some layers) 11; 15 frames, stop() at the end.
//
// Every movie clip symbol traces "born <name> tag=<n>" from its own frame 1,
// so each new instance shows up in the trace.  Root frame 1 gives every named
// instance foo=<name>, _alpha=50 and an onRelease handler; dump() lists the
// root's clips and buttons sorted by depth on frames 1, 5, 6, 7, 11, 12 and 15
// (name, tag, foo, alpha, handler, _currentframe, x).  Absolute depths are
// left out of the trace on purpose (flash8.swf has them): the trace checks
// identity and stacking order, whatever depth numbers a publisher picks.
var NAME = "continuity";
var OUT = JZ_OUT;   // tests/fixtures/NAME/ (from the prelude build-all.ps1 prepends)
var LOG = JZ_LOG;   // target/oracle/logs/NAME.log
var FRAMES = 15;
var K2 = 5, K3 = 10;          // 0-based keyframe frames
var DX = 250;                 // how far copied elements move at K2
var FAILS = [];
FLfile.write(LOG, "");
function log(m) { FLfile.write(LOG, m + "\n", "append"); }
function step(label, fn) {
  try { var r = fn(); log("OK   " + label + (r === undefined ? "" : " -> " + r)); return true; }
  catch (e) { FAILS.push(label + ": " + e); log("FAIL " + label + ": " + e); return false; }
}
function solidFill(color) { var f = doc.getCustomFill(); f.style = "solid"; f.color = color; doc.setCustomFill(f); }
function noStroke() { var s = doc.getCustomStroke(); s.style = "noStroke"; doc.setCustomStroke(s); }
// ---- layer helpers (see symbols.jsfl)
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
// Places `item` on `layer` at `frame` (J10: retried); the new instance is the
// top element of the frame.
function place(layer, frame, item, x, y, name) {
  var t = doc.getTimeline(), L = useLayer(layer);
  t.currentFrame = frame;
  var before = t.layers[L].frames[frame].elements.length, els, tries = 0;
  do {
    tries++; useLayer(layer); t.currentFrame = frame;
    if (tries < 4) doc.addItem({x: x, y: y}, findItem(item));
    else doc.library.addItemToDocument({x: x, y: y}, item);
    els = t.layers[L].frames[frame].elements;
  } while (els.length == before && tries < 4);
  if (tries > 1) log("     (" + item + " needed " + tries + " placement attempt(s))");
  if (els.length == before) throw new Error("could not place " + item + " on " + layer);
  var el = els[els.length - 1];
  if (el.elementType != "instance") throw new Error("top element of " + layer + " is not an instance");
  if (name) el.name = name;
  doc.selectNone();
  return el;
}
function els(layer, frame) { var t = doc.getTimeline(); return t.layers[layerIndex(t, layer)].frames[frame].elements; }
function select(layer, frame, list) {
  var t = doc.getTimeline();
  useLayer(layer); t.currentFrame = frame;
  doc.selectNone(); doc.selection = list;
}
function key(layer, frame) { var t = doc.getTimeline(); useLayer(layer); t.insertKeyframe(frame); }
function blankKey(layer, frame) { var t = doc.getTimeline(); useLayer(layer); t.insertBlankKeyframe(frame); }
// Moves every element of the keyframe by dx.
function moveAll(layer, frame, dx) {
  var e = els(layer, frame), list = [];
  for (var i = 0; i < e.length; i++) list.push(e[i]);
  if (!list.length) return;
  select(layer, frame, list); doc.moveSelectionBy({x: dx, y: 0}); doc.selectNone();
}
function del(layer, frame, index) {
  var e = els(layer, frame)[index];
  select(layer, frame, [e]); doc.deleteSelection(); doc.selectNone();
}
function toBack(layer, frame, index) {
  var e = els(layer, frame)[index];
  select(layer, frame, [e]); doc.arrange("back"); doc.selectNone();
}
function toFront(layer, frame, index) {
  var e = els(layer, frame)[index];
  select(layer, frame, [e]); doc.arrange("front"); doc.selectNone();
}
function tween(layer, start, end) {
  var t = doc.getTimeline(), L = useLayer(layer);
  t.createMotionTween(start, end);
  return "tween " + start + "-" + end + " " + t.layers[L].frames[start].tweenType;
}
function describe(layer) {
  var t = doc.getTimeline(), L = layerIndex(t, layer), fr = t.layers[L].frames, s = [];
  for (var k = 0; k < fr.length; k++) {
    if (fr[k].startFrame != k) continue;
    var e = fr[k].elements, parts = [];
    for (var i = 0; i < e.length; i++) {
      var x = e[i];
      if (x.elementType == "instance") parts.push(x.libraryItem.name + ":" + x.symbolType + (x.name ? "'" + x.name + "'" : "") + "@" + Math.round(x.matrix.tx));
      else parts.push(x.elementType + "@" + Math.round(x.left));
    }
    s.push("k" + k + (fr[k].tweenType != "none" ? "(" + fr[k].tweenType + ")" : "") + "[" + parts.join(", ") + "]");
  }
  return s.join(" ");
}

var ROW = {};   // layer name -> y
var BORN = 'if (_root.n == undefined) {\n\t_root.n = 0;\n}\n_root.n++;\nthis.tag = _root.n;\n' +
           'trace("born " + this._name + " tag=" + this.tag + " sym=SYM");\n';
var ROOT1 = 'function dump(label) {\n' +
  '\tvar a = [];\n' +
  '\tfor (var k in _root) {\n' +
  '\t\tvar o = _root[k];\n' +
  '\t\tif ((typeof o == "movieclip" || o instanceof Button) && o._parent == _root && o._name == k) {\n' +
  '\t\t\ta.push({n: k, o: o, d: o.getDepth()});\n' +
  '\t\t}\n' +
  '\t}\n' +
  '\ta.sortOn("d", Array.NUMERIC);\n' +
  '\tfor (var i = 0; i < a.length; i++) {\n' +
  '\t\tvar c = a[i].o;\n' +
  '\t\ttrace(label + " " + a[i].n + " tag=" + c.tag + " foo=" + c.foo + " alpha=" + Math.round(c._alpha) + " h=" + typeof c.onRelease + (typeof c == "movieclip" ? " cf=" + c._currentframe : " button") + " x=" + Math.round(c._x));\n' +
  '\t}\n' +
  '}\n' +
  'var names = NAMES;\n' +
  'for (var i = 0; i < names.length; i++) {\n' +
  '\tvar o = this[names[i]];\n' +
  '\tif (o != undefined) {\n' +
  '\t\to.foo = names[i];\n' +
  '\t\to._alpha = 50;\n' +
  '\t\to.onRelease = function () {\n\t\t\ttrace("release " + this._name);\n\t\t};\n' +
  '\t} else {\n' +
  '\t\ttrace("f1 missing " + names[i]);\n' +
  '\t}\n' +
  '}\n' +
  'dump("f1");\n';
var NAMES = ["a01", "b01", "a03", "b03", "a04", "b04", "a05", "a06", "x07", "s08", "t11", "p13", "q13", "p14",
             "r18", "a19", "b19", "c19", "m22a", "n23a", "a26", "b26", "c26", "a27", "b27", "c27",
             "k28", "k29", "f30", "e31", "o32"];

// One builder per case: (layer name, y).  Copied elements move by DX at K2.
var CASES = [
  ["c01_AB_B", function (L, y) {           // [A,B] -> [B] -> [A',B]: the private sample's case
    place(L, 0, "Red", 30, y, "a01"); place(L, 0, "Blue", 60, y, "b01");
    key(L, K2); del(L, K2, 0); moveAll(L, K2, DX);
    key(L, K3); place(L, K3, "Red", 450, y, "a01"); toBack(L, K3, 1);
  }],
  ["c02_AB_B_un", function (L, y) {        // the same, unnamed
    place(L, 0, "Red", 30, y); place(L, 0, "Blue", 60, y);
    key(L, K2); del(L, K2, 0); moveAll(L, K2, DX);
    key(L, K3); place(L, K3, "Red", 450, y); toBack(L, K3, 1);
  }],
  ["c03_AB_BA", function (L, y) {          // [A,B] -> [B,A]
    place(L, 0, "Red", 30, y, "a03"); place(L, 0, "Blue", 60, y, "b03");
    key(L, K2); toBack(L, K2, 1); moveAll(L, K2, DX);
  }],
  ["c04_AB_A", function (L, y) {           // [A,B] -> [A]
    place(L, 0, "Red", 30, y, "a04"); place(L, 0, "Blue", 60, y, "b04");
    key(L, K2); del(L, K2, 1); moveAll(L, K2, DX);
  }],
  ["c05_A_AB", function (L, y) {           // [A] -> [A,B]
    place(L, 0, "Red", 30, y, "a05");
    key(L, K2); moveAll(L, K2, DX); place(L, K2, "Blue", 400, y, "b05");
  }],
  ["c06_A_BA", function (L, y) {           // [A] -> [B,A]: a new element below a kept one
    place(L, 0, "Red", 30, y, "a06");
    key(L, K2); moveAll(L, K2, DX); place(L, K2, "Blue", 400, y, "b06"); toBack(L, K2, 1);
  }],
  ["c07_rename", function (L, y) {         // same symbol, another instance name
    place(L, 0, "Red", 30, y, "x07");
    key(L, K2); moveAll(L, K2, DX); els(L, K2)[0].name = "y07";
  }],
  ["c08_swap_named", function (L, y) {     // Swap Symbol (libraryItem), same name
    place(L, 0, "Red", 30, y, "s08");
    key(L, K2); moveAll(L, K2, DX); els(L, K2)[0].libraryItem = findItem("Blue");
  }],
  ["c09_swap_un", function (L, y) {        // Swap Symbol, unnamed
    place(L, 0, "Red", 30, y);
    key(L, K2); moveAll(L, K2, DX); els(L, K2)[0].libraryItem = findItem("Blue");
  }],
  ["c10_same_un", function (L, y) {        // copied keyframe, nothing changed
    place(L, 0, "Red", 30, y);
    key(L, K2);
  }],
  ["c11_ticker", function (L, y) {         // a 20-frame clip, named, moved at K2
    place(L, 0, "Ticker", 30, y, "t11");
    key(L, K2); moveAll(L, K2, DX);
  }],
  ["c12_ticker_un", function (L, y) {      // the same, unnamed
    place(L, 0, "Ticker", 30, y);
    key(L, K2); moveAll(L, K2, DX);
  }],
  ["c13_btn_AB_B", function (L, y) {       // buttons [A,B] -> [B]
    place(L, 0, "Btn", 30, y, "p13"); place(L, 0, "Btn2", 60, y, "q13");
    key(L, K2); del(L, K2, 0); moveAll(L, K2, DX);
  }],
  ["c14_btn_same", function (L, y) {       // one button, moved
    place(L, 0, "Btn", 30, y, "p14");
    key(L, K2); moveAll(L, K2, DX);
  }],
  ["c15_g_AB_B", function (L, y) {         // graphics [A,B] -> [B]
    place(L, 0, "GA", 30, y); place(L, 0, "GB", 60, y);
    key(L, K2); del(L, K2, 0); moveAll(L, K2, DX);
  }],
  ["c16_dup_un", function (L, y) {         // [A1,A2] -> [A2], same symbol, unnamed
    place(L, 0, "Red", 30, y); place(L, 0, "Red", 60, y);
    key(L, K2); del(L, K2, 0); moveAll(L, K2, DX);
  }],
  ["c17_fresh_un", function (L, y) {       // like c10, but K2 is a blank keyframe with a new instance
    place(L, 0, "Red", 30, y);
    blankKey(L, K2); place(L, K2, "Red", 30, y);
  }],
  ["c18_shape_A", function (L, y) {        // [raw shape, A] -> [A]
    useLayer(L); doc.getTimeline().currentFrame = 0;
    noStroke(); solidFill("#999999");
    doc.addNewRectangle({left: 10, top: y - 6, right: 22, bottom: y + 6}, 0, false, true);
    place(L, 0, "Red", 60, y, "r18");
    key(L, K2); del(L, K2, 0); moveAll(L, K2, DX);
  }],
  ["c19_ABC_AC", function (L, y) {         // [A,B,C] -> [A,C]
    place(L, 0, "Red", 30, y, "a19"); place(L, 0, "Blue", 60, y, "b19"); place(L, 0, "Green", 90, y, "c19");
    key(L, K2); del(L, K2, 1); moveAll(L, K2, DX);
  }],
  ["c20_type_tween", function (L, y) {     // graphic -> movie clip behaviour, classic tween
    var e = place(L, 0, "Red", 30, y); e.symbolType = "graphic";
    key(L, K2); moveAll(L, K2, DX); els(L, K2)[0].symbolType = "movie clip";
    tween(L, 0, K2 - 1);
  }],
  ["c21_swap_tween", function (L, y) {     // classic tween from Red to Blue (unnamed)
    place(L, 0, "Red", 30, y);
    key(L, K2); moveAll(L, K2, DX); els(L, K2)[0].libraryItem = findItem("Blue");
    tween(L, 0, K2 - 1);
  }],
  ["c22_rename_tween", function (L, y) {   // classic tween, the name changes at the end keyframe
    place(L, 0, "Red", 30, y, "m22a");
    key(L, K2); moveAll(L, K2, DX); els(L, K2)[0].name = "m22b";
    tween(L, 0, K2 - 1);
  }],
  ["c23_btn_rename_tween", function (L, y) { // the same with a button
    place(L, 0, "Btn", 30, y, "n23a");
    key(L, K2); moveAll(L, K2, DX); els(L, K2)[0].name = "n23b";
    tween(L, 0, K2 - 1);
  }],
  ["c24_gloop", function (L, y) {          // a looping 10-frame graphic, copied keyframe moved at K2
    place(L, 0, "Counter", 30, y);
    key(L, K2); moveAll(L, K2, DX);
  }],
  ["c25_gloop_tween", function (L, y) {    // the same with a classic tween
    place(L, 0, "Counter", 30, y);
    key(L, K2); moveAll(L, K2, DX);
    tween(L, 0, K2 - 1);
  }],
  ["c26_ABC_BCA", function (L, y) {        // [A,B,C] -> [B,C,A]: greedy over the old list keeps A, LCS keeps B,C
    place(L, 0, "Red", 30, y, "a26"); place(L, 0, "Blue", 60, y, "b26"); place(L, 0, "Green", 90, y, "c26");
    key(L, K2); toFront(L, K2, 0); moveAll(L, K2, DX);
  }],
  ["c27_ABC_CAB", function (L, y) {        // [A,B,C] -> [C,A,B]: greedy over the new list keeps C only
    place(L, 0, "Red", 30, y, "a27"); place(L, 0, "Blue", 60, y, "b27"); place(L, 0, "Green", 90, y, "c27");
    key(L, K2); toBack(L, K2, 2); moveAll(L, K2, DX);
  }],
  ["c28_script_changed", function (L, y) { // the instance script changes at K2
    var e = place(L, 0, "Red", 30, y, "k28");
    e.actionScript = 'onClipEvent (load) {\n\ttrace("k28 load A");\n}\n';
    key(L, K2); moveAll(L, K2, DX);
    els(L, K2)[0].actionScript = 'onClipEvent (load) {\n\ttrace("k28 load B");\n}\n';
  }],
  ["c29_script_same", function (L, y) {    // the same instance script on both keyframes
    var e = place(L, 0, "Red", 30, y, "k29");
    e.actionScript = 'onClipEvent (load) {\n\ttrace("k29 load");\n}\n';
    key(L, K2); moveAll(L, K2, DX);
  }],
  ["c30_filter_added", function (L, y) {   // a blur filter appears at K2
    place(L, 0, "Red", 30, y, "f30");
    key(L, K2); moveAll(L, K2, DX);
    select(L, K2, [els(L, K2)[0]]); doc.addFilter("blurFilter");
    doc.setFilterProperty("blurX", 0, 4); doc.setFilterProperty("blurY", 0, 4); doc.selectNone();
  }],
  ["c31_blend_changed", function (L, y) {  // the blend mode changes at K2
    place(L, 0, "Red", 30, y, "e31");
    key(L, K2); moveAll(L, K2, DX);
    select(L, K2, [els(L, K2)[0]]); doc.setBlendMode("multiply"); doc.selectNone();
  }],
  ["c32_alpha_changed", function (L, y) {  // the colour effect changes at K2
    place(L, 0, "Red", 30, y, "o32");
    key(L, K2); moveAll(L, K2, DX);
    select(L, K2, [els(L, K2)[0]]); doc.setInstanceAlpha(40); doc.selectNone();
  }]
];

var SCRIPTS = {};
SCRIPTS[0] = ROOT1.replace("NAMES", '["' + NAMES.join('", "') + '"]');
SCRIPTS[4] = 'dump("f5");\n';
SCRIPTS[5] = 'dump("f6");\n';
SCRIPTS[6] = 'dump("f7");\n';
SCRIPTS[10] = 'dump("f11");\n';
SCRIPTS[11] = 'dump("f12");\n';
SCRIPTS[14] = 'dump("f15");\nstop();\n';

var doc = null, tl = null;
try {
  FLfile.createFolder(OUT);
  doc = fl.createDocument();
  var lib = doc.library;
  step("stage 600x580 @ 12fps", function () {
    doc.width = 600; doc.height = 580; doc.frameRate = 12; doc.backgroundColor = "#FFFFFF";
    fl.objectDrawingMode = false;
    return doc.width + "x" + doc.height + " @" + doc.frameRate;
  });
  // ---------------------------------------------------------------- library
  var DISCS = [["Red", "#DD2222"], ["Blue", "#2244DD"], ["Green", "#22AA44"]];
  for (var di = 0; di < DISCS.length; di++) (function (d) {
    step("symbol " + d[0] + " (movie clip): disc r=7, frame 1 traces its birth", function () {
      lib.addNewItem("movie clip", d[0]);
      lib.editItem(d[0]);
      noStroke(); solidFill(d[1]);
      doc.addNewOval({left: -7, top: -7, right: 7, bottom: 7}, false, true);
      var t = doc.getTimeline();
      t.layers[0].frames[0].actionScript = BORN.replace("SYM", d[0]);
      var r = "frames=" + t.frameCount + " script=" + t.layers[0].frames[0].actionScript.length + "ch";
      doc.exitEditMode();
      return r;
    });
  })(DISCS[di]);
  step("symbol Ticker (movie clip): 20 frames, orange bar, frame 1 traces its birth", function () {
    lib.addNewItem("movie clip", "Ticker");
    lib.editItem("Ticker");
    noStroke(); solidFill("#EE8800");
    doc.addNewRectangle({left: -7, top: -5, right: 7, bottom: 5}, 0, false, true);
    var t = doc.getTimeline();
    t.layers[0].frames[0].actionScript = BORN.replace("SYM", "Ticker");
    t.insertFrames(19, false, 1);
    var r = "frames=" + t.frameCount;
    doc.exitEditMode();
    return r;
  });
  var BTNS = [["Btn", ["#33CC33", "#FFCC00", "#CC3333", "#000000"]], ["Btn2", ["#33CCCC", "#FFCCFF", "#CC33CC", "#000000"]]];
  for (var bi = 0; bi < BTNS.length; bi++) (function (b) {
    step("symbol " + b[0] + " (button): 4 states, square 14 px", function () {
      lib.addNewItem("button", b[0]);
      lib.editItem(b[0]);
      var t = doc.getTimeline();
      for (var i = 0; i < 4; i++) {
        if (i > 0) t.insertBlankKeyframe(i);
        t.currentFrame = i;
        noStroke(); solidFill(b[1][i]);
        doc.addNewRectangle({left: -7, top: -7, right: 7, bottom: 7}, 0, false, true);
      }
      var r = "frames=" + t.frameCount;
      doc.exitEditMode();
      return r;
    });
  })(BTNS[bi]);
  var GRAPHICS = [["GA", "#884400"], ["GB", "#448800"]];
  for (var gi = 0; gi < GRAPHICS.length; gi++) (function (g) {
    step("symbol " + g[0] + " (graphic): square 12 px", function () {
      lib.addNewItem("graphic", g[0]);
      lib.editItem(g[0]);
      noStroke(); solidFill(g[1]);
      doc.addNewRectangle({left: -6, top: -6, right: 6, bottom: 6}, 0, false, true);
      doc.exitEditMode();
    });
  })(GRAPHICS[gi]);
  step("symbol Counter (graphic): 10 keyframes, a bar whose x is 3 px * frame", function () {
    lib.addNewItem("graphic", "Counter");
    lib.editItem("Counter");
    var t = doc.getTimeline();
    for (var i = 0; i < 10; i++) {
      if (i > 0) t.insertBlankKeyframe(i);
      t.currentFrame = i;
      noStroke(); solidFill("#5500AA");
      doc.addNewRectangle({left: -10 + 3 * i, top: -6, right: -8 + 3 * i, bottom: 6}, 0, false, true);
    }
    var r = "frames=" + t.frameCount;
    doc.exitEditMode();
    return r;
  });
  tl = doc.getTimeline();

  // ---------------------------------------------------------------- cases
  for (var ci = 0; ci < CASES.length; ci++) (function (c, i) {
    var y = 14 + 17 * i;
    step("layer " + c[0], function () {
      if (i == 0) { tl.layers[0].name = c[0]; useLayer(c[0]); } else newLayer(c[0]);
      tl.currentFrame = 0;
      c[1](c[0], y);
      return describe(c[0]);
    });
  })(CASES[ci], ci);
  step("layer actions: scripts on frames 1, 5, 6, 7, 11, 12, 15", function () {
    var L = newLayer("actions"), s = "";
    for (var f in SCRIPTS) {
      var n = Number(f);
      if (n > 0) tl.insertBlankKeyframe(n);
      tl.layers[L].frames[n].actionScript = SCRIPTS[f];
      s += " f" + (n + 1) + ":" + tl.layers[L].frames[n].actionScript.length + "ch";
    }
    return s;
  });
  step("extend every layer to " + FRAMES + " frames", function () {
    var s = [];
    for (var i = 0; i < tl.layers.length; i++) {
      var nm = tl.layers[i].name, L = useLayer(nm), n = tl.layers[L].frameCount;
      if (n < FRAMES) tl.insertFrames(FRAMES - n, false, n);
      if (tl.layers[L].frameCount != FRAMES) s.push(nm + " " + n + "->" + tl.layers[L].frameCount);
    }
    return "timeline frameCount=" + tl.frameCount + (s.length ? " odd: " + s.join(", ") : "");
  });
  step("summary", function () {
    var s = "layers=" + tl.layers.length + " frames=" + tl.frameCount + " library=" + lib.items.length;
    for (var i = tl.layers.length - 1; i >= 0; i--) {
      if (tl.layers[i].name == "actions") continue;
      s += "\n     " + tl.layers[i].name + ": " + describe(tl.layers[i].name);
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
