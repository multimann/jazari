// rt-convert: what AS2 makes of the values that translated AS3 stores into
// Number, String and Boolean variables (Number(), String(), !!), next to
// jazari.as3.Runtime.num and str, which give AS3's values (the AS3 twin's
// trace of the same values is in RESULTS.md). Boolean() itself is left
// out: Rascal compiles it to a cast that yields null, and the translator
// writes !! instead.
var withValueOf = {valueOf: function () { return " 3 "; }};
var withToString = {toString: function () { return "8"; }};
var values = ["", " 12 ", " 010", "010", "0x1A", "-0x10", "+1.5e3", ".5", "5.", "1e",
	"-Infinity", "Infinity", "abc", "12abc", "0x", null, undefined, NaN, true, false, [7], "0",
	0.25, withValueOf, withToString];
for (var i = 0; i < values.length; i++) {
	var v = values[i];
	var s = jazari.as3.Runtime.str(v);
	trace("C" + i + " Number " + Number(v) + " | String " + String(v) + " | !! " + (!!v)
		+ " | num " + jazari.as3.Runtime.num(v) + " | str " + (s === null ? "<null>" : "[" + s + "]"));
}
trace("C tab " + jazari.as3.Runtime.num("\t7\n") + " " + Number("\t7\n"));
trace("C clip " + jazari.as3.Runtime.num(this) + " " + jazari.as3.Runtime.str(this) + " " + (!!this));
trace("C digits " + jazari.as3.Runtime.num("3.14") + " " + jazari.as3.Runtime.num("1.15")
	+ " " + jazari.as3.Runtime.num("-2.5e-3") + " " + jazari.as3.Runtime.num("1e400"));
stop();
