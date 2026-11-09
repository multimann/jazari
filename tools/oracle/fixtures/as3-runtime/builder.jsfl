// Flash 8 builder of one jazari.as3.Runtime fixture. build.py prepends a
// prelude defining JZ_OUT, JZ_LOG and SPEC (symbols, scenes, scripts,
// labels and instances, the same data as the XFL). Workarounds from
// tests/fixtures/MANIFEST.md: J2 (fill stub), J10 (placement retries), J11
// (useLayer before every placement), J12 (new layers on top), J15 (publish
// from the reopened FLA). The class files are already next to the FLA, on
// Flash 8's default class path ".".
var OUT = JZ_OUT, LOG = JZ_LOG, FAILS = [];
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
function place(layer, item, x, y, name) {
  var t = doc.getTimeline(), L = useLayer(layer), F = t.currentFrame;
  var before = t.layers[L].frames[F].elements.length, els, tries = 0;
  do {
    tries++; useLayer(layer);
    if (tries < 4) doc.addItem({x: x, y: y}, findItem(item));
    else doc.library.addItemToDocument({x: x, y: y}, item);
    els = t.layers[L].frames[F].elements;
  } while (els.length == before && tries < 4);
  if (els.length == before) throw new Error("could not place " + item + " on " + layer);
  var el = els[els.length - 1];
  if (name) el.name = name;
  doc.selectNone();
  return name + "@" + el.x + "," + el.y + " tries=" + tries;
}
function extendAll(t, names, n) {
  for (var i = 0; i < names.length; i++) {
    var L = useLayer(names[i]), c = t.layers[L].frameCount;
    if (c < n) t.insertFrames(n - c, false, c);
  }
}
function keyed(t, layerName, data, setter) {
  var L = newLayer(layerName), s = "";
  for (var f in data) {
    var n = Number(f);
    useLayer(layerName);
    if (n > 0) t.insertBlankKeyframe(n);
    setter(t.layers[L].frames[n], data[f]);
    s += " " + layerName + n;
  }
  return s;
}
function scriptsAndLabels(t, spec) {
  var s = keyed(t, "actions", spec.scripts, function (fr, v) { fr.actionScript = v; });
  return s + keyed(t, "labels", spec.labels, function (fr, v) { fr.name = v; });
}

var doc = null;
try {
  doc = fl.createDocument();
  step("stage", function () { doc.width = 400; doc.height = 300; doc.frameRate = 12; fl.objectDrawingMode = false; noStroke(); });
  for (var si = 0; si < SPEC.symbols.length; si++) {
    var sym = SPEC.symbols[si];
    step("symbol " + sym.name, function () {
      doc.library.addNewItem(sym.kind, sym.name); doc.library.editItem(sym.name);
      var t = doc.getTimeline();
      t.layers[0].name = "art";
      if (sym.kind == "button") {
        var cs = ["#33CC33", "#FFCC00", "#CC3333", "#000000"];
        for (var i = 0; i < 4; i++) {
          if (i > 0) t.insertBlankKeyframe(i);
          t.currentFrame = i; solidFill(cs[i]);
          doc.addNewRectangle({left: -30, top: -15, right: 30, bottom: 15}, 0, false, true);
        }
      } else {
        solidFill(sym.color);
        doc.addNewRectangle({left: -30, top: -15, right: 30, bottom: 15}, 0, false, true);
        var s = scriptsAndLabels(t, {scripts: sym.scripts, labels: {}});
        extendAll(t, ["art", "actions", "labels"], sym.frames);
      }
      doc.exitEditMode();
      return "frames=" + t.frameCount + (s ? s : "");
    });
  }
  for (var sc = 0; sc < SPEC.scenes.length; sc++) {
    var scene = SPEC.scenes[sc];
    step("scene " + scene.name, function () {
      if (sc == 0) { doc.editScene(0); doc.renameScene(scene.name); }
      else {
        doc.addNewScene(scene.name);
        var k; for (k = 0; k < doc.timelines.length; k++) if (doc.timelines[k].name == scene.name) break;
        doc.editScene(k);
      }
      var t = doc.getTimeline();
      t.layers[0].name = "objects";
      var placed = [];
      for (var i = 0; i < scene.instances.length; i++) {
        var it = scene.instances[i];
        placed.push(place("objects", it[0], it[2], it[3], it[1]));
      }
      var s = scriptsAndLabels(t, scene);
      extendAll(t, ["objects", "actions", "labels"], scene.frames);
      return "frames=" + t.frameCount + s + " placed=" + placed.join(" ");
    });
  }
  step("save", function () { doc.editScene(0); return fl.saveDocument(doc, OUT + SPEC.name + ".fla"); });
  step("reopen + export", function () {
    fl.closeDocument(doc, false);
    doc = fl.openDocument(OUT + SPEC.name + ".fla");
    fl.outputPanel.clear();
    doc.exportSWF(OUT + "flash8.swf", true);
    fl.outputPanel.save(OUT + "compile.txt");
    return FLfile.exists(OUT + "flash8.swf");
  });
} catch (e) { FAILS.push("top: " + e); log("ERROR: " + e); }
log("FAILED STEPS: " + FAILS.length);
for (var q = 0; q < FAILS.length; q++) log("  - " + FAILS[q]);
try { if (doc) fl.closeDocument(doc, false); } catch (e) { log("close: " + e); }
log("DONE");
fl.quit(false);
