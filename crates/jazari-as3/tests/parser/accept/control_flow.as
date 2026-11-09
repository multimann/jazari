var answer:int = 2;
var tries:int = 0;

if (answer == 1) {
	feedback_mc.gotoAndStop("right");
} else if (answer == 2) {
	feedback_mc.gotoAndStop("close");
} else {
	feedback_mc.gotoAndStop("wrong");
}

if (tries > 3) trace("too many"); else trace("keep going");

switch (answer) {
	case 1:
		trace("one");
		break;
	case 2:
	case 3:
		trace("two or three");
	default:
		trace("falls through");
}

for (var i:int = 0, n:int = 10; i < n; i += 2) {
	if (i == 4) continue;
	trace(i);
}

var settings:Object = {sound: true, speed: 2};
for (var key:String in settings) {
	trace(key, settings[key]);
}
for each (var value:* in settings) {
	trace(value);
}
var k;
for (k in settings) trace(k);
for each (k in [1, 2, 3]) trace(k);

while (tries < 5) {
	tries++;
}
do {
	tries--;
} while (tries > 0);

rows: for (var r:int = 0; r < 3; r++) {
	for (var c:int = 0; c < 3; c++) {
		if (c == r) continue rows;
		if (r + c > 3) break rows;
	}
}

try {
	riskyCall();
} catch (error:TypeError) {
	trace("type error", error.message);
} catch (other:*) {
	throw other;
} finally {
	trace("cleanup");
}

try { stop(); } finally { play(); }

with (ball_mc) {
	x = 10;
	y = 20;
}

function check(n:Number):String {
	if (isNaN(n)) {
		return "not a number";
	}
	return n > 0 ? "positive" : n < 0 ? "negative" : "zero";
}

{
	trace("a plain block");
}
;
