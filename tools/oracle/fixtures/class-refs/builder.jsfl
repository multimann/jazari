// Flash 8 builder of the class-refs probe (tests/fixtures/class-refs).
// build.ps1 prepends OUT (the work folder, as a file URI ending in "/") and
// LOG, and has copied frame1.as and the class files there: Flash 8's default
// class path "." is the folder of the FLA. One document, one frame, the
// script of frame1.as; saved as cls.fla, reopened and published (MANIFEST
// J15) to flash8.swf, the Output panel (compiler errors) saved to
// compile.txt.
FLfile.write(LOG, "");
function log(m) { FLfile.write(LOG, m + "\n", "append"); }
var doc = null;
try {
  var src = FLfile.read(OUT + "frame1.as");
  doc = fl.createDocument();
  doc.width = 200; doc.height = 100; doc.frameRate = 12;
  var t = doc.getTimeline();
  t.layers[0].frames[0].actionScript = src;
  log("script set: " + t.layers[0].frames[0].actionScript.length);
  fl.saveDocument(doc, OUT + "cls.fla");
  fl.closeDocument(doc, false);
  doc = fl.openDocument(OUT + "cls.fla");
  fl.outputPanel.clear();
  doc.exportSWF(OUT + "flash8.swf", true);
  fl.outputPanel.save(OUT + "compile.txt");
  log("swf " + FLfile.exists(OUT + "flash8.swf"));
} catch (e) { log("ERROR: " + e); }
try { if (doc) fl.closeDocument(doc, false); } catch (e) { log("close: " + e); }
log("DONE");
fl.quit(false);
