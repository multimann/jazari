import flash.events.Event;
import flash.events.KeyboardEvent;
import flash.events.TimerEvent;
import flash.ui.Keyboard;
import flash.utils.Timer;
import flash.utils.getTimer;
import flash.utils.setTimeout;

addEventListener(Event.ENTER_FRAME, spin);
function spin(event:Event):void {
	wheel_mc.rotation += 10;
	if (wheel_mc.rotation >= 170) {
		removeEventListener(Event.ENTER_FRAME, spin);
	}
}

stage.addEventListener(KeyboardEvent.KEY_DOWN, onKey);
function onKey(event:KeyboardEvent):void {
	switch (event.keyCode) {
		case Keyboard.LEFT:
			ship_mc.x -= 5;
			break;
		case Keyboard.RIGHT:
			ship_mc.x += 5;
			break;
	}
}

var clock:Timer = new Timer(500, 4);
clock.addEventListener(TimerEvent.TIMER, tick);
clock.addEventListener(TimerEvent.TIMER_COMPLETE, function (e:TimerEvent):void {
	trace("finished after", getTimer(), "ms");
});
clock.start();
function tick(e:TimerEvent):void {
	trace("tick", clock.currentCount);
}
setTimeout(function ():void { trace("later"); }, 250);

box_mc.addEventListener(MouseEvent.MOUSE_DOWN, grab);
box_mc.addEventListener(MouseEvent.MOUSE_UP, release);
function grab(e:MouseEvent):void { box_mc.startDrag(); }
function release(e:MouseEvent):void {
	box_mc.stopDrag();
	if (box_mc.hitTestObject(target_mc)) {
		result_txt.text = "Well done";
	} else {
		result_txt.appendText(" try again");
	}
}

if (hasEventListener(Event.ENTER_FRAME)) trace("still spinning");
dispatchEvent(new MouseEvent(MouseEvent.CLICK));
