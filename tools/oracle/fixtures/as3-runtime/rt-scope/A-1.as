// rt-scope, scene A frame 1: 'this' in plain calls of timeline functions.
trace("S1 Runtime.listen " + typeof jazari.as3.Runtime.listen);
function f() {
	return this;
}
function g() {
	return f();
}
var h = f;
var o = new Object();
o.m = f;
var probe = new Object();
trace("S1 f(): this==_root " + (f() == _root));
trace("S1 g() calling f(): this==_root " + (g() == _root));
trace("S1 h = f; h(): this==_root " + (h() == _root));
trace("S1 o.m = f; o.m(): this==o " + (o.m() == o));
trace("S1 f.call(mc): this==mc " + (f.call(mc) == mc));
trace("S1 f.call(probe): this==probe " + (f.call(probe) == probe));
// A function expression stored on _global, compiled in scene A.
_global.jumpA = function (n) {
	gotoAndStop(n);
};
