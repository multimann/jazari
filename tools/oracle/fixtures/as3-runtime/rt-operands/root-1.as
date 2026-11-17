// rt-operands: what AS2's own operators make of each class of operand
// (docs/research/as3-to-as2.md, section 2.8). Every binary operator is
// applied to every pair of the 13 values below, every unary operator to
// each value; as3-1.as is the same program in AS3, run by the AS3 twin.
// Lines "B<op> <left>:" and "U <value>:" are AS2's own results. Lines
// starting with "R" give the same pairs through jazari.as3.Runtime, the
// way the translator writes an operator whose operands it knows to differ:
// they must equal the twin's "B" and "U" lines.
var vals = [0, 12, NaN, "", "12", " 12 ", "012", "abc", null, undefined, true, false, [12]];
var names = ["0", "12", "NaN", "''", "'12'", "' 12 '", "'012'", "'abc'", "null", "u", "T", "F", "[12]"];
var ops = ["+", "-", "*", "/", "%", "<", ">", "<=", ">=", "==", "!=", "===", "!==", "&", "|", "^",
	"<<", ">>", ">>>", "&&", "||"];

// A value as text, the same in AS2 and AS3: strings quoted, numbers
// rounded to three decimals (the players write 15 and 17 digits).
function show(v) {
	if (v === undefined) {
		return "u";
	}
	if (v === null) {
		return "null";
	}
	var t = typeof v;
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

function bin(a, b) {
	return [a + b, a - b, a * b, a / b, a % b, a < b, a > b, a <= b, a >= b, a == b, a != b,
		a === b, a !== b, a & b, a | b, a ^ b, a << b, a >> b, a >>> b, a && b, a || b];
}

function un(a) {
	var p = a;
	var q = a;
	var r = a;
	var s = a;
	var post = p++;
	var pre = ++q;
	var postd = r--;
	var pred = --s;
	return [-a, +a, !a, ~a, post, p, pre, postd, r, pred];
}

// AS3's results through the runtime, as the translator writes an operator
// whose operands it knows may differ: + is plus, the arithmetic and bitwise
// operators read each operand with num, the comparisons and == call the
// runtime. ===, !==, >>>, && and || are left out (the translator leaves
// them as they are, or reports >>>).
var R = jazari.as3.Runtime;
var rops = ["+", "-", "*", "/", "%", "<", ">", "<=", ">=", "==", "!=", "&", "|", "^", "<<", ">>"];

function rbin(a, b) {
	return [R.plus(a, b), R.num(a) - R.num(b), R.num(a) * R.num(b), R.num(a) / R.num(b),
		R.num(a) % R.num(b), R.less(a, b), R.greater(a, b), R.lessEq(a, b), R.greaterEq(a, b),
		R.equals(a, b), !R.equals(a, b), R.num(a) & R.num(b), R.num(a) | R.num(b),
		R.num(a) ^ R.num(b), R.num(a) << R.num(b), R.num(a) >> R.num(b)];
}

// The unary operators as AS3 reads the operand: -, +, !, ~, then the
// value of a++, a after it, ++a, the value of a--, a after it, --a.
function run_un(a) {
	var n = R.num(a);
	return [-n, n, !a, ~n, n, n + 1, n + 1, n, n - 1, n - 1];
}

function run(tag, f, ops) {
	for (var k = 0; k < ops.length; k++) {
		for (var i = 0; i < vals.length; i++) {
			var line = tag + ops[k] + " " + names[i] + ":";
			for (var j = 0; j < vals.length; j++) {
				line += " " + show(f(vals[i], vals[j])[k]);
			}
			trace(line);
		}
	}
}

function unary(tag, f) {
	for (var i = 0; i < vals.length; i++) {
		var u = f(vals[i]);
		var line = tag + "U " + names[i] + ":";
		for (var k = 0; k < u.length; k++) {
			line += " " + show(u[k]);
		}
		trace(line);
	}
}

// Two strings compare as strings in both, but Flash Player 8 sorts "" after
// every other string (Ruffle and AS3 before it): pairs of strings, with
// "S <a> <b>:" giving a < b, a > b, a <= b and a >= b (non-ASCII
// characters written as #code).
var pairs = [["a", "ab"], ["ab", "a"], ["12", "123"], ["B", "a"], ["a", "B"],
	[String.fromCharCode(233), "z"], ["a", String.fromCharCode(257)], ["", " "], [" ", ""], ["", ""],
	["a", "a"], ["abc", "abd"], ["", "0"]];

function label(s) {
	var out = "'";
	for (var i = 0; i < s.length; i++) {
		var c = s.charCodeAt(i);
		out += c > 32 && c < 127 ? s.charAt(i) : "#" + c;
	}
	return out + "'";
}

function strings(tag, below, above, atMost, atLeast) {
	for (var i = 0; i < pairs.length; i++) {
		var a = pairs[i][0];
		var b = pairs[i][1];
		trace(tag + "S " + label(a) + " " + label(b) + ": " + show(below(a, b)) + " " + show(above(a, b))
			+ " " + show(atMost(a, b)) + " " + show(atLeast(a, b)));
	}
}

// (lt, gt, le and ge are AS2 keywords.)
function rawLess(a, b) {
	return a < b;
}
function rawGreater(a, b) {
	return a > b;
}
function rawLessEq(a, b) {
	return a <= b;
}
function rawGreaterEq(a, b) {
	return a >= b;
}

run("B", bin, ops);
unary("", un);
strings("", rawLess, rawGreater, rawLessEq, rawGreaterEq);
run("R", rbin, rops);
unary("R", run_un);
strings("R", R.less, R.greater, R.lessEq, R.greaterEq);
stop();
