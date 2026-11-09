// rt-listen, frame 1 of the clip instance mc (runs after root frame 1).
stop();
_global.order += "clip1;";
trace("C1 Runtime " + typeof jazari.as3.Runtime + ", listen " + typeof jazari.as3.Runtime.listen);
function a(e) {
	trace("  mc.a " + e.type + " this==mc:" + (this == _parent.mc) + " _currentframe:" + _currentframe);
}
jazari.as3.Runtime.listen(this, _parent.btn, "click", a, "a");
