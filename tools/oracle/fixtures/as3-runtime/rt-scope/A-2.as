// rt-scope, scene A frame 2: functions of a clip timeline, and which
// timeline a bare goto moves when 'this' is another one.
if (!_global.inB) {
	trace("S2 mc.cf(): this==mc " + (mc.cf() == mc));
	var cf2 = mc.cf;
	trace("S2 cf2 = mc.cf; cf2() on root: this==_root " + (cf2() == _root) + ", this==mc " + (cf2() == mc));
	trace("S2 mc.callsOwn() calling cf(): this==mc " + (mc.callsOwn() == mc));
	// Frame 2 of the root is where the root already is, so only mc can move.
	mc.jump.call(_root, 2);
	trace("S2 mc.jump.call(_root, 2), a bare gotoAndStop in a clip function: mc " + mc._currentframe + ", root " + _root._currentframe);
	mc.gotoAndStop(1);
	jazari.as3.Runtime.listen(_root, mc, "click", mc.jumpListener, "jumpListener");
	mc.onRelease();
	trace("S2 the same through Runtime with owner _root: mc " + mc._currentframe + ", root " + _root._currentframe);
	jazari.as3.Runtime.unlisten(_root, mc, "click", mc.jumpListener, "jumpListener");
}
