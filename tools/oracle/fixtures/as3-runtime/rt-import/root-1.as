import jazari.as3.Runtime; function f(e) {
	trace("  f " + e.type + " this==_root:" + (this == _root));
}
// rt-import: the import shares line 1 with the script's own first line, as
// a translator would prepend it; the calls use the short name (spec 3.3).
trace("I Runtime is jazari.as3.Runtime: " + (Runtime == jazari.as3.Runtime) + ", typeof " + typeof Runtime.listen);
Runtime.listen(this, btn, "click", f, "f");
Runtime.buttonMode(clip, true);
Runtime.listen(this, clip, "mouseDown", f, "f");
trace("I one release of btn:");
btn.onRelease();
trace("I Runtime.dispatch(clip, 'mouseDown'):");
Runtime.dispatch(clip, "mouseDown");
trace("I clip useHandCursor " + clip.useHandCursor);
stop();
