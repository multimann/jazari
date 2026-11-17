/*
 * jazari.as3.Runtime: the ActionScript 2 helper that translated
 * ActionScript 3 frame scripts call where AS2 cannot say what AS3 does
 * (docs/research/as3-to-as2.md, sections 2.4 and 3.3).
 *
 * AS3 keeps a list of listeners per object and event type; an AS2 object
 * has one handler property per event (onRelease ...). The translator turns
 *
 *     btn.addEventListener(MouseEvent.CLICK, next);
 *
 * into
 *
 *     jazari.as3.Runtime.listen(this, btn, "click", next, "next");
 *
 * and this class keeps the AS3 lists, puts a dispatcher into the AS2
 * handler property and calls the listeners the way AS3 does.
 *
 * Rules, all copied from AS3 (faithful, never a guess of intent):
 *
 * - Per target object, one ordered list per AS3 event type of
 *   {owner, key, fn} entries. The owner is the timeline that registered the
 *   listener, the key its declared name (null for a function expression).
 * - AS3 ignores a listener that is already registered. AS2 re-creates a
 *   frame function every time its frame runs, so a named listener is found
 *   again by owner and key: it keeps its place and gets the new function.
 *   Every listener is also found by identity (the same function object).
 * - A dispatch takes a snapshot of the list: a listener removed meanwhile
 *   still runs this time, one added meanwhile waits for the next event.
 *   Each listener runs as fn.call(owner, evt), with
 *   evt = {type, target, currentTarget}.
 * - AS2 slots: click and mouseUp share onRelease (mouseUp listeners run
 *   first); mouseDown is onPress; rollOver and mouseOver fill onRollOver
 *   and onDragOver (rollOver first); mouseOut and rollOut fill onRollOut
 *   and onDragOut (mouseOut first), the orders AS3 dispatches them in
 *   (Ruffle's tests focus_events_mouse_basic and
 *   focus_events_mouse_same_object). AS2 calls the onDrag slots instead of
 *   the onRoll ones while the mouse button is held. A slot is installed on
 *   first use and deleted when its last listener is removed.
 * - Movie clips show the hand cursor only when buttonMode && useHandCursor,
 *   as an AS3 Sprite does (an AS2 clip with handlers shows it by default).
 * - AS3 keeps calling the listeners of a disabled button or clip
 *   (enabled = false); AS2 calls no handler of a disabled one. The AS3
 *   value is kept apart (__jzEn), and AS2's enabled stays true while the
 *   object has listeners.
 *
 * Flash 8 compatibility: no const, no :void, no keyword used as a name, no
 * function declared inside a block, no Boolean(x) and no new X().m(); the
 * slot functions capture no variables. Everything this class stores on a
 * target is named with the reserved prefix __jz and hidden from for..in.
 */
class jazari.as3.Runtime {

	// ---- Tier 1: what the translator emits ----

	/** obj.addEventListener(type, fn): adds {owner, key, fn} to obj's list. */
	public static function listen(owner, obj, type:String, fn:Function, key:String):Void {
		// A missing instance or a function whose frame has not run: AS3
		// would throw; AS2 carries on (the translator warns statically).
		if (obj == undefined || typeof fn != "function") {
			return;
		}
		var slots:Array = jazari.as3.Runtime.slotsOf(type);
		if (slots == null) {
			return;
		}
		var table:Object = obj.__jzL;
		if (table == undefined) {
			table = new Object();
			obj.__jzL = table;
			jazari.as3.Runtime.hide(obj, "__jzL");
		}
		var list:Array = table[type];
		if (list == undefined) {
			list = new Array();
			table[type] = list;
		}
		var i:Number = jazari.as3.Runtime.find(list, owner, fn, key);
		if (i >= 0) {
			// Already registered: same place, the newest function.
			list[i].fn = fn;
			if (list[i].key == null && key != null) {
				list[i].owner = owner;
				list[i].key = key;
			}
		} else {
			list.push({owner: owner, key: key, fn: fn});
		}
		for (var s:Number = 0; s < slots.length; s++) {
			var slot:String = slots[s];
			if (obj[slot].__jzSlot !== true) {
				var handler = jazari.as3.Runtime.slotFunction(slot);
				handler.__jzSlot = true;
				obj[slot] = handler;
				jazari.as3.Runtime.hide(obj, slot);
			}
		}
		jazari.as3.Runtime.hand(obj);
		jazari.as3.Runtime.syncEnabled(obj);
	}

	/** obj.removeEventListener(type, fn): removes the matching entry. */
	public static function unlisten(owner, obj, type:String, fn:Function, key:String):Void {
		var table:Object = obj.__jzL;
		if (table == undefined) {
			return;
		}
		var list:Array = table[type];
		if (list == undefined) {
			return;
		}
		var i:Number = jazari.as3.Runtime.find(list, owner, fn, key);
		if (i < 0) {
			return;
		}
		list.splice(i, 1);
		if (list.length == 0) {
			delete table[type];
		}
		// A slot goes when no event type it serves has a listener left.
		var slots:Array = jazari.as3.Runtime.slotsOf(type);
		for (var s:Number = 0; s < slots.length; s++) {
			var types:Array = jazari.as3.Runtime.typesOf(slots[s]);
			var used:Boolean = false;
			for (var t:Number = 0; t < types.length; t++) {
				if (table[types[t]] != undefined) {
					used = true;
				}
			}
			if (!used) {
				delete obj[slots[s]];
			}
		}
		jazari.as3.Runtime.syncEnabled(obj);
	}

	/**
	 * obj.enabled = b: the AS3 value is kept (__jzEn). AS2's enabled is set
	 * to it, except while obj has listeners, which AS3 calls whatever
	 * enabled says.
	 */
	public static function enabled(obj, b):Void {
		if (obj == undefined) {
			return;
		}
		obj.__jzEn = b ? true : false;
		jazari.as3.Runtime.hide(obj, "__jzEn");
		jazari.as3.Runtime.syncEnabled(obj);
	}

	/** The AS3 value of obj.enabled. */
	public static function isEnabled(obj):Boolean {
		if (obj.__jzEn === undefined) {
			return obj.enabled !== false;
		}
		return obj.__jzEn;
	}

	/** obj.buttonMode = b: stored, then the hand cursor rule is applied. */
	public static function buttonMode(obj, b):Void {
		if (obj == undefined) {
			return;
		}
		obj.__jzBM = b ? true : false;
		jazari.as3.Runtime.hide(obj, "__jzBM");
		jazari.as3.Runtime.hand(obj);
	}

	/**
	 * The frame argument of _root.gotoAndStop(f) or _root.gotoAndPlay(f)
	 * that goes where an AS3 goto to frame f of the scene starting after
	 * root frame start (0-based) goes. The method form has no scene bias,
	 * unlike a bare goto with a computed frame, which Flash 8 compiles
	 * with the scene's start as bias and adds to a label's frame too. AS3
	 * reads a number, or a string of decimal digits (a sign and white
	 * space around them allowed), as a frame of that scene, and any other
	 * string as a frame label of the whole timeline.
	 */
	public static function rootFrame(f, start:Number) {
		if (typeof f == "number") {
			return start + f;
		}
		var s:String = String(f);
		var i:Number = 0;
		var n:Number = s.length;
		while (i < n && jazari.as3.Runtime.isSpace(s.charCodeAt(i))) {
			i++;
		}
		while (n > i && jazari.as3.Runtime.isSpace(s.charCodeAt(n - 1))) {
			n--;
		}
		var sign:Number = 1;
		if (i < n && (s.charAt(i) == "-" || s.charAt(i) == "+")) {
			if (s.charAt(i) == "-") {
				sign = -1;
			}
			i++;
		}
		if (i >= n) {
			return s;
		}
		var v:Number = 0;
		for (var k:Number = i; k < n; k++) {
			var c:Number = s.charCodeAt(k);
			if (c < 48 || c > 57) {
				return s;
			}
			v = v * 10 + (c - 48);
		}
		return start + sign * v;
	}

	// ---- Typed stores: the value AS3 stores into a typed variable ----

	/**
	 * A value stored into an AS3 Number: AS3's ToNumber. AS2's Number()
	 * differs on strings ("" and white space around the digits give NaN, a
	 * leading zero reads octal, "Infinity" is NaN) and on null (NaN, where
	 * AS3 gives 0). An object gives its valueOf(), or its toString() when
	 * that is no primitive, read as AS3 reads it.
	 */
	public static function num(v):Number {
		var t:String = typeof v;
		if (t == "number") {
			return v;
		}
		if (t == "boolean") {
			return v ? 1 : 0;
		}
		if (v === undefined) {
			return NaN;
		}
		if (v === null) {
			return 0;
		}
		if (t != "string") {
			var p = v.valueOf();
			t = typeof p;
			if (t == "object" || t == "movieclip" || t == "function") {
				p = v.toString();
				t = typeof p;
			}
			if (t == "object" || t == "movieclip" || t == "function") {
				return NaN;
			}
			if (t != "string") {
				return jazari.as3.Runtime.num(p);
			}
			v = p;
		}
		return jazari.as3.Runtime.parseNum(v);
	}

	/**
	 * A value stored into an AS3 String: null and undefined give null (AS2's
	 * String() gives "null" and "undefined"), anything else its string.
	 * Numbers are written as AS2 writes them (15 significant digits).
	 */
	public static function str(v):String {
		if (v === undefined || v === null) {
			return null;
		}
		return String(v);
	}

	// ---- Operators whose operands AS2 reads differently from AS3 ----

	/**
	 * AS3's a + b, written where an operand may be null (a String variable):
	 * a string on either side, after valueOf() (or toString() when that
	 * gives no primitive; a Date gives its toString()), joins the two as
	 * strings; anything else adds them as AS3 reads numbers. AS2's + reads
	 * null and objects as NaN there ("plus": "add" is an AS2 keyword).
	 * Numbers in a joined string are written as AS2 writes them.
	 */
	public static function plus(a, b) {
		var p = jazari.as3.Runtime.prim(a, true);
		var q = jazari.as3.Runtime.prim(b, true);
		if (typeof p == "string" || typeof q == "string") {
			return p + q;
		}
		return jazari.as3.Runtime.num(p) + jazari.as3.Runtime.num(q);
	}

	/**
	 * AS3's a == b: null equals undefined and nothing else; a string next
	 * to a number is read as AS3 reads numbers ("" is 0, " 12 " is 12, no
	 * octal), a boolean as 0 or 1, an object as its primitive; NaN equals
	 * nothing. AS2 reads the string as Number() does and finds NaN equal to
	 * NaN.
	 */
	public static function equals(a, b):Boolean {
		var s:String = jazari.as3.Runtime.kind(a);
		var t:String = jazari.as3.Runtime.kind(b);
		if (s == t) {
			if (s == "number") {
				return a == b && !isNaN(a);
			}
			return s == "none" || a == b;
		}
		if (s == "none" || t == "none") {
			return false;
		}
		if (s == "boolean") {
			return jazari.as3.Runtime.equals(a ? 1 : 0, b);
		}
		if (t == "boolean") {
			return jazari.as3.Runtime.equals(a, b ? 1 : 0);
		}
		if (s == "object" || t == "object") {
			var p = jazari.as3.Runtime.prim(a, true);
			var q = jazari.as3.Runtime.prim(b, true);
			if (jazari.as3.Runtime.kind(p) == "object" || jazari.as3.Runtime.kind(q) == "object") {
				return false;
			}
			return jazari.as3.Runtime.equals(p, q);
		}
		// A number and a string.
		var x:Number = jazari.as3.Runtime.num(a);
		return x == jazari.as3.Runtime.num(b) && !isNaN(x);
	}

	/** AS3's a < b (see order). */
	public static function less(a, b):Boolean {
		return jazari.as3.Runtime.order(a, b) === true;
	}

	/** AS3's a > b (see order). */
	public static function greater(a, b):Boolean {
		return jazari.as3.Runtime.order(b, a) === true;
	}

	/** AS3's a <= b: false when a side reads as NaN (see order). */
	public static function lessEq(a, b):Boolean {
		return jazari.as3.Runtime.order(b, a) === false;
	}

	/** AS3's a >= b: false when a side reads as NaN (see order). */
	public static function greaterEq(a, b):Boolean {
		return jazari.as3.Runtime.order(a, b) === false;
	}

	// ---- Tier 2, needed early by scripted test clicks ----

	/**
	 * obj.dispatchEvent(new MouseEvent(type)), and the body of every slot:
	 * runs obj's listeners of one AS3 event type on a snapshot of the list.
	 */
	public static function dispatch(obj, type:String):Void {
		var list:Array = obj.__jzL[type];
		if (list == undefined) {
			return;
		}
		var owners:Array = new Array();
		var fns:Array = new Array();
		for (var i:Number = 0; i < list.length; i++) {
			owners.push(list[i].owner);
			fns.push(list[i].fn);
		}
		var evt:Object = {type: type, target: obj, currentTarget: obj};
		for (var j:Number = 0; j < fns.length; j++) {
			fns[j].call(owners[j], evt);
		}
	}

	// ---- Helpers ----

	/** The AS2 slots an AS3 event type is dispatched from, or null. */
	private static function slotsOf(type:String):Array {
		if (type == "click" || type == "mouseUp") {
			return ["onRelease"];
		}
		if (type == "mouseDown") {
			return ["onPress"];
		}
		if (type == "mouseOver" || type == "rollOver") {
			return ["onRollOver", "onDragOver"];
		}
		if (type == "mouseOut" || type == "rollOut") {
			return ["onRollOut", "onDragOut"];
		}
		return null;
	}

	/** The AS3 event types one AS2 slot dispatches, in AS3's order. */
	private static function typesOf(slot:String):Array {
		if (slot == "onRelease") {
			return ["mouseUp", "click"];
		}
		if (slot == "onPress") {
			return ["mouseDown"];
		}
		if (slot == "onRollOver" || slot == "onDragOver") {
			return ["rollOver", "mouseOver"];
		}
		return ["mouseOut", "rollOut"];
	}

	/**
	 * A new slot function. Each event type is a dispatch of its own (AS3
	 * dispatches mouseUp, then click), so each takes its own snapshot.
	 */
	private static function slotFunction(slot:String):Function {
		if (slot == "onRelease") {
			return function () {
				jazari.as3.Runtime.dispatch(this, "mouseUp");
				jazari.as3.Runtime.dispatch(this, "click");
			};
		}
		if (slot == "onPress") {
			return function () {
				jazari.as3.Runtime.dispatch(this, "mouseDown");
			};
		}
		if (slot == "onRollOver" || slot == "onDragOver") {
			return function () {
				jazari.as3.Runtime.dispatch(this, "rollOver");
				jazari.as3.Runtime.dispatch(this, "mouseOver");
			};
		}
		return function () {
			jazari.as3.Runtime.dispatch(this, "mouseOut");
			jazari.as3.Runtime.dispatch(this, "rollOut");
		};
	}

	/**
	 * The entry for this listener: the same function object, or for a named
	 * listener the same owner and key. -1 when there is none.
	 */
	private static function find(list:Array, owner, fn:Function, key:String):Number {
		for (var i:Number = 0; i < list.length; i++) {
			var entry = list[i];
			if (entry.fn === fn) {
				return i;
			}
			if (key != null && entry.key === key && entry.owner === owner) {
				return i;
			}
		}
		return -1;
	}

	/**
	 * The hand cursor of a movie clip: buttonMode && useHandCursor. The
	 * translator leaves AS3 useHandCursor writes as they are, so a value
	 * that differs from the one written here last is the script's own and
	 * becomes the AS3 useHandCursor (__jzUH). Buttons keep their own
	 * useHandCursor, as an AS3 SimpleButton does.
	 */
	private static function hand(obj):Void {
		if (!(obj instanceof MovieClip)) {
			return;
		}
		var now = obj.useHandCursor;
		if (obj.__jzHW === undefined || now !== obj.__jzHW) {
			obj.__jzUH = now !== false;
			jazari.as3.Runtime.hide(obj, "__jzUH");
		}
		var show:Boolean = obj.__jzBM === true && obj.__jzUH === true;
		// The write makes useHandCursor an own property of the clip, which
		// for..in would list; in AS3 it is a sealed property.
		obj.useHandCursor = show;
		jazari.as3.Runtime.hide(obj, "useHandCursor");
		obj.__jzHW = show;
		jazari.as3.Runtime.hide(obj, "__jzHW");
	}

	/**
	 * AS3's comparison of a with b: true when a < b, false when not, and
	 * undefined when a side reads as NaN. Two strings (after valueOf(), or
	 * toString() when that gives no primitive) compare as strings, code unit
	 * by code unit; anything else as numbers read as AS3 reads them. AS2's <
	 * reads strings as Number() does and null and objects as NaN, and
	 * Flash Player 8 sorts "" after every other string.
	 */
	private static function order(a, b) {
		var p = jazari.as3.Runtime.prim(a, false);
		var q = jazari.as3.Runtime.prim(b, false);
		if (typeof p == "string" && typeof q == "string") {
			var n:Number = Math.min(p.length, q.length);
			for (var i:Number = 0; i < n; i++) {
				var c:Number = p.charCodeAt(i);
				var d:Number = q.charCodeAt(i);
				if (c != d) {
					return c < d;
				}
			}
			return p.length < q.length;
		}
		var x:Number = jazari.as3.Runtime.num(p);
		var y:Number = jazari.as3.Runtime.num(q);
		if (isNaN(x) || isNaN(y)) {
			return undefined;
		}
		return x < y;
	}

	/**
	 * AS3's ToPrimitive: a primitive as it is; an object's valueOf(), or its
	 * toString() when that gives no primitive. With text (no hint, as + and
	 * == ask), a Date gives its toString().
	 */
	private static function prim(v, text:Boolean) {
		if (jazari.as3.Runtime.kind(v) != "object") {
			return v;
		}
		if (text && v instanceof Date) {
			return v.toString();
		}
		var p = v.valueOf();
		if (jazari.as3.Runtime.kind(p) == "object") {
			p = v.toString();
		}
		return p;
	}

	/**
	 * The kind of a value for AS3's operators: "none" for null and
	 * undefined, "number", "string", "boolean", or "object" for anything
	 * else (AS2's typeof says "movieclip" and "function" too).
	 */
	private static function kind(v):String {
		if (v === undefined || v === null) {
			return "none";
		}
		var t:String = typeof v;
		if (t == "number" || t == "string" || t == "boolean") {
			return t;
		}
		return "object";
	}

	/** Whether a character code is white space to AS3's string to number. */
	private static function isSpace(c:Number):Boolean {
		return c == 32 || (c >= 9 && c <= 13) || (c >= 8192 && c <= 8203) || c == 8232
			|| c == 8233 || c == 8287 || c == 12288;
	}

	/**
	 * A string read as AS3's Number() reads it: white space around it, a
	 * sign, decimal digits with a point and an exponent, Infinity, or 0x
	 * and hexadecimal digits; "" and white space alone are 0, anything else
	 * NaN. The digits are summed as integers and scaled by a power of ten
	 * once, as AS3 does with 15 digits or fewer. Beyond 10^22 that power is
	 * the player's Math.pow, inexact: it equals AS3's in Ruffle (both call
	 * C's pow), but Flash Player 8's differs in the last bit for some
	 * exponents ("2.5e-300"). With more than 15 digits AS3 counts exactly,
	 * and this may differ in the last bit too.
	 */
	private static function parseNum(s:String):Number {
		var n:Number = s.length;
		var i:Number = 0;
		while (i < n && jazari.as3.Runtime.isSpace(s.charCodeAt(i))) {
			i++;
		}
		if (i >= n) {
			return 0;
		}
		var negative:Boolean = false;
		if (s.charAt(i) == "-" || s.charAt(i) == "+") {
			negative = s.charAt(i) == "-";
			i++;
		}
		var value:Number = 0;
		if (s.charAt(i) == "0" && (s.charAt(i + 1) == "x" || s.charAt(i + 1) == "X")) {
			var start:Number = i + 2;
			for (i = start; i < n; i++) {
				var h:Number = "0123456789abcdef".indexOf(s.charAt(i).toLowerCase());
				if (h < 0) {
					break;
				}
				value = value * 16 + h;
			}
			if (i == start || !jazari.as3.Runtime.endsHere(s, i)) {
				return NaN;
			}
			return negative ? -value : value;
		}
		var digits:Number = 0;
		var shift:Number = 0;
		// A digit test with > and <: charCodeAt past the end is NaN, and
		// AVM1 compiles c >= 48 as !(c < 48), which is true for NaN.
		var c:Number = s.charCodeAt(i);
		while (c > 47 && c < 58) {
			value = value * 10 + (c - 48);
			digits++;
			c = s.charCodeAt(++i);
		}
		if (s.charAt(i) == ".") {
			c = s.charCodeAt(++i);
			while (c > 47 && c < 58) {
				value = value * 10 + (c - 48);
				digits++;
				shift--;
				c = s.charCodeAt(++i);
			}
		}
		if (digits > 0 && (s.charAt(i) == "e" || s.charAt(i) == "E")) {
			i++;
			var down:Boolean = false;
			if (s.charAt(i) == "-" || s.charAt(i) == "+") {
				down = s.charAt(i) == "-";
				i++;
				if (down && i >= n) {
					return NaN;
				}
			}
			var e:Number = 0;
			c = s.charCodeAt(i);
			while (c > 47 && c < 58) {
				e = e * 10 + (c - 48);
				c = s.charCodeAt(++i);
			}
			shift += down ? -e : e;
		}
		if (digits == 0) {
			while (i < n && jazari.as3.Runtime.isSpace(s.charCodeAt(i))) {
				i++;
			}
			if (s.substr(i, 8) != "Infinity") {
				return NaN;
			}
			i += 8;
			// AS3 takes "Infinity" followed by white space and anything.
			if (i < n && !jazari.as3.Runtime.isSpace(s.charCodeAt(i))) {
				return NaN;
			}
			return negative ? Number.NEGATIVE_INFINITY : Number.POSITIVE_INFINITY;
		}
		if (!jazari.as3.Runtime.endsHere(s, i)) {
			return NaN;
		}
		if (shift > 0) {
			value = value * Math.pow(10, shift);
		} else if (shift < 0) {
			if (shift < -307) {
				value = value / Math.pow(10, -(shift + 307));
				shift = -307;
			}
			value = value / Math.pow(10, -shift);
		}
		return negative ? -value : value;
	}

	/**
	 * Whether only white space follows position i of s (AS3 also stops at
	 * a NUL character).
	 */
	private static function endsHere(s:String, i:Number):Boolean {
		var n:Number = s.length;
		while (i < n && jazari.as3.Runtime.isSpace(s.charCodeAt(i))) {
			i++;
		}
		return i >= n || s.charCodeAt(i) == 0;
	}

	/**
	 * AS2's enabled of an object whose AS3 enabled was set: true while it
	 * has listeners, the AS3 value otherwise.
	 */
	private static function syncEnabled(obj):Void {
		if (obj.__jzEn === undefined) {
			return;
		}
		var listened:Boolean = false;
		for (var t in obj.__jzL) {
			listened = true;
		}
		obj.enabled = listened || obj.__jzEn;
		jazari.as3.Runtime.hide(obj, "enabled");
	}

	/** Hides one property of obj from for..in. */
	private static function hide(obj, name:String):Void {
		_global.ASSetPropFlags(obj, name, 1);
	}
}
