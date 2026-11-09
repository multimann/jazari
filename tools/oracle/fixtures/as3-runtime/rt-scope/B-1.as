// rt-scope, scene B frame 1: the scene bias of computed gotos. Scene A
// has 3 frames, so scene B frame k is root frame 3 + k. AS2 gotos in a
// frame script move at once, so _currentframe is read right after each.
stop();
_global.inB = true;
trace("B1 _currentframe " + _currentframe);
function jumpB(n) {
	gotoAndStop(n);
}
var n = 3;
gotoAndStop(n);
trace("B1 gotoAndStop(n), n = 3, top level of a scene B script -> " + _currentframe);
jumpB(2);
trace("B1 jumpB(2), a function declared in scene B -> " + _currentframe);
_global.jumpA(2);
trace("B1 jumpA(2), a function expression compiled in scene A -> " + _currentframe);
var lab = "bfour";
gotoAndStop(lab);
trace("B1 gotoAndStop(lab), lab = 'bfour' (label of scene B frame 4) -> " + _currentframe);
_root.gotoAndStop(n);
trace("B1 _root.gotoAndStop(n), n = 3 -> " + _currentframe);
gotoAndStop(4);
trace("B1 gotoAndStop(4), literal, in a scene B script -> " + _currentframe);
// Runtime.rootFrame: the frame of _root's method form (no bias) for an AS3
// goto whose frame may be a string: a number or digits count from the
// scene's start, a label is kept.
trace("B1 rootFrame(2, 3) (\"2\", 3) (\" +2 \", 3) (\"bfour\", 3) (\"2x\", 3): " + jazari.as3.Runtime.rootFrame(2, 3) + " "
	+ jazari.as3.Runtime.rootFrame("2", 3) + " " + jazari.as3.Runtime.rootFrame(" +2 ", 3) + " " + jazari.as3.Runtime.rootFrame("bfour", 3) + " "
	+ jazari.as3.Runtime.rootFrame("2x", 3));
var lab2 = "btwo";
gotoAndStop(3);
gotoAndStop(lab2);
trace("B1 gotoAndStop(lab2), lab2 = 'btwo' (label of scene B frame 2, root frame 5), bare -> " + _currentframe);
_root.gotoAndStop(jazari.as3.Runtime.rootFrame(lab2, 3));
trace("B1 _root.gotoAndStop(rootFrame(lab2, 3)) -> " + _currentframe);
_root.gotoAndStop(jazari.as3.Runtime.rootFrame("3", 3));
trace("B1 _root.gotoAndStop(rootFrame(\"3\", 3)) -> " + _currentframe);
