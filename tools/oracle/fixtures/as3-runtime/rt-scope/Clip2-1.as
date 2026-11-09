// rt-scope, frame 1 of the clip instance mc.
stop();
if (!_global.inB) {
	trace("SC1 Runtime.listen " + typeof jazari.as3.Runtime.listen);
}
function cf() {
	return this;
}
function callsOwn() {
	return cf();
}
function jump(n) {
	gotoAndStop(n);
}
function jumpListener(e) {
	trace("  jumpListener this==_root:" + (this == _root) + " this==mc:" + (this == _parent.mc));
	gotoAndStop(2);
}
