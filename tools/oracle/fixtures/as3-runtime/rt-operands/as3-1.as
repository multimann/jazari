// rt-operands in ActionScript 3, run by the AS3 twin (build.py twin): the
// AS3 results of the operators and values of root-1.as, printed in the
// same format. Its "B", "U" and "S" lines are what the "R" lines of
// root-1.as must give.
var vals:Array = [0, 12, NaN, "", "12", " 12 ", "012", "abc", null, undefined, true, false, [12]];
var names:Array = ["0", "12", "NaN", "''", "'12'", "' 12 '", "'012'", "'abc'", "null", "u", "T", "F",
	"[12]"];
var ops:Array = ["+", "-", "*", "/", "%", "<", ">", "<=", ">=", "==", "!=", "===", "!==", "&", "|", "^",
	"<<", ">>", ">>>", "&&", "||"];

function show(v:*):String {
	if (v === undefined) {
		return "u";
	}
	if (v === null) {
		return "null";
	}
	var t:String = typeof v;
	if (t == "string") {
		return "'" + v + "'";
	}
	if (t == "boolean") {
		return v ? "T" : "F";
	}
	if (t == "number") {
		if (isNaN(v)) {
			return "NaN";
		}
		return String(Math.round(v * 1000) / 1000);
	}
	return "obj";
}

function bin(a:*, b:*):Array {
	return [a + b, a - b, a * b, a / b, a % b, a < b, a > b, a <= b, a >= b, a == b, a != b,
		a === b, a !== b, a & b, a | b, a ^ b, a << b, a >> b, a >>> b, a && b, a || b];
}

function un(a:*):Array {
	var p:* = a;
	var q:* = a;
	var r:* = a;
	var s:* = a;
	var post:* = p++;
	var pre:* = ++q;
	var postd:* = r--;
	var pred:* = --s;
	return [-a, +a, !a, ~a, post, p, pre, postd, r, pred];
}

function run(tag:String, f:Function):void {
	for (var k:int = 0; k < ops.length; k++) {
		for (var i:int = 0; i < vals.length; i++) {
			var line:String = tag + ops[k] + " " + names[i] + ":";
			for (var j:int = 0; j < vals.length; j++) {
				line += " " + show(f(vals[i], vals[j])[k]);
			}
			trace(line);
		}
	}
}

// (asc.jar finds String.fromCharCode ambiguous: the strings are escapes.)
var pairs:Array = [["a", "ab"], ["ab", "a"], ["12", "123"], ["B", "a"], ["a", "B"],
	["\u00e9", "z"], ["a", "\u0101"], ["", " "], [" ", ""], ["", ""],
	["a", "a"], ["abc", "abd"], ["", "0"]];

function label(s:String):String {
	var out:String = "'";
	for (var i:int = 0; i < s.length; i++) {
		var c:Number = s.charCodeAt(i);
		out += c > 32 && c < 127 ? s.charAt(i) : "#" + c;
	}
	return out + "'";
}

run("B", bin);
for (var i:int = 0; i < vals.length; i++) {
	var u:Array = un(vals[i]);
	var line:String = "U " + names[i] + ":";
	for (var k:int = 0; k < u.length; k++) {
		line += " " + show(u[k]);
	}
	trace(line);
}
for (var n:int = 0; n < pairs.length; n++) {
	var a:String = pairs[n][0];
	var b:String = pairs[n][1];
	trace("S " + label(a) + " " + label(b) + ": " + show(a < b) + " " + show(a > b) + " " + show(a <= b) + " "
		+ show(a >= b));
}
stop();
