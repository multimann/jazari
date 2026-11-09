// rt-listen, root frame 2. Pass 1 runs the tests and goes back to frame 1;
// pass 2 clicks once more and stops. Functions are declared at the top
// level: Flash 8 drops function declarations inside blocks.
function r1(e) {
	trace("  r1 removes r2, adds r3");
	jazari.as3.Runtime.unlisten(this, box, "click", r2, "r2");
	jazari.as3.Runtime.listen(this, box, "click", r3, "r3");
}
function r2(e) {
	trace("  r2 (removed during this dispatch: still runs)");
}
function r3(e) {
	trace("  r3 (added during the first dispatch: runs from the second)");
}
function u(e) {
	trace("  u " + e.type + " adds k for click");
	jazari.as3.Runtime.listen(this, box2, "click", k, "k");
}
function k(e) {
	trace("  k " + e.type);
}
function show(e) {
	trace("  show " + e.type + " on " + e.currentTarget._name);
}
if (_global.pass == 1) {
	trace("L2 init order: " + _global.order);

	trace("T1 one release of btn: mouseUp first; a registered twice; mc.a has the same key and another owner");
	btn.onRelease();

	trace("T2 the same owner and key with a new function keeps the place");
	var a2 = function (e) {
		trace("  a2 " + e.type + " this==_root:" + (this == _root));
	};
	jazari.as3.Runtime.listen(this, btn, "click", a2, "a");
	btn.onRelease();
	trace("T2 click listeners before and after adding an alias of b with key null: " + btn.__jzL.click.length);
	var alias = b;
	jazari.as3.Runtime.listen(this, btn, "click", alias, null);
	trace("  " + btn.__jzL.click.length);

	trace("T3 function expressions (key null) are compared by identity");
	var fe = function (e) {
		trace("  fe " + e.type + " this==_root:" + (this == _root));
	};
	jazari.as3.Runtime.listen(this, btn2, "mouseDown", fe, null);
	jazari.as3.Runtime.listen(this, btn2, "mouseDown", fe, null);
	for (var i = 0; i < 2; i++) {
		jazari.as3.Runtime.listen(this, btn2, "mouseDown", function (e) {
			trace("  closure " + e.type);
		}, null);
	}
	btn2.onPress();

	trace("T4 removal and addition during a dispatch (snapshot)");
	jazari.as3.Runtime.listen(this, box, "click", r1, "r1");
	jazari.as3.Runtime.listen(this, box, "click", r2, "r2");
	trace("  first release:");
	box.onRelease();
	trace("  second release:");
	box.onRelease();

	trace("T5 a mouseUp listener adds a click listener: click is the next dispatch of the same release");
	jazari.as3.Runtime.listen(this, box2, "mouseUp", u, "u");
	box2.onRelease();

	trace("T6 slots");
	jazari.as3.Runtime.listen(this, btn2, "click", b, "b");
	jazari.as3.Runtime.listen(this, btn2, "mouseUp", up, "up");
	trace("  listening to click and mouseUp: onRelease " + typeof btn2.onRelease);
	jazari.as3.Runtime.unlisten(this, btn2, "click", b, "b");
	trace("  click removed: onRelease " + typeof btn2.onRelease);
	jazari.as3.Runtime.unlisten(this, btn2, "mouseUp", up, "up");
	trace("  mouseUp removed: onRelease " + typeof btn2.onRelease);
	jazari.as3.Runtime.unlisten(this, btn2, "mouseUp", up, "up");
	trace("  removing it again does nothing: onRelease " + typeof btn2.onRelease);
	jazari.as3.Runtime.listen(this, btn2, "rollOver", show, "show");
	jazari.as3.Runtime.listen(this, btn2, "mouseOver", show, "show");
	jazari.as3.Runtime.listen(this, btn2, "rollOut", show, "show");
	jazari.as3.Runtime.listen(this, btn2, "mouseOut", show, "show");
	trace("  onRollOver:");
	btn2.onRollOver();
	trace("  onDragOver:");
	btn2.onDragOver();
	trace("  onRollOut:");
	btn2.onRollOut();
	trace("  onDragOut:");
	btn2.onDragOut();
	jazari.as3.Runtime.unlisten(this, btn2, "mouseOver", show, "show");
	trace("  mouseOver removed: onRollOver " + typeof btn2.onRollOver + ", onDragOver " + typeof btn2.onDragOver);
	jazari.as3.Runtime.unlisten(this, btn2, "rollOver", show, "show");
	trace("  rollOver removed: onRollOver " + typeof btn2.onRollOver + ", onDragOver " + typeof btn2.onDragOver);
	var seen = "";
	for (var p in btn2) {
		if (p.substr(0, 4) == "__jz" || p.substr(0, 2) == "on") {
			seen += " " + p;
		}
	}
	trace("  runtime properties seen by for..in on btn2: [" + seen + " ]");

	trace("T7 hand cursor of movie clips: buttonMode && useHandCursor");
	jazari.as3.Runtime.listen(this, box3, "click", b, "b");
	trace("  a listener, buttonMode never set: " + box3.useHandCursor);
	jazari.as3.Runtime.buttonMode(box3, true);
	trace("  buttonMode true: " + box3.useHandCursor);
	box3.useHandCursor = false;
	jazari.as3.Runtime.buttonMode(box3, true);
	trace("  script sets useHandCursor false, then buttonMode true: " + box3.useHandCursor);
	box3.useHandCursor = true;
	jazari.as3.Runtime.buttonMode(box3, false);
	trace("  script sets useHandCursor true, then buttonMode false: " + box3.useHandCursor);
	jazari.as3.Runtime.buttonMode(box3, true);
	trace("  buttonMode true: " + box3.useHandCursor);
	jazari.as3.Runtime.buttonMode(box4, true);
	jazari.as3.Runtime.listen(this, box4, "rollOver", show, "show");
	trace("  buttonMode true before the first listener: " + box4.useHandCursor);
	jazari.as3.Runtime.buttonMode(btn2, false);
	trace("  a button keeps its own useHandCursor: " + btn2.useHandCursor);
	seen = "";
	for (var q in box3) {
		seen += " " + q;
	}
	trace("  every property for..in sees on box3: [" + seen + " ]");

	trace("T8 Runtime.dispatch runs the listeners of one type only");
	jazari.as3.Runtime.dispatch(btn, "click");
	jazari.as3.Runtime.dispatch(btn, "mouseUp");
	jazari.as3.Runtime.dispatch(btn, "rollOver");
	jazari.as3.Runtime.dispatch(btn, "keyDown");

	trace("T9 a missing target or function is ignored");
	jazari.as3.Runtime.listen(this, notOnStage, "click", b, "b");
	jazari.as3.Runtime.listen(this, btn2, "click", notDeclared, "notDeclared");
	trace("  btn2 onRelease " + typeof btn2.onRelease);

	trace("T10 enabled: the AS3 value is kept, AS2's stays on while there are listeners");
	var en = this.createEmptyMovieClip("en", 50);
	jazari.as3.Runtime.enabled(en, false);
	trace("  no listener: " + jazari.as3.Runtime.isEnabled(en) + " " + en.enabled);
	jazari.as3.Runtime.listen(this, en, "click", b, "b");
	trace("  a listener: " + jazari.as3.Runtime.isEnabled(en) + " " + en.enabled);
	jazari.as3.Runtime.unlisten(this, en, "click", b, "b");
	trace("  listener removed: " + jazari.as3.Runtime.isEnabled(en) + " " + en.enabled);
	jazari.as3.Runtime.enabled(en, true);
	trace("  enabled again: " + jazari.as3.Runtime.isEnabled(en) + " " + en.enabled);
	trace("  never set on btn2: " + jazari.as3.Runtime.isEnabled(btn2));
	en.removeMovieClip();

	trace("L2 back to frame 1, whose script runs again");
	gotoAndPlay(1);
} else {
	trace("L2 pass 2: one release of btn");
	btn.onRelease();
	trace("L2 stop; injected clicks follow in Ruffle");
	stop();
}
