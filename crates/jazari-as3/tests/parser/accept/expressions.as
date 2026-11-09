var a:Number = 7, b:Number = 2, c:Number = 3;
var r:Number;

r = a + b * c - a / b % c;
r = (a + b) * (c - a);
r = -a + +b - ~c;
r = a << 2 >> 1 >>> 0;
r = a & b | c ^ a;
r += 1; r -= 1; r *= 2; r /= 2; r %= 5;
r <<= 1; r >>= 1; r >>>= 1; r &= 3; r |= 4; r ^= 1;

var t:Boolean = a > b && b < c || a >= c && !(b <= a);
t = a == b || a != b || a === b || a !== b;
t &&= true;
t ||= false;

var kind:String = typeof r;
var gone:Boolean = delete settings.speed;
var unset = void 0;
var isNum:Boolean = r is Number;
var asClip:MovieClip = target as MovieClip;
var made:Boolean = target instanceof MovieClip;
var has:Boolean = "x" in target;

var half:Number = a / 2 / b;
var re:RegExp = /ab+c/gi;
var parts:Array = "a, b".split(/,\s*/);
var test:Boolean = /^[a-z\/]+$/i.test("ab/c") && !/x/.test("y");
var choose = t ? /yes/ : /no/;
var list:Array = [/a/, /b/g];
var eq = r /= 2;

var nested:Object = {
	name: "box",
	"quoted key": 1,
	3: "three",
	inner: {x: 1, y: [1, 2, , 4]},
	callback: function ():void { trace("called"); },
	"last": true
};
var holes:Array = [, 1, , 2, ];
var empty:Array = [];
var none:Object = {};

var n1 = new Sprite().graphics;
var n2 = new flash.display.Shape();
var n3 = new Array(3).length;
var n4 = new Date().getTime() - new Date(0).getTime();
var n5 = new (getClass())();
var n6 = new nested.inner.constructor;

var big:Number = 0xFF00FF + 0X10 + 1.5e3 + .25 + 5. + 1E-2;
var text:String = 'single "double" inside' + "double 'single' inside";
var escaped:String = "tab\there\nnewline \u0041 \x42 \\ \" end";

var counter:int = 0;
counter++;
counter--;
++counter;
--counter;
arr[counter++] = counter--;
this.score++;

var chain = this.parent.parent["clip_" + counter].getChildByName("x").name;
var call = trace;
call("direct", 1, true, null, undefined, NaN, Infinity);
var seq = (a = 1, b = 2, a + b);
Math.max(a, Math.min(b, c));
var cond = a > b ? a : b > c ? b : c;
var assignInCond = t ? a = 1 : a = 2;
r = a-- - --b;
r = a++ + ++b;
r = a - -b;
r = a + +b;
