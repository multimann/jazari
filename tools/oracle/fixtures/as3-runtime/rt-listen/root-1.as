// rt-listen, root frame 1. Runs twice: root frame 2 goes back here once.
_global.order = (_global.order == undefined ? "" : _global.order) + "root1;";
trace("L1 pass " + (_global.pass == undefined ? 1 : _global.pass + 1) + ": Runtime " + typeof jazari.as3.Runtime + ", listen " + typeof jazari.as3.Runtime.listen);
if (_global.pass == undefined) {
	_global.pass = 1;
} else {
	_global.pass++;
}
function a(e) {
	trace("  a " + e.type + " this==_root:" + (this == _root) + " target:" + e.target._name + " currentTarget:" + e.currentTarget._name);
}
function b(e) {
	trace("  b " + e.type);
}
function up(e) {
	trace("  up " + e.type);
}
if (_global.pass == 2) {
	trace("L1 a is a new function object: " + (_global.firstA != a) + "; btn is the same instance: " + (btn.mark == 1));
}
_global.firstA = a;
btn.mark = 1;
jazari.as3.Runtime.listen(this, btn, "click", a, "a");
jazari.as3.Runtime.listen(this, btn, "click", b, "b");
jazari.as3.Runtime.listen(this, btn, "click", a, "a");
jazari.as3.Runtime.listen(this, btn, "mouseUp", up, "up");
